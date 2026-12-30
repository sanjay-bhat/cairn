#!/usr/bin/env node
// Programs written for older releases build today, and do what they did (docs/promises.md,
// decision 0138).
//
//   node scripts/test-older-programs.mjs [--cairn target/debug/cairn] [--all]
//
// The programs are this repository's own, as each release since v0.1.0 had them: the corpus,
// the examples, the film app, and the code in the spec and the guides, which is what people copy.
// One that is the same today has its test there already, so only those that were changed or taken
// away since are read from their release and tried here, which is what keeps this short. So
// changing a program of the corpus to suit the compiler doesn't hide that the old one broke.
// `--all` tries every one.
//
// What a message says may change in any release. What may not is that a program is taken, what
// it prints, how it ends, and that a test which passed passes. `tests/corpus/valid` isn't here:
// what is in it checked and never built, so nobody has a program like it.
import { execFile, execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const option = (name, or) => {
  const i = process.argv.indexOf(`--${name}`);
  return i < 0 ? or : process.argv[i + 1];
};
const cairn = resolve(option("cairn", join(root, "target/debug/cairn")));
const all = process.argv.includes("--all");

/** What a release refuses or stops on purpose, each with the decision that says why and what a
    program is told: a security fix may do that in a `0.1.x`, and `0.2` where decision 0141 has
    it. */
const BREAKS = {
  number: { why: "0141, choice 2", says: "JSON has no number for `Infinity`, at `$[0]`" },
  dbWrite: { why: "0141, choice 3", says: "there is no capability `Db.Write` since `0.2`: write `Db`" },
  outside: { why: "0141, choice 1", says: "isn't told whether its prompt holds text from outside" },
  spent: { why: "0141, choice 6", says: "there is no `ModelError.Spent` since `0.2`: write `BudgetExceeded`" },
  response: { why: "0141, choice 6", says: "there is no `HttpResponse.Status` since `0.2`: write `StatusCode`" },
  stream: { why: "0141, choice 6", says: "there is no `HttpStream.Status` since `0.2`: write `StatusCode`" },
  key: { why: "0141, choice 6", says: "there is no `PublicKey` since `0.2`: write `Ed25519PublicKey`" },
  equal: { why: "0141, choice 4", says: "`==` needs `T` to be `Equatable`" },
  word: { why: "0141, refused", says: "`ToString` needs `public`, or `private` on purpose" },
  types: { why: "0141, refused", says: "takes no type arguments" },
  place: { why: "0141, refused", says: "its fields are read by name" },
  twice: { why: "0142", says: "` from both `" },
  // Printed, where it was `Decode`.
  mismatch: { why: "0141, choice 6", says: "Err(Mismatch(Path: " },
  // Printed by a job that wasn't started before, in generic code that reads no answer.
  everyTask: { why: "0143", says: "sending 3" },
};
/** The programs that meet one, with all they meet, and what is `left` of it once `cairn fix` has
    been over them: with nothing left, a program has to do again what it did. One that is taken
    after all fails this, and so does one that is told something else. */
const REFUSED = new Map([
  ["v0.1.0 examples/07-async-fetch.crn", { told: ["response"], left: [] }],
  ["v0.1.0 tests/corpus/run/namespace-in-full", { told: ["place"], left: ["place"] }],
  ["v0.1.8 tests/corpus/run/namespace-in-full", { told: ["place"], left: ["place"] }],
  ["v0.1.0 tests/corpus/run/generic-inference", { told: ["twice"], left: ["twice"] }],
  ["v0.1.0 tests/corpus/run/interface-properties-shared", { told: ["twice"], left: ["twice"] }],
  ["v0.1.0 tests/corpus/run/http-bytes", { told: ["mismatch"], left: ["mismatch"] }],
  ["v0.1.0 tests/corpus/run/http-streamed", { told: ["response", "stream"], left: [] }],
  ["v0.1.0 tests/corpus/run/std-crypto", { told: ["key"], left: ["key"] }],
  ["v0.1.0 tests/host/costly.crn", { told: ["stream"], left: [] }],
  ["v0.1.0 tests/host/host-agents.crn", { told: ["response"], left: [] }],
  ["v0.1.0 tests/host/secrets.crn", { told: ["response"], left: [] }],
  ["v0.1.0 tests/host/unasked.crn", { told: ["response"], left: [] }],
  ["v0.1.0 tests/corpus/run/interfaces", { told: ["equal"], left: [] }],
  ["v0.1.0 tests/corpus/run/printing", { told: ["word"], left: ["word"] }],
  ["v0.1.1 tests/corpus/run/std-ai-errors", { told: ["spent"], left: [] }],
  ["v0.1.3 tests/corpus/run/type-arguments-that-do-nothing", { told: ["types"], left: [] }],
  ["v0.1.3 examples/09-ai-agent-tools.crn", { told: ["response"], left: [] }],
  ["v0.1.8 apps/films", { told: ["spent"], left: [] }],
  ["v0.1.0 tests/corpus/run/std-json", { told: ["number"], left: ["number"] }],
  ["v0.1.0 tests/corpus/run/uses", { told: ["dbWrite"], left: [] }],
  ["v0.1.12 tests/corpus/run/generic-waits", { told: ["everyTask"], left: ["everyTask"] }],
  ["v0.1.3 spec-05-ai.md-5.crn", { told: ["outside"], left: ["outside"] }],
  ["v0.1.3 tests/corpus/projects/agent-tools", { told: ["outside"], left: ["outside"] }],
  ["v0.1.3 tests/host/agent-small.crn", { told: ["outside"], left: [] }],
  ["v0.1.3 tests/host/agents.crn", { told: ["outside", "response"], left: ["outside"] }],
  ["v0.1.3 tests/host/chat-small.crn", { told: ["outside"], left: ["outside"] }],
  ["v0.1.3 tests/host/chat.crn", { told: ["outside"], left: ["outside"] }],
  ["v0.1.3 tests/host/mcp-server.crn", { told: ["outside"], left: ["outside"] }],
  ["v0.1.4 examples/18-help-desk", { told: ["dbWrite", "outside"], left: ["outside"] }],
  ["v0.1.4 spec-05-ai.md-4.crn", { told: ["outside"], left: ["outside"] }],
  ["v0.1.4 tests/corpus/projects/owned-rows", { told: ["dbWrite"], left: [] }],
  ["v0.1.8 tests/host/streamed.crn", { told: ["outside"], left: ["outside"] }],
]);

/** What checked in a release that couldn't build it yet: parts of the AI library, which came
    with v0.1.1 to v0.1.7, and had other names while they were only a plan. */
const NEVER_BUILT = new Set([
  "v0.1.0 examples/08-ai-triage.crn",
  "v0.1.0 examples/09-ai-agent-tools.crn",
  "v0.1.0 examples/10-ai-eval.crn",
  "v0.1.1 examples/10-ai-eval.crn",
]);

const WHERE = ["tests/corpus/run", "tests/corpus/projects", "tests/host", "examples", "apps/films"];
/** The documents whose code `scripts/check-spec-code.py` holds to the compiler. */
const PAGES = ["spec", "README.md", "docs/guide.md", "docs/language.md", "bench/models/primer.md"];
const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 });
const tree = (ref, where = WHERE) =>
  new Map(git("ls-tree", "-r", ref, "--", ...where).trim().split("\n").filter(Boolean).map((line) => {
    const [about, path] = line.split("\t");
    return [path, about.split(" ")[2]];
  }));

/** Which program a file is a part of, and of what kind; `null` for one that is no program's. */
function unitOf(path, files) {
  const one = /^(tests\/corpus\/run\/.+)\.(crn|stdout)$/.exec(path);
  if (one) return { kind: "run", at: one[1] };
  const project = /^(tests\/corpus\/projects\/[^/]+?)(\/.+|\.stdout|\.tests)$/.exec(path);
  if (project) return { kind: "project", at: project[1] };
  if (path.startsWith("apps/films/")) return { kind: "app", at: "apps/films" };
  const example = /^examples\/[^/]+/.exec(path);
  if (example && path === example[0]) return path.endsWith(".crn") ? { kind: "example", at: path } : null;
  if (example) return files.has(`${example[0]}/cairn.toml`) ? { kind: "app", at: example[0] } : null;
  return path.startsWith("tests/host/") && path.endsWith(".crn") ? { kind: "example", at: path } : null;
}

const run = (args, { cwd, input } = {}) =>
  new Promise((done) => {
    const child = execFile(cairn, args, { cwd, encoding: "utf8", maxBuffer: 1 << 26, timeout: 120_000 }, (error, stdout, stderr) =>
      done({ code: error === null ? 0 : typeof error.code === "number" ? error.code : `stopped by ${error.signal ?? error.code}`, stdout: stdout.replaceAll("\r\n", "\n"), stderr }));
    child.stdin.on("error", () => {});
    child.stdin.end(input ?? "");
  });
const read = (file) => (existsSync(file) ? readFileSync(file, "utf8").replaceAll("\r\n", "\n") : null);
const start = (text) => text.trim().split("\n").slice(0, 6).join("\n      ");
/** What a report says of each test: a name, and whether it passed. One that wasn't run says nothing. */
const verdicts = (report) => new Map([...report.matchAll(/^\s*(ok|FAIL\w*) +(.*?)(?: \([\d.]+ ?m?s\))?$/gm)].map(([, how, name]) => [name, how === "ok"]));
/** The programs in a document, as `check-spec-code.py` makes them: those it says are to check. */
function blocksOf(text) {
  const out = [];
  for (const [, marks, code] of text.matchAll(/((?:^<!-- (?:prelude|expect|unchecked):[^]*?-->\n)*)^```cairn\n([^]*?)^```/gm)) {
    if (/<!-- (expect|unchecked):/.test(marks)) continue;
    const before = [...marks.matchAll(/<!-- prelude:([^]*?)-->/g)].map((m) => m[1].trim()).join("\n");
    out.push(`${before === "" ? "" : `${before}\n`}${code.replace(/(?<![.\w])\.\.\.(?![.\w])/g, "todo();")}`);
  }
  return out;
}

/** What is wrong with one program of an older release, with `all` it was told, or `null`. */
const no = (short, all = short) => ({ short, all });
async function wrong({ kind, at }, dir) {
  const path = join(dir, at);
  if (kind === "run") {
    const text = read(`${path}.crn`);
    const said = (key) => new RegExp(`^//@ ${key}: (.*)$`, "m").exec(text)?.[1];
    const args = ["run", ...(said("grant") ? ["--grant", said("grant")] : []), `${path}.crn`, ...(said("args") ? ["--", ...said("args").split(/\s+/)] : [])];
    const got = await run(args, { input: said("input")?.replaceAll("\\n", "\n").replaceAll("\\r", "\r") });
    const code = Number(said("exit") ?? 0);
    if (got.code !== code) return no(`it ended with ${got.code}, and did with ${code}: ${start(got.stderr)}`, got.stderr);
    const printed = read(`${path}.stdout`) ?? "";
    return got.stdout === printed ? null : no(`it prints\n      ${start(got.stdout)}\n    and printed\n      ${start(printed)}`, got.stdout);
  }
  if (kind === "example" || kind === "block") {
    const got = await run(["check", path]);
    return got.code === 0 ? null : no(`it isn't taken: ${start(got.stderr)}`, got.stderr);
  }
  const check = await run(["check"], { cwd: path });
  if (check.code !== 0) return no(`it isn't taken: ${start(check.stderr)}`, check.stderr);
  const printed = read(`${path}.stdout`);
  if (printed !== null) {
    const got = await run(["run"], { cwd: path });
    if (got.stdout !== printed) return no(`it prints\n      ${start(got.stdout)}\n    and printed\n      ${start(printed)}`);
  }
  const report = read(`${path}.tests`);
  if (report !== null || (kind === "app" && existsSync(join(path, "tests")))) {
    const got = await run(["test"], { cwd: path });
    if (report === null) return got.code === 0 ? null : no(`its tests fail: ${start(got.stdout + got.stderr)}`, got.stdout + got.stderr);
    const is = verdicts(got.stdout);
    for (const [name, passed] of verdicts(report)) if (is.get(name) !== passed) return no(`its test "${name}" ${passed ? "passed" : "failed"}, and ${is.has(name) ? "doesn't now" : "isn't run now"}`);
  }
  return null;
}

const tags = git("tag", "-l", "v0.1.*", "v0.2.*", "--sort=v:refname").trim().split("\n").filter(Boolean);
if (tags.length === 0) {
  console.error("error: no release's tag is here. Fetch them: `git fetch --tags`");
  process.exit(1);
}
const now = tree("HEAD");
// Each once: what is in today's documents is checked there.
const seen = new Set(all ? [] : [...tree("HEAD", PAGES).keys()].filter((p) => p.endsWith(".md")).flatMap((p) => blocksOf(git("show", `HEAD:${p}`))));
const work = [];
const made = mkdtempSync(join(tmpdir(), "cairn-older-"));
process.on("exit", () => rmSync(made, { recursive: true, force: true }));
for (const tag of tags) {
  const files = tree(tag);
  const units = new Map();
  for (const [path, blob] of files) {
    const unit = unitOf(path, files);
    if (unit === null) continue;
    const it = units.get(unit.at) ?? units.set(unit.at, { ...unit, tag, parts: [], same: true }).get(unit.at);
    it.parts.push(`${path} ${blob}`);
    if (now.get(path) !== blob) it.same = false;
  }
  for (const u of units.values()) if (NEVER_BUILT.has(`${tag} ${u.at}`)) seen.add(u.parts.join("\n"));
  const asked = [...units.values()].filter((u) => (all || !u.same) && !seen.has(u.parts.join("\n")));
  const dir = join(made, tag);
  mkdirSync(dir);
  for (const path of tree(tag, PAGES).keys()) {
    if (!path.endsWith(".md")) continue;
    for (const [i, code] of blocksOf(git("show", `${tag}:${path}`)).entries()) {
      if (seen.has(code)) continue;
      seen.add(code);
      const at = `${path.replaceAll("/", "-")}-${i + 1}.crn`;
      writeFileSync(join(dir, at), code);
      work.push({ kind: "block", at, tag, dir });
    }
  }
  const paths = [...files.keys()].filter((p) => asked.some((u) => p === u.at || p.startsWith(`${u.at}.`) || p.startsWith(`${u.at}/`)));
  // In parts, since a command's words have a limit.
  for (let i = 0; i < paths.length; i += 500) {
    const packed = execFileSync("git", ["archive", tag, "--", ...paths.slice(i, i + 500)], { cwd: root, maxBuffer: 1 << 28 });
    execFileSync("tar", ["-x", "-C", dir], { input: packed });
  }
  for (const u of asked) {
    seen.add(u.parts.join("\n"));
    // One that was refused may be taken now, or refused in other words.
    if (/^error/m.test(read(`${join(dir, u.at)}.stderr`) ?? "")) continue;
    work.push({ ...u, dir });
  }
}

let failures = 0;
const queue = [...work];
await Promise.all(Array.from({ length: 4 }, async () => {
  for (let u = queue.shift(); u !== undefined; u = queue.shift()) {
    const name = `${u.tag} ${u.at}`;
    const fail = (why) => (failures++, console.log(`FAIL ${name}${why}`));
    // Whether it is told of each of these, and of no other break.
    const meets = (problem, breaks) => Object.entries(BREAKS).every(([k, b]) => (problem?.all.includes(b.says) ?? false) === breaks.includes(k));
    const said = (breaks) => breaks.map((k) => `"${BREAKS[k].says}" (${BREAKS[k].why})`).join(" and ");
    const problem = await wrong(u, u.dir);
    const meant = REFUSED.get(name);
    if (meant === undefined) {
      if (problem !== null) fail(`: ${problem.short}`);
      continue;
    }
    if (!meets(problem, meant.told)) {
      fail(` should be told ${said(meant.told)}: ${problem?.short ?? "it is taken"}`);
      continue;
    }
    const path = join(u.dir, u.at);
    await run(["fix", u.kind === "run" ? `${path}.crn` : path]);
    const left = await wrong(u, u.dir);
    if (meant.left.length === 0 ? left !== null : !meets(left, meant.left)) fail(`, after \`cairn fix\`, should ${meant.left.length === 0 ? "do what it did" : `be told ${said(meant.left)}`}: ${left?.short ?? "it is taken"}`);
  }
}));
for (const name of REFUSED.keys()) if (!work.some((u) => `${u.tag} ${u.at}` === name)) (failures++, console.log(`FAIL ${name} is in REFUSED, and isn't one of the programs tried`));
const kinds = Object.entries(Object.groupBy(work, (u) => u.kind)).map(([k, v]) => `${v.length} ${k}`).join(", ");
console.log(`${work.length} programs of ${tags.length} releases, ${tags[0]} to ${tags.at(-1)}, that ${all ? "are there" : "today's tests no longer hold"} (${kinds})`);
console.log(failures === 0 ? "older programs: ok" : `${failures} failures`);
process.exit(failures === 0 ? 0 : 1);
