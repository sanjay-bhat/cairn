//! What people and models write out of habit from C#, JavaScript, Python and Rust (C0130 and
//! the older codes that mean the same): each is one error, and what its fix writes is right.

use cairn_compiler::db::Database;
use cairn_compiler::diag::{apply_fix, Diagnostic};

fn check(src: &str) -> Vec<Diagnostic> {
    let mut db = Database::new();
    db.set_file("a.crn", src.to_string());
    db.diagnostics("a.crn").to_vec()
}

fn shown(ds: &[Diagnostic]) -> String {
    ds.iter()
        .map(|d| format!("{} {}\n", d.code, d.message))
        .collect()
}

/// Says what is wrong with one habit's answer, if anything is. `fixed` is what the fix
/// writes, or empty where the rewrite is left to a person.
fn wrong(code: &str, src: &str, fixed: &str) -> Option<String> {
    let ds = check(src);
    let [d] = ds.as_slice() else {
        return Some(format!("not one error:\n{}", shown(&ds)));
    };
    if d.code != code {
        return Some(format!("{} and not {code}: {}", d.code, d.message));
    }
    let after = d
        .fixes
        .first()
        .map(|f| apply_fix(src, f))
        .unwrap_or_default();
    if after != fixed {
        return Some(format!("the fix writes:\n{after}"));
    }
    if fixed.is_empty() {
        return None;
    }
    let left = check(&after);
    (!left.is_empty()).then(|| format!("fixed, it still has:\n{}", shown(&left)))
}

#[track_caller]
fn hold(table: &[(&str, &str, &str)]) {
    let bad: Vec<String> = table
        .iter()
        .filter_map(|(code, src, fixed)| {
            wrong(code, src, fixed).map(|why| format!("--- {src}\n{why}\n"))
        })
        .collect();
    assert!(bad.is_empty(), "{} wrong\n{}", bad.len(), bad.join("\n"));
}

const X: &str = "let x = 3;\n";

/// `rest` after a `let x = 3;`, in both columns.
fn with_x(table: &[(&'static str, &str, &str)]) -> Vec<(&'static str, String, String)> {
    table
        .iter()
        .map(|(code, src, fixed)| {
            let fixed = match fixed.is_empty() {
                true => String::new(),
                false => format!("{X}{fixed}"),
            };
            (*code, format!("{X}{src}"), fixed)
        })
        .collect()
}

#[track_caller]
fn hold_x(table: &[(&'static str, &str, &str)]) {
    let table = with_x(table);
    let table: Vec<_> = table
        .iter()
        .map(|(c, s, f)| (*c, s.as_str(), f.as_str()))
        .collect();
    hold(&table);
}

#[test]
fn conditional_expressions() {
    hold_x(&[
        (
            "C0130",
            "Console.Print(x > 2 ? \"a\" : \"b\");",
            "Console.Print(if (x > 2) \"a\" else \"b\");",
        ),
        (
            "C0130",
            "Console.Print((x > 2) ? 1 : -1);",
            "Console.Print(if (x > 2) 1 else -1);",
        ),
        (
            "C0130",
            "Console.Print(x > 2?-1:1);",
            "Console.Print(if (x > 2) -1 else 1);",
        ),
        (
            "C0130",
            "Console.Print(x > 2 ? (1) : (2));",
            "Console.Print(if (x > 2) (1) else (2));",
        ),
        (
            "C0130",
            "Console.Print(x > 2 && x < 9 ? [1] : []);",
            "Console.Print(if (x > 2 && x < 9) [1] else []);",
        ),
        // Two in one statement are one error, whose fix is both.
        (
            "C0130",
            "Console.Print(x > 2 ? \"a\" : x > 1 ? \"b\" : \"c\");",
            "Console.Print(if (x > 2) \"a\" else if (x > 1) \"b\" else \"c\");",
        ),
        (
            "C0130",
            "Console.Print($\"{x > 2 ? \"a\" : \"b\"}\");",
            "Console.Print($\"{if (x > 2) \"a\" else \"b\"}\");",
        ),
        // In a map a `:` is the map's own.
        (
            "C0130",
            "let m = [x > 2 ? \"a\" : \"b\": 1];\nConsole.Print(m.Count);",
            "let m = [if (x > 2) \"a\" else \"b\": 1];\nConsole.Print(m.Count);",
        ),
        (
            "C0130",
            "void Go() { }\nvoid Stop() { }\nlet ok = x > 2;\nok ? Go() : Stop();",
            "void Go() { }\nvoid Stop() { }\nlet ok = x > 2;\nif (ok) Go() else Stop();",
        ),
    ]);
}

#[test]
fn operators() {
    hold_x(&[
        (
            "C0130",
            "if (x > 1 and x < 9 and x != 5) { Console.Print(x); }",
            "if (x > 1 && x < 9 && x != 5) { Console.Print(x); }",
        ),
        (
            "C0130",
            "if (x > 1 or x < 9) { Console.Print(x); }",
            "if (x > 1 || x < 9) { Console.Print(x); }",
        ),
        (
            "C0130",
            "let ok = x > 2;\nif (not ok) { Console.Print(x); }",
            "let ok = x > 2;\nif (!ok) { Console.Print(x); }",
        ),
        (
            "C0130",
            "if (not x > 2) { Console.Print(x); }",
            "if (!(x > 2)) { Console.Print(x); }",
        ),
        (
            "C0130",
            "if (not (x > 2)) { Console.Print(x); }",
            "if (!(x > 2)) { Console.Print(x); }",
        ),
        (
            "C0130",
            "if (x === 3) { Console.Print(x); }",
            "if (x == 3) { Console.Print(x); }",
        ),
        (
            "C0130",
            "if (x !== 3) { Console.Print(x); }",
            "if (x != 3) { Console.Print(x); }",
        ),
        // Between two numbers there is nothing to offer.
        ("C0130", "Console.Print(x & 1);", ""),
        ("C0130", "Console.Print(x ^ 1);", ""),
        ("C0130", "Console.Print(1 << x);", ""),
        ("C0130", "Console.Print(x >> 1);", ""),
        ("C0130", "Console.Print(x >>> 1);", ""),
        ("C0130", "Console.Print(~x);", ""),
        ("C0130", "var n = 1;\nn |= 4;\nConsole.Print(n + x);", ""),
        ("C0130", "var n = 1;\nn <<= 2;\nConsole.Print(n + x);", ""),
        // Between two `bool`s there is.
        (
            "C0101",
            "if (x > 1 & x < 9) { Console.Print(x); }",
            "if (x > 1 && x < 9) { Console.Print(x); }",
        ),
        (
            "C0101",
            "if (x > 1 | x < 9) { Console.Print(x); }",
            "if (x > 1 || x < 9) { Console.Print(x); }",
        ),
        ("C0130", "Console.Print(x ** 2);", "Console.Print(x * x);"),
        (
            "C0130",
            "let xs = [1, 2];\nif (x in xs) { Console.Print(x); }",
            "let xs = [1, 2];\nif (xs.Contains(x)) { Console.Print(x); }",
        ),
        (
            "C0130",
            "let xs = [1, 2];\nif (x not in xs) { Console.Print(x); }",
            "let xs = [1, 2];\nif (!xs.Contains(x)) { Console.Print(x); }",
        ),
        (
            "C0117",
            "let d = x as double;\nConsole.Print(d);",
            "let d = double(x);\nConsole.Print(d);",
        ),
        (
            "C0130",
            "let o: int? = Some(x);\nif (o is not null) { Console.Print(1); }",
            "let o: int? = Some(x);\nif (o is Some(_)) { Console.Print(1); }",
        ),
        ("C0130", "Console.Print([1, 2][^1] + x);", ""),
        (
            "C0130",
            "void F(int n) { Console.Print(n); }\nF(&x);",
            "void F(int n) { Console.Print(n); }\nF(x);",
        ),
        ("C0130", "let ys = [...[1, 2], x];\nConsole.Print(ys);", ""),
        (
            "C0130",
            "var i = x;\n++i;\nConsole.Print(i);",
            "var i = x;\ni++;\nConsole.Print(i);",
        ),
    ]);
}

#[test]
fn locals() {
    hold(&[
        (
            "C0130",
            "const x = 3;\nConsole.Print(x);",
            "let x = 3;\nConsole.Print(x);",
        ),
        (
            "C0130",
            "const int X = 3;\nConsole.Print(X);",
            "let X: int = 3;\nConsole.Print(X);",
        ),
        (
            "C0130",
            "final x = 3;\nConsole.Print(x);",
            "let x = 3;\nConsole.Print(x);",
        ),
        (
            "C0130",
            "let mut x = 3;\nx += 1;\nConsole.Print(x);",
            "var x = 3;\nx += 1;\nConsole.Print(x);",
        ),
        (
            "C0130",
            "int x = 3;\nx += 1;\nConsole.Print(x);",
            "var x: int = 3;\nx += 1;\nConsole.Print(x);",
        ),
        (
            "C0130",
            "List<int> xs = [];\nxs.Add(1);\nConsole.Print(xs);",
            "var xs: List<int> = [];\nxs.Add(1);\nConsole.Print(xs);",
        ),
        (
            "C0130",
            "string? s = None;\nConsole.Print(s ?? \"\");",
            "var s: string? = None;\nConsole.Print(s ?? \"\");",
        ),
        (
            "C0130",
            "int[] xs = [1, 2];\nConsole.Print(xs);",
            "var xs: List<int> = [1, 2];\nConsole.Print(xs);",
        ),
        (
            "C0130",
            "boolean ok = true;\nConsole.Print(ok);",
            "var ok: bool = true;\nConsole.Print(ok);",
        ),
        (
            "C0130",
            "int a = 1, b = 2;\nConsole.Print(a + b);",
            "var a: int = 1; var b: int = 2;\nConsole.Print(a + b);",
        ),
        (
            "C0130",
            "let a = 1, b = 2;\nConsole.Print(a + b);",
            "let a = 1; let b = 2;\nConsole.Print(a + b);",
        ),
        (
            "C0130",
            "let int x = 3;\nConsole.Print(x);",
            "let x: int = 3;\nConsole.Print(x);",
        ),
        (
            "C0130",
            "x := 3;\nConsole.Print(x);",
            "var x = 3;\nConsole.Print(x);",
        ),
        (
            "C0130",
            "x: int = 3;\nConsole.Print(x);",
            "var x: int = 3;\nConsole.Print(x);",
        ),
        (
            "C0202",
            "x = 3;\nConsole.Print(x);",
            "var x = 3;\nConsole.Print(x);",
        ),
        (
            "C0130",
            "record P(int X);\nlet p = P(1);\nconst { X } = p;\nConsole.Print(X);",
            "",
        ),
        (
            "C0112",
            "let xs: List<int> = new();\nConsole.Print(xs.Count);",
            "let xs: List<int> = List<int>();\nConsole.Print(xs.Count);",
        ),
    ]);
}

#[test]
fn statements() {
    hold_x(&[
        (
            "C0130",
            "void F(int n) {\n    if (n < 0) throw new Exception(\"bad\");\n    Console.Print(n);\n}\nF(x);",
            "void F(int n) {\n    if (n < 0) panic(\"bad\");\n    Console.Print(n);\n}\nF(x);",
        ),
        // Nothing returned, and nothing said of it: what follows a `throw` never runs.
        (
            "C0130",
            "int F(int n) {\n    if (n > 0) { return n; }\n    throw new ArgumentException(nameof(n));\n}\nConsole.Print(F(x));",
            "",
        ),
        (
            "C0130",
            "try {\n    Console.Print(x);\n} catch (Exception e) {\n    Console.Print(e.Message);\n} finally {\n    Close();\n}\nConsole.Print(4);",
            "",
        ),
        (
            "C0130",
            "switch (x) {\n    case 1: Console.Print(\"a\"); break;\n    default: Console.Print(\"b\"); break;\n}",
            "match x {\n    1 => { Console.Print(\"a\"); }\n    _ => { Console.Print(\"b\"); }\n}",
        ),
        // With no `default`, C# goes on.
        (
            "C0130",
            "switch (x) {\n    case 1:\n        Console.Print(\"a\");\n        break;\n    case 2:\n        Console.Print(\"b\");\n        break;\n}",
            "match x {\n    1 => {\n        Console.Print(\"a\");\n    }\n    2 => {\n        Console.Print(\"b\");\n    }\n    _ => {}\n}",
        ),
        (
            "C0130",
            "string F(int n) {\n    switch (n) {\n        case 1: return \"a\";\n        default: return \"b\";\n    }\n}\nConsole.Print(F(x));",
            "string F(int n) {\n    match n {\n        1 => { return \"a\"; }\n        _ => { return \"b\"; }\n    }\n}\nConsole.Print(F(x));",
        ),
        // One case falls into the next, which no arm does.
        (
            "C0130",
            "switch (x) {\n    case 1:\n    case 2: Console.Print(\"a\"); break;\n    default: Console.Print(\"b\"); break;\n}",
            "",
        ),
        (
            "C0130",
            "let s = x switch { 1 => \"a\", _ => \"b\" };\nConsole.Print(s);",
            "let s = match x { 1 => \"a\", _ => \"b\" };\nConsole.Print(s);",
        ),
        (
            "C0130",
            "let s = match x { 1 | 2 => \"a\", _ => \"b\" };\nConsole.Print(s);",
            "",
        ),
        (
            "C0130",
            "var n = x;\ndo { n -= 1; } while (n > 0);\nConsole.Print(n);",
            "var n = x;\nwhile (true) { n -= 1; if (!(n > 0)) { break; } }\nConsole.Print(n);",
        ),
        (
            "C0130",
            "var n = x;\ndo {\n    n -= 1;\n} while (n > 0);\nConsole.Print(n);",
            "var n = x;\nwhile (true) {\n    n -= 1;\n    if (!(n > 0)) { break; }\n}\nConsole.Print(n);",
        ),
        (
            "C0130",
            "var n = x;\nloop { n -= 1; if (n < 0) { break; } }\nConsole.Print(n);",
            "var n = x;\nwhile (true) { n -= 1; if (n < 0) { break; } }\nConsole.Print(n);",
        ),
        (
            "C0130",
            "if (x == 1) { Console.Print(1); } elif (x == 2) { Console.Print(2); }",
            "if (x == 1) { Console.Print(1); } else if (x == 2) { Console.Print(2); }",
        ),
        (
            "C0130",
            "if x > 2 { Console.Print(x); }",
            "if (x > 2) { Console.Print(x); }",
        ),
        (
            "C0130",
            "let o: int? = Some(x);\nif let Some(v) = o { Console.Print(v); }",
            "let o: int? = Some(x);\nif (o is Some(v)) { Console.Print(v); }",
        ),
        (
            "C0130",
            "if x > 2:\n    print(x)\nelif x > 1:\n    print(1)\nelse:\n    print(2)\nConsole.Print(x);",
            "",
        ),
    ]);
}

#[test]
fn loops() {
    const XS: &str = "let xs = [1, 2];\n";
    let good = format!("{XS}foreach (x in xs) {{ Console.Print(x); }}");
    let rows: Vec<String> = [
        "for (let x of xs)",
        "for (const x of xs)",
        "for (x in xs)",
        "for (x of xs)",
        "for x in xs",
        "for (int x : xs)",
        "foreach (var x in xs)",
        "foreach (int x in xs)",
        "foreach (var x of xs)",
        "foreach (x of xs)",
        "for (let x in xs)",
    ]
    .iter()
    .map(|head| format!("{XS}{head} {{ Console.Print(x); }}"))
    .collect();
    for src in &rows {
        let code = match src.contains("foreach (var x in") {
            true => "C0114",
            false => "C0130",
        };
        hold(&[(code, src, &good)]);
    }
    hold(&[
        (
            "C0130",
            "for (const i = 0; i < 3; i++) { Console.Print(i); }",
            "for (var i = 0; i < 3; i++) { Console.Print(i); }",
        ),
        (
            "C0210",
            "for (let i = 0; i < 3; i++) { Console.Print(i); }",
            "for (var i = 0; i < 3; i++) { Console.Print(i); }",
        ),
        (
            "C0130",
            "for (int i = 0; i < 3; i++) { Console.Print(i); }",
            "for (var i: int = 0; i < 3; i++) { Console.Print(i); }",
        ),
        (
            "C0130",
            "for i in range(3):\n    print(i)\nConsole.Print(1);",
            "",
        ),
    ]);
}

#[test]
fn functions() {
    hold(&[
        (
            "C0130",
            "function f(a) { return a + 1; }\nConsole.Print(f(1));",
            "",
        ),
        (
            "C0130",
            "function f(a: number, b: string): string { return b; }\nConsole.Print(f(1, \"b\"));",
            "string f(double a, string b) { return b; }\nConsole.Print(f(1, \"b\"));",
        ),
        (
            "C0130",
            "fn f(a: i32) -> i32 { a + 1 }\nConsole.Print(f(1));",
            "int f(int a) { return a + 1; }\nConsole.Print(f(1));",
        ),
        (
            "C0130",
            "function f() { Console.Print(1); }\nf();",
            "void f() { Console.Print(1); }\nf();",
        ),
        (
            "C0130",
            "def f(a, b):\n    c = a + b\n    return c\nConsole.Print(1);",
            "",
        ),
        (
            "C0130",
            "int F(a: int) { return a; }\nConsole.Print(F(1));",
            "int F(int a) { return a; }\nConsole.Print(F(1));",
        ),
        ("C0130", "int F(a) { return a; }\nConsole.Print(F(1));", ""),
        (
            "C0130",
            "func add(a int, b int) int { return a + b; }\nConsole.Print(add(1, 2));",
            "int add(int a, int b) { return a + b; }\nConsole.Print(add(1, 2));",
        ),
        (
            "C0130",
            "function f(a: string | undefined): string | null { return a; }\nConsole.Print(f(None) ?? \"\");",
            "string? f(string? a) { return a; }\nConsole.Print(f(None) ?? \"\");",
        ),
        (
            "C0130",
            "void Inc(ref int x) { Console.Print(x); }\nInc(1);",
            "void Inc(int x) { Console.Print(x); }\nInc(1);",
        ),
        (
            "C0130",
            "let f = (int a) -> a + 1;\nConsole.Print(f(1));",
            "let f = (int a) => a + 1;\nConsole.Print(f(1));",
        ),
        (
            "C0130",
            "let ys = [1, 2].Select(function (x) { return x + 1; });\nConsole.Print(ys);",
            "let ys = [1, 2].Select((x) => { return x + 1; });\nConsole.Print(ys);",
        ),
        (
            "C0130",
            "let ys = [1, 2].Select(|x| x + 1);\nConsole.Print(ys);",
            "let ys = [1, 2].Select(x => x + 1);\nConsole.Print(ys);",
        ),
        (
            "C0130",
            "let ys = [1, 2].Select(lambda x: x + 1);\nConsole.Print(ys);",
            "let ys = [1, 2].Select(x => x + 1);\nConsole.Print(ys);",
        ),
        (
            "C0130",
            "async Task<int> F() { return 1; }\nConsole.Print(await F());",
            "async int F() { return 1; }\nConsole.Print(await F());",
        ),
        (
            "C0130",
            "async Task F() { Console.Print(1); }\nawait F();",
            "async void F() { Console.Print(1); }\nawait F();",
        ),
    ]);
}

#[test]
fn types() {
    hold(&[
        (
            "C0130",
            "struct P { int X; string Name; }\nConsole.Print(P(1, \"a\").Name);",
            "record P(int X, string Name);\nConsole.Print(P(1, \"a\").Name);",
        ),
        (
            "C0130",
            "struct P { x: i32, name: String }\nConsole.Print(P(1, \"a\").name);",
            "record P(int x, string name);\nConsole.Print(P(1, \"a\").name);",
        ),
        (
            "C0130",
            "record P { int X; }\nConsole.Print(P(1).X);",
            "record P(int X);\nConsole.Print(P(1).X);",
        ),
        (
            "C0130",
            "interface P { x: number; name?: string; }\nConsole.Print(P(1.0, None).x);",
            "record P(double x, string? name = None);\nConsole.Print(P(1.0, None).x);",
        ),
        (
            "C0130",
            "type P = { x: number };\nConsole.Print(P(1.0).x);",
            "record P(double x);\nConsole.Print(P(1.0).x);",
        ),
        (
            "C0130",
            "type Id = string;\nstring F(Id id) => id;\nConsole.Print(F(\"a\"));",
            "",
        ),
        (
            "C0130",
            "enum Color { Red = 1, Green = 2 }\nConsole.Print(Color.Red);",
            "enum Color { Red, Green }\nConsole.Print(Color.Red);",
        ),
        (
            "C0130",
            "class P { public int X { get; set; } }\nConsole.Print(P().X);",
            "class P { public int X = 0; }\nConsole.Print(P().X);",
        ),
        (
            "C0130",
            "class P { int n = 1; public int N { get { return n; } } }\nConsole.Print(P().N);",
            "class P { int n = 1; public int N => n; }\nConsole.Print(P().N);",
        ),
        (
            "C0130",
            "class P { int n = 1; get size(): number { return 1.0; } }\nConsole.Print(P().size);",
            "class P { int n = 1; double size => 1.0; }\nConsole.Print(P().size);",
        ),
        (
            "C0130",
            "class P { };\nConsole.Print(1);",
            "class P { }\nConsole.Print(1);",
        ),
        (
            "C0130",
            "let xs: int[] = [1, 2];\nConsole.Print(xs);",
            "let xs: List<int> = [1, 2];\nConsole.Print(xs);",
        ),
        (
            "C0130",
            "class Program {\n    static void Main(string[] args) {\n        Console.Print(1);\n    }\n}\n",
            "Console.Print(1);\n",
        ),
        (
            "C0130",
            "class A { }\nclass B extends A { }\nConsole.Print(1);",
            "",
        ),
        (
            "C0130",
            "class A { int x; A(int a) : base(a) { this.x = a; } }\nConsole.Print(1);",
            "",
        ),
        (
            "C0130",
            "interface A { area(): number; }\nConsole.Print(1);",
            "interface A { double area(); }\nConsole.Print(1);",
        ),
        (
            "C0201",
            "let m: Dictionary<string, int> = [:];\nConsole.Print(m.Count);",
            "let m: Map<string, int> = [:];\nConsole.Print(m.Count);",
        ),
        (
            "C0112",
            "var m = new Dictionary<string, int> { [\"a\"] = 1, [\"b\"] = 2 };\nConsole.Print(m.Count);",
            "var m = [\"a\": 1, \"b\": 2];\nConsole.Print(m.Count);",
        ),
        (
            "C0112",
            "var m = new Dictionary<string, int> { { \"a\", 1 } };\nConsole.Print(m.Count);",
            "var m = [\"a\": 1];\nConsole.Print(m.Count);",
        ),
        // A type of the program's own keeps its name.
        (
            "C0112",
            "class Stack { }\nclass Array<T> { }\nlet s = new Stack();\nConsole.Print(1);",
            "class Stack { }\nclass Array<T> { }\nlet s = Stack();\nConsole.Print(1);",
        ),
        // A string's braces are read by a parser of their own, which knows them too.
        (
            "C0112",
            "class Stack { public int N => 1; }\nConsole.Print($\"{new Stack().N}\");",
            "class Stack { public int N => 1; }\nConsole.Print($\"{Stack().N}\");",
        ),
        (
            "C0112",
            "class Array<T> { }\nlet s = new Array<int>();\nConsole.Print(1);",
            "class Array<T> { }\nlet s = Array<int>();\nConsole.Print(1);",
        ),
        (
            "C0112",
            "let m = new Dictionary<string, int>();\nConsole.Print(m.Count);",
            "let m = Map<string, int>();\nConsole.Print(m.Count);",
        ),
        (
            "C0112",
            "let xs = new List<int> { 1, 2 };\nConsole.Print(xs);",
            "let xs = [1, 2];\nConsole.Print(xs);",
        ),
        (
            "C0112",
            "let xs = new int[] { 1, 2 };\nConsole.Print(xs);",
            "let xs = [1, 2];\nConsole.Print(xs);",
        ),
        (
            "C0112",
            "record P(int X);\nlet p = new P { X = 1 };\nConsole.Print(p.X);",
            "record P(int X);\nlet p = P(X: 1);\nConsole.Print(p.X);",
        ),
    ]);
}

#[test]
fn imports() {
    hold(&[
        (
            "C0130",
            "import { readFile } from \"node:fs\";\nConsole.Print(readFile(\"a\"));",
            "",
        ),
        (
            "C0130",
            "import * as fs from \"node:fs\";\nConsole.Print(fs.readFile(\"a\"));",
            "",
        ),
        ("C0130", "from math import sqrt\nConsole.Print(sqrt(4));", ""),
        ("C0130", "import numpy as np\nConsole.Print(np.zeros(4));", ""),
        ("C0130", "use std::collections::HashMap;\nConsole.Print(1);", ""),
        (
            "C0130",
            "record P(int X);\nimpl P {\n    fn len(&self) -> i32 { self.X }\n}\nConsole.Print(P(1).X);",
            "",
        ),
        (
            "C0130",
            "enum E { A, B }\nConsole.Print(E::A);",
            "enum E { A, B }\nConsole.Print(E.A);",
        ),
        (
            "C0130",
            "class Dog:\n    def __init__(self, name):\n        self.name = name\n\nConsole.Print(Dog(\"a\"));",
            "",
        ),
        (
            "C0130",
            "public const int Max = 3;\nConsole.Print(Max);",
            "public let Max: int = 3;\nConsole.Print(Max);",
        ),
        ("C0130", "#include <stdio.h>\nConsole.Print(1);", ""),
        (
            "C0130",
            "let fs = require(\"node:fs\");\nConsole.Print(fs.x);",
            "",
        ),
        (
            "C0130",
            "import Std.Time;\nConsole.Print(Duration.Seconds(1));",
            "using Std.Time;\nConsole.Print(Duration.Seconds(1));",
        ),
    ]);
}

#[test]
fn values_and_calls() {
    hold_x(&[
        (
            "C0130",
            "Console.Print(`n is ${x}`);",
            "Console.Print($\"n is {x}\");",
        ),
        (
            "C0130",
            "Console.Print(`plain`);",
            "Console.Print(\"plain\");",
        ),
        (
            "C0130",
            "Console.Print(`a \"b\" {c} ${x + 1}`);",
            "Console.Print($\"a \\\"b\\\" {{c}} {x + 1}\");",
        ),
        (
            "C0130",
            "Console.Print(f\"n is {x}\");",
            "Console.Print($\"n is {x}\");",
        ),
        (
            "C0113",
            "let o: int? = undefined;\nConsole.Print(o ?? x);",
            "let o: int? = None;\nConsole.Print(o ?? x);",
        ),
        (
            "C0113",
            "let o: int? = nil;\nConsole.Print(o ?? x);",
            "let o: int? = None;\nConsole.Print(o ?? x);",
        ),
        (
            "C0130",
            "Console.Print(@\"c:\\temp \"\"q\"\"\");",
            "Console.Print(\"c:\\\\temp \\\"q\\\"\");",
        ),
        (
            "C0130",
            "if (int.TryParse(\"3\", out var n)) { Console.Print(n + x); }",
            "if (int.Parse(\"3\") is Some(n)) { Console.Print(n + x); }",
        ),
        (
            "C0130",
            "let xs = [1, x];\nConsole.Print([y * 2 for y in xs if y > 1]);",
            "let xs = [1, x];\nConsole.Print(xs.Where(y => y > 1).Select(y => y * 2));",
        ),
        ("C0130", "Console.Print(True);", "Console.Print(true);"),
        ("C0203", "Console.WriteLine(x);", "Console.Print(x);"),
        ("C0130", "console.log(x);", "Console.Print(x);"),
        ("C0130", "print(x);", "Console.Print(x);"),
        (
            "C0130",
            "print(\"x is\", x);",
            "Console.Print($\"x is {x}\");",
        ),
        (
            "C0130",
            "println!(\"x is {}\", x);",
            "Console.Print($\"x is {x}\");",
        ),
        ("C0130", "System.out.println(x);", "Console.Print(x);"),
        ("C0130", "Console.Print(len([x]));", ""),
        (
            "C0130",
            "record P(int X, int Y);\nConsole.Print(P(X = 1, Y=x).X);",
            "record P(int X, int Y);\nConsole.Print(P(X: 1, Y: x).X);",
        ),
        ("C0130", "Console.Print(typeof x);", ""),
        ("C0130", "let p = { a: x, b: 2 };\nConsole.Print(p);", ""),
        (
            "C0130",
            "let v = vec![x, 2];\nConsole.Print(v);",
            "let v = [x, 2];\nConsole.Print(v);",
        ),
        (
            "C0203",
            "Console.Print([x].map(y => y + 1));",
            "Console.Print([x].Select(y => y + 1));",
        ),
        (
            "C0203",
            "Console.Print([x].length);",
            "Console.Print([x].Count);",
        ),
        (
            "C0203",
            "Console.Print([x].Where(y => y > 1).ToList());",
            "Console.Print([x].Where(y => y > 1));",
        ),
        (
            "C0130",
            "# a comment\nConsole.Print(x);",
            "// a comment\nConsole.Print(x);",
        ),
    ]);
}

/// Every one of these words is an ordinary name, and every one of these shapes is Cairn's.
/// What a type or a field says that Cairn's can't, and what is written in its place.
#[test]
fn what_may_be_absent_and_unions() {
    hold(&[
        (
            "C0130",
            "record U(string Name, nick?: string);\nConsole.Print(U(\"a\"));",
            "record U(string Name, string? nick = None);\nConsole.Print(U(\"a\"));",
        ),
        (
            "C0130",
            "interface U { name: string; nick?: string; }\nConsole.Print(U(\"a\"));",
            "record U(string name, string? nick = None);\nConsole.Print(U(\"a\"));",
        ),
        (
            "C0130",
            "function f(a: int, b?: int): int { return b ?? a; }\nConsole.Print(f(1));",
            "int f(int a, int? b = None) { return b ?? a; }\nConsole.Print(f(1));",
        ),
        (
            "C0130",
            "class C { nick?: string; }\nConsole.Print(C().nick);",
            "class C { string? nick = None; }\nConsole.Print(C().nick);",
        ),
        (
            "C0130",
            "type Shape = { kind: \"circle\", r: number } | { kind: \"no-shape\" };\nConsole.Print(Shape.Circle(1.0));",
            "enum Shape { Circle(double r), NoShape }\nConsole.Print(Shape.Circle(1.0));",
        ),
        (
            "C0130",
            "type Shape =\n  | { kind: \"circle\"; r: number; of?: string }\n  | { r: number; kind: \"square\" }\nConsole.Print(Shape.Square(1.0));",
            "enum Shape { Circle(double r, string? of = None), Square(double r) }\nConsole.Print(Shape.Square(1.0));",
        ),
        (
            "C0130",
            "type Color = \"red\" | \"green\";\nConsole.Print(Color.Red);",
            "enum Color { Red, Green }\nConsole.Print(Color.Red);",
        ),
        // One value isn't a type, and neither is some of several.
        ("C0130", "type A = { kind: \"circle\", r: number };", ""),
        (
            "C0130",
            "type A = { kind: \"circle\", r: string | number } | { kind: \"b\" };",
            "",
        ),
        ("C0130", "type A = \"red\" | { a: number };", ""),
        ("C0130", "type A = { a: number } | { b: number };", ""),
        (
            "C0130",
            "any x = 3;\nConsole.Print(x);",
            "var x = 3;\nConsole.Print(x);",
        ),
    ]);
}

/// What a `Result` holds is put in its case, as an option's is in `Some`; and the time.
#[test]
fn results_and_the_clock() {
    hold(&[
        (
            "C0204",
            "Result<int, string> Half(int n) { return n / 2; }\nConsole.Print(Half(4) is Ok(2));",
            "Result<int, string> Half(int n) { return Ok(n / 2); }\nConsole.Print(Half(4) is Ok(2));",
        ),
        (
            "C0204",
            "enum E { Bad }\nResult<int, E> Half(int n) => E.Bad;\nConsole.Print(Half(4) is Ok(2));",
            "enum E { Bad }\nResult<int, E> Half(int n) => Err(E.Bad);\nConsole.Print(Half(4) is Ok(2));",
        ),
        (
            "C0204",
            "Result<double, string> One() => 1;\nConsole.Print(One() is Ok(1.0));",
            "Result<double, string> One() => Ok(1);\nConsole.Print(One() is Ok(1.0));",
        ),
        (
            "C0202",
            "uses Clock;\nlet at = Date.now();\nConsole.Print(at > 0L);",
            "using Std.Time;\nuses Clock;\nlet at = Time.Now().UnixMilliseconds;\nConsole.Print(at > 0L);",
        ),
        (
            "C0202",
            "using Std.Time;\nuses Clock;\nConsole.Print(DateTime.UtcNow);",
            "using Std.Time;\nuses Clock;\nConsole.Print(Time.Now());",
        ),
        (
            "C0202",
            "using Std.Time;\nuses Clock;\nConsole.Print(Date());",
            "using Std.Time;\nuses Clock;\nConsole.Print(Time.Now());",
        ),
    ]);
}

/// Words one habit's notes and labels have to have.
#[test]
fn what_is_said() {
    let table: &[(&str, &[&str])] = &[
        (
            "record U(string Name, string? Nick);\nConsole.Print(U(\"a\"));",
            &["`string? Nick = None`", "where `U` is declared"],
        ),
        (
            "record U(string Name, int Age);\nConsole.Print(U(\"a\"));",
            &["missing Age"],
        ),
        (
            "void F(any x) { }",
            &["<T>(T value)", "`enum`", "`JsValue`"],
        ),
        (
            "let x: object = 3;",
            &["<T>(T value)", "`enum`", "`JsValue`"],
        ),
        (
            "void F(DateTime at) { }",
            &["`Instant`", "`using Std.Time;`"],
        ),
        (
            "Console.Print(DateTime.Now);",
            &["`using Std.Time;`", "`Time.Now()`", "`uses Clock`"],
        ),
        (
            "let at = Date(\"2024-01-01\");",
            &["Instant.Parse", "`uses Clock`"],
        ),
        (
            "import { readFileSync } from \"node:fs\";",
            &[
                "`(await Fs.ReadText(\"data/a.txt\"))?`",
                "`using Std.Fs;`",
                "Fs.Read(./data)",
            ],
        ),
        (
            "let fs = require(\"fs\");",
            &["Fs.ReadText", "`uses Fs.Read;`"],
        ),
        (
            "let t = readFileSync(\"a.txt\", \"utf8\");",
            &["Fs.ReadText"],
        ),
        ("let t = File.ReadAllText(\"a.txt\");", &["Fs.ReadText"]),
        ("let t = open(\"a.txt\").read();", &["Fs.ReadText"]),
        ("let p = Path.Combine(\"a\", \"b\");", &["{folder}/{name}"]),
        (
            "import { cpus } from \"node:os\";",
            &[
                "cores = () => cpus().length",
                "uses Ffi",
                "--module host=./host.mjs --grant Ffi",
            ],
        ),
        (
            "let a = process.argv.slice(2);",
            &["`args`", "follows `--`"],
        ),
        ("let a = sys.argv;", &["`args`", "Env.Get"]),
        ("let a = Environment.GetCommandLineArgs();", &["`args`"]),
        ("let a = input();", &["Console.ReadLine", "--grant Stdin"]),
        ("let a = Console.ReadKey();", &["Console.ReadLine"]),
        ("let a = Console.In.ReadToEnd();", &["Console.ReadAll"]),
        (
            "import { createInterface } from \"node:readline\";",
            &["Console.ReadLine"],
        ),
        (
            "import { a } from \"./js/b.js\";",
            &["module: \"b\"", "--module b=./js/b.js"],
        ),
        ("import c from \"c-d\";", &["{ npm = \"c-d\", version"]),
    ];
    for (src, words) in table {
        let ds = check(src);
        let [d] = ds.as_slice() else {
            panic!("{src}\nnot one error:\n{}", shown(&ds));
        };
        let said = format!("{d:?}").replace("\\\"", "\"");
        for w in *words {
            assert!(said.contains(w), "{src}\nsays nothing of {w}: {said}");
        }
    }
    // A name of the program's own is its own.
    for src in [
        "record Date(int X) { public static int now() => 1; }\nConsole.Print(Date.now());",
        "record any(int X);\nvoid F(any x) { }\nF(any(1));",
    ] {
        assert_eq!(shown(&check(src)), "", "{src}");
    }
}

#[test]
fn what_is_valid_stays_valid() {
    for src in [
        "let function = 1;\nlet import = 2;\nlet of = 3;\nConsole.Print(function + import + of);",
        "let and = 1;\nlet or = and + 1;\nlet not = or - and;\nConsole.Print(not);",
        "int not(int x) => x;\nConsole.Print(not(3) + not(-3));",
        "int switch(int x) => x;\nint f(int x) => x;\nConsole.Print(switch(3) + f(1));",
        "bool print(string s) => s == \"\";\nConsole.Print(print(\"a\"));",
        "record function(int X);\nfunction F(int a) => function(a);\nConsole.Print(F(1).X);",
        "record type(int X);\nlet t: type = type(1);\nConsole.Print(t.X);",
        "record struct(int X);\nstruct Make(int a) => struct(a);\nConsole.Print(Make(1).X);",
        "record readonly(int X);\nclass A { public readonly X = readonly(1); readonly Get() => X; }\nConsole.Print(A().Get().X);",
        "var try = 1;\ntry = 2;\nvar do = try;\ndo += 1;\nlet loop = do;\nConsole.Print(loop);",
        "let val = 1;\nlet final = val;\nlet from = final;\nlet use = from;\nConsole.Print(use);",
        "void elif(bool x) { }\nif (true) { }\nelif(true);",
        "record import(int X);\nrecord from(int X);\nimport F(int a) => import(a);\nfrom G(int a) => from(a);\nConsole.Print(F(1).X + G(2).X);",
        "void and(int x) { }\nvoid or(int x) { }\nif (true) { }\nand(1);\nif (true) { }\nor(1);",
        "void switch(int x) { Console.Print(x); }\nswitch(1);\n{ Console.Print(2); }",
        "int? F(int? x) { let y = x?; return Some(y - 1); }\nConsole.Print(F(Some(1)) ?? 0);",
        "int? F(int? x) => Some(x? - 1);\nConsole.Print(F(Some(1)) ?? 0);",
        "int? F(List<int>? x) => Some(x?[0]);\nConsole.Print(F(Some([1])) ?? 0);",
        "Map<int, int>? F(int? x) => Some([x?: 1, 2: 3]);\nConsole.Print(F(Some(1)) is Some(_));",
        "Map<int, int>? F(int? x) => Some([x? - 1: 1]);\nConsole.Print(F(Some(1)) is Some(_));",
        "int G(int a, int b) => a - b;\nint? F(int? x) => Some(G(b: x?, a: 3));\nConsole.Print(F(Some(1)) ?? 0);",
        "for (var i: int = 0; i < 3; i++) { Console.Print(i); }",
        "let xs: List<List<int>> = [[1]];\nlet ok = xs.Count > 0 && xs[0].Count >= 1;\nConsole.Print(ok);",
        "let f = (int a) => a;\nlet g = () => 1;\nConsole.Print(f(1) + g());",
        "Console.Print(3 - -1);\nlet xs = [1];\nConsole.Print(xs[0..].Count);",
        "async int One() => 1;\nasync Task<int> Later() => One();\nConsole.Print(await (await Later()));",
        "record get(int X);\nclass A { get size() { return get(1); } int set(int x) => x; }\nConsole.Print(A().size().X + A().set(1));",
        "record ref(int X);\nint F(ref x, ref y) => x.X + y.X;\nConsole.Print(F(ref(1), ref(2)));",
        "int lock(int x) => x;\nlet out = lock(1);\nlet get = out;\nConsole.Print(get);",
        "let m = [\"a\": 1];\nlet s = { let x = 1; x };\nConsole.Print(m.Count + s);",
        "enum E { case, default }\nlet e = E.case;\nConsole.Print(match e { case => 1, default => 2 });",
    ] {
        let ds = check(src);
        assert!(ds.is_empty(), "{src}\n{}", shown(&ds));
    }
}

/// Looking ahead is capped, so a file of nothing but the openings of habits is read in one
/// go. Each takes milliseconds; the limit is what a slow machine never needs.
#[test]
fn a_long_file_of_habits_is_read_quickly() {
    let started = std::time::Instant::now();
    for piece in [
        "x ? (",
        "x ? ",
        "function f(",
        "switch (x) { case 1: ",
        "for (let x of ",
        "`${",
        "# a\n",
        "struct P { ",
        "x switch { ",
        "a & ",
        "async Task<int> F() { return await F(); }\n",
        "const ",
        "do { ",
        "try { ",
        "|x| ",
        "new P { X = ",
        "{ a: ",
        "readonly ",
        "import a, ",
        "int[",
        "not ",
        "if x: ",
        "int a = 1, ",
        "|",
        "&",
        "f\"",
        "elif (",
        "case ",
        "...",
    ] {
        check(&piece.repeat(20_000 / piece.len()));
    }
    let took = started.elapsed();
    assert!(took.as_secs() < 60, "took {took:?}");
}
