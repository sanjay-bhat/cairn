//! The type checker on small programs: each mistake gets the right error code, and fixes
//! that the checker offers actually fix the program.

use cairn_compiler::check::check_file;
use cairn_compiler::diag::{apply_fix, Diagnostic, SourceFile};
use cairn_compiler::syntax::parse_file;

fn diags(src: &str) -> Vec<Diagnostic> {
    let (file, parse) = parse_file(src);
    assert!(
        parse.is_empty(),
        "syntax errors in test program: {parse:#?}"
    );
    check_file(&file, src)
}

fn codes(src: &str) -> Vec<&'static str> {
    diags(src).iter().map(|d| d.code).collect()
}

/// The single diagnostic with `code`, with its fix applied.
fn fixed(src: &str, code: &str) -> String {
    let ds = diags(src);
    let d = ds
        .iter()
        .find(|d| d.code == code)
        .unwrap_or_else(|| panic!("no {code} in {ds:#?}"));
    apply_fix(src, d.fixes.first().expect("a fix"))
}

const SHAPES: &str = "enum Shape { Circle(double R), Rect(double W, double H), Empty }\n";

#[test]
fn clean_program_has_no_errors() {
    let src = format!(
        "{SHAPES}double Area(Shape s) => match s {{\n    Circle(r) => 3.14 * r * r,\n    Rect(w, h) => w * h,\n    Empty => 0.0,\n}};\nlet total = Area(Shape.Circle(1.0)) + Area(Shape.Empty);\n"
    );
    assert_eq!(codes(&src), Vec::<&str>::new());
}

#[test]
fn missing_match_cases_with_a_fix_that_works() {
    let src = format!(
        "{SHAPES}double Area(Shape s) => match s {{\n    Circle(r) => 3.14 * r * r,\n}};\n"
    );
    let ds = diags(&src);
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert_eq!(ds[0].code, "C0209");
    assert!(ds[0].message.contains("`Rect(_, _)`"), "{}", ds[0].message);
    assert!(ds[0].message.contains("`Empty`"), "{}", ds[0].message);
    // The milestone's goal: the error comes back as JSON with a machine-applicable fix.
    let json = ds[0].to_json(&SourceFile::new("t.crn", src.clone()));
    assert!(json.contains("\"code\":\"C0209\""), "{json}");
    assert!(json.contains("Rect(_, _) => panic"), "{json}");
    // Applying the fix gives a program with no errors.
    let after = fixed(&src, "C0209");
    assert!(
        after.contains("    Rect(_, _) => panic(\"not handled yet\"),\n    Empty => panic"),
        "{after}"
    );
    assert_eq!(codes(&after), Vec::<&str>::new(), "{after}");
}

#[test]
fn missing_nested_case() {
    let src = format!(
        "{SHAPES}string Show(Result<int, Shape> r) => match r {{\n    Ok(n) => \"ok\",\n    Err(Shape.Circle(_)) => \"circle\",\n    Err(Shape.Rect(_, _)) => \"rect\",\n}};\n"
    );
    let ds = diags(&src);
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(
        ds[0].message.contains("`Err(Shape.Empty)`"),
        "{}",
        ds[0].message
    );
    assert_eq!(codes(&fixed(&src, "C0209")), Vec::<&str>::new());
}

#[test]
fn options_and_bools_must_be_covered() {
    assert_eq!(
        codes("int F(int? x) => match x { Some(n) => n };"),
        ["C0209"]
    );
    assert_eq!(codes("int F(bool b) => match b { true => 1 };"), ["C0209"]);
    assert_eq!(
        codes("int F(bool b) => match b { true => 1, false => 0 };"),
        Vec::<&str>::new()
    );
    // A single-line match gets its fix on the same line.
    let after = fixed("int F(int? x) => match x { Some(n) => n };", "C0209");
    assert_eq!(
        after,
        "int F(int? x) => match x { Some(n) => n, None => panic(\"not handled yet\"), };"
    );
    assert_eq!(codes(&after), Vec::<&str>::new());
}

#[test]
fn strings_need_a_wildcard() {
    assert_eq!(
        codes("int F(string s) => match s { \"a\" => 1 };"),
        ["C0209"]
    );
    assert_eq!(
        codes("int F(string s) => match s { \"a\" => 1, _ => 0 };"),
        Vec::<&str>::new()
    );
}

#[test]
fn type_mismatch() {
    assert_eq!(codes("let x: int = \"a\";"), ["C0204"]);
    assert_eq!(codes("int F() => \"a\";"), ["C0204"]);
    assert_eq!(
        codes("record P(long X);\nlet p = P(1999);"),
        Vec::<&str>::new()
    );
}

#[test]
fn no_implicit_number_conversions() {
    let ds = diags("int A(int a, long b) => a + b;");
    assert_eq!(ds[0].code, "C0204");
    assert!(
        ds[0].notes[0].contains("never converts"),
        "{:?}",
        ds[0].notes
    );
}

#[test]
fn unknown_name_suggests_the_closest() {
    let src = "let total = 1;\nlet t = totl + 1;";
    assert_eq!(codes(src), ["C0202"]);
    assert_eq!(fixed(src, "C0202"), "let total = 1;\nlet t = total + 1;");
}

#[test]
fn unknown_type_suggests_the_closest() {
    let src = "record P(strng S);";
    assert_eq!(codes(src), ["C0201"]);
    assert_eq!(fixed(src, "C0201"), "record P(string S);");
}

#[test]
fn argument_checks() {
    let f = "int Add(int a, int b) => a + b;\n";
    assert_eq!(codes(&format!("{f}let x = Add(1);")), ["C0205"]);
    assert_eq!(codes(&format!("{f}let x = Add(1, 2, 3);")), ["C0205"]);
    assert_eq!(
        codes(&format!("{f}let x = Add(a: 1, c: 2);")),
        ["C0205", "C0206"]
    );
    assert_eq!(
        codes(&format!("{f}let x = Add(b: 2, a: 1);")),
        Vec::<&str>::new()
    );
    assert_eq!(codes(&format!("{f}let x = Add(1, \"two\");")), ["C0204"]);
}

#[test]
fn assigning_a_let_offers_var() {
    let src = "let n = 1;\nn = 2;";
    assert_eq!(codes(src), ["C0210"]);
    assert_eq!(fixed(src, "C0210"), "var n = 1;\nn = 2;");
    assert_eq!(codes("var n = 1;\nn = 2;\nn++;"), Vec::<&str>::new());
    assert_eq!(codes("let n = 1;\nn++;"), ["C0210"]);
}

#[test]
fn records_are_immutable() {
    assert_eq!(
        codes("record P(int X) { public void Move() { X = 2; } }"),
        ["C0219"]
    );
    assert_eq!(
        codes("class C { int x = 0; public void Bump() { x += 1; } }"),
        Vec::<&str>::new()
    );
}

#[test]
fn members() {
    let p = "record P(int X) { public int Twice() => X * 2; }\nlet p = P(1);\n";
    assert_eq!(
        codes(&format!("{p}let a = p.X + p.Twice();")),
        Vec::<&str>::new()
    );
    let src = format!("{p}let b = p.Y;");
    assert_eq!(codes(&src), ["C0203"]);
    assert_eq!(
        codes(&format!("{SHAPES}let s = Shape.Circel(1.0);")),
        ["C0203"]
    );
}

#[test]
fn missing_await_has_a_fix() {
    let src = "async int Load() => 1;\nasync int Twice() => Load() * 2;";
    let ds = diags(src);
    assert!(
        ds.iter().any(|d| d.code == "C0217" || d.code == "C0204"),
        "{ds:#?}"
    );
    let src = "async int Load() => 1;\nasync int Get() => Load();";
    assert_eq!(codes(src), ["C0217"]);
    assert_eq!(
        fixed(src, "C0217"),
        "async int Load() => 1;\nasync int Get() => await Load();"
    );
}

#[test]
fn optional_return_offers_some() {
    let src = "int? F() => 1;";
    assert_eq!(codes(src), ["C0204"]);
    assert_eq!(fixed(src, "C0204"), "int? F() => Some(1);");
}

#[test]
fn question_mark_needs_a_matching_return_type() {
    assert_eq!(codes("int F(int? x) { let y = x?; return y; }"), ["C0214"]);
    assert_eq!(
        codes("int? F(int? x) { let y = x?; return Some(y); }"),
        Vec::<&str>::new()
    );
    assert_eq!(
        codes("Result<int, string> F(Result<int, string> r) { let v = r?; return Ok(v); }"),
        Vec::<&str>::new()
    );
}

#[test]
fn returns() {
    assert_eq!(codes("int F() { return; }"), ["C0213"]);
    assert_eq!(codes("void F() { return 1; }"), ["C0213"]);
}

#[test]
fn constructing_enums_and_unit_cases() {
    assert_eq!(codes(&format!("{SHAPES}let s = Shape(1.0);")), ["C0207"]);
    assert_eq!(codes(&format!("{SHAPES}let s = Shape.Empty();")), ["C0207"]);
}

#[test]
fn this_outside_a_method() {
    assert_eq!(codes("let x = this;"), ["C0221"]);
}

#[test]
fn duplicates() {
    assert_eq!(codes("record P(int X);\nrecord P(int Y);"), ["C0211"]);
    assert_eq!(codes("int F() => 1;\nint F() => 2;"), ["C0211"]);
}

#[test]
fn statement_only_expressions() {
    assert_eq!(codes("var x = 1;\nlet y = x++;"), ["C0212"]);
}

#[test]
fn is_patterns_bind_in_their_branch_only() {
    let ok = "int F(int? o) { if (o is Some(v)) { return v; } return 0; }";
    assert_eq!(codes(ok), Vec::<&str>::new());
    let out = "int F(int? o) { if (o is Some(v)) { } return v; }";
    assert_eq!(codes(out), ["C0202"]);
    let and = "bool F(int? o) => o is Some(v) && v > 0;";
    assert_eq!(codes(and), Vec::<&str>::new());
}

#[test]
fn generics_are_inferred() {
    let id = "T Id<T>(T x) => x;\n";
    assert_eq!(
        codes(&format!("{id}let s: string = Id(\"a\");")),
        Vec::<&str>::new()
    );
    assert_eq!(codes(&format!("{id}let s: string = Id(1);")), ["C0204"]);
    let stack = "class Stack<T> { List<T> items = []; public void Push(T item) { } }\n";
    assert_eq!(
        codes(&format!("{stack}var s = Stack<string>();\ns.Push(\"a\");")),
        Vec::<&str>::new()
    );
    assert_eq!(
        codes(&format!("{stack}var s = Stack<string>();\ns.Push(1);")),
        ["C0204"]
    );
}

#[test]
fn interfaces() {
    let base = "interface Named { string Name(); }\nrecord A() : Named { public string Name() => \"a\"; }\nrecord B();\n";
    assert_eq!(
        codes(&format!("{base}let xs: List<Named> = [A()];")),
        Vec::<&str>::new()
    );
    assert_eq!(
        codes(&format!("{base}let xs: List<Named> = [B()];")),
        ["C0204"]
    );
}

#[test]
fn standard_library_is_not_flagged() {
    let src = "uses Llm;\nlet r = await Chat.Ask(\"why\");\nConsole.Print(Math.Sqrt(2.0));";
    assert_eq!(codes(src), Vec::<&str>::new());
}

// ---------------------------------------------------------------------------------------
// Regression tests for the independent review of milestone 2 (finding numbers in brackets).

fn warnings(src: &str) -> Vec<&'static str> {
    diags(src)
        .iter()
        .filter(|d| !d.is_error())
        .map(|d| d.code)
        .collect()
}

fn errors(src: &str) -> Vec<&'static str> {
    diags(src)
        .iter()
        .filter(|d| d.is_error())
        .map(|d| d.code)
        .collect()
}

fn bool_tuple(n: usize) -> (String, String) {
    let params: Vec<String> = (0..n).map(|i| format!("bool b{i}")).collect();
    let vals: Vec<String> = (0..n).map(|i| format!("b{i}")).collect();
    (params.join(", "), vals.join(", "))
}

#[test]
fn wide_tuples_are_not_waved_through() {
    // [1] no depth cutoff: a 40-wide tuple with one narrow arm is still non-exhaustive.
    let (params, vals) = bool_tuple(40);
    let rest = vec!["_"; 39].join(", ");
    let src = format!("int F({params}) => match ({vals}) {{ (true, {rest}) => 1 }};");
    assert_eq!(codes(&src), ["C0209"]);
}

#[test]
fn many_column_arms_check_quickly() {
    // [2] used to take 22 s at 20 columns.
    let n = 20;
    let (params, vals) = bool_tuple(n);
    let mut arms = String::new();
    for i in 0..n {
        for b in ["true", "false"] {
            let pats: Vec<&str> = (0..n).map(|j| if j == i { b } else { "_" }).collect();
            arms.push_str(&format!("    ({}) => {i},\n", pats.join(", ")));
        }
    }
    let src = format!("int F({params}) => match ({vals}) {{\n{arms}}};");
    let start = std::time::Instant::now();
    let ds = diags(&src);
    assert!(start.elapsed().as_secs() < 3, "took {:?}", start.elapsed());
    assert!(ds.iter().all(|d| d.code != "C0209"), "{ds:#?}");
    // Arms after the first two are unreachable: those two cover everything.
    assert_eq!(warnings(&src).len(), 2 * n - 2);
}

#[test]
fn missing_cases_are_general_and_fixes_converge() {
    // [3] `(false, _)`, not every combination.
    let src = "int F(bool a, bool b) => match (a, b) {\n    (true, _) => 1,\n};";
    let ds = diags(src);
    assert!(ds[0].message.contains("`(false, _)`"), "{}", ds[0].message);
    // Past the cap, the message says so and the fix adds one catch-all arm.
    let suits = "enum Suit { Hearts, Diamonds, Clubs, Spades }\n";
    let src = format!("{suits}int F(Suit a, Suit b, Suit c, Suit d, Suit e) => match (a, b, c, d, e) {{\n    (Suit.Hearts, Suit.Hearts, Suit.Hearts, Suit.Hearts, Suit.Hearts) => 1,\n}};");
    let ds = diags(&src);
    assert!(ds[0].message.ends_with("and more"), "{}", ds[0].message);
    let after = fixed(&src, "C0209");
    assert!(
        after.contains("    _ => panic(\"not handled yet\"),"),
        "{after}"
    );
    assert_eq!(codes(&after), Vec::<&str>::new());
    // A recursive enum: a short list of general cases (not ever-deeper ones), and the fix
    // finishes the match.
    let tree = "enum Tree { Leaf, Node(Tree L, int V, Tree R) }\n";
    let src = format!("{tree}int F(Tree t) => match t {{\n    Leaf => 0,\n    Node(Leaf, v, Leaf) => v,\n    Node(Node(_, a, _), v, Leaf) => a,\n}};");
    let ds = diags(&src);
    assert_eq!(ds.len(), 1, "{ds:#?}");
    assert!(ds[0].message.contains("2 cases"), "{}", ds[0].message);
    assert!(
        ds[0].message.contains(", _, Tree.Node(_, _, _))`"),
        "{}",
        ds[0].message
    );
    assert_eq!(codes(&fixed(&src, "C0209")), Vec::<&str>::new());
}

#[test]
fn fix_layouts() {
    // [4] first arm on the `{` line.
    let src =
        format!("{SHAPES}double A(Shape s) => match s {{ Circle(r) => r,\n    Empty => 0.0,\n}};");
    let after = fixed(&src, "C0209");
    assert!(after.contains("\n    Rect(_, _) => panic"), "{after}");
    assert_eq!(codes(&after), Vec::<&str>::new());
    // [5] a comma inside a comment isn't the arm's comma.
    let src = format!(
        "{SHAPES}double A(Shape s) => match s {{\n    Circle(r) => r // radius, squared later\n}};"
    );
    let after = fixed(&src, "C0209");
    assert_eq!(codes(&after), Vec::<&str>::new(), "{after}");
    // CRLF files keep CRLF.
    let src = format!("{SHAPES}double A(Shape s) => match s {{\r\n    Circle(r) => r,\r\n}};")
        .replace('\n', "\r\n")
        .replace("\r\r\n", "\r\n");
    let after = fixed(&src, "C0209");
    assert!(
        !after.replace("\r\n", "").contains('\n'),
        "mixed line endings: {after:?}"
    );
}

#[test]
fn block_lambdas_infer_their_return_type() {
    // [6]
    let src = "int Apply(Func<int, int> f, int x) => f(x);\nlet f = (int x) => { return x * 2; };\nlet y: int = f(2);\nlet z = Apply((int x) => { if (x > 0) { return x; } return 0; }, 3);";
    assert_eq!(codes(src), Vec::<&str>::new());
    // One error, not two, for a wrong return inside a lambda argument.
    let src = "int Apply(Func<int, int> f, int x) => f(x);\nlet w = Apply((int x) => { return \"s\"; }, 3);";
    assert_eq!(codes(src), ["C0204"]);
}

#[test]
fn branches_are_checked() {
    // [7]
    assert_eq!(
        codes("int F(bool b) => if (b) \"yes\" else \"no\";"),
        ["C0204", "C0204"]
    );
    assert_eq!(codes("let x: int = if (true) \"a\" else \"b\";").len(), 2);
    assert_eq!(
        codes("let x = match true { true => 1, false => \"s\" };"),
        ["C0204"]
    );
    // As statements, branches may differ.
    assert_eq!(
        codes("var n = 0;\nif (n > 0) n++; else Console.Print(\"none\");"),
        Vec::<&str>::new()
    );
}

#[test]
fn literals_take_the_other_sides_type() {
    // [8]
    let src = "bool A(long n) => 1 < n;\nbool B(long n) => 0 == n;\nfloat C(float f) => 2.0 * f;\nlong D(long n) => -1 * n;\nlong E(long n) => (1 + 2) * n;";
    assert_eq!(codes(src), Vec::<&str>::new());
}

#[test]
fn var_destructuring_is_mutable() {
    // [9]
    assert_eq!(codes("var (a, b) = (1, 2);\na = 3;"), Vec::<&str>::new());
    let ds = diags("let (a, b) = (1, 2);\na = 3;");
    assert_eq!(ds[0].code, "C0210");
    assert!(ds[0].notes[0].contains("pattern"), "{:?}", ds[0].notes);
}

#[test]
fn negated_is_does_not_bind() {
    // [10]
    assert_eq!(
        codes("int F(int? x) { if (!(x is Some(v))) { return v; } return 0; }"),
        ["C0202"]
    );
}

#[test]
fn function_fields_are_called_not_global_functions() {
    // [11]
    let src =
        "string Op(string s) => s;\nrecord R(Func<int, int> Op) { public int Run() => Op(1); }";
    assert_eq!(codes(src), Vec::<&str>::new());
}

#[test]
fn optional_chaining_fix_uses_the_operator() {
    // [12] and C0222 coverage.
    let src = "record P(int X);\nlet p = P(1);\nlet x = p ?. X;";
    assert_eq!(codes(src), ["C0222"]);
    assert_eq!(
        fixed(src, "C0222"),
        "record P(int X);\nlet p = P(1);\nlet x = p . X;"
    );
    assert_eq!(codes("let n = 1 ?? 2;"), ["C0222"]);
}

#[test]
fn named_argument_suggestions_skip_filled_parameters() {
    // [13]
    let src = "int F(int a, int b = 2) => a + b;\nlet v = F(1, c: 3);";
    assert_eq!(
        fixed(src, "C0206"),
        "int F(int a, int b = 2) => a + b;\nlet v = F(1, b: 3);"
    );
}

#[test]
fn deep_nesting_does_not_crash() {
    // [14] long chains check; absurd nesting gets one clear error.
    let terms = vec!["a"; 5000].join(" + ");
    assert_eq!(
        codes(&format!("string F(string a) => {terms};")),
        Vec::<&str>::new()
    );
    let nots = format!("bool F(bool b) => {}b;", "!".repeat(2000));
    let (_, parse) = cairn_compiler::syntax::parse_file(&nots);
    assert_eq!(parse.iter().map(|d| d.code).collect::<Vec<_>>(), ["C0116"]);
    let parens = format!("let x = {}1{};", "(".repeat(1100), ")".repeat(1100));
    let (_, parse) = cairn_compiler::syntax::parse_file(&parens);
    assert_eq!(parse.iter().map(|d| d.code).collect::<Vec<_>>(), ["C0116"]);
}

#[test]
fn generic_bodies_are_checked() {
    // [15]
    assert_eq!(codes("T Id<T>(T x) => 5;"), ["C0204"]);
    assert_eq!(codes("int G<T>(T x) => x;"), ["C0204"]);
    assert_eq!(
        codes("T Id<T>(T x) => x;\nlet a = Id<int>(1, 2);"),
        ["C0205"]
    );
    assert_eq!(
        codes("T Id<T>(T x) => x;\nlet a = Id<int>(\"s\");"),
        ["C0204"]
    );
    assert_eq!(
        codes("T Id<T>(T x) => x;\nlet a: int = Id<int>(1);"),
        Vec::<&str>::new()
    );
}

#[test]
fn function_types_compare_parameters() {
    assert_eq!(
        codes("let f: Func<string, int> = (int x) => x * 2;"),
        ["C0204"]
    );
}

#[test]
fn falling_off_the_end() {
    assert_eq!(codes("int F() { }"), ["C0213"]);
    assert_eq!(
        codes("string G(bool b) { if (b) { return \"x\"; } let y = 2; }"),
        ["C0213"]
    );
    assert_eq!(codes("int H(bool b) { if (b) { return 1; } }"), ["C0213"]);
    assert_eq!(
        codes("int K(bool b) { if (b) { return 1; } else { return 2; } }"),
        Vec::<&str>::new()
    );
    assert_eq!(codes("int L() { while (true) { } }"), Vec::<&str>::new());
}

#[test]
fn misspelled_unit_case_is_not_a_binding() {
    let src = format!(
        "{SHAPES}double A(Shape s) => match s {{ Circle(r) => r, Rect(w, h) => w, Emtpy => 0.0 }};"
    );
    assert_eq!(codes(&src), ["C0203"]);
    assert!(fixed(&src, "C0203").contains("Empty => 0.0"));
}

#[test]
fn refutable_patterns_in_let_and_foreach() {
    assert_eq!(codes("let x: int? = None;\nlet Some(v) = x;"), ["C0226"]);
    assert_eq!(
        codes(&format!(
            "{SHAPES}void F(List<int?> xs) {{ foreach (Some(q) in xs) {{ }} }}"
        )),
        ["C0226"]
    );
    assert_eq!(codes("let (a, b) = (1, 2);"), Vec::<&str>::new());
}

#[test]
fn extending_builtin_types_checks_bodies() {
    assert_eq!(
        codes("extend int { public int Twice() => \"x\" + missingName; }"),
        ["C0204", "C0202"]
    );
}

#[test]
fn computed_properties_cannot_be_assigned() {
    assert_eq!(
        codes("class C { int n = 0; public int Value => n; public void Set() { Value = 3; } }"),
        ["C0219"]
    );
}

#[test]
fn literals_must_fit() {
    assert_eq!(codes("byte B() => 300;"), ["C0227"]);
    let src = "int I() => 3000000000;";
    assert_eq!(codes(src), ["C0227"]);
    assert_eq!(fixed(src, "C0227"), "int I() => 3000000000L;");
    assert_eq!(codes("int M() => -2147483648;"), Vec::<&str>::new());
    assert_eq!(codes("long L() => 3000000000;"), Vec::<&str>::new());
}

#[test]
fn unreachable_arms_are_warnings() {
    let e = "enum E { A, B }\n";
    assert_eq!(
        warnings(&format!(
            "{e}int F(E e) => match e {{ A => 1, B => 2, A => 3 }};"
        )),
        ["C0228"]
    );
    assert_eq!(
        warnings(&format!("{e}int F(E e) => match e {{ _ => 1, A => 2 }};")),
        ["C0228"]
    );
    assert_eq!(
        errors(&format!("{e}int F(E e) => match e {{ _ => 1, A => 2 }};")),
        Vec::<&str>::new()
    );
}

#[test]
fn interface_methods_must_be_implemented() {
    let i = "interface HasArea { double Area(); string Name() => \"shape\"; }\n";
    assert_eq!(
        codes(&format!("{i}record Sq(double S) : HasArea {{ }}")),
        ["C0229"]
    );
    assert_eq!(
        codes(&format!(
            "{i}record Sq(double S) : HasArea {{ public double Area() => S * S; }}"
        )),
        Vec::<&str>::new()
    );
}

#[test]
fn constructor_names() {
    // C0220 can now fire, with a fix.
    let src = "class Counter { int n = 0; public Countr(int c) { n = c; } }";
    assert_eq!(codes(src), ["C0220"]);
    assert_eq!(codes(&fixed(src, "C0220")), Vec::<&str>::new());
}

#[test]
fn await_and_tasks() {
    let l = "async int L() => 1;\nasync void S() {}\n";
    let none = Vec::<&str>::new();
    // Where `await` may be written (decision 0047): an `async` function, the entry file's
    // statements, a test. A lambda that awaits is async wherever it is written.
    assert_eq!(codes(&format!("{l}int F() => await L();")), ["C0258"]);
    assert_eq!(codes(&format!("{l}async int F() => await L();")), none);
    assert_eq!(codes(&format!("{l}let n = await L();")), none);
    assert_eq!(
        codes(&format!("{l}test \"t\" {{ Assert.Equal(await L(), 1); }}")),
        none
    );
    assert_eq!(
        codes(&format!("{l}class C {{ public int F() => await L(); }}")),
        ["C0258"]
    );
    assert_eq!(
        codes(&format!(
            "{l}void F() {{ foreach (x in [1]) {{ await S(); }} }}"
        )),
        ["C0258"]
    );
    // A task nothing waits for: the call alone, a `let` nothing reads, `let _`.
    assert_eq!(codes(&format!("{l}async void F() {{ L(); }}")), ["C0259"]);
    assert_eq!(
        codes(&format!("{l}async void F() {{ let t = L(); }}")),
        ["C0259"]
    );
    assert_eq!(
        codes(&format!("{l}async void F() {{ let _ = L(); }}")),
        ["C0259"]
    );
    assert_eq!(
        codes(&format!(
            "{l}async int F() {{ let t = L(); return await t; }}"
        )),
        none
    );
    let src = format!("{l}async void F() {{ S(); }}");
    assert_eq!(codes(&fixed(&src, "C0259")), none);
    // Several at once: a tuple of what they produce, or nothing if none produces anything.
    assert_eq!(
        codes(&format!("{l}async void F() {{ await (S(), S()); }}")),
        none
    );
    assert_eq!(
        codes(&format!(
            "{l}async int F() {{ let (a, b) = await (L(), L()); return a + b; }}"
        )),
        none
    );
    assert_eq!(
        codes(&format!("{l}async void F() {{ await (L(), S()); }}")),
        ["C0204"]
    );
}

#[test]
fn uncovered_codes() {
    assert_eq!(codes("async int F() => await 5;"), ["C0216"]);
    assert_eq!(codes("void F() { foreach (x in 5) { } }"), ["C0223"]);
    assert_eq!(
        codes("class C { int n = 0; }\nlet c = C();\nlet d = c with { n = 1 };"),
        ["C0224"]
    );
    let s = "record P(int X) { public static P Zero() => P(0); public int Get() => X; }\n";
    assert_eq!(codes(&format!("{s}let a = P.Get();")), ["C0225"]);
    assert_eq!(codes(&format!("{s}let b = P(1).Zero();")), ["C0225"]);
    assert_eq!(codes(&format!("{s}let c = P.Zero();")), Vec::<&str>::new());
}

#[test]
fn no_cascades() {
    // An unknown case doesn't also produce a "missing case" error.
    assert_eq!(
        codes(&format!(
            "{SHAPES}double A(Shape s) => match s {{ Circel(r) => r, _ => 0.0 }};"
        )),
        ["C0203"]
    );
    assert_eq!(codes("var s = \"a\";\ns -= 1;"), ["C0204"]);
    // `this` in a static method says so.
    let ds = diags("record P(int X) { public static int F() => this.X; }");
    assert!(ds[0].message.contains("static"), "{}", ds[0].message);
}

#[test]
fn standard_library_enum_cases_are_lenient() {
    let src = "string F(Result<int, AgentError> r) => match r {\n    Ok(n) => \"ok\",\n    Err(AgentError.StepLimit) => \"slow\",\n    Err(AgentError.Model(c)) => \"bad\",\n};";
    assert_eq!(codes(src), Vec::<&str>::new());
}

#[test]
fn guards_with_comparisons_parse() {
    // [17] the spec's own example: `h =>` is the arm's arrow, not a lambda.
    let src = format!("{SHAPES}double A(Shape s) => match s {{ Rect(w, h) when w == h => w * w, Rect(w, h) => w * h, _ => 0.0 }};");
    assert_eq!(codes(&src), Vec::<&str>::new());
}

// ------------------------------------------------- second review of milestone 2

#[test]
fn literal_branches_take_the_other_branch_type() {
    // [R2-1] `if (c) a else 0` and friends: the literal takes `a`'s type.
    let src = "void F(long a, double d) {\n    let x: long = if (a > 1) a else 0;\n    let z: double = if (d > 0.0) 0 else d;\n    let w: long = match a { 0L => 1, _ => a };\n    Console.Print(if (a > 1) a else 0);\n    let l: List<long> = [0, a];\n}";
    assert_eq!(codes(src), Vec::<&str>::new());
    // Different non-literal types still disagree.
    assert_eq!(
        codes("void F(long a, string s) { let x = if (a > 1) a else s; }"),
        ["C0204"]
    );
}

#[test]
fn mixed_number_literals() {
    // [R2-3] `2 + 1.5` is a double, like `1.5 + 2`.
    let src = "let a: double = 2 + 1.5;\nlet b: bool = 2 < 1.5;\nlet c: List<double> = [1, 2.5];\nlet d: double = if (true) 1 else 2.5;";
    assert_eq!(codes(src), Vec::<&str>::new());
}

#[test]
fn big_matches_are_fast() {
    // [R2-2] One arm per case of a 3,000-case enum, and 5,000 string arms.
    let n = 3000;
    let cases: Vec<String> = (0..n).map(|i| format!("C{i}")).collect();
    let arms: Vec<String> = (0..n).map(|i| format!("C{i} => {i},")).collect();
    let strs: Vec<String> = (0..5000).map(|i| format!("\"s{i}\" => {i},")).collect();
    let src = format!(
        "enum E {{ {} }}\nint F(E e) => match e {{ {} }};\nint G(string s) => match s {{ {} _ => 0 }};",
        cases.join(", "),
        arms.join(" "),
        strs.join(" ")
    );
    let start = std::time::Instant::now();
    assert_eq!(codes(&src), Vec::<&str>::new());
    assert!(start.elapsed().as_secs() < 5, "took {:?}", start.elapsed());
}

#[test]
fn duplicate_literal_arms_are_unreachable() {
    let src = "int F(int n) => match n { 1 => 10, 1 => 20, 0x10 => 1, 16 => 2, _ => 0 };\nstring G(string s) => match s { \"a\" => s, \"a\" => \"b\", _ => \"c\" };";
    assert_eq!(codes(src), ["C0228", "C0228", "C0228"]);
}

#[test]
fn deep_blocks_and_long_chains_fail_cleanly() {
    // [R2-4] None of these may overflow the stack, on the compiler thread or when dropped.
    let blocks = format!(
        "void F() {{ {}{} }}",
        "{ ".repeat(150_000),
        "} ".repeat(150_000)
    );
    let loops = format!(
        "void F() {{ {}{} }}",
        "while (true) { ".repeat(5_000),
        "} ".repeat(5_000)
    );
    let chain = format!("let a = 0;\nlet x = a{};", " + a".repeat(150_000));
    let methods = format!("let s = \"x\";\nlet y = s{};", ".Trim()".repeat(150_000));
    for src in [blocks, loops, chain, methods] {
        let (_, parse) = parse_file(&src);
        assert_eq!(parse.iter().map(|d| d.code).collect::<Vec<_>>(), ["C0116"]);
    }
    // A long chain under the limit is fine.
    let ok = format!("let a = 0;\nlet x = a{};", " + a".repeat(5_000));
    assert_eq!(codes(&ok), Vec::<&str>::new());
}

#[test]
fn block_lambdas_check_their_returns() {
    // [R2-5]
    let pre = "int Apply(Func<int, int> f, int x) => f(x);\n";
    assert_eq!(
        codes(&format!(
            "{pre}let d = (int x) => {{ if (x > 0) {{ return \"a\"; }} return 2; }};"
        )),
        ["C0204"]
    );
    assert_eq!(
        codes(&format!(
            "{pre}let e = (int x) => {{ if (x > 0) {{ return 1; }} }};"
        )),
        ["C0213"]
    );
    assert_eq!(
        codes(&format!(
            "{pre}let z = Apply(x => {{ if (x > 0) return 1; }}, 2);"
        )),
        ["C0213"]
    );
    let ok = format!("{pre}let a = (int x) => {{ if (x > 0) {{ return 1; }} return 2; }};\nlet b = Apply(x => {{ let y = x + 1; y }}, 2);\nlet c = (int x) => {{ Console.Print(x); }};");
    assert_eq!(codes(&ok), Vec::<&str>::new());
}

#[test]
fn members_of_generic_parameters() {
    // [R2-6] A type parameter has only the members of its bounds.
    let pre = "interface Show { string Show(); }\nrecord P(int X) : Show { public string Show() => \"p\"; }\nrecord Q(int X);\n";
    assert_eq!(
        codes(&format!("{pre}int A<T>(T x) where T : Show => x.Show();")),
        ["C0204"]
    );
    assert_eq!(
        codes(&format!(
            "{pre}string C<T>(T x) where T : Show => x.Nope();"
        )),
        ["C0203"]
    );
    assert_eq!(
        codes(&format!("{pre}int B<T>(T x) => x.Length;")),
        ["C0203"]
    );
    assert_eq!(
        codes(&format!(
            "{pre}string S<T>(T x) where T : Show => x.Show();\nlet a = S(P(1));\nlet b = S(Q(1));"
        )),
        ["C0229"]
    );
    assert_eq!(
        codes(&format!("{pre}string S<T>(T x) => x.ToString();")),
        Vec::<&str>::new()
    );
}

#[test]
fn members_come_before_top_level_lets() {
    // [R2-7]
    let src = "class C { int n = 0; public int Get() => n; public void Inc() { n += 1; } }\nclass Cell<T> { T v; public Cell(T v) { this.v = v; } public T Get() => v; public void Set(T x) { v = x; } }\nlet n = \"global\";\nlet v: int = 3;";
    assert_eq!(codes(src), Vec::<&str>::new());
}

#[test]
fn optional_method_calls() {
    // [R2-8] the spec's `nickname?.Slice(0..1)` shape.
    let src = "record P(int X) { public int Twice() => X * 2; }\nvoid F(string? s, P? p) {\n    let a: string? = s?.ToUpper();\n    let b: int? = p?.Twice();\n    let c: int = p?.Twice() ?? 0;\n}";
    assert_eq!(codes(src), Vec::<&str>::new());
    assert_eq!(codes("void F(int n) { let e = n?.ToString(); }"), ["C0222"]);
}

#[test]
fn interface_signatures_must_match() {
    // [R2-9]
    let pre = "interface Gen<T> { T Make(); }\ninterface Show { string Show(); }\ninterface Add { int Add(int a, int b); }\n";
    for bad in [
        "record G(int X) : Gen<string> { public int Make() => X; }",
        "record S(int X) : Show { public static string Show() => \"s\"; }",
        "record S(int X) : Show { public int Show() => X; }",
        "record A(int X) : Add { public int Add(int a) => a; }",
        "record A(int X) : Add { public int Add(int a, string b) => a; }",
    ] {
        assert_eq!(codes(&format!("{pre}{bad}")), ["C0229"], "{bad}");
    }
    let ok = format!("{pre}record G(string X) : Gen<string> {{ public string Make() => X; }}\nrecord A(int X) : Add {{ public int Add(int a, int b) => a + b; }}");
    assert_eq!(codes(&ok), Vec::<&str>::new());
}

#[test]
fn empty_match_lists_the_cases_and_coalesce_fix() {
    let src = format!("{SHAPES}double A(Shape s) => match s {{}};");
    let ds = diags(&src);
    assert!(ds[0].message.contains("`Circle(_)`"), "{}", ds[0].message);
    let after = fixed("record P(int Foo);\nint G(P x) => x.Foo ?? 0;", "C0222");
    assert_eq!(after, "record P(int Foo);\nint G(P x) => x.Foo;");
    assert_eq!(codes(&after), Vec::<&str>::new());
}

// ------------------------------------------------- third review of milestone 2

#[test]
fn right_nested_chains_fail_cleanly() {
    // [R3-1] `a = a = ...` and `o ?? o ?? ...` nest to the right; they mustn't overflow.
    let assigns = format!(
        "var a = 1;\nvoid F() {{ a = {}1; }}",
        "a = ".repeat(120_000)
    );
    let coalesce = format!("let o: int? = None;\nlet x = {}1;", "o ?? ".repeat(120_000));
    for src in [assigns, coalesce] {
        let (_, parse) = parse_file(&src);
        assert_eq!(parse.iter().map(|d| d.code).collect::<Vec<_>>(), ["C0116"]);
    }
    // An assignment used as a value is one error, not two.
    assert_eq!(codes("var a = 1;\nvoid F() { a = a = 2; }"), ["C0212"]);
}

#[test]
fn one_nesting_error_per_declaration() {
    let deep = format!("let x = {}1{};", "(".repeat(2000), ")".repeat(2000));
    let src = format!("{deep}\n{deep}\nlet ok = 1;");
    let (_, parse) = parse_file(&src);
    assert_eq!(
        parse.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["C0116", "C0116"]
    );
}

#[test]
fn long_but_reasonable_code_is_accepted() {
    // 500 `else if`s and a 9,000-call builder chain are within the limits.
    let elifs: String = (0..500)
        .map(|i| format!("if (x == {i}) {{ return {i}; }} else "))
        .collect();
    let builder: String = (0..9000).map(|i| format!(".Add({i})")).collect();
    let src = format!("int F(int x) {{ {elifs}{{ return 0; }} }}\nclass B {{ public B Add(int x) => this; }}\nlet b = B(){builder};");
    assert_eq!(codes(&src), Vec::<&str>::new());
}

#[test]
fn braced_literal_branches_and_lambda_returns() {
    // [R3-3, R3-4]
    let src = "void F(long a) {\n    let x: long = if (a > 1) { a } else { 0 };\n    let y: long = match a { 1L => { 0 }, _ => a };\n    let m = (int x) => { if (x > 1) { return 2; } return 1L; };\n    let n: Func<int, long> = m;\n}";
    assert_eq!(codes(src), Vec::<&str>::new());
    assert_eq!(
        codes("let bad = (int x) => { if (x > 1) { return \"s\"; } return 1; };"),
        ["C0204"]
    );
}

#[test]
fn void_lambdas_discard_their_value() {
    // [R3-5] like `void F(int x) { x + 1 }`
    let src = "let f: Func<int, void> = x => { x + 1 };\nlet g: Func<int, void> = x => x + 1;\nlet h: Func<int, void> = x => { if (x > 1) 1 else 2 };";
    assert_eq!(codes(src), Vec::<&str>::new());
}

#[test]
fn generic_parameter_members_details() {
    // [R3-6] the right name in the label; an inner `T` hides the outer `T`'s bounds.
    let pre = "interface Show { string Show(); }\n";
    let ds = diags(&format!("{pre}string A<U>(U x) => x.Show();"));
    assert_eq!(ds[0].label.as_deref(), Some("`U` could be any type"));
    assert_eq!(
        codes(&format!("{pre}string B<T>(T x) where T : Show {{\n    string Inner<T>(T y) => y.Show();\n    return \"\";\n}}")),
        ["C0203"]
    );
    let ds = diags("class Stack<T> { void M(T item) { item.Foo(); } }");
    assert!(
        ds[0].notes[0].contains("belongs to the type"),
        "{:?}",
        ds[0].notes
    );
    // [R3-7] passing your own unbounded `T` on to a bounded function.
    assert_eq!(
        codes(&format!("{pre}string A<T>(T x) where T : Show => x.Show();\nstring O<T>(T x) => A(x);\nstring P<T>(T x) where T : Show => A(x);")),
        ["C0229"]
    );
}

#[test]
fn local_generic_functions_infer() {
    let src = "T Outer<T>(T x) {\n    U Inner<U>(U y) => y;\n    return Inner(x);\n}\nlet n: int = Outer(1);";
    assert_eq!(codes(src), Vec::<&str>::new());
}

#[test]
fn code_after_return_does_not_fall_off_the_end() {
    let src = "int F(int x) { return x; Console.Print(1); }\nlet f = (int x) => { return x; Console.Print(1); };";
    assert_eq!(codes(src), Vec::<&str>::new());
}

#[test]
fn numeric_conversions_have_their_target_type() {
    let none: Vec<&str> = Vec::new();
    // `long(x) * 2` is a `long`, so it can't be passed as an `int`.
    assert_eq!(
        codes("int Half(int x) => x / 2;\nlet x = 5;\nlet y = Half(long(x) * 2);"),
        ["C0204"]
    );
    assert_eq!(
        codes("let d: double = double(3) / 2.0;\nlet i: int = int(d);\nlet b: byte = byte(i);"),
        none
    );
    // A literal argument takes the target type, so it's range-checked against it.
    assert_eq!(codes("let big = long(3000000000);"), none);
    assert_eq!(codes("let b = byte(300);"), ["C0227"]);
    assert_eq!(codes("let s = int(\"12\");"), ["C0204"]);
    assert_eq!(codes("let n = 5.ToString().Length + 1;"), none);
    assert_eq!(codes("let n: string = 5.ToString().Length;"), ["C0204"]);
}

#[test]
fn range_ends_share_a_type() {
    let none: Vec<&str> = Vec::new();
    // The literal end takes the other end's type.
    assert_eq!(
        codes("long Sum(long n) {\n    var t = 0L;\n    foreach (i in 0..n) { t += i; }\n    return t;\n}"),
        none
    );
    assert_eq!(
        codes("int F(int a, long b) {\n    foreach (i in a..b) { }\n    return 0;\n}"),
        ["C0204"]
    );
}

#[test]
fn break_and_continue_need_a_loop_body() {
    let none: Vec<&str> = Vec::new();
    assert_eq!(codes("break;"), ["C0230"]);
    assert_eq!(
        codes("var n = 0;\nwhile (if (n > 3) { continue; } else { true }) { n++; }"),
        ["C0230"]
    );
    assert_eq!(
        codes("for (var i = 0; i < 3; i += if (i == 1) { continue; } else { 1 }) {}"),
        ["C0230"]
    );
    // Not even inside another loop: which loop it would leave is unclear (Rust's E0590).
    assert_eq!(
        codes("foreach (j in 0..2) {\n    foreach (i in 0..(if (j == 0) { break; } else { 3 })) {}\n}"),
        ["C0230"]
    );
    assert_eq!(
        codes("var i = 0;\nwhile (i < 3) {\n    i++;\n    var j = 0;\n    while (j < 5 && (if (j == 1) { break } else { true })) { j++; }\n}"),
        ["C0230"]
    );
    assert_eq!(
        codes("foreach (k in 0..2) {\n    for (var j = 0; j < 3; j += if (j == 1) { break } else { 1 }) {}\n}"),
        ["C0230"]
    );
    assert_eq!(
        codes("foreach (i in 0..(if (true) { break; } else { 3 })) {}"),
        ["C0230"]
    );
    // A lambda's body isn't inside the loop it's written in.
    assert_eq!(
        codes("foreach (i in 0..3) {\n    let f = () => { break; };\n}"),
        ["C0230"]
    );
    assert_eq!(
        codes(
            "foreach (i in 0..3) {\n    while (true) { break; }\n    if (i == 1) { continue; }\n}"
        ),
        none
    );
}

#[test]
fn panic_takes_one_message() {
    assert_eq!(codes("panic(5);"), ["C0204"]);
    assert_eq!(codes("panic();"), ["C0205"]);
    assert_eq!(codes("panic(\"a\", \"b\");"), ["C0205"]);
    assert_eq!(
        codes("int F(int x) => if (x > 0) x else panic($\"bad {x}\");"),
        Vec::<&str>::new()
    );
}

#[test]
fn top_level_code_returns_nothing() {
    assert_eq!(codes("Console.Print(1);\nreturn 3;"), ["C0213"]);
    assert_eq!(codes("Console.Print(1);\nreturn;"), Vec::<&str>::new());
}

#[test]
fn float_literals_must_be_finite() {
    assert_eq!(codes("let x = 1e400;"), ["C0227"]);
    assert_eq!(codes("let f = 1e39f;"), ["C0227"]);
    assert_eq!(codes("let f: float = 1e39;"), ["C0227"]);
    assert_eq!(codes("let x = 1e300;\nlet f = 3e38f;"), Vec::<&str>::new());
}

#[test]
fn endless_for_loops_never_finish() {
    assert_eq!(
        codes("int F(int n) {\n    for (var i = 0; ; i++) {\n        if (i > n) { return i; }\n    }\n}"),
        Vec::<&str>::new()
    );
}

#[test]
fn loops_that_break_from_inside_an_expression_can_finish() {
    // The `break` is inside a call's argument, so the loop can end and `F` can fall off.
    assert_eq!(
        codes("int F() {\n    var i = 0;\n    for (;;) {\n        i++;\n        Console.Print(if (i == 3) { break } else { i });\n    }\n}"),
        ["C0213"]
    );
    assert_eq!(
        codes("int G() {\n    while (true) {\n        let s = $\"{if (true) { break } else { 1 }}\";\n    }\n}"),
        ["C0213"]
    );
    // A `break` in a nested loop or a lambda doesn't leave the outer one.
    assert_eq!(
        codes("int H() {\n    while (true) {\n        while (true) { break; }\n    }\n}"),
        Vec::<&str>::new()
    );
}

#[test]
fn type_names_are_not_functions() {
    assert_eq!(codes("let s = string(5);"), ["C0207"]);
    assert_eq!(codes("let b = bool(1);"), ["C0207"]);
    assert_eq!(codes("let n = int(1, 2);"), ["C0205"]);
    assert_eq!(codes("let n = int(x: 1);"), ["C0205"]);
    assert_eq!(codes("let n = int(2.5);"), Vec::<&str>::new());
}

#[test]
fn return_values_and_panic_messages() {
    assert_eq!(codes("test \"t\" {\n    return 1;\n}"), ["C0213"]);
    assert_eq!(codes("panic(message: \"a\");"), ["C0205"]);
}

// Found by the M4 corpus.

#[test]
fn a_lone_ampersand_or_bar_is_one_error() {
    for src in [
        "bool F(bool a, bool b) => a & b;",
        "bool F(bool a, bool b) => a | b;",
    ] {
        let (file, parse) = parse_file(src);
        assert_eq!(
            parse.iter().map(|d| d.code).collect::<Vec<_>>(),
            ["C0101"],
            "{src}"
        );
        assert_eq!(check_file(&file, src), Vec::new(), "{src}");
    }
}

#[test]
fn a_malformed_number_is_only_a_syntax_error() {
    for src in ["let n = 0x;", "let n = 0b;"] {
        let (file, parse) = parse_file(src);
        assert_eq!(parse.iter().map(|d| d.code).collect::<Vec<_>>(), ["C0103"]);
        assert_eq!(check_file(&file, src), Vec::new(), "{src}");
    }
    assert_eq!(
        codes("let big = 99999999999999999999999999999999999999999999;"),
        ["C0227"]
    );
}

#[test]
fn a_misnamed_argument_says_which_is_missing() {
    let ds = diags(
        "int Area(int width, int height) => width * height;\nlet a = Area(width: 2, heigth: 3);",
    );
    assert_eq!(ds[0].code, "C0205");
    assert_eq!(ds[0].message, "`Area` is missing the argument `height`");
    // Too few arguments still counts them.
    let ds = diags("int Add(int a, int b) => a + b;\nlet x = Add(1);");
    assert_eq!(ds[0].message, "`Add` takes 2 arguments, found 1");
}

#[test]
fn an_if_chain_without_else_is_a_missing_return() {
    let src = "int Sign(int n) {\n    if (n > 0) {\n        return 1;\n    } else if (n < 0) {\n        return -1;\n    }\n}";
    assert_eq!(codes(src), ["C0213"]);
    assert_eq!(
        codes("int A(int n) {\n    if (n > 0) { return 1; }\n}"),
        ["C0213"]
    );
    // With a final `else` it's fine, and so is an `if` expression with both branches.
    assert_eq!(
        codes("int B(bool b) {\n    if (b) { return 1; } else { return 2; }\n}"),
        Vec::<&str>::new()
    );
    assert_eq!(
        codes("int C(int n) {\n    if (n > 0) { 1 } else if (n < 0) { 2 } else { 3 }\n}"),
        Vec::<&str>::new()
    );
}

#[test]
fn an_if_chain_with_values_but_no_else_is_a_missing_return() {
    // Found by the M4 review: with values in every branch, the first fix let this pass.
    let src = "int F(bool b) {\n    if (b) { 1 } else if (!b) { 2 }\n}";
    assert_eq!(codes(src), ["C0213"]);
    let src = "string G(bool b) {\n    if (b) { \"s\" } else if (!b) { 2 }\n}";
    assert_eq!(codes(src), ["C0213"]);
}

#[test]
fn ampersand_recovery_only_between_operands() {
    for src in [
        "bool F(bool a, bool b) => a &&& b;",
        "bool F(bool a, bool b) => a ||| b;",
    ] {
        let (_, parse) = parse_file(src);
        assert_eq!(
            parse.iter().map(|d| d.code).collect::<Vec<_>>(),
            ["C0101"],
            "{src}"
        );
    }
    // Between numbers there is nothing to offer: `&=` is another language's (C0130).
    let (_, parse) = parse_file("var x = 1;\nx &= 2;");
    assert_eq!(parse.iter().map(|d| d.code).collect::<Vec<_>>(), ["C0130"]);
}

/// The hole (C0231) in `src`, which must have exactly one.
fn hole(src: &str) -> cairn_compiler::diag::Hole {
    let ds = diags(src);
    let holes: Vec<_> = ds
        .iter()
        .filter_map(|d| d.hole.as_deref().cloned())
        .collect();
    assert_eq!(holes.len(), 1, "{ds:#?}");
    assert!(ds.iter().all(|d| !d.is_error()), "{ds:#?}");
    holes[0].clone()
}

#[test]
fn a_hole_says_its_type_and_what_in_scope_has_it() {
    let src = "int Far(int a, string s) {\n    let b = a + 1;\n    let t = s;\n    return todo();\n}\nint Other() => 1;\nstring Words() => \"\";\n";
    let h = hole(src);
    assert_eq!(h.ty.as_deref(), Some("int"));
    // Nearest first; the string isn't offered, and neither is the function it's in.
    assert_eq!(h.in_scope, ["b", "a"]);
    assert_eq!(h.functions, ["Other()"]);
}

#[test]
fn a_hole_sees_names_as_they_are_where_it_stands() {
    // The inner `x` hides the outer one, and has the wrong type: neither is offered.
    // `later` is declared after the hole, and `gone` in a block that has ended.
    let src = "int F(int x) {\n    { let gone = 1; }\n    if (x > 0) {\n        let x = \"s\";\n        let y: int = todo();\n        return y;\n    }\n    let later = 2;\n    return later;\n}\n";
    let h = hole(src);
    assert_eq!(h.in_scope, Vec::<String>::new());
    // A static method can't use the fields, or name the type's methods on their own.
    let src = "class C {\n    int n = 0;\n    int Get() => n;\n    static int Zero() => 0;\n    static int Make() => todo();\n}\n";
    let h = hole(src);
    assert_eq!(h.in_scope, Vec::<String>::new());
    assert_eq!(h.functions, Vec::<String>::new());
    let src = "class C {\n    int n = 0;\n    int Get() => n;\n    int Make() => todo();\n}\nlet top = 3;\n";
    let h = hole(src);
    assert_eq!(h.in_scope, ["n", "top"]);
    assert_eq!(h.functions, ["Get()"]);
}

#[test]
fn a_hole_fits_what_would_be_accepted_there() {
    // A record fits where its interface is wanted. An `int` doesn't fit an `int?`: it
    // would need `Some(...)`, so offering it would be offering an error.
    let src = "interface Shape { double Area(); }\nrecord Sq(double S) : Shape { double Area() => S * S; }\nShape Pick(Sq a, int n) => todo();\n";
    let h = hole(src);
    assert_eq!(h.ty.as_deref(), Some("Shape"));
    assert_eq!(h.in_scope, ["a"]);
    let src = "int? Find(int n, string s) => todo();\n";
    assert_eq!(hole(src).in_scope, Vec::<String>::new());
    assert_eq!(
        hole("int? Find(int? m, int n) => todo();\n").in_scope,
        ["m"]
    );
}

#[test]
fn a_hole_with_nothing_to_go_on_says_so() {
    let ds = diags("void F() {\n    let x = todo();\n    x.Anything(1) + x;\n    todo();\n}\n");
    assert_eq!(
        ds.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["C0231", "C0231"]
    );
    assert_eq!(ds[0].hole.as_ref().unwrap().ty, None);
    assert_eq!(
        ds[0].label.as_deref(),
        Some("nothing here says what type it needs")
    );
    assert_eq!(ds[1].label.as_deref(), Some("not written yet"));
    // A generic parameter is a type like any other.
    let h = hole("T First<T>(List<T> xs, T fallback) => todo();\n");
    assert_eq!(h.ty.as_deref(), Some("T"));
    assert_eq!(h.in_scope, ["fallback"]);
}

#[test]
fn a_hole_is_in_the_json_and_a_programs_own_todo_is_not_one() {
    let src = "int F(int a) => todo(\"later\");\n";
    let ds = diags(src);
    let json = ds[0].to_json(&SourceFile::new("f.crn", src));
    assert!(
        json.ends_with(
            ",\"hole\":{\"type\":\"int\",\"inScope\":[\"a\"],\"nearby\":[],\"functions\":[],\"locals\":[{\"name\":\"a\",\"type\":\"int\"}],\"definitions\":[],\"in\":{\"signature\":\"int F(int a)\"}}}"
        ),
        "{json}"
    );
    assert_eq!(ds[0].message, "unfinished code: later");
    // Other messages have no `hole` at all.
    let other = diags("int G() => \"s\";\n");
    assert!(!other[0]
        .to_json(&SourceFile::new("g.crn", ""))
        .contains("hole"));
    assert_eq!(
        codes("int todo() => 1;\nint F() => todo();\n"),
        Vec::<&str>::new()
    );
    assert_eq!(
        codes("int F() {\n    let todo = () => 1;\n    let n = todo();\n    return n;\n}\n"),
        Vec::<&str>::new()
    );
}

#[test]
fn what_the_holes_review_found_stays_fixed() {
    // An operand that never finishes doesn't make nonsense arithmetic acceptable.
    for src in [
        "bool F(bool b) {\n    let a = b + panic(\"x\");\n    return a;\n}\n",
        "string F(string s) => s - panic(\"x\");\n",
    ] {
        assert!(codes(src).contains(&"C0204"), "{src}");
    }
    // A hole is a value of the type wanted, on either side, in a list, behind a minus.
    for src in [
        "int F(int n) {\n    let b = todo() + n;\n    return b;\n}\n",
        "int F() => todo() + todo();\n",
        "int F() {\n    let v: int? = Some(todo());\n    let xs: List<int> = [todo(), 1];\n    let z: int = -todo();\n    return z;\n}\n",
        "void F() {\n    return todo();\n}\n",
        "int F(bool c) {\n    let pick = if (c) { todo() } else { 5 };\n    return pick + 1;\n}\n",
        "int F() {\n    let first = todo()[0];\n    foreach (x in todo()) {}\n    return match todo() { 1 => 2, _ => 3 };\n}\n",
    ] {
        let ds = diags(src);
        assert!(ds.iter().all(|d| d.code == "C0231"), "{src}: {ds:#?}");
    }
    assert_eq!(
        hole("int F(int n) {\n    let b = todo() + n;\n    return b;\n}\n")
            .ty
            .as_deref(),
        Some("int")
    );
    // Where something else has to know the type, it has to be written.
    for src in [
        "let x = todo();\n",
        "let pair = (todo(), 1);\n",
        "void F() {\n    let (a, b) = todo();\n}\n",
        "void F() {\n    for (var i = todo(); i < 3; i += 1) {}\n}\n",
        "void F(List<int> xs) {\n    let ys = xs.Select(x => todo());\n}\n",
    ] {
        assert!(codes(src).contains(&"C0234"), "{src}: {:?}", codes(src));
    }
    // The name being assigned isn't offered to itself; what is one step away is.
    let h = hole("record Item(double Price);\ndouble F(Item item) {\n    var sum = 0.0;\n    sum += todo();\n    return sum;\n}\n");
    assert_eq!(
        (h.in_scope, h.nearby),
        (vec![], vec!["item.Price".to_string()])
    );
    let h = hole("int? F(int n, string s) => todo();\n");
    assert_eq!(h.nearby, ["Some(n)"]);
    // Nothing of an object that isn't built yet.
    let h = hole("class A {\n    int n = todo();\n    int m = 2;\n    int Get() => m;\n}\n");
    assert_eq!((h.in_scope.len(), h.functions.len()), (0, 0));
    // An empty message is no message.
    assert_eq!(
        diags("int F() => todo(\"\");\n")[0].message,
        "unfinished code"
    );
}

// ------------------------------------------------- the security review (December 2026)

#[test]
fn hostile_sizes_are_errors_not_crashes() {
    // [F3] A long run of `?` wrapped the type once each and overflowed the stack when the
    // tree was walked or dropped.
    let optionals = format!("let x: int{} = None;", "?".repeat(300_000));
    let (_, parse) = parse_file(&optionals);
    assert_eq!(parse.iter().map(|d| d.code).collect::<Vec<_>>(), ["C0116"]);
    assert_eq!(codes("let x: int???????? = None;"), Vec::<&str>::new());

    // [F1] `(a, a)` doubles a type: 40 lines of it must not take time or memory.
    let mut doubling = String::from("let a0 = (1, 1);\n");
    for i in 1..40 {
        doubling += &format!("let a{i} = (a{}, a{});\n", i - 1, i - 1);
    }
    let started = std::time::Instant::now();
    assert_eq!(codes(&doubling), ["C0118"]);
    // The same through calls, with no name in between.
    let nested = format!(
        "(T, T) Pair<T>(T x) {{ return (x, x); }}\nlet z = {}1{};",
        "Pair(".repeat(40),
        ")".repeat(40)
    );
    assert_eq!(codes(&nested), ["C0118"]);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));

    // [F8] A file larger than any program is refused before it is read.
    let huge = format!("let s = \"{}\";", "a".repeat(3 * 1024 * 1024));
    let (_, parse) = parse_file(&huge);
    assert_eq!(parse.iter().map(|d| d.code).collect::<Vec<_>>(), ["C0119"]);
}

// ------------------------------------------------- re-review of the security fixes

/// Runs `f` and fails if it takes longer than a hang would: these inputs took from eight
/// seconds to for ever before their fixes.
fn quickly<T>(what: &str, f: impl FnOnce() -> T) -> T {
    let started = std::time::Instant::now();
    let r = f();
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{what} took {:?}",
        started.elapsed()
    );
    r
}

#[test]
fn nothing_is_parsed_twice_at_every_level() {
    // [H1] `if (c) { ... } else 1;` as a statement was read as a block, then again as an
    // expression, at each level of nesting: 30 levels was a thousand million readings.
    let ifs = format!(
        "void F(bool c) {{{}1;{}}}",
        "if (c) { ".repeat(60),
        " } else 1;".repeat(60)
    );
    assert_eq!(
        quickly("nested if/else", || codes(&ifs)),
        Vec::<&str>::new()
    );
    // The same reading twice, for attributes whose arguments hold blocks.
    let attrs = format!(
        "void F() {{{}1;{}}}",
        "[A({ ".repeat(60),
        " })] void G() {}".repeat(60)
    );
    let (_, parse) = quickly("nested attributes", || parse_file(&attrs));
    assert!(
        parse.is_empty(),
        "{:?}",
        parse.iter().map(|d| d.code).collect::<Vec<_>>()
    );
    let open = format!("void F() {{{}}}", "[A({ ".repeat(60));
    quickly("unclosed attributes", || parse_file(&open));
    // What was kept from the first reading is the same tree a second reading gave.
    assert_eq!(
        codes("int F(bool c) { let n = 1; if (c) 1 else 2; return if (c) { n } else { 2 }; }"),
        Vec::<&str>::new()
    );

    // `a<a<a<...` tries each `<` as a type's bracket and reads to the end to find out.
    let angles = format!("void F() {{ let x = a{}; }}", "<a".repeat(40_000));
    let (_, parse) = quickly("a run of `<`", || parse_file(&angles));
    assert_eq!(parse.iter().map(|d| d.code).collect::<Vec<_>>(), ["C0116"]);

    // Chains that went round the limits the others have.
    let tries = format!("void F() {{ let x = await y{}; }}", " ?".repeat(300_000));
    let (_, parse) = quickly("await with a run of `?`", || parse_file(&tries));
    assert_eq!(parse.iter().map(|d| d.code).collect::<Vec<_>>(), ["C0116"]);
    let news = format!("let x = {}Foo();", "new ".repeat(200_000));
    let (_, parse) = quickly("a run of `new`", || parse_file(&news));
    assert!(parse.iter().any(|d| d.code == "C0116"));
}

#[test]
fn a_file_of_errors_lists_the_first_two_hundred() {
    use cairn_compiler::db::{Database, MAX_DIAGNOSTICS};
    // [H4] 40,000 errors on one line cost the line's length each: gigabytes of text.
    let src = format!("let xs = [{}];", "null, ".repeat(40_000));
    let mut db = Database::new();
    db.set_file("a.crn", src.as_str());
    let diags = quickly("40,000 errors", || db.diagnostics("a.crn"));
    assert_eq!(diags.len(), MAX_DIAGNOSTICS + 1);
    let last = diags.last().unwrap();
    assert_eq!(last.code, "C0120");
    assert!(last.is_error());
    assert!(
        last.message.starts_with("398")
            && last
                .message
                .ends_with(" more errors in this file not shown"),
        "{}",
        last.message
    );
    let file = SourceFile::new("a.crn", src.as_str());
    let text: String = quickly("printing them", || {
        diags.iter().map(|d| d.render(&file)).collect()
    });
    assert!(text.len() < 200_000, "{} bytes", text.len());
    // The part of the long line that is shown has the mark under the right word.
    let shown = diags[100].render(&file);
    let lines: Vec<&str> = shown.lines().collect();
    let (code, marks) = (lines[3], lines[4]);
    assert!(code.contains('…') && code.chars().count() < 200, "{code}");
    let at = marks.find('^').unwrap();
    let under: String = code
        .chars()
        .skip(marks[..at].chars().count())
        .take(4)
        .collect();
    assert_eq!(under, "null", "{shown}");

    // A short line is printed as it always was.
    let short = diags_of_db("let name: string? = null;");
    assert!(
        short.contains(" 1 | let name: string? = null;\n   |                     ^^^^ "),
        "{short}"
    );
}

fn diags_of_db(src: &str) -> String {
    let mut db = cairn_compiler::db::Database::new();
    db.set_file("a.crn", src);
    let file = SourceFile::new("a.crn", src);
    db.diagnostics("a.crn")
        .iter()
        .map(|d| d.render(&file))
        .collect()
}

#[test]
fn copies_of_generic_code_are_counted() {
    // [H2] Two different larger types each time: every type stays small and the copies
    // double at each level, so the build never ended.
    let src = "T Grow<T>(T x, int n) {\n    if (n == 0) {\n        return x;\n    }\n    let a = Grow<(T, int)>((x, 1), n - 1);\n    let b = Grow<(int, T)>((1, x), n - 1);\n    return x;\n}\n\nlet z = Grow<int>(1, 3);\n";
    assert_eq!(codes(src), Vec::<&str>::new());
    let mut db = cairn_compiler::db::Database::new();
    db.set_file("a.crn", src);
    let Err(diags) = quickly("the build", || db.build("a.crn")) else {
        panic!("this can't be built");
    };
    assert!(diags.iter().all(|d| d.code == "C0301"));
}

#[test]
fn large_types_and_large_matches_have_a_budget() {
    // [H5] A type just under the limit, used hundreds of times, cost as much as one far
    // over it: the file's large types are added up.
    let mut src = String::from("let a0 = (1, 1);\n");
    for i in 1..8 {
        src += &format!("let a{i} = (a{}, a{});\n", i - 1, i - 1);
    }
    // `a7` has 511 parts: allowed once, and a few times.
    assert_eq!(
        codes(&format!("{src}let b = a7;\nlet c = a7;")),
        Vec::<&str>::new()
    );
    for i in 0..3000 {
        src += &format!("let b{i} = a7;\n");
    }
    assert_eq!(
        quickly("many uses of a large type", || codes(&src)),
        ["C0118"]
    );

    // [H6] n values matched by arms that each name one of them: 2ⁿ combinations.
    let n = 18;
    let row = |at: usize, what: &str, last: &str| {
        let mut cells = vec!["_"; n];
        cells[at] = what;
        cells[n - 1] = last;
        format!("        ({}) => 1,\n", cells.join(", "))
    };
    let mut arms = String::new();
    for i in 0..n - 1 {
        arms += &row(i, "true", "true");
        arms += &row(i, "false", "true");
    }
    let src = format!(
        "int F(({}) t) {{\n    return match t {{\n{arms}        _ => 0,\n    }};\n}}",
        vec!["bool"; n].join(", ")
    );
    let found = quickly("a match of 2^18 combinations", || codes(&src));
    assert!(found.contains(&"C0118"), "{found:?}");
    // An ordinary match is nowhere near it, and the count starts again for each file.
    assert_eq!(
        codes("int F((bool, bool) t) => match t { (true, _) => 1, (false, true) => 2, (false, false) => 3 };"),
        Vec::<&str>::new()
    );
}

#[test]
fn a_very_long_string_is_an_error_not_a_broken_build() {
    // A 200,000-byte literal passed the check and then failed the build with an internal
    // error: WebAssembly's limit on a name, met too late.
    let src = format!("let s = \"{}\";", "a".repeat(200_000));
    let (_, parse) = parse_file(&src);
    assert_eq!(parse.iter().map(|d| d.code).collect::<Vec<_>>(), ["C0116"]);
    let src = format!("let s = \"{}\";\nConsole.Print(s);", "a".repeat(60_000));
    assert_eq!(codes(&src), Vec::<&str>::new());
    let mut db = cairn_compiler::db::Database::new();
    db.set_file("a.crn", src.as_str());
    assert!(db.build("a.crn").is_ok());
}
