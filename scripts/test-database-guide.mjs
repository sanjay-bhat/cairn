// docs/database.md followed as it is written, from an empty folder to a service that is
// migrated, backed up and deployed (decision 0113): its files saved, its commands run by a
// shell, and what they print held to what the page says. The package is packed and installed
// as npm would, with no network; only step 1's own install is read and not run.
//
// A block's tag says what to do with it: `file=` to save it, `above=` to put it over the line
// with the last `_` of a file, `run` and `fails` to run it, `output` for what that printed,
// `serve` to leave it running. A comment that starts with `stop` stops that.
//
//   node scripts/build-npm.mjs && node scripts/test-database-guide.mjs
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const page = readFileSync(join(root, "docs/database.md"), "utf8");
const work = mkdtempSync(join(tmpdir(), "cairn-database-guide-"));
const at = join(work, "lent");
mkdirSync(at);
const sh = (text, cwd = at) => {
  const r = spawnSync("/bin/sh", ["-e", "-c", text], { cwd, encoding: "utf8", timeout: 120_000 });
  if (r.error) throw r.error;
  return { code: r.status, said: r.stdout + r.stderr };
};
const must = (text, cwd) => {
  const r = sh(text, cwd);
  if (r.code !== 0) throw new Error(`\`${text.trim()}\` failed:\n${r.said}`);
  return r.said;
};
// A copy is named by the time it was made.
const timeless = (text) => text.trimEnd().replace(/\d{8}T\d{6}-\d{3}Z/g, "<time>");

let server;
const serve = async (text) => {
  // Its last line is what is left running; whatever is before it is done first.
  const lines = text.trim().split("\n");
  if (lines.length > 1) must(lines.slice(0, -1).join("\n"));
  const child = spawn("/bin/sh", ["-c", `exec ${lines.at(-1)}`], { cwd: at, detached: true, stdio: ["ignore", "ignore", "pipe"] });
  const ended = new Promise((resolve) => child.on("exit", resolve));
  server = { stop: () => (process.kill(-child.pid, "SIGINT"), ended) };
  let err = "";
  await new Promise((resolve, reject) => {
    child.stderr.on("data", (d) => (err += d).includes('"http.listening"') && resolve());
    ended.then(() => reject(new Error(`the service ended before it listened:\n${err}`)));
  });
};
const stop = async () => {
  const was = server;
  server = undefined;
  await was?.stop();
};

let blocks = 0;
try {
  must(`npm pack --ignore-scripts --pack-destination ${work}`, join(root, "npm/cairn-lang"));
  const file = readdirSync(work).find((f) => f.endsWith(".tgz"));
  if (file === undefined) throw new Error("npm packed nothing");
  if (!/^```sh\nmkdir lent && cd lent\nnpm init -y\nnpm install --ignore-scripts cairn-lang\n```$/m.test(page)) throw new Error("step 1 no longer installs `cairn-lang` from npm");
  // No command may fetch the stranger's `cairn` when step 1 failed (review of 22 December 2026).
  if (/^npx (?!--no-install )/m.test(page)) throw new Error("an `npx` on the page could install another package");
  // Every block of commands is one this follows, but for step 1's.
  const untagged = [...page.matchAll(/^```(?:sh|js|cairn|sql|toml)$/gm)].length;
  if (untagged !== 1) throw new Error(`${untagged} blocks of the page have no tag, so nothing here tries them`);
  must("npm init -y");
  // Its name is an argument, never part of what a shell reads.
  const got = spawnSync("npm", ["install", "--ignore-scripts", "--offline", "--no-audit", "--no-fund", join(work, file)], { cwd: at, encoding: "utf8", timeout: 120_000 });
  if (got.error) throw got.error;
  if (got.status !== 0) throw new Error(`the package couldn't be installed:\n${got.stdout}${got.stderr}`);

  let printed = "";
  const ran = [];
  for (const [, info, text] of page.matchAll(/^```\w+ (\S+)\n([\s\S]*?)^```$|^<!-- (stop): .* -->$/gm).map(([, info, text, mark]) => [0, info ?? mark, text])) {
    blocks += 1;
    const [what, path] = info.split("=");
    if (what === "file") {
      mkdirSync(dirname(join(at, path)), { recursive: true });
      writeFileSync(join(at, path), text);
    } else if (what === "above") {
      const lines = readFileSync(join(at, path), "utf8").split("\n");
      const line = lines.findLastIndex((l) => l.trimStart().startsWith("_"));
      if (line < 0) throw new Error(`${path} has no line that starts with \`_\``);
      lines.splice(line, 0, text.trimEnd());
      writeFileSync(join(at, path), lines.join("\n"));
    } else if (what === "run") {
      printed = must(text);
      ran.push(printed);
    } else if (what === "fails") {
      const r = sh(text);
      if (r.code === 0) throw new Error(`the page says this fails, and it didn't:\n${text}${r.said}`);
      printed = r.said;
      ran.push(printed);
    } else if (what === "output") {
      if (timeless(printed) !== timeless(text)) throw new Error(`the page says it prints:\n${text}\nand it printed:\n${printed}`);
    } else if (what === "serve") {
      await stop();
      await serve(text);
    } else if (what === "stop") await stop();
    else throw new Error(`a block's tag is \`${info}\`, which nothing here knows`);
  }
  if (blocks !== 51) throw new Error(`the page has ${blocks} blocks to follow, not 51`);
  if (!ran.some((r) => /1 test: all passed\./.test(r))) throw new Error("step 5's test wasn't run");
  if (!ran.some((r) => /error\[C0310\]: `history` has no column `who`\n +--> src\/returns\.crn/.test(r))) throw new Error("step 10's `cairn check` doesn't say what the page says of it");
  if (!ran.some((r) => r.match(/error\[C0319\]/g)?.length === 3 && /Checked 5 files: 3 errors\./.test(r))) throw new Error("step 14's `cairn check` doesn't say what the page says of it");

  // What the page says between its blocks. It remembers, and both things that were lent are as
  // they were left; and the tests written along the way pass.
  const things = JSON.parse(must("curl -s http://127.0.0.1:8432/things"));
  if (JSON.stringify(things) !== `[{"name":"Drill"},{"name":"Good scissors"},{"name":"Ladder","who":"Bo'); drop table loans; --"}]`) throw new Error(`after it all, it has:\n${JSON.stringify(things)}`);
  await stop();
  if (!/2 tests: all passed\./.test(must("npx --no-install cairn test"))) throw new Error("the page's two tests don't pass");
  // Nothing of the database's is git's to keep, and all of the project is.
  must("git init -q");
  const kept = must("git ls-files --others --exclude-standard").trim().split("\n").sort();
  if (kept.some((f) => f.startsWith("data/") || f.startsWith("node_modules/"))) throw new Error(`git would keep ${kept.join(", ")}`);
  for (const f of ["db/0001-things.sql", "db/0002-history.sql", "src/main.crn"]) if (!kept.includes(f)) throw new Error(`git wouldn't keep ${f}`);
  if (!existsSync(join(at, "data/lent.db.backup-monday"))) throw new Error("the backup isn't there");
  console.log(`the database guide: followed to the end (${blocks} blocks, from a packed package)`);
} finally {
  await stop();
  rmSync(work, { recursive: true, force: true });
}
