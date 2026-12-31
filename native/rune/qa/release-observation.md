# Windows release observations — no real service, no foreground

Two known synthetic MSVC release binaries with identical engine revision, default features, app fixture startup route and isolated fresh profiles. Each process was opened on the same kind of **non-input** Win32 desktop without switching desktops; the user's own preview and Electron were not stopped. Samples came after a five-second settle; five samples per short run, requested sample wait 600 ms plus counter overhead. Before DX12 repeated (private WS medians 75.23 and 74.99 MiB). These are descriptive per-process-tree results, not a significance claim; GPU bytes and process WS/commit overlap and are not additive.

| Build and renderer | Private WS median | Private commit median | GPU dedicated / shared | D3D12 |
| --- | ---: | ---: | ---: | --- |
| Before 542DF667, Default | 75.23 MiB | 185.28 MiB | 70.82 / 27.49 MiB | yes, validation off |
| After 8D5F029E, Default | 76.38 MiB | 188.09 MiB | 70.83 / 27.49 MiB | yes, validation off |
| Before 542DF667, CPU-only mode | 14.77 MiB | 19.79 MiB | no attributed memory counters | no |
| After 8D5F029E, CPU-only mode | 14.99 MiB | 20.11 MiB | no attributed memory counters | no |

The app changes remove startup blocking, but **do not lower DX12 release idle memory** on this run. The same optimized binary's CPU-only mode reduced the measured private WS by about 80% versus the same binary on DX12 in this obscured idle state. It is not a tested default choice: compare perceptual accuracy, p95 interaction latency, scroll/animation CPU, export, DPI and GPU fallback in the foreground, and share a real matched sidecar/feature configuration before comparing with Electron or making a production decision. This short idle sample says nothing about in-game framerate, latency, or power.

Baseline SHA256: 542DF66733C7A2CA3500D7AFC86E047552D973591DFC30655E9B98A8D49E27FE
Candidate SHA256: 8D5F029E106E0E8483744228CB27C60C14B7ED37B81504A6EE3114D2016534A8

The first app source path switch in the shared Cargo target folder retained a cached baseline. The exact matching checksums exposed the replay. That run supplies within-baseline repeatability and its own renderer comparison only. The optimized candidate was explicitly recompiled (same locked dependencies and optimization settings; distinct crate metadata). Compare raw files kept under the ignored local worktree target paths perf-release-observed and perf-release-observed-A-B. Do not copy launch profiles, WMI samples from other apps, or non-verified artifacts into the deliverable.
