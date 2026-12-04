//! `cairn test` run as a process: which files it skips, which it fails, and what
//! `--no-doc-tests` leaves out. Needs Node.js 22 or later; without it these tests say so
//! and pass, as the code generator's do.

use std::process::Command;

fn node_ok() -> bool {
    Command::new(std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into()))
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Runs `cairn test` on one file holding `text`; returns the exit code and what it printed.
fn test_file(name: &str, text: &str, extra: &[&str]) -> (i32, String) {
    let dir =
        std::env::temp_dir().join(format!("cairn-test-process-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{name}.crn"));
    std::fs::write(&file, text).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .arg("test")
        .args(extra)
        .arg(&file)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), printed)
}

#[test]
fn a_gap_no_phase_has_taken_on_fails_the_file() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    // A range kept in a variable is a gap left from Phase 2: valid Cairn this compiler can't
    // build, with no phase that brings it. Skipping the file would hide its failing test.
    let (code, printed) = test_file(
        "gap",
        "int Count() {\n    let steps = 0..3;\n    var n = 0;\n    foreach (i in steps) {\n        n += 1;\n    }\n    return n;\n}\n\ntest \"fails\" {\n    Assert.Equal(1, 2);\n}\n",
        &[],
    );
    assert_eq!(code, 1, "{printed}");
    assert!(printed.contains("C0301"), "{printed}");
    assert!(printed.contains("no phase of the roadmap"), "{printed}");
}

#[test]
fn a_gap_the_phase_being_built_brings_skips_the_file() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    // `foreach` over a string is on Phase 4's list (decision 0042), and Phase 4 is the phase
    // being built: until its milestone lands the tests can't run, which isn't failing.
    let (code, printed) = test_file(
        "now",
        "int Count(string text) {\n    var n = 0;\n    foreach (c in text) {\n        n += 1;\n    }\n    return n + text[0].Length;\n}\n\ntest \"waits\" {\n    Assert.Equal(1, 1);\n}\n",
        &[],
    );
    assert_eq!(code, 0, "{printed}");
    // And it says so: a skipped file is never reported as passed.
    assert!(printed.contains("skipped"), "{printed}");
    assert!(!printed.contains("passed"), "{printed}");
}

#[test]
fn a_gap_a_later_phase_brings_skips_the_file() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    // `async` is Phase 4's: the tests can't run yet, which isn't failing.
    let (code, printed) = test_file(
        "later",
        "async int Later() {\n    return 1;\n}\n\ntest \"waits\" {\n    Assert.Equal(1, 1);\n}\n",
        &[],
    );
    assert_eq!(code, 0, "{printed}");
}

#[test]
fn no_doc_tests_leaves_doc_examples_out() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    let text = "/// Twice `n`.\n/// ```cairn\n/// Assert.Equal(5, Twice(2));\n/// ```\nint Twice(int n) => n * 2;\n\ntest \"twice\" {\n    Assert.Equal(4, Twice(2));\n}\n";
    // The doc example is wrong on purpose: with doc tests it fails the file.
    let (code, printed) = test_file("docs", text, &[]);
    assert_eq!(code, 1, "{printed}");
    // Without them, only the file's own test runs, and passes.
    let (code, printed) = test_file("nodocs", text, &["--no-doc-tests"]);
    assert_eq!(code, 0, "{printed}");
    assert!(printed.contains("1 test: all passed"), "{printed}");
}
