// What a program that holds a Cairn one is told of its calls (decision 0133):
// `node host.mjs <shop.mjs, built from shop.crn> <the word that starts it> [<its arguments>]`.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [loader, command, ...first] = process.argv.slice(2);
const { instantiate } = await import(pathToFileURL(resolve(loader)));
const server = createServer((request, response) => {
  if (request.url.startsWith("/never")) return;
  response.statusCode = Number(/\d+/.exec(request.url)?.[0] ?? 200);
  response.end("hush");
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const at = `http://localhost:${server.address().port}`;
const grant = ["Serve", "Net(localhost:*)", "Agent", "Clock"];
const output = { print() {}, write() {}, flush() {} };
// What is known of each before it is looked at: its number, its times.
const plain = ({ n, at: when, ms, ...rest }) => {
  assert.ok(Number.isSafeInteger(n) && n > 0 && ms >= 0 && !Number.isNaN(Date.parse(when)));
  return rest;
};
const got = (status) => ({ http: "GET", host: at.slice(7), status, ended: "ok" });

// Two of one program at once, each told of its own calls and no other's.
{
  const told = [[], []];
  const [one, two] = await Promise.all(told.map((all) => instantiate({ grant, output, trace: (line) => all.push(line) })));
  assert.deepEqual(await Promise.all([one.functions.Three(`${at}/201`), two.functions.Three(`${at}/202`), one.functions.Three(`${at}/203`)]), [[201, 201, 201], [202, 202, 202], [203, 203, 203]]);
  assert.deepEqual(told[1].map(plain), [got(202), got(202), got(202)]);
  assert.deepEqual(told[0].map((l) => plain(l).status).sort(), [201, 201, 201, 203, 203, 203]);
  assert.equal(new Set(told.flat().map((l) => l.n)).size, 9);
  // One that is left, and one that is refused.
  told[0].length = 0;
  assert.equal(await one.functions.Left(`${at}/never`), true);
  assert.deepEqual(await one.functions.Three("http://elsewhere.test/?by=hush"), [-1, -1, -1]);
  assert.deepEqual(told[0].map(plain), [{ http: "GET", host: at.slice(7), ended: "stopped" }, ...Array(3).fill({ http: "GET", host: "elsewhere.test", ended: "Refused" })]);
}

// What the host does with a line is no business of the program's, and it can't be told by a
// name on `Object.prototype`.
{
  let lines = 0;
  const made = await instantiate({ grant, output, trace: () => { lines++; throw new Error("hush"); } });
  assert.deepEqual(await made.functions.Three(`${at}/204`), [204, 204, 204]);
  assert.equal(lines, 3);
  for (const trace of ["calls.jsonl", null, {}]) await assert.rejects(instantiate({ grant, output, trace }), /`trace` is a function/);
  // Nor can one that sends it on, and hears later that it wasn't taken, end the host.
  const later = await instantiate({ grant, output, trace: async () => { lines++; throw new Error("hush"); } });
  assert.deepEqual(await later.functions.Three(`${at}/204`), [204, 204, 204]);
  await new Promise((ok) => setTimeout(ok, 20));
  assert.equal(lines, 6);
  Object.prototype.trace = () => assert.fail("told by the prototype");
  assert.deepEqual(await (await instantiate({ grant, output })).functions.Three(`${at}/200`), [200, 200, 200]);
  delete Object.prototype.trace;
}

// Requests: each line says whose it was, as the log does.
{
  const told = [];
  const made = await instantiate({ grant, output, trace: (line) => told.push(line), log() {}, serve: { listen: "127.0.0.1:0", instances: 2 } });
  made.call("main").catch(() => {});
  const { port } = await made.serve.listening;
  const id = (d) => d.repeat(32);
  const ask = (path, d, body) => fetch(`http://127.0.0.1:${port}${path}`, { headers: { traceparent: `00-${id(d)}-${"1".repeat(16)}-01`, accept: "application/json, text/event-stream", "content-type": "application/json" }, ...(body && { method: "POST", body: JSON.stringify({ jsonrpc: "2.0", id: 1, ...body }) }) }).then((r) => r.text());
  assert.deepEqual(await Promise.all(["a", "b", "c"].map((d, i) => ask(`/?url=${encodeURIComponent(`${at}/${201 + i}`)}`, d))), ["201", "202", "203"]);
  assert.deepEqual(told.map(plain).sort((a, b) => a.status - b.status), ["a", "b", "c"].map((d, i) => ({ trace_id: id(d), ...got(201 + i) })));
  // A tool that somebody else's agent runs, what it did, and one that breaks.
  told.length = 0;
  const tool = (name, args) => ({ method: "tools/call", params: { name, arguments: args } });
  await ask("/", "d", tool("Fetch", { url: `${at}/205` }));
  await ask("/", "e", tool("Break", { how: "hush" }));
  await ask("/", "f", tool("Hush", {}));
  await ask("/", "9", tool("Fetch", { hush: 5 }));
  assert.equal(told[0].by, told[1].n);
  assert.deepEqual(told.map(({ by, ...l }) => plain(l)), [
    { trace_id: id("d"), ...got(205) },
    { trace_id: id("d"), tool: "Fetch", changes: true, ended: "ok" },
    { trace_id: id("e"), tool: "Break", changes: false, ended: "stopped" },
    // One that isn't there has no line, and one whose arguments don't fit never ran.
    { trace_id: id("9"), tool: "Fetch", changes: true, ended: "unfit" },
  ]);
  assert.doesNotMatch(JSON.stringify(told), /hush/i);
  await made.serve.stop();
}

// `--trace` of a built program, whatever runs it. Over the program's own input and output,
// nothing but messages may be written.
{
  const dir = mkdtempSync(join(tmpdir(), "cairn-trace-"));
  const file = join(dir, "calls.jsonl");
  const child = spawn(command, [...first, resolve(loader), "--grant", grant.join(","), "--listen", "stdio", "--trace", file], { stdio: ["pipe", "pipe", "pipe"] });
  const said = { out: "", err: "" };
  child.stdout.on("data", (d) => (said.out += d));
  child.stderr.on("data", (d) => (said.err += d));
  const ended = new Promise((ok) => child.on("close", ok));
  child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "t", version: "1" } } })}\n`);
  child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: 2, method: "tools/call", params: { name: "Fetch", arguments: { url: `${at}/206` } } })}\n`);
  const late = setTimeout(() => child.kill("SIGKILL"), 30_000);
  while (!said.out.includes('"id":2') && child.exitCode === null) await new Promise((ok) => setTimeout(ok, 10));
  child.stdin.end();
  const code = await ended;
  clearTimeout(late);
  for (const line of said.out.split("\n").filter(Boolean)) assert.equal(JSON.parse(line).jsonrpc, "2.0");
  const lines = readFileSync(file, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l));
  rmSync(dir, { recursive: true });
  assert.deepEqual([lines[0].trace, lines[0].program], [1, "shop"], said.err);
  assert.deepEqual(lines.slice(1, 3).map(({ by, trace_id, ...l }) => plain(l)), [got(206), { tool: "Fetch", changes: true, ended: "ok" }]);
  const { ms, ...last } = lines[3];
  assert.deepEqual(last, { total: 2, in: 0, out: 0, exit: code });
}

server.closeAllConnections();
server.close();
console.log("ok");
process.exit(0);
