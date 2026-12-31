# Bounded portrait-picker work (candidate, not applied)

The picker already keeps only one visible set of 12 portraits at 112px
maximum per image, but each explicit page, tab or search-submit action
starts a thread and queues another independent decode batch. Generation
validation rejects a stale result at commit, not before the work. Ordinary
typing is not a request here; only explicit actions trigger a decode.
This is **transient churn under rapid actions**, not a proven idle leak.

The candidate keeps one decode batch active and at most one replacement
request (static catalog rows, not pixel buffers). It preserves the
existing catalog, row ordering, size, matching, presentation and edit
actions. An exact completed page or the same in-flight page is reused.
Closing the picker (including Escape), picking a portrait and resetting
its form clear the waiter and suppress the old publication. Already
started image decode may finish but its obsolete rasters are dropped
before the next batch starts, and no refresh is requested. Empty searches
need no worker. Partial results remain eligible for a retry.

## Verified without launching Peaks

- Five standalone MSVC unit tests passed. They cover coalescence, exact
  game/epoch/asset order, dismiss/reopen, stale completion and no pending
  work after closing.
- One more test used the actual patched dispatch/finish functions extracted
  into a Rust harness with a fake decoder and update queue. While the
  first request was blocked there, 81 further requests did not spawn a
  second decode; the first result caused no refresh, the final result
  installed exactly its ordered assets, and requesting that same accepted
  page did not re-decode.
- The controlled **fake** burst therefore dispatches 2 instead of 82 pages,
  24 instead of 984 decoder inputs. It does not measure native CPU, memory
  or response time, and it is not representative of normal click speed.
- No App boot, window input, desktop access, GPU benchmark, real account or
  settings change. The player was in Valorant; no full Cargo build.

Patch: `native/rune/target/win-preview-a931/profile-art-patch/portrait-queue-candidate/portrait-page-latest-only.patch`,
SHA-256 `858d8fde4074033612e072d4dc5a43454be8d67ef7bd18cf4f5090f063c751e8`.
`git apply --check` passed against editor SHA `83b6f168`. The queue module
tested is part of the diff. The same ignored folder contains
`handler_probe.rs` and `test_handlers.rs`, the standalone fake Rune
integration probe. These do not launch the application. No shared source
was edited; re-check the diff after unrelated editor changes.

## Gates for integration

Use only a fresh synthetic headless account/editor. Verify both catalogs,
opening/return focus, first page and last page, text-submit, a no-result
query and a partial-decode retry. In a pending decode test Esc,
reopen the same page, then change tab, finally confirm the selected
portrait. Separately test lock/private reset invalidation and no extra
frame from a stale finish. Snapshot the accepted final page vs the same
non-candidate build/fixture, including labels, retained role order and
pixels. Don’t conflate waiting output with a final screenshot.

One already active stale batch can delay the next page, though none waits
behind an unbounded queue. Before enabling, verify no material regression
in single-action and fast-burst latest-request-to-pixels completion. A
credible release comparison uses the same payload and input cadence,
reports p50/p95 with sufficient trials, counts started/completed/dropped
batches, and keeps private working set, commit and GPU separately. Run only
when gaming is inactive and no foreground preview interaction is needed.
