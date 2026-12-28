//! A program that crashes, or ends with an error, ends then: what its tasks were waiting for
//! is let go. It used to stay until a silent server answered or a sleep was over (found by
//! the review of the traces, 28 December 2026).
//! Needs Node.js 24 or later; without it this test says so and passes.

use std::net::TcpListener;
use std::process::Command;
use std::time::{Duration, Instant};

fn node_ok() -> bool {
    let out = Command::new(std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into()))
        .arg("--version")
        .output();
    let Ok(out) = out else { return false };
    let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let major = version.trim_start_matches('v').split('.').next();
    out.status.success() && major.and_then(|m| m.parse().ok()).unwrap_or(0) >= 24
}

const PROGRAM: &str = r#"using Std.Http;
using Std.Time;
uses Net, Clock;

async string Ask(string url) uses Net {
    let got = $"{await Http.Get(url)}";
    Console.Print("went on");
    return got;
}
async int Nap() uses Clock {
    await Time.Sleep(Duration.Seconds(25L));
    Console.Print("went on");
    return 1;
}
async int Over(int n) uses Clock {
    await Time.Sleep(Duration.Milliseconds(300L));
    return n / (n - 1);
}
Result<int, string> No() => Err("no more");

let asked = Ask(args[0]);
let nap = Nap();
if (args[1] == "a task") {
    Console.Print(await Over(1));
}
await Time.Sleep(Duration.Milliseconds(300L));
if (args[1] == "a panic") {
    panic("on fire");
}
Console.Print(No()?);
Console.Print($"{await asked} {await nap}");
"#;

#[test]
fn a_program_that_is_over_waits_for_nobody() {
    if !node_ok() {
        eprintln!("skipped: no Node.js 24");
        return;
    }
    let dir = std::env::temp_dir().join(format!("cairn-ends-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.crn"), PROGRAM).unwrap();
    // Takes a connection, and never says anything.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", silent.local_addr().unwrap());
    for (how, code, said) in [
        ("a panic", 101, "panic: on fire"),
        ("a task", 101, "panic: "),
        ("an error", 1, "ended the program: Err(\"no more\")"),
    ] {
        let began = Instant::now();
        let ran = Command::new(env!("CARGO_BIN_EXE_cairn"))
            .args(["run", "--grant", "Net(127.0.0.1:*),Clock", "app.crn", "--"])
            .args([&url, how])
            .current_dir(&dir)
            .output()
            .unwrap();
        let took = began.elapsed();
        let err = String::from_utf8_lossy(&ran.stderr);
        assert_eq!(ran.status.code(), Some(code), "{how}: {err}");
        assert!(err.contains(said), "{how}: {err}");
        // Let go, and not let on.
        assert_eq!(String::from_utf8_lossy(&ran.stdout), "", "{how}");
        assert!(took < Duration::from_secs(20), "{how}: it took {took:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
