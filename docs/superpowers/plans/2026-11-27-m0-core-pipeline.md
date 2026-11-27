# Tampi M0 — Core Pipeline Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `tampi-bench run <root>` scans a class-folder dataset, embeds every image with DINOv3 ViT-S/16 on CPU, finds exact and near-duplicate pairs, groups them, and writes a JSON report.

**Architecture:** `tampi-core` is a UI-independent Rust library made of small modules (scan → decode → features/preprocess → encode → compare → group → report), wired together by `pipeline::run`. A rayon pool decodes images and feeds a bounded channel. The calling thread batches the resulting tensors into ONNX Runtime. A Python script exports the model once and writes reference embeddings that tie the Rust preprocessing to PyTorch.

**Tech Stack:** Rust (edition 2024): `image` 0.25, `image_hasher` 3.1, `imageproc` 0.27, `kamadak-exif` 0.6, `ort` =2.0.0-rc.15, `rayon`, `crossbeam-channel`, `walkdir`, `serde`/`serde_json`, `thiserror` 2, `chrono`, `clap` 4. Python 3.12 via `uv`: `torch` 2.8, `transformers` ≥4.56, `onnx`, `onnxruntime`, `Pillow`, `numpy`.

**Spec:** `SPEC.md`. This plan implements milestone M0 (§11) and uses §4–§7, §9.1, §12 and §13. For comparison it references idealo/imagededup (§9.2 compares against it in M1).

## Global Constraints

- Tampi never hard-deletes a file. `remove_file`, `remove_dir_all` and `remove_dir(` must not appear anywhere in `crates/tampi-core/src/`; a test from Task 1 enforces this. Nothing in M0 writes inside a dataset root.
- No network calls at runtime. `ort` downloading ONNX Runtime at build time is fine.
- Supported formats: `.jpg .jpeg .png .webp` (case-insensitive). Always ignore `_duplicates/` and `.tampi/`.
- Each immediate subfolder of the root is a class. Images directly in the root form the `(root)` class.
- Embedding: resize the whole image to 224×224 with no crop, as RGB, normalized with ImageNet mean `[0.485, 0.456, 0.406]` and std `[0.229, 0.224, 0.225]`. Use the DINOv3 ViT-S/16 CLS token (index 0 of `last_hidden_state`), L2-normalized, 384 × f32. Register tokens (1–4) are never used.
- dHash is 64-bit, computed with `image_hasher`. Sharpness is the variance of the Laplacian on a 512 px-longest-side grayscale copy. Timestamp is EXIF `DateTimeOriginal`, falling back to file mtime.
- A pair is a candidate when `cosine ≥ T_embed` OR `hamming ≤ T_hash`. Defaults are `T_embed = 0.92` and `T_hash = 4` (placeholders until M1). Comparison is within each class by default; cross-class is opt-in.
- Modes: Fast uses all logical cores for rayon threads, all logical cores for ORT intra-op threads, and batch 8. Background uses 1, 1 and batch 1.
- Never hold more full-resolution decodes in memory than there are worker threads.
- Model: `facebook/dinov3-vits16-pretrain-lvd1689m`. Weights are never committed. `models/` and `calibration/images/` are gitignored.
- Platforms: Windows 10/11 x64 and macOS 12+ (arm64, x64). Never build paths by string-joining with a separator.
- `ort` is pinned exactly to `=2.0.0-rc.15`, because no stable 2.x exists. `Cargo.lock` must contain only one `image` 0.25.x (`cargo tree -d -p tampi-core` shows no second `image`).

## Review Focus

1. **Phone photos with EXIF orientation 6 or 8.** Embedding, dHash and the reported width/height must all use the displayed orientation. Tested by Task 2 `applies_exif_orientation`.
2. **Corrupt, empty or truncated files, and decoder panics.** The file is reported as skipped and the run continues. Tested by Task 2 `bad_bytes_are_errors_not_panics` and Task 6 `corrupt_file_is_skipped_and_run_continues`.
3. **Non-RGB inputs** (CMYK JPEG, 16-bit PNG, RGBA PNG, palette PNG, grayscale). All decode to RGB8, with alpha flattened onto white. Tested by Task 2 `converts_color_modes_to_rgb8`.
4. **Unicode filenames and Windows paths over 260 characters.** They are scanned and decoded, and `rel_path` uses `/`. Tested by Task 1 `unicode_and_long_paths` and Task 2 `reads_unicode_path`.
5. **Batch size changing embeddings.** Fast (batch 8) and Background (batch 1) must produce the same vectors, because the M4 cache shares them across modes. Tested by Task 9 `batch_size_does_not_change_embeddings` and Task 6 `background_mode_gives_same_groups_as_fast`.

## Decisions this plan adds to the spec

- **Two-stage resize.** Decode once, apply orientation, flatten to RGB8, then resize to fit within 512 px using `FilterType::Triangle`. Sharpness, dHash and the 224×224 squash all come from that single copy. The Python reference mirrors this with PIL `BILINEAR`. Rounding: `short = max(1, floor(short * 512 / long + 0.5))`, and the long side becomes exactly 512.
- **Orientation and alpha.** EXIF orientation is applied, and alpha is flattened onto white. imagededup does neither: it drops alpha and ignores orientation.
- **ONNX contract.** Input `pixel_values` is `[N,3,224,224]` f32. Output `cls` is `[N,384]`, raw and not yet normalized. Opset 17, dynamic N. The custom metadata key `tampi_model_id` must equal `dinov3-vits16-cls-v1`; this is the model ID M4's cache key will use.
- **Threading.** A rayon pool of size `Mode::worker_threads()` does read, decode, features and tensor for each image. It sends results through `crossbeam_channel::bounded(2 * batch_size)`. The calling thread assembles batches and runs the encoder. Compare runs inside the same pool, so Background mode stays on one thread.
- **Scan ignore rules.** These are ignored silently at any depth: names starting with `.` (this covers `.tampi`, `.DS_Store` and macOS `._*` AppleDouble files), directories named `_duplicates`, and `Thumbs.db`/`desktop.ini` (case-insensitive). Symlinks are reported as skipped and never followed.
- **dHash in JSON** is a 16-character lowercase hex string, because a u64 loses precision in JavaScript (M2's UI).
- **Compare** computes per-row dot products in parallel rather than a GEMM. Revisit in M4 only if Task 12 shows compare taking more than 1 s.
- **Group records** include the cosine and Hamming distance for every member pair, so M3 can compute similarity to the keeper and flag chaining without re-running anything.

## Out of scope for M0

SQLite cache and thumbnails (M4), sensitivity presets (M1), keeper selection, Move/Trash, CSV log and undo (M3), process priority and pause/resume (M4), the Tauri UI (M2), and installers (M5).

## Prerequisites (owner)

| # | Needed by | What |
|---|---|---|
| P1 | Task 1 | Rust stable (MSVC host) and the VS 2022 C++ Build Tools are installed, and `cargo --version` works in a new shell |
| P2 | Task 8 | Hugging Face access to `facebook/dinov3-vits16-pretrain-lvd1689m` has been granted, and the owner has run `uvx --from huggingface_hub hf auth login` |
| P3 | Task 8 | At least 10 photos of *different* subjects, taken by the owner, in a folder outside the repo. They must **not** come from the ML dataset or the calibration set (§13: no owner dataset images in the repo). They are resized and stripped of EXIF/GPS before commit |
| P4 | Task 11 | A GitHub repo exists and the owner has set the `HF_TOKEN` secret (`gh secret set HF_TOKEN`) |
| P5 | Task 12 | Path to a class-folder dataset with at least 1,000 images on this machine (never committed) |

## File Structure

```
Cargo.toml                          workspace (members = ["crates/tampi-core"], resolver = "3")
.gitignore  LICENSE                 MIT, "Copyright (c) 2026 the Tampi authors"
crates/tampi-core/
  Cargo.toml
  src/lib.rs                        pub mod list; pub use error::{Error, Result}
  src/error.rs                      Error, Result
  src/scan.rs                       class discovery and file filtering
  src/decode.rs                     bytes → oriented RGB8 → ≤512 px copy
  src/features.rs                   dhash, hamming, sharpness, timestamps
  src/preprocess.rs                 ≤512 copy → 224×224 CHW tensor
  src/encoder.rs                    Encoder trait, Embedding, cosine, GridEncoder
  src/onnx.rs                       OnnxEncoder (ort)
  src/compare.rs                    Thresholds, Candidate, find_candidates
  src/group.rs                      union-find grouping
  src/report.rs                     serde types of the JSON report
  src/pipeline.rs                   Mode, RunConfig, Progress, run()
  src/synth.rs                      near-duplicate generator (§9.1)
  src/mem.rs                        peak resident memory (Windows/macOS)
  src/test_util.rs                  #[cfg(test)] image builders + fixture loader
  src/bin/tampi-bench.rs            CLI: run, synth
  tests/common/mod.rs               workspace and model path helpers
  tests/no_hard_delete.rs
  tests/onnx_parity.rs
  tests/cli.rs
  tests/synth_grouping.rs
scripts/make_fixtures.py            `edge` and `source` subcommands
scripts/export_onnx.py              DINOv3 → ONNX, validation, reference embeddings
fixtures/edge/                      generated edge-case files (committed, CC0)
fixtures/source/                    prepared owner photos (committed)
fixtures/reference_embeddings.json  PyTorch reference vectors for fixtures/source
fixtures/README.md                  provenance and license
.github/workflows/ci.yml
docs/benchmarks.md
```

---

### Task 1: Workspace, error type, scan

**Files:**
- Create: `Cargo.toml`, `.gitignore`, `LICENSE`, `crates/tampi-core/Cargo.toml`, `crates/tampi-core/src/lib.rs`, `crates/tampi-core/src/error.rs`, `crates/tampi-core/src/scan.rs`
- Test: `crates/tampi-core/src/scan.rs` (unit), `crates/tampi-core/tests/no_hard_delete.rs`

**Interfaces:**
- Consumes: nothing
- Produces:
```rust
// error.rs
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("io error at {path}: {source}")] Io { path: PathBuf, #[source] source: std::io::Error },
    #[error("not a directory: {0}")] NotADirectory(PathBuf),
    #[error("decode failed: {0}")] Decode(String),
    #[error("model error: {0}")] Model(String),
    #[error("cancelled")] Cancelled,
}
pub type Result<T> = std::result::Result<T, Error>;

// scan.rs
pub const ROOT_CLASS: &str = "(root)";
pub const SUPPORTED_EXTENSIONS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];
pub struct ImageEntry { pub class: String, pub rel_path: String, pub abs_path: PathBuf, pub file_size: u64, pub mtime: SystemTime }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassInfo { pub name: String, pub image_count: usize }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum SkipReason { UnsupportedExtension, Symlink, NonUtf8Path, Unreadable(String), DecodeFailed(String) }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkippedFile { pub rel_path: String, pub reason: SkipReason }
pub struct ScanResult { pub classes: Vec<ClassInfo>, pub images: Vec<ImageEntry>, pub skipped: Vec<SkippedFile> }
pub fn scan(root: &Path, selected: Option<&[String]>) -> Result<ScanResult>
```

Rules `scan` must follow:
- `classes` covers every class found, including unselected ones and ones with 0 images. `(root)` comes first and appears only if it has at least one image. The rest are sorted by name.
- `images` and `skipped` cover the selected classes only (`None` means all). Unknown names in `selected` are ignored.
- `images` are sorted by `(class, rel_path)`, `skipped` by `rel_path`, both in byte order. `rel_path` is relative to the root and joined with `/`.
- Unreadable metadata produces an `Unreadable(msg)` skip and the scan continues. A path that isn't UTF-8 produces a `NonUtf8Path` skip, with `rel_path` written using `to_string_lossy`.

- [ ] **Step 1: Initialise git and commit the spec and plan**

Run: `git init; git add SPEC.md docs; git commit -m "docs: add spec and M0 plan"`
Expected: `git log --oneline` shows one commit.

- [ ] **Step 2: Scaffold the workspace**

Create the workspace `Cargo.toml` and `crates/tampi-core/Cargo.toml` (edition 2024; `cargo add serde --features derive`, `cargo add thiserror@2 walkdir@2`, `cargo add --dev tempfile@3`). Create `.gitignore` with `/target`, `/models/`, `/calibration/images/`, `.tampi/`, `__pycache__/`, `.venv/`, `node_modules/`, then `LICENSE`, then `lib.rs` declaring `error` and `scan`. Leave `error.rs` as in Interfaces, and the body of `scan()` as `todo!()`.

- [ ] **Step 3: Write the failing tests**

```rust
// scan.rs  #[cfg(test)] mod tests
fn touch(root: &Path, rel: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, b"x").unwrap();
}
fn rels(r: &ScanResult) -> Vec<(&str, &str)> { r.images.iter().map(|e| (e.class.as_str(), e.rel_path.as_str())).collect() }
fn counts(r: &ScanResult) -> Vec<(&str, usize)> { r.classes.iter().map(|c| (c.name.as_str(), c.image_count)).collect() }
fn skips(r: &ScanResult) -> Vec<(&str, &SkipReason)> { r.skipped.iter().map(|s| (s.rel_path.as_str(), &s.reason)).collect() }

#[test]
fn classes_are_immediate_subfolders_plus_root() {
    let d = tempfile::tempdir().unwrap();
    for f in ["leaf_spot/a.jpg", "leaf_spot/sub/b.PNG", "rust/c.webp", "top.JPEG", "empty_class/readme.txt"] { touch(d.path(), f); }
    let r = scan(d.path(), None).unwrap();
    assert_eq!(rels(&r), vec![("(root)", "top.JPEG"), ("leaf_spot", "leaf_spot/a.jpg"), ("leaf_spot", "leaf_spot/sub/b.PNG"), ("rust", "rust/c.webp")]);
    assert_eq!(counts(&r), vec![("(root)", 1), ("empty_class", 0), ("leaf_spot", 2), ("rust", 1)]);
}

#[test]
fn ignores_tool_and_os_entries() {
    let d = tempfile::tempdir().unwrap();
    for f in ["a/ok.jpg", "a/_duplicates/x.jpg", "_duplicates/a/y.jpg", ".tampi/thumbs/z.jpg",
              "a/._IMG_1.jpg", "a/.DS_Store", "a/Thumbs.db", "a/desktop.ini"] { touch(d.path(), f); }
    let r = scan(d.path(), None).unwrap();
    assert_eq!(rels(&r), vec![("a", "a/ok.jpg")]);
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert_eq!(counts(&r), vec![("a", 1)]);
}

#[test]
fn unsupported_files_are_reported() {
    let d = tempfile::tempdir().unwrap();
    for f in ["a/ok.jpg", "a/notes.txt", "a/raw.CR2"] { touch(d.path(), f); }
    let r = scan(d.path(), None).unwrap();
    assert_eq!(skips(&r), vec![("a/notes.txt", &SkipReason::UnsupportedExtension), ("a/raw.CR2", &SkipReason::UnsupportedExtension)]);
}

#[test]
fn selection_limits_images_not_class_counts() {
    let d = tempfile::tempdir().unwrap();
    for f in ["a/1.jpg", "b/2.jpg", "b/3.jpg"] { touch(d.path(), f); }
    let r = scan(d.path(), Some(&["b".to_string()])).unwrap();
    assert_eq!(rels(&r), vec![("b", "b/2.jpg"), ("b", "b/3.jpg")]);
    assert_eq!(counts(&r), vec![("a", 1), ("b", 2)]);
}

#[test]
fn unicode_and_long_paths() {
    let d = tempfile::tempdir().unwrap();
    let deep = format!("long/{}/x.jpg", vec!["d".repeat(50); 5].join("/"));
    touch(d.path(), "daun_é_叶/foto_ñ.jpg");
    touch(d.path(), &deep);
    assert!(d.path().join(&deep).as_os_str().len() > 260);
    let r = scan(d.path(), None).unwrap();
    assert_eq!(rels(&r), vec![("daun_é_叶", "daun_é_叶/foto_ñ.jpg"), ("long", deep.as_str())]);
}

#[cfg(unix)]
#[test]
fn symlinks_are_skipped_not_followed() {
    let d = tempfile::tempdir().unwrap();
    touch(d.path(), "a/ok.jpg");
    std::os::unix::fs::symlink(d.path().join("a/ok.jpg"), d.path().join("a/link.jpg")).unwrap();
    std::os::unix::fs::symlink(d.path(), d.path().join("a/loop")).unwrap();
    let r = scan(d.path(), None).unwrap();
    assert_eq!(rels(&r), vec![("a", "a/ok.jpg")]);
    assert_eq!(skips(&r), vec![("a/link.jpg", &SkipReason::Symlink), ("a/loop", &SkipReason::Symlink)]);
}

#[test]
fn root_must_be_a_directory() {
    let d = tempfile::tempdir().unwrap();
    touch(d.path(), "f.jpg");
    assert!(matches!(scan(&d.path().join("f.jpg"), None), Err(Error::NotADirectory(_))));
}
```

```rust
// tests/no_hard_delete.rs
#[test]
fn library_code_never_hard_deletes() {
    let banned = ["remove_file", "remove_dir_all", "remove_dir("];
    let mut hits = Vec::new();
    let mut stack = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() { stack.push(p); continue; }
            if p.extension().is_some_and(|x| x == "rs") {
                for (i, line) in std::fs::read_to_string(&p).unwrap().lines().enumerate() {
                    if banned.iter().any(|b| line.contains(b)) { hits.push(format!("{}:{}", p.display(), i + 1)); }
                }
            }
        }
    }
    assert!(hits.is_empty(), "hard-delete calls found: {hits:?}");
}
```

- [ ] **Step 4: Run the tests and confirm they fail**

Run: `cargo test -p tampi-core`
Expected: the scan tests FAIL with `not yet implemented`, and `library_code_never_hard_deletes` passes.

- [ ] **Step 5: Implement `scan(root: &Path, selected: Option<&[String]>) -> Result<ScanResult>` in `scan.rs`**

Use `walkdir::WalkDir` with `follow_links(false)`, once per class directory. Use `filter_entry` to prune ignored names. Get `file_size` and `mtime` from `symlink_metadata`. Read paths only through `std::fs`, which handles long Windows paths. If `unicode_and_long_paths` fails on Windows, look for code that turns a path into a string and back again.

- [ ] **Step 6: Run the tests and confirm they pass**

Run: `cargo test -p tampi-core; cargo clippy -p tampi-core --all-targets -- -D warnings`
Expected: all tests PASS and clippy reports no warnings.

- [ ] **Step 7: Commit**

`git add -A; git commit -m "feat(core): workspace, error type, dataset scan"`

---

### Task 2: Edge fixtures and decode

**Files:**
- Create: `scripts/make_fixtures.py` (`edge` subcommand), `fixtures/edge/*` (generated), `fixtures/README.md`, `crates/tampi-core/src/decode.rs`, `crates/tampi-core/src/test_util.rs`
- Modify: `crates/tampi-core/src/lib.rs`, `crates/tampi-core/Cargo.toml`

**Interfaces:**
- Consumes: `Error`, `Result` (Task 1)
- Produces:
```rust
// decode.rs
pub const SMALL_MAX_SIDE: u32 = 512;
pub struct Decoded { pub width: u32, pub height: u32, pub small: RgbImage }   // width/height = displayed orientation, full size
pub fn fit_within(w: u32, h: u32, max_side: u32) -> (u32, u32)
pub fn load_rgb(bytes: &[u8]) -> Result<RgbImage>         // full size, oriented, alpha flattened onto white; never panics
pub fn decode_bytes(bytes: &[u8]) -> Result<Decoded>      // load_rgb + Triangle resize to fit_within(.., 512); no upscaling
pub fn read_file(path: &Path) -> Result<Vec<u8>>          // std::fs::read, errors as Error::Io { path, .. }

// test_util.rs (#[cfg(test)] pub(crate) mod test_util in lib.rs)
pub fn edge(name: &str) -> Vec<u8>                        // reads <workspace>/fixtures/edge/<name>
pub fn scene(w: u32, h: u32) -> RgbImage                  // see Step 3
pub fn checker(w: u32, h: u32, cell: u32) -> RgbImage     // black/white squares of `cell` px, top-left white
pub fn png_bytes(img: &RgbImage) -> Vec<u8>
pub fn jpeg_bytes(img: &RgbImage, quality: u8) -> Vec<u8>
pub fn write_png(root: &Path, rel: &str, img: &RgbImage)  // creates parent dirs
```

- [ ] **Step 1: Write `scripts/make_fixtures.py edge <out_dir>`**

This is a uv inline-metadata script (`requires-python = ">=3.10"`, dependencies `pillow>=10`). It writes exactly these files and refuses to overwrite existing ones:

| File | How it is made | Rust expectation |
|---|---|---|
| `orient6.jpg` | 60×40 white RGB, pixels x<10, y<10 red `(255,0,0)`, JPEG q95, EXIF `0x0112 = 6` | decodes to 40×60; displayed (35,4) is red; (4,4) is white |
| `cmyk.jpg` | 32×32 RGB `(255,0,0)` → `.convert("CMYK")`, JPEG q95 | centre pixel r>200, g<60, b<60 |
| `rgba.png` | 32×32 RGBA, x<16 `(0,0,0,0)`, x≥16 `(0,0,255,255)` | (4,16) = `[255,255,255]`; (28,16) = `[0,0,255]` |
| `gray16.png` | 32×32 mode `I;16`, value 32768 | every channel of the centre pixel is in 127..=129 |
| `palette.png` | 32×32 RGB `(0,255,0)` → `.convert("P")` | centre pixel within ±2 of `[0,255,0]` |
| `gray.jpg` | 32×32 mode `L`, value 100, JPEG q95, no EXIF | r == g == b, in 98..=102 |
| `truncated.jpg` | 64×64 RGB gradient JPEG q90, first `len*4//10` bytes | decode returns without panicking |
| `not_an_image.jpg` | the bytes `b"this is not an image"` | `Err(Error::Decode(_))` |
| `empty.jpg` | 0 bytes | `Err(Error::Decode(_))` |
| `exif_datetime.jpg` | 16×16 gray JPEG; Exif IFD `0x9003` (DateTimeOriginal) = `"2024:03:15 08:30:00"` | used by Task 3 |

After writing, the script re-opens `orient6.jpg` and `exif_datetime.jpg`, asserts that the tags read back, and prints `wrote 10 edge fixtures`. `fixtures/README.md` states that `edge/` is synthetic, generated by this script, and released under CC0.

Run: `uv run scripts/make_fixtures.py edge fixtures/edge`
Expected: `wrote 10 edge fixtures`

- [ ] **Step 2: Add `image` and write `test_util.rs`**

`cargo add image@0.25 --no-default-features --features jpeg,png,webp`. Declare `pub mod decode;` and `#[cfg(test)] pub(crate) mod test_util;` in `lib.rs`.

- [ ] **Step 3: Write the failing tests**

`scene` is pinned so every later test sees the same pixels:
```rust
pub fn scene(w: u32, h: u32) -> RgbImage {
    RgbImage::from_fn(w, h, |x, y| {
        if x >= w / 4 && x < w / 2 && y >= h / 4 && y < h / 2 { Rgb([20, 20, 20]) }
        else { Rgb([(x * 255 / w) as u8, (y * 255 / h) as u8, 128]) }
    })
}
```

```rust
// decode.rs  #[cfg(test)] mod tests
use crate::test_util::*;
fn px(img: &RgbImage, x: u32, y: u32) -> [u8; 3] { img.get_pixel(x, y).0 }

#[test]
fn fit_within_keeps_small_and_scales_large() {
    assert_eq!(fit_within(300, 200, 512), (300, 200));
    assert_eq!(fit_within(512, 100, 512), (512, 100));
    assert_eq!(fit_within(4000, 3000, 512), (512, 384));
    assert_eq!(fit_within(3000, 4000, 512), (384, 512));
    assert_eq!(fit_within(1024, 5, 512), (512, 3));   // 2.5 rounds half up
    assert_eq!(fit_within(5000, 1, 512), (512, 1));   // never 0
}

#[test]
fn applies_exif_orientation() {
    let img = load_rgb(&edge("orient6.jpg")).unwrap();
    assert_eq!(img.dimensions(), (40, 60));
    let red = px(&img, 35, 4);
    assert!(red[0] > 200 && red[1] < 80 && red[2] < 80, "{red:?}");
    assert!(px(&img, 4, 4).iter().all(|&c| c > 220));
}

#[test]
fn converts_color_modes_to_rgb8() {
    let c = px(&load_rgb(&edge("cmyk.jpg")).unwrap(), 16, 16);
    assert!(c[0] > 200 && c[1] < 60 && c[2] < 60, "cmyk {c:?}");
    let a = load_rgb(&edge("rgba.png")).unwrap();
    assert_eq!(px(&a, 4, 16), [255, 255, 255]);
    assert_eq!(px(&a, 28, 16), [0, 0, 255]);
    assert!(px(&load_rgb(&edge("gray16.png")).unwrap(), 16, 16).iter().all(|&v| (127..=129).contains(&v)));
    let p = px(&load_rgb(&edge("palette.png")).unwrap(), 16, 16);
    assert!(p[0] <= 2 && p[1] >= 253 && p[2] <= 2, "palette {p:?}");
    let g = px(&load_rgb(&edge("gray.jpg")).unwrap(), 16, 16);
    assert!(g[0] == g[1] && g[1] == g[2] && (98..=102).contains(&g[0]), "gray {g:?}");
}

#[test]
fn bad_bytes_are_errors_not_panics() {
    assert!(matches!(decode_bytes(&edge("not_an_image.jpg")), Err(Error::Decode(_))));
    assert!(matches!(decode_bytes(&edge("empty.jpg")), Err(Error::Decode(_))));
    let _ = decode_bytes(&edge("truncated.jpg")); // Ok or Err, but it must return
}

#[test]
fn decode_bytes_downscales_to_512_longest_side() {
    let d = decode_bytes(&png_bytes(&RgbImage::from_pixel(2000, 1000, Rgb([10, 20, 30])))).unwrap();
    assert_eq!((d.width, d.height), (2000, 1000));
    assert_eq!(d.small.dimensions(), (512, 256));
    let s = decode_bytes(&png_bytes(&RgbImage::from_pixel(300, 200, Rgb([1, 2, 3])))).unwrap();
    assert_eq!(s.small.dimensions(), (300, 200));
}

#[test]
fn reads_unicode_path() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("daun_é_叶.jpg");
    std::fs::write(&p, edge("gray.jpg")).unwrap();
    assert!(decode_bytes(&read_file(&p).unwrap()).is_ok());
}
```

- [ ] **Step 4: Run the tests and confirm they fail**

Run: `cargo test -p tampi-core decode`
Expected: FAIL (functions not implemented).

- [ ] **Step 5: Implement `fit_within`, `load_rgb`, `decode_bytes`, `read_file` in `decode.rs`**

`load_rgb`: call `ImageReader::new(Cursor::new(bytes)).with_guessed_format()`, then `.into_decoder()`, then `decoder.orientation()`, then `DynamicImage::from_decoder`, then `apply_orientation`. If `color().has_alpha()`, use `to_rgba8()` and flatten each channel as `(c*a + 255*(255-a) + 127) / 255`; otherwise use `to_rgb8()`. Wrap the whole body in `std::panic::catch_unwind(AssertUnwindSafe(..))` and map both errors and panics to `Error::Decode(msg)`. For the resize, use `image::imageops::resize(&rgb, w, h, FilterType::Triangle)` with the dimensions from `fit_within`.

- [ ] **Step 6: Run the tests and confirm they pass**

Run: `cargo test -p tampi-core decode`
Expected: PASS. If the CMYK check fails because the colours come out inverted, invert the channels for Adobe CMYK JPEGs in `load_rgb`; do not loosen the test.

- [ ] **Step 7: Commit**

`git add -A; git commit -m "feat(core): decode with orientation, colour-mode handling, 512px copy"`

---

### Task 3: Features — dHash, sharpness, timestamp

**Files:**
- Create: `crates/tampi-core/src/features.rs`
- Modify: `crates/tampi-core/src/lib.rs`, `crates/tampi-core/Cargo.toml`

**Interfaces:**
- Consumes: `test_util::{edge, scene, jpeg_bytes}`, `decode::load_rgb` (Task 2)
- Produces:
```rust
pub fn dhash(img: &RgbImage) -> u64
pub fn hamming(a: u64, b: u64) -> u32
pub fn sharpness(img: &RgbImage) -> f32
pub fn exif_timestamp(bytes: &[u8]) -> Option<i64>           // DateTimeOriginal as unix seconds, read as UTC
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimestampSource { Exif, Mtime }
pub fn timestamp(bytes: &[u8], mtime: SystemTime) -> (i64, TimestampSource)
```

- [ ] **Step 1: Add dependencies**

`cargo add image_hasher@3.1 kamadak-exif@0.6; cargo add chrono@0.4 --no-default-features --features std`. Then run `cargo tree -d -p tampi-core` and confirm there is only one `image`.

- [ ] **Step 2: Write the failing tests**

```rust
// features.rs  #[cfg(test)] mod tests
use crate::{decode::load_rgb, test_util::*};
use std::time::{Duration, UNIX_EPOCH};

#[test]
fn dhash_identical_is_zero() { let a = scene(256, 256); assert_eq!(hamming(dhash(&a), dhash(&a.clone())), 0); }

#[test]
fn dhash_survives_jpeg_reencode() {
    let a = scene(256, 256);
    let b = load_rgb(&jpeg_bytes(&a, 70)).unwrap();
    assert!(hamming(dhash(&a), dhash(&b)) <= 4);
}

#[test]
fn dhash_detects_mirror() {
    let a = scene(256, 256);
    assert!(hamming(dhash(&a), dhash(&image::imageops::flip_horizontal(&a))) >= 20);
}

#[test]
fn hamming_counts_bits() { assert_eq!(hamming(0, 0xF), 4); assert_eq!(hamming(u64::MAX, 0), 64); }

#[test]
fn sharpness_flat_is_zero_and_blur_lowers_it() {
    assert_eq!(sharpness(&RgbImage::from_pixel(64, 64, Rgb([128, 128, 128]))), 0.0);
    let c = checker(128, 128, 8);
    assert!(sharpness(&c) > 2.0 * sharpness(&image::imageops::blur(&c, 2.0)));
}

#[test]
fn exif_datetime_original_is_read() {
    assert_eq!(exif_timestamp(&edge("exif_datetime.jpg")), Some(1_710_491_400));
    assert_eq!(exif_timestamp(&edge("gray.jpg")), None);
}

#[test]
fn timestamp_falls_back_to_mtime() {
    let mtime = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    assert_eq!(timestamp(&edge("gray.jpg"), mtime), (1_700_000_000, TimestampSource::Mtime));
    assert_eq!(timestamp(&edge("exif_datetime.jpg"), mtime), (1_710_491_400, TimestampSource::Exif));
}
```

- [ ] **Step 3: Run the tests and confirm they fail**

Run: `cargo test -p tampi-core features`
Expected: FAIL.

- [ ] **Step 4: Implement `features.rs`**

- `dhash`: build the hasher with `HasherConfig::new().hash_alg(HashAlg::Gradient).hash_size(8, 8).to_hasher()`, then `u64::from_be_bytes` of `hash.as_bytes()`. This is the same algorithm as imagededup's `DHash` (9×8, Lanczos, compare with the left neighbour), but the bit packing differs, so hex values from the two tools can't be compared directly.
- `sharpness`: convert with `imageops::grayscale`, apply the 4-neighbour Laplacian `up + down + left + right − 4·centre` over interior pixels, and return the population variance computed in f64. Images narrower or shorter than 3 px return `0.0`.
- `exif_timestamp`: call `exif::Reader::new().read_from_container(&mut Cursor::new(bytes))`, then read `Tag::DateTimeOriginal` from `In::PRIMARY`, then `exif::DateTime::from_ascii`, then `chrono::NaiveDate::from_ymd_opt(..).and_hms_opt(..).and_utc().timestamp()`. Any failure returns `None`.

- [ ] **Step 5: Run the tests and confirm they pass**

Run: `cargo test -p tampi-core features`
Expected: PASS.

- [ ] **Step 6: Commit**

`git add -A; git commit -m "feat(core): dhash, sharpness, EXIF timestamp"`

---

### Task 4: Preprocess, Encoder trait, GridEncoder

**Files:**
- Create: `crates/tampi-core/src/preprocess.rs`, `crates/tampi-core/src/encoder.rs`
- Modify: `crates/tampi-core/src/lib.rs`

**Interfaces:**
- Consumes: `test_util::scene` (Task 2)
- Produces:
```rust
// preprocess.rs
pub const INPUT_SIZE: u32 = 224;
pub const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
pub const STD: [f32; 3] = [0.229, 0.224, 0.225];
pub const TENSOR_LEN: usize = 3 * 224 * 224;
pub fn to_input_tensor(small: &RgbImage) -> Vec<f32>   // resize_exact 224×224 (Triangle), CHW, R plane first

// encoder.rs
pub const EMBED_DIM: usize = 384;
pub type Embedding = [f32; EMBED_DIM];
pub trait Encoder: Send {
    fn model_id(&self) -> &str;
    fn encode_batch(&mut self, inputs: &[Vec<f32>]) -> Result<Vec<Embedding>>;  // each input TENSOR_LEN; outputs L2-normalized
}
pub fn l2_normalize(v: &mut [f32])                      // a zero vector stays zero
pub fn cosine(a: &Embedding, b: &Embedding) -> f32      // dot product of normalized vectors
pub struct GridEncoder;                                 // model_id "grid-v1"
```
`GridEncoder` is a model-free stand-in for tests. It reads the tensor as 3 channels × 8 rows × 16 columns of cells (28×14 px each), takes each cell's mean (384 values), subtracts each channel's mean over its 128 cells, and L2-normalizes the result. An input whose length is not `TENSOR_LEN` returns `Error::Model`.

- [ ] **Step 1: Write the failing tests**

```rust
// preprocess.rs tests
#[test]
fn tensor_is_chw_rgb_imagenet_normalized() {
    let t = to_input_tensor(&RgbImage::from_pixel(300, 200, Rgb([255, 0, 128])));
    let plane = 224 * 224;
    assert_eq!(t.len(), TENSOR_LEN);
    assert!((t[0] - 2.248_908).abs() < 1e-4);              // (1.0 - 0.485) / 0.229
    assert!((t[plane] + 2.035_714).abs() < 1e-4);          // (0.0 - 0.456) / 0.224
    assert!((t[3 * plane - 1] - 0.426_492).abs() < 1e-4);  // (128/255 - 0.406) / 0.225
}

#[test]
fn tensor_is_row_major_and_squashed() {
    let img = RgbImage::from_fn(448, 224, |x, _| if x < 224 { Rgb([0; 3]) } else { Rgb([255; 3]) });
    let t = to_input_tensor(&img);
    assert!(t[200] > 2.0);           // R plane, y=0, x=200 → white
    assert!(t[100 * 224 + 20] < -2.0); // y=100, x=20 → black
}

// encoder.rs tests
#[test]
fn l2_normalize_unit_and_zero() {
    let mut v = [3.0f32, 4.0]; l2_normalize(&mut v);
    assert!((v[0] - 0.6).abs() < 1e-6 && (v[1] - 0.8).abs() < 1e-6);
    let mut z = [0.0f32; 4]; l2_normalize(&mut z); assert_eq!(z, [0.0; 4]);
}

#[test]
fn grid_encoder_is_deterministic_unit_and_discriminative() {
    let a = to_input_tensor(&scene(320, 240));
    let b = to_input_tensor(&image::imageops::flip_horizontal(&scene(320, 240)));
    let mut enc = GridEncoder;
    let out = enc.encode_batch(&[a.clone(), a, b]).unwrap();
    assert_eq!(out.len(), 3);
    assert!((cosine(&out[0], &out[0]) - 1.0).abs() < 1e-5);
    assert!(cosine(&out[0], &out[1]) > 0.9999);
    assert!(cosine(&out[0], &out[2]) < 0.9);
    assert_eq!(enc.model_id(), "grid-v1");
    assert!(enc.encode_batch(&[vec![0.0; 10]]).is_err());
}
```

- [ ] **Step 2: Run the tests and confirm they fail**

Run: `cargo test -p tampi-core preprocess encoder`
Expected: FAIL.

- [ ] **Step 3: Implement `to_input_tensor`, `l2_normalize`, `cosine`, `GridEncoder`**

- [ ] **Step 4: Run the tests and confirm they pass**

Run: `cargo test -p tampi-core preprocess encoder`
Expected: PASS.

- [ ] **Step 5: Commit**

`git add -A; git commit -m "feat(core): 224 input tensor, Encoder trait, GridEncoder"`

---

### Task 5: Candidate pairs and grouping

**Files:**
- Create: `crates/tampi-core/src/compare.rs`, `crates/tampi-core/src/group.rs`
- Modify: `crates/tampi-core/src/lib.rs`, `crates/tampi-core/Cargo.toml` (`cargo add rayon@1`)

**Interfaces:**
- Consumes: `Embedding`, `EMBED_DIM`, `cosine`, `l2_normalize` (Task 4); `hamming` (Task 3)
- Produces:
```rust
// compare.rs
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Thresholds { pub embed: f32, pub hash: u32 }
impl Default for Thresholds { /* embed: 0.92, hash: 4 */ }
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candidate { pub a: usize, pub b: usize, pub cosine: f32, pub hamming: u32 }   // a < b
pub fn find_candidates(embeddings: &[Embedding], hashes: &[u64], class_ids: &[u32], cross_class: bool, t: Thresholds) -> Vec<Candidate>
// group.rs
pub fn group(n: usize, candidates: &[Candidate]) -> Vec<Vec<usize>>   // groups of size ≥ 2, members ascending, groups ordered by first member
```

- [ ] **Step 1: Write the failing tests**

```rust
// compare.rs tests
fn unit(parts: &[(usize, f32)]) -> Embedding { let mut e = [0.0; EMBED_DIM]; for &(i, v) in parts { e[i] = v; } l2_normalize(&mut e); e }
fn pairs(c: &[Candidate]) -> Vec<(usize, usize)> { c.iter().map(|c| (c.a, c.b)).collect() }

#[test]
fn defaults_match_spec() { assert_eq!(Thresholds::default(), Thresholds { embed: 0.92, hash: 4 }); }

#[test]
fn cosine_rule() {
    let a = unit(&[(0, 1.0)]);
    let b = unit(&[(0, 0.95), (1, 0.312_25)]);   // cos(a,b) = 0.95
    let c = unit(&[(0, 0.90), (2, 0.435_89)]);   // cos(a,c) = 0.90, cos(b,c) = 0.855
    let h = [0u64, u64::MAX, 0x5555_5555_5555_5555];
    let got = find_candidates(&[a, b, c], &h, &[0, 0, 0], false, Thresholds::default());
    assert_eq!(pairs(&got), vec![(0, 1)]);
    assert!((got[0].cosine - 0.95).abs() < 1e-4);
    assert_eq!(got[0].hamming, 64);
}

#[test]
fn hash_rule_is_inclusive() {
    let e = [unit(&[(0, 1.0)]), unit(&[(1, 1.0)]), unit(&[(2, 1.0)])];   // orthogonal
    let h = [0u64, 0b1111, 0b1_1111_0000_0000];                         // 0–1: 4 bits, 0–2: 5, 1–2: 9
    assert_eq!(pairs(&find_candidates(&e, &h, &[0, 0, 0], false, Thresholds::default())), vec![(0, 1)]);
}

#[test]
fn classes_gate_pairs_unless_cross_class() {
    let e = unit(&[(0, 1.0)]);
    let h = [7u64; 3];
    let t = Thresholds::default();
    assert_eq!(pairs(&find_candidates(&[e, e, e], &h, &[0, 1, 1], false, t)), vec![(1, 2)]);
    assert_eq!(pairs(&find_candidates(&[e, e, e], &h, &[0, 1, 1], true, t)), vec![(0, 1), (0, 2), (1, 2)]);
}

#[test]
fn parallel_result_matches_naive_loop() {
    // 300 vectors from a fixed LCG; every 10th is followed by a near copy (+0.01 noise on 5 dims, renormalized);
    // hashes from the same LCG, 3 classes by i % 3. Expected = plain double loop applying the same rule.
}
```
Write the body of `parallel_result_matches_naive_loop` from its comment. Seed the LCG with `x = x * 6364136223846793005 + 1442695040888963407` (wrapping), starting at x = 42, and compare with both `cross_class = false` and `cross_class = true`.

```rust
// group.rs tests
fn cand(a: usize, b: usize) -> Candidate { Candidate { a, b, cosine: 1.0, hamming: 0 } }
#[test] fn chains_merge_into_one_group() { assert_eq!(group(4, &[cand(0, 1), cand(1, 2)]), vec![vec![0, 1, 2]]); }
#[test] fn disjoint_pairs_and_singletons() { assert_eq!(group(6, &[cand(4, 5), cand(0, 2)]), vec![vec![0, 2], vec![4, 5]]); }
#[test] fn no_candidates_no_groups() { assert!(group(3, &[]).is_empty()); }
```

- [ ] **Step 2: Run the tests and confirm they fail**

Run: `cargo test -p tampi-core compare group`
Expected: FAIL.

- [ ] **Step 3: Implement `find_candidates` and `group`**

`find_candidates`: `(0..n).into_par_iter().flat_map_iter(|i| ...)` over `j in i+1..n`. Skip pairs from different classes unless `cross_class`. Compute Hamming distance, then cosine, and keep the pair if either rule holds. Collect, then sort by `(a, b)`. `group`: union-find with path compression and union by size.

- [ ] **Step 4: Run the tests and confirm they pass**

Run: `cargo test -p tampi-core compare group`
Expected: PASS.

- [ ] **Step 5: Commit**

`git add -A; git commit -m "feat(core): candidate pairs and union-find grouping"`

---

### Task 6: Report types and the pipeline

**Files:**
- Create: `crates/tampi-core/src/report.rs`, `crates/tampi-core/src/pipeline.rs`
- Modify: `crates/tampi-core/src/lib.rs`, `crates/tampi-core/Cargo.toml` (`cargo add crossbeam-channel@0.5 serde_json@1`)

**Interfaces:**
- Consumes: `scan` (Task 1); `read_file`, `decode_bytes` (Task 2); `dhash`, `sharpness`, `timestamp`, `TimestampSource` (Task 3); `to_input_tensor`, `Encoder`, `GridEncoder`, `cosine` (Task 4); `find_candidates`, `Thresholds`, `group` (Task 5)
- Produces:
```rust
// pipeline.rs
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode { #[default] Fast, Background }
impl Mode {
    pub fn worker_threads(self) -> usize   // Fast: available_parallelism(), Background: 1
    pub fn intra_threads(self) -> usize    // Fast: available_parallelism(), Background: 1
    pub fn batch_size(self) -> usize       // Fast: 8, Background: 1
}
#[derive(Debug, Clone)]
pub struct RunConfig { pub root: PathBuf, pub classes: Option<Vec<String>>, pub thresholds: Thresholds, pub cross_class: bool, pub mode: Mode }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase { Scan, Encode, Compare, Group }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress { pub phase: Phase, pub done: usize, pub total: usize }
pub fn run(config: &RunConfig, encoder: &mut dyn Encoder, on_progress: &dyn Fn(Progress), cancel: &AtomicBool) -> Result<RunReport>

// report.rs  (all derive Debug, Clone, PartialEq, Serialize, Deserialize)
pub const REPORT_VERSION: u32 = 1;
pub struct RunReport { pub report_version: u32, pub tampi_version: String, pub model_id: String, pub root: String,
    pub settings: RunSettings, pub classes: Vec<ClassInfo>, pub images: Vec<ImageRecord>, pub groups: Vec<Group>,
    pub skipped: Vec<SkippedFile>, pub timings_ms: Timings }
pub struct RunSettings { pub thresholds: Thresholds, pub cross_class: bool, pub mode: Mode, pub classes: Vec<String> }
pub struct ImageRecord { pub id: usize, pub class: String, pub rel_path: String, pub width: u32, pub height: u32,
    pub file_size: u64, pub sharpness: f32, pub timestamp: i64, pub timestamp_source: TimestampSource, pub dhash: String }
pub struct Group { pub id: usize, pub cross_class: bool, pub classes: Vec<String>, pub members: Vec<usize>, pub pairs: Vec<PairScore> }
pub struct PairScore { pub a: usize, pub b: usize, pub cosine: f32, pub hamming: u32 }
pub struct Timings { pub scan: u64, pub encode: u64, pub compare: u64, pub group: u64, pub total: u64 }
pub fn dhash_hex(h: u64) -> String     // 16 lowercase hex chars
```
Field meanings:
- `ImageRecord.id` is the dense index into `images`. Images are in scan order, with skipped files removed.
- `RunSettings.classes` lists the class names actually included.
- `Group.id` is its index. `Group.classes` holds the members' class names, sorted and unique, and `cross_class = classes.len() > 1`.
- `Group.pairs` holds every member pair (a < b, sorted), not just the candidate pairs.
- `skipped` combines scan skips and decode skips, sorted by `rel_path`.
- `tampi_version = env!("CARGO_PKG_VERSION")`.

- [ ] **Step 1: Write the failing tests**

```rust
// report.rs tests
#[test] fn dhash_is_16_hex_chars() { assert_eq!(dhash_hex(0xff), "00000000000000ff"); }
#[test]
fn report_round_trips_through_json() {
    // build a RunReport with one image, one group, one skipped DecodeFailed("x"), mode Background
    // assert from_str(to_string(r)) == r; the JSON contains "\"mode\":\"background\"" and "\"kind\":\"decode_failed\""
}
```

```rust
// pipeline.rs tests
use crate::test_util::*;
use std::sync::{atomic::AtomicBool, Mutex};
fn cfg(root: &Path) -> RunConfig { RunConfig { root: root.into(), classes: None, thresholds: Thresholds::default(), cross_class: false, mode: Mode::Fast } }
fn run_grid(c: &RunConfig) -> Result<RunReport> { run(c, &mut GridEncoder, &|_| {}, &AtomicBool::new(false)) }
fn groups_as_paths(r: &RunReport) -> Vec<Vec<String>> {
    r.groups.iter().map(|g| g.members.iter().map(|&i| r.images[i].rel_path.clone()).collect()).collect()
}
// distinct test images: A = scene(320,240), B = flip_horizontal(A), C = checker(320,240,40)

#[test]
fn groups_exact_copies_within_class() {
    let d = tempfile::tempdir().unwrap(); let a = scene(320, 240);
    write_png(d.path(), "a/one.png", &a); write_png(d.path(), "a/one_copy.png", &a);
    write_png(d.path(), "a/two.png", &image::imageops::flip_horizontal(&a));
    let r = run_grid(&cfg(d.path())).unwrap();
    assert_eq!(groups_as_paths(&r), vec![vec!["a/one.png", "a/one_copy.png"]]);
    assert_eq!(r.groups[0].pairs, vec![PairScore { a: 0, b: 1, cosine: r.groups[0].pairs[0].cosine, hamming: 0 }]);
    assert!(!r.groups[0].cross_class);
    assert_eq!((r.images.len(), r.model_id.as_str()), (3, "grid-v1"));
}

#[test]
fn corrupt_file_is_skipped_and_run_continues() {
    // a/one.png = A, a/one_copy.png = A, a/broken.jpg = b"garbage"
    // → images.len() == 2; skipped == [SkippedFile { rel_path: "a/broken.jpg", reason: DecodeFailed(_) }]; groups.len() == 1
}

#[test]
fn cross_class_groups_only_when_enabled() {
    // a/x.png = A, b/x.png = A
    // default → groups empty; cross_class: true → one group, cross_class == true, classes == ["a", "b"]
}

#[test]
fn class_selection_is_respected() {
    // a/x.png = A, a/x2.png = A, b/y.png = C; classes: Some(vec!["b"])
    // → images == [b/y.png]; groups empty; classes counts == [("a", 2), ("b", 1)]; settings.classes == ["b"]
}

#[test]
fn background_mode_gives_same_groups_as_fast() {
    // a/one = A, a/one_copy = A, a/two = B, a/three = C, a/three_copy = C, b/four = A
    // expected for both modes: [["a/one.png","a/one_copy.png"], ["a/three.png","a/three_copy.png"]]
}

#[test]
fn empty_root_gives_empty_report() {
    let d = tempfile::tempdir().unwrap();
    let r = run_grid(&cfg(d.path())).unwrap();
    assert!(r.images.is_empty() && r.groups.is_empty() && r.classes.is_empty());
}

#[test]
fn cancel_before_start_returns_cancelled() {
    let d = tempfile::tempdir().unwrap();
    assert!(matches!(run(&cfg(d.path()), &mut GridEncoder, &|_| {}, &AtomicBool::new(true)), Err(Error::Cancelled)));
}

#[test]
fn cancel_during_encode_stops_cleanly() {
    // 20 copies of A in class a; on_progress sets the flag once an Encode event has done >= 2
    // → Err(Error::Cancelled), and the test returns (no deadlock)
}

#[test]
fn progress_reaches_total_and_phases_are_ordered() {
    // 3 images; collect events in a Mutex<Vec<Progress>>
    // first-seen phase order == [Scan, Encode, Compare, Group]; the last Encode event has done == total == 3
}

#[test]
fn mode_settings_match_spec() {
    assert_eq!((Mode::Background.worker_threads(), Mode::Background.intra_threads(), Mode::Background.batch_size()), (1, 1, 1));
    let n = std::thread::available_parallelism().unwrap().get();
    assert_eq!((Mode::Fast.worker_threads(), Mode::Fast.intra_threads(), Mode::Fast.batch_size()), (n, n, 8));
}
```
Tests with a commented body are written out from their comment, using the helpers above.

- [ ] **Step 2: Run the tests and confirm they fail**

Run: `cargo test -p tampi-core report pipeline`
Expected: FAIL.

- [ ] **Step 3: Implement `report.rs` and `run` in `pipeline.rs`**

The concurrency shape of `run` is not determined by its signature, so it is fixed here:
```
check cancel → Err(Cancelled)
progress(Scan 0/1); scan(root, classes); progress(Scan 1/1)
pool = rayon::ThreadPoolBuilder::new().num_threads(mode.worker_threads()).build()
(tx, rx) = crossbeam_channel::bounded(2 * mode.batch_size())
std::thread::scope(|s| {
  s.spawn(|| pool.install(|| entries.par_iter().enumerate().for_each_with(tx, |tx, (i, e)| {
      if cancel or stop flag set → return
      tx.send((i, analyze(e))).ok();   // analyze: read_file → decode_bytes → dhash/sharpness/timestamp on .small → to_input_tensor;
  })));                                 // the full-res buffer and bytes are dropped before send; errors → SkipReason
  consumer on the calling thread: for (i, res) in rx { record; push tensor into batch; flush with encoder.encode_batch at batch_size;
      progress(Encode done/total); if cancel → set stop flag, drop rx, break }
  flush the final partial batch; an encoder error sets the stop flag and is returned after the scope
})
if cancelled → Err(Cancelled)
build dense images + embeddings in scan order; pool.install(|| find_candidates(..)); progress(Compare 1/1)
group(..); build Group records with all member pairs; progress(Group 1/1); fill Timings
```
`read_file` errors become `SkipReason::Unreadable(msg)`. `decode_bytes` errors become `SkipReason::DecodeFailed(msg)`.

- [ ] **Step 4: Run the tests and confirm they pass**

Run: `cargo test -p tampi-core`
Expected: PASS, with no test hanging.

- [ ] **Step 5: Commit**

`git add -A; git commit -m "feat(core): pipeline with bounded decode→encode channel, JSON report types"`

---

### Task 7: Synthetic near-duplicates and `tampi-bench synth`

**Files:**
- Create: `crates/tampi-core/src/synth.rs`, `crates/tampi-core/src/bin/tampi-bench.rs`, `crates/tampi-core/tests/common/mod.rs`, `crates/tampi-core/tests/cli.rs`
- Modify: `crates/tampi-core/src/lib.rs`, `crates/tampi-core/Cargo.toml` (`cargo add imageproc@0.27 --no-default-features`, `cargo add clap@4 --features derive`)

**Interfaces:**
- Consumes: `read_file`, `load_rgb` (Task 2); `SUPPORTED_EXTENSIONS` (Task 1)
- Produces:
```rust
// synth.rs
pub const FAMILY_SEP: &str = "__";
#[derive(Debug, Clone, PartialEq)]
pub enum Variant { Translate { dx_pct: f32 }, Crop { pct: f32 }, Jpeg { quality: u8 }, Brightness { pct: f32 }, Rotate { deg: f32 }, ExactCopy }
impl Variant { pub fn tag(&self) -> String }
pub fn standard_variants() -> Vec<Variant>
pub fn apply(img: &RgbImage, v: &Variant) -> RgbImage            // Jpeg and ExactCopy return a clone
pub fn write_family(src: &Path, out_dir: &Path) -> Result<Vec<PathBuf>>
pub fn synth_dir(input: &Path, output: &Path) -> Result<usize>     // supported images directly in `input`, sorted; returns family count
// tests/common/mod.rs (#![allow(dead_code)])
pub fn workspace() -> PathBuf                                    // CARGO_MANIFEST_DIR/../..
pub fn model_path() -> Option<PathBuf>                           // $TAMPI_MODEL or <workspace>/models/dinov3-vits16.onnx;
                                                                 // missing + TAMPI_REQUIRE_MODEL=1 → panic; missing otherwise → eprintln "SKIP" + None
pub fn write_scene_png(path: &Path, mirrored: bool)              // same pixels as test_util::scene(320, 240)
```
`standard_variants()` uses the extreme values of §9.1's ranges, in this order: `Translate{0.05}`, `Crop{0.08}`, `Jpeg{70}`, `Brightness{0.10}`, `Brightness{-0.10}`, `Rotate{3.0}`, `Rotate{-3.0}`, `ExactCopy`.

How each variant transforms the image:
- `Translate` shifts right by `round(dx_pct·w)` px and fills the vacated strip by repeating column 0.
- `Crop` removes `pct/2` of the width and height from each side, keeping the cropped size.
- `Brightness` multiplies each channel by `1+pct`, rounds and clamps.
- `Rotate` uses `imageproc::geometric_transformations::rotate_about_center` with `Interpolation::Bilinear` and black fill.

How `write_family` writes its files:
- It writes `<stem>.<ext>` and `<stem>__copy.<ext>` as byte copies of the source, `<stem>__jpeg70.jpg` from the decoded pixels, and every other variant as JPEG q95 named `<stem>__<tag>.jpg`.
- It never overwrites: it uses `create_new` and returns `Error::Io` if a file exists.

- [ ] **Step 1: Write the failing tests**

```rust
// synth.rs tests
use crate::test_util::*;
#[test]
fn standard_variants_are_spec_extremes() {
    let tags: Vec<String> = standard_variants().iter().map(|v| v.tag()).collect();
    assert_eq!(tags, ["translate5", "crop8", "jpeg70", "bright_p10", "bright_m10", "rot_p3", "rot_m3", "copy"]);
}
#[test]
fn geometry_of_variants() {
    let img = scene(1000, 500);
    let t = apply(&img, &Variant::Translate { dx_pct: 0.05 });
    assert_eq!(t.dimensions(), (1000, 500));
    assert_eq!(t.get_pixel(50, 10), img.get_pixel(0, 10));
    assert_eq!(t.get_pixel(0, 10), img.get_pixel(0, 10));
    assert_eq!(apply(&img, &Variant::Crop { pct: 0.08 }).dimensions(), (920, 460));
    assert_eq!(apply(&img, &Variant::Rotate { deg: 3.0 }).dimensions(), (1000, 500));
}
#[test]
fn brightness_scales_and_clamps() {
    let img = RgbImage::from_pixel(4, 4, Rgb([100, 200, 250]));
    assert_eq!(apply(&img, &Variant::Brightness { pct: 0.10 }).get_pixel(0, 0).0, [110, 220, 255]);
    assert_eq!(apply(&img, &Variant::Brightness { pct: -0.10 }).get_pixel(0, 0).0, [90, 180, 225]);
}
#[test]
fn write_family_writes_nine_files_and_never_overwrites() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("in/leaf.png");
    write_png(d.path(), "in/leaf.png", &scene(320, 240));
    let out = d.path().join("out");
    assert_eq!(write_family(&src, &out).unwrap().len(), 9);
    let original = std::fs::read(&src).unwrap();
    assert_eq!(std::fs::read(out.join("leaf.png")).unwrap(), original);
    assert_eq!(std::fs::read(out.join("leaf__copy.png")).unwrap(), original);
    assert!(out.join("leaf__rot_m3.jpg").exists());
    assert!(write_family(&src, &out).is_err());
}
```
```rust
// tests/cli.rs
mod common;
#[test]
fn synth_cli_writes_families() {
    let d = tempfile::tempdir().unwrap();
    common::write_scene_png(&d.path().join("in/a.png"), false);
    common::write_scene_png(&d.path().join("in/b.png"), true);
    let out = d.path().join("out");
    let st = std::process::Command::new(env!("CARGO_BIN_EXE_tampi-bench"))
        .arg("synth").arg(d.path().join("in")).arg(&out).status().unwrap();
    assert!(st.success());
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 18);
}
```

- [ ] **Step 2: Run the tests and confirm they fail**

Run: `cargo test -p tampi-core synth; cargo test -p tampi-core --test cli`
Expected: FAIL.

- [ ] **Step 3: Implement `synth.rs` and the `synth` subcommand**

`tampi-bench synth <INPUT_DIR> <OUTPUT_DIR>` uses a clap derive `enum Command { Synth { input, output }, .. }`. On success it prints `wrote N families (9 files each) to <OUTPUT_DIR>`; on error it prints `error: {e}` to stderr and exits with code 1.

- [ ] **Step 4: Run the tests and confirm they pass**

Run: `cargo test -p tampi-core`
Expected: PASS.

- [ ] **Step 5: Commit**

`git add -A; git commit -m "feat(bench): synthetic near-duplicate generator and synth command"`

---

### Task 8: Model export, source fixtures, reference embeddings

**Needs P2 and P3.** Stop and ask the owner if either is missing.

**Files:**
- Modify: `scripts/make_fixtures.py` (add the `source` subcommand), `fixtures/README.md`
- Create: `scripts/export_onnx.py`, `fixtures/source/src01.jpg … srcNN.jpg`, `fixtures/reference_embeddings.json`

**Interfaces:**
- Consumes: the preprocessing rules from Global Constraints and Decisions (they must match `decode_bytes` and `to_input_tensor` exactly)
- Produces: `models/dinov3-vits16.onnx` (gitignored, about 87 MB), which satisfies the ONNX contract. Also `fixtures/reference_embeddings.json` with the shape `{"model_id": "dinov3-vits16-cls-v1", "preprocess": "exif_transpose>flatten_white>fit512_bilinear>224_bilinear>imagenet", "embeddings": {"src01.jpg": [384 floats], ...}}`, holding L2-normalized PyTorch outputs.

- [ ] **Step 1: Add `make_fixtures.py source <photos_dir> <out_dir>`**

For each `.jpg/.jpeg/.png` in `photos_dir` (sorted), apply `ImageOps.exif_transpose`, convert to RGB, `thumbnail((640, 640), LANCZOS)`, and save as `srcNN.jpg` (q90, saved without EXIF). This strips GPS data, and the owner's filenames are not reused. Assert at least 10 inputs, that each output is under 200 KB, and that `Image.open(out).getexif()` is empty. Append to `fixtures/README.md`: "`source/` — photos by the project owner, license: CC0 unless the owner says otherwise."

Run: `uv run scripts/make_fixtures.py source <P3 folder> fixtures/source`
Expected: `wrote N source fixtures` with N ≥ 10.

- [ ] **Step 2: Write `scripts/export_onnx.py`**

Use uv inline metadata: `requires-python = ">=3.10,<3.13"`, dependencies `torch==2.8.*`, `transformers>=4.56,<5`, `onnx>=1.16`, `onnxruntime>=1.19`, `pillow>=10`, `numpy`. CLI: `--out PATH --fixtures DIR [--reference PATH]`. When `--reference` is omitted, the script validates but writes no reference file (CI uses this).

1. Load `AutoModel.from_pretrained("facebook/dinov3-vits16-pretrain-lvd1689m")`, call `.eval()`, use float32.
2. Wrap it in a module whose `forward(pixel_values)` returns `model(pixel_values=pixel_values).last_hidden_state[:, 0, :]`.
3. Export with `torch.onnx.export(wrapper, torch.zeros(2, 3, 224, 224), out, input_names=["pixel_values"], output_names=["cls"], dynamic_axes={"pixel_values": {0: "batch"}, "cls": {0: "batch"}}, opset_version=17, dynamo=False, do_constant_folding=True)`.
4. Run `onnx.load` → `onnx.helper.set_model_props(m, {"tampi_model_id": "dinov3-vits16-cls-v1", "source": "facebook/dinov3-vits16-pretrain-lvd1689m"})` → `onnx.checker.check_model` → `onnx.save`.
5. Preprocess every fixture with this function. Parity with Rust depends on it, so it is pinned:
```python
def preprocess(path):
    img = ImageOps.exif_transpose(Image.open(path))
    if img.mode in ("RGBA", "LA") or (img.mode == "P" and "transparency" in img.info):
        rgba = img.convert("RGBA")
        img = Image.alpha_composite(Image.new("RGBA", rgba.size, (255, 255, 255, 255)), rgba)
    img = img.convert("RGB")
    w, h = img.size
    if max(w, h) > 512:
        s = 512 / max(w, h)
        img = img.resize((512, max(1, math.floor(h * s + 0.5))) if w >= h else (max(1, math.floor(w * s + 0.5)), 512), Image.BILINEAR)
    img = img.resize((224, 224), Image.BILINEAR)
    x = (np.asarray(img, dtype=np.float32) / 255.0 - MEAN) / STD
    return x.transpose(2, 0, 1)
```
6. Run the checks, print each one, and exit 1 if any fails:
   - `pooler_output` vs `last_hidden_state[:, 0]`: max abs diff ≤ 1e-5
   - ONNX Runtime (CPU) vs PyTorch, all fixtures in one batch: min cosine ≥ 0.9999, with N ≥ 10 (the M0 done-criterion)
   - ONNX batch vs one image at a time: min cosine ≥ 0.99999
7. Write the reference JSON from the PyTorch outputs, L2-normalized, keyed by filename.

- [ ] **Step 3: Run the export and confirm the checks pass**

Run: `uv run scripts/export_onnx.py --out models/dinov3-vits16.onnx --fixtures fixtures/source --reference fixtures/reference_embeddings.json`
Expected: three `CHECK ... ok` lines, then `PASS`. The ONNX file is about 87 MB.

- [ ] **Step 4: Confirm the weights are ignored by git**

Run: `git check-ignore models/dinov3-vits16.onnx`
Expected: prints `models/dinov3-vits16.onnx`.

- [ ] **Step 5: Commit**

`git add scripts fixtures; git commit -m "feat(model): DINOv3 ONNX export with validation, fixtures, reference embeddings"`

---

### Task 9: ONNX encoder and Rust ↔ PyTorch parity

**Files:**
- Create: `crates/tampi-core/src/onnx.rs`, `crates/tampi-core/tests/onnx_parity.rs`
- Modify: `crates/tampi-core/src/lib.rs`, `crates/tampi-core/Cargo.toml` (`cargo add ort@=2.0.0-rc.15`)

**Interfaces:**
- Consumes: `Encoder`, `Embedding`, `l2_normalize`, `cosine` (Task 4); `TENSOR_LEN`, `to_input_tensor` (Task 4); `read_file`, `decode_bytes` (Task 2); `common::{workspace, model_path}` (Task 7); the model and reference from Task 8
- Produces:
```rust
pub const MODEL_ID: &str = "dinov3-vits16-cls-v1";
pub const MODEL_ID_KEY: &str = "tampi_model_id";
pub const INPUT_NAME: &str = "pixel_values";
pub const OUTPUT_NAME: &str = "cls";
pub struct OnnxEncoder { /* ort Session + model_id */ }
impl OnnxEncoder { pub fn new(model_path: &Path, intra_threads: usize) -> Result<Self> }
impl Encoder for OnnxEncoder { /* model_id from metadata; encode_batch → [n,3,224,224] in, [n,384] out, then l2_normalize */ }
```
Errors from `new`:
- A missing file gives `Error::Model("model not found: <path>; run scripts/export_onnx.py")`.
- If `session.metadata()?.custom(MODEL_ID_KEY)` returns `None`, the result is `Error::Model("missing tampi_model_id metadata; re-export with scripts/export_onnx.py")`.

- [ ] **Step 1: Write the failing tests**

```rust
// tests/onnx_parity.rs
mod common;
use common::{model_path, workspace};
use tampi_core::{decode::*, encoder::*, onnx::*, preprocess::*};

#[derive(serde::Deserialize)]
struct Reference { model_id: String, embeddings: std::collections::BTreeMap<String, Vec<f32>> }
fn reference() -> Reference { serde_json::from_str(&std::fs::read_to_string(workspace().join("fixtures/reference_embeddings.json")).unwrap()).unwrap() }
fn tensor(name: &str) -> Vec<f32> { to_input_tensor(&decode_bytes(&read_file(&workspace().join("fixtures/source").join(name)).unwrap()).unwrap().small) }

#[test]
fn missing_model_is_a_model_error() {
    assert!(matches!(OnnxEncoder::new(std::path::Path::new("no-such-model.onnx"), 1), Err(tampi_core::Error::Model(_))));
}

#[test]
fn model_id_comes_from_metadata() {
    let Some(p) = model_path() else { return };
    assert_eq!(OnnxEncoder::new(&p, 1).unwrap().model_id(), "dinov3-vits16-cls-v1");
}

#[test]
fn rust_embeddings_match_pytorch_reference() {
    let Some(p) = model_path() else { return };
    let r = reference();
    assert_eq!(r.model_id, MODEL_ID);
    assert!(r.embeddings.len() >= 10);
    let mut enc = OnnxEncoder::new(&p, 2).unwrap();
    for (name, want) in &r.embeddings {
        let got = enc.encode_batch(&[tensor(name)]).unwrap();
        let c: f32 = got[0].iter().zip(want).map(|(a, b)| a * b).sum();
        assert!(c >= 0.995, "{name}: cosine {c}");
    }
}

#[test]
fn batch_size_does_not_change_embeddings() {
    let Some(p) = model_path() else { return };
    let names: Vec<String> = reference().embeddings.keys().take(8).cloned().collect();
    let tensors: Vec<Vec<f32>> = names.iter().map(|n| tensor(n)).collect();
    let mut enc = OnnxEncoder::new(&p, 2).unwrap();
    let batched = enc.encode_batch(&tensors).unwrap();
    for (i, t) in tensors.iter().enumerate() {
        let single = enc.encode_batch(std::slice::from_ref(t)).unwrap();
        assert!(cosine(&batched[i], &single[0]) >= 0.99999, "{}", names[i]);
    }
}
```

- [ ] **Step 2: Run the tests and confirm they fail**

Run: `cargo test -p tampi-core --test onnx_parity`
Expected: FAIL to compile (`onnx` module missing).

- [ ] **Step 3: Implement `OnnxEncoder`**

Follow the `ort` rc.15 docs:
- Build the session with `Session::builder` → `with_intra_threads(intra_threads)` → `commit_from_file`.
- Build the input with `Tensor::from_array(([n, 3, 224, 224], data))`.
- Extract the output with `try_extract_tensor::<f32>()` and check that its shape is `[n, 384]`.

Use ort's default features. If a test exe fails to start because `onnxruntime.dll`/`.dylib` is missing, add the `copy-dylibs` feature and note it for M5 packaging.

- [ ] **Step 4: Run the tests and confirm they pass**

Run: `cargo test -p tampi-core --test onnx_parity -- --nocapture`
Expected: PASS, with no `SKIP` lines (the model is present).

If the parity cosine falls below 0.995:
- First check `decode_bytes` against the Python `preprocess`: dimensions, rounding, orientation, and channel order.
- Do not lower the bound.

- [ ] **Step 5: Commit**

`git add -A; git commit -m "feat(core): ONNX encoder with metadata check, parity and batch-invariance tests"`

---

### Task 10: `tampi-bench run`, peak memory, synthetic grouping (§9.1)

**Files:**
- Create: `crates/tampi-core/src/mem.rs`, `crates/tampi-core/tests/synth_grouping.rs`
- Modify: `crates/tampi-core/src/bin/tampi-bench.rs`, `crates/tampi-core/tests/cli.rs`, `crates/tampi-core/src/lib.rs`, `crates/tampi-core/Cargo.toml` (`windows-sys` with `Win32_System_ProcessStatus`, `Win32_System_Threading`, `Win32_Foundation` for `cfg(windows)`; `libc` for `cfg(target_os = "macos")`)

**Interfaces:**
- Consumes: `run`, `RunConfig`, `Mode`, `Progress`, `Phase`, `RunReport` (Task 6); `Thresholds` (Task 5); `OnnxEncoder` (Task 9); `synth_dir`, `FAMILY_SEP` (Task 7); `common::*` (Task 7)
- Produces:
```rust
// mem.rs
pub fn peak_rss_bytes() -> Option<u64>   // Windows: PeakWorkingSetSize; macOS: getrusage ru_maxrss (bytes); else None
```
How `tampi-bench run` behaves:
```
tampi-bench run <ROOT> [--model PATH] [--mode fast|background] [--t-embed F] [--t-hash N]
                       [--cross-class] [--class NAME]... [--out FILE]
```
- `--model` defaults to `$TAMPI_MODEL`, then `models/dinov3-vits16.onnx`. `--t-embed` defaults to 0.92 and must be in [-1, 1]. `--t-hash` defaults to 4 and must be in 0..=64. `--out` defaults to stdout.
- The JSON report is pretty-printed. The encoder is built with `OnnxEncoder::new(&model, mode.intra_threads())`.
- Progress goes to stderr: one line per phase change, plus an encode line at every 5% (`encode 412/1000 (41%) eta 38s`, where ETA = elapsed / done × remaining).
- The final stderr line is `done: {images} images, {groups} groups, {skipped} skipped, {secs:.1}s, peak {MB} MB`.
- Errors print `error: {e}` and exit with code 1.

- [ ] **Step 1: Write the failing tests**

```rust
// mem.rs tests
#[cfg(any(windows, target_os = "macos"))]
#[test] fn peak_rss_is_reported() { assert!(peak_rss_bytes().unwrap() > 1_000_000); }
```
```rust
// tests/cli.rs (append)
#[test]
fn run_without_model_fails_with_hint() {
    let d = tempfile::tempdir().unwrap();
    common::write_scene_png(&d.path().join("a/x.png"), false);
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_tampi-bench"))
        .arg("run").arg(d.path()).args(["--model", "no-such-model.onnx"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("export_onnx.py"));
}

#[test]
fn run_writes_report_json() {
    let Some(model) = common::model_path() else { return };
    let d = tempfile::tempdir().unwrap();
    common::write_scene_png(&d.path().join("ds/a/x.png"), false);
    std::fs::copy(d.path().join("ds/a/x.png"), d.path().join("ds/a/x_copy.png")).unwrap();
    common::write_scene_png(&d.path().join("ds/a/y.png"), true);
    let report = d.path().join("report.json");
    let st = std::process::Command::new(env!("CARGO_BIN_EXE_tampi-bench"))
        .arg("run").arg(d.path().join("ds")).arg("--model").arg(&model).arg("--out").arg(&report).status().unwrap();
    assert!(st.success());
    let r: tampi_core::report::RunReport = serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    assert_eq!((r.images.len(), r.model_id.as_str()), (3, "dinov3-vits16-cls-v1"));
    let g = r.groups.iter().find(|g| g.members.iter().any(|&i| r.images[i].rel_path == "a/x.png")).expect("x in a group");
    assert!(g.members.iter().any(|&i| r.images[i].rel_path == "a/x_copy.png"));
}
```
```rust
// tests/synth_grouping.rs — §9.1 acceptance criterion
mod common;
#[test]
fn every_synthetic_variant_groups_with_its_source() {
    let Some(model) = common::model_path() else { return };
    let out = tempfile::tempdir().unwrap();
    let families = tampi_core::synth::synth_dir(&common::workspace().join("fixtures/source"), out.path()).unwrap();
    assert!(families >= 10);
    let mode = tampi_core::pipeline::Mode::Fast;
    let mut enc = tampi_core::onnx::OnnxEncoder::new(&model, mode.intra_threads()).unwrap();
    let cfg = tampi_core::pipeline::RunConfig { root: out.path().into(), classes: None, thresholds: Default::default(), cross_class: false, mode };
    let r = tampi_core::pipeline::run(&cfg, &mut enc, &|_| {}, &Default::default()).unwrap();
    // family key = file stem before FAMILY_SEP. For each family, every member id must share one group;
    // on failure, name the variant that fell out and its cosine/hamming to the source (from Group.pairs, or "not grouped").
    // Then eprintln how many groups contain more than one family: purity is reported, not asserted
    // (§9.1: synthetic data cannot choose thresholds).
}
```
The `every_synthetic_variant_groups_with_its_source` body is written out from its comment.

- [ ] **Step 2: Run the tests and confirm they fail**

Run: `cargo test -p tampi-core`
Expected: FAIL (`mem` module and `run` subcommand missing).

- [ ] **Step 3: Implement `mem.rs` and the `run` subcommand**

- [ ] **Step 4: Run all tests and confirm they pass**

Run: `cargo test -p tampi-core -- --nocapture`
Expected: PASS, with no `SKIP` lines. `synth_grouping` prints the purity count.

- [ ] **Step 5: Commit**

`git add -A; git commit -m "feat(bench): run command with JSON output; synthetic grouping test"`

---

### Task 11: CI

**Needs P4.** If there's no GitHub repo yet, commit the workflow and leave Step 3 for when it exists.

**Files:**
- Create: `.github/workflows/ci.yml`

**Interfaces:**
- Consumes: `cargo test`, `scripts/export_onnx.py` without `--reference` (Task 8), `TAMPI_REQUIRE_MODEL` (Task 7)
- Produces: one green check for every push and pull request

- [ ] **Step 1: Write `ci.yml`**

- Trigger on `push` and `pull_request`. Run the matrix `os: [windows-latest, macos-14]`, with `env: HF_TOKEN: ${{ secrets.HF_TOKEN }}`.
- Steps:
  1. checkout
  2. `dtolnay/rust-toolchain@stable` with `rustfmt, clippy`
  3. `Swatinem/rust-cache@v2`
  4. `astral-sh/setup-uv` (current major)
  5. `actions/cache` restoring `models/`, with key `onnx-${{ runner.os }}-${{ hashFiles('scripts/export_onnx.py') }}`
  6. Only when `env.HF_TOKEN != ''` and the cache missed, run `uv run scripts/export_onnx.py --out models/dinov3-vits16.onnx --fixtures fixtures/source`
  7. `cargo fmt --all --check`
  8. `cargo clippy --all-targets -- -D warnings`
  9. In a `shell: bash` step, run `if [ -n "$HF_TOKEN" ]; then export TAMPI_REQUIRE_MODEL=1; fi; cargo test --all-targets`
- Forks get no secret, so they skip the model-backed tests. Everything else still runs, including `library_code_never_hard_deletes`.

- [ ] **Step 2: Commit**

`git add .github; git commit -m "ci: test on Windows and macOS with model export"`

- [ ] **Step 3: Verify on GitHub**

Run: `git push`, then `gh run watch`
Expected: both jobs pass, and the test log has no `SKIP: model not found` lines.

---

### Task 12: 1k-image benchmark

**Needs P5.**

**Files:**
- Create: `docs/benchmarks.md`

**Interfaces:**
- Consumes: `tampi-bench run` (Task 10)
- Produces: the first numbers recorded against SPEC §8

- [ ] **Step 1: Build a release binary**

Run: `cargo build --release -p tampi-core --bin tampi-bench`
Expected: the build finishes and `target/release/tampi-bench.exe` exists.

- [ ] **Step 2: Run Fast mode twice, then Background once**

Run: `target\release\tampi-bench.exe run <P5> --out <scratchpad>\fast-1.json`, then the same again as `fast-2.json`, then `--mode background --out <scratchpad>\bg.json`.
Expected: each run ends with a `done:` line, and the report's `images.len()` is at least 1000. Reports stay outside the repo.

While the Background run is going, check in Task Manager that tampi-bench uses about one core. If it uses more, ONNX Runtime is ignoring `with_intra_threads` (OpenMP build): record that in the doc as an M4 item.

- [ ] **Step 3: Write `docs/benchmarks.md`**

Make a table with these columns: date, machine (i7-6700HQ 4C/8T, 16 GB, Windows 10), images, mode, run (1st/2nd), wall s, scan/encode/compare/group ms, peak MB, groups, skipped. Add a column with the §8 target for each row: Fast peak ≤ 400 MB, Background peak ≤ 250 MB, and "1k cold Fast ≤ 60 s" (M1-only). Leave an empty row for the owner's Mac M1 with the exact command to run there. Write gaps down as M4 items, and don't tune anything here.

- [ ] **Step 4: Commit**

`git add docs/benchmarks.md; git commit -m "docs: M0 benchmark on 1k images"`
