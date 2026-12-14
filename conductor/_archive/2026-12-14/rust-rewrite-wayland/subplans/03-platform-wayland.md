# Sub-plan 03 — `sm-platform` Ubuntu Wayland Adapters (Phase 3, lane 03; polish 03b in phase 7)

Depends: 01a ports (frozen in 00). This crate is the **only** place allowed to
touch Wayland, portals, D-Bus, subprocesses like `wl-copy`/`ydotool`/`git`,
and the secret service. Everything else receives traits.

Sources to port behaviour from: `utils/linux.py`, `utils/clipboard_service.py`,
`utils/portal_hotkeys.py`, `utils/portal_capture.py`, `utils/portal_utils.py`,
`utils/input_guard.py`, `utils/notifications.py`, `utils/single_instance.py`
(deleted — GApplication replaces), `core/global_hotkey.py`,
`core/portal_hotkey_backend.py`.

## Adapters

- [ ] **ClipboardPort** — primary GTK `gdk::Clipboard` (set_text/set_texture
  for images, `wait_read` only when focused); fallback/verify adapter:
  `wl-copy` (spawned owner process, `setsid`, dies with parent cleanup) +
  `wl-paste` read-back with retry window + trailing-newline normalization
  (ADR-0024 exactly). Selection: GTK first, verify via `wl-paste`, on mismatch
  fall to wl-copy write + re-verify; typed error after N attempts. Image path
  same dual-write (`image/png`). Unit tests use a fake command runner —
  **no real injection/clipboard writes in CI** (input_guard rule ported:
  platform tests never touch the host session; trait fakes only).
- [ ] **HotkeyPort** — runtime capability probe, ordered backends:
  1. ashpd `GlobalShortcuts` session (GNOME 49+/Ubuntu 25.10+): one session,
     serialized `BindShortcuts` (portal replaces list wholesale; first bind
     shows system dialog — no timeout), `Activated` signal → typed event.
  2. GNOME custom-shortcut guidance: detect unset binding, open
     `gnome-control-center keyboard` (or copyable command), document
     `skill-manager --activate snap|quick-copy|library`.
  3. In-app accelerators (UI-owned, always available).
  Explicitly **no** evdev grabs, **no** XWayland/pynput.
- [ ] **ScreenshotPort** — ashpd Screenshot portal: pre-authorize via
  PermissionStore (10 s guard, best-effort), `interactive=false` option,
  parent `WindowIdentifier` from the app window; returns PNG bytes/path.
  Crop+redact stays in core/platform-shared image helpers (`image` crate),
  porting `snap_controller` redaction (color censor) semantics.
- [ ] **PastePort** — `ydotool` daemon: socket-exists + `ydotool debug` health
  probe (port `ydotool_daemon_health`), Ctrl+V via explicit key-down/up
  sequence (never `+` combos; ADR lesson in `linux.py:354`), stuck-modifier
  recovery. If unavailable → typed `PasteUnavailable` with install hint;
  caller falls back to "copied — press Ctrl+V" UX. RemoteDesktop portal:
  **not implemented v1** (documented in ADR-0051).
- [ ] **NotifyPort** — `zbus` `org.freedesktop.Notifications` (or GNotification
  via UI crate; pick zbus here to keep UI out of platform) + 
  activation-token handling for update toasts.
- [ ] **Paths/Secrets/External** — `dirs` XDG paths; `keyring` crate
  (Secret Service) for GitHub/package tokens — never in JSON, never logged;
  `xdg-open` via `gio` URI launch (avoid ADR-0050 LD_LIBRARY_PATH trap by not
  shipping bundled glib — .deb links system libs, see 05).
- [ ] **GitPort impl** — `git` subprocess: clone/fetch/status/diff with
  credential-helper passthrough, cancellation token, stderr→typed error
  mapping, output caps. (Trait from 02c; impl here.)
- [ ] **Input guard** — port `input_guard.injection_allowed()` as the single
  source: refuse injection when `SM_ALLOW_INJECTION` unset **or** running
  under test/offscreen env; the MCP lane must route through it (ADR-0045).

## Live verification (host, manual gate — mirrors AGENTS rule 6 spirit)

- [ ] Copy from app → paste in GNOME Terminal, VS Code, gedit; image copy→paste.
- [ ] 25.10/26.04: portal hotkey grabs key (focused app does not receive it);
      24.04 VM: custom-shortcut flow works end-to-end.
- [ ] Portal screenshot with dialog accepted + permission persisted.
- [ ] ydotool paste or documented unavailable-path UX.

## Out of scope

Tray icon (GNOME hides it without extensions; skip unless Q-level demand),
Screencast/PipeWire capture, RemoteDesktop portal, `libei`.
