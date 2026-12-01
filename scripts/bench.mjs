// Runs the benchmarks in bench/ (decision 0011, decision 0027):
//
//   node scripts/bench.mjs [--cairn target/release/cairn] [--baseline <older cairn>]
//                          [--check] [--require-all] [--quick] [--only <id>] [--json <file>]
//
// Each benchmark is the same program in Cairn, TypeScript and Rust. Cairn and Rust are
// compiled to WebAssembly and run in this Node's engine; TypeScript runs as JavaScript in
// the same engine. Every version returns one number for the work it did, and they have to
// agree before anything is timed.
//
// --baseline builds the Cairn programs with an older compiler too (CI passes the newest
// release). --check then fails if today's compiler makes a program more than 10% slower
// than that one did, measured side by side in this same run, so the machine's speed
// doesn't matter. A commit since that release with a line `Bench-slower(<id>): <why>`
// turns the failure for that benchmark into a warning.
//
// --require-all fails if a language couldn't be built or run (no Rust target, a Node too
// old for TypeScript); without it the run goes on and says what it left out.

import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { cpus, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const SELF = fileURLToPath(import.meta.url);
const ROOT = resolve(dirname(SELF), "..");

/** The benchmarks: the folder in bench/, the file stem, and the size each version is given. */
const BENCHMARKS = [
  {
    id: "bfs", file: "bfs", title: "Shortest paths on a grid", measures: "allocation, records, sets and a queue",
    size: 600, unit: "a 600 × 600 grid with random walls",
    note: "Cairn and Rust keep the visited cells themselves in the set, compared by value. JavaScript's Set compares objects by identity, so the TypeScript version keeps each cell's number instead, which is the faster thing to hash.",
  },
  {
    id: "json", file: "json", title: "Parsing JSON by hand", measures: "strings, recursion and enums",
    size: 10000, unit: "10,000 objects (about 1.2 MB of text)",
    note: "The same recursive parser in each language, not the built-in JSON.parse. Cairn has no way yet to read one character without making a string of it, which is most of its time here.",
  },
  {
    id: "prompts", file: "prompts", title: "Building prompts and reading replies", measures: "string methods, most of them the host's",
    size: 40000, unit: "40,000 prompts and replies",
    note: "Cairn's strings are the engine's own, so trimming, splitting and searching are calls to the same functions TypeScript uses. Rust does them itself, on bytes.",
  },
  {
    id: "startup", file: "hello", title: "Start-up of hello world", measures: "compiling the module, starting it and printing one line",
    unit: "a module already in memory, different bytes each time so nothing is reused",
    note: "There's no TypeScript version: a script has no module to compile, so it would time something else. In a browser the download comes first, and isn't measured here.",
  },
];

// How much slower than the baseline fails --check.
const LIMIT = 1.1;
// Differences smaller than this (in milliseconds) are below what a run can tell apart.
const FLOOR_MS = 0.02;

const USAGE = "Usage: node scripts/bench.mjs [--cairn <compiler>] [--baseline <older compiler>] [--check] [--require-all] [--quick] [--only <id>] [--json <file>]";

function fail(message, code = 2) {
  console.error(`error: ${message}`);
  process.exit(code);
}

function parseArgs(argv) {
  const args = { cairn: join(ROOT, "target", "release", "cairn"), baseline: null, check: false, requireAll: false, quick: false, only: null, json: null };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--help" || a === "-h") {
      console.log(USAGE);
      process.exit(0);
    } else if (a === "--check") args.check = true;
    else if (a === "--quick") args.quick = true;
    else if (a === "--require-all") args.requireAll = true;
    else if (["--cairn", "--baseline", "--json", "--only"].includes(a)) {
      const value = argv[++i];
      if (!value || value.startsWith("--")) fail(`${a} needs a value. ${USAGE}`);
      args[a.slice(2)] = a === "--only" ? value : resolve(value);
    } else fail(`unknown option ${a}. ${USAGE}`);
  }
  if (args.check && !args.baseline) fail("--check needs --baseline: the compiler to compare with");
  if (args.only && !BENCHMARKS.some((b) => b.id === args.only)) fail(`no benchmark called ${args.only}: there are ${BENCHMARKS.map((b) => b.id).join(", ")}`);
  return args;
}

const args = parseArgs(process.argv.slice(2));
for (const [what, bin] of [["compiler", args.cairn], ["baseline compiler", args.baseline]]) {
  if (bin && !existsSync(bin)) fail(`no ${what} at ${bin}${what === "compiler" ? ": build it with `cargo build --release -p cairn`, or pass --cairn" : ""}`);
}
function version(bin) {
  const r = spawnSync(bin, ["--version"], { encoding: "utf8" });
  const said = (r.stdout ?? "").trim();
  if (r.status !== 0 || !/^cairn \S/.test(said)) fail(`${bin} isn't a Cairn compiler: \`--version\` said ${JSON.stringify(said || String(r.error ?? r.stderr).trim())}`);
  return said;
}
const versions = { cairn: version(args.cairn), baseline: args.baseline ? version(args.baseline) : null };

// Everything is built into a folder of this run's own: nothing left by an earlier run can
// be timed by mistake, and two runs at once don't meet.
const OUT = mkdtempSync(join(tmpdir(), "cairn-bench-"));
process.on("exit", () => rmSync(OUT, { recursive: true, force: true }));

// ------------------------------------------------------------------------------ excuses

let commitLog;
/**
 * The line that allows this benchmark to be slower (or to go unchecked), if a commit
 * since the baseline's release has one: `Bench-slower(<id>): <why>`.
 */
function excuseFor(id) {
  if (commitLog === undefined) {
    commitLog = "";
    try {
      const tag = `v${(versions.baseline ?? "").replace(/^cairn /, "")}`;
      const known = spawnSync("git", ["rev-parse", "--verify", "--quiet", `${tag}^{commit}`], { cwd: ROOT }).status === 0;
      const from = known ? tag : execFileSync("git", ["describe", "--tags", "--abbrev=0", "--match", "v[0-9]*"], { cwd: ROOT, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
      commitLog = execFileSync("git", ["log", `${from}..HEAD`, "--format=%B"], { cwd: ROOT, encoding: "utf8" });
    } catch {
      // No tags or no git: nothing can excuse it.
    }
  }
  return commitLog.split("\n").find((l) => l.startsWith(`Bench-slower(${id}):`) && l.slice(l.indexOf(":") + 1).trim());
}
const warn = (text) => {
  console.log(`\n${text}`);
  if (process.env.GITHUB_ACTIONS) console.log(`::warning::${text.replace(/\n/g, "%0A")}`);
};

// ----------------------------------------------------------------------------- building

const wasmOpt = spawnSync("wasm-opt", ["--version"], { encoding: "utf8" }).status === 0;

/** Builds a Cairn program with one compiler. Returns { wasm, loader, bytes, loaderBytes }, or { skipped }. */
function buildCairn(cairn, source, name) {
  const wasm = join(OUT, `${name}.wasm`);
  const r = spawnSync(cairn, ["build", "--release", source, "-o", wasm], { encoding: "utf8" });
  if (r.status !== 0 || !existsSync(wasm)) return { skipped: (r.stderr || r.stdout || String(r.error)).trim().split("\n")[0] || "it wrote no module" };
  const loader = wasm.replace(/\.wasm$/, ".mjs");
  return { wasm, loader, bytes: statSync(wasm).size, loaderBytes: statSync(loader).size };
}

let rustProblem;
/** Builds a Rust program to WebAssembly, as small and fast as rustc makes it. Returns { wasm, bytes }, or { skipped }. */
function buildRust(source, name) {
  if (rustProblem) return { skipped: rustProblem };
  const wasm = join(OUT, `${name}.wasm`);
  const r = spawnSync("rustc", ["--edition", "2021", "--target", "wasm32-unknown-unknown", "-C", "opt-level=3", "-C", "codegen-units=1", "-C", "lto=fat", "-C", "panic=abort", "-C", "strip=symbols", "--crate-type", "cdylib", "-o", wasm, source], { encoding: "utf8" });
  if (r.error) return { skipped: (rustProblem = "rustc isn't installed") };
  if (r.status !== 0) {
    if (/wasm32-unknown-unknown/.test(r.stderr) && /target may not be installed|can't find crate/.test(r.stderr)) {
      return { skipped: (rustProblem = "Rust's wasm32-unknown-unknown target isn't installed") };
    }
    fail(`${source} didn't compile:\n${r.stderr}`);
  }
  // The same last step Cairn's own release builds get, when the tool is there.
  if (wasmOpt) {
    const o = spawnSync("wasm-opt", ["-O3", "--all-features", wasm, "-o", wasm], { encoding: "utf8" });
    if (o.status !== 0) fail(`wasm-opt failed on ${wasm}:\n${o.stderr}`);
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
async function loadTypeScript(source, size) {
  try {
    const { run } = await import(pathToFileURL(source).href);
    return () => BigInt(run(size));
  } catch (error) {
    // Node runs TypeScript itself from version 22.18. Only "I don't know this kind of
    // file" means it can't; anything else is a broken program, and that's an error.
    if (error?.code === "ERR_UNKNOWN_FILE_EXTENSION") return { skipped: `Node ${process.versions.node} can't run TypeScript (it needs 22.18 or later)` };
    fail(`${source} didn't load:\n${error?.stack ?? error}`);
  }
}

/**
 * A module's bytes with a section of padding added that's different on every call, so the
 * engine compiles it afresh and can't hand back code it kept from the last time.
 */
function uniqueBytes(bytes) {
  let stamp = 0;
  return () => {
    stamp += 1;
    // A custom section: id 0, length 5, name "u" (length 1), then three bytes of counter.
    const extra = Uint8Array.of(0, 5, 1, 0x75, stamp & 255, (stamp >> 8) & 255, (stamp >> 16) & 255);
    const out = new Uint8Array(bytes.length + extra.length);
    out.set(bytes);
    out.set(extra, bytes.length);
    return out;
  };
}

// ------------------------------------------------------------------------------- timing

const now = () => performance.now();
const median = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length % 2 ? s[(s.length - 1) / 2] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2;
};

/**
 * Times several versions of one piece of work, taking turns: one call each per round, so
 * whatever else the machine is doing falls on all of them alike. Who goes first moves on
 * by one each round, so no version always runs after the same neighbour. `runs` maps a
 * name to a function, which may be async. Returns name → { min, median, samples }.
 */
async function race(runs, rounds, warmups) {
  const names = Object.keys(runs);
  for (let i = 0; i < warmups; i++) for (const n of names) await runs[n]();
  const samples = Object.fromEntries(names.map((n) => [n, []]));
  for (let i = 0; i < rounds; i++) {
    for (let k = 0; k < names.length; k++) {
      const n = names[(i + k) % names.length];
      const start = now();
      await runs[n]();
      samples[n].push(now() - start);
    }
  }
  return Object.fromEntries(names.map((n) => [n, { min: Math.min(...samples[n]), median: median(samples[n]), samples: rounds }]));
}

// --------------------------------------------------------------------------- measuring

const rounds = args.quick ? 5 : 15;
const notes = new Set();

async function measure(b) {
  const dir = join(ROOT, "bench", b.id);
  const cairn = buildCairn(args.cairn, join(dir, `${b.file}.crn`), `${b.id}.cairn`);
  if (cairn.skipped) fail(`bench/${b.id}/${b.file}.crn didn't build: ${cairn.skipped}`);
  const base = args.baseline ? buildCairn(args.baseline, join(dir, `${b.file}.crn`), `${b.id}.base`) : null;
  const rust = buildRust(join(dir, `${b.file}.rs`), `${b.id}.rust`);

  const startup = b.id === "startup";
  const runs = {}, skipped = {};
  // What each version ships: Cairn's module needs its loader beside it; Rust's is whole.
  const bytes = { cairn: cairn.bytes + cairn.loaderBytes, cairnWasm: cairn.bytes, cairnLoader: cairn.loaderBytes };
  let answer = null;
  if (startup) {
    // From bytes in memory to the line printed, a fresh module each time.
    const starter = async (built) => {
      const { instantiate } = await import(pathToFileURL(built.loader).href);
      const fresh = uniqueBytes(readFileSync(built.wasm));
      return async (output = quiet) => {
        const { exports } = await instantiate({ bytes: fresh(), output });
        exports.main();
      };
    };
    runs.cairn = await starter(cairn);
    if (base && !base.skipped) runs.baseline = await starter(base);
    if (!rust.skipped) {
      const fresh = uniqueBytes(readFileSync(rust.wasm));
      const text = new TextDecoder();
      runs.rust = async (output = quiet) => {
        let memory;
        const { instance } = await WebAssembly.instantiate(fresh(), { host: { print: (at, length) => output.print(text.decode(new Uint8Array(memory.buffer, at, length))) } });
        memory = instance.exports.memory;
        instance.exports.run();
      };
    }
    // Here the answer is what gets printed.
    const said = {};
    for (const [name, run] of Object.entries(runs)) {
      let printed = "";
      await run({ print: (s) => (printed += s + "\n"), write: (s) => (printed += s), flush() {} });
      said[name] = printed;
    }
    if (new Set(Object.values(said)).size !== 1 || !said.cairn.includes("Hello")) fail(`startup: the versions don't print the same thing: ${JSON.stringify(said)}`);
    answer = said.cairn.trim();
    skipped.typescript = "start-up has no TypeScript version";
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
    answer = [...distinct][0];
  }
  if (rust.skipped) skipped.rust = rust.skipped;
  else bytes.rust = rust.bytes;
  if (base?.skipped) skipped.baseline = `the baseline compiler didn't build it (${base.skipped})`;

  const missing = Object.entries(skipped).filter(([name]) => !(startup && name === "typescript"));
  for (const [, why] of missing) notes.add(why);
  if (args.requireAll && missing.some(([name]) => name !== "baseline")) fail(`${b.id}: ${missing.map(([, why]) => why).join("; ")} (and --require-all was given)`);
  // A guard with nothing to compare with would pass whatever happened.
  if (args.check && skipped.baseline) {
    const excuse = excuseFor(b.id);
    if (!excuse) fail(`${b.id}: ${skipped.baseline}, so there is nothing to check against. If the benchmark is new or changed, say so in a commit message, on a line like \`Bench-slower(${b.id}): <why>\`.`, 1);
    warn(`${b.id} isn't checked: ${skipped.baseline}. Allowed by a commit:\n    ${excuse}`);
  }

  const times = await race(runs, startup ? rounds * 4 : rounds, startup ? 8 : 3);
  return { id: b.id, title: b.title, measures: b.measures, unit: b.unit, note: b.note, answer, times, bytes, skipped };
}

/** The same benchmark in a process of its own: a fresh engine, in case this one got stuck slow. */
function measureApart(b) {
  const path = join(OUT, `again-${b.id}.json`);
  const argv = [SELF, "--cairn", args.cairn, "--baseline", args.baseline, "--only", b.id, "--json", path, ...(args.quick ? ["--quick"] : [])];
  const r = spawnSync(process.execPath, argv, { encoding: "utf8" });
  if (r.status !== 0) fail(`measuring ${b.id} again failed:\n${r.stderr || r.stdout}`);
  return JSON.parse(readFileSync(path, "utf8")).results[0].times;
}

const slower = (t) => t.baseline && t.cairn.min > t.baseline.min * LIMIT && t.cairn.min - t.baseline.min > FLOOR_MS;
const results = [];
const regressions = [];
for (const b of BENCHMARKS) {
  if (args.only && b.id !== args.only) continue;
  const result = await measure(b);
  // Slower than the baseline? Measure again before believing it, twice at most, each time
  // in a fresh process. It has to be slower every time: noise only ever adds time, so one
  // clean run is the truth, and a real slowdown shows in all three.
  let confirmed = args.check && slower(result.times);
  for (let again = 0; again < 2 && confirmed; again++) {
    const retry = measureApart(b);
    if (!slower(retry)) {
      confirmed = false;
      result.times = retry;
    }
  }
  if (slower(result.times)) regressions.push({ id: b.id, now: result.times.cairn.min, before: result.times.baseline.min });
  results.push(result);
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
const cpu = cpus()[0]?.model ?? null;
console.log(`\nBest of ${rounds} runs each (start-up: ${rounds * 4}), taking turns, on ${cpu ?? "an unknown CPU"}, Node ${process.versions.node}, ${wasmOpt ? "with" : "without"} wasm-opt.`);
console.log(`Compiler: ${versions.cairn}${versions.baseline ? `; baseline: ${versions.baseline}` : ""}.`);
for (const n of notes) console.log(`Left out: ${n}.`);

if (args.json) {
  const report = { compiler: versions.cairn, baseline: versions.baseline, node: process.versions.node, v8: process.versions.v8, cpu, platform: `${process.platform} ${process.arch}`, wasmOpt, rounds, startupRounds: rounds * 4, results };
  try {
    writeFileSync(args.json, JSON.stringify(report, null, 1) + "\n");
  } catch (error) {
    fail(`couldn't write ${args.json}: ${error.message}`);
  }
}

if (regressions.length) {
  const percent = (r) => `${Math.floor((r.now / r.before - 1) * 100)}%`;
  const line = (r) => `  ${r.id}: ${r.now.toFixed(2)} ms now, ${r.before.toFixed(2)} ms with the baseline (${percent(r)} slower)`;
  // A slowdown someone chose says so, for that benchmark, in a commit since the baseline.
  const excuse = (r) => excuseFor(r.id);
  const excused = regressions.filter(excuse), unexcused = regressions.filter((r) => !excuse(r));
  const over = `by more than ${Math.round((LIMIT - 1) * 100)}%`;
  if (excused.length) {
    warn(`Slower than the baseline ${over}, and allowed by a commit:\n${excused.map((r) => `${line(r)}\n    ${excuse(r)}`).join("\n")}`);
  }
  if (unexcused.length) {
    const text = `slower than the baseline ${over}:\n${unexcused.map(line).join("\n")}`;
    if (!args.check) console.log(`\nNote: ${text}`);
    else {
      console.error(`\nerror: ${text}\nIf that's a price worth paying, say why in a commit message, on a line like \`Bench-slower(${unexcused[0].id}): <why>\`.`);
      process.exit(1);
    }
  }
}
