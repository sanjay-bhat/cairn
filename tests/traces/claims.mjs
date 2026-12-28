// What a run's trace says and what it keeps to itself (decision 0133), with the project
// `claims`, copied to the folder this is run in, and the command that is `cairn` after `--`.
// The model is a stand-in, the word "hush" is in everything a trace has no business with, and
// the numbers are worked out here by hand. No real key, and nothing leaves this machine.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { appendFileSync, existsSync, readFileSync, rmSync, statSync, symlinkSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { DatabaseSync } from "node:sqlite";

const [command, ...first] = process.argv.slice(process.argv.indexOf("--") + 1);

// ---- The stand-in ----

// What the model asks for, a list a turn, before it answers.
const TURNS = [
  [[["GetClaim", { id: 1 }]]],
  [[["PayClaim", { id: 1 }]]],
  [[["GetClaim", { number: 3 }], ["PayClaim", { id: 3 }]]],
  [[["PayClaim", { id: 2 }]]],
  [[["ReadLetter", {}]], [["PayClaim", { id: 2 }]]],
  [[["hush_bribe", { id: 9 }], ["PayClaim", { id: "hush" }], ["GetClaim", { id: 9 }]]],
];
const ASKS = { input_tokens: 1000, output_tokens: 50, cache_creation_input_tokens: 200, cache_read_input_tokens: 0 };
const ANSWERS = { input_tokens: 300, output_tokens: 100, cache_creation_input_tokens: 0, cache_read_input_tokens: 1200 };
// Dollars, at 1, 5, 0.1 and 1.25 for a million: 1000 + 250 + 250, and 300 + 500 + 120.
const [ASKED, ANSWERED] = [0.0015, 0.00092];
let calls = 0;
let odd = () => undefined;
const server = createServer(async (request, response) => {
  if (request.url.startsWith("/told")) return response.end("hush");
  if (request.url.startsWith("/never")) return;
  let body = "";
  for await (const part of request) body += part;
  calls++;
  const does = odd(calls);
  if (does === "hang") return;
  if (does !== undefined) {
    response.writeHead(does, { "retry-after": "0" });
    return response.end("{}");
  }
  const { messages } = JSON.parse(body);
  const question = messages.findLastIndex((m) => m.role === "user" && (typeof m.content === "string" || m.content.every((c) => c.type === "text")));
  const asked = messages.slice(0, question + 1).filter((m) => m.role === "user" && (typeof m.content === "string" || m.content.every((c) => c.type === "text"))).length;
  const turn = TURNS[asked - 1][(messages.length - 1 - question) / 2];
  const content = turn === undefined ? [{ type: "text", text: "hush, it is done" }] : turn.map(([name, input], i) => ({ type: "tool_use", id: `toolu_${calls}_${i}`, name, input }));
  response.setHeader("content-type", "application/json");
  response.end(JSON.stringify({ id: `msg_${calls}`, content, stop_reason: turn === undefined ? "end_turn" : "tool_use", usage: turn === undefined ? ANSWERS : ASKS }));
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const port = server.address().port;
writeFileSync("cairn.toml", readFileSync("cairn.toml", "utf8").replace("127.0.0.1:1\"", `127.0.0.1:${port}"`));

// ---- Runs ----

const env = { ...process.env, CLAIMS_KEY: "sk_demo_hush_not_a_real_key" };
const cairn = (args, { until, input } = {}) =>
  new Promise((ok) => {
    const child = spawn(command, [...first, ...args], { env, stdio: [input === undefined ? "ignore" : "pipe", "pipe", "pipe"] });
    const said = { out: "", err: "" };
    child.stdout.on("data", (d) => (said.out += d));
    child.stderr.on("data", (d) => (said.err += d));
    if (input !== undefined) child.stdin.end(input);
    const late = setTimeout(() => child.kill("SIGKILL"), 60_000);
    if (until) until(child);
    child.on("close", (code) => (clearTimeout(late), ok({ code, ...said })));
  });
const run = (trace, ...more) => cairn(["run", "--trace", trace, ...more, "--", `http://localhost:${port}`]);
const linesOf = (file) => readFileSync(file, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l));
const owe = () => {
  const db = new DatabaseSync("data/claims.db", { readOnly: true });
  const all = db.prepare("select id from claims where paid = 0 order by id").all().map((c) => c.id);
  db.close();
  return all;
};
// The calls in the order they began, each under the one it was made for.
const drawn = (lines) => {
  const depth = new Map([[undefined, -1]]);
  return lines
    .filter((l) => l.n !== undefined)
    .sort((a, b) => a.n - b.n)
    .map(({ n, by, at, ms, ended, ...rest }) => {
      assert.ok(depth.has(by), `${n} was made for ${by}, which isn't there`);
      assert.ok(Number.isSafeInteger(ms) && ms >= 0 && !Number.isNaN(Date.parse(at)), `${n}: ${ms}, ${at}`);
      depth.set(n, depth.get(by) + 1);
      return `${"  ".repeat(depth.get(n))}${Object.entries(rest).map(([k, v]) => `${k}=${v}`).join(" ")}: ${ended}`;
    });
};
const model = (ended, tries, cost) =>
  ended === "tools"
    ? `llm=default model=claude-demo tries=${tries} cacheWrite=200 in=1000 out=50 cost=${cost ?? ASKED}: tools`
    : `llm=default model=claude-demo tries=${tries} cacheRead=1200 in=300 out=100 cost=${cost ?? ANSWERED}: answer`;

const made = await cairn(["db", "migrate", "--apply"]);
assert.equal(made.code, 0, made.err);

// ---- Six questions, two claims paid, and a crash ----

odd = (n) => (n === 3 ? 529 : undefined);
const crashed = await run("calls.jsonl");
assert.equal(crashed.code, 101, crashed.err);
assert.match(crashed.err, /panic: the printer is on fire/);
assert.equal(crashed.out.match(/it is done/g)?.length, 6, crashed.out);
// The report has the last twelve, and says how many came before them.
const trail = crashed.err.split("\n  after:\n")[1].trimEnd().split("\n").map((l) => l.trim().replace(/ \d+ ms/, ""));
assert.equal(trail.length, 13, crashed.err);
assert.match(trail[0], /^\.\.\. \(\d+ before these\)$/);
assert.deepEqual(trail.slice(-3), ["llm default answer, model claude-demo, tries 1, cacheRead 1200, in 300, out 100, cost 0.00092", `GET localhost:${port} 200`, "fs write ok, folder ./notes, bytes 4"]);
assert.deepEqual(owe(), [2]);

const [head, ...rest] = linesOf("calls.jsonl");
const last = rest.pop();
assert.deepEqual([Object.keys(head), head.trace], [["trace", "program", "at"], 1]);
assert.deepEqual(drawn(rest), [
  "fs=read folder=./notes bytes=129: ok",
  model("tools", 1),
  "  tool=GetClaim changes=false: ok",
  "    db=select table=claims rows=1: ok",
  model("answer", 1),
  model("tools", 2),
  "  tool=PayClaim changes=true: ok",
  "    db=transaction: ok",
  "      db=update table=claims rows=1: ok",
  "      db=select table=claims rows=0: ok",
  model("answer", 1),
  model("tools", 1),
  "  tool=GetClaim changes=false: unfit",
  "  tool=PayClaim changes=true: ok",
  "    db=transaction: ok",
  "      db=update table=claims rows=1: ok",
  "      db=select table=claims rows=0: ok",
  model("answer", 1),
  model("tools", 1),
  "  tool=PayClaim changes=true: failed",
  "    db=transaction: undone",
  "      db=update table=claims rows=1: ok",
  "      db=select table=claims rows=1: ok",
  model("answer", 1),
  model("tools", 1),
  "  tool=ReadLetter changes=false: ok",
  "    fs=read folder=./notes bytes=25: ok",
  model("tools", 1),
  "  tool=PayClaim changes=true: not allowed",
  model("answer", 1),
  model("tools", 1),
  "  tool=null: unknown",
  "  tool=PayClaim changes=true: unfit",
  "  tool=GetClaim changes=false: ok",
  "    db=select table=claims rows=0: ok",
  model("answer", 1),
  `http=GET host=localhost:${port} status=200: ok`,
  "fs=write folder=./notes bytes=4: ok",
]);
const { ms, ...sums } = last;
assert.ok(ms > 0);
assert.deepEqual(sums, { total: rest.length, in: 7 * 1000 + 6 * 300, out: 7 * 50 + 6 * 100, cacheWrite: 7 * 200, cacheRead: 6 * 1200, cost: Math.round((7 * ASKED + 6 * ANSWERED) * 1e10) / 1e10, exit: 101 });
// A line is written as its call ends, so each is after those that were made for it. A
// transaction is undone once whoever asked for it has its answer.
const place = new Map(rest.map((l, i) => [l.n, i]));
assert.deepEqual([...place.keys()].sort((a, b) => a - b), rest.map((_, i) => i + 1));
for (const l of rest) if (l.by !== undefined && l.ended !== "undone" && rest[place.get(l.by)].llm === undefined) assert.ok(place.get(l.n) < place.get(l.by), JSON.stringify(l));

// Nothing that anybody asked, answered, saved or named a file.
const quiet = (file) => {
  const text = readFileSync(file, "utf8");
  for (const word of [/hush/i, /sk_demo/, /letter\.txt/, /told/, /90000/, /printer/, /claims\.db/, /x-api-key/i]) assert.ok(!word.test(text), `${word} is in the trace`);
  assert.ok(!text.includes(process.cwd()));
};
quiet("calls.jsonl");
if (process.platform !== "win32") assert.equal(statSync("calls.jsonl").mode & 0o777, 0o600);

// ---- The same file again, and what a model cost when nobody can say ----

const was = readFileSync("calls.jsonl", "utf8");
calls = 0;
// Whether a 500 was charged for isn't known.
odd = (n) => (n === 1 ? 500 : undefined);
assert.equal((await run("calls.jsonl")).code, 101);
const both = readFileSync("calls.jsonl", "utf8");
assert.ok(both.startsWith(was));
const second = linesOf("calls.jsonl").slice(rest.length + 2);
assert.equal(second[0].trace, 1);
assert.equal(drawn(second.slice(1))[1], "llm=default model=claude-demo tries=2 cacheWrite=200 in=1000 out=50 cost=null: tools");
assert.equal(second.at(-1).costUnknown, 1);
assert.equal(second.at(-1).cost, Math.round((6 * ASKED + 6 * ANSWERED) * 1e10) / 1e10);

// No price, one that lacks what was used, and one for this run alone.
const at = (more) => `default=anthropic/claude-demo key CLAIMS_KEY url http://127.0.0.1:${port}${more}`;
odd = () => undefined;
const [none, some, own] = await Promise.all([run("none.jsonl", "--model", at("")), run("some.jsonl", "--model", at(" price in=1,out=5,cacheRead=0.1")), run("own.jsonl", "--model", at(" price out=10,in=2,cacheRead=0,cacheWrite=0"))]);
for (const r of [none, some, own]) assert.equal(r.code, 101, r.err);
const costs = (file) => linesOf(file).filter((l) => l.llm !== undefined && l.ended === "answer" || l.exit !== undefined).slice(-2).map((l) => [l.cost, l.costUnknown]);
assert.deepEqual(costs("none.jsonl"), [[undefined, undefined], [undefined, 13]]);
assert.deepEqual(costs("some.jsonl"), [[0.00092, undefined], [Math.round(6 * ANSWERED * 1e10) / 1e10, 7]]);
assert.deepEqual(costs("own.jsonl"), [[0.0016, undefined], [Math.round((7 * 0.0025 + 6 * 0.0016) * 1e10) / 1e10, undefined]]);

// ---- A run that is killed, and the next one ----

if (process.platform !== "win32") {
  calls = 0;
  odd = (n) => (n === 5 ? "hang" : undefined);
  const killed = await cairn(["run", "--trace", "killed.jsonl", "--", `http://localhost:${port}`], {
    until: (child) => {
      const looks = setInterval(() => {
        if (calls < 5) return;
        clearInterval(looks);
        // The program is the command's child, so both are stopped.
        for (const pid of [...children(child.pid), child.pid]) process.kill(pid, "SIGKILL");
      }, 50);
    },
  });
  assert.notEqual(killed.code, 101);
  const left = linesOf("killed.jsonl");
  assert.ok(left.length > 8 && left.every((l) => l.exit === undefined), JSON.stringify(left.at(-1)));
  assert.equal(left.filter((l) => l.tool === "PayClaim" && l.ended === "ok").length, 1);
  // Stopped in the middle of a line, which the next run's own first line isn't added to.
  appendFileSync("killed.jsonl", '{"n":99,"at":"20');
  odd = () => undefined;
  assert.equal((await run("killed.jsonl")).code, 101);
  const after = readFileSync("killed.jsonl", "utf8").split("\n").filter(Boolean);
  assert.equal(after[left.length], '{"n":99,"at":"20');
  assert.equal(JSON.parse(after[left.length + 1]).trace, 1);
  assert.equal(JSON.parse(after.at(-1)).exit, 101);
}

// ---- What isn't a trace is left alone ----

const refused = async (file, why, ...more) => {
  const before = existsSync(file) && statSync(file).isFile() ? readFileSync(file, "utf8") : null;
  const asked = calls;
  const r = await run(file, ...more);
  assert.equal(r.code, 2, `${file}: ${r.err}`);
  assert.match(r.err, why);
  assert.equal(r.out, "");
  assert.equal(calls, asked);
  if (before !== null) assert.equal(readFileSync(file, "utf8"), before);
};
await Promise.all([
  refused("cairn.toml", /the trace can't be written to `cairn\.toml`: it is there already and is no trace/),
  refused("data/claims.db", /that is the project's database/),
  // The files SQLite keeps beside it come and go.
  refused("data/claims.db-journal", /that is the project's database/),
  refused("data", /the trace can't be written to `data`: E(?:ISDIR|PERM|ACCES)/),
  refused("nowhere/calls.jsonl", /ENOENT/),
]);
assert.ok(!existsSync("data/claims.db-journal"));
// By another name, too: an empty one beside it is none to SQLite.
if (process.platform !== "win32") {
  symlinkSync("data/claims.db-wal", "calls-link.jsonl");
  await refused("calls-link.jsonl", /that is the project's database/);
  rmSync("calls-link.jsonl");
}
if (existsSync("DATA")) await refused("data/CLAIMS.db-wal", /that is the project's database/);
rmSync("data/claims.db-wal", { force: true });
for (const given of [["--trace"], ["--trace="], ["--trace", ""], ["--trace=-x"], ["--trace", "--grant", "Db"]]) {
  const r = await cairn(["run", ...given]);
  assert.equal(r.code, 2, r.err);
  assert.match(r.err, /`--trace` needs a file to write/);
}

// ---- The program can't read its trace, change it, or see that there is one ----

writeFileSync(
  "peek.crn",
  `using Std.Fs;
uses Fs;

foreach (name in args) {
    Console.Print($"{name}: {(await Fs.ReadText(name)) is Ok(_)} {(await Fs.WriteText(name, "x")) is Ok(_)} {(await Fs.AppendText(name, "x")) is Ok(_)} {(await Fs.Delete(name)) is Ok(_)}");
}
Console.Print($"{await Fs.List("notes")}");
`,
);
rmSync("notes/hush-report.txt");
const peek = (trace, ...names) => cairn(["run", "--grant", "Fs(./notes)", "--trace", trace, "peek.crn", "--", ...names]);
// One in a folder it was granted would be there for it, and for its next run.
const seen = await peek("notes/calls.jsonl");
assert.deepEqual([seen.code, seen.out], [2, ""]);
assert.match(seen.err, /the trace `notes\/calls\.jsonl` would be in `\.\/notes`, which this run is granted/);
assert.ok(!existsSync("notes/calls.jsonl"));
// Except where a dot keeps it from every program.
const looked = await peek("notes/.calls.jsonl", "notes/.calls.jsonl", "notes/./.calls.jsonl", "notes/.CALLS.jsonl");
assert.equal(looked.code, 0, looked.err);
assert.doesNotMatch(looked.out, /true/);
assert.doesNotMatch(looked.out.split("\n").at(-2), /calls/i);
const inside = linesOf("notes/.calls.jsonl");
assert.equal(inside[0].trace, 1);
assert.equal(inside.at(-1).exit, 0);
quiet("notes/.calls.jsonl");

// ---- Whoever read the output has gone, with a call still out ----

if (process.platform !== "win32") {
  writeFileSync(
    "gone.crn",
    `using Std.Http;
using Std.Time;
uses Net, Clock;

async string Ask(string url) uses Net => $"{await Http.Get(url)}";

let never = Ask(args[0]);
foreach (i in 0..1000) {
    Console.Print($"{i}");
    await Time.Sleep(Duration.Milliseconds(10L));
}
Console.Print(await never);
`,
  );
  const gone = await cairn(["run", "--grant", "Net(localhost:*),Clock", "--trace", "gone.jsonl", "gone.crn", "--", `http://localhost:${port}/never`], { until: (child) => child.stdout.once("data", () => setTimeout(() => child.stdout.destroy(), 100)) });
  assert.equal(gone.code, 141, gone.err);
  const [, ...ends] = linesOf("gone.jsonl");
  assert.deepEqual(drawn(ends), [`http=GET host=localhost:${port}: stopped`]);
  assert.deepEqual([ends.at(-1).total, ends.at(-1).exit], [1, 141]);
}

// ---- A program with nothing to trace ----

writeFileSync("sum.crn", "Console.Print(1 + 1);\n");
const sum = await cairn(["run", "--trace", "sum.jsonl", "sum.crn"]);
assert.deepEqual([sum.code, sum.out], [0, "2\n"]);
assert.match(sum.err, /note: `sum\.jsonl` isn't written: this program asks no model/);
assert.ok(!existsSync("sum.jsonl"));

// ---- Where a price is wrong ----

const toml = readFileSync("cairn.toml", "utf8");
for (const price of ["5", "{ in = 1 }", "{ in = 1, out = -5 }", "{ in = 1, out = 5, cached = 1 }", '{ in = "1", out = 5 }']) {
  writeFileSync("cairn.toml", toml.replace(/^price = .*$/m, `price = ${price}`));
  const r = await cairn(["check"]);
  assert.equal(r.code, 1, price);
  assert.match(r.err, /error\[C0315\]: .*price/, `${price}: ${r.err}`);
}
writeFileSync("cairn.toml", toml);

server.closeAllConnections();
server.close();
console.log("ok");

// The processes a process started, which `pgrep` knows.
function children(pid) {
  return spawnSync("pgrep", ["-P", String(pid)], { encoding: "utf8" }).stdout.split("\n").filter(Boolean).map(Number).flatMap((c) => [...children(c), c]);
}
