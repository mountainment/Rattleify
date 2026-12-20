static mut CALLS: u32 = 0;

pub fn bump() {
    unsafe { CALLS += 1 }
}
