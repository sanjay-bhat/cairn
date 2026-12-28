//! What a run's trace holds (decision 0133): `tests/traces/claims.mjs`, a project whose agent
//! answers six questions, pays two claims and crashes, run as somebody at a command line
//! would, and `host.mjs`, a program of the host's that is told of each call. Both work their
//! numbers out by hand. Needs Node.js 24 or later; without it these tests say so and pass.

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
    if major < 24 {
        eprintln!("needs Node.js 24 or later: skipped");
    }
    (out.status.success() && major >= 24).then_some(node)
}

fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/traces")
        .canonicalize()
        .unwrap()
}

/// A folder of its own for one test, taken away afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let at = std::env::temp_dir().join(format!("cairn-traces-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(&at).unwrap();
        Folder(at.canonicalize().unwrap())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for file in std::fs::read_dir(from).unwrap() {
        let file = file.unwrap();
        let to = to.join(file.file_name());
        if file.path().is_dir() {
            copy(&file.path(), &to);
        } else {
            std::fs::copy(file.path(), &to).unwrap();
        }
    }
}

/// Runs a script, which has to say `ok`.
fn ok(script: &mut Command) {
    let out = script.output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && said.trim() == "ok",
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn an_agent_that_crashed_left_every_call_it_made() {
    let Some(node) = node() else { return };
    if !cfg!(unix) {
        eprintln!("skipped: the script stops a run with a signal");
        return;
    }
    let at = Folder::new("claims");
    copy(&source().join("claims"), &at.0);
    ok(Command::new(node)
        .arg(source().join("claims.mjs"))
        .args(["--", env!("CARGO_BIN_EXE_cairn")])
        .current_dir(&at.0));
}

#[test]
fn a_host_is_told_of_each_call_and_whose_it_was() {
    let Some(node) = node() else { return };
    let at = Folder::new("host");
    let built = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .arg("build")
        .arg(source().join("shop.crn"))
        .arg("-o")
        .arg(at.0.join("shop.wasm"))
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    ok(Command::new(&node)
        .arg(source().join("host.mjs"))
        .arg(at.0.join("shop.mjs"))
        .arg(&node)
        .current_dir(&at.0));
}

#[test]
fn each_call_is_told_as_it_ended() {
    let Some(node) = node() else { return };
    let at = Folder::new("kinds");
    copy(&source().join("kinds"), &at.0);
    std::fs::create_dir(at.0.join("out")).unwrap();
    for args in [
        &["db", "migrate", "--apply"][..],
        &["build", "-o", "out/kinds.wasm"],
    ] {
        let ran = Command::new(env!("CARGO_BIN_EXE_cairn"))
            .args(args)
            .current_dir(&at.0)
            .output()
            .unwrap();
        assert!(ran.status.success(), "{ran:?}");
    }
    ok(Command::new(node)
        .arg(source().join("kinds.mjs"))
        .args(["out/kinds.mjs", "."])
        .current_dir(&at.0));
}

#[test]
fn a_built_program_that_makes_no_call_says_so() {
    let Some(node) = node() else { return };
    let at = Folder::new("none");
    for (name, source) in [
        ("sum", "Console.Print(1 + 1);\n"),
        ("given", "Console.Print(args.Count + 2);\n"),
    ] {
        std::fs::write(at.0.join(format!("{name}.crn")), source).unwrap();
        let built = Command::new(env!("CARGO_BIN_EXE_cairn"))
            .args(["build", &format!("{name}.crn"), "-o"])
            .arg(at.0.join(format!("{name}.wasm")))
            .current_dir(&at.0)
            .output()
            .unwrap();
        assert!(built.status.success(), "{built:?}");
        let ran = Command::new(&node)
            .args([&format!("{name}.mjs"), "--trace", "calls.jsonl"])
            .current_dir(&at.0)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ran.stderr);
        assert_eq!(ran.status.code(), Some(0), "{said}");
        assert_eq!(String::from_utf8_lossy(&ran.stdout), "2\n");
        assert!(
            said.starts_with("note: `calls.jsonl` isn't written: this program asks no model"),
            "{said}"
        );
        assert!(!at.0.join("calls.jsonl").exists());
    }
}
