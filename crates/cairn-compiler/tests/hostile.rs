//! Source written to hold the compiler up (Phase 5's security audit, finding 5-1): each of
//! these once took from seconds to for ever, or all the memory there was. A code-mode host
//! checks programs a model wrote, so a slow check is a server that has stopped.

use cairn_compiler::check::{analyze, check_file};
use cairn_compiler::codegen;
use cairn_compiler::syntax::parse_file;
use std::fmt::Write;
use std::time::{Duration, Instant};

/// Far more than any of them takes in a debug build, and far less than any took before.
const LIMIT: Duration = Duration::from_secs(20);

fn lines(n: usize, line: impl Fn(usize) -> String) -> String {
    (0..n).fold(String::new(), |mut s, i| {
        writeln!(s, "{}", line(i)).unwrap();
        s
    })
}

fn list(n: usize, item: impl Fn(usize) -> String) -> String {
    (0..n).map(item).collect::<Vec<_>>().join(", ")
}

/// The codes of the errors in `source`, checked within the limit.
fn checked(what: &str, source: &str) -> Vec<&'static str> {
    let start = Instant::now();
    let (file, mut diags) = parse_file(source);
    if diags.is_empty() {
        diags = check_file(&file, source);
    }
    let took = start.elapsed();
    assert!(
        took < LIMIT,
        "{what}: {took:?} to check {} bytes",
        source.len()
    );
    diags
        .iter()
        .filter(|d| d.is_error())
        .map(|d| d.code)
        .collect()
}

#[test]
fn names_too_long_to_suggest_for() {
    let long = "a".repeat(200_000);
    let source = format!("let {long}a = 1;\nConsole.Print({long}b);\n");
    assert_eq!(checked("two long names", &source), ["C0202"]);
}

#[test]
fn thousands_of_misspelt_names() {
    let source = lines(8_000, |i| format!("let variable{i} = {i};"))
        + &lines(8_000, |i| format!("Console.Print(variablx{i});"));
    let codes = checked("misspelt names", &source);
    assert!(codes.len() > 200 && codes.iter().all(|c| *c == "C0202"));
}

#[test]
fn a_file_of_nothing_but_errors() {
    let source = format!("let a = 1; {}", "b; ".repeat(100_000));
    assert!(checked("errors", &source).len() > 200);
}

#[test]
fn thousands_of_type_parameters() {
    let source = format!(
        "record R<{}>({});\nlet r = R({});\n",
        list(3_000, |i| format!("T{i}")),
        list(3_000, |i| format!("T{i} F{i}")),
        list(3_000, |_| "1".into())
    );
    assert!(checked("type parameters", &source).contains(&"C0116"));
}

#[test]
fn an_enum_of_thousands_of_cases() {
    let source = format!(
        "enum E {{ {} }}\nlet e = E.A0(1);\nConsole.Print(match e {{ {} }});\n",
        list(2_000, |i| format!("A{i}(int X)")),
        list(2_000, |i| format!("E.A{i}(x) => x"))
    );
    assert_eq!(checked("an enum's cases", &source), [""; 0]);
}

/// Each block was read once for each of its variables: 90,000 took 137 s, and ended in an
/// internal error, since an engine takes 50,000.
#[test]
fn a_function_of_too_many_variables_is_refused_by_the_build() {
    let of = |n: usize| {
        let source = format!(
            "void F() {{\n{}}}\nF();\n",
            lines(n, |i| format!("let v{i} = {i};"))
        );
        let start = Instant::now();
        let (file, _) = parse_file(&source);
        let made = codegen::compile(&file, &analyze(&file, &source));
        assert!(start.elapsed() < LIMIT, "{n}: {:?}", start.elapsed());
        made
    };
    assert!(of(45_000).is_ok());
    let errors = of(60_000).expect_err("too many variables");
    assert_eq!(errors[0].code, "C0301");
    assert!(
        errors[0].message.contains("this many variables"),
        "{}",
        errors[0].message
    );
}

#[test]
fn a_thousand_copies_of_a_long_function_are_refused_by_the_build() {
    let mut source = String::new();
    for i in 0..10 {
        let next = i + 1;
        source += &format!("int F{i}<T>(T x) {{ return F{next}((x, 1)) + F{next}((x, true)); }}\n");
    }
    source += &format!(
        "int F10<T>(T x) {{ var a = 1;\n{}return a; }}\nConsole.Print(F0(1));\n",
        "a = a * 3 + 1;\n".repeat(3_800)
    );
    let start = Instant::now();
    let (file, _) = parse_file(&source);
    let errors = codegen::compile(&file, &analyze(&file, &source)).expect_err("too much code");
    assert!(
        errors[0].message.contains("this much code"),
        "{}",
        errors[0].message
    );
    assert!(start.elapsed() < LIMIT);
}

#[test]
fn a_type_of_ever_larger_copies_is_refused_by_the_build() {
    let source =
        "record P<T>(List<P<(T, T)>> Next, T V);\nlet p = P([], 1);\nConsole.Print(p.V);\n";
    let start = Instant::now();
    let (file, _) = parse_file(source);
    let errors =
        codegen::compile(&file, &analyze(&file, source)).expect_err("no end of types to make");
    assert!(
        errors[0].message.contains("ever larger copies"),
        "{}",
        errors[0].message
    );
    assert!(start.elapsed() < LIMIT);
}

/// Each type here holds three larger ones of itself, so there is no end of types to look into.
#[test]
fn records_of_ever_more_types_of_themselves() {
    let records = |n| {
        lines(n, |i| {
            format!(
                "record P{i}<A>(A X, P{i}<(A, int)>? L, P{i}<(A, string)>? R, P{i}<(A, bool)>? S);"
            )
        })
    };
    checked("four such records", &records(4));
    assert!(checked("four hundred", &records(400)).contains(&"C0118"));
    // As keys, and each written with another type.
    let keys = lines(200, |i| {
        format!("enum K{i}<A> {{ N, L(K{i}<(A, int)> X), R(K{i}<(A, string)> X), S(K{i}<(A, bool)> X) }}\nrecord M{i}(Map<K{i}<int>, int> X);")
    });
    checked("as keys of maps", &keys);
    let names = ["int", "string", "bool", "long", "double", "byte"];
    let written = lines(1_296, |i| {
        let t = |by: usize| names[i / by % 6];
        format!(
            "void F{i}(P0<(({}, {}), ({}, {}))> p) {{ }}",
            t(1),
            t(6),
            t(36),
            t(216)
        )
    });
    checked("in many signatures", &(records(1) + &written));
    // Each of the types looked into asks about keys, and each of those looks into as many.
    let maps = format!(
        "record K<T>(K<(T, int)>? A, K<(int, T)>? B, K<(T, T)>? C);\nrecord M<T>(M<(T, int)>? A, M<(int, T)>? B, {});\nvoid Go(M<int> m) {{ }}\n",
        list(40, |i| format!("Map<K<(T, int, int, int)>, int> F{i}"))
    );
    assert!(checked("maps in types without end", &maps).contains(&"C0118"));
}
