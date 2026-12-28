//! A cleanup plan: which file each duplicate group keeps and which it moves.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::compare::Thresholds;
use crate::error::{Error, Result};
use crate::fsutil::{check_destination, path_key};
use crate::keeper::{KeepRule, pick_keeper};
use crate::report::{Group, REPORT_VERSION, RunReport};

pub const PLAN_VERSION: u32 = 1;

/// What the plan does with one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// The group's keeper; stays put.
    Keep,
    /// A confirmed duplicate; moves to the destination.
    Move,
    /// Grouped with the keeper only through a chain, or across classes; stays put for a human to check.
    Check,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanRow {
    pub group_id: usize,
    pub class: String,
    pub action: Action,
    /// Path relative to the dataset root, `/`-separated.
    pub rel_path: String,
    /// `rel_path` of this group's keeper.
    pub keeper: String,
    /// Scores against the keeper; `None` on the `Keep` row.
    pub cosine: Option<f32>,
    pub hamming: Option<u32>,
    pub file_size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub plan_version: u32,
    pub tampi_version: String,
    pub report_file: String,
    /// FNV-1a 64 of the report file's bytes, 16 hex digits.
    pub report_hash: String,
    pub root: PathBuf,
    pub dest: PathBuf,
    pub thresholds: Thresholds,
    pub keep_rule: KeepRule,
    pub rows: Vec<PlanRow>,
}

fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// The rows of one group when `keeper` is kept: Keep first, then the others by path, each Move or Check
/// by its own score against `keeper`. `build_plan` and the app's swap both use this rule.
pub fn group_rows(report: &RunReport, group: &Group, keeper: usize) -> Result<Vec<PlanRow>> {
    if let Some(&bad) = group.members.iter().find(|&&m| m >= report.images.len()) {
        return Err(Error::Cleanup(format!("group {} names image {bad}, which the report lacks", group.id)));
    }
    if !group.members.contains(&keeper) {
        return Err(Error::Cleanup(format!("image {keeper} is not in group {}", group.id)));
    }
    let thresholds = report.settings.thresholds;
    let keeper_rec = &report.images[keeper];
    let mut rows = vec![PlanRow {
        group_id: group.id,
        class: keeper_rec.class.clone(),
        action: Action::Keep,
        rel_path: keeper_rec.rel_path.clone(),
        keeper: keeper_rec.rel_path.clone(),
        cosine: None,
        hamming: None,
        file_size: keeper_rec.file_size,
    }];

    let mut others: Vec<usize> = group.members.iter().copied().filter(|&m| m != keeper).collect();
    others.sort_by(|&a, &b| report.images[a].rel_path.cmp(&report.images[b].rel_path));
    // The keeper's scores by the other image: a scan of every pair per member is cubic in the group's size.
    let scores: HashMap<usize, _> = group
        .pairs
        .iter()
        .filter(|p| p.a == keeper || p.b == keeper)
        .map(|p| (if p.a == keeper { p.b } else { p.a }, p))
        .collect();
    for m in others {
        let (a, b) = (m.min(keeper), m.max(keeper));
        let pair = scores
            .get(&m)
            .ok_or_else(|| Error::Cleanup(format!("group {} has no score for images {a} and {b}", group.id)))?;
        let rec = &report.images[m];
        let action = if !group.cross_class && thresholds.accepts(pair.cosine, pair.hamming) {
            Action::Move
        } else {
            Action::Check
        };
        rows.push(PlanRow {
            group_id: group.id,
            class: rec.class.clone(),
            action,
            rel_path: rec.rel_path.clone(),
            keeper: keeper_rec.rel_path.clone(),
            cosine: Some(pair.cosine),
            hamming: Some(pair.hamming),
            file_size: rec.file_size,
        });
    }
    Ok(rows)
}

/// Turns a run report into a plan. Fails if the destination is unsafe or the report is inconsistent.
pub fn build_plan(
    report: &RunReport,
    report_file: &str,
    report_bytes: &[u8],
    root: &Path,
    dest: &Path,
    rule: KeepRule,
) -> Result<Plan> {
    if report.report_version != REPORT_VERSION {
        return Err(Error::Cleanup(format!(
            "report version {} is not supported (expected {REPORT_VERSION}); run `tampi-bench run` again",
            report.report_version
        )));
    }
    check_destination(root, dest)?;

    let thresholds = report.settings.thresholds;
    let mut rows = Vec::new();
    for group in &report.groups {
        if group.members.is_empty() {
            return Err(Error::Cleanup(format!("group {} has no members", group.id)));
        }
        if let Some(&bad) = group.members.iter().find(|&&m| m >= report.images.len()) {
            return Err(Error::Cleanup(format!("group {} names image {bad}, which the report lacks", group.id)));
        }
        rows.extend(group_rows(report, group, pick_keeper(&report.images, &group.members, rule))?);
    }

    Ok(Plan {
        plan_version: PLAN_VERSION,
        tampi_version: env!("CARGO_PKG_VERSION").to_string(),
        report_file: report_file.to_string(),
        report_hash: fnv1a_hex(report_bytes),
        root: root.to_path_buf(),
        dest: dest.to_path_buf(),
        thresholds,
        keep_rule: rule,
        rows,
    })
}

/// A plain relative path: `/`-separated segments that are each one normal path component on this
/// platform (so no `.`, `..`, empty segment or drive prefix), with no leading `/` or backslash.
/// Anything else could let `join_rel` reach outside the dataset root.
///
/// On Windows a segment also may not end in `.` or a space, which Windows drops, nor hold a `:`, which names an
/// alternate data stream: either would let a hand-edited row name another row's file under a different spelling.
fn check_plain_relative(path: &str) -> Result<()> {
    let is_normal = |seg: &str| {
        let mut parts = Path::new(seg).components();
        matches!((parts.next(), parts.next()), (Some(Component::Normal(n)), None) if n == seg)
    };
    let aliases = |seg: &str| cfg!(windows) && (seg.ends_with(['.', ' ']) || seg.contains(':'));
    let bad_char = path.starts_with('/') || path.contains(['\\', '\r', '\n']);
    if bad_char || path.split('/').any(|s| s.is_empty() || !is_normal(s) || aliases(s)) {
        return Err(Error::Cleanup(format!("plan path {path:?} is not a plain path inside the dataset")));
    }
    Ok(())
}

impl Plan {
    /// Checks a plan, including a hand-edited one, before it is used.
    pub fn validate(&self) -> Result<()> {
        if self.plan_version != PLAN_VERSION {
            return Err(Error::Cleanup(format!(
                "plan version {} is not supported (expected {PLAN_VERSION})",
                self.plan_version
            )));
        }
        for dir in [&self.root, &self.dest] {
            if dir.to_string_lossy().contains(['\r', '\n']) {
                return Err(Error::Cleanup(format!("{} contains a line break; rename the folder", dir.display())));
            }
        }
        for dir in [&self.root, &self.dest] {
            if !dir.is_absolute() {
                return Err(Error::Cleanup(format!("{} is not an absolute path", dir.display())));
            }
        }
        let mut seen = HashSet::new();
        let mut keep_rows: HashMap<usize, Vec<&PlanRow>> = HashMap::new();
        for row in &self.rows {
            check_plain_relative(&row.rel_path)?;
            check_plain_relative(&row.keeper)?;
            // Compared as the file system does, so a move row cannot name a keeper in another case on Windows.
            if !seen.insert(path_key(&row.rel_path)) {
                return Err(Error::Cleanup(format!("{} appears more than once in the plan", row.rel_path)));
            }
            let entry = keep_rows.entry(row.group_id).or_default();
            if row.action == Action::Keep {
                entry.push(row);
            }
        }
        for row in &self.rows {
            let keeper = match keep_rows[&row.group_id].as_slice() {
                [one] => one.rel_path.as_str(),
                [] => return Err(Error::Cleanup(format!("group {} has no keep row", row.group_id))),
                many => {
                    return Err(Error::Cleanup(format!(
                        "group {} has {} keep rows; it needs exactly one",
                        row.group_id,
                        many.len()
                    )));
                }
            };
            if row.keeper != keeper {
                return Err(Error::Cleanup(format!(
                    "{} names {} as its keeper, but group {} keeps {keeper}",
                    row.rel_path, row.keeper, row.group_id
                )));
            }
        }
        check_destination(&self.root, &self.dest)
    }
}

/// Per-class totals of a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassSummary {
    pub class: String,
    pub groups: usize,
    pub keep: usize,
    pub moves: usize,
    pub check: usize,
    pub move_bytes: u64,
}

/// Totals per class, sorted by class name.
pub fn summarize(plan: &Plan) -> Vec<ClassSummary> {
    let mut group_ids: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
    let mut out: BTreeMap<&str, ClassSummary> = BTreeMap::new();
    for row in &plan.rows {
        let s = out.entry(&row.class).or_insert_with(|| ClassSummary {
            class: row.class.clone(),
            groups: 0,
            keep: 0,
            moves: 0,
            check: 0,
            move_bytes: 0,
        });
        group_ids.entry(&row.class).or_default().insert(row.group_id);
        match row.action {
            Action::Keep => s.keep += 1,
            Action::Move => {
                s.moves += 1;
                s.move_bytes += row.file_size;
            }
            Action::Check => s.check += 1,
        }
    }
    out.into_iter()
        .map(|(class, mut s)| {
            s.groups = group_ids[class].len();
            s
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::PairScore;
    use crate::test_util::{record, test_report};

    fn pair(a: usize, b: usize, cosine: f32, hamming: u32) -> PairScore {
        PairScore { a, b, cosine, hamming }
    }

    /// Image 0 is the keeper (most pixels). Returns the temp dir, root, dest and report.
    fn fixture(pairs: Vec<PairScore>) -> (tempfile::TempDir, PathBuf, PathBuf, RunReport) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("ds");
        std::fs::create_dir_all(&root).unwrap();
        let dest = tmp.path().join("ds_duplicates");
        let images = vec![
            record(0, "cat", "cat/a.jpg", 4000, 3000, 5.0, 1, 900),
            record(1, "cat", "cat/b.jpg", 2000, 1000, 5.0, 2, 100),
            record(2, "cat", "cat/c.jpg", 1000, 1000, 5.0, 3, 50),
        ];
        let groups =
            vec![Group { id: 0, cross_class: false, classes: vec!["cat".into()], members: vec![0, 1, 2], pairs }];
        let report = test_report(&root, images, groups);
        (tmp, root, dest, report)
    }

    fn standard_pairs() -> Vec<PairScore> {
        vec![pair(0, 1, 0.99, 10), pair(0, 2, 0.95, 20), pair(1, 2, 0.975, 10)]
    }

    fn build(report: &RunReport, root: &Path, dest: &Path) -> Result<Plan> {
        build_plan(report, "report.json", b"{}", root, dest, KeepRule::Resolution)
    }

    fn built() -> (tempfile::TempDir, Plan) {
        let (tmp, root, dest, report) = fixture(standard_pairs());
        let plan = build(&report, &root, &dest).unwrap();
        (tmp, plan)
    }

    #[test]
    fn build_plan_moves_direct_matches_and_checks_the_rest() {
        let (_tmp, plan) = built();
        let actions: Vec<_> = plan.rows.iter().map(|r| (r.action, r.rel_path.as_str())).collect();
        assert_eq!(actions, [(Action::Keep, "cat/a.jpg"), (Action::Move, "cat/b.jpg"), (Action::Check, "cat/c.jpg")]);
        assert!(plan.rows.iter().all(|r| r.keeper == "cat/a.jpg"));
        assert_eq!(plan.report_hash, fnv1a_hex(b"{}"));
        assert_eq!(plan.report_hash.len(), 16);
        plan.validate().unwrap();
    }

    #[test]
    fn group_rows_rescores_against_another_keeper() {
        let (_tmp, _root, _dest, report) = fixture(standard_pairs());
        let rows = group_rows(&report, &report.groups[0], 1).unwrap();
        let actions: Vec<_> = rows.iter().map(|r| (r.action, r.rel_path.as_str())).collect();
        assert_eq!(actions, [(Action::Keep, "cat/b.jpg"), (Action::Move, "cat/a.jpg"), (Action::Move, "cat/c.jpg")]);
        assert!(rows.iter().all(|r| r.keeper == "cat/b.jpg"));
        assert_eq!(rows[2].cosine, Some(0.975));
    }

    #[test]
    fn group_rows_with_the_picked_keeper_match_build_plan() {
        let (_tmp, root, dest, report) = fixture(standard_pairs());
        let plan = build(&report, &root, &dest).unwrap();
        assert_eq!(group_rows(&report, &report.groups[0], 0).unwrap(), plan.rows);
    }

    #[test]
    fn group_rows_refuses_a_keeper_outside_the_group() {
        let (_tmp, _root, _dest, report) = fixture(standard_pairs());
        assert!(matches!(group_rows(&report, &report.groups[0], 7), Err(Error::Cleanup(_))));
    }

    #[test]
    fn group_rows_refuses_a_member_the_report_lacks() {
        let (_tmp, _root, _dest, mut report) = fixture(standard_pairs());
        report.groups[0].members.push(9);
        assert!(matches!(group_rows(&report, &report.groups[0], 0), Err(Error::Cleanup(_))));
        assert!(matches!(group_rows(&report, &report.groups[0], 9), Err(Error::Cleanup(_))));
    }

    #[test]
    fn hash_only_match_moves() {
        let (_tmp, root, dest, report) =
            fixture(vec![pair(0, 1, 0.99, 10), pair(0, 2, 0.90, 3), pair(1, 2, 0.975, 10)]);
        let plan = build(&report, &root, &dest).unwrap();
        assert_eq!(plan.rows[2].action, Action::Move);
    }

    #[test]
    fn cross_class_group_never_moves() {
        let (_tmp, root, dest, mut report) = fixture(standard_pairs());
        report.groups[0].cross_class = true;
        let plan = build(&report, &root, &dest).unwrap();
        assert_eq!(plan.rows[1].action, Action::Check);
        assert_eq!(plan.rows[2].action, Action::Check);
    }

    #[test]
    fn rows_carry_size_and_scores() {
        let (_tmp, plan) = built();
        let keep = &plan.rows[0];
        assert_eq!((keep.cosine, keep.hamming, keep.file_size), (None, None, 900));
        let mv = &plan.rows[1];
        assert_eq!((mv.cosine, mv.hamming, mv.file_size), (Some(0.99), Some(10), 100));
    }

    #[test]
    fn missing_pair_is_an_error() {
        let (_tmp, root, dest, report) = fixture(vec![pair(0, 1, 0.99, 10), pair(1, 2, 0.975, 10)]);
        assert!(matches!(build(&report, &root, &dest), Err(Error::Cleanup(_))));
    }

    #[test]
    fn wrong_report_version_is_an_error() {
        let (_tmp, root, dest, mut report) = fixture(standard_pairs());
        report.report_version = REPORT_VERSION + 1;
        assert!(matches!(build(&report, &root, &dest), Err(Error::Cleanup(_))));
    }

    #[test]
    fn validate_refuses_two_keepers() {
        let (_tmp, mut plan) = built();
        plan.rows[1].action = Action::Keep;
        assert!(plan.validate().is_err());
    }

    #[test]
    fn validate_refuses_a_group_without_keeper() {
        let (_tmp, mut plan) = built();
        plan.rows[0].action = Action::Check;
        assert!(plan.validate().is_err());
    }

    #[test]
    fn validate_refuses_duplicate_paths() {
        let (_tmp, mut plan) = built();
        plan.rows[2].rel_path = plan.rows[1].rel_path.clone();
        assert!(plan.validate().is_err());
    }

    #[test]
    fn validate_refuses_a_keeper_that_differs_from_the_keep_row() {
        let (_tmp, mut plan) = built();
        plan.rows[1].keeper = "cat/c.jpg".into();
        assert!(plan.validate().is_err());
    }

    #[test]
    fn validate_refuses_paths_that_leave_the_root() {
        for bad in ["../x.jpg", "a/../../x.jpg", "", "/x.jpg", "a\\b.jpg", "a//b.jpg", "./x.jpg"] {
            let (_tmp, mut plan) = built();
            plan.rows[1].rel_path = bad.into();
            assert!(matches!(plan.validate(), Err(Error::Cleanup(_))), "rel_path {bad:?}");
            let (_tmp, mut plan) = built();
            plan.rows[1].keeper = bad.into();
            assert!(plan.validate().is_err(), "keeper {bad:?}");
        }
        #[cfg(windows)]
        {
            let (_tmp, mut plan) = built();
            plan.rows[1].rel_path = "C:x.jpg".into();
            assert!(plan.validate().is_err());
        }
        let (_tmp, mut plan) = built();
        plan.rows[1].rel_path = "../x.jpg".into();
        assert!(plan.validate().unwrap_err().to_string().contains("../x.jpg"));
    }

    #[test]
    fn validate_refuses_line_breaks_in_paths() {
        let (_tmp, mut plan) = built();
        plan.rows[1].rel_path = "cat/a\nb.jpg".into();
        assert!(plan.validate().is_err());
        let (_tmp, mut plan) = built();
        plan.rows[1].keeper = "cat/a\r.jpg".into();
        assert!(plan.validate().is_err());
        let (_tmp, mut plan) = built();
        plan.root = PathBuf::from("ds\n");
        assert!(plan.validate().unwrap_err().to_string().contains("line break"));
        let (_tmp, mut plan) = built();
        plan.dest = PathBuf::from("ds_duplicates\r");
        assert!(plan.validate().unwrap_err().to_string().contains("line break"));
    }

    #[test]
    fn validate_refuses_relative_root_or_dest() {
        let (_tmp, mut plan) = built();
        plan.root = PathBuf::from("ds");
        assert!(plan.validate().unwrap_err().to_string().contains("absolute"));
        let (_tmp, mut plan) = built();
        plan.dest = PathBuf::from("ds_duplicates");
        assert!(plan.validate().unwrap_err().to_string().contains("absolute"));
    }

    #[cfg(windows)]
    #[test]
    fn validate_refuses_windows_aliases_of_another_row() {
        // Each names cat/a.jpg, the keeper, under another spelling on Windows.
        for bad in
            ["cat/A.JPG", "CAT/a.jpg", "cat/a.jpg.", "cat/a.jpg ", "cat./a.jpg", "cat /a.jpg", "cat/a.jpg::$DATA"]
        {
            let (_tmp, mut plan) = built();
            plan.rows[1].rel_path = bad.into();
            assert!(matches!(plan.validate(), Err(Error::Cleanup(_))), "rel_path {bad:?}");
        }
        let (_tmp, mut plan) = built();
        plan.rows[1].keeper = "cat/a.jpg:x".into();
        assert!(plan.validate().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn validate_accepts_a_colon_in_a_name_on_unix() {
        let (_tmp, mut plan) = built();
        plan.rows[1].rel_path = "a/x:y.jpg".into();
        plan.validate().unwrap();
    }

    #[test]
    fn summarize_counts_per_class() {
        let (_tmp, root, dest, mut report) = fixture(standard_pairs());
        report.images.push(record(3, "dog", "dog/a.jpg", 100, 100, 1.0, 1, 7));
        report.images.push(record(4, "dog", "dog/b.jpg", 50, 50, 1.0, 1, 5));
        report.groups.push(Group {
            id: 1,
            cross_class: false,
            classes: vec!["dog".into()],
            members: vec![3, 4],
            pairs: vec![pair(3, 4, 0.999, 0)],
        });
        let plan = build(&report, &root, &dest).unwrap();
        assert_eq!(
            summarize(&plan),
            vec![
                ClassSummary { class: "cat".into(), groups: 1, keep: 1, moves: 1, check: 1, move_bytes: 100 },
                ClassSummary { class: "dog".into(), groups: 1, keep: 1, moves: 1, check: 0, move_bytes: 5 },
            ]
        );
    }

    #[test]
    fn plan_round_trips_through_json() {
        let (_tmp, plan) = built();
        let json = serde_json::to_string(&plan).unwrap();
        assert!(json.contains("\"action\":\"move\""), "{json}");
        assert!(json.contains("\"keep_rule\":\"resolution\""), "{json}");
        assert_eq!(serde_json::from_str::<Plan>(&json).unwrap(), plan);
    }
}
