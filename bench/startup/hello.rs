// Benchmark: start-up. The smallest Rust program that prints through the host, compiled
// to WebAssembly: no standard output of its own, so the host is handed the text.

#[link(wasm_import_module = "host")]
extern "C" {
    fn print(ptr: *const u8, len: usize);
}

#[no_mangle]
pub extern "C" fn run() {
    let text = "Hello, world";
    unsafe { print(text.as_ptr(), text.len()) };
}
