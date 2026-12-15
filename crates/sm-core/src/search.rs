//! Pure in-memory search over discovered [`SkillMeta`]s.
//!
//! Scoring model (tiered, deterministic — see Python
//! `core/search.py` for the behaviour this replaces: exact-name fast path,
//! then weighted name > description > path relevance):
//!
//! | tier base | match |
//! |-----------|-------|
//! | 1000 | query equals the skill name (case-insensitive) |
//! | 900 | name contains the query phrase |
//! | 700 | description contains the query phrase |
//! | 600 | canonical path contains the query phrase |
//! | 500 | body contains the query phrase (bodies are opt-in) |
//! | 400 | `nucleo-matcher` fuzzy match on the name |
//! | 300 | fuzzy match on the description |
//! | 200 | fuzzy match on the path |
//!
//! A multi-word query whose words all appear in a field scores that
//! field's tier minus 50. Fuzzy tiers add the nucleo raw score capped at
//! 99, so adjacent tiers (100 apart) can never overlap: a fuzzy name hit
//! can never outrank a substring description hit, and an exact name match
//! always ranks first. Body *fuzzy* matching is deliberately omitted —
//! subsequence matching against long prose mostly produces noise.
//!
//! Results sort by score descending, then name (case-insensitive), then
//! canonical path, so equal scores are stable across runs and input
//! orderings. An empty/whitespace query returns every skill at score
//! [`EMPTY_QUERY_SCORE`] (Python's `query("")` behaviour), still sorted.
//!
//! This is the small, synchronous, allocation-light API the UI/MCP lanes
//! will call behind their own debounce; it owns no index and no state.

use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use sm_domain::SkillMeta;
use std::cmp::Reverse;

/// Score given to every skill for an empty query ("list everything").
pub const EMPTY_QUERY_SCORE: u32 = 1000;

const TIER_EXACT_NAME: u32 = 1000;
const TIER_NAME_SUBSTRING: u32 = 900;
const TIER_DESCRIPTION_SUBSTRING: u32 = 700;
const TIER_PATH_SUBSTRING: u32 = 600;
const TIER_BODY_SUBSTRING: u32 = 500;
const TIER_NAME_FUZZY: u32 = 400;
const TIER_DESCRIPTION_FUZZY: u32 = 300;
const TIER_PATH_FUZZY: u32 = 200;
/// Cap on the nucleo bonus so fuzzy tiers stay below the next tier up.
const FUZZY_BONUS_CAP: u32 = 99;
/// Penalty for "all query words present, but not as one phrase".
const TOKEN_MATCH_PENALTY: u32 = 50;

/// One ranked search result: the matched skill (cloned out of the input
/// slice so hits own their data) and its tiered score (higher is better,
/// max [`EMPTY_QUERY_SCORE`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub skill: SkillMeta,
    pub score: u32,
}

/// A skill plus its optional body text for searching. `body` is the text
/// after the frontmatter (see `parsing::ParsedSkill::body`); pass `None`
/// (or use [`search_skills`]) to search metadata only.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SearchDocument<'a> {
    pub skill: &'a SkillMeta,
    pub body: Option<&'a str>,
}

impl<'a> SearchDocument<'a> {
    /// Metadata-only document.
    pub fn new(skill: &'a SkillMeta) -> Self {
        Self { skill, body: None }
    }

    /// Document searched against its `SKILL.md` body as well.
    pub fn with_body(skill: &'a SkillMeta, body: &'a str) -> Self {
        Self {
            skill,
            body: Some(body),
        }
    }
}

/// Search metadata only (name, description, canonical path).
pub fn search_skills(skills: &[SkillMeta], query: &str) -> Vec<SearchHit> {
    let docs: Vec<SearchDocument<'_>> = skills.iter().map(SearchDocument::new).collect();
    search_documents(&docs, query)
}

/// Search documents (metadata, plus body where provided) for `query`.
/// Returns ranked hits; an empty query returns all documents.
pub fn search_documents(docs: &[SearchDocument<'_>], query: &str) -> Vec<SearchHit> {
    let needle = query.trim();
    if needle.is_empty() {
        let mut hits: Vec<SearchHit> = docs
            .iter()
            .map(|doc| SearchHit {
                skill: doc.skill.clone(),
                score: EMPTY_QUERY_SCORE,
            })
            .collect();
        sort_hits(&mut hits);
        return hits;
    }

    let needle_lower = needle.to_lowercase();
    let tokens: Vec<&str> = needle_lower.split_whitespace().collect();
    // One literal fuzzy atom: the query is user text, not fzf syntax, so
    // Pattern::parse's word-splitting/negation rules must not apply.
    let pattern = Pattern::new(
        needle,
        CaseMatching::Ignore,
        Normalization::Smart,
        AtomKind::Fuzzy,
    );
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf: Vec<char> = Vec::new();

    let mut hits = Vec::new();
    for doc in docs {
        if let Some(score) = score_document(
            doc,
            &needle_lower,
            &tokens,
            &pattern,
            &mut matcher,
            &mut buf,
        ) {
            hits.push(SearchHit {
                skill: doc.skill.clone(),
                score,
            });
        }
    }
    sort_hits(&mut hits);
    hits
}

fn sort_hits(hits: &mut [SearchHit]) {
    hits.sort_by_cached_key(|hit| {
        (
            Reverse(hit.score),
            hit.skill.name.to_lowercase(),
            hit.skill.canonical_path.clone(),
        )
    });
}

fn score_document(
    doc: &SearchDocument<'_>,
    needle_lower: &str,
    tokens: &[&str],
    pattern: &Pattern,
    matcher: &mut Matcher,
    buf: &mut Vec<char>,
) -> Option<u32> {
    let meta = doc.skill;
    let name_lower = meta.name.to_lowercase();
    if name_lower == needle_lower {
        return Some(TIER_EXACT_NAME);
    }
    let description_lower = meta.description.to_lowercase();
    let path_string = meta.canonical_path.to_string_lossy();
    let path_lower = path_string.to_lowercase();

    let mut best = substring_tier(&name_lower, needle_lower, tokens, TIER_NAME_SUBSTRING);
    best = best.max(substring_tier(
        &description_lower,
        needle_lower,
        tokens,
        TIER_DESCRIPTION_SUBSTRING,
    ));
    best = best.max(substring_tier(
        &path_lower,
        needle_lower,
        tokens,
        TIER_PATH_SUBSTRING,
    ));
    if let Some(body) = doc.body {
        let body_lower = body.to_lowercase();
        best = best.max(substring_tier(
            &body_lower,
            needle_lower,
            tokens,
            TIER_BODY_SUBSTRING,
        ));
    }

    best = best.max(fuzzy_tier(
        &meta.name,
        pattern,
        matcher,
        buf,
        TIER_NAME_FUZZY,
    ));
    best = best.max(fuzzy_tier(
        &meta.description,
        pattern,
        matcher,
        buf,
        TIER_DESCRIPTION_FUZZY,
    ));
    best = best.max(fuzzy_tier(
        &path_string,
        pattern,
        matcher,
        buf,
        TIER_PATH_FUZZY,
    ));

    (best > 0).then_some(best)
}

/// Phrase substring earns the tier; a multi-token query with every token
/// present somewhere in the field earns the tier minus the penalty.
fn substring_tier(field_lower: &str, needle_lower: &str, tokens: &[&str], tier: u32) -> u32 {
    if field_lower.contains(needle_lower) {
        return tier;
    }
    if tokens.len() > 1 && tokens.iter().all(|t| field_lower.contains(t)) {
        return tier - TOKEN_MATCH_PENALTY;
    }
    0
}

fn fuzzy_tier(
    field: &str,
    pattern: &Pattern,
    matcher: &mut Matcher,
    buf: &mut Vec<char>,
    tier: u32,
) -> u32 {
    pattern
        .score(Utf32Str::new(field, buf), matcher)
        .map_or(0, |raw| tier + raw.min(FUZZY_BONUS_CAP))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_domain::SkillId;
    use std::path::PathBuf;

    fn skill(name: &str, description: &str, path: &str) -> SkillMeta {
        SkillMeta {
            id: SkillId::new(),
            canonical_path: PathBuf::from(path),
            name: name.to_string(),
            description: description.to_string(),
            project_id: None,
            version: None,
            tags: Vec::new(),
            category: String::new(),
        }
    }

    fn hit_names(hits: &[SearchHit]) -> Vec<&str> {
        hits.iter().map(|h| h.skill.name.as_str()).collect()
    }

    #[test]
    fn exact_name_match_ranks_first() {
        let skills = vec![
            skill(
                "changelog-writer",
                "Writes a release changelog from notes.",
                "/skills/changelog-writer/SKILL.md",
            ),
            skill(
                "release-helper",
                "Mentions the changelog-writer skill in its description.",
                "/skills/release-helper/SKILL.md",
            ),
            skill(
                "unrelated-thing",
                "Cooking recipes.",
                "/skills/unrelated/SKILL.md",
            ),
        ];
        let hits = search_skills(&skills, "changelog-writer");
        assert_eq!(hits[0].skill.name, "changelog-writer");
        assert_eq!(hits[0].score, EMPTY_QUERY_SCORE);
        // The description-mentioning skill still matches, below the exact hit.
        assert_eq!(hits[1].skill.name, "release-helper");
    }

    #[test]
    fn substring_tiers_order_name_above_description_above_path() {
        let skills = vec![
            skill("plain", "nothing", "/skills/release-tool/SKILL.md"),
            skill(
                "plain-two",
                "the release process",
                "/skills/plain-two/SKILL.md",
            ),
            skill("release-tool", "nothing", "/skills/tool/SKILL.md"),
        ];
        let hits = search_skills(&skills, "release");
        assert_eq!(hit_names(&hits), ["release-tool", "plain-two", "plain"]);
        assert!(hits[0].score > hits[1].score && hits[1].score > hits[2].score);
    }

    #[test]
    fn fuzzy_match_finds_typo_in_name() {
        let skills = vec![
            skill("brainstorm", "Ideate.", "/skills/brainstorm/SKILL.md"),
            skill("cookbook", "Recipes.", "/skills/cookbook/SKILL.md"),
        ];
        let hits = search_skills(&skills, "branstorm");
        assert_eq!(hit_names(&hits), ["brainstorm"]);
        assert!(hits[0].score >= TIER_NAME_FUZZY);
    }

    #[test]
    fn multiword_query_matches_all_tokens_in_field() {
        let skills = vec![
            skill(
                "release-notes-helper",
                "Helps with release notes and changelogs.",
                "/skills/a/SKILL.md",
            ),
            skill("other", "Unrelated text.", "/skills/b/SKILL.md"),
        ];
        let hits = search_skills(&skills, "notes changelogs");
        assert_eq!(hit_names(&hits), ["release-notes-helper"]);
    }

    #[test]
    fn body_text_is_searchable_when_provided() {
        let meta = skill(
            "generic",
            "Generic description.",
            "/skills/generic/SKILL.md",
        );
        let docs = [SearchDocument::with_body(
            &meta,
            "# Generic\n\n## Rebase conflicts\n\nHow to survive them.",
        )];
        let hits = search_documents(&docs, "rebase conflicts");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].score, TIER_BODY_SUBSTRING);

        // Without the body, the same query finds nothing.
        let docs = [SearchDocument::new(&meta)];
        assert!(search_documents(&docs, "rebase conflicts").is_empty());
    }

    #[test]
    fn empty_query_returns_everything_sorted() {
        let skills = vec![
            skill("zeta", "z", "/skills/zeta/SKILL.md"),
            skill("alpha", "a", "/skills/alpha/SKILL.md"),
        ];
        let hits = search_skills(&skills, "  ");
        assert_eq!(hit_names(&hits), ["alpha", "zeta"]);
        assert!(hits.iter().all(|h| h.score == EMPTY_QUERY_SCORE));
    }

    #[test]
    fn no_match_returns_empty() {
        let skills = vec![skill("alpha", "First skill.", "/skills/alpha/SKILL.md")];
        assert!(search_skills(&skills, "zzzzqqqq").is_empty());
    }

    #[test]
    fn equal_scores_break_ties_by_name_then_path() {
        let skills = vec![
            skill("beta", "common words", "/skills/beta/SKILL.md"),
            skill("alpha", "common words", "/skills/alpha/SKILL.md"),
        ];
        let hits = search_skills(&skills, "common");
        assert_eq!(hit_names(&hits), ["alpha", "beta"]);
        assert_eq!(hits[0].score, hits[1].score);
    }
}
