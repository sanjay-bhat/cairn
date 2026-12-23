//! The compiler recurses once per level of nesting in the program it reads. Natively it
//! runs on a thread with a large stack; in the browser it gets what the module was linked
//! with, so ask for more than the default megabyte.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_FAMILY").is_ok_and(|f| f.split(',').any(|f| f == "wasm")) {
        println!("cargo:rustc-link-arg-cdylib=-zstack-size=16777216");
        // A program that would make it take more than a gigabyte ends the compiler's own
        // instance, which is started again, and not the page or the server it runs in.
        println!("cargo:rustc-link-arg-cdylib=--max-memory=1073741824");
    }
}
