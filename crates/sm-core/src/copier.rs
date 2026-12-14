//! Deploy a skill folder into a project's `.agents/skills/` directory.
//!
//! Behaviour reference: Python `core/copier.py`
//! (`copy_skill_folders_to_projects`, `auto_detect_skills_dir`) and
//! `core/quick_copy.py` (`delete_project_skill_folders` validation).
//! Deliberate clean-slate differences:
//!
//! * Python merged into an existing destination (`dirs_exist_ok=True`);
//!   here an existing destination is a typed refusal — a deploy never
//!   overwrites silently. Callers that want an update remove first
//!   ([`remove_deployed`]) or use their own confirmed-overwrite flow.
//! * Python accepted a project path in several shapes (project root,
//!   `.agents`, or the skills dir itself) via `auto_detect_skills_dir`.
//!   Here `dest_project` is always the project *root* and the
//!   destination is always `<root>/.agents/skills/<folder>`; resolving
//!   other shapes is the caller's job (store lane).
//! * Python required nothing of the project path up front (it created
//!   directories as needed, including a missing project root). Here a
//!   missing/non-directory `dest_project` is refused
//!   ([`CopyError::InvalidProject`]) so a typo'd path cannot fabricate a
//!   project tree; the `.agents/skills` subtree itself is created.
//! * Copy mode excludes entries named `.git` and `__pycache__` at any
//!   depth (Python's `shutil.copytree` copied them). This is a
//!   documented divergence: deployed skill folders should not carry
//!   VCS internals or bytecode caches.
//!
//! Symlinks inside the source tree: copy mode follows them (a symlinked
//! file's content is copied; a symlinked directory is copied as a tree).
//! A broken symlink therefore fails the deploy with [`CopyError::Io`]
//! and the partial destination is rolled back. Sync (std fs only) in
//! this version; callers run it off the UI thread.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// How a skill is deployed into a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyMode {
    /// Clone the source tree (excluding `.git`/`__pycache__` entries).
    Copy,
    /// Create a symlink at the destination pointing at the source.
    Symlink,
}

/// Typed failures for deploy/removal. Nothing here panics; every refusal
/// (existing destination, unsafe removal path, …) is a variant callers
/// can match on.
#[derive(Debug, Error)]
pub enum CopyError {
    #[error("source skill directory does not exist: {0}")]
    SourceMissing(PathBuf),
    #[error("source skill path is not a directory: {0}")]
    SourceNotDirectory(PathBuf),
    #[error("source skill directory has no folder name: {0}")]
    SourceHasNoFolderName(PathBuf),
    #[error("destination project does not exist or is not a directory: {0}")]
    InvalidProject(PathBuf),
    #[error("destination already exists: {0}")]
    DestinationExists(PathBuf),
    #[error("deployed skill does not exist: {0}")]
    DestinationMissing(PathBuf),
    #[error("refusing to remove path outside a .agents/skills directory: {0}")]
    UnsafeRemovalPath(PathBuf),
    /// Storage-layer failures that are not the caller's input fault —
    /// e.g. EXDEV (`CrossesDevices`) while creating a symlink. Domain
    /// `Storage` errors at higher layers map from here.
    #[error("storage error: {0}")]
    Storage(String),
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
}

/// Manual equality: `io::Error` is not `PartialEq`/`Eq`, so `Io`
/// compares by kind and raw OS error — enough for tests to assert on
/// typed refusals without comparing messages.
impl PartialEq for CopyError {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::SourceMissing(a), Self::SourceMissing(b))
            | (Self::SourceNotDirectory(a), Self::SourceNotDirectory(b))
            | (Self::SourceHasNoFolderName(a), Self::SourceHasNoFolderName(b))
            | (Self::InvalidProject(a), Self::InvalidProject(b))
            | (Self::DestinationExists(a), Self::DestinationExists(b))
            | (Self::DestinationMissing(a), Self::DestinationMissing(b))
            | (Self::UnsafeRemovalPath(a), Self::UnsafeRemovalPath(b)) => a == b,
            (Self::Storage(a), Self::Storage(b)) => a == b,
            (Self::Io(a), Self::Io(b)) => {
                a.kind() == b.kind() && a.raw_os_error() == b.raw_os_error()
            }
            _ => false,
        }
    }
}

/// Entry names never copied in [`CopyMode::Copy`], at any depth.
const COPY_EXCLUDED: [&str; 2] = [".git", "__pycache__"];

/// Linux `EXDEV`. `io::ErrorKind::CrossesDevices` is not matched on
/// directly so this stays correct on every toolchain; the raw OS error
/// is the portable signal on the (Ubuntu-only) target.
const EXDEV: i32 = 18;

/// The skills directory for a project root: `<root>/.agents/skills`.
pub fn skills_dir_for_project(dest_project: &Path) -> PathBuf {
    dest_project.join(".agents").join("skills")
}

/// Deploy `source_dir` into `dest_project` under
/// `<dest_project>/.agents/skills/<source folder name>`.
///
/// * [`CopyMode::Copy`] clones the tree excluding `.git`/`__pycache__`.
/// * [`CopyMode::Symlink`] creates a symlink whose target is the
///   canonicalised source dir (so a relative `source_dir` cannot
///   produce a link that resolves relative to the skills dir).
///
/// Refusals (typed, never silent): source missing / not a directory /
/// unnamed (e.g. filesystem root), project missing / not a directory,
/// destination already present (a broken symlink counts as present —
/// existence is probed with `symlink_metadata`, which does not follow
/// the link). On a mid-copy I/O failure the partial destination tree
/// is removed before the error is returned.
///
/// Returns the destination path that was created.
pub fn deploy_skill(
    source_dir: &Path,
    dest_project: &Path,
    mode: CopyMode,
) -> Result<PathBuf, CopyError> {
    let source_meta = match fs::metadata(source_dir) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(CopyError::SourceMissing(source_dir.to_path_buf()));
        }
        Err(e) => return Err(CopyError::Io(e)),
    };
    if !source_meta.is_dir() {
        return Err(CopyError::SourceNotDirectory(source_dir.to_path_buf()));
    }
    let folder_name = source_dir
        .file_name()
        .ok_or_else(|| CopyError::SourceHasNoFolderName(source_dir.to_path_buf()))?;

    match fs::metadata(dest_project) {
        Ok(meta) if meta.is_dir() => {}
        _ => return Err(CopyError::InvalidProject(dest_project.to_path_buf())),
    }

    let skills_dir = skills_dir_for_project(dest_project);
    let dest = skills_dir.join(folder_name);
    if dest.symlink_metadata().is_ok() {
        return Err(CopyError::DestinationExists(dest));
    }

    fs::create_dir_all(&skills_dir)?;

    match mode {
        CopyMode::Copy => {
            // `create_dir` (not `create_dir_all`) so a destination that
            // appeared after the probe is an error, not a merge.
            match fs::create_dir(&dest) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    return Err(CopyError::DestinationExists(dest));
                }
                Err(e) => return Err(CopyError::Io(e)),
            }
            if let Err(e) = copy_tree(source_dir, &dest) {
                // Roll back the partial tree: a failed deploy must not
                // leave a half-copied skill that looks deployed.
                let _ = fs::remove_dir_all(&dest);
                return Err(e);
            }
            Ok(dest)
        }
        CopyMode::Symlink => {
            let target = fs::canonicalize(source_dir)?;
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(&target, &dest).map_err(|e| {
                    if e.raw_os_error() == Some(EXDEV) {
                        CopyError::Storage(format!(
                            "cannot symlink {} -> {}: {e}",
                            dest.display(),
                            target.display()
                        ))
                    } else {
                        CopyError::Io(e)
                    }
                })?;
            }
            #[cfg(not(unix))]
            {
                return Err(CopyError::Storage(format!(
                    "symlink deploy is unsupported on this platform: {}",
                    dest.display()
                )));
            }
            Ok(dest)
        }
    }
}

/// Remove a previously deployed skill at `dest`.
///
/// Safety guard: `dest` must be a direct child of a `.agents/skills`
/// directory (lexically: `<…>/.agents/skills/<name>`); anything else —
/// including the `.agents/skills` directory itself, a project root, or
/// an arbitrary path — is refused with
/// [`CopyError::UnsafeRemovalPath`] and nothing is touched. This
/// mirrors Python's `_delete_validation_error` parent check, tightened
/// to the one parent a deployment can legitimately have.
///
/// Removal never follows the deployed path itself: a symlink is
/// unlinked (`remove_file`), so its target's contents survive; a real
/// directory tree is removed recursively; a plain file is unlinked.
pub fn remove_deployed(dest: &Path) -> Result<(), CopyError> {
    // Rebuild from components so a trailing slash cannot smuggle a
    // symlink-to-directory past the type probe below (lstat with a
    // trailing slash resolves through the link on Linux).
    let cleaned: PathBuf = dest.components().collect();
    if !is_agents_skills_child(&cleaned) {
        return Err(CopyError::UnsafeRemovalPath(dest.to_path_buf()));
    }

    let meta = match cleaned.symlink_metadata() {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(CopyError::DestinationMissing(cleaned));
        }
        Err(e) => return Err(CopyError::Io(e)),
    };

    let file_type = meta.file_type();
    if file_type.is_symlink() || !file_type.is_dir() {
        fs::remove_file(&cleaned)?;
    } else {
        fs::remove_dir_all(&cleaned)?;
    }
    Ok(())
}

/// True when `dest` is `<…>/.agents/skills/<name>` (component-wise).
fn is_agents_skills_child(dest: &Path) -> bool {
    if dest.file_name().is_none() {
        return false;
    }
    let Some(parent) = dest.parent() else {
        return false;
    };
    let Some(grandparent) = parent.parent() else {
        return false;
    };
    parent.file_name().is_some_and(|n| n == "skills")
        && grandparent.file_name().is_some_and(|n| n == ".agents")
}

/// Recursively copy `src` into the already-created `dst`, skipping
/// [`COPY_EXCLUDED`] entries at any depth and following symlinks.
fn copy_tree(src: &Path, dst: &Path) -> Result<(), CopyError> {
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        if COPY_EXCLUDED.iter().any(|name| entry.file_name() == *name) {
            continue;
        }
        let from = entry.path();
        let to = dst.join(entry.file_name());
        // `metadata` follows symlinks: symlinked files copy their
        // content, symlinked directories copy as trees, broken links
        // fail the deploy (and the caller rolls back).
        if fs::metadata(&from)?.is_dir() {
            fs::create_dir(&to)?;
            copy_tree(&from, &to)?;
        } else {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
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
                "sm-core-copier-{label}-{}-{nanos}-{seq}",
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

    /// A source skill tree carrying the clutter copy mode must skip.
    fn make_source(tree: &TempTree) -> PathBuf {
        let src = tree.root().join("library").join("alpha-skill");
        tree.write("library/alpha-skill/SKILL.md", "# Alpha\n");
        tree.write("library/alpha-skill/docs/guide.md", "guide\n");
        tree.write("library/alpha-skill/.git/config", "git-config\n");
        tree.write("library/alpha-skill/.git/objects/blob", "blob\n");
        tree.write("library/alpha-skill/__pycache__/mod.pyc", "pyc\n");
        tree.write("library/alpha-skill/docs/.git/inner", "inner\n");
        tree.write("library/alpha-skill/docs/__pycache__/x.pyc", "pyc\n");
        src
    }

    fn make_project(tree: &TempTree) -> PathBuf {
        let project = tree.root().join("project");
        std::fs::create_dir_all(&project).unwrap();
        project
    }

    #[test]
    fn deploy_copy_clones_tree_excluding_git_and_pycache() {
        let tree = TempTree::new("copy");
        let src = make_source(&tree);
        let project = make_project(&tree);

        let dest = deploy_skill(&src, &project, CopyMode::Copy).unwrap();

        assert_eq!(dest, project.join(".agents/skills/alpha-skill"));
        assert_eq!(
            std::fs::read_to_string(dest.join("SKILL.md")).unwrap(),
            "# Alpha\n"
        );
        assert_eq!(
            std::fs::read_to_string(dest.join("docs/guide.md")).unwrap(),
            "guide\n"
        );
        // Excluded at the top level and nested.
        assert!(!dest.join(".git").symlink_metadata().is_ok());
        assert!(!dest.join("__pycache__").symlink_metadata().is_ok());
        assert!(!dest.join("docs/.git").symlink_metadata().is_ok());
        assert!(!dest.join("docs/__pycache__").symlink_metadata().is_ok());
        // Source is untouched by a copy deploy.
        assert!(src.join(".git/config").is_file());
    }

    #[test]
    fn deploy_refuses_to_overwrite_existing_destination() {
        let tree = TempTree::new("overwrite");
        let src = make_source(&tree);
        let project = make_project(&tree);

        let dest = deploy_skill(&src, &project, CopyMode::Copy).unwrap();
        let err = deploy_skill(&src, &project, CopyMode::Copy).unwrap_err();
        assert_eq!(err, CopyError::DestinationExists(dest.clone()));
        // Original deploy intact, not merged over.
        assert_eq!(
            std::fs::read_to_string(dest.join("SKILL.md")).unwrap(),
            "# Alpha\n"
        );

        // Symlink mode refuses a pre-existing copied tree too.
        let err = deploy_skill(&src, &project, CopyMode::Symlink).unwrap_err();
        assert_eq!(err, CopyError::DestinationExists(dest));
    }

    #[test]
    fn deploy_symlink_mode_and_remove_unlinks_link_not_target() {
        let tree = TempTree::new("symlink");
        let src = make_source(&tree);
        let project = make_project(&tree);

        let dest = deploy_skill(&src, &project, CopyMode::Symlink).unwrap();

        let meta = dest.symlink_metadata().unwrap();
        assert!(meta.file_type().is_symlink(), "dest must be a symlink");
        assert_eq!(
            std::fs::read_link(&dest).unwrap(),
            std::fs::canonicalize(&src).unwrap()
        );
        // Content is reachable through the link.
        assert_eq!(
            std::fs::read_to_string(dest.join("SKILL.md")).unwrap(),
            "# Alpha\n"
        );

        remove_deployed(&dest).unwrap();
        assert!(dest.symlink_metadata().is_err(), "link removed");
        // The target tree survives link removal.
        assert_eq!(
            std::fs::read_to_string(src.join("SKILL.md")).unwrap(),
            "# Alpha\n"
        );
        assert!(src.join("docs/guide.md").is_file());
    }

    #[test]
    fn remove_deployed_removes_copied_tree() {
        let tree = TempTree::new("remove-copy");
        let src = make_source(&tree);
        let project = make_project(&tree);

        let dest = deploy_skill(&src, &project, CopyMode::Copy).unwrap();
        remove_deployed(&dest).unwrap();
        assert!(dest.symlink_metadata().is_err());
        // The skills dir itself remains.
        assert!(skills_dir_for_project(&project).is_dir());

        // Second removal is a typed miss, not a panic/success.
        let err = remove_deployed(&dest).unwrap_err();
        assert_eq!(err, CopyError::DestinationMissing(dest));
    }

    #[test]
    fn remove_guard_refuses_paths_outside_agents_skills() {
        let tree = TempTree::new("guard");
        let plain = tree.write("elsewhere/foo/SKILL.md", "# Foo\n");
        let plain_dir = plain.parent().unwrap().to_path_buf();

        let err = remove_deployed(&plain_dir).unwrap_err();
        assert_eq!(err, CopyError::UnsafeRemovalPath(plain_dir.clone()));
        assert!(plain_dir.join("SKILL.md").is_file(), "nothing removed");

        // The .agents/skills directory itself is not removable via here.
        let skills_dir = tree.root().join("project/.agents/skills");
        std::fs::create_dir_all(skills_dir.join("alpha-skill")).unwrap();
        std::fs::write(skills_dir.join("alpha-skill/SKILL.md"), "# A\n").unwrap();
        let err = remove_deployed(&skills_dir).unwrap_err();
        assert_eq!(err, CopyError::UnsafeRemovalPath(skills_dir.clone()));
        assert!(skills_dir.join("alpha-skill/SKILL.md").is_file());

        // A project root, and a skills dir under the wrong parent name.
        let project = tree.root().join("project");
        assert!(matches!(
            remove_deployed(&project),
            Err(CopyError::UnsafeRemovalPath(_))
        ));
        let wrong = tree.root().join("project/tools/alpha-skill");
        std::fs::create_dir_all(&wrong).unwrap();
        assert!(matches!(
            remove_deployed(&wrong),
            Err(CopyError::UnsafeRemovalPath(_))
        ));
        assert!(wrong.is_dir());
    }

    #[test]
    fn deploy_refuses_missing_or_non_directory_source() {
        let tree = TempTree::new("bad-source");
        let project = make_project(&tree);

        let missing = tree.root().join("library/nope");
        let err = deploy_skill(&missing, &project, CopyMode::Copy).unwrap_err();
        assert_eq!(err, CopyError::SourceMissing(missing));

        let file = tree.write("library/not-a-dir", "x\n");
        let err = deploy_skill(&file, &project, CopyMode::Copy).unwrap_err();
        assert_eq!(err, CopyError::SourceNotDirectory(file));

        // Nothing was deployed for either refusal.
        assert!(
            !skills_dir_for_project(&project)
                .join("nope")
                .symlink_metadata()
                .is_ok()
        );
    }

    #[test]
    fn deploy_refuses_missing_project() {
        let tree = TempTree::new("bad-project");
        let src = make_source(&tree);
        let missing_project = tree.root().join("no-such-project");

        let err = deploy_skill(&src, &missing_project, CopyMode::Copy).unwrap_err();
        assert_eq!(err, CopyError::InvalidProject(missing_project.clone()));
        assert!(
            !missing_project.symlink_metadata().is_ok(),
            "deploy must not fabricate a project tree"
        );
    }

    #[test]
    fn skills_dir_for_project_appends_agents_skills() {
        assert_eq!(
            skills_dir_for_project(Path::new("/work/proj")),
            PathBuf::from("/work/proj/.agents/skills")
        );
    }
}
