// Tries the host's half of `Std.Ai` (decision 0114) by itself: the two adapters in
// `llm.mjs`, sent through the loader's own requests, against a server on this machine that
// plays both providers. No model is called and no key is real.
//
//   node scripts/test-llm.mjs               every case, in a few seconds
//   node scripts/test-llm.mjs --defences    also takes each defence out in turn, and checks
//                                           that a case fails without it
//   node scripts/test-llm.mjs --defences --share 1/4    a quarter of those, beside the others

import { createServer } from "node:http";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const from = resolve(import.meta.dirname, "../crates/cairn-compiler/src/codegen");
// Without the few lines that hand a program its database and its files, whose own files aren't
// joined here.
const LOADER = readFileSync(resolve(from, "loader.mjs"), "utf8").replace(/\/\/ @region (db|files)-own:[^]*?\/\/ @end \1-own\n/g, "");
const LLM = readFileSync(resolve(from, "llm.mjs"), "utf8");
// The loader and the adapters as one module, which is how a program is given them: so two
// names that clash are found here, and the requests are the loader's.
const join = async (llm) =>
  import(`data:text/javascript;base64,${Buffer.from(`${LOADER}\n${llm.replace(/^export /gm, "")}\nexport { OWN_LLM, OWN_MODULES, makeLlm, llmWire, llmModels, llmLimits, httpGet, netRule, keysFor, secretText, keyForms, hideText };`).toString("base64")}`);

const KEY = "sk_demo_not+a/real==key";
const OTHER = "sk_demo_the_other_one";

// --- The server that plays both providers -------------------------------------------

const claude = (over = {}) => ({ id: "msg_1", type: "message", role: "assistant", content: [{ type: "text", text: "hello" }], stop_reason: "end_turn", stop_details: null, usage: { input_tokens: 10, output_tokens: 5 }, ...over });
const chat = (message = {}, over = {}, choice = {}) => ({ id: "c1", object: "chat.completion", choices: [{ index: 0, message: { role: "assistant", content: "hello", refusal: null, ...message }, finish_reason: "stop", ...choice }], usage: { prompt_tokens: 10, completion_tokens: 5, total_tokens: 15 }, ...over });
// An array this deep is written by hand: `JSON.stringify` runs out of stack on it, on Linux
// sooner than on a Mac.
const DEEP = "an array 5,000 deep";
const says = (body, status = 200, headers = {}) => (req, res) => {
  res.writeHead(status, { "content-type": "application/json", ...headers });
  res.end(typeof body === "string" ? body : JSON.stringify(body).replaceAll(JSON.stringify(DEEP), "[".repeat(5000) + "]".repeat(5000)));
};
const wrong = (type, message, status, headers, code) => says({ type: "error", error: { type, message, ...(code ? { details: { error_code: code } } : {}) }, request_id: "req_1" }, status, headers);
const wrongAi = (code, type, message, status, headers) => says({ error: { message, type, param: null, code } }, status, headers);
const drops = (req) => req.socket.destroy();

// Each case has its own model name at the "provider", and a list of what is answered in
// turn, the last again and again.
const scenes = new Map();
const seen = new Map();
const closed = new Map();
let elsewhere = 0;
const server = createServer((req, res) => {
  let body = "";
  req.on("data", (d) => (body += d));
  req.on("end", () => {
    if (req.url === "/elsewhere") {
      elsewhere++;
      return says(claude())(req, res);
    }
    const sent = JSON.parse(body);
    const asked = seen.get(sent.model) ?? [];
    asked.push({ url: req.url, method: req.method, headers: req.headers, body: sent });
    seen.set(sent.model, asked);
    res.on("close", () => closed.set(sent.model, !res.writableEnded));
    const plays = scenes.get(sent.model);
    plays[Math.min(asked.length, plays.length) - 1](req, res);
  });
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
const HERE = `http://127.0.0.1:${server.address().port}`;

// --- One run of every case ----------------------------------------------------------

const quick = { sleep: async () => {}, random: () => 0 };
let count = 0;
let runs = 0;

// `first` stops at the first that fails, which is all a defence taken out needs to show.
async function cases(made, first = false, only = "") {
  const { makeLlm, llmWire, llmModels, llmLimits, OWN_LLM, OWN_MODULES } = made;
  const bad = [];
  const ok = (what, x, shown) => {
    count++;
    if (x) return;
    bad.push(shown === undefined ? what : `${what}: ${JSON.stringify(shown)}`);
    if (first) throw new Error(bad[0]);
  };
  const same = (what, got, want) => ok(what, JSON.stringify(got) === JSON.stringify(want), got);

  // What is spent of a model, without the day it is counted for.
  const spentOf = (limits, name) => (({ calls, tokens }) => ({ calls, tokens }))(limits.spent(name));

  // A run with one model, `fast`, whose provider answers with `plays`.
  const run = (provider, plays, { cfg = {}, hooks = {}, secrets = new Map(), settings = { KEY } } = {}) => {
    const model = `scene-${++runs}`;
    seen.delete(model);
    scenes.set(model, Array.isArray(plays) ? plays : [plays]);
    const llm = { fast: { provider, model, url: provider === "openai" ? `${HERE}/v1` : HERE, key: "KEY", ...cfg } };
    const given = { llm, secrets, settings, granted: (c) => c === "Llm(fast)", ...quick, ...hooks };
    const limits = hooks.limits ?? [llmLimits(llm)];
    const { ask, step } = OWN_LLM.exports({ ...given, ...llmWire(made, given), limits, ...hooks });
    // As a built program is handed them, with what reads an answer in parts.
    const talks = { root: {}, talk: {} };
    const built = OWN_MODULES["cairn:llm"].exports({ context: () => talks, grants: ["Llm(fast)"], ...given, limits, ...hooks });
    const asks = (over = {}, signal) => ask(JSON.stringify({ model: "fast", prompt: "Say hello", system: "", schema: null, maxTokens: 100, timeoutMs: 5000, ...over }), signal);
    const steps = async (over = {}) => {
      try {
        return JSON.parse(await step(JSON.stringify({ model: "fast", prompt: "Say hello", system: "", schema: null, maxTokens: 100, timeoutMs: 5000, tools: [{ name: "Look", about: "Looks.", schema: '{"type":"object"}' }], steps: [], ...over })));
      } catch (e) {
        return [e.name, e.message.startsWith("{") ? JSON.parse(e.message) : e.message];
      }
    };
    // The same questions, read as they are answered (decision 0135): what came, a part each,
    // and what `ask` or `step` gave or failed with once they had.
    const reads = async (over = {}, { how = "ask", signal, stop = Infinity, during = () => {} } = {}) => {
      const n = built.pieces();
      const halt = new AbortController();
      signal?.addEventListener("abort", () => halt.abort());
      const asked = { model: "fast", prompt: "Say hello", system: "", schema: null, maxTokens: 100, timeoutMs: 5000, pieces: n, ...over };
      if (how === "step") Object.assign(asked, { tools: [{ name: "Look", about: "Looks.", schema: '{"type":"object"}' }], steps: [], ...over });
      const done = built[how](JSON.stringify(asked), halt.signal)
        .then((got) => (how === "step" ? JSON.parse(got) : got), (e) => [e.name, e.message.startsWith("{") ? JSON.parse(e.message) : e.message])
        .finally(() => built.whole(n, halt.signal));
      const got = [];
      for (let p; (p = await built.piece(n, halt.signal)) !== undefined; ) {
        got.push(p.Text ?? { tool: p.Tool });
        during();
        if (got.length === stop) halt.abort();
      }
      return [got, await done];
    };
    return {
      ask: asks,
      raw: ask,
      reads,
      used: () => built.used(),
      built,
      step: steps,
      model,
      tries: () => (seen.get(model) ?? []).length,
      sent: () => (seen.get(model) ?? []).at(-1),
      spent: () => spentOf(limits[0], "fast"),
      // The case of the error, and what it carries.
      fails: async (over, signal) => {
        try {
          return ["ANSWER", await asks(over, signal)];
        } catch (e) {
          try {
            return [e.name, JSON.parse(e.message)];
          } catch {
            return [e.name, e.message];
          }
        }
      },
    };
  };
  const both = [["anthropic", claude], ["openai", chat]];
  const schema = { type: "object", properties: { mood: { type: "string" } }, required: ["mood"], additionalProperties: false };

  // An answer read as it is written (decision 0135). `tests/host/streamed.mjs` has whole runs.
  const parts = async () => {
    // What a provider sends, an event each, cut into the parts the wire brings it in.
    const sends = (events, { cut, end = "\n\n", type = "text/event-stream; charset=utf-8", drop = false, status = 200, headers = {} } = {}) => async (req, res) => {
      const text = Buffer.from(events.map((e) => (typeof e === "string" ? e : `event: ${e.type ?? "x"}\ndata: ${JSON.stringify(e)}`) + end).join(""));
      res.writeHead(status, { "content-type": type, ...headers });
      for (let i = 0; i < text.length; i += cut ?? text.length) {
        res.write(text.subarray(i, i + (cut ?? text.length)));
        if (cut) await new Promise((go) => setImmediate(go));
      }
      if (drop) setTimeout(() => res.destroy(), 20);
      else res.end();
    };
    const start = (over) => ({ type: "message_start", message: { role: "assistant", content: [], stop_reason: null, usage: { input_tokens: 10, output_tokens: 1 }, ...over } });
    const text = (t, index = 0) => ({ type: "content_block_delta", index, delta: { type: "text_delta", text: t } });
    const block = (index, content_block) => ({ type: "content_block_start", index, content_block });
    const over = (stop_reason = "end_turn", usage = { output_tokens: 5 }) => [{ type: "message_delta", delta: { stop_reason }, usage }, { type: "message_stop" }];
    const said = (parts, ...end) => [start(), block(0, { type: "text", text: "" }), ...parts.map((t) => text(t)), ...(end.length ? end : over())];
    const chunk = (delta, finish_reason = null, more = {}) => ({ choices: [{ index: 0, delta, finish_reason }], ...more });
    const ended = (stop = "stop") => [chunk({}, stop), { choices: [], usage: { prompt_tokens: 10, completion_tokens: 5 } }, "data: [DONE]"];
    const saidAi = (parts, ...end) => [chunk({ role: "assistant", content: "" }), ...parts.map((content) => chunk({ content })), ...(end.length ? end : ended())];
    const each = [["anthropic", said], ["openai", saidAi]];
    const price = { in: 2, out: 10 };
    const lined = () => {
      const lines = [];
      return { lines, call: (what, _, job) => job(1).finally(() => lines.push({ ...what })) };
    };

    for (const [provider, make] of each) {
      const { lines, call } = lined();
      const r = run(provider, sends(make(["Hi ", "there, ", "Ana."])), { cfg: { price }, hooks: { call } });
      same(`${provider}: the parts, and the whole`, await r.reads(), [["Hi ", "there, ", "Ana."], "Hi there, Ana."]);
      same(`${provider}: it asks for parts`, [r.sent().body.stream, r.sent().body.stream_options], [true, provider === "openai" ? { include_usage: true } : undefined]);
      same(`${provider}: its cost`, [lines[0].in, lines[0].out, lines[0].cost], [10, 5, 0.00007]);
      const u = r.used();
      ok(`${provider}: what was used`, u.Calls === 1 && u.Tokens === 15n && u.Dollars === 0.00007, String(u.Tokens));
      // However the wire cuts it, and whichever way its lines end.
      for (const how of [{ cut: 1 }, { cut: 7 }, { end: "\r\n\r\n", cut: 3 }, { end: "\r\r", cut: 5 }, { end: "\n\n: still here\n\n" }]) {
        const lines = how.end?.startsWith("\r\r") ? make(["Più ", "🙂🙂 ", "ok"]).map((e) => (typeof e === "string" ? e : `event: x\rdata:${JSON.stringify(e)}`)) : make(["Più ", "🙂🙂 ", "ok"]);
        same(`${provider}: cut ${JSON.stringify(how)}`, await run(provider, sends(lines, how)).reads(), [["Più ", "🙂🙂 ", "ok"], "Più 🙂🙂 ok"]);
      }
      // A server that doesn't send it in parts.
      const flat = provider === "openai" ? says(chat({ content: " all at  once" })) : says(claude({ content: [{ type: "text", text: " all at  once" }] }));
      same(`${provider}: sent whole`, await run(provider, flat).reads(), [[" all", " at", "  once"], " all at  once"]);
      // One of them written over many lines, whose ends are cut in two.
      const folded = make(["one ", "two"]).map((e) => (typeof e === "string" ? e : JSON.stringify(e, null, 1).split("\n").map((l) => `data: ${l}`).join("\r\n")));
      const inTwo = (req, res) => {
        const [head, ...tail] = folded.map((e) => `${e}\r\n\r\n`).join("").split("\r");
        res.writeHead(200, { "content-type": "text/event-stream" });
        res.write(`${head}\r`);
        setTimeout(() => res.end(tail.join("\r")), 30);
      };
      // Without a key, as a model on this machine may be: what clears a key waits for whole lines.
      for (const cfg of [{}, { key: undefined }]) same(`${provider}: over many lines`, await run(provider, inTwo, { cfg }).reads(), [["one ", "two"], "one two"]);
      // How it can go wrong once it has begun.
      const breaks = (events, how) => run(provider, sends(events, how)).reads();
      const cutOff = provider === "openai" ? ended("length") : over("max_tokens");
      same(`${provider}: cut off`, await breaks(make(["one ", "two"], ...cutOff)), [["one "], ["CutOff", { maxTokens: 100 }]]);
      const loads = { type: "error", error: { type: "overloaded_error", message: `busy with ${KEY}` } };
      const busy = run(provider, sends(make(["one "], loads)));
      same(`${provider}: too busy in the middle`, [await busy.reads(), busy.tries()], [[["one "], ["Busy", { retryAfterMs: null }]], 1]);
      const other = await breaks(make(["one "], { type: "error", error: { type: "api_error", message: `broke with ${KEY}` } }));
      same(`${provider}: an error in the middle, without the key`, other, [["one "], ["Rejected", { status: 500, message: "broke with ***" }]]);
      const gone = lined();
      const dropped = run(provider, sends(make(["one "], ": x"), { drop: true }), { cfg: { price }, hooks: { call: gone.call } });
      same(`${provider}: gone in the middle`, [await dropped.reads(), dropped.tries(), gone.lines[0].cost], [[["one "], ["Unreachable", { why: "the connection ended before the answer did" }]], 1, null]);
      const lost = lined();
      const early = await run(provider, sends(make(["one "], ": x")), { cfg: { price }, hooks: { call: lost.call } }).reads();
      ok(`${provider}: an answer that stops and doesn't say why`, early[1][0] === "Unreachable" && lost.lines[0].cost === null, [early, lost.lines]);
      same(`${provider}: what isn't an event of theirs`, (await breaks(make(["one "], "data: {oops")))[1], ["Unreachable", { why: "the answer isn't in the form a model's is" }]);
      // A server that goes on after that is left.
      const on = run(provider, (req, res) => (res.writeHead(200, { "content-type": "text/event-stream" }), res.write("data: {oops\n\n")));
      await on.reads();
      for (let i = 0; i < 50 && !closed.has(on.model); i++) await new Promise((go) => setTimeout(go, 10));
      same(`${provider}: and left there`, closed.get(on.model), true);
      // Before anything has been said it is tried again, as every question is.
      const again = run(provider, [provider === "openai" ? wrongAi("x", "x", "x", 503, { "retry-after": "0" }) : wrong("overloaded_error", "x", 529, { "retry-after": "0" }), sends(make(["one"]))]);
      same(`${provider}: turned away, then answered`, [await again.reads(), again.tries()], [[["one"], "one"], 2]);
      const moved = run(provider, (req, res) => (res.writeHead(307, { location: "/elsewhere" }), res.end()));
      const before = elsewhere;
      same(`${provider}: sent elsewhere`, [(await moved.reads())[1][0], elsewhere - before], ["Unreachable", 0]);
      // Whoever has read enough ends the question.
      const enough = run(provider, async (req, res) => {
        res.writeHead(200, { "content-type": "text/event-stream" });
        for (const e of make([..."abcdefgh"].map((c) => `${c} `))) {
          res.write(`data: ${JSON.stringify(e)}\n\n`);
          await new Promise((go) => setTimeout(go, 20));
        }
      });
      const [first, how] = await enough.reads({}, { stop: 2 });
      for (let i = 0; i < 50 && !closed.has(enough.model); i++) await new Promise((go) => setTimeout(go, 10));
      same(`${provider}: left early`, [first, how, closed.get(enough.model)], [["a ", "b "], ["Unreachable", { why: "the call was cancelled" }], true]);
      const slow = await run(provider, async (req, res) => (res.writeHead(200, { "content-type": "text/event-stream" }), res.write(`data: ${JSON.stringify(make(["one "])[0])}\n\n`))).reads({ timeoutMs: 150 });
      same(`${provider}: quiet for too long`, slow[1], ["TimedOut", { afterMs: 150 }]);

      // The key, wherever the parts divide it, and with text of every kind round it.
      for (const [head, tail] of [["it is ", " there"], ["", ""], ["é", "é"], ["\n", "\u{1F438}"]]) {
        const all = `${head}${KEY}${tail}`;
        for (let i = 0; i <= all.length; i++) {
          const parts = [all.slice(0, i), all.slice(i, i + 3), all.slice(i + 3)].filter((p) => p !== "");
          const [got, end] = await run(provider, sends(make(parts))).reads();
          if (got.join("") !== `${head}***${tail}` || end !== `${head}***${tail}`) ok(`${provider}: the key, cut at ${i}`, false, got);
        }
        count++;
      }
      // Written the ways that a key goes on over spaces and lines, in parts of every size: what
      // comes in parts is what comes whole. One of them has spaces of its own.
      const b64 = (text) => Buffer.from(text).toString("base64");
      const inLines = (text, n, end) => text.match(new RegExp(`.{1,${n}}`, "gs")).join(end);
      const mail = (text) => [...Buffer.from(text)].map((c, i) => (c > 126 || c === 61 ? `=${c.toString(16).toUpperCase()}` : String.fromCharCode(c)) + (i % 7 === 6 ? "=\n" : "")).join("");
      for (const secret of [KEY, "abcd efgh ijkl mnop", "clé très secrète à moi", "-----BEGIN KEY-----\nAbCd\nEfGh\n-----END KEY-----"]) {
        const held = { settings: { KEY, OTHER: secret }, secrets: new Map([["OTHER", { hosts: ["example.com"], header: "authorization" }]]) };
        for (const [form, written] of [["itself", secret], ["base64 in lines", inLines(b64(secret), 10, "\n")], ["base64 in lines of mail", inLines(b64(`key: ${secret}!`), 8, "\r\n\r\n")], ["mail", mail(secret)], ["with nothing between", [...secret].join("\0")]]) {
          const all = `So it is: ${written}\nand that is all, there is no more to it than this.`;
          for (const size of [1, 3, 7, all.length]) {
            const [got, end] = await run(provider, sends(make(inLines(all, size, "\u0001").split("\u0001"))), held).reads();
            if (got.join("") !== end || !end.includes("***") || end.includes(written)) ok(`${provider}: \`${secret.slice(0, 9)}\` as ${form}, ${size} at a time`, false, [got.join(""), end]);
          }
          count++;
        }
      }
      // Broken off in the middle of it: what has come of a word isn't given.
      for (const at of [1, 9, KEY.length - 1, KEY.length]) {
        const [got] = await run(provider, sends(make(["it is ", KEY.slice(0, at)], ": x"))).reads();
        same(`${provider}: broken off ${at} into the key`, got, ["it is "]);
      }
      // A line that no key goes on after doesn't wait, and one that it may waits for the next.
      same(`${provider}: lines`, (await run(provider, sends(make(["One.\n", "two\n", "\n", "three\n\n", "four, ", "five"]))).reads())[0], ["One.\n", "two\n\nthree\n\nfour, ", "five"]);

      // An error in place of an answer is what its status would have been.
      for (const first of [[], [{ type: "ping" }]]) {
        const twice = run(provider, [sends([...first, { type: "error", error: { type: "overloaded_error", message: "Overloaded" } }]), sends(make(["one"]))], { cfg: { price } });
        same(`${provider}: too busy at first`, [await twice.reads(), twice.tries(), twice.used().Dollars], [[["one"], "one"], 2, 0.00007]);
      }
      // Only one that is too busy is: what no wait mends is said the first time, and as what
      // its status would have said.
      for (const [error, says_, tries] of [
        [{ type: "invalid_request_error", code: null }, ["Rejected", 400], 1],
        [{ type: "authentication_error" }, ["Rejected", 401], 1],
        [{ type: "invalid_request_error", code: "model_not_found" }, ["Rejected", 404], 1],
        [{ type: "insufficient_quota", code: "insufficient_quota" }, ["Rejected", 429], 1],
        [{ type: "BadRequestError", code: 400 }, ["Rejected", 400], 1],
        [{ type: "rate_limit_error" }, ["Busy", undefined], 1],
        [{ type: "request_too_large" }, ["TooLong", undefined], 1],
        [{ type: "api_error" }, ["Rejected", 500], 1],
        [{ message: "no" }, ["Rejected", 500], 1],
        [{ type: "x", code: 503 }, "one", 2],
      ]) {
        const no = run(provider, [sends([{ type: "error", error: { message: "no", ...error } }]), sends(make(["one"]))], { cfg: { price } });
        const [, end] = await no.reads();
        same(`${provider}: ${JSON.stringify(error)} at first`, [Array.isArray(end) ? [end[0], end[1].status] : end, no.tries()], [says_, tries]);
      }
      const late = run(provider, [sends([make([])[0], { type: "error", error: { type: "overloaded_error", message: "Overloaded" } }]), sends(make(["one"]))]);
      same(`${provider}: too busy once it had begun`, [(await late.reads())[1][0], late.tries()], ["Busy", 1]);

      // One under way is counted, and what it costs isn't known yet.
      const now = run(provider, sends(make(["a ", "b"])), { cfg: { price } });
      const seenOf = [];
      await now.reads({}, { during: () => seenOf.push([now.used().Calls, now.used().Dollars === undefined]) });
      same(`${provider}: counted while it is answered`, [seenOf[0], now.used().Calls, now.used().Dollars], [[1, true], 1, 0.00007]);

      // What nobody will read isn't kept.
      const asker = { root: {}, talk: {} };
      const left = run(provider, sends(make(["a ", "b ", "c"])), { hooks: { context: () => asker } });
      const [place, going] = [left.built.pieces(), new AbortController()];
      await left.built.ask(JSON.stringify({ model: "fast", prompt: "p", system: "", schema: null, maxTokens: 100, timeoutMs: 5000, pieces: place }), going.signal);
      const firstOf = await left.built.piece(place, new AbortController().signal);
      going.abort();
      // As the loader does, when the task that asked is over: here while a tool runs, so that it
      // never came to saying that there is no more.
      asker.left();
      same(`${provider}: left before the end of it`, [firstOf.Text, await left.built.piece(place, new AbortController().signal)], ["a ", undefined]);

      // Nor is the place of one that nobody was asked.
      const no = run(provider, [], { hooks: { context: () => ({ root: {}, talk: {} }) } }).built;
      const [empty, stays] = [no.pieces(), new AbortController().signal];
      const told = no.whole(empty, stays);
      const none = await no.piece(empty, stays);
      await told;
      same(`${provider}: refused before it was asked`, [none, await Promise.race([no.whole(empty, stays).then(() => "gone"), new Promise((ok) => setTimeout(ok, 50, "kept"))])], [undefined, "gone"]);

      // Its form can't be read, and it has been answered all the same.
      const packed = run(provider, sends(make(["one"]), { headers: { "content-encoding": "zstd" } }), { cfg: { price } });
      same(`${provider}: in a coding nobody undoes`, [(await packed.reads())[1], packed.used().Calls, packed.used().Dollars === undefined, packed.spent().tokens > 100], [["Unreachable", { why: "the answer came in a form that can't be searched for keys" }], 1, true, true]);

      // Nothing is lost or moved, and no character is given in halves.
      const [halves, joined] = await run(provider, sends(make(["a\ud83d", "\udc38 b", "\ud83d"]))).reads();
      ok(`${provider}: no half of a character`, JSON.stringify(halves) === JSON.stringify(["a\u{1F438} ", "b\ud83d"]) && joined === "a\u{1F438} b\ud83d", halves);
    }

    // A count that is said again only goes up, and one that is said to be nothing is as it was.
    const cached = run("anthropic", sends([start({ usage: { input_tokens: 10, cache_creation_input_tokens: 1000, cache_read_input_tokens: 7, output_tokens: 1 } }), block(0, { type: "text", text: "hi" }), ...over("end_turn", { input_tokens: 0, cache_creation_input_tokens: null, cache_read_input_tokens: null, output_tokens: 5 })]));
    await cached.reads();
    same("counts said twice", String(cached.used().Tokens), "1022");
    same("words of no block", (await run("anthropic", sends([start(), text("x"), ...over()])).reads())[1], ["Unreachable", { why: "a part of the answer belongs to nothing in it" }]);
    // Forty thousand parts that are lists take as long as twice twenty thousand.
    const many = performance.now();
    const listed = await run("openai", sends([...Array(40_000).fill(chunk({ content: [{ type: "text", text: "a" }] })), ...ended()])).reads({ timeoutMs: 60_000 });
    ok("many small lists", listed[1].length === 40_000 && performance.now() - many < 4000, performance.now() - many);

    // Its size, eight times what an answer that comes whole may have, since every token is in
    // an event of its own.
    const sized = async (bytes) => {
      const [model, key] = [`scene-${++runs}`, "KEY"];
      const got = [];
      scenes.set(model, [sends(["data: one", ...Array(9).fill(`: ${"x".repeat(96)}`)])]);
      const { events } = llmWire(made, { llm: { fast: { provider: "openai", model, url: `${HERE}/v1`, key } }, secrets: new Map(), settings: { KEY } });
      return events({ url: `${HERE}/v1/chat/completions`, headers: [["content-type", "application/json"]], body: JSON.stringify({ model }), timeoutMs: 5000, maxBytes: bytes }, (data) => got.push(data)).then(() => got, (e) => e.name);
    };
    same("as large as this reads, and larger", [await sized(120), await sized(110)], [["one"], "TooLarge"]);

    // What an answer of Claude's is made of, put together again.
    const think = [
      start(),
      { type: "ping" },
      block(0, { type: "thinking", thinking: "", signature: "" }),
      { type: "content_block_delta", index: 0, delta: { type: "thinking_delta", thinking: "h" } },
      { type: "content_block_delta", index: 0, delta: { type: "thinking_delta", thinking: "m" } },
      { type: "content_block_delta", index: 0, delta: { type: "signature_delta", signature: "sig" } },
      { type: "content_block_stop", index: 0 },
      block(1, { type: "text", text: "Let " }),
      text("me look. ", 1),
      block(2, { type: "tool_use", id: "t1", name: "Look", input: {} }),
      { type: "content_block_delta", index: 2, delta: { type: "input_json_delta", partial_json: '{"at": 90071' } },
      { type: "content_block_delta", index: 2, delta: { type: "something_new", of: "a later version" } },
      { type: "content_block_delta", index: 2, delta: { type: "input_json_delta", partial_json: "99254740993}" } },
      block(3, { type: "tool_use", id: "t2", name: "Look", input: {} }),
    ];
    const [came, turn] = await run("anthropic", sends([...think, ...over("tool_use")])).reads({}, { how: "step" });
    same("a turn's text", came, ["Let ", "me look. "]);
    same("its calls, every digit of them", turn.calls, [{ id: "t1", name: "Look", input: '{"at":9007199254740993}' }, { id: "t2", name: "Look", input: "{}" }]);
    same("and what is kept of it", JSON.parse(turn.raw).content?.slice(0, 2) ?? JSON.parse(turn.raw).slice(0, 2), [{ type: "thinking", thinking: "hm", signature: "sig" }, { type: "text", text: "Let me look. " }]);
    same("a call that stops in the middle", (await run("anthropic", sends([...think.slice(0, 11), ...over("tool_use")])).reads({}, { how: "step" }))[1][0], "Unreachable");
    same("parts out of their order", (await run("anthropic", sends([start(), block(1, { type: "text", text: "x" }), ...over()])).reads())[1][0], "Unreachable");

    // And of OpenAI's, whose calls come in pieces, some servers' without a number.
    const call = (index, id, fn) => chunk({ tool_calls: [{ index, id, type: "function", function: fn }] });
    for (const [what, calls] of [
      ["calls in pieces", [call(0, "t1", { name: "Look", arguments: "" }), call(0, undefined, { arguments: '{"at"' }), call(0, undefined, { arguments: ":1}" }), call(1, "t2", { name: "Look", arguments: '{"at":2}' })]],
      ["calls with no number", [call(undefined, "t1", { name: "Look", arguments: '{"at"' }), call(undefined, undefined, { arguments: ":1}" }), call(undefined, "t2", { name: "Look", arguments: '{"at":2}' })]],
      ["two calls of one number", [call(0, "t1", { name: "Look", arguments: '{"at"' }), call(0, undefined, { arguments: ":1}" }), call(0, "t2", { name: "Look", arguments: '{"at"' }), call(0, undefined, { arguments: ":2}" })]],
      ["no number, and a name with every part", [call(undefined, "t1", { name: "Look", arguments: '{"at"' }), call(undefined, "t1", { name: "Look", arguments: ":1}" }), call(undefined, "t2", { name: "Look", arguments: '{"at":2}' })]],
      ["an id of its own with every part", [call(0, "t1", { name: "Look", arguments: "" }), call(0, "x1", { arguments: '{"at"' }), call(0, "x2", { arguments: ":1}" }), call(1, "t2", { name: "Look", arguments: '{"at"' }), call(1, "x3", { arguments: ":2}" })]],
      ["the same, and no number", [call(undefined, "t1", { name: "Look", arguments: '{"at"' }), call(undefined, "x1", { arguments: ":1}" }), call(undefined, "t2", { name: "Look", arguments: '{"at":2}' })]],
      ["two calls of one number, side by side", [call(0, "t1", { name: "Look", arguments: '{"at"' }), call(0, "t2", { name: "Look", arguments: '{"at"' }), call(0, "t1", { arguments: ":1}" }), call(0, "t2", { arguments: ":2}" })]],
      ["names said with every part", [call(0, "t1", { name: "Look", arguments: '{"at"' }), call(0, "t1", { name: "Look", arguments: ":1}" }), call(1, "t2", { name: "Look", arguments: '{"at":2}' })]],
    ]) {
      const [got, end] = await run("openai", sends([chunk({ role: "assistant", content: null }), ...calls, ...ended("tool_calls")])).reads({}, { how: "step" });
      same(what, [got, end.calls], [[], [{ id: "t1", name: "Look", input: '{"at":1}' }, { id: "t2", name: "Look", input: '{"at":2}' }]]);
    }
    same("a call that belongs to none", (await run("openai", sends([call("length", "t1", { name: "Look", arguments: "{}" }), ...ended("tool_calls")])).reads({}, { how: "step" }))[1], ["Unreachable", { why: "a call in the answer can't be read" }]);
    // Cut where one part ends and the next begins, and counted in every part: it said less
    // than it used.
    const counted = run("openai", sends([chunk({ content: "one two" }, null, { usage: { prompt_tokens: 10, completion_tokens: 2 } })]), { cfg: { price } });
    same("a count with every part, and no end", [(await counted.reads())[1][0], counted.used().Dollars], ["Unreachable", undefined]);
    // A name a program's objects could be reached by is a name like any other.
    await run("openai", sends(['data: {"choices":[{"index":0,"delta":{"__proto__":{"bad":1},"content":"ok"}}]}', ...ended()])).reads();
    ok("no prototype written", {}.bad === undefined);

    const r = run("anthropic", sends([...think.slice(0, 7), block(1, { type: "tool_use", id: "t1", name: "Look", input: {} }), ...over("tool_use")]));
    same("no words of its own", (await r.reads({}, { how: "step" }))[0], []);

    // The key in every place an answer has, sent whole and a few letters at a time, for each way
    // of asking: a fourth way in had none of what holds the other three (Phase 7's audit, 7-2).
    const holds = (x) => {
      if (typeof x === "string") {
        if (x.includes(KEY)) return true;
        const inner = /^[[{"]/.test(x) ? llmParsed(x) : undefined;
        return inner !== undefined && holds(inner);
      }
      return typeof x === "object" && x !== null && Object.entries(x).some((e) => e.some(holds));
    };
    const llmParsed = (text) => {
      try {
        return JSON.parse(text);
      } catch {
        return undefined;
      }
    };
    const told = `it is ${KEY} there`;
    const input = { word: told, list: [{ [KEY]: KEY }] };
    const bits = (text, n) => text.match(new RegExp(`.{1,${n}}`, "gs"));
    const inPlaces = {
      anthropic: (stops, n) => {
        const content = [{ type: "thinking", thinking: told, signature: KEY }, { type: "redacted_thinking", data: KEY }, { type: "text", text: told }, ...(stops ? [{ type: "tool_use", id: `t-${KEY}`, name: "Look", input }] : [])];
        const delta = (index, type, of, all) => bits(all, n).map((v) => ({ type: "content_block_delta", index, delta: { type, [of]: v } }));
        const events = content.flatMap((b, i) => [
          block(i, b.type === "thinking" ? { ...b, thinking: "", signature: "" } : b.type === "text" ? { ...b, text: "" } : b.type === "tool_use" ? { ...b, input: {} } : b),
          ...(b.type === "thinking" ? [...delta(i, "thinking_delta", "thinking", told), { type: "content_block_delta", index: i, delta: { type: "signature_delta", signature: KEY } }] : []),
          ...(b.type === "text" ? delta(i, "text_delta", "text", told) : []),
          ...(b.type === "tool_use" ? delta(i, "input_json_delta", "partial_json", JSON.stringify(input)) : []),
        ]);
        const stop = stops ? "tool_use" : "end_turn";
        return [says(claude({ content, stop_reason: stop })), sends([start(), ...events, ...over(stop)])];
      },
      openai: (stops, n) => {
        const fn = { name: "Look", arguments: JSON.stringify(input) };
        const message = { role: "assistant", content: told, reasoning_content: told, ...(stops ? { tool_calls: [{ id: `t-${KEY}`, type: "function", function: fn }] } : {}) };
        const events = ["content", "reasoning_content"].flatMap((k) => bits(told, n).map((v) => chunk({ [k]: v })));
        const calls = stops ? [call(0, `t-${KEY}`, { name: "Look", arguments: "" }), ...bits(fn.arguments, n).map((v) => call(0, undefined, { arguments: v }))] : [];
        const stop = stops ? "tool_calls" : "stop";
        return [says(chat(message, {}, { finish_reason: stop })), sends([chunk({ role: "assistant", content: "" }), ...events, ...calls, ...ended(stop)])];
      },
    };
    for (const [provider, make] of Object.entries(inPlaces)) {
      for (const stops of [true, false]) {
        for (const n of [1, 5, 1000]) {
          for (const [sent, server] of [["whole", make(stops, n)[0]], [`${n} at a time`, make(stops, n)[1]]]) {
            for (const [way, asks] of [
              ["a step read as it is written", (r) => r.reads({ keep: true }, { how: "step" })],
              ...(sent === "whole" ? [["a step", (r) => r.step({ keep: true })]] : []),
              ...(stops ? [] : [["a question read as it is written", (r) => r.reads()], ...(sent === "whole" ? [["a question", (r) => r.fails()]] : [])]),
            ]) {
              const got = await asks(run(provider, server));
              const text = JSON.stringify(got);
              ok(`${provider}: ${way}, sent ${sent}: it is answered, and without the key`, text.includes("***") && !holds(got) && (!stops || text.includes('"calls":[{')), text.slice(0, 600));
            }
          }
        }
      }
    }

    // What each request used is its own.
    const roots = [{}, {}];
    let at = 0;
    const two = run("anthropic", [says(claude()), says(claude()), drops], { cfg: { price }, hooks: { context: () => ({ root: roots[at], talk: {} }) } });
    await two.reads();
    at = 1;
    ok("another's is not counted", two.used().Calls === 0 && two.used().Dollars === 0);
    await two.reads();
    await two.reads();
    ok("what isn't known of one isn't known of them all", two.used().Calls === 2 && two.used().Tokens === 15n && two.used().Dollars === undefined, String(two.used().Dollars));
    at = 0;
    ok("and the first is as it was", two.used().Calls === 1 && two.used().Dollars === 0.00007);
    const none = run("anthropic", says(claude()), { cfg: { tokens: 5 } });
    await none.reads();
    ok("what was never sent costs nothing", none.used().Calls === 0 && none.used().Dollars === 0, none.used().Calls);
  };
  if (only === "parts") {
    await parts();
    return bad;
  }

  // A step of an agent's (decision 0125). `tests/host/agents.mjs` has whole runs.
  {
    const use = (over = {}) => ({ type: "tool_use", id: "t1", name: "Look", input: { at: "x" }, ...over });
    const fn = (over = {}, id = "t1") => ({ id, type: "function", function: { name: "Look", arguments: '{"at": "x"}', ...over } });
    const turn = (blocks, stop = "tool_use") => says(claude({ content: blocks, stop_reason: stop }));
    const ai = (calls, stop = "tool_calls", more = {}) => says(chat({ content: null, tool_calls: calls, ...more }, {}, { finish_reason: stop }));
    const one = [{ id: "t1", name: "Look", input: '{"at":"x"}' }];
    const calls = async (what, r, want, over) => {
      const got = await r.step(over);
      same(what, got.calls ?? got, want);
    };
    await calls("a call", run("anthropic", turn([use()])), one);
    await calls("a call, openai", run("openai", ai([fn()])), one);
    await calls("a call where the server says it stopped", run("openai", ai([fn()], "stop")), one);
    // Only a turn that ended to call something has whole calls in it.
    await calls("a call in a turn that was cut off", run("anthropic", turn([use()], "max_tokens")), ["CutOff", { maxTokens: 100 }]);
    await calls("a call in a turn that was cut off, openai", run("openai", ai([fn()], "length")), ["CutOff", { maxTokens: 100 }]);
    for (const stop of ["schema_enforcement_failed", "refusal"]) {
      const got = await run("anthropic", turn([{ type: "text", text: "x" }, use()], stop)).step();
      ok(`a call in a turn that ended in ${stop}`, Array.isArray(got), got);
    }
    ok("a call beside a refusal, openai", (await run("openai", ai([fn()], "stop", { refusal: "No." })).step())[0] === "Refused");
    const kept = await run("anthropic", turn([{ type: "text", text: "hello" }, use()], "end_turn")).step();
    same("a call in a turn that is over", kept, { text: "hello", calls: [], raw: "" });
    // One that says it calls something and doesn't, or not so that it can be answered.
    for (const [what, r] of [
      ["no call", run("anthropic", turn([{ type: "text", text: "x" }]))],
      ["no call, openai", run("openai", ai([]))],
      ["no list of calls, openai", run("openai", ai(undefined))],
      ["no id", run("anthropic", turn([use({ id: undefined })]))],
      ["no name", run("anthropic", turn([use({ name: 3 })]))],
      ["no id, openai", run("openai", ai([fn({}, null)]))],
      ["one good and one without a name, openai", run("openai", ai([fn(), fn({ name: undefined })]))],
    ]) same(what, (await r.step())[0], "Unreachable");
    // What a model wrote as arguments, whatever it is, is text the program reads strictly.
    for (const [given, want] of [["", "{}"], [" ", "{}"], [undefined, "{}"], [{ at: 1 }, '{"at":1}'], ["{", "{"], ["null", "null"], ['{"n": 9007199254740993, "e": 1e400, "z": 1.0}', '{"n":9007199254740993,"e":1e400,"z":1.0}']]) {
      await calls(`arguments ${JSON.stringify(given)}`, run("openai", ai([fn({ arguments: given })])), [{ ...one[0], input: want }]);
    }
    await calls("no input", run("anthropic", turn([use({ input: undefined })])), [{ ...one[0], input: "{}" }]);
    // What can't be seen is written out, and reads the same.
    const hidden = "a\u200b\u202e\u{E0041}\u2028\u0085\ufeffé\u{1F438}";
    for (const r of [run("anthropic", turn([use({ input: { at: hidden } })])), run("openai", ai([fn({ arguments: JSON.stringify({ at: hidden }) })]))]) {
      const [{ input }] = (await r.step()).calls;
      ok("hidden characters show", input === '{"at":"a\\u200b\\u202e\\udb40\\udc41\\u2028\\u0085\\ufeffé\u{1F438}"}' && JSON.parse(input).at === hidden, input);
    }
    // Blank to whoever is asked, though Unicode calls none of them hidden: an empty Braille
    // cell, a null notehead, wide and thin spaces, one that doesn't break, and half a pair.
    for (const blank of ["\u2800", "\u{1D159}", "\u{16FE4}", "\u{13441}", "\u{13442}", "\u{1107F}", "\u200c", "\u200d", "\ufe0f", "\u3000", "\u2009", "\u00a0", "\ud800", "\ue000"]) {
      const [{ input }] = (await run("anthropic", turn([use({ input: { at: `to${blank}me and you` } })])).step()).calls;
      const units = blank.split("").map((u) => `\\u${u.charCodeAt(0).toString(16).padStart(4, "0")}`).join("");
      same("a blank character shows", input, `{"at":"to${units}me and you"}`);
    }
    // Joiners that a script spells with, or that make one picture of several, are writing.
    for (const [said, want] of [
      ["\u0645\u06cc\u200c\u062e\u0648\u0627\u0647\u0645 \u0915\u094d\u200d\u0937 \u2764\ufe0f \u{1F468}\u{1F3FD}\u200d\u{1F469}\u200d\u{1F467} \u{1F3F3}\ufe0f\u200d\u{1F308}"],
      ["\u0645\u200c\u200c\u062e", "\u0645\\u200c\\u200c\u062e"],
      ["\u2764\ufe0f\ufe0f", "\u2764\ufe0f\\ufe0f"],
      ["\u0645\u200d.", "\u0645\\u200d."],
    ]) {
      const [{ input }] = (await run("anthropic", turn([use({ input: { at: said } })])).step()).calls;
      same("a joiner in its place", input, `{"at":"${want ?? said}"}`);
    }
    // Arguments too deep to read twice are no mistake of the program's.
    for (const r of [run("anthropic", turn([use({ input: DEEP })])), run("openai", ai([fn({ arguments: "[".repeat(5000) + "]".repeat(5000) })]))]) {
      const got = await r.step();
      ok("a call that is too deep", got[0] === "Unreachable" ? got[1].why === "a call in the answer can't be read" : got.calls?.[0].input.startsWith("[["), got[1] ?? got);
    }
    // The key, wherever a turn repeats it.
    const spills = await run("anthropic", turn([{ type: "text", text: KEY }, use({ input: { at: KEY } })])).step();
    ok("the key in a turn", !JSON.stringify(spills).includes(KEY), spills);
    // Over two parts of a turn that is kept, one that ends in a call and one that doesn't:
    // `Chat.Save` writes both out (Phase 6's security audit, 6-4). The rest stays as it came.
    const halved = [{ type: "text", text: `it is ${KEY.slice(0, 9)}` }, { type: "thinking", thinking: "x", signature: "s" }, { type: "text", text: KEY.slice(9) }];
    const cleared = [{ type: "text", text: "it is ***" }, halved[1], { type: "text", text: "***" }];
    for (const [what, provider, answer, want] of [
      ["with a call", "anthropic", turn([...halved, use()]), [...cleared, use()]],
      ["with none", "anthropic", turn(halved, "end_turn"), cleared],
      ["openai", "openai", says(chat({ role: "assistant", content: halved })), cleared],
      ["with no key in it", "anthropic", turn([halved[1], { type: "text", text: "it" }], "end_turn"), [halved[1], { type: "text", text: "it" }]],
    ]) {
      const { raw } = await run(provider, answer).step({ keep: true });
      const got = JSON.parse(raw);
      same(`a key over two parts of a turn, ${what}`, got.content ?? got, want);
    }
    // Spelled so that only what is read out of the arguments holds it: the loader undoes that.
    const [{ input: spelled }] = (await run("openai", ai([fn({ arguments: JSON.stringify({ at: KEY }).replace("sk_", "\\u0073k_") })])).step()).calls;
    same("the key spelled another way in a call", spelled, '{"at":"***"}');
    // What came before is sent as it was, and counted before it is sent.
    const steps = [{ raw: '[{"type":"thinking","n":9007199254740993},{"type":"tool_use","id":"t1"}]', said: [{ id: "t1", tool: "Look", text: "x".repeat(400), failed: false }] }];
    const again = run("anthropic", says(claude()));
    same("text after a step", await again.step({ steps }), { text: "hello", calls: [], raw: "" });
    same("a step is counted", again.spent(), { calls: 1, tokens: 15 });
    same("the roles", again.sent().body.messages.map((m) => m.role), ["user", "assistant", "user"]);
    for (const over of [{ steps }, { tools: [{ name: "Look", about: "x".repeat(400), schema: "{}" }] }]) {
      const poor = run("anthropic", says(claude()), { cfg: { tokens: 1500 } });
      same("more than there are tokens for", [(await poor.step({ ...over, prompt: "x".repeat(150) }))[0], poor.tries()], ["BudgetExceeded", 0]);
    }
    const bare = run("anthropic", says(claude()));
    await bare.step({ tools: [] });
    ok("no tools", !("tools" in bare.sent().body), bare.sent().body);
    same("a question that isn't one", (await bare.step({ tools: "x" }))[0], (await bare.fails({ prompt: 3 }))[0]);
    // A conversation (decision 0126): what was asked next goes between the turns, and one
    // another kind of provider wrote is turned down with nothing sent.
    const claudes = { raw: '[{"type":"text","text":"hi"}]', said: [] };
    const openais = { raw: '{"content":"hi","refusal":null}', said: [] };
    const next = { user: "and now?", raw: "", said: [] };
    for (const [provider, own, others, turn] of [
      ["anthropic", claudes, openais, { role: "assistant", content: [{ type: "text", text: "hi" }] }],
      ["openai", openais, claudes, { content: "hi", refusal: null, role: "assistant" }],
    ]) {
      const on = run(provider, says(provider === "anthropic" ? claude() : chat()));
      await on.step({ steps: [own, next] });
      same(`a conversation, ${provider}`, on.sent().body.messages.map(({ cache_control, ...m }) => m).slice(-2), [turn, { role: "user", content: "and now?" }]);
      const no = run(provider, says(claude()));
      const why = await no.step({ steps: [others, next] });
      same(`another provider's, ${provider}`, [why[0], await no.tries()], ["Rejected", 0]);
    }
  }

  // Which conversations have read text from outside (`std/agents.crn`).
  {
    const ctx = {};
    const talk = OWN_LLM.exports({ ...quick, context: () => ctx, llm: {}, limits: [], secrets: new Map(), settings: {}, granted: () => true }).talk;
    const said = (what, want) => same(`talk: ${what}`, talk(what.split(",")[0]), want);
    said("open", false);
    said("next, with nothing read", false);
    said("open, a helper's", false);
    said("next, in the helper", false);
    said("outside, in the helper", true);
    said("next, in the helper that read it", true);
    said("close, the helper's", true);
    said("any, before the one that asked for it is asked again", true);
    said("next, in the one that asked for it", true);
    said("open, a second helper's", true);
    said("next, in one that read nothing itself", true);
    said("close, the second's", true);
    said("close", true);
    said("any, in no conversation", false);
    said("open, another", false);
    said("any, in another conversation", false);
    said("next, in another conversation", false);
  }

  // What is sent.
  {
    const r = run("anthropic", says(claude()));
    same("anthropic answers", await r.ask({ system: "Be short.", schema }), "hello");
    const { url, method, headers, body } = r.sent();
    same("anthropic address", [method, url], ["POST", "/v1/messages"]);
    same("anthropic headers", [headers.authorization, "x-api-key" in headers, headers["anthropic-version"], headers["content-type"]], [`Bearer ${KEY}`, false, "2026-10-21", "application/json"]);
    same("anthropic body", body, { model: r.model, max_tokens: 100, system: "Be short.", messages: [{ role: "user", content: "Say hello" }], output_config: { format: { type: "json_schema", schema } } });
    same("anthropic usage", r.spent(), { calls: 1, tokens: 15 });
    await r.ask();
    same("anthropic plain body", r.sent().body, { model: r.model, max_tokens: 100, messages: [{ role: "user", content: "Say hello" }] });
  }
  {
    const r = run("openai", says(chat()));
    same("openai answers", await r.ask({ system: "Be short.", schema }), "hello");
    const { url, headers, body } = r.sent();
    same("openai address", [url, headers.authorization], ["/v1/chat/completions", `Bearer ${KEY}`]);
    same("openai body", body, { model: r.model, messages: [{ role: "system", content: "Be short." }, { role: "user", content: "Say hello" }], max_completion_tokens: 100, max_tokens: 100, store: false, response_format: { type: "json_schema", json_schema: { name: "answer", strict: true, schema } } });
    same("openai usage", r.spent(), { calls: 1, tokens: 15 });
    // Away from this machine the older name isn't sent, which OpenAI's newer models refuse.
    let far;
    const send = async (q) => ((far = q), { status: 200, headers: [], text: JSON.stringify(chat()) });
    const away = run("openai", says(chat()), { cfg: { url: undefined }, hooks: { send } });
    await away.ask();
    same("openai far away", [far.url, "max_tokens" in JSON.parse(far.body), JSON.parse(far.body).store], ["https://api.openai.com/v1/chat/completions", false, false]);
    const claudeAway = run("anthropic", says(claude()), { cfg: { url: undefined }, hooks: { send: async (q) => ((far = q), { status: 200, headers: [], text: JSON.stringify(claude()) }) } });
    await claudeAway.ask();
    same("anthropic far away", far.url, "https://api.anthropic.com/v1/messages");
    ok("no key in the address or the body", !far.url.includes("sk_demo") && !far.body.includes("sk_demo"));
    const bare = run("openai", says(chat()), { cfg: { key: undefined } });
    same("a local server without a key", [await bare.ask(), bare.sent().headers.authorization], ["hello", undefined]);
    const slash = run("anthropic", says(claude()), { cfg: { url: `${HERE}/v1/` } });
    same("an address with `/v1/` after it", [await slash.ask(), slash.sent().url], ["hello", "/v1/messages"]);
    const line = run("anthropic", says(claude()), { settings: { KEY: `${KEY}\n` } });
    same("a key with a line break after it", [await line.ask(), line.sent().headers.authorization], ["hello", `Bearer ${KEY}`]);
  }

  // What is read.
  same("several blocks", await run("anthropic", says(claude({ content: [{ type: "thinking", thinking: "hm", text: "NO" }, { type: "text", text: "a" }, { type: "new_kind", text: "NO" }, null, 7, { type: "text", text: 9 }, { type: "text", text: "b" }] }))).ask(), "ab");
  same("several parts", await run("openai", says(chat({ content: [{ type: "text", text: "a" }, { type: "text", text: "b" }] }))).ask(), "ab");
  same("no blocks", await run("anthropic", says(claude({ content: [] }))).ask(), "");
  same("only thinking", await run("anthropic", says(claude({ content: [{ type: "thinking", thinking: "", signature: "x" }] }))).ask(), "");
  same("null content", await run("openai", says(chat({ content: null }))).ask(), "");
  for (const [provider, body] of [["anthropic", "null"], ["anthropic", "[]"], ["anthropic", '"x"'], ["anthropic", "{}"], ["anthropic", '{"content":"x","stop_reason":"end_turn"}'], ["anthropic", '{"__proto__":{"content":[],"stop_reason":"end_turn"}}'], ["anthropic", "{oops"], ["anthropic", ""], ["openai", "{}"], ["openai", '{"choices":[]}'], ["openai", '{"choices":[null]}'], ["openai", '{"choices":{"0":{}}}'], ["openai", "<html>"]]) {
    const r = run(provider, says(body));
    const [name] = await r.fails();
    same(`${provider} ${body}`, [name, r.tries(), r.spent().tokens > 100], ["Unreachable", 1, true]);
  }
  {
    // What an answer inherits isn't what it says.
    Object.prototype.stop_reason = "end_turn";
    Object.prototype.url = `${HERE}/elsewhere`;
    try {
      same("an inherited stop reason", (await run("anthropic", says({ content: [{ type: "text", text: "x" }] })).fails())[0], "Unreachable");
      same("an inherited address", [...llmModels({ fast: { provider: "anthropic", model: "m", key: "KEY" } }).values()][0].url, "https://api.anthropic.com/v1/messages");
    } finally {
      delete Object.prototype.stop_reason;
      delete Object.prototype.url;
    }
  }
  for (const [stop, want] of [
    ["max_tokens", ["CutOff", { maxTokens: 100 }]],
    ["model_context_window_exceeded", ["TooLong", { why: "the prompt and the answer together filled the model's window" }]],
    ["schema_enforcement_failed", ["Mismatch", { path: "", wanted: "an answer that fits the type", found: "one its provider says doesn't" }]],
    ["pause_turn", ["Unreachable", { why: "the answer stopped for a reason this host doesn't know, `pause_turn`" }]],
    [null, ["Unreachable", { why: "the answer doesn't say why it stopped" }]],
  ]) {
    const r = run("anthropic", says(claude({ stop_reason: stop, usage: { input_tokens: 7, output_tokens: 100 } })));
    same(`anthropic ${stop}`, [await r.fails(), r.tries(), r.spent().tokens], [want, 1, 107]);
  }
  const refused = (details) => run("anthropic", says(claude({ content: [], stop_reason: "refusal", stop_details: details, usage: { input_tokens: 412, output_tokens: 0 } })));
  {
    const r = refused({ type: "refusal", category: "cyber", explanation: "It could do harm." });
    same("anthropic refuses", [await r.fails(), r.tries(), r.spent().tokens], [["Refused", { why: "It could do harm." }], 1, 412]);
  }
  same("anthropic refuses, with a category", await refused({ type: "refusal", category: "cyber", explanation: null }).fails(), ["Refused", { why: "cyber" }]);
  same("anthropic refuses, and says nothing", await refused(null).fails(), ["Refused", { why: "the model declined, and didn't say why" }]);
  // Anything JSON can be may stand where the words should.
  const deep = DEEP;
  const deeper = `{"content":[],"stop_reason":"refusal","stop_details":{"category":7,"explanation":${"[".repeat(200_000) + "]".repeat(200_000)}},"usage":{"input_tokens":3,"output_tokens":0}}`;
  same("anthropic refuses, with no words but an array", await run("anthropic", says(deeper)).fails(), ["Refused", { why: "the model declined, and didn't say why" }]);
  same("anthropic refuses, with a category beside it", await refused({ category: "cyber", explanation: { a: 1 } }).fails(), ["Refused", { why: "cyber" }]);
  for (const over of [{ stop_reason: deep }, { usage: { input_tokens: deep, output_tokens: 1 }, stop_reason: null }]) same("anthropic, an array for a word", (await run("anthropic", says(claude(over))).fails())[0], "Unreachable");
  same("an array for an error's words", (await run("anthropic", says({ error: { message: deep, type: deep, details: { error_code: deep } } }, 400)).fails())[0], "Rejected");
  same("openai refuses, with an array", await run("openai", says(chat({ content: "hello", refusal: deep }))).fails(), ["ANSWER", "hello"]);
  same("openai refuses in a part", await run("openai", says(chat({ content: [{ type: "refusal", refusal: "Not that." }] }))).fails(), ["Refused", { why: "Not that." }]);
  same("openai refuses in a part, without words", await run("openai", says(chat({ content: [{ type: "refusal", refusal: deep }] }))).fails(), ["Refused", { why: "the model declined, and didn't say why" }]);
  same("openai refuses", await run("openai", says(chat({ content: null, refusal: "I can't help with that." }))).fails(), ["Refused", { why: "I can't help with that." }]);
  same("openai's filter", await run("openai", says(chat({}, {}, { finish_reason: "content_filter" }))).fails(), ["Refused", { why: "the provider's filter stopped the answer" }]);
  same("openai cut off", await run("openai", says(chat({}, {}, { finish_reason: "length" }))).fails(), ["CutOff", { maxTokens: 100 }]);
  same("openai, another reason", (await run("openai", says(chat({}, {}, { finish_reason: "tool_calls" }))).fails())[0], "Unreachable");

  // Errors that asking again won't mend.
  for (const [what, provider, play, want] of [
    ["too long", "anthropic", wrong("invalid_request_error", "prompt is too long: 1200000 tokens > 1000000 maximum", 400), ["TooLong", { why: "prompt is too long: 1200000 tokens > 1000000 maximum" }]],
    ["too many bytes", "anthropic", wrong("request_too_large", "Request exceeds the maximum size", 413), ["TooLong", { why: "Request exceeds the maximum size" }]],
    ["too long", "openai", wrongAi("context_length_exceeded", "invalid_request_error", "Too many tokens.", 400), ["TooLong", { why: "Too many tokens." }]],
    ["a bad request", "anthropic", wrong("invalid_request_error", "schema: `oneOf` isn't supported", 400), ["Rejected", { status: 400, message: "schema: `oneOf` isn't supported" }]],
    ["a wrong key", "anthropic", wrong("authentication_error", "invalid key", 401, { "retry-after": "1" }), ["Rejected", { status: 401, message: "invalid key" }]],
    ["a wrong key", "openai", wrongAi("invalid_api_key", "invalid_request_error", "Incorrect API key provided", 401), ["Rejected", { status: 401, message: "Incorrect API key provided" }]],
    ["billing", "anthropic", wrong("billing_error", "Pay.", 402), ["Rejected", { status: 402, message: "Pay." }]],
    ["the month's cap", "anthropic", wrong("rate_limit_error", "You have reached your API usage limits", 429, { "retry-after": "1" }, "enforced_spend_limit_reached"), ["Rejected", { status: 429, message: "You have reached your API usage limits" }]],
    ["no credit", "openai", wrongAi("credit_balance_exhausted", "insufficient_quota", "No credit.", 429, { "retry-after": "1" }), ["Rejected", { status: 429, message: "No credit." }]],
    ["no quota, by its type", "openai", wrongAi(null, "insufficient_quota", "No quota.", 429, { "retry-after": "1" }), ["Rejected", { status: 429, message: "No quota." }]],
    ["a spend limit", "openai", wrongAi("project_spend_limit_exceeded", "x", "Limit.", 429, { "retry-after": "1" }), ["Rejected", { status: 429, message: "Limit." }]],
    ["429 with no wait", "anthropic", wrong("rate_limit_error", "Slow down", 429), ["Busy", { retryAfterMs: null }]],
    ["429 with a nonsense wait", "anthropic", wrong("rate_limit_error", "Slow down", 429, { "retry-after": "-5" }), ["Busy", { retryAfterMs: null }]],
    ["429 with too long a wait", "anthropic", wrong("rate_limit_error", "Slow down", 429, { "retry-after": "60" }), ["Busy", { retryAfterMs: 60000 }]],
    ["told not to", "anthropic", wrong("api_error", "Broken", 500, { "x-should-retry": "false" }), ["Rejected", { status: 500, message: "Broken" }]],
    ["a local server's error", "openai", says({ error: "model not found" }, 404), ["Rejected", { status: 404, message: "model not found" }]],
    ["an error page", "openai", says("<h1>Not here</h1>", 404), ["Rejected", { status: 404, message: "it answered 404 and didn't say why" }]],
  ]) {
    const r = run(provider, play);
    const got = await r.fails();
    same(`${provider}, ${what}`, [got, r.tries()], [want, 1]);
    same(`${provider}, ${what}: what it cost`, r.spent(), { calls: 1, tokens: what === "told not to" ? r.spent().tokens : 0 });
  }

  // Asking again.
  const waits = [];
  const noting = { sleep: async (ms) => void waits.push(ms) };
  for (const [what, provider, plays, want] of [
    ["529 and then an answer", "anthropic", [wrong("overloaded_error", "Overloaded", 529), says(claude())], [500]],
    ["503 with its wait in ms", "openai", [wrongAi("server_is_overloaded", "service_unavailable_error", "Busy", 503, { "retry-after-ms": "40", "retry-after": "3" }), says(chat())], [40]],
    ["429 with a wait", "anthropic", [wrong("rate_limit_error", "Slow", 429, { "retry-after": "2" }), says(claude())], [2000]],
    ["429 with a date gone by", "openai", [wrongAi("slow_down", "rate_limit_error", "Slow", 429, { "retry-after": "Thu, 01 Jan 2026 00:00:00 GMT" }), says(chat())], [0]],
    ["500, 502 and then an answer", "anthropic", [wrong("api_error", "x", 500), says("bad gateway", 502), says(claude())], [500, 1000]],
  ]) {
    waits.length = 0;
    const r = run(provider, plays, { hooks: noting });
    same(what, [await r.fails(), waits, r.spent().calls], [["ANSWER", "hello"], want, plays.length]);
  }
  {
    waits.length = 0;
    await run("anthropic", [wrong("rate_limit_error", "Slow", 429, { "retry-after": "2" }), says(claude())], { hooks: { ...noting, random: () => 0.99 } }).ask();
    ok("a spread, never sooner than it was told", waits[0] > 2000 && waits[0] < 2300, waits);
    const r = run("anthropic", wrong("overloaded_error", "Overloaded", 529));
    same("three tries and no more", [await r.fails(), r.tries(), r.spent()], [["Busy", { retryAfterMs: null }], 3, { calls: 3, tokens: 0 }]);
    // It had the question, so it may have answered, and been paid (decision 0114).
    const d = run("anthropic", drops);
    same("dropped after it had the question", [await d.fails(), d.tries(), d.spent().calls, d.spent().tokens > 100], [["Unreachable", { why: "the connection ended before the answer did" }], 1, 1, true]);
    // Nobody at the address, at a name that leads nowhere, and at a port no client asks.
    const gone = createServer();
    await new Promise((ok) => gone.listen(0, "127.0.0.1", ok));
    const port = gone.address().port;
    await new Promise((ok) => gone.close(ok));
    for (const url of [`http://127.0.0.1:${port}`, `http://localhost:${port}`, "https://nowhere.invalid", "http://127.0.0.1:1"]) {
      const none = run("anthropic", says(claude()), { cfg: { url } });
      same(`no connection to ${url.replace(port, "PORT")}`, [await none.fails({ timeoutMs: 20_000 }), none.tries(), none.spent()], [["Unreachable", { why: "no connection could be made" }], 0, { calls: 3, tokens: 0 }]);
    }
    const e = run("anthropic", says("", 504));
    same("a 504 may have run, so it isn't tried again", [(await e.fails())[1].status, e.tries(), e.spent().tokens > 100], [504, 1, true]);
    const two = run("anthropic", wrong("overloaded_error", "Overloaded", 529), { cfg: { calls: 2 } });
    same("each try is a call", [await two.fails(), two.tries(), (await two.fails())[0]], [["Busy", { retryAfterMs: null }], 2, "BudgetExceeded"]);
    // The time limit is over all the tries and waits together: this clock moves as it waits.
    let clock = 0;
    const slow = run("anthropic", wrong("overloaded_error", "x", 529, { "retry-after": "3" }), { hooks: { now: () => clock, sleep: async (ms) => void (clock += ms) } });
    same("one time limit for all of it", [await slow.fails(), slow.tries()], [["Busy", { retryAfterMs: 3000 }], 2]);
  }
  {
    // An answer that breaks off isn't asked for again: a model wrote it, and was paid.
    const r = run("anthropic", (req, res) => {
      res.writeHead(200, { "content-type": "application/json", "content-length": "500" });
      res.write('{"content":[');
      setTimeout(() => req.socket.destroy(), 30);
    });
    same("an answer that breaks off", [await r.fails(), r.tries(), r.spent().tokens > 100], [["Unreachable", { why: "the connection ended before the answer did" }], 1, true]);
    const slow = run("anthropic", () => {});
    const began = performance.now();
    same("a slow one", [await slow.fails({ timeoutMs: 200 }), slow.tries()], [["TimedOut", { afterMs: 200 }], 1]);
    ok("the slow one took its limit", performance.now() - began < 1500);
    const drip = run("anthropic", (req, res) => {
      res.writeHead(200, { "content-type": "application/json" });
      const t = setInterval(() => res.write(" "), 20);
      res.on("close", () => clearInterval(t));
    });
    same("one that drips", await drip.fails({ timeoutMs: 200 }), ["TimedOut", { afterMs: 200 }]);
    const huge = run("anthropic", (req, res) => {
      res.writeHead(200, { "content-type": "application/json" });
      const piece = " ".repeat(1 << 20);
      let left = 40;
      const more = () => {
        while (left-- > 0) if (!res.write(piece)) return res.once("drain", more);
        res.end(JSON.stringify(claude()));
      };
      more();
    });
    same("a huge one", (await huge.fails())[1].why, "the answer was larger than this host reads");
  }

  // Limits.
  for (const [what, usage, kept] of [
    ["missing", undefined, true],
    ["null", null, true],
    ["negative", { input_tokens: -5, output_tokens: 5 }, true],
    ["a negative part", { input_tokens: 10, output_tokens: 5, cache_read_input_tokens: -14 }, true],
    ["a fraction", { input_tokens: 0.5, output_tokens: 5 }, true],
    ["text", { input_tokens: "10", output_tokens: "5" }, true],
    ["huge", { input_tokens: 1e300, output_tokens: 5 }, true],
    ["past any window", { input_tokens: 9e15, output_tokens: 5 }, true],
    ["nothing at all", { input_tokens: 0, output_tokens: 0 }, true],
    ["an answer to nothing", { input_tokens: 0, output_tokens: 5 }, true],
    ["text that cost nothing", { input_tokens: 10, output_tokens: 0 }, true],
    ["cached", { input_tokens: 10, output_tokens: 5, cache_read_input_tokens: 1000, cache_creation_input_tokens: 20 }, 1035],
    ["more than was set aside", { input_tokens: 5000, output_tokens: 5 }, 5005],
  ]) {
    const r = run("anthropic", says(claude({ usage })));
    await r.ask();
    // 100 for the answer, 9 bytes of prompt, 64 for the rest.
    same(`usage: ${what}`, r.spent().tokens, kept === true ? 173 : kept);
  }
  {
    const r = run("openai", says(chat({}, { usage: { prompt_tokens: -1, completion_tokens: 5 } })));
    await r.ask();
    same("openai's usage: negative", r.spent().tokens, 173);
    const bytes = run("anthropic", says(claude({ usage: null })));
    await bytes.ask({ prompt: "日本", system: "é", schema });
    same("the prompt by its bytes, and the schema", bytes.spent().tokens, 100 + 6 + 2 + 64 + 2 * JSON.stringify(schema).length + 512);
  }
  {
    let at = 0;
    let most = 0;
    const slowly = (req, res) => {
      most = Math.max(most, ++at);
      setTimeout(() => (at--, says(claude())(req, res)), 50);
    };
    const calls = run("anthropic", slowly, { cfg: { calls: 10 } });
    const got = await Promise.all(Array.from({ length: 20 }, () => calls.fails()));
    same("twenty at once, ten calls", [got.filter(([n]) => n === "ANSWER").length, got.filter(([n]) => n === "BudgetExceeded").length, calls.tries(), most > 1], [10, 10, 10, true]);
    same("what `BudgetExceeded` says", got.find(([n]) => n === "BudgetExceeded")?.[1], { budget: "`fast` may be asked 10 times, and has been" });
    const tokens = run("anthropic", slowly, { cfg: { tokens: 1730 } });
    const some = await Promise.all(Array.from({ length: 20 }, () => tokens.fails()));
    same("twenty at once, tokens for ten", [some.filter(([n]) => n === "ANSWER").length, tokens.tries()], [10, 10]);
    same("and then what they cost is what counts", [(await tokens.fails())[0], tokens.spent().tokens], ["ANSWER", 165]);
    const none = run("anthropic", says(claude()), { cfg: { tokens: 172 } });
    same("one token short", [await none.fails(), none.tries(), none.spent()], [["BudgetExceeded", { budget: "`fast` has 172 of its 172 tokens left, and this could take 173" }], 0, { calls: 0, tokens: 0 }]);
    const usual = llmModels({ fast: { provider: "anthropic", model: "m", key: "KEY" } }).get("fast");
    same("the usual limits", [usual.calls, usual.tokens], [50, 200000]);
    // A run's limit and a request's, both held, and nothing counted where either says no.
    const llm = { fast: { provider: "anthropic", model: "m", key: "KEY", calls: 3 } };
    const whole = llmLimits(llm);
    const one = () => run("anthropic", says(claude()), { hooks: { limits: [llmLimits({ fast: { ...llm.fast, calls: 2 } }), whole] } });
    const first = one();
    const second = one();
    const names = [];
    for (const r of [first, first, first, second, second]) names.push((await r.fails())[0]);
    same("two limits at once", [names, spentOf(whole, "fast").calls, second.spent().calls], [["ANSWER", "ANSWER", "BudgetExceeded", "ANSWER", "BudgetExceeded"], 3, 1]);
  }

  // A budget by the day (decision 0140), on a clock of the test's own.
  {
    const DAY = 86_400_000;
    const fast = { provider: "anthropic", model: "m", key: "KEY", calls: 2, tokens: 1000, every: "day" };
    let at = 20_000 * DAY + DAY / 2;
    const on = (llm) => llmLimits(llm, () => at);
    const both = on({ fast, slow: { ...fast, every: undefined } });
    const spend = (l, name, tokens = 10) => l.short(name, tokens) ?? l.take(name, tokens);
    for (const name of ["fast", "fast", "slow", "slow"]) spend(both, name);
    const over = "`fast` may be asked 2 times a day, and has been: its day ends at midnight, UTC";
    same("a day's calls", [both.short("fast", 0), both.short("slow", 0)], [over, "`slow` may be asked 2 times, and has been"]);
    at += DAY / 2 - 1;
    same("a moment before midnight", both.short("fast", 0), over);
    at += 1;
    same("at midnight, and only where it says so", [both.short("fast", 0), both.short("slow", 0)], [null, "`slow` may be asked 2 times, and has been"]);
    same("the whole budget again", [spentOf(both, "fast"), spentOf(both, "slow")], [{ calls: 0, tokens: 0 }, { calls: 2, tokens: 20 }]);
    spend(both, "fast");
    at += 7 * DAY;
    spend(both, "fast");
    same("days that nobody asked in don't add up", [spentOf(both, "fast"), spend(both, "fast") && both.short("fast", 0)], [{ calls: 1, tokens: 10 }, over]);
    at -= DAY;
    same("a clock put back gives nothing", both.short("fast", 0), over);
    at += DAY;
    same("nor does putting it right", both.short("fast", 0), over);
    // Asked before midnight and answered after: the day it was asked on pays.
    const late = on({ fast });
    const settle = late.take("fast", 400);
    at += DAY;
    late.take("fast", 400)(900);
    settle(900);
    same("what the last day still owed", spentOf(late, "fast"), { calls: 1, tokens: 900 });
    same("a day's tokens", [late.short("fast", 200), late.short("fast", 1001)], [
      "`fast` has 100 of its 1000 tokens a day left, and this could take 200: its day ends at midnight, UTC",
      "`fast` has 100 of its 1000 tokens a day left, and this could take 1001",
    ]);
    // A test, and an eval that has said what it costs at most, are one run whatever the hour.
    const run1 = llmLimits({ fast }, null);
    for (let i = 0; i < 2; i++) run1.take("fast", 10);
    same("a run with no clock", run1.short("fast", 0), "`fast` may be asked 2 times, and has been");
    const real = Date.now;
    try {
      Date.now = () => at;
      const own = llmLimits({ fast });
      same("today, by the host's clock", [spend(own, "fast"), spend(own, "fast"), own.short("fast", 0)].at(-1), over);
      Date.now = () => at + DAY;
      same("which the program can't replace", own.short("fast", 0), over);
    } finally {
      Date.now = real;
    }
    const wrong = (every) => {
      try {
        llmModels({ fast: { ...fast, every } });
        return null;
      } catch (e) {
        return e.message;
      }
    };
    same("only a day", ["hour", "Day", "", 1, null, ["day"]].map(wrong), Array(6).fill('the model `fast` has an `every` that isn\'t `"day"`'));
    // And asked for real: refused, then answered once the day is over, by the same server.
    let now = at;
    const r = run("anthropic", says(claude()), { hooks: { limits: [llmLimits({ fast: { ...fast, calls: 1 } }, () => now)] } });
    const names = [(await r.fails())[0], (await r.fails())[0]];
    now += DAY;
    same("a server that spent its day's budget answers the next", [...names, (await r.fails())[0], r.tries()], ["ANSWER", "BudgetExceeded", "ANSWER", 2]);
  }

  // The key.
  for (const [provider, good] of both) {
    const secret = "it sent sk_demo_not+a/real==key.";
    const text = provider === "anthropic" ? claude({ content: [{ type: "text", text: secret }] }) : chat({ content: secret });
    same(`${provider} repeats the key`, await run(provider, says(text)).ask(), "it sent ***.");
    // The same with nothing cleared on the way, spelled so that only reading it shows it.
    const spelled = JSON.stringify(text).replace("sk_demo", "\\u0073k_demo");
    same(`${provider} repeats the key, spelled out`, await run(provider, says(good()), { hooks: { send: async () => ({ status: 200, headers: [], text: spelled }) } }).ask(), "it sent ***.");
    // Written over two parts of the answer, and in the JSON the program reads out of it: each
    // half came by as no key, and joined and read they are one.
    if (provider === "anthropic") {
      const halves = claude({ content: [{ type: "text", text: '{"mood":"\\u0073k_demo_not+a' }, { type: "text", text: '/real==key"}' }] });
      same("a key over two parts, spelled out", await run(provider, says(halves)).ask({ schema }), '{"mood":"***"}');
      const inBase64 = Buffer.from(KEY).toString("base64");
      const coded = claude({ content: [{ type: "text", text: inBase64.slice(0, 9) }, { type: "text", text: inBase64.slice(9) }] });
      same("a key over two parts, in base64", await run(provider, says(coded)).ask(), "***");
    }
    const parts = JSON.stringify({ error: { type: "x", message: `bad key sk_demo_not\u0007+a/real==key${"!".repeat(400)}` } });
    const [name, carries] = await run(provider, says(good()), { hooks: { send: async () => ({ status: 401, headers: [], text: parts }) } }).fails();
    ok(`${provider}, an error that repeats the key`, name === "Rejected" && carries.message.startsWith("bad key ***!!") && carries.message.length === 300 && carries.message.endsWith("…"), carries);
    // Half a key at the cut is half a key told.
    const cut = JSON.stringify({ error: { type: "x", message: `${"!".repeat(288)}${KEY}` } });
    const half = await run(provider, says(good()), { hooks: { send: async () => ({ status: 400, headers: [], text: cut }) } }).fails();
    ok(`${provider}, a key at the cut`, !half[1].message.includes("sk_"), half);
    const thrown = await run(provider, says(good()), { hooks: { send: async () => { throw new Error(`Headers.append: "Bearer ${KEY}" is an invalid header value`); } } }).fails();
    same(`${provider}, an engine that quotes the key`, thrown, ["Unreachable", { why: "the connection ended before the answer did" }]);
  }
  {
    // Every key the run holds is taken out, in the loader's other spellings too.
    const r = run("anthropic", says(claude({ content: [{ type: "text", text: `${Buffer.from(`x:${KEY}`).toString("base64")} and ${OTHER}` }] })), { secrets: new Map([["OTHER", { hosts: ["api.example.com"], header: "authorization", value: OTHER }]]) });
    const got = await r.ask();
    ok("the loader's own clearing", !got.includes(OTHER) && !Buffer.from(got, "base64").toString("latin1").includes("not+a"), got);
    same("control characters in an error", await run("anthropic", wrong("x", "a\u001b[31mb\r\nc\u202ed", 400)).fails(), ["Rejected", { status: 400, message: "a[31mb cd" }]);
    // A word that was given as a key isn't taken out of answers.
    same("a short key", await run("openai", says(chat({ content: "ollama is a server" })), { settings: { KEY: "ollama" } }).ask(), "ollama is a server");

    elsewhere = 0;
    for (const status of [301, 302, 303, 307, 308]) for (const to of [`${HERE}/elsewhere`, `http://localhost:${server.address().port}/elsewhere`]) {
      const m = run("anthropic", (req, res) => (res.writeHead(status, { location: to }), res.end()));
      same(`a ${status} to ${to}`, [(await m.fails())[0], m.tries(), elsewhere], ["Unreachable", 1, 0]);
    }
    const named = (hosts) => new Map([["KEY", { hosts, header: "authorization", value: KEY }]]);
    const kept = run("anthropic", says(claude()), { secrets: named(["api.example.com"]) });
    const got2 = await kept.fails();
    same("a key named for another host stays there", [got2[0], got2[1].status, kept.tries(), kept.spent().calls], ["Rejected", 0, 0, 0]);
    const lets = run("anthropic", says(claude()), { secrets: named([new URL(HERE).host]) });
    same("a key named for this one goes", await lets.ask(), "hello");
    const missing = run("anthropic", says(claude()), { settings: {} });
    same("no such key", [(await missing.fails())[1], missing.tries()], [{ status: 0, message: `this run has no key \`KEY\` that may go to \`${new URL(HERE).host}\`` }, 0]);
    const odd = await run("anthropic", says(claude()), { settings: { KEY: "sk_demo_a\r\nx-evil: 1" } }).fails();
    same("a key no header can hold", odd, ["Rejected", { status: 0, message: "the key `KEY` holds a character no header can" }]);
  }

  // Who may ask, and what.
  {
    const no = run("anthropic", says(claude()), { hooks: { granted: () => false } });
    same("not granted", [await no.fails(), no.tries()], [["Rejected", { status: 0, message: "this run isn't granted `Llm(fast)`" }], 0]);
    const other = run("anthropic", says(claude()), { hooks: { granted: () => true } });
    for (const model of ["slow", "__proto__", "constructor", ""]) same(`no model \`${model}\``, (await other.fails({ model }))[1]?.status, 0);
    for (const over of [{ maxTokens: 0 }, { maxTokens: -5 }, { maxTokens: 1.5 }, { maxTokens: "9" }, { maxTokens: null }, { prompt: 7 }, { prompt: null }, { system: 7 }, { schema: "x" }, { schema: [] }, { timeoutMs: 0 }, { timeoutMs: null }]) {
      same(`a request with ${JSON.stringify(over)}`, [await other.fails(over), other.tries()], [["Rejected", { status: 0, message: "that isn't a request for a model" }], 0]);
    }
    same("not JSON", await other.raw("{").catch((e) => e.name), "Rejected");
    // A timer asked to wait that long goes off at once: the answer takes long enough to be late.
    const unhurried = run("anthropic", (req, res) => setTimeout(() => says(claude())(req, res), 50));
    same("a wait no timer can hold", await unhurried.fails({ timeoutMs: 1e12 }), ["ANSWER", "hello"]);
    const settled = other.tries();
    for (const [what, name, value] of [["a page", "document", {}], ["a page's worker", "WorkerGlobalScope", class {}]]) {
      globalThis[name] = value;
      globalThis.location = { protocol: "https:" };
      const got = await other.fails();
      delete globalThis[name];
      delete globalThis.location;
      same(what, [got[1].status, other.tries()], [0, settled]);
    }
  }
  const mistaken = (over) => {
    try {
      llmModels({ fast: { provider: "anthropic", model: "m", key: "KEY", ...over } });
      return "taken";
    } catch (e) {
      return e.message;
    }
  };
  for (const url of ["http://api.example.com", "http://10.0.0.1", "http://localhost.example.com", "http://127.0.0.1.example.com", "http://models.localhost", "http://localhost.:80", "http://127.0.0.2", "ftp://localhost", "https://me:pw@example.com", "https://example.com/?key=x", "https://example.com/#x", "nonsense"]) ok(`refused address ${url}`, mistaken({ url }).startsWith("the model `fast` has a `url`"), mistaken({ url }));
  for (const url of ["https://api.example.com", "http://localhost:11434/v1/", "http://127.0.0.1:8000", "http://[::1]:8000", "http://2130706433:8000"]) same(`address ${url}`, mistaken({ url }), "taken");
  for (const over of [{ provider: "other" }, { provider: "toString" }, { provider: "__proto__" }, { model: "" }, { key: undefined }, { key: 7 }, { calls: -1 }, { calls: "9" }, { tokens: NaN }, { tokens: Infinity }]) ok(`refused ${JSON.stringify(over)}`, mistaken(over) !== "taken");

  // Node's `fetch` gives up after five minutes without a word, however long was asked for: the
  // agent that connects is made without its limits, which is where they are set.
  {
    const at = Symbol.for(`undici.globalDispatcher.${parseInt(process.versions.undici, 10) >= 8 ? 2 : 1}`);
    const shared = globalThis[at];
    const made = [];
    globalThis[at] = new (class Agent extends shared.constructor {
      constructor(options) {
        super(options);
        if (options !== undefined) made.push([options.headersTimeout, options.bodyTimeout]);
      }
    })();
    const got = await run("anthropic", says(claude())).fails();
    globalThis[at] = shared;
    same("no limit but the one asked for", [got, made], [["ANSWER", "hello"], [[0, 0]]]);
  }

  // Cancelling.
  {
    const open = run("anthropic", () => {});
    const stop = new AbortController();
    const waiting = open.fails({}, stop.signal);
    while (open.tries() === 0) await new Promise((r) => setTimeout(r, 5));
    stop.abort();
    const began = performance.now();
    same("cancelled", (await waiting)[1].why, "the call was cancelled");
    for (let i = 0; i < 100 && !closed.has(open.model); i++) await new Promise((r) => setTimeout(r, 5));
    ok("the connection closed", closed.get(open.model) === true && performance.now() - began < 600);
    ok("and what was set aside stays spent", open.spent().tokens === 173, open.spent());
    same("once, not again", open.tries(), 1);
    const before = run("anthropic", says(claude()));
    same("cancelled before it began", [(await before.fails({}, AbortSignal.abort()))[0], before.tries(), before.spent().calls], ["Unreachable", 0, 0]);
    // While it waits to ask again, with the real wait.
    const again = run("anthropic", wrong("rate_limit_error", "x", 429, { "retry-after": "4" }), { hooks: { sleep: undefined } });
    const halt = new AbortController();
    const start = performance.now();
    const paused = again.fails({}, halt.signal);
    setTimeout(() => halt.abort(), 150);
    same("cancelled in a wait", [(await paused)[1].why, again.tries()], ["the call was cancelled", 1]);
    ok("at once", performance.now() - start < 1500);
  }
  // Its line in the trace (decision 0133), worked out by hand: dollars for a million, 2 going
  // in, 10 coming out, 0.5 where it was read again.
  {
    const price = { in: 2, out: 10, cacheRead: 0.5 };
    const line = async (provider, plays, cfg = { price }, over) => {
      const said = [];
      const call = (what, _, job) => job(1).finally(() => said.push({ ...what }));
      await run(provider, plays, { cfg, hooks: { call } }).fails(over);
      ok("one line", said.length === 1, said);
      const { llm, model, ms, ended, ...rest } = said[0];
      ok("its name", llm === "fast" && model.startsWith("scene-") && ms === 0, said);
      return rest;
    };
    const used = (usage) => says(chat({}, { usage }));
    same("a cost", await line("anthropic", says(claude())), { tries: 1, in: 10, out: 5, cost: 0.00007 });
    same("a cost, openai", await line("openai", says(chat())), { tries: 1, in: 10, out: 5, cost: 0.00007 });
    same("no price", await line("openai", says(chat()), {}), { tries: 1, in: 10, out: 5 });
    same("read again", await line("anthropic", says(claude({ usage: { input_tokens: 10, output_tokens: 5, cache_read_input_tokens: 1000 } }))), { tries: 1, cacheRead: 1000, in: 10, out: 5, cost: 0.00057 });
    // The whole prompt is counted once, whichever part of it was read again.
    const parts = (cached, more) => ({ prompt_tokens: 1010, completion_tokens: 5, prompt_tokens_details: { cached_tokens: cached }, ...more });
    same("read again, openai", await line("openai", used(parts(1000, { total_tokens: 1015 }))), { tries: 1, cacheRead: 1000, in: 10, out: 5, cost: 0.00057 });
    same("a total that isn't said", await line("openai", used(parts(1000))), { tries: 1, cacheRead: 1000, in: 10, out: 5, cost: 0.00057 });
    same("more read again than was sent", await line("openai", used(parts(2000))), { tries: 1, in: 1010, out: 5, cost: null });
    same("a total with something else in it", await line("openai", used(parts(1000, { total_tokens: 1500 }))), { tries: 1, cacheRead: 1000, in: 10, out: 5, cost: null });
    same("more thought than was given", await line("openai", used({ prompt_tokens: 10, completion_tokens: 5, completion_tokens_details: { reasoning_tokens: 300 } })), { tries: 1, in: 10, out: 5, cost: null });
    same("and as much as may be", await line("openai", used({ prompt_tokens: 10, completion_tokens: 5, completion_tokens_details: { reasoning_tokens: 5 } })), { tries: 1, in: 10, out: 5, cost: 0.00007 });
    same("written, for which there is no price", await line("anthropic", says(claude({ usage: { input_tokens: 10, output_tokens: 5, cache_creation_input_tokens: 1 } }))), { tries: 1, cacheWrite: 1, in: 10, out: 5, cost: null });
    same("nothing said of what it used", await line("openai", used(undefined)), { tries: 1, cost: null });
    same("a connection that broke", await line("anthropic", drops), { tries: 1, cost: null });
    same("turned away, then answered", await line("anthropic", [wrong("overloaded_error", "x", 529, { "retry-after": "0" }), says(claude())]), { tries: 2, in: 10, out: 5, cost: 0.00007 });
    same("broke there, then answered", await line("anthropic", [wrong("api_error", "x", 500, { "retry-after": "0" }), says(claude())]), { tries: 2, in: 10, out: 5, cost: null });
    same("turned away for good", await line("anthropic", wrong("authentication_error", "x", 401)), { tries: 1, cost: 0 });
    same("never asked", await line("anthropic", says(claude()), { price, tokens: 5 }), { tries: 0, cost: 0 });
  }
  await parts();
  return bad;
}

// --- What each case is for ----------------------------------------------------------

// Each defence, and the file without it: what is there, and what stands in its place. One
// whose text has changed is reported, so the list is kept up with the file.
const DEFENCES = [
  ["the limit on calls", "if (now.calls >= limit.calls)", "if (false)"],
  ["the limit on tokens", "if (tokens > limit.tokens - now.tokens)", "if (false)"],
  ["a cost where a try may have been paid for", "          else unsaid = true;\n          if (signal", "          if (signal"],
  ["a cost where a server broke", "          else unsaid = true;\n        }", "        }"],
  ["a cost where nobody said what was used", "unsaid ||= used === null ||", "unsaid ||="],
  ["a cost where the parts are more than the whole", "usage.unsure = !fits ||", "usage.unsure ="],
  ["a cost where the whole is more than its parts", " || (total ?? all + gave) !== all + gave", ""],
  ["the parts of a prompt priced apart", "(fits ? parted : [0, 0, all])", "[0, 0, all]"],
  ["tokens set aside before sending", "now.tokens += tokens;\n", ""],
  ["calls counted before sending", "now.calls++;\n", "setTimeout(() => now.calls++, 20);\n"],
  ["a budget begins again each day", " || day > now.day)", ")"],
  ["only a later day gives one back", "day > now.day)", "day !== now.day)"],
  ["only where `every` says so", "models.get(name)?.every === \"day\"", "true"],
  ["what was asked yesterday isn't today's", "(now = { __proto__: null, calls: 0, tokens: 0, day })", "(now = Object.assign(now ?? {}, { calls: 0, tokens: 0, day }))"],
  ["a test and an eval have no day", "clock !== null && ", ""],
  ["the clock is taken when the run begins", "clock = Date.now) =>", "clock = () => Date.now()) =>"],
  ["one that no day has enough for isn't told to wait", '${tokens > limit.tokens ? "" : ends}', "${ends}"],
  ["`every` is a day and nothing else", 'if (every !== undefined && every !== "day") throw', "if (false) throw"],
  ["both limits asked before either is taken from", "for (const l of limits) {", "for (const l of limits.slice(0, 1)) {"],
  ["what is set aside replaced by the report", "if (used !== null) taken.settle(llmSum(used));", "if (used !== null);"],
  ["a bad report refused", "if (!counts.every((n) => Number.isSafeInteger(n) && n >= 0)) return null;", ""],
  ["a report past any window refused", " || total > LLM_MOST ? null", " ? null"],
  ["a report of nothing refused", "total === output || ", ""],
  ["free text refused", "(text !== \"\" && output === 0) || ", ""],
  ["the cached part of the input", 'llmGet(answer, "usage", "cache_read_input_tokens") ?? 0', "0"],
  ["the prompt counted by its bytes", "new TextEncoder().encode(text).length", "text.length"],
  ["a 5xx counted as spent", "if (outcome.free) taken.settle(0);", "taken.settle(0);\n        if (outcome.free);"],
  ["redirects not followed", "timeoutMs, maxBytes, 0, signal", "timeoutMs, maxBytes, 5, signal"],
  ["the answer's size", "maxBytes: LLM_ANSWER", "maxBytes: 1e9"],
  ["the time limit", "timeoutMs: left", "timeoutMs: 9000"],
  ["one time limit for every try", "const left = Math.ceil(ends - now());", "const left = asked.timeoutMs;", "if (wait >= ends - now()) throw fail(last);", ""],
  ["a longest wait", "Math.min(timeoutMs, LLM_LONGEST)", "timeoutMs"],
  ["billing told from a rate limit", "LLM_BILLING.test(c)", "false"],
  ["a 429 without a wait left alone", " && !(status === 429 && waitMs === null)", ""],
  ["x-should-retry", ' && llmHeader(headers, "x-should-retry") !== "false"', ""],
  ["two retries at most", "tries >= LLM_RETRIES", "tries >= 9"],
  ["only some statuses tried again", "LLM_AGAIN.has(status)", "true"],
  ["the wait it was told", "outcome.waitMs ?? 500", "500"],
  ["a question it may have had not asked again", "again: unsent", "again: true"],
  ["what was never sent given back", "if (e instanceof Error && e.unsent === true) taken.settle(0);", "if (e instanceof Error && e.unsent === true);"],
  ["words that are words", 'typeof value === "string" ? value : undefined', "value ?? undefined"],
  ["a refusal in a part of the content", 'text === "" && parts.length > 0', "false"],
  ["the key cleared from an answer", "gives: ({ text }, clear) => clear(text),", "gives: ({ text }) => text,"],
  ["a key cleared in every spelling once an answer is read", "hideText(text, held())", '[...secrets.keys()].reduce((t, name) => t.replaceAll(secretText(policy, name) ?? "\\0", "***"), text)'],
  ["the key cleared from an error", "const plain = clear(text.replace(", "const plain = ((t) => t)(text.replace("],
  ["the key cleared before the cut", "const plain = clear(text.replace(", "const plain = clear(text.slice(0, 295).replace("],
  ["control characters taken out", '? " " : ""', "? c : c"],
  ["an error's length", "plain.length <= 300", "true"],
  ["an engine's words kept here", 'unsent ? "no connection could be made" : "the connection ended before the answer did"', "e.message"],
  ["the loader's clearing", "    secrets,\n    settings: given.settings,", "    secrets: new Map(),\n    settings: given.settings,", "keysFor(policy, new URL(url)).includes(name) ? secretText(policy, name)", "keysFor({ secrets }, new URL(url)).includes(name) ? secretText({ secrets, settings: given.settings }, name)"],
  ["a key kept to its hosts", "keysFor(policy, new URL(url)).includes(name) ?", "true ?"],
  ["a key no header can hold", "/[^\\x21-\\x7e]/.test(key)", "false"],
  ["the grant", "if (!hooks.granted(`Llm(${name})`))", "if (false)"],
  ["no key in a page", "if (llmInPage())", "if (false)"],
  ["no key in a page's worker", 'typeof document !== "undefined" ||\n  (', 'typeof document !== "undefined" ||\n  (false && '],
  ["only what an answer has itself", '|| !llmOwn(from, key)', ""],
  ["https", 'if (at.protocol !== "https:" && !(at.protocol === "http:" && local))', "if (false)"],
  ["http for this machine only", "|\\[::1\\])$/", "|\\[::1\\])/"],
  ["http for a name that is always this machine", "/^(?:localhost", "/^(?:(?:.+\\.)?localhost"],
  ["no key in an address", 'if (at.username !== "" || at.password !== "" || at.search !== "" || at.hash !== "")', "if (false)"],
  ["thinking left out", 'llmGet(block, "type") === "text"', "true"],
  ["an unknown reason to stop", 'if (stop === "end_turn") return', 'if (stop !== "refusal" && stop !== "max_tokens") return'],
  ["`store: false`", "      store: false,\n", ""],
  ["the call cancelled at the provider", "[], body, undefined, \"\", timeoutMs, maxBytes, 0, signal ?? new AbortController().signal", "[], body, undefined, \"\", timeoutMs, maxBytes, 0, new AbortController().signal"],
  ["a wait ended by cancelling", 'else signal?.addEventListener("abort", done, { once: true });', ""],
  ["only a turn that ended to call something calls", 'llmGet(answer, "stop_reason") !== "tool_use" || ', ""],
  ["a key over two parts of a turn that is kept", "[p.text, plain] = [plain, \"***\"]", "plain = \"\""],
  ["only such a turn, openai", 'if (!(stop === "tool_calls" || (stop === "stop" && Array.isArray(calls) && calls.length > 0 && !llmGet(message, "refusal")))) return null;', "if (!Array.isArray(calls)) return null;"],
  ["no call beside a refusal, openai", ' && !llmGet(message, "refusal")', ""],
  ["every call one that can be answered", "calls.every(({ id, name }) =>", "calls.some(({ id, name }) =>"],
  ["a call there to be made", "calls.length > 0 && calls.every", "calls.every"],
  ["every digit of a number", "? JSON.rawJSON(at.source) : value", "? value : value"],
  ["what is hidden in a call shown", "input: llmSeen(input) }", "input }"],
  ["a blank character in a call shown", "\\p{C}\\p{Z}\\u2800\\u{1D159}", "\\p{C}"],
  ["a joiner out of its place shown", "[\\u200c\\u200d](?=[\\u0620-\\u0dff\\u1000-\\u109f\\u1780-\\u17ff])", "[\\u200c\\u200d]"],
  ["what a helper reads known before the next question", "any ||= t.seen || t.brought;", "any ||= t.seen;"],
  ["what a helper reads known to who asked it", "t !== undefined; t = t.above) t.brought = true;", "t !== undefined; t = undefined) t.brought = true;"],
  ["what was read before known to a helper", "t !== undefined; t = t.above) any ||=", "t !== undefined; t = undefined) any ||="],
  ["what came before counted", " + llmBytes(JSON.stringify(asked.steps))", ""],
  ["a conversation kept to its kind of provider", "asked.steps.some(({ user, raw }) => user == null && !(", "asked.steps.some(({ user, raw }) => false && !("],
  ["the tools counted", "1024 + 2 * llmBytes(JSON.stringify(asked.tools))", "1024"],
  ["no list of tools where there are none", "...(tools.length === 0 ? {} : { tools: tools.map(({ name, about, schema }) => ({ name, ", "...({ tools: tools.map(({ name, about, schema }) => ({ name, "],
  ["nothing sent once cancelled", "if (signal?.aborted) throw cancelled();\n        const left", "const left"],
];
// Of answers read as they are written, which have cases of their own.
const OF_PARTS = [
  ["a key over two parts of an answer kept back", "const to = ends.at(-1 - most) ?? 0;", "const to = held.length;"],
  ["what was kept back given at the end", "out?.();\n    if (!said)", "if (!said)"],
  ["what was kept back not given when it broke off", "const got = await by[how](request, signal);", "const got = await by[how](request, signal).catch((e) => (out?.(), Promise.reject(e)));"],
  ["a word that no key goes on after let out", "ends.push(held.length + from);", ""],
  ["half a character kept for the other", "\\x7f-\\ud7ff\\udc00-\\uffff]/g", "\\x7f-\\uffff]/g"],
  ["a character that is nothing no end", "const LLM_ENDS = /[\\x01-", "const LLM_ENDS = /[\\x00-"],
  ["a line that a key goes on after kept back", "if (goesOn(line.slice(-512)) ?? line.length > 512) {", "if (false) {"],
  ["a line that no key goes on after let out", "if (goesOn(line.slice(-512)) ?? line.length > 512) {", "if (true) {"],
  ["a key with spaces of its own kept back", "return most === 0 ? 0 : 2 ** Math.ceil(Math.log2(most));", "return 0;"],
  ["a key with spaces not cut where it is whole", "if (most > 0 && now + clear(rest) !== clear(held)) return;", ""],
  ["the key cleared from a part", "[clear(held.slice(0, to)), held.slice(to)]", "[held.slice(0, to), held.slice(to)]"],
  ["an error in the middle told", 'if (llmGet(e, "type") === "error" || llmGet(e, "error") != null) {', "if (false) {"],
  ["the key cleared from what the parts come to", "text: clear(JSON.stringify(speaks.whole(all)))", "text: JSON.stringify(speaks.whole(all))"],
  ["too busy at first asked again", "if (!began) instead = broke;", ""],
  ["too busy in the middle not asked again", "if (!began) instead = broke;", "instead = broke;"],
  ["a ping no part of an answer", 'began ||= llmGet(e, "type") !== "ping";', "began = true;"],
  ["a count that is said to be nothing as it was", "(v ?? all[k]);\n  return all;", "v;\n  return all;"],
  ["a count that only goes up", "Math.max(v, all[k])", "v"],
  ["words of no block no answer", 'if (block === undefined) throw llmUnread("a part of the answer belongs to nothing in it");', 'if (block === undefined) return "";'],
  ["two calls of one number two calls", "(index == null || had)) {", "index == null) {"],
  ["a call without a number the next", "(index == null || had)) {", "had) {"],
  ["the rest of a call the rest of it, whatever its id", "fn?.name || !had", "true"],
  ["the first id kept", "else call.id = had;", ""],
  ["a call by its id", "if (same >= 0) at = same;\n          else if", "if"],
  ["what no wait mends asked once", 'status === 503 || status === 529 ? [] : [["x-should-retry", "false"]]', "[]"],
  ["an error known by what it says it is", "known ?? 500", "500"],
  ["an error known by its number", "Number.isInteger(code) && code >= 400 && code < 600", "false"],
  ["what one with no end used isn't known", "usage: stop ? usage : null", "usage"],
  ["the rest of a call by the number it was given", "all.calls.set(index, at);", ""],
  ["an answer nobody can read an answer all the same", '"Refused" && !e.sent) e.unsent = true;\n        throw e;\n      }\n      const { response', '"Refused") e.unsent = true;\n        throw e;\n      }\n      const { response'],
  ["one under way counted", "to.open.add(line);", ""],
  ["the place of a question nobody was asked not kept", "places.delete(n);\n    },\n  };", "},\n  };"],
  ["what nobody will read not kept", "ctx.left = () => places.delete(n);", "ctx.left = () => {};"],
  ["too busy in the middle told from broken", '[/overloaded/, 529]', '[/overloaded/, 500]'],
  ["what came known as events", 'if (e === undefined) throw llmUnread("the answer isn\'t in the form a model\'s is");\n    if', "if (e === undefined) return;\n    if"],
  ["what an answer that stopped used isn't known", "...(stop === null ? { usage: null } : {})", "...{}"],
  ["parts in their order", "if (i !== all.blocks.length) throw", "if (false) throw"],
  ["a call that stops in the middle no call", 'if (input === undefined && stop === "tool_use") throw', "if (false) throw"],
  ["every digit of a call's input", '(typeof llmExact === "function" ? llmExact : llmParse)(inputs[i])', "llmParse(inputs[i])"],
  ["a signature kept", 'if (what === "signature_delta") block.signature = more("signature");', ""],
  ["what it used asked for", ',"stream_options":{"include_usage":true}', ""],
  ["a name said twice one name", "if (LLM_NAMES.includes(k)) into[k] = v || had;\n    else if", "if"],
  ["a call that belongs to none refused", "if (!(Number.isSafeInteger(at) && at >= 0 && at <= next)) throw", "if (false) throw"],
  ["redirects not followed, in parts", 'undefined, "", timeoutMs, 0, signal ?? new AbortController().signal, ctx);\n      } catch (e) {\n        if (e instanceof Error && e.name === "Refused" && !e.sent) e.unsent', 'undefined, "", timeoutMs, 5, signal ?? new AbortController().signal, ctx);\n      } catch (e) {\n        if (e instanceof Error && e.name === "Refused" && !e.sent) e.unsent'],
  ["the size of all the parts", "if (size > maxBytes * 8) throw", "if (false) throw"],
  ["a carriage return that may have a line feed after it", "\\r(?!$)", "\\r"],
  ["the space after `data:` alone taken off", 'text.slice(5).replace(/^ /, "")', "text.slice(4)"],
  ["the connection closed when it is left", "        controller.abort();\n        if (e instanceof Error && e.name === \"TooLarge\") throw e;", "        if (e instanceof Error && e.name === \"TooLarge\") throw e;"],
  ["an answer sent whole given in parts", "if (!said) {", "if (false) {"],
  ["each request's use its own", "const { root } = hooks.context();\n    if (!all.has(root))", "const root = all;\n    if (!all.has(root))"],
  ["one cost that isn't known makes them all so", "line.cost == null || to.dollars === null ? null", "line.cost == null ? 0"],
  ["what was never sent no cost", "line.tries === 0 ? to.dollars : ", ""],
];

const began = performance.now();
let failed = 0;
const bad = await cases(await join(LLM));
for (const b of bad) console.log(`BAD ${b}`);
failed += bad.length;
console.log(`${count} checks, ${bad.length} failed, in ${((performance.now() - began) / 1000).toFixed(1)} s`);

if (process.argv.includes("--defences")) {
  // `--share 2/4`: the second of four parts of them, to run side by side.
  const [share, of] = (process.argv[process.argv.indexOf("--share") + 1] ?? "").split("/").map(Number);
  const mine = [...DEFENCES, ...OF_PARTS].filter((_, i) => !(of > 0) || i % of === share - 1);
  for (const [what, ...swaps] of mine) {
    let without = LLM;
    let there = true;
    for (let i = 0; i < swaps.length; i += 2) {
      if (!without.includes(swaps[i])) there = false;
      without = without.replace(swaps[i], () => swaps[i + 1]);
    }
    // A file that no longer loads says nothing of the cases.
    const module = there ? await join(without).catch(() => null) : null;
    const found = module === null ? [] : await cases(module, true, OF_PARTS.some(([w]) => w === what) ? "parts" : "").catch((e) => [e.message]);
    if (found.length === 0) failed++;
    const shown = module === null ? "the file isn't as it was when this was written" : (found[0] ?? "nothing failed").slice(0, 110);
    console.log(`${found.length === 0 ? "BAD " : ""}without ${what}: ${shown}`);
  }
}
server.closeAllConnections();
server.close();
process.exit(failed === 0 ? 0 : 1);
