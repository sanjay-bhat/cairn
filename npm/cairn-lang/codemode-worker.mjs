// Runs one code-mode program (decision 0093): in a worker thread, which `codemode.mjs` starts
// with its memory capped and ends when its time is up, or inline, in the host's own thread.
// Either way the program gets its tools as one module per server (`tools:tracker`), each
// call going to the host, and nothing else; its output is capped, its steps counted, and how
// it ended is said as one of the runner's outcomes.

import { isMainThread, parentPort, workerData } from "node:worker_threads";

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
 * Runs the built program. `call(module, method, args, step)` makes a tool call, at the step
 * the program had taken, and resolves to its answer as JSON text, or rejects with what to
 * throw into the program. Resolves to how it ended: `{ outcome, output, steps, ... }`.
 */
export async function execute({ loader, wasm, steps, output: cap, grant, servers, granted = [], call, onOutput }) {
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
  for (const [module, methods] of Object.entries(servers)) {
    const tools = Object.create(null);
    for (const method of methods) {
      tools[method] = granted.includes(`${module} ${method}`)
        ? (args) => call(module, method, args, made?.stepsTaken() ?? 0)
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
  const call = (module, method, args, step) =>
    new Promise((resolve, reject) => {
      const id = next++;
      pending.set(id, { resolve, reject });
      parentPort.postMessage({ type: "call", id, module, method, args, step });
    });
  const onOutput = (s) => parentPort.postMessage({ type: "printed", s });
  const done = await execute({ ...workerData, call, onOutput });
  parentPort.postMessage({ type: "done", done });
}
