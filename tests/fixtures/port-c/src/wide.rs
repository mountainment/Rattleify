//! Arithmetic that wraps, as C's unsigned types do. Rattle panics on overflow, so every
//! wrap here is asked for by name.

pub fn fold(bytes: &[u8]) -> u32 {
    let mut sum: u32 = 0;
    for byte in bytes {
        sum = sum.wrapping_mul(31).wrapping_add(u32::from(*byte));
    }
    sum
}
