//! What the bindings need and the logic doesn't.

pub fn checked(count: i64) -> i64 {
    count.max(0)
}
