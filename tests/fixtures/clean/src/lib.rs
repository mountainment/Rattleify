//! Nothing here is known to stop a Rattle build.

/// The largest of some numbers, or `None` if there are none.
pub fn largest(numbers: &[u32]) -> Option<u32> {
    let mut best = None;
    for &number in numbers {
        if best.is_none_or(|current| number > current) {
            best = Some(number);
        }
    }
    best
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tally {
    pub count: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_largest() {
        assert_eq!(largest(&[3, 9, 4]), Some(9));
    }
}
