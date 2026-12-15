// Assembles the `cairn-lang` package in npm/cairn-lang/ (decisions 0049 and 0086): the
// compiler built for the browser, the one the playground runs, and the module that loads it,
// beside the package's own `cli.mjs`. Nothing else goes in.
//
//   node scripts/build-npm.mjs [--version <x.y.z>]
//
// Needs Rust's WebAssembly target (`rustup target add wasm32-unknown-unknown`), as the site's
// build does. `--version` sets the package's version, which the release workflow passes.

import { execFileSync } from "node:child_process";
import { copyFileSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const pkg = join(root, "npm/cairn-lang");
execFileSync("cargo", ["build", "--quiet", "--locked", "-p", "cairn-wasm", "--target", "wasm32-unknown-unknown", "--profile", "browser"], {
  cwd: root,
  stdio: "inherit",
  env: { ...process.env, CARGO_BUILD_JOBS: process.env.CARGO_BUILD_JOBS ?? "4" },
});
copyFileSync(join(root, "target/wasm32-unknown-unknown/browser/cairn_wasm.wasm"), join(pkg, "compiler.wasm"));
copyFileSync(join(root, "site/play/compiler.mjs"), join(pkg, "compiler.mjs"));
const at = process.argv.indexOf("--version");
if (at > 0) {
  const manifest = JSON.parse(readFileSync(join(pkg, "package.json"), "utf8"));
  manifest.version = process.argv[at + 1].replace(/^v/, "");
  writeFileSync(join(pkg, "package.json"), JSON.stringify(manifest, null, 2) + "\n");
}
console.log(`npm/cairn-lang: assembled (${readFileSync(join(pkg, "compiler.wasm")).length} bytes of compiler)`);
