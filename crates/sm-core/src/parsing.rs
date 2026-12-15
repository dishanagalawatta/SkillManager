//! `SKILL.md` frontmatter parsing and [`SkillMeta`] extraction.
//!
//! The splitter is hand-rolled (no `python-frontmatter` equivalent): the
//! document must *start* with a `---` delimiter line, the next `---` line
//! closes the block, and everything after it is the body verbatim — so a
//! `---` horizontal rule inside the body is never mistaken for a delimiter.
//! The block between the delimiters is parsed with `serde_yaml_ng` into more
//! than just the fields SkillManager needs today: unknown fields are kept in
//! [`SkillFrontmatter::extra`] so the ecosystem CORPUS can grow without a
//! parser change.
//!
//! Behaviour reference: Python `core/parsing/skill.py` + `base.py`
//! (`parse_skill_md`, `normalize_description`,
//! `extract_markdown_description`). Deliberate differences (clean slate):
//! malformed input yields typed errors here instead of Python's silent
//! `{"name": ""}` fallback, so discovery can report the broken file instead
//! of inventing a nameless skill. Nothing in this module panics on bad input.

use serde::{Deserialize, Deserializer};
use serde_yaml_ng::Value as YamlValue;
use sm_domain::{SkillId, SkillMeta, paths::canonical_key};
use std::collections::BTreeMap;
use std::path::Path;
use thiserror::Error;

/// Exact file name a skill document must have to be discovered.
///
/// Policy: case-sensitive `SKILL.md` only. Python's bulk discovery also
/// looked for exactly `<folder>/SKILL.md`; its looser `skill.md`/`README.md`
/// candidates were only used when resolving a *single explicitly named*
/// path (`resolve_skill_file_path`), not during directory scans. The
/// clean-slate scanner keeps the strict bulk-scan rule.
pub const SKILL_FILENAME: &str = "SKILL.md";

/// Typed frontmatter failures. Parsing never panics and never guesses.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum FrontmatterError {
    #[error("missing frontmatter: document does not start with a '---' delimiter line")]
    MissingFrontmatter,
    #[error("missing closing frontmatter delimiter")]
    MissingClosingDelimiter,
    #[error("frontmatter is not a mapping (found {0})")]
    NonMappingYaml(String),
    #[error("invalid frontmatter YAML: {0}")]
    Yaml(String),
}

/// Typed failures when turning parsed frontmatter into a [`SkillMeta`].
#[derive(Debug, Error)]
pub enum SkillExtractionError {
    #[error(transparent)]
    Frontmatter(#[from] FrontmatterError),
    #[error("invalid skill path: {0}")]
    InvalidPath(String),
}

/// The frontmatter fields SkillManager understands, plus tolerant extras.
///
/// * `name`/`description` accept any YAML scalar (numbers/bools are
///   stringified, sequences for `description` are joined with newlines),
///   mirroring Python's `str(...)` coercion in `parse_skill_md`.
/// * `version` likewise accepts an unquoted numeric YAML value (`version: 2`
///   or `1.0`); quote multi-part versions in files (`version: "1.2.0"`) —
///   an unquoted `1.10` is a YAML float and no parser can recover the zero.
/// * `tags` accepts a YAML sequence or a comma-separated string (Python's
///   search indexer split string tags on commas).
/// * `version`/`tags` fall back to `metadata.version`/`metadata.tags` when
///   the top-level keys are absent (the common Agent-Skills layout nests
///   them under `metadata:`).
/// * Every other top-level key is preserved verbatim in `extra`.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct SkillFrontmatter {
    #[serde(default, deserialize_with = "de_flexible_string")]
    pub name: String,
    #[serde(default, deserialize_with = "de_flexible_string")]
    pub description: String,
    #[serde(default, deserialize_with = "de_opt_flexible_string")]
    pub version: Option<String>,
    #[serde(default, deserialize_with = "de_tags")]
    pub tags: Vec<String>,
    #[serde(default, deserialize_with = "de_flexible_string")]
    pub category: String,
    /// The `type` key (Python: `type == "bundle"` marks a bundle skill).
    #[serde(rename = "type", default, deserialize_with = "de_opt_flexible_string")]
    pub skill_type: Option<String>,
    /// Raw nested `metadata:` mapping (a YAML null/missing becomes `{}`).
    #[serde(default = "empty_yaml_mapping", deserialize_with = "de_metadata")]
    pub metadata: YamlValue,
    #[serde(flatten)]
    pub extra: BTreeMap<String, YamlValue>,
}

impl SkillFrontmatter {
    /// Apply the tolerant fallbacks that need the whole mapping: trim the
    /// name, normalize the description (Python `normalize_description`),
    /// and fill `version`/`tags` from `metadata:` when absent at top level.
    fn normalize_tolerant(&mut self) {
        self.name = self.name.trim().to_string();
        self.description = normalize_description(&self.description);
        if self.version.is_none() {
            self.version = mapping_get(&self.metadata, "version").and_then(value_to_opt_string);
        }
        if self.tags.is_empty()
            && let Some(raw) = mapping_get(&self.metadata, "tags")
        {
            self.tags = value_to_tags(raw);
        }
    }
}

/// A parsed `SKILL.md`: typed frontmatter plus the body after the closing
/// delimiter, verbatim (line endings preserved as written).
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedSkill {
    pub frontmatter: SkillFrontmatter,
    pub body: String,
}

/// Mirrors Python `normalize_description`: collapse whitespace within each
/// line, strip surrounding quotes/spaces from each line, drop empty lines.
pub fn normalize_description(value: &str) -> String {
    value
        .lines()
        .map(|line| {
            line.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .trim_matches([' ', '"', '\''])
                .to_string()
        })
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Parse a whole `SKILL.md` document.
///
/// Edge cases (all golden-tested against `tests/fixtures/`):
/// * a UTF-8 BOM before the opening delimiter is ignored;
/// * LF, CRLF and lone-CR line endings are accepted;
/// * `---` inside the body stays in the body (first closing delimiter wins);
/// * an opening delimiter with no closing delimiter is
///   [`FrontmatterError::MissingClosingDelimiter`], not an empty body;
/// * an empty (or comment-only) frontmatter block is an empty mapping,
///   matching `python-frontmatter`'s `{}` metadata;
/// * a non-mapping YAML block (`- a`, `just text`, `42`, `null`) is
///   [`FrontmatterError::NonMappingYaml`];
/// * a document not starting with `---` is
///   [`FrontmatterError::MissingFrontmatter`].
pub fn parse_skill_markdown(content: &str) -> Result<ParsedSkill, FrontmatterError> {
    let start = content
        .strip_prefix('\u{feff}')
        .map_or(0, |rest| content.len() - rest.len());
    let Some((first_line, after_first)) = read_line(content, start) else {
        return Err(FrontmatterError::MissingFrontmatter);
    };
    if !is_delimiter(first_line) {
        return Err(FrontmatterError::MissingFrontmatter);
    }

    let yaml_start = after_first;
    let mut cursor = after_first;
    loop {
        let Some((line, after)) = read_line(content, cursor) else {
            return Err(FrontmatterError::MissingClosingDelimiter);
        };
        if is_delimiter(line) {
            let yaml = &content[yaml_start..cursor];
            let body = &content[after..];
            return parsed_from_yaml(yaml, body.to_string());
        }
        cursor = after;
    }
}

/// Extract a [`SkillMeta`] from parsed frontmatter and the path of its
/// `SKILL.md` file.
///
/// * `canonical_path` is `canonical_key(skill_md_path, home, cwd)` — lexical
///   only (no symlink resolution; see `sm_domain::paths`).
/// * `project_id` is `None`: linking a skill to a registered project is a
///   store/integration concern (the store lane owns project rows), not
///   something a file on disk can state.
/// * a fresh [`SkillId`] is minted per extraction; identity stability across
///   rescans is the store's problem (keyed by `canonical_path`), a known
///   integration TODO reported to the orchestrator.
/// * an empty frontmatter `name` falls back to the parent folder name, and
///   an empty `description` falls back to the body's first paragraph —
///   both mirroring Python `parse_skill_md`/discovery fallbacks.
pub fn skill_meta_from_parsed(
    parsed: &ParsedSkill,
    skill_md_path: &Path,
    home: &Path,
    cwd: &Path,
) -> Result<SkillMeta, SkillExtractionError> {
    let canonical_path = canonical_key(skill_md_path, home, cwd)
        .map_err(|e| SkillExtractionError::InvalidPath(e.to_string()))?;

    let name = if parsed.frontmatter.name.trim().is_empty() {
        skill_md_path
            .parent()
            .and_then(|parent| parent.file_name())
            .map(|folder| folder.to_string_lossy().into_owned())
            .filter(|folder| !folder.trim().is_empty())
            .unwrap_or_else(|| "Unknown".to_string())
    } else {
        parsed.frontmatter.name.trim().to_string()
    };

    let description = if parsed.frontmatter.description.is_empty() {
        extract_body_description(&parsed.body)
    } else {
        parsed.frontmatter.description.clone()
    };

    Ok(SkillMeta {
        id: SkillId::new(),
        canonical_path,
        name,
        description,
        project_id: None,
        version: parsed.frontmatter.version.clone(),
        tags: parsed.frontmatter.tags.clone(),
        category: parsed.frontmatter.category.trim().to_string(),
    })
}

/// First-paragraph fallback description from a markdown body (Python
/// `extract_markdown_description`, simplified): skips blank lines, headings,
/// HTML-block lines and fenced code blocks, then takes lines up to the next
/// blank line and strips `*`/backtick markers.
pub fn extract_body_description(body: &str) -> String {
    let mut paragraph: Vec<&str> = Vec::new();
    let mut in_fence = false;
    for line in body.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if trimmed.is_empty() {
            if !paragraph.is_empty() {
                break;
            }
            continue;
        }
        if paragraph.is_empty() && (trimmed.starts_with('#') || trimmed.starts_with('<')) {
            continue;
        }
        paragraph.push(trimmed);
    }
    if paragraph.is_empty() {
        return String::new();
    }
    let joined = paragraph.join(" ");
    let cleaned: String = joined.chars().filter(|c| *c != '*' && *c != '`').collect();
    normalize_description(&cleaned).replace('\n', " ")
}

// --- splitter internals ---------------------------------------------------

/// Read one line starting at `start`, returning the line without its
/// terminator and the index just past the terminator. Handles LF, CRLF and
/// lone CR. Returns `None` at end of input.
fn read_line(s: &str, start: usize) -> Option<(&str, usize)> {
    let rest = s.get(start..)?;
    if rest.is_empty() {
        return None;
    }
    for (i, c) in rest.char_indices() {
        match c {
            '\n' => return Some((&rest[..i], start + i + 1)),
            '\r' => {
                let next = if rest[i..].starts_with("\r\n") {
                    start + i + 2
                } else {
                    start + i + 1
                };
                return Some((&rest[..i], next));
            }
            _ => {}
        }
    }
    Some((rest, s.len()))
}

/// A delimiter line is exactly `---` plus optional trailing spaces/tabs.
/// Leading whitespace is not accepted (matches `python-frontmatter`).
fn is_delimiter(line: &str) -> bool {
    line.trim_end_matches([' ', '\t']) == "---"
}

fn parsed_from_yaml(yaml: &str, body: String) -> Result<ParsedSkill, FrontmatterError> {
    if is_effectively_empty_yaml(yaml) {
        return Ok(ParsedSkill {
            frontmatter: SkillFrontmatter::default(),
            body,
        });
    }
    let value: YamlValue =
        serde_yaml_ng::from_str(yaml).map_err(|e| FrontmatterError::Yaml(e.to_string()))?;
    if !matches!(value, YamlValue::Mapping(_)) {
        return Err(FrontmatterError::NonMappingYaml(
            yaml_kind_name(&value).to_string(),
        ));
    }
    let mut frontmatter: SkillFrontmatter =
        serde_yaml_ng::from_value(value).map_err(|e| FrontmatterError::Yaml(e.to_string()))?;
    frontmatter.normalize_tolerant();
    Ok(ParsedSkill { frontmatter, body })
}

/// Blank YAML and comment-only YAML both load as `null` in serde_yaml_ng;
/// Python's loader treats them as an empty mapping, so do the same. An
/// explicit `null` token is *not* empty and stays a `NonMappingYaml` error.
fn is_effectively_empty_yaml(yaml: &str) -> bool {
    yaml.lines().all(|line| {
        let t = line.trim();
        t.is_empty() || t.starts_with('#')
    })
}

fn yaml_kind_name(value: &YamlValue) -> &'static str {
    match value {
        YamlValue::Null => "null",
        YamlValue::Bool(_) => "boolean",
        YamlValue::Number(_) => "number",
        YamlValue::String(_) => "string",
        YamlValue::Sequence(_) => "sequence",
        YamlValue::Mapping(_) => "mapping",
        YamlValue::Tagged(_) => "tagged value",
    }
}

// --- flexible field conversion -------------------------------------------

fn empty_yaml_mapping() -> YamlValue {
    YamlValue::Mapping(serde_yaml_ng::Mapping::new())
}

fn mapping_get<'a>(value: &'a YamlValue, key: &str) -> Option<&'a YamlValue> {
    match value {
        YamlValue::Mapping(map) => map.get(YamlValue::String(key.to_string())),
        _ => None,
    }
}

/// Scalar-to-string mirroring Python's coercion: strings as-is, other
/// scalars via `Display`, sequences joined with newlines (Python joins a
/// list `description`), null as empty. Mappings have no scalar reading.
fn value_to_opt_string(value: &YamlValue) -> Option<String> {
    match value {
        YamlValue::Null => Some(String::new()),
        YamlValue::Bool(b) => Some(b.to_string()),
        YamlValue::Number(n) => Some(n.to_string()),
        YamlValue::String(s) => Some(s.clone()),
        YamlValue::Sequence(items) => {
            let mut parts = Vec::with_capacity(items.len());
            for item in items {
                parts.push(value_to_opt_string(item)?);
            }
            Some(parts.join("\n"))
        }
        YamlValue::Mapping(_) | YamlValue::Tagged(_) => None,
    }
}

fn value_to_tags(value: &YamlValue) -> Vec<String> {
    match value {
        YamlValue::Null | YamlValue::Mapping(_) | YamlValue::Tagged(_) => Vec::new(),
        YamlValue::String(s) => split_tag_string(s),
        YamlValue::Sequence(items) => items
            .iter()
            .filter_map(value_to_opt_string)
            .flat_map(|item| split_tag_string(&item))
            .collect(),
        YamlValue::Bool(_) | YamlValue::Number(_) => {
            value_to_opt_string(value).map_or_else(Vec::new, |s| vec![s])
        }
    }
}

fn split_tag_string(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(ToString::to_string)
        .collect()
}

fn de_flexible_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = YamlValue::deserialize(deserializer)?;
    value_to_opt_string(&value).ok_or_else(|| serde::de::Error::custom("expected a scalar value"))
}

fn de_opt_flexible_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = YamlValue::deserialize(deserializer)?;
    if matches!(value, YamlValue::Null) {
        return Ok(None);
    }
    value_to_opt_string(&value)
        .map(Some)
        .ok_or_else(|| serde::de::Error::custom("expected a scalar value"))
}

fn de_tags<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = YamlValue::deserialize(deserializer)?;
    if matches!(value, YamlValue::Mapping(_) | YamlValue::Tagged(_)) {
        return Err(serde::de::Error::custom(
            "expected a sequence or comma-separated string for tags",
        ));
    }
    Ok(value_to_tags(&value))
}

fn de_metadata<'de, D>(deserializer: D) -> Result<YamlValue, D::Error>
where
    D: Deserializer<'de>,
{
    let value = YamlValue::deserialize(deserializer)?;
    Ok(if matches!(value, YamlValue::Null) {
        empty_yaml_mapping()
    } else {
        value
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn parse(content: &str) -> Result<ParsedSkill, FrontmatterError> {
        parse_skill_markdown(content)
    }

    fn home() -> PathBuf {
        PathBuf::from("/home/test")
    }

    fn cwd() -> PathBuf {
        PathBuf::from("/home/test/work")
    }

    #[test]
    fn valid_minimal_fixture() {
        let content = include_str!("../tests/fixtures/valid-minimal.md");
        let parsed = parse(content).unwrap();
        assert_eq!(parsed.frontmatter.name, "alpha-skill");
        assert_eq!(
            parsed.frontmatter.description,
            "A minimal example skill for testing frontmatter parsing."
        );
        assert_eq!(parsed.frontmatter.version, None);
        assert!(parsed.frontmatter.tags.is_empty());
        assert!(parsed.body.contains("# Alpha Skill"));
    }

    #[test]
    fn rich_frontmatter_fixture_and_delimiter_inside_body() {
        let content = include_str!("../tests/fixtures/rich-frontmatter.md");
        let parsed = parse(content).unwrap();
        let fm = &parsed.frontmatter;
        assert_eq!(fm.name, "rich-skill");
        assert_eq!(fm.description, "Processes release notes into a changelog.");
        assert_eq!(fm.version.as_deref(), Some("1.2.0"));
        assert_eq!(fm.tags, ["release", "changelog"]);
        assert_eq!(fm.skill_type.as_deref(), Some("workflow"));
        // Tolerant of extra fields: unknown keys are preserved verbatim.
        assert_eq!(
            fm.extra.get("license"),
            Some(&YamlValue::String("MIT".to_string()))
        );
        assert_eq!(
            fm.extra.get("custom-owner"),
            Some(&YamlValue::String("example-team".to_string()))
        );
        assert!(fm.extra.contains_key("allowed-tools"));
        // Nested metadata is preserved as-is.
        assert_eq!(
            mapping_get(&fm.metadata, "author"),
            Some(&YamlValue::String("Example Author".to_string()))
        );
        // `---` inside the body belongs to the body, not the splitter.
        assert!(parsed.body.contains("\n---\n"));
        assert!(
            parsed
                .body
                .contains("Second section after a horizontal rule.")
        );
    }

    #[test]
    fn bom_and_crlf_fixture() {
        let content = include_str!("../tests/fixtures/bom-crlf.md");
        assert!(content.starts_with('\u{feff}'));
        let parsed = parse(content).unwrap();
        assert_eq!(parsed.frontmatter.name, "alpha-skill");
        assert!(parsed.body.contains("Body text for the alpha skill."));
    }

    #[test]
    fn crlf_and_lone_cr_are_accepted() {
        let lf = "---\nname: x-skill\ndescription: d\n---\nbody\n";
        let crlf = lf.replace('\n', "\r\n");
        let cr = lf.replace('\n', "\r");
        for content in [&crlf, &cr] {
            let parsed = parse(content).unwrap();
            assert_eq!(parsed.frontmatter.name, "x-skill");
            assert!(parsed.body.starts_with("body"));
        }
    }

    #[test]
    fn bom_is_stripped_before_opening_delimiter() {
        let parsed = parse("\u{feff}---\nname: x\n---\nbody").unwrap();
        assert_eq!(parsed.frontmatter.name, "x");
        assert_eq!(parsed.body, "body");
    }

    #[test]
    fn missing_closing_delimiter_is_typed_error() {
        let content = include_str!("../tests/fixtures/missing-closing.md");
        assert_eq!(
            parse(content),
            Err(FrontmatterError::MissingClosingDelimiter)
        );
        assert_eq!(
            parse("---\nname: x\n"),
            Err(FrontmatterError::MissingClosingDelimiter)
        );
        assert_eq!(
            parse("---\nname: x"),
            Err(FrontmatterError::MissingClosingDelimiter)
        );
    }

    #[test]
    fn missing_frontmatter_is_typed_error() {
        let content = include_str!("../tests/fixtures/no-frontmatter.md");
        assert_eq!(parse(content), Err(FrontmatterError::MissingFrontmatter));
        assert_eq!(parse(""), Err(FrontmatterError::MissingFrontmatter));
        assert_eq!(
            parse("\n---\nname: x\n---\nbody"),
            Err(FrontmatterError::MissingFrontmatter)
        );
        assert_eq!(
            parse(" ---\nname: x\n---\nbody"),
            Err(FrontmatterError::MissingFrontmatter)
        );
    }

    #[test]
    fn non_mapping_yaml_is_typed_error() {
        let content = include_str!("../tests/fixtures/non-mapping.md");
        assert_eq!(
            parse(content),
            Err(FrontmatterError::NonMappingYaml("sequence".to_string()))
        );
        assert!(matches!(
            parse("---\njust a string\n---\nbody"),
            Err(FrontmatterError::NonMappingYaml(_))
        ));
        assert!(matches!(
            parse("---\n42\n---\nbody"),
            Err(FrontmatterError::NonMappingYaml(_))
        ));
        assert!(matches!(
            parse("---\nnull\n---\nbody"),
            Err(FrontmatterError::NonMappingYaml(_))
        ));
    }

    #[test]
    fn empty_and_comment_only_frontmatter_is_empty_mapping() {
        let content = include_str!("../tests/fixtures/empty-frontmatter.md");
        let parsed = parse(content).unwrap();
        assert_eq!(parsed.frontmatter, SkillFrontmatter::default());
        assert!(parsed.body.contains("# Empty"));

        let parsed = parse("---\n# just a comment\n\n---\nbody").unwrap();
        assert_eq!(parsed.frontmatter.name, "");
        assert_eq!(parsed.body, "body");
    }

    #[test]
    fn broken_yaml_is_typed_error_not_panic() {
        let result = parse("---\nname: [unclosed\n---\nbody");
        assert!(matches!(result, Err(FrontmatterError::Yaml(_))));
    }

    #[test]
    fn numeric_version_and_string_tags_are_tolerated() {
        let parsed =
            parse("---\nname: x\nversion: 2\ntags: alpha, beta\ndescription: d\n---\nbody")
                .unwrap();
        assert_eq!(parsed.frontmatter.version.as_deref(), Some("2"));
        assert_eq!(parsed.frontmatter.tags, ["alpha", "beta"]);
    }

    #[test]
    fn metadata_nested_version_and_tags_fall_back() {
        let parsed = parse(
            "---\nname: x\ndescription: d\nmetadata:\n  version: \"3.1\"\n  tags: [one, two]\n---\nbody",
        )
        .unwrap();
        assert_eq!(parsed.frontmatter.version.as_deref(), Some("3.1"));
        assert_eq!(parsed.frontmatter.tags, ["one", "two"]);
    }

    #[test]
    fn list_description_is_joined_and_normalized() {
        let parsed =
            parse("---\nname: x\ndescription:\n  - first  line\n  - second\n---\nbody").unwrap();
        assert_eq!(parsed.frontmatter.description, "first line\nsecond");
    }

    #[test]
    fn extraction_uses_canonical_key_and_no_project() {
        let parsed = parse("---\nname: x-skill\ndescription: d\n---\nbody").unwrap();
        let meta = skill_meta_from_parsed(
            &parsed,
            Path::new("~/skills/x-skill/SKILL.md"),
            &home(),
            &cwd(),
        )
        .unwrap();
        assert_eq!(
            meta.canonical_path,
            PathBuf::from("/home/test/skills/x-skill/SKILL.md")
        );
        assert_eq!(meta.name, "x-skill");
        assert_eq!(meta.description, "d");
        assert_eq!(meta.project_id, None);
    }

    #[test]
    fn extraction_falls_back_to_folder_name_and_first_paragraph() {
        let parsed =
            parse("---\n---\n# Heading\n\nThe real description lives here.\n\nMore.").unwrap();
        let meta = skill_meta_from_parsed(
            &parsed,
            Path::new("/tmp/skills/folder-skill/SKILL.md"),
            &home(),
            &cwd(),
        )
        .unwrap();
        assert_eq!(meta.name, "folder-skill");
        assert_eq!(meta.description, "The real description lives here.");
    }

    #[test]
    fn extraction_rejects_path_escaping_root() {
        let parsed = parse("---\nname: x\n---\nbody").unwrap();
        let result =
            skill_meta_from_parsed(&parsed, Path::new("/../etc/SKILL.md"), &home(), &cwd());
        assert!(matches!(result, Err(SkillExtractionError::InvalidPath(_))));
    }
}
