# Picker: cancel stale decode at a two-image boundary

Candidate only, **not applied**. This standalone patch includes the
latest-only changes from `858d8fde` against the original editor source,
plus cooperative cancellation in the picker. It changes no settings,
layout, restoration behavior, account state or saved portrait API.

- The active request has a monotonic cancellation token. A newer distinct
  page, dismiss/reset, or destruction of the picker owner signals it.
  Exactly one latest replacement can wait. An identical uncanceled
  request coalesces. An A→B→A after cancellation starts a fresh A ticket.
- The worker checks cancellation before each wave of at most two
  `load_scaled` calls. It waits for **all** handles in an already queued
  wave, then abandons obsolete art before another wave can start. The
  decoder itself cannot be interrupted. The next page is admitted only
  after the preceding worker posts the terminal ACK; old ticket/epoch
  completions cannot publish or redraw stale artwork.
- Source path/bytes, 56pt at 2×, cache limits, order and partial-decode
  filtering are unchanged. The saved/edit-installed portrait still
  uses the non-interruptible method. Raster output from Rune has not
  been recaptured.

## Controlled comparison (offline, no real renderer)

The A/B MSVC test harness extracts the exact candidate/baseline picker
dispatch and catalog loader and supplies a fake decoder. The 36 source
inputs come from the pinned bundled VALORANT pages 1/2 and LoL page 1.
In both variants it blocks the first two old inputs independently,
dismisses/reopens the same page, then requests two newer pages.

| Metric in this fixture | Original 1 active + 1 latest | With cooperative waves |
| --- | ---: | ---: |
| Obsolete source jobs already queued and drained | 12 | 2 |
| Final source jobs | 12 | 12 |
| Total source job requests | 24 | 14 |
| Tests passing | 6 | 7 |

The fake renderer was not involved. Final title/entry order inputs,
exact PNG bytes and decoder size/scale arguments matched; there was no
extra completion during the blocked second wait, no stale redraw,
and no duplicate request after revisiting the accepted page. Cases
include dropping the owner and A→B→A restarting with a new ticket.
The result is a bound on admitted obsolete jobs in ordinary decode (not
a wall-time bound, native decoded RGBA check or RAM measurement). A
decoder stall still stalls its current wave. No app, window, focus, real
profile, GPU test or full build was used.

Patch path under the ignored QA folder:
`native/rune/target/win-preview-a931/profile-art-patch/portrait-cooperative-candidate/portrait-page-cancel-two.patch`.
SHA-256 `d06f332a1efd036bb85536e1fa4beb616318dd8cbed1c983607dd8030d84832a`.
`git apply --check` passed against editor SHA `83b6f168` and catalog SHA
`4bafd05f`; use this combined patch **instead of** the original
latest-only patch, not after it without rebasing. The `old` and `wave`
folders next to it include the stand-alone test harness sources and
their output binaries, which exercise no UI.

## Gate before applying

Run only in an authorized inactive synthetic session. Reuse
`picker-first-frame-retest.md` and its fixture reducer. Compare cold and
warm single-page requests, fast bursts and Escape/reopen, partial-decode
retry, exact final page crop, lock invalidation and redraw count. Two-wide
waves lower stale work but may slow an uncanceled 12-portrait page versus
the earlier parallel full-page batch, so require no material p95
regression before adopting the policy. There are deliberately no real
Windows latency, focus/IME or presentation claims here.
