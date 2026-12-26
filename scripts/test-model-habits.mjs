// Tests scripts/model-habits.mjs without a model: a server that answers like Anthropic's
// batches does. It checks that nothing is sent past a limit, that the ledger holds what was
// spent, that the key goes to that server alone, and that the judging tells a mended program
// from a gutted one.
//
//   node scripts/test-model-habits.mjs [--cairn <compiler>]

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { errorsIn, mended, spent, uncommented } from "./model-habits.mjs";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const at = process.argv.indexOf("--cairn");
const CAIRN = at > 0 ? resolve(process.argv[at + 1]) : join(ROOT, "target/debug/cairn");
const KEY = "test-key-that-must-not-leak";
const dir = mkdtempSync(join(tmpdir(), "cairn-habits-test-"));
const run = join(dir, "run");
const ledger = join(dir, "ledger.jsonl");
const rows = (file) => readFileSync(file, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l));

const seen = { keys: new Set(), batches: [], polls: 0 };
let status = 200;
const server = createServer(async (req, res) => {
  let body = "";
  for await (const chunk of req) body += chunk;
  seen.keys.add(req.headers["x-api-key"]);
  const say = (value) => res.end(typeof value === "string" ? value : JSON.stringify(value));
  if (status !== 200) return res.writeHead(status).end('{"error":"no"}');
  if (req.method === "POST") {
    seen.batches.push(JSON.parse(body).requests);
    return say({ id: "msgbatch_1", processing_status: "in_progress" });
  }
  if (!req.url.endsWith("/results")) return say({ processing_status: seen.polls++ === 0 ? "in_progress" : "ended", request_counts: {} });
  // The first of each three is mended, the second is emptied, the third was never answered.
  say(seen.batches[0].map((r, i) => JSON.stringify({
    custom_id: r.custom_id,
    result: i % 3 === 2 ? { type: "expired" } : {
      type: "succeeded",
      message: {
        model: "served-1", stop_reason: "end_turn", usage: { input_tokens: 1000, output_tokens: 1000 },
        content: [{ type: "thinking", thinking: "" }, { type: "text", text: i % 3 === 0 ? 'Here:\n```cairn\nlet name = "cairn";\nConsole.Print(name);\n```' : "I can't." }],
      },
    },
  })).join("\n") + "\n");
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const base = `http://127.0.0.1:${server.address().port}`;
const command = (name, ...args) => new Promise((ok) => {
  const p = spawn(process.execPath, [join(ROOT, "scripts/model-habits.mjs"), name, "--run", run, "--cairn", CAIRN, "--base", base, "--ledger", ledger, ...args], { env: { ...process.env, ANTHROPIC_API_KEY: KEY } });
  let out = "";
  p.stdout.on("data", (d) => (out += d));
  p.stderr.on("data", (d) => (out += d));
  p.on("close", (code) => ok({ code, out }));
});
const ask = ["--set", "repairs", "--only", "C0102-unclosed-string", "--model", "claude-haiku-5-5", "--repeats", "3", "--step", "test"];

try {
  // Past the limit, nothing is sent and nothing is written.
  const capped = await command("send", ...ask, "--max-dollars", "0.0001");
  assert.equal(capped.code, 2, capped.out);
  assert.match(capped.out, /not sent/);
  assert.equal(seen.batches.length + seen.keys.size, 0);
  assert.equal(spent(ledger), 0);

  // Turned down costs nothing; a server that failed may have taken the batch in.
  status = 400;
  assert.notEqual((await command("send", ...ask, "--max-dollars", "1")).code, 0);
  assert.equal(spent(ledger), 0);
  status = 500;
  assert.notEqual((await command("send", ...ask, "--max-dollars", "1")).code, 0);
  const held = spent(ledger, "test");
  assert.ok(held > 0);
  status = 200;

  const sent = await command("send", ...ask, "--max-dollars", "1");
  assert.equal(sent.code, 0, sent.out);
  assert.equal(spent(ledger, "test"), 2 * held);
  assert.equal(spent(ledger, "another"), 0);
  const [question] = seen.batches[0];
  assert.match(question.params.messages[0].content, /The compiler says:[\s\S]*error\[C0102\]/);
  assert.equal(seen.batches[0].length, 3);

  const got = await command("collect", "--pause", "0.01");
  assert.equal(got.code, 0, got.out);
  // Two answers of 1,000 tokens each way, at half of $0.10 and $0.50 a million.
  assert.ok(Math.abs(spent(ledger, "test") - held - 0.0006) < 1e-12, String(spent(ledger, "test") - held));
  // Collected once, whatever is asked again.
  await command("collect", "--pause", "0.01");
  assert.equal(rows(join(run, "answers.jsonl")).length, 3);

  const judged = await command("judge", "--parts", "2");
  assert.equal(judged.code, 0, judged.out);
  assert.deepEqual(rows(join(run, "judged.jsonl")).map((j) => j.outcome).sort(), ["expired", "fixed", "no-code"]);
  assert.match((await command("tally")).out, /2\/3 {2}C0102-unclosed-string/);

  // No process it starts is given the key: this compiler says so if it is.
  const nosy = join(dir, "nosy");
  writeFileSync(nosy, '#!/bin/sh\n[ -z "$ANTHROPIC_API_KEY" ] || touch "$(dirname "$0")/was-given-the-key"\necho "error[C0102]: no" >&2\nexit 1\n', { mode: 0o755 });
  assert.equal((await command("send", ...ask, "--max-dollars", "1", "--dry", "--cairn", nosy)).code, 0);
  assert.ok(!existsSync(join(dir, "was-given-the-key")));

  assert.deepEqual([...seen.keys], [KEY]);
  for (const f of readdirSync(run)) assert.doesNotMatch(readFileSync(join(run, f), "utf8"), new RegExp(KEY));
  assert.doesNotMatch(sent.out + got.out + judged.out + readFileSync(ledger, "utf8"), new RegExp(KEY));

  const code = "record Pair(int A);\n\nint Twice(int a) => a * 2;\n\nConsole.Print(Twice(Pair(2).B));\n";
  assert.equal(mended(CAIRN, code, code.replace(".B", ".A")).outcome, "fixed");
  assert.deepEqual(mended(CAIRN, code, code).errors, ["C0203"]);
  assert.deepEqual(mended(CAIRN, code, "Console.Print(4);\n"), { outcome: "gutted", lost: ["Pair", "Twice"] });
  assert.equal(uncommented('// what is wrong\n/// kept\nlet a = """\n    // kept\n    """;\n'), '/// kept\nlet a = """\n    // kept\n    """;\n');
  assert.deepEqual(errorsIn(mended(CAIRN, code, code).feedback).map((e) => [e.code, e.line]), [["C0203", "Console.Print(Twice(Pair(2).B));"]]);
} finally {
  server.close();
  rmSync(dir, { recursive: true, force: true });
}
console.log("the model-habits script: every check passed");
