// npm's registry, for `cairn add`, `update` and `fetch` (decision 0147): what versions a package
// has, and an archive unpacked into a folder; and an archive packed for `cairn publish` (0148). What to ask for and what to make of it is the
// compiler's (`fetching.rs`); this reaches the network and the disk. The native command hands
// this file to Node, and npm's `cairn` imports it.
//
// Nothing that comes out of an archive is run, and nothing in it chooses where it goes.

import { createHash } from "node:crypto";
import { existsSync, lstatSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, posix } from "node:path";
import { gunzipSync, gzipSync } from "node:zlib";

const FOLDER = join(".cairn", "packages");

// The most that is taken of each: a package is source, and its readers are people.
const LIMITS = { index: 32 << 20, archive: 16 << 20, unpacked: 64 << 20, files: 5000, wait: 60_000 };

// `CAIRN_NPM_REGISTRY` names another registry, such as a company's copy of npm's.
export const registry = () => (process.env.CAIRN_NPM_REGISTRY || "https://registry.npmjs.org").replace(/\/+$/, "");

// A package's name as one part of an address, as npm writes a scoped one (`@scope%2Fname`).
const inAddress = (name) => encodeURIComponent(name).replace(/^%40/, "@");

const why = (e) => (e.name === "TimeoutError" ? "it didn't answer in a minute" : e.cause ? `${e.message}: ${e.cause.message || e.cause.code || e.cause}` : e.message);

// The answer at `url`, from there or from where it sends whoever asks, as long as that is the
// same registry: one that sends them on could have this ask any address that this machine reaches.
async function asked(url, headers) {
  const signal = AbortSignal.timeout(LIMITS.wait);
  for (let at = new URL(url), left = 5; ; left--) {
    const answer = await fetch(at, { headers, signal, redirect: "manual" });
    const to = answer.status >= 300 && answer.status < 400 ? answer.headers.get("location") : null;
    if (to === null) return answer;
    await answer.body?.cancel();
    const next = new URL(to, at);
    if (next.origin !== at.origin) throw new Error(`it sends whoever asks on to ${next.origin}, which isn't the registry`);
    if (left === 0) throw new Error("it sends whoever asks from one address to another, and never answers");
    at = next;
  }
}

// The bytes at `url`, no more than `most` of them. `null` where there is nothing.
async function bytes(url, most, headers = {}) {
  let answer;
  try {
    answer = await asked(url, headers);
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
      by: text(one?._npmUser?.name).match(/^[\w.@~ -]{1,100}$/)?.[0] ?? "",
      proved: one?.dist?.attestations?.provenance !== undefined,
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
  // Looks no further than the field it is asked for: an archive with no zero in it anywhere would
  // be read to its end for each.
  const text = (from, to) => {
    const field = tar.subarray(from, to);
    const end = field.indexOf(0);
    return field.toString("utf8", 0, end < 0 ? field.length : end);
  };
  let heads = 0;
  while (at + 512 <= tar.length) {
    const head = at;
    // A file has a head, and up to two more for what its own can't hold; and a folder has one.
    if (++heads > LIMITS.files * 4) throw new Error(`it has more than ${LIMITS.files} files`);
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
        const digits = space > p && space <= p + 9 ? tar.toString("latin1", p, space) : "";
        const long = /^[1-9]\d*$/.test(digits) ? Number(digits) : 0;
        if (long <= digits.length || p + long > from + size) throw new Error("it isn't an archive that npm makes");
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
    // Such a disk has `SRC` where a program looks for `src`, and what is shown of a package and
    // held to its line is read from `src`.
    if (folded.startsWith("src/") && !path.startsWith("src/")) throw new Error(`\`${plain(whole)}\` in it is in a folder that isn't \`src\` and that some systems take for it`);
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
export async function get(root, one) {
  const { name, version } = one;
  const files = await downloaded(one);
  const to = join(root, FOLDER, `${name}@${version}`);
  place(root, [".cairn", FOLDER, dirname(to.slice(root.length + 1))]);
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

// The files of one archive, held to its hash.
async function downloaded({ name, version, integrity, archive }) {
  const from = registry();
  const url = archive || `${from}/${inAddress(name).replaceAll("%2F", "/")}/-/${name.split("/").pop()}-${version}.tgz`;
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
  return files;
}

// Makes the folders something of Cairn's own goes in, each in the one before, and refuses one
// that leads somewhere else.
function place(root, inside) {
  for (const part of inside) {
    const at = join(root, part);
    const there = lstatSync(at, { throwIfNoEntry: false });
    if (there && !there.isDirectory()) throw new Error(`\`${part}\` is ${there.isSymbolicLink() ? "a link" : "a file"}, and Cairn needs a folder there`);
    if (!there) mkdirSync(at);
  }
  // Fetched again wherever it is missing, so it is nobody's to commit.
  const ignored = join(root, ".cairn", ".gitignore");
  // A link is there whether or not it leads anywhere, and is never written through.
  if (!lstatSync(ignored, { throwIfNoEntry: false })) writeFileSync(ignored, "*\n", { flag: "wx" });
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

// The folder the packages are in, if it is the program's own: one that a link leads to is
// somebody else's.
function ownFolder(root) {
  const at = join(root, FOLDER);
  return [dirname(at), at].every((folder) => lstatSync(folder, { throwIfNoEntry: false })?.isDirectory()) ? at : null;
}

// Takes away packages that a command got before it ended without a change: `folders`, as they
// are from the program's.
export function untake(root, folders) {
  if (ownFolder(root) === null) return;
  for (const folder of folders) {
    const parts = folder.split("/").slice(2);
    const above = join(root, FOLDER, ...parts.slice(0, -1));
    if (!lstatSync(above, { throwIfNoEntry: false })?.isDirectory()) continue;
    rmSync(join(above, parts.at(-1)), { recursive: true, force: true });
    if (parts.length > 1 && readdirSync(above).length === 0) rmSync(above, { recursive: true });
  }
}

// How long a folder that is being filled is left alone. What is older was left behind by a
// command that was stopped.
const FILLING = 60 * 60 * 1000;

// Takes away the packages that a program has no more: what isn't in `keep`, and nothing that
// this didn't make.
export function tidy(root, keep) {
  const at = ownFolder(root);
  if (at === null) return;
  const kept = new Set(keep.map((k) => k.slice(".cairn/packages/".length)));
  const each = (under, names) => {
    for (const name of names) {
      const path = join(at, under, name);
      const there = lstatSync(path);
      if (!there.isDirectory()) continue;
      if (!under && name.startsWith(".new-") && Date.now() - there.mtimeMs > FILLING) rmSync(path, { recursive: true, force: true });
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

// The registry, as it is named to whoever publishes. Its address reaches npm as a word, through
// a shell on Windows.
export function address() {
  const at = registry();
  if (!/^https?:\/\/[A-Za-z0-9.:_~/-]+$/.test(at)) throw new Error("`CAIRN_NPM_REGISTRY` isn't an address that npm can be handed, like https://npm.example.com");
  return at;
}

export const published = (_root, name) => versions(name);

// What the last version of a package offers is in its `src`, and is read without a folder.
export async function older(_root, one) {
  const files = await downloaded(one);
  const text = (path) => files.get(path).toString("utf8");
  const code = [...files.keys()].filter((path) => path.startsWith("src/") && path.endsWith(".crn"));
  return { manifest: text("cairn.toml"), sources: code.sort().map((path) => [path, text(path)]) };
}

// A JavaScript file as words, strings and signs: what is in a comment, a template or a regular
// expression is none of them. Read by hand and not by a pattern, so that no file is read twice:
// where something that was opened never ends, that is known for all that is opened after it.
function* tokens(text) {
  const space = /\s+/y;
  const number = /\d[\w.]*/y;
  const word = /[\p{ID_Start}$_#][\p{ID_Continue}$\u200c\u200d]*/uy;
  const before = new Set(["return", "typeof", "case", "in", "of", "delete", "void", "throw", "new", "do", "else", "await", "yield", "instanceof"]);
  // How deep the braces are in each `${`, the innermost last.
  const holes = [];
  // Whether a value has just ended: a `/` after one divides, and anywhere else it begins a
  // regular expression.
  let value = false;
  let at = 0;
  const all = (pattern) => {
    pattern.lastIndex = at;
    return pattern.exec(text)?.[0];
  };
  // Where what begins at `at` with `sign` ends in its line, or -1.
  const open = { '"': 0, "'": 0, "/": 0 };
  const end = (sign) => {
    if (at < open[sign]) return -1;
    let k = at + 1;
    for (let listed = false; k < text.length && text[k] !== "\n"; k++) {
      if (text[k] === "\\") k++;
      else if (sign === "/" && text[k] === "[") listed = true;
      else if (listed && text[k] === "]") listed = false;
      else if (text[k] === sign && !listed) return k;
    }
    open[sign] = k;
    return -1;
  };
  // Goes on to the template's end, or to the next thing it has a value for.
  const template = () => {
    for (; at < text.length; at++) {
      if (text[at] === "\\") at++;
      else if (text[at] === "`") break;
      else if (text.startsWith("${", at)) {
        holes.push(0);
        at += 2;
        return false;
      }
    }
    at++;
    return true;
  };
  let closed = true;
  while (at < text.length) {
    const one = text[at];
    if (one === "`") {
      at++;
      value = template();
      yield { template: true };
      continue;
    }
    if (one === "}" && holes.at(-1) === 0) {
      holes.pop();
      at++;
      value = template();
      continue;
    }
    if (text.startsWith("//", at)) {
      const line = text.indexOf("\n", at);
      at = line < 0 ? text.length : line;
      continue;
    }
    if (closed && text.startsWith("/*", at)) {
      const ends = text.indexOf("*/", at + 2);
      closed = ends >= 0;
      if (closed) {
        at = ends + 2;
        continue;
      }
    }
    if (one === "/" && !value) {
      const ends = end("/");
      if (ends > 0) {
        at = ends + 1;
        at += all(/[a-z]*/y).length;
        value = true;
        yield { sign: "/" };
        continue;
      }
    }
    if (one === '"' || one === "'") {
      const ends = end(one);
      if (ends > 0) {
        const said = text.slice(at + 1, ends);
        at = ends + 1;
        value = true;
        yield { said };
        continue;
      }
    }
    const blank = all(space);
    if (blank) {
      at += blank.length;
      continue;
    }
    const name = all(word);
    if (name) {
      at += name.length;
      value = !before.has(name);
      yield { word: name };
      continue;
    }
    const digits = all(number);
    if (digits) {
      at += digits.length;
      value = true;
      yield { sign: digits };
      continue;
    }
    // `i++ / 2` divides: what `++` stands after is a value still.
    const twice = (one === "+" || one === "-") && text[at + 1] === one;
    const sign = twice ? one + one : String.fromCodePoint(text.codePointAt(at));
    at += sign.length;
    if (holes.length && sign === "{") holes[holes.length - 1]++;
    if (holes.length && sign === "}") holes[holes.length - 1]--;
    if (!twice) value = sign === ")" || sign === "]";
    yield { sign };
  }
}

// What a JavaScript file imports by a path: `from "./a.mjs"`, `import "./a.mjs"`,
// `import("./a.mjs")` and `require("./a.cjs")`, or opens beside it with
// `new URL("./a.json", import.meta.url)`. `lost` is whether it does any of these with what isn't
// written out.
export function imports(text) {
  const all = [...tokens(text)];
  const paths = [];
  let lost = false;
  const is = (k, what) => all[k]?.word === what || all[k]?.sign === what;
  for (let k = 0; k < all.length; k++) {
    let at = null;
    // `a.from(x)` and `a.import(x)` are somebody's methods.
    if (is(k - 1, ".")) continue;
    if (is(k, "from") || (is(k, "import") && all[k + 1]?.said !== undefined)) {
      if (all[k + 1]?.said === undefined) continue;
      at = k + 1;
    } else if ((is(k, "import") || is(k, "require")) && is(k + 1, "(")) at = k + 2;
    else if (is(k, "new") && is(k + 1, "URL") && is(k + 2, "(")) {
      // To the bracket that closes it. One with more in it than this isn't followed.
      let ends = k + 3;
      for (let deep = 0; ends < all.length && ends < k + 200; ends++) {
        if (is(ends, "(")) deep++;
        else if (is(ends, ")") && deep-- === 0) break;
      }
      if (!is(ends, ")")) lost = true;
      else if (all.slice(ends - 6, ends).map((t) => t.word ?? t.sign ?? "").join("") === ",import.meta.url") at = k + 3;
    }
    if (at === null) continue;
    const { said } = all[at] ?? {};
    if (said === undefined || (is(at - 1, "(") && !is(at + 1, ")") && !is(at + 1, ","))) lost = true;
    else if (/^\.{1,2}\//.test(said)) paths.push(said);
  }
  return { paths, lost };
}

// What others get of a package, in a folder in the program's `.cairn/publish`. `files` and
// `scripts` are paths in the project; what a script imports by a path comes with it. `built` is
// `[path, where it is]`. Nothing else is in it, whatever lies in the project.
//
// npm is handed the folder and not an archive: of an archive it tells the registry where on this
// machine it was, which has the person's name in it, for everybody to read.
export function packed(root, { folder, files, scripts, built, package: json }) {
  const real = realpathSync.native(root);
  const own = (path, by) => {
    const at = join(real, ...path.split("/"));
    const there = lstatSync(at, { throwIfNoEntry: false });
    const says = by ? `\`${by}\` imports \`${path}\`, which` : `\`${path}\``;
    if (path.startsWith("../") || !there) throw new Error(`${says} isn't in the project`);
    if (!there.isFile() || realpathSync.native(at) !== at) throw new Error(`${says} isn't a plain file in the project`);
    if (path.split("/").some((p) => p.startsWith(".") || p === "node_modules")) throw new Error(`${says} is in a hidden folder or npm's, which no package brings`);
    return readFileSync(at);
  };
  const all = new Map([["package.json", Buffer.from(json)]]);
  for (const path of files) all.set(path, own(path));
  const unfollowed = [];
  const todo = scripts.map((path) => [posix.normalize(path)]);
  for (let one = todo.pop(); one; one = todo.pop()) {
    const [path, by] = one;
    if (all.has(path)) continue;
    const body = own(path, by);
    all.set(path, body);
    if (!/\.[cm]?[jt]s$/i.test(path)) continue;
    const { paths, lost } = imports(body.toString("utf8"));
    for (const said of paths) todo.push([posix.join(posix.dirname(path), said), path]);
    if (lost) unfollowed.push(path);
  }
  for (const [path, from] of built) all.set(path, readFileSync(from));
  const names = [...all.keys()].sort();
  const odd = names.find((path) => !sound(path));
  if (odd) throw new Error(`\`${plain(odd)}\` isn't a name that a package's file can have on every system: letters, digits, \`-\`, \`_\` and \`.\``);
  const body = gzipSync(tar(names.map((path) => [`package/${path}`, all.get(path)])));
  if (body.length > LIMITS.archive) throw new Error(`it is over ${LIMITS.archive >> 20} MB, and \`cairn add\` takes none that big`);
  // As whoever adds it unpacks it.
  const back = unpacked(body);
  if (back.size !== all.size || names.some((path) => !back.get(path)?.equals(all.get(path)))) throw new Error("its archive doesn't unpack to what was packed");
  place(root, [".cairn", dirname(folder)]);
  const to = join(root, ...folder.split("/"));
  rmSync(to, { recursive: true, force: true });
  for (const [path, text] of all) {
    const at = join(to, ...path.split("/"));
    mkdirSync(dirname(at), { recursive: true });
    writeFileSync(at, text, { flag: "wx" });
  }
  return { folder, files: names, size: body.length, unfollowed: unfollowed.sort() };
}

// A tar archive of `[path, body]`, with nothing in it of who made it or when: the same files make
// the same archive.
function tar(entries) {
  const parts = [];
  for (const [path, body] of entries) {
    const head = Buffer.alloc(512);
    // A name has 100 bytes, and the folders before it 155 more.
    const cut = path.length <= 100 ? -1 : path.indexOf("/", path.length - 101);
    if (path.length > 100 && (cut < 0 || cut > 155)) throw new Error(`\`${path}\` has too long a name`);
    const put = (text, at) => head.write(text, at, "latin1");
    put(path.slice(cut + 1), 0);
    put("0000644\0" + "0000000\0" + "0000000\0", 100);
    put(`${body.length.toString(8).padStart(11, "0")}\0` + "00000000000\0" + " ".repeat(8) + "0", 124);
    put("ustar\0" + "00", 257);
    if (cut > 0) put(path.slice(0, cut), 345);
    put(`${head.reduce((a, b) => a + b, 0).toString(8).padStart(6, "0")}\0 `, 148);
    parts.push(head, body, Buffer.alloc((512 - (body.length % 512)) % 512));
  }
  return Buffer.concat([...parts, Buffer.alloc(1024)]);
}
