// Loader written by `cairn build`. Runs the Cairn program in the .wasm file next to it.
//
//   node program.mjs            run it (Node 22 or later)
//   import { run } from "./program.mjs"   from your own JavaScript, in Node or a browser
//
// Output goes to stdout in Node and to the console in a browser.

const WASM_FILE = "__CAIRN_WASM__";

const isNode = typeof process !== "undefined" && !!process.versions?.node;

/** A Cairn panic: `panic(...)`, integer overflow, division by zero and other bugs. */
export class CairnPanic extends Error {
  constructor(message, options) {
    super(message, options);
    this.name = "CairnPanic";
  }
}

const TRAPS = ["integer overflow", "number out of range for the conversion"];

// Wasm's own traps, in the words Cairn's spec uses.
const ENGINE_TRAPS = [
  [/divide by zero|remainder by zero/i, "division by zero"],
  [/divide result unrepresentable|integer overflow/i, "integer overflow"],
  [/float unrepresentable|invalid conversion/i, "number out of range for the conversion"],
  [/call stack|too much recursion/i, "stack overflow (too much recursion)"],
];

/** The shortest decimal that reads back as the same `float`, as C# prints it. */
function floatToString(x) {
  if (!Number.isFinite(x)) return String(x);
  for (let p = 1; p <= 9; p++) {
    const s = Number(x.toPrecision(p));
    if (Math.fround(s) === x) return String(s);
  }
  return String(x);
}

// JS String Builtins, written in JavaScript for engines that don't provide them natively.
const jsString = {
  concat: (a, b) => a + b,
  equals: (a, b) => (a === b ? 1 : 0),
  compare: (a, b) => (a < b ? -1 : a > b ? 1 : 0),
  length: (s) => s.length,
};

function makeOutput() {
  if (isNode) {
    return {
      print: (s) => process.stdout.write(s + "\n"),
      write: (s) => process.stdout.write(s),
      flush: () => {},
    };
  }
  let line = "";
  return {
    print: (s) => {
      console.log(line + s);
      line = "";
    },
    write: (s) => {
      line += s;
    },
    flush: () => {
      if (line) console.log(line);
      line = "";
    },
  };
}

async function readModule() {
  const url = new URL(WASM_FILE, import.meta.url);
  if (isNode) {
    const { readFile } = await import("node:fs/promises");
    return readFile(url);
  }
  const response = await fetch(url);
  return response.arrayBuffer();
}

/** Compiles and instantiates the module. Returns its exports and the output sink. */
export async function instantiate() {
  const bytes = await readModule();
  // Engines with JS String Builtins use these options; older ones ignore them and use the
  // imports below instead.
  const module = await WebAssembly.compile(bytes, {
    builtins: ["js-string"],
    importedStringConstants: "'",
  });
  const strings = {};
  for (const imp of WebAssembly.Module.imports(module)) {
    if (imp.module === "'") strings[imp.name] = imp.name;
  }
  const output = makeOutput();
  const cairn = {
    print: (s) => output.print(s),
    write: (s) => output.write(s),
    panic: (message) => {
      throw new CairnPanic(message);
    },
    trap: (code) => {
      throw new CairnPanic(TRAPS[code] ?? "trap");
    },
    int_to_string: (n) => String(n),
    long_to_string: (n) => String(n),
    float_to_string: floatToString,
    double_to_string: (n) => String(n),
    fmod: (a, b) => a % b,
  };
  const instance = await WebAssembly.instantiate(module, {
    cairn,
    "wasm:js-string": jsString,
    "'": strings,
  });
  return { exports: instance.exports, output };
}

/** Turns an engine error into a Cairn panic, or returns undefined if it isn't one. */
export function asPanic(error) {
  if (error instanceof CairnPanic) return error;
  const isTrap =
    error instanceof WebAssembly.RuntimeError ||
    (error instanceof RangeError && /call stack/i.test(error.message));
  if (!isTrap) return undefined;
  for (const [pattern, message] of ENGINE_TRAPS) {
    if (pattern.test(error.message)) return new CairnPanic(message, { cause: error });
  }
  return new CairnPanic(error.message, { cause: error });
}

/** The Cairn functions on the stack, innermost first. */
function cairnFrames(error) {
  const stack = (error.cause ?? error).stack ?? "";
  return stack
    .split("\n")
    .filter((line) => line.includes("wasm://") || line.includes("wasm-function"))
    .map((line) => line.trim().replace(/^at /, "").replace(/ \(.*\)$/, ""))
    // Release builds have no function names; their frames say only `wasm://...`.
    .filter((name) => !name.startsWith("cairn.") && !name.startsWith("wasm://"))
    .reduce((out, name) => {
      // Deep recursion repeats one frame; show it once with a count.
      const last = out[out.length - 1];
      if (last && last.name === name) last.count++;
      else out.push({ name, count: 1 });
      return out;
    }, [])
    .map(({ name, count }) => (count > 1 ? `${name} (${count} times)` : name));
}

/**
 * Runs the program's top-level statements (or its `Main` function). Resolves to the exit
 * code: `Main`'s result if it returns an `int`, 101 after a panic, otherwise 0.
 */
export async function run() {
  const { exports, output } = await instantiate();
  if (typeof exports.main !== "function") {
    throw new Error("this module has no top-level statements or Main function to run");
  }
  try {
    const result = exports.main();
    output.flush();
    return typeof result === "number" ? result : 0;
  } catch (error) {
    output.flush();
    const panic = asPanic(error);
    if (!panic) throw error;
    let frames = cairnFrames(panic).map((name) => `    at ${name}`);
    if (frames.length === 0) frames = ["    (build without --release to see where)"];
    console.error(["panic: " + panic.message, ...frames].join("\n"));
    return 101;
  }
}

async function isMainModule() {
  if (!isNode || !process.argv[1]) return false;
  const { fileURLToPath } = await import("node:url");
  const { realpathSync } = await import("node:fs");
  try {
    return realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url));
  } catch {
    return false;
  }
}

if (await isMainModule()) {
  process.exitCode = await run();
}
