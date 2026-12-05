//! Runs `cairn check` on every project under `tests/corpus/projects/` and compares what it
//! says with the `.stderr` file beside the project's folder (decision 0039). A project
//! with a `.stdout` beside it is run, and one with a `.tests` has its tests run.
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
