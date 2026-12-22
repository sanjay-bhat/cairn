//! Counting a program's steps (decision 0093), with `cairn` run as a process: one at each
//! entry to a function or lambda the program wrote, and one at each turn of a loop it wrote,
//! never inside the standard library. The count is the same on every run, a run given too
//! few stops at the same step every time, a module built without `--steps` has no counter,
//! and a host can't hold such a module to a number. Needs Node.js 22 or later; without it
//! these tests say so and pass.

use std::path::{Path, PathBuf};
use std::process::Command;

fn node() -> String {
    std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into())
}

fn node_ok() -> bool {
    Command::new(node())
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cairn-steps-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, text) in files {
        std::fs::write(dir.join(path), text).unwrap();
    }
    dir
}

fn cairn(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// 194 steps: 1 for the program, 10 turns of the `for` and 3 of the `foreach`, 3 calls of
/// the lambda, and the 177 calls `Fib(10)` makes. The list's own `Select` counts nothing.
const COUNTED: &str = "int Fib(int n) => if (n < 2) n else Fib(n - 1) + Fib(n - 2);

var total = 0;
for (var i = 0; i < 10; i += 1) {
    total += i;
}
foreach (x in [1, 2, 3]) {
    total += x;
}
let doubled = [1, 2, 3].Select(x => x * 2);
Console.Print($\"{total} {Fib(10)} {doubled}\");
";

/// 12 steps: 1 for the program, 2 calls of `Twice`, 1 for the stream's producer, 4 turns
/// of its loop and 4 of the `await foreach`. `Std.Json`'s work counts nothing.
const ASYNC: &str = "using Std.Json;

record Item(string Name, int Count);

async int Twice(int x) => x * 2;

async Stream<int> Up(int n) {
    for (var i = 0; i < n; i += 1) {
        yield i;
    }
}

let (x, y) = await (Twice(1), Twice(2));
var sum = 0;
await foreach (v in Up(4)) {
    sum += v;
}
let back = Json.Read<List<Item>>(Json.Write([Item(\"a\", 1), Item(\"b\", 2)])).Unwrap();
Console.Print($\"{x} {y} {sum} {back.Count}\");
";

const RUNAWAY: &str = "Console.Print(\"started\");
var n = 0;
while (true) {
    n += 1;
}
";

#[test]
fn the_count_is_the_programs_own_and_the_same_every_run() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    let dir = folder("count", &[("count.crn", COUNTED), ("async.crn", ASYNC)]);
    for _ in 0..3 {
        let (code, out, err) = cairn(&dir, &["run", "--steps", "1_000_000", "count.crn"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, "51 55 [2, 4, 6]\n");
        assert_eq!(err, "steps: 194 of 1000000\n");
        let (code, out, err) = cairn(&dir, &["run", "--steps", "100", "async.crn"]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, "2 4 6 2\n");
        assert_eq!(err, "steps: 12 of 100\n");
    }
    // Exactly enough is enough; one fewer stops it, at its last step.
    let (code, _, err) = cairn(&dir, &["run", "--steps", "194", "count.crn"]);
    assert_eq!(code, 0, "{err}");
    let (code, out, err) = cairn(&dir, &["run", "--steps", "193", "count.crn"]);
    assert_eq!(code, 1, "{err}");
    assert_eq!(out, "");
    assert!(
        err.starts_with("error: the program took all 193 of its steps\n    at "),
        "{err}"
    );
    assert!(err.ends_with("steps: 193 of 193\n"), "{err}");
}

#[test]
fn a_runaway_stops_at_the_same_step_every_run() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    let dir = folder("runaway", &[("runaway.crn", RUNAWAY)]);
    let first = cairn(&dir, &["run", "--steps", "5000", "runaway.crn"]);
    assert_eq!(first.0, 1, "{}", first.2);
    assert_eq!(first.1, "started\n");
    assert!(
        first.2.starts_with(
            "error: the program took all 5000 of its steps\n    at main (runaway.crn:3:1)\n"
        ),
        "{}",
        first.2
    );
    for _ in 0..2 {
        assert_eq!(
            cairn(&dir, &["run", "--steps", "5000", "runaway.crn"]),
            first
        );
    }
    // Release builds count the same.
    let (code, _, err) = cairn(
        &dir,
        &["run", "--release", "--steps", "5000", "runaway.crn"],
    );
    assert_eq!(code, 1, "{err}");
    assert!(err.ends_with("steps: 5000 of 5000\n"), "{err}");
}

#[test]
fn only_a_module_built_to_count_has_a_counter() {
    let dir = folder("built", &[("count.crn", COUNTED)]);
    let (code, _, err) = cairn(&dir, &["build", "count.crn"]);
    assert_eq!(code, 0, "{err}");
    let plain = std::fs::read(dir.join("count.wasm")).unwrap();
    assert!(!contains(&plain, b"cairn.steps"));
    let (code, _, err) = cairn(
        &dir,
        &["build", "--steps", "-o", "counted.wasm", "count.crn"],
    );
    assert_eq!(code, 0, "{err}");
    let counted = std::fs::read(dir.join("counted.wasm")).unwrap();
    assert!(contains(&counted, b"cairn.steps"));
    assert!(counted.len() > plain.len());
    // A host that asks a module without a counter to keep to a number is refused, as is a
    // number that isn't one; one with a counter says how many it took.
    if !node_ok() {
        eprintln!("skipped the host's half: no Node.js");
        return;
    }
    let script = "const { instantiate } = await import(process.argv[2]);
const quiet = { print() {}, write() {}, flush() {} };
const said = [];
for (const steps of [10, -1, 1.5]) {
  try { await instantiate({ steps, output: quiet }); said.push('ran'); } catch (e) { said.push(e.name + ': ' + e.message); }
}
console.log(said.join('\\n'));";
    std::fs::write(dir.join("host.mjs"), script).unwrap();
    let plain_run = Command::new(node())
        .arg("host.mjs")
        .arg("./count.mjs")
        .current_dir(&dir)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&plain_run.stdout);
    assert!(
        said.starts_with("CairnHostError: this program wasn't built to count its steps: build it with `--steps`\n"),
        "{said}{}",
        String::from_utf8_lossy(&plain_run.stderr)
    );
    let script = "const { instantiate } = await import(process.argv[2]);
const made = await instantiate({ steps: 1000, output: { print() {}, write() {}, flush() {} } });
await made.call('main');
console.log(made.stepsTaken());
try { await instantiate({ steps: -1 }); } catch (e) { console.log(e.message); }";
    std::fs::write(dir.join("host2.mjs"), script).unwrap();
    let counted_run = Command::new(node())
        .arg("host2.mjs")
        .arg("./counted.mjs")
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&counted_run.stdout),
        "194\n`steps` is how many steps the program may take: a whole number, 0 or more\n",
        "{}",
        String::from_utf8_lossy(&counted_run.stderr)
    );
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// A property's getter and a constructor the program wrote are functions too: recursion
/// through either costs steps (found by the review of 20 December 2026: it cost none).
#[test]
fn getters_and_constructors_count() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    let getter = "record N(int K) {\n    public int F => if (K < 2) K else N(K - 1).F + N(K - 2).F;\n}\n\nConsole.Print(N(15).F);\n";
    let ctor = "class C {\n    public int V;\n\n    C(int k) {\n        V = if (k < 2) k else C(k - 1).V + C(k - 2).V;\n    }\n}\n\nConsole.Print(C(15).V);\n";
    let dir = folder("getters", &[("getter.crn", getter), ("ctor.crn", ctor)]);
    // 1 for the program and 1,973 calls, the 1,973 a recursive Fib(15) makes.
    for file in ["getter.crn", "ctor.crn"] {
        let (code, out, err) = cairn(&dir, &["run", "--steps", "100000", file]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, "610\n");
        assert_eq!(err, "steps: 1974 of 100000\n", "{file}");
    }
    let (code, _, err) = cairn(&dir, &["run", "--steps", "500", "getter.crn"]);
    assert_eq!(code, 1, "{err}");
    assert!(
        err.starts_with("error: the program took all 500 of its steps"),
        "{err}"
    );
}
