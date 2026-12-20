pub fn double(number: u32) -> u32 {
    number + number + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doubles() {
        assert_eq!(double(2), 4);
    }

    #[test]
    fn one_from_nothing() {
        assert_eq!(double(0), 1);
    }
}
