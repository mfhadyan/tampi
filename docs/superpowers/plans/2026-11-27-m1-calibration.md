# Tampi M1 — Calibration Harness and imagededup Comparison Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Choose the Strict / Balanced / Loose thresholds from the owner's labelled real pairs (Balanced at precision ≥ 0.95), make them the product defaults, compare Tampi with imagededup on the same pairs, and record everything in `docs/benchmarks.md`.

**Architecture:** M0's per-image work (decode → features → encode) is pulled out of `pipeline::run` into a reusable `extract_features`. Three new `tampi-bench` commands use it:
- `pairs-suggest` proposes pairs from the owner's dataset and writes a local labelling page;
- `calibrate` sweeps both thresholds over the labelled pairs and picks the presets with fixed rules;
- `compare-imagededup` runs a pinned imagededup through a Python script and scores both tools on the same pairs.

The chosen presets live as constants in `tampi-core`. A test ties those constants to the committed calibration record.

**Tech Stack:** Rust (as M0: `tampi-core`, `ort` =2.0.0-rc.15, `rayon`, `serde_json`, `clap` 4). Python via `uv`, with `imagededup==0.3.3` (verified on Python 3.12 and torch 2.15 CPU on 2026-11-27).

**Spec:** `SPEC.md`. This plan implements milestone M1 (§11) and the §9.2 calibration, and uses §6.4, §6.5, §8 and §13. It builds on M0 (`docs/superpowers/plans/2026-11-27-m0-core-pipeline.md`, merged as PR #2) and on the M0 findings in `docs/benchmarks.md`.

## Global Constraints

- Tampi never hard-deletes a file. `tests/no_hard_delete.rs` must keep passing.
- None of the new commands may move or modify a file inside a dataset root. They write only to the output folder they are given, and they refuse an output folder inside the root.
- Real calibration images live in `calibration/images/` and are never committed (already gitignored). `calibration/pairs.csv` holds the labels: `path_a, path_b, label`, with label ∈ {`dup`, `not_dup`} and paths relative to `calibration/images/`.
- "If `calibration/images/` or `pairs.csv` is missing, stop and ask the owner. Never invent labels or substitute other images for threshold selection." (§9.2)
- "Balanced is chosen for precision ≥ 0.95." (§9.2) Precision on the calibration set at Balanced must be ≥ 0.95, and recall is reported. (§13)
- Synthetic data (§9.1) is never used to choose thresholds.
- A pair is a candidate when `cosine ≥ T_embed` OR `hamming ≤ T_hash` (§6.4). Calibration scores pairs with exactly this rule.
- UI sensitivity presets are **Strict / Balanced (default) / Loose**, plus an "Advanced" numeric field (§6.4).
- No network calls at runtime. The Python comparison is a development tool and may download packages and model weights.
- The model ID is `dinov3-vits16-cls-v1`. Presets are only valid for that model, so the calibration record stores it.
- Platforms: Windows 10/11 x64 and macOS 12+. Never build paths by joining strings with a separator. Paths stored in CSV, JSON or HTML always use `/`.
- On this Windows machine, `uv` installs sometimes fail with "os error 32" (a file locked by antivirus). Retry with `UV_LINK_MODE=copy`.

## Review Focus

1. **`pairs.csv` saved from Excel or Notepad on Windows.** The file may have a UTF-8 BOM, CRLF line endings, `\` in paths, extra spaces, or upper-case labels. It must parse, or fail naming the line. Tested by Task 2 `parse_pairs_accepts_windows_csv` and `parse_pairs_rejects_with_line_numbers`.
2. **Class names with spaces** (`Brown spot`, `Rice Tungro`) must work in the labelling page's image links and in the CSV round-trip. Tested by Task 4 `label_page_encodes_paths_with_spaces`.
3. **A labelled image that is missing, renamed, or fails to decode.** `calibrate` must fail and name it, never drop the pair silently, because a dropped pair changes precision and recall. Tested by Task 2 `resolve_pairs_names_missing_images` and Task 3 `calibrate_rejects_pairs_with_missing_images`.
4. **`pairs-suggest` run against the real dataset** must leave every dataset file untouched and must not overwrite an earlier labelling session. Tested by Task 4 `pairs_suggest_copies_and_never_touches_the_dataset`.
5. **Chaining.** A preset that looks precise pair by pair can still put a labelled hard negative into one group through a chain of neighbours. M0 saw a 488-image chain on Blast. This must be measured and reported per preset. Tested by Task 2 `chained_negatives_counts_pairs_joined_through_a_chain`.

## Decisions this plan adds to the spec

- **Shared feature extraction.** `pipeline::extract_features` runs M0's decode pool, bounded channel and batched encoder over any list of `ImageEntry`. `run`, `calibrate`, `pairs-suggest` and `compare-imagededup` all use it, so every command computes features the same way.
- **Sweep grid.**
  - `T_embed` takes the 59 values from 0.700 to 0.990 in steps of 0.005. Each value is computed as `(700 + 5k) as f32 / 1000.0`, so test scores built the same way compare exactly.
  - `T_hash` takes 0..=12.
  - Every grid point is scored with the §6.4 rule over all labelled pairs.
- **Preset rules.** These are deterministic. All precision floors are checked in integer arithmetic (`100·tp ≥ p·(tp+fp)`).
  - **Balanced:** among points with precision ≥ 0.95 and recall > 0, take the one with the highest recall. Break ties by higher precision, then higher `T_embed`, then lower `T_hash`. If no point qualifies, calibration fails. That is the §9.2 cue for the patch-token stage, and it is the owner's decision.
  - **Strict:** among points with `T_embed ≥ Balanced.T_embed`, `T_hash ≤ Balanced.T_hash`, zero false positives and recall > 0, take the best by the same order. If none exists, Strict equals Balanced, and the record says so.
  - **Loose:** among points with `T_embed ≤ Balanced.T_embed`, `T_hash ≥ Balanced.T_hash` and precision ≥ 0.85, take the best by the same order. Balanced itself always qualifies.
  - So the presets nest: Strict's candidates ⊆ Balanced's ⊆ Loose's.
- **Minimum labels:** at least 20 `dup` and 20 `not_dup` pairs. Fewer means precision cannot be estimated, so calibration refuses.
- **Chained negatives.** For each preset, `calibrate` also runs within-class candidate search and union-find over all calibration images. It reports how many `not_dup` pairs end up in the same group. This is reported, not used to choose presets. It feeds the §6.5 keeper-similarity safeguard in M3.
- **Calibration record.** `docs/calibration.json` is committed and holds:
  - the model ID and label counts;
  - the three presets with their confusion counts and chained negatives;
  - the M0 placeholder (0.92 / 4) for reference;
  - the full sweep.

  It holds no image names. The constants in `presets.rs` must equal it, which a test checks.
- **`calibration/pairs.csv` is committed.** It holds labels and dataset file names, never images.
- **Labelling helper.**
  - `pairs-suggest` orders each class by natural file-name order (`blast_2` before `blast_10`). The dataset has no EXIF capture times.
  - Per class it proposes `per_class / 2` "sequence" pairs: neighbours in that order, picked at random with a seed. These are likely consecutive shots, chosen independently of the model.
  - It also proposes "look-alike" pairs: for each image, its most similar image at least 3 positions away. These are the hard-negative candidates, and duplicates shot later. They are taken by descending cosine to fill the quota.
  - It copies only the images involved into `calibration/images/<rel_path>`, and writes `calibration/pairs-todo.csv` and `calibration/label.html`.
  - Scores are never shown to the labeller.
  - The bias this introduces (pairs come partly from the model's own nearest neighbours) is recorded in `docs/benchmarks.md`.
- **§9.1 strict test.** `every_synthetic_variant_groups_with_its_source` runs at the **Loose** preset. §9.1 asks whether synthetic near-duplicates are found at all, and the presets come from real data. The photometric test stays at Balanced (the default).
- **imagededup comparison.**
  - imagededup 0.3.3 runs through `scripts/compare_imagededup.py` (uv inline metadata), started by `tampi-bench compare-imagededup`.
  - Each tool uses its own default worker count.
  - Wall time is the encode time over all calibration images.
  - imagededup is scored at its defaults (PHash distance ≤ 10, CNN cosine ≥ 0.90) and at its best-F1 threshold. Tampi is scored at Balanced and at its best-F1 sweep point.
  - A pair that imagededup could not encode counts as "not detected" and is listed.

## Out of scope for M1

- The patch-token verification stage (Later; only if Balanced cannot reach precision 0.95).
- Preset UI (M2).
- Keeper selection and similarity to the keeper (M3).
- Cache and performance tuning (M4).
- The M0 deferred minor findings (ledgered in the M0 run).

## Prerequisites (owner)

| # | Needed by | What |
|---|---|---|
| O1 | Task 5 | Label the suggested pairs: open `calibration/label.html` in a browser, press **Duplicate**, **Different** or **Skip** for each pair (keys D / N / S), then **Download pairs.csv** and save it as `calibration/pairs.csv`. Duplicate means the same leaf or object shot again; Different means a different leaf, even if it looks alike. About 96 pairs, 15–20 minutes. Progress is kept in the browser if you stop. |
| O2 | Task 5 | If Balanced cannot reach precision 0.95, decide whether to start the patch-token stage (§9.2). |
| O3 | Task 7 | If the §9.1 strict test still fails at Loose, choose: keep it ignored, change the synthetic translate fill, or accept the gap. |

Dataset: `D:\Documents\UAI\Projects\RiceLeafDiseaseBD A Field-Based Annotated Smartpho\RiceLeafDiseaseBD\Original images` (6 classes, 9,769 images, 1024×1024, no EXIF capture times). It is never committed, never written to, and only the pair images are copied out.

## File Structure

```
crates/tampi-core/src/pipeline.rs          extract_features (moved out of run), ImageFeatures
crates/tampi-core/src/compare.rs           Thresholds::accepts; Default becomes the Balanced preset (Task 6)
crates/tampi-core/src/error.rs             + Error::Calibration(String)
crates/tampi-core/src/calibrate.rs         pairs.csv parsing, pair resolution, confusion, sweep, preset rules,
                                           best single threshold, chained negatives, record types
crates/tampi-core/src/suggest.rs           natural order, pair suggestion
crates/tampi-core/src/label_page.rs        labelling HTML (no external resources)
crates/tampi-core/src/presets.rs           Sensitivity, STRICT / BALANCED / LOOSE constants
crates/tampi-core/src/bin/tampi-bench/     (was tampi-bench.rs)
  main.rs                                  clap commands and dispatch
  paths.rs                                 resolve / is_inside (from M0)
  run.rs                                   `run` + ProgressPrinter (from M0), --sensitivity
  calibrate.rs                             `calibrate`
  suggest.rs                               `pairs-suggest`
  imagededup.rs                            `compare-imagededup`, its table
crates/tampi-core/tests/calibrate_cli.rs   CLI tests for calibrate / pairs-suggest / compare-imagededup
scripts/compare_imagededup.py              imagededup 0.3.3 scores and timings → JSON
calibration/pairs.csv                      owner labels (committed)
docs/calibration.json                      calibration record (committed, no image names)
docs/benchmarks.md                         M1 section
.gitignore                                 + /calibration/label.html, /calibration/pairs-todo.csv
```

---

### Task 1: Shared feature extraction and the split `tampi-bench` binary

**Files:**
- Modify: `crates/tampi-core/src/pipeline.rs`
- Move: `crates/tampi-core/src/bin/tampi-bench.rs` → `crates/tampi-core/src/bin/tampi-bench/{main.rs, paths.rs, run.rs}` (a pure move, no behaviour change)
- Test: `crates/tampi-core/src/pipeline.rs` (unit)

**Interfaces:**
- Consumes: M0's `ImageEntry`, `SkipReason`, `Encoder`, `Embedding`, `TimestampSource`, `Mode`, `Progress`, `Phase`.
- Produces:
```rust
// pipeline.rs
#[derive(Debug, Clone, PartialEq)]
pub struct ImageFeatures { pub width: u32, pub height: u32, pub sharpness: f32, pub dhash: u64,
    pub timestamp: i64, pub timestamp_source: TimestampSource, pub embedding: Embedding }
pub type FeatureResult = std::result::Result<ImageFeatures, SkipReason>;
/// M0's decode pool + bounded channel + batched encoder. Emits Phase::Encode progress.
/// Output is index-aligned with `entries`.
pub fn extract_features(entries: &[ImageEntry], encoder: &mut dyn Encoder, mode: Mode,
    on_progress: &dyn Fn(Progress), cancel: &AtomicBool) -> Result<Vec<FeatureResult>>
// bin/tampi-bench/paths.rs
pub fn is_inside(path: &Path, root: &Path) -> bool      // M0 code, unchanged
```

- [ ] **Step 1: Branch from an up-to-date main and commit this plan**

Run: `git checkout main; git pull --ff-only; git switch -c m1-calibration; git add docs/superpowers/plans/2026-11-27-m1-calibration.md; git commit -m "docs: M1 plan"`
Expected: `main` is at `d1349d1` (the PR #2 merge), the new branch is checked out, and the plan is its first commit.

- [ ] **Step 2: Write the failing tests**

```rust
// pipeline.rs tests
#[test]
fn extract_features_is_index_aligned_and_reports_skips() {
    let d = tempfile::tempdir().unwrap();
    write_png(d.path(), "a/1.png", &img_a());
    std::fs::write(d.path().join("a/2.jpg"), b"garbage").unwrap();
    write_png(d.path(), "a/3.png", &img_c());
    let entries = crate::scan::scan(d.path(), None).unwrap().images;
    let out = extract_features(&entries, &mut GridEncoder, Mode::Fast, &|_| {}, &AtomicBool::new(false)).unwrap();
    assert_eq!(out.len(), 3);
    assert!(matches!(out[1], Err(SkipReason::DecodeFailed(_))));
    let want = GridEncoder.encode_batch(&[to_input_tensor(&img_a())]).unwrap()[0];
    assert!(cosine(&out[0].as_ref().unwrap().embedding, &want) > 0.9999);
    assert_eq!(out[2].as_ref().unwrap().width, 320);
}

#[test]
fn extract_features_on_no_entries_is_empty() {
    let out = extract_features(&[], &mut GridEncoder, Mode::Background, &|_| {}, &AtomicBool::new(false)).unwrap();
    assert!(out.is_empty());
}
```

- [ ] **Step 3: Run the tests and confirm they fail**

Run: `cargo test -p tampi-core --lib -- pipeline::tests::extract_features`
Expected: FAIL to compile (`extract_features` is not defined).

- [ ] **Step 4: Move the encode stage of `run` into `extract_features`, and make `run` call it**

`run` keeps emitting Scan before and Compare / Group after, and must produce the same report as before. Then do the pure move of the binary into `src/bin/tampi-bench/`. Cargo still names the binary `tampi-bench`, so `CARGO_BIN_EXE_tampi-bench` is unchanged.

- [ ] **Step 5: Run everything and confirm it passes**

Run: `cargo test -p tampi-core; cargo clippy --all-targets -- -D warnings`
Expected: PASS. All M0 pipeline and CLI tests are unchanged and green.

- [ ] **Step 6: Commit**

`git add -A; git commit -m "refactor(core): extract_features shared by run; split tampi-bench into modules"`

---

### Task 2: Calibration core

**Files:**
- Create: `crates/tampi-core/src/calibrate.rs`
- Modify: `crates/tampi-core/src/error.rs`, `crates/tampi-core/src/compare.rs`, `crates/tampi-core/src/lib.rs`

**Interfaces:**
- Consumes: `Thresholds`, `find_candidates` (compare), `group`, `Embedding`, `ScanResult`.
- Produces:
```rust
// error.rs
#[error("calibration: {0}")] Calibration(String),
// compare.rs (find_candidates switches to it)
impl Thresholds { pub fn accepts(&self, cosine: f32, hamming: u32) -> bool }   // cosine >= embed || hamming <= hash
// calibrate.rs
pub const MIN_LABELS: usize = 20;                       // per label value
pub const BALANCED_MIN_PRECISION_PCT: usize = 95;
pub const LOOSE_MIN_PRECISION_PCT: usize = 85;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabeledPair { pub a: String, pub b: String, pub dup: bool }
pub fn parse_pairs(text: &str) -> Result<Vec<LabeledPair>>
pub fn check_label_counts(pairs: &[LabeledPair]) -> Result<()>
/// (index_a, index_b, dup) into `scan.images`; errors list every missing or skipped path.
pub fn resolve_pairs(scan: &ScanResult, pairs: &[LabeledPair]) -> Result<Vec<(usize, usize, bool)>>
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScoredPair { pub dup: bool, pub cosine: f32, pub hamming: u32 }
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confusion { pub tp: usize, pub fp: usize, #[serde(rename = "fn")] pub fn_: usize, pub tn: usize }
impl Confusion { pub fn precision(&self) -> f32 /* 1.0 if tp+fp == 0 */; pub fn recall(&self) -> f32 /* 0.0 if tp+fn == 0 */;
                 pub fn f1(&self) -> f32 /* 0.0 if both 0 */ }
pub fn evaluate(pairs: &[ScoredPair], t: Thresholds) -> Confusion
pub fn embed_grid() -> Vec<f32>                          // 59 values, (700 + 5k) as f32 / 1000.0
pub const HASH_GRID_MAX: u32 = 12;
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SweepPoint { pub thresholds: Thresholds, pub confusion: Confusion }
pub fn sweep(pairs: &[ScoredPair]) -> Vec<SweepPoint>   // embed ascending, then hash ascending
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Presets { pub strict: SweepPoint, pub balanced: SweepPoint, pub loose: SweepPoint, pub strict_is_balanced: bool }
pub fn choose_presets(points: &[SweepPoint]) -> Result<Presets>
/// Highest F1; ties → higher precision → higher T_embed → lower T_hash ("Tampi best F1" in Task 8).
pub fn best_f1_point(points: &[SweepPoint]) -> SweepPoint
/// Best-F1 single threshold for one score (imagededup). Candidates are the distinct scores;
/// None scores never count as detected. Ties → higher precision → stricter threshold.
pub fn best_threshold(scores: &[(Option<f32>, bool)], higher_is_dup: bool) -> (f32, Confusion)
pub fn evaluate_scores(scores: &[(Option<f32>, bool)], threshold: f32, higher_is_dup: bool) -> Confusion
/// not_dup pairs whose images share a group (within-class candidates + union-find over all images).
pub fn chained_negatives(pairs: &[(usize, usize, bool)], embeddings: &[Embedding], hashes: &[u64],
    class_ids: &[u32], t: Thresholds) -> usize
```

Parsing rules for `parse_pairs`:
- UTF-8, optional BOM, LF or CRLF.
- The first non-blank line must be the header `path_a,path_b,label`, compared case-insensitively after trimming.
- Blank lines and lines starting with `#` are skipped.
- Each row has exactly 3 fields. Fields are trimmed, and `\` becomes `/`.
- The label is case-insensitive and must be `dup` or `not_dup`.
- These are errors: a pair of an image with itself, and the same pair twice in either order.
- Every error message is `pairs.csv line N: …`, where N counts from 1.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn parse_pairs_accepts_windows_csv() {
    let text = "\u{feff}path_a,path_b,label\r\nBlast\\a.jpg, Blast/b.jpg ,DUP\r\n\r\n# checked twice\r\nx/c.jpg,x/d.jpg,not_dup\r\n";
    assert_eq!(parse_pairs(text).unwrap(), vec![
        LabeledPair { a: "Blast/a.jpg".into(), b: "Blast/b.jpg".into(), dup: true },
        LabeledPair { a: "x/c.jpg".into(), b: "x/d.jpg".into(), dup: false },
    ]);
}

#[test]
fn parse_pairs_rejects_with_line_numbers() {
    let err = |t: &str| parse_pairs(t).unwrap_err().to_string();
    assert!(err("a.jpg,b.jpg,dup\n").contains("line 1"));
    assert!(err("path_a,path_b,label\na.jpg,b.jpg,maybe\n").contains("line 2"));
    assert!(err("path_a,path_b,label\na.jpg,a.jpg,dup\n").contains("line 2"));
    assert!(err("path_a,path_b,label\na.jpg,b.jpg,dup\nb.jpg,a.jpg,not_dup\n").contains("line 3"));
    assert!(err("path_a,path_b,label\na.jpg,b.jpg\n").contains("line 2"));
}

#[test]
fn label_counts_need_20_of_each() {
    let mk = |n: usize, dup: bool| (0..n).map(move |i| LabeledPair { a: format!("{dup}{i}a"), b: format!("{dup}{i}b"), dup });
    let pairs: Vec<_> = mk(19, true).chain(mk(25, false)).collect();
    assert!(check_label_counts(&pairs).unwrap_err().to_string().contains("20"));
    let pairs: Vec<_> = mk(20, true).chain(mk(20, false)).collect();
    assert!(check_label_counts(&pairs).is_ok());
}

#[test]
fn resolve_pairs_names_missing_images() {
    // scan of a temp dir holding a/1.png and a/2.png
    // pairs [a/1.png–a/2.png dup] → Ok(vec![(0, 1, true)])
    // pairs [a/1.png–a/9.png dup, b/x.png–a/2.png not_dup] → Err whose text contains "a/9.png" and "b/x.png"
}

#[test]
fn confusion_metrics() {
    let c = Confusion { tp: 8, fp: 2, fn_: 2, tn: 8 };
    assert!((c.precision() - 0.8).abs() < 1e-6 && (c.recall() - 0.8).abs() < 1e-6 && (c.f1() - 0.8).abs() < 1e-6);
    let none = Confusion { tp: 0, fp: 0, fn_: 5, tn: 5 };
    assert_eq!((none.precision(), none.recall(), none.f1()), (1.0, 0.0, 0.0));
}

#[test]
fn evaluate_applies_the_or_rule() {
    let p = |dup, cosine, hamming| ScoredPair { dup, cosine, hamming };
    let pairs = [p(true, 0.95, 30), p(true, 0.50, 3), p(false, 0.93, 40), p(false, 0.50, 20)];
    assert_eq!(evaluate(&pairs, Thresholds { embed: 0.92, hash: 4 }), Confusion { tp: 2, fp: 1, fn_: 0, tn: 1 });
}

#[test]
fn embed_grid_has_59_exact_steps() {
    let g = embed_grid();
    assert_eq!((g.len(), g[0], g[1], g[58]), (59, 0.700, 0.705, 0.990));
    assert_eq!(sweep(&[]).len(), 59 * 13);
}

/// 40 dups at cosine (800 + 5i)/1000 (0.800..0.995), 40 negatives at (500 + 10i)/1000 (0.50..0.89),
/// one hard negative at 0.93. Hamming 20 for dups, 30 for negatives, so the hash never decides.
fn graded_pairs() -> Vec<ScoredPair> { /* build exactly as described, scores as (n as f32) / 1000.0 */ }

#[test]
fn presets_follow_the_documented_rules() {
    let p = choose_presets(&sweep(&graded_pairs())).unwrap();
    assert_eq!((p.balanced.thresholds, p.balanced.confusion), (Thresholds { embed: 0.895, hash: 0 }, Confusion { tp: 21, fp: 1, fn_: 19, tn: 40 }));
    assert_eq!((p.strict.thresholds, p.strict.confusion), (Thresholds { embed: 0.935, hash: 0 }, Confusion { tp: 13, fp: 0, fn_: 27, tn: 41 }));
    assert_eq!((p.loose.thresholds, p.loose.confusion), (Thresholds { embed: 0.865, hash: 0 }, Confusion { tp: 27, fp: 4, fn_: 13, tn: 37 }));
    assert!(!p.strict_is_balanced);
}

#[test]
fn no_precise_point_is_an_error() {
    let same = |dup| ScoredPair { dup, cosine: 0.95, hamming: 2 };
    let pairs: Vec<_> = (0..20).map(|_| same(true)).chain((0..20).map(|_| same(false))).collect();
    assert!(choose_presets(&sweep(&pairs)).unwrap_err().to_string().contains("0.95"));
}

#[test]
fn best_f1_point_prefers_the_strictest_perfect_point() {
    let p = |dup, c: u32| ScoredPair { dup, cosine: c as f32 / 1000.0, hamming: 40 };
    let best = best_f1_point(&sweep(&[p(true, 970), p(true, 930), p(false, 500), p(false, 800)]));
    assert_eq!((best.thresholds, best.confusion), (Thresholds { embed: 0.930, hash: 0 }, Confusion { tp: 2, fp: 0, fn_: 0, tn: 2 }));
}

#[test]
fn best_threshold_maximizes_f1() {
    let s = [(Some(10.0), true), (Some(12.0), true), (Some(30.0), false), (Some(9.0), true), (Some(25.0), false), (None, true)];
    let (t, c) = best_threshold(&s, false);
    assert_eq!((t, c), (12.0, Confusion { tp: 3, fp: 0, fn_: 1, tn: 2 }));
    assert_eq!(evaluate_scores(&s, 10.0, false), Confusion { tp: 2, fp: 0, fn_: 2, tn: 2 });
}

#[test]
fn chained_negatives_counts_pairs_joined_through_a_chain() {
    // θ = acos(0.95). Unit embeddings in the e0–e1 plane: A = e0, B = cos θ·e0 + sin θ·e1,
    // C = cos 2θ·e0 + sin 2θ·e1, so A·B = B·C = 0.95 and A·C = 2·0.95² − 1 = 0.805.
    // Hashes 0, u64::MAX, 0x5555_5555_5555_5555 (pairwise Hamming ≥ 32), one class. Labelled pairs: (A, C) not_dup.
    // At {embed: 0.92, hash: 4}: evaluate() calls (A, C) a true negative, but chained_negatives == 1.
    // At {embed: 0.97, hash: 4}: chained_negatives == 0.
}
```
Write the bodies of `resolve_pairs_names_missing_images`, `graded_pairs` and `chained_negatives_counts_pairs_joined_through_a_chain` from their comments.

- [ ] **Step 2: Run the tests and confirm they fail**

Run: `cargo test -p tampi-core --lib -- calibrate`
Expected: FAIL to compile (the module does not exist).

- [ ] **Step 3: Implement `calibrate.rs`, `Error::Calibration` and `Thresholds::accepts`**

Use `accepts` in `find_candidates` as well, so the run rule and the calibration rule are one function. Check the precision floors in integers (`100·tp ≥ pct·(tp+fp)`). Compare recall by cross-multiplication. Use the tie-break order from "Decisions".

- [ ] **Step 4: Run the tests and confirm they pass**

Run: `cargo test -p tampi-core; cargo clippy --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Commit**

`git add -A; git commit -m "feat(core): calibration sweep, preset rules, chained-negative count"`

---

### Task 3: `tampi-bench calibrate`

**Files:**
- Create: `crates/tampi-core/src/bin/tampi-bench/calibrate.rs`, `crates/tampi-core/tests/calibrate_cli.rs`
- Modify: `crates/tampi-core/src/bin/tampi-bench/main.rs`, `crates/tampi-core/src/calibrate.rs` (record types)

**Interfaces:**
- Consumes: everything in Task 2; `extract_features` (Task 1); `scan`; `OnnxEncoder`.
- Produces:
```rust
// calibrate.rs (core) — all derive Debug, Clone, PartialEq, Serialize, Deserialize
pub struct PresetRecord { pub embed: f32, pub hash: u32, pub confusion: Confusion,
    pub precision: f32, pub recall: f32, pub f1: f32, pub chained_negatives: usize }
pub struct CalibrationRecord { pub model_id: String, pub tampi_version: String,
    pub dup_pairs: usize, pub not_dup_pairs: usize, pub strict_is_balanced: bool,
    pub strict: PresetRecord, pub balanced: PresetRecord, pub loose: PresetRecord,
    pub placeholder: PresetRecord,            // M0's 0.92 / 4, for reference
    pub sweep: Vec<SweepRecord> }
pub struct SweepRecord { pub embed: f32, pub hash: u32, pub confusion: Confusion }
```

How `tampi-bench calibrate` behaves:
```
tampi-bench calibrate [--images DIR] [--pairs FILE] [--model PATH] [--mode fast|background] [--record FILE]
```
- `--images` defaults to `calibration/images` and `--pairs` to `calibration/pairs.csv`.
- If either is missing, it prints `error: calibration data missing: <path>. The owner supplies calibration/images/ and calibration/pairs.csv (SPEC §9.2); tampi-bench pairs-suggest prepares them.` and exits 1.
- The checks run in this order, all before the model loads: parse → `scan(images)` → `resolve_pairs` → `check_label_counts`.
- It then extracts features for every scanned image. A labelled image that fails to decode is an error naming it.
- It scores the labelled pairs, sweeps, chooses the presets, and computes chained negatives per preset, with class IDs from the scan classes.
- Stdout:
  - `labels: <n> dup, <m> not_dup`;
  - then a markdown table with columns `| Preset | T_embed | T_hash | Precision | Recall | F1 | TP | FP | FN | TN | Chained negatives |`, rows Strict, Balanced, Loose, Placeholder (0.92/4), with precision, recall and F1 to 3 decimals.
- `--record FILE` writes the `CalibrationRecord` as pretty JSON. It refuses a path inside `--images`.
- A failure in `choose_presets` exits 1 and prints the best precision that was reached.

- [ ] **Step 1: Write the failing tests**

```rust
// tests/calibrate_cli.rs
mod common;
fn bench() -> std::process::Command { std::process::Command::new(env!("CARGO_BIN_EXE_tampi-bench")) }

#[test]
fn calibrate_without_data_names_the_owner_step() {
    let d = tempfile::tempdir().unwrap();
    let out = bench().arg("calibrate").arg("--images").arg(d.path().join("none"))
        .arg("--pairs").arg(d.path().join("pairs.csv")).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(e.contains("SPEC §9.2") && e.contains("pairs-suggest"), "{e}");
}

#[test]
fn calibrate_rejects_pairs_with_missing_images() {
    // images/a/x.png exists; pairs.csv: header + "a/x.png,a/gone.png,dup"
    // → exit 1, stderr contains "a/gone.png"; runs without a model (checks precede model load)
}

#[test]
fn calibrate_runs_end_to_end_on_synthetic_labels() {
    // Plumbing only (synthetic labels never choose thresholds); needs the model (common::model_path()).
    // images/mix/ = write_family() of fixtures src01, src24 and src35 (27 files, one class "mix").
    // dup: each source with its 8 variants (24 pairs).
    // not_dup: each source with the 8 variants of the next family, src01→src24→src35→src01 (24 pairs).
    // Run with --record <tmp>/rec.json → exit 0; the record parses; model_id == "dinov3-vits16-cls-v1";
    // dup_pairs == 24; not_dup_pairs == 24; strict.embed >= balanced.embed >= loose.embed;
    // balanced.precision >= 0.95.
}
```
Write the two commented bodies from their comments.

- [ ] **Step 2: Run the tests and confirm they fail**

Run: `cargo test -p tampi-core --test calibrate_cli`
Expected: FAIL (no `calibrate` subcommand).

- [ ] **Step 3: Implement the record types and the `calibrate` subcommand**

- [ ] **Step 4: Run the tests and confirm they pass**

Run: `cargo test -p tampi-core --test calibrate_cli -- --nocapture`
Expected: PASS, with no `SKIP` lines. The end-to-end test prints the table.

- [ ] **Step 5: Commit**

`git add -A; git commit -m "feat(bench): calibrate command with preset table and calibration record"`

---

### Task 4: `tampi-bench pairs-suggest` and the labelling page

**Files:**
- Create: `crates/tampi-core/src/suggest.rs`, `crates/tampi-core/src/label_page.rs`, `crates/tampi-core/src/bin/tampi-bench/suggest.rs`
- Modify: `crates/tampi-core/src/lib.rs`, `crates/tampi-core/src/bin/tampi-bench/main.rs`, `crates/tampi-core/tests/calibrate_cli.rs`, `.gitignore`

**Interfaces:**
- Consumes: `extract_features`, `scan`, `cosine`, `is_inside` (bin `paths.rs`).
- Produces:
```rust
// suggest.rs
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering          // digit runs compare numerically
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairSource { Sequence, LookAlike }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Suggested { pub a: usize, pub b: usize, pub source: PairSource }   // indices into `names`, a < b
/// `names` are one class's rel_paths, `embeddings` index-aligned. Indices refer to `names` as given.
/// Returns the sequence pairs first (in their shuffled pick order), then the look-alike pairs by rank.
pub fn suggest_pairs(names: &[String], embeddings: &[Embedding], per_class: usize, seed: u64) -> Vec<Suggested>
pub fn shuffle<T>(items: &mut [T], seed: u64)                       // Fisher–Yates with SplitMix64
// label_page.rs
pub fn render(pairs: &[(String, String)]) -> String                 // self-contained HTML
```

How `suggest_pairs` chooses pairs:
- Order `names` by `natural_cmp`.
- **Sequence:** the adjacent pairs in that order. Take `per_class / 2` of them after a seeded `shuffle`.
- **Look-alike:** for each image, its highest-cosine partner at least 3 positions away. Remove duplicates and pairs already chosen. Sort by cosine descending, then by `(a, b)`, and take until the class has `per_class` pairs.
- A class with fewer than 4 images contributes only sequence pairs.

The labelling page (`render`):
- one pair at a time, both images side by side and as large as the window allows (`<img src="images/<percent-encoded rel_path>">`), each wrapped in a link that opens the full-size file in a new tab;
- three buttons, **Duplicate** / **Different** / **Skip** (keys D / N / S). A label records the answer and moves to the next pair; ← / → move back and forward without changing labels, so an answer can be changed;
- a progress line `37 / 96 labelled`;
- a **Download pairs.csv** button that builds `path_a,path_b,label` rows (`dup` / `not_dup`; skipped pairs left out);
- labels kept in `localStorage` under a key derived from the pair list;
- a one-line guide: "Duplicate: the same leaf or object, shot again. Different: another leaf, even if it looks alike.";
- no external URLs, scripts or fonts;
- every path HTML-escaped in text and percent-encoded in `src`.

How `tampi-bench pairs-suggest` behaves:
```
tampi-bench pairs-suggest <ROOT> [--out DIR] [--per-class N] [--class NAME]... [--seed N] [--model PATH] [--mode fast|background]
```
- The defaults are `--out calibration`, `--per-class 16` and `--seed 42`.
- It refuses an `--out` inside ROOT. It refuses rel_paths containing `,`, `"` or a newline (CSV safety). It refuses when `<out>/pairs-todo.csv` or `<out>/label.html` already exists, which protects an earlier labelling session. All three checks run before the model loads.
- It extracts features per class, suggests pairs, and copies each involved image to `<out>/images/<rel_path>`:
  - it copies with `create_new`;
  - an existing identical file is kept;
  - an existing different file is an error.
- It writes `<out>/pairs-todo.csv` (header plus rows with an empty label, all classes shuffled together with the seed) and `<out>/label.html` (`render` of the same order).
- It prints `suggested <n> pairs from <c> classes; open <out>/label.html`.
- It never writes inside ROOT.

- [ ] **Step 1: Write the failing tests**

```rust
// suggest.rs tests
#[test]
fn natural_order_compares_numbers() {
    let mut v = vec!["blast_10.jpg", "blast_2.jpg", "blast_1.jpg", "a2b10", "a2b9"];
    v.sort_by(|a, b| natural_cmp(a, b));
    assert_eq!(v, ["a2b9", "a2b10", "blast_1.jpg", "blast_2.jpg", "blast_10.jpg"]);
}

#[test]
fn suggestions_mix_sequence_and_look_alikes() {
    // names c/img_1..img_10, given in natural order; embeddings: img_k = unit vector at dim k,
    // except img_9 = img_1 (an exact copy, 8 positions away).
    let s = suggest_pairs(&names, &embeddings, 6, 42);
    assert_eq!(s.len(), 6);
    assert_eq!(s.iter().filter(|p| p.source == PairSource::Sequence).count(), 3);
    assert!(s.iter().filter(|p| p.source == PairSource::Sequence).all(|p| p.b == p.a + 1));
    let first_look = s.iter().find(|p| p.source == PairSource::LookAlike).unwrap();
    assert_eq!((first_look.a, first_look.b), (0, 8));                  // the far-apart exact copy ranks first
    assert_eq!(s, suggest_pairs(&names, &embeddings, 6, 42));          // deterministic
    let mut set = std::collections::HashSet::new();
    assert!(s.iter().all(|p| set.insert((p.a, p.b))));                 // no repeats
}

// label_page.rs tests
#[test]
fn label_page_encodes_paths_with_spaces() {
    let html = render(&[("Brown spot/a b.jpg".into(), "Brown spot/c&d.jpg".into())]);
    assert!(html.contains(r#"src="images/Brown%20spot/a%20b.jpg""#));
    assert!(html.contains("Brown spot/c&amp;d.jpg"));
    assert!(html.contains("Download pairs.csv") && html.contains("path_a,path_b,label"));
    assert!(!html.contains("http://") && !html.contains("https://"));
}
```
```rust
// tests/calibrate_cli.rs (append)
#[test]
fn pairs_suggest_refuses_out_inside_root_and_existing_session() {
    // no model needed: --out <root>/calib → exit 1 "inside"; pre-existing <out>/label.html → exit 1 "already exists"
}

#[test]
fn pairs_suggest_copies_and_never_touches_the_dataset() {
    // needs the model. root = write_family(src01) into root/"Brown spot"/ and write_family(src24) into root/leaf/
    // (a class name with a space). Snapshot (rel_path, len, bytes hash) of every file under root.
    // Run pairs-suggest root --out <tmp>/calib --per-class 4 → exit 0.
    // Snapshot of root unchanged; calib/images/ holds only files named in pairs-todo.csv;
    // pairs-todo.csv = header + 8 rows, label column empty; label.html exists.
}
```
Write the commented bodies from their comments.

- [ ] **Step 2: Run the tests and confirm they fail**

Run: `cargo test -p tampi-core -- suggest label_page; cargo test -p tampi-core --test calibrate_cli pairs_suggest`
Expected: FAIL (modules and command missing).

- [ ] **Step 3: Implement `suggest.rs`, `label_page.rs` and the `pairs-suggest` command**

Add `/calibration/label.html` and `/calibration/pairs-todo.csv` to `.gitignore`.

- [ ] **Step 4: Run the tests and confirm they pass**

Run: `cargo test -p tampi-core; cargo clippy --all-targets -- -D warnings`
Expected: PASS.

- [ ] **Step 5: Open a generated page in a browser and label two pairs**

Open the `label.html` from a quick `pairs-suggest` run on a synthetic family folder. If the browser blocks local files, serve the folder with `uv run python -m http.server` and open it over localhost. Label two pairs with D and N, and download the CSV.
Expected:
- images show;
- the progress line counts;
- the downloaded file parses with `calibrate::parse_pairs` (run `tampi-bench calibrate --pairs <downloaded> --images <calib>/images`; it fails only on the label count).

- [ ] **Step 6: Commit**

`git add -A; git commit -m "feat(bench): pairs-suggest with an offline labelling page"`

---

### Task 5: Calibrate on the owner's labelled pairs

**Needs O1.** Stop after Step 1 and ask the owner to label (O1). Do not continue until `calibration/pairs.csv` exists. Never write labels yourself.

**Files:**
- Create: `calibration/pairs.csv` (owner), `docs/calibration.json`

**Interfaces:**
- Consumes: `pairs-suggest`, `calibrate` (Tasks 3–4).
- Produces: `docs/calibration.json` (a `CalibrationRecord`), whose `strict` / `balanced` / `loose` give the preset values that Task 6 adopts.

- [ ] **Step 1: Suggest pairs from the dataset**

Run: `target\release\tampi-bench.exe pairs-suggest "<dataset>\Original images" --out calibration` (release build; about 13 minutes for 9,769 images)
Expected: `suggested 96 pairs from 6 classes; open calibration/label.html`. The dataset folder is unchanged.

- [ ] **Step 2: Owner labels the pairs (O1)**

Expected: `calibration/pairs.csv` exists with at least 20 `dup` and 20 `not_dup` rows. If either count is short, ask the owner to label more, or rerun Step 1 with a larger `--per-class` and a new `--out`.

- [ ] **Step 3: Run the calibration**

Run: `target\release\tampi-bench.exe calibrate --record docs/calibration.json`
Expected: the preset table, with Balanced precision ≥ 0.95.
- If it exits with "no threshold reaches precision 0.95", stop and ask the owner (O2). Do not loosen the rule.
- Note Balanced's chained-negative count. If it is above 0, that is input for M3, not a reason to change the rules.

- [ ] **Step 4: Commit**

`git add calibration/pairs.csv docs/calibration.json; git commit -m "data: owner-labelled calibration pairs and calibration record"`

---

### Task 6: Presets become the defaults

**Files:**
- Create: `crates/tampi-core/src/presets.rs`
- Modify: `crates/tampi-core/src/compare.rs` (Default), `crates/tampi-core/src/pipeline.rs` (tests use explicit M0 thresholds), `crates/tampi-core/src/bin/tampi-bench/run.rs`, `crates/tampi-core/src/lib.rs`, `crates/tampi-core/tests/cli.rs`

**Interfaces:**
- Consumes: `docs/calibration.json` (Task 5), `CalibrationRecord`.
- Produces:
```rust
// presets.rs
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sensitivity { Strict, #[default] Balanced, Loose }
pub const STRICT: Thresholds;      // = docs/calibration.json strict   (literal values copied in)
pub const BALANCED: Thresholds;    // = docs/calibration.json balanced
pub const LOOSE: Thresholds;       // = docs/calibration.json loose
impl Sensitivity { pub fn thresholds(self) -> Thresholds }
// compare.rs: impl Default for Thresholds → BALANCED
// run: --sensitivity strict|balanced|loose (default balanced); --t-embed / --t-hash become optional
//      overrides of that preset's values (the "Advanced" field of §6.4)
```

- [ ] **Step 1: Write the failing tests**

```rust
// presets.rs tests
#[test]
fn presets_match_the_calibration_record() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/calibration.json");
    let rec: crate::calibrate::CalibrationRecord = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(rec.model_id, crate::onnx::MODEL_ID);
    let milli = |x: f32| (x * 1000.0).round() as i32;
    for (name, code, r) in [("strict", STRICT, &rec.strict), ("balanced", BALANCED, &rec.balanced), ("loose", LOOSE, &rec.loose)] {
        assert_eq!((milli(code.embed), code.hash), (milli(r.embed), r.hash), "{name}");
    }
    assert!(rec.balanced.precision >= 0.95);
}

#[test]
fn presets_nest_and_default_is_balanced() {
    assert!(STRICT.embed >= BALANCED.embed && BALANCED.embed >= LOOSE.embed);
    assert!(STRICT.hash <= BALANCED.hash && BALANCED.hash <= LOOSE.hash);
    assert_eq!(Thresholds::default(), BALANCED);
    assert_eq!(Sensitivity::default().thresholds(), BALANCED);
}
```
```rust
// tests/cli.rs (append)
#[test]
fn run_uses_the_requested_sensitivity() {
    // needs the model: run on the 3-image dataset of run_writes_report_json with --sensitivity strict --out r.json
    // → settings.thresholds == tampi_core::presets::STRICT; and with --sensitivity loose --t-hash 0
    // → thresholds == Thresholds { embed: LOOSE.embed, hash: 0 }
}
```
Write the commented body from its comment. Replace `compare.rs`'s `defaults_match_spec` (which pinned 0.92 / 4) with nothing; `presets_nest_and_default_is_balanced` now covers the default. In `pipeline.rs` tests, `cfg()` uses `Thresholds { embed: 0.92, hash: 4 }` explicitly: those tests are about GridEncoder behaviour, not calibrated values.

- [ ] **Step 2: Run the tests and confirm they fail**

Run: `cargo test -p tampi-core -- presets; cargo test -p tampi-core --test cli run_uses`
Expected: FAIL (no `presets` module and no `--sensitivity`).

- [ ] **Step 3: Implement `presets.rs`, the new `Default`, and `--sensitivity`, copying the three values from `docs/calibration.json`**

- [ ] **Step 4: Run everything and confirm it passes**

Run: `cargo test -p tampi-core -- --nocapture; cargo clippy --all-targets -- -D warnings`
Expected: PASS. `synth_grouping` prints its geometric report at the new Balanced.

- [ ] **Step 5: Commit**

`git add -A; git commit -m "feat(core): calibrated Strict/Balanced/Loose presets; run --sensitivity"`

---

### Task 7: §9.1 strict test at the Loose preset

**Files:**
- Modify: `crates/tampi-core/tests/synth_grouping.rs`

**Interfaces:**
- Consumes: `presets::LOOSE`; M0's `synth_report`, `fell_out` and `purity` helpers in the same file.
- Produces: `every_synthetic_variant_groups_with_its_source` runs in CI (no `#[ignore]`).

- [ ] **Step 1: Make `synth_report` take the thresholds, and remove `#[ignore]`**

The photometric test calls `synth_report(Thresholds::default())`. The strict test calls `synth_report(presets::LOOSE)` and keeps `assert_eq!(purity(&r), 0)` and `assert!(fell_out(&r).is_empty())`. Update the module comment: the strict test runs at Loose (this plan's decision), and the reason.

- [ ] **Step 2: Run it**

Run: `cargo test -p tampi-core --test synth_grouping -- --nocapture`
Expected: both tests PASS.
- If the strict test fails, stop and ask the owner (O3) with the list of variants that fell out and their scores.
- Do not change thresholds to make it pass (§9.1).

- [ ] **Step 3: Commit**

`git add -A; git commit -m "test: run the §9.1 every-variant test at the Loose preset"`

---

### Task 8: `tampi-bench compare-imagededup`

**Files:**
- Create: `scripts/compare_imagededup.py`, `crates/tampi-core/src/bin/tampi-bench/imagededup.rs`
- Modify: `crates/tampi-core/src/bin/tampi-bench/main.rs`, `crates/tampi-core/tests/calibrate_cli.rs`

**Interfaces:**
- Consumes: `parse_pairs`, `resolve_pairs`, `check_label_counts`, `sweep`, `evaluate`, `best_threshold`, `evaluate_scores` (Task 2); `extract_features`; `presets::BALANCED`.
- Produces:
```rust
// bin/tampi-bench/imagededup.rs
#[derive(Debug, Deserialize)]
pub struct ImagededupOutput { pub imagededup_version: String, pub phash_seconds: f64, pub cnn_seconds: f64,
    pub pairs: Vec<ImagededupPair> }
#[derive(Debug, Deserialize)]
pub struct ImagededupPair { pub a: String, pub b: String, pub phash_distance: Option<f32>, pub cnn_cosine: Option<f32> }
pub struct Row { pub method: String, pub threshold: String, pub confusion: Confusion, pub seconds: f64 }
/// `tampi` and `idd.pairs` are index-aligned with `labels`. The command passes presets::BALANCED.
pub fn rows(tampi: &[ScoredPair], balanced: Thresholds, tampi_seconds: f64, idd: &ImagededupOutput, labels: &[bool]) -> Vec<Row>
pub fn markdown(rows: &[Row]) -> String   // | Method | Threshold | Precision | Recall | F1 | Encode s |
```
Threshold column formats: Tampi rows `T_embed {:.3}, T_hash {}`; PHash rows `distance ≤ {:.0}`; CNN rows `cosine ≥ {:.3}`. Precision, recall and F1 are printed with 3 decimals, and seconds with 1.

`scripts/compare_imagededup.py`:
- uv inline metadata: `requires-python = ">=3.10,<3.13"`, `dependencies = ["imagededup==0.3.3"]`.
- CLI: `--images DIR --pairs-json FILE --out FILE`. The pairs file is `[{"a": rel, "b": rel}, ...]`, written by Rust.
- It times `PHash().encode_images(image_dir=images, recursive=True)` and `CNN().encode_images(image_dir=images, recursive=True)` with `time.perf_counter()`.
- For each pair: `PHash.hamming_distance(ha, hb)`, and the CNN cosine computed as `dot / (|a|·|b|)`.
- Keys are normalized with `.replace(os.sep, "/")`. A missing key gives `null`.
- It writes the `ImagededupOutput` JSON, with `imagededup.__version__`.
- Everything runs under `if __name__ == "__main__":`, which Windows multiprocessing needs.

How `tampi-bench compare-imagededup` behaves:
```
tampi-bench compare-imagededup [--images DIR] [--pairs FILE] [--model PATH] [--script scripts/compare_imagededup.py]
```
- It runs the same data checks as `calibrate`.
- It times `extract_features` (Fast) over all images.
- It writes the pairs JSON to a temp dir and runs `uv run <script> --images … --pairs-json … --out …`:
  - if `uv` is not found, it errors with "install uv";
  - if the script exits non-zero, it shows the last 20 lines of its stderr and exits 1.
- It prints `markdown(rows(...))` with these rows, in order:
  - `Tampi Balanced`, at BALANCED;
  - `Tampi best F1`, at the sweep's best-F1 point;
  - `imagededup PHash default` (≤ 10);
  - `imagededup PHash best F1`;
  - `imagededup CNN default` (≥ 0.90);
  - `imagededup CNN best F1`.
- Below the table, it lists pairs that imagededup could not score.

- [ ] **Step 1: Write the failing tests**

```rust
// bin/tampi-bench/imagededup.rs tests
#[test]
fn rows_score_defaults_and_best_thresholds() {
    let labels = [true, true, false, false];
    let pair = |phash: f32, cnn: Option<f32>| ImagededupPair { a: "x".into(), b: "y".into(), phash_distance: Some(phash), cnn_cosine: cnn };
    let idd = ImagededupOutput { imagededup_version: "0.3.3".into(), phash_seconds: 1.0, cnn_seconds: 2.0,
        pairs: vec![pair(2.0, Some(0.95)), pair(14.0, Some(0.85)), pair(30.0, Some(0.60)), pair(9.0, None)] };
    let s = |dup, c: u32| ScoredPair { dup, cosine: c as f32 / 1000.0, hamming: 40 };
    let tampi = [s(true, 970), s(true, 930), s(false, 500), s(false, 800)];
    let r = rows(&tampi, Thresholds { embed: 0.92, hash: 4 }, 3.0, &idd, &labels);
    let c = |tp, fp, fn_, tn| Confusion { tp, fp, fn_, tn };
    let got: Vec<(&str, &str, Confusion)> = r.iter().map(|r| (r.method.as_str(), r.threshold.as_str(), r.confusion)).collect();
    assert_eq!(got, vec![
        ("Tampi Balanced", "T_embed 0.920, T_hash 4", c(2, 0, 0, 2)),
        ("Tampi best F1", "T_embed 0.930, T_hash 0", c(2, 0, 0, 2)),
        ("imagededup PHash default", "distance ≤ 10", c(1, 1, 1, 1)),
        ("imagededup PHash best F1", "distance ≤ 14", c(2, 1, 0, 1)),     // F1 0.8 beats 0.667 at ≤ 2
        ("imagededup CNN default", "cosine ≥ 0.900", c(1, 0, 1, 2)),      // None = not detected → TN here
        ("imagededup CNN best F1", "cosine ≥ 0.850", c(2, 0, 0, 2)),
    ]);
    assert_eq!((r[2].seconds, r[4].seconds), (1.0, 2.0));
}

#[test]
fn markdown_has_one_row_per_method() {
    // markdown(rows) has a header, a separator and 6 rows; precision printed with 3 decimals.
}
```
```rust
// tests/calibrate_cli.rs (append)
#[test]
fn compare_imagededup_names_a_missing_script() {
    // --script <tmp>/missing.py (the script check runs first, before data checks and the model)
    // → exit 1, stderr contains the script path
}
```
Write the commented bodies from their comments.

- [ ] **Step 2: Run the tests and confirm they fail**

Run: `cargo test -p tampi-core --bin tampi-bench -- imagededup; cargo test -p tampi-core --test calibrate_cli compare_imagededup`
Expected: FAIL (module and command missing).

- [ ] **Step 3: Implement the script, the module and the command; check the order is "script exists" → "data checks" → "extract features"**

- [ ] **Step 4: Run the tests, then smoke-test the script on a tiny synthetic set**

Run: `cargo test -p tampi-core; cargo clippy --all-targets -- -D warnings`
Expected: PASS.

Then, as a plumbing check only:
- build a temp calibration dir from `write_family(fixtures/source/src01.jpg)`, with labels as in Task 3's end-to-end test;
- run `tampi-bench compare-imagededup --images <tmp>/images --pairs <tmp>/pairs.csv`.

Expected: a 6-row table; the first run downloads imagededup and the MobileNetV3 weights. This uses synthetic labels and is not committed. If `uv` fails with os error 32, rerun with `UV_LINK_MODE=copy`.

- [ ] **Step 5: Run it on the real calibration set**

Run: `target\release\tampi-bench.exe compare-imagededup > %TEMP%\idd-table.md` (keep the table for Task 9)
Expected: the 6-row table. Tampi Balanced precision matches `docs/calibration.json`.

- [ ] **Step 6: Commit**

`git add -A; git commit -m "feat(bench): compare-imagededup (imagededup 0.3.3 PHash and CNN vs Tampi)"`

---

### Task 9: Record M1 in `docs/benchmarks.md`

**Files:**
- Modify: `docs/benchmarks.md`

**Interfaces:**
- Consumes: `docs/calibration.json`, the Task 8 table, and Task 7's result.
- Produces: the M1 done-criterion, "Presets chosen; results in `docs/benchmarks.md`".

- [ ] **Step 1: Add an "M1 — calibration" section**

It covers:
- **The calibration set:** source dataset and classes, label counts, and how the pairs were proposed (sequence or look-alike, seed 42, 16 per class). It also states the bias: look-alike pairs come from the model's own neighbours, so recall on duplicates the model scores low may be overestimated; sequence pairs offset this.
- **The preset table:** the Task 3 table, including Placeholder 0.92 / 4 and chained negatives.
- **The preset rules,** in one paragraph, pointing to `docs/calibration.json`.
- **The imagededup comparison table** (Task 8) and one sentence on what it shows.
- **The §9.1 result at Loose** (Task 7).

Then update the M0 "Notes for M1 calibration" section, closing the questions it raised:
- the §9.1 preset is Loose;
- how the Blast chain looks under Balanced: rerun `tampi-bench run` on Blast with the release build and record the group count and largest group.

- [ ] **Step 2: Check the numbers against the record**

Run: `cargo test -p tampi-core -- presets` (the record still matches the code), then compare the table's Balanced row with `docs/calibration.json` by eye.
Expected: PASS, and the numbers agree.

- [ ] **Step 3: Commit**

`git add docs/benchmarks.md; git commit -m "docs: M1 calibration results, presets and imagededup comparison"`
