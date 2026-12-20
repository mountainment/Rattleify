use std::sync::atomic::{AtomicUsize, Ordering};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const ABOUT: &str = env!("CARGO_PKG_DESCRIPTION");
const GENERATED: &str = env!("OUT_DIR");

static CALLS: AtomicUsize = AtomicUsize::new(0);

fn main() {
    CALLS.fetch_add(1, Ordering::Relaxed);
    println!("{} {VERSION}: {ABOUT} ({GENERATED})", env!("CARGO_BIN_NAME"));
    println!("{}", first::one());
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_counts() {
        assert_eq!(second::two(), 2);
    }
}
