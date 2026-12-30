// Reading a Cairn project's files, for the compiler, which reads none itself (decisions
// 0049 and 0086): the `cairn` command and the bundler plugin both hand it what this finds.
// Nothing outside the project is read: no hidden names, no links, no nested project.

import { closeSync, existsSync, fstatSync, lstatSync, openSync, readdirSync, readFileSync, realpathSync, statSync } from "node:fs";
import { dirname, isAbsolute, join, relative, resolve, sep } from "node:path";
import { contents, folderOf } from "./registry.mjs";

// Whether `child` is inside the folder `parent`, on any platform: on Windows a path's
// separator is `\\`, and a test against `/` said no to every project (research N, item 3).
export function within(parent, child) {
  const r = relative(parent, child);
  return r !== "" && r !== ".." && !r.startsWith(`..${sep}`) && !isAbsolute(r);
}

// Whether the file at `child` is really under `parent`, links followed: a link in the
// project to a file outside it is outside it, as the native command holds (chapter 6: a
// module's file is read from the project's folder and never from outside it).
export function reallyWithin(parent, child) {
  try {
    return within(realPath(parent), realPath(child));
  } catch {
    return false;
  }
}

// A path with its links followed, and on Windows its short names (`RUNNER~1`) made long, as
// the system's own call does and `realpathSync` alone doesn't: two paths to one folder come
// out the same, whichever way each was first written.
export function realPath(p) {
  return realpathSync.native(p);
}

// What a file that isn't inside its folder is refused with, as the native command says it.
const LEADS_OUT = "it is, or is reached through, a link that leads out of the folder it has to be inside";

// The text of the file at `path`, which has to be inside `folder`. A path looked at and then
// opened can be made to lead somewhere else in between, so the file is opened first, and it is
// the opened file that is held to the folder: it has to be the very file that the path, its
// links followed, has inside it (`crates/cairn/src/inside.rs` does the same).
export function readInside(folder, path) {
  const refused = () => Object.assign(new Error(LEADS_OUT), { leadsOut: true });
  // Opening a pipe waits for somebody to write to it.
  if (!statSync(path).isFile()) throw new Error("it isn't a file");
  const file = openSync(path, "r");
  try {
    const real = realPath(path);
    if (!within(realPath(folder), real)) throw refused();
    const there = lstatSync(real, { bigint: true });
    // Asked again last: a folder on the way made a link since would have answered for
    // another file.
    const still = realPath(real) === real;
    const opened = fstatSync(file, { bigint: true });
    if (!still || !there.isFile() || opened.dev !== there.dev || opened.ino !== there.ino) throw refused();
    return readFileSync(file, "utf8");
  } finally {
    closeSync(file);
  }
}

// A project that can't be read, and the file to look in: an error like any other to `check`,
// as the native command has it (decision 0124).
const broken = (file, said) => Object.assign(new Error(said), { broken: file });

// A project's manifest, read from inside its folder or not at all.
export function readManifest(root, show) {
  const path = join(root, "cairn.toml");
  try {
    return readInside(root, path);
  } catch (e) {
    if (e.leadsOut) throw broken(show(path), `can't read ${show(path)}: ${e.message}`);
    throw e;
  }
}

// The folder of the nearest `cairn.toml` at or above `start`, looking no higher than a
// folder that holds a `.git`, as the native command looks.
export function projectAbove(start) {
  let dir = resolve(start);
  if (existsSync(dir) && !statSync(dir).isDirectory()) dir = dirname(dir);
  // Under Node's permission model a folder it may not read throws, where it would say
  // "not there": the search stops at the edge of what it may read.
  const has = (p) => {
    try {
      return existsSync(p);
    } catch (e) {
      if (e?.code === "ERR_ACCESS_DENIED") return undefined;
      throw e;
    }
  };
  for (;;) {
    const here = has(join(dir, "cairn.toml"));
    if (here === undefined) return null;
    if (here) return dir;
    if (has(join(dir, ".git"))) return null;
    const up = dirname(dir);
    if (up === dir) return null;
    dir = up;
  }
}

// Every `.crn` file under `dir`, with the folders between: no hidden names, no links (one
// could lead out of the project), and no folder that is a project of its own.
export function walk(dir, folders = [], found = []) {
  if (!existsSync(dir)) return found;
  for (const name of readdirSync(dir).sort()) {
    if (name.startsWith(".")) continue;
    const path = join(dir, name);
    const info = lstatSync(path);
    if (info.isSymbolicLink()) continue;
    if (info.isDirectory()) {
      if (existsSync(join(path, "cairn.toml"))) continue;
      walk(path, [...folders, name], found);
    } else if (name.endsWith(".crn")) {
      found.push({ folders, path });
    }
  }
  return found;
}

// A project as the compiler is given it: its manifest and every file of it, each path as
// `show` writes it.
export function project(root, show) {
  const manifest = readManifest(root, show);
  return { ...sources(root, manifest, show), migrations: migrations(root, manifest, show) };
}

// The same with the packages it uses, and those that they use (decision 0145), each folder read
// once: what `[dependencies]` says is the compiler's to read.
export async function projectWhole(root, show, compiler) {
  const own = project(root, show);
  const folder = realPath(root);
  const packages = [];
  const next = [];
  // What was fetched from npm's registry is in the program's own folder, as its lock says.
  if (own.manifest.includes("dependencies")) own.cairnLock = lockOf(root) ?? undefined;
  const fetched = new Map();
  const leads = async (p, at) => {
    p.folder = at;
    p.uses = [];
    if (!p.manifest.includes("dependencies")) return p;
    const { packages: named } = await compiler.request({ command: "pins", project: { manifest: p.manifest, shown: p.shown, cairnLock: own.cairnLock, fetched: p.fetched !== undefined } });
    for (const one of named ?? []) {
      let to = null;
      if (one?.path !== undefined) {
        const path = resolve(at, one.path);
        if (existsSync(join(path, "cairn.toml"))) to = realPath(path);
      } else if (one) {
        to = folderOf(folder, one.name, one.version);
        if (to !== null) fetched.set(to, one);
      }
      p.uses.push(to);
    }
    next.unshift(...p.uses.filter((to) => to !== null));
    return p;
  };
  await leads(own, folder);
  for (let at; (at = next.shift()) !== undefined; ) {
    // The project itself is read again where a package leads back to it: a circle, which the
    // compiler says.
    if (packages.some((p) => p.folder === at)) continue;
    const of = fetched.get(at);
    const one = sources(at, readManifest(at, show), show);
    if (of) one.fetched = { name: of.name, files: contents(at).files };
    packages.push(await leads(one, at));
  }
  return Object.assign(own, { packages });
}

// The program's `cairn.toml`, and that of every package which is a folder, whoever names it.
export async function manifests(root, show, compiler) {
  const manifest = readManifest(root, show);
  const { folders } = await packageFolders(root, compiler);
  return { manifest, shown: show(join(root, "cairn.toml")), folders: folders.map((at) => [show(join(at, "cairn.toml")), readManifest(at, show)]) };
}

// The text of the `cairn.lock` beside a project's `cairn.toml` (decision 0147), or null.
export function lockOf(root) {
  const path = join(root, "cairn.lock");
  const there = lstatSync(path, { throwIfNoEntry: false });
  if (!there) return null;
  if (there.isSymbolicLink()) throw broken("cairn.lock", "`cairn.lock` is a link, and a project's files have to be inside its own folder");
  try {
    return readInside(root, path);
  } catch (e) {
    throw broken("cairn.lock", `can't read \`cairn.lock\`: ${e.message}`);
  }
}

// The folders of the packages that the project in `root` names, and that those name. `known` is
// false where a `cairn.toml` on the way can't be read, so there may be others.
export async function packageFolders(root, compiler) {
  const own = realPath(root);
  const folders = [];
  let known = true;
  const next = [own];
  for (let at; (at = next.pop()) !== undefined; ) {
    let named;
    try {
      const manifest = readInside(at, join(at, "cairn.toml"));
      const said = await compiler.request({ command: "pins", project: { manifest, shown: "cairn.toml" } });
      named = said.ok ? said.packages : undefined;
    } catch {}
    if (named === undefined) known = false;
    for (const one of named ?? []) {
      if (one?.path === undefined) continue;
      const to = resolve(at, one.path);
      if (!existsSync(join(to, "cairn.toml"))) continue;
      const folder = realPath(to);
      if (folder === own || folders.includes(folder)) continue;
      folders.push(folder);
      next.push(folder);
    }
  }
  return { folders, known };
}

// A folder's `cairn.toml`, and the files under its `src` and `tests`.
function sources(root, manifest, show) {
  for (const top of ["src", "tests"]) {
    if (existsSync(join(root, top)) && lstatSync(join(root, top)).isSymbolicLink()) {
      const shown = show(join(root, "cairn.toml"));
      throw broken(shown, `${shown}: \`${top}\` is a link, and a project's files have to be inside its own folder`);
    }
  }
  const files = [];
  for (const [top, test] of [["src", false], ["tests", true]]) {
    for (const f of walk(join(root, top))) {
      files.push({ folders: f.folders, path: show(f.path), folder: show(dirname(f.path)), test, text: readInside(root, f.path) });
    }
  }
  return { manifest, shown: show(join(root, "cairn.toml")), files };
}

// A project as `cairn db migrate` needs it: its programs may be half written, so of its files
// only the manifest and the migrations are read.
export function databaseOf(root, show) {
  const manifest = readManifest(root, show);
  return { manifest, shown: show(join(root, "cairn.toml")), root: realPath(root), migrations: migrations(root, manifest, show) };
}

// The same without its migrations, for a copy: that is wanted most when something is wrong.
export function databaseAlone(root, show) {
  return { manifest: readManifest(root, show), shown: show(join(root, "cairn.toml")), root: realPath(root) };
}

// The files of the project's `db` folder (decision 0113), for a project whose manifest names
// a database: the compiler reads the manifest, so this only looks for the word. One that is a
// link is an error, as the native command holds: without it the tables would be others.
function migrations(root, manifest, show) {
  if (!manifest.includes("database")) return [];
  const isLink = (p) => lstatSync(p, { throwIfNoEntry: false })?.isSymbolicLink() === true;
  const outside = "and a project's files have to be inside its own folder";
  const folder = join(root, "db");
  const toml = show(join(root, "cairn.toml"));
  if (isLink(folder)) throw broken(toml, `${toml}: \`db\` is a link, ${outside}`);
  if (!existsSync(folder) || !lstatSync(folder).isDirectory()) return [];
  const out = [];
  for (const name of readdirSync(folder).sort()) {
    if (name.startsWith(".") || !/\.sql$/i.test(name)) continue;
    const path = join(folder, name);
    if (isLink(path)) throw broken(show(path), `${show(path)} is a link, ${outside}`);
    out.push({ path: show(path), text: readInside(root, path) });
  }
  return out;
}

// What npm installed of each package the project's `[modules]` pins (decision 0068): its
// `package-lock.json` and each pinned package's `package.json` under `node_modules`, for the
// compiler to hold to the pins. `compiler` names the packages pinned.
export async function installed(root, manifest, compiler, show = (path) => path) {
  const { npm } = await compiler.request({ command: "pins", project: { manifest } });
  if (!npm || npm.length === 0) return {};
  const read = (p) => (existsSync(p) ? readInside(root, p) : undefined);
  const out = { installed: {} };
  let lock;
  try {
    lock = read(join(root, "package-lock.json"));
  } catch (e) {
    if (e.leadsOut) throw broken(show(join(root, "cairn.toml")), `can't read \`package-lock.json\`: ${e.message}`);
    throw e;
  }
  if (lock !== undefined) out.lock = lock;
  // No lock beside it: another one above (a workspace's, another package manager's), named
  // as the native command names it, which isn't read yet.
  else {
    let dir = root;
    let up = "";
    search: for (;;) {
      for (const name of ["pnpm-lock.yaml", "yarn.lock", "bun.lock", "bun.lockb", "package-lock.json"]) {
        if ((dir !== root || name !== "package-lock.json") && existsSync(join(dir, name))) {
          out.elsewhere = `${up}${name}`;
          break search;
        }
      }
      if (existsSync(join(dir, ".git")) || dirname(dir) === dir) break;
      dir = dirname(dir);
      up += "../";
    }
  }
  for (const name of npm) {
    const folder = join(root, "node_modules", ...name.split("/"));
    // A package's folder that is a link (`npm link` makes one, and leaves the lock as it was)
    // is said so, for the check to refuse, as the native command says it.
    let linked = false;
    try {
      linked = lstatSync(folder).isSymbolicLink();
    } catch {}
    if (linked) {
      out.installed[name] = '{"cairn:link":true}';
      continue;
    }
    let text;
    try {
      text = read(join(folder, "package.json"));
    } catch (e) {
      if (!e.leadsOut) throw e;
      text = '{"cairn:link":true}';
    }
    if (text !== undefined) out.installed[name] = text;
  }
  return out;
}

