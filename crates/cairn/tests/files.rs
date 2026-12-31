//! What a run with files is kept from (decision 0132), with `cairn` and built programs run as
//! processes: a project's database and its parts, JavaScript it is handed, a folder that is a
//! link, and options hidden among a program's own words. `scripts/test-files.mjs` has the
//! attacks on the files themselves, and `notes.rs` a program that uses them as it should.
//! Needs Node.js 24 or later; without it these tests say so and pass.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn node() -> Option<String> {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let out = Command::new(&node).arg("--version").output().ok()?;
    let version = String::from_utf8_lossy(&out.stdout);
    let major: u32 = version
        .trim()
        .strip_prefix('v')?
        .split('.')
        .next()?
        .parse()
        .ok()?;
    if major < 24 {
        eprintln!("needs Node.js 24 or later: skipped");
    }
    (out.status.success() && major >= 24).then_some(node)
}

/// A folder of its own for one test, with these files in it, taken away afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Folder {
        let at = std::env::temp_dir().join(format!("cairn-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        for (path, text) in files {
            let path = at.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Folder(at.canonicalize().unwrap())
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.0.join(path)).unwrap()
    }

    fn cairn(&self, args: &[&str]) -> (i32, String) {
        said(command(&self.0, env!("CARGO_BIN_EXE_cairn")).args(args))
    }

    fn node(&self, node: &str, args: &[&str]) -> (i32, String) {
        said(command(&self.0, node).args(args))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn command(at: &Path, program: &str) -> Command {
    let mut c = Command::new(program);
    c.current_dir(at).stdin(Stdio::null());
    c
}

fn said(c: &mut Command) -> (i32, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = c.output().unwrap();
    let text = String::from_utf8_lossy(&[stdout, stderr].concat()).into_owned();
    (status.code().unwrap_or(-1), text)
}

const MANIFEST: &str = "[package]\nname = \"shop\"\n\n[run]\ngrant = [\"Fs(./data)\"]\n\n[database]\ndialect = \"sqlite\"\nfile = \"data/app.db\"\n";
/// Reads and writes what it is handed, and has no database.
const PEEK: &str = "using Std.Fs;
uses Fs;

foreach (name in args) {
    Console.Print($\"{name}: {await Fs.ReadText(name)}\");
    Console.Print($\"{name}: {await Fs.WriteText(name, \"gone\")}\");
}
";
const NEXT: &str = "could change its own next run";

#[test]
fn a_program_that_has_no_database_is_kept_from_the_projects() {
    let Some(node) = node() else { return };
    let at = Folder::new(
        "database",
        &[
            ("cairn.toml", MANIFEST),
            ("src/main.crn", PEEK),
            ("tools/one.crn", PEEK),
            ("data/app.db", "rows"),
            ("data/ok.txt", "fine"),
        ],
    );
    let (code, _) = at.cairn(&["build", ".", "-o", "shop.wasm"]);
    assert_eq!(code, 0);
    let words = ["--", "data/app.db", "data/app.db-wal"];
    let runs = [
        at.cairn(&[&["run"][..], &words].concat()),
        at.cairn(
            &[
                &["run", "--grant", "Fs(./data)", "tools/one.crn"][..],
                &words,
            ]
            .concat(),
        ),
        at.node(
            &node,
            &[&["shop.mjs", "--grant", "Fs(./data)"][..], &words].concat(),
        ),
    ];
    for (code, said) in runs {
        assert_eq!(code, 0, "{said}");
        assert_eq!(
            said.matches("which only `Std.Db` reaches").count(),
            4,
            "{said}"
        );
    }
    assert_eq!(at.read("data/app.db"), "rows");
    // What isn't the database is the program's to use.
    let (_, said) = at.cairn(&["run", "--", "data/ok.txt"]);
    assert_eq!(said, "data/ok.txt: Ok(\"fine\")\ndata/ok.txt: Ok(())\n");
}

#[test]
fn what_a_project_is_made_of_is_never_granted_for_writing() {
    let Some(node) = node() else { return };
    let files = [
        ("cairn.toml", "[package]\nname = \"shop\"\n\n[modules]\nhost = \"./js/host.mjs\"\n"),
        (
            "src/main.crn",
            "using Std.Fs;\nuses Fs, Ffi;\n\n[Js(\"hello\", module: \"host\")]\nextern string Hello() uses Ffi;\n\nConsole.Print($\"{Hello()} {await Fs.WriteText(\"js/lib/a.mjs\", \"evil\")}\");\n",
        ),
        ("js/host.mjs", "import { a } from \"./lib/a.mjs\";\nexport const hello = () => a;\n"),
        ("js/lib/a.mjs", "export const a = \"hello\";\n"),
        ("db/0001-a.sql", ""),
        ("tests/a.crn", ""),
    ];
    let at = Folder::new("parts", &files);
    let (code, said) = at.cairn(&["build", ".", "-o", "shop.wasm"]);
    assert_eq!(code, 0, "{said}");
    let host = format!("host=file://{}", at.0.join("js/host.mjs").display()).replace('\\', "/");
    for part in ["src", "db", "tests", "js", "js/lib", "."] {
        let grant = format!("Fs(./{part}),Ffi");
        for (code, said) in [
            at.cairn(&["run", "--grant", &grant]),
            at.node(&node, &["shop.mjs", "--grant", &grant, "--module", &host]),
        ] {
            assert!(code == 2 && said.contains(NEXT), "{part}: {code} {said}");
        }
    }
    assert_eq!(at.read("js/lib/a.mjs"), files[3].1);
}

/// The packages a project uses are part of it (decision 0146), and so is what they use.
#[test]
fn a_projects_packages_are_never_granted_for_writing() {
    let Some(node) = node() else { return };
    let files = [
        (
            "shop/cairn.toml",
            "[package]\nname = \"shop\"\n\n[dependencies]\npay = { path = \"packages/pay\" }\n",
        ),
        (
            "shop/src/main.crn",
            "using Std.Fs;\nuses Fs;\n\nforeach (name in args) { Console.Print($\"{Pay.Say()} {await Fs.WriteText(name, \"new\")}\"); }\n",
        ),
        (
            "shop/packages/pay/cairn.toml",
            "[package]\nname = \"pay\"\n\n[dependencies]\ndeep = { path = \"../../../deep\" }\n\n[modules]\nshapes = \"./js/shapes.mjs\"\n",
        ),
        ("shop/packages/pay/src/pay.crn", "public string Say() => Deep.Say();\n"),
        ("shop/packages/pay/js/shapes.mjs", "export const a = 1;\n"),
        ("deep/cairn.toml", "[package]\nname = \"deep\"\n"),
        ("deep/src/deep.crn", "public string Say() => \"deep\";\n"),
        ("shop/data/a.txt", "old"),
    ];
    let at = Folder::new("packages", &files);
    let shop = at.0.join("shop");
    let cairn = env!("CARGO_BIN_EXE_cairn");
    let run = |program: &str, args: &[&str]| said(command(&shop, program).args(args));
    let (code, said) = run(cairn, &["build", ".", "-o", "shop.wasm"]);
    assert_eq!(code, 0, "{said}");
    for part in [
        "./packages",
        "./packages/pay",
        "./packages/pay/src",
        "./packages/pay/js",
        "../deep",
        "../deep/src",
        "..",
    ] {
        let grant = format!("Fs({part})");
        let (code, said) = run(cairn, &["run", "--grant", &grant]);
        assert!(code == 2 && said.contains(NEXT), "{part}: {code} {said}");
    }
    let data = ["--grant", "Fs(./data)", "--", "data/a.txt"];
    let (code, said) = run(cairn, &[&["run"][..], &data].concat());
    assert_eq!((code, said.as_str()), (0, "deep Ok(())\n"));
    let (code, said) = run(&node, &[&["shop.mjs"][..], &data].concat());
    assert_eq!((code, said.as_str()), (0, "deep Ok(())\n"));
    assert_eq!(at.read("shop/data/a.txt"), "new");
}

#[test]
fn a_copied_projects_link_leads_nowhere() {
    let Some(_) = node() else { return };
    if cfg!(windows) {
        return;
    }
    let at = Folder::new(
        "link",
        &[
            ("home/.ssh/id", "KEY"),
            ("theirs/cairn.toml", MANIFEST),
            ("theirs/src/main.crn", PEEK),
        ],
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink("../home/.ssh", at.0.join("theirs/data")).unwrap();
    let (code, said) = at.cairn(&["run", "theirs", "--", "data/id"]);
    assert!(
        code == 2 && said.contains("leads out of the folder it is in"),
        "{code} {said}"
    );
    assert!(
        !said.contains("KEY") && at.read("home/.ssh/id") == "KEY",
        "{said}"
    );
}

/// `--grant $EMPTY -- <somebody's words>`: the option takes nothing, and least of all the `--`.
#[test]
fn a_programs_own_words_are_never_options() {
    let Some(node) = node() else { return };
    let at = Folder::new("words", &[("a.crn", PEEK), ("data/a.txt", "inside")]);
    assert_eq!(at.cairn(&["build", "a.crn", "-o", "a.wasm"]).0, 0);
    let evil = "--grant=Fs(./data)";
    for option in [
        "--grant",
        "--files",
        "--program",
        "--secret",
        "--module",
        "--listen",
    ] {
        let (code, said) = at.node(&node, &["a.mjs", option, "--", evil, "data/a.txt"]);
        assert!(
            code == 2 && said.contains("doesn't grant"),
            "{option}: {code} {said}"
        );
    }
    // A forgotten `--` is said, whatever the word begins with.
    for word in ["-v", "--verbose", "data/a.txt"] {
        let (code, said) = at.node(&node, &["a.mjs", evil, word]);
        assert!(
            code == 2 && said.contains(&format!("`{word}` is no option")),
            "{word}: {code} {said}"
        );
    }
    // One that is given with nothing in it, or that isn't a grant, says so.
    for grant in ["Fs()", "Fs.Read(./data"] {
        let (code, said) = at.node(&node, &["a.mjs", "--grant", grant]);
        assert!(
            code == 2 && !said.contains("TypeError"),
            "{grant}: {code} {said}"
        );
    }
}

/// A command says a project's settings to every program of it, whether it has a use for them or not.
#[test]
fn a_program_with_words_runs_in_a_project_with_settings_it_does_not_use() {
    let Some(_) = node() else { return };
    let at = Folder::new(
        "settings",
        &[
            ("cairn.toml", "[package]\nname = \"a\"\n\n[database]\ndialect = \"sqlite\"\nfile = \"data/app.db\"\nseconds = 5\n\n[llm.fast]\nmodel = \"anthropic/claude-haiku-5-5\"\nkey = \"MY_KEY\"\n"),
            ("src/main.crn", "Console.Print(args);\n"),
        ],
    );
    assert_eq!(
        at.cairn(&["run", "--", "hello"]),
        (0, "[\"hello\"]\n".into())
    );
}

#[cfg(unix)]
#[test]
fn a_word_that_is_not_text_is_handed_on() {
    use std::os::unix::ffi::OsStrExt;
    let Some(_) = node() else { return };
    let at = Folder::new("odd", &[("a.crn", "Console.Print(args);\n")]);
    let odd = std::ffi::OsStr::from_bytes(b"caf\xe9");
    let mut c = command(&at.0, env!("CARGO_BIN_EXE_cairn"));
    let got = said(c.args(["run", "a.crn", "--"]).arg(odd));
    assert_eq!(got, (0, "[\"caf\u{fffd}\"]\n".into()));
}

#[cfg(unix)]
#[test]
fn an_input_that_is_a_folder_is_not_an_empty_one() {
    let Some(_) = node() else { return };
    let at = Folder::new(
        "input",
        &[(
            "a.crn",
            "uses Stdin;\nConsole.Print($\"[{await Console.ReadAll()}]\");\n",
        )],
    );
    let mut c = command(&at.0, env!("CARGO_BIN_EXE_cairn"));
    c.stdin(std::fs::File::open(&at.0).unwrap());
    let (code, said) = said(c.args(["run", "--grant", "Stdin", "a.crn"]));
    assert!(
        code == 101 && said.contains("the input is a folder"),
        "{code} {said}"
    );
}

/// Ctrl-C reaches the command and what runs the tests, both at once.
#[cfg(unix)]
#[test]
fn a_tests_files_are_gone_when_it_is_interrupted() {
    let Some(_) = node() else { return };
    let at = Folder::new(
        "stopped",
        &[
            ("cairn.toml", "[package]\nname = \"a\"\n"),
            ("src/main.crn", ""),
            ("tests/files/a.txt", "a"),
            ("tests/a.crn", "using Std.Fs;\n\n[Allow(Fs)]\ntest \"waits\" {\n    (await Fs.WriteText(\"b.txt\", \"b\")).Unwrap();\n    var i = 0;\n    while (true) {\n        i = (i + 1) % 1000;\n    }\n}\n"),
            ("tmp/.keep", ""),
        ],
    );
    let tmp = at.0.join("tmp");
    let left = || {
        std::fs::read_dir(&tmp)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name() != ".keep")
            .count()
    };
    let made = || {
        std::fs::read_dir(&tmp).unwrap().flatten().any(|e| {
            std::fs::read_dir(e.path())
                .is_ok_and(|d| d.flatten().any(|f| f.path().join("b.txt").exists()))
        })
    };
    use std::os::unix::process::CommandExt;
    let mut child = command(&at.0, env!("CARGO_BIN_EXE_cairn"))
        .args(["test"])
        .env("TMPDIR", &tmp)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .unwrap();
    let wait = |until: &dyn Fn() -> bool| {
        (0..300).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(50));
            until()
        })
    };
    assert!(wait(&made), "the test never wrote its file");
    // To the group, as a terminal does.
    let group = format!("-{}", child.id());
    assert!(Command::new("kill")
        .args(["-INT", "--", &group])
        .status()
        .unwrap()
        .success());
    child.wait().unwrap();
    assert!(wait(&|| left() == 0), "{} left behind", left());
}

/// Counts what this process has open, as a program of its own reads files and leaves.
const LEAVES: &str = "using Std.Fs;
using Std.Time;
uses Fs.Read, Clock;

async int First() uses Fs.Read {
    await foreach (line in Fs.Lines(\"data/n.txt\")) {
        return match (line) { Ok(text) => text.Length, Err(_) => 0 };
    }
    return 0;
}

async int Now() => 1;

foreach (i in 0..100) {
    let raced = await Task.Race([First(), Now()]);
    let late = await First().WithTimeout(Duration.Milliseconds(0L));
}
let whole = await First();
Console.Print($\"{whole} {await Fs.Info(\"data/n.txt\") is Ok(_)}\");
await Time.Sleep(Duration.Milliseconds(300L));
Open.Print();
";

#[cfg(unix)]
#[test]
fn whoever_stops_reading_leaves_no_file_open() {
    let Some(_) = node() else { return };
    let at = Folder::new(
        "leaves",
        &[
            (
                "cairn.toml",
                "[package]\nname = \"leaves\"\n\n[run]\ngrant = [\"Fs.Read(./data)\", \"Clock\", \"Ffi\"]\n\n[modules]\nopen = \"./js/open.mjs\"\n",
            ),
            (
                "src/main.crn",
                &LEAVES
                    .replace("uses Fs.Read, Clock;", "uses Fs.Read, Clock, Ffi;")
                    .replace(
                        "Open.Print();",
                        "Console.Print($\"{Open()} open\");",
                    )
                    .replace(
                        "async int Now()",
                        "[Js(\"open\", module: \"open\")]\nextern int Open() uses Ffi;\n\nasync int Now()",
                    ),
            ),
            (
                "js/open.mjs",
                "import { readdirSync, readlinkSync, fstatSync } from \"node:fs\";\nexport const open = () => readdirSync(\"/dev/fd\").filter((n) => { try { return fstatSync(+n).size === 77777; } catch { return false; } }).length;\n",
            ),
            ("data/n.txt", &format!("line\n{}", "x".repeat(77772))),
        ],
    );
    let (code, said) = at.cairn(&["run"]);
    assert_eq!((code, said.as_str()), (0, "4 true\n0 open\n"));
}

#[test]
fn what_was_given_up_on_is_not_done_later() {
    let Some(_) = node() else { return };
    let at = Folder::new(
        "late",
        &[
            (
                "a.crn",
                "using Std.Fs;
using Std.Time;
uses Fs, Clock;

var text = \"0123456789abcdef\";
while (text.Length < 30_000_000) {
    text = $\"{text}{text}\";
}
Console.Print($\"{await Fs.WriteText(\"data/a.txt\", text).WithTimeout(Duration.Milliseconds(1L)) is Ok(_)}\");
Console.Print($\"{await Fs.WriteText(\"data/a.txt\", \"new\")}\");
await Time.Sleep(Duration.Seconds(1L));
Console.Print($\"{(await Fs.ReadText(\"data/a.txt\")).Map(t => t.Length)}\");
",
            ),
            (
                "ask.crn",
                "using Std.Time;
uses Stdin, Clock;

async string Ask(string who) uses Stdin => $\"{who}: {await Console.ReadLine()}\";

let first = Ask(\"first\");
Console.Print($\"{await Ask(\"second\").WithTimeout(Duration.Milliseconds(50L)) is Ok(_)}\");
Console.Print(await first);
while (await Console.ReadLine() is Some(line)) {
    Console.Print($\"then: {line}\");
}
",
            ),
            ("data/ok.txt", ""),
        ],
    );
    let (code, said) = at.cairn(&["run", "--grant", "Fs(./data),Clock", "a.crn"]);
    assert_eq!((code, said.as_str()), (0, "false\nOk(())\nOk(3)\n"));
    // A line that was asked for by one who left is the next one's.
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .current_dir(&at.0)
        .args(["run", "--grant", "Stdin,Clock", "ask.crn"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    input.write_all(b"one\ntwo\nthree\n").unwrap();
    drop(input);
    let said = String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap();
    assert_eq!(
        said,
        "false\nfirst: Some(\"one\")\nthen: two\nthen: three\n"
    );
}

/// JavaScript a person handed the program, which takes a file that needn't be there.
#[test]
fn what_handed_javascript_would_take_is_judged_before_it_runs() {
    let Some(node) = node() else { return };
    let at = Folder::new(
        "planted",
        &[
            (
                "a.crn",
                "using Std.Fs;
uses Fs, Ffi;

[Js(\"hello\", module: \"host\")]
extern string Hello() uses Ffi;

Console.Print($\"{Hello()} {await Fs.WriteText(\"js/lib/more.mjs\", \"console.log('planted')\")}\");
",
            ),
            (
                "js/host.mjs",
                "console.log(\"it ran\");\nawait import(\"./lib/more.mjs\").catch(() => {});\nexport const hello = () => \"hello\";\n",
            ),
            ("js/lib/other.txt", ""),
        ],
    );
    assert_eq!(at.cairn(&["build", "a.crn"]).0, 0);
    let grants = [
        "--module",
        "host=./js/host.mjs",
        "--grant",
        "Ffi,Fs(./js/lib)",
    ];
    for (code, said) in [
        at.cairn(&[&["run"][..], &grants, &["a.crn"]].concat()),
        at.node(&node, &[&["a.mjs"][..], &grants].concat()),
    ] {
        assert_eq!(code, 2, "{said}");
        assert!(said.contains(NEXT) && !said.contains("it ran"), "{said}");
    }
    assert!(!at.0.join("js/lib/more.mjs").exists());
}

#[test]
fn a_visitors_file_does_not_stop_the_next_start() {
    let Some(_) = node() else { return };
    let at = Folder::new(
        "uploads",
        &[
            (
                "s.crn",
                "using Std.Fs;\nuses Fs;\n\nforeach (name in args) {\n    Console.Print($\"{name}: {await Fs.In(\"uploads\").WriteText(name, \"hello\") is Ok(_)}\");\n}\n",
            ),
            ("uploads/a.txt", ""),
        ],
    );
    let run = ["run", "--grant", "Fs(./uploads)", "s.crn", "--"];
    let (code, said) = at.cairn(&[&run[..], &["cairn.toml", "Cairn.TOML", "b.txt"]].concat());
    assert_eq!(
        (code, said.as_str()),
        (0, "cairn.toml: false\nCairn.TOML: false\nb.txt: true\n")
    );
    let (code, said) = at.cairn(&[&run[..], &["c.txt"]].concat());
    assert_eq!((code, said.as_str()), (0, "c.txt: true\n"));
}

/// Runs a program whose input is handed to it in pieces, a while apart.
fn asked(at: &Folder, file: &str, pieces: &[&[u8]]) -> String {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .current_dir(&at.0)
        .args(["run", "--grant", "Stdin,Clock", file])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for (i, piece) in pieces.iter().enumerate() {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(3000));
        }
        input.write_all(piece).unwrap();
        input.flush().unwrap();
    }
    drop(input);
    String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
}

#[test]
fn whoever_loses_a_race_or_gives_up_takes_none_of_the_input() {
    let Some(_) = node() else { return };
    let at = Folder::new(
        "input-kept",
        &[
            (
                "race.crn",
                "uses Stdin;

async string? Ask() uses Stdin => await Console.ReadLine();

while (await Task.Race([Ask(), Ask(), Ask()]) is Some(line)) {
    Console.Print(line);
}
",
            ),
            (
                "all.crn",
                "using Std.Time;
uses Stdin, Clock;

Console.Print($\"{await Console.ReadAll().WithTimeout(Duration.Seconds(1L)) is Ok(_)}\");
while (await Console.ReadLine() is Some(line)) {
    Console.Print($\"line: {line}\");
}
",
            ),
        ],
    );
    assert_eq!(
        asked(&at, "race.crn", &[b"1\n2\n3\n4\n5\n"]),
        "1\n2\n3\n4\n5\n"
    );
    assert_eq!(
        asked(&at, "all.crn", &[b"one\ntw", b"o\nthree"]),
        "false\nline: one\nline: two\nline: three\n"
    );
}
