//! CLI tests for `calibrate`, `pairs-suggest` and `compare-imagededup`.

mod common;

use std::path::{Path, PathBuf};

fn bench() -> std::process::Command {
    std::process::Command::new(env!("CARGO_BIN_EXE_tampi-bench"))
}

/// `path` relative to `base`, with `/` separators.
fn rel(path: &Path, base: &Path) -> String {
    let r = path.strip_prefix(base).unwrap();
    r.components().map(|c| c.as_os_str().to_str().unwrap()).collect::<Vec<_>>().join("/")
}

/// Families of src01, src24 and src35 in `images/mix/`, and synthetic labels:
/// each source with its own 8 variants (dup) and with the next family's
/// variants (not_dup), src01 → src24 → src35 → src01. Plumbing only: synthetic
/// labels never choose thresholds.
fn synthetic_calibration_set(dir: &Path) -> (PathBuf, PathBuf) {
    let images = dir.join("images");
    let sources = ["src01.jpg", "src24.jpg", "src35.jpg"];
    let families: Vec<Vec<String>> = sources
        .iter()
        .map(|s| {
            let src = common::workspace().join("fixtures").join("source").join(s);
            let written = tampi_core::synth::write_family(&src, &images.join("mix")).unwrap();
            written.iter().map(|p| rel(p, &images)).collect()
        })
        .collect();
    let mut csv = String::from("path_a,path_b,label\n");
    for (k, family) in families.iter().enumerate() {
        let next = &families[(k + 1) % families.len()];
        for variant in &family[1..] {
            csv.push_str(&format!("{},{},dup\n", family[0], variant));
        }
        for variant in &next[1..] {
            csv.push_str(&format!("{},{},not_dup\n", family[0], variant));
        }
    }
    let pairs = dir.join("pairs.csv");
    std::fs::write(&pairs, csv).unwrap();
    (images, pairs)
}

#[test]
fn calibrate_without_data_names_the_owner_step() {
    let d = tempfile::tempdir().unwrap();
    let out = bench()
        .arg("calibrate")
        .arg("--images")
        .arg(d.path().join("none"))
        .arg("--pairs")
        .arg(d.path().join("pairs.csv"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(e.contains("SPEC §9.2") && e.contains("pairs-suggest"), "{e}");
}

#[test]
fn calibrate_rejects_pairs_with_missing_images() {
    let d = tempfile::tempdir().unwrap();
    common::write_scene_png(&d.path().join("images/a/x.png"), false);
    std::fs::write(d.path().join("pairs.csv"), "path_a,path_b,label\na/x.png,a/gone.png,dup\n").unwrap();
    let out = bench()
        .arg("calibrate")
        .arg("--images")
        .arg(d.path().join("images"))
        .arg("--pairs")
        .arg(d.path().join("pairs.csv"))
        .args(["--model", "no-such-model.onnx"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(e.contains("a/gone.png") && !e.contains("export_onnx"), "{e}");
}

#[test]
fn calibrate_runs_end_to_end_on_synthetic_labels() {
    let Some(model) = common::model_path() else { return };
    let d = tempfile::tempdir().unwrap();
    let (images, pairs) = synthetic_calibration_set(d.path());
    let record = d.path().join("rec.json");
    let out = bench()
        .arg("calibrate")
        .arg("--images")
        .arg(&images)
        .arg("--pairs")
        .arg(&pairs)
        .arg("--model")
        .arg(&model)
        .arg("--record")
        .arg(&record)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    println!("{stdout}");
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(stdout.contains("labels: 24 dup, 24 not_dup") && stdout.contains("| Balanced |"), "{stdout}");
    let rec: tampi_core::calibrate::CalibrationRecord =
        serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
    assert_eq!(rec.model_id, "dinov3-vits16-cls-v1");
    assert_eq!((rec.dup_pairs, rec.not_dup_pairs), (24, 24));
    assert!(rec.strict.embed >= rec.balanced.embed && rec.balanced.embed >= rec.loose.embed);
    assert!(rec.balanced.precision >= 0.95);
    assert_eq!(rec.sweep.len(), 59 * 13);
}
