//! `Http.Serve` (decision 0078), served for real on this machine: `tests/host/serve.crn`
//! is the program, and the scripts beside it send it requests and say what came back.
//! From outside, as a command: the checks before the handler, what a response carries, a
//! panic that ends one request, and a stop that lets the program finish. From inside the
//! process: the pool of instances and the queue behind it, a stop with a request in
//! flight, serving with nothing listening, and the record written for each request.
//! Needs Node.js 24 or later; without it these tests say so and pass. `CAIRN_BLESS=1`
//! records what the scripts print.

use std::path::{Path, PathBuf};
use std::process::Command;

fn node() -> Option<String> {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let out = Command::new(&node).arg("--version").output().ok()?;
    let version = String::from_utf8_lossy(&out.stdout);
    let major: u32 = version
        .trim()
        .trim_start_matches('v')
        .split('.')
        .next()?
        .parse()
        .ok()?;
    (out.status.success() && major >= 24).then_some(node)
}

fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/host")
}

/// A folder with the program built in it and the scripts beside it.
fn built(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cairn-http-serve-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for file in [
        "serve.crn",
        "serve-requests.mjs",
        "serve-outside.mjs",
        "serve-inside.mjs",
        "serve-stop.mjs",
        "serve-streams.mjs",
        "serve-rough.mjs",
    ] {
        std::fs::copy(source().join(file), dir.join(file)).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(["build", "serve.crn"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    dir
}

/// What `node <args>` prints in `dir`.
fn said(node: &str, dir: &Path, args: &[&str]) -> String {
    let out = Command::new(node)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// Holds `got` to the file `name` beside the program, or records it there.
fn expect(name: &str, got: &str) {
    let path = source().join(name);
    if std::env::var_os("CAIRN_BLESS").is_some() {
        std::fs::write(&path, got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(got, want, "{name} (CAIRN_BLESS=1 records it)");
}

#[test]
fn a_program_serves_requests_and_stops_when_it_is_told_to() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    if !cfg!(unix) {
        eprintln!("skipped: the script stops the program with a signal");
        return;
    }
    let dir = built("outside");
    // The built program, started the way a deployment starts it.
    let own = said(
        &node,
        &dir,
        &[
            "serve-outside.mjs",
            "--",
            &node,
            "serve.mjs",
            "--grant",
            "Serve,Clock",
            "--listen",
            "127.0.0.1:0",
        ],
    );
    expect("serve-outside.txt", &own);
    if std::env::var_os("CAIRN_BLESS").is_some() {
        std::fs::remove_dir_all(&dir).ok();
        return;
    }
    // The same through `cairn run`, with the command itself sent `SIGTERM` and nothing
    // sent to the program: the command hands it on, the program stops as it does for an
    // interrupt of its own, and the command ends as the program did.
    let run = said(
        &node,
        &dir,
        &[
            "serve-outside.mjs",
            "parent",
            "--",
            env!("CARGO_BIN_EXE_cairn"),
            "run",
            "--grant",
            "Serve,Clock",
            "--listen",
            "127.0.0.1:0",
            "serve.crn",
        ],
    );
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(run, own);
}

/// Callers who mean harm, and answers that can't be sent, cost their own request and no
/// other (the security review of 23 December 2026).
#[test]
fn a_rough_caller_or_an_answer_that_fails_ends_its_own_request() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    let dir = built("rough");
    let got = said(&node, &dir, &["serve-rough.mjs"]);
    std::fs::remove_dir_all(&dir).ok();
    expect("serve-rough.txt", &got);
}

/// A handler that computes without pausing keeps the program from hearing that it should
/// stop, and only `kill -9` ended it. `cairn run` ends it now (decision 0107): ten seconds
/// after it was told once, a second after it was told again; and one whose handler does end
/// in that time gives its answer and stops cleanly.
#[test]
fn a_service_stuck_in_a_loop_can_be_stopped() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    if !cfg!(unix) {
        eprintln!("skipped: the script stops the program with a signal");
        return;
    }
    let got = said(
        &node,
        &source(),
        &[
            "serve-stuck.mjs",
            "--",
            env!("CARGO_BIN_EXE_cairn"),
            "run",
            "--grant",
            "Serve,Clock",
            "--listen",
            "127.0.0.1:0",
            "serve-stuck.crn",
        ],
    );
    expect("serve-stuck.txt", &got);
}

#[test]
fn a_server_has_a_pool_a_queue_and_a_record_for_each_request() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    let dir = built("inside");
    let got = said(&node, &dir, &["serve-inside.mjs"]);
    std::fs::remove_dir_all(&dir).ok();
    expect("serve-inside.txt", &got);
}

/// A stop at the awkward moments (the review of 14 December 2026): a request whose body
/// was still arriving is answered `503` and has its record, where it used to wait in the
/// queue for good; a record still owed is written before the stop returns; and a log
/// that throws leaves the server finished, where it used to leave it stopped and waiting.
#[test]
fn a_stop_answers_what_is_arriving_writes_what_is_owed_and_always_finishes() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    let dir = built("stop");
    let got = said(&node, &dir, &["serve-stop.mjs"]);
    std::fs::remove_dir_all(&dir).ok();
    expect("serve-stop.txt", &got);
}

/// Streamed answers (decision 0083), for what takes a clock to see: a reader that leaves
/// halfway stops the producer where it waits; one that stops taking items is given up on;
/// a quiet stream of events is filled with comment lines; a panic halfway and a stop each
/// cut the connection; and each request's record says how its stream ended.
#[test]
fn a_streamed_answer_waits_for_its_reader_and_stops_when_it_goes() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    let dir = built("streams");
    let got = said(&node, &dir, &["serve-streams.mjs"]);
    std::fs::remove_dir_all(&dir).ok();
    expect("serve-streams.txt", &got);
}

/// Whose trace and trail a served panic carries, and what the serving task keeps (decision
/// 0087): a panic in a task an earlier request left running is that request's, written
/// once, the request that lost its instance says only that, and the task that called
/// `Http.Serve` has its own `Log.With` attributes and no request's trace afterwards. Each
/// was wrong before milestone 7's review.
#[test]
fn a_served_panic_is_its_own_requests_and_the_serving_task_keeps_its_context() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    let dir = std::env::temp_dir().join(format!("cairn-http-serve-context-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(source().join("serve-context.crn"), dir.join("context.crn")).unwrap();
    std::fs::copy(source().join("serve-context.mjs"), dir.join("run.mjs")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(["build", "context.crn"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let got = said(&node, &dir, &["run.mjs"]);
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(
        got,
        "statuses: 200 500 | records of the panic: 1 | other errors: 0\n\
         the panic is its own request's: true true handling, about to panic\n\
         the request that lost its instance: InstanceLost true handling\n\
         what the serving task wrote with Log.With is on a request's records: eu\n\
         with the instance idle: 1 true | other errors: 0\n\
         a panic through a promise: 500 1 true handling, about to wait InstanceLost\n\
         while stopping: 500 1 InstanceLost\n\
         with a log that throws: 500\n\
         the serving task: returned\n\
         after serving: eu undefined undefined\n"
    );
}

/// A server on this machine answers only to this machine's names (the security audit of
/// Phase 4, 4-2; `names` in `serve-requests.mjs` holds the rest), and to a name a proxy in
/// front sends once the host lists it in `CAIRN_HOSTS`: that name at any port, from its
/// own pages too, and nothing it doesn't list.
#[test]
fn a_name_the_host_lists_is_answered_and_no_other() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    if !cfg!(unix) {
        eprintln!("skipped: the script stops the program with a signal");
        return;
    }
    let dir = built("listed");
    std::fs::write(
        dir.join("listed.mjs"),
        r#"import { spawn } from "node:child_process";
import http from "node:http";
const child = spawn(process.execPath, ["serve.mjs", "--grant", "Serve,Clock", "--listen", "127.0.0.1:0"], { stdio: ["ignore", "ignore", "pipe"], env: { ...process.env, CAIRN_HOSTS: " App.Example.com ,api.example.com" } });
let err = "";
const port = await new Promise((resolve) => child.stderr.on("data", (d) => { err += d; const m = /"event":"http\.listening".*?"port":(\d+)/.exec(err); if (m) resolve(Number(m[1])); }));
const send = (headers, method = "GET", body) => new Promise((resolve) => {
  const req = http.request({ host: "127.0.0.1", port, path: method === "GET" ? "/hello" : "/orders", method, headers }, (res) => { res.resume(); res.on("end", () => resolve(res.statusCode)); });
  req.end(body);
});
const json = { "content-type": "application/json" };
const order = '{"sku":"pen","qty":2}';
console.log(`listed: ${await send({ host: "app.example.com" })}`);
console.log(`listed, another case, a port: ${await send({ host: "APP.example.com:443" })}`);
console.log(`the second listed: ${await send({ host: "api.example.com" })}`);
console.log(`not listed: ${await send({ host: "evil.example.com" })}`);
console.log(`a change from a listed page: ${await send({ host: "app.example.com", origin: "https://app.example.com", ...json }, "POST", order)}`);
console.log(`a change from a page not listed: ${await send({ host: "app.example.com", origin: "https://evil.example.com", ...json }, "POST", order)}`);
child.kill("SIGINT");
"#,
    )
    .unwrap();
    let got = said(&node, &dir, &["listed.mjs"]);
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(
        got,
        "listed: 200\nlisted, another case, a port: 200\nthe second listed: 200\nnot listed: 421\na change from a listed page: 201\na change from a page not listed: 421\n"
    );
}

/// An instance the server starts for the requests waiting may never serve: a database it opens
/// first was changed under it, say. A caller sees a `503`, and the log says why, once for each
/// reason and not once a request.
#[test]
fn an_instance_that_never_serves_says_why() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    let dir = std::env::temp_dir().join(format!("cairn-http-serve-never-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("never.crn"),
        r#"using Std.Http;
uses Serve, Dom;

[Js("start", module: "host")]
extern Result<int, JsError> Start() uses Dom;

[Js("hold", module: "host")]
async extern int Hold() uses Dom;

async Response Handle(Request request) uses Dom => Response.Text($"{await Hold()}");

let n = Start()?;
if (n == 3) {
    panic("no table left");
}
await Http.Serve(Handle);
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("run.mjs"),
        r#"import { instantiate } from "./never.mjs";
let started = 0;
const held = [];
const logs = [];
const host = {
  start: () => {
    if (++started === 2 || started > 3) throw new Error("the tables changed");
    return started;
  },
  hold: () => new Promise((done) => held.push(done)),
};
const program = await instantiate({ grant: ["Serve", "Dom"], modules: { host }, output: { print() {}, write() {}, flush() {} }, serve: { instances: 2 }, log: (r) => logs.push(r) });
program.call("main").catch(() => {});
await new Promise((r) => setTimeout(r, 100));
const ask = () => program.serve.handle(new Request("http://127.0.0.1/")).then((r) => r.status);
const first = ask();
while (held.length === 0) await new Promise((r) => setTimeout(r, 5));
const second = await ask();
const third = await ask();
held[0](1);
console.log([await first, second, third].join(" "));
for (const r of logs) if (r.event === "http.instance.failed") console.log(`${r.level} ${r.error?.kind} ${r.message}`);
process.exit(0);
"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(["build", "never.crn"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let got = said(&node, &dir, &["run.mjs"]);
    std::fs::remove_dir_all(&dir).ok();
    let changed = "ERROR Panic a `?` ended the program: Err(JsError(Name: \"Error\", Message: \"the tables changed\"))\n";
    assert_eq!(
        got,
        format!("200 503 503\n{changed}ERROR Panic no table left\n{changed}")
    );
}

/// Ctrl-C at a terminal reaches the program twice, by itself and through `cairn run`. A server
/// that had stopped, and was only leaving when the second came, ended with 130 and not 0 in
/// v0.1.0 (`tests/host/serve-twice.mjs`).
#[cfg(unix)]
#[test]
fn a_second_interrupt_does_not_undo_a_stop() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    let dir = built("twice");
    std::fs::copy(source().join("serve-twice.mjs"), dir.join("twice.mjs")).unwrap();
    let cairn = env!("CARGO_BIN_EXE_cairn");
    let args = ["twice.mjs", "--", cairn, "run", "--grant", "Serve,Clock"];
    let rest = ["--listen", "127.0.0.1:0", "serve.crn"];
    let got = said(&node, &dir, &[&args[..], &rest[..]].concat());
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(got, "answered 200, ended 0: 24\n");
}
