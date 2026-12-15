//! Ordered schema migrations. Append only — never edit a shipped migration,
//! write the next one. `user_version` tracks the applied index (1-based).

pub(crate) const MIGRATIONS: &[&str] = &[V1, V2, V3, V4];

const V1: &str = r"
CREATE TABLE projects (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    path        TEXT NOT NULL UNIQUE,
    alias       TEXT,
    created_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at  INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE TABLE collections (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL UNIQUE,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE TABLE collection_projects (
    collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    project_id    TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    sort          INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (collection_id, project_id)
);

CREATE TABLE skills (
    id              TEXT PRIMARY KEY,
    canonical_path  TEXT NOT NULL UNIQUE,
    name            TEXT NOT NULL,
    description     TEXT NOT NULL DEFAULT '',
    project_id      TEXT REFERENCES projects(id) ON DELETE SET NULL,
    discovered_at   INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX idx_skills_project ON skills(project_id);

CREATE TABLE skill_state (
    skill_id    TEXT PRIMARY KEY REFERENCES skills(id) ON DELETE CASCADE,
    starred     INTEGER NOT NULL DEFAULT 0 CHECK (starred IN (0,1)),
    archived    INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0,1)),
    annotations TEXT NOT NULL DEFAULT 'null',
    updated_at  INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE VIRTUAL TABLE skill_search USING fts5(
    skill_id UNINDEXED,
    name,
    description,
    body_text,
    tags,
    tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TABLE commands (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL,
    icon       TEXT,
    sort       INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE TABLE command_skills (
    command_id TEXT NOT NULL REFERENCES commands(id) ON DELETE CASCADE,
    skill_id   TEXT NOT NULL REFERENCES skills(id) ON DELETE CASCADE,
    sort       INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (command_id, skill_id)
);

CREATE TABLE tasks (
    id         TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    title      TEXT NOT NULL,
    body       TEXT NOT NULL DEFAULT '',
    done       INTEGER NOT NULL DEFAULT 0 CHECK (done IN (0,1)),
    sort       INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX idx_tasks_project ON tasks(project_id);

CREATE TABLE packages (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    source_url  TEXT NOT NULL,
    version     TEXT,
    installed_at INTEGER NOT NULL DEFAULT (unixepoch()),
    updated_at   INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE TABLE package_skills (
    package_id TEXT NOT NULL REFERENCES packages(id) ON DELETE CASCADE,
    skill_id   TEXT NOT NULL REFERENCES skills(id) ON DELETE CASCADE,
    PRIMARY KEY (package_id, skill_id)
);

CREATE TABLE settings (
    key        TEXT PRIMARY KEY,
    value_json TEXT NOT NULL
);

CREATE TABLE snaps (
    id             TEXT PRIMARY KEY,
    project_id     TEXT REFERENCES projects(id) ON DELETE SET NULL,
    image_path     TEXT NOT NULL,
    redaction_json TEXT,
    created_at     INTEGER NOT NULL DEFAULT (unixepoch())
);
";

/// V2: `skills` gains the `version`/`tags` columns fed by discovery
/// (`SkillUpsert`). `tags` is a JSON array text (`'[]'` for rows that
/// pre-date the column); the space-joined form lives only in FTS5.
const V2: &str = r"
ALTER TABLE skills ADD COLUMN version TEXT;
ALTER TABLE skills ADD COLUMN tags TEXT NOT NULL DEFAULT '[]';
";

const V3: &str = r"
ALTER TABLE skills ADD COLUMN category TEXT NOT NULL DEFAULT '';
";

const V4: &str = r"
CREATE TABLE clipboard_history (
    id         TEXT PRIMARY KEY,
    text       TEXT NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX idx_clipboard_created ON clipboard_history(created_at DESC);
";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;

    #[test]
    fn fresh_db_reaches_latest_with_skill_columns() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(store.schema_version().unwrap(), MIGRATIONS.len() as i64);
        let conn = store.conn.lock().unwrap();
        let mut stmt = conn.prepare("PRAGMA table_info(skills)").unwrap();
        let names: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(names.iter().any(|n| n == "version"), "{names:?}");
        assert!(names.iter().any(|n| n == "tags"), "{names:?}");
        assert!(names.iter().any(|n| n == "category"), "{names:?}");
    }

    #[test]
    fn v1_only_db_migrates_to_latest_preserving_rows() {
        // Hand-build a v1-only database file: apply only V1, stamp
        // user_version=1, seed a project row, then reopen through the
        // real Store::open path so the sequential runner applies V2+V3.
        let path = std::env::temp_dir().join(format!(
            "sm-store-migration-v1-v2-{}.db",
            uuid::Uuid::now_v7()
        ));
        let project_id = uuid::Uuid::now_v7();
        {
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.execute_batch(V1).unwrap();
            conn.pragma_update(None, "user_version", 1_i64).unwrap();
            conn.execute(
                "INSERT INTO projects (id, name, path) VALUES (?1, ?2, ?3)",
                rusqlite::params![project_id.to_string(), "seeded", "/home/test/seeded"],
            )
            .unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), MIGRATIONS.len() as i64);
        // Seeded row survives the V1 -> latest steps untouched.
        assert_eq!(store.project_count().unwrap(), 1);
        let conn = store.conn.lock().unwrap();
        let name: String = conn
            .query_row(
                "SELECT name FROM projects WHERE id = ?1",
                [project_id.to_string()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(name, "seeded");
        drop(conn);
        drop(store);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{}", path.display(), suffix));
        }
    }
}
