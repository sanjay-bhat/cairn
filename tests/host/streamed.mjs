// The host's half of `streamed.crn`: a stand-in for two models' providers, which send an
// answer in parts, and break off in the middle in every way they can. No real key, and nothing
// leaves this machine.
import { createServer } from "node:http";
import { setFlagsFromString } from "node:v8";
import { runInNewContext } from "node:vm";

const KEY = "sk_demo_not_a_real_key_0123456789";
const sent = [];
const gone = [];
let left = () => {};
const pause = (ms) => new Promise((ok) => setTimeout(ok, ms));

// What each question is answered with: words, calls, or something that goes wrong after them.
const order = { call: ["GetOrder", { id: 1 }] };
const SCENES = {
  hello: [["Hi", " there", ", Ana."]],
  "in one byte at a time": [["Più", " 🙂🙂 ", "ok"], { bytes: 1 }],
  "the key": [["my key is ", KEY.slice(0, 11), KEY.slice(11), " and that is it"]],
  "the key, and no more": [["my key is ", KEY.slice(0, 11), KEY.slice(11)]],
  nothing: [[]],
  whole: [["All", " at once."], { whole: true }],
  "cut off": [["This goes on"], { stop: "max_tokens" }],
  refused: [["I"], { stop: "refusal" }],
  "too busy at once": [[], { status: 429 }],
  "too busy half way": [["This is"], { error: true }],
  "gone half way": [["This is"], { drop: true }],
  "quiet half way": [["This is"], { wait: 4000 }],
  "never says it is done": [["This is"], { unfinished: true }],
  garbage: [["This is"], { garbage: true }],
  "a long story": [Array(400).fill("word "), { slow: 5 }],
  "where is order one": [["Let me look. ", order], ["It is", " a lid."]],
  "look, then break": [[order], ["It"], { drop: true }],
  "much, then the helper": [[...Array(40).fill("w".repeat(49_999) + " "), { call: ["Helper", { job: "a long story" }] }], ["Done."]],
  "ask the helper": [[{ call: ["Helper", { job: "hello" }] }], ["He says", " hi."]],
  "never stops": [[order], [order], [order], [order]],
};

const claude = (parts, how) => {
  const events = [["message_start", { message: { id: "msg_1", type: "message", role: "assistant", model: "claude-demo-1", content: [], stop_reason: null, usage: { input_tokens: 10, output_tokens: 1 } } }], ["ping", {}]];
  const text = parts.filter((p) => typeof p === "string");
  let at = 0;
  events.push(["content_block_start", { index: at, content_block: { type: "thinking", thinking: "", signature: "" } }]);
  events.push(["content_block_delta", { index: at, delta: { type: "thinking_delta", thinking: "hm" } }]);
  events.push(["content_block_delta", { index: at, delta: { type: "signature_delta", signature: "sig" } }]);
  events.push(["content_block_stop", { index: at++ }]);
  if (text.length > 0) {
    events.push(["content_block_start", { index: at, content_block: { type: "text", text: "" } }]);
    for (const t of text) events.push(["content_block_delta", { index: at, delta: { type: "text_delta", text: t } }]);
    events.push(["content_block_stop", { index: at++ }]);
  }
  for (const [i, { call }] of parts.filter((p) => p.call).entries()) {
    const input = JSON.stringify(call[1]);
    events.push(["content_block_start", { index: at, content_block: { type: "tool_use", id: `toolu_${sent.length}_${i}`, name: call[0], input: {} } }]);
    events.push(["content_block_delta", { index: at, delta: { type: "input_json_delta", partial_json: input.slice(0, 4) } }]);
    events.push(["content_block_delta", { index: at, delta: { type: "input_json_delta", partial_json: input.slice(4) } }]);
    events.push(["content_block_stop", { index: at++ }]);
  }
  events.push(["something_new", { of: "a later version" }]);
  const stop = how.stop ?? (parts.some((p) => p.call) ? "tool_use" : "end_turn");
  if (how.error) events.push(["error", { error: { type: "overloaded_error", message: "Overloaded" } }]);
  if (!how.unfinished) events.push(["message_delta", { delta: { stop_reason: stop }, usage: { output_tokens: 5 } }], ["message_stop", {}]);
  return events.map(([type, data]) => `event: ${type}\r\ndata: ${JSON.stringify({ type, ...data })}\r\n\r\n`);
};
const openai = (parts, how) => {
  const chunk = (delta, finish_reason = null, more = {}) => ({ id: "c", object: "chat.completion.chunk", model: "gpt-demo-1", choices: [{ index: 0, delta, finish_reason }], ...more });
  const events = [chunk({ role: "assistant", content: "", refusal: null })];
  for (const t of parts.filter((p) => typeof p === "string")) events.push(chunk({ content: t }));
  for (const [index, { call }] of parts.filter((p) => p.call).entries()) {
    const input = JSON.stringify(call[1]);
    events.push(chunk({ tool_calls: [{ index, id: `call_${sent.length}_${index}`, type: "function", function: { name: call[0], arguments: "" } }] }));
    events.push(chunk({ tool_calls: [{ index, function: { arguments: input.slice(0, 4) } }] }), chunk({ tool_calls: [{ index, function: { arguments: input.slice(4) } }] }));
  }
  if (how.error) events.push({ error: { message: "The server is overloaded", type: "overloaded", code: null } });
  const stop = { max_tokens: "length", refusal: "content_filter" }[how.stop] ?? (parts.some((p) => p.call) ? "tool_calls" : "stop");
  if (!how.unfinished) events.push(chunk({}, stop), { choices: [], usage: { prompt_tokens: 10, completion_tokens: 5 } });
  return [...events.map((e) => `data: ${JSON.stringify(e)}\n\n`), ...(how.unfinished ? [] : ["data: [DONE]\n\n"])];
};
const claudeWhole = (parts) => ({ content: [{ type: "text", text: parts.join("") }], stop_reason: "end_turn", usage: { input_tokens: 10, output_tokens: 5 } });
const openaiWhole = (parts) => ({ choices: [{ message: { role: "assistant", content: parts.join("") }, finish_reason: "stop" }], usage: { prompt_tokens: 10, completion_tokens: 5 } });
const server = createServer(async (q, r) => {
  let text = "";
  for await (const part of q) text += part;
  const body = JSON.parse(text);
  sent.push(body);
  const asked = body.messages.findLastIndex((m) => m.role === "user" && typeof m.content === "string");
  const turn = body.messages.slice(asked).filter((m) => m.role === "assistant").length;
  const scene = SCENES[body.messages[asked].content];
  const how = scene.findLast((s) => !Array.isArray(s)) ?? {};
  const turns = scene.filter(Array.isArray);
  const parts = turns[turn];
  const ends = turn === turns.length - 1 ? how : {};
  if (ends.status) return r.writeHead(ends.status, { "retry-after": "7" }).end('{"error":{"message":"no"}}');
  if (ends.whole || !body.stream) return r.end(JSON.stringify((q.url === "/v1/messages" ? claudeWhole : openaiWhole)(parts)));
  r.on("close", () => {
    if (r.writableFinished) return;
    gone.push(body.messages[asked].content);
    left();
  });
  r.writeHead(200, { "content-type": "text/event-stream; charset=utf-8" });
  const events = (q.url === "/v1/messages" ? claude : openai)(parts, ends);
  // Where the last of the text ends, which is where one that goes wrong does so.
  const last = events.findLastIndex((e) => /text_delta|"content":"[^"]/.test(e));
  for (const [i, event] of events.entries()) {
    if (ends.bytes) for (const byte of Buffer.from(event)) r.write(Buffer.from([byte]));
    else r.write(event);
    if (ends.bytes || ends.slow) await pause(ends.slow ?? 1);
    if (i === last && ends.drop) return void setTimeout(() => r.destroy(), 20);
    if (i === last && ends.wait) await pause(ends.wait);
    if (i === last && ends.garbage) r.write("data: {not json\n\n");
    if (r.destroyed) return;
  }
  r.end();
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const host = `127.0.0.1:${server.address().port}`;
const { instantiate } = await import("./streamed.mjs.loader.mjs");
const lines = [];
const quiet = { output: { print() {}, write() {}, flush() {} }, log() {}, env: { KEY } };
const price = { in: 1, out: 2 };
const one = { provider: "anthropic", model: "claude-demo", url: `http://${host}`, key: "KEY", calls: 200, price };
const two = { provider: "openai", model: "gpt-demo", url: `http://${host}/v1`, key: "KEY", calls: 200 };
const start = async (grant = ["Llm", "Agent", "Clock"], more = {}, trace = (line) => lines.push(line)) =>
  (await instantiate({ ...quiet, llm: { claude: { ...one, ...more }, openai: { ...two, ...more } }, grant, trace })).functions;
const say = (what, got) => console.log(`${what}: ${String(got).replaceAll(host, "HOST")}`);

for (const model of ["claude", "openai"]) {
  console.log(`-- ${model}`);
  const words = Object.keys(SCENES).slice(0, 14);
  // At once: each has a run of its own, so what one used is its own.
  const got = await Promise.all(words.map(async (prompt) => (await start()).Words(prompt, model)));
  words.forEach((prompt, i) => say(prompt, got[i]));
}
{
  const f = await start();
  const before = sent.length;
  say("never read", `${f.Unread()} ${sent.length - before}`);
  await pause(50);
  const away = new Promise((ok) => (left = ok));
  say("the first two", await f.First("a long story", "claude", 2));
  await away;
  say("who left", gone.filter((g) => g === "a long story").length);
}
{
  // Two million characters each that nobody read. How far each had come is the clock's to
  // say, so what they asked is in no count.
  const asked = sent.length;
  setFlagsFromString("--expose-gc");
  const held = async () => {
    for (let i = 0; i < 3; i++) { runInNewContext("gc")(); await pause(10); }
    return process.memoryUsage().heapUsed / 1e6;
  };
  const f = await start(undefined, { tokens: 10_000_000 }, () => {});
  await f.Busy("much, then the helper", "claude");
  const before = await held();
  await Promise.all(Array.from({ length: 12 }, (_, i) => f.Busy("much, then the helper", i % 2 ? "claude" : "openai")));
  const kept = (await held()) - before;
  say("left while a tool ran, and nothing kept of it", kept < 6 ? "yes" : `no, ${kept.toFixed(1)} MB`);
  say("still there", await f.First("hello", "claude", 1));
  sent.splice(asked);
}
for (const model of ["claude", "openai"]) {
  console.log(`-- a conversation, ${model}`);
  const f = await start();
  for (const prompts of [["hello"], ["where is order one"], ["ask the helper"], ["look, then break"], ["never stops"], ["too busy half way", "where is order one"]]) {
    say(prompts.join(", "), await f.Talk(prompts, model, 0));
  }
  say("left after one part", await f.Talk(["where is order one"], model, 1));
  // What was kept of the turns that were streamed goes back as it would have come whole.
  const turn = sent.findLast((b) => b.messages.length === 5).messages.slice(1, 4);
  say("kept", JSON.stringify(turn).replace(/(toolu|call)_\d+/g, "$1_N"));
}
say("no grant", await start([]).catch((e) => e.message));
// A line of the trace for each question, whether it was read to its end or not. Some were
// asked side by side, so which ended first is nobody's promise.
const ends = {};
for (const line of lines.filter((l) => l.llm)) ends[line.ended] = (ends[line.ended] ?? 0) + 1;
say("the trace", JSON.stringify(Object.fromEntries(Object.entries(ends).sort())));
say("asked", sent.length);
const texts = JSON.stringify(sent) + JSON.stringify(lines);
say("a key in what was sent or traced", texts.includes(KEY));
server.closeAllConnections();
server.close();
