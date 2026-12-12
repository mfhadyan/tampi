# Faster scans: a smaller model input, scaled decoding and a cache

Date: 2026-12-11, camera numbers added 2026-12-12. Status: approved by the owner on 2026-12-12.

## Why

Tampi's next user is a photographer clearing duplicate shots out of a big folder (owner, 2026-12-11). They should feel energy, not a chore, and that starts with not waiting. Today a first scan of the owner's 9,769-photo rice dataset takes about 11 minutes on the Windows laptop. **Scan again** after moving files takes just as long, because nothing is kept between scans.

The owner asked for the first scan to be at least 4× faster, more if possible. This is the first of two pieces of work. The UI/UX redesign comes after it and builds on it: a quick Scan again is what makes a second review pass feel light.

## Where the time goes today

Measured on W1 (i7-6700HQ, 4 cores / 8 threads, 16 GB, Windows 10). The numbers are under Evidence.

- **The model** (DINOv3 ViT-S/16 at 224 × 224 px) sets the pace on photos of about 1 MP, like the rice set.
- **Decoding** sets the pace on camera photos. Every JPEG is decoded at full size, then shrunk to 512 px. On the camera test set a full scan costs 137 to 232 ms per photo, and the smaller model input barely changes that.
- **Nothing is kept.** Every scan, Scan again included, decodes and encodes every photo.
- **Thread split is not the problem.** Giving decoding and the model fewer threads each changed a full scan by under 5%.

## Goals

All goals are measured on W1, in Fast mode, with `tampi-bench run`, on a quiet machine (no other heavy process running).

1. **First scan of about 1 MP photos:** the 1,326-photo Blast folder goes from 91 s to **57 s or less**. That is what the input-size change alone measured. With scaled decoding the target is **50 s or less** (1.8×).
2. **First scan of camera photos (12 MP or more):** **at least 4× faster** than today, on each folder of the camera test set (below). Today: `series` 23.3 s, `vision` 28.7 s, `native24` 30.2 s, so the targets are 5.8 s, 7.2 s and 7.6 s. If §1 and §3 together fall short, the numbers are recorded and the owner decides at review. A miss here doesn't block the rest. The decoding probe under Evidence suggests 4× is within reach on phone-sized files and unlikely on `series` and `native24`, whose large files stay slow to decode at any scale.
3. **Scan again with nothing changed:** 1,000 photos in **3 s or less** (SPEC §8 warm target).
4. **Duplicates caught stay the same.** At Balanced, the new setup catches at least 90 of the 105 labelled duplicates with no more than 4 of the 39 labelled false matches. Today it catches 90 with 3 false matches. It also passes the disagreement check in Design §2. This is checked with `tampi-bench calibrate` on the final pipeline, at the Balanced point it picks then, not at the spike's 0.955. It is not a CI check, because the labelled images are not in the repo. On a miss, drop scaled decoding first if it caused the miss, otherwise go back to 224 px.
5. **Memory:** Fast-mode peak at most 400 MB on 12 MP photos (SPEC §8). Today it fails: 867 MB on `series`, 840 MB on `vision` and 1,297 to 1,475 MB on the 24 MP `native24` (811 MB in M0).

## Non-goals

- **Hardware accelerators** (OpenVINO, Core ML, GPU). This is approach B, kept for later. SPEC §2 keeps GPU out of v1.
- **An 8-bit model.** Measured: 1.2× faster at 224 px. At 160 px it missed 3 more of the 105 labelled duplicates. Its speed also depends on the processor, and a model that behaves the same on Windows and the Mac matters more.
- **Inputs smaller than 160 px.** At 128 px recall became erratic. Full precision lost 10 duplicates; 8-bit gained some but also added false matches.
- **Changing the fingerprint rule.** T_hash stays 4 (owner decision, M1).
- **RAW and HEIC files, RAW+JPEG pairs, and photographer-facing wording.** These belong to the UI/UX work that comes next.
- **Background mode changes** (process priority, strictly one core). Still SPEC M4.
- **Thumbnail files.** Review still shows the originals.

## Anti-goals

The work fails, even if scans get faster, if:

- it misses duplicates today's model catches, beyond what Goal 4 allows;
- anything is written inside the dataset folder (the cache lives in the app's data folder);
- a stale cache entry is used for a file that changed: a photo edited in place must be read again;
- a model with the wrong input size or the wrong calibration loads without an error;
- the window freezes, or a cancelled scan leaves the cache unreadable.

## Approaches

- **A: tune what's there and add a cache.** Chosen by the owner on 2026-12-11. Measured alone, it gave about 1.3× on a first scan of 1 MP photos, short of 4×.
- **C, light, gated: a smaller model input.** Same model, re-exported at a smaller input size. The owner chose to try it on 2026-12-11 ("Try smaller input, gated"), judged on recall: duplicates caught at Balanced ("judge them on recall then"). 160 px kept recall and cut a full scan of 1 MP photos from 91 s to 57 s, so it is in (on camera photos it barely helps; decoding sets the pace there), subject to the disagreement check in Design §2. Whether 160 px passes depended on the measurements, not on any decision.
- **B: hardware accelerators** (OpenVINO on Intel, Core ML on Apple). Could go further, especially on the M1. But it adds 100 MB or more of runtime, may group slightly differently per machine, and is a SPEC non-goal. Kept for later.

## Evidence (throwaway spike, 2026-12-11)

Model-only speed: random input, batch 8, 8 threads, best of 3 rounds, ms per photo.

| Input | Full precision | 8-bit |
|---|---|---|
| 224 px (today) | 53.6 | 43.9 |
| 192 px | 37.4 | 30.0 |
| 160 px | 25.7 | 19.5 |
| 128 px | 15.9 | 11.6 |

Every re-export matched PyTorch at that size: minimum cosine 1.000000 on the 44 fixtures.

Labelled pairs: 105 duplicates and 39 not. These are the duplicates caught at each size's own Balanced point (precision of at least 0.95, highest recall). Each model's Balanced point comes out of its own calibration run.

| Input | Balanced T_embed | Duplicates caught | False matches | Full scan, 1,326 Blast photos | Peak memory |
|---|---|---|---|---|---|
| 224 px (today) | 0.970 | 90 | 3 | 91.1 s | 319 MB |
| 224 px, 8-bit | 0.960 | 90 | 3 | not run | |
| 192 px, 8-bit | 0.955 | 90 | 4 | 58.8 s | 244 MB |
| **160 px** | **0.955** | **90** | **4** | **57.1 s** | **280 MB** |
| 160 px, 8-bit | 0.950 | 87 | 4 | 45.0 s | 218 MB |
| 128 px | 0.955 | 80 | 3 | not run | |

The whole trade-off curve agrees with that table. These are duplicates caught when at most k false matches are allowed:

| k | 0 | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|---|
| 224 px (today) | 73 | 73 | 73 | 90 | 90 | 90 | 93 |
| 160 px | 79 | 79 | 79 | 85 | 90 | 90 | 93 |
| 160 px, 8-bit | 78 | 82 | 83 | 83 | 87 | 87 | 87 |

Two findings bear on the design.

- **The new model flags more photos in a real folder.** On Blast, today's model grouped 504 photos into 112 groups. The 160 px model grouped 598 into 134. The labelled pairs can't say whether the extra photos are real duplicates, so Design §2 checks it.
- **The 100 look-alike labels can't compare models.** They were sampled from pairs today's model scored just above its own threshold, so today's model catches all 97 duplicates by construction. Any other model loses a quarter of them to threshold noise. Even the 224 px 8-bit model, which equals today's on the labelled pairs, catches only 74; 160 px catches 69.

Decoding: Pillow on 11 phone photos at 3013 × 4136 px. Full decode plus shrink took 170 ms per photo; decoding at 1/4 scale inside the decoder, then shrinking, took 77 ms (2.2×). Rust decoding was not measured.

### Camera photos (2026-12-12)

The camera test set (below), scanned in Fast mode at each model's Balanced point. Two runs each, files already in the OS cache; times are the mean.

| Folder | Photos | Today (224 px) | 160 px | Peak memory, today / 160 px |
|---|---|---|---|---|
| `series` | 130 | 23.3 s (179 ms per photo) | 23.7 s | 867 / 871 MB |
| `vision` | 210 | 28.7 s (137 ms per photo) | 25.7 s | 840 / 780 MB |
| `native24` | 130 | 30.2 s (232 ms per photo) | not run | 1,297 to 1,475 MB / not run |

Decoding alone, Pillow (libjpeg-turbo), one thread, 30 photos per folder, decode then shrink to 512 px. "Scaled" uses the §3 rule: the smallest decoder scale whose long side stays at least 512 px.

| Folder | Average file | Full decode | Scaled decode | Gain |
|---|---|---|---|---|
| `series` | 15.6 MB | 460 ms | 205 ms | 2.2× |
| `vision` | 4.5 MB | 304 ms | 76 ms | 4.0× |
| `native24` | 14.4 MB | 827 ms | 449 ms | 1.8× |

Three findings bear on the design.

- **On camera photos the model is not the bottleneck.** 160 px saves nothing on `series` and 10% on `vision`. Scaled decoding (§3) is what moves Goal 2.
- **Memory already fails today.** The 12 to 21 MP folders peak at about twice Goal 5's 400 MB, the 24 MP folder at more than three times. Full-size bitmaps in flight are the likely cause; scaled decoding shrinks them 16 to 64 times. The builder confirms the cause before relying on that.
- **Very large files stay slow.** Reading the compressed data costs the same at any scale, so `series` and `native24` (about 0.6 to 1 byte per pixel) gain only 2.2× and 1.8× in this probe. Phone JPEGs are smaller per pixel and gain more. The Rust pipeline also spends time shrinking the full-size bitmap, which scaled decoding removes too, so its end-to-end gain has to be measured, not read off this probe.

### Camera test set

Downloaded 2026-12-12 to `D:/tampi-check/camera` on W1, outside the repo and never committed. Each subfolder is a class for `tampi-bench run --class`.

- **`series`:** 130 photos, 12.1 to 17.9 MP, from 17 shoots by one photographer on Wikimedia Commons (Agnes Monkelbaan), CC BY-SA. Consecutive frames from the same walk, so it holds real near-duplicates. Very high JPEG quality: the hardest case for decoding.
- **`vision`:** 210 phone photos, 12.9 to 20.7 MP: the first 30 outdoor photos from each of the 7 phones in the VISION dataset that shoot at 12.9 MP or more (Shullani et al. 2017, doi:10.1186/s13635-017-0067-2, CC BY-SA 4.0).
- **`native24`:** 130 camera photos at 6000 × 4000 (24 MP) from Commons, at most 10 per uploader, CC BY-SA and similar free licences. 23 are camera JPEGs with an embedded preview picture (MPO), as Nikon and Sony bodies write them. Few near-duplicates: it measures speed and memory, not grouping.
- **Credits:** `credits.csv` (Commons) and `credits-vision.csv` in the folder root, one row per photo with author, licence and source.
- The download scripts were throwaway and are not in the repo.

Earlier A-only runs ran while another program was using about 1.7 cores. Their ratios held (8-bit: 1.35×; thread splits within 5%), but their absolute times are high. The table above was run on a quiet machine.

## The design

### 1. Model input: 160 px

- `scripts/export_onnx.py` exports at 160 × 160. The new model ID is `dinov3-vits16-cls-160-v1`, written to the same `tampi_model_id` metadata key. The file path stays `models/dinov3-vits16.onnx`, so the app, the CLI, CI and the docs keep working.
- `preprocess.rs`: `INPUT_SIZE` becomes 160 and `TENSOR_LEN` is derived from it. The squash-to-square rule is unchanged.
- **The loaded model must match.** Loading a model whose `tampi_model_id` is not `MODEL_ID` fails with the existing re-export message. Today nothing checks this, and an old 224 px file would fail later with an unclear shape error. *Builder's call:* check in `OnnxEncoder::new`.
- The reference embeddings (`fixtures/reference_embeddings.json`) are regenerated by the export script at 160 px. The parity test keeps its thresholds.
- CI re-exports by itself: the model cache key hashes `scripts/export_onnx.py`.
- SPEC §6.3 changes "224×224" to "160×160", with a pointer to this doc.
- **Staging:** §1 lands on the work branch first. If the disagreement check (§2) fails, it is reverted on that branch before merge, so main never carries a 160 px model that failed.

### 2. Calibration and the disagreement check

- After §1 and §3 land, run `tampi-bench calibrate` and record the presets it picks in `presets.rs` under the new model ID. The spike's 160 px presets were Strict 0.970, Balanced 0.955 and Loose 0.935, all with T_hash 4. Scaled decoding changes the inputs slightly, so the final numbers come from the final pipeline.
- **The disagreement check**, before merge. Scan the rice dataset at Balanced with today's model and with the new one. Sample 30 pairs only today's model flags and 30 only the new one flags, then build a labelling page with the existing label-page template, the same way `scripts/lookalike_sample.py` does. The owner labels them, about 10 minutes.
  - **Passes** if the new model's extra flags are real duplicates at least as often as today's extra flags are.
  - **If it fails,** keep 224 px and ship the rest of this design.
- Both label files are kept in `calibration/` beside the earlier rounds, and the result goes in `docs/benchmarks.md`.

### 3. Scaled JPEG decoding

- JPEGs are decoded at the smallest scale the decoder offers (1/8, 1/4 or 1/2) whose long side is still at least 512 px. The existing Triangle resize then brings them to 512. A JPEG already under 1,024 px on its long side decodes at full size as today. PNG and WebP are unchanged.
- EXIF orientation, the truncated-JPEG check (`jpeg_is_complete`) and the white flattening stay as they are. If the scaled decode fails on a file, fall back to the full decode before reporting the file as unreadable.
- **This is the main lever for photographers.** It is what moves Goal 2 and most likely Goal 5 (see the camera findings).
- **Kept only if it pays.** It must decode 12 MP photos at least 1.5× faster in Rust and still pass Goal 4. Otherwise drop it and record the numbers.
- *Builder's call:* the decoder library. Candidates are `jpeg-decoder` (pure Rust, has a `scale` call, no build tools) and `turbojpeg` (libjpeg-turbo; fastest, but its build needs CMake and NASM on both Windows and macOS). Prefer the pure-Rust one unless it misses the 1.5× bar.

### 4. Cache

- **Where:** one SQLite file, `cache.db`, in the app's local data folder (Tauri's `app_local_data_dir()`). For tampi-bench, a `--cache <file>` flag on `run` only, off by default so benchmarks stay cold. `plan`, `apply` and `undo` read a run report and never scan, so they need no cache. Nothing is written in the dataset folder. This overrides SPEC §6.2's `<root>/.tampi/cache.db`, as the desktop UI design already decided. SPEC §4 already names `rusqlite`. *Builder's call:* use the bundled SQLite build so there is no system dependency.
- **Key:** absolute path, file size, modified time (to the nanosecond the OS gives), and a features ID. The features ID covers the model ID plus a version for decoding and preprocessing, bumped whenever either changes. If any part differs, the photo is read again and its row replaced.
- **Stored per photo:** everything grouping and review need from `Analyzed` and the embedding. That is width, height, sharpness, dHash, timestamp and its source, and the 384-value embedding as a blob. No pixels.
- **In the pipeline:** a cache lookup comes before decoding. A hit skips decoding and the model, and counts as done in the progress bar.
- **Writing:** rows are written one transaction per model batch, with SQLite's write-ahead log on. A cancelled or crashed scan keeps what it finished, and the file stays readable.
- **If the cache can't be opened or is damaged,** the scan runs without it and the cache file is recreated. It is Tampi's own file, so replacing it is allowed: SPEC's no-delete rule already exempts the cache.
- **Pruning:** after a completed scan of a folder, drop the rows under that folder for files no longer there. Rows for other folders are left alone. A cancelled scan prunes nothing.
- **Moved files need no extra step.** Moves go to the duplicates folder, which scans skip. Their old rows are pruned by the next completed scan. An undo moves files back with their modified time kept, so they hit the cache again. This replaces SPEC §6.7's "invalidate cache entries for moved files".
- **Does not wait on the decoder.** A change to decoding or preprocessing bumps the features ID, and old rows simply miss. So the cache can land before or after §3.
- **Known limit, accepted:** a file whose content changes while its size and modified time stay the same is not re-read. This is the SPEC §6.2 rule.
- SPEC §6.2 is updated to this design.

### 5. Threads

No change: the spike measured no gain. After §1 and §3, measure once more with decode workers and model threads at 8/8, 4/4 and 8/4. Change the default only if one wins by 10% or more.

### 6. Recording

`docs/benchmarks.md` gets a before-and-after table for Goals 1 to 5, using the commands from M0, and the calibration and disagreement results. Peak memory is read from `tampi-bench run`'s summary line.

## Order of work

0. Today's time and peak memory: done (Evidence). Re-measure only if the builder works on another machine.
1. 160 px model with the model-ID check (§1).
2. Scaled decoding (§3), with its 1.5× check. *Builder's call:* it may come first, since it matters most for camera photos.
3. Calibration and the disagreement check (§2). This needs the owner.
4. Cache (§4).
5. Thread re-check and recording (§5, §6).

*Builder's call:* the cache (step 4) doesn't depend on steps 1 to 3 and may come earlier.

## Owner-only steps

- Label the 60 disagreement pairs (§2).
- On the M1: re-export the model (`hf auth login`, then the export command in `docs/app.md`) or copy the new `.onnx` file across. Then time one 1,000-photo scan for SPEC §8's 60 s target, and run the 4 manual checks still open from M2. Recall is not re-checked there: it is the same full-precision model, and CI runs the parity test on macOS.

## Left to the builder

The decoder library, the cache schema and SQL, how the model-ID check reports, the exact sampling script for the disagreement check, and tests. Each new piece of logic gets at least one test. The cache needs tests for a hit, a changed file, a damaged file, and a cancel part-way through a scan.
