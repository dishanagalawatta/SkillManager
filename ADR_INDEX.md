# Architecture Decision Records

> ADRs capture the context and rationale behind significant technical decisions.
> Each ADR is a standalone file in `docs/adr/`.

## Index

| ADR | Title | Status | Date | Owner |
|-----|-------|--------|------|-------|
| [ADR-0010](docs/adr/ADR-0010-drop-tuf.md) | Drop TUF (The Update Framework) | Accepted | 2026-05-15 | @DIKKA |
| [ADR-0013](docs/adr/ADR-0013-package-add-snap-to-latest.md) | Package Add Snap-to-Latest Policy | Accepted | 2026-06-22 | @DIKKA |
| [ADR-0014](docs/adr/ADR-0014-package-edit-snap-to-latest.md) | Package Edit Snap-to-Latest Policy | Accepted | 2026-06-22 | @DIKKA |
| [ADR-0015](docs/adr/ADR-0015-conductor-archival.md) | Conductor Root Plan Archival | Accepted | 2026-05-20 | @DIKKA |
| [ADR-0016](docs/adr/ADR-0016-opencode-gitignore.md) | `.opencode` Gitignore Policy | Accepted | 2026-05-22 | @DIKKA |
| [ADR-0018](docs/adr/ADR-0018-workspace-standardization.md) | Workspace Standardization | Accepted | 2026-05-25 | @DIKKA |
| [ADR-0019](docs/adr/ADR-0019-multiprocessing-joblib.md) | Multiprocessing with Joblib | Accepted | 2026-05-28 | @DIKKA |
| [ADR-0020](docs/adr/ADR-0020-command-skill-pills.md) | Command Inspector Skill-Dependency Pills | Accepted | 2026-06-14 | @DIKKA |
| [ADR-0021](docs/adr/ADR-0021-frozen-joblib-threads.md) | Frozen-build joblib backend override | Accepted | 2026-07-01 | @DIKKA |
| [ADR-0022](docs/adr/ADR-0022-workspace-cleanup-standardization.md) | Workspace Cleanup & Gitignore Standardization | Accepted | 2026-07-29 | @DIKKA |
| [ADR-0023](docs/adr/ADR-0023-workspace-docs-environment-standardization.md) | Workspace Documentation & Environment Standardization | Accepted | 2026-08-04 | @DIKKA |
| [ADR-0024](docs/adr/ADR-0024-dual-write-clipboard-verification.md) | Verified Dual-Write Clipboard Handling | Accepted | 2026-08-12 | @DIKKA |
| [ADR-0025](docs/adr/ADR-0025-selection-persistence-shutdown-sync.md) | Selection State Synchronization and Shutdown Persistence | Accepted | 2026-08-13 | @DIKKA |
| [ADR-0026](docs/adr/ADR-0026-workspace-2026-08-standardization.md) | Workspace Standardization — 2026-08 Round | Accepted | 2026-08-16 | @DIKKA |
| [ADR-0027](docs/adr/ADR-0027-path-self-healing-and-two-phase-incubation.md) | Storage Path Self-Healing Normalization & Two-Phase Model Incubation | Accepted | 2026-08-17 | @DIKKA |
| [ADR-0028](docs/adr/ADR-0028-non-blocking-package-versioning-and-npx-resolution.md) | Non-Blocking Package Versioning and NPX / GitHub Shorthand Resolution | Accepted | 2026-08-19 | @DIKKA |
| [ADR-0029](docs/adr/ADR-0029-package-deletion-storage-cleanup.md) | Package Deletion and Local Storage Cleanup Lifecycle | Accepted | 2026-08-20 | @DIKKA |
| [ADR-0030](docs/adr/ADR-0030-project-skill-classification-and-diff-model-sync.md) | Project Skill Classification & Differential Model Synchronization | Accepted | 2026-08-20 | @DIKKA |
| [ADR-0031](docs/adr/ADR-0031-qml-accessibility-role-matrix.md) | QML Accessibility Role Matrix and Keyboard Contract | Accepted | 2026-09-06 | @DIKKA |
| [ADR-0032](docs/adr/ADR-0032-report-issue-bundle.md) | Local-Only Prefilled GitHub Issue URL with Manual Diagnostic Bundle Attach | Accepted | 2026-09-07 | @DIKKA |
| [ADR-0033](docs/adr/ADR-0033-global-npx-relocation-sources.md) | Global npx Skill Installs as Relocation Sources | Proposed | 2026-09-08 | @DIKKA |
| [ADR-0034](docs/adr/ADR-0034-keyboard-reorder-dialog.md) | Keyboard-Operable List Reorder in ProjectReorderDialog | Accepted | 2026-09-12 | @DIKKA |
| [ADR-0035](docs/adr/ADR-0035-multiselect-single-tab-stop.md) | Single-Tab-Stop Rows in GlassMultiSelect | Accepted | 2026-09-12 | @DIKKA |
| [ADR-0036](docs/adr/ADR-0036-batched-command-skill-carry.md) | Batched Command Skill Carry | Accepted | 2026-09-13 | @DIKKA |
| [ADR-0037](docs/adr/ADR-0037-canonical-scandir-walk.md) | Single Canonical Filesystem Walk | Accepted | 2026-09-20 | @DIKKA |
| [ADR-0038](docs/adr/ADR-0038-verify-command-cross-platform-parsing.md) | Cross-Platform `verify_command` Parsing Without Shell Escapes | Accepted | 2026-09-20 | @DIKKA |
| [ADR-0039](docs/adr/ADR-0039-boolean-auto-update-toast.md) | Boolean Auto Update with Toast Notifications | Accepted | 2026-09-25 | @DIKKA |
| [ADR-0040](docs/adr/ADR-0040-mcp-stdio-transport-anyio.md) | MCP Stdio Transport Runs on `anyio`, Not `QtAsyncio` | Accepted | 2026-10-18 | @DIKKA |
| [ADR-0041](docs/adr/ADR-0041-headless-qml-introspection-mcp.md) | Lazy Offscreen QML Introspection in `--mcp` Mode | Accepted | 2026-10-18 | @DIKKA |
| [ADR-0042](docs/adr/ADR-0042-telemetry-privacy-boundaries.md) | Telemetry Privacy Boundaries (Scrubbing, Opt-Out, Credential Loading) | Accepted | 2026-10-18 | @DIKKA |
| [ADR-0043](docs/adr/ADR-0043-pr-gated-main-manual-releases.md) | PR-Gated `main` and Manual, Two-Step Releases | Accepted | 2026-10-20 | @DIKKA |
| [ADR-0044](docs/adr/ADR-0044-automatic-app-release-checks.md) | Automatic App-Release Checks with an Update Toast | Accepted | 2026-10-20 | @DIKKA |
| [ADR-0045](docs/adr/ADR-0045-mcp-write-containment-and-injection-guard.md) | MCP Tool Containment and Input-Injection Guard | Accepted | 2026-10-22 | @DIKKA |
| [ADR-0046](docs/adr/ADR-0046-schema-versioned-cache-index.md) | Schema-Versioned Cache Index | Accepted | 2026-10-22 | @DIKKA |
| [ADR-0047](docs/adr/ADR-0047-common-side-panel-shell.md) | Common Side-Panel Shell with Swappable Content | Accepted | 2026-10-28 | @DIKKA |
| [ADR-0048](docs/adr/ADR-0048-cached-view-host.md) | Cached View Host (create once, flip visibility) | Accepted | 2026-10-28 | @DIKKA |
| [ADR-0049](docs/adr/ADR-0049-inline-task-composer.md) | Inline Task Composer with Image Attachments | Accepted | 2026-10-28 | @DIKKA |
| [ADR-0050](docs/adr/ADR-0050-verified-in-app-self-update.md) | Verified, Consent-Gated In-App Self-Update | Accepted | 2026-10-29 | @DIKKA |
| [ADR-0051](docs/adr/ADR-0051-rust-wayland-rewrite.md) | Rust Rewrite for Ubuntu Wayland Only | Accepted | 2026-12-14 | @DIKKA |
| [ADR-0052](docs/adr/ADR-0052-gtk-design-system-and-view-restyle.md) | GTK Design System and View Restyle | Accepted | 2026-12-17 | @DIKKA |
| [ADR-0053](docs/adr/ADR-0053-tla-backport-of-figcraft-codesign.md) | TLA+ Backport of the FigCraft Co-design | Accepted | 2026-12-20 | @DIKKA |


## Template

See [`docs/adr/0000-template.md`](docs/adr/0000-template.md) for the ADR format.

## Status Key

- **Proposed** — Under discussion; not yet decided
- **Accepted** — Decision made and implemented
- **Superseded** — Replaced by a newer ADR
- **Deprecated** — No longer relevant

## Process

**When to write an ADR:**
- A significant architectural change is being made (new subsystem, pattern change, dependency swap)
- A decision affects multiple files or teams and its rationale should be preserved
- You are choosing between two or more non-trivial technical alternatives

**When NOT to write an ADR:**
- Routine bug fixes or minor patches
- Internal refactoring with no external interface change
- Adding a single utility function

**How to create one:**

```bash
# 1. Copy the template
cp docs/adr/0000-template.md docs/adr/ADR-XXXX-short-title.md

# 2. Fill in all sections (Context, Decision, Consequences)
# 3. Set status to "Proposed" until reviewed
# 4. Add entry to this index table
# 5. Reference in related DESIGN.md or ARCHITECTURE.md if applicable
```

**Key rules** (from `/architecture-decision-records` skill):
- Keep ADRs to 1–2 pages max
- Never modify an accepted ADR — supersede it with a new one
- Be honest about cons and trade-offs

## Navigation

| Related Document | Purpose |
|-----------------|----------|
| [`DESIGN.md`](DESIGN.md) | System design and architectural patterns |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | Full architecture with diagrams |
| [`docs/adr/0000-template.md`](docs/adr/0000-template.md) | ADR authoring template |
| [`conductor/workflow.md`](conductor/workflow.md) | Feature track lifecycle |
| [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md) | Contribution guidelines |
