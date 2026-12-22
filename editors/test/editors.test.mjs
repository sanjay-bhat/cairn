// Runs Cairn's editor files in the real editors, each with no window:
//
//   node test/editors.test.mjs [--require vim,neovim,helix,emacs]
//
// An editor that isn't installed is skipped and named, unless --require lists it. CAIRN
// is the `cairn` to use (default: the debug build); HELIX is the `hx` to use.

import { spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const editors = resolve(here, "..");
const cairn = resolve(process.env.CAIRN ?? join(editors, "..", "target", "debug", "cairn"));
if (!existsSync(cairn)) {
  console.error(`error: no cairn at ${cairn}: build it with \`cargo build -p cairn\`, or set CAIRN`);
  process.exit(2);
}
const flag = process.argv.indexOf("--require");
const required = flag > 0 ? (process.argv[flag + 1] ?? "").split(",") : [];

const work = mkdtempSync(join(tmpdir(), "cairn-editors-"));
process.on("exit", () => rmSync(work, { recursive: true, force: true }));
const PROGRAM = "record Cell(int Row, int Col);\n\n/// Twice the number.\nint Double(int n) => n * 2;\n\nint? Find(List<int> xs) {\n    return null;\n}\n\nlet total = Double(Cell(1, 2).Row);\nConsole.Print($\"sum {total}\");\n";
writeFileSync(join(work, "main.crn"), PROGRAM);

// Every program in the repository that `cairn fmt` keeps formatted: indenting one of
// them again in an editor has to change nothing. The benchmark's kept attacks are left as a
// review wrote them, since their layout can be the attack (decision 0095).
function programs(dir, out = []) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) {
      if (name !== "attacks") programs(path, out);
    } else if (name.endsWith(".crn")) out.push(path);
  }
  return out;
}
const formatted = ["examples", "tests/corpus/run", "bench", "site"].flatMap((d) => programs(join(editors, "..", d)));
writeFileSync(join(work, "programs.txt"), formatted.join("\n") + "\n");

const has = (command) => spawnSync(command, ["--version"], { stdio: "ignore" }).status === 0;
const run = (command, args, env = {}) => spawnSync(command, args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], env: { ...process.env, CAIRN: cairn, CAIRN_TEST_DIR: work, CAIRN_TEST_PROGRAMS: join(work, "programs.txt"), ...env }, timeout: 300000 });

// The tree-sitter parser as a library, where Neovim, Helix and Emacs each look for it.
let parser = null;
function buildParser() {
  if (parser !== null) return parser;
  const out = join(work, "cairn.so");
  const r = spawnSync("cc", ["-shared", "-fPIC", "-O1", "-I", join(editors, "tree-sitter-cairn", "src"), join(editors, "tree-sitter-cairn", "src", "parser.c"), "-o", out], { encoding: "utf8" });
  parser = r.status === 0 ? out : false;
  if (!parser) console.error(`the parser didn't compile:\n${r.stderr}`);
  return parser;
}

const tests = {
  vim() {
    if (!has("vim")) return null;
    // What it found comes back in a file, and a last `cquit` ends it whatever happens in
    // the script: a Vim with no terminal to talk to must never be left waiting.
    const out = join(work, "vim.out");
    const r = run("vim", ["-es", "-u", "NONE", "-i", "NONE", "-N", "-n", "--not-a-term", "--cmd", `set rtp^=${join(editors, "vim")}`, "-S", join(here, "vim.test.vim"), "-c", "cquit!"], { CAIRN_TEST_OUT: out });
    const said = existsSync(out) ? readFileSync(out, "utf8") : "vim: FAILED (the test script didn't finish)\n";
    return { ...r, stdout: said };
  },
  neovim() {
    if (!has("nvim")) return null;
    const lib = buildParser();
    if (!lib) return { status: 1, stdout: "neovim: FAILED (no parser)\n" };
    mkdirSync(join(work, "nvim", "parser"), { recursive: true });
    cpSync(lib, join(work, "nvim", "parser", "cairn.so"));
    // Its own empty settings: nothing of the user's is read or written.
    const env = { XDG_CONFIG_HOME: join(work, "xdg-config"), XDG_DATA_HOME: join(work, "xdg-data"), XDG_STATE_HOME: join(work, "xdg-state") };
    return run("nvim", ["--headless", "-u", "NONE", "--cmd", `set rtp^=${join(editors, "neovim")},${join(work, "nvim")}`, "-l", join(here, "neovim.test.lua")], env);
  },
  helix() {
    const hx = process.env.HELIX ?? "hx";
    if (!has(hx)) return null;
    const lib = buildParser();
    if (!lib) return { status: 1, stdout: "helix: FAILED (no parser)\n" };
    // A configuration directory of its own, laid out as editors/README.md says to.
    const config = join(work, "helix-config", "helix");
    mkdirSync(join(config, "runtime", "grammars"), { recursive: true });
    cpSync(join(editors, "helix", "languages.toml"), join(config, "languages.toml"));
    cpSync(join(editors, "helix", "queries"), join(config, "runtime", "queries"), { recursive: true });
    cpSync(lib, join(config, "runtime", "grammars", "cairn.so"));
    const env = { XDG_CONFIG_HOME: join(work, "helix-config"), PATH: `${dirname(cairn)}:${process.env.PATH}` };
    const r = run(hx, ["--health", "cairn"], env);
    // Helix says what it found: the server on the PATH, the parser, and queries it accepts.
    const out = (r.stdout ?? "") + (r.stderr ?? "");
    const plain = out.replace(/\x1b\[[0-9;]*m/g, "");
    const problems = [];
    if (!/Configured language servers:[\s\S]*?✓ cairn/.test(plain)) problems.push("the language server wasn't found");
    if (!/Tree-sitter parser: ✓/.test(plain)) problems.push("the parser wasn't found");
    if (!/Highlight queries: ✓/.test(plain)) problems.push("the highlight queries weren't accepted");
    const version = spawnSync(hx, ["--version"], { encoding: "utf8" }).stdout.trim();
    return problems.length
      ? { status: 1, stdout: `helix: FAILED\n  ${problems.join("\n  ")}\n${plain}` }
      : { status: 0, stdout: `helix: ${version} finds the server and the parser, and accepts the queries.\n` };
  },
  emacs() {
    const emacs = [process.env.EMACS, "emacs", "/Applications/Emacs.app/Contents/MacOS/Emacs"].find((e) => e && has(e));
    if (!emacs) return null;
    // Emacs looks for a grammar by this name, in the directory it's told.
    const grammars = join(work, "emacs-grammars");
    mkdirSync(grammars, { recursive: true });
    const lib = buildParser();
    if (lib) cpSync(lib, join(grammars, process.platform === "darwin" ? "libtree-sitter-cairn.dylib" : "libtree-sitter-cairn.so"));
    // Its own home: no settings of the user's are read, and nothing is written to theirs.
    const env = { HOME: join(work, "emacs-home"), CAIRN_TEST_GRAMMARS: grammars };
    mkdirSync(env.HOME, { recursive: true });
    return run(emacs, ["--batch", "-Q", "-l", join(here, "emacs.test.el")], env);
  },
};

let failed = 0;
for (const [name, test] of Object.entries(tests)) {
  const r = test();
  if (r === null) {
    if (required.includes(name)) {
      console.error(`${name}: FAILED: it isn't installed, and --require asked for it`);
      failed++;
    } else console.log(`${name}: skipped (it isn't installed)`);
    continue;
  }
  process.stdout.write((r.stdout ?? "").trim() + "\n");
  if (r.status !== 0) {
    if (r.stderr?.trim()) console.error(r.stderr.trim());
    if (r.error) console.error(String(r.error));
    failed++;
  }
}
process.exit(failed ? 1 : 0);
