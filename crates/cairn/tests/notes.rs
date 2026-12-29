//! Files, what a program is handed, and its input (decision 0132): `tests/host/notes.crn`,
//! run by `notes.mjs` as somebody at a command line would, and by a program of its own.
//! `scripts/test-files.mjs` is where the attacks on the files are. Needs Node.js 24 or later;
//! without it these tests say so and pass. `CAIRN_BLESS=1` records what the script prints.

use std::path::{Path, PathBuf};
use std::process::Command;

fn node() -> Option<String> {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let out = Command::new(&node).arg("--version").output().ok()?;
    let version = String::from_utf8_lossy(&out.stdout);
    let major: u32 = version
        .trim()
        .trim_start_matches('v')
        .split('.')
        .next()?
        .parse()
        .ok()?;
    (out.status.success() && major >= 24).then_some(node)
}

fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/host")
}

/// What the script prints, given `rest`, with this program's own place taken out of it.
fn said(node: &str, rest: &[&str]) -> String {
    let out = Command::new(node)
        .arg(source().join("notes.mjs"))
        .args(rest)
        .output()
        .unwrap();
    let said = [out.stdout, out.stderr].concat();
    let shown = source().join("notes.crn").display().to_string();
    String::from_utf8_lossy(&said)
        .replace(&shown.replace('\\', "/"), "notes.crn")
        .replace(&shown, "notes.crn")
}

/// Holds `got` to the file of that name, or records it there.
fn expect(file: &str, got: &str) {
    let path = source().join(file);
    if std::env::var_os("CAIRN_BLESS").is_some() {
        std::fs::write(&path, got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(got, want, "{} (CAIRN_BLESS=1 records it)", path.display());
}

#[test]
fn a_program_reads_its_files_its_words_and_its_input() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    let dir = std::env::temp_dir().join(format!("cairn-notes-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cairn = env!("CARGO_BIN_EXE_cairn");
    let program = source().join("notes.crn").display().to_string();
    let built = Command::new(cairn)
        .args(["build", &program, "-o"])
        .arg(dir.join("notes.wasm"))
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    let loader = dir.join("notes.mjs").display().to_string();
    let run = said(&node, &["--", cairn, "run", &program]);
    let alone = said(&node, &["--", &node, &loader]);
    let inside = said(&node, &["inside", &loader]);
    std::fs::remove_dir_all(&dir).ok();
    expect("notes-run.txt", &run);
    expect("notes-built.txt", &alone);
    expect("notes-inside.txt", &inside);
}

/// What an agent sends comes in on the same input the program would read.
#[test]
fn a_program_that_reads_its_input_is_not_an_agents_server() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    let dir = std::env::temp_dir().join(format!("cairn-notes-stdio-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("a.crn"),
        "using Std.Agents;\nusing Std.Http;\nusing Std.Mcp;\n\n/// Says hello.\n[Tool]\nasync string Hello() uses Stdin => $\"hi {await Console.ReadLine()}\";\n\nuses Serve, Agent, Stdin;\nawait Http.Serve(r => await Mcp.Answer(r, [Hello]));\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(["run", "a.crn", "--grant", "Serve,Agent,Stdin"])
        .args(["--listen", "stdio"])
        .env("CAIRN_NODE", node)
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    assert!(err.contains("`--listen stdio`"), "{err}");
}

/// Copies `from`, a folder, to `to`.
fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let (at, name) = (entry.path(), entry.file_name());
        // The database of whoever uses the app here.
        if name == "store" {
            continue;
        }
        match at.is_dir() {
            true => copy(&at, &to.join(name)),
            false => drop(std::fs::copy(&at, to.join(name)).unwrap()),
        }
    }
}

/// The film recommender reads its films from a file the first time, and from its database after that,
/// and the titles from its command line (Phase 7, milestones 1 and 4). A title asks no model.
#[test]
fn the_film_recommender_reads_its_films_and_its_titles() {
    let Some(_) = node() else {
        return eprintln!("needs Node.js 24: skipped");
    };
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/films");
    if !app.join("cairn.toml").is_file() {
        // A repository of its own (decision 0136): CI fetches it, and has to.
        assert!(std::env::var_os("CI").is_none(), "scripts/fetch-films.sh");
        return eprintln!("needs scripts/fetch-films.sh: skipped");
    }
    let films = |at: &str| std::fs::read(app.join(at).join("data/films.tsv")).unwrap();
    assert!(
        films(".") == films("tests/files"),
        "the copy its tests read isn't the app's own: copy it again"
    );
    let dir = std::env::temp_dir().join(format!("cairn-films-{}", std::process::id()));
    copy(&app, &dir);
    let cairn = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
            .args(args)
            .current_dir(&dir)
            .env("ANTHROPIC_API_KEY", "sk_demo_never_sent")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned();
        assert!(out.status.success(), "{args:?}\n{said}");
        said
    };
    cairn(&["db", "migrate", "--apply"]);
    let titles = ["  toy STORY", "--grant", "qqqqqqqqqqqqqqqqqqqq"];
    let ask = [&["run", "--"][..], &titles[..]].concat();
    let first = cairn(&ask);
    let kept = "4803 films are in the database now.\n";
    assert!(first.starts_with(kept), "{first}");
    let said = cairn(&ask);
    assert_eq!(first.strip_prefix(kept), Some(&said[..]));
    assert!(
        said.starts_with("Recommendations for: Toy Story (1995)\n"),
        "{said}"
    );
    assert!(
        said.contains("Could not find a film matching 'qqqqqqqqqqqqqqqqqqqq'"),
        "{said}"
    );
    assert_eq!(said.matches("Recommendations for: ").count(), 1, "{said}");
    std::fs::remove_dir_all(&dir).unwrap();
}
