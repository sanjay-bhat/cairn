//! `Std.Mcp` (decision 0127): a program's tools offered to other people's agents.
//! `tests/host/mcp-server.crn` is the program and `mcp-server.mjs` the agent: over HTTP, over
//! the program's own input and output, through `cairn run`, and handed each request as an
//! edge worker is. No model is asked and no key is real. Needs Node.js 24 or later; without
//! it these tests say so and pass. `CAIRN_BLESS=1` records what the script prints.

use std::path::{Path, PathBuf};
use std::process::Command;

fn node() -> Option<String> {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let out = Command::new(&node).arg("--version").output().ok()?;
    let version = String::from_utf8_lossy(&out.stdout);
    let major: u32 = version
        .trim()
        .trim_start_matches('v')
        .split('.')
        .next()?
        .parse()
        .ok()?;
    (out.status.success() && major >= 24).then_some(node)
}

fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/host")
}

/// What the script prints, driving the program `way`, started by `command`.
fn said(node: &str, way: &str, command: &[&str], then: Option<&Path>) -> String {
    let mut run = Command::new(node);
    run.arg(source().join("mcp-server.mjs"))
        .arg(way)
        .args(command);
    run.env("NOISE", source().join("mcp-noise.mjs"));
    if let Some(then) = then {
        run.env("THEN", then);
    }
    let out = run.output().unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// Holds `got` to the file of that name, or records it there.
fn expect(file: &str, got: &str) {
    let path = source().join(file);
    if std::env::var_os("CAIRN_BLESS").is_some() {
        std::fs::write(&path, got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(got, want, "{} (CAIRN_BLESS=1 records it)", path.display());
}

/// Builds the program `file` of `tests/host`.
fn build(file: &str, to: &Path) {
    let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .arg("build")
        .arg(source().join(file))
        .arg("-o")
        .arg(to)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Lines no agent should send, a tool that has tools of its own, a key that isn't needed
/// over the program's own input, and calls that a stop cuts off: `mcp-lines.mjs`.
#[test]
fn a_server_of_tools_answers_at_its_edges() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    let dir = std::env::temp_dir().join(format!("cairn-mcp-lines-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    build("mcp-lines.crn", &dir.join("lines.wasm"));
    let out = Command::new(&node)
        .arg(source().join("mcp-lines.mjs"))
        .arg(dir.join("lines.mjs"))
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let said = [out.stdout, out.stderr].concat();
    expect("mcp-lines.txt", &String::from_utf8_lossy(&said));
}

#[test]
fn an_agent_is_offered_a_programs_tools() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    if !cfg!(unix) {
        eprintln!("skipped: the script stops the program with a signal");
        return;
    }
    let dir = std::env::temp_dir().join(format!("cairn-mcp-server-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    build("mcp-server.crn", &dir.join("shop.wasm"));
    let loader = dir.join("shop.mjs").display().to_string();
    expect(
        "mcp-server-http.txt",
        &said(&node, "http", &["--", &node, &loader], None),
    );
    let stdio = said(&node, "stdio", &["--", &node, &loader], None);
    expect("mcp-server-stdio.txt", &stdio);
    let worker = said(&node, "worker", &[&loader], None);
    expect("mcp-server-worker.txt", &worker);
    // The way an agent's settings would name it: the command, and not a built program.
    let cairn = env!("CARGO_BIN_EXE_cairn");
    let program = source().join("mcp-server.crn");
    let run = said(&node, "stdio", &["--", cairn, "run"], Some(&program));
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(run, stdio);
}
