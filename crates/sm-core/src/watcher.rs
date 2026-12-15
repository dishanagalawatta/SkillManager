//! Filesystem watching for project trees (parity P3: auto-rescan).
//!
//! [`start_watching`] watches each root recursively (notify 8.x
//! `RecommendedWatcher` — inotify on Linux) on a dedicated internal
//! thread that **debounces**: filesystem events are collected, and
//! once 600 ms have elapsed with no new event, ONE
//! [`RefreshNotice`] is sent on the returned channel carrying *all
//! currently watched roots*.
//!
//! V1 semantics (deliberate): any change under any root refreshes
//! everything. Per-root attribution would need event-path→root
//! mapping plus editor atomic-save filtering (rename storms, partial
//! writes); the consumer (a full project rescan via
//! [`crate::refresh`]) is idempotent and cheap relative to a human
//! edit, so "something changed somewhere — rescan" is the right
//! granularity until profiling says otherwise.
//!
//! Threading model: the `RecommendedWatcher` itself lives on the
//! internal thread (it is `Send` but not `Sync`). [`ProjectWatcher`]
//! is a handle that talks to that thread over an mpsc command
//! channel; `add_root`/`remove_root` are synchronous — they block
//! until the thread has applied (or rejected) the watch change — so
//! callers never race a just-added root's first edit. Dropping the
//! handle closes the channel; the thread then exits, dropping the
//! watcher. If the consumer drops the notice receiver, the thread
//! exits on its next send attempt.
//!
//! Errors inside the event stream (notify `Err` events) are ignored:
//! they carry no path we could act on, and a subsequent successful
//! event (or the consumer's manual rescan) covers recovery. Queued
//! events that touch only already-removed roots are likewise
//! ignored when drained.
//!
//! Only *mutating* event kinds count (`Create`/`Modify`/`Remove` —
//! renames arrive as `Modify(Name)` and/or Remove+Create pairs;
//! notify has no top-level `Rename` variant). `Access` events are
//! ignored entirely: inotify reports OPEN/CLOSE on reads, and the
//! app's own rescan reads every `SKILL.md` — counting reads would
//! self-trigger an endless notice→rescan→notice loop, observed live
//! as a repeating "Library updated" toast with no file writes.

use notify::{Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use thiserror::Error;

/// Quiet period after the last filesystem event before a
/// [`RefreshNotice`] is emitted.
const DEBOUNCE_QUIET: Duration = Duration::from_millis(600);

/// Poll cadence of the watcher thread's command/event loop.
const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// "Something under a watched root changed; rescan." `roots` is the
/// snapshot of all roots watched at emit time (v1: every notice
/// carries every root — see module docs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshNotice {
    pub roots: Vec<PathBuf>,
}

/// Typed failures for watch setup/changes. Nothing here panics.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum WatchError {
    #[error("watch i/o error: {0}")]
    Io(String),
    #[error("watch notify error: {0}")]
    Notify(String),
}

/// Commands from the handle to the watcher thread. Add/remove carry
/// a reply channel so the synchronous handle methods can report the
/// outcome (and know the change is applied) before returning.
enum WatchCommand {
    Add {
        path: PathBuf,
        reply: Sender<Result<(), WatchError>>,
    },
    Remove {
        path: PathBuf,
        reply: Sender<()>,
    },
}

/// Handle to a running watcher thread. [`start_watching`] returns it
/// together with the notice receiver. Dropping the handle stops the
/// thread (and therefore the watches) — see module docs.
pub struct ProjectWatcher {
    /// `Option` so `Drop` can close the channel *before* joining the
    /// thread — joining while the sender is still alive would
    /// deadlock (the thread only exits on disconnect).
    commands: Option<Sender<WatchCommand>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ProjectWatcher {
    /// Add a recursively-watched root on the live watcher.
    ///
    /// Blocks until the watcher thread has registered the watch;
    /// errors (root missing, permission, …) are returned typed and
    /// the root is not tracked. Adding an already-watched path is
    /// harmless: notify deduplicates the underlying watch and the
    /// path is recorded once.
    pub fn add_root(&mut self, path: PathBuf) -> Result<(), WatchError> {
        let Some(commands) = &self.commands else {
            return Err(WatchError::Io("watcher thread is not running".to_string()));
        };
        let (reply_tx, reply_rx) = mpsc::channel();
        commands
            .send(WatchCommand::Add {
                path,
                reply: reply_tx,
            })
            .map_err(|_| WatchError::Io("watcher thread is not running".to_string()))?;
        // Bounded wait: a wedged thread must surface as an error,
        // never a forever-blocked caller.
        reply_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| WatchError::Io("watcher thread did not reply".to_string()))?
    }

    /// Stop watching `path` (no-op if it was not watched).
    ///
    /// Synchronous like [`ProjectWatcher::add_root`]: returns only
    /// after the thread has applied the removal, so an edit made
    /// immediately afterwards cannot race the unwatch. Unwatch
    /// failures are ignored — the path simply stops being reported
    /// in notices either way.
    pub fn remove_root(&mut self, path: &Path) {
        let Some(commands) = &self.commands else {
            return;
        };
        let (reply_tx, reply_rx) = mpsc::channel();
        let sent = commands.send(WatchCommand::Remove {
            path: path.to_path_buf(),
            reply: reply_tx,
        });
        if sent.is_ok() {
            let _ = reply_rx.recv_timeout(Duration::from_secs(5));
        }
    }
}

impl Drop for ProjectWatcher {
    fn drop(&mut self) {
        // Close the command channel FIRST (disconnect is the
        // thread's exit signal), then join. Joining before the
        // sender drops would deadlock: the thread waits for a
        // disconnect that can never arrive.
        drop(self.commands.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Start watching `roots` (each recursively; may be empty — add
/// roots later via [`ProjectWatcher::add_root`]).
///
/// Initial watches are registered synchronously: if any root cannot
/// be watched, the error is returned and no thread is started.
/// Notices arrive on the returned receiver, debounced per the
/// module docs.
pub fn start_watching(
    roots: Vec<PathBuf>,
) -> Result<(ProjectWatcher, mpsc::Receiver<RefreshNotice>), WatchError> {
    let (cmd_tx, cmd_rx) = mpsc::channel::<WatchCommand>();
    let (event_tx, event_rx) = mpsc::channel();
    let (notice_tx, notice_rx) = mpsc::channel::<RefreshNotice>();

    let event_sink = event_tx.clone();
    let mut watcher = RecommendedWatcher::new(
        move |result| {
            let _ = event_sink.send(result);
        },
        Config::default(),
    )
    .map_err(|e| WatchError::Notify(e.to_string()))?;

    let mut initial_roots = Vec::with_capacity(roots.len());
    for root in &roots {
        watcher
            .watch(root, RecursiveMode::Recursive)
            .map_err(|e| WatchError::Notify(e.to_string()))?;
        if !initial_roots.contains(root) {
            initial_roots.push(root.clone());
        }
    }

    let thread = std::thread::Builder::new()
        .name("sm-core-project-watcher".to_string())
        .spawn(move || {
            run_watcher_loop(watcher, initial_roots, cmd_rx, event_rx, notice_tx);
        })
        .map_err(|e| WatchError::Io(format!("failed to spawn watcher thread: {e}")))?;

    Ok((
        ProjectWatcher {
            commands: Some(cmd_tx),
            thread: Some(thread),
        },
        notice_rx,
    ))
}

/// Does this event kind describe a filesystem *mutation*?
///
/// Only `Create`/`Modify`/`Remove` count. There is no top-level
/// `Rename` variant in notify 8.x — renames surface as
/// `Modify(Name(..))` and/or Remove+Create pairs, all covered here.
/// `Access` (open/read/close — including this app's own rescan
/// reads), `Any` (catch-all/unknown), and `Other` (watch meta-events)
/// never count: counting reads caused a live notice→rescan→notice
/// feedback loop (see module docs).
fn counts_as_change(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
    )
}

/// Does any event path fall under any currently-watched root?
/// Roots are matched as supplied, plus their cwd-joined form for
/// relative roots (notify reports absolute paths internally).
fn event_hits_roots(paths: &[PathBuf], roots: &[PathBuf]) -> bool {
    paths.iter().any(|path| {
        roots.iter().any(|root| {
            path.starts_with(root)
                || (!root.is_absolute()
                    && std::env::current_dir().is_ok_and(|cwd| path.starts_with(cwd.join(root))))
        })
    })
}

/// The watcher thread: owns the `RecommendedWatcher`, applies
/// commands, debounces events into notices.
fn run_watcher_loop(
    mut watcher: RecommendedWatcher,
    mut roots: Vec<PathBuf>,
    commands: mpsc::Receiver<WatchCommand>,
    events: mpsc::Receiver<Result<notify::Event, notify::Error>>,
    notices: Sender<RefreshNotice>,
) {
    let mut pending_since: Option<Instant> = None;
    loop {
        match commands.recv_timeout(POLL_INTERVAL) {
            Ok(WatchCommand::Add { path, reply }) => {
                let result = watcher
                    .watch(&path, RecursiveMode::Recursive)
                    .map_err(|e| WatchError::Notify(e.to_string()));
                if result.is_ok() && !roots.contains(&path) {
                    roots.push(path);
                }
                let _ = reply.send(result);
            }
            Ok(WatchCommand::Remove { path, reply }) => {
                let _ = watcher.unwatch(&path);
                roots.retain(|root| root != &path);
                let _ = reply.send(());
            }
            Err(RecvTimeoutError::Timeout) => {
                // Drain every pending event before judging quietude.
                let mut saw_event = false;
                while let Ok(event) = events.try_recv() {
                    // Error events carry no actionable path; ignore.
                    // Ok events count only if BOTH:
                    // * the kind is mutating (Create/Modify/Remove —
                    //   Access reads are ignored; see module docs for
                    //   the self-trigger loop this prevents), and
                    // * they touch a root that is still watched *now*:
                    //   notify can deliver already-queued events for a
                    //   just-removed root, and those must not
                    //   resurrect it.
                    if let Ok(event) = &event
                        && counts_as_change(&event.kind)
                        && event_hits_roots(&event.paths, &roots)
                    {
                        saw_event = true;
                    }
                }
                if saw_event {
                    pending_since = Some(Instant::now());
                } else if pending_since.is_some_and(|since| since.elapsed() >= DEBOUNCE_QUIET) {
                    pending_since = None;
                    let notice = RefreshNotice {
                        roots: roots.clone(),
                    };
                    if notices.send(notice).is_err() {
                        break; // consumer gone — nothing left to do
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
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
                "sm-core-watcher-{label}-{}-{nanos}-{seq}",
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

    /// Modify (append to) a planted SKILL.md — the edit shape the
    /// watcher exists to notice.
    fn touch_skill(tree: &TempTree, rel: &str) {
        use std::io::Write;
        let path = tree.root().join(rel);
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("open planted SKILL.md");
        writeln!(file, "edited-marker").expect("append edit");
    }

    fn recv_notice(rx: &mpsc::Receiver<RefreshNotice>, what: &str) -> RefreshNotice {
        rx.recv_timeout(Duration::from_secs(5))
            .unwrap_or_else(|e| panic!("expected refresh notice ({what}): {e:?}"))
    }

    #[test]
    fn notice_arrives_after_a_skill_edit() {
        let tree = TempTree::new("modify");
        tree.write("proj/alpha/SKILL.md", "# Alpha\n");
        let root = tree.root().join("proj");

        let (_watcher, rx) = start_watching(vec![root.clone()]).expect("start watching");

        touch_skill(&tree, "proj/alpha/SKILL.md");
        let notice = recv_notice(&rx, "edit under initial root");

        assert_eq!(notice.roots, vec![root]);
    }

    #[test]
    fn add_root_after_start_notices_edits_in_new_root() {
        let tree = TempTree::new("addroot");
        tree.write("one/alpha/SKILL.md", "# Alpha\n");
        tree.write("two/beta/SKILL.md", "# Beta\n");
        let first = tree.root().join("one");
        let second = tree.root().join("two");

        let (mut watcher, rx) = start_watching(vec![first.clone()]).expect("start watching");
        watcher.add_root(second.clone()).expect("add second root");

        touch_skill(&tree, "two/beta/SKILL.md");
        let notice = recv_notice(&rx, "edit in added root");

        // V1 semantics: the notice carries every watched root.
        assert_eq!(notice.roots, vec![first, second]);
    }

    #[test]
    fn remove_root_stops_notices_for_that_root() {
        let tree = TempTree::new("removeroot");
        tree.write("proj/alpha/SKILL.md", "# Alpha\n");
        let root = tree.root().join("proj");

        let (mut watcher, rx) = start_watching(vec![root.clone()]).expect("start watching");
        watcher.remove_root(&root);

        touch_skill(&tree, "proj/alpha/SKILL.md");
        // Negative assert with a deadline: no notice within 1.5 s
        // (debounce is 600 ms, so a live watch would have fired).
        let result = rx.recv_timeout(Duration::from_millis(1500));
        assert!(
            matches!(result, Err(RecvTimeoutError::Timeout)),
            "removed root must not produce notices, got: {result:?}"
        );
    }

    #[test]
    fn burst_of_edits_debounces_to_one_notice() {
        let tree = TempTree::new("burst");
        tree.write("proj/alpha/SKILL.md", "# Alpha\n");
        let root = tree.root().join("proj");

        let (_watcher, rx) = start_watching(vec![root]).expect("start watching");

        for _ in 0..5 {
            touch_skill(&tree, "proj/alpha/SKILL.md");
        }
        let _first = recv_notice(&rx, "burst first notice");

        // The burst coalesced: no immediate second notice follows.
        let second = rx.recv_timeout(Duration::from_millis(1500));
        assert!(
            matches!(second, Err(RecvTimeoutError::Timeout)),
            "burst must debounce to a single notice, got extra: {second:?}"
        );
    }

    #[test]
    fn reads_do_not_self_trigger_but_writes_still_notice() {
        // Regression (live loop bug): the app's own rescan reads every
        // SKILL.md; Access(OPEN) events from those reads must not
        // produce notices, or notice -> rescan -> notice loops forever.
        let tree = TempTree::new("selfread");
        tree.write("proj/alpha/SKILL.md", "# Alpha\n\nbody\n");
        let root = tree.root().join("proj");
        let file = root.join("alpha/SKILL.md");

        let (_watcher, rx) = start_watching(vec![root.clone()]).expect("start watching");

        // Five reads spread over ~1.2 s (the rescan-read shape).
        for _ in 0..5 {
            let _ = std::fs::read_to_string(&file).expect("skill file readable");
            std::thread::sleep(Duration::from_millis(300));
        }

        // No notice may arrive from reads alone.
        let read_result = rx.recv_timeout(Duration::from_millis(1500));
        assert!(
            matches!(read_result, Err(RecvTimeoutError::Timeout)),
            "pure reads must not produce notices, got: {read_result:?}"
        );

        // …and the filter must not eat real changes.
        std::fs::write(&file, "# Alpha\n\nbody — edited\n").expect("write edit");
        let notice = recv_notice(&rx, "real write after reads");
        assert_eq!(notice.roots, vec![root]);
    }

    #[test]
    fn watching_a_missing_root_is_typed_error() {
        let tree = TempTree::new("missing");
        let missing = tree.root().join("does-not-exist");

        let err = start_watching(vec![missing])
            .err()
            .expect("start must fail");

        assert!(matches!(err, WatchError::Notify(_)), "{err:?}");
    }
}
