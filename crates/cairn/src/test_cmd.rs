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

/// The runner. `__TESTS__` becomes the tests to run, in order: for each, the export that
/// makes its file's top-level `let`s (or `null`) and the export that is the test. It writes one line per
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
  let leaving = false;
  worker.on("exit", (code) => leaving || process.exit(code));
  // The worker may still be writing in the folder, which can fail one removal (CI, 14
  // December 2026, left a folder behind): stopped first, and the removal tried again.
  const gone = async () => {
    if (leaving) return;
    leaving = true;
    try { await worker.terminate(); } catch {}
    try { rmSync(new URL("./", import.meta.url), { recursive: true, force: true, maxRetries: 5, retryDelay: 20 }); } catch {}
    process.exit(3);
  };
  process.stdin.on("end", gone).on("close", gone).on("error", gone);
  process.stdin.resume();
} else {
const tests = __TESTS__;
const file = new URL("./results.txt", import.meta.url);
writeFileSync(file, "");
Error.stackTraceLimit = 200;
for (const [setup, name, needs] of tests) {
  // A test that allows itself a capability this run doesn't grant isn't run (decision
  // 0063).
  if (needs !== null) {
    appendFileSync(file, ["skip", needs, "", "", "", "", "0", ""].map((f) => encodeURIComponent(f)).join("\t") + "\n");
    continue;
  }
  const start = performance.now();
  // What the test prints stays with the test.
  let printed = "";
  const output = {
    print: (s) => { printed += s + "\n"; },
    write: (s) => { printed += s; },
    flush: () => {},
  };
  let row = ["ok", "", "", "", "", ""];
  // Every buffer the test makes, until it is freed.
  const buffers = new Map();
  try {
    // A fresh copy of the program for each test: no test sees another's changes.
    // A test may wait (decision 0047), so it is entered through `call`.
    // The module lists what all its tests allow themselves; which of them run was
    // decided above, test by test.
    // Its log records too (decision 0073), a line each, control characters escaped.
    const log = (r) => {
      const err = r.error ? `  ${r.error.kind}: ${r.error.message}` : "";
      printed += `${r.level.padEnd(5)} ${r.message}${err}`.replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029]/g, (c) => `\\u{${c.charCodeAt(0).toString(16)}}`) + "\n";
    };
    // A virtual clock and a seeded generator (decision 0077): a test of a 30-second timeout
    // runs at once, and gets the same times and numbers on every run.
    const { exports, call } = await instantiate({ output, buffers, log, clock: "virtual", seed: 1, grant: __GRANT__, late: true });
    if (setup !== null && exports[setup]) await call(setup);
    // What the file's own `let`s made is theirs, not the test's.
    buffers.clear();
    await call(name);
    // A buffer still held when the test ends was left to the collector: a test frees what
    // it makes, with `Free()` or `using` (decision 0023), as Zig's testing allocator asks.
    if (buffers.size > 0) {
      const left = [...buffers.values()];
      const bytes = left.reduce((n, b) => n + b.bytes, 0);
      const n = left.length;
      row = [
        "fail",
        `the test leaves ${n} buffer${n === 1 ? "" : "s"} (${bytes} byte${bytes === 1 ? "" : "s"}) allocated: free ${n === 1 ? "it" : "each"} with \`Free()\`, or make ${n === 1 ? "it" : "them"} with \`using\`. The first was made here:`,
        "",
        "",
        "",
        cairnFrames(left[0].made).filter((f) => !f.startsWith("test ") || f.includes("(")).join("\n"),
      ];
    }
  } catch (error) {
    const panic = asPanic(error);
    const a = panic?.assert;
    // `True` and `False` say each side of a comparison in the message (power asserts).
    const sides = a && (a.name === "True" || a.name === "False");
    const message = a
      ? a.name === "Fail" ? `Assert.Fail: ${a.left}` : sides ? panic.message : `Assert.${a.name} failed`
      : panic ? panic.message : `${error?.name ?? "Error"}: ${error?.message ?? error}`;
    row = [
      "fail",
      message,
      a ? String(a.offset) : "",
      a && a.name !== "Fail" && !sides ? a.left : "",
      a && a.name !== "Fail" && !sides ? a.right : "",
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
    /// The file that is in, if it isn't the test's own (a project's test can call a
    /// function of another file that asserts).
    at_file: Option<String>,
    left: String,
    right: String,
    frames: Vec<String>,
    ms: String,
    /// What the test printed.
    output: String,
    /// It wasn't run: the capabilities its `[Allow(...)]` asks for that this run doesn't
    /// grant (decision 0063).
    not_run: Option<String>,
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

/// A file as it is tested: its own text, and the text that is compiled, which has the
/// examples in its doc comments added as tests after it.
struct Tested {
    path: String,
    original: String,
    /// For each line added, the line of the file it came from.
    origin: Vec<usize>,
    own_lines: usize,
    /// The text that is compiled.
    source: SourceFile,
}

impl Tested {
    /// Reads the file. `Err` is what to say if it can't be read.
    fn read(path: &str, doc_tests: bool) -> Result<Tested, String> {
        let original = std::fs::read_to_string(path)
            .map_err(|e| format!("error: can't read {path}: {e}\n"))?;
        // `--no-doc-tests`: only the file's own `test` blocks. A judge running hidden tests
        // against someone else's code uses it, so a doc comment can't add code of its own.
        let (text, origin) = if doc_tests {
            with_doc_tests(&original)
        } else {
            (original.clone(), Vec::new())
        };
        Ok(Tested {
            path: path.to_string(),
            own_lines: original.lines().count(),
            original,
            origin,
            source: SourceFile::new(path.to_string(), text),
        })
    }

    /// A place in the text that was compiled, as a place in the file: a line of a doc
    /// example maps back to its comment (past the `///` and the space after it).
    fn moved(&self, line: usize, col: usize) -> (usize, usize) {
        match line
            .checked_sub(self.own_lines + 1)
            .and_then(|i| self.origin.get(i))
        {
            Some(&from) if from > 0 => {
                let comment = self.original.lines().nth(from - 1).unwrap_or_default();
                let slashes = comment.find("///").unwrap_or(0) + 3;
                let space = comment[slashes..].starts_with(' ') as usize;
                (from, col + slashes + space)
            }
            _ => (line, col),
        }
    }

    fn place(&self, offset: u32) -> (usize, usize) {
        let (line, col) = self.source.line_col(offset);
        self.moved(line, col)
    }

    /// The line a test is on: for a doc example, the line its comment's example starts.
    fn test_line(&self, name: &str, offset: u32) -> usize {
        let line = self.source.line_col(offset).0;
        match name.strip_prefix("doc example (line ") {
            Some(rest) if line > self.own_lines => rest.trim_end_matches(')').parse().unwrap_or(0),
            _ => line,
        }
    }

    /// The file's errors, as the report shows them.
    fn errors(&self, errors: &[&Diagnostic]) -> String {
        let mut out = String::new();
        for d in errors {
            if (d.span.start as usize) < self.original.len() {
                out.push_str(&d.render(&self.source));
                out.push('\n');
                continue;
            }
            // In a doc example: point at the comment, not at the generated test.
            let (line, col) = self.place(d.span.start);
            let code = self.source.line_text(self.source.line_col(d.span.start).0);
            out.push_str(&format!(
                "error[{}]: {}\n  --> {}:{line}:{col} (in a doc example)\n   | {}\n\n",
                d.code,
                d.message,
                self.path,
                code.trim_end()
            ));
        }
        out
    }
}

/// A frame of a panic, `Name (file:line:col)`, with its place put where the file has it:
/// `moved` is given the file and the place, and gives the place back.
fn frame(text: &str, moved: &dyn Fn(&str, usize, usize) -> (usize, usize)) -> String {
    let placed = text.strip_suffix(')').and_then(|t| t.rsplit_once(" ("));
    let Some((name, at)) = placed else {
        return text.to_string();
    };
    let mut parts = at.rsplitn(3, ':');
    let col = parts.next().and_then(|c| c.parse::<usize>().ok());
    let line = parts.next().and_then(|l| l.parse::<usize>().ok());
    match (parts.next(), line, col) {
        (Some(file), Some(line), Some(col)) => {
            let (line, col) = moved(file, line, col);
            format!("{name} ({file}:{line}:{col})")
        }
        _ => text.to_string(),
    }
}

/// What the runner wrote, a row of fields for each test that finished, and how Node ended.
struct Finished {
    rows: Vec<Vec<String>>,
    ran: Ran,
}

/// Runs `tests` of the module `wasm`, in order, each on a fresh copy of the program.
fn run_built(
    node: &str,
    limit: Option<Duration>,
    wasm: &[u8],
    tests: &[TestInfo],
    granted: &[String],
) -> Result<Finished, String> {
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
    // For each test: the function that makes its file's `let`s (or nothing), and the test.
    let exports: Vec<String> = tests
        .iter()
        .map(|t| {
            let setup = t.setup.as_deref().map_or("null".to_string(), json_str);
            // What it allows itself that this run doesn't grant: then it isn't run.
            let missing: Vec<String> = t
                .allows
                .iter()
                .filter(|c| !granted.iter().any(|g| crate::covers(g, c)))
                .cloned()
                .collect();
            let needs = if missing.is_empty() {
                "null".to_string()
            } else {
                json_str(&missing.join(","))
            };
            format!("[{setup}, {}, {needs}]", json_str(&t.export))
        })
        .collect();
    let all: Vec<String> = codegen::declared_uses(wasm)
        .iter()
        .map(|c| json_str(c))
        .collect();
    let runner = RUNNER
        .replace("__TESTS__", &format!("[{}]", exports.join(", ")))
        .replace("__GRANT__", &format!("[{}]", all.join(", ")));
    let written = std::fs::write(dir.join("p.wasm"), wasm)
        .and_then(|()| std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")))
        .and_then(|()| std::fs::write(dir.join("run.mjs"), runner));
    // The runner prints nothing itself; what Node says when it dies is kept for the report.
    let ran = written
        .map_err(fail)
        .and_then(|()| run_node(node, &dir, limit));
    let results = std::fs::read_to_string(dir.join("results.txt")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    let rows = results
        .lines()
        .map(|record| record.split('\t').map(decode).collect())
        .collect();
    Ok(Finished { rows, ran: ran? })
}

impl Finished {
    /// The result of test `i` of the run, a test named `name` on `line`. `place` turns the
    /// offset an `Assert` failed at into the file it is in (if not the test's own) and
    /// its line and column; `moved` is as `frame` takes it.
    fn result(
        &self,
        i: usize,
        name: &str,
        line: usize,
        limit: Option<Duration>,
        place: &dyn Fn(u32) -> (Option<String>, (usize, usize)),
        moved: &dyn Fn(&str, usize, usize) -> (usize, usize),
    ) -> TestResult {
        let mut result = TestResult {
            name: name.to_string(),
            line,
            ok: false,
            message: String::new(),
            at: None,
            at_file: None,
            left: String::new(),
            right: String::new(),
            frames: Vec::new(),
            ms: "0".into(),
            output: String::new(),
            not_run: None,
        };
        let ran = &self.ran;
        match self.rows.get(i) {
            Some(f) => {
                let get = |i: usize| f.get(i).cloned().unwrap_or_default();
                result.ok = get(0) == "ok";
                result.message = get(1);
                if get(0) == "skip" {
                    result.not_run = Some(get(1));
                    result.message = String::new();
                }
                if let Ok(offset) = get(2).parse::<u32>() {
                    let (file, at) = place(offset);
                    result.at = Some(at);
                    result.at_file = file;
                }
                result.left = get(3);
                result.right = get(4);
                result.frames = get(5)
                    .lines()
                    .filter(|s| !s.is_empty())
                    .map(|f| frame(f, moved))
                    .collect();
                result.ms = get(6);
                result.output = get(7);
            }
            // The runner died in this test (out of memory, most likely) or before
            // reaching it.
            None if i == self.rows.len() && ran.timed_out => {
                let limit = limit.map_or(0.0, |l| l.as_secs_f64());
                result.message = format!("this test was stopped: the file's tests ran for {limit} seconds without finishing");
            }
            None if ran.timed_out => {
                result.message = "not run: an earlier test ran out of time".into();
            }
            None if i == self.rows.len() => {
                let why = ran
                    .stderr
                    .lines()
                    .find(|l| l.contains("FATAL ERROR") || l.contains("Error"))
                    .map_or(String::new(), |l| format!(": {}", l.trim()));
                result.message = format!("this test stopped the runner ({}){why}", ran.status);
            }
            None => result.message = "not run: an earlier test stopped the runner".into(),
        }
        result
    }
}

/// The gaps a later phase closes, in a few words each.
fn gaps(errors: &[&Diagnostic]) -> String {
    let mut what: Vec<String> = Vec::new();
    for d in errors {
        let gap = d
            .message
            .replace(" can't be compiled to WebAssembly yet", "");
        if !what.contains(&gap) {
            what.push(gap);
        }
    }
    what.join("; ")
}

fn run_file(
    path: &str,
    node: &str,
    limit: Option<Duration>,
    doc_tests: bool,
    granted: &[String],
) -> Result<Option<FileResult>, String> {
    let file = match Tested::read(path, doc_tests) {
        Ok(f) => f,
        Err(why) => return Ok(Some(FileResult::Broken(why))),
    };
    let mut db = Database::new();
    db.set_file(path, &file.source.text);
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
                return Ok(Some(FileResult::Skipped(gaps(&errors))));
            }
            return Ok(Some(FileResult::Broken(file.errors(&errors))));
        }
    };
    if tests.is_empty() {
        return Ok(None);
    }
    let finished = run_built(node, limit, &wasm, &tests, granted)?;
    let place = |offset: u32| (None, file.place(offset));
    let moved = |_: &str, line: usize, col: usize| file.moved(line, col);
    let out = tests
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let line = file.test_line(&t.name, t.offset);
            finished.result(i, &t.name, line, limit, &place, &moved)
        })
        .collect();
    Ok(Some(FileResult::Ran(out)))
}

/// Tests files of one project (decision 0039). The project is built once, as one program
/// with its test files in it, and the tests of the files in `wanted` (each as it was
/// named, and as the project knows it) are run. What comes back is a result for each
/// file that has one, under the name it was given; a file that wasn't named is there
/// only if it is why nothing could run.
fn run_project(
    found: &crate::project::Found,
    wanted: &[(String, String)],
    node: &str,
    limit: Option<Duration>,
    doc_tests: bool,
    granted: &[String],
) -> Result<Vec<(String, FileResult)>, String> {
    // The project's own list (`[test] grant` in `cairn.toml`) adds to the flags.
    let mut all = granted.to_vec();
    all.extend(found.test_grant.iter().cloned());
    let granted = &all[..];
    let members = &found.layout.members;
    let named = |member: &str| -> String {
        wanted
            .iter()
            .find(|(_, m)| m == member)
            .map_or(member.to_string(), |(as_named, _)| as_named.clone())
    };
    // Only the files being tested have their doc examples added: an example that doesn't
    // build in another file is that file's to report, when it is tested.
    let mut files = Vec::new();
    let mut out = Vec::new();
    for m in members {
        let is_wanted = wanted.iter().any(|(_, member)| *member == m.path);
        match Tested::read(&m.path, doc_tests && is_wanted) {
            Ok(f) => files.push(f),
            Err(why) => out.push((named(&m.path), FileResult::Broken(why))),
        }
    }
    if !out.is_empty() {
        return Ok(out);
    }
    let mut db = Database::new();
    for f in &files {
        db.set_file(&f.path, &f.source.text);
    }
    db.set_project(found.layout.clone());
    let is_wanted = |i: usize| wanted.iter().any(|(_, member)| *member == members[i].path);
    let (wasm, tests) = match db.build_project(true) {
        Ok(built) => built,
        Err(broken) => {
            let all: Vec<&Diagnostic> = broken
                .iter()
                .flat_map(|(_, diags)| diags.iter().filter(|d| d.is_error()))
                .collect();
            // As for one file: a project that only uses something a later phase compiles
            // has its tests skipped. All of them, since it is built as one program.
            if all.iter().all(|d| codegen::later_phase_gap(d)) {
                // Which file each gap is in: it may not be the one whose tests are skipped.
                let what: Vec<String> = broken
                    .iter()
                    .map(|(path, diags)| {
                        let errors: Vec<&Diagnostic> =
                            diags.iter().filter(|d| d.is_error()).collect();
                        format!("{} (in {path})", gaps(&errors))
                    })
                    .collect();
                let what = what.join("; ");
                for (i, m) in members.iter().enumerate() {
                    if is_wanted(i) && db.outline(&m.path).contains("test \"") {
                        out.push((named(&m.path), FileResult::Skipped(what.clone())));
                    }
                }
                return Ok(out);
            }
            for (path, diags) in &broken {
                let errors: Vec<&Diagnostic> = diags.iter().filter(|d| d.is_error()).collect();
                let said = match files.iter().find(|f| f.path == *path) {
                    Some(f) => f.errors(&errors),
                    // The compiler's own fault, about no file.
                    None => errors
                        .iter()
                        .map(|d| format!("error[{}]: {}\n", d.code, d.message))
                        .collect(),
                };
                let name = if path.is_empty() {
                    found.name.clone()
                } else {
                    named(path)
                };
                out.push((name, FileResult::Broken(said)));
            }
            return Ok(out);
        }
    };
    // A test's place says which file it is in.
    let file_of = |offset: u32| cairn_compiler::diag::Span::at(offset).file();
    let local = |offset: u32| cairn_compiler::diag::Span::at(offset).local().start;
    let tests: Vec<TestInfo> = tests
        .into_iter()
        .filter(|t| is_wanted(file_of(t.offset)))
        .collect();
    if tests.is_empty() {
        return Ok(out);
    }
    let finished = run_built(node, limit, &wasm, &tests, granted)?;
    // A frame names its file as the project knows it, once a project's module says where
    // its instructions came from; until then a frame has no place to move.
    let moved = |file: &str, line: usize, col: usize| match files.iter().find(|f| f.path == file) {
        Some(f) => f.moved(line, col),
        None => (line, col),
    };
    let mut by_file: Vec<(usize, Vec<TestResult>)> = Vec::new();
    for (i, t) in tests.iter().enumerate() {
        let n = file_of(t.offset);
        let file = &files[n];
        // An `Assert` can fail in a function of another file than the test's.
        let place = |offset: u32| {
            let at = file_of(offset);
            let other = files.get(at).filter(|_| at != n);
            (
                other.map(|f| named(&f.path)),
                other.unwrap_or(file).place(local(offset)),
            )
        };
        let line = file.test_line(&t.name, local(t.offset));
        let result = finished.result(i, &t.name, line, limit, &place, &moved);
        match by_file.last_mut() {
            Some((last, list)) if *last == n => list.push(result),
            _ => by_file.push((n, vec![result])),
        }
    }
    for (n, results) in by_file {
        out.push((named(&members[n].path), FileResult::Ran(results)));
    }
    Ok(out)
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

/// `Net,Fs` as a list.
fn names(list: &str) -> Vec<String> {
    list.split(',')
        .filter(|c| !c.is_empty())
        .map(String::from)
        .collect()
}

/// The tests that weren't run for want of a grant: how many, and every capability one of
/// them asks for.
fn not_run(files: &[(String, FileResult)]) -> (usize, Vec<String>) {
    let mut count = 0;
    let mut caps: Vec<String> = Vec::new();
    for (_, result) in files {
        let FileResult::Ran(tests) = result else {
            continue;
        };
        for needs in tests.iter().filter_map(|t| t.not_run.as_ref()) {
            count += 1;
            for c in names(needs) {
                if !caps.contains(&c) {
                    caps.push(c);
                }
            }
        }
    }
    (count, caps)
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
                    if let Some(needs) = &t.not_run {
                        out.push_str(&format!(
                            "  skip  {name}: allows itself {}, which this run doesn't grant\n",
                            crate::listed(&names(needs))
                        ));
                        continue;
                    }
                    if t.ok {
                        passed += 1;
                        out.push_str(&format!("  ok    {name} ({} ms)\n", t.ms));
                        continue;
                    }
                    failed += 1;
                    out.push_str(&format!("  FAIL  {name}\n"));
                    let place = match t.at {
                        Some((line, col)) => {
                            let file = t.at_file.as_deref().unwrap_or(path);
                            format!(" at {file}:{line}:{col}")
                        }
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
                    if let Some(needs) = &t.not_run {
                        let caps: Vec<String> = names(needs).iter().map(|c| json_str(c)).collect();
                        tests_json.push(format!(
                            "{{\"name\":{},\"line\":{},\"status\":\"not_run\",\"needs\":[{}]}}",
                            json_str(&t.name),
                            t.line,
                            caps.join(",")
                        ));
                        continue;
                    }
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
                            let file = match &t.at_file {
                                Some(f) => format!("\"file\":{},", json_str(f)),
                                None => String::new(),
                            };
                            fields.push(format!(
                                "\"at\":{{{file}\"line\":{line},\"column\":{col}}},\"left\":{},\"right\":{}",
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
            "{{\"passed\":{passed},\"failed\":{failed},\"broken\":{broken},\"not_run\":{},\"files\":[{}]}}\n",
            not_run(files).0,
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
    let mut granted: Vec<String> = Vec::new();
    let mut paths = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            // What this run grants the tests that allow themselves a capability (decision
            // 0063). Every test has its four stand-ins whatever this says.
            "--grant" => {
                i += 1;
                match args.get(i).map(|list| crate::project::capabilities(list)) {
                    Some(Ok(list)) => granted.extend(list),
                    Some(Err(why)) => return Outcome::fail(format!("error: `--grant`: {why}")),
                    None => {
                        return Outcome::fail(
                            "error: `--grant` needs a capability, like `--grant Net`".into(),
                        )
                    }
                }
            }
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
                    "error: unknown option `{flag}`. Usage: cairn test [--format text|json] [--timeout <seconds>] [--no-doc-tests] [--grant <capability>]... [file.crn or folder]..."
                ))
            }
            path => paths.push(path.to_string()),
        }
        i += 1;
    }
    if paths.is_empty() {
        // Inside a project, the whole project, as `check` and `fmt` take it; elsewhere,
        // this folder.
        let root = crate::project::root_above(std::path::Path::new("."));
        let cwd = std::env::current_dir().and_then(std::fs::canonicalize);
        paths.push(match (root, cwd) {
            (Some(root), Ok(cwd)) => {
                let shown = crate::project::relative(&cwd, &root);
                if shown.is_empty() {
                    ".".into()
                } else {
                    shown
                }
            }
            _ => ".".into(),
        });
    }
    let files = match collect(&paths) {
        Ok(f) => f,
        Err(e) => return Outcome::fail(e),
    };
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    if let Some(problem) = node_problem(&node) {
        return Outcome::fail(problem.replace("`cairn run`", "`cairn test`"));
    }
    // A project's files are tested together: it is built once, as one program. Which
    // project each file belongs to, if any, and the path that project knows it by.
    let mut projects: Vec<(PathBuf, Result<crate::project::Found, String>)> = Vec::new();
    let mut member_of: Vec<Option<(usize, String)>> = Vec::new();
    for f in &files {
        let Some((root, member)) = crate::project::root_of(Path::new(f)) else {
            member_of.push(None);
            continue;
        };
        let n = match projects.iter().position(|(r, _)| *r == root) {
            Some(n) => n,
            None => {
                let found = crate::project::load(&root);
                projects.push((root, found));
                projects.len() - 1
            }
        };
        let known = match &projects[n].1 {
            Ok(found) => found.layout.index(&member).is_some(),
            Err(_) => true,
        };
        member_of.push(known.then_some((n, member)));
    }
    let mut results = Vec::new();
    let mut ran: Vec<bool> = vec![false; projects.len()];
    for (f, member) in files.iter().zip(&member_of) {
        let Some((n, _)) = member else {
            match run_file(f, &node, limit, doc_tests, &granted) {
                Ok(Some(r)) => results.push((f.clone(), r)),
                Ok(None) => {}
                Err(e) => return Outcome::fail(e),
            }
            continue;
        };
        // The whole project's results go where its first file was named.
        if std::mem::replace(&mut ran[*n], true) {
            continue;
        }
        let found = match &projects[*n].1 {
            Ok(found) => found,
            Err(why) => {
                results.push((f.clone(), FileResult::Broken(format!("error: {why}\n"))));
                continue;
            }
        };
        let wanted: Vec<(String, String)> = files
            .iter()
            .zip(&member_of)
            .filter_map(|(f, m)| match m {
                Some((p, member)) if p == n => Some((f.clone(), member.clone())),
                _ => None,
            })
            .collect();
        match run_project(found, &wanted, &node, limit, doc_tests, &granted) {
            Ok(r) => results.extend(r),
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
        let (left_out, caps) = not_run(&results);
        if left_out > 0 {
            extra.push_str(&format!(
                " {} not run: {} {}, which this run doesn't grant (`cairn test --grant {}`).",
                count(left_out, "test"),
                if left_out == 1 {
                    "it allows itself"
                } else {
                    "they allow themselves"
                },
                crate::listed(&caps),
                caps.join(",")
            ));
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
