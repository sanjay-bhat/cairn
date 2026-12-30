// npm's registry, for `cairn add`, `update` and `fetch` (decision 0147): what versions a package
// has, and an archive unpacked into a folder. What to ask for and what to make of it is the
// compiler's (`fetching.rs`); this reaches the network and the disk. The native command hands
// this file to Node, and npm's `cairn` imports it.
//
// Nothing that comes out of an archive is run, and nothing in it chooses where it goes.

import { createHash } from "node:crypto";
import { existsSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { gunzipSync } from "node:zlib";

const FOLDER = join(".cairn", "packages");

// The most that is taken of each: a package is source, and its readers are people.
const LIMITS = { index: 32 << 20, archive: 16 << 20, unpacked: 64 << 20, files: 5000, wait: 60_000 };

// `CAIRN_NPM_REGISTRY` names another registry, such as a company's copy of npm's.
export const registry = () => (process.env.CAIRN_NPM_REGISTRY || "https://registry.npmjs.org").replace(/\/+$/, "");

// A package's name as one part of an address, as npm writes a scoped one (`@scope%2Fname`).
const inAddress = (name) => encodeURIComponent(name).replace(/^%40/, "@");

const why = (e) => (e.name === "TimeoutError" ? "it didn't answer in a minute" : e.cause ? `${e.message}: ${e.cause.message || e.cause.code || e.cause}` : e.message);

// The bytes at `url`, no more than `most` of them. `null` where there is nothing.
async function bytes(url, most, headers = {}) {
  let answer;
  try {
    answer = await fetch(url, { headers, signal: AbortSignal.timeout(LIMITS.wait) });
    if (answer.status === 404) return null;
    if (!answer.ok) throw new Error(`it answered ${answer.status}`);
    const parts = [];
    let size = 0;
    for await (const part of answer.body) {
      size += part.length;
      if (size > most) throw new Error(`its answer is over ${most >> 20} MB`);
      parts.push(part);
    }
    return Buffer.concat(parts);
  } catch (e) {
    throw new Error(`couldn't get ${url}: ${why(e)}`);
  }
}

// What the registry has of the package `name`: `[]` where it has none. Only what the compiler
// asks about, each of the type it has to be: the answer is a stranger's.
export async function versions(name) {
  const at = `${registry()}/${inAddress(name)}`;
  const said = await bytes(at, LIMITS.index, { accept: "application/json" });
  if (said === null) return [];
  let all;
  try {
    all = JSON.parse(said.toString("utf8"));
  } catch {
    throw new Error(`${at} didn't answer with JSON`);
  }
  const out = [];
  const text = (v) => (typeof v === "string" ? v : "");
  for (const [version, one] of Object.entries(all?.versions ?? {})) {
    if (!/^\d{1,9}\.\d{1,9}\.\d{1,9}$/.test(version)) continue;
    const when = Date.parse(text(all.time?.[version]));
    if (Number.isNaN(when)) continue;
    const needs = text(one?.engines?.cairn).match(/^>=\s*(\d+\.\d+(?:\.\d+)?)$/)?.[1];
    out.push({
      version,
      at: Math.floor(when / 1000),
      integrity: text(one?.dist?.integrity).split(" ").find((h) => h.startsWith("sha512-")) ?? "",
      archive: text(one?.dist?.tarball),
      needs: needs ?? null,
      deprecated: one?.deprecated !== undefined && one.deprecated !== false && one.deprecated !== "",
    });
  }
  return out;
}

// Whether a file of an archive may have this name, on every system that a program is built on:
// no way out of the folder, and nothing that one system reads as another name.
const RESERVED = /^(?:con|prn|aux|nul|com\d|lpt\d)(?:\.|$)/i;
function sound(path) {
  return path.length <= 200 && path.split("/").every((p) => /^[A-Za-z0-9_@+()[\]$!~,= -][A-Za-z0-9_@+()[\]$!~,=. -]*$/.test(p) && !/[. ]$/.test(p) && !RESERVED.test(p));
}

// The files of a tar archive as `npm pack` and its like write one, by their paths without the
// folder they are all in. Hidden files and `node_modules` are left out; a link, a device or a
// name that could lead elsewhere is refused.
export function unpacked(archive) {
  let tar;
  try {
    tar = gunzipSync(archive, { maxOutputLength: LIMITS.unpacked });
  } catch (e) {
    throw new Error(e.code === "ERR_BUFFER_TOO_LARGE" ? `it unpacks to more than ${LIMITS.unpacked >> 20} MB` : "it isn't an archive");
  }
  const files = new Map();
  const seen = new Set();
  let next = {};
  let at = 0;
  const text = (from, to) => {
    const end = tar.indexOf(0, from);
    return tar.toString("utf8", from, end >= from && end < to ? end : to);
  };
  while (at + 512 <= tar.length) {
    const head = at;
    if (tar.subarray(head, head + 512).every((b) => b === 0)) break;
    const said = text(head + 124, head + 136).trim();
    if (!/^[0-7]*$/.test(said)) throw new Error("it isn't an archive that npm makes");
    const size = next.size ?? parseInt(said || "0", 8);
    const kind = String.fromCharCode(tar[head + 156] || 48);
    const from = head + 512;
    if (!(size >= 0) || from + size > tar.length) throw new Error("it is cut short");
    at = from + Math.ceil(size / 512) * 512;
    if (kind === "x") {
      // What the next file has beyond what its own head can hold: `27 path=...\n`.
      next = {};
      let p = from;
      while (p < from + size) {
        const space = tar.indexOf(32, p);
        const long = space < 0 ? NaN : Number(tar.toString("latin1", p, space));
        if (!(long > 0) || p + long > from + size) throw new Error("it isn't an archive that npm makes");
        const [key, ...value] = tar.toString("utf8", space + 1, p + long - 1).split("=");
        if (key === "path") next.path = value.join("=");
        if (key === "size") next.size = /^\d{1,12}$/.test(value[0]) ? Number(value[0]) : NaN;
        if (key === "linkpath") next.link = true;
        p += long;
      }
      continue;
    }
    if (kind === "g") continue;
    if (kind === "L") {
      next = { path: text(from, from + size) };
      continue;
    }
    const front = text(head + 257, head + 262) === "ustar" ? text(head + 345, head + 500) : "";
    const name = text(head, head + 100);
    const whole = next.path ?? (front ? `${front}/${name}` : name);
    const link = next.link;
    next = {};
    if (kind === "5") continue;
    if ((kind !== "0" && kind !== "7") || link) throw new Error(`\`${plain(whole)}\` in it is no plain file`);
    // Everything is in one folder, `package` from npm.
    const path = whole.replace(/^\.\//, "").split("/").slice(1).join("/");
    if (path.split("/").some((p) => p === "node_modules" || (p.startsWith(".") && p !== "." && p !== ".."))) continue;
    if (!sound(path)) throw new Error(`\`${plain(whole)}\` in it isn't a name that a package's file can have`);
    // Two that a disk which ignores case would take for one, or a file where a folder is.
    const folded = path.toLowerCase();
    if (seen.has(folded)) throw new Error(`\`${plain(path)}\` is in it twice`);
    seen.add(folded);
    files.set(path, tar.subarray(from, from + size));
    if (files.size > LIMITS.files) throw new Error(`it has more than ${LIMITS.files} files`);
  }
  for (const path of seen) {
    const parts = path.split("/");
    for (let i = 1; i < parts.length; i++) {
      if (seen.has(parts.slice(0, i).join("/"))) throw new Error(`\`${plain(parts.slice(0, i).join("/"))}\` in it is a file and a folder`);
    }
  }
  return files;
}

const plain = (name) => name.replace(/[^\x20-\x7e]|`/g, "?").slice(0, 200);

// Gets one archive, holds it to its hash and puts its files where a package of that name and
// version goes. `root` is the program's folder.
export async function get(root, { name, version, integrity, archive }) {
  const from = registry();
  const url = archive || `${from}/${inAddress(name).replace("%2F", "/")}/-/${name.split("/").pop()}-${version}.tgz`;
  // The answer that names the archive names its hash too, so another address would prove
  // nothing. A registry keeps its archives itself, and this asks no one else.
  if (new URL(url).origin !== new URL(from).origin) throw new Error(`the registry says that \`${name}\` ${version} is at ${new URL(url).origin}, which isn't the registry (${new URL(from).origin})`);
  const packed = await bytes(url, LIMITS.archive);
  if (packed === null) throw new Error(`the registry has no archive of \`${name}\` ${version} (${url})`);
  const hash = `sha512-${createHash("sha512").update(packed).digest("base64")}`;
  if (hash !== integrity) throw new Error(`the archive of \`${name}\` ${version} isn't the one that was published: its hash is ${hash}, and has to be ${integrity}. Nothing of it was kept`);
  let files;
  try {
    files = unpacked(packed);
  } catch (e) {
    throw new Error(`the archive of \`${name}\` ${version} can't be used: ${e.message}`);
  }
  if (!files.has("cairn.toml")) throw new Error(`the archive of \`${name}\` ${version} has no \`cairn.toml\`, so it isn't a Cairn package`);
  const to = join(root, FOLDER, `${name}@${version}`);
  place(root, to);
  const made = mkdtempSync(join(root, FOLDER, ".new-"));
  try {
    for (const [path, body] of files) {
      const at = join(made, ...path.split("/"));
      mkdirSync(dirname(at), { recursive: true });
      writeFileSync(at, body, { flag: "wx" });
    }
    rmSync(to, { recursive: true, force: true });
    mkdirSync(dirname(to), { recursive: true });
    renameSync(made, to);
  } finally {
    rmSync(made, { recursive: true, force: true });
  }
}

// Makes the folder the packages go in, and refuses one that leads somewhere else.
function place(root, to) {
  const inside = [".cairn", FOLDER, dirname(to.slice(root.length + 1))];
  for (const part of inside) {
    const at = join(root, part);
    const there = lstatSync(at, { throwIfNoEntry: false });
    if (there && !there.isDirectory()) throw new Error(`\`${part}\` is ${there.isSymbolicLink() ? "a link" : "a file"}, and packages go in a folder there`);
    if (!there) mkdirSync(at);
  }
  // Fetched again wherever it is missing, so it is nobody's to commit.
  const ignored = join(root, ".cairn", ".gitignore");
  if (!existsSync(ignored)) writeFileSync(ignored, "*\n");
}

// What `step` in `fetching.rs` asks for: `{packages: ["slugs"], get: [{name, version, ...}]}`.
// The versions of each of the packages come back, and what is to be got is in its folder. A few
// at a time, as npm does it.
export async function answer(root, { packages, get: archives }) {
  const out = {};
  const todo = [...packages.map((name) => async () => (out[name] = await versions(name))), ...archives.map((one) => () => get(root, one))];
  const some = async () => {
    for (let one = todo.shift(); one; one = todo.shift()) await one();
  };
  await Promise.all(Array.from({ length: 8 }, some));
  return out;
}

// Takes away the packages that a program has no more: what isn't in `keep`, and nothing that
// this didn't make.
export function tidy(root, keep) {
  const at = join(root, FOLDER);
  if (!lstatSync(at, { throwIfNoEntry: false })?.isDirectory()) return;
  const kept = new Set(keep.map((k) => k.slice(".cairn/packages/".length)));
  const each = (under, names) => {
    for (const name of names) {
      const path = join(at, under, name);
      if (!lstatSync(path).isDirectory()) continue;
      if (!under && name.startsWith("@") && !name.slice(1).includes("@")) {
        each(name, readdirSync(path));
        if (readdirSync(path).length === 0) rmSync(path, { recursive: true });
      } else if (/@\d+\.\d+\.\d+$/.test(name) && !kept.has(under ? `${under}/${name}` : name)) {
        rmSync(path, { recursive: true, force: true });
      }
    }
  };
  each("", readdirSync(at));
}

// The folder of a package that was fetched for the program in `root`, if it is there and no link
// leads to it.
export function folderOf(root, name, version) {
  const at = join(realpathSync.native(root), FOLDER, ...`${name}@${version}`.split("/"));
  try {
    return realpathSync.native(at) === at && lstatSync(join(at, "cairn.toml")).isFile() ? at : null;
  } catch {
    return null;
  }
}

// A fetched package's folder as the compiler is given it: every file with its hash, and the
// text of those it reads. A link in it is something that was put there, and is given as what no
// package was published with.
export function contents(at) {
  const files = [];
  const sources = [];
  let manifest = "";
  const walk = (under) => {
    for (const name of readdirSync(join(at, under))) {
      const path = under + name;
      const info = lstatSync(join(at, path));
      if (info.isDirectory()) walk(`${path}/`);
      else if (!info.isFile()) files.push([path, "not a file"]);
      else {
        const body = readFileSync(join(at, path));
        files.push([path, createHash("sha256").update(body).digest("hex")]);
        if (path === "cairn.toml") manifest = body.toString("utf8");
        if (path.startsWith("src/") && path.endsWith(".crn")) sources.push([path, body.toString("utf8")]);
      }
    }
  };
  walk("");
  return { manifest, files, sources };
}
