//! `cairn test`'s work that needs neither files nor processes (decision 0024): the runner
//! a module of tests runs under, what it writes read back, and the report. The native
//! command reads the files and starts Node; the compiler built for npm is handed the files
//! by its JavaScript, which starts Node itself, and both say the same thing.
//!
//! Each file is built with its tests as exported functions. A small JavaScript runner
//! gives every test a fresh instance of the module, runs the top-level `let`s and then
//! the test, and writes what happened to a file read back here.

use crate::codegen::{self, TestInfo};
use crate::db::Database;
use crate::diag::{json_str, Diagnostic, SourceFile};
use crate::evals::{self, EvalResult};
use crate::project::Layout;
use crate::recordings::{self, Asking, Asks};
use crate::services::Model;
use std::time::Duration;

/// Gives a file's text, by its path, or what to say when it can't be read.
pub type Read<'a> = dyn Fn(&str) -> Result<String, String> + 'a;

/// Runs a module of tests under the runner, with what is granted, what answers a model's
/// questions and the project's database, and gives back what the runner wrote and how it
/// ended.
pub type Run<'a> = dyn FnMut(
        &[u8],
        &[TestInfo],
        &[String],
        &Asks,
        Option<&crate::migrations::Database>,
    ) -> Result<Finished, String>
    + 'a;

/// A project as its tests need it: its name, its files, what its manifest grants tests, its
/// folder from where the command runs, its models, and what its secrets are called.
pub struct Project<'a> {
    pub name: &'a str,
    pub layout: &'a Layout,
    pub test_grant: &'a [String],
    pub root: String,
    pub models: &'a [Model],
    pub secrets: &'a [(String, String)],
    /// What `[run]` grants a run of the program: where `cairn test --record` may send a request
    /// (decision 0152), and no test may otherwise.
    pub run_grant: &'a [String],
}

/// Whether a grant covers a capability: `Db` covers `Db.Read`.
pub fn covers(granted: &str, capability: &str) -> bool {
    // The compiler's own rule, so a grant means what a `uses` clause does (chapter 3).
    // `Net(api.example.com)` and `Env(PORT)` give their capability, for what they name
    // (decision 0100); which that is, the loader holds each call to.
    let granted = granted.split_once('(').map_or(granted, |(name, _)| name);
    crate::check::ty::covers(granted, capability)
}

/// What a refusal for want of `Env` adds (decision 0100).
pub const ENV_HELP: &str = "help: NAME is a setting the program reads. A secret is listed instead, with where it may go: `--secret STRIPE_KEY=api.stripe.com`, or in `cairn.toml`:\n      [run.secrets]\n      STRIPE_KEY = \"api.stripe.com\"\n";

/// What granting `Agent` allows, said where the command is told how to (decision 0125).
pub const AGENT_HELP: &str = "help: `Agent` lets a model pick which of the program's tools run. What each of them may use is granted by name, as it is for the rest of the program\n";
/// What granting `Reveal` gives away, said where the command is told how to (decision 0102).
pub const REVEAL_HELP: &str = "help: `Reveal` lets the program read every key this run gives it, and print or send what it read. To send a key it needs no `Reveal`: `auth: Auth.Bearer(key)`\n";

/// What granting `EveryOwner` allows (decision 0129).
pub const EVERY_OWNER_HELP: &str = "help: `EveryOwner` lets the program reach rows of a table with an owner without saying whose. `cairn why EveryOwner` lists where it does\n";

/// What granting `Llm` gives, and how to give less (decision 0114).
pub const LLM_HELP: &str =
    "help: `Llm` is every model this run names, and `Llm(fast)` only that one\n";

/// What a refusal for want of `Fs` adds (decision 0132).
pub const FS_HELP: &str = "help: FOLDER is where the files are, from the project's folder or, for a program that is one file, from this one. `Fs.Read(./data)` lets the program read what is in it, and `Fs(./data)` change it too\n";

/// A capability as a grant writes it: `Env` by the name of a setting (decision 0100), and
/// `Fs` by folder (decision 0132).
pub fn grant_of(capability: &str) -> String {
    match capability {
        "Env" => "Env(NAME)".into(),
        "Fs" | "Fs.Read" | "Fs.Write" => format!("{capability}(FOLDER)"),
        c => c.into(),
    }
}

/// Capabilities as a command to type grants them, in quotes where the shell needs them.
pub fn as_granted(capabilities: &[String]) -> String {
    let named: Vec<String> = capabilities.iter().map(|c| grant_of(c)).collect();
    let list = named.join(",");
    if list.contains('(') {
        format!("\"{list}\"")
    } else {
        list
    }
}

/// What to add after `node name.mjs` to run a built module: what it uses is granted to the
/// loader as it is to `cairn run`, and a module it binds is handed over. Empty for one that
/// needs neither.
pub fn run_arguments(wasm: &[u8]) -> String {
    let uses = codegen::declared_uses(wasm);
    let mut out = String::new();
    if !uses.is_empty() {
        out.push_str(&format!(" --grant {}", as_granted(&uses)));
    }
    for m in codegen::extern_modules(wasm) {
        out.push_str(&format!(" --module {m}=<its file>"));
    }
    out
}

/// The same, knowing what each capability the project declared is a narrower one of
/// (decision 0093), as a module's `cairn.parents` says: `Tool` covers `Tracker.Search`.
pub fn covers_with(parents: &crate::check::ty::Declared, granted: &str, capability: &str) -> bool {
    covers(granted, capability)
        || parents
            .parent(capability)
            .is_some_and(|p| covers(granted, p))
}

/// Whether a run's grants cover a capability between them: one of them does, or one gives
/// `Fs.Read` and another `Fs.Write`, a folder to each, which are what `Fs` is.
pub fn granted_with(
    parents: &crate::check::ty::Declared,
    granted: &[String],
    capability: &str,
) -> bool {
    let one = |c: &str| granted.iter().any(|g| covers_with(parents, g, c));
    one(capability)
        || ((capability == "Fs" || parents.parent(capability) == Some("Fs"))
            && one("Fs.Read")
            && one("Fs.Write"))
}

pub(crate) fn count(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}

/// `` `Net` ``, `` `Net` and `Clock` ``: names as a sentence lists them.
pub(crate) fn listed(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    match quoted.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// What one step of a run tests: a file that is no project's, by its place among the files
/// named, or a project, with the files of it that were named (each as named, and as the
/// project knows it).
pub enum Unit {
    File(usize),
    Project(usize, Vec<(String, String)>),
}

/// The steps a run over `files` takes, in order. A file of a project is in `member_of`:
/// which project and the path that project knows it by. A project's files are tested
/// together, built once as one program, where its first file was named.
pub fn units(files: &[String], member_of: &[Option<(usize, String)>]) -> Vec<Unit> {
    let mut out = Vec::new();
    let mut seen: Vec<usize> = Vec::new();
    for (i, member) in member_of.iter().enumerate() {
        match member {
            None => out.push(Unit::File(i)),
            Some((n, _)) if !seen.contains(n) => {
                seen.push(*n);
                let wanted = files
                    .iter()
                    .zip(member_of)
                    .filter_map(|(f, m)| match m {
                        Some((p, member)) if p == n => Some((f.clone(), member.clone())),
                        _ => None,
                    })
                    .collect();
                out.push(Unit::Project(*n, wanted));
            }
            Some(_) => {}
        }
    }
    out
}

/// One step: what it found, under the names the files were given. `run` is called once
/// at most.
#[allow(clippy::too_many_arguments)]
pub fn test_unit(
    unit: &Unit,
    files: &[String],
    projects: &[Result<Project, String>],
    read: &Read,
    limit: Option<Duration>,
    doc_tests: bool,
    granted: &[String],
    asking: &Asking,
    run: &mut Run,
) -> Result<Vec<(String, FileResult)>, String> {
    match unit {
        Unit::File(i) => test_file(&files[*i], read, limit, doc_tests, granted, asking, run),
        Unit::Project(n, wanted) => match &projects[*n] {
            Ok(project) => test_project(
                project, wanted, read, limit, doc_tests, granted, asking, run,
            ),
            Err(why) => Ok(vec![(
                wanted[0].0.clone(),
                FileResult::Broken(format!("error: {why}\n")),
            )]),
        },
    }
}

/// What is wrong with a grant typed for these tests: a name that is no capability, the
/// language's or one that any of the files or their projects declares (decision 0143).
pub fn unplaced(
    granted: &[String],
    files: &[String],
    projects: &[Result<Project, String>],
    read: &Read,
) -> Option<String> {
    let mut declared = crate::check::ty::Declared::default();
    // Every grant is the language's, but for a few: then no file is read for it.
    crate::manifest::unplaced(granted, &declared)?;
    let members = projects.iter().flatten().flat_map(|p| &p.layout.members);
    for path in files.iter().chain(members.map(|m| &m.path)) {
        let Ok(text) = read(path) else { continue };
        if text.contains("capability") {
            let file = crate::syntax::parse_file(&text).0;
            for one in crate::check::symbols::capabilities(&file, None, &mut Vec::new()).0 {
                if !declared.0.contains(&one) {
                    declared.0.push(one);
                }
            }
        }
    }
    crate::manifest::unplaced(granted, &declared)
}

/// Tests every file named, in order (decision 0024): each step of `units`.
#[allow(clippy::too_many_arguments)]
pub fn test_all(
    files: &[String],
    member_of: &[Option<(usize, String)>],
    projects: &[Result<Project, String>],
    read: &Read,
    limit: Option<Duration>,
    doc_tests: bool,
    granted: &[String],
    asking: &Asking,
    run: &mut Run,
) -> Result<Vec<(String, FileResult)>, String> {
    let mut results = Vec::new();
    for unit in units(files, member_of) {
        let asking = asking.after(&results);
        results.extend(test_unit(
            &unit, files, projects, read, limit, doc_tests, granted, &asking, run,
        )?);
    }
    Ok(results)
}

/// The runner for `tests` of the module `wasm`, under what `granted` grants: each test's
/// setup and export, what it allows itself that isn't granted, and its recording, written in.
///
/// Each test of a project with a database gets one of its own, in memory, with the project's
/// migrations applied and nothing in it (decision 0113).
pub fn runner(
    wasm: &[u8],
    tests: &[TestInfo],
    granted: &[String],
    asks: &Asks,
    database: Option<&crate::migrations::Database>,
) -> String {
    let parents = codegen::declared_parents(wasm);
    // For each test: the function that makes its file's `let`s (or nothing), and the test.
    let exports: Vec<String> = tests
        .iter()
        .map(|t| {
            let setup = t.setup.as_deref().map_or("null".to_string(), json_str);
            // What it allows itself that this run doesn't grant: then it isn't run.
            let missing: Vec<String> = t
                .allows
                .iter()
                .filter(|c| !granted_with(&parents, granted, c))
                .cloned()
                .collect();
            let needs = if missing.is_empty() {
                "null".to_string()
            } else {
                json_str(&missing.join(","))
            };
            let replay = t.replay.as_deref().map_or("null".to_string(), json_str);
            let eval = t
                .eval
                .map_or("null".into(), |e| format!("{{ runs: {} }}", e.runs));
            format!(
                "[{setup}, {}, {needs}, {replay}, {}, {eval}, {}, {}]",
                json_str(&t.export),
                json_str(&t.name),
                t.hostile.map_or("null".into(), |n| n.to_string()),
                recordings::has_requests(t)
            )
        })
        .collect();
    // The module declares what all its tests allow themselves. It is given what this run
    // grants of that and never more, though a test that needs more isn't run: the file's own
    // statements run before every other test, and would have it too. What isn't granted stops
    // whoever calls it (the loader's `late`). `Net` and `Env` are granted for what they name
    // (decision 0100), and with none named, for a name that leads nowhere.
    let named = |c: &str| c == "Net" || c == "Env";
    let mut all: Vec<String> = Vec::new();
    for c in codegen::declared_uses(wasm) {
        if !named(&c) {
            if granted_with(&parents, granted, &c) {
                all.push(json_str(&c));
            }
            continue;
        }
        let given: Vec<String> = granted
            .iter()
            .filter(|g| g.split('(').next() == Some(c.as_str()))
            .map(|g| json_str(g))
            .collect();
        if given.is_empty() {
            all.push(json_str(if c == "Net" {
                "Net(not-granted.invalid)"
            } else {
                "Env(NOT_GRANTED)"
            }));
        }
        all.extend(given);
    }
    // Every test may reach a question to a model, and it is answered from the test's
    // recording, or the loader says that it has none (decision 0115). An agent there runs the
    // tools the test was granted what they use for.
    if !all.iter().any(|c| c == "\"Llm\"") {
        all.push(json_str("Llm"));
    }
    all.push(json_str("Agent"));
    all.push(json_str("EveryOwner"));
    // A folder of the test's own, with what the project keeps in `tests/files` in it.
    all.push(json_str("Fs"));
    if database.is_some() && !all.iter().any(|c| c == "\"Db\"") {
        all.push(json_str("Db"));
    }
    let (mut recordings, told) = recordings::in_runner(tests, asks);
    let mut ways = "null".to_string();
    if tests.iter().any(|t| t.eval.is_some()) {
        recordings.push_str(include_str!("evals.mjs"));
        ways = format!("evals({})", asks.place());
    }
    // A test that reaches a service may be shown what a run left there (Phase 6's security
    // audit, 6-1).
    let memory = database.map_or("undefined".into(), |d| d.for_tests());
    let mut taken = "null".to_string();
    if tests.iter().any(|t| t.hostile.is_some()) {
        recordings.push_str(include_str!("hostile.mjs"));
        taken = format!("hostile({{ ...{}, memory: {memory} }})", asks.js());
    }
    let hides: Vec<String> = asks
        .keys()
        .map(|k| format!("{{ key: {} }}", json_str(k)))
        .collect();
    let given = format!(
        "{{ tests: [{}], grant: [{}], hides: [{}], memory: {memory}, files: {}, answers: {told}, ways: {ways}, taken: {taken} }}",
        exports.join(", "),
        all.join(", "),
        hides.join(", "),
        json_str(match asks.root.as_str() {
            "" => ".",
            root => root,
        }),
    );
    let [head, middle, tail] = runner_parts();
    [head, &recordings, middle, &given, tail].concat()
}

/// The runner around its two places. They are found in the runner's own text and nowhere
/// else: what goes in is the project's, and a place looked for in that too would be found in
/// a migration's comment or a grant that says its name, with what goes there put inside a
/// string of JavaScript, whose quotes would end it (the AI library's review).
fn runner_parts() -> [&'static str; 3] {
    let (head, rest) = RUNNER.split_once("__RECORDINGS__\n").expect("its place");
    let (middle, tail) = rest.split_once("__GIVEN__").expect("its place");
    [head, middle, tail]
}

/// What the runner wrote to `results.txt`, a row of fields for each test that finished.
pub fn rows(results: &str) -> Vec<Vec<String>> {
    results
        .lines()
        .map(|record| record.split('\t').map(decode).collect())
        .collect()
}

/// What is said of the packages in `left`, whose folders `command` found files in and left
/// alone: a package's tests run with what its own `cairn.toml` grants them (decision 0146).
pub fn left_alone(left: &[String], command: &str) -> String {
    let named: Vec<String> = left.iter().map(|p| format!("`{command} {p}`")).collect();
    match named.as_slice() {
        [] => String::new(),
        [one] => format!(
            "Not run: what is in {}. It is a package that this uses, and its tests run with what its own `cairn.toml` allows them. To run them: {one}\n",
            left[0]
        ),
        all => format!(
            "Not run: what is in {}. They are packages that this uses, and their tests run with what their own `cairn.toml` allows them. To run them: {}\n",
            left.join(", "),
            all.join(", ")
        ),
    }
}

/// The report of a run over `files` files, as text or as JSON, and whether it passed: no
/// test failed, and every file built. A file whose tests can't be built yet hasn't passed
/// either: with one in it, a run that said so ended with 0, and a CI that runs only the
/// tests stayed green over an evaluation nobody had run (the readiness score of 26 December
/// 2026).
pub fn report(results: &[(String, FileResult)], files: usize, json: bool) -> (String, bool) {
    let (mut out, passed, failed, broken) = if json {
        json_report(results)
    } else {
        text_report(results)
    };
    let unused = unused_lines(results);
    if json && !unused.is_empty() {
        let list: Vec<String> = unused
            .iter()
            .map(|(file, lines)| {
                let lines: Vec<String> = lines.iter().map(|n| n.to_string()).collect();
                format!(
                    "{{\"file\":{},\"lines\":[{}]}}",
                    json_str(file),
                    lines.join(",")
                )
            })
            .collect();
        out.truncate(out.trim_end().len() - 1);
        out.push_str(&format!(",\"unusedRecordings\":[{}]}}\n", list.join(",")));
    }
    let evals: usize = results
        .iter()
        .map(|(_, r)| match r {
            FileResult::Evals(n) => *n,
            _ => 0,
        })
        .sum();
    if json && evals > 0 {
        out.truncate(out.trim_end().len() - 1);
        out.push_str(&format!(",\"evalsNotRun\":{evals}}}\n"));
    }
    if !json {
        for (file, lines) in &unused {
            let list: Vec<String> = lines.iter().map(|n| n.to_string()).collect();
            out.push_str(&format!(
                "note: no test asks for {} {} of {file}\n",
                if lines.len() == 1 { "line" } else { "lines" },
                list.join(", ")
            ));
        }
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
        if evals > 0 {
            extra.push_str(&format!(
                " {} not run (`cairn eval` runs {}).",
                count(evals, "eval"),
                if evals == 1 { "it" } else { "them" }
            ));
        }
        let (left_out, caps) = not_run(results);
        if left_out > 0 {
            extra.push_str(&format!(
                " {} not run: {} {}, which this run doesn't grant (`cairn test --grant {}`).",
                count(left_out, "test"),
                if left_out == 1 {
                    "it allows itself"
                } else {
                    "they allow themselves"
                },
                listed(&caps),
                as_granted(&caps)
            ));
        }
        out.push_str(&match (total, failed) {
            (0, _) => format!("No tests ran in {}.{extra}\n", count(files, "file")),
            (_, 0) => format!("{}: all passed.{extra}\n", count(total, "test")),
            _ => format!(
                "{}: {passed} passed, {failed} failed.{extra}\n",
                count(total, "test")
            ),
        });
    }
    let skipped = results
        .iter()
        .any(|(_, r)| matches!(r, FileResult::Skipped(_)));
    (out, failed == 0 && broken == 0 && !skipped)
}

/// The runner. `__GIVEN__` becomes what it is told, and `__RECORDINGS__` `recordings.mjs`
/// where a test needs it (`runner_parts`). `tests` is the tests to run, in order: for each,
/// the export that makes its file's top-level `let`s (or `null`) and the export that is the
/// test. It writes one line per finished test to `results.txt`: fields separated by tabs,
/// each percent-encoded, so nothing a test prints or panics with can be taken for a
/// separator.
///
/// The tests run on a second thread. The first only watches: a test that loops for ever
/// keeps its own thread busy, and something has to notice when whoever started the
/// runner has gone (its standard input closes), stop, and clear the folder up.
pub const RUNNER: &str = r#"import { instantiate, asPanic, cairnFrames } from "./p.mjs";
import { appendFileSync, writeFileSync, rmSync } from "node:fs";
import { Worker, isMainThread } from "node:worker_threads";
__RECORDINGS__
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
    // One that is asking SQLite, a migration above all, can't be stopped until it has its
    // answer, and neither can a process that waits for it.
    const stopped = await Promise.race([worker.terminate().then(() => true, () => true), new Promise((late) => setTimeout(late, 1000, false))]);
    try { rmSync(new URL("./", import.meta.url), { recursive: true, force: true, maxRetries: 5, retryDelay: 20 }); } catch {}
    if (!stopped) process.kill(process.pid, "SIGKILL");
    process.exit(3);
  };
  process.stdin.on("end", gone).on("close", gone).on("error", gone);
  // Ctrl-C is sent to this process as well as to the command.
  process.on("SIGINT", gone).on("SIGTERM", gone);
  process.stdin.resume();
} else {
// `memory` is the migrations of the project's database, `files` its folder, and `answers` what answers a model's
// questions, where a test names a recording (decision 0115).
// `ways` runs them instead where they are evals (decision 0134), and `taken` those whose model
// was taken over.
const { tests, grant, hides, memory, files, answers, ways, taken } = __GIVEN__;
const file = new URL("./results.txt", import.meta.url);
writeFileSync(file, "");
Error.stackTraceLimit = 200;
const wrote = (row) => appendFileSync(file, row.map((f) => encodeURIComponent(f)).join("\t") + "\n");
// One test's row. `asking` answers its questions, from its recording or for one.
// What a run of the program is granted. A test whose requests are answered from a recording
// (decision 0152) has the network that goes with it, and the project's secrets.
const given = (asking) => (asking?.reach ? { ...asking.reach, grant: [...grant.filter((g) => !/^Net\b/.test(g)), ...asking.reach.grant, "Env(NOT_GRANTED)"] } : { grant });
const runOne = async ([setup, name], asking, evalHooks) => {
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
      // A panic's record says what the failure below says already.
      if (r.level === "FATAL") return;
      const err = r.error ? `  ${r.error.kind}: ${r.error.message}` : "";
      printed += `${r.level.padEnd(5)} ${r.message}${err}`.replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029]/g, (c) => `\\u{${c.charCodeAt(0).toString(16)}}`) + "\n";
    };
    // A virtual clock and a seeded generator (decision 0077): a test of a 30-second timeout
    // runs at once, and gets the same times and numbers on every run.
    const { exports, call } = await instantiate({ output, buffers, log, clock: "virtual", seed: 1, ...given(asking), hides, llm: asking?.llm ?? "test", ...(asking ? { asks: asking.asks } : {}), ...(evalHooks ? { evals: evalHooks } : {}), database: memory && { memory }, files: { test: files, under: new URL(".", import.meta.url) }, input: "", late: true });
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
  if (asking && !asking.hostile) row = await answers.finish(asking, row);
  const ms = (performance.now() - start).toFixed(2);
  return [...row, ms, printed];
};
if (ways !== null) {
  for (const row of answers.unused(await ways.runAll(tests, answers, runOne, wrote), true)) wrote(row);
  process.exit(0);
}
// The tests that name a recording, where the run records: asked before any other is run, so
// that what will be asked is said before anything is.
const replays = [];
for (const [i, [, , needs, replay, title, , , web]] of tests.entries()) if (needs === null && replay !== null) replays.push({ i, test: title, file: replay, web });
const recorded = answers?.records && replays.length > 0 ? await answers.recordAll(replays, (i, asking) => runOne(tests[i], asking)) : new Map();
const passed = new Set();
for (const [i, test] of tests.entries()) {
  const [, , needs, replay, title, , runs, web] = test;
  // A test that allows itself a capability this run doesn't grant isn't run (decision
  // 0063).
  if (needs !== null) {
    wrote(["skip", needs, "", "", "", "", "0", ""]);
    continue;
  }
  const row = runs !== null ? await taken.runAll(runs, (asking) => runOne(test, asking)) : recorded.get(i) ?? (await runOne(test, replay === null ? null : answers.start(title, replay, false, null, 0, web)));
  if (row[0] === "ok") passed.add(i);
  wrote(row);
}
for (const row of answers?.unused(tests.flatMap(([, , , file, test], i) => (file === null ? [] : [{ test, file, ok: passed.has(i) }]))) ?? []) wrote(row);
}
"#;

/// Undoes JavaScript's `encodeURIComponent`.
pub fn decode(field: &str) -> String {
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
pub(crate) fn one_line(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\n' => "\\n".to_string(),
            '\r' => "\\r".to_string(),
            '\t' => "\\t".to_string(),
            // Those that turn a line round are as good as a control character.
            c if c.is_control() || matches!(c, '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}') => {
                format!("\\u{{{:x}}}", c as u32)
            }
            c => c.to_string(),
        })
        .collect()
}

pub struct TestResult {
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

pub enum FileResult {
    /// The file doesn't build: its messages, already rendered.
    Broken(String),
    /// The file is fine, but uses something a later phase compiles: what, in a few words.
    Skipped(String),
    Ran(Vec<TestResult>),
    /// Not a file of tests but a recording: its lines that no test asked for.
    Unused(Vec<usize>),
    /// What its evals came to (decision 0134).
    Evaluated(Vec<EvalResult>),
    /// How many evals it has, which `cairn test` builds and doesn't run.
    Evals(usize),
}

/// The recordings with lines no test asked for. One that two files outside a project name
/// comes from each, and what either asked for is used.
pub(crate) fn unused_lines(results: &[(String, FileResult)]) -> Vec<(&str, Vec<usize>)> {
    let mut out: Vec<(&str, Vec<usize>)> = Vec::new();
    for (file, result) in results {
        let FileResult::Unused(lines) = result else {
            continue;
        };
        match out.iter_mut().find(|(f, _)| f == file) {
            Some((_, seen)) => seen.retain(|n| lines.contains(n)),
            None => out.push((file, lines.clone())),
        }
    }
    out.retain(|(_, lines)| !lines.is_empty());
    out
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

/// How Node ended: what it wrote to standard error, and how it stopped.
pub struct Ran {
    pub stderr: String,
    pub status: String,
    pub timed_out: bool,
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
    fn read(path: &str, read: &Read, doc_tests: bool) -> Result<Tested, String> {
        let original = read(path)?;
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
pub(crate) fn frame(text: &str, moved: &dyn Fn(&str, usize, usize) -> (usize, usize)) -> String {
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
pub struct Finished {
    pub rows: Vec<Vec<String>>,
    pub ran: Ran,
}

impl Finished {
    /// What the runner says after the tests, of their recordings.
    fn unused(&self) -> impl Iterator<Item = (String, FileResult)> {
        recordings::unused(&self.rows)
            .into_iter()
            .map(|(file, lines)| (file, FileResult::Unused(lines)))
    }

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

/// Whether a file has a `test` or an `eval`, from its outline.
fn has_tests(outline: &str) -> bool {
    outline.contains("test \"") || outline.contains("eval \"")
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

/// Tests one file that is no project's (decision 0024): built with its tests, which `run`
/// runs, and what came back made results. Nothing when it has no tests.
pub fn test_file(
    path: &str,
    read: &Read,
    limit: Option<Duration>,
    doc_tests: bool,
    granted: &[String],
    asking: &Asking,
    run: &mut Run,
) -> Result<Vec<(String, FileResult)>, String> {
    let one = |result: FileResult| Ok(vec![(path.to_string(), result)]);
    let file = match Tested::read(path, read, doc_tests) {
        Ok(f) => f,
        Err(why) => return one(FileResult::Broken(why)),
    };
    let mut db = Database::new();
    db.set_file(path, &file.source.text);
    let (wasm, tests): (Vec<u8>, Vec<TestInfo>) = match db.build_tests(path) {
        Ok(built) => built,
        Err(diags) => {
            let errors: Vec<&Diagnostic> = diags.iter().filter(|d| d.is_error()).collect();
            // The program uses something no phase has built yet, as an `eval` block. Its
            // tests can't run, which is said as that and not as a failure of theirs; the
            // run doesn't pass, since nothing was tested. A gap in what is built already is
            // the file's failure: it would otherwise hide its other tests.
            let later = errors.iter().all(|d| codegen::later_phase_gap(d));
            if later {
                if !has_tests(&db.outline(path)) {
                    return Ok(Vec::new());
                }
                return one(FileResult::Skipped(gaps(&errors)));
            }
            return one(FileResult::Broken(file.errors(&errors)));
        }
    };
    if let Some((_, b)) = evals::alike(&tests).filter(|_| asking.evals.is_some()) {
        let line = file.test_line(&b.name, b.offset);
        return one(FileResult::Broken(evals::said_alike(b, line, None)));
    }
    let (tests, others) = asking.chosen(tests);
    let left = left_out(path, &others, asking);
    if tests.is_empty() {
        return Ok(left.into_iter().collect());
    }
    // A file that is no project's keeps its recordings beside it.
    let folder = path.rfind(['/', '\\']).map_or("", |i| &path[..i.max(1)]);
    let mut asks = Asks::new(folder, asking, &[]);
    asks.given(granted);
    asks.partial = others.into_iter().filter_map(|t| t.replay).collect();
    let finished = run(&wasm, &tests, granted, &asks, None)?;
    let place = |offset: u32| (None, file.place(offset));
    let moved = |_: &str, line: usize, col: usize| file.moved(line, col);
    if asking.evals.is_some() {
        let line = |t: &TestInfo| file.test_line(&t.name, t.offset);
        let found = evals::read(
            &finished,
            &tests,
            limit,
            &line,
            &|_, o| place(o),
            &moved,
            &asks,
        );
        let mut out = vec![(path.to_string(), FileResult::Evaluated(found))];
        out.extend(finished.unused());
        return Ok(out);
    }
    let out = tests
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let line = file.test_line(&t.name, t.offset);
            finished.result(i, &t.name, line, limit, &place, &moved)
        })
        .collect();
    let mut out = vec![(path.to_string(), FileResult::Ran(out))];
    out.extend(left);
    out.extend(finished.unused());
    Ok(out)
}

/// Tests files of one project (decision 0039). The project is built once, as one program
/// with its test files in it, and the tests of the files in `wanted` (each as it was
/// named, and as the project knows it) are run. What comes back is a result for each
/// file that has one, under the name it was given; a file that wasn't named is there
/// only if it is why nothing could run.
#[allow(clippy::too_many_arguments)]
pub fn test_project(
    found: &Project,
    wanted: &[(String, String)],
    read: &Read,
    limit: Option<Duration>,
    doc_tests: bool,
    granted: &[String],
    asking: &Asking,
    run: &mut Run,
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
        match Tested::read(&m.path, read, doc_tests && is_wanted) {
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
                    if is_wanted(i) && has_tests(&db.outline(&m.path)) {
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
                    found.name.to_string()
                } else {
                    named(path)
                };
                out.push((name, FileResult::Broken(said)));
            }
            return Ok(out);
        }
    };
    // A test's place says which file it is in.
    let file_of = |offset: u32| crate::diag::Span::at(offset).file();
    let local = |offset: u32| crate::diag::Span::at(offset).local().start;
    if let Some((a, b)) = evals::alike(&tests).filter(|_| asking.evals.is_some()) {
        let [first, n] = [a, b].map(|t| file_of(t.offset));
        let line = files[n].test_line(&b.name, local(b.offset));
        let first = (first != n).then(|| named(&members[first].path));
        let why = evals::said_alike(b, line, first.as_deref());
        out.push((named(&members[n].path), FileResult::Broken(why)));
        return Ok(out);
    }
    let (tests, mut others): (Vec<TestInfo>, Vec<TestInfo>) = tests
        .into_iter()
        .partition(|t| is_wanted(file_of(t.offset)));
    let (tests, unrun) = asking.chosen(tests);
    for (n, m) in members.iter().enumerate() {
        let here: Vec<TestInfo> = unrun
            .iter()
            .filter(|t| file_of(t.offset) == n)
            .cloned()
            .collect();
        out.extend(left_out(&named(&m.path), &here, asking));
    }
    others.extend(unrun);
    if tests.is_empty() {
        return Ok(out);
    }
    let mut asks = Asks::new(&found.root, asking, found.models);
    asks.partial = others.into_iter().filter_map(|t| t.replay).collect();
    asks.secrets = found.secrets.to_vec();
    asks.reach(found.run_grant);
    asks.given(granted);
    let finished = run(
        &wasm,
        &tests,
        granted,
        &asks,
        found.layout.database.as_ref(),
    )?;
    // A frame names its file as the project knows it, once a project's module says where
    // its instructions came from; until then a frame has no place to move.
    let moved = |file: &str, line: usize, col: usize| match files.iter().find(|f| f.path == file) {
        Some(f) => f.moved(line, col),
        None => (line, col),
    };
    if asking.evals.is_some() {
        let line = |t: &TestInfo| files[file_of(t.offset)].test_line(&t.name, local(t.offset));
        let place = |t: &TestInfo, offset: u32| {
            let at = file_of(offset);
            let other = files.get(at).filter(|_| at != file_of(t.offset));
            (
                other.map(|f| named(&f.path)),
                other
                    .unwrap_or(&files[file_of(t.offset)])
                    .place(local(offset)),
            )
        };
        let found = evals::read(&finished, &tests, limit, &line, &place, &moved, &asks);
        let mut by_file: Vec<(usize, Vec<EvalResult>)> = Vec::new();
        for (t, result) in tests.iter().zip(found) {
            let n = file_of(t.offset);
            match by_file.last_mut() {
                Some((last, list)) if *last == n => list.push(result),
                _ => by_file.push((n, vec![result])),
            }
        }
        for (n, results) in by_file {
            out.push((named(&members[n].path), FileResult::Evaluated(results)));
        }
        out.extend(finished.unused());
        return Ok(out);
    }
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
    out.extend(finished.unused());
    Ok(out)
}

/// What `cairn test` says of a file's evals, which it doesn't run.
fn left_out(path: &str, others: &[TestInfo], asking: &Asking) -> Option<(String, FileResult)> {
    let evals = others.iter().filter(|t| t.eval.is_some()).count();
    (asking.evals.is_none() && evals > 0).then(|| (path.to_string(), FileResult::Evals(evals)))
}

/// What a failed assertion's two values are called: the first is what the code gave.
fn sides(message: &str) -> (&'static str, &'static str) {
    match message.starts_with("Assert.NotEqual") {
        true => ("left: ", "right:"),
        false => ("got:     ", "expected:"),
    }
}

/// For two long values that differ: where they first do, with a little of each side.
fn first_difference(left: &str, right: &str, words: (&str, &str)) -> Option<String> {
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
        "first difference at character {}:\n  {} {}\n  {} {}",
        same + 1,
        words.0,
        piece(&l),
        words.1,
        piece(&r)
    ))
}

/// `Net,Fs` as a list.
pub(crate) fn names(list: &str) -> Vec<String> {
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
        if matches!(
            result,
            FileResult::Unused(_) | FileResult::Evaluated(_) | FileResult::Evals(_)
        ) {
            continue;
        }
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
            FileResult::Unused(_) | FileResult::Evaluated(_) | FileResult::Evals(_) => {}
            FileResult::Ran(tests) => {
                for t in tests {
                    let name = one_line(&t.name);
                    if let Some(needs) = &t.not_run {
                        out.push_str(&format!(
                            "  skip  {name}: allows itself {}, which this run doesn't grant\n",
                            listed(&names(needs))
                        ));
                        continue;
                    }
                    if t.ok {
                        passed += 1;
                        // What a passed test has to say is how much it looked at.
                        let more = if t.message.is_empty() {
                            String::new()
                        } else {
                            format!(": {}", t.message)
                        };
                        out.push_str(&format!("  ok    {name} ({} ms){more}\n", t.ms));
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
                        // `Assert.Equal(value, expected)` and `Assert.Near`, in that order
                        // (decision 0024); `NotEqual` expects neither.
                        let (first, second) = sides(&t.message);
                        out.push_str(&format!("          {first} {}\n", t.left));
                        out.push_str(&format!("          {second} {}\n", t.right));
                        // (For `NotEqual` the two are the same: nothing to point at.)
                        let differ = !t.message.starts_with("Assert.NotEqual");
                        let d = first_difference(&t.left, &t.right, (first, second));
                        if let Some(d) = d.filter(|_| differ) {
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
    // A file that can't be compiled yet doesn't build either, and says so under `skipped`.
    let mut skipped = 0;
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
                skipped += 1;
                error = format!(",\"skipped\":{}", json_str(what));
            }
            FileResult::Unused(_) | FileResult::Evaluated(_) | FileResult::Evals(_) => continue,
            FileResult::Ran(tests) => {
                for t in tests {
                    if let Some(needs) = &t.not_run {
                        let caps: Vec<String> = names(needs).iter().map(|c| json_str(c)).collect();
                        tests_json.push(format!(
                            "{{\"name\":{},\"line\":{},\"status\":\"notRun\",\"needs\":[{}]}}",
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
                    if t.ok && !t.message.is_empty() {
                        fields.push(format!("\"message\":{}", json_str(&t.message)));
                    }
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
            "{{\"passed\":{passed},\"failed\":{failed},\"broken\":{},\"notRun\":{},\"files\":[{}]}}\n",
            broken + skipped,
            not_run(files).0,
            file_parts.join(",")
        ),
        passed,
        failed,
        broken,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a project says goes into the runner once, as text, whatever it says: the name of a
    /// place in the runner's own text among it, which was filled in a second time.
    #[test]
    fn nothing_a_project_says_is_filled_in_twice() {
        let said = "__GIVEN____RECORDINGS__\n__TESTS____GRANT____DATABASE____ASKS__";
        let quoted = json_str(said);
        let test = TestInfo {
            name: said.into(),
            export: said.into(),
            offset: 0,
            setup: Some(said.into()),
            allows: vec![said.into()],
            replay: Some(said.into()),
            eval: None,
            hostile: None,
        };
        let asks = Asks {
            root: said.into(),
            models: vec![crate::services::Model {
                name: said.into(),
                provider: said.into(),
                model: said.into(),
                key: Some(said.into()),
                url: Some(said.into()),
                calls: 1,
                tokens: 1,
                daily: false,
                price: None,
            }],
            record: None,
            partial: vec![said.into()],
            secrets: vec![(said.into(), said.into())],
            reach: vec![said.into()],
            settings: vec![said.into()],
            most: None,
            paid: 0.0,
        };
        let migration = (
            "db/0001-a.sql".to_string(),
            format!("/* {said} */ CREATE TABLE a (id INTEGER PRIMARY KEY) STRICT;"),
        );
        let database = crate::migrations::database(vec![migration]).unwrap();
        let module = [0, b'a', b's', b'm', 1, 0, 0, 0];
        let out = runner(&module, &[test], &[], &asks, Some(&database));
        let [head, middle, tail] = runner_parts();
        let recordings = include_str!("recordings.mjs");
        let given = out
            .strip_prefix(head)
            .and_then(|o| o.strip_prefix(recordings))
            .and_then(|o| o.strip_prefix(middle))
            .and_then(|o| o.strip_suffix(tail))
            .expect("the runner's own text is as it was");
        // The export, its setup, what it needs, its recording and its name; the project's
        // folder, for its files and for its recordings, and as it is shown; the model's five;
        // the recording left out; what the model's key and the project's secret are called, to
        // keep from what a test reads; and where a recording may go, with that secret.
        let shown = json_str(&format!("{said}/"));
        assert_eq!(
            given.matches(&quoted).count() + given.matches(&shown).count(),
            20
        );
        assert_eq!(
            given.matches("__GIVEN__").count(),
            21,
            "and the migration's"
        );
    }

    /// A grant covers as a `uses` clause does (chapter 3): the dot rule, and never the other
    /// way round.
    #[test]
    fn a_grant_covers_as_the_compiler_does() {
        assert!(covers("Db", "Db.Read"));
        assert!(!covers("Db.Read", "Db"));
        assert!(!covers("Net", "Network"));
        assert!(covers("Tracker", "Tracker.Search"));
    }
}
