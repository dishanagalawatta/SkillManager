# SkillManager Architecture (Rust, Ubuntu Wayland)

> Status: **Accepted** | Last reviewed: 2026-12-14
> Decision record: [ADR-0051](adr/ADR-0051-rust-wayland-rewrite.md) ·
> Track spec: [`conductor/_archive/2026-12-14/rust-rewrite-wayland/spec.md`](../conductor/_archive/2026-12-14/rust-rewrite-wayland/spec.md)

SkillManager is a Rust 2024 workspace targeting **Ubuntu 24.04+ Wayland only**
(GNOME/Mutter primary; other compositors via capability detection). The GUI is
GTK 4 + libadwaita via Relm4, built against the Ubuntu 24.04 library floor
(GTK 4.14 / libadwaita 1.5) inside a container.

## Crate map

```mermaid
flowchart TB
    subgraph ui["Presentation"]
        UI[sm-ui<br/>GTK4 + Relm4 views]
        MCP[sm-mcp<br/>rmcp stdio server]
    end
    subgraph core["Application core"]
        CORE[sm-core<br/>discovery · parsing · search<br/>copier · quick-copy · packages · tasks]
    end
    subgraph ports["Ports (traits in sm-domain)"]
        PORTS[Clipboard · Paste · Hotkey · Screenshot<br/>Notify · Secrets · Git · Repositories]
    end
    subgraph adapters["Adapters"]
        STORE[sm-store<br/>SQLite + FTS5]
        PLAT[sm-platform<br/>wl-copy · ydotool · portals<br/>git · keyring · zbus]
    end
    DOM[sm-domain<br/>pure types · errors · paths]
    APP[sm-app<br/>skill-manager binary]

    APP --> UI & MCP & STORE & PLAT
    UI --> CORE
    MCP --> CORE
    CORE --> PORTS
    STORE --> DOM
    PLAT --> DOM
    CORE --> DOM
    UI --> DOM
    MCP --> DOM
```

Dependency rule: `sm-domain` is pure (no I/O, no async, no GTK). `sm-core`
depends only on traits. `sm-store` and `sm-platform` implement them.
`sm-ui`/`sm-mcp` consume services. `sm-app` wires concretes.

## UI design system

The presentation layer uses one semantic stylesheet
(`crates/sm-ui/src/theme.rs`) built exclusively from adaptive libadwaita named
colours, plus shared helpers in `crates/sm-ui/src/ui_kit.rs` (avatar tiles,
icon badges/buttons, section headings, cards). Widgets reference classes such
as `sm-card`, `sm-pill`, `sm-outline`, `sk-row` and `sm-avatar-*`; no widget
CSS contains colour literals. See [`../DESIGN.md`](../DESIGN.md) and
[ADR-0052](adr/ADR-0052-gtk-design-system-and-view-restyle.md). GUI changes are
verified by building `--features gui` in the 24.04 container and screenshotting
the real app under Xvfb.

## Data flow: project indexing

```mermaid
sequenceDiagram
    participant U as User (Settings)
    participant UI as sm-ui StoreSettingsSource
    participant C as sm-core refresh
    participant D as discovery (ignore crate)
    participant S as sm-store (SQLite)

    U->>UI: Add Project (folder picked)
    UI->>S: insert_project
    UI->>C: refresh_project_skills(repo, project, home, cwd)
    C->>D: discover_skills_detailed(path)
    D-->>C: DiscoveredSkill[] + warnings
    loop per skill
        C->>S: upsert_skill (by canonical_path; stable id, FTS sync)
    end
    C-->>UI: RefreshReport { indexed, warnings }
    UI-->>U: "Project added: name (indexed N skills)."
    Note over U,UI: Returning to Library triggers Refresh (rows re-read)
```

## Clipboard on Wayland (copy path)

Mutter allows only the selection *owner* to serve clipboard data, and has no
`wlr-data-control`/`ext-data-control` on Ubuntu 24.04. The platform adapter
therefore spawns `wl-copy` (its forked child owns the selection) and verifies
by reading back with `wl-paste`, with bounded retries.

```mermaid
flowchart LR
    subgraph app[SkillManager process]
        UI2[UI copy action] --> PLAT2[sm-platform WlClipboard]
        PLAT2 -->|spawn, stdin=text| WLC[wl-copy<br/>forked owner]
        PLAT2 -->|read-back + compare| WLP[wl-paste]
        WLP -->|match| OK[Ok]
        WLP -->|mismatch, ≤5 attempts| PLAT2
    end
    WLC -.->|serves selection| OTHER[Terminal / editor paste]
```

## Persistence

Single SQLite database (`~/.local/share/skill-manager/skill-manager.db`):
WAL, foreign keys, sequential `user_version` migrations (each atomic),
FTS5 `skill_search` maintained in the same transactions as inventory writes.
Skills remain files on disk; the DB holds inventory + user state + projects,
collections, commands, tasks, packages, settings, snaps. Secrets live in the
OS keyring (Secret Service), never in the DB.

## Platform capabilities (capability-detected, not assumed)

| Surface | Primary | Fallback |
|---|---|---|
| Global hotkeys | ashpd GlobalShortcuts portal (GNOME 49+) | GNOME custom shortcut → `skill-manager --activate <action>`; in-app accelerators |
| Screenshots | ashpd Screenshot portal (+ PermissionStore grant) | — (error surfaces actionably) |
| Synthetic paste | `ydotool` uinput daemon (health-probed) | Clipboard-only: user presses paste |
| Clipboard | `wl-copy` owner process + `wl-paste` verify | — (typed error) |
| Notifications | `org.freedesktop.Notifications` via zbus blocking | silent no-op error |

## Shell layout

The window is a header bar (brand block + radio-grouped nav pills:
Library / QuickCopy / Settings / Updates) over a view stack, with an
`AdwToastOverlay` for confirmations. The Library page is itself an
`AdwNavigationSplitView`: the skill list keeps a 340px minimum width
at any window size, and the inspector pushes in as a separate page
(with Back) when collapsed.

```mermaid
flowchart LR
    subgraph window[AdwApplicationWindow]
        HB[HeaderBar: brand + nav pills]
        subgraph stack[AdwViewStack]
            LIB[Library split: list | inspector]
            QC[QuickCopy]
            SET[Settings]
            UPD[Updates]
        end
        HB --> stack
    end
```

## File watching

`sm_core::watcher` (notify/inotify) watches project and source roots
on a background thread. Events are debounced (600ms quiet → one
notice); `Access` events are ignored so the app's own file reads
(inspector previews) never self-trigger rescans. The shell polls
the notice channel every second, refreshes the Library, and toasts.

## Global hotkeys

Where `org.freedesktop.portal.GlobalShortcuts` exists (GNOME 49+),
`sm_platform::AshpdHotkeyPort` runs a portal session on a background
thread: registers are batched (300ms debounce, one wholesale
`BindShortcuts`), activations queue into `drain_events()` for the
shell poll loop (snap / library / quickcopy actions). Where the
backend is absent (e.g. Ubuntu 24.04), the port reports unavailable
and Settings shows the GNOME custom-shortcut fallback
(`skill-manager --activate <action>`).

## Build & packaging

- `bash testing/build-ui.sh` — sm-ui fmt/test/clippy in the 24.04 container.
- `bash testing/build-package.sh` — release GUI build → `.deb` (cargo-deb,
  `features = ["gui"]` in deb metadata so the packaged binary links GTK;
  verified by an `ldd` gate) + best-effort AppImage into `dist/rust/`.
- Host builds exclude `sm-ui` (no GTK headers on host by design):
  `cargo test --workspace --exclude sm-ui`.
- CI: `.github/workflows/rust-ci.yml` (host job, UI container job, package job).
