//! Runs `cairn check` on every project under `tests/corpus/projects/` and compares what it
//! says with the `.stderr` file beside the project's folder (decision 0039).
//! `CAIRN_BLESS=1 cargo test -p cairn --test projects` accepts new output; read the diff.

use std::path::{Path, PathBuf};
use std::process::Command;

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
    assert!(dirs.len() >= 4, "found only {} projects", dirs.len());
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
            continue;
        }
        let expected = std::fs::read_to_string(&expected_path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        if said != expected {
            failures.push(format!(
                "== {name}\n--- expected\n{expected}--- said\n{said}"
            ));
        }
        // A project named after a code produces it; one that isn't has no errors or says
        // which it has in its expected output.
        if let Some(code) = name.split('-').next().filter(|c| c.starts_with('C')) {
            assert!(
                said.contains(&format!("[{code}]")),
                "{name} doesn't produce {code}"
            );
            assert!(!out.status.success(), "{name}");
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
