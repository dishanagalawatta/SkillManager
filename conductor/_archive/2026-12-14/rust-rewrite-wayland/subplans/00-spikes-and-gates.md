# Sub-plan 00 — Spikes, Baselines, Interface Freeze (Phase 0)

Owner: integrator + 1 explorer lane. Blocks everything. Timebox: 3–4 days.
No production crates yet; throwaway spikes under `spikes/` (deleted at gate).

## Tasks

- [ ] **S1 Clipboard on Mutter.** In a scratch GTK4 app + `wl-copy` subprocess:
  prove (a) GTK `Clipboard.set_text` survives focus loss/exit while app lives,
  (b) `wl-copy` forked-owner + `wl-paste` read-back verify (ADR-0024 flow),
  (c) image text/plain+image/png dual offers. Run on Ubuntu 26.04 host and a
  24.04 container/VM (headless `weston` acceptable for mechanism, host for truth).
  Verdict recorded: which adapter is primary/fallback on each Ubuntu version.
- [x] **S2 GlobalShortcuts portal matrix.** Verified present on 26.04 (portal
  introspection, see report); absent on 24.04/GNOME 46 per upstream. Decision:
  portal primary where present, custom-shortcut (`--activate snap`) fallback
  is v1 (sub-plans 03/04). Live session proof is a Phase-3 gate.
- [~] **S3 Screenshot portal.** Interface verified present; live invocation
  (dialog + PermissionStore) deferred to Phase-3 gate — deliberately not
  triggered during spike (would summon a system dialog).
- [~] **S4 GUI skeleton + list perf.** Toolkit decision accepted (GTK4/Relm4).
  Host has no GTK dev headers and none will be installed; skeleton builds in
  the 24.04 Docker container as the first 04a task.
- [x] **S5 ydotool reality check.** apt candidate exists on 26.04, user is in
  `input` group → optional adapter viable; clipboard-only path remains default.
- [ ] **Baselines.** Deferred with reason: clean slate makes Python-relative
  numbers informational only. Spec §5 absolute budgets (<1.5 s cold start,
  ≥3× scan vs Python) are measured when the discovery lane lands (02a).
- [ ] **Behaviour corpus** (external formats only — no storage fixtures, clean
  slate): SKILL.md frontmatter corpus (valid/edge/broken), per-client
  reference-format examples from `core/parsing/constants.py`. Internal Python
  JSON stores and the MCP registry are *not* preserved; they are read once as
  a capability checklist. Corpus lives under `crates/sm-core/tests/fixtures/`.
- [x] **Freeze traits** in `sm-domain/src/ports.rs` v1 (ClipboardPort,
  HotkeyPort, ScreenshotPort, PastePort, NotifyPort, SecretPort, GitPort,
  ProjectRepo, SettingsRepo — landed with workspace skeleton, compiling).
  Core *service* traits freeze with lane 02 designs. Trait breakage after
  freeze requires integrator-approved change.
- [x] **Workspace skeleton compiles**: 7 crates; `cargo test --workspace`
  green (7 tests), `skill-manager doctor` verified against a real SQLite DB
  (schema v1, exit 0). Evidence in report below.

## Exit gate checklist

- [x] Spike report appended below with per-version verdicts + evidence commands
- [x] `ports.rs` v1 frozen and compiling; domain types designed clean
  (no pydantic mapping table — clean slate supersedes it)
- [~] Behaviour corpus: deferred to lane 02 (built from real SKILL.md files
  in dev repos) · Baselines: deferred to 02a (see S-baselines note)
- [x] Go/no-go on GUI toolkit: **GTK4 + libadwaita + Relm4 accepted** (2026-12-14)

## Spike report (fill during execution)

### 2026-12-14 — environment probes (dev host, Ubuntu 26.04.1, GNOME/Wayland)

Commands: `pkg-config --modversion gtk4 libadwaita-1`, `dpkg -l`,
`gdbus introspect … org.freedesktop.portal.Desktop`, `ls /usr/share/xdg-desktop-portal/portals/`,
`apt-cache policy ydotool`, `id -nG`, `docker --version`.

| Probe | Verdict |
|---|---|
| GlobalShortcuts portal | **Present on 26.04**: `gnome.portal` advertises it; Desktop introspection exposes `org.freedesktop.portal.GlobalShortcuts`. 24.04/GNOME 46 absence stands (upstream reports) → fallback path remains v1 requirement. |
| Screenshot portal | Interface exposed by portal Desktop on 26.04 (not invoked live during spike — would show a dialog; live check is a Phase-3 gate). |
| GTK dev headers on host | **Absent** (`gtk4.pc` not found; only runtime libs). Docker 29.10 available → UI lane builds in the 24.04 container (sub-plan 05b), no host `sudo` needed. |
| ydotool | Not installed; apt candidate `1.0.4-3` on 26.04; user **is** in `input` group → daemon adapter viable as optional install. |
| Clipboard mechanism | Not mutated during spike (would overwrite the user's clipboard). Mechanism (`wl-copy` forked owner + read-back) is the one already proven in production by the Python app (ADR-0024); live Rust-side verification is the Phase-3 gate with restore-after-test. |
| Toolchain | cargo/rustc 1.99.1 on host. |

### Decisions after spikes

- GUI lane (04) compile/tests run in `testing/` Docker container (24.04);
  host stays header-free. Non-UI crates build natively on host.
- Workspace skeleton (domain/store/core/platform/ui/mcp/app stubs) lands with
  this phase; `sm-ui` gains gtk4/relm4 deps only inside the container lane.
