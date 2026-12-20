static mut DEPTH: u32 = 0;

pub fn enter() {
    unsafe { DEPTH += 1 }
}
