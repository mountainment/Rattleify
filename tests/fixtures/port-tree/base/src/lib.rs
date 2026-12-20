pub fn or_most(value: Option<i64>) -> i64 {
    value.unwrap_or(i64::MAX)
}
