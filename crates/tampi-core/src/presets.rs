//! Calibrated sensitivity presets (SPEC §6.4, §9.2).
//!
//! The values are copied from `docs/calibration.json`, chosen by
//! `tampi-bench calibrate` on the owner's labelled pairs for the model
//! `dinov3-vits16-cls-160-v1`; a test keeps the two in step. They are only valid
//! for that model.

use serde::{Deserialize, Serialize};

use crate::compare::Thresholds;

/// Zero false positives on the calibration set (precision 1.000, recall 0.790).
pub const STRICT: Thresholds = Thresholds { embed: 0.970, hash: 8 };
/// The default: precision ≥ 0.95 with the most recall (precision 0.958, recall 0.876).
pub const BALANCED: Thresholds = Thresholds { embed: 0.955, hash: 8 };
/// Precision ≥ 0.85 with the most recall (precision 0.888, recall 0.905).
pub const LOOSE: Thresholds = Thresholds { embed: 0.940, hash: 8 };

/// The UI's sensitivity choice: Strict · Balanced · Loose (SPEC §6.4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sensitivity {
    Strict,
    #[default]
    Balanced,
    Loose,
}

impl Sensitivity {
    pub fn thresholds(self) -> Thresholds {
        match self {
            Sensitivity::Strict => STRICT,
            Sensitivity::Balanced => BALANCED,
            Sensitivity::Loose => LOOSE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_match_the_calibration_record() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/calibration.json");
        let rec: crate::calibrate::CalibrationRecord =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(rec.model_id, crate::onnx::MODEL_ID);
        let milli = |x: f32| (x * 1000.0).round() as i32;
        for (name, code, r) in
            [("strict", STRICT, &rec.strict), ("balanced", BALANCED, &rec.balanced), ("loose", LOOSE, &rec.loose)]
        {
            assert_eq!((milli(code.embed), code.hash), (milli(r.embed), r.hash), "{name}");
        }
        assert!(rec.balanced.precision >= 0.95);
    }

    #[test]
    fn presets_nest_and_default_is_balanced() {
        const { assert!(STRICT.embed >= BALANCED.embed && BALANCED.embed >= LOOSE.embed) };
        const { assert!(STRICT.hash <= BALANCED.hash && BALANCED.hash <= LOOSE.hash) };
        assert_eq!(Thresholds::default(), BALANCED);
        assert_eq!(Sensitivity::default().thresholds(), BALANCED);
        assert_eq!((Sensitivity::Strict.thresholds(), Sensitivity::Loose.thresholds()), (STRICT, LOOSE));
    }
}
