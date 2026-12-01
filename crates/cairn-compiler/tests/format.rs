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

#[test]
fn what_the_first_review_found_stays_fixed() {
    // Blocks on continuation lines, `{` on its own line after a heading, a block that
    // stands alone, nested `if`/`else` without braces, `:` before interfaces, `??` and
    // `?` and `-` by what the parser says, attributes, and comments inside statements.
    let src = include_str!("format/review.crn");
    let tidy = include_str!("format/review-tidy.crn");
    assert_eq!(format(src).unwrap(), tidy);
    assert_eq!(format(tidy).unwrap(), tidy);
}

#[test]
fn spaces_that_keep_two_tokens_apart_are_never_removed() {
    // None of these parse or matter as programs: what matters is that the tokens of
    // the result are the tokens written, and that a second pass changes nothing.
    for (src, want) in [
        ("let b = - -a;\n", "let b = - -a;\n"),
        ("let u = t.0 .1;\n", "let u = t.0 .1;\n"),
        ("let v = o ?  . x;\n", "let v = o? .x;\n"),
        ("let w = a ? ? b;\n", "let w = a? ? b;\n"),
    ] {
        let once = format(src).unwrap();
        assert_eq!(once, want, "{src}");
        assert_eq!(format(&once).unwrap(), once, "{src}");
    }
}

#[test]
fn a_brace_on_its_own_line_joins_only_what_it_belongs_to() {
    // After a heading it goes up, blank line and comment or not; after a finished
    // statement it is a block of its own; after a `//` comment nothing can follow.
    let src =
        "void F()\n\n{ // body\n    G();\n}\nlet a = 1;\n{\n    G();\n}\nvoid H() // why\n{\n}\n";
    let want =
        "void F() { // body\n    G();\n}\nlet a = 1;\n{\n    G();\n}\nvoid H() // why\n{\n}\n";
    assert_eq!(format(src).unwrap(), want);
    assert_eq!(format(want).unwrap(), want);
}

#[test]
fn line_ends_become_one_kind_and_comments_survive() {
    let src = "let  a = 1;\r\n/* one\r\n   two */\r\nlet b = 2; // end\r\n";
    let out = format(src).unwrap();
    assert!(out.starts_with("let a = 1;\n/* one"), "{out:?}");
    assert!(
        out.contains("two */") && out.ends_with("let b = 2; // end\n"),
        "{out:?}"
    );
    assert_eq!(format(&out).unwrap(), out);
}
