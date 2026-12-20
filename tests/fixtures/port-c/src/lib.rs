//! C bindings for `src/tally.c`. This is the half of a port that Rust Anything writes
//! itself: each function takes C's types and hands them to the logic in `port.rs`.

use std::ffi::{c_char, c_int, CStr};

pub mod port;
pub mod wide;

/// A stretch of text as C lays it out: passed and returned by value.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Span {
    pub start: c_int,
    pub len: c_int,
}

/// The bytes of a C string, or `None` for a null pointer.
fn c_str<'a>(text: *const c_char) -> Option<&'a [u8]> {
    if text.is_null() {
        None
    } else {
        // SAFETY: the header says that the caller passes a string that ends in NUL.
        Some(unsafe { CStr::from_ptr(text) }.to_bytes())
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn tally_sum(text: *const c_char) -> u32 {
    port::tally_sum(c_str(text))
}

#[unsafe(no_mangle)]
pub extern "C" fn clamp(value: c_int, low: c_int, high: c_int) -> c_int {
    port::clamp(value, low, high)
}

#[unsafe(no_mangle)]
pub extern "C" fn average(a: f64, b: f64) -> f64 {
    port::average(a, b)
}

#[unsafe(no_mangle)]
pub extern "C" fn digits(n: c_int) -> c_int {
    port::digits(n)
}

#[unsafe(no_mangle)]
pub extern "C" fn ratio(a: c_int, b: c_int) -> c_int {
    port::ratio(a, b)
}

#[unsafe(no_mangle)]
pub extern "C" fn span_end(span: Span) -> c_int {
    port::span_end(span)
}

/// C has no `Result`, so a level that doesn't parse comes back as -1.
#[unsafe(no_mangle)]
pub extern "C" fn parse_level(text: *const c_char) -> c_int {
    port::parse_level(c_str(text)).unwrap_or(-1)
}
