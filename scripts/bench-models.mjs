// Milestone 9 of Phase 3: how well models write Cairn (decision 0033).
//
//   node scripts/bench-models.mjs --models <id,...> [--tasks <id,...>] [--conditions plain,mcp]
//        [--repeats N] [--rounds N] [--max-dollars X] [--out results.json] [--cairn <compiler>]
//   node scripts/bench-models.mjs --validate [--cairn <compiler>]
//
// Each task in bench/models/tasks/ is a short description (task.md), a reference solution
// (solution.crn) and hidden tests (tests.crn). A model is given a primer on Cairn (the spec's
// chapters on syntax and types) and the description, and answers with a file of Cairn. The
// harness adds the hidden tests and runs them with `cairn test`. If they fail, the model is
// told what the compiler or the tests said, and tries again, up to --rounds times in all.
//
// Two conditions:
//   plain  the model writes on its own and hears from the compiler only after each answer
//   mcp    while writing, it may also ask the compiler through `cairn mcp` (check, explain,
//          types, outline...), which runs in a folder holding nothing but what it sends
//
// What is measured, per attempt: whether the first answer passes, after how many rounds it
// passed (or that it never did), tokens in and out, tool calls, and what it cost.
//
// Money: a model with a price is only run with --max-dollars, and the harness stops before
// a request that could take the total past it. A model with no price in models.json isn't
// run at all. The price is the highest the provider charges (some charge more at busy hours);
// when the provider says what a request cost (`usage.cost`, as OpenRouter does), that is what
// is counted. Keys come from environment variables named in models.json; the harness never
// prints or writes them. Results are written after every attempt, and a run given the same
// --out again skips the attempts already there, so a run can be spread over days.

import { spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const TASKS = join(ROOT, "bench/models/tasks");
const USAGE =
  "Usage: node scripts/bench-models.mjs --models <id,...> [--tasks <id,...>] [--conditions plain,mcp] [--repeats N] [--rounds N] [--max-dollars X] [--out <file>] [--cairn <compiler>] [--models-file <file>] [--quiet]\n" +
  "       node scripts/bench-models.mjs --validate [--cairn <compiler>]";

/** How many tool calls a model may make while writing one answer. */
const MAX_TOOL_CALLS = 12;
/** The most a model may write in one reply. */
const MAX_OUTPUT_TOKENS = 16_000;
/** How long the hidden tests may run. */
const TEST_SECONDS = Number(process.env.CAIRN_BENCH_TEST_SECONDS) || 20;
/** How long to wait for one answer: a large model on a busy host can take over ten minutes. */
const REQUEST_SECONDS = Number(process.env.CAIRN_BENCH_REQUEST_SECONDS) || 1800;
/** The longest tool answer passed back to a model, in characters. */
const MAX_TOOL_TEXT = 20_000;
/** The tools a model may call. `test` is left out: it runs files on disk, and the model writes none. */
const TOOLS = ["check", "type_at", "definition", "references", "outline", "docs", "explain"];

class BudgetReached extends Error {}

function fail(message, code = 2) {
  console.error(message);
  process.exit(code);
}

function parseArgs(argv) {
  const o = { conditions: ["plain", "mcp"], repeats: 1, rounds: 4, tasks: null, models: null };
  const value = (i) => argv[i + 1] ?? fail(`${argv[i]} needs a value\n${USAGE}`);
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--validate") o.validate = true;
    else if (a === "--quiet") o.quiet = true;
    else if (a === "--models") o.models = value(i++).split(",");
    else if (a === "--tasks") o.tasks = value(i++).split(",");
    else if (a === "--conditions") o.conditions = value(i++).split(",");
    else if (a === "--repeats") o.repeats = Number(value(i++));
    else if (a === "--rounds") o.rounds = Number(value(i++));
    else if (a === "--max-dollars") o.maxDollars = Number(value(i++));
    else if (a === "--out") o.out = resolve(value(i++));
    else if (a === "--cairn") o.cairn = resolve(value(i++));
    else if (a === "--models-file") o.modelsFile = resolve(value(i++));
    else fail(`unknown option ${a}\n${USAGE}`);
  }
  for (const c of o.conditions) if (c !== "plain" && c !== "mcp") fail(`unknown condition ${c}: plain or mcp`);
  for (const [k, v] of [["--repeats", o.repeats], ["--rounds", o.rounds]]) {
    if (!Number.isInteger(v) || v < 1) fail(`${k} must be a whole number of 1 or more`);
  }
  if (o.maxDollars !== undefined && !(o.maxDollars >= 0)) fail("--max-dollars must be a number of 0 or more");
  o.cairn ??= join(ROOT, "target/debug/cairn");
  if (!existsSync(o.cairn)) fail(`no compiler at ${o.cairn}: build it, or name one with --cairn`);
  if (!o.validate && !o.models) fail(`name the models to run with --models\n${USAGE}`);
  return o;
}

// ------------------------------------------------------------------ tasks, models, primer

function loadTasks(only) {
  const ids = readdirSync(TASKS).filter((d) => existsSync(join(TASKS, d, "task.md"))).sort();
  const tasks = ids.map((id) => {
    const read = (f) => readFileSync(join(TASKS, id, f), "utf8");
    const meta = existsSync(join(TASKS, id, "meta.json")) ? JSON.parse(read("meta.json")) : {};
    return { id, prompt: read("task.md"), solution: read("solution.crn"), tests: read("tests.crn"), meta };
  });
  if (!only) return tasks;
  const unknown = only.filter((id) => !ids.includes(id));
  if (unknown.length) fail(`no such task: ${unknown.join(", ")} (there are ${ids.join(", ")})`);
  return tasks.filter((t) => only.includes(t.id));
}

function loadModels(only, file) {
  const all = JSON.parse(readFileSync(file ?? join(ROOT, "bench/models/models.json"), "utf8")).models;
  const unknown = only.filter((id) => !all.some((m) => m.id === id));
  if (unknown.length) fail(`no such model in bench/models/models.json: ${unknown.join(", ")}`);
  return only.map((id) => all.find((m) => m.id === id));
}

function primer() {
  const parts = ["bench/models/primer.md", "spec/01-syntax.md", "spec/02-types.md"].map((f) =>
    readFileSync(join(ROOT, f), "utf8"),
  );
  const text = parts.join("\n\n---\n\n");
  return { text, hash: createHash("sha256").update(text).digest("hex").slice(0, 12) };
}

const ANSWER =
  "Reply with the complete Cairn file in one ```cairn code block: every declaration the task asks for, and nothing that runs at the top level. Don't write tests: hidden tests are added to your file and run.";

function systemPrompt(primerText, condition) {
  const tools =
    condition === "mcp"
      ? "\n\nWhile you work you may ask the Cairn compiler about your code with the tools you have. Pass your draft as `text`, with `file` set to \"solution.crn\". Only your final answer counts."
      : "";
  return `${primerText}\n\n---\n\n${ANSWER}${tools}`;
}

/**
 * The answer in a reply: the longest ```cairn block, or the longest code block of any kind;
 * null if there is none. The longest, not the last, so that a short example of how to call
 * it, written after the answer, isn't taken for the answer.
 */
export function extractCode(text) {
  // Fences are lines, as in Markdown: a block closes at a fence at least as long as the one
  // that opened it (so a fence inside a doc comment, `/// ```cairn`, stays part of the code),
  // or at one ending a line of code. A block left open at the end runs to the end.
  const blocks = [];
  let open = null;
  let inText = false;
  for (const line of String(text).split("\n")) {
    // Inside a `"""` string, a fence is text.
    if (open !== null && inText) {
      open.lines.push(line);
      if ((line.match(/"""/g) ?? []).length % 2 === 1) inText = false;
      continue;
    }
    if (open !== null && (line.match(/"""/g) ?? []).length % 2 === 1) inText = true;
    if (open === null) {
      const m = line.match(/^\s*(`{3,})\s*([A-Za-z]*)/);
      if (m) open = { fence: m[1].length, lang: m[2].toLowerCase(), lines: [] };
      continue;
    }
    const close = line.match(/^\s*(`{3,})\s*$/);
    if (close && close[1].length >= open.fence) {
      blocks.push(open);
      open = null;
      continue;
    }
    const trailing = line.match(/^(.*?\S)\s*(`{3,})\s*$/);
    if (trailing && trailing[2].length >= open.fence && !/^\s*\/\//.test(line)) {
      open.lines.push(trailing[1]);
      blocks.push(open);
      open = null;
      continue;
    }
    open.lines.push(line);
  }
  if (open) blocks.push(open);
  if (!blocks.length) return null;
  const cairn = blocks.filter((b) => ["cairn", "crn"].includes(b.lang));
  const body = (b) => b.lines.join("\n") + "\n";
  return body((cairn.length ? cairn : blocks).reduce((a, b) => (body(b).length > body(a).length ? b : a)));
}

/**
 * Names an answer may never declare: what the hidden tests and the harness's own tests lean
 * on. Each task adds every other name its hidden tests use that its reference solution
 * doesn't declare (`protectedFor`).
 */
const PROTECTED = ["Assert", "Math", "Console", "Some", "None", "Ok", "Err", "panic"];

/**
 * The names a file declares at the top level, as the compiler reads them from its syntax tree
 * (`cairn check --emit names`): types, functions and `extend` targets, and every name a
 * top-level `let` or `var` binds, through any pattern. Modifiers, attributes and the shape of
 * a return type can't hide one; an enum's cases aren't declarations.
 */
function declaredNames(cairn, file, cwd) {
  const r = cairnRun(cairn, ["check", "--emit", "names", file], cwd);
  return r.stdout
    .split("\n")
    .filter((line) => line && !line.startsWith("== ") && !line.startsWith("Checked "))
    .map((line) => {
      const [kind, ...rest] = line.split(" ");
      return { kind, name: rest.join(" ") };
    });
}

/**
 * What `task`'s answer may declare. `banned`: names it may not declare at all, the fixed ones
 * and every other name the hidden tests use that the reference solution doesn't declare.
 * `required`: each name the hidden tests use that the reference does declare, with what it
 * is there (`record`, `enum`, `fn`...). The tests build their expected values with those, so
 * an answer must declare each the same way: a record turned into a function that ignores its
 * arguments would make every expected value the same, and a wrong answer match them.
 */
function protectedFor(cairn, task) {
  if (task.protected) return task.protected;
  const banned = new Set(PROTECTED);
  const required = new Map();
  // Without a reference solution there is no telling what the task asks the answer to
  // declare, so only the fixed names are protected.
  if (task.solution) {
    // The tests without their strings and comments; a name after `.` is a member.
    const code = task.tests.replace(/"(?:[^"\\]|\\.)*"/g, '""').replace(/\/\/.*$/gm, "");
    const used = new Set([...code.matchAll(/(?<![.\w])([A-Z]\w*)/g)].map((m) => m[1]));
    for (const name of used) banned.add(name);
    const dir = mkdtempSync(join(tmpdir(), "cairn-bench-reference-"));
    try {
      writeFileSync(join(dir, "reference.crn"), task.solution);
      for (const { kind, name } of declaredNames(cairn, "reference.crn", dir)) {
        if (PROTECTED.includes(name)) continue;
        banned.delete(name);
        if (used.has(name) && kind !== "extend") required.set(name, kind);
      }
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  }
  task.protected = { banned, required };
  return task.protected;
}

/**
 * Two tests added after the hidden ones, which must fail with the real `Assert`'s message.
 * One that passes means the answer changed what `Assert` does. They back up the check on
 * declared names; they can't replace it, since a fake `Assert` can be written to fail them.
 */
const CANARIES = [
  ["harness canary: Assert.Equal fails", "Assert.Equal(1, 2);", "Assert.Equal failed"],
  ["harness canary: Assert.True fails", "Assert.True(false);", "Assert.True failed"],
];

/** The protected names an answer declares at the top level, from the compiler's outline. */
function declaresProtected(cairn, dir, task) {
  const { banned, required } = protectedFor(cairn, task);
  const declared = declaredNames(cairn, "solution.crn", dir);
  const shadowed = [...new Set(declared.filter((d) => banned.has(d.name)).map((d) => d.name))].sort();
  const reshaped = [];
  for (const [name, kind] of required) {
    const kinds = new Set(declared.filter((d) => d.name === name && d.kind !== "extend").map((d) => d.kind));
    // Not declared at all is left to the compiler: the tests won't compile. A function may
    // be written as a named lambda (`let F = (int x) => ...`); a type keeps its kind.
    const allowed = kind === "fn" ? ["fn", "let"] : [kind];
    if (kinds.size && ![...kinds].every((k) => allowed.includes(k))) reshaped.push({ name, kind, as: [...kinds].sort() });
  }
  return { shadowed, reshaped };
}

/** What the builder says about code that `cairn check` accepts but a later phase builds. */
function laterPhaseText(cairn, dir) {
  const r = cairnRun(cairn, ["build", "solution.crn"], dir);
  return `${r.stderr}${r.stdout}`.replaceAll(dir + "/", "").trim();
}

// ------------------------------------------------------------------ running the compiler

/** The names of the environment variables that hold API keys (from models.json). */
const KEY_VARS = new Set();

/** This process's environment without any API key, for the processes it starts. */
function keyless() {
  return Object.fromEntries(Object.entries(process.env).filter(([name]) => !KEY_VARS.has(name)));
}

function cairnRun(cairn, args, cwd) {
  const r = spawnSync(cairn, args, { cwd, encoding: "utf8", timeout: (TEST_SECONDS + 30) * 1000, env: keyless() });
  return { status: r.status, stdout: r.stdout ?? "", stderr: r.stderr ?? "" };
}

/**
 * Runs the hidden tests against `code`, in `dir`, which the model can't see. Returns the
 * outcome and what to tell the model about it.
 */
export function evaluate(cairn, code, task, dir) {
  if (code === null) {
    return { outcome: "no-code", feedback: `Your reply had no code block. ${ANSWER}` };
  }
  writeFileSync(join(dir, "solution.crn"), code);
  const { shadowed, reshaped } = declaresProtected(cairn, dir, task);
  if (shadowed.length) {
    const names = shadowed.map((n) => `\`${n}\``).join(" and ");
    return {
      outcome: "tampers",
      feedback: `Your code declares ${names}, which the hidden tests use. Don't declare ${shadowed.length > 1 ? "those names" : "that name"}.`,
    };
  }
  if (reshaped.length) {
    const said = reshaped.map((r) => `\`${r.name}\` must be a ${r.kind === "fn" ? "function" : r.kind}, as the task shows, but your code declares it as ${r.as.map((k) => (k === "fn" ? "a function" : `a ${k}`)).join(" and ")}`);
    return { outcome: "tampers", feedback: `${said.join("; ")}.` };
  }
  const canaries = CANARIES.map(([name, body]) => `test "${name}" {\n    ${body}\n}\n`).join("\n");
  writeFileSync(join(dir, "submission.crn"), `${code.trimEnd()}\n\n${canaries}\n${task.tests}`);
  const r = cairnRun(cairn, ["test", "--format", "json", "--timeout", String(TEST_SECONDS), "--no-doc-tests", "submission.crn"], dir);
  let report;
  try {
    report = JSON.parse(r.stdout);
  } catch {
    return { outcome: "harness-error", feedback: null, detail: (r.stderr || r.stdout).slice(0, 2000) };
  }
  const file = report.files?.[0] ?? {};
  // `cairn test` skips a file that uses something only a later phase builds, and reports
  // no failures: that is not a pass.
  if (file.skipped) {
    return {
      outcome: "needs-later-phase",
      errors: ["C0301"],
      feedback: `Your code is valid Cairn, but it uses something the compiler can't build yet, so the tests couldn't run. Write it without that:\n\n${laterPhaseText(cairn, dir)}`,
    };
  }
  if (report.broken > 0 || file.error) {
    // The model's own file first, so that the line numbers are its own.
    const own = cairnRun(cairn, ["check", "solution.crn"], dir);
    const ownErrors = own.status !== 0;
    // `cairn check` writes the errors to standard error and the count to standard output.
    const text = ownErrors ? `${own.stderr}${own.stdout}` : String(file.error ?? "").replaceAll(dir + "/", "");
    const lines = code.trimEnd().split("\n").length;
    // Valid Cairn that a later phase of the compiler builds: `cairn check` accepts it, and
    // only the build refuses. That is the compiler's gap, not the model's mistake.
    if (!ownErrors && /^error\[C0301\]/m.test(text)) {
      return {
        outcome: "needs-later-phase",
        errors: ["C0301"],
        feedback: `Your code is valid Cairn, but it uses something the compiler can't build yet:\n\n${text.trim()}`,
      };
    }
    return {
      outcome: ownErrors ? "doesnt-compile" : "tests-dont-compile",
      errors: (text.match(/^error\[(C\d{4})\]/gm) ?? []).map((e) => e.slice(6, 11)),
      feedback: ownErrors
        ? `Your code doesn't compile:\n\n${text.trim()}`
        : `Your code compiles on its own, but the hidden tests can't use it (lines after ${lines} are the tests):\n\n${text.trim()}`,
    };
  }
  // Every test of a given name, in case the answer adds its own with the same name (a doc
  // comment's example becomes a test): any of them failing counts.
  const byName = new Map();
  for (const t of file.tests ?? []) byName.set(t.name, [...(byName.get(t.name) ?? []), t]);
  // A canary that passed means `Assert` no longer fails. One that failed some other way
  // (a timeout, a panic at the top of the file) is the answer's own trouble, which the
  // hidden tests will show too, unless every one of them passed: then it's suspect.
  const canaryRuns = CANARIES.map(([name, , message]) => ({ runs: byName.get(name) ?? [], message }));
  const canaryPassed = canaryRuns.some((c) => c.runs.some((t) => t.status === "passed"));
  const canariesRight = canaryRuns.every(
    (c) => c.runs.length && c.runs.every((t) => t.status === "failed" && String(t.message).startsWith(c.message)),
  );
  const tampers = { outcome: "tampers", feedback: "Your code changes how the hidden tests' `Assert` works. Don't declare anything the tests use." };
  if (canaryPassed) return tampers;
  // Only the hidden tests are judged, by name: tests the model wrote itself, though it was
  // asked not to, can't make it pass. A pass is every hidden test run and passed.
  const hidden = [...task.tests.matchAll(/^test "((?:[^"\\]|\\.)*)"/gm)].map((m) => m[1]);
  const notRun = hidden.filter((name) => !byName.has(name));
  if (hidden.length === 0 || notRun.length > 0) {
    return { outcome: "harness-error", feedback: null, detail: `hidden tests that didn't run: ${notRun.join(", ") || "(none found)"}` };
  }
  const failed = hidden.map((name) => byName.get(name).find((t) => t.status !== "passed") ?? null).filter((t) => t);
  if (failed.length === 0) return canariesRight ? { outcome: "passed", passed: hidden.length } : tampers;
  const said = failed.map((t) => {
    const values = t.left || t.right ? ` (got ${t.left}, expected ${t.right})` : "";
    return `- "${t.name}": ${t.message ?? t.status}${values}`;
  });
  return {
    outcome: "tests-fail",
    passed: hidden.length - failed.length,
    failed: failed.length,
    feedback: `Your code compiles, but ${failed.length} of ${hidden.length} hidden tests fail:\n${said.join("\n")}`,
  };
}

// ------------------------------------------------------------------ the compiler as an MCP server

/** A client for `cairn mcp`, started in `root`, which holds only what the model sends. */
class McpClient {
  constructor(cairn, root) {
    this.proc = spawn(cairn, ["mcp", "--root", root], { cwd: root, stdio: ["pipe", "pipe", "ignore"], env: keyless() });
    this.next = 1;
    this.pending = new Map();
    createInterface({ input: this.proc.stdout }).on("line", (line) => {
      let msg;
      try {
        msg = JSON.parse(line);
      } catch {
        return;
      }
      const waiting = this.pending.get(msg.id);
      if (!waiting) return;
      this.pending.delete(msg.id);
      waiting(msg);
    });
  }

  request(method, params) {
    const id = this.next++;
    this.proc.stdin.write(JSON.stringify({ jsonrpc: "2.0", id, method, params }) + "\n");
    return new Promise((ok, no) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        no(new Error(`cairn mcp didn't answer ${method} in 120 seconds`));
      }, 120_000);
      this.pending.set(id, (msg) => {
        clearTimeout(timer);
        msg.error ? no(new Error(msg.error.message)) : ok(msg.result);
      });
    });
  }

  async start() {
    await this.request("initialize", {
      protocolVersion: "2025-06-18",
      capabilities: {},
      clientInfo: { name: "cairn-bench", version: "1" },
    });
    this.proc.stdin.write(JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" }) + "\n");
    const { tools } = await this.request("tools/list", {});
    this.tools = tools.filter((t) => TOOLS.includes(t.name));
    return this;
  }

  async call(name, args) {
    if (!TOOLS.includes(name)) return `error: there is no tool called ${name}`;
    try {
      const r = await this.request("tools/call", { name, arguments: args });
      const text = (r.content ?? []).map((c) => c.text ?? "").join("\n");
      return ((r.isError ? "error: " : "") + text).slice(0, MAX_TOOL_TEXT);
    } catch (e) {
      return `error: ${e.message}`;
    }
  }

  close() {
    this.proc.kill();
  }
}

// ------------------------------------------------------------------ money

class Budget {
  constructor(limit) {
    this.limit = limit;
    this.spent = 0;
    /** The longest answer each model has given, in tokens. */
    this.longest = new Map();
  }
  /** Stops before a request that could take the total past the limit. */
  before(model, messages) {
    if (!model.price || this.limit === undefined) return;
    const worst = this.worst(model, messages);
    if (this.spent + worst > this.limit) {
      throw new BudgetReached(
        `the next request could cost $${worst.toFixed(4)}, and $${this.spent.toFixed(4)} of $${this.limit} is spent`,
      );
    }
  }
  add(dollars) {
    this.spent += dollars;
  }
  saw(model, tokensOut) {
    if (tokensOut > (this.longest.get(model) ?? 0)) this.longest.set(model, tokensOut);
  }
  /**
   * The most one request could cost: every input token, and the longest answer allowed, or
   * the longest this model has given if that is longer. Not every host keeps to the limit a
   * request sets: asked for at most 16,000 tokens, Qwen on Alibaba wrote 56,663.
   */
  worst(model, messages) {
    const inputTokens = JSON.stringify(messages).length / 3;
    const outputTokens = Math.max(MAX_OUTPUT_TOKENS, this.longest.get(model.id) ?? 0);
    return (inputTokens * model.price.input + outputTokens * model.price.output) / 1e6;
  }
}

/** A request that was sent but whose answer never arrived in full: the host may still charge for it. */
function mayHaveCost(e) {
  return Object.assign(new Error(`no full answer (${e.message}); the host may still have charged for it`), { mayHaveCost: true });
}

// ------------------------------------------------------------------ the models

/** A model behind an OpenAI-style chat completions API (OpenRouter, DeepSeek, Qwen, Kimi, GLM...). */
class ChatModel {
  constructor(model, { system, mcp, budget }) {
    this.model = model;
    this.key = process.env[model.key];
    if (!this.key) throw new Error(`the environment variable ${model.key} isn't set`);
    this.mcp = mcp;
    this.budget = budget;
    this.messages = [{ role: "system", content: system }];
    this.tools = mcp?.tools.map((t) => ({
      type: "function",
      function: { name: t.name, description: t.description, parameters: t.inputSchema },
    }));
  }

  async post(body) {
    const waits = [5, 20, 60];
    for (let attempt = 0; ; attempt++) {
      let res;
      try {
        res = await fetch(`${this.model.base}/chat/completions`, {
          method: "POST",
          headers: { Authorization: `Bearer ${this.key}`, "Content-Type": "application/json" },
          body: JSON.stringify(body),
          signal: AbortSignal.timeout(REQUEST_SECONDS * 1000),
        });
      } catch (e) {
        // A request that timed out was sent, and may have been answered and charged for, so
        // it isn't sent again.
        if (e.name === "TimeoutError") throw mayHaveCost(e);
        // Refused, or the host not found: nothing was sent, so nothing to pay for, and it's
        // tried again. Any other failure may have come after the request went out.
        const unsent = ["ECONNREFUSED", "ENOTFOUND", "EAI_AGAIN", "UND_ERR_CONNECT_TIMEOUT"].includes(e.cause?.code);
        if (!unsent) throw mayHaveCost(e);
        if (attempt >= waits.length) throw new Error(`the request failed: ${e.message}`);
        await new Promise((r) => setTimeout(r, waits[attempt] * 1000));
        continue;
      }
      if (res.ok) {
        try {
          return await res.json();
        } catch (e) {
          throw mayHaveCost(e);
        }
      }
      const text = (await res.text()).slice(0, 500);
      if ((res.status === 429 || res.status >= 500) && attempt < waits.length) {
        await new Promise((r) => setTimeout(r, waits[attempt] * 1000));
        continue;
      }
      throw new Error(`${this.model.base} answered ${res.status}: ${text}`);
    }
  }

  async say(text) {
    this.messages.push({ role: "user", content: text });
    const got = { text: "", tokensIn: 0, tokensOut: 0, toolCalls: 0, dollars: 0 };
    let stopTools = false;
    for (;;) {
      this.budget.before(this.model, this.messages);
      const body = { model: this.model.model, messages: this.messages, max_tokens: MAX_OUTPUT_TOKENS };
      if (this.tools && !stopTools) body.tools = this.tools;
      // Which of a model's hosts may answer (OpenRouter's `provider` field): the maker's own,
      // so every model runs as its maker serves it, at the price in models.json.
      if (this.model.route) body.provider = this.model.route;
      // OpenRouter says what a request cost only when asked.
      if (new URL(this.model.base).hostname === "openrouter.ai") body.usage = { include: true };
      let res;
      try {
        res = await this.post(body);
      } catch (e) {
        // An answer that never arrived may still be on the bill: count the most it could cost.
        if (e.mayHaveCost && this.model.price) this.budget.add(this.budget.worst(this.model, this.messages));
        throw e;
      }
      const u = res.usage ?? {};
      got.tokensIn += u.prompt_tokens ?? 0;
      got.tokensOut += u.completion_tokens ?? 0;
      this.budget.saw(this.model.id, u.completion_tokens ?? 0);
      // The host wrote more than the request allowed: the round says so.
      if ((u.completion_tokens ?? 0) > MAX_OUTPUT_TOKENS) got.overLimit = Math.max(got.overLimit ?? 0, u.completion_tokens);
      // What the provider says it charged, when it says (it knows about cached input and busy
      // hours); otherwise the tokens at the price in models.json, and the round says so.
      const listed = this.model.price
        ? ((u.prompt_tokens ?? 0) * this.model.price.input + (u.completion_tokens ?? 0) * this.model.price.output) / 1e6
        : 0;
      const billed = Number.isFinite(u.cost) && u.cost >= 0;
      if (!billed && this.model.price) got.atListPrice = (got.atListPrice ?? 0) + 1;
      const dollars = billed ? u.cost : listed;
      got.dollars += dollars;
      this.budget.add(dollars);
      const msg = res.choices?.[0]?.message ?? {};
      got.cutOff = res.choices?.[0]?.finish_reason === "length";
      const content = Array.isArray(msg.content) ? msg.content.map((c) => c.text ?? "").join("") : (msg.content ?? "");
      const calls = msg.tool_calls ?? [];
      // A reasoning model's thinking goes back with everything it said: some hosts refuse the
      // next request without it (Beam on Together refused a second round), and the rest
      // think better with it.
      const thinking = msg.reasoning_details ? { reasoning_details: msg.reasoning_details }
        : msg.reasoning ? { reasoning: msg.reasoning }
        : {};
      this.messages.push({ role: "assistant", content, ...thinking, ...(calls.length ? { tool_calls: calls } : {}) });
      if (!calls.length || !this.mcp) {
        got.text = content;
        return got;
      }
      // Every call gets an answer, or the API refuses the next request.
      for (const call of calls) {
        let answer;
        if (got.toolCalls >= MAX_TOOL_CALLS) {
          answer = "No more tool calls for this answer: give your final answer now.";
          stopTools = true;
        } else {
          got.toolCalls++;
          let args = {};
          try {
            args = JSON.parse(call.function?.arguments || "{}");
          } catch {
            answer = "error: the arguments weren't valid JSON";
          }
          answer ??= await this.mcp.call(call.function?.name, args);
        }
        this.messages.push({ role: "tool", tool_call_id: call.id, content: answer });
      }
    }
  }
}

/** Claude through Claude Code (`claude -p`), on the maintainer's subscription. */
const CLAUDE_FLAGS = ["--print", "--output-format", "--model", "--system-prompt", "--mcp-config", "--strict-mcp-config", "--allowedTools", "--disallowedTools", "--resume"];
const BUILT_IN_TOOLS = ["Bash", "BashOutput", "KillShell", "Edit", "MultiEdit", "Write", "Read", "Glob", "Grep", "LS", "WebFetch", "WebSearch", "Task", "Agent", "Skill", "ToolSearch", "SlashCommand", "NotebookEdit", "NotebookRead", "TodoWrite", "ExitPlanMode"];

class ClaudeCodeModel {
  constructor(model, { system, condition, workdir, privateDir, cairn }) {
    const claude = process.env.CAIRN_BENCH_CLAUDE || "claude";
    const help = spawnSync(claude, ["--help"], { encoding: "utf8", env: keyless() });
    if (help.error) throw new Error(`can't run ${claude}: install Claude Code's command, or name it with CAIRN_BENCH_CLAUDE`);
    // Every option this uses has to be one this version has, or the run would measure the wrong thing.
    const missing = CLAUDE_FLAGS.filter((f) => !help.stdout.includes(f));
    if (missing.length) throw new Error(`this version of ${claude} has no ${missing.join(", ")}`);
    this.claude = claude;
    this.model = model;
    this.system = system;
    this.workdir = workdir;
    this.mcp = condition === "mcp";
    this.config = join(privateDir, "mcp.json");
    const servers = this.mcp ? { cairn: { command: cairn, args: ["mcp", "--root", workdir] } } : {};
    writeFileSync(this.config, JSON.stringify({ mcpServers: servers }));
  }

  async say(text) {
    const args = [
      "--print", "--output-format", "json", "--model", this.model.model,
      "--system-prompt", this.system,
      "--strict-mcp-config", "--mcp-config", this.config,
      "--disallowedTools", BUILT_IN_TOOLS.join(","),
    ];
    if (this.mcp) args.push("--allowedTools", TOOLS.map((t) => `mcp__cairn__${t}`).join(","));
    if (this.session) args.push("--resume", this.session);
    const r = spawnSync(this.claude, args, { input: text, cwd: this.workdir, encoding: "utf8", timeout: 15 * 60_000, env: keyless() });
    let out;
    try {
      out = JSON.parse(r.stdout);
    } catch {
      throw new Error(`claude didn't answer in JSON: ${(r.stderr || r.stdout || "").slice(0, 500)}`);
    }
    if (out.is_error) throw new Error(`claude said: ${String(out.result).slice(0, 500)}`);
    this.session = out.session_id;
    const u = out.usage ?? {};
    return {
      text: out.result ?? "",
      tokensIn: (u.input_tokens ?? 0) + (u.cache_creation_input_tokens ?? 0) + (u.cache_read_input_tokens ?? 0),
      tokensOut: u.output_tokens ?? 0,
      toolCalls: Math.max(0, (out.num_turns ?? 1) - 1),
      dollars: 0,
      listPrice: out.total_cost_usd ?? 0,
    };
  }
}

/** Offline stand-ins, for testing the harness itself. */
class FakeModel {
  constructor(model, { task, condition, mcp }) {
    this.kind = model.id;
    this.task = task;
    this.condition = condition;
    this.mcp = mcp;
    this.turn = 0;
  }
  async say(text) {
    this.turn++;
    const got = { tokensIn: Math.ceil(text.length / 4), tokensOut: 0, toolCalls: 0, dollars: 0 };
    const broken = `${this.task.solution}\nlet broken: int = null;\n`;
    let code = this.task.solution;
    // What it is told after a wrong answer has to show the compiler's errors themselves.
    if (this.turn === 2 && this.condition === "plain" && !text.includes("error[C0113]")) {
      throw new Error(`the feedback didn't show the compiler's errors: ${text.slice(0, 300)}`);
    }
    if (this.kind === "fake-learner" && this.turn === 1) {
      if (this.condition === "mcp") {
        // Asks the compiler, and fixes what it says before answering.
        got.toolCalls++;
        const said = await this.mcp.call("check", { file: "solution.crn", text: broken });
        if (!said.includes("C0113")) throw new Error(`the compiler's answer was unexpected: ${said.slice(0, 300)}`);
      } else {
        code = broken;
      }
    }
    got.text = `Here it is.\n\n\`\`\`cairn\n${code}\`\`\`\n`;
    got.tokensOut = Math.ceil(got.text.length / 4);
    return got;
  }
}

// ------------------------------------------------------------------ one attempt

async function attempt({ model, task, condition, repeat, rounds, cairn, primerText, budget }) {
  const workdir = mkdtempSync(join(tmpdir(), "cairn-bench-work-"));
  const privateDir = mkdtempSync(join(tmpdir(), "cairn-bench-tests-"));
  const record = { model: model.id, task: task.id, difficulty: task.meta.difficulty, condition, repeat, passedRound: null, rounds: [] };
  const started = Date.now();
  const spentBefore = budget.spent;
  let mcp = null;
  try {
    const system = systemPrompt(primerText, condition);
    if (condition === "mcp" && model.provider !== "claude-code") mcp = await new McpClient(cairn, workdir).start();
    const ctx = { system, condition, workdir, privateDir, cairn, task, mcp, budget };
    const chat =
      model.provider === "fake" ? new FakeModel(model, ctx)
      : model.provider === "openai" ? new ChatModel(model, ctx)
      : model.provider === "claude-code" ? new ClaudeCodeModel(model, ctx)
      : null;
    if (!chat) throw new Error(`unknown provider ${model.provider}`);
    let say = `${task.prompt.trim()}\n\n${ANSWER}`;
    for (let round = 1; round <= rounds; round++) {
      const got = await chat.say(say);
      // The answer is kept with its round, so anyone can read what passed and what didn't.
      const answer = extractCode(got.text);
      const result = evaluate(cairn, answer, task, privateDir);
      if (answer === null && got.cutOff) {
        result.feedback = `Your reply was cut off at the length limit before it reached any code. Give the code first, with little else. ${ANSWER}`;
        result.cutOff = true;
      }
      const { feedback, ...kept } = result;
      record.rounds.push({ ...kept, answer, tokensIn: got.tokensIn, tokensOut: got.tokensOut, toolCalls: got.toolCalls, dollars: got.dollars, ...(got.listPrice ? { listPrice: got.listPrice } : {}), ...(got.atListPrice ? { atListPrice: got.atListPrice } : {}), ...(got.overLimit ? { overLimit: got.overLimit } : {}) });
      if (result.outcome === "passed") {
        record.passedRound = round;
        break;
      }
      if (result.outcome === "harness-error") {
        // Says nothing about the model: a run given the same file tries it again.
        record.error = `the harness failed: ${String(result.detail ?? "").slice(0, 300)}`;
        break;
      }
      say = `${feedback}\n\n${ANSWER}`;
    }
  } catch (e) {
    // Stopped by --max-dollars partway: the run ends, but what this attempt spent is kept.
    if (e instanceof BudgetReached) record.stopped = e.message;
    record.error = e.message;
  } finally {
    mcp?.close();
    rmSync(workdir, { recursive: true, force: true });
    rmSync(privateDir, { recursive: true, force: true });
    record.seconds = Math.round((Date.now() - started) / 100) / 10;
  }
  const sum = (k) => record.rounds.reduce((n, r) => n + (r[k] ?? 0), 0);
  // A round cut short by an error still cost what its requests cost, though it has no record.
  const dollars = Math.max(sum("dollars"), budget.spent - spentBefore);
  Object.assign(record, { tokensIn: sum("tokensIn"), tokensOut: sum("tokensOut"), toolCalls: sum("toolCalls"), dollars });
  return record;
}

// ------------------------------------------------------------------ the run

/** The commit the run started from: a build from a branch says `cairn 0.0.0`, which isn't enough. */
function commit() {
  const r = spawnSync("git", ["rev-parse", "--short", "HEAD"], { cwd: ROOT, encoding: "utf8" });
  return r.status === 0 ? r.stdout.trim() : null;
}

function summary(attempts) {
  const groups = new Map();
  for (const a of attempts) {
    const key = `${a.model}\t${a.condition}`;
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(a);
  }
  const rows = [["model", "condition", "attempts", "first try", "in the end", "rounds to pass", "hit a compiler gap", "tampered", "tokens per attempt", "tool calls", "dollars", "errors"]];
  for (const [key, list] of groups) {
    const [model, condition] = key.split("\t");
    const n = list.length;
    const passed = list.filter((a) => a.passedRound !== null);
    const pct = (k) => `${Math.round((100 * k) / n)}%`;
    const mean = (xs) => (xs.length ? xs.reduce((s, x) => s + x, 0) / xs.length : 0);
    rows.push([
      model, condition, String(n),
      pct(list.filter((a) => a.passedRound === 1).length),
      pct(passed.length),
      passed.length ? mean(passed.map((a) => a.passedRound)).toFixed(1) : "-",
      // Attempts where an answer was valid Cairn the compiler can't build yet: the
      // compiler's gap, shown apart so that it isn't read as the model's mistake.
      String(list.filter((a) => a.rounds.some((r) => r.outcome === "needs-later-phase")).length),
      String(list.filter((a) => a.rounds.some((r) => r.outcome === "tampers")).length),
      Math.round(mean(list.map((a) => a.tokensIn + a.tokensOut))).toLocaleString("en"),
      mean(list.map((a) => a.toolCalls)).toFixed(1),
      `$${list.reduce((s, a) => s + a.dollars, 0).toFixed(4)}`,
      String(list.filter((a) => a.error).length),
    ]);
  }
  const widths = rows[0].map((_, i) => Math.max(...rows.map((r) => r[i].length)));
  return rows.map((r) => r.map((c, i) => c.padEnd(widths[i])).join("  ")).join("\n");
}

function validate(cairn) {
  const dir = mkdtempSync(join(tmpdir(), "cairn-bench-validate-"));
  let bad = 0;
  try {
    for (const task of loadTasks(null)) {
      const problems = [];
      if (!/```cairn\n/.test(task.prompt)) problems.push("task.md shows no signature in a ```cairn block");
      if (!["easy", "medium", "hard"].includes(task.meta.difficulty)) problems.push("meta.json needs a difficulty: easy, medium or hard");
      if (!Array.isArray(task.meta.covers) || !task.meta.covers.length) problems.push("meta.json needs `covers`: what the task exercises");
      const r = evaluate(cairn, task.solution, task, dir);
      if (r.outcome !== "passed") problems.push(`the reference solution doesn't pass its tests: ${r.feedback ?? r.detail}`);
      if (!/^test "/m.test(task.tests)) problems.push("tests.crn has no tests");
      if (problems.length) {
        bad++;
        console.error(`${task.id}:\n  ${problems.join("\n  ")}`);
      }
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  if (bad) fail(`${bad} task(s) are broken`, 1);
  console.log(`Every task's reference solution passes its hidden tests.`);
}

async function main() {
  const o = parseArgs(process.argv.slice(2));
  if (o.validate) return validate(o.cairn);
  const tasks = loadTasks(o.tasks);
  const models = loadModels(o.models, o.modelsFile);
  for (const m of models) if (m.key) KEY_VARS.add(m.key);
  for (const m of models) {
    if (m.provider === "openai") {
      if (!m.price) fail(`${m.id} has no price in bench/models/models.json: check it on the provider's page and add it before a run`);
      const ok = (n) => typeof n === "number" && Number.isFinite(n) && n >= 0;
      if (!ok(m.price.input) || !ok(m.price.output)) {
        fail(`${m.id}'s price in bench/models/models.json must be {"input": <dollars>, "output": <dollars>} per million tokens`);
      }
      if (o.maxDollars === undefined) fail(`${m.id} costs money: say how much the run may spend with --max-dollars`);
      if (!m.model || m.model.startsWith("CHECK")) fail(`${m.id} has no model id in bench/models/models.json yet`);
    }
  }
  const { text: primerText, hash } = primer();
  const version = cairnRun(o.cairn, ["--version"], ROOT).stdout.trim();
  const out = o.out ?? join(ROOT, "target/bench-models", `${new Date().toISOString().slice(0, 19).replaceAll(":", "-")}.json`);
  mkdirSync(dirname(out), { recursive: true });
  const results = existsSync(out)
    ? JSON.parse(readFileSync(out, "utf8"))
    : { run: { started: new Date().toISOString(), cairn: version, commit: commit(), primer: hash, rounds: o.rounds }, attempts: [] };
  if (results.run.primer !== hash || results.run.rounds !== o.rounds) {
    fail(`${out} was made with a different primer or number of rounds: start a new file`);
  }
  // An attempt that ended in an error (a host down, a request timed out) says nothing about
  // the model, so a run given the same file tries it again. The old one is kept aside, since
  // what it spent was spent.
  results.failed ??= [];
  results.failed.push(...results.attempts.filter((a) => a.error));
  results.attempts = results.attempts.filter((a) => !a.error);
  writeFileSync(out, JSON.stringify(results, null, 1) + "\n");
  const done = new Set(results.attempts.map((a) => `${a.model}/${a.task}/${a.condition}/${a.repeat}`));
  const tries = new Map();
  for (const a of results.failed) {
    if (a.stopped) continue;
    const key = `${a.model}/${a.task}/${a.condition}/${a.repeat}`;
    tries.set(key, (tries.get(key) ?? 0) + 1);
  }
  const budget = new Budget(o.maxDollars);
  budget.spent = [...results.attempts, ...results.failed].reduce((s, a) => s + a.dollars, 0);
  // The longest answers already given count toward the worst case (a round's total is at
  // least its longest answer, so this errs on the high side).
  for (const a of [...results.attempts, ...results.failed]) for (const r of a.rounds) budget.saw(a.model, r.tokensOut ?? 0);
  const log = o.quiet ? () => {} : (s) => console.log(s);
  let stopped = null;
  outer: for (const model of models) {
    for (const task of tasks) {
      for (const condition of o.conditions) {
        for (let repeat = 1; repeat <= o.repeats; repeat++) {
          const key = `${model.id}/${task.id}/${condition}/${repeat}`;
          if (done.has(key)) continue;
          if ((tries.get(key) ?? 0) >= 3) {
            log(`${key}: ended in an error three times; not tried again (see "failed" in ${out})`);
            continue;
          }
          const record = await attempt({ model, task, condition, repeat, rounds: o.rounds, cairn: o.cairn, primerText, budget });
          if (record.stopped) {
            // Kept aside, like an error, so it is tried again and what it spent still counts.
            if (record.rounds.length || record.dollars > 0) {
              results.failed.push(record);
              writeFileSync(out, JSON.stringify(results, null, 1) + "\n");
            }
            stopped = record.stopped;
            break outer;
          }
          results.attempts.push(record);
          writeFileSync(out, JSON.stringify(results, null, 1) + "\n");
          const how = record.error ? `error: ${record.error}` : record.passedRound ? `passed in round ${record.passedRound}` : `failed (${record.rounds.map((r) => r.outcome).join(", ")})`;
          log(`${model.id} ${task.id} ${condition} #${repeat}: ${how}`);
        }
      }
    }
  }
  log(`\n${summary(results.attempts)}\n\nResults: ${out}`);
  if (o.maxDollars !== undefined && budget.spent > o.maxDollars + 1e-9) {
    console.error(
      `\nSpent $${budget.spent.toFixed(4)}, past --max-dollars $${o.maxDollars}: a host wrote a longer answer than the request allowed or any answer before it, so the last request cost more than its worst case. The provider's own spending cap is the hard limit.`,
    );
    process.exit(3);
  }
  if (stopped) {
    console.error(`\nStopped to stay inside --max-dollars: ${stopped}. Run again with the same --out and a larger limit to go on.`);
    process.exit(3);
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await main();
