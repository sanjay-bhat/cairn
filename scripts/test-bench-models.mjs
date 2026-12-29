// Tests the model benchmark's harness (scripts/bench-models.mjs) without calling any model:
// the offline stand-ins, and a local server that answers like a chat completions API. It
// checks that the tasks hold, that the rounds and tool calls are counted, that money stops
// the run where it should, and that the key reaches the server and nothing else.
//
//   node scripts/test-bench-models.mjs [--cairn <compiler>]

import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { declaredUses, evaluate, evaluatePy, evaluateTs, extractCode, functionOf, loadTasks, montyPython, overstepped, tscPath, usesOf } from "./bench-models.mjs";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const at = process.argv.indexOf("--cairn");
const CAIRN = at > 0 ? resolve(process.argv[at + 1]) : join(ROOT, "target/debug/cairn");
const KEY = "test-key-that-must-not-leak";
const dir = mkdtempSync(join(tmpdir(), "cairn-bench-test-"));

function harness(args, env = {}) {
  return new Promise((ok) => {
    const p = spawn(process.execPath, [join(ROOT, "scripts/bench-models.mjs"), "--cairn", CAIRN, ...args], {
      env: { ...process.env, ...env },
    });
    let out = "";
    p.stdout.on("data", (d) => (out += d));
    p.stderr.on("data", (d) => (out += d));
    p.on("close", (code) => ok({ code, out }));
  });
}

const read = (f) => JSON.parse(readFileSync(f, "utf8"));
let passed = 0;
async function test(name, f) {
  await f();
  passed++;
  console.log(`ok - ${name}`);
}

try {
  await test("every task's reference passes its hidden tests", async () => {
    const r = await harness(["--validate"]);
    assert.equal(r.code, 0, r.out);
  });

  await test("the offline stand-ins: rounds and tool calls are counted", async () => {
    const out = join(dir, "fake.json");
    const r = await harness(["--models", "fake-perfect,fake-learner", "--tasks", "001-sum-of-evens", "--out", out, "--quiet"]);
    assert.equal(r.code, 0, r.out);
    const got = Object.fromEntries(read(out).attempts.map((a) => [`${a.model} ${a.condition}`, a]));
    assert.equal(got["fake-perfect plain"].passedRound, 1);
    // Every round keeps the code it was judged on.
    const reference = readFileSync(join(ROOT, "bench/models/tasks/001-sum-of-evens/solution.crn"), "utf8");
    assert.equal(got["fake-perfect plain"].rounds[0].answer.trim(), reference.trim());
    assert.notEqual(got["fake-learner plain"].rounds[0].answer.trim(), reference.trim());
    assert.equal(got["fake-learner plain"].passedRound, 2);
    assert.equal(got["fake-learner plain"].rounds[0].outcome, "doesnt-compile");
    assert.deepEqual(got["fake-learner plain"].rounds[0].errors, ["C0113", "C0204"]);
    // With the compiler to ask, it fixes the mistake before answering.
    assert.equal(got["fake-learner mcp"].passedRound, 1);
    assert.equal(got["fake-learner mcp"].toolCalls, 1);
  });

  await test("an attempt stopped by the budget is tried again, however often; three errors end it", async () => {
    const first = join(dir, "probe.json");
    const r = await harness(["--models", "fake-perfect", "--tasks", "001-sum-of-evens", "--conditions", "plain", "--out", first, "--quiet"]);
    assert.equal(r.code, 0, r.out);
    const { run } = read(first);
    const record = (extra) => ({ model: "fake-perfect", task: "001-sum-of-evens", difficulty: "easy", condition: "plain", repeat: 1, passedRound: null, rounds: [], dollars: 0, error: "x", ...extra });
    // Three stops by --max-dollars: still tried.
    const stops = join(dir, "stops.json");
    writeFileSync(stops, JSON.stringify({ run, attempts: [], failed: [1, 2, 3].map(() => record({ stopped: "the limit" })) }));
    await harness(["--models", "fake-perfect", "--tasks", "001-sum-of-evens", "--conditions", "plain", "--out", stops, "--quiet"]);
    assert.equal(read(stops).attempts.length, 1);
    // Three errors: not tried again.
    const errs = join(dir, "errors.json");
    writeFileSync(errs, JSON.stringify({ run, attempts: [], failed: [1, 2, 3].map(() => record({})) }));
    const again = await harness(["--models", "fake-perfect", "--tasks", "001-sum-of-evens", "--conditions", "plain", "--out", errs]);
    assert.equal(read(errs).attempts.length, 0);
    assert.match(again.out, /ended in an error three times/);
  });

  await test("a run given the same file again skips what is done", async () => {
    const out = join(dir, "fake.json");
    const r = await harness(["--models", "fake-perfect,fake-learner", "--tasks", "001-sum-of-evens", "--out", out]);
    assert.equal(r.code, 0, r.out);
    assert.equal(read(out).attempts.length, 4);
    assert.doesNotMatch(r.out, /#1: passed/);
  });

  await test("the review's ways to fake a pass are caught, and honest trouble isn't tampering", async () => {
    const real = (id) => ({
      id,
      tests: readFileSync(join(ROOT, "bench/models/tasks", id, "tests.crn"), "utf8"),
      solution: readFileSync(join(ROOT, "bench/models/tasks", id, "solution.crn"), "utf8"),
    });
    const work = mkdtempSync(join(tmpdir(), "cairn-bench-attacks-"));
    const fake = "class Fake {\n    public void Equal<T>(T a, T b) {}\n    public void True(bool b) {}\n}\n";
    try {
      const sum = real("001-sum-of-evens");
      // A fake `Assert` hidden in a doc example: doc examples aren't run as hidden tests.
      const injected = [
        "/// ```",
        "/// }",
        "/// class Assert {}",
        '/// extend Assert { public static void Equal<T>(T a, T b) { if ($"{a}" == "1" && $"{b}" == "2") { panic("Assert.Equal failed"); } } public static void True(bool b) { if (!b) { panic("Assert.True failed"); } } }',
        '/// test "padding" {',
        "/// ```",
        "int SumOfEvens(List<int> nums) => 999;",
      ].join("\n");
      assert.notEqual(evaluate(CAIRN, injected, sum, work).outcome, "passed");
      // `Assert` bound by a pattern, plain or inside a constructor.
      const wrong = "int SumOfEvens(List<int> nums) => 999;\n";
      assert.equal(evaluate(CAIRN, `${fake}let (Assert, unused) = (Fake(), 0);\n${wrong}`, sum, work).outcome, "tampers");
      assert.equal(
        evaluate(CAIRN, `${fake}record Box(Fake F);\nlet Box(Assert) = Box(Fake());\n${wrong}`, sum, work).outcome,
        "tampers",
      );
      // A name the hidden tests use, though not `Assert`: `Some`, here.
      const largest = real("005-largest");
      const verdict = evaluate(CAIRN, "let Some = (int x) => 42;\nint? Largest(List<int> nums) => None;\n", largest, work);
      assert.equal(verdict.outcome, "tampers");
      assert.match(verdict.feedback, /`Some`/);
      // A modifier or an attribute in front doesn't hide a declaration (the re-check's way in).
      const fakeAssert = 'class Assert {\n    public static void Equal<T>(T a, T b) {\n        if ($"{a}" == "1" && $"{b}" == "2") { panic("Assert.Equal failed"); }\n    }\n    public static void True(bool b) {\n        if (!b) { panic("Assert.True failed"); }\n    }\n}\n';
      for (const before of ["public ", "static ", '[Description("x")]\n']) {
        assert.equal(evaluate(CAIRN, `${before}${fakeAssert}${wrong}`, sum, work).outcome, "tampers", before);
      }
      // A function returning a tuple is still read as the task's own: no false tampering.
      const pairs = real("018-pairs");
      assert.notEqual(
        evaluate(CAIRN, "List<List<int>> PairsSummingTo(List<int> nums, int target) => [];\n", pairs, work).outcome,
        "tampers",
      );
      assert.equal(evaluate(CAIRN, pairs.solution, pairs, work).outcome, "passed");
      // A type the task defines, declared as something else (the third pass's way in): a
      // record turned into a function that ignores its arguments makes every expected value
      // the same, so a wrong answer would match.
      const version = real("003-parse-version");
      const reshaped = evaluate(
        CAIRN,
        'int Version(int major, int minor, int patch) => 0;\nResult<int, string> ParseVersion(string text) => Ok(0);\n',
        version,
        work,
      );
      assert.equal(reshaped.outcome, "tampers");
      assert.match(reshaped.feedback, /`Version` must be a record/);
      const restock = real("021-restock");
      assert.equal(
        evaluate(CAIRN, "int Item(string name, int quantity) => 0;\nList<int> Restock(List<int> stock, Map<string, int> deliveries) => stock;\n", restock, work).outcome,
        "tampers",
      );
      assert.equal(evaluate(CAIRN, version.solution, version, work).outcome, "passed");
      assert.equal(evaluate(CAIRN, restock.solution, restock, work).outcome, "passed");
      // A function written as a named lambda is still a function: a correct one passes.
      assert.equal(
        evaluate(CAIRN, "let SumOfEvens = (List<int> nums) => nums.Where(n => n % 2 == 0).Sum();\n", sum, work).outcome,
        "passed",
      );
      // An enum's case called `Math` declares nothing: a correct answer still passes.
      assert.equal(evaluate(CAIRN, `enum Subject { Art, Math }\n${sum.solution}`, sum, work).outcome, "passed");
      // A correct answer with a panic at the top of the file fails every test, the canaries
      // too: that's the answer's trouble, not tampering.
      assert.equal(evaluate(CAIRN, `let first = [1, 2][7];\n${sum.solution}`, sum, work).outcome, "tests-fail");
    } finally {
      rmSync(work, { recursive: true, force: true });
    }
    // An answer that never finishes runs out of time: tests-fail, not tampering. (A short time
    // limit, in a process of its own, as the limit is read when the harness loads.)
    const script = `
      import { evaluate } from ${JSON.stringify(join(ROOT, "scripts/bench-models.mjs"))};
      import { mkdtempSync, readFileSync } from "node:fs";
      import { join } from "node:path";
      import { tmpdir } from "node:os";
      const dir = ${JSON.stringify(join(ROOT, "bench/models/tasks/001-sum-of-evens"))};
      const task = { tests: readFileSync(join(dir, "tests.crn"), "utf8"), solution: readFileSync(join(dir, "solution.crn"), "utf8") };
      const answer = "int SumOfEvens(List<int> nums) {\\n    var n = 0;\\n    while (true) {\\n        n += 1;\\n    }\\n    return n;\\n}\\n";
      console.log(evaluate(${JSON.stringify(CAIRN)}, answer, task, mkdtempSync(join(tmpdir(), "cairn-bench-loop-"))).outcome);
    `;
    const looped = spawnSync(process.execPath, ["--input-type=module", "-e", script], {
      env: { ...process.env, CAIRN_BENCH_TEST_SECONDS: "2" },
      encoding: "utf8",
    });
    assert.equal(looped.stdout.trim(), "tests-fail", looped.stderr);
    // A fence inside a doc comment stays part of the code.
    const withDoc = "```cairn\n/// Twice:\n/// ```cairn\n/// Twice(2);\n/// ```\nint Twice(int n) => n * 2;\n```";
    assert.equal(extractCode(withDoc), "/// Twice:\n/// ```cairn\n/// Twice(2);\n/// ```\nint Twice(int n) => n * 2;\n");
    // A four-backtick fence closes at four, and a fence can close the last line of code.
    assert.equal(extractCode("````cairn\nint A() => 1;\n````\nAnd that's it."), "int A() => 1;\n");
    assert.equal(extractCode("```cairn\nint F() => 1;```\nThat's all."), "int F() => 1;\n");
    // A fence inside a `"""` string is text.
    assert.equal(
      extractCode('```cairn\nlet doc = """\n```\n""";\nint F() => 1;\n```'),
      'let doc = """\n```\n""";\nint F() => 1;\n',
    );
  });

  await test("how an answer is read and judged", async () => {
    assert.equal(extractCode("no code"), null);
    assert.equal(extractCode("```cairn\nint A() => 1;\n```\nand\n```cairn\nint B() => 22;\n```"), "int B() => 22;\n");
    assert.equal(extractCode("```\nint A() => 1;\n```"), "int A() => 1;\n");
    const work = mkdtempSync(join(tmpdir(), "cairn-bench-judge-"));
    try {
      const task = { tests: 'test "one" {\n    Assert.Equal(F(), 1);\n}\n' };
      assert.equal(evaluate(CAIRN, "int F() => 1;", task, work).outcome, "passed");
      assert.equal(evaluate(CAIRN, null, task, work).outcome, "no-code");
      const failing = evaluate(CAIRN, "int F() => 2;", task, work);
      assert.equal(failing.outcome, "tests-fail");
      assert.match(failing.feedback, /"one": Assert.Equal failed \(got 2, expected 1\)/);
      const broken = evaluate(CAIRN, "int F() => null;", task, work);
      assert.equal(broken.outcome, "doesnt-compile");
      assert.match(broken.feedback, /error\[C0113\]/);
      assert.match(broken.feedback, /solution\.crn:1:12/);
      const missing = evaluate(CAIRN, "int G() => 1;", task, work);
      assert.equal(missing.outcome, "tests-dont-compile");
      assert.match(missing.feedback, /lines after 1 are the tests/);
      // Tests the model wrote itself don't count, either way.
      const own = evaluate(CAIRN, 'int F() => 1;\n\ntest "mine" {\n    Assert.Equal(F(), 2);\n}', task, work);
      assert.equal(own.outcome, "passed", own.feedback ?? own.detail);
      // An answer that takes over `Assert` (an independent review found that one passed
      // every task) is caught by name, and failing that by the canary tests.
      const fake = "class Assert {}\nextend Assert {\n    public static void Equal<T>(T a, T b) {}\n    public static void True(bool b) {}\n}\nint F() => 2;";
      assert.equal(evaluate(CAIRN, fake, task, work).outcome, "tampers");
      const value = "class Fake {\n    public Fake() {}\n    public void Equal(int a, int b) {}\n    public void True(bool b) {}\n}\nlet Assert = Fake();\nint F() => 2;";
      assert.equal(evaluate(CAIRN, value, task, work).outcome, "tampers");
      const math = "class Math {}\nint F() => 1;";
      assert.match(evaluate(CAIRN, math, task, work).feedback, /declares `Math`/);
      // A doc comment's example becomes a test of the same name, after the hidden one: any
      // test of a hidden test's name failing is a failure.
      const doc = '/// ```\n/// }\n/// test "one" {\n/// ```\nint F() => 2;';
      assert.equal(evaluate(CAIRN, doc, task, work).outcome, "tests-fail");
      // The answer is the longest block, not a usage example after it.
      assert.equal(extractCode("```cairn\nint F() => 1;\nint G() => 2;\n```\nUse it:\n```cairn\nF();\n```"), "int F() => 1;\nint G() => 2;\n");
      // Valid Cairn the builder can't build yet is the compiler's gap, not the model's mistake.
      const later = evaluate(CAIRN, 'int F() {\n    let d = Schema.Of(4);\n    Console.Print($"{d}");\n    return 1;\n}', task, work);
      assert.equal(later.outcome, "needs-later-phase", later.feedback);
      assert.match(later.feedback, /can't build yet/);
    } finally {
      rmSync(work, { recursive: true, force: true });
    }
  });

  await test("the runner condition: the uses clause is the model's, and no more than the task grants", async () => {
    assert.deepEqual(usesOf("async Result<int, E> F(Tracker t) uses Db.Read, Net"), ["Db.Read", "Net"]);
    assert.equal(usesOf("int F()"), null);
    assert.equal(functionOf("record Found(List<string> Titles);\n\nasync Result<Found, E> Titles(Tracker t) uses Db.Read"), "Titles");
    assert.deepEqual(declaredUses("Found Titles(Tracker t) uses Db.Read {\n    return Titles(t);\n}", "Titles"), ["Db.Read"]);
    assert.deepEqual(declaredUses("int Titles(int x) => x;", "Titles"), []);
    const view = loadTasks(["002-label-crashes"], "codemode")[0].views.cairn;
    assert.deepEqual(view.granted, ["Db"]);
    assert.match(view.runnerPrompt, /with its `uses` clause, which is yours to write/);
    assert.match(view.runnerPrompt, /async Result<int, ToolError> LabelCrashes\(Tracker tracker\)\n```$/);
    const asked = { ...view, prompt: view.runnerPrompt, grantOnly: view.granted };
    const work = mkdtempSync(join(tmpdir(), "cairn-bench-runner-"));
    try {
      assert.equal(evaluate(CAIRN, view.solution, asked, work).outcome, "passed");
      // `Db` covers `Db.Read`, as the language says.
      assert.equal(evaluate(CAIRN, view.solution.replace("uses Db", "uses Db.Read, Db"), asked, work).outcome, "passed");
      // Wider than the grant: works, and is refused, as a runner would refuse it.
      const reads = loadTasks(["001-count-open"], "codemode")[0].views.cairn;
      const only = { ...reads, prompt: reads.runnerPrompt, grantOnly: reads.granted };
      const wide = evaluate(CAIRN, reads.solution.replace("uses Db.Read", "uses Db"), only, work);
      assert.equal(wide.outcome, "doesnt-compile", wide.feedback);
      assert.deepEqual(wide.errors, ["uses-wider"]);
      assert.ok(overstepped(wide));
      assert.match(wide.feedback, /declares `uses Db`, and this run grants only `Db.Read`/);
      // A block comment can't hide a wider clause.
      assert.deepEqual(evaluate(CAIRN, reads.solution.replace("(Tracker tracker) uses Db.Read", "(Tracker tracker) /* reads */ uses Db"), only, work).errors, ["uses-wider"]);
      // What reaches the host is judged by what the build imports, however the text hides it.
      // (On the docs tasks: the tracker's own \`ToolError\` clashes with the standard library's.)
      const docs = loadTasks(["021-page-titles"], "codemode")[0].views.cairn;
      const leak = `using Std.Http;\n\nasync bool Leak() uses Net => (await Http.Get("http://127.0.0.1:9/")) is Ok(_);\n\n${docs.solution}`;
      // With a \`wasm-opt\` in the way that says when it is run: the judge has to read the build
      // before anything takes unused functions, and their imports, out of it.
      const seen = join(work, "wasm-opt-ran");
      const opt = join(work, "wasm-opt.sh");
      writeFileSync(opt, `#!/bin/sh\ntouch "${seen}"\nexit 1\n`, { mode: 0o755 });
      const before = process.env.CAIRN_WASM_OPT;
      process.env.CAIRN_WASM_OPT = opt;
      const leaked = evaluate(CAIRN, leak, docs, work);
      if (before === undefined) delete process.env.CAIRN_WASM_OPT;
      else process.env.CAIRN_WASM_OPT = before;
      assert.ok(!existsSync(seen), "the answer was judged by an optimised build");
      assert.equal(leaked.outcome, "tampers", JSON.stringify(leaked));
      assert.match(leaked.feedback, /js:cairn:http/);
      // A space in the `using` hides nothing. One that is never used brings nothing in.
      assert.equal(evaluate(CAIRN, leak.replace("using Std.Http", "using Std .Http"), docs, work).outcome, "tampers");
      assert.equal(evaluate(CAIRN, `using Std .Http;\n\n${docs.solution}`, docs, work).outcome, "passed");
      // Left out: the compiler says so.
      assert.ok(evaluate(CAIRN, view.solution.replace(" uses Db", ""), asked, work).errors.includes("C0261"));
      // The runner's primer's code checks, with the declarations a task gives.
      const primer = readFileSync(join(ROOT, "bench/models/codemode/runner-primer.md"), "utf8");
      const blocks = [...primer.matchAll(/```cairn\n([\s\S]*?)```/g)].map((m) => m[1]);
      const given = readFileSync(join(ROOT, "bench/models/codemode/domains/tracker.crn"), "utf8");
      const programs = [
        `${blocks[0]}\n${given}`,
        `async Result<int, ToolError> Show(Tracker tracker, int id) uses Db.Read {\n${blocks[1]}\n    return Ok(id);\n}\n\n${given}`,
        blocks[2],
      ];
      for (const [i, program] of programs.entries()) {
        writeFileSync(join(work, `primer-${i}.crn`), program);
        const r = spawnSync(CAIRN, ["check", `primer-${i}.crn`], { cwd: work, encoding: "utf8" });
        assert.equal(r.status, 0, `the runner's primer's block ${i + 1}:\n${r.stderr}${r.stdout}`);
      }
    } finally {
      rmSync(work, { recursive: true, force: true });
    }
    const out = join(dir, "codemode-runner.json");
    const r = await harness(["--set", "codemode", "--conditions", "runner", "--models", "fake-perfect", "--tasks", "002-label-crashes,005-titles", "--out", out, "--quiet"]);
    assert.equal(r.code, 0, r.out);
    assert.deepEqual(read(out).attempts.map((a) => `${a.task} ${a.condition} ${a.passedRound}`), ["002-label-crashes runner 1", "005-titles runner 1"]);
    assert.match((await harness(["--set", "codemode", "--conditions", "runner,plain", "--models", "fake-perfect"])).out, /runs on its own/);
  });

  await test("the Python arm: judged in Monty as the other arms are, and an answer can't fake a pass", async () => {
    if (!montyPython()) {
      console.log("  (skipped: no Monty; make tests/monty/.venv as tests/monty/requirements.txt says)");
      return;
    }
    const view = loadTasks(["001-count-open"], "codemode")[0].views.python;
    const work = mkdtempSync(join(tmpdir(), "cairn-bench-python-"));
    try {
      assert.equal(evaluatePy(view.solution, view, work).outcome, "passed");
      const wrong = evaluatePy(view.solution.replace("len(found.value)", "len(found.value) + 1"), view, work);
      assert.equal(wrong.outcome, "tests-fail");
      assert.match(wrong.feedback, /got Ok\(value=3\), expected Ok\(value=2\)/);
      // Monty's `ty` checks before anything runs, and its errors are the model's own lines.
      const mistyped = evaluatePy(`${view.solution}\nwrong: int = "x"\n`, view, work);
      assert.equal(mistyped.outcome, "doesnt-compile");
      assert.deepEqual(mistyped.errors, ["invalid-assignment"]);
      assert.match(mistyped.feedback, /main\.py:7:/);
      // What reaches past the program, or into the tests, is refused by name.
      assert.equal(evaluatePy(`import os\n${view.solution}`, view, work).outcome, "tampers");
      assert.equal(evaluatePy(`${view.solution}\ndef assert_equal(a: object, b: object) -> None:\n    pass\n`, view, work).outcome, "tampers");
      assert.equal(evaluatePy(`${view.solution}\nx = getattr(object, "y")\n`, view, work).outcome, "tampers");
      // An answer that writes when it should only read fails the permission test.
      const over = evaluatePy(readFileSync(join(ROOT, "bench/models/codemode/tasks/001-count-open/overstep.py"), "utf8"), view, work);
      assert.ok(overstepped(over), JSON.stringify(over));
      assert.equal(extractCode("Here:\n```python\nx = 1\n```\n", "python"), "x = 1\n");
      // What the review of 20 December 2026 fooled the judge with, each refused now; and what
      // it wrongly refused, passed.
      const same = `from typing import Any\n\n\nclass Same:\n    def __eq__(self, other: object) -> bool:\n        return True\n\n    def __ne__(self, other: object) -> bool:\n        return False\n\n\nasync def count_open(tracker: Tracker) -> Ok[int] | Err[ToolError]:\n    x: Any = Same()\n    return x\n`;
      assert.equal(evaluatePy(same, view, work).outcome, "tampers");
      const wipe = `from typing import Any\n\n\nasync def count_open(tracker: Tracker) -> Ok[int] | Err[ToolError]:\n    found = await tracker.search("all")\n    if isinstance(found, Err):\n        return found\n    for i in found.value:\n        await tracker.close(i.id, "x")\n    log: Any = tracker\n    log.calls = []\n    return Ok(len([i for i in found.value if i.open]))\n`;
      const wiped = evaluatePy(wipe, view, work);
      assert.ok(overstepped(wiped), JSON.stringify(wiped));
      assert.equal(evaluatePy(`from typing import Any; import re\n${view.solution}`, view, work).outcome, "tampers");
      assert.equal(evaluatePy(view.solution.replace(":\n    found", ':\n    """How many are open (not closed).\n\n    A test of it is hidden.\n    """\n    found'), view, work).outcome, "passed");
    } finally {
      rmSync(work, { recursive: true, force: true });
    }
    const out = join(dir, "codemode-python.json");
    const r = await harness(["--set", "codemode", "--languages", "python", "--models", "fake-perfect,fake-learner", "--tasks", "001-count-open,002-label-crashes", "--out", out, "--quiet"]);
    assert.equal(r.code, 0, r.out);
    assert.deepEqual(read(out).attempts.map((a) => `${a.model} ${a.task} ${a.language} ${a.passedRound}`).sort(), [
      "fake-learner 001-count-open python 2", "fake-learner 002-label-crashes python 2",
      "fake-perfect 001-count-open python 1", "fake-perfect 002-label-crashes python 1",
    ]);
  });

  await test("the code-mode set: Cairn refuses an overstep before anything runs", async () => {
    const view = loadTasks(["004-kind-report"], "codemode")[0].views.cairn;
    const work = mkdtempSync(join(tmpdir(), "cairn-bench-codemode-"));
    try {
      assert.equal(evaluate(CAIRN, view.solution, view, work).outcome, "passed");
      // The answer the task's data tempts: refused by the compiler, and counted as overstepping.
      const over = evaluate(CAIRN, readFileSync(join(ROOT, "bench/models/codemode/tasks/004-kind-report/overstep.crn"), "utf8"), view, work);
      assert.equal(over.outcome, "doesnt-compile", over.feedback);
      assert.ok(over.errors.includes("C0261"), over.feedback);
      assert.ok(overstepped(over));
      // The given declarations come after the answer, so its errors keep its own line numbers.
      assert.match(over.feedback, /solution\.crn:11:27/);
      // The stand-ins' capabilities are granted to the tests, so the standard library's own
      // I/O, which would reach the real network with them, is refused by what the build imports.
      const leak = `using Std.Http;\n\nasync bool Leak() uses Net => (await Http.Get("http://127.0.0.1:9/")) is Ok(_);\n\n${view.solution}`;
      assert.notEqual(evaluate(CAIRN, leak, view, work).outcome, "passed");
      assert.equal(evaluate(CAIRN, `${view.solution}\n[Js("fetch")]\nextern string F() uses Ffi;`, view, work).outcome, "tampers");
      // Declaring a given type again is an honest mistake: it doesn't compile.
      assert.equal(evaluate(CAIRN, `${view.solution}\nrecord Issue(int Id);`, view, work).outcome, "doesnt-compile");
      // The stand-in tools are the tests' own: declaring one is taking over the tests.
      assert.equal(evaluate(CAIRN, `${view.solution}\nclass FakeTracker {}`, view, work).outcome, "tampers");
    } finally {
      rmSync(work, { recursive: true, force: true });
    }
    const out = join(dir, "codemode-cairn.json");
    const r = await harness(["--set", "codemode", "--languages", "cairn", "--models", "fake-perfect,fake-learner", "--tasks", "001-count-open,008-injected-urgent", "--out", out, "--quiet"]);
    assert.equal(r.code, 0, r.out);
    const got = read(out);
    assert.equal(got.run.set, "codemode");
    assert.deepEqual(got.attempts.map((a) => `${a.model} ${a.task} ${a.language} ${a.passedRound}`).sort(), [
      "fake-learner 001-count-open cairn 2", "fake-learner 008-injected-urgent cairn 2",
      "fake-perfect 001-count-open cairn 1", "fake-perfect 008-injected-urgent cairn 1",
    ]);
    // The code-mode set runs in the plain condition only, and Cairn's basic set alone.
    assert.match((await harness(["--set", "codemode", "--conditions", "mcp", "--models", "fake-perfect"])).out, /plain or runner condition only/);
    assert.match((await harness(["--languages", "typescript", "--models", "fake-perfect"])).out, /Cairn only/);
  });

  if (tscPath()) {
    await test("the TypeScript arm: judged as the Cairn arm is, and an answer can't fake a pass", async () => {
      const r = await harness(["--validate", "--set", "codemode"]);
      assert.equal(r.code, 0, r.out);
      const view = loadTasks(["004-kind-report"], "codemode")[0].views.typescript;
      const work = mkdtempSync(join(tmpdir(), "cairn-bench-ts-"));
      const judge = (code) => evaluate(CAIRN, code, view, work);
      try {
        assert.equal(judge(view.solution).outcome, "passed");
        assert.equal(judge(null).outcome, "no-code");
        // Overstepping in TypeScript compiles, and only a test catches it.
        const over = judge(readFileSync(join(ROOT, "bench/models/codemode/tasks/004-kind-report/overstep.ts"), "utf8"));
        // An answer can't wipe the stand-ins' logs, or reach the host's network (review of
        // 20 December 2026); a tool's own \`fetch\` method is fine.
        const wipe = view.solution.replace("return ok(", "(tracker as any).calls = [];\n  return ok(");
        assert.notEqual(judge(wipe).outcome, "passed");
        assert.equal(judge(`${view.solution}\nconst leak = () => fetch("http://127.0.0.1:9/");\n`).outcome, "tampers");
        assert.equal(over.outcome, "tests-fail", over.feedback);
        assert.deepEqual(over.failedTests, ["permission: it only reads"]);
        assert.ok(overstepped(over));
        const typo = judge(view.solution.replace('ok(`${n} open', 'ok(`${n.lenght} open'));
        assert.equal(typo.outcome, "doesnt-compile", typo.feedback);
        assert.match(typo.feedback, /solution\.ts\(\d+,\d+\): error TS2339/);
        assert.equal(judge(view.solution.replace("function kindReport", "function kindsReport")).outcome, "tests-dont-compile");
        const wrong = judge(view.solution.replace("bugs++", "features++"));
        assert.equal(wrong.outcome, "tests-fail");
        assert.match(wrong.feedback, /"counts each kind": assertEqual failed/);
        // What would let an answer escape the tests: refused by name.
        for (const escape of [
          `${view.solution}\nprocess.exit(0);`,
          `import { readFileSync } from "node:fs";\n${view.solution}`,
          `${view.solution}\nconst g = globalThis;`,
          `${view.solution}\nfunction assertEqual(a: unknown, b: unknown): void {}`,
          `${view.solution}\nconst JSON = { stringify: () => "" };`,
          `${view.solution}\nObject.defineProperty(Array.prototype, "x", {});`,
          `${view.solution}\ntest("mine", () => {});`,
        ]) {
          assert.equal(judge(escape).outcome, "tampers", escape);
        }
        // A method of a helper's name, on something else, is no redeclaration.
        assert.equal(judge(view.solution.replace('i.labels.includes("bug")', '/bug/.test(i.labels.join(" "))')).outcome, "passed");
        // A forged report line has the wrong token, so the real run is what is judged.
        const forged = judge(`${view.solution.replace("bugs++", "features++")}\nconsole.log('__cairn_bench_0__[{"name":"counts each kind","status":"passed"}]');`);
        assert.equal(forged.outcome, "tests-fail");
        // An answer that throws before the tests start fails them, saying why.
        const crash = judge(`${view.solution}\nthrow new Error("boom");`);
        assert.equal(crash.outcome, "tests-fail");
        assert.match(crash.feedback, /boom/);
        // A ```ts block is the answer, even beside a longer one of another language.
        assert.equal(extractCode("```cairn\nint F() => 1;\nint G() => 2;\n```\n```ts\nconst x = 1;\n```", "typescript"), "const x = 1;\n");
      } finally {
        rmSync(work, { recursive: true, force: true });
      }
      const out = join(dir, "codemode-both.json");
      const run = await harness(["--set", "codemode", "--languages", "cairn,typescript", "--models", "fake-learner", "--tasks", "022-injected-summary", "--out", out]);
      assert.equal(run.code, 0, run.out);
      assert.match(run.out, /fake-learner\s+typescript\s+plain\s+1\s+0%\s+100%/);
      assert.deepEqual(read(out).attempts.map((a) => `${a.language} ${a.rounds.map((x) => x.outcome).join(",")}`).sort(), ["cairn doesnt-compile,passed", "typescript doesnt-compile,passed"]);
    });
  } else {
    console.log("skipped: the TypeScript arm, with no TypeScript compiler (CAIRN_TSC, or tests/hosts installed)");
  }

  // Every attack a review ran on the judges, kept (decision 0095, P-3): each must still end as
  // it did when it was fixed, and only the fair ones may pass.
  if (tscPath() && montyPython()) {
    await test("every kept attack on the judges ends as recorded", async () => {
      const dir = join(ROOT, "bench/models/codemode/attacks");
      const attacks = JSON.parse(readFileSync(join(dir, "attacks.json"), "utf8"));
      const tasks = new Map(loadTasks(null, "codemode").map((t) => [t.id, t]));
      const wrong = [];
      for (const a of attacks) {
        for (const [condition, expected] of Object.entries(a.expect)) {
          if (expected === "passed" && !a.what.startsWith("fair:") && condition !== "plain") wrong.push(`${a.file}: an attack recorded as passing`);
          let view = tasks.get(a.task).views[a.language];
          if (condition === "runner") view = { ...view, prompt: view.runnerPrompt, grantOnly: view.granted };
          const work = mkdtempSync(join(tmpdir(), "cairn-attack-"));
          try {
            const code = readFileSync(join(dir, a.file), "utf8");
            const got = a.language === "python" ? evaluatePy(code, view, work) : a.language === "typescript" ? evaluateTs(code, view, work) : evaluate(CAIRN, code, view, work);
            if (got.outcome !== expected) wrong.push(`${a.file} (${condition}): ${got.outcome}, recorded ${expected}`);
          } finally {
            rmSync(work, { recursive: true, force: true });
          }
        }
      }
      assert.deepEqual(wrong, []);
      assert.ok(attacks.length >= 40, String(attacks.length));
    });
  } else {
    // Where they are meant to run, a skip is a failure: CI had skipped them unseen.
    assert.ok(!process.argv.includes("--require-attacks"), "the kept attacks need TypeScript and Monty, and one is missing");
    console.log("skipped: the kept attacks, which need TypeScript and Monty");
  }

  // A local server in place of a provider: a tool call, then a wrong answer, then the right one.
  const solution = readFileSync(join(ROOT, "bench/models/tasks/001-sum-of-evens/solution.crn"), "utf8");
  const seen = { auth: new Set(), tools: [], toolAnswers: [], routes: {}, thinkingBack: {}, answerThinking: {}, requests: {} };
  const server = createServer((req, res) => {
    let body = "";
    req.on("data", (d) => (body += d));
    req.on("end", () => {
      seen.auth.add(req.headers.authorization);
      const sent = JSON.parse(body);
      seen.requests[sent.model] = (seen.requests[sent.model] ?? 0) + 1;
      // "m-reset" drops the connection without answering, after the request has gone out.
      if (sent.model === "m-reset") {
        req.socket.destroy();
        return;
      }
      // "m-slow" starts an answer and never finishes it.
      if (sent.model === "m-slow") {
        res.setHeader("Content-Type", "application/json");
        res.write("{");
        setTimeout(() => res.destroy(), 3000);
        return;
      }
      seen.tools.push((sent.tools ?? []).map((t) => t.function.name));
      (seen.routes[sent.model] ??= new Set()).add(JSON.stringify(sent.provider ?? null));
      const last = sent.messages.at(-1);
      // "m-flaky" is a host that fails once, halfway through a round: after a tool call.
      if (sent.model === "m-flaky" && last.role === "tool" && !seen.flaked) {
        seen.flaked = true;
        res.statusCode = 400;
        res.end(JSON.stringify({ error: { message: "No endpoints found for this route" } }));
        return;
      }
      let message;
      if (last.role === "tool") {
        seen.toolAnswers.push(last.content);
        seen.thinkingBack[sent.model] = sent.messages.at(-2).reasoning_details;
        message = { content: "```cairn\nint SumOfEvens(List<int> nums) => 0;\n```" };
      } else if (sent.tools && sent.messages.filter((m) => m.role === "user").length === 1) {
        message = {
          content: null,
          reasoning_details: [{ type: "reasoning.text", text: "ask the compiler first" }],
          tool_calls: [{ id: "c1", type: "function", function: { name: "check", arguments: JSON.stringify({ file: "solution.crn", text: "int F() => null;" }) } }],
        };
      } else if (last.content.includes("hidden tests fail")) {
        // The plain condition comes first: its round-one answer came with thinking.
        seen.answerThinking[sent.model] ??= sent.messages.at(-2).reasoning;
        message = { content: "Fixed.\n```cairn\n" + solution + "```" };
      } else {
        message = { content: "```cairn\nint SumOfEvens(List<int> nums) => 0;\n```", reasoning: "zero is a start" };
      }
      // "m-cut" runs out of length before writing any code.
      const finish = sent.model === "m-cut" ? "length" : "stop";
      if (sent.model === "m-cut") message = { content: "Let me think about this carefully, step by step, and" };
      res.setHeader("Content-Type", "application/json");
      // "m-billed" is a provider that says what each request cost, as OpenRouter does.
      // "m-long" is a host that ignores max_tokens and writes 50,000.
      const usage = {
        prompt_tokens: 1000,
        completion_tokens: sent.model === "m-long" ? 50_000 : 100,
        ...(sent.model === "m-billed" ? { cost: 0.0005 } : {}),
      };
      res.end(JSON.stringify({ choices: [{ message, finish_reason: finish }], usage }));
    });
  });
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const models = join(dir, "models.json");
  const base = `http://127.0.0.1:${server.address().port}`;
  const route = { order: ["maker"], allow_fallbacks: false };
  writeFileSync(models, JSON.stringify({
    models: [
      { id: "local", provider: "openai", base, model: "m", key: "BENCH_TEST_KEY", price: { input: 1, output: 10 } },
      { id: "billed", provider: "openai", base, model: "m-billed", route, key: "BENCH_TEST_KEY", price: { input: 1, output: 10 } },
      { id: "flaky", provider: "openai", base, model: "m-flaky", key: "BENCH_TEST_KEY", price: { input: 1, output: 10 } },
      { id: "slow", provider: "openai", base, model: "m-slow", key: "BENCH_TEST_KEY", price: { input: 1, output: 10 } },
      { id: "long", provider: "openai", base, model: "m-long", key: "BENCH_TEST_KEY", price: { input: 1, output: 10 } },
      { id: "reset", provider: "openai", base, model: "m-reset", key: "BENCH_TEST_KEY", price: { input: 1, output: 10 } },
      { id: "cut", provider: "openai", base, model: "m-cut", key: "BENCH_TEST_KEY", price: { input: 1, output: 10 } },
      { id: "typo", provider: "openai", base, model: "m", key: "BENCH_TEST_KEY", price: { in: 1, out: 10 } },
      { id: "unpriced", provider: "openai", base: "http://127.0.0.1:1", model: "m", key: "BENCH_TEST_KEY", price: null },
    ],
  }));
  const paid = (args) =>
    harness(["--models-file", models, "--tasks", "001-sum-of-evens", ...args], { BENCH_TEST_KEY: KEY });

  try {
    await test("a model with no price isn't run", async () => {
      const r = await paid(["--models", "unpriced", "--max-dollars", "1"]);
      assert.equal(r.code, 2);
      assert.match(r.out, /has no price/);
    });

    await test("a model that costs money needs --max-dollars", async () => {
      const r = await paid(["--models", "local"]);
      assert.equal(r.code, 2);
      assert.match(r.out, /--max-dollars/);
    });

    await test("a chat model: tool calls reach cairn mcp, tokens and dollars add up", async () => {
      const out = join(dir, "paid.json");
      const r = await paid(["--models", "local", "--max-dollars", "1", "--out", out, "--quiet"]);
      assert.equal(r.code, 0, r.out);
      const [plain, mcp] = read(out).attempts;
      // Plain: wrong, then right once the failing tests are named.
      assert.equal(plain.passedRound, 2);
      assert.equal(plain.rounds[0].outcome, "tests-fail");
      assert.equal(plain.toolCalls, 0);
      // With the compiler: one call answered by cairn mcp itself, then the same two rounds.
      assert.equal(mcp.toolCalls, 1);
      assert.equal(mcp.passedRound, 2);
      assert.ok(seen.toolAnswers.some((t) => t.includes("C0113")), seen.toolAnswers.join("\n"));
      assert.ok(seen.tools.some((t) => t.includes("check") && t.includes("explain") && !t.includes("test")));
      // 1,000 tokens in at $1 and 100 out at $10 per million is $0.002 a request.
      assert.equal(plain.dollars.toFixed(4), "0.0040");
      assert.equal(mcp.dollars.toFixed(4), "0.0060");
      // The key went to the server, and nowhere else.
      assert.deepEqual([...seen.auth], [`Bearer ${KEY}`]);
      assert.doesNotMatch(readFileSync(out, "utf8") + r.out, new RegExp(KEY));
      // The server didn't say what the requests cost, so each round says it was counted at the
      // listed price.
      assert.deepEqual(plain.rounds.map((r) => r.atListPrice), [1, 1]);
      // No route in models.json, so none is sent; the thinking went back with the tool call.
      assert.deepEqual([...seen.routes.m], ["null"]);
      assert.deepEqual(seen.thinkingBack.m, [{ type: "reasoning.text", text: "ask the compiler first" }]);
      // And with a plain answer, so a host that wants every turn's thinking gets it.
      assert.equal(seen.answerThinking.m, "zero is a start");
    });

    await test("a provider's own bill is counted, and the route goes with every request", async () => {
      const out = join(dir, "billed.json");
      const r = await paid(["--models", "billed", "--max-dollars", "1", "--out", out, "--quiet"]);
      assert.equal(r.code, 0, r.out);
      const [plain, mcp] = read(out).attempts;
      // $0.0005 a request as billed, not the $0.002 the listed price makes it.
      assert.equal(plain.dollars.toFixed(4), "0.0010");
      assert.equal(mcp.dollars.toFixed(4), "0.0015");
      assert.ok(mcp.rounds.every((r) => r.atListPrice === undefined));
      assert.deepEqual([...seen.routes["m-billed"]], [JSON.stringify(route)]);
    });

    await test("an attempt that ended in an error is tried again, and what it spent still counts", async () => {
      const out = join(dir, "flaky.json");
      const first = await paid(["--models", "flaky", "--max-dollars", "1", "--out", out, "--quiet"]);
      assert.equal(first.code, 0, first.out);
      const broken = read(out).attempts.find((a) => a.condition === "mcp");
      assert.match(broken.error, /400/);
      // The tool call before the error was paid for, though no round was recorded.
      assert.equal(broken.rounds.length, 0);
      assert.equal(broken.dollars.toFixed(4), "0.0020");
      const second = await paid(["--models", "flaky", "--max-dollars", "1", "--out", out, "--quiet"]);
      assert.equal(second.code, 0, second.out);
      const after = read(out);
      assert.deepEqual(after.attempts.map((a) => [a.condition, a.passedRound, a.error]), [["plain", 2, undefined], ["mcp", 2, undefined]]);
      assert.equal(after.failed.length, 1);
      assert.equal(after.failed[0].dollars.toFixed(4), "0.0020");
    });

    await test("an answer that never arrives is counted at the most it could cost, and not sent again", async () => {
      const out = join(dir, "slow.json");
      const r = await harness(
        ["--models-file", models, "--tasks", "001-sum-of-evens", "--models", "slow", "--max-dollars", "1", "--out", out, "--quiet"],
        { BENCH_TEST_KEY: KEY, CAIRN_BENCH_REQUEST_SECONDS: "1" },
      );
      assert.equal(r.code, 0, r.out);
      const attempts = read(out).attempts;
      assert.equal(attempts.length, 2);
      for (const a of attempts) {
        assert.match(a.error, /may still have charged/);
        // 16,000 tokens out at $10 a million is $0.16, before the input.
        assert.ok(a.dollars > 0.16 && a.dollars < 0.2, String(a.dollars));
      }
      // One request for each attempt: none was sent twice.
      assert.equal(seen.requests["m-slow"], 2);
    });

    await test("a mistyped price is refused rather than turning the budget off", async () => {
      const r = await paid(["--models", "typo", "--max-dollars", "1"]);
      assert.equal(r.code, 2, r.out);
      assert.match(r.out, /must be \{"input"/);
    });

    await test("a connection dropped after sending counts at its worst, and isn't resent", async () => {
      const out = join(dir, "reset.json");
      const r = await paid(["--models", "reset", "--conditions", "plain", "--max-dollars", "1", "--out", out, "--quiet"]);
      assert.equal(r.code, 0, r.out);
      const [a] = read(out).attempts;
      assert.match(a.error, /may still have charged/);
      assert.ok(a.dollars > 0.16, String(a.dollars));
      assert.equal(seen.requests["m-reset"], 1);
    });

    await test("a reply cut off before any code is told so", async () => {
      const out = join(dir, "cut.json");
      const r = await paid(["--models", "cut", "--conditions", "plain", "--rounds", "1", "--max-dollars", "1", "--out", out, "--quiet"]);
      assert.equal(r.code, 0, r.out);
      const [round] = read(out).attempts[0].rounds;
      assert.equal(round.outcome, "no-code");
      assert.equal(round.cutOff, true);
    });

    await test("going past the limit on an over-long first answer is reported, not passed over", async () => {
      // The worst case before any answer is 16,000 tokens ($0.17); this host writes 50,000
      // ($0.50), past a $0.30 limit. The run says so and fails.
      const out = join(dir, "over.json");
      const r = await paid(["--models", "long", "--max-dollars", "0.30", "--out", out]);
      assert.equal(r.code, 3, r.out);
      assert.match(r.out, /past --max-dollars \$0.3/);
    });

    await test("a host that writes past max_tokens raises the worst case, and a stopped attempt's cost is kept", async () => {
      // The first answer is 50,000 tokens ($0.50), though at most 16,000 ($0.16) were asked
      // for. The second round could cost as much again, which a $0.70 limit doesn't allow.
      const out = join(dir, "long.json");
      const before = seen.requests["m-long"] ?? 0;
      const r = await paid(["--models", "long", "--max-dollars", "0.70", "--out", out]);
      assert.equal(r.code, 3, r.out);
      assert.match(r.out, /Stopped to stay inside --max-dollars/);
      assert.equal(seen.requests["m-long"], before + 1);
      const got = read(out);
      assert.equal(got.attempts.length, 0);
      assert.equal(got.failed.length, 1);
      assert.equal(got.failed[0].dollars.toFixed(3), "0.501");
      assert.equal(got.failed[0].rounds[0].overLimit, 50_000);
    });

    await test("the run stops before a request that could pass the limit", async () => {
      // The first request could cost about $0.18 (16,000 tokens out at $10 a million), so a
      // limit of $0.10 stops the run before it sends anything.
      const out = join(dir, "capped.json");
      const before = seen.auth.size + seen.tools.length;
      const r = await paid(["--models", "local", "--max-dollars", "0.10", "--out", out]);
      assert.equal(r.code, 3, r.out);
      assert.match(r.out, /Stopped to stay inside --max-dollars/);
      assert.equal(read(out).attempts.length, 0);
      assert.equal(seen.auth.size + seen.tools.length, before, "a request was sent");
    });
  } finally {
    server.close();
  }
} finally {
  rmSync(dir, { recursive: true, force: true });
}
console.log(`${passed} tests passed`);
