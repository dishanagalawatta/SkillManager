//! Skill-package installation and update checks (lane 02c, spec F7).
//!
//! Behaviour reference: Python `core/skill_packages/` (catalog/install/
//! versioning concepts) and `core/update_service.py` (stale-sync concept).
//! Clean-slate design: all git access goes through the domain
//! [`GitPort`](sm_domain::GitPort) trait — this module never shells out,
//! so it is fully testable with a recording fake (the production `GitPort`
//! implementation lands in the platform lane 03b).
//!
//! Policies (deliberate, documented):
//!
//! * **Destination naming.** The on-disk folder is
//!   `dest_root/<sanitized name>` ([`sanitize_package_name`]: only
//!   `[A-Za-z0-9._-]` survive, everything else becomes `_`). Because no
//!   separator can survive sanitisation, `..`/`/` traversal out of
//!   `dest_root` is impossible; the literal names `.`/`..` and empty
//!   names are still rejected with a typed error.
//! * **Refusal, never overwrite.** [`install_package`] refuses (without
//!   any git call) when the destination already exists as a file/symlink
//!   or as a non-empty directory. A pre-existing *empty* directory is
//!   allowed, matching the `GitPort::clone_repo` contract ("must not
//!   exist or be empty").
//! * **No half-installed success.** If cloning or the post-clone `HEAD`
//!   lookup fails, the partially-created destination is rolled back to
//!   its pre-clone state (removed, or emptied if it pre-existed empty)
//!   and a typed [`PackageError`] is returned. A failed install is never
//!   reported as success.
//! * **Empty packages are installs.** A repository with no discoverable
//!   skills is *not* a failure: package repos may legitimately be empty
//!   templates. [`install_package`] returns `Ok` with an empty `skills`
//!   list plus one explanatory [`DiscoveryWarning`] (counted in
//!   `warnings`) so callers can surface "installed, contains no skills".
//! * **Versioning.** The installed package's `version` is the short
//!   `HEAD` captured from the freshly cloned repo (snap-to-latest at
//!   install time, ADR-0013/0014 intent). [`check_for_update`] is the
//!   non-blocking fetch-and-compare check (ADR-0028 intent): it never
//!   merges.

use crate::discovery::{DiscoveryWarning, discover_skills};
use sm_domain::{DomainError, GitPort, Package, PackageId, SkillMeta};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// A named package source: a human-facing catalog name plus the git URL
/// to clone it from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageSource {
    pub name: String,
    pub url: String,
}

/// The pure result of planning an install: where the package will live
/// and the [`Package`] row it will become (its `version` is still
/// `None` until the clone exists and `HEAD` can be read).
#[derive(Debug, Clone, PartialEq)]
pub struct InstallPlan {
    pub dest: PathBuf,
    pub package: Package,
}

/// A completed install: the persisted-shape [`Package`] (version = short
/// `HEAD` at install time), where it was cloned, and what discovery
/// found inside it.
#[derive(Debug, Clone, PartialEq)]
pub struct InstalledPackage {
    pub package: Package,
    pub dest: PathBuf,
    pub skills: Vec<SkillMeta>,
    /// Discovery warnings from scanning the cloned tree. Contains
    /// exactly one extra entry — at `dest` — when the package holds no
    /// discoverable skills (see the module-level empty-package policy).
    pub warnings: Vec<DiscoveryWarning>,
}

/// Outcome of [`check_for_update`] when the repository moved: the short
/// `HEAD` before and after a fetch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateCheck {
    pub before: Option<String>,
    pub after: Option<String>,
}

/// Typed failures for package install/update checks. Nothing here
/// panics; discovery itself never fails (it reports
/// [`DiscoveryWarning`]s), so there is no discovery-error variant.
#[derive(Debug, Error)]
pub enum PackageError {
    #[error("package name must not be empty")]
    EmptyName,
    #[error("invalid package name: {0:?}")]
    InvalidName(String),
    #[error("package source URL must not be empty")]
    EmptyUrl,
    #[error("package destination already exists: {0}")]
    DestinationExists(PathBuf),
    #[error(transparent)]
    Git(#[from] DomainError),
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
}

/// Manual equality: neither `DomainError` nor `io::Error` is `PartialEq`,
/// so variants compare by payload string / error kind — enough for
/// tests to assert on typed refusals without comparing messages
/// verbatim (same pattern as [`crate::copier::CopyError`]).
impl PartialEq for PackageError {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::EmptyName, Self::EmptyName) | (Self::EmptyUrl, Self::EmptyUrl) => true,
            (Self::InvalidName(a), Self::InvalidName(b)) => a == b,
            (Self::DestinationExists(a), Self::DestinationExists(b)) => a == b,
            (Self::Git(a), Self::Git(b)) => a.to_string() == b.to_string(),
            (Self::Io(a), Self::Io(b)) => {
                a.kind() == b.kind() && a.raw_os_error() == b.raw_os_error()
            }
            _ => false,
        }
    }
}

/// Reduce a package name to a single safe path component: ASCII
/// alphanumerics and `.`, `_`, `-` are kept, every other character
/// becomes `_`.
///
/// Rejects (typed) names that are empty after trimming, and the literal
/// names `.` / `..`. Since `/` and `\` never survive, the result can
/// never escape the destination root it is joined onto.
pub fn sanitize_package_name(name: &str) -> Result<String, PackageError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(PackageError::EmptyName);
    }
    let sanitized: String = trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if sanitized == "." || sanitized == ".." {
        return Err(PackageError::InvalidName(name.to_string()));
    }
    Ok(sanitized)
}

/// Plan an install of `source` under `dest_root` (pure: no I/O, no git).
///
/// `dest = dest_root/<sanitized name>`; the `Package` carries the
/// trimmed source name/URL and `version: None` (unknown until cloned).
pub fn install_plan(source: &PackageSource, dest_root: &Path) -> Result<InstallPlan, PackageError> {
    let sanitized = sanitize_package_name(&source.name)?;
    if source.url.trim().is_empty() {
        return Err(PackageError::EmptyUrl);
    }
    Ok(InstallPlan {
        dest: dest_root.join(sanitized),
        package: Package {
            id: PackageId::new(),
            name: source.name.trim().to_string(),
            source_url: source.url.trim().to_string(),
            version: None,
        },
    })
}

/// Install `source` by cloning it into `dest_root/<sanitized name>` and
/// discovering its skills.
///
/// Refuses — before any git call — when the destination exists
/// non-empty (or as a non-directory); see the module docs for the full
/// policy set, including why an empty-of-skills result is still `Ok`
/// (with a warning) and how a failed clone is rolled back.
pub fn install_package(
    git: &dyn GitPort,
    source: &PackageSource,
    dest_root: &Path,
) -> Result<InstalledPackage, PackageError> {
    let plan = install_plan(source, dest_root)?;
    let dest = plan.dest.clone();

    // Refuse up front so a refused install makes no git call at all.
    let pre_existed_empty = probe_destination(&dest)?;

    if let Err(e) = git.clone_repo(&plan.package.source_url, &dest) {
        cleanup_partial(&dest, pre_existed_empty);
        return Err(PackageError::Git(e));
    }

    let head = match git.head_short(&dest) {
        Ok(head) => head,
        Err(e) => {
            // Cloned but unversionable: not a successful install.
            cleanup_partial(&dest, pre_existed_empty);
            return Err(PackageError::Git(e));
        }
    };

    let outcome = discover_skills(&dest);
    let mut warnings = outcome.warnings;
    if outcome.skills.is_empty() {
        warnings.push(DiscoveryWarning {
            path: dest.clone(),
            message: "package contains no discoverable skills (SKILL.md); \
                      installed as an empty package template"
                .to_string(),
        });
    }

    let mut package = plan.package;
    package.version = head;
    Ok(InstalledPackage {
        package,
        dest,
        skills: outcome.skills,
        warnings,
    })
}

/// Non-blocking update check: capture `HEAD`, fetch (never merge),
/// capture `HEAD` again. Returns `Some` only when the two differ.
pub fn check_for_update(
    git: &dyn GitPort,
    repo: &Path,
) -> Result<Option<UpdateCheck>, PackageError> {
    let before = git.head_short(repo)?;
    git.fetch(repo)?;
    let after = git.head_short(repo)?;
    if before == after {
        Ok(None)
    } else {
        Ok(Some(UpdateCheck { before, after }))
    }
}

/// Pull (fast-forward) a package repo and report how `HEAD` moved:
/// capture `HEAD`, `git pull --ff-only` via the port, capture again.
/// Unlike [`check_for_update`] this always returns the
/// before/after pair (equal when the pull was a no-op) — callers
/// performing an actual update need the resulting version either
/// way. Errors abort before any second capture.
pub fn pull_package(git: &dyn GitPort, repo: &Path) -> Result<UpdateCheck, PackageError> {
    let before = git.head_short(repo)?;
    git.pull(repo)?;
    let after = git.head_short(repo)?;
    Ok(UpdateCheck { before, after })
}

/// Probe `dest` before cloning: `Ok(false)` = absent, `Ok(true)` =
/// pre-existing empty directory (clone may proceed), `Err` = refuse.
fn probe_destination(dest: &Path) -> Result<bool, PackageError> {
    // `symlink_metadata` does not follow links: a symlink (even to a
    // directory) is refused rather than cloned through.
    match dest.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(PackageError::Io(e)),
        Ok(meta) => {
            if !meta.is_dir() {
                return Err(PackageError::DestinationExists(dest.to_path_buf()));
            }
            let mut entries = fs::read_dir(dest)?;
            if entries.next().is_some() {
                Err(PackageError::DestinationExists(dest.to_path_buf()))
            } else {
                Ok(true)
            }
        }
    }
}

/// Best-effort rollback of a failed clone to its pre-clone state:
/// remove the tree this install created, or empty the pre-existing
/// empty directory back to empty. Never follows symlinks out.
fn cleanup_partial(dest: &Path, pre_existed_empty: bool) {
    if pre_existed_empty {
        if let Ok(entries) = fs::read_dir(dest) {
            for entry in entries.flatten() {
                let path = entry.path();
                let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
                if is_dir {
                    let _ = fs::remove_dir_all(&path);
                } else {
                    let _ = fs::remove_file(&path);
                }
            }
        }
    } else {
        let _ = fs::remove_dir_all(dest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_domain::DomainResult;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Mutex, MutexGuard};
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Scripted, recording [`GitPort`] fake (production impl is lane
    /// 03b). Records every call so tests can assert exact interactions
    /// — e.g. that a refused install made *no* git call.
    struct FakeGitPort {
        clone_calls: Mutex<Vec<(String, PathBuf)>>,
        fetch_calls: Mutex<Vec<PathBuf>>,
        pull_calls: Mutex<Vec<PathBuf>>,
        head_calls: Mutex<Vec<PathBuf>>,
        head: Mutex<Option<String>>,
        /// When `Some(next)`, `fetch` sets the current head to `next`.
        head_after_fetch: Mutex<Option<Option<String>>>,
        /// When `Some(next)`, `pull` sets the current head to `next`.
        head_after_pull: Mutex<Option<Option<String>>>,
        clone_behaviour: CloneBehaviour,
        fetch_error: bool,
        pull_error: bool,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum CloneBehaviour {
        /// Plant one valid skill at `<dest>/skill-one/SKILL.md`.
        PlantSkill,
        /// Create `<dest>` and nothing else (empty template repo).
        EmptyDir,
        /// Create `<dest>/partial.txt`, then fail -- a half-clone.
        FailAfterPartial,
    }

    impl FakeGitPort {
        fn new(head: Option<String>, clone_behaviour: CloneBehaviour) -> Self {
            FakeGitPort {
                clone_calls: Mutex::new(Vec::new()),
                fetch_calls: Mutex::new(Vec::new()),
                pull_calls: Mutex::new(Vec::new()),
                head_calls: Mutex::new(Vec::new()),
                head: Mutex::new(head),
                head_after_fetch: Mutex::new(None),
                head_after_pull: Mutex::new(None),
                clone_behaviour,
                fetch_error: false,
                pull_error: false,
            }
        }

        /// Fake whose `fetch` advances HEAD from `before` to `after`.
        fn advancing(before: Option<String>, after: Option<String>) -> Self {
            let fake = Self::new(before, CloneBehaviour::PlantSkill);
            *fake.head_after_fetch.lock().unwrap() = Some(after);
            fake
        }

        /// Fake whose `pull` advances HEAD from `before` to `after`.
        fn advancing_pull(before: Option<String>, after: Option<String>) -> Self {
            let fake = Self::new(before, CloneBehaviour::PlantSkill);
            *fake.head_after_pull.lock().unwrap() = Some(after);
            fake
        }

        fn clone_calls(&self) -> MutexGuard<'_, Vec<(String, PathBuf)>> {
            self.clone_calls.lock().unwrap()
        }

        fn fetch_calls(&self) -> MutexGuard<'_, Vec<PathBuf>> {
            self.fetch_calls.lock().unwrap()
        }

        fn pull_calls(&self) -> MutexGuard<'_, Vec<PathBuf>> {
            self.pull_calls.lock().unwrap()
        }

        fn head_calls(&self) -> MutexGuard<'_, Vec<PathBuf>> {
            self.head_calls.lock().unwrap()
        }
    }

    impl GitPort for FakeGitPort {
        fn head_short(&self, repo: &Path) -> DomainResult<Option<String>> {
            self.head_calls.lock().unwrap().push(repo.to_path_buf());
            Ok(self.head.lock().unwrap().clone())
        }

        fn is_dirty(&self, _repo: &Path) -> DomainResult<bool> {
            Ok(false)
        }

        fn clone_repo(&self, url: &str, dest: &Path) -> DomainResult<()> {
            self.clone_calls
                .lock()
                .unwrap()
                .push((url.to_string(), dest.to_path_buf()));
            match self.clone_behaviour {
                CloneBehaviour::PlantSkill => {
                    let skill_dir = dest.join("skill-one");
                    fs::create_dir_all(&skill_dir).unwrap();
                    fs::write(
                        skill_dir.join("SKILL.md"),
                        "---\nname: planted-skill\ndescription: Planted by the fake.\n---\n# Planted\n",
                    )
                    .unwrap();
                    Ok(())
                }
                CloneBehaviour::EmptyDir => {
                    fs::create_dir_all(dest).unwrap();
                    Ok(())
                }
                CloneBehaviour::FailAfterPartial => {
                    fs::create_dir_all(dest).unwrap();
                    fs::write(dest.join("partial.txt"), "half a clone\n").unwrap();
                    Err(DomainError::Storage("fake clone failure".to_string()))
                }
            }
        }

        fn fetch(&self, repo: &Path) -> DomainResult<()> {
            self.fetch_calls.lock().unwrap().push(repo.to_path_buf());
            if self.fetch_error {
                return Err(DomainError::Storage("fake fetch failure".to_string()));
            }
            if let Some(next) = self.head_after_fetch.lock().unwrap().clone() {
                *self.head.lock().unwrap() = next;
            }
            Ok(())
        }

        fn changed_files(&self, _repo: &Path) -> DomainResult<Vec<PathBuf>> {
            Ok(Vec::new())
        }

        fn pull(&self, repo: &Path) -> DomainResult<()> {
            self.pull_calls.lock().unwrap().push(repo.to_path_buf());
            if self.pull_error {
                return Err(DomainError::Storage("fake pull failure".to_string()));
            }
            if let Some(next) = self.head_after_pull.lock().unwrap().clone() {
                *self.head.lock().unwrap() = next;
            }
            Ok(())
        }
    }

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
                "sm-core-packages-{label}-{}-{nanos}-{seq}",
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

    fn source(name: &str, url: &str) -> PackageSource {
        PackageSource {
            name: name.to_string(),
            url: url.to_string(),
        }
    }

    #[test]
    fn sanitize_keeps_allowed_chars_and_replaces_the_rest() {
        assert_eq!(
            sanitize_package_name("alpha-skill_1.2").unwrap(),
            "alpha-skill_1.2"
        );
        assert_eq!(sanitize_package_name("My Pkg!").unwrap(), "My_Pkg_");
        // Traversal cannot survive: separators become `_`.
        assert_eq!(sanitize_package_name("../evil").unwrap(), ".._evil");
        assert_eq!(sanitize_package_name("a/b\\c").unwrap(), "a_b_c");
    }

    #[test]
    fn sanitize_rejects_empty_and_dot_names() {
        assert_eq!(sanitize_package_name(""), Err(PackageError::EmptyName));
        assert_eq!(sanitize_package_name("   "), Err(PackageError::EmptyName));
        assert_eq!(
            sanitize_package_name("."),
            Err(PackageError::InvalidName(".".to_string()))
        );
        assert_eq!(
            sanitize_package_name(".."),
            Err(PackageError::InvalidName("..".to_string()))
        );
        // Surrounding whitespace is trimmed before the component check.
        assert_eq!(
            sanitize_package_name("  ..  "),
            Err(PackageError::InvalidName("  ..  ".to_string()))
        );
    }

    #[test]
    fn install_plan_places_dest_under_root_and_defers_version() {
        let root = Path::new("/data/packages");
        let plan =
            install_plan(&source("My Pkg", "https://example.invalid/pkg.git"), root).unwrap();

        assert_eq!(plan.dest, PathBuf::from("/data/packages/My_Pkg"));
        assert_eq!(plan.dest.parent(), Some(root));
        assert_eq!(plan.package.name, "My Pkg");
        assert_eq!(plan.package.source_url, "https://example.invalid/pkg.git");
        assert_eq!(plan.package.version, None);
    }

    #[test]
    fn install_plan_rejects_bad_name_and_empty_url() {
        let root = Path::new("/data/packages");
        assert_eq!(
            install_plan(&source("..", "https://example.invalid/x.git"), root),
            Err(PackageError::InvalidName("..".to_string()))
        );
        assert_eq!(
            install_plan(&source("fine", "  "), root),
            Err(PackageError::EmptyUrl)
        );
    }

    #[test]
    fn install_clones_exact_url_and_dest_then_discovers() {
        let tree = TempTree::new("install");
        let dest_root = tree.root().join("packages");
        std::fs::create_dir_all(&dest_root).unwrap();
        let url = "https://example.invalid/skills.git";
        let git = FakeGitPort::new(Some("abc1234".to_string()), CloneBehaviour::PlantSkill);

        let installed = install_package(&git, &source("my-pkg", url), &dest_root).unwrap();

        let dest = dest_root.join("my-pkg");
        // Exact clone interaction: one call, exact url + dest.
        assert_eq!(*git.clone_calls(), vec![(url.to_string(), dest.clone())]);
        assert_eq!(installed.dest, dest);
        assert_eq!(installed.package.version.as_deref(), Some("abc1234"));
        assert_eq!(installed.package.name, "my-pkg");
        assert_eq!(installed.package.source_url, url);
        assert_eq!(installed.skills.len(), 1);
        assert_eq!(installed.skills[0].name, "planted-skill");
        assert!(installed.warnings.is_empty(), "{:?}", installed.warnings);
    }

    #[test]
    fn install_refuses_non_empty_dest_without_any_git_call() {
        let tree = TempTree::new("refuse");
        let dest_root = tree.root().join("packages");
        tree.write("packages/my-pkg/already-there.txt", "occupied\n");
        let git = FakeGitPort::new(None, CloneBehaviour::PlantSkill);

        let err = install_package(
            &git,
            &source("my-pkg", "https://example.invalid/skills.git"),
            &dest_root,
        )
        .unwrap_err();

        assert_eq!(
            err,
            PackageError::DestinationExists(dest_root.join("my-pkg"))
        );
        // The refusal happens before git is touched at all.
        assert!(git.clone_calls().is_empty());
        assert!(git.fetch_calls().is_empty());
        assert!(git.head_calls().is_empty());
    }

    #[test]
    fn install_into_pre_existing_empty_dir_is_allowed() {
        let tree = TempTree::new("empty-dir");
        let dest_root = tree.root().join("packages");
        std::fs::create_dir_all(dest_root.join("my-pkg")).unwrap();
        let git = FakeGitPort::new(None, CloneBehaviour::PlantSkill);

        let installed = install_package(
            &git,
            &source("my-pkg", "https://example.invalid/skills.git"),
            &dest_root,
        )
        .unwrap();

        assert_eq!(installed.skills.len(), 1);
        assert_eq!(git.clone_calls().len(), 1);
    }

    #[test]
    fn install_of_empty_template_is_ok_with_one_warning() {
        let tree = TempTree::new("template");
        let dest_root = tree.root().join("packages");
        std::fs::create_dir_all(&dest_root).unwrap();
        let git = FakeGitPort::new(None, CloneBehaviour::EmptyDir);

        let installed = install_package(
            &git,
            &source("template-pkg", "https://example.invalid/template.git"),
            &dest_root,
        )
        .unwrap();

        assert!(installed.skills.is_empty());
        // Documented policy: empty package = Ok + exactly one warning.
        assert_eq!(installed.warnings.len(), 1, "{:?}", installed.warnings);
        assert_eq!(installed.warnings[0].path, installed.dest);
        assert!(
            installed.warnings[0]
                .message
                .contains("no discoverable skills"),
            "{:?}",
            installed.warnings[0]
        );
    }

    #[test]
    fn failed_clone_rolls_back_partial_dest() {
        let tree = TempTree::new("rollback");
        let dest_root = tree.root().join("packages");
        std::fs::create_dir_all(&dest_root).unwrap();
        let git = FakeGitPort::new(None, CloneBehaviour::FailAfterPartial);

        let err = install_package(
            &git,
            &source("my-pkg", "https://example.invalid/skills.git"),
            &dest_root,
        )
        .unwrap_err();

        assert!(matches!(err, PackageError::Git(_)), "{err:?}");
        assert_eq!(git.clone_calls().len(), 1);
        // No half-cloned dest is left behind to be mistaken for success.
        assert!(
            !dest_root.join("my-pkg").symlink_metadata().is_ok(),
            "partial clone must be rolled back"
        );
    }

    #[test]
    fn check_for_update_reports_change_after_fetch() {
        let repo = Path::new("/repos/demo");
        let git = FakeGitPort::advancing(Some("aaa1111".to_string()), Some("bbb2222".to_string()));

        let check = check_for_update(&git, repo).unwrap();

        assert_eq!(
            check,
            Some(UpdateCheck {
                before: Some("aaa1111".to_string()),
                after: Some("bbb2222".to_string()),
            })
        );
        assert_eq!(*git.fetch_calls(), vec![repo.to_path_buf()]);
        assert_eq!(git.head_calls().len(), 2);
    }

    #[test]
    fn check_for_update_is_none_when_head_is_unchanged() {
        let repo = Path::new("/repos/demo");
        let git = FakeGitPort::new(Some("aaa1111".to_string()), CloneBehaviour::PlantSkill);

        assert_eq!(check_for_update(&git, repo).unwrap(), None);

        // Both head captures and the fetch still happened.
        assert_eq!(git.head_calls().len(), 2);
        assert_eq!(*git.fetch_calls(), vec![repo.to_path_buf()]);
    }

    #[test]
    fn check_for_update_propagates_fetch_failure() {
        let repo = Path::new("/repos/demo");
        let mut git = FakeGitPort::new(Some("aaa1111".to_string()), CloneBehaviour::PlantSkill);
        git.fetch_error = true;

        let err = check_for_update(&git, repo).unwrap_err();

        assert!(matches!(err, PackageError::Git(_)), "{err:?}");
        assert_eq!(
            git.head_calls().len(),
            1,
            "no second capture after failed fetch"
        );
    }

    #[test]
    fn pull_package_reports_head_moved_by_pull() {
        let repo = Path::new("/repos/demo");
        let git =
            FakeGitPort::advancing_pull(Some("aaa1111".to_string()), Some("bbb2222".to_string()));

        let check = pull_package(&git, repo).unwrap();

        assert_eq!(
            check,
            UpdateCheck {
                before: Some("aaa1111".to_string()),
                after: Some("bbb2222".to_string()),
            }
        );
        assert_eq!(*git.pull_calls(), vec![repo.to_path_buf()]);
        assert_eq!(git.head_calls().len(), 2);
        assert!(
            git.fetch_calls().is_empty(),
            "pull must not fetch separately"
        );
    }

    #[test]
    fn pull_package_unchanged_head_still_returns_pair() {
        let repo = Path::new("/repos/demo");
        let git = FakeGitPort::new(Some("aaa1111".to_string()), CloneBehaviour::PlantSkill);

        let check = pull_package(&git, repo).unwrap();

        // pull_package always returns the pair (unlike check_for_update's Option).
        assert_eq!(
            check,
            UpdateCheck {
                before: Some("aaa1111".to_string()),
                after: Some("aaa1111".to_string()),
            }
        );
        assert_eq!(*git.pull_calls(), vec![repo.to_path_buf()]);
    }

    #[test]
    fn pull_package_propagates_pull_failure() {
        let repo = Path::new("/repos/demo");
        let mut git = FakeGitPort::new(Some("aaa1111".to_string()), CloneBehaviour::PlantSkill);
        git.pull_error = true;

        let err = pull_package(&git, repo).unwrap_err();

        assert!(matches!(err, PackageError::Git(_)), "{err:?}");
        assert_eq!(
            git.head_calls().len(),
            1,
            "no second capture after failed pull"
        );
    }
}
