//! The Rust port of `src/tally.c`. This is the half of a port that a person or an agent
//! writes: plain Rust, with no pointers and no C.

#![forbid(unsafe_code)]

use crate::wide::fold;
use std::ffi::c_int;

/// Port of `tally_sum`: a hash of a string's bytes, which wraps as C's `uint32_t` does.
pub fn tally_sum(text: Option<&[u8]>) -> u32 {
    match text {
        Some(bytes) => fold(bytes),
        None => 0,
    }
}

/// Port of `clamp`.
pub fn clamp(value: c_int, low: c_int, high: c_int) -> c_int {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

/// Port of `average`.
pub fn average(a: f64, b: f64) -> f64 {
    (a + b) / 2.0
}

/// Port of `digits`: how many decimal digits a number has.
pub fn digits(n: c_int) -> c_int {
    let mut left = n.unsigned_abs();
    let mut count = 1;
    while left >= 10 {
        left /= 10;
        count += 1;
    }
    count
}

/// Port of `ratio`. Dividing by zero stops the C program, and panics here.
pub fn ratio(a: c_int, b: c_int) -> c_int {
    a / b
}

/// Port of `span_end`: where a stretch of text stops.
pub fn span_end(span: crate::Span) -> c_int {
    span.start + span.len
}

/// Port of `parse_level`: a level from 0 to 9, as one digit.
pub fn parse_level(text: Option<&[u8]>) -> Result<c_int, String> {
    match text {
        Some([digit]) if digit.is_ascii_digit() => Ok(c_int::from(*digit - b'0')),
        Some(_) => Err("a level is one digit".to_string()),
        None => Err("no text".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_above_the_range_is_cut() {
        assert_eq!(clamp(5, 0, 3), 3);
    }

    #[test]
    fn a_span_ends_after_its_length() {
        assert_eq!(span_end(crate::Span { start: 2, len: 3 }), 5);
    }
}
