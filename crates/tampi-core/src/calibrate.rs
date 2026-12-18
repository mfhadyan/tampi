//! Threshold calibration on owner-labelled pairs (SPEC §9.2).
//!
//! The labelled pairs are scored with the §6.4 rule ([`Thresholds::accepts`])
//! over a fixed grid, and the Strict / Balanced / Loose presets are picked
//! from that sweep by deterministic rules. Precision floors are checked in
//! integer arithmetic so that no float rounding moves a preset.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::compare::Thresholds;
use crate::compare::find_candidates;
use crate::encoder::Embedding;
use crate::group::group;
use crate::scan::ScanResult;
use crate::{Error, Result};

/// Fewest pairs of each label that calibration accepts.
pub const MIN_LABELS: usize = 20;
/// Balanced is the highest-recall point with precision of at least this (SPEC §9.2).
pub const BALANCED_MIN_PRECISION_PCT: usize = 95;
/// Loose may go down to this precision.
pub const LOOSE_MIN_PRECISION_PCT: usize = 85;
/// The hash sweep covers `0..=HASH_GRID_MAX`.
pub const HASH_GRID_MAX: u32 = 12;
/// Every preset keeps `T_hash` at this value; only `T_embed` is calibrated.
/// The hash is PHash (features v2). At 8 it catches exact and re-encoded copies
/// and many small shifts, crops and rotations that the embedding misses. Larger
/// values link clearly different leaves on the full Blast class: at PHash ≤ 16,
/// one group chained 259 photos (dHash at 7–10 already did this in M1). The
/// sweep still reports `T_hash` 0..=12 for reference.
pub const PRESET_HASH: u32 = 8;

const HEADER: [&str; 3] = ["path_a", "path_b", "label"];

/// One row of `pairs.csv`. Paths are relative to the image folder and use `/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabeledPair {
    pub a: String,
    pub b: String,
    pub dup: bool,
}

fn line_error(line: usize, msg: impl std::fmt::Display) -> Error {
    Error::Calibration(format!("pairs.csv line {line}: {msg}"))
}

/// Parse `pairs.csv`: header `path_a,path_b,label`, then one labelled pair
/// per row. Accepts a UTF-8 BOM, CRLF, `\` in paths, spaces around fields,
/// blank lines, `#` comments and labels in any case.
pub fn parse_pairs(text: &str) -> Result<Vec<LabeledPair>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut header_seen = false;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line_no = i + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        if !header_seen {
            let is_header = fields.len() == HEADER.len()
                && fields.iter().zip(HEADER).all(|(field, want)| field.eq_ignore_ascii_case(want));
            if !is_header {
                return Err(line_error(line_no, "expected the header path_a,path_b,label"));
            }
            header_seen = true;
            continue;
        }
        if fields.len() != 3 {
            return Err(line_error(
                line_no,
                format!("expected 3 fields (path_a,path_b,label), found {}", fields.len()),
            ));
        }
        let a = fields[0].replace('\\', "/");
        let b = fields[1].replace('\\', "/");
        if a.is_empty() || b.is_empty() {
            return Err(line_error(line_no, "empty path"));
        }
        let dup = match fields[2].to_ascii_lowercase().as_str() {
            "dup" => true,
            "not_dup" => false,
            other => return Err(line_error(line_no, format!("label must be dup or not_dup, found {other:?}"))),
        };
        if a == b {
            return Err(line_error(line_no, format!("{a} is paired with itself")));
        }
        let key = if a < b { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) };
        if !seen.insert(key) {
            return Err(line_error(line_no, format!("the pair {a}, {b} is already labelled")));
        }
        out.push(LabeledPair { a, b, dup });
    }
    if !header_seen {
        return Err(line_error(1, "expected the header path_a,path_b,label"));
    }
    Ok(out)
}

/// Refuse fewer than [`MIN_LABELS`] pairs of either label: precision cannot be estimated.
pub fn check_label_counts(pairs: &[LabeledPair]) -> Result<()> {
    let dup = pairs.iter().filter(|p| p.dup).count();
    let not_dup = pairs.len() - dup;
    if dup < MIN_LABELS || not_dup < MIN_LABELS {
        return Err(Error::Calibration(format!(
            "need at least {MIN_LABELS} dup and {MIN_LABELS} not_dup pairs; pairs.csv has {dup} dup and {not_dup} not_dup"
        )));
    }
    Ok(())
}

/// Map each pair to `(index_a, index_b, dup)` in `scan.images`. Every path
/// that is missing from the scan or was skipped by it is named in the error.
pub fn resolve_pairs(scan: &ScanResult, pairs: &[LabeledPair]) -> Result<Vec<(usize, usize, bool)>> {
    let index: HashMap<&str, usize> = scan.images.iter().enumerate().map(|(i, e)| (e.rel_path.as_str(), i)).collect();
    let skipped: HashMap<&str, String> =
        scan.skipped.iter().map(|s| (s.rel_path.as_str(), format!("{:?}", s.reason))).collect();
    let mut problems: Vec<String> = Vec::new();
    let mut note = |path: &str| {
        let msg = match skipped.get(path) {
            Some(reason) => format!("{path} (skipped: {reason})"),
            None => format!("{path} (not found)"),
        };
        if !problems.contains(&msg) {
            problems.push(msg);
        }
    };
    let mut out = Vec::with_capacity(pairs.len());
    for p in pairs {
        match (index.get(p.a.as_str()), index.get(p.b.as_str())) {
            (Some(&a), Some(&b)) => out.push((a, b, p.dup)),
            (a, b) => {
                if a.is_none() {
                    note(&p.a);
                }
                if b.is_none() {
                    note(&p.b);
                }
            }
        }
    }
    if !problems.is_empty() {
        return Err(Error::Calibration(format!("labelled images that cannot be used: {}", problems.join(", "))));
    }
    Ok(out)
}

/// A labelled pair with its two scores.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScoredPair {
    pub dup: bool,
    pub cosine: f32,
    pub hamming: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confusion {
    pub tp: usize,
    pub fp: usize,
    #[serde(rename = "fn")]
    pub fn_: usize,
    pub tn: usize,
}

/// A non-negative fraction, compared without floats.
#[derive(Clone, Copy)]
struct Ratio(usize, usize);

impl Ratio {
    fn cmp(self, other: Ratio) -> Ordering {
        (self.0 as u128 * other.1 as u128).cmp(&(other.0 as u128 * self.1 as u128))
    }
}

impl Confusion {
    fn precision_ratio(&self) -> Ratio {
        if self.tp + self.fp == 0 { Ratio(1, 1) } else { Ratio(self.tp, self.tp + self.fp) }
    }
    fn recall_ratio(&self) -> Ratio {
        if self.tp + self.fn_ == 0 { Ratio(0, 1) } else { Ratio(self.tp, self.tp + self.fn_) }
    }
    fn f1_ratio(&self) -> Ratio {
        let den = 2 * self.tp + self.fp + self.fn_;
        if den == 0 { Ratio(0, 1) } else { Ratio(2 * self.tp, den) }
    }
    fn meets_precision(&self, pct: usize) -> bool {
        100 * self.tp >= pct * (self.tp + self.fp)
    }

    /// `tp / (tp + fp)`; 1.0 when nothing is detected.
    pub fn precision(&self) -> f32 {
        let r = self.precision_ratio();
        r.0 as f32 / r.1 as f32
    }
    /// `tp / (tp + fn)`; 0.0 when there are no duplicates.
    pub fn recall(&self) -> f32 {
        let r = self.recall_ratio();
        r.0 as f32 / r.1 as f32
    }
    /// `2tp / (2tp + fp + fn)`; 0.0 when both precision and recall are undefined or zero.
    pub fn f1(&self) -> f32 {
        let r = self.f1_ratio();
        r.0 as f32 / r.1 as f32
    }

    fn add(&mut self, dup: bool, detected: bool) {
        match (dup, detected) {
            (true, true) => self.tp += 1,
            (false, true) => self.fp += 1,
            (true, false) => self.fn_ += 1,
            (false, false) => self.tn += 1,
        }
    }
}

/// Score `pairs` with the §6.4 rule at `t`.
pub fn evaluate(pairs: &[ScoredPair], t: Thresholds) -> Confusion {
    let mut c = Confusion::default();
    for p in pairs {
        c.add(p.dup, t.accepts(p.cosine, p.hamming));
    }
    c
}

/// `T_embed` grid: 0.700 to 0.990 in steps of 0.005, as `(700 + 5k) / 1000`.
pub fn embed_grid() -> Vec<f32> {
    (0..59u32).map(|k| (700 + 5 * k) as f32 / 1000.0).collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SweepPoint {
    pub thresholds: Thresholds,
    pub confusion: Confusion,
}

/// Every grid point, `T_embed` ascending, then `T_hash` ascending.
pub fn sweep(pairs: &[ScoredPair]) -> Vec<SweepPoint> {
    embed_grid()
        .into_iter()
        .flat_map(|embed| (0..=HASH_GRID_MAX).map(move |hash| Thresholds { embed, hash }))
        .map(|thresholds| SweepPoint { thresholds, confusion: evaluate(pairs, thresholds) })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Presets {
    pub strict: SweepPoint,
    pub balanced: SweepPoint,
    pub loose: SweepPoint,
    /// No stricter zero-false-positive point exists, so Strict is Balanced.
    pub strict_is_balanced: bool,
}

/// The tie-break after the primary metric: higher precision, then higher
/// `T_embed`, then lower `T_hash`.
fn tie_break(a: &SweepPoint, b: &SweepPoint) -> Ordering {
    a.confusion
        .precision_ratio()
        .cmp(b.confusion.precision_ratio())
        .then(a.thresholds.embed.total_cmp(&b.thresholds.embed))
        .then(b.thresholds.hash.cmp(&a.thresholds.hash))
}

fn by_recall(a: &&SweepPoint, b: &&SweepPoint) -> Ordering {
    a.confusion.recall_ratio().cmp(b.confusion.recall_ratio()).then_with(|| tie_break(a, b))
}

/// Pick Strict / Balanced / Loose from a sweep (rules in the M1 plan, "Decisions"),
/// among the points with `T_hash` = [`PRESET_HASH`]:
/// - Balanced: precision ≥ 0.95 and recall > 0, highest recall;
/// - Strict: no looser than Balanced, zero false positives, highest recall (else Balanced);
/// - Loose: no stricter than Balanced, precision ≥ 0.85, highest recall.
///
/// Ties go to higher precision, then higher `T_embed`, then lower `T_hash`.
pub fn choose_presets(points: &[SweepPoint]) -> Result<Presets> {
    let points: Vec<SweepPoint> = points.iter().filter(|p| p.thresholds.hash == PRESET_HASH).copied().collect();
    let balanced = *points
        .iter()
        .filter(|p| p.confusion.tp > 0 && p.confusion.meets_precision(BALANCED_MIN_PRECISION_PCT))
        .max_by(by_recall)
        .ok_or_else(|| {
            let best = points
                .iter()
                .filter(|p| p.confusion.tp > 0)
                .map(|p| p.confusion.precision())
                .fold(None, |m: Option<f32>, x| Some(m.map_or(x, |m| m.max(x))));
            Error::Calibration(format!(
                "no threshold reaches precision 0.95 with recall > 0 (best precision reached: {}); \
                 SPEC §9.2 says to consider the patch-token stage",
                best.map_or("none".to_string(), |b| format!("{b:.3}"))
            ))
        })?;
    let bt = balanced.thresholds;
    let strict = points
        .iter()
        .filter(|p| p.thresholds.embed >= bt.embed && p.thresholds.hash <= bt.hash)
        .filter(|p| p.confusion.fp == 0 && p.confusion.tp > 0)
        .max_by(by_recall)
        .copied()
        .unwrap_or(balanced);
    let loose = points
        .iter()
        .filter(|p| p.thresholds.embed <= bt.embed && p.thresholds.hash >= bt.hash)
        .filter(|p| p.confusion.meets_precision(LOOSE_MIN_PRECISION_PCT))
        .max_by(by_recall)
        .copied()
        .unwrap_or(balanced);
    Ok(Presets { strict, balanced, loose, strict_is_balanced: strict.thresholds == bt })
}

/// The highest-F1 point; ties go to higher precision, then higher `T_embed`, then lower `T_hash`.
///
/// # Panics
/// If `points` is empty ([`sweep`] never returns an empty list).
pub fn best_f1_point(points: &[SweepPoint]) -> SweepPoint {
    *points
        .iter()
        .max_by(|a, b| a.confusion.f1_ratio().cmp(b.confusion.f1_ratio()).then_with(|| tie_break(a, b)))
        .expect("a sweep is never empty")
}

fn detected(score: Option<f32>, threshold: f32, higher_is_dup: bool) -> bool {
    match score {
        Some(s) if higher_is_dup => s >= threshold,
        Some(s) => s <= threshold,
        None => false,
    }
}

/// Score a single-threshold method: a pair is detected when its score is at
/// least (`higher_is_dup`) or at most the threshold. `None` is never detected.
pub fn evaluate_scores(scores: &[(Option<f32>, bool)], threshold: f32, higher_is_dup: bool) -> Confusion {
    let mut c = Confusion::default();
    for &(score, dup) in scores {
        c.add(dup, detected(score, threshold, higher_is_dup));
    }
    c
}

/// The best-F1 threshold among the distinct scores; ties go to higher
/// precision, then the stricter threshold. With no scores at all, nothing is
/// detected and the threshold is infinitely strict.
pub fn best_threshold(scores: &[(Option<f32>, bool)], higher_is_dup: bool) -> (f32, Confusion) {
    let mut candidates: Vec<f32> = scores.iter().filter_map(|&(s, _)| s).collect();
    candidates.sort_by(f32::total_cmp);
    candidates.dedup();
    let strictness = |t: f32| if higher_is_dup { t } else { -t };
    candidates
        .into_iter()
        .map(|t| (t, evaluate_scores(scores, t, higher_is_dup)))
        .max_by(|(ta, a), (tb, b)| {
            a.f1_ratio()
                .cmp(b.f1_ratio())
                .then(a.precision_ratio().cmp(b.precision_ratio()))
                .then(strictness(*ta).total_cmp(&strictness(*tb)))
        })
        .unwrap_or_else(|| {
            let t = if higher_is_dup { f32::INFINITY } else { f32::NEG_INFINITY };
            (t, evaluate_scores(scores, t, higher_is_dup))
        })
}

/// How many `not_dup` pairs end up in one group at `t`: within-class
/// candidates over all images, then union-find (SPEC §6.5 chaining).
pub fn chained_negatives(
    pairs: &[(usize, usize, bool)],
    embeddings: &[Embedding],
    hashes: &[u64],
    class_ids: &[u32],
    t: Thresholds,
) -> usize {
    let candidates = find_candidates(embeddings, hashes, class_ids, false, t);
    let mut group_of = vec![usize::MAX; embeddings.len()];
    for (g, members) in group(embeddings.len(), &candidates).into_iter().enumerate() {
        for m in members {
            group_of[m] = g;
        }
    }
    pairs.iter().filter(|&&(a, b, dup)| !dup && group_of[a] != usize::MAX && group_of[a] == group_of[b]).count()
}

/// M0's placeholder thresholds (SPEC §6.4), kept in the record for reference.
pub const PLACEHOLDER: Thresholds = Thresholds { embed: 0.92, hash: 4 };

/// One preset (or the placeholder) as stored in `docs/calibration.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresetRecord {
    pub embed: f32,
    pub hash: u32,
    pub confusion: Confusion,
    pub precision: f32,
    pub recall: f32,
    pub f1: f32,
    pub chained_negatives: usize,
}

impl PresetRecord {
    pub fn new(thresholds: Thresholds, confusion: Confusion, chained_negatives: usize) -> Self {
        PresetRecord {
            embed: thresholds.embed,
            hash: thresholds.hash,
            confusion,
            precision: confusion.precision(),
            recall: confusion.recall(),
            f1: confusion.f1(),
            chained_negatives,
        }
    }

    pub fn thresholds(&self) -> Thresholds {
        Thresholds { embed: self.embed, hash: self.hash }
    }
}

/// One sweep grid point as stored in the record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SweepRecord {
    pub embed: f32,
    pub hash: u32,
    pub confusion: Confusion,
}

/// `docs/calibration.json`: what the presets were chosen from. It holds no image names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalibrationRecord {
    pub model_id: String,
    pub tampi_version: String,
    pub dup_pairs: usize,
    pub not_dup_pairs: usize,
    pub strict_is_balanced: bool,
    pub strict: PresetRecord,
    pub balanced: PresetRecord,
    pub loose: PresetRecord,
    /// M0's 0.92 / 4, for reference.
    pub placeholder: PresetRecord,
    pub sweep: Vec<SweepRecord>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoder::EMBED_DIM;
    use crate::test_util::*;

    #[test]
    fn parse_pairs_accepts_windows_csv() {
        let text = "\u{feff}path_a,path_b,label\r\nBlast\\a.jpg, Blast/b.jpg ,DUP\r\n\r\n# checked twice\r\nx/c.jpg,x/d.jpg,not_dup\r\n";
        assert_eq!(
            parse_pairs(text).unwrap(),
            vec![
                LabeledPair { a: "Blast/a.jpg".into(), b: "Blast/b.jpg".into(), dup: true },
                LabeledPair { a: "x/c.jpg".into(), b: "x/d.jpg".into(), dup: false },
            ]
        );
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
        let mk = |n: usize, dup: bool| {
            (0..n).map(move |i| LabeledPair { a: format!("{dup}{i}a"), b: format!("{dup}{i}b"), dup })
        };
        let pairs: Vec<_> = mk(19, true).chain(mk(25, false)).collect();
        assert!(check_label_counts(&pairs).unwrap_err().to_string().contains("20"));
        let pairs: Vec<_> = mk(20, true).chain(mk(20, false)).collect();
        assert!(check_label_counts(&pairs).is_ok());
    }

    #[test]
    fn resolve_pairs_names_missing_images() {
        let d = tempfile::tempdir().unwrap();
        write_png(d.path(), "a/1.png", &scene(64, 48));
        write_png(d.path(), "a/2.png", &checker(64, 48, 8));
        let scanned = crate::scan::scan(d.path(), None).unwrap();
        let lp = |a: &str, b: &str, dup| LabeledPair { a: a.into(), b: b.into(), dup };
        assert_eq!(resolve_pairs(&scanned, &[lp("a/1.png", "a/2.png", true)]).unwrap(), vec![(0, 1, true)]);
        let err = resolve_pairs(&scanned, &[lp("a/1.png", "a/9.png", true), lp("b/x.png", "a/2.png", false)])
            .unwrap_err()
            .to_string();
        assert!(err.contains("a/9.png") && err.contains("b/x.png"), "{err}");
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
    fn graded_pairs() -> Vec<ScoredPair> {
        let score = |n: u32| n as f32 / 1000.0;
        let dups = (0..40).map(|i| ScoredPair { dup: true, cosine: score(800 + 5 * i), hamming: 20 });
        let negatives = (0..40).map(|i| ScoredPair { dup: false, cosine: score(500 + 10 * i), hamming: 30 });
        let hard = std::iter::once(ScoredPair { dup: false, cosine: score(930), hamming: 30 });
        dups.chain(negatives).chain(hard).collect()
    }

    #[test]
    fn presets_follow_the_documented_rules() {
        let p = choose_presets(&sweep(&graded_pairs())).unwrap();
        assert_eq!(
            (p.balanced.thresholds, p.balanced.confusion),
            (Thresholds { embed: 0.895, hash: PRESET_HASH }, Confusion { tp: 21, fp: 1, fn_: 19, tn: 40 })
        );
        assert_eq!(
            (p.strict.thresholds, p.strict.confusion),
            (Thresholds { embed: 0.935, hash: PRESET_HASH }, Confusion { tp: 13, fp: 0, fn_: 27, tn: 41 })
        );
        // 0.855 keeps precision at 29/34 = 0.853 >= 0.85 with more recall than 0.865 (27/31).
        assert_eq!(
            (p.loose.thresholds, p.loose.confusion),
            (Thresholds { embed: 0.855, hash: PRESET_HASH }, Confusion { tp: 29, fp: 5, fn_: 11, tn: 36 })
        );
        assert!(!p.strict_is_balanced);
    }

    #[test]
    fn presets_keep_the_hash_at_preset_hash() {
        // 20 dups at cosine 0.99; 10 dups caught only by the hash at Hamming 10 (cosine 0.65, below the grid);
        // 25 negatives at cosine 0.60. A free hash reaches recall 1.0 at T_hash 10 with no false
        // positive, but the presets keep T_hash at PRESET_HASH.
        let p = |dup, cosine: f32, hamming| ScoredPair { dup, cosine, hamming };
        let pairs: Vec<_> = (0..20)
            .map(|_| p(true, 0.99, 30))
            .chain((0..10).map(|_| p(true, 0.65, 10)))
            .chain((0..25).map(|_| p(false, 0.60, 30)))
            .collect();
        let points = sweep(&pairs);
        assert!(points.iter().any(|q| q.thresholds.hash == 10 && q.confusion.tp == 30 && q.confusion.fp == 0));
        let presets = choose_presets(&points).unwrap();
        let hashes = (presets.strict.thresholds.hash, presets.balanced.thresholds.hash, presets.loose.thresholds.hash);
        assert_eq!(hashes, (PRESET_HASH, PRESET_HASH, PRESET_HASH));
        assert_eq!(PRESET_HASH, 8);
        assert_eq!((presets.balanced.thresholds.embed, presets.balanced.confusion.tp), (0.990, 20));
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
        assert_eq!(
            (best.thresholds, best.confusion),
            (Thresholds { embed: 0.930, hash: 0 }, Confusion { tp: 2, fp: 0, fn_: 0, tn: 2 })
        );
    }

    #[test]
    fn best_threshold_maximizes_f1() {
        let s = [
            (Some(10.0), true),
            (Some(12.0), true),
            (Some(30.0), false),
            (Some(9.0), true),
            (Some(25.0), false),
            (None, true),
        ];
        let (t, c) = best_threshold(&s, false);
        assert_eq!((t, c), (12.0, Confusion { tp: 3, fp: 0, fn_: 1, tn: 2 }));
        assert_eq!(evaluate_scores(&s, 10.0, false), Confusion { tp: 2, fp: 0, fn_: 2, tn: 2 });
    }

    #[test]
    fn chained_negatives_counts_pairs_joined_through_a_chain() {
        // A = e0, B = cos θ·e0 + sin θ·e1, C = cos 2θ·e0 + sin 2θ·e1 with cos θ = 0.95:
        // A·B = B·C = 0.95, A·C = 2·0.95² − 1 = 0.805.
        let theta = 0.95f32.acos();
        let at = |angle: f32| {
            let mut e = [0.0; EMBED_DIM];
            e[0] = angle.cos();
            e[1] = angle.sin();
            e
        };
        let embeddings = [at(0.0), at(theta), at(2.0 * theta)];
        let hashes = [0, u64::MAX, 0x5555_5555_5555_5555]; // pairwise Hamming >= 32
        let class_ids = [0, 0, 0];
        let labelled = [(0, 2, false)];
        let loose = Thresholds { embed: 0.92, hash: 4 };
        let scored =
            [ScoredPair { dup: false, cosine: crate::encoder::cosine(&embeddings[0], &embeddings[2]), hamming: 32 }];
        assert_eq!(evaluate(&scored, loose), Confusion { tp: 0, fp: 0, fn_: 0, tn: 1 });
        assert_eq!(chained_negatives(&labelled, &embeddings, &hashes, &class_ids, loose), 1);
        let strict = Thresholds { embed: 0.97, hash: 4 };
        assert_eq!(chained_negatives(&labelled, &embeddings, &hashes, &class_ids, strict), 0);
    }
}
