# Sub-plan 02 — `sm-core` Services (Phase 2, lanes 02a/02b/02c parallel)

Depends: 01a domain. Consumes frozen ports (fakes until 03 lands).
Global rule: **port behaviour from Python tests, not code structure** — 171
pytest files map to new tests by capability (table in each lane PR).
No GTK types anywhere; all long work on Tokio `spawn_blocking`/task pool.

## Lane 02a — Parsing + discovery + search

Sources: `core/parsing/{skill,command,categorizer,constants,base}.py`,
`core/discovery.py`, `core/categories.py`, `core/search.py`,
`core/models/{ingest,pipeline,filter_engine}.py`.

- [ ] Frontmatter splitter matching `python-frontmatter` semantics for the
  corpus in 00 (delimiters, `---` inside body, CRLF, missing close, BOM,
  non-mapping YAML → typed error, never panic).
- [ ] Skill/command parsing + categorization (`constants.py` tables ported as
  data files in-crate) with `insta` golden tests vs 00 corpus.
- [ ] Discovery scanner: `ignore` crate parallel walk, `.gitignore` + custom
  ignore-spec parity (`quick_copy.load_ignore_spec`), canonical scandir walk
  (ADR-0037), prepared-state pipeline (ingest→parse→categorize→index) as a
  typed stage pipeline; incremental rescan via sqlite cache (01b) mtime+size.
- [ ] Search: prebuilt in-memory index (exact substring + `nucleo` fuzzy),
  filter engine port (collections/categories/starred/archived/project scope),
  debounced query API returning ranked refs.
- [ ] Perf test vs 00 baseline: ≥3× faster full scan on 5k fixture; assert in
  CI as a soft budget (ignored on slow runners, run in release gate).

## Lane 02b — Copier, quick-copy, commands

Sources: `core/copier.py`, `core/quick_copy.py`, `core/commands.py`,
`core/skill_references.py`, `controllers/ops/copy.py` (logic only).

- [ ] Deploy/copy engine: copy/symlink/link modes per project config,
  dependency carry (command→skills batch, ADR-0036), delete/archive/restore
  with storage cleanup rules (ADR-0029), path self-healing (ADR-0027).
- [ ] Quick-copy service: project cycling, per-client reference formatting
  (01a formats), in-content reference replacement
  (`replace_skill_references_in_command` golden tests), resilient path
  resolution, temp-copy bookkeeping (`temp_copies.json` via store).
- [ ] Clipboard hand-off returns a value; actual clipboard write is
  `ClipboardPort` (03) — core never shells out directly.

## Lane 02c — Packages, git sync, tasks, updates

Sources: `core/skill_packages/*`, `core/update_service.py`,
`controllers/update_controller.py`, `core/tasks.py`,
`core/app_update_service.py`, `core/release_check_service.py`.

- [ ] Packages: catalog templates, install/update/remove, versioning
  (snap-to-latest ADR-0013/0014, non-blocking checks ADR-0028), `npx`
  relocation sources (ADR-0033) as subprocess behind `GitPort`/process port,
  clean package storage under the data dir (`~/.local/share/skill-manager/packages/`).
- [ ] Git sync: behind `GitPort` (trait in domain; impl in 03 shells to `git`):
  stale-skill diff per repo (ADR-0030 classification), surgical sync plan →
  confirm → execute, progress events as a `Stream`/channel of typed events.
- [ ] Tasks: project task CRUD + state sync (ADR-0025 shutdown persistence).
- [ ] App update check: GitHub releases fetch (`reqwest`+rustls), SHA256SUMS
  verification (ADR-0050 rules ported: host allow-list, consent-gated
  download); install hand-off deferred to 05 packaging (deb/AppImage aware).

## Cross-lane rules

- Every Python test file touched gets a disposition row: ported / superseded /
  dropped-with-reason, in the lane PR description.
- Fakes live in `sm-core/tests/fakes.rs` (in-memory store, scripted git,
  recording clipboard) — UI/MCP lanes reuse them.
