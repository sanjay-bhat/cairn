// Tries the loader's search for a host's key in an answer (decision 0105) by itself: every way
// a service writes one, one way inside another, in pieces cut anywhere, after text made to
// be costly to read, and on text made to be slow. `crates/cairn/tests/secrets.rs` runs it.
//
//   node scripts/test-hiding.mjs [seed]

import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const s = readFileSync(resolve(import.meta.dirname, "../crates/cairn-compiler/src/codegen/loader.mjs"), "utf8");
const a = s.indexOf("const HTML_NAMED = {"), b = s.indexOf("// The keys a host is named for.");
const c = s.indexOf("const HIDDEN = "), d = s.indexOf("const OURS = (name) =>");
const { hideText, hideReader } = new Function("const apply = Reflect.apply;" + s.slice(a, b) + s.slice(c, d) + "return { hideText, hideReader };")();
const te = new TextEncoder(), td = new TextDecoder();
let bad = 0, n = 0;
const read = async (chunks, hide) => { let i = 0; const r = hideReader({ cancel() {}, read: async () => (i < chunks.length ? { done: false, value: chunks[i++] } : { done: true }) }, hide); const out = []; for (;;) { const { done, value } = await r.read(); if (done) break; out.push(value); } return Buffer.concat(out); };
const ok = (what, x) => { n++; if (!x) { bad++; console.log("BAD", what); } };
const keys = ["sk-live+abc/123==", 'q"u\\o<t>&e\'d key', "pässwörd-日本🗝x", "plainkey12345678", "%25%25%25%25%25%25%25%25"];
for (const k of keys) {
  const hide = new Set([k]);
  const net = JSON.stringify(k).slice(1, -1).replace(/[+<>&']/g, (c) => "\\u" + c.charCodeAt(0).toString(16).toUpperCase().padStart(4, "0"));
  const spell = { raw: k, json: JSON.stringify(k).slice(1, -1), net, twice: JSON.stringify(JSON.stringify(k)).slice(3, -3), slash: k.replaceAll("\\", "\\\\").replaceAll('"', '\\"').replaceAll("/", "\\/"), ascii: [...Array(k.length)].map((_, i) => "\\u" + k.charCodeAt(i).toString(16).padStart(4, "0")).join(""), url: encodeURIComponent(k), form: new URLSearchParams({ k }).toString().slice(2), html: k.replace(/[&<>"'+]/g, (c) => `&#${c.charCodeAt(0)};`), html2: k.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;") };
  for (let p = 0; p < 9; p++) for (let q = 0; q < 4; q++) { const t = Buffer.concat([Buffer.alloc(p, 90), te.encode(k), Buffer.alloc(q, 200)]); spell[`b64 ${p} ${q}`] = t.toString("base64"); spell[`b64url ${p} ${q}`] = t.toString("base64url"); spell[`b64json ${p} ${q}`] = t.toString("base64").replaceAll("/", "\\/").replaceAll("+", "\\u002b"); }
  const b = (t) => Buffer.from(t).toString("base64");
  Object.assign(spell, { php: k.replace(/[&<>"']/g, (c) => `&#0${c.charCodeAt(0)};`), xesc: k.replace(/[^A-Za-z0-9]/gu, (c) => [...Buffer.from(c)].map((x) => "\\x" + x.toString(16).padStart(2, "0")).join("")), hex: Buffer.from(k).toString("hex"), HEX: Buffer.from("u:" + k).toString("hex").toUpperCase(), utf16: Buffer.from(k, "utf16le").toString("latin1"),
    "goin": JSON.stringify(k.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&#34;").replace(/'/g, "&#39;")).slice(1, -1).replaceAll("&", "\\u0026"),
    "b64 9 nested": b("Basic " + b("first-run:" + k)), "b64 9 json": b(JSON.stringify({ h: "Basic " + b("me:" + k) })), "b64 9 deep": b(b(b("a" + k))), "b64 9 utf16": Buffer.from("x:" + k, "utf16le").toString("base64"), "b64 9 hex": b(Buffer.from(k).toString("hex")), });
  for (const [name, text] of Object.entries(spell)) for (const size of [1, 7, 1e9]) {
    const whole = name === "utf16" ? Buffer.concat([te.encode('before\n{"x":"'), Buffer.from(text, "latin1"), te.encode('"} after '), Buffer.from(text, "latin1")]) : te.encode(`before\n{"x":"${text}"} after ${text}`);
    const chunks = []; for (let i = 0; i < whole.length; i += size) chunks.push(whole.slice(i, i + size));
    const got = td.decode(await read(chunks, hide));
    ok(`${k} ${name} /${size}: ${got}`, (got.match(/\*\*\*/g) ?? []).length === 2 && got.startsWith('before\n{"x":"') && got.length < whole.length + 8 && (name.startsWith("b64") || name === "HEX" || name === "utf16" || got === 'before\n{"x":"***"} after ***'));
    if (name.startsWith("b64")) { // nothing of the key left: what is beside *** is only what came before or after it
      const left = got.split("***")[0].slice(13); const p = +name.split(" ")[1];
      ok(`left ${name}: ${left}`, left.length <= (/ \d+ \d+$/.test(name) || /deep|hex/.test(name) ? Math.floor(p * 8 / 6) : /nested/.test(name) ? 27 : 24));
    }
  }
}
// Text without the key is untouched, whatever its bytes.
const noise = new Uint8Array(3e5).map((_, i) => (i * 7919 + (i >> 7)) & 255);
ok("noise", Buffer.compare(await read([noise.slice(0, 1e5), noise.slice(1e5)], new Set(keys)), Buffer.from(noise)) === 0);
ok("header", hideText("Bearer " + keys[0] + "!", new Set([keys[0]])) === "Bearer ***!");
ok("header latin1", hideText(Buffer.from(keys[2]).toString("latin1"), new Set([keys[2]])) === "***");
// Wrapped as mail is, whatever the piece's size.
for (const width of [64, 76]) for (const eol of ["\n", "\r\n"]) for (const size of [1, 50, 1e9]) for (let p = 0; p < 90; p += 7) {
  const text = Buffer.from("x".repeat(p) + keys[0] + "y".repeat(60)).toString("base64").replace(new RegExp(`.{${width}}`, "g"), (l) => l + eol);
  const whole = te.encode(`a\n${text}\nz\n`); const chunks = []; for (let i = 0; i < whole.length; i += size) chunks.push(whole.slice(i, i + size));
  const got = td.decode(await read(chunks, new Set([keys[0]])));
  ok(`wrapped ${width} ${p} /${size}: ${got}`, got.includes("***") && !Buffer.from(got.replace(/\*\*\*[\s\S]*/, "").replace(/\s/g, "").slice(1), "base64").toString("latin1").includes("sk-l") && !Buffer.from(got.replace(/[\s\S]*\*\*\*/, ""), "base64").toString("latin1").includes("23=="));
}
// One key that starts another, and one that changed.
ok("prefix", hideText("a key-one-and-more b key-one-and", new Set(["key-one-and", "key-one-and-more"])) === "a *** b ***");
// Whatever the pieces, the answer is the one a whole reading gives: every way inside every
// other, cut in two at every place, and texts of all of them cut at random.
const b64 = (t) => Buffer.from(t).toString("base64");
const WAYS = {
  id: (t) => t,
  b64,
  url: encodeURIComponent,
  json: (t) => JSON.stringify(t).slice(1, -1),
  page: (t) => t.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`),
  hex: (t) => Buffer.from(t).toString("hex"),
  ascii: (t) => [...Array(t.length)].map((_, i) => "\\u" + t.charCodeAt(i).toString(16).padStart(4, "0")).join(""),
  mail: (t) => b64(t).replace(/.{76}/g, "$&\r\n"),
  utf16: (t) => Buffer.from(t, "utf16le").toString("latin1"),
};
const bytesOf = (t, wide) => new Uint8Array(Buffer.from(t, wide ? "latin1" : "utf8"));
const asText = (u) => Buffer.from(u).toString("latin1");
const cutting = ["sk_demo_0123456789abcdefXYZ", 'ab/+cd ef\\g"h&<i>\'j%25k', "caf\u00e9-%41Z=-0123456789"];
for (const k of cutting) for (const [x, outer] of Object.entries(WAYS)) for (const [y, inner] of Object.entries(WAYS)) for (const pre of ["", "u:", "name:"]) {
  const wide = x === "utf16" || y === "utf16";
  const whole = bytesOf(`${outer(inner(pre + k))};tail`, wide);
  const want = asText(await read([whole], new Set([k])));
  ok(`${y} in ${x}, whole: ${want.slice(0, 200)}`, want.includes("***"));
  const step = Math.max(1, Math.floor(whole.length / 40));
  for (let cut = 1; cut < whole.length; cut += step) {
    const got = asText(await read([whole.slice(0, cut), whole.slice(cut)], new Set([k])));
    ok(`${y} in ${x} cut at ${cut}: ${got.slice(0, 200)}`, got === want);
  }
}
// A piece too costly to read hides itself and all that follows, a key it ends in the middle of
// too (the second review of these fixes).
const deep = "%2525252541 ";
const pad = `${b64(`${"3".repeat(3000)} ${deep}`)} ${deep}`;
for (let cut = 0; cut <= cutting[0].length; cut++) {
  const got = asText(await read([te.encode(`${pad.repeat(8)}\nBearer ${cutting[0].slice(0, cut)}`), te.encode(`${cutting[0].slice(cut)}\nend\n`)], new Set([cutting[0]])));
  ok(`after a costly piece, cut at ${cut}: ${got.slice(-80)}`, got === "***");
}
ok("a costly header", hideText(pad.repeat(8) + cutting[0], new Set([cutting[0]])) === "***");
// A key of several lines, as a service account's is.
const lines = `{\n  "type": "service_account",\n  "id": "0123456789abcdef",\n  "email": "demo@example.test"\n}`;
for (const way of ["id", "json", "b64", "mail"]) {
  const whole = te.encode(`you sent: ${WAYS[way](lines)} end\n`);
  const want = asText(await read([whole], new Set([lines])));
  ok(`lines ${way}: ${want}`, want.includes("***") && !want.includes("demo@"));
  for (let cut = 1; cut < whole.length; cut++) ok(`lines ${way} cut at ${cut}`, asText(await read([whole.slice(0, cut), whole.slice(cut)], new Set([lines]))) === want);
}
// At random, from a seed.
let seed = Number(process.argv[2] ?? 1) >>> 0;
const random = (n) => ((seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0), Math.floor((seed / 2 ** 32) * n));
const names = Object.keys(WAYS).filter((w) => w !== "utf16");
const filler = [" ", "\n", "aaaa", "sk_demo_", "%2", "\\u00", "&#", "=", "0123456789", "QUJD", "\r\n", '{"a":1}', "\\", "3".repeat(40), "XYZ"];
for (let round = 0; round < 1500; round++) {
  const k = cutting[random(3)];
  let text = "";
  for (let i = 0; i < 12; i++) text += random(3) === 0 ? WAYS[names[random(8)]](WAYS[names[random(8)]](filler[random(filler.length)] + k)) + filler[random(filler.length)] : filler[random(filler.length)].repeat(1 + random(5));
  const whole = te.encode(text);
  const chunks = [];
  for (let at = 0; at < whole.length; ) {
    const size = 1 + random(random(2) ? 30 : 3000);
    chunks.push(whole.slice(at, at + size));
    at += size;
  }
  const want = hideText(asText(whole), new Set([k]));
  const got = asText(await read(chunks, new Set([k])));
  ok(`random ${round}: ${JSON.stringify(text).slice(0, 300)}\n  whole ${JSON.stringify(want).slice(0, 600)}\n  parts ${JSON.stringify(got).slice(0, 600)}`, got === want);
}
// Lines come out as they come in, and a long key in small pieces isn't slow.
{
  let given = 0;
  const line = "data: {\"text\":\"hello there\"}\n\n";
  const r = hideReader({ cancel() {}, read: async () => (given++ < 5 ? { done: false, value: te.encode(line) } : { done: true }) }, new Set([cutting[0]]));
  for (let i = 1; i <= 5; i++) ok(`line ${i} waits for nothing`, td.decode((await r.read()).value) === line && given === i);
  const long = "k3Y+".repeat(600);
  const small = Array.from({ length: 6000 }, () => te.encode("a word or two, not a line, held."));
  const began = performance.now();
  await read(small, new Set([long]));
  ok(`small pieces, ${(performance.now() - began).toFixed(0)} ms`, performance.now() - began < 1500);
}
// Made to be slow.
const slow = { V: "V".repeat(5e5), three: "3".repeat(5e5), back: "\\".repeat(5e5), amp: "&#0".repeat(2e5), pct: "%25".repeat(2e5), lines: ("V".repeat(76) + "\n").repeat(7e3), u: "\\u005c".repeat(1e5), b64: Buffer.from(Buffer.from("V".repeat(2e5)).toString("base64")).toString("base64") };
for (const [n2, text] of Object.entries(slow)) for (const k of [keys[0], "\\".repeat(12), "k".repeat(4000)]) { const t = performance.now(); hideText(text, new Set([k])); const ms = performance.now() - t; ok(`slow ${n2} ${ms.toFixed(0)} ms`, ms < 3000); }
let t;
const json = te.encode(JSON.stringify(Array.from({ length: 2e5 }, (_, i) => ({ id: i, name: `item \\ ${i} sk-live`, url: "https:\/\/example.com/%20a?x=1&y=2" }))));
const parts = []; for (let i = 0; i < json.length; i += 65536) parts.push(json.slice(i, i + 65536));
t = performance.now(); await read(parts, new Set([keys[0]])); t = performance.now() - t; ok(`17 MB in ${t.toFixed(0)} ms`, t < 6000);
console.log(bad ? `hiding: ${bad} of ${n} FAILED` : `hiding: ${n} checks passed`);
process.exit(bad ? 1 : 0);
