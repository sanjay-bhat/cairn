//! Runs `cairn check` on every project under `tests/corpus/projects/` and compares what it
//! says with the `.stderr` file beside the project's folder (decision 0039). A project
//! with a `.stdout` beside it is run, one with a `.tests` has its tests run, and one with an
//! `.interface` has what its namespaces offer printed (`cairn check --emit interface`).
//! `CAIRN_BLESS=1 cargo test -p cairn --test projects` accepts new output; read the diff.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Is there a Node.js that can run what `cairn build` makes (22 or later)?
fn node_ok() -> bool {
    Command::new("node")
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .trim()
                .trim_start_matches('v')
                .split('.')
                .next()?
                .parse::<u32>()
                .ok()
        })
        .is_some_and(|major| major >= 22)
}

/// A report of `cairn test` without how long each test took: ` (0.52 ms)` at a line's end.
fn without_times(report: &str) -> String {
    report
        .replace("\r\n", "\n")
        .lines()
        .map(|line| match line.rfind(" (") {
            Some(at) if line.ends_with(" ms)") => &line[..at],
            _ => line,
        })
        .map(|line| format!("{line}\n"))
        .collect()
}

fn projects_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/projects")
}

#[test]
fn every_corpus_project_says_what_is_expected() {
    let bless = std::env::var_os("CAIRN_BLESS").is_some();
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(projects_dir())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    assert!(dirs.len() >= 6, "found only {} projects", dirs.len());
    let mut failures = Vec::new();
    for dir in &dirs {
        let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
            .arg("check")
            .current_dir(dir)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n");
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        // Like every corpus program: no internal compiler error, whatever else is said.
        assert!(!said.contains("C0399"), "{name}: {said}");
        let expected_path = dir.with_extension("stderr");
        if bless {
            std::fs::write(&expected_path, &said).unwrap();
        } else {
            let expected = std::fs::read_to_string(&expected_path)
                .unwrap_or_default()
                .replace("\r\n", "\n");
            if said != expected {
                failures.push(format!(
                    "== {name}\n--- expected\n{expected}--- said\n{said}"
                ));
            }
        }
        // A project with a `.stdout` beside it runs, and prints exactly that.
        let stdout_path = dir.with_extension("stdout");
        if (stdout_path.exists() || bless && out.status.success()) && node_ok() {
            let run = Command::new(env!("CARGO_BIN_EXE_cairn"))
                .arg("run")
                .current_dir(dir)
                .output()
                .unwrap();
            let printed = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
            if bless {
                if run.status.success() && !printed.is_empty() {
                    std::fs::write(&stdout_path, &printed).unwrap();
                }
            } else {
                let expected = std::fs::read_to_string(&stdout_path)
                    .unwrap_or_default()
                    .replace("\r\n", "\n");
                if printed != expected || !run.status.success() {
                    failures.push(format!(
                        "== {name} (run)\n--- expected\n{expected}--- printed\n{printed}{}",
                        String::from_utf8_lossy(&run.stderr)
                    ));
                }
            }
        }
        // A project with a `.tests` beside it has its tests run, and `cairn test` says
        // exactly that, the times aside.
        let tests_path = dir.with_extension("tests");
        if (tests_path.exists() || bless && dir.join("tests").is_dir()) && node_ok() {
            let run = Command::new(env!("CARGO_BIN_EXE_cairn"))
                .arg("test")
                .current_dir(dir)
                .output()
                .unwrap();
            let reported = without_times(&String::from_utf8_lossy(&run.stdout));
            if bless {
                std::fs::write(&tests_path, &reported).unwrap();
            } else {
                let expected = std::fs::read_to_string(&tests_path)
                    .unwrap_or_default()
                    .replace("\r\n", "\n");
                if reported != expected {
                    failures.push(format!(
                        "== {name} (test)\n--- expected\n{expected}--- reported\n{reported}{}",
                        String::from_utf8_lossy(&run.stderr)
                    ));
                }
            }
        }
        // A project with an `.interface` beside it offers exactly that (decision 0040), and
        // with an `.interface-public` that to other packages.
        for (ext, flag) in [("interface", None), ("interface-public", Some("--public"))] {
            let path = dir.with_extension(ext);
            if !path.exists() {
                continue;
            }
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_cairn"));
            cmd.args(["check", "--emit", "interface"]).current_dir(dir);
            if let Some(flag) = flag {
                cmd.arg(flag);
            }
            let run = cmd.output().unwrap();
            let offered = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
            if bless {
                std::fs::write(&path, &offered).unwrap();
            } else {
                let expected = std::fs::read_to_string(&path)
                    .unwrap_or_default()
                    .replace("\r\n", "\n");
                if offered != expected || !run.status.success() {
                    failures.push(format!(
                        "== {name} ({ext})\n--- expected\n{expected}--- offered\n{offered}{}",
                        String::from_utf8_lossy(&run.stderr)
                    ));
                }
            }
        }
        // A project named after a code produces it; one that isn't has no errors or says
        // which it has in its expected output.
        if let Some(code) = name.split('-').next().filter(|c| c.starts_with('C')) {
            assert!(
                said.contains(&format!("[{code}]")),
                "{name} doesn't produce {code}"
            );
            // A warning doesn't fail the check.
            let warning = said.contains(&format!("warning[{code}]"));
            assert!(warning || !out.status.success(), "{name}");
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} corpus projects differ (CAIRN_BLESS=1 accepts the new output):\n\n{}",
        failures.len(),
        dirs.len(),
        failures.join("\n")
    );
}

#[test]
fn fmt_with_no_path_formats_the_projects_files_and_no_others() {
    let root = std::env::temp_dir().join(format!("cairn-fmt-project-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for dir in ["src/orders", "tests", "notes"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    std::fs::write(root.join("cairn.toml"), "[package]\nname = \"acme\"\n").unwrap();
    let messy = "int   Total()=>1;\n";
    for file in [
        "src/main.crn",
        "src/orders/total.crn",
        "tests/t.crn",
        "notes/n.crn",
    ] {
        std::fs::write(root.join(file), messy).unwrap();
    }
    let fmt = |dir: &Path, check: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cairn"));
        cmd.arg("fmt").current_dir(dir);
        if check {
            cmd.arg("--check");
        }
        cmd.output().unwrap()
    };
    // From a folder inside the project, with paths as seen from there.
    let out = fmt(&root.join("src/orders"), true);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(!out.status.success());
    assert!(
        said.contains("../main.crn:1: would be reformatted"),
        "{said}"
    );
    assert!(said.contains("total.crn:1: would be reformatted"), "{said}");
    assert!(said.contains("../../tests/t.crn:1:"), "{said}");
    assert!(!said.contains("notes"), "{said}");
    assert!(fmt(&root, false).status.success());
    assert!(fmt(&root, true).status.success());
    let read = |file: &str| std::fs::read_to_string(root.join(file)).unwrap();
    assert_eq!(read("src/orders/total.crn"), "int Total() => 1;\n");
    // A folder that isn't the project's `src/` or `tests/` is left as it is.
    assert_eq!(read("notes/n.crn"), messy);
    let _ = std::fs::remove_dir_all(&root);
}

/// Every project in `examples/` checks with nothing to say, runs, and passes its tests: what
/// milestone 1 of Phase 4 promised (a program of several files in two namespaces). The film
/// recommender, milestone 3's application, is held to the same where it has been fetched.
#[test]
fn the_example_projects_check_run_and_pass_their_tests() {
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = 0;
    let dirs = ["examples", "apps"]
        .iter()
        .filter_map(|d| std::fs::read_dir(top.join(d)).ok())
        .flatten()
        .map(|e| e.unwrap().path());
    for dir in dirs {
        if !dir.join("cairn.toml").is_file() {
            continue;
        }
        found += 1;
        let cairn = |what: &str| {
            Command::new(env!("CARGO_BIN_EXE_cairn"))
                .arg(what)
                .current_dir(&dir)
                .output()
                .unwrap()
        };
        let check = cairn("check");
        let said = String::from_utf8_lossy(&check.stderr);
        assert!(
            check.status.success() && said.contains("no errors") && !said.contains("warning"),
            "{}: {said}",
            dir.display()
        );
        if !node_ok() {
            continue;
        }
        // A library (`examples/15-shared-rules`) has no entry to run, and a service with a
        // database (`examples/17-orders`) is run by `db/example.rs`, in a copy of its own.
        let manifest = std::fs::read_to_string(dir.join("cairn.toml")).unwrap();
        if dir.join("src/main.crn").is_file() && !manifest.contains("[database]") {
            let run = cairn("run");
            assert!(
                run.status.success(),
                "{}: {}",
                dir.display(),
                String::from_utf8_lossy(&run.stderr)
            );
        }
        let test = cairn("test");
        let report = String::from_utf8_lossy(&test.stdout);
        assert!(
            test.status.success() && report.contains("all passed"),
            "{}: {report}",
            dir.display()
        );
    }
    assert!(found >= 2, "no project in examples/");
}
