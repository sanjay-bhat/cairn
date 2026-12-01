// Tests the playground's own modules against a built site, in Node:
//
//   node scripts/test-playground.mjs target/site
//
// The compiler (compiler.wasm through compiler.mjs) checks, builds and formats; what it
// builds runs with the loader beside it; and fixes are applied the way the pages do it.
// The page and its worker need a browser; these are the parts they're made of.

import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import assert from "node:assert/strict";

const site = resolve(process.argv[2] ?? "target/site");
const at = (name) => pathToFileURL(resolve(site, "play", name)).href;
const { loadCompiler, CompilerCrash } = await import(at("compiler.mjs"));
const { instantiate, asPanic } = await import(at("loader.mjs"));
const { applyFixes } = await import(at("client.mjs"));

const compiler = await loadCompiler(readFileSync(resolve(site, "play", "compiler.wasm")));

/** Builds and runs a program the way the worker does; returns what it printed. */
async function run(source) {
  const report = await compiler.build(source);
  assert.equal(report.built, true, report.text);
  let printed = "", line = "";
  const output = {
    print: (s) => { printed += line + s + "\n"; line = ""; },
    write: (s) => { line += s; },
    flush: () => { printed += line; line = ""; },
  };
  const { exports } = await instantiate({ bytes: report.wasm, output });
  exports.main();
  output.flush();
  return printed;
}

let passed = 0;
async function test(name, body) {
  try {
    await body();
    passed++;
  } catch (error) {
    console.error(`FAILED: ${name}\n${error.stack ?? error}`);
    process.exitCode = 1;
  }
}

await test("every example on the page checks, builds and runs", async () => {
  const page = readFileSync(resolve(site, "play", "index.html"), "utf8");
  const examples = JSON.parse(page.match(/<script type="application\/json" id="data">(.*?)<\/script>/s)[1]);
  assert.ok(examples.length >= 3);
  for (const x of examples) {
    const report = await compiler.build(x.source);
    assert.equal(report.errors, 0, `${x.id}:\n${report.text}`);
    assert.equal(report.built && report.runs, true, x.id);
    await run(x.source);
  }
  assert.match(await run(examples[0].source), /3 stones, 29 kg/);
});

await test("a mistake gets the report `cairn check` gives, with positions", async () => {
  const r = await compiler.check('let s = "héllo";\nint? F() {\n    return null;\n}\n');
  assert.equal(r.errors, 1);
  assert.match(r.text, /error\[C0113\]/);
  assert.match(r.text, /--> main\.crn:3:12/);
  assert.equal(r.diagnostics[0].span.line, 3);
  assert.equal(r.built, false);
  assert.equal(r.wasm, undefined);
});

await test("fixes are applied by byte, so text before them can be anything", async () => {
  const source = '// café ☕\nint? F() {\n    return null;\n}\nlet y = Total2();\nint Total() => 1;\n';
  const r = await compiler.check(source);
  assert.equal(r.errors, 2, r.text);
  const { source: fixed, applied } = applyFixes(source, r.diagnostics);
  assert.equal(applied, 2);
  assert.equal(fixed, '// café ☕\nint? F() {\n    return None;\n}\nlet y = Total();\nint Total() => 1;\n');
  assert.equal((await compiler.check(fixed)).errors, 0);
});

await test("formatting gives the text, or says why not", async () => {
  assert.deepEqual(await compiler.format("let  x=1;\n"), { ok: true, text: "let x = 1;\n" });
  const bad = await compiler.format('let s = "open;\n');
  assert.equal(bad.ok, false);
  assert.match(bad.text, /C0102/);
});

await test("a panic in the program is a Cairn panic", async () => {
  const report = await compiler.build('let xs = [1];\nConsole.Print(xs[3]);\n');
  const { exports } = await instantiate({ bytes: report.wasm, output: { print() {}, write() {}, flush() {} } });
  let panic;
  try {
    exports.main();
  } catch (error) {
    panic = asPanic(error);
  }
  assert.ok(panic, "expected a panic");
});

await test("code nested too deeply stops the compiler, which then carries on", async () => {
  const deep = "let x = " + "(".repeat(200000) + "1" + ")".repeat(200000) + ";\n";
  await assert.rejects(compiler.check(deep), CompilerCrash);
  assert.equal((await compiler.check("Console.Print(1);\n")).errors, 0);
});

await test("what checks but can't be built yet says so", async () => {
  const r = await compiler.build(readFileSync(resolve(site, "..", "..", "examples", "08-ai-triage.crn"), "utf8"));
  if (r.built) return; // The day it builds, this test has nothing left to say.
  assert.equal(r.built, false);
  assert.match(r.text, /C0301/);
});

console.log(`playground: ${passed} tests passed${process.exitCode ? ", some failed" : ""}.`);
