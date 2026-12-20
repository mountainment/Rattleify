#[cfg(has_fast_path)]
pub fn sum(values: &[u32]) -> u32 {
    values.iter().sum()
}

#[cfg(not(has_fast_path))]
pub fn sum(values: &[u32]) -> u32 {
    let mut total = 0;
    for value in values {
        total += value;
    }
    total
}
