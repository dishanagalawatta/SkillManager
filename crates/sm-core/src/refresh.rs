//! Project-skill refresh: connect discovery to the skill inventory
//! (follow-up lane consuming 02a discovery + 01b store trait).
//!
//! Adding a project must index its skills so Library / QuickCopy / MCP
//! see them. This module is that connection: run the detailed
//! discovery scan over `project.path`, then upsert every discovered
//! skill through [`SkillRepo::upsert_skill`], stamping the project id
//! and carrying the rich frontmatter data (version/tags/body) that the
//! lean `SkillMeta` inventory row cannot.
//!
//! Source roots (parity P4: skill roots that are not projects) use
//! [`refresh_source_skills`] — identical scan/upsert, but upserts
//! carry `project_id: None`. Both entry points share one inner
//! implementation ([`refresh_root_skills`]); the only difference is
//! the stamped project id.
//!
//! Error policy:
//!
//! * Discovery never fails — broken/unreadable `SKILL.md` files become
//!   [`DiscoveryWarning`]s on the report and scanning continues, so a
//!   refresh always indexes every *good* skill it found.
//! * The first store error aborts the refresh with
//!   [`RefreshError::Store`]; no report is returned. Upserts already
//!   applied stay applied — they are idempotent by `canonical_path`
//!   (the store reuses the existing row/id), so simply retrying the
//!   refresh converges with no duplicates.
//! * [`refresh_all_projects`] is sequential in slice order and aborts
//!   on the first failing project; projects already refreshed keep
//!   their (idempotent) upserts, later projects are not attempted.

use crate::discovery::{DiscoveryWarning, discover_skills_detailed_with_context};
use sm_domain::{DomainError, Project, ProjectId, SkillRepo, SkillUpsert};
use std::path::Path;
use thiserror::Error;

/// Outcome of one project refresh: how many skills were upserted, and
/// every non-fatal discovery warning from the scan (broken files,
/// unreadable dirs, …).
#[derive(Debug, Clone, PartialEq)]
pub struct RefreshReport {
    pub indexed: usize,
    pub warnings: Vec<DiscoveryWarning>,
}

/// Typed failures for project refresh. Discovery itself never errors
/// (warnings only — see module docs), so store failures are the only
/// error source.
#[derive(Debug, Error)]
pub enum RefreshError {
    #[error(transparent)]
    Store(#[from] DomainError),
}

/// Manual equality (same pattern as [`crate::copier::CopyError`]):
/// `DomainError` is not `PartialEq`, so payloads compare by message.
impl PartialEq for RefreshError {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Store(a), Self::Store(b)) => a.to_string() == b.to_string(),
        }
    }
}

/// Re-index every discoverable skill under `project.path` into the
/// inventory owned by `repo`, stamped with `project.id`.
///
/// `home`/`cwd` are forwarded to discovery for path canonicalisation
/// (the testable core takes them explicitly; production callers pass
/// the process home/cwd — see
/// [`discover_skills_detailed_with_context`]).
///
/// Aborts on the first store error (see module docs); discovery
/// warnings never abort.
pub fn refresh_project_skills(
    repo: &dyn SkillRepo,
    project: &Project,
    home: &Path,
    cwd: &Path,
) -> Result<RefreshReport, RefreshError> {
    refresh_root_skills(repo, &project.path, Some(project.id), home, cwd)
}

/// Re-index every discoverable skill under a *source root* (a skill
/// directory tree that is not a registered project — parity P4),
/// upserting with `project_id: None` (source roots are projectless).
///
/// Same error policy as [`refresh_project_skills`]: discovery
/// warnings never abort (a missing root yields `indexed: 0` plus a
/// warning), and the first store error aborts with no report.
pub fn refresh_source_skills(
    repo: &dyn SkillRepo,
    root: &Path,
    home: &Path,
    cwd: &Path,
) -> Result<RefreshReport, RefreshError> {
    refresh_root_skills(repo, root, None, home, cwd)
}

/// Shared scan+upsert core for project and source refreshes; the
/// only variable is the stamped `project_id`.
fn refresh_root_skills(
    repo: &dyn SkillRepo,
    root: &Path,
    project_id: Option<ProjectId>,
    home: &Path,
    cwd: &Path,
) -> Result<RefreshReport, RefreshError> {
    let outcome = discover_skills_detailed_with_context(root, home, cwd);
    for discovered in &outcome.skills {
        let upsert = SkillUpsert {
            canonical_path: discovered.meta.canonical_path.clone(),
            name: discovered.meta.name.clone(),
            description: discovered.meta.description.clone(),
            project_id,
            version: discovered.frontmatter.version.clone(),
            tags: discovered.frontmatter.tags.clone(),
            category: discovered.meta.category.clone(),
            body_text: discovered.body.clone(),
        };
        repo.upsert_skill(&upsert)?;
    }
    Ok(RefreshReport {
        indexed: outcome.skills.len(),
        warnings: outcome.warnings,
    })
}

/// Refresh every project in `projects`, sequentially in slice order,
/// returning one report per project in the same order.
///
/// Aborts on the first store error: projects already refreshed keep
/// their upserts (idempotent by `canonical_path`, so a retry is safe)
/// and later projects are not attempted.
pub fn refresh_all_projects(
    repo: &dyn SkillRepo,
    projects: &[Project],
    home: &Path,
    cwd: &Path,
) -> Result<Vec<RefreshReport>, RefreshError> {
    let mut reports = Vec::with_capacity(projects.len());
    for project in projects {
        reports.push(refresh_project_skills(repo, project, home, cwd)?);
    }
    Ok(reports)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_domain::{DomainResult, ProjectId, SkillId, SkillMeta, SkillUpsert, UserSkillState};
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Recording in-memory [`SkillRepo`] fake. Only `upsert_skill` does
    /// real work (records + hands out deterministic ids); the rest of
    /// the trait returns a typed storage error rather than panicking.
    struct FakeSkillRepo {
        upserts: Mutex<Vec<SkillUpsert>>,
        /// 1-based upsert call number that fails; `None` = never fail.
        fail_on_call: Option<usize>,
    }

    impl FakeSkillRepo {
        fn new() -> Self {
            FakeSkillRepo {
                upserts: Mutex::new(Vec::new()),
                fail_on_call: None,
            }
        }

        fn failing_on(call: usize) -> Self {
            FakeSkillRepo {
                upserts: Mutex::new(Vec::new()),
                fail_on_call: Some(call),
            }
        }

        fn upserts(&self) -> Vec<SkillUpsert> {
            self.upserts.lock().unwrap().clone()
        }
    }

    fn unsupported<T>() -> DomainResult<T> {
        Err(DomainError::Storage(
            "fake SkillRepo: method not implemented".to_string(),
        ))
    }

    impl SkillRepo for FakeSkillRepo {
        fn upsert_skill(&self, upsert: &SkillUpsert) -> DomainResult<SkillId> {
            let mut recorded = self.upserts.lock().unwrap();
            recorded.push(upsert.clone());
            let call = recorded.len();
            if self.fail_on_call == Some(call) {
                return Err(DomainError::Storage(format!(
                    "fake upsert failure on call {call}"
                )));
            }
            // Deterministic ids: 1, 2, 3, … in upsert order.
            Ok(SkillId(uuid::Uuid::from_u128(call as u128)))
        }

        fn skill(&self, _id: SkillId) -> DomainResult<SkillMeta> {
            unsupported()
        }

        fn skill_by_path(&self, _path: &Path) -> DomainResult<Option<SkillMeta>> {
            unsupported()
        }

        fn list_skills(&self, _project_id: Option<ProjectId>) -> DomainResult<Vec<SkillMeta>> {
            unsupported()
        }

        fn delete_skill(&self, _id: SkillId) -> DomainResult<()> {
            unsupported()
        }

        fn set_skill_state(&self, _state: &UserSkillState) -> DomainResult<()> {
            unsupported()
        }

        fn skill_state(&self, _id: SkillId) -> DomainResult<UserSkillState> {
            unsupported()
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
                "sm-core-refresh-{label}-{}-{nanos}-{seq}",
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

    fn home_cwd() -> (PathBuf, PathBuf) {
        (
            PathBuf::from("/home/test"),
            PathBuf::from("/home/test/work"),
        )
    }

    /// Plant a project tree: `alpha` (rich frontmatter), `beta`
    /// (minimal), and `broken` (never-closed frontmatter -> warning).
    fn plant_project(tree: &TempTree, rel_root: &str) -> Project {
        tree.write(
            &format!("{rel_root}/alpha/SKILL.md"),
            "---\nname: alpha-skill\ndescription: Alpha description.\nversion: \"1.2.0\"\ntags: [release, changelog]\ncategory: development\n---\n# Alpha\n\nAlpha body text.\n",
        );
        tree.write(
            &format!("{rel_root}/beta/SKILL.md"),
            "---\nname: beta-skill\ndescription: Beta description.\n---\n# Beta\n\nBeta body.\n",
        );
        tree.write(
            &format!("{rel_root}/broken/SKILL.md"),
            "---\nname: broken-skill\ndescription: never closed\n",
        );
        Project {
            id: ProjectId::new(),
            name: rel_root.to_string(),
            path: tree.root().join(rel_root),
            alias: None,
        }
    }

    fn upsert_named<'a>(upserts: &'a [SkillUpsert], name: &str) -> &'a SkillUpsert {
        upserts
            .iter()
            .find(|u| u.name == name)
            .unwrap_or_else(|| panic!("no upsert recorded for {name}"))
    }

    #[test]
    fn refresh_indexes_good_skills_and_carries_warnings() {
        let tree = TempTree::new("basic");
        let project = plant_project(&tree, "proj");
        let repo = FakeSkillRepo::new();
        let (home, cwd) = home_cwd();

        let report = refresh_project_skills(&repo, &project, &home, &cwd).unwrap();

        // Only the two good skills indexed; the broken one is a warning.
        assert_eq!(report.indexed, 2);
        assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
        assert!(
            report.warnings[0]
                .path
                .ends_with(Path::new("broken").join("SKILL.md"))
        );

        let upserts = repo.upserts();
        assert_eq!(upserts.len(), 2);

        // project_id is stamped on every upsert.
        assert!(upserts.iter().all(|u| u.project_id == Some(project.id)));

        // Rich frontmatter/body data reaches the store row.
        let alpha = upsert_named(&upserts, "alpha-skill");
        assert_eq!(alpha.description, "Alpha description.");
        assert_eq!(alpha.version.as_deref(), Some("1.2.0"));
        assert_eq!(alpha.tags, ["release", "changelog"]);
        assert_eq!(alpha.category, "development");
        assert!(
            alpha.body_text.contains("Alpha body text."),
            "{:?}",
            alpha.body_text
        );
        assert!(
            alpha
                .canonical_path
                .ends_with(Path::new("alpha").join("SKILL.md"))
        );

        // Minimal frontmatter: no version/tags, body still carried.
        let beta = upsert_named(&upserts, "beta-skill");
        assert_eq!(beta.version, None);
        assert!(beta.tags.is_empty());
        assert!(beta.body_text.contains("Beta body."));
    }

    #[test]
    fn refresh_aborts_on_first_store_error_without_report() {
        let tree = TempTree::new("abort");
        let project = plant_project(&tree, "proj");
        // Discovery order is sorted by canonical_path (alpha, beta):
        // fail the second upsert.
        let repo = FakeSkillRepo::failing_on(2);
        let (home, cwd) = home_cwd();

        let err = refresh_project_skills(&repo, &project, &home, &cwd).unwrap_err();

        assert!(
            matches!(&err, RefreshError::Store(DomainError::Storage(msg)) if msg.contains("call 2")),
            "{err:?}"
        );
        // The first upsert was applied (idempotent by canonical_path,
        // so a retry converges); the error replaced the report.
        assert_eq!(repo.upserts().len(), 2);
    }

    #[test]
    fn refresh_all_covers_each_project_in_order() {
        let tree = TempTree::new("all");
        let first = plant_project(&tree, "proj-one");
        let second = plant_project(&tree, "proj-two");
        let repo = FakeSkillRepo::new();
        let (home, cwd) = home_cwd();

        let reports =
            refresh_all_projects(&repo, &[first.clone(), second.clone()], &home, &cwd).unwrap();

        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].indexed, 2);
        assert_eq!(reports[1].indexed, 2);
        assert_eq!(reports[0].warnings.len(), 1);
        assert_eq!(reports[1].warnings.len(), 1);

        let upserts = repo.upserts();
        assert_eq!(upserts.len(), 4);
        // Each project's upserts carry its own id.
        assert_eq!(
            upserts
                .iter()
                .filter(|u| u.project_id == Some(first.id))
                .count(),
            2
        );
        assert_eq!(
            upserts
                .iter()
                .filter(|u| u.project_id == Some(second.id))
                .count(),
            2
        );
    }

    #[test]
    fn refresh_all_aborts_on_first_failing_project() {
        let tree = TempTree::new("all-abort");
        let first = plant_project(&tree, "proj-one");
        let second = plant_project(&tree, "proj-two");
        // Fail inside the first project (its second upsert).
        let repo = FakeSkillRepo::failing_on(2);
        let (home, cwd) = home_cwd();

        let err = refresh_all_projects(&repo, &[first.clone(), second], &home, &cwd).unwrap_err();

        assert!(matches!(err, RefreshError::Store(_)), "{err:?}");
        // Nothing from the second project was attempted.
        let upserts = repo.upserts();
        assert_eq!(upserts.len(), 2);
        assert!(upserts.iter().all(|u| u.project_id == Some(first.id)));
    }

    #[test]
    fn refresh_source_indexes_projectless_with_rich_fields() {
        let tree = TempTree::new("source-basic");
        // Reuse the project fixture builder; only its path (a source
        // root here) is used — no Project row is involved.
        let planted = plant_project(&tree, "source-root");
        let repo = FakeSkillRepo::new();
        let (home, cwd) = home_cwd();

        let report = refresh_source_skills(&repo, &planted.path, &home, &cwd).unwrap();

        assert_eq!(report.indexed, 2);
        assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
        assert!(
            report.warnings[0]
                .path
                .ends_with(Path::new("broken").join("SKILL.md"))
        );

        let upserts = repo.upserts();
        assert_eq!(upserts.len(), 2);
        // Source roots are projectless: every upsert carries None.
        assert!(upserts.iter().all(|u| u.project_id.is_none()));

        let alpha = upsert_named(&upserts, "alpha-skill");
        assert_eq!(alpha.description, "Alpha description.");
        assert_eq!(alpha.version.as_deref(), Some("1.2.0"));
        assert_eq!(alpha.tags, ["release", "changelog"]);
        assert_eq!(alpha.category, "development");
        assert!(alpha.body_text.contains("Alpha body text."));

        let beta = upsert_named(&upserts, "beta-skill");
        assert_eq!(beta.version, None);
        assert!(beta.body_text.contains("Beta body."));
    }

    #[test]
    fn refresh_source_aborts_on_first_store_error_without_report() {
        let tree = TempTree::new("source-abort");
        let planted = plant_project(&tree, "source-root");
        let repo = FakeSkillRepo::failing_on(2);
        let (home, cwd) = home_cwd();

        let err = refresh_source_skills(&repo, &planted.path, &home, &cwd).unwrap_err();

        assert!(
            matches!(&err, RefreshError::Store(DomainError::Storage(msg)) if msg.contains("call 2")),
            "{err:?}"
        );
        assert_eq!(repo.upserts().len(), 2);
        assert!(repo.upserts().iter().all(|u| u.project_id.is_none()));
    }

    #[test]
    fn refresh_source_missing_root_is_empty_with_warning() {
        let tree = TempTree::new("source-missing");
        let missing = tree.root().join("no-such-source");
        let repo = FakeSkillRepo::new();
        let (home, cwd) = home_cwd();

        let report = refresh_source_skills(&repo, &missing, &home, &cwd).unwrap();

        assert_eq!(report.indexed, 0);
        assert_eq!(report.warnings.len(), 1);
        assert_eq!(report.warnings[0].path, missing);
        assert!(repo.upserts().is_empty());
    }

    #[test]
    fn refresh_of_missing_project_path_is_empty_with_warning() {
        let tree = TempTree::new("missing");
        let project = Project {
            id: ProjectId::new(),
            name: "ghost".to_string(),
            path: tree.root().join("does-not-exist"),
            alias: None,
        };
        let repo = FakeSkillRepo::new();
        let (home, cwd) = home_cwd();

        let report = refresh_project_skills(&repo, &project, &home, &cwd).unwrap();

        // Discovery reports (never errors on) a missing root.
        assert_eq!(report.indexed, 0);
        assert_eq!(report.warnings.len(), 1);
        assert_eq!(report.warnings[0].path, project.path);
        assert!(repo.upserts().is_empty());
    }
}
