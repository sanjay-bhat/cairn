// Reading a Cairn project's files, for the compiler, which reads none itself (decisions
// 0049 and 0086): the `cairn` command and the bundler plugin both hand it what this finds.
// Nothing outside the project is read: no hidden names, no links, no nested project.

import { existsSync, lstatSync, readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

// The folder of the nearest `cairn.toml` at or above `start`, looking no higher than a
// folder that holds a `.git`, as the native command looks.
export function projectAbove(start) {
  let dir = resolve(start);
  if (existsSync(dir) && !statSync(dir).isDirectory()) dir = dirname(dir);
  for (;;) {
    if (existsSync(join(dir, "cairn.toml"))) return dir;
    if (existsSync(join(dir, ".git"))) return null;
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
  for (const top of ["src", "tests"]) {
    if (existsSync(join(root, top)) && lstatSync(join(root, top)).isSymbolicLink()) {
      throw new Error(`${show(join(root, "cairn.toml"))}: \`${top}\` is a link, and a project's files have to be inside its own folder`);
    }
  }
  const files = [];
  for (const [top, test] of [["src", false], ["tests", true]]) {
    for (const f of walk(join(root, top))) {
      files.push({ folders: f.folders, path: show(f.path), folder: show(dirname(f.path)), test, text: readFileSync(f.path, "utf8") });
    }
  }
  const manifest = readFileSync(join(root, "cairn.toml"), "utf8");
  return { manifest, shown: show(join(root, "cairn.toml")), files };
}

// What npm installed of each package the project's `[modules]` pins (decision 0068): its
// `package-lock.json` and each pinned package's `package.json` under `node_modules`, for the
// compiler to hold to the pins. `compiler` names the packages pinned.
export async function installed(root, manifest, compiler) {
  const { npm } = await compiler.request({ command: "pins", project: { manifest } });
  if (!npm || npm.length === 0) return {};
  const read = (p) => (existsSync(p) ? readFileSync(p, "utf8") : undefined);
  const out = { installed: {} };
  const lock = read(join(root, "package-lock.json"));
  if (lock !== undefined) out.lock = lock;
  for (const name of npm) {
    const text = read(join(root, "node_modules", ...name.split("/"), "package.json"));
    if (text !== undefined) out.installed[name] = text;
  }
  return out;
}

