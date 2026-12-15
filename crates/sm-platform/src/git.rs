//! `git` subprocess adapter implementing [`sm_domain::GitPort`] over the
//! crate's [`CommandRunner`] abstraction (so unit tests never spawn a real
//! `git`; one integration test exercises a real repo in a temp dir).
//!
//! Error policy: a missing `git` binary is
//! [`DomainError::PlatformUnavailable`]; spawn/I/O failures and non-zero
//! exits are [`DomainError::Storage`] carrying only a bounded tail of
//! stderr. Clone URLs are redacted from error messages because URLs may
//! embed credentials (`https://token@host/…`).

use sm_domain::{DomainError, DomainResult, GitPort};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::command::{
    CommandError, CommandOutput, CommandRequest, CommandRunner, StdCommandRunner,
};

pub const GIT: &str = "git";

const STDERR_TAIL_CHARS: usize = 200;

fn stderr_tail(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text.trim();
    let count = trimmed.chars().count();
    if count > STDERR_TAIL_CHARS {
        trimmed
            .chars()
            .skip(count - STDERR_TAIL_CHARS)
            .collect::<String>()
            .trim_start()
            .to_string()
    } else {
        trimmed.to_string()
    }
}

fn path_str(path: &Path, what: &str) -> DomainResult<String> {
    path.to_str().map(|s| s.to_string()).ok_or_else(|| {
        DomainError::InvalidInput(format!(
            "{what} path is not valid UTF-8: {}",
            path.display()
        ))
    })
}

/// Parse `git status --porcelain` (v1) output into repo-relative paths.
///
/// Line shape: two XY status columns, a space, then the path. Renames
/// appear as `old -> new`; the destination (`new`) is returned. Paths
/// git C-quotes because they contain spaces/specials arrive wrapped in
/// double quotes; one surrounding quote pair is stripped (full C-style
/// unescaping of control characters is intentionally not attempted —
/// skill paths are ordinary text paths).
pub fn parse_porcelain_status(stdout: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for line in stdout.lines() {
        let Some(rest) = line.get(3..) else {
            continue;
        };
        if rest.is_empty() {
            continue;
        }
        // Rename/copy: "old -> new" — destination is what exists now.
        let dest = rest.rsplit(" -> ").next().unwrap_or(rest);
        let dest = dest.trim();
        let dest = strip_surrounding_quotes(dest);
        if !dest.is_empty() {
            paths.push(PathBuf::from(dest));
        }
    }
    paths
}

fn strip_surrounding_quotes(s: &str) -> &str {
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

/// `GitPort` backed by the `git` CLI via a [`CommandRunner`].
pub struct StdGit {
    runner: Arc<dyn CommandRunner>,
}

impl StdGit {
    pub fn new(runner: Arc<dyn CommandRunner>) -> Self {
        Self { runner }
    }

    pub fn with_std_runner() -> Self {
        Self::new(Arc::new(StdCommandRunner::new()))
    }

    fn run_git(&self, args: Vec<String>) -> DomainResult<CommandOutput> {
        let mut request = CommandRequest::new(GIT);
        request.args = args;
        self.runner.run(&request).map_err(|e| match e {
            CommandError::NotFound { .. } => DomainError::PlatformUnavailable(
                "git not found on PATH: install git to enable sync features".to_string(),
            ),
            CommandError::Spawn { message, .. } | CommandError::Io { message, .. } => {
                DomainError::Storage(format!("git failed to run: {message}"))
            }
        })
    }

    fn run_git_ok(&self, args: Vec<String>, context: &str) -> DomainResult<CommandOutput> {
        let out = self.run_git(args)?;
        if out.success {
            Ok(out)
        } else {
            let detail = stderr_tail(&out.stderr);
            if detail.is_empty() {
                Err(DomainError::Storage(format!(
                    "git {context} failed (exit {:?})",
                    out.code
                )))
            } else {
                Err(DomainError::Storage(format!(
                    "git {context} failed (exit {:?}): {detail}",
                    out.code
                )))
            }
        }
    }

    fn in_repo_args(&self, repo: &Path, tail: &[&str]) -> DomainResult<Vec<String>> {
        let mut args = vec!["-C".to_string(), path_str(repo, "repository")?];
        args.extend(tail.iter().map(|s| s.to_string()));
        Ok(args)
    }
}

impl GitPort for StdGit {
    fn head_short(&self, repo: &Path) -> DomainResult<Option<String>> {
        let args = self.in_repo_args(repo, &["rev-parse", "--short", "HEAD"])?;
        let out = self.run_git(args)?;
        if out.success {
            let short = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Ok((!short.is_empty()).then_some(short));
        }
        // A repository with no commits yet has no HEAD: that is the
        // trait's `None` case, not an error. Git phrases it variously
        // ("unknown revision", "ambiguous argument 'HEAD'", …), so match
        // on the well-known signatures and treat everything else as a
        // real failure.
        let detail = stderr_tail(&out.stderr);
        let lower = detail.to_ascii_lowercase();
        let no_head = lower.contains("unknown revision")
            || lower.contains("ambiguous argument 'head'")
            || lower.contains("not a valid object name head")
            || lower.contains("bad revision 'head'");
        if no_head {
            return Ok(None);
        }
        Err(DomainError::Storage(format!(
            "git rev-parse failed (exit {:?}): {detail}",
            out.code
        )))
    }

    fn is_dirty(&self, repo: &Path) -> DomainResult<bool> {
        let args = self.in_repo_args(repo, &["status", "--porcelain"])?;
        let out = self.run_git_ok(args, "status")?;
        Ok(!String::from_utf8_lossy(&out.stdout).trim().is_empty())
    }

    fn clone_repo(&self, url: &str, dest: &Path) -> DomainResult<()> {
        if url.trim().is_empty() {
            return Err(DomainError::InvalidInput("clone URL is empty".to_string()));
        }
        let dest = path_str(dest, "destination")?;
        let args = vec!["clone".to_string(), "--".to_string(), url.to_string(), dest];
        let out = self.run_git(args)?;
        if out.success {
            return Ok(());
        }
        // Redact the URL: it may embed credentials, and git echoes it in
        // progress/error output.
        let detail = stderr_tail(&out.stderr).replace(url, "***");
        if detail.is_empty() {
            Err(DomainError::Storage(format!(
                "git clone failed (exit {:?})",
                out.code
            )))
        } else {
            Err(DomainError::Storage(format!(
                "git clone failed (exit {:?}): {detail}",
                out.code
            )))
        }
    }

    fn fetch(&self, repo: &Path) -> DomainResult<()> {
        let args = self.in_repo_args(repo, &["fetch", "--quiet"])?;
        self.run_git_ok(args, "fetch")?;
        Ok(())
    }

    fn pull(&self, repo: &Path) -> DomainResult<()> {
        // --ff-only: never merge, never rebase — a diverged repo is a
        // loud error the caller surfaces, not a surprise merge commit.
        let args = self.in_repo_args(repo, &["pull", "--ff-only"])?;
        self.run_git_ok(args, "pull")?;
        Ok(())
    }

    fn changed_files(&self, repo: &Path) -> DomainResult<Vec<PathBuf>> {
        let args = self.in_repo_args(repo, &["status", "--porcelain"])?;
        let out = self.run_git_ok(args, "status")?;
        let stdout = String::from_utf8_lossy(&out.stdout);
        Ok(parse_porcelain_status(&stdout))
    }
}

/// RAII temp dir for the real-git integration test: removed on drop even
/// when an assertion panics.
#[cfg(test)]
struct TempDirGuard(PathBuf);

#[cfg(test)]
impl TempDirGuard {
    fn new(tag: &str) -> Self {
        Self(crate::test_support::temp_dir(tag))
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

#[cfg(test)]
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{CommandOutput, FakeCommandRunner, StdCommandRunner};
    use std::sync::Arc;

    fn fake_git() -> (Arc<FakeCommandRunner>, StdGit) {
        let fake = Arc::new(FakeCommandRunner::new());
        let git = StdGit::new(fake.clone() as Arc<dyn CommandRunner>);
        (fake, git)
    }

    const REPO: &str = "/repo";

    #[test]
    fn head_short_trims_and_checks_args() {
        let (fake, git) = fake_git();
        fake.script_text(GIT, "abc1234\n");
        let head = git.head_short(Path::new(REPO)).expect("head");
        assert_eq!(head.as_deref(), Some("abc1234"));
        let calls = fake.calls_for(GIT);
        assert_eq!(
            calls[0].args,
            vec!["-C", REPO, "rev-parse", "--short", "HEAD"]
        );
    }

    #[test]
    fn head_short_fresh_repo_is_none_other_failures_are_storage() {
        let (fake, git) = fake_git();
        fake.script(
            GIT,
            CommandOutput::text_failure(
                128,
                "fatal: ambiguous argument 'HEAD': unknown revision or path not in the working tree.\n",
            ),
        );
        assert_eq!(git.head_short(Path::new(REPO)).expect("fresh"), None);

        fake.script(
            GIT,
            CommandOutput::text_failure(128, "fatal: not a git repository"),
        );
        let err = git
            .head_short(Path::new(REPO))
            .expect_err("not a repo must fail");
        assert!(matches!(err, DomainError::Storage(_)), "{err}");
        assert!(err.to_string().contains("not a git repository"), "{err}");
    }

    #[test]
    fn head_short_missing_git_is_platform_unavailable() {
        let (fake, git) = fake_git();
        fake.script_error(
            GIT,
            CommandError::NotFound {
                program: GIT.to_string(),
            },
        );
        let err = git.head_short(Path::new(REPO)).expect_err("no git");
        assert!(matches!(err, DomainError::PlatformUnavailable(_)), "{err}");
    }

    #[test]
    fn is_dirty_reflects_porcelain_output() {
        let (fake, git) = fake_git();
        fake.script_text(GIT, "");
        assert!(!git.is_dirty(Path::new(REPO)).expect("clean"));

        fake.script_text(GIT, " M src/lib.rs\n");
        assert!(git.is_dirty(Path::new(REPO)).expect("dirty"));

        let calls = fake.calls_for(GIT);
        assert_eq!(calls[1].args, vec!["-C", REPO, "status", "--porcelain"]);
    }

    #[test]
    fn changed_files_parsing_table() {
        let stdout = concat!(
            "?? untracked.txt\n",                          // untracked
            "M  staged.rs\n",                              // staged modification
            " M unstaged.rs\n",                            // unstaged modification
            "MM both.rs\n",                                // staged + unstaged
            "A  added.rs\n",                               // staged add
            " D deleted.rs\n",                             // unstaged delete
            "R  old name.rs -> new name.rs\n",             // rename -> destination
            "R  plain-old.rs -> plain-new.rs\n",           // plain rename
            " M \"quoted path.rs\"\n",                     // quoted (space in path)
            "R  \"old quoted.rs\" -> \"new quoted.rs\"\n", // quoted rename
        );
        let parsed = parse_porcelain_status(stdout);
        assert_eq!(
            parsed,
            vec![
                PathBuf::from("untracked.txt"),
                PathBuf::from("staged.rs"),
                PathBuf::from("unstaged.rs"),
                PathBuf::from("both.rs"),
                PathBuf::from("added.rs"),
                PathBuf::from("deleted.rs"),
                PathBuf::from("new name.rs"),
                PathBuf::from("plain-new.rs"),
                PathBuf::from("quoted path.rs"),
                PathBuf::from("new quoted.rs"),
            ]
        );
        assert!(parse_porcelain_status("").is_empty());
        assert!(parse_porcelain_status("\n\n").is_empty());
    }

    #[test]
    fn changed_files_via_port_and_call_shape() {
        let (fake, git) = fake_git();
        fake.script_text(GIT, "?? a.txt\n M \"b c.txt\"\n");
        let files = git.changed_files(Path::new(REPO)).expect("changed");
        assert_eq!(
            files,
            vec![PathBuf::from("a.txt"), PathBuf::from("b c.txt")]
        );
        assert_eq!(
            fake.calls_for(GIT)[0].args,
            vec!["-C", REPO, "status", "--porcelain"]
        );
    }

    #[test]
    fn clone_validates_url_and_checks_args() {
        let (fake, git) = fake_git();
        let err = git
            .clone_repo("  ", Path::new("/dest"))
            .expect_err("empty url");
        assert!(matches!(err, DomainError::InvalidInput(_)), "{err}");
        assert_eq!(fake.calls().len(), 0, "validation precedes spawn");

        fake.script(GIT, CommandOutput::success(Vec::new()));
        git.clone_repo("https://example.invalid/repo.git", Path::new("/dest"))
            .expect("clone ok");
        assert_eq!(
            fake.calls_for(GIT)[0].args,
            vec!["clone", "--", "https://example.invalid/repo.git", "/dest"]
        );
    }

    #[test]
    fn clone_failure_redacts_url_from_stderr() {
        let (fake, git) = fake_git();
        let url = "https://SECRETTOKEN@example.invalid/repo.git";
        fake.script(
            GIT,
            CommandOutput::text_failure(128, &format!("fatal: repository '{url}' not found")),
        );
        let err = git
            .clone_repo(url, Path::new("/dest"))
            .expect_err("clone fails");
        assert!(matches!(err, DomainError::Storage(_)), "{err}");
        assert!(!err.to_string().contains("SECRETTOKEN"), "{err}");
    }

    #[test]
    fn fetch_checks_args() {
        let (fake, git) = fake_git();
        fake.script(GIT, CommandOutput::success(Vec::new()));
        git.fetch(Path::new(REPO)).expect("fetch ok");
        assert_eq!(
            fake.calls_for(GIT)[0].args,
            vec!["-C", REPO, "fetch", "--quiet"]
        );
    }

    #[test]
    fn pull_checks_args_and_failure_is_storage_with_stderr_tail() {
        let (fake, git) = fake_git();
        fake.script(GIT, CommandOutput::success(Vec::new()));
        git.pull(Path::new(REPO)).expect("pull ok");
        assert_eq!(
            fake.calls_for(GIT)[0].args,
            vec!["-C", REPO, "pull", "--ff-only"]
        );

        fake.script(
            GIT,
            CommandOutput::text_failure(1, "error: cannot fast-forward (diverged); aborting"),
        );
        let err = git
            .pull(Path::new(REPO))
            .expect_err("pull fails on divergence");
        assert!(matches!(err, DomainError::Storage(_)), "{err}");
        assert!(err.to_string().contains("cannot fast-forward"), "{err}");
        assert!(err.to_string().contains("git pull failed"), "{err}");
    }

    #[test]
    fn fetch_failure_is_storage_with_stderr_tail() {
        let (fake, git) = fake_git();
        fake.script(
            GIT,
            CommandOutput::text_failure(1, "error: cannot fetch from origin"),
        );
        let err = git.fetch(Path::new(REPO)).expect_err("fetch fails");
        assert!(matches!(err, DomainError::Storage(_)), "{err}");
        assert!(err.to_string().contains("cannot fetch"), "{err}");
    }

    /// The one live exception: real `git` against a throwaway repo in a
    /// unique temp dir, removed on drop. Never touches any network or
    /// the user's repositories.
    #[test]
    fn real_git_repo_roundtrip_in_temp_dir() {
        let runner = Arc::new(StdCommandRunner::new());
        let run_ok = |args: &[&str]| {
            let out = runner
                .run(&CommandRequest::new(GIT).args(args))
                .expect("git spawn");
            assert!(
                out.success,
                "git {args:?} failed (exit {:?}): {}",
                out.code,
                String::from_utf8_lossy(&out.stderr)
            );
        };

        let dir = TempDirGuard::new("git-live");
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).expect("create repo dir");
        let repo_s = repo.to_str().expect("utf8 temp path");

        run_ok(&["init", "-q", repo_s]);
        run_ok(&["-C", repo_s, "config", "user.email", "test@example.invalid"]);
        run_ok(&["-C", repo_s, "config", "user.name", "sm-platform test"]);

        let file = repo.join("tracked.txt");
        std::fs::write(&file, "v1\n").expect("write tracked file");
        run_ok(&["-C", repo_s, "add", "tracked.txt"]);
        run_ok(&["-C", repo_s, "commit", "-q", "-m", "initial"]);

        let git = StdGit::new(runner.clone() as Arc<dyn CommandRunner>);
        let head = git.head_short(&repo).expect("head after commit");
        assert!(
            head.as_ref().is_some_and(|h| !h.is_empty()),
            "head: {head:?}"
        );
        assert!(!git.is_dirty(&repo).expect("clean check"));
        assert!(git.changed_files(&repo).expect("changed").is_empty());

        std::fs::write(&file, "v2\n").expect("modify tracked file");
        assert!(git.is_dirty(&repo).expect("dirty check"));
        let changed = git.changed_files(&repo).expect("changed files");
        assert_eq!(changed, vec![PathBuf::from("tracked.txt")]);

        // Local clone (path source, no network) through the same impl.
        let dest = dir.path().join("clone");
        git.clone_repo(repo_s, &dest).expect("local clone");
        let cloned_head = git.head_short(&dest).expect("cloned head");
        assert_eq!(cloned_head, head);
    }
}
