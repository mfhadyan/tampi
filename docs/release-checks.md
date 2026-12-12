# Release checks

These are the checks run on the installers that GitHub Actions built for v1.0.0, before the release was published. The plan for them is Task 6 and Task 7 of `docs/superpowers/plans/2026-12-12-v1-release.md`.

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
| 1. Folder picker | Open folder shows the Windows Select Folder dialog. Picking `D:\Documents\tampi-rc` opens Setup with Leaf smut, 724 images. |
| Scan (Balanced, Fast) | Review's header reads "64 groups · 192 to move · 47 stay". |
| Move | "192 files moved", 532 images left; the disk agrees (532 in the dataset, 192 plus the plan and log in `tampi-rc_duplicates`). |
| 3. Open folder on Done | Explorer opens `D:\Documents\tampi-rc_duplicates`. |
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

Installer: `Tampi_1.0.0_x64-setup.exe` from the v1.0.0-rc.3 draft, 97,494,459 bytes, SHA-256 `c4e31b5129c42a2229da69452afe0af41839d3c9625c075d709ca84c9b4d9b80`. This time it ran from an ordinary terminal, so it wrote to the real `C:\Users\Hadyan\AppData\Local\Tampi`: the same five files, a Start menu shortcut, and an uninstall entry "Tampi 1.0.0" under HKCU.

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
