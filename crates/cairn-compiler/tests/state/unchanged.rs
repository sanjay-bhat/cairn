//! What a handler may read of the top level because it never changes, and what is one step
//! from it. More of the second are in the corpus: `C0295-looks-like-reading.crn` and
//! `C0295-another-objects-field.crn`.

use crate::{errors, Program};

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
