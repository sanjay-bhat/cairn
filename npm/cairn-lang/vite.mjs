// `cairn-lang/vite`: the plugin for Vite and Rollup (decision 0049). Importing a `.crn`
// file builds the program it belongs to (its project, or the file alone) with the compiler
// in this package, and gives its `public` functions as the module's exports:
//
//   import { Price } from "./pricing.crn";
//
// What the program may do is granted here, by name, and nowhere else: a program that uses
// a capability the configuration doesn't grant, or binds a JavaScript module it doesn't
// list, fails the build, which names the chains of calls behind it. A listed module is
// imported by name, so the bundler resolves it as it resolves any other import.
//
//   import cairn from "cairn-lang/vite";
//   export default { plugins: [cairn({ grant: ["Net"], modules: ["canvas-confetti"] })] };
//
// It keeps `pricing.crn.d.ts`, the types TypeScript reads for the import, beside each file
// that is imported, so they can't fall behind the program (`types` in the configuration).

import { createHash } from "node:crypto";
import { existsSync, lstatSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { basename, dirname, isAbsolute, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { loadCompiler } from "./compiler.mjs";
import { installed, projectAbove, projectWhole, realPath, reallyWithin, within } from "./project.mjs";

const here = dirname(fileURLToPath(import.meta.url));
// The loader each program runs with, as a module of its own, and the prefix the dev server
// hands a program's WebAssembly out under.
const LOADER = "\0cairn-loader:";
// A project's program, built once however many of its files are imported, by its folder:
// each file of the project is a module that gives what this one does (research N, item 6).
const PROJECT = "\0cairn-project:";
const SERVED = "/@cairn/";
// Stands for a file's name in the types of a program, which each file imported from it has
// a copy of; and how every file of types that Cairn wrote starts.
const NAME = "%FILE%";
const WRITTEN = "// Written by `cairn` from ";
// Node's own modules are imported only where the program finds that it runs in Node. Written
// out, a bundler making a page would follow each and warn that a browser has none, so they are
// named in a way it leaves alone.
const NODE = /\bimport\("node:([a-z/_]+)"\)/g;
const inNode = (code) => code.replace(NODE, 'import(/* @vite-ignore */ ["node", "$1"].join(":"))');
const CAPABILITY = /^[A-Z][A-Za-z0-9]*(\.[A-Z][A-Za-z0-9]*)*$/;

// The file a package installed in `dir` gives an `import` of its name: its `exports` for
// `.` (by `import`, then `module`, `default`, `node` and `require`), else `module`, else
// `main`. Used only when the bundler resolves nothing itself (Rollup with no resolver).
function entry(dir) {
  const pkg = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
  let e = pkg.exports;
  if (e && typeof e === "object" && !Array.isArray(e) && Object.keys(e).some((k) => k.startsWith("."))) e = e["."];
  const pick = (x) =>
    typeof x === "string" ? x
    : Array.isArray(x) ? x.map(pick).find(Boolean)
    : x && typeof x === "object" ? pick(x.import ?? x.module ?? x.default ?? x.node ?? x.require)
    : undefined;
  const path = resolve(dir, pick(e) ?? pkg.module ?? pkg.main ?? "index.js");
  if (!within(dir, path)) throw new Error(`${dir}/package.json points outside the package`);
  return path;
}

// The nearest copy of the package `name` at or above `start`, as Node and a bundler find
// one from there: the folder, or null.
function nearest(start, name) {
  for (let dir = resolve(start); ; dir = dirname(dir)) {
    const at = join(dir, "node_modules", ...name.split("/"));
    if (existsSync(join(at, "package.json"))) return at;
    if (dirname(dir) === dir) return null;
  }
}

function names(list, what, test) {
  if (list === undefined) return [];
  if (!Array.isArray(list) || !list.every((n) => typeof n === "string" && test(n))) {
    throw new TypeError(`cairn-lang/vite: \`${what}\` is a list of names, like ${what === "grant" ? '["Net", "Fs.Read(./data)"]' : '["canvas-confetti"]'}`);
  }
  return [...new Set(list)];
}

// What `cairn(...)` may be told. Anything else is refused (decision 0143): `tpyes: "check"`
// wrote the types, in a build that was to fail where they are behind.
const OPTIONS = ["grant", "modules", "types"];

export default function cairn(options = {}) {
  for (const key of Reflect.ownKeys(Object(options))) {
    if (!OPTIONS.includes(key)) throw new TypeError(`cairn-lang/vite: there is no option \`${String(key)}\`: the plugin takes \`grant\`, \`modules\` and \`types\``);
  }
  const grant = names(options.grant, "grant", (n) => CAPABILITY.test(n) || /^(Net|Env)\([^()\s]+\)$/.test(n) || /^Fs(\.Read|\.Write)?\([^]+\)$/.test(n));
  const modules = names(options.modules, "modules", (n) => n.length > 0);
  const types = options.types ?? "write";
  if (types !== "write" && types !== "check" && types !== false) {
    throw new TypeError('cairn-lang/vite: `types` is "write", "check" or false');
  }
  let compiler;
  const compile = async () => (compiler ??= await loadCompiler(readFileSync(join(here, "compiler.wasm"))));
  // Each program's loader, by the hash of its module; and, under Vite's dev server, the
  // module itself, which the server hands out.
  const loaders = new Map();
  const served = new Map();
  // For each built `.crn` file, the npm packages its program imports and the project root
  // they are installed under.
  const packages = new Map();
  // For each project, its program's types and the files of it that have been imported.
  const projects = new Map();
  let serving = false;
  // Paths in messages are written from the build's root: Vite's, or where Rollup runs.
  let base = process.cwd();

  // Keeps the types beside `id` as `text` has them. A build that can't (or is told only to
  // check) fails: types that are behind would let a wrong call through. While a server or a
  // watch runs, it says so and goes on.
  const keep = (self, id, shown, text) => {
    if (types === false) return;
    const path = `${id}.d.ts`;
    // Writing to a link writes where it leads, which may be anybody's file.
    if (lstatSync(path, { throwIfNoEntry: false })?.isSymbolicLink()) {
      return (serving || self.meta?.watchMode ? self.warn : self.error).call(self, `${shown(path)} is a link, so it is left as it is, and nothing holds it to the program\nhelp: put a file in its place, or set \`types: false\` in the plugin's configuration`);
    }
    const now = text.replace(NAME, () => basename(id));
    const there = existsSync(path) ? readFileSync(path, "utf8") : null;
    // A checkout on Windows may have given it other line endings.
    if (there?.replaceAll("\r\n", "\n") === now) return;
    const say = (why) => (serving || self.meta?.watchMode ? self.warn(why) : self.error(why));
    if (there !== null && !there.startsWith(WRITTEN)) {
      return say(`${shown(path)} wasn't written by \`cairn\`, so it is left as it is, and nothing holds it to the program\nhelp: move it away and the plugin writes one, or set \`types: false\` in the plugin's configuration to keep your own`);
    }
    const behind = `${shown(path)} ${there === null ? "doesn't exist" : "is out of date"}`;
    if (types === "check") return say(`${behind}\nhelp: run \`npx --no-install cairn types ${shown(id)}\``);
    try {
      writeFileSync(path, now);
    } catch (e) {
      return say(`${behind}, and can't be written: ${e.message}`);
    }
    // `tsc && vite build` has read the old ones by now.
    if (there !== null && !serving && !self.meta?.watchMode) {
      self.warn(`${shown(path)} was out of date and is written anew: check your TypeScript again`);
    }
  };

  return {
    name: "cairn",
    enforce: "pre",

    configResolved(config) {
      base = config.root;
    },

    configureServer(server) {
      serving = true;
      server.middlewares.use((req, res, next) => {
        const wasm = req.url?.startsWith(SERVED) ? served.get(req.url.slice(SERVED.length)) : undefined;
        if (!wasm) return next();
        res.setHeader("Content-Type", "application/wasm");
        res.end(wasm);
      });
    },

    async resolveId(source, importer) {
      if (source.startsWith(LOADER) || source.startsWith(PROJECT)) return source;
      // A pinned npm package: as the bundler resolves it, or else the package itself, as
      // npm installed it under the project.
      const pinned = importer && packages.get(importer);
      if (pinned?.names.includes(source)) {
        // The copy the pin was checked against is the project's own. A bundler resolves
        // this module's imports from its own root, which in a repository of several
        // packages can hold another copy: one nothing checked. Its answer is taken only
        // when it is the project's copy, or made from it (Vite's dev server bundles a
        // dependency ahead of time, from the copy nearest its root).
        const ours = join(pinned.root, "node_modules", ...source.split("/"));
        const found = await this.resolve(source, importer, { skipSelf: true });
        if (found && !found.external) {
          const real = (p) => {
            try {
              return realPath(p);
            } catch {
              return resolve(p);
            }
          };
          const said = (p) => relative(real(base), real(p)).split("\\").join("/");
          const file = found.id.replace(/^\0+/, "").replace(/[?#].*$/, "");
          const theirs = nearest(base, source);
          const fromOurs = existsSync(file) && reallyWithin(ours, file);
          const madeFromOurs = theirs !== null && real(theirs) === real(ours);
          if (!fromOurs && !madeFromOurs) {
            this.error(`the npm package \`${source}\` would be bundled from ${said(theirs ?? file)}, and ${said(join(pinned.root, "cairn.toml"))} pins the copy at ${said(ours)}: nothing has checked the other one. Build from the project's own folder, or keep one copy`);
          }
          return found;
        }
        return entry(ours);
      }
      if (!source.endsWith(".crn")) return null;
      const path = isAbsolute(source) ? source : resolve(importer ? dirname(importer) : process.cwd(), source);
      return existsSync(path) ? path : null;
    },

    async load(id, loadOptions) {
      if (id.startsWith(LOADER)) return loaders.get(id.slice(LOADER.length)) ?? null;
      const isProject = id.startsWith(PROJECT);
      if (!isProject && !id.endsWith(".crn")) return null;
      // As real paths, so a folder reached through a link (macOS's `/var`) still reads short.
      const real = (p) => {
        try {
          return realpathSync(p);
        } catch {
          return p;
        }
      };
      const shown = (p) => relative(real(base), real(p)).split("\\").join("/");
      // The program the file belongs to: the project above it if it is under the project's
      // `src` or `tests`, else the file alone. Every file read is watched.
      const root = isProject ? id.slice(PROJECT.length) : projectAbove(id);
      const inside = isProject || (root && ["src", "tests"].some((top) => within(join(root, top), id)));
      // A file of a project: the project's one program, under the file's name.
      if (inside && !isProject) {
        const known = projects.get(root) ?? { files: new Set() };
        projects.set(root, known);
        known.files.add(id);
        // Imported after the program was built: its types are at hand.
        if (known.types !== undefined) keep(this, id, shown, known.types);
        return `// ${shown(id)}, a file of the project ${shown(join(root, "cairn.toml"))}: its program is built once.\nexport * from ${JSON.stringify(PROJECT + root)};\n`;
      }
      const named = isProject ? join(root, "cairn.toml") : id;
      let request;
      if (inside) {
        const p = await projectWhole(root, (f) => f, await compile());
        // Paths as the messages show them: from where the build runs.
        for (const one of [p, ...p.packages]) {
          this.addWatchFile(one.shown);
          one.shown = shown(one.shown);
          for (const f of one.files) {
            this.addWatchFile(f.path);
            f.path = shown(f.path);
            f.folder = shown(f.folder);
          }
        }
        for (const f of p.migrations) {
          this.addWatchFile(f.path);
          f.path = shown(f.path);
        }
        // Its pinned npm modules, held to what npm installed (decision 0068).
        Object.assign(p, await installed(root, p.manifest, await compile()));
        this.addWatchFile(join(root, "package-lock.json"));
        if (p.cairnLock !== undefined) this.addWatchFile(join(root, "cairn.lock"));
        request = { project: p, pins: true };
      } else {
        this.addWatchFile(id);
        request = { file: { path: shown(id), text: readFileSync(id, "utf8") } };
      }
      const reply = await (await compile()).request({ command: "build", bundle: true, source: NAME, grant, ...request });
      if (!reply.ok) this.error(reply.stderr.trimEnd());
      if (reply.stderr) this.warn(reply.stderr.trimEnd());
      if (reply.refused) this.error(reply.refused.trimEnd());
      // An `extern` binds only what the configuration lists: nothing is found because it
      // happens to be installed (decision 0048).
      const unlisted = reply.binds.filter((m) => !modules.includes(m));
      if (unlisted.length > 0) {
        const all = [...modules, ...unlisted].map((m) => JSON.stringify(m)).join(", ");
        this.error(
          `this program binds the JavaScript module${unlisted.length === 1 ? "" : "s"} ${unlisted.map((m) => `\`${m}\``).join(", ")}, which the build's configuration doesn't list\nhelp: list ${unlisted.length === 1 ? "it" : "them"} in the plugin's configuration: \`cairn({ modules: [${all}] })\``,
        );
      }
      if (inside) {
        const known = projects.get(root) ?? { files: new Set() };
        projects.set(root, known);
        known.types = reply.importTypes;
        for (const f of known.files) keep(this, f, shown, reply.importTypes);
      } else {
        keep(this, id, shown, reply.importTypes);
      }
      const hash = createHash("sha256").update(reply.wasm).digest("hex").slice(0, 16);
      loaders.set(hash, inNode(reply.loader));
      // Where the module is: for code run on a server (Vite's `ssr`), written into the code,
      // since a server build emits no assets and would look for it from the site's root;
      // under the dev server, handed out from memory; in a build, a file of the output.
      let bytes;
      let url;
      if (loadOptions?.ssr) {
        bytes = `Uint8Array.from(atob(${JSON.stringify(Buffer.from(reply.wasm).toString("base64"))}), (c) => c.charCodeAt(0))`;
      } else {
        // Given through a name: Vite takes `new URL("...", import.meta.url)` with a string
        // in it for a file of the project, which this isn't.
        if (serving) {
          served.set(`${hash}.wasm`, reply.wasm);
          url = JSON.stringify(`${SERVED}${hash}.wasm`);
        } else {
          const ref = this.emitFile({ type: "asset", name: `${reply.name}.wasm`, source: reply.wasm });
          url = `import.meta.ROLLUP_FILE_URL_${ref}`;
        }
        bytes = `await cairnBytes(new URL(cairnUrl, import.meta.url))`;
      }
      // A project's `cairn.toml` says where each of its modules is: a file of the project is
      // imported from there, anything else by its name, which the bundler resolves.
      const where = (m) => {
        // A package's own are files of its folder (decision 0146).
        const [, from, , folder = root] = (inside && reply.modules?.find(([n]) => n === m)) || [];
        if (from === undefined || !from.startsWith("./")) return from ?? m;
        const path = resolve(folder, from);
        if (!within(resolve(folder), path) || !existsSync(path)) this.error(`can't read the module \`${m}\` at ${shown(path)}, where ${shown(join(folder, "cairn.toml"))} says it is`);
        // A link out of the project is outside it, as the native command holds.
        if (!reallyWithin(folder, path)) this.error(`the module \`${m}\` is outside the ${folder === root ? "project" : "package"}: ${shown(path)} is a link to a file that isn't in it`);
        return path;
      };
      const bound = reply.binds.map((m, i) => `import * as cairnModule${i} from ${JSON.stringify(where(m))};`);
      if (inside) packages.set(id, { root, names: (reply.modules ?? []).filter(([, , npm]) => npm).map(([, from]) => from) });
      const given = reply.binds.map((m, i) => `${JSON.stringify(m)}: cairnModule${i}`);
      return [
        `// Built by cairn-lang/vite from ${shown(named)}.`,
        `import { instantiate as cairnInstantiate } from ${JSON.stringify(LOADER + hash)};`,
        ...bound,
        ...(url === undefined ? [] : [`const cairnUrl = ${url};`]),
        `async function cairnBytes(url) {`,
        inNode(`  if (url.protocol === "file:") return (await import("node:fs/promises")).readFile(url);`),
        `  const response = await fetch(url);`,
        `  if (!response.ok) throw new Error(\`couldn't fetch the Cairn module at \${url}: \${response.status}\`);`,
        `  return new Uint8Array(await response.arrayBuffer());`,
        `}`,
        `const { functions: cairnFunctions, call: cairnCall, output: cairnOutput } = await cairnInstantiate({ bytes: ${bytes}, grant: ${JSON.stringify(grant)}, modules: { ${given.join(", ")} } });`,
        // The import is ready when the program's own statements have finished (decision
        // 0049): they give its top-level values what the functions read (decision 0119).
        // One that serves never finishes them: it is started, not imported.
        ...(reply.runs && !reply.uses.includes("Serve") ? [`try { await cairnCall("main"); } finally { cairnOutput.flush(); }`] : []),
        // Each under a name of this module's own, exported as the function's: a function
        // may be named as this module's own names are, or as a word JavaScript keeps.
        ...reply.exports.map((n, i) => `const cairnExport${i} = cairnFunctions[${JSON.stringify(n)}];`),
        `export { ${reply.exports.map((n, i) => `cairnExport${i} as ${n}`).join(", ")} };`,
        ``,
      ].join("\n");
    },
  };
}
