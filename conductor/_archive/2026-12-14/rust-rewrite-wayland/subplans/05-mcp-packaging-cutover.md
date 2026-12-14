# Sub-plan 05 — MCP, Packaging, CI, Cutover (Phases 6 + 8; lanes 05a/05b, integrator-owned merge)

## Lane 05a — `crates/sm-mcp/` (rmcp stdio server)

Depends: 02 services (fakes acceptable for skeleton in B3). Binary flag
contract preserved: `skill-manager --mcp [--mcp-allow-write]`
(`sm-app` dispatches before any GUI init; works headless, no display needed
for core tools).

- [ ] **Clean toolset designed for agents** (no byte-compat with Python):
  `skills_search`, `skills_get`, `projects_list`, `collections_list`,
  `skills_copy` + `packages_list`/`tasks_list` (all writes behind
  `--mcp-allow-write`), each with tight inputSchema, structured errors, and
  pagination. Tool list is a design task in this lane, reviewed against the
  Python tool *capabilities* only as a checklist of useful operations.
- [ ] Write gate (ADR-0045): writes refused unless `--mcp-allow-write`;
  path containment to configured sources/projects; input-guard routing for
  any injection-adjacent tool; rate/audit log via `tracing` (no secrets).
- [ ] Dropped-with-note: QML introspection tools (`ui_inspection`,
  `accessibility` over QML objects, bridge `_capture` of QML scene).
  `screenshot` tool reimplemented via ScreenshotPort (portal; labelled as
  system-required). `gui` interaction tools: only if AT-SPI equivalents are
  sane in testing — otherwise dropped and listed in 3.0 changelog.
- [ ] Headless advantage: server constructs `sm-core` directly — no running
  GUI, no IPC bridge (`mcp/bridge/` deleted, not ported).

Gate: real MCP client (e.g. opencode/npx inspector) completes every tool call
against a fixture library; write-refusal test green.

## Lane 05b — Packaging + CI (Ubuntu 24.04 floor)

- [ ] Build container (`testing/Dockerfile`, ubuntu:24.04 + rust stable +
  `libgtk-4-dev libadwaita-1-dev`): pin `gtk4` features `v4_14`,
  `libadwaita` `v1_5` (audit feature use — no newer-only APIs without gate).
  This single rule is what makes one binary serve 24.04→26.04.
- [ ] `.deb` via `cargo-deb`: deps `libgtk-4-1>=4.14`, `libadwaita-1-0>=1.5`,
  `wl-clipboard` (Recommends), `git` (Recommends), `ydotool` (Suggests);
  `/usr/share/applications/SkillManager.desktop`,
  icons, metainfo XML (validates with `appstreamcli`), license MIT.
- [ ] AppImage via linuxdeploy (bundles GTK stack; .deb remains primary —
  ADR-0050's LD_LIBRARY_PATH lesson: never let bundled glib leak into
  `gio open` children; test external-URL launch from AppImage).
- [ ] Optional systemd user unit `skill-manager.service` (watchers/hotkey
  helper) — only if a phase-7 need proves it; default off.
- [ ] CI (`.github/workflows`): fmt+clippy `-D warnings`, `cargo deny`
  (licenses/bans/advisories), nextest (non-GUI crates), 24.04-container build
  of `.deb`+AppImage on release branches, SHA256SUMS publication (keep).
  Delete Python CI jobs at cutover, not before.
- [ ] Self-update (F11): check against GitHub releases; .deb users get
  "download + open release page / package manager" hand-off; AppImage users
  get verified replace flow (ADR-0050 consent+checksum rules).

## Cutover checklist (integrator only, phase 8)

- [ ] Spec §6 metrics all evidenced (docs updated with numbers + commands)
- [ ] Fresh-install smoke on 26.04 host + 24.04 VM (no upgrade path to test —
      clean slate by decision; inventing compatibility tests would be waste)
- [ ] PR `rust-rewrite → main`: add workspace, **delete the Python tree**
      (src/, QML, PyInstaller, Windows packaging — git history is the archive),
      switch release pipeline, tag v1.0.0, CHANGELOG "complete rewrite" note,
      docs/ARCHITECTURE.md rewritten fresh with Mermaid crate + portal-flow
      diagrams (AGENTS.md diagram rule)
- [ ] Archive this conductor track (ADR-0051 already Accepted)

## Explicitly not in this sub-plan

Flatpak (`.deb`+AppImage suffice for Ubuntu target; revisit post-3.0),
snap packaging (name collision with "Snap to Project" feature — avoid confusion).
