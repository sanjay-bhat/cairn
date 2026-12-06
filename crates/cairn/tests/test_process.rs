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
    // Streams are on Phase 4's list (decision 0047), and Phase 4 is the phase being built:
    // until that part of its milestone lands the tests can't run, which isn't failing.
    let (code, printed) = test_file(
        "now",
        "async void Each(List<int> items) {\n    await foreach (item in items) {\n        Console.Print(\"one\");\n    }\n}\n\ntest \"waits\" {\n    Assert.Equal(1, 1);\n}\n",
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
    // `Duration` comes with the standard library of a later phase: the tests can't run
    // yet, which isn't failing.
    let (code, printed) = test_file(
        "later",
        "void Later() {\n    Console.Print(Duration.Seconds(2));\n}\n\ntest \"waits\" {\n    Assert.Equal(1, 1);\n}\n",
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

#[test]
fn a_failed_comparison_shows_each_side() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    // Power asserts (decision 0052): each side of the comparison, as written, with its
    // value. A literal side says nothing a reader can't see, and is left out.
    let (code, printed) = test_file(
        "power",
        "record Cart(List<int> Prices) {\n    public int Total() => Prices.Sum();\n}\n\nlet limit = 100;\n\ntest \"under the limit\" {\n    let cart = Cart([70, 50]);\n    Assert.True(cart.Total() <= limit);\n}\n\ntest \"not him\" {\n    let name = \"Kermit\";\n    Assert.False(name == \"Kermit\");\n}\n",
        &[],
    );
    assert_eq!(code, 1, "{printed}");
    assert!(printed.contains("cart.Total() = 120\n"), "{printed}");
    assert!(printed.contains("limit = 100\n"), "{printed}");
    assert!(printed.contains("name = \"Kermit\"\n"), "{printed}");
    assert!(!printed.contains("\"Kermit\" = "), "{printed}");
}

#[test]
fn a_test_that_leaves_a_buffer_fails_and_says_where_it_was_made() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    // From Zig's testing allocator: a buffer still held when the test ends was left to the
    // collector. One that never leaves its block is freed there, so only one handed back
    // and kept is caught.
    let (code, printed) = test_file(
        "leaks",
        "Bytes Zeros(int n) => Bytes(n);\n\ntest \"keeps it\" {\n    let b = Zeros(16);\n    Assert.Equal(16, b.Count);\n}\n\ntest \"frees it\" {\n    let b = Zeros(16);\n    b.Free();\n}\n\ntest \"its own\" {\n    let b = Bytes(8);\n    Assert.Equal(8, b.Count);\n}\n",
        &[],
    );
    assert_eq!(code, 1, "{printed}");
    assert!(printed.contains("FAIL  keeps it"), "{printed}");
    assert!(
        printed.contains("leaves 1 buffer (16 bytes) allocated"),
        "{printed}"
    );
    assert!(printed.contains("in Zeros (leaks.crn:1:"), "{printed}");
    assert!(printed.contains("ok    frees it"), "{printed}");
    assert!(printed.contains("ok    its own"), "{printed}");
}
