# Restore benchmark: native graphics lifetime, no tray or game

**Updated:** one same-binary non-input native pair is now complete. See [native restore evidence](native-restore-probe.md) for the observed memory/resume tradeoff; current warm default unchanged.

**Preparation history:** the gaming process was active at the time of the initial audit. Do not
launch a fixture, build, stress the GPU or run this benchmark during a game.
Do not start or switch the user's current preview, instance, desktop or tray.

The pinned Rune API offers `App::release_gpu_when_closed()` and `AppHandle::show()` /
`hide()`. The Windows shell preview already opts into the former under its
own flag. For the experiment **do not** start that shell (no AppUserModelID,
tray, notifications, startup registration, installer, real services,
clipboard, or registry). Use the existing QA non-input desktop launcher
pattern and add a QA-only workload to the synthetic no-shell executable.
`show()` does not request focus, unlike `open()` and `activate()`.
Never call `SwitchDesktop`, send OS input, enumerate foreground windows,
or infer the installed application's behavior from a fixture.

## Matched release experiment

- One exact release binary+SHA, fixed DPI/viewport and renderer (forced DX12
  for both variants). Match fixture, locale, motion and initial scene. Use
  a fresh profile and verified non-input desktop per run. Opt into the
  release policy via only the private child environment/QA flag. No machine
  renderer change. Verify module and provider evidence; label fallback.
- In the QA app use `keep_running()`; via `AppHandle`, select one fixture
  route with actual scrollable content, scroll to a known nonzero offset,
  then wait for a drawn frame that verifies route, focus/selection, scroll
  offset and lock/privacy state. Hide this one window with `handle.hide()`.
- Confirm it really hid before sampling (visibility or fixture window
  lifecycle hook; no use of global focus). Compare settled visible, hidden
  +10 s and +60 s, and restored private WS and commit for the entire tree.
  Keep dedicated, shared and committed GPU bytes separate. A missing GPU
  counter does not imply zero VRAM. Prefer existing `measure-process-tree`
  or a single continuous pass; normalize CPU by interval, not requested
  sleep. Do not use EmptyWorkingSet as a memory optimization.
- Issue `handle.show()` at a monotonic timestamp; time to the first
  `FrameOutcome::Drawn` on that window **after** the command that verifies
  the same route, scroll and selection, then test one navigation action.
  Keep the restore ID for each cycle and don't use a scheduled timer,
  unrelated early draw or "window created" timestamp as success. The
  GPU-release path may recreate the HWND; both variants must use the exact
  same app state, counting recreation separately.
- If the exact frame sequence obtains `FramePresented::presented_at`,
  report the driver-timestamped stage separately. A non-input desktop can
  be occluded; CPU/unsupported paths must report screen timing null, never
  copy the submission or present-return clock into this metric. Count
  dropped/skipped/unchanged/untimed frames instead of ignoring them.
- Use alternating baseline/release order and at least twenty successful
  cycles per variant before quoting p95. Short live checks first use three
  cycles and report individual results, not stable production estimates.
  Fail if state is lost, resize is incorrect, the fixture cannot quit,
  or renderer changes mid-run. Require gracefully closed synthetic child;
  use the original child process handle for timeout cleanup and preserve
  the failure. No foreground FPS/battery/real Riot claims.

## Independent poster texture sensitivity probe

**Keep the current raster.** `poster-preview-half.rs` is QA-only. The full
export rather than the preview remains the source of the deliverable.
The candidate independently quarter-sizes an opaque 1600�900 RGBA buffer,
from 5,760,000 to 1,440,000 bytes: 4,320,000 bytes (4.12 MiB) less *retained
preview RGBA*. Both buffers overlap during conversion. This is not a
measurement of peak/private working set, GPU memory, or app latency.

The guard uses a ceiling-rounded physical upper bound over the **entire
lifetime** of the fixture preview. Unknown bounds or >800�450 are rejected
without allocating. At 1� the 796�447.75pt panel fits; at 1.25� it needs
995�560px, so keep full resolution. A DPI observation at open is not
sufficient if the window can move monitors or resize without rebuilding.
There is no selection or new default in the app.

QA used the existing synthetic #21 export from `poster-export-proof-F30AFC9C`,
1600�900 opaque RGBA decoded from PNG SHA-256
`87102048e79d3bbfbedd29c2fe6c5a56dc9fc059a100a0866bd00c1ceef2a9f2`.
The original PNG remained untouched. `poster-preview-difference.py` models
bilinear sampling of full vs half-size rasters at the measured panel bound.
The max per-channel difference exceeded 8/255 on 6.55% of pixels at 796px
width (2.30% exceeded 32/255); in the badges/footer area 8.62% exceeded
8/255 with a max of 120. At 640px, 11.35% of badges/footer pixels exceeded
8/255. The model was also checked against the existing full capture; it is
**not** the Rune painter or a controlled second screenshot. The spatial
difference on labels makes a blind release change unjustified.

On the Windows host, four stand-alone MSVC tests passed, including opaque
and alpha-weighted exact samples, invalid dimensions, no upscale and
rejection of unknown bounds. An explicit `rustc -O` CPU-only test, using the
already-decoded full QA poster raster, ran one warmup and seven conversions:
median 2.526ms, range 2.454-2.570ms. This is one short offline diagnostic,
excluding capture, decode, encode, upload and presentation. No new app,
GPU test, window, focus change, export or Riot profile access took place.

To reproduce from the repository root, after obtaining the pinned lab
fixture, run `python native/rune/qa/poster-preview-difference.py`. Add
`--emit-raw` only for the ignored timing test; that option writes the raw
synthetic raster into `native/rune/target/win-preview-a931/profile-art-patch/poster-half-unit`.
Compile `poster-preview-half.rs` via `rustc --test --edition=2024 -O` into
that ignored directory. Set `PEAKS_QA_FIXED_POSTER_RGBA` to the emitted
`poster-87102048.rgba` and run the test executable with `--ignored --nocapture`.
Do not use a real match or profile.

### Lossless full-raster reuse now integrated

Keep the full-sized raster for both preview and PNG. At the pinned Rune
revision, `Runtime::capture_subtree_pixels` paints into an owned RGBA
`Vec<u8>` and the resulting `Pixels` owns it. The previous caller used
`Pixels::to_rgba` to clone 5,760,000 bytes and then converted the
`Vec<u8>` to `Arc<[u8]>`, copying another 5,760,000 bytes before wrapping
it in a new `Pixels`. The integrated version borrows via `Pixels::with_rgba`,
validates stride and dimensions, encodes using `rune::encode_png_rgba8`
and retains the original `Pixels` for the preview. Both PNG paths in the pin use
the same default PNG encoder, RGBA8 and the same sRGB perceptual chunk.
There is no size/DPI decision, and no clipboard operation.

This removes two full-size copies at this call site (11,520,000 bytes of allocation
traffic per open) but does not reduce necessarily retained memory. As
both old copies temporarily coexist with the original buffer during the
move to `Arc`, it may also reduce nominal peak buffer bytes; peak process
memory must still be measured. The focused Windows native CPU suite
passed four tests, including exact RGBA and PNG equality on one capture. It did not measure
first pixels, the complete export flow, or peak process memory. Re-run
export-sandbox checks and compare the live panel crop on the same window
and display scale when the full-app QA build is approved.

The original candidate patch and byte-by-byte regression test are retained in
`native/rune/target/win-preview-a931/profile-art-patch/poster-keep-captured-raster.patch`
(SHA-256 `2207bb5637d42e2d72e595324d5bbfc862c5bfdb23aa0f78f16f455ad48c9eaa`).
The integrated test `captured_raster_reuse_is_byte_identical_to_previous_export`
passed (isolated result: `poster-lossless-unit-ff6ae447/test.out`). This does not
activate the thumbnail, replace a release build, or change the renderer.
