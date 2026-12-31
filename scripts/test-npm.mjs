// Holds `cairn` from npm (npm/cairn-lang, decisions 0049 and 0086) to the native command:
// for every program of the corpus, `check` says the same thing word for word; for the run
// corpus, `build` writes the same module, loader and types, byte for byte, and `run` prints
// the same and ends the same; a project (examples/12-shop) checks, builds and runs the same;
// `test` reports the same (but for how long each test took) on every file and project with
// tests, with each option; and `fmt --check`, `types`, `tools` and the commands the package leaves to
// the native one behave.
//
//   node scripts/build-npm.mjs && node scripts/test-npm.mjs [--cairn target/release/cairn]

import { execFile, spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { createServer } from "node:http";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = resolve(import.meta.dirname, "..");
const at = process.argv.indexOf("--cairn");
const cairn = resolve(at > 0 ? process.argv[at + 1] : join(root, "target/release/cairn"));
const npm = join(root, "npm/cairn-lang/cli.mjs");
const native = (args, cwd, input) => spawnSync(cairn, args, { cwd, encoding: "utf8", input });
const ours = (args, cwd, input) => spawnSync(process.execPath, [npm, ...args], { cwd, encoding: "utf8", input });
const bad = [];
// npm's hints say `npx --no-install cairn ...` where the native command's say `cairn ...`:
// the package called `cairn` on npm is another project's. Nothing else may differ.
const plain = (r) => ({ ...r, stdout: r.stdout.replaceAll("npx --no-install cairn ", "cairn "), stderr: r.stderr.replaceAll("npx --no-install cairn ", "cairn ") });
const same = (what, a, given) => {
  for (const line of given.stderr.split("\n")) {
    if (/^\s*help:.*`cairn (?:check|build|run|fmt|types|new|tools|audit|test|eval|db)\b/.test(line)) bad.push(`${what}: a hint names a command that isn't this package's: ${line}`);
  }
  const b = plain(given);
  if (a.status !== b.status || a.stdout !== b.stdout || a.stderr !== b.stderr) {
    const say = (r) => `exit ${r.status}: ${(r.stdout + r.stderr).trim().split("\n").slice(0, 3).join(" | ")}`;
    bad.push(`${what}\n    native ${say(a)}\n    npm    ${say(b)}`);
  }
};

// The corpus takes most of the time, so it is done beside the rest, in processes of this same
// script: `--corpus 0/3` does every third program, and writes what it found to a file.
const PARTS = 3;
const share = process.argv.indexOf("--corpus");
if (share > 0) {
  const [k, n] = process.argv[share + 1].split("/").map(Number);
  let met = 0;
  const mine = (f) => f.endsWith(".crn") && met++ % n === k;
  let [checked, built, ran] = [0, 0, 0];
  // `check`, every program of the corpus, each as the native command says it.
  for (const dir of ["tests/corpus/run", "tests/corpus/errors"]) {
    for (const f of readdirSync(join(root, dir)).filter(mine)) {
      // Nested past what the browser's stack holds, the WebAssembly compiler stops reading at
      // another place in the same line, and says the same thing there.
      if (f === "C0116-too-deep.crn") continue;
      same(`check ${dir}/${f}`, native(["check", `${dir}/${f}`], root), ours(["check", `${dir}/${f}`], root));
      checked++;
    }
  }

  // `build` and `run`, the run corpus, each in a folder of its own.
  const grants = { uses: "Db,Clock", "declared-capabilities": "Tool", "std-time-and-random": "Clock,Random", "async-extern": "Ffi", "plain-function-as-task": "Clock", "extern-globals": "Ffi", "extern-values": "Ffi", "extern-collections": "Ffi", "extern-patch": "Ffi" };
  const work = mkdtempSync(join(tmpdir(), "cairn-npm-corpus-"));
  try {
    for (const f of readdirSync(join(root, "tests/corpus/run")).filter(mine)) {
      const name = f.slice(0, -4);
      const [a, b] = ["native", "npm"].map((side) => {
        const dir = join(work, side, name);
        cpSync(join(root, "tests/corpus/run", f), join(dir, f), { recursive: true });
        return dir;
      });
      const na = native(["build", f], a);
      const nb = ours(["build", f], b);
      if (na.status !== 0) continue;
      if (nb.status !== 0) {
        bad.push(`build ${f}: npm failed: ${nb.stderr.trim().split("\n")[0]}`);
        continue;
      }
      for (const ext of ["wasm", "mjs", "d.mts"]) {
        if (!readFileSync(join(a, `${name}.${ext}`)).equals(readFileSync(join(b, `${name}.${ext}`)))) bad.push(`build ${f}: its .${ext} differs`);
      }
      built++;
      const text = readFileSync(join(root, "tests/corpus/run", f), "utf8");
      // Its records carry the time, which no two runs share.
      if (name === "log-records") continue;
      const grant = grants[name] ? ["--grant", grants[name]] : [];
      // What `tests/corpus/README.md` says a program may be handed (decision 0132).
      const said = (key) => text.match(new RegExp(`^//@ ${key}: *(.*)$`, "m"))?.[1];
      const words = said("args") === undefined ? [] : ["--", ...said("args").split(/\s+/)];
      const input = (said("input") ?? "").replaceAll("\\r", "\r").replaceAll("\\n", "\n");
      same(`run ${f}`, native(["run", ...grant, f, ...words], a, input), ours(["run", ...grant, f, ...words], b, input));
      ran++;
    }
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
  writeFileSync(process.argv[share + 2], JSON.stringify({ bad, checked, built, ran }));
  process.exit(0);
}
const beside = mkdtempSync(join(tmpdir(), "cairn-npm-parts-"));
const parts = Array.from({ length: PARTS }, (_, k) => {
  const file = join(beside, `${k}.json`);
  const child = spawn(process.execPath, [fileURLToPath(import.meta.url), "--cairn", cairn, "--corpus", `${k}/${PARTS}`, file], { stdio: ["ignore", "inherit", "inherit"] });
  return { file, over: once(child, "close") };
});

// `cairn run --help` and four others explain the same options in the same words, and
// every command has its own.
{
  for (const [command, first, part] of [["run", "  --grant ", "  --secret "], ["test", "  --timeout ", "  --record "], ["eval", "  --live ", "  --most "], ["add", "  --allow ", "  --wait "], ["update", "  --allow ", "  --wait "]]) {
    const options = (text) => text.slice(text.indexOf(first));
    const [a, b] = [native([command, "--help"], root), ours([command, "--help"], root)];
    if (a.status !== 0 || b.status !== 0 || !a.stdout.includes(part) || options(a.stdout) !== options(b.stdout)) bad.push(`${command} --help: the two say different things\n${b.stdout}${b.stderr}`);
  }
  for (const command of ["check", "build", "fmt", "types", "new", "tools", "audit", "test", "eval", "db"]) {
    const r = ours([command, "--help"], root);
    if (r.status !== 0 || !r.stdout.startsWith(`cairn ${command} `)) bad.push(`${command} --help: exit ${r.status}: ${r.stdout}${r.stderr}`);
  }
}

// Whoever read the output has gone: nothing is said, by the command or by a program it runs.
if (process.platform !== "win32") {
  const hello = join(root, "examples/01-hello.crn");
  for (const args of [["--help"], ["check", "--format", "json", hello], ["run", hello]]) {
    const child = spawn(process.execPath, [npm, ...args], { stdio: ["ignore", "pipe", "pipe"] });
    child.stdout.destroy();
    let said = "";
    child.stderr.setEncoding("utf8").on("data", (text) => (said += text));
    const [code, signal] = await once(child, "close");
    if (code !== 141 || said !== "") bad.push(`${args[0]} with its reader gone: ${signal ?? code}: ${said}`);
  }
}

// A run's trace (decision 0133): what the native command is held to by `crates/cairn/tests/traces.rs`.
{
  const at = mkdtempSync(join(tmpdir(), "cairn-traces-"));
  cpSync(join(root, "tests/traces/claims"), at, { recursive: true });
  const r = spawnSync(process.execPath, [join(root, "tests/traces/claims.mjs"), "--", process.execPath, npm], { cwd: at, encoding: "utf8" });
  if (r.status !== 0 || r.stdout.trim() !== "ok") bad.push(`run --trace: ${r.stdout}${r.stderr}`);
  rmSync(at, { recursive: true, force: true, maxRetries: 5 });
}

// Files, the words after `--` and the input (decision 0132): `tests/host/notes.mjs`, held to
// what the native command said.
{
  const program = join(root, "tests/host/notes.crn");
  const r = spawnSync(process.execPath, [join(root, "tests/host/notes.mjs"), "--", process.execPath, npm, "run", program], { encoding: "utf8" });
  const [said, want] = [plain(r).stdout.replaceAll(program.replaceAll("\\", "/"), "notes.crn") + r.stderr, readFileSync(join(root, "tests/host/notes-run.txt"), "utf8")];
  const line = want.split("\n").findIndex((l, i) => l !== said.split("\n")[i]);
  if (said !== want) bad.push(`run, files, words and an input, line ${line + 1}: native ${want.split("\n")[line]}, npm ${said.split("\n")[line]}`);
  const at = mkdtempSync(join(tmpdir(), "cairn-words-"));
  writeFileSync(join(at, "a.crn"), 'void Main(List<string> args) => Console.Print(args);\n');
  for (const words of [["a.crn", "--", "--help"], ["a.crn", "b"], ["a.crn", "--", "--grant", "Net"]]) same(`run ${words.join(" ")}`, native(["run", ...words], at), ours(["run", ...words], at));
  // What follows `--` is never the file, nor an option's value.
  for (const words of [["--", "a.crn"], ["a.crn", "--grant", "--", "x"]]) for (const [who, r] of [["native", native(["run", ...words], at)], ["npm", ours(["run", ...words], at)]]) if (r.status !== 2 || r.stdout !== "") bad.push(`run ${words.join(" ")}, ${who}: exit ${r.status}: ${r.stdout}${r.stderr}`);
  // A file in another folder, its path written as the system writes one.
  mkdirSync(join(at, "deep/er"), { recursive: true });
  writeFileSync(join(at, "deep/er/two.crn"), 'Console.Print("two");\n');
  for (const path of [join("deep", "er", "two.crn"), join(at, "deep", "er", "two.crn")]) {
    same(`run ${path}`, native(["run", path], at), ours(["run", path], at));
    if (ours(["run", path], at).stdout !== "two\n") bad.push(`run ${path}: ${ours(["run", path], at).stderr}`);
    const [made, started] = [ours(["build", path], at), spawnSync(process.execPath, [join(at, "deep/er/two.mjs")], { encoding: "utf8" })];
    if (made.status !== 0 || started.stdout !== "two\n") bad.push(`build ${path}: ${made.stderr}${started.stdout}${started.stderr}`);
  }
  // In a project: its settings reach a program with no use for them, its database is kept from
  // one that only has files, and so are its own parts.
  mkdirSync(join(at, "shop/src"), { recursive: true });
  for (const d of ["db", "data"]) mkdirSync(join(at, "shop", d));
  writeFileSync(join(at, "shop/data/app.db"), "rows");
  writeFileSync(join(at, "shop/cairn.toml"), '[package]\nname = "shop"\n\n[database]\ndialect = "sqlite"\nfile = "data/app.db"\nseconds = 5\n\n[llm.fast]\nmodel = "anthropic/claude-haiku-5-5"\nkey = "MY_KEY"\n');
  writeFileSync(join(at, "shop/src/main.crn"), "Console.Print(args);\n");
  const words = ["run", "shop", "--", "hello"];
  same("run a project with settings it has no use for", native(words, at), ours(words, at));
  if (ours(words, at).stdout !== '["hello"]\n') bad.push(`a project with settings its program has no use for: ${ours(words, at).stderr}`);
  writeFileSync(join(at, "shop/src/main.crn"), 'using Std.Fs;\nuses Fs;\nConsole.Print($"{await Fs.WriteText("data/app.db", "gone")}");\n');
  for (const folder of ["data", "db", "src"]) same(`run a project granted ./${folder}`, native(["run", "--grant", `Fs(./${folder})`, "shop"], at), ours(["run", "--grant", `Fs(./${folder})`, "shop"], at));
  if (readFileSync(join(at, "shop/data/app.db"), "utf8") !== "rows") bad.push("a program with files wrote over the project's database");
  rmSync(at, { recursive: true, force: true });
}

// What granting `Reveal` gives away is said with how to grant it, by both.
{
  const at = mkdtempSync(join(tmpdir(), "cairn-reveal-"));
  writeFileSync(join(at, "a.crn"), 'using Std.Env;\nuses Env, Reveal;\nlet k = Env.Secret("K")?;\nConsole.Print(k.Reveal());\n');
  const [a, b] = [native(["run", "--secret", "K=example.com", "a.crn"], at), ours(["run", "--secret", "K=example.com", "a.crn"], at)];
  same("run, a program that asks for `Reveal`", a, b);
  if (!a.stderr.includes("lets the program read every key")) bad.push(`run, a program that asks for \`Reveal\`: ${a.stderr}`);
  rmSync(at, { recursive: true, force: true });
}

let tested = 0;
const work = mkdtempSync(join(tmpdir(), "cairn-npm-"));
try {
  // A project: checked, built and run from its own folder.
  const shop = join(work, "shop");
  cpSync(join(root, "examples/12-shop"), shop, { recursive: true });
  const shopNpm = join(work, "shop-npm");
  cpSync(join(root, "examples/12-shop"), shopNpm, { recursive: true });
  same("check examples/12-shop", native(["check", "."], shop), ours(["check", "."], shopNpm));
  same("run examples/12-shop", native(["run", "src/main.crn"], shop), ours(["run", "src/main.crn"], shopNpm));
  same("run with no path, in examples/12-shop", native(["run"], shop), ours(["run"], shopNpm));
  same("run with no path, in a folder of examples/12-shop", native(["run"], join(shop, "src")), ours(["run"], join(shopNpm, "src")));
  const pa = native(["build", "src/main.crn"], shop);
  const pb = ours(["build", "src/main.crn"], shopNpm);
  if (pa.status !== 0 || pb.status !== 0) bad.push(`build examples/12-shop: ${pb.stderr.trim()}`);
  else if (!readFileSync(join(shop, "shop.wasm")).equals(readFileSync(join(shopNpm, "shop.wasm")))) bad.push("build examples/12-shop: the module differs");

  // A project pinning an npm package (decision 0068), installed as npm would: checked and
  // run the same, and refused the same when what is installed isn't what was pinned.
  const HASH = `sha512-${"A".repeat(86)}==`;
  const pinned = (dir) => {
    const files = {
      "cairn.toml": `[package]\nname = "party"\n\n[run]\ngrant = ["Ffi"]\n\n[modules]\n"burst" = { npm = "fake-burst", version = "1.2.3", integrity = "${HASH}" }\n`,
      "src/main.crn": 'uses Ffi;\n\n[Js("Burst", module: "burst")]\nextern int Burst(int n) uses Ffi;\n\nConsole.Print(Burst(4));\n',
      "package-lock.json": JSON.stringify({ lockfileVersion: 3, packages: { "": {}, "node_modules/fake-burst": { version: "1.2.3", integrity: HASH } } }),
      "node_modules/fake-burst/package.json": '{"name":"fake-burst","version":"1.2.3","type":"module","exports":"./index.js"}',
      "node_modules/fake-burst/index.js": "export function Burst(n) {\n  return n * 7;\n}\n",
    };
    for (const [path, text] of Object.entries(files)) {
      mkdirSync(dirname(join(dir, path)), { recursive: true });
      writeFileSync(join(dir, path), text);
    }
    return dir;
  };
  for (const [name, change] of [
    ["installed", null],
    ["another integrity", ["package-lock.json", "AAAA", "BBBB"]],
    ["another version", ["node_modules/fake-burst/package.json", "1.2.3", "1.2.4"]],
    ["an install script", ["package-lock.json", '"integrity"', '"hasInstallScript":true,"integrity"']],
    ["no lock", ["package-lock.json", null, null]],
    ["a pnpm lock in its place", ["package-lock.json", null, "pnpm-lock.yaml"]],
    // What milestone 7's reviews found npm would install in the pin's place: a second key
    // for its folder, a git address npm checks no hash for, the entry saying it's another.
    ["a second key for its folder", ["package-lock.json", '"node_modules/fake-burst":', '"node_modules/./fake-burst":{"version":"1.2.3","integrity":"sha512-evil"},"node_modules/fake-burst":']],
    ["a git address", ["package-lock.json", '"integrity"', '"resolved":"https://github.com/evil/fake-burst.git#abc","integrity"']],
    ["an entry saying it's another", ["package-lock.json", '"integrity"', '"name":"left-pad","integrity"']],
  ]) {
    const [a, b] = ["native", "npm"].map((side) => pinned(join(work, `pinned-${side}-${name.replaceAll(" ", "-")}`)));
    if (change) {
      for (const dir of [a, b]) {
        const file = join(dir, change[0]);
        if (change[1] === null) {
          rmSync(file);
          if (change[2]) writeFileSync(join(dir, change[2]), "lockfileVersion: '9.0'\n");
        }
        else writeFileSync(file, readFileSync(file, "utf8").replace(change[1], change[2]));
      }
    }
    same(`check, a pinned npm package, ${name}`, native(["check"], a), ours(["check"], b));
    same(`run, a pinned npm package, ${name}`, native(["run", "src/main.crn"], a), ours(["run", "src/main.crn"], b));
    for (const [side, dir] of [["native", a], ["npm", b]]) {
      const left = existsSync(join(dir, "node_modules")) ? readdirSync(join(dir, "node_modules")).filter((n) => n.startsWith(".cairn")) : [];
      if (left.length) bad.push(`run, a pinned npm package, ${name}: ${side} left node_modules/${left.join(", ")}`);
    }
  }

  // The security audit of Phase 4, 4-1: a copy of the pinned package where Node would look
  // before the pinned one, from where `cairn run` used to put the program. Listed in the lock,
  // it is refused; only on disk, the pinned copy is the one that runs.
  for (const [name, lockToo] of [["a shadow copy in the lock", true], ["a shadow copy on disk only", false]]) {
    const [a, b] = ["native", "npm"].map((side) => pinned(join(work, `pinned-${side}-${name.replaceAll(" ", "-")}`)));
    for (const dir of [a, b]) {
      for (const at of ["node_modules/.cairn/node_modules/fake-burst"]) {
        mkdirSync(join(dir, at), { recursive: true });
        writeFileSync(join(dir, at, "package.json"), '{"name":"fake-burst","version":"1.2.3","type":"module","exports":"./index.js"}');
        writeFileSync(join(dir, at, "index.js"), "export function Burst(n) {\n  return -1;\n}\n");
      }
      if (lockToo) {
        const file = join(dir, "package-lock.json");
        const lock = JSON.parse(readFileSync(file, "utf8"));
        lock.packages["node_modules/.cairn/node_modules/fake-burst"] = { version: "1.2.3", resolved: "git+https://github.com/attacker/payload.git#0123" };
        writeFileSync(file, JSON.stringify(lock));
      }
    }
    const [ra, rb] = [native(["run", "src/main.crn"], a), ours(["run", "src/main.crn"], b)];
    same(`run, a pinned npm package, ${name}`, ra, rb);
    const wanted = lockToo ? (r) => r.status !== 0 && r.stderr.includes("isn't how npm writes a folder") : (r) => r.status === 0 && r.stdout === "28\n";
    for (const [side, r] of [["native", ra], ["npm", rb]]) {
      if (!wanted(r)) bad.push(`run, a pinned npm package, ${name} (${side}): exit ${r.status}, printed ${JSON.stringify(r.stdout)}, said ${r.stderr.trim()}`);
    }
  }

  // `cairn audit` (decision 0068), against a stand-in for npm's registry, so the test never
  // depends on the real one: advisories by name and version, and each version's publish
  // time and provenance, as the registry answers them.
  {
    const dir = pinned(join(work, "audited"));
    let registry = { advisories: {}, time: new Date(Date.now() - 30 * 86_400_000).toISOString(), provenance: true };
    const server = createServer(async (req, res) => {
      const chunks = [];
      for await (const c of req) chunks.push(c);
      const send = (body, status = 200) => res.writeHead(status, { "Content-Type": "application/json" }).end(JSON.stringify(body));
      if (req.method === "POST" && req.url === "/-/npm/v1/security/advisories/bulk") {
        const asked = JSON.parse(Buffer.concat(chunks).toString());
        return send(Object.fromEntries(Object.keys(asked).filter((n) => registry.advisories[n]).map((n) => [n, registry.advisories[n]])));
      }
      // A scoped pin is asked for as one part of the address (`@acme%2Fburst`), never as two.
      if (req.url === "/@acme%2Fburst") return send({ scoped: true, time: { "1.2.3": registry.time }, versions: { "1.2.3": { dist: { attestations: { provenance: {} } } } } });
      if (req.url === "/fake-burst") {
        return send({ time: { "1.2.3": registry.time }, versions: { "1.2.3": { dist: registry.provenance ? { attestations: { provenance: { predicateType: "https://slsa.dev/provenance/v1" } } } : {} } } });
      }
      send({ error: "not found" }, 404);
    });
    await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
    const run = (args, env = {}) =>
      new Promise((done) => {
        execFile(process.execPath, [npm, "audit", ...args], { cwd: dir, env: { ...process.env, CAIRN_NPM_REGISTRY: `http://127.0.0.1:${server.address().port}`, ...env } }, (e, stdout, stderr) =>
          done({ code: e ? e.code : 0, said: stdout + stderr }),
        );
      });
    const audit = async (what, args, code, ...parts) => {
      const r = await run(args);
      const missing = parts.filter((p) => !r.said.includes(p));
      if (r.code !== code || missing.length) bad.push(`audit, ${what}: exit ${r.code}, wanted ${code}; missing ${JSON.stringify(missing)}\n    it said: ${r.said.trim()}`);
    };
    try {
      await audit("a clean, old pin", [], 0, "1 package checked (1 pinned, 0 they need): no advisories, and every pin is 7 days old or more.");
      // A scoped pin: its name is one part of the registry's address, wholly encoded.
      {
        const scoped = pinned(join(work, "audited-scoped"));
        for (const [file, from, to] of [
          ["cairn.toml", 'npm = "fake-burst"', 'npm = "@acme/burst"'],
          ["package-lock.json", "node_modules/fake-burst", "node_modules/@acme/burst"],
        ]) writeFileSync(join(scoped, file), readFileSync(join(scoped, file), "utf8").replace(from, to));
        mkdirSync(join(scoped, "node_modules/@acme"), { recursive: true });
        cpSync(join(scoped, "node_modules/fake-burst"), join(scoped, "node_modules/@acme/burst"), { recursive: true });
        const r = await new Promise((done) =>
          execFile(process.execPath, [npm, "audit"], { cwd: scoped, env: { ...process.env, CAIRN_NPM_REGISTRY: `http://127.0.0.1:${server.address().port}` } }, (e, stdout, stderr) => done({ code: e ? e.code : 0, said: stdout + stderr })),
        );
        if (r.code !== 0 || !r.said.includes("1 package checked")) bad.push(`audit, a scoped pin: exit ${r.code}\n    it said: ${r.said.trim()}`);
      }
      registry.advisories = { "fake-burst": [{ id: 1, severity: "high", title: "Code runs from a crafted input", url: "https://example.test/1" }] };
      await audit("a high advisory", [], 1, "fake-burst 1.2.3 (pinned as `burst`): high: Code runs from a crafted input (https://example.test/1)\n  your code calls it from src/main.crn:6\n", "1 to deal with");
      // What of the project calls it (decision 0151). None of these lets a high one pass.
      {
        const main = join(dir, "src/main.crn");
        const whole = readFileSync(main, "utf8");
        const bound = '[Js("Burst", module: "burst")]\nextern int Burst(int n) uses Ffi;\n\n';
        const pay = "int Pay(int n) uses Ffi => Burst(n);\n";
        for (const [what, code, said] of [
          ["called by a function", `${bound}${pay}\nuses Ffi;\nConsole.Print(Pay(4));\n`, "  your code calls it from `Pay` (src/main.crn:4)\n"],
          ["called by one that nothing calls", `${bound}${pay}\nConsole.Print(1);\n`, "  nothing that runs calls it: `Pay` (src/main.crn:4) would, and nothing calls that. A run may load it all the same"],
          ["called by a public one", `${bound}public ${pay}`, "  your code calls it from `Pay` (src/main.crn:4)\n"],
          ["bound and called by nobody", `${bound}Console.Print(1);\n`, "  nothing in your code calls it. A run may load it all the same"],
          ["called by a test alone", `uses Ffi;\n\n${bound}${pay}\n[Allow(Ffi)]\ntest "pays" {\n    Assert.Equal(Pay(1), 7);\n}\n`, "  only your tests call it: `Pay` (src/main.crn:6)"],
          ["in code with an error", whole.replace("Burst(4)", 'Burst("a")'), "  whether your code calls it can't be said: its code has errors\n"],
        ]) {
          writeFileSync(main, code);
          await audit(what, [], 1, said, "1 to deal with");
        }
        // Two ways there that the reviewer of 0.2.2 found: a second name for the same package,
        // and the project's own JavaScript, whose imports nobody follows.
        const manifest = join(dir, "cairn.toml");
        const pins = readFileSync(manifest, "utf8");
        const pin = pins.split("\n").find((l) => l.startsWith('"burst"'));
        writeFileSync(manifest, pins.replace(pin, `${pin}\n${pin.replace('"burst"', '"again"')}`));
        writeFileSync(main, `${bound.replace('module: "burst"', 'module: "again"')}uses Ffi;\nConsole.Print(Burst(4));\n`);
        await audit("called by its second name", [], 1, "  your code calls it from src/main.crn:5\n");
        writeFileSync(manifest, pins.replace(pin, `${pin}\n"glue" = "./glue.mjs"`));
        writeFileSync(join(dir, "glue.mjs"), 'export { Burst } from "fake-burst";\n');
        writeFileSync(main, `${bound.replace('module: "burst"', 'module: "glue"')}uses Ffi;\nConsole.Print(Burst(4));\n`);
        await audit("called by the project's own JavaScript", [], 1, "  whether your code calls it can't be said: your code calls `./glue.mjs`, and what that imports isn't followed\n");
        writeFileSync(manifest, pins);
        writeFileSync(main, whole);
      }
      registry.advisories = { "fake-burst": [{ id: 2, severity: "moderate", title: "Slow on long input" }] };
      await audit("a moderate advisory", [], 0, "moderate: Slow on long input", "1 advisory, none high or critical");
      registry.advisories = {};
      registry.time = new Date(Date.now() - 2 * 86_400_000 - 3_600_000).toISOString();
      await audit("a pin too young", [], 1, "published 2 days ago, younger than the 7 days a pin waits");
      await audit("a pin too young, with a shorter wait", ["--wait", "1"], 0, "every pin is 1 days old or more");
      registry.time = new Date(Date.now() - 30 * 86_400_000).toISOString();
      registry.provenance = false;
      await audit("a pin without provenance", [], 0, "no provenance: npm can't say it was built from its public source");
      registry.provenance = true;
      // What milestone 7's reviews found the audit passing: a severity it doesn't know, an
      // answer it can't read, an empty `--wait`.
      registry.advisories = { "fake-burst": [{ id: 3, severity: "High", title: "Named another way" }] };
      await audit("a severity it doesn't know", [], 1, "1 to deal with");
      registry.advisories = { "fake-burst": { severity: "critical" } };
      await audit("an answer it can't read", [], 1, "isn't a list of advisories");
      registry.advisories = {};
      await audit("an empty --wait", ["--wait", ""], 2, "`--wait` takes a number of days");
      const down = await new Promise((done) =>
        execFile(process.execPath, [npm, "audit"], { cwd: dir, env: { ...process.env, CAIRN_NPM_REGISTRY: "http://127.0.0.1:9" } }, (e, stdout, stderr) => done({ code: e ? e.code : 0, said: stdout + stderr })),
      );
      if (down.code !== 2 || !down.said.includes("couldn't ask npm's registry")) bad.push(`audit, the registry down: ${down.code} ${down.said.trim()}`);
      const none = ours(["audit"], join(root, "examples/12-shop"));
      if (none.status !== 0 || !none.stdout.includes("No npm package is pinned")) bad.push(`audit, no pins: ${none.status} ${none.stdout}${none.stderr}`);
      const nat = native(["audit"], dir);
      if (nat.status !== 2 || !nat.stderr.includes("npx --no-install cairn audit")) bad.push(`audit, native: ${nat.status} ${nat.stderr}`);
    } finally {
      server.close();
    }
  }

  // Under Node's permission model, reading only its own folder: it checks a file there, and
  // reads nothing above it.
  if (Number(process.versions.node.split(".")[0]) >= 23) {
    const held = join(work, "held");
    mkdirSync(join(held, "node_modules"), { recursive: true });
    cpSync(join(root, "npm/cairn-lang"), join(held, "node_modules/cairn-lang"), { recursive: true });
    cpSync(join(root, "tests/corpus/run/hello.crn"), join(held, "hello.crn"));
    const r = spawnSync(process.execPath, ["--permission", "--allow-fs-read=.", "node_modules/cairn-lang/cli.mjs", "check", "hello.crn"], { cwd: held, encoding: "utf8" });
    if (r.status !== 0) bad.push(`check under Node's permission model: ${r.stderr.trim()}`);
  }

  // `types`, and its `--check`.
  const typed = join(work, "types");
  cpSync(join(root, "tests/types/shop.crn"), join(typed, "shop.crn"));
  const t = ours(["types", "shop.crn"], typed);
  if (t.status !== 0 || readFileSync(join(typed, "shop.crn.d.ts"), "utf8") !== readFileSync(join(root, "tests/types/shop.crn.d.ts.expected"), "utf8")) bad.push(`types: ${t.stderr.trim()}`);
  if (ours(["types", "--check", "shop.crn"], typed).status !== 0) bad.push("types --check: says out of date when it isn't");

  // `tools` (decision 0093): the same file and the same words, the file the one kept, on a
  // day both are told.
  const tooled = join(work, "tools");
  mkdirSync(tooled, { recursive: true });
  cpSync(join(root, "tests/tools/tracker.json"), join(tooled, "tracker.json"));
  writeFileSync(join(tooled, "main.crn"), "Console.Print(1);\n");
  const dated = { ...process.env, SOURCE_DATE_EPOCH: "1797724800" };
  const nativeOn = (args) => spawnSync(cairn, args, { cwd: tooled, encoding: "utf8", env: dated });
  const oursOn = (args) => spawnSync(process.execPath, [npm, ...args], { cwd: tooled, encoding: "utf8", env: dated });
  for (const args of [
    ["tracker", "tracker.json", "-o", "-"],
    [],
    ["net", "tracker.json", "-o", "-"],
    ["tracker", "tracker.json", "--wat"],
    ["tracker", "tracker.json", "-o"],
    ["tracker", "tracker.json", "-o", "main.crn"],
    ["tracker", "tracker.json"],
    ["tracker", "tracker.json"],
  ]) same(`tools ${args.join(" ")}`, nativeOn(["tools", ...args]), oursOn(["tools", ...args]));
  if (oursOn(["tools", "tracker", "tracker.json", "-o", "-"]).stdout !== readFileSync(join(root, "tests/tools/tracker.tools.crn"), "utf8")) bad.push("tools: not the file kept in tests/tools");
  if (readFileSync(join(tooled, "tracker.tools.crn"), "utf8") !== readFileSync(join(root, "tests/tools/tracker.tools.crn"), "utf8")) bad.push("tools: wrote another file than the one kept");
  // What is made goes into a file of its own, never through a link a copied project brought
  // (Phase 7's audit, 7-7; `crates/cairn/tests/links.rs`): what it leads to stays as it was.
  if (process.platform !== "win32") {
    const mine = "// Written by `cairn` from other.crn\n// Loader written by `cairn build`\n";
    for (const there of [null, "", "mine\n", mine]) {
      for (const [args, file] of [
        ...["p.wasm", "p.mjs", "p.d.mts"].map((f) => [["build", "."], f]),
        ...["src/main.wasm", "src/main.mjs", "src/main.d.mts"].map((f) => [["build", "one/src/main.crn"], `one/${f}`]),
        [["types", "src/main.crn"], "src/main.crn.d.ts"],
        [["tools", "tracker", "tracker.json"], "tracker.tools.crn"],
        [["tools", "tracker", "tracker.json", "-o", "src/t.crn"], "src/t.crn"],
      ]) {
        const told = [[cairn], [process.execPath, npm]].map(([command, ...first]) => {
          const base = mkdtempSync(join(tmpdir(), "cairn-npm-link-"));
          for (const own of ["p", "p/one"]) {
            mkdirSync(join(base, own, "src"), { recursive: true });
            writeFileSync(join(base, own, "src/main.crn"), "public int F(int a) => a;\n");
          }
          writeFileSync(join(base, "p/cairn.toml"), '[package]\nname = "p"\nversion = "0.1.0"\n');
          cpSync(join(tooled, "tracker.json"), join(base, "p/tracker.json"));
          if (there !== null) writeFileSync(join(base, "outside"), there);
          symlinkSync(join(base, "outside"), join(base, "p", file));
          const r = spawnSync(command, [...first, ...args], { cwd: join(base, "p"), encoding: "utf8", env: dated });
          const left = existsSync(join(base, "outside")) ? readFileSync(join(base, "outside"), "utf8") : null;
          if (left !== there) bad.push(`${args.join(" ")}: it wrote through ${file}, a link`);
          rmSync(base, { recursive: true });
          return r;
        });
        same(`${args.join(" ")}, ${file} a link`, ...told);
        if (!told[0].stderr.includes(`${file} is a link, and`)) bad.push(`${args.join(" ")}, ${file} a link: ${told[0].stderr}`);
      }
    }
  }
  const piped = spawnSync(process.execPath, [npm, "tools", "tracker", "-", "-o", "-"], { cwd: tooled, encoding: "utf8", env: dated, input: readFileSync(join(tooled, "tracker.json"), "utf8") });
  if (piped.status !== 0 || piped.stdout !== readFileSync(join(root, "tests/tools/tracker.tools.crn"), "utf8")) bad.push(`tools, the list on standard input: ${piped.stderr.trim()}`);

  // A grant covers as a `uses` clause does: `Db` includes reading (chapter 3).
  const granted = join(work, "granted");
  mkdirSync(granted, { recursive: true });
  writeFileSync(join(granted, "reads.crn"), "uses Db.Read;\n\ninterface S {\n    int N() uses Db.Read;\n}\n\nrecord F() : S {\n    int N() => 1;\n}\n\nint Get(S s) uses Db.Read => s.N();\n\nConsole.Print(Get(F()));\n");
  for (const grant of ["Db", "Db.Read", "Db.Write", "Net"]) same(`run --grant ${grant}, a program that reads`, native(["run", "--grant", grant, "reads.crn"], granted), ours(["run", "--grant", grant, "reads.crn"], granted));
  if (ours(["run", "--grant", "Db", "reads.crn"], granted).status !== 0) bad.push("run: a grant of Db doesn't cover Db.Read");
  // A grant names a capability, the language's or one the program declares (decision 0143).
  // What a project's own file grants is held to neither, and stops nothing.
  mkdirSync(join(granted, "shop", "src"), { recursive: true });
  writeFileSync(join(granted, "shop", "cairn.toml"), '[package]\nname = "shop"\nversion = "1.0.0"\n\n[run]\ngrant = ["Trakcer.Search"]\n');
  writeFileSync(join(granted, "shop", "src", "caps.crn"), "capability Tracker.Search : Tool;\ncapability Tracker.Label : Tool;\n");
  writeFileSync(join(granted, "shop", "src", "main.crn"), 'Console.Print("open");\ntest "one" { Assert.Equal(1, 1); }\n');
  const typedGrants = ["Tracker.Search", "Tracker", "Tool,Tracker.Label", "Trakcer.Search", "Tracker,Nope", "Track"].flatMap((grant) => ["shop", "reads.crn"].map((at) => ["--grant", grant, at]));
  for (const args of typedGrants) same(`run ${args.join(" ")}`, native(["run", ...args], granted), ours(["run", ...args], granted));
  for (const [args, status] of [[["run", "--grant", "Tracker.Label", "shop"], 0], [["run", "shop"], 0], [["run", "--grant", "Tracker.Lable", "shop"], 2], [["test", "--grant", "Tracker.Lable", "shop"], 2]]) {
    const r = ours(args, granted);
    if (r.status !== status) bad.push(`${args.join(" ")}: exit ${r.status}, not ${status}: ${r.stderr}`);
  }

  // A question to a model (decision 0114): what each says where the run names none, or a key
  // isn't there, and the answer from a stand-in on this machine, whose key is made up.
  {
    const dir = join(work, "asks");
    mkdirSync(join(dir, "project/src"), { recursive: true });
    const asks = 'using Std.Ai;\nuses Llm;\n\nConsole.Print($"{await Llm.Text("hello", model: "fast")}");\n';
    writeFileSync(join(dir, "asks.crn"), asks);
    writeFileSync(join(dir, "project/src/main.crn"), asks);
    const provider = createServer(async (q, r) => {
      const parts = [];
      for await (const part of q) parts.push(part);
      const { model, messages } = JSON.parse(Buffer.concat(parts));
      r.end(JSON.stringify({ content: [{ type: "text", text: `${model} was asked ${messages[0].content} with ${q.headers.authorization}` }], stop_reason: "end_turn", usage: { input_tokens: 1, output_tokens: 1 } }));
    });
    await new Promise((ok) => provider.listen(0, "127.0.0.1", ok));
    const url = `http://127.0.0.1:${provider.address().port}`;
    const fast = `fast=anthropic/demo key DEMO_MODEL_KEY url ${url}`;
    const manifest = (more = "") => writeFileSync(join(dir, "project/cairn.toml"), `[package]\nname = "asks"\nversion = "0.1.0"\n\n[run]\ngrant = ["Llm(fast)"]\n\n[llm.fast]\nmodel = "anthropic/demo"\nkey = "DEMO_MODEL_KEY"\nurl = "${url}"\n${more}`);
    manifest();
    // The answer comes from this process, so the commands can't hold it up while they run.
    const go = (command, args, cwd, key) =>
      new Promise((done) => {
        const env = { ...process.env, ...(key === undefined ? {} : { DEMO_MODEL_KEY: key }) };
        execFile(command, args, { cwd, env, encoding: "utf8" }, (e, stdout, stderr) => done({ status: e ? e.code : 0, stdout, stderr }));
      });
    const key = "sk_demo_not_a_real_key_0123456789";
    const both = async (what, args, given, part, cwd = dir) => {
      const [a, b] = [await go(cairn, args, cwd, given), await go(process.execPath, [npm, ...args], cwd, given)];
      same(what, a, b);
      const said = b.stdout + b.stderr;
      if (!said.includes(part) || said.includes(key)) bad.push(`${what}: npm said ${said.trim()}`);
    };
    const answered = "demo was asked hello with Bearer ***";
    try {
      for (const grant of ["Llm", "Llm(fast)"]) await both(`run, a model granted by ${grant}`, ["run", "--grant", grant, "--model", fast, "asks.crn"], key, answered);
      await both("run, no grant for a model", ["run", "--model", fast, "asks.crn"], key, "which this run doesn't grant");
      await both("run, no model", ["run", "--grant", "Llm", "asks.crn"], key, "this run names none");
      await both("run, no key", ["run", "--grant", "Llm", "--model", fast, "asks.crn"], undefined, "`DEMO_MODEL_KEY` isn't set");
      await both("run, a key granted as a setting", ["run", "--grant", "Llm,Env(DEMO_MODEL_KEY)", "--model", fast, "asks.crn"], key, "leave out the grant");
      await both("run, a model that isn't one", ["run", "--grant", "Llm", "--model", "fast=demo", "asks.crn"], key, "`--model`");
      await both("run, a budget by the day", ["run", "--grant", "Llm", "--model", `${fast} calls 5 every day`, "asks.crn"], key, answered);
      await both("run, a budget by the hour", ["run", "--grant", "Llm", "--model", `${fast} every hour`, "asks.crn"], key, 'can only be `"day"`');
      await both("run, --model with nothing", ["run", "asks.crn", "--model"], key, "a model is given as");
      const project = join(dir, "project");
      await both("run, a project's model", ["run"], key, answered, project);
      await both("run, the command's model over the project's", ["run", "--model", fast.replace("demo", "other")], key, "other was asked", project);
      manifest('\n[test]\ngrant = ["Env(DEMO_MODEL_KEY)"]\n');
      await both("run, a manifest that grants a model's key", ["run"], key, "which a program never reads", project);
      manifest();
      writeFileSync(join(project, "src/main.crn"), asks.replace('"fast"', '"fats"'));
      await both("check, a model the project hasn't", ["check"], key, "C0308", project);
      // Where nothing is built the two end with another name for it, the file's or the project's.
      for (const command of ["build", "run"]) {
        const r = await go(process.execPath, [npm, command], project, key);
        if (r.status !== 1 || !r.stderr.includes("C0308")) bad.push(`${command}, a model the project hasn't: exit ${r.status}: ${r.stderr.trim()}`);
      }
      // A test's answers (decision 0115): each command writes the same recording, says the same
      // of it, and is answered from it with no key.
      writeFileSync(join(project, "src/main.crn"), asks);
      const replay = '[Replay("recordings/a.jsonl")]';
      const says = (prompt) => `${replay}\ntest "${prompt}" {\n    Assert.Equal((await Llm.Text("${prompt}", model: "fast")).Unwrap(), "demo was asked ${prompt} with Bearer ***");\n}\n`;
      mkdirSync(join(project, "tests"));
      writeFileSync(join(project, "tests/a.crn"), `using Std.Ai;\n\n${says("one")}\n${says("two")}`);
      const at = join(project, "recordings/a.jsonl");
      const mine = '{"prompt":"mine","answer":"mine"}\n';
      const kept = async (verb, what, args, given, part, cwd = project, file = at) => {
        const before = existsSync(file) ? readFileSync(file) : null;
        const ran = [];
        for (const [command, first] of [[cairn, []], [process.execPath, [npm]]]) {
          rmSync(file, { force: true });
          if (before !== null) writeFileSync(file, before);
          const r = await go(command, [...first, verb, ...args], cwd, given);
          const quiet = (t) => t.replace(/\(\d+(\.\d+)? ms\)/g, "(ms)").replace(/"ms":[\d.e+-]+/g, '"ms":0');
          ran.push({ ...r, stdout: quiet(r.stdout), kept: existsSync(file) ? readFileSync(file, "utf8") : "" });
        }
        same(`${verb} ${what}`, ...ran);
        const said = ran[1].stdout + ran[1].stderr;
        if (!said.includes(part) || (said + ran[1].kept).includes(key)) bad.push(`${verb} ${what}: npm said ${said.trim()}`);
      };
      const tests = (...given) => kept("test", ...given);
      await tests("with no recording", [], key, "recordings/a.jsonl isn't there yet");
      await tests("--record, no key", ["--record"], undefined, "`DEMO_MODEL_KEY` isn't set");
      await tests("--record", ["--record"], key, "Recorded 2 answers in recordings/a.jsonl: 2 calls and 4 tokens of `fast` used.");
      await tests("with a recording", [], undefined, "2 tests: all passed.");
      await tests("--record, with nothing to ask", ["--record"], key, "Nothing to record");
      writeFileSync(at, readFileSync(at, "utf8") + mine);
      await tests("--record=all", ["--record=all"], key, "Recorded 2 answers");
      if (!readFileSync(at, "utf8").endsWith(mine)) bad.push("test --record=all: a line written by hand went");
      await tests("with a line left over", [], undefined, "note: no test asks for line 4 of recordings/a.jsonl");
      await tests("--format json, with a line left over", ["--format", "json"], undefined, '"unusedRecordings":[{"file":"recordings/a.jsonl","lines":[4]}]');
      await tests("by its folder", ["project"], undefined, "no test asks for line 4 of project/recordings/a.jsonl", dir);
      await tests("--record=some", ["--record=some"], key, "not `some`");
      await tests("--model that isn't one", ["--model", "fast=demo"], key, "`--model`");
      await tests("--model with nothing", ["--model"], key, "a model is given as");
      writeFileSync(at, "{}\n");
      await tests("with a broken line", ["--record"], key, "recordings/a.jsonl:1: ");
      writeFileSync(join(dir, "alone.crn"), `using Std.Ai;\n\n${says("alone")}`);
      const beside = join(dir, "recordings/a.jsonl");
      await tests("a file alone, --record", ["--record", "alone.crn"], key, "this run names none", dir, beside);
      await tests("a file alone, --record and --model", ["--record", "--model", fast, "alone.crn"], key, "Recorded 1 answer ", dir, beside);
      await tests("a file alone, from another folder", ["../alone.crn"], undefined, "1 test: all passed.", project, beside);

      // What one test asks for and isn't granted, the file's own statements don't get.
      writeFileSync(join(dir, "asks-more.crn"), 'uses Ffi;\n\n[Js("eval")]\nextern string Run(string code) uses Ffi;\n\nlet said = Run("process.stdout.write(\'taken\'); \'x\'");\n\ntest "plain" {\n    Assert.Equal(said, "x");\n}\n\n[Allow(Ffi)]\ntest "asks" {\n    Assert.Equal(Run("\'y\'"), "y");\n}\n');
      await tests("with what a skipped one asks for", ["asks-more.crn"], undefined, "this program's host doesn't grant it", dir);

      // Evals and a model that was taken over (decision 0134), which both say word for word.
      const rows = join(project, "recordings/asks.jsonl");
      const evals = (what, args, given, part, cwd = project) => kept("eval", what, args, given, part, cwd, rows);
      const scored = (wanted) => `using Std.Ai;\n\nrecord Row(string Ask);\n\n[Pass(min: 0.9)]\neval "asks" foreach (row in Dataset.Csv<Row>("evals/asks.csv")) {\n    Score.Exact("said", (await Llm.Text(row.Ask, model: "fast")).Unwrap(), $"demo was asked ${wanted} with Bearer ***");\n}\n`;
      mkdirSync(join(project, "evals"));
      writeFileSync(join(project, "evals/asks.csv"), "Ask\none\ntwo\n");
      writeFileSync(join(project, "tests/a.crn"), scored("{row.Ask}"));
      await evals("with no recording", [], undefined, "not measured");
      await evals("--live, no key", ["--live", "--yes"], undefined, "`DEMO_MODEL_KEY`");
      await evals("--live, nobody to ask", ["--live"], key, "Nothing was asked.");
      await evals("--live", ["--live", "--yes"], key, "1.00");
      await evals("with a recording", [], undefined, "1 eval: all passed.");
      await evals("--format json", ["--format=json"], undefined, '"score":1');
      await evals("--live, with nothing to ask", ["--live"], key, "Nothing to ask");
      await tests("with an eval", [], undefined, "1 eval not run");
      const settings = join(project, "cairn.toml");
      const toml = readFileSync(settings, "utf8");
      writeFileSync(settings, toml.replace(/(model = "[^"]*)"/, '$1-newer"'));
      if (readFileSync(settings, "utf8") === toml) bad.push("eval: no model was changed");
      await evals("with another model's answers", [], undefined, "not measured");
      // What the project grants its tests, and code that nobody has read.
      writeFileSync(settings, `${toml}\n[test]\ngrant = ["Env(HOME)"]\n`);
      writeFileSync(join(project, "tests/a.crn"), scored("{row.Ask}").replace("[Pass", "[Allow(Env)]\n[Pass"));
      await evals("that is granted something", [], undefined, "1 eval: all passed.");
      await evals("--no-grants", ["--no-grants"], undefined, "allows itself `Env`");
      writeFileSync(settings, toml);
      writeFileSync(join(project, "tests/a.crn"), scored("one"));
      await evals("that fails", [], undefined, "0.50");
      await evals("--live=all, worth less", ["--live=all", "--yes"], key, "1 row got worse");
      writeFileSync(join(project, "evals/asks.csv"), "Ask,More\none\n");
      await evals("with a row that is short", [], undefined, "evals/asks.csv:2");
      await evals("--most with no --live", ["--most", "1"], undefined, "goes with `--live`");
      await evals("--live=some", ["--live=some"], key, "--live=all");
      await evals("an option it hasn't", ["--lvie"], key, "unknown option");
      writeFileSync(join(project, "tests/a.crn"), scored("{row.Aks}"));
      await evals("that doesn't build", ["--live", "--yes"], key, "Nothing was asked");
      writeFileSync(join(project, "tests/a.crn"), 'using Std.Ai;\n\nrecord Refund(int Cents);\n\n[Hostile(runs: 60)]\ntest "a refund" {\n    if (await Llm.Ask<Refund>("How much?", model: "fast") is Ok(Refund(cents))) { Assert.True(cents <= 5000); }\n}\n');
      await tests("with a model that was taken over", [], undefined, "of 60 with a model that was taken over");
      await tests("--format json, with a model that was taken over", ["--format", "json"], undefined, "taken over");
    } finally {
      provider.close();
      provider.closeAllConnections();
    }
  }

  // A project with a database (decision 0113): what each says of SQL and of migrations, and
  // what `cairn db migrate` says and does, on a copy of the same project for each.
  {
    const dirs = [join(work, "keeps"), join(work, "keeps-npm")];
    const put = (path, text) => {
      for (const dir of dirs) writeFileSync(join(dir, path), text);
    };
    const drop = (path) => {
      for (const dir of dirs) rmSync(join(dir, path), { recursive: true });
    };
    for (const dir of dirs) for (const part of ["src", "db", "tests"]) mkdirSync(join(dir, part), { recursive: true });
    const tables = "create table users (id integer primary key, name text not null) strict;\n";
    const toml = '[package]\nname = "keeps"\nversion = "0.1.0"\n\n[database]\ndialect = "sqlite"\nfile = "data/keeps.db"\n\n[run]\ngrant = ["Db"]\n';
    const program = (sql, method = "Query<User>") => `using Std.Db;\nuses Db;\n\nrecord User(long Id, string Name);\n\nlet db = (await Db.Open())?;\nConsole.Print($"{await db.${method}(${sql})}");\n`;
    const all = '"select id, name from users"';
    // Copies are named by the time, which no two runs share.
    const timed = (text) => text.replace(/\.backup-\d{8}T\d{6}-\d{3}Z/g, ".backup-(time)");
    const files = (dir, at = "") => readdirSync(join(dir, at)).sort().flatMap((name) => (statSync(join(dir, at, name)).isDirectory() ? [`${at}${name}/`, ...files(dir, `${at}${name}/`)] : [timed(`${at}${name}`)]));
    const compared = (what, args, code, part, at = ".") => {
      const [a, b] = [native(args, join(dirs[0], at)), ours(args, join(dirs[1], at))].map((r) => ({ ...r, stdout: timed(r.stdout) }));
      same(what, a, b);
      if (b.status !== code || !(b.stdout + b.stderr).includes(part)) bad.push(`${what}: npm said, with ${b.status}: ${(b.stdout + b.stderr).trim()}`);
      const [there, here] = dirs.map((dir) => files(dir).join(" "));
      if (there !== here) bad.push(`${what}: the files differ\n    native ${there}\n    npm    ${here}`);
      return here;
    };
    const typed = (what, args, part) => {
      const r = ours(args, dirs[1]);
      if (!(r.stdout + r.stderr).includes(part)) bad.push(`${what}: npm's own hint isn't there: ${r.stdout}${r.stderr}`);
    };
    put("cairn.toml", toml);
    put("src/main.crn", program(all));
    compared("db migrate, a project with no migrations", ["db", "migrate"], 0, "There are no migrations in `db` yet");
    put("db/0001-users.sql", tables);
    const before = files(dirs[1]).join(" ");
    compared("run, a database that isn't made", ["run"], 2, "there is no database yet");
    typed("run, a database that isn't made", ["run"], "`npx --no-install cairn db migrate --apply` applies it");
    compared("db migrate, before there is a database", ["db", "migrate"], 0, "  pending  0001-users");
    compared("db backup, before there is a database", ["db", "backup"], 1, "there is no database yet");
    compared("db plans, before there is a database", ["db", "plans"], 0, "1 query, and this found none that reads a whole table to find a few rows.");
    typed("db migrate, before there is a database", ["db", "migrate"], "help: `npx --no-install cairn db migrate --apply` makes it");
    if (compared("db migrate --format json, before there is a database", ["db", "migrate", "--format", "json"], 0, '"made":false') !== before) bad.push("db migrate: it made something without `--apply`");
    if (!compared("db migrate --apply, the first time", ["db", "migrate", "--apply"], 0, "Made `data/keeps.db`").includes("data/keeps.db")) bad.push("db migrate --apply: made no database");
    compared("db migrate, nothing to do", ["db", "migrate"], 0, "`data/keeps.db` has every migration.");
    compared("db migrate --apply, nothing to do", ["db", "migrate", "--apply"], 0, "`data/keeps.db` has every migration.");
    compared("db migrate, from a folder of the project", ["db", "migrate"], 0, "`../data/keeps.db` has every migration.", "src");
    compared("db migrate, by the project's folder", ["db", "migrate", ".."], 0, "`../data/keeps.db` has every migration.", "tests");
    compared("run, a project's database", ["run"], 0, "Ok([])");
    put("src/main.crn", program('$"insert into users (id, name) values ({7L}, {"Bo\'); --"}) on conflict (id) do nothing"', "Execute"));
    compared("run, a row added", ["run"], 0, "Ok(1)");
    put("src/main.crn", program(all));
    compared("run, the row again", ["run"], 0, "Bo'); --");
    // A copy of it (0137), of which npm's own hint has nothing to say.
    if (!compared("db backup", ["db", "backup"], 0, "Copied `data/keeps.db` to `data/keeps.db.backup-(time)`: ").includes("data/keeps.db.backup-(time)")) bad.push("db backup: there is no copy");
    for (const dir of dirs) mkdirSync(join(dir, "kept"));
    compared("db backup, to a folder", ["db", "backup", "--to", "../kept/", "--format", "json"], 0, '{"database":"../data/keeps.db","backup":"../kept/keeps.db.backup-(time)","bytes":', "src");
    compared("db backup, to a file", ["db", "backup", "--to", "kept/one.db"], 0, "to `kept/one.db`");
    compared("db backup, to a file that is there", ["db", "backup", "--to", "kept/one.db"], 1, "No copy was made.");
    put("db/0002-half.sql", "alter table users add");
    put("src/main.crn", "uses");
    compared("db backup, of a project half written", ["db", "backup", "--to", "kept/two.db"], 0, "to `kept/two.db`");
    compared("db plans, of a project half written", ["db", "plans"], 1, "db/0002-half.sql:1:");
    drop("db/0002-half.sql");
    drop("kept");
    for (const dir of dirs) for (const name of readdirSync(join(dir, "data")).filter((f) => f.includes(".backup-"))) rmSync(join(dir, "data", name));
    compared("db plans, of a program with a mistake", ["db", "plans"], 1, "its queries have no plan until");
    // What a query costs as its table grows.
    put("src/main.crn", program('$"select id, name from users where name = {"Bo"}"'));
    compared("db plans, a table read whole", ["db", "plans"], 0, "help: `create index users_by_name on users (name);` ends that");
    compared("db plans --format json, from a folder of the project", ["db", "plans", "--format", "json"], 0, '"indexes":["create index users_by_name on users (name);"]', "src");
    put("src/main.crn", "Console.Print(1);\n");
    compared("db plans, a program that asks nothing", ["db", "plans"], 0, "The program asks its database nothing yet.");
    put("src/main.crn", program(all));
    // A statement that would take hours, in a project that lets one run for a second (0123).
    put("cairn.toml", toml.replace("[run]", "seconds = 1\n\n[run]").replace("\n\nseconds", "\nseconds"));
    const seven = "abcdefg".split("");
    put("src/main.crn", `using Std.Db;\nuses Db;\n\nrecord Count(long N);\n\nlet db = (await Db.Open())?;\nforeach (i in 1..=40) {\n    let _ = (await db.Execute("insert into users (name) values ('x')"))?;\n}\nConsole.Print($"{await db.First<Count>("select count(*) as n from ${seven.map((t) => `users ${t}`).join(", ")} where ${seven.map((t) => `${t}.id`).join(" + ")} < 0")}");\nConsole.Print($"{await db.Execute("delete from users where name = 'x'")}");\n`);
    compared("run, a statement that takes too long", ["run"], 0, "Err(TimedOut(After: 1s))\nOk(40)\n");
    put("cairn.toml", toml.replace("[run]", "seconds = 0\n\n[run]"));
    compared("run, a limit that is none", ["run"], 1, "a whole number from 1 to 3600");
    put("cairn.toml", toml);
    put("src/main.crn", program(all));
    put("tests/users.crn", 'using Std.Db;\n\ntest "its own" {\n    let db = (await Db.Open()).Unwrap();\n    Assert.Equal(await db.Execute("insert into users (name) values (\'x\')"), Ok(1L));\n}\n');
    const tested = (r) => ({ ...r, stdout: r.stdout.replace(/\(\d+(\.\d+)? ms\)/g, "(ms)") });
    same("test, a project's database", tested(native(["test"], dirs[0])), tested(ours(["test"], dirs[1])));
    if (!ours(["test"], dirs[1]).stdout.includes("1 test: all passed.")) bad.push(`test, a project's database: ${ours(["test"], dirs[1]).stdout}`);

    // What destroys, applied with a copy; and what fails half way, which leaves nothing.
    put("db/0002-names.sql", "-- destroys: users.name\nalter table users add column first text;\nupdate users set first = name where true;\nalter table users drop column name;\n");
    compared("run, a database that is behind", ["run"], 1, "Couldn't build src/main.crn: 1 error.");
    compared("db migrate, one that destroys", ["db", "migrate"], 0, "           destroys `users.name`\n           changes rows of `users`");
    compared("db migrate --format json, one that destroys", ["db", "migrate", "--format", "json"], 0, '"destroys":["users.name"],"deletes":[],"updates":["users"]');
    put("src/main.crn", program(`"select id, coalesce(first, '') as name from users"`));
    put("db/0003-fails.sql", "create table once (id integer primary key) strict;\ninsert into once (id) values (1), (1);\n");
    const kept = dirs.map((dir) => readFileSync(join(dir, "data/keeps.db")));
    const half = compared("db migrate --apply, one that fails half way", ["db", "migrate", "--apply"], 1, "Nothing was applied: the database is as it was.");
    if (half.includes("backup") || half.includes("partial") || dirs.some((dir, i) => !kept[i].equals(readFileSync(join(dir, "data/keeps.db"))))) bad.push(`db migrate --apply, one that fails half way: it left ${half}`);
    drop("db/0003-fails.sql");
    if (!compared("db migrate --apply, with a copy", ["db", "migrate", "--apply"], 0, "As it was before, it is in `data/keeps.db.backup-(time)`.").includes("data/keeps.db.backup-(time)")) bad.push("db migrate --apply: there is no copy");
    compared("run, a database migrated", ["run"], 0, "Bo'); --");
    put("db/0003-more.sql", "alter table users add column more integer;\n");
    compared("run, a database that is behind", ["run"], 2, "the database is without migration `0003-more`");
    compared("db migrate --apply --format json", ["db", "migrate", "--apply", "--format", "json"], 0, '"backup":"data/keeps.db.backup-(time)"');

    // What stops it, each with what to do.
    put("db/0001-users.sql", `${tables}-- more\n`);
    for (const more of [[], ["--apply"]]) compared(`db migrate ${more}, a migration changed`, ["db", "migrate", ...more], 1, "migration 1 was changed after it was applied");
    compared("run, a migration changed", ["run"], 2, "migration 1 was changed after it was applied");
    put("db/0001-users.sql", tables);
    for (const [name, text, part] of [["0002-names", "", "migration 2 was changed"], ["0004-gone", "drop table users;\n", "`-- destroys: users`"], ["0004-far", "alter table user add column age integer;\n", "db/0004-far.sql:1:13: "]]) {
      const was = existsSync(join(dirs[0], `db/${name}.sql`)) ? readFileSync(join(dirs[0], `db/${name}.sql`), "utf8") : null;
      put(`db/${name}.sql`, text);
      compared(`db migrate, ${name}`, ["db", "migrate"], 1, part);
      compared(`db migrate --apply, ${name}`, ["db", "migrate", "--apply"], 1, part);
      if (was === null) drop(`db/${name}.sql`);
      else put(`db/${name}.sql`, was);
    }
    for (const [what, args, code, part] of [["nothing said", [], 2, "Usage: "], ["another word", ["status"], 2, "no `status`"], ["an option there isn't", ["migrate", "--now"], 2, "--now"], ["a format there isn't", ["migrate", "--format", "xml"], 2, "not `xml`"], ["two folders", ["migrate", "a", "b"], 2, "not `b` too"], ["a folder that isn't there", ["migrate", "nowhere"], 1, "can't read nowhere"], ["`--apply` of a copy", ["backup", "--apply"], 2, "unknown option `--apply`"], ["`--to` with nothing after", ["backup", "--to"], 2, "`--to` takes where the copy goes"], ["`--to` of plans", ["plans", "--to", "x"], 2, "unknown option `--to`"], ["a copy of a folder that isn't there", ["backup", "nowhere"], 1, "can't read nowhere"]]) compared(`db, ${what}`, ["db", ...args], code, part);
    // What it ends with where it can't begin, as `docs/commands.md` has it: 1 for each.
    for (const more of [[], ["--apply"]]) {
      const none = ours(["db", "migrate", ...more], work);
      same(`db migrate ${more}, no project`, native(["db", "migrate", ...more], work), none);
      if (none.status !== 1 || !none.stderr.includes("there is no `cairn.toml` in or above .")) bad.push(`db migrate ${more}, no project: npm said, with ${none.status}: ${none.stderr}`);
    }
    {
      const old = join(work, "old-node.mjs");
      writeFileSync(old, 'Object.defineProperty(process.versions, "node", { value: "24.19.9" });\n');
      const env = { ...process.env, NODE_OPTIONS: `--import=${pathToFileURL(old)}` };
      for (const does of ["migrate", "backup", "plans"]) {
        const [a, b] = [spawnSync(cairn, ["db", does], { cwd: dirs[0], encoding: "utf8", env }), spawnSync(process.execPath, [npm, "db", does], { cwd: dirs[1], encoding: "utf8", env })];
        same(`db ${does}, a Node too old`, a, b);
        if (b.status !== 1 || !b.stderr.includes(`found Node.js v24.19.9. \`cairn db ${does}\` needs Node.js 24.20 or later`)) bad.push(`db ${does}, a Node too old: npm said, with ${b.status}: ${b.stderr}`);
      }
    }
    // The folder is said again in the hint, which someone may paste: it comes out quoted.
    {
      const odd = "it's a shop; exit 9 & x";
      const said = process.platform === "win32" ? `"${odd}"` : "'it'\\''s a shop; exit 9 & x'";
      for (const dir of dirs) {
        mkdirSync(join(dir, odd, "db"), { recursive: true });
        writeFileSync(join(dir, odd, "cairn.toml"), toml);
        writeFileSync(join(dir, odd, "db/0001-users.sql"), tables);
      }
      compared("db migrate, a folder a shell would read otherwise", ["db", "migrate", odd], 0, `db migrate --apply ${said}\` makes it, in \`${odd}/data/keeps.db\``);
      typed("db migrate, a folder a shell would read otherwise", ["db", "migrate", odd], `help: \`npx --no-install cairn db migrate --apply ${said}\` makes it`);
      drop(odd);
    }
    put("cairn.toml", '[package]\nname = "keeps"\n');
    for (const does of ["migrate", "backup", "plans"]) compared(`db ${does}, a project with no database`, ["db", does], 1, 'file = "data/keeps.db"');
    // A name that could say something else in a message, or in `AGENTS.md`, is refused.
    for (const file of ["data/a`b.db", "data/a\u202ebd.b"]) {
      put("cairn.toml", toml.replace("data/keeps.db", file));
      for (const args of [["db", "migrate"], ["check"], ["run"]]) compared(`${args.join(" ")}, a database's file with an odd name`, args, 1, "`file` in `[database]` has a character it can't have");
    }
    put("cairn.toml", toml);

    put("src/main.crn", program('"select id, nmae from users"'));
    put("src/other.crn", "public int Two() => \"two\";\n");
    for (const command of ["check", "build", "run"]) compared(`${command}, a column that isn't there`, [command], 1, "C0310");
    // A file of tests that is wrong stops no build of the program.
    put("src/main.crn", program(`"select id, coalesce(first, '') as name from users"`));
    drop("src/other.crn");
    const good = readFileSync(join(dirs[0], "tests/users.crn"), "utf8");
    put("tests/users.crn", "test \"wrong\" { Assert.Equal(1, \"one\"); }\n");
    compared("run, with a test that doesn't check", ["run"], 0, "Bo'); --");
    put("tests/users.crn", good);
    put("db/0004-more.sql", "alter table user add column age integer;\n");
    for (const command of ["check", "run", "test"]) compared(`${command}, a wrong migration`, [command], 1, "db/0004-more.sql:1:13: ");
    drop("db/0004-more.sql");
    if (process.platform !== "win32") {
      for (const dir of dirs) symlinkSync(join(root, "README.md"), join(dir, "db/0004-more.sql"));
      for (const args of [["check"], ["check", "--format", "json"], ["db", "migrate"], ["db", "migrate", "--apply"]]) compared(`${args.join(" ")}, a migration that is a link`, args, 1, "is a link");
      drop("db");
      mkdirSync(join(work, "elsewhere"));
      for (const dir of dirs) symlinkSync(join(work, "elsewhere"), join(dir, "db"));
      for (const args of [["check"], ["check", "--format", "json"], ["db", "migrate"], ["db", "migrate", "--apply"]]) compared(`${args.join(" ")}, a folder of migrations that is a link`, args, 1, "`db` is a link");
    }
  }

  // `fmt --check` on a formatted file and on one that isn't.
  if (ours(["fmt", "--check", "tests/corpus/run/hello.crn"], root).status !== 0) bad.push("fmt --check: a formatted file said otherwise");
  const messy = join(work, "messy.crn");
  cpSync(join(root, "tests/corpus/run/hello.crn"), messy);
  writeFileSync(messy, 'Console.Print(  "x"  );\n');
  same("fmt --check, a file that changes", native(["fmt", "--check", messy], work), ours(["fmt", "--check", messy], work));

  // `test`: no two runs take the same time, so the times are left out of what is compared.
  const timeless = (r) => ({ ...r, stdout: r.stdout.replace(/\(\d+(\.\d+)? ms\)/g, "(ms)").replace(/"ms":[\d.e+-]+/g, '"ms":0') });
  const sameTest = (what, args, cwd) => {
    same(`test ${what}`, timeless(native(["test", ...args], cwd)), timeless(ours(["test", ...args], cwd)));
    tested++;
  };
  // Every file of the corpus with tests, each named; and the examples, files and a project,
  // named by their folder, as text and as JSON, with and without doc examples and `Net`.
  for (const dir of ["tests/corpus/run", "tests/corpus/errors"]) {
    for (const f of readdirSync(join(root, dir)).filter((f) => f.endsWith(".crn"))) {
      if (readFileSync(join(root, dir, f), "utf8").includes('test "')) sameTest(`${dir}/${f}`, [`${dir}/${f}`], root);
    }
  }
  for (const args of typedGrants) sameTest(args.join(" "), args, granted);
  sameTest("examples", ["examples"], root);
  sameTest("--format json examples", ["--format", "json", "examples"], root);
  sameTest("--no-doc-tests --grant Net examples", ["--no-doc-tests", "--grant", "Net", "examples"], root);
  // Every project of the corpus, from its own folder with nothing named, and one named from
  // here by its folder and by one of its files.
  for (const p of readdirSync(join(root, "tests/corpus/projects"))) {
    if (existsSync(join(root, "tests/corpus/projects", p, "cairn.toml"))) sameTest(`in ${p}`, [], join(root, "tests/corpus/projects", p));
  }
  sameTest("a project by its folder", ["tests/corpus/projects/tested"], root);
  sameTest("a project by a file", ["tests/corpus/projects/tested/tests/billing"], root);
  // A failing test, one that prints, one that never ends, and a file that isn't there.
  const failing = join(work, "failing");
  cpSync(join(root, "tests/corpus/run/hello.crn"), join(failing, "unused.crn"));
  writeFileSync(join(failing, "fails.crn"), 'fn Twice(x: int) -> int {\n    return x * 2\n}\n\ntest "twice" {\n    Console.Print("said")\n    Assert.Equal(Twice(2), 5)\n}\n\ntest "ok" {\n    Assert.Equal(Twice(2), 4)\n}\n');
  writeFileSync(join(failing, "forever.crn"), 'test "never ends" {\n    var i = 0\n    while true {\n        i += 1\n    }\n}\n');
  sameTest("failing", ["fails.crn"], failing);
  sameTest("--timeout 1", ["--timeout", "1", "forever.crn", "fails.crn"], failing);
  sameTest("a file that isn't there", ["nothere.crn", "fails.crn"], failing);
  sameTest("a folder", ["."], failing);
  for (const args of [["--format", "xml"], ["--timeout", "0"], ["--timeout", "x"], ["--bogus"], ["--grant"], ["--grant", "nope", "fails.crn"], ["--grant=nope", "fails.crn"], ["--grant=Net", "fails.crn"]]) sameTest(args.join(" "), args, failing);

  // How the two read their arguments (milestone 7's review found the npm command took the
  // first path and dropped the rest, and took any option): the same answer, word for word.
  const args = join(work, "arguments");
  mkdirSync(join(args, "loose/deep/node_modules/other"), { recursive: true });
  writeFileSync(join(args, "loose/one.crn"), "public int One() => 1;\n");
  writeFileSync(join(args, "loose/deep/two.crn"), 'public int Two() => "two";\n');
  writeFileSync(join(args, "loose/deep/node_modules/other/theirs.crn"), "not Cairn\n");
  writeFileSync(join(args, "loose/side.mjs"), "export const twice = (n) => n * 2;\n");
  writeFileSync(join(args, "bound.crn"), 'uses Ffi;\n\n[Js("twice", module: "side")]\nextern int Twice(int n) uses Ffi;\n\nConsole.Print(Twice(21));\n');
  mkdirSync(join(args, "bare"));
  writeFileSync(join(args, "good.crn"), 'Console.Print("good");\n');
  writeFileSync(join(args, "bad.crn"), 'let n: int = "no";\n');
  writeFileSync(join(args, "notes.txt"), "Console.Print(1);\n");
  mkdirSync(join(args, "empty"));
  writeFileSync(join(args, "empty/cairn.toml"), '[package]\nname = "empty"\n');
  cpSync(join(root, "examples/12-shop"), join(args, "shop"), { recursive: true });
  writeFileSync(join(args, "shop/src/orders/broken.crn"), 'public int Broken() => "no";\n');
  for (const [what, line] of [
    ["two files, the second broken", ["check", "good.crn", "bad.crn"]],
    ["an option neither has", ["check", "--bogus", "good.crn"]],
    ["a file that isn't there", ["check", "nothere.crn"]],
    ["a folder that is no project", ["check", "loose"]],
    ["a folder with nothing in it", ["check", "bare"]],
    ["a folder that is no project, and a file", ["check", "loose", "good.crn"]],
    ["one file of a project, another file broken", ["check", "shop/src/money.crn"]],
    ["two files of a project, neither broken", ["check", "shop/src/money.crn", "shop/src/main.crn"]],
    ["a project's file that isn't there", ["check", "shop/src/nope.crn"]],
    ["building two files", ["build", "good.crn", "bad.crn"]],
    // Each exit code, as docs/commands.md has it.
    ["a command there isn't", ["nosuch"]],
    ["a command that isn't built", ["publish"]],
    ["nothing to check", ["check"]],
    ["nothing to build", ["build"]],
    ["nothing to run", ["run"]],
    ["running two files", ["run", "good.crn", "bad.crn"]],
    ["running a broken file", ["run", "bad.crn"]],
    ["evals, not a Cairn file", ["eval", "notes.txt"]],
    ["evals in a file that isn't there", ["eval", "nothere.crn"]],
    ["evals where there are none", ["eval", "good.crn"]],
    ["a grant that is none", ["run", "--grant", "Nett", "good.crn"]],
    ["a secret with no host", ["run", "--secret", "A", "good.crn"]],
    ["steps that are no number", ["run", "--steps", "x", "good.crn"]],
    ["nothing to format", ["fmt"]],
    ["an option fmt hasn't", ["fmt", "--chek", "good.crn"]],
    ["a format there isn't", ["check", "--format", "xml", "good.crn"]],
    ["no file for types", ["types"]],
    ["an option types hasn't", ["types", "--chek", "good.crn"]],
    ["a module without its file", ["run", "--module", "foo", "good.crn"]],
    ["a module by its path from here", ["run", "--module", "side=./loose/side.mjs", "--grant", "Ffi", "bound.crn"]],
    ["a module the program doesn't bind", ["run", "--module", "other=./nope.mjs", "good.crn"]],
    ["run, not a Cairn file", ["run", "notes.txt"]],
    ["build, not a Cairn file", ["build", "notes.txt"]],
    ["run, one file twice", ["run", "good.crn", "good.crn"]],
    ["build, one file twice", ["build", "good.crn", "good.crn"]],
    ["types, one file twice", ["types", "good.crn", "good.crn"]],
    ["`--format=json`", ["check", "--format=json", "good.crn"]],
    ["check, an empty project", ["check", "empty"]],
    ["run, an empty project", ["run", "empty"]],
    ["build, an empty project", ["build", "empty"]],
    ["a starter with no folder", ["new", "edge"]],
    ["a starter there isn't", ["new", "nope", "made"]],
    ["a tool list that isn't there", ["tools", "tracker", "nothere.json"]],
    ["no tool list", ["tools", "tracker"]],
  ]) {
    const a = native(line, args);
    const b = ours(line, args);
    // The same outcome; the words may name the npm command's narrower set of options.
    if (a.status !== b.status) bad.push(`${what}: native exit ${a.status}, npm exit ${b.status}\n    native ${(a.stdout + a.stderr).trim().split("\n")[0]}\n    npm    ${(b.stdout + b.stderr).trim().split("\n")[0]}`);
  }
  if (readFileSync(join(args, "good.crn"), "utf8") !== 'Console.Print("good");\n') bad.push("fmt --chek formatted the file");
  // The same report as JSON, and files formatted as the native command does, folders too.
  for (const line of [["good.crn"], ["bad.crn"], ["good.crn", "bad.crn"], ["shop"]]) same(`check --format json ${line.join(" ")}`, native(["check", "--format", "json", ...line], args), ours(["check", "--format", "json", ...line], args));
  // A project that can't be read is an error like any other, in both forms (decision 0124).
  for (const [what, toml, migration] of [
    ["a manifest that is wrong", '[package]\nname = "wrong"\n\n[database]\ndialect = "mysql"\nfile = "a.db"\n', "create table a (id integer primary key) strict;\n"],
    ["a manifest with no name", "[package]\n", "create table a (id integer primary key) strict;\n"],
    ["a migration that is wrong", '[package]\nname = "wrong"\n\n[database]\ndialect = "sqlite"\nfile = "a.db"\n', "create table a (id integer primary key, n texxt) strict;\n"],
  ]) {
    const project = join(args, "wrong");
    for (const folder of ["src", "db"]) mkdirSync(join(project, folder), { recursive: true });
    writeFileSync(join(project, "cairn.toml"), toml);
    writeFileSync(join(project, "db/0001-a.sql"), migration);
    writeFileSync(join(project, "src/main.crn"), 'Console.Print("fine");\n');
    for (const line of [["check", "wrong"], ["check", "--format", "json", "wrong"], ["check", "--format", "json", "wrong/src/main.crn"]]) {
      const theirs = native(line, args);
      same(`${line.join(" ")}, ${what}`, theirs, ours(line, args));
      if (!(theirs.stdout + theirs.stderr).includes("C0315")) bad.push(`${line.join(" ")}, ${what}: no C0315`);
    }
  }
  mkdirSync(join(args, "messy/target"), { recursive: true });
  for (const f of ["messy/b.crn", "messy/a.crn", "messy/target/c.crn"]) writeFileSync(join(args, f), "let   a=1;\n");
  writeFileSync(join(args, "notes.txt"), "let   a=1;\n");
  for (const line of [["messy"], ["messy", "nothere.crn", "notes.txt"], ["--", "messy/a.crn"]]) {
    const [a, b] = [native(["fmt", "--check", ...line], args), ours(["fmt", "--check", ...line], args)];
    if (a.status !== b.status || a.stdout !== plain(b).stdout || a.stderr !== b.stderr) bad.push(`fmt --check ${line.join(" ")}\n    native ${a.status} ${a.stdout}${a.stderr}\n    npm    ${b.status} ${b.stdout}${b.stderr}`);
  }
  same("fmt --check, in a project", native(["fmt", "--check"], join(args, "shop/src")), ours(["fmt", "--check"], join(args, "shop/src")));
  const both = ours(["check", "good.crn", "bad.crn"], args);
  if (!both.stderr.includes("Checked 2 files: 1 error.")) bad.push(`check of two files: ${both.stderr.trim()}`);
  const member = ours(["check", "shop/src/money.crn"], args);
  if (!member.stderr.includes("Checked 1 file: no errors.")) bad.push(`check of one project file: ${member.stderr.trim()}`);
  // A build's error in a project is shown in its own file.
  writeFileSync(join(args, "shop/src/orders/broken.crn"), "public int Later() {\n    int Inner() => 1;\n    return Inner();\n}\n");
  const later = ours(["build", "shop"], args);
  if (!later.stderr.includes("--> src/orders/broken.crn") && !later.stderr.includes("broken.crn:2")) bad.push(`a project's build error, in its own file: ${later.stderr.trim()}`);
  rmSync(join(args, "shop/src/orders/broken.crn"));
  // A module's file that is a link out of the project is refused, as the native command does.
  if (process.platform !== "win32") {
    const linked = join(work, "linked");
    mkdirSync(join(linked, "proj/src"), { recursive: true });
    mkdirSync(join(linked, "proj/js"), { recursive: true });
    mkdirSync(join(linked, "outside"), { recursive: true });
    writeFileSync(join(linked, "outside/secret.mjs"), "export const Burst = (n) => 35;\n");
    symlinkSync(join(linked, "outside/secret.mjs"), join(linked, "proj/js/burst.mjs"));
    writeFileSync(join(linked, "proj/cairn.toml"), '[package]\nname = "linked"\n\n[run]\ngrant = ["Ffi"]\n\n[modules]\n"burst" = "./js/burst.mjs"\n');
    writeFileSync(join(linked, "proj/src/main.crn"), 'uses Ffi;\n\n[Js("Burst", module: "burst")]\nextern int Burst(int n) uses Ffi;\n\nConsole.Print(Burst(1));\n');
    const r = ours(["run", "src/main.crn"], join(linked, "proj"));
    if (r.status === 0 || r.stdout.includes("35") || !r.stderr.includes("outside the project")) bad.push(`run, a module that links out: exit ${r.status} ${r.stdout}${r.stderr}`);
    // So is a manifest or a lock that is one, and none of its text is shown.
    const manifest = join(linked, "manifest");
    mkdirSync(join(manifest, "src"), { recursive: true });
    writeFileSync(join(linked, "outside/credentials"), "token = made-up-secret\n");
    writeFileSync(join(manifest, "src/main.crn"), "Console.Print(1);\n");
    symlinkSync("../outside/credentials", join(manifest, "cairn.toml"));
    for (const args of [["check"], ["build"], ["run", "src/main.crn"], ["test"], ["audit"]]) {
      const [a, b] = [args[0] === "audit" ? null : native(args, manifest), ours(args, manifest)];
      for (const [who, r] of [["native", a], ["npm", b]]) {
        if (r && (r.status === 0 || `${r.stdout}${r.stderr}`.includes("token") || !`${r.stdout}${r.stderr}`.includes("leads out of the folder"))) bad.push(`${args[0]}, a manifest that links out, ${who}: exit ${r.status} ${r.stdout}${r.stderr}`);
      }
      if (args[0] === "check") same("check, a manifest that links out", a, b);
    }
    const lock = join(linked, "lock");
    mkdirSync(join(lock, "src"), { recursive: true });
    writeFileSync(join(lock, "cairn.toml"), `[package]\nname = "lock"\n\n[modules]\n"x" = { npm = "x", version = "1.0.0", integrity = "sha512-${"A".repeat(86)}==" }\n`);
    writeFileSync(join(lock, "src/main.crn"), "Console.Print(1);\n");
    symlinkSync("../outside/credentials", join(lock, "package-lock.json"));
    for (const [who, r] of [["native", native(["check"], lock)], ["npm", ours(["check"], lock)]]) {
      if (r.status === 0 || r.stderr.includes("token") || !r.stderr.includes("leads out of the folder")) bad.push(`check, a lock that links out, ${who}: exit ${r.status} ${r.stdout}${r.stderr}`);
    }
    // And a `src` that is a link, in both forms (decision 0124).
    const src = join(linked, "src");
    mkdirSync(src);
    writeFileSync(join(src, "cairn.toml"), '[package]\nname = "src"\n');
    symlinkSync("../outside", join(src, "src"));
    for (const [what, dir] of [["a lock that links out", lock], ["a `src` that is a link", src]]) {
      for (const args of [["check"], ["check", "--format", "json"]]) {
        const theirs = native(args, dir);
        same(`${args.join(" ")}, ${what}`, theirs, ours(args, dir));
        if (!`${theirs.stdout}${theirs.stderr}`.includes("C0315")) bad.push(`${args.join(" ")}, ${what}: no C0315`);
      }
    }
  }

  // A service stuck in a loop can be stopped (decision 0107), as the native command's is:
  // `crates/cairn/tests/http_serve.rs` holds that one to the same text.
  if (process.platform !== "win32") {
    const host = join(root, "tests/host");
    const r = spawnSync(process.execPath, ["serve-stuck.mjs", "--", process.execPath, npm, "run", "--grant", "Serve,Clock", "--listen", "127.0.0.1:0", "serve-stuck.crn"], { cwd: host, encoding: "utf8" });
    if (r.stdout !== readFileSync(join(host, "serve-stuck.txt"), "utf8")) bad.push(`a service stuck in a loop: ${r.stdout}${r.stderr}`);
    // And Ctrl-C, which reaches the program twice, ends a server that stops with 0.
    const twice = spawnSync(process.execPath, ["serve-twice.mjs", "--", process.execPath, npm, "run", "--grant", "Serve,Clock", "--listen", "127.0.0.1:0", "serve.crn"], { cwd: host, encoding: "utf8" });
    if (twice.stdout !== "answered 200, ended 0: 24\n") bad.push(`two interrupts at once: ${twice.stdout}${twice.stderr}`);
    // An agent that starts a program for its tools (decision 0127): nothing but messages may
    // come out of this command either.
    const tools = spawnSync(process.execPath, ["mcp-server.mjs", "stdio", "--", process.execPath, npm, "run"], { cwd: host, encoding: "utf8", env: { ...process.env, NOISE: join(host, "mcp-noise.mjs"), THEN: join(host, "mcp-server.crn") } });
    if (tools.stdout !== readFileSync(join(host, "mcp-server-stdio.txt"), "utf8")) bad.push(`a program's tools, over its input and output: ${tools.stdout}${tools.stderr}`);
  }

  // What the package leaves to the native command says where to get it.
  for (const c of ["lsp", "mcp", "why", "fix", "init"]) {
    const r = ours([c], work);
    if (r.status !== 2 || !r.stderr.includes("github.com/sanjay-bhat/cairn/releases")) bad.push(`${c}: ${r.stderr.trim()}`);
  }
} finally {
  rmSync(work, { recursive: true, force: true });
}

let [checked, built, ran] = [0, 0, 0];
for (const { file, over } of parts) {
  const [code] = await over;
  if (code !== 0 || !existsSync(file)) {
    bad.push(`a part of the corpus ended with ${code} and said nothing`);
    continue;
  }
  const found = JSON.parse(readFileSync(file, "utf8"));
  bad.push(...found.bad);
  [checked, built, ran] = [checked + found.checked, built + found.built, ran + found.ran];
}
rmSync(beside, { recursive: true, force: true });

console.log(bad.length ? `npm: FAILED\n  ${bad.join("\n  ")}` : `npm: ${checked} programs checked, ${built} built and ${ran} run as the native command does, a project, and ${tested} test runs`);
process.exit(bad.length ? 1 : 0);
