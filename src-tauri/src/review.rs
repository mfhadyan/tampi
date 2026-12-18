//! The cleanup plan while the user edits it on the Review screen: Keep both and Swap. No Tauri types.

use std::collections::HashSet;
use std::path::Path;

use serde::Serialize;
use tampi_core::fsutil::join_rel;
use tampi_core::keeper::KeepRule;
use tampi_core::plan::{Action, Plan, PlanRow, build_plan, group_rows};
use tampi_core::report::RunReport;
use tampi_core::{Error, Result};

/// One non-Keep plan row, as the UI shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RowView {
    pub group_id: usize,
    pub class: String,
    pub action: Action,
    pub rel_path: String,
    pub keeper: String,
    pub cosine: f32,
    pub hamming: u32,
    pub file_size: u64,
    /// The user's Keep both holds it back: in the kept set and it would move without it.
    pub kept_back: bool,
    /// `join_rel(root, rel_path)`, the platform path.
    pub src: String,
    pub keeper_src: String,
}

pub struct Review {
    report: RunReport,
    plan: Plan,
    /// Rel paths the user chose to keep.
    kept: HashSet<String>,
}

impl Review {
    pub fn new(report: RunReport, root: &Path, dest: &Path, rule: KeepRule) -> Result<Review> {
        let plan = build_plan(
            &report,
            "(app scan)",
            &serde_json::to_vec(&report).map_err(|e| Error::Cleanup(e.to_string()))?,
            root,
            dest,
            rule,
        )?;
        Ok(Review { report, plan, kept: HashSet::new() })
    }

    fn view(&self, row: &PlanRow) -> RowView {
        let (cosine, hamming) = (row.cosine.unwrap_or(0.0), row.hamming.unwrap_or(0));
        let kept_back = row.action == Action::Check
            && self.kept.contains(&row.rel_path)
            && self.plan.thresholds.accepts(cosine, hamming);
        RowView {
            group_id: row.group_id,
            class: row.class.clone(),
            action: row.action,
            rel_path: row.rel_path.clone(),
            keeper: row.keeper.clone(),
            cosine,
            hamming,
            file_size: row.file_size,
            kept_back,
            src: join_rel(&self.plan.root, &row.rel_path).to_string_lossy().into_owned(),
            keeper_src: join_rel(&self.plan.root, &row.keeper).to_string_lossy().into_owned(),
        }
    }

    /// Every non-Keep row, in plan order.
    pub fn rows(&self) -> Vec<RowView> {
        self.plan.rows.iter().filter(|r| r.action != Action::Keep).map(|r| self.view(r)).collect()
    }

    pub fn groups(&self) -> usize {
        self.report.groups.len()
    }

    /// Hamming above this is a look-alike.
    pub fn t_hash(&self) -> u32 {
        self.plan.thresholds.hash
    }

    /// Keep both (`on`) turns a Move row into a held-back Check; off turns it back.
    pub fn set_stays(&mut self, rel_path: &str, on: bool) -> Result<RowView> {
        let idx = self.plan.rows.iter().position(|r| r.rel_path == rel_path);
        let idx = idx
            .filter(|&i| {
                let row = &self.plan.rows[i];
                if on { row.action == Action::Move } else { self.view(row).kept_back }
            })
            .ok_or_else(|| Error::Cleanup(format!("{rel_path} is not a pair you can change")))?;
        if on {
            self.kept.insert(rel_path.to_string());
            self.plan.rows[idx].action = Action::Check;
        } else {
            self.kept.remove(rel_path);
            let row = &mut self.plan.rows[idx];
            let (cosine, hamming) = (row.cosine.unwrap_or(0.0), row.hamming.unwrap_or(0));
            row.action = if self.plan.thresholds.accepts(cosine, hamming) { Action::Move } else { Action::Check };
        }
        Ok(self.view(&self.plan.rows[idx]))
    }

    /// Recomputes one group around another keeper; kept-back edits survive.
    pub fn swap(&mut self, group_id: usize, new_keeper: &str) -> Result<Vec<RowView>> {
        let group = self
            .report
            .groups
            .iter()
            .find(|g| g.id == group_id)
            .ok_or_else(|| Error::Cleanup(format!("no group {group_id}")))?;
        let keeper = group
            .members
            .iter()
            .copied()
            .find(|&m| self.report.images.get(m).is_some_and(|i| i.rel_path == new_keeper))
            .ok_or_else(|| Error::Cleanup(format!("{new_keeper} is not in group {group_id}")))?;
        let mut rows = group_rows(&self.report, group, keeper)?;
        for row in &mut rows {
            if row.action == Action::Move && self.kept.contains(&row.rel_path) {
                row.action = Action::Check;
            }
        }
        let first = self.plan.rows.iter().position(|r| r.group_id == group_id).unwrap_or(self.plan.rows.len());
        self.plan.rows.retain(|r| r.group_id != group_id);
        self.plan.rows.splice(first..first, rows);
        Ok(self
            .plan
            .rows
            .iter()
            .filter(|r| r.group_id == group_id && r.action != Action::Keep)
            .map(|r| self.view(r))
            .collect())
    }

    pub fn into_plan(self) -> Plan {
        self.plan
    }
}

/// Shared with the session tests (Task 6).
#[cfg(test)]
pub(crate) mod test_fixture {
    use super::*;
    use tampi_core::features::TimestampSource;
    use tampi_core::pipeline::Mode;
    use tampi_core::presets::BALANCED;
    use tampi_core::report::{Group, ImageRecord, PairScore, REPORT_VERSION, RunSettings, Timings};

    /// A temp dataset `ds/cat/`, its sibling dest, and a Review over a, b, c in one group.
    pub struct Fixture {
        pub _tmp: tempfile::TempDir,
        pub root: std::path::PathBuf,
        pub dest: std::path::PathBuf,
        pub review: Review,
    }

    pub fn fixture() -> Fixture {
        fixture_named("cat/a.jpg")
    }

    pub fn fixture_named(a: &str) -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("ds");
        std::fs::create_dir_all(root.join("cat")).unwrap();
        let dest = tmp.path().join("ds_duplicates");
        let rec = |id: usize, rel: &str, w: u32, h: u32, file_size: u64| ImageRecord {
            id,
            class: "cat".into(),
            rel_path: rel.into(),
            width: w,
            height: h,
            file_size,
            sharpness: 1.0,
            timestamp: 0,
            timestamp_source: TimestampSource::Mtime,
            phash: "0000000000000000".into(),
        };
        let pair = |a, b, cosine, hamming| PairScore { a, b, cosine, hamming };
        let report = RunReport {
            report_version: REPORT_VERSION,
            tampi_version: "test".into(),
            model_id: "test".into(),
            root: root.to_string_lossy().into_owned(),
            settings: RunSettings {
                thresholds: BALANCED,
                cross_class: false,
                mode: Mode::Fast,
                classes: vec!["cat".into()],
            },
            classes: vec![],
            images: vec![
                rec(0, a, 4000, 3000, 900),
                rec(1, "cat/b.jpg", 2000, 1000, 100),
                rec(2, "cat/c.jpg", 1000, 1000, 50),
            ],
            groups: vec![Group {
                id: 0,
                cross_class: false,
                classes: vec!["cat".into()],
                members: vec![0, 1, 2],
                pairs: vec![pair(0, 1, 0.99, 10), pair(0, 2, 0.95, 20), pair(1, 2, 0.975, 10)],
            }],
            skipped: vec![],
            timings_ms: Timings::default(),
        };
        let review = Review::new(report, &root, &dest, KeepRule::Resolution).unwrap();
        Fixture { _tmp: tmp, root, dest, review }
    }
}

#[cfg(test)]
mod tests {
    use super::test_fixture::*;
    use super::*;
    use tampi_core::fsutil::join_rel;

    fn summary(rows: &[RowView]) -> Vec<(&str, Action, bool)> {
        rows.iter().map(|r| (r.rel_path.as_str(), r.action, r.kept_back)).collect()
    }

    #[test]
    fn new_lists_every_non_keep_row() {
        let f = fixture();
        let rows = f.review.rows();
        assert_eq!(summary(&rows), [("cat/b.jpg", Action::Move, false), ("cat/c.jpg", Action::Check, false)]);
        assert_eq!(rows[0].keeper, "cat/a.jpg");
        assert_eq!((f.review.groups(), f.review.t_hash()), (1, 8));
    }

    #[test]
    fn set_stays_turns_a_move_into_kept_back_and_back() {
        let mut f = fixture();
        let r = f.review.set_stays("cat/b.jpg", true).unwrap();
        assert_eq!((r.action, r.kept_back), (Action::Check, true));
        let r = f.review.set_stays("cat/b.jpg", false).unwrap();
        assert_eq!((r.action, r.kept_back), (Action::Move, false));
    }

    #[test]
    fn set_stays_refuses_a_row_that_is_not_moving() {
        let mut f = fixture();
        assert!(f.review.set_stays("cat/c.jpg", true).is_err());
        assert!(f.review.set_stays("cat/b.jpg", false).is_err());
        assert!(f.review.set_stays("cat/zzz.jpg", true).is_err());
    }

    #[test]
    fn swap_rescores_the_group_and_keeps_kept_back_edits() {
        let mut f = fixture();
        assert_eq!(
            summary(&f.review.swap(0, "cat/b.jpg").unwrap()),
            [("cat/a.jpg", Action::Move, false), ("cat/c.jpg", Action::Move, false)]
        );
        f.review.set_stays("cat/c.jpg", true).unwrap();
        assert_eq!(
            summary(&f.review.swap(0, "cat/a.jpg").unwrap()),
            [("cat/b.jpg", Action::Move, false), ("cat/c.jpg", Action::Check, false)]
        );
        assert_eq!(
            summary(&f.review.swap(0, "cat/b.jpg").unwrap()),
            [("cat/a.jpg", Action::Move, false), ("cat/c.jpg", Action::Check, true)]
        );
        assert!(f.review.swap(0, "cat/nope.jpg").is_err());
        assert!(f.review.swap(9, "cat/a.jpg").is_err());
    }

    #[test]
    fn swap_onto_a_kept_back_photo_and_back_keeps_it_kept_back() {
        let mut f = fixture();
        f.review.set_stays("cat/b.jpg", true).unwrap();
        // b becomes the keeper, so it has no row; a and c now move.
        assert_eq!(
            summary(&f.review.swap(0, "cat/b.jpg").unwrap()),
            [("cat/a.jpg", Action::Move, false), ("cat/c.jpg", Action::Move, false)]
        );
        // Back on a, b is a kept-back pair again.
        assert_eq!(
            summary(&f.review.swap(0, "cat/a.jpg").unwrap()),
            [("cat/b.jpg", Action::Check, true), ("cat/c.jpg", Action::Check, false)]
        );
    }

    #[test]
    fn swap_twice_restores_the_group() {
        let mut f = fixture();
        let before = f.review.rows();
        f.review.swap(0, "cat/b.jpg").unwrap();
        f.review.swap(0, "cat/a.jpg").unwrap();
        assert_eq!(f.review.rows(), before);
    }

    #[test]
    fn rows_carry_platform_paths_for_odd_names() {
        let f = fixture_named("cat/a b ü#%.jpg");
        let r = &f.review.rows()[0];
        assert_eq!(r.keeper_src, join_rel(&f.root, "cat/a b ü#%.jpg").to_string_lossy());
        assert_eq!(r.src, join_rel(&f.root, &r.rel_path).to_string_lossy());
    }

    #[test]
    fn into_plan_validates_after_edits() {
        let mut f = fixture();
        f.review.swap(0, "cat/b.jpg").unwrap();
        f.review.set_stays("cat/c.jpg", true).unwrap();
        let plan = f.review.into_plan();
        plan.validate().unwrap();
        assert_eq!(plan.dest, f.dest);
    }
}
