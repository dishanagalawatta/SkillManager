//! Surgical git-sync planning by content comparison (lane 02c, spec F6).
//!
//! This module only *plans*: given discovered skills and a destination
//! project, it classifies each skill as [`SyncAction::UpToDate`],
//! [`SyncAction::Stale`], or [`SyncAction::MissingDest`] by comparing
//! file contents. It needs no git access at all — the `GitPort` staleness
//! classification (per-repo dirty/changed state) and the confirmed
//! execution step are later concerns; the plan produced here is what
//! the review dialog confirms before anything is copied.
//!
//! Comparison policy (deliberate, documented):
//!
//! * Files are compared by **relative path + FNV-1a hash** of contents
//!   (see [`fnv1a_file`]). The comparison covers every file under the
//!   source dir recursively, excluding entries named `.git` and
//!   `__pycache__` at any depth — the same exclusion rule the copier
//!   applies when deploying ([`crate::copier`]), so a deployed tree and
//!   a planned tree agree on what counts as skill content.
//! * **Extra-file policy:** a file present in the destination but not
//!   in the source (outside the exclusions) makes the entry
//!   [`SyncAction::Stale`]. The destination has diverged from the
//!   source, so the confirming UI/executor must surface the divergence
//!   rather than silently merge or delete. (Tests pin this policy.)
//! * Empty directories carry no content and do not affect the action.
//! * Symlinked directories are not descended into (cycle safety);
//!   symlinked files are hashed through the link.
//! * Output order is exactly the input order — deterministic for enum
//!   equality in tests and stable for the review dialog.
//! * Any unreadable source aborts the whole plan with a typed
//!   [`SyncError`]; there is no partial plan. A missing destination
//!   *project* is not an error — every entry is simply `MissingDest`.
//!   (Unlike the copier's deploy, which refuses a missing project
//!   because it writes; planning only reads.)

use crate::copier::skills_dir_for_project;
use sm_domain::SkillMeta;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Hash a file's contents with FNV-1a (64-bit), reading in chunks.
///
/// FNV-1a is a *stable, non-cryptographic* hash: fast, deterministic
/// across runs/platforms (no randomised seed — unlike
/// `std::collections::hash_map::DefaultHasher`), and entirely adequate
/// for change detection. It is **not** a security or integrity check:
/// collisions are constructible, so hash equality must never be treated
/// as proof against tampering — only as "probably unchanged".
pub fn fnv1a_file(path: &Path) -> io::Result<u64> {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    let mut hash = OFFSET_BASIS;
    let mut file = fs::File::open(path)?;
    let mut buffer = [0u8; 8192];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        for &byte in &buffer[..read] {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(PRIME);
        }
    }
    Ok(hash)
}

/// What the planner decided about one skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncAction {
    /// Source and destination trees have identical file sets (modulo
    /// exclusions) with identical contents.
    UpToDate,
    /// At least one file differs, is missing from the destination, or
    /// the destination holds an extra file (see module extra-file
    /// policy).
    Stale,
    /// The destination directory does not exist yet.
    MissingDest,
}

/// One skill's sync plan entry.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncEntry {
    pub skill: SkillMeta,
    /// Directory containing the skill's `SKILL.md`
    /// (`skill.canonical_path.parent()`).
    pub source_dir: PathBuf,
    /// `<dest_project>/.agents/skills/<source folder name>`.
    pub dest_dir: PathBuf,
    pub action: SyncAction,
}

/// Typed failures for sync planning. Nothing here panics.
#[derive(Debug, Error)]
pub enum SyncError {
    #[error("skill path has no source directory: {0}")]
    InvalidSkillPath(PathBuf),
    #[error("source skill directory does not exist: {0}")]
    SourceMissing(PathBuf),
    #[error("source skill path is not a directory: {0}")]
    SourceNotDirectory(PathBuf),
    #[error("cannot read {path}: {source}")]
    Unreadable {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// Manual equality (see [`crate::packages::PackageError`]): the
/// `Unreadable` variant compares path + error kind/OS error.
impl PartialEq for SyncError {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::InvalidSkillPath(a), Self::InvalidSkillPath(b))
            | (Self::SourceMissing(a), Self::SourceMissing(b))
            | (Self::SourceNotDirectory(a), Self::SourceNotDirectory(b)) => a == b,
            (
                Self::Unreadable {
                    path: pa,
                    source: sa,
                },
                Self::Unreadable {
                    path: pb,
                    source: sb,
                },
            ) => pa == pb && sa.kind() == sb.kind() && sa.raw_os_error() == sb.raw_os_error(),
            _ => false,
        }
    }
}

/// Entry names never compared, at any depth — the copier's exclusion
/// rule (`copier::COPY_EXCLUDED`, private there), mirrored here so
/// deployed trees and sync plans agree on what is skill content.
const SYNC_EXCLUDED: [&str; 2] = [".git", "__pycache__"];

/// Plan a surgical sync of `skills` into `dest_project`: one
/// [`SyncEntry`] per skill, in input order.
///
/// The source dir is `skill.canonical_path.parent()` (the `SKILL.md`
/// file-path convention from discovery) and the destination is
/// `<dest_project>/.agents/skills/<source folder name>` via
/// [`skills_dir_for_project`]. Errors abort the whole plan — see the
/// module docs for the comparison and extra-file policies.
pub fn plan_surgical_sync(
    skills: &[SkillMeta],
    dest_project: &Path,
) -> Result<Vec<SyncEntry>, SyncError> {
    let mut entries = Vec::with_capacity(skills.len());
    for skill in skills {
        let source_dir = skill.canonical_path.parent().map(Path::to_path_buf);
        let folder_name = source_dir
            .as_deref()
            .and_then(|dir| dir.file_name().map(|n| n.to_os_string()));
        let (Some(source_dir), Some(folder_name)) = (source_dir, folder_name) else {
            return Err(SyncError::InvalidSkillPath(skill.canonical_path.clone()));
        };
        let dest_dir = skills_dir_for_project(dest_project).join(folder_name);

        // Validate + inventory the source first: an unreadable source
        // aborts the plan rather than being planned around.
        let source_meta = match fs::metadata(&source_dir) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(SyncError::SourceMissing(source_dir));
            }
            Err(e) => {
                return Err(SyncError::Unreadable {
                    path: source_dir,
                    source: e,
                });
            }
        };
        if !source_meta.is_dir() {
            return Err(SyncError::SourceNotDirectory(source_dir));
        }
        let source_files = collect_files(&source_dir)?;

        let action = classify(&source_files, &dest_dir)?;
        entries.push(SyncEntry {
            skill: skill.clone(),
            source_dir,
            dest_dir,
            action,
        });
    }
    Ok(entries)
}

/// Classify one skill by comparing its inventoried source files against
/// the destination tree.
fn classify(
    source_files: &BTreeMap<PathBuf, PathBuf>,
    dest_dir: &Path,
) -> Result<SyncAction, SyncError> {
    match dest_dir.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(SyncAction::MissingDest);
        }
        Err(e) => {
            return Err(SyncError::Unreadable {
                path: dest_dir.to_path_buf(),
                source: e,
            });
        }
        Ok(_) => {}
    }
    // Present but not a usable directory (plain file, broken symlink,
    // symlink to a file): the destination has diverged -> Stale, not an
    // error. `metadata` follows links, so a symlink-mode deploy (link
    // to a directory) still compares through the link.
    let dest_is_dir = fs::metadata(dest_dir).is_ok_and(|m| m.is_dir());
    if !dest_is_dir {
        return Ok(SyncAction::Stale);
    }

    let dest_files = collect_files(dest_dir)?;
    if source_files.keys().eq(dest_files.keys()) {
        // Same relative file set: decide by content. Missing/extra
        // files (either direction) never reach here — set inequality
        // above already classified them Stale.
        for (rel, source_path) in source_files {
            let Some(dest_path) = dest_files.get(rel) else {
                return Ok(SyncAction::Stale);
            };
            let source_hash = fnv1a_file(source_path).map_err(|e| SyncError::Unreadable {
                path: source_path.clone(),
                source: e,
            })?;
            let dest_hash = fnv1a_file(dest_path).map_err(|e| SyncError::Unreadable {
                path: dest_path.clone(),
                source: e,
            })?;
            if source_hash != dest_hash {
                return Ok(SyncAction::Stale);
            }
        }
        Ok(SyncAction::UpToDate)
    } else {
        Ok(SyncAction::Stale)
    }
}

/// Inventory every non-excluded file under `root`, keyed by relative
/// path (sorted — `BTreeMap` — so comparisons are deterministic).
fn collect_files(root: &Path) -> Result<BTreeMap<PathBuf, PathBuf>, SyncError> {
    let mut out = BTreeMap::new();
    collect_into(root, Path::new(""), &mut out)?;
    Ok(out)
}

fn collect_into(
    dir: &Path,
    rel_prefix: &Path,
    out: &mut BTreeMap<PathBuf, PathBuf>,
) -> Result<(), SyncError> {
    let entries = fs::read_dir(dir).map_err(|e| SyncError::Unreadable {
        path: dir.to_path_buf(),
        source: e,
    })?;
    for entry in entries {
        let entry = entry.map_err(|e| SyncError::Unreadable {
            path: dir.to_path_buf(),
            source: e,
        })?;
        let name = entry.file_name();
        if SYNC_EXCLUDED.iter().any(|excluded| name == *excluded) {
            continue;
        }
        let path = entry.path();
        let rel = rel_prefix.join(&name);
        // `DirEntry::file_type` does not follow symlinks: symlinked
        // directories fall into the file branch (and will fail hashing
        // as unreadable rather than recursing into a cycle), real
        // directories recurse, everything else is a file entry.
        let file_type = entry.file_type().map_err(|e| SyncError::Unreadable {
            path: path.clone(),
            source: e,
        })?;
        if file_type.is_dir() {
            collect_into(&path, &rel, out)?;
        } else {
            out.insert(rel, path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_domain::SkillId;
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
                "sm-core-gitsync-{label}-{}-{nanos}-{seq}",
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

    /// A skill whose source dir is `<root>/library/<folder>`.
    fn make_skill(tree: &TempTree, folder: &str) -> SkillMeta {
        let source_dir = tree.root().join("library").join(folder);
        SkillMeta {
            id: SkillId::new(),
            canonical_path: source_dir.join("SKILL.md"),
            name: folder.to_string(),
            description: String::new(),
            project_id: None,
            version: None,
            tags: Vec::new(),
            category: String::new(),
        }
    }

    /// The deployed counterpart of a source folder under `project`.
    fn dest_of(project: &Path, folder: &str) -> PathBuf {
        project.join(".agents/skills").join(folder)
    }

    /// Plant a two-file source skill (`SKILL.md` + `docs/guide.md`).
    fn plant_source(tree: &TempTree, folder: &str) {
        tree.write(&format!("library/{folder}/SKILL.md"), "# Skill\n\nBody.\n");
        tree.write(&format!("library/{folder}/docs/guide.md"), "guide v1\n");
    }

    /// Plant the project root directory (empty of deployed skills).
    fn plant_project(tree: &TempTree) -> PathBuf {
        let project = tree.root().join("project");
        std::fs::create_dir_all(&project).unwrap();
        project
    }

    #[test]
    fn fnv1a_matches_known_vectors() {
        let tree = TempTree::new("fnv");
        // Empty input hashes to the FNV offset basis itself.
        let empty = tree.write("empty.bin", "");
        assert_eq!(fnv1a_file(&empty).unwrap(), 0xcbf2_9ce4_8422_2325);
        // Canonical FNV-1a/64 test vectors.
        let a = tree.write("a.bin", "a");
        assert_eq!(fnv1a_file(&a).unwrap(), 0xaf63_dc4c_8601_ec8c);
        let foobar = tree.write("foobar.bin", "foobar");
        assert_eq!(fnv1a_file(&foobar).unwrap(), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn identical_trees_are_up_to_date() {
        let tree = TempTree::new("uptodate");
        plant_source(&tree, "alpha");
        let project = plant_project(&tree);
        // Deploy an identical copy by hand.
        tree.write(
            "project/.agents/skills/alpha/SKILL.md",
            "# Skill\n\nBody.\n",
        );
        tree.write("project/.agents/skills/alpha/docs/guide.md", "guide v1\n");

        let skill = make_skill(&tree, "alpha");
        let entries = plan_surgical_sync(std::slice::from_ref(&skill), &project).unwrap();

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].action, SyncAction::UpToDate);
        assert_eq!(entries[0].source_dir, tree.root().join("library/alpha"));
        assert_eq!(entries[0].dest_dir, dest_of(&project, "alpha"));
        assert_eq!(entries[0].skill.canonical_path, skill.canonical_path);
    }

    #[test]
    fn one_edited_file_is_stale() {
        let tree = TempTree::new("edited");
        plant_source(&tree, "alpha");
        let project = plant_project(&tree);
        tree.write(
            "project/.agents/skills/alpha/SKILL.md",
            "# Skill\n\nBody.\n",
        );
        // Only this file's content differs from the source.
        tree.write(
            "project/.agents/skills/alpha/docs/guide.md",
            "guide v2 EDITED\n",
        );

        let skill = make_skill(&tree, "alpha");
        let entries = plan_surgical_sync(std::slice::from_ref(&skill), &project).unwrap();

        assert_eq!(entries[0].action, SyncAction::Stale);
    }

    #[test]
    fn missing_dest_is_missing_dest() {
        let tree = TempTree::new("missingdest");
        plant_source(&tree, "alpha");
        let project = plant_project(&tree);
        // No .agents/skills/alpha at all.
        assert!(!dest_of(&project, "alpha").symlink_metadata().is_ok());

        let skill = make_skill(&tree, "alpha");
        let entries = plan_surgical_sync(std::slice::from_ref(&skill), &project).unwrap();

        assert_eq!(entries[0].action, SyncAction::MissingDest);
    }

    #[test]
    fn extra_file_in_dest_is_stale_per_documented_policy() {
        let tree = TempTree::new("extra");
        plant_source(&tree, "alpha");
        let project = plant_project(&tree);
        tree.write(
            "project/.agents/skills/alpha/SKILL.md",
            "# Skill\n\nBody.\n",
        );
        tree.write("project/.agents/skills/alpha/docs/guide.md", "guide v1\n");
        // Dest-only file: divergence -> Stale (documented policy).
        tree.write(
            "project/.agents/skills/alpha/local-notes.txt",
            "mine only\n",
        );

        let skill = make_skill(&tree, "alpha");
        let entries = plan_surgical_sync(std::slice::from_ref(&skill), &project).unwrap();

        assert_eq!(entries[0].action, SyncAction::Stale);
    }

    #[test]
    fn file_missing_from_dest_is_stale() {
        let tree = TempTree::new("missingfile");
        plant_source(&tree, "alpha");
        let project = plant_project(&tree);
        // Deployed copy lacks docs/guide.md.
        tree.write(
            "project/.agents/skills/alpha/SKILL.md",
            "# Skill\n\nBody.\n",
        );

        let skill = make_skill(&tree, "alpha");
        let entries = plan_surgical_sync(std::slice::from_ref(&skill), &project).unwrap();

        assert_eq!(entries[0].action, SyncAction::Stale);
    }

    #[test]
    fn git_and_pycache_contents_are_ignored_on_both_sides() {
        let tree = TempTree::new("excluded");
        plant_source(&tree, "alpha");
        let project = plant_project(&tree);
        tree.write(
            "project/.agents/skills/alpha/SKILL.md",
            "# Skill\n\nBody.\n",
        );
        tree.write("project/.agents/skills/alpha/docs/guide.md", "guide v1\n");
        // Clutter that must not affect the classification, either side.
        tree.write("project/.agents/skills/alpha/.git/config", "git-config\n");
        tree.write("project/.agents/skills/alpha/__pycache__/mod.pyc", "pyc\n");
        tree.write("library/alpha/.git/objects/blob", "blob\n");
        tree.write("library/alpha/__pycache__/mod.pyc", "pyc\n");
        tree.write("library/alpha/docs/.git/inner", "inner\n");

        let skill = make_skill(&tree, "alpha");
        let entries = plan_surgical_sync(std::slice::from_ref(&skill), &project).unwrap();

        assert_eq!(entries[0].action, SyncAction::UpToDate);
    }

    #[test]
    fn output_order_matches_input_order() {
        let tree = TempTree::new("order");
        plant_source(&tree, "alpha");
        plant_source(&tree, "beta");
        let project = plant_project(&tree);
        // Only beta is deployed (identical); alpha is missing entirely.
        tree.write("project/.agents/skills/beta/SKILL.md", "# Skill\n\nBody.\n");
        tree.write("project/.agents/skills/beta/docs/guide.md", "guide v1\n");

        let beta = make_skill(&tree, "beta");
        let alpha = make_skill(&tree, "alpha");
        let entries = plan_surgical_sync(&[beta, alpha], &project).unwrap();

        assert_eq!(entries.len(), 2);
        // Input order (beta first), not alphabetical or discovery order.
        assert_eq!(entries[0].skill.name, "beta");
        assert_eq!(entries[0].action, SyncAction::UpToDate);
        assert_eq!(entries[1].skill.name, "alpha");
        assert_eq!(entries[1].action, SyncAction::MissingDest);
    }

    #[test]
    fn missing_source_dir_is_typed_error() {
        let tree = TempTree::new("missingsource");
        let project = plant_project(&tree);
        // SkillMeta points at a source dir that was never planted.
        let skill = make_skill(&tree, "ghost");

        let err = plan_surgical_sync(&[skill], &project).unwrap_err();

        assert_eq!(
            err,
            SyncError::SourceMissing(tree.root().join("library/ghost"))
        );
    }

    #[test]
    fn skill_path_without_folder_name_is_typed_error() {
        let tree = TempTree::new("badpath");
        let project = plant_project(&tree);
        // A bare file name has an empty parent -> no folder name.
        let skill = SkillMeta {
            id: SkillId::new(),
            canonical_path: PathBuf::from("SKILL.md"),
            name: "alpha".to_string(),
            description: String::new(),
            project_id: None,
            version: None,
            tags: Vec::new(),
            category: String::new(),
        };

        let err = plan_surgical_sync(&[skill], &project).unwrap_err();

        assert_eq!(err, SyncError::InvalidSkillPath(PathBuf::from("SKILL.md")));
    }
}
