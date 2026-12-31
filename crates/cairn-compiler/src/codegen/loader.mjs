// Loader written by `cairn build`. Runs the Cairn program in the .wasm file next to it.
//
//   node program.mjs            run it (Node 22 or later)
//   deno run --allow-read program.mjs, or bun program.mjs
//   import { run } from "./program.mjs"   from your own JavaScript: Node, Deno, Bun, a
//                                         browser, or an edge worker (decision 0046)
//
// Output goes to standard output in Node, Deno and Bun, and to the console elsewhere. The
// same file runs on every host: it finds out where it is, and takes what it needs there.

const WASM_FILE = "__CAIRN_WASM__";

/** Where this loader is running: "deno", "bun", "node", or "web" (a browser or a worker). */
const HOST =
  typeof Deno !== "undefined" && typeof Deno.readFile === "function"
    ? "deno"
    : typeof Bun !== "undefined"
      ? "bun"
      : typeof process !== "undefined" && !!process.versions?.node
        ? "node"
        : "web";
// Node and Bun share Node's file and stream modules.
const isNode = HOST === "node" || HOST === "bun";

/** A Cairn panic: `panic(...)`, integer overflow, division by zero and other bugs. */
export class CairnPanic extends Error {
  constructor(message, options) {
    super(message, options);
    this.name = "CairnPanic";
    // The compiled module it came from, when that is known: its lines are read from it.
    if (options && Object.hasOwn(options, "module")) Object.defineProperty(this, "module", { value: options.module });
  }
}

/**
 * A `?` in the entry file's statements met an `Err` or a `None` (decision 0094): the
 * program ends, and says so as an error, not a panic. It is a panic underneath, so whatever
 * stops on a panic (a test, a task's owner, a request) stops on it the same way.
 */
export class CairnEnded extends CairnPanic {
  constructor(message, options) {
    super(message, options);
    this.name = "CairnEnded";
  }
}

/**
 * The program took a step with none left (decision 0093): it stops where it is, at the same
 * step on every run. A panic underneath, as `CairnEnded` is, so whatever stops on a panic
 * stops on it.
 */
export class CairnSteps extends CairnPanic {
  constructor(message, options) {
    super(message, options);
    this.name = "CairnSteps";
  }
}

/** A host that lacks something this program needs, said before any of the program runs. */
/**
 * A task was cancelled (decision 0047), and a call into the program awaited it. To
 * JavaScript a cancelled task is a promise rejected with this.
 */
export class CancelledError extends Error {
  constructor(message) {
    super(message);
    this.name = "CancelledError";
  }
}

export class CairnHostError extends Error {
  constructor(message, missing = []) {
    super(message);
    this.name = "CairnHostError";
    // The capabilities the program declares and the host didn't grant, if that is why.
    this.missing = missing;
  }
}

/**
 * Whether this host can pause WebAssembly while a promise settles (JavaScript Promise
 * Integration). A program that waits needs it (decision 0047); one that doesn't runs
 * without.
 */
export const canWait =
  typeof WebAssembly.Suspending === "function" && typeof WebAssembly.promising === "function";

/**
 * What the compiled module needs of its host, as the compiler wrote it in the module
 * (decision 0046): today only "jspi", for a program that waits.
 */
export function needs(module) {
  return sectionLines(module, "cairn.needs");
}

function sectionLines(module, name) {
  const [section] = WebAssembly.Module.customSections(module, name);
  return section ? new TextDecoder().decode(section).split("\n").filter(Boolean) : [];
}

/**
 * The capabilities the compiled module declares it uses (`uses Net`), as the compiler
 * wrote them in the module. Its host grants them, or the program isn't started
 * (decision 0063).
 */
export function declares(module) {
  return sectionLines(module, "cairn.uses");
}

/**
 * What each capability the program's project declared is a narrower one of, from the
 * module's `cairn.parents` (decision 0093): `Tracker.Search` to `Tool`.
 */
function parentsOf(module) {
  const parents = new Map();
  for (const line of sectionLines(module, "cairn.parents")) {
    const at = line.indexOf(" ");
    if (at > 0) parents.set(line.slice(0, at), line.slice(at + 1));
  }
  return parents;
}

/**
 * Whether a grant covers a capability: itself, or a narrower one (`Db` covers `Db.Read`),
 * or one the project declared under it (`Tool` covers `Tracker.Search`).
 */
function covers(granted, capability, parents) {
  // `Net(api.example.com)`, `Env(PORT)`, `Llm(fast)` and `Fs.Read(./data)` give their
  // capability, for what they name (decisions 0100, 0114 and 0132): which that is,
  // `cairn:http`, `cairn:env`, `cairn:llm` and `cairn:files` hold each call to.
  granted = granted.replace(/^(Net|Env|Llm|Fs[.\w]*)\(.*\)$/, "$1");
  // As the compiler covers: the dot rule (chapter 3).
  const under = (g, c) => g === c || c.startsWith(g + ".");
  if (under(granted, capability)) return true;
  const parent = parents?.get(capability);
  return parent !== undefined && under(granted, parent);
}

/** The language's own capabilities: `CAPABILITIES` in `check/ty.rs`, which a test holds this to. */
const CAPABILITIES = ["Net", "Serve", "Llm", "Agent", "Fs", "Fs.Read", "Fs.Write", "Env", "Clock", "Random", "Dom", "Spawn", "Ffi", "Db", "Db.Read", "EveryOwner", "Tool", "Reveal", "Stdin"];

/**
 * What is wrong with the grants somebody typed: a name that is no capability, the language's
 * or the program's, grants nothing (decision 0143). Undefined where each is one.
 */
function unplaced(typed, parents) {
  const theirs = [...parents.keys()];
  const wrong = typed.map((g) => g.split("(")[0]).find((g) => !CAPABILITIES.includes(g) && !theirs.some((c) => c === g || c.startsWith(`${g}.`)));
  return wrong === undefined ? undefined : `\`--grant\`: there is no capability \`${wrong}\` (the language's are ${CAPABILITIES.join(", ")}, and this program declares ${theirs.join(", ") || "none of its own"})`;
}

/** The capabilities the module declares that `granted` doesn't cover. */
// What the loader relies on, taken now, before any other code can replace it (decision
// 0068): a binding's checks must mean what they say whatever a module does afterwards.
const apply = Reflect.apply;
const construct = Reflect.construct;
// Promises as the loader found them. What a binding's JavaScript does to `Promise` later, a
// replaced `then` or a species of its own, must not decide what a task is woken with: a
// promise is listened to through this `then`, and every promise that carries a value to the
// program is made here, with `new`, never derived by `then` or `race` (which ask the
// promise's constructor for its species).
const CorePromise = Promise;
const coreThen = Promise.prototype.then;
const chain = (p, ok, err) =>
  new CorePromise((resolve, reject) => {
    apply(coreThen, p, [
      (v) => {
        try {
          resolve(ok(v));
        } catch (e) {
          reject(e);
        }
      },
      (e) => {
        try {
          resolve(err(e));
        } catch (e2) {
          reject(e2);
        }
      },
    ]);
  });
// Whichever of two of the loader's own promises settles first.
const first = (a, b) =>
  new CorePromise((resolve, reject) => {
    apply(coreThen, a, [resolve, reject]);
    apply(coreThen, b, [resolve, reject]);
  });
const hasOwn = Object.hasOwn;
const fround = Math.fround;
const isInteger = Number.isInteger;
// Writes `v` as the own property `k` of `o`, an object or an array just made that nothing
// else holds, so that no setter on a prototype sees the value or swallows it (decision
// 0068). By assignment, the engine's fast path, when nothing on `o`'s chain has `k`, which
// is then sure to make an own property; by definition otherwise (`__proto__`, or anything
// someone put on a prototype). `Object.prototype` can't be given a prototype of its own, so
// it ends every chain it is on: an object's chain is it alone, and an array's is checked to
// be `Array.prototype` and then it. Defining every field cost a call carrying a record of
// three fields 2.5 µs (milestone 7's crossing benchmark).
const ObjectProto = Object.prototype;
const ArrayProto = Array.prototype;
const protoOf = Object.getPrototypeOf;
const defineOwn = Object.defineProperty;
function putOwn(o, k, v) {
  const p = protoOf(o);
  if (!hasOwn(ObjectProto, k) && (p === ObjectProto || (p === ArrayProto && protoOf(ArrayProto) === ObjectProto && !hasOwn(ArrayProto, k)))) o[k] = v;
  else defineOwn(o, k, { value: v, writable: true, enumerable: true, configurable: true });
}
const asIntN = BigInt.asIntN;

// Where `bindExterns` keeps how to make the program's checked functions, once the instance
// exists (decisions 0049 and 0086). Out of the bindings region: `instantiate` asks for it
// whether or not the module has any.
const OFFERED = Symbol("offered");

// A setting from the host's environment, or undefined where it has none or keeps it from
// the program (Deno without `--allow-env`, a browser).
function hostEnv(name) {
  try {
    if (isNode) return process.env[name];
    if (HOST === "deno") return Deno.env.get(name);
  } catch {
    // Deno without `--allow-env`: as if unset.
  }
  return undefined;
}

// The module's task globals (`tasks.rs`): the task, its innermost owner, whether it is
// unwinding, and how many tasks it has started since it last paused.
const TASK_GLOBALS = ["cairn.task", "cairn.task.owner", "cairn.task.unwinding", "cairn.task.started"];

// The context of what is running (decision 0087). Each task has one: its root's trace and
// crash trail, which every task of a request shares, and the `Log.With` attributes it has
// now, which are its own. `calling` is the context of the code that called a binding, for
// as long as its JavaScript runs before it first waits, so that the loader's own modules (a
// request going out, a server's next request) know whose it is.
let calling = null;
// The crash trail's length: `[log] crumbs`, from the module's `cairn.logs` section.
const TRAIL = { length: 50 };
const getRandom = globalThis.crypto?.getRandomValues?.bind(globalThis.crypto);
const randomHex = (bytes) => {
  const b = new Uint8Array(bytes);
  getRandom?.(b);
  let s = "";
  for (const x of b) s += x.toString(16).padStart(2, "0");
  return s;
};
// A root: a request, a test, the entry file's statements, a call the host makes into the
// program. Its trace is W3C Trace Context's, in lowercase hex, or null until it has one.
const rootOf = (trace = null, parent = null, sampled = true) => ({ __proto__: null, trace, span: trace === null ? null : randomHex(8), parent, sampled, crumbs: [], calls: 0 });
// A copy of a list the loader keeps, made by index: a replaced `Array.prototype.slice`
// never sees what is in it.
const copyList = (list) => {
  const out = [];
  for (let i = 0; i < list.length; i++) putOwn(out, i, list[i]);
  return out;
};
// A crumb: names and numbers only, never a value (decision 0075).
const crumb = (root, c) => {
  if (TRAIL.length <= 0) return null;
  const crumbs = root.crumbs;
  // Its own item, defined where a setter on `Array.prototype` would otherwise take it.
  putOwn(crumbs, crumbs.length, c);
  if (c.level === undefined) root.calls++;
  if (crumbs.length > TRAIL.length) {
    // The calls a program made don't push out what it said: once the trail is full, they have
    // half of it at most, and the oldest of them goes.
    let i = 0;
    if (root.calls * 2 > TRAIL.length) while (crumbs[i].level !== undefined) i++;
    if (crumbs[i].level === undefined) root.calls--;
    crumbs.splice(i, 1);
  }
  return c;
};

// @region calls: left out of a module that makes none (`loader_js_for`).
// The calls a program has made out of itself that aren't over (decision 0133): a model's, a
// tool's, the database's, an address's, a file's. Each with the instance it is of.
const CALLS = new Map();
let callCount = 0;
// Begins one, and gives what is told how it ended, which counts once. `what` is its kind, its
// name and what is known of it by the time it ends: names, numbers and nothing that anybody
// wrote. Its line goes onto the crash trail (decision 0075) and to the run's trace, there with
// its number and with `by`, the number of the call it was made for.
const callBegan = (trace, of, ctx, what, by = ctx.by) => {
  const n = ++callCount;
  const at = new Date().toISOString();
  const began = performance.now();
  const over = (how) => {
    if (!CALLS.delete(over)) return;
    const { ended = how, ...line } = { ...what, ms: Math.round(performance.now() - began) };
    // A request out has said `status` or `failed` in the trail since before there was a trace.
    crumb(ctx.root, { ...line, ...(what.http === undefined ? { ended } : ended === "ok" ? {} : { failed: ended }) });
    const { trace: id } = ctx.root;
    // What a host does with a line doesn't change how the call ended, nor how the program
    // does: a function of its that sends it somewhere may fail later.
    try {
      trace?.({ n, ...(by && { by }), at, ...(id && { trace_id: id }), ...line, ended })?.then?.(undefined, () => {});
    } catch {}
  };
  over.n = n;
  CALLS.set(over, of);
  return over;
};
// How the loader's own modules begin one, for the code that is running now, and `call`, which
// runs one. A `job` writes what it learns into `what`.
const callHooks = (trace, of, context) => {
  const began = (what, by) => callBegan(trace, of, context(), what, by);
  const call = async (what, signal, job, by) => {
    const over = began(what, by);
    try {
      const got = await job(over.n);
      over("ok");
      return got;
    } catch (e) {
      over(signal?.aborted ? "stopped" : e instanceof Error ? e.name : "Error");
      throw e;
    }
  };
  return { began, call };
};
// Ends those of an instance that is over itself, or all.
const callsLeft = (whose) => {
  for (const [over, of] of CALLS) if (!whose || of === whose) over("stopped");
};
// The run of a tool, which what it does is done for, until `toolOver`.
const toolBegan = (hooks, what, by) => {
  const ctx = hooks.context();
  const over = hooks.began(what, by);
  ctx.tool = { over, by: ctx.by, above: ctx.tool };
  ctx.by = over.n;
};
// Those a task leaves behind that was stopped in the middle of one. What else it asked for
// ends by itself, and says how: what was being saved may have been. `left` is what else goes
// with the task, however it ended: the place its answer was put in, part by part.
const toolsLeft = (ctx) => {
  for (let t = ctx.tool; t; t = t.above) t.over("stopped");
  ctx.left?.();
};
const toolOver = (hooks, ended) => {
  const ctx = hooks.context();
  const { over, by, above } = ctx.tool;
  ctx.tool = above;
  ctx.by = by;
  over(ended);
};
// @end calls

// @region bindings: left out of a module with no `extern` and no log (`loader_js_for`).
// What a value from JavaScript must be to cross into each Cairn type, checked as it is,
// never converted (decision 0068): `"5"` is not an `int`, and `2 ** 32` doesn't wrap.
const FITS = {
  __proto__: null,
  int: (v) => typeof v === "number" && isInteger(v) && v >= -2147483648 && v <= 2147483647,
  byte: (v) => typeof v === "number" && isInteger(v) && v >= 0 && v <= 255,
  long: (v) => typeof v === "bigint" && asIntN(64, v) === v,
  float: (v) => typeof v === "number",
  double: (v) => typeof v === "number",
  bool: (v) => typeof v === "boolean",
  string: (v) => typeof v === "string",
  void: () => true,
};

// A value as a message says it, without running any of its code.
function shapeOf(v) {
  if (v === null) return "`null`";
  if (typeof v === "number" || typeof v === "boolean") return `\`${v}\``;
  if (typeof v === "bigint") return `\`${v}n\``;
  if (typeof v === "string") return "a string";
  if (v === undefined) return "nothing";
  if (Array.isArray(v)) return "an array";
  if (isPromise(v)) return "a promise";
  return typeof v === "object" ? "an object" : `a ${typeof v}`;
}

// Whether a value is a promise: the engine's word, since the `then` every promise is born
// with takes nothing else. One that is refused is listened to from here on: if it failed
// later, with nobody listening, that would end the process (decision 0141).
function isPromise(v) {
  try {
    if (typeof v !== "object" || (!(v instanceof JsPromise) && typeof v?.then !== "function")) return false;
    apply(promiseThen, v, [undefined, () => {}]);
    return true;
  } catch {
    return false;
  }
}

// What a thrown value says, read once.
function thrown(e) {
  if (e instanceof Error) {
    const m = e.message;
    return typeof m === "string" ? m : "an error";
  }
  return typeof e === "string" ? e : shapeOf(e);
}

/**
 * The imports for a module's `extern`s (decision 0069): one namespace for each module its
 * bindings name, filled only with what the host handed over, `modules` (a `Map`, or an
 * object whose own properties count). A module or an export the host didn't hand over
 * stops the program before any of it runs. An `async extern`'s import is told which task
 * waits, and `hooks.wait(task, promise, abort, zero)` pauses that task until the promise
 * settles, or the task is cancelled, when `abort` is called and `zero` given in place of an
 * answer nothing reads; `hooks.suspending(f)` makes an import that may wait (decision
 * 0078). `hooks.panic(message)` throws a panic;
 * `hooks.enter` and `hooks.leave` mark a call into JavaScript; `hooks.bytesOut(bytes)` and
 * `hooks.bytesIn(array, length)` copy a `Bytes` out of the module's memory and into a new
 * one (decision 0071).
 */
export function bindExterns(module, modules, hooks) {
  const lines = sectionLines(module, "cairn.externs");
  // The program's `public` functions the host is offered checked, and the types they name.
  const offeredLines = sectionLines(module, "cairn.exports");
  const out = { __proto__: null };
  if (lines.length === 0 && offeredLines.length === 0) return out;
  const parsed = lines.map((l) => JSON.parse(l));
  const offered = offeredLines.map((l) => JSON.parse(l));
  const types = { __proto__: null, ...(parsed.at(-1)?.types ?? {}), ...(offered.at(-1)?.types ?? {}) };
  // What the shapes need: the types, and the instance's hooks for copying `Bytes`.
  const cx = { __proto__: null, types, bytesOut: hooks.bytesOut, bytesIn: hooks.bytesIn, hosts: { __proto__: null }, handles: new WeakMap() };
  const handed = (name) => {
    if (modules instanceof Map) return modules.has(name) ? modules.get(name) : undefined;
    if (modules !== null && typeof modules === "object" && hasOwn(modules, name)) return modules[name];
    return undefined;
  };
  const missing = [];
  // Each of the loader's own modules, made once for the program.
  const made = { __proto__: null };
  // @region bind-lent: only a module that lends JavaScript a function has it
  // A function handed over for the length of one call (decision 0085). What JavaScript
  // passes it is checked as any value coming in, before any of it runs; what it gives is
  // copied out; once the call is over it throws. A panic in it is the program's: kept in
  // `cx.broken`, it is thrown again by every binding it passes through, whatever their
  // JavaScript did with it, and a later call of a handed function throws it too.
  const lend = (d, value, shown, lease) => {
    const into = hooks.lent(d.fn);
    // Whose function it is: the task that lent it. JavaScript may call it after the
    // binding's own first run, while its promise is pending, and by then the module's
    // task globals are whichever task ran last: another request's, in a server. So the
    // lender's are put back for the length of each such call (milestone 7's review: a
    // callback logged with another request's trace and `Log.With` values).
    const lender = hooks.taskState?.();
    return function () {
      if (cx.broken !== undefined) throw cx.broken;
      // A program that has panicked takes no call, a lent function's included.
      if (hooks.over()) throw new CairnHostError("this instance of the program has panicked; make a new one");
      if (!lease.live) throw new TypeError(`the function handed to \`${shown}\` was called after that call was over`);
      // Its own items, written where they stand: nothing on `Array.prototype` sees a
      // checked argument or stands in for one.
      const args = blank(d.params.length + 1);
      args[0] = value;
      for (let i = 0; i < d.params.length; i++) {
        let plain;
        try {
          plain = fromShape(d.params[i], arguments[i], cx, "", 0);
        } catch (e) {
          if (!(e instanceof WrongShape)) throw e;
          const at = e.path ? ` at \`${e.path}\`` : "";
          throw new TypeError(`the function handed to \`${shown}\` was given ${e.what}${at} as argument ${i + 1}, where its type says \`${e.wanted}\``);
        }
        args[i + 1] = d.params[i] === "bool" ? (plain ? 1 : 0) : plain;
      }
      let out;
      const outside = !lease.inside && lender !== undefined;
      const theirs = outside ? hooks.taskState() : undefined;
      if (outside) hooks.taskIs(lender);
      try {
        out = apply(into, undefined, args);
      } catch (e) {
        if (cx.broken === undefined) cx.broken = e;
        // Called from a binding's promise rather than inside its call, nothing of the
        // program is below to carry the panic: the instance is ended here.
        if (!lease.inside) hooks.broke(e);
        throw e;
      } finally {
        if (outside) hooks.taskIs(theirs);
      }
      return toShape(d.ret, out, cx, true);
    };
  };
  // @end bind-lent
  const lending = (d) => d !== null && typeof d === "object" && hasOwn(d, "fn");
  // A global of the host, reached through its own properties: `Math.hypot` from `Math`.
  const global = (js) => {
    let at = globalThis;
    let self;
    for (const part of js.split(".")) {
      const holds = at !== null && (typeof at === "object" || typeof at === "function") && hasOwn(at, part);
      self = at;
      at = holds ? at[part] : undefined;
    }
    return [at, self];
  };
  // The constructor each `extern class` names, an export of a module handed over or a
  // global: what a value coming in is checked to be an instance of, and what `new` and a
  // static member call (decision 0085).
  for (const [key, t] of Object.entries(types)) {
    if (!hasOwn(t, "js")) continue;
    const ctor = t.module === "" ? global(t.js)[0] : (() => {
      const m = handed(t.module);
      return m !== null && (typeof m === "object" || typeof m === "function") && hasOwn(m, t.js) ? m[t.js] : undefined;
    })();
    if (typeof ctor !== "function") {
      missing.push(t.module === "" ? `\`${t.js}\`, a global this host doesn't have` : `\`${t.js}\` from the module \`${t.module}\``);
      continue;
    }
    cx.hosts[key] = ctor;
  }
  // @region bind-streams: only a module with a stream from JavaScript has it
  // A stream from the host (decision 0085): what its iterator is asked, and how it is told
  // it's done. `return()` is the iterator's, and what it gives is waited for by nobody.
  // What the loader itself finds wrong with what a stream's JavaScript gave, said as it is
  // rather than as something the JavaScript threw.
  const ours = new WeakSet();
  const wrong = (message) => {
    const e = new TypeError(message);
    ours.add(e);
    return e;
  };
  // The streams still open, each told it's done when the program ends, however it ends: a
  // page's listeners come off with the program that asked for them.
  const streams = new Set();
  hooks.atEnd(() => {
    for (const h of [...streams]) closeIt(h);
  });
  const closeIt = (h) => {
    if (h.closed) return;
    h.closed = h.over = true;
    streams.delete(h);
    h.ctl?.abort();
    const it = h.it;
    if (it === null || (typeof it !== "object" && typeof it !== "function")) return;
    try {
      const r = it.return;
      if (typeof r !== "function") return;
      const given = apply(r, it, []);
      new JsPromise((resolve) => {
        try {
          apply(promiseThen, given, [resolve, resolve]);
        } catch {
          resolve();
        }
      });
    } catch {
      // What the iterator does as it's told doesn't reach the program.
    }
  };
  // @end bind-streams
  for (const x of parsed.slice(0, -1)) {
    const { name, module: from, js, params, ret } = x;
    const shown = name.split(".").pop().split("#")[0];
    // @region bind-next: and its `next`
    // A stream's `next`: the task waits until the iterator gives an item (1), finishes or
    // has failed (0), or the task is cancelled, which tells the iterator it's done. What
    // goes wrong is a panic, or for items of `Result<T, JsError>` the stream's last item.
    if (x.stream === "next") {
      out[`js:${from}`] ??= { __proto__: null };
      out[`js:${from}`][name] = hooks.suspending((me, h) => {
        // However it fails, the iterator is told it's done: it gives nothing more.
        const failed = (e) => {
          closeIt(h);
          if (h.results) {
            h.err = e;
            return 1;
          }
          hooks.panic(ours.has(e) ? e.message : `\`${shown}\`'s JavaScript threw: ${thrown(e)}`);
        };
        // What its function threw when it was called, for a stream of results: its one item.
        if (h.err !== undefined) return hooks.wait(me, new CorePromise((resolve) => resolve(1)), () => closeIt(h), 0);
        let given;
        let threw = false;
        if (h.over) {
          given = 0;
        } else {
          hooks.enter();
          try {
            if (h.it === null) {
              const v = h.iterable;
              const holds = v !== null && (typeof v === "object" || typeof v === "function");
              const get = holds ? (v[Symbol.asyncIterator] ?? v[Symbol.iterator]) : undefined;
              if (typeof get !== "function") {
                throw wrong(`\`${shown}\` gave ${shapeOf(v)} from JavaScript, where its type says an async iterable`);
              }
              h.it = apply(get, v, []);
              if (h.it === null || (typeof h.it !== "object" && typeof h.it !== "function")) {
                throw wrong(`\`${shown}\`'s iterable gave ${shapeOf(h.it)} for its iterator`);
              }
              h.next = h.it.next;
            }
            given = apply(h.next, h.it, []);
          } catch (e) {
            given = e;
            threw = true;
          } finally {
            hooks.leave();
          }
        }
        const promise = new JsPromise((resolve, reject) => {
          if (threw) return reject(given);
          try {
            apply(promiseThen, given, [resolve, reject]);
          } catch {
            resolve(given);
          }
        });
        const settled = chain(
          promise,
          (r) => {
            if (r === 0 || h.over) return 0;
            if (r === null || typeof r !== "object") {
              return failed(wrong(`\`${shown}\`'s iterator gave ${shapeOf(r)} where it gives \`{ value, done }\``));
            }
            if (r.done) {
              h.over = true;
              streams.delete(h);
              return 0;
            }
            h.item = r.value;
            return 1;
          },
          failed,
        );
        return hooks.wait(me, settled, () => closeIt(h), 0);
      });
      continue;
    }
    // A stream's `take` and `close` are the loader's own; `take`'s item is checked below
    // as any result is.
    if (x.stream === "take" || x.stream === "close") {
      x.own =
        x.stream === "close"
          ? (h) => closeIt(h)
          : (h) => {
              if (h.err !== undefined) {
                const e = h.err;
                h.err = undefined;
                throw e;
              }
              const v = h.item;
              h.item = undefined;
              return v;
            };
    }
    // @end bind-next
    // Where the function is: an export of a module handed over, or a global of the host
    // reached through its own properties, `Math.hypot` from `Math`.
    let fn, self;
    // What reaches the host's own globals is `Ffi`'s, and only a program granted `Ffi` is
    // given it: the host's word, not only the module's own list, which a module the compiler
    // didn't make can leave `Ffi` out of (the security audit of Phase 4, 4-6). Not granted,
    // the binding is there and stops whatever calls it.
    const ungrantedFfi = () => {
      fn = () => hooks.panic(`\`${shown}\` reaches the host's globals, which needs \`Ffi\`, and this program's host doesn't grant it`);
      self = undefined;
    };
    if (hasOwn(x, "own")) {
      fn = x.own;
      self = undefined;
    } else if (hasOwn(x, "member") && x.member !== "as" && cx.types[name.slice(0, name.lastIndexOf("."))]?.module === "" && !hooks.granted("Ffi")) {
      // A member of an `extern class` whose constructor is a global: calling it reaches the
      // host as a global function does.
      ungrantedFfi();
    } else if (hasOwn(x, "member")) {
      // A member of an `extern class` (decision 0085): on the object it is given first, or
      // on the constructor its class names.
      const ctor = x.class === "" ? undefined : cx.hosts[name.slice(0, name.lastIndexOf("."))];
      const kind = x.member;
      if ((kind === "new" || kind === "static") && typeof ctor !== "function") continue;
      fn =
        // `value.As<T>()`: the value handed back, to be checked as a result is.
        kind === "as"
          ? (v) => v
          : kind === "get"
          ? (object) => object[js]
          : kind === "set"
            ? (object, value) => {
                object[js] = value;
              }
            : kind === "new"
              ? (...args) => construct(ctor, args)
              : kind === "static"
                ? (...args) => {
                    const f = ctor[js];
                    if (typeof f !== "function") throw new TypeError(`\`${x.class}.${js}\` isn't a function`);
                    return apply(f, ctor, args);
                  }
                : (object, ...args) => {
                    const f = object[js];
                    if (typeof f !== "function") throw new TypeError(`the object has no method \`${js}\``);
                    return apply(f, object, args);
                  };
      self = undefined;
    } else if (from === "" && !hooks.granted("Ffi")) {
      ungrantedFfi();
    } else if (from === "") {
      [fn, self] = global(js);
      if (typeof fn !== "function") {
        missing.push(`\`${js}\`, a global this host doesn't have`);
        continue;
      }
    } else {
      // One of the loader's own, for a program granted what it needs; else the host's.
      const mine = from.startsWith("cairn:") ? OWN_MODULES[from] : undefined;
      if (from.startsWith("cairn:") && (mine === undefined || mine === null)) {
        missing.push(`\`${from}\`, which this loader doesn't have`);
        continue;
      }
      // Not granted: the code that reaches it declares the capability, and a program that
      // declares one it isn't granted never starts. Code that only sits beside it (a test
      // of the same file) runs, and the function itself stops whatever does call it.
      if (mine && mine.needs !== null && !hooks.granted(mine.needs)) {
        out[`js:${from}`] ??= { __proto__: null };
        out[`js:${from}`][name] = () =>
          hooks.panic(`\`${shown}\` needs \`${mine.needs}\`, which this program's host doesn't grant`);
        continue;
      }
      let m;
      if (!mine) {
        m = handed(from);
      } else if (hasOwn(made, from)) {
        m = made[from];
      } else {
        try {
          m = made[from] = typeof mine.exports === "function" ? mine.exports(hooks) : mine.exports;
        } catch (e) {
          // A host that lacks what the module needs (a page, for `cairn:dom`): refused now,
          // or with `late`, where the module is called.
          if (!(e instanceof CairnHostError) || !hooks.late) throw e;
          m = made[from] = e;
        }
      }
      if (m instanceof CairnHostError) {
        const why = m.message;
        out[`js:${from}`] ??= { __proto__: null };
        out[`js:${from}`][name] = () => hooks.panic(why);
        continue;
      }
      // @region limits-bind: left out where no package is held to a name (`loader_js_for`).
      // A package's own way in, which goes no further than its line (decision 0146).
      if (x.limit !== undefined) m = made[`${from}#${x.limit}`] ??= HOLDS[from](m, limitOf(module, x.limit), hooks);
      // @end limits-bind
      if (m === undefined || m === null || (typeof m !== "object" && typeof m !== "function")) {
        missing.push(`the module \`${from}\``);
        continue;
      }
      fn = hasOwn(m, js) ? m[js] : undefined;
      self = undefined;
      if (typeof fn !== "function") {
        missing.push(`\`${js}\` from the module \`${from}\``);
        continue;
      }
    }
    const jsResult = ret !== null && typeof ret === "object" && hasOwn(ret, "jsres");
    const want = jsResult ? ret.jsres : ret;
    const lends = params.some(lending);
    // A promise is what an `async extern` waits for, and an `extern` is given none, whatever
    // its result's type: `void` and `JsValue` took one, and its failure was nobody's
    // (decision 0141). An `extern class` settles it for itself, in `fromShape`: a program
    // that wants the promise names its class.
    const plain = x.stream === undefined && x.member !== "as";
    const held = typeof want === "object" && hasOwn(want, "opt") ? want.opt : want;
    out[`js:${from}`] ??= { __proto__: null };
    // What JavaScript gave, in the plain form, or why it isn't what the type says.
    const taken = (v) => {
      let got;
      try {
        if (plain && !(typeof held === "object" && hasOwn(held, "host")) && isPromise(v)) throw new WrongShape("", "a promise", said(want, types));
        got = fromShape(want, v, cx, "", 0);
      } catch (e) {
        if (!(e instanceof WrongShape)) throw e;
        const at = e.path ? ` at \`${e.path}\`` : "";
        const why =
          x.member === "as"
            ? `\`${shown}()\` found ${e.what}${at}, where its type says \`${e.wanted}\``
            : `\`${shown}\` gave ${e.what}${at} from JavaScript, where its type says \`${e.wanted}\`${plain && !at && e.what === "a promise" ? ": write `async extern`, which waits for it" : ""}`;
        if (jsResult) return [1, ["TypeError", why]];
        hooks.panic(why);
      }
      if (jsResult) return [0, got];
      if (want === "bool") return got ? 1 : 0;
      return got;
    };
    if (hasOwn(x, "async") && x.async === true) {
      // An `async extern`: the function's promise is waited for by the task that called
      // it. With `signal`, the function is handed a signal that the task was cancelled.
      const zero = want === "long" ? 0n : 0;
      out[`js:${from}`][name] = hooks.suspending((me, ...args) => {
        const lease = { live: true, inside: true };
        for (let i = 0; i < params.length; i++) {
          args[i] = lends && lending(params[i]) ? lend(params[i], args[i], shown, lease) : toShape(params[i], args[i], cx, true);
        }
        const controller = hasOwn(x, "signal") && x.signal === true ? new AbortController() : null;
        if (controller) defineProperty(args, params.length, { value: controller.signal, writable: true, enumerable: true, configurable: true });
        let given;
        let threw = false;
        hooks.enter();
        // Whose call it is, for the loader's own modules (decision 0087).
        const outer = calling;
        calling = hooks.context?.() ?? null;
        try {
          given = apply(fn, self, args);
        } catch (e) {
          given = e;
          threw = true;
        } finally {
          calling = outer;
          hooks.leave();
          lease.inside = false;
        }
        if (cx.broken !== undefined) throw cx.broken;
        // A promise of the loader's own making, waited for through the `then` every
        // promise is born with. `Promise.resolve` hands a promise back as it is, and
        // `promise.then(...)` then called whatever `then` the binding had put on it: what
        // that returned reached the program with none of `taken`'s checks, a string where
        // its type said `int`. A real promise is listened to through that same first
        // `then`, whatever it carries now; anything else is settled as `await` would.
        const promise = new JsPromise((resolve, reject) => {
          if (threw) return reject(given);
          try {
            apply(promiseThen, given, [resolve, reject]);
          } catch {
            resolve(given);
          }
        });
        const settled = chain(
          promise,
          (v) => {
            lease.live = false;
            if (cx.broken !== undefined) throw cx.broken;
            return taken(v);
          },
          (e) => {
            lease.live = false;
            if (cx.broken !== undefined) throw cx.broken;
            if (jsResult) return [1, errorOf(e)];
            hooks.panic(`\`${shown}\`'s JavaScript threw: ${thrown(e)}`);
          },
        );
        return hooks.wait(
          me,
          settled,
          () => {
            lease.live = false;
            controller?.abort();
          },
          zero,
        );
      });
      continue;
    }
    // A stream's `open` keeps what the function gave, with what its `next` needs.
    const opens = x.stream === "open";
    const results = opens && parsed.some((l) => l.name === `${name}#take` && l.ret !== null && typeof l.ret === "object" && hasOwn(l.ret, "jsres"));
    out[`js:${from}`][name] = (...args) => {
      const lease = lends ? { live: true, inside: true } : null;
      for (let i = 0; i < params.length; i++) {
        args[i] = lease && lending(params[i]) ? lend(params[i], args[i], shown, lease) : toShape(params[i], args[i], cx, true);
      }
      const ctl = opens && x.signal === true ? new AbortController() : null;
      if (ctl) defineProperty(args, params.length, { value: ctl.signal, writable: true, enumerable: true, configurable: true });
      let v;
      hooks.enter();
      try {
        v = apply(fn, self, args);
      } catch (e) {
        if (cx.broken !== undefined) throw cx.broken;
        if (jsResult) return [1, errorOf(e)];
        // A stream of results whose function throws as it is called: that is its one item.
        if (opens && results) {
          return { __proto__: null, iterable: undefined, it: null, next: null, item: undefined, err: e, over: true, closed: true, ctl: null, results };
        }
        hooks.panic(`\`${shown}\`'s JavaScript threw: ${thrown(e)}`);
      } finally {
        hooks.leave();
        if (lease) lease.live = lease.inside = false;
      }
      if (cx.broken !== undefined) throw cx.broken;
      if (opens) {
        const h = { __proto__: null, iterable: v, it: null, next: null, item: undefined, err: undefined, over: false, closed: false, ctl, results };
        streams.add(h);
        return h;
      }
      // An item of the wrong shape is a stream's last, and its iterator is told so, whether
      // that is an `Err` or a panic.
      if (x.stream !== "take") return taken(v);
      let r;
      try {
        r = taken(v);
      } catch (e) {
        closeIt(args[0]);
        throw e;
      }
      if (jsResult && r[0] === 1) closeIt(args[0]);
      return r;
    };
  }
  if (missing.length > 0) {
    const list = missing.length === 1 ? missing[0] : missing.slice(0, -1).join(", ") + " and " + missing.at(-1);
    throw new CairnHostError(`this program binds ${list}, which its host didn't hand it`);
  }
  // @region bind-offers: only a module that offers JavaScript a function has it
  // How to make the program's checked functions, once the instance can be entered. Not
  // enumerable, so it isn't spread into the import object.
  defineProperty(out, OFFERED, { value: (run) => offeredFunctions(offered.slice(0, -1), cx, run) });
  // @end bind-offers
  return out;
}

// @region bind-offered: and what makes them
// The program's `public` functions as the host calls them (decisions 0049 and 0086). Each
// argument is checked against its type as it is copied in, before any Cairn code runs, and
// a wrong one throws a `TypeError` naming its path (`order.Items[2].Price`); the result is
// copied out to plain objects, `Bytes` included. A function below the root namespace is on
// an object named for its namespace, `Orders.Find`. An `async` one gives a promise.
function offeredFunctions(lines, cx, run) {
  const out = { __proto__: null };
  for (const x of lines) {
    const { name, export: exported, params, names, ret } = x;
    const waits = x.async === true;
    const shown = name.split(".").pop();
    const f = function () {
      if (arguments.length > params.length) {
        throw new TypeError(`\`${shown}\` takes ${params.length} argument${params.length === 1 ? "" : "s"}, and was given ${arguments.length}`);
      }
      // The values it needs are given by the program's own statements, and a number not set
      // yet would be read as 0 (decision 0119).
      if (x.reads !== undefined && !run.set(x.reads[1])) {
        throw new CairnHostError(`\`${shown}\` reads \`${x.reads[0]}\`, which has no value yet: the program's own statements give it one, and they haven't. Run them first, once: \`await call("main")\`, where \`instantiate()\` gave you \`call\``);
      }
      const args = blank(params.length);
      for (let i = 0; i < params.length; i++) {
        let plain;
        try {
          plain = fromShape(params[i], arguments[i], cx, names[i], 0);
        } catch (e) {
          if (!(e instanceof WrongShape)) throw e;
          throw new TypeError(`\`${shown}\` was given ${e.what} at \`${e.path || names[i]}\`, where its type says \`${e.wanted}\``);
        }
        args[i] = params[i] === "bool" ? (plain ? 1 : 0) : plain;
      }
      const shape = (v) => toShape(ret, v, cx, true);
      if (!waits) return shape(run.enter(exported, args));
      return chain(run.call(exported, args), shape, (e) => {
        throw e;
      });
    };
    defineProperty(f, "name", { value: shown });
    // `Orders.Find`: an object for each namespace on the way.
    const parts = name.split(".");
    const put = (o, k, v) => defineProperty(o, k, { value: v, enumerable: true });
    let at = out;
    for (const part of parts.slice(0, -1)) {
      if (!hasOwn(at, part)) put(at, part, { __proto__: null });
      at = at[part];
    }
    put(at, parts.at(-1), f);
  }
  return out;
}

// @end bind-offered

// `JsError(Name, Message)` in the plain form, from what JavaScript threw.
function errorOf(e) {
  if (e instanceof Error) {
    const n = e.name;
    return [typeof n === "string" ? n : "Error", thrown(e)];
  }
  return ["Error", thrown(e)];
}

/** A value from JavaScript that isn't what its type says: where, and what it was. */
class WrongShape extends Error {
  constructor(path, what, wanted) {
    super(what);
    this.path = path;
    this.what = what;
    this.wanted = wanted;
  }
}

// How deep a value from JavaScript may go, and how many items a list may hold, before it
// is refused rather than read (decision 0068): no input stops the program by its size.
const MAX_DEPTH = 64;
const MAX_ITEMS = 1_000_000;
// `Bytes` from JavaScript: as much as the module's buffers may hold.
const MAX_BYTES = 256 * 1024 * 1024;
const isArray = Array.isArray;
const defineProperty = Object.defineProperty;
// A promise's own `then`, taken before anything can replace it: a promise a binding gives
// is waited for through this, never through a `then` the binding put on it.
const JsPromise = Promise;
const promiseThen = Promise.prototype.then;
const JsArray = Array;
const arrayFrom = Array.from;

// `Map`, `Set` and `Uint8Array` as the loader found them (decision 0071). Whether a value
// is one is asked of the engine (a getter that throws on anything else), never of the
// value, and its contents are read through these, so neither an own property nor a
// replaced prototype method changes what Cairn gets.
const getter = (proto, name) => Object.getOwnPropertyDescriptor(proto, name).get;
const JsMap = Map;
const JsSet = Set;
const mapSize = getter(Map.prototype, "size");
const setSize = getter(Set.prototype, "size");
const mapEntries = Map.prototype.entries;
const setValues = Set.prototype.values;
const mapSet = Map.prototype.set;
const setAdd = Set.prototype.add;
const setHas = Set.prototype.has;
const mapIterNext = Object.getPrototypeOf(new Map().entries()).next;
const setIterNext = Object.getPrototypeOf(new Set().values()).next;
const TypedArrayProto = Object.getPrototypeOf(Uint8Array.prototype);
const typedTag = getter(TypedArrayProto, Symbol.toStringTag);
// `instanceof` as the language has it, taken before anything can replace it: a class's own
// `Symbol.hasInstance` can't say yes for it (decision 0085).
const ordinaryHasInstance = Function.prototype[Symbol.hasInstance];
const typedLength = getter(TypedArrayProto, "length");
const typedSet = TypedArrayProto.set;
const JsUint8Array = Uint8Array;
const stringify = JSON.stringify;

// How many entries a `Map` (or `Set`, with `size`) holds, or -1 if `v` isn't one.
function sizeOf(size, v) {
  try {
    return apply(size, v, []);
  } catch {
    return -1;
  }
}

// What a checked key is, as text, so two keys equal in Cairn are equal here: a map
// whose keys JavaScript can't compare comes as pairs, and a key given twice is refused.
function keyText(p) {
  if (isArray(p)) {
    let out = "[";
    for (let i = 0; i < p.length; i++) out += (i ? "," : "") + keyText(p[i]);
    return out + "]";
  }
  if (typeof p === "bigint") return `${p}n`;
  if (typeof p === "string") return apply(stringify, JSON, [p]);
  return `${p}`;
}

// A descriptor as the message says the type.
function said(d, types) {
  if (typeof d === "string") return d === "bytes" ? "Bytes" : d === "any" ? "JsValue" : d;
  if (hasOwn(d, "opt")) return `${said(d.opt, types)}?`;
  if (hasOwn(d, "list")) return `List<${said(d.list, types)}>`;
  if (hasOwn(d, "tuple")) return `(${d.tuple.map((x) => said(x, types)).join(", ")})`;
  if (hasOwn(d, "res")) return `Result<${said(d.res[0], types)}, ${said(d.res[1], types)}>`;
  if (hasOwn(d, "map")) return `Map<${said(d.map[0], types)}, ${said(d.map[1], types)}>`;
  if (hasOwn(d, "set")) return `Set<${said(d.set, types)}>`;
  if (hasOwn(d, "patch")) return `Patch<${said(d.patch, types)}>`;
  if (hasOwn(d, "rec")) return types[d.rec].name;
  if (hasOwn(d, "enum")) return types[d.enum].name;
  if (hasOwn(d, "host")) return types[d.host]?.name ?? d.host;
  if (hasOwn(d, "handle")) return d.handle.split("<")[0].split(".").pop();
  return "?";
}

// A fresh plain object, its properties defined, not set: a setter on `Object.prototype`
// can't see them.
function own(entries) {
  const o = {};
  for (let i = 0; i < entries.length; i++) putOwn(o, entries[i][0], entries[i][1]);
  return o;
}

// An array of `n` items of its own, each `undefined`, made by definition: a literal, or
// `Array.from` over a length. Writing an item of it afterwards writes the array's own
// property, which asks nothing of `Array.prototype`, so a setter someone put there sees
// no value and swallows none; and it costs a small part of defining each item in turn
// (decision 0064's benchmark: a quarter of a request's time went on that).
const BLANKS = { __proto__: null };
function blank(n) {
  switch (n) {
    case 0:
      return [];
    case 1:
      return [undefined];
    case 2:
      return [undefined, undefined];
    case 3:
      return [undefined, undefined, undefined];
    case 4:
      return [undefined, undefined, undefined, undefined];
    case 5:
      return [undefined, undefined, undefined, undefined, undefined];
    case 6:
      return [undefined, undefined, undefined, undefined, undefined, undefined];
    case 7:
      return [undefined, undefined, undefined, undefined, undefined, undefined, undefined];
    case 8:
      return [undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined];
    case 9:
      return [undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined];
    case 10:
      return [undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined];
    case 11:
      return [undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined];
    case 12:
      return [undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined];
    case 13:
      return [undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined];
    case 14:
      return [undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined];
    case 15:
      return [undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined];
    case 16:
      return [undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined, undefined];
    default:
      // `Array.from` over a length defines each item through the engine's slowest path:
      // 0.8 µs for twelve items, where a literal takes 0.02 (measured for decision 0079,
      // when a served request made several). Up to a size, one such array is kept for
      // each length and never handed out: `Array(...its items)` makes the next of that
      // length, by definition as before, in a fifth of the time.
      if (n > 256) return apply(arrayFrom, JsArray, [{ __proto__: null, length: n }]);
      return apply(JsArray, undefined, (BLANKS[n] ??= apply(arrayFrom, JsArray, [{ __proto__: null, length: n }])));
  }
}

// An array made fresh, each item its own before it is written.
function fresh(items) {
  const n = items.length;
  const out = blank(n);
  for (let i = 0; i < n; i++) out[i] = items[i];
  return out;
}

// An array's length, read once and held to a whole number. A `Proxy` of an array is an
// array to `isArray` and may say any length it likes: with 2.5, `blank` made two items
// and the third was written past its end, to whatever setter `Array.prototype` had.
function lengthOf(v, path, d, types) {
  const n = v.length;
  if (typeof n !== "number" || n >>> 0 !== n) throw new WrongShape(path, "an array whose length isn't a whole number", said(d, types));
  return n;
}

/**
 * A value of descriptor `d`, in the plain form the module made, as the shape chapter 7
 * promises JavaScript: numbers, booleans and strings as themselves, a list or a tuple as
 * an array, a record as an object with its fields (a `None` left out), an enum case as its
 * name, or with data as `{ kind, ...fields }`, a `Result` as `{ ok, value }` or
 * `{ ok, error }`, a map or a set as a `Map` or a `Set` where JavaScript compares its keys
 * as Cairn does and as an array of pairs or of items where it doesn't, and `Bytes` as a
 * `Uint8Array`. Always a fresh copy. `cx` holds the types and the instance's hooks.
 */
function toShape(d, v, cx, top) {
  // A host object is the JavaScript object itself (decision 0085).
  if (typeof d === "object" && hasOwn(d, "host")) return v;
  // A handle: the object itself, remembered as handed out as this type, so it can come back
  // as one and nothing else can (decisions 0040 and 0049).
  if (typeof d === "object" && hasOwn(d, "handle")) {
    // In a log record, which goes to text and is never handed back: its type's name, and
    // nothing of what it holds.
    if (cx.handles === undefined) return said(d, cx.types);
    cx.handles.set(v, d.handle);
    return v;
  }
  if (typeof d === "string") {
    if (d === "bytes") return cx.bytesOut(v);
    return d === "bool" && top ? v !== 0 : v;
  }
  if (hasOwn(d, "opt")) return v === undefined ? undefined : toShape(d.opt, v, cx, false);
  // `Keep` is left out, `Clear` is `null`, `Set(x)` is `x` (decision 0072).
  if (hasOwn(d, "patch")) return v[0] === 0 ? undefined : v[0] === 1 ? null : toShape(d.patch, v[1], cx, false);
  if (hasOwn(d, "list") || hasOwn(d, "tuple")) {
    const out = [];
    for (let i = 0; i < v.length; i++) {
      const each = hasOwn(d, "list") ? d.list : d.tuple[i];
      putOwn(out, i, toShape(each, v[i], cx, false));
    }
    return out;
  }
  if (hasOwn(d, "res")) {
    return v[0] === 0
      ? own([["ok", true], ["value", toShape(d.res[0], v[1], cx, false)]])
      : own([["ok", false], ["error", toShape(d.res[1], v[1], cx, false)]]);
  }
  if (hasOwn(d, "map")) {
    const keys = v[0];
    const values = v[1];
    const keyed = hasOwn(d, "keyed") && d.keyed === true;
    const out = keyed ? new JsMap() : [];
    for (let i = 0; i < keys.length; i++) {
      const k = toShape(d.map[0], keys[i], cx, false);
      const x = toShape(d.map[1], values[i], cx, false);
      if (keyed) apply(mapSet, out, [k, x]);
      else putOwn(out, i, fresh([k, x]));
    }
    return out;
  }
  if (hasOwn(d, "set")) {
    const keyed = hasOwn(d, "keyed") && d.keyed === true;
    const out = keyed ? new JsSet() : [];
    for (let i = 0; i < v.length; i++) {
      const k = toShape(d.set, v[i], cx, false);
      if (keyed) apply(setAdd, out, [k]);
      else putOwn(out, i, k);
    }
    return out;
  }
  if (hasOwn(d, "rec")) return own(fieldsOut(cx.types[d.rec].fields, v, 0, cx));
  if (hasOwn(d, "enum")) {
    const t = cx.types[d.enum];
    if (!hasOwn(t, "data")) return t.cases[v];
    const k = v[0];
    const entries = fieldsOut(t.data[k] ?? [], v, 1, cx);
    const all = blank(entries.length + 1);
    all[0] = ["kind", t.cases[k]];
    for (let i = 0; i < entries.length; i++) all[i + 1] = entries[i];
    return own(all);
  }
  return v;
}

// A record's or a case's fields from the plain form, starting at `from`, a `None` left out.
function fieldsOut(fields, v, from, cx) {
  // Its items its own before they are written (`blank`), then cut to those kept: written
  // to an empty array, a field's value went to any setter on `Array.prototype`, which
  // could keep it from the function it was meant for.
  const entries = blank(fields.length);
  let kept = 0;
  for (let i = 0; i < fields.length; i++) {
    const name = fields[i][0];
    const fd = fields[i][1];
    const x = toShape(fd, v[from + i], cx, false);
    if (!(x === undefined && typeof fd === "object" && (hasOwn(fd, "opt") || hasOwn(fd, "patch")))) entries[kept++] = [name, x];
  }
  entries.length = kept;
  return entries;
}

/**
 * A value from JavaScript, checked against descriptor `d` and copied into the plain form
 * the module reads. Each property is read once, and only an object's own (decision 0068);
 * a `Map`, a `Set` or a `Uint8Array` is known by asking the engine, and read with the
 * built-ins the loader took when it started (decision 0071). Nothing is converted. A value
 * that doesn't fit throws `WrongShape` with its path.
 */
function fromShape(d, v, cx, path, depth) {
  // A `JsValue` is whatever it is (decision 0085).
  if (d === "any") return v;
  // A handle comes back only as the type it went out as: JavaScript can't make one.
  if (typeof d === "object" && hasOwn(d, "handle")) {
    const was = v !== null && (typeof v === "object" || typeof v === "function") ? cx.handles.get(v) : undefined;
    if (was !== d.handle) throw new WrongShape(path, was === undefined ? shapeOf(v) : `a \`${was.split("<")[0].split(".").pop()}\``, said(d, cx.types));
    return v;
  }
  const types = cx.types;
  if (depth > MAX_DEPTH) throw new WrongShape(path, "a value nested too deep", said(d, types));
  // A host object (decision 0085): an object, never `null` or `undefined`, and an instance
  // of the constructor its class names, where it names one. One that names none holds any
  // object but a promise, which has none of its members.
  if (typeof d === "object" && hasOwn(d, "host")) {
    if (v === null || (typeof v !== "object" && typeof v !== "function")) throw new WrongShape(path, shapeOf(v), said(d, types));
    const ctor = cx.hosts?.[d.host];
    if (typeof ctor === "function" ? !apply(ordinaryHasInstance, ctor, [v]) : isPromise(v)) {
      throw new WrongShape(path, isPromise(v) ? "a promise" : "an object of another class", said(d, types));
    }
    return v;
  }
  if (typeof d === "string") {
    if (d === "bytes") {
      const tag = v !== null && typeof v === "object" ? apply(typedTag, v, []) : undefined;
      if (tag !== "Uint8Array") throw new WrongShape(path, tag ? `a ${tag}` : shapeOf(v), "Bytes");
      const n = apply(typedLength, v, []);
      if (n > MAX_BYTES) throw new WrongShape(path, `${n} bytes`, "Bytes");
      return cx.bytesIn(v, n);
    }
    if (!FITS[d](v)) throw new WrongShape(path, shapeOf(v), d);
    return v;
  }
  if (hasOwn(d, "opt")) return v === undefined || v === null ? undefined : fromShape(d.opt, v, cx, path, depth + 1);
  // A property left out is `Keep`, `null` is `Clear`, anything else is `Set` (decision 0072).
  if (hasOwn(d, "patch")) {
    if (v === undefined) return fresh([0]);
    if (v === null) return fresh([1]);
    return fresh([2, fromShape(d.patch, v, cx, path, depth + 1)]);
  }
  if (hasOwn(d, "list") || hasOwn(d, "tuple")) {
    if (!isArray(v)) throw new WrongShape(path, shapeOf(v), said(d, types));
    const n = lengthOf(v, path, d, types);
    if (hasOwn(d, "tuple") && n !== d.tuple.length) {
      throw new WrongShape(path, `an array of ${n}`, said(d, types));
    }
    if (n > MAX_ITEMS) throw new WrongShape(path, `an array of ${n} items`, said(d, types));
    // Its items are its own before they are written (`blank`), and where an item is, is
    // worked out only for one that doesn't fit: defining each item and naming each place
    // was 7 µs of every request served, for the dozen strings a request arrives as.
    const out = blank(n);
    const each = hasOwn(d, "list") ? d.list : null;
    let i = 0;
    try {
      for (; i < n; i++) out[i] = fromShape(each ?? d.tuple[i], hasOwn(v, i) ? v[i] : undefined, cx, "", depth + 1);
    } catch (e) {
      if (e instanceof WrongShape) e.path = `${path}[${i}]${e.path}`;
      throw e;
    }
    return out;
  }
  if (hasOwn(d, "res")) {
    if (v === null || typeof v !== "object" || isArray(v)) throw new WrongShape(path, shapeOf(v), said(d, types));
    const ok = hasOwn(v, "ok") ? v.ok : undefined;
    if (ok === true) return [0, fromShape(d.res[0], hasOwn(v, "value") ? v.value : undefined, cx, `${path}.value`, depth + 1)];
    if (ok === false) return [1, fromShape(d.res[1], hasOwn(v, "error") ? v.error : undefined, cx, `${path}.error`, depth + 1)];
    throw new WrongShape(`${path}.ok`, shapeOf(ok), "bool");
  }
  if (hasOwn(d, "map") || hasOwn(d, "set")) {
    const isMap = hasOwn(d, "map");
    const kd = isMap ? d.map[0] : d.set;
    // Every array here has its items before they are written (`blank`), so that none
    // goes to a setter on `Array.prototype` and comes back as what its getter gives.
    let keys;
    let values;
    if (hasOwn(d, "keyed") && d.keyed === true) {
      const n = sizeOf(isMap ? mapSize : setSize, v);
      if (n < 0) throw new WrongShape(path, isArray(v) ? "an array" : shapeOf(v), said(d, types));
      if (n > MAX_ITEMS) throw new WrongShape(path, `a ${isMap ? "Map" : "Set"} of ${n} entries`, said(d, types));
      const it = apply(isMap ? mapEntries : setValues, v, []);
      const next = isMap ? mapIterNext : setIterNext;
      // Each entry as `[key, value]`, read once.
      const entries = blank(n);
      let count = 0;
      for (let i = 0; i < n; i++) {
        const step = apply(next, it, []);
        if (step.done) break;
        const e = step.value;
        entries[count++] = isMap ? [e[0], e[1]] : [e, undefined];
      }
      keys = blank(count);
      values = blank(isMap ? count : 0);
      for (let i = 0; i < count; i++) {
        const k = entries[i][0];
        const x = entries[i][1];
        const shown = typeof k === "string" ? apply(stringify, JSON, [k.length > 40 ? k.slice(0, 40) + "…" : k]) : typeof k === "bigint" ? `${k}n` : `${k}`;
        keys[i] = fromShape(kd, k, cx, isMap ? `${path}.keys()[${i}]` : `${path}.values()[${i}]`, depth + 1);
        if (isMap) values[i] = fromShape(d.map[1], x, cx, `${path}.get(${shown})`, depth + 1);
      }
    } else {
      // Keys JavaScript can't compare as Cairn does: pairs, or items, in an array.
      if (!isArray(v)) throw new WrongShape(path, shapeOf(v), said(d, types));
      const n = lengthOf(v, path, d, types);
      if (n > MAX_ITEMS) throw new WrongShape(path, `an array of ${n} items`, said(d, types));
      const seen = new JsSet();
      keys = blank(n);
      values = blank(isMap ? n : 0);
      for (let i = 0; i < n; i++) {
        const item = hasOwn(v, i) ? v[i] : undefined;
        let k = item;
        let x;
        if (isMap) {
          if (!isArray(item) || item.length !== 2) throw new WrongShape(`${path}[${i}]`, isArray(item) ? `an array of ${item.length}` : shapeOf(item), `(${said(kd, types)}, ${said(d.map[1], types)})`);
          k = hasOwn(item, 0) ? item[0] : undefined;
          x = hasOwn(item, 1) ? item[1] : undefined;
        }
        const at = isMap ? `${path}[${i}][0]` : `${path}[${i}]`;
        const key = fromShape(kd, k, cx, at, depth + 2);
        const text = keyText(key);
        if (apply(setHas, seen, [text])) throw new WrongShape(at, "a key it already gave", said(d, types));
        apply(setAdd, seen, [text]);
        keys[i] = key;
        if (isMap) values[i] = fromShape(d.map[1], x, cx, `${path}[${i}][1]`, depth + 2);
      }
    }
    return isMap ? [keys, values] : keys;
  }
  if (hasOwn(d, "rec")) {
    // A promise has none of a record's fields, and a record may do without all of its own.
    if (v === null || typeof v !== "object" || isArray(v) || isPromise(v)) throw new WrongShape(path, shapeOf(v), said(d, types));
    return fieldsIn(types[d.rec].fields, v, cx, path, depth);
  }
  if (hasOwn(d, "enum")) {
    const t = types[d.enum];
    const cases = t.cases;
    // With data, a case is `{ kind: "Case", ...fields }`; without, its name.
    const data = hasOwn(t, "data");
    if (data && (v === null || typeof v !== "object" || isArray(v))) throw new WrongShape(path, shapeOf(v), said(d, types));
    const name = data ? (hasOwn(v, "kind") ? v.kind : undefined) : v;
    let k = -1;
    for (let i = 0; i < cases.length && typeof name === "string"; i++) if (cases[i] === name) k = i;
    if (k < 0) {
      const what = typeof name === "string" ? `"${name.length > 40 ? name.slice(0, 40) + "…" : name}"` : shapeOf(name);
      throw new WrongShape(data ? `${path}.kind` : path, what, said(d, types));
    }
    if (!data) return k;
    const fields = fieldsIn(t.data[k] ?? [], v, cx, path, depth);
    const out = blank(fields.length + 1);
    out[0] = k;
    for (let i = 0; i < fields.length; i++) out[i + 1] = fields[i];
    return out;
  }
  throw new WrongShape(path, shapeOf(v), said(d, types));
}

// A record's or a case's fields from an object's own properties, each read once.
function fieldsIn(fields, v, cx, path, depth) {
  // Its items its own before they are written, as a list's are: written to an empty
  // array, a field went to a setter on `Array.prototype` if a binding had put one there,
  // and the program read back whatever its getter gave, of whatever type.
  const out = blank(fields.length);
  let i = 0;
  try {
    for (; i < fields.length; i++) {
      const name = fields[i][0];
      out[i] = fromShape(fields[i][1], hasOwn(v, name) ? v[name] : undefined, cx, "", depth + 1);
    }
  } catch (e) {
    // Where the field is, for the one that doesn't fit.
    if (e instanceof WrongShape) e.path = `${path}.${fields[i][0]}${e.path}`;
    throw e;
  }
  return out;
}
// @end bindings

export function ungranted(module, granted = []) {
  const parents = parentsOf(module);
  // @region files-both: left out with the files region (`loader_js_for`).
  // A folder to read and one to write, granted apart, are what `uses Fs` asks for.
  if (["Read", "Write"].every((half) => granted.some((g) => covers(g, `Fs.${half}`, parents)))) granted = [...granted, "Fs"];
  // @end files-both
  return declares(module).filter((c) => !granted.some((g) => covers(g, c, parents)));
}

// What unwinds a stack of a program that is over: the panic that ended it is reported in
// its place.
const ENDED = new Error("the program has panicked");

// @region asked-assert-names: left out of a module that asks for none of it (`ASKED_FOR`).
const ASSERTS = ["Equal", "NotEqual", "True", "False", "Near", "Fail"];
// @end asked-assert-names

const TRAPS = ["integer overflow", "number out of range for the conversion"];

// Wasm's own traps, in the words Cairn's spec uses.
const ENGINE_TRAPS = [
  [/divide by zero|remainder by zero/i, "division by zero"],
  [/divide result unrepresentable|integer overflow/i, "integer overflow"],
  [/float unrepresentable|invalid conversion/i, "number out of range for the conversion"],
  [/call stack|too much recursion/i, "stack overflow (too much recursion)"],
];

/** The shortest decimal that reads back as the same `float` (decision 0013). */
function floatToString(x) {
  if (!Number.isFinite(x)) return String(x);
  for (let p = 1; p <= 9; p++) {
    const s = Number(x.toPrecision(p));
    if (Math.fround(s) === x) return String(s);
  }
  return String(x);
}

const ESCAPES = { "\\": "\\\\", '"': '\\"', "\n": "\\n", "\r": "\\r", "\t": "\\t", "\0": "\\0" };

/** A string as a Cairn literal, for printing it inside a value (decision 0015). */
function quoteString(s) {
  // Half a surrogate pair with no partner prints as the escape that writes it (decision
  // 0042). So does every control character, the C1 ones and the line and paragraph
  // separators included, which a terminal or a log reader would act on (decision 0073).
  const body = s.replace(
    /[\\"\x00-\x1f\x7f-\x9f\u2028\u2029]|[\ud800-\udbff](?![\udc00-\udfff])|(?<![\ud800-\udbff])[\udc00-\udfff]/g,
    (c) => ESCAPES[c] ?? `\\u{${c.charCodeAt(0).toString(16)}}`,
  );
  return '"' + body + '"';
}

// @region asked-format-of: left out of a module that asks for none of it (`ASKED_FOR`).
/** `{x:F2}`: C#'s number formats `F`, `N`, `D` and `X` (the checker allows no others). */
function formatNumber(n, spec) {
  const kind = spec[0];
  const digits = spec.length > 1 ? Number(spec.slice(1)) : undefined;
  if (kind === "F" || kind === "N") {
    const places = digits ?? 2;
    let fixed;
    if (typeof n === "bigint" || (Number.isFinite(n) && Math.abs(n) >= 1e21)) {
      // Whole numbers too big for `toFixed`, which would round them or switch to `1e+21`.
      fixed = BigInt(n).toString() + (places > 0 ? "." + "0".repeat(places) : "");
    } else if (!Number.isFinite(n)) {
      return String(n);
    } else {
      fixed = n.toFixed(places);
    }
    if (kind === "F") return fixed;
    const [whole, fraction] = fixed.split(".");
    const grouped = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
    return fraction === undefined ? grouped : grouped + "." + fraction;
  }
  const big = BigInt(n);
  if (kind === "D") {
    const body = (big < 0n ? -big : big).toString().padStart(digits ?? 0, "0");
    return big < 0n ? "-" + body : body;
  }
  // Hex shows the bits of a negative number, as C# does.
  const bits = BigInt.asUintN(typeof n === "bigint" ? 64 : 32, big).toString(16);
  return (kind === "X" ? bits.toUpperCase() : bits).padStart(digits ?? 0, "0");
}
// @end asked-format-of

/** Runs `make`; a string too long for the engine is a Cairn panic, not a JavaScript error. */
function tooLong(make) {
  try {
    return make();
  } catch (e) {
    if (e instanceof RangeError) throw new CairnPanic("the string would be too long");
    throw e;
  }
}

const stringMethods = {
  // @region asked-text: left out of a module that asks for none of it (`ASKED_FOR`).
  str_contains: (s, t) => (s.includes(t) ? 1 : 0),
  str_starts_with: (s, t) => (s.startsWith(t) ? 1 : 0),
  str_index_of: (s, t) => s.indexOf(t),
  str_upper: (s) => s.toUpperCase(),
  str_lower: (s) => s.toLowerCase(),
  str_trim: (s) => s.trim(),
  str_trim_start: (s) => s.trimStart(),
  str_trim_end: (s) => s.trimEnd(),
  str_replace: (s, from, to) => (from === "" ? s : s.replaceAll(from, () => to)),
  str_pad_left: (s, n) => tooLong(() => s.padStart(n, " ")),
  str_pad_right: (s, n) => tooLong(() => s.padEnd(n, " ")),
  str_index_panic: (i, length) => {
    throw new CairnPanic(`index ${i} is out of range for a string of length ${length}`);
  },
  // @end asked-text
  str_ends_with: (s, t) => (s.endsWith(t) ? 1 : 0),
  // A negative count is none (decision 0041).
  str_repeat: (s, n) => (n <= 0 ? "" : tooLong(() => s.repeat(n))),
  str_slice: (s, start, end) => {
    if (start < 0 || start > end || end > s.length) {
      throw new CairnPanic(
        `slice ${start}..${end} is out of range for a string of length ${s.length}`,
      );
    }
    return s.substring(start, end);
  },
  // @region asked-runes: left out of a module that asks for none of it (`ASKED_FOR`).
  // An empty separator splits between UTF-16 units, as `text[i]` counts (decision 0042).
  str_split_next: (s, sep, from) => {
    if (sep !== "") return s.indexOf(sep, from);
    const next = from + 1;
    return next >= s.length ? -1 : next;
  },
  // @end asked-runes
  // @region asked-rune: left out of a module that asks for none of it (`ASKED_FOR`).
  // Where the whole character starting at `from` ends: a surrogate pair is one, and half a
  // pair with no partner is one of its own (decision 0042).
  str_rune_next: (s, from) => {
    if (from >= s.length) return -1;
    const c = s.charCodeAt(from);
    if (c >= 0xd800 && c <= 0xdbff && from + 1 < s.length) {
      const d = s.charCodeAt(from + 1);
      if (d >= 0xdc00 && d <= 0xdfff) return from + 2;
    }
    return from + 1;
  },
  // @end asked-rune
  // 64 bits nobody outside can predict: half of the seed a program's maps and sets hash
  // with (decision 0046). Asked for twice, the first time the program hashes a key, never
  // at start. It goes into the program and doesn't come back out.
  hash_seed: () => {
    const word = new BigUint64Array(1);
    globalThis.crypto.getRandomValues(word);
    return word[0];
  },
  // @region asked-format: left out of a module that asks for none of it (`ASKED_FOR`).
  format_double: formatNumber,
  format_long: formatNumber,
  // @end asked-format
};

// JS String Builtins, written in JavaScript for engines that don't provide them natively.
const jsString = {
  __proto__: null,
  concat: (a, b) => a + b,
  equals: (a, b) => (a === b ? 1 : 0),
  compare: (a, b) => (a < b ? -1 : a > b ? 1 : 0),
  length: (s) => s.length,
  charCodeAt: (s, i) => s.charCodeAt(i),
  substring: (s, start, end) => s.substring(start, end),
  fromCharCode: (c) => String.fromCharCode(c),
};

// @region logs: left out of a module with no `cairn.logs` section (`loader_js_for`).
// Logs (decision 0073). Each `Log` call is an event in the module's `cairn.logs` section:
// its level, template, attributes and their descriptors, logger and place. `log_on` says
// whether an event is on, before the program works out anything for it; `log_record` makes
// the record, an OpenTelemetry log record with the names Datadog, the Collector and Elastic
// read, and writes it: to the host's own `log`, if it gave one, else drawn for a person on a
// terminal, as one JSON line on stderr otherwise, or to the console in a browser or a worker.
// Nothing in a value is read for directives, every control character is escaped, a value is
// cut past set sizes, and an event logs at most 100 times a second before it is sampled.
const LEVELS = { __proto__: null, DEBUG: 5, INFO: 9, WARN: 13, ERROR: 17, FATAL: 21 };
const RESERVED = new Set(["timestamp", "level", "message", "event", "service", "env", "version", "logger", "trace_id", "span_id", "code", "seq", "error", "status", "dd", "cairn"]);
const MAX_TEXT = 8192;
const MAX_LIST = 100;
const MAX_NEST = 8;

// `info,Acme.Billing=debug`: a level for all, and one for a namespace and those inside it;
// `off` writes nothing.
function levelsFrom(spec) {
  const out = { all: LEVELS.INFO, by: [] };
  for (const part of String(spec ?? "").split(",")) {
    const [a, b] = part.split("=").map((x) => x.trim());
    if (!a) continue;
    const name = (b ?? a).toUpperCase();
    const level = name === "OFF" ? Infinity : LEVELS[name];
    if (level === undefined) continue;
    if (b === undefined) out.all = level;
    else out.by.push([a, level]);
  }
  out.by.sort((x, y) => y[0].length - x[0].length);
  return out;
}

// Control characters as their escapes: a value can't start a line or move a cursor.
const CONTROL = /[\u0000-\u001f\u007f-\u009f\u2028\u2029]/g;
const escapeControl = (s) => s.replace(CONTROL, (c) => `\\u{${c.charCodeAt(0).toString(16)}}`);
const jsonLine = (o) => JSON.stringify(o).replace(/[\u007f-\u009f\u2028\u2029]/g, (c) => `\\u${c.charCodeAt(0).toString(16).padStart(4, "0")}`);

// `CustomerId` as `customer_id`, as the compiler names an attribute.
const snake = (name) => name.replace(/([a-z0-9])([A-Z])|([A-Z])([A-Z][a-z])/g, (_, a, b, c, d) => (a ? `${a}_${b}` : `${c}_${d}`)).toLowerCase();

// A value cut to the limits, and whether anything was; a record's fields named as its
// attributes are.
function limited(v, depth, cut) {
  if (typeof v === "string") {
    if (v.length <= MAX_TEXT) return v;
    cut.any = true;
    return v.slice(0, MAX_TEXT) + "…";
  }
  if (v === null || typeof v !== "object") return v;
  if (depth >= MAX_NEST) {
    cut.any = true;
    return "…";
  }
  if (v instanceof Map) v = [...v];
  if (v instanceof Set) v = [...v];
  if (Array.isArray(v)) {
    // Its own items, so that none goes to a setter on `Array.prototype`.
    const out = blank(Math.min(v.length, MAX_LIST));
    for (let i = 0; i < out.length; i++) out[i] = limited(v[i], depth + 1, cut);
    if (v.length > MAX_LIST) cut.any = true;
    return out;
  }
  if (v instanceof Uint8Array) return `Bytes(${v.length})`;
  const out = {};
  for (const k of Object.keys(v)) define(out, k === "kind" ? k : snake(k), limited(v[k], depth + 1, cut));
  return out;
}

// `o[k] = v` by definition, so that a name such as `__proto__` is a property like any
// other: by assignment it is the object's prototype, and a record's attribute called
// `__proto__.x` was written onto `Object.prototype`, for every object of the host's.
function define(o, k, v) {
  defineProperty(o, k, { value: v, writable: true, enumerable: true, configurable: true });
}

// `order.id` into `{ order: { id } }`, beside what is already there.
function put(record, dotted, value) {
  const parts = dotted.split(".");
  let at = record;
  for (let i = 0; i < parts.length - 1; i++) {
    // Only what the record holds as its own is gone into: never what it inherits.
    let inner = hasOwn(at, parts[i]) ? at[parts[i]] : null;
    if (inner === null || typeof inner !== "object" || Array.isArray(inner)) define(at, parts[i], (inner = {}));
    at = inner;
  }
  define(at, parts[parts.length - 1], value);
}

function drawn(r, color) {
  const paint = (code, s) => (color ? `\x1b[${code}m${s}\x1b[0m` : s);
  const level = r.level.padEnd(5);
  const shade = { DEBUG: "90", INFO: "36", WARN: "33", ERROR: "31", FATAL: "35" }[r.level] ?? "0";
  const attrs = [];
  const walk = (o, prefix) => {
    for (const [k, v] of Object.entries(o)) {
      if (prefix === "" && (RESERVED.has(k) && k !== "attributes")) continue;
      if (v !== null && typeof v === "object" && !Array.isArray(v)) walk(v, `${prefix}${k}.`);
      else attrs.push(`${prefix}${k}=${escapeControl(typeof v === "string" ? v : JSON.stringify(v))}`);
    }
  };
  walk(r, "");
  const time = r.timestamp.slice(11, 23);
  const err = r.error ? `  ${paint("31", `${r.error.kind}: ${escapeControl(r.error.message)}`)}` : "";
  const where = r.code?.file?.path ? paint("90", `  (${r.code.file.path}:${r.code.line.number})`) : "";
  // A panic's record, drawn: where it happened and what led to it, under the line, since
  // a server that goes on running prints no report of its own.
  let under = "";
  if (r.level === "FATAL") {
    const frames = typeof r.error?.stack === "string" && r.error.stack !== "" ? r.error.stack.split("\n") : [];
    for (const f of frames) under += `\n    ${escapeControl(f.startsWith("...") ? f : `at ${f}`)}`;
    const crumbs = Array.isArray(r.cairn?.crumbs) ? r.cairn.crumbs : [];
    if (crumbs.length > 0) under += "\n  after:";
    for (const c of crumbs) under += `\n    ${crumbLine(c)}`;
  }
  return `${paint("90", time)} ${paint(shade, level)} ${r.logger.name}  ${escapeControl(r.message)}${attrs.length ? "  " + attrs.join("  ") : ""}${err}${where}${under}`;
}

// A value a `Log.With` holds, copied into each record it goes on, so that what a record
// adds beside it never reaches the next.
const copied = (v) => {
  if (v === null || typeof v !== "object") return v;
  // By index, into an array that owns its items: a replaced `Array.prototype.map` sees
  // nothing (the second review).
  if (Array.isArray(v)) {
    const out = blank(v.length);
    for (let i = 0; i < v.length; i++) out[i] = copied(v[i]);
    return out;
  }
  const out = {};
  for (const k of Object.keys(v)) define(out, k, copied(v[k]));
  return out;
};

// A record's start: its first keys defined, so no setter on `Object.prototype` sees one,
// and the package's tags and its logger after them, the same way.
function recordOf(level, message, event, logger, service) {
  const record = {};
  define(record, "timestamp", new Date().toISOString());
  define(record, "level", level);
  define(record, "message", message);
  define(record, "event", event);
  for (const key of ["service", "env", "version"]) if (service[key]) define(record, key, service[key]);
  const named = {};
  define(named, "name", logger);
  define(record, "logger", named);
  return record;
}

// A `[name, value]` pair added to a list a record is written from: arrays that own their
// items, added to by index, never pushed or spread, so neither a setter on `Array.prototype`
// nor a replaced iterator sees one (the second review).
function addPair(list, name, value) {
  const p = blank(2);
  p[0] = name;
  p[1] = value;
  putOwn(list, list.length, p);
  return list;
}

// Records are numbered once for the process, not once an instance: a server's instances
// write to one log, and a crumb's `seq` has to name one record in it.
let logSeq = 0;

function makeLogs(module, options, context = () => null) {
  const lines = sectionLines(module, "cairn.logs").map((l) => JSON.parse(l));
  // A module that never logs has no section, and the host may still write records of its
  // own for it (`emit`).
  const events = lines.slice(0, -1);
  const head = lines.at(-1) ?? { __proto__: null };
  if (isInteger(head.crumbs) && head.crumbs >= 0 && head.crumbs <= 1000) TRAIL.length = head.crumbs;
  const cx = { __proto__: null, types: head.types ?? {}, bytesOut: () => new Uint8Array(0), bytesIn: () => undefined };
  const levels = levelsFrom(options.logLevel ?? hostEnv("CAIRN_LOG"));
  const threshold = (logger) => {
    for (const [ns, level] of levels.by) if (logger === ns || logger.startsWith(ns + ".")) return level;
    return levels.all;
  };
  const sink = typeof options.log === "function" ? options.log : null;
  let fd = hostEnv("CAIRN_LOG_STREAM") === "stdout" ? 1 : 2;
  // @region mcp-log: left out with the mcp region (`loader_js_for`).
  // The output is for messages alone.
  if (options.serve?.lines !== undefined) fd = 2;
  // @end mcp-log
  const terminal = (() => {
    try {
      if (isNode) return !!(fd === 1 ? process.stdout : process.stderr).isTTY;
      if (HOST === "deno") return (fd === 1 ? Deno.stdout : Deno.stderr).isTerminal();
    } catch {}
    return false;
  })();
  // Datadog's unified service tags: the package's name and version unless the host's
  // environment says otherwise.
  const service = {
    service: hostEnv("CAIRN_SERVICE") ?? hostEnv("DD_SERVICE") ?? (typeof head.service === "string" ? head.service : undefined),
    env: hostEnv("CAIRN_ENV") ?? hostEnv("DD_ENV"),
    version: hostEnv("DD_VERSION") ?? (typeof head.version === "string" ? head.version : undefined),
  };
  const bytes = HOST === "deno" ? new TextEncoder() : null;
  const write = (line) => {
    if (isNode) (fd === 1 ? process.stdout : process.stderr).write(line + "\n");
    else if (HOST === "deno") {
      const b = bytes.encode(line + "\n");
      const out = fd === 1 ? Deno.stdout : Deno.stderr;
      for (let at = 0; at < b.length; ) at += out.writeSync(b.subarray(at));
    }
  };
  const counts = new Map();
  let second = 0;
  // The crumb of the event last asked about, which its record, if written, gives its `seq`.
  let asked = null;
  // The trace a record carries, after its logger.
  const traceOf = (record, root) => {
    if (!root || root.trace === null) return;
    // Defined, not assigned: a setter on `Object.prototype` neither sees nor swallows it.
    define(record, "trace_id", root.trace);
    define(record, "span_id", root.span);
  };
  const send = (record) => {
    if (sink) return sink(record);
    if (isNode || HOST === "deno") return write(terminal ? drawn(record, true) : jsonLine(record));
    const method = { DEBUG: "debug", INFO: "info", WARN: "warn" }[record.level] ?? "error";
    console[method](record);
  };
  // `imports` is what the program calls; `emit` is the host's own.
  const imports = {
    log_on(k) {
      const e = events[k];
      // Every call leaves a crumb, written or not (decision 0075).
      const ctx = context();
      asked = e && ctx ? crumb(ctx.root, { level: e.level, event: e.event }) : null;
      if (!e || LEVELS[e.level] < threshold(e.logger)) return 0;
      // At most 100 a second for each event, then one in a hundred; a warning or worse,
      // always.
      if (LEVELS[e.level] >= LEVELS.WARN) return 1;
      const now = Date.now();
      if (now - second >= 1000) {
        second = now;
        counts.clear();
      }
      const n = (counts.get(k) ?? 0) + 1;
      counts.set(k, n);
      return n <= 100 || n % 100 === 0 ? 1 : 0;
    },
    log_record(k, message, values, error) {
      const e = events[k];
      const cut = { any: false };
      const record = recordOf(e.level, limited(message, 0, cut), e.event, e.logger, service);
      const ctx = context();
      traceOf(record, ctx?.root);
      // `Log.With`'s attributes first, the earlier under the later, and the record's own
      // over them all (decision 0087).
      if (ctx) {
        for (let i = 0; i < ctx.attrs.length; i++) {
          const held = ctx.attrs[i];
          put(record, RESERVED.has(held[0].split(".")[0]) ? `attributes.${held[0]}` : held[0], copied(held[1]));
          if (held[2]) cut.any = true;
        }
      }
      for (let i = 0; i < e.attrs.length; i++) {
        const [name, d] = e.attrs[i];
        const value = limited(toShape(d, values[i], cx, false), 0, cut);
        put(record, RESERVED.has(name.split(".")[0]) ? `attributes.${name}` : name, value);
      }
      // `error.kind` is a record's type, an enum's case, or `Error` for a string;
      // `error.message` is the value as Cairn prints it.
      if (e.error !== null && error !== undefined) {
        const text = error[0];
        const plain = error[1];
        const d = e.error;
        let kind = "Error";
        // The record's name as it is written, which its description has: its full name
        // holds its file's path where it is an entry file's own (`Acme.<src/main.crn>.Order`),
        // and cutting that at the first `<` left nothing (milestone 7's review).
        if (d !== null && typeof d === "object" && hasOwn(d, "rec")) {
            const described = hasOwn(cx.types, d.rec) ? cx.types[d.rec] : null;
            const name = typeof described?.name === "string" ? described.name : String(d.rec).split(".").at(-1);
            kind = name.replace(/<.*$/, "");
        }
        else if (d !== null && typeof d === "object" && hasOwn(d, "enum")) {
          const v = toShape(d, plain, cx, false);
          kind = typeof v === "string" ? v : typeof v?.kind === "string" ? v.kind : kind;
        }
        const wrong = {};
        define(wrong, "kind", kind);
        define(wrong, "message", limited(text, 0, cut));
        define(record, "error", wrong);
      }
      if (e.file) {
        const file = {};
        define(file, "path", e.file);
        const line = {};
        define(line, "number", e.line);
        const code = {};
        define(code, "file", file);
        define(code, "line", line);
        define(record, "code", code);
      }
      define(record, "seq", ++logSeq);
      if (asked !== null && asked.event === e.event) define(asked, "seq", record.seq);
      asked = null;
      if (cut.any) {
        const mark = {};
        define(mark, "truncated", true);
        define(record, "cairn", mark);
      }
      send(record);
    },
    // `Log.With` (decision 0087): its attributes, worked out once, on the task's until the
    // function that ran it returns.
    log_with(k, values) {
      const e = events[k];
      const ctx = context();
      if (!e || !ctx) return;
      for (let i = 0; i < e.attrs.length; i++) {
        const [name, d] = e.attrs[i];
        // Whether it was cut goes with it, onto each record it is written on.
        const cut = { any: false };
        const value = limited(toShape(d, values[i], cx, false), 0, cut);
        const held = blank(3);
        held[0] = name;
        held[1] = value;
        held[2] = cut.any;
        putOwn(ctx.attrs, ctx.attrs.length, held);
      }
    },
    log_mark() {
      return context()?.attrs.length ?? 0;
    },
    log_unwith(mark) {
      const ctx = context();
      if (ctx && ctx.attrs.length > mark) ctx.attrs.length = mark;
    },
  };
  // A record the host writes itself, as the program's own are written: the line for each
  // request served (decision 0073). `attrs` is dotted names and plain values.
  const emit = (level, logger, event, message, attrs, root) => {
    if (LEVELS[level] < threshold(logger)) return false;
    const record = recordOf(level, message, event, logger, service);
    traceOf(record, root);
    for (let i = 0; i < attrs.length; i++) put(record, attrs[i][0], attrs[i][1]);
    define(record, "seq", ++logSeq);
    send(record);
    return true;
  };
  return {
    imports,
    emit,
    // A panic, as one `FATAL` record (decision 0087): the Cairn frames as `error.stack`,
    // and what led to it as `cairn.crumbs`. On a terminal the panic's own report is what a
    // person reads, and it isn't drawn twice.
    // Says whether it wrote one, so that the panic's own report shows the trail when this
    // didn't.
    panic(panic, root, more = [], always = more.length > 0) {
      // A program that never logs reports a panic as it always has, whichever loader runs it.
      if (!always && events.length === 0) return false;
      if (!always && !sink && terminal && (isNode || HOST === "deno")) return false;
      const crumbs = (hasOwn(panic, "crumbs") ? panic.crumbs : root?.crumbs) ?? [];
      const attrs = blank(0);
      for (let i = 0; i < more.length; i++) addPair(attrs, more[i][0], more[i][1]);
      addPair(attrs, "error.kind", "Panic");
      addPair(attrs, "error.message", panic.message);
      addPair(attrs, "error.stack", cairnFrames(panic).join("\n"));
      if (crumbs.length > 0) addPair(attrs, "cairn.crumbs", crumbs);
      return emit("FATAL", "cairn", "panic", panic.message, attrs, root);
    },
  };
}
// @end logs

// @region workerd: left out of a module that sends no request and serves none (`loader_js_for`).
// Cloudflare's worker runtime, which says it is Node where it stands in for Node.
const IN_WORKERD = typeof navigator !== "undefined" && navigator?.userAgent === "Cloudflare-Workers";
// @end workerd

// @region http: left out of a module that binds none of `cairn:http` (`loader_js_for`).
// What `Std.Http` is written over (decision 0078): one request, sent with the host's
// `fetch`. Every request has a time limit and a size limit; redirects are followed here,
// one hop at a time and at most `maxRedirects`, so that each hop can be held to what the
// program may reach, never from `https` to `http`, and without a caller's credentials once
// the origin changes. A failure is an `Error` whose `name` is the `HttpError` case.
// A page's script can't see a redirect, so in a browser the browser follows them.
const HTTP_TEXT = /^(text\/|application\/([a-z0-9.-]+\+)?(json|xml)\b|application\/(javascript|x-www-form-urlencoded)\b)/i;
const HTTP_METHOD = /^(?!(?:connect|trace|track)$)[A-Za-z]+$/i;
// The headers that say where a request goes and where it ends, which are the host's to
// write. A program that chose its own `Host` would reach another site at the address it was
// granted, and one that chose its own length would put a second request inside the first,
// whose answer the next request on that connection takes for its own (decision 0100).
const HTTP_FRAMING = new Set(["host", "content-length", "transfer-encoding", "connection", "keep-alive", "proxy-connection", "upgrade", "te", "trailer", "expect"]);

const HTTP_FAILS = new WeakSet();
const httpFail = (name, message) => {
  const e = new Error(message);
  e.name = name;
  HTTP_FAILS.add(e);
  return e;
};
// @region http-told: left out where only `cairn:llm` sends requests.
// What a program is told of a request that failed: an engine's own error can quote what it
// was given, a key among it, so its words stay here, and ours are cleared like an answer.
const told = (policy, f) => async (...given) => {
  try {
    return await f(...given);
  } catch (e) {
    if (policy.hiding.secrets.size === 0) throw e;
    const why = "the request couldn't be finished";
    if (!HTTP_FAILS.has(e)) throw httpFail("Unreachable", why);
    try {
      e.message = hideText(e.message, lowered([...policy.hiding.secrets.keys()].flatMap((name) => [...keyForms(policy.hiding, name)])));
    } catch {
      e.message = why;
    }
    throw e;
  }
};
// @end http-told

// Sends a request and follows its redirects to the response that isn't one, with the rules
// above, and gives it with what aborts it. `timeoutMs` runs from the start until `settle`.
// Where a request out may send its trace: only the hosts the host lists in
// `CAIRN_TRACE_TO`, `api.internal.example` or `*.internal.example` for those under it
// (decision 0087). With none listed, no third party ever sees a trace id.
let traceTo = null;
// The headers a request keeps when a redirect takes it to another origin: none of them
// carries a credential.
const REDIRECT_KEEPS = new Set(["accept", "accept-language", "content-language", "content-type", "user-agent", "cache-control", "pragma", "range", "if-match", "if-none-match", "if-modified-since", "if-unmodified-since", "if-range"]);
const traceAllowed = (hostname) => {
  traceTo ??= String(hostEnv("CAIRN_TRACE_TO") ?? "")
    .split(",")
    .map((p) => p.trim().toLowerCase())
    .filter(Boolean);
  const host = hostname.toLowerCase();
  return traceTo.some((p) => (p.startsWith("*.") ? host.endsWith(p.slice(1)) && host.length > p.length - 1 : host === p));
};
// @region http-crumb: left out where only `cairn:llm` sends requests.
// An address's host, as long as a name can be, and never the rest of it. What isn't the web's
// has none: it could be any text.
const httpHost = (url) => {
  try {
    const { protocol, host } = new URL(url);
    return /^https?:$/.test(protocol) ? host.slice(0, 260) : "";
  } catch {
    return "";
  }
};
// What is told of a request out (decision 0075): its method and its host, and where a redirect
// took it. Never its path, its query or a header.
const httpCall = (method, url) => ({ __proto__: null, http: String(method).toUpperCase(), host: httpHost(url), ms: 0 });
// @end http-crumb

// What a program granted `Net` may reach (decision 0100). `Net(api.example.com)` names a
// host, at the port of `http` or `https`; `Net(localhost:8080)` one port of it, and
// `Net(localhost:*)` any; `Net(*.example.com)` the names under it. `Net` alone is every
// public host. A host's name is compared as a URL writes it, so an address in another
// spelling (`2130706433`) is the address it is.
const netRule = (text) => {
  const m = /^(\*\.)?(\[[0-9a-f:.]+\]|[a-z0-9_-]+(?:\.[a-z0-9_-]+)*)(?::([0-9]{1,5}|\*))?$/i.exec(text);
  if (m === null) return null;
  let host;
  try {
    host = new URL(`http://${m[2]}/`).hostname;
  } catch {
    return null;
  }
  const under = m[1] !== undefined;
  if (under && (!host.includes(".") || /^[0-9.]+$/.test(host) || host.startsWith("["))) return null;
  return { text, under, host, port: m[3] === undefined || m[3] === "*" ? m[3] : String(Number(m[3])) };
};
// A name with a dot after it is the same name to DNS, so it is to a grant and a secret (5-6).
const netFits = (rule, at) => {
  const name = at.hostname.replace(/\.$/, "");
  const named = rule.host.replace(/\.$/, "");
  const port = at.port === "" ? (at.protocol === "https:" ? "443" : "80") : at.port;
  if (rule.port === undefined ? at.port !== "" : rule.port !== "*" && rule.port !== port) return false;
  return rule.under ? name.endsWith(`.${named}`) : name === named;
};

// An address's 16 bytes, an IPv4 one's as `::ffff:a.b.c.d`; null for what isn't one.
const addressBytes = (text) => {
  let t = text.replace(/^\[|\]$/g, "").replace(/%.*$/, "");
  const v4 = /^(.*?)(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(t);
  if (v4 !== null) {
    const [a, b, c, d] = v4.slice(2).map(Number);
    if (a > 255 || b > 255 || c > 255 || d > 255) return null;
    t = `${v4[1] === "" ? "::ffff:" : v4[1]}${((a << 8) | b).toString(16)}:${((c << 8) | d).toString(16)}`;
  }
  const halves = t.split("::");
  if (halves.length > 2) return null;
  const groups = halves.map((h) => (h === "" ? [] : h.split(":")));
  const short = 8 - groups.reduce((n, g) => n + g.length, 0);
  if (halves.length === 1 ? short !== 0 : short < 1) return null;
  const all = halves.length === 1 ? groups[0] : [...groups[0], ...Array(short).fill("0"), ...groups[1]];
  if (!all.every((g) => /^[0-9a-f]{1,4}$/i.test(g))) return null;
  return all.flatMap((g) => [parseInt(g, 16) >> 8, parseInt(g, 16) & 255]);
};
// What an address is, if it isn't one of the public internet: `"metadata"` for where a
// cloud answers a machine about itself, keys among it, `"private"` for the rest.
const addressKind = (text) => {
  const b = addressBytes(text);
  if (b === null) return null;
  const v4 = (w, x, y, z) => {
    if ((w === 169 && x === 254) || (w === 100 && x === 100 && y === 100 && z === 200) || (w === 168 && x === 63 && y === 129 && z === 16)) return "metadata";
    const inside =
      w === 0 || w === 10 || w === 127 || w >= 224 ||
      (w === 100 && x >= 64 && x < 128) ||
      (w === 172 && x >= 16 && x < 32) ||
      (w === 192 && (x === 168 || (x === 0 && (y === 0 || y === 2)))) ||
      (w === 198 && (x === 18 || x === 19 || (x === 51 && y === 100))) ||
      (w === 203 && x === 0 && y === 113);
    return inside ? "private" : null;
  };
  const zero = (from, to) => b.slice(from, to).every((x) => x === 0);
  // The ways an IPv6 address carries an IPv4 one: mapped, NAT64's and 6to4's.
  if (zero(0, 10) && b[10] === 255 && b[11] === 255) return v4(...b.slice(12));
  if (b[0] === 0 && b[1] === 0x64 && b[2] === 0xff && b[3] === 0x9b && zero(4, 12)) return v4(...b.slice(12));
  if (b[0] === 0x20 && b[1] === 0x02) return v4(...b.slice(2, 6)) ?? "private";
  if (b[0] === 0xfe && (b[1] & 0xc0) === 0x80) return "metadata";
  if (b[0] === 0xfd && b[1] === 0x00 && b[2] === 0x0e && b[3] === 0xc2) return "metadata";
  // Only 2000::/3 is public, less 2001::/23 (tunnels) and what documents use.
  if ((b[0] & 0xe0) !== 0x20) return "private";
  if (b[0] === 0x20 && b[1] === 0x01 && (b[2] < 2 || (b[2] === 0x0d && b[3] === 0xb8))) return "private";
  return b[0] === 0x3f && b[1] === 0xff && b[2] < 0x10 ? "private" : null;
};
const isLoopback = (hostname) => {
  const name = hostname.toLowerCase().replace(/\.$/, "");
  if (name === "localhost" || name.endsWith(".localhost")) return true;
  const b = addressBytes(name);
  return b !== null && ((b[10] === 255 && b[12] === 127 && b.slice(0, 10).every((x) => x === 0)) || (b[15] === 1 && b.slice(0, 15).every((x) => x === 0)));
};

// @region http-policy: left out where only `cairn:llm` sends requests.
// What an instance's requests are held to, read from its grants once.
const netPolicy = (hooks) => {
  const rules = [];
  for (const g of hooks.grants) {
    const m = /^Net\((.*)\)$/.exec(g);
    if (m === null) continue;
    const rule = netRule(m[1]);
    if (rule === null) throw new CairnHostError(`the grant \`${g}\` doesn't name a host: write one as in \`Net(api.example.com)\`, \`Net(*.example.com)\` or \`Net(localhost:8080)\``);
    rules.push(rule);
  }
  // Its connections and the forms its keys were sent in are its own: no other instance's
  // request goes down a connection this one has used.
  const agents = { __proto__: null };
  // What an answer is cleared of is more than what the program may send: a model's key is
  // the host's alone, and a service that was sent one could still repeat it (decision 0114).
  const hiding = { secrets: hooks.hides ?? hooks.secrets, settings: hooks.settings, forms: new Map() };
  const policy = { open: hooks.grants.includes("Net"), rules, secrets: hooks.secrets, settings: hooks.settings, agents, hiding, call: hooks.call, began: hooks.began };
  // @region http-tape-own: left out with the http-tape region.
  policy.tape = tapeOf(hooks);
  // @end http-tape-own
  return policy;
};
// @end http-policy
// Whether a request may go to `at`, or why not: `"named"` when a grant names that very host,
// which the host has vouched for wherever its name leads, and `"public"` otherwise.
const netAllows = (policy, at) => {
  // @region limits-net: left out with the limits region.
  if (policy.held !== undefined && !held(policy.held, "Net", (host) => netFits(netRule(host), at))) {
    throw httpFail("Refused", heldBack(policy.held, "reach", at.port === "" ? at.hostname : at.host, "Net"));
  }
  // @end limits-net
  // @region http-tape-allows: left out with the http-tape region.
  // A recorded answer comes from a file, so nothing is reached. What is sent to record one is
  // held to the run's hosts where it leaves (`httpTaped`).
  if (policy.tape !== undefined) return "named";
  // @end http-tape-allows
  if (policy.rules.some((r) => !r.under && netFits(r, at))) return "named";
  const place = at.port === "" ? at.hostname : at.host;
  if (!policy.open && !policy.rules.some((r) => netFits(r, at))) {
    throw httpFail("Refused", `this run may not reach \`${place}\`: its host would grant it with \`Net(${place})\``);
  }
  // A page's own server is where the page came from.
  if (HOST === "web" && at.origin === globalThis.location?.origin) return "public";
  if (addressKind(at.hostname) === "metadata") {
    throw httpFail("Refused", `\`${place}\` is where a cloud answers a machine about itself, its keys among it, which \`Net\` doesn't reach`);
  }
  if (isLoopback(at.hostname) || addressKind(at.hostname) !== null) {
    throw httpFail("Refused", `\`${place}\` is on this machine or a private network, which \`Net\` doesn't reach unless it is named: \`Net(${place})\``);
  }
  return "public";
};

// A name's addresses, less those the request may not go to, asked for by the connection as
// it is made: so the address checked is the address used, and a second answer for the same
// name can't slip in between. `"named"` still keeps from a cloud's metadata, which only
// naming the address itself reaches.
const LEADS = {
  __proto__: null,
  public: "leads to this machine or a private network, which `Net` doesn't reach unless that host is named",
  named: "leads to where a cloud answers a machine about itself, its keys among it, which only a grant of that address reaches",
};
const lookups = { __proto__: null };
const lookupFor = async (kind) =>
  (lookups[kind] ??= await (async () => {
    const { default: dns } = await import("node:dns");
    return (hostname, options, done, ask = dns.lookup) => {
      if (typeof options === "function") [done, options] = [options, {}];
      ask(hostname, { ...options, all: true }, (error, found, family) => {
        if (error) return done(error);
        // A host's own may give one address, whatever it was asked for.
        if (!Array.isArray(found)) found = [{ address: found, family }];
        const may = found.filter(({ address }) => {
          const is = addressKind(address);
          return is === null || (kind === "named" && is === "private");
        });
        if (may.length === 0) {
          const refused = new Error(`\`${hostname}\` ${LEADS[kind]}`);
          refused.code = "CAIRN_PRIVATE";
          return done(refused);
        }
        if (options.all) done(null, may);
        else done(null, may[0].address, may[0].family);
      });
    };
  })());
const refusedWithin = (e) => {
  for (let at = e, n = 0; at instanceof Error && n < 6; at = at.cause, n++) {
    if (at.code === "CAIRN_PRIVATE") return at;
    const among = at.errors?.find?.((x) => x?.code === "CAIRN_PRIVATE");
    if (among) return among;
  }
  return null;
};

// Whether a request failed before there was a connection to send it on: the name led
// nowhere, or nobody answered there. Told by what the system was asked for, so a connection
// that broke, which may have taken the request with it, is never one.
const neverMade = (e) => {
  for (let at = e, n = 0; at instanceof Error && n < 6; at = at.cause, n++) {
    if (at.syscall === "connect" || at.syscall === "getaddrinfo" || at.code === "UND_ERR_CONNECT_TIMEOUT" || at.message === "bad port") return true;
    if (Array.isArray(at.errors) && at.errors.length > 0) return at.errors.every((x) => x?.syscall === "connect");
  }
  return false;
};

// Where undici keeps the agent every `fetch` connects with: from its version 8 (Node 26's) in
// the second place, with a wrapper of it in the first for older callers.
const agentAt = (n) => globalThis[Symbol.for(`undici.globalDispatcher.${n}`)];

// How to make an agent like `set`, the one `fetch` connects with, that looks names up through
// us: Node's own, one npm's `undici` made when something imported it, or the host's with its
// certificates and limits. Null for one that connects in a way of the host's own (a proxy, a
// connector, an interceptor), which nothing of ours may go round: it resolves the names.
const agentLike = (set) => {
  const Made = set?.constructor;
  if (Made?.name === "Dispatcher1Wrapper") {
    // npm's `undici` 8 on an older Node. What it wraps is in the other place.
    const inner = set === agentAt(1) ? agentLike(agentAt(2)) : null;
    return inner && ((lookup) => new Made(inner(lookup)));
  }
  if (Made?.name !== "Agent" || set.dispatch !== Made.prototype.dispatch) return null;
  const held = (what) => set[Object.getOwnPropertySymbols(set).find((s) => s.description === what)];
  const factory = held("factory");
  if (factory !== undefined && factory.name !== "defaultFactory") return null;
  const given = held("options");
  const connect = given?.connect;
  if (typeof connect === "function") return null;
  // A lookup of the host's (one that keeps answers, say) is asked, and its answers checked.
  const theirs = connect?.lookup;
  // Its limits of five minutes, for the head and between two pieces of a body, are off unless
  // the host set them: ours are what the program asked for, and a longer one was cut short.
  return (lookup) => new Made({ headersTimeout: 0, bodyTimeout: 0, ...given, connect: { ...connect, lookup: theirs === undefined ? lookup : (name, options, done) => lookup(name, options, done, theirs) } });
};

// One request, with its connection held to `kind`. Node's `fetch` takes the agent that
// connects; Bun's and Deno's take none, so there the request is Node's own `request`. A
// page's and an edge worker's connections are their platform's to hold.
async function httpConnect(at, init, kind, agents) {
  if (HOST === "bun" || HOST === "deno") return httpRequest(at, init, kind, agents);
  if (HOST !== "node" || IN_WORKERD) return fetch(at, init);
  const place = parseInt(process.versions.undici, 10) >= 8 ? 2 : 1;
  let set = agentAt(place);
  if (set === undefined) {
    // Nothing has used `fetch`, and no host has set an agent: nothing of theirs to keep.
    if (agentAt(3 - place) === undefined) {
      await lookupFor(kind);
      return httpRequest(at, init, kind, agents);
    }
    // One was set in the place this Node doesn't use. Reading a class of `fetch`'s loads it,
    // and then there is the one it will connect with, whatever it made of that.
    new Headers();
    set = agentAt(place);
  }
  // A host may set another between two requests.
  if (agents[kind]?.set !== set) {
    const like = agentLike(set);
    agents[kind] = { set, own: like && like(await lookupFor(kind)) };
  }
  const { own } = agents[kind];
  return own === null ? fetch(at, init) : fetch(at, { ...init, dispatcher: own });
}
// What undoes a coding an answer was sent in, as Node's own `fetch` does: one that ends
// early, or holds nothing, gives what there was. `deflate` is sent with a header or without.
const httpDecoder = (zlib, Transform, coding) => {
  const { Z_SYNC_FLUSH: flush, BROTLI_OPERATION_FLUSH: brotli } = zlib.constants;
  const options = { flush, finishFlush: flush };
  if (coding === "gzip" || coding === "x-gzip") return zlib.createGunzip(options);
  if (coding === "br") return zlib.createBrotliDecompress({ flush: brotli, finishFlush: brotli });
  if (coding === "zstd") return zlib.createZstdDecompress?.() ?? null;
  if (coding !== "deflate") return null;
  let inflate = null;
  return new Transform({
    transform(chunk, _, done) {
      if (chunk.length === 0) return done();
      if (inflate === null) {
        inflate = (chunk[0] & 15) === 8 ? zlib.createInflate(options) : zlib.createInflateRaw(options);
        inflate.on("data", (d) => this.push(d));
        inflate.on("end", () => this.push(null));
        inflate.on("error", (e) => this.destroy(e));
      }
      inflate.write(chunk, done);
    },
    final(done) {
      if (inflate === null) this.push(null);
      else inflate.end();
      done();
    },
  });
};
async function httpRequest(at, { method, headers, body, signal }, kind, agents) {
  const { request, Agent } = await import(at.protocol === "https:" ? "node:https" : "node:http");
  const lookup = await lookupFor(kind);
  // Connections kept open are kept apart by instance and by what they were held to.
  const pool = (agents[`${kind} ${at.protocol}`] ??= { agent: new Agent({ keepAlive: true }), busy: 0, idle: undefined });
  const { agent } = pool;
  // They are closed once none has been used for a few seconds: an instance may be gone by
  // then, and a server may never hang up.
  clearTimeout(pool.idle);
  pool.busy++;
  let over = () => {
    over = () => {};
    if (--pool.busy > 0) return;
    pool.idle = setTimeout(() => agent.destroy(), 4000);
    pool.idle.unref?.();
  };
  const { Readable, Transform, pipeline } = await import("node:stream");
  const { default: zlib } = await import("node:zlib");
  const sent = { __proto__: null, accept: "*/*", "accept-encoding": "identity" };
  headers.forEach((value, name) => (sent[name] = value));
  const bytes = body === undefined ? null : typeof body === "string" ? new TextEncoder().encode(body) : body;
  if (bytes !== null) sent["content-length"] = String(bytes.length);
  else if (method !== "GET" && method !== "HEAD") sent["content-length"] = "0";
  return new Promise((resolve, reject) => {
    const q = request(at, { method, headers: { ...sent }, agent, lookup, signal }, (r) => {
      const got = new Headers();
      for (let i = 0; i + 1 < r.rawHeaders.length; i += 2) {
        try {
          got.append(r.rawHeaders[i], r.rawHeaders[i + 1]);
        } catch {}
      }
      r.on("close", () => over());
      let from = r;
      const codings = (got.get("content-encoding") ?? "").split(",").map((c) => c.trim().toLowerCase()).filter(Boolean);
      const bare = method.toUpperCase() === "HEAD" || r.statusCode === 204 || r.statusCode === 304;
      if (codings.length > 0 && codings.length <= 5 && !bare) {
        const ways = codings.reverse().map((c) => httpDecoder(zlib, Transform, c));
        if (!ways.includes(null)) from = pipeline([r, ...ways], () => {});
      }
      resolve({ status: r.statusCode, type: "basic", headers: got, body: Readable.toWeb(from) });
    });
    const failed = (e) => {
      over();
      reject(e);
    };
    q.on("error", failed);
    // At once: Deno and Bun say it with an `error` that comes later.
    if (signal.aborted) failed(signal.reason);
    signal.addEventListener("abort", () => failed(signal.reason), { once: true });
    q.end(bytes ?? undefined);
  });
}

// @region http-auth: left out where only `cairn:llm` sends requests.
// The credential a request carries (decision 0100): where it goes, and the text put there.
// `auth` is how it is sent (`bearer`, `basic` or `header`), with what (`basic`'s user, the
// header's name), whether the host holds the key (`held`) or the program made it, and its
// name or its text.
const base64Of = (text) => btoa(String.fromCharCode(...new TextEncoder().encode(text)));
// A key the host holds goes to the hosts named for it, in the header named for it, and
// nowhere else; and no key goes over plain `http`, but to this machine.
const authFor = (policy, auth, at) => {
  if (auth.length === 0) return null;
  const [how, user, whose, key] = auth;
  const fail = (why) => httpFail("Refused", why);
  let text = key;
  let header = how === "header" ? user.toLowerCase() : "authorization";
  if (!/^[!#$%&'*+.^_\x60|~0-9a-z-]+$/.test(header)) throw fail(`\`${user}\` isn't a header's name`);
  if (whose === "held") {
    const rule = policy.secrets.get(key);
    text = secretText(policy, key);
    if (text === undefined) throw fail(`this run has no secret \`${key}\``);
    if (!keysFor(policy, at).includes(key)) throw fail(`\`${key}\` goes only to ${rule.hosts.map((h) => `\`${h}\``).join(", ")}, not to \`${at.host}\``);
    if (header !== rule.header) throw fail(`\`${key}\` is sent in \`${rule.header}\`, as its host named it, not in \`${header}\``);
  }
  if (at.protocol !== "https:" && !isLoopback(at.hostname)) throw fail("a secret isn't sent over plain `http`");
  if (how !== "basic") {
    // A header loses the white space at its ends, a line break after a key read from a file
    // above all, so what is sent, and what is taken out of the answer, is the key without.
    text = text.trim();
    if (/[^\x20-\x7e]/.test(text)) throw fail(`${whose === "held" ? `\`${key}\`` : "a secret"} holds a character no header can`);
  }
  const whole = how === "bearer" ? `Bearer ${text}` : how === "basic" ? `Basic ${base64Of(`${user}:${text}`)}` : text;
  return { header, whole };
};
// @end http-auth
// What of a key is looked for in an answer: its text, as it is now and as it was for the
// requests before, since a host may change it while the program runs. Kept by its name.
const keyForms = (policy, name) => {
  if (!policy.forms.has(name)) policy.forms.set(name, new Set());
  const forms = policy.forms.get(name);
  const text = secretText(policy, name)?.trim();
  if (text !== undefined) forms.add(text);
  return forms;
};
// An answer may hold a key as it is, or as JSON, a URL or a page writes it, or in base64 or
// hex, with text of its own around it, and any of these inside another. So the answer is
// read as each would be read, a layer at a time, and the key itself looked for in what
// that gives; never a list of the key's spellings, which always lacks one, and never a
// pattern made from the key, which the engine may quote in an error (Phase 5's security
// audit, 5-5 and 5-7, and the review of its fixes). Text here has one character to a byte.
const HTML_NAMED = {
  __proto__: null, amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", plus: "+", sol: "/", equals: "=", colon: ":", lowbar: "_", num: "#",
  percnt: "%", dollar: "$", excl: "!", commat: "@", period: ".", comma: ",", semi: ";", ast: "*", bsol: "\\", hyphen: "-", nbsp: "\u00a0",
};
const JSON_SHORT = { __proto__: null, b: "\b", f: "\f", n: "\n", r: "\r", t: "\t" };
const bytesAsText = (bytes) => {
  let out = "";
  for (let i = 0; i < bytes.length; i += 8192) out += apply(String.fromCharCode, null, bytes.subarray(i, i + 8192));
  return out;
};
const utf8AsText = (text) => bytesAsText(new TextEncoder().encode(text));
const codeAsBytes = (code) => (code < 128 ? String.fromCharCode(code) : code > 0x10ffff ? "" : utf8AsText(String.fromCodePoint(code)));
// One layer of escapes, whichever writer's: JSON's and JavaScript's, a URL's, a page's, a
// backslash before any other character, as Markdown writes punctuation, and the zero bytes of text in UTF-16.
const ESCAPED =
  /\\u([dD][89abAB][0-9a-fA-F]{2})\\u([dD][c-fC-F][0-9a-fA-F]{2})|\\u([0-9a-fA-F]{4})|\\u\{([0-9a-fA-F]{1,6})\}|\\x([0-9a-fA-F]{2})|\\([0-3][0-7]{2})|\\([^\r\n\0])|%([0-9a-fA-F]{2})|&#0{0,16}([0-9]{1,7});|&#[xX]0{0,16}([0-9a-fA-F]{1,6});|&([a-z]{2,6});|\0/g;
const unescaped = (m, high, low, u, braced, x, octal, short, percent, dec, hex, named) => {
  if (high !== undefined) return codeAsBytes(0x10000 + ((parseInt(high, 16) - 0xd800) << 10) + (parseInt(low, 16) - 0xdc00));
  if (short !== undefined) return JSON_SHORT[short] ?? short;
  if (octal !== undefined) return String.fromCharCode(parseInt(octal, 8));
  // A byte, or in JavaScript a character, which `needlesOf` looks for too.
  if ((percent ?? x) !== undefined) return String.fromCharCode(parseInt(percent ?? x, 16));
  if (named !== undefined) return HTML_NAMED[named] === undefined ? m : codeAsBytes(HTML_NAMED[named].charCodeAt(0));
  const code = u ?? braced ?? hex;
  return code !== undefined ? codeAsBytes(parseInt(code, 16)) : dec !== undefined ? codeAsBytes(Number(dec)) : "";
};
// Mail's own (quoted-printable): a byte as `=2F`, and a line broken after a `=`. Read by
// itself, since what follows the `=` of `key=12%2F` is no such byte.
const MAILED = /=([0-9A-Fa-f]{2})|=\r?\n/g;
const unmailed = (_, byte) => (byte === undefined ? "" : String.fromCharCode(parseInt(byte, 16)));
// `text` with a layer of escapes undone, and where in `text` a place in that is; or null if
// it has none.
const layerOff = (text, escapes = ESCAPED, reads = unescaped) => {
  const at = [];
  const from = [];
  let out = "";
  let last = 0;
  escapes.lastIndex = 0;
  for (let m; (m = escapes.exec(text)) !== null; ) {
    const plain = apply(reads, null, m);
    if (plain === m[0]) continue;
    out += text.slice(last, m.index);
    // Each escape is a piece of its own: any part of what it stands for is all of it.
    at.push(out.length, out.length + plain.length);
    from.push(m.index, m.index + m[0].length);
    out += plain;
    last = m.index + m[0].length;
  }
  if (at.length === 0) return null;
  out += text.slice(last);
  // The last mark at or before `n`.
  const mark = (n) => {
    let lo = 0;
    let hi = at.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (at[mid] <= n) lo = mid + 1;
      else hi = mid;
    }
    return lo - 1;
  };
  return {
    text: out,
    // Where what starts at `n` starts, and what ends at `n` ends: inside an escape, that
    // escape's start or its end.
    start: (n) => {
      const k = mark(n);
      return k < 0 ? n : k % 2 === 0 ? from[k] : from[k] + n - at[k];
    },
    end: (n) => {
      const k = mark(n - 1);
      return k < 0 ? n : k % 2 === 0 ? from[k + 1] : from[k] + n - at[k];
    },
  };
};
// What is looked for: the key, and what is left of it where a reader takes a part of the
// key itself for an escape. One under eight characters is left, since taking it out would
// spoil answers that have nothing to do with it.
const LEAST = 8;
const needlesOf = (hide) => {
  const needles = new Set();
  let longest = 0;
  for (const key of hide) {
    if (key.length < LEAST) continue;
    const text = utf8AsText(key);
    const written = [text];
    // In UTF-16 what isn't ASCII has other bytes, in one order or the other, and in Latin-1
    // one byte.
    if (text !== key) {
      const units = Array.from({ length: key.length }, (_, i) => [String.fromCharCode(key.charCodeAt(i) >> 8), String.fromCharCode(key.charCodeAt(i) & 255)]);
      written.push(key, ...[units.map(([h, l]) => l + h), units.map(([h, l]) => h + l)].map((pair) => pair.join("").replaceAll("\0", "")));
      // Read as Latin-1 and written as UTF-8 again, which is what `atob` and then JSON do;
      // and with its accents apart from their letters, or put together.
      written.push(utf8AsText(text), ...["NFC", "NFD"].map((how) => utf8AsText(key.normalize(how))));
    }
    longest = Math.max(longest, ...written.map((form) => form.length));
    for (let form of written) {
      for (let i = 0; i < 4 && form !== undefined && form.length >= LEAST; i++) {
        // A form writes a space as `+`.
        needles.add(form).add(form.replaceAll(" ", "+"));
        form = layerOff(form)?.text;
      }
    }
  }
  return { needles: [...needles], longest, broken: [...needles].some((n) => /[\r\n]/.test(n)) };
};
// What a character may be part of: 1 is base64, 2 a line break in it, 4 hex.
const CLASSES = (() => {
  const of = new Uint8Array(256);
  for (const c of "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/-_") of[c.charCodeAt(0)] = 1;
  for (const c of "0123456789abcdefABCDEF") of[c.charCodeAt(0)] |= 4;
  of[10] = of[13] = 2;
  return of;
})();
// The runs of base64 and of hex in `text` long enough to hold the shortest key there can be
// (not the shortest there is, which what a text costs to read would tell), as a list of start,
// end and whether it is hex. By hand: a pattern ran out of stack on a picture's base64.
const runsOf = (text, least) => {
  const out = [];
  const sixes = Math.ceil((least * 4) / 3);
  let six = -1;
  let broken = 0;
  let hex = -1;
  for (let i = 0; i <= text.length; i++) {
    const c = i < text.length ? CLASSES[text.charCodeAt(i)] : 0;
    if (c & 1) {
      if (six < 0) six = i;
    } else if (six >= 0) {
      if (c === 2) broken++;
      else {
        if (i - six - broken >= sixes) out.push(six, i, false);
        six = -1;
        broken = 0;
      }
    }
    if (c & 4) {
      if (hex < 0) hex = i;
    } else if (hex >= 0) {
      if (i - hex >= least * 2) out.push(hex, i, true);
      hex = -1;
    }
  }
  return out;
};
// Every place in `text` a needle is, as pairs of start and end, in no order. `inside` is how
// many more times base64 or hex may be read inside base64 or hex. `work.left` is how many
// characters may be read in all: under nothing, what was found isn't all there is. `mail` is
// whether to read it as mail is written too.
const placesOf = (text, sought, inside, work, mail = false) => {
  const found = [];
  const layers = [];
  const add = (start, end) => {
    for (let i = layers.length - 1; i >= 0; i--) {
      start = layers[i].start(start);
      end = layers[i].end(end);
    }
    found.push([start, end]);
  };
  for (let depth = 0; ; depth++) {
    work.left -= text.length;
    if (work.left < 0) return found;
    for (const needle of sought.needles) {
      for (let i = text.indexOf(needle); i >= 0; ) {
        // One that starts inside another is part of the same place.
        const start = i;
        let end = i + needle.length;
        for (i = text.indexOf(needle, i + 1); i >= 0 && i < end; i = text.indexOf(needle, i + 1)) end = i + needle.length;
        add(start, end);
      }
    }
    if (mail) {
      const plain = layerOff(text, MAILED, unmailed);
      if (plain !== null) for (const [s, e] of placesOf(plain.text, sought, inside, work)) add(plain.start(s), plain.end(e));
    }
    if (inside > 0) {
      const runs = runsOf(text, LEAST);
      for (let r = 0; r < runs.length; r += 3) {
        const from = runs[r];
        const run = text.slice(from, runs[r + 1]);
        if (runs[r + 2]) {
          for (const skip of [0, 1]) {
            const bytes = new Uint8Array((run.length - skip) >> 1);
            for (let i = 0; i < bytes.length; i++) bytes[i] = parseInt(run.slice(skip + i * 2, skip + i * 2 + 2), 16);
            for (const [s, e] of placesOf(bytesAsText(bytes), sought, inside - 1, work, mail)) add(from + skip + s * 2, from + skip + e * 2);
          }
          continue;
        }
        // Base64 may be broken into lines, and its first character may not be the run's.
        const broken = /[\r\n]/.test(run);
        const places = [];
        if (broken) for (let i = 0; i < run.length; i++) if (run[i] !== "\r" && run[i] !== "\n") places.push(from + i);
        const clean = (broken ? run.replace(/[\r\n]+/g, "") : run).replaceAll("-", "+").replaceAll("_", "/");
        const at = (n) => (broken ? places[n] : from + n);
        for (let skip = 0; skip < 4; skip++) {
          const part = clean.slice(skip, clean.length - ((clean.length - skip) % 4 === 1 ? 1 : 0));
          for (const [s, e] of placesOf(atob(part), sought, inside - 1, work, mail)) {
            const last = Math.min(clean.length, skip + Math.ceil((e * 4) / 3));
            let end = at(last - 1) + 1;
            // What fills the last group up says how long the key is.
            if (last === clean.length) while (text[end] === "=") end++;
            add(at(skip + Math.floor((s * 4) / 3)), end);
          }
        }
      }
    }
    const under = depth < 4 ? layerOff(text) : null;
    if (under === null) return found;
    layers.push(under);
    text = under.text;
  }
};
// The same, in order and with none over another. An honest answer reads some 90 of its own
// lengths at the most (a PDF in base64 beside a link, in JSON); or null where `text` costs too much to
// read, as only text made to does. What can't be read can't be shown, nor can what follows
// it: a key may start in the one and end in the other.
const spansOf = (text, sought) => {
  const work = { left: text.length * 192 + 100_000 };
  const all = placesOf(text, sought, 3, work, true).sort((a, b) => a[0] - b[0]);
  if (work.left < 0) return null;
  const out = [];
  for (const [start, end] of all) {
    const last = out.at(-1);
    if (last !== undefined && start < last[1]) last[1] = Math.max(last[1], end);
    else out.push([start, end]);
  }
  return out;
};
// The keys a host is named for.
const keysFor = (policy, at) =>
  [...policy.secrets].filter(([, { hosts }]) => hosts.some((h) => {
    const rule = netRule(h);
    return rule !== null && netFits(rule, at);
  })).map(([name]) => name);

// An answer from a host that is named for a key, with the key's exact text taken out: a
// server that shows what it was sent would otherwise tell the program.
const HIDDEN = "***";
// Those keys, and each in small letters, as the name of a host or of a header comes.
const lowered = (keys) => new Set([...keys].flatMap((key) => [key, key.toLowerCase()]));
const hideText = (text, hide) => {
  const sought = needlesOf(hide);
  if (sought.needles.length === 0) return text;
  const spans = spansOf(text, sought);
  if (spans === null) return HIDDEN;
  let out = "";
  let from = 0;
  for (const [start, end] of spans) {
    out += text.slice(from, start) + HIDDEN;
    from = end;
  }
  return out + text.slice(from);
};
// Could a key go on after this line? In base64 one can, which a reader joins over line
// breaks, however little of it the line ends with and however short the line is; and in mail
// after a `=`. So: does it end in one of base64's characters, read in any of the ways
// `placesOf` reads it? The same functions undo it, so there is no second list of escapes to
// lack one. What is left of a line of nothing but breaks is nothing, which is `undefined`.
const goesOn = (line, depth = 4, mail = true) => {
  const text = line.replace(/[\0\r\n]+$/, "");
  if (text === "") return undefined;
  if (/[A-Za-z0-9+/_=-]$/.test(text)) return true;
  const under = depth > 0 ? layerOff(line) : null;
  const on = under === null ? false : goesOn(under.text, depth - 1, mail);
  if (on !== false || !mail) return on;
  const plain = layerOff(line, MAILED, unmailed);
  return plain === null ? false : goesOn(plain.text, 4, false);
};
// The start of a line of server-sent events, after which a blank line ends an event.
const EVENT_LINE = /^(?:data|event|id|retry)?:/;
// The same bytes as they come, without the keys. `whole` is an answer the program is given
// only when it has all of it, so nothing is let go early for it; `events`, one that says it
// is server-sent events. `heard` is told of each piece that comes, and may add to `hide`.
const hideReader = (reader, hide, { whole = false, events = false, heard = () => {} } = {}) => {
  if (reader === undefined || reader === null) return reader;
  let sought = needlesOf(hide);
  let known = hide.size;
  const mark = new TextEncoder().encode(HIDDEN);
  // A piece may end in the middle of a key, so the end of each is kept back until the next
  // has come. How much is kept says nothing of the key: never whether the text there looks
  // like the start of one, which would tell a program that wrote the text how much of the
  // key it had guessed. It is at least a size that is the same for every key of up to 85
  // bytes, forty-eight for each, as an escape inside an escape inside base64 takes. In a
  // stream it is what follows the last line break a key can't go on after, if that is less,
  // so lines and events arrive when they are sent.
  const kept = () => 2 ** Math.max(whole ? 16 : 12, Math.ceil(Math.log2(sought.longest * 48)));
  let most = kept();
  // What has come and hasn't gone, in the pieces it came in. Without a line break it is read
  // once there is twice as much as is kept, so many small pieces cost what one large one does.
  let held = [];
  let size = 0;
  let ended = false;
  // How much of what is held ends in a line a key can't go on after, which one of several
  // lines can after any. Each line is looked at once, as it comes.
  let free = 0;
  let line = "";
  let start = "";
  // What the last line that wasn't blank said, and whether it was an event's.
  let on = false;
  let event = false;
  const look = (piece) => {
    if (whole || sought.broken) return;
    const text = bytesAsText(piece);
    for (let from = 0; ; ) {
      const at = text.indexOf("\n", from);
      const to = at < 0 ? text.length : at;
      if (start.length < 8) start = (start + text.slice(from, Math.min(to, from + 8))).slice(0, 8);
      // Enough of its end for a character in an escape in an escape, without what a reader
      // passes over, however much of that there is.
      line = (line + text.slice(from, to).replace(/[\0\r]+/g, "").slice(-512)).slice(-512);
      if (at < 0) return;
      const said = goesOn(line);
      if (said !== undefined) {
        on = said;
        event = events && EVENT_LINE.test(start);
      } else if (event) on = false;
      start = "";
      if (!on) free = size + at + 1;
      line = "";
      from = at + 1;
    }
  };
  const joined = (parts) => {
    const whole = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
    let n = 0;
    for (const p of parts) {
      whole.set(p, n);
      n += p.length;
    }
    return whole;
  };
  return {
    cancel: (why) => reader.cancel(why),
    read: async () => {
      for (;;) {
        if (ended) return { done: true, value: undefined };
        const { done, value } = await reader.read();
        ended = done;
        if (!done) {
          heard();
          // A key the host has changed since.
          if (hide.size !== known) {
            known = hide.size;
            sought = needlesOf(hide);
            most = kept();
          }
          look(value);
          held.push(value);
          size += value.length;
        }
        const upTo = done ? size : Math.max(free, size < 2 * most ? 0 : size - most);
        if (upTo === 0) continue;
        const all = held.length === 1 ? held[0] : joined(held);
        const spans = spansOf(bytesAsText(all), sought);
        if (spans === null) {
          ended = true;
          held = [];
          // The rest is asked for no more, whatever ending it says.
          (async () => reader.cancel())().catch(() => {});
          return { done: false, value: mark };
        }
        // A key that starts before there is whole in `all`, and is taken out whole.
        const out = [];
        let from = 0;
        for (const [start, end] of spans) {
          if (start >= upTo) break;
          out.push(all.subarray(from, start), mark);
          from = end;
        }
        const rest = Math.max(from, upTo);
        out.push(all.subarray(from, rest));
        held = rest < size ? [all.slice(rest)] : [];
        size -= rest;
        free = 0;
        const clear = out.length === 1 ? out[0] : joined(out);
        if (clear.length > 0) return { done: false, value: clear };
      }
    },
  };
};

// @region http-tape: in no program's loader, only where `cairn test` runs.
// A test with a recording has its requests answered from it (decision 0152), each as it would
// leave: a redirect is one line and the request after it another. `recordings.mjs` finds the
// line; what is here is what it is told, and the answer it makes.
const tapeOf = (hooks) =>
  hooks.tape && {
    answer: hooks.tape.answer,
    made: hooks.tape.made,
    // Ends the test where it stands, whatever it would do with an error.
    stop: (message) => {
      queueMicrotask(() => {
        try {
          hooks.panic(message);
        } catch (e) {
          hooks.broke(e);
        }
      });
      return new Promise(() => {});
    },
  };
// A header that says who is asking is in no recording, by whatever name it goes.
// One that only keeps a payment from being made twice is no key.
const TAPE_KEYS = /^(?!idempotency-key$).*(?:auth|cookie|key|token|secret|password|passwd|signature|session|credential)/i;
// The most of one answer that is recorded: a recording is a file to read and to commit.
const TAPE_MOST = 2_000_000;
// How long a real answer is waited for, in milliseconds, whatever the program would wait.
const TAPE_WAITS = 60_000;
const httpTaped = async (policy, at, init, credential, hide, refresh, late) => {
  if (at.username !== "" || at.password !== "") throw new Error("an address with a name and a password in it is never requested");
  const sent = {};
  init.headers.forEach((value, name) => {
    if (name === "traceparent" || name === "accept-encoding") return;
    sent[name] = name === credential?.header || TAPE_KEYS.test(name) ? HIDDEN : value;
  });
  // The request sent for real, to a host this run was granted, and its answer without the
  // run's keys.
  const go = async () => {
    // Without the program's signal: what was sent has its answer kept, though the program
    // stopped waiting for it, and a replay finds it.
    const kind = netAllows({ ...policy, tape: undefined }, at);
    const r = await httpConnect(at, { ...init, signal: AbortSignal.timeout(TAPE_WAITS) }, kind, policy.agents);
    refresh();
    const reader = hideReader(r.body?.getReader(), hide, { whole: true, heard: refresh });
    const parts = [];
    let size = 0;
    for (; reader; ) {
      const { done, value } = await reader.read();
      if (done) break;
      size += value.length;
      if (size > TAPE_MOST) throw httpFail("Refused", `the answer is more than ${TAPE_MOST / 1_000_000} MB, which is more than a recording keeps`);
      parts.push(value);
    }
    const bytes = new Uint8Array(size);
    let n = 0;
    for (const p of parts) {
      bytes.set(p, n);
      n += p.length;
    }
    const head = httpHeaders({ response: r, hide });
    return { status: r.status, headers: head.names.map((name, i) => [name, head.values[i]]), bytes };
  };
  const got = await policy.tape.answer({ method: init.method.toUpperCase(), url: `${at.origin}${at.pathname}${at.search}`, sent, body: init.body }, go, (text) => hideText(text, hide) !== text, policy.tape.stop);
  if (got.error === "TimedOut") late();
  if (got.error !== undefined) throw new Error(got.why);
  let given = got.bytes.length === 0;
  const bare = init.method.toUpperCase() === "HEAD" || got.status === 204 || got.status === 304;
  const body = bare && !got.cut ? null : new ReadableStream({
    pull: (c) => {
      if (!given) {
        given = true;
        c.enqueue(got.bytes);
      } else if (got.cut) c.error(new Error("cut off"));
      else c.close();
    },
  }, { highWaterMark: 0 });
  return { status: got.status, type: "basic", headers: new Headers(got.headers), body };
};
// @end http-tape

const OURS = (name) => `the header \`${name}\` is written by the host, from the address and the body`;
const PARTS = (at) => `a secret goes to \`${at.host}\`, and part of an answer from there could hold part of it: ask for the whole`;
async function httpReach(policy, method, url, names, values, auth, body, raw, contentType, timeoutMs, maxRedirects, signal, ctx = null, said) {
  // A body sent as bytes goes as they are (decision 0082).
  if (raw !== undefined) body = raw;
  const fail = httpFail;
  if (!HTTP_METHOD.test(method)) throw fail("Refused", `\`${method}\` isn't an HTTP method`);
  let at;
  try {
    at = new URL(url);
  } catch {
    throw fail("Refused", "that isn't a URL");
  }
  const controller = new AbortController();
  let timedOut = false;
  const timer = setTimeout(() => {
    timedOut = true;
    controller.abort();
  }, Number(timeoutMs));
  if (signal.aborted) controller.abort();
  else signal.addEventListener("abort", () => controller.abort(), { once: true });
  let headerNames = [];
  let headerValues = [];
  // Every form of every key this run holds, whichever host answers: one service may have
  // two names, a key named for one of them, and can show what it was sent before.
  const hide = new Set();
  const refresh = () => {
    for (const name of policy.hiding.secrets.keys()) for (const form of keyForms(policy.hiding, name)) hide.add(form);
  };
  refresh();
  // Is a host a key is named for among those asked?
  let named = false;
  // A secret put in a header's text, or an address, is `Secret(***)`, which a server would
  // only call a wrong key.
  if (url.includes("Secret(***)") || values.some((v) => String(v).includes("Secret(***)"))) {
    throw fail("Refused", "a secret can't be put into a header or an address as text: send it with `auth:`, as `Auth.Bearer(key)` or `Auth.Header(name, key)`");
  }
  const length = body === undefined ? 0 : typeof body === "string" ? new TextEncoder().encode(body).length : body.length;
  for (let i = 0; i < names.length; i++) {
    const name = String(names[i]).trim().toLowerCase();
    if (!HTTP_FRAMING.has(name)) {
      headerNames.push(names[i]);
      headerValues.push(values[i]);
      continue;
    }
    // What the host would write itself is only said twice.
    const value = String(values[i]).trim().toLowerCase();
    if (value !== (name === "host" ? at.host : name === "content-length" ? String(length) : null)) {
      throw fail("Refused", OURS(name));
    }
  }
  // A program that sets `traceparent` itself has chosen to; the host adds none.
  const ownTrace = names.some((n) => String(n).toLowerCase() === "traceparent");
  try {
    for (let hop = 0; ; hop++) {
      if (at.protocol !== "http:" && at.protocol !== "https:") throw fail("Refused", `only http and https are requested, not \`${at.protocol}\``);
      const kind = netAllows(policy, at);
      const credential = authFor(policy, auth, at);
      const headers = new Headers();
      try {
        for (let i = 0; i < headerNames.length; i++) headers.append(headerNames[i], headerValues[i]);
        if (body !== undefined && contentType !== "" && !headers.has("content-type")) headers.set("content-type", contentType);
      } catch {
        throw fail("Refused", "a header's name or value isn't one HTTP allows");
      }
      if (credential !== null) {
        if (headers.has(credential.header)) throw fail("Refused", `the request already has the header \`${credential.header}\`, which \`auth:\` writes`);
        headers.set(credential.header, credential.whole);
        // A key too short to look for goes out whole here, and is looked for as it went.
        if (auth[0] === "basic" && auth[2] === "held" && (secretText(policy, auth[3]) ?? "").length < 8) hide.add(credential.whole.slice(6));
      }
      // Whichever way a header came, `auth:`'s own among them: here is where it leaves.
      headers.forEach((_, name) => {
        if (HTTP_FRAMING.has(name)) throw fail("Refused", OURS(name));
      });
      if (keysFor(policy.hiding, at).length > 0) {
        named = true;
        // A key cut in two is in neither part.
        if (headers.has("range") || headers.has("if-range")) throw fail("Refused", PARTS(at));
        headers.set("accept-encoding", "identity");
      }
      // Each hop is held to the list again, so a listed host that redirects elsewhere
      // doesn't pass the trace on.
      if (ctx !== null && !ownTrace && traceAllowed(at.hostname)) {
        const root = ctx.root;
        if (root.trace === null) {
          root.trace = randomHex(16);
          root.span = randomHex(8);
        }
        headers.set("traceparent", `00-${root.trace}-${root.span}-${root.sampled ? "01" : "00"}`);
      }
      let response;
      try {
        const init = { method, headers, body, redirect: "manual", signal: controller.signal };
        // @region http-tape-send: left out with the http-tape region.
        if (policy.tape !== undefined) {
          // A real clock would end a test's request on a slow day: only its recording does.
          clearTimeout(timer);
          response = await httpTaped(policy, at, init, credential, hide, refresh, () => (timedOut = true));
        } else
        // @end http-tape-send
        response = await httpConnect(at, init, kind, policy.agents);
        if (response.type === "opaqueredirect") {
          // A page can't see where a redirect goes, so it can't be held to a list.
          if (!policy.open || credential !== null) throw fail("Refused", "a redirect, which a page can't see the end of, and this run may reach only the hosts it names");
          response = await fetch(at, { method, headers, body, signal: controller.signal });
        }
      } catch (e) {
        if (timedOut) throw fail("TimedOut", "");
        if (e instanceof Error && e.name === "Refused") throw e;
        const inside = refusedWithin(e);
        if (inside !== null) throw fail("Refused", inside.message);
        const why = fail("Unreachable", e instanceof Error && typeof e.message === "string" ? e.message : "the request failed");
        why.unsent = hop === 0 && neverMade(e);
        throw why;
      }
      if (said) said.status = response.status;
      const to = response.status >= 300 && response.status < 400 && response.status !== 304 ? response.headers.get("location") : null;
      if (to !== null) {
        if (hop >= maxRedirects) throw fail("TooManyRedirects", "");
        let next;
        try {
          next = new URL(to, at);
        } catch {
          throw fail("Unreachable", "a redirect to something that isn't a URL");
        }
        if (said) said.to = httpHost(next);
        if (at.protocol === "https:" && next.protocol === "http:") throw fail("Refused", "a redirect from https to http");
        // As `fetch` itself does: a `303`, and a `301` or `302` of a `POST`, go on as a `GET`.
        if (response.status === 303 || ((response.status === 301 || response.status === 302) && method.toUpperCase() === "POST")) {
          method = "GET";
          body = undefined;
        }
        // To another origin, only headers that carry no credential go on: a list of those
        // kept, not of those dropped, since a key put there as text travels in a header of
        // any name (`x-api-key`, `api-key`), and nothing says which (the security audit of
        // Phase 4, 4-5). `auth:`'s stays behind too (decision 0100).
        if (next.origin !== at.origin) {
          const keptNames = [];
          const keptValues = [];
          for (let i = 0; i < headerNames.length; i++) {
            if (!REDIRECT_KEEPS.has(String(headerNames[i]).toLowerCase())) continue;
            keptNames.push(headerNames[i]);
            keptValues.push(headerValues[i]);
          }
          headerNames = keptNames;
          headerValues = keptValues;
          auth = [];
        }
        try {
          await response.body?.cancel();
        } catch {}
        at = next;
        continue;
      }
      if (named) {
        // Its key would go unseen in a part, or in a coding nobody undid.
        const coding = (response.headers.get("content-encoding") ?? "").trim().toLowerCase();
        const why = response.status === 206 ? PARTS(at) : ["", "identity", "gzip", ...(IN_WORKERD ? [] : ["br", "deflate"])].includes(coding) ? null : `\`${at.host}\` answered in the coding \`${coding}\`, in which a secret it repeats can't be found`;
        if (why !== null) {
          controller.abort();
          // Not turned away, as every other is: the host has had the request.
          throw Object.assign(fail("Refused", why), { sent: true });
        }
      }
      refresh();
      return { response, controller, hide, refresh, timedOut: () => timedOut, settle: () => clearTimeout(timer) };
    }
  } catch (e) {
    clearTimeout(timer);
    throw e;
  }
}

// A response's status and headers, as two lists.
function httpHeaders({ response, hide }) {
  const names = [];
  const values = [];
  const inNames = lowered(hide);
  response.headers.forEach((value, name) => {
    // How long the answer was says how long a key taken out of it is; and compressed, how
    // alike its parts are, a key among them.
    if (hide.size > 0 && (name === "content-length" || name === "content-range")) return;
    names.push(hideText(name, inNames));
    values.push(hideText(value, hide));
  });
  return { names, values };
}

// @region http-send: left out where only `cairn:llm` sends requests.
async function httpSend(policy, method, url, names, values, auth, body, raw, contentType, timeoutMs, maxBytes, maxRedirects, signal) {
  // Whose request it is, read before anything waits (decision 0087).
  const ctx = calling;
  const said = httpCall(method, url);
  return policy.call(said, signal, () => httpGet(policy, method, url, names, values, auth, body, raw, contentType, timeoutMs, maxBytes, maxRedirects, signal, ctx, said));
}
// @end http-send

async function httpGet(policy, method, url, names, values, auth, body, raw, contentType, timeoutMs, maxBytes, maxRedirects, signal, ctx, said) {
  const fail = httpFail;
  const reached = await httpReach(policy, method, url, names, values, auth, body, raw, contentType, timeoutMs, maxRedirects, signal, ctx, said);
  const { response, controller, hide, timedOut, settle } = reached;
  try {
    // The body, up to the limit and no further.
    const limit = Number(maxBytes);
    const chunks = [];
    let total = 0;
    try {
      const raw = response.body?.getReader();
      const reader = policy.hiding.secrets.size === 0 ? raw : hideReader(raw, hide, { whole: true, heard: reached.refresh });
      for (; reader; ) {
        const { done, value } = await reader.read();
        if (done) break;
        total += value.length;
        if (total > limit) {
          controller.abort();
          throw fail("TooLarge", "");
        }
        chunks.push(value);
      }
    } catch (e) {
      if (e instanceof Error && e.name === "TooLarge") throw e;
      if (timedOut()) throw fail("TimedOut", "");
      throw fail("Unreachable", "the response ended early");
    }
    const bytes = new Uint8Array(total);
    let offset = 0;
    for (const c of chunks) {
      bytes.set(c, offset);
      offset += c.length;
    }
    const head = httpHeaders(reached);
    // Text when it says it is, or says nothing, and is UTF-8; anything else stays bytes,
    // which `Text()` reads forgivingly and `Bytes()` gives as they are (decision 0082).
    const type = response.headers.get("content-type");
    let text = null;
    if (type === null || HTTP_TEXT.test(type.trim())) {
      try {
        text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes);
      } catch {}
    }
    return { Code: response.status, HeaderNames: head.names, HeaderValues: head.values, Content: text ?? "", Raw: text === null ? bytes : undefined };
  } finally {
    settle();
  }
}

// @region http-program: left out where only `cairn:llm` sends requests.
// Streamed answers read as they arrive (decision 0083). `Http.Stream` is given its answer's
// head and a number; its body is read here a piece at a time, as bytes or as text, by
// whichever is asked first, the other finding it ended. Each read waits at most `idle` for a next piece.
// What reads it holds it (`hold`), from its start until it ends however it ends, a loop
// left at a `yield` among them: then the request is ended. An answer nobody has started
// to read within `idle` is ended too.
const HTTP_STREAMS = new Map();
let httpStreamCount = 0;
const httpClose = (id, how = "stopped") => {
  const s = HTTP_STREAMS.get(id);
  if (!s) return;
  HTTP_STREAMS.delete(id);
  s.over(how);
  s.ended = true;
  clearTimeout(s.unread);
  s.reached.controller.abort();
};

async function httpStream(policy, method, url, names, values, auth, body, raw, contentType, timeoutMs, idleMs, maxRedirects, signal) {
  const ctx = calling;
  const said = httpCall(method, url);
  // One line for the whole of it, which is over when its answer is.
  const over = policy.began(said);
  let reached;
  try {
    reached = await httpReach(policy, method, url, names, values, auth, body, raw, contentType, timeoutMs, maxRedirects, signal, ctx, said);
  } catch (e) {
    over(signal.aborted ? "stopped" : e.name);
    throw e;
  }
  // The head has come: from here the limit is on each wait for more.
  reached.settle();
  const id = `${++httpStreamCount}`;
  const unread = setTimeout(() => httpClose(id), Number(idleMs));
  const s = { reached, reader: null, heard: () => {}, mode: null, idle: Number(idleMs), decoder: null, ended: false, unread, over };
  // @region http-tape-idle: left out with the http-tape region.
  // All of it is there: no wait is the service's.
  if (policy.tape !== undefined) {
    clearTimeout(unread);
    s.idle = null;
  }
  // @end http-tape-idle
  const own = reached.response.body?.getReader() ?? null;
  const heard = () => {
    reached.refresh();
    s.heard();
  };
  const events = /^text\/event-stream\b/i.test((reached.response.headers.get("content-type") ?? "").trim());
  s.reader = policy.hiding.secrets.size === 0 ? own : hideReader(own, reached.hide, { events, heard });
  HTTP_STREAMS.set(id, s);
  const head = httpHeaders(reached);
  return [`${reached.response.status}`, id, ...head.names.flatMap((name, i) => [name, head.values[i]])];
}

async function httpRead(id, text, signal) {
  const s = HTTP_STREAMS.get(id);
  const mode = text ? "text" : "bytes";
  if (!s) return undefined;
  clearTimeout(s.unread);
  s.mode ??= mode;
  if (s.reader === null) return httpClose(id, "ok");
  if (s.mode !== mode || s.ended) return undefined;
  const stop = () => httpClose(id);
  if (signal.aborted) return stop();
  signal.addEventListener("abort", stop, { once: true });
  try {
    for (;;) {
      let timer;
      let idled = false;
      // What comes may be held back a while, for a key it could be the start of: the wait is
      // for the service, so each piece starts it again.
      const idle = new Promise((resolve) => {
        s.heard = () => {
          clearTimeout(timer);
          if (s.idle !== null) timer = setTimeout(() => resolve((idled = true)), s.idle);
        };
        s.heard();
      });
      let got;
      try {
        got = await Promise.race([s.reader.read(), idle]);
      } catch {
        httpClose(id, signal.aborted ? "stopped" : "Unreachable");
        throw httpFail("Unreachable", "the response ended early");
      } finally {
        s.heard = () => {};
        clearTimeout(timer);
      }
      if (idled) {
        httpClose(id, "TimedOut");
        throw httpFail("TimedOut", "");
      }
      if (got.done) {
        s.ended = true;
        HTTP_STREAMS.delete(id);
        clearTimeout(s.unread);
        let rest = "";
        try {
          if (text) rest = s.decoder?.decode() ?? "";
        } catch {
          s.over("Decode");
          throw httpFail("Decode", "");
        }
        s.over("ok");
        return rest === "" ? undefined : rest;
      }
      if (got.value.length === 0) continue;
      if (!text) return got.value;
      s.decoder ??= new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
      let piece;
      try {
        piece = s.decoder.decode(got.value, { stream: true });
      } catch {
        httpClose(id, "Decode");
        throw httpFail("Decode", "");
      }
      if (piece !== "") return piece;
    }
  } finally {
    signal.removeEventListener("abort", stop);
  }
}
const OWN_HTTP = {
  __proto__: null,
  needs: "Net",
  exports: (hooks) => {
    const over = (policy) => ({
      __proto__: null,
      send: told(policy, (...given) => httpSend(policy, ...given)),
      stream: told(policy, (...given) => httpStream(policy, ...given)),
      chunk: told(policy, (id, signal) => httpRead(id, false, signal)),
      hold: (id, signal) =>
        new Promise(() => {
          clearTimeout(HTTP_STREAMS.get(id)?.unread);
          signal.addEventListener("abort", () => httpClose(id), { once: true });
        }),
      text: told(policy, (id, signal) => httpRead(id, true, signal)),
    });
    const policy = netPolicy(hooks);
    const own = over(policy);
    // @region limits-http: left out with the limits region.
    // Every hop of a request is held to it, so it is told to what sends one.
    own[HELD] = (limit) => over({ ...policy, held: limit });
    // @end limits-http
    return own;
  },
};
// @end http-program
// @end http

// @region serve: left out of a module that binds none of `cairn:serve` (`loader_js_for`).
// `Http.Serve` (decisions 0072 and 0078). A program serves by running up to its
// `Http.Serve`, which asks here for one request at a time and answers it. Each request in
// flight has an instance of the program to itself, so a panic ends its own request and no
// other: the instances come from a pool, a request that finds none free waits in a
// bounded queue, and past the queue it is told to come back. What a request must be
// before a handler sees it is checked here, and so is what goes out with a response.
// The pool's and the queue's sizes, from decision 0064's benchmark (bench/serve/README.md).
// An instance is a place for one request in flight, made when it is first needed and kept:
// about 110 KB at rest and 0.6 ms to make, measured, so a full pool of 256 adds some
// 30 MB, and a process with all 256 in flight held about 160 MB. A queue as long as the
// pool makes a request that waits for a place wait about as long again as one takes;
// behind a pool of 16, a queue of 256 had them waiting sixteen times that.
// A streamed answer (decision 0083): a reader that takes nothing for `stall` milliseconds is
// given up on, and events get a comment line after `quiet` milliseconds of nothing sent.
// A stop lets the requests in flight finish for `drain` milliseconds (decision 0084).
// The bodies still arriving hold at most `bodies` bytes between them, 64 of the largest, and
// each has `arrive` milliseconds to arrive in: 1 MiB does at 9 KB a second. Without the
// first, callers who send all of a body but its end hold a megabyte each for as long as they
// like (the security review of 23 December 2026).
const SERVE_DEFAULTS = { __proto__: null, instances: 256, queue: 256, maxBody: 1048576, maxHeaders: 100, stall: 30000, quiet: 15000, drain: 10000, bodies: 67108864, arrive: 120000 };

// Where a streamed answer's items go, on Node's own server: an item is taken when Node has
// it below its buffer's mark, or when the buffer has drained; `false` once the reader has
// gone. `ping` sends what isn't an item (an events comment line), and asks nothing back.
function nodeSink(res) {
  return {
    write: (bytes) =>
      new Promise((resolve) => {
        if (res.destroyed || res.writableEnded) return resolve(false);
        if (res.write(bytes)) return resolve(true);
        const drained = () => {
          res.off("close", closed);
          resolve(true);
        };
        const closed = () => {
          res.off("drain", drained);
          resolve(false);
        };
        res.once("drain", drained);
        res.once("close", closed);
      }),
    ping: (bytes) => {
      if (!res.destroyed && !res.writableEnded) res.write(bytes);
    },
    end: () => res.end(),
    // Cut, never ended: a reader of an answer that failed halfway sees a failure, not a
    // short answer that looks whole.
    abort: () => res.destroy(),
  };
}

// The same for a host that wants a `Response` (Deno, Bun, a worker): a body that is
// pulled, so an item is taken when the reader asks for the next.
function webSink() {
  let controller;
  let taken = null;
  let cancelled = false;
  const sink = {
    left: null,
    body: new ReadableStream(
      {
        start(c) {
          controller = c;
        },
        pull() {
          const t = taken;
          taken = null;
          t?.(true);
        },
        cancel() {
          cancelled = true;
          const t = taken;
          taken = null;
          t?.(false);
          sink.left?.();
        },
      },
      { highWaterMark: 0 },
    ),
    write: (bytes) => {
      if (cancelled) return Promise.resolve(false);
      controller.enqueue(bytes);
      return new Promise((resolve) => (taken = resolve));
    },
    ping: (bytes) => {
      if (!cancelled) controller.enqueue(bytes);
    },
    end: () => {
      if (cancelled) return;
      try {
        controller.close();
      } catch {}
    },
    abort: () => {
      if (cancelled) return;
      cancelled = true;
      try {
        // A short reason and no stack: the host prints it, and the log record has the rest.
        controller.error("a streamed answer was cut off: its log record says why");
      } catch {}
    },
  };
  return sink;
}

// A request's body as it arrives, in one buffer that doubles, so that a body sent a byte at a
// time takes no more memory than one that comes at once. What it takes counts against `room`,
// which every body still arriving at a server shares. `add` says no when there is no room.
class Arriving {
  constructor(room) {
    this.room = room;
    this.size = 0;
    this.taken = 0;
    this.held = null;
  }
  take(bytes) {
    if (this.room.held + bytes > this.room.most) return false;
    this.room.held += bytes;
    this.taken += bytes;
    return true;
  }
  add(chunk) {
    const size = this.size + chunk.length;
    if (this.held === null) {
      // Nearly every body is one piece, which is kept as it came.
      if (!this.take(size)) return false;
      this.held = chunk;
    } else {
      if (size > this.held.length) {
        const more = Math.max(size, 2 * this.held.length);
        if (!this.take(more)) return false;
        const grown = new Uint8Array(more);
        grown.set(this.held);
        this.room.held -= this.held.length;
        this.taken -= this.held.length;
        this.held = grown;
      }
      this.held.set(chunk, this.size);
    }
    this.size = size;
    return true;
  }
  // The body, or what has come of it, and no longer counted.
  done() {
    const bytes = this.held === null ? new Uint8Array(0) : this.held.subarray(0, this.size);
    this.drop();
    return bytes;
  }
  drop() {
    this.room.held -= this.taken;
    this.taken = 0;
    this.held = null;
  }
}
// What reading a body gives besides the body: `null` for one too large, `undefined` for one
// that didn't arrive whole or isn't the text it says, and these.
const NO_ROOM = Symbol("no room");
const TOO_SLOW = Symbol("too slow");

// A sink for a streamed answer that has no body (`HEAD`, `204`): nothing is sent.
const NO_BODY = { __proto__: null, write: () => Promise.resolve(false), ping() {}, end() {}, abort() {}, left: null };
// A request body sent as text, which must be UTF-8 or it is refused before the handler:
// any `text/` type, JSON, and a URL-encoded form, or no type at all. Anything else comes to
// the handler as bytes (decision 0082), a `multipart/form-data` body among them.
const SERVE_TEXT = /^(text\/[^;]*|application\/(json|x-www-form-urlencoded)|application\/[a-z0-9.!#$&^_-]+\+json)$/;
const sentAsText = (type) => {
  const media = type.split(";")[0].trim().toLowerCase();
  return media === "" || SERVE_TEXT.test(media);
};
// What a browser sends from another site without asking first (a "simple" request).
const SIMPLE_TYPES = new Set(["application/x-www-form-urlencoded", "multipart/form-data", "text/plain"]);
// Headers a browser or a proxy writes itself. None says a request was written on purpose.
const NOT_ON_PURPOSE = new Set([
  "accept", "accept-charset", "accept-encoding", "accept-language", "cache-control", "connection", "content-language",
  "content-length", "content-type", "cookie", "date", "dnt", "expect", "forwarded", "host", "keep-alive", "origin",
  "pragma", "priority", "range", "referer", "te", "trailer", "transfer-encoding", "true-client-ip", "upgrade",
  "upgrade-insecure-requests", "user-agent", "via", "traceparent", "tracestate",
]);
const NOT_ON_PURPOSE_STARTS = ["sec-", "proxy-", "x-forwarded-", "x-real-", "x-request-", "x-amz", "x-envoy-", "x-cloud-", "x-vercel-", "cf-", "cdn-", "fly-"];
// What the host writes on a response itself, whatever the handler set.
// The headers that say how a connection or a message is framed are among them: Node ends a
// `HEAD` that names a `Trailer` with an error (the security review of 23 December 2026).
const HOSTS_OWN = new Set(["cache-control", "vary", "connection", "content-length", "expect", "keep-alive", "proxy-connection", "te", "trailer", "transfer-encoding", "upgrade"]);
// A header's name is a token (RFC 9110): letters, digits and `!#$%&'*+-.^_|~` with the
// backtick, written here by their numbers so that no line of this file opens a string.
const HEADER_NAME = /^[!#$%&\x27*+\-.^_\x60|~0-9A-Za-z]+$/;
const HEADER_VALUE = /^[\t\x20-\x7e\x80-\xff]*$/;

// Whether a request that changes something was written on purpose (decision 0072). A
// page on another site can make a visitor's browser send a `POST` with the visitor's
// cookies, unasked, as long as it looks like a form: no header of the page's own, and no
// `Content-Type` or a form's. Anything else a browser asks about first (a preflight),
// which a program that doesn't answer one refuses. So such a `POST` is refused here.
function onPurpose(method, headers) {
  if (method !== "POST") return true;
  let type = "";
  for (const [name, value] of headers) {
    if (name === "content-type") type = value.split(";")[0].trim().toLowerCase();
    // A browser sends credentials it remembers, as it sends cookies: `Basic`, and `Digest`,
    // `Negotiate` and `NTLM` too (the security audit of Phase 4, 4-8). Only a scheme a
    // page has to write itself, a `Bearer` token, says the request was sent on purpose.
    else if (name === "authorization") {
      if (!/^(basic|digest|negotiate|ntlm)\s/i.test(value)) return true;
    } else if (!NOT_ON_PURPOSE.has(name) && !NOT_ON_PURPOSE_STARTS.some((start) => name.startsWith(start))) return true;
  }
  return type !== "" && !SIMPLE_TYPES.has(type);
}

// Whether a request comes from a page on another site, by what a browser says and a page
// can't: `Sec-Fetch-Site`, and where there is none, an `Origin` that isn't the request's own
// `host`. A tool or a webhook sends neither. `Origin: null` is a page the browser won't name:
// one in a sandboxed frame, which any site can make. `own` says the origin has been held to
// the server's names already (`misdirected`), which a proxy in front makes other than the
// `Host`.
function fromElsewhere(headers, host, own) {
  let site = "";
  let origin = "";
  const names = new Set([host]);
  for (const [name, value] of headers) {
    if (name === "sec-fetch-site") site = value.trim().toLowerCase();
    else if (name === "origin") origin = value.trim().toLowerCase();
    // What a proxy in front was asked for, where it asks us by another name. A page can't
    // send this without the browser asking first.
    else if (name === "host" || name === "x-forwarded-host") names.add(value.split(",")[0].trim().toLowerCase());
  }
  if (own && origin !== "" && origin !== "null") return false;
  if (site === "cross-site") return true;
  if (site === "same-origin" || site === "same-site" || site === "none" || origin === "") return false;
  let from;
  try {
    from = new URL(origin);
  } catch {
    return true;
  }
  const port = from.port === "" ? (from.protocol === "https:" ? ":443" : ":80") : "";
  return !names.has(from.host) && !names.has(from.host + port);
}

// Whether a `POST` has the type of a form, or none: what a page on another site can send
// without the browser asking first. Any other type is asked about, whatever headers it has.
function likeAForm(method, headers) {
  if (method !== "POST") return false;
  for (const [name, value] of headers) {
    if (name !== "content-type") continue;
    const type = value.split(";")[0].trim().toLowerCase();
    return type === "" || SIMPLE_TYPES.has(type);
  }
  return true;
}

function loopback(hostname) {
  return hostname === "localhost" || hostname === "::1" || hostname === "[::1]" || /^127(\.\d{1,3}){3}$/.test(hostname);
}

// Whether a request's `Host` (or an `Origin`'s host) names the server the loader listens
// as, `guard` (the security audit of Phase 4, 4-2). A server on this machine alone is
// still reached by any page its user visits whose name is made to point here (DNS
// rebinding): the browser then calls the page and the server one origin, and sends the
// page's name as `Host`. So only this machine's own names are answered, at the port it
// listens on: 127.0.0.1 and the rest of `127.0.0.0/8`, `[::1]`, `localhost` and names
// under `.localhost`, which browsers keep on this machine, whatever DNS says. A name a
// proxy in front sends is answered when the host lists it (`serve.hosts`, `CAIRN_HOSTS`).
function hostNamed(guard, given) {
  const value = String(given).trim().toLowerCase();
  let name = value;
  let port = "80";
  if (value.startsWith("[")) {
    const end = value.indexOf("]");
    if (end < 0) return false;
    name = value.slice(0, end + 1);
    if (value.length > end + 1) {
      if (value[end + 1] !== ":") return false;
      port = value.slice(end + 2);
    }
  } else {
    const at = value.lastIndexOf(":");
    if (at >= 0) {
      name = value.slice(0, at);
      port = value.slice(at + 1);
    }
  }
  if (name === "" || !/^\d{1,5}$/.test(port)) return false;
  if (guard.listed.has(name)) return true;
  const ours = loopback(name) || name.endsWith(".localhost") || name === guard.hostname;
  return ours && Number(port) === guard.port;
}

// Why the loader, listening itself, won't answer a request: its `Host` isn't one of the
// server's names, or it changes something and comes from a page whose origin isn't.
function misdirected(guard, method, headers) {
  if (guard.port === null) return "a request that came before the server knew its own port";
  let host = null;
  let origin = null;
  for (const [name, value] of headers) {
    if (name === "host") host = value;
    else if (name === "origin") origin = value;
  }
  if (host !== null && !hostNamed(guard, host)) {
    return "a request for another host's name: this server answers only to this machine's own names (and those `CAIRN_HOSTS` lists)";
  }
  if (origin !== null && method !== "GET" && method !== "HEAD" && method !== "OPTIONS") {
    let named = false;
    try {
      const url = new URL(origin);
      named = (url.protocol === "http:" || url.protocol === "https:") && hostNamed(guard, url.port === "" ? `${url.hostname}:${url.protocol === "https:" ? 443 : 80}` : url.host);
    } catch {
      named = false;
    }
    if (!named) return "a request that changes something, sent from a page whose origin isn't this server's";
  }
  return null;
}

// Listens on this host: `answer` takes a request's method, path, headers (lower-case
// names, each once), how many header lines there were and a way to read the body up to a
// size, and gives `{ status, headers, body }`.
async function serveListen(hostname, port, answer, web, failed, room, arriveMs) {
  if (HOST === "deno") {
    // Neither Deno nor Bun lets a host say how long a request's headers may take. How long
    // its body may is held where it is read (`web`).
    const server = Deno.serve({ hostname, port, onListen() {} }, web);
    // Deno's shutdown takes no new connection and lets those answering finish.
    return { port: server.addr.port, close: () => server.shutdown(), closeAll() {} };
  }
  if (HOST === "bun") {
    const server = Bun.serve({ hostname, port, fetch: web });
    // Bun's `stop()` lets those answering finish; `stop(true)` ends them.
    return { port: server.port, close: () => server.stop(), closeAll: () => void setTimeout(() => server.stop(true), 250).unref?.() };
  }
  if (!isNode) throw new CairnHostError("this host can't listen for requests: it serves by calling `serve.handle(request)`");
  const http = await import("node:http");
  const strict = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
  // The body's bytes as text, or a throw for bytes that aren't UTF-8. Node's own check and
  // its own decoding take two thirds of what the decoder does, and a body nearly always
  // comes as one piece, which needs no joining.
  const { isUtf8 } = await import("node:buffer");
  const text = (bytes) => {
    if (typeof isUtf8 !== "function") return strict.decode(bytes);
    if (!isUtf8(bytes)) throw new TypeError("not UTF-8");
    return Buffer.from(bytes.buffer, bytes.byteOffset, bytes.length).toString("utf8");
  };
  // Node ends a request that hasn't all arrived in time with a `408`, looking every
  // `connectionsCheckingInterval`: 5 minutes and 30 seconds unless it is told.
  const limits = {
    requestTimeout: arriveMs,
    headersTimeout: Math.min(20000, arriveMs),
    connectionsCheckingInterval: Math.min(5000, arriveMs),
  };
  const server = http.createServer(limits, (req, res) => {
    const headers = [];
    for (const name in req.headers) {
      const value = req.headers[name];
      headers.push([name, Array.isArray(value) ? value.join(", ") : value]);
    }
    // A body past the limit is refused as soon as that is known, and what is still
    // arriving is dropped as it comes, so the caller can read the refusal; one that keeps
    // coming loses its connection.
    const read = (max, asBytes) =>
      new Promise((resolve) => {
        const body = new Arriving(room);
        let size = 0;
        let refused = false;
        const refuse = (why) => {
          refused = true;
          body.drop();
          resolve(why);
        };
        if (Number(req.headers["content-length"]) > max) refuse(null);
        req.on("data", (chunk) => {
          size += chunk.length;
          if (!refused && size > max) refuse(null);
          else if (!refused && !body.add(chunk)) refuse(NO_ROOM);
          if (size > 8 * max) req.socket.destroy();
        });
        req.on("end", () => {
          if (refused) return;
          const bytes = body.done();
          if (asBytes) return resolve(bytes);
          try {
            resolve(text(bytes));
          } catch {
            resolve(undefined);
          }
        });
        req.on("error", () => refuse(undefined));
        req.on("close", () => refuse(undefined));
      });
    const send = (a) => {
      const flat = [];
      for (const [name, value] of a.headers) flat.push(name, value);
      res.writeHead(a.status, flat);
      if (a.stream) {
        if (a.bodiless) {
          res.end();
          a.stream.attach({ ...NO_BODY });
          return;
        }
        // Sent at once, so the reader has the head before the first item.
        res.flushHeaders();
        const sink = nodeSink(res);
        res.on("close", () => {
          if (!res.writableFinished) sink.left?.();
        });
        a.stream.attach(sink);
        // A reader who left while the handler was still working gave its `close` before
        // anyone listened for it.
        if (res.destroyed || res.socket?.destroyed) sink.left?.();
        return;
      }
      res.end(req.method === "HEAD" ? undefined : a.body);
    };
    // Whatever goes wrong in sending an answer is this request's own: an error that nothing
    // caught here would end the process, and every other request with it.
    const lost = (error, a) => {
      // A caller who left before the answer is no failure: there is nobody to send it to.
      const left = res.destroyed || !res.socket || res.socket.destroyed;
      const instead = failed(error, a, left ? null : `${req.method} ${req.url.split("?")[0]}`);
      try {
        if (!res.headersSent && !res.destroyed) return send(instead);
      } catch {}
      res.destroy();
    };
    res.on("error", (error) => lost(error));
    answer(req.method, req.url, headers, req.rawHeaders.length >> 1, read, true).then(
      (a) => {
        try {
          send(a);
        } catch (error) {
          lost(error, a);
        }
      },
      (error) => lost(error),
    );
  });
  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(port, hostname, resolve);
  });
  return {
    port: server.address().port,
    // No new connection is taken, and one with nothing in flight is closed; those
    // answering are let finish (decision 0084). When the stop is over, what is left has a
    // moment to carry its answer away.
    close: () => {
      server.close();
      server.closeIdleConnections?.();
    },
    closeAll: () => {
      // The last answer may still be on its way out: its connection is idle a turn later.
      setImmediate(() => server.closeIdleConnections?.());
      setTimeout(() => server.closeAllConnections?.(), 250).unref?.();
    },
  };
}

// One server for a program, shared by every instance of it. `spawn` makes one more
// instance and runs it; `emit` writes a log record.
// A request's trace (decision 0087): from its `traceparent` when there is one, and one
// only, of version `00`, in lowercase hex, its ids not all zeros; otherwise a new one.
const TRACEPARENT = /^00-([0-9a-f]{32})-([0-9a-f]{16})-([0-9a-f]{2})$/;
function traceFrom(headers) {
  let given = null;
  for (const [name, value] of headers) {
    if (name !== "traceparent") continue;
    if (given !== null) return rootOf(randomHex(16));
    given = String(value).trim();
  }
  const m = given === null ? null : TRACEPARENT.exec(given);
  if (m && !/^0+$/.test(m[1]) && !/^0+$/.test(m[2])) return rootOf(m[1], m[2], (parseInt(m[3], 16) & 1) === 1);
  return rootOf(randomHex(16));
}

function makeServer(options, spawn, emit, panicLog) {
  const config = { __proto__: null, ...options.serve };
  onlyThese("`serve`", config, ["listen", "hosts", "fresh", ...Object.keys(SERVE_DEFAULTS)], ["lines"]);
  const sized = (name) => {
    const n = config[name] ?? SERVE_DEFAULTS[name];
    if (!isInteger(n) || n < 1) throw new CairnHostError(`\`serve.${name}\` is a whole number, 1 or more`);
    return n;
  };
  const maxInstances = sized("instances");
  const maxQueue = sized("queue");
  const maxBody = sized("maxBody");
  const maxHeaders = sized("maxHeaders");
  const stallMs = sized("stall");
  const quietMs = sized("quiet");
  const drainMs = sized("drain");
  const arriveMs = sized("arrive");
  const room = { __proto__: null, held: 0, most: sized("bodies") };
  const encoder = new TextEncoder();
  // A worker (Cloudflare's, a browser's) ends what one request started when that request
  // is over, and won't let another request wake it: an instance left waiting there for
  // its next request would never answer it. So in a worker each request has an instance
  // made for it: after its one request its `Http.Serve` returns, the rest of the program
  // runs, and the answer goes out when it has finished, so nothing of it outlives the
  // request. (An instance left paused is never freed.) Anywhere else an instance answers
  // one request after another. `serve.fresh` says which, where the host knows better.
  const fresh = typeof config.fresh === "boolean" ? config.fresh : HOST === "web" || IN_WORKERD;
  const seats = new Set();
  // Instances waiting for a request, and requests waiting for an instance.
  const idle = [];
  const queue = [];
  let count = 0;
  let stopped = false;
  let failure = null;
  let listener = null;
  let opening = false;
  // The names the server answers to while the loader listens itself (`hostNamed`), and
  // `null` while a host hands it requests (`serve.handle`), whose platform has decided.
  let guard = null;
  // Instances the server is starting: those not made yet, and (`soon`) those made or not
  // that haven't asked for their first request. And how many in a row ended without ever
  // asking: a program that can't reach its `Http.Serve` isn't started again for every
  // request.
  let unmade = 0;
  let unasked = 0;
  let barren = 0;
  const soon = () => unmade + unasked;
  // Why the last instance that never served didn't, as the log was told it.
  let unable = null;
  let finish;
  const finished = new Promise((resolve) => (finish = resolve));
  let heard;
  const listening = new Promise((resolve) => (heard = resolve));
  // Under which a panic is logged, and which its response carries: nothing else of it.
  const stamp = Array.from(crypto.getRandomValues(new Uint8Array(4)), (b) => b.toString(16).padStart(2, "0")).join("");

  const plain = (status, error, why, extra = []) => ({
    status,
    headers: [["content-type", "application/json"], ["cache-control", "no-store"], ...extra],
    body: JSON.stringify(why === undefined ? { error } : { error, why }),
  });
  // What went wrong inside is in the log, under the id this carries, and nowhere else.
  const internal = (id) => ({
    status: 500,
    headers: [["content-type", "application/json"], ["cache-control", "no-store"], ["x-request-id", id]],
    body: JSON.stringify({ error: "internal", requestId: id }),
  });
  // An answer `a` that couldn't be sent, and what is sent instead where nothing has been. A
  // streamed one's producer is told, or it would wait for a reader for ever. `what` is
  // `null` where there is nothing to log.
  const failed = (error, a, what) => {
    const id = a?.id ?? `${stamp}-${++count}`;
    a?.stream?.attach({ ...NO_BODY });
    a?.stream?.abort("failed");
    if (what === null) return internal(id);
    try {
      emit("ERROR", "Std.Http", "http.response.failed", `the answer to ${what} couldn't be sent: ${error?.message ?? error}`, [["http.request.id", id], ["error.kind", "Host"]]);
    } catch {}
    return internal(id);
  };

  // A handler's answer as it goes out (chapter 7): `no-store` unless it was declared
  // public and the handler asked for nothing that says who is calling, and `Vary` from
  // the headers the handler asked for.
  const made = (a, id) => {
    let status = a.status;
    if (!Number.isInteger(status) || status < 200 || status > 599) {
      emit("ERROR", "Std.Http", "http.response.refused", `a handler answered with the status ${status}, which isn't one`, [["http.request.id", id]]);
      return { ...internal(id), refused: true };
    }
    const events = a.stream?.kind === "events";
    const headers = [];
    let type = a.contentType;
    for (let i = 0; i < a.names.length; i++) {
      const name = a.names[i].toLowerCase();
      // A name or a value that would start another header or another response is dropped.
      if (!HEADER_NAME.test(name) || !HEADER_VALUE.test(a.values[i]) || HOSTS_OWN.has(name)) continue;
      if (name === "content-type") type = a.values[i];
      else headers.push([name, a.values[i]]);
    }
    const bodiless = status === 204 || status === 205 || status === 304;
    if (type !== "" && !bodiless && HEADER_VALUE.test(type)) headers.push(["content-type", type]);
    const personal = a.seen.includes("authorization") || a.seen.includes("cookie");
    if (a.maxAge >= 0 && personal) {
      emit("WARN", "Std.Http", "http.response.not_public", "a response declared `Public` was sent `no-store`: its handler asked for `Authorization` or `Cookie`", [["http.request.id", id]]);
    }
    headers.push(["cache-control", a.maxAge >= 0 && !personal && !events ? `public, max-age=${Math.floor(a.maxAge)}` : "no-store"]);
    // The commonest proxy holds a response back until it has all of it, unless told.
    if (events) headers.push(["x-accel-buffering", "no"]);
    const vary = a.seen.filter((name) => HEADER_NAME.test(name) && name !== "host").sort();
    if (vary.length > 0) headers.push(["vary", vary.join(", ")]);
    return { status, headers, body: bodiless ? "" : a.content };
  };

  // An instance the server started never served: said once for each reason until one does,
  // or a request waiting on a program that can't start would fill the log with it.
  const unstarted = (error) => {
    const why = String(error?.message ?? error);
    if (why === unable) return;
    unable = why;
    try {
      emit("ERROR", "Std.Http", "http.instance.failed", why, [["error.kind", asPanic(error) ? "Panic" : "Host"]]);
    } catch {
      // What the host's log throws doesn't change what the server does next.
    }
  };

  // Starts as many instances as there are requests waiting, up to the pool's size.
  const grow = () => {
    while (!stopped && soon() < queue.length && seats.size + unmade < maxInstances) {
      if (barren >= 3) {
        // The program ends, or panics, before it serves: nothing will ever take these.
        for (const job of queue.splice(0)) job.resolve({ gone: true });
        return;
      }
      // An instance the host made and never ran (an edge worker's first) before a new one.
      const unrun = [...seats].find((seat) => !seat.entered && !seat.awaited && seat.enter);
      let run;
      if (unrun) {
        unrun.awaited = true;
        unasked++;
        run = unrun.enter();
      } else {
        unmade++;
        const asked = { __proto__: null, seat: null };
        run = spawn(asked).then(
          (made) => made.call("main"),
          (error) => {
            // It couldn't be made at all (the host is out of memory, say): the requests
            // counting on it are counted again.
            if (asked.seat) asked.seat.died(error);
            else {
              unmade = Math.max(0, unmade - 1);
              barren++;
            }
            unstarted(error);
            grow();
          },
        );
      }
      // How it ends is the instance's own to say (`closed`, `died`).
      Promise.resolve(run).catch(() => {});
    }
  };

  // A request's record is written when its answer has gone, where the loader is the one
  // listening and so knows it has: writing it first kept every caller waiting 17 µs for
  // a line it never sees (decision 0079's benchmark). A host that calls `serve.handle`
  // has the record by the time it has the answer, as before, and so does a server that
  // is stopping, which may not be there afterwards.
  const unwritten = [];
  const written = () => {
    // Each is tried: a sink that throws on one loses that one, not the rest. The first
    // thing thrown is thrown on, as it was when a record was written in its request.
    let failed = null;
    for (const record of unwritten.splice(0)) {
      try {
        emit(...record);
      } catch (e) {
        failed ??= { thrown: e };
      }
    }
    if (failed) throw failed.thrown;
  };
  const record = (after, ...given) => {
    if (!after || stopped || typeof setImmediate !== "function") return emit(...given);
    unwritten.push(given);
    if (unwritten.length === 1) setImmediate(written);
  };

  const answer = async (method, url, headers, lines, read, listened = false, host = "") => {
    const began = performance.now();
    const id = `${stamp}-${++count}`;
    method = String(method).toUpperCase();
    const path = url.split("?")[0].split("#")[0];
    // Its trace: the caller's, from a valid `traceparent`, or a new one; and its own span
    // (decision 0087). The request id stays the server's.
    const root = traceFrom(headers);
    define(root, "request", id);
    const done = (a, more = []) => {
      const ms = Math.round((performance.now() - began) * 1000) / 1000;
      // An answer of 5xx carries what led to it (decision 0075).
      const crumbs = blank(a.status >= 500 ? root.crumbs.length : 0);
      for (let i = 0; i < crumbs.length; i++) crumbs[i] = root.crumbs[i];
      const attrs = blank(0);
      addPair(attrs, "http.request.method", method);
      addPair(attrs, "url.path", path);
      addPair(attrs, "http.response.status_code", a.status);
      addPair(attrs, "duration_ms", ms);
      addPair(attrs, "http.request.id", id);
      if (root.parent !== null) addPair(attrs, "parent_span_id", root.parent);
      if (crumbs.length > 0) addPair(attrs, "cairn.crumbs", crumbs);
      for (let i = 0; i < more.length; i++) addPair(attrs, more[i][0], more[i][1]);
      if (root.tool) addPair(attrs, "gen_ai.tool.name", root.tool.name);
      a.id = id;
      record(listened, a.status >= 500 ? "ERROR" : "INFO", "Std.Http", "http.request", `${method} ${path} ${a.status}`, attrs, root);
      return a;
    };
    if (stopped) return done(plain(503, "stopping", undefined, [["retry-after", "1"]]));
    if (guard !== null) {
      const why = misdirected(guard, method, headers);
      if (why !== null) return done(plain(421, "refused", why));
    }
    if (lines > maxHeaders) return done(plain(431, "refused", `more than ${maxHeaders} headers`));
    // A page on another site first, by what the browser says of it: a header a proxy added
    // on the way isn't the page's own, and no list of those is whole (the security review of
    // 23 December 2026). Then whatever a page could have sent.
    if (likeAForm(method, headers) && fromElsewhere(headers, host, guard !== null)) {
      return done(plain(403, "refused", "a `POST` sent as a form is, from a page on another site: send it as `application/json`"));
    }
    if (!onPurpose(method, headers)) {
      return done(plain(403, "refused", "a `POST` a page on another site could send unasked: send it as `application/json`"));
    }
    let content = "";
    let raw;
    if (method !== "GET" && method !== "HEAD") {
      let sent = "";
      for (const [name, value] of headers) if (name === "content-type") sent = value;
      // Bytes, unless it was sent as text (decision 0082).
      const asBytes = !sentAsText(sent);
      const got = await read(maxBody, asBytes);
      if (got === NO_ROOM) return done(plain(503, "busy", undefined, [["retry-after", "1"]]));
      if (got === TOO_SLOW) return done(plain(408, "refused", "a body that took too long to arrive"));
      if (got === null) return done(plain(413, "refused", `a body of more than ${maxBody} bytes`));
      if (got === undefined) return done(plain(400, "refused", asBytes ? "a body that didn't arrive whole" : "a body sent as text that isn't UTF-8"));
      if (asBytes) raw = got;
      else content = got;
      // Stopped while the body was arriving: no instance is coming for it, and left in
      // the queue it was never answered and never logged.
      if (stopped) return done(plain(503, "stopping", undefined, [["retry-after", "1"]]));
    }
    let type = "";
    const flat = [raw === undefined ? "1" : "2", id, method, url, content, ""];
    for (const [name, value] of headers) {
      if (name === "content-type") type = value;
      flat.push(name, value);
    }
    flat[5] = type;
    const a = await new Promise((resolve) => {
      const job = { id, flat, raw, method, resolve, stream: null, root };
      const waiting = idle.shift();
      if (waiting) return waiting.give(job);
      // The queue's bound is on requests no instance is coming for: one being started,
      // and one that could still be, each takes a request of its own.
      const coming = soon() + Math.max(0, maxInstances - seats.size - unmade);
      if (queue.length >= maxQueue + coming) return resolve({ full: true });
      queue.push(job);
      grow();
    });
    if (a.full) return done(plain(503, "busy", undefined, [["retry-after", "1"]]));
    // An agent's call of a tool (decision 0127) is told that the tool ended before it
    // answered, where a request is told nothing but that something broke, or to ask again.
    const broke = (or = internal(id)) => (root.tool?.broke ? made({ status: 200, names: [], values: [], content: root.tool.broke, contentType: "application/json", maxAge: -1, seen: [] }, id) : or);
    if (a.gone) return done(broke(plain(503, "stopping", undefined, [["retry-after", "1"]])), root.tool?.broke ? [["error.kind", "Stopped"]] : []);
    if (a.panic !== undefined) {
      panicked(id, a.panic, root);
      return done(broke());
    }
    // Its instance was ended by a panic in a task another request left running: that
    // panic's record is the other request's, and this one says only that it lost its
    // instance.
    if (a.lost) return done(broke(), [["error.kind", "InstanceLost"]]);
    // A streamed answer: its head now, and its record when its stream is over, saying how
    // it ended and how much was sent (decision 0083).
    if (a.stream) {
      const head = made(a, id);
      if (head.refused) {
        a.stream.abort("refused");
        return done(head);
      }
      a.stream.finish = (how, sent) => done(head, [["http.response.body.size", sent], ["cairn.stream.end", how]]);
      return { ...head, id, stream: a.stream, bodiless: a.bodiless };
    }
    return done(made(a, id));
  };

  // A response never carries what a panic said or where it was: the log does, under the
  // id the response carries.
  const panicked = (id, error, root) => {
    const panic = asPanic(error);
    if (panic) return panicLog(panic, root, id === undefined ? [] : [["http.request.id", id]], true);
    emit("ERROR", "Std.Http", "http.request.panic", String(error?.message ?? error), [
      ["http.request.id", id],
      ["error.kind", "Panic"],
    ], root);
  };

  // A streamed answer (decision 0083), between the instance that hands its items over and
  // the listener that sends them. An item is taken when the reader has taken the last; a
  // reader that takes nothing for `stall` is given up on, which cuts the connection; and
  // events get a comment line when nothing has been sent for `quiet`, so that a proxy
  // doesn't take a model that is thinking for a connection that is dead.
  const makePipe = (kind) => {
    let sink = null;
    let attached;
    const ready = new Promise((resolve) => (attached = resolve));
    // Why the reader went ("left" or "stalled"), and how the stream ended, once it has.
    let gone = null;
    let over = null;
    let sent = 0;
    let quiet = null;
    const watchers = [];
    const hush = () => {
      if (quiet !== null) clearTimeout(quiet);
      quiet = null;
    };
    const listen = () => {
      hush();
      if (kind !== "events" || gone !== null || over !== null) return;
      quiet = setTimeout(() => {
        quiet = null;
        if (gone !== null || over !== null) return;
        sink.ping(encoder.encode(": \n\n"));
        listen();
      }, quietMs);
    };
    const leave = (why) => {
      if (gone !== null || over !== null) return;
      gone = why;
      hush();
      for (const w of watchers.splice(0)) w(why === "stalled" ? 2 : 1);
    };
    const pipe = {
      __proto__: null,
      kind,
      finish: null,
      attach: (s) => {
        sink = s;
        s.left = () => leave("left");
        attached();
        listen();
      },
      left: () => leave("left"),
      write: async (piece) => {
        await ready;
        if (gone !== null || over !== null) return false;
        const bytes = typeof piece === "string" ? encoder.encode(piece) : piece;
        if (bytes.length === 0) return true;
        sent += bytes.length;
        hush();
        let timer;
        const stalled = new Promise((resolve) => (timer = setTimeout(() => resolve("stalled"), stallMs)));
        const took = await Promise.race([sink.write(bytes), stalled]);
        clearTimeout(timer);
        if (took === "stalled") {
          leave("stalled");
          sink.abort();
          return false;
        }
        if (!took) {
          leave("left");
          return false;
        }
        listen();
        return gone === null;
      },
      gone: (signal) =>
        new Promise((resolve) => {
          if (gone !== null) return resolve(gone === "stalled" ? 2 : 1);
          watchers.push(resolve);
          signal?.addEventListener(
            "abort",
            () => {
              const at = watchers.indexOf(resolve);
              if (at >= 0) watchers.splice(at, 1);
            },
            { once: true },
          );
        }),
      // The instance says it has finished: 0, the stream ended; 1 or 2, the reader went;
      // 3, it was never started (a `HEAD`, or a status with no body).
      end: async (how) => {
        if (over !== null) return;
        over = gone ?? (how === 3 ? "empty" : "finished");
        hush();
        await ready;
        if (gone !== null) sink.abort();
        else sink.end();
        pipe.finish?.(over, sent);
      },
      // A panic, or the server stopping: the connection is cut.
      abort: async (why) => {
        if (over !== null) return;
        over = why;
        hush();
        for (const w of watchers.splice(0)) w(1);
        await ready;
        sink.abort();
        pipe.finish?.(over, sent);
      },
    };
    return pipe;
  };

  // The same, for a host that hands over a `Request` and wants a `Response`: Deno, Bun,
  // and an edge worker, whose `fetch` is `serve.handle`.
  const strict = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
  const web = async (request) => {
    const headers = [];
    for (const [name, value] of request.headers) headers.push([name.toLowerCase(), value]);
    const full = request.url;
    const from = full.indexOf("/", full.indexOf("://") + 3);
    const read = async (max, asBytes) => {
      if (!request.body) return Number(request.headers.get("content-length")) > max ? null : asBytes ? new Uint8Array(0) : "";
      const reader = request.body.getReader();
      // Too slow in all, and it is given up on wherever it is. (Under Node the listener's
      // own `requestTimeout` does this.)
      let timer;
      const late = new Promise((resolve) => (timer = setTimeout(() => resolve(TOO_SLOW), arriveMs)));
      const next = async () => {
        const got = await Promise.race([reader.read(), late]);
        if (got !== TOO_SLOW) return got;
        reader.cancel().catch(() => {});
        throw TOO_SLOW;
      };
      // Refused: the rest is read and dropped, within reason, so that a client still
      // sending it can read the answer. Past that the host ends it.
      const drop = async (size, why) => {
        try {
          while (size <= max * 8) {
            const { done, value } = await next();
            if (done) return why;
            size += value.length;
          }
          await reader.cancel();
        } catch {
          // The client went away.
        }
        return why;
      };
      const body = new Arriving(room);
      try {
        if (Number(request.headers.get("content-length")) > max) return await drop(0, null);
        for (;;) {
          const { done, value } = await next();
          if (done) break;
          const size = body.size + value.length;
          const why = size > max ? null : body.add(value) ? undefined : NO_ROOM;
          if (why === undefined) continue;
          body.drop();
          return await drop(size, why);
        }
        const all = body.done();
        if (asBytes) return all;
        try {
          return strict.decode(all);
        } catch {
          return undefined;
        }
      } catch (e) {
        if (e === TOO_SLOW) return TOO_SLOW;
        throw e;
      } finally {
        clearTimeout(timer);
        body.drop();
      }
    };
    const host = full.slice(full.indexOf("://") + 3, from < 0 ? undefined : from).toLowerCase();
    const a = await answer(request.method, from < 0 ? "/" : full.slice(from), headers, headers.length, read, false, host);
    const given = { status: a.status, headers: a.headers };
    try {
      if (a.stream) {
        if (a.bodiless) {
          const response = new Response(null, given);
          a.stream.attach({ ...NO_BODY });
          return response;
        }
        const sink = webSink();
        const response = new Response(sink.body, given);
        a.stream.attach(sink);
        return response;
      }
      const bodiless = request.method === "HEAD" || a.status === 204 || a.status === 205 || a.status === 304;
      // No body at all for an empty one, or the host says what type the nothing is.
      return new Response(bodiless || a.body === "" ? null : a.body, given);
    } catch (error) {
      const instead = failed(error, a, `${request.method} ${new URL(full).pathname}`);
      return new Response(instead.body, { status: instead.status, headers: instead.headers });
    }
  };

  // Where the host's configuration says, on this machine unless it names another address
  // (decision 0072); `listen: false` for a host that calls `serve.handle` itself.
  const open = async () => {
    if (opening || config.listen === false || !(isNode || HOST === "deno")) return;
    opening = true;
    // @region mcp-open: left out with the mcp region (`loader_js_for`).
    // Whoever started the program speaks over its input and output (decision 0127).
    if (config.lines !== undefined) {
      emit("INFO", "Std.Mcp", "mcp.listening", "answering over standard input and output", []);
      listener = mcpLines(web, config.lines, { longest: maxBody, drain: drainMs }, (late, why) => {
        if (why !== undefined) emit("ERROR", "Std.Mcp", "mcp.unreadable", `the input can't be read: ${why?.message ?? why}`, []);
        stop();
        // They have had the time that a stop gives.
        if (late) cutOff();
      });
      return heard(null);
    }
    // @end mcp-open
    const given = typeof config.listen === "string" ? config.listen : (hostEnv("CAIRN_LISTEN") ?? "");
    const at = given.lastIndexOf(":");
    const hostname = (at > 0 ? given.slice(0, at) : given.includes(".") || given === "localhost" ? given : "") || "127.0.0.1";
    const port = Number(at >= 0 ? given.slice(at + 1) : given === "" || hostname === given ? (hostEnv("PORT") ?? 8080) : given);
    try {
      if (!Number.isInteger(port) || port < 0 || port > 65535) throw new CairnHostError(`\`${given}\` isn't an address to listen on: write \`127.0.0.1:8080\`${given === "stdio" ? ", since only a program that calls `Mcp.Answer` speaks over its input" : ""}`);
      if (!loopback(hostname)) {
        throw new CairnHostError(
          `listening on \`${hostname}\` would serve beyond this machine, which needs TLS or a layer that authenticates in front (decision 0072), and this loader can't yet be told there is one: listen on 127.0.0.1 behind it`,
        );
      }
      // Names a proxy in front sends, listed by the host: `serve.hosts`, or `CAIRN_HOSTS`
      // (`app.example.com,api.example.com`).
      const listed = new Set();
      const names = Array.isArray(config.hosts) ? config.hosts : String(hostEnv("CAIRN_HOSTS") ?? "").split(",");
      for (const n of names) if (typeof n === "string" && n.trim() !== "") listed.add(n.trim().toLowerCase());
      guard = { hostname: hostname.toLowerCase(), port: port === 0 ? null : port, listed };
      listener = await serveListen(hostname, port, answer, web, failed, room, arriveMs);
      guard.port = listener.port;
      if (stopped) return listener.close();
      emit("INFO", "Std.Http", "http.listening", `listening on http://${hostname}:${listener.port}`, [
        ["server.address", hostname],
        ["server.port", listener.port],
      ]);
      heard({ hostname, port: listener.port });
    } catch (error) {
      failure = error instanceof CairnHostError ? error : new CairnHostError(`can't listen on ${hostname}:${port}: ${error?.message ?? error}`);
      stop();
    }
  };

  // A stop takes no new request, answers those waiting for an instance with a `503`, and
  // lets the requests in flight finish, each instance's `Http.Serve` returning once its
  // own has (decision 0084). What is still in flight after `drain` is cut off: a `503`
  // for an answer not yet given, a streamed answer cut, and the instance's tasks
  // cancelled where they wait. The server is finished when the last is over.
  let draining = null;
  let over = false;
  const stop = () => {
    if (stopped) return;
    stopped = true;
    listener?.close();
    for (const waiting of idle.splice(0)) waiting.end();
    for (const job of queue.splice(0)) job.resolve({ gone: true });
    heard(null);
    draining = setTimeout(cutOff, drainMs);
    drained();
  };
  const cutOff = () => {
    for (const seat of seats) {
      const job = seat.current;
      if (!job) continue;
      seat.current = null;
      if (job.stream) job.stream.abort("stopped");
      else job.resolve({ gone: true });
      seat.cancel?.();
    }
    end();
  };
  // Whether a stop's last request in flight is over: then the server is.
  const drained = () => {
    if (!stopped || over) return;
    for (const seat of seats) if (seat.current) return;
    end();
  };
  const end = () => {
    if (over) return;
    over = true;
    clearTimeout(draining);
    listener?.closeAll?.();
    // A sink that throws must not keep the server from finishing: `stopped` is set, so
    // a second `stop` would do nothing, and whoever waits for `finished` would wait on.
    try {
      written();
    } finally {
      finish();
    }
  };

  // An instance's place: what `cairn:serve` is to it.
  const seat = (asked) => {
    // `awaited`: the server started it, and counts on it asking for a request.
    const mine = { __proto__: null, current: null, held: null, entered: false, asked: false, awaited: false, given: false, enter: null, cancel: null };
    // An instance the server asked for, which says so with what it was asked with.
    if (asked) {
      asked.seat = mine;
      unmade = Math.max(0, unmade - 1);
      unasked++;
      mine.awaited = true;
    }
    seats.add(mine);
    const settle = () => {
      if (mine.awaited) {
        mine.awaited = false;
        unasked = Math.max(0, unasked - 1);
      }
    };
    const leave = () => {
      seats.delete(mine);
      const at = idle.findIndex((waiting) => waiting.seat === mine);
      if (at >= 0) idle.splice(at, 1);
      settle();
      if (!mine.asked) {
        mine.asked = true;
        barren++;
      }
    };
    // The answer of an instance made for one request, kept until the instance was over.
    const sent = () => {
      const held = mine.held;
      mine.held = null;
      if (held) held.job.resolve(held.answer);
    };
    mine.exports = {
      // The next request, as a list: whether there is one, its id, method, URL, body and
      // content type, then each header's name and value.
      next: (signal) => {
        // The task that asks takes on the request's trace for as long as it is answering
        // it, over its own, which comes back when it asks for the next (decision 0087): what
        // it wrote with `Log.With` before serving is on every request's records and is
        // still its own afterwards, and no request's trace stays on it.
        const ctx = calling;
        if (ctx?.own) {
          ctx.root = ctx.own.root;
          ctx.attrs = ctx.own.attrs;
          ctx.own = null;
        }
        return new Promise((resolve, reject) => {
          if (!mine.asked) {
            mine.asked = true;
            mine.entered = true;
            settle();
            barren = 0;
            unable = null;
            open();
          }
          // A request left unanswered (its handler was never reached) is answered now.
          const left = mine.current;
          mine.current = null;
          if (left?.stream) left.stream.abort("left");
          else if (left) left.resolve({ gone: true });
          if (stopped) return resolve(["0"]);
          // It has answered the request it was made for: serving is over for it.
          if (fresh && mine.given) return resolve(["0"]);
          const give = (job) => {
            mine.given = true;
            mine.current = job;
            if (ctx) {
              ctx.own = { root: ctx.root, attrs: ctx.attrs };
              ctx.root = job.root;
              ctx.attrs = copyList(ctx.attrs);
            }
            resolve(job.flat);
          };
          const job = queue.shift();
          if (job) return give(job);
          const waiting = { seat: mine, give, end: () => resolve(["0"]) };
          idle.push(waiting);
          signal?.addEventListener("abort", () => {
            const at = idle.indexOf(waiting);
            if (at >= 0) idle.splice(at, 1);
            reject(new Error("cancelled"));
          });
        });
      },
      // A streamed answer (decision 0083): its head, which goes out at once; its items, each
      // taken when the reader has taken the last; a wait that ends when the reader goes;
      // and its end. The request stays this instance's until then.
      head: (id, status, names, values, contentType, maxAge, seen, kind) => {
        const job = mine.current;
        if (!job || job.id !== id || job.stream) return false;
        const bodiless = job.method === "HEAD" || status === 204 || status === 205 || status === 304;
        job.stream = makePipe(String(kind));
        job.resolve({ status, names, values, content: "", contentType, maxAge: Number(maxAge), seen, stream: job.stream, bodiless });
        return !bodiless;
      },
      chunk: (id, bytes) => {
        const job = mine.current;
        return job && job.id === id && job.stream ? job.stream.write(bytes) : Promise.resolve(false);
      },
      text: (id, piece) => {
        const job = mine.current;
        return job && job.id === id && job.stream ? job.stream.write(String(piece)) : Promise.resolve(false);
      },
      gone: (id, signal) => {
        const job = mine.current;
        return job && job.id === id && job.stream ? job.stream.gone(signal) : Promise.resolve(1);
      },
      end: (id, how) => {
        const job = mine.current;
        if (!job || job.id !== id || !job.stream) return;
        mine.current = null;
        job.stream.end(Number(how));
        drained();
      },
      // The bytes of the request being answered, when it said `2` (decision 0082).
      bytes: (id) => {
        const job = mine.current;
        return job && job.id === id && job.raw !== undefined ? job.raw : new Uint8Array(0);
      },
      respond: (id, status, names, values, content, raw, contentType, maxAge, seen) => {
        const job = mine.current;
        if (!job || job.id !== id) return;
        mine.current = null;
        // An answer of bytes goes out as they are.
        const answer = { status, names, values, content: raw ?? content, contentType, maxAge: Number(maxAge), seen };
        // An instance made for this request: its answer goes out when it has finished.
        if (fresh) mine.held = { job, answer };
        else job.resolve(answer);
        drained();
      },
    };
    // The instance panicked: its request is answered with a `500`, and it is replaced when
    // a request next needs one.
    // `root` is the root of the task that panicked: the request being answered, or one
    // answered earlier whose task was still running. The panic's record carries that
    // root's trace, request id and trail, whichever request loses the instance.
    mine.died = (error, root) => {
      const job = mine.current;
      mine.current = null;
      const served = mine.asked;
      const started = mine.awaited;
      leave();
      sent();
      const theirs = job && root && job.root !== root;
      if (job && !theirs) {
        if (job.stream) {
          panicked(job.id, error, job.root);
          job.stream.abort("panic");
        } else job.resolve({ panic: error });
      } else {
        // The request that only lost its instance is answered first: a log that throws on
        // the panic's record must not leave it waiting. The record is written whenever a
        // request lost its instance to the panic, stopping or not, and for an instance with
        // nothing in flight unless the server is stopping (the second review).
        if (job?.stream) job.stream.abort("panic");
        else if (job) job.resolve({ lost: true });
        if (job || (served && !stopped)) {
          try {
            panicked(root?.request, error, root ?? null);
          } catch {
            // What the host's log throws doesn't change how the instance ended.
          }
        } else if (started) {
          // One the server started for the requests waiting, over before it served: nobody
          // else hears why (the first instance's end is the command's to tell), and all a
          // caller sees is a `503`.
          unstarted(error);
        }
      }
      drained();
      grow();
    };
    // The instance's program finished.
    mine.closed = () => {
      const job = mine.current;
      mine.current = null;
      leave();
      sent();
      if (job?.stream) job.stream.abort("left");
      else if (job) job.resolve({ gone: true });
      drained();
      grow();
    };
    return mine;
  };

  return {
    seat,
    front: {
      // `export default { fetch: serve.handle }` is an edge worker.
      handle: web,
      stop,
      finished,
      listening,
      get serving() {
        return count > 0 || listener !== null || [...seats].some((s) => s.asked);
      },
      get failure() {
        return failure;
      },
    },
  };
}

// A program that serves, started from a command line (`run`): an interrupt stops it, and
// so does the going of `cairn run`, which can't hand on a signal sent to it alone (a
// `kill`, where a terminal's Ctrl-C reaches both) and so says who it is. One instance
// ending, by a panic or because it was stopped, doesn't end the others: the server is
// over when it says so, and what this gives back waits for that and is the exit code.
//
// A handler that computes without pausing keeps this from hearing any of it. So under
// `cairn run` it says that it is alive, in a file the command names (`CAIRN_RUN_ALIVE`):
// once at the start, and twice a second from the stop on. The command ends a program that
// has gone quiet (decision 0107). The last thing it says there is `over`, and its exit code:
// a second interrupt may come while Node is leaving and has taken its handlers off, and what
// it ends then had finished.
async function commandServes(serving, watch, finish) {
  const parent = Number(hostEnv("CAIRN_RUN_PARENT") ?? 0);
  const sign = parent > 0 && watch ? hostEnv("CAIRN_RUN_ALIVE") : undefined;
  const { unlinkSync, writeFileSync } = sign ? await import("node:fs") : {};
  let beats = 0;
  let stopping = false;
  let over;
  const beat = () => {
    if (!sign) return;
    try {
      writeFileSync(sign, over ?? String(beats++));
    } catch {
      // The command is gone, and its folder with it; or the disk is full. Without the
      // file the command can't tell, and leaves the program to end by itself.
      try {
        unlinkSync(sign);
      } catch {}
    }
  };
  beat();
  const stop = () => {
    stopping = true;
    beat();
    serving.stop();
  };
  if (HOST === "deno") {
    for (const signal of ["SIGINT", "SIGTERM"]) {
      try {
        Deno.addSignalListener(signal, stop);
      } catch {
        // A host that has no such signal.
      }
    }
  } else if (watch) {
    // The first stops the server. The same twice within a second is one, delivered twice:
    // a terminal's Ctrl-C reaches the program, and `cairn run` hands it on as well. One
    // after that ends the program at once, as an interrupt does by default.
    let first = 0;
    const signalled = (signal) => {
      const now = Date.now();
      if (first === 0) {
        first = now;
        stop();
      } else if (now - first >= 1000) {
        process.off("SIGINT", signalled);
        process.off("SIGTERM", signalled);
        process.kill(process.pid, signal);
      }
    };
    process.on("SIGINT", signalled);
    process.on("SIGTERM", signalled);
  }
  if (parent > 0 && watch) {
    const timer = setInterval(() => {
      if (stopping) beat();
      if (process.ppid === parent) return;
      clearInterval(timer);
      stop();
    }, 500);
    timer.unref?.();
  }
  return async () => {
    await serving.finished;
    finish();
    if (serving.failure) console.error("error: " + serving.failure.message);
    const code = serving.failure ? 2 : 0;
    over = `over ${code}`;
    beat();
    return code;
  };
}

const OWN_SERVE = { __proto__: null, needs: "Serve", exports: (hooks) => hooks.serve() };
// @end serve

// @region secrets: left out of a module that binds neither `cairn:env` nor `cairn:http`
// (`loader_js_for`). A program that never asks for a key can still read an answer that
// repeats one, so what the host named is kept from it all the same (Phase 5's security
// audit, 5-4).
//
// The host names a secret with where it may go: `"api.example.com"`, several with commas,
// and `in x-api-key` after them for a header other than `Authorization`; or an object with
// `to`, a list, and, if it wants, `header` and `value`. Only what it wrote itself counts.
const secretRules = (given) => {
  const rules = new Map();
  if (given === null || typeof given !== "object") return rules;
  for (const name of Object.keys(given)) {
    const from = given[name];
    const own = (key) => (from !== null && typeof from === "object" && hasOwn(from, key) ? from[key] : undefined);
    if (typeof from !== "string") onlyThese(`the secret \`${name}\``, from, ["to", "header", "value"]);
    const text = typeof from === "string" ? /^(.*?)(?:\s+in\s+(\S+))?$/.exec(from.trim()) : null;
    const to = text !== null ? text[1].split(",") : Array.isArray(own("to")) ? own("to") : [own("to")];
    const hosts = to.filter((h) => typeof h === "string" && h.trim() !== "").map((h) => h.trim());
    if (hosts.length === 0) throw new CairnHostError(`the secret \`${name}\` names no host it may go to: \`"api.example.com"\``);
    const header = text !== null ? text[2] : own("header");
    rules.set(name, { hosts, header: typeof header === "string" ? header.toLowerCase() : "authorization", value: own("value") });
  }
  return rules;
};
// A setting: from the object the host gave, if it gave one, or else its environment.
const settingOf = (settings, name) => {
  const value = settings !== null && typeof settings === "object" ? (hasOwn(settings, name) ? settings[name] : undefined) : hostEnv(name);
  return typeof value === "string" ? value : undefined;
};
const secretText = ({ secrets, settings }, name) => {
  const rule = secrets.get(name);
  if (rule === undefined) return undefined;
  const value = typeof rule.value === "string" ? rule.value : settingOf(settings, name);
  return value === "" ? undefined : value;
};
// What each model's key is called, whether or not the program asks a model: another run may
// have left one with a service this program reads (Phase 6's security audit, 6-1).
const modelKeys = (llm) => (llm === null || typeof llm !== "object" ? [] : Object.values(llm).flatMap((m) => (typeof m?.key === "string" ? [m.key] : [])));
// What every answer the program is given is cleared of: more than it may ask for or send.
const hiddenKeys = (llm, given) => new Map([...modelKeys(llm).map((name) => [name, { hosts: [], header: "authorization", value: undefined }]), ...given]);
// A setting the program may read can't also be a model's key, which it never sees.
const keysKept = (llm, grants) => {
  const key = modelKeys(llm).find((name) => grants.includes(`Env(${name})`));
  if (key !== undefined) throw new CairnHostError(`this run grants \`Env(${key})\`, and \`${key}\` is the key a model is asked with, which a program never reads: leave out the grant`);
};

/**
 * The models a command names, `fast=anthropic/claude-haiku-5-5 key ANTHROPIC_API_KEY`: what
 * `[llm.fast]` says on lines of its own, on one. The last of two by one name counts, so the
 * command's own comes after the project's.
 */
const llmFlags = (given) => {
  const llm = Object.create(null);
  for (const text of given) {
    const at = text.indexOf("=");
    const [which = "", ...rest] = text.slice(at + 1).trim().split(/\s+/);
    const slash = which.indexOf("/");
    const model = { __proto__: null, provider: which.slice(0, Math.max(0, slash)), model: which.slice(slash + 1) };
    for (let i = 0; i < rest.length; i += 2) {
      if (!["key", "url", "calls", "tokens", "every", "price"].includes(rest[i])) throw new CairnHostError(`\`--model\` has no \`${rest[i]}\`: after the model come \`key\`, \`url\`, \`calls\`, \`tokens\`, \`every\` and \`price\`, each with what it is`);
      if (rest[i] === "price" && model.price !== undefined) rest[i + 1] = "";
      model[rest[i]] = /^[ct]/.test(rest[i]) ? Number(rest[i + 1]?.replaceAll("_", "")) : (rest[i + 1] ?? "");
    }
    // `in=1,out=5`: dollars for a million tokens (decision 0133).
    // One said twice, or in a way `cairn.toml` has no number, is no price (`services.rs`).
    if (model.price !== undefined) {
      const price = { __proto__: null };
      for (const part of model.price.split(",")) {
        const [, kind, dollars] = /^(\w+)=(\d{1,9}(?:\.\d{1,9})?)$/.exec(part) ?? [];
        price[kind in price ? "" : kind] = Number(dollars);
      }
      model.price = price;
    }
    llm[text.slice(0, Math.max(0, at))] = model;
  }
  return llm;
};
// @end secrets

// @region env: left out of a module that binds none of `cairn:env` (`loader_js_for`).
// `Std.Env` (decision 0100): the settings and the secrets the host named, and no others. A
// secret's text is never given to the program but by `reveal`, under the capability of that
// name: `Env.Secret` learns only that there is one, and `cairn:http` puts the text in.
const OWN_ENV = {
  __proto__: null,
  needs: null,
  exports: (hooks) => {
    const refused = (why) => {
      const e = new Error(why);
      e.name = "Refused";
      return e;
    };
    const page = typeof document !== "undefined";
    return {
      __proto__: null,
      get: (name) => {
        if (hooks.secrets.has(name)) throw refused(`\`${name}\` is a secret here: ask for it with \`Env.Secret\``);
        if (!hooks.grants.includes(`Env(${name})`)) throw refused(`this run isn't granted \`Env(${name})\``);
        return settingOf(hooks.settings, name);
      },
      secret: (name) => {
        if (page) throw refused("a page keeps no secrets: whoever opens it can read them");
        if (!hooks.secrets.has(name)) throw refused(`this run has no secret \`${name}\`: its host names each one, and where it may go`);
        return secretText(hooks, name) !== undefined;
      },
      reveal: (name) => {
        if (!hooks.granted("Reveal")) hooks.panic("reading a secret needs `Reveal`, which this program's host doesn't grant");
        return secretText(hooks, name) ?? "";
      },
    };
  },
};
// @end env

// @region crypto: left out of a module that binds none of `cairn:crypto` (`loader_js_for`).
// `Std.Crypto` (decisions 0036, 0075, 0085 and 0150), over the host's Web
// Cryptography. Bytes come in as copies and go back as new arrays. A host without an
// algorithm says so, never answering `false` for it.
// The host's functions as the loader found them, so that what a binding's JavaScript puts
// on `SubtleCrypto.prototype` later answers nothing here.
const SUBTLE = (() => {
  const s = globalThis.crypto?.subtle;
  if (!s) return null;
  const take = (name) => {
    const f = s[name];
    return (...args) => apply(f, s, args);
  };
  return { __proto__: null, digest: take("digest"), sign: take("sign"), verify: take("verify"), importKey: take("importKey"), generateKey: take("generateKey"), encrypt: take("encrypt"), decrypt: take("decrypt"), exportKey: take("exportKey") };
})();
const subtleOf = () => {
  if (!SUBTLE) throw new Error("this host has no Web Cryptography (`crypto.subtle`): in a browser, a page served over HTTPS has it");
  return SUBTLE;
};
const unsupported = (e, what) => {
  if (e?.name === "NotSupportedError") throw new Error(`this host's Web Cryptography has no ${what}`);
};
const cryptoDigest = async (bits, data) => new Uint8Array(await subtleOf().digest(bits === 512 ? "SHA-512" : "SHA-256", data));
// Each side's HMAC under a key made for this one call, compared: how long it takes says
// nothing about where `a` and `b` differ (decision 0036).
const cryptoEqual = async (a, b) => {
  const subtle = subtleOf();
  const key = await subtle.generateKey({ name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const x = new Uint8Array(await subtle.sign("HMAC", key, a));
  const y = new Uint8Array(await subtle.sign("HMAC", key, b));
  let differ = 0;
  for (let i = 0; i < x.length; i++) differ |= x[i] ^ y[i];
  return differ === 0;
};
// An ECDSA signature in DER, `SEQUENCE { INTEGER r, INTEGER s }`, as the 64 bytes of `r`
// then `s` that Web Crypto checks; anything else is `null`. Read strictly, as DER is one
// encoding of a value and no other: a length in its short form (a P-256 signature is never
// 128 bytes), and each integer positive and with no zero byte it doesn't need.
const rawSignature = (der) => {
  if (der.length === 64) return der;
  if (der.length < 8 || der.length > 72 || der[0] !== 0x30 || der[1] !== der.length - 2) return null;
  let at = 2;
  const out = new Uint8Array(64);
  for (let k = 0; k < 2; k++) {
    if (der[at] !== 0x02) return null;
    let n = der[at + 1];
    at += 2;
    if (!(n >= 1 && n <= 33) || at + n > der.length) return null;
    if (der[at] & 0x80) return null;
    if (der[at] === 0) {
      if (n === 1 || !(der[at + 1] & 0x80)) {
        // A zero by itself is the number zero, which no signature holds; any other
        // leading zero must be there to keep the number positive.
        return null;
      }
      at++;
      n--;
    }
    if (n > 32) return null;
    out.set(der.subarray(at, at + n), k * 32 + 32 - n);
    at += n;
  }
  return at === der.length ? out : null;
};
// Whether the host's Ed25519 gives right answers, asked once with two of RFC 8032's own
// tests (a message of no bytes and one of one byte): an implementation that answers `false`
// for a good signature would have a program call it forged. One that fails the first only
// can't be trusted with an empty message; one that fails the second, with none.
const hex = (s) => Uint8Array.from(s.match(/../g), (b) => parseInt(b, 16));
const ED_TESTS = [
  ["d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a", "", "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"],
  ["3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c", "72", "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00"],
];
let edChecked = null;
const edTrusted = () =>
  (edChecked ??= (async () => {
    const subtle = subtleOf();
    const answers = [];
    for (const [k, m, s] of ED_TESTS) {
      try {
        const key = await subtle.importKey("raw", hex(k), { name: "Ed25519" }, false, ["verify"]);
        answers.push(await subtle.verify("Ed25519", key, hex(s), m === "" ? new Uint8Array(0) : hex(m)));
      } catch (e) {
        unsupported(e, "Ed25519");
        answers.push(false);
      }
    }
    return { any: answers[1], empty: answers[0] && answers[1] };
  })());
const cryptoVerify = async (algorithm, key, message, signature) => {
  const subtle = subtleOf();
  const ed = algorithm === 1;
  if (ed) {
    const trusted = await edTrusted();
    if (!trusted.any) throw new Error("this host's Ed25519 answers `false` for RFC 8032's own good signatures, so it can't be asked");
    if (!trusted.empty && message.length === 0) {
      throw new Error("this host's Ed25519 answers `false` for RFC 8032's good signature on an empty message, so it can't be asked about one");
    }
  }
  const params = ed ? { name: "Ed25519" } : { name: "ECDSA", namedCurve: "P-256" };
  if (ed && (key.length !== 32 || signature.length !== 64)) return false;
  const raw = ed ? signature : rawSignature(signature);
  if (raw === null) return false;
  let imported;
  try {
    imported = await subtle.importKey("raw", key, params, false, ["verify"]);
  } catch (e) {
    unsupported(e, ed ? "Ed25519" : "ECDSA on P-256");
    return false;
  }
  try {
    return await subtle.verify(ed ? "Ed25519" : { name: "ECDSA", hash: "SHA-256" }, imported, raw, message);
  } catch (e) {
    unsupported(e, ed ? "Ed25519" : "ECDSA on P-256");
    return false;
  }
};
// A coordinate of a key: 32 bytes as base64url, 43 characters, the last carrying no bits
// that are no part of them (one spelling for one key).
const b64url = (s, what) => {
  if (typeof s !== "string" || !/^[A-Za-z0-9_-]{42}[AEIMQUYcgkosw048]$/.test(s)) throw new Error(`its \`${what}\` isn't 32 bytes as base64url`);
  const bin = atob(s.replace(/-/g, "+").replace(/_/g, "/") + "=");
  return Uint8Array.from(bin, (c) => c.charCodeAt(0));
};
// A COSE key's CBOR (RFC 8949): the items a key is written with, and no deeper than a key is.
const cbor = (bytes) => {
  let at = 0;
  const need = (n) => {
    if (at + n > bytes.length) throw new Error("it ends in the middle of a CBOR item");
  };
  const item = (depth) => {
    if (depth > 4) throw new Error("its CBOR is nested deeper than a key is");
    need(1);
    const first = bytes[at++];
    const major = first >> 5;
    let n = first & 31;
    // A number is written in the fewest bytes that hold it, as a COSE key's must be.
    const short = () => {
      throw new Error("its CBOR writes a number in more bytes than it needs");
    };
    if (n === 24) (need(1), (n = bytes[at++]), n < 24 && short());
    else if (n === 25) (need(2), (n = (bytes[at] << 8) | bytes[at + 1]), (at += 2), n < 256 && short());
    else if (n === 26) (need(4), (n = ((bytes[at] << 24) >>> 0) + ((bytes[at + 1] << 16) | (bytes[at + 2] << 8) | bytes[at + 3])), (at += 4), n < 65536 && short());
    else if (n > 23) throw new Error("its CBOR has an item a key doesn't use");
    if (major === 0) return n;
    if (major === 1) return -1 - n;
    if (major === 2 || major === 3) {
      need(n);
      const piece = bytes.slice(at, (at += n));
      return major === 2 ? piece : new TextDecoder("utf-8", { fatal: true }).decode(piece);
    }
    if (major === 4) {
      if (n > 64) throw new Error("its CBOR has a list longer than a key holds");
      return Array.from({ length: n }, () => item(depth + 1));
    }
    if (major === 5) {
      if (n > 64) throw new Error("its CBOR map is larger than a key is");
      const map = new Map();
      for (let i = 0; i < n; i++) {
        const k = item(depth + 1);
        // Two of one label, and two readers could take the key for two different keys.
        if (map.has(k)) throw new Error(`its CBOR map has the label ${typeof k === "number" ? k : "it uses"} twice`);
        map.set(k, item(depth + 1));
      }
      return map;
    }
    if (major === 7 && n >= 20 && n <= 22) return n === 21 ? true : n === 20 ? false : null;
    throw new Error("its CBOR has an item a key doesn't use");
  };
  const v = item(0);
  if (at !== bytes.length) throw new Error("it has more after its CBOR item");
  return v;
};
// A P-256 public key from a JWK (1) or a COSE key (2), as its uncompressed point, checked to
// be on the curve. A private key is refused: this is for checking, and its secret has no
// business here.
const cryptoImport = async (format, key) => {
  let x, y;
  if (format === 1) {
    let jwk;
    try {
      jwk = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(key));
    } catch {
      throw new Error("it isn't JSON");
    }
    if (jwk === null || typeof jwk !== "object" || Array.isArray(jwk)) throw new Error("it isn't a JSON object");
    if (jwk.kty !== "EC") throw new Error("its `kty` isn't `EC`");
    if (jwk.crv !== "P-256") throw new Error("its `crv` isn't `P-256`");
    if (Object.hasOwn(jwk, "d")) throw new Error("it is a private key, which this doesn't take");
    // A key that says what it is for is taken only for this: checking an ES256 signature.
    if (Object.hasOwn(jwk, "alg") && jwk.alg !== "ES256") throw new Error("its `alg` isn't `ES256`");
    if (Object.hasOwn(jwk, "use") && jwk.use !== "sig") throw new Error("its `use` isn't `sig`");
    if (Object.hasOwn(jwk, "key_ops") && !(Array.isArray(jwk.key_ops) && jwk.key_ops.includes("verify"))) throw new Error("its `key_ops` doesn't have `verify`");
    x = b64url(jwk.x, "x");
    y = b64url(jwk.y, "y");
  } else {
    const map = cbor(key);
    if (!(map instanceof Map)) throw new Error("it isn't a CBOR map");
    if (map.get(1) !== 2) throw new Error("its `kty` (1) isn't 2, an elliptic curve");
    if (map.get(-1) !== 1) throw new Error("its `crv` (-1) isn't 1, P-256");
    if (map.has(3) && map.get(3) !== -7) throw new Error("its `alg` (3) isn't -7, ES256");
    if (map.has(-4)) throw new Error("it is a private key, which this doesn't take");
    if (map.has(4) && !(Array.isArray(map.get(4)) && map.get(4).includes(2))) throw new Error("its `key_ops` (4) doesn't have 2, verify");
    x = map.get(-2);
    y = map.get(-3);
    if (!(x instanceof Uint8Array) || !(y instanceof Uint8Array)) throw new Error("its `x` (-2) and `y` (-3) aren't bytes");
  }
  if (x.length !== 32 || y.length !== 32) throw new Error("its `x` and `y` aren't 32 bytes each");
  const point = new Uint8Array(65);
  point[0] = 4;
  point.set(x, 1);
  point.set(y, 33);
  try {
    await subtleOf().importKey("raw", point, { name: "ECDSA", namedCurve: "P-256" }, false, ["verify"]);
  } catch (e) {
    unsupported(e, "ECDSA on P-256");
    throw new Error("its point isn't on P-256");
  }
  return point;
};
// @region crypto-keys: left out of a module that signs and seals nothing (`loader_js_for`).
// Keys a program uses and never reads (decision 0150). One the host holds is for what the host
// said, `crypto:hmac`, `crypto:seal` or `crypto:sign`: a password that is meant for one address
// would otherwise be a key whose tags anybody could try passwords against.
const KEY_USES = { __proto__: null, hmac: "make or check an HMAC", seal: "seal or open anything", sign: "sign anything" };
const cryptoKeys = (hooks) => {
  // The key's bytes, or an error whose words hold none of them, nor how many there are.
  const bytesOf = (use, form, [whose, key]) => {
    let text = key;
    const it = whose === "held" ? `\`${key}\`` : "the key";
    if (whose === "held") {
      const rule = hooks.secrets.get(key);
      text = secretText(hooks, key);
      if (text === undefined) throw new Error(`this run has no secret \`${key}\``);
      if (!rule.hosts.includes(`crypto:${use}`)) {
        const e = new Error(`${it} is held for ${rule.hosts.map((h) => `\`${h}\``).join(", ")}, and not to ${KEY_USES[use]}: its host adds \`crypto:${use}\` to where it may go`);
        e.name = "Refused";
        throw e;
      }
    }
    text = text.trim();
    let bytes = null;
    if (use === "hmac" && form === "text") bytes = new TextEncoder().encode(text);
    else if (form === "hex" || (use !== "hmac" && text.length === 64)) bytes = /^(?:[0-9a-fA-F]{2})+$/.test(text) ? hex(text) : null;
    else {
      const plain = (use === "hmac" ? text.replace(/^whsec_/, "") : text).replace(/=$|==$/, "").replaceAll("-", "+").replaceAll("_", "/");
      if (/^[A-Za-z0-9+/]+$/.test(plain) && plain.length % 4 !== 1) bytes = Uint8Array.from(atob(plain), (c) => c.charCodeAt(0));
    }
    if (use === "hmac") {
      if (bytes === null) throw new Error(`${it} isn't written in ${form}`);
      if (bytes.length < 16) throw new Error(`${it} is shorter than 16 bytes, so it could be guessed from one tag`);
    } else if (bytes?.length !== 32) throw new Error(`${it} isn't 32 bytes in base64 or hex, as \`openssl rand -base64 32\` writes them`);
    return bytes;
  };
  const imported = async (use, form, key, extractable = false) => {
    const subtle = subtleOf();
    const bytes = bytesOf(use, form, key);
    try {
      if (use === "hmac") return await subtle.importKey("raw", bytes, { name: "HMAC", hash: "SHA-256" }, false, ["sign", "verify"]);
      if (use === "seal") return await subtle.importKey("raw", bytes, "AES-GCM", false, ["encrypt", "decrypt"]);
      // An Ed25519 key as RFC 8410 writes one: these bytes, then the key's.
      const pkcs8 = new Uint8Array(48);
      pkcs8.set(hex("302e020100300506032b657004220420"));
      pkcs8.set(bytes, 16);
      return await subtle.importKey("pkcs8", pkcs8, "Ed25519", extractable, ["sign"]);
    } catch (e) {
      unsupported(e, { hmac: "HMAC", seal: "AES-GCM", sign: "Ed25519" }[use]);
      throw e;
    }
  };
  // What is sealed: a 1, which says how, the 12 bytes drawn for it, and the text with its tag.
  // The 1 and the context are held to as the text is, so neither can be changed.
  const sealing = (nonce, context) => {
    const text = new TextEncoder().encode(context);
    const additionalData = new Uint8Array(1 + text.length);
    additionalData[0] = 1;
    additionalData.set(text, 1);
    return { name: "AES-GCM", iv: nonce, additionalData };
  };
  const halved = (context) => /\p{Surrogate}/u.test(context);
  const own = {
    __proto__: null,
    key: async (use, form, key) => void (await imported(use, form, key)),
    tag: async (form, key, message) => new Uint8Array(await subtleOf().sign("HMAC", await imported("hmac", form, key), message)),
    tagged: async (form, key, message, tag) => tag.length === 32 && (await subtleOf().verify("HMAC", await imported("hmac", form, key), tag, message)),
    seal: async (key, context, data) => {
      if (halved(context)) throw new Error("a context with half a character in it isn't text");
      const nonce = getRandom(new Uint8Array(12));
      const text = new Uint8Array(await subtleOf().encrypt(sealing(nonce, context), await imported("seal", "", key), data));
      const out = new Uint8Array(13 + text.length);
      out[0] = 1;
      out.set(nonce, 1);
      out.set(text, 13);
      return out;
    },
    open: async (key, context, sealed) => {
      const opener = await imported("seal", "", key);
      if (sealed.length < 29 || sealed[0] !== 1 || halved(context)) return undefined;
      try {
        return new Uint8Array(await subtleOf().decrypt(sealing(sealed.slice(1, 13), context), opener, sealed.slice(13)));
      } catch (e) {
        unsupported(e, "AES-GCM");
        if (e?.name === "OperationError") return undefined;
        throw e;
      }
    },
    sign: async (key, message) => new Uint8Array(await subtleOf().sign("Ed25519", await imported("sign", "", key), message)),
    public: async (key) => b64url((await subtleOf().exportKey("jwk", await imported("sign", "", key, true))).x, "x"),
  };
  // @region http-tape-made: left out with the http-tape region.
  // What a key that is held makes is another thing in a replay, and what is sealed always is.
  if (hooks.tape) {
    for (const name of ["tag", "seal", "sign", "public"]) {
      const f = own[name];
      own[name] = async (...args) => {
        const bytes = await f(...args);
        if (name === "seal" || args.some((a) => Array.isArray(a) && a[0] === "held")) hooks.tape.made(bytes);
        return bytes;
      };
    }
  }
  // @end http-tape-made
  return own;
};
// @end crypto-keys
const OWN_CRYPTO = {
  __proto__: null,
  needs: null,
  exports: (hooks) => ({ __proto__: null, digest: cryptoDigest, equal: cryptoEqual, verify: cryptoVerify, import: cryptoImport, ...cryptoKeys(hooks) }),
};
// @end crypto

// @region dom: left out of a module that binds none of `cairn:dom` (`loader_js_for`).
// `Std.Dom`, the page kit (decision 0085): text is never markup, nothing set runs text as
// code, and events arrive as streams. A page only: anywhere else the program is refused
// before it starts.
//
// What it guards against is the text a program puts on the page, a user's or a model's, and
// a program that was granted `Dom` and nothing more. So: no `script` element is ever written
// to, whoever made it (one the page holds as data would run once given a type and a text);
// an address is one of a few schemes, never `javascript:` or a `data:` page; nothing is set
// that redirects the page's own requests (`base`, a `meta` refresh) or that runs its value
// (`on...`, `srcdoc`); and the page's methods are the ones taken here, from the prototypes,
// so an element named `body` or `querySelector` changes nothing the kit does.
const domWarned = new Set();
const domWarn = (message) => {
  if (domWarned.has(message)) return;
  domWarned.add(message);
  console.warn(`Std.Dom: ${message}`);
};
const DOM_ADDRESSES = new Set(["href", "src", "action", "formaction", "data", "poster", "cite", "background", "xlink:href", "ping", "manifest", "codebase", "lowsrc", "dynsrc", "longdesc", "usemap"]);
const DOM_SCHEMES = new Set(["http", "https", "mailto", "tel"]);
const DOM_PICTURE = /^data:image\/(?:png|jpeg|gif|webp|avif)[;,]/i;
const DOM_ANIMATED = new Set(["animate", "set", "animatetransform", "animatemotion"]);
const DOM_ANIMATES = new Set(["attributename", "to", "from", "values", "by", "href", "xlink:href"]);
// The scheme of an address that isn't one a page may be sent to, or null. Read as a browser
// reads it: the spaces and control characters it starts with dropped, and tabs and line
// breaks taken out wherever they are.
const domScheme = (value) => {
  const read = value.replace(/^[\u0000- ]+/, "").replace(/[\t\n\r]/g, "");
  const scheme = /^([A-Za-z][A-Za-z0-9+.-]*):/.exec(read);
  if (scheme === null) return null;
  const s = scheme[1].toLowerCase();
  return DOM_SCHEMES.has(s) || DOM_PICTURE.test(read) ? null : s;
};
// An element's events, as an async iterable: listening starts at the first `next()` and
// stops at `return()`; up to 256 wait, and past that the oldest goes, with one warning a
// stream.
const domEvents = (dom, target, type, made) => ({
  [Symbol.asyncIterator]() {
    const queue = [];
    let waiting = null;
    let listening = false;
    let done = false;
    let dropped = false;
    const listener = (event) => {
      const item = made(event);
      if (item === undefined) return;
      if (waiting) {
        const w = waiting;
        waiting = null;
        return w({ value: item, done: false });
      }
      if (queue.length === 256) {
        queue.shift();
        if (!dropped) {
          dropped = true;
          console.warn(`Std.Dom: more than 256 \`${type}\` events waited for a loop, and the oldest were dropped`);
        }
      }
      queue.push(item);
    };
    return {
      next() {
        if (done) return Promise.resolve({ value: undefined, done: true });
        if (!listening) {
          listening = true;
          apply(dom.listen, target, [type, listener]);
        }
        if (queue.length > 0) return Promise.resolve({ value: queue.shift(), done: false });
        return new Promise((resolve) => (waiting = resolve));
      },
      return() {
        done = true;
        if (listening) apply(dom.unlisten, target, [type, listener]);
        queue.length = 0;
        if (waiting) {
          const w = waiting;
          waiting = null;
          w({ value: undefined, done: true });
        }
        return Promise.resolve({ value: undefined, done: true });
      },
    };
  },
});
// What a program granted `Dom` and not `Net` may point the page at (the security audit of
// Phase 4, 4-7: an `img` given another site's address sends that site whatever the address
// carries, with no `Net`). Every attribute that loads or sends to an address, the style
// that can name one, and the text of a `style` element.
const DOM_LOADS = new Set([...DOM_ADDRESSES, "srcset", "imagesrcset"]);
// Whether an address, as the page would resolve it, is on the page's own site: its origin,
// a picture as `data:`, or a `mailto:` or `tel:`, which send nothing unless someone acts.
const domOwnSite = (value) => {
  const read = String(value).replace(/^[\u0000- ]+/, "").replace(/[\t\n\r]/g, "");
  if (DOM_PICTURE.test(read) || /^(mailto|tel):/i.test(read)) return true;
  try {
    return new URL(read, document.baseURI).origin === location.origin;
  } catch {
    return false;
  }
};
// Whether a `srcset` names only addresses on the page's own site: each candidate's address,
// up to its first space. Read strictly: one that can't be read so is refused.
// White space is a page's five characters: JavaScript counts more, one of which a browser
// drops from a host's name. An address may hold a comma, so it is also read as a browser
// reads it, up to the white space.
const domOwnSet = (value) => {
  const text = String(value);
  const own = (address) => address !== "" && domOwnSite(address);
  const first = (part) => part.replace(/^[\t\n\f\r ]+/, "").split(/[\t\n\f\r ]/)[0];
  return text.split(",").every((part) => own(first(part))) && text.split(/[\t\n\f\r ]+/).every((word) => domOwnSite(word.replace(/^,+|,+$/g, "")));
};
// Whether CSS could name an address: `url(`, `image-set(`, `@import` or `src(`, or an
// escape that could spell one. Read strictly, as text that names none is all that passes.
const DOM_CSS_ADDRESS = /url|image|@import|src\s*\(|\\/i;
// The same in an attribute: an SVG's `mask`, `fill`, `cursor` and others are CSS, and a list
// of them would miss the next (Phase 5's security audit, 5-8). What only holds words may say
// `url(`.
const DOM_CSS_CALL = /(?:url|image|set|src|fade|paint)\s*\(|\\/i;
const DOM_WORDS = /^(?:data-.*|aria-.*|class|id|title|alt|placeholder|value|label|name|for|pattern)$/;
const OWN_DOM = {
  __proto__: null,
  needs: "Dom",
  exports: (hooks) => {
    if (typeof document === "undefined" || typeof Document !== "function" || typeof Element !== "function") {
      throw new CairnHostError("this program uses `Std.Dom`, which runs in a browser page, and this host has no page");
    }
    // The page's own methods, from the prototypes: an element can shadow any of them on
    // the document or on a form by its `name` (`<img name="body">`, `<input name="append">`).
    const got = (proto, name) => Object.getOwnPropertyDescriptor(proto, name)?.get;
    const set = (proto, name) => Object.getOwnPropertyDescriptor(proto, name)?.set;
    const D = Document.prototype;
    const E = Element.prototype;
    const N = Node.prototype;
    const dom = {
      __proto__: null,
      listen: EventTarget.prototype.addEventListener,
      unlisten: EventTarget.prototype.removeEventListener,
    };
    const body = got(D, "body");
    const local = got(E, "localName");
    const classes = got(E, "classList");
    const text = got(N, "textContent");
    const setText = set(N, "textContent");
    const prevent = Event.prototype.preventDefault;
    const tokens = DOMTokenList.prototype;
    const fields = [HTMLInputElement, HTMLTextAreaElement, HTMLSelectElement];
    const valueOf = (e, which) => {
      for (const C of fields) if (e instanceof C) return which(C.prototype, "value");
      return undefined;
    };
    const named = (e) => String(apply(local, e, [])).toLowerCase();
    const has = (e, name) => apply(E.hasAttribute, e, [name]);
    // Bad input to the kit, a selector or a class name that isn't one, is refused with a
    // warning and a harmless answer (decision 0041): text from a user never ends the program.
    const safe = (what, otherwise, f) => {
      try {
        return f();
      } catch {
        // Said in the kit's words: each browser words its own differently.
        domWarn(`${what} was refused by the page, as it would be in JavaScript: nothing done`);
        return otherwise;
      }
    };
    // Whether the program may point the page at another site: only with `Net` too.
    const net = typeof hooks?.granted === "function" && hooks.granted("Net");
    const away = "without `Net`, this kit points the page only at its own site";
    // Why `name` can't be set on `e`, or taken off it, or null.
    const refuses = (e, name, value) => {
      const n = name.toLowerCase();
      const tag = named(e);
      if (tag === "script") return `a \`script\` is never written to, so its \`${name}\` is left as it is`;
      if (tag === "base") return `a \`base\` would send the page's own addresses somewhere else, so its \`${name}\` is left as it is`;
      if (n === "sandbox") return "a frame's `sandbox` is the page's to set";
      if (value === null) return null;
      if (n.startsWith("on")) return `\`${name}\` would run its value as code`;
      if (n === "srcdoc") return "`srcdoc` would put a page of markup in a frame";
      if (n === "http-equiv") return "`http-equiv` would have the page obey its value: a refresh sends it elsewhere";
      if (tag === "meta" && n === "content" && has(e, "http-equiv")) return "this `meta` is one the page obeys, so its `content` is left as it is";
      if (DOM_ANIMATED.has(tag) && DOM_ANIMATES.has(n)) return `an animation's \`${name}\` could set an address that runs`;
      if (DOM_ADDRESSES.has(n)) {
        const scheme = domScheme(value);
        if (scheme !== null) return `a \`${scheme}:\` address in \`${name}\` isn't one this kit sets (it sets \`http\`, \`https\`, \`mailto\`, \`tel\`, a picture as \`data:\`, and addresses on this site)`;
      }
      if (!net) {
        if (DOM_LOADS.has(n) && !(n === "srcset" || n === "imagesrcset" ? domOwnSet(value) : domOwnSite(value))) {
          return `\`${name}\` names another site, which would be sent what the address carries: ${away}`;
        }
        if (!DOM_WORDS.test(n) && DOM_CSS_CALL.test(value)) return `this \`${name}\` could name an address on another site: ${away}`;
        if (n === "style" && DOM_CSS_ADDRESS.test(value)) return `this \`style\` could name an address on another site: ${away}`;
      }
      return null;
    };
    const written = (e, what) => {
      if (named(e) !== "script") return true;
      domWarn(`a \`script\` is never written to: ${what} did nothing`);
      return false;
    };
    const held = (event) => ({ Shift: event.shiftKey === true, Ctrl: event.ctrlKey === true, Alt: event.altKey === true, Meta: event.metaKey === true });
    const tagOk = /^[A-Za-z][A-Za-z0-9-]*$/;
    return {
      __proto__: null,
      find: (within, selector) => safe(`\`Find("${selector}")\``, undefined, () => apply(within ? E.querySelector : D.querySelector, within ?? document, [selector]) ?? undefined),
      findAll: (within, selector) => safe(`\`FindAll("${selector}")\``, [], () => Array.from(apply(within ? E.querySelectorAll : D.querySelectorAll, within ?? document, [selector]))),
      create: (tag) => {
        const lower = tag.toLowerCase();
        if (!tagOk.test(tag) || lower === "base") {
          domWarn(lower === "base" ? "`Create(\"base\")` would send the page's own addresses somewhere else: a `span` stands in" : `\`${tag}\` isn't the name of an element: a \`span\` stands in`);
          return apply(D.createElement, document, ["span"]);
        }
        const e = apply(D.createElement, document, [tag]);
        if (lower === "script") {
          apply(E.setAttribute, e, ["type", "text/plain"]);
          domWarn('`Create("script")` makes a script that never runs');
        }
        return e;
      },
      body: () => apply(body, document, []),
      text: (e) => safe("`Text()`", "", () => apply(text, e, []) ?? ""),
      setText: (e, value) =>
        safe("`SetText`", undefined, () => {
          if (!net && named(e) === "style" && DOM_CSS_ADDRESS.test(value)) return domWarn(`this \`style\` could name an address on another site: ${away}: \`SetText\` did nothing`);
          if (written(e, "`SetText`")) apply(setText, e, [value]);
        }),
      value: (e) =>
        safe("`Value()`", "", () => {
          const get = valueOf(e, got);
          const v = get ? apply(get, e, []) : "";
          return typeof v === "string" ? v : "";
        }),
      setValue: (e, value) =>
        safe("`SetValue`", undefined, () => {
          const put = valueOf(e, set);
          if (put) apply(put, e, [value]);
        }),
      attribute: (e, name) => safe("`Attribute`", undefined, () => apply(E.getAttribute, e, [name]) ?? undefined),
      setAttribute: (e, name, value) =>
        safe(`\`SetAttribute("${name}", ...)\``, undefined, () => {
          const why = refuses(e, name, value);
          if (why !== null) return domWarn(`${why}: not set`);
          apply(E.setAttribute, e, [name, value]);
        }),
      removeAttribute: (e, name) =>
        safe("`RemoveAttribute`", undefined, () => {
          const why = refuses(e, name, null);
          if (why !== null) return domWarn(`${why}: not removed`);
          apply(E.removeAttribute, e, [name]);
        }),
      classes: (e) => safe("`Classes()`", [], () => Array.from(apply(classes, e, []))),
      klass: (e, name, add) => safe(`\`${add ? "AddClass" : "RemoveClass"}("${name}")\``, undefined, () => void apply(add ? tokens.add : tokens.remove, apply(classes, e, []), [name])),
      append: (e, child) =>
        safe("`Append`", undefined, () => {
          if (written(e, "`Append`")) apply(E.append, e, [child]);
        }),
      remove: (e) => safe("`Remove()`", undefined, () => apply(E.remove, e, [])),
      clear: (e) =>
        safe("`Clear()`", undefined, () => {
          if (written(e, "`Clear()`")) apply(E.replaceChildren, e, []);
        }),
      focus: (e) => safe("`Focus()`", undefined, () => (e instanceof HTMLElement ? apply(HTMLElement.prototype.focus, e, []) : undefined)),
      scroll: (e) => safe("`ScrollIntoView()`", undefined, () => apply(E.scrollIntoView, e, [{ block: "nearest" }])),
      clicks: (e) => domEvents(dom, e, "click", (event) => ({ X: event.clientX ?? 0, Y: event.clientY ?? 0, ...held(event) })),
      inputs: (e) =>
        domEvents(dom, e, "input", () => {
          const get = valueOf(e, got);
          const v = get ? apply(get, e, []) : "";
          return typeof v === "string" ? v : "";
        }),
      submits: (e) =>
        domEvents(dom, e, "submit", (event) => {
          apply(prevent, event, []);
          const names = [];
          const values = [];
          if (e instanceof HTMLFormElement) {
            for (const [n, v] of new FormData(e)) {
              if (typeof v !== "string") continue;
              names.push(n);
              values.push(v);
            }
          }
          return { Names: names, Values: values };
        }),
      keys: (e, keys, preventDefault) =>
        domEvents(dom, e, "keydown", (event) => {
          if (!keys.includes(event.key)) return undefined;
          if (preventDefault) apply(prevent, event, []);
          return { Key: event.key, ...held(event) };
        }),
    };
  },
};
// @end dom

// The loader's own modules, which the standard library's namespaces bind (decision 0078):
// each is handed over only to a program granted the capability it needs, if it needs one.
const OWN_MODULES = { __proto__: null, "cairn:http": OWN_HTTP, "cairn:serve": OWN_SERVE, "cairn:crypto": OWN_CRYPTO, "cairn:dom": OWN_DOM, "cairn:env": OWN_ENV };

// @region limits: left out of a module in which no package is held to a name (`loader_js_for`).
// What a package may do is its line in the project's `cairn.toml` (decision 0146). The compiler
// holds it to the capabilities there. What the line names one for, as `Net(api.stripe.com)`
// does, is known only here, so the package's code has functions of its own, which are these,
// beside the run's grants and never in place of them.
const HELD = Symbol("held");
// A package's limit: its name, and what its line allows it.
const limitOf = (module, number) => {
  const lines = sectionLines(module, "cairn.limits").map((l) => l.split(" ")).filter((l) => l[0] === `${number}`);
  return { who: lines[0][1], may: lines.map((l) => l.slice(2).join(" ")) };
};
// Whether it allows `capability` for what `fits` says yes to: `Fs` for any folder does, and
// `Fs(./data)` for that one.
const held = (limit, capability, fits) =>
  limit.may.some((m) => {
    const [, is, named] = /^([\w.]+)(?:\(([^]*)\))?$/.exec(m);
    return (is === capability || capability.startsWith(`${is}.`)) && (named === undefined || fits(named));
  });
// It says what is allowed, not what would: a package that another uses is held to both lines.
const heldBack = (limit, how, what, family) => {
  const has = limit.may.filter((m) => m.split(/[.(]/)[0] === family).map((m) => `\`${m}\``);
  return `the package \`${limit.who}\` may not ${how} \`${what}\`: \`cairn.toml\` allows it ${has.join(", ") || `no \`${family}\``}`;
};
// Each of the loader's modules that is asked for something by name, as a package has it.
const HOLDS = {
  __proto__: null,
  "cairn:http": (m, limit) => m[HELD](limit),
  "cairn:env": (m, limit) => {
    const asks = (f) => (name) => {
      if (held(limit, "Env", (n) => n === name)) return f(name);
      const e = new Error(heldBack(limit, "ask for", name, "Env"));
      e.name = "Refused";
      throw e;
    };
    return { ...m, get: asks(m.get), secret: asks(m.secret) };
  },
};
// @end limits

// @join llm: `llm.mjs`, which is a file of its own (`whole_loader`).

// @join mcp: `mcp.mjs`, which is one too.

// @join db: `db-sqlite.mjs`, `db-engine.mjs` and `db.mjs`, which are files of their own
// (`whole_loader`).

// @region db-own: left out with the db region (`loader_js_for`).
OWN_MODULES["cairn:db"] = OWN_DB;
// What the host gave of a database, `{ file, root, seconds }`, or a test's `{ memory }`, with
// what `makeDb` needs of the module.
const dbGiven = (given, module) => {
  if (given === undefined || given === null) return undefined;
  const own = (name) => (typeof given === "object" && hasOwn(given, name) ? given[name] : undefined);
  const list = sectionLines(module, "cairn.db")[0];
  return {
    __proto__: null,
    file: own("file"),
    root: own("root") ?? (typeof process !== "undefined" ? process.cwd?.() : undefined),
    seconds: own("seconds"),
    // @region db-tables: left out with the db-test region.
    memory: own("memory"),
    // @end db-tables
    section: list === undefined ? null : JSON.parse(list),
    of: module,
  };
};
// @end db-own

// @join files: `files.mjs`, which is one too.

// @region files-own: left out with the files region (`loader_js_for`).
OWN_MODULES["cairn:files"] = OWN_FILES;
// @end files-own

// @region args: left out of a module that reads no arguments (`loader_js_for`).
// What the program was handed as it started (decision 0132): `args`, a list of its own.
OWN_MODULES["cairn:args"] = { __proto__: null, needs: null, exports: (hooks) => ({ __proto__: null, args: () => hooks.args ?? [] }) };
// @end args

// @region evals: in no program's loader, only where `cairn eval` and `cairn test` run.
// What an `eval` reads and says (decision 0134): `cairn eval`'s, which hands it over. In
// `cairn test`, which builds a file's evals and runs none, it is there and does nothing.
const EVALS_NONE = Object.fromEntries(
  ["rows", "wrong", "turns", "score", "ungraded"].map((name) => [
    name,
    () => {
      throw new CairnHostError("only `cairn eval` runs an eval");
    },
  ]),
);
OWN_MODULES["cairn:evals"] = { __proto__: null, needs: null, exports: (hooks) => hooks.evals ?? EVALS_NONE };
// @end evals

// @region stdin: left out of a module that reads no input (`loader_js_for`).
// What is piped or typed in (decision 0132), read when it is asked for and no sooner, one
// reader at a time. `given` is a text in its place. The most one answer may hold: past it
// the program stops, since memory would be next.
const STDIN_MOST = 64 * 1024 * 1024;
const makeStdin = (given) => {
  const decoder = new TextDecoder();
  // The piece being read, from `at` on, and the parts of a line before it.
  let piece = given ?? "";
  let at = 0;
  let before = [];
  let held = 0;
  let ended = given !== undefined;
  let from;
  // The next piece, or `null` at the end, or `undefined` if whoever asked has given up: then
  // nothing is read, and the process is free to end.
  const next = (signal) =>
    new CorePromise((resolve, reject) => {
      if (from.readableEnded || from.destroyed) return resolve(null);
      const on = { data: (b) => done(resolve, b), end: () => done(resolve, null), close: () => done(resolve, null), error: (e) => done(reject, new Error(`the input couldn't be read (${e?.code ?? e?.message})`)) };
      const gone = () => done(resolve, undefined);
      const done = (f, v) => {
        for (const name of ["data", "end", "close", "error"]) from.off(name, on[name]);
        signal.removeEventListener("abort", gone);
        from.pause();
        f(v);
      };
      for (const name of ["data", "end", "close", "error"]) from.on(name, on[name]);
      signal.addEventListener("abort", gone, { once: true });
      from.resume();
    });
  // Puts what is left of the piece with what came before it, and gets the next: whether there
  // is one.
  const more = async (signal, what) => {
    if (at < piece.length) before.push(at === 0 ? piece : piece.slice(at));
    held += piece.length - at;
    piece = "";
    at = 0;
    if (held > STDIN_MOST) throw new Error(`${what} is longer than 64 MB, the most one holds`);
    if (ended) return false;
    if (from === undefined) {
      const { fstatSync } = await import("node:fs");
      let folder = false;
      try {
        folder = fstatSync(0).isDirectory();
      } catch {}
      if (folder) throw new Error("the input is a folder, which has nothing to read");
      from = (await import("node:process")).default.stdin;
    }
    const got = signal.aborted ? undefined : await next(signal);
    if (got === undefined) return false;
    ended = got === null;
    piece = ended ? decoder.decode() : typeof got === "string" ? got : decoder.decode(got, { stream: true });
    return true;
  };
  const taken = () => {
    const text = before.join("");
    before = [];
    held = 0;
    return text;
  };
  let turn;
  let asking = 0;
  const inTurn = (f) => async (signal) => {
    const last = turn;
    let done;
    turn = new CorePromise((resolve) => (done = resolve));
    const waits = asking++ > 0;
    await last;
    try {
      // Two may have raced for a line: the one that came second hears so before it takes one.
      if (waits) await new CorePromise((resolve) => (globalThis.setImmediate ?? setTimeout)(resolve));
      return await f(signal);
    } finally {
      asking--;
      done();
    }
  };
  return {
    __proto__: null,
    line: inTurn(async (signal) => {
      for (;;) {
        // One that has given up leaves the line for whoever asks next.
        if (signal.aborted) return undefined;
        const end = piece.indexOf("\n", at);
        if (end >= 0) {
          const text = taken() + piece.slice(at, end);
          at = end + 1;
          return text.endsWith("\r") ? text.slice(0, -1) : text;
        }
        if (await more(signal, "a line of the input")) continue;
        return ended && held > 0 ? taken() : undefined;
      }
    }),
    all: inTurn(async (signal) => {
      while (await more(signal, "the input"));
      if (ended && !signal.aborted) return taken();
      // What it had is for whoever asks next, who may ask for a line of it.
      piece = taken();
      return "";
    }),
  };
};
// The process has one input, whatever runs in it.
let ownStdin;
OWN_MODULES["cairn:stdin"] = { __proto__: null, needs: "Stdin", exports: (hooks) => hooks.input };
// @end stdin

// @region json: left out of a module that reads and writes no JSON (`loader_js_for`).
// JSON (decision 0078), read and written by the same descriptors values cross to JavaScript
// by, in the plain form. A field's third entry is its name in JSON: its `[Name]`, or its
// own in camelCase. Reading is done by this reader, not `JSON.parse`, which can't see a key
// given twice, has no limit on depth, and loses a `long` past 2^53. A server reads exactly
// (`strict`); a client matches a property to a field whatever its case, `_` or `-`.
const JSON_DEPTH = 32;

// An object as it was written: its keys in order, one given twice kept twice.
class JsonObject {
  constructor(keys, values) {
    this.keys = keys;
    this.values = values;
  }
}

// A number as JSON writes one, from where the reader stands.
const JSON_NUMBER = /-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?/y;
// The stretch of a string with nothing to work out: no quote, backslash or control character.
// Asked from where a reader stands, its `lastIndex` is where the stretch ends.
const JSON_PLAIN = /[^"\\\x00-\x1f]*/y;
// What may follow a backslash in a string, but for `u`.
const JSON_ESCAPES = { __proto__: null, '"': '"', "\\": "\\", "/": "/", b: "\b", f: "\f", n: "\n", r: "\r", t: "\t" };

// A list with room for twice as many, its items its own (`blank`).
function grown(list) {
  const out = blank(list.length * 2);
  for (let i = 0; i < list.length; i++) out[i] = list[i];
  return out;
}

/** What a text is as JSON, or throws `WrongShape` saying where it stops being JSON. */
function jsonParse(text) {
  let at = 0;
  const n = text.length;
  const where = () => {
    let line = 1;
    let col = 1;
    for (let i = 0; i < at && i < n; i++) {
      if (text[i] === "\n") {
        line++;
        col = 1;
      } else col++;
    }
    return `${line}:${col}`;
  };
  const bad = (what) => {
    throw new WrongShape("$", `${what} at ${where()}`, "JSON");
  };
  // Past the end a character's code is `NaN`, which is no space, quote or bracket.
  const space = () => {
    for (;;) {
      const c = text.charCodeAt(at);
      if (c !== 32 && c !== 10 && c !== 9 && c !== 13) return;
      at++;
    }
  };
  // A string is cut out of the text whole, and in pieces only around its escapes: built a
  // character at a time, it was a third of a request's time (decision 0064's benchmark).
  const string = () => {
    at++;
    let from = at;
    let out = "";
    for (;;) {
      JSON_PLAIN.lastIndex = at;
      JSON_PLAIN.test(text);
      at = JSON_PLAIN.lastIndex;
      if (at >= n) bad("a string that doesn't end");
      const c = text.charCodeAt(at++);
      if (c === 34) return out === "" ? text.slice(from, at - 1) : out + text.slice(from, at - 1);
      if (c < 32) bad("a control character in a string");
      out += text.slice(from, at - 1);
      const e = text[at++];
      if (e === "u") {
        const hex = text.slice(at, at + 4);
        if (!/^[0-9a-fA-F]{4}$/.test(hex)) bad("a `\\u` without four hex digits");
        out += String.fromCharCode(parseInt(hex, 16));
        at += 4;
      } else {
        const plain = e === undefined ? undefined : JSON_ESCAPES[e];
        if (plain === undefined) bad("an escape JSON doesn't have");
        out += plain;
      }
      from = at;
    }
  };
  const number = () => {
    JSON_NUMBER.lastIndex = at;
    let m = JSON_NUMBER.exec(text);
    // No number is read past 400 characters: what is left of one stops the reading.
    if (m !== null && m[0].length > 400) m = /^-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?/.exec(text.slice(at, at + 400));
    if (!m) bad("something that isn't a value");
    at += m[0].length;
    // A whole number too large for a `double` to hold exactly is kept exactly.
    if (m[2] === undefined && m[3] === undefined && m[0].length > 15) {
      const big = BigInt(m[0]);
      if (big > 9007199254740991n || big < -9007199254740991n) return big;
    }
    return Number(m[0]);
  };
  const value = (depth) => {
    if (depth > JSON_DEPTH) bad(`a value nested more than ${JSON_DEPTH} deep`);
    space();
    const c = text.charCodeAt(at);
    if (c === 123) {
      at++;
      space();
      if (text.charCodeAt(at) === 125) {
        at++;
        return new JsonObject([], []);
      }
      let keys = blank(8);
      let values = blank(8);
      let count = 0;
      for (;;) {
        space();
        if (text.charCodeAt(at) !== 34) bad("something that isn't a property's name");
        const key = string();
        space();
        if (text[at++] !== ":") bad("a property with no `:`");
        const held = value(depth + 1);
        if (count === keys.length) {
          keys = grown(keys);
          values = grown(values);
        }
        keys[count] = key;
        values[count] = held;
        count++;
        space();
        const next = text[at++];
        if (next === "}") {
          keys.length = count;
          values.length = count;
          return new JsonObject(keys, values);
        }
        if (next !== ",") bad("an object that doesn't end");
      }
    }
    if (c === 91) {
      at++;
      space();
      if (text.charCodeAt(at) === 93) {
        at++;
        return [];
      }
      let out = blank(8);
      let count = 0;
      for (;;) {
        const held = value(depth + 1);
        if (count === out.length) out = grown(out);
        out[count++] = held;
        space();
        const next = text[at++];
        if (next === "]") {
          out.length = count;
          return out;
        }
        if (next !== ",") bad("an array that doesn't end");
        if (count > MAX_ITEMS) bad("an array too long to read");
      }
    }
    if (c === 34) return string();
    if (text.startsWith("true", at)) return (at += 4), true;
    if (text.startsWith("false", at)) return (at += 5), false;
    if (text.startsWith("null", at)) return (at += 4), null;
    if (at >= n) bad("the end of the text");
    return number();
  };
  const out = value(0);
  space();
  if (at < n) bad("more text after the value");
  return out;
}

// What the quick reader throws at anything it leaves to the long way. Nothing else sees it.
const JSON_SLOW = { __proto__: null };

// What the quick reader does with a descriptor, worked out the first time it meets one and
// kept on it under a symbol, which nothing that reads a descriptor's own names sees.
const JSON_PLAN = Symbol("plan");
const PLAN_OPT = 1;
const PLAN_PATCH = 2;
const PLAN_LIST = 3;
const PLAN_REC = 4;
const PLAN_OTHER = 5;

function jsonPlan(d, types) {
  let plan = { __proto__: null, kind: PLAN_OTHER, inner: null, fields: null, names: null };
  if (hasOwn(d, "opt")) plan = { __proto__: null, kind: PLAN_OPT, inner: d.opt, fields: null, names: null };
  else if (hasOwn(d, "patch")) plan = { __proto__: null, kind: PLAN_PATCH, inner: d.patch, fields: null, names: null };
  else if (hasOwn(d, "list")) plan = { __proto__: null, kind: PLAN_LIST, inner: d.list, fields: null, names: null };
  else if (hasOwn(d, "rec")) {
    // Each field's name as JSON text writes one that needs no escape, the quotes included.
    // A record with a name that would need one is left to the long way.
    const fields = types[d.rec].fields;
    const names = blank(fields.length);
    let plainNames = true;
    for (let i = 0; i < fields.length; i++) {
      const wire = fields[i][2];
      if (!/^[\x20\x21\x23-\x5b\x5d-\x7e]*$/.test(wire)) plainNames = false;
      names[i] = `"${wire}"`;
    }
    if (plainNames) plan = { __proto__: null, kind: PLAN_REC, inner: null, fields, names };
  }
  d[JSON_PLAN] = plan;
  return plan;
}

/**
 * `text` read as descriptor `top` in one pass, into the plain form, for the text nearly
 * every caller sends: a record's properties in its fields' order, each of the kind its
 * field wants. It builds no tree of what the text holds and walks nothing twice, which
 * was a fifth of what a request to the benchmark's server allocated (decision 0079).
 *
 * It reads nothing the long way wouldn't read the same. Anything else, it gives up on
 * (`JSON_SLOW`, or the `WrongShape` of a value that doesn't fit): a property out of order,
 * unknown or given twice, a name written with an escape, a tuple, a set, a map, a
 * `Result`, an enum with data, and a text that isn't JSON. `json_read` then reads the text
 * again the long way, which reads those and says where a wrong one is wrong. A change to
 * what `jsonParse` or `jsonIn` accept is a change here, and `tests/host/json-quick` holds
 * the two to one answer.
 */
function jsonQuick(text, top, cx, strict) {
  let at = 0;
  const n = text.length;
  const types = cx.types;
  // Whether `word` is what the text holds from where the reader stands: a short word, so
  // a character at a time, which the engine compiles to less than a call.
  const here = (word) => {
    for (let i = 0; i < word.length; i++) if (text.charCodeAt(at + i) !== word.charCodeAt(i)) return false;
    return true;
  };
  const slow = () => {
    throw JSON_SLOW;
  };
  const space = () => {
    for (;;) {
      const c = text.charCodeAt(at);
      if (c !== 32 && c !== 10 && c !== 9 && c !== 13) return;
      at++;
    }
  };
  // A string and a number, as `jsonParse` reads each.
  const string = () => {
    at++;
    let from = at;
    let out = "";
    for (;;) {
      JSON_PLAIN.lastIndex = at;
      JSON_PLAIN.test(text);
      at = JSON_PLAIN.lastIndex;
      if (at >= n) slow();
      const c = text.charCodeAt(at++);
      if (c === 34) return out === "" ? text.slice(from, at - 1) : out + text.slice(from, at - 1);
      if (c < 32) slow();
      out += text.slice(from, at - 1);
      const e = text[at++];
      if (e === "u") {
        const hex = text.slice(at, at + 4);
        if (!/^[0-9a-fA-F]{4}$/.test(hex)) slow();
        out += String.fromCharCode(parseInt(hex, 16));
        at += 4;
      } else {
        const plain = e === undefined ? undefined : JSON_ESCAPES[e];
        if (plain === undefined) slow();
        out += plain;
      }
      from = at;
    }
  };
  const number = () => {
    JSON_NUMBER.lastIndex = at;
    const m = JSON_NUMBER.exec(text);
    if (m === null || m[0].length > 400) slow();
    at += m[0].length;
    if (m[2] === undefined && m[3] === undefined && m[0].length > 15) {
      const big = BigInt(m[0]);
      if (big > 9007199254740991n || big < -9007199254740991n) return big;
    }
    return Number(m[0]);
  };
  // A value that is no object and no array.
  const scalar = () => {
    const c = text.charCodeAt(at);
    if (c === 34) return string();
    if (c === 116 && here("true")) return (at += 4), true;
    if (c === 102 && here("false")) return (at += 5), false;
    if (c === 110 && here("null")) return (at += 4), null;
    if (c === 123 || c === 91 || at >= n) slow();
    return number();
  };
  // `depth` is how deep in the text, as `jsonParse` counts it.
  const value = (d, depth) => {
    if (depth > JSON_DEPTH) slow();
    space();
    if (typeof d === "string") return jsonIn(d, scalar(), cx, null, depth, strict);
    const plan = d[JSON_PLAN] ?? jsonPlan(d, types);
    const c = text.charCodeAt(at);
    switch (plan.kind) {
      case PLAN_REC: {
        if (c !== 123) slow();
        at++;
        const fields = plan.fields;
        const names = plan.names;
        const count = fields.length;
        const out = blank(count);
        space();
        let i = 0;
        let more = text.charCodeAt(at) !== 125;
        if (!more) at++;
        while (more) {
          // The property here is the next field's, or that field was left out (a `None`,
          // a `Keep`) and it is a later one's. A reader that isn't strict looks for a
          // field left out under its other spellings, which this doesn't, so for it no
          // field may be left out.
          for (;;) {
            if (i === count) slow();
            if (here(names[i])) break;
            if (!strict) slow();
            out[i] = jsonIn(fields[i][1], undefined, cx, null, depth + 1, strict);
            i++;
          }
          at += names[i].length;
          space();
          if (text.charCodeAt(at++) !== 58) slow();
          out[i] = value(fields[i][1], depth + 1);
          i++;
          space();
          const next = text.charCodeAt(at++);
          if (next === 125) more = false;
          else if (next !== 44) slow();
          else space();
        }
        for (; i < count; i++) {
          if (!strict) slow();
          out[i] = jsonIn(fields[i][1], undefined, cx, null, depth + 1, strict);
        }
        return out;
      }
      case PLAN_LIST: {
        if (c !== 91) slow();
        at++;
        space();
        if (text.charCodeAt(at) === 93) return at++, [];
        let out = blank(8);
        let count = 0;
        for (;;) {
          const held = value(plan.inner, depth + 1);
          if (count === out.length) out = grown(out);
          out[count++] = held;
          space();
          const next = text.charCodeAt(at++);
          if (next === 93) {
            out.length = count;
            return out;
          }
          if (next !== 44 || count >= MAX_ITEMS) slow();
        }
      }
      case PLAN_OPT:
        if (c === 110 && here("null")) return (at += 4), undefined;
        return value(plan.inner, depth);
      case PLAN_PATCH:
        if (c === 110 && here("null")) return (at += 4), [1];
        return [2, value(plan.inner, depth)];
    }
    // An enum with no data is its case's name. The rest are read the long way.
    return jsonIn(d, scalar(), cx, null, depth, strict);
  };
  const out = value(top, 0);
  space();
  if (at < n) slow();
  return out;
}

// What a JSON value is, for a message.
function jsonKind(v) {
  if (v === null) return "`null`";
  if (v instanceof JsonObject) return "an object";
  if (isArray(v)) return "an array";
  if (typeof v === "string") return "a string";
  if (typeof v === "bigint") return `\`${v}\``;
  // A number that reading changed is said to be that: the digits it has now aren't the
  // ones that were written.
  if (typeof v === "number" && v - v !== 0) return "a number too large for a `double`";
  if (typeof v === "number" && isInteger(v) && !isSafeInteger(v)) return "a whole number past 2^53 written with a fraction or an exponent";
  return `\`${v}\``;
}

const isSafeInteger = Number.isSafeInteger;
// A name with its case, `_` and `-` set aside.
const looseName = (s) => s.replace(/[_-]/g, "").toLowerCase();

// The name in `names` that `key` is most likely a slip for, if one is close: the number
// of changes between them is small beside their length.
function nearestName(key, names) {
  // A name far longer than any field's is near none of them, and the search costs its
  // length times theirs: one unknown name of a megabyte held a server for 1.3 seconds.
  if (key.length > 64) return null;
  const k = looseName(key);
  let best = null;
  let fewest = Math.max(1, Math.floor(k.length / 3)) + 1;
  for (const name of names) {
    const m = looseName(name);
    let row = [];
    for (let j = 0; j <= m.length; j++) row[j] = j;
    for (let i = 1; i <= k.length; i++) {
      const next = [i];
      for (let j = 1; j <= m.length; j++) next[j] = Math.min(row[j] + 1, next[j - 1] + 1, row[j - 1] + (k[i - 1] === m[j - 1] ? 0 : 1));
      row = next;
    }
    if (row[m.length] < fewest) {
      fewest = row[m.length];
      best = name;
    }
  }
  return best;
}

// Where a value is, for a message. A first reading keeps no place (`null`): one that
// fails is read again with them (`json_read`), so that a reading that succeeds, which
// nearly every one does, builds no text it then throws away.
const under = (path, key) => (path === null ? null : `${path}.${key}`);
const nth = (path, i) => (path === null ? null : `${path}[${i}]`);

function jsonWrong(d, v, cx, path) {
  throw new WrongShape(path, v === undefined ? "nothing" : jsonKind(v), said(d, cx.types));
}

// An object's properties for `fields` (each `[name, descriptor, name in JSON]`), into the
// plain form: a property for each field, none given twice, none unknown when `strict`.
function jsonFields(fields, v, cx, path, depth, strict, shown, skip) {
  const n = fields.length;
  const keys = v.keys;
  const out = blank(n);
  // Most often each property is its field's, in the fields' order. Then none is given
  // twice and none is unknown (no two fields have one name), and there is nothing to find.
  let inOrder = keys.length === n;
  for (let i = 0; inOrder && i < n; i++) inOrder = keys[i] === fields[i][2];
  if (inOrder) {
    for (let i = 0; i < n; i++) out[i] = jsonIn(fields[i][1], v.values[i], cx, under(path, keys[i]), depth + 1, strict);
    return out;
  }
  // Which property is each field's, first: an unknown one is said before a missing one,
  // since a slip in a name is both.
  const at = blank(n);
  const used = blank(keys.length);
  for (let i = 0; i < n; i++) {
    const wire = fields[i][2];
    let found = -1;
    for (let k = 0; k < keys.length; k++) {
      if (keys[k] !== wire) continue;
      if (found >= 0) throw new WrongShape(under(path, wire), "it twice", `one \`${wire}\``);
      found = k;
    }
    if (found < 0 && !strict) {
      const loose = looseName(wire);
      for (let k = 0; k < keys.length; k++) {
        if (looseName(keys[k]) !== loose) continue;
        if (found >= 0) throw new WrongShape(under(path, wire), `both \`${keys[found]}\` and \`${keys[k]}\``, `one \`${wire}\``);
        found = k;
      }
    }
    if (found >= 0) used[found] = true;
    at[i] = found;
  }
  if (strict) {
    for (let k = 0; k < keys.length; k++) {
      if (used[k] || keys[k] === skip) continue;
      const nearest = nearestName(keys[k], fields.map((f) => f[2]));
      const near = nearest === null ? "" : `; the nearest is \`${nearest}\``;
      const named = keys[k].length > 40 ? keys[k].slice(0, 40) + "…" : keys[k];
      throw new WrongShape(under(path, named), "a property it doesn't have", `a property of ${shown}${near}`);
    }
  }
  for (let i = 0; i < n; i++) {
    // A property left out: `None`, or `Keep`; anything else is missing.
    out[i] = at[i] < 0 ? jsonIn(fields[i][1], undefined, cx, under(path, fields[i][2]), depth + 1, strict) : jsonIn(fields[i][1], v.values[at[i]], cx, under(path, keys[at[i]]), depth + 1, strict);
  }
  return out;
}

/**
 * A JSON value into the plain form of descriptor `d`, or throws `WrongShape`. Every array
 * it makes has its items as its own before they are written (`blank`, or a literal).
 */
function jsonIn(d, v, cx, path, depth, strict) {
  const types = cx.types;
  if (typeof d === "string") {
    if (d === "long") {
      // A whole number written plainly is read exactly, however large (`BigInt`). One
      // written with a fraction or an exponent has been through a `double`: past 2^53
      // that has lost digits already, so it is refused, where it used to be taken wrong.
      const big = typeof v === "bigint" ? v : typeof v === "number" && isSafeInteger(v) ? BigInt(v) : jsonWrong(d, v, cx, path);
      return asIntN(64, big) === big ? big : jsonWrong(d, v, cx, path);
    }
    if (d === "double" || d === "float") {
      // `1e400` is no `double`: read as infinity, it would be written back as `null`.
      const x = typeof v === "number" ? v : typeof v === "bigint" ? Number(v) : jsonWrong(d, v, cx, path);
      // And `1e39` is no `float`, which holds up to about 3.4e38.
      if (d === "float" && x - x === 0 && fround(x) - fround(x) !== 0) throw new WrongShape(path, "a number too large for a `float`", "float");
      return x - x === 0 ? x : jsonWrong(d, v, cx, path);
    }
    if (d === "void") return undefined;
    if (d === "bytes" || typeof v === "bigint" || !FITS[d](v)) jsonWrong(d, v, cx, path);
    return v;
  }
  if (hasOwn(d, "opt")) return v === undefined || v === null ? undefined : jsonIn(d.opt, v, cx, path, depth, strict);
  if (hasOwn(d, "patch")) {
    if (v === undefined) return [0];
    if (v === null) return [1];
    return [2, jsonIn(d.patch, v, cx, path, depth, strict)];
  }
  if (hasOwn(d, "list") || hasOwn(d, "tuple") || hasOwn(d, "set")) {
    if (!isArray(v)) jsonWrong(d, v, cx, path);
    if (hasOwn(d, "tuple") && v.length !== d.tuple.length) throw new WrongShape(path, `an array of ${v.length}`, said(d, types));
    const out = blank(v.length);
    const seen = hasOwn(d, "set") ? new JsSet() : null;
    const one = hasOwn(d, "list") ? d.list : hasOwn(d, "set") ? d.set : null;
    for (let i = 0; i < v.length; i++) {
      const item = jsonIn(one ?? d.tuple[i], v[i], cx, nth(path, i), depth + 1, strict);
      if (seen) {
        const text = keyText(item);
        if (apply(setHas, seen, [text])) throw new WrongShape(nth(path, i), "an item it already gave", said(d, types));
        apply(setAdd, seen, [text]);
      }
      out[i] = item;
    }
    return out;
  }
  if (hasOwn(d, "res")) {
    if (!(v instanceof JsonObject)) jsonWrong(d, v, cx, path);
    const get = (name) => {
      let found;
      for (let k = 0; k < v.keys.length; k++) {
        if (v.keys[k] !== name) continue;
        if (found !== undefined) throw new WrongShape(under(path, name), "it twice", `one \`${name}\``);
        found = v.values[k];
      }
      return found;
    };
    const ok = get("ok");
    if (ok === true) return [0, jsonIn(d.res[0], get("value"), cx, under(path, "value"), depth + 1, strict)];
    if (ok === false) return [1, jsonIn(d.res[1], get("error"), cx, under(path, "error"), depth + 1, strict)];
    throw new WrongShape(under(path, "ok"), ok === undefined ? "nothing" : jsonKind(ok), "bool");
  }
  if (hasOwn(d, "map")) {
    // Keyed by strings, an object; by anything else, an array of pairs.
    const object = d.map[0] === "string";
    if (object ? !(v instanceof JsonObject) : !isArray(v)) jsonWrong(d, v, cx, path);
    const n = object ? v.keys.length : v.length;
    const keys = blank(n);
    const values = blank(n);
    const seen = new JsSet();
    for (let i = 0; i < n; i++) {
      let key;
      let item;
      let at;
      if (object) {
        key = v.keys[i];
        item = v.values[i];
        at = under(path, key);
      } else {
        const pair = v[i];
        if (!isArray(pair) || pair.length !== 2) throw new WrongShape(nth(path, i), jsonKind(pair), `(${said(d.map[0], types)}, ${said(d.map[1], types)})`);
        key = jsonIn(d.map[0], pair[0], cx, nth(nth(path, i), 0), depth + 2, strict);
        item = pair[1];
        at = nth(nth(path, i), 1);
      }
      const text = keyText(key);
      if (apply(setHas, seen, [text])) throw new WrongShape(object ? at : nth(nth(path, i), 0), "a key it already gave", said(d, types));
      apply(setAdd, seen, [text]);
      keys[i] = key;
      values[i] = jsonIn(d.map[1], item, cx, at, depth + 1, strict);
    }
    return [keys, values];
  }
  if (hasOwn(d, "rec")) {
    if (!(v instanceof JsonObject)) jsonWrong(d, v, cx, path);
    const t = types[d.rec];
    return jsonFields(t.fields, v, cx, path, depth, strict, t.name, null);
  }
  if (hasOwn(d, "enum")) {
    const t = types[d.enum];
    const data = hasOwn(t, "data");
    if (data && !(v instanceof JsonObject)) jsonWrong(d, v, cx, path);
    let name = v;
    if (data) {
      name = undefined;
      for (let k = 0; k < v.keys.length; k++) {
        if (v.keys[k] !== "kind") continue;
        if (name !== undefined) throw new WrongShape(under(path, "kind"), "it twice", "one `kind`");
        name = v.values[k];
      }
    }
    let k = -1;
    for (let i = 0; i < t.cases.length && typeof name === "string"; i++) if (t.cases[i] === name) k = i;
    if (k < 0) {
      const what = typeof name === "string" ? `"${name.length > 40 ? name.slice(0, 40) + "…" : name}"` : name === undefined ? "nothing" : jsonKind(name);
      throw new WrongShape(data ? under(path, "kind") : path, what, `one of ${t.name}'s cases`);
    }
    if (!data) return k;
    const fields = jsonFields(t.data[k] ?? [], v, cx, path, depth, strict, `${t.name}.${t.cases[k]}`, "kind");
    const out = blank(fields.length + 1);
    out[0] = k;
    for (let i = 0; i < fields.length; i++) out[i + 1] = fields[i];
    return out;
  }
  return jsonWrong(d, v, cx, path);
}

/** The plain form of descriptor `d`, written as JSON text. `undefined` for a `None`. */
function jsonOut(d, v, cx) {
  const types = cx.types;
  const text = (s) => apply(stringify, JSON, [s]);
  if (typeof d === "string") {
    if (d === "string") return text(v);
    if (d === "bool") return v ? "true" : "false";
    if (d === "long") return `${v}`;
    if (d === "void") return "null";
    // JSON has no number for these. Written as they are, no reader of JSON takes them, and
    // `json_finite` never lets them out.
    if (!Number.isFinite(v)) cx.odd = true;
    return `${v}`;
  }
  if (hasOwn(d, "opt")) return v === undefined ? undefined : jsonOut(d.opt, v, cx);
  if (hasOwn(d, "patch")) return v[0] === 0 ? undefined : v[0] === 1 ? "null" : jsonOut(d.patch, v[1], cx);
  if (hasOwn(d, "list") || hasOwn(d, "tuple") || hasOwn(d, "set")) {
    let out = "[";
    for (let i = 0; i < v.length; i++) {
      const each = hasOwn(d, "list") ? d.list : hasOwn(d, "set") ? d.set : d.tuple[i];
      out += (i ? "," : "") + (jsonOut(each, v[i], cx) ?? "null");
    }
    return out + "]";
  }
  if (hasOwn(d, "res")) {
    return v[0] === 0
      ? `{"ok":true,"value":${jsonOut(d.res[0], v[1], cx) ?? "null"}}`
      : `{"ok":false,"error":${jsonOut(d.res[1], v[1], cx) ?? "null"}}`;
  }
  if (hasOwn(d, "map")) {
    const object = d.map[0] === "string";
    let out = object ? "{" : "[";
    for (let i = 0; i < v[0].length; i++) {
      const x = jsonOut(d.map[1], v[1][i], cx) ?? "null";
      out += (i ? "," : "") + (object ? `${text(v[0][i])}:${x}` : `[${jsonOut(d.map[0], v[0][i], cx) ?? "null"},${x}]`);
    }
    return out + (object ? "}" : "]");
  }
  const fieldsOf = (fields, from, first) => {
    let out = first;
    for (let i = 0; i < fields.length; i++) {
      const x = jsonOut(fields[i][1], v[from + i], cx);
      // A `None` and a `Keep` are left out.
      if (x !== undefined) out += (out === "" ? "" : ",") + `${text(fields[i][2])}:${x}`;
    }
    return `{${out}}`;
  };
  if (hasOwn(d, "rec")) return fieldsOf(types[d.rec].fields, 0, "");
  if (hasOwn(d, "enum")) {
    const t = types[d.enum];
    if (!hasOwn(t, "data")) return text(t.cases[v]);
    return fieldsOf(t.data[v[0]] ?? [], 1, `"kind":${text(t.cases[v[0]])}`);
  }
  return "null";
}

// The module's JSON descriptors (`cairn.json`): one a line, then the types they name.
function makeJson(module) {
  let table = null;
  const load = () => {
    if (table === null) {
      const lines = sectionLines(module, "cairn.json").map((l) => JSON.parse(l));
      const types = lines.at(-1)?.types ?? {};
      table = {
        descs: lines.slice(0, -1),
        cx: { __proto__: null, types, odd: false },
      };
    }
    return table;
  };
  return {
    // A value with no `double` in it, and the arguments of a tool and of a query, which refuse
    // a number that JSON hasn't got where they are read (decision 0112).
    json_write: (plain, k) => {
      const t = load();
      return jsonOut(t.descs[k], plain, t.cx) ?? "null";
    },
    // @region asked-finite: left out of a module that asks for none of it (`ASKED_FOR`).
    // Any other: a number that JSON hasn't got is the program's own mistake, and `null` in its
    // place would hide it from whoever reads the text (decision 0141).
    json_finite: (plain, k) => {
      const t = load();
      t.cx.odd = false;
      const text = jsonOut(t.descs[k], plain, t.cx) ?? "null";
      if (!t.cx.odd) return text;
      // Where it is: the keys and the places in lists that lead to the first one.
      const at = [];
      let key = "";
      for (const [part] of text.matchAll(/"(?:[^"\\]|\\.)*"|[[\]{},:]|[^",\]}]+/g)) {
        if (part === "[") at.push(0);
        else if (part === "{") at.push("");
        else if (part === "]" || part === "}") at.pop();
        else if (part === ":") at[at.length - 1] = `.${JSON.parse(key)}`;
        else if (part === "," && typeof at.at(-1) === "number") at[at.length - 1]++;
        else if (/^-?[NI]/.test(part)) {
          const place = at.map((a) => (typeof a === "number" ? `[${a}]` : a)).join("");
          throw new CairnPanic(`JSON has no number for \`${part}\`${place === "" ? "" : `, at \`$${place}\``}`, { module });
        }
        key = part;
      }
      return text;
    },
    // @end asked-finite
    // `Result<T, JsonError>` in the plain form: the value, or where and why it isn't one.
    json_read: (text, k, strict) => {
      const t = load();
      try {
        return [0, jsonQuick(text, t.descs[k], t.cx, strict !== 0)];
      } catch (e) {
        // Not what the quick reader reads: the long way reads it, or says why it isn't one.
        if (e !== JSON_SLOW && !(e instanceof WrongShape)) throw e;
      }
      try {
        const read = jsonParse(text);
        try {
          return [0, jsonIn(t.descs[k], read, t.cx, null, 0, strict !== 0)];
        } catch (e) {
          if (!(e instanceof WrongShape)) throw e;
          // It isn't one. Read again, keeping where each value is, to say where.
          return [0, jsonIn(t.descs[k], read, t.cx, "$", 0, strict !== 0)];
        }
      } catch (e) {
        if (!(e instanceof WrongShape)) throw e;
        return [1, [e.path, e.wanted, e.what]];
      }
    },
  };
}
// @end json

// @region host: left out of a module that calls none of these (`loader_js_for`).
// The loader's own functions that the standard library's namespaces call as `Host.X`
// (decision 0077): the wall clock and the clock that never goes backwards, in nanoseconds,
// and numbers from the host's cryptographic generator. With `clock: "virtual"`, which
// `cairn test` passes, the clock starts at 2026-01-01T00:00:00Z and moves only when every task waits:
// a sleep is a timer the loader fires, earliest first, once nothing else can run. With
// `seed`, numbers come from a seeded generator, the same on every run.
function makeHost(options, memory) {
  const virtual = options.clock === "virtual";
  let wall = 1767225600000n * 1000000n;
  let mono = 0n;
  const timers = [];
  let ticking = false;
  const tick = () => {
    // @region llm-asks-clock: left out with the llm-test region.
    // While a real question is out, no task's wait is over: a test that gives a model ten
    // seconds is recorded as it will be replayed, with the answer there first.
    if (options.asks?.busy()) return void setTimeout(tick, 5);
    // @end llm-asks-clock
    ticking = false;
    timers.sort((a, b) => (a.at < b.at ? -1 : a.at > b.at ? 1 : 0));
    const next = timers.shift();
    if (!next) return;
    wall += next.at - mono;
    mono = next.at;
    next.fire();
    if (timers.length && !ticking) {
      ticking = true;
      setTimeout(tick, 0);
    }
  };
  const nowNanos = virtual ? () => wall : () => BigInt(Date.now()) * 1000000n;
  const start = typeof performance === "object" ? performance.now() : Date.now();
  const elapsed = () => (typeof performance === "object" ? performance.now() : Date.now()) - start;
  const monotonicNanos = virtual ? () => mono : () => BigInt(Math.round(elapsed() * 1e6));
  // A promise that settles after `nanos`, and a way to settle it sooner (when cancelled).
  const timer = (nanos) => {
    let fire;
    const done = new Promise((resolve) => (fire = resolve));
    if (virtual) {
      const entry = { at: mono + (nanos > 0n ? nanos : 0n), fire };
      timers.push(entry);
      if (!ticking) {
        ticking = true;
        setTimeout(tick, 0);
      }
      return { done, stop: () => { const i = timers.indexOf(entry); if (i >= 0) timers.splice(i, 1); fire(); } };
    }
    let left = Number(nanos > 0n ? nanos : 0n) / 1e6;
    let handle;
    const wait = () => {
      const step = Math.min(left, 2147483647);
      left -= step;
      handle = setTimeout(() => (left > 0 ? wait() : fire()), step);
    };
    wait();
    return { done, stop: () => { clearTimeout(handle); fire(); } };
  };
  // 32 random bits: the host's generator, or a seeded sfc32.
  let bits;
  if (options.seed !== undefined) {
    let s = Number(options.seed) >>> 0;
    const mix = () => {
      s = (s + 0x9e3779b9) >>> 0;
      let z = s;
      z = Math.imul(z ^ (z >>> 16), 0x85ebca6b) >>> 0;
      z = Math.imul(z ^ (z >>> 13), 0xc2b2ae35) >>> 0;
      return (z ^ (z >>> 16)) >>> 0;
    };
    let a = mix(), b = mix(), c = mix(), d = mix();
    bits = () => {
      const t = (((a + b) >>> 0) + d) >>> 0;
      d = (d + 1) >>> 0;
      a = b ^ (b >>> 9);
      b = (c + (c << 3)) >>> 0;
      c = ((c << 21) | (c >>> 11)) >>> 0;
      c = (c + t) >>> 0;
      return t;
    };
  } else {
    const pool = new Uint32Array(64);
    let used = pool.length;
    bits = () => {
      if (used === pool.length) {
        globalThis.crypto.getRandomValues(pool);
        used = 0;
      }
      return pool[used++];
    };
  }
  // Uniform in [min, max), by rejection, so no number is likelier than another.
  const randomInt = (min, max) => {
    const range = max - min;
    if (range <= 0) return min;
    const limit = Math.floor(4294967296 / range) * range;
    let x;
    do x = bits(); while (x >= limit);
    return min + (x % range);
  };
  const randomDouble = () => ((bits() >>> 5) * 67108864 + (bits() >>> 6)) / 9007199254740992;
  // Bytes as text, each sequence that isn't UTF-8 read as U+FFFD, as a browser's `text()`
  // reads a body (decision 0082): a body sent as bytes, read with `Text()`.
  const forgiving = new TextDecoder("utf-8", { ignoreBOM: true });
  const textLossy = (ptr, length) => {
    const bytes = new Uint8Array(memory().buffer, ptr >>> 0, length);
    // Not every engine decodes straight from a buffer that can grow.
    return forgiving.decode(bytes.buffer.resizable ? bytes.slice() : bytes);
  };
  return {
    timer,
    imports: {
      host_now_nanos: nowNanos,
      host_monotonic_nanos: monotonicNanos,
      host_random_int: randomInt,
      host_random_double: randomDouble,
      host_text_lossy: textLossy,
    },
  };
}
// @end host

function makeOutput() {
  if (isNode) {
    return {
      print: (s) => process.stdout.write(s + "\n"),
      write: (s) => process.stdout.write(s),
      flush: () => {},
    };
  }
  if (HOST === "deno") {
    const bytes = new TextEncoder();
    const put = (s) => {
      const b = bytes.encode(s);
      for (let at = 0; at < b.length; ) at += Deno.stdout.writeSync(b.subarray(at));
    };
    return { print: (s) => put(s + "\n"), write: put, flush: () => {} };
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
  // Encoded, so a file name with `#`, `?` or `%` isn't read as part of a URL.
  const url = new URL(encodeURIComponent(WASM_FILE), import.meta.url);
  if (isNode) {
    const { readFile } = await import("node:fs/promises");
    return readFile(url);
  }
  if (HOST === "deno" && url.protocol === "file:") return Deno.readFile(url);
  const response = await fetch(url);
  return response.arrayBuffer();
}

// What a host may say of a run, all of it, whether or not this program has a use for it: a
// host says the same of every program it runs.
const OPTIONS = ["grant", "modules", "secrets", "env", "llm", "database", "files", "trace", "args", "input", "output", "log", "logLevel", "serve", "steps", "clock", "seed", "module", "bytes"];
// Refuses the parts of `given` that nothing reads (decision 0141): `{ step: 5 }` was a run
// with no limit. `ours` are the loader's own, which it says to itself.
const onlyThese = (what, given, names, ours = []) => {
  for (const key of Reflect.ownKeys(Object(given ?? {}))) {
    if (!names.includes(key) && !ours.includes(key)) throw new CairnHostError(`${what} has no \`${String(key)}\`: it takes \`${names.join("`, `")}\``);
  }
};

/**
 * Compiles and instantiates the module. Returns its exports, the output sink, and `call`,
 * which runs one of the exports by name and resolves to what it gives: use it for anything
 * that may wait (`call("main")`), since a program that waits has to be entered through it.
 */
export async function instantiate(given = {}) {
  // Only what the caller passed counts, never what an object inherits: a polluted
  // `Object.prototype.grant` must not grant anything (decision 0068).
  const options = Object.create(null);
  // What every instance a server makes shares: `spent`, what this run has spent on the models
  // the host names, which no request starts again (decision 0114), `filesReady`, and whoever
  // reads the input.
  const ours = ["serving", "seated", "late", "hides", "buffers", "spent", "filesReady", "reader", "typed"];
  // @region evals-options: left out with the evals region.
  ours.push("evals");
  // @end evals-options
  // @region llm-asks: left out with the llm-test region.
  // What answers a test that names a recording (decision 0115).
  ours.push("asks");
  // @end llm-asks
  onlyThese("`instantiate`", given, OPTIONS, ours);
  // Each one that was looked at, listed or not: `Object.assign` leaves out what isn't listed.
  for (const key of Reflect.ownKeys(Object(given ?? {}))) options[key] = given[key];
  // @region llm-options: left out with the llm region (`loader_js_for`).
  try {
    // `cairn test` names none: `llm: "test"`, which `cairn:llm` answers itself.
    options.spent ??= llmLimits(options.llm === "test" ? undefined : options.llm);
  } catch (e) {
    throw new CairnHostError(e.message);
  }
  // @end llm-options
  // @region calls-options: left out with the calls region (`loader_js_for`).
  // What is given a line for each call out of the program as it ends (decision 0133).
  if (options.trace !== undefined && typeof options.trace !== "function") throw new CairnHostError("`trace` is a function, given a line for each call");
  // @end calls-options
  // @region kept-options: left out with the db and the files regions (`loader_js_for`).
  // The program's one database (decision 0113): `{ file: "data/shop.db", root: "/srv/shop",
  // seconds: 10 }`, a file, the folder it must be in, and how long one statement may run.
  onlyThese("`database`", options.database, ["file", "root", "seconds"], ["memory"]);
  // @end kept-options
  // @region files-options: left out with the files region (`loader_js_for`).
  // Where a path of the program's starts from, and what decides how it is run, which it is
  // never let write to (decision 0132): `{ folder: "/srv/shop", program: ["cairn.toml"] }`.
  onlyThese("`files`", options.files, ["folder", "program"], ["test", "under"]);
  // @end files-options
  // @region args-options: left out with the args region (`loader_js_for`).
  // What the program is handed as it starts: `["data", "--all"]`, its `args`.
  if (options.args !== undefined && !(isArray(options.args) && options.args.every((a) => typeof a === "string"))) throw new CairnHostError("`args` is a list of texts, what the program is handed as it starts");
  // @end args-options
  // `options.module` is the module already compiled: an edge worker imports it, since a
  // worker may not compile WebAssembly from bytes. `options.bytes` is a module the caller
  // already holds (the playground compiles one in the browser); otherwise it's the .wasm
  // file next to this loader.
  // Engines with JS String Builtins use the options below; older ones, and a module
  // compiled elsewhere, use the imports further down instead.
  const module =
    options.module ??
    (await WebAssembly.compile(options.bytes ?? (await readModule()), {
      builtins: ["js-string"],
      importedStringConstants: "'",
    }));
  compiled = module;
  // What the program needs of its host is checked here, once, before any of it runs
  // (decision 0046): a program that waits is refused on a host that can't (decision 0047).
  const needed = needs(module);
  const waiting = needed.includes("jspi");
  if (waiting && !canWait) {
    throw new CairnHostError(
      "this program waits for a task (`await`), and this host can't pause WebAssembly while " +
        "a promise settles: it has no JavaScript Promise Integration (`WebAssembly.Suspending`). " +
        "Node has it from 24.20",
    );
  }
  const unknown = needed.find((name) => name !== "jspi");
  if (unknown !== undefined) {
    throw new CairnHostError(
      `this program needs \`${unknown}\` of its host, which this loader doesn't know: ` +
        "it was built by a newer compiler than the loader beside it",
    );
  }
  // Nothing is granted unless the host says so (decision 0063): `options.grant` lists the
  // capabilities it gives this program. One the program declares and the host doesn't
  // grant stops it here, before any of it runs.
  const granted = Array.isArray(options.grant) ? options.grant.filter((g) => typeof g === "string") : [];
  // A setting is granted by its name, so plain `Env`, every one the host has, isn't a grant.
  if (granted.includes("Env")) throw new CairnHostError("`Env` is granted by name, one setting at a time: `Env(PORT)`");
  // A secret the host names is one the program may ask for (decision 0100).
  const secrets = secretRules(options.secrets);
  for (const name of secrets.keys()) granted.push(`Env(${name})`);
  // @region llm-kept: left out with the secrets region (`loader_js_for`).
  keysKept(options.llm, Array.isArray(options.grant) ? options.grant : []);
  // @end llm-kept
  const parents = parentsOf(module);
  // With `typed`, the grants are what a command line says.
  const wrong = options.typed === true ? unplaced(granted, parents) : undefined;
  if (wrong !== undefined) throw new CairnHostError(wrong);
  // With `late`, which is `cairn test`'s, whatever calls it is stopped there.
  const missing = options.late === true ? [] : ungranted(module, granted);
  if (missing.length > 0) {
    const names = missing.map((c) => `\`${c}\``);
    const list = names.length === 1 ? names[0] : names.slice(0, -1).join(", ") + " and " + names.at(-1);
    throw new CairnHostError(`this program uses ${list}, which its host doesn't grant`, missing);
  }
  // @region files-ready: left out with the files region (`loader_js_for`).
  // The folders it was granted, found once for every instance a server makes. A page may have
  // the whole loader, for whatever a visitor writes: only a program with files looks for them.
  if (WebAssembly.Module.imports(module).some((i) => i.module === "js:cairn:files")) {
    try {
      options.filesReady ??= await filesReady(granted, options.files, options.database, import.meta.url);
    } catch (e) {
      throw new CairnHostError(e.message);
    }
  }
  // @end files-ready
  // @region stdin-ready: left out with the stdin region (`loader_js_for`).
  if (options.serve?.lines !== undefined) throw new CairnHostError("this program reads its input (`Stdin`), which `--listen stdio` keeps for an agent's messages");
  if (options.input !== undefined && typeof options.input !== "string") throw new CairnHostError("`input` is a text for the program to read in place of the process's own input");
  const reads = WebAssembly.Module.imports(module).some((i) => i.module === "js:cairn:stdin");
  if (reads && options.input === undefined && HOST === "web") throw new CairnHostError("this program reads its input (`Stdin`), and this host has none: give it a text, as `input`");
  options.reader ??= options.input === undefined ? (ownStdin ??= makeStdin()) : makeStdin(options.input);
  // @end stdin-ready
  // What the program's `extern`s bind, from the modules the host handed over (decision
  // 0069). While one of them is running, the program can't be entered again.
  let inJs = 0;
  const enders = [];
  // Set once the tasks exist, below: how an `async extern`'s task waits.
  let waitForExtern = null;
  // What is running now (decision 0087): the context of the task whose number the program's
  // own `cairn.task` holds, which is right whenever the program calls the host; outside any
  // task, the instance's own.
  const base = { root: rootOf(), attrs: [] };
  const contextNow = () => {
    const g = wasm["cairn.task"];
    return (g !== undefined && tasks.get(g.value)?.ctx) || base;
  };
  const logs = makeLogs(module, options, contextNow);
  // A program that serves (decision 0078): the server every instance of it shares, which
  // the first instance makes and hands to each one it starts, and this instance's place
  // in it.
  let server = null;
  let seat = null;
  const serve = () => {
    if (!server) {
      const again = (asked) => instantiate({ ...options, module, serving: server, seated: asked });
      server = options.serving ?? makeServer(options, again, (...record) => logs.emit?.(...record), (...record) => logs.panic?.(...record));
      seat = server.seat(options.serving ? options.seated : undefined);
      seat.enter = () => call("main");
      seat.cancel = () => {
        for (const task of tasks.values()) cancel(task);
      };
    }
    return seat.exports;
  };
  const bound = bindExterns(module, options.modules, {
    serve,
    context: contextNow,
    // The module's task globals, read and put back: what a lent function runs under.
    taskState: () => TASK_GLOBALS.map((g) => wasm[g]?.value),
    taskIs: (state) => {
      for (let i = 0; i < TASK_GLOBALS.length; i++) {
        const g = wasm[TASK_GLOBALS[i]];
        if (g && state[i] !== undefined) g.value = state[i];
      }
    },
    suspending: (f) => (waiting ? new WebAssembly.Suspending(f) : f),
    granted: (capability) => granted.some((g) => covers(g, capability, parents)),
    // What `Net` and `Env` were granted for, and the secrets and settings the host gave.
    grants: granted,
    secrets,
    // @region llm-hooks: left out with the llm region (`loader_js_for`).
    llm: options.llm,
    // @region llm-asks-hook: left out with the llm-test region.
    asks: options.asks,
    // @end llm-asks-hook
    limits: [options.spent],
    // @end llm-hooks
    // @region http-tape-hook: left out with the http-tape region.
    tape: options.asks?.tape,
    // @end http-tape-hook
    // @region llm-hides: left out with the secrets region (`loader_js_for`).
    // `cairn test` hands no program a key, and says here what the project's are called.
    hides: hiddenKeys(options.hides ?? options.llm, secrets),
    // @end llm-hides
    // @region evals-hooks: left out with the evals region.
    evals: options.evals,
    // @end evals-hooks
    // @region db-hooks: left out with the db region (`loader_js_for`).
    db: dbGiven(options.database, module),
    // @end db-hooks
    // @region files-hooks: left out with the files region (`loader_js_for`).
    files: options.filesReady,
    // @end files-hooks
    // @region args-hooks: left out with the args region (`loader_js_for`).
    args: options.args,
    // @end args-hooks
    // @region stdin-hooks: left out with the stdin region (`loader_js_for`).
    input: options.reader,
    // @end stdin-hooks
    settings: options.env,
    wait: (me, settled, abort, zero) => waitForExtern(me, settled, abort, zero),
    panic: (message) => {
      throw new CairnPanic(message, { module });
    },
    enter: () => inJs++,
    leave: () => inJs--,
    // The way into a function value lent to JavaScript, and the end of the instance when
    // one panics outside a binding's call (decision 0085).
    lent: (name) => wasm[name],
    broke: (error) => end(error),
    over: () => over,
    // What to do when the program ends, however it ends.
    atEnd: (f) => enders.push(f),
    // @region calls-hooks: left out with the calls region (`loader_js_for`).
    ...callHooks(options.trace, enders, contextNow),
    // @end calls-hooks
    // A host that lacks what a module of the loader's own needs, or that doesn't grant it, is
    // refused where the module is called, not when the program loads (`cairn test`, where most
    // of a file's tests never touch it). So every way out has a check of its own, at the call.
    late: options.late === true,
    // A copy each way, never a view of the module's memory (decision 0068). Neither
    // calls anything a binding could have replaced.
    bytesOut: (b) => {
      const ptr = wasm["cairn.buffer_ptr"](b) >>> 0;
      const n = wasm["cairn.buffer_len"](b);
      const out = new JsUint8Array(n);
      apply(typedSet, out, [new JsUint8Array(memoryBuffer(wasm), ptr, n)]);
      return out;
    },
    bytesIn: (src, n) => {
      const b = wasm["cairn.bytes_new"](n);
      const ptr = wasm["cairn.buffer_ptr"](b) >>> 0;
      apply(typedSet, new JsUint8Array(memoryBuffer(wasm), ptr, n), [src]);
      return b;
    },
  });
  // A string constant is imported under its own text (`importedStringConstants`): an
  // engine with the built-ins supplies it; for the others, each name is its own value.
  // Asked for by name, not listed with `WebAssembly.Module.imports`, which Safari can't do
  // for every module.
  const strings = new Proxy(Object.create(null), { get: (_, name) => (typeof name === "string" ? name : undefined) });
  // `options.output` ({ print, write, flush }) takes what the program prints, in place of
  // stdout or the console: `cairn test` uses it to keep each test's output with the test.
  const output = options.output ?? makeOutput();
  // The instance's exports, once there is one: the functions below need its memory.
  let wasm = {};
  // @region asked-utf8-kept: left out of a module that asks for none of it (`ASKED_FOR`).
  const utf8 = new TextEncoder();
  // The bytes of the text last counted, and that text (`utf8_length`).
  let encoded = null;
  let encodedOf = "";
  // Strict, and a byte-order mark is a character like any other, so text survives the trip.
  const strictUtf8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
  // @end asked-utf8-kept
  // @region asked-registry: left out of a module that asks for none of it (`ASKED_FOR`).
  const registry =
    typeof FinalizationRegistry === "function"
      ? new FinalizationRegistry(({ ptr, bytes }) => wasm["cairn.release"]?.(ptr, bytes))
      : null;
  // @end asked-registry
  // The clock and the generator the standard library's namespaces read (decision 0077).
  const hostClock = makeHost(options, () => wasm.memory);
  // No prototype on what the module imports from: an import the loader doesn't define
  // must not be found on a polluted `Object.prototype`.
  // The steps a module that counts them may take: as many as its counter starts with.
  let budget = 2n ** 63n - 1n;
  const cairn = {
    __proto__: null,
    print: (s) => output.print(s),
    write: (s) => output.write(s),
    panic: (message) => {
      throw new CairnPanic(message, { module });
    },
    ended: (message) => {
      throw new CairnEnded(message, { module });
    },
    steps_spent: () => {
      throw new CairnSteps(`the program took all ${budget} of its steps`, { module });
    },
    trap: (code) => {
      throw new CairnPanic(TRAPS[code] ?? `a bug in the compiler: trap ${code}`, { module });
    },
    // The plain form an `extern`'s values travel in (decision 0069): arrays the loader
    // makes and reads, their items defined rather than set.
    js_array_of: (n) => blank(n),
    ...logs.imports,
    ...hostClock.imports,
    ...makeJson(module),
    js_same: (a, b) => (a === b ? 1 : 0),
    js_set: (a, i, v) => {
      a[i] = v;
    },
    js_at: (a, i) => a[i],
    js_len: (a) => a.length,
    js_is_undefined: (v) => (v === undefined ? 1 : 0),
    js_undefined: () => undefined,
    js_from_i32: (n) => n,
    js_from_i64: (n) => n,
    js_from_f64: (n) => n,
    js_from_bool: (b) => b !== 0,
    js_to_i32: (v) => v,
    js_to_i64: (v) => v,
    js_to_f64: (v) => v,
    js_to_bool: (v) => (v ? 1 : 0),
    int_to_string: (n) => String(n),
    long_to_string: (n) => String(n),
    float_to_string: floatToString,
    double_to_string: (n) => String(n),
    fmod: (a, b) => a % b,
    pow: Math.pow,
    log: Math.log,
    exp: Math.exp,
    // @region asked-parse: left out of a module that asks for none of it (`ASKED_FOR`).
    // Whole numbers: digits with an optional sign. Decimals: as Cairn writes them.
    parse_ok: (s, kind) => {
      // A number too big for a `double` doesn't fit the type, so it isn't one.
      if (kind === 2) {
        // Written so it can't backtrack: a long run of digits takes linear time (decision 0068).
        const ok = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(s) && Number.isFinite(Number(s));
        return ok ? 1 : 0;
      }
      if (!/^[+-]?\d+$/.test(s)) return 0;
      const n = BigInt(s);
      const bits = kind === 0 ? 31n : 63n;
      return n >= -(1n << bits) && n < 1n << bits ? 1 : 0;
    },
    // @end asked-parse
    parse_long: (s) => BigInt(s),
    // @region asked-assert: left out of a module that asks for none of it (`ASKED_FOR`).
    assert_fail: (kind, left, right, offset) => {
      const name = ASSERTS[kind] ?? "Assert";
      // `True` and `False` bring the values of a comparison's sides, one to a line.
      const lines =
        kind === 5
          ? [left]
          : kind >= 2 && kind <= 3
            ? left.split("\n").filter(Boolean).map((l) => `  ${l}`)
            : [`  left:  ${left}`, `  right: ${right}`];
      const panic = new CairnPanic(
        kind === 5 ? `Assert.Fail: ${left}` : [`Assert.${name} failed`, ...lines].join("\n"),
        { module },
      );
      // For `cairn test`: what failed, and where in the source.
      panic.assert = { name, left, right, offset };
      throw panic;
    },
    // @end asked-assert
    // @region asked-buffers: left out of a module that asks for none of it (`ASKED_FOR`).
    // Buffers: their numbers are in the module's memory, outside the collector's reach, so
    // each buffer is registered here and its block released when the buffer is collected.
    // (Addresses arrive as signed 32-bit numbers; `>>> 0` makes them offsets again.)
    // `options.buffers`, a Map, hears of every buffer made and forgets each one freed, with
    // where it was made: `cairn test` fails a test that leaves one behind (from Zig's
    // testing allocator).
    track: (buffer, ptr, bytes) => {
      // Where it was made: a stack, read with the module's lines as a panic's is.
      options.buffers?.set(buffer, { bytes: bytes >>> 0, made: new Error() });
      registry?.register(buffer, { ptr: ptr >>> 0, bytes }, buffer);
    },
    untrack: (buffer) => {
      options.buffers?.delete(buffer);
      registry?.unregister(buffer);
    },
    // A buffer the standard library holds inside a value of its own (`Host.Kept`): a test
    // can't reach it to free it, so it isn't counted against one. The collector has it.
    kept: (buffer) => {
      options.buffers?.delete(buffer);
    },
    // @end asked-buffers
    // @region asked-utf8: left out of a module that asks for none of it (`ASKED_FOR`).
    // `ToBytes` asks a text's length and then writes it. The bytes made to count are kept
    // for the writing, which always follows, so the text is encoded once.
    utf8_length: (s) => {
      encoded = utf8.encode(s);
      encodedOf = s;
      return encoded.length;
    },
    // `text.ToBytes().Count`: the length alone, and nothing kept.
    utf8_count: (s) => utf8.encode(s).length,
    utf8_write: (s, ptr) => {
      // (A plain buffer here: `encodeInto` doesn't take a resizable one in every engine.)
      const bytes = encoded !== null && encodedOf === s ? encoded : utf8.encode(s);
      encoded = null;
      encodedOf = "";
      new Uint8Array(wasm.memory.buffer, ptr >>> 0, bytes.length).set(bytes);
    },
    utf8_read: (ptr, length) => {
      try {
        const bytes = new Uint8Array(wasm.memory.buffer, ptr >>> 0, length);
        // Not every engine decodes straight from a buffer that can grow.
        return strictUtf8.decode(bytes.buffer.resizable ? bytes.slice() : bytes);
      } catch {
        return null;
      }
    },
    // @end asked-utf8
    parse_double: (s) => Number(s),
    quote: quoteString,
    ...stringMethods,
  };
  // Tasks (decisions 0047 and 0059). A task is the host's: the program hands over what to
  // run, and the host runs it on a stack of its own. `await` on a task pauses the stack
  // that asked until the task has finished, and gives what it produced.
  //
  // Every task has an owner, made by the program when an `async` call starts its first
  // task. When that call finishes, its owner cancels what it still has running and waits
  // for it to stop. A task is cancelled by resuming it if it waits; the program asks after
  // every pause whether its task is being cancelled, and unwinds as `return` does. A task
  // that awaits one that was cancelled is cancelled in turn.
  //
  // A panic ends the program, whichever task it happens in (chapter 2). From the moment
  // one is known (`over`), no stack of the program is resumed, no task is started, and no
  // call into it is taken; every call still waiting is rejected with the panic (`died`).
  let over = false;
  let fail;
  const died = new Promise((_, reject) => (fail = reject));
  died.catch(() => {});
  // Whether the clean-ups have run, and whether the panic has been reported: neither is
  // `over`, which whoever starts a task that panics in its first run sets before the panic
  // itself arrives here (milestone 7's review: such a panic wrote no record).
  let cleaned = false;
  let reported = false;
  // `from` is the task the panic is known to be from: given by whoever learns of it in a
  // promise's callback, when the module's own `cairn.task` holds whichever task ran last (the
  // second review found a rejected binding laid to another request). Without it, the panic
  // has just unwound into a synchronous call, and the module's task is the right one.
  const end = (error, from) => {
    over = true;
    // A panic: what led to it goes with it, taken from the root of the task that panicked,
    // and outside a server, which writes its own, its record (decision 0087).
    const first = error !== ENDED && !reported;
    let root = null;
    // @region calls-end: left out with the calls region (`loader_js_for`).
    // Those it broke off are a part of what led to it.
    callsLeft(enders);
    // @end calls-end
    if (first) {
      reported = true;
      const panic = asPanic(error);
      if (panic) {
        root = (from?.ctx ?? contextNow()).root;
        // With the core's own helpers only: a program that never logs has no others.
        const crumbs = [];
        for (let i = 0; i < root.crumbs.length; i++) putOwn(crumbs, i, root.crumbs[i]);
        defineOwn(panic, "crumbs", { value: crumbs, writable: true, enumerable: false, configurable: true });
        if (!seat && logs.panic?.(panic, root)) {
          defineOwn(panic, "recorded", { value: true, writable: true, enumerable: false, configurable: true });
        }
      }
    }
    if (!cleaned) {
      cleaned = true;
      // What its tasks wait for is let go, as when one is cancelled, or a program that has
      // ended would stay until a server answered it. None of them goes on, since it is `over`.
      for (const task of tasks.values()) {
        try {
          task.wake?.();
        } catch {
          // As below.
        }
      }
      for (const f of enders) {
        try {
          f();
        } catch {
          // What a host's clean-up throws doesn't change how the program ended.
        }
      }
    }
    if (error !== ENDED) fail(error);
    // One of a server's instances: its request is answered, and it is replaced. Told once,
    // with whose task it was.
    if (first) seat?.died(error, root);
  };
  const entries = new Map();
  const entry = (name) => {
    if (!entries.has(name)) entries.set(name, WebAssembly.promising(wasm[name]));
    return entries.get(name);
  };
  // Each task, and each call the host makes into the program (a root), by its number:
  // whether it is being cancelled, and how to wake it where it waits.
  const tasks = new Map();
  let nextTask = 1;
  // Each owner: the tasks it has running.
  const owners = new Map();
  let nextOwner = 1;
  const cancel = (task) => {
    if (task.finished || task.cancelled) return;
    task.cancelled = true;
    task.wake?.();
    // A stream: its producer, if it has started (decision 0060).
    if (task.producer) cancel(task.producer);
  };
  // How the task being started left its first run: it finished (`task_done`), or it
  // paused. One that did neither panicked, and that is known here, before the code that
  // started it runs another line.
  let left;
  // A function written straight onto a property (`task.wake = () => ...`) is one V8
  // allocates in the old generation, taking it for a method that will live as long as its
  // object. One made for a single wait is garbage there until a full collection, and
  // keeps what it closes over beside it: a program that awaited in a loop grew by 150
  // bytes an await, and a server by 18 MB, with the young generation grown to its limit
  // by what looked like survivors. Handed through this it is allocated young, like any
  // other function. (`tests/host/brief-waits` counts what five kinds of wait leave there:
  // a binding's promise, a stream's items, and three kinds of function value.)
  const brief = (f) => f;
  const pause = (promise) => {
    left = "waiting";
    // Never settled once the program is over: the stack that waits is dropped where it
    // stands.
    return new CorePromise((resolve) => apply(coreThen, promise, [(value) => over || resolve(value), () => {}]));
  };
  cairn.task_state = (me) => (tasks.get(me)?.cancelled ? 1 : 0);
  // An `async extern`'s task waits for its promise (decision 0078). A cancelled task stops
  // waiting at once and the function is told through its signal, if it takes one: the
  // Cairn side has stopped, whatever JavaScript goes on to do. What the promise is rejected
  // with here is a panic, which ends the program.
  waitForExtern = (me, settled, abort, zero) => {
    const self = tasks.get(me);
    let woken;
    const cancelled = new CorePromise((resolve) => (woken = resolve));
    if (self) {
      self.wake = brief(() => {
        abort();
        woken(zero);
      });
    }
    return pause(
      chain(
        first(settled, cancelled),
        (value) => {
          if (self) self.wake = null;
          return value;
        },
        (error) => {
          if (self) self.wake = null;
          end(error, self);
          return zero;
        },
      ),
    );
  };
  // @region host-wait: left out with the host region (`loader_js_for`).
  // `await Time.Sleep(d)` (decision 0077): a pause that ends after `nanos`, or at once when
  // its task is cancelled.
  const hostSleep = (me, nanos) => {
    const self = tasks.get(me);
    const t = hostClock.timer(nanos);
    if (self) self.wake = brief(() => t.stop());
    return pause(t.done.finally(() => {
      if (self) self.wake = null;
    }));
  };
  // `await task.WithTimeout(limit)` (decision 0077): whether the task finishes before the
  // timer does; if not, the task is cancelled. A cancelled waiter stops at once.
  const hostFinishes = (me, task, nanos) => {
    const self = tasks.get(me);
    const t = hostClock.timer(nanos);
    if (self) self.wake = brief(() => t.stop());
    return pause(
      Promise.race([task.done.then(() => 1, () => 1), t.done.then(() => 0)]).then((finished) => {
        if (finished) t.stop();
        else cancel(task);
        return finished;
      }).finally(() => {
        if (self) self.wake = null;
      }),
    );
  };
  cairn.host_finishes = waiting ? new WebAssembly.Suspending(hostFinishes) : () => 1;
  // A module that sleeps says it waits (`cairn.needs`), so a host that can't wait refuses it
  // before it starts: without waiting, these are never called.
  cairn.host_sleep = waiting ? new WebAssembly.Suspending(hostSleep) : () => {};
  // @end host-wait
  cairn.owner_open = () => {
    owners.set(nextOwner, new Set());
    return nextOwner++;
  };
  // @region asked-hand: left out of a module that asks for none of it (`ASKED_FOR`).
  cairn.owner_hand = (from, to) => {
    const running = owners.get(from) ?? new Set();
    owners.delete(from);
    const into = owners.get(to);
    for (const task of running) {
      task.owner = to;
      into?.add(task);
    }
  };
  // @end asked-hand
  // A pausing import pauses even when it has its answer already (JSPI wraps it in a
  // promise), so each one counts as a pause.
  const closeOwner = (owner) => {
    const running = [...(owners.get(owner) ?? [])];
    owners.delete(owner);
    for (const task of running) cancel(task);
    return pause(Promise.all(running.map((task) => task.done)));
  };
  cairn.owner_close = waiting ? new WebAssembly.Suspending(closeOwner) : closeOwner;
  if (waiting) {
    cairn.task_start = (start, owner) => {
      if (over) throw ENDED;
      const id = nextTask++;
      // A copy of what the task that starts it has (decision 0087).
      const from = contextNow();
      const task = { id, owner, cancelled: false, finished: false, wake: null, ctx: { root: from.root, attrs: copyList(from.attrs), talk: from.talk, by: from.by } };
      tasks.set(id, task);
      owners.get(owner)?.add(task);
      const outer = left;
      left = undefined;
      const run = entry("cairn.task.run")(start, id);
      const mine = left;
      left = outer;
      task.done = run.then((value) => {
        task.value = value;
      });
      task.done.catch((error) => end(error, task));
      if (mine === undefined) {
        over = true;
        throw ENDED;
      }
      return task;
    };
  }
  // Said by the task's own stack as it finishes, so it is finished from that moment: an
  // owner closing next can't cancel it. Needed by every module that can make a stream,
  // whether or not it ever pulls from one.
  cairn.task_done = (me) => {
      left = "done";
      const task = tasks.get(me);
      if (!task) return;
      task.finished = true;
      tasks.delete(me);
      // @region calls-task: left out with the calls region (`loader_js_for`).
      toolsLeft(task.ctx);
      // @end calls-task
      owners.get(task.owner)?.delete(task);
      // A stream's producer that has finished: the stream has no more items.
      const stream = task.stream;
      if (stream) {
        stream.finished = true;
        owners.get(stream.owner)?.delete(stream);
        stream.give?.(null);
      }
  };
  const breathe = () => pause(Promise.resolve());
  cairn.task_breathe = waiting ? new WebAssembly.Suspending(breathe) : breathe;
  // @region asked-await: left out of a module that asks for none of it (`ASKED_FOR`).
  if (waiting) {
    cairn.task_await = new WebAssembly.Suspending((task, me) => {
      const self = tasks.get(me);
      return pause(
        new Promise((resolve) => {
          if (self) self.wake = brief(() => resolve(null));
          task.done.then(() => {
            // Awaiting a task that was cancelled cancels the one that awaits.
            if (task.cancelled && self) self.cancelled = true;
            resolve(task.value);
          }, () => {});
        }).finally(() => {
          if (self) self.wake = null;
        }),
      );
    });
  }
  // @end asked-await
  // @region groups: only a module that asks for them has it.
  // `Task.All` and `Task.Race` (decision 0059): a group of tasks, numbered as they are
  // added, which says which finishes next, gives what it produced, and cancels the rest.
  cairn.group_open = () => ({ tasks: [], finished: [], told: 0, notify: null });
  cairn.group_add = (group, task) => {
    const i = group.tasks.length;
    group.tasks.push(task);
    task.done.then(() => {
      group.finished.push(i);
      group.notify?.();
    }, () => {});
  };
  // The number of the next task to finish, or -1 when every one has been told (or the
  // task asking is being cancelled, which it asks about next).
  const groupNext = (group, me) => {
    const self = tasks.get(me);
    return pause(
      new Promise((resolve) => {
        const take = () => {
          group.notify = null;
          if (group.finished.length > 0) {
            const i = group.finished.shift();
            group.told++;
            // A task that was cancelled cancels the one waiting for it, as `await` does.
            if (group.tasks[i].cancelled && self) self.cancelled = true;
            return resolve(i);
          }
          if (group.told === group.tasks.length) return resolve(-1);
          group.notify = take;
        };
        if (self) self.wake = brief(() => resolve(-1));
        take();
      }).finally(() => {
        group.notify = null;
        if (self) self.wake = null;
      }),
    );
  };
  cairn.group_value = (group, i) => group.tasks[i].value;
  const groupCancel = (group) => {
    const rest = group.tasks.filter((task) => !task.finished);
    for (const task of rest) cancel(task);
    return pause(Promise.all(rest.map((task) => task.done)));
  };
  cairn.group_next = waiting ? new WebAssembly.Suspending(groupNext) : groupNext;
  cairn.group_cancel = waiting ? new WebAssembly.Suspending(groupCancel) : groupCancel;
  // @end groups
  // @region streams: only a module that asks for them has it.
  // Streams (decision 0060). A stream holds what its producer runs and whose it is; the
  // producer starts on its own stack when the first item is asked for, and pauses at each
  // `yield` until the next is. A stream that is closed, or whose producer has finished,
  // gives no more items; one whose owner finished is cancelled, and asking it cancels the
  // code that asks.
  cairn.stream_make = (start, owner) => {
    if (over) throw ENDED;
    const stream = {
      start,
      owner,
      producer: null,
      cancelled: false,
      finished: false,
      asking: false,
      queue: [],
      pending: [],
    };
    stream.done = Promise.resolve();
    owners.get(owner)?.add(stream);
    return stream;
  };
  // One asker at a time (review of M5): a second waits until the first is given its item,
  // so two loops over one stream share its items, each going to one of them.
  const streamNext = (stream, me) => {
    const self = tasks.get(me);
    let settle;
    const asked = new Promise((resolve) => (settle = resolve));
    let done = false;
    const finish = (item) => {
      if (done) return;
      done = true;
      settle(item);
      const next = stream.queue.shift();
      if (next) next();
      else stream.asking = false;
    };
    const ask = () => {
      if (done) {
        const next = stream.queue.shift();
        if (next) next();
        else stream.asking = false;
        return;
      }
      if (stream.cancelled) {
        if (self) self.cancelled = true;
        return finish(null);
      }
      if (stream.pending.length > 0) return finish(stream.pending.shift());
      if (stream.finished) return finish(null);
      stream.give = brief((item) => {
        stream.give = null;
        finish(item);
      });
      if (stream.producer) return stream.resume?.();
      // Its first item: the producer starts, as a task of the stream's owner. One that
      // neither yields, finishes nor pauses has panicked, and the code that asked doesn't
      // run another line.
      const id = nextTask++;
      const from = contextNow();
      const producer = { id, owner: stream.owner, stream, cancelled: false, finished: false, wake: null, ctx: { root: from.root, attrs: copyList(from.attrs), talk: from.talk, by: from.by } };
      tasks.set(id, producer);
      stream.producer = producer;
      const outer = left;
      left = undefined;
      const run = entry("cairn.task.run")(stream.start, id);
      const mine = left;
      left = outer;
      producer.done = run.then(() => {});
      producer.done.catch((error) => end(error, producer));
      stream.done = producer.done;
      if (mine === undefined && !producer.finished && stream.give) {
        over = true;
        throw ENDED;
      }
    };
    if (self) {
      // Cancelled while it waits: it stops waiting; an item meant for it goes to the next.
      self.wake = brief(() => {
        if (done) return;
        const queued = stream.queue.indexOf(ask);
        if (queued >= 0) stream.queue.splice(queued, 1);
        else if (stream.give) {
          stream.give = brief((item) => {
            stream.give = null;
            if (item !== null) stream.pending.push(item);
            const next = stream.queue.shift();
            if (next) next();
            else stream.asking = false;
          });
        }
        done = true;
        settle(null);
      });
    }
    if (over) throw ENDED;
    if (stream.asking) stream.queue.push(ask);
    else {
      stream.asking = true;
      ask();
    }
    return pause(
      asked.finally(() => {
        if (self) self.wake = null;
      }),
    );
  };
  const streamYield = (item, me) => {
    const producer = tasks.get(me);
    const stream = producer?.stream;
    return pause(
      new Promise((resolve) => {
        if (!stream) return resolve();
        stream.resume = brief(() => {
          stream.resume = null;
          resolve();
        });
        producer.wake = brief(() => resolve());
        stream.give?.(item);
      }).finally(() => {
        if (producer) producer.wake = null;
      }),
    );
  };
  const streamClose = (stream) => {
    if (!stream.cancelled) stream.finished = true;
    owners.get(stream.owner)?.delete(stream);
    const producer = stream.producer;
    if (producer && !producer.finished) cancel(producer);
    return pause(producer ? producer.done : Promise.resolve());
  };
  cairn.stream_next = waiting ? new WebAssembly.Suspending(streamNext) : streamNext;
  cairn.stream_yield = waiting ? new WebAssembly.Suspending(streamYield) : streamYield;
  cairn.stream_close = waiting ? new WebAssembly.Suspending(streamClose) : streamClose;
  // @end streams
  const instance = await WebAssembly.instantiate(module, {
    __proto__: null,
    ...bound,
    cairn,
    "wasm:js-string": jsString,
    "'": strings,
  });
  wasm = instance.exports;
  // The steps it may take (decision 0093): a module built to count them exports what is
  // left, and one that wasn't can't be held to a number, so it isn't run as if it could.
  const counter = wasm["cairn.steps"];
  if (options.steps !== undefined) {
    const n = typeof options.steps === "bigint" ? options.steps : Number.isSafeInteger(options.steps) && options.steps >= 0 ? BigInt(options.steps) : -1n;
    if (n < 0n) throw new CairnHostError("`steps` is how many steps the program may take: a whole number, 0 or more");
    if (!counter) throw new CairnHostError("this program wasn't built to count its steps: build it with `--steps`");
    budget = n;
    counter.value = n;
  }
  // How many it has taken so far.
  const stepsTaken = () => (counter ? Number(budget - counter.value) : undefined);
  const call = async (name, ...args) => {
    if (inJs > 0) {
      throw new CairnHostError("this program can't be entered while it is calling JavaScript");
    }
    if (over) {
      throw new CairnHostError("this instance of the program has panicked; make a new one");
    }
    // A program that can't wait runs to its end here; a panic in it is the instance's end,
    // as it is for one that waits.
    if (!waiting) {
      try {
        return wasm[name](...args);
      } catch (error) {
        end(error);
        throw error;
      }
    }
    // A root of its own: the code it runs belongs to it until it starts a task.
    const id = nextTask++;
    const root = { id, cancelled: false, finished: false, wake: null, ctx: { root: rootOf(), attrs: [] } };
    tasks.set(id, root);
    if (name === "main" && seat) seat.entered = true;
    // Whatever task was running, if this was called from inside the program (a log sink or
    // an output hook calling back in): its globals come back once this has started, so it
    // goes on as itself (the second review found it went on as nobody).
    const outerTask = TASK_GLOBALS.map((g) => wasm[g]?.value);
    const fresh = [["cairn.task", id], ["cairn.task.owner", 0], ["cairn.task.unwinding", 0], ["cairn.task.started", 0]];
    for (const [name, value] of fresh) {
      if (wasm[name]) wasm[name].value = value;
    }
    let running;
    try {
      running = entry(name)(...args);
    } finally {
      TASK_GLOBALS.forEach((g, i) => {
        if (wasm[g] && outerTask[i] !== undefined) wasm[g].value = outerTask[i];
      });
    }
    try {
      const result = await Promise.race([running, died]);
      if (root.cancelled) throw new CancelledError("this program waited for a task or a stream that was cancelled");
      return result;
    } catch (error) {
      if (error instanceof CancelledError) throw error;
      end(error, root);
      // The panic itself, which `died` has or is about to have.
      return died;
    } finally {
      tasks.delete(id);
      if (name === "main") seat?.closed();
    }
  };
  // A `public` function called by the host checked (decisions 0049 and 0086): entered as
  // `call` enters, refused where `call` refuses, and run to its end at once, since one that
  // isn't `async` can't wait. A panic in it ends the instance.
  const enter = (name, args) => {
    if (inJs > 0) {
      throw new CairnHostError("this program can't be entered while it is calling JavaScript");
    }
    if (over) {
      throw new CairnHostError("this instance of the program has panicked; make a new one");
    }
    let id = 0;
    // A call the host makes is a root of its own (decision 0087): its own trail, and no
    // attributes of another call's. Whatever task was running comes back after it.
    const mine = { root: rootOf(), attrs: [] };
    const outer = { root: base.root, attrs: base.attrs };
    const outerTask = TASK_GLOBALS.map((g) => wasm[g]?.value);
    if (waiting) {
      id = nextTask++;
      tasks.set(id, { id, cancelled: false, finished: false, wake: null, ctx: mine });
      for (const [global, value] of [["cairn.task", id], ["cairn.task.owner", 0], ["cairn.task.unwinding", 0], ["cairn.task.started", 0]]) {
        if (wasm[global]) wasm[global].value = value;
      }
    }
    if (!waiting) {
      base.root = mine.root;
      base.attrs = mine.attrs;
    }
    try {
      return apply(wasm[name], undefined, args);
    } catch (error) {
      end(error);
      throw error;
    } finally {
      if (waiting) tasks.delete(id);
      else {
        base.root = outer.root;
        base.attrs = outer.attrs;
      }
      TASK_GLOBALS.forEach((g, i) => {
        if (wasm[g] && outerTask[i] !== undefined) wasm[g].value = outerTask[i];
      });
    }
  };
  // The program's `public` functions, checked: what TypeScript imports.
  const functions = bound[OFFERED]?.({ enter, set: (nth) => wasm["cairn.set"]?.value >= nth, call: (name, args) => apply(call, undefined, [name, ...fresh(args)]) }) ?? { __proto__: null };
  // `serve`, for a program that serves: `handle(request)` answers one, which is all an
  // edge worker's `fetch` is; `stop()` ends it; `listening` says where, once it listens.
  return { exports: instance.exports, functions, output, module, call, waits: waiting, serve: server?.front, stepsTaken };
}

// @region views: left out of a module with no buffer that JavaScript could be handed.
const VIEWS = [Uint8Array, Int32Array, BigInt64Array, Float32Array, Float64Array];

// Each view keeps its buffer alive: the collector releases a buffer's memory when the
// buffer is dropped, and a view over released memory would read whatever comes next.
const viewed = new WeakMap();

/**
 * The module's memory as an ArrayBuffer. Where the engine can, it's one that grows in
 * place, so typed arrays on it stay attached when Cairn allocates more.
 */
function memoryBuffer(exports) {
  const memory = exports.memory;
  if (typeof memory.toResizableBuffer === "function") {
    try {
      return memory.toResizableBuffer();
    } catch {
      // A memory without a maximum can't be resizable; fall through.
    }
  }
  return memory.buffer;
}

/** Whether views from `view` stay attached when the memory grows, in this engine. */
export function viewsAreStable(exports) {
  return memoryBuffer(exports).resizable === true;
}

/**
 * A typed array over a Cairn `Bytes` or `Buffer<T>`, without copying: writes on either
 * side are seen by the other. Keep the view itself (not just its `.buffer`, or a
 * `subarray` of it) for as long as you use the memory.
 *
 * In an engine with resizable memory the view stays good for the buffer's whole life. In
 * others, Cairn allocating more can detach it: take a new one after calling into Cairn,
 * or use `live`, which does that for you.
 */
export function view(exports, buffer) {
  const ptr = exports["cairn.buffer_ptr"](buffer) >>> 0;
  const length = exports["cairn.buffer_len"](buffer);
  const View = VIEWS[exports["cairn.buffer_kind"](buffer)];
  const array = new View(memoryBuffer(exports), ptr, length);
  viewed.set(array, buffer);
  return array;
}

/**
 * A handle on a Cairn buffer whose `array` is always a typed array over what the buffer
 * holds now: the same array each time, until the memory moves or the buffer is freed, and
 * then a new one (empty, once it's freed).
 */
export function live(exports, buffer) {
  let array = view(exports, buffer);
  return {
    buffer,
    get array() {
      const moved = array.buffer !== memoryBuffer(exports);
      const ptr = exports["cairn.buffer_ptr"](buffer) >>> 0;
      const length = exports["cairn.buffer_len"](buffer);
      if (moved || array.byteOffset !== ptr || array.length !== length) {
        array = view(exports, buffer);
      }
      return array;
    },
  };
}

/** A new Cairn `Bytes` of `length` zero bytes, to fill through `view` and pass to Cairn. */
export function newBytes(exports, length) {
  return exports["cairn.bytes_new"](length);
}
// @end views

/** Turns an engine error into a Cairn panic, or returns undefined if it isn't one. */
export function asPanic(error) {
  if (error instanceof CairnPanic) return error;
  // A trap is turned into one panic, kept, so that what was found out about it (its trail,
  // whether its record was written) is there when it is asked about again.
  if (error !== null && typeof error === "object" && converted.has(error)) return converted.get(error);
  const made = asPanicOnce(error);
  if (made !== undefined && error !== null && typeof error === "object") converted.set(error, made);
  return made;
}
const converted = new WeakMap();

function asPanicOnce(error) {
  // A string past the engine's limit is the program's doing, like any other overflow.
  if (error instanceof RangeError && /invalid string length/i.test(error.message)) {
    return new CairnPanic("the string would be too long", { cause: error });
  }
  const isTrap =
    error instanceof WebAssembly.RuntimeError ||
    (error instanceof RangeError && /call stack/i.test(error.message));
  if (!isTrap) return undefined;
  for (const [pattern, message] of ENGINE_TRAPS) {
    if (pattern.test(error.message)) return new CairnPanic(message, { cause: error });
  }
  // Any other trap is invalid code the compiler made: its bug, never the program's.
  return new CairnPanic(`a bug in the compiler: ${error.message}`, { cause: error });
}

// The module last instantiated, and each module's table of lines once a panic has needed it.
let compiled;
const tables = new WeakMap();

/**
 * Which line each instruction came from, read from the module's `cairn.lines` section:
 * the files' names, and the instructions' offsets in the module with their file, line
 * and column, in order. Development builds have it; release builds don't.
 */
function lineTable(module) {
  if (!module) return null;
  if (tables.has(module)) return tables.get(module);
  let table = null;
  try {
    table = readLines(module);
  } catch {
    // A damaged section: the panic is still reported, without its lines.
  }
  tables.set(module, table);
  return table;
}

function readLines(module) {
  const [section] = WebAssembly.Module.customSections(module, "cairn.lines");
  if (!section) return null;
  const bytes = new Uint8Array(section);
  let at = 0;
  const number = () => {
    let value = 0;
    for (let shift = 0; ; shift += 7) {
      if (at >= bytes.length || shift > 35) throw new RangeError("cairn.lines is damaged");
      const byte = bytes[at++];
      value += (byte & 0x7f) * 2 ** shift;
      if (byte < 0x80) return value;
    }
  };
  const names = number();
  // Each name is a byte or more.
  if (names > bytes.length - at) throw new RangeError("cairn.lines is damaged");
  const files = [];
  for (let i = 0; i < names; i++) {
    const length = number();
    if (at + length > bytes.length) throw new RangeError("cairn.lines is damaged");
    putOwn(files, files.length, new TextDecoder().decode(bytes.subarray(at, at + length)));
    at += length;
  }
  const count = number();
  // Each entry is four bytes or more.
  if (count > (bytes.length - at) / 4) throw new RangeError("cairn.lines is damaged");
  const offsets = new Uint32Array(count);
  const places = new Uint32Array(count * 3);
  for (let i = 0, offset = 0; i < count; i++) {
    offset += number();
    offsets[i] = offset;
    const file = number();
    if (file >= files.length) throw new RangeError("cairn.lines is damaged");
    places[i * 3] = file;
    places[i * 3 + 1] = number();
    places[i * 3 + 2] = number();
  }
  return { files, offsets, places };
}

/** `file:line:column` for an instruction's offset in the module, or "" if nothing says. */
function placeOf(offset, module) {
  const table = lineTable(module);
  if (!table) return "";
  // The last noted place at or before the instruction.
  let low = 0;
  let high = table.offsets.length;
  while (low < high) {
    const mid = (low + high) >> 1;
    if (table.offsets[mid] <= offset) low = mid + 1;
    else high = mid;
  }
  // Line 0 is an instruction that came from no line (code the optimiser made).
  const at = (low - 1) * 3;
  if (low === 0 || table.places[at + 1] === 0) return "";
  return `${table.files[table.places[at]]}:${table.places[at + 1]}:${table.places[at + 2]}`;
}

/**
 * The Cairn functions on the stack, innermost first, each with the place in the source
 * it was at: `Third (lists.crn:3:16)`. A build without the lines gives the names alone.
 * The lines are read from `module` (what `instantiate` returned as `module`); without it,
 * from the module the panic says it came from, or else the one last instantiated. A page
 * that runs two programs passes it, since a trap doesn't say whose it is.
 */
export function cairnFrames(error, module = error.module ?? compiled) {
  const stack = (error.cause ?? error).stack ?? "";
  const lines = stack.split("\n");
  // V8 stops recording after `Error.stackTraceLimit` frames. Frames were lost only if
  // the oldest one it kept is still Cairn code.
  const isWasm = (line) => line.includes("wasm://") || line.includes("wasm-function");
  const cut = lines.length > Error.stackTraceLimit && isWasm(lines[lines.length - 1]);
  const frames = lines
    .filter(isWasm)
    .map((line) => {
      const name = line.trim().replace(/^at /, "").replace(/ \([^()]*\)$/, "").replace(/@.*$/, "");
      // Engines write where a frame is as `wasm-function[5]:0x151`: an offset in the module.
      const offset = /wasm-function\[\d+\]:0x([0-9a-f]+)/i.exec(line);
      const place = offset ? placeOf(parseInt(offset[1], 16), module) : "";
      return { name, place };
    })
    // Release builds have no function names; their frames say only `wasm://...`.
    .filter(({ name }) => !name.startsWith("cairn.") && !name.startsWith("wasm://"))
    .map(({ name, place }) => (place ? `${name} (${place})` : name))
    .reduce((out, name) => {
      // Deep recursion repeats one frame; show it once with a count.
      const last = out[out.length - 1];
      if (last && last.name === name) last.count++;
      else putOwn(out, out.length, { name, count: 1 });
      return out;
    }, [])
    .map(({ name, count }) => (count > 1 ? `${name} (${count} times)` : name));
  if (cut) frames.push("... (older frames not shown)");
  return frames;
}

// @region calls-file: left out with the calls region (`loader_js_for`).
// `--trace calls.jsonl` (decision 0133): a line of JSON for each call, written as it ends, so
// that one a crash or a kill comes after is there. What was there is added to, after a first
// line that says which run follows, and the last one says what it came to.
const traceFile = async (name, database) => {
  const { openSync, fstatSync, readSync, writeSync, statSync } = await import("node:fs");
  const sum = { total: 0, ms: 0, in: 0, out: 0 };
  const began = performance.now();
  let fd;
  let text = "";
  const put = (line) => {
    writeSync(fd, `${text}${JSON.stringify(line)}\n`);
    text = "";
  };
  const write = (line) => {
    try {
      if (fd !== undefined) put(line);
    } catch (e) {
      fd = undefined;
      console.error(`warning: the trace \`${name}\` ends here: ${e.code}`);
    }
  };
  try {
    // @region kept-trace: left out with the db and the files regions (`loader_js_for`).
    // Before there is one, too, and the files beside it.
    const { resolve } = await import("node:path");
    const its = database?.file === undefined ? [] : ["", "-wal", "-shm", "-journal"].map((end) => resolve(database.root ?? "", database.file) + end);
    const kept = (is) => {
      if (its.some(is)) throw new Error("that is the project's database");
    };
    kept((p) => p === resolve(name));
    // @end kept-trace
    // Nobody else's to read: it says what a program did, and when.
    fd = openSync(name, "a+", 0o600);
    // @region kept-trace-open: left out with the db and the files regions (`loader_js_for`).
    // By another name of it, which only the disk knows for one.
    const mine = fstatSync(fd, { bigint: true });
    kept((p) => {
      const s = statSync(p, { bigint: true, throwIfNoEntry: false });
      return s?.ino === mine.ino && s.dev === mine.dev;
    });
    // @end kept-trace-open
    const { size } = fstatSync(fd);
    const read = (at) => {
      const bytes = new Uint8Array(9);
      return new TextDecoder().decode(bytes.subarray(0, readSync(fd, bytes, 0, 9, at)));
    };
    if (size > 0) {
      if (read(0) !== '{"trace":') throw new Error("it is there already and is no trace: name another file");
      // One that was stopped as it wrote.
      if (read(size - 1) !== "\n") text = "\n";
    }
    // Windows opens a folder, and only says what it is when this is written.
    put({ trace: 1, program: "__CAIRN_WASM__".slice(0, -5), at: new Date().toISOString() });
  } catch (e) {
    throw new CairnHostError(`the trace can't be written to \`${name}\`: ${e.code ?? e.message}`);
  }
  process.on("exit", (exit) => {
    callsLeft();
    write({ ...sum, ms: Math.round(performance.now() - began), exit });
  });
  return (line) => {
    sum.total++;
    for (const k of ["in", "out", "cacheRead", "cacheWrite", "cost"]) if (line[k]) sum[k] = (sum[k] ?? 0) + line[k];
    if (sum.cost) sum.cost = Math.round(sum.cost * 1e10) / 1e10;
    if (line.llm && typeof line.cost !== "number") sum.costUnknown = (sum.costUnknown ?? 0) + 1;
    write(line);
  };
};
// @end calls-file

/**
 * Runs the program's top-level statements (or its `Main` function). Resolves to the exit
 * code: `Main`'s result if it returns an `int`, 101 after a panic, otherwise 0.
 */
export async function run() {
  // Whoever read the output has gone, as `| head` does: the program ends quietly, with the
  // number a shell gives for that.
  if (isNode) {
    const gone = (e) => {
      if (e.code !== "EPIPE") throw e;
      process.exit(141);
    };
    process.stdout.on("error", gone);
    process.stderr.on("error", gone);
  }
  // What to do about a key or a setting that stopped the program, which only whoever typed the
  // command can (decision 0102). Said of the names the command gave, and of no others.
  const endedHelp = (message, granted, secrets) => {
    const unset = /Err\(Missing\(Name: "(\w+)"\)\)/.exec(message)?.[1];
    if (unset !== undefined && (unset in secrets || granted.includes(`Env(${unset})`))) {
      return [`help: \`${unset}\` isn't set where this command runs: \`export ${unset}=...\` first (in PowerShell, \`$env:${unset} = "..."\`)`];
    }
    const kept = /\`(\w+)\` goes only to /.exec(message)?.[1];
    if (kept !== undefined && kept in secrets) {
      return [`help: where \`${kept}\` may go is what follows it in \`--secret ${kept}=...\`, or under \`[run.secrets]\` in \`cairn.toml\``];
    }
    return [];
  };
  // Started from a command line, whoever typed the command is the host: `--grant Net`
  // (more than once, or `--grant Net,Db.Read`) grants a capability (decision 0063).
  // What follows `--` is the program's own, and never an option (decision 0132).
  const all = HOST === "deno" ? Deno.args : typeof process !== "undefined" ? process.argv.slice(2) : [];
  const args = all.includes("--") ? all.slice(0, all.indexOf("--")) : all;
  const grant = [];
  // `--module shapes=file:///.../shapes.mjs`: a JavaScript module the command hands the
  // program, by the name its bindings use (decision 0063). `cairn run` passes these.
  const modules = new Map();
  // `--secret STRIPE_KEY=api.stripe.com`: a secret of the environment's, and where it may
  // go (decision 0100). Its text is never an argument, which other programs can read.
  const secrets = Object.create(null);
  // @region llm-given: left out with the secrets region (`loader_js_for`).
  const asked = [];
  // @end llm-given
  // @region kept-given: left out with the db and the files regions (`loader_js_for`).
  const kept = Object.create(null);
  // @end kept-given
  // @region files-given: left out with the files region (`loader_js_for`).
  const files = { __proto__: null, folder: undefined, program: [] };
  // @end files-given
  let listen;
  let steps;
  let trace;
  // @region mcp-alone: left out with the mcp region (`loader_js_for`).
  // `--listen stdio`: messages come over the program's input and output, for a program that
  // answers with `Mcp.Answer` (decision 0127). Before any module of the program's is loaded,
  // which may print as it is.
  const at = args.findLastIndex((a) => /^--listen(=|$)/.test(a));
  const lines = (at < 0 ? hostEnv("CAIRN_LISTEN") : args[at] === "--listen" ? args[at + 1] : args[at].slice(9)) === "stdio" ? await mcpAlone() : undefined;
  // @end mcp-alone
  for (let i = 0; i < args.length; i++) {
    const list = args[i] === "--grant" ? (args[++i] ?? "") : args[i].startsWith("--grant=") ? args[i].slice(8) : null;
    if (list !== null) {
      grant.push(...list.split(",").map((c) => c.trim()).filter(Boolean));
      continue;
    }
    // `--listen 127.0.0.1:8080`: where a program that serves listens (decision 0072).
    if (args[i] === "--listen" || args[i].startsWith("--listen=")) {
      listen = args[i] === "--listen" ? args[++i] : args[i].slice(9);
      continue;
    }
    if (args[i] === "--secret") {
      const [name, ...to] = (args[++i] ?? "").split("=");
      secrets[name] = to.join("=");
      continue;
    }
    // @region llm-flag: left out with the secrets region (`loader_js_for`).
    // `--model "fast=anthropic/claude-haiku-5-5 key ANTHROPIC_API_KEY"`: a model, by the name
    // the program asks for it by (decision 0114).
    if (args[i] === "--model") {
      asked.push(args[++i] ?? "");
      continue;
    }
    // @end llm-flag
    // @region files-flag: left out with the files region (`loader_js_for`).
    // `--files /srv/shop`: the folder a path starts from, which is this one unless it is said,
    // and `--program src`, as often as it takes: what decides how the program is run.
    if (args[i] === "--files") {
      files.folder = args[++i];
      continue;
    }
    if (args[i] === "--program") {
      files.program.push(args[++i] ?? "");
      continue;
    }
    // @end files-flag
    // @region kept-flag: left out with the db and the files regions (`loader_js_for`).
    // `--database data/shop.db`: the program's database, and `--project <folder>`: the folder
    // that file must be in, which is this one unless it is said. A program that only uses
    // files is held to staying out of it.
    if (args[i] === "--database" || args[i] === "--project") {
      const name = args[i] === "--project" ? "root" : "file";
      kept[name] = args[++i] ?? "";
      continue;
    }
    // @end kept-flag
    // @region db-flag: left out with the db region (`loader_js_for`).
    // `--database-seconds 30`: how long one statement may run (decision 0123).
    if (args[i] === "--database-seconds") {
      kept.seconds = Number(args[++i]);
      if (dbSeconds(kept.seconds)) continue;
      console.error("error: `--database-seconds` is how long one statement may run: a whole number of seconds, from 1 to 3600");
      return 2;
    }
    // @end db-flag
    // `--trace calls.jsonl`: where a line for each call it makes goes (decision 0133).
    if (args[i] === "--trace" || args[i].startsWith("--trace=")) {
      trace = args[i] === "--trace" ? (args[++i] ?? "") : args[i].slice(8);
      continue;
    }
    // `--steps 1000`: how many steps the run may take (decision 0093).
    if (args[i] === "--steps") {
      steps = BigInt(args[++i]);
      continue;
    }
    const given = args[i] === "--module" ? (args[++i] ?? "") : args[i].startsWith("--module=") ? args[i].slice(9) : null;
    if (given !== null) {
      const at = given.indexOf("=");
      if (at > 0) modules.set(given.slice(0, at), given.slice(at + 1));
      // @region files-module: left out with the files region (`loader_js_for`).
      if (/^=(file:|\.{0,2}\/)/.test(given.slice(at))) files.program.push(new URL(given.slice(at + 1), import.meta.url).href);
      // @end files-module
      continue;
    }
    // @region args-flag: left out with the args region (`loader_js_for`).
    // What a command says of a project's settings, to a program that uses none of them.
    if (/^--(model|database|project|database-seconds)$/.test(args[i])) {
      i++;
      continue;
    }
    console.error(`error: \`${args[i]}\` is no option: what the program is handed follows \`--\`, as in \`-- ${args[i]}\``);
    return 2;
    // @end args-flag
  }
  // @region calls-none: only where the calls region is left out (`loader_js_for`).
  if (trace !== undefined && typeof traceFile === "undefined") console.error(`note: \`${trace}\` isn't written: this program asks no model and reaches no database, address or file, so it has nothing to trace`);
  // @end calls-none
  // @region files-first: left out with the files region (`loader_js_for`).
  // Before any JavaScript it is handed is run: what a program could write there is no part of it.
  let filesReadied;
  try {
    filesReadied = await filesReady(grant, { ...files, trace }, kept.file === undefined ? undefined : kept, import.meta.url);
  } catch (error) {
    console.error("error: " + error.message);
    return 2;
  }
  // @end files-first
  for (const [name, from] of modules) modules.set(name, await import(from));
  let made;
  try {
    made = await instantiate({
      // @region calls-give: left out with the calls region (`loader_js_for`).
      trace: trace === undefined ? undefined : await traceFile(trace, typeof kept === "undefined" ? undefined : kept),
      // @end calls-give
      // @region llm-give: left out with the secrets region (`loader_js_for`).
      llm: llmFlags(asked),
      // @end llm-give
      // @region kept-give: left out with the db and the files regions (`loader_js_for`).
      database: kept.file === undefined ? undefined : kept,
      // @end kept-give
      // @region files-give: left out with the files region (`loader_js_for`).
      filesReady: filesReadied,
      // @end files-give
      // @region args-give: left out with the args region (`loader_js_for`).
      args: all.slice(args.length + 1),
      // @end args-give
      grant, typed: true, modules, secrets, serve: listen === undefined ? undefined : { listen }, ...(steps === undefined ? {} : { steps }),
      // @region mcp-given: left out with the mcp region (`loader_js_for`).
      ...(lines === undefined ? {} : { output: lines.output, serve: { listen, lines } }),
      // @end mcp-given
    });
  } catch (error) {
    if (!(error instanceof CairnHostError)) throw error;
    console.error("error: " + error.message);
    if (error.missing.length > 0) {
      let list = error.missing.join(",");
      // @region files-help: left out with the files region (`loader_js_for`).
      if (/\bFs\b/.test(list)) list = `"${list.replace(/\bFs(\.\w+)?/g, "$&(FOLDER)")}"`;
      // @end files-help
      console.error(`help: grant ${error.missing[1] ? "them" : "it"} with \`--grant ${list}\``);
    }
    return 2;
  }
  // @region llm-keys: left out with the llm region (`loader_js_for`).
  const unready = llmUnready(llmFlags(asked), grant, declares(compiled));
  if (unready !== null) {
    console.error(unready);
    return 2;
  }
  // @end llm-keys
  // @region db-ready: left out with the db region (`loader_js_for`).
  if (kept.file === undefined && sectionLines(compiled, "cairn.db").length > 0) {
    console.error("error: this program has a database, and this run names none\nhelp: name its file: `--database data/shop.db`, or in a project, in `cairn.toml`:\n      [database]\n      dialect = \"sqlite\"\n      file = \"data/shop.db\"");
    return 2;
  }
  // A program never migrates its database, and never starts with one that is behind.
  const late = kept.file === undefined ? null : await dbUnready(dbGiven(kept, compiled), !grant.some((g) => covers(g, "Db")));
  if (late !== null) {
    // How `cairn` is typed where this was run, which the command that ran it says, and the
    // project's folder, unless this is in it. Someone may paste it into a shell, so only a
    // plain one is repeated (`again` in `db-command.mjs`).
    const { relative } = await import("node:path");
    const { realpathSync } = await import("node:fs");
    // Both as the system spells them: Windows has a short name for a long one.
    const at = relative(realpathSync.native("."), realpathSync.native(kept.root ?? "."));
    const where = /^(\.\.([\\/]\.\.)*)?$/.test(at) ? "" : /^[\w./+:\\][\w./+:\\-]*$/.test(at) ? ` ${at}` : ' "the project\'s folder"';
    const does = `${hostEnv("CAIRN_RUN_AS") ?? "cairn"} db migrate`;
    console.error(`error: ${late.why}. The program didn't start\nhelp: \`${does}${where}\` ${late.behind ? `says what is to be applied, and \`${does} --apply${where}\` applies it` : "says what to do"}`);
    return 2;
  }
  // @end db-ready
  const { exports, output, call } = made;
  if (typeof exports.main !== "function") {
    console.error("error: this program has nothing to run: add top-level statements or a `Main` function");
    return 2;
  }
  // Show the whole Cairn stack in a panic, not just V8's default 10 frames.
  const limit = Error.stackTraceLimit;
  Error.stackTraceLimit = 200;
  // Every task waiting on another, and nothing else to do: the host's event loop empties
  // with the program unfinished. Say so, in place of the host's own warning.
  let finished = false;
  const stuck = () => {
    if (finished) return;
    output.flush();
    console.error("error: every task of this program is waiting for another, and none can go on");
    process.exit(1);
  };
  const watch = typeof process !== "undefined" && typeof process.once === "function";
  if (watch) process.once("beforeExit", stuck);
  // A program that serves does so until it is told to stop. One instance of it ending, by
  // a panic or because it was stopped, doesn't end the others: the server is over when it
  // says so.
  const serving = made.serve;
  const served = serving
    ? await commandServes(serving, watch, () => {
        finished = true;
        output.flush();
      })
    : null;
  try {
    const result = await call("main");
    // One that couldn't listen is over at once, and says why (`failure`).
    if (serving?.serving || serving?.failure) return await served();
    finished = true;
    output.flush();
    return typeof result === "number" ? result : 0;
  } catch (error) {
    if (serving?.serving || serving?.failure) return await served();
    finished = true;
    output.flush();
    if (error instanceof CancelledError) {
      console.error("error: " + error.message);
      return 1;
    }
    const panic = asPanic(error);
    if (!panic) throw error;
    let frames = cairnFrames(panic).map((f) => (f.startsWith("...") ? `    ${f}` : `    at ${f}`));
    if (frames.length === 0) frames = ["    (build without --release to see where)"];
    // Where no record of it was written (on a terminal, where one isn't drawn), what led
    // to it goes under the report (decision 0087).
    const trail = panic.recorded ? [] : (panic.crumbs ?? []).map((c) => `    ${crumbLine(c)}`);
    // The last of it, for somebody at a terminal.
    if (trail.length > 12) trail.splice(0, trail.length - 12, `    ... (${trail.length - 12} before these)`);
    if (trail.length > 0) trail.unshift("  after:");
    // Out of steps (decision 0093): the host's limit, not a bug.
    if (panic instanceof CairnSteps) {
      console.error(["error: " + panic.message, ...frames, ...trail].join("\n"));
      return 1;
    }
    // Ended by a `?` (decision 0094): an error the program met and passed on, not a bug.
    if (panic instanceof CairnEnded) {
      console.error(["error: " + panic.message, ...frames, ...trail, ...endedHelp(panic.message, grant, secrets)].join("\n"));
      return 1;
    }
    console.error(["panic: " + panic.message, ...frames, ...trail].join("\n"));
    return 101;
  } finally {
    Error.stackTraceLimit = limit;
    if (watch) process.removeListener("beforeExit", stuck);
    // Asked to count (decision 0093), the run says how many it took, however it ended.
    if (steps !== undefined) console.error(`steps: ${made.stepsTaken()} of ${steps}`);
  }
}

// A crumb as a person reads it: `INFO charging {order.id}`, `GET api.example.com 200 12 ms`.
function crumbLine(c) {
  const text = (v) => String(v).replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029]/g, (ch) => `\\u{${ch.charCodeAt(0).toString(16)}}`);
  // @region http-line: left out where only `cairn:llm` sends requests.
  if (c.http !== undefined) return text(`${c.http} ${c.host}${c.to === undefined ? "" : ` to ${c.to}`} ${c.failed ?? c.status} ${c.ms} ms`);
  // @end http-line
  // @region calls-line: left out with the calls region (`loader_js_for`).
  // `tool PayClaim ok 14 ms, changes true`
  if (c.ended !== undefined) {
    const { ms, ended, ...rest } = c;
    const [first, ...more] = Object.entries(rest).map(([k, v]) => `${k} ${v}`);
    return text([`${first} ${ended} ${ms} ms`, ...more].join(", "));
  }
  // @end calls-line
  return text(`${c.level.padEnd(5)} ${c.event}`);
}

async function isMainModule() {
  // Deno and Bun say so themselves; Node is asked which file it was told to run.
  if (HOST === "deno" || HOST === "bun") return import.meta.main === true;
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
  const code = await run();
  if (HOST === "deno") Deno.exitCode = code;
  else process.exitCode = code;
  // @region mcp-over: left out with the mcp region (`loader_js_for`).
  mcpOver?.(code);
  // @end mcp-over
}
