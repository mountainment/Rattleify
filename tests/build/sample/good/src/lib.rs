pub fn largest(items: &[i32]) -> Option<i32> {
    items.iter().copied().max()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_largest() {
        assert_eq!(largest(&[1, 5, 3]), Some(5));
    }

    #[test]
    fn nothing_in_nothing() {
        assert_eq!(largest(&[]), None);
    }
}
