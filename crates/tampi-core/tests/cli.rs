mod common;

#[test]
fn synth_cli_writes_families() {
    let d = tempfile::tempdir().unwrap();
    common::write_scene_png(&d.path().join("in/a.png"), false);
    common::write_scene_png(&d.path().join("in/b.png"), true);
    let out = d.path().join("out");
    let st = std::process::Command::new(env!("CARGO_BIN_EXE_tampi-bench"))
        .arg("synth")
        .arg(d.path().join("in"))
        .arg(&out)
        .status()
        .unwrap();
    assert!(st.success());
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 18);
}

#[test]
fn run_without_model_fails_with_hint() {
    let d = tempfile::tempdir().unwrap();
    common::write_scene_png(&d.path().join("a/x.png"), false);
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_tampi-bench"))
        .arg("run")
        .arg(d.path())
        .args(["--model", "no-such-model.onnx"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("export_onnx.py"));
}

#[test]
fn run_refuses_out_inside_the_dataset_root() {
    let d = tempfile::tempdir().unwrap();
    common::write_scene_png(&d.path().join("a/x.png"), false);
    let target = d.path().join("a").join("report.json");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_tampi-bench"))
        .arg("run")
        .arg(d.path())
        .args(["--model", "no-such-model.onnx"])
        .arg("--out")
        .arg(&target)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("inside the dataset root"), "{stderr}");
    assert!(!target.exists());
}

#[test]
fn run_refuses_cache_inside_the_dataset_root() {
    let d = tempfile::tempdir().unwrap();
    common::write_scene_png(&d.path().join("a/x.png"), false);
    let target = d.path().join("cache.db");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_tampi-bench"))
        .arg("run")
        .arg(d.path())
        .args(["--model", "no-such-model.onnx"])
        .arg("--cache")
        .arg(&target)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("inside the dataset root"), "{stderr}");
    assert!(!target.exists());
}

#[test]
fn run_refuses_cache_that_is_not_a_cache_file() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("ds");
    common::write_scene_png(&root.join("a/x.png"), false);
    let victim = d.path().join("report.json");
    std::fs::write(&victim, "{\"keep\": true}").unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_tampi-bench"))
        .arg("run")
        .arg(&root)
        .args(["--model", "no-such-model.onnx"])
        .arg("--cache")
        .arg(&victim)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("not a Tampi cache"), "{stderr}");
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "{\"keep\": true}");
}

#[test]
fn run_writes_report_json() {
    let Some(model) = common::model_path() else { return };
    let d = tempfile::tempdir().unwrap();
    common::write_scene_png(&d.path().join("ds/a/x.png"), false);
    std::fs::copy(d.path().join("ds/a/x.png"), d.path().join("ds/a/x_copy.png")).unwrap();
    common::write_scene_png(&d.path().join("ds/a/y.png"), true);
    let report = d.path().join("report.json");
    // The root is given relative to the working folder; the report must record it absolute.
    let st = std::process::Command::new(env!("CARGO_BIN_EXE_tampi-bench"))
        .current_dir(d.path())
        .arg("run")
        .arg("ds")
        .arg("--model")
        .arg(std::path::absolute(&model).unwrap())
        .arg("--out")
        .arg(&report)
        .status()
        .unwrap();
    assert!(st.success());
    let r: tampi_core::report::RunReport = serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    let root = std::path::Path::new(&r.root);
    assert!(root.is_absolute() && root.ends_with("ds"), "{}", r.root);
    assert_eq!((r.images.len(), r.model_id.as_str()), (3, "dinov3-vits16-cls-160-v1"));
    let g =
        r.groups.iter().find(|g| g.members.iter().any(|&i| r.images[i].rel_path == "a/x.png")).expect("x in a group");
    assert!(g.members.iter().any(|&i| r.images[i].rel_path == "a/x_copy.png"));
}

#[test]
fn run_uses_the_requested_sensitivity() {
    use tampi_core::compare::Thresholds;
    use tampi_core::presets::{LOOSE, STRICT};
    let Some(model) = common::model_path() else { return };
    let d = tempfile::tempdir().unwrap();
    common::write_scene_png(&d.path().join("ds/a/x.png"), false);
    std::fs::copy(d.path().join("ds/a/x.png"), d.path().join("ds/a/x_copy.png")).unwrap();
    common::write_scene_png(&d.path().join("ds/a/y.png"), true);
    let report = d.path().join("r.json");
    let thresholds = |extra: &[&str]| -> Thresholds {
        let st = std::process::Command::new(env!("CARGO_BIN_EXE_tampi-bench"))
            .arg("run")
            .arg(d.path().join("ds"))
            .arg("--model")
            .arg(&model)
            .args(extra)
            .arg("--out")
            .arg(&report)
            .status()
            .unwrap();
        assert!(st.success());
        let r: tampi_core::report::RunReport =
            serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
        r.settings.thresholds
    };
    assert_eq!(thresholds(&["--sensitivity", "strict"]), STRICT);
    assert_eq!(thresholds(&["--sensitivity", "loose", "--t-hash", "0"]), Thresholds { embed: LOOSE.embed, hash: 0 });
}

#[test]
fn run_plan_apply_undo_end_to_end() {
    let Some(model) = common::model_path() else { return };
    let d = tempfile::tempdir().unwrap();
    let ds = d.path().join("ds");
    common::write_scene_png(&ds.join("a/x.png"), false);
    std::fs::copy(ds.join("a/x.png"), ds.join("a/x_copy.png")).unwrap();
    common::write_scene_png(&ds.join("a/y.png"), true);
    let report = d.path().join("report.json");
    let plan = d.path().join("plan.json");
    let bench = |args: &[&std::ffi::OsStr]| {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_tampi-bench")).args(args).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    };
    let run_args =
        ["run".as_ref(), ds.as_os_str(), "--model".as_ref(), model.as_os_str(), "--out".as_ref(), report.as_os_str()];
    bench(&run_args);
    bench(&["plan".as_ref(), report.as_os_str(), "--out".as_ref(), plan.as_os_str()]);
    bench(&["apply".as_ref(), plan.as_os_str()]);
    let dest = d.path().join("ds_duplicates");
    // The two copies tie on resolution and sharpness, so the lower rel_path stays.
    assert!(dest.join("a/x_copy.png").is_file());
    assert!(ds.join("a/x.png").is_file());
    assert!(!ds.join("a/x_copy.png").exists());
    bench(&["undo".as_ref(), dest.as_os_str()]);
    assert!(ds.join("a/x_copy.png").is_file());
}
