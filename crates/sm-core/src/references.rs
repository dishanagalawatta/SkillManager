//! Skill-reference extraction from command/content text (parity P3).
//!
//! [`referenced_skill_names`] is the read-side mirror of
//! [`crate::quick_copy::replace_skill_references_in_command`]: instead
//! of replacing tokens, it reports which skills a piece of content
//! *references*, for surfaces like a command's reference list.
//!
//! Extraction is defined **by** the replacer's scanner, not by a
//! second implementation of it: this module runs the public replacer
//! with a recording resolver, so tokenisation (Codex `[$name](path)`,
//! slash `/name`, at `@path/name[/SKILL.md]`, original-case names,
//! leftmost-first scanning, replacement text never rescanned) can
//! never drift from the replacement behaviour. The resolver returns
//! an empty replacement; only the names it is consulted with are
//! kept.
//!
//! Normalisation applied to each extracted name (documented — these
//! are the only transforms):
//!
//! * surrounding whitespace is trimmed;
//! * trailing `.` characters are stripped — this absorbs the `@`
//!   token quirk where a sentence-final `@alpha-skill.` is captured
//!   as `"alpha-skill."` (the dot is a valid `@`-segment byte). Note
//!   the deliberate divergence from *replacement*: there, the dotted
//!   name simply fails lookup and the token passes through; here the
//!   extractor reports the intended skill name.
//! * empty results are skipped; duplicates collapse to their first
//!   occurrence (exact match after normalisation; case preserved).
//!
//! Reproduced Python/replacer quirks (faithful by construction, since
//! the scanner is shared):
//!
//! * No word-boundary checks: `/or` inside `"and/or"` extracts `"or"`.
//! * `/alpha-skill/SKILL.md` extracts two names, `"alpha-skill"` and
//!   `"SKILL"` — the slash branch matches `/alpha-skill` first, then
//!   `/SKILL` scans as its own slash token (same quirk the replacer
//!   has; `@…/SKILL.md` forms extract only the folder segment).

use crate::quick_copy::replace_skill_references_in_command;
use std::cell::RefCell;
use std::collections::HashSet;

/// Extract the names of skills referenced by `content`, in first-seen
/// order, using exactly the replacer's tokenisation (see module docs
/// for the normalisation and reproduced quirks).
pub fn referenced_skill_names(content: &str) -> Vec<String> {
    let captured: RefCell<Vec<String>> = RefCell::new(Vec::new());
    // The resolver is consulted once per token, left to right; the
    // replacement text is discarded (the scanner advances past the
    // token regardless, so nothing is ever re-scanned).
    let _ = replace_skill_references_in_command(content, &|name: &str| {
        captured.borrow_mut().push(name.to_string());
        Some(String::new())
    });

    let mut seen: HashSet<String> = HashSet::new();
    let mut names = Vec::new();
    for raw in captured.into_inner() {
        let normalized = raw.trim().trim_end_matches('.').trim();
        if normalized.is_empty() {
            continue;
        }
        if seen.insert(normalized.to_string()) {
            names.push(normalized.to_string());
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_codex_slash_and_at_tokens() {
        assert_eq!(
            referenced_skill_names("Run [$TestSkill](/path/to/SKILL.md) please"),
            ["TestSkill"]
        );
        assert_eq!(
            referenced_skill_names("use /alpha-skill now"),
            ["alpha-skill"]
        );
        assert_eq!(referenced_skill_names("@test-skill"), ["test-skill"]);
    }

    #[test]
    fn at_path_extraction_mirrors_replacer() {
        // Folder segment before a trailing /SKILL.md…
        assert_eq!(
            referenced_skill_names("see @old/path/test-skill/SKILL.md end"),
            ["test-skill"]
        );
        // …and the last segment otherwise.
        assert_eq!(
            referenced_skill_names("see @some/dir/alpha-skill end"),
            ["alpha-skill"]
        );
        assert_eq!(
            referenced_skill_names("see @.agents/skills/beta-skill/SKILL.md end"),
            ["beta-skill"]
        );
    }

    #[test]
    fn and_or_quirk_is_reproduced() {
        // No word-boundary checks in the shared scanner: "/or" inside
        // "and/or" is a candidate token (quick_copy quirk, mirrored).
        assert_eq!(referenced_skill_names("this and/or that"), ["or"]);
    }

    #[test]
    fn slash_skill_md_yields_both_segments_quirk() {
        // "/alpha-skill/SKILL.md": slash branch matches "/alpha-skill",
        // then "/SKILL" scans as its own token — same as the replacer.
        assert_eq!(
            referenced_skill_names("/alpha-skill/SKILL.md"),
            ["alpha-skill", "SKILL"]
        );
    }

    #[test]
    fn trailing_sentence_dot_is_stripped() {
        // The @ token captures "alpha-skill."; extraction normalises
        // the trailing dot away (divergence from replacement lookup,
        // documented in module docs).
        assert_eq!(referenced_skill_names("see @alpha-skill."), ["alpha-skill"]);
        assert_eq!(
            referenced_skill_names("Run /alpha-skill then @beta-skill."),
            ["alpha-skill", "beta-skill"]
        );
    }

    #[test]
    fn dedupes_preserving_first_seen_order_and_case() {
        assert_eq!(
            referenced_skill_names("/beta-skill then /alpha-skill then @beta-skill"),
            ["beta-skill", "alpha-skill"]
        );
        assert_eq!(
            referenced_skill_names("[$Alpha-Skill](/x) and /Alpha-Skill"),
            ["Alpha-Skill"]
        );
    }

    #[test]
    fn non_tokens_and_empty_results_yield_nothing() {
        assert_eq!(referenced_skill_names(""), Vec::<String>::new());
        assert_eq!(
            referenced_skill_names("plain text, no references"),
            Vec::<String>::new()
        );
        // Incomplete Codex token (no (path)) is not a token at all.
        assert_eq!(
            referenced_skill_names("[$alpha-skill]"),
            Vec::<String>::new()
        );
        // Whitespace-only Codex name trims to empty and is skipped.
        assert_eq!(
            referenced_skill_names("[$   ](/x/SKILL.md)"),
            Vec::<String>::new()
        );
        // A lone slash or @ with no name chars is not a token.
        assert_eq!(referenced_skill_names("a / b @ c"), Vec::<String>::new());
    }

    #[test]
    fn non_ascii_context_and_original_case_are_preserved() {
        assert_eq!(
            referenced_skill_names("café → /Alpha-Skill ←"),
            ["Alpha-Skill"]
        );
    }

    #[test]
    fn multiple_tokens_in_one_string_all_extracted() {
        assert_eq!(
            referenced_skill_names("Run /alpha-skill then @beta-skill and [$Gamma](/g)"),
            ["alpha-skill", "beta-skill", "Gamma"]
        );
    }
}
