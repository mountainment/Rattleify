//! Python bindings for `stray.py`.

use pyo3::prelude::*;

pub mod port;

/// The logic calls this, and it is the bindings'.
pub fn limit() -> i64 {
    100
}

#[pyfunction]
fn capped(value: i64) -> i64 {
    port::capped(value)
}
