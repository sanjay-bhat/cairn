//! That no way of running code gets past the rule on state (C0295): one caller's words must
//! not reach the next through a handler (decisions 0072 and 0116).
//!
//! A review found two ways the rule passed in silence, and both were the same mistake: a way
//! of coming to code that it had not been told of. So this has two halves.
//!
//! - **The table.** Every way one piece of Cairn runs another, for each place the code may be
//!   declared. Each cell is a server that gives back what the last caller sent. The built
//!   program is asked whether it does, so that a cell can't pass by showing nothing.
//! - **The whole corpus**, built, and what each function comes to there held against what the
//!   checker says it comes to (`unfollowed.rs`). A way nobody has thought of shows up in the
//!   first program that uses it. The fuzzer asks the same of the programs it makes.

mod unchanged;
mod ways;

use cairn_compiler::db::Database;
use cairn_compiler::project::{Layout, Member, Role};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use ways::{ways, Of, Way, FREE, HELPERS, NAMED, STORE, STORES, TYPES};

/// The files of a program: one is a program of its own, several a project.
struct Program {
    files: Vec<(&'static str, String)>,
}

impl Program {
    fn database(&self) -> Database {
        let mut db = Database::new();
        for (path, text) in &self.files {
            db.set_file(path, text.as_str());
        }
        if self.files.len() > 1 {
            let member = |(path, _): &(&str, String)| Member {
                path: path.to_string(),
                namespace: "P".into(),
                role: match *path {
                    "src/main.crn" => Role::Entry,
                    p if p.starts_with("tests/") => Role::Test,
                    _ => Role::Source,
                },
                package: 0,
            };
            db.set_project(Layout {
                root: "P".into(),
                members: self.files.iter().map(member).collect(),
                ..Layout::default()
            });
        }
        db
    }

    fn text(&self) -> String {
        let files = self.files.iter();
        files.map(|(p, t)| format!("-- {p}\n{t}\n")).collect()
    }
}

/// The errors of a program, as `path: C0295 message`.
fn errors(db: &Database, p: &Program) -> Vec<String> {
    let mut out = Vec::new();
    for (path, _) in &p.files {
        for d in db.diagnostics(path).iter().filter(|d| d.is_error()) {
            out.push(format!("{path}: {} {}", d.code, d.message));
        }
    }
    out
}

/// Where the code that uses the member is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum From {
    /// In the handler.
    Handler,
    /// In a function the handler calls.
    Function,
    /// In a function of another file that the handler calls.
    OtherFile,
    /// In a handler of another file.
    OtherHandler,
}

fn cell(of: &Of, way: &Way, from: From) -> Program {
    // The caller's own words, or in a function what it was given.
    let sent = if from == From::Handler || from == From::OtherHandler {
        "r.Url"
    } else {
        "s"
    };
    let fill = |t: &str| {
        // One pass over the words, so that what is put in isn't looked into.
        let mut out = String::new();
        let mut word = String::new();
        for c in t.chars().chain(['\0']) {
            if c.is_alphanumeric() || c == '_' {
                word.push(c);
                continue;
            }
            out.push_str(match word.as_str() {
                "T" => of.ty,
                "V" => of.value,
                "S" => sent,
                w => w,
            });
            word.clear();
            if c != '\0' {
                out.push(c);
            }
        }
        out
    };
    let implements = match way.implements {
        "" => String::new(),
        i => format!(" : {}", fill(i)),
    };
    let member = fill(way.member);
    let added = match of.own {
        true => format!("record Own(int N){implements} {{ {member} }}\n"),
        false => format!("extend {}{implements} {{ {member} }}\n", of.ty),
    };
    let own = match of.ty {
        "Own" if !of.own => "record Own(int N);\n",
        _ => "",
    };
    // The interface is where whoever uses it can see it.
    let elsewhere = matches!(from, From::OtherFile | From::OtherHandler);
    let shared = format!("{}\n", fill(way.beside));
    let mut helpers = HELPERS.to_string();
    if way.beside == STORE {
        helpers.push_str(STORES);
    }
    if way.beside == NAMED {
        helpers.push_str("string NameOf<T>(T t) where T : Named => t.Name;\n");
    }
    let used = fill(way.used);
    let waits = if used.contains("await") { "async " } else { "" };
    let calls = if waits.is_empty() { "" } else { "await " };
    let bump =
        "var last = \"\";\nstring Bump(string s) { let was = last; last = s; return was; }\n";
    let handler = match from {
        From::Handler => format!("await Http.Serve(r => Response.Text({used}));\n"),
        From::OtherHandler => "await Start();\n".to_string(),
        _ => format!("await Http.Serve(r => Response.Text({calls}Use(r.Url)));\n"),
    };
    let of_file = match from {
        From::OtherFile => format!("public {waits}string Use(string s) => {used};\n"),
        From::OtherHandler => format!(
            "public async void Start() uses Serve {{ await Http.Serve(r => Response.Text({used})); }}\n"
        ),
        _ => String::new(),
    };
    let used_here = match from {
        From::Function => format!("{waits}string Use(string s) => {used};\n"),
        _ => String::new(),
    };
    let public = |t: &str| -> String {
        let decl = |l: &str| match l.starts_with("interface ") || l.starts_with("string ") {
            true => format!("public {l}\n"),
            false => format!("{l}\n"),
        };
        t.lines().map(decl).collect()
    };
    let main = |rest: &str| {
        format!("using Std.Http;\nuses Serve;\n\n{bump}{own}{added}{rest}{used_here}{handler}")
    };
    if !elsewhere && of.ty != "Money" {
        return Program {
            files: vec![("f.crn", main(&format!("{shared}{helpers}")))],
        };
    }
    // An interface whose default body is the entry file's stays there.
    let theirs = !shared.contains("Bump") && !shared.contains("Fails");
    let (there, here) = match theirs {
        true => (public(&format!("{shared}{helpers}")), String::new()),
        false => (public(&helpers), public(&shared)),
    };
    Program {
        files: vec![
            ("src/main.crn", main(&here)),
            (
                "src/money.crn",
                format!("using Std.Http;\n\npublic record Money(int N);\n{there}{of_file}"),
            ),
        ],
    }
}

/// The table: each way, for each kind of type, from each place that can use it.
#[test]
fn every_way_to_run_code_is_followed() {
    let mut wrong = Vec::new();
    let mut held: BTreeMap<&str, usize> = Default::default();
    let mut cells = 0;
    let mut refused = BTreeSet::new();
    let mut unbuilt = BTreeSet::new();
    for way in ways() {
        for of in TYPES {
            if way.named && !of.named {
                continue;
            }
            for from in [
                From::Handler,
                From::Function,
                From::OtherFile,
                From::OtherHandler,
            ] {
                // No other file can name what the entry file declares.
                let elsewhere = matches!(from, From::OtherFile | From::OtherHandler);
                if elsewhere && of.ty == "Own" {
                    continue;
                }
                let p = cell(of, &way, from);
                let db = p.database();
                let said = errors(&db, &p);
                let name = format!("{}, {}, from {from:?}", way.what, of.what);
                // A cell the language has no program for says so with another error.
                if said.iter().any(|e| !e.contains(": C0295 ")) {
                    let code = said.iter().find(|e| !e.contains(": C0295 ")).unwrap();
                    let code = code.split(' ').nth(1).unwrap();
                    refused.insert(format!("{}, {}: {code}", way.what, of.what));
                    continue;
                }
                let entry = p.files[0].0;
                let Some(built) = db.unfollowed(entry) else {
                    // Not built yet. The checker has to know of it all the same: the day
                    // it is built isn't the day to find out.
                    if said.is_empty() {
                        wrong.push(format!("{name}: not built, no error\n{}", p.text()));
                    }
                    unbuilt.insert(way.what);
                    continue;
                };
                if !built.writes.iter().any(|w| w.ends_with(" last")) {
                    wrong.push(format!("{name}: shows nothing\n{}", p.text()));
                    continue;
                }
                cells += 1;
                *held.entry(way.what).or_default() += 1;
                if said.is_empty() || !built.missed.is_empty() {
                    wrong.push(format!(
                        "{name}: errors {said:?}, missed {:?}\n{}",
                        built.missed,
                        p.text()
                    ));
                }
            }
        }
    }
    // Cells the language refuses for a reason of its own. Written out, so that one that
    // stops being a program is seen, and one that starts being is held.
    let refused: Vec<&str> = refused.iter().map(|r| &**r).collect();
    assert_eq!(refused, REFUSED, "the cells that aren't Cairn");
    for way in ways() {
        if !held.contains_key(way.what) && !unbuilt.contains(way.what) {
            wrong.push(format!("{}: no cell of it was held", way.what));
        }
    }
    let shown: Vec<&String> = wrong.iter().take(12).collect();
    assert!(
        wrong.is_empty(),
        "{} of the cells are wrong ({cells} held):\n{}",
        wrong.len(),
        shown
            .iter()
            .map(|w| format!("== {w}\n"))
            .collect::<String>()
    );
    assert!(cells > 250, "only {cells} cells were held");
}

const REFUSED: &[&str] = &[
    "`From` by a `?`, a type of another file, extended: C0245",
    "`From` by a `?`, a type of the standard library, extended: C0245",
    "a generic static method, a list type, extended: C0207",
    "a method that another member calls by its bare name, a list type, extended: C0202",
    "a method that another member calls by its bare name, a type of the language, extended: C0202",
    "a static method as a value, a list type, extended: C0207",
    "a static method, a list type, extended: C0207",
    "an interface's default body, through the interface, a type of another file, extended: C0245",
    "an interface's default body, through the interface, a type of the standard library, extended: C0245",
];

/// The ways that aren't a member of a type, in a handler and in a tool.
#[test]
fn every_other_way_to_run_code_is_followed() {
    let mut wrong = Vec::new();
    let bump =
        "var last = \"\";\nstring Bump(string s) { let was = last; last = s; return was; }\n";
    for (what, beside, used) in FREE {
        let in_tool = used.replace("r.Url", "s");
        let handler = format!(
            "using Std.Http;\nuses Serve;\n{bump}{beside}\nawait Http.Serve(r => Response.Text({used}));\n"
        );
        let tool = format!(
            "{bump}{beside}\n/// Shows what it keeps.\n[Tool]\npublic string Show(string s) => {in_tool};\n"
        );
        for (kind, text) in [("handler", handler), ("tool", tool)] {
            let p = Program {
                files: vec![("f.crn", text)],
            };
            let db = p.database();
            let said = errors(&db, &p);
            let built = db.unfollowed("f.crn");
            let only = !said.is_empty() && said.iter().all(|e| e.contains(": C0295 "));
            let missed = built.as_ref().is_some_and(|b| !b.missed.is_empty());
            // What a top-level value holds is run through the value, which the instructions of
            // whoever calls it don't show.
            let shows = used.contains("kept(")
                || built.is_none_or(|b| b.writes.iter().any(|w| w.ends_with(" last")));
            if !only || missed || !shows {
                wrong.push(format!(
                    "== {what}, {kind}: {said:?} missed {missed} shows {shows}\n{}",
                    p.text()
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// A test's file is a guest of the program: a handler in it reaches what the entry file adds.
#[test]
fn a_handler_in_a_test_file_is_followed() {
    let p = Program {
        files: vec![
            ("src/main.crn", "var last = \"\";\nextend Money { public string Swap(string s) { let was = last; last = s; return was; } }\nConsole.Print(Money(1).Swap(\"a\"));\n".into()),
            ("src/money.crn", "public record Money(int N);\n".into()),
            ("tests/money.crn", "using Std.Http;\nuses Serve;\n\n[Allow(Serve)]\ntest \"serves\" {\n    await Http.Serve(r => Response.Text(Money(1).Swap(r.Url)));\n}\n".into()),
        ],
    };
    let said = errors(&p.database(), &p);
    assert!(
        said.len() == 1 && said[0].starts_with("tests/money.crn: C0295 "),
        "{said:?}"
    );
}

/// Two handlers made in one function, one of which reaches what the other doesn't: the built
/// program's functions are told apart by all of their lines, not by the first.
#[test]
fn two_handlers_in_one_function_are_told_apart() {
    let text = r##"using Std.Http;
let seen: List<int> = [];
int Bump() { return seen.Count; }
record Ordered(int A) : Comparable<Ordered> { public int CompareTo(Ordered other) => Bump(); }
interface Counts { int Next(); }
record Behind(int A) : Counts { public int Next() => Bump(); }
int Use<T>(T value) where T : Counts => value.Next();
async void F() uses Serve { await Http.Serve(request => Response.Text($"{Use(Behind(1))}")); await Http.Serve(request => Response.Text(if (Ordered(1) < Ordered(2)) "a" else "b")); }
"##;
    let mut db = Database::new();
    db.set_file("f.crn", text);
    let built = db.unfollowed("f.crn").expect("the program builds");
    assert!(built.missed.is_empty(), "{:?}", built.missed);
}

/// The program's own statements may begin with a handler, and what they do after it is theirs
/// (a changed copy of `bench/serve/service.crn`, seed 2101 of the fuzzer).
#[test]
fn the_programs_statements_arent_its_handler() {
    let held = "var last = \"\";\nvoid Keep(string s) { last = s; }\n";
    for handler in ["Handle", "r => Response.Status(204)"] {
        for after in ["let n = 100;", "Keep(\"a\");"] {
            let text = format!(
                "using Std.Http;\nuses Serve;\n{}async Response Handle(Request r) => Response.Status(204);\nawait Http.Serve({handler});\n{after}\n",
                if after.starts_with("Keep") { held } else { "" }
            );
            let mut db = Database::new();
            db.set_file("f.crn", text.as_str());
            let built = db.unfollowed("f.crn").expect("the program builds");
            assert!(built.missed.is_empty(), "{text}{:?}", built.missed);
        }
    }
}

fn corpus(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("can't read {}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            corpus(&path, out);
        } else if path.extension().is_some_and(|e| e == "crn") {
            out.push(path);
        }
    }
}

/// Every program there is, built: what each function comes to is what the checker says, and
/// what it reaches is what it declares.
#[test]
fn what_a_program_does_is_what_the_checker_followed() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in [
        "tests/corpus",
        "tests/host",
        "tests/hosts",
        "examples",
        "bench",
    ] {
        corpus(&root.join(dir), &mut files);
    }
    let (mut programs, mut roots, mut calls) = (0, 0, 0);
    let mut missed = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let mut db = Database::new();
        db.set_file("f.crn", text.as_str());
        let Some(built) = db.unfollowed("f.crn") else {
            continue;
        };
        programs += 1;
        roots += built.roots;
        calls += built.calls;
        let name = path.strip_prefix(&root).unwrap().display().to_string();
        let wrong = built.missed.iter().chain(&built.undeclared);
        missed.extend(wrong.map(|m| format!("{name}: {m}")));
    }
    assert!(
        missed.is_empty(),
        "{} missed:\n{}",
        missed.len(),
        missed.join("\n")
    );
    assert!(
        programs > 250 && roots > 1000 && calls > 3000,
        "too little was compared: {programs} programs, {roots} functions, {calls} calls"
    );
}
