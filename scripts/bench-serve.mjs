// Runs the server benchmark in bench/serve/ (decision 0064): one small service, in Cairn
// (`Http.Serve` on Node), in TypeScript (Node's own `node:http`) and in Rust (axum on
// tokio, built natively, as a Rust service is deployed), each sent the same requests at
// the same rate.
//
//   node scripts/bench-serve.mjs [--cairn target/release/cairn] [--quick] [--diagnose] [--cold]
//                                [--rate <a second>] [--rounds <n>] [--json <file>]
//
// The three have to give the same answers before anything is timed. Then, taking turns,
// each is started afresh, warmed up and sent a fixed rate of requests on a timetable
// (`bench/serve/load.rs` says why a timetable), while its memory is read ten times a
// second. A round in which the machine held up the load's own thread is run again.
// Reported: the time under which half, 99% and all of the requests were answered, the
// most memory the server's process held, the processor time it used, how many requests a
// second each can do when sent as fast as it answers, and what each ships (decision
// 0065). The bar is on the slowest 1% and on peak memory (decision 0079, which replaced
// 0064's): on a JavaScript engine, at most 1.25 times the TypeScript version's slowest 1%
// and no more than its memory, the TypeScript version being the one compiled to
// JavaScript first (decision 0080). How many times Rust's each is, and how many times
// the TypeScript version's started from its source, is reported beside it.
//
// --quick is a short run that checks the three agree and the pieces work; its numbers
// mean little. --diagnose adds Cairn with its request log off, and with its log written
// to a file, to show what the log costs. --cold also times building each from nothing
// (for Rust, about a minute of cargo, held to four jobs). bench/serve/README.md has the
// rest.

import { execFileSync, spawn, spawnSync } from "node:child_process";
import { closeSync, existsSync, mkdtempSync, openSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import { createServer } from "node:net";
import { cpus, tmpdir, totalmem } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const DIR = join(ROOT, "bench", "serve");
const USAGE = "Usage: node scripts/bench-serve.mjs [--cairn <compiler>] [--quick] [--diagnose] [--cold] [--rate <requests a second>] [--rounds <n>] [--json <file>]";

function fail(message, code = 2) {
  console.error(`error: ${message}`);
  process.exit(code);
}

const args = { cairn: join(ROOT, "target", "release", "cairn"), quick: false, diagnose: false, cold: false, rate: null, rounds: null, json: null };
for (let i = 2; i < process.argv.length; i++) {
  const a = process.argv[i];
  if (a === "--help" || a === "-h") {
    console.log(USAGE);
    process.exit(0);
  } else if (a === "--quick") args.quick = true;
  else if (a === "--diagnose") args.diagnose = true;
  else if (a === "--cold") args.cold = true;
  else if (["--cairn", "--json", "--rate", "--rounds"].includes(a)) {
    const value = process.argv[++i];
    if (!value || value.startsWith("--")) fail(`${a} needs a value. ${USAGE}`);
    args[a.slice(2)] = a === "--rate" || a === "--rounds" ? Number(value) : resolve(value);
  } else fail(`unknown option ${a}. ${USAGE}`);
}
if (args.rate !== null && !(args.rate > 0)) fail("--rate needs a number of requests a second");
if (args.rounds !== null && !(Number.isInteger(args.rounds) && args.rounds > 0)) fail("--rounds needs a whole number of rounds");
if (!existsSync(args.cairn)) fail(`no compiler at ${args.cairn}: build it with \`cargo build --release -p cairn\`, or pass --cairn`);

// The load's shape (decision 0064 left it to be settled here; bench/serve/README.md says
// why each number). A rate every version sustains with room to spare, so that what is
// measured is how long an answer takes, not how long a queue is.
const LOAD = args.quick
  ? { rate: args.rate ?? 200, connections: 8, seconds: 2, warmup: 1, rounds: args.rounds ?? 1, capacitySeconds: 1 }
  : { rate: args.rate ?? 500, connections: 32, seconds: 20, warmup: 5, rounds: args.rounds ?? 5, capacitySeconds: 4 };

const OUT = mkdtempSync(join(tmpdir(), "cairn-bench-serve-"));
const children = new Set();
process.on("exit", () => {
  for (const child of children) child.kill("SIGKILL");
  rmSync(OUT, { recursive: true, force: true });
});
for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => process.exit(130));

// ------------------------------------------------------------------------------ requests

// Sixteen requests of several sizes: a question, and a conversation of none to 24 turns.
// Made here, the same every time, so every run and every version is sent the same bytes.
const TEXTS = [
  "Where is my order?",
  "It was meant to arrive on Tuesday, and the tracking page has said the same thing since the weekend.",
  "Thanks. Can you check the address too? It should be 12 Café Street, flat 3.",
];
const TURNS = [0, 1, 2, 3, 4, 6, 8, 12, 16, 24, 2, 1, 4, 0, 8, 3];
const BODIES = TURNS.map((turns, i) => {
  const history = [];
  for (let t = 0; t < turns; t++) history.push({ role: t % 2 ? "assistant" : "user", text: `  ${TEXTS[(i + t) % 3]} (${t})  ` });
  return JSON.stringify({ user: `user-${i}`, question: ` ${TEXTS[i % 3]} `, history });
});
writeFileSync(join(OUT, "bodies.jsonl"), BODIES.join("\n") + "\n");

// ------------------------------------------------------------------------------ building

function built(what, command, argv, options = {}) {
  const r = spawnSync(command, argv, { encoding: "utf8", ...options });
  if (r.error) fail(`${what}: ${command} isn't installed (${r.error.code})`);
  if (r.status !== 0) fail(`${what} didn't build:\n${r.stderr || r.stdout}`);
  return r;
}
const wasmOpt = spawnSync("wasm-opt", ["--version"], { encoding: "utf8" }).status === 0;
const compiler = execFileSync(args.cairn, ["--version"], { encoding: "utf8" }).trim();
built("bench/serve/service.crn", args.cairn, ["build", "--release", join(DIR, "service.crn"), "-o", join(OUT, "service.wasm")]);
// The TypeScript version as one is deployed: compiled to JavaScript first. Started from
// its source, Node loads its type stripper, which is 25 MB of the process for as long as
// it runs and no part of the service (found by the review of 14 December 2026). Both are
// measured, and the bar is against this one (decision 0080).
writeFileSync(join(OUT, "service.compiled.mjs"), stripTypeScriptTypes(readFileSync(join(DIR, "service.ts"), "utf8"), { mode: "strip" }));
built("bench/serve/load.rs", "rustc", ["--edition", "2021", "-C", "opt-level=3", "-o", join(OUT, "load"), join(DIR, "load.rs")]);
// Into the repository's own `target`, so a second run builds nothing.
const rustTarget = join(ROOT, "target", "bench-serve");
built("bench/serve/rust", "cargo", ["build", "--release", "--locked", "--quiet", "--manifest-path", join(DIR, "rust", "Cargo.toml"), "--target-dir", rustTarget]);
const rustc = execFileSync("rustc", ["--version"], { encoding: "utf8" }).trim();

// Cairn is started as `cairn run` starts it (decision 0079): with V8's young generation
// capped, at the size the launcher itself names.
const youngHalf = /const YOUNG_HALF_MB: u32 = (\d+);/.exec(readFileSync(join(ROOT, "crates/cairn/src/main.rs"), "utf8"))?.[1];
if (!youngHalf) fail("couldn't find YOUNG_HALF_MB in crates/cairn/src/main.rs");
const cairnStartedWith = `--max-semi-space-size=${youngHalf}`;
const cairnProgram = [join(OUT, "service.mjs"), "--grant", "Serve", "--listen"];
const cairnCommand = [process.execPath, cairnStartedWith, ...cairnProgram];
/** The versions: how each is started on a port, and what it ships. */
const SERVERS = [
  { id: "cairn", name: "Cairn", start: (port) => ({ argv: [...cairnCommand, `127.0.0.1:${port}`] }) },
  { id: "typescript", name: "TypeScript, from source", start: (port) => ({ argv: [process.execPath, join(DIR, "service.ts")], env: { PORT: String(port) } }) },
  { id: "typescript-compiled", name: "TypeScript, compiled", start: (port) => ({ argv: [process.execPath, join(OUT, "service.compiled.mjs")], env: { PORT: String(port) } }) },
  { id: "rust", name: "Rust", start: (port) => ({ argv: [join(rustTarget, "release", "cairn-bench-serve")], env: { PORT: String(port) } }) },
];
// What Cairn's request log costs: the same program with the log off, and with the log
// written to a file, which a write waits for.
const DIAGNOSTICS = [
  { id: "cairn-quiet", name: "Cairn, request log off", start: (port) => ({ argv: [...cairnCommand, `127.0.0.1:${port}`], env: { CAIRN_LOG: "warn" } }) },
  { id: "cairn-file", name: "Cairn, log to a file", start: (port) => ({ argv: [...cairnCommand, `127.0.0.1:${port}`], log: join(OUT, `log-${port}.txt`) }) },
  // What the launcher's cap is worth: the same program as `node` alone starts it.
  { id: "cairn-uncapped", name: "Cairn, young generation uncapped", start: (port) => ({ argv: [process.execPath, ...cairnProgram, `127.0.0.1:${port}`] }) },
];

// ------------------------------------------------------------------------------- running

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const freePort = () =>
  new Promise((resolve, reject) => {
    const probe = createServer();
    probe.once("error", reject);
    probe.listen(0, "127.0.0.1", () => {
      const { port } = probe.address();
      probe.close(() => resolve(port));
    });
  });

/** Starts a version and waits until it answers. Its log goes nowhere, unless it names a file. */
async function start(server) {
  const port = await freePort();
  const { argv, env = {}, log } = server.start(port);
  const fd = log ? openSync(log, "w") : null;
  const child = spawn(argv[0], argv.slice(1), { stdio: ["ignore", "ignore", fd ?? "ignore"], env: { ...process.env, ...env } });
  if (fd !== null) closeSync(fd);
  children.add(child);
  let ended = null;
  child.once("exit", (code, signal) => (ended = code ?? signal));
  const base = `http://127.0.0.1:${port}`;
  for (let tries = 0; ; tries++) {
    if (ended !== null) fail(`${server.name} ended before it served (${ended})`);
    try {
      if ((await fetch(`${base}/health`)).ok) break;
    } catch {
      // Not listening yet.
    }
    if (tries > 200) fail(`${server.name} didn't serve within ten seconds`);
    await sleep(50);
  }
  return {
    port,
    base,
    pid: child.pid,
    async stop() {
      child.kill("SIGINT");
      for (let i = 0; i < 100 && ended === null; i++) await sleep(20);
      if (ended === null) child.kill("SIGKILL");
      children.delete(child);
    },
  };
}

/** The memory a process holds now, in megabytes (its resident set), or null once it is gone. */
function memory(pid) {
  const r = spawnSync("ps", ["-o", "rss=", "-p", String(pid)], { encoding: "utf8" });
  const kb = Number((r.stdout ?? "").trim());
  return r.status === 0 && kb > 0 ? kb / 1024 : null;
}

/** The processor time a process has used so far, in seconds, or null. */
function processorSeconds(pid) {
  const r = spawnSync("ps", ["-o", "time=", "-p", String(pid)], { encoding: "utf8" });
  // `[days-][hours:]minutes:seconds[.hundredths]`, as `ps` writes it.
  const found = /^(?:(\d+)-)?(?:(\d+):)?(\d+):(\d+(?:\.\d+)?)$/.exec((r.stdout ?? "").trim());
  if (r.status !== 0 || !found) return null;
  return Number(found[1] ?? 0) * 86400 + Number(found[2] ?? 0) * 3600 + Number(found[3]) * 60 + Number(found[4]);
}

function load(port, argv) {
  return new Promise((resolve) => {
    const child = spawn(join(OUT, "load"), [String(port), join(OUT, "bodies.jsonl"), ...argv], { stdio: ["ignore", "pipe", "inherit"] });
    children.add(child);
    let out = "";
    child.stdout.on("data", (d) => (out += d));
    child.on("exit", (code) => {
      children.delete(child);
      if (code !== 0) fail(`the load generator failed (${code})`);
      resolve(JSON.parse(out));
    });
  });
}

// ----------------------------------------------------------------------------- agreement

/** What a version answers to the fixed requests, as text to compare. */
async function answers(server) {
  const running = await start(server);
  const said = [];
  const post = (body, type = "application/json") => fetch(`${running.base}/ask`, { method: "POST", headers: { "content-type": type }, body });
  for (const body of BODIES) {
    const r = await post(body);
    said.push(`${r.status} ${await r.text()}`);
  }
  // What isn't a request the service takes: only the status has to agree.
  said.push(`unknown property: ${(await post('{"user":"a","question":"b","history":[],"extra":1}')).status}`);
  said.push(`not JSON: ${(await post("{")).status}`);
  said.push(`no such path: ${(await fetch(`${running.base}/nothing`)).status}`);
  const health = await fetch(`${running.base}/health`);
  said.push(`health: ${health.status} ${await health.text()}`);
  await running.stop();
  return said;
}

const all = args.diagnose ? [...SERVERS, ...DIAGNOSTICS] : SERVERS;
const expected = await answers(SERVERS[0]);
if (!expected[0].startsWith("200 {")) fail(`Cairn's service didn't answer: ${expected[0]}`);
for (const server of SERVERS.slice(1)) {
  const said = await answers(server);
  for (let i = 0; i < expected.length; i++) {
    if (said[i] !== expected[i]) fail(`the versions disagree on request ${i + 1}:\n  Cairn:   ${expected[i]}\n  ${server.name}: ${said[i]}`, 1);
  }
}
console.log(`The ${SERVERS.length} versions give the same ${expected.length} answers.`);

// ------------------------------------------------------------------------------ measuring

const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length % 2 ? s[(s.length - 1) / 2] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2;
};

// A round is run again when the machine held up the load's own thread for longer than
// this, in milliseconds: the requests due meanwhile were late by no fault of a server's.
const HELD_UP = 5;

/** One round for one version: a fresh process, the timetable, and its memory all the while. */
async function round(server) {
  for (let again = 0; ; again++) {
    const running = await start(server);
    let peak = memory(running.pid) ?? 0;
    const atRest = peak;
    const watch = setInterval(() => (peak = Math.max(peak, memory(running.pid) ?? 0)), 100);
    const timed = await load(running.port, ["--connections", String(LOAD.connections), "--rate", String(LOAD.rate), "--seconds", String(LOAD.seconds), "--warmup", String(LOAD.warmup)]);
    clearInterval(watch);
    peak = Math.max(peak, memory(running.pid) ?? 0);
    // Of one core, over the warm-up and the run: the whole process, every thread of it.
    const used = processorSeconds(running.pid);
    const cpu = used === null ? null : (100 * used) / (LOAD.seconds + LOAD.warmup);
    await running.stop();
    if (timed.heldUp > HELD_UP && again < 4) {
      console.log(`  (${server.name}: the machine held the load up for ${timed.heldUp.toFixed(0)} ms, so that round is run again)`);
      continue;
    }
    const answered = timed.statuses["200"] ?? 0;
    const wanted = LOAD.rate * LOAD.seconds;
    // A version that didn't keep up wasn't measured at this rate: say so, don't report it.
    if (answered < wanted * 0.999 || timed.lost > 0 || timed.unsent > 0) {
      fail(`${server.name} answered ${answered} of ${wanted} requests at ${LOAD.rate} a second (${JSON.stringify(timed)}): the rate is more than it sustains`, 1);
    }
    return { p50: timed.p50, p90: timed.p90, p99: timed.p99, p999: timed.p999, max: timed.max, mean: timed.mean, peakMb: peak, atRestMb: atRest, cpuPercent: cpu, heldUpMs: timed.heldUp, runAgain: again };
  }
}

/** How many a second a version does when each connection sends as soon as it is answered. */
async function capacity(server) {
  const running = await start(server);
  const timed = await load(running.port, ["--connections", String(LOAD.connections), "--closed", "--seconds", String(LOAD.capacitySeconds), "--warmup", String(Math.min(2, LOAD.warmup))]);
  const peak = memory(running.pid) ?? 0;
  await running.stop();
  return { perSecond: Math.round(timed.perSecond), peakMb: peak };
}

const rounds = Object.fromEntries(all.map((s) => [s.id, []]));
for (let i = 0; i < LOAD.rounds; i++) {
  // Taking turns, and who goes first moves on by one each round.
  for (let k = 0; k < all.length; k++) {
    const server = all[(i + k) % all.length];
    const r = await round(server);
    rounds[server.id].push(r);
    console.log(`  round ${i + 1}, ${server.name}: p50 ${r.p50.toFixed(2)} ms, p99 ${r.p99.toFixed(2)} ms, slowest ${r.max.toFixed(2)} ms, ${r.peakMb.toFixed(0)} MB`);
  }
}
const results = [];
for (const server of all) {
  const mine = rounds[server.id];
  const most = await capacity(server);
  results.push({
    id: server.id,
    name: server.name,
    // The middle round's for the times, so one bad moment of the machine's doesn't decide
    // it; the most of any round for memory, and the slowest request of all.
    p50: median(mine.map((r) => r.p50)),
    p99: median(mine.map((r) => r.p99)),
    max: Math.max(...mine.map((r) => r.max)),
    // The 99.9% mark and the slowest request, each the middle round's: the slowest of
    // all is one request of fifty thousand, and one round's accident.
    p999: median(mine.map((r) => r.p999)),
    maxMiddle: median(mine.map((r) => r.max)),
    peakMb: Math.max(...mine.map((r) => r.peakMb)),
    atRestMb: median(mine.map((r) => r.atRestMb)),
    cpuPercent: mine.some((r) => r.cpuPercent === null) ? null : median(mine.map((r) => r.cpuPercent)),
    capacity: most.perSecond,
    capacityPeakMb: most.peakMb,
    rounds: mine,
  });
}

// -------------------------------------------------------------------------------- report

const by = Object.fromEntries(results.map((r) => [r.id, r]));
const ratio = (a, b) => a / Math.max(b, 1e-9);
// The bar is against the TypeScript version compiled to JavaScript first (decision 0080).
const bar = {
  against: "typescript-compiled",
  p99: { limit: 1.25, ratio: ratio(by.cairn.p99, by["typescript-compiled"].p99) },
  memory: { limit: 1, ratio: ratio(by.cairn.peakMb, by["typescript-compiled"].peakMb) },
  // Beside it, and no bar: the same two against TypeScript started from its source, which
  // is what decision 0079 measured against until 14 December 2026.
  fromSource: {
    p99: ratio(by.cairn.p99, by.typescript.p99),
    memory: ratio(by.cairn.peakMb, by.typescript.peakMb),
  },
  rust: { p99: ratio(by.cairn.p99, by.rust.p99), memory: ratio(by.cairn.peakMb, by.rust.peakMb) },
};
const pad = (s, n) => String(s).padEnd(n);
console.log(`\n${pad("", 26)}${pad("half under", 12)}${pad("99% under", 12)}${pad("slowest", 12)}${pad("peak memory", 13)}${pad("at rest", 10)}${pad("processor", 11)}can do`);
for (const r of results) {
  const cpu = r.cpuPercent === null ? "—" : `${r.cpuPercent.toFixed(0)}%`;
  console.log(`${pad(r.name, 26)}${pad(`${r.p50.toFixed(2)} ms`, 12)}${pad(`${r.p99.toFixed(2)} ms`, 12)}${pad(`${r.max.toFixed(2)} ms`, 12)}${pad(`${r.peakMb.toFixed(1)} MB`, 13)}${pad(`${r.atRestMb.toFixed(1)} MB`, 10)}${pad(cpu, 11)}${r.capacity} a second`);
}
const verdict = (x) => `${x.ratio.toFixed(2)}× TypeScript's (${x.ratio <= x.limit ? "within" : "over"} the bar of ${x.limit}×)`;
console.log(`\nAgainst TypeScript compiled to JavaScript first (the bar, decision 0080): Cairn's slowest 1% is ${verdict(bar.p99)}, and its peak memory ${verdict(bar.memory)}.`);
console.log(`Against TypeScript started from its source, with Node's type stripper in its process: ${bar.fromSource.p99.toFixed(2)}× on the slowest 1% and ${bar.fromSource.memory.toFixed(2)}× on memory.`);
console.log(`Against Rust, built natively: ${bar.rust.p99.toFixed(1)}× on the slowest 1% and ${bar.rust.memory.toFixed(0)}× on memory.`);
const cpu = cpus()[0]?.model ?? null;
console.log(`${LOAD.rate} requests a second over ${LOAD.connections} connections for ${LOAD.seconds} s after ${LOAD.warmup} s of warm-up, ${LOAD.rounds} round${LOAD.rounds === 1 ? "" : "s"} taking turns, on ${cpu ?? "an unknown CPU"}, Node ${process.versions.node}, ${wasmOpt ? "with" : "without"} wasm-opt.`);
if (args.quick) console.log("A quick run: it shows the pieces work, and its numbers mean little.");

// What each ships (decision 0065). Cairn's module and its loader, and TypeScript's source,
// need Node beside them; Rust's is the whole program.
const sizes = {
  cairnWasm: statSync(join(OUT, "service.wasm")).size,
  cairnLoader: statSync(join(OUT, "service.mjs")).size,
  typescript: statSync(join(DIR, "service.ts")).size,
  rust: statSync(join(rustTarget, "release", "cairn-bench-serve")).size,
};
const kb = (n) => `${(n / 1024).toFixed(n < 102400 ? 1 : 0)} KB`;
console.log(`Shipped: Cairn ${kb(sizes.cairnWasm + sizes.cairnLoader)} (a module of ${kb(sizes.cairnWasm)} and a loader of ${kb(sizes.cairnLoader)}) and TypeScript ${kb(sizes.typescript)} of source, each beside Node; Rust ${kb(sizes.rust)}, the whole program.`);

// Building each from nothing (decision 0065): Cairn's compiler on the one file, the middle
// of five; cargo on the Rust crate and everything it depends on, already downloaded, into
// an empty folder, held to four jobs.
let build = null;
if (args.cold) {
  const timed = (command, argv, options) => {
    const began = performance.now();
    built("a cold build", command, argv, options);
    return performance.now() - began;
  };
  const cairnMs = median(Array.from({ length: 5 }, (_, i) => timed(args.cairn, ["build", "--release", join(DIR, "service.crn"), "-o", join(OUT, `cold-${i}.wasm`)])));
  const rustSeconds = timed("cargo", ["build", "--release", "--locked", "--offline", "--quiet", "--manifest-path", join(DIR, "rust", "Cargo.toml"), "--target-dir", join(OUT, "cold")], { env: { ...process.env, CARGO_BUILD_JOBS: "4" } }) / 1000;
  build = { cairnMs: Math.round(cairnMs), rustSeconds: Math.round(rustSeconds), rustJobs: 4 };
  console.log(`Built from nothing: Cairn in ${build.cairnMs} ms, Rust in ${build.rustSeconds} s (cargo, four jobs, its dependencies already downloaded).`);
}

if (args.json) {
  const report = {
    date: new Date().toLocaleDateString("en-CA"),
    quick: args.quick,
    compiler,
    node: process.versions.node,
    v8: process.versions.v8,
    rustc,
    cpu,
    cores: cpus().length,
    memoryGb: Math.round(totalmem() / 2 ** 30),
    platform: `${process.platform} ${process.arch}`,
    wasmOpt,
    load: { ...LOAD, requests: BODIES.length, smallest: Math.min(...BODIES.map((b) => b.length)), largest: Math.max(...BODIES.map((b) => b.length)) },
    bytes: sizes,
    build,
    cairnStartedWith,
    bar,
    results,
  };
  try {
    writeFileSync(args.json, JSON.stringify(report, null, 1) + "\n");
  } catch (error) {
    fail(`couldn't write ${args.json}: ${error.message}`);
  }
}
process.exit(0);
