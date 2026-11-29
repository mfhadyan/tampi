//! Which member of a duplicate group to keep (SPEC §6.6).

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::report::ImageRecord;

/// How the keeper of a group is chosen. Ties always go to the lowest `rel_path`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeepRule {
    /// Most pixels, then sharpest.
    #[default]
    Resolution,
    /// Highest sharpness.
    Sharpest,
    /// Lowest timestamp.
    Earliest,
    /// Biggest file.
    Largest,
}

impl KeepRule {
    /// The rule's name as written in plans, logs and on the command line.
    pub fn name(self) -> &'static str {
        match self {
            KeepRule::Resolution => "resolution",
            KeepRule::Sharpest => "sharpest",
            KeepRule::Earliest => "earliest",
            KeepRule::Largest => "largest",
        }
    }
}

/// Orders images so that the better keeper is `Greater`.
fn preference(a: &ImageRecord, b: &ImageRecord, rule: KeepRule) -> Ordering {
    let by_rule = match rule {
        KeepRule::Resolution => {
            let pixels = |r: &ImageRecord| u64::from(r.width) * u64::from(r.height);
            pixels(a).cmp(&pixels(b)).then_with(|| a.sharpness.total_cmp(&b.sharpness))
        }
        KeepRule::Sharpest => a.sharpness.total_cmp(&b.sharpness),
        KeepRule::Earliest => b.timestamp.cmp(&a.timestamp),
        KeepRule::Largest => a.file_size.cmp(&b.file_size),
    };
    // The lowest rel_path wins a tie, so it ranks higher.
    by_rule.then_with(|| b.rel_path.cmp(&a.rel_path))
}

/// The image id to keep among `members` (ids into `images`). Panics if `members` is empty.
pub fn pick_keeper(images: &[ImageRecord], members: &[usize], rule: KeepRule) -> usize {
    *members
        .iter()
        .max_by(|&&a, &&b| preference(&images[a], &images[b], rule))
        .expect("pick_keeper needs at least one member")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::record;

    fn pick(images: &[ImageRecord], rule: KeepRule) -> usize {
        let members: Vec<usize> = (0..images.len()).collect();
        pick_keeper(images, &members, rule)
    }

    #[test]
    fn resolution_prefers_more_pixels() {
        let images = [record(0, "c", "a.jpg", 3000, 3000, 99.0, 0, 1), record(1, "c", "b.jpg", 4000, 3000, 10.0, 0, 1)];
        assert_eq!(pick(&images, KeepRule::Resolution), 1);
    }

    #[test]
    fn resolution_ties_go_to_sharper() {
        let images = [record(0, "c", "a.jpg", 100, 100, 1.0, 0, 1), record(1, "c", "b.jpg", 100, 100, 2.0, 0, 1)];
        assert_eq!(pick(&images, KeepRule::Resolution), 1);
    }

    #[test]
    fn sharpest_ignores_resolution() {
        let images = [record(0, "c", "a.jpg", 4000, 3000, 1.0, 0, 1), record(1, "c", "b.jpg", 100, 100, 2.0, 0, 1)];
        assert_eq!(pick(&images, KeepRule::Sharpest), 1);
    }

    #[test]
    fn earliest_prefers_lower_timestamp() {
        let images = [record(0, "c", "a.jpg", 1, 1, 1.0, 200, 1), record(1, "c", "b.jpg", 1, 1, 1.0, 100, 1)];
        assert_eq!(pick(&images, KeepRule::Earliest), 1);
    }

    #[test]
    fn largest_prefers_bigger_file() {
        let images = [record(0, "c", "a.jpg", 1, 1, 1.0, 0, 10), record(1, "c", "b.jpg", 1, 1, 1.0, 0, 20)];
        assert_eq!(pick(&images, KeepRule::Largest), 1);
    }

    #[test]
    fn full_tie_goes_to_first_rel_path() {
        let images = [record(0, "c", "b.jpg", 1, 1, 1.0, 0, 1), record(1, "c", "a.jpg", 1, 1, 1.0, 0, 1)];
        for rule in [KeepRule::Resolution, KeepRule::Sharpest, KeepRule::Earliest, KeepRule::Largest] {
            assert_eq!(pick(&images, rule), 1, "{}", rule.name());
        }
    }

    #[test]
    fn rule_names_match_serde() {
        assert_eq!(serde_json::to_string(&KeepRule::Sharpest).unwrap(), "\"sharpest\"");
        assert_eq!(KeepRule::Sharpest.name(), "sharpest");
    }
}
