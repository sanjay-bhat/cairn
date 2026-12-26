// The host's half of `ai.crn`: a stand-in for a model's provider, which answers what the
// prompt asks it to and keeps what it was sent. No real key, and nothing leaves this machine.
import { createServer } from "node:http";

const KEY = "sk_demo_not_a_real_key_0123456789";
const sent = [];
let closed = 0;
const REVIEW = { stars: 2, mood: { kind: "Bad", why: "the lid" }, summary: "It broke.", problems: ["lid"] };
const wrong = (type, message) => ({ type: "error", error: { type, message } });
const ANSWERS = {
  review: JSON.stringify(REVIEW),
  "wrong type": JSON.stringify({ ...REVIEW, stars: "two" }),
  "no field": JSON.stringify({ ...REVIEW, mood: undefined }),
  "not json": "I think it is fine",
  moods: '{"value":[{"kind":"Good"},{"kind":"Bad","why":"x"}]}',
  "wrong mood": '{"value":[{"kind":"Good"},{"kind":"Bad"}]}',
  repeats: `the key is ${KEY}, or ${Buffer.from(KEY).toString("base64")}`,
};
const STOPS = { refused: "refusal", "cut off": "max_tokens" };
const FAILS = {
  "too long": [400, wrong("invalid_request_error", "prompt is too long: 9 tokens > 8 maximum")],
  busy: [429, wrong("rate_limit_error", "Slow down"), { "retry-after": "900" }],
  "wrong key": [401, wrong("authentication_error", `invalid key ${KEY}`)],
  garbage: [200, "<html>"],
};
const server = createServer(async (q, r) => {
  const parts = [];
  for await (const part of q) parts.push(part);
  // Another service at this address, which repeats the last key a model was asked with.
  if (q.method === "GET") return r.writeHead(200, { "content-type": "text/plain" }).end(`${q.url} was sent ${q.headers.authorization}; the last model's was ${sent.at(-1)?.key}`);
  const body = JSON.parse(Buffer.concat(parts));
  const prompt = body.messages[0].content;
  sent.push({ prompt, key: q.headers.authorization, body });
  if (prompt === "never") return void r.on("close", () => closed++);
  const [status, said, headers] = FAILS[prompt] ?? [200, {
    content: [{ type: "text", text: ANSWERS[prompt] ?? `you said ${prompt}` }],
    stop_reason: STOPS[prompt] ?? "end_turn",
    usage: { input_tokens: 10, output_tokens: 5 },
  }];
  if (prompt === "quick") await new Promise((ok) => setTimeout(ok, 100));
  r.writeHead(status, { "content-type": "application/json", ...headers });
  r.end(typeof said === "string" ? said : JSON.stringify(said));
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const at = `127.0.0.1:${server.address().port}`;
const { instantiate } = await import("./ai.mjs.loader.mjs");
const model = (over = {}) => ({ provider: "anthropic", model: "claude-demo", url: `http://${at}`, key: "KEY", ...over });
const say = (what, got) => console.log(`${what}: ${String(got).replaceAll(at, "HOST")}`);
const quiet = { output: { print() {}, write() {}, flush() {} }, log() {}, env: { KEY, PORT: "80" } };
const start = (llm, grant, over = {}) => instantiate({ ...quiet, llm, grant: ["Serve", "Env(PORT)", "Net(localhost:1)", ...grant], ...over });

let { functions: f } = await start({ fast: model(), smart: model({ model: "claude-other" }) }, ["Llm", `Net(${at})`]);
say("typed", await f.Typed("review", "fast"));
say("as it was asked", JSON.stringify([sent[0].body.model, sent[0].body.max_tokens, sent[0].body.output_config.format.schema.required, sent[0].body.output_config.format.schema.properties.summary]));
say("the other model", `${await f.Typed("review", "smart")} from ${sent.at(-1).body.model}`);
say("a list", await f.Moods("moods"));
say("text", await f.Words("hello \"you\"\n\u{1F438}", "fast"));
say("limits", `${await f.Limits("limits", 7, 5000n)}, ${sent.at(-1).body.max_tokens}, ${JSON.stringify(sent.at(-1).body.system)}`);
for (const prompt of ["wrong type", "no field", "not json"]) say(prompt, await f.Typed(prompt, "fast"));
say("a wrong part of a list", await f.Moods("wrong mood"));
for (const prompt of ["refused", "cut off", "too long", "busy", "wrong key", "garbage"]) say(prompt, await f.Words(prompt, "fast"));
say("no time", await f.Limits("limits", 7, 0n));
say("no tokens", await f.Limits("limits", 0, 5000n));
say("too slow", await f.Limits("never", 7, 100n));
await new Promise((ok) => setTimeout(ok, 50));
closed = 0;
const before = sent.length;
say("a model the run hasn't", `${await f.Words("hi", "slow")}, ${sent.length - before} sent`);

console.log("\nThe key");
say("a model that repeats it", await f.Words("repeats", "fast"));
say("another service that repeats it", await f.Read(`http://${at}/echo`));
say("as a setting", f.Setting("KEY"));
say("as a secret", await f.Send(`http://${at}/`, "KEY"));
say("a setting of its own", f.Setting("PORT"));
say("as a setting it is granted", await start({ fast: model() }, ["Llm", "Env(KEY)"]).then(() => "started", (e) => `${e.name}: ${e.message}`));

console.log("\nGrants");
({ functions: f } = await start({ fast: model(), smart: model() }, ["Llm(fast)", `Net(${at})`]));
say("the one granted", await f.Words("hi", "fast"));
say("the other", await f.Words("hi", "smart"));
({ functions: f } = await start({ fast: model() }, ["Llm"]));
say("a host, by a grant of `Llm`", await f.Read(`http://${at}/echo`).catch((e) => e.message));
for (const grant of [["Net", "Env(Llm)"], ["Llm", "Env(PORT)"]]) say(`only ${grant.join(" and ")}`, await instantiate({ ...quiet, llm: { fast: model() }, grant: ["Serve", ...grant] }).then(() => "started", (e) => e.message));
for (const llm of [{ fast: { provider: "anthropic", model: "x", url: `http://${at}/`, key: "KEY", kye: 1 } }, "fast"]) say("a list of models that isn't one", await start(llm, ["Llm"]).then(() => "started", (e) => `${e.name}: ${e.message}`));

console.log("\nLimits");
({ functions: f } = await start({ fast: model({ calls: 2 }) }, ["Llm"]));
let from = sent.length;
for (const i of [1, 2, 3]) say(`question ${i}`, await f.Words("hi", "fast"));
say("sent", sent.length - from);
({ functions: f } = await start({ fast: model({ tokens: 40 }) }, ["Llm"]));
from = sent.length;
say("more tokens than there are", `${await f.Limits("limits", 1000, 5000n)}, ${sent.length - from} sent`);
// A port that was just given up, so nothing listens at it.
const gone = createServer();
await new Promise((ok) => gone.listen(0, "127.0.0.1", ok));
const nobody = `http://127.0.0.1:${gone.address().port}`;
await new Promise((ok) => gone.close(ok));
// Each try is a call and costs no tokens: room for one question's, and for five tries.
({ functions: f } = await start({ fast: model({ calls: 5, tokens: 100, url: nobody }) }, ["Llm"]));
for (const i of [1, 2, 3]) say(`nobody there, ${i}`, await f.Limits("limits", 7, 5000n));

console.log("\nCancelled");
({ functions: f } = await start({ fast: model() }, ["Llm"]));
say("the quicker of two", await f.Raced());
await new Promise((ok) => setTimeout(ok, 100));
say("requests ended early", closed);

console.log("\nServed, with two places for requests and two questions between them");
const made = await start({ fast: model({ calls: 2 }) }, ["Llm"], { serve: { listen: "127.0.0.1:0", instances: 2 } });
const main = made.call("main");
const { port } = await made.serve.listening;
from = sent.length;
const get = (path) => fetch(`http://127.0.0.1:${port}${path}`).then((r) => r.text());
const both = await Promise.all([get("/quick"), get("/quick")]);
const later = await Promise.all([get("/quick"), get("/quick"), get("/quick")]);
say("the first two", both.join(" | "));
say("three more", later.join(" | "));
say("sent", sent.length - from);
made.serve.stop();
await main;

say("\nthe key, anywhere above", "none");
server.close();
server.closeAllConnections();
