// docs/quick-start.md, followed as it is written: its files saved, its commands run, and what
// they print held to what the page says (decision 0096: someone does it from the docs alone).
// The package is packed and installed as npm would, in a folder of its own, with no network.
//
//   node scripts/build-npm.mjs && node scripts/test-quick-start.mjs
import { spawnSync } from "node:child_process";
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const page = readFileSync(join(root, "docs/quick-start.md"), "utf8");
const work = mkdtempSync(join(tmpdir(), "cairn-quick-start-"));
const shell = process.platform === "win32";
const sh = (command, cwd = work) => {
  const [name, ...args] = command.split(" ");
  const r = spawnSync(name, args, { cwd, encoding: "utf8", shell, timeout: 120_000 });
  if (r.status !== 0) throw new Error(`\`${command}\` failed:\n${r.error ?? ""}${r.stdout}${r.stderr}`);
  return r.stdout;
};
let done = 0;
try {
  sh(`npm pack --ignore-scripts --pack-destination ${work}`, join(root, "npm/cairn-lang"));
  const file = readdirSync(work).find((f) => f.endsWith(".tgz"));
  // Step 1, with the release's address standing for the file just packed.
  const install = /```sh\n(mkdir inbox[\s\S]*?)```/.exec(page)?.[1] ?? "";
  if (!/^npm install --ignore-scripts https:\S+cairn-lang-0\.0\.X\.tgz$/m.test(install)) throw new Error("step 1 no longer installs the release's package");
  sh("npm init -y");
  sh("npm pkg set type=module");
  sh(`npm install --ignore-scripts --offline --no-audit --no-fund ./${file}`);
  let printed = "";
  for (const [, , info, text] of page.matchAll(/^```(\w+) ((?:file|run|output)\S*)\n([\s\S]*?)^```$/gm).map((m) => [0, 0, m[2], m[3]])) {
    if (info.startsWith("file=")) writeFileSync(join(work, info.slice(5)), text);
    else if (info === "run") for (const line of text.trim().split("\n")) printed = sh(line);
    else if (printed.trim() !== text.trim()) throw new Error(`the page says it prints:\n${text}\nand it printed:\n${printed}`);
    done += 1;
  }
  if (done !== 6) throw new Error(`the page has ${done} blocks to follow, not 6`);
  console.log(`quick start: followed to the end (${done} blocks, from a packed package)`);
} finally {
  rmSync(work, { recursive: true, force: true });
}
