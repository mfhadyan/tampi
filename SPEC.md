# Tampi — Build Spec

> *Tampi* (Indonesian): winnowing rice on a woven tray to separate grain from husk.
> **Tampi winnows near-duplicate images out of ML datasets. Offline.**

This document is the source of truth for building Tampi. Work milestone by milestone (see §11), keep the app runnable at every milestone, and benchmark against the targets in §8.

**Non-negotiable rule: Tampi never hard-deletes a file.** It only moves files to a folder or to the system Trash/Recycle Bin.

---

## 1. Problem

ML image datasets (first use case: plant leaf disease photos organized in class folders) contain near-identical shots: the camera moved ~1 cm, or the shutter was pressed twice, producing several consecutive files of the same object. These inflate the dataset and leak between train/val/test splits. Tampi finds them, groups them, suggests which image to keep, and moves the rest aside — after review, or automatically.

## 2. Goals / Non-goals

**Goals (v1)**
- Detect exact and near-duplicate images within a dataset folder, per class subfolder.
- Fully offline after install. No network calls at runtime.
- Fast on modest hardware; a low-impact background mode for weak machines.
- Simple review UI: minimal wording, clear CTAs.
- Safe actions: move to `_duplicates/` (default) or system Trash, with a CSV log and undo.
- Calibrated thresholds with reported precision/recall (portfolio-quality README).

**Non-goals (v1)**
- General photo-library management (later use case).
- HEIC / RAW formats.
- GPU acceleration.
- Datasets above ~50k images (no ANN index yet).
- Editing annotations / label files.

## 3. Platforms & hardware

| | Requirement |
|---|---|
| OS | Windows 10/11 (x64), macOS 12+ (Apple Silicon and Intel) |
| Weakest target | 4 GB RAM, dual-core CPU, no GPU |
| Typical run | ~1,000 images, organized in class subfolders |

## 4. Tech stack

| Layer | Choice |
|---|---|
| App shell | **Tauri 2** |
| Core | **Rust** library crate `tampi-core` (UI-independent, unit-tested) |
| Parallelism | `rayon` |
| Inference | `ort` (ONNX Runtime, CPU execution provider) |
| Model | **DINOv3 ViT-S/16** (`facebook/dinov3-vits16-pretrain-lvd1689m`), exported to ONNX |
| Decoding | `image` crate; evaluate `zune-jpeg` / turbojpeg bindings for faster JPEG decode in M4 |
| Hashing | `image_hasher` (64-bit PHash: DCT, median) |
| EXIF | `kamadak-exif` |
| Cache | SQLite via `rusqlite` |
| Trash | `trash` crate |
| Process priority | `thread-priority` (or OS APIs) |
| Frontend | Svelte + TypeScript (Vite) |
| CI / releases | GitHub Actions + `tauri-action` |

## 5. Repository layout

```
tampi/
├── crates/
│   └── tampi-core/          # scan, encode, cache, compare, group, keeper, actions
│       └── src/bin/tampi-bench.rs   # CLI: run, benchmark, calibrate
├── src-tauri/               # Tauri app (tampi-app): commands, events, packaging
├── ui/                      # Svelte frontend
├── scripts/
│   └── export_onnx.py       # DINOv3 → ONNX export + numeric validation
├── models/                  # gitignored; ONNX weights live here locally
├── calibration/
│   ├── images/              # gitignored; real images supplied by the owner (see §9)
│   └── pairs.csv            # labeled pairs (see §9)
├── fixtures/                # small committed test images + generated near-duplicates
├── docs/                    # screenshots, benchmark results
├── LICENSE                  # MIT (code)
├── LICENSE-DINOv3           # copy of model license (ships with model)
└── README.md
```

## 6. Pipeline

### 6.1 Scan
- User picks a **root folder**. Each immediate subfolder = a **class**. Images directly in the root form a `(root)` class.
- Recurse within each class folder.
- Supported: `.jpg .jpeg .png .webp` (case-insensitive). Count and report skipped files.
- Always ignore `_duplicates/` and `.tampi/`.

### 6.2 Cache
- Location: never inside a dataset. The app uses `cache.db` in its local app data folder; `tampi-bench run --cache <FILE>` takes any path outside the dataset root. See docs/superpowers/specs/2026-12-11-scan-speed-design.md.
- Key: absolute path. A row is a hit only if file size, mtime (ns) and the features ID (`<model ID>+features-v<N>`) also match; otherwise that file alone is re-read and the row replaced.
- Stored per image: width, height, sharpness, PHash (u64), timestamp and its source, embedding (384 × f32, L2-normalized). Skipped files are not stored.
- A damaged or older-schema file is replaced; a cache that cannot be opened or written never stops a scan. Rows for files gone from the scanned root are pruned after each completed scan.
- Thumbnails (256 px longest side, JPEG) in `<root>/.tampi/thumbs/`, generated lazily for review.

### 6.3 Encode (one decode per image)
1. Decode once. Never hold more full-resolution decodes in memory than worker threads.
2. **Embedding:** resize the whole image to 160×160 (see docs/superpowers/specs/2026-12-11-scan-speed-design.md; no crop — crops can hide the shifted region), RGB, ImageNet mean/std normalization, run DINOv3 ViT-S/16. Use the **CLS token** (index 0 of `last_hidden_state`, equal to `pooler_output`), then L2-normalize.
   - If patch-token pooling is ever added: tokens 1–4 are **register tokens** and must be skipped.
3. **PHash:** 64-bit perceptual hash on grayscale (DCT of the shrunk image, low frequencies against their median). It replaced dHash in features v2; see docs/benchmarks.md.
4. **Sharpness:** variance of Laplacian on a 512 px-longest-side grayscale copy.
5. **Timestamp:** EXIF `DateTimeOriginal`, falling back to file mtime.
6. Batch inference: batch size per mode (§7). The model must accept dynamic batch.

### 6.4 Compare
- Default scope: **within each selected class**. Opt-in toggle: **cross-class** (flags possible label errors / split leakage; shown with a distinct badge).
- Brute-force cosine similarity via blocked matrix multiply on normalized embeddings (1k images ≈ 500k pairs; trivial).
- A pair is a **duplicate candidate** if:
  - `cosine ≥ T_embed`, **or**
  - `PHash Hamming distance ≤ T_hash` (catches exact/re-encoded copies, and many small shifts, crops and rotations, cheaply). The calibrated presets use `T_hash = 8`.
- Defaults are placeholders until calibration (§9): `T_embed = 0.92`, `T_hash = 4`.
- UI sensitivity presets map to thresholds: **Strict / Balanced (default) / Loose**, plus an "Advanced" numeric field.

### 6.5 Group
- Union-find over candidate pairs → groups of size ≥ 2.
- Single-linkage can chain (A≈B, B≈C, A≉C). Mitigation: after keeper selection, show each member's similarity **to the keeper**; members below `T_embed` vs keeper are **not pre-selected** for removal and get a "check" marker.

### 6.6 Keeper selection
Selectable rule (default first):
1. **Highest resolution** (w × h), tiebreak sharpness
2. **Sharpest**
3. **Earliest** timestamp
4. **Largest** file size

Final tiebreak: filename sort order. User can override per group.

### 6.7 Actions
- **Move** (default): to `<root>/_duplicates/<class>/<filename>` or a user-chosen folder, preserving class structure. On name collision, append `_1`, `_2`, ….
- **Trash**: system Recycle Bin / Trash via `trash` crate.
- Every action writes `<root>/.tampi/log-<YYYYMMDD-HHMMSS>.csv` with: `original_path, new_path, method, group_id, keeper_path, similarity, rule`.
- **Undo last action** for Move (moves files back using the log). For Trash, show: "Restore from Recycle Bin/Trash" (cross-platform programmatic restore is not reliable).
- **Clean without review**: applies all suggestions directly. Same Move/Trash + log + undo; still never hard-deletes.
- Cache rows of moved files are pruned on the next scan (see docs/superpowers/specs/2026-12-11-scan-speed-design.md).

## 7. Performance modes

| | Fast (default) | Light | Background |
|---|---|---|---|
| Worker threads (rayon) | all logical cores | half the logical cores | 1 |
| ORT intra-op threads | all logical cores | half the logical cores | 1 |
| Batch size | 8 | 8 | 1 |
| Process priority | normal | normal | below normal (Windows) / `nice` (macOS) |
| Pause / Resume / Cancel | yes | yes | yes |
| Resume after app restart | yes (from cache) | yes (from cache) | yes (from cache) |

Progress events stream to the UI: images done / total, current phase, ETA.

## 8. Targets (verify with `tampi-bench`, record in `docs/benchmarks.md`)

| Metric | Target |
|---|---|
| 1k images, cold, Fast mode, M1 | ≤ 60 s |
| 1k images, warm cache, any machine | ≤ 3 s |
| Peak RAM, Fast mode | ≤ 400 MB |
| Peak RAM, Background mode | ≤ 250 MB |
| App idle RAM | ≤ 150 MB |
| Precision on calibration set (Balanced) | ≥ 0.95 |

Also record: 1k images on the weakest available Windows machine, both modes.

## 9. Test data, calibration & evaluation

Two data sources, used for different purposes:

### 9.1 Synthetic fixtures (for tests and CI — no owner data needed)
- `tampi-bench synth <input_dir> <output_dir>` generates near-duplicates from any image: translation 1–5 %, crop 2–8 %, JPEG re-encode (quality 70–95), brightness ±10 %, rotation ±3°, plus exact copies.
- Commit only a handful of small, freely licensed source images to `fixtures/`; generate variants at test time.
- Used for unit/integration tests and CI: every generated variant must be grouped with its source.
- Limitation: synthetic data cannot produce **hard negatives**, so it is **not** used to choose thresholds.

### 9.2 Real calibration set (for thresholds — supplied by the owner)
- The owner places real dataset images in `calibration/images/` (gitignored, never committed) and fills `calibration/pairs.csv`: `path_a, path_b, label` where label ∈ {`dup`, `not_dup`}, paths relative to `calibration/images/`.
  - ~30 true duplicate pairs (consecutive shots of the same object).
  - ~30 hard negatives: **same class, different object, similar background**. This is the main false-positive risk because DINO features are strongly semantic.
- **If `calibration/images/` or `pairs.csv` is missing, stop and ask the owner. Never invent labels or substitute other images for threshold selection.**
- `tampi-bench calibrate` sweeps `T_embed` and `T_hash`, prints precision / recall / F1, and proposes Strict / Balanced / Loose presets. **Balanced is chosen for precision ≥ 0.95** (a wrongly removed image costs more than a missed duplicate).
- `tampi-bench compare-imagededup`: run imagededup (PHash and CNN) on the same set; report accuracy and wall time vs Tampi for the README.
- If hard negatives fail at acceptable recall, implement the **patch-token verification stage** (later milestone): for candidate pairs only, compare spatially aligned patch tokens (shift-tolerant), skipping register tokens.

## 10. UI / UX

**Principles:** minimal words, one primary CTA per screen, labels ≤ 3 words, no emojis, no marketing copy, follows system light/dark theme, keyboard-friendly. Fast to scan with the eye: images large, chrome small.

### Screens
1. **Home** — primary CTA `Open folder`. List of recent folders.
2. **Setup**
   - Class checklist with image counts (all selected by default; `Select all` / `None`).
   - Sensitivity: `Strict · Balanced · Loose`
   - Keep: `Highest resolution ▾`
   - Mode: `Fast · Light · Background`
   - Toggle: `Cross-class check` (off)
   - Move to: `_duplicates ▾` (or `Trash`, or choose folder)
   - Primary CTA: `Scan`
3. **Scanning** — progress bar, `412 / 1,000`, ETA. Buttons: `Pause`, `Cancel`.
4. **Review**
   - Left: group list, grouped by class, with count badge. Cross-class groups marked.
   - Main: images of the current group in a grid. Keeper has a `Keep` badge. Each other image shows similarity % to keeper and resolution; checkbox = will be moved.
   - Click image to make it keeper. Click to open large preview (side-by-side with keeper).
   - Keyboard: `←/→` prev/next group · `K` set keeper · `N` not a duplicate (dismiss group) · `Space` toggle selection · `Enter` confirm.
   - Footer CTA: `Move 37 files` (or `Trash 37 files`). Secondary: `Clean all` (= apply all suggestions).
5. **Done** — `37 files moved`. Buttons: `Undo`, `Open folder`, `New scan`.

Empty state: `No duplicates found.` + `New scan`.

## 11. Milestones

| # | Deliverable | Done when |
|---|---|---|
| M0 | `scripts/export_onnx.py` + `tampi-core` scan → encode → compare → groups, as `tampi-bench run` (JSON output) | ONNX output matches PyTorch (cosine ≥ 0.9999 on 10 images); runs on a 1k-image folder |
| M1 | Calibration harness + imagededup comparison | Presets chosen; results in `docs/benchmarks.md` |
| M2 | Tauri shell: Home, Setup, Scanning with progress events | Scan runs from the UI, cancellable |
| M3 | Review screen, keeper logic, Move/Trash, CSV log, Undo, Clean all | End-to-end cleanup works; undo restores files |
| M4 | Cache, Background mode, pause/resume, decode/perf tuning | §8 targets met or gaps documented |
| M5 | Packaging: Windows (NSIS/MSI) and macOS (DMG, arm64 + x64) via GitHub Actions; README with GIF, benchmarks, license section | Installers build in CI and run offline on a clean machine |
| Later | Patch-token verification, INT8 model (adopt only if F1 drops ≤ 1 pt), HEIC, general-photo mode, ANN index for large sets | — |

## 12. Model & licensing

- Weights are under the **DINOv3 License** (not MIT/Apache); the Hugging Face repo is gated and requires accepting Meta's terms.
- **Never commit weights.** `models/` is gitignored. Developers export locally with `scripts/export_onnx.py`.
- Release installers bundle the ONNX model **with `LICENSE-DINOv3` alongside it**. The app's About screen and README state: code is MIT; the bundled model is under the DINOv3 License.
- **Owner action before first public release:** read the DINOv3 License redistribution terms and confirm bundling is permitted as described. If unsure, ship without the model and add an `Import model` flow on first launch.

## 13. Acceptance criteria (v1)

- [ ] Groups every synthetic variant with its source image (§9.1), in CI.
- [ ] Precision ≥ 0.95 on the real calibration set at Balanced (§9.2); recall reported.
- [ ] No owner dataset images are committed to the repo.
- [ ] No code path deletes a file permanently (grep check in CI: no `remove_file` outside tests/cache).
- [ ] Every action produces a CSV log; Undo restores moved files exactly.
- [ ] Works fully offline (verified with network disabled).
- [ ] Runs on a 4 GB RAM machine in Background mode without swapping heavily.
- [ ] Installs and runs on Windows and macOS from CI-built artifacts.

## 14. Known release notes

- Unsigned builds trigger macOS Gatekeeper and Windows SmartScreen warnings. Document the "open anyway" steps in the README; signing/notarization is out of scope for v1.
- Windows needs WebView2; the Tauri installer handles it.
