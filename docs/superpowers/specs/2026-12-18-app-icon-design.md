# Tampi app icon: design

Date: 2026-12-18. Status: draft for the owner's review.
The drawing was chosen on the design canvas "Tampi icon directions" (https://claude.ai/artifact/K4npaPnGw1k5rQtDwfePun, board "Layered", private to the owner).

## Intent

Replace the scaffold's placeholder icon, diagonal stripes that turn into a flat square at 16 px, with a real icon. It ships in 1.1.0: it lands on PR #13 together with the uncommitted rc.1 results in `docs/release-checks.md`, and then v1.1.0-rc.2 is tagged.

The icon tells the name. *Tampi* is winnowing rice on a *nyiru*, a round woven tray. The icon is a T whose crossbar is the tray seen from the side. One rice grain lands back in the tray while its identical twin is tossed out, which is what Tampi does with a look-alike pair.

## Goals

1. The Layered style from the canvas, unchanged:
   - an amber tile with a top-left to bottom-right gradient (#bb7c22 to #7f4907);
   - a cream tray with a soft shadow under it and a rim line;
   - a slightly darker stem;
   - two rice grains with small shadows.
2. Each platform gets the tile that suits it:
   - Windows gets the fuller tile, 928 of 1024 px.
   - macOS gets Apple's grid: a continuous-curve square of 824 of 1024 px. macOS 26 puts icons that don't match its rounded square on a grey tile, and Apple says icons that already match get fitted automatically.
3. Windows sizes of 32 px and under use a simpler drawing without the shadows or the rim line. Below 48 px those turn to smudge.
4. One command rebuilds every icon file from the drawings.

## Non-goals

- An Icon Composer file (`AppIcon.icon`) for the Liquid Glass look on macOS 26. Tauri 2.13 and the macos-26 release runner could build one. It would be hand-written and couldn't be previewed on Windows, and a broken file fails the Mac build. Revisit if rc.2 looks flat or lands on the grey tile in the owner's Dock.
- Android and iOS icons, a favicon, a logo inside the app's UI, and Windows light/dark "unplated" assets (those apply to MSIX packages, not to the NSIS installer).
- Outer drop shadow on the macOS tile. macOS 26 removes baked-in shadows and adds its own, and a shadow could affect how macOS decides the icon matches the rounded square. Claude's call.

## Approaches considered

- **A. One drawing, one `npx tauri icon`.** Fastest. The Mac would get the Windows tile and might land on the grey tile, and 16–32 px would keep the smudgy detail.
- **B. Three drawings and a small script (picked by the owner).** `source.svg` for Windows, `source-mac.svg` for `icon.icns`, `source-small.svg` for the small Windows frames, put together by `scripts/make_icons.py`.
- **C. B plus an Icon Composer file.** See Non-goals.

## Design

Drawings in `src-tauri/icons/`, all on a 1024 px canvas, plain SVG that resvg (the renderer inside `tauri icon`) supports:
- `source.svg`: Layered, 928 px tile. Makes everything except the files below.
- `source-mac.svg`: Layered, 824 px tile. Makes `icon.icns` only.
- `source-small.svg`: Layered with no shadows and no rim line, 928 px tile. Makes the 16, 24 and 32 px frames of `icon.ico`, and `32x32.png`.

`scripts/make_icons.py` is run with `uv run`, the same way as the repo's other Python scripts, with Pillow as its only dependency. It:
1. Runs `npx --no-install tauri icon <drawing> -o <temp dir>` once per drawing.
2. Copies into `src-tauri/icons/` only the files that folder holds today. The Android and iOS folders the command also makes are not copied.
3. Rebuilds `icon.ico` with frames of 32 (first, as Tauri's docs ask), 16, 24, 48, 64 and 256 px. The 16, 24 and 32 px frames come from the small drawing; the rest from `source.svg`.
4. Checks its own output and fails loudly: the six ICO sizes are present, the small frames match the small drawing's render, and `icon.icns` came from the Mac run.

`tauri.conf.json` does not change. Its `bundle.icon` list already names these files.

## Checks

- Before committing: a contact sheet of the generated files, at real size, on dark and light backgrounds. The ICO frames are read back from `icon.ico` itself.
- A local `npm run tauri build` (or dev run) on Windows: the window's title bar and taskbar show the new icon.
- rc.2, an install-and-look only, because nothing else changed since rc.1:
  - Windows: installer, Start menu, taskbar, title bar.
  - Mac, by the owner: the Dock, Finder and Launchpad, and whether macOS 26 shows the grey tile.
  - The results are added to `docs/release-checks.md` under v1.1.0-rc.2.

## Left to the builder

- Whether `source.svg` keeps its current name (yes, unless something breaks) and the exact code of the script.
- The plate path comes from the canvas: a superellipse (n = 5) resampled to 96 points and smoothed into curves.

## Order and permissions

Commit the drawings, generated icons, script, this doc and `docs/release-checks.md` on `release-1.1.0`. Push, tag v1.1.0-rc.2, and run the install-and-look. Ask the owner before each commit, push and tag.
