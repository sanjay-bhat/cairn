//! How `cairn run` starts Node (decision 0079): with V8's young generation capped, since
//! V8 sizes it by the machine and not by what the program needs, unless the program's
//! owner has set that size themselves. A program asks its host what it was started with.
//! Needs Node.js 22 or later; without it these tests say so and pass.

use std::path::{Path, PathBuf};
use std::process::Command;

fn node_ok() -> bool {
    Command::new(std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into()))
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

const PROGRAM: &str = "uses Dom;

[Js(\"startedWith\", module: \"host\")]
extern string StartedWith() uses Dom;

[Js(\"youngHalfMb\", module: \"host\")]
extern int YoungHalfMb() uses Dom;

Console.Print(StartedWith());
Console.Print(YoungHalfMb());
";

/// The flags Node was given on its command line, and the most a half of the young
/// generation grew to after 64 MB of short-lived objects, in megabytes.
const HOST: &str = r#"
import v8 from "node:v8";
export const startedWith = () => process.execArgv.join(" ");
export const youngHalfMb = () => {
  let most = 0;
  for (let round = 0; round < 64; round++) {
    let kept = [];
    for (let i = 0; i < 16384; i++) kept.push(new Array(6).fill(i));
    kept = null;
    const young = v8.getHeapSpaceStatistics().find((s) => s.space_name === "new_space");
    most = Math.max(most, young.space_size);
  }
  return Math.round(most / 2 / 1048576);
};
"#;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cairn-run-memory-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.crn"), PROGRAM).unwrap();
    std::fs::write(dir.join("host.mjs"), HOST).unwrap();
    dir
}

/// Runs the program with `cairn run`, with `NODE_OPTIONS` as given; returns what it printed.
fn run(dir: &Path, node_options: Option<&str>) -> Vec<String> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cairn"));
    command
        .args([
            "run",
            "--grant",
            "Dom",
            "--module",
            "host=./host.mjs",
            "app.crn",
        ])
        .current_dir(dir)
        .env_remove("NODE_OPTIONS");
    if let Some(options) = node_options {
        command.env("NODE_OPTIONS", options);
    }
    let out = command.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn a_run_caps_the_young_generation() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    let dir = folder("capped");
    let said = run(&dir, None);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(said[0], "--max-semi-space-size=8", "{said:?}");
    // The engine did as it was told: a half never passed 8 MB, however much was allocated.
    let half: u32 = said[1].parse().unwrap();
    assert!((1..=8).contains(&half), "a half grew to {half} MB");
}

#[test]
fn the_owners_own_size_stands() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    let dir = folder("theirs");
    // Theirs is in `NODE_OPTIONS`, so the command line carries none to override it.
    let said = run(&dir, Some("--max-semi-space-size=2"));
    let underscored = run(&dir, Some("--max_semi_space_size=2"));
    // Another setting of theirs is no reason to leave the cap out.
    let other = run(&dir, Some("--no-warnings"));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(said[0], "", "{said:?}");
    let half: u32 = said[1].parse().unwrap();
    assert!((1..=2).contains(&half), "a half grew to {half} MB");
    assert_eq!(underscored[0], "", "{underscored:?}");
    assert_eq!(other[0], "--max-semi-space-size=8", "{other:?}");
}

/// A terminal's Ctrl-C reaches the program, and `cairn run` hands it on too. When the second
/// lands while Node is leaving, it ends Node and nothing else: the program was over and had
/// said so, and that is what the command says. One that hadn't was interrupted.
#[cfg(unix)]
#[test]
fn an_interrupt_after_the_program_is_over_changes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::CommandExt;
    extern "C" {
        fn signal(signal: i32, handler: usize) -> usize;
    }
    if !node_ok() {
        return;
    }
    let dir = folder("late");
    std::fs::write(dir.join("hello.crn"), "Console.Print(1);\n").unwrap();
    let real = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    for (said, code) in [("over 0", 0), ("over 2", 2), ("7", 130), ("over", 130)] {
        let node = dir.join("node");
        let script = format!("#!/bin/sh\ncase \"$1\" in --version|-*) case \"$*\" in *.mjs*) ;; *) exec '{real}' \"$@\";; esac;; esac\nprintf '{said}' > \"$CAIRN_RUN_ALIVE\"\nkill -INT $$\nsleep 5\n");
        std::fs::write(&node, script).unwrap();
        std::fs::set_permissions(&node, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut run = Command::new(env!("CARGO_BIN_EXE_cairn"));
        run.args(["run", "hello.crn"])
            .current_dir(&dir)
            .env("CAIRN_NODE", &node);
        // A shell starts what it runs in the background with `SIGINT` ignored, which every
        // process below it inherits. Node puts that right for itself; the script can't, and
        // slept through its own interrupt.
        // SAFETY: `signal` may be called between `fork` and `exec`: 2 is `SIGINT`, 0 the default.
        unsafe {
            run.pre_exec(|| {
                signal(2, 0);
                Ok(())
            });
        }
        let out = run.output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(code), "{said}: {err}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
