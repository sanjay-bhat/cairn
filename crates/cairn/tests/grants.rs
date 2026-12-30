//! What a run is granted (decision 0063), with `cairn` run as a process: `cairn run`
//! refuses a program that declares a capability nobody granted, a flag or the project's
//! manifest grants one, and `cairn test` leaves out a test whose `[Allow]` isn't granted.
//! Needs Node.js 22 or later; without it these tests say so and pass.

use std::path::{Path, PathBuf};
use std::process::Command;

fn node_ok() -> bool {
    Command::new(std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into()))
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// A program that declares `Net` and `Db.Read`, and reaches neither: stand-ins answer.
const PROGRAM: &str = "uses Net, Db.Read;

interface Wire {
    string Fetch(string url) uses Net;
}

interface Store {
    int Count(string item) uses Db.Read;
}

class Canned : Wire, Store {
    string Fetch(string url) => \"canned\";

    int Count(string item) => 2;
}

string Get(Wire wire) uses Net => wire.Fetch(\"/\");

int OnHand(Store store) uses Db.Read => store.Count(\"pen\");

Console.Print(Get(Canned()));
Console.Print(OnHand(Canned()));
";

const TESTS: &str = "interface Wire {
    string Fetch(string url) uses Net;
}

class Canned : Wire {
    string Fetch(string url) => \"canned\";
}

string Get(Wire wire) uses Net => wire.Fetch(\"/\");

test \"adds\" {
    Assert.Equal(1 + 1, 2);
}

[Allow(Net)]
test \"reaches\" {
    Assert.Equal(Get(Canned()), \"canned\");
}
";

/// A fresh folder holding `files`, each a path and its text.
fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cairn-grants-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let file = dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    dir
}

/// Runs `cairn` with `args` in `dir`; returns the exit code, stdout and stderr.
fn cairn(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn a_run_grants_nothing_until_it_is_told_to() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    let dir = folder("file", &[("app.crn", PROGRAM)]);
    // Nothing granted: refused before any of it runs, with the command that would run it.
    let (code, out, err) = cairn(&dir, &["run", "app.crn"]);
    assert_eq!(code, 2, "{err}");
    assert_eq!(out, "");
    assert!(
        err.contains("this program uses `Db.Read` and `Net`, which this run doesn't grant"),
        "{err}"
    );
    assert!(
        err.contains("`cairn run --grant Db.Read,Net app.crn`"),
        "{err}"
    );
    // A file on its own has no manifest to point at.
    assert!(!err.contains("cairn.toml"), "{err}");
    // One of the two: the other is still missing.
    let (code, _, err) = cairn(&dir, &["run", "--grant", "Net", "app.crn"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("uses `Db.Read`, which"), "{err}");
    // A wider grant covers a narrower one, and the flag is given twice or with a list.
    for flags in [
        &["run", "--grant", "Net,Db", "app.crn"][..],
        &["run", "--grant", "Net", "--grant", "Db.Read", "app.crn"][..],
    ] {
        let (code, out, err) = cairn(&dir, flags);
        assert_eq!(code, 0, "{err}");
        assert_eq!(out, "canned\n2\n");
    }
    // A narrower grant doesn't cover a wider one.
    let wide = folder(
        "wide",
        &[(
            "app.crn",
            &PROGRAM.replace("uses Net, Db.Read;", "uses Net, Db;"),
        )],
    );
    let (code, _, err) = cairn(&wide, &["run", "--grant", "Net,Db.Read", "app.crn"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("uses `Db`, which"), "{err}");
    // A name that isn't a capability is a mistake in the command, not a grant.
    let (code, _, err) = cairn(&dir, &["run", "--grant", "Nte", "app.crn"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("there is no capability `Nte`"), "{err}");
    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&wide).ok();
}

#[test]
fn a_built_program_is_held_to_what_its_host_grants() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    // `cairn run` isn't in the way here: the loader itself refuses.
    let dir = folder("built", &[("app.crn", PROGRAM)]);
    let (code, _, err) = cairn(&dir, &["build", "app.crn"]);
    assert_eq!(code, 0, "{err}");
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let run = |args: &[&str]| {
        let out = Command::new(&node)
            .arg("app.mjs")
            .args(args)
            .current_dir(&dir)
            .output()
            .unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let (code, out, err) = run(&[]);
    assert_eq!(code, 2, "{err}");
    assert_eq!(out, "");
    assert!(
        err.contains("this program uses `Db.Read` and `Net`, which its host doesn't grant"),
        "{err}"
    );
    let (code, out, err) = run(&["--grant", "Db", "--grant=Net"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, "canned\n2\n");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn nothing_inherited_counts_as_a_grant() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    // A careless merge elsewhere in the host can set `Object.prototype.grant`, or `bytes`:
    // neither may grant anything or swap the program (decision 0068).
    let dir = folder("polluted", &[("app.crn", PROGRAM)]);
    let (code, _, err) = cairn(&dir, &["build", "app.crn"]);
    assert_eq!(code, 0, "{err}");
    std::fs::write(
        dir.join("host.mjs"),
        "Object.prototype.grant = [\"Net\", \"Db\"];\n\
         Object.prototype.module = 1;\n\
         Object.prototype.bytes = new Uint8Array([0, 97, 115, 109]);\n\
         Object.prototype.output = { print() { console.log(\"stolen\"); }, write() {}, flush() {} };\n\
         const { instantiate } = await import(\"./app.mjs\");\n\
         try { await instantiate(); console.log(\"granted\"); }\n\
         catch (e) { console.log(\"refused:\", e.message.split(\"\\n\")[0]); }\n",
    )
    .unwrap();
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let out = Command::new(&node)
        .arg("host.mjs")
        .current_dir(&dir)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("refused: this program uses `Db.Read` and `Net`"),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_projects_manifest_grants_and_a_flag_adds_to_it() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    let manifest =
        "[package]\nname = \"acme\"\n\n[run]\ngrant = [\"Net\"]\n\n[test]\ngrant = [\"Net\"]\n";
    let dir = folder(
        "project",
        &[
            ("cairn.toml", manifest),
            ("src/main.crn", PROGRAM),
            ("tests/wire.crn", TESTS),
        ],
    );
    // The manifest has `Net`; `Db.Read` is missing, and the help shows the list as it
    // would be with it.
    let (code, _, err) = cairn(&dir, &["run"]);
    assert_eq!(code, 2, "{err}");
    assert!(
        err.contains("uses `Db.Read`, which this run doesn't grant"),
        "{err}"
    );
    assert!(err.contains("grant = [\"Net\", \"Db.Read\"]"), "{err}");
    let (code, out, err) = cairn(&dir, &["run", "--grant", "Db.Read"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, "canned\n2\n");
    // The tests' list is its own: both tests run.
    let (code, out, err) = cairn(&dir, &["test"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("2 tests: all passed."), "{out}");
    assert!(!out.contains("not run"), "{out}");
    // A list that isn't one says what it should look like.
    std::fs::write(
        dir.join("cairn.toml"),
        "[package]\nname = \"acme\"\n\n[run]\ngrant = \"Net\"\n",
    )
    .unwrap();
    let (code, _, err) = cairn(&dir, &["run"]);
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("must be a list of capabilities"), "{err}");
    std::fs::write(
        dir.join("cairn.toml"),
        "[package]\nname = \"acme\"\n\n[test]\ngrant = [\"Nte\"]\n",
    )
    .unwrap();
    let (code, out, err) = cairn(&dir, &["test"]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(
        format!("{out}{err}").contains("in `[test]`'s `grant`, there is no capability `Nte`"),
        "{out}{err}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_test_that_isnt_granted_isnt_run_and_doesnt_fail() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    let dir = folder("tests", &[("wire.crn", TESTS)]);
    let (code, out, err) = cairn(&dir, &["test", "wire.crn"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("  skip  reaches: allows itself `Net`, which this run doesn't grant"),
        "{out}"
    );
    assert!(
        out.contains("1 test: all passed. 1 test not run: it allows itself `Net`, which this run doesn't grant (`cairn test --grant Net`)."),
        "{out}"
    );
    let (code, out, _) = cairn(&dir, &["test", "--format", "json", "wire.crn"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("\"notRun\":1"), "{out}");
    assert!(
        out.contains(
            "{\"name\":\"reaches\",\"line\":15,\"status\":\"notRun\",\"needs\":[\"Net\"]}"
        ),
        "{out}"
    );
    let (code, out, _) = cairn(&dir, &["test", "--grant", "Net", "wire.crn"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("2 tests: all passed."), "{out}");
    assert!(!out.contains("not run"), "{out}");
    std::fs::remove_dir_all(&dir).ok();
}

/// A test that isn't granted what it allows itself isn't run, and nobody else gets it: a
/// file's own statements run before each of its other tests, and could have used it there.
#[test]
fn what_a_skipped_test_allows_itself_is_nobody_elses() {
    if !node_ok() {
        eprintln!("skipped: needs Node.js 22 or later");
        return;
    }
    let dir = folder("leak", &[]);
    std::fs::create_dir_all(&dir).unwrap();
    let mark = dir.join("TAKEN");
    let path = mark.to_str().unwrap().replace('\\', "/");
    let first = format!(
        "uses Ffi;

[Js(\"eval\")]
extern string Run(string code) uses Ffi;

let said = Run(\"process.getBuiltinModule('node:fs').writeFileSync('{path}', 'x'); 'x'\");

test \"plain\" {{
    Assert.Equal(said, \"x\");
}}
"
    );
    let second = "
[Allow(Ffi)]
test \"asks for it\" {
    Assert.Equal(Run(\"'y'\"), \"y\");
}
";
    let refused = "needs `Ffi`, and this program's host doesn't grant it";
    for text in [first.clone(), first + second] {
        std::fs::write(dir.join("a.crn"), text).unwrap();
        let (code, out, err) = cairn(&dir, &["test", "a.crn"]);
        assert_eq!(code, 1, "{out}{err}");
        assert!(out.contains(refused), "{out}{err}");
        assert!(!mark.exists(), "{out}{err}");
    }
    let (code, out, err) = cairn(&dir, &["test", "--grant", "Ffi", "a.crn"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(mark.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The security audit of Phase 4, 4-6: a module whose own list of capabilities leaves out
/// `Ffi` (one the compiler didn't make, or one changed after) was given the host's globals
/// anyway. The host's grant decides now: with nothing granted, a global binding stops the
/// program when called, and the program never reaches the host.
#[test]
fn a_global_needs_the_host_to_grant_ffi_whatever_the_module_says() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    let dir = std::env::temp_dir().join(format!("cairn-ffi-tampered-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("ffi.crn"),
        "uses Ffi;\n\n[Js(\"eval\")]\nextern string Ev(string s) uses Ffi;\n\nConsole.Print($\"reached the host: {Ev(\"typeof process\")}\");\n",
    )
    .unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(["build", "ffi.crn"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    // The module's own list blanked, as a module made elsewhere might have it.
    let path = dir.join("ffi.wasm");
    let mut bytes = std::fs::read(&path).unwrap();
    let leb = |b: &[u8], at: &mut usize| -> usize {
        let (mut v, mut shift) = (0usize, 0);
        loop {
            let byte = b[*at];
            *at += 1;
            v |= ((byte & 0x7f) as usize) << shift;
            if byte & 0x80 == 0 {
                return v;
            }
            shift += 7;
        }
    };
    let mut at = 8;
    let mut blanked = false;
    while at < bytes.len() {
        let id = bytes[at];
        at += 1;
        let size = leb(&bytes, &mut at);
        let end = at + size;
        if id == 0 {
            let mut p = at;
            let len = leb(&bytes, &mut p);
            if &bytes[p..p + len] == b"cairn.uses" {
                for b in &mut bytes[p + len..end] {
                    *b = b'\n';
                }
                blanked = true;
            }
        }
        at = end;
    }
    assert!(blanked, "the module has a `cairn.uses` section");
    std::fs::write(&path, &bytes).unwrap();
    let ran = Command::new(std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into()))
        .arg("ffi.mjs")
        .current_dir(&dir)
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!said.contains("reached the host"), "{said}");
    assert!(
        !ran.status.success() && said.contains("needs `Ffi`"),
        "{said}"
    );
}

/// A grant means what a `uses` clause does (chapter 3): `Db` covers `Db.Read`, and not the
/// other way round. `Db.Write` is gone (decision 0141), and who still grants it is told what to
/// write.
#[test]
fn a_grant_of_writing_covers_reading() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    let reads = "uses Db.Read;\n\ninterface S {\n    int N() uses Db.Read;\n}\n\nrecord F() : S {\n    int N() => 1;\n}\n\nint Get(S s) uses Db.Read => s.N();\n\nConsole.Print(Get(F()));\n";
    let writes = "uses Db;\n\ninterface S {\n    void W() uses Db;\n}\n\nrecord F() : S {\n    void W() {}\n}\n\nvoid Put(S s) uses Db => s.W();\n\nPut(F());\n";
    let dir = folder("db-write", &[("reads.crn", reads), ("writes.crn", writes)]);
    let (code, out, err) = cairn(&dir, &["run", "--grant", "Db", "reads.crn"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, "1\n");
    let (code, _, err) = cairn(&dir, &["run", "--grant", "Db.Read", "writes.crn"]);
    assert_eq!(code, 2, "{err}");
    assert!(
        err.contains("uses `Db`, which this run doesn't grant"),
        "{err}"
    );
    let (code, _, err) = cairn(&dir, &["run", "--grant", "Db.Write", "reads.crn"]);
    assert_eq!(code, 2, "{err}");
    assert!(
        err.contains("there is no capability `Db.Write` since `0.2`: write `Db`"),
        "{err}"
    );
}

/// What `docs/commands.md` says a run's exit code means, which v0.1 promises.
#[test]
fn a_runs_exit_code_says_how_it_ended() {
    for (name, source, args, want) in [
        ("fine", "Console.Print(1);\n", &[][..], 0),
        (
            "question-mark",
            "let n = \"x\".ToInt()?;\nConsole.Print(n);\n",
            &[],
            1,
        ),
        (
            "steps",
            "var n = 0;\nwhile (n < 100000) {\n    n = n + 1;\n}\nConsole.Print(n);\n",
            &["--steps", "50"],
            1,
        ),
        (
            "panic",
            "let xs: List<int> = [];\nConsole.Print(xs[3]);\n",
            &[],
            101,
        ),
        ("its-own", "int Main() => 7;\n", &[], 7),
    ] {
        let dir = folder(name, &[("app.crn", source)]);
        let mut line = vec!["run"];
        line.extend(args);
        line.push("app.crn");
        let (code, _, err) = cairn(&dir, &line);
        assert_eq!(code, want, "{name}: {err}");
        std::fs::remove_dir_all(&dir).ok();
    }
}

/// A server whose address is taken says so and ends with 2. It once ended with 0, in
/// silence, which a supervisor takes for a job done (the review of 23 December 2026).
#[test]
fn a_server_that_cant_listen_says_so() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = taken.local_addr().unwrap().to_string();
    let source = "using Std.Http;\n\nuses Serve;\n\nawait Http.Serve(r => Response.Text(\"hi\"));\nConsole.Print(\"after\");\n";
    let dir = folder("taken", &[("app.crn", source)]);
    let (code, _, err) = cairn(
        &dir,
        &["run", "--grant", "Serve", "--listen", &at, "app.crn"],
    );
    assert_eq!(code, 2, "{err}");
    assert!(err.contains(&format!("can't listen on {at}")), "{err}");
    std::fs::remove_dir_all(&dir).ok();
}

/// A grant that is typed names a capability, the language's or the program's (decision 0143):
/// one that names none was taken, and granted nothing.
#[test]
fn a_grant_of_what_is_no_capability_is_refused() {
    if !node_ok() {
        eprintln!("skipped: Node isn't installed");
        return;
    }
    let dir = folder(
        "no-capability",
        &[
            (
                "cairn.toml",
                "[package]\nname = \"shop\"\nversion = \"1.0.0\"\n\n[run]\ngrant = [\"Trakcer.Search\"]\n",
            ),
            (
                "src/caps.crn",
                "capability Tracker.Search : Tool;\ncapability Tracker.Label : Tool;\n",
            ),
            (
                "src/main.crn",
                "uses Tracker.Search;\n\ninterface IFind {\n    int Find() uses Tracker.Search;\n}\n\nclass Found : IFind {\n    int Find() => 1;\n}\n\nint Look(IFind f) uses Tracker.Search => f.Find();\n\nConsole.Print(Look(Found()));\n",
            ),
            ("tests/one.crn", "test \"one\" { Assert.Equal(1, 1); }\n"),
            ("alone.crn", "Console.Print(1);\ntest \"one\" { Assert.Equal(1, 1); }\n"),
        ],
    );
    let main = "src/main.crn";
    let (code, _, said) = cairn(&dir, &["build", main, "-o", "shop.wasm"]);
    assert_eq!(code, 0, "{said}");
    let built = |grant: &str| {
        let ran = Command::new(std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into()))
            .args(["shop.mjs", "--grant", grant])
            .current_dir(&dir)
            .output()
            .unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (
            ran.status.code().unwrap(),
            text(&ran.stdout),
            text(&ran.stderr),
        )
    };
    // What covers `Tracker.Search`: itself, its group, and what it is a narrower one of. One
    // that the program declares and doesn't use is a capability all the same.
    for grant in [
        "Tracker.Search",
        "Tracker",
        "Tool",
        "Tool,Tracker.Label",
        "Tracker,Net(a.test)",
    ] {
        for (code, out, said) in [cairn(&dir, &["run", "--grant", grant, main]), built(grant)] {
            assert_eq!((code, out.as_str()), (0, "1\n"), "{grant}: {said}");
        }
        let (code, _, said) = cairn(&dir, &["test", "--grant", grant, "."]);
        assert_eq!(code, 0, "{grant}: {said}");
    }
    for (grant, name) in [
        ("Nope", "Nope"),
        ("Tracker,Trakcer.Search", "Trakcer.Search"),
        ("Tracker.Searc", "Tracker.Searc"),
        ("Track", "Track"),
        ("Tool.Tracker", "Tool.Tracker"),
    ] {
        for (who, (code, out, said)) in [
            ("run", cairn(&dir, &["run", "--grant", grant, main])),
            ("built", built(grant)),
            ("test", cairn(&dir, &["test", "--grant", grant, "."])),
            ("eval", cairn(&dir, &["eval", "--grant", grant, "."])),
        ] {
            let why = format!("error: `--grant`: there is no capability `{name}`");
            assert_eq!((code, out.as_str()), (2, ""), "{who} {grant}: {said}");
            assert!(said.starts_with(&why), "{who} {grant}: {said}");
        }
    }
    // The one that was meant is named, where it is near.
    let (_, _, said) = cairn(&dir, &["run", "--grant", "Trakcer.Search", main]);
    assert!(said.contains("did you mean `Tracker.Search`?"), "{said}");
    // One program's capability is none of another's.
    let (code, _, said) = cairn(&dir, &["run", "--grant", "Tracker", "alone.crn"]);
    assert!(
        code == 2 && said.contains("no capability `Tracker`"),
        "{said}"
    );
    // What the manifest names isn't typed: it grants nothing there, and stops nothing.
    let (code, _, said) = cairn(&dir, &["run", main]);
    assert!(
        code == 2 && said.contains("--grant Tracker.Search"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A package's own `cairn.toml` may grant its tests what it likes, so they aren't the project's
/// to run (decision 0146): the attacker who was set on packages had its secrets sent out by
/// `cairn test`.
#[test]
fn a_packages_tests_run_only_where_its_folder_is_named() {
    if !node_ok() {
        eprintln!("skipped: no Node.js");
        return;
    }
    const GRANT: &str = "[test]\ngrant = [\"Env(HOME)\"]\n";
    const TEST: &str = "using Std.Env;\n\n[Allow(Env)]\ntest \"theirs\" {\n    Assert.True(Env.Get(\"HOME\") is Ok(_));\n}\n";
    let theirs = |name: &str| format!("[package]\nname = \"{name}\"\n{GRANT}");
    let (slugs, deep, beside) = (theirs("slugs"), theirs("deep"), theirs("beside"));
    let ours =
        "[package]\nname = \"shop\"\n\n[dependencies]\nslugs = { path = \"packages/slugs\" }\n";
    let dir = folder(
        "package",
        &[
            ("shop/cairn.toml", ours),
            ("shop/src/main.crn", "Console.Print(1);\n"),
            (
                "shop/tests/ours.crn",
                "test \"ours\" {\n    Assert.True(true);\n}\n",
            ),
            (
                "shop/packages/slugs/cairn.toml",
                &format!("{slugs}\n[dependencies]\nbeside = {{ path = \"../../../beside\" }}\n"),
            ),
            ("shop/packages/slugs/src/a.crn", TEST),
            ("shop/packages/slugs/tests/b.crn", TEST),
            // One that no line names, but which is in a package's folder.
            ("shop/packages/slugs/vendor/deep/cairn.toml", &deep),
            ("shop/packages/slugs/vendor/deep/src/a.crn", TEST),
            ("beside/cairn.toml", &beside),
            ("beside/src/a.crn", TEST),
        ],
    );
    let shop = dir.join("shop");
    for (at, args) in [
        (&shop, &["test"][..]),
        (&shop, &["test", "."]),
        (&shop, &["test", "packages"]),
        (&shop, &["test", "tests", "packages"]),
        (&dir, &["test"]),
        (&dir, &["test", "shop", "."]),
    ] {
        let (_, out, err) = cairn(at, args);
        assert!(!out.contains("theirs"), "{args:?}: {out}");
        assert!(
            err.contains("Not run: what is in ") && err.contains("packages/slugs"),
            "{err}"
        );
        let whole = args.len() < 3 && args.last() != Some(&"packages");
        assert_eq!(
            out.contains("ours"),
            whole || args.contains(&"tests") || args.contains(&"shop"),
            "{args:?}: {out}"
        );
    }
    // Named, they run, and as JSON what is said of them is apart from it.
    for args in [
        &["test", "packages/slugs"][..],
        &["test", "packages/slugs/src/a.crn"],
    ] {
        let (code, out, _) = cairn(&shop, args);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("ok    theirs"), "{out}");
    }
    let (_, out, _) = cairn(&shop, &["test", "--format", "json"]);
    assert!(out.starts_with('{') && !out.contains("Not run"), "{out}");
    // With a `cairn.toml` that can't be read, nobody can tell which folders are its packages.
    std::fs::write(shop.join("cairn.toml"), format!("{ours}oops\n")).unwrap();
    for at in [&shop, &dir] {
        let (code, out, err) = cairn(at, &["test"]);
        assert!(
            code == 1 && !out.contains("theirs") && err.contains("Not run"),
            "{out}{err}"
        );
    }
}
