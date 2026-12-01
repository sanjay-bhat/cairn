// The page's side of the playground: starts the worker, sends it programs, and stops it
// when one runs too long. Used by the playground page and by the home page's errors
// section.

const utf8 = new TextEncoder();
const text = new TextDecoder();

/**
 * Applies the first fix of every diagnostic that has one, as an editor or a coding agent
 * would: each edit says which bytes of the source to replace, and with what. Fixes that
 * touch the same text as an earlier one are left for the next round.
 * Returns { source, applied }.
 */
export function applyFixes(source, diagnostics) {
  const edits = [];
  let applied = 0;
  for (const d of diagnostics) {
    const fix = d.fixes?.[0];
    if (!fix) continue;
    const clash = fix.edits.some((e) =>
      edits.some((o) => e.span.start < o.span.end && o.span.start < e.span.end ||
        (e.span.start === o.span.start && e.span.end === o.span.end)));
    if (clash) continue;
    edits.push(...fix.edits);
    applied++;
  }
  // Spans count bytes of UTF-8, so the edits are made on bytes, from the end backwards.
  let bytes = utf8.encode(source);
  edits.sort((a, b) => b.span.start - a.span.start);
  for (const e of edits) {
    const put = utf8.encode(e.replacement);
    const next = new Uint8Array(bytes.length - (e.span.end - e.span.start) + put.length);
    next.set(bytes.subarray(0, e.span.start));
    next.set(put, e.span.start);
    next.set(bytes.subarray(e.span.end), e.span.start + put.length);
    bytes = next;
  }
  return { source: text.decode(bytes), applied };
}

export class Playground {
  /** `timeout`: how long a program may run, in milliseconds, before it's stopped. */
  constructor({ timeout = 5000, onReady = () => {}, onFailed = () => {} } = {}) {
    this.timeout = timeout;
    this.onReady = onReady;
    this.onFailed = onFailed;
    this.next = 1;
    this.pending = new Map();
    this.version = null;
    this.start();
  }

  start() {
    this.worker = new Worker(new URL("./worker.mjs", import.meta.url), { type: "module" });
    this.worker.onmessage = ({ data }) => this.receive(data);
    this.worker.onerror = (event) => {
      event.preventDefault?.();
      // Before it was ever ready, the worker itself didn't load: nothing will answer.
      if (!this.version) this.fail(event.message || "the playground's worker didn't start");
    };
  }

  fail(message) {
    this.failed = message;
    this.onFailed(message);
    for (const [, p] of this.pending) p.resolve({ crash: message });
    this.pending.clear();
  }

  receive(data) {
    if (data.type === "ready") {
      this.version = data.version;
      this.onReady(data.version);
      return;
    }
    if (data.type === "failed") return this.fail(data.message);
    const p = this.pending.get(data.id);
    if (!p) return;
    if (data.type === "checked") {
      p.report = data.report;
      p.checkMs = data.ms;
      p.onChecked?.(data.report, data.ms);
      // The program starts now: the clock for "too long" starts with it.
      if (p.kind === "run" && data.report.built) {
        p.timer = setTimeout(() => this.stop(), this.timeout);
      }
    } else if (data.type === "output") {
      p.onOutput?.(data.text);
    } else if (data.type === "done") {
      clearTimeout(p.timer);
      this.pending.delete(data.id);
      const { id, type, ...rest } = data;
      p.resolve({ report: p.report, checkMs: p.checkMs, ...rest });
    }
  }

  send(kind, source, name, handlers = {}) {
    if (this.failed) return Promise.resolve({ crash: this.failed });
    const id = this.next++;
    return new Promise((resolve) => {
      this.pending.set(id, { kind, resolve, ...handlers });
      this.worker.postMessage({ id, kind, source, name });
    });
  }

  /** What `cairn check` says: resolves to { report }. */
  check(source, name) {
    return this.send("check", source, name);
  }

  /** `cairn fmt`: resolves to { ok, text }. */
  format(source, name) {
    return this.send("format", source, name);
  }

  /**
   * Checks, builds and runs. `onChecked(report)` is called before the program starts and
   * `onOutput(text)` as it prints. Resolves to { report, exit, ms, panic, truncated,
   * stopped, nothing, unsupported, crash }, whichever apply.
   */
  run(source, name, handlers) {
    return this.send("run", source, name, handlers);
  }

  /** Whether a program is running now. */
  get running() {
    return [...this.pending.values()].some((p) => p.kind === "run");
  }

  /**
   * Stops whatever is running by ending the worker, and starts a new one. Everything
   * that was waiting is answered with `stopped`: a check or a format can be asked again.
   */
  stop() {
    this.worker.terminate();
    const waiting = [...this.pending.values()];
    this.pending.clear();
    this.version = null;
    this.start();
    for (const p of waiting) {
      clearTimeout(p.timer);
      p.resolve({ report: p.report, checkMs: p.checkMs, stopped: true });
    }
  }
}
