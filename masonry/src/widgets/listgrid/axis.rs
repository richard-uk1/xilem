use std::ops::Range;

use masonry_core::layout::Length;

/// Row/column specification
///
/// Currently only includes the axis length.
#[derive(Clone)]
pub struct AxisSpec {
    /// If `Some`, the row will try to be the given length.
    pub length: Option<Length>,
}

impl Default for AxisSpec {
    fn default() -> Self {
        Self { length: None }
    }
}
