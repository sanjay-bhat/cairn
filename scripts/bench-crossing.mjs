// Milestone 7's measurements (decisions 0065 and 0086), for the benchmarks page:
//
// - The compiler from npm beside the native one: `check` and `build` of a small project
//   (examples/12-shop) and a large one (the film recommender, which
//   scripts/fetch-films.sh puts in apps/films), each as the command a person types,
//   and the npm compiler's own time for a request once it is loaded.
// - What crossing costs (bench/crossing): a call with nothing, with a record, and with a
//   list of a thousand records, from TypeScript into Cairn (each value copied and checked)
//   and from Cairn into JavaScript through an `extern`, each beside the same call made
//   without crossing.
//
//   node scripts/bench-crossing.mjs [--cairn target/release/cairn] [--compiler <compiler.wasm>] [--quick] [--json <file>]
//
// `--compiler` is the compiler built for the browser, which the npm package carries; by
// default the package's own copy (node scripts/build-npm.mjs puts it there).

import { spawnSync } from "node:child_process";
import { appendFileSync, copyFileSync, cpSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { cpus, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const ROOT = resolve(import.meta.dirname, "..");
const arg = (name, fallback) => {
  const at = process.argv.indexOf(name);
  return at > 0 ? process.argv[at + 1] : fallback;
};
const cairn = resolve(arg("--cairn", join(ROOT, "target/release/cairn")));
const compilerWasm = resolve(arg("--compiler", join(ROOT, "npm/cairn-lang/compiler.wasm")));
const quick = process.argv.includes("--quick");
const jsonOut = arg("--json", null);
const runs = quick ? 3 : 7;

const work = mkdtempSync(join(tmpdir(), "cairn-crossing-"));
const best = (xs) => Math.min(...xs);
const median = (xs) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];
const now = () => performance.now();
// One command's wall time, best of `runs`, after one run nobody times.
const timed = (cmd, args, cwd) => {
  const once = () => {
    const start = now();
    const r = spawnSync(cmd, args, { cwd, encoding: "utf8" });
    if (r.status !== 0) throw new Error(`${cmd} ${args.join(" ")} failed in ${cwd}:\n${r.stdout}${r.stderr}`);
    return now() - start;
  };
  once();
  return best(Array.from({ length: runs }, once));
};

try {
  // The npm package, put together in a folder of its own around the compiler being timed.
  const pkg = join(work, "cairn-lang");
  cpSync(join(ROOT, "npm/cairn-lang"), pkg, { recursive: true, filter: (p) => !p.endsWith(".tgz") });
  copyFileSync(compilerWasm, join(pkg, "compiler.wasm"));
  copyFileSync(join(ROOT, "site/play/compiler.mjs"), join(pkg, "compiler.mjs"));
  const npmCli = join(pkg, "cli.mjs");

  // A large project: a megabyte of source, which is how the recommender had its films before a
  // program could read a file (decision 0132), so its times go on from the ones before.
  const compiledIn = (dir) => {
    const lines = readFileSync(join(dir, "data/films.tsv"), "utf8").trim().split("\n");
    const pieces = [];
    for (let i = 0; i < lines.length; i += 200) pieces.push(lines.slice(i, i + 200).join("\n"));
    writeFileSync(join(dir, "src/pieces.crn"), `${pieces.map((p, i) => `let Part${i} = """\n${p}\n""";\n`).join("\n")}\npublic List<string> Pieces() => [${pieces.map((_, i) => `Part${i}`).join(", ")}];\n`);
    appendFileSync(join(dir, "src/main.crn"), "Console.Print(Pieces().Count);\n");
  };

  // The compiler: each project in two copies, one for each command, since `build` writes
  // into the project.
  const projects = [
    { id: "shop", title: "examples/12-shop", from: "examples/12-shop" },
    { id: "films", title: "the film recommender, with its films compiled in", from: "apps/films", grow: compiledIn },
  ];
  const compile = [];
  for (const p of projects) {
    const [a, b] = ["native", "npm"].map((side) => {
      const dir = join(work, `${p.id}-${side}`);
      cpSync(join(ROOT, p.from), dir, { recursive: true });
      p.grow?.(dir);
      return dir;
    });
    const files = spawnSync("find", [a, "-name", "*.crn"], { encoding: "utf8" }).stdout.trim().split("\n");
    const lines = files.reduce((n, f) => n + readFileSync(f, "utf8").split("\n").length, 0);
    compile.push({
      id: p.id,
      title: p.title,
      files: files.length,
      lines,
      check: { native: timed(cairn, ["check"], a), npm: timed(process.execPath, [npmCli, "check"], b) },
      build: { native: timed(cairn, ["build", "src/main.crn"], a), npm: timed(process.execPath, [npmCli, "build", "src/main.crn"], b) },
    });
  }
  // What starting costs: Node and the compiler made ready, before any work.
  const startup = timed(process.execPath, [npmCli, "--version"], work);
  // Once loaded, the npm compiler's own time for one request: a check of the large project.
  const { loadCompiler } = await import(pathToFileURL(join(pkg, "compiler.mjs")).href);
  const { project } = await import(pathToFileURL(join(pkg, "project.mjs")).href);
  let start = now();
  const compiler = await loadCompiler(readFileSync(compilerWasm));
  const loaded = now() - start;
  const films = { command: "check", project: project(join(work, "films-npm"), (f) => f) };
  const warm = [];
  for (let i = 0; i < runs + 1; i++) {
    start = now();
    await compiler.request(films);
    warm.push(now() - start);
  }
  const inProcess = { load: loaded, first: warm[0], again: best(warm.slice(1)) };

  // Crossing: the benchmark built with the native compiler, loaded once, the module
  // `side` handed over as `extern`s bind it.
  const dir = join(work, "crossing");
  cpSync(join(ROOT, "bench/crossing"), dir, { recursive: true });
  const built = spawnSync(cairn, ["build", "crossing.crn"], { cwd: dir, encoding: "utf8" });
  if (built.status !== 0) throw new Error(`the crossing benchmark didn't build:\n${built.stderr}`);
  const side = {
    nothing: () => 0,
    echo: (line) => line,
    total: (lines) => {
      let t = 0;
      for (const l of lines) t += l.Qty * l.Cents;
      return t;
    },
  };
  const { instantiate } = await import(pathToFileURL(join(dir, "crossing.mjs")).href);
  const { functions: f } = await instantiate({ grant: ["Ffi"], modules: { side } });
  const line = { Item: "pen", Qty: 2, Cents: 120 };
  const lines = Array.from({ length: 1000 }, (_, i) => ({ Item: `item ${i}`, Qty: 1 + (i % 5), Cents: 100 + i }));
  // Nanoseconds a call, best of the rounds, each round `n` calls, after warming up.
  const perCall = (n, round) => {
    for (let i = 0; i < 3; i++) round(n);
    const times = Array.from({ length: runs * 2 }, () => {
      const s = now();
      round(n);
      return ((now() - s) * 1e6) / n;
    });
    return median(times.sort((a, b) => a - b).slice(0, Math.max(1, Math.ceil(times.length / 2))));
  };
  const loop = (call) => (n) => {
    let sum = 0;
    for (let i = 0; i < n; i++) sum += call();
    return sum;
  };
  const kinds = [
    { id: "nothing", title: "nothing", n: 200_000, small: 200_000 },
    { id: "record", title: "a record", n: 50_000, small: 50_000 },
    { id: "list", title: "a list of 1,000 records", n: 300, small: 3_000 },
  ];
  const into = {
    nothing: { cross: loop(() => f.Nothing()), stay: loop(() => side.nothing()) },
    record: { cross: loop(() => f.Echo(line).Qty), stay: loop(() => side.echo(line).Qty) },
    list: { cross: loop(() => (f.Total(lines) > 0 ? 1 : 0)), stay: loop(() => (side.total(lines) > 0 ? 1 : 0)) },
  };
  const out = {
    nothing: { cross: (n) => f.JsNothingTimes(n), stay: (n) => f.NothingTimes(n) },
    record: { cross: (n) => f.JsEchoTimes(line, n), stay: (n) => f.EchoTimes(line, n) },
    list: { cross: (n) => f.JsTotalTimes(lines, n), stay: (n) => f.TotalTimes(lines, n) },
  };
  const crossing = kinds.map((k) => ({
    id: k.id,
    title: k.title,
    // TypeScript calling Cairn, beside TypeScript calling the same thing in TypeScript.
    intoCairn: perCall(k.n, into[k.id].cross),
    withinTypeScript: perCall(k.small, into[k.id].stay),
    // Cairn calling JavaScript through an `extern`, beside Cairn calling it in Cairn.
    intoJavaScript: perCall(k.n, out[k.id].cross),
    withinCairn: perCall(k.small, out[k.id].stay),
  }));

  const result = {
    date: new Date().toISOString().slice(0, 10),
    cpu: cpus()[0]?.model ?? null,
    platform: `${process.platform}-${process.arch}`,
    node: process.versions.node,
    runs,
    compile,
    startup,
    inProcess,
    crossing,
  };
  const ms = (t) => (t < 10 ? `${t.toFixed(1)} ms` : `${Math.round(t)} ms`);
  const ns = (t) => (t < 1000 ? `${t.toFixed(t < 10 ? 1 : 0)} ns` : t < 1e6 ? `${(t / 1000).toFixed(1)} µs` : `${(t / 1e6).toFixed(2)} ms`);
  for (const c of compile) {
    console.log(`${c.title} (${c.files} files, ${c.lines} lines): check ${ms(c.check.native)} native, ${ms(c.check.npm)} npm; build ${ms(c.build.native)} native, ${ms(c.build.npm)} npm`);
  }
  console.log(`npm: ${ms(startup)} to start; loaded in-process ${ms(inProcess.load)}, a check of the films ${ms(inProcess.first)} the first time, ${ms(inProcess.again)} after`);
  for (const c of crossing) {
    console.log(`a call with ${c.title}: TypeScript → Cairn ${ns(c.intoCairn)} (within TypeScript ${ns(c.withinTypeScript)}); Cairn → JavaScript ${ns(c.intoJavaScript)} (within Cairn ${ns(c.withinCairn)})`);
  }
  if (jsonOut) writeFileSync(jsonOut, JSON.stringify(result, null, 2) + "\n");
} finally {
  rmSync(work, { recursive: true, force: true });
}
