// Whose trace and trail a served panic carries, and what the serving task keeps (decision
// 0087; found wrong by milestone 7's review). One instance, so that a task one request left
// running panics while another request is in flight on it.
import { instantiate } from "./context.mjs";

const logs = [];
const output = { print() {}, write() {}, flush() {} };
const start = async () => {
  const made = await instantiate({ grant: ["Serve", "Clock"], output, log: (r) => logs.push(r), serve: { listen: "127.0.0.1:0", instances: 1, queue: 4 } });
  const main = made.call("main").then(() => "returned", (e) => e.name);
  const at = await made.serve.listening;
  return { made, main, get: (path) => fetch(`http://127.0.0.1:${at.port}${path}`).then((r) => r.status, () => "dropped") };
};
const line = (path) => logs.find((r) => r.event === "http.request" && r.url.path === path);

// Alice's request leaves a task that panics 150 ms later, while Carol's is in flight.
let s = await start();
const alice = await s.get("/leaves-a-task?user=alice");
const carol = await s.get("/slow?user=carol");
await new Promise((r) => setTimeout(r, 100));
const fatal = logs.filter((r) => r.level === "FATAL");
console.log("statuses:", alice, carol, "| records of the panic:", fatal.length, "| other errors:", logs.filter((r) => r.level === "ERROR" && r.event !== "http.request").length);
console.log("the panic is its own request's:", fatal[0].trace_id === line("/leaves-a-task").trace_id, fatal[0].http.request.id === line("/leaves-a-task").http.request.id, fatal[0].cairn.crumbs.map((c) => c.event).join(", "));
console.log("the request that lost its instance:", line("/slow").error?.kind, line("/slow").trace_id !== fatal[0].trace_id, line("/slow").cairn.crumbs.map((c) => c.event).join(", "));
console.log("what the serving task wrote with Log.With is on a request's records:", logs.find((r) => r.message === "handling").region);
s.made.serve.stop();
await s.made.serve.finished;

// The same with nothing in flight: still one record, with the task's own trace.
logs.length = 0;
s = await start();
await s.get("/leaves-a-task?user=dora");
await new Promise((r) => setTimeout(r, 400));
const idle = logs.filter((r) => r.level === "FATAL");
console.log("with the instance idle:", idle.length, idle[0]?.trace_id === line("/leaves-a-task").trace_id, "| other errors:", logs.filter((r) => r.level === "ERROR").length);
s.made.serve.stop();
await s.made.serve.finished;

// After serving, the task that served has its own context back: no request's trace, and
// its own attributes.
logs.length = 0;
s = await start();
await s.get("/hello?user=erin");
s.made.serve.stop();
await s.made.serve.finished;
console.log("the serving task:", await s.main);
const stopped = logs.find((r) => r.message === "stopped");
console.log("after serving:", stopped.region, stopped.trace_id, stopped.user);
