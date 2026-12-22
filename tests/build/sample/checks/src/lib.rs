pub fn half(number: u32) -> u32 {
    number / 2
}

#[cfg(test)]
mod tests {
    use super::*;

    static mut CALLS: u32 = 0;

    #[test]
    fn halves() {
        unsafe { CALLS += 1 };
        assert_eq!(half(4), 2);
    }
}
