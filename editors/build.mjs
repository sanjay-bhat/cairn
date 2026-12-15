// Writes the copies of shared files that each editor's package needs, from the one place
// each is kept:
//
//   node build.mjs           write them
//   node build.mjs --check   fail if any is out of date (CI runs this)
//
// The TextMate grammar is kept in textmate/, the tree-sitter queries in
// tree-sitter-cairn/queries/. Editors that use tree-sitter agree on the grammar and
// disagree on what the colours are called, so Helix's copy is the same file with its names.

import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const read = (path) => readFileSync(join(here, path), "utf8");
const check = process.argv.includes("--check");

// Helix's names for what tree-sitter's own tools and Neovim call these.
const HELIX = [
  ["@comment.documentation", "@comment.line.documentation"],
  ["@number", "@constant.numeric"],
  ["@boolean", "@constant.builtin.boolean"],
  ["@string.escape", "@constant.character.escape"],
  ["@string.special", "@string.special.symbol"],
  ["@property", "@variable.other.member"],
  ["@module", "@namespace"],
  ["@keyword.modifier", "@keyword.storage.modifier"],
];
// Zed's, where they differ.
const ZED = [
  ["@comment.documentation", "@comment.doc"],
  ["@keyword.modifier", "@keyword"],
  ["@module", "@type"],
  ["@variable.builtin", "@variable.special"],
  ["@function.builtin", "@function"],
  ["@constant.builtin", "@constant"],
];

function renamed(text, names, editor) {
  let out = text.replace(/^; Highlighting for Cairn\..*\n.*\n/, `; Highlighting for Cairn, with ${editor}'s names for the colours.\n; Written by editors/build.mjs from tree-sitter-cairn/queries/highlights.scm: change that file, not this one.\n`);
  // Longest first, so `@string.escape` isn't caught by a rule for `@string`.
  for (const [from, to] of [...names].sort((a, b) => b[0].length - a[0].length)) {
    // Every character a pattern reads specially is escaped, not only the two names hold.
    out = out.replace(new RegExp(from.replace(/[.*+?^${}()|[\]\\@]/g, "\\$&") + "(?![\\w.])", "g"), to);
  }
  return out;
}

const highlights = read("tree-sitter-cairn/queries/highlights.scm");
const generated = "; Written by editors/build.mjs from tree-sitter-cairn/queries/highlights.scm: change that file, not this one.\n";
const files = {
  "vscode/syntaxes/cairn.tmLanguage.json": read("textmate/cairn.tmLanguage.json"),
  // The extension is packaged on its own, so it carries the licences with it.
  "vscode/LICENSE-MIT": read("../LICENSE-MIT"),
  "vscode/LICENSE-APACHE": read("../LICENSE-APACHE"),
  "neovim/queries/cairn/highlights.scm": generated + highlights,
  "helix/queries/cairn/highlights.scm": renamed(highlights, HELIX, "Helix"),
  "zed/languages/cairn/highlights.scm": renamed(highlights, ZED, "Zed"),
};

let stale = 0;
for (const [path, text] of Object.entries(files)) {
  const full = join(here, path);
  const current = existsSync(full) ? readFileSync(full, "utf8") : null;
  if (current === text) continue;
  if (check) {
    console.error(`out of date: editors/${path} (run \`node editors/build.mjs\`)`);
    stale++;
  } else {
    mkdirSync(dirname(full), { recursive: true });
    writeFileSync(full, text);
    console.log(`wrote editors/${path}`);
  }
}
if (stale) process.exit(1);
if (check) console.log("editors: the generated copies are up to date.");
