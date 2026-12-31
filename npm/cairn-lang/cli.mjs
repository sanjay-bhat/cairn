#!/usr/bin/env node
// `cairn` from npm (decisions 0049 and 0086): the Cairn compiler as WebAssembly, and this
// file, which reads the project's files, hands their text to the compiler and writes what it
// gives back. The compiler has no file access of its own; this file is the part with the
// rights of whoever runs it, and it reads nothing outside the project it is pointed at.
// `run` builds into a folder of its own and runs the program with Node, under the same
// grants the native `cairn run` gives.

import { spawn, spawnSync } from "node:child_process";
import { existsSync, lstatSync, mkdirSync, mkdtempSync, rmdirSync, openSync, closeSync, readdirSync, readFileSync, realpathSync, rmSync, statSync, writeFileSync } from "node:fs";
import { constants, tmpdir } from "node:os";
import { basename, dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { loadCompiler } from "./compiler.mjs";
import { databaseAlone, databaseOf, installed, lockOf, manifests, packageFolders, projectAbove, projectWhole, readManifest, realPath, reallyWithin, walk, within } from "./project.mjs";
import { address, answer, contents, folderOf, older, packed, published, tidy, untake } from "./registry.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const RELEASES = "https://github.com/sanjay-bhat/cairn/releases";
const out = (s) => process.stdout.write(s);
const err = (s) => process.stderr.write(typed(s));
// Whether whoever read what this command prints has gone, as `| head` does. What is left of
// the work is finished and tidied up, with nobody to tell.
let gone = false;
for (const stream of [process.stdout, process.stderr])
  stream.on("error", (e) => {
    if (e.code !== "EPIPE" && e.code !== "EOF") throw e;
    gone = true;
  });
// A command to type is said as the pages say it. npm's package called `cairn` is another
// project's, and `npx cairn` fetches it in a folder that hasn't this one; `npx --no-install`
// never fetches, and finds this one installed here or globally. Only where a line tells
// someone what to run: a sentence about `cairn build` keeps its name for it.
const TO_TYPE = /^\s*(?:help|fix|usage):|\b[Rr]un:? `cairn |\(`cairn |: `cairn (?:add|update|fetch)\b|[Uu]sage: cairn |^ {7}cairn db /;
const typed = (s) =>
  s.replace(/^.*$/gm, (line) => (TO_TYPE.test(line) ? line.replace(/(`|[Uu]sage: |^ {7})cairn (?=check|build|run|fmt|types|new|tools|audit|test|eval|db|add|update|remove|fetch|publish|--help)/g, "$1npx --no-install cairn ") : line));
// A path as the native command reports it: from where it was run, with `/`.
// The folder it was run in may have two names, by a link or by Windows' short ones
// (`RUNNER~1`), and a package's path is always the real one.
const shown = (p) => {
  const [as, real] = [process.cwd(), realPath(process.cwd())].map((here) => relative(here, p).split("\\").join("/"));
  return (real.length < as.length ? real : as) || ".";
};

// Whether a link is where `command` would write a file of its own, and says so if one is.
const isLink = (path, command, named = path) => {
  if (!lstatSync(path, { throwIfNoEntry: false })?.isSymbolicLink()) return false;
  err(`error: ${named} is a link, and \`${command}\` writes only a file of its own: take the link away\n`);
  return true;
};

let compiler;
const compile = async () => (compiler ??= await loadCompiler(readFileSync(join(here, "compiler.wasm"))));

// With no path, `run` and `build` take the project this folder is in, as the native command does.
const projectHere = () => (projectAbove(".") === null ? undefined : ".");

// The program a path names, as a request, decided as the native command decides it: a
// folder is the project there; a file is part of a project only when it is under that
// project's `src` or `tests`, and is otherwise a file on its own, whatever folder it is in.
// A file that isn't there is refused, never taken for the project around where it would
// be. `only` is the file named, when it is one of a project's: what `check` reports on.
async function program(target) {
  const isFile = target.endsWith(".crn") || (existsSync(target) && !statSync(target).isDirectory());
  if (!isFile && existsSync(target) && projectAbove(target) === null) {
    throw new Error(`there is no \`cairn.toml\` in or above ${target}: name a \`.crn\` file, or a project's folder`);
  }
  if (isFile && !existsSync(target)) throw new Error(`can't read ${target}: no such file`);
  const above = projectAbove(target);
  const member = above !== null && isFile && ["src", "tests"].some((d) => within(join(resolve(above), d), resolve(target)));
  const root = above !== null && (!isFile || member) ? above : null;
  if (root === null) {
    if (!existsSync(target)) throw new Error(`can't read ${target}: no such file`);
    // As it was written, as the native command names it.
    return { request: { file: { path: target, name: basename(target), text: readFileSync(target, "utf8") } }, root: null, only: null };
  }
  return { request: { project: await projectWhole(root, shown, await compile()) }, root, only: member ? shown(resolve(target)) : null };
}

// A command's arguments, read as the native command reads them: every path, each option
// it has (those in `valued` with what follows them), and an error for one it doesn't.
function read(command, args, { flags = [], valued = [], inlines = false } = {}) {
  const paths = [];
  const given = [];
  for (let i = 0; i < args.length; i++) {
    const a = args[i];
    const [name, inline] = inlines && a.startsWith("--") && a.includes("=") ? a.split(/=(.*)/s) : [a, undefined];
    if (valued.includes(name)) {
      const value = inline ?? args[++i] ?? (name === "--secret" || name === "--model" ? "" : undefined);
      if (value === undefined) throw new Usage(`error: \`${name}\` needs a value\n`);
      given.push([name, value]);
    } else if (flags.includes(a)) given.push([a, true]);
    else if (a.startsWith("-") && a !== "-") throw new Usage(`error: unknown option \`${a}\`${command === "check" || command === "build" ? ` (the npm command has fewer than the native one: ${RELEASES})` : ""}\n`);
    else paths.push(a);
  }
  return { paths, given };
}
class Usage extends Error {}

// `build` and `run` take a `.crn` file or a project's folder, as the native command does.
function mustBeCairn(target) {
  if (existsSync(target) && statSync(target).isDirectory()) return;
  if (!target.endsWith(".crn")) throw new Usage(`error: Cairn source files end in \`.crn\`, and \`${target}\` doesn't\n`);
}

// `--format`'s value: whether it is JSON.
function format(value) {
  if (value !== "json" && value !== "text") throw new Usage(`error: \`--format\` takes \`text\` or \`json\`, not \`${value ?? ""}\`\n`);
  return value === "json";
}

// Why a file can't be read, as Rust says it, so a report reads as the native command's.
function asRust(e) {
  const why =
    process.platform === "win32"
      ? { ENOENT: "The system cannot find the file specified. (os error 2)", EACCES: "Access is denied. (os error 5)", EISDIR: "Access is denied. (os error 5)", EPERM: "Access is denied. (os error 5)" }
      : { ENOENT: "No such file or directory (os error 2)", EACCES: "Permission denied (os error 13)", EISDIR: "Is a directory (os error 21)" };
  return why[e.code] ?? e.message;
}

// The files `fmt` was given, by the native command's rules: formatting rewrites what it
// finds, so a link found on the way isn't followed, and in a project a folder with a
// manifest of its own is left to that one.
function toFormat(paths, inProject) {
  const files = [];
  const unreadable = [];
  const walk = (dir) => {
    for (const name of readdirSync(dir).sort()) {
      if (name.startsWith(".") || name === "target") continue;
      const path = /[\\/]$/.test(dir) ? dir + name : `${dir}${sep}${name}`;
      const info = lstatSync(path);
      if (info.isDirectory()) {
        if (!inProject || !existsSync(join(path, "cairn.toml"))) walk(path);
      } else if (info.isFile() && name.endsWith(".crn")) files.push(path);
    }
  };
  for (const p of paths) {
    if (existsSync(p) && statSync(p).isDirectory()) walk(p);
    else if (p.endsWith(".crn")) files.push(p);
    else unreadable.push(existsSync(p) ? `error: ${p} isn't a Cairn file (.crn), so it was left alone` : `error: can't read ${p}: no such file or folder`);
  }
  return { files, unreadable };
}

// The most files one `cairn test` collects, as the native command counts them.
const MAX_TEST_FILES = 5000;

// Every `.crn` file named, or under a folder named, in the native command's order and with
// its paths: a folder's files are the folder as written, a `/`, and the rest.
function collect(paths) {
  const files = [];
  const walkAll = (dir, top) => {
    for (const name of readdirSync(dir).sort()) {
      if (name.startsWith(".")) continue;
      // As Rust's `Path::join` writes it: the platform's separator, unless the folder ends in one.
      const path = /[\\/]$/.test(dir) ? dir + name : `${dir}${sep}${name}`;
      const linked = lstatSync(path).isSymbolicLink();
      const info = existsSync(path) ? statSync(path) : null;
      if (info?.isDirectory()) {
        // A link to a folder isn't followed; a link to a file is taken only if the file is
        // under the folder that was named.
        if (!linked && name !== "target" && name !== "node_modules") walkAll(path, top);
      } else if (name.endsWith(".crn")) {
        let stays = !linked;
        if (linked) {
          try {
            const real = realpathSync(path);
            stays = (real === top || within(top, real)) && real.endsWith(".crn");
          } catch {}
        }
        if (stays) files.push(path);
      }
      if (files.length > MAX_TEST_FILES) throw new Error(`more than ${MAX_TEST_FILES} Cairn files here; name a smaller folder`);
    }
  };
  for (const p of paths) {
    if (existsSync(p) && statSync(p).isDirectory()) {
      try {
        walkAll(p, realpathSync(p));
      } catch (e) {
        throw new Error(`can't read ${p}: ${e.message}`);
      }
    } else files.push(p);
  }
  return files;
}

// A Node run's end as Rust's `ExitStatus` says it.
function status(code, signal) {
  return code !== null ? `exit status: ${code}` : `signal: ${constants.signals[signal] ?? 0} (${signal})`;
}

// Runs a module of tests under its runner, as the native command does: in a folder of its
// own, with standard input held open (the runner stops when it closes) and standard error
// kept in a file, and stopped when it has run `limit` seconds. What it says of a recording
// (`tells`) goes to this command's standard error.
async function runTests(reply, limit) {
  const dir = mkdtempSync(join(tmpdir(), "cairn-test-"));
  try {
    writeFileSync(join(dir, "p.wasm"), reply.wasm);
    writeFileSync(join(dir, "p.mjs"), reply.loader);
    writeFileSync(join(dir, "run.mjs"), reply.runner);
    const errFile = openSync(join(dir, "stderr.txt"), "w");
    const child = spawn(process.execPath, [join(dir, "run.mjs")], { stdio: ["pipe", reply.tells ? 2 : "ignore", errFile] });
    closeSync(errFile);
    let timedOut = false;
    const timer = limit ? setTimeout(() => { timedOut = true; child.kill("SIGKILL"); }, limit * 1000) : null;
    const [code, signal] = await new Promise((done, fail) => {
      child.on("error", fail);
      child.on("exit", (c, s) => done([c, s]));
    });
    if (timer) clearTimeout(timer);
    const read = (name) => (existsSync(join(dir, name)) ? readFileSync(join(dir, name), "utf8") : "");
    return { results: read("results.txt"), stderr: read("stderr.txt"), status: status(code, signal), timedOut };
  } finally {
    rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 20 });
  }
}

// `pins`: the command needs the project's npm modules, so what npm installed is held to
// `cairn.toml`'s pins first, as the native `check` and `run` do.
async function ask(command, target, pins = false, extra = {}, offered = false) {
  const { request, root, only } = await program(target);
  if (root) {
    const paths = request.project.files.map((f) => f.path);
    const src = paths.some((p) => within(join(resolve(root), "src"), resolve(p)));
    if (command === "build" && !src) throw new Error("this project has no `.crn` files under `src/`");
    if (paths.length === 0) throw new Error("this project has no `.crn` files under `src/` or `tests/`");
  }
  const c = await compile();
  // What a package offers is the project without its own program (decision 0148).
  if (offered) request.project.offered = true;
  if (pins && root) Object.assign(request.project, await installed(root, request.project.manifest, c, shown));
  return { reply: await c.request({ command, pins, ...extra, ...request, ...(only && command === "check" ? { only: [only] } : {}) }), root };
}

// Whether the person at the terminal says yes. With nobody there it is no.
async function agreed(nobody) {
  if (!process.stdin.isTTY) {
    err(nobody);
    return false;
  }
  const { createInterface } = await import("node:readline/promises");
  const asking = createInterface({ input: process.stdin, output: process.stderr });
  const closed = new Promise((done) => asking.once("close", () => done("")));
  const said = await Promise.race([asking.question("Go on? [y/N] "), closed]);
  asking.close();
  return ["y", "yes"].includes(said.trim().toLowerCase());
}

// `--steps 1000`: how many steps a run may take (decision 0093), as the native command reads it.
function stepsOf(value) {
  const n = /^[0-9_]+$/.test(value) ? BigInt(value.replaceAll("_", "")) : -1n;
  if (n < 0n || n >= 2n ** 63n) throw new Usage("error: `--steps` needs how many the run may take, like `--steps 1000000`\n");
  return n;
}

// The files `cairn test` and `cairn eval` read for these paths, and their projects: each file's
// project, if it is under one's `src` or `tests`, and the path the project knows it by; the
// projects' files, read once each.
async function testFiles(paths) {
  const cwd = realpathSync(process.cwd());
  const real = (p) => relative(cwd, p).split("\\").join("/");
  if (paths.length === 0) {
    // Inside a project, the whole project; elsewhere, this folder.
    const root = projectAbove(".");
    paths.push(root ? real(realpathSync(root)) || "." : ".");
  }
  const { mine: named, left } = await ownTests(paths, collect(paths));
  const roots = [];
  const projects = [];
  const files = [];
  for (const f of named) {
    let root = null;
    let realFile = null;
    try {
      realFile = realpathSync(f);
      const above = projectAbove(f);
      root = above && realpathSync(above);
    } catch {}
    const inside = root && ["src", "tests"].some((top) => within(join(root, top), realFile));
    if (!inside) {
      try {
        files.push({ path: f, text: readFileSync(f, "utf8") });
      } catch (e) {
        files.push({ path: f, error: asRust(e) });
      }
      continue;
    }
    let n = roots.indexOf(root);
    if (n < 0) {
      n = roots.push(root) - 1;
      try {
        projects.push(await projectWhole(root, real, await compile()));
      } catch (e) {
        projects.push({ error: e.message });
      }
    }
    files.push({ path: f, project: n, member: real(realFile) });
  }
  return { files, projects, left: left.map(real) };
}

// The files whose tests run where `paths` were named, and the packages whose don't. A package's
// tests are its own (decision 0146): they run with what its own `cairn.toml` grants a test, which
// whoever uses it never agreed to, so they run only where its folder is named.
async function ownTests(paths, files) {
  const real = (p) => {
    try {
      return realpathSync(p);
    } catch {
      return null;
    }
  };
  const holds = (folder, p) => p === folder || within(folder, p);
  const named = paths.map(real).filter((p) => p !== null);
  const roots = new Set();
  for (const p of [...named, ...files.map(real)]) {
    const above = p && projectAbove(p);
    if (above) roots.add(realpathSync(above));
  }
  const packages = new Set();
  for (const root of roots) {
    const { folders, known } = await packageFolders(root, await compile());
    for (const f of folders) packages.add(f);
    // Any other project may be a package of one that can't be read.
    if (!known) for (const r of roots) if (r !== root) packages.add(r);
  }
  const left = new Set();
  const mine = files.filter((f) => {
    const at = real(f);
    if (at === null) return true;
    const of = [...packages].sort().find((p) => holds(p, at) && !named.some((n) => holds(p, n) && holds(n, at)));
    if (of !== undefined) left.add(of);
    return of === undefined;
  });
  return { mine, left: [...left] };
}

// `cairn add`, `update`, `remove` and `fetch` (decision 0147). Which versions, and what is said
// of them, is the compiler's: it is asked again with everything known so far until it has no
// more to ask of npm's registry, as the native command does.
async function packages(does, args) {
  const c = await compile();
  const right = await c.request({ command: "packages", does, args });
  if (!right.ok) {
    err(right.stderr);
    return right.usage ? 2 : 1;
  }
  const above = projectAbove(".");
  if (above === null) {
    err(right.said.none);
    return 1;
  }
  const root = realpathSync(above);
  // As the native command has it, which `SOURCE_DATE_EPOCH` tells the time too.
  const set = /^\d+$/.test(process.env.SOURCE_DATE_EPOCH ?? "") ? Number(process.env.SOURCE_DATE_EPOCH) : null;
  const project = { ...(await manifests(root, shown, c)), lock: lockOf(root), registry: {}, packages: [], now: set ?? Math.floor(Date.now() / 1000) };
  const read = ({ name, version }, got) => {
    const at = folderOf(root, name, version);
    project.packages = project.packages.filter((p) => p.name !== name || p.version !== version);
    project.packages.push({ name, version, got, ...(at && contents(at)) });
  };
  // What the lock lists, whatever the program names of it.
  for (const line of project.lock?.split("\n") ?? []) {
    const of = line.match(/^"?((?:@[a-z0-9._-]+\/)?[a-z0-9._-]+)"? = \{ version = "(\d+\.\d+\.\d+)"/);
    if (of) read({ name: of[1], version: of[2] }, false);
  }
  // What was got and is in no lock when it ends without a change goes again.
  const had = new Set(project.packages.map((p) => `${p.name}@${p.version}`));
  const got = [];
  const inVain = () => untake(root, got.filter((one) => !had.has(one)).map((one) => `.cairn/packages/${one}`));
  for (;;) {
    const reply = await c.request({ command: "packages", does, args, project });
    if (!reply.ok) {
      inVain();
      err(reply.stderr);
      return 1;
    }
    const { ask, done } = reply.said;
    if (ask) {
      got.push(...ask.get.map((one) => `${one.name}@${one.version}`));
      try {
        Object.assign(project.registry, await answer(root, ask));
      } catch (e) {
        inVain();
        throw e;
      }
      for (const one of ask.get) read(one, true);
      continue;
    }
    for (const [name, text] of [["cairn.lock", done.lock], ["cairn.toml", done.manifest]]) {
      if (text === null) continue;
      if (isLink(join(root, name), `cairn ${does}`, name)) return 1;
      writeFileSync(join(root, name), text);
    }
    if (project.lock !== null || project.packages.length > 0) tidy(root, done.keep);
    out(typed(done.said));
    return 0;
  }
}

// `cairn publish` (decision 0148): the package is checked as others will see it, tested, compared
// with its last version and packed, and then npm publishes it. What has to be so and what is said
// is `publishing.rs`'s.
async function publish(args) {
  const c = await compile();
  const asked = await c.request({ command: "publish", args });
  if (!asked.ok) {
    err(asked.stderr);
    return asked.usage ? 2 : 1;
  }
  const above = projectAbove(".");
  if (above === null) {
    err(asked.none);
    return 1;
  }
  const root = realpathSync(above);
  const whole = await projectWhole(root, shown, c);
  const files = walk(join(root, "src")).map(({ path }) => [relative(root, path).split("\\").join("/"), readFileSync(path, "utf8")]);
  const top = readdirSync(root, { withFileTypes: true }).filter((e) => e.isFile()).map((e) => e.name);
  const project = { manifest: whole.manifest, shown: whole.shown, sources: files, top };
  // Each step's answer, or what is in the way, which ends it.
  const step = async (name, more) => {
    const reply = await c.request({ command: "publish", step: name, project, args, ...more });
    if (!reply.ok) throw new Told(reply.stderr);
    return reply.said;
  };
  const made = mkdtempSync(join(tmpdir(), "cairn-publish-"));
  try {
    const name = await step("ready");
    const seen = await c.request({ command: "check", project: { ...whole, asUsed: true } });
    if (!seen.ok) throw new Told(seen.stderr);
    if (files.every(([path]) => path === "src/main.crn")) throw new Error(asked.nothing);
    const { ran, tests } = await testsOf(root);
    await step("tested", { passes: ran.success === true, tests, root, stderr: ran.success ? "" : (ran.stderr ?? "") });
    const there = await published(root, name);
    const one = await step("before", { there });
    const said = await step("compared", { there, ...(one && { version: one.version, older: await older(root, one) }) });
    const { reply } = await ask("build", root, false, {}, true);
    if (!reply.ok) throw new Told(reply.stderr);
    const base = join(made, reply.name);
    writeFileSync(`${base}.wasm`, reply.wasm);
    writeFileSync(`${base}.mjs`, reply.loader);
    writeFileSync(`${base}.d.mts`, reply.types);
    const archive = packed(root, await step("pack", { built: reply.offers ? base : null }));
    const words = await step("words", { packed: archive, there, tests, left: reply.left, registry: address() });
    if (asked.dry) {
      out(typed(said + words.packed + words.dry));
      return 0;
    }
    err(said + words.packed + words.question);
    if (!asked.yes && !(await agreed(asked.nobody))) throw new Error(asked.not);
    // On Windows npm is a script, which only a shell starts, and a shell takes one line. No
    // word has anything in it that a shell reads: `asked` and `address` refuse it. That shell
    // looks for a command in the folder it is in first, which is the project's, unless told not to.
    const how = { cwd: root, stdio: "inherit", env: { ...process.env, NoDefaultCurrentDirectoryInExePath: "1" } };
    const npm = process.platform === "win32" ? spawnSync(["npm", ...words.npm].join(" "), { ...how, shell: true }) : spawnSync("npm", words.npm, how);
    if (npm.error) throw new Told(words.noNpm.replace("WHY", npm.error.message));
    if (npm.status !== 0) throw new Error(words.refused);
    out(typed(words.done));
    return 0;
  } catch (e) {
    if (!(e instanceof Told)) throw e;
    err(e.message);
    return 1;
  } finally {
    rmSync(made, { recursive: true, force: true });
  }
}

// Something that is said as it is, with no `error:` before it.
class Told extends Error {}

// What `cairn test` says of the project in `root`.
async function testsOf(root) {
  const { files, projects } = await testFiles([root]);
  const c = await compile();
  const request = { files, projects, grants: [], record: [], asked: [], json: true, docTests: true, timeout: null };
  let ran = await c.test(request);
  while (ran.ok && ran.pending) ran = await c.test({ ...request, ran: await runTests(ran, null) });
  return { ran, tests: ran.ok ? JSON.parse(ran.stdout) : {} };
}

const USAGE = `cairn, from npm: the Cairn compiler as WebAssembly

Start each of these with \`npx --no-install\`: \`npx cairn\` alone could fetch another project's package.

cairn check [--format text|json] [file.crn or project folder]...
cairn build [--steps] [file.crn or project folder]
cairn run [--grant <capability>]... [--secret <NAME>=<host>]... [--model "<name>=<who>/<model> key <NAME>"]... [--module <name>=<file.mjs>]... [--listen <address:port>|stdio] [--steps <n>] [file.crn or project folder] [-- <what the program is handed>...]
cairn db migrate [--apply] [--format text|json] [project folder]
cairn db backup [--to file or folder] [--format text|json] [project folder]
cairn db plans [--format text|json] [project folder]
cairn fmt [--check] <file.crn or folder>...
cairn types [--check] <file.crn>
cairn new <starter> <folder>
cairn tools <server> <tools.json or -> [-o <file.crn or ->]
cairn audit [--wait <days>] [project folder]
cairn add <package>[@<version>]... [--allow <capability or JavaScript file>]... [--wait <days>]
cairn update [<package>[@<version>]]... [--allow <capability or JavaScript file>]... [--wait <days>]
cairn remove <package>...
cairn fetch
cairn publish [--dry-run] [--yes] [-- <options for npm publish>]
cairn test [--format text|json] [--timeout <seconds>] [--no-doc-tests] [--grant <capability>]... [--record[=all]] [--model "<name>=<who>/<model> key <NAME>"]... [file.crn or folder]...
cairn eval [--live[=all]] [--most <dollars>] [--yes] [--format text|json] [--timeout <seconds>] [--grant <capability>]... [--no-grants] [--model "<name>=<who>/<model> key <NAME>"]... [file.crn or folder]...

\`cairn lsp\`, \`cairn mcp\` and \`--release\` are the native command's: ${RELEASES}
`;

// What `cairn test`'s options mean, as `test_help.txt` has them.
const TEST_HELP = `  --timeout <seconds>      Stop a file's tests after that long
  --no-doc-tests           Leave out the examples in doc comments
  --grant <capability>     Let the tests use it, as \`cairn run --grant\` does
  --record                 Ask the real model what the recordings of \`[Replay]\` tests lack, and
                           keep its answers. It costs money, and only this asks a model
  --record=all             Ask everything again. Lines written by hand stay as they are
  --model "<name>=<who>/<model> key <NAME>"
                           A model to record, as \`cairn run --model\` names one
`;

// What those of `cairn add` and `cairn update` mean, as `add_help.txt` has them.
const ADD_HELP = `  --allow <capability>     Let the package use it, by its line in \`cairn.toml\`. Name what for:
                           \`--allow "Net(api.example.com)"\`. \`Net\` alone is every server
  --allow <file.mjs>       Let its JavaScript in, which Cairn can hold to nothing
  --wait <days>            Take a version when it has been out that long: 7, if you don't say.
                           Most that turn out to be poisoned are found by then
  <package>@<version>      Take that very one, however new it is

A package can do nothing but what its line allows. What it asks for is said before any of it
runs, and \`cairn audit\`, from npm, says which of them have a known flaw.
`;

// What `cairn eval`'s mean, as `eval_help.txt` has them.
const EVAL_HELP = `  --live                   Ask the real models what the recordings lack, and keep their answers.
                           It costs money, so it says how much at the most, and asks first
  --live=all               Ask everything again, and say what changed
  --most <dollars>         Stop before that has been spent. It needs a \`price\` for each model
  --yes                    Don't ask before asking the models
  --grant <capability>     Let the evals use it, as \`cairn run --grant\` does
  --no-grants              Leave out what \`cairn.toml\` grants them: for code you haven't read
  --model "<name>=<who>/<model> key <NAME>"
                           A model to ask, as \`cairn run --model\` names one
  --timeout <seconds>      Stop a file's evals after that long
`;

// What `cairn run`'s options mean, in the native command's words (`run_help.txt`, which
// scripts/test-npm.mjs holds this to).
const RUN_HELP = `  --grant <capability>     Let the program use it: \`Serve\`, \`Net\` (any public host),
                           \`Net(api.example.com)\` or \`Net(127.0.0.1:8080)\` (that one only),
                           \`Env(PORT)\` (that setting), \`Llm\` (every model this run names),
                           \`Llm(fast)\` (that one). Several with commas, or given again
  --secret <NAME>=<host>   Give it the environment variable NAME as a secret: the program can
                           send it to that host, such as \`api.example.com\` or \`127.0.0.1:8080\`,
                           and can't read it. It goes in \`Authorization\`, or in a header you
                           name: \`--secret "NAME=api.example.com in x-api-key"\`
                           In place of a host, \`crypto:hmac\`, \`crypto:seal\` or \`crypto:sign\`
                           lets it use the secret as a key for that, and send it nowhere
  --model "<name>=<who>/<model> key <NAME>"
                           A model the program may ask, by the name it asks it by, and the
                           environment variable that holds its key, which the program never
                           sees: \`--model "fast=anthropic/claude-haiku-5-5 key ANTHROPIC_API_KEY"\`.
                           After those, \`calls 100\` and \`tokens 500000\` are the most the run may
                           spend on it (50 and 200000 unless you say), and \`url\` is another
                           address: \`"home=openai/llama3.2 url http://localhost:11434/v1"\`.
                           \`every day\` gives a server that budget anew each day, at midnight, UTC.
                           \`price in=1.00,out=5.00\` is what a million tokens cost, in dollars,
                           for \`--trace\` to say what the run did
  --module <name>=<file>   The JavaScript module the program binds by that name
  --listen <address:port>  Where a program that serves listens. \`--listen stdio\` is for an agent
                           that starts the program for its tools (\`Mcp.Answer\`): messages
                           come over its input and output
  --steps <n>              Stop it after that many steps
  --trace <file>           Add a line to that file for each call of a model, a tool, the
                           database, an address or a file, as it ends: how long it took, how
                           it ended, and a model's tokens and cost. Nothing that was asked,
                           answered or saved is in it
  -- <words>...            What the program is handed, its \`args\`: everything after \`--\`

In a project, \`[run]\`, \`[run.secrets]\` and \`[llm.<name>]\` in \`cairn.toml\` say the same for
every run.
`;

/**
 * What of the project's code calls each of these packages, a flaw being known in it (decision
 * 0151): `runs`, whether that is `yes`, only its `tests` or `no`, and `said`, for a person. It
 * never says that a flaw can't be reached: which of a package's functions has it is in no
 * advisory a program can read, and JavaScript that is loaded has run whatever it does at the
 * top of its files. `own` is the project's own JavaScript, by its name in `[modules]`: what
 * that imports isn't followed, so where it is called, a package may be.
 */
async function callsTo(root, flawed, c, own) {
  const found = new Map();
  if (flawed.length === 0) return found;
  const keys = (locked) => [...new Set(flawed.filter((p) => Boolean(p.locked) === locked).flatMap((p) => (locked ? [p.name] : p.keys)))];
  const [modules, packages] = [[...new Set([...keys(false), ...own.map(([key]) => key)])], keys(true)];
  let reply;
  try {
    reply = await c.request({ command: "calls", project: await projectWhole(root, shown, c), modules, packages });
  } catch (e) {
    reply = { ok: false, stderr: e.message };
  }
  for (const p of flawed) {
    if (!reply.ok) {
      const why = String(reply.stderr).split("\n")[0].replace(/^error: /, "");
      found.set(p, { runs: undefined, said: `whether your code calls it can't be said: ${why}` });
      continue;
    }
    const calls = (key) => (p.locked ? reply.packages : reply.modules)[(p.locked ? packages : modules).indexOf(key)] ?? ["no", []];
    // Through whichever of its names it is called most.
    const through = (p.locked ? [p.name] : p.keys).map((key) => ({ key, calls: calls(key) }));
    const runs = ["yes", "tests"].find((r) => through.some((t) => t.calls[0] === r)) ?? "no";
    const most = through.filter((t) => t.calls[0] === runs && t.calls[1].length > 0);
    const by = most.flatMap((t) => t.calls[1]);
    const key = (most[0] ?? through[0]).key;
    const glue = p.locked || runs === "yes" ? undefined : own.find(([k]) => calls(k)[0] === "yes") ?? (runs === "no" ? own.find(([k]) => calls(k)[0] === "tests") : undefined);
    if (glue !== undefined) {
      found.set(p, { runs: undefined, said: `whether your code calls it can't be said: your code calls \`${glue[1]}\`, and what that imports isn't followed` });
      continue;
    }
    const named = by.slice(0, 3).map(([name, path, line]) => (name === "the program" ? `${path}:${line}` : `${/^(test|eval) /.test(name) ? name : `\`${name}\``} (${path}:${line})`));
    const list = `${named.join(", ")}${by.length > 3 ? ` and ${by.length - 3} more` : ""}`;
    // What only another package needs is called through that one, or not at all.
    const [it, comma] = p.locked || p.pinned ? ["it", ""] : [`\`${key}\`, which needs it`, ","];
    const said = runs === "yes" ? `your code calls ${it}${comma} from ${list}`
      : runs === "tests" ? `only your tests call ${it}: ${list}`
        : by.length > 0 ? `nothing that runs calls ${it}: ${list} would, and nothing calls that`
          : `nothing in your code calls ${it}`;
    found.set(p, { runs, said: `${said}${runs === "yes" || p.locked ? "" : ". A run may load it all the same, and what is at the top of its files runs then"}` });
  }
  return found;
}

const commands = {
  async check(args) {
    const { paths: named, given } = read("check", args, { valued: ["--format"] });
    // A folder that is no project's, or no path in one: the files in it, each a program of
    // its own, as `cairn test` takes them.
    const inFolder = (p) => (existsSync(p) && statSync(p).isDirectory() && !projectAbove(p) ? collect([p]) : [p]);
    const paths = [...new Set(named.length === 0 && projectHere() ? [] : (named.length === 0 ? ["."] : named).flatMap(inFolder))];
    const json = format(given.map(([, value]) => value).at(-1) ?? "text");
    const checked = (reply) => {
      if (json && reply.report !== undefined) out(reply.report);
      else err(reply.stderr);
      return reply.ok ? 0 : 1;
    };
    if (paths.length === 0 && !(named.length === 0 && projectHere())) throw new Usage("error: there are no `.crn` files to check here: name one, or a folder\n");
    if (paths.length <= 1) {
      const { reply } = await ask("check", paths[0] ?? ".", true);
      return checked(reply);
    }
    // Several files: those of one project checked with the rest of it in view and reported
    // on, or files that are no project's, each on its own. Both at once, or two projects,
    // aren't read together yet.
    const files = [];
    const members = [];
    let root = null;
    for (const path of paths) {
      const named = await program(path);
      if (named.root === null) files.push(named.request.file);
      else if (named.only !== null && (root === null || resolve(root) === resolve(named.root))) {
        root = named.root;
        members.push(named.only);
      } else {
        err("error: name files of one project, or files that are no project's, to check together\n");
        return 1;
      }
    }
    if (root !== null && files.length > 0) {
      err("error: name files of one project, or files that are no project's, to check together\n");
      return 1;
    }
    const c = await compile();
    let reply;
    if (root !== null) {
      const request = { project: await projectWhole(root, shown, c) };
      Object.assign(request.project, await installed(root, request.project.manifest, c, shown));
      reply = await c.request({ command: "check", pins: true, ...request, only: members });
    } else reply = await c.request({ command: "check", files });
    return checked(reply);
  },

  async build(args) {
    if (args.includes("--release")) {
      err(`error: \`--release\` optimises with wasm-opt, which this package doesn't carry: use the native cairn (${RELEASES})\n`);
      return 2;
    }
    const { paths, given: built } = read("build", args, { flags: ["--steps"] });
    if (paths.length > 1) {
      err(`error: \`cairn build\` builds one \`.crn\` file, not \`${paths[1]}\` too\n`);
      return 2;
    }
    const target = paths[0] ?? projectHere();
    if (!target) return usage();
    mustBeCairn(target);
    const { reply, root } = await ask("build", target, false, built.length > 0 ? { steps: true } : {});
    if (!reply.ok) {
      err(reply.stderr);
      return 1;
    }
    err(reply.stderr);
    // A project's module goes in its folder, under the package's name; a file's beside it.
    const base = root ? join(root, reply.name) : join(dirname(resolve(target)), basename(target, ".crn"));
    // A copied project brings its links with it, and one named as a file made of it could lead
    // anywhere (Phase 7's audit, 7-7).
    for (const end of ["wasm", "mjs", "d.mts"]) {
      if (isLink(`${base}.${end}`, "cairn build", shown(`${base}.${end}`))) return 1;
    }
    // Nor over a file that no build wrote, as the native command doesn't. A small module that
    // `wasm-opt` has been over may not say `cairn` anywhere: its loader beside it does.
    const loader = existsSync(`${base}.mjs`) && statSync(`${base}.mjs`).size > 0;
    for (const [end, mark] of [["mjs", "// Loader written by `cairn build`"], ...(loader ? [] : [["wasm", "cairn"]]), ["d.mts", "// Written by `cairn` from "]]) {
      const there = existsSync(`${base}.${end}`) ? readFileSync(`${base}.${end}`) : "";
      if (there.length > 0 && !there.includes(mark)) {
        err(`error: ${shown(`${base}.${end}`)} is there already, and \`cairn build\` didn't write it: move it out of the way, or give the program another name\n`);
        return 1;
      }
    }
    writeFileSync(`${base}.wasm`, reply.wasm);
    writeFileSync(`${base}.mjs`, reply.loader);
    writeFileSync(`${base}.d.mts`, reply.types);
    const next = reply.runs
      ? `Run it with \`node ${shown(`${base}.mjs`)}${reply.arguments}\`.`
      : reply.forImport;
    err(`Built ${shown(`${base}.wasm`)} (${reply.wasm.length} bytes) and its loader ${shown(`${base}.mjs`)}. ${next}\n`);
    return 0;
  },

  async run(all) {
    // What follows `--` is the program's own (decision 0132).
    const cut = all.indexOf("--");
    const [args, own] = cut < 0 ? [all, []] : [all.slice(0, cut), all.slice(cut + 1)];
    if (args.at(-1) === "--steps") stepsOf("");
    if (args.some((a, i) => /^--trace=(?:-|$)/.test(a) || (a === "--trace" && /^(?:-|$)/.test(args[i + 1] ?? "")))) throw new Usage("error: `--trace` needs a file to write, like `--trace calls.jsonl`\n");
    const { paths, given } = read("run", args, { valued: ["--grant", "--secret", "--model", "--module", "--listen", "--steps", "--trace"], inlines: true });
    if (paths.length > 1) {
      err(`error: \`cairn run\` takes one \`.crn\` file, not \`${paths[1]}\` too\nhelp: what the program is handed follows \`--\`: \`cairn run ${paths[0]} -- ${paths[1]}\`\n`);
      return 2;
    }
    for (const [, value] of given.filter(([f]) => f === "--module")) {
      if (!/^[^=]+=./s.test(value)) throw new Usage("error: `--module` names a module and its file, like `--module shapes=./shapes.mjs`\n");
    }
    const steps = given.filter(([f]) => f === "--steps").map(([, v]) => stepsOf(v)).at(-1);
    const flags = given.filter(([f]) => f !== "--steps").flat();
    if (steps !== undefined) flags.push("--steps", String(steps));
    const target = paths[0] ?? projectHere();
    if (!target) return usage();
    mustBeCairn(target);
    const valuesOf = (flag) => given.filter(([f]) => f === flag).map(([, v]) => v);
    const { reply, root } = await ask("build", target, true, { ...(steps === undefined ? {} : { steps: true }), grants: valuesOf("--grant"), named: valuesOf("--secret"), asked: valuesOf("--model") });
    if (!reply.ok) {
      err(reply.stderr);
      return reply.usage ? 2 : 1;
    }
    err(reply.stderr);
    if (!reply.runs) {
      err("error: this program has no top-level statements or `Main`, so there's nothing to run\n");
      return 1;
    }
    // What this run grants: `--grant`, and a project's manifest's list. What the program
    // uses and isn't granted, or binds and isn't handed, stops it here, as the native
    // command stops it, in its words.
    const granted = [];
    const handed = [];
    for (let i = 0; i < flags.length; i++) {
      const [flag, value] = flags[i].includes("=") && flags[i].startsWith("--") ? flags[i].split(/=(.*)/s) : [flags[i], flags[++i]];
      if (flag === "--grant") granted.push(...value.split(",").map((s) => s.trim()).filter(Boolean));
      if (flag === "--module") handed.push(value.split("=")[0]);
    }
    if (root) granted.push(...reply.run);
    // The project's secrets first, so one the command names is the one that counts. A
    // secret the host names is one the program may ask for (decision 0100).
    if (root) flags.unshift(...reply.secrets.flatMap((s) => ["--secret", s]), ...reply.models.flatMap((m) => ["--model", m]));
    // Its database's file, which stays inside its folder (decision 0113).
    if (root && reply.database) flags.unshift("--database", reply.database, "--project", resolve(root), ...(reply.seconds === null ? [] : ["--database-seconds", `${reply.seconds}`]));
    if (flags.includes("--secret")) granted.push("Env");
    const listed = (names) => {
      const q = names.map((n) => `\`${n}\``);
      return q.length === 1 ? q[0] : `${q.slice(0, -1).join(", ")} and ${q.at(-1)}`;
    };
    // A capability the project declared is covered by what it is a narrower one of, as the
    // module's `cairn.parents` says (decision 0093): `Tool` covers `Tracker.Search`.
    const parentOf = new Map((reply.parents ?? []).map((l) => l.split(" ")));
    const narrower = (whole, c, g = whole.split("(")[0]) => g === c || c.startsWith(`${g}.`);
    const covers = (g, c) => narrower(g, c) || (parentOf.has(c) && narrower(g, parentOf.get(c)));
    for (const name of reply.binds) {
      const given = root ? reply.modules.some(([n]) => n === name) : handed.includes(name);
      // A server's tools, which a code-mode runner hands over (decision 0093).
      if (!given && name.startsWith("tools:")) {
        const server = name.slice("tools:".length);
        err(`error: this program calls the tools of \`${server}\`, which this run wasn't handed\nhelp: a code-mode runner hands a server's tools over; to run the program here, list a stand-in under \`[modules]\` in \`cairn.toml\`, \`"${name}" = "./stand-ins/${server}.mjs"\`, which exports a function for each tool, named as its method is, taking the arguments and giving the answer, each as JSON text\n`);
        return 2;
      }
      if (!given) {
        // As the native command's (`manifest::hand_over`): Node's own are handed on by a file.
        const own = name.startsWith("node:") && `${name.slice("node:".length).replaceAll("/", "-")}.mjs`;
        const at = own ? `./${own}` : `./path/to/${name}.mjs`;
        const first = own ? `\`${name}\` is Node's own, and a file of yours hands it on: put \`export * from "${name}";\` in \`${own}\`, then ` : "";
        const how = root
          ? `${first}list it under \`[modules]\` in \`cairn.toml\`: \`"${name}" = "${at}"\``
          : `${first || "hand it over: "}\`cairn run --module ${name}=${at} ${target}\``;
        err(`error: this program binds the JavaScript module \`${name}\`, which this run wasn't given\nhelp: ${how}\n`);
        return 2;
      }
    }
    // The program runs from a folder of its own, so a module's path is made whole here: from
    // where the command was run, as the native command takes it. One the program doesn't
    // bind isn't handed over, nor any in a project, whose manifest lists its own.
    for (let i = flags.length - 2; i >= 0; i -= 2) {
      if (flags[i] !== "--module") continue;
      const [name, from] = flags[i + 1].split(/=(.*)/s);
      if (root || !reply.binds.includes(name)) flags.splice(i, 2);
      else if (!/^(file|node):/.test(from)) {
        const path = resolve(from);
        if (!existsSync(path)) {
          err(`error: can't read the module \`${name}\` at ${path}\n`);
          return 1;
        }
        flags[i + 1] = `${name}=${pathToFileURL(path).href}`;
      }
    }
    const one = (c) => granted.some((g) => covers(g, c));
    // `Fs` is reading and writing, and each may be granted a folder of its own.
    const missing = reply.uses.filter((c) => !(one(c) || ((c === "Fs" || parentOf.get(c) === "Fs") && one("Fs.Read") && one("Fs.Write"))));
    if (missing.length > 0) {
      const it = missing.length === 1 ? "it" : "them";
      // `Env` is granted by name only (decision 0100) and `Fs` by folder (0132), so what to
      // type says so.
      const named = missing.map((m) => (m === "Env" ? "Env(NAME)" : /^Fs(\.(Read|Write))?$/.test(m) ? `${m}(FOLDER)` : m));
      const list = named.some((m) => m.includes("(")) ? `"${named.join(",")}"` : named.join(",");
      let said = `error: this program uses ${listed(missing)}, which this run doesn't grant\nhelp: grant ${it} for this run: \`cairn run --grant ${list} ${target}\`\n`;
      if (root) {
        const all = [...reply.run, ...named].map((m) => `"${m}"`).join(", ");
        said += `help: or for every run, in the project's \`cairn.toml\`:\n      [run]\n      grant = [${all}]\n`;
      }
      const about = missing.map((m) => (parentOf.get(m) ?? m).split(".")[0]);
      for (const [of, text] of reply.enough) if (of.some((c) => about.includes(c))) said += text;
      if (missing.includes("Env")) said += "help: NAME is a setting the program reads. A secret is listed instead, with where it may go: `--secret STRIPE_KEY=api.stripe.com`, or in `cairn.toml`:\n      [run.secrets]\n      STRIPE_KEY = \"api.stripe.com\"\n";
      if (missing.some((m) => /^Fs(\.|$)/.test(m))) said += "help: FOLDER is where the files are, from the project's folder or, for a program that is one file, from this one. `Fs.Read(./data)` lets the program read what is in it, and `Fs(./data)` change it too\n";
      if (missing.includes("Llm")) said += "help: `Llm` is every model this run names, and `Llm(fast)` only that one\n";
      if (missing.includes("Agent")) said += "help: `Agent` lets a model pick which of the program's tools run. What each of them may use is granted by name, as it is for the rest of the program\n";
      if (missing.includes("EveryOwner")) said += "help: `EveryOwner` lets the program reach rows of a table with an owner without saying whose. `cairn why EveryOwner` lists where it does\n";
      if (missing.includes("Reveal")) said += "help: `Reveal` lets the program read every key this run gives it, and print or send what it read. To send a key it needs no `Reveal`: `auth: Auth.Bearer(key)`\n";
      err(said);
      return 2;
    }
    // A project's modules: a file of the project, or a pinned npm package, imported by its
    // name from under the project's `node_modules`, as npm installed it.
    let npm = false;
    if (root) {
      if (reply.run.length > 0) flags.push("--grant", reply.run.join(","));
      for (const [name, from, isNpm, folder = root] of reply.modules) {
        // A package's are files of its own folder (decision 0146); one the program doesn't bind
        // needn't be there.
        if (folder !== root && !reply.binds.includes(name)) continue;
        if (isNpm) {
          npm = true;
          flags.push("--module", `${name}=${from}`);
          continue;
        }
        const path = resolve(folder, from);
        if (!within(resolve(folder), path) || !existsSync(path)) {
          err(`error: can't read the module \`${name}\` at ${shown(path)}\n`);
          return 1;
        }
        // A link out of the project is outside it, as the native command holds.
        if (!reallyWithin(folder, path)) {
          err(`error: the module \`${name}\` is outside the ${folder === root ? "project" : "package"}: ${shown(path)} is a link to a file that isn't in it\n`);
          return 1;
        }
        flags.push("--module", `${name}=${pathToFileURL(path).href}`);
      }
    }
    // Where its paths start from, and the program itself, which no grant lets it write to
    // (decision 0132), as the native command says it. The loader finds the rest.
    if (reply.files) flags.push(...(root ? ["--files", resolve(root)] : ["--program", target]));
    // A program that imports an npm package runs from a fresh folder straight inside the
    // project's `node_modules`, so Node looks in that empty folder's own `node_modules`, then
    // in `node_modules/node_modules`, which no lock may name, then in the project's, where
    // the pinned copy is, and nowhere a lock could put another first (the security audit of
    // Phase 4, 4-1). `mkdtemp` makes it new and its owner's.
    const under = npm ? join(root, "node_modules") : tmpdir();
    mkdirSync(under, { recursive: true });
    const dir = mkdtempSync(join(under, ".cairn-run-"));
    try {
      writeFileSync(join(dir, `${reply.name}.wasm`), reply.wasm);
      writeFileSync(join(dir, `${reply.name}.mjs`), reply.loader);
      // The engine's young generation capped, as the native `cairn run` starts Node.
      const cap = /max[-_]semi[-_]space[-_]size/.test(process.env.NODE_OPTIONS ?? "") ? [] : ["--max-semi-space-size=8"];
      const alive = join(dir, "alive");
      // An interrupt or a request to stop sent to this command is the program's (decision
      // 0084): it is handed on, and this command waits for the program to finish. A
      // program that serves stops when this command is gone (`CAIRN_RUN_PARENT`).
      const child = spawn(process.execPath, [...cap, join(dir, `${reply.name}.mjs`), ...flags, ...(own.length > 0 ? ["--", ...own] : [])], { stdio: "inherit", env: { ...process.env, CAIRN_RUN_PARENT: String(process.pid), CAIRN_RUN_ALIVE: alive, CAIRN_RUN_AS: "npx --no-install cairn" } });
      // Not on Windows, where the console gives Ctrl-C to the program itself and `kill`
      // would end it at once, with no clean stop (as the native command hands signals on
      // only where there are any).
      const unix = process.platform !== "win32";
      // One that serves and shows no sign of life for ten seconds after it was told to
      // stop, or is still there a second after it was told again, computes without pausing
      // and never heard it: it is ended (decision 0107), as the native command does.
      const sign = () => {
        try {
          return readFileSync(alive, "utf8");
        } catch {
          return undefined;
        }
      };
      let told, heard, again, last, killed, timer;
      const hand = (signal) => {
        if (leaving) return;
        child.kill(signal);
        const now = performance.now();
        last = signal;
        if (told !== undefined) {
          if (now - told >= 1000) again ??= now;
          return;
        }
        told = heard = now;
        let seen = sign();
        let looked = now;
        timer = setInterval(() => {
          const at = performance.now();
          const latest = sign();
          // Held up itself, by Ctrl-Z or a paused container: the program's time starts again.
          if (at - looked >= 1000) heard = at;
          looked = at;
          if (latest !== seen) [seen, heard] = [latest, at];
          if (seen === undefined || (at - heard < 10_000 && !(at - again >= 1000))) return;
          clearInterval(timer);
          killed = last;
          child.kill("SIGKILL");
        }, 100);
      };
      if (unix) {
        process.on("SIGINT", hand);
        process.on("SIGTERM", hand);
      } else {
        process.on("SIGINT", () => {});
      }
      const ended = await new Promise((done) => {
        child.on("error", (e) => done({ failed: e }));
        child.on("exit", (status, signal) => done({ status, signal }));
      });
      clearInterval(timer);
      // The handlers stay, and this command leaves by `process.exit` (at the end of this
      // file): one that takes them off, or ends as Node does by itself, is killed by a second
      // interrupt that comes in its last milliseconds, and the program's exit code is lost.
      leaving = true;
      if (ended.failed) {
        err(`error: couldn't start Node: ${ended.failed.message}\n`);
        return 1;
      }
      // It says so when it is over, and with what code. An interrupt that comes after that ends
      // only Node's leaving.
      const over = ended.status === null ? /^over (\d+)$/.exec(sign() ?? "") : null;
      if (over !== null) return Number(over[1]);
      if (ended.signal === "SIGKILL" && killed !== undefined) {
        err("error: the program was told to stop and didn't answer, so it was ended: something in it computes without pausing, such as a loop that never ends\n");
        return killed === "SIGINT" ? 130 : 143;
      }
      return ended.status ?? (ended.signal === "SIGINT" ? 130 : ended.signal === "SIGTERM" ? 143 : 1);
    } finally {
      rmSync(dir, { recursive: true, force: true });
      if (npm) {
        try {
          rmdirSync(under);
        } catch {}
      }
    }
  },

  // `cairn db` (decisions 0113 and 0137): the compiler checks what it needs and gives back the
  // module that does what was asked, and Node reads that on its standard input, as the native
  // command has it do. Nothing is written to run it.
  async db(args) {
    const c = await compile();
    const asked = await c.request({ command: "db", args });
    if (!asked.ok) {
      err(asked.stderr);
      return 2;
    }
    if (!existsSync(asked.folder)) throw new Error(`can't read ${asked.folder}: no such file or folder`);
    const root = projectAbove(asked.folder);
    if (root === null) {
      err(asked.none);
      return 1;
    }
    // The program's queries are in its files, and a copy needs nothing but the database's name.
    const given = await { migrate: databaseOf, backup: databaseAlone, plans: projectWhole }[asked.does](root, shown, c);
    const reply = await c.request({ command: "db", args, project: given });
    if (!reply.ok) {
      err(reply.stderr);
      return 1;
    }
    const done = spawnSync(process.execPath, ["--input-type=module", "-"], { input: reply.script, encoding: "utf8", maxBuffer: Infinity });
    if (done.error && done.status === null) throw new Error(`couldn't start Node: ${done.error.message}`);
    out(typed(done.stdout));
    err(done.stderr);
    return done.status ?? 1;
  },

  add: (args) => packages("add", args),
  update: (args) => packages("update", args),
  remove: (args) => packages("remove", args),
  fetch: (args) => packages("fetch", args),
  publish,

  async fmt(args) {
    const usage = "Usage: cairn fmt [--check] <file.crn or folder>...";
    const ends = args.indexOf("--");
    const options = ends < 0 ? args : args.slice(0, ends);
    const wrong = options.find((a) => a.startsWith("-") && a !== "--check");
    if (wrong !== undefined) throw new Usage(`error: unknown option \`${wrong}\`. ${usage}\n`);
    const check = options.includes("--check");
    const paths = [...options.filter((a) => a !== "--check"), ...(ends < 0 ? [] : args.slice(ends + 1))];
    // With no path, inside a project: the project's files, under `src/` and `tests/`.
    const root = paths.length === 0 ? projectAbove(".") : null;
    if (root !== null) paths.push(...["src", "tests"].map((d) => join(root, d)).filter((d) => existsSync(d) && statSync(d).isDirectory()).map((d) => shown(resolve(d)) || "."));
    if (paths.length === 0) throw new Usage(`error: \`cairn fmt\` rewrites files, so say which. ${usage} (\`cairn fmt .\` for this folder; with no path in a project, the project's files)\n`);
    const { files, unreadable } = toFormat(paths, root !== null);
    for (const line of unreadable) err(`${line}\n`);
    const c = await compile();
    let changed = 0;
    let broken = unreadable.length;
    for (const file of files) {
      let text;
      try {
        text = readFileSync(file, "utf8");
      } catch (e) {
        err(`error: can't read ${file}: ${asRust(e)}\n`);
        broken++;
        continue;
      }
      const r = await c.format(text, file);
      if (!r.ok) {
        err(`${r.text}${file} wasn't formatted: fix the errors above first.\n`);
        broken++;
        continue;
      }
      if (r.text === text) continue;
      changed++;
      if (check) out(`${file}:${firstChange(text, r.text)}: would be reformatted\n`);
      else {
        writeFileSync(file, r.text);
        out(`formatted ${file}\n`);
      }
    }
    const total = files.length + unreadable.length - broken;
    const left = broken === 0 ? "" : ` ${broken} file${broken === 1 ? "" : "s"} left alone (see the errors).`;
    const n = `${total} file${total === 1 ? "" : "s"}`;
    out(changed === 0 ? `${n} checked: already formatted.${left}\n` : check ? `${n} checked: ${changed} would change. Run \`npx --no-install cairn fmt\` to format.${left}\n` : `${n} checked: ${changed} formatted.${left}\n`);
    return broken > 0 || (check && changed > 0) ? 1 : 0;
  },

  async test(args) {
    let json = false;
    let limit = null;
    let docTests = true;
    const grants = [];
    const record = [];
    const asked = [];
    const paths = [];
    for (let i = 0; i < args.length; i++) {
      const a = args[i];
      // Real questions, and money: only ever because this was typed (decision 0115).
      if (a === "--record" || a.startsWith("--record=")) record.push(a);
      else if (a === "--model") asked.push(args[++i] ?? "");
      else if (a.startsWith("--model=")) asked.push(a.slice("--model=".length));
      else if (a.startsWith("--grant=")) grants.push(a.slice("--grant=".length));
      else if (a === "--grant") {
        if (args[i + 1] === undefined) {
          err("error: `--grant` needs a capability, like `--grant Net`\n");
          return 2;
        }
        grants.push(args[++i]);
      } else if (a === "--format") {
        json = format(args[++i]);
      } else if (a === "--timeout") {
        const s = args[++i];
        const n = /^\s*[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?\s*$/.test(s ?? "") ? Number(s) : NaN;
        if (!(n > 0 && n <= 86400)) {
          err(`error: \`--timeout\` takes a number of seconds up to a day, like \`--timeout 30\`, not \`${s ?? ""}\`\n`);
          return 2;
        }
        limit = n;
      } else if (a === "--no-doc-tests") docTests = false;
      else if (a.startsWith("-")) {
        err(`error: unknown option \`${a}\`. Usage: cairn test [--format text|json] [--timeout <seconds>] [--no-doc-tests] [--grant <capability>]... [--record[=all]] [--model "<name>=<who>/<model> key <NAME>"]... [file.crn or folder]...\n`);
        return 2;
      } else paths.push(a);
    }
    const { files, projects, left } = await testFiles(paths);
    const c = await compile();
    const request = { files, projects, grants, record, asked, json, docTests, timeout: limit };
    if (left.length > 0) err((await c.request({ command: "notRun", by: "cairn test", left })).said);
    let reply = await c.test(request);
    while (reply.ok && reply.pending) {
      reply = await c.test({ ...request, ran: await runTests(reply, limit) });
    }
    if (!reply.ok) {
      err(reply.stderr.endsWith("\n") ? reply.stderr : `${reply.stderr}\n`);
      return reply.usage ? 2 : 1;
    }
    out(json ? reply.stdout : typed(reply.stdout));
    return reply.success ? 0 : 1;
  },

  // `cairn eval` (decision 0134). What its words mean, what is asked and what is said of it are
  // the compiler's, so this reads files, starts Node, and asks whoever is here.
  async eval(args) {
    const c = await compile();
    const told = await c.test({ eval: args });
    const failed = (reply) => {
      err(reply.stderr.endsWith("\n") ? reply.stderr : `${reply.stderr}\n`);
      return reply.usage ? 2 : 1;
    };
    if (!told.ok) return failed(told);
    // Which keys there are, by name: what they hold goes to nobody but the runner.
    const set = Object.keys(process.env).filter((key) => process.env[key].trim() !== "");
    const { left, ...found } = await testFiles(told.paths);
    const request = { eval: args, set, ...found };
    if (left.length > 0) err((await c.request({ command: "notRun", by: "cairn eval", left })).said);
    const all = async (now) => {
      let reply = await c.test({ ...request, now });
      while (reply.ok && reply.pending) reply = await c.test({ ...request, now, ran: await runTests(reply, told.timeout) });
      return reply;
    };
    let reply = await all(false);
    if (reply.plan !== undefined) {
      err(reply.plan);
      if (!told.yes && !(await agreed(reply.nobody))) return failed({ stderr: "Nothing was asked.\n" });
      reply = await all(true);
    }
    if (!reply.ok) return failed(reply);
    err(reply.stderr);
    out(told.json ? reply.stdout : typed(reply.stdout));
    return reply.success ? 0 : 1;
  },

  // `cairn audit [--wait <days>] [folder]`: the npm packages `cairn.toml` pins, and every
  // package they need, asked of npm's registry (decision 0068): the advisories against each
  // version, and how long ago each pinned version was published. A pin younger than the
  // wait (7 days unless said) fails, since most poisoned versions are found and pulled
  // within days; so does a high or critical advisory. `CAIRN_NPM_REGISTRY` names another
  // registry, as it does for `cairn add`, `update`, `fetch` and `publish`.
  async audit(args) {
    let wait = 7;
    let target = ".";
    for (let i = 0; i < args.length; i++) {
      if (args[i] === "--wait") {
        const given = args[++i];
        // A number, written: `Number("")` is 0, which would have meant no wait at all.
        const n = /^\d+(\.\d+)?$/.test(given ?? "") ? Number(given) : NaN;
        if (!(n >= 0 && n <= 365)) {
          err(`error: \`--wait\` takes a number of days, like \`--wait 7\`, not \`${args[i] ?? ""}\`\n`);
          return 2;
        }
        wait = n;
      } else if (args[i].startsWith("-")) {
        err(`error: unknown option \`${args[i]}\`. Usage: cairn audit [--wait <days>] [project folder]\n`);
        return 2;
      } else target = args[i];
    }
    const root = projectAbove(target);
    if (!root) {
      err(`error: there is no \`cairn.toml\` in or above ${target}: \`cairn audit\` reads a project's pinned npm packages\n`);
      return 1;
    }
    const c = await compile();
    const manifest = readManifest(root, shown);
    const reply = await c.request({
      command: "pins",
      audit: true,
      project: { manifest, shown: shown(join(root, "cairn.toml")), cairnLock: lockOf(root) ?? undefined, ...(await installed(root, manifest, c)) },
    });
    if (!reply.ok) {
      err(reply.stderr);
      return 1;
    }
    // Cairn's packages are npm's too, each in the version `cairn.lock` has (decision 0147).
    const locked = (reply.locked ?? []).map(([name, version]) => ({ name, version, key: "cairn.lock", pinned: true, locked: true }));
    if (locked.length === 0 && !reply.tree?.length) {
      out("No npm package is pinned in cairn.toml: there is nothing to audit.\n");
      return 0;
    }
    const registry = (process.env.CAIRN_NPM_REGISTRY ?? "https://registry.npmjs.org").replace(/\/$/, "");
    const tree = [...(reply.tree ?? []).map(([name, version, key, pinned, keys]) => ({ name, version, key, pinned, keys })), ...locked];
    const ask = async (url, body) => {
      const r = await fetch(url, body ? { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) } : { headers: { Accept: "application/json" } });
      if (!r.ok) throw new Error(`${url} answered ${r.status}`);
      return r.json();
    };
    const findings = [];
    try {
      // The advisories: one version of each name to a request, since the registry answers
      // with every advisory that touches any version it is given.
      const rounds = [];
      for (const p of tree) {
        let round = rounds.find((r) => !Object.hasOwn(r, p.name));
        if (!round) rounds.push((round = {}));
        round[p.name] = [p.version];
      }
      for (const round of rounds) {
        const said = await ask(`${registry}/-/npm/v1/security/advisories/bulk`, round);
        for (const [name, list] of Object.entries(said)) {
          // Only what was asked about: a registry's answer names the package, and one it
          // wasn't asked for is nobody's here.
          if (!Object.hasOwn(round, name)) continue;
          const p = tree.find((x) => x.name === name && x.version === round[name][0]);
          if (!p) continue;
          // A list of advisories, or nothing to say: anything else is an answer this can't
          // read, which fails rather than passes.
          if (list !== undefined && list !== null && !Array.isArray(list)) {
            findings.push({ p, severity: "unreadable", text: "the registry's answer about it isn't a list of advisories, so it can't be read" });
            continue;
          }
          for (const a of list ?? []) findings.push({ p, severity: String(a?.severity).toLowerCase(), text: `${a?.severity}: ${a?.title}${a?.url ? ` (${a.url})` : ""}` });
        }
      }
      // The pins themselves: how long ago each version was published, and whether npm
      // can say it was built from its source (provenance).
      for (const p of tree.filter((x) => x.pinned)) {
        // The name as one part of the address, every character that isn't plain encoded, as
        // npm writes a scoped one (`@scope%2Fname`). A pinned name is already held to npm's
        // own rule when the manifest is read; this doesn't lean on that (CodeQL found the
        // first `/` alone replaced).
        const doc = await ask(`${registry}/${encodeURIComponent(p.name).replace(/^%40/, "@")}`);
        const when = Date.parse(doc?.time?.[p.version] ?? "");
        const days = (Date.now() - when) / 86_400_000;
        if (!(days >= 0)) findings.push({ p, severity: "high", text: `the registry has no ${p.version} of it` });
        else if (days < wait) findings.push({ p, severity: "young", text: `published ${days < 1 ? "today" : `${Math.floor(days)} day${Math.floor(days) === 1 ? "" : "s"} ago`}, younger than the ${wait} days a pin waits; wait, or say \`--wait ${Math.floor(days)}\` after reading what changed` });
        if (!doc?.versions?.[p.version]?.dist?.attestations?.provenance) findings.push({ p, severity: "note", text: "no provenance: npm can't say it was built from its public source" });
      }
    } catch (e) {
      err(`error: couldn't ask npm's registry (${e.message}${e.cause ? `: ${e.cause.message ?? e.cause}` : ""}): \`cairn audit\` needs the network\n`);
      return 2;
    }
    const callers = await callsTo(root, findings.filter((f) => !["young", "note"].includes(f.severity)).map((f) => f.p), c, reply.own ?? []);
    const who = (p) => `${p.name} ${p.version} (${p.locked ? "in `cairn.lock`" : p.pinned ? `pinned as \`${p.key}\`` : `needed by \`${p.key}\``})`;
    // What the project's code calls first: that is what to deal with first.
    const first = (f) => ["yes", undefined, "tests", "no"].indexOf(callers.get(f.p)?.runs);
    for (const f of findings.sort((a, b) => first(a) - first(b))) {
      out(`${who(f.p)}: ${f.text}\n`);
      if (callers.has(f.p) && !["young", "note"].includes(f.severity)) out(`  ${callers.get(f.p).said}\n`);
    }
    // An advisory fails unless its severity is one known to be lower: one the registry
    // names in a way this doesn't know is taken for the worst, not passed.
    const failing = findings.filter((f) => !["note", "info", "low", "moderate"].includes(f.severity));
    const pinnedCount = tree.filter((p) => p.pinned && !p.locked).length;
    const others = tree.length - pinnedCount - locked.length;
    const ours = locked.length > 0 ? `, ${locked.length} in \`cairn.lock\`` : "";
    const counted = `${tree.length} package${tree.length === 1 ? "" : "s"} checked (${pinnedCount} pinned, ${others} they need${ours})`;
    const advisories = findings.filter((f) => !["young", "note"].includes(f.severity)).length;
    out(failing.length === 0
      ? `${counted}: ${advisories === 0 ? "no advisories" : `${advisories} advisor${advisories === 1 ? "y" : "ies"}, none high or critical`}, and every pin is ${wait} days old or more.\n`
      : `${counted}: ${failing.length} to deal with (a high or critical advisory, or a pin younger than the wait).\n`);
    return failing.length === 0 ? 0 : 1;
  },

  // `cairn new <starter> <folder>`: the files are the compiler's, as the native command's.
  async new(args) {
    const usage = "error: `cairn new` takes a starter and a folder, like `cairn new edge my-worker`\n";
    if (args.length !== 2 || args.some((a) => a.startsWith("-"))) {
      err(usage);
      return 2;
    }
    const [kind, folder] = args;
    const empty = existsSync(folder) ? statSync(folder).isDirectory() && readdirSync(folder).length === 0 : true;
    if (!empty) {
      err(`error: ${folder} isn't empty: \`cairn new\` makes a project in a new folder, or an empty one\n`);
      return 1;
    }
    const name = basename(resolve(folder));
    const reply = await (await compile()).request({ command: "new", kind, folder, name });
    if (!reply.ok) {
      err(reply.stderr);
      return 2;
    }
    for (const [path, text] of reply.files) {
      mkdirSync(dirname(join(folder, path)), { recursive: true });
      writeFileSync(join(folder, path), text);
    }
    out(reply.said);
    return 0;
  },

  // `cairn tools <server> <tools.json>` (decision 0093): the file and what to say are the
  // compiler's, as the native command's; this reads and writes.
  async tools(args) {
    const usage = "usage: cairn tools <server> <tools.json or -> [-o <file.crn or ->]";
    let path;
    const plain = [];
    for (let i = 0; i < args.length; i++) {
      const a = args[i];
      if (a === "-o" || a === "--out") {
        if (i + 1 >= args.length) throw new Usage(`error: \`${a}\` takes a file\n${usage}\n`);
        path = args[++i];
      } else if (a.startsWith("-") && a !== "-") {
        throw new Usage(`error: \`cairn tools\` doesn't take \`${a}\`; it takes \`-o <file>\`\n${usage}\n`);
      } else plain.push(a);
    }
    if (plain.length !== 2) throw new Usage(`${usage}\n`);
    const [server, from] = plain;
    let list;
    try {
      list = from === "-" ? readFileSync(0, "utf8") : readFileSync(from, "utf8");
    } catch (e) {
      throw new Error(from === "-" ? `can't read the tool list from standard input: ${e.message}` : `can't read ${from}: ${e.message}`);
    }
    // `SOURCE_DATE_EPOCH` makes the file the same on every run, as the native command's.
    const epoch = /^\s*-?\d+\s*$/.test(process.env.SOURCE_DATE_EPOCH ?? "") ? Number(process.env.SOURCE_DATE_EPOCH) : Math.floor(Date.now() / 1000);
    const day = new Date(epoch * 1000).toISOString().slice(0, 10);
    path ??= `${server}.tools.crn`;
    // Before what is there is read, since reading follows a link.
    if (path !== "-" && isLink(path, "cairn tools")) return 1;
    const exists = path !== "-" && existsSync(path);
    let there = null;
    try {
      if (exists) there = readFileSync(path, "utf8");
    } catch {}
    const reply = await (await compile()).request({ command: "tools", server, list, day, path, exists, there });
    if (!reply.ok) {
      err(reply.stderr);
      return 1;
    }
    if (path === "-") {
      out(reply.source);
      return 0;
    }
    try {
      writeFileSync(path, reply.source);
    } catch (e) {
      err(`error: can't write ${path}: ${e.message}\n`);
      return 1;
    }
    out(`${reply.said}\n`);
    return 0;
  },

  async types(args) {
    const { paths, given } = read("types", args, { flags: ["--check"] });
    const check = given.length > 0;
    if (paths.length !== 1) throw new Usage("usage: cairn types [--check] <file.crn>\n");
    const [target] = paths;
    const { reply } = await ask("types", target, false, { source: basename(target) });
    if (!reply.ok) {
      err(reply.stderr);
      return 1;
    }
    const path = `${target}.d.ts`;
    if (check) {
      const there = existsSync(path) ? readFileSync(path, "utf8") : null;
      if (there === reply.types) {
        err(`${reply.stderr}${path} is up to date.\n`);
        return 0;
      }
      err(`${reply.stderr}error: ${path} ${there === null ? "doesn't exist" : "is out of date"}: run \`cairn types ${target}\`\n`);
      return 1;
    }
    if (isLink(path, "cairn types")) return 1;
    writeFileSync(path, reply.types);
    err(`${reply.stderr}Wrote ${path}.\n`);
    return 0;
  },
};

// The line where two texts first differ, counted from 1, as the native command says it.
function firstChange(a, b) {
  // Lines as Rust's `lines()` reads them: a last line break ends a line, and starts none.
  const lines = (s) => {
    const l = s.split("\n").map((x) => x.replace(/\r$/, ""));
    if (l.at(-1) === "") l.pop();
    return l;
  };
  const [x, y] = [lines(a), lines(b)];
  let same = 0;
  while (same < x.length && same < y.length && x[same] === y[same]) same++;
  return Math.min(same + 1, Math.max(x.length, 1));
}

function usage() {
  err(USAGE);
  return 2;
}

// What the native command has and this package doesn't, and why.
const NATIVE = {
  lsp: "`cairn lsp` talks to an editor for as long as it runs, reading the project's files as they change",
  mcp: "`cairn mcp` reads files and runs tests for a coding agent",
  why: "`cairn why` reads the whole project to find every chain of calls",
  fix: "`cairn fix` rewrites the project's files",
  init: "`cairn init --agent` writes notes that send a coding agent to `cairn mcp`, `why` and `fix`, which only that command has. With this package, point your agent at `node_modules/cairn-lang/language.md`, the language in one page",
};

// What the package needs, said plainly before anything fails in its own words: Node 22 or
// later, and WebAssembly GC, which compiled programs and the compiler use.
const major = Number(process.versions.node.split(".")[0]);
const gc = WebAssembly.validate(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0, 1, 3, 1, 0x5f, 0]));
if (major < 22 || !gc) {
  err(`error: cairn-lang needs Node 22 or later, with WebAssembly GC; this is Node ${process.versions.node}${gc ? "" : ", without it"}\n`);
  process.exit(2);
}

const HELP = { run: RUN_HELP, test: TEST_HELP, eval: EVAL_HELP, add: ADD_HELP, update: ADD_HELP };
const [command, ...rest] = process.argv.slice(2);
let code;
// Whether `cairn run` has run its program to the end.
let leaving = false;
if (command === undefined || command === "help" || command === "--help" || command === "-h") {
  out(USAGE);
  code = 0;
} else if (command === "--version" || command === "-V") {
  // Which build it is: the native command's says `cairn x.y.z` alone.
  out(`cairn ${(await compile()).version} (npm, WebAssembly)\n`);
  code = 0;
} else if (Object.hasOwn(commands, command) && rest.slice(0, rest.includes("--") ? rest.indexOf("--") : undefined).some((a) => a === "--help" || a === "-h")) {
  out(USAGE.split("\n").filter((l) => `${l} `.startsWith(`cairn ${command} `)).join("\n") + `\n${Object.hasOwn(HELP, command) ? `\n${HELP[command]}` : ""}`);
  code = 0;
} else if (Object.hasOwn(commands, command)) {
  try {
    code = await commands[command](rest);
  } catch (e) {
    // What each code means: docs/commands.md.
    code = e instanceof Usage ? 2 : 1;
    if (command === "check" && e.broken !== undefined) {
      // What is wrong with the project is said as every other error is, in either form.
      const { report, stderr } = await (await compile()).request({ command: "broken", file: e.broken, said: e.message });
      if (read("check", rest, { valued: ["--format"] }).given.at(-1)?.[1] === "json") out(report);
      else err(stderr);
    } else err(e instanceof Usage ? e.message : `error: ${e.message}\n`);
  }
} else if (Object.hasOwn(NATIVE, command)) {
  err(`error: ${NATIVE[command]}; the native cairn has it: ${RELEASES}\n`);
  code = 2;
} else {
  err(`error: unknown command \`${command}\`. Run \`cairn --help\` to see the commands.\n`);
  code = 2;
}
if (leaving) {
  for (const stream of [process.stdout, process.stderr]) await new Promise((written) => stream.write("", written));
  process.exit(code);
}
process.exitCode = code;
// The number a shell gives for it, as the native command does.
process.on("exit", () => {
  if (gone) process.exitCode = 141;
});
