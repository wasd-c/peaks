# VALORANT optimization in Peaks Rune

Close VALORANT, unlock Rune and open **Optimization**. Choose an account and move the **Performance → Quality** slider. Expand **Advanced** to fine-tune individual settings. Moving the slider again replaces the eleven graphics choices below.

The first-person screenshot stays visible. Select the map name below it to switch between **Haven** and **The Range** without editing your settings. When you have unsaved changes, drag the divider to compare your saved settings on the left with your draft on the right. Saving or discarding hides the divider.

Rune uses real VALORANT screenshots from the same viewpoint at different graphics levels. On [Haven](https://www.computerbase.de/artikel/gaming/valorant-benchmark-test.72352/), compare the wall, floor and crates at Low and High. [The Range](https://www.gamingpcbuilder.com/best-graphics-setting-for-valorant/) adds two Medium captures with effects off and on. Look at the hedge edges, shadows and the light on the rifle.

Each label names the closest available capture. Rune matches detail, material and texture quality, then uses bloom, vignette and clarity to break ties. Several combinations can share a screenshot. The captures use the publishers’ game versions and graphics settings. They cannot reproduce every Advanced change or predict frame rate or latency. Rune applies no artificial blur.

## Choosing a preset

| Graphics setting | Performance | Competitive | Balanced | Detailed | Quality |
|---|---|---|---|---|---|
| Material | Low | Low | Medium | High | High |
| Texture and UI | Low | Medium | Medium | High | High |
| Detail | Low | Low | Medium | Medium | High |
| Anti-aliasing | Off | MSAA 2× | MSAA 2× | MSAA 2× | MSAA 2× |
| Anisotropic filtering | 1× | 4× | 8× | 16× | 16× |
| Improve clarity | Off | Off | On | On | On |
| Bloom and cast shadows | Off | Off | Off | On | On |
| Distortion and vignette | Off | Off | Off | Off | On |

Rune’s presets start with [Riot’s low-FPS guidance](https://playvalorant.com/en-us/news/game-updates/valorant-game-and-network-instability-basics/). The second step favors smoother edges and clearer textures while keeping material and detail low, informed by [ProSettings](https://prosettings.net/guides/valorant-options/) and [player discussion on r/VALORANT](https://www.reddit.com/r/VALORANT/comments/1pb43j4/graphics_settings_that_actually_make_a_difference/). Check **Settings → Video → Stats** in the same scene to measure the effect on your PC.

The slider leaves **VSync**, **NVIDIA Reflex**, **multithreaded rendering** and the four FPS limits alone. [NVIDIA’s guide](https://www.nvidia.com/en-us/geforce/guides/gfecnt/202010/system-latency-optimization-guide/) explains the latency and tearing trade-off. [Riot recommends](https://support.riotgames.com/en-us/valorant/support-tools/multithreaded-rendering/) at least 8 GB RAM, 2 GB VRAM and eight logical CPU cores for multithreaded rendering. Adjust the always, menu, background and battery limits separately.

## Saving and syncing

Saving targets the selected account. With sync enabled, Rune applies the saved values to all eligible owned accounts on this PC and checks the launching account again before starting VALORANT through Rune. Turning sync off and saving stops future reapplication. Previously written settings stay in place.

The saved count includes each eligible profile once, even if its values already matched. Rune skips followed players and profiles with missing, ambiguous or unreadable files. For a new account, launch VALORANT once, exit and reopen Optimization. If the roster or settings changed while editing, reload before saving.

Rune updates supported keys in `Windows\RiotUserSettings.ini` and `WindowsClient\GameUserSettings.ini` under `%LOCALAPPDATA%\VALORANT\Saved\Config\<account>-<region>`. Older profiles can use `Windows\GameUserSettings.ini`. Rune verifies writes and attempts to roll back a failed save. Riot’s INI format is undocumented. A patch or roaming settings can override local values, so confirm them in **Settings → Video** after launch.

## Restoring a backup

1. Close VALORANT, disable sync in Rune, save and quit Rune.
2. Open `%LOCALAPPDATA%\Peaks\Rune\Backups\VALORANT` and select the timestamped folder for the change you want to undo. It contains the original versions of files that changed.
3. Keep a copy of the current files. Copy the backed-up INIs into their matching account, region and Windows subfolders under `%LOCALAPPDATA%\VALORANT\Saved\Config`. Restoring a full file also reverts later edits to other settings in it.
