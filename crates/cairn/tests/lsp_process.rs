//! `cairn lsp` as an editor runs it: a real process, spoken to over its standard input
//! and output.

use std::io::{Read, Write};
use std::process::{Command, Stdio};

fn frame(body: &str) -> Vec<u8> {
    format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
}

/// Runs the server with `messages` and returns (its exit code, what it wrote, its errors).
fn talk(args: &[&str], messages: &[&str]) -> (Option<i32>, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cairn starts");
    {
        let mut stdin = child.stdin.take().expect("a pipe in");
        for m in messages {
            // The server may have stopped already (a test that ends early): that's its answer.
            let _ = stdin.write_all(&frame(m));
        }
    }
    let mut out = String::new();
    let mut err = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut err)
        .unwrap();
    (child.wait().unwrap().code(), out, err)
}

const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#;
const OPEN: &str = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///a.crn","languageId":"cairn","version":1,"text":"int? F() {\n    return null;\n}\n"}}}"#;
const HOVER: &str = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///a.crn"},"position":{"line":0,"character":5}}}"#;
const SHUTDOWN: &str = r#"{"jsonrpc":"2.0","id":3,"method":"shutdown"}"#;
const EXIT: &str = r#"{"jsonrpc":"2.0","method":"exit"}"#;

#[test]
fn a_whole_conversation_over_pipes() {
    for args in [&["lsp"][..], &["lsp", "--stdio"][..]] {
        let (code, out, err) = talk(args, &[INIT, OPEN, HOVER, SHUTDOWN, EXIT]);
        assert_eq!(code, Some(0), "{err}");
        assert_eq!(err, "");
        // Each message is framed, and they come in the order asked.
        assert!(out.starts_with("Content-Length: "), "{out}");
        let caps = out.find("\"hoverProvider\":true").expect("capabilities");
        let diags = out
            .find("\"code\":\"C0113\"")
            .expect("the error is published");
        let hover = out.find("```cairn\\nint? F()\\n```").expect("the hover");
        assert!(caps < diags && diags < hover, "{out}");
    }
}

#[test]
fn it_ends_when_the_editor_goes_away() {
    // The input closes with no `shutdown` or `exit`: the server stops, and says it wasn't
    // a clean ending with its exit code.
    let (code, _, _) = talk(&["lsp"], &[INIT, OPEN]);
    assert_eq!(code, Some(1));
    // `exit` without `shutdown` is an error too.
    let (code, _, _) = talk(&["lsp"], &[INIT, EXIT]);
    assert_eq!(code, Some(1));
}

#[test]
fn it_takes_no_other_arguments() {
    let (code, out, err) = talk(&["lsp", "--port", "9000"], &[]);
    assert_eq!(code, Some(1));
    assert_eq!(out, "");
    assert!(err.contains("takes no arguments"), "{err}");
}
