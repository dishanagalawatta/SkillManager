//! Quick-copy helpers: in-command skill-reference replacement and
//! project labels.
//!
//! Behaviour reference: Python `core/quick_copy.py`
//! (`replace_skill_references_in_command`, `project_label`,
//! `project_root_for_project`, `skill_base_relative`). Python's
//! `core/skill_references.py` uses the identical token pattern.
//!
//! ## Reference replacement
//!
//! [`replace_skill_references_in_command`] ports the Python token
//! rules exactly. Python scanned with one regex alternation,
//! leftmost-first:
//!
//! `\[$([^\]]+)\]\([^)]+\)`  — Codex: `[$name](path)` (name = group 1)
//! `\/[a-zA-Z0-9_-]+`        — Antigravity/OpenCode: `/name`
//! `@[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)*` — Gemini CLI: `@name`,
//! `@path/to/name`, `@path/to/name/SKILL.md`
//!
//! Name extraction per branch mirrors Python: Codex uses the bracket
//! group; `/name` drops the slash; `@…` splits on `/` and takes the
//! last segment — or the second-to-last when the token ends with
//! `/SKILL.md` — then strips leading `@`s. A token whose name the
//! resolver does not know is left byte-for-byte unchanged, exactly as
//! Python returned the full match.
//!
//! Python quirks preserved deliberately (changing them would diverge
//! from the behaviour the Python tests pin):
//! * No word-boundary checks: `/or` inside `"and/or"` is a candidate
//!   token, as are `/name` fragments of URLs. Whether a candidate is
//!   replaced is entirely the resolver's decision (`None` = keep).
//! * `@name.` consumes the trailing dot (`.` is in the `@` segment
//!   class), so the extracted name is `"name."` and a resolver keyed on
//!   `"name"` will not match it.
//! * `/name/SKILL.md` matches `/name` first (slash branch has no
//!   `/`-segments), leaving `/SKILL.md` to be scanned next.
//!
//! Divergence: Python took `(content, client_format, all_skills)`,
//! built a case-insensitive name/folder lookup itself, and re-formatted
//! the replacement for the target client. Here the caller supplies a
//! resolver closure `name -> Option<replacement>`: lookup policy
//! (case-folding, name-vs-folder keys, command/snap exclusion) and
//! formatting ([`crate::formats::format_reference`]) live with the
//! caller, and the extracted name is passed through with its original
//! case. A resolver that returns `None` for everything (e.g. an empty
//! skill set) reproduces Python's "no skills → content unchanged".

use std::path::{Path, PathBuf};

/// Replace known skill-reference tokens in `content` using `resolve`.
///
/// `resolve` receives the skill name exactly as written in the token
/// (original case; for `@…/SKILL.md` tokens, the folder segment before
/// `SKILL.md`; see module docs) and returns the replacement reference
/// text, or `None` to leave the token unchanged. Empty content is
/// returned unchanged. The replacement text itself is never rescanned.
pub fn replace_skill_references_in_command(
    content: &str,
    resolve: &dyn Fn(&str) -> Option<String>,
) -> String {
    if content.is_empty() {
        return String::new();
    }
    let bytes = content.as_bytes();
    let mut out = String::with_capacity(content.len());
    let mut flushed = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match match_token(content, i) {
            Some((name, end)) => {
                out.push_str(&content[flushed..i]);
                match resolve(name) {
                    Some(replacement) => out.push_str(&replacement),
                    None => out.push_str(&content[i..end]),
                }
                i = end;
                flushed = end;
            }
            None => i += 1,
        }
    }
    out.push_str(&content[flushed..]);
    out
}

/// If a reference token starts at byte `start`, return the extracted
/// skill name and the byte index just past the token. Mirrors the
/// Python regex alternation at one position; `start` only slices the
/// input at ASCII token boundaries, which are always char boundaries.
fn match_token(content: &str, start: usize) -> Option<(&str, usize)> {
    let bytes = content.as_bytes();
    match *bytes.get(start)? {
        b'[' => match_codex_token(content, start),
        b'/' => match_slash_token(content, start),
        b'@' => match_at_token(content, start),
        _ => None,
    }
}

/// Codex: `[$name](path)` — `[$`, name up to the first `]`
/// (non-empty), `(`, one or more non-`)` chars, `)`.
fn match_codex_token(content: &str, start: usize) -> Option<(&str, usize)> {
    let bytes = content.as_bytes();
    if bytes.get(start + 1) != Some(&b'$') {
        return None;
    }
    let name_start = start + 2;
    let mut i = name_start;
    while i < bytes.len() && bytes[i] != b']' {
        i += 1;
    }
    if i >= bytes.len() || i == name_start || bytes.get(i + 1) != Some(&b'(') {
        return None;
    }
    let path_start = i + 2;
    let mut j = path_start;
    while j < bytes.len() && bytes[j] != b')' {
        j += 1;
    }
    if j >= bytes.len() || j == path_start {
        return None;
    }
    Some((&content[name_start..i], j + 1))
}

/// Slash: `/[A-Za-z0-9_-]+`.
fn match_slash_token(content: &str, start: usize) -> Option<(&str, usize)> {
    let bytes = content.as_bytes();
    let name_start = start + 1;
    let mut i = name_start;
    while i < bytes.len() && is_slash_name_byte(bytes[i]) {
        i += 1;
    }
    if i == name_start {
        return None;
    }
    Some((&content[name_start..i], i))
}

/// At: `@[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)*`, with Python's name
/// extraction (last segment, or second-to-last before a trailing
/// `/SKILL.md`, then leading `@`s stripped).
fn match_at_token(content: &str, start: usize) -> Option<(&str, usize)> {
    let bytes = content.as_bytes();
    let mut i = start + 1;
    let seg_start = i;
    while i < bytes.len() && is_at_segment_byte(bytes[i]) {
        i += 1;
    }
    if i == seg_start {
        return None;
    }
    // Further `/segment` groups, only when a segment actually follows.
    while i < bytes.len()
        && bytes[i] == b'/'
        && bytes.get(i + 1).is_some_and(|b| is_at_segment_byte(*b))
    {
        i += 1;
        while i < bytes.len() && is_at_segment_byte(bytes[i]) {
            i += 1;
        }
    }
    let token = &content[start..i];
    let parts: Vec<&str> = token.split('/').collect();
    let raw = if token.ends_with("/SKILL.md") && parts.len() >= 2 {
        parts[parts.len() - 2]
    } else {
        parts[parts.len() - 1]
    };
    Some((raw.trim_start_matches('@'), i))
}

fn is_slash_name_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn is_at_segment_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.'
}

/// Display label for a project, mirroring Python `project_label`:
/// the caller-resolved `alias` when present, otherwise a label derived
/// from the project root directory name (and, for non-canonical
/// skills-dir shapes, the base path below the root).
///
/// Root derivation ([`project_root_for_project`]) truncates the path
/// at the first `.agents` / `.codex` / `.gemini` component. When the
/// path is exactly `<root>/.agents/skills` the label is just the root
/// folder name — Python test: `project_label("/work/my-project/.agents/skills") == "my-project"`.
/// A deeper base renders as `"<root> (<base>)"`, and a base ending in
/// `/.agents/skills` as `"<root> (<prefix>)"`, as in Python.
///
/// Divergences from Python (both deliberate, clean slate):
/// * Python resolved aliases from a whole dict with several
///   normalised-key forms; here the caller has already resolved the
///   one alias for this project and passes it as `Option<&str>`
///   (`None`/empty = no alias).
/// * Python rendered a plain project root (base `"."`) as
///   `"name (.)"`; here it renders as just the folder name — the
///   folder-name fallback. The `"<root> (<base>)"` form is kept for
///   bases that carry real information.
pub fn project_label(project_path: &Path, alias: Option<&str>) -> String {
    if let Some(alias) = alias.filter(|a| !a.is_empty()) {
        return alias.to_string();
    }
    let root = project_root_for_project(project_path);
    let root_name = root
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let base = skill_base_relative(project_path);

    if base == ".agents/skills" || base.is_empty() || base == "." {
        return root_name;
    }
    if let Some(prefix) = base.strip_suffix("/.agents/skills") {
        return format!("{root_name} ({prefix})");
    }
    format!("{root_name} ({base})")
}

/// The project root for a (possibly skills-dir-shaped) path,
/// mirroring Python `project_root_for_project`: truncate at the first
/// marker component, checking markers in Python's priority order
/// (`.agents`, then `.codex`, then `.gemini`) rather than by position;
/// if no marker is a component but the directory contains one, the
/// path itself is the root; otherwise the path is its own root.
pub fn project_root_for_project(project_path: &Path) -> PathBuf {
    const MARKERS: [&str; 3] = [".agents", ".codex", ".gemini"];
    let components: Vec<std::ffi::OsString> = project_path
        .components()
        .map(|c| c.as_os_str().to_owned())
        .collect();
    for marker in MARKERS {
        if let Some(idx) = components.iter().position(|c| c == marker) {
            if idx == 0 {
                return PathBuf::from(".");
            }
            return components[..idx].iter().collect();
        }
    }
    if MARKERS
        .iter()
        .any(|marker| project_path.join(marker).exists())
    {
        return project_path.to_path_buf();
    }
    project_path.to_path_buf()
}

/// `project_path` relative to its [`project_root_for_project`], with
/// `/` separators (mirrors Python `skill_base_relative` returning a
/// posix string; on the Ubuntu target this is also the native join).
/// Falls back to the folder name when the path is not under its root.
pub fn skill_base_relative(project_path: &Path) -> String {
    let root = project_root_for_project(project_path);
    match project_path.strip_prefix(&root) {
        Ok(rel) => rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => project_path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Resolver emulating Python's lookup: case-insensitive on the
    /// extracted name, replacement = the Python-rendered reference for
    /// the chosen key. Unknown names return `None`.
    fn python_like_resolver<'a>(
        map: &'a HashMap<String, String>,
    ) -> impl Fn(&str) -> Option<String> + 'a {
        move |name: &str| map.get(&name.to_lowercase()).cloned()
    }

    fn base_map() -> HashMap<String, String> {
        HashMap::from([
            (
                "test-skill".to_string(),
                "@.agents/skills/test-skill/SKILL.md".to_string(),
            ),
            ("testskill".to_string(), "/TestSkill".to_string()),
        ])
    }

    #[test]
    fn gemini_short_at_token_is_replaced() {
        // Python test_replace_skill_references_in_command:
        // "@test-skill" with "Gemini CLI" is replaced (result != input).
        let map = base_map();
        let out = replace_skill_references_in_command("@test-skill", &python_like_resolver(&map));
        assert_eq!(out, "@.agents/skills/test-skill/SKILL.md");
    }

    #[test]
    fn codex_token_is_replaced_as_a_whole() {
        let map = HashMap::from([(
            "testskill".to_string(),
            "[$TestSkill](/canonical/test-skill/SKILL.md)".to_string(),
        )]);
        let out = replace_skill_references_in_command(
            "Run [$TestSkill](/path/to/SKILL.md) please",
            &python_like_resolver(&map),
        );
        assert_eq!(
            out,
            "Run [$TestSkill](/canonical/test-skill/SKILL.md) please"
        );
    }

    #[test]
    fn antigravity_slash_token_is_replaced() {
        // Python grouped Antigravity/OpenCode slash tokens; the
        // resolver returns the target-client rendering ("/<name>").
        let resolve = |name: &str| match name {
            "TestSkill" => Some("/TestSkill".to_string()),
            _ => None,
        };
        // Token already in target form: replacement equals the token,
        // but a distinct marker proves the resolver was consulted.
        let marking = |name: &str| match name {
            "TestSkill" => Some("<antigravity:/TestSkill>".to_string()),
            _ => None,
        };
        assert_eq!(
            replace_skill_references_in_command("use /TestSkill now", &resolve),
            "use /TestSkill now"
        );
        assert_eq!(
            replace_skill_references_in_command("use /TestSkill now", &marking),
            "use <antigravity:/TestSkill> now"
        );
    }

    #[test]
    fn slash_token_replacement_uses_resolver_text_verbatim() {
        let resolve = |name: &str| match name {
            "alpha-skill" => Some("/AlphaSkill".to_string()),
            _ => None,
        };
        assert_eq!(
            replace_skill_references_in_command("use /alpha-skill now", &resolve),
            "use /AlphaSkill now"
        );
    }

    #[test]
    fn gemini_long_path_ending_in_skill_md_extracts_folder_segment() {
        let map = base_map();
        let out = replace_skill_references_in_command(
            "see @old/path/test-skill/SKILL.md end",
            &python_like_resolver(&map),
        );
        assert_eq!(out, "see @.agents/skills/test-skill/SKILL.md end");
    }

    #[test]
    fn gemini_long_path_without_skill_md_extracts_last_segment() {
        let resolve = |name: &str| match name {
            "alpha-skill" => Some("@new/alpha-skill/SKILL.md".to_string()),
            _ => None,
        };
        assert_eq!(
            replace_skill_references_in_command("see @some/dir/alpha-skill end", &resolve),
            "see @new/alpha-skill/SKILL.md end"
        );
    }

    #[test]
    fn unknown_tokens_are_left_unchanged() {
        let map = base_map();
        let resolve = python_like_resolver(&map);
        assert_eq!(
            replace_skill_references_in_command("@unknown-skill", &resolve),
            "@unknown-skill"
        );
        assert_eq!(
            replace_skill_references_in_command("[$Nope](/x/SKILL.md)", &resolve),
            "[$Nope](/x/SKILL.md)"
        );
        assert_eq!(
            replace_skill_references_in_command("/nope", &resolve),
            "/nope"
        );
    }

    #[test]
    fn empty_content_and_no_match_resolver_return_content_unchanged() {
        let resolve = |_: &str| None;
        // Python: empty content and empty skill list both short-circuit.
        assert_eq!(replace_skill_references_in_command("", &resolve), "");
        assert_eq!(
            replace_skill_references_in_command("@test-skill", &resolve),
            "@test-skill"
        );
    }

    #[test]
    fn multiple_tokens_in_one_string_are_all_replaced() {
        let resolve = |name: &str| match name {
            "alpha-skill" => Some("/AlphaSkill".to_string()),
            "beta-skill" => Some("@.agents/skills/beta-skill/SKILL.md".to_string()),
            _ => None,
        };
        let out =
            replace_skill_references_in_command("Run /alpha-skill then @beta-skill.", &resolve);
        // "@beta-skill." — the trailing dot is consumed into the @
        // token (Python parity quirk), so the extracted name is
        // "beta-skill." and the resolver does not match it; only the
        // slash token is replaced here.
        assert_eq!(out, "Run /AlphaSkill then @beta-skill.");
    }

    #[test]
    fn at_token_trailing_sentence_dot_is_consumed_python_quirk() {
        let resolve = |name: &str| match name {
            "alpha-skill" => Some("/AlphaSkill".to_string()),
            _ => None,
        };
        // Name extracted is "alpha-skill." -> no match -> unchanged.
        assert_eq!(
            replace_skill_references_in_command("see @alpha-skill.", &resolve),
            "see @alpha-skill."
        );
        // Same token without the dot resolves.
        assert_eq!(
            replace_skill_references_in_command("see @alpha-skill", &resolve),
            "see /AlphaSkill"
        );
    }

    #[test]
    fn slash_inside_a_word_is_a_candidate_python_quirk() {
        // Python has no word-boundary check: "/or" in "and/or" is a
        // token. With a resolver that knows "or" it is replaced;
        // otherwise the text passes through untouched.
        let knows_or = |name: &str| match name {
            "or" => Some("OR".to_string()),
            _ => None,
        };
        assert_eq!(
            replace_skill_references_in_command("this and/or that", &knows_or),
            "this andOR that"
        );
        let knows_none = |_: &str| None;
        assert_eq!(
            replace_skill_references_in_command("this and/or that", &knows_none),
            "this and/or that"
        );
    }

    #[test]
    fn codex_token_requires_bracket_path_and_non_empty_parts() {
        let resolve = |name: &str| match name {
            "alpha-skill" => Some("REPLACED".to_string()),
            _ => None,
        };
        // No (path) at all -> not a Codex token, unchanged.
        assert_eq!(
            replace_skill_references_in_command("[$alpha-skill]", &resolve),
            "[$alpha-skill]"
        );
        // Empty path -> [^)]+ requires at least one char, unchanged.
        assert_eq!(
            replace_skill_references_in_command("[$alpha-skill]()", &resolve),
            "[$alpha-skill]()"
        );
        // Empty name -> [^\]]+ requires at least one char, unchanged.
        assert_eq!(
            replace_skill_references_in_command("[$](/x/SKILL.md)", &resolve),
            "[$](/x/SKILL.md)"
        );
        // Complete token -> replaced.
        assert_eq!(
            replace_skill_references_in_command("[$alpha-skill](/x/SKILL.md)", &resolve),
            "REPLACED"
        );
    }

    #[test]
    fn slash_skill_md_path_replaces_first_segment_only_python_quirk() {
        // "/alpha-skill/SKILL.md": the slash branch matches
        // "/alpha-skill"; the remainder "/SKILL.md" is then scanned
        // and "/SKILL" is itself a (here unknown) slash token.
        let resolve = |name: &str| match name {
            "alpha-skill" => Some("/AlphaSkill".to_string()),
            _ => None,
        };
        assert_eq!(
            replace_skill_references_in_command("/alpha-skill/SKILL.md", &resolve),
            "/AlphaSkill/SKILL.md"
        );
    }

    #[test]
    fn resolver_receives_name_with_original_case() {
        let resolve = |name: &str| match name {
            "Alpha-Skill" => Some(format!("<{name}>")),
            _ => None,
        };
        assert_eq!(
            replace_skill_references_in_command("/Alpha-Skill", &resolve),
            "<Alpha-Skill>"
        );
    }

    #[test]
    fn replacement_text_is_not_rescanned() {
        let resolve = |name: &str| match name {
            "alpha-skill" => Some("/beta-skill".to_string()),
            "beta-skill" => Some("REPLACED-TWICE".to_string()),
            _ => None,
        };
        assert_eq!(
            replace_skill_references_in_command("/alpha-skill", &resolve),
            "/beta-skill"
        );
    }

    #[test]
    fn non_ascii_content_around_tokens_is_preserved() {
        let resolve = |name: &str| match name {
            "alpha-skill" => Some("/AlphaSkill".to_string()),
            _ => None,
        };
        assert_eq!(
            replace_skill_references_in_command("café → /alpha-skill ←", &resolve),
            "café → /AlphaSkill ←"
        );
    }

    #[test]
    fn project_label_prefers_alias() {
        // Python test_project_label_alias.
        assert_eq!(
            project_label(Path::new("/work/p1"), Some("My Legacy Project")),
            "My Legacy Project"
        );
        // Empty alias behaves as no alias (clean-slate divergence).
        assert_eq!(project_label(Path::new("/work/p1"), Some("")), "p1");
    }

    #[test]
    fn project_label_agents_skills_path_is_root_folder_name() {
        // Python test_project_label_standard / test_project_label_cleaning.
        assert_eq!(
            project_label(Path::new("/work/my-project/.agents/skills"), None),
            "my-project"
        );
        assert_eq!(
            project_label(Path::new("/work/my-project/subdir/.agents/skills"), None),
            "subdir"
        );
    }

    #[test]
    fn project_label_plain_root_falls_back_to_folder_name() {
        // Clean-slate divergence documented on the function: Python
        // rendered this as "p1 (.)".
        assert_eq!(project_label(Path::new("/work/p1"), None), "p1");
    }

    #[test]
    fn project_label_other_markers_and_deeper_bases() {
        // Python only special-cases the ".agents/skills" base; a
        // ".codex/skills" base renders as "<root> (<base>)".
        assert_eq!(
            project_label(Path::new("/work/proj/.codex/skills"), None),
            "proj (.codex/skills)"
        );
        // Base below the root that is not exactly ".agents/skills"
        // renders as "<root> (<base>)", as in Python.
        assert_eq!(
            project_label(Path::new("/work/p/.agents/skills/extra"), None),
            "p (.agents/skills/extra)"
        );
    }

    #[test]
    fn project_root_truncates_at_marker_in_python_priority_order() {
        // Python checks ".agents" before ".codex" regardless of
        // position: the root is truncated at .agents even though
        // .codex appears earlier in this path.
        assert_eq!(
            project_root_for_project(Path::new("/p/.codex/y/.agents/skills")),
            PathBuf::from("/p/.codex/y")
        );
        assert_eq!(
            project_root_for_project(Path::new("/p/plain")),
            PathBuf::from("/p/plain")
        );
    }

    #[test]
    fn skill_base_relative_is_posix_relative_to_root() {
        assert_eq!(
            skill_base_relative(Path::new("/work/my-project/.agents/skills")),
            ".agents/skills"
        );
        assert_eq!(skill_base_relative(Path::new("/work/p1")), "");
    }
}
