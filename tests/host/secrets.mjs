// The host's half of `secrets.crn` (decision 0100): two servers on this machine, a stand-in
// for DNS, and what the program is granted. `node secrets.mjs`, beside the built program.
import dns from "node:dns";
import { createServer } from "node:http";
import zlib from "node:zlib";

const KEY = "sk_test_0123456789/abcdef+=";
const APART = "key-for-a-header-of-its-own";
const seen = (q) => `authorization ${q.headers.authorization ?? "none"}, x-api-key ${q.headers["x-api-key"] ?? "none"}`;
// What the servers were really sent, checked here since the program may not be shown it.
const sent = [];
const listen = (handler) => new Promise((ok) => {
  const s = createServer(handler);
  s.listen(0, "127.0.0.1", () => ok(s));
});
const CODED = {
  gzip: zlib.gzipSync, "x-gzip": zlib.gzipSync, br: zlib.brotliCompressSync, deflate: zlib.deflateSync, "deflate-raw": zlib.deflateRawSync, zstd: zlib.zstdCompressSync,
};
const other = await listen((q, r) => {
  if (q.url.startsWith("/coded/")) {
    const [, , how] = q.url.split("/");
    const coding = how.replace(/-(raw|empty|204)$/, "");
    if (how.endsWith("-204")) return r.writeHead(204, { "content-encoding": coding }).end();
    return r.writeHead(200, { "content-type": "text/plain", "content-encoding": coding }).end(how.endsWith("-empty") ? "" : CODED[how]("read as it was written"));
  }
  sent.push(`other ${seen(q)}`);
  r.end(`other saw ${seen(q)}`);
});
let last = "";
let turn = () => {};
const server = await listen((q, r) => {
  if (q.url === "/last") return r.end(`the last was ${last}`);
  last = seen(q);
  if (q.url.startsWith("/say?")) return r.end(`x${q.url.slice(5)}`);
  if (q.url === "/part") return r.writeHead(206, { "content-range": "bytes 0-29/90" }).end(seen(q).slice(0, 30));
  if (q.url === "/coding") return r.writeHead(200, { "content-encoding": "rot13" }).end(seen(q));
  if (q.url === "/turns") {
    turn = () => r.end(`second, sk_test_01`);
    return r.write("first\n");
  }
  if (q.url === "/turn") {
    turn();
    return r.end();
  }
  if (q.url === "/slow") return setTimeout(() => r.end("slow"), 150);
  if (q.url === "/early") return r.end("early");
  if (q.url === "/whoami") return setTimeout(() => r.end(`it was ${q.headers.authorization}`), 300);
  sent.push(`${q.url} ${seen(q)}`);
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
const basic = Buffer.from(`ada:${KEY}`).toString("base64");
for (const line of sent) console.log(hidden(line).replaceAll(basic, "<ada and the key>").replaceAll(KEY, "<the key>").replaceAll(APART, "<the other key>"));
console.log([KEY, KEY.replaceAll("/", "\\/"), encodeURIComponent(KEY)].some((k) => out.includes(k)) || out.includes(APART) || out.includes(basic) ? "THE PROGRAM SAW A KEY" : "the program saw no key");
// What a host may not write.
for (const options of [{ grant: ["Env", "Net", "Dom"] }, { grant: ["Net(https://example.com)", "Env(PORT)", "Dom"] }, { grant: ["Net", "Dom"], secrets: { KEY: "" } }, { grant: ["Net", "Dom"] }]) {
  console.log(await instantiate({ modules, output, ...options }).then(() => "started", (e) => `${e.name}: ${e.message}`));
}
server.closeAllConnections?.();
other.closeAllConnections?.();
process.exit(0);
