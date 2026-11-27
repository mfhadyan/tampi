//! SPEC §9.1: synthetic variants must group with their source.
//!
//! With the M0 placeholder thresholds (`T_embed = 0.92`, `T_hash = 4`), the
//! photometric variants (exact copy, JPEG q70, brightness ±10 %) group with a
//! wide margin, but the geometric extremes (rotation ±3° with black corners,
//! 8 % crop, 5 % shift) score cosine ≈ 0.87–0.93 on close-up leaf photos and do
//! not all group. Synthetic data must not choose thresholds (§9.1), so the full
//! criterion waits for M1's calibrated presets: it is `#[ignore]`d below and the
//! CI test asserts the photometric part and reports the geometric part.
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;

use tampi_core::report::RunReport;
use tampi_core::synth::FAMILY_SEP;

/// Variant tags that only change pixel values, never geometry.
const PHOTOMETRIC_TAGS: [&str; 4] = ["copy", "jpeg70", "bright_p10", "bright_m10"];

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

/// Synthesize families from `fixtures/source` and run the default pipeline.
fn synth_report() -> Option<(RunReport, usize)> {
    let model = common::model_path()?;
    let out = tempfile::tempdir().unwrap();
    let families = tampi_core::synth::synth_dir(&common::workspace().join("fixtures/source"), out.path()).unwrap();
    assert!(families >= 10);
    let mode = tampi_core::pipeline::Mode::Fast;
    let mut enc = tampi_core::onnx::OnnxEncoder::new(&model, mode.intra_threads()).unwrap();
    let cfg = tampi_core::pipeline::RunConfig {
        root: out.path().into(),
        classes: None,
        thresholds: Default::default(),
        cross_class: false,
        mode,
    };
    let r = tampi_core::pipeline::run(&cfg, &mut enc, &|_| {}, &AtomicBool::default()).unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert_eq!(r.images.len(), families * 9);
    Some((r, families))
}

/// `(family, variant rel_path)` for every variant not in its source's group.
fn fell_out(r: &RunReport) -> Vec<(String, String)> {
    let mut group_of = vec![None; r.images.len()];
    for g in &r.groups {
        for &m in &g.members {
            group_of[m] = Some(g.id);
        }
    }
    let mut by_family: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for img in &r.images {
        by_family.entry(family_of(&img.rel_path)).or_default().push(img.id);
    }
    let mut out = Vec::new();
    for (family, ids) in &by_family {
        let src = *ids.iter().find(|&&i| tag_of(&r.images[i].rel_path).is_none()).expect("family has a source");
        for &i in ids.iter().filter(|&&i| i != src) {
            if group_of[i].is_none() || group_of[i] != group_of[src] {
                out.push((family.to_string(), r.images[i].rel_path.clone()));
            }
        }
    }
    out
}

fn purity(r: &RunReport) -> usize {
    r.groups
        .iter()
        .filter(|g| g.members.iter().map(|&m| family_of(&r.images[m].rel_path)).collect::<BTreeSet<_>>().len() > 1)
        .count()
}

#[test]
fn photometric_variants_group_with_their_source() {
    let Some((r, families)) = synth_report() else { return };
    let missing = fell_out(&r);
    let (photometric, geometric): (Vec<_>, Vec<_>) =
        missing.iter().partition(|(_, p)| tag_of(p).is_some_and(|t| PHOTOMETRIC_TAGS.contains(&t)));
    assert!(photometric.is_empty(), "photometric variants that fell out: {photometric:?}");
    let geometric_total = families * (8 - PHOTOMETRIC_TAGS.len());
    eprintln!(
        "synthetic grouping at default thresholds: {} of {geometric_total} geometric variants not grouped with \
         their source {:?}; purity: {} of {} groups contain more than one family",
        geometric.len(),
        geometric.iter().map(|(_, p)| p.as_str()).collect::<Vec<_>>(),
        purity(&r),
        r.groups.len()
    );
}

#[test]
#[ignore = "SPEC §13 v1 criterion; enable once M1 calibrates the thresholds (0.92 is a placeholder)"]
fn every_synthetic_variant_groups_with_its_source() {
    let Some((r, _)) = synth_report() else { return };
    let missing = fell_out(&r);
    assert!(missing.is_empty(), "variants that fell out: {missing:?}");
}
