// The host's half of `costly.crn`: a service that shows what it is asked to, and the time each
// answer took this thread. `node costly.mjs`, beside the built program.
import { createServer } from "node:http";

const KEY = "sk_test_0123456789/abcdef";
const SHOWN = {
  plain: "hello",
  words: "a customer's name and address, ".repeat(6500),
  "base64 of base64": Buffer.from(Buffer.from("V".repeat(110_000)).toString("base64")).toString("base64"),
  "one letter": "V".repeat(200_000),
  "escapes of escapes": "%25".repeat(65_000),
  "a page's, never ended": "&#0".repeat(65_000),
};
const server = createServer((q, r) => r.end(SHOWN[decodeURIComponent(q.url.slice(1))]));
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const at = `http://127.0.0.1:${server.address().port}`;
const { instantiate } = await import("./costly.mjs.loader.mjs");
const made = await instantiate({ grant: ["Net", `Net(${at.slice(7)})`], secrets: { KEY: { to: [at.slice(7)], value: KEY } } });
const long = await made.functions.As(`${at}/plain`, "a".repeat(3500));
console.log(`a user's name of 3,500 characters: ${long.includes("sk_") ? "THE PROGRAM SAW THE KEY" : long.slice(0, 200)}`);
for (let i = 0; i < 400; i++) await made.functions.As(`${at}/plain`, `customer-number-${i}@example.com`);
for (const how of Object.keys(SHOWN)) {
  const began = performance.now();
  const n = await made.functions.Read(`${at}/${encodeURIComponent(how)}`);
  const took = performance.now() - began;
  console.log(`${how}, after 400 names: ${n > 0 ? "read" : "NOT READ"}${took < 2000 ? "" : `, IN ${took.toFixed(0)} MS`}`);
}
server.closeAllConnections?.();
process.exit(0);
