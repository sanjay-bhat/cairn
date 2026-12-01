//! The Cairn compiler library. See `docs/phase-1.md` for what each milestone adds.

pub mod check;
pub mod codegen;
pub mod db;
pub mod diag;
pub mod ide;
pub mod syntax;

/// Runs `f` on a thread with a large stack. The parser and checker recurse once per level of
/// nesting, and generated or pathological code can nest deeply; a big stack (reserved, not
/// committed, so it costs nothing until used) keeps that from crashing.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn with_big_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    const STACK: usize = 256 * 1024 * 1024;
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(s, f)
            .expect("can start the compiler thread")
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e))
    })
}

/// In the browser there are no threads to start: the compiler runs on the stack it's given
/// (`crates/cairn-wasm` asks for a larger one when it's built), and code nested too deeply
/// for it stops the module, which the playground reports and recovers from.
#[cfg(target_family = "wasm")]
pub(crate) fn with_big_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    f()
}
