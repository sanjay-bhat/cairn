//! `cairn run app.crn | head -1`: whoever read the output has gone, and the program ends
//! without a word, with the number a shell gives for that. It ended in Node's stack trace
//! (found by the readiness score of 26 December 2026).
//! Needs Node.js 22 or later; without it this test says so and passes. The command's own
//! output is held to the same, which needs none.

#![cfg(unix)]

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};

fn node_ok() -> bool {
    Command::new(std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into()))
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

#[test]
fn a_program_whose_reader_has_gone_ends_quietly() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    let dir = std::env::temp_dir().join(format!("cairn-broken-pipe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("app.crn");
    let text = "foreach (i in 1..=200000) { Console.Print($\"line {i}\"); }\n";
    std::fs::write(&file, text).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .arg("run")
        .arg(&file)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    out.read_line(&mut first).unwrap();
    assert_eq!(first, "line 1\n");
    drop(out);
    let mut said = String::new();
    let mut err = child.stderr.take().unwrap();
    err.read_to_string(&mut said).unwrap();
    let ended = child.wait().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(said, "");
    assert_eq!(ended.code(), Some(141));
}

#[test]
fn a_command_whose_reader_has_gone_ends_quietly() {
    let hello = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/01-hello.crn");
    for args in [
        &["--help"][..],
        &["run", "--help"],
        &["check", "--format", "json", hello],
    ] {
        // A pipe whose other end is closed before anything is written.
        let mut none = Command::new("true").stdin(Stdio::piped()).spawn().unwrap();
        let pipe = none.stdin.take().unwrap();
        none.wait().unwrap();
        let ran = Command::new(env!("CARGO_BIN_EXE_cairn"))
            .args(args)
            .stdout(pipe)
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&ran.stderr), "", "{args:?}");
        assert_eq!(ran.status.code(), Some(141), "{args:?}");
    }
}
