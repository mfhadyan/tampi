# Running the desktop app

Tampi's desktop app finds near-duplicate photos in a dataset folder and moves them out of it. Nothing is deleted, and Undo puts every file back. It runs offline, on Windows 10/11 and macOS 12 or later.

## What you need

- **Rust**, stable. On Windows, use the MSVC toolchain.
- **Node 24** or later, with npm.
- **The model** at `models/dinov3-vits16.onnx`, or the environment variable `TAMPI_MODEL` set to its path. To make it, run `uv run scripts/export_onnx.py --out models/dinov3-vits16.onnx --fixtures fixtures/source`. That needs Hugging Face access to the gated model (`hf auth login`). Copying the file from another machine works too.
- **On Windows, the WebView2 runtime.** Windows 11 has it, and so does Windows 10 with a current Edge.

## Run it

From the repository root:

```
npm ci
npm run tauri dev
```

The first run compiles the Rust side, which takes a few minutes. After that the window opens in seconds.

For a real dataset, run `npm run tauri dev -- --release` instead. The plain command builds the Rust side without optimisation, and reads images about five times slower. On the 9,769-image rice dataset that is about 68 minutes, where Setup says about 14. The release build took 13.8 minutes. The first release build compiles for a few more minutes. It does not have the evidence shortcut below (Ctrl+Shift+E).

## The screens

1. **Home.** Open folder, or drop a folder on the window. Each subfolder of the dataset is a class. Folders you opened before are listed under Recent. A folder that has gone is marked Missing and can be removed from the list.
2. **Setup.** Choose the classes to scan and the settings. Each setting has an *i* button that explains it.
   - Sensitivity: Strict, Balanced or Loose.
   - Keep: which photo of a group stays.
   - Mode: Fast uses every core. Light uses half, with about half the peak memory, for up to 13% more time. Background uses one, so the computer stays usable.
   - Move to: by default `<dataset>_duplicates`, next to the dataset.

   The footer shows the image count and the time the scan should take.
3. **Scanning.** Shows progress and the time left. You can Pause, Resume and Cancel. Cancel asks first once the scan has run for 10 seconds. Closing the window loses the scan.
4. **Review.** The pairs to check come first. *Look-alikes* are pairs whose pixels differ, least similar first. Pairs with matching pixels are behind *Show them* and *All pairs*.
   - **Keep both** (K) keeps the photo in the dataset.
   - **Swap** (S) keeps the other photo of the pair instead.
   - **Space** views the pair large. Up and down move between pairs.
   - Changing the sensitivity regroups at once, without a new scan. If you have edits, it asks before discarding them. Back asks the same.
   - **Move N files** moves everything that is marked Move.
5. **Done.** Shows how many files moved, where they went, and any that were skipped and why.
   - **Scan again** scans what is left. A second pass finds more duplicates.
   - **Open folder** opens the duplicates folder.
   - **Undo** puts the files back, after asking.

The app writes nothing inside the dataset folder. Moved files keep their class subfolder inside the duplicates folder. The move log is in the duplicates folder too, under `.tampi/`.

## Undo later, from the command line

Done's Undo only works until you leave that screen. To undo a move later, use the command line:

```
cargo build --release -p tampi-core --bin tampi-bench
target/release/tampi-bench undo "<duplicates folder>"
```

Each run undoes the latest move into that folder. Run it again to undo the one before. See `docs/cleanup.md` for more.

## Manual checks

Automation (`scripts/webview2-cdp.mjs`) drove the window for everything in `docs/ui-evidence.md` except these four. Check them by hand after a UI change:

1. **Folder picker.** On Home, click Open folder, pick a dataset and click Select Folder. Setup opens for that folder.
2. **Drag and drop.** Drag a dataset folder from Explorer or Finder onto the Home window. The drop zone highlights while you hold it there. Dropping opens Setup for that folder.
3. **Open folder on Done.** After a Move, click Open folder. Explorer or Finder opens the duplicates folder.
4. **Closing with edits.** On Review, press K on a pair, then close the window with its close button. It asks "Discard 1 change?". Keep editing leaves the window open with the edit still there. Doing it again and choosing Discard closes the app.

## The macOS check (WKWebView)

The WKWebView column of `docs/ui-evidence.md` is filled from a run on a Mac. The run has two parts: the dev build, which writes the evidence files, and the installed app from the DMG.

### What you need

- A Mac with an Apple chip and macOS 12 or later.
- Rust, Node 24, the Xcode command line tools (`xcode-select --install`), and `gh` signed in.
- The model. It is a pre-release asset on GitHub, so there is nothing to export.

### Dev build

```
git fetch origin
git checkout main
git pull
npm ci
mkdir -p models
gh release download model-dinov3-vits16-cls-160-v1 -p dinov3-vits16.onnx -D models --clobber
npm run tauri dev
```

You can also download `dinov3-vits16.onnx` from the model release page and put it in `models/`. Use the plain `npm run tauri dev` here, not `--release`: the evidence shortcut only exists in the debug build. A scan is slow in that build, so use a small dataset, for example one class folder copied out of the rice dataset.

Then:

1. **Evidence files.** Press **Control+Shift+E** (Control, not Command) on each screen below. Do it in light and in dark (System Settings → Appearance), with the window at its default size and again dragged to its smallest (1024×700). Each press writes one file to `target/ui-evidence/`.
   - Home; Home with the Licenses dialog open (click Licenses).
   - Setup.
   - Scanning; Scanning paused; Scanning with the Cancel dialog open (after 10 seconds).
   - Review; Review with a pair viewed large (Space); Review with the "Discard" question open (press K, then click Strict).
   - Done; Done with the Undo question open; Done after Undo.
2. **Tab.** Turn on System Settings → Keyboard → Keyboard navigation first; without it, Tab skips buttons. Press Tab through Setup and through the top of Review. Every stop should show a clear ring, and each *i* opens its tip.
3. **Tooltips, Esc and dialogs.** Hover each *i*, and move the pointer onto the tip: it stays open. Esc closes a tip and every dialog, the Licenses dialog included.
4. **Review keys.** Up and down move the ring; K keeps both; S swaps; Space views large; Esc closes the large view.
5. **Reduce motion.** Turn on System Settings → Accessibility → Motion → Reduce motion (on macOS 15 and earlier it is under Accessibility → Display). Nothing on any screen should animate.
6. **The four manual checks** above, with Finder in place of Explorer.
7. **Optional, the scroll test.** On a list of a few hundred pairs, open All pairs. Right-click, choose Inspect Element, and run `await tampiScrollTest()` in the console.

Quit the dev build when you are done.

### Installed app

This checks the DMG the way a user gets it. The installer is a draft release on GitHub, so open it from the Releases page while signed in. Do not copy the model into the app: it is inside.

1. **Download.** Open the draft release for the rc tag in a browser and download `Tampi_<version>_aarch64.dmg` (for example `Tampi_1.1.0_aarch64.dmg`) from there. Do not use `gh`: only a browser download gets the quarantine flag, and without it macOS never blocks the app, so step 3 would check nothing.
2. **Launch from the DMG window.** Open the DMG and double-click Tampi in its window. This first launch will be blocked. Do step 3 now. Then double-click Tampi in the DMG window again. It runs from the mounted DMG, a read-only volume. Home should open with no model warning. Quit it.
3. **Open Anyway.** The app is ad hoc signed and not notarized. The Open Anyway button appears in System Settings → Privacy & Security only after a blocked launch. Scroll down, click Open Anyway next to Tampi, then confirm with Open. macOS may ask for your Mac password or Touch ID. Note what the block looked like and whether it matched the release notes.
4. **Copy to Applications.** Drag Tampi to Applications, eject the DMG, and launch Tampi from Applications (or the Dock). Home should open with no model warning. Note whether macOS blocked it again.
5. **Network watch.** With Wi-Fi still on, quit Safari, Mail and any other app that shows web pages. Start Tampi, then in Terminal run the command below for about three minutes, and start a scan while it runs. It prints the time every five seconds and any network connection held by Tampi or by WebKit's processes. Note every other line it prints. Stop it with Control-C.

   ```
   while true; do date +%T; lsof -nP +c 0 -i | grep -iE 'tampi|webkit'; sleep 5; done
   ```
6. **Wi-Fi off.** Turn Wi-Fi off, and unplug Ethernet if you use it. The app must work with no network.
7. **Scan a small folder, then Move, then Undo.** Use a small dataset. Scan it, Move the duplicates, then Undo. The files should come back where they were.
8. **The four manual checks** above, with Finder in place of Explorer.

Turn Wi-Fi back on when you are done.

### Send back

- The whole `target/ui-evidence/` folder.
- The console output of dev step 7, if you ran it.
- One line per step: dev steps 2 to 6, and installed steps 1 to 8. Say what you saw, and anything that looked wrong.

## Evidence tools (debug builds only)

- **Ctrl+Shift+E** writes the current screen's checks to `target/ui-evidence/<screen>-<scheme>-<width>x<height>-<engine>.json`.
- In the dev tools console (right-click, then Inspect):
  - `await tampiEvidence()` runs the same checks;
  - `tampiEvidence.focused()` reads the focus ring after a Tab;
  - `await tampiScrollTest()` scrolls Review's list and reports frame times.
- **On Windows**, `scripts/webview2-cdp.mjs` drives the real window through the Chrome DevTools Protocol. Start the app with `$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9223'; npm run tauri dev`. The script's header shows how to use it. **While that port is open, any program on this computer can drive the app, Move and Undo included.** Close the app when you are done, then run `Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`: the variable outlives the app in that PowerShell session.
- **`tauri dev` runs without the Content-Security-Policy**: Tauri applies it only to the built app's own protocol. To check it, run `npm run tauri build -- --no-bundle` and open `target/release/tampi-app.exe`.

None of these are in a release build.
