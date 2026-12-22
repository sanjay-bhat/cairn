// Tests what milestone 7 hands people to start from (decisions 0049 and 0086):
//
// - `cairn new edge`: the native command and the npm one make the same files; the project's
//   tests pass; it builds; and it serves under the pinned `workerd`, configured from its
//   `wrangler.toml`'s module rules, as Cloudflare would run it.
// - `examples/15-shared-rules`: its rules built with the npm command, its server asked
//   about good orders and bad ones, and its form built by Vite from its own configuration
//   and used in Chromium.
//
//   cargo build --release -p cairn && node scripts/build-npm.mjs && node scripts/test-starters.mjs [--cairn target/release/cairn]

import { spawn, spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { extname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(import.meta.dirname, "..");
const at = process.argv.indexOf("--cairn");
const cairn = resolve(at > 0 ? process.argv[at + 1] : join(root, "target/release/cairn"));
const npm = join(root, "npm/cairn-lang/cli.mjs");
const hosts = join(root, "tests/hosts/node_modules");
const native = (args, cwd) => spawnSync(cairn, args, { cwd, encoding: "utf8" });
const ours = (args, cwd) => spawnSync(process.execPath, [npm, ...args], { cwd, encoding: "utf8" });
const bad = [];
let passed = 0;
const expect = (what, got, want) => {
  if (got === want) passed++;
  else bad.push(`${what}\n    expected ${JSON.stringify(want)}\n    got      ${JSON.stringify(got)}`);
};
const files = (dir, base = dir) =>
  readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
    e.isDirectory() ? files(join(dir, e.name), base) : [[join(dir, e.name).slice(base.length + 1), readFileSync(join(dir, e.name), "utf8")]],
  );
async function freePort() {
  const s = createServer();
  await new Promise((ok) => s.listen(0, "127.0.0.1", ok));
  const { port } = s.address();
  await new Promise((ok) => s.close(ok));
  return port;
}

const work = mkdtempSync(join(tmpdir(), "cairn-starters-"));
try {
  // `cairn new edge`, both ways.
  mkdirSync(join(work, "native"));
  mkdirSync(join(work, "npm"));
  const made = native(["new", "edge", "my-worker"], join(work, "native"));
  const madeNpm = ours(["new", "edge", "my-worker"], join(work, "npm"));
  expect("cairn new edge: native", made.status, 0);
  expect("cairn new edge: what npm says", madeNpm.stdout, made.stdout);
  expect("cairn new edge: the files npm writes", JSON.stringify(files(join(work, "npm/my-worker"))), JSON.stringify(files(join(work, "native/my-worker"))));
  for (const args of [["new", "edge", "my-worker"], ["new", "edge", "Bad_Name"], ["new", "kiosk", "x"], ["new", "edge"]]) {
    const [a, b] = [native(args, join(work, "native")), ours(args, join(work, "npm"))];
    expect(`cairn ${args.join(" ")}: refused the same`, `${b.status} ${b.stderr}`, `${a.status} ${a.stderr}`);
    if (a.status === 0) bad.push(`cairn ${args.join(" ")}: wasn't refused`);
  }

  // The worker: its tests, its build, and `workerd` serving it as wrangler.toml says.
  const worker = join(work, "native/my-worker");
  const tested = native(["test"], worker);
  expect("the starter's tests", tested.stdout.trim().split("\n").at(-1), "2 tests: all passed.");
  const built = native(["build", "src/main.crn"], worker);
  expect("the starter builds", built.status, 0);
  const wrangler = readFileSync(join(worker, "wrangler.toml"), "utf8");
  for (const line of ['name = "my-worker"', 'main = "worker.mjs"', 'type = "CompiledWasm"', 'globs = ["**/*.wasm"]']) {
    expect(`wrangler.toml says ${line}`, wrangler.includes(line), true);
  }
  if (existsSync(join(hosts, "workerd"))) {
    const port = await freePort();
    writeFileSync(
      join(worker, "test.capnp"),
      `using Workerd = import "/workerd/workerd.capnp";
const config :Workerd.Config = (
  services = [(name = "main", worker = .w)],
  sockets = [(name = "http", address = "127.0.0.1:${port}", http = (), service = "main")],
);
const w :Workerd.Worker = (
  modules = [
    (name = "worker.mjs", esModule = embed "worker.mjs"),
    (name = "./my-worker.mjs", esModule = embed "my-worker.mjs"),
    (name = "./my-worker.wasm", wasm = embed "my-worker.wasm"),
  ],
  compatibilityDate = "2026-12-01",
);
`,
    );
    const proc = spawn(join(hosts, ".bin/workerd"), ["serve", "test.capnp"], { cwd: worker });
    let said = "";
    proc.stderr.on("data", (d) => (said += d));
    try {
      const base = `http://127.0.0.1:${port}`;
      let up = false;
      for (let i = 0; i < 100 && !up; i++) {
        up = await fetch(`${base}/`).then(() => true, () => false);
        if (!up) await new Promise((ok) => setTimeout(ok, 100));
      }
      if (!up) bad.push(`workerd didn't answer: ${said.trim()}`);
      else {
        const hello = await fetch(`${base}/?name=edge`);
        expect("the worker on workerd says hello", `${hello.status} ${await hello.text()}`, "200 hello, edge");
        const missing = await fetch(`${base}/nothing`);
        expect("the worker on workerd: anything else", missing.status, 404);
      }
    } finally {
      proc.kill();
    }
  } else {
    console.log("starters: no workerd in tests/hosts, so the worker isn't served");
  }

  // examples/16-code-mode: the demo prints what its README says, twice over, and the tools file
  // is what `cairn tools` makes of the server's list today, but for the day it was made.
  const demo = join(work, "code-mode");
  cpSync(join(root, "examples/16-code-mode"), demo, { recursive: true });
  mkdirSync(join(demo, "node_modules"));
  symlinkSync(join(root, "npm/cairn-lang"), join(demo, "node_modules/cairn-lang"), "junction");
  const shown = /```text\n([\s\S]*?)```/.exec(readFileSync(join(demo, "README.md"), "utf8"))[1].trim();
  for (const time of ["", ", again"]) {
    const ran = spawnSync(process.execPath, ["demo.mjs"], { cwd: demo, encoding: "utf8", timeout: 60_000 });
    expect(`the code-mode demo prints what its README says${time}`, `${ran.stdout.trim()}${ran.stderr}`, shown);
  }
  const listed = spawnSync(process.execPath, ["mcp-client.mjs"], { cwd: demo, encoding: "utf8", timeout: 60_000 });
  writeFileSync(join(demo, "tracker.json"), listed.stdout);
  expect("the code-mode example's tools file generates", ours(["tools", "tracker", "tracker.json", "-o", "again.tools.crn"], demo).status, 0);
  const undated = (f) => readFileSync(join(demo, f), "utf8").replace(/^\/\/ cairn:tools tracker \S+/, "");
  expect("the code-mode example's tools file is current", undated("again.tools.crn"), undated("tracker.tools.crn"));

  // examples/15-shared-rules: the server's side.
  const shared = join(work, "shared-rules");
  cpSync(join(root, "examples/15-shared-rules"), shared, { recursive: true });
  const rules = ours(["build", "src/order.crn"], shared);
  expect("the shared rules build with the npm command", rules.status, 0);
  expect("the shared rules' tests", native(["test"], shared).stdout.trim().split("\n").at(-1), "4 tests: all passed.");
  const { handle } = await import(pathToFileURL(join(shared, "server.mjs")).href);
  const post = async (body) => {
    const r = await handle(new Request("http://x/order", { method: "POST", body: typeof body === "string" ? body : JSON.stringify(body) }));
    return `${r.status} ${await r.text()}`;
  };
  expect("the server takes a good order", await post({ Lines: [{ Item: "pen", Qty: 3 }] }), '200 {"total":859}');
  expect("the server names what's wrong", await post({ Lines: [{ Item: "kite", Qty: 1 }], Coupon: "FREE" }), '422 {"problems":["we don\'t sell \\"kite\\"","there is no coupon \\"FREE\\""]}');
  expect("the server refuses the wrong shape, saying where", await post({ Lines: [{ Item: "pen", Qty: "3" }] }), '400 {"problems":["`Problems` was given a string at `order.Lines[0].Qty`, where its type says `int`"]}');
  expect("the server refuses what isn't JSON", await post("{"), '400 {"problems":["the order isn\'t JSON"]}');

  // The form: built by Vite from the example's own `vite.config.mjs` (`cairn-lang` and
  // `vite` found as npm would install them), served beside the server, used in Chromium.
  mkdirSync(join(shared, "node_modules"));
  symlinkSync(join(root, "npm/cairn-lang"), join(shared, "node_modules/cairn-lang"));
  symlinkSync(join(hosts, "vite"), join(shared, "node_modules/vite"));
  const vite = await import(pathToFileURL(join(hosts, "vite/dist/node/index.js")).href);
  await vite.build({ root: shared, logLevel: "silent" });
  const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };
  const site = createServer(async (req, res) => {
    if (req.url === "/order") {
      const chunks = [];
      for await (const c of req) chunks.push(c);
      const answer = await handle(new Request("http://x/order", { method: req.method, body: Buffer.concat(chunks) }));
      return res.writeHead(answer.status, { "Content-Type": "application/json" }).end(await answer.text());
    }
    const path = join(shared, "dist", req.url === "/" ? "index.html" : decodeURIComponent(req.url.split("?")[0]));
    if (!path.startsWith(join(shared, "dist")) || !existsSync(path)) return res.writeHead(404).end();
    res.writeHead(200, { "Content-Type": types[extname(path)] ?? "application/octet-stream" }).end(readFileSync(path));
  });
  await new Promise((ok) => site.listen(0, "127.0.0.1", ok));
  try {
    if (existsSync(join(hosts, "playwright-core"))) {
      const { chromium } = await import(pathToFileURL(join(hosts, "playwright-core/index.mjs")).href);
      const browser = await chromium.launch();
      try {
        const page = await browser.newPage();
        const errors = [];
        page.on("pageerror", (e) => errors.push(String(e)));
        await page.goto(`http://127.0.0.1:${site.address().port}/`);
        await page.waitForFunction(() => document.querySelector("#total")?.textContent !== "", null, { timeout: 30_000 }).catch(() => {});
        expect("the form's total, from the rules in the page", await page.textContent("#total"), "$7.39");
        await page.fill("input[name=pen]", "3");
        expect("the form's total after a change", await page.textContent("#total"), "$8.59");
        await page.fill("input[name=coupon]", "FREE");
        expect("the form names a wrong coupon", await page.textContent("#problems"), 'there is no coupon "FREE"');
        expect("the form won't send a wrong order", await page.isDisabled("button"), true);
        await page.fill("input[name=coupon]", "");
        await page.click("button");
        await page.waitForFunction(() => document.querySelector("#placed")?.textContent !== "", null, { timeout: 30_000 }).catch(() => {});
        expect("the form's order, placed by the server", await page.textContent("#placed"), "Placed: $8.59");
        if (errors.length) bad.push(`the page said: ${errors.join(" / ")}`);
      } finally {
        await browser.close();
      }
    } else {
      console.log("starters: no Playwright in tests/hosts, so the form isn't used in Chromium");
    }
  } finally {
    site.close();
  }
} catch (e) {
  bad.push(`stopped: ${e?.stack ?? e}`);
} finally {
  rmSync(work, { recursive: true, force: true });
}

console.log(bad.length ? `starters: FAILED\n  ${bad.join("\n  ")}` : `starters: ${passed} checks passed`);
process.exit(bad.length ? 1 : 0);
