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
            lines[1]
                .contains(r#""hole":{"type":"int","inScope":["a"],"nearby":[],"functions":[],"locals":[{"name":"a","type":"int"}],"definitions":[],"in":{"signature":"int F(int a)"}}"#),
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
    assert!(
        err.contains("`cairn mcp` takes only `--root <folder>`"),
        "{err}"
    );
    let (_, help, _) = talk(&["--help"], "");
    assert!(
        help.contains("  mcp      Run the MCP server, for coding agents\n"),
        "{help}"
    );
}

#[test]
fn bytes_that_are_not_text_are_answered_and_the_server_carries_on() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cairn starts");
    {
        let mut stdin = child.stdin.take().unwrap();
        stdin
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n")
            .unwrap();
        stdin.write_all(&[0xff, 0xfe, b'\n']).unwrap();
        stdin
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n")
            .unwrap();
    }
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
    assert_eq!(child.wait().unwrap().code(), Some(0), "{err}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3, "{out}");
    assert_eq!(lines[0], r#"{"jsonrpc":"2.0","id":1,"result":{}}"#);
    assert!(lines[1].contains(r#""error":{"code":-32700"#), "{out}");
    assert_eq!(lines[2], r#"{"jsonrpc":"2.0","id":2,"result":{}}"#);
}

/// A client that kills the server in the middle of a test run leaves nothing running and
/// no folder behind: the runner notices that whoever started it has gone.
#[cfg(unix)]
#[test]
fn killing_the_command_stops_the_tests_it_was_running() {
    if Command::new("node").arg("--version").output().is_err() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("cairn-kill-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("spins.crn");
    std::fs::write(
        &file,
        "test \"spins\" { var i = 0; while (true) { i = (i + 1) % 7; } }\n",
    )
    .unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(["test", file.to_str().unwrap()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("cairn starts");
    // The test it runs never ends, so whatever happens here, the command and its runner are
    // stopped when this test ends: one that failed before its own `kill` left Node spinning
    // for two days (21 December 2026), since a `Child` isn't killed when it is dropped.
    let mut child = Stopped(child);
    let child = &mut child.0;
    // The runner's folder is named after the command's process.
    let mark = format!("cairn-test-{}-", child.id());
    let _runners = KillOnDrop(format!("{}", child.id()));
    let runners = || {
        let out = Command::new("pgrep")
            .args(["-f", &mark])
            .output()
            .expect("pgrep runs");
        String::from_utf8_lossy(&out.stdout).lines().count()
    };
    let wait_for = |want: usize| {
        for _ in 0..200 {
            if runners() == want {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        false
    };
    assert!(wait_for(1), "the runner never started");
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(
        wait_for(0),
        "the runner is still going after its command was killed"
    );
    let left: Vec<_> = std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with(&mark))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A child process that is killed and waited for when it goes, however the test ends.
#[cfg(unix)]
struct Stopped(std::process::Child);

#[cfg(unix)]
impl Drop for Stopped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Kills, when it goes, whatever the command with this process id started and left behind:
/// the runner it starts outlives it if the command is killed before it can stop it.
#[cfg(unix)]
struct KillOnDrop(String);

#[cfg(unix)]
impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = Command::new("pkill")
            .args(["-f", &format!("cairn-test-{}-", self.0)])
            .status();
        let _ = Command::new("pkill")
            .args(["-f", &format!(".cairn-run-{}-", self.0)])
            .status();
    }
}
