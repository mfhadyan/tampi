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
        dhash: "0000000000000000".into(),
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
    let images = vec![record(0, "a/x.jpg", 100, 30), record(1, "a/y.jpg", 50, 20)];
    let group = Group {
        id: 0,
        cross_class: false,
        classes: vec!["a".into()],
        members: vec![0, 1],
        pairs: vec![PairScore { a: 0, b: 1, cosine: 0.99, hamming: 0 }],
    };
    common::write_report(&report, &ds, images, vec![group]);
    (d, ds, report)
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
