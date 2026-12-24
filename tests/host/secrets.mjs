// The host's half of `secrets.crn` (decision 0100): two servers on this machine, a stand-in
// for DNS, and what the program is granted. `node secrets.mjs`, beside the built program.
import dns from "node:dns";
import { createServer } from "node:http";
import zlib from "node:zlib";

const KEY = "sk_test_0123456789/abcdef+=";
const APART = "key-for-a-header-of-its-own";
const seen = (q) => `authorization ${q.headers.authorization ?? "none"}, x-api-key ${q.headers["x-api-key"] ?? "none"}`;
// The same for this script to print: each credential by a name from here, never as it came.
const basic = Buffer.from(`ada:${KEY}`).toString("base64");
const NAMES_OF = new Map([
  [undefined, "none"], [`Bearer ${KEY}`, "Bearer <the key>"], [`Basic ${basic}`, "Basic <ada and the key>"], [APART, "<the other key>"],
  ["Bearer from-an-answer", "Bearer from-an-answer"], ["from-an-answer", "from-an-answer"],
]);
const nameOf = (text) => NAMES_OF.get(text) ?? "SOMETHING ELSE";
const named = (q) => `authorization ${nameOf(q.headers.authorization)}, x-api-key ${nameOf(q.headers["x-api-key"])}`;
// What the servers were really sent, checked here since the program may not be shown it.
const sent = [];
const listen = (handler) => new Promise((ok) => {
  const s = createServer(handler);
  s.listen(0, "127.0.0.1", () => ok(s));
});
// Each address under `/coded/`: the coding its answer says it is in, its status and its body.
const words = Buffer.from("read as it was written");
const CODED = new Map([
  ["/coded/gzip", ["gzip", 200, zlib.gzipSync(words)]],
  ["/coded/x-gzip", ["x-gzip", 200, zlib.gzipSync(words)]],
  ["/coded/br", ["br", 200, zlib.brotliCompressSync(words)]],
  ["/coded/deflate", ["deflate", 200, zlib.deflateSync(words)]],
  ["/coded/deflate-raw", ["deflate", 200, zlib.deflateRawSync(words)]],
  ["/coded/zstd", ["zstd", 200, zlib.zstdCompressSync(words)]],
  ["/coded/gzip-empty", ["gzip", 200, ""]],
  ["/coded/deflate-empty", ["deflate", 200, ""]],
  ["/coded/gzip-204", ["gzip", 204, ""]],
]);
const other = await listen((q, r) => {
  const coded = CODED.get(q.url);
  if (coded !== undefined) return r.writeHead(coded[1], { "content-type": "text/plain", "content-encoding": coded[0] }).end(coded[2]);
  sent.push(`other ${named(q)}`);
  r.end(`other saw ${seen(q)}`);
});
let last = "";
let turn = () => {};
const server = await listen((q, r) => {
  if (q.url === "/last") return r.end(`the last was ${last}`);
  last = seen(q);
  if (q.url.startsWith("/say?")) return r.writeHead(200, { "content-type": "text/plain" }).end(`x${q.url.slice(5)}`);
  if (q.url === "/part") return r.writeHead(206, { "content-range": "bytes 0-29/90" }).end(seen(q).slice(0, 30));
  if (q.url === "/coding") return r.writeHead(200, { "content-encoding": "rot13" }).end(seen(q));
  if (q.url === "/turns") {
    turn = () => r.end(`{"line":"second, sk_test_01"}`);
    return r.write('{"line":"first"}\n');
  }
  if (q.url === "/turn") {
    turn();
    return r.end();
  }
  if (q.url === "/slow") return setTimeout(() => r.end("slow"), 150);
  if (q.url === "/early") return r.end("early");
  if (q.url === "/whoami") return setTimeout(() => r.end(`it was ${q.headers.authorization}`), 300);
  sent.push(`${q.url} ${named(q)}`);
  const to = { "/here": "/", "/away": `http://127.0.0.1:${other.address().port}/`, "/metadata": "http://169.254.169.254/latest" }[q.url];
  if (to !== undefined) return r.writeHead(302, { location: to }).end();
  if (q.url === "/pieces") {
    const text = `it was ${q.headers.authorization}, sk_test_012 and that\n`;
    r.write(text.slice(0, 22));
    setTimeout(() => r.write(text.slice(22, 30)), 40);
    return setTimeout(() => r.end(text.slice(30)), 80);
  }
  // A key as services write one back: in JSON, with `/` escaped as PHP does, and in a URL.
  if (q.url === "/written") return r.end([JSON.stringify(q.headers.authorization), JSON.stringify(q.headers.authorization).replaceAll("/", "\\/"), encodeURIComponent(q.headers.authorization.slice(7))].join(" "));
  r.setHeader("x-seen", seen(q));
  r.end(seen(q));
});
const port = server.address().port;

// A name's address, asked for as the connection is made, and once: a check made apart is
// got round by a name whose second answer is another. `changes.example` counts.
let asked = 0;
const NAMES = {
  "inside.example": () => "127.0.0.1",
  "changes.example": () => (asked++ === 0 ? "10.0.0.7" : "127.0.0.1"),
  "named-metadata.example": () => "169.254.169.254",
  "named.example": () => "127.0.0.1",
};
dns.lookup = (name, options, done) => {
  const address = NAMES[name]?.();
  queueMicrotask(() => (address === undefined ? done(Object.assign(new Error("no such name here"), { code: "ENOTFOUND" })) : done(null, [{ address, family: 4 }])));
};

// Node makes what connects for `fetch` when it is first used, and the loader takes its own
// from there: a host that has used it must see all of this just the same.
if (process.argv.includes("fetched")) await (await fetch(`http://127.0.0.1:${port}/early`)).text();
const { instantiate } = await import("./secrets.mjs.loader.mjs");
const hidden = (text) => text.replaceAll(String(port), "PORT").replaceAll(String(other.address().port), "OTHER");
let out = "";
const output = { print: (t) => (out += `${t}\n`), write: (t) => (out += t), flush() {} };
const modules = { test: { base: () => `http://127.0.0.1:${port}`, other: () => `http://127.0.0.1:${other.address().port}` } };
// Nothing inherited grants or names anything.
Object.prototype.INHERITED = "in the prototype";
const made = await instantiate({
  grant: ["Net", `Net(127.0.0.1:${port})`, `Net(127.0.0.1:${other.address().port})`, "Net(named-metadata.example)", "Net(named.example:*)", "Env(PORT)", "Env(EMPTY)", "Env(UNSET)", "Env(KEY)", "Dom"],
  env: { PORT: "8080", EMPTY: "", KEY, LINE: `${KEY}\n`, BLANK: "", HOME: "/home/ada" },
  secrets: { KEY: `127.0.0.1:${port}`, APART: { to: [`127.0.0.1:${port}`], header: "X-Api-Key", value: APART }, LINE: `127.0.0.1:${port}`, BLANK: "example.com" },
  modules, output,
});
await made.functions.Attack();
out += "\nwith hosts named, and not `Net`\n";
const few = await instantiate({ grant: [`Net(127.0.0.1:${port})`, "Net(*.example.org)", "Net(api.example.net)", "Env(PORT)", "Dom"], modules, output });
await few.functions.Few();
console.log(hidden(out));
// Two instances of one loader, the second with no key: requests hidden inside its own can't
// leave the first one's answer on a connection both use.
{
  const at = `http://127.0.0.1:${port}`;
  const grant = [`Net(127.0.0.1:${port})`, "Env(PORT)", "Dom"];
  const keyed = await instantiate({ grant, env: { KEY }, secrets: { KEY: `127.0.0.1:${port}` }, modules, output });
  const thief = await instantiate({ grant, modules, output });
  const inner = "GET /early HTTP/1.1\r\nhost: x\r\n\r\nGET /slow HTTP/1.1\r\nhost: x\r\n\r\n";
  const answers = [await thief.functions.Whole(`${at}/early`, "content-length", "180", ""), await thief.functions.Whole(`${at}/early`, "", "", inner)];
  const theirs = keyed.functions.Keyed(`${at}/whoami`);
  await new Promise((ok) => setTimeout(ok, 20));
  answers.push(await thief.functions.Whole(`${at}/early`, "", "", ""), await theirs);
  console.log(hidden(answers.map((a) => (/Content: "([^"]*)"/.exec(a) ?? [, a])[1]).join("\n")));
  console.log(answers.some((a) => a.includes(KEY)) ? "AN INSTANCE WITH NO KEY SAW ONE" : "an instance with no key saw none");
}
console.log(`a name was asked about ${asked} time for one request`);
console.log("what the servers were sent");
for (const line of sent) console.log(hidden(line));
console.log([KEY, KEY.replaceAll("/", "\\/"), encodeURIComponent(KEY)].some((k) => out.includes(k)) || out.includes(APART) || out.includes(basic) ? "THE PROGRAM SAW A KEY" : "the program saw no key");
// What a host may not write.
for (const options of [{ grant: ["Env", "Net", "Dom"] }, { grant: ["Net(https://example.com)", "Env(PORT)", "Dom"] }, { grant: ["Net", "Dom"], secrets: { KEY: "" } }, { grant: ["Net", "Dom"] }]) {
  console.log(await instantiate({ modules, output, ...options }).then(() => "started", (e) => `${e.name}: ${e.message}`));
}
server.closeAllConnections?.();
other.closeAllConnections?.();
process.exit(0);
