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
import * as recFs from "node:fs";
import * as recPath from "node:path";
import { createHash as recHash } from "node:crypto";

const REC_VERSION = 2;
// An agent's lines are the second version's: what reads only the first says so, and doesn't
// say that a line of them is wrong.
const recHead = (lines) => JSON.stringify({ cairn: "recording", version: lines.some((l) => l.calls !== undefined || l.asked.step !== undefined) ? 2 : 1 });
// What each of `ModelError`'s cases carries, as the host says it: a kind of value for each.
const REC_ERRORS = {
  __proto__: null,
  Refused: { why: "text" },
  CutOff: { maxTokens: "number" },
  Mismatch: { path: "text", wanted: "text", found: "text" },
  TooLong: { why: "text" },
  Busy: { retryAfterMs: "number or null" },
  Spent: { budget: "text" },
  Rejected: { status: "number", message: "text" },
  Unreachable: { why: "text" },
};
// What a model itself said, which it would say again. The rest is about the day it was
// asked, and a test that kept one would fail for good.
const REC_KEPT = ["Refused", "CutOff", "Mismatch", "TooLong"];
const REC_ASKED = { __proto__: null, model: "the model's name", system: "the system text", prompt: "the prompt", schema: "the type asked for", maxTokens: "`maxTokens`", step: "the step", tools: "the tools", given: "what the tools gave", before: "what came before that" };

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
  const line = { raw, asked: {}, test: own("test"), from: own("from"), tokens: own("tokens") ?? 0, used: false, fresh: false };
  for (const [key, kind] of [["on", "string"], ["row", "string"], ["by", "string"], ["worth", "number"], ["cost", "number"]]) if (typeof own(key) === kind) line[key] = own(key);
  for (const key of ["test", "from", "model", "system", "prompt", "tools", "before"]) {
    if (own(key) !== undefined && typeof own(key) !== "string") throw new Error(`\`${key}\` is text`);
  }
  if (own("schema") !== undefined && own("schema") !== null && typeof own("schema") !== "string") throw new Error("`schema` is the text a recording wrote there, or null; a line of your own can leave it out");
  if (own("maxTokens") !== undefined && !recWhole(own("maxTokens"))) throw new Error("`maxTokens` is a whole number");
  if (!recWhole(line.tokens)) throw new Error("`tokens` is a whole number");
  if (own("step") !== undefined && !recWhole(own("step"))) throw new Error("`step` is a whole number: how many questions the agent asked before this one");
  if (own("given") !== undefined && !Array.isArray(own("given"))) throw new Error("`given` is a list of what the last calls came to: `[{\"tool\": \"GetOrder\", \"gave\": ...}]`");
  for (const key of Object.keys(REC_ASKED)) if (own(key) !== undefined) line.asked[key] = key === "given" ? recKey(own(key)) : own(key);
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
  const kind = recIsObject(error) && Object.hasOwn(error, "kind") ? error.kind : undefined;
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
      lines.push({ ...recLine(raw), n: i + 1 });
    } catch (e) {
      throw new Error(`${shown}:${i + 1}: ${e.message}`);
    }
  }
  return lines;
};

// What a line asks that `asked` doesn't. A line a model answered says whether an agent asked,
// by its `step`; a person's may leave that out, as it may the rest.
const recChanged = (line, asked) => {
  const said = Object.keys(line.asked).filter((key) => line.asked[key] !== asked[key]);
  if (line.from !== undefined && line.asked.step === undefined && asked.step !== undefined) said.push("step");
  // An agent's last answer is kept without the turn it came in, which a conversation goes on
  // from.
  if (line.from !== undefined && line.answer !== undefined && line.turn === "" && asked.kept) said.push("kept");
  return said;
};
const recFits = (line, asked) => (line.calls === undefined || asked.step !== undefined) && recChanged(line, asked).length === 0;
const recSame = (a, b) => Object.keys(REC_ASKED).every((key) => a.asked[key] === b.asked[key]);
const recList = (parts) => (parts.length < 2 ? parts.join("") : `${parts.slice(0, -1).join(", ")} and ${parts.at(-1)}`);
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

// Thrown where a question can't be answered or recorded: the test ends there, whatever the
// program would do with an error.
class RecStop extends Error {}

/**
 * The recordings of one run of tests. `config` is what the command was told: `root`, the
 * project's folder; `shown`, how its paths start; `models`, by name; `defaults`, the calls
 * and tokens of a model that says nothing; `partial`, the recordings that tests outside
 * this run name too; `record`: null, "missing" or "all"; and `most`, the
 * dollars an eval's run may cost, or null.
 */
const recordings = ({ root, shown, models, defaults, partial, record, most }) => {
  const files = new Map();
  const named = Object.keys(models);
  // What a recording has spent of each model, over every test of this run.
  let spent = null;
  // Dollars, spent or set aside, where a run was given the most it may cost.
  let dollars = 0;
  // Questions whose cost isn't known yet, and who waits to hear of one that is.
  const unsettled = { n: 0, told: [] };
  let kept = 0;

  const open = (file) => {
    if (files.has(file)) return files.get(file);
    const f = { file, shown: `${shown}${file}`, lines: [], broken: null, exists: false };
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
  // end, and takes out `gone`. The file is read again first, since another command may have
  // written it, and replaced whole, so that whoever reads it finds the old or the new.
  const write = (f, test, group, gone) => {
    recFs.mkdirSync(recPath.dirname(f.real), { recursive: true });
    recAlone(f.real, () => writeAlone(f, test, group, gone));
  };
  const writeAlone = (f, test, group, gone) => {
    const now = recFs.existsSync(f.real) ? recRead(f.shown, recFs.readFileSync(f.real, "utf8")) : [];
    // Two lines may be the same to the letter, so each is taken out as often as it is here.
    const moved = [...group.filter((l) => !l.fresh || l.written), ...gone].map((l) => l.raw);
    const at = now.findIndex((l) => (l.from !== undefined && l.test === test) || moved.includes(l.raw));
    const rest = now.map((l) => {
      const i = moved.indexOf(l.raw);
      if (i >= 0) moved.splice(i, 1);
      return i < 0 ? [l] : [];
    });
    if (at < 0) rest.push(group);
    else rest[at].unshift(...group);
    const lines = rest.flat();
    const text = [recHead(lines), ...lines.map((l) => l.raw), ""].join("\n");
    const beside = `${f.real}.${process.pid}.tmp`;
    try {
      recFs.writeFileSync(beside, text, { flag: "wx" });
      recFs.renameSync(beside, f.real);
    } catch (e) {
      recFs.rmSync(beside, { force: true });
      throw e;
    }
    // What this run knows of a line stays with it.
    const known = [...group, ...f.lines.filter((l) => !group.includes(l) && !gone.includes(l))];
    f.lines = recRead(f.shown, text).map((l) => {
      const i = known.findIndex((k) => k.raw === l.raw);
      const [k] = i < 0 ? [l] : known.splice(i, 1);
      return Object.assign(k, { n: l.n });
    });
  };

  // Why no line answers, as near as can be told: a line of this test's own that no longer
  // fits, or another's with the same prompt.
  const why = (f, test, asked, used) => {
    const model = `\`${asked.model}\` was asked "${recPiece(asked.prompt)}"`;
    const again = f.lines.filter((l) => recFits(l, asked)).length;
    if (again > 0) return `this question was asked ${again + 1} times, and ${f.shown} has ${recCount(again, "answer")} to it: ${model}`;
    if (!f.exists) return `${f.shown} isn't there yet, and a model is asked: ${model}`;
    const changed = (l) => recChanged(l, asked);
    const near = f.lines
      .filter((l) => !used.has(l) && (l.asked.prompt === asked.prompt || (l.test === test && l.from !== undefined)))
      .sort((a, b) => changed(a).length - changed(b).length)[0];
    if (near === undefined) return `${f.shown} has no answer to this question: ${model}`;
    const parts = changed(near);
    let said = `the answer in ${f.shown}:${near.n} is to another question: ${recList(parts.map((key) => REC_ASKED[key] ?? "whether it is in a conversation"))} changed since`;
    const text = ["prompt", "system", "given"].find((key) => parts.includes(key));
    if (text !== undefined && near.asked[text] !== undefined && asked[text] !== undefined) {
      const [a, b] = [near.asked[text], asked[text]];
      let same = 0;
      while (same < a.length && same < b.length && a[same] === b[same]) same++;
      const start = Math.max(0, same - 12);
      said += `\n  it was: "${recPiece(a, start)}"\n  it is:  "${recPiece(b, start)}"`;
    }
    return said;
  };
  const HELP = (row) => `help: \`${row === null ? "cairn test --record" : "cairn eval --live=missing"}\` asks the model, which costs what the question does, and keeps its answer; or write the answer in the file by hand`;

  /**
   * What the rows of one eval share (decision 0134): the lines they have used, since two rows
   * that ask the same are each answered by a line of their own, the lines they have written, in
   * order, and what each row was worth when it was recorded. `rows` is how many runs of the
   * program it is, whose limits together are the eval's.
   */
  const together = (test, file, rows) => {
    const worth = new Map();
    for (const l of open(file).lines) {
      if (l.test !== test || l.row === undefined || l.worth === undefined) continue;
      worth.set(l.row, [...(worth.get(l.row) ?? []), l.worth]);
    }
    const was = (row) => (worth.has(row) ? worth.get(row).reduce((sum, w) => sum + w, 0) / worth.get(row).length : null);
    return { used: new Set(), lines: [], was, rows, spent: null };
  };

  /** One test's asking: what the loader asks in the model's place, and what came of it. */
  const start = (test, file, live, row = null, at = 0) => {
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
    const own = { test, file: f, row, at, notes: null, llm: live ? models : "test", models: new Set(), missing: false, failed: null, over: false, asked: 0, slots, waiting: [], kit: null };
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
      const aside = most === null ? 0 : (kit[way === "ask" ? "once" : "steps"].most(q) * Math.max(...Object.values(price))) / 1e6;
      // What is set aside is far more than most questions cost, so one that doesn't fit yet
      // waits for those that are out.
      while (most !== null && dollars + aside > most && unsettled.n > 0) await new Promise((done) => unsettled.told.push(done));
      if (most !== null && dollars + aside > most) fail(`this run may cost $${most}, and one more question could take it past that: $${dollars.toFixed(4)} is spent or set aside`);
      dollars += aside;
      unsettled.n++;
      let answer;
      let error;
      out++;
      try {
        // Without the program's signal: a question that was sent is paid for, so its answer
        // is kept even if the program stopped waiting, and a replay finds it.
        answer = await kit.real([all, mine], told)[way](text);
      } catch (e) {
        error = { kind: e.name, ...JSON.parse(e.message) };
      } finally {
        out--;
        // One whose cost nobody can say stays as dear as it could have been.
        if (typeof told.cost === "number") dollars += told.cost - aside;
        unsettled.n--;
        unsettled.told.splice(0).forEach((done) => done());
      }
      const tokens = mine.spent(model).tokens;
      settle(tokens);
      if (error !== undefined && !REC_KEPT.includes(error.kind)) {
        const said = error.kind === "Spent" ? `this recording has come to a limit: ${error.budget}\nhelp: give \`${model}\` more \`calls\` or \`tokens\`, or name one test file at a time` : `\`${model}\` gave no answer to record: ${error.kind}${error.status > 0 ? ` (${error.status})` : ""}${[error.why, error.message].filter(Boolean).map((w) => `, ${w}`).join("")}\nhelp: to test what the program does with that, write the line by hand: \`"error": {"kind": "${error.kind}", ...}\``;
        fail(said);
      }
      const line = { test, model, from: `${models[model].provider}/${models[model].model}`, system: asked.system, prompt: asked.prompt, schema: asked.schema, maxTokens: asked.maxTokens, tokens };
      const turn = way === "step" && error === undefined ? JSON.parse(answer) : { text: answer, calls: [] };
      if (way === "step") Object.assign(line, { step: asked.step, tools: asked.tools, given: asked.given === undefined ? undefined : recGiven(q.steps.at(-1).said), before: asked.before });
      if (error !== undefined) line.error = error;
      else if (turn.calls.length > 0) {
        line.calls = turn.calls.map(({ id, name, input }) => ({ id, tool: name, ...recInput(input) }));
      } else line.answer = recAnswer(turn.text, asked.schema);
      if (error === undefined && turn.raw) line.turn = recParse(turn.raw);
      if (row !== null) Object.assign(line, { by: told.by, cost: typeof told.cost === "number" ? told.cost : undefined });
      const raw = JSON.stringify(line);
      if (kit.holds(raw)) fail("the question or its answer holds one of this run's keys, and a recording is a file to share: nothing of it was written");
      slot.line = { ...recLine(raw), fresh: true, used: true };
      used.add(slot.line);
      f.lines.push(slot.line);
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
        if (over !== null) throw kit.failure("Spent", { budget: over });
        const settle = limits.take(model, most);
        const slot = { line: null };
        slots.push(slot);
        // Asked for again, a line counts only if a person wrote it or this run just did.
        const stands = (l) => !live || record !== "all" || l.fresh || l.from === undefined;
        const line = f.lines.find((l) => !used.has(l) && stands(l) && recFits(l, asked));
        if (line === undefined || line.from !== undefined) own.models.add(model);
        if (line === undefined) {
          // Said now, whoever still waits for it by the time its turn comes: a question that
          // lost a race was asked all the same, and the recording hasn't got it.
          if (!live) {
            own.missing = true;
            fail(`${why(f, test, asked, used)}\n${HELP(row)}`);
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
      const asking = (way, how, gives) => (text) => {
        const answered = answer(way, how, text).then(gives);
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
            if (Object.hasOwn(REC_ERRORS, e?.name)) throw e;
            // Neither a model's error nor `fail`'s: a mistake here. The program would take it
            // for the first, and the recording be lost without a word.
            own.failed ??= `this question couldn't be kept: ${e?.message}`;
          }
          return own.over ? new Promise(() => {}) : kit.stop(own.failed ?? e.message);
        });
      };
      return {
        ask: asking("ask", kit.once, (line) => line.answer),
        step: asking("step", kit.steps, ({ answer = "", calls = [], turn = "" }) => JSON.stringify({ text: answer, calls: calls.map((c) => ({ ...c, input: kit.seen(c.input) })), raw: turn })),
      };
    };
    own.asks.busy = () => out > 0 || due > 0;
    return own;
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
    if (own.asked === 0 && row[0] === "ok" && own.row === null) return failed(`this test names ${own.file.shown} and asked no model: take its \`[Replay]\` off, or have it ask`);
    const lines = own.slots.map((s) => s.line).filter((l) => l !== null);
    // This test's own, and one a test before it was given and couldn't keep.
    const fresh = lines.filter((l) => l.fresh && (l.test === own.test || !l.written));
    const f = own.file;
    let gone = record === "all" ? f.lines.filter((l) => l.from !== undefined && !l.fresh && fresh.some((n) => recSame(n, l))) : [];
    let group = lines.filter((l) => l.from !== undefined && (l.test === own.test || fresh.includes(l)) && !gone.includes(l));
    if (own.row !== null) {
      const { worth, ...notes } = own.notes();
      for (const [i, l] of (fresh.length > 0 ? group : []).entries()) {
        const { worth: _, ...said } = recParse(l.raw);
        const raw = JSON.stringify({ ...said, ...(l.fresh ? notes : {}), ...(i === 0 ? { worth } : {}) });
        if (raw === l.raw) continue;
        // The file has it as it was.
        if (!l.fresh || l.written) gone = [...gone, { raw: l.raw }];
        Object.assign(l, l.fresh ? notes : {}, { raw, worth: i === 0 ? worth : undefined });
      }
      // The whole of the eval's so far, so that its lines stay in the order of its rows.
      own.row.lines[own.at] = group;
      group = own.row.lines.flat();
    }
    if (fresh.some((l) => !l.written)) {
      try {
        write(f, own.test, group, gone);
      } catch (e) {
        return failed(`can't write ${f.shown}: ${e.message}`);
      }
      for (const l of fresh) {
        if (!l.written) kept++;
        l.written = true;
      }
      f.wrote = true;
    }
    return row;
  };

  /**
   * After the last test: what is left in each recording that no test asked. A recording
   * takes out those a model answered, where every test that names the file ran and passed.
   * `tests` is each test with a recording: its name, its file and whether it passed.
   */
  const unused = (tests) => {
    const rows = [];
    for (const f of files.values()) {
      const mine = tests.filter((t) => t.file === f.file);
      if (f.broken !== null || partial.includes(f.file) || !mine.every((t) => t.ok)) continue;
      const left = () => f.lines.filter((l) => !l.used);
      const stale = record === null ? [] : left().filter((l) => l.from !== undefined && mine.some((t) => t.test === l.test));
      if (stale.length > 0) {
        try {
          write(f, null, [], stale);
        } catch {
          // They are said below, as lines nobody used.
        }
      }
      if (left().length > 0) rows.push(["unused", f.shown, left().map((l) => l.n).join(",")]);
    }
    return rows;
  };

  // Straight to the command's own standard error, which is where the runner's output goes
  // when it records.
  const tell = (text) => {
    recFs.writeSync(1, `${text}\n`);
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
    for (const { i, test, file } of tests) {
      const own = start(test, file, false);
      const row = await run(i, own);
      failed ||= own.failed !== null && !own.missing;
      if (own.missing || (record === "all" && own.models.size > 0)) chosen.push({ i, own });
      else rows.set(i, row);
    }
    if (chosen.length === 0) {
      if (failed) tell("Nothing was asked.");
      else tell(record === "all" ? "Nothing to record: no test asks a question that a model answered." : "Nothing to record: each question already has its answer. `--record=all` asks them again.");
      return rows;
    }
    const names = [...new Set(chosen.flatMap(({ own }) => [...own.models]))].sort();
    // Said once, before anything is paid for.
    const refuse = (message) => {
      for (const { i, own } of chosen) rows.set(i, ["fail", message, "", "", "", "", "0", ""]);
      tell("Nothing was asked.");
      return rows;
    };
    for (const name of names) {
      const no = chosen[0].own.kit.unready(models, name);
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
    tell(`Recording ${recCount(chosen.length, "test")}, which ${chosen.length === 1 ? "asks" : "ask"} ${recList(asks)}.`);
    for (const { i, own } of chosen) rows.set(i, await run(i, start(own.test, own.file.file, true)));
    const cost = spent === null ? [] : named.filter((n) => spent.spent(n).calls > 0).map((n) => `${recCount(spent.spent(n).calls, "call")} and ${recCount(spent.spent(n).tokens, "token")} of \`${n}\``);
    const where = [...files.values()].filter((f) => f.wrote).map((f) => f.shown);
    tell(`Recorded ${recCount(kept, "answer")}${where.length > 0 ? ` in ${recList(where)}` : ""}: ${cost.length > 0 ? recList(cost) : "no calls"} used.`);
    return rows;
  };

  return { records: record !== null, start, finish, unused, recordAll, together, tell };
};
