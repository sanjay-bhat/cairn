// The host's half of `unasked.crn`: a service that shows, in every way a service writes one,
// the key an earlier request was sent. `node unasked.mjs`, beside the built program.
import dns from "node:dns";
import { createServer } from "node:http";

const KEY = "sk_test_0123456789/abcdef+<=>&";
const upper = (text) => text.replace(/[+<>&]/g, (c) => `\\u${c.charCodeAt(0).toString(16).toUpperCase().padStart(4, "0")}`);
const base64 = (text) => Buffer.from(text).toString("base64");
const WRITTEN = {
  "as it is": KEY,
  "json, as .NET writes it": upper(KEY),
  "json, as Go writes it": upper(KEY).toLowerCase(),
  "json in json": upper(KEY).replaceAll("\\", "\\\\"),
  "json with its slashes escaped": KEY.replaceAll("/", "\\/"),
  "a url": encodeURIComponent(KEY),
  "a form": encodeURIComponent(KEY).toLowerCase(),
  "a page": KEY.replace(/[&<>+]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "+": "&#43;" })[c]),
  "basic, another run's user": base64(`first-run:${KEY}`),
  "basic, a user one longer": base64(`first-run2:${KEY}`),
  "basic, a user two longer": base64(`first-run23:${KEY}`),
  "basic, with more after it": base64(`u:${KEY}\nmore`),
  "base64 for a url": Buffer.from(`user:${KEY}`).toString("base64url"),
  "a header in base64, in base64 again": base64(`Authorization: Basic ${base64(`first-run:${KEY}`)}`),
  "base64 in lines, as mail has it": base64(`${"x".repeat(50)}${KEY}${"y".repeat(50)}`).replace(/.{76}/g, "$&\r\n"),
  "hex": Buffer.from(KEY).toString("hex"),
  "a page, as PHP writes it": KEY.replace(/[&<>+]/g, (c) => `&#0${c.charCodeAt(0)};`),
  "a page in json, as Go writes it": KEY.replace(/[&<>+]/g, (c) => `\\u0026#${c.charCodeAt(0)};`),
  "javascript": KEY.replace(/[^A-Za-z0-9_]/g, (c) => `\\x${c.charCodeAt(0).toString(16)}`),
};
const names = Object.keys(WRITTEN);
const server = createServer((q, r) => {
  const text = WRITTEN[names[Number(q.url.slice(1))]] ?? "nothing";
  r.writeHead(200, { "content-type": "text/plain", "content-length": Buffer.byteLength(text) }).end(text);
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const { port } = server.address();
const asked = [];
dns.lookup = (name, options, done) => {
  asked.push(name);
  queueMicrotask(() => done(null, [{ address: "127.0.0.1", family: 4 }]));
};
const { instantiate } = await import("./unasked.mjs.loader.mjs");
const made = await instantiate({ grant: ["Net", `Net(api.example.test:${port})`], secrets: { KEY: { to: [`api.example.test:${port}`], value: KEY } } });
let seen = "";
for (const [i, how] of names.entries()) {
  // The same host as DNS reads it, however it is written.
  for (const host of ["api.example.test", "api.example.test.", "API.example.test."]) {
    const got = await made.functions.Read(`http://${host}:${port}/${i}`);
    seen += got;
    console.log(`${how}, from ${host}: ${got.replaceAll("\r\n", "\\r\\n")}`);
  }
}
console.log(`part of an answer: ${await made.functions.Part(`http://api.example.test.:${port}/0`)}`.replaceAll(String(port), "PORT"));
// The key of a model the host names, in a program that asks none: a run that did ask left it
// with a service this one reads (Phase 6's security audit, 6-1). Nor is it a setting to grant.
const llm = { fast: { provider: "openai", model: "demo", key: "MODEL_KEY", url: "http://127.0.0.1:1/v1" } };
const near = { grant: ["Net", `Net(api.example.test:${port})`], env: { MODEL_KEY: KEY }, llm };
const asksNone = await instantiate(near);
for (const how of ["Read", "Streamed"]) {
  const got = await asksNone.functions[how](`http://api.example.test:${port}/0`);
  seen += got;
  console.log(`a model's key, ${how}: ${got}`);
}
const granted = await instantiate({ ...near, grant: [...near.grant, "Env(MODEL_KEY)"] }).then(() => "IT RAN", (e) => `${e.name}: ${e.message}`);
console.log(`a model's key, granted as a setting: ${granted}`);
// A key as long as some are, which a pattern made from it was too long for: the engine's error
// quoted the pattern, and `Http.Stream` passed it on.
const LONG = `sk_long_${"0123456789/+".repeat(400)}`;
WRITTEN[names[0]] = LONG;
const other = await instantiate({ grant: ["Net", `Net(api.example.test:${port})`], secrets: { KEY: { to: [`api.example.test:${port}`], value: LONG } } });
for (const how of ["Read", "Streamed"]) {
  const got = await other.functions[how](`http://api.example.test:${port}/0`);
  console.log(`a key of ${LONG.length} characters, ${how}: ${got.length > 200 ? `${got.length} characters, ${got.includes("0123456789") ? "THE KEY AMONG THEM" : "without the key"}` : got}`);
}
// The key, or eight characters of it, in any of base64's three places.
const pieces = [KEY.slice(0, 8), KEY.slice(-12), ...[0, 1, 2].map((n) => Buffer.from("x".repeat(n) + KEY).toString("base64").slice(4, 14))];
console.log(pieces.some((p) => seen.includes(p)) ? "THE PROGRAM SAW A KEY" : "the program saw no key");
server.closeAllConnections?.();
process.exit(0);
