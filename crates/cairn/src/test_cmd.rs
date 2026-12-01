//! `cairn test`: runs the `test` blocks in the given files (decision 0024).
//!
//! Each file is built with its tests as exported functions. A small JavaScript runner
//! gives every test a fresh instance of the module, runs the top-level `let`s and then
//! the test, and writes what happened to a file this command reads back.

use super::{count, node_problem, Outcome};
use cairn_compiler::codegen::{self, TestInfo};
use cairn_compiler::db::Database;
use cairn_compiler::diag::{json_str, Diagnostic, SourceFile};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Separators in the runner's results file: between fields, between tests, and between
/// the frames of a stack. None of them can appear in Cairn text by accident.
const FIELD: char = '\u{1f}';
const RECORD: char = '\u{1e}';
const FRAME: char = '\u{1d}';

/// The runner. `__TESTS__` becomes the exports to call, in order.
const RUNNER: &str = r#"import { instantiate, asPanic, cairnFrames } from "./p.mjs";
import { writeFileSync } from "node:fs";
const tests = __TESTS__;
const out = [];
Error.stackTraceLimit = 200;
for (const name of tests) {
  const start = performance.now();
  let row = ["ok", "", "", "", "", ""];
  let flush = () => {};
  try {
    // A fresh copy of the program for each test: no test sees another's changes.
    const { exports, output } = await instantiate();
    flush = () => output.flush();
    exports.main?.();
    exports[name]();
  } catch (error) {
    const panic = asPanic(error);
    if (!panic) throw error;
    const a = panic.assert;
    row = [
      "fail",
      a ? (a.name === "Fail" ? `Assert.Fail: ${a.left}` : `Assert.${a.name} failed`) : panic.message,
      a ? String(a.offset) : "",
      a && a.name !== "Fail" ? a.left : "",
      a && a.name !== "Fail" ? a.right : "",
      // The test's own frame says nothing new; what it called does.
      cairnFrames(panic).filter((f) => !f.startsWith("test ")).join("\u001d"),
    ];
  }
  flush();
  out.push([...row, (performance.now() - start).toFixed(2)].join("\u001f"));
}
writeFileSync(new URL("./results.txt", import.meta.url), out.join("\u001e"));
"#;

struct TestResult {
    name: String,
    line: usize,
    ok: bool,
    message: String,
    /// Where an `Assert` failed.
    at: Option<(usize, usize)>,
    left: String,
    right: String,
    frames: Vec<String>,
    ms: String,
}

enum FileResult {
    /// The file doesn't build: its messages, already rendered.
    Broken(String),
    /// The file is fine, but uses something a later phase compiles: what, in a few words.
    Skipped(String),
    Ran(Vec<TestResult>),
}

/// Code examples in doc comments, as tests added after the file's own text.
///
/// A doc comment (`///` lines) can hold an example between two lines of three backticks;
/// each becomes `test "doc example (line N)" { ... }`. Returns the text to compile and,
/// for each line added, the line of the original file it came from (0 for the lines that
/// only wrap an example).
fn with_doc_tests(text: &str) -> (String, Vec<usize>) {
    let mut out = String::from(text);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    let mut origin = Vec::new();
    let mut example: Option<Vec<(usize, String)>> = None;
    for (i, line) in text.lines().enumerate() {
        let Some(doc) = line.trim_start().strip_prefix("///") else {
            example = None;
            continue;
        };
        let doc = doc.strip_prefix(' ').unwrap_or(doc);
        if doc.trim_start().starts_with("```") {
            match example.take() {
                // The closing fence: write the test.
                Some(lines) if !lines.is_empty() => {
                    out.push_str(&format!("test \"doc example (line {})\" {{\n", lines[0].0));
                    origin.push(0);
                    for (n, code) in lines {
                        out.push_str(&code);
                        out.push('\n');
                        origin.push(n);
                    }
                    out.push_str("}\n");
                    origin.push(0);
                }
                Some(_) => {}
                None => example = Some(Vec::new()),
            }
        } else if let Some(lines) = &mut example {
            lines.push((i + 1, doc.to_string()));
        }
    }
    (out, origin)
}

/// Every `.crn` file named, or under a directory named, in a stable order.
fn collect(paths: &[String]) -> Result<Vec<String>, String> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        entries.sort();
        for p in entries {
            let hidden = p
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'));
            if p.is_dir() {
                if !hidden && p.file_name().is_some_and(|n| n != "target") {
                    walk(&p, out)?;
                }
            } else if p.extension().is_some_and(|e| e == "crn") {
                out.push(p);
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    for p in paths {
        let path = Path::new(p);
        if path.is_dir() {
            let mut found = Vec::new();
            walk(path, &mut found).map_err(|e| format!("error: can't read {p}: {e}"))?;
            files.extend(found.iter().map(|f| f.to_string_lossy().into_owned()));
        } else {
            files.push(p.clone());
        }
    }
    Ok(files)
}

fn run_file(path: &str, node: &str) -> Result<Option<FileResult>, String> {
    let original =
        std::fs::read_to_string(path).map_err(|e| format!("error: can't read {path}: {e}"))?;
    let (text, origin) = with_doc_tests(&original);
    let own_lines = original.lines().count();
    let source = SourceFile::new(path.to_string(), text.clone());
    // A place in the text that was compiled, as a place in the file: a line of a doc
    // example maps back to its comment (past the `/// `).
    let place = |offset: u32| -> (usize, usize) {
        let (line, col) = source.line_col(offset);
        match line.checked_sub(own_lines + 1).and_then(|i| origin.get(i)) {
            Some(&from) if from > 0 => {
                let indent = original
                    .lines()
                    .nth(from - 1)
                    .map_or(0, |l| l.find("///").unwrap_or(0) + 4);
                (from, col + indent)
            }
            _ => (line, col),
        }
    };
    let mut db = Database::new();
    db.set_file(path, &text);
    let (wasm, tests): (Vec<u8>, Vec<TestInfo>) = match db.build_tests(path) {
        Ok(built) => built,
        Err(diags) => {
            // Nothing wrong with the program: it uses something `cairn build` doesn't
            // compile yet. Its tests can't run, which isn't the same as failing.
            let later = diags.iter().all(|d| !d.is_error() || d.code == "C0301");
            if later {
                if !db.outline(path).contains("test \"") {
                    return Ok(None);
                }
                let what: Vec<String> = diags
                    .iter()
                    .filter(|d| d.is_error())
                    .map(|d| {
                        d.message
                            .replace(" can't be compiled to WebAssembly yet", "")
                    })
                    .collect();
                return Ok(Some(FileResult::Skipped(what.join("; "))));
            }
            let mut out = String::new();
            for d in diags.iter().filter(|d| Diagnostic::is_error(d)) {
                out.push_str(&d.render(&source));
                out.push('\n');
            }
            return Ok(Some(FileResult::Broken(out)));
        }
    };
    if tests.is_empty() {
        return Ok(None);
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!("cairn-test-{}-{stamp}", std::process::id()));
    let fail = |e: std::io::Error| format!("error: can't write to {}: {e}", dir.display());
    std::fs::create_dir_all(&dir).map_err(fail)?;
    let exports: Vec<String> = tests.iter().map(|t| json_str(&t.export)).collect();
    let runner = RUNNER.replace("__TESTS__", &format!("[{}]", exports.join(", ")));
    let written = std::fs::write(dir.join("p.wasm"), &wasm)
        .and_then(|()| std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")))
        .and_then(|()| std::fs::write(dir.join("run.mjs"), runner));
    let ran = written.map_err(fail).and_then(|()| {
        Command::new(node)
            .arg(dir.join("run.mjs"))
            .status()
            .map_err(|e| format!("error: couldn't start {node}: {e}"))
    });
    let results = std::fs::read_to_string(dir.join("results.txt"));
    let _ = std::fs::remove_dir_all(&dir);
    let status = ran?;
    let Ok(results) = results else {
        return Err(format!(
            "error: the tests in {path} stopped before finishing ({status})"
        ));
    };
    let mut out = Vec::new();
    for (t, record) in tests.iter().zip(results.split(RECORD)) {
        let f: Vec<&str> = record.split(FIELD).collect();
        let get = |i: usize| f.get(i).copied().unwrap_or_default().to_string();
        out.push(TestResult {
            name: t.name.clone(),
            line: match t.name.strip_prefix("doc example (line ") {
                Some(rest) if source.line_col(t.offset).0 > own_lines => {
                    rest.trim_end_matches(')').parse().unwrap_or(0)
                }
                _ => source.line_col(t.offset).0,
            },
            ok: get(0) == "ok",
            message: get(1),
            at: get(2).parse::<u32>().ok().map(place),
            left: get(3),
            right: get(4),
            frames: get(5)
                .split(FRAME)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
            ms: get(6),
        });
    }
    Ok(Some(FileResult::Ran(out)))
}

/// For two long values that differ: where they first do, with a little of each side.
fn first_difference(left: &str, right: &str) -> Option<String> {
    if left.chars().count().max(right.chars().count()) < 40 {
        return None;
    }
    let (l, r): (Vec<char>, Vec<char>) = (left.chars().collect(), right.chars().collect());
    let same = l.iter().zip(&r).take_while(|(a, b)| a == b).count();
    let piece = |v: &[char]| -> String {
        let from = same.saturating_sub(12);
        let to = (same + 24).min(v.len());
        let mut s: String = v[from.min(v.len())..to].iter().collect();
        if from > 0 {
            s.insert_str(0, "...");
        }
        if to < v.len() {
            s.push_str("...");
        }
        s
    };
    Some(format!(
        "first difference at character {}:\n  left:  {}\n  right: {}",
        same + 1,
        piece(&l),
        piece(&r)
    ))
}

fn text_report(files: &[(String, FileResult)]) -> (String, usize, usize) {
    let mut out = String::new();
    let (mut passed, mut failed) = (0, 0);
    for (path, result) in files {
        out.push_str(path);
        out.push('\n');
        match result {
            FileResult::Broken(messages) => {
                failed += 1;
                out.push_str("  FAIL  (doesn't build)\n");
                for line in messages.lines() {
                    out.push_str(&format!("        {line}\n"));
                }
            }
            FileResult::Skipped(what) => {
                out.push_str(&format!("  skip  not compiled yet: {what}\n"));
            }
            FileResult::Ran(tests) => {
                for t in tests {
                    if t.ok {
                        passed += 1;
                        out.push_str(&format!("  ok    {} ({} ms)\n", t.name, t.ms));
                        continue;
                    }
                    failed += 1;
                    out.push_str(&format!("  FAIL  {}\n", t.name));
                    let place = match t.at {
                        Some((line, col)) => format!(" at {path}:{line}:{col}"),
                        None => String::new(),
                    };
                    out.push_str(&format!("        {}{place}\n", t.message));
                    if t.at.is_some() && !(t.left.is_empty() && t.right.is_empty()) {
                        out.push_str(&format!("          left:  {}\n", t.left));
                        out.push_str(&format!("          right: {}\n", t.right));
                        if let Some(d) = first_difference(&t.left, &t.right) {
                            for line in d.lines() {
                                out.push_str(&format!("          {line}\n"));
                            }
                        }
                    }
                    for frame in &t.frames {
                        out.push_str(&format!("          in {frame}\n"));
                    }
                }
            }
        }
    }
    (out, passed, failed)
}

fn json_report(files: &[(String, FileResult)]) -> (String, usize, usize) {
    let (mut passed, mut failed) = (0, 0);
    let mut file_parts = Vec::new();
    for (path, result) in files {
        let mut tests_json = Vec::new();
        let mut error = String::new();
        match result {
            FileResult::Broken(messages) => {
                failed += 1;
                error = format!(",\"error\":{}", json_str(messages.trim_end()));
            }
            FileResult::Skipped(what) => {
                error = format!(",\"skipped\":{}", json_str(what));
            }
            FileResult::Ran(tests) => {
                for t in tests {
                    if t.ok {
                        passed += 1;
                    } else {
                        failed += 1;
                    }
                    let mut fields = vec![
                        format!("\"name\":{}", json_str(&t.name)),
                        format!("\"line\":{}", t.line),
                        format!("\"status\":\"{}\"", if t.ok { "passed" } else { "failed" }),
                        format!("\"ms\":{}", t.ms.parse::<f64>().unwrap_or(0.0)),
                    ];
                    if !t.ok {
                        fields.push(format!("\"message\":{}", json_str(&t.message)));
                        if let Some((line, col)) = t.at {
                            fields.push(format!(
                                "\"at\":{{\"line\":{line},\"column\":{col}}},\"left\":{},\"right\":{}",
                                json_str(&t.left),
                                json_str(&t.right)
                            ));
                        }
                        let frames: Vec<String> = t.frames.iter().map(|f| json_str(f)).collect();
                        fields.push(format!("\"stack\":[{}]", frames.join(",")));
                    }
                    tests_json.push(format!("{{{}}}", fields.join(",")));
                }
            }
        }
        file_parts.push(format!(
            "{{\"file\":{}{error},\"tests\":[{}]}}",
            json_str(path),
            tests_json.join(",")
        ));
    }
    (
        format!(
            "{{\"passed\":{passed},\"failed\":{failed},\"files\":[{}]}}\n",
            file_parts.join(",")
        ),
        passed,
        failed,
    )
}

pub fn test_command(args: &[String]) -> Outcome {
    let mut json = false;
    let mut paths = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--format" => {
                i += 1;
                match args.get(i).map(String::as_str) {
                    Some("json") => json = true,
                    Some("text") => json = false,
                    other => {
                        return Outcome::fail(format!(
                            "error: `--format` takes `text` or `json`, not `{}`",
                            other.unwrap_or("")
                        ))
                    }
                }
            }
            flag if flag.starts_with('-') => {
                return Outcome::fail(format!(
                    "error: unknown option `{flag}`. Usage: cairn test [--format text|json] [file.crn or folder]..."
                ))
            }
            path => paths.push(path.to_string()),
        }
        i += 1;
    }
    if paths.is_empty() {
        paths.push(".".into());
    }
    let files = match collect(&paths) {
        Ok(f) => f,
        Err(e) => return Outcome::fail(e),
    };
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    if let Some(problem) = node_problem(&node) {
        return Outcome::fail(problem.replace("`cairn run`", "`cairn test`"));
    }
    let mut results = Vec::new();
    for f in &files {
        match run_file(f, &node) {
            Ok(Some(r)) => results.push((f.clone(), r)),
            Ok(None) => {}
            Err(e) => return Outcome::fail(e),
        }
    }
    let (mut out, passed, failed) = if json {
        json_report(&results)
    } else {
        text_report(&results)
    };
    if !json {
        let total = passed + failed;
        let skipped = results
            .iter()
            .filter(|(_, r)| matches!(r, FileResult::Skipped(_)))
            .count();
        let skipped = match skipped {
            0 => String::new(),
            n => format!(" {} skipped.", count(n, "file")),
        };
        out.push_str(&match (total, failed) {
            (0, _) => format!("No tests ran in {}.{skipped}\n", count(files.len(), "file")),
            (_, 0) => format!("{}: all passed.{skipped}\n", count(total, "test")),
            _ => format!(
                "{}: {passed} passed, {failed} failed.{skipped}\n",
                count(total, "test")
            ),
        });
    }
    Outcome {
        stdout: out,
        success: failed == 0,
        ..Outcome::default()
    }
}
