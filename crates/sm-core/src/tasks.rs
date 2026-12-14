//! Pure rules over domain tasks (lane 02c, spec F9).
//!
//! Behaviour reference: Python `core/tasks.py` — notably `_ordered`,
//! which stable-sorts records by their order field (then creation
//! time/id) and reassigns dense `0..n-1` order values.
//!
//! The Rust domain [`Task`] carries a real persisted ordering key,
//! `sort: i32` (the store's `tasks` table has a `sort` column and
//! `tasks_for_project` orders by it). Ordering therefore lives in the
//! field, not in slice position: [`normalize_sorts`] stable-sorts by
//! `(sort, title)` and rewrites `sort` densely in place.
//!
//! Persistence stays behind `TaskRepo` (store lane); this module is
//! pure value manipulation only.

use sm_domain::{ProjectId, Task, TaskId};
use thiserror::Error;

/// Typed failures for task rules. Nothing here panics.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum TaskError {
    #[error("task title must not be empty")]
    EmptyTitle,
}

/// Create a task for `project_id` with a trimmed non-empty `title`
/// (empty/whitespace-only titles are rejected, never stored blank).
/// New tasks start open (`done: false`), with an empty body and
/// `sort: 0` (callers position it via [`normalize_sorts`]).
pub fn new_task(project_id: ProjectId, title: &str) -> Result<Task, TaskError> {
    let title = title.trim();
    if title.is_empty() {
        return Err(TaskError::EmptyTitle);
    }
    Ok(Task {
        id: TaskId::new(),
        project_id,
        title: title.to_string(),
        body: String::new(),
        done: false,
        sort: 0,
    })
}

/// Flip a task's done flag (open <-> completed).
pub fn toggle_done(task: &mut Task) {
    task.done = !task.done;
}

/// Stable-sort `tasks` by `(sort, title)`, then reassign `sort` to the
/// dense ranks `0, 1, 2, ...` in the new order, in place.
///
/// Gappy or duplicated input keys (e.g. `[10, 0, 0]`) collapse to a
/// dense sequence; tasks equal on both keys keep their prior relative
/// order (stability). The `sort` field — not slice position — is the
/// ordering contract afterwards.
pub fn normalize_sorts(tasks: &mut [Task]) {
    // `sort_by` on a slice is stable (merge sort family).
    tasks.sort_by(|a, b| a.sort.cmp(&b.sort).then_with(|| a.title.cmp(&b.title)));
    for (index, task) in tasks.iter_mut().enumerate() {
        task.sort = i32::try_from(index).unwrap_or(i32::MAX);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> ProjectId {
        ProjectId::new()
    }

    /// A task with a marker body and an explicit sort key, so
    /// reordering is observable even when titles collide.
    fn task(project_id: ProjectId, title: &str, marker: &str, sort: i32) -> Task {
        let mut task = new_task(project_id, title).unwrap();
        task.body = marker.to_string();
        task.sort = sort;
        task
    }

    fn titles(tasks: &[Task]) -> Vec<&str> {
        tasks.iter().map(|t| t.title.as_str()).collect()
    }

    fn markers(tasks: &[Task]) -> Vec<&str> {
        tasks.iter().map(|t| t.body.as_str()).collect()
    }

    fn sorts(tasks: &[Task]) -> Vec<i32> {
        tasks.iter().map(|t| t.sort).collect()
    }

    #[test]
    fn new_task_trims_title_and_starts_open() {
        let project_id = project();
        let task = new_task(project_id, "  Write the docs  ").unwrap();

        assert_eq!(task.title, "Write the docs");
        assert_eq!(task.project_id, project_id);
        assert!(!task.done);
        assert_eq!(task.body, "");
        assert_eq!(task.sort, 0);
        assert_ne!(task.id, TaskId::new(), "each task gets a fresh id");
    }

    #[test]
    fn new_task_rejects_empty_and_whitespace_titles() {
        assert_eq!(new_task(project(), ""), Err(TaskError::EmptyTitle));
        assert_eq!(new_task(project(), "   \t\n "), Err(TaskError::EmptyTitle));
    }

    #[test]
    fn toggle_done_flips_both_ways() {
        let mut task = new_task(project(), "Ship it").unwrap();
        assert!(!task.done);

        toggle_done(&mut task);
        assert!(task.done);

        toggle_done(&mut task);
        assert!(!task.done);
    }

    #[test]
    fn normalize_sorts_dense_renumbers_gappy_keys_with_title_tiebreak() {
        let project_id = project();
        let mut tasks = vec![
            task(project_id, "bravo", "b", 10),
            task(project_id, "zulu", "z", 0),
            task(project_id, "alpha", "a", 0),
        ];

        normalize_sorts(&mut tasks);

        // (0, "alpha") < (0, "zulu") < (10, "bravo"); sorts renumbered 0..n.
        assert_eq!(titles(&tasks), ["alpha", "zulu", "bravo"]);
        assert_eq!(markers(&tasks), ["a", "z", "b"]);
        assert_eq!(sorts(&tasks), [0, 1, 2]);
    }

    #[test]
    fn normalize_sorts_is_stable_for_equal_sort_and_title() {
        let project_id = project();
        let mut tasks = vec![
            task(project_id, "same", "first", 7),
            task(project_id, "same", "second", 7),
            task(project_id, "other", "third", 7),
        ];

        normalize_sorts(&mut tasks);

        // Equal (sort, title) pairs keep input relative order; dense
        // renumbering still applies.
        assert_eq!(titles(&tasks), ["other", "same", "same"]);
        assert_eq!(markers(&tasks), ["third", "first", "second"]);
        assert_eq!(sorts(&tasks), [0, 1, 2]);
    }

    #[test]
    fn normalize_sorts_orders_by_sort_before_title() {
        let project_id = project();
        let mut tasks = vec![
            task(project_id, "alpha", "a", 5),
            task(project_id, "zulu", "z", -1),
        ];

        normalize_sorts(&mut tasks);

        // sort is primary: -1 beats 5 regardless of title order.
        assert_eq!(titles(&tasks), ["zulu", "alpha"]);
        assert_eq!(sorts(&tasks), [0, 1]);
    }

    #[test]
    fn normalize_sorts_on_empty_slice_is_a_no_op() {
        let mut tasks: Vec<Task> = Vec::new();

        normalize_sorts(&mut tasks);

        assert!(tasks.is_empty());
    }
}
