# Picker first correct frame (QA, no launch while gaming)

The latest-only candidate `858d8fde` reduces duplicate work but cannot
guarantee that the latest request starts promptly. Its single admitted
worker queues the whole first page, and even a canceled page retains the
worker slot until completion. The Rust probe against the pinned queue
confirmed this for a synthetic 10ms offer/102ms stale completion (92ms
logical delay), including cancel/reopen of the same page. This is a
**counterexample on a virtual schedule**, not a latency measurement.
The Rust probe plus queue tests passed 7/7 and the trace reducer passed
9/9. Nothing was run with the app, game, foreground or GPU.

## Input and observation

- Use the exact same baseline/candidate release fixture, DPI, renderer and
  commit. Restrict the harness to a disposable unattended QA preview, no
  tray/OS input/focus or real account. Pin the separate executable digests.
- The canonical fixture SHA-256 is
  `46cc43da2c076ccf8abad38498b4241b3efe42044cb7e2e932e0f157736a9419`.
  It pins the generated catalog; its allowed full ordered pages are
  VALORANT #1 (line ordinals 1–12), VALORANT #2 (13–24) and LoL #1
  (31–42). Ordinals refer to 1-based catalog **entry** order, not file
  line number. No query text, Riot ID, account data or general text is
  needed in the trace. Finish one synthetic action sequence per trace.
- Log the request processing, worker start and completion, and accepted
  UI publication under the same monotonic clock. For same-ready cached
  revisits use a separate QA expectation; this reducer intentionally
  tests a final page that actually required decoding.
- A genuine witness must come from the same Drawn frame: observe mounted,
  visible art-specific QA-only selectors on the actual image children
  (not button labels, scheduled time, placeholders, or an `images.len()`
  sampled later). Carry ticket + each ordered asset ordinal from the
  accepted view state into those selectors. Use `El::test_id` only behind
  QA, and capture independently once that each tested crop looks the same
  as its stable baseline. Do not copy pixels every frame in the benchmark.
- On the pinned Windows desktop CPU and GPU paths the Drawn report is
  emitted before the runtime inspection hook in the same frame.
  Pair `on_frame_encoded` and `on_frame_drawn` by the exact current
  window/sequence and assert one-to-one pairing before reporting warmed
  results. If using the virtual headless stepper instead, record its
  actual rendered-step observation and label it headless, not native
  presentation. An `Unchanged` or `Skipped` report cannot prove a draw.
- Set `screenUs` only from exact same-window-and-sequence DXGI presentation
  feedback. If unavailable, it stays null; a later frame timestamp, CPU
  return and virtual step clock do not count as a presentation.

`summarize-picker-fairness.py TRACE.json` rejects malformed, mismatched,
unterminated and unverified traces. The report separates request→admission,
older decode activity coincident with that wait, admitted worker span,
worker→install, and install→first ordered Drawn. Overlap is diagnostic,
not proof of causation on a parallel baseline. The 16.667ms threshold is
a proposed single 60Hz frame budget for admission in this synthetic
fixture, not a measured SLO. The pinned sample is virtual by design.
With the old lot finishing at 102ms, the synthesized reducer trace has
92.1ms latest admission wait, 92.0ms overlapping old active work, and
a first verified content frame at 112ms (102ms after the latest offer).
It correctly skips a placeholder, an unchanged report and a misordered
art draw. Test command from the repo root:
`python -B -m unittest discover -s native/rune/qa -p test_picker_fairness.py`.

## Ship gate

Run cold/settled single action, rapid latest, and dismissal→reopen in a
permitted inactive session. Run enough equal-cadence alternating trials
for p50/p95. Count worker starts, accepted results and dropped work; no
stale images after the final offer. Reject regressions even if queues are
shorter. If the real latest still waits, test cooperative checkpoints
between small (e.g. 2–3 image) decode waves. Stop enqueueing obsolete
assets, await a real terminal worker acknowledgment before admitting the
next page, and never publish partial canceled art. A→B→A after A was
already canceled must schedule a fresh A ticket. The pinned API exposes
no public cancellation for an already queued image decode, so waves bound
the number of remaining jobs, not worst-case time. Do not start the
replacement in parallel with an abandoned decoder or claim absolute
latency guarantees from this test.
