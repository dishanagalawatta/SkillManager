<div align="center">
<img src="assets/brand/logo.png" alt="SkillManager Logo" width="110" />
<h1>SkillManager</h1>
<p><strong>The desktop command center for organizing, syncing, and deploying AI agent skills across your repositories.</strong></p>
</div>

---

SkillManager is a native Rust application for **Ubuntu 24.04+ on Wayland**
(GNOME/Mutter primary). It keeps a searchable central library of every
`SKILL.md` in your projects, copies skill references into your terminal in
each agent's exact syntax, deploys skills into projects (copy or symlink),
and exposes the library to AI agents over MCP.

> **Platform:** Ubuntu 24.04 LTS or newer, Wayland session. No other
> platforms are supported.

## Features

| Capability | What it gives you |
|---|---|
| **Central Library & Inspector** | The project-agnostic skill store: search with starred/archived/collection filters, sorting, category grouping with collapse, multi-select batch actions, and an inspector with metadata, rendered Contents, references, and an annotations editor. Bring skills into a project with **Deploy…** (copy or symlink, single or batch). SQLite + FTS5 backed, adaptive layout at any window width. |
| **QuickCopy Workbench** | Copy references in per-client syntax (Claude Code, Codex, Cursor, OpenCode, Gemini CLI, Antigravity — with their real brand logos) with project cycling, commands (create/edit with emoji icons, carry skills), and a clipboard history. Verified clipboard write on Wayland (`wl-copy` + read-back). |
| **Indexing & watching** | Add projects or standalone skill sources in Settings; discovery walks them (gitignore-aware), parses `SKILL.md` frontmatter (incl. category/tags/version), and indexes them. A debounced file watcher auto-refreshes the library on changes. |
| **Deploy & git sync** | Per-skill stale check + copy/symlink deploy, repo-wide sync overview, and git pull for projects and packages. |
| **Skill packages & updates** | Built-in catalog of seven curated collections with one-click installs (git clone or `npx skills add`), package edit/pull/check-update, and real app release checks with checksum-verified downloads. |
| **Snap to Project** | Portal capture (full-frame or compositor region), crop + drag-redaction editor, click-to-pick colour inspector with isolation preview, save into the project, copy, and paste (ydotool). |
| **MCP server** | `skill-manager --mcp` serves nine tools (`skills_search`, `skills_get`, `projects_list`, `commands_list`, `packages_list`, `tasks_list`, `screenshot`, write-gated `skills_copy` + `tasks_add`) over stdio for AI agents. |
| **Keyboard & appearance** | Old-default shortcuts (Alt+1–4 views, Ctrl+F, F5, Ctrl+T) plus a rebindable shortcuts editor, system-wide portal hotkeys where available, System/Light/Dark + accent + font settings, compact Library rows (own Settings → Library card), and persisted window state. |
| **Project tasks** | Lightweight per-project task list in Settings. |
| **Diagnostics** | In-app diagnostics (schema, counts, portal, DB path) with copyable text and one-click report export incl. recent log tail. |
| **Accessibility** | Native GTK accessible roles, full keyboard operation, labelled controls, libadwaita theming in light and dark. |

## Build

GTK development headers exist only in the project's Ubuntu 24.04 build
container — the host needs nothing but Docker:

```sh
# UI tests + clippy inside the container (24.04 library floor: GTK 4.14 / libadwaita 1.5)
bash testing/build-ui.sh

# .deb + AppImage into dist/rust/
bash testing/build-package.sh

# Headless Wayland smoke (sway in container; never touches your session)
bash testing/wayland-smoke.sh
```

Host-side crates (everything except `sm-ui`) build natively:

```sh
cargo test --workspace --exclude sm-ui
cargo run -p skill-manager -- doctor   # verify data paths + database
```

To run the GUI from a container build:

```sh
docker run --rm -v "$PWD:/work" -w /work -v skillmanager-ui-cargo-registry:/root/.cargo/registry \
  -v skillmanager-ui-target:/work/target skillmanager-ui:ubuntu24.04 \
  cargo run -p skill-manager --features gui
```

Install the `.deb` from `dist/rust/` on Ubuntu 24.04+, or use the AppImage.

## Architecture

Rust 2024 workspace, ports-and-adapters (`crates/`):

`sm-domain` (pure types + port traits) ← `sm-store` (SQLite) and
`sm-platform` (Wayland adapters: clipboard, portals, git, keyring) ←
`sm-core` (discovery/parsing/search/copy/quick-copy/packages) ←
`sm-ui` (GTK4 + libadwaita + Relm4) and `sm-mcp` (`rmcp` stdio) ←
`sm-app` (binary). See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).
The GTK design system is documented in [`DESIGN.md`](DESIGN.md); the redesign
prototype, exports and audit live in [`design/figcraft/`](design/figcraft/).

Data lives in one SQLite database at
`~/.local/share/skill-manager/skill-manager.db` (WAL, versioned migrations,
FTS5 search). Skills themselves remain `SKILL.md` files in your repositories.

## CLI

```
skill-manager              GUI (requires --features gui build)
skill-manager doctor       Print data locations; verify database
skill-manager --mcp        MCP stdio server (read-only)
skill-manager --mcp --mcp-allow-write   MCP server with write tools enabled
skill-manager --activate <action>   Open GUI at library|quickcopy|settings|updates|snap (for global-shortcut bindings)
```

## License

MIT — see [LICENSE](LICENSE).
