//! The schemas themselves (`tests/schemas/*.json`), what is refused and how it is said
//! (`refused.txt`), and that a schema and `Json.Read` agree about the values that fit
//! (`agree.mjs`). `CAIRN_BLESS=1` rewrites the expected files; read the diff.

use crate::check::{analyze, Analysis};
use crate::codegen;
use crate::diag::{Diagnostic, Span};
use crate::schema::{of, Docs};
use crate::syntax::ast::File;
use crate::syntax::parse_file;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A namespace only these tests have, which asks for a type and reads the answer as
/// `Std.Ai` does. A type that isn't a record is asked for as `{"value": ...}` and taken out.
pub(crate) const LIBRARY: &str = r#"
using Std.Json;

record Answered<T>(T Value);

public opaque record SchemaTest() {
    public static string Of<T>() => SchemaTest.Asked<T>();

    // `Of` calls this so that `T` is passed on once more, as a retry's helper would.
    static string Asked<T>() => Host.JsonSchema<T>();

    public static Result<T, JsonError> Read<T>(string text) {
        if (!Host.JsonWrapped<T>()) {
            return Host.JsonRead<T>(text, true);
        }
        return match Host.JsonRead<Answered<T>>(text, true) {
            Ok(answered) => Ok(answered.Value),
            Err(why) => Err(why),
        };
    }

    public static bool Wrapped<T>() => Host.JsonWrapped<T>();
}
"#;

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/schemas")
}

fn file(name: &str) -> String {
    std::fs::read_to_string(dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// What `//@` lines of a file say, and the file with nothing else changed.
fn listed(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|l| l.strip_prefix("//@ "))
        .collect()
}

/// Whether `got` is what the file `name` holds; with `CAIRN_BLESS=1`, it now does.
fn golden(name: &str, got: &str) {
    if std::env::var("CAIRN_BLESS").is_ok_and(|v| v == "1") {
        std::fs::write(dir().join(name), got).unwrap();
    }
    assert_eq!(got, file(name), "{name}");
}

fn checked(src: &str) -> (File, Analysis) {
    let (file, diags) = parse_file(src);
    assert!(diags.is_empty(), "{diags:?}");
    let analysis = analyze(&file, src);
    (file, analysis)
}

fn errors(a: &Analysis) -> Vec<&Diagnostic> {
    a.diags.iter().filter(|d| d.is_error()).collect()
}

/// A program that opens the test's namespace and says `src`, and what is wrong with it.
fn refused(src: &str) -> Vec<(String, String)> {
    let (_, a) = checked(&format!("using Std.SchemaTest;\n{src}"));
    errors(&a)
        .iter()
        .map(|d| {
            let notes = d.notes.join("; ");
            (d.code.to_string(), format!("{}\n    {notes}", d.message))
        })
        .collect()
}

/// `asked.crn` with a function for each type it lists: `Schema3()`, `Read3(text)`, which
/// gives what it read as JSON again or why it couldn't, and `Wrapped3()`.
fn asked() -> (Vec<(String, String)>, String) {
    let types = file("asked.crn");
    let list: Vec<(String, String)> = listed(&types)
        .iter()
        .map(|l| l.split_once(": ").expect("`name: Type`"))
        .map(|(n, t)| (n.to_string(), t.to_string()))
        .collect();
    let mut src = format!("using Std.Json;\nusing Std.SchemaTest;\n{types}");
    for (i, (_, t)) in list.iter().enumerate() {
        src.push_str(&format!(
            "public string Schema{i}() => SchemaTest.Of<{t}>();\n\
             public bool Wrapped{i}() => SchemaTest.Wrapped<{t}>();\n\
             public string Read{i}(string text) => match SchemaTest.Read<{t}>(text) {{\n\
             \x20   Ok(value) => \"OK \" + Json.Write(value),\n\
             \x20   Err(why) => $\"ERR {{why.Path}} {{why.Wanted}} {{why.Found}}\",\n}};\n"
        ));
    }
    (list, src)
}

#[test]
fn each_schema_is_the_one_on_file() {
    let (list, src) = asked();
    assert!(list.len() >= 25);
    let (file, a) = checked(&src);
    assert!(errors(&a).is_empty(), "{:?}", errors(&a));
    let docs = Docs::of(&file);
    for (i, (name, t)) in list.iter().enumerate() {
        let call = format!("SchemaTest.Of<{t}>()");
        let line = src.find(&format!("Schema{i}()")).unwrap();
        let at = line + src[line..].find(&call).unwrap();
        let given = a.types.call_args(Span::new(at, at + call.len()));
        let t = &given.unwrap_or_else(|| panic!("no type for {call}"))[0];
        let text = of(t, &a.syms, &docs).unwrap_or_else(|no| panic!("{name}: {no:?}"));
        golden(&format!("{name}.json"), &format!("{text}\n"));
        assert_eq!(text, of(t, &a.syms, &docs).unwrap(), "the same each time");
        // One that no comment changes the shape of, as the checker sees it.
        assert!(of(t, &a.syms, &Docs::default()).is_ok());
    }
}

#[test]
fn what_no_model_can_be_asked_for_says_where_and_what_instead() {
    let types = file("refused.crn");
    let (head, rest) = types.split_once("using Std.Time;\n").unwrap();
    let mut said = String::new();
    for t in listed(&types) {
        let got = refused(&format!(
            "using Std.Time;\n{rest}\nlet s = SchemaTest.Of<{t}>();\n"
        ));
        assert_eq!(got.len(), 1, "{t}: {got:?}");
        assert_eq!(got[0].0, "C0306", "{t}: {got:?}");
        said.push_str(&format!("{}\n\n", got[0].1));
    }
    assert!(head.starts_with("//"));
    golden("refused.txt", &said);
}

/// A type parameter of the program's own isn't a type yet, as it isn't for `Json.Read`.
#[test]
fn a_type_has_to_be_known_at_the_call() {
    let got = refused("string Mine<T>() => SchemaTest.Of<T>();\nlet s = Mine<int>();\n");
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got[0].1.contains("a model can't be asked for a `T`"),
        "{got:?}"
    );
}

/// The type is written at the call. One worked out from where the answer goes would be known
/// too late to be refused here, and a program that checks has to build.
#[test]
fn the_type_has_to_be_written() {
    for src in [
        "let s = SchemaTest.Of();\n",
        "match SchemaTest.Read(\"1\") { Ok(_) => {}, Err(_) => {} }\n",
        "using Std.Json;\nlet r: Result<Map<string, int>, JsonError> = SchemaTest.Read(\"1\");\n",
    ] {
        let got = refused(src);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].0, "C0306");
        assert!(got[0].1.contains("doesn't say what the model"), "{got:?}");
    }
}

/// A field whose type doesn't exist is one error, not two.
#[test]
fn a_type_already_wrong_is_said_once() {
    let got = refused("record A(Nope X);\nlet s = SchemaTest.Of<A>();\n");
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].0, "C0201");
}

/// `Host` is the standard library's: a program that names it is told there is no such name.
#[test]
fn a_program_cant_ask_the_compiler_for_a_schema() {
    for call in ["Host.JsonSchema<int>()", "Host.JsonWrapped<int>()"] {
        let got = refused(&format!("let s = {call};\n"));
        assert!(!got.is_empty(), "{call}");
        assert!(got.iter().all(|(code, _)| code == "C0202"), "{got:?}");
    }
}

/// A `Patch` or a `Secret` of the program's own is a type like any other.
#[test]
fn the_languages_names_can_be_the_programs() {
    let src = "record Patch(int Lines);\nrecord Secret(string Riddle);\nrecord Both(Patch P, Secret S);\nlet s = SchemaTest.Of<Both>();\n";
    assert_eq!(refused(src), Vec::new());
}

/// Nothing is written out past the limits, however few lines ask for it: each of these is
/// refused as soon as it is over, and none by its comments.
#[test]
fn a_schema_has_a_largest_size() {
    // Nine levels of six: ten million records.
    let mut wide = String::from("record W9(int N);\n");
    for i in (0..9).rev() {
        let next = format!("W{}", i + 1);
        wide.push_str(&format!(
            "record W{i}({next} A, {next} B, {next} C, {next} D, {next} E, {next} F);\n"
        ));
    }
    let got = refused(&format!("{wide}let s = SchemaTest.Of<W0>();\n"));
    assert_eq!(got.len(), 1);
    assert!(got[0].1.contains("goes past 100000 characters"), "{got:?}");

    let cases = |n: usize, long: usize| {
        let names: Vec<String> = (0..n)
            .map(|i| format!("C{i}{}", "x".repeat(long)))
            .collect();
        format!("enum Many {{ {} }}\n", names.join(", "))
    };
    let ask = |many: String, t: &str| {
        refused(&format!(
            "{many}record Two(Many A, Many B);\nlet s = SchemaTest.Of<{t}>();\n"
        ))
    };
    assert_eq!(ask(cases(1000, 0), "Many"), Vec::new());
    assert!(ask(cases(1001, 0), "Many")[0].1.contains("too many cases"));
    // Counted wherever it is used.
    assert!(ask(cases(600, 0), "Two")[0].1.contains("too many cases"));
    assert!(ask(cases(251, 60), "Many")[0].1.contains("too many cases"));

    // A comment on each of 300 fields, together well past the limit, changes nothing.
    let fields: Vec<String> = (0..300)
        .map(|i| format!("/// {}\nint F{i}", "word ".repeat(150)))
        .collect();
    let src = format!(
        "using Std.SchemaTest;\nrecord Long({});\nConsole.Print(SchemaTest.Of<Long>());\n",
        fields.join(",\n")
    );
    let (file, a) = checked(&src);
    assert!(errors(&a).is_empty());
    codegen::compile(&file, &a).unwrap_or_else(|e| panic!("{e:?}"));
}

/// In a project, a type and what is said of it come from another file, under its full name,
/// and an edit to the comment alone changes the schema.
/// A record of 1,000 fields that 500 questions ask for, 27 KB of source, held the compiler for
/// more than a minute: each question made the schema again, comparing every two names (Phase
/// 6's security audit, 6-2).
#[test]
fn a_large_type_asked_for_often_is_made_once() {
    let fields: Vec<String> = (0..1000).map(|i| format!("int F{i}")).collect();
    let mut src = format!("using Std.Ai;\nrecord R({});\n", fields.join(", "));
    for i in 0..500 {
        src += &format!("async void Q{i}() uses Llm {{ let r = await Llm.Ask<R>(\"\"); }}\n");
    }
    let start = std::time::Instant::now();
    let (_, a) = checked(&src);
    assert!(start.elapsed().as_secs() < 20, "took {:?}", start.elapsed());
    assert!(errors(&a).is_empty(), "{:?}", errors(&a));
}

/// What was made is used again only where it fits: the limits count every place a type is
/// written, and a refusal says the same however often it is asked for.
#[test]
fn a_type_made_once_counts_wherever_it_is_used() {
    let types = "using Std.Ai;\nrecord In(int? A, int? B, int? C, int? D);\n\
                 record Fits(In A, In B, In C, In D);\nrecord Over(In A, In B, In C, In D, In E);\n\
                 record L1(List<List<List<int>>> A);\nrecord L2(List<List<L1>> A);\n\
                 record L3(List<L2> A);\nrecord L4(List<L3> A);\nrecord L5(int N, L4 B);\n";
    let ask = |t: &str, i: usize| {
        format!("async void Q{i}() uses Llm {{ let r = await Llm.Ask<{t}>(\"\"); }}\n")
    };
    let said = |list: &[&str]| -> Vec<String> {
        let asked: Vec<String> = list.iter().enumerate().map(|(i, t)| ask(t, i)).collect();
        let (_, a) = checked(&(types.to_string() + &asked.concat()));
        errors(&a).iter().map(|d| d.message.clone()).collect()
    };
    for (alone, after) in [
        ("Over", ["In", "Fits"]),
        ("L4", ["L2", "L3"]),
        ("L5", ["L1", "L3"]),
    ] {
        assert!(said(&after).is_empty(), "{:?}", said(&after));
        let once = said(&[alone]);
        assert_eq!(once.len(), 1, "{alone}: {once:?}");
        let [a, b] = after;
        assert_eq!(said(&[a, b, alone, alone]), [once.clone(), once].concat());
    }
}

#[test]
fn a_projects_types_keep_their_comments() {
    use crate::db::Database;
    let mut db = Database::new();
    let member = |path: &str, namespace: &str, role| crate::project::Member {
        path: path.into(),
        namespace: namespace.into(),
        role,
        package: 0,
    };
    db.set_project(crate::project::Layout {
        root: "Acme".into(),
        members: vec![
            member("src/main.crn", "Acme", crate::project::Role::Entry),
            member(
                "src/orders/order.crn",
                "Acme.Orders",
                crate::project::Role::Source,
            ),
        ],
        ..Default::default()
    });
    db.set_file(
        "src/main.crn",
        "using Acme.Orders;\nusing Std.SchemaTest;\n\nConsole.Print(SchemaTest.Of<Order>());\n",
    );
    for said in ["What was bought.", "What was sold."] {
        db.set_file(
            "src/orders/order.crn",
            format!("/// {said}\npublic record Order(\n    /// In cents.\n    int Total);\n"),
        );
        let (wasm, _) = db.build_project(false).unwrap_or_else(|e| panic!("{e:?}"));
        let text = String::from_utf8_lossy(&wasm);
        assert!(text.contains(said), "{said}");
        assert!(text.contains("In cents."));
    }
}

fn node() -> Option<String> {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let major = Command::new(&node).arg("--version").output().ok()?;
    let version = String::from_utf8_lossy(&major.stdout).into_owned();
    let major: u32 = version
        .trim_start_matches('v')
        .split('.')
        .next()?
        .parse()
        .ok()?;
    if major >= 22 {
        return Some(node);
    }
    None
}

/// The schema a program is given is the one on file; every value made from a schema is one
/// `Json.Read` takes and writes back; and one that breaks it is one `Json.Read` refuses.
/// Where the two differ on purpose, `agree.mjs` holds each to its side.
#[test]
fn the_schema_and_the_reader_agree() {
    let (list, src) = asked();
    let (file, a) = checked(&src);
    let wasm = codegen::compile(&file, &a).unwrap_or_else(|e| panic!("{e:?}"));
    let Some(node) = node() else {
        let must = std::env::var("CAIRN_REQUIRE_NODE").is_ok_and(|v| v == "1");
        assert!(
            !must,
            "CAIRN_REQUIRE_NODE=1 but Node.js 22+ isn't available"
        );
        return;
    };
    let work = std::env::temp_dir().join(format!("cairn-schema-test-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("p.wasm"), &wasm).unwrap();
    std::fs::write(work.join("p.mjs"), codegen::loader_js("p.wasm")).unwrap();
    std::fs::copy(dir().join("agree.mjs"), work.join("agree.mjs")).unwrap();
    let names: Vec<&str> = list.iter().map(|(n, _)| n.as_str()).collect();
    let out = Command::new(node)
        .arg(work.join("agree.mjs"))
        .arg(dir())
        .arg(names.join(","))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&work);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    // How many values were tried, and of which kinds.
    println!("{stdout}");
    assert!(out.status.success(), "{stdout}{stderr}");
    assert!(
        stdout.ends_with("the schema and the reader agree\n"),
        "{stdout}{stderr}"
    );
}
