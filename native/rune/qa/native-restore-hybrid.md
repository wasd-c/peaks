# Delayed GPU release: preserve fast reopen for short hides

**Decision for now:** keep the existing warm tray policy. Two opposite-order DX12 non-input pairs showed about 27–29 MiB less private working set and 58 MiB less dedicated GPU attribution at 60s when releasing immediately. Correct shown submission was about 88–106ms later. That
is not click-to-display, p95, or a gaming-FPS result. Ship neither
instant release nor a delayed policy by default based on this evidence.

## What the Rune pin supports

At `b3dc36baabd082508dd8e613dea2a881b060dfa7`:

- `App::release_gpu_when_closed()` is a static builder switch. In
  `window/host/lifecycle/close.rs`, the Win32 hide path calls the release
  branch during that hide, not after a timeout; re-creation visibly
  changes the native window lifetime. The current Peaks tray action
  calls `AppHandle::hide()` and needs to continue doing so.
- `App::release_gpu_when_minimized(Duration)` is a different opt-in
  path with native minimization and GPU reattach on the same HWND.
  `window/host/minimized_gpu.rs` arms only eligible shown/minimized
  hosts; hide cancels the pending deadline. It is not a delayed tray
  release. Do not minimize instead of hiding, leave a taskbar entry,
  briefly show a window again to apply the policy, or fake focus.
- `AppHandle::release_surface_buffers()` is a WebGPU/wasm path, not a
  callable Win32 device release. Visibility flags and adapter absence
  do not prove zero GPU residency.

A separate, opt-in Windows *minimize* trial is realistic without a Rune
fork. Use the existing non-input bench and a small source-only QA variant
configuring the documented builder; confirm `IsIconic`, the original
HWND survives both sides of the actual deadline, and 330pt scroll in
first restored shown Drawn. On this Windows pin, AppHandle::show()
specifically does not unminimize: the normal Open path issues
Unminimize and may request focus. A minimized QA trial needs a verified
restore of the owned private window that cannot affect the real input
desktop. Do not reuse Show from the hide probe and present the absence
of a frame as slow restore. Do not apply it to the tray or make a claim
from elapsed synthetic time. We would choose 60s for an initial
threshold trial, not an accepted default or an observed user preference.

## Actual tray threshold design, if requested

Implement a one-shot release deadline at the Rune host, or await a
supported equivalent API. Do not add a periodic app poll or use an
external process to emulate a release. Attach the deadline to the
hidden window incarnation and clear it before handling show/open/quit
or a newer hide; a race at the deadline must not retire an already
restored window. If GPU is already missing, renderer is terminal/lost,
or another view legitimately shares the device, don't claim a release.
No link to game detection, focus or game process state.

Start with an opt-in **60s continuous background** comparison/offered
economy mode, then change only with measured user-visible results. For
a long session it preserves the likely memory savings while leaving
brief tab switches warm; it does not remove the reattach cost after
the threshold. When cold, keep display/scroll/selection/lock fixtures
intact and permit only intentional restores. Never trade away behavior
on close, session capture, tray startup, or taskbar only to improve a
memory counter.

Acceptance matrix:
1. Show before deadline (e.g. at 10s), show just before/after it, and
   repeated hide/show with an old pending epoch. All short restores must
   keep the GPU; no visible redraw from the deadline.
2. Report both hide acknowledgement and observed detach/retain from an
   independently verified own HWND, then counters before/after threshold
   with actual timing windows. Show after a meaningful longer wait
   (e.g. 120s) and verify first shown Drawn and responsive scroll.
3. No tray fallback change, no changed focus, matching client dimensions
   and DPI, actual same-generation display timing when available, and no
   FPS/power extrapolation. Report sidecar resources separately when
   measured. Long-lived release latency and throughput are both gates.

The existing sealed hide runner tests immediate release and warm keep
only. A reversed pair there checks order bias, not this new threshold,
and must not be aggregated as hybrid evidence.
