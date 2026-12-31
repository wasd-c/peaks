# Active native Windows renderer comparison

Same instrumented, optimized release executable for both renderer settings:

    SHA256 119DE84A7215F8795562F2C5804F411996555F099EECCAA440B58F563830560A

Six fresh synthetic profiles on a Win32 desktop outside the user's input session; three repeats per mode, order CPU / DX12 / DX12 / CPU / CPU / DX12. App requests the same window and refresh is reported as 165 Hz in these runs; actual physical size/DPI wasn't measured on this desktop. The native app ran the same timed AppHandle transactions: navigate, submit fixture search and validate the reply, switch the Valorant/LoL/TFT live data, and scroll the live roster and LoL profile. All 252 semantic checks passed. Both scroll views recorded actual positive offsets and a return toward zero. No real login, worker, account data, Electron process or desktop focus was used. The CPU-only mode did not load DX12; the DX12 mode explicitly disabled CPU-first for this experiment, rather than evaluating Rune's normal automatic startup policy.

| Active run | CPU-only | DX12 |
| --- | ---: | ---: |
| Private working set, median / P95 (15 samples) | 25.23 / 25.77 MiB | 84.20 / 91.51 MiB |
| Private commit, median / P95 (15 samples) | 34.31 / 35.46 MiB | 208.54 / 213.82 MiB |
| CPU, median / P95 of total system capacity (12 intervals) | 0.0307% / 0.0998% | 0.0315% / 0.0977% |
| Update and encode, wall P50 / P95 | 1.29 / 3.55 ms (159 drawn) | 1.54 / 3.53 ms (165 drawn) |
| DXGI submit-to-presentation, P50 / P95 | not available | 11.06 / 16.30 ms (150 timestamps) |

These are handler-to-next-submission samples, **not** click-to-photon timing or worker request-to-result latency:

| Operation | N per mode | CPU-only P50 / P95 | DX12 P50 / P95 |
| --- | ---: | ---: | ---: |
| Navigation | 27 | 1.84 / 3.62 ms | 2.18 / 3.70 ms |
| Select live scenario | 27 | 0.91 / 1.38 ms | 1.28 / 1.61 ms |
| Scroll transaction | 36 | 1.39 / 2.31 ms | 1.70 / 2.90 ms |
| Receive fake search reply | 9 | 4.83 / 6.44 ms | 1.27 / 1.71 ms |

Nearest-rank percentiles. Small groups, especially nine search replies, should not be treated as a general workload distribution. CPU-only uses no trustworthy CPU-to-screen callback on this Windows API; a missing timestamp is not zero. DXGI timestamps are driver-reported for these app windows, not an external camera measurement. WMI process samples describe the same active portion of the workload and include attribution only to the fixture process tree. GPU counters are separate from private working set and must not be added together. The original CLI input script was validated headlessly, but Rune's native CPU path does not start its window script or trace, so the fair comparison uses the programmatic transactions on both renderers.

**Decision:** retain default rendering. Offer CPU-only in the synthetic preview as an optional quality and responsiveness trial. The active memory reduction is about 70% with virtually the same sampled CPU under this controlled simple workload, but the CPU fake-reply rendering path was slower, the actual on-screen timing is unpaired, and no FPS, accessibility, high-DPI, real worker, tray or production installer conclusion follows. No Electron A/B is claimed: the installed app uses a different real-data configuration.

Replay using the qa-native release feature (never in a production package), pin the result filename and hash as required by observe-active.ps1, and run in the default Transactions workload. Use summarize-active.py over raw runs. The verified aggregate and originals are retained under the ignored worktree target folders perf-active-transaction-release and perf-active-transaction-repeats.
