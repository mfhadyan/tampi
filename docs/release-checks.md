# Release checks

These are the checks run on the installers that GitHub Actions built for v1.0.0 and v1.1.0, before each release was published. The plan for the v1.0.0 checks is Task 6 and Task 7 of `docs/superpowers/plans/2026-12-12-v1-release.md`; v1.1.0 repeats the Windows ones and adds what changed.

## Windows

Machine: Windows 10 Home 22H2, Intel i7-6700HQ, a 1920x1080 screen at 125% scaling (1536x824 px work area). WebView2 runtime 158.0.4370.61.

### First pass: v1.0.0-rc.1

Installer: `Tampi_1.0.0_x64-setup.exe` from the v1.0.0-rc.1 draft, 97,488,451 bytes, SHA-256 `63371924c4ff204d3c824c0c0b5d0d3674fe9d75393ef06c4e6fcaeabfd7d92a`. rc.1 and rc.2 differ only in docs and in the macOS verify step, so the Windows build is the same code.

The installer ran from Claude's shell. That shell is a packaged app, so Windows redirected its writes to `%LOCALAPPDATA%` and `%APPDATA%` into the package's own folder. What the installer wrote is the same; only the location differs. The second pass installs from an ordinary terminal.

The workspace `models/` folder was renamed to `models.off/`, and `TAMPI_MODEL` was unset, so the app could only find the model it ships with.

| Check | Result |
|---|---|
| Silent install (`/S`) | Exit 0. The install folder holds `tampi-app.exe` (37,015,552 B), `DirectML.dll` (18,527,776 B), `models/dinov3-vits16.onnx` (86,666,986 B), `models/LICENSE-DINOv3` (7,503 B) and `uninstall.exe`. A Tampi shortcut is in the Start menu. |
| Start from the Start menu | Home opens with no missing-model line. |
| Licenses | The dialog shows the MIT text and the DINOv3 License. |
| 1. Folder picker | Open folder shows the Windows Select Folder dialog. Picking the test folder `tampi-rc` opens Setup with Leaf smut, 724 images. |
| Scan (Balanced, Fast) | Review's header reads "64 groups · 192 to move · 47 stay". |
| Move | "192 files moved", 532 images left; the disk agrees (532 in the dataset, 192 plus the plan and log in `tampi-rc_duplicates`). |
| 3. Open folder on Done | Explorer opens `tampi-rc_duplicates` beside it. |
| Undo | Asks "Put back 192 files?", then "192 files restored". The dataset has 724 files again, and its listing hash (`find . -type f \| sort \| xargs sha256sum \| sha256sum`) is `ec9ff44f…a11a65`, the same as before the scan. |
| 4. Closing with edits | After one Swap, the close button asks "Discard 1 change?". Keep editing leaves the edit in place (193 to move). Closing again and choosing Discard closes the app. |
| 2. Drag and drop | Not done here. Claude's screen control may only click in Explorer, not drag. The owner checks it. |

Network. A script sampled every second the TCP connections and UDP endpoints of `tampi-app.exe` and every process under it, from launch to exit (1,043 samples over 25 minutes).

- `tampi-app.exe` itself opened none.
- There were none during the two scans, the Move or the Undo.
- But WebView2's network process, a child of Tampi, connected to `edge.microsoft.com` (150.171.27.11:443) about a minute after launch and stayed connected for two minutes. A second launch did the same: UDP endpoints at 66 seconds, then TCP to 150.171.28.11:443, the same host, until the app closed.

That breaks the README's "The app does not use the network". A third launch, with WebView2's background networking and component updates turned off through `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`, showed no connections or endpoints at all.

Window. Windows opened the 1280x800 window at y=26 with an outer height of 838 px, so its bottom edge was at 864, below the top of the taskbar at 824. The footer with Back, Scan and Move N files was hidden under the taskbar until the window was maximized.

Both are fixed in `src-tauri/tauri.conf.json`: the window opens 720 px tall, and the window passes WebView2 `--disable-background-networking --disable-component-update` along with Tauri's own default flags.

A local release build with that config, and no environment variable, was checked before tagging rc.3. Its window opened at y=51 with its bottom at 809, so the Setup footer and Review's Move button were in view. A scan gave the same 64 groups and 192 files to move, and the photos loaded. Over 3.5 minutes the network script logged no connection that left the machine. The only rows were loopback connections to the Vite dev server, because a plain `cargo build` loads the UI from the dev URL.

### Second pass: v1.0.0-rc.3

Installer: `Tampi_1.0.0_x64-setup.exe` from the v1.0.0-rc.3 draft, 97,494,459 bytes, SHA-256 `c4e31b5129c42a2229da69452afe0af41839d3c9625c075d709ca84c9b4d9b80`. This time it ran from an ordinary terminal, so it wrote to the real `%LOCALAPPDATA%\Tampi`: the same five files, a Start menu shortcut, and an uninstall entry "Tampi 1.0.0" under HKCU.

Started from the Start menu with `models/` still renamed and `TAMPI_MODEL` unset, Home opened with no missing-model line. A scan of `tampi-rc` again gave 64 groups and 192 to move, with the photos loaded. One of WebView2's processes carried `--disable-component-update`, so the flags from the config reach WebView2.

Network: 133 samples over 3 minutes 21 seconds, a scan included. No TCP connections and no UDP endpoints, from Tampi or any process under it.

Window: this launch opened at y=106, with its bottom at 864, and the Setup footer was under the taskbar again. Windows moves each new window's default position further down the screen (y=26, then 51, and so on), so a fixed height cannot guarantee a fit. The window now opens centered in the screen's work area, and Tauri shrinks it if it would not fit (`"center": true` and `"preventOverflow": true`). Four launches of a local release build with that config all opened at y=37 with their bottom at 795.

### Third pass: v1.0.0-rc.5

Installer: `Tampi_1.0.0_x64-setup.exe` from the v1.0.0-rc.5 draft, 97,483,495 bytes, SHA-256 `4dec4f94a5dec86cfd74495503fc9585e71d3b7b0ba923657893958d2dd16476`. It installed silently over rc.3 from an ordinary terminal, and Tampi was started from its Start menu shortcut. The real AppData had no Tampi data yet, so this was a first run: Recent was empty and nothing was cached.

| Check | Result |
|---|---|
| Window | Opened at y=37 with its bottom at 795, inside the 824 px work area. Setup's footer (Back, "724 images · under 1 min", Scan) and Review's "Move 192 files" were in view without maximizing. |
| Folder picker | Opening `tampi-rc` through the Select Folder dialog led to Setup with Leaf smut, 724 images. |
| Scan (Balanced, Fast) | About a minute with an empty cache. Review read "64 groups · 192 to move · 47 stay", with the photos loaded. |
| Close | The window's close button closed the app, and its process exited. |
| Network | 621 samples over 14.5 minutes, the scan included: no TCP connections and no UDP endpoints, from Tampi or any process under it. |
| Uninstall (`uninstall.exe /S`) | Exit 0. The install folder, the Start menu shortcut and the HKCU uninstall entry are gone. As with Tauri's default uninstaller, the app's data stays: `recent.json` in `%APPDATA%\app.tampi.desktop`, and `cache.db` and the WebView2 folder in `%LOCALAPPDATA%\app.tampi.desktop`. The interactive uninstaller offers to delete them. |

### v1.1.0-rc.1

Installer: `Tampi_1.1.0_x64-setup.exe` from the v1.1.0-rc.1 draft, 97,724,803 bytes, SHA-256 `594ff4b2fc3907c6d453b8e815e5abf287bbfd1e1cf9eaf95e64227fb01e90b3`, the same digest GitHub lists for the asset. WebView2 runtime 159.0.4402.55.

The owner had installed 1.0.0 by hand into `D:\Program Files\test_tampi\Tampi`, and the silent installer reused that folder, so this pass checks an upgrade from 1.0.0. It ran from an ordinary terminal, and Tampi was started from its Start menu shortcut. The real AppData still held 1.0.0's scan cache: schema version 1, a `dhash` column, and 724 rows, none of them for the test folder.

| Check | Result |
|---|---|
| Silent install (`/S`) | Exit 0. The folder holds the same five files as 1.0.0, now with `tampi-app.exe` 37,930,496 B (product version 1.1.0); no file is left over from 1.0.0. The HKCU uninstall entry reads "Tampi 1.1.0". |
| Start from the Start menu | Home opens with no missing-model line. |
| Window | Opened at y=37 with its bottom at 795, inside the 824 px work area, as in rc.5. Setup's footer and Review's Move button were in view without maximizing. |
| Folder picker | Picked by the owner: the Select Folder dialog reopened at the deleted rc.5 test folder, and Windows' "Location is not available" message blocked Claude's input in the dialog. Picking `D:\tampi-check\rc` opened Setup with Leaf smut, 724 images. |
| Scan (Balanced, Fast) | Under 35 s. Review read "70 groups · 204 to move · 68 stay", with 101 look-alikes and 204 pairs, and the photos loaded. 1.0.0 gave 64 groups, 192 to move and 47 stay on the same folder; the difference is the PHash rule (#11). |
| Cache rebuilt | After the scan the cache had schema version 2, a `phash` column, features id `dinov3-vits16-cls-160-v1+features-v2`, and 724 rows, all for the test folder. 1.0.0's rows were gone. |
| Reviewed marks | After ↓ twice, the two pairs above the cursor turned grey with "✓ Reviewed", and the header read "2 of 101 reviewed". |
| Large view | Space showed the pair across the whole window, both photos side by side, with focus on Close. Esc closed it. |
| Move | "204 files moved", 520 images left; the disk agreed (520 in the dataset, 204 plus the plan and log in `rc_duplicates`). Nothing new appeared in the dataset. |
| Open folder on Done | Explorer opened `rc_duplicates`. |
| Drag and drop | By the owner: it works. |
| Undo | Asks "Put back 204 files?", then "204 files restored". The dataset has 724 files again, and its listing hash is `ec9ff44f…a11a65`, the same as before the scan. |
| Rescan from the cache | Under 4 s, the same counts; the reviewed count starts again at 0. |
| Closing with edits | After one Keep both, the close button asks "Discard 1 change?". Keep editing leaves the edit in place (203 to move, 1 kept back). Closing again and choosing Discard closes the app, and its process exits. |
| Network | 422 samples over 8 minutes 38 seconds, from launch to exit, covering the scan, Move, Undo, the rescan and the close: no TCP connections and no UDP endpoints, from Tampi or any of the up to 8 processes under it. |
| Uninstall | Not run: the uninstaller is unchanged since rc.5, and 1.1.0 stays installed for the owner. |

### v1.1.0-rc.2

Installer: `Tampi_1.1.0_x64-setup.exe` from the v1.1.0-rc.2 draft, 97,764,181 bytes, SHA-256 `12de38addac9bdd3fa7b46b2183a896562ac30b165d843eb13c1d016e02a5571`, the same digest GitHub lists for the asset. rc.2 differs from rc.1 only in the app icon (35060e6), so rc.1's checks above still stand and this pass looks only at the icon. It installed silently over rc.1 in `D:\Program Files\test_tampi\Tampi` from an ordinary terminal, and Tampi was started from its Start menu shortcut.

| Check | Result |
|---|---|
| Silent install (`/S`) | The installer finished: `uninstall.exe` and the Start menu shortcut were rewritten at install time, `tampi-app.exe` is 37,926,912 B (product version 1.1.0), and the HKCU uninstall entry reads "Tampi 1.1.0". Its exit code was not captured: the wrapper script printing it was cut short, though the installer itself ran to the end. |
| Icon in `tampi-app.exe` | The 16, 24, 32, 48 and 256 px icons Windows extracts from the installed exe are pixel-identical to the frames of `src-tauri/icons/icon.ico`. The shell's icon lookup returns the new icon for the exe and for the Start menu shortcut. |
| Start menu | "Recently added" shows Tampi with the new icon. |
| Title bar | The new icon. |
| Taskbar | At first the old striped icon: Explorer still held rc.1's icon in memory for the same exe path. After a shell "associations changed" notification (`SHChangeNotify(SHCNE_ASSOCCHANGED)`) and a restart of Tampi, it shows the new icon. Tauri's installer sends that notification only when it registers file types, and Tampi registers none, so an upgrade from 1.0.0 shows the old taskbar icon until Explorer refreshes (at the next sign-in at the latest). A fresh install is not affected. |
| Apps list | The uninstall entry's `DisplayIcon` is `tampi-app.exe`, so it carries the new icon. |
| Installer and uninstaller icons | NSIS's stock icon on both `Tampi_1.1.0_x64-setup.exe` and `uninstall.exe`. `bundle.windows.nsis.installerIcon` is not set, so every Tampi installer so far has shown it. |

### v1.1.0-rc.3

rc.3 (86f223e) sets the installer and uninstaller icons and adds a post-install hook that sends `SHChangeNotify(SHCNE_ASSOCCHANGED)`. Its CI build was not installed; rc.4 carries the same installer changes and was checked instead (below). Before tagging, a local build with the same release config was tested: its installer icon matched `icon.ico`, and after an upgrade from rc.1 the taskbar showed the new icon at once.

### v1.1.0-rc.4

Installer: `Tampi_1.1.0_x64-setup.exe` from the v1.1.0-rc.4 draft, 97,766,826 bytes, SHA-256 `633edf4067a5bb795fd6f1aa3d780859b5f5a7587df967ed93b7dd131f064459`, the same digest GitHub lists for the asset. rc.4 adds the Review fixes (860cb5d) to rc.3. The upgrade was tested from rc.1, so Explorer started out holding the old icon: rc.1 was installed silently, Explorer was told to reload icons, and Tampi was started from the Start menu. The taskbar showed rc.1's striped icon. Then Tampi was closed and rc.4 was installed silently over it.

| Check | Result |
|---|---|
| Silent install (`/S`) | Exit code 0. `uninstall.exe` was rewritten at install time and is 92,218 B, up from rc.1's 80,954 B with the hook. `tampi-app.exe` is 37,926,912 B. |
| Taskbar after the upgrade | Tampi, started from the Start menu with no manual refresh, showed the new icon on the taskbar at once. |
| Installer, uninstaller and app icons | The 16, 24, 32, 48 and 256 px icons Windows extracts from `Tampi_1.1.0_x64-setup.exe`, `uninstall.exe` and `tampi-app.exe` are pixel-identical to the frames of `src-tauri/icons/icon.ico`: 15 of 15. The Start menu shortcut points at `tampi-app.exe`. |
| Title bar | The new icon. |
| Review counts | The 724-image Leaf smut folder (`D:\tampi-check\rc`, Balanced, Fast) gave 70 groups · 204 to move · 68 stay, 101 look-alikes, the same as rc.1. Nothing was moved; the folder still holds 724 files. |
| Review marks | ↓ ↓ ↑ read "2 of 101 reviewed". The ringed pair (the one gone back to) showed in full colour with no label, and the pair above it was grey. Six more ↓ read "7 of 101 reviewed". |
| Pinned count | The list header ("Look-alikes", the count, Per page) stayed at the top of the list as it scrolled. The ringed pair always sat fully below it. |

## macOS

Machine: MacBook Air (M1, MacBookAir10,1, 7-core GPU), macOS 26.7.3 (25G342), WebKit 21624.5.1.11.3. The built-in Retina display is 2560x1600, scaled to look like 1680x1050 (backing scale 2); below the 31 pt menu bar the visible area is 1680x1019.

### v1.0.0-rc.5

DMG: `Tampi_1.0.0_aarch64.dmg` from the v1.0.0-rc.5 draft, downloaded in Firefox, 93,526,776 bytes, SHA-256 `11a2f27ec50a0b5a9d15a6695d883ef74846218ac4e0e09abcf7d4957f4bb481`, the same digest GitHub lists for the asset. The DMG and the copied app both carry the quarantine flag. The app is signed ad hoc, and `spctl --assess` rejects it as not notarized, as the release notes say.

The dev build ran from `v1-release` at `43e5090` with the model from the `model-dinov3-vits16-cls-160-v1` release. The data was a 724-image class folder (Leaf smut) and copies of 360 or 120 of its images. The measured scans used fresh copies, so none came from the cache. Steps are those of `docs/app.md`, "The macOS check".

| Step | Result |
|---|---|
| Dev 1. Evidence files | 52 files: 13 states (Kit included), light and dark, at 1280x689 and 1024x668 inside the window. `ok` in Scanning, Paused, the Cancel dialog, the Discard question, Done, the Undo question and After Undo. Fails in all four runs: `layout` on Home and Home with Licenses, `segments` on Setup, Review, LargeView and Kit. The numbers are in `docs/ui-evidence.md`. |
| Dev 2. Tab | With Keyboard navigation on, all 14 stops of Setup and the first 13 of Review showed a clear ring. Each *i* opened its tip. |
| Dev 3. Tooltips, Esc and dialogs | A hovered tip stays open while the pointer moves into it. Esc closed a tip, the Licenses dialog, the Cancel dialog, the Discard question and LargeView. |
| Dev 4. Review keys | Up and Down move the ring, K keeps both, S swaps, Space opens LargeView with focus on Close, Esc closes it. |
| Dev 5. Reduce motion | Pass. The switch is under Accessibility → Motion on macOS 26. With it on, a sampler found no transition and no animation over 215 samples on Home, Setup, Scanning, Review and LargeView. |
| Dev 6. The four manual checks | All four pass: the folder picker opens Setup; a folder dragged from Finder highlights the drop zone and opens Setup; Open folder on Done opens Finder at the duplicates folder; after K, the close button asks "Discard 1 change?", Keep editing keeps the edit, and Discard closes the app. |
| Dev 7. Scroll test | Not run (optional). |
| 1. Download | By the owner, in Firefox, from the "Tampi 1.0.0-rc.5" draft. |
| 2. Launch from the DMG window | By the owner, before this run. The first launch was blocked; after Open Anyway, Home showed no model warning (the owner's report, from memory). Whether that launch ran from the DMG window was not noted. |
| 3. Open Anyway | By the owner. The block said, from memory, that the app was from an unknown developer, which matched the release notes. Open Anyway in Privacy & Security, confirmed with Touch ID. |
| 4. Copy to Applications | The owner dragged Tampi to Applications. Launched from there, macOS did not block it again, and Home showed no model warning. The window opened centered: 1280x721 at x=200, y=181, wholly inside the 1680x1019 visible area. Setup's footer ("724 images · under 1 min" and Scan) and Review's "Move 192 files" were in view without resizing. |
| 5. Network watch | No connection from Tampi or WebKit (below). |
| 6. Wi-Fi off | By the owner: a scan of a fresh copy of the 724 images worked with Wi-Fi off and gave the same counts. The cache holds 724 rows for that copy. Wi-Fi is back on. |
| 7. Scan, Move, Undo | Scan (Balanced, Fast) of a fresh 724-image copy took about 25 s: "64 groups · 192 to move · 47 stay", Look-alikes 150, All pairs 192, the same as on Windows. Move: "192 files moved", 532 images left; the disk agreed (532 in the dataset, 192 in the duplicates folder). Undo asked "Put back 192 files?", then "192 files restored". The folder's hash (`find . -type f -exec shasum {} + \| sort \| shasum`) was `234bdaed7aa1029208e899ab8a955ba8bfad12bd` over 724 files before the Move and the same after the Undo. Nothing new appeared in the dataset: no `.tampi` and no hidden file. |
| 8. The four manual checks | All four pass in the installed app: the folder picker opens Setup with Leaf smut, 724 images; a folder dragged from Finder highlights the drop zone and opens Setup; Open folder on Done opens Finder at the duplicates folder; after one Keep both, the close button asks "Discard 1 change?", Keep editing keeps the edit (191 to move, 1 kept back), and Discard closes the app and its process exits. |

Network. Safari, Mail and the other apps that show web pages were quit first; one WebKit GPU process belonging to another app stayed, and it held no socket. The `lsof` loop of `docs/app.md` ran from 12:14:16 to 12:17:33: 40 samples over 3 minutes 17 seconds. They covered Tampi's launch, the scan of 724 images, the Move, the Undo, a rescan from the cache, closing with Discard, and the app's exit. Every line it printed was a timestamp: no connection from Tampi or from any WebKit process.

What went wrong:

- **Home scrolls sideways with a long recent path.** In the dev build the Recent list held a folder with a long path, and the page was 1,456 px wide at both window sizes, in light and in dark. The path ran past the window's right edge instead of ending in an ellipsis. The Windows runs had short recent paths, so this was not seen there. Fixed after this check: the Home columns are now `minmax(0,1fr)`, and the path ends in an ellipsis (`docs/ui-evidence.md`, "Changed by measurement", item 13).
- **Segmented controls are not equal width in WKWebView.** Setup's Mode group and Kit's Speed group measure 78.8 / 78.8 / 96.5 px (Background is wider). On Review the Sensitivity group measures 79.8 / 82.4 / 79.8 px with Balanced checked; its checked label is bold. With Strict checked it passes. The same checks pass in WebView2 on Windows. Chromium on this Mac measures the same widths, so the cause is the Mac's system font, not WebKit: the font stack starts with Segoe UI, which a Mac does not have, and "Background" is wider in the system font than a third of the control. Fixed after this check: the segments are now `minmax(0,1fr)`, so each is a third of its control (`docs/ui-evidence.md`, "Changed by measurement", item 13).
- **The focus ring shows on dialogs opened by a click.** In WKWebView the safe button (Keep scanning, Keep editing, Cancel on the Undo question) shows its ring at once. WebView2 shows it only after the first key. No check fails on this.
- **`docs/app.md` puts Reduce motion under Accessibility → Display.** On macOS 26 it is under Accessibility → Motion.
- **Claude's screen control cannot drive the bare dev binary.** The dev build was run from a scratch `.app` bundle around `target/debug/tampi-app`. Its first scan made macOS ask for access to the Downloads folder; the owner allowed it.
- **The evidence file name carries no state.** Scanning, Paused and the Cancel dialog all write `scanning-*`, so each pair of files had to be moved into a folder per state before the next press.

The settings changed for this run (Appearance, Keyboard navigation, Reduce motion) were set back afterward: Appearance Dark, Keyboard navigation off, Reduce motion off.

### v1.1.0-rc.1

The owner ran the macOS check on the v1.1.0-rc.1 DMG and reports that it passed. The step-by-step results were not recorded here.

### v1.1.0-rc.4

DMG: `Tampi_1.1.0_aarch64.dmg` from the v1.1.0-rc.4 draft, downloaded in Firefox, 94,013,655 bytes, SHA-256 `e102f6240b36c61bfd87a2ae87fd579ca8dff87532b2e1b390be594c626c5b9c`, the same digest GitHub lists for the asset. The DMG and the copy in Applications carry the quarantine flag. The app is signed ad hoc, and `spctl --assess` rejects it as not notarized, as the release notes say. The copy in Applications is identical to the app in the DMG (`diff -r`). rc.4 adds the Review fixes (860cb5d) to rc.3, and rc.3 adds the icon (35060e6), so this pass covers the installed-app steps of `docs/app.md`, the icon and Review's marks. The dev build steps were not run again: the UI changes since rc.5 are in Review only.

The data was the same 724-image class folder (Leaf smut), in two fresh copies.

| Step | Result |
|---|---|
| 1. Download | By the owner, in Firefox, from the "Tampi 1.1.0-rc.4" draft. |
| 2. Launch from the DMG window | By the owner. The first launch was blocked; after Open Anyway, Home showed no model warning. |
| 3. Open Anyway | By the owner, in Privacy & Security. It matched the release notes. |
| 4. Copy to Applications | By the owner. Launched from Applications, macOS did not block it again, and Home showed no model warning. The window opened centered at 1280x721, x=200, y=181, as in rc.5. Setup's footer ("724 images · under 1 min" and Scan) and Review's "Move 204 files" were in view without resizing. |
| Icon | The Dock, Finder (Applications, icon view) and Apps (macOS 26's Launchpad, checked by the owner) show the new T on its own amber squircle. macOS 26 did not put it on a grey tile. The mounted DMG's volume on the desktop shows the same icon. |
| 5. Network watch | No connection from Tampi or WebKit (below). |
| 6. Wi-Fi off | By the owner, with Wi-Fi off: a scan, Move and Undo worked and gave the same counts. That run rescanned the first copy (Scan again on Done), so its features came from the cache; the second copy was not scanned. Its log lists the same 204 moves as the run in step 7. Wi-Fi is back on. |
| 7. Scan, Move, Undo | Scan (Balanced, Fast) of a fresh copy: "70 groups · 204 to move · 69 stay", Look-alikes 101, All pairs 204. Windows rc.1 and rc.4 gave 68 stay on the same folder (below). Move: "204 files moved", 520 images left; the disk agreed (520 in the dataset, 204 images plus the plan and log in the duplicates folder). Undo asked "Put back 204 files?", then "204 files restored". The folder's hash was `234bdaed7aa1029208e899ab8a955ba8bfad12bd` over 724 files before the Move and the same after each Undo, the same as for rc.5. |
| Review marks | ↓ ↓ ↑ read "2 of 101 reviewed". The ringed pair (the one gone back to) showed in full colour with no label, and the pair above it was grey with "✓ Reviewed". Six more ↓ read "7 of 101 reviewed", as on Windows. Space opened the pair across the whole window with focus on Close; Esc closed it, and the count read 8, since Space marks the pair it acts on. |
| Pinned count | The list header ("Look-alikes", the count, Per page) stayed at the top of the list as it scrolled, and the ringed pair sat fully below it. |
| 8. The four manual checks | All four pass: the folder picker opens Setup with Leaf smut, 724 images; a folder dragged from Finder highlights the drop zone in amber and opens Setup; Open folder on Done opens Finder at the duplicates folder; after one Keep both, the close button asks "Discard 1 change?", Keep editing keeps the edit (203 to move, 1 kept back), and Discard closes the app and its process exits. |

Network. Safari, Mail and the other apps that show web pages were quit first. The `lsof` loop of `docs/app.md` ran from 18:27:41 to 18:30:32: 35 samples over 2 minutes 51 seconds. They covered Tampi's launch, the scan of 724 images, the marks and the large view, the Move and the Undo. Every line it printed was a timestamp: no connection from Tampi or from any WebKit process.

What differed:

- **69 stay on the Mac, 68 on Windows.** The group and move counts match (70 groups, 204 to move, 101 look-alikes), but one more image stays on the Mac. For 1.0.0 both systems gave 47 stay. The cause was not looked into. A likely one is a pair near the threshold whose similarity differs in the last digits between the Mac's ONNX Runtime and DirectML on Windows.
- **The plan file says `"tampi_version": "0.1.0"`.** The plan in the duplicates folder's `.tampi` folder carries the `tampi-core` crate's version, not the app's 1.1.0. This was the same in 1.0.0 and changes nothing the app does.

No System Settings were changed for this pass.
