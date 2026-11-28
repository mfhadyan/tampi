//! SPEC §9.1: synthetic variants must group with their source.
//!
//! Each family (a source photo and its 8 variants) is written to its own class
//! folder, so it is judged alone: the owner's fixtures include several shots of
//! the same plant, and across families those would link variants to their
//! source through sibling photos.
//!
//! Synthetic data never chooses thresholds (§9.1); the presets come from the
//! owner's labelled pairs (`docs/calibration.json`). The photometric variants
//! (exact copy, JPEG q70, brightness ±10 %) must pair directly with their
//! source at the default (Balanced) preset; the test also reports how the
//! geometric variants fare there. The full §9.1 criterion, every variant in its
//! source's group, runs at the **Loose** preset: §9.1 asks whether synthetic
//! near-duplicates are found at all, and the M1 plan settles that it is judged
//! at Loose, not at the default.
//!
//! At Loose (0.950 / 10) that test still fails: 20 of 176 geometric variants
//! fall out, 18 of them the 5 % shift (cosine 0.86–0.94 to their source) and 2
//! the 8 % crop (0.942, 0.946). The owner chose to keep it ignored (M1, O3)
//! until the shift-tolerant patch-token stage; `docs/benchmarks.md` records the
//! gap. Run it with `cargo test --test synth_grouping -- --ignored`.
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use tampi_core::compare::Thresholds;
use tampi_core::report::RunReport;
use tampi_core::synth::{FAMILY_SEP, write_family};

/// Variant tags that only change pixel values, never geometry.
const PHOTOMETRIC_TAGS: [&str; 4] = ["copy", "jpeg70", "bright_p10", "bright_m10"];
const VARIANTS_PER_FAMILY: usize = 8;

/// Family key: the file stem before `FAMILY_SEP` (`a/leaf__rot_p3.jpg` → `leaf`).
fn family_of(rel_path: &str) -> &str {
    let name = rel_path.rsplit('/').next().unwrap();
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    stem.split(FAMILY_SEP).next().unwrap()
}

/// Variant tag, or `None` for the family's source image.
fn tag_of(rel_path: &str) -> Option<&str> {
    let name = rel_path.rsplit('/').next().unwrap();
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    stem.split_once(FAMILY_SEP).map(|(_, tag)| tag)
}

fn is_photometric(rel_path: &str) -> bool {
    tag_of(rel_path).is_some_and(|t| PHOTOMETRIC_TAGS.contains(&t))
}

/// Write one class folder per `fixtures/source` photo holding its family, then
/// run the pipeline at `thresholds` (within-class comparison).
fn synth_report(thresholds: Thresholds) -> Option<(RunReport, usize)> {
    let model = common::model_path()?;
    let out = tempfile::tempdir().unwrap();
    let mut sources: Vec<PathBuf> = std::fs::read_dir(common::workspace().join("fixtures").join("source"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "jpg"))
        .collect();
    sources.sort();
    assert!(sources.len() >= 10);
    for src in &sources {
        write_family(src, &out.path().join(src.file_stem().unwrap())).unwrap();
    }
    let mode = tampi_core::pipeline::Mode::Fast;
    let mut enc = tampi_core::onnx::OnnxEncoder::new(&model, mode.intra_threads()).unwrap();
    let cfg = tampi_core::pipeline::RunConfig {
        root: out.path().into(),
        classes: None,
        thresholds,
        cross_class: false,
        mode,
    };
    let r = tampi_core::pipeline::run(&cfg, &mut enc, &|_| {}, &AtomicBool::default()).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert_eq!(r.images.len(), sources.len() * (VARIANTS_PER_FAMILY + 1));
    Some((r, sources.len()))
}

/// Image id of each family's source.
fn sources(r: &RunReport) -> BTreeMap<&str, usize> {
    r.images.iter().filter(|i| tag_of(&i.rel_path).is_none()).map(|i| (family_of(&i.rel_path), i.id)).collect()
}

/// `(family, variant rel_path)` for every variant not in its source's group.
fn fell_out(r: &RunReport) -> Vec<(String, String)> {
    let mut group_of = vec![None; r.images.len()];
    for g in &r.groups {
        for &m in &g.members {
            group_of[m] = Some(g.id);
        }
    }
    let src = sources(r);
    r.images
        .iter()
        .filter(|i| tag_of(&i.rel_path).is_some())
        .filter(|i| {
            let s = src[family_of(&i.rel_path)];
            group_of[i.id].is_none() || group_of[i.id] != group_of[s]
        })
        .map(|i| (family_of(&i.rel_path).to_string(), i.rel_path.clone()))
        .collect()
}

/// Each variant's direct `(cosine, hamming)` to its source, from `Group.pairs`;
/// `None` when the two are not in the same group.
fn direct_scores(r: &RunReport) -> Vec<(String, Option<(f32, u32)>)> {
    let src = sources(r);
    let mut pair_score = BTreeMap::new();
    for g in &r.groups {
        for p in &g.pairs {
            pair_score.insert((p.a, p.b), (p.cosine, p.hamming));
        }
    }
    r.images
        .iter()
        .filter(|i| tag_of(&i.rel_path).is_some())
        .map(|i| {
            let s = src[family_of(&i.rel_path)];
            let key = (s.min(i.id), s.max(i.id));
            (i.rel_path.clone(), pair_score.get(&key).copied())
        })
        .collect()
}

fn purity(r: &RunReport) -> usize {
    r.groups
        .iter()
        .filter(|g| g.members.iter().map(|&m| family_of(&r.images[m].rel_path)).collect::<BTreeSet<_>>().len() > 1)
        .count()
}

#[test]
fn photometric_variants_group_with_their_source() {
    let Some((r, families)) = synth_report(Thresholds::default()) else { return };
    // Families must be judged on their own: a variant reaching its source only
    // through another photo of the same subject proves nothing about the variant.
    assert_eq!(purity(&r), 0, "groups mix families, so sibling photos can rescue variants");

    let t = Thresholds::default();
    let passes = |s: &Option<(f32, u32)>| s.is_some_and(|(c, h)| c >= t.embed || h <= t.hash);
    let scores = direct_scores(&r);
    let photometric_misses: Vec<_> = scores.iter().filter(|(p, s)| is_photometric(p) && !passes(s)).collect();
    assert!(photometric_misses.is_empty(), "photometric variants that miss their source: {photometric_misses:?}");

    let geometric_total = families * (VARIANTS_PER_FAMILY - PHOTOMETRIC_TAGS.len());
    let direct_misses: Vec<String> = scores
        .iter()
        .filter(|(p, s)| !is_photometric(p) && !passes(s))
        .map(|(p, s)| match s {
            Some((c, h)) => format!("{p} cos {c:.3} ham {h}"),
            None => format!("{p} not grouped"),
        })
        .collect();
    let fell: Vec<String> = fell_out(&r).into_iter().map(|(_, p)| p).collect();
    eprintln!(
        "synthetic grouping at default thresholds: {} of {geometric_total} geometric variants fail the direct \
         pair test with their source: {direct_misses:?}; {} of them are not in their source's group: {fell:?}",
        direct_misses.len(),
        fell.len(),
    );
}

#[test]
#[ignore = "SPEC §9.1 at Loose: 20 of 176 geometric variants fall out (18 shift 5 %, 2 crop 8 %); kept ignored by the owner (M1 O3)"]
fn every_synthetic_variant_groups_with_its_source() {
    let Some((r, _)) = synth_report(tampi_core::presets::LOOSE) else { return };
    assert_eq!(purity(&r), 0);
    let missing = fell_out(&r);
    assert!(missing.is_empty(), "variants that fell out: {missing:?}");
}
