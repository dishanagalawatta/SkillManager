//! Repository implementations (domain traits → SQLite).

use crate::Store;
use crate::storage_err;
use rusqlite::OptionalExtension;
use sm_domain::{
    ClipboardEntry, ClipboardHistoryRepo, Collection, CollectionId, CollectionRepo, Command,
    CommandId, CommandRepo, DomainError, DomainResult, Package, PackageId, PackageRepo, Project,
    ProjectId, ProjectRepo, SettingsRepo, SkillId, SkillMeta, SkillRepo, SkillUpsert, Task, TaskId,
    TaskRepo, UserSkillState,
};
use std::path::{Path, PathBuf};
use uuid::Uuid;

const PROJECT_COLS: &str = "id, name, path, alias";

fn row_to_project(row: &rusqlite::Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: ProjectId(row.get::<_, String>(0).and_then(|s| {
            Uuid::parse_str(&s).map_err(|_| {
                rusqlite::Error::InvalidColumnType(
                    0,
                    "bad uuid".to_string(),
                    rusqlite::types::Type::Text,
                )
            })
        })?),
        name: row.get(1)?,
        path: PathBuf::from(row.get::<_, String>(2)?),
        alias: row.get(3)?,
    })
}

fn not_found(entity: &'static str, id: impl std::fmt::Display) -> DomainError {
    DomainError::NotFound {
        entity,
        id: id.to_string(),
    }
}

fn parse_uuid_at(idx: usize, text: &str) -> rusqlite::Result<Uuid> {
    Uuid::parse_str(text).map_err(|_| {
        rusqlite::Error::InvalidColumnType(idx, "bad uuid".to_string(), rusqlite::types::Type::Text)
    })
}

fn uuid_at(row: &rusqlite::Row<'_>, idx: usize) -> rusqlite::Result<Uuid> {
    let text: String = row.get(idx)?;
    parse_uuid_at(idx, &text)
}

fn opt_uuid_at(row: &rusqlite::Row<'_>, idx: usize) -> rusqlite::Result<Option<Uuid>> {
    let text: Option<String> = row.get(idx)?;
    text.as_deref().map(|t| parse_uuid_at(idx, t)).transpose()
}

/// Fail with `NotFound` when the parent row a link/list operation is scoped
/// to does not exist. `table` is always an internal literal at call sites.
fn ensure_parent_exists(
    conn: &rusqlite::Connection,
    table: &str,
    entity: &'static str,
    id: &str,
) -> DomainResult<()> {
    let found: Option<i64> = conn
        .query_row(&format!("SELECT 1 FROM {table} WHERE id = ?1"), [id], |r| {
            r.get(0)
        })
        .optional()
        .map_err(storage_err)?;
    if found.is_none() {
        return Err(not_found(entity, id));
    }
    Ok(())
}

fn query_link_ids(
    conn: &rusqlite::Connection,
    sql: &str,
    parent_id: &str,
) -> DomainResult<Vec<Uuid>> {
    let mut stmt = conn.prepare(sql).map_err(storage_err)?;
    let mut rows = stmt.query([parent_id]).map_err(storage_err)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().map_err(storage_err)? {
        out.push(uuid_at(row, 0).map_err(storage_err)?);
    }
    Ok(out)
}

const SKILL_COLS: &str =
    "id, canonical_path, name, description, project_id, version, tags, category";

fn row_to_skill(row: &rusqlite::Row<'_>) -> rusqlite::Result<SkillMeta> {
    Ok(SkillMeta {
        id: SkillId(uuid_at(row, 0)?),
        canonical_path: PathBuf::from(row.get::<_, String>(1)?),
        name: row.get(2)?,
        description: row.get(3)?,
        project_id: opt_uuid_at(row, 4)?.map(ProjectId),
        version: row.get(5)?,
        tags: row
            .get::<_, String>(6)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default(),
        category: row.get(7).unwrap_or_default(),
    })
}

fn row_to_command(row: &rusqlite::Row<'_>) -> rusqlite::Result<Command> {
    Ok(Command {
        id: CommandId(uuid_at(row, 0)?),
        name: row.get(1)?,
        icon: row.get(2)?,
    })
}

fn row_to_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task {
        id: TaskId(uuid_at(row, 0)?),
        project_id: ProjectId(uuid_at(row, 1)?),
        title: row.get(2)?,
        body: row.get(3)?,
        done: row.get::<_, i64>(4)? != 0,
        sort: row.get(5)?,
    })
}

fn row_to_package(row: &rusqlite::Row<'_>) -> rusqlite::Result<Package> {
    Ok(Package {
        id: PackageId(uuid_at(row, 0)?),
        name: row.get(1)?,
        source_url: row.get(2)?,
        version: row.get(3)?,
    })
}

fn row_to_collection(row: &rusqlite::Row<'_>) -> rusqlite::Result<Collection> {
    Ok(Collection {
        id: CollectionId(uuid_at(row, 0)?),
        name: row.get(1)?,
    })
}

impl ProjectRepo for Store {
    fn insert_project(&self, project: &Project) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.execute(
            "INSERT INTO projects (id, name, path, alias) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![
                project.id.to_string(),
                project.name,
                project.path.display().to_string(),
                project.alias,
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn project(&self, id: ProjectId) -> DomainResult<Project> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.query_row(
            &format!("SELECT {PROJECT_COLS} FROM projects WHERE id = ?1"),
            [id.to_string()],
            row_to_project,
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => DomainError::NotFound {
                entity: "project",
                id: id.to_string(),
            },
            other => storage_err(other),
        })
    }

    fn project_by_path(&self, path: &Path) -> DomainResult<Option<Project>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {PROJECT_COLS} FROM projects WHERE path = ?1"
            ))
            .map_err(storage_err)?;
        let mut rows = stmt
            .query([path.display().to_string()])
            .map_err(storage_err)?;
        match rows.next().map_err(storage_err)? {
            Some(row) => Ok(Some(row_to_project(row).map_err(storage_err)?)),
            None => Ok(None),
        }
    }

    fn list_projects(&self) -> DomainResult<Vec<Project>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {PROJECT_COLS} FROM projects ORDER BY name"
            ))
            .map_err(storage_err)?;
        let mut rows = stmt.query([]).map_err(storage_err)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(storage_err)? {
            out.push(row_to_project(row).map_err(storage_err)?);
        }
        Ok(out)
    }

    fn delete_project(&self, id: ProjectId) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let deleted = conn
            .execute("DELETE FROM projects WHERE id = ?1", [id.to_string()])
            .map_err(storage_err)?;
        if deleted == 0 {
            return Err(DomainError::NotFound {
                entity: "project",
                id: id.to_string(),
            });
        }
        Ok(())
    }
}

impl SettingsRepo for Store {
    fn get_setting(&self, key: &str) -> DomainResult<Option<serde_json::Value>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let raw: Result<String, rusqlite::Error> = conn.query_row(
            "SELECT value_json FROM settings WHERE key = ?1",
            [key],
            |r| r.get(0),
        );
        match raw {
            Ok(text) => serde_json::from_str(&text)
                .map(Some)
                .map_err(|e| DomainError::Storage(format!("decode setting {key}: {e}"))),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(storage_err(e)),
        }
    }

    fn set_setting(&self, key: &str, value: serde_json::Value) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.execute(
            "INSERT INTO settings (key, value_json) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            rusqlite::params![key, value.to_string()],
        )
        .map_err(storage_err)?;
        Ok(())
    }
}

// Semantic choices for the repos below (documented because the frozen
// traits do not spell them out):
// - `list_skills(None)` means "no project filter" (all skills);
//   `Some(id)` means only that project's skills.
// - `skill_state` returns the default state when no `skill_state` row
//   exists, regardless of whether the skill row itself exists.
// - Link-list getters (`command_skills`, `package_skills`,
//   `collection_projects`) are scoped to a parent identity like the
//   single-entity getters, so a missing parent is `NotFound`, not an
//   empty list. Plain collection/filter queries (`list_*`,
//   `tasks_for_project`) return empty instead.
// - `set_*_links` replaces atomically in one transaction: a missing
//   parent is `NotFound`; a missing child surfaces as a storage (FK
//   constraint) error and the previous links are left untouched.

impl SkillRepo for Store {
    fn upsert_skill(&self, upsert: &SkillUpsert) -> DomainResult<SkillId> {
        let mut conn = self.conn.lock().expect("store mutex poisoned");
        let tx = conn.transaction().map_err(storage_err)?;
        let path = upsert.canonical_path.display().to_string();
        let tags_json = serde_json::to_string(&upsert.tags)
            .map_err(|e| DomainError::Storage(format!("encode skill tags: {e}")))?;
        let project_id = upsert.project_id.map(|p| p.to_string());
        let existing: Option<String> = tx
            .query_row(
                "SELECT id FROM skills WHERE canonical_path = ?1",
                [&path],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage_err)?;
        let skill_id = match existing {
            Some(id_text) => {
                let parsed = Uuid::parse_str(&id_text)
                    .map_err(|e| DomainError::Storage(format!("decode skill id {id_text}: {e}")))?;
                let id = SkillId(parsed);
                tx.execute(
                    "UPDATE skills
                     SET name = ?1, description = ?2, project_id = ?3,
                         version = ?4, tags = ?5, category = ?6, discovered_at = unixepoch()
                     WHERE id = ?7",
                    rusqlite::params![
                        upsert.name,
                        upsert.description,
                        project_id,
                        upsert.version,
                        tags_json,
                        upsert.category,
                        id.to_string(),
                    ],
                )
                .map_err(storage_err)?;
                id
            }
            None => {
                let id = SkillId::new();
                tx.execute(
                    "INSERT INTO skills
                         (id, canonical_path, name, description, project_id, version, tags, category)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    rusqlite::params![
                        id.to_string(),
                        path,
                        upsert.name,
                        upsert.description,
                        project_id,
                        upsert.version,
                        tags_json,
                        upsert.category,
                    ],
                )
                .map_err(storage_err)?;
                id
            }
        };
        // FTS5 has no FK cascade: replace the index row in the same tx so
        // the index can never drift from the inventory row.
        tx.execute(
            "DELETE FROM skill_search WHERE skill_id = ?1",
            [skill_id.to_string()],
        )
        .map_err(storage_err)?;
        tx.execute(
            "INSERT INTO skill_search (skill_id, name, description, body_text, tags)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                skill_id.to_string(),
                upsert.name,
                upsert.description,
                upsert.body_text,
                upsert.tags.join(" "),
            ],
        )
        .map_err(storage_err)?;
        tx.commit().map_err(storage_err)?;
        Ok(skill_id)
    }

    fn skill(&self, id: SkillId) -> DomainResult<SkillMeta> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.query_row(
            &format!("SELECT {SKILL_COLS} FROM skills WHERE id = ?1"),
            [id.to_string()],
            row_to_skill,
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => not_found("skill", id),
            other => storage_err(other),
        })
    }

    fn skill_by_path(&self, path: &Path) -> DomainResult<Option<SkillMeta>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {SKILL_COLS} FROM skills WHERE canonical_path = ?1"
            ))
            .map_err(storage_err)?;
        let mut rows = stmt
            .query([path.display().to_string()])
            .map_err(storage_err)?;
        match rows.next().map_err(storage_err)? {
            Some(row) => Ok(Some(row_to_skill(row).map_err(storage_err)?)),
            None => Ok(None),
        }
    }

    fn list_skills(&self, project_id: Option<ProjectId>) -> DomainResult<Vec<SkillMeta>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {SKILL_COLS} FROM skills
                 WHERE (?1 IS NULL OR project_id = ?1)
                 ORDER BY name, canonical_path"
            ))
            .map_err(storage_err)?;
        let mut rows = stmt
            .query(rusqlite::params![project_id.map(|p| p.to_string())])
            .map_err(storage_err)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(storage_err)? {
            out.push(row_to_skill(row).map_err(storage_err)?);
        }
        Ok(out)
    }

    fn delete_skill(&self, id: SkillId) -> DomainResult<()> {
        let mut conn = self.conn.lock().expect("store mutex poisoned");
        let tx = conn.transaction().map_err(storage_err)?;
        let deleted = tx
            .execute("DELETE FROM skills WHERE id = ?1", [id.to_string()])
            .map_err(storage_err)?;
        if deleted == 0 {
            return Err(not_found("skill", id));
        }
        // FK cascades clear skill_state/links; the FTS row must go
        // explicitly (FTS5 tables have no FK cascade).
        tx.execute(
            "DELETE FROM skill_search WHERE skill_id = ?1",
            [id.to_string()],
        )
        .map_err(storage_err)?;
        tx.commit().map_err(storage_err)?;
        Ok(())
    }

    fn set_skill_state(&self, state: &UserSkillState) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.execute(
            "INSERT INTO skill_state (skill_id, starred, archived, annotations, updated_at)
             VALUES (?1, ?2, ?3, ?4, unixepoch())
             ON CONFLICT(skill_id) DO UPDATE SET
                 starred = excluded.starred,
                 archived = excluded.archived,
                 annotations = excluded.annotations,
                 updated_at = unixepoch()",
            rusqlite::params![
                state.skill_id.to_string(),
                i64::from(state.starred),
                i64::from(state.archived),
                state.annotations.to_string(),
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn skill_state(&self, id: SkillId) -> DomainResult<UserSkillState> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let row: Option<(i64, i64, String)> = conn
            .query_row(
                "SELECT starred, archived, annotations FROM skill_state WHERE skill_id = ?1",
                [id.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(storage_err)?;
        match row {
            None => Ok(UserSkillState {
                skill_id: id,
                ..Default::default()
            }),
            Some((starred, archived, annotations)) => {
                let annotations: serde_json::Value =
                    serde_json::from_str(&annotations).map_err(|e| {
                        DomainError::Storage(format!("decode annotations for skill {id}: {e}"))
                    })?;
                Ok(UserSkillState {
                    skill_id: id,
                    starred: starred != 0,
                    archived: archived != 0,
                    annotations,
                })
            }
        }
    }
}

impl CommandRepo for Store {
    fn insert_command(&self, command: &Command) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.execute(
            "INSERT INTO commands (id, name, icon) VALUES (?1, ?2, ?3)",
            rusqlite::params![command.id.to_string(), command.name, command.icon],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn update_command(&self, command: &Command) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let updated = conn
            .execute(
                "UPDATE commands SET name = ?1, icon = ?2 WHERE id = ?3",
                rusqlite::params![command.name, command.icon, command.id.to_string()],
            )
            .map_err(storage_err)?;
        if updated == 0 {
            return Err(not_found("command", command.id));
        }
        Ok(())
    }

    fn list_commands(&self) -> DomainResult<Vec<Command>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let mut stmt = conn
            .prepare("SELECT id, name, icon FROM commands ORDER BY sort, name")
            .map_err(storage_err)?;
        let mut rows = stmt.query([]).map_err(storage_err)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(storage_err)? {
            out.push(row_to_command(row).map_err(storage_err)?);
        }
        Ok(out)
    }

    fn delete_command(&self, id: CommandId) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let deleted = conn
            .execute("DELETE FROM commands WHERE id = ?1", [id.to_string()])
            .map_err(storage_err)?;
        if deleted == 0 {
            return Err(not_found("command", id));
        }
        Ok(())
    }

    fn set_command_skills(&self, id: CommandId, skills: &[SkillId]) -> DomainResult<()> {
        let mut conn = self.conn.lock().expect("store mutex poisoned");
        let tx = conn.transaction().map_err(storage_err)?;
        ensure_parent_exists(&tx, "commands", "command", &id.to_string())?;
        tx.execute(
            "DELETE FROM command_skills WHERE command_id = ?1",
            [id.to_string()],
        )
        .map_err(storage_err)?;
        for (index, skill_id) in skills.iter().enumerate() {
            let sort = i64::try_from(index).unwrap_or(i64::MAX);
            tx.execute(
                "INSERT INTO command_skills (command_id, skill_id, sort)
                 VALUES (?1, ?2, ?3)",
                rusqlite::params![id.to_string(), skill_id.to_string(), sort],
            )
            .map_err(storage_err)?;
        }
        tx.commit().map_err(storage_err)?;
        Ok(())
    }

    fn command_skills(&self, id: CommandId) -> DomainResult<Vec<SkillId>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        ensure_parent_exists(&conn, "commands", "command", &id.to_string())?;
        let ids = query_link_ids(
            &conn,
            "SELECT skill_id FROM command_skills WHERE command_id = ?1 ORDER BY sort, rowid",
            &id.to_string(),
        )?;
        Ok(ids.into_iter().map(SkillId).collect())
    }
}

impl TaskRepo for Store {
    fn insert_task(&self, task: &Task) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.execute(
            "INSERT INTO tasks (id, project_id, title, body, done, sort)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                task.id.to_string(),
                task.project_id.to_string(),
                task.title,
                task.body,
                i64::from(task.done),
                task.sort,
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn update_task(&self, task: &Task) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let updated = conn
            .execute(
                "UPDATE tasks
                 SET project_id = ?1, title = ?2, body = ?3, done = ?4,
                     sort = ?5, updated_at = unixepoch()
                 WHERE id = ?6",
                rusqlite::params![
                    task.project_id.to_string(),
                    task.title,
                    task.body,
                    i64::from(task.done),
                    task.sort,
                    task.id.to_string(),
                ],
            )
            .map_err(storage_err)?;
        if updated == 0 {
            return Err(not_found("task", task.id));
        }
        Ok(())
    }

    fn tasks_for_project(&self, project_id: ProjectId) -> DomainResult<Vec<Task>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let mut stmt = conn
            .prepare(
                "SELECT id, project_id, title, body, done, sort FROM tasks
                 WHERE project_id = ?1
                 ORDER BY sort, created_at, rowid",
            )
            .map_err(storage_err)?;
        let mut rows = stmt.query([project_id.to_string()]).map_err(storage_err)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(storage_err)? {
            out.push(row_to_task(row).map_err(storage_err)?);
        }
        Ok(out)
    }

    fn delete_task(&self, id: TaskId) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let deleted = conn
            .execute("DELETE FROM tasks WHERE id = ?1", [id.to_string()])
            .map_err(storage_err)?;
        if deleted == 0 {
            return Err(not_found("task", id));
        }
        Ok(())
    }
}

impl PackageRepo for Store {
    fn insert_package(&self, package: &Package) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.execute(
            "INSERT INTO packages (id, name, source_url, version)
             VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![
                package.id.to_string(),
                package.name,
                package.source_url,
                package.version,
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn update_package(&self, package: &Package) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let updated = conn
            .execute(
                "UPDATE packages SET name = ?1, source_url = ?2, version = ?3 WHERE id = ?4",
                rusqlite::params![
                    package.name,
                    package.source_url,
                    package.version,
                    package.id.to_string(),
                ],
            )
            .map_err(storage_err)?;
        if updated == 0 {
            return Err(not_found("package", package.id));
        }
        Ok(())
    }

    fn list_packages(&self) -> DomainResult<Vec<Package>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let mut stmt = conn
            .prepare("SELECT id, name, source_url, version FROM packages ORDER BY name")
            .map_err(storage_err)?;
        let mut rows = stmt.query([]).map_err(storage_err)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(storage_err)? {
            out.push(row_to_package(row).map_err(storage_err)?);
        }
        Ok(out)
    }

    fn delete_package(&self, id: PackageId) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let deleted = conn
            .execute("DELETE FROM packages WHERE id = ?1", [id.to_string()])
            .map_err(storage_err)?;
        if deleted == 0 {
            return Err(not_found("package", id));
        }
        Ok(())
    }

    fn set_package_skills(&self, id: PackageId, skills: &[SkillId]) -> DomainResult<()> {
        let mut conn = self.conn.lock().expect("store mutex poisoned");
        let tx = conn.transaction().map_err(storage_err)?;
        ensure_parent_exists(&tx, "packages", "package", &id.to_string())?;
        tx.execute(
            "DELETE FROM package_skills WHERE package_id = ?1",
            [id.to_string()],
        )
        .map_err(storage_err)?;
        for skill_id in skills {
            tx.execute(
                "INSERT INTO package_skills (package_id, skill_id) VALUES (?1, ?2)",
                rusqlite::params![id.to_string(), skill_id.to_string()],
            )
            .map_err(storage_err)?;
        }
        tx.commit().map_err(storage_err)?;
        Ok(())
    }

    fn package_skills(&self, id: PackageId) -> DomainResult<Vec<SkillId>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        ensure_parent_exists(&conn, "packages", "package", &id.to_string())?;
        // `package_skills` has no sort column (schema v1): insertion
        // (rowid) order is the link order.
        let ids = query_link_ids(
            &conn,
            "SELECT skill_id FROM package_skills WHERE package_id = ?1 ORDER BY rowid",
            &id.to_string(),
        )?;
        Ok(ids.into_iter().map(SkillId).collect())
    }
}

impl CollectionRepo for Store {
    fn insert_collection(&self, collection: &Collection) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.execute(
            "INSERT INTO collections (id, name) VALUES (?1, ?2)",
            rusqlite::params![collection.id.to_string(), collection.name],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn list_collections(&self) -> DomainResult<Vec<Collection>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let mut stmt = conn
            .prepare("SELECT id, name FROM collections ORDER BY name")
            .map_err(storage_err)?;
        let mut rows = stmt.query([]).map_err(storage_err)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(storage_err)? {
            out.push(row_to_collection(row).map_err(storage_err)?);
        }
        Ok(out)
    }

    fn delete_collection(&self, id: CollectionId) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let deleted = conn
            .execute("DELETE FROM collections WHERE id = ?1", [id.to_string()])
            .map_err(storage_err)?;
        if deleted == 0 {
            return Err(not_found("collection", id));
        }
        Ok(())
    }

    fn set_collection_projects(
        &self,
        id: CollectionId,
        projects: &[ProjectId],
    ) -> DomainResult<()> {
        let mut conn = self.conn.lock().expect("store mutex poisoned");
        let tx = conn.transaction().map_err(storage_err)?;
        ensure_parent_exists(&tx, "collections", "collection", &id.to_string())?;
        tx.execute(
            "DELETE FROM collection_projects WHERE collection_id = ?1",
            [id.to_string()],
        )
        .map_err(storage_err)?;
        for (index, project_id) in projects.iter().enumerate() {
            let sort = i64::try_from(index).unwrap_or(i64::MAX);
            tx.execute(
                "INSERT INTO collection_projects (collection_id, project_id, sort)
                 VALUES (?1, ?2, ?3)",
                rusqlite::params![id.to_string(), project_id.to_string(), sort],
            )
            .map_err(storage_err)?;
        }
        tx.commit().map_err(storage_err)?;
        Ok(())
    }

    fn collection_projects(&self, id: CollectionId) -> DomainResult<Vec<ProjectId>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        ensure_parent_exists(&conn, "collections", "collection", &id.to_string())?;
        let ids = query_link_ids(
            &conn,
            "SELECT project_id FROM collection_projects
             WHERE collection_id = ?1 ORDER BY sort, rowid",
            &id.to_string(),
        )?;
        Ok(ids.into_iter().map(ProjectId).collect())
    }
}

impl ClipboardHistoryRepo for Store {
    fn record_clipboard(&self, text: &str) -> DomainResult<()> {
        if text.is_empty() {
            return Ok(());
        }
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.execute(
            "INSERT INTO clipboard_history (id, text) VALUES (?1, ?2)",
            rusqlite::params![uuid::Uuid::now_v7().to_string(), text],
        )
        .map_err(storage_err)?;
        // Bound growth: keep only the newest 50 entries.
        conn.execute(
            "DELETE FROM clipboard_history WHERE id NOT IN (
                 SELECT id FROM clipboard_history
                 ORDER BY created_at DESC, rowid DESC LIMIT 50
             )",
            [],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn clipboard_history(&self, limit: usize) -> DomainResult<Vec<ClipboardEntry>> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        let mut stmt = conn
            .prepare(
                "SELECT id, text, created_at FROM clipboard_history
                 ORDER BY created_at DESC, rowid DESC LIMIT ?1",
            )
            .map_err(storage_err)?;
        let mut rows = stmt
            .query([i64::try_from(limit).unwrap_or(i64::MAX)])
            .map_err(storage_err)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(storage_err)? {
            out.push(ClipboardEntry {
                id: row.get(0).map_err(storage_err)?,
                text: row.get(1).map_err(storage_err)?,
                created_at: row.get(2).map_err(storage_err)?,
            });
        }
        Ok(out)
    }

    fn clear_clipboard_history(&self) -> DomainResult<()> {
        let conn = self.conn.lock().expect("store mutex poisoned");
        conn.execute("DELETE FROM clipboard_history", [])
            .map_err(storage_err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_project() -> Project {
        Project {
            id: ProjectId::new(),
            name: "demo".to_string(),
            path: PathBuf::from("/home/test/demo"),
            alias: None,
        }
    }

    #[test]
    fn project_crud_roundtrip() {
        let store = Store::open_in_memory().unwrap();
        let project = sample_project();
        store.insert_project(&project).unwrap();
        assert_eq!(store.project(project.id).unwrap(), project);
        assert_eq!(
            store.project_by_path(&project.path).unwrap().unwrap().id,
            project.id
        );
        assert_eq!(store.list_projects().unwrap().len(), 1);
        store.delete_project(project.id).unwrap();
        assert!(store.project_by_path(&project.path).unwrap().is_none());
        assert!(matches!(
            store.project(project.id),
            Err(DomainError::NotFound { .. })
        ));
    }

    #[test]
    fn duplicate_path_is_storage_error_not_silent() {
        let store = Store::open_in_memory().unwrap();
        let a = sample_project();
        let mut b = sample_project();
        b.id = ProjectId::new();
        store.insert_project(&a).unwrap();
        // a and b share the path: UNIQUE constraint must surface as an error.
        assert!(store.insert_project(&b).is_err());
        assert_eq!(store.list_projects().unwrap().len(), 1);
    }

    #[test]
    fn settings_roundtrip_and_upsert() {
        let store = Store::open_in_memory().unwrap();
        assert!(store.get_setting("theme").unwrap().is_none());
        store
            .set_setting("theme", serde_json::json!({"mode": "dark"}))
            .unwrap();
        store
            .set_setting("theme", serde_json::json!({"mode": "light"}))
            .unwrap();
        assert_eq!(
            store.get_setting("theme").unwrap().unwrap(),
            serde_json::json!({"mode": "light"})
        );
    }

    fn insert_sample_project(store: &Store, name: &str, path: &str) -> Project {
        let project = Project {
            id: ProjectId::new(),
            name: name.to_string(),
            path: PathBuf::from(path),
            alias: None,
        };
        store.insert_project(&project).unwrap();
        project
    }

    fn sample_upsert(path: &str, name: &str) -> SkillUpsert {
        SkillUpsert {
            canonical_path: PathBuf::from(path),
            name: name.to_string(),
            description: format!("{name} description"),
            project_id: None,
            version: Some("1.0.0".to_string()),
            tags: vec!["alpha".to_string()],
            category: "Testing".to_string(),
            body_text: format!("body of {name}"),
        }
    }

    fn fts_skill_ids(store: &Store, token: &str) -> Vec<String> {
        let conn = store.conn.lock().expect("store mutex poisoned");
        let sql = format!("SELECT skill_id FROM skill_search WHERE skill_search MATCH '{token}'");
        let mut stmt = conn.prepare(&sql).unwrap();
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    fn assert_not_found<T: std::fmt::Debug>(result: DomainResult<T>, entity: &str) {
        match result {
            Err(DomainError::NotFound { entity: actual, .. }) => assert_eq!(actual, entity),
            other => panic!("expected NotFound({entity}), got {other:?}"),
        }
    }

    #[test]
    fn skill_upsert_id_stable_across_rescan() {
        let store = Store::open_in_memory().unwrap();
        let path = "/home/test/skills/alpha/SKILL.md";
        let first = store.upsert_skill(&sample_upsert(path, "alpha")).unwrap();
        assert_eq!(store.skill(first).unwrap().name, "alpha");
        assert_eq!(
            store.skill_by_path(Path::new(path)).unwrap().unwrap().id,
            first
        );

        let mut rescan = sample_upsert(path, "alpha");
        rescan.description = "changed description".to_string();
        rescan.version = Some("2.0.0".to_string());
        rescan.tags = vec!["beta".to_string(), "gamma".to_string()];
        let second = store.upsert_skill(&rescan).unwrap();
        assert_eq!(second, first);
        assert_eq!(
            store.skill(first).unwrap().description,
            "changed description"
        );
        assert_eq!(store.list_skills(None).unwrap().len(), 1);
        assert!(
            store
                .list_skills(Some(ProjectId::new()))
                .unwrap()
                .is_empty()
        );
        // V2 columns carry the rescan's version/tags as JSON text.
        let conn = store.conn.lock().expect("store mutex poisoned");
        let (version, tags): (Option<String>, String) = conn
            .query_row(
                "SELECT version, tags FROM skills WHERE id = ?1",
                [first.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(version.as_deref(), Some("2.0.0"));
        assert_eq!(tags, "[\"beta\",\"gamma\"]");
    }

    #[test]
    fn skill_fts_follows_upsert_and_is_deleted_with_skill() {
        let store = Store::open_in_memory().unwrap();
        let mut upsert = sample_upsert("/home/test/skills/fts/SKILL.md", "fts");
        upsert.body_text = "a body containing zqxwtoken42 inside".to_string();
        upsert.tags = vec!["findmezz".to_string()];
        let id = store.upsert_skill(&upsert).unwrap();
        assert_eq!(fts_skill_ids(&store, "zqxwtoken42"), [id.to_string()]);
        assert_eq!(fts_skill_ids(&store, "findmezz"), [id.to_string()]);

        // A rescan replaces the FTS row: the old token must not linger.
        upsert.body_text = "plain replacement body".to_string();
        upsert.tags = Vec::new();
        assert_eq!(store.upsert_skill(&upsert).unwrap(), id);
        assert!(fts_skill_ids(&store, "zqxwtoken42").is_empty());
        assert!(fts_skill_ids(&store, "findmezz").is_empty());

        upsert.body_text = "zqxwtoken42 returns".to_string();
        store.upsert_skill(&upsert).unwrap();
        assert_eq!(fts_skill_ids(&store, "zqxwtoken42"), [id.to_string()]);

        store.delete_skill(id).unwrap();
        assert!(fts_skill_ids(&store, "zqxwtoken42").is_empty());
        assert!(
            store
                .skill_by_path(&upsert.canonical_path)
                .unwrap()
                .is_none()
        );
        assert_not_found(store.skill(id), "skill");
        assert_not_found(store.delete_skill(id), "skill");
    }

    #[test]
    fn skill_upsert_fk_violation_surfaces_and_rolls_back() {
        let store = Store::open_in_memory().unwrap();
        let mut upsert = sample_upsert("/home/test/skills/ghost/SKILL.md", "ghost");
        upsert.project_id = Some(ProjectId::new());
        upsert.body_text = "ghosttoken99 body".to_string();
        match store.upsert_skill(&upsert) {
            Err(DomainError::Storage(msg)) => {
                assert!(msg.contains("FOREIGN KEY"), "unexpected error: {msg}");
            }
            other => panic!("expected storage FK error, got {other:?}"),
        }
        assert!(
            store
                .skill_by_path(&upsert.canonical_path)
                .unwrap()
                .is_none()
        );
        assert!(fts_skill_ids(&store, "ghosttoken99").is_empty());
    }

    #[test]
    fn skill_state_roundtrip_default_and_upsert() {
        let store = Store::open_in_memory().unwrap();
        let id = store
            .upsert_skill(&sample_upsert("/home/test/skills/state/SKILL.md", "state"))
            .unwrap();
        // No row yet: documented default, even though the skill exists.
        assert_eq!(
            store.skill_state(id).unwrap(),
            UserSkillState {
                skill_id: id,
                starred: false,
                archived: false,
                annotations: serde_json::Value::Null,
            }
        );
        let state = UserSkillState {
            skill_id: id,
            starred: true,
            archived: false,
            annotations: serde_json::json!({"note": "hi", "points": [[1, 2]]}),
        };
        store.set_skill_state(&state).unwrap();
        assert_eq!(store.skill_state(id).unwrap(), state);
        // Second set exercises ON CONFLICT(skill_id) DO UPDATE.
        let updated = UserSkillState {
            starred: false,
            archived: true,
            annotations: serde_json::Value::Null,
            ..state
        };
        store.set_skill_state(&updated).unwrap();
        assert_eq!(store.skill_state(id).unwrap(), updated);
        // A rescan reuses the id, so the state row stays attached.
        store
            .upsert_skill(&sample_upsert("/home/test/skills/state/SKILL.md", "state"))
            .unwrap();
        assert_eq!(store.skill_state(id).unwrap(), updated);
        // Setting state for a missing skill hits the FK as a storage error.
        let ghost = UserSkillState {
            skill_id: SkillId::new(),
            ..Default::default()
        };
        assert!(store.set_skill_state(&ghost).is_err());
    }

    #[test]
    fn command_links_replace_not_append_and_keep_order() {
        let store = Store::open_in_memory().unwrap();
        let s1 = store
            .upsert_skill(&sample_upsert("/home/test/skills/c1/SKILL.md", "c1"))
            .unwrap();
        let s2 = store
            .upsert_skill(&sample_upsert("/home/test/skills/c2/SKILL.md", "c2"))
            .unwrap();
        let s3 = store
            .upsert_skill(&sample_upsert("/home/test/skills/c3/SKILL.md", "c3"))
            .unwrap();
        let command = Command {
            id: CommandId::new(),
            name: "daily".to_string(),
            icon: Some("bolt".to_string()),
        };
        store.insert_command(&command).unwrap();
        assert_eq!(store.list_commands().unwrap(), vec![command.clone()]);

        store.set_command_skills(command.id, &[s2, s1]).unwrap();
        assert_eq!(store.command_skills(command.id).unwrap(), [s2, s1]);
        store.set_command_skills(command.id, &[s3]).unwrap();
        assert_eq!(store.command_skills(command.id).unwrap(), [s3]);
        store.set_command_skills(command.id, &[]).unwrap();
        assert!(store.command_skills(command.id).unwrap().is_empty());

        // A bad child rolls the whole replacement back.
        store.set_command_skills(command.id, &[s1, s2]).unwrap();
        let bogus = SkillId::new();
        match store.set_command_skills(command.id, &[bogus]) {
            Err(DomainError::Storage(msg)) => {
                assert!(msg.contains("FOREIGN KEY"), "unexpected error: {msg}");
            }
            other => panic!("expected storage FK error, got {other:?}"),
        }
        assert_eq!(store.command_skills(command.id).unwrap(), [s1, s2]);

        let missing = CommandId::new();
        assert_not_found(store.set_command_skills(missing, &[s1]), "command");
        assert_not_found(store.command_skills(missing), "command");

        store.delete_command(command.id).unwrap();
        assert!(store.list_commands().unwrap().is_empty());
        assert_not_found(store.command_skills(command.id), "command");
        assert_not_found(store.delete_command(command.id), "command");
    }

    #[test]
    fn task_ordering_update_and_delete() {
        let store = Store::open_in_memory().unwrap();
        let project = insert_sample_project(&store, "demo", "/home/test/demo");
        let make_task = |title: &str| Task {
            id: TaskId::new(),
            project_id: project.id,
            title: title.to_string(),
            body: String::new(),
            done: false,
            sort: 0,
        };
        let (t1, t2, t3) = (make_task("first"), make_task("second"), make_task("third"));
        for task in [&t1, &t2, &t3] {
            store.insert_task(task).unwrap();
        }
        let ids = |store: &Store| -> Vec<TaskId> {
            store
                .tasks_for_project(project.id)
                .unwrap()
                .iter()
                .map(|t| t.id)
                .collect()
        };
        assert_eq!(ids(&store), [t1.id, t2.id, t3.id]);

        // sort is primary, created_at secondary (direct row edits:
        // `sort` is on the domain type now, `created_at` stays DB-only).
        {
            let conn = store.conn.lock().expect("store mutex poisoned");
            conn.execute(
                "UPDATE tasks SET sort = 10, created_at = 100 WHERE id = ?1",
                [t1.id.to_string()],
            )
            .unwrap();
            conn.execute(
                "UPDATE tasks SET sort = 0, created_at = 200 WHERE id = ?1",
                [t2.id.to_string()],
            )
            .unwrap();
            conn.execute(
                "UPDATE tasks SET sort = 0, created_at = 100 WHERE id = ?1",
                [t3.id.to_string()],
            )
            .unwrap();
        }
        assert_eq!(ids(&store), [t3.id, t2.id, t1.id]);

        let mut edited = t2.clone();
        edited.title = "second (edited)".to_string();
        edited.body = "notes".to_string();
        edited.done = true;
        store.update_task(&edited).unwrap();
        let fetched = store
            .tasks_for_project(project.id)
            .unwrap()
            .into_iter()
            .find(|t| t.id == t2.id)
            .unwrap();
        assert_eq!(fetched, edited);

        let ghost = Task {
            id: TaskId::new(),
            project_id: project.id,
            title: "ghost".to_string(),
            body: String::new(),
            done: false,
            sort: 0,
        };
        assert_not_found(store.update_task(&ghost), "task");
        let orphan = Task {
            project_id: ProjectId::new(),
            ..make_task("orphan")
        };
        assert!(store.insert_task(&orphan).is_err());

        store.delete_task(t1.id).unwrap();
        assert_eq!(ids(&store), [t3.id, t2.id]);
        assert_not_found(store.delete_task(t1.id), "task");
    }

    #[test]
    fn package_links_replace() {
        let store = Store::open_in_memory().unwrap();
        let s1 = store
            .upsert_skill(&sample_upsert("/home/test/skills/p1/SKILL.md", "p1"))
            .unwrap();
        let s2 = store
            .upsert_skill(&sample_upsert("/home/test/skills/p2/SKILL.md", "p2"))
            .unwrap();
        let package = Package {
            id: PackageId::new(),
            name: "pack".to_string(),
            source_url: "https://example.test/pack.git".to_string(),
            version: Some("3.1.4".to_string()),
        };
        store.insert_package(&package).unwrap();
        assert_eq!(store.list_packages().unwrap(), vec![package.clone()]);

        store.set_package_skills(package.id, &[s2, s1]).unwrap();
        assert_eq!(store.package_skills(package.id).unwrap(), [s2, s1]);
        store.set_package_skills(package.id, &[s1]).unwrap();
        assert_eq!(store.package_skills(package.id).unwrap(), [s1]);

        let missing = PackageId::new();
        assert_not_found(store.set_package_skills(missing, &[s1]), "package");
        assert_not_found(store.package_skills(missing), "package");

        store.delete_package(package.id).unwrap();
        assert!(store.list_packages().unwrap().is_empty());
        assert_not_found(store.package_skills(package.id), "package");
        assert_not_found(store.delete_package(package.id), "package");
    }

    #[test]
    fn collection_projects_ordered_replace() {
        let store = Store::open_in_memory().unwrap();
        let p1 = insert_sample_project(&store, "one", "/home/test/one");
        let p2 = insert_sample_project(&store, "two", "/home/test/two");
        let collection = Collection {
            id: CollectionId::new(),
            name: "work".to_string(),
        };
        store.insert_collection(&collection).unwrap();
        assert_eq!(store.list_collections().unwrap(), vec![collection.clone()]);
        // Collection names are UNIQUE in the schema.
        let duplicate = Collection {
            id: CollectionId::new(),
            name: "work".to_string(),
        };
        assert!(store.insert_collection(&duplicate).is_err());

        store
            .set_collection_projects(collection.id, &[p2.id, p1.id])
            .unwrap();
        assert_eq!(
            store.collection_projects(collection.id).unwrap(),
            [p2.id, p1.id]
        );
        store
            .set_collection_projects(collection.id, &[p1.id])
            .unwrap();
        assert_eq!(store.collection_projects(collection.id).unwrap(), [p1.id]);

        let missing = CollectionId::new();
        assert_not_found(
            store.set_collection_projects(missing, &[p1.id]),
            "collection",
        );
        assert_not_found(store.collection_projects(missing), "collection");

        store.delete_collection(collection.id).unwrap();
        assert!(store.list_collections().unwrap().is_empty());
        assert_not_found(store.delete_collection(collection.id), "collection");
    }

    #[test]
    fn delete_project_cascades_links_tasks_and_nulls_skill_project() {
        let store = Store::open_in_memory().unwrap();
        let project = insert_sample_project(&store, "demo", "/home/test/demo");
        let collection = Collection {
            id: CollectionId::new(),
            name: "keep".to_string(),
        };
        store.insert_collection(&collection).unwrap();
        store
            .set_collection_projects(collection.id, &[project.id])
            .unwrap();
        let mut upsert = sample_upsert("/home/test/skills/cascade/SKILL.md", "cascade");
        upsert.project_id = Some(project.id);
        let skill_id = store.upsert_skill(&upsert).unwrap();
        store
            .set_skill_state(&UserSkillState {
                skill_id,
                starred: true,
                ..Default::default()
            })
            .unwrap();
        store
            .insert_task(&Task {
                id: TaskId::new(),
                project_id: project.id,
                title: "doomed".to_string(),
                body: String::new(),
                done: false,
                sort: 0,
            })
            .unwrap();
        assert_eq!(store.list_skills(Some(project.id)).unwrap().len(), 1);

        store.delete_project(project.id).unwrap();

        // Collection survives; its project link cascades away.
        assert_eq!(
            store.collection_projects(collection.id).unwrap(),
            Vec::<ProjectId>::new()
        );
        // Skill survives with project_id SET NULL; its state survives too.
        assert_eq!(store.list_skills(None).unwrap().len(), 1);
        assert_eq!(store.skill(skill_id).unwrap().project_id, None);
        assert!(store.list_skills(Some(project.id)).unwrap().is_empty());
        assert!(store.skill_state(skill_id).unwrap().starred);
        // Tasks cascade with their project.
        assert!(store.tasks_for_project(project.id).unwrap().is_empty());
    }

    #[test]
    fn clipboard_history_order_prune_and_clear() {
        let store = Store::open_in_memory().unwrap();
        store.record_clipboard("").unwrap();
        assert!(store.clipboard_history(10).unwrap().is_empty());
        for i in 0..55 {
            store.record_clipboard(&format!("entry-{i}")).unwrap();
        }
        let history = store.clipboard_history(100).unwrap();
        assert_eq!(history.len(), 50, "pruned to newest 50");
        assert_eq!(history[0].text, "entry-54");
        assert_eq!(history[49].text, "entry-5");
        assert_eq!(store.clipboard_history(2).unwrap().len(), 2);
        store.clear_clipboard_history().unwrap();
        assert!(store.clipboard_history(10).unwrap().is_empty());
    }
}
