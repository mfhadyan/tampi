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

The first run compiles the Rust side, which takes a few minutes. After that the window opens in seconds. Installers come in a later milestone.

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

The WKWebView column of `docs/ui-evidence.md` is filled from a run on a Mac. It needs macOS 12 or later, Rust, Node 24 and the model.

```
git fetch origin
git checkout m2-ui
git pull
npm ci
uv run scripts/export_onnx.py --out models/dinov3-vits16.onnx --fixtures fixtures/source
npm run tauri dev
```

Instead of the export, you can copy `models/dinov3-vits16.onnx` from the Windows machine. Use the plain `npm run tauri dev` here, not `--release`: the evidence shortcut only exists in the debug build. A scan is slow in that build, so use a small dataset, for example one class folder copied out of the rice dataset.

Then:

1. **Evidence files.** Press **Control+Shift+E** (Control, not Command) on each screen below. Do it in light and in dark (System Settings → Appearance), with the window at its default size and again dragged to its smallest (1024×700). Each press writes one file to `target/ui-evidence/`.
   - Home.
   - Setup.
   - Scanning; Scanning paused; Scanning with the Cancel dialog open (after 10 seconds).
   - Review; Review with a pair viewed large (Space); Review with the "Discard" question open (press K, then click Strict).
   - Done; Done with the Undo question open; Done after Undo.
2. **Tab.** Turn on System Settings → Keyboard → Keyboard navigation first; without it, Tab skips buttons. Press Tab through Setup and through the top of Review. Every stop should show a clear ring, and each *i* opens its tip.
3. **Tooltips, Esc and dialogs.** Hover each *i*, and move the pointer onto the tip: it stays open. Esc closes a tip and every dialog.
4. **Review keys.** Up and down move the ring; K keeps both; S swaps; Space views large; Esc closes the large view.
5. **Reduce motion.** Turn on System Settings → Accessibility → Display → Reduce motion. Nothing on any screen should animate.
6. **The four manual checks** above, with Finder in place of Explorer.
7. **Optional, the scroll test.** On a list of a few hundred pairs, open All pairs. Right-click, choose Inspect Element, and run `await tampiScrollTest()` in the console.

Send back the whole `target/ui-evidence/` folder, the console output of step 7 if you ran it, and one line per step 2 to 6: what you saw, and anything that looked wrong.

## Evidence tools (debug builds only)

- **Ctrl+Shift+E** writes the current screen's checks to `target/ui-evidence/<screen>-<scheme>-<width>x<height>-<engine>.json`.
- In the dev tools console (right-click, then Inspect):
  - `await tampiEvidence()` runs the same checks;
  - `tampiEvidence.focused()` reads the focus ring after a Tab;
  - `await tampiScrollTest()` scrolls Review's list and reports frame times.
- **On Windows**, `scripts/webview2-cdp.mjs` drives the real window through the Chrome DevTools Protocol. Start the app with `$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9223'; npm run tauri dev`. The script's header shows how to use it. **While that port is open, any program on this computer can drive the app, Move and Undo included.** Close the app when you are done, then run `Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`: the variable outlives the app in that PowerShell session.
- **`tauri dev` runs without the Content-Security-Policy**: Tauri applies it only to the built app's own protocol. To check it, run `npm run tauri build -- --no-bundle` and open `target/release/tampi-app.exe`.

None of these are in a release build.
