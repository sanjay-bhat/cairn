// What a server does with callers who mean it harm, and with answers that can't be sent (the
// security review of 23 December 2026): a header Node ends the process over, an error while
// an answer is written, a form from a page on another site behind a proxy's headers, and
// bodies that never finish arriving.
import http from "node:http";
import net from "node:net";
import { instantiate } from "./serve.mjs";

const logs = [];
const quiet = { print() {}, write() {}, flush() {} };
const start = async (serve) => {
  const made = await instantiate({ grant: ["Serve", "Clock"], output: quiet, log: (r) => logs.push(r), serve });
  if (serve.listen === false) return { made };
  made.call("main").catch(() => {});
  const { port } = await made.serve.listening;
  return { made, port, base: `http://127.0.0.1:${port}` };
};
const pause = (ms) => new Promise((r) => setTimeout(r, ms));
const wait = async (until, most = 8000) => {
  for (const began = Date.now(); !until() && Date.now() - began < most; ) await pause(20);
  return until();
};
const { made, port, base } = await start({ listen: "127.0.0.1:0", bodies: 3_000_000, arrive: 2000 });
const ask = (path, method = "GET") =>
  new Promise((resolve) => {
    const req = http.request(base + path, { method, agent: false }, (res) => {
      res.resume();
      res.on("end", () => resolve(res.statusCode));
      res.on("error", () => resolve("cut"));
    });
    req.on("error", () => resolve("dropped"));
    req.end();
  });

// Every header Node, or HTTP itself, does something of its own with.
const odd = [];
const names = ["trailer", "Trailer", "transfer-encoding", "te", "connection", "keep-alive", "upgrade", "expect", "content-length", "content-encoding", "content-range", "date", "set-cookie", "host", "proxy-connection", "proxy-authenticate", "www-authenticate", "location", "link", "content-disposition", "vary", "__proto__", "constructor"];
for (const name of names) {
  for (const value of ["x", "close", "chunked", "0", "100-continue", ""]) {
    for (const [method, status] of [["GET", 200], ["HEAD", 200], ["GET", 204], ["HEAD", 304], ["GET", 426], ["POST", 500]]) {
      const path = `/header?status=${status}&name=${encodeURIComponent(name)}&value=${encodeURIComponent(value)}`;
      const got = await ask(path, method);
      // A `POST` with no type is one a page could send, and is refused.
      if (got !== (method === "POST" ? 403 : status)) odd.push(`${method} ${name}: ${value} ${status} gave ${got}`);
    }
  }
}
console.log("headers Node treats in a way of its own:", odd.length === 0 ? "each answered" : odd.join("; "));

// An answer that can't be written, before its head is sent and after.
const real = { writeHead: http.ServerResponse.prototype.writeHead, end: http.ServerResponse.prototype.end };
const once = (which) => {
  http.ServerResponse.prototype[which] = function () {
    http.ServerResponse.prototype[which] = real[which];
    if (which === "end") real.writeHead.call(this, 200, []), this.flushHeaders();
    throw new Error("made up");
  };
};
once("writeHead");
const whole = await fetch(base + "/hello");
const body = await whole.json();
console.log("an error before the head:", whole.status, body.error, "with its id:", body.requestId === whole.headers.get("x-request-id"));
once("writeHead");
console.log("before a stream's head:", (await fetch(base + "/lines")).status);
once("end");
http.ServerResponse.prototype.writeHead = function () {
  http.ServerResponse.prototype.writeHead = real.writeHead;
  return real.writeHead.call(this, 200, ["content-length", "50"]) && this.flushHeaders(), this;
};
once("end");
console.log("after the head:", await ask("/hello"));
http.ServerResponse.prototype.end = real.end;
const failures = logs.filter((r) => r.event === "http.response.failed");
console.log("each is logged:", failures.length === 3, failures[0]?.level, failures[0]?.http.request.id === body.requestId, "| then:", await ask("/hello"));
// A caller who leaves before the answer.
const leaver = net.connect(port, "127.0.0.1", () => leaver.write(`GET /slow HTTP/1.1\r\nHost: 127.0.0.1:${port}\r\n\r\n`));
await pause(80);
leaver.destroy();
await pause(400);
console.log("a caller who left:", logs.filter((r) => r.event === "http.response.failed").length === 3 ? "nothing failed" : "logged as a failure", "| then:", await ask("/hello"));

// Bodies that stop short of their end: they hold no more than the server's share between
// them, and only for so long.
const socks = [];
const seen = [];
for (let i = 0; i < 12; i++) {
  const c = net.connect(port, "127.0.0.1");
  c.on("error", () => {});
  c.on("data", (d) => (seen[i] ??= String(d).split(" ")[1]));
  c.write(`POST /orders HTTP/1.1\r\nHost: 127.0.0.1:${port}\r\nContent-Type: application/json\r\nContent-Length: 1000000\r\n\r\n`);
  c.write(Buffer.alloc(900_000, 97));
  socks.push(c);
}
await wait(() => seen.filter((s) => s === "503").length >= 9);
const refused = seen.filter((s) => s === "503").length;
console.log("12 half-sent bodies, room for 3 at most:", refused >= 9 ? "the rest told to come back" : `${refused} refused`, "| a request with no body:", await ask("/hello"));
const order = { method: "POST", headers: { "content-type": "application/json" }, body: '{"sku":"pen","qty":2}' };
await wait(() => socks.every((s) => s.destroyed || s.readyState === "closed" || seen[socks.indexOf(s)] !== undefined));
await pause(200);
console.log("once their time is up:", (await fetch(base + "/orders", order)).status);
for (const s of socks) s.destroy();
// One that is slow and honest, a few bytes at a time.
const slow = await new Promise((resolve) => {
  const c = net.connect(port, "127.0.0.1", async () => {
    c.write(`POST /orders HTTP/1.1\r\nHost: 127.0.0.1:${port}\r\nContent-Type: application/json\r\nContent-Length: ${order.body.length}\r\n\r\n`);
    for (const letter of order.body) {
      c.write(letter);
      await pause(30);
    }
  });
  c.once("data", (d) => resolve(String(d).split(" ")[1]));
});
console.log("a slow one within its time:", slow);
// A large one in many pieces comes whole.
const large = new Uint8Array(1_000_000).map((_, i) => i % 251);
const flipped = await new Promise((resolve) => {
  const req = http.request(base + "/flip", { method: "POST", headers: { "content-type": "image/png", "content-length": large.length } }, async (res) => {
    const parts = [];
    for await (const p of res) parts.push(p);
    resolve(Buffer.concat(parts));
  });
  void (async () => {
    for (let at = 0; at < large.length; at += 7777) {
      req.write(large.subarray(at, at + 7777));
      if (at % 5 === 0) await pause(0);
    }
    req.end();
  })();
});
console.log("a large one in pieces:", flipped.length === large.length && flipped.every((b, i) => b === 255 - large[i]) ? "whole" : "changed");
made.serve.stop();
await made.serve.finished;

// A host that hands requests over (`serve.handle`), whose requests are a browser's.
const { made: edge } = await start({ listen: false, bodies: 2_000_000, arrive: 400 });
const form = { "content-type": "text/plain" };
const json = { "content-type": "application/json" };
const evil = "https://evil.example";
const from = async (headers, at = "https://shop.example/orders") => (await edge.serve.handle(new Request(at, { method: "POST", body: order.body, headers }))).status;
for (const [what, headers, at] of [
  ["a form from another site", { ...form, origin: evil, "sec-fetch-site": "cross-site" }],
  ["and a header a proxy added", { ...form, origin: evil, "sec-fetch-site": "cross-site", "x-some-proxys-own": "1" }],
  ["from a browser that says only the origin", { ...form, origin: evil, "x-some-proxys-own": "1" }],
  ["that says only the site", { ...form, "sec-fetch-site": "cross-site", "x-some-proxys-own": "1" }],
  ["with no type and a token", { "content-type": "", origin: evil, "sec-fetch-site": "cross-site", authorization: "Bearer abc" }],
  ["from the same host at another port, with a header", { ...form, origin: "https://shop.example:8443", "x-csrf": "1" }],
  ["JSON from another site, which its browser asked about first", { ...json, origin: evil, "sec-fetch-site": "cross-site" }],
  ["a form from its own page, with a header", { ...form, origin: "https://shop.example", "sec-fetch-site": "same-origin", "x-csrf": "1" }],
  ["from its own page behind a proxy that renames it", { ...form, origin: "https://www.shop.example", "x-forwarded-host": "www.shop.example", "x-csrf": "1" }],
  ["from a page of the same site, with a header", { ...form, origin: "https://app.shop.example", "sec-fetch-site": "same-site", "x-csrf": "1" }],
  ["from a page whose origin is `null`, with a header", { ...form, origin: "null", "x-csrf": "1" }],
  ["from a tool or a webhook, with a header", { ...form, "x-signature": "1" }],
  ["from a tool, with none", form],
  ["at a port written out", { ...form, origin: "https://shop.example", host: "shop.example:443", "x-csrf": "1" }, "https://inside.example/orders"],
]) console.log(`${what}: ${await from(headers, at)}`);

// The same bounds on a body this way.
const trickle = (pieces, gap) =>
  new ReadableStream({
    async start(c) {
      for (const p of pieces) {
        try {
          c.enqueue(p);
        } catch {
          return;
        }
        await pause(gap);
      }
    },
  });
const send = (body) => edge.serve.handle(new Request("https://shop.example/orders", { method: "POST", headers: json, body, duplex: "half" })).then((r) => r.status);
console.log("handed over, a body that never ends:", await send(trickle([new Uint8Array(10)], 0)));
const held = Array.from({ length: 5 }, () => send(trickle([new Uint8Array(900_000).fill(97)], 0)));
console.log("five of them, with room for two:", (await Promise.all(held)).sort().join(" "));
console.log("then:", (await edge.serve.handle(new Request("https://shop.example/orders", order))).status);
edge.serve.stop();
process.exit(0);
