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
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The runner. `__TESTS__` becomes the exports to call, in order. It writes one line per
/// finished test to `results.txt`: fields separated by tabs, each percent-encoded, so
/// nothing a test prints or panics with can be taken for a separator.
///
/// The tests run on a second thread. The first only watches: a test that loops for ever
/// keeps its own thread busy, and something has to notice when whoever started the
/// runner has gone (its standard input closes), stop, and clear the folder up.
const RUNNER: &str = r#"import { instantiate, asPanic, cairnFrames } from "./p.mjs";
import { appendFileSync, writeFileSync, rmSync } from "node:fs";
import { Worker, isMainThread } from "node:worker_threads";
if (isMainThread) {
  const worker = new Worker(new URL(import.meta.url));
  worker.on("error", (e) => {
    console.error(`${e?.name ?? "Error"}: ${e?.message ?? e}`);
    process.exit(1);
  });
  worker.on("exit", (code) => process.exit(code));
  const gone = () => {
    try { rmSync(new URL("./", import.meta.url), { recursive: true, force: true }); } catch {}
    process.exit(3);
  };
  process.stdin.on("end", gone).on("close", gone).on("error", gone);
  process.stdin.resume();
} else {
const tests = __TESTS__;
const file = new URL("./results.txt", import.meta.url);
writeFileSync(file, "");
Error.stackTraceLimit = 200;
for (const name of tests) {
  const start = performance.now();
  // What the test prints stays with the test.
  let printed = "";
  const output = {
    print: (s) => { printed += s + "\n"; },
    write: (s) => { printed += s; },
    flush: () => {},
  };
  let row = ["ok", "", "", "", "", ""];
  try {
    // A fresh copy of the program for each test: no test sees another's changes.
    const { exports } = await instantiate({ output });
    exports.main?.();
    exports[name]();
  } catch (error) {
    const panic = asPanic(error);
    const a = panic?.assert;
    const message = a
      ? a.name === "Fail" ? `Assert.Fail: ${a.left}` : `Assert.${a.name} failed`
      : panic ? panic.message : `${error?.name ?? "Error"}: ${error?.message ?? error}`;
    row = [
      "fail",
      message,
      a ? String(a.offset) : "",
      a && a.name !== "Fail" ? a.left : "",
      a && a.name !== "Fail" ? a.right : "",
      // The test's own frame is worth showing only for its line: which call in the test
      // led here. Without lines it says nothing the test's name doesn't.
      panic ? cairnFrames(panic).filter((f) => !f.startsWith("test ") || f.includes("(")).join("\n") : "",
    ];
  }
  const ms = (performance.now() - start).toFixed(2);
  appendFileSync(file, [...row, ms, printed].map((f) => encodeURIComponent(f)).join("\t") + "\n");
}
}
"#;

/// Undoes JavaScript's `encodeURIComponent`.
fn decode(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%')
            .then(|| field.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A name or message on one line: control characters as Cairn would write them.
fn one_line(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\n' => "\\n".to_string(),
            '\r' => "\\r".to_string(),
            '\t' => "\\t".to_string(),
            c if c.is_control() => format!("\\u{{{:x}}}", c as u32),
            c => c.to_string(),
        })
        .collect()
}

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
    /// What the test printed.
    output: String,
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
    // Inside an example: its lines so far, and whether its fence says it's Cairn.
    let mut example: Option<(Vec<(usize, String)>, bool)> = None;
    let mut in_text = false;
    for (i, line) in text.lines().enumerate() {
        // `///` inside a `"""` string is text, not a comment.
        let was_in_text = in_text;
        if line.matches("\"\"\"").count() % 2 == 1 {
            in_text = !in_text;
        }
        let doc = match line.trim_start().strip_prefix("///") {
            Some(doc) if !was_in_text => doc,
            _ => {
                example = None;
                continue;
            }
        };
        let doc = doc.strip_prefix(' ').unwrap_or(doc);
        if let Some(tag) = doc.trim_start().strip_prefix("```") {
            match example.take() {
                // The closing fence: write the test, if it's Cairn and says anything.
                Some((lines, true)) if lines.iter().any(|(_, l)| !l.trim().is_empty()) => {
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
                // The opening fence: a tag other than `cairn` means it's something else
                // (output, a shell command), shown but not run.
                None => {
                    let tag = tag.trim();
                    example = Some((Vec::new(), tag.is_empty() || tag == "cairn" || tag == "crn"));
                }
            }
        } else if let Some((lines, _)) = &mut example {
            lines.push((i + 1, doc.to_string()));
        }
    }
    (out, origin)
}

/// The most files one run collects: a folder far larger than a project was named by mistake.
const MAX_TEST_FILES: usize = 5_000;

/// Every `.crn` file named, or under a directory named, in a stable order.
pub(crate) fn collect(paths: &[String]) -> Result<Vec<String>, String> {
    fn walk(dir: &Path, top: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        entries.sort();
        for p in entries {
            let hidden = p
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'));
            if hidden {
                continue;
            }
            // A link to a folder isn't followed: it can point anywhere, or back at itself.
            // A link to a file is taken only if the file is under the folder that was named:
            // a link called `notes.crn` to a private file elsewhere would otherwise have
            // that file read, and quoted in the errors.
            let linked = std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink());
            if p.is_dir() {
                if !linked && p.file_name().is_some_and(|n| n != "target") {
                    walk(&p, top, out)?;
                }
            } else if p.extension().is_some_and(|e| e == "crn") {
                let stays = !linked
                    || std::fs::canonicalize(&p).is_ok_and(|real| {
                        real.starts_with(top) && real.extension().is_some_and(|e| e == "crn")
                    });
                if stays {
                    out.push(p);
                }
            }
            if out.len() > MAX_TEST_FILES {
                return Err(std::io::Error::other(format!(
                    "more than {MAX_TEST_FILES} Cairn files here; name a smaller folder"
                )));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    for p in paths {
        let path = Path::new(p);
        if path.is_dir() {
            let mut found = Vec::new();
            let top =
                std::fs::canonicalize(path).map_err(|e| format!("error: can't read {p}: {e}"))?;
            walk(path, &top, &mut found).map_err(|e| format!("error: can't read {p}: {e}"))?;
            files.extend(found.iter().map(|f| f.to_string_lossy().into_owned()));
        } else {
            files.push(p.clone());
        }
    }
    Ok(files)
}

/// How Node ended: what it wrote to standard error, and how it stopped.
struct Ran {
    stderr: String,
    status: String,
    timed_out: bool,
}

/// Runs the runner in `dir`. With a limit, Node is stopped when it has run that long: a
/// test that never finishes is then a failed test, not a command that never returns.
fn run_node(node: &str, dir: &Path, limit: Option<Duration>) -> Result<Ran, String> {
    let start_failed = |e: std::io::Error| format!("error: couldn't start {node}: {e}");
    // Standard error goes to a file, so a runner that says a lot can't fill a pipe and
    // wait for a reader that is waiting for it.
    let err_path = dir.join("stderr.txt");
    let err_file = std::fs::File::create(&err_path)
        .map_err(|e| format!("error: can't write to {}: {e}", dir.display()))?;
    let mut child = Command::new(node)
        .arg(dir.join("run.mjs"))
        // Held open for as long as this command lives: the runner stops when it closes,
        // so nothing is left running if this command is killed.
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::from(err_file))
        .spawn()
        .map_err(start_failed)?;
    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait().map_err(start_failed)? {
            Some(status) => break status,
            None if limit.is_some_and(|l| started.elapsed() >= l) => {
                timed_out = true;
                let _ = child.kill();
                break child.wait().map_err(start_failed)?;
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    Ok(Ran {
        stderr: std::fs::read_to_string(&err_path).unwrap_or_default(),
        status: status.to_string(),
        timed_out,
    })
}

fn run_file(
    path: &str,
    node: &str,
    limit: Option<Duration>,
    doc_tests: bool,
) -> Result<Option<FileResult>, String> {
    if let Some(why) = crate::project::not_built_yet(path) {
        return Ok(Some(FileResult::Broken(why)));
    }
    let original = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            return Ok(Some(FileResult::Broken(format!(
                "error: can't read {path}: {e}\n"
            ))))
        }
    };
    // `--no-doc-tests`: only the file's own `test` blocks. A judge running hidden tests
    // against someone else's code uses it, so a doc comment can't add code of its own.
    let (text, origin) = if doc_tests {
        with_doc_tests(&original)
    } else {
        (original.clone(), Vec::new())
    };
    let own_lines = original.lines().count();
    let source = SourceFile::new(path.to_string(), text.clone());
    // A place in the text that was compiled, as a place in the file: a line of a doc
    // example maps back to its comment (past the `///` and the space after it).
    let moved = |line: usize, col: usize| -> (usize, usize) {
        match line.checked_sub(own_lines + 1).and_then(|i| origin.get(i)) {
            Some(&from) if from > 0 => {
                let comment = original.lines().nth(from - 1).unwrap_or_default();
                let slashes = comment.find("///").unwrap_or(0) + 3;
                let space = comment[slashes..].starts_with(' ') as usize;
                (from, col + slashes + space)
            }
            _ => (line, col),
        }
    };
    let place = |offset: u32| -> (usize, usize) {
        let (line, col) = source.line_col(offset);
        moved(line, col)
    };
    // A frame of a panic, `Name (file:line:col)`, with its place put the same way.
    let frame = |text: &str| -> String {
        let placed = text.strip_suffix(')').and_then(|t| t.rsplit_once(" ("));
        let Some((name, at)) = placed else {
            return text.to_string();
        };
        let mut parts = at.rsplitn(3, ':');
        let col = parts.next().and_then(|c| c.parse::<usize>().ok());
        let line = parts.next().and_then(|l| l.parse::<usize>().ok());
        match (parts.next(), line, col) {
            (Some(file), Some(line), Some(col)) => {
                let (line, col) = moved(line, col);
                format!("{name} ({file}:{line}:{col})")
            }
            _ => text.to_string(),
        }
    };
    let mut db = Database::new();
    db.set_file(path, &text);
    let (wasm, tests): (Vec<u8>, Vec<TestInfo>) = match db.build_tests(path) {
        Ok(built) => built,
        Err(diags) => {
            let errors: Vec<&Diagnostic> = diags.iter().filter(|d| d.is_error()).collect();
            // Nothing wrong with the program: it uses something a later phase compiles
            // (`async`, the AI library). Its tests can't run, which isn't the same as
            // failing. A gap in what this phase should compile is a failure: it would
            // otherwise hide the file's other tests.
            let later = errors.iter().all(|d| codegen::later_phase_gap(d));
            if later {
                if !db.outline(path).contains("test \"") {
                    return Ok(None);
                }
                let what: Vec<String> = errors
                    .iter()
                    .map(|d| {
                        d.message
                            .replace(" can't be compiled to WebAssembly yet", "")
                    })
                    .collect();
                return Ok(Some(FileResult::Skipped(what.join("; "))));
            }
            let mut out = String::new();
            for d in errors {
                if (d.span.start as usize) < original.len() {
                    out.push_str(&d.render(&source));
                    out.push('\n');
                    continue;
                }
                // In a doc example: point at the comment, not at the generated test.
                let (line, col) = place(d.span.start);
                let code = source.line_text(source.line_col(d.span.start).0);
                out.push_str(&format!(
                    "error[{}]: {}\n  --> {path}:{line}:{col} (in a doc example)\n   | {}\n\n",
                    d.code,
                    d.message,
                    code.trim_end()
                ));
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
    // The clock alone doesn't tell two runs apart when they start together on two threads
    // of one process (the MCP server, the tests): they would share a folder, and the
    // first to finish would remove it from under the other.
    static RUNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let run = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cairn-test-{}-{stamp}-{run}", std::process::id()));
    let fail = |e: std::io::Error| format!("error: can't write to {}: {e}", dir.display());
    std::fs::create_dir_all(&dir).map_err(fail)?;
    let exports: Vec<String> = tests.iter().map(|t| json_str(&t.export)).collect();
    let runner = RUNNER.replace("__TESTS__", &format!("[{}]", exports.join(", ")));
    let written = std::fs::write(dir.join("p.wasm"), &wasm)
        .and_then(|()| std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")))
        .and_then(|()| std::fs::write(dir.join("run.mjs"), runner));
    // The runner prints nothing itself; what Node says when it dies is kept for the report.
    let ran = written
        .map_err(fail)
        .and_then(|()| run_node(node, &dir, limit));
    let results = std::fs::read_to_string(dir.join("results.txt")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    let ran = ran?;
    let finished: Vec<&str> = results.lines().collect();
    let mut out = Vec::new();
    for (i, t) in tests.iter().enumerate() {
        let line = match t.name.strip_prefix("doc example (line ") {
            Some(rest) if source.line_col(t.offset).0 > own_lines => {
                rest.trim_end_matches(')').parse().unwrap_or(0)
            }
            _ => source.line_col(t.offset).0,
        };
        let mut result = TestResult {
            name: t.name.clone(),
            line,
            ok: false,
            message: String::new(),
            at: None,
            left: String::new(),
            right: String::new(),
            frames: Vec::new(),
            ms: "0".into(),
            output: String::new(),
        };
        match finished.get(i) {
            Some(record) => {
                let f: Vec<String> = record.split('\t').map(decode).collect();
                let get = |i: usize| f.get(i).cloned().unwrap_or_default();
                result.ok = get(0) == "ok";
                result.message = get(1);
                result.at = get(2).parse::<u32>().ok().map(place);
                result.left = get(3);
                result.right = get(4);
                result.frames = get(5)
                    .lines()
                    .filter(|s| !s.is_empty())
                    .map(frame)
                    .collect();
                result.ms = get(6);
                result.output = get(7);
            }
            // The runner died in this test (out of memory, most likely) or before
            // reaching it.
            None if i == finished.len() && ran.timed_out => {
                let limit = limit.map_or(0.0, |l| l.as_secs_f64());
                result.message = format!("this test was stopped: the file's tests ran for {limit} seconds without finishing");
            }
            None if ran.timed_out => {
                result.message = "not run: an earlier test ran out of time".into();
            }
            None if i == finished.len() => {
                let why = ran
                    .stderr
                    .lines()
                    .find(|l| l.contains("FATAL ERROR") || l.contains("Error"))
                    .map_or(String::new(), |l| format!(": {}", l.trim()));
                result.message = format!("this test stopped the runner ({}){why}", ran.status);
            }
            None => result.message = "not run: an earlier test stopped the runner".into(),
        }
        out.push(result);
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

/// The report, and how many tests passed, how many failed, and how many files didn't build.
fn text_report(files: &[(String, FileResult)]) -> (String, usize, usize, usize) {
    let mut out = String::new();
    let (mut passed, mut failed, mut broken) = (0, 0, 0);
    for (path, result) in files {
        out.push_str(path);
        out.push('\n');
        match result {
            FileResult::Broken(messages) => {
                broken += 1;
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
                    let name = one_line(&t.name);
                    if t.ok {
                        passed += 1;
                        out.push_str(&format!("  ok    {name} ({} ms)\n", t.ms));
                        continue;
                    }
                    failed += 1;
                    out.push_str(&format!("  FAIL  {name}\n"));
                    let place = match t.at {
                        Some((line, col)) => format!(" at {path}:{line}:{col}"),
                        None => String::new(),
                    };
                    let mut message = t.message.lines();
                    out.push_str(&format!(
                        "        {}{place}\n",
                        message.next().unwrap_or_default()
                    ));
                    for more in message {
                        out.push_str(&format!("        {more}\n"));
                    }
                    if t.at.is_some() && !(t.left.is_empty() && t.right.is_empty()) {
                        out.push_str(&format!("          left:  {}\n", t.left));
                        out.push_str(&format!("          right: {}\n", t.right));
                        // (For `NotEqual` the two are the same: nothing to point at.)
                        let differ = !t.message.starts_with("Assert.NotEqual");
                        if let Some(d) = first_difference(&t.left, &t.right).filter(|_| differ) {
                            for line in d.lines() {
                                out.push_str(&format!("          {line}\n"));
                            }
                        }
                    }
                    for frame in &t.frames {
                        out.push_str(&format!("          in {frame}\n"));
                    }
                    if !t.output.is_empty() {
                        out.push_str("        it printed:\n");
                        for line in t.output.lines() {
                            out.push_str(&format!("          {line}\n"));
                        }
                    }
                }
            }
        }
    }
    (out, passed, failed, broken)
}

fn json_report(files: &[(String, FileResult)]) -> (String, usize, usize, usize) {
    let (mut passed, mut failed, mut broken) = (0, 0, 0);
    let mut file_parts = Vec::new();
    for (path, result) in files {
        let mut tests_json = Vec::new();
        let mut error = String::new();
        match result {
            FileResult::Broken(messages) => {
                broken += 1;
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
                    if !t.output.is_empty() {
                        fields.push(format!("\"output\":{}", json_str(&t.output)));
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
            "{{\"passed\":{passed},\"failed\":{failed},\"broken\":{broken},\"files\":[{}]}}\n",
            file_parts.join(",")
        ),
        passed,
        failed,
        broken,
    )
}

pub fn test_command(args: &[String]) -> Outcome {
    let mut json = false;
    let mut limit = None;
    let mut doc_tests = true;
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
            "--timeout" => {
                i += 1;
                match args.get(i).and_then(|s| s.parse::<f64>().ok()) {
                    Some(seconds) if seconds > 0.0 && seconds <= 86_400.0 => {
                        limit = Some(Duration::from_secs_f64(seconds))
                    }
                    _ => {
                        return Outcome::fail(format!(
                            "error: `--timeout` takes a number of seconds up to a day, like `--timeout 30`, not `{}`",
                            args.get(i).map_or("", String::as_str)
                        ))
                    }
                }
            }
            "--no-doc-tests" => doc_tests = false,
            flag if flag.starts_with('-') => {
                return Outcome::fail(format!(
                    "error: unknown option `{flag}`. Usage: cairn test [--format text|json] [--timeout <seconds>] [--no-doc-tests] [file.crn or folder]..."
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
        match run_file(f, &node, limit, doc_tests) {
            Ok(Some(r)) => results.push((f.clone(), r)),
            Ok(None) => {}
            Err(e) => return Outcome::fail(e),
        }
    }
    let (mut out, passed, failed, broken) = if json {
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
        let mut extra = String::new();
        if broken > 0 {
            extra.push_str(&format!(
                " {} {} build.",
                count(broken, "file"),
                if broken == 1 { "doesn't" } else { "don't" }
            ));
        }
        if skipped > 0 {
            extra.push_str(&format!(" {} skipped.", count(skipped, "file")));
        }
        out.push_str(&match (total, failed) {
            (0, _) => format!("No tests ran in {}.{extra}\n", count(files.len(), "file")),
            (_, 0) => format!("{}: all passed.{extra}\n", count(total, "test")),
            _ => format!(
                "{}: {passed} passed, {failed} failed.{extra}\n",
                count(total, "test")
            ),
        });
    }
    Outcome {
        stdout: out,
        success: failed == 0 && broken == 0,
        ..Outcome::default()
    }
}
