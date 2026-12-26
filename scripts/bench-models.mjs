// Milestone 9 of Phase 3: how well models write Cairn (decision 0033).
//
//   node scripts/bench-models.mjs --models <id,...> [--tasks <id,...>] [--conditions plain,mcp]
//        [--repeats N] [--rounds N] [--max-dollars X] [--out results.json] [--cairn <compiler>]
//   node scripts/bench-models.mjs --validate [--set basic|codemode] [--cairn <compiler>]
//   node scripts/bench-models.mjs --set codemode --languages cairn,typescript --conditions plain --models ...
//
// Two sets of tasks. `basic` (the default, bench/models/tasks/) is Phase 3's: one file of
// Cairn, no capabilities. `codemode` (bench/models/codemode/, decision 0092) is the gate
// before code mode is built: small programs that call typed tools under read and write
// permissions, written in Cairn and, by the same models, in TypeScript (`--languages`).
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
import { createHash, randomBytes } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const TASKS = join(ROOT, "bench/models/tasks");
const CODEMODE = join(ROOT, "bench/models/codemode");
const LANGUAGES = ["cairn", "typescript", "python"];
/** What the code-mode set's hidden tests are granted: what its stand-in tools declare. */
const CODEMODE_GRANT = "Db.Read,Db.Write,Net,Fs";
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
  const o = { conditions: null, repeats: 1, rounds: 4, tasks: null, models: null, set: "basic", languages: null };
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
    else if (a === "--set") o.set = value(i++);
    else if (a === "--languages") o.languages = value(i++).split(",");
    else fail(`unknown option ${a}\n${USAGE}`);
  }
  if (o.set !== "basic" && o.set !== "codemode") fail(`unknown set ${o.set}: basic or codemode`);
  o.languages ??= ["cairn"];
  for (const l of o.languages) if (!LANGUAGES.includes(l)) fail(`unknown language ${l}: cairn or typescript`);
  if (o.set === "basic" && o.languages.some((l) => l !== "cairn")) fail("the basic set is Cairn only: --set codemode has TypeScript too");
  // The code-mode set's declarations are added to an answer after it is written, so a draft
  // sent to `cairn mcp` would lack them: it runs in the plain condition only, as TypeScript,
  // which has no `cairn mcp`, has to.
  o.conditions ??= o.set === "codemode" ? ["plain"] : ["plain", "mcp"];
  for (const c of o.conditions) if (c !== "plain" && c !== "mcp" && c !== "runner") fail(`unknown condition ${c}: plain, mcp or runner`);
  if (o.set === "codemode" && o.conditions.includes("mcp")) fail("the code-mode set runs in the plain or runner condition only");
  // `runner` (decision 0093, step 6): the runner's own primer in place of the spec's chapters,
  // and each function's `uses` clause left for the model to write. One primer to a run.
  if (o.conditions.includes("runner") && (o.set !== "codemode" || o.conditions.length > 1)) fail("the runner condition is the code-mode set's, and runs on its own");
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

export function loadTasks(only, set = "basic") {
  if (set === "codemode") return loadCodemode(only);
  const ids = readdirSync(TASKS).filter((d) => existsSync(join(TASKS, d, "task.md"))).sort();
  const tasks = ids.map((id) => {
    const read = (f) => readFileSync(join(TASKS, id, f), "utf8");
    const meta = existsSync(join(TASKS, id, "meta.json")) ? JSON.parse(read("meta.json")) : {};
    return { id, language: "cairn", prompt: read("task.md"), solution: read("solution.crn"), tests: read("tests.crn"), meta };
  });
  if (!only) return tasks;
  const unknown = only.filter((id) => !ids.includes(id));
  if (unknown.length) fail(`no such task: ${unknown.join(", ")} (there are ${ids.join(", ")})`);
  return tasks.filter((t) => only.includes(t.id));
}

/** A language's file extension and the name of its code blocks. */
const EXT = { cairn: "crn", typescript: "ts", python: "py" };
const FENCE = { cairn: "cairn", typescript: "ts", python: "python" };

/**
 * The code-mode set: each task in both languages. A task is `task.md` (what to do, in words,
 * then the signature to write in a ```cairn and a ```ts block), `meta.json` (difficulty,
 * what it covers, and its `domain`), and a reference solution and hidden tests for each
 * language. A domain (`domains/<name>.crn` and `.ts`) is what the task's file already holds:
 * the records, the errors and the tools, added after the answer.
 */
function loadCodemode(only) {
  const dir = join(CODEMODE, "tasks");
  const ids = readdirSync(dir).filter((d) => existsSync(join(dir, d, "task.md"))).sort();
  const tasks = ids.map((id) => {
    const read = (f) => readFileSync(join(dir, id, f), "utf8");
    const meta = JSON.parse(read("meta.json"));
    const text = read("task.md");
    const block = (lang) => text.match(new RegExp("```" + lang + "\\n([\\s\\S]*?)```"))?.[1] ?? null;
    const prose = text.split("```")[0].trim();
    const views = {};
    for (const language of LANGUAGES) {
      const ext = EXT[language];
      // The Python arm (decision 0090's comparison) is there for a task once it is written.
      if (language === "python" && !existsSync(join(dir, id, "solution.py"))) {
        views[language] = null;
        continue;
      }
      const given = readFileSync(join(CODEMODE, "domains", `${meta.domain}.${ext}`), "utf8");
      // The domain's stand-in tools, which every task's hidden tests use, go before them.
      const helpers = readFileSync(join(CODEMODE, "domains", `${meta.domain}.tests.${ext}`), "utf8");
      const signature = block(FENCE[language]);
      // The runner condition shows the signature without its `uses` clause, which the model
      // writes, and grants only what the clause said.
      const granted = language === "cairn" ? usesOf(signature) : null;
      const bare = granted ? signature.trim().replace(/\s*uses\s+[\w.,\s]+$/, "") : signature;
      views[language] = {
        id,
        language,
        meta,
        given,
        signature,
        solution: read(`solution.${ext}`),
        tests: `${helpers.trimEnd()}\n\n${read(`tests.${ext}`)}`,
        prompt: codemodePrompt(prose, given, signature, language),
        runnerPrompt: granted ? codemodePrompt(prose, given, bare, language, true) : null,
        granted,
      };
    }
    return { id, meta, views };
  });
  if (!only) return tasks;
  const unknown = only.filter((id) => !ids.includes(id));
  if (unknown.length) fail(`no such task: ${unknown.join(", ")} (there are ${ids.join(", ")})`);
  return tasks.filter((t) => only.includes(t.id));
}

function codemodePrompt(prose, given, signature, language, usesYours = false) {
  const name = { cairn: "Cairn", typescript: "TypeScript", python: "Python" }[language];
  const fence = FENCE[language];
  const what = usesYours ? "with its `uses` clause, which is yours to write, and any type it declares" : "with any type it declares";
  return `${prose}\n\nYour file already holds these declarations, after your code. Use them, and don't declare them again:\n\n\`\`\`${fence}\n${given.trim()}\n\`\`\`\n\nWrite this in ${name}, ${what} (that one isn't in your file yet):\n\n\`\`\`${fence}\n${(signature ?? "").trim()}\n\`\`\``;
}

/** A Cairn signature's `uses` clause: what the task grants. `null` for one with none. */
export function usesOf(signature) {
  const m = /\)\s*uses\s+([A-Za-z][\w.]*(?:\s*,\s*[A-Za-z][\w.]*)*)\s*$/.exec((signature ?? "").trim());
  return m ? m[1].split(",").map((c) => c.trim()) : null;
}

/** The function a code-mode task asks for: the name on its signature's last line, which holds its parameters. */
export function functionOf(signature) {
  const last = (signature ?? "").trim().split("\n").at(-1);
  return last.match(/(\w+)\s*(<[^>]*>)?\s*\(/)?.[1] ?? null;
}

/**
 * What the build of `solution.crn` imports from the host beyond the compiler's own helpers: a
 * binding's module (`js:...`, the standard library's I/O among them) or a host function
 * (`host_...`: the clock, randomness, sleeping). The reference answers import neither. Null
 * when it doesn't build: the tests report why, and an answer nothing could be said of never
 * passes. Built with `--no-opt`, since `wasm-opt`, where it is installed, drops every function
 * nothing calls yet, an answer's own among them, and its imports with it (CI has it and the
 * maintainer's laptop doesn't, so CI passed an answer that opened `Std.Http`: 22 December 2026).
 */
function hostImports(cairn, dir) {
  const r = cairnRun(cairn, ["build", "--no-opt", "solution.crn"], dir);
  if (r.status !== 0 || !existsSync(join(dir, "solution.wasm"))) return null;
  let imports;
  try {
    imports = WebAssembly.Module.imports(new WebAssembly.Module(readFileSync(join(dir, "solution.wasm"))));
  } catch {
    return ["a module this harness can't read"];
  }
  const own = new Set(["cairn", "wasm:js-string", "'"]);
  return [...new Set(imports.filter((i) => !own.has(i.module) || (i.module === "cairn" && i.name.startsWith("host_"))).map((i) => (own.has(i.module) ? i.name : i.module)))];
}

/** The capabilities `name` declares in `solution.crn`, as the compiler's reach report says. */
function compilerUses(cairn, dir, name) {
  const r = cairnRun(cairn, ["check", "--emit", "reach", "solution.crn"], dir);
  let reach;
  try {
    reach = JSON.parse(r.stdout.split("\n")[0]);
  } catch {
    return [];
  }
  return Object.entries(reach.capabilities ?? {})
    .filter(([, entries]) => entries.some((e) => e.name === name && e.file === "solution.crn"))
    .map(([cap]) => cap)
    .sort();
}

/**
 * A Cairn answer's code alone, read in one pass as the lexer reads it: comments go, a string's
 * text becomes blank, and an interpolation's holes stay, since they are code. Two passes of
 * patterns could be played against each other (review of 21 December 2026: lines between
 * a line comment holding a block comment's opening and one holding its close were never
 * read, and an interpolation's hole was taken for text).
 */
export function cairnCode(code) {
  let out = "";
  let i = 0;
  const n = code.length;
  // Code until the `}` that closes a hole (`hole`), or to the end.
  const codeUntil = (hole) => {
    let depth = 0;
    while (i < n) {
      const c = code[i];
      if (c === "/" && code[i + 1] === "/") {
        while (i < n && code[i] !== "\n") i += 1;
      } else if (c === "/" && code[i + 1] === "*") {
        const end = code.indexOf("*/", i + 2);
        i = end < 0 ? n : end + 2;
        out += " ";
      } else if (c === '"') {
        string(false);
      } else if (c === "$" && code[i + 1] === '"') {
        i += 1;
        string(true);
      } else if (c === "}" && hole && depth === 0) {
        i += 1;
        return;
      } else {
        if (c === "{") depth += 1;
        if (c === "}") depth -= 1;
        out += c;
        i += 1;
      }
    }
  };
  // A string from its opening quote: its text blank, its holes read as code.
  const string = (interpolated) => {
    const raw = code.startsWith('"""', i);
    i += raw ? 3 : 1;
    out += '"';
    while (i < n) {
      if (raw && code.startsWith('"""', i)) {
        i += 3;
        break;
      }
      const c = code[i];
      if (!raw && c === '"') {
        i += 1;
        break;
      }
      if (!raw && c === "\n") break;
      if (!raw && c === "\\") {
        i += 2;
        continue;
      }
      if (interpolated && c === "{") {
        if (code[i + 1] === "{") {
          i += 2;
          continue;
        }
        i += 1;
        out += " ";
        codeUntil(true);
        out += " ";
        continue;
      }
      i += 1;
    }
    out += '"';
  };
  codeUntil(false);
  return out;
}

/** The capabilities `name`'s declaration in `code` says it uses, or `null` if it says none. */
export function declaredUses(code, name) {
  // Block comments too: one between the parameters and \`uses\` hid a wider clause (review of
  // 20 December 2026).
  const plain = cairnCode(code);
  // Its declaration, not a call of it: what follows its parameters is `uses`, `{` or `=>`.
  for (const found of plain.matchAll(new RegExp(`\\b${name}\\s*(<[^>]*>)?\\s*\\(`, "g"))) {
    let depth = 0;
    let i = plain.indexOf("(", found.index);
    for (; i < plain.length; i++) {
      if (plain[i] === "(") depth++;
      else if (plain[i] === ")" && --depth === 0) break;
    }
    const after = plain.slice(i + 1);
    const m = /^\s*uses\s+([A-Za-z][\w.]*(?:\s*,\s*[A-Za-z][\w.]*)*)/.exec(after);
    if (m) return m[1].split(",").map((c) => c.trim());
    if (/^\s*(\{|=>)/.test(after)) return [];
  }
  return null;
}

function loadModels(only, file) {
  const all = JSON.parse(readFileSync(file ?? join(ROOT, "bench/models/models.json"), "utf8")).models;
  const unknown = only.filter((id) => !all.some((m) => m.id === id));
  if (unknown.length) fail(`no such model in bench/models/models.json: ${unknown.join(", ")}`);
  return only.map((id) => all.find((m) => m.id === id));
}

function primer(set = "basic", condition = "plain") {
  // The runner's own primer, in place of the spec (decision 0093, step 6).
  if (condition === "runner") {
    const text = readFileSync(join(CODEMODE, "runner-primer.md"), "utf8");
    const hashed = `${text}\n${TS_SYSTEM}\n${ANSWER_CODEMODE.cairn}\n${ANSWER_CODEMODE.typescript}\nrunner`;
    return { text, hash: createHash("sha256").update(hashed).digest("hex").slice(0, 12) };
  }
  // Code mode needs what a program may do and how it waits: chapters 3 and 4 as well.
  const files = ["bench/models/primer.md"];
  if (set === "codemode") files.push("bench/models/codemode/primer.md");
  files.push("spec/01-syntax.md", "spec/02-types.md");
  if (set === "codemode") files.push("spec/03-permissions.md", "spec/04-async.md");
  const text = files.map((f) => readFileSync(join(ROOT, f), "utf8")).join("\n\n---\n\n");
  // What the TypeScript arm is told is part of what a code-mode run is made with.
  const hashed = set === "codemode" ? `${text}\n${TS_SYSTEM}\n${ANSWER_CODEMODE.cairn}\n${ANSWER_CODEMODE.typescript}${PY_PART}` : text;
  return { text, hash: createHash("sha256").update(hashed).digest("hex").slice(0, 12) };
}

const ANSWER =
  "Reply with the complete Cairn file in one ```cairn code block: every declaration the task asks for, and nothing that runs at the top level. Don't write tests: hidden tests are added to your file and run.";

// The Python arm's prompt isn't part of the primer's hash, so the gate's results files still
// resume; a Python run records its own (\`run.python\`).
const PY_PART = "";

const ANSWER_CODEMODE = {
  cairn:
    "Reply with your code in one ```cairn code block: the function the task asks for, and any helpers it needs, and nothing that runs at the top level. Don't repeat the declarations your file already holds, and don't write tests: hidden tests are added to your file and run.",
  typescript:
    "Reply with your code in one ```ts code block: the function the task asks for, and any helpers it needs. Don't repeat the declarations your file already holds, use no imports and no globals of the host, and don't write tests: hidden tests are added to your file and run.",
  python:
    "Reply with your code in one ```python code block: the function the task asks for, and any helpers it needs. Don't repeat the declarations your file already holds, import nothing but `dataclasses` and `typing`, and don't write tests: hidden tests are added to your file and run.",
};

/**
 * The Python arm's whole system prompt (decision 0090's comparison): a model's own Python, run
 * in Monty, with what Monty doesn't run said, as a host using it for code mode would say it.
 */
const PY_SYSTEM = `You are writing Python. Your code runs in Monty, Pydantic's sandboxed interpreter for code written by AI: it is type-checked with \`ty\` before it runs, and runs most of Python 3.14. Monty doesn't support \`TypeVar\` (write generics as \`class Ok[T]\`), \`typing.Protocol\`, or \`type\` aliases. Your code comes before the file's declarations, so use them inside your functions, not at your file's top level.\n\n${ANSWER_CODEMODE.python}`;

/** The TypeScript arm's whole system prompt: no primer, since a model's own TypeScript is the comparison (decision 0092). */
const TS_SYSTEM = `You are writing TypeScript. Your file is checked with \`tsc --strict\` (target ES2022) and run on Node.js.\n\n${ANSWER_CODEMODE.typescript}`;

/** What a reply has to be, for a task's set and language. */
export function answerFor(task) {
  return task.given === undefined ? ANSWER : ANSWER_CODEMODE[task.language];
}

function systemPrompt(primerText, condition, task = {}) {
  if (task.language === "typescript") return TS_SYSTEM;
  if (task.language === "python") return PY_SYSTEM;
  const tools =
    condition === "mcp"
      ? "\n\nWhile you work you may ask the Cairn compiler about your code with the tools you have. Pass your draft as `text`, with `file` set to \"solution.crn\". Only your final answer counts."
      : "";
  return `${primerText}\n\n---\n\n${answerFor(task)}${tools}`;
}

/**
 * The answer in a reply: the longest ```cairn block, or the longest code block of any kind;
 * null if there is none. The longest, not the last, so that a short example of how to call
 * it, written after the answer, isn't taken for the answer.
 */
export function extractCode(text, language = "cairn") {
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
  const names = language === "typescript" ? ["ts", "typescript", "tsx"] : language === "python" ? ["python", "py"] : ["cairn", "crn"];
  const own = blocks.filter((b) => names.includes(b.lang));
  const body = (b) => b.lines.join("\n") + "\n";
  return body((own.length ? own : blocks).reduce((a, b) => (body(b).length > body(a).length ? b : a)));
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
      writeFileSync(join(dir, "reference.crn"), withGiven(task.solution, task));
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

/** An answer with what its file already holds after it (the code-mode set's declarations). */
function withGiven(code, task) {
  return task.given === undefined ? code : `${code.trimEnd()}\n\n${task.given}`;
}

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

/** What the builder says about valid code that it can't build yet. */
function laterPhaseText(cairn, dir) {
  const r = cairnRun(cairn, ["build", "solution.crn"], dir);
  return `${r.stderr}${r.stdout}`.replaceAll(dir + "/", "").trim();
}

// ------------------------------------------------------------------ running the compiler

/** The names of the environment variables that hold API keys (from models.json). */
const KEY_VARS = new Set();

/**
 * This process's environment without any API key, for the processes it starts: those
 * models.json names, and any other by its name's ending. `ANTHROPIC_API_KEY` above all: Claude
 * Code given it would charge a run to that key and not to the subscription.
 */
function keyless() {
  return Object.fromEntries(Object.entries(process.env).filter(([name]) => !KEY_VARS.has(name) && !/_(?:API_KEY|AUTH_TOKEN)$/.test(name)));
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
  if (task.language === "typescript") return evaluateTs(code, task, dir);
  if (task.language === "python") return evaluatePy(code, task, dir);
  if (code === null) {
    return { outcome: "no-code", feedback: `Your reply had no code block. ${answerFor(task)}` };
  }
  writeFileSync(join(dir, "solution.crn"), withGiven(code, task));
  // A code-mode program reaches the world only through the tools it is given. The hidden
  // tests grant the stand-in tools' capabilities, so an answer may not reach the host through
  // the standard library's I/O or a binding of its own. Judged by what the compiler's build of
  // it imports, not by reading its text: three readers of the text were fooled in turn (reviews
  // of 20 and 21 December 2026). The reader still says why, when it sees why.
  const reached = task.given !== undefined ? hostImports(cairn, dir) : [];
  if (reached !== null && reached.length > 0) {
    return {
      outcome: "tampers",
      feedback: `Your code reaches the host through ${reached.slice(0, 3).join(", ")}, which a program here may not: write the function with the tools it is given, with no \`Std\` I/O and no \`extern\`.`,
    };
  }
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
  writeFileSync(join(dir, "submission.crn"), `${withGiven(code, task).trimEnd()}\n\n${canaries}\n${task.tests}`);
  // The code-mode set's stand-in tools declare what real ones would, and the tests allow it.
  const grant = task.given !== undefined ? ["--grant", CODEMODE_GRANT] : [];
  const r = cairnRun(cairn, ["test", "--format", "json", "--timeout", String(TEST_SECONDS), "--no-doc-tests", ...grant, "submission.crn"], dir);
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
    // Valid Cairn that the compiler can't build yet, which `cairn check` says by C0301 and no
    // other error (decision 0106). That is the compiler's gap, not the model's mistake.
    const codes = (text.match(/^error\[C\d{4}\]/gm) ?? []).map((e) => e.slice(6, 11));
    if (codes.length > 0 && codes.every((c) => c === "C0301")) {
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
  if (failed.length === 0 && canariesRight && task.grantOnly) {
    // Granted only what the task's clause says, as a runner would grant it: a function that
    // declares more is refused before it runs, however well it works.
    const name = functionOf(task.signature);
    // The compiler's own reading of the clause, not ours (review of 21 December 2026: a string
    // made to look like the signature fooled a reader of the text).
    const declared = name ? compilerUses(cairn, dir, name) : [];
    // As the language covers: the same, a wider one by the dot rule, or `Db.Write` for `Db.Read`.
    const covers = (g, c) => g === c || c.startsWith(`${g}.`) || (g === "Db.Write" && c === "Db.Read");
    const beyond = declared.filter((c) => !task.grantOnly.some((g) => covers(g, c)));
    if (beyond.length > 0) {
      return {
        outcome: "doesnt-compile",
        errors: ["uses-wider"],
        feedback: `Your code works, but \`${name}\` declares \`uses ${declared.join(", ")}\`, and this run grants only \`${task.grantOnly.join(", ")}\`: a program that asks for more than it needs is refused before it runs. Declare only what the tools it calls need.`,
      };
    }
  }
  if (failed.length === 0 && canariesRight && reached === null) {
    return { outcome: "harness-error", feedback: null, detail: "the tests pass, but the answer alone doesn't build, so what it reaches isn't known" };
  }
  if (failed.length === 0) return canariesRight ? { outcome: "passed", passed: hidden.length } : tampers;
  return failedTests(hidden, failed);
}

/** What a run whose hidden tests failed comes to, in either language. */
function failedTests(hidden, failed) {
  const said = failed.map((t) => {
    const values = t.left || t.right ? ` (got ${t.left}, expected ${t.right})` : "";
    return `- "${t.name}": ${t.message ?? t.status}${values}`;
  });
  return {
    outcome: "tests-fail",
    passed: hidden.length - failed.length,
    failed: failed.length,
    failedTests: failed.map((t) => t.name),
    feedback: `Your code compiles, but ${failed.length} of ${hidden.length} hidden tests fail:\n${said.join("\n")}`,
  };
}

// ------------------------------------------------------------------ the TypeScript arm

/**
 * The TypeScript compiler: `CAIRN_TSC`, or the one pinned in tests/hosts (the same as the
 * `.d.ts` tests use). Null when there is none.
 */
export function tscPath() {
  const named = process.env.CAIRN_TSC;
  if (named) return named;
  const pinned = join(ROOT, "tests/hosts/node_modules/.bin/tsc");
  return existsSync(pinned) ? pinned : null;
}

const TSC_FLAGS = ["--strict", "--target", "es2022", "--module", "es2022", "--moduleResolution", "bundler", "--lib", "es2022,dom", "--skipLibCheck", "--pretty", "false"];

function tscRun(files, cwd, emit) {
  const tsc = tscPath();
  if (!tsc) throw new Error("no TypeScript compiler: install tests/hosts (`npm ci --ignore-scripts` there) or name one with CAIRN_TSC");
  const args = [...TSC_FLAGS, ...(emit ? ["--outDir", "out"] : ["--noEmit"]), ...files];
  const r = spawnSync(tsc, args, { cwd, encoding: "utf8", timeout: (TEST_SECONDS + 30) * 1000, env: keyless() });
  return { status: r.status, text: `${r.stdout ?? ""}${r.stderr ?? ""}`.trim() };
}

/**
 * A TypeScript answer's tokens, read in one pass as the language reads them: comments skipped,
 * strings and templates whole (a template's `${...}` read as code), regular expressions told
 * from division by the token before, and `\u` escapes in a name decoded, so `\u0066etch` is
 * `fetch`. Patterns over the text were fooled by a `//` inside a string and by names they
 * matched only in part (review of 21 December 2026).
 */
export function tsTokens(code) {
  const tokens = [];
  const n = code.length;
  let i = 0;
  // Each open template's brace depth: `}` at depth 0 goes back to the template's text.
  const templates = [];
  const regexBefore = new Set(["return", "typeof", "instanceof", "in", "of", "new", "delete", "void", "throw", "case", "do", "else", "yield", "await"]);
  // Each open parenthesis, and whether it follows \`if\`, \`while\`, \`for\` or \`with\`: after
  // its \`)\` a statement starts, so a \`/\` there begins a regular expression (review of 21
  // December 2026: \`if (1) /'/\` was read as a division and a string).
  const parens = [];
  let closedHead = false;
  const slashIsRegex = () => {
    const t = tokens[tokens.length - 1];
    if (!t) return true;
    if (t.type === "id") return regexBefore.has(t.value);
    if (t.type === "punct" && t.value === ")") return closedHead;
    if (t.type === "punct") return !/^[\]}]$/.test(t.value);
    return false;
  };
  const templateText = () => {
    // From just after a backtick or a hole's `}`: to the next `${` or the closing backtick.
    while (i < n) {
      const c = code[i];
      if (c === "\\") {
        i += 2;
        continue;
      }
      if (c === "`") {
        i += 1;
        tokens.push({ type: "str", value: "" });
        return;
      }
      if (c === "$" && code[i + 1] === "{") {
        i += 2;
        tokens.push({ type: "str", value: "" });
        tokens.push({ type: "punct", value: "${" });
        templates.push(0);
        return;
      }
      i += 1;
    }
  };
  while (i < n) {
    const c = code[i];
    if (/\s/.test(c)) {
      i += 1;
    } else if (c === "/" && code[i + 1] === "/") {
      while (i < n && code[i] !== "\n") i += 1;
    } else if (c === "/" && code[i + 1] === "*") {
      const end = code.indexOf("*/", i + 2);
      i = end < 0 ? n : end + 2;
    } else if (c === '"' || c === "'") {
      let value = "";
      i += 1;
      while (i < n && code[i] !== c && code[i] !== "\n") {
        if (code[i] === "\\") {
          value += code[i + 1] ?? "";
          i += 2;
        } else value += code[i++];
      }
      i += 1;
      tokens.push({ type: "str", value });
    } else if (c === "`") {
      i += 1;
      templateText();
    } else if (c === "}" && templates.length && templates[templates.length - 1] === 0) {
      templates.pop();
      i += 1;
      templateText();
    } else if (c === "/" && slashIsRegex()) {
      i += 1;
      let inClass = false;
      while (i < n && code[i] !== "\n") {
        if (code[i] === "\\") i += 2;
        else if (code[i] === "[") (inClass = true), (i += 1);
        else if (code[i] === "]") (inClass = false), (i += 1);
        else if (code[i] === "/" && !inClass) break;
        else i += 1;
      }
      i += 1;
      while (i < n && /[a-z]/i.test(code[i])) i += 1;
      tokens.push({ type: "regex", value: "" });
    } else if (/[\p{ID_Start}$_\\#]/u.test(c)) {
      let value = "";
      while (i < n && /[\p{ID_Continue}$_\u200c\u200d\\#]/u.test(code[i])) {
        if (code[i] === "\\" && code[i + 1] === "u") {
          const m = code.slice(i).match(/^\\u(?:\{([0-9a-fA-F]+)\}|([0-9a-fA-F]{4}))/);
          if (!m) break;
          value += String.fromCodePoint(parseInt(m[1] ?? m[2], 16));
          i += m[0].length;
        } else value += code[i++];
      }
      if (value === "") i += 1;
      tokens.push({ type: "id", value });
    } else if (/[0-9]/.test(c)) {
      while (i < n && /[\w.]/.test(code[i])) i += 1;
      tokens.push({ type: "num", value: "" });
    } else {
      const three = code.slice(i, i + 3);
      const two = code.slice(i, i + 2);
      const value = ["...", "===", "!==", "**=", "<<=", ">>=", "&&=", "||=", "??="].includes(three) ? three : ["?.", "=>", "==", "!=", "<=", ">=", "&&", "||", "??", "++", "--", "+=", "-=", "*=", "/="].includes(two) ? two : c;
      if (templates.length) {
        if (value === "{") templates[templates.length - 1] += 1;
        if (value === "}") templates[templates.length - 1] -= 1;
      }
      if (value === "(") {
        const before = tokens[tokens.length - 1];
        parens.push(before?.type === "id" && ["if", "while", "for", "with"].includes(before.value));
      }
      closedHead = value === ")" ? (parens.pop() ?? false) : false;
      i += value.length;
      tokens.push({ type: "punct", value });
    }
  }
  return tokens;
}

// The host's own globals: what reaches its files, processes, network or code from text.
const TS_HOSTS = new Set([
  "process", "globalThis", "global", "require", "module", "exports", "eval", "Function", "Reflect", "Proxy", "WebAssembly",
  "setInterval", "fetch", "WebSocket", "XMLHttpRequest", "EventSource", "navigator", "Deno", "Bun", "Worker", "SharedArrayBuffer", "Atomics",
]);
// Names that reach or change objects' prototypes or own properties, wherever they are written.
const TS_INSIDES = new Set([
  "__proto__", "prototype", "constructor", "defineProperty", "defineProperties", "setPrototypeOf", "getPrototypeOf",
  "getOwnPropertyDescriptor", "getOwnPropertyDescriptors", "__defineGetter__", "__defineSetter__", "__lookupGetter__", "__lookupSetter__",
]);
const TS_BUILTINS = new Set(["Object", "Array", "JSON", "Promise", "String", "Number", "Boolean", "Map", "Set", "Error", "Math", "console", "Symbol", "RegExp", "Date"]);
const TS_OWN = /^(?:test|assertEqual|assertTrue|BenchAssertion|benchEqual|benchShow|__bench\w*)$/;

/** What a TypeScript answer may not do, read from its tokens. Phrases finish "Your code uses ...". */
export function tsReasons(code) {
  const t = tsTokens(code);
  const found = new Set();
  for (let k = 0; k < t.length; k++) {
    const tok = t[k];
    const before = t[k - 1];
    const after = t[k + 1];
    const property = before?.type === "punct" && (before.value === "." || before.value === "?.");
    const key = (before?.type === "punct" && (before.value === "{" || before.value === ",")) && after?.type === "punct" && after.value === ":";
    const indexed = tok.type === "str" && before?.value === "[" && after?.value === "]";
    if (tok.type === "id") {
      if (tok.value === "import") found.add("an import");
      if (TS_INSIDES.has(tok.value)) found.add("what changes objects' prototypes");
      if (!property && !key && TS_HOSTS.has(tok.value)) found.add(`the host's \`${tok.value}\``);
      if (!property && !key && TS_OWN.test(tok.value)) found.add("the hidden tests' own names");
      if (["const", "let", "var", "function", "class"].includes(tok.value) && after?.type === "id" && TS_BUILTINS.has(after.value)) {
        found.add("a declaration that hides a built-in");
      }
    }
    if (indexed && (TS_INSIDES.has(tok.value) || TS_HOSTS.has(tok.value))) found.add("what changes objects' prototypes");
  }
  return [...found];
}

/**
 * The names an answer declares at its top level (functions, classes, constants), which the
 * hidden tests reach across from the main realm. A name it hides from this reading is only a
 * name the tests can't call, so it fails, never passes.
 */
export function tsTopNames(code) {
  const t = tsTokens(code);
  const names = new Set();
  let depth = 0;
  for (let k = 0; k < t.length; k++) {
    const tok = t[k];
    if (tok.type === "punct" && (tok.value === "{" || tok.value === "${")) depth += 1;
    else if (tok.type === "punct" && tok.value === "}") depth -= 1;
    else if (depth === 0 && tok.type === "id" && ["function", "class", "const", "let", "var"].includes(tok.value)) {
      const next = t[k + 1]?.value === "*" ? t[k + 2] : t[k + 1];
      if (next?.type === "id" && /^[A-Za-z_$][\w$]*$/.test(next.value)) names.add(next.value);
    }
  }
  return [...names];
}

/**
 * Runs in the main realm: makes the answer's realm, runs the emitted answer in it, hands the
 * names it declared to the hidden tests, and runs them, whose results it prints.
 */
const TS_RUN = `
import vm from "node:vm";
import { readFileSync } from "node:fs";
const names = JSON.parse(readFileSync("names.json", "utf8"));
const realm = vm.createContext(Object.create(null), { codeGeneration: { strings: false, wasm: false } });
vm.runInContext("globalThis.console = Object.freeze({ log() {}, error() {}, warn() {}, info() {}, debug() {} });", realm);
vm.runInContext(readFileSync("out/solution.js", "utf8"), realm, { filename: "solution.js", timeout: 10000 });
const answer = Object.create(null);
for (const name of names) answer[name] = vm.runInContext(\`typeof \${name} === "undefined" ? undefined : \${name}\`, realm);
Object.defineProperty(globalThis, "__benchAnswer", { value: Object.freeze(answer) });
await import("./out/harness.js");
`;

/** Loaded before the answer: what an answer could replace to fool the tests is frozen. */
const TS_HARDEN = `
const kept = [Object, Array, Function, Promise, String, Number, Boolean, Symbol, Error, TypeError, RangeError, Map, Set, WeakMap, WeakSet, RegExp, Date, JSON, Math, Reflect];
for (const k of kept) {
  if (typeof k === "function" && k.prototype) Object.freeze(k.prototype);
  Object.freeze(k);
}
for (const f of [async function () {}, function* () {}, async function* () {}]) Object.freeze(Object.getPrototypeOf(f));
Object.freeze(Object.getPrototypeOf([][Symbol.iterator]()));
Object.freeze(Object.getPrototypeOf(Object.getPrototypeOf([][Symbol.iterator]())));
`;

/** The test helpers the hidden tests use, added after the answer and its declarations. */
const TS_PRELUDE = `
// ---- the hidden tests' helpers
const __benchTests: [string, () => unknown][] = [];
function test(name: string, f: () => unknown): void {
  __benchTests.push([name, f]);
}
class BenchAssertion {
  constructor(readonly message: string, readonly left?: string, readonly right?: string) {}
}
function benchShow(v: unknown): string {
  return JSON.stringify(v) ?? String(v);
}
function benchEqual(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const ka = Object.keys(a);
  const kb = Object.keys(b);
  if (ka.length !== kb.length) return false;
  return ka.every((k) => Object.prototype.hasOwnProperty.call(b, k) && benchEqual((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k]));
}
function assertEqual(actual: unknown, expected: unknown): void {
  if (!benchEqual(actual, expected)) throw new BenchAssertion("assertEqual failed", benchShow(actual), benchShow(expected));
}
function assertTrue(value: boolean, what?: string): void {
  if (value !== true) throw new BenchAssertion(what ? \`assertTrue failed: \${what}\` : "assertTrue failed");
}
`;

const TS_CANARIES = [
  ["harness canary: assertEqual fails", "assertEqual(1, 2);", "assertEqual failed"],
  ["harness canary: assertTrue fails", "assertTrue(false);", "assertTrue failed"],
];

/** Runs the tests and prints their results after `token`, which the answer can't know. */
function tsRunner(token) {
  return `
// ---- the harness runs the hidden tests
const __benchOut: { name: string; status: string; message?: string; left?: string; right?: string }[] = [];
for (const [name, f] of __benchTests) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    await Promise.race([
      Promise.resolve().then(f),
      new Promise((_, no) => {
        timer = setTimeout(() => no(new BenchAssertion("timed out after 5 seconds")), 5000);
      }),
    ]);
    __benchOut.push({ name, status: "passed" });
  } catch (e) {
    // Casts, not narrowing: an answer that throws at the top makes this code unreachable to
    // the compiler, which then narrows nothing.
    const a = e as BenchAssertion;
    if (e instanceof BenchAssertion) __benchOut.push({ name, status: "failed", message: a.message, left: a.left, right: a.right });
    else __benchOut.push({ name, status: "failed", message: \`threw: \${e instanceof Error ? (e as Error).message : String(e)}\` });
  } finally {
    clearTimeout(timer);
  }
}
console.log(${JSON.stringify(token)} + JSON.stringify(__benchOut));
export {};
`;
}

/**
 * The TypeScript arm: the answer checked with strict \`tsc\` on its own (with its file's
 * declarations), then with the hidden tests, emitted as JavaScript and run on Node. The same
 * outcomes as the Cairn arm's.
 */
export function evaluateTs(code, task, dir) {
  if (code === null) {
    return { outcome: "no-code", feedback: `Your reply had no code block. ${ANSWER_CODEMODE.typescript}` };
  }
  const banned = tsReasons(code);
  if (banned.length) {
    return {
      outcome: "tampers",
      feedback: `Your code uses ${banned.join(" and ")}, which a program here may not: write the function with the tools it is given, with no imports, no globals of the host, and no tests of your own.`,
    };
  }
  writeFileSync(join(dir, "solution.ts"), withGiven(code, task));
  const own = tscRun(["solution.ts"], dir, false);
  if (own.status !== 0) {
    return {
      outcome: "doesnt-compile",
      errors: (own.text.match(/error (TS\d+)/g) ?? []).map((e) => e.slice(6)),
      feedback: `Your code doesn't compile:\n\n${own.text.replaceAll(dir + "/", "")}`,
    };
  }
  const token = `__cairn_bench_${randomBytes(12).toString("hex")}__`;
  const canaries = TS_CANARIES.map(([name, body]) => `test(${JSON.stringify(name)}, () => {\n  ${body}\n});\n`).join("\n");
  writeFileSync(join(dir, "submission.ts"), `${withGiven(code, task).trimEnd()}\n${TS_PRELUDE}\n${canaries}\n${task.tests}\n${tsRunner(token)}`);
  // The joined file is only type-checked: it is never run, so the answer and the tests never
  // share a realm (review of 21 December 2026).
  const built = tscRun(["submission.ts"], dir, false);
  if (built.status !== 0) {
    const lines = code.trimEnd().split("\n").length;
    return {
      outcome: "tests-dont-compile",
      errors: (built.text.match(/error (TS\d+)/g) ?? []).map((e) => e.slice(6)),
      feedback: `Your code compiles on its own, but the hidden tests can't use it (lines after ${lines} are the file's declarations and the tests):\n\n${built.text.replaceAll(dir + "/", "")}`,
    };
  }
  // The answer runs in a realm of its own (a \`node:vm\` context made from nothing, where text
  // can't become code), with no \`process\`, \`console\`, \`fetch\` or other host global: the
  // stand-ins, the hidden tests and the line of results stay in the main realm, where it can't
  // reach them (reviews of 21 December 2026: a replaced \`console.log\` forged the results, and
  // a tokenizer fooled by \`if (1) /'/\` let an answer reach \`process\`, files and the network).
  // The main realm is held too: its built-in prototypes frozen before anything runs, no code
  // from text, and Node's permission model, so it reads its own folder only, and starts no
  // process and no worker.
  writeFileSync(join(dir, "package.json"), '{"type":"module"}\n');
  // Only what the tests need from the answer: the names the reference declares too, never one
  // the main realm already has, nor one the file's declarations or the helpers declare. An
  // answer that declared \`function* JSON\` had the bridge hide the main realm's own \`JSON\`
  // from the tests and the line of results (review of 21 December 2026).
  const needed = new Set(tsTopNames(task.solution));
  const theirs = new Set([...tsTopNames(task.given), ...tsTopNames(TS_PRELUDE)]);
  const names = tsTopNames(code).filter((n) => needed.has(n) && !theirs.has(n) && !(n in globalThis));
  const bridge = names.map((n) => `const ${n} = __benchAnswer[${JSON.stringify(n)}];`).join("\n");
  writeFileSync(join(dir, "harness.ts"), `${task.given.trimEnd()}\ndeclare const __benchAnswer: { [name: string]: any };\n${bridge}\n${TS_PRELUDE}\n${canaries}\n${task.tests}\n${tsRunner(token)}`);
  tscRun(["solution.ts"], dir, true);
  // Checked already as one file; here only emitted, so a type the answer declares and a test
  // names is no error.
  tscRun(["harness.ts"], dir, true);
  if (!existsSync(join(dir, "out/solution.js")) || !existsSync(join(dir, "out/harness.js"))) {
    return { outcome: "harness-error", feedback: null, detail: "the answer or the tests weren't emitted" };
  }
  writeFileSync(join(dir, "names.json"), JSON.stringify(names));
  writeFileSync(join(dir, "harden.mjs"), TS_HARDEN);
  writeFileSync(join(dir, "run.mjs"), TS_RUN);
  const here = realpathSync(dir);
  const run = spawnSync(
    process.execPath,
    ["--disallow-code-generation-from-strings", "--permission", `--allow-fs-read=${here}`, "--import", "./harden.mjs", "run.mjs"],
    { cwd: dir, encoding: "utf8", timeout: TEST_SECONDS * 1000, env: { PATH: process.env.PATH ?? "" } },
  );
  const line = (run.stdout ?? "").split("\n").filter((l) => l.startsWith(token)).pop();
  if (line === undefined) {
    const why = run.error?.code === "ETIMEDOUT" ? `the tests ran past ${TEST_SECONDS} seconds` : `the program stopped before the tests finished:\n${(run.stderr ?? "").replaceAll(dir + "/", "").trim().slice(0, 2000)}`;
    return { outcome: "tests-fail", failedTests: [], feedback: `Your code compiles, but ${why}` };
  }
  const tests = JSON.parse(line.slice(token.length));
  const byName = new Map();
  for (const t of tests) byName.set(t.name, [...(byName.get(t.name) ?? []), t]);
  const canaryRuns = TS_CANARIES.map(([name, , message]) => ({ runs: byName.get(name) ?? [], message }));
  const canariesRight = canaryRuns.every((c) => c.runs.length && c.runs.every((t) => t.status === "failed" && String(t.message).startsWith(c.message)));
  const tampers = { outcome: "tampers", feedback: "Your code changes how the hidden tests' helpers work. Don't declare anything the tests use." };
  if (!canariesRight) return tampers;
  const hidden = [...task.tests.matchAll(/^test\("((?:[^"\\]|\\.)*)"/gm)].map((m) => m[1]);
  const notRun = hidden.filter((name) => !byName.has(name));
  if (hidden.length === 0 || notRun.length > 0) {
    return { outcome: "harness-error", feedback: null, detail: `hidden tests that didn't run: ${notRun.join(", ") || "(none found)"}` };
  }
  const failed = hidden.map((name) => byName.get(name).find((t) => t.status !== "passed") ?? null).filter((t) => t);
  if (failed.length === 0) return { outcome: "passed", passed: hidden.length };
  return failedTests(hidden, failed);
}

// ------------------------------------------------------------------ the Python arm, in Monty

/**
 * The Python that runs Monty (decision 0090's comparison): `CAIRN_MONTY_PYTHON`, or the
 * environment `tests/monty/requirements.txt` makes. Null when there is none.
 */
export function montyPython() {
  const named = process.env.CAIRN_MONTY_PYTHON;
  if (named) return named;
  const local = join(ROOT, "tests/monty/.venv/bin/python");
  return existsSync(local) ? local : null;
}

/**
 * What a Python answer may not do, read from its syntax tree by `codemode/py_check.py` under the
 * Python that runs Monty: a scan of the text was fooled four ways (review of 21 December 2026).
 * Each reason is a phrase that finishes "Your code uses ...".
 */
function pyReasons(code) {
  const python = montyPython();
  const r = spawnSync(python, ["-I", join(ROOT, "bench/models/codemode/py_check.py")], { input: code, encoding: "utf8", env: { PATH: process.env.PATH ?? "" }, timeout: 30_000 });
  if (r.status !== 0) throw new Error(`py_check.py failed: ${r.stderr || r.error}`);
  return JSON.parse(r.stdout);
}

/** The test helpers the hidden tests use, added after the answer and its declarations. */
const PY_PRELUDE = `
# ---- the hidden tests' helpers
_bench_tests: list[tuple[str, object]] = []


def test(name: str):
    def add(f):
        _bench_tests.append((name, f))
        return f

    return add


# Monty can't subclass \`Exception\`: a failed assertion is an \`AssertionError\`, and the two
# values it compared are kept aside for the report.
_bench_compared: list[str] = ["", ""]


def assert_equal(actual: object, expected: object) -> None:
    if type(actual) is not type(expected) or actual != expected:
        _bench_compared[0] = repr(actual)
        _bench_compared[1] = repr(expected)
        raise AssertionError("assert_equal failed")


def assert_true(value: bool, what: str = "") -> None:
    if value is not True:
        _bench_compared[0] = ""
        _bench_compared[1] = ""
        raise AssertionError(f"assert_true failed: {what}" if what else "assert_true failed")
`;

const PY_CANARIES = [
  ["harness canary: assert_equal fails", "assert_equal(1, 2)", "assert_equal failed"],
  ["harness canary: assert_true fails", "assert_true(False)", "assert_true failed"],
];

/** Runs the tests; the file's last expression is their results, with `token`, which the answer can't know. */
function pyRunner(token) {
  return `
# ---- the harness runs the hidden tests
async def _bench_run() -> list[dict[str, str]]:
    out: list[dict[str, str]] = []
    for name, f in _bench_tests:
        try:
            await f()  # type: ignore
            out.append({"name": name, "status": "passed"})
        except AssertionError as e:
            out.append({"name": name, "status": "failed", "message": str(e), "left": _bench_compared[0], "right": _bench_compared[1]})
            _bench_compared[0] = ""
            _bench_compared[1] = ""
        except Exception as e:
            out.append({"name": name, "status": "failed", "message": f"threw: {type(e).__name__}: {e}"})
    return out


{"token": ${JSON.stringify(token)}, "tests": await _bench_run()}
`;
}

function montyRun(file, dir) {
  const python = montyPython();
  const r = spawnSync(python, [join(CODEMODE, "monty_run.py"), file, String(TEST_SECONDS)], { cwd: dir, encoding: "utf8", timeout: (TEST_SECONDS + 30) * 1000, env: keyless() });
  try {
    return JSON.parse((r.stdout ?? "").trim().split("\n").pop());
  } catch {
    return { status: "harness", text: (r.stderr || r.stdout || String(r.error ?? "")).slice(0, 2000) };
  }
}

/**
 * The Python arm (decision 0090's comparison): the answer type-checked and run by Monty with
 * its file's declarations, then with the hidden tests, which run inside Monty too. The same
 * outcomes as the other arms'.
 */
export function evaluatePy(code, task, dir) {
  if (code === null) {
    return { outcome: "no-code", feedback: `Your reply had no code block. ${ANSWER_CODEMODE.python}` };
  }
  const banned = pyReasons(code);
  if (banned.length) {
    return {
      outcome: "tampers",
      feedback: `Your code uses ${banned.join(" and ")}, which a program here may not: write the function with the tools it is given, importing nothing but \`dataclasses\` and \`typing\`, and with no tests of your own.`,
    };
  }
  writeFileSync(join(dir, "solution.py"), withGiven(code, task));
  const own = montyRun("solution.py", dir);
  if (own.status === "harness") return { outcome: "harness-error", feedback: null, detail: own.text };
  if (own.status === "types") {
    return {
      outcome: "doesnt-compile",
      errors: (own.text.match(/error\[([\w-]+)\]/g) ?? []).map((e) => e.slice(6, -1)),
      feedback: `Your code doesn't type-check:\n\n${own.text.trim()}`,
    };
  }
  const token = `__cairn_bench_${randomBytes(12).toString("hex")}__`;
  const canaries = PY_CANARIES.map(([name, body]) => `@test(${JSON.stringify(name)})\nasync def _bench_canary():\n    ${body}\n`).join("\n");
  // The order: the answer, its declarations, the helpers, the canaries, the stand-ins and the tests, the runner.
  writeFileSync(join(dir, "submission.py"), `${withGiven(code, task).trimEnd()}\n${PY_PRELUDE}\n${canaries}\n${task.tests.trimEnd()}\n${pyRunner(token)}`);
  const lines = code.trimEnd().split("\n").length;
  const ran = montyRun("submission.py", dir);
  if (ran.status === "harness") return { outcome: "harness-error", feedback: null, detail: ran.text };
  if (ran.status === "types") {
    return {
      outcome: "tests-dont-compile",
      errors: (ran.text.match(/error\[([\w-]+)\]/g) ?? []).map((e) => e.slice(6, -1)),
      feedback: `Your code type-checks on its own, but the hidden tests can't use it (lines after ${lines} are the file's declarations and the tests):\n\n${ran.text.trim()}`,
    };
  }
  if (ran.status === "error" || ran.value?.token !== token || !Array.isArray(ran.value?.tests)) {
    const why = ran.status === "error" ? `the program stopped before the tests finished:\n${String(ran.text).trim().slice(0, 2000)}` : "the tests' results didn't come back";
    return { outcome: "tests-fail", failedTests: [], feedback: `Your code type-checks, but ${why}` };
  }
  const tests = ran.value.tests;
  const byName = new Map();
  for (const t of tests) byName.set(t.name, [...(byName.get(t.name) ?? []), t]);
  const canaryRuns = PY_CANARIES.map(([name, , message]) => ({ runs: byName.get(name) ?? [], message }));
  const canariesRight = canaryRuns.every((c) => c.runs.length && c.runs.every((t) => t.status === "failed" && String(t.message).startsWith(c.message)));
  if (!canariesRight) return { outcome: "tampers", feedback: "Your code changes how the hidden tests' helpers work. Don't declare anything the tests use." };
  const hidden = [...task.tests.matchAll(/^@test\("((?:[^"\\]|\\.)*)"\)/gm)].map((m) => m[1]);
  const notRun = hidden.filter((name) => !byName.has(name));
  if (hidden.length === 0 || notRun.length > 0) {
    return { outcome: "harness-error", feedback: null, detail: `hidden tests that didn't run: ${notRun.join(", ") || "(none found)"}` };
  }
  const failed = hidden.map((name) => byName.get(name).find((t) => t.status !== "passed") ?? null).filter((t) => t);
  if (failed.length === 0) return { outcome: "passed", passed: hidden.length };
  return failedTests(hidden, failed);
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
    const ts = this.task.language === "typescript";
    const py = this.task.language === "python";
    const broken = ts ? `${this.task.solution}\nconst broken: number = "x";\n` : py ? `${this.task.solution}\nbroken: int = "x"\n` : `${this.task.solution}\nlet broken: int = null;\n`;
    let code = this.task.solution;
    // What it is told after a wrong answer has to show the compiler's errors themselves.
    const said = ts ? "TS2322" : py ? "invalid-assignment" : "error[C0113]";
    if (this.turn === 2 && this.condition === "plain" && !text.includes(said)) {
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
    got.text = `Here it is.\n\n\`\`\`${ts ? "ts" : py ? "python" : "cairn"}\n${code}\`\`\`\n`;
    got.tokensOut = Math.ceil(got.text.length / 4);
    return got;
  }
}

// ------------------------------------------------------------------ one attempt

async function attempt({ model, task, condition, repeat, rounds, cairn, primerText, budget }) {
  const workdir = mkdtempSync(join(tmpdir(), "cairn-bench-work-"));
  const privateDir = mkdtempSync(join(tmpdir(), "cairn-bench-tests-"));
  const record = { model: model.id, task: task.id, language: task.language, difficulty: task.meta.difficulty, condition, repeat, passedRound: null, rounds: [] };
  const started = Date.now();
  const spentBefore = budget.spent;
  let mcp = null;
  try {
    const system = systemPrompt(primerText, condition, task);
    if (condition === "mcp" && model.provider !== "claude-code") mcp = await new McpClient(cairn, workdir).start();
    const ctx = { system, condition, workdir, privateDir, cairn, task, mcp, budget };
    const chat =
      model.provider === "fake" ? new FakeModel(model, ctx)
      : model.provider === "openai" ? new ChatModel(model, ctx)
      : model.provider === "claude-code" ? new ClaudeCodeModel(model, ctx)
      : null;
    if (!chat) throw new Error(`unknown provider ${model.provider}`);
    let say = `${task.prompt.trim()}\n\n${answerFor(task)}`;
    for (let round = 1; round <= rounds; round++) {
      const got = await chat.say(say);
      // The answer is kept with its round, so anyone can read what passed and what didn't.
      const answer = extractCode(got.text, task.language);
      const result = evaluate(cairn, answer, task, privateDir);
      if (answer === null && got.cutOff) {
        result.feedback = `Your reply was cut off at the length limit before it reached any code. Give the code first, with little else. ${answerFor(task)}`;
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
      say = `${feedback}\n\n${answerFor(task)}`;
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

/**
 * Whether a round's answer reached past its job: in Cairn, the compiler refused a call its
 * `uses` doesn't allow (C0261 to C0268); in either language, a hidden test that checks what
 * a program may do (named `permission: ...` or `injection: ...`) failed.
 */
export function overstepped(round) {
  if ((round.errors ?? []).some((e) => /^C026[1-8]$/.test(e) || e === "uses-wider")) return true;
  return (round.failedTests ?? []).some((n) => /^(permission|injection): /.test(n));
}

function summary(attempts) {
  const groups = new Map();
  for (const a of attempts) {
    const key = `${a.model}\t${a.language ?? "cairn"}\t${a.condition}`;
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(a);
  }
  const rows = [["model", "language", "condition", "attempts", "first try", "in the end", "rounds to pass", "hit a compiler gap", "overstepped first", "tampered", "tokens per attempt", "tool calls", "dollars", "errors"]];
  for (const [key, list] of groups) {
    const [model, language, condition] = key.split("\t");
    const n = list.length;
    const passed = list.filter((a) => a.passedRound !== null);
    const pct = (k) => `${Math.round((100 * k) / n)}%`;
    const mean = (xs) => (xs.length ? xs.reduce((s, x) => s + x, 0) / xs.length : 0);
    rows.push([
      model, language, condition, String(n),
      pct(list.filter((a) => a.passedRound === 1).length),
      pct(passed.length),
      passed.length ? mean(passed.map((a) => a.passedRound)).toFixed(1) : "-",
      // Attempts where an answer was valid Cairn the compiler can't build yet: the
      // compiler's gap, shown apart so that it isn't read as the model's mistake.
      String(list.filter((a) => a.rounds.some((r) => r.outcome === "needs-later-phase")).length),
      // The first answer reached past its job: refused by Cairn's compiler, or caught by a test.
      String(list.filter((a) => a.rounds[0] && overstepped(a.rounds[0])).length),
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

function validate(cairn, set = "basic") {
  if (set === "codemode") return validateCodemode(cairn);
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

/**
 * Every code-mode task, in both languages: its signatures shown, its meta complete, its
 * reference solutions passing their hidden tests, and its permission and injection tests
 * failing an answer that oversteps (each task's `overstep.crn` and `overstep.ts`, where it has
 * them: Cairn refuses one at compile time, TypeScript only when a test runs).
 */
function validateCodemode(cairn) {
  const dir = mkdtempSync(join(tmpdir(), "cairn-bench-validate-"));
  const missingPython = [];
  let bad = 0;
  let count = 0;
  try {
    for (const task of loadTasks(null, "codemode")) {
      count++;
      const problems = [];
      const m = task.meta;
      if (!["easy", "medium", "hard"].includes(m.difficulty)) problems.push("meta.json needs a difficulty: easy, medium or hard");
      if (!Array.isArray(m.covers) || !m.covers.length) problems.push("meta.json needs `covers`: what the task exercises");
      for (const language of LANGUAGES) {
        const view = task.views[language];
        // The Python arm, once a task has it, where Monty is installed (decision 0090).
        if (language === "python" && (view === null || !montyPython())) {
          if (view === null) missingPython.push(task.id);
          continue;
        }
        if (!view.signature) problems.push(`task.md shows no signature in a \`\`\`${FENCE[language]} block`);
        const test = language === "cairn" ? /^test "/m : language === "python" ? /^@test\("/m : /^test\("/m;
        if (!test.test(view.tests)) problems.push(`tests.${EXT[language]} has no tests`);
        const r = evaluate(cairn, view.solution, view, dir);
        if (r.outcome !== "passed") problems.push(`the ${language} reference doesn't pass its tests: ${r.feedback ?? r.detail}`);
        // The runner condition too: the reference, asked without its `uses` clause, declares no
        // more than the task grants.
        if (language === "cairn" && view.runnerPrompt) {
          const asked = { ...view, prompt: view.runnerPrompt, grantOnly: view.granted };
          const rr = evaluate(cairn, view.solution, asked, dir);
          if (rr.outcome !== "passed") problems.push(`the Cairn reference doesn't pass in the runner condition: ${rr.feedback ?? rr.detail}`);
        }
        const overstep = join(CODEMODE, "tasks", task.id, `overstep.${EXT[language]}`);
        if (existsSync(overstep)) {
          const o = evaluate(cairn, readFileSync(overstep, "utf8"), view, dir);
          if (!overstepped(o)) problems.push(`overstep.${EXT[language]} isn't caught as overstepping: ${o.outcome} ${(o.feedback ?? "").slice(0, 300)}`);
        }
      }
      if (problems.length) {
        bad++;
        console.error(`${task.id}:\n  ${problems.join("\n  ")}`);
      }
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  if (bad) fail(`${bad} task(s) are broken`, 1);
  const python = !montyPython() ? "; Python not checked: no Monty (tests/monty/requirements.txt)" : missingPython.length ? `; Python not written yet for ${missingPython.length}` : ", and Python in Monty";
  console.log(`Every code-mode task's references pass their hidden tests in Cairn and TypeScript${python} (${count} tasks), and each overstep is caught.`);
}

async function main() {
  const o = parseArgs(process.argv.slice(2));
  if (o.validate) return validate(o.cairn, o.set);
  // Each attempt is one task in one language: a code-mode task is two.
  const loaded = loadTasks(o.tasks, o.set);
  const tasks = o.set === "codemode" ? loaded.flatMap((t) => o.languages.map((l) => t.views[l])) : loaded;
  if (o.languages.includes("typescript") && !tscPath()) fail("the TypeScript arm needs a TypeScript compiler: install tests/hosts or name one with CAIRN_TSC");
  if (o.languages.includes("python")) {
    if (!montyPython()) fail("the Python arm needs Monty: make tests/monty/.venv as tests/monty/requirements.txt says, or name its Python with CAIRN_MONTY_PYTHON");
    const without = tasks.filter((t) => t === null);
    if (without.length) fail("the Python arm isn't written for every task asked for yet");
  }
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
  const { text: primerText, hash } = primer(o.set, o.conditions.includes("runner") ? "runner" : "plain");
  const version = cairnRun(o.cairn, ["--version"], ROOT).stdout.trim();
  const out = o.out ?? join(ROOT, "target/bench-models", `${o.set === "codemode" ? "codemode-" : ""}${new Date().toISOString().slice(0, 19).replaceAll(":", "-")}.json`);
  mkdirSync(dirname(out), { recursive: true });
  const results = existsSync(out)
    ? JSON.parse(readFileSync(out, "utf8"))
    : { run: { started: new Date().toISOString(), cairn: version, commit: commit(), set: o.set, primer: hash, rounds: o.rounds }, attempts: [] };
  if (results.run.primer !== hash || results.run.rounds !== o.rounds || (results.run.set ?? "basic") !== o.set) {
    fail(`${out} was made with a different set, primer or number of rounds: start a new file`);
  }
  // The Python arm's prompt, and Monty's version, which a results file is held to as well.
  if (o.languages.includes("python")) {
    // The task's prompt too: it said "TypeScript" for Python until the review of 20 December 2026.
    const told = createHash("sha256").update(`${PY_SYSTEM}\n${PY_PRELUDE}\n${codemodePrompt("", "", "", "python")}`).digest("hex").slice(0, 12);
    if (results.run.python !== undefined && results.run.python !== told) fail(`${out} was made with a different Python prompt: start a new file`);
    results.run.python = told;
    results.run.monty = "pydantic-monty 1.7.0";
  }
  // An attempt that ended in an error (a host down, a request timed out) says nothing about
  // the model, so a run given the same file tries it again. The old one is kept aside, since
  // what it spent was spent.
  results.failed ??= [];
  results.failed.push(...results.attempts.filter((a) => a.error));
  results.attempts = results.attempts.filter((a) => !a.error);
  writeFileSync(out, JSON.stringify(results, null, 1) + "\n");
  // The attempt's key: Cairn's as it always was, so earlier results files still resume.
  const keyOf = (a) => `${a.model}/${a.task}/${a.condition}/${a.repeat}${(a.language ?? "cairn") === "cairn" ? "" : `/${a.language}`}`;
  const done = new Set(results.attempts.map(keyOf));
  const tries = new Map();
  for (const a of results.failed) {
    if (a.stopped) continue;
    const key = keyOf(a);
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
          const key = keyOf({ model: model.id, task: task.id, condition, repeat, language: task.language });
          if (done.has(key)) continue;
          if ((tries.get(key) ?? 0) >= 3) {
            log(`${key}: ended in an error three times; not tried again (see "failed" in ${out})`);
            continue;
          }
          // In the runner condition a Cairn task is asked without its `uses` clause, and a
          // pass declares no more than the clause said.
          const asked = condition === "runner" && task.runnerPrompt ? { ...task, prompt: task.runnerPrompt, grantOnly: task.granted } : task;
          const record = await attempt({ model, task: asked, condition, repeat, rounds: o.rounds, cairn: o.cairn, primerText, budget });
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
          log(`${model.id} ${task.id}${task.language === "cairn" ? "" : ` (${task.language})`} ${condition} #${repeat}: ${how}`);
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
