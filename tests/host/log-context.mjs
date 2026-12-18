// Whose context a record carries (decision 0087), each case one milestone 7's review found
// wrong: a lent function called late, a panic in a task's first run, a host call's own
// trail, `Log.With` in a constructor, a cut value, and writes a prototype's setters see.
import { instantiate } from "./p.mjs";

const records = [];
const m = { later: (f) => new Promise((resolve) => setTimeout(() => resolve(f(1)), 30)) };
const options = { grant: ["Ffi", "Clock"], modules: { m }, log: (r) => records.push(r), output: { print() {}, write() {}, flush() {} } };
const by = (message) => records.find((r) => r.message === message);

const a = await instantiate(options);
await a.functions.Both();
console.log("a lent function called late:", by("callback, called for A").who, by("callback, called for A").secret, "| the other task:", by("B woke").who);

records.length = 0;
const b = await instantiate(options);
await b.functions.FirstRun().catch(() => {});
const fatal = records.filter((r) => r.level === "FATAL");
console.log("a panic in a task's first run:", fatal.length, fatal[0]?.cairn.crumbs.map((c) => c.event).join(", "));

records.length = 0;
const c = await instantiate(options);
c.functions.Earlier("alice");
try {
  c.functions.Panics();
} catch {}
console.log("a host call's own trail:", records.find((r) => r.level === "FATAL").cairn.crumbs.map((x) => x.event).join(", "));

records.length = 0;
const d = await instantiate(options);
d.functions.Makes();
console.log("in a constructor:", by("made").name, "| after it:", by("after the constructor").name);

// Setters on the prototypes, armed only while the program runs, and a sink that keeps one
// record without writing to an array.
let last;
const e = await instantiate({ ...options, log: (r) => (last = r) });
const seen = [];
const arm = (proto, key, name) => Object.defineProperty(proto, key, { configurable: true, set(v) { seen.push(`${name} <- ${JSON.stringify(v)}`); } });
for (const i of [0, 1, 2]) arm(Array.prototype, i, `Array.prototype[${i}]`);
for (const k of ["trace_id", "span_id", "seq"]) arm(Object.prototype, k, `Object.prototype.${k}`);
let threw = "nothing";
try {
  e.functions.Held("4111-1111");
} catch (error) {
  threw = error.message;
}
for (const i of [0, 1, 2]) delete Array.prototype[i];
for (const k of ["trace_id", "span_id", "seq"]) delete Object.prototype[k];
console.log("with setters on the prototypes: threw", threw, "| they saw:", seen.length === 0 ? "nothing" : seen.join("; ").slice(0, 200));
console.log("the record:", last.card, JSON.stringify(last.tags), last.big.length, "| marked cut:", last.cairn?.truncated, "| numbered:", typeof last.seq);
