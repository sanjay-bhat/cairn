// Runs the benchmarks in bench/ (decision 0011, decision 0027):
//
//   node scripts/bench.mjs [--cairn target/release/cairn] [--baseline <older cairn>]
//                          [--check] [--quick] [--json results.json]
//
// Each benchmark is the same program in Cairn, TypeScript and Rust. Cairn and Rust are
// compiled to WebAssembly and run in this Node's engine; TypeScript runs as JavaScript in
// the same engine. Every version returns one number for the work it did, and they have to
// agree before anything is timed.
//
// --baseline builds the Cairn programs with an older compiler too (CI passes the newest
// release). --check then fails if today's compiler makes a program more than 10% slower
// than that one did, measured side by side in this same run, so the machine's speed
// doesn't matter. A commit since the last release with a `Bench-slower: <why>` line turns
// that failure into a warning.

import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { cpus } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const OUT = join(ROOT, "target", "bench");

/** The benchmarks: the folder in bench/, the file stem, and the size each version is given. */
const BENCHMARKS = [
  { id: "bfs", file: "bfs", title: "Shortest paths on a grid", measures: "allocation, records, sets and a queue", size: 600, unit: "a 600 × 600 grid" },
  { id: "json", file: "json", title: "Parsing JSON by hand", measures: "strings, recursion and enums", size: 10000, unit: "10,000 objects (about 1.2 MB of text)" },
  { id: "prompts", file: "prompts", title: "Building prompts and reading replies", measures: "string methods, most of them the host's", size: 40000, unit: "40,000 prompts and replies" },
];
const STARTUP = { id: "startup", file: "hello", title: "Start-up of hello world", measures: "compiling the module, starting it and printing", unit: "from the module's bytes to the first line printed" };

// How much slower than the baseline fails --check.
const LIMIT = 1.1;
// Differences smaller than this (in milliseconds) are below what a run can tell apart.
const FLOOR_MS = 0.15;

function parseArgs(argv) {
  const args = { cairn: join(ROOT, "target", "release", "cairn"), baseline: null, check: false, quick: false, json: null };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--check") args.check = true;
    else if (a === "--quick") args.quick = true;
    else if (a === "--cairn" || a === "--baseline" || a === "--json") {
      const value = argv[++i];
      if (!value) fail(`${a} needs a path`);
      args[a.slice(2)] = resolve(value);
    } else fail(`unknown option ${a}`);
  }
  return args;
}

function fail(message) {
  console.error(`error: ${message}`);
  process.exit(2);
}

// ----------------------------------------------------------------------------- building

/** Builds a Cairn program with one compiler. Returns { wasm, loader, bytes }, or { skipped }. */
function buildCairn(cairn, source, name) {
  const wasm = join(OUT, `${name}.wasm`);
  const r = spawnSync(cairn, ["build", "--release", source, "-o", wasm], { encoding: "utf8" });
  if (r.status !== 0) return { skipped: (r.stderr || r.stdout || String(r.error)).trim().split("\n")[0] };
  return { wasm, loader: wasm.replace(/\.wasm$/, ".mjs"), bytes: statSync(wasm).size };
}

let rustProblem;
/** Builds a Rust program to WebAssembly. Returns { wasm, bytes }, or { skipped }. */
function buildRust(source, name) {
  if (rustProblem) return { skipped: rustProblem };
  const wasm = join(OUT, `${name}.wasm`);
  const r = spawnSync("rustc", ["--edition", "2021", "--target", "wasm32-unknown-unknown", "-C", "opt-level=3", "-C", "panic=abort", "-C", "strip=symbols", "--crate-type", "cdylib", "-o", wasm, source], { encoding: "utf8" });
  if (r.error) return { skipped: (rustProblem = "rustc isn't installed") };
  if (r.status !== 0) {
    if (/wasm32-unknown-unknown/.test(r.stderr) && /target may not be installed|can't find crate/.test(r.stderr)) {
      return { skipped: (rustProblem = "Rust's wasm32-unknown-unknown target isn't installed") };
    }
    fail(`${source} didn't compile:\n${r.stderr}`);
  }
  return { wasm, bytes: statSync(wasm).size };
}

// ------------------------------------------------------------------------------ loading

const quiet = { print() {}, write() {}, flush() {} };

/** A function that does the benchmark's work once and returns its answer as a BigInt. */
async function loadCairn(built, size) {
  const { instantiate } = await import(pathToFileURL(built.loader).href);
  const { exports } = await instantiate({ output: quiet });
  return () => BigInt(exports.Run(size));
}
async function loadRust(built, size) {
  const { instance } = await WebAssembly.instantiate(readFileSync(built.wasm), {});
  return () => BigInt(instance.exports.run(size));
}
let tsProblem;
async function loadTypeScript(source, size) {
  if (tsProblem) return { skipped: tsProblem };
  try {
    const { run } = await import(pathToFileURL(source).href);
    return () => BigInt(run(size));
  } catch (error) {
    // Node runs TypeScript itself from version 22.18; older ones can't.
    return { skipped: (tsProblem = `this Node can't run TypeScript (${error.code ?? error.message})`) };
  }
}

// ------------------------------------------------------------------------------- timing

const now = () => performance.now();
const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length % 2 ? s[(s.length - 1) / 2] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2;
};

/**
 * Times several versions of one piece of work, taking turns: one call each per round, so
 * whatever else the machine is doing falls on all of them alike. `runs` maps a name to a
 * function, which may be async. Returns name → { min, median, samples }.
 */
async function race(runs, rounds, warmups) {
  const names = Object.keys(runs);
  for (let i = 0; i < warmups; i++) for (const n of names) await runs[n]();
  const samples = Object.fromEntries(names.map((n) => [n, []]));
  for (let i = 0; i < rounds; i++) {
    for (const n of names) {
      const start = now();
      await runs[n]();
      samples[n].push(now() - start);
    }
  }
  return Object.fromEntries(names.map((n) => [n, { min: Math.min(...samples[n]), median: median(samples[n]), samples: rounds }]));
}

// --------------------------------------------------------------------------- the program

const args = parseArgs(process.argv.slice(2));
if (!existsSync(args.cairn)) fail(`no compiler at ${args.cairn}: build it with \`cargo build --release -p cairn\`, or pass --cairn`);
if (args.baseline && !existsSync(args.baseline)) fail(`no baseline compiler at ${args.baseline}`);
mkdirSync(OUT, { recursive: true });

const rounds = args.quick ? 5 : 15;
const version = (bin) => execFileSync(bin, ["--version"], { encoding: "utf8" }).trim();
const results = [];
const notes = new Set();
const regressions = [];

/** Measures one benchmark. `again` > 0 when it's being repeated to confirm a slowdown. */
async function measure(b) {
  const dir = join(ROOT, "bench", b.id);
  const cairn = buildCairn(args.cairn, join(dir, `${b.file}.crn`), `${b.id}.cairn`);
  if (cairn.skipped) fail(`bench/${b.id}/${b.file}.crn didn't build: ${cairn.skipped}`);
  const base = args.baseline ? buildCairn(args.baseline, join(dir, `${b.file}.crn`), `${b.id}.base`) : null;
  const rust = buildRust(join(dir, `${b.file}.rs`), `${b.id}.rust`);

  const runs = {}, sizes = { cairn: cairn.bytes }, skipped = {};
  if (b.id === "startup") {
    // From bytes to output, a fresh module each time. Each compiler's own loader is used.
    const starter = async (built) => {
      const { instantiate } = await import(pathToFileURL(built.loader).href);
      return async () => {
        const { exports } = await instantiate({ output: quiet });
        exports.main();
      };
    };
    runs.cairn = await starter(cairn);
    if (base && !base.skipped) runs.baseline = await starter(base);
    if (!rust.skipped) {
      const bytes = readFileSync(rust.wasm);
      runs.rust = async () => {
        const { instance } = await WebAssembly.instantiate(bytes, { host: { print() {} } });
        instance.exports.run();
      };
    }
    skipped.typescript = "there is no module to start: it would time Node reading a file";
  } else {
    runs.cairn = await loadCairn(cairn, b.size);
    if (base && !base.skipped) runs.baseline = await loadCairn(base, b.size);
    if (!rust.skipped) runs.rust = await loadRust(rust, b.size);
    const ts = await loadTypeScript(join(dir, `${b.file}.ts`), b.size);
    if (typeof ts === "function") runs.typescript = ts;
    else skipped.typescript = ts.skipped;
    // The same work everywhere, or the times mean nothing.
    const answers = {};
    for (const [name, run] of Object.entries(runs)) answers[name] = String(await run());
    const distinct = new Set(Object.values(answers));
    if (distinct.size !== 1) fail(`${b.id}: the versions disagree about the answer: ${JSON.stringify(answers)}`);
    b.answer = [...distinct][0];
  }
  if (rust.skipped) skipped.rust = rust.skipped;
  else sizes.rust = rust.bytes;
  if (base?.skipped) skipped.baseline = base.skipped;
  for (const why of Object.values(skipped)) notes.add(why);

  const startup = b.id === "startup";
  const times = await race(runs, startup ? rounds * 4 : rounds, startup ? 5 : 2);
  return { times, sizes, skipped };
}

for (const b of [...BENCHMARKS, STARTUP]) {
  let { times, sizes, skipped } = await measure(b);
  // Slower than the baseline? Measure again before believing it: twice more at most, and
  // the best showing counts, since noise only ever makes a run slower.
  const slower = (t) => t.baseline && t.cairn.min > t.baseline.min * LIMIT && t.cairn.min - t.baseline.min > FLOOR_MS;
  for (let again = 0; again < 2 && args.check && slower(times); again++) {
    const retry = (await measure(b)).times;
    if (retry.cairn.min / retry.baseline.min < times.cairn.min / times.baseline.min) times = retry;
  }
  if (slower(times)) regressions.push({ id: b.id, now: times.cairn.min, before: times.baseline.min });
  results.push({ id: b.id, title: b.title, measures: b.measures, unit: b.unit, answer: b.answer ?? null, times, bytes: sizes, skipped });
}

// -------------------------------------------------------------------------------- report

const ms = (t) => (t === undefined ? "—" : t.min < 10 ? `${t.min.toFixed(2)} ms` : `${t.min.toFixed(1)} ms`);
const times = (t, by) => (t && by ? `${(t.min / by.min).toFixed(2)}×` : "—");
const pad = (s, n) => String(s).padEnd(n);
console.log(`${pad("Benchmark", 40)}${pad("Cairn", 12)}${pad("TypeScript", 12)}${pad("Rust (Wasm)", 13)}${pad("vs TS", 8)}${pad("vs Rust", 9)}${args.baseline ? "vs baseline" : ""}`);
for (const r of results) {
  const t = r.times;
  console.log(`${pad(r.title, 40)}${pad(ms(t.cairn), 12)}${pad(ms(t.typescript), 12)}${pad(ms(t.rust), 13)}${pad(times(t.cairn, t.typescript), 8)}${pad(times(t.cairn, t.rust), 9)}${args.baseline ? times(t.cairn, t.baseline) : ""}`);
}
console.log(`\nBest of ${rounds} runs each (start-up: ${rounds * 4}), taking turns, on ${cpus()[0]?.model ?? "an unknown CPU"}, Node ${process.versions.node}.`);
console.log(`Compiler: ${version(args.cairn)}${args.baseline ? `; baseline: ${version(args.baseline)}` : ""}.`);
for (const n of notes) console.log(`Left out: ${n}.`);

if (args.json) {
  writeFileSync(args.json, JSON.stringify({
    compiler: version(args.cairn),
    baseline: args.baseline ? version(args.baseline) : null,
    node: process.versions.node,
    v8: process.versions.v8,
    cpu: cpus()[0]?.model ?? null,
    platform: `${process.platform} ${process.arch}`,
    rounds,
    results,
  }, null, 1) + "\n");
}

if (args.check && !args.baseline) fail("--check needs --baseline: the compiler to compare with");
if (regressions.length) {
  const lines = regressions.map((r) => `  ${r.id}: ${r.now.toFixed(2)} ms now, ${r.before.toFixed(2)} ms with the baseline (${((r.now / r.before - 1) * 100).toFixed(0)}% slower)`).join("\n");
  // A slowdown someone chose says so in a commit since the last release.
  let excused = "";
  try {
    const last = execFileSync("git", ["describe", "--tags", "--abbrev=0", "--match", "v[0-9]*"], { cwd: ROOT, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
    const log = execFileSync("git", ["log", `${last}..HEAD`, "--format=%B"], { cwd: ROOT, encoding: "utf8" });
    excused = log.split("\n").find((l) => /^Bench-slower:\s*\S/.test(l)) ?? "";
  } catch {
    // No tags or no git: nothing can excuse it.
  }
  if (args.check && !excused) {
    console.error(`\nerror: slower than the baseline by more than ${Math.round((LIMIT - 1) * 100)}%:\n${lines}\nIf that's a price worth paying, say why in a commit message line starting \`Bench-slower:\`.`);
    process.exit(1);
  }
  console.log(`\n${args.check ? "Allowed" : "Note"}: slower than the baseline by more than ${Math.round((LIMIT - 1) * 100)}%:\n${lines}${excused ? `\n  ${excused}` : ""}`);
}
