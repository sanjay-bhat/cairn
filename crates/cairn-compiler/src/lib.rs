//! The Cairn compiler library. See `docs/phase-1.md` for what each milestone adds.

/// This Cairn's version. A release sets CAIRN_VERSION from its git tag, for every crate and
/// for the website; a local build has the crate's own, 0.0.0, which is no release.
pub const VERSION: &str = match option_env!("CAIRN_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

pub mod broken;
pub mod check;
pub mod codegen;
pub mod codemode;
pub mod db;
pub mod db_command;
pub mod deprecated;
pub mod diag;
pub mod dts;
pub mod evals;
pub mod fetching;
pub mod ide;
pub mod json;
pub mod likeness;
pub mod lock;
pub mod manifest;
pub mod migrations;
pub mod offers;
pub mod packages;
pub mod project;
pub mod publishing;
pub mod reach;
pub mod recordings;
pub mod schema;
pub mod services;
pub mod sql;
pub mod starter;
pub mod syntax;
pub mod testing;
pub mod tools;
#[doc(hidden)]
pub mod unfollowed;

/// Runs `f` on a thread with a large stack. The parser and checker recurse once per level of
/// nesting, and generated or pathological code can nest deeply; a big stack (reserved, not
/// committed, so it costs nothing until used) keeps that from crashing.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn with_big_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    // Twice what the deepest nesting the checker allows (20,000 levels) has been seen to
    // need in a debug build on Linux, where each level takes about twice what it does on
    // macOS: at 256 MB, a change that grew the checker's frames by a fifth overflowed it.
    const STACK: usize = 512 * 1024 * 1024;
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
