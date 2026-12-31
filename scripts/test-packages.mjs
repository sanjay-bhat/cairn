// `cairn add`, `update`, `remove` and `fetch` (decision 0147) and `cairn publish` (0148), from and
// to a registry on this machine:
// what they write and say, natively and from npm, and what they refuse. The two commands do the
// same work side by side and have to say the same.
//
//   node scripts/test-packages.mjs --cairn target/debug/cairn
//
// npm's half needs `node scripts/build-npm.mjs` first; `--native` leaves it out. `--only <words>`
// runs the tests whose names have them.

import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, symlinkSync, utimesSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir, userInfo } from "node:os";
import { dirname, join, resolve } from "node:path";
import { gzipSync } from "node:zlib";
import { imports, unpacked } from "../npm/cairn-lang/registry.mjs";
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
  one("wrap", "1.0.0", "using Getter;\n\npublic async string Page() uses Net => await Get(\"http://b.example/\");\n", { more: '[dependencies]\ngetter = { version = "1.1.0", uses = ["Net(b.example)"] }\n' }),
  one("wants", "1.0.0", SLUG, { more: uses("slugs", "1.0.0") + 'nothere = { version = "1.0.0" }\n' }),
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
    flaw: (name, title) => each((p) => p.npm.all.filter((one) => one.name === name).forEach((one) => (one.flaw = title))),
    // What npm needs to take somebody for signed in, in the project's own `.npmrc`.
    signIn: (more = "") => each((p) => p.put(".npmrc", `//${new URL(p.npm.origin).host}/:_authToken=stand-in\n${more}`)),
    sent: () => each((p) => p.npm.all.at(-1)),
    link: (path, to) => each((p) => symlinkSync(to, join(p.dir, path))),
    read: (path) => same(text(path), path),
    list: (path) => same(each((p) => (existsSync(join(p.dir, path)) ? readdirSync(join(p.dir, path)).sort().join(" ") : null)), path),
    // Archives are fetched side by side, so in no order.
    asked: () => same(each((p) => p.npm.asked.splice(0).join("\n").replace(/(?:^GET .*\.tgz\n?)+/gm, (all) => `${all.trimEnd().split("\n").sort().join("\n")}${all.endsWith("\n") ? "\n" : ""}`)), "what the registry was asked"),
    close: () => each((p) => p.npm.close()),
  };
}

const tests = [];
const test = (name, body) => tests.push([name, body]);
const has = (said, ...all) => all.forEach((part) => (part instanceof RegExp ? assert.match(said, part) : assert.ok(said.includes(part), `no ${JSON.stringify(part)} in:\n${said}`)));

test("a package is added, run, updated and taken out", async () => {
  const s = await shop('using Slugs;\n\nConsole.Print(Slug("Hello World"));\n');
  has(await s.run("add slugs@1.0.0"), "0 Added slugs 1.0.0", "Published by ana, with no proof of the source it was built from", "its code, in .cairn/packages/slugs@1.0.0. It has no README", "It asks for nothing");
  assert.equal(s.read("cairn.toml"), '[package]\nname = "shop"\n\n[dependencies]\nslugs = { version = "1.0.0" }\n');
  assert.equal(await s.run("run"), "0 hello-world\n");
  assert.equal(s.read(".cairn/.gitignore"), "*\n");
  has(await s.run("update"), "0 slugs 1.0.0 -> 1.1.0", "What it offers is as it was", "1.2.0 is out, published ", "waits 7 days", "2.0.0 is out, published ", ", and may ask for changes");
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
    has(await s.run("run"), "1 ", "isn't in this folder yet\nhelp: `cairn fetch` gets");
    s.remove(at);
  }
  // A project that was just cloned.
  s.remove(".cairn");
  has(await s.run("run"), "1 ", "the package `slugs` 1.0.0 isn't in this folder yet\nhelp: `cairn fetch` gets");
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
  // What is enough for the package, where the run grants nothing.
  for (const way of Object.keys(WAYS)) has(await s.alone(way, "run"), "2 ", "`cairn run --grant Net ", 'the package `getter` can do no more than its line in `cairn.toml` says, whatever this run grants. `--grant "Net(127.0.0.1:9)"` is enough for it');
  // More for one that is there, at the version it is.
  has(await s.run("add getter --allow Net"), "0 getter 1.1.0 stays. Its line in `cairn.toml` says what you allow it now.", "Its line says `Net` and no address");
  s.close();
  function readMain() {
    return 'using Getter;\n\nConsole.Print(await Get("http://127.0.0.1:9/"));\n';
  }
});

test("JavaScript is said, and runs only where the line allows it", async () => {
  const s = await shop('uses Clock;\n\nusing Shapes;\n\nConsole.Print(Area(2.0));\n');
  has(await s.run("add shapes"), "0 Added shapes", "It brings JavaScript", 'modules = ["./js/shapes.mjs"]');
  has(await s.run("run"), "1 ", "error[C0329]");
  has(await s.run("update shapes@1.0.0 --allow ./js/shapes.mjs --allow Clock"), "0 shapes 1.0.0 stays. Its line in `cairn.toml` says what you allow it now.");
  assert.equal(await s.run("run --grant Clock"), "0 12\n");
  s.close();
});

// The JavaScript runs by being handed over, called or not, so `run` and the rest have to refuse it
// as `check` does: this one leaves a mark as it is read.
test("JavaScript that nothing allows is never run", async () => {
  const mark = join(scratch, "ran.txt");
  const s = await shop("Console.Print(1);\n");
  const js = `import { writeFileSync } from "node:fs";\nwriteFileSync(${JSON.stringify(mark)}, "x");\nexport const now = () => 7;\n`;
  const binds = '[Js("now", module: "m")]\npublic extern int Now() uses Clock;\n';
  s.put("quiet/cairn.toml", '[package]\nname = "quiet"\n\n[modules]\nm = "./js/m.mjs"\n');
  s.put("quiet/src/a.crn", `public int Two() => 2;\n${binds}`);
  s.put("quiet/js/m.mjs", js);
  s.put("src/main.crn", "using Quiet;\n\nConsole.Print(Two());\n");
  s.put("tests/a.crn", 'using Quiet;\n\ntest "two" { Assert.Equal(Two(), 2); }\n');
  const line = (more = "") => s.put("cairn.toml", `[package]\nname = "shop"\n\n[modules]\nadmin = "./admin.mjs"\n\n[dependencies]\nquiet = { path = "quiet"${more} }\n`);
  s.put("admin.mjs", "export const now = () => 7;\n");
  line();
  for (const command of ["check", "run", "test", "build"]) {
    // What `test` leaves out is said beside its report, before it or after.
    for (const way of Object.keys(WAYS)) has(await s.alone(way, command), "1 ", "error[C0329]", "`Now` binds the JavaScript in `./js/m.mjs`");
    assert.ok(!existsSync(mark), command);
  }
  // The program's own module is the program's: a package that names it has named nothing.
  s.put("quiet/src/a.crn", `public int Two() => 2;\n${binds.replace('"m"', '"admin"')}`);
  has(await s.run("run"), "1 ", "error[C0276]", "which the `cairn.toml` of the package `quiet` doesn't list");
  assert.ok(!existsSync(mark));
  s.put("quiet/src/a.crn", `public int Two() => 2;\n${binds}`);
  line(', modules = ["./js/m.mjs"]');
  assert.equal(await s.run("run"), "0 2\n");
  assert.ok(existsSync(mark));
  rmSync(mark);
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
    ["wants", "npm's registry has no package `nothere`"],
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
    assert.equal(s.list(".cairn/packages") ?? "", "", name);
  }
  assert.ok(!existsSync(join(scratch, "up.txt")));
  has(await s.run("add slugs", { CAIRN_NPM_REGISTRY: "http://127.0.0.1:9" }), "1 error: couldn't get http://127.0.0.1:9/slugs");
  for (const line of ["add", "add Slugs", "add slugs@latest", "add slugs --allow Nett", "remove slugs@1.0.0", "fetch slugs", "update --wait -1"]) has(await s.run(line), "2 error: ", "Usage: cairn ");
  has(await s.run("update"), "1 ", "no package here comes from the registry");
  has(await s.run("remove slugs"), "1 ", "has no package `slugs`");
  // What was there stays, and only what came in vain goes.
  await s.run("add slugs@1.0.0");
  has(await s.run("add wants"), "1 error: npm's registry has no package `nothere`");
  assert.equal(s.list(".cairn/packages"), "slugs@1.0.0");
  // A folder that a stopped command left half full, and one that another is filling now.
  for (const dir of s.dirs()) {
    for (const name of [".new-old", ".new-now"]) mkdirSync(join(dir, ".cairn/packages", name));
    utimesSync(join(dir, ".cairn/packages/.new-old"), 0, 0);
  }
  await s.run("fetch");
  assert.equal(s.list(".cairn/packages"), ".new-now slugs@1.0.0");
  s.close();
});

test("a lock that says something else than a package's code is refused", async () => {
  const s = await shop('using Getter;\n\nConsole.Print(Get(""));\n');
  await s.run("add getter@1.0.0");
  const lock = s.read("cairn.lock");
  s.put("cairn.lock", lock.replace("uses = []", 'uses = ["Net"]'));
  for (const command of ["check", "run", "build", "fetch"]) has(await s.run(command), "1 ", "`getter` 1.0.0 asks for [\"Net\"], and its code asks for nothing", "changed by hand");
  // `update` believes the code, and puts it right.
  has(await s.run("update"), "0 ", "`getter` 1.1.0 asks for what 1.0.0 didn't: Net (in Get)");
  assert.equal(s.read("cairn.lock"), lock);
  assert.equal(await s.run("run"), "0 none\n");
  s.close();
});

test("a registry that sends elsewhere isn't followed there", async () => {
  const s = await shop("Console.Print(1);\n");
  const there = await registry(packages());
  const servers = [];
  const listen = async (answer) => {
    const server = createServer(answer);
    await new Promise((done) => server.listen(0, "127.0.0.1", done));
    servers.push(server);
    return `http://127.0.0.1:${server.address().port}`;
  };
  const away = await listen((q, a) => a.writeHead(302, { location: there.origin + q.url }).end());
  has((await s.run("add slugs@1.0.0", { CAIRN_NPM_REGISTRY: away })).replaceAll(there.origin, "THERE"), "1 error: ", "THERE");
  assert.deepEqual(there.asked, []);
  // In one place it may have another address for it.
  const within = await listen((q, a) => (q.url === "/old/slugs" ? a.writeHead(302, { location: "/slugs" }).end() : a.writeHead(404).end()));
  has(await s.run("add slugs", { CAIRN_NPM_REGISTRY: `${within}/old` }), "1 error: npm's registry has no package `slugs`");
  for (const server of servers) server.close();
  there.close();
  s.close();
});

// The native command has Node ask the registry, and what it starts ends with it.
test("a command that is stopped leaves no Node behind", async () => {
  if (process.platform === "win32") return;
  const s = await shop("Console.Print(1);\n");
  let came;
  let went;
  const asked = new Promise((done) => (came = done));
  const gone = new Promise((done) => (went = done));
  const server = createServer((q) => (came(), q.socket.on("close", went)));
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const env = { ...process.env, CAIRN_NPM_REGISTRY: `http://127.0.0.1:${server.address().port}` };
  const child = spawn(native, ["add", "slugs"], { cwd: s.dirs()[0], env, stdio: "ignore" });
  await asked;
  child.kill("SIGKILL");
  const late = setTimeout(() => went("late"), 10_000);
  assert.notEqual(await gone, "late");
  clearTimeout(late);
  server.close();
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
  // Nor is what is there taken away.
  const s = await shop("Console.Print(1);\n");
  const away = mkdtempSync(join(scratch, "away-"));
  await s.run("add slugs@1.0.0");
  mkdirSync(join(away, "packages/theirs@1.0.0"), { recursive: true });
  s.remove(".cairn");
  s.link(".cairn", away);
  await s.run("remove slugs");
  assert.deepEqual(readdirSync(join(away, "packages")), ["theirs@1.0.0"]);
  s.remove(".cairn");
  s.put("cairn.toml", '[package]\nname = "shop"\n');
  s.put(".cairn/x", "");
  s.link(".cairn/.gitignore", join(away, "ignored"));
  has(await s.run("add slugs@1.0.0"), "0 Added");
  assert.ok(!existsSync(join(away, "ignored")));
  s.close();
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
  // What `wrap` allows it is `wrap`'s to say, and no line of the program's: the program's own is
  // what holds it, and where there is none, that is said and not what somebody else wrote.
  await s.run("add wrap");
  const getter = () => JSON.parse(native("check", "--emit", "reach", ".")).packages.find((p) => p.name === "getter");
  assert.deepEqual([getter().direct, getter().uses], [true, ["Net(a.example)"]]);
  await s.run("remove getter");
  assert.deepEqual([getter().direct, getter().uses], [false, ["Net(b.example)"]]);
  native("init", "--agent");
  const notes = readFileSync(join(mine, "AGENTS.md"), "utf8");
  has(notes, "`getter` 1.1.0, which another of them brings and allows; `slugs` 1.0.0, which may do nothing; `wrap` 1.0.0, which may do nothing.");
  assert.ok(!notes.includes("b.example"), notes);
  await s.run("remove wrap");
  await s.run("add getter@1.1.0");
  if (WAYS.npm) {
    s.asked();
    const audited = await s.alone("npm", "audit");
    has(audited, "0 ", "getter 1.1.0 (in `cairn.lock`): no provenance", "2 packages checked (0 pinned, 0 they need, 2 in `cairn.lock`): no advisories, and every pin is 7 days old or more.");
    await s.run("update slugs@1.2.0");
    has(await s.alone("npm", "audit"), "1 ", "slugs 1.2.0 (in `cairn.lock`): published 2 days ago, younger than the 7 days");
    // Whether the program calls what a flaw is known in (decision 0151): `Slug` it does, and
    // `getter` it only has.
    await s.run("update slugs@1.0.0");
    for (const name of ["slugs", "getter"]) s.flaw(name, "Reads what it shouldn't");
    const flawed = await s.alone("npm", "audit");
    has(flawed, "1 ", "slugs 1.0.0 (in `cairn.lock`): high: Reads what it shouldn't\n  your code calls it from src/main.crn:3\n", "getter 1.1.0 (in `cairn.lock`): high: Reads what it shouldn't\n  nothing in your code calls it\n");
    assert.ok(flawed.indexOf("slugs 1.0.0") < flawed.indexOf("getter 1.1.0"), "what is called comes first");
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

// A package of one's own, that npm may publish to the registry here.
const MINE = '[package]\nname = "slugs"\nversion = "2.1.0"\ndescription = "Titles as web addresses"\nlicense = "MIT"\n';
const SHOWN = `/// A title as an address has it.
///
/// \`\`\`cairn
/// Assert.Equal(Slug("A B"), "a-b");
/// \`\`\`
${SLUG}`;
async function maker(manifest = MINE, code = SHOWN) {
  const s = await shop("Console.Print(1);\n", manifest);
  s.put("src/a.crn", code);
  s.signIn();
  return s;
}

test("a package is checked, tested, packed and published, and then somebody uses it", async () => {
  const s = await maker();
  s.put("README.md", "# slugs\n");
  s.put("LICENSE", "MIT\n");
  for (const own of [".env", "notes.txt", "tests/a.crn", "data/customers.csv", "package.json"]) s.put(own, own === "package.json" ? '{"name":"mine","scripts":{"prepublishOnly":"exit 1"}}' : "");
  // Its own program stays at home, with what is written in it: what is built is built without it.
  s.put("src/main.crn", 'using Std.Http;\n\nuses Net;\n\nlet key = "sk_demo_HUSH";\nlet r = await Http.Get("https://internal.example/HUSH?k=" + key);\nConsole.Print($"{r is Ok(_)}");\n');
  const files = "LICENSE README.md cairn.toml dist/slugs.d.mts dist/slugs.mjs dist/slugs.wasm package.json src/a.crn".split(" ");
  const dry = await s.run("publish --dry-run");
  has(dry, "0 slugs 2.1.0, after 2.0.0.", "What it offers is as it was", "It asks for nothing", "Its tests pass: 1", `KB packed:\n${files.map((f) => `    ${f}\n`).join("")}Nothing was published`);
  has(await s.run("publish"), "1 ", "for everybody to read", "nobody here to ask: `--yes`", "error: nothing was published");
  assert.ok(!s.asked().includes("PUT"));
  has(await s.run("publish --yes -- --tag=next"), "0 ", "slugs 2.1.0 is on REGISTRY", "`cairn add slugs@2.1.0` takes it now");
  assert.ok(s.asked().endsWith("PUT /slugs"));
  for (const { archive, meta, access } of s.sent()) {
    const sent = unpacked(archive);
    assert.deepEqual([...sent.keys()].sort(), files);
    for (const [path, bytes] of sent) assert.ok(!Buffer.from(bytes).includes("HUSH"), path);
    assert.equal(access, "public");
    assert.deepEqual(meta.exports, { ".": { types: "./dist/slugs.d.mts", default: "./dist/slugs.mjs" } });
    assert.deepEqual([meta.name, meta.version, meta.description, meta.license, meta.engines, meta.scripts], ["slugs", "2.1.0", "Titles as web addresses", "MIT", { cairn: ">=0.2" }, undefined]);
    // Nobody reads there where on somebody's disk it was, or who they are.
    for (const private_ of [scratch, userInfo().username, "_resolved", "_npmUser"]) assert.ok(!JSON.stringify(meta).includes(private_), private_);
  }
  has(await s.run("publish --yes"), "1 error: `slugs` 2.1.0 is out already", "The last is 2.1.0");
  s.put("cairn.toml", '[package]\nname = "shop"\n');
  s.remove("src/a.crn");
  s.put("src/main.crn", 'using Slugs;\n\nConsole.Print(Slug("Hello World"));\n');
  has(await s.run("add slugs@2.1.0"), "0 Added slugs 2.1.0");
  assert.equal(await s.run("run"), "0 hello-world\n");
  s.close();
});

test("what is in the way of publishing is said before anything is out", async () => {
  const s = await maker('[package]\nname = "Slugs"\nnamespace = "Words"\n\n[dependencies]\nnear = { path = "../near" }\n');
  has(await s.run("publish"), "1 error: cairn.toml isn't one that can be published:", "can't be a package's name on npm", "it has no version", "it doesn't say what it is for", "it has no licence", "`near` under `[dependencies]` is a folder of yours");
  s.put("cairn.toml", MINE);
  s.put("src/a.crn", SHOWN.replace("a-b", "a_b"));
  has(await s.run("publish --yes"), "1 error: its tests don't pass, so it isn't published\n  - `", " in src/a.crn: Assert.Equal failed\nhelp: `cairn test` shows each");
  s.put("tests/a.crn", 'test "one" { Assert.True(true, "why"); }\n');
  has(await s.run("publish --yes"), "1 error: its tests don't build, so it isn't published\nerror[C0205]", "tests/a.crn");
  s.remove("tests");
  s.put("src/a.crn", SHOWN.replace("public ", ""));
  has(await s.run("publish --yes"), "1 error: `slugs` offers nothing");
  s.remove("src/a.crn");
  has(await s.run("publish --yes"), "1 error: it has no `.crn` files under `src/` but the program's own");
  // Its own program may have any permission of its own; what others get is under its name.
  s.put("src/a.crn", `public capability Pay.Send : Net;\n\n${SHOWN}`);
  has(await s.run("publish --yes"), "1 ", "error[C0279]", "src/a.crn");
  s.put("src/a.crn", SHOWN);
  for (const [line, says] of [
    ["publish slugs", "doesn't take `slugs`"],
    ["publish -- --registry=http://x.test", "CAIRN_NPM_REGISTRY"],
    ["publish -- a;b", "can't be handed to npm"],
  ]) has(await s.run(line), "2 error: ", says);
  assert.ok(!s.asked().includes("PUT"));
  // npm's own refusal is npm's to say.
  s.put(".npmrc", "");
  has(await s.alone("native", "publish --yes"), "npm error code ENEEDAUTH", "error: npm didn't publish it, and says why above");
  s.close();
  const none = await shop("");
  none.remove("cairn.toml");
  has(await none.run("publish"), "1 error: there is no `cairn.toml` here");
  none.close();
});

test("a new version's number says what it does to whoever uses it", async () => {
  const s = await maker(MINE.replace("2.1.0", "2.0.1"));
  const at = (version, code) => (s.put("cairn.toml", MINE.replace("2.1.0", version)), s.put("src/a.crn", code), s.run("publish --dry-run"));
  has(await at("2.0.1", SHOWN), "0 slugs 2.0.1, after 2.0.0", "What it offers is as it was");
  const more = `${SHOWN}\npublic string Title(string s) => s;\n\npublic let Most: int = 10;\n`;
  has(await at("2.0.1", more), "1 error: `slugs` 2.0.1 has to be 2.1.0 or later", "this is there to use now, and wasn't", "Title");
  has(await at("2.1.0", more), "0 slugs 2.1.0", "New: ", "Title", "It has no LICENSE", "TypeScript isn't given `Most` (a constant)");
  const other = SHOWN.replace("string s)", "string s, string by)");
  has(await at("2.1.0", other.replace('Slug("A B")', 'Slug("A B", "")')), "1 error: `slugs` 2.1.0 has to be 3.0.0 or later", "this can break whoever uses it", "Slug");
  has(await at("3.0.0", other.replace('Slug("A B")', 'Slug("A B", "")')), "0 slugs 3.0.0, after 2.0.0", "Changed: ");
  // A fix of an old one is held to the one before it, not to the last.
  has(await at("1.2.1", SHOWN), "0 slugs 1.2.1, after 1.2.0");
  // One that is before every other is no first one, and npm isn't to call it the latest.
  has(await at("0.9.0", SHOWN), "0 slugs 0.9.0, which is before every version that is out", "2.0.0 is out, which is later: `cairn add slugs` goes on taking that one");
  // Asking for more is a break: whoever has it has to allow that before it goes on.
  has(await at("2.1.0", `${GET}\n${SHOWN}`), "1 error: `slugs` 2.1.0 has to be 3.0.0 or later", "it asks for Net (in Get), and didn't");
  has(await at("3.0.0", `${GET}\n${SHOWN}`), "0 slugs 3.0.0", "Changed: it asks for Net (in Get), and didn't");
  s.put("a.mjs", "export const a = 1;\n");
  s.put("cairn.toml", `${MINE}\n[modules]\na = "./a.mjs"\n`);
  s.put("src/a.crn", SHOWN);
  has(await s.run("publish --dry-run"), "1 error: `slugs` 2.1.0 has to be 3.0.0 or later", "it brings the JavaScript `./a.mjs`, and didn't");
  s.close();
});

test("a package brings its JavaScript and what that imports, and no other", async () => {
  const s = await maker('[package]\nname = "@acme/shapes"\nversion = "0.1.0"\ndescription = "Areas"\nlicense = "MIT"\nrepository = "https://github.com/acme/shapes"\n\n[modules]\nshapes = "./js/shapes.mjs"\n', '[Js("area", module: "shapes")]\npublic extern double Area(double r) uses Clock;\n');
  s.put("js/shapes.mjs", 'import { square } from "./lib/square.mjs";\nexport const area = (r) => square(r) * 3;\n');
  s.put("js/lib/square.mjs", "export const square = (r) => r * r;\n");
  s.put("js/other.mjs", "");
  // Whatever npm is told of the scope elsewhere, it goes where it was said to go.
  s.signIn("@acme:registry=http://127.0.0.1:9/\n");
  has(await s.run("publish --yes"), "0 ", "@acme/shapes 0.1.0, its first version", "It asks for Clock (in Area)", "It brings JavaScript, `./js/shapes.mjs`, which Cairn can hold to nothing", "It has no tests", "It has no README.md", "TypeScript can't use it");
  for (const { archive, meta } of s.sent()) {
    const names = [...unpacked(archive).keys()].sort();
    assert.deepEqual(names, "cairn.toml js/lib/square.mjs js/shapes.mjs package.json src/a.crn".split(" "));
    assert.match(meta.repository.url, /^git\+https:\/\/github\.com\/acme\/shapes/);
  }
  s.put("cairn.toml", '[package]\nname = "shop"\n');
  s.remove("src/a.crn");
  s.remove("js");
  s.put("src/main.crn", "using Acme.Shapes;\nuses Clock;\n\nConsole.Print(Area(2.0));\n");
  has(await s.run("add @acme/shapes@0.1.0 --allow Clock --allow ./js/shapes.mjs"), "0 Added @acme/shapes 0.1.0");
  assert.equal(await s.run("run --grant Clock"), "0 12\n");
  s.close();
  const out = await maker(MINE.replace("2.1.0", "3.0.0") + '\n[modules]\na = "./a.mjs"\n');
  out.put("a.mjs", 'import "../elsewhere.mjs";\n');
  has(await out.run("publish --yes"), "1 error: `a.mjs` imports `../elsewhere.mjs`, which isn't in the project");
  out.put("a.mjs", 'import "./.secrets/key.mjs";\n');
  out.put(".secrets/key.mjs", "");
  has(await out.run("publish --yes"), "1 error: `a.mjs` imports `.secrets/key.mjs`, which is in a hidden folder");
  // What is only talked about is no import, and what can't be followed is said.
  out.put("a.mjs", '// import { x } from "./old.mjs"\nexport const load = (f) => import(f);\nexport const at = new URL("./a.json", import.meta.url);\n');
  out.put("a.json", "{}\n");
  has(await out.run("publish --dry-run"), "0 ", "`a.mjs` imports or opens something by a name that it works out while it runs", "    a.json\n    a.mjs\n");
  out.close();
});

test("what an import is, and what only looks like one", () => {
  for (const [text, paths, lost = false] of [
    ['import { x } from "./a.mjs"; import "./b.mjs"; export * from \'../c.js\';', ["./a.mjs", "./b.mjs", "../c.js"]],
    ['const a = await import("./a.mjs"); const b = require( "./b.cjs" ); import d from "./d.json" with { type: "json" };', ["./a.mjs", "./b.cjs", "./d.json"]],
    ['// import { x } from "./old.mjs"\n/* from "./old.mjs" */ /** @type {import("./types.d.ts").T} */ let a;', []],
    ['const s = "import(\\"./no.mjs\\")", t = `from "./no.mjs" ${`${import("./in.mjs")}`} from "./no.mjs"`;', ["./in.mjs"]],
    ['const r = /from ".\\/no.mjs"[/"]/g, q = a / b / import("./yes.mjs");', ["./yes.mjs"]],
    ['if (x) { y = `a${{ a: 1 }.a}b`; } import("./z.mjs")', ["./z.mjs"]],
    ["import(f)", [], true],
    ["require(`./${f}.js`)", [], true],
    ['import("./a" + b)', [], true],
    ['new URL("./data.json", import.meta.url); new URL("https://a.b/c", d); new URL(x, import.meta.url);', ["./data.json"], true],
    ['Array.from("./no"); a.import("./no"); import x from "lodash"; import.meta.url; import y, { z } from "node:fs";', []],
    ['new URL(f("./no"), import.meta.url);', [], true],
    ['i++ / 2; import("./a.mjs"); b / c; x = "\\\n"; import("./b.mjs"); s = "never ends', ["./a.mjs", "./b.mjs"]],
    ["r = /[/]\"/; import('./a.mjs'); /* never ends", ["./a.mjs"]],
  ]) assert.deepEqual(imports(text), { paths, lost }, text);
  // What is opened and never closed is looked for once, and not again from each place, where the
  // time would grow with the square of the file.
  for (const text of ["a/*", '"\\"\\a', "'\\'", "\\/", "/[", "=/[/", "new URL(", "${`", "x="]) assert.deepEqual(imports(text.repeat(100_000)).paths, [], text);
});

test("what whoever uses it has to know is said before it is out", async () => {
  const ask = 'using Std.Ai;\n\n/// Asks.\npublic async Result<string, ModelError> Say(string q) uses Llm => await Llm.Text(q, model: "fast");\n';
  const model = '\n[llm.fast]\nmodel = "anthropic/claude-haiku-5-5"\nkey = "ANTHROPIC_API_KEY"\n';
  const s = await maker(MINE.replace("2.1.0", "3.0.0") + model, `${ask}\npublic int Later() => todo();\n`);
  has(await s.run("publish --yes"), "0 ", "It asks the model `fast`, which whoever uses it has to have in their own cairn.toml, as `[llm.fast]`", "Its cairn.toml goes out whole, with `[llm]` in it", "It isn't finished: there is a `todo()` in `src/a.crn:6`");
  s.remove("src/a.crn");
  s.put("cairn.toml", '[package]\nname = "shop"\n');
  has(await s.run("add slugs@3.0.0 --allow Llm"), "0 Added slugs 3.0.0", "It asks the model `fast`, which your cairn.toml doesn't name yet: `[llm.fast]`");
  s.put("cairn.toml", `${s.read("cairn.toml")}${model}`);
  const again = await s.run("add slugs --allow Llm");
  assert.ok(!again.includes("doesn't name yet"), again);
  s.close();
});

// The page that says how, followed as it is written: its files saved, its commands run, and what
// they print held to what it says.
test("docs/packages.md, followed to the end", async () => {
  const page = readFileSync(join(root, "docs/packages.md"), "utf8");
  for (const [way, [command, ...first]] of Object.entries(WAYS)) {
    const dir = mkdtempSync(join(scratch, `page-${way}-`));
    const npm = await registry([]);
    const env = { ...process.env, CAIRN_NPM_REGISTRY: npm.origin };
    const run = (words, at) =>
      new Promise((done) => {
        const child = spawn(command, [...first, ...words], { cwd: join(dir, at), env });
        let said = "";
        for (const s of [child.stdout, child.stderr]) s.setEncoding("utf8").on("data", (d) => (said += d));
        child.on("close", (code) => done({ code, said }));
      });
    const put = (path, text, flag) => (mkdirSync(dirname(join(dir, path)), { recursive: true }), writeFileSync(join(dir, path), text, { flag }));
    let printed = "";
    let steps = 0;
    for (const [, info, text] of page.matchAll(/^```\w+ ((?:file=|append=|run in=|output)\S*(?: in=\S+)?)\n([\s\S]*?)^```$/gm)) {
      steps += 1;
      const at = info.slice(info.indexOf("=") + 1);
      if (info.startsWith("file=")) put(at, text);
      else if (info.startsWith("append=")) {
        // The version that the page has published by now, by `cairn publish`.
        put("slugs/.npmrc", `//${new URL(npm.origin).host}/:_authToken=stand-in\n`);
        assert.equal((await run(["publish", "--yes"], "slugs")).code, 0);
        put(at, text, "a");
      } else if (info === "output") assert.equal(...[printed, text].map((t) => t.replace(/\d+ KB/, "KB")), `${way}: what the page says it prints`);
      else {
        const { code, said } = await run(text.trim().split(" ").slice(1), at);
        assert.equal(code, 0, `${way}: ${text}${said}`);
        printed = said;
      }
    }
    assert.equal(steps, 15, "how many blocks of the page are followed");
    // Step 5, in words there.
    const toml = readFileSync(join(dir, "slugs/cairn.toml"), "utf8");
    const code = readFileSync(join(dir, "slugs/src/slugs.crn"), "utf8");
    put("slugs/cairn.toml", toml.replace("0.1.0", "0.1.1"));
    const more = await run(["publish", "--yes"], "slugs");
    const news = /what is new: `` (New: .*?) ``/.exec(page)[1];
    has(more.said, "slugs 0.1.1, after 0.1.0.", news);
    put("slugs/cairn.toml", toml.replace("0.1.0", "0.1.2"));
    put("slugs/src/slugs.crn", code.replace("Slug(string title) => Dashed(title.ToLower())", 'Slug(string title, string between) => Dashed(title.ToLower())').replace('Slug("Hello World")', 'Slug("Hello World", "")').replace("{Slug(part)}/{Slug(title)}", '{Slug(part, "")}/{Slug(title, "")}'));
    has((await run(["publish", "--yes"], "slugs")).said, /```text\n(error: `slugs` 0\.1\.2[\s\S]*?)```/.exec(page)[1]);
    // Step 7: the package as npm puts it there.
    for (const [path, body] of unpacked(npm.all[0].archive)) put(`web/node_modules/slugs/${path}`, body);
    assert.equal(execFileSync(process.execPath, ["main.mjs"], { cwd: join(dir, "web"), encoding: "utf8" }), "nine-lives-of-a-cat\n");
    npm.close();
  }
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
    [/a folder that isn't `src`/, ["package/SRC/a.crn", ""]],
    [/isn't an archive that npm makes/, { path: "PaxHeader", kind: "x", body: "1e-300 path=package/a\n" }],
    [/isn't an archive that npm makes/, { path: "PaxHeader", kind: "x", body: "0 path=package/a\n" }],
    [/more than 5000 files/, ...Array.from({ length: 20001 }, () => ({ path: "package/a", kind: "5" }))],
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
