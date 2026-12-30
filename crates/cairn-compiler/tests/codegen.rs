//! Code generation (Phase 1, milestone 3): programs compile to valid WebAssembly and print
//! the right thing when run.
//!
//! Every test validates the module with wasmparser. Tests that run programs need Node.js 22
//! or later; without it they're skipped, unless `CAIRN_REQUIRE_NODE=1` (set in CI) makes a
//! missing Node a failure.

use cairn_compiler::check::analyze;
use cairn_compiler::codegen::{self, compile};
use cairn_compiler::diag::SourceFile;
use cairn_compiler::syntax::parse_file;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Compiles `src`, which must have no syntax or type errors.
fn build(src: &str) -> Result<Vec<u8>, String> {
    let (file, mut diags) = parse_file(src);
    let analysis = analyze(&file, src);
    diags.extend(analysis.diags.iter().cloned());
    let source = SourceFile::new("test.crn".to_string(), src.to_string());
    let errors: Vec<String> = diags
        .iter()
        .filter(|d| d.is_error())
        .map(|d| d.render(&source))
        .collect();
    assert!(
        errors.is_empty(),
        "the test program has errors:\n{}",
        errors.join("\n")
    );
    compile(&file, &analysis).map_err(|ds| {
        ds.iter()
            .map(|d| d.render(&source))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// The codes and messages of the errors `src` gets from code generation.
fn build_errors(src: &str) -> Vec<(String, String)> {
    let (file, _) = parse_file(src);
    let analysis = analyze(&file, src);
    match compile(&file, &analysis) {
        Ok(_) => Vec::new(),
        Err(ds) => ds
            .into_iter()
            .map(|d| (d.code.to_string(), d.message))
            .collect(),
    }
}

fn node() -> Option<String> {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let ok = Command::new(&node)
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            let v = String::from_utf8_lossy(&o.stdout).to_string();
            v.trim_start_matches('v')
                .split('.')
                .next()?
                .parse::<u32>()
                .ok()
        })
        .is_some_and(|major| major >= 22);
    if ok {
        Some(node)
    } else if std::env::var("CAIRN_REQUIRE_NODE").is_ok_and(|v| v == "1") {
        panic!("CAIRN_REQUIRE_NODE=1 but Node.js 22+ isn't available as `{node}`");
    } else {
        None
    }
}

struct Run {
    stdout: String,
    stderr: String,
    code: i32,
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Builds and runs `src` with Node, also with JS String Builtins turned off when `fallback`.
/// `None` when Node isn't available.
fn run_with(src: &str, fallback: bool) -> Option<Run> {
    let wasm = build(src).unwrap_or_else(|e| panic!("didn't build:\n{e}"));
    let node = node()?;
    let dir = std::env::temp_dir().join(format!(
        "cairn-codegen-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.wasm"), &wasm).unwrap();
    std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")).unwrap();
    let mut cmd = Command::new(node);
    if fallback {
        cmd.arg("--no-experimental-wasm-imported-strings");
    }
    let out = cmd.arg(dir.join("p.mjs")).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    Some(Run {
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        code: out.status.code().unwrap_or(-1),
    })
}

fn run(src: &str) -> Option<Run> {
    run_with(src, false)
}

/// Runs `src` and checks it prints `expected` and exits with 0.
fn prints(src: &str, expected: &str) {
    if let Some(r) = run(src) {
        assert_eq!(r.stdout, expected, "stderr: {}", r.stderr);
        assert_eq!(r.code, 0, "stderr: {}", r.stderr);
    }
}

/// Runs `src` and checks it panics with `message` after printing `before`.
fn panics(src: &str, before: &str, message: &str) {
    if let Some(r) = run(src) {
        assert_eq!(r.stdout, before, "stderr: {}", r.stderr);
        assert_eq!(r.code, 101, "stderr: {}", r.stderr);
        assert!(
            r.stderr.starts_with(&format!("panic: {message}\n")),
            "stderr: {}",
            r.stderr
        );
    }
}

/// Wherever the number is: alone, in a list, a tuple, an enum's case, a `Some`, a map's value
/// or its key, behind a name that has JSON's own signs in it (decision 0141).
#[test]
fn a_number_json_has_not_got_is_a_panic_that_says_where() {
    for (value, says) in [
        ("0.0 / zero", "`NaN`"),
        ("-1.0 / zero", "`-Infinity`"),
        ("[1.0, 2.0, 1.0 / zero]", "`Infinity`, at `$[2]`"),
        ("(1, (true, 0.0 / zero))", "`NaN`, at `$[1][1]`"),
        (
            "[Shape.Dot, Shape.Round(1.0 / zero)]",
            "`Infinity`, at `$[1].r`",
        ),
        (
            "[\"a\": Odd(None), \"b,]:\\\"\": Odd(Some(0.0 / zero))]",
            "`NaN`, at `$.b,]:\".x: [y`",
        ),
        ("[1.5: 1, 1.0 / zero: 2]", "`Infinity`, at `$[1][0]`"),
        (
            "[[[]], [[1.0], [2.0, 0.0 / zero]]]",
            "`NaN`, at `$[1][1][1]`",
        ),
        ("(\"NaN\", 0.0f / 0.0f)", "`NaN`, at `$[1]`"),
    ] {
        panics(
            &format!(
                "using Std.Json;\nenum Shape {{ Round(double R), Dot }}\n\
                 record Odd([Name(\"x: [y\")] double? X);\nlet zero = 0.0;\n\
                 Console.Print(Json.Write({value}));\n"
            ),
            "",
            &format!("JSON has no number for {says}"),
        );
    }
}

fn lines(items: &[&str]) -> String {
    items.iter().map(|s| format!("{s}\n")).collect()
}

#[test]
fn fibonacci() {
    prints(
        "int Fib(int n) => if (n < 2) n else Fib(n - 1) + Fib(n - 2);
         long FibLong(int n) {
             var (a, b) = (0L, 1L);
             foreach (_ in 0..n) { (a, b) = (b, a + b); }
             return a;
         }
         Console.Print(Fib(20));
         Console.Print(FibLong(91));",
        &lines(&["6765", "4660046610375530309"]),
    );
}

#[test]
fn fizzbuzz() {
    let expected = lines(&[
        "1", "2", "Fizz", "4", "Buzz", "Fizz", "7", "8", "Fizz", "Buzz", "11", "Fizz", "13", "14",
        "FizzBuzz",
    ]);
    prints(
        r#"foreach (i in 1..=15) {
               let s = match ((i % 3, i % 5)) {
                   (0, 0) => "FizzBuzz",
                   (0, _) => "Fizz",
                   (_, 0) => "Buzz",
                   _ => $"{i}",
               };
               Console.Print(s);
           }"#,
        &expected,
    );
    prints(
        r#"for (var i = 1; i <= 15; i++) {
               if (i % 15 == 0) { Console.Print("FizzBuzz"); }
               else if (i % 3 == 0) { Console.Print("Fizz"); }
               else if (i % 5 == 0) { Console.Print("Buzz"); }
               else { Console.Print(i); }
           }"#,
        &expected,
    );
}

#[test]
fn integer_overflow_traps() {
    panics(
        "int Add(int a, int b) => a + b;
         Console.Print(Add(2147483646, 1));
         Console.Print(Add(2147483647, 1));",
        "2147483647\n",
        "integer overflow",
    );
    panics(
        "int Neg(int a) => -a;
         Console.Print(Neg(-2147483647));
         Console.Print(Neg(-2147483648));",
        "2147483647\n",
        "integer overflow",
    );
    panics(
        "int Mul(int a, int b) => a * b;
         Console.Print(Mul(46340, 46340));
         Console.Print(Mul(46341, 46341));",
        "2147395600\n",
        "integer overflow",
    );
    panics(
        "long Sub(long a, long b) => a - b;
         Console.Print(Sub(-9223372036854775807, 1));
         Console.Print(Sub(-9223372036854775808, 1));",
        "-9223372036854775808\n",
        "integer overflow",
    );
    panics(
        "byte Sub(byte a, byte b) => a - b;
         Console.Print(Sub(5, 3));
         Console.Print(Sub(3, 5));",
        "2\n",
        "integer overflow",
    );
    panics(
        "int Div(int a, int b) => a / b;
         Console.Print(Div(-2147483648, -1));",
        "",
        "integer overflow",
    );
}

#[test]
fn long_multiplication_edges() {
    let program = |a: &str, b: &str| {
        format!("long Mul(long a, long b) => a * b;\nConsole.Print(Mul({a}, {b}));")
    };
    prints(
        &program("3037000499", "3037000499"),
        "9223372030926249001\n",
    );
    prints(
        &program("-9223372036854775808", "1"),
        "-9223372036854775808\n",
    );
    prints(
        &program("-1", "9223372036854775807"),
        "-9223372036854775807\n",
    );
    prints(&program("0", "-9223372036854775808"), "0\n");
    for (a, b) in [
        ("3037000500", "3037000500"),
        ("-9223372036854775808", "-1"),
        ("-1", "-9223372036854775808"),
        ("4294967296", "4294967296"),
    ] {
        panics(&program(a, b), "", "integer overflow");
    }
}

#[test]
fn division_by_zero_traps() {
    panics(
        "int Zero() => 0;\nConsole.Print(1 / Zero());",
        "",
        "division by zero",
    );
    panics(
        "long Zero() => 0;\nConsole.Print(1L % Zero());",
        "",
        "division by zero",
    );
    // Floating-point division follows IEEE.
    prints(
        "double Zero() => 0.0;\nConsole.Print(1.0 / Zero());\nConsole.Print(0.0 / Zero());",
        "Infinity\nNaN\n",
    );
}

#[test]
fn conversions() {
    prints(
        "let big = 2147483647;
         Console.Print(long(big) * 2);
         Console.Print(int(-2.9));
         Console.Print(byte(255.9));
         Console.Print(double(3) / 2.0);
         Console.Print(float(1) / 3.0f);
         Console.Print(double(float(0.1)));
         Console.Print(long(3000000000));",
        &lines(&[
            "4294967294",
            "-2",
            "255",
            "1.5",
            "0.33333334",
            "0.10000000149011612",
            "3000000000",
        ]),
    );
    panics(
        "long Big() => 3000000000L;\nConsole.Print(int(Big()));",
        "",
        "number out of range for the conversion",
    );
    panics(
        "Console.Print(int(1e20));",
        "",
        "number out of range for the conversion",
    );
    panics(
        "int Big() => 256;\nConsole.Print(byte(Big()));",
        "",
        "number out of range for the conversion",
    );
}

#[test]
fn numbers_print_like_javascript() {
    prints(
        "Console.Print(-2147483648);
         Console.Print(0.1f);
         Console.Print(1.0 / 3.0);
         Console.Print(100.0);
         Console.Print(-7.5 % 2.0);
         Console.Print(7.5f % 2.0f);
         Console.Print(-7 % 3);
         Console.Print(0xff);
         Console.Print(0b101);
         Console.Print(1_000_000);",
        &lines(&[
            "-2147483648",
            "0.1",
            "0.3333333333333333",
            "100",
            "-1.5",
            "1.5",
            "-1",
            "255",
            "5",
            "1000000",
        ]),
    );
}

#[test]
fn loops_break_and_continue() {
    prints(
        "int FirstOver(int limit) {
             foreach (i in 0..100) {
                 foreach (j in 0..100) {
                     if (i * j > limit) { return i * 1000 + j; }
                     if (j > i) { break; }
                 }
             }
             return -1;
         }
         Console.Print(FirstOver(50));
         var n = 0;
         while (true) {
             n++;
             if (n % 2 == 0) { continue; }
             if (n > 7) { break; }
             Console.Write(n);
         }
         Console.Print();
         for (var i = 0; i < 6; i++) {
             if (i == 2) { continue; }
             Console.Write(i);
         }
         Console.Print();",
        &lines(&["7008", "1357", "01345"]),
    );
}

#[test]
fn ranges_include_their_end_without_overflowing() {
    prints(
        "var n = 0;
         foreach (i in 2147483645..=2147483647) { n += 1; }
         Console.Print(n);
         foreach (i in 5..5) { Console.Print(\"never\"); }
         foreach (i in 5..=4) { Console.Print(\"never\"); }
         let end = 5L;
         foreach (i in 0..end) { Console.Write(i); }
         Console.Print();",
        "3\n01234\n",
    );
}

#[test]
fn match_with_guards_and_bindings() {
    prints(
        r#"string Grade(int score) => match score {
               100 => "perfect",
               s when s >= 90 => $"A ({s})",
               s when s >= 80 => "B",
               -1 => "absent",
               _ => "C",
           };
           Console.Print(Grade(100));
           Console.Print(Grade(95));
           Console.Print(Grade(85));
           Console.Print(Grade(-1));
           Console.Print(Grade(3));
           match (2.5) { 2.5 => Console.Print("exact"), _ => Console.Print("no") }
           let word = "two";
           let n = match word { "one" => 1, "two" => 2, _ => 0 };
           Console.Print(n);
           Console.Print(match (n > 1) { true => "big", false => "small" });"#,
        &lines(&["perfect", "A (95)", "B", "absent", "C", "exact", "2", "big"]),
    );
}

#[test]
fn if_and_blocks_are_expressions() {
    prints(
        r#"let label = if (3 > 2) "yes" else "no";
           let n = { let a = 2; let b = 3; a * b };
           int Sign(int x) {
               if (x < 0) { return -1; }
               if (x == 0) { 0 } else { 1 }
           }
           Console.Print($"{label} {n} {Sign(-5)} {Sign(0)} {Sign(9)}");"#,
        "yes 6 -1 0 1\n",
    );
}

#[test]
fn and_or_short_circuit() {
    prints(
        "var calls = 0;
         bool Hit(bool r) { calls += 1; return r; }
         let a = Hit(false) && Hit(true);
         let b = Hit(true) || Hit(false);
         Console.Print($\"{a} {b} {calls}\");",
        "false true 2\n",
    );
}

#[test]
fn strings() {
    prints(
        r#"let s = "abc" + "def";
           Console.Print(s.Length);
           Console.Print(s == "abcdef");
           Console.Print(s != "x");
           Console.Print("a" < "b");
           Console.Print("b" <= "a");
           Console.Print(5.ToString() + true.ToString());
           Console.Print($"{true} {false} {1.5} {2.5f} {10L} {byte(7)} {""}|");
           var t = "x";
           t += "y";
           Console.Print(t);
           Console.Print("héllo 🙂".Length);"#,
        &lines(&[
            "6",
            "true",
            "true",
            "true",
            "false",
            "5true",
            "true false 1.5 2.5 10 7 |",
            "xy",
            "8",
        ]),
    );
}

#[test]
fn strings_without_builtins() {
    // Engines without JS String Builtins use the loader's JavaScript versions.
    if let Some(r) = run_with(
        r#"let s = "ab" + "c";
           Console.Print($"{s} {s.Length} {s == "abc"} {"a" < "b"}");"#,
        true,
    ) {
        assert_eq!(r.stdout, "abc 3 true true\n", "{}", r.stderr);
    }
}

#[test]
fn top_level_bindings_are_globals() {
    prints(
        r#"let x = 1;
           Console.Print(x);
           let y = "second";
           Console.Print(y);
           var total = 0;
           void Add(int n) { total += n; }
           Add(5);
           Add(7);
           Console.Print(total);
           let (q, r) = (17 / 5, 17 % 5);
           int Both() => q * 10 + r;
           Console.Print(Both());"#,
        &lines(&["1", "second", "12", "32"]),
    );
}

#[test]
fn tuples_swap() {
    prints(
        "var (a, b) = (1, 2);
         (a, b) = (b, a);
         let (c, d) = (b, a);
         Console.Print($\"{a}{b} {c}{d}\");",
        "21 12\n",
    );
}

#[test]
fn named_and_default_arguments() {
    prints(
        "int Box(int width, int height = 2, int depth = 1) => width * height * depth;
         Console.Print(Box(3));
         Console.Print(Box(3, 4));
         Console.Print(Box(width: 3, depth: 5));
         Console.Print(Box(depth: 2, width: 3, height: 3));",
        &lines(&["6", "12", "30", "18"]),
    );
    // Arguments run in the order they're written, whatever the parameter order.
    prints(
        r#"var log = "";
           int Note(string s, int v) { log += s; return v; }
           int Pair(int a, int b) => a - b;
           Console.Print(Pair(b: Note("b", 1), a: Note("a", 10)));
           Console.Print(log);"#,
        "9\nba\n",
    );
}

#[test]
fn panic_reports_the_stack() {
    if let Some(r) = run(r#"void Check(int x) {
            if (x > 2) { panic($"x is too big: {x}"); }
        }
        void Outer() { Check(1); Check(3); }
        Console.Print("start");
        Outer();
        Console.Print("never");"#)
    {
        assert_eq!(r.stdout, "start\n");
        assert_eq!(r.code, 101);
        assert_eq!(
            r.stderr,
            "panic: x is too big: 3\n    at Check\n    at Outer\n    at main\n"
        );
    }
}

#[test]
fn deep_recursion_is_a_stack_overflow_panic() {
    if let Some(r) = run("int Deep(int n) => if (n == 0) 0 else 1 + Deep(n - 1);
                          Console.Print(Deep(10000000));")
    {
        assert_eq!(r.code, 101);
        assert!(
            r.stderr
                .starts_with("panic: stack overflow (too much recursion)\n    at Deep ("),
            "{}",
            r.stderr
        );
    }
}

#[test]
fn main_function_and_exit_code() {
    if let Some(r) = run("int Main() { Console.Print(\"hi\"); return 3; }") {
        assert_eq!(r.stdout, "hi\n");
        assert_eq!(r.code, 3);
    }
    prints(
        "void Main() { Console.Write(\"a\"); Console.Write(\"b\"); }",
        "ab",
    );
}

#[test]
fn public_functions_are_exported() {
    let wasm = build("public int Twice(int x) => x * 2;\nint Hidden() => 1;").unwrap();
    let mut exports = Vec::new();
    for payload in wasmparser::Parser::new(0).parse_all(&wasm) {
        if let wasmparser::Payload::ExportSection(s) = payload.unwrap() {
            for e in s {
                exports.push(e.unwrap().name.to_string());
            }
        }
    }
    // The function itself, and the adapter the host calls it through checked (decisions
    // 0049 and 0086); `Hidden` neither.
    assert_eq!(exports, ["Twice", "cairn.export.Twice"]);
}

#[test]
fn dead_code_after_return_still_validates() {
    build(
        "int F(int x) {
             return x;
             Console.Print(\"unreachable\");
         }
         int G(int x) {
             while (true) { if (x > 0) { return x; } }
         }
         int H(int x) => if (x > 0) { return 1; } else { panic(\"no\") };
         Console.Print(F(1) + G(2) + H(3));
         return;
         Console.Print(\"after\");",
    )
    .unwrap();
}

/// A gap the phase being built, or a later one, brings is skipped by `cairn test`; one an
/// earlier phase left is a failure. What Phase 5 left is "planned" (decision
/// 0104), so no gap names Phase 5 any more, and this holds the rule to its words.
#[test]
fn a_gap_this_phase_or_a_later_one_brings_is_skipped() {
    use cairn_compiler::codegen::later_phase_gap;
    use cairn_compiler::diag::{Diagnostic, Span};
    let gap = |note: &str| {
        Diagnostic::error(
            "C0301",
            "x can't be compiled to WebAssembly yet",
            Span::at(0),
        )
        .with_note(note)
    };
    assert!(later_phase_gap(&gap("Phase 7 of the roadmap adds this")));
    assert!(later_phase_gap(&gap("Phase 8 of the roadmap adds this")));
    assert!(later_phase_gap(&gap(
        "this is planned, and no release is named for it yet"
    )));
    assert!(!later_phase_gap(&gap("Phase 6 of the roadmap adds this")));
    assert!(later_phase_gap(&gap(
        "a later phase of the roadmap adds this"
    )));
    assert!(!later_phase_gap(&gap(
        "no phase of the roadmap has taken this on yet"
    )));
    assert!(!later_phase_gap(&gap("Phase 3 of the roadmap adds this")));
}

#[test]
fn later_phases_are_reported_not_crashed() {
    let cases = [
        (
            "T Pick<T>(T a, T b) => a;\nlet f = Pick;\nConsole.Print(1);",
            "function used as a value",
        ),
        (
            "record Tags(Comparable<int> E);\nvoid Show(Tags t) { Console.Print(t); }",
            "type (here `Comparable<int>`)",
        ),
        ("let xs = Schema.Of(4);\nConsole.Print(1);", "`Schema.Of`"),
        (
            "record Maybe<T>(int N);\nlet m = Maybe(1);\nConsole.Print(m.N);",
            "generic type",
        ),
        ("Console.Print(Schema.Of(2));", "`Schema.Of`"),
        (
            "void F() { int G() => 1; Console.Print(G()); }\nF();",
            "a function declared inside a block",
        ),
    ];
    for (src, what) in cases {
        let errors = build_errors(src);
        assert_eq!(errors.len(), 1, "{src}: {errors:?}");
        assert_eq!(errors[0].0, "C0301", "{src}");
        assert!(errors[0].1.contains(what), "{src}: {}", errors[0].1);
    }
}

fn examples() -> Vec<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "crn"))
        .collect();
    files.sort();
    files
}

#[test]
fn examples_build_or_name_the_phase_they_need() {
    for path in examples() {
        let src = std::fs::read_to_string(&path).unwrap();
        for (code, message) in build_errors(&src) {
            assert_eq!(code, "C0301", "{}: {message}", path.display());
        }
    }
}

#[test]
fn numeric_examples_run() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let hello = std::fs::read_to_string(dir.join("01-hello.crn")).unwrap();
    prints(&hello, "Hello from Cairn!\n");
    let numbers = std::fs::read_to_string(dir.join("11-numbers.crn")).unwrap();
    if let Some(r) = run(&numbers) {
        assert!(r.stdout.starts_with("1\n2\nFizz\n"), "{}", r.stdout);
        assert!(r.stdout.contains("Fib(90) = 2880067194370816120\n"));
        assert!(r.stdout.contains("25 primes below 100\n"));
        assert_eq!(r.code, 0);
    }
}

// ---------------------------------------------------------------- found by the M3 review

#[test]
fn void_variables_have_no_storage() {
    prints(
        "void G() {}
         var z = G();
         z = G();
         Console.Print(z);
         let x = 5;
         void F() {
             let x = G();
             Console.Print(x);
         }
         let q = 7;
         F();
         { let x = G(); Console.Print(x); }
         Console.Print(x + q);",
        &lines(&["()", "()", "()", "12"]),
    );
}

#[test]
fn interpolation_turns_each_value_into_text() {
    // `+` joins only strings (decision 0067); interpolation writes the rest.
    prints(
        r#"let x = 2.5;
           var s = $"n={1}";
           s += $"{2}";
           s += $"{true}";
           Console.Print(s + $"{x}" + "!");
           Console.Print($"{1}a{2L}{1.5f}");"#,
        &lines(&["n=12true2.5!", "1a21.5"]),
    );
}

#[test]
fn conversions_keep_their_argument_type() {
    prints(
        "let a = 1;
         let c = true;
         Console.Print(long(if (c) a else 2) * 3000000000L);
         Console.Print(double(1 / 2));
         let d = 2.5;
         Console.Print(int((if (c) d else d) * 2.0));",
        &lines(&["3000000000", "0.5", "5"]),
    );
    // Arithmetic on literals alone takes the target type, as in `let x: double = 1 / 2;`
    // (spec chapter 2); anything else is converted after it's computed.
    prints(
        "Console.Print(long(2147483647 + 1));\nlet one = 1;\nConsole.Print(double(one / 2));",
        "2147483648\n0\n",
    );
    panics(
        "let big = 2147483647;\nConsole.Print(long(big + 1));",
        "",
        "integer overflow",
    );
}

/// A function handed on is called when its caller likes, so what it reads of the top-level names
/// is asked about where it could be too early, whatever its type (decision 0141).
#[test]
fn an_early_read_panics_with_the_name() {
    let values = [
        "7",
        "7L",
        "1.5",
        "true",
        "\"x\"",
        "[1, 2]",
        "P(1)",
        "K()",
        "E.One",
        "(1, \"a\")",
        "Some(1)",
        "[\"a\": 1]",
        "() => 1",
        "Bytes(2)",
    ];
    for value in values {
        let decls = "record P(int X); class K {} enum E { One, Two(int N) }
            void Try(Func<int> f) { Console.Print(f()); }
            int Read() { let mine = late; return 1; }";
        panics(
            &format!("{decls} Console.Print(0); Try(Read); let late = {value}; Try(Read);"),
            "0\n",
            "read before it was given its value: `late`",
        );
        let kept = "class Later {
                List<Func<int>> all = [];
                public void Keep(Func<int> uses Nothing f) { all.Add(f); }
                public void Run() { foreach (f in all) { Console.Print(f()); } }
            }";
        prints(
            &format!("{decls} {kept} let l = Later(); l.Keep(Read); let late = {value}; l.Run(); Try(Read);"),
            "1\n1\n",
        );
    }
}

/// Declared first and called after, a name is read as it is: nothing asks.
#[test]
fn a_read_in_order_is_not_asked_about() {
    let asks = |src: &str| {
        let wasm = build(src).unwrap();
        String::from_utf8_lossy(&wasm).contains("read before it was given")
    };
    let read = "int Read() => late; void Try(Func<int> f) { Console.Print(f()); }";
    assert!(!asks(&format!(
        "{read} let late = 1; Try(Read); Console.Print(Read());"
    )));
    assert!(!asks(&format!(
        "{read} let late = 1; let after = Read(); Try(() => after);"
    )));
    assert!(asks(&format!("{read} Try(Read); let late = 1;")));
}

#[test]
fn programs_without_an_entry_point() {
    let wasm = build("public int F() => 1;").unwrap();
    assert!(!codegen::has_entry(&wasm));
    assert!(codegen::has_entry(&build("Console.Print(1);").unwrap()));
    assert!(codegen::has_entry(&build("void Main() {}").unwrap()));
    let errors = build_errors("void Main(int x) {}");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].0, "C0302");
    assert!(errors[0].1.contains("a `List<string>`"));
}

#[test]
fn long_panic_stacks_are_complete() {
    let mut src = String::from("void F1() { panic(\"deep\"); }\n");
    for i in 2..=15 {
        src.push_str(&format!("void F{i}() {{ F{}(); }}\n", i - 1));
    }
    src.push_str("F15();\n");
    if let Some(r) = run(&src) {
        let mut expected = String::from("panic: deep\n");
        for i in 1..=15 {
            expected.push_str(&format!("    at F{i}\n"));
        }
        expected.push_str("    at main\n");
        assert_eq!(r.stderr, expected);
    }
    if let Some(r) = run("int Deep(int n) => if (n == 0) 0 else 1 + Deep(n - 1);
                          Console.Print(Deep(10000000));")
    {
        assert!(
            r.stderr.ends_with("    ... (older frames not shown)\n"),
            "{}",
            r.stderr
        );
    }
}

#[test]
fn loader_handles_unusual_file_names() {
    let Some(node) = node() else { return };
    let wasm = build("Console.Print(\"ok\");").unwrap();
    let dir = std::env::temp_dir().join(format!("cairn-codegen-names-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["a#b", "50%", "what?", "with space", "naïve"] {
        std::fs::write(dir.join(format!("{name}.wasm")), &wasm).unwrap();
        let loader = dir.join(format!("{name}.mjs"));
        std::fs::write(&loader, codegen::loader_js(&format!("{name}.wasm"))).unwrap();
        let out = Command::new(&node).arg(&loader).output().unwrap();
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "ok\n",
            "{name}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn main_must_be_plain() {
    for (src, what) in [
        ("void Main<T>() {}", "generic"),
        ("void Main(int x) {}", "a `List<string>`"),
        ("void Main(List<int> x) {}", "a `List<string>`"),
        ("void Main(List<string> x, int y) {}", "a `List<string>`"),
        ("string Main() => \"x\";", "`void` or `int`"),
    ] {
        let errors = build_errors(src);
        assert_eq!(errors.len(), 1, "{src}: {errors:?}");
        assert_eq!(errors[0].0, "C0302", "{src}");
        assert!(errors[0].1.contains(what), "{src}: {}", errors[0].1);
    }
}

#[test]
fn nested_loops_break_the_right_one() {
    prints(
        "var i = 0;
         while (i < 3) {
             i++;
             var j = 0;
             while (j < 5) {
                 if (j == 1) { break; }
                 j++;
             }
             foreach (k in 0..4) {
                 if (k == 1) { continue; }
                 if (k == 3) { break; }
                 Console.Write(k);
             }
             Console.Print(j);
         }",
        "021\n021\n021\n",
    );
}

#[test]
fn a_top_level_let_that_cant_compile_leaves_later_ones_alone() {
    // Found by the M4 corpus: later globals took the failed one's slot and its type.
    let errors = build_errors(
        "record Box(Comparable<int> V);\nlet p = Box(Schema.Of(5));\nint F() => 1;\nlet (q, r) = (F(), 2);\nlet n = 5;\nvar (a, b) = (1, 2);\n(a, b) = (b, a);\nConsole.Print($\"{n} {a} {b}\");\n",
    );
    // Only `Box`'s field: uses of `p` stay quiet, and nothing after it is affected.
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].0, "C0301");
}

#[test]
fn a_signature_names_the_type_it_cant_compile() {
    let errors = build_errors("Comparable<int> Pair(Comparable<int> a) => a;\n");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].1.contains("`Comparable<int>`"), "{}", errors[0].1);
}

/// Found by the M8 review: the loader kept one table of lines, so with two programs
/// loaded a panic in the first was given the second's lines; and a damaged table hung it.
#[test]
fn each_module_has_its_own_lines() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/host/");
    let src = std::fs::read_to_string(format!("{root}two-programs.crn")).unwrap();
    let script = std::fs::read_to_string(format!("{root}two-programs.mjs")).unwrap();
    let with_lines = |name: &str, src: &str| {
        let (file, _) = parse_file(src);
        let analysis = analyze(&file, src);
        let source = SourceFile::new(name.to_string(), src.to_string());
        codegen::compile_from(&file, &analysis, &source).unwrap()
    };
    let first = with_lines("first.crn", &src);
    let second = with_lines("second.crn", &format!("\n\n\n{src}"));
    // A table that ends in the middle of a number.
    let mut damaged = codegen::lines::without(&first);
    let name = codegen::lines::NAME.as_bytes();
    damaged.extend([0, name.len() as u8 + 4, name.len() as u8]);
    damaged.extend(name);
    damaged.extend([0xff, 0xff, 0xff]);
    let Some(node) = node() else { return };
    let dir = std::env::temp_dir().join(format!(
        "cairn-codegen-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.wasm"), &first).unwrap();
    std::fs::write(dir.join("second.wasm"), &second).unwrap();
    std::fs::write(dir.join("damaged.wasm"), &damaged).unwrap();
    std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")).unwrap();
    std::fs::write(dir.join("test.mjs"), script).unwrap();
    let out = Command::new(node)
        .arg(dir.join("test.mjs"))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        stdout, "Divide (first.crn:3:12)\nDivide (second.crn:6:12)\nStop (first.crn:7:5)\nDivide\n",
        "{stderr}"
    );
}

/// Decision 0046: maps and sets hash their keys with SipHash-1-3 under a seed the program
/// draws from its host, so keys from outside can't be chosen to collide. The module's three
/// hash functions give Rust's own SipHash-1-3 answers under a key of zeros and a second
/// implementation's under another key; the seed is asked for twice, at the first key; two
/// instances hash differently and print the same.
#[test]
fn map_keys_are_hashed_with_siphash_under_a_seed_from_the_host() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/host/");
    let src = std::fs::read_to_string(format!("{root}keyed-hash.crn")).unwrap();
    let script = std::fs::read_to_string(format!("{root}keyed-hash.mjs")).unwrap();
    let wasm = build(&src).unwrap_or_else(|e| panic!("didn't build:\n{e}"));
    let Some(node) = node() else { return };
    let dir = std::env::temp_dir().join(format!(
        "cairn-codegen-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.wasm"), &wasm).unwrap();
    std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")).unwrap();
    std::fs::write(dir.join("test.mjs"), script).unwrap();
    let out = Command::new(node)
        .arg(dir.join("test.mjs"))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        stdout,
        "reference matches the paper: true\n\
         seed asked for twice, on the first key: true\n\
         matches Rust's SipHash-1-3: all 13\n\
         matches the reference under another key: all 841\n\
         keys made of numbers, as one message: all 120\n\
         two instances hash differently: true\n\
         and print the same: true 39 40 40 Some(0) Some(39) Some(\"l1\")\n\
         no seed among the exports: true\n",
        "{stderr}"
    );
}

/// A wait leaves nothing in the engine's old generation: the function a waiting task is
/// woken by is allocated young (the loader's `brief`), where one written straight onto the
/// task was allocated old and stayed until a full collection; and a function value awaited
/// where it is called is a plain call, where it started a task, whose stack the engine
/// leaves part of there. `tests/host/brief-waits` counts what 60,000 waits of each kind
/// leave.
#[test]
fn a_wait_leaves_nothing_in_the_old_generation() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/host/");
    let src = std::fs::read_to_string(format!("{root}brief-waits.crn")).unwrap();
    let script = std::fs::read_to_string(format!("{root}brief-waits.mjs")).unwrap();
    let wasm = build(&src).unwrap_or_else(|e| panic!("didn't build:\n{e}"));
    let Some(node) = node() else { return };
    let dir = std::env::temp_dir().join(format!(
        "cairn-codegen-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.wasm"), &wasm).unwrap();
    std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")).unwrap();
    std::fs::write(dir.join("test.mjs"), script).unwrap();
    let out = Command::new(node)
        .arg(dir.join("test.mjs"))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        stdout,
        "a binding's promise: nothing kept\n\
         a stream's items: nothing kept\n\
         an async function as a value: nothing kept\n\
         a lambda that awaits: nothing kept\n\
         a function that waits for nothing, where one that gives a task is wanted: nothing kept\n\
         300000\n",
        "stderr: {stderr}"
    );
}

/// A string is imported by its own text, and a name in a module has at most 100,000 bytes.
/// The lexer refuses a literal over 64 KB, but not one inside an interpolation: that was an
/// internal compiler error, and is joined from pieces cut between characters.
#[test]
fn a_string_longer_than_a_modules_names_may_be() {
    for (text, units) in [
        ("x".repeat(100_000), 100_000),
        ("ab🐸".repeat(50_001), 200_004),
    ] {
        prints(
            &format!(
                "Console.Print($\"{{\"{text}\".Length}} {{\"{text}\".EndsWith(\"{}\")}}\");\n",
                &text[text.len() - 6..]
            ),
            &format!("{units} true\n"),
        );
    }
}

/// Decision 0079: `Json.Read` reads a text in one pass when it is what nearly every caller
/// sends, and the long way otherwise. The two must give one answer, on the texts a caller
/// sends and on every small change to them; and the quick way has to be the way a text in
/// order goes, or the test would pass with it never run.
#[test]
fn the_quick_json_reader_agrees_with_the_long_way() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/host/");
    let src = std::fs::read_to_string(format!("{root}json-quick.crn")).unwrap();
    let script = std::fs::read_to_string(format!("{root}json-quick.mjs")).unwrap();
    let wasm = build(&src).unwrap_or_else(|e| panic!("didn't build:\n{e}"));
    let Some(node) = node() else { return };
    let dir = std::env::temp_dir().join(format!(
        "cairn-codegen-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.wasm"), &wasm).unwrap();
    std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")).unwrap();
    std::fs::write(dir.join("test.mjs"), script).unwrap();
    let out = Command::new(node)
        .arg(dir.join("test.mjs"))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        stdout,
        "good texts read both ways: 24\n\
         quick for a text in order: true\n\
         long for the same text inside another: true\n\
         long for a property out of order: true\n\
         changed texts: 54069, still the value: 7850\n\
         careless texts read: 9\n\
         the two ways agree on every text\n",
        "{stderr}"
    );
}

/// The goal of Phase 2's last milestone: JavaScript reads and writes a Cairn `Bytes` in
/// place, and buffers the program drops are released by the collector.
#[test]
fn javascript_shares_bytes_without_a_copy() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/host/");
    let src = std::fs::read_to_string(format!("{root}shared-bytes.crn")).unwrap();
    let script = std::fs::read_to_string(format!("{root}shared-bytes.mjs")).unwrap();
    let wasm = build(&src).unwrap_or_else(|e| panic!("didn't build:\n{e}"));
    let Some(node) = node() else { return };
    let dir = std::env::temp_dir().join(format!(
        "cairn-codegen-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.wasm"), &wasm).unwrap();
    std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")).unwrap();
    std::fs::write(dir.join("test.mjs"), script).unwrap();
    let out = Command::new(node)
        .arg("--expose-gc")
        .arg(dir.join("test.mjs"))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let mut lines = stdout.lines();
    assert_eq!(
        lines.next(),
        Some("Uint8Array [ 0, 3, 6, 9, 12 ] 30"),
        "{stderr}"
    );
    // JavaScript wrote 200 over the first byte, and Cairn's `Sum` saw it: one memory.
    assert_eq!(lines.next(), Some("230 true"), "{stderr}");
    assert_eq!(
        lines.next(),
        Some("Float64Array [ 0, 0.5, 1, 1.5 ]"),
        "{stderr}"
    );
    assert_eq!(lines.next(), Some("60"), "{stderr}");
    // 2000 buffers of 1 MB each, never freed by hand: far less than 2 GB is in use.
    let mb: u32 = lines
        .next()
        .and_then(|l| l.rsplit(' ').next()?.parse().ok())
        .unwrap_or_else(|| panic!("no memory line: {stdout}\n{stderr}"));
    assert!(
        mb < 400,
        "the collector didn't release the buffers: {mb} MB in use"
    );
    // Found by the M5 review: a `Buffer<double>` passed as `Bytes` read out of bounds, and
    // a view whose buffer object was dropped had its memory released under it.
    assert_eq!(
        lines.next(),
        Some("wrong element type refused: true"),
        "{stderr}"
    );
    assert_eq!(
        lines.next(),
        Some("view intact after gc: 0,3,6,9"),
        "{stderr}"
    );
    // The memory grew under a `live` handle and it still reads the same numbers.
    assert_eq!(lines.next(), Some("live after growth: 3 3 8"), "{stderr}");
    assert_eq!(
        lines.next(),
        Some("stable views stay attached: true"),
        "{stderr}"
    );
    assert_eq!(lines.next(), Some("live after Free: 0 3"), "{stderr}");
    // Found by the server benchmark (12 December 2026): a buffer made in the middle of an
    // expression waited for the collector, and the memory grew until it ran.
    assert_eq!(
        lines.next(),
        Some("temporaries grew the memory by: 0"),
        "{stderr}"
    );
}

/// Decision 0087, as milestone 7's review held it: a function lent to JavaScript logs under
/// its lender's context however late it is called, a panic in a task's first run is one
/// record, a host's call has a trail of its own, a constructor's `Log.With` ends with it, a
/// cut value marks its records, and nothing of it reaches a setter on a prototype.
#[test]
fn a_record_carries_its_own_tasks_context_and_no_other() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/host/");
    let src = std::fs::read_to_string(format!("{root}log-context.crn")).unwrap();
    let script = std::fs::read_to_string(format!("{root}log-context.mjs")).unwrap();
    let wasm = build(&src).unwrap_or_else(|e| panic!("didn't build:\n{e}"));
    let Some(node) = node() else { return };
    let dir = std::env::temp_dir().join(format!(
        "cairn-codegen-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.wasm"), &wasm).unwrap();
    std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")).unwrap();
    std::fs::write(dir.join("test.mjs"), script).unwrap();
    let out = Command::new(node)
        .arg(dir.join("test.mjs"))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        stdout,
        "a lent function called late: A undefined | the other task: B\n\
         a panic in a task's first run: 1 before, in the task\n\
         a host call's own trail: before the panic\n\
         in a constructor: j-1 | after it: undefined\n\
         with setters on the prototypes: threw nothing | they saw: nothing\n\
         the record: 4111-1111 [\"t-1\",\"t-2\",\"t-3\"] 8193 | marked cut: true | numbered: number\n\
         every key set by definition: saw nothing | threw CairnPanic\n\
         the records: Declined main 4111-1111 | the panic's: it broke for 4111-2222 before the panic\n\
         after a sink called back in: first=alice second=alice child woke=alice third=alice\n\
         a panic through a promise: before the binding, a quick task\n",
        "{stderr}"
    );
}

/// Decision 0073: a log record's fields and attributes, a level that is off evaluating
/// nothing, keys a value can't forge, values cut at the limits, an event sampled past 100
/// a second, and one JSON line a record on stderr, U+2028 escaped, when the host takes none.
/// Decision 0087: `Log.With`, a task's copy, and a panic's record with its trail.
#[test]
fn log_records_are_structured_bounded_and_unforgeable() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/host/");
    let src = std::fs::read_to_string(format!("{root}log-records.crn")).unwrap();
    let script = std::fs::read_to_string(format!("{root}log-records.mjs")).unwrap();
    let wasm = build(&src).unwrap_or_else(|e| panic!("didn't build:\n{e}"));
    let Some(node) = node() else { return };
    let dir = std::env::temp_dir().join(format!(
        "cairn-codegen-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.wasm"), &wasm).unwrap();
    std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")).unwrap();
    std::fs::write(dir.join("test.mjs"), script).unwrap();
    let out = Command::new(node)
        .arg(dir.join("test.mjs"))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        stdout,
        "levels: INFO,WARN,ERROR,INFO,INFO\n\
         debug off evaluates nothing: true\n\
         event: charging {order.customer_id} for {order.cents} | charging A-1 for 250\n\
         attributes: {\"customer_id\":\"A-1\",\"cents\":250} {\"customer_id\":\"A-1\",\"cents\":250}\n\
         logger and seq: main 1,2,3,4,5\n\
         error: {\"kind\":\"Declined\",\"message\":\"Declined(Reason: \\\"no funds\\\")\"}\n\
         keys can't be forged: INFO {\"level\":\"FATAL\",\"trace_id\":\"forged\"}\n\
         value kept whole: true\n\
         debug on: DEBUG noisy ran\n\
         cut: 8193 8193 2 true\n\
         sampled: 102\n\
         json lines: 5 true false true\n\
         with: acme {\"customer_id\":\"A-1\"} {\"level\":\"forged\"}\n\
         in what it calls: acme eu | its own over it: mine\n\
         back in the function: acme true | after it returns: true\n\
         a task's copy: j-1\n\
         a panic's record: it broke panic Panic Panics INFO before the panic (written); DEBUG off, but on the trail\n",
        "{stderr}"
    );
}
