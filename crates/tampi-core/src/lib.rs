//! Tampi core: offline near-duplicate image detection.

pub mod decode;
pub mod error;
pub mod features;
pub mod scan;

#[cfg(test)]
pub(crate) mod test_util;

pub use error::{Error, Result};
