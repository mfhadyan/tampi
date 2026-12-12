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
    assert_eq!(rec.model_id, "dinov3-vits16-cls-160-v1");
    assert_eq!((rec.dup_pairs, rec.not_dup_pairs), (24, 24));
    assert!(rec.strict.embed >= rec.balanced.embed && rec.balanced.embed >= rec.loose.embed);
    assert!(rec.balanced.precision >= 0.95);
    assert_eq!(rec.sweep.len(), 59 * 13);
}

/// Every file under `root` as (rel_path, length, content hash).
fn snapshot(root: &Path) -> Vec<(String, u64, u64)> {
    use std::hash::{Hash, Hasher};
    let mut out: Vec<(String, u64, u64)> = walk(root)
        .into_iter()
        .map(|p| {
            let bytes = std::fs::read(&p).unwrap();
            let mut h = std::collections::hash_map::DefaultHasher::new();
            bytes.hash(&mut h);
            (rel(&p, root), bytes.len() as u64, h.finish())
        })
        .collect();
    out.sort();
    out
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let p = entry.unwrap().path();
        if p.is_dir() { files.extend(walk(&p)) } else { files.push(p) }
    }
    files
}

#[test]
fn pairs_suggest_refuses_out_inside_root_and_existing_session() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("ds");
    common::write_scene_png(&root.join("a/x.png"), false);
    let out = bench()
        .arg("pairs-suggest")
        .arg(&root)
        .arg("--out")
        .arg(root.join("calib"))
        .args(["--model", "no-such-model.onnx"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(e.contains("inside") && !e.contains("export_onnx"), "{e}");
    assert!(!root.join("calib").exists());

    let calib = d.path().join("calib");
    std::fs::create_dir_all(&calib).unwrap();
    std::fs::write(calib.join("label.html"), "earlier session").unwrap();
    let out = bench()
        .arg("pairs-suggest")
        .arg(&root)
        .arg("--out")
        .arg(&calib)
        .args(["--model", "no-such-model.onnx"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(e.contains("already exists") && !e.contains("export_onnx"), "{e}");
    assert_eq!(std::fs::read_to_string(calib.join("label.html")).unwrap(), "earlier session");
}

#[test]
fn pairs_suggest_copies_and_never_touches_the_dataset() {
    let Some(model) = common::model_path() else { return };
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("ds");
    let source = common::workspace().join("fixtures").join("source");
    tampi_core::synth::write_family(&source.join("src01.jpg"), &root.join("Brown spot")).unwrap();
    tampi_core::synth::write_family(&source.join("src24.jpg"), &root.join("leaf")).unwrap();
    let before = snapshot(&root);
    let calib = d.path().join("calib");
    let out = bench()
        .arg("pairs-suggest")
        .arg(&root)
        .arg("--out")
        .arg(&calib)
        .args(["--per-class", "4"])
        .arg("--model")
        .arg(&model)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(stdout.contains("suggested 8 pairs from 2 classes"), "{stdout}");
    assert_eq!(snapshot(&root), before);

    let todo = std::fs::read_to_string(calib.join("pairs-todo.csv")).unwrap();
    let mut lines = todo.lines();
    assert_eq!(lines.next(), Some("path_a,path_b,label"));
    let rows: Vec<Vec<&str>> = lines.map(|l| l.split(',').collect()).collect();
    assert_eq!(rows.len(), 8);
    assert!(rows.iter().all(|r| r.len() == 3 && r[2].is_empty()), "{todo}");
    let mut named: Vec<String> = rows.iter().flat_map(|r| [r[0].to_string(), r[1].to_string()]).collect();
    named.sort();
    named.dedup();
    let mut copied: Vec<String> = walk(&calib.join("images")).iter().map(|p| rel(p, &calib.join("images"))).collect();
    copied.sort();
    assert_eq!(copied, named);
    assert!(calib.join("label.html").is_file());
}

#[test]
fn compare_imagededup_names_a_missing_script() {
    let d = tempfile::tempdir().unwrap();
    let script = d.path().join("missing.py");
    let out = bench()
        .arg("compare-imagededup")
        .arg("--images")
        .arg(d.path().join("none"))
        .arg("--pairs")
        .arg(d.path().join("pairs.csv"))
        .arg("--script")
        .arg(&script)
        .args(["--model", "no-such-model.onnx"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(e.contains("missing.py") && !e.contains("SPEC §9.2"), "{e}");
}

#[test]
fn pairs_suggest_hard_skips_labelled_pairs() {
    let Some(model) = common::model_path() else { return };
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("ds");
    let source = common::workspace().join("fixtures").join("source");
    for s in ["src01.jpg", "src02.jpg", "src03.jpg"] {
        tampi_core::synth::write_family(&source.join(s), &root.join("Brown spot")).unwrap();
    }
    let suggest = |out: &Path, extra: &[&std::ffi::OsStr]| {
        let o = bench()
            .arg("pairs-suggest")
            .arg(&root)
            .arg("--out")
            .arg(out)
            .args(["--hard", "--per-class", "6"])
            .args(extra)
            .arg("--model")
            .arg(&model)
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
        let todo = std::fs::read_to_string(out.join("pairs-todo.csv")).unwrap();
        todo.lines().skip(1).map(|l| l.trim_end_matches(',').to_string()).collect::<Vec<String>>()
    };
    let first = suggest(&d.path().join("r1"), &[]);
    assert!(!first.is_empty());
    let labelled = d.path().join("labelled.csv");
    std::fs::write(&labelled, format!("path_a,path_b,label\n{},not_dup\n", first[0])).unwrap();
    let second = suggest(&d.path().join("r2"), &["--exclude".as_ref(), labelled.as_os_str()]);
    let (a, b) = first[0].split_once(',').unwrap();
    assert!(second.iter().all(|row| row != &format!("{a},{b}") && row != &format!("{b},{a}")), "{second:?}");
}
