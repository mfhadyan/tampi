//! Applies a cleanup plan: moves the planned files into the duplicates folder and logs each move.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::csv::write_record;
use crate::fsutil::join_rel;
use crate::plan::{Action, Plan, PlanRow};
use crate::{Error, Result};

/// Column names of the cleanup log, in order.
pub const LOG_HEADER: [&str; 7] =
    ["original_path", "new_path", "method", "group_id", "keeper_path", "similarity", "rule"];

/// The folder inside the destination that holds the logs: `dest/.tampi`.
pub fn state_dir(dest: &Path) -> PathBuf {
    dest.join(".tampi")
}

/// `p` if nothing exists there (a dangling symlink counts as something), otherwise the first free
/// `stem_1.ext`, `stem_2.ext`, ... beside it.
pub fn unique_path(p: &Path) -> PathBuf {
    let taken = |q: &Path| std::fs::symlink_metadata(q).is_ok();
    if !taken(p) {
        return p.to_path_buf();
    }
    let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = p.extension().map(|e| e.to_string_lossy().into_owned());
    (1u64..)
        .map(|n| match &ext {
            Some(ext) => p.with_file_name(format!("{stem}_{n}.{ext}")),
            None => p.with_file_name(format!("{stem}_{n}")),
        })
        .find(|q| !taken(q))
        .expect("an unbounded counter finds a free name")
}

/// Why a planned move was not done.
#[derive(Debug, Clone, PartialEq)]
pub enum SkipReason {
    /// The file is no longer at its planned path.
    SourceMissing,
    /// The file's size differs from the one recorded at scan time, so it was edited since.
    SizeChanged { expected: u64, found: u64 },
    /// The keeper the row points to is gone.
    KeeperMissing,
    /// The rename failed; the message is the operating system's.
    RenameFailed(String),
}

/// A row that was left in place, and why.
#[derive(Debug, Clone, PartialEq)]
pub struct Skipped {
    pub rel_path: String,
    pub reason: SkipReason,
}

/// What [`apply`] did.
#[derive(Debug)]
pub struct ApplyOutcome {
    pub moved: usize,
    pub skipped: Vec<Skipped>,
    /// The log written for this run, or `None` when nothing moved.
    pub log_path: Option<PathBuf>,
}

/// The log of a run in progress; created when the first file has moved.
struct Log {
    file: File,
    path: PathBuf,
}

/// Moves every `Move` row of `plan` into `plan.dest` and logs it.
///
/// The plan is validated first. A row is skipped, not moved, when its file is missing or has a different size
/// than at scan time, or when its keeper is missing. Files are only renamed, never copied or overwritten.
///
/// # Errors
/// Returns an error for an invalid plan, or when a folder, the log or a log row cannot be written. A file whose
/// log row fails is renamed back first, so the log never misses a file that moved.
pub fn apply(plan: &Plan) -> Result<ApplyOutcome> {
    plan.validate()?;
    let mut moved = 0;
    let mut skipped = Vec::new();
    let mut log: Option<Log> = None;
    for row in plan.rows.iter().filter(|r| r.action == Action::Move) {
        let from = join_rel(&plan.root, &row.rel_path);
        let keeper = join_rel(&plan.root, &row.keeper);
        if let Some(reason) = check_row(row, &from, &keeper) {
            skipped.push(Skipped { rel_path: row.rel_path.clone(), reason });
            continue;
        }
        // Computed right before the rename: a rename silently replaces an existing target.
        let to = unique_path(&join_rel(&plan.dest, &row.rel_path));
        if let Some(parent) = to.parent() {
            create_dir(parent)?;
        }
        if let Err(e) = std::fs::rename(&from, &to) {
            skipped.push(Skipped { rel_path: row.rel_path.clone(), reason: SkipReason::RenameFailed(e.to_string()) });
            continue;
        }
        if let Err(e) = log_move(plan, row, &from, &to, &keeper, &mut log) {
            return Err(undo_move(&from, &to, &e));
        }
        moved += 1;
    }
    let log_path = match log {
        Some(Log { file, path }) => {
            file.sync_all().map_err(|source| Error::Io { path: path.clone(), source })?;
            Some(path)
        }
        None => None,
    };
    Ok(ApplyOutcome { moved, skipped, log_path })
}

/// Puts a file back after its log row failed, and returns the error to report. `from` is only reused if nothing
/// has appeared there since the move, so the rename cannot replace anything.
fn undo_move(from: &Path, to: &Path, log_error: &Error) -> Error {
    let free = matches!(std::fs::symlink_metadata(from), Err(e) if e.kind() == std::io::ErrorKind::NotFound);
    let back = if free {
        std::fs::rename(to, from).map_err(|e| e.to_string())
    } else {
        Err(format!("{} is taken again", from.display()))
    };
    match back {
        Ok(()) => Error::Cleanup(format!("could not log the move of {}; it was put back: {log_error}", from.display())),
        Err(why) => Error::Cleanup(format!(
            "moved {} to {} but could not log it, and could not move it back ({why}): {log_error}",
            from.display(),
            to.display()
        )),
    }
}

/// The reason `row` cannot move now, if any.
fn check_row(row: &PlanRow, from: &Path, keeper: &Path) -> Option<SkipReason> {
    let Ok(meta) = std::fs::symlink_metadata(from) else {
        return Some(SkipReason::SourceMissing);
    };
    if meta.len() != row.file_size {
        return Some(SkipReason::SizeChanged { expected: row.file_size, found: meta.len() });
    }
    if std::fs::symlink_metadata(keeper).is_err() {
        return Some(SkipReason::KeeperMissing);
    }
    None
}

fn create_dir(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).map_err(|source| Error::Io { path: dir.to_path_buf(), source })
}

/// Appends the row for one finished move, creating the log (with its header) on the first call.
fn log_move(plan: &Plan, row: &PlanRow, from: &Path, to: &Path, keeper: &Path, log: &mut Option<Log>) -> Result<()> {
    if log.is_none() {
        let dir = state_dir(&plan.dest);
        create_dir(&dir)?;
        let path = unique_path(&dir.join(format!("log-{}.csv", timestamp_now())));
        let mut file = File::create_new(&path).map_err(|source| Error::Io { path: path.clone(), source })?;
        write_line(&mut file, &path, &write_record(&LOG_HEADER))?;
        *log = Some(Log { file, path });
    }
    let Some(log) = log else { unreachable!("the log was just created") };
    let group = row.group_id.to_string();
    let similarity = row.cosine.map(|c| format!("{c:.4}")).unwrap_or_default();
    let line = write_record(&[
        &from.to_string_lossy(),
        &to.to_string_lossy(),
        "move",
        &group,
        &keeper.to_string_lossy(),
        &similarity,
        plan.keep_rule.name(),
    ]);
    write_line(&mut log.file, &log.path, &line)
}

/// Writes `line` and a newline straight to the file, so each row reaches the operating system at once.
fn write_line(file: &mut File, path: &Path, line: &str) -> Result<()> {
    writeln!(file, "{line}")
        .and_then(|()| file.flush())
        .map_err(|source| Error::Io { path: path.to_path_buf(), source })
}

/// The current UTC time as `YYYYMMDD-HHMMSS`.
fn timestamp_now() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    chrono::DateTime::from_timestamp(secs, 0).unwrap_or_default().format("%Y%m%d-%H%M%S").to_string()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::csv::parse_record;
    use crate::fsutil::join_rel;
    use crate::keeper::KeepRule;
    use crate::plan::{Action, Plan, build_plan};
    use crate::report::{Group, PairScore};
    use crate::test_util::{record, test_report};

    struct Fixture {
        tmp: tempfile::TempDir,
        plan: Plan,
    }

    impl Fixture {
        fn root(&self) -> PathBuf {
            self.tmp.path().join("ds")
        }
        fn dest(&self) -> PathBuf {
            self.tmp.path().join("ds_duplicates")
        }
    }

    const X: &[u8] = b"keeper bytes";
    const Y: &[u8] = b"move me";
    const Z: &[u8] = b"check me please";

    /// `ds/a/{x,y,z}.jpg`; x keeps, y moves (cosine 0.99), z is only checked (cosine 0.95, hamming 20).
    fn fixture_named(y_name: &str) -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("ds");
        std::fs::create_dir_all(root.join("a")).unwrap();
        let (x, y, z) = ("a/x.jpg".to_string(), format!("a/{y_name}"), "a/z.jpg".to_string());
        for (rel, bytes) in [(&x, X), (&y, Y), (&z, Z)] {
            std::fs::write(join_rel(&root, rel), bytes).unwrap();
        }
        let images = vec![
            record(0, "a", &x, 4000, 3000, 5.0, 1, X.len() as u64),
            record(1, "a", &y, 2000, 1000, 5.0, 2, Y.len() as u64),
            record(2, "a", &z, 1000, 1000, 5.0, 3, Z.len() as u64),
        ];
        let pair = |a, b, cosine, hamming| PairScore { a, b, cosine, hamming };
        let groups = vec![Group {
            id: 0,
            cross_class: false,
            classes: vec!["a".into()],
            members: vec![0, 1, 2],
            pairs: vec![pair(0, 1, 0.99, 10), pair(0, 2, 0.95, 20), pair(1, 2, 0.975, 10)],
        }];
        let report = test_report(&root, images, groups);
        let dest = tmp.path().join("ds_duplicates");
        let plan = build_plan(&report, "report.json", b"{}", &root, &dest, KeepRule::Resolution).unwrap();
        Fixture { tmp, plan }
    }

    fn fixture() -> Fixture {
        fixture_named("y.jpg")
    }

    fn log_lines(path: &Path) -> Vec<String> {
        std::fs::read_to_string(path).unwrap().lines().map(String::from).collect()
    }

    #[test]
    fn apply_moves_only_move_rows() {
        let f = fixture();
        let out = apply(&f.plan).unwrap();
        assert_eq!((out.moved, out.skipped.len()), (1, 0));
        assert_eq!(std::fs::read(f.dest().join("a").join("y.jpg")).unwrap(), Y);
        assert!(!f.root().join("a").join("y.jpg").exists());
        assert!(f.root().join("a").join("x.jpg").exists());
        assert!(f.root().join("a").join("z.jpg").exists());
    }

    #[test]
    fn apply_writes_a_log_row_per_move() {
        let f = fixture();
        let out = apply(&f.plan).unwrap();
        let log = out.log_path.unwrap();
        assert_eq!(log.parent().unwrap(), state_dir(&f.dest()));
        let lines = log_lines(&log);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], LOG_HEADER.join(","));
        let row = parse_record(&lines[1]).unwrap();
        assert!(row[0].ends_with("y.jpg"));
        assert!(row[1].ends_with("y.jpg"));
        assert!(row[4].ends_with("x.jpg"));
        let rest = [row[2].as_str(), row[3].as_str(), row[5].as_str(), row[6].as_str()];
        assert_eq!(rest, ["move", "0", "0.9900", "resolution"]);
    }

    #[test]
    fn apply_never_overwrites_in_dest() {
        let f = fixture();
        std::fs::create_dir_all(f.dest().join("a")).unwrap();
        std::fs::write(f.dest().join("a").join("y.jpg"), b"old").unwrap();
        let out = apply(&f.plan).unwrap();
        assert_eq!(out.moved, 1);
        assert_eq!(std::fs::read(f.dest().join("a").join("y.jpg")).unwrap(), b"old");
        assert_eq!(std::fs::read(f.dest().join("a").join("y_1.jpg")).unwrap(), Y);
        let row = parse_record(&log_lines(&out.log_path.unwrap())[1]).unwrap();
        assert!(row[1].ends_with("y_1.jpg"));
    }

    #[test]
    fn apply_skips_when_size_changed() {
        let f = fixture();
        std::fs::write(f.root().join("a").join("y.jpg"), b"a longer replacement").unwrap();
        let out = apply(&f.plan).unwrap();
        assert_eq!(out.moved, 0);
        assert_eq!(out.skipped[0].reason, SkipReason::SizeChanged { expected: Y.len() as u64, found: 20 });
        assert!(f.root().join("a").join("y.jpg").exists());
        assert!(out.log_path.is_none());
    }

    #[test]
    fn apply_skips_when_keeper_missing() {
        let f = fixture();
        std::fs::rename(f.root().join("a").join("x.jpg"), f.tmp.path().join("elsewhere.jpg")).unwrap();
        let out = apply(&f.plan).unwrap();
        assert_eq!(out.moved, 0);
        assert_eq!(out.skipped, vec![Skipped { rel_path: "a/y.jpg".into(), reason: SkipReason::KeeperMissing }]);
        assert!(f.root().join("a").join("y.jpg").exists());
    }

    #[test]
    fn apply_twice_moves_nothing_the_second_time() {
        let f = fixture();
        assert_eq!(apply(&f.plan).unwrap().moved, 1);
        let second = apply(&f.plan).unwrap();
        assert_eq!(second.moved, 0);
        assert_eq!(second.skipped[0].reason, SkipReason::SourceMissing);
        assert!(second.log_path.is_none());
    }

    #[test]
    fn apply_refuses_an_invalid_plan_before_moving() {
        let mut f = fixture();
        f.plan.rows[2].action = Action::Keep; // y stays a Move row, so only the up-front check stops it
        assert!(apply(&f.plan).is_err());
        assert!(f.root().join("a").join("y.jpg").exists());
        assert!(!f.dest().exists());
    }

    #[test]
    fn apply_puts_a_file_back_when_the_log_cannot_be_written() {
        let f = fixture();
        std::fs::create_dir_all(f.dest()).unwrap();
        std::fs::write(state_dir(&f.dest()), b"a file where the log folder should be").unwrap();
        assert!(apply(&f.plan).is_err());
        assert_eq!(std::fs::read(f.root().join("a").join("y.jpg")).unwrap(), Y);
        assert!(!f.dest().join("a").join("y.jpg").exists());
    }

    #[test]
    fn apply_handles_commas_and_unicode_in_names() {
        let name = "daun, 1 (salinan) é.jpg";
        let f = fixture_named(name);
        let out = apply(&f.plan).unwrap();
        assert_eq!(out.moved, 1);
        assert_eq!(std::fs::read(f.dest().join("a").join(name)).unwrap(), Y);
        let row = parse_record(&log_lines(&out.log_path.unwrap())[1]).unwrap();
        assert_eq!(row.len(), LOG_HEADER.len());
        assert_eq!(Path::new(&row[0]), f.root().join("a").join(name));
    }

    #[test]
    fn unique_path_counts_up_before_the_extension() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("f.tar.gz");
        assert_eq!(unique_path(&p), p);
        std::fs::write(&p, b"1").unwrap();
        assert_eq!(unique_path(&p), tmp.path().join("f.tar_1.gz"));
        std::fs::write(tmp.path().join("f.tar_1.gz"), b"2").unwrap();
        assert_eq!(unique_path(&p), tmp.path().join("f.tar_2.gz"));
        let bare = tmp.path().join("noext");
        std::fs::write(&bare, b"3").unwrap();
        assert_eq!(unique_path(&bare), tmp.path().join("noext_1"));
    }
}
