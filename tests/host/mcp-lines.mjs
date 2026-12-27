// Drives `mcp-lines.crn` in this process, by its input's lines and by requests, where a
// server of tools could answer wrongly or not at all: `node mcp-lines.mjs <its loader>`.
// What it prints is in `mcp-lines.txt`.
import { PassThrough } from "node:stream";

const { instantiate } = await import(process.argv[2]);
const show = (what, got) => console.log(`${what}: ${got}`);
const quiet = { print() {}, write() {}, flush() {} };

// A server that is given lines, and every line it wrote.
const start = async (serve = {}) => {
  const input = new PassThrough();
  const said = [];
  const log = [];
  const at = await instantiate({ grant: ["Serve", "Clock", "Agent"], output: quiet, log: (r) => log.push(typeof r === "string" ? JSON.parse(r) : r), serve: { drain: 300, ...serve, lines: { input, write: (line) => said.push(line), output: quiet } } });
  at.call("main").catch(() => {});
  return { input, said, log, serve: at.serve };
};
const until = async (seen) => {
  for (let i = 0; i < 300 && !seen(); i++) await new Promise((ok) => setTimeout(ok, 10));
};
const call = (id, name, args) => JSON.stringify({ jsonrpc: "2.0", id, method: "tools/call", params: { name, arguments: args } });
const ping = (id) => JSON.stringify({ jsonrpc: "2.0", id, method: "ping" });

{
  const s = await start({ maxBody: 5000 });
  // What came of some lines, before the answer to a ping that follows the calls among them.
  let last = 0;
  const lines = async (...given) => {
    const from = s.said.length;
    const id = `end ${++last}`;
    for (const some of given) s.input.write(some);
    const calls = [...Buffer.concat(given.map((some) => Buffer.from(some))).toString().matchAll(/"id":(\d+|"[^"]+"),"method":"tools/g)].map((m) => JSON.parse(m[1]));
    await until(() => calls.every((id) => s.said.some((line) => JSON.parse(line).id === id)));
    s.input.write(`${ping(id)}\n`);
    await until(() => s.said.some((line) => JSON.parse(line).id === id));
    return s.said.slice(from).filter((line) => JSON.parse(line).id !== id).join("\n  ") || "nothing";
  };
  console.log("--- Lines");
  show("no key", await lines(`${call(1, "Slow", { ms: 1 })}\n`));
  show("a byte at a time", await lines(...[...Buffer.from(`${call("é", "Slow", { ms: 1 })}\n`)].map((b) => Buffer.of(b))));
  show("ended as Windows does", await lines(`${ping(2)}\r\n`));
  show("empty ones", await lines("\n \r\n\n"));
  show("not UTF-8", await lines(Buffer.from([...Buffer.from('{"jsonrpc":"2.0","id":3,"method":"'), 0xff, ...Buffer.from('"}\n')])));
  show("too long", await lines(`${ping("x".repeat(6000))}\n`));
  show("too long, in pieces", await lines(...Array.from({ length: 20 }, () => "x".repeat(1000)), "\n"));
  show("an answer to nothing", await lines('{"jsonrpc":"2.0","id":5,"result":{}}\n{"jsonrpc":"2.0","id":5,"error":{}}\n'));
  show("neither asked nor answered", await lines('{"jsonrpc":"2.0","id":6}\n'));
  const deep = await start();
  deep.input.end(`${"[".repeat(100000)}${"]".repeat(100000)}\n`);
  await deep.serve.finished;
  show("nested too deeply", deep.said);

  console.log("\n--- A tool that has tools");
  show("neither breaks", await lines(`${call(7, "Outer", { inner: false, after: false })}\n`));
  show("the inner one", await lines(`${call(8, "Outer", { inner: true, after: false })}\n`));
  show("the program, after its tool", await lines(`${call("7b", "Charge", { then: "break" })}\n`));
  show("the outer one, after it", await lines(`${call(9, "Outer", { inner: false, after: true })}\n`));

  console.log("\n--- Who is asking");
  const send = async (body, headers = {}) => {
    const r = await s.serve.handle(new Request("http://127.0.0.1/", { method: "POST", headers: { "content-type": "application/json", ...headers }, body }));
    return `${r.status} ${await r.text()}`;
  };
  const key = { authorization: "Bearer demo" };
  show("no key", await send(ping(10)));
  show("one that says it is the input", await send(ping(11), { "cairn-over-stdio": "true" }));
  show("the key", await send(ping(12), key));
  show("another method in the header, in the older form", await send(ping(13), { ...key, "mcp-method": "tools/list" }));
  show("another tool", await send(call(14, "Slow", { ms: 1 }), { ...key, "mcp-name": "Outer" }));
  s.input.end();
  await s.serve.finished;
}

console.log("\n--- The end");
{
  const s = await start();
  s.input.end(`${call(1, "Slow", { ms: 60000 })}\n${call(2, "Slow", { ms: 50 })}\n${call(3, "Charge", { then: "wait" })}\n${call(4, "Charge", { then: "in pieces" })}\n`);
  const began = performance.now();
  await s.serve.finished;
  await until(() => s.said.length === 4);
  show("one that never ends, and what was done before it", s.said.toSorted().join("\n  "));
  show("in time", performance.now() - began < 5000);
  show("in the log", s.log.filter((r) => r.event === "http.request").map((r) => `${r.gen_ai.tool.name} ${r.http.response.status_code} ${r.error?.kind}`).toSorted().join(", "));
}
{
  const s = await start();
  // Read as text, as JavaScript that got at the input first might have it.
  s.input.setEncoding("utf8");
  s.input.write(`${call("é", "Slow", { ms: 200 })}\n`);
  await new Promise((ok) => setTimeout(ok, 100));
  s.serve.stop();
  s.input.write(`${ping("late")}\n`);
  await s.serve.finished;
  await until(() => s.said.length === 2);
  show("one under way when it is stopped, and one that comes after", s.said.toSorted().join("\n  "));
}
{
  const s = await start();
  s.input.write(`${call(1, "Slow", { ms: 50 })}\n`);
  await new Promise((ok) => setTimeout(ok, 20));
  s.input.destroy(new Error("the input broke"));
  await s.serve.finished;
  await until(() => s.said.length === 1);
  show("an input that breaks", `${s.said}, and in the log: ${s.log.filter((r) => r.level === "ERROR").map((r) => r.message ?? r.msg)}`);
}
{
  const s = await start({ instances: 2, queue: 2 });
  s.input.end(Array.from({ length: 12 }, (_, i) => `${call(i, "Slow", { ms: 50 })}\n`).join(""));
  await s.serve.finished;
  await until(() => s.said.length === 12);
  const [ran, busy] = ["after 50", "busy"].map((t) => s.said.filter((line) => line.includes(t)));
  show("more than there is room for", `${s.said.length} answers, some ran: ${ran.length >= 2}, the rest wait for no one: ${busy.length === 12 - ran.length}`);
  show("such a one", JSON.stringify(JSON.parse(busy[0]).error));
}
{
  const { serve } = await instantiate({ grant: ["Serve", "Clock", "Agent"], output: quiet, log() {}, serve: { listen: false, drain: 200 } });
  const send = async (body) => {
    const r = await serve.handle(new Request("http://127.0.0.1/", { method: "POST", headers: { "content-type": "application/json", authorization: "Bearer demo" }, body }));
    return `${r.status} ${await r.text()}, ask again after ${r.headers.get("retry-after")}`;
  };
  const cut = send(call(1, "Slow", { ms: 60000 }));
  const over = send(call(3, "Charge", { then: "wait" }));
  await new Promise((ok) => setTimeout(ok, 100));
  serve.stop();
  show("over HTTP, a call that a stop cut off", await cut);
  show("one whose tool was over", await over);
  show("and one that never began", await send(call(2, "Slow", { ms: 1 })));
}
process.exit(0);
