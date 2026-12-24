// The host's half of `echoes.crn`: a service that shows the last key it was sent, in the ways
// the review of 23 December 2026 got one through. `node echoes.mjs`, beside the built program.
import { createServer } from "node:http";

const KEY = "sk_demo_51HxT0kQw8ZbN3vRy7LmPcD2e";
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
let last = "";
let changed = () => {};
// The lines of mail's base64 as a page writes them, each sent by itself.
const page = () => last.slice(6).replace(/.{76}/g, "$&\r\n").replace(/[+/=]/g, (c) => `&#${c.charCodeAt(0)};`).split(/(?<=\n)/);
// Text folded at 76 characters, after as many of its own as the program asked for.
const folded = (n) => `you: ${"a ".repeat(40).slice(0, n)} authorization: ${last} and no more`.match(/.{1,76}/g).map((l) => `${l}\n`);
const server = createServer(async (q, r) => {
  if (q.headers.authorization !== undefined) last = q.headers.authorization;
  const send = async (parts, ms) => {
    r.writeHead(200, { "content-type": "text/plain" }).flushHeaders();
    for (const part of parts) {
      r.write(part);
      await sleep(ms);
    }
    r.end();
  };
  if (q.url === "/page") return send(page(), 2);
  if (q.url.startsWith("/folded/")) return send(folded(Number(q.url.slice(8))), 2);
  if (q.url === "/last") return r.end(`the last request had ${Buffer.from(last.slice(6), "base64")}`);
  if (q.url === "/name") return r.writeHead(200, { [`x-saw-${KEY}`]: "1", "content-length": 0 }).end();
  if (q.url === "/away") return r.writeHead(302, { location: `http://${KEY}.example.test/` }).end();
  if (q.url === "/words") return send(Array.from({ length: 10 }, (_, i) => `word${i} `), 100);
  if (q.url === "/numbers") return send(Array.from({ length: 3 }, (_, i) => `{"ts":176651000012345${i}}\n`).concat("", "", "", ""), 150);
  if (q.url === "/held") return send(["ready\n", "", "", "", "", ""], 150);
  if (q.url === "/ids") return send(Array.from({ length: 6 }, (_, i) => `550e8400-e29b-41d4-a716-44665544000${i}\n`), 150);
  if (q.url === "/changing") {
    r.writeHead(200).write("before\n");
    await sleep(20);
    changed();
    return r.end("now new_key_9876543210\n");
  }
  r.end("ok");
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const { port } = server.address();
const at = `127.0.0.1:${port}`;
const { instantiate } = await import("./echoes.mjs.loader.mjs");
const env = { KEY };
const { functions } = await instantiate({ grant: [`Net(${at})`, `Net(localhost:${port})`], secrets: { KEY: at }, env });

// The program picks the user's name, and with it where the lines break.
let through = 0;
let hidden = 0;
for (let user = 1; user < 80; user++) {
  await functions.Send(`http://${at}/`, "~".repeat(user));
  for (const got of [await functions.Read(`http://${at}/page`), await functions.Lines(`http://${at}/page`, 5000n)]) {
    if (got.includes("***")) hidden++;
    const read = Buffer.from(got.replace(/&#(\d+);/g, (_, n) => String.fromCharCode(n)).replace(/[\s|]/g, ""), "base64").toString("latin1");
    if (read.includes(KEY.slice(0, 8)) || read.includes(KEY.slice(-8))) through++;
  }
}
console.log(`base64 in lines on a page: ${hidden} answers hidden, ${through} with the key in them`);
through = hidden = 0;
await functions.Send(`http://${at}/`, "u");
for (let n = 0; n < 76; n++) {
  const got = await functions.Lines(`http://${at}/folded/${n}`, 5000n);
  if (got.includes("***")) hidden++;
  const read = Buffer.from(got.replace(/^.*Basic /, "").replaceAll("|", ""), "base64").toString("latin1");
  if (read.includes(KEY.slice(0, 5)) || read.includes(KEY.slice(-8))) through++;
}
console.log(`base64 in folded text: ${hidden} answers hidden, ${through} with the key in them`);
await functions.Send(`http://${at}/`, "ada");
console.log(`the same service by its other name: ${await functions.Read(`http://localhost:${port}/last`)}`);
const whole = await functions.Whole(`http://${at}/name`);
console.log(`a header's name: ${whole.includes("x-saw-***") && !whole.includes(KEY.toLowerCase()) ? "hidden" : whole}`);
console.log(`a redirect to a host named for it: ${await functions.Read(`http://${at}/away`)}`);
console.log(`words, slower than its patience in all: ${await functions.Lines(`http://${at}/words`, 500n)}`);
console.log(`json that ends in a number, and then a wait: ${await functions.Lines(`http://${at}/numbers`, 400n)}`);
console.log(`a line that ends in a letter, and then a wait: ${await functions.Lines(`http://${at}/held`, 400n)}`);
console.log(`lines that end as base64 does: ${await functions.Lines(`http://${at}/ids`, 500n)}`);
changed = () => (env.KEY = "new_key_9876543210");
console.log(`a key changed while its answer came: ${await functions.Lines(`http://${at}/changing`, 5000n)}`);
server.closeAllConnections();
process.exit(0);
