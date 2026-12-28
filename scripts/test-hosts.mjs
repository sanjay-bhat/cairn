// Runs Cairn programs on every JavaScript host decision 0046 names, and checks each prints
// what the run corpus says it should. A host is promised only when this runs on it in CI.
//
//   node scripts/test-hosts.mjs --cairn target/debug/cairn [--hosts node,deno,...]
//
// Node runs with the `node` that runs this script. Deno, Bun, workerd and the browsers
// (through Playwright) come from tests/hosts/, pinned: `npm ci` there first, and
// `npx playwright-core install chromium firefox`. Safari runs through `safaridriver`,
// which macOS has but which has to be switched on once (`sudo safaridriver --enable`).
// A host that isn't installed is skipped and said so, unless `--hosts` named it.
import { execFileSync, spawn } from "node:child_process";
import { copyFileSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { basename, extname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const args = process.argv.slice(2);
const opt = (name) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : undefined;
};
const cairn = resolve(opt("--cairn") ?? "target/debug/cairn");
const asked = opt("--hosts")?.split(",");
const bin = (name) => resolve("tests/hosts/node_modules/.bin", name);
// Bun's own binary, from its platform's package: the `bun` package's wrapper needs an
// install script, and the runtimes are installed with scripts off.
const bunBin = () => {
  const arch = { x64: "x64", arm64: "aarch64" }[process.arch] ?? process.arch;
  const own = resolve(`tests/hosts/node_modules/@oven/bun-${process.platform}-${arch}/bin/bun`);
  return existsSync(own) ? own : bin("bun");
};
// Deno's own binary, likewise: installed with scripts off, the `deno` package's command
// is a script that starts the binary and waits, and an interrupt meant for a program
// that serves would end the script in its place.
const denoBin = () => {
  for (const name of [`${process.platform}-${process.arch}`, `${process.platform}-${process.arch}-glibc`]) {
    const own = resolve(`tests/hosts/node_modules/@deno/${name}/deno`);
    if (existsSync(own)) return own;
  }
  return bin("deno");
};

// Programs that print and finish: strings, maps, records, closures, buffers and the newest
// syntax, so each host is asked for everything the loader hands a program today.
// The last awaits only on calls where they are made, so it never pauses and runs on every
// host, one without JSPI included.
const PROGRAMS = ["hello", "json-parser", "bfs-grid", "maps", "closures", "buffers", "let-else-and-list-patterns", "emoji-shortcodes", "await-only-on-calls", "stream-made-never-pulled", "log-records", "std-json"];
// Programs that wait (decision 0047): tasks started, running beside each other, awaited.
const WAITING = ["await-and-tasks", "tasks-take-turns", "async-lambdas-values-interfaces", "tasks-cancelled-with-their-owner", "task-all-and-race", "streams", "std-crypto"];
// The hosts that run a program that waits. Any other must refuse one before it starts,
// saying what it lacks; a host moves onto this list when it has run them here.
const WAITS = {
  node: Number(process.versions.node.split(".")[0]) >= 24,
  deno: true,
  bun: true,
  workerd: true,
  chromium: true,
  firefox: true,
  safari: true,
};
const REFUSAL = "can't pause WebAssembly";
// Programs that declare capabilities, and what a host has to grant to run each (decision
// 0063). Every host runs one with the grant, and must refuse it without, before any of it
// runs.
// `uses` also waits, so a host that can't is held to that refusal instead.
// `extern-globals` binds JavaScript the host has (decision 0069), under `Ffi`.
const GRANTED = { uses: { grant: ["Db", "Clock"], waits: true }, "extern-globals": { grant: ["Ffi"], waits: false }, "extern-values": { grant: ["Ffi"], waits: false }, "extern-collections": { grant: ["Ffi"], waits: false }, "extern-patch": { grant: ["Ffi"], waits: false }, "std-time-and-random": { grant: ["Clock", "Random"], waits: true }, "async-extern": { grant: ["Ffi"], waits: true }, "plain-function-as-task": { grant: ["Clock"], waits: true }, "std-http-refused": { grant: ["Net", "Net(127.0.0.1:9)"], waits: true }, "std-env": { grant: ["Env(CAIRN_NOT_SET)"], waits: false } };
const UNGRANTED = "which its host doesn't grant";

const dir = mkdtempSync(join(tmpdir(), "cairn-hosts-"));
const built = [...PROGRAMS, ...WAITING, ...Object.keys(GRANTED)].map((name) => {
  const src = resolve("tests/corpus/run", `${name}.crn`);
  execFileSync(cairn, ["build", src, "-o", join(dir, `${name}.wasm`)], { stdio: "pipe" });
  const expected = readFileSync(resolve("tests/corpus/run", `${name}.stdout`), "utf8");
  return { name, expected, waits: WAITING.includes(name) || !!GRANTED[name]?.waits, grant: GRANTED[name]?.grant };
});

const run = (cmd, argv, opts = {}, ms = 60_000) =>
  new Promise((done) => {
    const p = spawn(cmd, argv, { cwd: dir, ...opts });
    let out = "", err = "";
    p.stdout.on("data", (d) => (out += d));
    p.stderr.on("data", (d) => (err += d));
    const timer = setTimeout(() => p.kill(), ms);
    p.on("close", (code) => {
      clearTimeout(timer);
      done({ out, err, code });
    });
    p.on("error", (e) => done({ out, err: String(e), code: -1 }));
  });

// A value written into code run in a page or a worker: as a JavaScript literal, with
// nothing in it that could end the literal or the script it sits in (CodeQL's
// js/bad-code-sanitization). The names are the corpus's own files, but code is never built
// from a value that hasn't been through this.
const literal = (v) => JSON.stringify(v).replace(/[<>/\u2028\u2029]/g, (c) => `\\u${c.charCodeAt(0).toString(16).padStart(4, "0")}`);
// What a page or a worker runs: the program's own loader, given somewhere to print.
const harness = (name, grant = []) => `
  const lines = [];
  const output = { print: (s) => lines.push(s + "\\n"), write: (s) => lines.push(s), flush() {} };
  const { instantiate } = await import(${literal(`./${name}.mjs`)});
  const { call } = await instantiate({ output, grant: ${literal(grant)} });
  await call("main");
  return lines.join("");`;

// The page kit (decision 0085): `tests/host/dom.crn`, driven in a browser's page by
// `dom-driver.js` beside it, while the program runs, and held to `dom.txt`. Every other
// host refuses it before it starts.
const PAGED = readFileSync(resolve("tests/host/dom.txt"), "utf8");
const DRIVER = readFileSync(resolve("tests/host/dom-driver.js"), "utf8");
const NO_PAGE = "this host has no page";
let domBuilt = false;
const domBuild = () => {
  if (domBuilt) return;
  execFileSync(cairn, ["build", resolve("tests/host/dom.crn"), "-o", join(dir, "dom.wasm")], { stdio: "pipe" });
  domBuilt = true;
};
// The page's listeners are counted from before the program loads, which is when the kit
// takes its own way of adding them, and every warning it logs is printed with the output.
const pageHarness = (name, grant) => `
  const lines = [];
  const output = { print: (s) => lines.push(s + "\\n"), write: (s) => lines.push(s), flush() {} };
  const warn = console.warn;
  console.warn = (...said) => lines.push("warning: " + said.join(" ") + "\\n");
  let listening = 0;
  const add = EventTarget.prototype.addEventListener;
  const drop = EventTarget.prototype.removeEventListener;
  EventTarget.prototype.addEventListener = function (...a) { listening++; return add.apply(this, a); };
  EventTarget.prototype.removeEventListener = function (...a) { listening--; return drop.apply(this, a); };
  const { instantiate } = await import(${literal(`./${name}.mjs`)});
  const { call } = await instantiate({ output, grant: ${literal(grant)} });
  const main = call("main");
  main.catch(() => {});
  ${DRIVER}
  lines.push("listeners left: " + listening + "\\n");
  EventTarget.prototype.addEventListener = add;
  EventTarget.prototype.removeEventListener = drop;
  console.warn = warn;
  return lines.join("");`;

// A program that serves (decision 0078): `tests/host/serve.crn`, sent the requests of
// `serve-requests.mjs` beside it. Node, Deno and Bun listen for themselves and are stopped
// by an interrupt; a worker is handed each request, and has an instance made for each.
// Every one of them has to say what `tests/host/serve-outside.txt` says, which
// `crates/cairn/tests/http_serve.rs` records from Node.
const SERVED = readFileSync(resolve("tests/host/serve-outside.txt"), "utf8");
let serveBuilt = false;
const serveBuild = () => {
  if (serveBuilt) return;
  execFileSync(cairn, ["build", resolve("tests/host/serve.crn"), "-o", join(dir, "serve.wasm")], { stdio: "pipe" });
  for (const file of ["serve-requests.mjs", "serve-outside.mjs", "serve-streams.mjs"]) copyFileSync(resolve("tests/host", file), join(dir, file));
  serveBuilt = true;
};
// Where what a host said parts from what it should have, or null.
const parts = (got, want) => {
  const [g, w] = [got.split("\n"), want.split("\n")];
  const at = w.findIndex((line, i) => line !== g[i]);
  if (at < 0 && g.length === w.length) return null;
  const i = at < 0 ? w.length : at;
  return `line ${i + 1}: wanted \`${w[i] ?? "(nothing more)"}\`, got \`${g[i] ?? "(nothing)"}\``;
};
// A port nothing holds now, asked of the system. One drawn at random once landed on a port
// an outgoing connection held, and `workerd` couldn't bind it (CI, 14 December 2026).
async function freePort() {
  const s = createServer();
  await new Promise((ok) => s.listen(0, "127.0.0.1", ok));
  const { port } = s.address();
  await new Promise((ok) => s.close(ok));
  return port;
}
// The streamed answers and the stop (decisions 0083 and 0084), held in the host's own
// process by `serve-streams.mjs`: what `crates/cairn/tests/http_serve.rs` records from Node.
const STREAMED = readFileSync(resolve("tests/host/serve-streams.txt"), "utf8");
// A program's tools offered to agents (decision 0127), over HTTP and over the program's own
// input and output, and what a server of them does at its edges, in the host's own process:
// what `crates/cairn/tests/mcp_server.rs` records from Node.
let offerBuilt = false;
const offers = async (cmd, argv) => {
  if (!offerBuilt) for (const [from, to] of [["mcp-server.crn", "mcp-shop.wasm"], ["mcp-lines.crn", "mcp-edges.wasm"]]) execFileSync(cairn, ["build", resolve("tests/host", from), "-o", join(dir, to)], { stdio: "pipe" });
  offerBuilt = true;
  for (const way of ["http", "stdio"]) {
    const r = await run(process.execPath, [resolve("tests/host/mcp-server.mjs"), way, "--", cmd, ...argv, "mcp-shop.mjs"], { env: { ...process.env, NOISE: resolve("tests/host/mcp-noise.mjs") } });
    const wrong = parts(r.out + r.err, readFileSync(resolve(`tests/host/mcp-server-${way}.txt`), "utf8"));
    if (wrong) return `its tools, over ${way}: ${wrong}`;
  }
  const r = await run(cmd, [...argv, resolve("tests/host/mcp-lines.mjs"), join(dir, "mcp-edges.mjs")]);
  const wrong = parts(r.out + r.err, readFileSync(resolve("tests/host/mcp-lines.txt"), "utf8"));
  if (wrong) return `a server of tools at its edges: ${wrong}`;
  return null;
};
const listens = (cmd, argv = []) => async () => {
  serveBuild();
  const r = await run(process.execPath, ["serve-outside.mjs", "--", cmd, ...argv, "serve.mjs", "--grant", "Serve,Clock", "--listen", "127.0.0.1:0"]);
  const outside = parts(r.out + r.err, SERVED);
  if (outside) return outside;
  const s = await run(cmd, [...argv, "serve-streams.mjs"]);
  const streamed = parts(s.out, STREAMED);
  if (streamed) return `streamed answers: ${streamed}`;
  // Its stand-in for a model's key is a setting, which Deno has to be let read.
  return offers(cmd, argv[0] === "run" ? [...argv, "--allow-env"] : argv);
};
// Settings, secrets and the hosts a run may reach (decision 0100), and a service that shows a
// key back in every disguise it was ever got through in (decision 0111): what
// `crates/cairn/tests/secrets.rs` records from Node, on a host whose connections the loader
// checks another way. Then the search for a key by itself, since it is made of patterns and
// each engine has its own reading of those.
// `early` calls a program before its values are set (decision 0119). `host-agents` is what a
// Node host may have `fetch` connect with, which each Node keeps in its own way.
const ATTACKS = ["secrets", "echoes", "early", "host-agents"];
let attackBuilt = false;
const attacked = (cmd, argv = []) => async () => {
  if (!attackBuilt) {
    for (const name of ATTACKS) {
      execFileSync(cairn, ["build", resolve(`tests/host/${name}.crn`), "-o", join(dir, `attack-${name}.wasm`)], { stdio: "pipe" });
      copyFileSync(join(dir, `attack-${name}.mjs`), join(dir, `${name}.mjs.loader.mjs`));
      copyFileSync(resolve(`tests/host/${name}.mjs`), join(dir, `${name}.mjs`));
    }
    attackBuilt = true;
  }
  for (const name of ATTACKS.filter((name) => name !== "host-agents" || cmd === process.execPath)) {
    const r = await run(cmd, [...argv, `${name}.mjs`]);
    const want = readFileSync(resolve(`tests/host/${name}.txt`), "utf8");
    const wrong = parts(r.out + r.err, want);
    if (wrong) return `${name}: ${wrong}`;
    if (name !== "secrets") continue;
    const after = await run(cmd, [...argv, `${name}.mjs`, "fetched"]);
    const other = parts(after.out + after.err, want);
    if (other) return `${name}, on a host that has used \`fetch\` itself: ${other}`;
  }
  const search = await run(cmd, [...argv, resolve("scripts/test-hiding.mjs")], {}, 240_000);
  return search.code === 0 ? "" : `test-hiding: ${(search.err || search.out).trim().split("\n").slice(-3).join(" ")}`;
};
// Files, the words after `--` and the input (decision 0132): what `crates/cairn/tests/notes.rs`
// records from Node, and then every attack on a granted folder, on this host.
let notesBuilt = false;
const filed = (cmd, argv = [], all = argv) => async () => {
  if (!notesBuilt) execFileSync(cairn, ["build", resolve("tests/host/notes.crn"), "-o", join(dir, "notes.wasm")], { stdio: "pipe" });
  if (!notesBuilt) execFileSync(cairn, ["build", resolve("tests/traces/shop.crn"), "-o", join(dir, "shop.wasm")], { stdio: "pipe" });
  notesBuilt = true;
  const [script, loader] = [resolve("tests/host/notes.mjs"), join(dir, "notes.mjs")];
  const want = (name) => readFileSync(resolve(`tests/host/notes-${name}.txt`), "utf8");
  const [alone, inside, attacks, traced] = await Promise.all([
    run(process.execPath, [script, "--", cmd, ...argv, loader], {}, 120_000),
    run(cmd, [...all, script, "inside", loader]),
    run(cmd, [...all, resolve("scripts/test-files.mjs")], {}, 240_000),
    // What the host is told of a program's calls (decision 0133).
    run(cmd, [...all, resolve("tests/traces/host.mjs"), join(dir, "shop.mjs"), cmd, ...all], {}, 60_000),
  ]);
  if (traced.code !== 0) return `traces: ${(traced.err || traced.out).trim().split("\n").slice(-12).join(" | ")}`;
  const wrong = parts(alone.out + alone.err, want("built")) ?? parts(inside.out + inside.err, want("inside"));
  if (wrong) return `notes: ${wrong}`;
  return attacks.code === 0 ? null : `test-files: ${(attacks.err || attacks.out).trim().split("\n").slice(-6).join(" | ")}`;
};
// A worker's way: nothing listens, and each `fetch` is handed to `serve.handle`.
const handed = async () => {
  serveBuild();
  writeFileSync(join(dir, "serve.worker.mjs"), `
    import compiled from "./serve.wasm";
    import { instantiate } from "./serve.mjs";
    let made;
    export default {
      async fetch(request) {
        made ??= instantiate({ module: compiled, grant: ["Serve", "Clock"], serve: { listen: false } });
        return (await made).serve.handle(request);
      },
    };`);
  const port = await freePort();
  writeFileSync(join(dir, "serve.capnp"), `using Workerd = import "/workerd/workerd.capnp";
const config :Workerd.Config = (
  services = [(name = "main", worker = .w)],
  sockets = [(name = "http", address = "127.0.0.1:${port}", http = (), service = "main")],
);
const w :Workerd.Worker = (
  modules = [
    (name = "worker.mjs", esModule = embed "serve.worker.mjs"),
    (name = "./serve.mjs", esModule = embed "serve.mjs"),
    (name = "./serve.wasm", wasm = embed "serve.wasm"),
  ],
  compatibilityDate = "2026-12-01",
);
`);
  const proc = spawn(bin("workerd"), ["serve", "serve.capnp"], { cwd: dir });
  let err = "";
  proc.stderr.on("data", (d) => (err += d));
  try {
    const base = `http://127.0.0.1:${port}`;
    let up = false;
    for (let i = 0; i < 100 && !up; i++) {
      up = await fetch(`${base}/hello`).then(() => true, () => false);
      if (!up) await new Promise((ok) => setTimeout(ok, 100));
    }
    if (!up) return err || "workerd didn't answer";
    const { requests } = await import(pathToFileURL(resolve("tests/host/serve-requests.mjs")).href);
    const got = await requests(base);
    // What the requests brought back: the lines before how the command ended, less those a
    // server the loader listens for itself is held to (`names` in `serve-requests.mjs`).
    const want = SERVED.split("\n").filter((line) => !line.startsWith("names, "));
    return parts(got.join("\n"), want.slice(0, want.findIndex((line) => line.startsWith("ended:"))).join("\n"));
  } catch (e) {
    return `${e.message}${e.cause ? `: ${e.cause.message}` : ""} ${err.trim().split("\n")[0]}`;
  } finally {
    proc.kill();
  }
};

// A static server for the browsers, on a free port.
async function serve() {
  const types = { ".mjs": "text/javascript", ".wasm": "application/wasm", ".html": "text/html" };
  const server = createServer((req, res) => {
    const file = join(dir, basename(new URL(req.url, "http://x").pathname) || "index.html");
    if (!existsSync(file)) return res.writeHead(404).end();
    res.writeHead(200, { "content-type": types[extname(file)] ?? "application/octet-stream" });
    res.end(readFileSync(file));
  });
  // A page holding a block of data as a script, as pages do (JSON for a framework to read):
  // the page kit must never make it run (`tests/host/dom.crn`).
  writeFileSync(join(dir, "index.html"), '<!doctype html><title>cairn</title><script type="application/json" id="data">{}</script>');
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  return { server, origin: `http://127.0.0.1:${server.address().port}` };
}

// A built program started from a command line takes its grants as flags.
const flags = (grant = []) => (grant.length ? ["--grant", grant.join(",")] : []);

const HOSTS = {
  node: { have: () => true, serve: listens(process.execPath), attack: () => attacked(process.execPath)(), files: filed(process.execPath), run: (p, grant) => run(process.execPath, [`${p}.mjs`, ...flags(grant)]) },
  deno: { have: () => existsSync(bin("deno")), serve: () => listens(denoBin(), ["run", "--allow-read", "--allow-net"])(), attack: () => attacked(denoBin(), ["run", "--allow-read", "--allow-net"])(), files: () => filed(denoBin(), ["run", "--allow-read", "--allow-write"], ["run", "-A"])(), run: (p, grant) => run(denoBin(), ["run", "--allow-read", `${p}.mjs`, ...flags(grant)]) },
  bun: { have: () => existsSync(bunBin()), serve: () => listens(bunBin())(), attack: () => attacked(bunBin())(), files: () => filed(bunBin())(), run: (p, grant) => run(bunBin(), [`${p}.mjs`, ...flags(grant)]) },
  workerd: {
    have: () => existsSync(bin("workerd")),
    serve: handed,
    // A worker imports the module already compiled, and hands it to the loader. A port
    // taken between asking and binding is asked for again.
    run: async (p, grant = []) => {
      for (let attempt = 1; ; attempt++) {
        const said = await HOSTS.workerd.once(p, grant);
        if (attempt === 3 || !said.err.includes("Address already in use")) return said;
      }
    },
    once: async (p, grant) => {
      writeFileSync(join(dir, `${p}.worker.mjs`), `
        import compiled from "./${p}.wasm";
        import { instantiate } from "./${p}.mjs";
        export default {
          async fetch() {
            const lines = [];
            const output = { print: (s) => lines.push(s + "\\n"), write: (s) => lines.push(s), flush() {} };
            try {
              const { call } = await instantiate({ module: compiled, output, grant: ${JSON.stringify(grant)} });
              await call("main");
              return new Response(lines.join(""));
            } catch (e) {
              return new Response(String(e && e.stack || e), { status: 500 });
            }
          },
        };`);
      const port = await freePort();
      writeFileSync(join(dir, `${p}.capnp`), `using Workerd = import "/workerd/workerd.capnp";
const config :Workerd.Config = (
  services = [(name = "main", worker = .w)],
  sockets = [(name = "http", address = "127.0.0.1:${port}", http = (), service = "main")],
);
const w :Workerd.Worker = (
  modules = [
    (name = "worker.mjs", esModule = embed "${p}.worker.mjs"),
    (name = "./${p}.mjs", esModule = embed "${p}.mjs"),
    (name = "./${p}.wasm", wasm = embed "${p}.wasm"),
  ],
  compatibilityDate = "2026-12-01",
);
`);
      const proc = spawn(bin("workerd"), ["serve", `${p}.capnp`], { cwd: dir });
      let err = "";
      proc.stderr.on("data", (d) => (err += d));
      try {
        for (let i = 0; i < 100; i++) {
          try {
            const r = await fetch(`http://127.0.0.1:${port}/`);
            const out = await r.text();
            return { out: r.ok ? out : "", err: r.ok ? "" : out, code: r.ok ? 0 : 1 };
          } catch {
            await new Promise((ok) => setTimeout(ok, 100));
          }
        }
        return { out: "", err: err || "workerd didn't answer", code: 1 };
      } finally {
        proc.kill();
      }
    },
  },
  chromium: { browser: "chromium" },
  firefox: { browser: "firefox" },
  safari: {
    have: () => process.platform === "darwin" && existsSync("/usr/bin/safaridriver"),
    run: (p, grant) => safari(harness(p, grant)),
    eval: (body) => safari(body),
  },
};

// Chromium and Firefox through Playwright: one page, each program imported there.
let playwright;
for (const [name, h] of Object.entries(HOSTS)) {
  if (!h.browser) continue;
  h.have = () => existsSync(bin("playwright-core"));
  h.run = async (p, grant) => {
    playwright ??= await import(resolve("tests/hosts/node_modules/playwright-core/index.mjs"));
    h.open ??= (async () => {
      const { server, origin } = await serve();
      const browser = await playwright[name].launch();
      const page = await browser.newPage();
      await page.goto(`${origin}/index.html`);
      return { server, browser, page };
    })();
    return h.eval(harness(p, grant));
  };
  h.eval = async (body) => {
    const { page } = await h.open;
    try {
      const out = await page.evaluate(`(async () => { ${body} })()`);
      return { out, err: "", code: 0 };
    } catch (e) {
      return { out: "", err: String(e.message || e), code: 1 };
    }
  };
  h.close = async () => {
    if (!h.open) return;
    const { server, browser } = await h.open;
    await browser.close();
    server.close();
  };
}

// Safari itself, through its WebDriver: macOS's own `safaridriver`.
let safariSession, safariRefused;
async function safari(body) {
  if (safariRefused) return safariRefused;
  if (!safariSession) {
    const { server, origin } = await serve();
    const port = 40000 + Math.floor(Math.random() * 10000);
    const driver = spawn("/usr/bin/safaridriver", ["-p", String(port)]);
    const wd = `http://127.0.0.1:${port}`;
    let id;
    for (let i = 0; i < 50 && !id; i++) {
      try {
        const r = await fetch(`${wd}/session`, {
          method: "POST",
          body: JSON.stringify({ capabilities: { alwaysMatch: { browserName: "safari" } } }),
          signal: AbortSignal.timeout(90_000),
        });
        const j = await r.json();
        id = j.value?.sessionId;
        if (!id) throw new Error(JSON.stringify(j.value));
      } catch (e) {
        if (i === 49 || e.name === "TimeoutError") {
          driver.kill();
          server.close();
          safariRefused = { out: "", err: `safaridriver: ${e.message} (run \`sudo safaridriver --enable\` once)`, code: 1, off: true };
          return safariRefused;
        }
        await new Promise((ok) => setTimeout(ok, 200));
      }
    }
    await fetch(`${wd}/session/${id}/url`, { method: "POST", body: JSON.stringify({ url: `${origin}/index.html` }) });
    safariSession = { server, driver, wd, id };
  }
  const { wd, id } = safariSession;
  const script = `const done = arguments[arguments.length - 1];
    (async () => { ${body} })().then((out) => done({ out }), (e) => done({ err: String(e && e.message || e) }));`;
  // A driver that stops answering fails here, with what it was asked: without a limit, a
  // machine where Safari never answered held CI for eleven minutes and said nothing.
  let v;
  try {
    const r = await fetch(`${wd}/session/${id}/execute/async`, { method: "POST", body: JSON.stringify({ script, args: [] }), signal: AbortSignal.timeout(90_000) });
    v = (await r.json()).value ?? {};
  } catch (e) {
    safariRefused = { out: "", err: `safaridriver: ${e.message}`, code: 1 };
    return safariRefused;
  }
  return v.err ? { out: "", err: v.err, code: 1 } : { out: v.out ?? "", err: "", code: 0 };
}

let failed = 0;
const names = asked ?? Object.keys(HOSTS);
for (const host of names) {
  const h = HOSTS[host];
  if (!h) {
    console.log(`${host}: no such host (${Object.keys(HOSTS).join(", ")})`);
    failed++;
    continue;
  }
  if (!h.have()) {
    console.log(`${host}: skipped, not installed`);
    if (asked) failed++;
    continue;
  }
  const bad = [];
  let off = false;
  for (const p of built) {
    const r = await h.run(p.name, p.grant);
    // Safari's automation switched off on this machine: skipped, unless it was asked for.
    if (r.off && !asked) {
      off = true;
      break;
    }
    // A program that waits, on a host that can't: refused before any of it runs, with the
    // loader's exit code for a host that can't run it (2).
    if (p.waits && !WAITS[host]) {
      if (r.code !== 2 || r.out !== "" || !r.err.includes(REFUSAL)) {
        bad.push(`${p.name}: should have been refused (${REFUSAL}), but: exit ${r.code}: ${(r.err || r.out).trim().split("\n")[0]}`);
      }
      continue;
    }
    if (r.code !== 0 || r.out !== p.expected) {
      bad.push(`${p.name}: ${r.code !== 0 ? `exit ${r.code}: ${r.err.trim().split("\n").slice(0, 4).join(" | ")}` : `printed something else: ${parts(r.out, p.expected)}`}`);
    }
    // The same program with nothing granted: refused, and none of it has run.
    if (p.grant) {
      const none = await h.run(p.name, []);
      if (none.code === 0 || none.out !== "" || !none.err.includes(UNGRANTED)) {
        bad.push(`${p.name}: should have been refused with nothing granted, but: exit ${none.code}: ${(none.err || none.out).trim().split("\n")[0]}`);
      }
    }
  }
  // Serving waits, so a host that can't wait has already been held to its refusal.
  let served = "";
  if (h.serve && WAITS[host] && !off) {
    const wrong = await h.serve();
    if (wrong) bad.push(`serving: ${wrong}`);
    served = ", and it serves";
  }
  if (h.attack && WAITS[host] && !off) {
    const wrong = await h.attack();
    if (wrong) bad.push(`secrets: ${wrong}`);
    served += " and keeps a key";
  }
  if (h.files && WAITS[host] && !off) {
    const wrong = await h.files();
    if (wrong) bad.push(`files: ${wrong}`);
    served += " and its files";
  }
  // The page kit: driven in a browser, refused anywhere else.
  let paged = "";
  if (!off) {
    domBuild();
    if (h.eval) {
      const r = await h.eval(pageHarness("dom", ["Dom"]));
      // `CAIRN_BLESS=1` records what the first browser printed, to be read before it's kept.
      if (process.env.CAIRN_BLESS === "1" && r.code === 0) writeFileSync(resolve("tests/host/dom.txt"), r.out);
      const wrong = r.code !== 0 ? `exit ${r.code}: ${r.err.trim().split("\n")[0]}` : parts(r.out, PAGED);
      if (wrong) bad.push(`the page kit: ${wrong}`);
      paged = ", and drives a page";
    } else {
      // It waits too, so a host that can't wait refuses it for that, sooner.
      const why = WAITS[host] ? NO_PAGE : REFUSAL;
      const r = await h.run("dom", ["Dom"]);
      if (r.code === 0 || r.out !== "" || !r.err.includes(why)) {
        bad.push(`dom: should have been refused (${why}), but: exit ${r.code}: ${(r.err || r.out).trim().split("\n")[0]}`);
      }
    }
  }
  await h.close?.();
  if (off) {
    console.log(`${host}: skipped, its automation is off here (\`sudo safaridriver --enable\`)`);
    continue;
  }
  const waited = WAITS[host] ? `${WAITING.length} of them waiting` : `${WAITING.length} that wait refused`;
  console.log(bad.length ? `${host}: FAILED\n  ${bad.join("\n  ")}` : `${host}: ${built.length} programs, all as expected (${waited})${served}${paged}`);
  failed += bad.length ? 1 : 0;
}
if (safariSession) {
  await fetch(`${safariSession.wd}/session/${safariSession.id}`, { method: "DELETE" }).catch(() => {});
  safariSession.driver.kill();
  safariSession.server.close();
}
rmSync(dir, { recursive: true, force: true });
process.exit(failed ? 1 : 0);
