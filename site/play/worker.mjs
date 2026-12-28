// The playground's worker: compiles and runs what the page sends it, off the page's own
// thread, so a program that never finishes can be stopped by ending the worker.
//
//   in:  { id, kind: "check" | "format" | "run", source, name }
//   out: { type: "ready", version } once, or { type: "failed", message }
//        { id, type: "checked", report, ms }      every kind but format
//        { id, type: "output", text }             while a program runs
//        { id, type: "done", ... }                the last message for a request

import { loadCompiler, CompilerCrash } from "./compiler.mjs";
import { instantiate, asPanic, cairnFrames, CairnHostError } from "./loader.mjs";

// What a program may print before it's stopped: a page can't show more anyway.
const MAX_OUTPUT = 200_000;

let compiler;
const ready = loadCompiler().then(
  (c) => {
    compiler = c;
    postMessage({ type: "ready", version: c.version });
  },
  (error) => {
    postMessage({ type: "failed", message: String(error.message ?? error) });
    throw error;
  },
);

class OutputLimit extends Error {}

/** Collects what the program prints and sends it on in pieces, up to the limit. */
function makeOutput(id) {
  let line = "", pending = "", total = 0, sent = performance.now();
  const flush = () => {
    if (pending) postMessage({ id, type: "output", text: pending });
    pending = "";
    sent = performance.now();
  };
  const add = (s) => {
    const room = MAX_OUTPUT - total;
    if (s.length > room) {
      // Only as much as fits is sent, however much one `Print` holds.
      pending += s.slice(0, room);
      total = MAX_OUTPUT;
      flush();
      throw new OutputLimit();
    }
    total += s.length;
    pending += s;
    // The page hears nothing while the program runs unless it's told now.
    if (pending.length > 8192 || performance.now() - sent > 60) flush();
  };
  return {
    print: (s) => {
      const whole = line + s + "\n";
      line = "";
      add(whole);
    },
    write: (s) => {
      // A line being written counts before it's finished, so one that never ends
      // can't grow without limit.
      line += s;
      if (total + line.length > MAX_OUTPUT) {
        const whole = line;
        line = "";
        add(whole);
      }
    },
    flush: () => {
      const rest = line;
      line = "";
      if (rest) add(rest + "\n");
      flush();
    },
  };
}

async function runProgram(id, wasm) {
  const output = makeOutput(id);
  let instance;
  try {
    instance = await instantiate({ bytes: wasm, output });
  } catch (error) {
    // What the loader itself refuses, such as files, which a page has none of.
    if (error instanceof CairnHostError) return { exit: 1, refused: error.message };
    // The compiler's output needs Wasm GC; the compiler itself doesn't.
    return { exit: 1, unsupported: String(error.message ?? error) };
  }
  const started = performance.now();
  const took = () => performance.now() - started;
  const limit = Error.stackTraceLimit;
  Error.stackTraceLimit = 200;
  try {
    // Through `call`: a program that waits has to be entered that way (decision 0047).
    const result = await instance.call("main");
    output.flush();
    return { exit: typeof result === "number" ? result : 0, ms: took() };
  } catch (error) {
    if (error instanceof OutputLimit) return { exit: 1, ms: took(), truncated: true };
    try {
      output.flush();
    } catch {
      return { exit: 1, ms: took(), truncated: true };
    }
    const panic = asPanic(error);
    if (!panic) throw error;
    // A `?` that ended the program is an error it met, exit code 1 (decision 0094).
    const ended = panic.name === "CairnEnded";
    return { exit: ended ? 1 : 101, ms: took(), panic: { message: panic.message, frames: cairnFrames(panic), ended } };
  } finally {
    Error.stackTraceLimit = limit;
  }
}

onmessage = async ({ data: { id, kind, source, name = "main.crn" } }) => {
  try {
    await ready;
    if (kind === "format") {
      postMessage({ id, type: "done", ...(await compiler.format(source, name)) });
      return;
    }
    const started = performance.now();
    const report = await (kind === "run" ? compiler.build(source, name) : compiler.check(source, name));
    const wasm = report.wasm;
    delete report.wasm;
    postMessage({ id, type: "checked", report, ms: performance.now() - started });
    if (kind !== "run" || !report.built) {
      postMessage({ id, type: "done" });
    } else if (!report.runs) {
      postMessage({ id, type: "done", nothing: true });
    } else {
      postMessage({ id, type: "done", ...(await runProgram(id, wasm)) });
    }
  } catch (error) {
    postMessage({
      id,
      type: "done",
      crash: error instanceof CompilerCrash ? error.message : String(error?.message ?? error),
    });
  }
};
