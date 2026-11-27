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
