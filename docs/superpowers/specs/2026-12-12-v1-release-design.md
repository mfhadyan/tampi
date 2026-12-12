# Tampi v1 release: design

Date: 2026-12-12. Status: draft for the owner's review.
Covers SPEC §11 M5, §12 and §13. Earlier designs: `2026-11-30-desktop-ui-design.md`, `2026-12-11-scan-speed-design.md`.

## Intent

Finish Tampi v1 as SPEC describes it and publish it. That means a public repository, installers anyone can download and run offline, and a README a stranger can follow. The owner wants one finished, measured tool before starting anything new; the photographer app is parked until then. SPEC §2 asks for a "portfolio-quality README", so honesty about results matters as much as polish.

## Goals

1. A version tag makes GitHub Actions build two installers: Windows x64 (NSIS `.exe`) and macOS on Apple chips (arm64 DMG). Each carries the model and its license. The installed app scans with no setup and no network.
2. The installers land on a **draft** GitHub release. The owner publishes it.
3. The four manual checks in `docs/app.md` pass on Windows (done by Claude on the installed build) and on macOS (done by the owner during the Mac run).
4. The Mac run is done: the WKWebView column of `docs/ui-evidence.md` is filled in, and the installed DMG runs on the owner's M1.
5. `README.md` exists. It covers what Tampi does, install, use, how well it works, how it works, build from source, licenses and credits.
6. The repository goes public after the owner's three yeses (see "Going public").

## Non-goals

- Code signing and notarization. SPEC §14 rules them out for v1; the README documents the "open anyway" steps.
- The Review redesign (burst group view, review rhythm) and the photographer app. Both are parked; README screenshots show today's screens.
- Intel Macs (owner, 2026-12-12). SPEC M5 lists an x64 DMG; v1 ships arm64 only. Intel Mac users can build from source.
- Linux builds, Windows ARM64, auto-update, MSI. NSIS only, because it installs per user without admin rights (Claude's call).

## Anti-goals

- An installed app that can't find its model, or that reaches the network at runtime.
- Shipping a model other than the file the presets were calibrated and benchmarked on.
- Anything public before the owner says yes.
- A README that reads like marketing: no emoji, no superlatives, no "blazing fast". The owner asked for a README written the way a person writes.
- Overstating results. Missed goals and the ignored §9.1 test are stated plainly.

## Constraints

- **SPEC §12:** never commit weights. `LICENSE-DINOv3` ships beside the model. The app's About screen and the README state that the code is MIT and the bundled model is under the DINOv3 License.
- **DINOv3 License** (Meta, last updated 2025-08-19), from `facebookresearch/dinov3/LICENSE.md`:
  - Redistributing weights and derivatives is allowed with a copy of the license (§1.b.i).
  - The converted model stays under that license.
  - Users may not use it for military, warfare, nuclear, espionage or weapons purposes (§1.b.v); this is passed on.
  - Distributing counts as accepting the terms, including indemnifying Meta (§5.b).
  - No attribution text or registration is required.
- **SPEC:** no network calls at runtime (§2), and never hard-delete (§0).
- **The owner's working rules:**
  - Every UI change is proven by measurement, using the existing evidence checks.
  - Ask before pushing.
  - Never commit on main.
  - Name every irreversible step before it happens.
- **Platform facts:**
  - On Windows the app needs `DirectML.dll` (from ONNX Runtime's prebuilt binaries) beside the exe.
  - macOS 12 or later (WKWebView).
  - The model is `models/dinov3-vits16.onnx`, 86.7 MB, model ID `dinov3-vits16-cls-160-v1`, gitignored.
- **Today's code:**
  - `src-tauri/src/model.rs` resolves the model to the workspace's `models/` folder at compile time, so an installed app can't find it.
  - `tauri.conf.json` has `bundle.active: false`.
  - There is no release workflow.
  - The CI test job already exports a model with the `HF_TOKEN` secret, cached per OS, for the model-backed tests. That stays as it is.

## Approaches: how the installers get the model

1. **Model as a release file.**
   - The calibrated model is uploaded once to a GitHub release, and every build downloads it.
   - Every installer carries the exact file the presets were tuned and benchmarked on, byte for byte on every platform, and builds don't depend on Hugging Face access.
   - The cost is one manual upload, and the model is public as soon as the repository is.
2. **Export in CI.**
   - Every build exports the model from Hugging Face.
   - It is reproducible from source. The token is already stored, and the test job already does a cached export, so the cost is lower than first described.
   - But each OS exports its own copy, so the shipped file isn't the one that was calibrated. Builds also break if Meta changes access.
3. **Build by hand.**
   - Windows is built on this laptop and macOS on the owner's Mac, then both are uploaded.
   - There is no workflow to write, but every release needs the owner's Mac. SPEC asks for CI builds.

**Chosen by the owner: 1.** Making users export the model (needs Python) and downloading it on first launch (breaks the no-network rule) were ruled out for all three.

## Design

### The model release

- A GitHub release tagged `model-dinov3-vits16-cls-160-v1`, marked pre-release so that "Latest" keeps pointing at app releases.
- It holds `dinov3-vits16.onnx` (the owner's local, calibrated file) and `LICENSE-DINOv3`.
- Claude uploads it with `gh` after the owner's OK. While the repository is private, only collaborators can see it.
- Before uploading, Claude confirms that the file's embedded model ID is `dinov3-vits16-cls-160-v1` and that it is the file the benchmarks used (86.7 MB, 2026-12-12).
- The workflow downloads the asset with `gh release download` and the workflow's own token. That works whether the repository is private or public. The model release exists before the first tag.
- The file's SHA-256 is committed in the repository, as a line in the workflow or a small checked-in file (builder's choice). The release workflow verifies it and fails the build on a mismatch.
- `LICENSE-DINOv3` (the license text, not weights) is committed at the repository root, as SPEC's layout lists.

### The installed app finds its model

- Lookup order:
  1. the `TAMPI_MODEL` environment variable (unchanged);
  2. the model bundled as a Tauri resource;
  3. the workspace's `models/` folder, in debug builds only.
- `TAMPI_MODEL` stays in release builds (Claude's call). The encoder already refuses a model with a different ID, so a stray variable can't change the README's numbers.
- `LICENSE-DINOv3` is installed next to the model.
- On Windows, `DirectML.dll` is installed next to the exe. It is the copy ONNX Runtime's build already puts in the target folder, the same one the dev build uses, never a separate download.
- If no model is found, Home shows today's "no model" state. Its wording changes from developer instructions to "reinstall Tampi".
- **Builder's call:** the mechanism (Tauri resource paths, how `model_path` gets the resource directory).

### Licenses in the app

- SPEC asks for an About screen. The smallest form: a quiet "Licenses" link on Home opens a dialog.
- The dialog says:
  - Tampi's code is MIT.
  - The bundled model (a converted DINOv3 ViT-S/16) is under the DINOv3 License, with the military, weapons, nuclear and espionage limit in one plain sentence.
  - Both license texts are readable, scrolling inside the dialog.
- It reuses the existing dialog and focus behaviour (`Confirm.svelte` patterns: Esc closes, focus returns).
- It is proven like every other screen: evidence checks for contrast, focus ring and 1024×700, light and dark.
- **Claude's call:** a link on Home rather than a menu, because Tauri menus differ by OS and Home is the only screen everyone sees.

### Version

- The app becomes **1.0.0** in `tauri.conf.json`, `src-tauri/Cargo.toml` and `ui/package.json`. The tag is `v1.0.0`.
- **Claude's call.** The owner calls this release v1, and SPEC §13 is titled "Acceptance criteria (v1)". `tampi-core` keeps its own version.

### The release workflow

- New file `.github/workflows/release.yml`. It runs on a push of tags `v*`, plus a manual run for a dry run.
- **Jobs:** Windows x64 NSIS and macOS arm64 DMG.
- **Permissions:** the workflow has `contents: write` and nothing else. It runs only on tags, which only people with write access can push, and it never sees `HF_TOKEN`.
- **Steps for each job:**
  1. Download the model release and verify the SHA-256.
  2. Build the UI and the app with bundling on.
  3. Attach the installer to a draft release named for the tag.
- The release notes come from a short template. It lists:
  - the installers;
  - the "open anyway" steps;
  - the license line;
  - the known gaps: Goals 2 and 5 missed on camera photos, §9.1 ignored, the 4 GB machine untested, no Intel Mac installer.
- macOS builds are ad-hoc signed (`bundle.macOS.signingIdentity: "-"`, Claude's call) so the arm64 app starts. CI checks the signature with `codesign --verify --deep --strict`, and the owner's Mac run confirms that the app opens.
- **Builder's call:**
  - `tauri-action` or plain steps;
- SPEC §13's no-delete check already exists: `crates/tampi-core/tests/no_hard_delete.rs`, run by CI's `cargo test`. No new step.

### Checking the release (done when)

All of these run on a draft built from the real tag workflow (a dry-run tag such as `v1.0.0-rc.1` first):

1. **The workflow:** two installers attach to the draft, and the model hash check passes.
2. **Windows, on this laptop:**
   - Uninstall any dev build.
   - Install the NSIS build.
   - Move the workspace `models/` folder aside and unset `TAMPI_MODEL`.
   - Watch the app's network connections during the scan and expect none. Turning the network off would also cut Claude's own session, so the Wi-Fi-off check happens on the owner's Mac.
   - Scan a small folder to Review, Move, then Undo.
   - Do the four manual checks in the installed app. Claude drives the screen and the Explorer drag.
3. **macOS, owner on the M1:**
   - Install the arm64 DMG, open it with Open Anyway, and scan offline.
   - Then do the debug-build evidence run from `docs/app.md`, including the four manual checks with Finder.
   - Before that run, `docs/app.md`'s Mac section is fixed: it should check out `main` (the `m2-ui` branch is deleted) and download the model from the model release instead of exporting the old 224 px one.
4. **SPEC §13 status** is written down in the README and the release notes:
   - **Met:** Balanced precision 0.958; no owner dataset images committed; no permanent delete; CSV log and Undo; offline and installs from CI (by checks 2 and 3).
   - **Not met:** §9.1 synthetic variants (the test is ignored by the owner's M1 choice).
   - **Untested:** the 4 GB RAM machine. Background mode peaked at 145 MB on the 1,326-photo Blast scan.

### README

- **Outline:**
  1. one paragraph on what Tampi does and for whom (ML image datasets);
  2. a short animation and screenshots;
  3. install, with the SmartScreen ("More info, Run anyway") and Gatekeeper ("System Settings, Privacy & Security, Open Anyway") steps;
  4. using it, the five screens in a few lines;
  5. how well it works: calibration precision and recall per preset, the rice scan time, the camera folders, and the missed goals;
  6. how it works: hashes plus DINOv3 embeddings, grouping, moving with undo;
  7. building from source;
  8. licenses;
  9. credits: imagededup as the inspiration, DINOv3, the RiceLeafDiseaseBD dataset.
- **Images:** taken from a demo folder made from the owner's CC0 house-plant photos (`fixtures/source/src01` to `src23`) plus generated near-duplicates. This keeps third-party image licenses out of the README. The small-object set (`src24` to `src44`) is skipped because it shows brand packaging.
- **Who makes them:** Claude makes the demo folder and takes the screenshots on this laptop. The SmartScreen and Gatekeeper steps are text only.
- **Numbers:** quoted from `docs/benchmarks.md`, never recomputed in prose.
- **Process:** the text gets a pass with the humanizer skill before the owner reads it.
- **Builder's call:** how the animation is recorded (for example, screenshots stitched with ffmpeg); the wording.

### Going public (last; owner only)

Before the repository is made public, the owner says yes to three things:

1. Their full name and Gmail address on all 110 commits become public. Rewriting history would break PR links, so the history stays as it is.
2. The 44 photos in `fixtures/source` become public under CC0. The brand packaging in `src24` to `src44` stays the property of its owners, as `fixtures/README.md` already says.
3. They accept the DINOv3 License terms by distributing the model.

Then the repository becomes public (the owner, or Claude with `gh` after the owner's yes), and the owner publishes the draft release. **This step is irreversible:** once public, the code, the history and the model can be copied.

### Order of work

1. Commit `LICENSE-DINOv3` and the hash; upload the model release (owner's OK).
2. The bundled-model lookup, the Licenses dialog, the version bump.
3. The release workflow; a dry-run tag to a draft.
4. Windows checks on the installed build.
5. Fix the Mac docs; the owner's Mac run.
6. README with images.
7. The owner's three yeses; go public; publish the release.

## Left to the builder

- The Tauri resource mechanism.
- `tauri-action` or plain steps.
- Where the hash lives.
- The Licenses dialog's layout, within the existing design system.
- How the README animation is recorded.
- The README wording.
