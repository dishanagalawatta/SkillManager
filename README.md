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
| **Central Library & Inspector** | Search, filter, inspect, star, and archive skills from one virtualized list backed by SQLite + FTS5. |
| **QuickCopy Workbench** | Copy references in per-client syntax (Claude Code, Codex, Cursor, OpenCode, Gemini CLI, Antigravity) with project cycling. Verified clipboard write on Wayland (`wl-copy` + read-back). |
| **Project indexing** | Add a project in Settings; discovery walks it (gitignore-aware), parses `SKILL.md` frontmatter, and indexes it. Rescan any time. |
| **MCP server** | `skill-manager --mcp` serves a clean toolset (`skills_search`, `skills_get`, `projects_list`, `commands_list`, `tasks_list`, write-gated `skills_copy`) over stdio for AI agents. |
| **Project tasks** | Lightweight per-project task list in Settings. |
| **Accessibility** | Native GTK accessible roles, full keyboard operation, labelled controls, libadwaita theming. |

## Build

GTK development headers exist only in the project's Ubuntu 24.04 build
container — the host needs nothing but Docker:

```sh
# UI tests + clippy inside the container (24.04 library floor: GTK 4.14 / libadwaita 1.5)
bash testing/build-ui.sh

# .deb + AppImage into dist/rust/
bash testing/build-package.sh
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

Data lives in one SQLite database at
`~/.local/share/skill-manager/skill-manager.db` (WAL, versioned migrations,
FTS5 search). Skills themselves remain `SKILL.md` files in your repositories.

## CLI

```
skill-manager              GUI (requires --features gui build)
skill-manager doctor       Print data locations; verify database
skill-manager --mcp        MCP stdio server (read-only)
skill-manager --mcp --mcp-allow-write   MCP server with write tools enabled
```

## License

MIT — see [LICENSE](LICENSE).
