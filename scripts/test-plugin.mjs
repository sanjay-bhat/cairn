// Tests `cairn-lang/vite` (decision 0049) in the bundlers it is for, pinned in
// tests/hosts: Rollup's build and watch, and Vite's build for a server and for a page, and
// its dev server, for a server and for a page in Chromium. Every way gives the fixtures'
// functions (tests/plugin) the same answers; a build that doesn't grant a capability the
// program uses fails naming the chain of calls, and one that doesn't list a module it binds
// fails naming the module.
//
//   node scripts/build-npm.mjs && node scripts/test-plugin.mjs

import { spawnSync } from "node:child_process";
import { chmodSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { extname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const root = resolve(import.meta.dirname, "..");
const hosts = join(root, "tests/hosts/node_modules");
const from = (p) => import(pathToFileURL(p).href);
const { default: cairn } = await from(join(root, "npm/cairn-lang/vite.mjs"));
const rollup = await from(join(hosts, "rollup/dist/es/rollup.js"));
const vite = await from(join(hosts, "vite/dist/node/index.js"));

const EXPECTED = "240 | hello, vite | $12.34 | 3 | 42 | 13 | 35 | *pin* | one program | 600 1 2";
const config = { grant: ["Clock", "Ffi"], modules: ["./burst.mjs", "burst", "sparkle"] };
const bad = [];
let passed = 0;
const expect = (what, got, want) => {
  if (got === want) passed++;
  else bad.push(`${what}\n    expected ${JSON.stringify(want)}\n    got      ${JSON.stringify(got)}`);
};
const expectError = async (what, run, ...parts) => {
  try {
    await run();
    bad.push(`${what}: built, and shouldn't have`);
  } catch (e) {
    const said = String(e?.message ?? e);
    const missing = parts.filter((p) => !said.includes(p));
    if (missing.length === 0) passed++;
    else bad.push(`${what}: the error doesn't say ${missing.map((m) => JSON.stringify(m)).join(", ")}\n    it said: ${said.split("\n").join("\n            ")}`);
  }
};

const top = mkdtempSync(join(tmpdir(), "cairn-plugin-"));
const work = join(top, "app");
const node = (file) => spawnSync(process.execPath, [file], { encoding: "utf8" });
try {
  cpSync(join(root, "tests/plugin"), work, { recursive: true });
  // The project also binds an npm package, pinned (decision 0068) and installed here as npm
  // would install it: node_modules isn't kept in the repository.
  const HASH = `sha512-${"A".repeat(86)}==`;
  writeFileSync(join(work, "shop/cairn.toml"), readFileSync(join(work, "shop/cairn.toml"), "utf8") + `"sparkle" = { npm = "fake-sparkle", version = "2.0.1", integrity = "${HASH}" }\n`);
  writeFileSync(join(work, "shop/src/sparkle.crn"), '[Js("Sparkle", module: "sparkle")]\nextern string Sparkle(string s) uses Ffi;\n\npublic string Shine(string s) uses Ffi => Sparkle(s);\n');
  writeFileSync(join(work, "shop/package-lock.json"), JSON.stringify({ lockfileVersion: 3, packages: { "": {}, "node_modules/fake-sparkle": { version: "2.0.1", integrity: HASH } } }));
  mkdirSync(join(work, "shop/node_modules/fake-sparkle"), { recursive: true });
  writeFileSync(join(work, "shop/node_modules/fake-sparkle/package.json"), '{"name":"fake-sparkle","version":"2.0.1","type":"module","exports":"./index.js"}');
  writeFileSync(join(work, "shop/node_modules/fake-sparkle/index.js"), "export const Sparkle = (s) => `*${s}*`;\n");
  // Rollup writes paths in its messages from where it runs.
  process.chdir(work);
  // What every way runs: the fixtures' functions, one answer each.
  writeFileSync(
    join(work, "app.mjs"),
    `import { Total, Hello } from "./pricing.crn";
import { Format, Orders, Quintuple, Shine } from "./shop/src/money.crn";
import { Format as AlsoFormat } from "./shop/src/orders/count.crn";
import { Answer } from "./waits.crn";
import { Party } from "./party.crn";
import { Asked, Price } from "./rates.crn";
export const answer = async () =>
  [Total([{ Name: "pen", Cents: 120, Qty: 2 }]), Hello("vite"), Format(1234), Orders.Count([1, 2, 3]), await Answer(), Party(4), Quintuple(7), Shine("pin"), Format === AlsoFormat ? "one program" : "two programs", [Price(2), Asked(), Asked()].join(" ")].join(" | ");
`,
  );
  writeFileSync(join(work, "main.mjs"), `import { answer } from "./app.mjs";\nconsole.log(await answer());\n`);
  writeFileSync(join(work, "page.mjs"), `import { answer } from "./app.mjs";\ndocument.body.textContent = await answer().catch((e) => \`failed: \${e}\`);\n`);
  writeFileSync(join(work, "index.html"), `<!doctype html><meta charset="utf-8"><title>cairn</title><script type="module" src="./page.mjs"></script>\n`);
  const quiet = { onwarn() {}, external: [/^node:/] };

  // Rollup: a build, run with Node.
  const bundle = await rollup.rollup({ input: join(work, "main.mjs"), plugins: [cairn(config)], ...quiet });
  await bundle.write({ dir: join(work, "rollup"), format: "es" });
  await bundle.close();
  expect("rollup, run with Node", node(join(work, "rollup/main.js")).stdout.trim(), EXPECTED);

  // The program's own statements run as it is imported: what they print is printed, once,
  // and a panic in them fails the import.
  writeFileSync(join(work, "speaks.crn"), 'Console.Write("read");\nConsole.Print("y");\nlet Half = 21;\npublic int Whole() => Half * 2;\n');
  writeFileSync(join(work, "breaks.crn"), 'let xs = [1];\nlet Third = xs[2];\npublic int Get() => Third;\n');
  writeFileSync(join(work, "both.mjs"), 'import { Whole } from "./speaks.crn";\nconsole.log(Whole());\nconsole.log(await import("./breaks.crn").then((m) => m.Get(), (e) => String(e.message).split("\\n")[0]));\n');
  const spoken = await rollup.rollup({ input: join(work, "both.mjs"), plugins: [cairn({ types: false })], ...quiet });
  await spoken.write({ dir: join(work, "spoken"), format: "es" });
  await spoken.close();
  expect("a program's own statements, as it is imported", node(join(work, "spoken/both.js")).stdout.trim().split("\n").slice(0, 2).join(" "), "ready 42");
  expect("a panic in them", /index|range|2/.test(node(join(work, "spoken/both.js")).stdout.trim().split("\n")[2] ?? ""), true);

  // Files, in the folder a bundle for a server is granted (decision 0132), from where it runs.
  mkdirSync(join(work, "data"), { recursive: true });
  writeFileSync(join(work, "data/a.txt"), "from a file");
  writeFileSync(join(work, "reads.crn"), 'using Std.Fs;\n\npublic async string Read(string path) uses Fs.Read => $"{await Fs.ReadText(path)}";\n');
  writeFileSync(join(work, "reader.mjs"), 'import { Read } from "./reads.crn";\nconsole.log(await Read("data/a.txt"), (await Read("reads.crn")).slice(0, 12));\n');
  const reads = await rollup.rollup({ input: join(work, "reader.mjs"), plugins: [cairn({ types: false, grant: ["Fs.Read(./data)"] })], ...quiet });
  await reads.write({ dir: join(work, "reads"), format: "es" });
  await reads.close();
  expect("a file, read by a bundle", spawnSync(process.execPath, [join(work, "reads/reader.js")], { cwd: work, encoding: "utf8" }).stdout.trim(), 'Ok("from a file") Err(Refused(');

  // What isn't granted or listed stops the build, saying where it is needed.
  await expectError(
    "rollup without Clock",
    () => rollup.rollup({ input: join(work, "waits.crn"), plugins: [cairn({ grant: ["Ffi"] })], ...quiet }),
    "this program uses `Clock`, which the build doesn't grant",
    "Pause (waits.crn:4) uses Clock",
    "← Slowly (waits.crn:8)",
    "← Answer (waits.crn:13)",
    'cairn({ grant: ["Ffi", "Clock"] })',
  );
  await expectError(
    "rollup without the module",
    () => rollup.rollup({ input: join(work, "party.crn"), plugins: [cairn({ grant: ["Ffi"] })], ...quiet }),
    "binds the JavaScript module `./burst.mjs`, which the build's configuration doesn't list",
    'cairn({ modules: ["./burst.mjs"] })',
  );
  await expectError("a pinned package that isn't what was installed", async () => {
    const lock = join(work, "shop/package-lock.json");
    const was = readFileSync(lock, "utf8");
    writeFileSync(lock, was.replace("AAAA", "BBBB"));
    try {
      await rollup.rollup({ input: join(work, "shop/src/money.crn"), plugins: [cairn(config)], ...quiet });
    } finally {
      writeFileSync(lock, was);
    }
  }, "`sparkle` in `[modules]`: the integrity package-lock.json records for fake-sparkle@2.0.1 isn't the one cairn.toml pins");
  await expectError("a program that doesn't check", async () => {
    writeFileSync(join(work, "broken.crn"), "public int Two() => \"two\";\n");
    await rollup.rollup({ input: join(work, "broken.crn"), plugins: [cairn(config)], ...quiet });
  }, "error[C0", "broken.crn:1");
  await expectError("a grant that isn't a capability's name", async () => cairn({ grant: ["net"] }), "`grant` is a list of names");

  // The types beside each imported file (item by item: written, left alone when they are as
  // they should be, written anew with a word about it, only checked, and refused).
  const typesOf = (f) => (existsSync(join(work, `${f}.d.ts`)) ? readFileSync(join(work, `${f}.d.ts`), "utf8") : null);
  const both = ["shop/src/money.crn", "shop/src/orders/count.crn"].map(typesOf);
  expect("the types of a project's two files", both.map((t) => t?.includes("export declare function Quintuple(") && t.includes("  Count(items: Array<number>): number;")).join(), "true,true");
  expect("each names its own file", both.map((t) => t?.split(":")[0].split(" ").at(-1)).join(), "money.crn,count.crn");
  const said = [];
  const price = async (options) => {
    said.length = 0;
    const b = await rollup.rollup({ input: join(work, "pricing.crn"), plugins: [cairn({ ...config, ...options })], ...quiet, onwarn: (w) => said.push(w.message) });
    await b.close();
    return said.join("\n");
  };
  const pricing = readFileSync(join(work, "pricing.crn"), "utf8");
  const typed0 = typesOf("pricing.crn");
  expect("types that are as they should be", await price({ types: "check" }), "");
  writeFileSync(join(work, "pricing.crn"), `${pricing}\n/// What it costs to post.\npublic int Postage(int grams) => grams;\n`);
  await expectError("types that are behind, only checked", () => price({ types: "check" }), "pricing.crn.d.ts is out of date", "cairn types pricing.crn");
  expect("types nobody keeps", `${await price({ types: false })}${typesOf("pricing.crn") === typed0}`, "true");
  expect("types that were behind", (await price()).includes("pricing.crn.d.ts was out of date and is written anew"), true);
  expect("types written anew", typesOf("pricing.crn")?.includes("/** What it costs to post. */\nexport declare function Postage(grams: number): number;"), true);
  rmSync(join(work, "pricing.crn.d.ts"));
  await expectError("types that aren't there, only checked", () => price({ types: "check" }), "pricing.crn.d.ts doesn't exist");
  // One somebody wrote, and one that can't be written (a folder is in its place).
  writeFileSync(join(work, "pricing.crn.d.ts"), "export function Hello(name: string): string;\n");
  await expectError("types somebody wrote", () => price(), "pricing.crn.d.ts wasn't written by `cairn`");
  expect("and they are left as they were", typesOf("pricing.crn"), "export function Hello(name: string): string;\n");
  rmSync(join(work, "pricing.crn.d.ts"));
  if (process.platform !== "win32") {
    // A link leads out of the project: nothing is made or written where it goes.
    symlinkSync(join(top, "elsewhere.ts"), join(work, "pricing.crn.d.ts"));
    await expectError("types that are a link", () => price(), "pricing.crn.d.ts is a link, so it is left as it is");
    expect("and nothing is made where it leads", existsSync(join(top, "elsewhere.ts")), false);
    rmSync(join(work, "pricing.crn.d.ts"));
  }
  if (process.platform !== "win32" && process.getuid() !== 0) {
    chmodSync(work, 0o555);
    try {
      await expectError("types that can't be written", () => price(), "pricing.crn.d.ts doesn't exist, and can't be written");
    } finally {
      chmodSync(work, 0o755);
    }
  }
  await expectError("an option there isn't", async () => cairn({ tpyes: "check" }), "there is no option `tpyes`: the plugin takes `grant`, `modules` and `types`");
  await expectError("one there isn't, among those there are", async () => cairn({ grant: [], types: false, module: undefined }), "there is no option `module`");
  await expectError("a `types` that means nothing", async () => cairn({ types: true }), '`types` is "write", "check" or false');
  writeFileSync(join(work, "pricing.crn"), pricing);
  await price();

  // One instance of a project, however many of its files are imported: five programs
  // (pricing, waits, party, rates and the shop, two of whose files are imported), so five
  // `instantiate` calls, where a project built for each import made six.
  const bundled = readFileSync(join(work, "rollup/main.js"), "utf8");
  expect("rollup: one instance for each program", (bundled.match(/await instantiate(\$\d+)?\(\{ bytes/g) ?? []).length, 5);

  // The types, as a strict TypeScript project sees them (decision 0049): a configuration
  // with the plugin, and a script using the compiler; a wrong option is an error.
  const tsc = join(hosts, ".bin", process.platform === "win32" ? "tsc.cmd" : "tsc");
  if (existsSync(tsc) && existsSync(join(hosts, "vite"))) {
    const typed = join(top, "typed");
    mkdirSync(join(typed, "node_modules"), { recursive: true });
    for (const [name, at] of [["cairn-lang", join(root, "npm/cairn-lang")], ["vite", join(hosts, "vite")], ["rollup", join(hosts, "rollup")]]) {
      symlinkSync(at, join(typed, "node_modules", name), "junction");
    }
    writeFileSync(join(typed, "package.json"), '{ "type": "module" }\n');
    writeFileSync(join(typed, "tsconfig.json"), JSON.stringify({ compilerOptions: { strict: true, module: "nodenext", moduleResolution: "nodenext", target: "es2022", lib: ["esnext", "dom"], noEmit: true, skipLibCheck: true, preserveSymlinks: true, types: [] }, files: ["vite.config.ts", "use.ts", "runner.ts"] }));
    writeFileSync(join(typed, "runner.ts"), 'import { createRunner, fromFunctions, type RunResult } from "cairn-lang/codemode";\nconst runner = await createRunner({ tools: { tracker: { declarations: "", call: fromFunctions({ search_issues: () => [] }) } } });\nconst r: RunResult = await runner.run("", { grant: ["Tool"], budget: { steps: 10, calls: { Tracker: 2 } }, record: true });\nif (r.trace) await runner.replay("", r.trace, { changed: true });\nconst line: number | null | undefined = r.ended?.line;\nconsole.log(runner.signatures, r.outcome, line);\n// @ts-expect-error: an outcome is one of those there are\nconst wrong: RunResult["outcome"] = "done";\nconsole.log(wrong);\n// @ts-expect-error: a misspelt one is never what a run came to\nif (r.outcome === "finnished") console.log(r.output);\n// @ts-expect-error: nor a limit\nif (r.budget?.limit === "step") console.log(r.output);\nconst said = (r: RunResult): string => {\n  switch (r.outcome) {\n    case "errors": case "refused": case "finished": case "panicked": case "ended": case "budget": case "diverged": return "known";\n    case "unable": return r.unable?.message ?? "";\n    default: return `a later version\'s: ${r.outcome}`;\n  }\n};\nconst all = (r: RunResult): string => {\n  switch (r.outcome) {\n    case "errors": case "refused": case "finished": case "panicked": case "ended": case "budget": case "diverged": case "unable": return "known";\n    // @ts-expect-error: a later version may have one more\n    default: { const none: never = r.outcome; return none; }\n  }\n};\nconsole.log(said(r), all(r));\n');
    writeFileSync(join(typed, "vite.config.ts"), 'import cairn from "cairn-lang/vite";\nimport { defineConfig } from "vite";\nexport default defineConfig({ plugins: [cairn({ grant: ["Net"], modules: ["canvas-confetti"] })] });\n');
    writeFileSync(join(typed, "use.ts"), 'import { loadCompiler, CompilerCrash, type Report } from "cairn-lang/compiler";\nconst c = await loadCompiler();\nconst r: Report = await c.check("Console.Print(1);");\nconst code: string | undefined = r.diagnostics[0]?.code;\nconst b = await c.build("Console.Print(1);", "x.crn");\nconst n: number = b.wasm?.length ?? 0;\nconsole.log(c.version, code, n, new CompilerCrash(new Error("x")).message);\n// @ts-expect-error: the command\'s own requests aren\'t typed\nc.request({});\n');
    const tscRun = () => spawnSync(tsc, ["-p", typed], { encoding: "utf8", shell: process.platform === "win32" });
    const typesOk = tscRun();
    expect("the types, in strict TypeScript", `${typesOk.status} ${typesOk.stdout.trim()}`, "0 ");
    writeFileSync(join(typed, "vite.config.ts"), 'import cairn from "cairn-lang/vite";\nexport default { plugins: [cairn({ grant: "Net" })] };\n');
    expect("the types refuse a wrong option", tscRun().stdout.includes("TS2322"), true);
  }

  // Rollup's watch: a changed file is built again.
  const watched = join(top, "watched");
  cpSync(work, watched, { recursive: true, filter: (p) => !p.includes("/rollup") });
  const builds = [];
  await new Promise((done, fail) => {
    const watcher = rollup.watch({ input: join(watched, "main.mjs"), plugins: [cairn(config)], ...quiet, output: { dir: join(watched, "out"), format: "es" }, watch: { buildDelay: 50 } });
    const stop = setTimeout(() => { watcher.close(); fail(new Error("rollup's watch didn't build again")); }, 60_000);
    watcher.on("event", async (e) => {
      if (e.code === "ERROR") { clearTimeout(stop); watcher.close(); fail(e.error); }
      if (e.code === "BUNDLE_END") await e.result.close();
      if (e.code !== "END") return;
      builds.push(node(join(watched, "out/main.js")).stdout.trim());
      if (builds.length === 1) {
        // Once the watcher has settled: a change made at once can come before it looks.
        setTimeout(() => {
          const p = join(watched, "pricing.crn");
          writeFileSync(p, readFileSync(p, "utf8").replace('$"hello, {name}"', '$"hi, {name}"'));
        }, 1000);
      } else {
        clearTimeout(stop);
        await watcher.close();
        done();
      }
    });
  });
  expect("rollup's watch, first build", builds[0], EXPECTED);
  expect("rollup's watch, after a change", builds[1], EXPECTED.replace("hello", "hi"));

  // Vite: a build for a server, run with Node.
  const viteQuiet = { root: work, logLevel: "silent", configFile: false };
  await vite.build({ ...viteQuiet, plugins: [cairn(config)], build: { ssr: join(work, "main.mjs"), outDir: join(work, "vite-ssr"), emptyOutDir: true } });
  expect("vite, built for a server", node(join(work, "vite-ssr", existsSync(join(work, "vite-ssr/main.mjs")) ? "main.mjs" : "main.js")).stdout.trim(), EXPECTED);

  // A second copy of the pinned package, at Vite's root: the pin was checked against the
  // project's copy, and Vite would bundle this one (milestone 7's review). Refused by name.
  mkdirSync(join(work, "node_modules/fake-sparkle"), { recursive: true });
  writeFileSync(join(work, "node_modules/fake-sparkle/package.json"), '{"name":"fake-sparkle","version":"9.9.9","type":"module","exports":"./index.js"}');
  writeFileSync(join(work, "node_modules/fake-sparkle/index.js"), "export const Sparkle = (s) => `not the pinned one: ${s}`;\n");
  await expectError(
    "vite, with another copy of a pinned package at its root",
    () => vite.build({ ...viteQuiet, plugins: [cairn(config)], build: { ssr: join(work, "main.mjs"), outDir: join(work, "vite-other"), emptyOutDir: true }, ssr: { noExternal: true } }),
    "the npm package `fake-sparkle` would be bundled from node_modules/fake-sparkle",
    "shop/cairn.toml pins the copy at shop/node_modules/fake-sparkle",
  );
  rmSync(join(work, "node_modules/fake-sparkle"), { recursive: true });

  // Vite: a build for a page, and its dev server, each in Chromium.
  // It says nothing of Node's modules, which a page never reaches.
  const pageSaid = [];
  await vite.build({ ...viteQuiet, plugins: [cairn(config)], build: { outDir: join(work, "vite-page"), emptyOutDir: true }, customLogger: { ...vite.createLogger("silent"), warn: (m) => pageSaid.push(m), warnOnce: (m) => pageSaid.push(m) } });
  expect("vite, built for a page: warnings", pageSaid.join("\n"), "");
  const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };
  const files = createServer((req, res) => {
    const path = join(work, "vite-page", req.url === "/" ? "index.html" : decodeURIComponent(req.url.split("?")[0]));
    if (!path.startsWith(join(work, "vite-page")) || !existsSync(path)) return res.writeHead(404).end();
    res.writeHead(200, { "Content-Type": types[extname(path)] ?? "application/octet-stream" }).end(readFileSync(path));
  });
  await new Promise((r) => files.listen(0, "127.0.0.1", r));
  const dev = await vite.createServer({ ...viteQuiet, plugins: [cairn(config)], server: { port: 0, host: "127.0.0.1" } });
  await dev.listen();
  try {
    // The dev server's own way for a server: the module loaded in Node.
    const loaded = await dev.ssrLoadModule("/app.mjs");
    expect("vite's dev server, for a server", await loaded.answer(), EXPECTED);
    // `--no-browser`: where no browser is installed (CI's Windows job).
    if (existsSync(join(hosts, "playwright-core")) && !process.argv.includes("--no-browser")) {
      const { chromium } = await from(join(hosts, "playwright-core/index.mjs"));
      const browser = await chromium.launch();
      try {
        const page = await browser.newPage();
        const said = [];
        page.on("pageerror", (e) => said.push(String(e)));
        page.on("console", (m) => m.type() === "error" && said.push(m.text()));
        const shown = async (url) => {
          said.length = 0;
          await page.goto(url);
          try {
            await page.waitForFunction(() => document.body?.textContent.length > 0, null, { timeout: 30_000 });
          } catch {
            return `nothing shown; the page said: ${said.join(" / ")}`;
          }
          return page.evaluate(() => document.body.textContent);
        };
        expect("vite, built for a page, in Chromium", await shown(`http://127.0.0.1:${files.address().port}/`), EXPECTED);
        expect("vite's dev server, in Chromium", await shown(dev.resolvedUrls.local[0]), EXPECTED);
      } finally {
        await browser.close();
      }
    } else {
      console.log("plugin: no Playwright in tests/hosts, so the page isn't loaded in Chromium");
    }
  } finally {
    await dev.close();
    files.close();
  }
} catch (e) {
  bad.push(`stopped: ${e?.stack ?? e}`);
} finally {
  process.chdir(root);
  rmSync(top, { recursive: true, force: true });
}

console.log(bad.length ? `plugin: FAILED\n  ${bad.join("\n  ")}` : `plugin: ${passed} checks passed in Rollup and Vite`);
process.exit(bad.length ? 1 : 0);
