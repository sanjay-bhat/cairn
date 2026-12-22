// The spike decision 0090 asked for before code mode's runner is promised on Cloudflare's
// workers, which also settles decision 0089's N-13: can a worker check, build and run a
// model's program, when the program is compiled inside the worker as bytes?
//
// It runs the pinned `workerd` (tests/hosts) with one worker that imports the compiler as a
// WebAssembly module (as a worker may), generates a server's tools, checks and builds a
// code-mode program counting its steps, and then tries three ways to run it: compiling the
// bytes with `WebAssembly.compile`, with `new WebAssembly.Module`, and handing them as a
// module to a worker made at run time through a worker loader (Cloudflare's Dynamic
// Workers), with its network cut off. It prints what each did, as JSON.
//
//   node scripts/build-npm.mjs && node scripts/spike-workerd.mjs [--check]
//
// With `--check` (CI's hosts job) it fails unless it finds what it found on 20 December 2026:
// the compiler loads as a module and builds the program, bytes can't be compiled, and the
// program runs in a loaded worker, taking the steps it takes on Node, with no network.

import { spawn } from "node:child_process";
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const workerd = join(root, "tests/hosts/node_modules/.bin/workerd");
if (!existsSync(workerd)) {
  console.error("spike: no workerd in tests/hosts: run `npm ci --ignore-scripts` there");
  process.exit(2);
}

const list = readFileSync(join(root, "tests/tools/tracker.json"), "utf8");
const program = `uses Tracker.SearchIssues, Tracker.AddLabel;

let found = (await Tracker.SearchIssues("open"))?;
var labelled = 0;
foreach (issue in found.Issues) {
    if (issue.Title.ToLower().Contains("crash") && !issue.Labels.Contains("bug")) {
        (await Tracker.AddLabel(issue.Id, "bug"))?;
        labelled += 1;
    }
}
Console.Print($"Labelled {labelled} of {found.Total} open issues.");
`;

// The worker made at run time: the program as a module, the loader, and the stand-in tools.
const run = `import program from "./program.wasm";
import { instantiate } from "./loader.js";
import * as tools from "./tools.js";

export default {
  async fetch() {
    let printed = "";
    const output = { print: (s) => (printed += s + "\\n"), write: (s) => (printed += s), flush() {} };
    let outbound;
    try {
      await fetch("https://example.com/");
      outbound = "reached the network";
    } catch (e) {
      outbound = "refused: " + e.message;
    }
    try {
      const made = await instantiate({ module: program, output, modules: new Map([["tools:tracker", tools]]), grant: ["Tool"], steps: 1000 });
      await made.call("main");
      return Response.json({ outcome: "finished", printed, steps: made.stepsTaken(), outbound });
    } catch (e) {
      return Response.json({ outcome: "threw", message: String(e && e.message), printed, outbound });
    }
  },
};
`;

const standIn = readFileSync(join(root, "tests/tools/stand-in.mjs"), "utf8");

const spike = `import compilerWasm from "./compiler.wasm";
import { loadCompiler } from "./compiler.mjs";

const LIST = ${JSON.stringify(list)};
const PROGRAM = ${JSON.stringify(program)};
const RUN = ${JSON.stringify(run)};
const STAND_IN = ${JSON.stringify(standIn)};

const tried = async (f) => {
  try {
    return { ok: true, said: await f() };
  } catch (e) {
    return { ok: false, said: (e && e.name ? e.name + ": " : "") + String(e && e.message) };
  }
};

export default {
  async fetch(request, env) {
    const said = {};
    let t = Date.now();
    const c = await loadCompiler(compilerWasm);
    said.compilerAsModule = { ok: true, ms: Date.now() - t, version: c.version };
    t = Date.now();
    const tools = await c.request({ command: "tools", server: "tracker", list: LIST, day: "2026-12-20", path: "-", exists: false, there: null });
    const built = await c.request({ command: "codemode", tools: [{ server: "tracker", source: tools.source }], program: PROGRAM, build: true });
    said.checkAndBuild = { ok: built.ok && built.report.errors === 0, ms: Date.now() - t, bytes: built.wasm ? built.wasm.length : 0, reach: built.report.reach.map((r) => r.capability) };
    const wasm = new Uint8Array(built.wasm);
    said.compileFromBytes = await tried(async () => (await WebAssembly.compile(wasm), "compiled"));
    said.moduleFromBytes = await tried(async () => (new WebAssembly.Module(wasm), "compiled"));
    said.dynamicWorker = await tried(async () => {
      const child = env.LOADER.get("program-1", () => ({
        compatibilityDate: "2026-12-01",
        mainModule: "run.js",
        modules: { "run.js": RUN, "loader.js": c.loader, "tools.js": STAND_IN, "program.wasm": { wasm: wasm.buffer } },
        globalOutbound: null,
      }));
      t = Date.now();
      const res = await child.getEntrypoint().fetch("http://program/");
      return { ms: Date.now() - t, ...(await res.json()) };
    });
    return Response.json(said);
  },
};
`;

const freePort = () =>
  new Promise((ok) => {
    const s = createServer();
    s.listen(0, "127.0.0.1", () => {
      const { port } = s.address();
      s.close(() => ok(port));
    });
  });

const dir = mkdtempSync(join(tmpdir(), "cairn-spike-workerd-"));
try {
  cpSync(join(root, "npm/cairn-lang/compiler.wasm"), join(dir, "compiler.wasm"));
  cpSync(join(root, "npm/cairn-lang/compiler.mjs"), join(dir, "compiler.mjs"));
  writeFileSync(join(dir, "spike.mjs"), spike);
  const port = await freePort();
  writeFileSync(
    join(dir, "spike.capnp"),
    `using Workerd = import "/workerd/workerd.capnp";
const config :Workerd.Config = (
  services = [(name = "main", worker = .w)],
  sockets = [(name = "http", address = "127.0.0.1:${port}", http = (), service = "main")],
);
const w :Workerd.Worker = (
  modules = [
    (name = "spike.mjs", esModule = embed "spike.mjs"),
    (name = "./compiler.mjs", esModule = embed "compiler.mjs"),
    (name = "./compiler.wasm", wasm = embed "compiler.wasm"),
  ],
  bindings = [(name = "LOADER", workerLoader = ())],
  compatibilityDate = "2026-12-01",
);
`,
  );
  // In a group of its own, stopped as one: installed with its scripts off, as CI does, `workerd`
  // is a Node wrapper that starts the real program, and stopping the wrapper alone left that
  // running with our pipe open, so this script never ended (CI, 20 to 22 December 2026).
  const proc = spawn(workerd, ["serve", "--experimental", "spike.capnp"], { cwd: dir, detached: true });
  let stderr = "";
  proc.stderr.on("data", (d) => (stderr += d));
  try {
    const base = `http://127.0.0.1:${port}`;
    let res = null;
    for (let i = 0; i < 100 && !res; i++) {
      res = await fetch(`${base}/`).catch(() => null);
      if (!res) await new Promise((ok) => setTimeout(ok, 100));
    }
    if (!res) {
      console.error(`spike: workerd didn't answer:\n${stderr}`);
      process.exitCode = 1;
    } else {
      const text = await res.text();
      try {
        const found = JSON.parse(text);
        console.log(JSON.stringify({ workerd: "1.20261203.1", ...found }, null, 2));
        if (process.argv.includes("--check")) {
          const d = found.dynamicWorker?.said ?? {};
          const holds = [
            ["the compiler loads as a module", found.compilerAsModule?.ok === true],
            ["it checks and builds the program", found.checkAndBuild?.ok === true],
            ["bytes can't be compiled", found.compileFromBytes?.ok === false && found.moduleFromBytes?.ok === false],
            ["the program runs in a loaded worker", found.dynamicWorker?.ok === true && d.outcome === "finished" && d.printed === "Labelled 1 of 3 open issues.\n"],
            ["it takes the steps it takes on Node", d.steps === 6],
            ["the loaded worker has no network", String(d.outbound).startsWith("refused")],
          ];
          const broken = holds.filter(([, ok]) => !ok).map(([what]) => what);
          console.log(broken.length ? `spike: FAILED: ${broken.join("; ")}` : `spike: ${holds.length} findings hold`);
          if (broken.length) process.exitCode = 1;
        }
      } catch {
        console.log(`status ${res.status}: ${text}\n${stderr}`);
        process.exitCode = 1;
      }
    }
  } finally {
    try {
      process.kill(-proc.pid);
    } catch {
      // Already gone.
    }
  }
} finally {
  rmSync(dir, { recursive: true, force: true });
}
