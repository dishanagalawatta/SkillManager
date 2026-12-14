//! Directory discovery: walk a root tree and extract every `SKILL.md`.
//!
//! Scanner policy (documented because the Python scanner made it implicitly
//! in several places):
//! * the file name must be exactly [`SKILL_FILENAME`] (`SKILL.md`,
//!   case-sensitive) — see `parsing::SKILL_FILENAME`;
//! * `.gitignore` (and `.ignore`, global git excludes) are honoured via the
//!   `ignore` crate, including nested files, and they apply even outside a
//!   git repository (`require_git(false)` — Python's `load_ignore_spec`
//!   applied the root `.gitignore` unconditionally);
//! * hidden entries are *not* skipped (`hidden(false)`) because real skills
//!   live under `.agents/skills/` — `.agents` is a hidden directory;
//! * `.git/` directories are never descended into;
//! * symlinked directories are not followed, but a symlinked `SKILL.md`
//!   file itself is read through the link;
//! * parents' ignore files above `root` are honoured (the `ignore` crate
//!   default) — point `root` at the project/source directory whose ignore
//!   rules should govern the scan.
//!
//! Unlike Python, `.gitignore` handling is the full gitignore semantics
//! from the `ignore` crate (nested files, negations, directory patterns),
//! not only the root file's patterns. Ignore-spec parity with Python's
//! `quick_copy.load_ignore_spec` is a later integration concern if a
//! behaviour corpus proves a difference that matters.
//!
//! Output is deterministic: skills are sorted by `canonical_path` (and
//! de-duplicated on it), warnings are sorted by `(path, message)`, even
//! though the walk itself is single-threaded for now. A future parallel
//! walk must preserve this ordering contract (see the lane report risk).
//! Broken or unreadable files never fail the scan: they become
//! [`DiscoveryWarning`]s and scanning continues.
//!
//! [`discover_skills_detailed`] additionally retains each skill's parsed
//! frontmatter and body ([`DiscoveredSkill`]) so the store lane can
//! populate tags/version and the FTS `body_text` without re-reading files;
//! [`discover_skills`] is a projection of that detailed scan.

use crate::parsing::{
    SKILL_FILENAME, SkillFrontmatter, parse_skill_markdown, skill_meta_from_parsed,
};
use ignore::WalkBuilder;
use sm_domain::SkillMeta;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// One non-fatal problem found during a scan (unreadable directory,
/// unreadable file, unparseable `SKILL.md`, …).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryWarning {
    pub path: PathBuf,
    pub message: String,
}

/// Result of a discovery scan: the extracted skills plus everything that
/// went wrong along the way. `skills` is sorted by `canonical_path`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DiscoveryOutcome {
    pub skills: Vec<SkillMeta>,
    pub warnings: Vec<DiscoveryWarning>,
}

/// One fully discovered skill: the inventory metadata plus the rich data
/// `SkillMeta` cannot carry. The store lane persists `frontmatter`
/// tags/version (and the FTS `body_text` from `body`) from this without
/// re-reading the file.
#[derive(Debug, Clone, PartialEq)]
pub struct DiscoveredSkill {
    pub meta: SkillMeta,
    pub frontmatter: SkillFrontmatter,
    pub body: String,
}

/// Result of a detailed discovery scan: like [`DiscoveryOutcome`] but each
/// skill carries its frontmatter and body. `skills` is sorted by
/// `meta.canonical_path`; warnings behave exactly as in [`discover_skills`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DetailedDiscoveryOutcome {
    pub skills: Vec<DiscoveredSkill>,
    pub warnings: Vec<DiscoveryWarning>,
}

fn default_home_cwd() -> (PathBuf, PathBuf) {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    let home = dirs::home_dir().unwrap_or_else(|| cwd.clone());
    (home, cwd)
}

/// Discover skills under `root` using the process home/cwd for
/// canonicalisation (see [`discover_skills_with_context`]).
///
/// This is a projection of [`discover_skills_detailed`]: same walk, same
/// sorting, same warnings — only the per-skill frontmatter/body are dropped.
pub fn discover_skills(root: &Path) -> DiscoveryOutcome {
    let (home, cwd) = default_home_cwd();
    meta_outcome(discover_skills_detailed_with_context(root, &home, &cwd))
}

/// Discover skills under `root`, canonicalising paths against the given
/// `home`/`cwd` (the testable core of [`discover_skills`]).
///
/// `root` may be a directory (walked recursively) or a single `SKILL.md`
/// file. A missing/unreadable root yields an empty scan with one warning,
/// never an error return.
pub fn discover_skills_with_context(root: &Path, home: &Path, cwd: &Path) -> DiscoveryOutcome {
    meta_outcome(discover_skills_detailed_with_context(root, home, cwd))
}

/// Discover skills under `root` with frontmatter and body retained per
/// skill, using the process home/cwd for canonicalisation (see
/// [`discover_skills_detailed_with_context`]).
pub fn discover_skills_detailed(root: &Path) -> DetailedDiscoveryOutcome {
    let (home, cwd) = default_home_cwd();
    discover_skills_detailed_with_context(root, &home, &cwd)
}

/// Detailed counterpart of [`discover_skills_with_context`]: same walk,
/// sorting, and warning semantics, but each result is a [`DiscoveredSkill`]
/// carrying its parsed frontmatter and body alongside the metadata.
pub fn discover_skills_detailed_with_context(
    root: &Path,
    home: &Path,
    cwd: &Path,
) -> DetailedDiscoveryOutcome {
    let mut skills: Vec<DiscoveredSkill> = Vec::new();
    let mut warnings: Vec<DiscoveryWarning> = Vec::new();

    let metadata = match std::fs::metadata(root) {
        Ok(metadata) => metadata,
        Err(e) => {
            warnings.push(DiscoveryWarning {
                path: root.to_path_buf(),
                message: format!("scan root is not accessible: {e}"),
            });
            return finish(skills, warnings);
        }
    };

    if metadata.is_file() {
        if root.file_name() == Some(OsStr::new(SKILL_FILENAME)) {
            process_candidate(root, home, cwd, &mut skills, &mut warnings);
        } else {
            warnings.push(DiscoveryWarning {
                path: root.to_path_buf(),
                message: format!("scan root file is not named {SKILL_FILENAME}"),
            });
        }
        return finish(skills, warnings);
    }

    if !metadata.is_dir() {
        warnings.push(DiscoveryWarning {
            path: root.to_path_buf(),
            message: "scan root is neither a file nor a directory".to_string(),
        });
        return finish(skills, warnings);
    }

    let mut builder = WalkBuilder::new(root);
    builder
        .standard_filters(true)
        .hidden(false)
        .parents(true)
        .ignore(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .require_git(false)
        .follow_links(false)
        .sort_by_file_path(|a, b| a.cmp(b))
        .filter_entry(|entry| {
            // Never descend into VCS internals, whatever the ignore files say.
            let is_git_dir = entry.file_type().is_some_and(|t| t.is_dir())
                && entry.file_name() == OsStr::new(".git");
            !is_git_dir
        });

    for entry in builder.build() {
        match entry {
            Err(e) => warnings.push(DiscoveryWarning {
                path: error_path(&e, root),
                message: format!("walk error: {e}"),
            }),
            Ok(entry) => {
                if entry.file_name() != OsStr::new(SKILL_FILENAME) {
                    continue;
                }
                let path = entry.path();
                // `is_file` follows a symlinked SKILL.md; directories named
                // SKILL.md are excluded by the same check.
                if !path.is_file() {
                    continue;
                }
                process_candidate(path, home, cwd, &mut skills, &mut warnings);
            }
        }
    }

    finish(skills, warnings)
}

/// Drop the rich per-skill data, keeping only the metadata rows.
fn meta_outcome(detailed: DetailedDiscoveryOutcome) -> DiscoveryOutcome {
    DiscoveryOutcome {
        skills: detailed.skills.into_iter().map(|d| d.meta).collect(),
        warnings: detailed.warnings,
    }
}

/// Best-effort path extraction from an `ignore` walk error (the crate
/// exposes no `path()` accessor on `Error`), falling back to the scan root.
fn error_path(error: &ignore::Error, fallback: &Path) -> PathBuf {
    match error {
        ignore::Error::WithPath { path, .. } => path.clone(),
        ignore::Error::Loop { child, .. } => child.clone(),
        ignore::Error::WithLineNumber { err, .. } => error_path(err, fallback),
        ignore::Error::Partial(errors) => errors
            .first()
            .map_or_else(|| fallback.to_path_buf(), |e| error_path(e, fallback)),
        _ => fallback.to_path_buf(),
    }
}

fn process_candidate(
    path: &Path,
    home: &Path,
    cwd: &Path,
    skills: &mut Vec<DiscoveredSkill>,
    warnings: &mut Vec<DiscoveryWarning>,
) {
    let content = match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(e) => {
            warnings.push(DiscoveryWarning {
                path: path.to_path_buf(),
                message: format!("failed to read {SKILL_FILENAME}: {e}"),
            });
            return;
        }
    };
    let parsed = match parse_skill_markdown(&content) {
        Ok(parsed) => parsed,
        Err(e) => {
            warnings.push(DiscoveryWarning {
                path: path.to_path_buf(),
                message: format!("failed to parse {SKILL_FILENAME}: {e}"),
            });
            return;
        }
    };
    match skill_meta_from_parsed(&parsed, path, home, cwd) {
        Ok(meta) => skills.push(DiscoveredSkill {
            meta,
            frontmatter: parsed.frontmatter,
            body: parsed.body,
        }),
        Err(e) => warnings.push(DiscoveryWarning {
            path: path.to_path_buf(),
            message: format!("failed to extract skill metadata: {e}"),
        }),
    }
}

/// Enforce the deterministic-output contract: sort skills by canonical
/// path (de-duplicating on it) and sort/deduplicate warnings.
fn finish(
    mut skills: Vec<DiscoveredSkill>,
    mut warnings: Vec<DiscoveryWarning>,
) -> DetailedDiscoveryOutcome {
    skills.sort_by(|a, b| {
        a.meta
            .canonical_path
            .cmp(&b.meta.canonical_path)
            .then_with(|| a.meta.name.cmp(&b.meta.name))
    });
    skills.dedup_by(|a, b| a.meta.canonical_path == b.meta.canonical_path);
    warnings.sort_by(|a, b| a.path.cmp(&b.path).then_with(|| a.message.cmp(&b.message)));
    warnings.dedup();
    DetailedDiscoveryOutcome { skills, warnings }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// Unique temp subtree per test, removed on drop.
    struct TempTree(PathBuf);

    impl TempTree {
        fn new(label: &str) -> Self {
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let dir = std::env::temp_dir().join(format!(
                "sm-core-discovery-{label}-{}-{nanos}-{seq}",
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            TempTree(dir)
        }

        fn root(&self) -> &Path {
            &self.0
        }

        fn write(&self, rel: &str, content: &str) -> PathBuf {
            let path = self.0.join(rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(&path, content).unwrap();
            path
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn skill_doc(name: &str, description: &str) -> String {
        format!("---\nname: {name}\ndescription: {description}\n---\n# {name}\n\nBody.\n")
    }

    fn names(outcome: &DiscoveryOutcome) -> Vec<String> {
        outcome.skills.iter().map(|s| s.name.clone()).collect()
    }

    #[test]
    fn discovers_tree_respecting_gitignore_and_exact_filename() {
        let tree = TempTree::new("tree");
        tree.write(".gitignore", "ignored-skill/\n");
        tree.write(
            "alpha/SKILL.md",
            &skill_doc("alpha-skill", "Alpha description."),
        );
        tree.write(
            "beta/SKILL.md",
            &skill_doc("beta-skill", "Beta description."),
        );
        // Hidden .agents tree must still be scanned.
        tree.write(
            ".agents/skills/hidden-skill/SKILL.md",
            &skill_doc("hidden-skill", "Hidden description."),
        );
        // gitignored — must not appear.
        tree.write(
            "ignored-skill/SKILL.md",
            &skill_doc("ignored-skill", "Should be skipped."),
        );
        // Broken frontmatter — warning, not a skill, scan continues.
        tree.write(
            "broken/SKILL.md",
            "---\nname: broken-skill\ndescription: never closed\n",
        );
        // Wrong filename case / wrong name — exact SKILL.md policy.
        tree.write(
            "alpha/skill.md",
            &skill_doc("lowercase-skill", "Wrong case."),
        );
        tree.write("alpha/README.md", &skill_doc("readme-skill", "Wrong name."));

        let outcome = discover_skills_with_context(
            tree.root(),
            &PathBuf::from("/home/test"),
            &PathBuf::from("/home/test/work"),
        );

        let mut found = names(&outcome);
        found.sort();
        assert_eq!(found, ["alpha-skill", "beta-skill", "hidden-skill"]);

        // Deterministic order: sorted by canonical_path.
        let paths: Vec<&PathBuf> = outcome.skills.iter().map(|s| &s.canonical_path).collect();
        let mut sorted = paths.clone();
        sorted.sort();
        assert_eq!(paths, sorted);

        // Exactly one warning (the broken file), pointing at it.
        assert_eq!(outcome.warnings.len(), 1, "{:?}", outcome.warnings);
        assert!(
            outcome.warnings[0]
                .path
                .ends_with(Path::new("broken").join("SKILL.md"))
        );
        assert!(
            outcome.warnings[0]
                .message
                .contains("missing closing frontmatter delimiter")
        );

        // Every discovered skill is unlinked from projects at this stage.
        assert!(outcome.skills.iter().all(|s| s.project_id.is_none()));
    }

    #[test]
    fn single_skill_file_root_is_discovered() {
        let tree = TempTree::new("single");
        let file = tree.write(
            "solo/SKILL.md",
            &skill_doc("solo-skill", "Solo description."),
        );
        let outcome = discover_skills_with_context(
            &file,
            &PathBuf::from("/home/test"),
            &PathBuf::from("/home/test/work"),
        );
        assert_eq!(names(&outcome), ["solo-skill"]);
        assert!(outcome.warnings.is_empty(), "{:?}", outcome.warnings);
    }

    #[test]
    fn missing_root_is_warning_not_error() {
        let tree = TempTree::new("missing");
        let missing = tree.root().join("does-not-exist");
        let outcome = discover_skills_with_context(
            &missing,
            &PathBuf::from("/home/test"),
            &PathBuf::from("/home/test/work"),
        );
        assert!(outcome.skills.is_empty());
        assert_eq!(outcome.warnings.len(), 1);
        assert_eq!(outcome.warnings[0].path, missing);
    }

    #[test]
    fn detailed_scan_carries_rich_frontmatter_and_body() {
        let tree = TempTree::new("detailed");
        tree.write(
            "rich/SKILL.md",
            include_str!("../tests/fixtures/rich-frontmatter.md"),
        );
        tree.write(
            "broken/SKILL.md",
            "---\nname: broken-skill\ndescription: never closed\n",
        );

        let home = PathBuf::from("/home/test");
        let cwd = PathBuf::from("/home/test/work");
        let detailed = discover_skills_detailed_with_context(tree.root(), &home, &cwd);

        assert_eq!(detailed.skills.len(), 1);
        let skill = &detailed.skills[0];
        assert_eq!(skill.meta.name, "rich-skill");
        assert!(
            skill
                .meta
                .canonical_path
                .ends_with(Path::new("rich").join("SKILL.md"))
        );
        // Rich data the store lane needs, without rescanning the file:
        assert_eq!(skill.frontmatter.version.as_deref(), Some("1.2.0"));
        assert_eq!(skill.frontmatter.tags, ["release", "changelog"]);
        assert!(
            skill
                .body
                .contains("Second section after a horizontal rule.")
        );

        // Warnings behave exactly as in the metadata-only scan…
        assert_eq!(detailed.warnings.len(), 1, "{:?}", detailed.warnings);
        assert!(
            detailed.warnings[0]
                .path
                .ends_with(Path::new("broken").join("SKILL.md"))
        );

        // …and `discover_skills` is the same scan projected to SkillMeta.
        let plain = discover_skills_with_context(tree.root(), &home, &cwd);
        let detailed_names: Vec<&str> = detailed
            .skills
            .iter()
            .map(|s| s.meta.name.as_str())
            .collect();
        assert_eq!(names(&plain), detailed_names);
        assert_eq!(plain.warnings, detailed.warnings);

        // The public (process-context) detailed entry point agrees.
        let via_root = discover_skills_detailed(tree.root());
        assert_eq!(via_root.skills.len(), 1);
        assert_eq!(
            via_root.skills[0].frontmatter.tags,
            ["release", "changelog"]
        );
    }

    #[test]
    fn fixture_tree_via_public_api_is_sorted_and_clean() {
        let tree = TempTree::new("api");
        tree.write("zeta/SKILL.md", &skill_doc("zeta", "Z description."));
        tree.write("alpha/SKILL.md", &skill_doc("alpha", "A description."));
        // Public entry point resolves home/cwd itself; temp paths are
        // already absolute, so canonicalisation is stable.
        let outcome = discover_skills(tree.root());
        assert_eq!(names(&outcome), ["alpha", "zeta"]);
        assert!(outcome.warnings.is_empty(), "{:?}", outcome.warnings);
    }
}
