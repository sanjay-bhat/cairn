// Runs one code-mode program (decision 0093): in a worker thread of a process of its own,
// which `codemode-child.mjs` starts with its memory capped, or inline, in the host's own thread.
// Either way the program gets its tools as one module per server (`tools:tracker`), each
// call going to the host, and nothing else; its output is capped, its steps counted, and how
// it ended is said as one of the runner's outcomes.

import { isMainThread, parentPort, workerData } from "node:worker_threads";

/**
 * A call's arguments, as the one text that is shown, recorded and sent. The program's own text
 * is read and written again, so whoever reads it reads the same: a name written twice is read
 * as its first by one reader and its last by another, and a number a `double` can't hold
 * changes in any reader that is JavaScript (review of 22 December 2026: a person was shown one address
 * and the server sent another). Either is refused, with `wrong` saying why.
 */
function exactly(given) {
  const refuse = (why) => ({ args: given, wrong: `the call wasn't made: ${why}` });
  let value;
  try {
    value = JSON.parse(given);
  } catch {
    return refuse("an argument isn't one JSON value: a number that is `NaN` or infinite, or JSON text that isn't JSON");
  }
  try {
    const why = unlike(given);
    return why === null ? { args: JSON.stringify(value) } : refuse(why);
  } catch (e) {
    return refuse(`its arguments couldn't be read: ${e?.message ?? e}`);
  }
}

/**
 * What in a JSON text two readers would read differently, or `null`. It is known to be JSON,
 * so its strings, numbers and brackets are all there is to look at. A string is walked, not
 * matched: a pattern for one ran out of stack at a few million escapes (review of
 * 22 December 2026).
 */
function unlike(json) {
  const open = [];
  const colon = /[ \t\r\n]*:/y;
  const number = /-?\d[\d.eE+-]*/y;
  for (let i = 0; i < json.length; i++) {
    const c = json[i];
    if (c === "{") open.push(new Set());
    else if (c === "}") open.pop();
    else if (c === '"') {
      const start = i;
      for (i++; json[i] !== '"'; i++) if (json[i] === "\\") i++;
      colon.lastIndex = i + 1;
      if (!colon.test(json)) continue;
      const name = JSON.parse(json.slice(start, i + 1));
      if (open.at(-1).has(name)) return `its arguments have ${JSON.stringify(name.length > 100 ? `${name.slice(0, 100)}...` : name)} twice`;
      open.at(-1).add(name);
    } else if (c === "-" || (c >= "0" && c <= "9")) {
      number.lastIndex = i;
      const [token] = number.exec(json);
      const n = Number(token);
      if (!Number.isFinite(n) || decimal(token) !== decimal(JSON.stringify(n))) return `${token.slice(0, 40)} is a number that can't be sent exactly`;
      i += token.length - 1;
    }
  }
  return null;
}

/** A JSON number as its digits and its power of ten: one text for one value, `1.50` as `1.5`. */
function decimal(token) {
  const [, minus, whole, fraction = "", power = "0"] = /^(-?)(\d+)(?:\.(\d+))?(?:[eE](.+))?$/.exec(token);
  const digits = whole + fraction;
  let from = 0;
  let to = digits.length;
  while (from < to && digits[from] === "0") from++;
  while (to > from && digits[to - 1] === "0") to--;
  if (from === to) return "0";
  return `${minus}${digits.slice(from, to)}e${Number(power) - fraction.length + digits.length - to}`;
}

/**
 * JSON text with every character in it that can't be seen, or that moves a terminal's cursor,
 * written as its escape: the same value, so what a person is shown before they say yes is what
 * will be sent (decision 0095, P-7). A space is the one blank left as it is.
 */
function visible(json) {
  return json.replace(/(?! )[\p{Cc}\p{Cf}\p{Zs}\p{Zl}\p{Zp}\p{Default_Ignorable_Code_Point}\u2800]/gu, (c) =>
    Array.from({ length: c.length }, (_, i) => `\\u${c.charCodeAt(i).toString(16).padStart(4, "0")}`).join(""),
  );
}

/** What the program printed went past the cap. */
class OutputLimit extends Error {}

// A frame of the program's own file: `main (src/main.crn:12:1)`, its line.
const lineOf = (frames) => {
  for (const f of frames) {
    const m = /\(src\/main\.crn:(\d+):\d+\)/.exec(f);
    if (m) return Number(m[1]);
  }
  return null;
};

/**
 * Runs the built program. `call(module, method, args, step, shown)` makes a tool call, at the
 * step the program had taken, with what a person is shown of its arguments where one `asks`, and resolves to its answer as JSON text, or rejects with what to
 * throw into the program. A call past the budget, `calls` and the `sent` characters of
 * arguments they may have between them, is refused here and never made; `onStopped` is told
 * of the first hundred. Resolves to how it ended: `{ outcome, output, steps, ... }`.
 */
export async function execute({ loader, wasm, steps, output: cap, sent: most, memoryMb, asks = false, calls = {}, covering = {}, grant, servers, granted = [], call, onStopped, onOutput }) {
  const { instantiate, asPanic, cairnFrames } = await import(`data:text/javascript;base64,${Buffer.from(loader).toString("base64")}`);
  let printed = "";
  const add = (s) => {
    const room = cap - printed.length;
    const kept = s.length > room ? s.slice(0, Math.max(0, room)) : s;
    printed += kept;
    if (kept.length > 0) onOutput?.(kept);
    if (s.length > room) throw new OutputLimit();
  };
  const output = { print: (s) => add(`${s}\n`), write: (s) => add(String(s)), flush() {} };
  // A module for each server, filled with its tools and nothing else: no property is read
  // from a prototype, so the program can bind nothing the host didn't name.
  const modules = new Map();
  // What the program shows of how it ended goes back to the model too, so it keeps to the
  // output's cap (review of 20 December 2026: a panic's message didn't).
  const capped = (s) => (String(s).length > cap ? `${String(s).slice(0, cap)}... (cut at ${cap} characters)` : String(s));
  let made;
  const counted = Object.create(null);
  let sent = 0;
  let stops = 0;
  // Held to the budget before it leaves this thread: a program that asks for ever costs its
  // own time and memory, and none of the host's (Phase 5's security audit, 5-2).
  const ask = async (module, method, given) => {
    const step = made?.stepsTaken() ?? 0;
    const stop = (message, error = new Error(message)) => {
      if (stops++ < 100) onStopped?.(module, method, step, message.slice(0, 1000));
      return error;
    };
    const tooMuch = () => stop(`the call wasn't made: a run may send ${most} characters of arguments in all, and this would be more`);
    if (given.length > most - sent) throw tooMuch();
    const { args, wrong } = exactly(given);
    if (wrong) throw stop(wrong);
    // Written again it can be longer: `1e20` is.
    if (args.length > most - sent) throw tooMuch();
    // What a person is shown is made here, since that too costs time, and counts in its place.
    const shown = asks ? visible(args) : undefined;
    const size = Math.max(args.length, shown?.length ?? 0);
    if (size > most - sent) throw tooMuch();
    const keys = covering[`${module} ${method}`] ?? [];
    for (const key of keys) {
      if ((counted[key] ?? 0) >= calls[key]) {
        throw stop("past its budget of calls", Object.assign(new Error(JSON.stringify({ capability: key, limit: calls[key] })), { name: "CairnBudgetExceeded" }));
      }
    }
    for (const key of keys) counted[key] = (counted[key] ?? 0) + 1;
    sent += size;
    return call(module, method, args, step, shown);
  };
  for (const [module, methods] of Object.entries(servers)) {
    const tools = Object.create(null);
    for (const method of methods) {
      tools[method] = granted.includes(`${module} ${method}`)
        ? (args) => ask(module, method, args)
        : () => Promise.reject(new Error(`\`${method}\` isn't granted to this run`));
    }
    modules.set(module, tools);
  }
  try {
    // Its logs go nowhere: a code-mode run's output is what it printed, and a log written to
    // the host's own output, inline, had no cap (review of 20 December 2026).
    made = await instantiate({ bytes: wasm, output, modules, grant, steps, log: () => {} });
  } catch (error) {
    return { outcome: "refused", output: printed, steps: 0, refused: [{ reason: "host", message: error.message }] };
  }
  // A program of comments and functions has no `main`: said so, not as the engine's own error.
  if (typeof made.exports?.main !== "function") {
    return { outcome: "refused", output: printed, steps: 0, refused: [{ reason: "nothing to run", message: "the program has no statements to run: declaring functions and records does nothing until a statement uses them" }] };
  }
  const taken = () => made.stepsTaken() ?? 0;
  try {
    await made.call("main");
    return { outcome: "finished", output: printed, steps: taken() };
  } catch (error) {
    if (error instanceof OutputLimit) return { outcome: "budget", output: printed, steps: taken(), budget: { limit: "output", max: cap } };
    const panic = asPanic(error);
    if (!panic) return { outcome: "panicked", output: printed, steps: taken(), panic: { message: capped(error?.message ?? error), frames: [] } };
    const frames = cairnFrames(panic);
    // Its buffers are in the module's own memory, whose most is the budget's.
    if (panic.message === "out of memory for buffers" && made.exports.memory) {
      return { outcome: "budget", output: printed, steps: taken(), budget: { limit: "memory", max: Math.floor(memoryMb), line: lineOf(frames) } };
    }
    if (panic.name === "CairnSteps") return { outcome: "budget", output: printed, steps: taken(), budget: { limit: "steps", max: Number(steps), line: lineOf(frames) } };
    if (panic.name === "CairnEnded") {
      const value = panic.message.replace(/^a `\?` ended the program: /, "");
      return { outcome: "ended", output: printed, steps: taken(), ended: { value: capped(value), line: lineOf(frames) } };
    }
    return { outcome: "panicked", output: printed, steps: taken(), panic: { message: capped(panic.message), frames, line: lineOf(frames) } };
  }
}

// Started as a worker by `codemode.mjs`: tool calls go to the host as messages.
if (!isMainThread && workerData?.cairnCodemode === 1) {
  const pending = new Map();
  let next = 0;
  parentPort.on("message", (m) => {
    const p = pending.get(m.id);
    if (!p) return;
    pending.delete(m.id);
    if (m.ok) p.resolve(m.text);
    else {
      const e = new Error(m.message);
      e.name = m.name;
      p.reject(e);
    }
  });
  const call = (module, method, args, step, shown) =>
    new Promise((resolve, reject) => {
      const id = next++;
      pending.set(id, { resolve, reject });
      parentPort.postMessage({ type: "call", id, module, method, args, step, shown });
    });
  const onOutput = (s) => parentPort.postMessage({ type: "printed", s });
  const onStopped = (module, method, step, message) => parentPort.postMessage({ type: "stopped", module, method, step, message });
  const done = await execute({ ...workerData, call, onStopped, onOutput });
  parentPort.postMessage({ type: "done", done });
}

// Started as the compiler's thread: a request at a time, each answered with its reply.
if (!isMainThread && workerData?.cairnCompiler !== undefined) {
  const { loadCompiler } = await import("./compiler.mjs");
  const compiler = await loadCompiler(workerData.cairnCompiler);
  parentPort.on("message", async (input) => {
    try {
      parentPort.postMessage({ ok: true, reply: await compiler.request(input) });
    } catch (e) {
      parentPort.postMessage({ ok: false, name: e?.name ?? "Error", message: String(e?.message ?? e) });
    }
  });
}
