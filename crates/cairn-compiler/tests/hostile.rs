//! Source written to hold the compiler up (Phase 5's security audit, finding 5-1): each of
//! these once took from seconds to for ever, or all the memory there was. A code-mode host
//! checks programs a model wrote, so a slow check is a server that has stopped.

use cairn_compiler::check::{analyze, check_file};
use cairn_compiler::codegen;
use cairn_compiler::sql::{check_query, Migration, Part, Schema};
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

/// What a tool counts as is what every function it reaches does (Phase 6's audit, 6-3), which
/// was followed once for each tool.
#[test]
fn thousands_of_tools_that_call_each_other() {
    let source = String::from("using Std.Agents;\n")
        + &lines(3_000, |i| {
            format!(
                "/// Tool {i}.\n[Tool]\nint T{i}(int n) => if (n < 1) 0 else T{}(n - 1);",
                (i + 1) % 3_000
            )
        })
        + "let all: List<Tool> = [T0, T1];\n";
    assert_eq!(built("tools in a ring", &source), Ok(()));
}

/// Whose a table's rows are was found anew, from one table to the next, for each table after
/// each migration: 31 s. And a deleted row takes others with it, table after table.
#[test]
fn an_owner_found_through_hundreds_of_tables() {
    let tables = lines(400, |i| {
        match i {
        0 => "create table t0 (id integer primary key, who text not null) strict;".into(),
        _ => format!("create table t{i} (id integer primary key, up integer not null references t{} (id) on delete cascade) strict;", i - 1),
    }
    });
    let owners = lines(400, |i| match 399 - i {
        0 => "-- owned: t0.who by Customer".into(),
        i => format!("-- owned: t{i}.up through t{}", i - 1),
    });
    let mut texts = vec![tables + &owners];
    texts.extend((0..200).map(|i| format!("create index i{i} on t0 (who, id);")));
    let migrations: Vec<Migration> = texts
        .iter()
        .enumerate()
        .map(|(i, text)| Migration {
            number: i as u32 + 1,
            name: "m",
            text,
        })
        .collect();
    let start = Instant::now();
    let schema = Schema::from_migrations(&migrations).expect("a schema");
    for _ in 0..200 {
        let gone = [Part::Text("delete from t0 where who = "), Part::Hole];
        // Each of the rest is the same one's, so the table that is named is all there is.
        assert_eq!(check_query(&schema, &gone).expect("SQL").owned.len(), 1);
    }
    let took = start.elapsed();
    assert!(took < LIMIT, "owners through 400 tables: {took:?}");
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

/// What the build says of `source`, checked and built within the limit.
fn built(what: &str, source: &str) -> Result<(), Vec<(&'static str, String)>> {
    let start = Instant::now();
    let (file, diags) = parse_file(source);
    assert!(diags.is_empty(), "{what}: {:?}", diags[0].message);
    let analysis = analyze(&file, source);
    let wrong = analysis.diags.iter().find(|d| d.is_error());
    assert!(wrong.is_none(), "{what}: {:?}", wrong.unwrap().message);
    let made = codegen::compile(&file, &analysis);
    let took = start.elapsed();
    assert!(took < LIMIT, "{what}: {took:?} for {} bytes", source.len());
    made.map(|_| ())
        .map_err(|e| e.into_iter().map(|d| (d.code, d.message)).collect())
}

/// Each was compared with every one before it: an enum of 80,000 cases took 18 s in a
/// release build (the security review of 23 December 2026), and many minutes in this one.
#[test]
fn a_type_of_very_many_members() {
    let n = 40_000;
    for (what, source) in [
        (
            "cases",
            format!("enum E {{ {} }}", list(n, |i| format!("A{i}"))),
        ),
        (
            "cases with data",
            format!("enum E {{ {} }}", list(n, |i| format!("A{i}(int X)"))),
        ),
        (
            "fields",
            format!("record R({});", list(n, |i| format!("int F{i}"))),
        ),
        (
            "parameters",
            format!("int F({}) => 1;", list(n, |i| format!("int a{i}"))),
        ),
        (
            "methods",
            format!(
                "class C {{\n{}}}",
                lines(n / 2, |i| format!("public int M{i}() => 1;"))
            ),
        ),
        (
            "extended",
            format!(
                "record R(int X);\n{}",
                lines(n / 4, |i| format!("extend R {{ public int M{i}() => 1; }}"))
            ),
        ),
        (
            "types extended",
            lines(n / 4, |i| {
                format!("record R{i}(int X);\nextend List<R{i}> {{ public int M() => 1; }}")
            }),
        ),
    ] {
        assert_eq!(checked(what, &source), [""; 0], "{what}");
    }
    for (what, source) in [
        (
            "cases",
            format!("enum E {{ {} }}", list(n, |i| format!("A{}", i / 2))),
        ),
        (
            "parameters",
            format!("int F({}) => 1;", list(n, |i| format!("int a{}", i / 2))),
        ),
        (
            "members",
            format!(
                "class C {{\n{}}}",
                lines(n, |i| format!("public int M{} = 1;", i / 2))
            ),
        ),
    ] {
        let codes = checked(what, &source);
        assert!(
            codes.len() >= 200 && codes.iter().all(|c| *c == "C0211"),
            "{what} twice: {codes:?}"
        );
    }
}

/// An engine takes 1,000 parameters and 10,000 fields, and a record's constructor takes each
/// of its fields as a parameter. More gave an internal error (C0399),
/// which tells whoever wrote it to report a bug.
#[test]
fn more_parameters_or_fields_than_an_engine_takes_are_refused_by_the_build() {
    let ints = |n: usize, name: &str| list(n, |i| format!("int {name}{i}"));
    let ones = |n: usize| list(n, |_| "1".into());
    let call = |n: usize| {
        format!(
            "int F({}) => a0;\nConsole.Print(F({}));\n",
            ints(n, "a"),
            ones(n)
        )
    };
    let method = |n: usize| {
        format!(
            "class C {{ public int M({}) => a0; }}\nConsole.Print(C().M({}));\n",
            ints(n, "a"),
            ones(n)
        )
    };
    let made = |n: usize| {
        format!(
            "class C {{ C({}) {{ }} }}\nlet c = C({});\n",
            ints(n, "a"),
            ones(n)
        )
    };
    let lambda = |n: usize| format!("let f = ({}) => a0;\nConsole.Print(1);\n", ints(n, "a"));
    let record = |n: usize| format!("record R({});\nConsole.Print(1);\n", ints(n, "F"));
    let case = |n: usize| format!("enum E {{ A({}), B }}\nlet e = E.B;\n", ints(n, "F"));
    let class = |n: usize| {
        format!(
            "class C {{ {} }}\nlet c = C();\n",
            lines(n, |i| format!("int F{i} = 0;"))
        )
    };
    let tuple = |n: usize| format!("let t = ({});\n", ones(n));
    for (what, most, of, says) in [
        (
            "a function",
            1_000,
            &call as &dyn Fn(usize) -> String,
            "this many parameters",
        ),
        ("a method", 999, &method, "this many parameters"),
        ("a constructor", 1_000, &made, "this many parameters"),
        ("a record", 1_000, &record, "this many fields"),
        ("a case", 9_999, &case, "this many fields"),
        ("a class", 10_000, &class, "this many fields"),
    ] {
        assert_eq!(built(what, &of(most)), Ok(()), "{what} of {most}");
        for more in [most + 1, 3 * most] {
            let errors = built(what, &of(more)).expect_err(what);
            assert_eq!(errors.len(), 1, "{what} of {more}: {errors:?}");
            assert_eq!(errors[0].0, "C0301", "{what} of {more}: {errors:?}");
            assert!(errors[0].1.contains(says), "{what} of {more}: {errors:?}");
        }
    }
    // A lambda or a tuple this wide has too large a type to check in the first place.
    for source in [lambda(1_100), tuple(10_100)] {
        assert_eq!(checked("a wide expression", &source), ["C0118"]);
    }
    assert_eq!(built("a lambda", &lambda(900)), Ok(()));
    // What a lambda holds is fields too, which nothing in the program declares.
    let holds = |n: usize| {
        format!(
            "int F() {{\n{}let f = () => {{\nvar sum = 0;\n{}return sum;\n}};\nreturn f();\n}}\nConsole.Print(F());\n",
            lines(n, |i| format!("let v{i} = {i};")),
            lines(n, |i| format!("sum += v{i};"))
        )
    };
    assert_eq!(built("a lambda that holds many", &holds(900)), Ok(()));
    let errors = built("a lambda that holds too many", &holds(10_100)).expect_err("too many");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].0, "C0301", "{errors:?}");
}

/// Each statement that deletes asks what falls on others' rows with it, and each of these keys
/// has to be followed to say so (Phase 7's audit, 7-3).
#[test]
fn thousands_of_statements_over_thousands_of_foreign_keys() {
    let key = |i: usize, j: usize| {
        let to = (i * 7 + j) % (i + 1);
        format!(
            "foreign key (own, a) references t{to} (own, a) on delete cascade on update cascade"
        )
    };
    let table = |i: usize, keys: &str| {
        format!("create table t{i} (id integer primary key, own integer not null, a integer, unique (own, a){keys}) strict;\n-- owned: t{i}.own by Customer")
    };
    let text = table(0, "")
        + "\n"
        + &lines(400, |i| {
            table(i + 1, &format!(", {}", list(6, |j| key(i, j))))
        });
    let migration = Migration {
        number: 1,
        name: "0001-tables",
        text: &text,
    };
    let schema = Schema::from_migrations(&[migration]).unwrap();
    let start = Instant::now();
    for i in 0..4_000 {
        let sql = match i % 2 {
            0 => format!("delete from t{} where own = ", i % 5),
            _ => format!("update t{} set a = {i} where own = ", i % 5),
        };
        let parts = [Part::Text(&sql), Part::Hole];
        assert_eq!(check_query(&schema, &parts).unwrap().owned.len(), 1);
    }
    let took = start.elapsed();
    assert!(took < LIMIT, "{took:?} for 4,000 statements");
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
