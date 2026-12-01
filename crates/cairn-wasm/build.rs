//! The compiler recurses once per level of nesting in the program it reads. Natively it
//! runs on a thread with a large stack; in the browser it gets what the module was linked
//! with, so ask for more than the default megabyte.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_FAMILY").is_ok_and(|f| f.split(',').any(|f| f == "wasm")) {
        println!("cargo:rustc-link-arg-cdylib=-zstack-size=16777216");
    }
}
