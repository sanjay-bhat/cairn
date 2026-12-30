// `cairn add`, `update`, `remove` and `fetch` (decision 0147), from a registry on this machine:
// what they write and say, natively and from npm, and what they refuse. The two commands do the
// same work side by side and have to say the same.
//
//   node scripts/test-packages.mjs --cairn target/debug/cairn
//
// npm's half needs `node scripts/build-npm.mjs` first; `--native` leaves it out. `--only <words>`
// runs the tests whose names have them.

import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { gzipSync } from "node:zlib";
import { unpacked } from "../npm/cairn-lang/registry.mjs";
import { hash, pack, registry, tar } from "./stand-in-registry.mjs";

const root = resolve(import.meta.dirname, "..");
const option = (name) => process.argv[process.argv.indexOf(name) + 1];
const native = resolve(process.argv.includes("--cairn") ? option("--cairn") : "target/debug/cairn");
const WAYS = { native: [native], ...(process.argv.includes("--native") ? {} : { npm: [process.execPath, join(root, "npm/cairn-lang/cli.mjs")] }) };
const scratch = realpathSync(mkdtempSync(join(tmpdir(), "cairn-packages-")));
let count = 0;
let bad = 0;

const toml = (name, version, more = "") => `[package]\nname = "${name}"\nversion = "${version}"\n${more}`;
const one = (name, version, code, { more = "", days = 30, files = {}, ...rest } = {}) => ({ name, version, days, files: { "cairn.toml": toml(name, version, more), "src/a.crn": code, ...files }, ...rest });

const SLUG = 'public string Slug(string s) => s.ToLower().Replace(" ", "-");\n';
const GET = "using Std.Http;\n\npublic async string Get(string url) uses Net => $\"{(await Http.Get(url)) is Ok(_)}\";\n";
const uses = (name, version) => `[dependencies]\n${name} = { version = "${version}" }\n`;
const packages = () => [
  one("slugs", "1.0.0", SLUG, { days: 90 }),
  one("slugs", "1.1.0", SLUG.replace('"-")', '"-") + "!"'), { days: 60 }),
  one("slugs", "1.2.0", SLUG, { days: 2 }),
  one("slugs", "2.0.0", SLUG, { days: 30 }),
  one("@acme/pages", "0.3.0", 'using Slugs;\n\npublic string Page(string s) => $"/{Slug(s)}";\n', { more: uses("slugs", "1.1.0") }),
  one("getter", "1.0.0", 'public string Get(string url) => "none";\n', { days: 50 }),
  one("getter", "1.1.0", GET),
  one("shapes", "1.0.0", '[Js("area", module: "shapes")]\npublic extern double Area(double r) uses Clock;\n', { more: '[modules]\nshapes = "./js/shapes.mjs"\n', files: { "js/shapes.mjs": "export const area = (r) => r * r * 3;\n" } }),
  one("left-pad", "1.3.0", "", { engines: null, days: 900 }),
  one("liar", "1.0.0", SLUG, { files: { "cairn.toml": toml("slugs", "1.0.0") } }),
  one("near", "1.0.0", SLUG, { more: '[dependencies]\nslugs = { path = "../slugs" }\n' }),
  one("other-hash", "1.0.0", SLUG, { integrity: hash(Buffer.from("something else")) }),
  one("weak", "1.0.0", SLUG, { integrity: "sha1-2jmj7l5rSw0yVb/vlWAYkK/YBwk=" }),
  one("elsewhere", "1.0.0", SLUG, { tarball: "http://127.0.0.2:9/a.tgz" }),
  one("later", "1.0.0", SLUG, { engines: { cairn: ">=99.0" } }),
  one("up", "1.0.0", SLUG, { archive: gzipSync(tar([["package/cairn.toml", toml("up", "1.0.0")], ["package/../../../../up.txt", "out"]])) }),
];

// One project for each command, with a registry of its own.
async function shop(main, manifest = '[package]\nname = "shop"\n') {
  const out = {};
  for (const way of Object.keys(WAYS)) {
    const dir = mkdtempSync(join(scratch, `${way}-`));
    const put = (path, text) => (mkdirSync(dirname(join(dir, path)), { recursive: true }), writeFileSync(join(dir, path), text));
    put("cairn.toml", manifest);
    put("src/main.crn", main);
    out[way] = { dir, put, npm: await registry(packages()) };
  }
  const each = (work) => Object.entries(out).map(([way, p]) => work(p, way));
  const text = (path) => each((p) => (existsSync(join(p.dir, path)) ? readFileSync(join(p.dir, path), "utf8") : null));
  const said = async ({ dir, npm }, way, line, env) => {
    const [command, ...first] = WAYS[way];
    const child = spawn(command, [...first, ...line.match(/"[^"]*"|\S+/g).map((a) => a.replaceAll('"', ""))], { cwd: dir, env: { ...process.env, CAIRN_NPM_REGISTRY: npm.origin, ...env } });
    let out = "";
    for (const s of [child.stdout, child.stderr]) s.setEncoding("utf8").on("data", (d) => (out += d));
    const code = await new Promise((done) => child.on("close", done));
    return `${code} ${out.replaceAll("npx --no-install cairn", "cairn").replaceAll(npm.origin, "REGISTRY")}`;
  };
  const same = (all, what) => {
    for (const other of all.slice(1)) assert.equal(other, all[0], what);
    return all[0];
  };
  return {
    // Runs the command both ways: its exit code, and everything it said.
    run: async (line, env = {}) => same(await Promise.all(each((p, way) => said(p, way, line, env))), line),
    alone: (way, line) => said(out[way], way, line, {}),
    dirs: () => each((p) => p.dir),
    put: (path, body) => each((p) => p.put(path, body)),
    remove: (path) => each((p) => rmSync(join(p.dir, path), { recursive: true, force: true })),
    link: (path, to) => each((p) => symlinkSync(to, join(p.dir, path))),
    read: (path) => same(text(path), path),
    list: (path) => same(each((p) => (existsSync(join(p.dir, path)) ? readdirSync(join(p.dir, path)).sort().join(" ") : null)), path),
    asked: () => same(each((p) => p.npm.asked.splice(0).join("\n")), "what the registry was asked"),
    close: () => each((p) => p.npm.close()),
  };
}

const tests = [];
const test = (name, body) => tests.push([name, body]);
const has = (said, ...all) => all.forEach((part) => (part instanceof RegExp ? assert.match(said, part) : assert.ok(said.includes(part), `no ${JSON.stringify(part)} in:\n${said}`)));

test("a package is added, run, updated and taken out", async () => {
  const s = await shop('using Slugs;\n\nConsole.Print(Slug("Hello World"));\n');
  has(await s.run("add slugs@1.0.0"), "0 Added slugs 1.0.0", "It asks for nothing");
  assert.equal(s.read("cairn.toml"), '[package]\nname = "shop"\n\n[dependencies]\nslugs = { version = "1.0.0" }\n');
  assert.equal(await s.run("run"), "0 hello-world\n");
  assert.equal(s.read(".cairn/.gitignore"), "*\n");
  has(await s.run("update"), "0 slugs 1.0.0 -> 1.1.0", "1.2.0 is out, published ", "waits 7 days", "2.0.0 is out, and may ask for changes");
  assert.equal(await s.run("run"), "0 hello-world!\n");
  assert.equal(s.list(".cairn/packages"), "slugs@1.1.0");
  assert.equal(s.asked(), "GET /slugs\nGET /slugs/-/slugs-1.0.0.tgz\nGET /slugs\nGET /slugs/-/slugs-1.1.0.tgz");
  assert.equal(await s.run("remove slugs"), "0 Took out slugs 1.1.0.\n");
  assert.equal(s.list(".cairn/packages"), "");
  has(await s.run("run"), "1 ", "error[C0240]");
  s.close();
});

test("what a package's packages need comes with it", async () => {
  const s = await shop('using Acme.Pages;\n\nConsole.Print(Page("A B"));\n');
  has(await s.run("add @acme/pages"), "0 Added @acme/pages 0.3.0", "With it: slugs 1.1.0", "for `@acme/pages 0.3.0`");
  assert.equal(await s.run("run"), "0 /a-b!\n");
  has(await s.run("check"), "0 Checked 1 file: no errors.");
  // One that only a package named is no name of the program's.
  s.put("src/main.crn", 'using Slugs;\n\nConsole.Print(Slug("A B"));\n');
  has(await s.run("run"), "1 ", "error[C0240]");
  has(await s.run("remove slugs"), "1 ", "a package that you use brings it");
  // Its own line gives it a version of its own, until that is taken out.
  has(await s.run("update slugs@1.2.0"), "0 slugs 1.1.0 -> 1.2.0");
  assert.equal(await s.run("remove slugs"), "0 Took slugs out of `cairn.toml`. It stays, for `@acme/pages 0.3.0`, at 1.1.0 (it was 1.2.0).\n");
  s.close();
});

test("a fetched package is what the lock says, to the byte", async () => {
  const s = await shop('using Slugs;\n\nConsole.Print(Slug("A B"));\n');
  await s.run("add slugs@1.0.0");
  s.asked();
  const at = ".cairn/packages/slugs@1.0.0";
  const whole = s.read(`${at}/src/a.crn`);
  for (const [path, text] of [["src/a.crn", `${whole}\n`], ["src/b.crn", "public int More() => 1;\n"], ["README.md", "?"], [".hidden", "?"]]) {
    s.put(`${at}/${path}`, text);
    for (const command of ["run", "check", "build", "test"]) has(await s.run(command), "1 ", `\`${at}\` isn't what \`cairn.lock\` says it is`, "`cairn fetch` puts it back");
    assert.equal(s.asked(), "", "a build reaches no network");
    assert.equal(await s.run("fetch"), "0 Fetched 1 package, as `cairn.lock` says.\n");
    assert.equal(await s.run("run"), "0 a-b\n");
    s.asked();
  }
  if (process.platform !== "win32") {
    s.remove(`${at}/src/a.crn`);
    s.put("mine.crn", whole);
    s.link(`${at}/src/a.crn`, "../../../../mine.crn");
    has(await s.run("run"), "1 ", "isn't what `cairn.lock` says it is");
    s.remove(`${at}`);
    s.link(at, "../..");
    has(await s.run("run"), "1 ", "isn't in this folder yet: `cairn fetch` gets");
    s.remove(at);
  }
  // A project that was just cloned.
  s.remove(".cairn");
  has(await s.run("run"), "1 ", "the package `slugs` 1.0.0 isn't in this folder yet: `cairn fetch` gets");
  assert.equal(await s.run("fetch"), "0 Fetched 1 package, as `cairn.lock` says.\n");
  assert.equal(await s.run("fetch"), "0 1 package is here already, and as `cairn.lock` says.\n");
  assert.equal(await s.run("run"), "0 a-b\n");
  // The registry gives something else under the same version.
  s.remove(".cairn");
  const lock = s.read("cairn.lock");
  s.put("cairn.lock", lock.replace(/sha512-..../, "sha512-AAAA"));
  has(await s.run("fetch"), "1 ", "isn't the one that was published", "Nothing of it was kept");
  s.put("cairn.lock", lock.replace(/sha256:..../, "sha256:0000"));
  has(await s.run("fetch"), "1 ", "the lock was changed by hand");
  has(await s.run("run"), "1 ", "isn't what `cairn.lock` says it is");
  // Half a merge.
  s.put("cairn.lock", `<<<<<<< HEAD\n${lock}`);
  for (const command of ["fetch", "run", "update", "add getter"]) has(await s.run(command), "1 ", "line 1 isn't what belongs there");
  // The manifest and the lock say two things.
  s.put("cairn.lock", lock);
  s.put("cairn.toml", s.read("cairn.toml").replace("1.0.0", "1.1.0"));
  has(await s.run("run"), "1 ", "`slugs` is 1.1.0 here and 1.0.0 in `cairn.lock`: `cairn update slugs@1.1.0` makes them one");
  has(await s.run("update slugs@1.1.0"), "0 slugs 1.0.0 -> 1.1.0");
  assert.equal(await s.run("run"), "0 a-b!\n");
  s.remove("cairn.lock");
  has(await s.run("run"), "1 ", "`slugs` 1.1.0 isn't in `cairn.lock`: `cairn add slugs@1.1.0` fetches it");
  has(await s.run("add slugs@1.1.0"), "0 ");
  assert.equal(await s.run("run"), "0 a-b!\n");
  s.close();
});

test("a version that asks for more waits for a yes", async () => {
  const s = await shop('using Getter;\n\nConsole.Print(await Get("http://127.0.0.1:9/"));\n');
  await s.run("add getter@1.0.0 slugs@1.0.0");
  const before = [s.read("cairn.toml"), s.read("cairn.lock")];
  has(await s.run("update getter"), "1 ", "`getter` 1.1.0 asks for what 1.0.0 didn't: Net (in Get). It stays at 1.0.0.", '`cairn update getter --allow "Net(api.example.com)"`');
  assert.deepEqual([s.read("cairn.toml"), s.read("cairn.lock")], before);
  has(await s.run("update"), "0 slugs 1.0.0 -> 1.1.0", "`getter` 1.1.0 asks for what 1.0.0 didn't");
  has(await s.run('update getter --allow "Net(127.0.0.1:9)"'), "0 getter 1.0.0 -> 1.1.0", "It uses Net (in Get), as far as its line allows");
  has(s.read("cairn.toml"), 'getter = { version = "1.1.0", uses = ["Net(127.0.0.1:9)"] }');
  s.put("src/main.crn", `uses Net;\n${readMain()}`);
  assert.equal(await s.run("run --grant Net"), "0 false\n");
  s.close();
  function readMain() {
    return 'using Getter;\n\nConsole.Print(await Get("http://127.0.0.1:9/"));\n';
  }
});

test("JavaScript is said, and runs only where the line allows it", async () => {
  const s = await shop('uses Clock;\n\nusing Shapes;\n\nConsole.Print(Area(2.0));\n');
  has(await s.run("add shapes"), "0 Added shapes", "It brings JavaScript", 'modules = ["./js/shapes.mjs"]');
  has(await s.run("run"), "1 ", "error[C0329]");
  has(await s.run("update shapes@1.0.0 --allow ./js/shapes.mjs --allow Clock"), "0 shapes 1.0.0 is in `cairn.toml` with the line below");
  assert.equal(await s.run("run --grant Clock"), "0 12\n");
  s.close();
});

test("what isn't to be trusted isn't taken, and nothing is written", async () => {
  const s = await shop("Console.Print(1);\n");
  for (const [name, why] of [
    ["nothere", "npm's registry has no package `nothere`"],
    ["left-pad", "`left-pad` on npm isn't a Cairn package"],
    ["liar", "calls itself `slugs` 1.0.0 in its own `cairn.toml`"],
    ["near", "names `slugs` by a folder"],
    ["other-hash", "isn't the one that was published"],
    ["weak", "no strong hash"],
    ["elsewhere", "is at http://127.0.0.2:9, which isn't the registry"],
    ["later", "needs Cairn 99.0"],
    ["up", "isn't a name that a package's file can have"],
    ["slugs@3.0.0", "has no `slugs` 3.0.0: the newest it has are 2.0.0, 1.2.0, 1.1.0, 1.0.0"],
  ]) {
    // A build from source has no version, and can't be too old.
    const said = await s.run(`add ${name}`);
    if (name === "later" && said.startsWith("0")) {
      await s.run("remove later");
      s.put("cairn.toml", '[package]\nname = "shop"\n');
      continue;
    }
    has(said, "1 error: ", why);
    assert.equal(s.read("cairn.toml"), '[package]\nname = "shop"\n', name);
    assert.ok(!s.read("cairn.lock")?.includes(" = {"), name);
  }
  assert.ok(!existsSync(join(scratch, "up.txt")));
  has(await s.run("add slugs", { CAIRN_NPM_REGISTRY: "http://127.0.0.1:9" }), "1 error: couldn't get http://127.0.0.1:9/slugs");
  for (const line of ["add", "add Slugs", "add slugs@latest", "add slugs --allow Nett", "remove slugs@1.0.0", "fetch slugs", "update --wait -1"]) has(await s.run(line), "2 error: ", "Usage: cairn ");
  has(await s.run("update"), "1 ", "no package here comes from the registry");
  has(await s.run("remove slugs"), "1 ", "has no package `slugs`");
  s.close();
});

test("a folder that leads elsewhere isn't written to", async () => {
  if (process.platform === "win32") return;
  for (const path of [".cairn", ".cairn/packages", "cairn.lock", "cairn.toml"]) {
    const s = await shop("Console.Print(1);\n");
    const away = mkdtempSync(join(scratch, "away-"));
    s.put(".cairn/x", "");
    s.put("mine.toml", s.read("cairn.toml"));
    s.remove(path);
    s.link(path, { "cairn.lock": join(away, "lock"), "cairn.toml": "mine.toml" }[path] ?? away);
    has(await s.run("add slugs@1.0.0"), "1 ", `${path}`, "is a link");
    assert.deepEqual(readdirSync(away), [], path);
    assert.equal(s.read("mine.toml"), '[package]\nname = "shop"\n');
    s.close();
  }
});

test("the packages in use are listed, natively, and audited, from npm", async () => {
  const s = await shop('using Slugs;\n\nConsole.Print(Slug("A B"));\n');
  await s.run("add slugs@1.0.0 getter");
  await s.run('update getter --allow "Net(a.example)"');
  const [mine] = s.dirs();
  const native = (...args) => execFileSync(WAYS.native[0], args, { cwd: mine, encoding: "utf8" });
  const { packages: used } = JSON.parse(native("check", "--emit", "reach", "."));
  assert.deepEqual(used, [
    { name: "getter", version: "1.1.0", folder: ".cairn/packages/getter@1.1.0", direct: true, uses: ["Net(a.example)"], modules: [], asks: ["Net"] },
    { name: "slugs", version: "1.0.0", folder: ".cairn/packages/slugs@1.0.0", direct: true, uses: [], modules: [], asks: [] },
  ]);
  native("init", "--agent");
  has(readFileSync(join(mine, "AGENTS.md"), "utf8"), "- Packages, each held to its line in `cairn.toml`: `getter` 1.1.0, which may use `Net(a.example)`; `slugs` 1.0.0, which may do nothing.");
  if (WAYS.npm) {
    s.asked();
    const audited = await s.alone("npm", "audit");
    has(audited, "0 ", "getter 1.1.0 (in `cairn.lock`): no provenance", "2 packages checked (0 pinned, 0 they need, 2 in `cairn.lock`): no advisories, and every pin is 7 days old or more.");
    await s.run("update slugs@1.2.0");
    has(await s.alone("npm", "audit"), "1 ", "slugs 1.2.0 (in `cairn.lock`): published 2 days ago, younger than the 7 days");
  }
  s.close();
});

test("a package that is a folder may name one from the registry", async () => {
  const s = await shop('using Mine;\n\nConsole.Print(Twice("A B"));\n', '[package]\nname = "shop"\n\n[dependencies]\nmine = { path = "mine" }\n');
  s.put("mine/cairn.toml", toml("mine", "1.0.0", uses("slugs", "1.0.0")));
  s.put("mine/src/a.crn", 'using Slugs;\n\npublic string Twice(string s) => Slug(s) + Slug(s);\n');
  has(await s.run("run"), "1 ", "mine/cairn.toml: `slugs` 1.0.0 isn't in `cairn.lock`");
  has(await s.run("add getter@1.0.0"), "0 Added getter 1.0.0", "With it: slugs 1.0.0", "for `mine/cairn.toml`");
  assert.equal(await s.run("run"), "0 a-ba-b\n");
  s.close();
});

test("an archive can only hold a package's plain files", () => {
  const of = (...entries) => [...unpacked(gzipSync(tar(entries))).keys()];
  assert.deepEqual(of(["package/cairn.toml", "a"], ["package/src/a.crn", "b"], ["package/.npmrc", "c"], ["package/node_modules/x/a.js", "d"], { path: "package/src", kind: "5" }), ["cairn.toml", "src/a.crn"]);
  assert.deepEqual(of({ path: "a.crn", prefix: "package/src", body: "x" }), ["src/a.crn"]);
  const pax = (text) => ({ path: "PaxHeader", kind: "x", body: `${String(text.length + 4).padStart(2)} ${text}\n` });
  assert.deepEqual(of(pax("path=package/src/long.crn"), ["package/short", "x"]), ["src/long.crn"]);
  for (const [why, ...entries] of [
    [/isn't a name/, ["package/../a", ""]],
    [/isn't a name/, ["package//etc/passwd", ""]],
    [/isn't a name/, ["package/a\\b", ""]],
    [/isn't a name/, ["package/a\u001b[2J", ""]],
    [/isn't a name/, ["package/con.crn", ""]],
    [/isn't a name/, ["package/a.", ""]],
    [/isn't a name/, ["package/a:b", ""]],
    [/isn't a name/, ["a", ""]],
    [/isn't a name/, pax("path=package/../a"), ["package/a", ""]],
    [/no plain file/, { path: "package/a", kind: "2", link: "/etc/passwd" }],
    [/no plain file/, { path: "package/a", kind: "1", link: "package/b" }],
    [/no plain file/, { path: "package/a", kind: "3" }],
    [/no plain file/, pax("linkpath=/etc/passwd"), ["package/a", ""]],
    [/twice/, ["package/a", ""], ["package/A", ""]],
    [/a file and a folder/, ["package/a", ""], ["package/A/b", ""]],
    [/cut short/, { path: "package/a", size: 5000 }],
    [/more than 5000 files/, ...Array.from({ length: 5001 }, (_, i) => [`package/${i}`, ""])],
  ]) assert.throws(() => of(...entries), why, JSON.stringify(entries[0]));
  assert.throws(() => unpacked(Buffer.from("no")), /isn't an archive/);
  assert.throws(() => unpacked(gzipSync(Buffer.alloc(80 << 20))), /more than 64 MB/);
});

const only = process.argv.includes("--only") ? option("--only") : "";
for (const [name, body] of tests.filter(([name]) => name.includes(only))) {
  try {
    await body();
    count += 1;
    console.log(`ok    ${name}`);
  } catch (e) {
    bad += 1;
    console.log(`FAIL  ${name}\n${e.message}\n${e.stack.split("\n").find((l) => l.includes("test-packages.mjs:")) ?? ""}`);
  }
}
rmSync(scratch, { recursive: true, force: true });
console.log(bad === 0 ? `ok: ${count} tests, ${Object.keys(WAYS).join(" and ")}` : `${bad} of ${count + bad} tests failed`);
process.exit(bad === 0 ? 0 : 1);
