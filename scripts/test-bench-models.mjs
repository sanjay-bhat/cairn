// Tests the model benchmark's harness (scripts/bench-models.mjs) without calling any model:
// the offline stand-ins, and a local server that answers like a chat completions API. It
// checks that the tasks hold, that the rounds and tool calls are counted, that money stops
// the run where it should, and that the key reaches the server and nothing else.
//
//   node scripts/test-bench-models.mjs [--cairn <compiler>]

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { evaluate, extractCode } from "./bench-models.mjs";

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

  await test("a run given the same file again skips what is done", async () => {
    const out = join(dir, "fake.json");
    const r = await harness(["--models", "fake-perfect,fake-learner", "--tasks", "001-sum-of-evens", "--out", out]);
    assert.equal(r.code, 0, r.out);
    assert.equal(read(out).attempts.length, 4);
    assert.doesNotMatch(r.out, /#1: passed/);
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
      const later = evaluate(CAIRN, 'int F() {\n    let d = Duration.Seconds(4);\n    Console.Print($"{d}");\n    return 1;\n}', task, work);
      assert.equal(later.outcome, "needs-later-phase", later.feedback);
      assert.match(later.feedback, /can't build yet/);
    } finally {
      rmSync(work, { recursive: true, force: true });
    }
  });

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
      res.setHeader("Content-Type", "application/json");
      // "m-billed" is a provider that says what each request cost, as OpenRouter does.
      // "m-long" is a host that ignores max_tokens and writes 50,000.
      const usage = {
        prompt_tokens: 1000,
        completion_tokens: sent.model === "m-long" ? 50_000 : 100,
        ...(sent.model === "m-billed" ? { cost: 0.0005 } : {}),
      };
      res.end(JSON.stringify({ choices: [{ message }], usage }));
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

    await test("a host that writes past max_tokens raises the worst case, and a stopped attempt's cost is kept", async () => {
      // The first answer is 50,000 tokens ($0.50), though at most 16,000 ($0.16) were asked
      // for. The second round could cost as much again, which a $0.70 limit doesn't allow.
      const out = join(dir, "long.json");
      const r = await paid(["--models", "long", "--max-dollars", "0.70", "--out", out]);
      assert.equal(r.code, 3, r.out);
      assert.match(r.out, /Stopped to stay inside --max-dollars/);
      assert.equal(seen.requests["m-long"], 1);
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
