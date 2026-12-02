//! `cairn mcp` as a coding agent runs it: a real process, one JSON message per line on its
//! standard input and output, ended by closing the input.

use std::io::{Read, Write};
use std::process::{Command, Stdio};

/// Runs the server with `input` and returns (its exit code, what it wrote, its errors).
fn talk(args: &[&str], input: &str) -> (Option<i32>, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cairn starts");
    child
        .stdin
        .take()
        .expect("a pipe in")
        .write_all(input.as_bytes())
        .unwrap();
    let (mut out, mut err) = (String::new(), String::new());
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

const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;
const READY: &str = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
const CHECK: &str = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"check","arguments":{"file":"a.crn","text":"int F(int a) => todo();\n"}}}"#;

#[test]
fn a_whole_conversation_one_message_a_line() {
    for args in [&["mcp"][..], &["mcp", "--stdio"][..]] {
        // Blank lines and Windows line endings between messages are let pass.
        let input = format!("{INIT}\r\n\n{READY}\n{CHECK}\n");
        let (code, out, err) = talk(args, &input);
        // Closing the input is how a client says it's done: that's a clean end.
        assert_eq!(code, Some(0), "{err}");
        assert_eq!(err, "");
        // One answer per request, each on its own line, in order; none for the notification.
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 2, "{out}");
        assert!(out.ends_with('\n'));
        assert!(
            lines[0]
                .starts_with(r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-11-25""#),
            "{out}"
        );
        assert!(
            lines[1].starts_with(
                r#"{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":""#
            ),
            "{out}"
        );
        // The hole's facts are in the structured answer.
        assert!(
            lines[1].contains(r#""hole":{"type":"int","inScope":["a"],"functions":[]}"#),
            "{out}"
        );
    }
}

#[test]
fn what_is_not_json_is_answered_and_the_server_carries_on() {
    let input = "this is not json\n{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n";
    let (code, out, err) = talk(&["mcp"], input);
    assert_eq!(code, Some(0), "{err}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    assert!(
        lines[0].contains(r#""id":null,"error":{"code":-32700"#),
        "{out}"
    );
    assert_eq!(lines[1], r#"{"jsonrpc":"2.0","id":7,"result":{}}"#);
    // Nothing but messages ever goes to standard output, even with no input at all.
    let (code, out, err) = talk(&["mcp"], "");
    assert_eq!((code, out.as_str(), err.as_str()), (Some(0), "", ""));
}

#[test]
fn it_takes_no_arguments() {
    let (code, out, err) = talk(&["mcp", "file.crn"], "");
    assert_eq!(code, Some(1));
    assert_eq!(out, "");
    assert!(err.contains("`cairn mcp` takes no arguments"), "{err}");
    let (_, help, _) = talk(&["--help"], "");
    assert!(
        help.contains("  mcp      Run the MCP server, for coding agents\n"),
        "{help}"
    );
}
