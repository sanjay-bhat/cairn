// A program that serves, held in this process: the pool of instances and the queue behind
// it, a stop with a request in flight, serving with nothing listening (an edge worker's
// way), and the record the host writes for each request.
import { instantiate } from "./serve.mjs";

const lines = [];
const logs = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const made = await instantiate({ grant: ["Serve", "Clock"], output, log: (r) => logs.push(r), serve: { listen: "127.0.0.1:0", instances: 3, queue: 2 } });
const main = made.call("main").then(() => "returned", (e) => e.name);
const at = await made.serve.listening;
const base = `http://127.0.0.1:${at.port}`;
const status = (path) => fetch(base + path).then((r) => r.status, () => "dropped");

console.log("one:", await status("/hello"));
// A caller's trace is joined; the request id stays the server's (decision 0087).
const caller = "00f067aa0ba902b7";
const traced = await fetch(base + "/hello", { headers: { traceparent: `00-4bf92f3577b34da6a3ce929d0e0e4736-${caller}-01` } }).then((r) => r.status);
// Three instances answer three at once, two more wait their turn, and the rest are told
// to come back.
const began = Date.now();
const many = await Promise.all(Array.from({ length: 7 }, () => status("/slow")));
console.log("7 at once, 3 instances, a queue of 2:", many.sort().join(" "), Date.now() - began < 2500 ? "in time" : "slow");
console.log("a panic:", await status("/boom"), "then:", await status("/hello"));
const flying = status("/slow");
await new Promise((r) => setTimeout(r, 100));
made.serve.stop();
// It is let finish (decision 0084), and every instance's `Http.Serve` returns: each that
// printed "starting" prints "stopped", but the one that panicked.
console.log("in flight at the stop:", await flying);
await made.serve.finished;
console.log("the first instance:", await main);
await new Promise((r) => setTimeout(r, 100));
const count = (s) => lines.filter((l) => l === s).length;
console.log("the statements after Http.Serve ran in each instance but the one that panicked:", count("starting") - count("stopped") === 1);
console.log("after the stop:", await status("/hello"));

const kinds = {};
for (const r of logs) kinds[r.event] = (kinds[r.event] ?? 0) + 1;
console.log("records:", JSON.stringify(kinds));
const one = logs.find((r) => r.event === "http.request" && r.url.path === "/hello");
console.log("a request's:", one.level, one.message, one.logger.name, JSON.stringify(one.http.response), typeof one.duration_ms, /^[0-9a-f]{8}-\d+$/.test(one.http.request.id));
const panic = logs.find((r) => r.event === "panic");
console.log("a panic's:", panic.level, panic.message, "|", panic.error.stack.split("\n")[0]);
const failed = logs.find((r) => r.event === "http.request" && r.http.response.status_code === 500);
console.log("and its request's:", failed.level, failed.message, failed.http.request.id === panic.http.request.id);
const joined = logs.find((r) => r.event === "http.request" && r.parent_span_id === caller);
console.log("a request with a traceparent:", traced, joined?.trace_id, /^[0-9a-f]{16}$/.test(joined?.span_id ?? "") && joined.span_id !== caller);
console.log("one without has a trace of its own:", /^[0-9a-f]{32}$/.test(one.trace_id), one.parent_span_id === undefined);
console.log("the panic's trace and trail are its request's:", panic.trace_id === failed.trace_id, JSON.stringify(panic.cairn?.crumbs) === JSON.stringify(failed.cairn?.crumbs));

// Nothing listening: the host calls `handle`, and none of the program runs before it does.
lines.length = 0;
const edge = await instantiate({ grant: ["Serve", "Clock"], output, log() {}, serve: { listen: false } });
console.log("before a request:", lines.join(" | ") || "nothing has run");
const r = await edge.serve.handle(new Request("https://shop.example/orders", { method: "POST", headers: { "content-type": "application/json" }, body: '{"sku":"ink","qty":1}' }));
console.log("handle:", r.status, r.headers.get("location"), await r.text());
const two = await Promise.all([edge.serve.handle(new Request("https://shop.example/slow")), edge.serve.handle(new Request("https://shop.example/slow"))]);
console.log("two at once:", two.map((x) => x.status).join(" "));
edge.serve.stop();
