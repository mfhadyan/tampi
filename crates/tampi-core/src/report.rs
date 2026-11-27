//! Serde types of the JSON run report.

use serde::{Deserialize, Serialize};

use crate::compare::Thresholds;
use crate::features::TimestampSource;
use crate::pipeline::Mode;
use crate::scan::{ClassInfo, SkippedFile};

pub const REPORT_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunReport {
    pub report_version: u32,
    pub tampi_version: String,
    pub model_id: String,
    pub root: String,
    pub settings: RunSettings,
    pub classes: Vec<ClassInfo>,
    pub images: Vec<ImageRecord>,
    pub groups: Vec<Group>,
    pub skipped: Vec<SkippedFile>,
    pub timings_ms: Timings,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunSettings {
    pub thresholds: Thresholds,
    pub cross_class: bool,
    pub mode: Mode,
    /// Class names actually included in the run.
    pub classes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageRecord {
    /// Dense index into `RunReport::images`.
    pub id: usize,
    pub class: String,
    pub rel_path: String,
    pub width: u32,
    pub height: u32,
    pub file_size: u64,
    pub sharpness: f32,
    pub timestamp: i64,
    pub timestamp_source: TimestampSource,
    /// 16 lowercase hex chars (a u64 loses precision in JavaScript).
    pub dhash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub id: usize,
    pub cross_class: bool,
    /// Members' class names, sorted and unique.
    pub classes: Vec<String>,
    pub members: Vec<usize>,
    /// Every member pair (a < b, sorted), not only the candidate pairs.
    pub pairs: Vec<PairScore>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PairScore {
    pub a: usize,
    pub b: usize,
    pub cosine: f32,
    pub hamming: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Timings {
    pub scan: u64,
    pub encode: u64,
    pub compare: u64,
    pub group: u64,
    pub total: u64,
}

pub fn dhash_hex(h: u64) -> String {
    format!("{h:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::SkipReason;

    #[test]
    fn dhash_is_16_hex_chars() {
        assert_eq!(dhash_hex(0xff), "00000000000000ff");
    }

    #[test]
    fn report_round_trips_through_json() {
        let r = RunReport {
            report_version: REPORT_VERSION,
            tampi_version: "0.1.0".into(),
            model_id: "grid-v1".into(),
            root: "D:/data".into(),
            settings: RunSettings {
                thresholds: Thresholds::default(),
                cross_class: false,
                mode: Mode::Background,
                classes: vec!["a".into()],
            },
            classes: vec![ClassInfo { name: "a".into(), image_count: 2 }],
            images: vec![ImageRecord {
                id: 0,
                class: "a".into(),
                rel_path: "a/x.jpg".into(),
                width: 4000,
                height: 3000,
                file_size: 123_456,
                sharpness: 812.25,
                timestamp: 1_710_491_400,
                timestamp_source: TimestampSource::Exif,
                dhash: dhash_hex(0xdead_beef_0123_4567),
            }],
            groups: vec![Group {
                id: 0,
                cross_class: false,
                classes: vec!["a".into()],
                members: vec![0, 1],
                pairs: vec![PairScore { a: 0, b: 1, cosine: 0.987_654_3, hamming: 3 }],
            }],
            skipped: vec![SkippedFile { rel_path: "a/bad.jpg".into(), reason: SkipReason::DecodeFailed("x".into()) }],
            timings_ms: Timings { scan: 1, encode: 2, compare: 3, group: 4, total: 10 },
        };
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(serde_json::from_str::<RunReport>(&json).unwrap(), r);
        assert!(json.contains("\"mode\":\"background\""), "{json}");
        assert!(json.contains("\"kind\":\"decode_failed\""), "{json}");
    }
}
