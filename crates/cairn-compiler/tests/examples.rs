//! Every sample program in `examples/` must parse with no diagnostics (Phase 1, milestone 1).

use cairn_compiler::check::check_file;
use cairn_compiler::diag::SourceFile;
use cairn_compiler::syntax::parse_file;
use std::path::PathBuf;

fn examples() -> Vec<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("examples/ exists")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "crn"))
        .collect();
    files.sort();
    files
}

#[test]
fn there_are_thirteen_examples() {
    assert_eq!(examples().len(), 13);
}

#[test]
fn every_example_type_checks() {
    let mut report = String::new();
    for path in examples() {
        let text = std::fs::read_to_string(&path).unwrap();
        let (file, _) = parse_file(&text);
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let source = SourceFile::new(name, text.clone());
        for d in check_file(&file, &text) {
            // An example of the AI library, whose namespace isn't there yet (C0301).
            if d.code == "C0301" {
                continue;
            }
            report.push_str(&d.render(&source));
        }
    }
    assert!(report.is_empty(), "\n{report}");
}

#[test]
fn every_example_parses() {
    let mut report = String::new();
    for path in examples() {
        let text = std::fs::read_to_string(&path).unwrap();
        let (file, diags) = parse_file(&text);
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        assert!(!file.decls.is_empty(), "{name} parsed to nothing");
        let source = SourceFile::new(name, text);
        for d in &diags {
            report.push_str(&d.render(&source));
        }
    }
    assert!(report.is_empty(), "\n{report}");
}
