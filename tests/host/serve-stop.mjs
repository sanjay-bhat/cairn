// A server told to stop at the awkward moments: with a request's body still arriving, with
// a request's record still owed, and with a log that throws. Every request is answered and
// has its record, and the server finishes whatever the log does.
import http from "node:http";
import net from "node:net";
import { instantiate } from "./serve.mjs";

const output = { print() {}, write() {}, flush() {} };
const start = async (log) => {
  const made = await instantiate({ grant: ["Serve", "Clock"], output, log, serve: { listen: "127.0.0.1:0" } });
  const main = made.call("main").then(() => "returned", (e) => e.name);
  const at = await made.serve.listening;
  return { made, main, port: at.port };
};
const within = (promise, ms) => Promise.race([promise.then(() => "finished"), new Promise((r) => setTimeout(() => r("never finished"), ms))]);

// 1. The headers and five bytes of the body, then the stop, then the rest of the body.
{
  const records = [];
  const { made, main, port } = await start((r) => records.push(`${r.event} ${r.message}`));
  await fetch(`http://127.0.0.1:${port}/hello`);
  const body = Buffer.from('{"sku":"pen","qty":2}');
  const answer = new Promise((resolve) => {
    const s = net.connect(port, "127.0.0.1");
    let got = "";
    s.on("data", (d) => (got += d.toString("latin1")));
    s.on("close", () => resolve(got === "" ? "nothing came back" : got.split("\r\n")[0]));
    s.on("error", () => {});
    s.write(`POST /orders HTTP/1.1\r\nHost: 127.0.0.1:${port}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: ${body.length}\r\n\r\n`);
    s.write(body.subarray(0, 5));
    setTimeout(() => {
      made.serve.stop();
      setTimeout(() => s.write(body.subarray(5)), 20);
    }, 50);
  });
  console.log("a body that arrives after the stop:", await answer);
  console.log("the server:", await within(made.serve.finished, 2000), await main);
  await new Promise((r) => setTimeout(r, 50));
  console.log("its records:", records.filter((r) => r.startsWith("http.request")).join(" | "));
}

// The stop, made in the turn a request's answer is handed over: its record is still owed.
const end = http.ServerResponse.prototype.end;
let atAnswer = null;
http.ServerResponse.prototype.end = function (...given) {
  const result = end.apply(this, given);
  const act = atAnswer;
  atAnswer = null;
  act?.();
  return result;
};

// 2. The record owed is written by the stop, before it returns.
{
  const seen = [];
  const { made, main, port } = await start((r) => r.event === "http.request" && seen.push(`record ${r.message}`));
  atAnswer = () => {
    seen.push("stop called");
    made.serve.stop();
    seen.push("stop returned");
  };
  const status = await fetch(`http://127.0.0.1:${port}/hello`).then((r) => r.status, () => "dropped");
  console.log("a record owed at the stop:", status, "|", seen.join(", "));
  console.log("the server:", await within(made.serve.finished, 2000), await main);
}

// 3. A log that throws on that record: the stop throws what it threw, and still finishes.
{
  const seen = [];
  const { made, main, port } = await start((r) => {
    if (r.event === "http.request") throw new Error("the log failed");
  });
  atAnswer = () => {
    try {
      made.serve.stop();
      seen.push("stop returned");
    } catch (e) {
      seen.push(`stop threw: ${e.message}`);
    }
  };
  const status = await fetch(`http://127.0.0.1:${port}/hello`).then((r) => r.status, () => "dropped");
  console.log("a log that throws at the stop:", status, "|", seen.join(", "));
  console.log("the server:", await within(made.serve.finished, 2000), await main);
}
process.exit(0);
