//! The Rust port of `stray.py`.

/// Port of `capped`.
pub fn capped(value: i64) -> i64 {
    value.min(crate::limit())
}
