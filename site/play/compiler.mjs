// The Cairn compiler in the browser: loads compiler.wasm (crates/cairn-wasm) and gives its
// functions plain JavaScript shapes. Text crosses as UTF-8 written into the module's
// memory; replies are read from two slots, a report and (after a build) the program.

const utf8 = new TextEncoder();
const text = new TextDecoder();

/** The compiler stopped: a bug of its own, or no stack left. It has been restarted. */
export class CompilerCrash extends Error {
  // `said`: what the compiler's panic said, with its place, where it panicked.
  constructor(cause, said = "") {
    // Running out of stack is the one stop that's about the program: the browser gives
    // the compiler less room than `cairn` has on a computer.
    const deep = cause instanceof RangeError || /stack/i.test(String(cause?.message));
    super(
      deep
        ? "this program is nested too deeply for the compiler to read in a browser"
        : `the compiler stopped unexpectedly: this is a bug in Cairn, not in your program${said ? `\n${said}` : ""}`,
    );
    this.name = "CompilerCrash";
    this.cause = cause;
  }
}

async function fetchModule(url) {
  // In Node, the compiler beside this module is a file, which `fetch` doesn't read.
  if (String(url).startsWith("file:")) {
    const { readFile } = await import("node:fs/promises");
    return WebAssembly.compile(await readFile(new URL(url)));
  }
  const response = await fetch(url);
  if (!response.ok) throw new Error(`couldn't load the compiler (${response.status})`);
  // Compiled from bytes, not streamed: that works whatever type the server says it is.
  return WebAssembly.compile(await response.arrayBuffer());
}

/**
 * Loads the compiler. `source` is the URL of compiler.wasm, or its bytes.
 * Returns { version, loader, check, build, format }, the stable part (compiler.d.mts in the
 * npm package types it), and `request` and `test`, the `cairn` command's own, which may
 * change from one version to the next.
 */
export async function loadCompiler(source = new URL("./compiler.wasm", import.meta.url)) {
  // A module already compiled is taken as it is: an edge worker imports the compiler that
  // way, since it may not compile WebAssembly from bytes (decision 0090's spike).
  const module =
    source instanceof WebAssembly.Module
      ? source
      : source instanceof URL || typeof source === "string"
        ? await fetchModule(source)
        : await WebAssembly.compile(source);
  let x = (await WebAssembly.instantiate(module, {})).exports;

  const put = (s) => {
    const bytes = utf8.encode(s);
    const at = x.cairn_alloc(bytes.length);
    new Uint8Array(x.memory.buffer, at, bytes.length).set(bytes);
    return [at, bytes.length];
  };
  // Copied out: the slot is reused by the next request.
  const slot = (n) => new Uint8Array(x.memory.buffer, x.cairn_out_ptr(n), x.cairn_out_len(n)).slice();
  // Settled when there's an instance fit to use: after a trap, when its replacement is up.
  let fresh = Promise.resolve();
  const guarded = async (work) => {
    await fresh;
    try {
      return work();
    } catch (error) {
      // What the panic said, if it was one, read before the instance is let go.
      let said = "";
      try {
        if (x.cairn_panicked) {
          x.cairn_panicked();
          said = text.decode(slot(0));
        }
      } catch {}
      // A trap leaves the instance in an unknown state: nothing more runs on it. The
      // next request waits for a new one.
      fresh = WebAssembly.instantiate(module, {}).then((instance) => {
        x = instance.exports;
      });
      throw new CompilerCrash(error, said);
    }
  };
  const check = (source, name, build) =>
    guarded(() => {
      x.cairn_check(...put(name), ...put(source), build ? 1 : 0);
      const report = JSON.parse(text.decode(slot(0)));
      if (report.built) report.wasm = slot(1);
      return report;
    });

  x.cairn_version();
  const version = text.decode(slot(0));
  x.cairn_loader();
  const loader = text.decode(slot(0));
  return {
    version,
    /** The JavaScript a compiled program runs with (what `cairn build` writes as `.mjs`). */
    loader,
    /** What `cairn check` reports: { errors, warnings, text, diagnostics }. */
    check: (source, name = "main.crn") => check(source, name, false),
    /** The same, and if there are no errors, `wasm`: the compiled program. */
    build: (source, name = "main.crn") => check(source, name, true),
    /**
     * One request of the `cairn` command from npm (crates/cairn-wasm's `request`): what the
     * native command would print, and for a build the loader, its types and `wasm`.
     */
    request: (input) =>
      guarded(() => {
        x.cairn_request(...put(JSON.stringify(input)));
        const reply = JSON.parse(text.decode(slot(0)));
        if (reply.ok && reply.loader !== undefined) reply.wasm = slot(1);
        return reply;
      }),
    /**
     * `cairn test` from npm: the next module of tests to run under Node (`pending`, with its
     * `runner`, `loader` and `wasm`), given what the runs so far wrote; or the report.
     */
    test: (input) =>
      guarded(() => {
        x.cairn_test(...put(JSON.stringify(input)));
        const reply = JSON.parse(text.decode(slot(0)));
        if (reply.pending) reply.wasm = slot(1);
        return reply;
      }),
    /** `cairn fmt`: { ok, text }, the formatted source or why it was left alone. */
    format: (source, name = "main.crn") =>
      guarded(() => {
        x.cairn_format(...put(name), ...put(source));
        return JSON.parse(text.decode(slot(0)));
      }),
  };
}
