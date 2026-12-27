// Drives `mcp-server.crn` as an agent would, and prints what came back: over HTTP, over the
// program's own input and output, or handed each request as an edge worker is, with an
// instance for each. `node mcp-server.mjs <http|stdio> -- <the command that starts it>`, or
// `node mcp-server.mjs worker <its loader>`. `NOISE` is the file of the program's JavaScript,
// and `THEN` what the command takes last. The model a tool's helper asks is a stand-in on this machine, and no key is
// real.
import { spawn } from "node:child_process";
import { createServer } from "node:http";

const way = process.argv[2];
const command = process.argv.slice(way === "worker" ? 3 : 4);
const V = "2026-07-28";
const M = "io.modelcontextprotocol/";
const show = (what, got) => console.log(`${what}: ${got}`);

// The helper's model: it asks for the parcel to be posted, and then says how that went.
const model = createServer(async (q, r) => {
  let text = "";
  for await (const part of q) text += part;
  const { messages } = JSON.parse(text);
  const last = messages.at(-1).content;
  const content = typeof last === "string" ? [{ type: "tool_use", id: "toolu_1", name: "Post", input: { to: "Ana" } }] : [{ type: "text", text: `the tool said: ${last[0].content}` }];
  r.end(JSON.stringify({ content, stop_reason: typeof last === "string" ? "tool_use" : "end_turn", usage: { input_tokens: 10, output_tokens: 5 } }));
});
await new Promise((ok) => model.listen(0, "127.0.0.1", ok));

const claude = { provider: "anthropic", model: "claude-demo", url: `http://127.0.0.1:${model.address().port}`, key: "KEY" };
const flags = ["--grant", "Serve,Clock,Llm,Agent,Ffi", "--module", `noise=${process.env.NOISE}`, "--model", `claude=anthropic/claude-demo key KEY url http://127.0.0.1:${model.address().port}`, "--listen", way === "stdio" ? "stdio" : "127.0.0.1:0"];
const grant = flags[1].split(",");
let out = "";
let log = "";
const inside = way !== "worker" ? null : await (async () => {
  const { instantiate } = await import(command[0]);
  const output = { print: (s) => (out += `${s}\n`), write: (s) => (out += s), flush() {} };
  const noise = { noise: (s) => ((out += s), "said") };
  return (await instantiate({ grant, output, modules: { noise }, llm: { claude: claude }, env: { KEY: "sk_demo_not_a_real_key" }, log: (r) => (log += `${typeof r === "string" ? r : JSON.stringify(r)}\n`), serve: { listen: false, fresh: true } })).serve;
})();
const child = inside ? null : spawn(command[0], [...command.slice(1), ...flags, ...(process.env.THEN ? [process.env.THEN] : [])], { stdio: ["pipe", "pipe", "pipe"], env: { ...process.env, KEY: "sk_demo_not_a_real_key", CAIRN_LOG_STREAM: way === "stdio" ? "stdout" : "stderr" } });
const lines = [];
const waiting = new Map();
child?.stdout.on("data", (d) => {
  out += d;
  if (way !== "stdio") return;
  for (;;) {
    const at = out.indexOf("\n");
    if (at < 0) break;
    const line = out.slice(0, at);
    out = out.slice(at + 1);
    lines.push(line);
    const id = JSON.stringify(JSON.parse(line).id);
    waiting.get(id)?.(line);
  }
});
child?.stderr.on("data", (d) => (log += d));
const over = new Promise((ok) => child?.on("exit", (code, signal) => ok(signal ?? code)));
const until = async (what, seen) => {
  for (let i = 0; i < 200 && !seen(); i++) await new Promise((ok) => setTimeout(ok, 50));
  if (!seen()) throw new Error(`${what} never came:\n${log}`);
};
let url;
if (way === "http") {
  await until("its address", () => /listening on (http:[^"\s]+)/.test(log));
  url = /listening on (http:[^"\s]+)/.exec(log)[1];
}

const send = (given) => (inside ? inside.handle(new Request("https://shop.example/", given)) : fetch(url, given));

let next = 100;
// Any text, as a message: what comes back, without the numbers that differ each time.
const text = async (body, headers = {}, id = undefined) => {
  if (way === "stdio") {
    // Where nothing should come, whatever does.
    const from = lines.length;
    const heard = id === undefined ? new Promise((ok) => setTimeout(() => ok(lines.slice(from).join() || "nothing"), 150)) : new Promise((ok) => {
      waiting.set(id, ok);
      setTimeout(ok, 5000, "nothing").unref();
    });
    child.stdin.write(`${body}\n`);
    return heard;
  }
  const given = { method: "POST", headers: { "content-type": "application/json", ...headers }, body };
  const r = await send(given);
  return `${r.status} ${await r.text()}`;
};
const older = (method, params, id = next++) => text(JSON.stringify({ jsonrpc: "2.0", id, method, params }), { "MCP-Protocol-Version": "2025-11-25" }, JSON.stringify(id));
const newer = (method, params = {}, { id = next++, headers = {}, meta = {} } = {}) =>
  text(
    JSON.stringify({ jsonrpc: "2.0", id, method, params: { ...params, _meta: { [`${M}protocolVersion`]: V, [`${M}clientCapabilities`]: {}, ...meta } } }),
    { "MCP-Protocol-Version": V, "Mcp-Method": method, ...(params.name === undefined ? {} : { "Mcp-Name": `=?base64?${Buffer.from(params.name).toString("base64")}?=` }), ...headers },
    JSON.stringify(id),
  );
const call = (name, args, more) => newer("tools/call", { name, arguments: args }, more);

console.log("--- The older form");
show("initialize", await older("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "test", version: "1" } }));
show("a revision it doesn't know", await older("initialize", { protocolVersion: "1999-01-01", capabilities: {}, clientInfo: { name: "test", version: "1" } }));
show("initialized", await text('{"jsonrpc":"2.0","method":"notifications/initialized"}'));
show("ping", await older("ping"));
show("tools", await older("tools/list"));
show("a call", await older("tools/call", { name: "GetOrder", arguments: { id: 1 } }));
show("resources", await older("resources/list"));

console.log("\n--- The newer form");
show("discover", await newer("server/discover"));
const list = JSON.parse((await newer("tools/list")).replace(/^\d+ /, "")).result;
show("tools", list.tools.map((t) => t.name));
show("for how long", `${list.ttlMs} ms, ${list.cacheScope}`);
show("what one is", JSON.stringify(list.tools[1]));
show("a call", await call("GetOrder", { id: 1 }));
show("its error", await call("GetOrder", { id: 7 }));
show("arguments that don't fit", await call("GetOrder", { id: "1" }));
show("one too many", await call("GetOrder", { id: 1, pin: 2 }));
show("none", await newer("tools/call", { name: "GetOrder" }));
show("arguments that aren't an object", await call("GetOrder", [1]));
show("a tool there isn't", await call("GetMoney", {}));
show("a name in no letters", await call("überweisen\n", {}));
show("no name", await newer("tools/call", {}));
show("a method there isn't", await newer("prompts/list"));
show("another revision", await newer("tools/list", {}, { headers: { "MCP-Protocol-Version": "2031-01-01" }, meta: { [`${M}protocolVersion`]: "2031-01-01" } }));
show("a tool that breaks", await call("Break", { how: "Ana" }));
show("and one after it", await call("GetOrder", { id: 2 }));
show("one that prints", await call("Chatter", {}));
show("a helper nobody can say yes to", await call("Helper", { job: "post it" }));

console.log("\n--- What isn't a call");
show("not JSON", await text("{nope", {}, "null"));
show("a list of them", await text('[{"jsonrpc":"2.0","id":1,"method":"ping"}]', {}, "null"));
show("not JSON-RPC", await text('{"id":1,"method":"ping"}', {}, way === "stdio" ? "null" : undefined));
show("an id that is a list", await text('{"jsonrpc":"2.0","id":[1],"method":"ping"}', {}, "null"));
show("every digit", await text('{"jsonrpc":"2.0","id":9007199254740993,"method":"tools/call","params":{"name":"GetOrder","arguments":{"id":9007199254740993}}}', {}, "9007199254740992"));
show("an answer to nothing", await text('{"jsonrpc":"2.0","id":5,"result":{}}'));

if (way !== "stdio") {
  console.log("\n--- Headers that say otherwise");
  show("the method", await newer("tools/call", { name: "Post", arguments: { to: "Ana" } }, { headers: { "Mcp-Method": "tools/list" } }));
  show("the tool", await call("Post", { to: "Ana" }, { headers: { "Mcp-Name": "GetOrder" } }));
  show("no revision", await newer("tools/list", {}, { headers: { "MCP-Protocol-Version": "" } }));
  show("not said to be JSON", await text("{}", { "content-type": "text/csv" }));
  show("a page elsewhere", await newer("tools/list", {}, { headers: { origin: "https://elsewhere.example" } }));
  const got = await send({});
  show("a GET", `${got.status}, ${got.headers.get("allow")}`);
  show("two of one name", (await text('{"jsonrpc":"2.0","id":1,"method":"tools/list"}', { "x-twice": "1" })).replace(/"requestId":"[^"]+"/, '"requestId":"..."'));
}

console.log("\n--- At once");
const began = performance.now();
const all = await Promise.all([call("Slow", { ms: 400 }, { id: "slow" }), call("Slow", { ms: 400 }, { id: "slow too" }), call("GetOrder", { id: 3 }, { id: "quick" })]);
show("three", all.map((a) => JSON.parse(a.replace(/^\d+ /, "")).id));
show("side by side", performance.now() - began < 750);

if (way === "stdio") {
  console.log("\n--- The end");
  // The input ends with a call under way, and a last line that nothing ends.
  const before = lines.length;
  child.stdin.end(`${JSON.stringify({ jsonrpc: "2.0", id: "last", method: "tools/call", params: { name: "Slow", arguments: { ms: 300 } } })}\n${JSON.stringify({ jsonrpc: "2.0", id: "very last", method: "ping" })}`);
  show("ended with", await over);
  show("answered first", lines.slice(before).map((l) => JSON.parse(l).id).sort());
  show("a line that isn't a message", lines.some((l) => JSON.parse(l).jsonrpc !== "2.0") || out !== "");
} else if (child) {
  child.kill("SIGTERM");
  show("\nended with", await over);
}
const records = log.split("\n").filter((l) => l.startsWith("{")).map((l) => JSON.parse(l));
show("in the log, a call by its tool", records.filter((r) => r.event === "http.request" && r.gen_ai?.tool?.name === "GetOrder").length > 0);
show("a line of it that the program printed", records.some((r) => r.event === "forged"));
show("the panic", records.filter((r) => /on fire/.test(JSON.stringify(r))).map((r) => `${r.level} ${r.event}`));
if (child) show("what was printed", ["printed before it serves", "printed by the program", "written by JavaScript", "a table", "straight to the output", "says hello as it loads"].map((t) => (way === "stdio" ? log : out + log).includes(t)));
show("the key, in anything said", (log + lines.join("") + out).includes("sk_demo"));
model.close();
model.closeAllConnections();
