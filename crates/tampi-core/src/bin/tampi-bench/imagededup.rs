//! `tampi-bench compare-imagededup`: imagededup 0.3.3 (PHash, CNN) and Tampi
//! on the same labelled pairs (SPEC §9.2).
//!
//! The Python side (`scripts/compare_imagededup.py`, run with `uv`) encodes the
//! whole image folder with each method and scores every labelled pair. Both
//! tools are timed over encoding only, with their own default worker counts.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;
use tampi_core::calibrate::{
    Confusion, PRESET_HASH, ScoredPair, best_f1_point, best_threshold, evaluate, evaluate_scores, sweep,
};
use tampi_core::compare::Thresholds;
use tampi_core::pipeline::Mode;
use tampi_core::{Error, Result};

use crate::calibrate;

/// imagededup's default PHash threshold: Hamming distance ≤ 10.
const PHASH_DEFAULT: f32 = 10.0;
/// imagededup's default CNN threshold: cosine ≥ 0.90.
const CNN_DEFAULT: f32 = 0.90;
const STDERR_TAIL: usize = 20;

#[derive(Debug, Deserialize)]
pub struct ImagededupOutput {
    pub imagededup_version: String,
    pub phash_seconds: f64,
    pub cnn_seconds: f64,
    pub pairs: Vec<ImagededupPair>,
}

#[derive(Debug, Deserialize)]
pub struct ImagededupPair {
    pub a: String,
    pub b: String,
    pub phash_distance: Option<f32>,
    pub cnn_cosine: Option<f32>,
}

pub struct Row {
    pub method: String,
    pub threshold: String,
    pub confusion: Confusion,
    pub seconds: f64,
}

/// The six comparison rows. `tampi` and `idd.pairs` are index-aligned with `labels`.
pub fn rows(
    tampi: &[ScoredPair],
    balanced: Thresholds,
    tampi_seconds: f64,
    idd: &ImagededupOutput,
    labels: &[bool],
) -> Vec<Row> {
    let tampi_label = |t: Thresholds| format!("T_embed {:.3}, T_hash {}", t.embed, t.hash);
    // Tampi's best F1 under the shipped hash rule (T_hash fixed at PRESET_HASH).
    let at_preset_hash: Vec<_> = sweep(tampi).into_iter().filter(|p| p.thresholds.hash == PRESET_HASH).collect();
    let best = best_f1_point(&at_preset_hash);
    let phash: Vec<(Option<f32>, bool)> = idd.pairs.iter().zip(labels).map(|(p, &d)| (p.phash_distance, d)).collect();
    let cnn: Vec<(Option<f32>, bool)> = idd.pairs.iter().zip(labels).map(|(p, &d)| (p.cnn_cosine, d)).collect();
    let (phash_best, phash_best_c) = best_threshold(&phash, false);
    let (cnn_best, cnn_best_c) = best_threshold(&cnn, true);
    let row = |method: &str, threshold: String, confusion: Confusion, seconds: f64| Row {
        method: method.to_string(),
        threshold,
        confusion,
        seconds,
    };
    vec![
        row("Tampi Balanced", tampi_label(balanced), evaluate(tampi, balanced), tampi_seconds),
        row("Tampi best F1", tampi_label(best.thresholds), best.confusion, tampi_seconds),
        row(
            "imagededup PHash default",
            format!("distance ≤ {PHASH_DEFAULT:.0}"),
            evaluate_scores(&phash, PHASH_DEFAULT, false),
            idd.phash_seconds,
        ),
        row("imagededup PHash best F1", format!("distance ≤ {phash_best:.0}"), phash_best_c, idd.phash_seconds),
        row(
            "imagededup CNN default",
            format!("cosine ≥ {CNN_DEFAULT:.3}"),
            evaluate_scores(&cnn, CNN_DEFAULT, true),
            idd.cnn_seconds,
        ),
        row("imagededup CNN best F1", format!("cosine ≥ {cnn_best:.3}"), cnn_best_c, idd.cnn_seconds),
    ]
}

pub fn markdown(rows: &[Row]) -> String {
    let mut s =
        String::from("| Method | Threshold | Precision | Recall | F1 | Encode s |\n|---|---|---|---|---|---|\n");
    for r in rows {
        let c = r.confusion;
        s.push_str(&format!(
            "| {} | {} | {:.3} | {:.3} | {:.3} | {:.1} |\n",
            r.method,
            r.threshold,
            c.precision(),
            c.recall(),
            c.f1(),
            r.seconds
        ));
    }
    s
}

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io { path: path.to_path_buf(), source }
}

/// Run the Python script with `uv`; on failure, show the end of its stderr.
fn run_script(script: &Path, images: &Path, pairs_json: &Path, out: &Path) -> Result<()> {
    eprintln!("running imagededup via uv (the first run downloads imagededup and its model weights)");
    let output = Command::new("uv")
        .arg("run")
        .arg(script)
        .arg("--images")
        .arg(images)
        .arg("--pairs-json")
        .arg(pairs_json)
        .arg("--out")
        .arg(out)
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error::Calibration("uv not found; install uv to run the imagededup comparison".into())
            } else {
                Error::Io { path: script.to_path_buf(), source: e }
            }
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let lines: Vec<&str> = stderr.lines().collect();
        let tail = lines[lines.len().saturating_sub(STDERR_TAIL)..].join("\n");
        let hint = if stderr.contains("os error 32") { "\n(os error 32: retry with UV_LINK_MODE=copy)" } else { "" };
        return Err(Error::Calibration(format!("{} failed ({}):\n{tail}{hint}", script.display(), output.status)));
    }
    Ok(())
}

pub fn cmd_compare_imagededup(images: PathBuf, pairs: PathBuf, model: Option<PathBuf>, script: PathBuf) -> Result<()> {
    if !script.is_file() {
        return Err(Error::Io {
            path: script,
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "imagededup script not found"),
        });
    }
    let data = calibrate::load_data(&images, &pairs)?;
    let (_, features, tampi_seconds) = calibrate::extract(&data, model, Mode::Fast)?;
    let scored = calibrate::score(&data, &features)?;

    // A fixed scratch folder, overwritten on every run: nothing is ever deleted.
    let work = std::env::temp_dir().join("tampi-compare-imagededup");
    std::fs::create_dir_all(&work).map_err(io_err(&work))?;
    let pairs_json = work.join("pairs.json");
    let list: Vec<serde_json::Value> = data.labels.iter().map(|p| serde_json::json!({ "a": p.a, "b": p.b })).collect();
    std::fs::write(&pairs_json, serde_json::to_string(&list).expect("pairs always serialize"))
        .map_err(io_err(&pairs_json))?;
    let out = work.join("imagededup.json");
    run_script(&script, &images, &pairs_json, &out)?;
    let text = std::fs::read_to_string(&out).map_err(io_err(&out))?;
    let idd: ImagededupOutput = serde_json::from_str(&text)
        .map_err(|e| Error::Calibration(format!("{}: unreadable imagededup output: {e}", out.display())))?;
    if idd.pairs.len() != data.labels.len() {
        return Err(Error::Calibration(format!(
            "imagededup scored {} pairs, expected {}",
            idd.pairs.len(),
            data.labels.len()
        )));
    }

    let labels: Vec<bool> = data.labels.iter().map(|p| p.dup).collect();
    println!("imagededup {}; {} labelled pairs", idd.imagededup_version, labels.len());
    println!();
    print!("{}", markdown(&rows(&scored, tampi_core::presets::BALANCED, tampi_seconds, &idd, &labels)));
    let unscored: Vec<String> = idd
        .pairs
        .iter()
        .filter(|p| p.phash_distance.is_none() || p.cnn_cosine.is_none())
        .map(|p| format!("{}, {}", p.a, p.b))
        .collect();
    if !unscored.is_empty() {
        println!();
        println!("imagededup could not score {} pairs (counted as not detected):", unscored.len());
        for p in unscored {
            println!("- {p}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_score_defaults_and_best_thresholds() {
        let labels = [true, true, false, false];
        let pair = |phash: f32, cnn: Option<f32>| ImagededupPair {
            a: "x".into(),
            b: "y".into(),
            phash_distance: Some(phash),
            cnn_cosine: cnn,
        };
        let idd = ImagededupOutput {
            imagededup_version: "0.3.3".into(),
            phash_seconds: 1.0,
            cnn_seconds: 2.0,
            pairs: vec![pair(2.0, Some(0.95)), pair(14.0, Some(0.85)), pair(30.0, Some(0.60)), pair(9.0, None)],
        };
        let s = |dup, c: u32| ScoredPair { dup, cosine: c as f32 / 1000.0, hamming: 40 };
        let tampi = [s(true, 970), s(true, 930), s(false, 500), s(false, 800)];
        let r = rows(&tampi, Thresholds { embed: 0.92, hash: 4 }, 3.0, &idd, &labels);
        let c = |tp, fp, fn_, tn| Confusion { tp, fp, fn_, tn };
        let got: Vec<(&str, &str, Confusion)> =
            r.iter().map(|r| (r.method.as_str(), r.threshold.as_str(), r.confusion)).collect();
        assert_eq!(
            got,
            vec![
                ("Tampi Balanced", "T_embed 0.920, T_hash 4", c(2, 0, 0, 2)),
                ("Tampi best F1", "T_embed 0.930, T_hash 4", c(2, 0, 0, 2)),
                ("imagededup PHash default", "distance ≤ 10", c(1, 1, 1, 1)),
                ("imagededup PHash best F1", "distance ≤ 14", c(2, 1, 0, 1)), // F1 0.8 beats 0.667 at ≤ 2
                ("imagededup CNN default", "cosine ≥ 0.900", c(1, 0, 1, 2)),  // None = not detected → TN here
                ("imagededup CNN best F1", "cosine ≥ 0.850", c(2, 0, 0, 2)),
            ]
        );
        assert_eq!((r[0].seconds, r[2].seconds, r[4].seconds), (3.0, 1.0, 2.0));
    }

    #[test]
    fn markdown_has_one_row_per_method() {
        let row = |method: &str| Row {
            method: method.into(),
            threshold: "t".into(),
            confusion: Confusion { tp: 2, fp: 1, fn_: 1, tn: 4 },
            seconds: 12.34,
        };
        let md = markdown(&[row("A"), row("B"), row("C"), row("D"), row("E"), row("F")]);
        let lines: Vec<&str> = md.lines().collect();
        assert_eq!(lines.len(), 8);
        assert_eq!(lines[0], "| Method | Threshold | Precision | Recall | F1 | Encode s |");
        assert_eq!(lines[2], "| A | t | 0.667 | 0.667 | 0.667 | 12.3 |");
    }
}
