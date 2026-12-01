//! The formatter over every program in the repository: it changes only white space, it's
//! stable (formatting twice changes nothing), and the examples and the programs the corpus
//! runs are already in its style.

use cairn_compiler::syntax::format::format;
use cairn_compiler::syntax::lexer::lex;
use std::path::{Path, PathBuf};

fn programs(dir: &str) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "crn") {
                out.push(p);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(dir);
    let mut out = Vec::new();
    walk(&root, &mut out);
    out.sort();
    assert!(!out.is_empty(), "no programs under {dir}");
    out
}

/// The tokens of a program as text, which is what has to survive formatting.
fn tokens(src: &str) -> Vec<String> {
    lex(src)
        .0
        .iter()
        .map(|t| src[t.span.start as usize..t.span.end as usize].to_string())
        .collect()
}

#[test]
fn formatting_changes_only_white_space_and_is_stable() {
    for dir in ["examples", "tests/corpus", "site"] {
        for path in programs(dir) {
            let src = std::fs::read_to_string(&path).unwrap();
            // A program with a lexing error is left alone; that's its own test below.
            let Ok(once) = format(&src) else { continue };
            assert_eq!(tokens(&src), tokens(&once), "{}", path.display());
            let twice = format(&once).unwrap();
            assert_eq!(once, twice, "not stable: {}", path.display());
        }
    }
}

#[test]
fn the_examples_and_run_corpus_are_formatted() {
    for dir in ["examples", "tests/corpus/run", "site"] {
        for path in programs(dir) {
            let src = std::fs::read_to_string(&path).unwrap();
            assert_eq!(
                format(&src).unwrap(),
                src,
                "run `cairn fmt {}`",
                path.display()
            );
        }
    }
}

#[test]
fn a_messy_program_comes_out_in_the_one_style() {
    let messy = include_str!("format/messy.crn");
    let tidy = include_str!("format/tidy.crn");
    assert_eq!(format(messy).unwrap(), tidy);
    assert_eq!(format(tidy).unwrap(), tidy);
}

#[test]
fn what_cannot_be_split_into_tokens_is_refused() {
    assert!(format("let s = \"never closed;\n").is_err());
}

#[test]
fn a_file_that_does_not_parse_keeps_its_ambiguous_spacing() {
    // No parse, so nobody knows whether `<` compares: it stays as written, and the rest
    // is still formatted.
    let src = "let x=a<b;\nlet y = = 2;\n";
    assert_eq!(format(src).unwrap(), "let x = a<b;\nlet y = = 2;\n");
}
