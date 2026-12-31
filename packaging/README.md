# Peaks packaging

## Peaks 1.x on Windows

Use Windows x64, PowerShell 7, Rust stable with the x64 MSVC target,
Visual Studio C++ Build Tools, Node 24, Python 3.13, uv and Chrome or Edge.
Keep the version in the Node, Python and native manifests and lockfiles,
`src/peaks/__init__.py` and `packaging/rune.version` in sync.

```powershell
npm ci
uv sync --dev --locked
npm run package:win
```

This builds the daily native UI and browser helper, freezes the Python
supervisor, verifies the inventory, renames the supervisor to `Peaks.exe`
and tests it with an isolated profile before packaging. The per-user
NSIS installer retains the 0.7.x app ID `local.peaks.desktop`.
The output includes the installer, its blockmap, `latest.yml`,
`installed-files-sha256.json` and `SHA256SUMS.txt`. Upload all five
files from the same `release/peaks-<version>-<timestamp>/github`
directory without renaming them. Use a stable `v<version>` tag and
mark it as the latest release. Keep the release in draft until every
file is present. The build never publishes.

To test a candidate against an installed 0.7.x updater, run
`node scripts/test_legacy_update.mjs <github-directory>` on a machine
with the matching cached installer and blockmap. Alternatively pass a
second directory containing the previous installer, its blockmap and
the extracted `resources/app.asar` and `resources/app-update.yml`.
The harness checks full and differential downloads over loopback and
intercepts process launch. Verify actual installation, relaunch,
matching installed hashes, PIN, history and Riot sign-in separately on
a test machine. Preserve both profile directories when testing rollback.

To exercise the installer on a disposable GitHub-hosted Windows VM,
create a draft targeting the full commit SHA and attach its five files.
Run **Peaks CI** on that same commit with `publish` off and the verified
installer SHA-256 in `upgrade_sha256`. This job installs 0.7.6, creates
a synthetic profile with its bundled backend and applies the draft NSIS
update silently. It checks the relaunch, copied vault, original files,
installed hashes, shortcuts and startup smoke test. It never publishes.

## Separate Rune preview channel

The [Rune build](../docs/rune-daily.md#build-and-verification) has a separate application directory, profile, version and release channel. Use the x64 MSVC Rust toolchain, Python 3.13, `uv`, NSIS 3 and an installed Chrome or Edge. Set `PEAKS_MAKENSIS` to the full path of `makensis.exe` if it is outside PATH and the local electron-builder cache. From the repository root, build and verify a local candidate with

```powershell
uv sync --locked --group rune
./scripts/build_rune_daily.ps1 -Distribution
```

Each successful run writes the installer, portable ZIP and `SHA256SUMS.txt` to `release/rune-local-<timestamp>/distribution`. The build verifies the helper and UI, exercises an isolated installation, checks shortcut targets and removal, and compares all ZIP entries to the original files. Keep the unpacked application's `_internal` folder next to `Peaks Rune.exe`.

For a signed build, use `-Signed -Distribution` on a Windows signing runner configured for [sign.ps1](sign.ps1). Set the desired version in [rune.version](rune.version) before building. Unsigned distribution is limited to versions ending in `-rc.N`. Stable tags use `rune-vX.Y.Z` and the installer asset name must be `Peaks-Rune-Setup-X.Y.Z-x64.exe`. The build does not publish. Verify a clean install, upgrade, rollback and live game session separately before publishing.

## Electron packaging

The Electron package contains two application runtimes: Electron's renderer
and main process, plus a dedicated PyInstaller **onedir** backend. Patchright's
pinned headed Chromium is staged as a separate Electron resource. Keeping the
Python service and browser files explicit makes the clean-machine boundary
auditable and gives Windows endpoint protection stable files to inspect.

## Local build

Use Node.js 22.12 or later, a native Python 3.13 environment, and `uv`:

```powershell
uv sync --dev --locked --group electron
npm ci
npm run build
```

The root postinstall runs Electron's official `install-electron` command so
the pinned runtime is present before the configured `electronDist` is packaged.
Electron 43.7.1 is a currently supported, security-patched release. Upgrading to
44 additionally requires migrating Peaks' image and sensitive-text clipboard
flows to Electron's new asynchronous clipboard contract, including shutdown
cleanup; do not change the runtime pin without validating those flows.

`npm run build:runtime` performs the native portion directly: it installs only
the pinned headed Chromium into `build/electron-runtime`, freezes
`packaging/electron_bridge_entrypoint.py` with `PeaksBridge.spec`, removes the
build-owner link that contains an absolute build-machine path, and smoke-tests
both the bridge protocol and browser launch from the frozen executable.

Electron Builder copies only the frozen `PeaksBridge` directory, staged browser
directory, and generated runtime manifest. Packaged Electron resolves those
exact resource paths, ignores `PEAKS_PYTHON`, `PYTHONHOME`, and `PYTHONPATH`,
and never falls back to a machine-wide interpreter. Riot Client discovery,
current-match detection, and automatic login remain Windows-only integrations.
Electron output lives under `release/electron`, separate from Vite's `dist`,
and the package allowlist includes only `dist/index.html` and `dist/assets/**`
so a repeated build cannot recursively ingest an older unpacked application.

Electron Builder also copies every package listed under `dependencies` into
`app.asar`. Vite already bundles the renderer's libraries, so only modules the
compiled main process `require`s at runtime (today `electron-updater`) belong
there; everything else is a `devDependency`. The Vite build re-encodes bundled
PNG art as WebP, capped at 2560 px, through `scripts/viteWebpAssets.mts`. The
source PNGs stay untouched for the Python UI and `scripts/fetch_assets.py`.

## Patchright packaging boundary

`PeaksBridge.spec` collects the pinned Patchright Python package, its native
Node driver and JavaScript support files, plus the zxing-cpp extension used to
decode Electron's bounded Riot-window bitmap without shipping Qt in the bridge.
`build_electron_runtime.py` reads
Patchright's own browser manifest, installs that exact Chromium revision with
`--no-shell`, validates the completed Windows executable, and records the
revision and versions in `runtime-manifest.json`. Electron's embedded Chromium
is not used as a substitute.

Browser binaries remain ignored build artifacts and must not be committed.
The staging script requires and retains Chrome for Testing's upstream `ABOUT`
notice and FFmpeg's `COPYING.LGPLv2.1`; it removes Winldd because that tool is
used only for build-time dependency validation. Release owners must still
review redistribution terms, corresponding-source obligations, and the update
policy.

## Windows release workflow

The CI package steps use `--publish never` and a read-only repository token.
Publishing a release is a separate maintainer action: create `v<version>` at the
exact source commit, then manually dispatch **Peaks CI** with **publish** enabled.
Only that explicitly requested publication job receives write permission. It
waits for both platform checks, retries each upload up to three times, and keeps
the release as a draft until all five assets have matching sizes and SHA-256
hashes. It refuses to replace an already published release or a mismatched tag.
Ordinary pushes, tags, pull requests, and manual runs with publish disabled never
publish. Signing is optional until
a certificate is configured through Electron Builder's `WIN_CSC_LINK` and
`WIN_CSC_KEY_PASSWORD` secrets (Windows), or `CSC_LINK` and `CSC_KEY_PASSWORD`
(macOS). Never commit certificate files or passwords. Unsigned builds remain
unsigned; passing integrity checks does not imply a publisher signature.

## Legacy Qt package

`Peaks.spec`, `scripts/build.py`, and `Peaks.iss` retain the earlier Qt onedir
and Inno Setup pipeline for regression coverage. They are not the backend or
installer used by the Electron package.

### Legacy Windows installer

The legacy command uses Inno Setup 6 (`ISCC.exe`) to turn the onedir
output into `dist/installer/Peaks-Setup-<version>.exe`:

```powershell
uv run python scripts/build.py --clean --smoke --installer
```

The installer requires no elevation and installs to the current user’s
`%LOCALAPPDATA%\Programs\Peaks`, with a Start Menu shortcut enabled by
default. Its stable AppId makes upgrades replace the existing application
files without wildcard deletion. Peaks’ encrypted profile at
`%LOCALAPPDATA%\Peaks\Peaks` is intentionally outside it and is preserved
across upgrades and uninstalls. Inno Setup is
resolved from PATH, `ISCC_EXE`, `INNO_SETUP_COMPILER`, or the standard Program
Files locations; the build never downloads an installer tool.

### Legacy signing

No signing certificate, token, or secret is required by the build. To sign a
local artifact, provide an executable signing hook explicitly:

```powershell
uv run python scripts/build.py --clean --sign-hook packaging/sign.ps1
```

The hook receives one argument: the `dist/Peaks` directory on Windows or the
`dist/Peaks.app` bundle on macOS. When `--installer` is used, it is invoked a
second time with the generated installer executable. A CI job can set
`PEAKS_SIGN_HOOK` instead. The hook is not run by default; configure
certificate access in the protected runner or signing service and keep
credentials out of the repository and build logs. Sign all nested Windows
executables/DLLs as appropriate, then sign the macOS bundle recursively.

## Release checks

`.github/workflows/ci.yml` installs locked JavaScript and Python dependencies,
runs Ruff, mypy, pytest, ESLint, Vitest and TypeScript, and builds the
web renderer. Windows also runs the native test suite and exercises the
packaged native supervisor with a temporary profile. Windows produces the NSIS
installer, blockmap, verified updater metadata, and SHA-256 checksums. macOS
produces a DMG, ZIP, updater metadata, and checksums. These are uploaded as CI
artifacts, never automatically published as a GitHub release.

Riot Client integration still needs a real Windows installation for manual
release testing. Electron release inspection should confirm that the runtime
manifest, frozen bridge, Patchright driver, and exactly one pinned headed
Chromium revision are present, while `.links` and build-machine paths are not.

## Optional Windows bridge source-data trim

The default bridge freeze is unchanged. For the separately reviewed Windows
AMD64 Python 3.13.17 dependency set only, set
`PEAKS_BRIDGE_TRIM_REDUNDANT_PYTHON_SOURCES=1` at build time to omit 171
redundant `.py` data copies whose compiled modules remain in the PYZ. The
build compares both collection plans and validates exact source and compiled
module hashes against `bridge_source_trim_manifest.json`, keeping the two
Patchright build hooks and all native/runtime files. Any mismatch fails the
opt-in build; unset the flag (or set to `0`) to use the original path.
The measured full onedir bridge saves 2.737 MiB; see
`native/rune/qa/candidates/freeze-source-trim-candidate.md` for the controlled
synthetic A/B and integration evidence. A successful smoke alone does not
attest live Riot authentication, the installer, or the signed migration.
