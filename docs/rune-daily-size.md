# Peaks Rune daily build size

These measurements apply to the Windows x64 daily app with the Rust UI, Python supervisor and local browser helper. The baseline is the 22 December 2026 08:29:23 package. All 277 baseline files matched the installed shortcut target by SHA-256. The figures exclude the profile, match database, vault, game installations and browser.

## Results

| Windows x64 | Baseline | Compact | Reduction |
| --- | ---: | ---: | ---: |
| UI executable, including artwork | 161.38 MiB | 74.34 MiB | 53.9% |
| Full package, unpacked | 213.73 MiB | 119.16 MiB | 44.2% |
| Full package, NTFS LZX on both | 158.88 MiB | 75.48 MiB | 52.5% |
| Full package, ZIP Deflate level 9 on both | 159.35 MiB | 75.99 MiB | 52.3% |

The local shortcut target was uncompressed. The new LZX copy uses 64.7% fewer file bytes than that installation. The measurements use the sizes Windows reports for the files and exclude filesystem metadata. Extracting the ZIP produces the unpacked size.

The size profile alone reduced the executable to 148.29 MiB. Preprocessing and sharing artwork saved a further 73.95 MiB. The indexed pack fell from 75.77 to 33.94 MiB, including 4,576 keys with 4,562 distinct payloads. The key sets match exactly. A second compiler trial with the default number of code generation units produced an 80.72 MiB UI, so the package keeps one code generation unit for size. The tradeoff is longer build time.

A separate experiment stored 17 previous release directories together in a solid tar.xz archive. Sorting by relative file name before version lets the 192 MiB LZMA2 dictionary reuse unchanged bytes across builds. The 4,633 files went from 3,636,225,138 bytes to 317,126,432 bytes, a factor of 11.47. Each file was verified by SHA-256 after decompression. This figure only applies to the multi-version archive. It requires extraction to run an older version. The experiment preserved the source directories and left the installed versions alone.

## Reproduce the build

Run these from the Rune checkout with its locked Python environment, Rust MSVC and an installed Edge or Chrome for the smoke test.

```powershell
./scripts/build_rune_daily.ps1 -CompressOnDisk
```

The script creates a fresh directory under `release`. It never repoints the desktop shortcut, deletes older versions or opens a real profile. The package is unsigned. The supervisor still checks the UI and WebDriver hashes. Keep `Peaks Rune.exe` and `_internal` together.

- Omit `-CompressOnDisk` for standard files. Windows can read LZX-compressed files directly on NTFS. A copy, ZIP extraction or move to another filesystem can lose that storage saving.
- Use `-OriginalArt` to package the original image payloads. Both variants retain every offline catalogue key and the same feature set. A regular Cargo build with `--features daily` also uses the originals.
- The first build with the size profile can take several minutes. Cargo caches dependencies and only regenerates art on changes to the build inputs. The build uses the repository Python environment by default. To use another locked environment, set `PEAKS_ART_PYTHON` to its Python executable before building.

For an inventory, set `$app` to the freshly built directory containing the launcher and run the following command. The optional `--rune-installer` parameter accepts a separate ZIP.

```powershell
.\.venv\Scripts\python.exe scripts/measure_windows_release_storage.py --rune $app
```

## Where the savings come from

The large files were primarily embedded artwork. The UI was decoding most images to a smaller size on every machine. The daily package now prepares those sizes once. Original source assets stay in place, and the shipped bytes remain inside the hash-checked executable. No network request or external cache is needed for this change.

| Asset | Maximum encoded edge in pixels | Why |
| --- | ---: | --- |
| TFT unit | 80 | Board decoder limit |
| League champion and square VALORANT agent | 264 | 132 at double scale |
| Player card cover | 400 | Largest equipped-card decode |
| Agent poster | 800 | Separate full-body artwork at double scale |
| Rank emblem | 56 | 28 at double scale |
| VALORANT landscape and TFT arena | 768 | Recap decoder limit |

These are resize targets. A smaller source payload wins when re-encoding would increase the file size. The existing card icons, TFT library, optimization screenshots and sprite sheets are unchanged. The sprite cropping code reads original PNG header dimensions. Equal payloads share one range in the packed index, with all original keys preserved.

Small rank images use lossless WebP after resizing. Other images use quality 86 with full alpha. The encoder checks dimensions and the alpha channel, then falls back to lossless WebP if the visible RGB error exceeds 10 RMS levels in any channel. Resampling and lossy encoding can change individual pixels. When a new surface needs larger artwork, update the corresponding ceiling in `scripts/prepare_rune_art.py` and rerun the comparison.

The default PyInstaller Pillow hook also collected an unused AVIF decoder. The daily QR picker explicitly accepts PNG, JPEG, BMP and WebP files, plus Windows DIB and PNG clipboard images. Its packaging smoke now exercises all four file formats and checks DIB registration. The AVIF exclusion applies only to the daily package.

## Validation

- Compared the original and compact catalogue builds using the same Rust release tests. Both passed 290 tests. The native decoder resolved all 4,576 indexed images and 203 character icons. The catalogue generator check passed.
- Compared 25 synthetic captures covering account cards, profiles, match history, TFT reports and sharing, picker, settings and lock screens. Dimensions and accessibility trees matched in all 25. The highest whole-screen mean absolute RGB difference was 0.36 on a 0–255 scale. This measures the test screens only.
- The packaged smoke passed on both standard and NTFS-compressed builds. It uses a disposable profile for the Windows vault and PIN checks, a synthetic QR round trip through all four file formats and a local page in a temporary browser context. All 276 files in the portable ZIP matched the verified package by SHA-256. Live Riot sign-in, MFA, launch and gameplay require separate validation.

## What a tenfold reduction would require

A standalone build would have to fit in **21.37 MiB**. The remaining frozen runtime alone exceeds that budget. The indexed cards and TFT images alone also exceed it. Changing only the Rust compiler, reordering files or moving the artwork into a separate file cannot meet the target.

For smaller updates and rollbacks, split the immutable art and runtime into independently versioned files. A manifest checked by the supervisor should bind each version to the exact content hashes. Store one local copy of each version and keep it available while any installed version uses it. This keeps first-launch offline access, while reducing the amount copied during upgrades.

For a smaller self-contained installation, the largest architectural change would be replacing the frozen interpreter and extension modules with native services. Keep the existing Python implementation as a compatibility reference and test vault and database interoperability, account recovery, browser sign-in, QR decoding, live matches, and export before switching. Moving artwork to first-use downloads would change offline behavior. Neither migration is part of this package.
