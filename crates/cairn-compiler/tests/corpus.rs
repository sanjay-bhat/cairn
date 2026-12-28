//! The test corpus (Phase 1, milestone 4): every `.crn` file under `tests/corpus/`, checked,
//! built and (in `run/`) run, with the results compared to the files next to it. See
//! `tests/corpus/README.md` for the layout.
//!
//! `CAIRN_BLESS=1 cargo test --test corpus` rewrites the expected files from what the
//! compiler does now. Review the diff before committing it.
//!
//! Programs in `run/` need Node.js 22 or later; without it they're only built, unless
//! `CAIRN_REQUIRE_NODE=1` (set in CI) makes a missing Node a failure.

use cairn_compiler::codegen;
use cairn_compiler::db::Database;
use cairn_compiler::diag::{apply_fix, Diagnostic, Fix, SourceFile};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A file that takes longer than this to check and build fails, so a slow case can't creep
/// in unnoticed. Generous, because tests build without optimisation.
const SLOW: Duration = Duration::from_secs(10);

/// Error codes the corpus doesn't need an example of, and why.
const NOT_IN_CORPUS: &[(&str, &str)] = &[
    (
        "C0119",
        "needs a file of more than 2 MB; the parser's own tests make one",
    ),
    (
        "C0120",
        "needs a file with more than 200 errors; `tests/check_errors.rs` makes one",
    ),
    (
        "C0399",
        "an internal compiler error: a bug, so no program should produce it",
    ),
];

fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus")
}

fn bless() -> bool {
    std::env::var("CAIRN_BLESS").is_ok_and(|v| v == "1")
}

/// Every `.crn` file under `dir`, as paths relative to the corpus with `/` separators.
fn programs(dir: &Path, rel: &str, out: &mut Vec<String>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("can't read {}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if path.is_dir() {
            // A project's files are checked together, by `crates/cairn/tests/projects.rs`:
            // one on its own would be missing what the others declare.
            if rel != "projects" {
                programs(&path, &rel, out);
            }
        } else if name.ends_with(".crn") {
            out.push(rel);
        }
    }
}

/// `//@ key: value` lines at the top of a program.
fn directive<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .take_while(|l| l.starts_with("//"))
        .filter_map(|l| l.strip_prefix("//@ "))
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(':').map(str::trim))
}

fn render(diags: &[Diagnostic], source: &SourceFile) -> String {
    diags
        .iter()
        .map(|d| d.render(source) + "\n")
        .collect::<String>()
}

/// The text after applying the first fix of every diagnostic that has one, the way an editor
/// applying them all would. A fix that overlaps one already applied is skipped.
fn apply_fixes(text: &str, diags: &[Diagnostic]) -> Option<String> {
    let mut fixes: Vec<&Fix> = diags.iter().filter_map(|d| d.fixes.first()).collect();
    if fixes.is_empty() {
        return None;
    }
    let start = |f: &Fix| f.edits.iter().map(|e| e.span.start).min().unwrap_or(0);
    let end = |f: &Fix| f.edits.iter().map(|e| e.span.end).max().unwrap_or(0);
    fixes.sort_by_key(|f| std::cmp::Reverse(start(f)));
    let mut out = text.to_string();
    let mut limit = u32::MAX;
    for f in fixes {
        if end(f) <= limit {
            out = apply_fix(&out, f);
            limit = start(f);
        }
    }
    Some(out)
}

fn node() -> Option<String> {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let major = Command::new(&node)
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
        });
    if major.is_some_and(|m| m >= 22) {
        Some(node)
    } else if std::env::var("CAIRN_REQUIRE_NODE").is_ok_and(|v| v == "1") {
        panic!("CAIRN_REQUIRE_NODE=1 but Node.js 22+ isn't available as `{node}`");
    } else {
        None
    }
}

/// Whether `node` can pause WebAssembly while a promise settles (JSPI), which a program
/// that waits needs (decision 0047). CI's Node must: there the answer is never "no".
fn node_waits(node: &str) -> bool {
    let can = Command::new(node)
        .args([
            "-e",
            "process.exit(typeof WebAssembly.Suspending === 'function' ? 0 : 1)",
        ])
        .status()
        .is_ok_and(|s| s.success());
    if !can && std::env::var("CAIRN_REQUIRE_NODE").is_ok_and(|v| v == "1") {
        panic!("CAIRN_REQUIRE_NODE=1 but `{node}` can't wait for a promise from WebAssembly");
    }
    can
}

struct Ran {
    stdout: String,
    stderr: String,
    code: i32,
}

fn run(node: &str, wasm: &[u8], rel: &str, text: &str) -> Ran {
    let dir = std::env::temp_dir().join(format!(
        "cairn-corpus-{}-{}",
        std::process::id(),
        rel.replace(['/', '.'], "-")
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.wasm"), wasm).unwrap();
    std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")).unwrap();
    let mut command = Command::new(node);
    command.arg(dir.join("p.mjs"));
    // Log records (decision 0073) go to stderr, which a run program must leave empty: they
    // are off here, and `tests/host/log-records.mjs` holds them to their format.
    command.env("CAIRN_LOG", "off");
    // `//@ grant: Db,Clock`: what the host grants this run (decision 0063). Without the
    // line it grants nothing, as `cairn run` does.
    if let Some(list) = directive(text, "grant") {
        command.arg("--grant").arg(list);
    }
    // `//@ args: one two` is what follows `--`, and `//@ input: a\nb` what is piped in
    // (decision 0132).
    if let Some(words) = directive(text, "args") {
        command.arg("--").args(words.split_whitespace());
    }
    let given = directive(text, "input").unwrap_or_default();
    let given = given.replace("\\r", "\r").replace("\\n", "\n");
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = command.stderr(Stdio::piped()).spawn().unwrap();
    // A program that reads nothing may be over before it is written.
    let _ = child.stdin.take().unwrap().write_all(given.as_bytes());
    let out = child.wait_with_output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    Ran {
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        code: out.status.code().unwrap_or(-1),
    }
}

/// Compares `actual` with the file at `path` (missing means empty), or writes it when
/// blessing. Returns a description of the difference.
fn expect(path: &Path, actual: &str) -> Option<String> {
    let expected = std::fs::read_to_string(path).unwrap_or_default();
    if expected == actual {
        return None;
    }
    if bless() {
        if actual.is_empty() {
            let _ = std::fs::remove_file(path);
        } else {
            std::fs::write(path, actual).unwrap();
        }
        return None;
    }
    let name = path.file_name().unwrap().to_string_lossy();
    Some(format!(
        "{name} differs.\n--- expected\n{expected}\n--- actual\n{actual}\n"
    ))
}

#[test]
fn corpus() {
    let dir = corpus_dir();
    let mut files = Vec::new();
    programs(&dir, "", &mut files);
    assert!(files.len() >= 50, "only {} programs found", files.len());
    let node = node();
    let node_waits = node.as_deref().is_some_and(node_waits);
    let mut db = Database::new();
    let mut failures = Vec::new();

    for rel in &files {
        let path = dir.join(rel);
        let text = std::fs::read_to_string(&path).unwrap();
        db.set_file(rel, text.clone());
        let source = SourceFile::new(rel.clone(), text.clone());
        let started = Instant::now();
        let diags = db.diagnostics(rel);
        let mut stderr = render(&diags, &source);
        // Every program without errors must build, or say why not (C03xx).
        let build = if diags.iter().any(Diagnostic::is_error) {
            None
        } else {
            match db.build(rel) {
                Ok(wasm) => Some(wasm),
                Err(ds) => {
                    stderr.push_str(&render(&ds, &source));
                    None
                }
            }
        };
        let took = started.elapsed();
        let mut problems = Vec::new();
        if took > SLOW {
            problems.push(format!("took {took:?} to check and build"));
        }
        problems.extend(expect(&path.with_extension("stderr"), &stderr));
        if let Some(fixed) = apply_fixes(&text, &diags) {
            problems.extend(expect(&path.with_extension("fixed"), &fixed));
        } else if path.with_extension("fixed").exists() {
            if bless() {
                std::fs::remove_file(path.with_extension("fixed")).unwrap();
            } else {
                problems.push("has a .fixed file but no diagnostic offers a fix".into());
            }
        }

        // `errors/C0204-....crn` must produce C0204; `valid/` and `perf/` programs no errors
        // from checking (C03xx, for what Phase 1 can't compile yet, is fine).
        if let Some(code) = rel.strip_prefix("errors/").and_then(|n| n.get(..5)) {
            if !message_codes(&stderr).any(|c| c == code) {
                problems.push(format!("is named for {code} but doesn't produce it"));
            }
        } else if diags.iter().any(Diagnostic::is_error) {
            problems.push("isn't in errors/ but has errors".into());
        }

        // A `valid/` program only waits for a later phase: building it may fail only with
        // C0301. (One that builds belongs in `run/`.)
        if rel.starts_with("valid/") {
            match &build {
                Some(_) => problems.push("builds, so it belongs in run/".into()),
                None => {
                    if let Some(c) = message_codes(&stderr).find(|c| *c != "C0301") {
                        problems.push(format!("is in valid/ but produces {c}"));
                    }
                }
            }
        }

        if rel.starts_with("run/") {
            match (&build, &node) {
                (None, _) => problems.push("is in run/ but doesn't build".into()),
                // A program that waits, on a Node that can't: the loader must refuse it
                // before any of it runs.
                (Some(wasm), Some(node)) if codegen::waits(wasm) && !node_waits => {
                    let ran = run(node, wasm, rel, &text);
                    if ran.code != 2 || !ran.stdout.is_empty() || !ran.stderr.contains("waits") {
                        problems.push(format!(
                            "should be refused by a host that can't wait; exit {}, stderr:\n{}",
                            ran.code, ran.stderr
                        ));
                    }
                }
                (Some(wasm), Some(node)) => {
                    let ran = run(node, wasm, rel, &text);
                    problems.extend(expect(&path.with_extension("stdout"), &ran.stdout));
                    let code: i32 = directive(&text, "exit").map_or(0, |c| c.parse().unwrap());
                    if ran.code != code {
                        problems.push(format!(
                            "exited with {}, not {code}; stderr:\n{}",
                            ran.code, ran.stderr
                        ));
                    }
                    let first = ran.stderr.lines().next().unwrap_or("");
                    match directive(&text, "panic") {
                        Some(m) if first != format!("panic: {m}") => problems
                            .push(format!("should panic with `{m}`; stderr:\n{}", ran.stderr)),
                        None if code == 0 && !ran.stderr.is_empty() => {
                            problems.push(format!("wrote to stderr:\n{}", ran.stderr))
                        }
                        _ => {}
                    }
                    // `//@ error: ...`: a program the host ends with an error that isn't a
                    // panic, such as one that awaited a cancelled task.
                    if let Some(m) = directive(&text, "error") {
                        if first != format!("error: {m}") {
                            problems.push(format!(
                                "should end with `error: {m}`; stderr:\n{}",
                                ran.stderr
                            ));
                        }
                    }
                }
                (Some(_), None) => {}
            }
        } else if path.with_extension("stdout").exists() {
            problems.push("has a .stdout file but isn't in run/".into());
        }

        if !problems.is_empty() {
            failures.push(format!("== {rel}\n{}", problems.join("\n")));
        }
    }

    // Expected files must belong to a program, so renaming one can't leave stale results.
    let mut stray = Vec::new();
    find_stray(&dir, &mut stray);
    failures.extend(
        stray
            .into_iter()
            .map(|p| format!("== {p}\nhas no .crn program")),
    );

    // Checking everything again reuses every result.
    let before = db.stats();
    for rel in &files {
        db.diagnostics(rel);
    }
    assert_eq!(db.stats(), before, "checking again recomputed something");

    assert!(
        failures.is_empty(),
        "{} of {} corpus programs failed (CAIRN_BLESS=1 accepts the new output):\n\n{}",
        failures.len(),
        files.len(),
        failures.join("\n")
    );
}

fn find_stray(dir: &Path, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            find_stray(&path, out);
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        // A project's expected output is beside its folder, `projects/name.stderr`.
        if matches!(ext, "stderr" | "stdout" | "fixed" | "tests")
            && !path.with_extension("crn").exists()
            && !path.with_extension("").is_dir()
        {
            out.push(path.display().to_string());
        }
    }
}

/// Every error code in `docs/errors.md` has a program in the corpus that produces it.
#[test]
fn every_error_code_has_an_example() {
    let doc =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/errors.md"))
            .unwrap();
    let codes: BTreeSet<&str> = doc
        .lines()
        .filter_map(|l| l.strip_prefix("| C"))
        .map(|l| &l[..4])
        .filter(|c| c.bytes().all(|b| b.is_ascii_digit()))
        .collect();
    assert!(codes.len() > 30, "found only {} codes", codes.len());
    let mut seen = BTreeSet::new();
    let mut stderr_files = Vec::new();
    collect_stderr(&corpus_dir(), &mut stderr_files);
    for text in &stderr_files {
        seen.extend(message_codes(text).map(|c| c[1..].to_string()));
    }
    let missing: Vec<String> = codes
        .iter()
        .filter(|c| !seen.contains(**c))
        .map(|c| format!("C{c}"))
        .filter(|c| !NOT_IN_CORPUS.iter().any(|(code, _)| code == c))
        .collect();
    assert!(
        missing.is_empty(),
        "no corpus program produces {}; add one under tests/corpus/errors/",
        missing.join(", ")
    );
    for (code, _) in NOT_IN_CORPUS {
        assert!(
            !seen.contains(&code[1..]),
            "{code} is listed as not in the corpus, but a program produces it"
        );
    }
}

/// The code of each message in rendered output: `error[C0204]: ...` gives `C0204`. Only the
/// first line of each message counts, not source lines quoted under it.
fn message_codes(stderr: &str) -> impl Iterator<Item = &str> {
    stderr.lines().filter_map(|l| {
        let rest = l
            .strip_prefix("error[")
            .or_else(|| l.strip_prefix("warning["))?;
        rest.get(..5).filter(|c| c.starts_with('C'))
    })
}

fn collect_stderr(dir: &Path, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            collect_stderr(&path, out);
        } else if path.extension().is_some_and(|e| e == "stderr") {
            out.push(std::fs::read_to_string(&path).unwrap());
        }
    }
}

/// The spec's lists of keywords and of words reserved for later are the lexer's own
/// (spec chapter 1). A word that moves from one to the other moves in both places.
#[test]
fn the_specs_word_lists_are_the_lexers() {
    use cairn_compiler::syntax::lexer::{Kw, RESERVED};
    let spec = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/01-syntax.md"),
    )
    .unwrap();
    // The words between backticks on the line after `heading`, or on the line itself.
    let words_after = |heading: &str| -> BTreeSet<String> {
        let mut lines = spec.lines().skip_while(|l| !l.starts_with(heading));
        let first = lines
            .next()
            .unwrap_or_else(|| panic!("no line `{heading}`"));
        let line = match first.contains('`') {
            true => first,
            false => lines.next().unwrap_or_default(),
        };
        let listed = line.split('`').nth(1).unwrap_or_default();
        listed.split_whitespace().map(str::to_string).collect()
    };
    let keywords: BTreeSet<String> = Kw::ALL.iter().map(|(word, _)| word.to_string()).collect();
    assert_eq!(words_after("**Keywords:**"), keywords);
    let reserved: BTreeSet<String> = RESERVED.iter().map(|w| w.to_string()).collect();
    assert_eq!(words_after("Reserved for later:"), reserved);
}
