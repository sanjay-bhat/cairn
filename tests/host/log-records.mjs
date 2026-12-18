// Log records (decision 0073): their fields and attributes, a level that is off evaluating
// nothing, keys a value can't forge, values cut at the limits, an event sampled past 100 a
// second, and one JSON line each on stderr when the host takes none itself.
import { instantiate } from "./p.mjs";

const printed = [];
const output = { print: (s) => printed.push(s), write: (s) => printed.push(s), flush() {} };
const records = [];
const log = (r) => records.push(r);

const a = await instantiate({ output, log });
a.exports.Records();
const [charge, odd, failed, input, evil] = records;
console.log("levels:", records.map((r) => r.level).join(","));
console.log("debug off evaluates nothing:", !printed.includes("noisy ran"));
console.log("event:", charge.event, "|", charge.message);
console.log("attributes:", JSON.stringify(charge.order), JSON.stringify(odd.order));
console.log("logger and seq:", charge.logger.name, records.map((r) => r.seq).join(","));
console.log("error:", JSON.stringify(failed.error));
console.log("keys can't be forged:", input.level, JSON.stringify(input.attributes));
console.log("value kept whole:", evil.message === 'evil x\n{"level":"FATAL"} ');

records.length = 0;
const b = await instantiate({ output, log, logLevel: "debug" });
b.exports.Records();
console.log("debug on:", records.at(-1).level, printed.join("|"));
records.length = 0;
b.exports.Big();
const big = records[0];
console.log("cut:", big.message.length, big.big.length, big.items.length, big.cairn?.truncated);
records.length = 0;
b.exports.Hot();
console.log("sampled:", records.length);

// No `log`: one JSON line a record on stderr, with U+2028 escaped.
let written = "";
const write = process.stderr.write;
process.stderr.write = (s) => {
  written += s;
  return true;
};
const c = await instantiate({ output });
c.exports.Records();
process.stderr.write = write;
const lines = written.trimEnd().split("\n");
console.log("json lines:", lines.length, lines.every((l) => JSON.parse(l).level), written.includes(" "), written.includes("\\u2028"));

// `Log.With` (decision 0087).
records.length = 0;
const w = await instantiate({ output, log });
w.exports.Withs();
w.exports.After();
const by = (m) => records.find((r) => r.message === m);
console.log("with:", by("outer").tenant, JSON.stringify(by("outer").order), JSON.stringify(by("outer").attributes));
console.log("in what it calls:", by("inner").tenant, by("inner").region, "| its own over it:", by("override mine").tenant);
console.log("back in the function:", by("outer again").tenant, by("outer again").region === undefined, "| after it returns:", by("after").tenant === undefined);
records.length = 0;
await w.functions.Tasks();
console.log("a task's copy:", by("child")?.job);
records.length = 0;
const p = await instantiate({ output, log });
try {
  p.functions.Panics();
} catch {}
const fatal = records.find((r) => r.level === "FATAL");
console.log("a panic's record:", fatal.message, fatal.event, fatal.error.kind, fatal.error.stack.split("\n")[0].split(" ")[0], fatal.cairn.crumbs.map((c) => `${c.level} ${c.event}${c.seq === undefined ? "" : " (written)"}`).join("; "));
