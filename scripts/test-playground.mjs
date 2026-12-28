// Tests the playground's own modules against a built site, in Node:
//
//   node scripts/test-playground.mjs target/site
//
// The compiler (compiler.wasm through compiler.mjs) checks, builds and formats; what it
// builds runs with the loader beside it; and fixes are applied the way the pages do it.
// The page and its worker need a browser; these are the parts they're made of.

import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { Worker } from "node:worker_threads";
import assert from "node:assert/strict";

const site = resolve(process.argv[2] ?? "target/site");
const at = (name) => pathToFileURL(resolve(site, "play", name)).href;
const { loadCompiler } = await import(at("compiler.mjs"));
const { instantiate, asPanic, canWait } = await import(at("loader.mjs"));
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
  const { call } = await instantiate({ bytes: report.wasm, output });
  await call("main");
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

// The page's loader was once the one built for the program it opens with, which leaves out what
// that program doesn't reach: anything a visitor wrote with JSON in it didn't start.
await test("a program runs whatever part of the loader it needs", async () => {
  const lines = await run(`using Std.Json;
using Std.Time;

record Film(string Title, int Year);

Console.Print(Json.Write(Film("Heat", 1995)));
Console.Print(Json.Read<Film>("{\\"title\\":\\"Ran\\",\\"year\\":1985}"));
Log.Info("heard");
Console.Print(Duration.Seconds(90));
Console.Print(args);
`);
  assert.equal(lines, '{"title":"Heat","year":1995}\nOk(Film(Title: "Ran", Year: 1985))\n1m30s\n[]\n');
  await assert.rejects(run("using Std.Fs;\nuses Fs;\nConsole.Print(await Fs.ReadText(\"a\"));\n"), /uses `Fs`, which its host doesn't grant/);
});

// Node has files, a console and an input, and a page has none of them: a loader that looked for
// one before it started any program passed every test here, and v0.1.5's playground ran nothing.
// So these run where Node's own globals are gone before the loader is read.
await test("a program runs on a host that has only what a page has", async () => {
  const page = `
    const { parentPort, workerData } = await import("node:worker_threads");
    for (const name of ["process", "Buffer", "global", "setImmediate", "clearImmediate"]) delete globalThis[name];
    const { instantiate } = await import(workerData.loader);
    for (const bytes of workerData.programs) {
      let printed = "";
      const output = { print: (s) => { printed += s + "\\n"; }, write: (s) => { printed += s; }, flush: () => {} };
      try {
        await (await instantiate({ bytes, output })).call("main");
      } catch (e) {
        printed += "stopped: " + e.message;
      }
      parentPort.postMessage(printed);
    }`;
  const programs = {
    'Console.Print("hi");': "hi\n",
    'using Std.Json;\nusing Std.Time;\nLog.Info("heard");\nConsole.Print(Json.Write([1, 2]));\nConsole.Print(Duration.Seconds(90));\nConsole.Print(args);': "[1,2]\n1m30s\n[]\n",
    "async int Two(int n) => n * 2;\nConsole.Print(await Task.All([Two(1), Two(2)]));": "[2, 4]\n",
    'using Std.Fs;\nuses Fs;\nConsole.Print(await Fs.ReadText("a"));': "stopped: this program uses `Fs`, which its host doesn't grant",
    "uses Stdin;\nConsole.Print(await Console.ReadLine());": "stopped: this program uses `Stdin`, which its host doesn't grant",
  };
  const built = [];
  for (const source of Object.keys(programs)) {
    const report = await compiler.build(source);
    assert.equal(report.built, true, report.text);
    built.push(report.wasm);
  }
  const worker = new Worker(new URL(`data:text/javascript,${encodeURIComponent(page)}`), { workerData: { loader: at("loader.mjs"), programs: built } });
  const said = [];
  worker.on("message", (m) => said.push(m));
  await new Promise((done, fail) => worker.on("exit", done).on("error", fail));
  assert.deepEqual(said, Object.values(programs));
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

await test("a `?` in the statements ends the program as an error, not a panic", async () => {
  // Decision 0094: the worker reports it with exit code 1 and the word "error".
  const report = await compiler.build('int? Find(int x) => None;\nConsole.Print(1);\nlet n = Find(2)?;\nConsole.Print(n);\n');
  assert.equal(report.built, true, report.text);
  let printed = "";
  const { exports } = await instantiate({ bytes: report.wasm, output: { print: (s) => { printed += s; }, write() {}, flush() {} } });
  let ended;
  try {
    exports.main();
  } catch (error) {
    ended = asPanic(error);
  }
  assert.equal(ended?.name, "CairnEnded");
  assert.equal(ended.message, "a `?` ended the program: None");
  assert.equal(printed, "1");
  const worker = readFileSync(resolve(site, "play", "worker.mjs"), "utf8");
  assert.match(worker, /panic\.name === "CairnEnded"/);
});

await test("a program that waits runs, and a panic in a task ends it", async () => {
  // Decision 0047. A Node that can't pause WebAssembly for a promise refuses the program
  // instead, before any of it runs.
  const source = 'async int Double(int x) => x * 2;\nlet a = Double(2);\nlet b = Double(3);\nlet (x, y) = await (a, b);\nConsole.Print($"{x} {y}");\n';
  if (!canWait) {
    await assert.rejects(run(source), /can't pause WebAssembly/);
    return;
  }
  assert.equal(await run(source), "4 6\n");
  const report = await compiler.build('async void Boom() { panic("in a task"); }\nlet t = Boom();\nConsole.Print("not reached");\nawait t;\n');
  assert.equal(report.built, true, report.text);
  let printed = "";
  const output = { print: (s) => { printed += s; }, write() {}, flush() {} };
  const { call } = await instantiate({ bytes: report.wasm, output });
  const panic = asPanic(await call("main").catch((error) => error));
  assert.equal(panic?.message, "in a task");
  assert.equal(printed, "");
  // An instance that has panicked is finished.
  await assert.rejects(call("main"), /has panicked/);
});

await test("code nested too deeply is an error, not a stopped compiler", async () => {
  // The browser's stack is small, so the limits are lower there than for `cairn`.
  // Asked several times: the stack a level takes changes as the engine warms up.
  for (let round = 0; round < 30; round++) {
    for (const n of [150, 400, 5000, 200000]) {
      const r = await compiler.check("let x = " + "(".repeat(n) + "1" + ")".repeat(n) + ";\n");
      assert.match(r.text, /C0116/, `${n} brackets`);
    }
    const chain = await compiler.check("let x = 1" + " + 1".repeat(3000) + ";\n");
    assert.match(chain.text, /C0116/);
    const list = await compiler.check("let x = " + "[".repeat(300) + "1" + "]".repeat(300) + ";\n");
    assert.match(list.text, /C0116/);
  }
  // And what's inside the limits still builds and runs.
  assert.match(await run("Console.Print(" + "(".repeat(60) + "7" + ")".repeat(60) + " + 1" + " + 1".repeat(300) + ");\n"), /^308\n$/);
});

await test("a fix that touches another's text waits for the next round", async () => {
  const d = (...edits) => ({ fixes: [{ message: "", edits: edits.map(([start, end, replacement]) => ({ span: { start, end }, replacement })) }] });
  // An insertion where a replacement starts: the second is left, nothing is lost.
  assert.deepEqual(applyFixes("0123456789", [d([3, 3, "INS"]), d([3, 8, "R"])]), { source: "012INS3456789", applied: 1 });
  // A fix of two edits is one stretch: `Some(` ... `)` isn't cut by a later fix inside it.
  assert.deepEqual(applyFixes("0123456789", [d([3, 3, "Some("], [4, 4, ")"]), d([3, 4, "X"])]), { source: "012Some(3)456789", applied: 1 });
  // Fixes apart from each other all apply.
  assert.deepEqual(applyFixes("0123456789", [d([0, 1, "a"]), d([5, 6, "b"])]), { source: "a1234b6789", applied: 2 });
  // Offsets from another text change nothing.
  assert.deepEqual(applyFixes("abc", [d([10, 12, "x"])]), { source: "abc", applied: 0 });
});

await test("what checks but can't be built yet says so", async () => {
  const r = await compiler.build(readFileSync(fileURLToPath(new URL("../examples/10-ai-eval.crn", import.meta.url)), "utf8"));
  if (r.built) return; // The day it builds, this test has nothing left to say.
  assert.equal(r.built, false);
  assert.match(r.text, /C0301/);
});

console.log(`playground: ${passed} tests passed${process.exitCode ? ", some failed" : ""}.`);
