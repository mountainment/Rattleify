// Finds out what the compiler can do, and sets a flag for it.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(has_fast_path)");
    if compiler_minor() >= 80 {
        println!("cargo:rustc-cfg=has_fast_path");
    }
}

fn compiler_minor() -> u32 {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let output = std::process::Command::new(rustc).arg("--version").output();
    output
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .and_then(|text| text.split('.').nth(1)?.parse().ok())
        .unwrap_or(0)
}
