//! Running a built program for `cairn mcp`'s `run` tool: in Node, with no capabilities
//! (the loader hands a program nothing but its output), a time limit, a cap on the heap,
//! and what it prints kept to a size an agent can read.

use cairn_compiler::codegen;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How much of what a program printed is kept while it runs: more than is ever shown, so
/// what is shown is cut by characters, not bytes. The rest is counted and dropped, so a
/// program that prints for ever can't fill the server's memory.
const KEEP_BYTES: usize = 64 * 1024;

/// The most memory a snippet's objects may take, in megabytes: past it, Node stops it.
/// Its buffers' memory (WebAssembly's linear memory, outside the heap) has the same cap.
pub const HEAP_MB: u32 = 256;

/// What happened when a program ran.
pub struct Ran {
    /// What it printed: the first `KEEP_BYTES`.
    pub stdout: String,
    /// How many bytes it printed in all.
    pub stdout_bytes: usize,
    /// What Node and the loader said: a panic and its frames, or why Node stopped.
    pub stderr: String,
    /// `None` when it was stopped: by the time limit, or by a signal (Node out of memory).
    pub code: Option<i32>,
    pub timed_out: bool,
    pub ms: u128,
}

/// Reads everything from `from`, keeping the first `KEEP_BYTES`, on a thread of its own.
fn drain(mut from: impl Read + Send + 'static) -> std::thread::JoinHandle<(Vec<u8>, usize)> {
    std::thread::spawn(move || {
        let (mut kept, mut total) = (Vec::new(), 0);
        let mut buf = [0u8; 8192];
        loop {
            match from.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    total += n;
                    let room = KEEP_BYTES.saturating_sub(kept.len()).min(n);
                    kept.extend_from_slice(&buf[..room]);
                }
            }
        }
        (kept, total)
    })
}

/// Runs `wasm` with Node, stopping it after `limit`.
pub fn run(node: &str, wasm: &[u8], limit: Duration) -> Result<Ran, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    static RUNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let run = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cairn-snippet-{}-{stamp}-{run}",
        std::process::id()
    ));
    let fail = |e: std::io::Error| format!("can't write to {}: {e}", dir.display());
    std::fs::create_dir_all(&dir).map_err(fail)?;
    let ran = std::fs::write(dir.join("p.wasm"), wasm)
        .and_then(|()| std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")))
        .map_err(fail)
        .and_then(|()| run_in(node, &dir, limit));
    let _ = std::fs::remove_dir_all(&dir);
    ran
}

fn run_in(node: &str, dir: &std::path::Path, limit: Duration) -> Result<Ran, String> {
    let start_failed = |e: std::io::Error| format!("couldn't start {node}: {e}");
    let mut child = Command::new(node)
        .arg(format!("--max-old-space-size={HEAP_MB}"))
        // Pages of 64 KiB: a buffer past the cap can't be made.
        .arg(format!("--wasm-max-mem-pages={}", HEAP_MB * 16))
        .arg(dir.join("p.mjs"))
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(start_failed)?;
    let out = drain(child.stdout.take().expect("piped"));
    let err = drain(child.stderr.take().expect("piped"));
    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait().map_err(start_failed)? {
            Some(status) => break status,
            None if started.elapsed() >= limit => {
                timed_out = true;
                let _ = child.kill();
                break child.wait().map_err(start_failed)?;
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    let ms = started.elapsed().as_millis();
    let (stdout, stdout_bytes) = out.join().unwrap_or_default();
    let (stderr, _) = err.join().unwrap_or_default();
    Ok(Ran {
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stdout_bytes,
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        code: if timed_out { None } else { status.code() },
        timed_out,
        ms,
    })
}
