//! What `cairn fix` applies without asking has to be right wherever it lands. Each habit whose
//! fix is certain is put in several places (a value, an argument, negated, a statement, in a
//! lambda, in a function), its certain fixes are applied as `cairn fix` applies them, and two
//! things are held:
//!
//! - no error is there afterwards that wasn't before, so a fix never breaks a program;
//! - where nothing is left to say, the program prints what the other language would.
//!
//! The `GUESSED_` tables are of what can't hold the second, or can't be told from what can't:
//! their fixes stay guesses, and a list that changes says which way.

use cairn_compiler::codegen;
use cairn_compiler::db::Database;
use cairn_compiler::diag::{apply_fix, Diagnostic, Edit, Fix};
use std::process::Command;

fn check(src: &str) -> Vec<Diagnostic> {
    let mut db = Database::new();
    db.set_file("a.crn", src.to_string());
    db.diagnostics("a.crn").to_vec()
}

fn errors(ds: &[Diagnostic]) -> Vec<String> {
    ds.iter()
        .filter(|d| d.is_error())
        .map(|d| format!("{} {}", d.code, d.message))
        .collect()
}

/// `src` with every certain fix applied, round after round, as `cairn fix` does.
fn fixed(src: &str) -> String {
    let mut text = src.to_string();
    for _ in 0..20 {
        let mut edits: Vec<Edit> = Vec::new();
        for d in check(&text) {
            let Some(fix) = d.fixes.iter().find(|f| f.certain) else {
                continue;
            };
            let overlaps = fix.edits.iter().any(|e| {
                edits.iter().any(|f| {
                    e.span.start < f.span.end.max(f.span.start + 1)
                        && f.span.start < e.span.end.max(e.span.start + 1)
                })
            });
            if !overlaps {
                edits.extend(fix.edits.iter().cloned());
            }
        }
        if edits.is_empty() {
            break;
        }
        let all = Fix {
            message: String::new(),
            edits,
            certain: true,
        };
        text = apply_fix(&text, &all);
    }
    text
}

/// What `src` prints, or `None` with no Node to run it.
fn run(src: &str, name: &str) -> Option<String> {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let there = Command::new(&node).arg("--version").output().is_ok();
    if !there {
        let needed = std::env::var("CAIRN_REQUIRE_NODE").is_ok_and(|v| v == "1");
        assert!(!needed, "CAIRN_REQUIRE_NODE=1 but there is no `{node}`");
        return None;
    }
    let (file, diags) = cairn_compiler::syntax::parse_file(src);
    let analysis = cairn_compiler::check::analyze(&file, src);
    let said = [errors(&diags), errors(&analysis.diags)].concat();
    assert!(said.is_empty(), "{name}: {}\n{src}", said.join("\n"));
    let wasm = codegen::compile(&file, &analysis).unwrap_or_else(|ds| {
        panic!("{name} didn't build: {}\n{src}", errors(&ds).join("\n"));
    });
    let dir = std::env::temp_dir().join(format!("cairn-fixes-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.wasm"), wasm).unwrap();
    std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")).unwrap();
    let out = Command::new(node).arg(dir.join("p.mjs")).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{name}: {stderr}");
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// What the programs below may use, outside the block each is in.
const ITEMS: &str = "enum Color { Red, Green }
record P(int X, int Y);
class Box { public int N = 1; public Box(int n) { N = n; } }
int Say(int n) { Console.Print($\"say {n}\"); return n; }
bool Yes(bool b) { Console.Print($\"yes {b}\"); return b; }
";

const LISTS: &str = "let xs = [3, 1, 2]; let words = [\"b\", \"a\"]; let none: List<int> = [];";
const TEXT: &str = "let s = \"a.b,c\"; let emoji = \"a\u{1f600}b\";";
const NUMBERS: &str = "var i = 5; let x = 3.0; let n = 4; let low = 1;";
const BOOLS: &str = "let a = true; let b = false; let n = 4;";
const OPTIONS: &str = "let some: int? = Some(2); let none: int? = None;";
const MAPS: &str = "let m = [\"a\": 1, \"b\": 2]; let t = [1, 2].ToSet();";

/// (what is declared, what someone writes, Cairn for what that gives where they come from).
const VALUES: &[(&str, &str, &str)] = &[
    (LISTS, "xs.map(q => q + 1)", "xs.Select(q => q + 1)"),
    (
        LISTS,
        "xs.filter(q => q > 1).map(q => q * 2)",
        "xs.Where(q => q > 1).Select(q => q * 2)",
    ),
    (LISTS, "xs.map((q, k) => q * k)", "[0, 1, 4]"),
    (LISTS, "xs.length", "3"),
    (LISTS, "xs.len()", "3"),
    (LISTS, "xs.some(q => q > 2)", "true"),
    (LISTS, "xs.every(q => q > 2)", "false"),
    (LISTS, "xs.includes(3)", "true"),
    (LISTS, "xs.is_empty()", "false"),
    (LISTS, "xs.pop()", "2"),
    (LISTS, "xs.pop(0)", "xs.RemoveAt(0)"),
    (LISTS, "xs.pop(-1)", "2"),
    (LISTS, "none.firstOrDefault()", "0"),
    (LISTS, "xs.indexOf(9)", "-1"),
    (LISTS, "xs.indexOf(3)", "0"),
    (LISTS, "xs.find(q => q > 2)", "3"),
    (LISTS, "xs.toString()", "\"[3, 1, 2]\""),
    (LISTS, "xs.Where(q => q > 1).ToList()", "[3, 2]"),
    (LISTS, "xs.iter().map(|q| q + 1).collect()", "[4, 2, 3]"),
    (LISTS, "[q for q in xs]", "xs"),
    (LISTS, "[q * 2 for q in xs if q > 1]", "[6, 4]"),
    (
        LISTS,
        "[Say(q) for q in xs if Yes(q > 2)]",
        "xs.SelectMany(q => { let keep = Yes(q > 2); return if (keep) [Say(q)] else none; })",
    ),
    (LISTS, "vec![1, 2]", "[1, 2]"),
    (LISTS, "words.join(\"-\")", "\"b-a\""),
    (TEXT, "s.length", "5"),
    (TEXT, "s.toUpperCase()", "\"A.B,C\""),
    (TEXT, "s.replaceAll(\".\", \"-\")", "\"a-b,c\""),
    (TEXT, "s.replaceAll(\".\", \"$&\")", "\"a.b,c\""),
    (TEXT, "s.split(\",\")", "[\"a.b\", \"c\"]"),
    (TEXT, "emoji.split(\"\")", "[\"a\"]"),
    (TEXT, "emoji.toCharArray().Length", "4"),
    (TEXT, "emoji.len()", "3"),
    (TEXT, "s.startsWith(\"a\")", "true"),
    (TEXT, "s.indexOf(\"b\")", "2"),
    (TEXT, "`it is ${s}`", "\"it is a.b,c\""),
    (TEXT, "f\"it is {s}\"", "\"it is a.b,c\""),
    (TEXT, "@\"c:\\d\"", "\"c:\\\\d\""),
    (TEXT, "format!(\"it is {}\", s)", "\"it is a.b,c\""),
    (NUMBERS, "x ** 2", "9.0"),
    (NUMBERS, "n ** 2", "16"),
    (NUMBERS, "n as f64", "4.0"),
    (NUMBERS, "300 as u8", "44"),
    (NUMBERS, "i++ + 1", "6"),
    (NUMBERS, "++i", "6"),
    (NUMBERS, "n switch { 4 => 1, _ => 2 }", "1"),
    (NUMBERS, "n switch { low => 1, _ => 2 }", "2"),
    (NUMBERS, "(n > 2 ? 10 : 20)", "10"),
    (NUMBERS, "&n", "4"),
    (NUMBERS, "new P(n, 2)", "P(4, 2)"),
    (NUMBERS, "new[] { n, 2 }", "[4, 2]"),
    (NUMBERS, "new int[] { n, 2 }", "[4, 2]"),
    (NUMBERS, "new List<double> { 1, 2 }", "[1.0, 2.0]"),
    (NUMBERS, "new List<double> { 1, 2 }[0] / 2", "0.5"),
    (NUMBERS, "new HashSet<int> { 1, 2, 1 }.Count", "2"),
    (
        NUMBERS,
        "new Dictionary<string, int> { [\"a\"] = 1 }",
        "[\"a\": 1]",
    ),
    (
        NUMBERS,
        "new Dictionary<string, double> { [\"a\"] = 1 }[\"a\"] / 2",
        "0.5",
    ),
    (BOOLS, "a and b", "false"),
    (BOOLS, "a or b", "true"),
    (BOOLS, "not a", "false"),
    (BOOLS, "not n == 4", "false"),
    (BOOLS, "not (n == 4)", "false"),
    (BOOLS, "n === 4", "true"),
    (BOOLS, "n !== 4", "false"),
    (BOOLS, "[n] === [n]", "false"),
    (BOOLS, "P(1, 2) === P(1, 2)", "false"),
    (BOOLS, "Color.Red === Color.Red", "true"),
    (BOOLS, "(n > 5) & (n < 9)", "false"),
    (
        BOOLS,
        "(n > 5) & Yes(true)",
        "{ let r = Yes(true); r && n > 5 }",
    ),
    (BOOLS, "True", "true"),
    (BOOLS, "n is not 4", "false"),
    (BOOLS, "Color.Red is not Color.Green", "true"),
    (OPTIONS, "some === undefined", "false"),
    (OPTIONS, "none === undefined", "true"),
    (OPTIONS, "some is not null", "true"),
    (OPTIONS, "none is not null", "false"),
    (OPTIONS, "some is not Some(2)", "false"),
    (OPTIONS, "some.select(q => q + 1)", "Some(3)"),
    (MAPS, "m.has(\"a\")", "true"),
    (MAPS, "m.containsKey(\"z\")", "false"),
    (MAPS, "m.size", "2"),
    (MAPS, "m.get(\"a\")", "1"),
    (MAPS, "m.get(\"z\") ?? 7", "7"),
    (MAPS, "t.has(1)", "true"),
    (MAPS, "t.add(1).size", "2"),
];

/// Of `VALUES`, those whose fix is a guess everywhere.
const GUESSED_VALUES: &[&str] = &[
    "xs.map((q, k) => q * k)",
    "xs.pop()",
    "xs.pop(-1)",
    "none.firstOrDefault()",
    "xs.indexOf(9)",
    "xs.indexOf(3)",
    "xs.find(q => q > 2)",
    "[Say(q) for q in xs if Yes(q > 2)]",
    "s.replaceAll(\".\", \"$&\")",
    "emoji.split(\"\")",
    "emoji.toCharArray().Length",
    "emoji.len()",
    "s.indexOf(\"b\")",
    "300 as u8",
    "i++ + 1",
    "++i",
    "n switch { low => 1, _ => 2 }",
    "new List<double> { 1, 2 }",
    "new List<double> { 1, 2 }[0] / 2",
    "new Dictionary<string, double> { [\"a\"] = 1 }[\"a\"] / 2",
    "[n] === [n]",
    "P(1, 2) === P(1, 2)",
    "(n > 5) & Yes(true)",
    "m.get(\"a\")",
    "t.add(1).size",
];
const GUESSED_STATEMENTS: &[&str] = &[
    "let m = [\"a\": 1]; m.TryAdd(\"a\", 2); Console.Print(m);",
    "for (const q of \"a\u{1f600}\") { Console.Print(q); }",
    "foreach (int q in [1.5]) { Console.Print(q); }",
    "for (q in [\"x\", \"y\"]) { Console.Print(q); }",
    "var i = 0; do { i += 1; let i = 5; Console.Print(i); } while (i < 2); Console.Print(i);",
    "var i = 0; do { i += 1; let (i, k) = (5, 6); Console.Print(k); } while (i < 2);",
    "double half = 1 / 2; Console.Print(half);",
    "println!(\"{:?}\", \"q\"); ",
    "let q = \"5\"; if (!int.TryParse(q, out var n)) { Console.Print(\"no\"); } else { Console.Print(\"yes\"); }",
    "if (int.TryParse(\" 5 \", out var n)) { Console.Print(n); } else { Console.Print(\"no\"); }",
    "var n = 0; int.TryParse(\"5\", out n); Console.Print(n);",
    "var ok = false; ok ||= true; Console.Print(ok);",
    "outer: for (var i = 0; i < 2; i++) { while (true) { break outer; } } Console.Print(\"out\");",
];
const GUESSED_DECLARATIONS: &[&str] = &[
    "fn under(q: u32) -> u32 { q } Console.Print(under(2));",
    "class Q3 { public Box? B { get; set; } public Box C { get; set; } } Console.Print(1);",
    "class Q8 { protected int n = 2; public int Get() { return n; } } Console.Print(Q8().Get());",
    "class Q9 { #count = 1; int Get() { return this.#count; } } Console.Print(Q9().Get());",
    "char first = 'a'; Console.Print(first + 'b');",
    "uint small = 3; Console.Print(small);",
];

/// Where a value stands. In the last ones it holds as tightly as a call.
const PLACES: &[&str] = &[
    "let v = {}; Console.Print(v);",
    "Console.Print({});",
    "let v = 1; { let v = [{}]; Console.Print(v); } Console.Print(v);",
    "let v = () => {}; Console.Print(v());",
    "let v = if (true) {} else {}; Console.Print(v);",
    "Console.Print(!({}));",
    "Console.Print(true && ({}));",
    "Console.Print(20 - ({}));",
    "Console.Print(20.0 / ({}));",
    "Console.Print(({}) ?? 5);",
    "Console.Print(($\"{1}\", {}));",
    "Console.Print($\"{({})}\");",
];

/// Of these only where a value that holds as tightly as a call does stands there.
const TIGHT_PLACES: &[&str] = &[
    "Console.Print(!{});",
    "Console.Print(-{});",
    "Console.Print(20 - {});",
    "Console.Print(20.0 / {});",
    "Console.Print(7 % {});",
    "Console.Print({} * 2);",
    "Console.Print({} == {});",
];

/// Whole statements, and what they print where they come from; in each of `BODIES`.
const STATEMENTS: &[(&str, &str)] = &[
    ("let xs = [1, 2]; xs.push(3); Console.Print(xs);", "[1, 2, 3]"),
    ("let xs = [1, 2]; xs.pop(-1); Console.Print(xs);", "[1]"),
    ("let xs = [1, 2]; xs.pop(0); xs.insert(0, 5); Console.Print(xs);", "[5, 2]"),
    ("let xs = [1, 2]; [3, 4].forEach(q => xs.push(q)); Console.Print(xs);", "[1, 2, 3, 4]"),
    ("let xs = [1, 2]; let ys = xs.ToList(); ys.Add(3); Console.Print(xs.Count); Console.Print(ys.Count);", "2\n3"),
    ("let xs = [1, 2]; let ys = [q for q in xs]; ys.Add(3); Console.Print(xs.Count);", "2"),
    ("let m = [\"a\": 1]; m.set(\"b\", 2); m.delete(\"a\"); Console.Print(m);", "[\"b\": 2]"),
    ("let m = [\"a\": 1]; m.TryAdd(\"a\", 2); Console.Print(m);", "[\"a\": 1]"),
    ("for (const q of [1, 2]) { Console.Print(q); }", "1\n2"),
    ("let ys = [1, 2]; for q in ys { Console.Print(q); }", "1\n2"),
    ("for (const q of \"a\u{1f600}\") { Console.Print(q); }", "a\n\u{1f600}"),
    ("foreach (var q in \"ab\") { Console.Print(q); }", "a\nb"),
    ("foreach (int q in [1.5]) { Console.Print(q); }", "1"),
    ("foreach (int q in [1, 2]) { Console.Print(q); }", "1\n2"),
    ("for (q in [\"x\", \"y\"]) { Console.Print(q); }", "0\n1"),
    ("for (let i = 0; i < 2; i++) { Console.Print(i); }", "0\n1"),
    ("for (int i = 0; i < 2; ++i) { Console.Print(i); }", "0\n1"),
    ("var i = 0; do { i += 1; } while (i < 3); Console.Print(i);", "3"),
    ("var i = 0; do { i += 1; let i = 5; Console.Print(i); } while (i < 2); Console.Print(i);", "5\n5\n2"),
    ("var i = 0; do { i += 1; let (i, k) = (5, 6); Console.Print(k); } while (i < 2);", "6\n6"),
    ("var i = 0; loop { i += 1; if (i > 2) { break; } } Console.Print(i);", "3"),
    ("var i = 1; ++i; Console.Print(i); if (true) ++i; Console.Print(i);", "2\n3"),
    ("const k = 1; int j = 2; String t = \"q\"; Console.Print($\"{k}{j}{t}\");", "12q"),
    ("double half = 1 / 2; Console.Print(half);", "0"),
    ("double half = 1.0 / 2; Console.Print(half);", "0.5"),
    ("let a = 1, b = 2; int c = 3, d = 4; Console.Print(a + b + c + d);", "10"),
    ("let mut n = 1; n += 1; Console.Print(n);", "2"),
    ("let n = 2; switch (n) { case 1: Console.Print(\"a\"); break; case 2: Console.Print(\"b\"); break; }", "b"),
    ("let c = Color.Green; switch (c) { case Color.Red: Console.Print(\"r\"); break; default: Console.Print(\"d\"); break; }", "d"),
    ("let n = 1; if n > 0 { Console.Print(\"y\"); } elif (n > 5) { Console.Print(\"z\"); }", "y"),
    ("let o: int? = Some(3); if let Some(v) = o { Console.Print(v); }", "3"),
    ("let o: int? = Some(3); if let Some(v) = o && v > 5 { Console.Print(v); } else { Console.Print(\"no\"); }", "no"),
    ("let f = function (int q) { return q + 1; }; Console.Print(f(1));", "2"),
    ("let f = async (int q) => q + 1; Console.Print([1].map(lambda q: q + 1));", "[2]"),
    ("print(\"n is\", 3); console.log(\"b\"); println!(\"{}\", 4); print(); print(\"end\");", "n is 3\nb\n4\n\nend"),
    ("Console.WriteLine(\"c\"); System.Console.WriteLine(\"d\"); Console.Write(\"e\"); Console.log(\"f\");", "c\nd\nef"),
    ("println!(\"{:?}\", \"q\"); ", "\"q\""),
    ("let q = \"5\"; if (!int.TryParse(q, out var n)) { Console.Print(\"no\"); } else { Console.Print(\"yes\"); }", "yes"),
    ("if (int.TryParse(\" 5 \", out var n)) { Console.Print(n); } else { Console.Print(\"no\"); }", "5"),
    ("var n = 0; int.TryParse(\"5\", out n); Console.Print(n);", "5"),
    ("# one\nConsole.Print(1); # two\n#Console.Print(2);", "1"),
    ("var ok = false; ok ||= true; Console.Print(ok);", "true"),
    ("outer: for (var i = 0; i < 2; i++) { while (true) { break outer; } } Console.Print(\"out\");", "out"),
];

/// Declarations and what uses them, which stand at the top of a file; each name is its own.
const DECLARED: &[(&str, &str)] = &[
    ("function add(a: number, b: number): number { return a + b; } Console.Print(add(1, 2.5));", "3.5"),
    ("fn twice(q: i32) -> i32 { q * 2 } Console.Print(twice(2));", "4"),
    ("fn under(q: u32) -> u32 { q } Console.Print(under(2));", "2"),
    ("func inc(q int) int { return q + 1; } Console.Print(inc(2));", "3"),
    ("int Sub(a: int, b: int) { return a - b; } Console.Print(Sub(5, 2));", "3"),
    ("export function neg(q: int): int { return -q; } Console.Print(neg(2));", "-2"),
    ("async Task<int> Later() { return 3; } Console.Print(await Later());", "3"),
    ("class Q1 { public int N { get; set; } = 5; } Console.Print(Q1().N);", "5"),
    ("class Q2 { public int N { get; set; } public string S { get; set; } } Console.Print(Q2().N);", "0"),
    ("class Q3 { public Box? B { get; set; } public Box C { get; set; } } Console.Print(1);", "1"),
    ("class Q4 { public count: int = 3; } Console.Print(Q4().count);", "3"),
    ("class Q5 { int n = 2; get size(): int { return this.n; } } Console.Print(Q5().size);", "2"),
    ("class Q6 { int n = 2; public int Size { get { return n; } } } Console.Print(Q6().Size);", "2"),
    ("class Q7 { readonly int n = 2; public virtual int Get() { return n; } } Console.Print(Q7().Get());", "2"),
    ("class Q8 { protected int n = 2; public int Get() { return n; } } Console.Print(Q8().Get());", "2"),
    ("class Q9 { #count = 1; int Get() { return this.#count; } } Console.Print(Q9().Get());", "1"),
    ("char first = 'a'; Console.Print(first + 'b');", "195"),
    ("uint small = 3; Console.Print(small);", "3"),
    ("int[] arr = new int[] { 1, 2 }; Console.Print(arr);", "[1, 2]"),
    ("double[] ds = new double[] { 1, 2 }; Console.Print(ds[0] / 2);", "0.5"),
    ("List<int> held = new(); held.Add(1); Console.Print(held);", "[1]"),
    ("Dictionary<string, int> dd = new Dictionary<string, int>(); dd[\"a\"] = 1; Console.Print(dd);", "[\"a\": 1]"),
    ("Color cc = Color::Red; Console.Print(cc == Color.Red);", "true"),
    ("let late: String = \"q\"; Console.Print(late);", "q"),
];

const BODIES: &[&str] = &[
    "{}",
    "if (true) { {} }",
    "let run = () => { {} }; run();",
    "foreach (once in [0]) { {} }",
    "match 1 { 1 => { {} } _ => {} }",
];

/// One habit in one place, in a block of its own: `None` where its certain fixes leave
/// something to say.
fn settled(body: &str, wrong: &mut Vec<String>) -> Option<String> {
    at_top(&format!("{{\n{body}\n}}\n"), wrong)
}

fn at_top(body: &str, wrong: &mut Vec<String>) -> Option<String> {
    let src = format!("{ITEMS}{body}");
    let before = errors(&check(&src));
    let after = fixed(&src);
    if after == src {
        return None;
    }
    let left = errors(&check(&after));
    let new: Vec<&String> = left.iter().filter(|e| !before.contains(e)).collect();
    if !new.is_empty() {
        wrong.push(format!("{body}\nbecomes{}\n{new:?}", &after[ITEMS.len()..]));
    }
    let whole = after.strip_prefix(ITEMS).map(str::to_string);
    whole.filter(|_| left.is_empty())
}

/// Runs what the fixes wrote beside what should have been written, all in one program each.
fn alike(pairs: &[(String, String)], name: &str, wrong: &mut Vec<String>) {
    let whole = |of: fn(&(String, String)) -> &String| {
        let blocks: String = pairs
            .iter()
            .enumerate()
            .map(|(i, p)| format!("Console.Print(\"\\n#{i}\");\n{}", of(p)))
            .collect();
        format!("{ITEMS}{blocks}")
    };
    let Some(got) = run(&whole(|p| &p.0), name) else {
        return;
    };
    let want = run(&whole(|p| &p.1), &format!("{name}-right")).unwrap_or_default();
    let (got, want): (Vec<_>, Vec<_>) = (got.split("\n#").collect(), want.split("\n#").collect());
    assert_eq!(got.len(), want.len(), "{name}: a program printed a `#`");
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        if g != w {
            let fix = &pairs[i - 1].0;
            wrong.push(format!("{fix}prints {g:?} and not {w:?}"));
        }
    }
}

#[test]
fn a_certain_fix_is_right_wherever_it_is() {
    let mut wrong = Vec::new();
    let mut pairs = Vec::new();
    let mut idle = Vec::new();
    for (declared, habit, right) in VALUES {
        let loose = habit.contains(' ') && !habit.ends_with([')', ']', '"', '`', '}']);
        let tight = if loose { &[][..] } else { TIGHT_PLACES };
        let mut places = 0;
        for place in PLACES.iter().chain(tight) {
            let with = |e: &str| format!("{declared} {}", place.replace("{}", e));
            let correct = format!("{{\n{}\n}}\n", with(right));
            // Not a place for a value of this type.
            if !errors(&check(&format!("{ITEMS}{correct}"))).is_empty() {
                continue;
            }
            if let Some(after) = settled(&with(habit), &mut wrong) {
                pairs.push((after, correct));
                places += 1;
            }
        }
        if places == 0 {
            idle.push(*habit);
        }
    }
    alike(&pairs, "values", &mut wrong);
    assert_eq!(idle, GUESSED_VALUES);
    assert!(
        wrong.is_empty(),
        "{} wrong\n{}",
        wrong.len(),
        wrong.join("\n\n")
    );
}

#[test]
fn a_certain_fix_of_a_statement_is_right_wherever_it_is() {
    let mut wrong = Vec::new();
    let mut pairs = Vec::new();
    let mut idle = Vec::new();
    for (habit, prints) in STATEMENTS {
        let lines: String = prints
            .split('\n')
            .map(|l| format!("Console.Print(\"{}\");", l.replace('"', "\\\"")))
            .collect();
        let mut places = 0;
        for body in BODIES {
            let with = |s: &str| body.replacen("{}", &format!("\n{s}\n"), 1);
            if let Some(after) = settled(&with(habit), &mut wrong) {
                pairs.push((after, format!("{{\n{lines}\n}}\n")));
                places += 1;
            }
        }
        if places == 0 {
            idle.push(*habit);
        }
    }
    alike(&pairs, "statements", &mut wrong);
    assert_eq!(idle, GUESSED_STATEMENTS);
    assert!(
        wrong.is_empty(),
        "{} wrong\n{}",
        wrong.len(),
        wrong.join("\n\n")
    );
}

#[test]
fn a_certain_fix_of_a_declaration_is_right() {
    let mut wrong = Vec::new();
    let mut pairs = Vec::new();
    let mut idle = Vec::new();
    for (habit, prints) in DECLARED {
        let line = format!("Console.Print(\"{}\");\n", prints.replace('"', "\\\""));
        match at_top(&format!("{habit}\n"), &mut wrong) {
            Some(after) => pairs.push((after, line)),
            None => idle.push(*habit),
        }
    }
    alike(&pairs, "declarations", &mut wrong);
    assert_eq!(idle, GUESSED_DECLARATIONS);
    assert!(
        wrong.is_empty(),
        "{} wrong\n{}",
        wrong.len(),
        wrong.join("\n\n")
    );
}
