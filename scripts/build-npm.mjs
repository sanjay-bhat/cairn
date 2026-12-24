// Assembles the `cairn-lang` package in npm/cairn-lang/ (decisions 0049 and 0086): the
// compiler built for the browser, the one the playground runs, and the module that loads it,
// beside the package's own `cli.mjs`. Nothing else goes in.
//
//   node scripts/build-npm.mjs [--version <x.y.z>]
//
// Needs Rust's WebAssembly target (`rustup target add wasm32-unknown-unknown`), as the site's
// build does. `--version` sets the package's version, which the release workflow passes, and the compiler's.

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join, posix, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const pkg = join(root, "npm/cairn-lang");
const manifest = JSON.parse(readFileSync(join(pkg, "package.json"), "utf8"));
const at = process.argv.indexOf("--version");
if (at > 0) manifest.version = process.argv[at + 1].replace(/^v/, "");
// The compiler says the package's version (`cairn --version`, and the version `cairn new`
// pins in a starter), and carries no path of the machine that built it: the folders cargo
// reads crates from and the repository's are written as `/cargo` and `/cairn` (research N,
// item 2). The site's build passes the same flags, so the two share what cargo built.
const cargoHome = process.env.CARGO_HOME ?? join(homedir(), ".cargo");
const env = {
  ...process.env,
  CARGO_BUILD_JOBS: process.env.CARGO_BUILD_JOBS ?? "4",
  RUSTFLAGS: `--remap-path-prefix=${cargoHome}=/cargo --remap-path-prefix=${root}=/cairn`,
};
if (manifest.version !== "0.0.0") env.CAIRN_VERSION = manifest.version;
execFileSync("cargo", ["build", "--quiet", "--locked", "-p", "cairn-wasm", "--target", "wasm32-unknown-unknown", "--profile", "browser"], { cwd: root, stdio: "inherit", env });
const wasm = readFileSync(join(root, "target/wasm32-unknown-unknown/browser/cairn_wasm.wasm"));
const text = wasm.toString("latin1");
for (const leak of [homedir(), cargoHome, root, "/home/", "/Users/"]) {
  if (text.includes(leak)) throw new Error(`compiler.wasm holds a path of this machine (${leak}): it isn't fit to publish`);
}
writeFileSync(join(pkg, "compiler.wasm"), wasm);
copyFileSync(join(root, "site/play/compiler.mjs"), join(pkg, "compiler.mjs"));
// The language in one page, for a person or a model with only the package: its links lead to
// the repository, since nothing they name is beside it here. (`primer.md`, for a model writing a
// program in code mode, is measured, and is kept as it is.)
const page = readFileSync(join(root, "docs/language.md"), "utf8")
  .replace(/^<!-- .*? -->\n/gm, "")
  .replace(/\]\((?!https?:)([^)#\s]+)(#[^)\s]*)?\)/g, (_, path, anchor = "") => `](https://github.com/sanjay-bhat/cairn/blob/main/${posix.join("docs", path)}${anchor})`);
writeFileSync(join(pkg, "language.md"), page);
// The licences, which go with every copy (Apache-2.0 asks it), and the crates compiled into
// compiler.wasm with theirs, read from what cargo resolved, so the list can't fall behind.
for (const f of ["LICENSE-MIT", "LICENSE-APACHE"]) copyFileSync(join(root, f), join(pkg, f));
const crates = execFileSync(
  "cargo",
  ["tree", "--locked", "-p", "cairn-wasm", "--target", "wasm32-unknown-unknown", "-e", "normal", "--prefix", "none", "--format", "{p}|{l}"],
  { cwd: root, encoding: "utf8" },
)
  .split("\n")
  .map((l) => l.replace(" (*)", "").trim())
  // The workspace's own crates, which cargo shows with their folder: `(/...)`, `(C:\\...)`.
  .filter((l) => l && !/ \((\/|[A-Za-z]:|\\)/.test(l));
const rows = [...new Set(crates)].sort().map((l) => {
  const [p, licence] = l.split("|");
  const [name, version] = p.split(" ");
  return `| ${name} | ${version.replace(/^v/, "")} | ${licence} |`;
});
writeFileSync(
  join(pkg, "THIRD-PARTY.md"),
  `# What else is in compiler.wasm\n\nThe compiler is Cairn's own (MIT OR Apache-2.0, LICENSE-MIT and LICENSE-APACHE beside this file), built with Rust's standard library (MIT OR Apache-2.0) and these crates, each under its licence:\n\n| Crate | Version | Licence |\n|---|---|---|\n${rows.join("\n")}\n`,
);
writeFileSync(join(pkg, "package.json"), JSON.stringify(manifest, null, 2) + "\n");
console.log(`npm/cairn-lang: assembled (${wasm.length} bytes of compiler, sha256 ${createHash("sha256").update(wasm).digest("hex")})`);
