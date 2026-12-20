//! The logic: the port of `src/units.py`.

/// Feet as whole metres, rounded down.
pub fn to_metres(feet: i64) -> i64 {
    scale::times(feet, 3048) / 10_000
}
