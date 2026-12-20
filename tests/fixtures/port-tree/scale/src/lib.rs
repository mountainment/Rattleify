/// `value` times `by`, or the largest number if that doesn't fit.
pub fn times(value: i64, by: i64) -> i64 {
    base::or_most(value.checked_mul(by))
}
