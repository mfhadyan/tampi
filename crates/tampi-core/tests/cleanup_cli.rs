mod common;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Output;

use tampi_core::features::TimestampSource;
use tampi_core::report::{Group, ImageRecord, PairScore};

fn bench(args: &[&OsStr]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_tampi-bench")).args(args).output().unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn record(id: usize, rel: &str, side: u32, size: u64) -> ImageRecord {
    ImageRecord {
        id,
        class: rel.split('/').next().unwrap().to_string(),
        rel_path: rel.to_string(),
        width: side,
        height: side,
        file_size: size,
        sharpness: 10.0,
        timestamp: 0,
        timestamp_source: TimestampSource::Mtime,
        phash: "0000000000000000".into(),
    }
}

/// `ds/a/x.jpg` (the bigger one, kept) and `ds/a/y.jpg` (a duplicate), plus a report for them.
/// Returns (tmp dir, dataset root, report path).
fn dataset() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let ds = d.path().join("ds");
    std::fs::create_dir_all(ds.join("a")).unwrap();
    std::fs::write(ds.join("a/x.jpg"), vec![1u8; 30]).unwrap();
    std::fs::write(ds.join("a/y.jpg"), vec![2u8; 20]).unwrap();
    let report = d.path().join("report.json");
    write_dataset_report(&report, &ds);
    (d, ds, report)
}

/// The report [`dataset`] writes, with `root` recorded as the dataset root.
fn write_dataset_report(report: &Path, root: &Path) {
    let images = vec![record(0, "a/x.jpg", 100, 30), record(1, "a/y.jpg", 50, 20)];
    let group = Group {
        id: 0,
        cross_class: false,
        classes: vec!["a".into()],
        members: vec![0, 1],
        pairs: vec![PairScore { a: 0, b: 1, cosine: 0.99, hamming: 0 }],
    };
    common::write_report(report, root, images, vec![group]);
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, base, out);
            } else {
                let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
                out.insert(rel, std::fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

#[test]
fn plan_apply_undo_round_trip() {
    let (d, ds, report) = dataset();
    let before = snapshot(&ds);
    let plan = d.path().join("plan.json");

    let o = bench(&["plan".as_ref(), report.as_os_str(), "--out".as_ref(), plan.as_os_str()]);
    assert!(o.status.success(), "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("duplicates go to"), "{out}");
    assert!(out.contains("plan written to"), "{out}");
    assert_eq!(snapshot(&ds), before, "plan must not touch the dataset");

    let o = bench(&["apply".as_ref(), plan.as_os_str()]);
    assert!(o.status.success(), "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("moved 1 files to"), "{out}");
    assert!(out.contains("log: "), "{out}");
    let dest = d.path().join("ds_duplicates");
    assert!(dest.join("a/y.jpg").is_file());
    assert!(ds.join("a/x.jpg").is_file());
    assert!(!ds.join("a/y.jpg").exists());

    let o = bench(&["undo".as_ref(), dest.as_os_str()]);
    assert!(o.status.success(), "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.contains("restored 1 files"), "{out}");
    assert!(out.lines().any(|l| l.starts_with("log: ") && l.contains(".tampi")), "{out}");
    assert!(out.contains("record: "), "{out}");
    assert_eq!(snapshot(&ds), before);
}

#[test]
fn plan_refuses_out_inside_the_root() {
    let (_d, ds, report) = dataset();
    let target = ds.join("a").join("plan.json");
    let o = bench(&["plan".as_ref(), report.as_os_str(), "--out".as_ref(), target.as_os_str()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("inside the dataset root"), "{}", stderr(&o));
    assert!(!target.exists());
}

#[test]
fn plan_with_missing_root_mentions_root_flag() {
    let d = tempfile::tempdir().unwrap();
    let report = d.path().join("report.json");
    common::write_report(&report, Path::new("no/such/dir"), Vec::new(), Vec::new());
    let plan = d.path().join("plan.json");
    let o = bench(&["plan".as_ref(), report.as_os_str(), "--out".as_ref(), plan.as_os_str()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("--root"), "{}", stderr(&o));
}

#[test]
fn plan_refuses_to_inside_the_root() {
    let (d, ds, report) = dataset();
    let plan = d.path().join("plan.json");
    let to = ds.join("dupes");
    let args =
        ["plan".as_ref(), report.as_os_str(), "--out".as_ref(), plan.as_os_str(), "--to".as_ref(), to.as_os_str()];
    let o = bench(&args);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("inside the dataset"), "{}", stderr(&o));
    assert!(!plan.exists());
}

#[test]
fn undo_with_nothing_to_undo_fails_cleanly() {
    let d = tempfile::tempdir().unwrap();
    let o = bench(&["undo".as_ref(), d.path().as_os_str()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("nothing to undo"), "{}", stderr(&o));
}

#[test]
fn plan_refuses_out_inside_the_destination() {
    let (d, _ds, report) = dataset();
    let dest = d.path().join("ds_duplicates");
    assert!(!dest.exists());
    let target = dest.join("plan.json");
    let o = bench(&["plan".as_ref(), report.as_os_str(), "--out".as_ref(), target.as_os_str()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("inside the duplicates folder"), "{}", stderr(&o));
    assert!(!target.exists());
}

#[test]
fn plan_refuses_out_equal_to_the_report() {
    let (d, _ds, report) = dataset();
    let before = std::fs::read(&report).unwrap();
    // Spelled differently from the report path, so only the resolved paths match.
    let target = d.path().join(".").join("report.json");
    let o = bench(&["plan".as_ref(), report.as_os_str(), "--out".as_ref(), target.as_os_str()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("the report itself"), "{}", stderr(&o));
    assert_eq!(std::fs::read(&report).unwrap(), before);
}

#[test]
fn plan_warns_when_the_report_root_is_relative() {
    let (d, _ds, _report) = dataset();
    write_dataset_report(&d.path().join("rel-report.json"), Path::new("ds"));
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_tampi-bench"))
        .current_dir(d.path())
        .args(["plan", "rel-report.json", "--out", "plan.json"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", stderr(&o));
    let err = stderr(&o);
    let warning = "warning: the report's root is relative; resolved it against the current folder: ";
    assert!(err.contains(warning), "{err}");
    let plan: tampi_core::plan::Plan =
        serde_json::from_str(&std::fs::read_to_string(d.path().join("plan.json")).unwrap()).unwrap();
    assert!(plan.root.is_absolute() && plan.root.ends_with("ds"), "{}", plan.root.display());
}

#[test]
fn undo_hint_has_no_trailing_separator() {
    let (d, _ds, report) = dataset();
    let plan = d.path().join("plan.json");
    let mut to = d.path().join("dupes").into_os_string();
    to.push("/");
    let args =
        ["plan".as_ref(), report.as_os_str(), "--out".as_ref(), plan.as_os_str(), "--to".as_ref(), to.as_os_str()];
    let o = bench(&args);
    assert!(o.status.success(), "{}", stderr(&o));
    let o = bench(&["apply".as_ref(), plan.as_os_str()]);
    assert!(o.status.success(), "{}", stderr(&o));
    let out = stdout(&o);
    let line = out.lines().find(|l| l.starts_with("undo: ")).unwrap_or_else(|| panic!("no undo line: {out}"));
    assert!(line.ends_with("dupes\""), "{line}");
}

#[test]
fn plan_checks_the_plan_it_built_before_writing_it() {
    let (d, ds, report) = dataset();
    std::fs::write(ds.join("a/z.jpg"), vec![3u8; 10]).unwrap();
    // x is in both groups, so the plan would keep it twice; apply would refuse that plan.
    let images = vec![record(0, "a/x.jpg", 100, 30), record(1, "a/y.jpg", 50, 20), record(2, "a/z.jpg", 40, 10)];
    let group = |id, b| Group {
        id,
        cross_class: false,
        classes: vec!["a".into()],
        members: vec![0, b],
        pairs: vec![PairScore { a: 0, b, cosine: 0.99, hamming: 0 }],
    };
    common::write_report(&report, &ds, images, vec![group(0, 1), group(1, 2)]);
    let plan = d.path().join("plan.json");
    let o = bench(&["plan".as_ref(), report.as_os_str(), "--out".as_ref(), plan.as_os_str()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stderr(&o).contains("more than once"), "{}", stderr(&o));
    assert!(!plan.exists());
}
