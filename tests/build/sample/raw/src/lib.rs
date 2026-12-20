pub fn first(items: &[u32]) -> u32 {
    if items.is_empty() {
        return 0;
    }
    unsafe { *items.as_ptr() }
}
