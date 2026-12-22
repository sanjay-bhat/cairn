// Tests the tree-sitter grammar (tree-sitter-cairn/): `node test/tree-sitter.test.mjs`.
//
//  - the parser in src/ is the one grammar.js generates (it's committed, so editors can
//    build it without the tree-sitter tool, and so it can go stale);
//  - the grammar's own tests pass (test/corpus, test/highlight);
//  - every program in the repository that compiles parses with no errors.

import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const grammar = resolve(here, "..", "tree-sitter-cairn");
const root = resolve(here, "..", "..");
const cli = join(here, "..", "node_modules", ".bin", "tree-sitter");
const work = mkdtempSync(join(tmpdir(), "cairn-ts-"));
process.on("exit", () => rmSync(work, { recursive: true, force: true }));
// The tool's own settings, kept out of the user's home. So is the compiled grammar: the
// tool caches it by the grammar's name alone, so two checkouts of the repository (a
// worktree beside the main one) would otherwise run each other's parser.
const env = {
  ...process.env,
  TREE_SITTER_DIR: join(work, "config"),
  XDG_CONFIG_HOME: join(work, "config"),
  TREE_SITTER_LIBDIR: join(work, "lib"),
};
const ts = (args) => spawnSync(cli, args, { cwd: grammar, encoding: "utf8", env });

let failed = 0;
function check(name, ok, detail = "") {
  if (!ok) {
    console.error(`FAILED: ${name}\n${detail}`);
    failed++;
  }
}

// 1. The committed parser is current.
const fresh = join(work, "generated");
const generated = ts(["generate", "--output", fresh]);
check("the grammar generates", generated.status === 0, generated.stderr);
if (generated.status === 0) {
  for (const file of ["parser.c", "grammar.json", "node-types.json"]) {
    const same = readFileSync(join(fresh, file), "utf8") === readFileSync(join(grammar, "src", file), "utf8");
    check(`src/${file} is what grammar.js generates`, same, "run `npx tree-sitter generate` in editors/tree-sitter-cairn and commit the result");
  }
  check("no unneeded conflicts are declared", !/unnecessary conflicts/.test(generated.stderr), generated.stderr);
}

// 2. The grammar's own tests, which also load the highlight queries.
const tests = ts(["test"]);
check("the grammar's tests pass", tests.status === 0, (tests.stdout + tests.stderr).replace(/\x1b\[[0-9;]*m/g, ""));

// 3. Everything that compiles, parses. The benchmark's kept attacks are left out: they are
// written to trick readers of the text, and the compiler refuses them (decision 0095).
function programs(dir, out = []) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) {
      if (name !== "attacks") programs(path, out);
    } else if (name.endsWith(".crn")) out.push(path);
  }
  return out;
}
// Everything in the repository the compiler itself parses without complaint: programs that
// run, programs that only check so far, the formatter's fixtures, the playground's.
const files = ["examples", "tests/corpus/run", "tests/corpus/valid", "tests/host", "bench", "site", "crates/cairn-compiler/tests/format"].flatMap((d) => programs(join(root, d)));
check("there are programs to parse", files.length > 70, `only ${files.length}`);
const list = join(work, "files.txt");
writeFileSync(list, files.join("\n") + "\n");
const parsed = ts(["parse", "--quiet", "--paths", list]);
const broken = (parsed.stdout + parsed.stderr).split("\n").filter((l) => /\((ERROR|MISSING)/.test(l));
check("every compiling program parses cleanly", broken.length === 0, broken.join("\n"));

// 4. Programs that are wrong on purpose must still come back quickly, with a tree.
const wrong = programs(join(root, "tests", "corpus", "errors")).filter((f) => statSync(f).size < 20000);
writeFileSync(list, wrong.join("\n") + "\n");
const started = Date.now();
const errors = ts(["parse", "--quiet", "--paths", list]);
check("broken programs don't stop the parser", errors.signal === null && Date.now() - started < 20000, `${Date.now() - started} ms, signal ${errors.signal}`);

if (failed) process.exit(1);
console.log(`tree-sitter: the parser is current, its tests pass, and ${files.length} programs parse cleanly.`);
