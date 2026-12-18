//! `tampi-bench calibrate`: sweep both thresholds over the owner's labelled
//! pairs and choose the Strict / Balanced / Loose presets (SPEC §9.2).

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use tampi_core::calibrate::{
    CalibrationRecord, LabeledPair, PLACEHOLDER, PresetRecord, ScoredPair, SweepRecord, chained_negatives,
    check_label_counts, choose_presets, evaluate, parse_pairs, resolve_pairs, sweep,
};
use tampi_core::compare::Thresholds;
use tampi_core::encoder::{Embedding, Encoder, cosine};
use tampi_core::features::hamming;
use tampi_core::onnx::OnnxEncoder;
use tampi_core::pipeline::{FeatureResult, Mode, extract_features};
use tampi_core::scan::{ScanResult, scan};
use tampi_core::{Error, Result};

use crate::paths::{default_model, is_inside};
use crate::run::ProgressPrinter;

/// The labelled pairs, resolved against a scan of the image folder.
pub struct CalibrationData {
    pub scan: ScanResult,
    pub labels: Vec<LabeledPair>,
    /// `(index_a, index_b, dup)` into `scan.images`, in `pairs.csv` order.
    pub pairs: Vec<(usize, usize, bool)>,
}

fn missing(path: &Path) -> Error {
    Error::Calibration(format!(
        "data missing: {}. The owner supplies calibration/images/ and calibration/pairs.csv (SPEC §9.2); \
         tampi-bench pairs-suggest prepares them.",
        path.display()
    ))
}

/// Every check that needs no model, in order: both inputs exist, parse,
/// scan, resolve every labelled path, then the label counts.
pub fn load_data(images: &Path, pairs_file: &Path) -> Result<CalibrationData> {
    if !images.is_dir() {
        return Err(missing(images));
    }
    if !pairs_file.is_file() {
        return Err(missing(pairs_file));
    }
    let text =
        std::fs::read_to_string(pairs_file).map_err(|source| Error::Io { path: pairs_file.to_path_buf(), source })?;
    let labels = parse_pairs(&text)?;
    let scan = scan(images, None)?;
    let pairs = resolve_pairs(&scan, &labels)?;
    check_label_counts(&labels)?;
    Ok(CalibrationData { scan, labels, pairs })
}

/// Load the model and extract features for every scanned image. Returns the
/// model ID and the encode time in seconds (model loading excluded) too.
pub fn extract(
    data: &CalibrationData,
    model: Option<PathBuf>,
    mode: Mode,
) -> Result<(String, Vec<FeatureResult>, f64)> {
    let model = model.unwrap_or_else(default_model);
    let mut encoder = OnnxEncoder::new(&model, mode.intra_threads())?;
    eprintln!("model {} ({})", model.display(), encoder.model_id());
    let printer = ProgressPrinter::new();
    let started = std::time::Instant::now();
    let features = extract_features(
        &data.scan.images,
        &mut encoder,
        mode,
        &|p| printer.on_progress(p),
        &AtomicBool::new(false),
        &AtomicBool::new(false),
    )?;
    Ok((encoder.model_id().to_string(), features, started.elapsed().as_secs_f64()))
}

/// Score every labelled pair. A labelled image that failed to decode is an
/// error naming it: dropping its pair would change precision and recall.
pub fn score(data: &CalibrationData, features: &[FeatureResult]) -> Result<Vec<ScoredPair>> {
    let mut failed: Vec<String> = Vec::new();
    for &(a, b, _) in &data.pairs {
        for i in [a, b] {
            if let Err(reason) = &features[i] {
                let msg = format!("{} ({reason:?})", data.scan.images[i].rel_path);
                if !failed.contains(&msg) {
                    failed.push(msg);
                }
            }
        }
    }
    if !failed.is_empty() {
        return Err(Error::Calibration(format!("labelled images failed to decode: {}", failed.join(", "))));
    }
    Ok(data
        .pairs
        .iter()
        .map(|&(a, b, dup)| {
            let (fa, fb) = (features[a].as_ref().unwrap(), features[b].as_ref().unwrap());
            ScoredPair { dup, cosine: cosine(&fa.embedding, &fb.embedding), hamming: hamming(fa.phash, fb.phash) }
        })
        .collect())
}

/// Decoded images as dense arrays for candidate search, and the labelled
/// pairs re-indexed into them.
struct Dense {
    embeddings: Vec<Embedding>,
    hashes: Vec<u64>,
    class_ids: Vec<u32>,
    pairs: Vec<(usize, usize, bool)>,
}

fn dense(data: &CalibrationData, features: &[FeatureResult]) -> Dense {
    let mut d = Dense { embeddings: Vec::new(), hashes: Vec::new(), class_ids: Vec::new(), pairs: Vec::new() };
    let mut dense_of = vec![usize::MAX; features.len()];
    for (i, (entry, f)) in data.scan.images.iter().zip(features).enumerate() {
        if let Ok(f) = f {
            dense_of[i] = d.embeddings.len();
            d.embeddings.push(f.embedding);
            d.hashes.push(f.phash);
            let class = data.scan.classes.iter().position(|c| c.name == entry.class).unwrap_or(usize::MAX);
            d.class_ids.push(class as u32);
        }
    }
    d.pairs = data.pairs.iter().map(|&(a, b, dup)| (dense_of[a], dense_of[b], dup)).collect();
    d
}

fn table(rec: &CalibrationRecord) -> String {
    let mut s = String::from(
        "| Preset | T_embed | T_hash | Precision | Recall | F1 | TP | FP | FN | TN | Chained negatives |\n\
         |---|---|---|---|---|---|---|---|---|---|---|\n",
    );
    for (name, p) in [
        ("Strict", &rec.strict),
        ("Balanced", &rec.balanced),
        ("Loose", &rec.loose),
        ("Placeholder (0.92/4)", &rec.placeholder),
    ] {
        let c = p.confusion;
        s.push_str(&format!(
            "| {name} | {:.3} | {} | {:.3} | {:.3} | {:.3} | {} | {} | {} | {} | {} |\n",
            p.embed, p.hash, p.precision, p.recall, p.f1, c.tp, c.fp, c.fn_, c.tn, p.chained_negatives
        ));
    }
    s
}

pub fn cmd_calibrate(
    images: PathBuf,
    pairs: PathBuf,
    model: Option<PathBuf>,
    mode: Mode,
    record: Option<PathBuf>,
) -> Result<()> {
    if let Some(path) = &record
        && is_inside(path, &images)
    {
        return Err(Error::Io {
            path: path.clone(),
            source: std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "--record is inside the image folder; write it elsewhere",
            ),
        });
    }
    let data = load_data(&images, &pairs)?;
    let (model_id, features, _) = extract(&data, model, mode)?;
    let scored = score(&data, &features)?;
    let points = sweep(&scored);
    let presets = choose_presets(&points)?;

    let d = dense(&data, &features);
    let chained = |t: Thresholds| chained_negatives(&d.pairs, &d.embeddings, &d.hashes, &d.class_ids, t);
    let preset =
        |p: &tampi_core::calibrate::SweepPoint| PresetRecord::new(p.thresholds, p.confusion, chained(p.thresholds));
    let dup_pairs = data.labels.iter().filter(|p| p.dup).count();
    let rec = CalibrationRecord {
        model_id,
        tampi_version: env!("CARGO_PKG_VERSION").to_string(),
        dup_pairs,
        not_dup_pairs: data.labels.len() - dup_pairs,
        strict_is_balanced: presets.strict_is_balanced,
        strict: preset(&presets.strict),
        balanced: preset(&presets.balanced),
        loose: preset(&presets.loose),
        placeholder: PresetRecord::new(PLACEHOLDER, evaluate(&scored, PLACEHOLDER), chained(PLACEHOLDER)),
        sweep: points
            .iter()
            .map(|p| SweepRecord { embed: p.thresholds.embed, hash: p.thresholds.hash, confusion: p.confusion })
            .collect(),
    };

    println!("labels: {} dup, {} not_dup", rec.dup_pairs, rec.not_dup_pairs);
    println!();
    print!("{}", table(&rec));
    if rec.strict_is_balanced {
        println!();
        println!("Strict equals Balanced: no stricter zero-false-positive point has more recall.");
    }
    if let Some(path) = &record {
        let json = serde_json::to_string_pretty(&rec).expect("a record always serializes");
        std::fs::write(path, json + "\n").map_err(|source| Error::Io { path: path.clone(), source })?;
        eprintln!("wrote {}", path.display());
    }
    Ok(())
}
