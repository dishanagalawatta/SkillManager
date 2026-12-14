# Sub-plan 01 — `sm-domain` + `sm-store` (Phase 1, lanes 01a/01b)

Clean slate: no JSON compat, no Python fixtures for storage. SQL schema is
designed fresh below; domain types are the contract both lanes code against.

## Lane 01a — `crates/sm-domain/` (pure, zero IO)

Owns: `types.rs`, `ports.rs` (frozen in 00), `errors.rs`, `formats.rs`.
`#![forbid(unsafe_code)]`; no fs/tokio/gtk deps (enforced by review).

- [ ] Entities (IDs = `uuid` v7 newtypes): `Project`, `Collection`, `SkillMeta`
  (parsed SKILL.md inventory row), `UserSkillState` (starred/archived/annotations
  keyed by canonical path), `Command`, `CommandSkill` (carry link), `Task`,
  `Package`, `PackageSkill`, `Setting` (typed keys), `SnapRecord` (history).
- [ ] Client reference formats as pure functions (`format_reference(skill, client)`)
  — port the *table* from `core/parsing/constants.py` (Claude Code, Codex,
  Cursor, OpenCode, Gemini CLI, Antigravity syntaxes are external ecosystem
  formats and remain interop surfaces).
- [ ] Ports traits: `Store` (or per-aggregate repos — prefer small traits:
  `ProjectRepo`, `SkillRepo`, `CommandRepo`, `TaskRepo`, `PackageRepo`,
  `SettingsRepo`), `ClipboardPort`, `HotkeyPort`, `ScreenshotPort`,
  `PastePort`, `NotifyPort`, `GitPort`, `SecretPort`.
- [ ] Canonical path rules for Linux paths (byte-exact, symlink-aware policy
  documented in code), from `quick_copy.canonical_path` intent.
- [ ] Tests: format goldens, path canonicalization, serde round-trips of the
  domain types themselves (DB row ↔ struct mapping lives in 01b).

Gate: types+traits compile with fakes in core/ui/mcp; ≥80% cov on pure logic.

## Lane 01b — `crates/sm-store/` (depends: sm-domain only) — SQLite primary store

Owns: connection setup, migrations, repo impls, FTS index maintenance.

Schema v1 (migrations applied sequentially, `user_version`):

```sql
projects        (id, name, path UNIQUE, alias, created_at, updated_at)
collections     (id, name, created_at)
collection_projects (collection_id, project_id, sort)          -- PK pair, FK cascade
skills          (id, canonical_path UNIQUE, name, description, source_project_id FK,
                 version, shard fields…, mtime_ns, size, discovered_at)
skill_state     (skill_id PK/FK, starred, archived, annotations_json, updated_at)
skill_search    FTS5 (skill_id, name, description, body_text, tags)
commands        (id, name, icon, sort, created_at)
command_skills  (command_id, skill_id, sort)
tasks           (id, project_id FK, title, body, done, sort, created_at, updated_at)
packages        (id, name, source_url, version, installed_at, updated_at)
package_skills  (package_id, skill_id)
settings        (key PRIMARY KEY, value_json)                   -- typed in domain
snaps           (id, project_id, image_path, created_at, redaction_json)
```

- [ ] `rusqlite` bundled; `PRAGMA journal_mode=WAL; foreign_keys=ON; busy_timeout=5000`.
  One `Connection` behind `Arc<Mutex<…>>` in store, or connection-per-task via
  pool wrapper — pick the simpler `Mutex<Connection>` first (single-user app),
  document the upgrade path.
- [ ] Migrations: `const MIGRATIONS: &[&str]`, apply in a transaction per step,
  bump `user_version`; test: fresh DB → v1; v1→v2 fixture migration (write the
  v2 test when v2 exists — the harness matters now).
- [ ] Repo impls for every domain trait; FTS5 rows updated in the same
  transaction as `skills` writes (no drift, no rebuild command).
- [ ] Paths: `dirs::ProjectDirs("", "", "skill-manager")` → data dir
  `~/.local/share/skill-manager/skill-manager.db`; `state_dir` for logs;
  ensure dirs created with 0700 on the data dir.
- [ ] Tests: CRUD per repo on in-memory DB, FK cascade, FTS query, migration
  from empty, concurrent-writer busy-timeout smoke.

Gate: all repo tests green; kill-mid-transaction leaves DB consistent (WAL).

## Out of scope

Sync/multi-writer support, encryption at rest (keyring handles secrets only),
importing Python-era JSON state (explicitly rejected — clean slate).
