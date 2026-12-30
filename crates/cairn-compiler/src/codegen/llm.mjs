// @region llm: left out of a module that binds none of `cairn:llm`.
// What `Std.Ai` is written over (decision 0114): one question to a language model, asked by
// the host. The host holds the key, says which model a name stands for, and counts what is
// spent. The program gives a name, a prompt and a schema, and is given text or a reason.
//
// Two adapters: Anthropic's Messages, and Chat Completions as OpenAI, local servers and
// many others speak it. Nothing is added to a prompt, and nothing is logged here.
//
// The hooks it takes, beside those every module of the loader's own is given:
//
//   llm      { fast: { provider: "anthropic" | "openai", model, url?, key?: "NAME", calls?,
//            tokens? } }, as the host's configuration has it
//   granted  (capability) => whether this run is granted it, asked of `Llm(fast)`
//   key      (name, url) => the key's text, or undefined where there is none or it may not
//            go to that address
//   send     ({ url, headers: [[name, value]], body, timeoutMs, maxBytes, signal, ctx }) =>
//            a promise of { status, headers: [[name, value]], text }: one POST, with no
//            redirect followed. What it throws has the name `TimedOut`, `TooLarge`,
//            `TooManyRedirects`, `Refused` or `Unreachable`, and `unsent: true` where
//            nothing left this machine: only then is a failure asked again
//   limits   what counts, a list of `llmLimits(llm)`: the run's, and a request's where a
//            server makes one for each. Left out, one is made for this instance
//   context, now, sleep, random: whose call it is, a clock in milliseconds, a wait that a
//            signal ends, and a number from 0 to 1. A test replaces the last three
//
// `llmWire` makes `key` and `send` from the loader's own functions.
//
// A failure is an `Error` whose `name` is `ModelError`'s case and whose message is what the
// case carries, as JSON:
//
//   Refused      {"why"}             the model or its provider declined
//   CutOff       {"maxTokens"}       the answer reached the limit asked for
//   Mismatch     {"path","wanted","found"}  only where the provider itself says so
//   TooLong      {"why"}             the prompt doesn't fit the model
//   Busy         {"retryAfterMs"}    a number, or null where the provider named no wait
//   BudgetExceeded {"budget"}        the host's limit: nothing was sent
//   Rejected     {"status","message"}  the provider turned the request down; status 0 is
//                                    the host, and then nothing was sent
//   TimedOut     {"afterMs"}         no answer came in the question's `timeoutMs`
//   Unreachable  {"why"}             no answer came, or none that can be read

const llmOwn = Object.hasOwn;
const LLM_CALLS = 50;
const LLM_TOKENS = 200_000;
// An answer of 128,000 tokens, the most any of these gives, is about half a megabyte.
const LLM_ANSWER = 8 * 1024 * 1024;
const LLM_RETRIES = 2;
// `setTimeout` takes a longer wait than this for none at all.
const LLM_LONGEST = 2 ** 31 - 1;
// A report of more than this for one answer is nonsense: the largest window is 1M tokens.
const LLM_MOST = 10_000_000;

const llmFail = (name, carries) => {
  const e = new Error(JSON.stringify(carries));
  e.name = name;
  return e;
};
const llmTurnedDown = (message) => llmFail("Rejected", { status: 0, message });

// The text among what a provider sent, or undefined: what stands in its place can be anything
// JSON can, and an array 200,000 deep is one no error could carry.
const llmString = (value) => (typeof value === "string" ? value : undefined);
// A property a provider's answer has itself, never one it inherits.
const llmGet = (from, ...path) => {
  for (const key of path) {
    if (from === null || typeof from !== "object" || !llmOwn(from, key)) return undefined;
    from = from[key];
  }
  return from;
};
const llmParse = (text) => {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
};

// --- What the host configured -------------------------------------------------------

// The only hosts a key goes to unencrypted. A name under `.localhost` is this machine's by
// custom alone: a resolver may send it anywhere.
const LLM_LOCAL = /^(?:localhost|127\.0\.0\.1|\[::1\])$/;

// Where each provider is, unless the host says, and what follows a base address: the base
// is written as the provider's own SDK takes it, with `/v1` for OpenAI's and without it for
// Anthropic's (docs.ollama.com/api/openai-compatibility has `http://localhost:11434/v1/`).
const LLM_AT = {
  __proto__: null,
  anthropic: { base: "https://api.anthropic.com", path: (base) => `${base.replace(/\/v1$/, "")}/v1/messages` },
  openai: { base: "https://api.openai.com/v1", path: (base) => `${base}/chat/completions` },
};

const LLM_SAID = ["provider", "model", "url", "key", "calls", "tokens", "every", "price"];

/**
 * The host's models, checked once: a mistake stops the program before it starts. Only what
 * the host wrote itself counts, so a polluted `Object.prototype.url` sends no key anywhere.
 */
export const llmModels = (given) => {
  const models = new Map();
  if (given === undefined || given === null) return models;
  if (typeof given !== "object" || Array.isArray(given)) throw new Error("`llm` takes the models by name: `{ fast: { provider, model, key } }`");
  for (const name of Object.keys(given)) {
    const own = (key) => llmGet(given, name, key);
    const wrong = (why) => new Error(`the model \`${name}\` ${why}`);
    const provider = own("provider");
    if (typeof provider !== "string" || !(provider in LLM_AT)) throw wrong('needs a `provider`: "anthropic" or "openai"');
    // A limit under another name would be no limit.
    const other = Object.keys(given[name]).find((key) => !LLM_SAID.includes(key));
    if (other !== undefined) throw wrong(`has a \`${other}\`, which none has: only \`${LLM_SAID.join("`, `")}\``);
    const model = own("model");
    if (typeof model !== "string" || model === "") throw wrong("needs a `model`, by the provider's name for it");
    const url = own("url");
    const key = own("key");
    if (key !== undefined && (typeof key !== "string" || key === "")) throw wrong("has a `key` that isn't a name");
    let at;
    try {
      at = new URL(url ?? LLM_AT[provider].base);
    } catch {
      throw wrong("has a `url` that isn't one");
    }
    const local = LLM_LOCAL.test(at.hostname);
    if (at.protocol !== "https:" && !(at.protocol === "http:" && local)) throw wrong("has a `url` that isn't `https`, which only a server on this machine may do without");
    // The address may be shown in an error, and a key has its own place.
    if (at.username !== "" || at.password !== "" || at.search !== "" || at.hash !== "") throw wrong("has a `url` with more than a host and a path");
    if (key === undefined && url === undefined) throw wrong("names no `key`");
    const count = (what, otherwise) => {
      const n = own(what);
      if (n === undefined) return otherwise;
      if (!Number.isSafeInteger(n) || n < 0) throw wrong(`has \`${what}\` that isn't a whole number`);
      return n;
    };
    const every = own("every");
    if (every !== undefined && every !== "day") throw wrong('has an `every` that isn\'t `"day"`');
    const price = own("price");
    if (price !== undefined) {
      const right = (k) => typeof price?.[k] === "number" && price[k] >= 0 && price[k] < Infinity;
      if (!right("in") || !right("out") || !Object.keys(price).every((k) => LLM_KINDS.includes(k) && (price[k] === undefined || right(k)))) throw wrong("has a `price` that isn't dollars for a million tokens, as in `{ in: 1, out: 5 }`");
    }
    models.set(name, {
      __proto__: null,
      price: price && { __proto__: null, ...price },
      name,
      provider,
      model,
      key,
      local,
      named: url !== undefined,
      url: LLM_AT[provider].path(at.href.replace(/\/+$/, "")),
      calls: count("calls", LLM_CALLS),
      tokens: count("tokens", LLM_TOKENS),
      every,
    });
  }
  return models;
};

// --- What is spent ------------------------------------------------------------------

/**
 * What a run, or one request to a server, has spent of each model's calls and tokens.
 * `take` counts a call and sets its tokens aside before it is sent, in one step with
 * nothing waited for, so two calls at once can't both have the last of them. It gives what
 * `settle` is called on, or the reason there isn't enough.
 *
 * One given `every: "day"` begins again at midnight, UTC (decision 0140), and only ever
 * forwards: a clock that is put back gives nothing back. What is still being answered then
 * is settled with the day it was asked on. `clock` is null for a test and an eval, which are
 * one run whatever the hour, and an eval has said what it may cost at most.
 */
export const llmLimits = (given, clock = Date.now) => {
  const models = given instanceof Map ? given : llmModels(given);
  const spent = new Map();
  // With the day it began on, which is 0 where it is for the whole run.
  const of = (name) => {
    const day = clock !== null && models.get(name)?.every === "day" ? Math.floor(clock() / 864e5) : 0;
    let now = spent.get(name);
    if (now === undefined || day > now.day) spent.set(name, (now = { __proto__: null, calls: 0, tokens: 0, day }));
    return now;
  };
  return {
    __proto__: null,
    spent: of,
    short: (name, tokens) => {
      const limit = models.get(name);
      const now = of(name);
      if (limit === undefined) return `\`${name}\` has no limit here, so it isn't asked`;
      const [a, ends] = now.day > 0 ? [" a day", ": its day ends at midnight, UTC"] : ["", ""];
      if (now.calls >= limit.calls) return `\`${name}\` may be asked ${limit.calls} times${a}, and has been${ends}`;
      if (tokens > limit.tokens - now.tokens) {
        // One that no day has enough for isn't told to wait for the next.
        return `\`${name}\` has ${Math.max(0, limit.tokens - now.tokens)} of its ${limit.tokens} tokens${a} left, and this could take ${tokens}${tokens > limit.tokens ? "" : ends}`;
      }
      return null;
    },
    take: (name, tokens) => {
      const now = of(name);
      now.calls++;
      now.tokens += tokens;
      let open = true;
      return (actual) => {
        if (open) now.tokens += actual - tokens;
        open = false;
      };
    },
  };
};
// From all the limits or from none.
const llmTake = (limits, name, tokens) => {
  for (const l of limits) {
    const why = l.short(name, tokens);
    if (why !== null) return { why };
  }
  const settles = limits.map((l) => l.take(name, tokens));
  return { why: null, settle: (actual) => settles.forEach((s) => s(actual)) };
};

// The most tokens a request could be. No tokenizer is shipped, and a program may write the
// text that costs most, so each byte counts as one: a token is at least a byte. The rest is
// for the roles, and for the text a provider adds itself to explain a schema, which it
// counts as input (platform.claude.com/docs/en/build-with-claude/structured-outputs).
const llmBytes = (text) => new TextEncoder().encode(text).length;
const llmMost = ({ prompt, system, schema, maxTokens }) => maxTokens + llmBytes(prompt) + llmBytes(system) + 64 + (schema === null ? 0 : 2 * llmBytes(JSON.stringify(schema)) + 512);
const llmSum = (counts) => counts.reduce((a, b) => a + b, 0);
// What a report says was used, a number for each of `LLM_KINDS`, or null for one that is
// missing or can't be true: there is always some input, and text costs output.
const llmUsage = (counts, text) => {
  if (!counts.every((n) => Number.isSafeInteger(n) && n >= 0)) return null;
  const output = counts.at(-1);
  const total = llmSum(counts);
  return total === output || (text !== "" && output === 0) || total > LLM_MOST ? null : counts;
};

// The tokens a provider charges apart: what a prompt was written to its cache with, what was
// read from there, the rest of the input, and the output.
const LLM_KINDS = ["cacheWrite", "cacheRead", "in", "out"];
// What a model's tokens cost, in dollars, by the prices the host gave for a million of each
// (decision 0133), or null where a kind that was used has none.
const llmCost = (price, counts) => {
  const sum = llmSum(counts.map((n, i) => (n === 0 ? 0 : n * price[LLM_KINDS[i]])));
  return Number.isNaN(sum) ? null : Math.round(sum * 1e4) / 1e10;
};

// --- The two adapters ---------------------------------------------------------------
//
// `body` is the request, `read` what a 200 says: `{ text }`, or `{ error }`, and `usage`.

// The text of a list of blocks, in order. Thinking, and any kind that isn't known, is left
// out: only `text` is an answer.
const llmText = (blocks) => {
  let out = "";
  for (const block of blocks) {
    const text = llmGet(block, "type") === "text" ? llmGet(block, "text") : undefined;
    if (typeof text === "string") out += text;
  }
  return out;
};
const llmUnread = (why) => llmFail("Unreachable", { why });
const llmStopped = (reason) => llmUnread(typeof reason === "string" ? `the answer stopped for a reason this host doesn't know, \`${reason.slice(0, 60)}\`` : "the answer doesn't say why it stopped");

const LLM_SPEAKS = {
  __proto__: null,
  // platform.claude.com/docs/en/api/messages/create
  anthropic: {
    // The version of 21 October 2026, the newest, which refuses `temperature`
    // (platform.claude.com/docs/en/api/versioning).
    headers: [["anthropic-version", "2026-10-21"]],
    body: ({ model }, { prompt, system, schema, maxTokens }) => ({
      model,
      max_tokens: maxTokens,
      ...(system === "" ? {} : { system }),
      messages: [{ role: "user", content: prompt }],
      // Always enforced: there is no `strict` to ask for.
      ...(schema === null ? {} : { output_config: { format: { type: "json_schema", schema } } }),
    }),
    // platform.claude.com/docs/en/build-with-claude/handling-stop-reasons
    read: (answer, { maxTokens }) => {
      const content = llmGet(answer, "content");
      if (!Array.isArray(content)) return { error: llmUnread("the answer isn't in the form a model's is"), usage: null };
      const text = llmText(content);
      // The input is in three parts, two of them only where a prompt was cached.
      const counts = [
        llmGet(answer, "usage", "cache_creation_input_tokens") ?? 0,
        llmGet(answer, "usage", "cache_read_input_tokens") ?? 0,
        llmGet(answer, "usage", "input_tokens"),
        llmGet(answer, "usage", "output_tokens"),
      ];
      const usage = llmUsage(counts, text);
      const stop = llmGet(answer, "stop_reason");
      if (stop === "end_turn") return { text, usage };
      const error =
        stop === "refusal"
          ? llmFail("Refused", { why: llmString(llmGet(answer, "stop_details", "explanation")) ?? llmString(llmGet(answer, "stop_details", "category")) ?? null })
          : stop === "max_tokens"
            ? llmFail("CutOff", { maxTokens })
            : stop === "model_context_window_exceeded"
              ? // Cut off too, but asking for more would change nothing: the prompt is what to shorten.
                llmFail("TooLong", { why: "the prompt and the answer together filled the model's window" })
              : stop === "schema_enforcement_failed"
                ? llmFail("Mismatch", { path: "", wanted: "an answer that fits the type", found: "one its provider says doesn't" })
                : llmStopped(stop);
      return { error, usage };
    },
    // The one error for a prompt that is too long that has no code: the words are all there
    // is (platform.claude.com/docs/en/build-with-claude/context-windows).
    long: (status, code, message) => status === 400 && /\bprompt is too long\b/i.test(message),
  },
  // developers.openai.com/api/reference/resources/chat/subresources/completions/methods/create
  openai: {
    headers: [],
    body: ({ model, local }, { prompt, system, schema, maxTokens }) => ({
      model,
      // `developer` is OpenAI's newer word for `system`; local servers know only this one.
      messages: [...(system === "" ? [] : [{ role: "system", content: system }]), { role: "user", content: prompt }],
      // OpenAI's reasoning models refuse the older `max_tokens`. A local server may be older
      // than the new name and would then answer without end, so there it is given both;
      // Ollama and vLLM take the new one first.
      max_completion_tokens: maxTokens,
      ...(local ? { max_tokens: maxTokens } : {}),
      // Left out, a project's own setting decides, and may keep every prompt
      // (developers.openai.com/api/docs/guides/your-data).
      store: false,
      ...(schema === null ? {} : { response_format: { type: "json_schema", json_schema: { name: "answer", strict: true, schema } } }),
    }),
    read: (answer, { maxTokens }) => {
      const choices = llmGet(answer, "choices");
      const choice = Array.isArray(choices) ? choices[0] : undefined;
      const message = llmGet(choice, "message");
      if (message === null || typeof message !== "object") return { error: llmUnread("the answer isn't in the form a model's is"), usage: null };
      const content = llmGet(message, "content");
      const text = typeof content === "string" ? content : Array.isArray(content) ? llmText(content) : "";
      // Those of the cache are among the prompt's. A server that says them otherwise is taken
      // at its word for the whole, and what that cost isn't known; nor is it where the total
      // has some that are neither the prompt's nor the answer's.
      const [all, gave, total] = ["prompt_tokens", "completion_tokens", "total_tokens"].map((k) => llmGet(answer, "usage", k));
      const [wrote, read] = ["cache_write_tokens", "cached_tokens"].map((k) => llmGet(answer, "usage", "prompt_tokens_details", k) ?? 0);
      const parted = [wrote, read, all - wrote - read];
      const fits = parted.every((n) => Number.isSafeInteger(n) && n >= 0);
      const usage = llmUsage([...(fits ? parted : [0, 0, all]), gave], text);
      // Nor where it thought for more than it gave, which counts what it thought.
      if (usage !== null) usage.unsure = !fits || (total ?? all + gave) !== all + gave || llmGet(answer, "usage", "completion_tokens_details", "reasoning_tokens") > gave;
      // Said beside the content, or as a part of it.
      const parts = Array.isArray(content) ? content.filter((p) => llmGet(p, "type") === "refusal").map((p) => llmString(llmGet(p, "refusal")) ?? "") : [];
      const refusal = llmString(llmGet(message, "refusal")) || (text === "" && parts.length > 0 ? parts.join("") : undefined);
      const stop = llmGet(choice, "finish_reason");
      if (refusal !== undefined) return { error: llmFail("Refused", { why: refusal }), usage };
      if (stop === "stop") return { text, usage };
      const error =
        stop === "content_filter"
          ? llmFail("Refused", { why: "the provider's filter stopped the answer" })
          : stop === "length"
            ? llmFail("CutOff", { maxTokens })
            : llmStopped(stop);
      return { error, usage };
    },
    // developers.openai.com/api/docs/guides/error-codes
    long: (status, code) => code === "context_length_exceeded",
  },
};

// --- Errors and waits ---------------------------------------------------------------

// A 429 that means "pay", or "the month's limit is reached", which no wait mends. Told by
// its code, `error.details.error_code` or `error.code`, and by OpenAI's `insufficient_quota`
// type, never by its words, which both providers say may change
// (platform.claude.com/docs/en/api/errors, developers.openai.com/api/docs/guides/rate-limits).
const LLM_BILLING = /spend_limit|usage_limit|credit_balance|billing|insufficient_quota/;
const LLM_ELSEWHERE = "the address answered with a redirect, which isn't followed: a key goes only where it was sent";
const LLM_AGAIN = new Set([429, 500, 502, 503, 529]);

const llmHeader = (headers, name) => {
  const found = headers.find(([n]) => n.toLowerCase() === name);
  return found === undefined ? undefined : String(found[1]).trim();
};
// How long a provider says to wait, in milliseconds, or null: `retry-after-ms` first, which
// OpenAI sends, then `retry-after`, in seconds or as a date.
const llmWait = (headers) => {
  const ms = llmHeader(headers, "retry-after-ms");
  if (ms !== undefined && /^\d+(\.\d+)?$/.test(ms)) return Math.min(Math.ceil(Number(ms)), Number.MAX_SAFE_INTEGER);
  const after = llmHeader(headers, "retry-after");
  if (after === undefined) return null;
  if (/^\d+(\.\d+)?$/.test(after)) return Math.min(Math.ceil(Number(after) * 1000), Number.MAX_SAFE_INTEGER);
  const at = /^[A-Za-z]/.test(after) ? Date.parse(after) : NaN;
  return Number.isNaN(at) ? null : Math.max(0, at - Date.now());
};

// What an answer that isn't a 200 means: the error, whether asking again could mend it and
// after how long, and whether the provider turned it away before a model ran.
const llmStatus = (speaks, { status, headers, text }) => {
  const answer = llmParse(text);
  const error = llmGet(answer, "error");
  const said = llmGet(error, "message") ?? error;
  const message = typeof said === "string" && said !== "" ? said : `it answered ${status} and didn't say why`;
  const codes = [llmGet(error, "details", "error_code"), llmGet(error, "code"), llmGet(error, "type")].filter((c) => typeof c === "string");
  const waitMs = llmWait(headers);
  const free = (status >= 400 && status < 500) || status === 503 || status === 529;
  const rejected = llmFail("Rejected", { status, message });
  if (status >= 300 && status < 400) return { error: llmUnread(LLM_ELSEWHERE), again: false, waitMs, free: true };
  if (status === 413 || speaks.long(status, codes[0], message)) return { error: llmFail("TooLong", { why: message }), again: false, waitMs, free };
  if (status === 429 && codes.some((c) => LLM_BILLING.test(c))) return { error: rejected, again: false, waitMs, free };
  const busy = status === 429 || status === 503 || status === 529;
  return {
    error: busy ? llmFail("Busy", { retryAfterMs: waitMs }) : rejected,
    // A 429 with no wait named may last all month, so it isn't tried again. Both providers
    // say `x-should-retry: false` is to be obeyed.
    again: LLM_AGAIN.has(status) && !(status === 429 && waitMs === null) && llmHeader(headers, "x-should-retry") !== "false",
    waitMs,
    free,
  };
};

const llmSleep = (ms, signal) =>
  new Promise((resolve) => {
    const done = () => {
      clearTimeout(timer);
      signal?.removeEventListener("abort", done);
      resolve();
    };
    const timer = setTimeout(done, ms);
    if (signal?.aborted) done();
    else signal?.addEventListener("abort", done, { once: true });
  });

// A provider's or a model's own words in an error: no control characters, no key, and
// short. The key is taken out after the characters are, which could have stood inside it,
// and before the cut, which could leave half of it.
const llmSaid = (text, clear) => {
  const plain = clear(text.replace(/[\u0000-\u001f\u007f-\u009f\u200b-\u200f\u2028-\u202e\u2060-\u2069\ufeff]+/g, (c) => (/[\t\n\r\u2028\u2029]/.test(c) ? " " : "")).trim());
  return plain.length <= 300 ? plain : `${plain.slice(0, 299).replace(/[\ud800-\udbff]$/, "")}…`;
};

// --- Asking -------------------------------------------------------------------------

// The program's request, or why it isn't one. The compiler writes it, so this is only met by
// a module made some other way.
const llmAsked = (text) => {
  const given = llmParse(text);
  const [model, prompt, system, schema, maxTokens, timeoutMs] = ["model", "prompt", "system", "schema", "maxTokens", "timeoutMs"].map((k) => llmGet(given, k) ?? null);
  const whole = (n) => Number.isSafeInteger(n) && n > 0;
  if (typeof model !== "string" || typeof prompt !== "string" || (system !== null && typeof system !== "string")) return null;
  if (schema !== null && (typeof schema !== "object" || Array.isArray(schema))) return null;
  if (!whole(maxTokens) || !whole(timeoutMs)) return null;
  return { model, prompt, system: system ?? "", schema, maxTokens, timeoutMs: Math.min(timeoutMs, LLM_LONGEST) };
};

// One question and its answer: how it is read, what it could cost, what is sent, and what
// the program is given of what came back.
const LLM_ONCE = {
  __proto__: null,
  asked: llmAsked,
  most: llmMost,
  body: (model, asked) => LLM_SPEAKS[model.provider].body(model, asked),
  read: (model, text, asked) => LLM_SPEAKS[model.provider].read(llmParse(text), asked),
  gives: ({ text }, clear) => clear(text),
};

// @region llm-steps: only in a program that has an agent (decision 0125).
//
// A step of an agent's: the same question with `tools`, each `{ name, about, schema }`, and
// `steps`, what has happened since it was asked: each a turn of the model's, `raw`, and
// `said`, what its calls came to, `{ id, tool, text, failed }`, or, in a conversation, what
// was asked next, `user`. A provider refuses a turn that isn't as it wrote it (its thinking
// is signed), so `raw` is kept and sent back whole.
//
// What a step gives is `{ text, calls, raw }` as JSON: text, or calls of
// `{ id, name, input }`, whose `input` is JSON. With `keep`, a turn of text has its `raw` too.

// JSON whose numbers keep every digit, as `recordings.mjs` reads it.
const llmExact = (text) => {
  try {
    return JSON.parse(text, (_, value, at) => (typeof value === "number" && at?.source !== undefined && String(value) !== at.source && JSON.rawJSON !== undefined ? JSON.rawJSON(at.source) : value));
  } catch {
    return undefined;
  }
};
// JSON with what can't be seen in it written as its escape, which reads the same: somebody
// may be shown it and asked whether to go on. A joiner stays between two letters of the
// scripts that spell with it (Arabic's and India's, up to Khmer), and inside an emoji.
const llmSeen = (json) =>
  json.replace(
    /(?<=[\u0620-\u0dff\u1000-\u109f\u1780-\u17ff])[\u200c\u200d](?=[\u0620-\u0dff\u1000-\u109f\u1780-\u17ff])|(?<=\p{ExtPict})\ufe0f|(?<=[\p{ExtPict}\p{EMod}]\ufe0f?)\u200d(?=\p{ExtPict})|(?! )([\p{DI}\p{C}\p{Z}\u2800\u{1D159}\u{16FE4}\u{13441}\u{13442}\u{1107F}])/gu,
    (c, hidden) => (hidden ?? "").split("").map((u) => `\\u${u.charCodeAt(0).toString(16).padStart(4, "0")}`).join("") || c,
  );
// A model may end its turn with nothing in it, and no provider takes such a turn back but as
// the last: it is sent with these words, or the conversation could never go on.
const LLM_SILENT = "(no answer)";
const llmSpoken = ({ tool_calls: calls, ...turn }) => {
  if (Array.isArray(calls) && calls.length > 0) return { ...turn, tool_calls: calls, role: "assistant" };
  const said = [turn.content, turn.refusal].some((v) => (typeof v === "string" || Array.isArray(v)) && v.length > 0);
  return { ...turn, ...(said ? {} : { content: LLM_SILENT }), role: "assistant" };
};
// A turn that ends in calls. Ids and names are the provider's to say, and `input` is JSON.
const llmTurn = (raw, calls) =>
  calls.length > 0 && calls.every(({ id, name }) => typeof id === "string" && typeof name === "string")
    ? { raw: JSON.stringify(raw), calls: calls.map(({ id, name, input }) => ({ id, name, input: llmSeen(input) })) }
    : { error: llmUnread("a call in the answer can't be read") };

// What was said since the first question, each part as its provider takes it.
const llmSteps = (steps, turn, gave) =>
  steps.flatMap(({ user, raw, said }) => (user != null ? [{ role: "user", content: user }] : [turn(raw), ...(said.length === 0 ? [] : gave(said))]));

const LLM_TURNS = {
  __proto__: null,
  // platform.claude.com/docs/en/agents-and-tools/tool-use/handle-tool-calls
  anthropic: {
    body: (body, { tools, steps }) => ({
      ...body,
      // Each step sends all that came before it again. Kept by the provider for a few
      // minutes, that costs a tenth of what it did
      // (platform.claude.com/docs/en/build-with-claude/prompt-caching). With another form it
      // is kept for nobody, and keeping costs a quarter more.
      ...(body.output_config !== undefined && tools.length > 0 ? {} : { cache_control: { type: "ephemeral" } }),
      ...(tools.length === 0 ? {} : { tools: tools.map(({ name, about, schema }) => ({ name, ...(about === "" ? {} : { description: about }), input_schema: schema })) }),
      messages: [
        ...body.messages,
        ...llmSteps(steps, (raw) => ({ role: "assistant", content: raw.length === 0 ? [{ type: "text", text: LLM_SILENT }] : raw }), (said) => [
          { role: "user", content: said.map(({ id, text, failed }) => ({ type: "tool_result", tool_use_id: id, content: text, ...(failed ? { is_error: true } : {}) })) },
        ]),
      ],
    }),
    whole: (answer) => llmGet(answer, "content"),
    // Only `tool_use` says the calls are whole: a turn that was cut off, or whose answer
    // didn't fit, may hold some too.
    turn: (answer) => {
      const content = llmGet(answer, "content");
      if (llmGet(answer, "stop_reason") !== "tool_use" || !Array.isArray(content)) return null;
      const calls = content.filter((block) => llmGet(block, "type") === "tool_use");
      return llmTurn(content, calls.map((c) => ({ id: llmGet(c, "id"), name: llmGet(c, "name"), input: JSON.stringify(llmGet(c, "input") ?? {}) })));
    },
  },
  // developers.openai.com/api/docs/guides/function-calling
  openai: {
    body: (body, { tools, steps }) => ({
      ...body,
      ...(tools.length === 0 ? {} : { tools: tools.map(({ name, about, schema }) => ({ type: "function", function: { name, ...(about === "" ? {} : { description: about }), parameters: schema } })) }),
      messages: [
        ...body.messages,
        // There is no mark for one that failed, so its text says it.
        ...llmSteps(steps, llmSpoken, (said) => said.map(({ id, text, failed }) => ({ role: "tool", tool_call_id: id, content: failed ? `error: ${text}` : text }))),
      ],
    }),
    whole: (answer) => llmGet(llmGet(answer, "choices")?.[0], "message"),
    turn: (answer) => {
      const choice = llmGet(answer, "choices")?.[0];
      const message = llmGet(choice, "message");
      const calls = llmGet(message, "tool_calls");
      const stop = llmGet(choice, "finish_reason");
      // Some servers say `stop` where they ask for a call.
      if (!(stop === "tool_calls" || (stop === "stop" && Array.isArray(calls) && calls.length > 0 && !llmGet(message, "refusal")))) return null;
      return llmTurn(message, (Array.isArray(calls) ? calls : []).map((c) => {
        const given = llmGet(c, "function", "arguments");
        // JSON in a string, which a model may write any way it likes: the same value, written
        // one way. What isn't JSON goes on as it is, for the tool's reader to refuse.
        const value = typeof given === "string" ? llmExact(given.trim() || "{}") : (given ?? {});
        return { id: llmGet(c, "id"), name: llmGet(c, "function", "name"), input: value === undefined ? given : JSON.stringify(value) };
      }));
    },
  },
};

const LLM_STEPS = {
  ...LLM_ONCE,
  // What an answer asks for is done for it, and it was asked for what the agent was.
  begun: (ctx, n) => {
    if (ctx?.talk) ctx.by = n;
  },
  by: (ctx) => ctx?.talk?.by,
  asked: (text) => {
    const asked = llmAsked(text);
    const given = llmParse(text);
    const [tools, steps] = [llmGet(given, "tools"), llmGet(given, "steps")];
    if (asked === null || !Array.isArray(tools) || !Array.isArray(steps)) return null;
    return { ...asked, keep: llmGet(given, "keep") === true, tools: tools.map((t) => ({ ...t, schema: llmParse(t.schema) })), steps: steps.map((s) => ({ ...s, raw: llmExact(s.raw) })) };
  },
  // A provider adds words of its own that say how to call a tool.
  most: (asked) => llmMost(asked) + 1024 + 2 * llmBytes(JSON.stringify(asked.tools)) + llmBytes(JSON.stringify(asked.steps)),
  body: (model, asked) => {
    // `[llm.fast]` may name another provider by the time a conversation goes on.
    if (asked.steps.some(({ user, raw }) => user == null && !(model.provider === "anthropic" ? Array.isArray(raw) : typeof raw === "object" && raw !== null && !Array.isArray(raw)))) throw llmTurnedDown(`this conversation began with another provider than \`${asked.model}\` has now, or was changed since it was saved: begin a new one`);
    return LLM_TURNS[model.provider].body(LLM_ONCE.body(model, asked), asked);
  },
  read: (model, text, asked) => {
    const read = LLM_ONCE.read(model, text, asked);
    const whole = llmExact(text);
    // Nested deeper than can be read twice.
    if (whole === undefined && llmParse(text) !== undefined) return { usage: read.usage, error: llmUnread("a call in the answer can't be read") };
    const turn = LLM_TURNS[model.provider].turn(whole);
    if (turn !== null) return { usage: read.usage, ...turn };
    return asked.keep && read.error === undefined ? { ...read, raw: JSON.stringify(LLM_TURNS[model.provider].whole(whole)) } : read;
  },
  // A text is cleared of keys again, since it is joined from parts, and so are the parts of
  // the turn that is kept: `Chat.Save` writes it out. A call came whole, or was cleared once
  // it was (`llmStreamed`).
  gives: ({ text = "", calls = [], raw = "" }, clear) => {
    const turn = llmExact(raw);
    const parts = [turn?.content ?? turn].flat();
    const all = llmText(parts);
    let plain = clear(all);
    if (plain !== all) for (const p of parts) if (p?.type === "text") [p.text, plain] = [plain, "***"];
    return JSON.stringify({ text: clear(text), calls, raw: raw && JSON.stringify(turn) });
  },
};

// Whether text from outside is in a conversation. It is kept with the task (`contextNow`),
// not in the loop, since a tool may run an agent of its own: what its caller's conversation
// has read counts for that one too, and what it reads counts for its caller's, for what a
// tool gives may be made of it. `brought` has come in since the model last wrote, so the
// calls it is making were written without it. Gives whether any is in by now, read or not.
const llmTalk = (ctx, what) => {
  const at = ctx.talk;
  // What is done between one answer and the next question is done for what was asked last.
  if (what === "open") ctx.talk = { above: at, seen: false, brought: false, by: ctx.by ?? null };
  if (what === "close") [ctx.by, ctx.talk] = [at.by, at.above];
  if (what === "outside") for (let t = at; t !== undefined; t = t.above) t.brought = true;
  let any = false;
  for (let t = at; t !== undefined; t = t.above) any ||= t.seen || t.brought;
  if (what === "next") at.seen = any;
  return any;
};
// What the loop says of itself, which the host keeps.
const llmLoop = (hooks) => ({
  __proto__: null,
  talk: (what) => llmTalk(hooks.context(), what),
  // The model asked for a tool: it runs from now, it is over ("ok", "failed"), or `ended` says
  // why it never ran. A name that is no tool's is the model's own words, and isn't told.
  tool: (name, changes, ended) => {
    const over = ended === "ok" || ended === "failed";
    if (!over) toolBegan(hooks, name === "" ? { tool: null } : { tool: name, changes });
    if (ended !== "") toolOver(hooks, ended);
  },
});
// @end llm-steps

// A page, or a worker one started: whoever opens it can read what it holds.
const llmInPage = () =>
  typeof document !== "undefined" ||
  (typeof WorkerGlobalScope !== "undefined" && typeof Deno === "undefined" && typeof location === "object" && /^(?:https?|blob):$/.test(location?.protocol));

/**
 * `cairn:llm`'s functions over the hooks above, each `(request, signal)`: `ask`, and `step`
 * where the program has an agent, with `talk` beside it.
 */
export const makeLlm = (hooks) => {
  const models = llmModels(hooks.llm);
  const limits = hooks.limits ?? [llmLimits(models)];
  const now = hooks.now ?? (() => performance.now());
  const sleep = hooks.sleep ?? llmSleep;
  const random = hooks.random ?? Math.random;

  const asking = (how) => async (requestText, signal) => {
    if (llmInPage()) throw llmTurnedDown("a page can't ask a model: whoever opens it could read the key");
    const asked = how.asked(requestText);
    if (asked === null) throw llmTurnedDown("that isn't a request for a model");
    const name = asked.model;
    if (!hooks.granted(`Llm(${name})`)) throw llmTurnedDown(`this run isn't granted \`Llm(${name})\``);
    const model = models.get(name);
    if (model === undefined) throw llmTurnedDown(`this run has no model \`${name}\`: its host names each one`);

    const speaks = LLM_SPEAKS[model.provider];
    const headers = [["content-type", "application/json"], ...speaks.headers];
    if (model.key !== undefined) {
      // A key read from a file ends in a line break, which a header would lose.
      const key = hooks.key(model.key, model.url)?.trim();
      if (key === undefined || key === "") throw llmTurnedDown(`this run has no key \`${model.key}\` that may go to \`${new URL(model.url).host}\``);
      if (/[^\x21-\x7e]/.test(key)) throw llmTurnedDown(`the key \`${model.key}\` holds a character no header can`);
      // `Bearer` for both. Anthropic calls `x-api-key` the older way, and takes only one of
      // the two (platform.claude.com/docs/en/api/overview, "Authentication").
      headers.push(["authorization", `Bearer ${key}`]);
    }
    const body = JSON.stringify(how.body(model, asked));
    const most = how.most(asked);
    const ends = now() + asked.timeoutMs;
    const ctx = hooks.context?.() ?? null;
    const late = () => llmFail("TimedOut", { afterMs: asked.timeoutMs });
    const cancelled = () => llmFail("Unreachable", { why: "the call was cancelled" });

    // Every error leaves through here, with whatever words it holds made safe to show.
    const fail = (error) => {
      const carries = JSON.parse(error.message);
      for (const [key, value] of Object.entries(carries)) if (typeof value === "string") carries[key] = llmSaid(value, hooks.clear);
      if (error.name === "Refused" && (typeof carries.why !== "string" || carries.why === "")) carries.why = "the model declined, and didn't say why";
      return llmFail(error.name, carries);
    };

    // Its line in the trace (decision 0133), however it ends. What a try cost is nothing where
    // it was turned away, and unknown where nobody said.
    const line = { __proto__: null, llm: name, model: model.model, ms: 0, tries: 0 };
    let used = null;
    let unsaid = false;
    const tried = async () => {
      let last = null;
      for (let tries = 0; ; tries++) {
        if (signal?.aborted) throw cancelled();
        const left = Math.ceil(ends - now());
        if (left <= 0) throw fail(last ?? late());
        const taken = llmTake(limits, name, most);
        // Out of calls for another try: what went wrong is the better answer.
        if (taken.why !== null) throw fail(last ?? llmFail("BudgetExceeded", { budget: taken.why }));

        let got = null;
        let outcome;
        try {
          line.tries++;
          // Until it is known: this may be the last that is heard of it.
          if (model.price) line.cost = null;
          got = await hooks.send({ url: model.url, headers, body, timeoutMs: left, maxBytes: LLM_ANSWER, signal, ctx });
        } catch (e) {
          if (e instanceof Error && e.unsent === true) taken.settle(0);
          else unsaid = true;
          if (signal?.aborted) throw cancelled();
          const what = e instanceof Error ? e.name : "";
          if (what === "TimedOut") throw fail(late());
          if (what === "TooLarge") throw fail(llmUnread("the answer was larger than this host reads"));
          if (what === "TooManyRedirects") throw fail(llmUnread(LLM_ELSEWHERE));
          if (what === "Refused") throw fail(llmUnread(e.sent ? "the answer came in a form that can't be searched for keys" : "the host's rules for the network don't allow the address"));
          // @region llm-pieces-said: left out with the llm-pieces region.
          // What the provider said in the middle of an answer.
          if (e.said) throw fail(e.said);
          // @end llm-pieces-said
          // An engine's own words can quote what it was given, the key among it: they stay here.
          // A question that may have been received may have been answered, and paid for, so it
          // isn't sent twice (decision 0114).
          const unsent = e instanceof Error && e.unsent === true;
          outcome = { error: llmUnread(unsent ? "no connection could be made" : "the connection ended before the answer did"), again: unsent, waitMs: null };
        }
        if (got?.status === 200) {
          const read = how.read(model, got.text, asked);
          // With no report that can be believed, what was set aside stays spent.
          used = read.usage;
          if (used !== null) taken.settle(llmSum(used));
          unsaid ||= used === null || used.unsure === true;
          if (read.error !== undefined) throw fail(read.error);
          const gives = how.gives(read, hooks.clear);
          line.ended = read.calls?.length > 0 ? "tools" : "answer";
          return gives;
        }
        if (got !== null) {
          outcome = llmStatus(speaks, got);
          // Turned away before a model ran, so it cost nothing. After a 500 or a 504 one may
          // have, and what was set aside stays spent.
          if (outcome.free) taken.settle(0);
          else unsaid = true;
        }
        last = outcome.error;
        if (!outcome.again || tries >= LLM_RETRIES) throw fail(last);
        // At least as long as it was told, and a little more, so that calls turned away
        // together don't all come back together.
        const wait = (outcome.waitMs ?? 500 * 2 ** tries) + Math.floor(random() * 250 * (tries + 1));
        if (wait >= ends - now()) throw fail(last);
        await sleep(wait, signal);
      }
    };
    const job = async (n) => {
      how.begun?.(ctx, n);
      try {
        return await tried();
      } finally {
        LLM_KINDS.forEach((k, i) => {
          if (used !== null && (used[i] > 0 || i > 1)) line[k] = used[i];
        });
        // After the counts, as it is read.
        delete line.cost;
        if (model.price) line.cost = unsaid ? null : llmCost(model.price, used ?? []);
      }
    };
    return hooks.call ? hooks.call(line, signal, job, how.by?.(ctx)) : job();
  };
  return {
    __proto__: null,
    ask: asking(LLM_ONCE),
    // @region llm-step: left out with the llm-steps region.
    step: asking(LLM_STEPS),
    ...llmLoop(hooks),
    // @end llm-step
  };
};

// @region llm-pieces: only in a program that reads an answer as it is written (decision 0135).
//
// A question with `pieces`, the number of a place the program opened, goes out with `stream`,
// and each part of its text is put there as it comes. The answer is put together again as the
// provider would have sent it whole, so how it ended, what it cost and what a conversation
// keeps of it are read by what reads every other answer.

// Parts of an object in the order they came: a text goes on where the last part of it ended,
// but for what names a thing, which some servers send with every part.
const LLM_NAMES = ["role", "id", "type", "name"];
const llmJoin = (into, from) => {
  for (const [k, v] of Object.entries(from ?? {})) {
    const had = into[k];
    if (LLM_NAMES.includes(k)) into[k] = v || had;
    else if (typeof v === "string" && typeof had === "string") into[k] = had + v;
    else if (Array.isArray(v) && Array.isArray(had)) for (const one of v) had.push(one);
    else into[k] = v ?? had ?? null;
  }
};
// A count only goes up, and one that isn't said again is what it was.
const llmMore = (had, now) => {
  const all = { ...had };
  for (const [k, v] of Object.entries(now ?? {})) all[k] = typeof v === "number" && typeof all[k] === "number" ? Math.max(v, all[k]) : (v ?? all[k]);
  return all;
};
const LLM_STREAMS = {
  __proto__: null,
  // platform.claude.com/docs/en/build-with-claude/streaming
  anthropic: {
    asks: '"stream":true',
    // One event of it. Gives the text there is in it.
    take: (all, e) => {
      const [kind, i, delta] = ["type", "index", "delta"].map((k) => llmGet(e, k));
      if (kind === "message_start") all.message = { ...llmGet(e, "message") };
      if (kind === "message_delta") all.message = { ...all.message, ...delta, usage: llmMore(all.message.usage, llmGet(e, "usage")) };
      if (kind === "content_block_start") {
        if (i !== all.blocks.length) throw llmUnread("the parts of the answer didn't come in order");
        all.blocks.push({ ...llmGet(e, "content_block") });
        return llmText(all.blocks.slice(-1));
      }
      if (kind !== "content_block_delta") return "";
      const block = Number.isSafeInteger(i) ? all.blocks[i] : undefined;
      if (block === undefined) throw llmUnread("a part of the answer belongs to nothing in it");
      const more = (k) => llmString(llmGet(delta, k)) ?? "";
      const what = llmGet(delta, "type");
      if (what === "text_delta") block.text = (block.text ?? "") + more("text");
      if (what === "thinking_delta") block.thinking = (block.thinking ?? "") + more("thinking");
      if (what === "signature_delta") block.signature = more("signature");
      if (what === "citations_delta") (block.citations ??= []).push(llmGet(delta, "citation"));
      if (what === "input_json_delta") all.inputs[i] = (all.inputs[i] ?? "") + more("partial_json");
      return what === "text_delta" ? more("text") : "";
    },
    // All of it. One that doesn't say why it stopped was cut, and says less than it used.
    whole: ({ message, blocks, inputs }) => {
      const stop = message.stop_reason ?? null;
      const content = blocks.map((block, i) => {
        if (!inputs[i]) return block;
        const input = (typeof llmExact === "function" ? llmExact : llmParse)(inputs[i]);
        if (input === undefined && stop === "tool_use") throw llmUnread("a call in the answer can't be read");
        return { ...block, input: input ?? {} };
      });
      return { ...message, content, ...(stop === null ? { usage: null } : {}) };
    },
  },
  // developers.openai.com/api/reference/resources/chat/subresources/completions/streaming-events
  openai: {
    asks: '"stream":true,"stream_options":{"include_usage":true}',
    take: (all, e) => {
      const choices = llmGet(e, "choices");
      const choice = Array.isArray(choices) ? choices[0] : undefined;
      const { tool_calls: calls, ...delta } = llmGet(choice, "delta") ?? {};
      const said = { __proto__: null, ...all.message };
      llmJoin(said, delta);
      for (const { index, function: fn, ...call } of Array.isArray(calls) ? calls : []) {
        said.tool_calls ??= [];
        // Some servers number none of them, or give two the same: one with an id of its own is
        // the next, and what follows by its number is the rest of it. Some give each part an id
        // of its own: the rest of a call has no name, and the first id is the one it keeps.
        const next = said.tool_calls.length;
        let at = index == null ? next - 1 : (all.calls.get(index) ?? index);
        const had = said.tool_calls[at]?.id;
        if (call.id && had !== call.id && (index == null || had)) {
          const same = said.tool_calls.findIndex((c) => c.id === call.id);
          if (same >= 0) at = same;
          else if (fn?.name || !had) at = next;
          else call.id = had;
        }
        if (!(Number.isSafeInteger(at) && at >= 0 && at <= next)) throw llmUnread("a call in the answer can't be read");
        all.calls.set(index, at);
        const known = (said.tool_calls[at] ??= { __proto__: null, function: { __proto__: null } });
        llmJoin(known, call);
        llmJoin(known.function, fn);
      }
      all.message = said;
      all.usage = llmGet(e, "usage") ?? all.usage;
      all.model ??= llmGet(e, "model");
      all.stop = llmGet(choice, "finish_reason") ?? all.stop;
      return typeof delta.content === "string" ? delta.content : llmText(Array.isArray(delta.content) ? delta.content : []);
    },
    whole: ({ message, usage, model, stop }) => ({ model, choices: [{ message, finish_reason: stop }], usage: stop ? usage : null }),
  },
};
// An error that came with a 200, as the answer it would have been without one. Only a provider
// that is too busy is asked again (decision 0135): of the rest it says what no wait mends, or
// nothing that says one would.
const LLM_SAYS = [[/overloaded/, 529], [/rate_limit|insufficient_quota/, 429], [/authentication|invalid_api_key/, 401], [/billing/, 402], [/permission/, 403], [/not_found/, 404], [/too_large/, 413], [/invalid_request|context_length/, 400]];
const llmBroke = (e) => {
  const [type, code] = [llmGet(e, "error", "type"), llmGet(e, "error", "code")];
  const known = LLM_SAYS.find(([kind]) => kind.test([type, code].join()))?.[1];
  const status = Number.isInteger(code) && code >= 400 && code < 600 ? code : (known ?? 500);
  return { status, headers: status === 503 || status === 529 ? [] : [["x-should-retry", "false"]], text: JSON.stringify(e) };
};
// `send`, for an answer that comes in parts. `each` is given the text of each. Put together, it
// is cleared as one sent whole is: a key in a call's arguments, say, came a few letters at a
// time, and no part of it was one.
const llmStreamed = ({ events, clear }, provider, each) => async (request) => {
  const speaks = LLM_STREAMS[provider];
  const all = { message: {}, blocks: [], inputs: [], calls: new Map() };
  let began = false;
  let instead = null;
  const got = await events({ ...request, body: `{${speaks.asks},${request.body.slice(1)}` }, (data) => {
    if (data.trim() === "[DONE]") return;
    const e = llmParse(data);
    if (e === undefined) throw llmUnread("the answer isn't in the form a model's is");
    if (llmGet(e, "type") === "error" || llmGet(e, "error") != null) {
      const broke = llmBroke(e);
      // In place of an answer, it is what a status would have said, and may be asked again.
      // In the middle of one it isn't: some of it has been read, and may have been paid for.
      if (!began) instead = broke;
      throw llmStatus(LLM_SPEAKS[provider], broke).error;
    }
    began ||= llmGet(e, "type") !== "ping";
    const text = speaks.take(all, e);
    if (text !== "") each(text);
  }).catch((e) => {
    if (instead === null) throw e;
    return instead;
  });
  return got.text === undefined ? { ...got, text: clear(JSON.stringify(speaks.whole(all))) } : got;
};
// Text on its way out, without the run's keys. One may be written over two parts, so what may
// be the start of one waits: all that follows the last character no key goes on after. That is
// a space, or any that isn't ASCII, and the end of a line, but for one that base64 or mail
// goes on after (`goesOn`). A key may have such characters in it itself, `breaks` of them, and
// then what follows that many more waits. What waits never says whether it looks like a key.
//
// Given no text, it lets the rest go. An answer that breaks off ends without what waits, which
// may be all of a key but its last letter.
const LLM_ENDS = /[\x01-\x20\x7f-\ud7ff\udc00-\uffff]/g;
const llmLetOut = ({ clear, breaks }, put) => {
  let held = "";
  // Where in it no key goes on, in order, and the text since the last of those.
  let ends = [];
  let line = "";
  return (text) => {
    if (text === undefined) return held === "" ? undefined : put(clear(held));
    let from = 0;
    for (const { 0: c, index } of text.matchAll(LLM_ENDS)) {
      line += text.slice(from, index);
      from = index + 1;
      if (c === "\n" || c === "\r") {
        // Its last characters say it, unless they are all line breaks themselves.
        if (goesOn(line.slice(-512)) ?? line.length > 512) {
          line = line.slice(-600) + c;
          continue;
        }
      }
      ends.push(held.length + from);
      line = "";
    }
    line += text.slice(from);
    held += text;
    if (ends.length === 0) return;
    const most = breaks();
    const to = ends.at(-1 - most) ?? 0;
    if (to === 0) return;
    const [now, rest] = [clear(held.slice(0, to)), held.slice(to)];
    // A key that has spaces of its own may be whole by now, and lie across this place.
    if (most > 0 && now + clear(rest) !== clear(held)) return;
    put(now);
    held = rest;
    ends = ends.filter((n) => n > to).map((n) => n - to);
  };
};
/**
 * `cairn:llm`'s functions with what a program reads an answer by as it is written: `pieces`
 * opens a place for one, `piece` waits for the next part there, and `whole` says there are no
 * more. `over` asks for real; without it `own` answers, in a test, and the text it gives comes
 * in parts all the same: a word at a time.
 */
const llmPieced = (own, hooks, over) => {
  const places = new Map();
  let last = 0;
  const asking = (how) => async (request, signal) => {
    const asked = llmParse(request);
    const n = llmGet(asked, "pieces");
    const place = places.get(n);
    if (place === undefined) return own[how](request, signal);
    const put = (piece) => {
      if (place.over) return;
      place.items.push(piece);
      place.wake();
    };
    let said = false;
    const text = (Text) => {
      said = true;
      if (Text !== "") put({ Text, Tool: undefined });
    };
    const ctx = hooks.context();
    const { talk } = ctx;
    // What nobody will read isn't kept. Whoever reads it may leave while a tool runs, or while
    // someone is asked whether it may, so it goes with the task that asks.
    ctx.left = () => places.delete(n);
    // What the model asks for next is part of the answer too.
    if (how === "step") talk.asks = (Tool) => put({ Text: undefined, Tool });
    let out = null;
    const model = over && llmModels(hooks.llm).get(asked.model);
    const by = model
      ? over((wire) => {
          out = llmLetOut(wire, text);
          return { send: llmStreamed(wire, model.provider, out) };
        })
      : own;
    const got = await by[how](request, signal);
    out?.();
    if (!said) {
      // A server that sent it whole all the same, or a test.
      const { text: whole, raw } = how === "step" ? llmParse(got) : { text: got };
      const turn = raw ? llmParse(raw) : null;
      const said = whole || (typeof turn?.content === "string" ? turn.content : llmText([turn?.content ?? turn ?? []].flat()));
      for (const word of said.match(/\s*\S+(?:\s+$)?|^\s+$/g) ?? []) text(word);
    }
    return got;
  };
  return {
    __proto__: null,
    ...own,
    ask: asking("ask"),
    step: asking("step"),
    tool: (name, changes, ended) => {
      if (ended === "") hooks.context().talk.asks?.(name);
      own.tool(name, changes, ended);
    },
    pieces: () => {
      places.set(++last, { items: [], over: false, wake: () => {}, read: () => {} });
      return last;
    },
    piece: async (n, signal) => {
      const place = places.get(n);
      if (place === undefined) return undefined;
      while (place.items.length === 0 && !place.over && !signal.aborted) {
        await new Promise((resolve) => {
          place.wake = resolve;
          signal.addEventListener("abort", resolve, { once: true });
        });
      }
      if (place.items.length > 0 && !signal.aborted) return place.items.shift();
      place.read();
      return undefined;
    },
    // Waits until they have been read, or whoever read them has left: the task that asked goes
    // with that, and they with it.
    whole: async (n, signal) => {
      const place = places.get(n);
      if (place === undefined) return;
      place.over = true;
      place.wake();
      await new Promise((resolve) => {
        place.read = resolve;
        signal.addEventListener("abort", resolve, { once: true });
        if (signal.aborted) resolve();
      });
      // A question refused before anyone was asked has no task to go with.
      places.delete(n);
    },
  };
};
// @end llm-pieces

// @region llm-used: only in a program that asks what its questions cost (decision 0135).
// What each request, or the run, has used of its models, by the context of the task that asks.
const llmCounted = (hooks) => {
  const all = new WeakMap();
  const mine = () => {
    const { root } = hooks.context();
    if (!all.has(root)) all.set(root, { calls: 0, tokens: 0, dollars: 0, open: new Set() });
    return all.get(root);
  };
  return {
    ...hooks,
    used: () => {
      const { calls, tokens, dollars, open } = mine();
      // One under way has been asked, and what it comes to nobody knows yet.
      const asked = llmSum([...open].map((line) => line.tries));
      return { Calls: calls + asked, Tokens: BigInt(tokens), Dollars: asked > 0 ? undefined : (dollars ?? undefined) };
    },
    call: async (line, signal, job, by) => {
      const to = mine();
      to.open.add(line);
      try {
        return await (hooks.call ? hooks.call(line, signal, job, by) : job());
      } finally {
        to.open.delete(line);
        to.calls += line.tries;
        to.tokens += llmSum(LLM_KINDS.map((k) => line[k] ?? 0));
        // What isn't known of one isn't known of all of them.
        to.dollars = line.tries === 0 ? to.dollars : line.cost == null || to.dollars === null ? null : to.dollars + line.cost;
      }
    },
  };
};
// @end llm-used

/**
 * The run's secrets with each model's key among them, by where it may go: what every answer
 * the program is given is cleared of, `cairn:http`'s too (decision 0111). It is never what
 * the program may name.
 */
export const llmHides = (llm, given) => {
  const secrets = new Map(given);
  for (const m of llmModels(llm).values()) {
    if (m.key === undefined || given.has(m.key)) continue;
    const to = secrets.get(m.key)?.hosts ?? [];
    secrets.set(m.key, { hosts: [...to, new URL(m.url).host], header: "authorization", value: undefined });
  }
  return secrets;
};

/**
 * `key` and `send` over the loader's own functions, so that a question goes out under the
 * rules every request does (decision 0100): the address checked as the connection is made,
 * a size and a time limit, and the answer cleared of every key the run holds, however it is
 * written. `given` is the run's `{ llm, secrets, settings }`; `http` is the loader's
 * `{ httpGet, netRule, keysFor, secretText, keyForms, hideText }`.
 *
 * A model's key is known here and to whatever clears answers, and isn't one of the run's
 * secrets by being named for a model: `Env.Secret` would then hand it to the program.
 */
export const llmWire = ({ httpGet, netRule, keysFor, secretText, keyForms, hideText }, given) => {
  const models = [...llmModels(given.llm).values()];
  const secrets = llmHides(given.llm, given.secrets);
  // Any public address, though only the models' own are ever asked for. One on this machine
  // or a private network only where the host wrote it itself, as `Net(localhost:11434)` does
  // for a program.
  const policy = {
    open: true,
    rules: models.filter((m) => m.named).map((m) => netRule(new URL(m.url).host)).filter((r) => r !== null),
    secrets,
    settings: given.settings,
    agents: { __proto__: null },
    forms: new Map(),
  };
  policy.hiding = policy;
  const held = () => new Set([...secrets.keys()].flatMap((name) => [...keyForms(policy, name)]));
  return {
    __proto__: null,
    // A key the host also named as a secret goes only to the hosts it named there.
    key: (name, url) => (keysFor(policy, new URL(url)).includes(name) ? secretText(policy, name) : undefined),
    // The answer was cleared as it came. This is for the text it became once it was read: its
    // parts are joined, and a key may be written over two of them, or in JSON the program
    // reads next, so it is looked for again, in every spelling the loader knows.
    clear: (text) => hideText(text, held()),
    // @region llm-pieces-wire: left out with the llm-pieces region.
    // The most spaces, and characters that aren't ASCII, that one of the keys has: none, or
    // that many rounded up, since how long text waits tells it.
    breaks: () => {
      const most = Math.max(0, ...needlesOf(held()).needles.map((key) => key.match(/[^\x21-\x7e]/g)?.length ?? 0));
      return most === 0 ? 0 : 2 ** Math.ceil(Math.log2(most));
    },
    // The same question, whose answer comes in parts: `each` is given the data of each event.
    // One that isn't sent so is given whole, as `text`.
    events: async ({ url, headers, body, timeoutMs, maxBytes, signal, ctx }, each) => {
      let reached;
      try {
        reached = await httpReach(policy, "POST", url, headers.map(([n]) => n), headers.map(([, v]) => v), [], body, undefined, "", timeoutMs, 0, signal ?? new AbortController().signal, ctx);
      } catch (e) {
        if (e instanceof Error && e.name === "Refused" && !e.sent) e.unsent = true;
        throw e;
      }
      const { response, controller, hide, refresh, timedOut, settle } = reached;
      const parts = response.status === 200 && /^text\/event-stream\b/i.test((response.headers.get("content-type") ?? "").trim());
      let data = [];
      let rest = "";
      let size = 0;
      const line = (text) => {
        if (/^data(?::|$)/.test(text)) data.push(text.slice(5).replace(/^ /, ""));
        if (text !== "" || data.length === 0) return;
        const event = data.join("\n");
        data = [];
        each(event);
      };
      try {
        const own = response.body?.getReader();
        const reader = secrets.size === 0 ? own : hideReader(own, hide, { whole: !parts, events: parts, heard: refresh });
        const decoder = new TextDecoder();
        let more = [];
        for (; reader; ) {
          const { done, value } = await reader.read();
          if (done) break;
          size += value.length;
          // Each token of it comes in an event of its own, of a hundred bytes or two.
          if (size > maxBytes * 8) throw httpFail("TooLarge", "");
          const text = decoder.decode(value, { stream: true });
          if (!parts || !/[\r\n]/.test(text)) {
            more.push(text);
            continue;
          }
          const lines = (rest + more.join("") + text).split(/\r\n|\n|\r(?!$)/);
          more = [];
          rest = lines.pop();
          lines.forEach(line);
        }
        rest += more.join("");
      } catch (e) {
        controller.abort();
        if (e instanceof Error && e.name === "TooLarge") throw e;
        // The adapter's own reason, or none that says more than that the answer ended.
        if (e instanceof Error && e.message.startsWith("{")) throw Object.assign(new Error("said"), { said: e });
        throw httpFail(timedOut() ? "TimedOut" : "Unreachable", "");
      } finally {
        settle();
      }
      const head = httpHeaders(reached);
      return { status: response.status, headers: head.names.map((n, i) => [n, head.values[i]]), text: parts ? undefined : rest };
    },
    // @end llm-pieces-wire
    send: async ({ url, headers, body, timeoutMs, maxBytes, signal, ctx }) => {
      let got;
      try {
        got = await httpGet(policy, "POST", url, headers.map(([n]) => n), headers.map(([, v]) => v), [], body, undefined, "", timeoutMs, maxBytes, 0, signal ?? new AbortController().signal, ctx);
      } catch (e) {
        // The loader says so itself where no connection was made.
        if (e instanceof Error && e.name === "Refused" && !e.sent) e.unsent = true;
        throw e;
      }
      return { status: got.Code, headers: got.HeaderNames.map((n, i) => [n, got.HeaderValues[i]]), text: got.Raw === undefined ? got.Content : new TextDecoder().decode(got.Raw) };
    },
  };
};

export const OWN_LLM = { __proto__: null, needs: "Llm", exports: (hooks) => makeLlm(hooks) };

// --- Joined to the loader -----------------------------------------------------------
//
// From here on the names are the loader's: this file is read into it where `loader.mjs`
// says `@join llm`, so nothing imports it alone.

// `cairn:llm`, as the program's `extern` finds it.
OWN_MODULES["cairn:llm"] = {
  __proto__: null,
  needs: "Llm",
  exports: (hooks) => {
    let own = null;
    // @region llm-used-own: left out with the llm-used region.
    hooks = llmCounted(hooks);
    // @end llm-used-own
    // `Llm` is every model the run has, and `Llm(fast)` that one.
    const granted = (capability) => hooks.grants.includes("Llm") || hooks.grants.includes(capability);
    const over = (more) => {
      const wire = llmWire({ httpGet, netRule, keysFor, secretText, keyForms, hideText }, hooks);
      return OWN_LLM.exports({ ...hooks, granted, ...wire, ...(typeof more === "function" ? more(wire) : more) });
    };
    // @region llm-test: in no program's loader, only where `cairn test` runs.
    // A test with a recording is answered from it (decision 0115, `recordings.mjs`), and one
    // without never asks: it stops, and nothing is spent.
    if (typeof hooks.asks === "function") {
      const [answers, loop] = [hooks.asks(llmKit(hooks, over)), llmLoop(hooks)];
      const tool = (name, changes, ended) => {
        if (ended === "") answers.ran?.(name);
        loop.tool(name, changes, ended);
      };
      own = { __proto__: null, ...answers, ...loop, tool };
    } else if (hooks.llm === "test") {
      throw new CairnHostError("a test never asks a model, and this one names no recording to answer from: put `[Replay(\"recordings/name.jsonl\")]` before the test, then run `cairn test --record` once, or write the answer in that file by hand");
    }
    // @end llm-test
    const asked = own ?? over({});
    // @region llm-used-gives: left out with the llm-used region.
    asked.used = hooks.used;
    // @end llm-used-gives
    // @region llm-pieces-own: left out with the llm-pieces region.
    return llmPieced(asked, hooks, own === null ? over : null);
    // @end llm-pieces-own
    return asked;
  },
};
// @region limits-llm: left out with the limits region.
// A package asks the models that its line allows (decision 0146), of those the run may.
HOLDS["cairn:llm"] = (m, limit) => {
  const asks = (f) => async (request, signal) => {
    const name = llmGet(llmParse(request), "model");
    if (!held(limit, "Llm", (n) => n === name)) throw llmTurnedDown(heldBack(limit, "ask", name, "Llm"));
    return f(request, signal);
  };
  return { ...m, ask: asks(m.ask), step: m.step && asks(m.step) };
};
// @end limits-llm
// @region llm-kit: what `recordings.mjs` is written over, left out with `llm-test`.
const llmKit = (hooks, over) => ({
  __proto__: null,
  once: LLM_ONCE,
  steps: LLM_STEPS,
  seen: llmSeen,
  limits: (models) => llmLimits(models, null),
  failure: llmFail,
  // Why a model can't be asked from here, if it can't: it isn't named, or its key isn't set.
  unready: (models, name) => {
    const one = Object.create(null);
    if (hasOwn(models, name)) one[name] = models[name];
    return llmUnready(one, ["Llm"], ["Llm"]);
  },
  cost: llmCost,
  // A real question, counted by these limits. `told` is given what it cost, where that is
  // known, the tokens its answer was said to take, of each of `LLM_KINDS`, and what the
  // provider calls the model that answered.
  real: (limits, told) =>
    over(({ send }) => ({
      limits,
      send: async (request) => {
        const got = await send(request);
        try {
          const { model } = JSON.parse(got.text);
          if (typeof model === "string" && /^[\w.:/@-]{1,100}$/.test(model)) told.by = model;
        } catch {
          // An answer that isn't JSON names nobody.
        }
        return got;
      },
      call: async (line, signal, job, by) => {
        try {
          return await (hooks.call ? hooks.call(line, signal, job, by) : job());
        } finally {
          told.cost = line.cost;
          told.used = LLM_KINDS.map((k) => line[k] ?? 0);
        }
      },
    })),
  // Whether a text holds one of the run's keys.
  holds: (text) => {
    const secrets = llmHides(hooks.llm, hooks.secrets);
    return [...secrets.keys()].some((name) => {
      const key = secretText({ secrets, settings: hooks.settings }, name)?.trim();
      return key !== undefined && key.length >= 8 && text.includes(key);
    });
  },
  // Ends the test where it stands, whatever it would do with an error.
  stop: (message) => {
    queueMicrotask(() => {
      try {
        hooks.panic(message);
      } catch (e) {
        hooks.broke(e);
      }
    });
    return new Promise(() => {});
  },
});
// @end llm-kit

/**
 * What a command says instead of running a program that couldn't ask, or null: of the models
 * it may ask, one whose key isn't there would fail only when it was asked.
 */
const llmUnready = (llm, grants, uses) => {
  if (!uses.includes("Llm")) return null;
  const models = llmModels(llm);
  const example = "anthropic/claude-haiku-5-5 key ANTHROPIC_API_KEY";
  if (models.size === 0) {
    return `error: this program asks a model, and this run names none\nhelp: name one: \`--model "fast=${example}"\`, or in a project, \`[llm.fast]\` in \`cairn.toml\``;
  }
  for (const grant of grants) {
    const name = /^Llm\((.*)\)$/.exec(grant)?.[1];
    if (name !== undefined && !models.has(name)) {
      return `error: this run grants \`${grant}\` and names no model \`${name}\`: it has \`${[...models.keys()].join("`, `")}\``;
    }
  }
  for (const { name, key } of models.values()) {
    if (key === undefined || !(grants.includes("Llm") || grants.includes(`Llm(${name})`))) continue;
    if ((hostEnv(key) ?? "").trim() === "") {
      return `error: \`${key}\` isn't set where this command runs, and the model \`${name}\` is asked with it\nhelp: \`export ${key}=...\` first (in PowerShell, \`$env:${key} = "..."\`)`;
    }
  }
  return null;
};
// @end llm
