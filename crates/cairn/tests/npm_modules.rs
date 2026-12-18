//! npm packages in `[modules]`, pinned by version and integrity (decision 0068, item 10),
//! with `cairn` run as a process: `cairn check` and `cairn run` hold what npm installed to
//! the pin, `cairn run` hands the package over by its name from under the project's
//! `node_modules` and leaves nothing there, and `cairn why` says the binding can do
//! whatever the host can. The package is a stand-in written here, as npm would install it.
//! Needs Node.js 22 or later for the run; without it that part says so and passes.

use std::path::{Path, PathBuf};
use std::process::Command;

const HASH: &str =
    "sha512-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==";

fn node_ok() -> bool {
    Command::new(std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into()))
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// A project that binds `burst`, pinned to the stand-in `fake-burst` 1.2.3, installed.
fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cairn-npm-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let files = [
        (
            "cairn.toml",
            format!(
                "[package]\nname = \"party\"\n\n[run]\ngrant = [\"Ffi\"]\n\n[modules]\n\"burst\" = {{ npm = \"fake-burst\", version = \"1.2.3\", integrity = \"{HASH}\" }}\n"
            ),
        ),
        (
            "src/main.crn",
            "uses Ffi;\n\n[Js(\"Burst\", module: \"burst\")]\nextern int Burst(int n) uses Ffi;\n\nConsole.Print(Burst(4));\n".into(),
        ),
        (
            "package-lock.json",
            format!(
                r#"{{"name":"party","lockfileVersion":3,"requires":true,"packages":{{"":{{"dependencies":{{"fake-burst":"1.2.3"}}}},"node_modules/fake-burst":{{"version":"1.2.3","resolved":"https://registry.npmjs.org/fake-burst/-/fake-burst-1.2.3.tgz","integrity":"{HASH}"}}}}}}"#
            ),
        ),
        (
            "node_modules/fake-burst/package.json",
            r#"{"name":"fake-burst","version":"1.2.3","type":"module","exports":"./index.js"}"#.into(),
        ),
        (
            "node_modules/fake-burst/index.js",
            "export function Burst(n) {\n  return n * 7;\n}\n".into(),
        ),
    ];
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

fn edit(dir: &Path, path: &str, from: &str, to: &str) {
    let file = dir.join(path);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains(from), "{path} has no {from:?}");
    std::fs::write(file, text.replacen(from, to, 1)).unwrap();
}

#[test]
fn a_pinned_package_is_checked_and_run_from_node_modules() {
    let dir = project("runs");
    let (code, _, err) = cairn(&dir, &["check"]);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("no errors"), "{err}");
    if !node_ok() {
        eprintln!("no Node.js: the run isn't tried");
        return;
    }
    let (code, out, err) = cairn(&dir, &["run", "src/main.crn"]);
    assert_eq!((code, out.as_str()), (0, "28\n"), "{err}");
    // The folder it ran from, under `node_modules`, is gone, and so is `.cairn`.
    assert!(!dir.join("node_modules/.cairn").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_npm_installed_must_be_what_was_pinned() {
    let cases: [(&str, &str, &str, &str, &str); 4] = [
        (
            "integrity",
            "package-lock.json",
            "sha512-AAAA",
            "sha512-BBBB",
            "isn't the one cairn.toml pins",
        ),
        (
            "version",
            "node_modules/fake-burst/package.json",
            "1.2.3",
            "1.2.4",
            "node_modules has 1.2.4",
        ),
        (
            "script",
            "package-lock.json",
            "\"integrity\"",
            "\"hasInstallScript\":true,\"integrity\"",
            "runs a script when it is installed",
        ),
        (
            "unpinned",
            "cairn.toml",
            &format!("{{ npm = \"fake-burst\", version = \"1.2.3\", integrity = \"{HASH}\" }}"),
            "\"fake-burst\"",
            "without pinning it",
        ),
    ];
    for (name, path, from, to, says) in cases {
        let dir = project(name);
        edit(&dir, path, from, to);
        for args in [&["check"][..], &["run", "src/main.crn"][..]] {
            let (code, out, err) = cairn(&dir, args);
            assert_ne!(
                code,
                0,
                "{name}: `cairn {}` passed: {out}{err}",
                args.join(" ")
            );
            assert!(
                err.contains(says),
                "{name}: `cairn {}` said: {err}",
                args.join(" ")
            );
            assert!(out.is_empty(), "{name}: the program ran: {out}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    // No lock file at all.
    let dir = project("lockless");
    std::fs::remove_file(dir.join("package-lock.json")).unwrap();
    let (code, _, err) = cairn(&dir, &["check"]);
    assert_ne!(code, 0);
    assert!(
        err.contains("no package-lock.json")
            && err.contains("npm install --ignore-scripts --save-exact fake-burst@1.2.3"),
        "{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn why_says_a_binding_can_do_whatever_the_host_can() {
    let dir = project("why");
    let (code, out, err) = cairn(&dir, &["why", "Ffi"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("Burst (src/main.crn:4) uses Ffi, and binds the JavaScript module `burst`, which can do whatever the host can"),
        "{out}"
    );
    let (code, out, err) = cairn(&dir, &["check", "--emit", "reach"]);
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains(r#""modules":[{"name":"burst","npm":"fake-burst","version":"1.2.3"}]"#),
        "{out}"
    );
    assert!(out.contains(r#""module":"burst""#), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}
