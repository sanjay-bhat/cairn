// cairn-lang/codemode (decision 0093): code mode's runner. A model writes a small Cairn
// program that calls tools; the runner checks it, says what it reaches, and refuses it
// before any of it runs if it reaches a tool its grant doesn't cover, declares an `extern`,
// or reaches a tool whose definition has changed since it was pinned. Then it runs it in a
// process of its own with limits on steps, tool calls, time, memory and output, and says how it
// ended: `errors`, `refused`, `finished`, `panicked`, `ended` (decision 0094) or `budget`.
//
//   const runner = await createRunner({ tools: { tracker: { declarations, call: fromMcp(client) } } });
//   runner.signatures                    // what a model is shown
//   await runner.check(code)             // errors with their fixes, and what it reaches
//   await runner.run(code, { grant: ["Tracker.SearchIssues"], budget: { steps: 1_000_000 } })
//
// No dependencies, as the package has none: `fromMcp` takes any object with `callTool`, as
// an MCP client has.

import { fork } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { Worker } from "node:worker_threads";
import { loadCompiler } from "./compiler.mjs";
import { execute } from "./codemode-worker.mjs";

const here = dirname(fileURLToPath(import.meta.url));
let compiler;
let module;
const compile = async () => (compiler ??= await loadCompiler((module ??= await WebAssembly.compile(readFileSync(join(here, "compiler.wasm"))))));

/**
 * The budget a run gets where its host says nothing. Provisional: decision 0093 sets the
 * defaults from what the gate's programs use, once the primer is measured.
 */
export const DEFAULT_BUDGET = Object.freeze({ steps: 1_000_000, ms: 30_000, memoryMb: 256, output: 16_000, sent: 10_000_000, calls: Object.freeze({ Tool: 10_000 }) });

/** The least memory a run's worker starts with, and the longest a run may be given. */
const MIN_MEMORY_MB = 16;
const MAX_MS = 2 ** 31 - 1;
/** How long a program's check may take, unless the host says: one takes a few thousandths of a second. */
const CHECK_MS = 10_000;

const own = (o, k) => o !== null && typeof o === "object" && Object.hasOwn(o, k);

/** What `run` takes. */
const RUN_OPTIONS = ["grant", "budget", "inline", "record", "approve"];
/** What each of a runner's `tools` has. */
const SERVER = ["declarations", "call", "live"];
/** Whether `o` is `Object.prototype`, whichever realm's. */
const root = (o) => Object.hasOwn(o, "isPrototypeOf");
/** Every name an object has: its own, and those it has from a class or another object. */
function namesOf(given) {
  const names = new Set();
  for (let o = given; o !== null && !root(o); o = Object.getPrototypeOf(o)) {
    for (const name of Object.getOwnPropertyNames(o)) if (name !== "constructor" || o === given) names.add(name);
  }
  return names;
}

/**
 * What an object has by name, each read once, an inherited one too, since `given.steps` finds
 * that. A `Map`, a list, a number or a promise nobody waited for has none of the names it seems
 * to hold, so it is refused.
 */
function parts(what, given, like) {
  const out = Object.create(null);
  if (given === undefined || given === null) return out;
  const tag = Object.prototype.toString.call(given);
  // `import * as options` is `[object Module]`.
  if (typeof given !== "object" || !["[object Object]", "[object Module]"].includes(tag) || typeof given.then === "function") {
    throw new TypeError(`${what} takes an object, like \`${like}\``);
  }
  for (const name of namesOf(given)) out[name] = given[name];
  return out;
}

/**
 * The options in `given`, and an error for one that nobody reads. Each of these holds a program to
 * something, so a misspelt one held it to nothing and said so to nobody: with `aprove`, every
 * call was made and no one was asked (found on 29 December 2026). One that is `undefined` says
 * nothing, whatever its name.
 */
function known(what, given, names, like) {
  const out = parts(what, given, like);
  for (const key of Object.keys(out)) {
    if (names.includes(key)) continue;
    if (out[key] !== undefined) throw new TypeError(`${what} has no \`${key}\`: it takes ${listed(names)}`);
    delete out[key];
  }
  return out;
}
const listed = (names) => names.map((n) => `\`${n}\``).join(", ").replace(/, (?=[^,]*$)/, " and ");

/** Whether `a` is `b` but for its case and one letter: left out, put in, changed or swapped. */
function near(a, b) {
  const [x, y] = [a.toLowerCase(), b.toLowerCase()];
  let i = 0;
  while (i < x.length && x[i] === y[i]) i++;
  const rest = (s, by) => s.slice(i + by);
  return x === y || rest(x, 1) === rest(y, 1) || rest(x, 1) === rest(y, 0) || rest(x, 0) === rest(y, 1) || (x[i] === y[i + 1] && x[i + 1] === y[i] && rest(x, 2) === rest(y, 2));
}
const day = () => {
  const e = process.env.SOURCE_DATE_EPOCH;
  const s = e !== undefined && /^\s*-?\d+\s*$/.test(e) ? Number(e) : Math.floor(Date.now() / 1000);
  return new Date(s * 1000).toISOString().slice(0, 10);
};
const listText = (list) => (typeof list === "string" ? list : JSON.stringify(list));
// What a replay says of a call is at most this long.
const shorter = (s) => (String(s).length > 2000 ? `${String(s).slice(0, 2000)}... (cut)` : String(s));
// An error's own words. A host's function may throw anything, and what has no words is still
// a failure.
const words = (e) => {
  try {
    return String(e?.message ?? e);
  } catch {
    return "it failed, and gave no reason";
  }
};
const sha = (text) => `sha256:${createHash("sha256").update(text).digest("hex")}`;

/** The version of the trace a run records (decision 0093): milestone 3 widens it. */
export const TRACE_VERSION = 3;

/**
 * A server's tool list, as MCP's `tools/list` gives it, as the Cairn file `cairn tools`
 * generates: the declarations a runner is handed.
 */
export async function declareTools(server, list) {
  const reply = await (await compile()).request({ command: "tools", server, list: listText(list), day: day(), path: "-", exists: false, there: null });
  if (!reply.ok) throw new Error(reply.stderr.replace(/^error: /, "").trim());
  return reply.source;
}

const textOf = (result) =>
  (Array.isArray(result?.content) ? result.content : [])
    .filter((c) => c?.type === "text" && typeof c.text === "string")
    .map((c) => c.text)
    .join("\n");

/**
 * Tool calls made through an MCP client (anything with `callTool({ name, arguments })`): a
 * tool's structured answer as its JSON, the text it returned as a JSON string, and an answer
 * marked `isError` as the tool's failure.
 */
export function fromMcp(client) {
  if (typeof client?.callTool !== "function") throw new TypeError("fromMcp takes an MCP client: an object with `callTool`");
  return async (tool, args) => {
    const result = await client.callTool({ name: tool, arguments: JSON.parse(args) });
    if (result === null || typeof result !== "object") throw new Error(`${tool}'s server gave no answer`);
    if (result.isError) throw new Error(textOf(result) || `${tool} failed`);
    if (result.structuredContent !== undefined && result.structuredContent !== null) return JSON.stringify(result.structuredContent);
    // An answer with no content at all is no answer (review of 20 December 2026).
    if (!Array.isArray(result.content)) throw new Error(`${tool}'s server gave an answer with no content`);
    return JSON.stringify(textOf(result));
  };
}

/**
 * What a model that has never seen Cairn is told, before `runner.signatures`: about 800 words,
 * for a program that calls tools. Every block of it is checked by scripts/test-codemode.mjs.
 */
export const PRIMER = readFileSync(join(here, "primer.md"), "utf8");

// The two ends of what a stopped program printed: one that looped printed thousands of lines,
// which a model would be sent, and pay for, to learn nothing.
const ends = (text) => (text.length <= 2000 ? text : `${text.slice(0, 1000)}\n[... ${text.length - 2000} characters left out ...]\n${text.slice(-1000)}`).toWellFormed();

// Characters that change how the text around them is shown and can't be seen themselves, each
// written as its escape: controls but a line's end and a tab (a terminal obeys them), the marks
// that turn text right to left, line separators, spaces of no width, and the characters that
// spell words only a model reads (tags, variation selectors). A joiner or a selector in an
// emoji or in Persian is left as it is; one right after another, which no writing has, isn't.
const UNSEEN = /(?![\n\t])[\p{Cc}\p{Bidi_Control}\u2028\u2029\u200b\u2060-\u2064\ufeff\u180e\ufe00-\ufe0d\u{e0000}-\u{e0fff}]|(?<=[\u200c\u200d\ufe0e])[\u200c\u200d\ufe0e\ufe0f]|(?<=\ufe0f)[\u200c\ufe0e\ufe0f]/gu;
const seen = (text) => text.replace(UNSEEN, (c) => `\\u{${c.codePointAt(0).toString(16)}}`);

/**
 * What a result comes to, as text to send back to the model that wrote the program: what it
 * printed; or its errors, each with its line and fixes; or why it was refused or stopped. A
 * tool's own error text is in it, as the program got it. Control characters and those that turn
 * text around are written as escapes (`\u{1b}`), since a host may print this: `result.output` has
 * what the program printed, exactly.
 */
export function explain(result) {
  return seen(explained(result));
}

function explained(result) {
  const printed = result.output ? `\n\nIt had printed:\n${ends(result.output)}` : "";
  // Changes a tool made stay made, and a model that doesn't know it makes them again.
  const calls = Object.entries(result.calls ?? {}).map(([k, n]) => `${k} (${n})`);
  const done = calls.length > 0 ? `\n\nCalls it had made, which are not undone: ${calls.join(", ")}.` : "";
  const failures = result.failures ?? [];
  const failed = failures.length > 0 ? `\n\nCalls that came to nothing, or may have:\n${failures.slice(0, 20).map((f) => `- ${f.capability}: ${shorter(f.message)}`).join("\n")}${failures.length > 20 ? `\n- and ${failures.length - 20} more` : ""}` : "";
  switch (result.outcome) {
    case "finished":
      return `${result.output || "The program ran to its end and printed nothing."}${failed}`;
    case "errors":
      return `The program has errors, so none of it ran:\n\n${result.errors
        .map((e) => [`error[${e.code}] line ${e.span.line}: ${e.message}`, ...(e.notes ?? []).map((n) => `  note: ${n}`), ...(e.fixes ?? []).map((f) => `  ${f.certain ? "fix" : "possible fix"}: ${f.message}${(f.edits ?? []).length > 0 ? ` (${f.edits.map(written).join("; ")})` : ""}`)].join("\n"))
        .join("\n")}`;
    case "refused":
      return `The program was refused, so none of it ran:\n\n${result.refused.map((r) => `- ${r.message}${r.lines?.length > 0 ? ` (line ${r.lines.join(", ")})` : r.line ? ` (line ${r.line})` : ""}`).join("\n")}`;
    case "ended":
      return `The program ended early${result.ended.line ? ` at line ${result.ended.line}` : ""}, on ${result.ended.value}.${printed}${failed}${done}`;
    case "panicked":
      return `The program stopped${result.panic.line ? ` at line ${result.panic.line}` : ""}: ${result.panic.message}.${printed}${failed}${done}`;
    case "budget":
      return `The program was stopped: it ran out of ${{ steps: "steps", time: "time", memory: "memory", output: "room for output" }[result.budget.limit] ?? result.budget.limit}${result.budget.line ? ` at line ${result.budget.line}` : ""} (${result.budget.max}${{ time: " ms", memory: " MB" }[result.budget.limit] ?? ""} allowed).${printed}${failed}${done}`;
    case "unable":
      // A model told that its program broke would write another, and that one would fare no better.
      return `The program couldn't be run${result.steps === 0 ? "" : " to its end"}: ${result.unable.message}. Nothing in the program is at fault, so don't change it${result.steps === 0 ? ": it can be run again as it is" : ""}.${printed}${failed}${done}`;
    case "diverged":
      return `The replay stopped: the program made a call the trace doesn't have there.${printed}`;
    default:
      return `The run didn't finish: ${result.outcome}.${printed}${failed}${done}`;
  }
}

// An edit as words: what is written, and where, a column counted from 1.
const written = ({ span: s, replacement }) => {
  const at = `line ${s.line}, column ${s.column}`;
  if (s.start === s.end) return `write \`${replacement.trim()}\` at ${at}`;
  const where = s.endLine !== s.line ? `${at} up to line ${s.endLine}, column ${s.endColumn - 1}` : s.endColumn - 1 === s.column ? at : `line ${s.line}, columns ${s.column} to ${s.endColumn - 1}`;
  return replacement === "" ? `take out ${where}` : `write \`${replacement.trim()}\` in place of ${where}`;
};

/** Tool calls made by plain functions, one for each tool by its name, given the arguments. */
export function fromFunctions(functions) {
  return async (tool, args) => {
    const f = own(functions, tool) ? functions[tool] : undefined;
    if (typeof f !== "function") throw new Error(`there is no function for the tool \`${tool}\``);
    return JSON.stringify((await f(JSON.parse(args))) ?? null);
  };
}

/** The pins of a generated file: each tool's name and method. */
function pinsOf(source) {
  const out = [];
  for (const line of source.split("\n")) {
    const m = /^\s*\/\/ cairn:tool (\S+) (\S+) (sha256:[0-9a-f]{64})$/.exec(line);
    if (m) out.push({ tool: m[1], method: m[2], hash: m[3] });
  }
  return out;
}

const pascal = (s) => s.split(/[^A-Za-z0-9]+/).filter(Boolean).map((w) => w[0].toUpperCase() + w.slice(1)).join("");

/**
 * A runner over `tools`: for each server, by the name its file was generated under,
 * `declarations` (that file's text), `call(tool, argumentsJson)` resolving to the answer as
 * JSON text (`fromMcp`, `fromFunctions`), and optionally `live`, the server's tool list now,
 * which a reached tool's pin is held to before a run. A program is checked in a thread of its
 * own, for at most `checkMs`: a model wrote it, and one written to be slow to check would
 * otherwise stop the host (Phase 5's security audit, 5-1). With `tools: {}` a program can
 * work things out and print, and reach nothing.
 */
export async function createRunner(options = {}) {
  const { tools, checkMs = CHECK_MS } = known("`createRunner`", options, ["tools", "checkMs"], "{ tools: {} }");
  if (!Number.isSafeInteger(checkMs) || checkMs < 1 || checkMs > MAX_MS) throw new TypeError(`\`checkMs\` is a whole number of milliseconds, from 1 to ${MAX_MS}`);
  // A `Map`, or a promise nobody waited for, has no keys either, and would be read as "no
  // tools". One from another realm (a test runner's) is a plain object of that realm.
  if (tools === null || typeof tools !== "object" || Object.prototype.toString.call(tools) !== "[object Object]" || typeof tools.then === "function") {
    throw new TypeError("createRunner needs `tools`: each server's `declarations` and `call`, or `{}` for programs that have no tools");
  }
  const servers = [];
  for (const server of Object.keys(tools)) {
    const t = tools[server];
    if (typeof t?.declarations !== "string") throw new TypeError(`\`tools.${server}.declarations\` is the file \`cairn tools\` generated, as text`);
    // `live` holds each tool to what its server says now, and misspelt it held none. An object
    // of a class of the host's may have parts of its own, which are left unread, so there only
    // what looks like `live` is taken for a mistake.
    const above = Object.getPrototypeOf(t);
    const written = above === null || root(above);
    for (const key of namesOf(t)) {
      if (SERVER.includes(key) || !(written || near(key, "live")) || t[key] === undefined) continue;
      throw new TypeError(`\`tools.${server}\` has no \`${key}\`: it takes ${listed(SERVER)}`);
    }
    // Without one a runner checks and replays, which call nothing.
    if (t.call !== undefined && typeof t.call !== "function") throw new TypeError(`\`tools.${server}.call\` makes a tool call: (tool, argumentsJson) => answerJson`);
    servers.push({ server, owner: pascal(server), source: t.declarations, call: t.call, live: t.live, pins: pinsOf(t.declarations) });
  }
  // What a grant, or a limit of calls, may name: `Tool`, a server's type, or one of its tools.
  const grantable = (g) => g === "Tool" || servers.some((s) => g === s.owner || s.pins.some((p) => g === `${s.owner}.${p.method}`));
  const handed = servers.map((s) => ({ server: s.server, source: s.source }));
  const c = await compile();
  // The files are the host's: one that doesn't check is its problem, said now.
  const first = await c.request({ command: "codemode", tools: handed, program: "", build: false });
  if (!first.ok) throw new Error(first.stderr.replace(/^error: /, "").trim());
  const broken = first.report.diagnostics.filter((d) => d.severity === "error" && d.file !== "src/main.crn");
  if (broken.length > 0) throw new Error(`the tools don't check: ${broken[0].file}: ${broken[0].message}`);
  const shown = await c.request({ command: "codemode", tools: handed, signatures: true });
  const signatures = shown.signatures.map(([server, text]) => `// The tools of \`${server}\`.\n${text}`).join("\n");

  const ask = checker(checkMs);

  const report = (r) => {
    const diagnostics = r.diagnostics;
    return {
      errors: diagnostics.filter((d) => d.severity === "error"),
      warnings: diagnostics.filter((d) => d.severity !== "error"),
      reach: r.reach,
      externs: r.externs,
    };
  };

  /** Checks `code` without running any of it: its errors with their fixes, and its reach. */
  async function check(code) {
    if (typeof code !== "string") throw new TypeError("check takes the program's text");
    const r = await ask({ command: "codemode", tools: handed, program: code, build: false });
    if (!r.ok) throw new Error(r.stderr.replace(/^error: /, "").trim());
    const checked = report(r.report);
    return { ok: checked.errors.length === 0, ...checked };
  }

  /**
   * Runs `code` with `grant`, under `budget`, in a process of its own unless `inline`. With `record`, the
   * result has a `trace`: every tool call in order, with its arguments, its answer and the
   * step it was made at, which `replay` answers from.
   */
  async function run(code, options = {}) {
    return go(code, known("`run`", options, RUN_OPTIONS, '{ grant: ["Tracker"] }'), null);
  }

  /**
   * Runs `code` again with its tools answered from `trace`, calling nothing. The nth call has
   * to be the recorded tool with the recorded arguments, or the replay stops and says where
   * the two parted (`diverged`). A trace of another program, compiler or tool definition is
   * refused, unless `changed` asks to try a changed program against the recorded answers.
   */
  async function replay(code, trace, options = {}) {
    const { changed = false, inline = false } = known("`replay`", options, ["changed", "inline"], "{ changed: true }");
    if (trace?.cairnTrace !== TRACE_VERSION || !Array.isArray(trace.calls)) {
      throw new TypeError(`replay takes a trace a run recorded (version ${TRACE_VERSION})`);
    }
    if (typeof code !== "string") throw new TypeError("replay takes the program's text");
    // A trace's grant and budget were a run's: one this runner can't honour is stale, said
    // as a refusal rather than thrown (review of 20 December 2026). Only those: any other
    // fault is the host's, and is thrown (review of 21 December 2026).
    try {
      limitsOf(trace.grant ?? [], trace.budget ?? {});
    } catch (e) {
      if (!(e instanceof TypeError)) throw e;
      return { outcome: "refused", refused: [{ reason: "stale trace", message: `the trace can't be replayed here: ${e.message}` }], reach: [], output: "", steps: 0, calls: {}, failures: [] };
    }
    return go(code, { grant: trace.grant, budget: trace.budget, inline }, { trace, changed });
  }

  // What a run's grant and budget may be. Each fault is a TypeError, so a replay can tell a
  // trace this runner can't honour from any other error (review of 21 December 2026).
  function limitsOf(grant, budget) {
    if (!Array.isArray(grant) || grant.some((g) => typeof g !== "string")) throw new TypeError("`grant` is a list of capabilities");
    // Tools are all a program is granted (decision 0093): `Tool`, a server, or one tool.
    for (const g of grant) {
      if (!grantable(g)) throw new TypeError(`\`${g}\` isn't a tool's capability, a server's or \`Tool\`: a code-mode program is granted tools and nothing else`);
    }
    const asked = known("`budget`", budget, Object.keys(DEFAULT_BUDGET), "{ steps: 100000 }");
    const limits = { ...DEFAULT_BUDGET, ...asked };
    for (const k of ["steps", "ms", "memoryMb", "output", "sent"]) {
      if (!Number.isSafeInteger(limits[k]) || limits[k] < 0) throw new TypeError(`\`budget.${k}\` is a whole number, 0 or more`);
    }
    // A worker can't start in less, and a timer can't wait longer (review of 20 December 2026:
    // 2 MB ended the host itself, and 2^31 ms ended the run at once).
    if (limits.memoryMb < MIN_MEMORY_MB) throw new TypeError(`\`budget.memoryMb\` is at least ${MIN_MEMORY_MB}`);
    if (limits.ms > MAX_MS) throw new TypeError(`\`budget.ms\` is at most ${MAX_MS}`);
    if ("calls" in asked && (asked.calls === null || asked.calls === undefined)) throw new TypeError("`budget.calls` is an object: a capability to a number of calls");
    const given = parts("`budget.calls`", asked.calls, '{ "Tracker.AddLabel": 1 }');
    // A limit of calls names what a grant can (a tool, a server or \`Tool\`) and is a whole
    // number: a misspelt one was no limit at all (review of 20 December 2026).
    for (const [key, limit] of Object.entries(given)) {
      if (!grantable(key)) throw new TypeError(`\`budget.calls\` names \`${key}\`, which isn't a tool's capability, a server's or \`Tool\``);
      if (!Number.isSafeInteger(limit) || limit < 0) throw new TypeError(`\`budget.calls["${key}"]\` is a whole number, 0 or more`);
    }
    // A run whose host says nothing of calls has a limit of them all the same.
    limits.calls = { ...DEFAULT_BUDGET.calls, ...given };
    return limits;
  }

  async function go(code, { grant = [], budget = {}, inline = false, record = false, approve } = {}, replaying) {
    if (typeof code !== "string") throw new TypeError("run takes the program's text");
    if (approve !== undefined && typeof approve !== "function") throw new TypeError("`approve` is a function: it is asked before each call, and only `true` lets the call be made");
    const limits = limitsOf(grant, budget);

    const asked = { command: "codemode", tools: handed, program: code, build: true, memoryMb: limits.memoryMb };
    const r = await (inline ? c.request(asked) : ask(asked));
    if (!r.ok) throw new Error(r.stderr.replace(/^error: /, "").trim());
    // The module's bytes, copied out before the compiler is asked anything else.
    const wasm = r.wasm === undefined ? undefined : new Uint8Array(r.wasm);
    const checked = report(r.report);
    const reach = checked.reach;
    // Every tool the program's own `uses` lets it call is reached, whether or not a call of
    // it was found in the text: the module says what it uses, so the pins and the trace
    // never leave one out (review of 20 December 2026: calls inside an enum were missed).
    for (const cap of r.uses ?? []) {
      for (const s of servers) {
        for (const p of s.pins) {
          const tool = `${s.owner}.${p.method}`;
          const coveredBy = cap === "Tool" || cap === s.owner || cap === tool;
          if (coveredBy && !reach.some((x) => x.capability === tool)) {
            reach.push({ server: s.server, tool: p.tool, capability: tool, calls: [], said: null });
          }
        }
      }
    }
    // A program that binds JavaScript of its own is refused whatever else is wrong with it:
    // the error a project gets for it (C0276) says to edit a manifest it doesn't have.
    const externs = checked.externs.map((line) => ({ reason: "extern", line, message: "a code-mode program binds no JavaScript of its own: it calls the tools it was handed" }));
    if (externs.length > 0) return { outcome: "refused", refused: externs, reach, output: "", steps: 0, calls: {}, failures: [] };
    if (checked.errors.length > 0) return { outcome: "errors", errors: checked.errors, warnings: checked.warnings, reach, output: "", steps: 0, calls: {}, failures: [] };

    // Refused before any of it runs: each reason, with its line.
    const refused = [];
    // Every tool is a narrower `Tool`, and so is its server, whether or not the program
    // declares them: the module's own parents list only what it names, so a grant of `Tool`
    // refused every call of a program that said `uses Tool;` (review of 21 December 2026).
    const parentOf = new Map(r.parents.map((l) => l.split(" ")));
    for (const s of servers) {
      if (!parentOf.has(s.owner)) parentOf.set(s.owner, "Tool");
      for (const p of s.pins) if (!parentOf.has(`${s.owner}.${p.method}`)) parentOf.set(`${s.owner}.${p.method}`, "Tool");
    }
    const narrower = (g, cap) => g === cap || cap.startsWith(`${g}.`);
    const covers = (g, cap) => narrower(g, cap) || (parentOf.has(cap) && narrower(g, parentOf.get(cap)));
    for (const cap of r.uses) {
      if (grant.some((g) => covers(g, cap))) continue;
      const lines = reach.filter((x) => covers(cap, x.capability)).flatMap((x) => x.calls.map((k) => k.line));
      refused.push({ reason: "not granted", capability: cap, lines, message: `the program uses \`${cap}\`, which this run doesn't grant` });
    }
    const live = servers.filter((s) => s.live !== undefined);
    if (live.length > 0) {
      const changed = await (inline ? c.request.bind(c) : ask)({ command: "codemode", tools: handed, live: live.map((s) => ({ server: s.server, list: listText(s.live) })) });
      if (!changed.ok) throw new Error(changed.stderr.replace(/^error: /, "").trim());
      for (const ch of changed.changed) {
        const owner = pascal(ch.server);
        const reached = reach.find((x) => x.capability === `${owner}.${ch.method}`);
        if (!reached) continue;
        const date = (servers.find((s) => s.server === ch.server).source.match(/^\/\/ cairn:tools \S+ (\S+)/) ?? [])[1];
        refused.push({
          reason: ch.why === "gone" ? "tool gone" : "tool changed",
          tool: ch.tool,
          server: ch.server,
          lines: reached.calls.map((k) => k.line),
          message: ch.why === "gone" ? `\`${ch.server}\` no longer has the tool \`${ch.tool}\`, pinned on ${date}` : `\`${ch.server}\`'s tool \`${ch.tool}\` has changed since it was pinned on ${date}: generate its declarations again and review them`,
        });
      }
    }
    // A trace of another program, compiler or tool is stale (decision 0089, A-S3).
    const programHash = sha(code);
    const reachedPins = Object.fromEntries(
      reach.map((x) => {
        const s = servers.find((y) => y.server === x.server);
        return [x.capability, s.pins.find((p) => `${s.owner}.${p.method}` === x.capability)?.hash];
      }),
    );
    if (replaying) {
      const { trace, changed: tryingAFix } = replaying;
      if (trace.program !== programHash && !tryingAFix) refused.push({ reason: "stale trace", message: "the program isn't the one recorded: replay it with `changed: true` to try it against the recorded answers" });
      if (trace.compiler !== c.version && !tryingAFix) refused.push({ reason: "stale trace", message: `the trace was recorded with Cairn ${trace.compiler}, and this is ${c.version}` });
      // Every tool the program reaches is held to the trace: one the trace doesn't name is
      // as stale as one whose definition changed (review of 20 December 2026).
      const recorded = trace.tools !== null && typeof trace.tools === "object" ? trace.tools : {};
      for (const [cap, hash] of Object.entries(reachedPins)) {
        // A changed program may reach a tool the recorded one didn't: it diverges where it
        // first calls it, which is what trying a fix is for.
        if (!Object.hasOwn(recorded, cap)) {
          if (!tryingAFix) refused.push({ reason: "stale trace", capability: cap, message: `the program reaches \`${cap}\`, which the trace doesn't name` });
        }
        else if (recorded[cap] !== hash) refused.push({ reason: "stale trace", capability: cap, message: `the tool \`${cap}\` isn't the one recorded: its definition changed` });
      }
    }
    if (refused.length > 0) return { outcome: "refused", refused, reach, output: "", steps: 0, calls: {}, failures: [] };
    // A program that calls none of a server's tools needs no way to call them.
    const without = replaying ? undefined : servers.find((v) => v.call === undefined && reach.some((x) => x.server === v.server));
    if (without) throw new TypeError(`this runner has no \`tools.${without.server}.call\`, which this program needs: without one it can check and replay a program, or run one that calls none of these tools`);

    // A replay that parts from its trace stops there: the run is over, whatever the program
    // was waiting for.
    let stopRun;
    const stopped = new Promise((resolve) => (stopRun = resolve));
    const recorded = [];
    // Every call, for what went wrong with it: an answer is kept only in a trace.
    const all = [];
    let next = 0;
    // How a recorded call came out, and when among the others: two tasks' answers can come in
    // either order, and a replay gives them in the same one. Nothing is written to a trace
    // once its run is over.
    let settled = 0;
    const settle = (entry, how) => {
      if (!clock.over) Object.assign(entry, how, { settled: settled++ });
    };
    const answers = replaying ? inOrder(replaying.changed, inline ? () => stopRun({ outcome: "budget", output: "", steps: null, budget: { limit: "time", max: limits.ms } }) : null, limits.ms) : null;
    // A tool call, made or, in a replay, answered from the trace. What a program sends, and how
    // often, was held to its budget where it runs (`codemode-worker.mjs`), so nothing past it
    // reaches this thread, whose memory and time are the host's (the audit's 5-2).
    const made = {};
    // The calls stopped there, the first hundred of them: the program was told of each.
    const stoppedAt = (module, method, step, message) => {
      const s = servers.find((x) => `tools:${x.server}` === module);
      const pin = s?.pins.find((p) => p.method === method);
      if (pin && !clock.over) all.push({ capability: `${s.owner}.${method}`, tool: pin.tool, step, failed: { name: "Error", message } });
    };
    // Whether the run is over, and its clock, which stops while a call waits for a yes.
    const clock = { hold() {}, release() {}, spent: () => false, over: false };
    const callTool = async (module, method, args, step, shown) => {
      const s = servers.find((x) => `tools:${x.server}` === module);
      const pin = s?.pins.find((p) => p.method === method);
      if (!pin) throw Object.assign(new Error(`no such tool: ${module} ${method}`), { name: "Error" });
      const cap = `${s.owner}.${method}`;
      if (!grant.some((g) => covers(g, cap))) throw new Error(`\`${cap}\` isn't granted to this run`);
      // Its result is already the host's, so nothing more is made, asked or written down.
      if (clock.over || clock.spent()) throw new Error("the run has ended");
      if (replaying) {
        const at = next++;
        const expected = replaying.trace.calls[at];
        if (!expected || expected.capability !== cap || expected.arguments !== args) {
          stopRun({
            outcome: "diverged",
            output: "",
            steps: step,
            diverged: { at, expected: expected ? { capability: expected.capability, arguments: shorter(expected.arguments) } : null, got: { capability: cap, arguments: shorter(args) } },
          });
          return new Promise(() => {});
        }
        if (expected.made) made[cap] = (made[cap] ?? 0) + 1;
        const entry = { capability: cap, tool: pin.tool, step, made: expected.made };
        all.push(entry);
        await answers.turn(expected.settled);
        Object.assign(entry, { settled: expected.settled, failed: expected.failed });
        if (expected.failed) throw Object.assign(new Error(expected.failed.message), { name: expected.failed.name });
        return expected.answer;
      }
      // Recorded before it is made or refused, so a replay gives the program the same.
      const entry = { capability: cap, tool: pin.tool, step };
      if (record) {
        entry.arguments = args;
        recorded.push(entry);
      }
      all.push(entry);
      const failed = (e) => {
        settle(entry, { failed: { name: "Error", message: words(e) } });
        return e;
      };
      // Asked for within its budget, so a program can't ask a person more often than that
      // either. Only `true` is a yes; an error while asking is a no (decision 0097).
      if (approve !== undefined) {
        let said;
        clock.hold();
        try {
          said = await approve({ server: s.server, tool: pin.tool, capability: cap, arguments: shown ?? args, step });
        } catch (e) {
          said = `asking failed: ${words(e)}`;
        } finally {
          await clock.release();
        }
        // The run may have ended while a person thought: nothing is called for it then.
        if (clock.over) throw new Error("the run ended before the call was approved");
        if (said !== true) throw failed(new Error(`not approved${typeof said === "string" && said !== "" ? `: ${said}` : ""}`));
      }
      made[cap] = (made[cap] ?? 0) + 1;
      entry.made = true;
      let answer;
      try {
        answer = await s.call(pin.tool, args);
      } catch (e) {
        throw failed(e);
      }
      if (typeof answer !== "string") throw failed(new Error(`\`${pin.tool}\`'s answer isn't JSON text`));
      settle(entry, record ? { answer } : {});
      return answer;
    };
    const job = {
      loader: r.loader,
      wasm,
      steps: limits.steps,
      output: limits.output,
      sent: limits.sent,
      memoryMb: limits.memoryMb,
      calls: limits.calls,
      // Whether a person is shown each call's arguments first.
      asks: approve !== undefined && !replaying,
      grant,
      // The limits of calls that cover each tool.
      covering: Object.fromEntries(servers.flatMap((s) => s.pins.map((p) => [`tools:${s.server} ${p.method}`, Object.keys(limits.calls).filter((k) => covers(k, `${s.owner}.${p.method}`))]))),
      servers: Object.fromEntries(servers.map((s) => [`tools:${s.server}`, s.pins.map((p) => p.method)])),
      // The tools the grant covers (decision 0093, section 1, the third of the three things
      // that hold a program to its grant): every other binding is handed a function that
      // refuses, so the program loads and the server is never reached.
      granted: servers.flatMap((s) => s.pins.filter((p) => grant.some((g) => covers(g, `${s.owner}.${p.method}`))).map((p) => `tools:${s.server} ${p.method}`)),
    };
    const ended = inline ? await runInline(job, callTool, stoppedAt, stopped) : await runInProcess(job, limits, callTool, stoppedAt, stopped, clock);
    clock.over = true;
    answers?.stop();
    const failures = all
      .filter((e) => e.failed || e.settled === undefined)
      .map((e) => ({
        tool: e.tool,
        capability: e.capability,
        step: e.step,
        made: e.made === true,
        message: e.failed ? e.failed.message : e.made ? "no answer before the run ended: it may still have been done" : "the run ended before it was allowed",
      }));
    const result = { ...ended, reach, calls: made, failures, ...(inline ? { inline: "time and memory aren't limited inline: only steps, calls, what they send, buffers and output" } : {}) };
    if (record) {
      result.trace = {
        cairnTrace: TRACE_VERSION,
        compiler: c.version,
        program: programHash,
        tools: reachedPins,
        grant,
        budget: limits,
        calls: recorded,
        outcome: result.outcome,
        steps: result.steps,
        output: sha(result.output),
      };
    }
    if (replaying) {
      const { trace } = replaying;
      result.replayed = true;
      result.matches = result.outcome === trace.outcome && result.steps === trace.steps && sha(result.output) === trace.output && next === trace.calls.length;
    }
    return result;
  }

  return { signatures, check, run, replay };
}

async function runInline(job, callTool, stoppedAt, stopped) {
  let printed = "";
  const onOutput = (text) => (printed += text);
  return Promise.race([execute({ ...job, call: callTool, onStopped: stoppedAt, onOutput }), stopped.then((result) => ({ ...result, output: printed }))]);
}

/**
 * A replay's answers, given in the order the run got them: each call waits its turn, and turns
 * come one to a pass of the event loop, as answers from a server do. A call the run ended
 * without an answer to never gets one. A changed program may not make the call whose turn it
 * is, so when nothing has happened for a moment the next one there is goes. Inline there is no
 * clock to end a program that waits for ever, so `stuck` is called after `ms`.
 */
function inOrder(changed, stuck, ms) {
  const waiting = new Map();
  let turn = 0;
  let going = false;
  // Once stopped it sets no timer again: one would keep the host's process alive.
  let over = false;
  let quiet, long;
  const watch = () => {
    if (over) return;
    clearTimeout(quiet);
    clearTimeout(long);
    if (stuck) long = setTimeout(stuck, ms);
    if (changed) quiet = setTimeout(() => {
      if (waiting.size === 0) return;
      turn = Math.min(...waiting.keys());
      pump();
    }, 50);
  };
  const pump = () => {
    if (over || going || !waiting.has(turn)) return;
    going = true;
    setImmediate(() => {
      going = false;
      if (over) return;
      const go = waiting.get(turn);
      waiting.delete(turn);
      turn += 1;
      go();
      watch();
      pump();
    });
  };
  return {
    turn: (n) => new Promise((resolve) => {
      if (Number.isSafeInteger(n)) waiting.set(n, resolve);
      watch();
      pump();
    }),
    stop: () => ((over = true), clearTimeout(quiet), clearTimeout(long)),
  };
}

/**
 * The time a run has: `ms` from its start, a tool's own time included. While a call waits for
 * a person (`hold`), only the time the program is busy counts, as its process reports it: a
 * program that asked and then looped in another task would otherwise loop for as long as the
 * person took to answer. Time already spent when a yes comes ends the run before the call it
 * allowed is made. `watch(on)` asks for reports as they come, and `report()` for one now.
 */
function makeClock(ms, { watch, report }, ended) {
  let left = ms;
  let at = performance.now();
  let waiting = 0;
  // The last report while waiting: what is between two is charged.
  let base = null;
  let timer;
  const check = () => (left <= 0 && ended(), left <= 0);
  const charge = () => {
    const now = performance.now();
    if (waiting === 0) left -= now - at;
    at = now;
  };
  const arm = () => {
    clearTimeout(timer);
    if (waiting > 0) return;
    timer = setTimeout(() => {
      charge();
      if (!check()) arm();
    }, Math.max(left, 1));
  };
  arm();
  return {
    hold: () => {
      charge();
      waiting += 1;
      if (waiting > 1) return;
      base = null;
      arm();
      watch(true);
    },
    reported: (r) => {
      if (waiting === 0) return;
      if (base !== null) left -= Math.max(0, r.busy - base);
      base = r.busy;
      check();
    },
    release: async () => {
      await report();
      waiting -= 1;
      if (waiting === 0) {
        watch(false);
        at = performance.now();
      }
      if (!check()) arm();
    },
    // Whether its time is up, which ends it: a host too busy to run the timer may read a
    // call first (review of 22 December 2026: a tool was called after its run had ended).
    spent: () => (charge(), check()),
    stop: () => clearTimeout(timer),
  };
}

/**
 * The compiler in a thread of its own, one request at a time, each for at most `ms`. One that
 * takes longer ends its thread, and the next request starts another. The thread doesn't keep
 * the host's process alive but while a request waits.
 */
function checker(ms) {
  let worker;
  let last = Promise.resolve();
  const one = (input) =>
    new Promise((resolve, reject) => {
      const w = (worker ??= new Worker(new URL("./codemode-worker.mjs", import.meta.url), { workerData: { cairnCompiler: module }, execArgv: [] }));
      const done = (settle, value, gone) => {
        clearTimeout(timer);
        w.off("message", answered).off("error", failed).off("exit", exited);
        w.unref();
        if (gone) {
          worker = undefined;
          // An error after this is nobody's: the thread is being ended.
          w.on("error", () => {});
          w.terminate();
        }
        settle(value);
      };
      const answered = (m) => (m.ok ? done(resolve, m.reply) : done(reject, Object.assign(new Error(m.message), { name: m.name })));
      const failed = (e) => done(reject, e, true);
      const exited = () => done(reject, new Error("the compiler's thread stopped"), true);
      const timer = setTimeout(() => done(resolve, tooSlow(ms), true), ms);
      w.on("message", answered).on("error", failed).on("exit", exited);
      w.ref();
      w.postMessage(input);
    });
  return (input) => {
    const next = last.then(() => one(input));
    last = next.catch(() => {});
    return next;
  };
}

// What the compiler would say of a program it had no time for.
const tooSlow = (ms) => ({
  ok: true,
  report: {
    diagnostics: [
      {
        code: "C0118",
        severity: "error",
        message: `this program took more than ${ms / 1000} seconds to check`,
        file: "src/main.crn",
        span: { start: 0, end: 0, line: 1, column: 1, endLine: 1, endColumn: 1 },
        notes: ["write a shorter or simpler one"],
        fixes: [],
      },
    ],
    reach: [],
    externs: [],
  },
  uses: [],
  parents: [],
});

/** How long a run's process may take to start: one takes a few hundredths of a second. */
const START_MS = 30_000;

/**
 * Runs a program in a process of its own (`codemode-child.mjs`), which is killed when the run
 * is over. A thread of the host's wasn't enough: a program that kept long strings made V8 end
 * the whole process, and one long search of a string went on after its time (the review of
 * the fixes to Phase 5's security audit). The process is given nothing of the host's: an
 * empty environment, no flags, and no way to write but the messages read here.
 */
function runInProcess(job, limits, callTool, stoppedAt, stopped, clock) {
  return new Promise((resolve) => {
    let settled = false;
    let time;
    // What it has printed so far, which a run stopped for time or memory still hands back.
    let printed = "";
    let child;
    // A message to a process that has just ended is lost, which its end already says.
    const send = (m) => {
      if (!settled && child.connected) child.send(m, () => {});
    };
    const reports = new Map();
    let asked = 0;
    const finish = (result) => {
      if (settled) return;
      settled = true;
      clearTimeout(starting);
      time?.stop();
      // Nothing holds or releases a clock that has stopped.
      clock.hold = clock.release = clock.spent = () => {};
      clock.over = true;
      for (const answer of reports.values()) answer();
      child?.kill("SIGKILL");
      resolve(result);
    };
    // The host's trouble and not the program's, which hasn't begun until its process says so.
    let begun = false;
    const failed = (message) => finish({ outcome: "unable", output: printed, steps: begun ? null : 0, unable: { message } });
    const starting = setTimeout(() => failed("the runner's process didn't start"), START_MS);
    try {
      child = fork(join(here, "codemode-child.mjs"), [], {
        // Electron's own program is Node only when told so, and Windows starts nothing
        // without its root.
        env: { ELECTRON_RUN_AS_NODE: "1", ...(process.platform === "win32" ? { SystemRoot: process.env.SystemRoot } : {}) },
        execArgv: [],
        stdio: ["ignore", "ignore", "ignore", "ipc"],
        serialization: "json",
        windowsHide: true,
      });
    } catch (e) {
      return failed(`the runner's process couldn't start: ${words(e)}`);
    }
    stopped.then((result) => finish({ ...result, output: printed }));
    child.on("message", async (m) => {
      if (settled) return;
      if (m.type === "started") {
        begun = true;
        clearTimeout(starting);
        time = makeClock(
          limits.ms,
          {
            watch: (on) => send({ type: "watch", on }),
            report: () =>
              new Promise((answer) => {
                if (settled) return answer();
                const id = ++asked;
                reports.set(id, answer);
                send({ type: "report", id });
              }),
          },
          () => finish({ outcome: "budget", output: printed, steps: null, budget: { limit: "time", max: limits.ms } }),
        );
        clock.hold = time.hold;
        clock.release = time.release;
        clock.spent = time.spent;
      } else if (m.type === "report") {
        time.reported(m);
        reports.get(m.id)?.();
        reports.delete(m.id);
      } else if (m.type === "done") finish({ ...m.done, output: printed });
      else if (m.type === "printed") printed += m.s;
      else if (m.type === "stopped") stoppedAt(m.module, m.method, m.step, m.message);
      else if (m.type === "call") {
        try {
          const text = await callTool(m.module, m.method, m.args, m.step, m.shown);
          send({ id: m.id, ok: true, text });
        } catch (e) {
          send({ id: m.id, ok: false, name: "Error", message: words(e) });
        }
      }
    });
    child.on("error", (e) => failed(`the runner's process couldn't start: ${e.message}`));
    // V8 ends its process when it has no memory left, and a system short of it ends it from
    // outside: either is a signal, or the code a shell gives one. Before the program has begun it
    // has used none.
    child.on("exit", (code, signal) => {
      if (begun && (signal !== null || code >= 128)) finish({ outcome: "budget", output: printed, steps: null, budget: { limit: "memory", max: limits.memoryMb } });
      else failed(begun ? "the runner's process stopped before the program ended" : "the runner's process stopped before the program began");
    });
    // One that couldn't start has no way to be sent anything, and says so by its error.
    send({ ...job, wasm: Buffer.from(job.wasm).toString("base64") });
  });
}
