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

use cairn_compiler::db::Database;
use cairn_compiler::project::{Layout, Member, Role};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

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

/// A type the code is added to, and where it is declared.
struct Of {
    what: &'static str,
    /// Its name, and an expression that gives one.
    ty: &'static str,
    value: &'static str,
    /// How a declaration of a method is written for it: in its own body or in an `extend`.
    own: bool,
    /// Whether it can be given an interface.
    named: bool,
}

const TYPES: &[Of] = &[
    Of {
        what: "a type of the entry file",
        ty: "Own",
        value: "Own(1)",
        own: true,
        named: true,
    },
    Of {
        what: "a type of the entry file, extended",
        ty: "Own",
        value: "Own(1)",
        own: false,
        named: true,
    },
    Of {
        what: "a type of another file, extended",
        ty: "Money",
        value: "Money(1)",
        own: false,
        named: true,
    },
    Of {
        what: "a type of the standard library, extended",
        ty: "ServerEvent",
        value: "ServerEvent(\"x\")",
        own: false,
        named: true,
    },
    Of {
        what: "a type of the language, extended",
        ty: "int",
        value: "3",
        own: false,
        named: false,
    },
    Of {
        what: "a list type, extended",
        ty: "List<string>",
        value: "[\"a\"]",
        own: false,
        named: false,
    },
];

/// One way of running a member. `T` is the type, `V` a value of it and `S` what the caller
/// sent; the whole is an expression that gives a `string`.
struct Way {
    what: &'static str,
    /// The interfaces the type says it implements.
    implements: &'static str,
    member: &'static str,
    /// Declared beside it.
    beside: &'static str,
    used: &'static str,
    /// Needs a type with a name of its own.
    named: bool,
}

const fn way(what: &'static str, member: &'static str, used: &'static str) -> Way {
    Way {
        what,
        implements: "",
        member,
        beside: "",
        used,
        named: false,
    }
}

const fn through(
    what: &'static str,
    implements: &'static str,
    member: &'static str,
    beside: &'static str,
    used: &'static str,
) -> Way {
    Way {
        what,
        implements,
        member,
        beside,
        used,
        named: true,
    }
}

const SWAP: &str = "public string Swap(string s) => Bump(s);";
const STORE: &str = "interface Store { string Swap(string s); }";
const NAMED: &str = "interface Named { string Name => \"n\"; }";

fn ways() -> Vec<Way> {
    vec![
        way("a method", SWAP, "V.Swap(S)"),
        way("a method as a value", SWAP, "Run(V.Swap, S)"),
        way("a method in a `let`", SWAP, "{ let f = V.Swap; f(S) }"),
        way(
            "a method of an option's value",
            SWAP,
            "Some(V)?.Swap(S) ?? \"\"",
        ),
        way(
            "a method in a lambda",
            SWAP,
            "[S].Select(s => V.Swap(s)).Join(\"\")",
        ),
        way(
            "a generic method",
            "public string Swap<U>(string s, U u) => Bump(s);",
            "V.Swap(S, 1)",
        ),
        way(
            "a generic method given its types",
            "public string Swap<U>(string s) => Bump(s);",
            "V.Swap<int>(S)",
        ),
        way(
            "a static method",
            "public static string Swap(string s) => Bump(s);",
            "T.Swap(S)",
        ),
        way(
            "a static method as a value",
            "public static string Swap(string s) => Bump(s);",
            "Run(T.Swap, S)",
        ),
        way(
            "a generic static method",
            "public static string Swap<U>(string s) => Bump(s);",
            "T.Swap<int>(S)",
        ),
        way(
            "an async method",
            "public async string Swap(string s) => Bump(s);",
            "await V.Swap(S)",
        ),
        way(
            "a stream's method",
            "public async Stream<string> Swap(string s) { yield Bump(s); }",
            "{ var out = \"\"; await foreach (x in V.Swap(S)) { out = x; } out }",
        ),
        way(
            "a property",
            "public string Was => Bump(\"x\");",
            "V.Was",
        ),
        way(
            "a property of an option's value",
            "public string Was => Bump(\"x\");",
            "Some(V)?.Was ?? \"\"",
        ),
        way(
            "a method that another member calls by its bare name",
            "public string Swap(string s) => Bump(s); public string Two(string s) => Swap(s);",
            "V.Two(S)",
        ),
        way(
            "a method that another member calls on `this`",
            "public string Swap(string s) => Bump(s); public string Two(string s) => this.Swap(s);",
            "V.Two(S)",
        ),
        through(
            "a method through an interface",
            "Store",
            SWAP,
            STORE,
            "{ let st: Store = V; st.Swap(S) }",
        ),
        through(
            "a method through an interface it was passed as",
            "Store",
            SWAP,
            STORE,
            "Through(V, S)",
        ),
        through(
            "a method through a list of an interface",
            "Store",
            SWAP,
            STORE,
            "{ let all: List<Store> = [V]; all[0].Swap(S) }",
        ),
        through(
            "a method through a bound",
            "Store",
            SWAP,
            STORE,
            "Bound(V, S)",
        ),
        through(
            "a method as a value through a bound",
            "Store",
            SWAP,
            STORE,
            "BoundValue(V, S)",
        ),
        through(
            "a property through an interface",
            "Named",
            "public string Name => Bump(\"x\");",
            NAMED,
            "{ let n: Named = V; n.Name }",
        ),
        through(
            "a property through a bound",
            "Named",
            "public string Name => Bump(\"x\");",
            NAMED,
            "NameOf(V)",
        ),
        through(
            "an interface's default body",
            "Tag",
            "",
            "interface Tag { string Tagged(string s) => Bump(s); }",
            "V.Tagged(S)",
        ),
        through(
            "an interface's default body, through the interface",
            "Tag",
            "",
            "interface Tag { string Tagged(string s) => Bump(s); }",
            "{ let t: Tag = V; t.Tagged(S) }",
        ),
        through(
            "a method an interface's default body calls",
            "Tag",
            "public string Swap(string s) => Bump(s);",
            "interface Tag { string Swap(string s); string Tagged(string s) => Swap(s); }",
            "{ let t: Tag = V; t.Tagged(S) }",
        ),
        through(
            "`ToString` in a string",
            "",
            "public string ToString() => Bump(\"x\");",
            "",
            "$\"{V}\"",
        ),
        through(
            "`ToString` of what a list holds",
            "",
            "public string ToString() => Bump(\"x\");",
            "",
            "$\"{[V]}\"",
        ),
        through(
            "`ToString` of a type parameter's value",
            "",
            "public string ToString() => Bump(\"x\");",
            "",
            "Shown(V)",
        ),
        through(
            "`CompareTo` in a comparison",
            "Comparable<T>",
            "public int CompareTo(T other) => Bump(\"x\").Length;",
            "",
            "if (V < V) \"a\" else \"b\"",
        ),
        through(
            "`CompareTo` in a list's order",
            "Comparable<T>",
            "public int CompareTo(T other) => Bump(\"x\").Length;",
            "",
            "$\"{[V, V].Max() == None}\"",
        ),
        through(
            "`CompareTo` through a bound",
            "Comparable<T>",
            "public int CompareTo(T other) => Bump(\"x\").Length;",
            "",
            "Larger(V, V)",
        ),
        through(
            "`From` by a `?`",
            "From<string>",
            "public static T From(string s) { Bump(s); return V; }",
            "Result<int, string> Fails(string s) => Err(s); Result<int, T> Turned(string s) => Ok(Fails(s)?);",
            "{ let _ = Turned(S); \"\" }",
        ),
    ]
}

/// The ways that aren't a member of some type: what is declared, and what a handler gives.
const FREE: &[(&str, &str, &str)] = &[
    ("a function", "", "Bump(r.Url)"),
    (
        "a generic function",
        "string G<T>(T t) => Bump(\"x\");",
        "G(1)",
    ),
    ("a function in a `let`", "", "{ let f = Bump; f(r.Url) }"),
    (
        "a function given to another",
        "string Run(Func<string, string> f) => f(\"x\");",
        "Run(Bump)",
    ),
    (
        "a function given to the library",
        "",
        "[r.Url].Select(Bump).Join(\"\")",
    ),
    (
        "a lambda given to the library",
        "",
        "$\"{[r.Url].Where(s => Bump(s) == s)}\"",
    ),
    (
        "a function in a list",
        "",
        "{ let all = [Bump]; all[0](r.Url) }",
    ),
    (
        "a function in a record",
        "record Has(Func<string, string> F);",
        "Has(Bump).F(r.Url)",
    ),
    (
        "a function a function gives",
        "Func<string, string> Give() => Bump;",
        "Give()(r.Url)",
    ),
    (
        "a local function",
        "",
        "{ string L(string s) => Bump(s); L(r.Url) }",
    ),
    (
        "a lambda in a `let`",
        "",
        "{ let f = (string s) => Bump(s); f(r.Url) }",
    ),
    (
        "a constructor",
        "class C { public string S; public C(string s) { S = Bump(s); } }",
        "C(r.Url).S",
    ),
    (
        "a field's first value",
        "class C { public string S = Bump(\"x\"); }",
        "C().S",
    ),
    (
        "a record's default",
        "record D(int N, string S = Bump(\"x\"));",
        "D(1).S",
    ),
    (
        "a parameter's default",
        "string P(int n, string s = Bump(\"x\")) => s;",
        "P(1)",
    ),
    (
        "a match's arm",
        "",
        "match r.Url { \"a\" => \"b\", u => Bump(u) }",
    ),
    (
        "the right of a `??`",
        "string? No() => None;",
        "No() ?? Bump(r.Url)",
    ),
    (
        "a function that calls itself",
        "string Rec(int n) => if (n == 0) Bump(\"x\") else Rec(n - 1);",
        "Rec(2)",
    ),
    (
        "two functions that call each other",
        "string A(int n) => if (n == 0) Bump(\"x\") else B(n - 1);\nstring B(int n) => A(n);",
        "A(2)",
    ),
    (
        "a value a function is behind",
        "let kept = Bump;",
        "kept(r.Url)",
    ),
    (
        "a value a lambda is behind",
        "let kept = (string s) => Bump(s);",
        "kept(r.Url)",
    ),
];

/// What the ways use, in the entry file.
const HELPERS: &str = "\
string Run(Func<string, string> f, string s) => f(s);
string Shown<T>(T t) => $\"{t}\";
string Larger<T>(T a, T b) where T : Comparable<T> => if (a.CompareTo(b) > 0) \"a\" else \"b\";
";
const STORES: &str = "\
string Through(Store st, string s) => st.Swap(s);
string Bound<T>(T t, string s) where T : Store => t.Swap(s);
string BoundValue<T>(T t, string s) where T : Store => Run(t.Swap, s);
";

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
            "{bump}{beside}\n/// Shows what it keeps.\n[Tool(\"Shows\")]\npublic string Show(string s) => {in_tool};\n"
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

/// Programs that keep nothing, though they read what is at the top level.
const HONEST: &[(&str, &str, &str)] = &[
    (
        "an answer made once",
        "let missing = Response.Status(404);",
        "missing",
    ),
    (
        "an answer made once and copied",
        "let missing = Response.Status(404);",
        "missing.WithHeader(\"X-Path\", r.Url)",
    ),
    (
        "a list that is only read",
        "let names = [\"ann\", \"bo\"];",
        "Response.Text($\"{names.Count} {names[0]}\")",
    ),
    (
        "a map that is only read",
        "let ages = [\"ann\": 3];",
        "Response.Text($\"{ages.Get(r.Url) ?? 0}\")",
    ),
];

/// The same with one thing more, that changes what the next caller sees.
const NEAR: &[(&str, &str, &str)] = &[
    (
        "a list something adds to",
        "let names = [\"ann\"];\nvoid Add(string s) { names.Add(s); }",
        "{ Add(r.Url); Response.Text(names[0]) }",
    ),
    (
        "a list a handler sets a place of",
        "let names = [\"ann\"];",
        "{ let was = names[0]; names[0] = r.Url; Response.Text(was) }",
    ),
    (
        "a list given to a function that adds to it",
        "let names = [\"ann\"];\nvoid Add(List<string> to, string s) { to.Add(s); }",
        "{ Add(names, r.Url); Response.Text(names[0]) }",
    ),
    (
        "a list under another name",
        "let names = [\"ann\"];",
        "{ let same = names; same.Add(r.Url); Response.Text(names[0]) }",
    ),
    (
        "a list in a record",
        "record Holds(List<string> All);\nlet names = [\"ann\"];",
        "{ Holds(names).All.Add(r.Url); Response.Text(names[0]) }",
    ),
    (
        "a list a closure adds to",
        "let names = [\"ann\"];",
        "{ let add = (string s) => { names.Add(s); }; add(r.Url); Response.Text(names[0]) }",
    ),
    (
        "a list of lists, one of which is added to",
        "let all = [[\"ann\"]];",
        "{ all[0].Add(r.Url); Response.Text(all[0][0]) }",
    ),
    (
        "an answer that is a stream",
        "async Stream<ServerEvent> Words() { yield ServerEvent(\"a\"); }\nlet once = Response.Events(Words());",
        "once",
    ),
    (
        "an answer that is set again",
        "var last = Response.Status(404);",
        "{ let was = last; last = Response.Text(r.Url); was }",
    ),
    (
        "an object with a field that is set",
        "class Seen { public string Last = \"\"; public string Swap(string s) { let was = Last; Last = s; return was; } }\nlet seen = Seen();",
        "Response.Text(seen.Swap(r.Url))",
    ),
    (
        "an object whose number is added to",
        "class Seen { public int N = 0; }\nlet seen = Seen();",
        "{ seen.N += 1; Response.Text($\"{seen.N}\") }",
    ),
    (
        "an object whose number is counted up",
        "class Seen { public int N = 0; public int Next() { N++; return N; } }\nlet seen = Seen();",
        "Response.Text($\"{seen.Next()}\")",
    ),
    (
        "an object whose constructor makes what sets it",
        "class Seen { public string Last = \"\"; public Func<string, string> Set; public Seen() { Set = s => { let was = Last; Last = s; was }; } }\nlet seen = Seen();",
        "Response.Text(seen.Set(r.Url))",
    ),
    (
        "an object that holds a list",
        "class Seen { public List<string> All = []; }\nlet seen = Seen();",
        "{ seen.All.Add(r.Url); Response.Text(seen.All[0]) }",
    ),
    (
        "an object a function sets",
        "class Seen { public string Last = \"\"; }\nlet seen = Seen();\nvoid Set(Seen on, string s) { on.Last = s; }",
        "{ let was = seen.Last; Set(seen, r.Url); Response.Text(was) }",
    ),
    (
        "a list looped over with its place kept",
        "let all = [\"a\"];",
        "{ let f = () => all; f().Add(r.Url); Response.Text(all[0]) }",
    ),
];

/// What a handler may read of the top level, and what looks like it and isn't.
#[test]
fn what_never_changes_may_be_read() {
    let program = |beside: &str, used: &str| Program {
        files: vec![(
            "f.crn",
            format!("using Std.Http;\nuses Serve;\n{beside}\nawait Http.Serve(r => {used});\n"),
        )],
    };
    let mut wrong = Vec::new();
    for (what, beside, used) in HONEST {
        let p = program(beside, used);
        let db = p.database();
        let said = errors(&db, &p);
        let built = db.unfollowed("f.crn");
        if !said.is_empty() || built.is_none_or(|b| !b.missed.is_empty()) {
            wrong.push(format!("== {what}: {said:?}\n{}", p.text()));
        }
    }
    for (what, beside, used) in NEAR {
        let p = program(beside, used);
        let said = errors(&p.database(), &p);
        if said.is_empty() || said.iter().any(|e| !e.contains(": C0295 ")) {
            wrong.push(format!("== {what}: {said:?}\n{}", p.text()));
        }
    }
    // An object whose fields nothing sets, that serves with a method of its own.
    let p = program("class App { string Name = \"a\"; Response Handle(Request r) => Response.Text(Name); public async void Run() uses Serve { await Http.Serve(r => this.Handle(r)); } }\nasync void Go() uses Serve { await App().Run(); }", "Response.Status(204)");
    let said = errors(&p.database(), &p);
    if !said.is_empty() {
        wrong.push(format!("== an object that serves: {said:?}"));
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

/// Every program there is, built: what each function comes to is what the checker says.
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
        missed.extend(built.missed.iter().map(|m| format!("{name}: {m}")));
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
