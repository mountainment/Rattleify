//! JS's own rules, for the logic to follow.

/// `Math.trunc`, for an index that JS takes as a number.
pub fn to_index(at: f64) -> Option<usize> {
    if at.is_finite() && at >= 0.0 {
        Some(at as usize)
    } else {
        None
    }
}
