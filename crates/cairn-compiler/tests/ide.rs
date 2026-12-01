//! What an editor asks (`ide.rs`): hover, go to definition, references, rename,
//! completion and the outline, each at a place marked in a small program.

use cairn_compiler::check::analyze;
use cairn_compiler::ide::{Ide, Symbol};
use cairn_compiler::syntax::parse_file;

const PROGRAM: &str = r#"/// A place on the grid.
record Cell(int Row, int Col) {
    /// How far from the corner.
    public int Distance() => Row + Col;
}

enum Shape {
    Circle(double Radius),
    /// Nothing at all.
    Empty,
}

/// Twice the number.
int Double(int n) => n * 2;

double Area(Shape s) => match s {
    Circle(r) => r * r * 3.14,
    Empty => 0.0,
};

let cells = [Cell(1, 2), Cell(3, 4)];
var total = 0;
foreach (c in cells) {
    let far = c.Distance();
    total += Double(far) + c.Row;
}
let shape = Shape.Circle(2.0);
let moved = cells[0] with { Row = 9 };
Console.Print($"{total} {Area(shape)} {cells.Count} {moved.Row}");
"#;

/// Runs `ask` with the answers for `src` and the offset of the `nth` place `needle` is
/// written (counting from 0), plus `into` bytes into it.
fn at<T>(src: &str, needle: &str, nth: usize, into: usize, ask: impl FnOnce(&Ide, u32) -> T) -> T {
    let (file, diags) = parse_file(src);
    assert!(diags.iter().all(|d| !d.is_error()), "{diags:?}");
    let analysis = analyze(&file, src);
    let offset = src
        .match_indices(needle)
        .nth(nth)
        .unwrap_or_else(|| panic!("no place {nth} for `{needle}`"))
        .0
        + into;
    ask(&Ide::new(src, &file, &analysis), offset as u32)
}

fn text(src: &str, span: cairn_compiler::diag::Span) -> &str {
    &src[span.start as usize..span.end as usize]
}

fn hover(needle: &str, nth: usize) -> (String, Option<String>) {
    at(PROGRAM, needle, nth, 1, |ide, o| {
        let h = ide
            .hover(o)
            .unwrap_or_else(|| panic!("nothing at `{needle}`"));
        (h.code, h.doc)
    })
}

#[test]
fn hover_shows_declarations_with_their_docs() {
    assert_eq!(
        hover("Double(far)", 0),
        ("int Double(int n)".into(), Some("Twice the number.".into()))
    );
    assert_eq!(
        hover("Cell(1, 2)", 0),
        (
            "record Cell(int Row, int Col)".into(),
            Some("A place on the grid.".into())
        )
    );
    assert_eq!(
        hover("Distance();", 0),
        (
            "int Cell.Distance()".into(),
            Some("How far from the corner.".into())
        )
    );
    assert_eq!(hover("Row;", 0).0, "int Cell.Row");
    assert_eq!(hover("Circle(2.0)", 0).0, "Shape.Circle(double Radius)");
    assert_eq!(
        hover("Empty =>", 0),
        ("Shape.Empty".into(), Some("Nothing at all.".into()))
    );
    // A type in an annotation, and a member reached inside the type's own body.
    assert_eq!(hover("Shape s", 0).0, "enum Shape");
    assert_eq!(hover("Row + Col", 0).0, "int Cell.Row");
}

#[test]
fn hover_shows_locals_and_the_types_of_expressions() {
    assert_eq!(hover("total +=", 0).0, "var total: int");
    assert_eq!(hover("far)", 0).0, "let far: int");
    assert_eq!(hover("cells) {", 0).0, "let cells: List<Cell>");
    assert_eq!(
        hover("c.Distance", 0),
        ("c: Cell".into(), Some("Bound by a pattern.".into()))
    );
    assert_eq!(
        hover("n * 2", 0),
        ("int n".into(), Some("A parameter.".into()))
    );
    assert_eq!(hover("r * r", 0).0, "r: double");
    // A member of a standard type, and a plain expression.
    assert_eq!(hover("Count}", 0).0, "List<Cell>.Count: int");
    assert_eq!(hover("3.14", 0).0, "double");
}

#[test]
fn definition_goes_to_where_the_name_is_declared() {
    let def = |needle: &str, nth: usize| {
        at(PROGRAM, needle, nth, 1, |ide, o| {
            let span = ide
                .definition(o)
                .unwrap_or_else(|| panic!("no definition for `{needle}`"));
            // The declaration's line, to say which one without counting bytes.
            let line = PROGRAM[..span.start as usize].matches('\n').count() + 1;
            (text(PROGRAM, span).to_string(), line)
        })
    };
    assert_eq!(def("Double(far)", 0), ("Double".into(), 14));
    assert_eq!(def("far)", 0), ("far".into(), 24));
    assert_eq!(def("cells) {", 0), ("cells".into(), 21));
    assert_eq!(def("Distance();", 0), ("Distance".into(), 4));
    assert_eq!(def("Row;", 0), ("Row".into(), 2));
    assert_eq!(def("Circle(r)", 0), ("Circle".into(), 8));
    assert_eq!(def("Shape.Circle", 0), ("Shape".into(), 7));
    assert_eq!(def("Row = 9", 0), ("Row".into(), 2));
    // Nothing is declared where a keyword or a standard name is.
    assert_eq!(
        at(PROGRAM, "foreach", 0, 1, |ide, o| ide.definition(o)),
        None
    );
    assert_eq!(
        at(PROGRAM, "Console", 0, 1, |ide, o| ide.definition(o)),
        None
    );
}

#[test]
fn references_find_every_use_and_rename_changes_them_all() {
    let refs = |needle: &str, with: bool| {
        at(PROGRAM, needle, 0, 1, |ide, o| {
            ide.references(o, with)
                .into_iter()
                .map(|s| PROGRAM[..s.start as usize].matches('\n').count() + 1)
                .collect::<Vec<_>>()
        })
    };
    // `Row`: declared on line 2, used in the method, the loop, `with` and the last line.
    assert_eq!(refs("Row", true), vec![2, 4, 25, 28, 29]);
    assert_eq!(refs("Row", false), vec![4, 25, 28, 29]);
    assert_eq!(refs("cells =", true), vec![21, 23, 28, 29]);
    assert_eq!(refs("Cell(int", true), vec![2, 21, 21]);
    assert_eq!(refs("Circle(double", true), vec![8, 17, 27]);

    let renamed = at(PROGRAM, "total =", 0, 1, |ide, o| {
        let mut edits = ide.rename(o, "sum").unwrap();
        edits.sort_by_key(|(s, _)| std::cmp::Reverse(s.start));
        let mut out = PROGRAM.to_string();
        for (span, new) in edits {
            out.replace_range(span.start as usize..span.end as usize, &new);
        }
        out
    });
    assert!(
        renamed.contains("var sum = 0;")
            && renamed.contains("sum += Double(far)")
            && renamed.contains("$\"{sum} ")
    );
    assert!(!renamed.contains("total"));
    // The renamed program still checks.
    let (file, diags) = parse_file(&renamed);
    assert!(diags.is_empty() && analyze(&file, &renamed).diags.is_empty());

    let refuse = |new: &str| {
        at(PROGRAM, "total =", 0, 1, |ide, o| {
            ide.rename(o, new).unwrap_err()
        })
    };
    assert_eq!(refuse("while"), "`while` is a word the language uses");
    assert_eq!(refuse("two words"), "`two words` isn't a name");
    assert_eq!(refuse(""), "`` isn't a name");
    assert!(at(PROGRAM, "Console", 0, 1, |ide, o| ide.rename(o, "Out")).is_err());
}

#[test]
fn a_shadowing_local_is_its_own_name() {
    let src = "let x = 1;\nint F(int x) {\n    let y = x + 1;\n    return y;\n}\nConsole.Print(x + F(2));\n";
    let lines = |nth: usize| {
        at(src, "x", nth, 0, |ide, o| {
            ide.references(o, true)
                .into_iter()
                .map(|s| src[..s.start as usize].matches('\n').count() + 1)
                .collect::<Vec<_>>()
        })
    };
    // The top-level `x` (first and last lines) and the parameter (lines 2 and 3).
    assert_eq!(lines(0), vec![1, 6]);
    assert_eq!(lines(1), vec![2, 3]);
}

#[test]
fn completion_offers_members_after_a_dot() {
    let labels = |src: &str, needle: &str, into: usize| {
        let (file, _) = parse_file(src);
        let analysis = analyze(&file, src);
        let offset = src.find(needle).unwrap() + into;
        Ide::new(src, &file, &analysis)
            .completions(offset as u32)
            .into_iter()
            .map(|c| format!("{} {}", c.kind, c.label))
            .collect::<Vec<_>>()
    };
    // After `c.` in a program that parses.
    let after = labels(PROGRAM, "c.Distance", 2);
    assert_eq!(after, ["field Row", "field Col", "method Distance"]);
    // After `Shape.`: its cases.
    assert_eq!(
        labels(PROGRAM, "Shape.Circle", 6),
        ["case Circle", "case Empty"]
    );
    // A list's members come from the standard library.
    let list = labels(PROGRAM, "cells.Count", 6);
    assert!(
        list.contains(&"field Count".to_string()) && list.contains(&"method Where".to_string()),
        "{list:?}"
    );
    // Mid-edit: the line ends at the dot and the file doesn't parse.
    let broken = "record Cell(int Row, int Col);\nlet cell = Cell(1, 2);\nlet r = cell.\n";
    assert_eq!(labels(broken, "cell.\n", 5), ["field Row", "field Col"]);
    // A range isn't a member list.
    assert!(labels("foreach (i in 0..3) { }\n", "0..3", 3).is_empty());
}

#[test]
fn completion_offers_what_is_in_scope() {
    let src = "int Twice(int n) => n * 2;\nlet outer = 1;\nvoid F(int a) {\n    let inner = a;\n    \n}\nlet later = 2;\n";
    let (file, _) = parse_file(src);
    let analysis = analyze(&file, src);
    let ide = Ide::new(src, &file, &analysis);
    let inside = src.find("    \n").unwrap() + 4;
    let names = |offset: usize| {
        ide.completions(offset as u32)
            .into_iter()
            .filter(|c| c.kind != "keyword")
            .map(|c| c.label)
            .collect::<Vec<_>>()
    };
    let got = names(inside);
    // Innermost first; `later` and `Twice`'s parameter aren't in reach.
    assert_eq!(&got[..3], ["inner", "a", "outer"]);
    assert!(got.contains(&"Twice".to_string()) && got.contains(&"Console".to_string()));
    assert!(
        !got.contains(&"later".to_string()) && !got.contains(&"n".to_string()),
        "{got:?}"
    );
    // After the function, its locals are gone.
    let after = names(src.len());
    assert!(
        after.contains(&"later".to_string()) && !after.contains(&"inner".to_string()),
        "{after:?}"
    );
    assert!(ide
        .completions(inside as u32)
        .iter()
        .any(|c| c.kind == "keyword" && c.label == "return"));
}

#[test]
fn the_outline_lists_declarations_and_what_is_in_them() {
    let (file, _) = parse_file(PROGRAM);
    let analysis = analyze(&file, PROGRAM);
    let ide = Ide::new(PROGRAM, &file, &analysis);
    fn show(s: &Symbol, depth: usize, out: &mut Vec<String>) {
        out.push(format!("{}{} {}", "  ".repeat(depth), s.kind, s.name));
        for c in &s.children {
            show(c, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    for s in ide.symbols() {
        show(&s, 0, &mut out);
    }
    assert_eq!(
        out,
        [
            "record Cell",
            "  field Row",
            "  field Col",
            "  function Distance",
            "enum Shape",
            "  case Circle",
            "  case Empty",
            "function Double",
            "function Area",
            "variable cells",
            "variable total",
            "variable shape",
            "variable moved",
        ]
    );
    // Every name is inside its declaration.
    for s in ide.symbols() {
        assert!(
            s.span.start <= s.name_span.start && s.name_span.end <= s.span.end,
            "{}",
            s.name
        );
    }
}

/// Every `.crn` file under `dir`, at any depth.
fn programs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            programs(&path, out);
        } else if path.extension().is_some_and(|e| e == "crn") {
            out.push(path);
        }
    }
}

#[test]
fn every_question_has_an_answer_everywhere_in_every_program() {
    // The examples, the benchmarks, and the corpus, which is full of programs that are
    // wrong on purpose: an editor asks about broken code all day. Nothing may panic, and
    // every span handed back has to be inside the file, on character boundaries.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in ["examples", "tests/corpus", "bench", "site"] {
        programs(&root.join(dir), &mut files);
    }
    assert!(files.len() > 100, "found only {} programs", files.len());
    let mut asked = 0;
    for path in files {
        let src = std::fs::read_to_string(&path).unwrap();
        // The corpus has files nested as deep as the parser allows: those are the
        // parser's test, and asking at each of their 100,000 places would take minutes.
        if src.len() > 20_000 {
            continue;
        }
        let (file, _) = parse_file(&src);
        let analysis = analyze(&file, &src);
        let ide = Ide::new(&src, &file, &analysis);
        let ok = |span: cairn_compiler::diag::Span| {
            let (a, b) = (span.start as usize, span.end as usize);
            assert!(
                a <= b && b <= src.len() && src.is_char_boundary(a) && src.is_char_boundary(b),
                "{}: {a}..{b}",
                path.display()
            );
        };
        ide.symbols();
        for offset in 0..=src.len() {
            if !src.is_char_boundary(offset) {
                continue;
            }
            let o = offset as u32;
            if let Some(h) = ide.hover(o) {
                ok(h.span);
                assert!(!h.code.is_empty());
            }
            if let Some(d) = ide.definition(o) {
                ok(d);
            }
            ide.references(o, true).into_iter().for_each(ok);
            if let Some(r) = ide.can_rename(o) {
                ok(r);
                // Renaming touches the declaration and every use, each exactly once.
                let edits = ide.rename(o, "renamedHere").unwrap();
                let mut spans: Vec<_> = edits.iter().map(|(s, _)| (s.start, s.end)).collect();
                spans.sort();
                assert!(
                    spans.windows(2).all(|w| w[0].1 <= w[1].0),
                    "{}: overlapping edits at {offset}",
                    path.display()
                );
            }
            ide.completions(o);
            asked += 1;
        }
    }
    assert!(asked > 50_000);
}

#[test]
fn renaming_any_name_in_a_working_program_leaves_it_working() {
    // For each program that checks cleanly: rename every name that can be renamed, one
    // at a time, and check the result again. A rename that misses a use, or catches a
    // different name, shows up as an error.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    programs(&root.join("tests/corpus/run"), &mut files);
    programs(&root.join("bench"), &mut files);
    let mut renames = 0;
    for path in files {
        let src = std::fs::read_to_string(&path).unwrap();
        let (file, diags) = parse_file(&src);
        let analysis = analyze(&file, &src);
        if !diags.is_empty() || analysis.diags.iter().any(|d| d.is_error()) || src.len() > 6_000 {
            continue;
        }
        let ide = Ide::new(&src, &file, &analysis);
        let mut done = std::collections::HashSet::new();
        for offset in 0..src.len() {
            if !src.is_char_boundary(offset) {
                continue;
            }
            let Some(at) = ide.can_rename(offset as u32) else {
                continue;
            };
            let mut edits = ide.rename(offset as u32, "zzRenamed9").unwrap();
            edits.sort_by_key(|(s, _)| s.start);
            // Once per name, not once per place it's written.
            if !done.insert(edits.iter().map(|(s, _)| s.start).collect::<Vec<_>>()) {
                continue;
            }
            let mut out = src.clone();
            for (span, new) in edits.iter().rev() {
                out.replace_range(span.start as usize..span.end as usize, new);
            }
            let (file2, diags2) = parse_file(&out);
            let errors: Vec<_> = diags2
                .into_iter()
                .chain(analyze(&file2, &out).diags)
                .filter(|d| d.is_error())
                .map(|d| format!("{} {}", d.code, d.message))
                .collect();
            assert!(
                errors.is_empty(),
                "{}: renaming `{}` (byte {offset}) broke the program: {errors:?}",
                path.display(),
                &src[at.start as usize..at.end as usize]
            );
            renames += 1;
        }
    }
    assert!(renames > 300, "only {renames} renames tried");
}
