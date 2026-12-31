# Peaks Rune for local Windows use

Open **Peaks Rune** from the desktop after quitting Peaks from its notification area icon. Leave Riot Client open. Keep the two Peaks versions separate while switching accounts. Earlier Electron releases do not use Rune's single-instance lock.

## First launch

When both profiles exist, **Oui** imports Electron and **Non** imports Rune DEV. **Annuler** keeps both untouched and quits. With one available source Rune copies it automatically. Enter the PIN that worked when the copy was made. With no existing profile Rune asks for a new four-digit PIN twice. Incomplete profiles and unavailable protected keys block import. A copied streamer preference keeps player names masked.

Rune stores its own SQLite database and encrypted vault under `%LOCALAPPDATA%\Peaks\Rune`. Import uses SQLite backup and checks the database and encrypted vault before publishing the directory. Existing data in Rune is never automatically replaced. Imported vaults still depend on the same Windows account and the existing protected key. Keep the original credentials in Windows Credential Manager. Avoid resetting Electron or removing its protected key.

## Account collections

Use **Accounts** to switch between the portrait grid, wide cards and carousel. New profiles start on portraits. A saved choice from an earlier Rune build opens the same wide cards or carousel as before. Search by name, Riot ID or region. In streamer mode, use the numbered aliases.

Select **+** beside **Collections** and type in the new sidebar row under **All accounts**. *Smurfs* is only a placeholder. Press Enter to save or Escape to cancel. Use the pencil beside a saved collection to rename it, change its icon or delete it. Deleting a collection keeps every account.

Drag the name or ranks on an account card onto a sidebar collection. You can also use the card’s folder button to check several collections, or change them in **Edit profile**. Profile changes take effect together when you save. Click the portrait with the overlapping cards to choose game art.

Search applies to the selected collection in all three views. **All accounts** clears the collection filter. Optimization still uses the full roster. Collections stay local to the Rune profile and are hidden while locked or in streamer mode.

## Everyday use

- Open [Optimization](rune-optimization.md) to compare VALORANT graphics presets, adjust FPS limits, sync settings across owned accounts or find your backups.
- Switching windows leaves Rune unlocked until the selected idle timeout. Set **Verrouillage automatique** under privacy to 1, 5, 15, 30 or 60 minutes. **Fermeture** is the default for new profiles and disables the timer. Existing intervals, including a saved 60 minutes, are preserved. Closing to the tray keeps the process running. Use the lock action or quit Rune to end the unlocked session. To lock immediately, use the account menu.
- In the account editor, select the picture to choose an agent, champion, equipped VALORANT card or League icon. **Automatique** uses your latest recorded League or VALORANT character. An account with no such match can still use a manual portrait. Open the picker with the matching game client connected to refresh equipped choices. League icons are downloaded from CommunityDragon by public icon number and cached locally.
- Open a profile to see the final TFT board with stars, items and active traits. Open the report to see larger portraits and champion names across the lobby. An unknown item is marked with a question mark. League rows show the champion, result, damage, LP change, vision, K/D/A and CS per minute when recorded. The match and recap use the corresponding landscape for Summoner’s Rift, Howling Abyss and Arena.
- VALORANT rows show the map and agent, game mode, round score, Performance Score, RR change, K/D/A, headshot rate and time. A dash means the value was unavailable. Refresh statistics while signed into the matching Riot account to retrieve eligible recent match details. [Riot’s Performance Score](https://support.riotgames.com/en-us/valorant/gameplay/performance-score) is a separate 0–500 metric. Rune accepts a named score or, for eligible queues with temporary telemetry, the bounded player field whose maximum agrees with Riot’s match MVP. Rune never estimates it from combat stats.
- Matches counts the complete saved selection for the account and game. Scrolling near the end appends the next 100 matches. Win rates, top-four rates, time played and rating changes use recorded activity for the whole selection. Recent averages use up to 20 matches and skip missing values. The rank chart stays within one division.

- Use the account actions button beside the pencil in Accounts or on the profile to reconnect, scan a Riot login QR, or confirm MFA setup. Select a local image up to 8 MiB (PNG, JPEG, BMP or WebP) or paste an image from the clipboard. Only use a QR displayed by your own Riot Client. Selecting or pasting starts the sign-in with the selected account's saved session. Verify the account name and keep Riot recovery options available. Enrolling MFA changes the Riot account. Electron does not receive the new authenticator. The copy button requests a six-digit code and attempts to clear that clipboard item after 15 seconds if unchanged.
- In the top bar, the Riot icon shows whether the client is running. Use the gamepad to cycle between off, favorite and ask. Select the game icon to launch or the arrow to change the global favorite. An account's own favorite takes precedence when launching for that account. The refresh button beside **+** refreshes the account list. The one on a profile refreshes that account and keeps the selected game open.
- Press **Ctrl+K** to find an account or action. Select with the arrow keys and press Enter. Press Escape to cancel.
- Choose a game on an active account to launch directly. A rejected saved session can open one browser recovery attempt. Finish verification in Chrome or Edge. Switching is blocked while a game is running. Signing out while a game is open requires confirmation to close the game.
- The expanded account menu includes lock, change Rune PIN, and sign-out for the active account. To change the PIN, enter the new code twice and then validate with the current one. Quit to cancel an unfinished change.
- While locked, Rune can display the current match and verified account. Streamer mode masks names. The game controls use the existing Riot session. Open the account menu to sign out. Reconnection and account switching require your PIN. Type it in the top bar during a match or in the center when idle.
- With **Réduire à la fermeture** enabled, closing hides the window when the tray is available. Click the tray icon or launch the shortcut again to reopen it. Use **Quitter** in the tray to exit. Without an available tray, closing exits.
- Under **Démarrage et fenêtre**, Windows startup is separate from Electron. **Démarrer en mode réduit** only affects login launches. The three most recent eligible accounts appear by name in the unlocked tray menu and by number in the taskbar menu. Locking or enabling streamer mode removes shortcuts and invalidates their tokens.
- **Mode streamer** replaces names with numbered aliases and hides search, followed profiles and account editing. Discord sharing is optional and pauses while locked or streaming. Enabling it sends game, queue, score, party and elapsed time to Discord when available. Diagnostics are a separate opt-in for operation names, outcomes, operation duration, platform and version. Both options default to off. The optional Riot developer key under **Données Riot** is stored in the encrypted Rune vault.
- From a player search, follow or unfollow the player and open match reports from the results. A saved profile shows up to five cached summaries per game. Refresh the profile to request the full history available through search, up to twenty records per game. These limits do not apply to the account archive.
- **Current Match** follows the active account. A confirmed game change or match end clears the previous scoreboard. If the connection drops, Rune keeps a recent board for at most eight seconds. In VALORANT, switch between current statistics and recent averages when both are available.
- Select a visible player name to see the available match statistics and rank. From there you can open your own saved history or search for another player's full Riot ID. The profile closes if the roster changes. Private players and streamer mode have no profile action.
- The end-of-match recap appears once Rune has the corresponding result and can identify your player. **×** or **Escape** dismisses the recap and leaves the previous page open. Only **Full report** opens the detailed result. Closing the recap preserves the match in your history. You can reopen it there to copy or save an image.
- VALORANT recaps show average combat score (ACS) when combat score and rounds played are recorded. History and shared images keep Performance Score. In the recap, read each round’s events from the bottom up. Hover an icon for its meaning. Use the wheel or focus the timeline and press the arrow keys to reach later rounds.
- Select a game on an owned account to see its recorded rank changes. With at least two observations in the current division Rune plots the recent points in that division. Otherwise the chart uses known changes or performance from the displayed matches.
- **Compte Riot** opens account management. Removing a Rune account requires confirmation and removes its Rune data. It does not delete the online Riot account.
- To return to Electron, quit Rune and start the original Peaks. Changes and match history in either profile do not sync. Riot-side changes remain in effect. A saved session may require a new sign-in.

## Moving from Electron 0.7.6

This build is a separate installation. The first import preserves the database and encrypted vault on the same Windows account. The two window preferences are read from the Electron window-behavior file when Rune has no desktop settings yet. The Windows startup entry is separate. Discord and diagnostics require separate consent. Electron local storage, including the language, sidebar and account view, is not imported. There is no automatic merge or reverse migration.

## Recovery

With both apps closed, the following PowerShell command opens a protected recovery prompt.

```powershell
$desktop = [Environment]::GetFolderPath('Desktop')
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $desktop 'Peaks Rune.lnk'))
& $shortcut.TargetPath --recover
```

Choose a fresh Electron import or an empty new profile. Confirm only if the existing Rune data can be set aside. After confirmation Rune archives the old directory as `Rune-backup-<id>` beside the replacement. The backup retains its original PIN and key requirements. This cannot recover a forgotten PIN, merge match history or restore access to Riot MFA.

## Build and verification

Run `./scripts/build_rune_daily.ps1` from PowerShell in this checkout with Rust MSVC x64, the Rune Python environment and Chrome or Edge. The build compiles the helper and UI, freezes the Python supervisor, checks the embedded binary hashes and runs the isolated smoke test. Each build creates a new directory in release. Keep its executable and _internal folder together.

The default build prepares smaller artwork for the display sizes Rune uses. Pass `-OriginalArt` to embed the original image payloads. On NTFS, `-CompressOnDisk` applies Windows LZX compression to the new output before smoke testing it. Copying that folder to another location can lose the filesystem compression. See [Daily build size](rune-daily-size.md) for measurements and verification.

Use `./scripts/build_rune_daily.ps1 -Distribution` with NSIS installed to create a per-user Windows installer, portable ZIP and SHA-256 checksums in the build's `distribution` folder. This step checks the full file inventory, tests an isolated installation, shortcuts, launch and removal, then compares every ZIP entry to the build. Extract the entire ZIP to use it. Both formats use the same local Rune profile. Uninstalling keeps the profile and earlier versions.

Rune has its own version in `packaging/rune.version`. Unsigned packaging is restricted to local release candidates. Use `-Signed -Distribution` on a configured signing machine for stable builds. The helper and UI are signed before their hashes are embedded. The launcher and setup are signed afterwards. The build never publishes a release.

Settings checks for stable `rune-vX.Y.Z` releases with a corresponding `Peaks-Rune-Setup-X.Y.Z-x64.exe`. The user opens the release page and installs updates manually. Earlier Electron releases and Rune candidates are excluded. The separate Electron replacement entry stays disabled.

The packaged smoke test uses temporary DPAPI data, Windows keyring availability, the native PIN screens, QR decoding and an in-memory browser page. Live Riot authentication, MFA enrollment, game launching and actual match capture need a separate user session.
