# TLC evidence rollup — 2026-12-20 (final model)

Runner: `bash design/tla/run-tlc.sh all` (pinned tla2tools.jar v1.7.4,
SHA256 `936a2620…e050e88`, container JRE 21; host had no Java).
Frame names in the model are ASCII-sanitized (`—`→`-`, `·`→`-`) because
SANY rejects non-ASCII string literals; mapping to FigCraft names is in
`design/tla/README.md`.

| Suite | Scope | Distinct states | Generated | Result |
|---|---|---|---|---|
| MCInvariants | global, step ≤ 8 | 964,718 | 7,322,367 | No error (7 invariants + deadlock) |
| MCBoundLib | Library, step ≤ 14 | 12,708 | 82,865 | No error |
| MCBoundQc | QuickCopy+Snap, step ≤ 14 | 47,316 | 239,793 | No error |
| MCBoundSet | Settings, step ≤ 14 | 142,565 | 863,482 | No error |
| MCBoundUpd | Updates, step ≤ 14 | 4,612 | 28,405 | No error |
| MCLive | abstract toast/rebind lifecycle, unbounded | 5 | 10 | No error (CopiedClears, ArmedClears under weak fairness) |
| Reach probes 01–31 | per-frame `CurrentFrame /= F` violated = witness | — | — | 31/31 REACHED |

Bounds honesty: unbounded global exploration exceeded 15M distinct states
at depth 15 (2026-12-20, log since overwritten by bounded reruns), so
safety is bounded-checked (global 8 steps; per-page 14 steps starting on
that page) and complemented by unbounded reachability probes. Every
counterexample found during development was at depth ≤ 5. This is
bounded model checking, not a proof — see ADR-0053.

## Counterexample triage (development)

| # | Invariant | Finding | Classification | Fix |
|---|---|---|---|---|
| CE1 | ExclToast | `FcOpenFail` toast over open FileChooser | model bug | Fail outcome closes dialog first (matches GTK async callback semantics) |
| CE2 | ExclToast | `FcForwardGuard` NoForward toast over FileChooser | intended (chooser-internal feedback) | Documented invariant exception, like inline dialog validation toasts |
| CE3 | deadlock (ToastLifecycle) | ShortcutCaptured toast had no dismiss action | abstract-model bug | CloseAny enabled for any showing toast |
| CE4 | coverage audit | 5 toasts defined but never assigned (LibraryUpdated, NoCollectionSelected, NotDeployedYet, PackageRemoved, PackageUpToDate) | model incompleteness | Added assignment actions/outcomes from design edges + code (PollWatcher) |
| CE5 | SANY parse | `==>` token split as `==`+`>` by this jar/environment (both v1.7.4 and v1.8.0 jars tested) | tooling quirk | Model implications written as `~P \/ Q`; `<=>`/`~>` unaffected |
| CE6 | SANY parse | `*)` sequence in header comment text closed the block comment; non-ASCII in string literals rejected | model hygiene | Comment reworded; frame ids ASCII-sanitized |

Unbounded-run note: the first unbounded MCInvariants attempt reached
Progress(15) with 14,817,708 distinct states / 5,952,266 queued after
~4 min and was stopped by timeout; that log was overwritten by the
bounded reruns above. State counts there are from the console progress
lines quoted in the conductor track history.
