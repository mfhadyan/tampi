# Faster Scans Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make Tampi's first scan faster and its repeat scan near-instant without catching fewer duplicates: a 160 px model input, scaled JPEG decoding, and a feature cache.

**Architecture:** Three independent levers in `tampi-core`. The model input shrinks from 224 to 160 px (new model ID, same file path). JPEGs of 1,024 px or more are decoded at a reduced DCT scale before the existing shrink to 512 px. A SQLite cache keyed by path, size, mtime and a features ID lets a repeat scan skip decoding and the model. Both the CLI (`--cache`) and the desktop app (app data folder) use the cache.

**Tech Stack:** Rust 2024 workspace (`tampi-core`, `src-tauri`), ONNX Runtime via `ort`, `image` 0.25, new `jpeg-decoder` and `rusqlite` (bundled), Python export script run with `uv`.

**Spec:** `docs/superpowers/specs/2026-12-11-scan-speed-design.md` (approved 2026-12-12). Read it first; this plan does not repeat its reasons.

## Global Constraints

- Nothing is written inside a dataset folder. The app's cache lives in Tauri's `app_local_data_dir()`; `tampi-bench run --cache` refuses a path inside the dataset root.
- T_hash stays 4 in every preset.
- Model file path stays `models/dinov3-vits16.onnx`. New model ID: `dinov3-vits16-cls-160-v1`, in ONNX metadata key `tampi_model_id`.
- Input 160 × 160, squash (no crop), Triangle filter, ImageNet mean/std as today.
- Full-precision model only. No 8-bit model, no OpenVINO/Core ML/GPU, no inputs below 160 px.
- Decoder library: `jpeg-decoder`. Use `turbojpeg` only if `jpeg-decoder` misses the 1.5× bar in Task 2 (it needs CMake and NASM on both OSes).
- CI must stay green on `windows-latest` and `macos-latest`. Parity thresholds stay: Rust vs PyTorch cosine ≥ 0.995, batch vs single ≥ 0.99999.
- Datasets, downloaded photos and labelled images are never committed (`calibration/images/` and `calibration/round*/` are gitignored).
- Measurements: W1 (i7-6700HQ), Fast mode, `tampi-bench run`, quiet machine, release build.
- Test sets on W1: rice copy `D:/tampi-check/ds` (9,769 photos, 6 classes, Blast = 1,326); camera set `D:/tampi-check/camera` (`series` 130, `vision` 210, `native24` 130). Reports and spare models go to `D:/tampi-check/reports/` and `D:/tampi-check/models/`, never into the repo.
- Work on branch `scan-speed`. Every commit message ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Never push without the owner's OK.

## Review Focus

1. **A large CMYK or progressive JPEG** must still decode to the right colours at full quality, never be skipped: the scaled path falls back to the full decode. Tests: Task 2, `large_cmyk_jpeg_falls_back_to_full_decode`, `large_progressive_jpeg_decodes_scaled`.
2. **The app and the CLI using one cache file at the same time** must both finish their scans; a locked or failed write only stops caching for that scan. Test: Task 4, `two_handles_on_one_file_both_write`.
3. **A photo replaced by different content under the same name** (a re-export) must be read again because its size or mtime changed. Test: Task 4, `changed_size_mtime_or_features_id_misses`.
4. **A cache left by an older Tampi** (other schema version or features ID) must be replaced or missed silently, never crash or return stale features. Test: Task 4, `old_schema_version_is_replaced`.
5. **Progress with cache hits** must stay monotonic and never exceed the total, with hits counted as done before decoding starts. Test: Task 4, `progress_counts_cache_hits_as_done`.

---

### Task 1: 160 px model input and the model-ID check

**Files:**
- Modify: `scripts/export_onnx.py`, `crates/tampi-core/src/preprocess.rs`, `crates/tampi-core/src/onnx.rs`, `crates/tampi-core/src/presets.rs`, `crates/tampi-core/tests/onnx_parity.rs`, `SPEC.md` (§6.3)
- Regenerate: `fixtures/reference_embeddings.json`, `docs/calibration.json`, `models/dinov3-vits16.onnx` (not committed)

**Interfaces:**
- Produces: `preprocess::INPUT_SIZE: u32 = 160`, `preprocess::TENSOR_LEN: usize = 3 * INPUT_SIZE² `, `onnx::MODEL_ID = "dinov3-vits16-cls-160-v1"`, private `onnx::check_model_id(found: &str) -> Result<()>`.

- [ ] **Step 1: Save today's baselines before any change**

```bash
cargo build --release -p tampi-core --bin tampi-bench
mkdir -p D:/tampi-check/reports D:/tampi-check/models
cp models/dinov3-vits16.onnx D:/tampi-check/models/dinov3-vits16-224.onnx
./target/release/tampi-bench run D:/tampi-check/ds --out D:/tampi-check/reports/rice-224.json
```
Expected: the last stderr line reads `done: 9769 images, …`. This report is the "today's model" side of the disagreement check in Task 3. It takes about 11 minutes.

- [ ] **Step 2: Write the failing tests**

In `onnx.rs`, test `other_model_ids_are_rejected`: `check_model_id(MODEL_ID)` is `Ok`; `check_model_id("dinov3-vits16-cls-v1")` is `Err(Error::Model(m))` where `m` contains both `dinov3-vits16-cls-v1` and `export_onnx.py`.

In `preprocess.rs`, make both tests size-independent with `let side = INPUT_SIZE as usize;`:
- `tensor_is_chw_rgb_imagenet_normalized`: `plane = side * side`, same three value checks.
- `tensor_is_row_major_and_squashed` (448 × 224 image, left half black, right half white): `t[3 * side / 4] > 2.0` (row 0, right half) and `t[(side / 2) * side + side / 8] < -2.0` (middle row, left half).

In `tests/onnx_parity.rs`, `model_id_comes_from_metadata` expects `"dinov3-vits16-cls-160-v1"`.

- [ ] **Step 3: Run the tests to see them fail**

Run: `cargo test -p tampi-core -- onnx::tests preprocess::tests`
Expected: compile error, `check_model_id` not found.

- [ ] **Step 4: Implement**

- `preprocess.rs`: `INPUT_SIZE = 160`; `TENSOR_LEN = 3 * (INPUT_SIZE as usize) * (INPUT_SIZE as usize)`; update the "224" doc comments.
- `onnx.rs`: `MODEL_ID = "dinov3-vits16-cls-160-v1"`. `OnnxEncoder::new` calls `check_model_id(&model_id)?` after reading the metadata. The error message: `model is {found}, this build needs {MODEL_ID}; re-export with scripts/export_onnx.py`. Update the "224×224" doc comment.
- `scripts/export_onnx.py`: add `INPUT_SIZE = 160` and use it for the final resize and the `torch.zeros(2, 3, INPUT_SIZE, INPUT_SIZE)` dummy input. Set `MODEL_ID = "dinov3-vits16-cls-160-v1"` and `PREPROCESS_ID = "exif_transpose>flatten_white>fit512_bilinear>160_bilinear>imagenet"`, and update the docstring's `[N,3,224,224]`.
- Then update every other place that states the input size: `grep -rn "224" crates src-tauri/src ui/src docs/app.md scripts SPEC.md`. Change only input-size mentions; SPEC §6.3 reads "160×160 (see docs/superpowers/specs/2026-12-11-scan-speed-design.md)".

- [ ] **Step 5: Re-export the model and the reference embeddings**

```bash
HF_HUB_OFFLINE=1 uv run scripts/export_onnx.py --out models/dinov3-vits16.onnx --fixtures fixtures/source --reference fixtures/reference_embeddings.json
```
Expected: exit 0, the ONNX-vs-PyTorch check passes, and `fixtures/reference_embeddings.json` now starts with `{"model_id": "dinov3-vits16-cls-160-v1", "preprocess": "…>160_bilinear>…"`.

- [ ] **Step 6: Recalibrate and set the presets**

```bash
cargo build --release -p tampi-core --bin tampi-bench
./target/release/tampi-bench calibrate --record docs/calibration.json
```
Expected, from the spike: Strict 0.970, Balanced 0.955 (TP 90, FP 4), Loose 0.935, all with T_hash 4. Copy the three `embed` values from the record into `STRICT`/`BALANCED`/`LOOSE` in `presets.rs`, and the precision/recall numbers into their doc comments. Change the module doc's model ID.

- [ ] **Step 7: Run all tests and check the old model is refused**

Run: `cargo test --workspace`
Expected: all pass, including `onnx_parity` (min cosine ≥ 0.995) and `presets_match_the_calibration_record`.

Run: `./target/release/tampi-bench run D:/tampi-check/ds --model D:/tampi-check/models/dinov3-vits16-224.onnx`
Expected: it fails at once with `model is dinov3-vits16-cls-v1, this build needs dinov3-vits16-cls-160-v1; …`.

- [ ] **Step 8: Commit**

```bash
git add scripts/export_onnx.py crates SPEC.md fixtures/reference_embeddings.json docs/calibration.json
git commit -m "feat: 160 px model input (dinov3-vits16-cls-160-v1) with a model-ID check"
```
This commit is reverted before merge if Task 3's disagreement check fails.

---

### Task 2: Scaled JPEG decoding

**Files:**
- Modify: `crates/tampi-core/Cargo.toml`, `crates/tampi-core/src/decode.rs`, `crates/tampi-core/src/test_util.rs`, `scripts/make_fixtures.py`, `scripts/export_onnx.py` (one comment)
- Create: `fixtures/edge/cmyk_large.jpg`, `fixtures/edge/progressive_large.jpg`

**Interfaces:**
- Consumes: `decode::{fit_within, jpeg_is_complete, load_rgb, SMALL_MAX_SIDE}` (existing).
- Produces: `pub fn decode_full(bytes: &[u8]) -> Result<Decoded>`, which is today's `decode_bytes` body unchanged. `pub fn decode_bytes(bytes: &[u8]) -> Result<Decoded>` keeps its signature and now tries the scaled path first. Private `fn decode_jpeg_scaled(bytes: &[u8]) -> Option<Decoded>`. Test helper `test_util::with_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8>`.

- [ ] **Step 1: Add the dependency and the two fixtures**

```bash
cargo add jpeg-decoder --no-default-features -p tampi-core
```
No default features: the decode pool already runs one image per thread, so the decoder's own rayon threading is not wanted.

In `scripts/make_fixtures.py`, add two entries to `EDGE_FILES`:
- `cmyk_large.jpg`: `Image.new("RGB", (1600, 1200), (255, 0, 0)).convert("CMYK")`, JPEG quality 90.
- `progressive_large.jpg`: a 1600 × 1200 RGB image with the same 10 × 10 red top-left block pattern as `_orient6` scaled up (red block 0..200 × 0..200, white elsewhere), saved as JPEG quality 90 with `progressive=True`.

`cmd_edge` refuses to overwrite files, so generate into a temp folder and copy only the two new files:
```bash
T=$(mktemp -d) && uv run scripts/make_fixtures.py edge "$T/edge" && cp "$T/edge/cmyk_large.jpg" "$T/edge/progressive_large.jpg" fixtures/edge/
git status --short fixtures/edge   # only the two new files
```

- [ ] **Step 2: Add the orientation test helper**

`test_util::with_orientation(jpeg, o)` inserts this 36-byte EXIF APP1 segment right after the 2-byte SOI, with `o` written little-endian at the marked position:

```
FF E1 00 22  45 78 69 66 00 00            APP1, length 34, "Exif\0\0"
49 49 2A 00  08 00 00 00                  TIFF "II", IFD0 at 8
01 00                                     1 entry
12 01  03 00  01 00 00 00  oo oo 00 00    Orientation, SHORT, count 1, value o
00 00 00 00                               no next IFD
```

- [ ] **Step 3: Write the failing tests** (in `decode.rs` tests)

- `scaled_decode_matches_full_decode`: `b = jpeg_bytes(&scene(2400, 1600), 90)`. `decode_bytes(&b)` and `decode_full(&b)` have the same `(width, height) == (2400, 1600)` and the same small size `(512, 341)`. The mean absolute difference over all small-image bytes is ≤ 3.0, and `hamming(dhash(a), dhash(b)) <= 4`.
- `scaled_decode_reports_full_size_and_orientation`: `with_orientation(&b, 6)`. `decode_bytes` gives `(1600, 2400)` and small `(341, 512)`, and matches `decode_full` of the same bytes within the same 3.0 mean difference.
- `small_jpeg_takes_the_full_path`: `b = jpeg_bytes(&scene(1000, 800), 90)`; `decode_bytes(&b).unwrap() == decode_full(&b).unwrap()` exactly.
- `large_truncated_jpeg_is_still_an_error`: a `scene(2400, 1600)` JPEG cut at 60 % gives `Err(Error::Decode(m))` with `m` containing `truncated`.
- `large_cmyk_jpeg_falls_back_to_full_decode`: `decode_bytes(&edge("cmyk_large.jpg"))`; the small image centre pixel has `r > 200 && g < 60 && b < 60`, and the size is `(1600, 1200)`.
- `large_progressive_jpeg_decodes_scaled`: `decode_bytes(&edge("progressive_large.jpg"))` matches `decode_full` within the 3.0 mean difference; small pixel `(20, 20)` is red and `(400, 300)` is white.
- `#[ignore] bench_scaled_vs_full`: reads the folder in env `TAMPI_DECODE_BENCH_DIR`. It loads the bytes of the first 30 `*.jpg`/`*.JPG` files sorted by name, then times `decode_full` and `decode_bytes` over them on one thread. It prints `full {ms} ms, scaled {ms} ms per photo, gain {x}x`.

- [ ] **Step 4: Run the tests to see them fail**

Run: `cargo test -p tampi-core decode::tests`
Expected: compile error, `decode_full` not found.

- [ ] **Step 5: Implement**

- Rename today's `decode_bytes` body to `decode_full`.
- `decode_bytes`:
  1. If the bytes are a JPEG and `!jpeg_is_complete`, return the existing `truncated JPEG` error.
  2. If it is a JPEG and `decode_jpeg_scaled` returns `Some`, return that.
  3. Otherwise, `decode_full`.
- `decode_jpeg_scaled`:
  - Returns `None` (meaning: use the full path) when any of these hold:
    - the long side is under `2 * SMALL_MAX_SIDE` (1,024);
    - the pixel format is neither `RGB24` nor `L8`;
    - any decoder error or panic occurs (wrap the call in `catch_unwind`, as `load_rgb` does).
  - Steps:
    1. `jpeg_decoder::Decoder::new(bytes)`, `read_info`, then `scale(SMALL_MAX_SIDE as u16, SMALL_MAX_SIDE as u16)`. That picks the smallest of 1/8, 1/4, 1/2 and 1 whose long side stays ≥ 512.
    2. `decode`, then build an `RgbImage` at the scaled size, expanding `L8` to grey RGB.
    3. Read EXIF Orientation with `kamadak-exif` (`Tag::Orientation`, `In::PRIMARY`), map it through `image::metadata::Orientation::from_exif`, and apply it with `DynamicImage::apply_orientation`.
    4. Report `width`/`height` from the unscaled header size, swapped when the orientation turns the image 90° or 270°.
    5. Shrink with `fit_within` and the Triangle filter, as `decode_full` does.
- `scripts/export_onnx.py`: add one comment at `preprocess`. Rust decodes JPEGs of 1,024 px or more at a reduced DCT scale; the fixtures stay at most 640 px, so they take the full path and parity holds.

- [ ] **Step 6: Run the tests**

Run: `cargo test --workspace`
Expected: all pass. Parity is unchanged, because the fixtures are at most 640 px.

- [ ] **Step 7: Check the 1.5× bar on camera photos**

```bash
for d in series vision native24; do TAMPI_DECODE_BENCH_DIR=D:/tampi-check/camera/$d cargo test --release -p tampi-core decode::tests::bench_scaled_vs_full -- --ignored --nocapture; done
```
Expected: `gain` ≥ 1.5 on `series` and `vision`. If either misses, stop and report the numbers to the owner. Then try `turbojpeg` behind the same `decode_jpeg_scaled` signature, or drop this task (spec §3). Record all three gains for Task 5.

- [ ] **Step 8: Commit**

```bash
git add crates scripts fixtures/edge
git commit -m "feat: decode large JPEGs at a reduced DCT scale before the 512 px shrink"
```

---

### Task 3: Calibration on the final pipeline and the disagreement check

**Files:**
- Create: `scripts/disagreement_sample.py`, `calibration/disagreement-2026-12.csv`
- Modify: `crates/tampi-core/src/presets.rs`, `docs/calibration.json`

**Interfaces:**
- Consumes: run reports (`RunReport` JSON: `settings.thresholds.{embed,hash}`, `images[].rel_path`, `groups[].pairs[].{a,b,cosine,hamming}`, `root`). The label-page template in `crates/tampi-core/src/label_page.rs`. The page's `pairs.csv` output (`path_a,path_b,label`).
- Produces: `python scripts/disagreement_sample.py sample <old.json> <new.json> <out_dir>`, `… score <out_dir>/sample.csv <labels.csv>`, and `… selftest`.

- [ ] **Step 1: Recalibrate and check Goal 4**

```bash
cargo build --release -p tampi-core --bin tampi-bench
./target/release/tampi-bench calibrate --record docs/calibration.json
```
Goal 4 passes if Balanced catches at least 90 of 105 duplicates (TP ≥ 90) with at most 4 false matches (FP ≤ 4). On a miss:
1. Revert Task 2's commit and recalibrate.
2. If it still misses, also revert Task 1's commit, re-export the 224 px model, and recalibrate.

Report every result to the owner.

- [ ] **Step 2: Set the presets from the record and test**

Copy the three `embed` values and their precision/recall comments into `presets.rs`.
Run: `cargo test -p tampi-core presets`
Expected: PASS.

- [ ] **Step 3: Scan the rice copy with the new pipeline**

Run: `./target/release/tampi-bench run D:/tampi-check/ds --out D:/tampi-check/reports/rice-160.json`
Expected: `done: 9769 images, …`.

- [ ] **Step 4: Write `scripts/disagreement_sample.py`**

- **The rule.** A report's flagged pairs are the pairs inside its groups with `cosine >= embed or hamming <= hash`, using that report's own `settings.thresholds`. Each pair is keyed by the sorted pair of `rel_path`s. Every directly flagged pair sits inside a group, so the group pairs are enough.
- **`sample`:**
  - `only_old` is old minus new, and `only_new` is new minus old.
  - Draw `min(30, len)` from each with `random.Random(20261212)`, merge them and shuffle with the same RNG, so the owner labels blind.
  - Copy both images of every pair from the report's `root` into `<out>/images/<rel_path>` (copy only, never move).
  - Write `<out>/sample.csv` (`pair,path_a,path_b,source` where source is `old` or `new`).
  - Render `<out>/label.html` with the same template-extraction and rendering block as `scripts/lookalike_sample.py`. That block runs from the comment `# Render with the exact template tampi-core ships` to the `label.html` write.
  - Print `only_old: N, only_new: M, sampled: K`.
- **`score`:** join `sample.csv` with the labels on `(path_a, path_b)` in either order. A pair counts as a duplicate when its label is `dup`; the other label is `not_dup`. For each source, print `dup / labelled` and the rate. End with `PASS` if the `new` rate ≥ the `old` rate, else `FAIL`.
- **`selftest`:** two in-memory reports that share one flagged pair and each have one of their own. Assert `only_old` and `only_new` hold exactly those pairs. Print `ok`.

Run: `python -I scripts/disagreement_sample.py selftest`
Expected: `ok`.

- [ ] **Step 5: Build the labelling page**

Run: `python -I scripts/disagreement_sample.py sample D:/tampi-check/reports/rice-224.json D:/tampi-check/reports/rice-160.json calibration/round4`
Expected: up to 60 pairs. `calibration/round4/label.html` opens from disk and shows them.

- [ ] **Step 6: Owner labels the pairs (owner-only, about 10 minutes)**

The owner opens `calibration/round4/label.html`, labels every pair and downloads `pairs.csv` into `calibration/round4/labels.csv`.

- [ ] **Step 7: Score**

Run: `python -I scripts/disagreement_sample.py score calibration/round4/sample.csv calibration/round4/labels.csv`
- **PASS:** continue.
- **FAIL:**
  1. `git revert` Task 1's commit, re-export the 224 px model with the reverted script (Task 1 Step 5 command), and recalibrate (Step 1 command).
  2. Copy the presets again (Step 2), then continue with the rest of this design.

- [ ] **Step 8: Commit**

Merge `sample.csv` and `labels.csv` into `calibration/disagreement-2026-12.csv` (`pair,path_a,path_b,source,label`).
```bash
git add scripts/disagreement_sample.py calibration/disagreement-2026-12.csv docs/calibration.json crates/tampi-core/src/presets.rs
git commit -m "calibrate: presets on the final pipeline; disagreement check (PASS|FAIL)"
```

---

### Task 4: Feature cache

**Files:**
- Create: `crates/tampi-core/src/cache.rs`
- Modify: `crates/tampi-core/Cargo.toml`, `crates/tampi-core/src/lib.rs`, `crates/tampi-core/src/error.rs`, `crates/tampi-core/src/pipeline.rs`, `crates/tampi-core/src/bin/tampi-bench/main.rs`, `crates/tampi-core/src/bin/tampi-bench/run.rs`, `crates/tampi-core/tests/cli.rs`, `crates/tampi-core/tests/synth_grouping.rs`, `src-tauri/src/commands.rs`, `SPEC.md` (§6.2, §6.7)

**Interfaces:**
- Consumes: `scan::ImageEntry { abs_path, file_size, mtime, .. }`, `pipeline::ImageFeatures`, `encoder::EMBED_DIM`.
- Produces:
  - `pipeline::FEATURES_VERSION: u32 = 1`. Bump it whenever decoding, preprocessing or feature output changes.
  - `pipeline::features_id(model_id: &str) -> String`, giving `"{model_id}+features-v{FEATURES_VERSION}"`.
  - `pipeline::RunConfig.cache: Option<PathBuf>`.
  - `Error::Cache(String)`.
  - `cache::FeatureCache` with:
    - `open(path: &Path, features_id: &str) -> Result<FeatureCache>`;
    - `get(&self, entry: &ImageEntry) -> Option<ImageFeatures>`;
    - `put(&mut self, rows: &[(&ImageEntry, &ImageFeatures)]) -> Result<()>`;
    - `prune_missing(&mut self, root: &Path) -> Result<usize>`.
  - `extract_features` keeps its signature; `extract` uses the cache.

- [ ] **Step 1: Add the dependency**

Run: `cargo add rusqlite --features bundled -p tampi-core`

- [ ] **Step 2: Write the failing cache tests** (in `cache.rs`, tempdir per test)

- `hit_returns_what_was_put`: `put` one row, then `get` the same entry, which equals the stored `ImageFeatures`.
- `changed_size_mtime_or_features_id_misses`: after a `put`, each of these misses: `file_size + 1`, `mtime + 1 ns`, and reopening the file with another features ID.
- `damaged_file_is_recreated`: write 4 KB of `0xAB` to `cache.db`. `open` succeeds, `get` misses, and `put` then `get` work.
- `old_schema_version_is_replaced`: create the file with `PRAGMA user_version = 99` and a `features` table of other columns. `open` succeeds and `put`/`get` work.
- `prune_drops_only_missing_files_under_root`: put rows for `A/x.png`, `A/y.png` and `B/z.png`, then delete `A/y.png` and `B/z.png` from disk. `prune_missing(A)` returns 1, `A/x.png` still hits, and `B/z.png`'s row stays.
- `two_handles_on_one_file_both_write`: two `open`s on one path. Both `put` different rows, and both rows hit from either handle.
- `pre_epoch_mtime_is_not_cached`: an entry with `mtime = UNIX_EPOCH - 1s`. `put` returns `Ok` and `get` misses.

- [ ] **Step 3: Write the failing pipeline tests** (in `pipeline.rs` tests, `GridEncoder`, PNG entries)

- `second_run_with_cache_skips_decoding`:
  1. Run once with `cache: Some(path)`.
  2. Overwrite one image with garbage of the same length and restore its mtime with `File::set_modified`.
  3. The second run's report has the same groups and no skips, which proves the hit.
- `changed_file_is_read_again`: replace one image with a different-sized PNG. The second run reports its new width.
- `cancel_keeps_finished_rows_and_cache_stays_readable`:
  1. Cancel from the progress callback after the first full batch, as `cancel_during_encode_stops_cleanly` does.
  2. `FeatureCache::open` then hits at least `batch_size` entries.
  3. A full rerun succeeds.
- `unopenable_cache_path_scans_without_cache`: `cache` points at a directory, and the run succeeds with the usual report.
- `progress_counts_cache_hits_as_done`: on a second, fully cached run the first `Encode` event after `done: 0` has `done == total`. `done` never decreases and never exceeds `total`.

- [ ] **Step 4: Run the tests to see them fail**

Run: `cargo test -p tampi-core -- cache:: pipeline::tests`
Expected: compile errors (`cache` module and `RunConfig.cache` missing).

- [ ] **Step 5: Implement `cache.rs`**

- **Connection settings:** `journal_mode=WAL`, `synchronous=NORMAL`, `busy_timeout=5000`.
- **Schema:** `PRAGMA user_version = 1`, plus this table:
  ```sql
  CREATE TABLE IF NOT EXISTS features (
    path TEXT PRIMARY KEY, size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL, features_id TEXT NOT NULL,
    width INTEGER NOT NULL, height INTEGER NOT NULL, sharpness REAL NOT NULL, dhash INTEGER NOT NULL,
    timestamp INTEGER NOT NULL, ts_source INTEGER NOT NULL, embedding BLOB NOT NULL
  )
  ```
  - `dhash` is stored as the `u64` bit-cast to `i64`.
  - `ts_source` is 0 for EXIF and 1 for mtime.
  - `embedding` is 384 little-endian `f32` (1,536 bytes).
- **`open`:**
  1. Create the parent folder, then try to open the file.
  2. If `user_version` is not 0 or 1, or `PRAGMA quick_check` is not `ok`, or any statement fails: close it, delete the file and its `-wal` and `-shm`, and try once more.
  3. A second failure is `Err(Error::Cache(..))`.
- **`get`:** a `SELECT` on `path`, `size`, `mtime_ns` and `features_id`. Any error, or a blob that isn't 1,536 bytes, counts as a miss.
- **`put`:** writes all rows in one transaction with `INSERT OR REPLACE`.
- **Key:** `std::path::absolute(&entry.abs_path)` as UTF-8. Entries whose path isn't UTF-8, or whose mtime is before 1970, are never cached: `get` misses and `put` skips them.
- **`prune_missing`:** loads all paths, keeps those that `Path::starts_with(root)` (absolute root) and no longer exist on disk, and deletes them in one transaction. It returns the count.

- [ ] **Step 6: Wire it into the pipeline, CLI and app**

- **`pipeline.rs`:** move today's `extract_features` body into a private `fn extract_features_cached(entries, encoder, mode, cache: Option<&mut FeatureCache>, on_progress, cancel, pause)`. `extract_features` calls it with `None`. In that function:
  1. Look up every entry before the workers start, and send only misses to the pool.
  2. Emit `Progress { phase: Encode, done: hits, total, last: None }` once after the lookups.
  3. After each successful batch flush, `put` that batch's rows. On a `put` error, drop the cache for the rest of the scan; never fail the scan.
  4. Hits fill their slots in the index-aligned output.
- **`extract`:**
  1. `config.cache.as_deref().and_then(|p| FeatureCache::open(p, &features_id(encoder.model_id())).ok())`.
  2. After a successful `extract_features_cached`, call `prune_missing(&root)` and ignore its error.
- **Construction sites:** add `cache: None` to the `RunConfig` literals in the pipeline tests and in `tests/synth_grouping.rs`.
- **`tampi-bench run`:**
  - Add `--cache <FILE>` ("Keep features between runs in this SQLite file; off by default so benchmarks stay cold").
  - Refuse it inside the dataset root with the same `is_inside` check and wording as `--out`.
  - Pass it into `RunConfig.cache`.
- **`src-tauri/src/commands.rs` `start_scan`:**
  - Before `blocking`: `let cache = app.path().app_local_data_dir().ok().map(|d| d.join("cache.db"));`.
  - Set `cache` in the `RunConfig`.
- **`SPEC.md`:**
  - §6.2 states this design: location, key and stored values. Leave the thumbnails line as it is.
  - §6.7 drops "Invalidate cache entries for moved files." and points to the design doc.

- [ ] **Step 7: Add the CLI test**

In `tests/cli.rs`, add `run_refuses_cache_inside_the_dataset_root`, mirroring `run_refuses_out_inside_the_dataset_root`. Stderr contains `inside the dataset root`.

- [ ] **Step 8: Run all tests**

Run: `cargo test --workspace`
Expected: all pass.

- [ ] **Step 9: Check Goal 3 (scan again ≤ 3 s per 1,000 photos)**

```bash
rm -f D:/tampi-check/cache.db
./target/release/tampi-bench run D:/tampi-check/ds --class Blast --cache D:/tampi-check/cache.db --out D:/tampi-check/reports/b-cold.json
./target/release/tampi-bench run D:/tampi-check/ds --class Blast --cache D:/tampi-check/cache.db --out D:/tampi-check/reports/b-warm.json
```
Expected: the second `done:` line takes 4.0 s or less (1,326 photos), and both reports have the same groups.

- [ ] **Step 10: Commit**

```bash
git add crates src-tauri/src/commands.rs SPEC.md Cargo.lock
git commit -m "feat: SQLite feature cache in the app data folder and tampi-bench run --cache"
```

---

### Task 5: Thread re-check and the benchmark record

**Files:**
- Modify: `docs/benchmarks.md`. Change `crates/tampi-core/src/pipeline.rs` only if a thread split wins.

- [ ] **Step 1: Re-check thread splits**

Temporarily edit `Mode::worker_threads` / `Mode::intra_threads` for Fast to 8/8 (today), 4/4 and 8/4. For each, run `tampi-bench run D:/tampi-check/ds --class Blast` and `tampi-bench run D:/tampi-check/camera --class vision`. Then `git checkout -- crates/tampi-core/src/pipeline.rs`.
Change the default only if one split wins by 10% or more on both, and commit that alone with its numbers.

- [ ] **Step 2: Measure every goal on the final build** (two runs each, mean, no cache)

- Goal 1: `run D:/tampi-check/ds --class Blast`. Required ≤ 57 s, target ≤ 50 s.
- Goal 2: `run D:/tampi-check/camera --class series`, `--class vision` and `--class native24`. Targets 5.8 s, 7.2 s and 7.6 s.
- Goal 3: Task 4 Step 9's warm time.
- Goal 4: Task 3's calibration and disagreement results.
- Goal 5: the `peak … MB` of every camera run, ≤ 400 MB.

- [ ] **Step 3: Write the record**

Add a section `## Faster scans — <date>, tampi 0.1.0` to `docs/benchmarks.md`, in the style of the M0/M1 sections:
- a before/after table for Goals 1–5, with "before" from the spec's Evidence;
- the three decode gains from Task 2;
- the presets table from Task 3;
- the disagreement counts and rates;
- the thread re-check.

Any goal that missed gets one line saying by how much. Goal 2 is the owner's call at review. Goal 5 is reported to the owner.

- [ ] **Step 4: Commit**

```bash
git add docs/benchmarks.md
git commit -m "docs: benchmarks for faster scans"
```

---

## Owner-only steps

- Task 3 Step 6: label the disagreement pairs (about 10 minutes).
- Approve pushing `scan-speed` and opening the pull request.
- On the M1, after merge:
  1. Re-export the model (`hf auth login`, then the export command in `docs/app.md`) or copy `models/dinov3-vits16.onnx` across.
  2. Time one 1,000-photo scan (`docs/benchmarks.md`, "Mac M1 row").
  3. Run the 4 manual checks still open from M2.
