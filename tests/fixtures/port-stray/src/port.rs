//! The Rust port of `stray.py`.

/// Port of `capped`.
pub fn capped(value: i64) -> i64 {
    value.min(crate::limit())
}

/// Port of `shown`.
pub fn shown(value: i64) -> String {
    itoa::Buffer::new().format(value).to_string()
}
