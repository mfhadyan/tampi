//! Tampi core: offline near-duplicate image detection.

pub mod actions;
pub mod cache;
pub mod calibrate;
pub mod compare;
pub mod csv;
pub mod decode;
pub mod encoder;
pub mod error;
pub mod features;
pub mod fsutil;
pub mod group;
pub mod keeper;
pub mod label_page;
pub mod mem;
pub mod onnx;
pub mod pipeline;
pub mod plan;
pub mod preprocess;
pub mod presets;
pub mod report;
pub mod scan;
pub mod suggest;
pub mod synth;

#[cfg(test)]
pub(crate) mod test_util;

pub use error::{Error, Result};
