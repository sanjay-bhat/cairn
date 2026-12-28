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
