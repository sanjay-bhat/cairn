// A model's answers, kept in a file and given back to a test (decision 0115). `cairn test`
// reads this into its runner when a test has `[Replay("recordings/route.jsonl")]`, so the
// native command and npm's do the same.
//
// The file is JSON, one object to a line, each a question and what came of it:
//
//   {"test","model","from","system","prompt","schema","maxTokens","tokens","answer"}
//
// A question is `model`, `system`, `prompt`, `schema` and `maxTokens`. The first line a test
// hasn't used yet that fits its question answers it; what a line leaves out it doesn't ask
// about, so a person can write one with a prompt and an answer alone. `from` is the model
// that answered, and only a line a model answered has it: a line without is a person's, and
// no recording changes it. A key this file doesn't know is passed over, since a later
// `0.1.x` may write one, and every `0.1.x` reads what an older one wrote.
//
// An agent's question has more (decision 0125): `step`, how many it asked before this one,
// `tools`, a hash of what it may call, `given`, what its last calls came to, each
// `{"tool","gave"}` or `{"tool","failed"}`, and `before`, a hash of all that was said before
// those. In a conversation (decision 0126) the prompt is the newest question, and `before`
// holds the ones before it. What came of it can be calls instead:
//
//   "calls": [{"tool":"GetOrder","input":{"id":"A-1"}}]
//
// Arguments that aren't JSON, which a model can write, are `wrote`, a text, and no `input`.
// A model's own have an `id` too, and `turn` beside them, the whole of what it wrote, which
// its provider wants back as it was, as an answer in a conversation has. The tools themselves
// are run, not read from here.
//
// An eval's lines (decision 0134) say the day they are from, `on`, and which row they answered,
// `row`, a hash of what it held, with `by`, the name the provider gave the model, and `cost`,
// in dollars, where they are known. The first of a row's says what the row was worth then,
// `worth`, which the next recording is compared with.
//
// A web request's line (decision 0152) has `request` in place of a prompt, with `sent`, its
// body, and `with`, its headers, and what came of it is a `status`, `headers` and a `body`, or
// an `error`:
//
//   {"request":"GET https://api.example.com/orders/7","status":200,"body":{"id":7}}
//
// `cut` says that the answer broke off after what is there. In a line that was recorded `from`
// is the host that answered.
import * as recFs from "node:fs";
import * as recPath from "node:path";
import { createHash as recHash } from "node:crypto";

const REC_VERSION = 3;
// An agent's lines are the second version's: what reads only the first says so, and doesn't
// say that a line of them is wrong.
const recHead = (lines) => JSON.stringify({ cairn: "recording", version: lines.some((l) => l.came !== undefined) ? 3 : lines.some((l) => l.calls !== undefined || l.asked.step !== undefined) ? 2 : 1 });
// What each of `ModelError`'s cases carries, as the host says it: a kind of value for each.
const REC_ERRORS = {
  __proto__: null,
  Refused: { why: "text" },
  CutOff: { maxTokens: "number" },
  Mismatch: { path: "text", wanted: "text", found: "text" },
  TooLong: { why: "text" },
  Busy: { retryAfterMs: "number or null" },
  BudgetExceeded: { budget: "text" },
  Rejected: { status: "number", message: "text" },
  TimedOut: { afterMs: "number" },
  Unreachable: { why: "text" },
};
// What a model itself said, which it would say again. The rest is about the day it was
// asked, and a test that kept one would fail for good.
const REC_KEPT = ["Refused", "CutOff", "Mismatch", "TooLong"];
const REC_ASKED = { __proto__: null, model: "the model's name", system: "the system text", prompt: "the prompt", schema: "the type asked for", maxTokens: "`maxTokens`", step: "the step", tools: "the tools", given: "what the tools gave", request: "the request", sent: "what was sent", with: "its headers", before: "what came before that" };

// A request's body, or an answer's, as its line holds it: JSON as JSON, for a person to read,
// other text as text, and what isn't text in base64.
// With `exact`, JSON only where it is written as it would be written here: a program may take
// the hash of an answer.
const recBody = (body, exact = false) => {
  if (body === undefined || body.length === 0) return undefined;
  let text = body;
  if (typeof body !== "string") {
    try {
      text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(body);
    } catch {
      return { base64: Buffer.from(body).toString("base64") };
    }
  }
  const value = recAnswer(text, {});
  if (exact && typeof value !== "string" && JSON.stringify(value) !== text) return text;
  return recIsObject(value) && Object.hasOwn(value, "base64") ? text : value;
};
const recBytes = (body) => {
  if (body === undefined) return new Uint8Array(0);
  if (recIsObject(body) && Object.keys(body).join() === "base64" && typeof body.base64 === "string") return new Uint8Array(Buffer.from(body.base64, "base64"));
  return new TextEncoder().encode(typeof body === "string" ? body : JSON.stringify(body));
};
// An answer's headers that are of that day, or of that connection, and those that hold a key.
const REC_LEAVES = ["set-cookie", "date", "age", "content-length", "content-encoding", "transfer-encoding", "connection", "keep-alive"];
// Names a service gives what is as good as a password.
const REC_KEYS = /^(?:.*(?:token|secret|password|passwd|api[-_]?key|access[-_]?key|private[-_]?key|credential|authorization|signature).*|jwt|session|sig)$/i;
// The same in an address, or in a form: `a=1&token=...`.
const recKeyInQuery = (text) => {
  if (!/^[^\s=&]+=[^\s&]*(?:&[^\s=&]+=[^\s&]*)*$/.test(text)) return undefined;
  return recKeyIn(Object.fromEntries(new URLSearchParams(text)));
};
const recKeyInUrl = (url) => (url.includes("?") ? recKeyInQuery(url.slice(url.indexOf("?") + 1).split("#")[0]) : undefined);
const recKeyIn = (value) => {
  if (Array.isArray(value)) return value.map(recKeyIn).find((k) => k !== undefined);
  if (!recIsObject(value)) return undefined;
  for (const [k, v] of Object.entries(value)) {
    if (REC_KEYS.test(k) && typeof v === "string" && v.length >= 8) return k;
    const within = recKeyIn(v);
    if (within !== undefined) return within;
  }
  return undefined;
};

// JSON whose numbers keep every digit: a `long` is more than JavaScript's numbers hold.
const recParse = (text) =>
  JSON.parse(text, (_, value, context) => (typeof value === "number" && String(value) !== context.source ? JSON.rawJSON(context.source) : value));
const recIsObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v) && !JSON.isRawJSON(v);
const recWhole = (v) => Number.isSafeInteger(v) && v >= 0;

// A schema by its hash, with every object's keys in order: a compiler that writes them in
// another order asks the same.
const recSorted = (v) =>
  Array.isArray(v) ? v.map(recSorted) : recIsObject(v) ? Object.fromEntries(Object.keys(v).sort().map((k) => [k, recSorted(v[k])])) : v;
const recSchema = (schema) => (schema === null ? null : `sha256:${recHash("sha256").update(JSON.stringify(recSorted(schema))).digest("hex").slice(0, 16)}`);

// What an agent's last calls came to, as its line holds it: a tool gives JSON, or an error's
// text. Two are the same whatever the order of their keys.
const recGiven = (said) =>
  said?.map(({ tool, text, failed }) => {
    if (failed) return { tool, failed: text };
    try {
      return { tool, gave: recParse(text) };
    } catch {
      return { tool, gave: text };
    }
  });
const recKey = (given) => (given === undefined ? undefined : JSON.stringify(recSorted(given)));
// All an agent's question says of the steps before it but what the last calls gave, which is
// `given`: with that alone, an answer would outlive a tool that gave something else earlier.
const recBefore = (steps, first) => {
  if (steps.length === 0) return undefined;
  const said = steps.map(({ user, raw, said }, i) => (user != null ? user : [raw ?? null, i + 1 < steps.length ? recGiven(said) : null]));
  return recSchema(steps.some((s) => s.user != null) ? [first, ...said] : said);
};
// A call's arguments as its line holds them.
const recInput = (input) => {
  try {
    const value = recParse(input);
    JSON.stringify(value);
    return { input: value };
  } catch {
    return { wrote: input };
  }
};

// An answer as its line holds it: JSON as JSON, for a person to read, where reading it back
// gives the same, and otherwise its text.
const recAnswer = (text, schema) => {
  if (schema === null) return text;
  try {
    const value = recParse(text);
    const packed = text.replace(/"(?:[^"\\]|\\.)*"|\s+/g, (m) => (m[0] === '"' ? JSON.stringify(JSON.parse(m)) : ""));
    return typeof value !== "string" && JSON.stringify(value) === packed ? value : text;
  } catch {
    return text;
  }
};

// A web request's line: what it asks, and what came of it.
const REC_WEB = ["test", "from", "request", "sent", "with", "status", "headers", "body", "cut", "error"];
const recWeb = (own, line, whole) => {
  const text = own("request");
  const said = typeof text === "string" ? /^([A-Za-z]+) (https?:\/\/\S+)$/.exec(text) : null;
  let at = null;
  try {
    at = said && new URL(said[2]);
  } catch {}
  if (at === null) throw new Error("`request` is a method and a whole address: `GET https://api.example.com/orders/7`");
  // A misspelt `cut` would be a test of something else.
  const odd = Object.keys(whole).find((key) => !REC_WEB.includes(key));
  if (odd !== undefined) throw new Error(`a request's line has no \`${odd}\`: it may have ${recList(REC_WEB.slice(2).map((key) => `\`${key}\``))}`);
  line.asked = { request: `${said[1].toUpperCase()} ${at.origin}${at.pathname}${at.search}` };
  const texts = (key) => {
    const value = own(key);
    if (value === undefined) return undefined;
    if (!recIsObject(value) || !Object.values(value).every((v) => typeof v === "string")) throw new Error(`\`${key}\` is an object of texts: \`{"content-type": "application/json"}\``);
    return Object.fromEntries(Object.entries(value).map(([k, v]) => [k.toLowerCase(), v]));
  };
  // One that was recorded says all of what was sent, with nothing for nothing. A person's asks
  // only for what it has.
  const recorded = line.from !== undefined;
  const sent = own("sent") === "" ? null : own("sent");
  if (recorded || sent !== undefined) line.asked.sent = recKey(sent ?? null);
  const head = texts("with");
  if (recorded || head !== undefined) line.asked.with = recKey(head ?? {});
  // A person's names those it is about, and no other.
  if (!recorded) line.heads = head;
  const [status, error, body, cut] = [own("status"), own("error"), own("body"), own("cut")];
  if (error !== undefined) {
    const kind = recIsObject(error) && Object.hasOwn(error, "kind") ? error.kind : undefined;
    if (kind !== "TimedOut" && kind !== "Unreachable") throw new Error("a request's `error` is `{\"kind\": \"TimedOut\"}` or `{\"kind\": \"Unreachable\", \"why\": \"...\"}`; a service that says no answers with a `status`");
    if (status !== undefined || body !== undefined) throw new Error("a request has an answer or an `error`, and one of them only");
    const why = Object.hasOwn(error, "why") ? error.why : "the connection was refused";
    if (typeof why !== "string") throw new Error("the error's `why` is text");
    line.came = { error: kind, why };
    return line;
  }
  if (status === undefined && body === undefined) throw new Error("a request's line says what came of it: a `status`, a `body`, or an `error`");
  if (status !== undefined && !(Number.isInteger(status) && status >= 200 && status <= 599)) throw new Error("`status` is a whole number from 200 to 599");
  if (cut !== undefined && typeof cut !== "boolean") throw new Error("`cut` is `true` where the answer breaks off after its `body`");
  const headers = texts("headers") ?? {};
  try {
    new Headers(headers);
  } catch {
    throw new Error("`headers` has a name or a value that HTTP doesn't allow");
  }
  if (body !== undefined && !recorded) headers["content-type"] ??= typeof body === "string" ? "text/plain; charset=utf-8" : recIsObject(body) && Object.hasOwn(body, "base64") ? "application/octet-stream" : "application/json";
  line.came = { status: status ?? 200, headers: Object.entries(headers), bytes: recBytes(body), cut: cut === true };
  return line;
};

// One line, or a thrown `Error` that says what is wrong with it.
const recLine = (raw) => {
  let from;
  try {
    from = recParse(raw);
  } catch {
    throw new Error("this isn't JSON: each line is one object, all on that line");
  }
  if (!recIsObject(from)) throw new Error("each line is one object, like `{\"prompt\": \"...\", \"answer\": \"...\"}`");
  const own = (key) => (Object.hasOwn(from, key) ? from[key] : undefined);
  const line = { raw, asked: {}, test: own("test"), from: own("from"), tokens: own("tokens") ?? 0, used: false, fresh: false, filed: undefined };
  for (const [key, kind] of [["on", "string"], ["row", "string"], ["by", "string"], ["worth", "number"], ["cost", "number"]]) if (typeof own(key) === kind) line[key] = own(key);
  for (const key of ["test", "from", "model", "system", "prompt", "tools", "before"]) {
    if (own(key) !== undefined && typeof own(key) !== "string") throw new Error(`\`${key}\` is text`);
  }
  if (own("request") !== undefined) return recWeb(own, line, from);
  if (own("schema") !== undefined && own("schema") !== null && typeof own("schema") !== "string") throw new Error("`schema` is the text a recording wrote there, or null; a line of your own can leave it out");
  if (own("maxTokens") !== undefined && !recWhole(own("maxTokens"))) throw new Error("`maxTokens` is a whole number");
  if (!recWhole(line.tokens)) throw new Error("`tokens` is a whole number");
  if (own("step") !== undefined && !recWhole(own("step"))) throw new Error("`step` is a whole number: how many questions the agent asked before this one");
  if (own("given") !== undefined && !Array.isArray(own("given"))) throw new Error("`given` is a list of what the last calls came to: `[{\"tool\": \"GetOrder\", \"gave\": ...}]`");
  for (const key of Object.keys(REC_ASKED)) if (own(key) !== undefined && !["sent", "with"].includes(key)) line.asked[key] = key === "given" ? recKey(own(key)) : own(key);
  line.turn = own("turn") === undefined ? "" : JSON.stringify(own("turn"));
  const [answer, error, calls] = [own("answer"), own("error"), own("calls")];
  if ([answer, error, calls].filter((v) => v !== undefined).length !== 1) throw new Error("a line has an `answer` or an `error`, or an agent's `calls`, and one of them only");
  if (calls !== undefined) {
    const has = (c, key) => Object.hasOwn(c, key);
    const fits = (c) => recIsObject(c) && has(c, "tool") && typeof c.tool === "string" && has(c, "input") !== has(c, "wrote") && ["id", "wrote"].every((key) => !has(c, key) || typeof c[key] === "string");
    if (!Array.isArray(calls) || calls.length === 0 || !calls.every(fits)) throw new Error("`calls` is a list of what the model asks to be called: `[{\"tool\": \"GetOrder\", \"input\": {\"id\": \"A-1\"}}]`");
    line.calls = calls.map((c, i) => ({ id: Object.hasOwn(c, "id") ? c.id : `call-${i + 1}`, name: c.tool, input: Object.hasOwn(c, "wrote") ? c.wrote : JSON.stringify(c.input) }));
    return line;
  }
  if (error === undefined) {
    line.answer = typeof answer === "string" ? answer : JSON.stringify(answer);
    return line;
  }
  const kinds = Object.keys(REC_ERRORS);
  // `Spent` is what a `0.1.x` called it.
  const said = recIsObject(error) && Object.hasOwn(error, "kind") ? error.kind : undefined;
  const kind = said === "Spent" ? "BudgetExceeded" : said;
  if (!kinds.includes(kind)) throw new Error(`an \`error\` says its \`kind\`, one of ${kinds.join(", ")}: \`{"kind": "Busy", "retryAfterMs": 2000}\``);
  const carries = {};
  for (const [key, wanted] of Object.entries(REC_ERRORS[kind])) {
    const value = Object.hasOwn(error, key) ? error[key] : undefined;
    const fits = wanted === "text" ? typeof value === "string" : recWhole(value) || (value === null && wanted !== "number");
    if (!fits) throw new Error(`the error \`${kind}\` needs \`${key}\`, ${wanted === "text" ? "text" : `a whole ${wanted}`}`);
    carries[key] = value;
  }
  line.error = { kind, carries };
  return line;
};

// The lines of a recording, each with its number, or a thrown `Error` with the file's name
// and the line's.
const recRead = (shown, text) => {
  const lines = [];
  let first = true;
  for (const [i, whole] of text.replace(/^\ufeff/, "").split("\n").entries()) {
    const raw = whole.trim();
    if (raw === "") continue;
    try {
      if (first) {
        first = false;
        let head;
        try {
          head = JSON.parse(raw);
        } catch {}
        if (recIsObject(head) && Object.hasOwn(head, "cairn") && Object.hasOwn(head, "version")) {
          if (!recWhole(head.version) || head.version < 1) throw new Error("`version` is a whole number from 1");
          if (head.version > REC_VERSION) throw new Error(`a later Cairn wrote this (version ${head.version}, and this one reads ${REC_VERSION}): update Cairn`);
          continue;
        }
      }
      lines.push({ ...recLine(raw), n: i + 1, filed: raw });
    } catch (e) {
      throw new Error(`${shown}:${i + 1}: ${e.message}`);
    }
  }
  return lines;
};

// What a line asks that `asked` doesn't. A line a model answered says whether an agent asked,
// by its `step`; a person's may leave that out, as it may the rest.
const recChanged = (line, asked) => {
  const heads = () => {
    const has = JSON.parse(asked.with);
    return Object.entries(line.heads).every(([name, value]) => Object.hasOwn(has, name) && has[name] === value);
  };
  const said = Object.keys(line.asked).filter((key) => (key === "with" && line.heads !== undefined && asked.with !== undefined ? !heads() : line.asked[key] !== asked[key]));
  if (line.from !== undefined && line.asked.step === undefined && asked.step !== undefined) said.push("step");
  // An agent's last answer is kept without the turn it came in, which a conversation goes on
  // from.
  if (line.from !== undefined && line.answer !== undefined && line.turn === "" && asked.kept) said.push("kept");
  return said;
};
// Whether a line is of the kind that is asked: a web request's, or a model's.
const recKin = (line, asked) => (line.came === undefined) === (asked.request === undefined);
const recFits = (line, asked) =>
  recKin(line, asked) &&
  // What mostly tells two apart, first: a file may hold thousands.
  (line.asked.prompt === undefined || line.asked.prompt === asked.prompt) && (line.calls === undefined || asked.step !== undefined) && recChanged(line, asked).length === 0;
const recSame = (a, b) => Object.keys(REC_ASKED).every((key) => a.asked[key] === b.asked[key]);
const recList = (parts) => (parts.length < 2 ? parts.join("") : `${parts.slice(0, -1).join(", ")} and ${parts.at(-1)}`);
// Dollars as `evals.rs` says them: to the cent, or finer where that would hide what they are.
const recDollars = (d) => `$${d.toFixed(d >= 0.995 || Math.abs(d * 100 - Math.round(d * 100)) < 1e-9 ? 2 : 4)}`;
const recCount = (n, word) => `${n} ${word}${n === 1 ? "" : "s"}`;
// A piece of a text on one line, with nothing in it that can't be seen.
const recPiece = (text, from = 0, most = 60) => {
  const piece = text.slice(from, from + most).replace(/\s+/g, " ").replace(/[\u0000-\u001f\u007f-\u009f\u200b-\u200f\u2028-\u202e\u2060-\u2069\ufeff]/g, "");
  return `${from > 0 ? "..." : ""}${piece}${from + most < text.length ? "..." : ""}`;
};

/**
 * Where a recording, or a dataset (`kind` is `.csv`), is once every link on the way is
 * followed, or a thrown `Error` where that leads out of the project. The file, or its folder,
 * may not be there yet.
 */
const recPlace = (root, file, shown, kind = ".jsonl") => {
  const outside = new Error(`${shown} is a link that leads out of the project, or to another kind of file: what a test is answered from, and what an eval reads, is inside it`);
  const top = recFs.realpathSync(recPath.resolve(root));
  const under = (path) => {
    const r = recPath.relative(top, path);
    return r !== ".." && !r.startsWith(`..${recPath.sep}`) && !recPath.isAbsolute(r);
  };
  const missing = [];
  let again = 0;
  let at = recPath.join(top, ...file.split("/"));
  for (;;) {
    let real;
    try {
      real = recFs.realpathSync(at);
    } catch (e) {
      const there = recFs.lstatSync(at, { throwIfNoEntry: false });
      // Not there a moment ago, and there now: another command that records has just made it.
      if (e.code === "ENOENT" && there?.isSymbolicLink() === false && again++ < 100) continue;
      // A link to nothing isn't a file that isn't there: writing it would follow the link.
      if (there !== undefined) throw e.code === "ENOENT" ? outside : e;
      missing.unshift(recPath.basename(at));
      at = recPath.dirname(at);
      continue;
    }
    // A link in the project may lead to another recording in it, and to no other file.
    if (!under(real) || (missing.length === 0 && !real.endsWith(kind))) throw outside;
    if (missing.length > 0 && !recFs.statSync(real).isDirectory()) throw new Error(`${shown} can't be there: a file stands where its folder would`);
    return { real: recPath.join(real, ...missing), folder: missing.length === 0 ? recPath.dirname(real) : real };
  }
};

// Runs `job` while this command alone writes `path`. Two that record in one file would else
// both read it, and the second to write would take out what the first had just paid for. The
// file beside it that says so is there for as long as a write takes; one left by a command
// that was stopped in the middle is taken over once it has stood still for `REC_STILL`.
const REC_STILL = 5_000;
const recAlone = (path, job) => {
  const lock = `${path}.lock`;
  const mine = `${process.pid} ${performance.timeOrigin} ${Math.random()}`;
  const said = () => {
    try {
      return recFs.readFileSync(lock, "utf8");
    } catch {
      return null;
    }
  };
  let theirs = null;
  let since = 0;
  for (;;) {
    try {
      recFs.writeFileSync(lock, mine, { flag: "wx" });
      break;
    } catch (e) {
      // Windows says a file that is just being taken away may not be opened.
      if (e.code !== "EEXIST" && !(process.platform === "win32" && ["EPERM", "EACCES", "EBUSY"].includes(e.code))) throw e;
      const now = said();
      if (now !== theirs || since === 0) [theirs, since] = [now, performance.now()];
      else if (performance.now() - since > REC_STILL) {
        if (now === null) throw e;
        recFs.rmSync(lock, { force: true });
        since = 0;
      }
    }
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 5 + Math.random() * 10);
  }
  try {
    return job();
  } finally {
    if (said() === mine) recFs.rmSync(lock, { force: true });
  }
};

// Which writing of a file this is, so that one that nobody else has touched isn't read again.
const recMark = (path) => {
  const s = recFs.statSync(path, { bigint: true, throwIfNoEntry: false });
  return s === undefined ? "none" : `${s.ino} ${s.size} ${s.mtimeNs}`;
};
// How long an eval's answers may stand at the end of the file, before it is written again
// with each in its place.
const REC_WHOLE = 5_000;

// Thrown where a question can't be answered or recorded: the test ends there, whatever the
// program would do with an error.
class RecStop extends Error {}
// What stands for a secret of the project's in a test that sends nothing: 32 bytes in base64,
// the same for everybody, so that it does for a key as well.
const REC_STAND_IN = "Y2Fpcm46IHRoaXMgaXMgbm8ga2V5LCBqdXN0IGEgdGU=";

/**
 * The recordings of one run of tests. `config` is what the command was told: `root`, the
 * project's folder; `shown`, how its paths start; `models`, by name; `defaults`, the calls
 * and tokens of a model that says nothing; `partial`, the recordings that tests outside
 * this run name too; `record`: null, "missing" or "all"; and `most`, the
 * dollars an eval's run may cost, or null, with `paid`, those the runs before it have. `reach`
 * is where a request may be sent to be recorded, and the project's secrets with where each goes.
 */
const recordings = ({ root, shown, models, defaults, partial, record, most, paid = 0, reach = { grant: [], settings: [], secrets: {} } }) => {
  const files = new Map();
  const named = Object.keys(models);
  // What a recording has spent of each model, over every test of this run.
  let spent = null;
  // Dollars, spent or set aside, where a run was given the most it may cost.
  let dollars = paid;
  // Questions whose cost isn't known yet, and who waits to hear of one that is.
  const unsettled = { n: 0, told: [] };
  let sends = 0;
  const requests = { answered: 0, lost: 0 };
  // The tests with requests that ran, by their file and name.
  const ran = new Set();
  let kept = 0;
  // What is worth a look before a file is shared.
  const looks = new Set();

  const open = (file) => {
    if (files.has(file)) return files.get(file);
    const f = { file, shown: `${shown}${file}`, lines: [], broken: null, exists: false, mark: null };
    files.set(file, f);
    try {
      Object.assign(f, recPlace(root, file, f.shown));
      f.exists = recFs.existsSync(f.real);
      if (f.exists) f.lines = recRead(f.shown, recFs.readFileSync(f.real, "utf8"));
    } catch (e) {
      f.broken = e.code === undefined ? e.message : `can't read ${f.shown}: ${e.code}`;
    }
    return f;
  };

  // Puts `group` in the file, in its order, where the test's first line was or else at the
  // end, and takes out `gone`. The file is read again first, where another command has
  // written it, and replaced whole, so that whoever reads it finds the old or the new. What
  // the file has of a line is `filed`.
  const write = (f, test, group, gone) => {
    recFs.mkdirSync(recPath.dirname(f.real), { recursive: true });
    recAlone(f.real, () => writeAlone(f, test, group, gone));
  };
  const writeAlone = (f, test, group, gone) => {
    const ours = f.mark !== null && recMark(f.real) === f.mark;
    const now = ours ? f.lines.filter((l) => l.filed !== undefined) : recFs.existsSync(f.real) ? recRead(f.shown, recFs.readFileSync(f.real, "utf8")) : [];
    // What this run has changed of a line that it leaves where it is.
    const changed = new Map(f.lines.filter((l) => l.filed !== undefined && l.raw !== l.filed).map((l) => [l.filed, l.raw]));
    // Two lines may be the same to the letter, so each is taken out as often as it is here.
    const moved = new Map();
    for (const { filed } of [...group, ...gone]) if (filed !== undefined) moved.set(filed, (moved.get(filed) ?? 0) + 1);
    const at = now.findIndex((l) => (l.from !== undefined && l.test === test) || moved.has(l.filed));
    const rest = now.map((l) => {
      const n = moved.get(l.filed) ?? 0;
      if (n > 0) moved.set(l.filed, n - 1);
      return n > 0 ? [] : [changed.has(l.filed) && !ours ? { ...l, raw: changed.get(l.filed) } : l];
    });
    if (at < 0) rest.push(group);
    else rest[at].unshift(...group);
    const lines = rest.flat();
    const text = [recHead(lines), ...lines.map((l) => l.raw), ""].join("\n");
    const beside = `${f.real}.${process.pid}.tmp`;
    // One that is there now is from a command that was stopped in the middle: nobody else
    // writes this file while this one does.
    const [folder, name] = [recPath.dirname(f.real), recPath.basename(f.real)];
    for (const other of recFs.readdirSync(folder)) {
      if (other.startsWith(`${name}.`) && /^\d+\.tmp$/.test(other.slice(name.length + 1))) recFs.rmSync(recPath.join(folder, other), { force: true });
    }
    let mark;
    try {
      recFs.writeFileSync(beside, text, { flag: "wx" });
      mark = recMark(beside);
      recFs.renameSync(beside, f.real);
    } catch (e) {
      recFs.rmSync(beside, { force: true });
      throw e;
    }
    // What this run knows of a line stays with it. The first line says what the file is.
    const known = new Map();
    const placed = new Set([...group, ...gone]);
    for (const l of ours ? [] : f.lines) {
      if (l.filed !== undefined && !placed.has(l)) known.set(l.filed, [...(known.get(l.filed) ?? []), l]);
    }
    f.lines = lines.map((l, i) => Object.assign(known.get(l.filed)?.shift() ?? l, { n: i + 2, filed: l.raw }));
    f.mark = mark;
  };

  // Puts `fresh` at the end of the file, which takes no longer however much is in it. Says
  // whether it could: not where another command has written it since, nor where these lines
  // are of a kind that its first line doesn't speak of.
  const append = (f, fresh) => {
    if (f.mark === null || recHead(f.lines.filter((l) => l.filed !== undefined)) !== recHead(f.lines)) return false;
    if (fresh.length === 0) return true;
    return recAlone(f.real, () => {
      if (recMark(f.real) !== f.mark) return false;
      const { size } = recFs.statSync(f.real);
      try {
        recFs.appendFileSync(f.real, fresh.map((l) => `${l.raw}\n`).join(""));
      } catch (e) {
        // Half a line would make the whole of it unreadable.
        recFs.truncateSync(f.real, size);
        f.mark = recMark(f.real);
        throw e;
      }
      let n = f.lines.reduce((most, l) => Math.max(most, l.filed === undefined ? 0 : l.n), 1);
      for (const l of fresh) Object.assign(l, { n: ++n, filed: l.raw });
      f.mark = recMark(f.real);
      return true;
    });
  };

  // Which model a name stands for here, as a line has it, if this run knows.
  const who = (name) => (named.includes(name) ? `${models[name].provider}/${models[name].model}` : null);
  // Whether an eval's line is another model's answer: how good one model is says nothing of
  // the next. A test is about the program, so any answer does there (decision 0115).
  const theirs = (l, name) => l.from !== undefined && who(name) !== null && l.from !== who(name);

  // Why no line answers, as near as can be told: a line of this test's own that no longer
  // fits, or another's with the same prompt.
  // Whether a line may answer this test: a request that another test sent was answered after
  // what that one had sent before it.
  const recOurs = (l, test) => l.came === undefined || l.from === undefined || l.test === test;
  const why = (whole, test, asked, used, row) => {
    const web = asked.request !== undefined;
    const f = { shown: whole.shown, exists: whole.exists, lines: whole.lines.filter((l) => recOurs(l, test)) };
    const model = web ? `\`${recPiece(asked.request, 0, 200)}\`` : `\`${asked.model}\` was asked "${recPiece(asked.prompt)}"`;
    const old = row === null ? undefined : f.lines.find((l) => !used.has(l) && recFits(l, asked) && theirs(l, asked.model));
    if (old !== undefined) return `the answer in ${f.shown}:${old.n} is from \`${recPiece(old.from)}\`, and \`${asked.model}\` is \`${who(asked.model)}\` now`;
    const again = f.lines.filter((l) => recFits(l, asked)).length;
    if (again > 0) return `this ${web ? "request was sent" : "question was asked"} ${again + 1} times, and ${f.shown} has ${recCount(again, "answer")} to it: ${model}`;
    if (!f.exists) return `${f.shown} isn't there yet, and ${web ? "a request is sent" : "a model is asked"}: ${model}`;
    const changed = (l) => recChanged(l, asked);
    const near = f.lines
      .filter((l) => !used.has(l) && recKin(l, asked) && ((web ? l.asked.request === asked.request : l.asked.prompt === asked.prompt) || (l.test === test && l.from !== undefined)))
      .sort((a, b) => changed(a).length - changed(b).length)[0];
    const another = web ? whole.lines.find((l) => !recOurs(l, test) && recFits(l, asked)) : undefined;
    if (another !== undefined) return `${f.shown}:${another.n} answers this request for the test "${recPiece(another.test ?? "")}", and each test has its own: what a service says depends on what it was sent before. It was ${model}`;
    if (near === undefined) return `${f.shown} has no answer to this ${web ? "request" : "question"}: ${model}`;
    const parts = changed(near);
    let said = `the answer in ${f.shown}:${near.n} is to another ${web ? "request" : "question"}: ${recList(parts.map((key) => REC_ASKED[key] ?? "whether it is in a conversation"))} changed since`;
    const text = ["prompt", "system", "given", "request", "sent", "with"].find((key) => parts.includes(key));
    if (text !== undefined && near.asked[text] !== undefined && asked[text] !== undefined) {
      const [a, b] = [near.asked[text], asked[text]];
      let same = 0;
      while (same < a.length && same < b.length && a[same] === b[same]) same++;
      const start = Math.max(0, same - 12);
      said += `\n  it was: "${recPiece(a, start)}"\n  it is:  "${recPiece(b, start)}"`;
    }
    return said;
  };
  const WEB_HELP = "help: `cairn test --record` sends the request for real, and keeps its answer; or write the answer in the file by hand";
  const HELP = (row) => `help: \`${row === null ? "cairn test --record" : "cairn eval --live"}\` asks the model, which costs what the question does, and keeps its answer; or write the answer in the file by hand`;

  /**
   * What the rows of one eval share (decision 0134): the lines they have used, since two rows
   * that ask the same are each answered by a line of their own, the lines they have written, in
   * order, and what each row was worth when it was recorded. `rows` is how many runs of the
   * program it is, whose limits together are the eval's.
   */
  const together = (test, file, rows) => {
    const worths = new Map();
    for (const l of open(file).lines) {
      if (l.test !== test || l.row === undefined || l.worth === undefined) continue;
      worths.set(l.row, [...(worths.get(l.row) ?? []), l]);
    }
    // Before any of them is written again.
    const before = new Map([...worths].map(([row, lines]) => [row, lines.reduce((sum, l) => sum + l.worth, 0) / lines.length]));
    const was = (row) => before.get(row) ?? null;
    const row = { test, file: open(file), used: new Set(), lines: [], worths, was, rows, spent: null, gone: [], wrote: -Infinity, owed: false };
    // Once the last row is done: the file as it should stand. Each answer is in it already.
    const done = () => {
      if (!row.owed) return;
      try {
        whole(row);
      } catch (e) {
        tell(`can't write ${row.file.shown}, so its last answers stand at its end: ${e.message}`);
      }
    };
    return Object.assign(row, { done });
  };

  /** One test's asking: what the loader asks in the model's place, and what came of it. */
  const start = (test, file, live, row = null, at = 0, web = false) => {
    const f = open(file);
    const used = row?.used ?? new Set();
    // In the order they were asked, whichever is answered first.
    const slots = [];
    // The program is given its answers one at a time, in the order it asked, and each once
    // it has done all it can with the last: how long a model took is no part of a test, so
    // two agents in a race end the same way when they are recorded and ever after.
    let turn = Promise.resolve();
    let due = 0;
    let out = 0;
    // `models`: those a recording would ask, or has. `llm`: what the loader is told of
    // models, which it reads only to ask one.
    // An eval's row has `about` too, what each of its lines says of it, and `worth`, what it
    // came to by how it ended; `sent` hears of every question, before it goes and whenever
    // more is known of it.
    const own = { test, file: f, row, at, about: null, worth: null, sent: null, llm: live ? models : "test", models: new Set(), hosts: new Set(), web, live, twin: false, reach: null, missing: false, failed: null, over: false, asked: 0, slots, waiting: [], kit: null };
    const fail = (message) => {
      own.failed ??= message;
      throw new RecStop(message);
    };

    const real = async (kit, way, text, q, asked, slot, settle) => {
      const { model } = asked;
      if (q.steps?.some((s) => s.user == null && s.raw === undefined)) fail(`a model can't go on from what a person wrote for it: write the rest of ${f.shown} by hand too, or take those lines out and record them all`);
      const unready = kit.unready(models, model);
      if (unready !== null) fail(unready.replace(/^error: /, ""));
      // Each row of an eval is a run of the program, with the limits of one.
      const times = () => Object.fromEntries(Object.entries(models).map(([name, m]) => [name, { ...m, calls: m.calls * row.rows, tokens: m.tokens * row.rows }]));
      const all = row === null ? (spent ??= kit.limits(models)) : (row.spent ??= kit.limits(times()));
      const mine = kit.limits(models);
      const told = {};
      const { price } = models[model];
      if (most !== null && price === undefined) fail(`\`${model}\` has no \`price\`, so what it costs can't be held to $${most}`);
      const largest = kit[way === "ask" ? "once" : "steps"].most(q);
      const aside = most === null ? 0 : (largest * Math.max(...Object.values(price))) / 1e6;
      // What is set aside is far more than most questions cost, so one that doesn't fit yet
      // waits for those that are out.
      while (most !== null && dollars + aside > most && unsettled.n > 0) await new Promise((done) => unsettled.told.push(done));
      if (most !== null && dollars + aside > most) fail(`this run may cost ${recDollars(most)}, and one more question could take it past that: ${recDollars(dollars)} is spent or set aside, and it could cost ${recDollars(aside)}`);
      dollars += aside;
      // `tokens` and `cost` are what is known of it, and `whole` says whether that is all.
      const sent = { n: ++sends, done: false, tokens: 0, cost: null, whole: false, held: aside, kept: false };
      const hear = () => own.sent?.(sent);
      // For each try, since one that failed may be paid for as well. The first has its own.
      let tries = 0;
      const purse = {
        short: () => (tries === 0 || dollars + aside <= most ? null : `this run may cost ${recDollars(most)}`),
        take: () => {
          if (tries++ > 0) {
            dollars += aside;
            sent.held += aside;
            hear();
          }
          return (actual) => {
            if (actual !== 0) return;
            dollars -= aside;
            sent.held -= aside;
          };
        },
      };
      hear();
      unsettled.n++;
      let answer;
      let error;
      out++;
      try {
        // Without the program's signal: a question that was sent is paid for, so its answer
        // is kept even if the program stopped waiting, and a replay finds it.
        answer = await kit.real(most === null ? [all, mine] : [all, mine, purse], told)[way](text);
      } catch (e) {
        error = { kind: e.name, ...JSON.parse(e.message) };
      } finally {
        out--;
        const used = told.used ?? [];
        sent.tokens = used.reduce((a, b) => a + b, 0);
        // One whose cost nobody can say stays as dear as it could have been.
        if (typeof told.cost === "number") {
          dollars += told.cost - sent.held;
          sent.held = sent.cost = told.cost;
        } else if (price !== undefined && sent.tokens > 0) sent.cost = kit.cost(price, used);
        sent.whole = told.cost !== null && mine.spent(model).tokens === sent.tokens;
        sent.done = true;
        hear();
        unsettled.n--;
        unsettled.told.splice(0).forEach((done) => done());
      }
      // What its answer took. A try before it that failed is no part of that, and with nothing
      // said of it, it counts for all it could be, as it does in a run of the program.
      const tokens = sent.tokens > 0 ? sent.tokens : Math.min(mine.spent(model).tokens, largest);
      settle(tokens);
      if (error !== undefined && !REC_KEPT.includes(error.kind)) {
        const said = error.kind === "BudgetExceeded" ? `this recording has come to a limit: ${error.budget}\nhelp: give \`${model}\` more \`calls\` or \`tokens\`, or name one test file at a time` : `\`${model}\` gave no answer to record: ${error.kind}${error.status > 0 ? ` (${error.status})` : ""}${[error.why, error.message].filter(Boolean).map((w) => `, ${w}`).join("")}\nhelp: to test what the program does with that, write the line by hand: \`"error": {"kind": "${error.kind}", ...}\``;
        fail(said);
      }
      const line = { test, model, from: who(model), system: asked.system, prompt: asked.prompt, schema: asked.schema, maxTokens: asked.maxTokens, tokens };
      const turn = way === "step" && error === undefined ? JSON.parse(answer) : { text: answer, calls: [] };
      if (way === "step") Object.assign(line, { step: asked.step, tools: asked.tools, given: asked.given === undefined ? undefined : recGiven(q.steps.at(-1).said), before: asked.before });
      if (error !== undefined) line.error = error;
      else if (turn.calls.length > 0) {
        line.calls = turn.calls.map(({ id, name, input }) => ({ id, tool: name, ...recInput(input) }));
      } else line.answer = recAnswer(turn.text, asked.schema);
      if (error === undefined && turn.raw) line.turn = recParse(turn.raw);
      if (row !== null) Object.assign(line, { by: told.by, cost: sent.cost ?? undefined, ...own.about });
      const raw = JSON.stringify(line);
      if (kit.holds(raw)) fail("the question or its answer holds one of this run's keys, and a recording is a file to share: nothing of it was written");
      slot.line = { ...recLine(raw), fresh: true, used: true };
      used.add(slot.line);
      f.lines.push(slot.line);
      if (row !== null) {
        // In the place of one old answer to the same question, where there is one, so that a
        // run that is stopped halfway leaves as many as there were.
        const old = f.lines.find((l) => !l.fresh && !l.used && l.from !== undefined && recSame(l, slot.line) && !row.gone.includes(l) && (record === "all" || theirs(l, model)));
        if (old !== undefined) row.gone.push(old);
        try {
          keep(own);
        } catch (e) {
          fail(`can't write ${f.shown}, so this answer is lost: ${e.message}`);
        }
        sent.kept = true;
        hear();
      }
      if (error !== undefined) throw kit.failure(slot.line.error.kind, slot.line.error.carries);
      return slot.line;
    };

    own.asks = (kit) => {
      own.kit = kit;
      // As a run of the program would count them: each test is a run of its own.
      const all = named.length > 0 ? kit.limits(models) : null;
      const each = new Map();
      const limitsOf = (name) => {
        if (all !== null) return all;
        if (!each.has(name)) each.set(name, kit.limits(new Map([[name, defaults]])));
        return each.get(name);
      };
      const answer = async (way, how, text) => {
        own.asked++;
        const q = how.asked(text);
        if (q === null) throw kit.failure("Rejected", { status: 0, message: "that isn't a request for a model" });
        const { model } = q;
        // With tools, a form is asked for once the model says it is done, in words of the
        // library's own: the question is still the one before them.
        const said = q.schema !== null && q.tools?.length > 0 && q.steps.at(-1)?.user != null ? q.steps.slice(0, -1) : q.steps;
        const asked = { model, system: q.system, prompt: said?.findLast((s) => s.user != null)?.user ?? q.prompt, schema: recSchema(q.schema), maxTokens: q.maxTokens };
        const gave = q.steps?.at(-1)?.user != null ? undefined : recGiven(q.steps?.at(-1)?.said);
        if (way === "step") Object.assign(asked, { step: q.steps.filter((s) => s.user == null).length, tools: recSchema(q.tools), given: recKey(gave), before: recBefore(q.steps, q.prompt), kept: q.keep });
        if (f.broken !== null) fail(f.broken);
        if (named.length > 0 && !named.includes(model)) throw kit.failure("Rejected", { status: 0, message: `this run has no model \`${model}\`: its host names each one` });
        const most = how.most(q);
        const limits = limitsOf(model);
        const over = limits.short(model, most);
        // A row whose first question is more than the model's limits allow has asked nothing, and
        // says nothing of the program. Later on it's the program that has used them up.
        if (over !== null && row !== null && slots.length === 0) fail(`${over}\nhelp: give \`${model}\` more \`tokens\`, or ask with a lower \`maxTokens\``);
        if (over !== null) throw kit.failure("BudgetExceeded", { budget: over });
        const settle = limits.take(model, most);
        const slot = { line: null };
        slots.push(slot);
        // Asked for again, a line counts only if a person wrote it or this run just did.
        const stands = (l) => !live || record !== "all" || l.fresh || l.from === undefined;
        const line = f.lines.find((l) => !used.has(l) && stands(l) && recFits(l, asked) && !(row !== null && theirs(l, model)));
        if (line === undefined || line.from !== undefined) own.models.add(model);
        if (line === undefined) {
          // Said now, whoever still waits for it by the time its turn comes: a question that
          // lost a race was asked all the same, and the recording hasn't got it.
          if (!live) {
            own.missing = true;
            fail(`${why(f, test, asked, used, row)}\n${HELP(row)}`);
          }
          return real(kit, way, text, q, asked, slot, settle);
        }
        used.add(line);
        line.used = true;
        slot.line = line;
        settle(line.tokens);
        if (line.error !== undefined) throw kit.failure(line.error.kind, line.error.carries);
        return line;
      };
      const asking = (way, how, gives) => (text) => inTurn(answer(way, how, text).then(gives), kit.stop, (e) => Object.hasOwn(REC_ERRORS, e?.name));
      return {
        ask: asking("ask", kit.once, (line) => line.answer),
        step: asking("step", kit.steps, ({ answer = "", calls = [], turn = "" }) => JSON.stringify({ text: answer, calls: calls.map((c) => ({ ...c, input: kit.seen(c.input) })), raw: turn })),
      };
    };
    // Gives an answer when its turn comes. `theirs` says which errors are the program's to hear
    // of, and `stop` ends the test.
    const inTurn = (answered, stop, theirs) => {
      const settled = answered.then(() => {}, () => {});
      own.waiting.push(settled);
      due++;
      const mine = turn.then(() => new Promise(setImmediate)).then(() => settled).then(() => {
        due--;
        return answered;
      });
      turn = mine.then(() => {}, () => {});
      return mine.catch((e) => {
          if (!(e instanceof RecStop)) {
            if (theirs(e)) throw e;
            // Neither a model's error nor `fail`'s: a mistake here. The program would take it
            // for the first, and the recording be lost without a word.
            own.failed ??= `this question couldn't be kept: ${e?.message}`;
          }
          return own.over ? new Promise(() => {}) : stop(own.failed ?? e.message);
        });
    };

    // What a key that the host holds has made: another in a replay, whose keys are stand-ins,
    // so it is `***` in the file and in what is looked for.
    const made = new Set();
    const masked = (text) => [...made].reduce((t, form) => t.replaceAll(form, "***"), text);
    // A web request, answered from the file or sent for real (decision 0152).
    const request = async (r, go, holds) => {
      own.asked++;
      if (f.broken !== null) fail(f.broken);
      if (own.twin) fail(`two tests are called "${recPiece(test)}" and name ${f.shown}: give one of them another name, since each test's requests are kept under its own`);
      const { host } = new URL(r.url);
      const body = recBody(r.body);
      // As what it is: a text, bytes, or JSON.
      const sent =
        made.size === 0 || body === undefined ? body
        : typeof body === "string" ? masked(body)
        : recIsObject(body) && Object.hasOwn(body, "base64") ? { base64: masked(body.base64) }
        : recParse(masked(JSON.stringify(body)));
      const heads = Object.fromEntries(Object.entries(r.sent).map(([name, value]) => [name, masked(value)]));
      const asked = { request: `${r.method} ${masked(r.url)}`, sent: recKey(sent ?? null), with: recKey(heads) };
      const slot = { line: null };
      slots.push(slot);
      // A test that lacks one answer is recorded whole, each request after those before it.
      const stands = (l) => recOurs(l, test) && (!live || l.fresh || l.from === undefined);
      const line = f.lines.find((l) => !used.has(l) && stands(l) && recFits(l, asked));
      if (line === undefined || line.from !== undefined) own.hosts.add(host);
      if (line !== undefined) {
        used.add(line);
        line.used = true;
        slot.line = line;
        return line.came;
      }
      if (!live) {
        own.missing = true;
        fail(`${why(f, test, asked, used, null)}\n${WEB_HELP}`);
      }
      let got;
      out++;
      try {
        got = await go();
        requests.answered++;
      } catch (e) {
        const may = /its host would grant it with `(Net\(.*\))`$/.exec(e?.message)?.[1];
        if (may === undefined) requests.lost++;
        fail(may === undefined ? `\`${asked.request}\` got no answer to record: ${e?.message}` : `recording may send requests only where a run of the program may, and not to \`${host}\`: \`cairn test --record --grant "${may}"\`, or in a project, \`grant = ["${may}"]\` under \`[run]\` in \`cairn.toml\``);
      } finally {
        out--;
      }
      // What a service says of today, which a test that kept it would hear for good.
      if (got.status === 429 || got.status >= 500) fail(`\`${asked.request}\` was answered ${got.status}, which is about today, so it isn't kept. For a test of what the program does then, write the line by hand: {"request": "${asked.request}", "status": ${got.status}}`);
      const headers = Object.fromEntries(got.headers.filter(([name]) => !REC_LEAVES.includes(name.toLowerCase())));
      const answer = recBody(got.bytes, true);
      const raw = JSON.stringify({ test, from: host, request: asked.request, with: Object.keys(heads).length === 0 ? undefined : heads, sent, status: got.status, headers, body: answer });
      if (holds(raw)) fail("the request or its answer holds one of this run's keys, and a recording is a file to share: nothing of it was written");
      slot.line = { ...recLine(raw), fresh: true, used: true };
      used.add(slot.line);
      f.lines.push(slot.line);
      const texts = [answer, sent].filter((t) => typeof t === "string");
      const key = recKeyIn(answer) ?? recKeyIn(sent) ?? recKeyIn(headers) ?? recKeyInUrl(asked.request) ?? recKeyInUrl(headers.location ?? "") ?? texts.map(recKeyInQuery).find((k) => k !== undefined);
      if (key !== undefined) looks.add(`${f.shown} has a \`${key}\` in it, from \`${recPiece(asked.request, 0, 100)}\`: look at it before you share the file`);
      return slot.line.came;
    };
    if (web) {
      // What the run of this test is given: every host where nothing leaves, and what a run of
      // the program may reach where something does. A key is one that only looks like a key,
      // unless a request is really sent.
      own.asks.tape = {
        answer: (r, go, holds, stop) => inTurn(request(r, go, holds), stop, () => false),
        made: (bytes) => {
          const base64 = Buffer.from(bytes).toString("base64");
          const hex = Buffer.from(bytes).toString("hex");
          const url = Buffer.from(bytes).toString("base64url");
          // The longer first, or a `=` would be left of one.
          for (const form of [encodeURIComponent(base64), base64, base64.replace(/=+$/, ""), url, hex, hex.toUpperCase()]) made.add(form);
        },
      };
      if (!live) {
        const name = JSON.stringify([file, test]);
        own.twin = ran.has(name);
        ran.add(name);
      }
      const standIn = (to) => {
        const [, hosts, header] = /^(.*?)(?:\s+in\s+(\S+))?$/.exec(to.trim());
        return { to: hosts.split(","), ...(header === undefined ? {} : { header }), value: REC_STAND_IN };
      };
      own.reach = live
        ? { grant: [...(reach.grant.length > 0 ? reach.grant : ["Net(not-granted.invalid)"]), ...reach.settings], secrets: reach.secrets }
        : { grant: ["Net", ...reach.settings], secrets: Object.fromEntries(Object.entries(reach.secrets).map(([name, to]) => [name, standIn(to)])) };
    }
    own.asks.busy = () => out > 0 || due > 0;
    return own;
  };

  // Writes the lines of an eval in the order of its rows, whichever was answered first, and
  // takes out the old ones in whose place they are.
  const whole = (row) => {
    write(row.file, row.test, row.lines.flat(), row.gone);
    Object.assign(row, { gone: [], wrote: performance.now(), owed: false });
  };
  // Keeps what a row has so far. Each answer is paid for, so it is in the file as soon as it
  // comes, whatever becomes of its row or of the run: at the end of it, most of the time.
  const keep = (own) => {
    const { row, slots } = own;
    row.lines[own.at] = slots.map((s) => s.line).filter((l) => l !== null && l.from !== undefined && (l.test === own.test || (l.fresh && l.filed === undefined)));
    const fresh = row.lines[own.at].filter((l) => l.fresh && l.filed === undefined);
    // First, even where the whole is written next: a long file takes a while, and a command may
    // be stopped in it.
    row.owed = append(own.file, fresh);
    if (!row.owed || performance.now() - row.wrote >= REC_WHOLE) whole(row);
  };

  /**
   * What a test's result is once its questions are looked at: `row` as it was, or a failure.
   * A test that got all its answers has them written, and one that didn't changes nothing.
   */
  const finish = async (own, row) => {
    // A question the program stopped waiting for: it was sent, so its answer is kept.
    own.over = true;
    await Promise.all(own.waiting);
    const failed = (message) => ["fail", message, "", "", "", ""];
    if (own.failed !== null) return failed(own.failed);
    if (own.asked === 0 && row[0] === "ok" && own.row === null) return failed(`this test names ${own.file.shown} and ${own.web ? "asked no model and sent no request" : "asked no model"}: take its \`[Replay]\` off, or have it ask`);
    const lines = own.slots.map((s) => s.line).filter((l) => l !== null);
    // This test's own, and one a test before it was given and couldn't keep.
    const fresh = lines.filter((l) => l.fresh && (l.test === own.test || l.filed === undefined));
    const f = own.file;
    if (own.row !== null) {
      const mine = lines.filter((l) => l.from !== undefined && l.test === own.test);
      own.row.lines[own.at] = mine;
      if (fresh.length === 0 && (record === null || mine.length === 0 || mine.some((l) => l.worth !== undefined))) return row;
      // What the row was worth goes on the first of its lines, for the next recording to be
      // held against.
      const worth = own.worth(row);
      const says = (l, worth) => {
        const { worth: _, ...said } = recParse(l.raw);
        Object.assign(l, { raw: JSON.stringify({ ...said, ...(worth === null ? {} : { worth }) }), worth: worth ?? undefined });
      };
      for (const [i, l] of mine.entries()) says(l, i === 0 ? worth : null);
      // An answer to an older prompt stays, but what the row was worth then isn't what it was
      // when it was last recorded.
      if (worth !== null) for (const l of own.row.worths.get(own.about.row) ?? []) if (!own.row.used.has(l)) says(l, null);
      try {
        keep(own);
      } catch (e) {
        own.failed = `can't write ${f.shown}: ${e.message}`;
        return failed(own.failed);
      }
      return row;
    }
    // An eval's answers in the same file are its own, whatever a test asked again.
    // A test's requests are recorded all together, so its old ones go.
    const old = (l) => (l.came !== undefined ? own.live && l.test === own.test : record === "all" && fresh.some((n) => recSame(n, l)));
    const gone = f.lines.filter((l) => l.from !== undefined && l.row === undefined && !l.fresh && old(l));
    const group = lines.filter((l) => l.from !== undefined && (l.test === own.test || fresh.includes(l)) && !gone.includes(l));
    const unfiled = fresh.filter((l) => l.filed === undefined).length;
    if (unfiled > 0) {
      try {
        write(f, own.test, group, gone);
      } catch (e) {
        return failed(`can't write ${f.shown}: ${e.message}`);
      }
      kept += unfiled;
      f.wrote = true;
    }
    return row;
  };

  /**
   * After the last test: what is left in each recording that no test asked. A recording
   * takes out those a model answered, where every test that names the file ran and passed.
   * `tests` is each test with a recording: its name, its file and whether it passed. An eval's
   * (`rows`) were paid for by the hundred, and a row left out today is asked again tomorrow:
   * one goes where its row has been answered anew, as after a change to a prompt, or where
   * everything is asked again, and that is said.
   */
  const unused = (tests, rows = false) => {
    const out = [];
    for (const f of files.values()) {
      const mine = tests.filter((t) => t.file === f.file);
      if (f.broken !== null || partial.includes(f.file) || !mine.every((t) => t.ok)) continue;
      const left = () => f.lines.filter((l) => !l.used);
      const anew = (l) => !rows || record === "all" || f.lines.some((n) => n.fresh && n.row === l.row && n.test === l.test);
      const stale = record === null ? [] : left().filter((l) => l.from !== undefined && mine.some((t) => t.test === l.test) && anew(l));
      if (stale.length > 0) {
        try {
          write(f, null, [], stale);
          if (rows) tell(`Took ${recCount(stale.length, "answer")} out of ${f.shown} that no row asks for any more.`);
        } catch {
          // They are said below, as lines nobody used.
        }
      }
      if (left().length > 0) out.push(["unused", f.shown, left().map((l) => l.n).join(",")]);
    }
    return out;
  };

  // Straight to the command's own standard error, which is where the runner's output goes
  // when it records.
  const tell = (text) => {
    recFs.writeSync(1, `${text}\n`);
  };

  // Why nothing could be kept in a recording, if that can be told before anything is paid for.
  const unwritable = (file) => {
    const f = open(file);
    if (f.broken !== null) return f.broken;
    for (const path of [f.folder, ...(f.exists ? [f.real] : [])]) {
      try {
        recFs.accessSync(path, recFs.constants.W_OK);
      } catch {
        return `can't write ${f.shown}: ${path === f.real ? "it" : "its folder"} can't be written to`;
      }
    }
    return null;
  };

  /**
   * `cairn test --record`: each test answered from what there is, to find which lack
   * something, then those asked for real. Gives the results of the tests it ran, by their
   * place. `tests` is each with a recording, and `run(i, asking)` runs one.
   */
  const recordAll = async (tests, run) => {
    const rows = new Map();
    const chosen = [];
    let failed = false;
    let stopped = false;
    for (const { i, test, file, web } of tests) {
      const own = start(test, file, false, null, 0, web);
      const row = await run(i, own);
      failed ||= own.failed !== null && !own.missing;
      stopped ||= row[0] !== "ok" && !own.missing;
      if (own.missing || (record === "all" && own.models.size + own.hosts.size > 0)) chosen.push({ i, own });
      else rows.set(i, row);
    }
    if (chosen.length === 0) {
      if (failed) tell("Nothing was asked.");
      else if (stopped) tell("Nothing was recorded: a test that failed asked for nothing that its file lacks. `--record=all` asks for everything again.");
      else tell(record === "all" ? "Nothing to record: no test asks for what was recorded." : "Nothing to record: each question already has its answer. `--record=all` asks them again.");
      return rows;
    }
    const names = [...new Set(chosen.flatMap(({ own }) => [...own.models]))].sort();
    const hosts = [...new Set(chosen.flatMap(({ own }) => [...own.hosts]))].sort();
    // Said once, before anything is paid for.
    const refuse = (message) => {
      for (const { i, own } of chosen) rows.set(i, ["fail", message, "", "", "", "", "0", ""]);
      tell("Nothing was asked.");
      return rows;
    };
    for (const name of names) {
      const no = chosen.find(({ own }) => own.kit !== null).own.kit.unready(models, name);
      if (no !== null) return refuse(no.replace(/^error: /, ""));
    }
    for (const { own } of chosen) {
      try {
        recFs.accessSync(own.file.folder, recFs.constants.W_OK);
      } catch {
        return refuse(`can't write ${own.file.shown}: its folder can't be written to`);
      }
    }
    if (record === "all") for (const f of files.values()) for (const l of f.lines) l.used = false;
    const asks = names.map((n) => `\`${n}\` (${models[n].provider}/${models[n].model}, at most ${recCount(models[n].calls, "call")} and ${recCount(models[n].tokens, "token")})`);
    const s = chosen.length === 1 ? "s" : "";
    const does = [...(names.length > 0 ? [`ask${s} ${recList(asks)}`] : []), ...(hosts.length > 0 ? [`send${s} requests to ${recList(hosts.map((h) => `\`${h}\``))}`] : [])];
    tell(`Recording ${recCount(chosen.length, "test")}, which ${does.join(", and ")}.${hosts.length > 0 ? " Each request is sent for real, so what it changes there is changed." : ""}`);
    for (const { i, own } of chosen) rows.set(i, await run(i, start(own.test, own.file.file, true, null, 0, own.web)));
    const cost = spent === null ? [] : named.filter((n) => spent.spent(n).calls > 0).map((n) => `${recCount(spent.spent(n).calls, "call")} and ${recCount(spent.spent(n).tokens, "token")} of \`${n}\``);
    const used = [...(cost.length > 0 || hosts.length === 0 ? [`${cost.length > 0 ? recList(cost) : "no calls"} used`] : []), ...(hosts.length > 0 ? [`${requests.answered === 0 ? "no request" : recCount(requests.answered, "request")} answered${requests.lost > 0 ? ` and ${requests.lost} not` : ""}`] : [])];
    const where = [...files.values()].filter((f) => f.wrote).map((f) => f.shown);
    tell(`Recorded ${recCount(kept, "answer")}${where.length > 0 ? ` in ${recList(where)}` : ""}: ${used.join(", ")}.`);
    for (const look of looks) tell(`note: ${look}.`);
    return rows;
  };

  return { records: record !== null, start, finish, unused, unwritable, recordAll, together, tell };
};
