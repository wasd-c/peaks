# Windows performance: measure a matched pair, not the preview versus production

The current Rune preview uses synthetic state and **does not start the production sidecar**. It is not comparable against the running packaged Electron instance. Do not start that instance, use its user-data, or substitute renderer-only Chrome results for a whole-app claim.

Use two clean local lab profiles and binaries built from the same feature worktree, in release mode, at the same DPI/size/locale, both with the default GPU renderer, same reduced-motion toggle, and matching visible content. Give both the same known fixture peer and deterministic response timing; preserve their normal window/bridge startup and scheduled refresh lifecycle. Keep the fixture peer inside the application's process tree. Do not allow Riot, Discord, network feed or telemetry. No result from a debug build is a release performance claim.

For an already-verified sandbox process, `measure-process-tree.ps1 -RootProcessId <id> -ExpectedBinary <exact-path> -Scenario <phase>` outputs CPU normalized to all logical CPUs and total private **working set** over the process tree, including child/renderer/GPU processes. Memory data are missing rather than substituted with private allocated bytes. CPU intervals with process churn are missing instead of undercounting. GPU is the busiest physical engine attributed to the app (0 with no attributed activity, null if unavailable), not a sum across incomparable engines. No names, process arguments, paths or UI contents are included in output.

| Phase | Matching conditions | Endpoints |
|---|---|---|
| Cold startup | No previous app/children and same clean fixtures; separately report real cold-cache method; never flush system cache during a user's session | Spawn tick to first real interactive window painting the agreed initial fixture, not a launcher window |
| Warm startup | Same profile, cached assets; previous tested process tree has exited | Same endpoint; report distribution |
| Idle window | Same route and size, no pointer/keypress; let shader/font workers settle before collecting at least 30 s | Private working set, median and worst/95th percentile CPU/GPU |
| Idle tray | Tray action acknowledged, real foreground window hidden, identical permissible background work | Same samples as idle window; mark unavailable if preview tray has not been validated |
| Search & lock | Same scripted pointer/key operation and same fixture latency; async operation must be acknowledged | Input dispatch to first rendered matching semantic state; distinguish local lock from search wire result |
| Slow/failing bridge | Same injected delay and failure; same retry semantics | P95 action latency, CPU, final state and no leftover process |

Use at least five independent cold/warm runs (and at least twenty scripted actions for latency); retain raw runs, per-build SHAs, display refresh conditions, Windows graphics backend, and marks. Do not multiply a saving in idle GPU by time to infer battery life. The sampler does not create an app, alter priorities, click/move the pointer, change GPU settings or close anything. The currently visible preview may be sampled only as an `observed` instrumentation smoke, never a controlled baseline.

For debugging a synthetic Rune render, its pinned CLI also accepts `--trace fixture.jsonl --realtime --script fixture-input.json`. Parse the output using `summarize-rune-trace.py --control search --control search-recent-1 --control preview-lock fixture.jsonl`. Rune's headless clock is not startup time. On Windows Rune native traces stamp CPU submissions, not when pixels appear on the screen. A real A/B startup/action benchmark therefore needs the same external stop condition on both runtimes (e.g. fixture signal plus Windows screen feedback in an isolated session). A single control event is not a successful-action endpoint.

## First measured optimization: no thumbnail decode on the UI thread

The previous debug app waited for portrait, badge and game artwork during UI initialization. Account and live scene artwork now load off the UI thread and commit once per completed batch. Unchanged/bypassed views are not redrawn. The same encoded art, target size, quality and image cache are used; the early view shows the existing placeholders until the assets become ready. Live projection uses one shared allocation instead of retaining a second cloned match alongside request state; role pairing rearranges records in place.

Five alternating fresh-profile Windows runs at 1080x680, CPU-only debug headless (one untimed priming run per build), measured process start to semantic account tree and exit. Before: median **445.6 ms** (437.9–456.3); after: **198.7 ms** (195.0–203.0). Rune reported UI init blocking on 5/5 before and 0/5 after. Settled Accounts PNGs at 900 ms were pixel-identical between these two Rune builds. This is roughly 55% on the measured headless startup pipeline, **not** release first presentation or claim of improved native foreground action time. No production service was running. See compare_debug_headless_startup.py; pass reviewed debug builds only.

A debug preview observation measured about 240 Mio private working set and 354 Mio private commit. The validation layers are on in that build; GPU allocations are separate and must not be added to WS. The user's Task Manager observations do not constitute a paired comparison. Release comparison uses only separately-verified app copies, an isolated profile, and a non-input Windows desktop where available. Non-input occlusion can differ from a foreground window; a CPU-only mode is a separate sensitivity probe, not the chosen default.

## Release diagnostic on Windows (PowerShell 7)

For the synthetic native preview only, first verify that the build contains **no sidecar, shell integration, updater, network or real account access**. The private desktop separates window placement; it is not a security sandbox. Copy reviewed no-shell release binaries into the ignored `native/rune/target/win-preview-a931/` as `PeaksRunePerfBefore.exe` and `PeaksRunePerfAfter.exe`. Use the source artifacts' SHA-256 digests, not the hash of an unverified staged file.

Run from the worktree root:

```powershell
$qa = '.\native\rune\qa'
& "$qa\test-measure-process-tree.ps1"  # mock counters only
& "$qa\observe-release.ps1" -Build Before -ExpectedSha256 $beforeHash -VerifyOnly
& "$qa\observe-release.ps1" -Build After  -ExpectedSha256 $afterHash  -VerifyOnly
# Each following invocation starts one reviewed disposable process and emits its own JSON.
& "$qa\observe-release.ps1" -Build Before -ExpectedSha256 $beforeHash
& "$qa\observe-release.ps1" -Build After  -ExpectedSha256 $afterHash
& "$qa\observe-release.ps1" -Build Before -ExpectedSha256 $beforeHash -Renderer CpuOnly
```

The launcher uses a new profile and private non-input Win32 desktop without switching desktops, sending input, or enumerating other windows. After 5 s it samples the process tree, then stops only the test process via its original kernel handle. The synthetic profile stays under the ignored target directory. Only use `observed` for these results: this is **not** a measurement of foreground first paint, click latency, production parity or game impact. Repeat in alternating order; compare matching states and report actual elapsed time between the first and last sample, not the requested sleep interval. Request at least 31 samples at a 1 s period for an idle check.

Schema 2 of `measure-process-tree.ps1` keeps private resident bytes, total working set (can double-count shared pages), private commit and GPU dedicated/shared/committed bytes separate. Never add those figures together. `cpuDeltaMs` is aggregate CPU time in the interval; normalize by elapsed ms and logical CPU count for system percent. GPU percent uses raw 100 ns running-time deltas, summing only the same physical engine across the app tree, then selecting the busiest one. **Schema 2 supersedes the older no-engine convention above:** the first sample, missing counters, changing engine inventory and no attributed engine give null, not zero. Zero means no measured progress on a present counter (subject to rounding). Missing private-residency data never fall back to commit.

`CpuOnly` sets `RUNE_CPU_FIRST=only` for the one child. Rune can still request GPU handover for unsupported primitives. Check the DX12 module and attributed GPU counters; an absent counter is not proof of no allocations. At Rune `b3dc36b`, `rune-gpu/src/types/flags.rs` enables validation by default on debug builds. Its DX12 `descriptor_heap.rs` provisions one million shader-visible descriptors, whereas atlas/cache limits are **ceilings**, not measured resident bytes. Use same-binary renderer probes to estimate the full cost of changing renderer, not to attribute a byte count to any single cache or driver component.


For the active native renderer comparison and action latency measurements, see [Active native run](active-release-verification.md). For idle release data, see [Release observations](release-observation.md).

For the read-only single-command CSV of the three frozen native cohorts and
the next A/B priorities, see [Performance evidence and priorities](native-perf-priorities.md).
