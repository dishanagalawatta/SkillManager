//! View-model for the Settings page "Project Tasks" section
//! (lane 04d, spec F9).
//!
//! Driven by the small [`TasksSource`] trait defined here. The
//! production implementation is `crate::store_source::StoreTasksSource`
//! (TaskRepo persistence + `sm-core` task rules);
//! [`InMemoryTasksSource`] is the DEMO fake for tests/dev.
//!
//! The trait carries its own `projects()` (returning the shared
//! [`ProjectRow`] shape) so the tasks dropdown does not couple to
//! `SettingsSource`; `sm-app` composition passes the same underlying
//! projects through both sources.

use std::collections::BTreeMap;

use sm_domain::Task;

use crate::settings_model::{ProjectRow, demo_projects};

/// One task row: check state + title (body/sort are not shown by this
/// compact UI; ordering is applied by the source via core rules).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskRow {
    pub id: String,
    pub title: String,
    pub done: bool,
}

impl TaskRow {
    pub fn new(id: &str, title: &str, done: bool) -> Self {
        Self {
            id: id.to_string(),
            title: title.to_string(),
            done,
        }
    }
}

/// Pure mapping: domain tasks -> display rows, preserving the input
/// order (the source applies `sm_core::tasks::normalize_sorts`
/// before mapping, so slice order is the display order).
pub fn task_rows(tasks: &[Task]) -> Vec<TaskRow> {
    tasks
        .iter()
        .map(|task| TaskRow {
            id: task.id.to_string(),
            title: task.title.clone(),
            done: task.done,
        })
        .collect()
}

/// Data source for the Project Tasks section.
///
/// Errors are `String` (verbatim-displayable in the status line).
pub trait TasksSource {
    /// All projects, in dropdown display order (sorted by name).
    fn projects(&self) -> Vec<ProjectRow>;

    /// Tasks of `project_id` in display order (unknown id -> empty).
    fn tasks_for(&self, project_id: &str) -> Vec<TaskRow>;

    /// Add a task (title trimmed, non-empty enforced by core rules).
    fn add_task(&mut self, project_id: &str, title: &str) -> Result<(), String>;

    /// Flip a task's done flag by id.
    fn toggle_task(&mut self, id: &str) -> Result<(), String>;
}

/// DEMO ONLY — in-memory [`TasksSource`] fake for lane 04d.
pub struct InMemoryTasksSource {
    projects: Vec<ProjectRow>,
    tasks_by_project: BTreeMap<String, Vec<TaskRow>>,
    next_task: usize,
}

impl InMemoryTasksSource {
    pub fn new(
        projects: Vec<ProjectRow>,
        tasks_by_project: BTreeMap<String, Vec<TaskRow>>,
    ) -> Self {
        let next_task = tasks_by_project.values().map(|t| t.len()).sum::<usize>() + 1;
        Self {
            projects,
            tasks_by_project,
            next_task,
        }
    }

    /// Demo seed matching the settings demo projects
    /// (`demo-dotfiles` / `demo-monorepo`).
    pub fn demo() -> Self {
        let mut tasks = BTreeMap::new();
        tasks.insert(
            "demo-dotfiles".to_string(),
            vec![
                TaskRow::new("demo-task-1", "Update shell aliases", false),
                TaskRow::new("demo-task-2", "Rotate SSH keys", true),
            ],
        );
        tasks.insert(
            "demo-monorepo".to_string(),
            vec![TaskRow::new("demo-task-3", "Write release notes", false)],
        );
        Self::new(demo_projects(), tasks)
    }
}

impl Default for InMemoryTasksSource {
    fn default() -> Self {
        Self::demo()
    }
}

impl TasksSource for InMemoryTasksSource {
    fn projects(&self) -> Vec<ProjectRow> {
        self.projects.clone()
    }

    fn tasks_for(&self, project_id: &str) -> Vec<TaskRow> {
        self.tasks_by_project
            .get(project_id)
            .cloned()
            .unwrap_or_default()
    }

    fn add_task(&mut self, project_id: &str, title: &str) -> Result<(), String> {
        let title = title.trim();
        if title.is_empty() {
            return Err("Task title must not be empty.".to_string());
        }
        if !self.projects.iter().any(|p| p.id == project_id) {
            return Err(format!("project not found: {project_id}"));
        }
        self.next_task += 1;
        self.tasks_by_project
            .entry(project_id.to_string())
            .or_default()
            .push(TaskRow {
                id: format!("demo-task-{}", self.next_task),
                title: title.to_string(),
                done: false,
            });
        Ok(())
    }

    fn toggle_task(&mut self, id: &str) -> Result<(), String> {
        for tasks in self.tasks_by_project.values_mut() {
            if let Some(task) = tasks.iter_mut().find(|t| t.id == id) {
                task.done = !task.done;
                return Ok(());
            }
        }
        Err(format!("task not found: {id}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_domain::{ProjectId, TaskId};

    #[test]
    fn task_rows_map_fields_preserving_order() {
        let project_id = ProjectId::new();
        let done_id = TaskId::new();
        let open_id = TaskId::new();
        let tasks = vec![
            Task {
                id: done_id,
                project_id,
                title: "Second done".to_string(),
                body: String::new(),
                done: true,
                sort: 7,
            },
            Task {
                id: open_id,
                project_id,
                title: "First open".to_string(),
                body: "ignored by this view".to_string(),
                done: false,
                sort: 3,
            },
        ];
        let rows = task_rows(&tasks);
        // Order preserved as given (sources normalize before mapping).
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, done_id.to_string());
        assert_eq!(rows[0].title, "Second done");
        assert!(rows[0].done);
        assert_eq!(rows[1].id, open_id.to_string());
        assert!(!rows[1].done);
        assert!(task_rows(&[]).is_empty());
    }

    #[test]
    fn in_memory_add_toggle_and_errors() {
        let mut source = InMemoryTasksSource::demo();
        assert_eq!(source.projects().len(), 2);
        assert_eq!(source.tasks_for("demo-dotfiles").len(), 2);
        assert!(source.tasks_for("demo-monorepo")[0].title == "Write release notes");
        assert!(source.tasks_for("no-such-project").is_empty());

        // Empty title + unknown project are rejected, nothing stored.
        assert!(source.add_task("demo-dotfiles", "   ").is_err());
        assert!(source.add_task("no-such-project", "Real title").is_err());
        assert_eq!(source.tasks_for("demo-dotfiles").len(), 2);

        source
            .add_task("demo-dotfiles", "  Ship the thing  ")
            .unwrap();
        let tasks = source.tasks_for("demo-dotfiles");
        assert_eq!(tasks.len(), 3);
        assert_eq!(tasks[2].title, "Ship the thing", "title stored trimmed");
        assert!(!tasks[2].done);

        let new_id = tasks[2].id.clone();
        source.toggle_task(&new_id).unwrap();
        assert!(source.tasks_for("demo-dotfiles")[2].done);
        source.toggle_task(&new_id).unwrap();
        assert!(!source.tasks_for("demo-dotfiles")[2].done);

        assert!(source.toggle_task("no-such-task").is_err());
    }
}
