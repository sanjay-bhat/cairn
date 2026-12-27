// The host's half of `chat.crn`: a stand-in for two models' providers. What it says depends on
// the last thing it was asked and on how many turns it has had since. No real key, and nothing
// leaves this machine.
import { readFileSync } from "node:fs";
import { createServer } from "node:http";

const KEY = "sk_demo_not_a_real_key_0123456789";
const sent = [];
const calls = (...list) => ({ list });
const says = (text) => ({ text });
const claude = ({ list, text, silent }, id) => ({
  content: silent ? [] : [{ type: "thinking", thinking: "hm", signature: `sig-${id}` }, ...(list ? list.map(([name, input], i) => ({ type: "tool_use", id: `toolu_${id}_${i}`, name, input })) : [{ type: "text", text }])],
  stop_reason: list ? "tool_use" : "end_turn",
  usage: { input_tokens: 10, output_tokens: 5 },
});
const openai = ({ list, text, silent }, id) => ({
  choices: [{
    message: silent ? { role: "assistant", content: null, refusal: null, tool_calls: [] } : list
      ? { role: "assistant", content: null, refusal: null, tool_calls: list.map(([name, input], i) => ({ id: `call_${id}_${i}`, type: "function", function: { name, arguments: JSON.stringify(input) } })) }
      : { role: "assistant", content: text, refusal: null },
    finish_reason: list ? "tool_calls" : "stop",
  }],
  usage: { prompt_tokens: 10, completion_tokens: 5 },
});
const order = (id) => ["GetOrder", { id }];
const ORDER = says('{"id":1,"item":"lid"}');
const SCENES = {
  hello: [says("hi")],
  "hello again": [says("hi again")],
  "where is order one": [calls(order(1)), says("on its way")],
  "and seven": [calls(order(7), order(2)), says("there is none")],
  "order one, as a record": [says("it is a lid"), ORDER],
  "read the letter": [calls(["Wrote", {}]), says("they want it closed")],
  "from outside: hello": [says("hi")],
  "close up": [calls(["Close", {}]), says("tried")],
  "close up twice": [calls(["Close", {}], ["Close", {}]), says("closed")],
  "say nothing": [{ silent: true }],
  "and eight": [calls(order(8)), says("there is none")],
  "close up, too busy": [calls(["Close", {}]), { status: 400 }],
  "too busy": [{ status: 400 }],
  "never stops": Array(9).fill(calls(order(1))),
  "post it": [calls(order(1), ["Post", { to: "Ana" }], ["Close", {}]), says("posted")],
  "slow": [{ wait: 3000 }],
  "post it to Bo": [calls(order(1), ["Post", { to: "Bo" }], ["Close", {}]), says("posted")],
  "ask the helper": [calls(["Helper", { job: "read the letter" }]), says("asked")],
  "ask the helper to close up": [calls(["Helper", { job: "close up" }]), says("asked")],
  "ask the helper, too busy": [calls(["Helper", { job: "read the letter" }]), { status: 400 }],
  "what a new tool does": [calls(["Wrote", {}]), says("nothing")],
};
const asks = (m) => m.role === "user" && typeof m.content === "string";
const wrong = [];
const server = createServer(async (q, r) => {
  let text = "";
  for await (const part of q) text += part;
  const body = JSON.parse(text);
  sent.push({ body, text });
  // With tools, a form is asked for after the model has said that it is done.
  const form = (body.output_config ?? body.response_format) !== undefined && body.tools !== undefined;
  const at = body.messages.findLastIndex((m, i) => asks(m) && !(form && i === body.messages.length - 1));
  const turn = body.messages.slice(at).filter((m) => m.role === "assistant").length;
  // As both providers have it: every call answered, right after the turn that made it.
  body.messages.forEach((m, i) => {
    const made = m.role !== "assistant" ? [] : Array.isArray(m.content) ? m.content.filter((c) => c.type === "tool_use").map((c) => c.id) : (m.tool_calls ?? []).map((c) => c.id);
    const next = body.messages.slice(i + 1);
    const given = q.url === "/v1/messages" ? (Array.isArray(next[0]?.content) ? next[0].content.map((c) => c.tool_use_id) : []) : next.slice(0, made.length).map((c) => c.tool_call_id);
    if (made.join() !== given.join() && made.length > 0) wrong.push(`${made} was given ${given}`);
    // And as neither has it: a turn with nothing in it, or an error that says nothing.
    if (m.role === "assistant" && ((made.length === 0 && (m.content ?? "").length === 0) || m.tool_calls?.length === 0)) wrong.push("a turn with nothing in it");
    if (Array.isArray(m.content) && m.content.some((c) => c.is_error && c.content === "")) wrong.push("an error that says nothing");
  });
  const said = SCENES[body.messages[at].content][turn];
  if (said.wait) await new Promise((ok) => setTimeout(ok, said.wait));
  if (said.status) return r.writeHead(said.status).end('{"error":{"message":"no"}}');
  r.end(JSON.stringify((q.url === "/v1/messages" ? claude : openai)(said.wait ? says("at last") : said, sent.length)));
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const host = `127.0.0.1:${server.address().port}`;
const { instantiate } = await import("./chat.mjs.loader.mjs");
const quiet = { output: { print() {}, write() {}, flush() {} }, log() {}, env: { KEY } };
const one = { provider: "anthropic", model: "claude-demo", url: `http://${host}`, key: "KEY", calls: 200 };
const two = { provider: "openai", model: "gpt-demo", url: `http://${host}/v1`, key: "KEY", calls: 200 };
const start = async (llm) => (await instantiate({ ...quiet, llm, grant: ["Llm", "Agent", "Clock"] })).functions;
const f = await start({ claude: one, openai: two });
const say = (what, got) => console.log(`${what}: ${String(got).replaceAll(host, "HOST")}`);
// A question's messages, short: what was asked, what the model wrote, and what calls came to.
const short = (body) =>
  body.messages.filter((m) => m.role !== "system").map((m) => {
    if (asks(m)) return `"${m.content}"`;
    if (m.role === "tool") return `(${m.content})`;
    if (m.role === "user") return m.content.map((c) => `(${c.is_error ? "error: " : ""}${c.content})`).join(" ");
    const made = Array.isArray(m.content) ? m.content.filter((c) => c.type !== "thinking").map((c) => c.text ?? c.name) : [m.content, ...(m.tool_calls ?? []).map((c) => c.function.name)];
    return `-> ${made.filter(Boolean).join(", ")}`;
  }).join("  ");
const talk = async (prompts, { steps = 8, models = ["claude", "openai"] } = {}) => {
  console.log(`\n${prompts.join(" / ")}`);
  let before = null;
  for (const model of models) {
    const from = sent.length;
    const got = `${await f.Talk(prompts, model, steps)}\n  ${short(sent.at(-1).body)}\n  ${sent.length - from} questions`;
    if (got === before) console.log("  and the same from the other");
    else say(model, got);
    before = got;
  }
};

await talk(["hello", "where is order one", "and seven", "hello again"]);
const last = sent.filter((s) => s.body.model === "claude-demo").at(-1).body;
say("a turn is sent back as it was", JSON.stringify(last.messages.slice(1, 6)));
say("the other's", JSON.stringify(sent.at(-1).body.messages.slice(2, 7)));
await talk(["say nothing", "and eight", "hello again"]);
for (const model of ["claude", "openai"]) say(`typed, ${model}`, `${await f.Typed(model)}\n  ${short(sent.at(-1).body)}`);

console.log("\n--- Saved and opened");
const PROMPTS = ["hello", "where is order one", "and seven", "read the letter", "close up", "hello again"];
for (const model of ["claude", "openai"]) {
  const ids = (list) => list.map((s) => s.text.replace(/(sig-|toolu_|call_)\d+/g, "$1N"));
  const from = sent.length;
  await f.Talk(PROMPTS, model, 8);
  const mid = sent.length;
  say(model, await f.Kept(PROMPTS, model));
  say("every question the same as if it had never been saved", ids(sent.slice(from, mid)).join("\n") === ids(sent.slice(mid)).join("\n"));
}
const saved = await f.Begin("where is order one", "claude");
say("saved", saved.replace(/(sig-|toolu_)\d+/g, "$1N"));
say("a tool that is gone", `${await f.GoOn(saved, "close up", false)}\n  ${short(sent.at(-1).body)}\n  told of ${sent.at(-1).body.tools.map((t) => t.name)}`);
say("a tool that is new", `${await f.GoOn(saved, "what a new tool does", false)}\n  ${short(sent.at(-1).body)}`);
// What the first version saved, by each provider: every later one goes on from it, and sends
// each turn as it was written.
for (const line of process.env.CHAT_V1 ? readFileSync(process.env.CHAT_V1, "utf8").trim().split("\n") : []) {
  const { model, steps } = JSON.parse(line);
  const got = await f.GoOn(line, "close up", true);
  const text = JSON.stringify(sent.at(-1).body.messages);
  say(`saved by the first version, ${model}`, `${got}\n  ${short(sent.at(-1).body)}\n  each turn as it was: ${steps.every(({ raw }) => raw === "" || text.includes(JSON.stringify(JSON.parse(raw).content ?? JSON.parse(raw))))}`);
}
if (process.env.CHAT_NEW) for (const model of ["claude", "openai"]) console.error(await f.Grown(["hello", "where is order one", "and seven", "read the letter"], model));
// A tool that says today that it brings text from outside brought some then.
const letter = await f.Grown(["read the letter"], "claude");
for (const text of [letter, letter.replace('"outside":true', '"outside":false')]) say(`a letter was read, saved as ${/"outside":\w+/.exec(text)}`, `${await f.GoOn(text, "close up", true)}\n  ${short(sent.at(-1).body)}`);
const damaged = JSON.parse(saved);
damaged.steps[1].raw = "x";
say("a turn that can't be read", await f.GoOn(JSON.stringify(damaged), "hello", true));
say("saved while calls were being made", `${await f.SavedInside("close up twice", "hello")}\n  ${short(sent.at(-1).body)}`);
const before = sent.length;
for (const text of ["", "null", "[]", "{}", '{"cairn":"recording","version":1}', '{"cairn":"chat"}', '{"cairn":"chat","version":0}', '{"cairn":"chat","version":2,"new":1}', '{"cairn":"chat","version":1}', saved.replace('"steps":[', '"steps":[3,'), saved.replace(/"told":"[^]*?","outside"/, '"told":"x","outside"')]) say(`  ${text.slice(0, 40)}`, await f.GoOn(text, "hello", true));
const other = await start({ claude: two, openai: one });
say("another provider since", await other.GoOn(saved, "hello", true));
say("asked", sent.length - before);

console.log("\n--- Who is asked");
await talk(["close up", "read the letter", "close up"]);
await talk(["from outside: hello", "close up"]);
await talk(["ask the helper", "close up"]);
await talk(["read the letter", "ask the helper to close up"], { models: ["claude"] });
await talk(["ask the helper, too busy", "close up"]);

console.log("\n--- What stays when a question fails");
await talk(["too busy", "hello"]);
await talk(["hello", "too busy", "hello again"]);
await talk(["close up, too busy", "hello"]);
await talk(["never stops", "hello"], { steps: 2 });
say("\nstopped", `${await f.Stopped("post it", "hello")}\n  ${short(sent.at(-1).body)}`);
say("stopped before it answered", `${await f.Stopped("slow", "hello")}\n  ${short(sent.at(-1).body)}`);
say("two at once", `${await f.Both("slow", "where is order one", "hello")}\n  ${short(sent.at(-1).body)}`);
say("asked while a tool runs", `${await f.Late("post it to Bo", "where is order one", "hello")}\n  ${short(sent.at(-1).body)}`);
say("\ncan't begin", await f.Never("hello"));
say("calls without an answer", wrong.length === 0 ? "none" : wrong);
say("the key, in anything sent", sent.some((s) => s.text.includes(KEY)));
server.close();
server.closeAllConnections();
