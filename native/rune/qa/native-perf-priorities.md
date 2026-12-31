# Peaks Rune: performance evidence and next decisions

**Updated:** one same-binary non-input native pair is now complete. See [native restore evidence](native-restore-probe.md) for the observed memory/resume tradeoff; current warm default unchanged.

Run from the worktree root to reproduce the **existing** measurements:

```powershell
python -B native/rune/qa/summarize-native-perf.py
```

The Python standard-library tool reads 12 exact reports (about 170 KiB)
under the ignored Windows lab. It hashes each report and verifies binary
identity, backend, sampling schema and active transaction/scroll checks
before emitting anything. It starts no process other than the Python
command itself, no sampler, window, GPU tasks or builds. Optionally pipe
CSV stdout into a new local file; `--stage` can point at a copy of the
same verified report layout. An unexpected hash or incomplete cohort
returns an error instead of pooling the row. The supplied output is 37
pair/metric rows. Positive change is more on the right, blank means
missing or not reported, never zero. No new runtime results.

| Existing evidence | Apples-to-apples within its scope | What it does not prove |
| --- | --- | --- |
| Startup debug headless, CPU only, five runs per binary | Same semantic Accounts endpoint, 1080×680 at scale 1, fresh processes/profiles and untimed priming; 445.62 → 198.68 ms median to tree and exit. Settled 900ms PNGs equal; 5 → 0 init warnings. | Cold OS cache, release startup, first complete art or actual display. |
| Idle short release diagnostic under non-input desktop | On default/DX12, app baseline → candidate 75.23 → 76.38 MiB private WS: no measured reduction. On the same candidate SHA, default/DX12 → CPU-only 76.38 → 14.99 MiB. | Stable percentiles, long idle/tray, same game load, or significance of the app-build delta. One run per cell, five within-run samples. |
| Active release transaction renderer A/B | Identical release SHA, fixture, 165Hz reported; three independent runs/mode, 252/252 accepted state checks and scroll observed. DX12 → CPU-only 84.20 → 25.23 MiB private WS; fake reply handler→next submit P95 1.71 → 6.44 ms, nine per mode. | Physical DPI/viewport match, response end-to-end, user OS click, same on-screen time (CPU timestamp absent), parity with packaged Electron or in-game FPS. |

The old idle file named `after-dx12.json` in the initial directory
contains the *before* SHA. The CSV displays it only as a repeated
baseline, not a second candidate; the initial CPU file also keeps its
real baseline identity. Active percentiles are pooled observations from
three trials/mode, not independent samples for significance. Private
resident, commit, GPU and engine metrics remain separate. Only same
window/sequence DXGI reports contribute to the presentation row; CPU
is blank. Raw data and decision specifics: [idle](release-observation.md),
[active](active-release-verification.md), [startup](performance.md).

## Priority by net functional outcome

1. **Keep the low-risk work already in.** Async asset decode and guarded
   redraw avoidance remove UI work without changing settled artwork.
   The tray callback test saw 128 → 0 rebuilds, not an idle RAM result.
   The poster uses the original full 1600×900 RGBA source for PNG and
   preview; four native CPU tests, including exact PNG/RGBA equality,
   passed. This removes two nominal 5.76 MB RGBA copies during poster
   construction, not necessarily steady-state memory or whole-app peak.
   Do not roll these changes back to create an artificial "before".
2. **First runtime A/B: same release binary, default renderer, surface
   retained vs released on hide.** This targets long-hidden usage without
   changing active drawing or feature behavior. Use the existing QA
   hide/restore protocol with NO tray/shell/registry integration in
   a non-input sandbox; drive the synthetic window via AppHandle, no
   OS input or focus. After identical image-rich page/scroll setup,
   record 10s/60s private WS/commit, attributed GPU memory and CPU
   intervals; verify same semantic selection/scroll/lock and time to
   the first correct restored Drawn. Split driver feedback from draw
   submission. Alternate controls and candidate, same pinned release,
   >20 cycles/mode for p95; keep current warm restore if reopen regresses.
   This asks for a real test, not a claimed win.
3. **CPU-only stays optional; investigate second.** It has the largest
   observed memory difference, but the latest fake-reply handler took
   longer to submit and scanout is unpaired. Revalidate exact visual,
   high DPI, typing, live/scrolled views, export and unsupported paths
   with the same renderer-only knob. Do not combine with GPU-release
   policy or infer battery, FPS, or production accessibility from lab.
4. **First new before/after build pair, if evaluating distribution size:
   map dedup alone.** Hold same app tier, current staged source, release
   flags, toolchain, renderer, fixture and linker options. Freeze the
   baseline; apply only the existing dedup candidate, explicitly rebuild
   the application, pin both distinct SHAs, run its exact-copy/exe-size
   gate and same route/crop/export checks, then measure installer bytes
   separately if built. Its 21.31 MiB is historical repeated embedded
   bytes, not a measured new size or RAM reduction. If the primary test
   is runtime memory, do not mix this patch into it.
5. **Picker cancellation is a targeted follow-up.** Its deterministic
   two-wave candidate reduced obsolete fake jobs 12 → 2 with unchanged
   final ordered PNG inputs, not measured native latency. The A/B must
   include a cold single page as well as fast bursts and Escape/reopen:
   serial waves might delay the normal case. Use the first-correct-frame
   witness and preserve current behavior until p95 and crops pass.
6. **Do not activate the half-resolution poster.** The offline crop model
   showed enough change in small badges to reject it for now, and high
   DPI/monitor changes complicate admission. The lossless approach above
   is lower risk. Do not group image quality, renderer, and process-tree
   changes into one experiment.

A real packaged Electron versus Rune comparison is a separate release
gate: use an authorized disposable Windows fixture, equivalent sidecar
scope, profiles, enabled features and workload, and include all
descendants (not just Electron renderer or Rune preview). None of the
three existing studies ran against the user's installed app or proves
packaged parity. Do not build, sample the game, change the preview or
start any of the suggested A/Bs while the gaming host is active.
