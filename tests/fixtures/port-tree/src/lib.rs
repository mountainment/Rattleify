//! The bindings for `src/units.py`: what the original program calls. Cargo builds these.

pub mod port;

pub use port::to_metres;

#[glue_derive::exported]
pub fn to_metres_py(feet: i64) -> i64 {
    glue::enter();
    port::to_metres(feet)
}
