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
    let src = "uses Net;\nlet r = await Http.Get(\"https://example.com\");\nConsole.Print(Math.Sqrt(2.0));";
    assert_eq!(codes(src), Vec::<&str>::new());
}
