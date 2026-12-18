// Streamed answers held in this process (decision 0083), for what takes a clock to see: a
// reader that leaves halfway, which stops the producer where it waits; a reader that
// stops taking items, which is given up on; the comment line that fills a quiet stream of
// events; a panic halfway; a stop with a stream in flight; and the record of each.
import net from "node:net";
import { instantiate } from "./serve.mjs";

const printed = [];
const output = { print: (s) => printed.push(s), write() {}, flush() {} };
const records = [];
const made = await instantiate({
  grant: ["Serve", "Clock"],
  output,
  log: (r) => records.push(r),
  serve: { listen: "127.0.0.1:0", stall: 300, quiet: 100, drain: 300 },
});
const main = made.call("main").then(() => "returned", (e) => e.name);
const { port } = await made.serve.listening;
const base = `http://127.0.0.1:${port}`;
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const ended = (path) => records.filter((r) => r.event === "http.request" && r.url?.path === path).map((r) => r.cairn?.stream?.end).join(",");

// A reader that takes two lines and leaves: nothing more is made.
{
  const r = await fetch(base + "/forever");
  const reader = r.body.getReader();
  let got = "";
  while (got.split("\n").length < 3) got += new TextDecoder().decode((await reader.read()).value);
  await reader.cancel();
  await wait(400);
  console.log("a reader that leaves:", JSON.stringify(got), "| made:", printed.filter((p) => p.startsWith("made")).join(", "), "| ended:", ended("/forever"));
}

// A reader that stops taking items: given up on after `stall`, and the producer stopped.
// The socket is never read, so what the server sends piles up until nothing more can go.
{
  const socket = net.connect(port, "127.0.0.1");
  socket.pause();
  socket.write(`GET /big HTTP/1.1\r\nHost: 127.0.0.1:${port}\r\n\r\n`);
  let at = 0;
  while (ended("/big") === "" && at < 100) {
    await wait(50);
    at++;
  }
  socket.destroy();
  console.log("a reader that stops taking: ended:", ended("/big"), "| within the limit and some:", at * 50 < 3000);
}

// A stream of events that is quiet for a while: comment lines in the quiet, then the event.
{
  const text = await (await fetch(base + "/thinking")).text();
  const comments = text.split("\n\n").filter((part) => part === ":" || part === ": ").length;
  console.log("a quiet stream of events: comment lines first:", comments >= 2, "| then:", JSON.stringify(text.slice(text.indexOf("data:"))));
}

// A panic halfway: the connection is cut, and the log has the panic under the request's id.
{
  const r = await fetch(base + "/breaks");
  const seen = await r.text().then(() => "an end", () => "a failure");
  await wait(50);
  const request = records.find((x) => x.event === "http.request" && x.url?.path === "/breaks");
  const panic = records.find((x) => x.event === "panic" && x.http?.request?.id === request?.http?.request?.id);
  console.log("a panic halfway: the reader saw", seen, "| ended:", ended("/breaks"), "| the panic:", panic?.message);
}

// A stop with a stream in flight: it runs on until the stop's `drain`, then is cut, and
// recorded so (decision 0084).
{
  const r = await fetch(base + "/forever");
  const reader = r.body.getReader();
  await reader.read();
  // And a request whose handler would take longer than the stop allows.
  const slower = fetch(base + "/slower").then((x) => x.status, () => "dropped");
  await wait(50);
  const stopped = performance.now();
  made.serve.stop();
  const seen = await (async () => {
    try {
      for (;;) if ((await reader.read()).done) return "an end";
    } catch {
      return "a failure";
    }
  })();
  await made.serve.finished;
  const took = performance.now() - stopped;
  await wait(50);
  await main;
  console.log("a stop with a stream in flight: the reader saw", seen, "| ended:", ended("/forever"));
  console.log("and a request longer than the stop allows:", await slower, "| the stop took its limit and no more:", took >= 280 && took < 1500);
}

const sizes = records.filter((r) => r.event === "http.request" && r.url?.path === "/thinking").map((r) => r.http?.response?.body?.size);
console.log("bytes sent, as the record has them:", sizes.join(","));
process.exit(0);
