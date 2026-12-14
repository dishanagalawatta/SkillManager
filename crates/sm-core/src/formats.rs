//! Per-client skill-reference formatting (pure string functions).
//!
//! Behaviour reference: Python `core/quick_copy.py`
//! (`CLIENT_FORMATS`, `format_project_skill_reference`) and
//! `core/skill_references.py` (the token shapes each format produces).
//! Python's `core/parsing/constants.py` holds no client table — the syntax
//! table lives in `format_project_skill_reference`, ported here:
//!
//! | Python `client_format` | Python output (`skill` = name/path) | [`ClientKind`] |
//! |---|---|---|
//! | `"Codex"` | `[$<name>](<skill_md_path>)` | [`ClientKind::Codex`] |
//! | `"Gemini CLI"` | `@<relative_path>` | [`ClientKind::GeminiCli`] |
//! | `"Antigravity"`, `"OpenCode"` | `/<name>` | [`ClientKind::Antigravity`], [`ClientKind::OpenCode`] |
//! | anything else (incl. `"Plain Text"`) | `<relative_path>` verbatim | [`ClientKind::ClaudeCode`], [`ClientKind::Cursor`] |
//!
//! Clean-slate notes / divergences:
//! * Python selected the format by free-form string, so typos silently
//!   fell through to the plain-path default. Here the format is an enum
//!   ([`ClientKind`]), making unknown formats unrepresentable; the only
//!   string boundary is [`ClientKind::from_python_name`] for values loaded
//!   from Python-era config, which yields `None` instead of guessing.
//! * `ClaudeCode`/`Cursor` had no dedicated Python branch: any string
//!   other than the four above took the plain-path default. They keep
//!   that default mapping (verbatim path) — documented here rather than
//!   inventing slash/`@` syntax Python never emitted for them. Python's
//!   `"Plain Text"` client is likewise the same default and is not a
//!   separate variant in the clean-slate client set.
//! * Python built the path-based formats from a project-relative path
//!   (`project_skill_relative_path`: `<base>/<folder>/SKILL.md`).
//!   [`format_reference`] is pure and embeds the caller-supplied
//!   `canonical_path` verbatim, so Python-identical Gemini/plain output
//!   requires passing that relative path; passing an absolute canonical
//!   path (e.g. `SkillMeta::canonical_path`) embeds it as-is. The Codex
//!   format matches Python exactly either way, since Python also
//!   embedded `skill_md_path` verbatim.
//! * Python fell back to the folder name when a skill had no `name`
//!   (`name or local_path.name`). Callers resolve `skill_name` before
//!   calling (discovery already applies the folder-name fallback).

/// A client ecosystem whose skill-reference syntax SkillManager can emit.
///
/// Variants are the six clients of the clean-slate product. See the
/// module docs for how each maps onto Python's
/// `format_project_skill_reference` branches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClientKind {
    ClaudeCode,
    Codex,
    Cursor,
    OpenCode,
    GeminiCli,
    Antigravity,
}

impl ClientKind {
    /// Every client kind, for iteration (menus, tests).
    pub const ALL: [ClientKind; 6] = [
        ClientKind::ClaudeCode,
        ClientKind::Codex,
        ClientKind::Cursor,
        ClientKind::OpenCode,
        ClientKind::GeminiCli,
        ClientKind::Antigravity,
    ];

    /// The display/config label Python used for this client
    /// (`quick_copy.CLIENT_FORMATS`), extended with `"Claude Code"` /
    /// `"Cursor"` for the two clients Python formatted via its default
    /// branch. [`ClientKind::from_python_name`] is the exact inverse.
    pub fn label(self) -> &'static str {
        match self {
            ClientKind::ClaudeCode => "Claude Code",
            ClientKind::Codex => "Codex",
            ClientKind::Cursor => "Cursor",
            ClientKind::OpenCode => "OpenCode",
            ClientKind::GeminiCli => "Gemini CLI",
            ClientKind::Antigravity => "Antigravity",
        }
    }

    /// Parse a Python-era `client_format` string (exact [`ClientKind::label`]
    /// match). Anything else — including Python's `"Plain Text"`, which has
    /// no clean-slate variant (see module docs) — returns `None`; this
    /// function never guesses, so a typo cannot silently become a format.
    pub fn from_python_name(name: &str) -> Option<ClientKind> {
        ClientKind::ALL
            .into_iter()
            .find(|kind| kind.label() == name)
    }
}

/// Format a reference to a skill for `client`, mirroring Python
/// `format_project_skill_reference` for a plain (non-command, non-snap)
/// skill:
///
/// * Codex — `[$<skill_name>](<canonical_path>)`
/// * OpenCode / Antigravity — `/<skill_name>`
/// * GeminiCli — `@<canonical_path>`
/// * ClaudeCode / Cursor — `<canonical_path>` verbatim (Python's
///   plain-text/default branch)
///
/// `canonical_path` is embedded verbatim (see module docs). An empty
/// `skill_name` is embedded as-is (`/`, `[$](…)`) — resolving a display
/// name (frontmatter name, then folder name) is the caller's job, as in
/// the Python fallback chain.
pub fn format_reference(skill_name: &str, canonical_path: &str, client: ClientKind) -> String {
    match client {
        ClientKind::Codex => format!("[${skill_name}]({canonical_path})"),
        ClientKind::OpenCode | ClientKind::Antigravity => format!("/{skill_name}"),
        ClientKind::GeminiCli => format!("@{canonical_path}"),
        ClientKind::ClaudeCode | ClientKind::Cursor => canonical_path.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed sample skill used by every per-client assertion:
    /// name `alpha-skill`, canonical path rooted in a `.agents/skills` tree.
    const NAME: &str = "alpha-skill";
    const CANONICAL: &str = "/home/test/.agents/skills/alpha-skill/SKILL.md";

    #[test]
    fn codex_format_is_markdown_link_with_dollar_name() {
        // Python test_format_project_skill_reference_codex:
        // "[$Test](/path/to/SKILL.md)".
        assert_eq!(
            format_reference(NAME, CANONICAL, ClientKind::Codex),
            "[$alpha-skill](/home/test/.agents/skills/alpha-skill/SKILL.md)"
        );
    }

    #[test]
    fn antigravity_format_is_slash_name() {
        // Python test_format_project_skill_reference_antigravity: "/TestSkill".
        assert_eq!(
            format_reference(NAME, CANONICAL, ClientKind::Antigravity),
            "/alpha-skill"
        );
    }

    #[test]
    fn opencode_format_is_slash_name() {
        // Python grouped "Antigravity" and "OpenCode" in one branch.
        assert_eq!(
            format_reference(NAME, CANONICAL, ClientKind::OpenCode),
            "/alpha-skill"
        );
    }

    #[test]
    fn gemini_format_is_at_path() {
        assert_eq!(
            format_reference(NAME, CANONICAL, ClientKind::GeminiCli),
            "@/home/test/.agents/skills/alpha-skill/SKILL.md"
        );
    }

    #[test]
    fn gemini_format_with_python_relative_path_matches_python() {
        // Python test_format_project_skill_reference_gemini:
        // skill_base_relative=".agents/skills", folder "test-skill"
        // -> "@.agents/skills/test-skill/SKILL.md".
        assert_eq!(
            format_reference(
                NAME,
                ".agents/skills/alpha-skill/SKILL.md",
                ClientKind::GeminiCli
            ),
            "@.agents/skills/alpha-skill/SKILL.md"
        );
    }

    #[test]
    fn claude_code_uses_plain_path_default() {
        // No dedicated Python branch: the default branch emitted the
        // relative path verbatim (here: the supplied canonical path).
        assert_eq!(
            format_reference(NAME, CANONICAL, ClientKind::ClaudeCode),
            "/home/test/.agents/skills/alpha-skill/SKILL.md"
        );
    }

    #[test]
    fn cursor_uses_plain_path_default() {
        assert_eq!(
            format_reference(NAME, CANONICAL, ClientKind::Cursor),
            "/home/test/.agents/skills/alpha-skill/SKILL.md"
        );
    }

    #[test]
    fn labels_round_trip_through_python_names() {
        for kind in ClientKind::ALL {
            assert_eq!(ClientKind::from_python_name(kind.label()), Some(kind));
        }
        assert_eq!(
            ClientKind::from_python_name("Gemini CLI"),
            Some(ClientKind::GeminiCli)
        );
        assert_eq!(
            ClientKind::from_python_name("Codex"),
            Some(ClientKind::Codex)
        );
    }

    #[test]
    fn unknown_and_plain_text_names_are_none_not_guessed() {
        // Typos must not silently become a format (Python's stringly
        // fall-through is exactly what the enum exists to prevent).
        assert_eq!(ClientKind::from_python_name("codex"), None);
        assert_eq!(ClientKind::from_python_name("Gemini"), None);
        assert_eq!(ClientKind::from_python_name(""), None);
        // "Plain Text" existed in Python's CLIENT_FORMATS but has no
        // clean-slate ClientKind variant (module docs).
        assert_eq!(ClientKind::from_python_name("Plain Text"), None);
    }

    #[test]
    fn empty_name_is_embedded_verbatim() {
        // Callers resolve the folder-name fallback; this function does
        // not invent one.
        assert_eq!(
            format_reference("", CANONICAL, ClientKind::Antigravity),
            "/"
        );
        assert_eq!(
            format_reference("", CANONICAL, ClientKind::Codex),
            format!("[$]({CANONICAL})")
        );
    }
}
