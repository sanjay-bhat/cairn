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
    // What an `extend` block adds, once each, where the type has one by that name too
    // (decision 0141); and the library's own goes unseen.
    let own = "using Std.Time;\nextend string {\n    int Length => 1;\n    int Mine() => 2;\n}\nextend Duration {\n    int Plus() => 3;\n}\nlet a = \"a\".Length;\nlet b = Duration.Seconds(1L).Plus();\n";
    let text = labels(own, "\"a\".Length", 4);
    assert_eq!(&text[..2], ["field Length", "method Mine"]);
    assert!(text.contains(&"method Trim".to_string()), "{text:?}");
    assert_eq!(text.iter().filter(|l| l.ends_with(" Length")).count(), 1);
    let time = labels(own, ".Plus()", 1);
    assert_eq!(time.iter().filter(|l| l.contains("Plus")).count(), 1);
    assert!(time.contains(&"method Minus".to_string()), "{time:?}");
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

/// The sum of what `each` gives for every file, three at a time.
fn over(files: &[std::path::PathBuf], each: impl Fn(&std::path::Path) -> usize + Sync) -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let next = AtomicUsize::new(0);
    let take = || files.get(next.fetch_add(1, Ordering::Relaxed));
    std::thread::scope(|s| {
        let work = || std::iter::from_fn(take).map(|f| each(f)).sum::<usize>();
        let threads: Vec<_> = (0..3).map(|_| s.spawn(work)).collect();
        threads.into_iter().map(|t| t.join().unwrap()).sum()
    })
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
    let asked = over(&files, |path| {
        let mut asked = 0;
        let src = std::fs::read_to_string(path).unwrap();
        // The corpus has files nested as deep as the parser allows: those are the
        // parser's test, and asking at each of their 100,000 places would take minutes.
        if src.len() > 20_000 {
            return 0;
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
        let mut renamed = std::collections::HashSet::new();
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
                // Once per name: a rename checks its own result, which takes a while.
                // It may be refused (a file with errors); if it's done, it touches the
                // declaration and every use, each exactly once.
                let first = ide.references(o, true).first().map(|s| s.start);
                if renamed.insert(first) {
                    if let Ok(edits) = ide.rename(o, "renamedHere") {
                        let mut spans: Vec<_> =
                            edits.iter().map(|(s, _)| (s.start, s.end)).collect();
                        spans.sort();
                        for (a, b) in &spans {
                            ok(cairn_compiler::diag::Span::new(*a as usize, *b as usize));
                        }
                        assert!(
                            spans.windows(2).all(|w| w[0].1 <= w[1].0),
                            "{}: overlapping edits at {offset}",
                            path.display()
                        );
                    }
                }
            }
            ide.completions(o);
            asked += 1;
        }
        asked
    });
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
    let renames = over(&files, |path| {
        let mut renames = 0;
        let src = std::fs::read_to_string(path).unwrap();
        let (file, diags) = parse_file(&src);
        let analysis = analyze(&file, &src);
        if !diags.is_empty() || analysis.diags.iter().any(|d| d.is_error()) || src.len() > 6_000 {
            return 0;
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
            // Once per name, not once per place it's written: all its places are found
            // from any one of them.
            let places: Vec<u32> = ide
                .references(offset as u32, true)
                .iter()
                .map(|s| s.start)
                .collect();
            if !done.insert(places) {
                continue;
            }
            let mut edits = ide
                .rename(offset as u32, "zzRenamed9")
                .unwrap_or_else(|e| panic!("{}, at {offset}: {e}", path.display()));
            edits.sort_by_key(|(s, _)| s.start);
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
        renames
    });
    assert!(renames > 300, "only {renames} renames tried");
}

/// Renames the name at the `nth` place `needle` is written, and returns the new program,
/// or why the rename was refused.
fn renamed(src: &str, needle: &str, nth: usize, new: &str) -> Result<String, String> {
    let (file, _) = parse_file(src);
    let analysis = analyze(&file, src);
    let offset = src
        .match_indices(needle)
        .nth(nth)
        .unwrap_or_else(|| panic!("no place {nth} for `{needle}`"))
        .0;
    let mut edits = Ide::new(src, &file, &analysis).rename(offset as u32, new)?;
    edits.sort_by_key(|(s, _)| std::cmp::Reverse(s.start));
    let mut out = src.to_string();
    for (span, text) in edits {
        out.replace_range(span.start as usize..span.end as usize, &text);
    }
    Ok(out)
}

/// A method can answer to two interfaces, and say so in a block of its own: its parameter has
/// one name in all of them, and one of a method that only shares the name is left alone.
#[test]
fn a_parameter_is_renamed_in_every_interface_it_answers_to() {
    let src = "interface IRing { string Ring(int times); }
interface IBell { string Ring(int times); }
interface INamed { string Name(); }
record Door(string N) : IRing, INamed { public string Ring(int times) => $\"{N} {times}\"; public string Name() => N; }
record Church(string N) : IBell { public string Ring(int times) => $\"{N} {times}\"; }
record Tower(string N) { public string Ring(int times) => $\"{N} {times}\"; }
extend Tower : IRing {}
extend Tower : IBell {}
record Phone(string N) : INamed { public string Ring(int times) => $\"{N} {times}\"; public string Name() => N; }
let ring: IRing = Door(\"door\");
Console.Print(ring.Ring(times: 1));
Console.Print(Church(\"church\").Ring(times: 2));
let bell: IBell = Tower(\"tower\");
Console.Print(bell.Ring(times: 4));
Console.Print(Phone(\"phone\").Ring(times: 3));
";
    let all = src.replace("times", "count").replace(
        "record Phone(string N) : INamed { public string Ring(int count) => $\"{N} {count}\"",
        "record Phone(string N) : INamed { public string Ring(int times) => $\"{N} {times}\"",
    );
    let all = all.replace("Ring(count: 3)", "Ring(times: 3)");
    // From either interface and from any of the types, the same.
    for nth in 0..5 {
        let place = ["times);", "times);", "times) =>", "times) =>", "times) =>"][nth];
        let at = [0, 1, 0, 1, 2][nth];
        assert_eq!(
            renamed(src, place, at, "count").as_deref(),
            Ok(all.as_str()),
            "{nth}"
        );
    }
    let phone = renamed(src, "times) =>", 3, "count").unwrap();
    assert_eq!(phone.matches("count").count(), 3, "{phone}");
}

// What the first independent review of the language server found. Each program worked,
// and a rename broke it or quietly changed what it did.

#[test]
fn a_case_called_none_is_not_an_options_none() {
    let src = "enum Level { None, Low }\nstring Name(Level l) => match l { None => \"none\", Low => \"low\" };\nlet x: int? = Some(5);\nif (x is None) { Console.Print(\"empty\"); }\nConsole.Print(Name(Level.None));\n";
    let out = renamed(src, "None", 0, "Off").unwrap();
    // The enum's case, in its declaration, the match and `Level.None`; never `x is None`.
    assert!(
        out.contains("enum Level { Off, Low }")
            && out.contains("match l { Off =>")
            && out.contains("Level.Off")
    );
    assert!(out.contains("if (x is None)"), "{out}");
    // And from the Option's side there is nothing of this file's to rename.
    assert!(renamed(src, "None) {", 0, "Off").is_err());
}

#[test]
fn cases_with_one_name_in_two_enums_stay_apart() {
    let src = "enum Color { Red, Green }\nenum Light { Red, Amber }\nstring A(Color c) => match c { Red => \"r\", Green => \"g\" };\nstring B(Light l) => match l { Red => \"stop\", Amber => \"wait\" };\nConsole.Print(A(Color.Red) + B(Light.Red));\n";
    let out = renamed(src, "Red", 0, "Crimson").unwrap();
    assert!(
        out.contains("enum Color { Crimson, Green }")
            && out.contains("match c { Crimson =>")
            && out.contains("Color.Crimson")
    );
    assert!(
        out.contains("enum Light { Red, Amber }")
            && out.contains("match l { Red =>")
            && out.contains("Light.Red"),
        "{out}"
    );
}

#[test]
fn a_record_pattern_is_the_record_not_a_case_of_the_same_name() {
    let src = "record Circle(int R);\nenum Shape { Circle(Circle C), Dot }\nint Size(Circle c) => match c { Circle(r) => r };\nConsole.Print(Size(Circle(3)));\n";
    let out = renamed(src, "Circle", 0, "Ring").unwrap();
    assert!(
        out.contains("record Ring(int R)")
            && out.contains("Circle(Ring C)")
            && out.contains("match c { Ring(r)")
            && out.contains("Size(Ring(3))"),
        "{out}"
    );
}

#[test]
fn an_arguments_label_follows_the_parameter_it_names() {
    // A function, with a local of the function's name elsewhere in the file.
    let src = "int Sub(int a, int b) => a - b;\nint Other() {\n    let Sub = 3;\n    return Sub;\n}\nConsole.Print(Sub(b: 1, a: 10) + Other());\n";
    assert!(renamed(src, "a", 0, "left")
        .unwrap()
        .contains("Sub(b: 1, left: 10)"));
    // A method called bare from inside its type, beside a function of the same name.
    let src = "int Sub(int a, int b) => a - b;\nrecord Calc(int Base) {\n    public int Sub(int a, int b) => Base + a - b;\n    public int Run() => Sub(a: 2, b: 3);\n}\nConsole.Print(Sub(a: 9, b: 1) + Calc(1).Run());\n";
    let method = renamed(src, "a, int b) => Base", 0, "x").unwrap();
    assert!(
        method.contains("Run() => Sub(x: 2, b: 3)")
            && method.contains("Console.Print(Sub(a: 9, b: 1)"),
        "{method}"
    );
    let function = renamed(src, "a, int b) => a", 0, "x").unwrap();
    assert!(
        function.contains("Run() => Sub(a: 2, b: 3)")
            && function.contains("Console.Print(Sub(x: 9, b: 1)"),
        "{function}"
    );
    // An interface's method with no body, and an enum case's data.
    let src = "interface Job { int Run(int steps); }\nrecord Slow(int N) : Job { public int Run(int steps) => N * steps; }\nenum Shape { Circle(double Radius) }\nlet j: Job = Slow(2);\nConsole.Print(j.Run(steps: 3));\nConsole.Print(Shape.Circle(Radius: 2.0));\n";
    assert!(renamed(src, "steps", 0, "times")
        .unwrap()
        .contains("j.Run(times: 3)"));
    assert!(renamed(src, "Radius", 0, "R")
        .unwrap()
        .contains("Shape.Circle(R: 2.0)"));
}

#[test]
fn a_method_two_interfaces_ask_for_is_renamed_in_both() {
    let src = "interface Named { string Name(); }\ninterface Tagged { string Name(); }\nrecord Both(string N) : Named, Tagged { public string Name() => N; }\nstring F<T>(T x) where T : Named => x.Name();\nConsole.Print(F(Both(\"a\")));\n";
    for nth in [0, 1, 2] {
        let out = renamed(src, "Name()", nth, "Label").unwrap();
        assert_eq!(out.matches("Label()").count(), 4, "{out}");
        assert!(!out.contains("Name()"));
    }
}

#[test]
fn a_rename_that_would_change_what_a_name_means_is_refused() {
    let clash = |src: &str, needle: &str, nth: usize, new: &str| {
        let why = renamed(src, needle, nth, new).unwrap_err();
        assert!(
            why.contains("would change what another name means")
                || why.contains("would break the program"),
            "{why}"
        );
    };
    // A parameter renamed to a top-level name it's used beside.
    clash(
        "var total = 1;\nint F(int n) {\n    return n + total;\n}\nConsole.Print(F(100));\n",
        "n)",
        0,
        "total",
    );
    // A field renamed to a parameter's name.
    clash("class Counter {\n    int count = 5;\n    public int Add(int n) => count + n;\n}\nConsole.Print(Counter().Add(1));\n", "count", 0, "n");
    // An inner `let` renamed to an outer parameter's name.
    clash(
        "int G(int a) {\n    let c = a + 1;\n    return c + a;\n}\nConsole.Print(G(1));\n",
        "c =",
        0,
        "a",
    );
    // A binding renamed to a case's name: the catch-all would become that case.
    clash("enum Color { Red, Green }\nstring N(Color c) => match c { Red => \"r\", other => \"x\" };\nConsole.Print(N(Color.Green));\n", "other", 0, "Green");
    // Names the language looks for, and names that aren't.
    let p = "record P(int X) { public string Describe() => $\"P{X}\"; }\nint Start() => 1;\nConsole.Print(P(1).Describe() + $\"{Start()}\");\n";
    assert_eq!(
        renamed(p, "Describe", 0, "ToString").unwrap_err(),
        "`ToString` is a name the language looks for on every type"
    );
    assert_eq!(
        renamed(p, "Start", 0, "Main").unwrap_err(),
        "`Main` is where a program starts"
    );
    assert_eq!(renamed(p, "Start", 0, "_").unwrap_err(), "`_` isn't a name");
    // The same name again changes nothing.
    assert_eq!(renamed(p, "Start", 0, "Start").unwrap(), p);
}

/// `ChatPart` came to `Std.Agents` in a later release, and gives way to a program's own
/// (decision 0135): with the program's called something else, the library's is what it was.
#[test]
fn a_type_that_gives_way_to_the_programs_own_is_still_itself_after_a_rename() {
    let own = "using Std.Agents;\nenum ChatPart { A, B }\nstring F(Std.Agents.ChatPart p, ChatPart q) => \"\";\n";
    let after = renamed(own, "ChatPart", 0, "Piece").unwrap();
    assert_eq!(
        after,
        own.replace("enum ChatPart", "enum Piece")
            .replace(", ChatPart q", ", Piece q")
    );
    // The other way round, `ChatPart` alone would no longer be the library's.
    let theirs = "using Std.Agents;\nenum Piece { A, B }\nstring F(ChatPart p, Piece q) => \"\";\n";
    assert!(renamed(theirs, "Piece", 0, "ChatPart").is_err());
    let in_full = theirs.replace("(ChatPart", "(Std.Agents.ChatPart");
    assert!(renamed(&in_full, "Piece", 0, "ChatPart").is_ok());
}

#[test]
fn main_and_code_that_does_not_parse_are_left_alone() {
    assert!(renamed(
        "void Main() {\n    Console.Print(1);\n}\n",
        "Main",
        0,
        "Start"
    )
    .is_err());
    let broken = "int G(int count) {\n    let y = count +;\n    return count * 2;\n}\n";
    assert!(renamed(broken, "count", 0, "n")
        .unwrap_err()
        .starts_with("fix the syntax errors first"));
}

#[test]
fn a_types_name_is_not_every_place_the_word_is_written() {
    // A case's field named after its type, and the label that fills it.
    let src = "record Center(int X);\nenum Shape { Circle(Center Center, int R) }\nConsole.Print(Shape.Circle(Center: Center(1), R: 2));\n";
    let out = renamed(src, "Center", 0, "Point").unwrap();
    assert_eq!(out, "record Point(int X);\nenum Shape { Circle(Point Center, int R) }\nConsole.Print(Shape.Circle(Center: Point(1), R: 2));\n");
    // A generic parameter that shares a type's name is the parameter.
    let src = "record T(int V);\nT Id<T>(T x) => x;\nlet t = T(1);\nConsole.Print(Id(t).V);\n";
    let out = renamed(src, "T", 0, "Box").unwrap();
    assert_eq!(
        out,
        "record Box(int V);\nT Id<T>(T x) => x;\nlet t = Box(1);\nConsole.Print(Id(t).V);\n"
    );
}

/// A program's own member by the name of a field of the library's: `with` still means the
/// field, and nothing may be given a field's name while something reads the field.
#[test]
fn a_member_that_hides_the_librarys_is_renamed_without_it() {
    let hides = "using Std.Http;\nextend ServerEvent { public int Data => 4; }\nlet e = ServerEvent(\"x\") with { Data = \"y\" };\nConsole.Print(e.Data);\n";
    let done = renamed(hides, "Data", 0, "Size").unwrap();
    assert!(done.contains("public int Size => 4;"), "{done}");
    assert!(done.contains("with { Data = \"y\" }"), "{done}");
    assert!(done.contains("e.Size"), "{done}");
    let reads = "using Std.Http;\nextend ServerEvent { public string Mine => \"4\"; }\nlet e = ServerEvent(\"x\");\nConsole.Print(e.Data);\nConsole.Print(e.Mine);\n";
    let refused = renamed(reads, "Mine", 0, "Data").unwrap_err();
    assert!(
        refused.contains("would change what another name means"),
        "{refused}"
    );
    assert!(renamed(reads, "Mine", 0, "Yours").is_ok());
}

#[test]
fn examples_in_doc_comments_are_renamed_with_the_code() {
    let src = "/// Twice the number.\n///\n/// ```\n/// Assert.Equal(Double(2), 4);\n/// ```\n/// `Double` is prose here, not code.\nint Double(int n) => n * 2;\nConsole.Print(Double(1));\n";
    let out = renamed(src, "Double(int", 0, "Twice").unwrap();
    assert!(
        out.contains("/// Assert.Equal(Twice(2), 4);")
            && out.contains("int Twice(int n)")
            && out.contains("Console.Print(Twice(1))")
    );
    assert!(out.contains("`Double` is prose here"), "{out}");
}

#[test]
fn completion_works_after_any_expression_and_not_in_comments_or_text() {
    let labels = |src: &str, cursor: &str| {
        let offset = src.find(cursor).unwrap_or_else(|| panic!("no `{cursor}`")) + cursor.len();
        let (file, _) = parse_file(src);
        let analysis = analyze(&file, src);
        Ide::new(src, &file, &analysis)
            .completions(offset as u32)
            .into_iter()
            .map(|c| c.label)
            .collect::<Vec<_>>()
    };
    let head = "record P(int X, int Y) {\n    public int Sum() => X + Y;\n    public P Twin() => this;\n}\nlet p = P(1, 2);\nlet xs = [p];\nlet o: P? = Some(p);\n";
    // Mid-edit: each of these lines ends at its dot, so the file doesn't parse.
    for (line, want) in [
        ("let a = p.Twin().", "Sum"),
        ("let a = xs[0].", "Sum"),
        ("let a = (p).", "X"),
        ("let a = o.Unwrap().", "Y"),
        ("let a = \"text\".", "ToUpper"),
        ("let a = xs.", "Count"),
        ("let a = p.Sum().", "ToString"),
    ] {
        let src = format!("{head}{line}\n");
        let got = labels(&src, line);
        if want == "ToString" {
            // An `int` has no members to offer yet; nothing wrong is offered either.
            assert!(!got.contains(&"Sum".to_string()), "{line}: {got:?}");
        } else {
            assert!(got.contains(&want.to_string()), "{line}: {got:?}");
        }
    }
    // Inside a method, `this.` reaches the type's own members.
    let inside = "record P(int X) {\n    public int Twice() => this.\n}\n";
    assert_eq!(labels(inside, "this."), ["X", "Twice"]);
    // The standard library's modules.
    assert_eq!(
        labels(&format!("{head}Console.\n"), "Console."),
        ["Print", "Write", "ReadLine", "ReadAll"]
    );
    assert!(labels(&format!("{head}let r = Math.\n"), "Math.").contains(&"Sqrt".to_string()));
    assert!(labels(&format!("{head}Assert.\n"), "Assert.").contains(&"Equal".to_string()));
    // A name that isn't ASCII.
    assert!(
        labels(&format!("{head}let café = p;\nlet a = café.\n"), "café.")
            .contains(&"X".to_string())
    );
    // Not in a comment, a doc comment, or the text of a string; but yes inside `{...}`.
    assert!(labels(&format!("{head}// see p.\n"), "see p.").is_empty());
    assert!(labels(&format!("{head}/// uses p.\nint F() => 1;\n"), "uses p.").is_empty());
    assert!(labels(&format!("{head}/* about p. */\n"), "about p.").is_empty());
    assert!(labels(&format!("{head}let s = \"about p. here\";\n"), "about p.").is_empty());
    assert!(labels(&format!("{head}let s = \"word here\";\n"), "wor").is_empty());
    assert_eq!(
        labels(&format!("{head}let s = $\"sum {{p.Sum()}}\";\n"), "{p."),
        ["X", "Y", "Sum", "Twin"]
    );
    // Members added from outside the type see the type's own.
    let extended = "record P(int X);\nextend P {\n    public int Twice() => 0;\n}\n";
    assert!(labels(extended, "Twice() => ").contains(&"X".to_string()));
}

#[test]
fn hover_says_nothing_rather_than_something_empty() {
    let src = "let xs = [1, 2];\nif (xs.Count > 1) {\n    Console.Print(xs.Select(x => x * 2).Count);\n}\ntest \"\" { Assert.True(true); }\n";
    let (file, _) = parse_file(src);
    let analysis = analyze(&file, src);
    let ide = Ide::new(src, &file, &analysis);
    let at = |needle: &str| {
        ide.hover(src.find(needle).unwrap() as u32 + 1)
            .map(|h| h.code)
    };
    // A statement's "void" isn't worth a pop-up.
    assert_eq!(at("if (xs"), None);
    assert_eq!(at("Console"), None);
    // A library method reads as Cairn, without the library's own notation.
    assert_eq!(
        at("Select").unwrap(),
        "List<int>.Select: Func<Func<int, U>, List<U>>"
    );
    // A test with no name still has an outline entry with one.
    assert!(ide.symbols().iter().any(|s| s.name == "(unnamed test)"));
}
