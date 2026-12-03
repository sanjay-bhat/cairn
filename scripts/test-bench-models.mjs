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

  // A local server in place of a provider: a tool call, then a wrong answer, then the right one.
  const solution = readFileSync(join(ROOT, "bench/models/tasks/001-sum-of-evens/solution.crn"), "utf8");
  const seen = { auth: new Set(), tools: [], toolAnswers: [] };
  const server = createServer((req, res) => {
    let body = "";
    req.on("data", (d) => (body += d));
    req.on("end", () => {
      seen.auth.add(req.headers.authorization);
      const sent = JSON.parse(body);
      seen.tools.push((sent.tools ?? []).map((t) => t.function.name));
      const last = sent.messages.at(-1);
      let message;
      if (last.role === "tool") {
        seen.toolAnswers.push(last.content);
        message = { content: "```cairn\nint SumOfEvens(List<int> nums) => 0;\n```" };
      } else if (sent.tools && sent.messages.filter((m) => m.role === "user").length === 1) {
        message = {
          content: null,
          tool_calls: [{ id: "c1", type: "function", function: { name: "check", arguments: JSON.stringify({ file: "solution.crn", text: "int F() => null;" }) } }],
        };
      } else if (last.content.includes("hidden tests fail")) {
        message = { content: "Fixed.\n```cairn\n" + solution + "```" };
      } else {
        message = { content: "```cairn\nint SumOfEvens(List<int> nums) => 0;\n```" };
      }
      res.setHeader("Content-Type", "application/json");
      res.end(JSON.stringify({ choices: [{ message }], usage: { prompt_tokens: 1000, completion_tokens: 100 } }));
    });
  });
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  const models = join(dir, "models.json");
  writeFileSync(models, JSON.stringify({
    models: [
      { id: "local", provider: "openai", base: `http://127.0.0.1:${server.address().port}`, model: "m", key: "BENCH_TEST_KEY", price: { input: 1, output: 10 } },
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
