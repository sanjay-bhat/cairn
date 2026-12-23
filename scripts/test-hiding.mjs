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
const lift = (s) => new Function("const apply = Reflect.apply;" + s + "return { hideText, hideReader };")();
const source = s.slice(a, b) + s.slice(c, d);
const { hideText, hideReader } = lift(source);
const te = new TextEncoder(), td = new TextDecoder();
const utf8 = (t) => Buffer.from(t).toString("latin1");
const asText = (u) => Buffer.from(u).toString("latin1");
let bad = 0, n = 0;
const read = async (chunks, hide, options = {}, by = hideReader) => { let i = 0; const r = by({ cancel() {}, read: async () => (i < chunks.length ? { done: false, value: chunks[i++] } : { done: true }) }, hide, options); const out = []; for (;;) { const { done, value } = await r.read(); if (done) break; out.push(value); } return Buffer.concat(out); };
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
// UTF-8 read as Latin-1 and written again, and an accent apart from its letter.
for (const form of [Buffer.from("Z\u00fcrich-geheim-0123").toString("latin1"), "Z\u00fcrich-geheim-0123".normalize("NFD")]) ok(`accents ${form}`, hideText(utf8(`me:${form}`), new Set(["Z\u00fcrich-geheim-0123"])) === "me:***");
// What a made-up text costs says nothing of how long the key is.
{
  const first = (k) => { for (let n = 4; n < 90; n++) if (hideText(`${"V".repeat(n)} `.repeat(3000), new Set([k])) === "***") return n; return 0; };
  const all = [8, 16, 33, 64].map((n) => first("k".repeat(n)));
  ok(`the same for every length: ${all}`, new Set(all).size === 1);
}
// A key changed while its answer comes is looked for from then on.
{
  const hide = new Set(["old_key_0123456789"]);
  let i = 0;
  const r = hideReader({ cancel() {}, read: async () => (i++ < 2 ? { done: false, value: te.encode("saw new_key_9876543210!\n") } : { done: true }) }, hide, { heard: () => i === 2 && hide.add("new_key_9876543210") });
  await r.read();
  ok("a changed key", asText((await r.read()).value) === "saw ***!\n");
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
  octal: (t) => [...Buffer.from(t)].map((c) => "\\" + c.toString(8).padStart(3, "0")).join(""),
  marked: (t) => t.replace(/[!-/:-@[-`{-~]/g, "\\$&"),
};
const bytesOf = (t, wide) => new Uint8Array(Buffer.from(t, wide ? "latin1" : "utf8"));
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
// Base64 in lines, on a page or in a text that escapes its `+`, `/` and `=`, a line at a time:
// a line that ended so was let go with the first part of the key in it (the review of
// 23 December 2026). What comes out is what a whole reading gives.
{
  const k = "sk_demo_51HxT0kQw8ZbN3vRy7LmPcD2e";
  const each = (f) => (t) => t.replace(/[+/=]/g, f);
  const hexOf = (c) => c.charCodeAt(0).toString(16);
  const written = {
    dec: each((c) => `&#${c.charCodeAt(0)};`), hex: each((c) => `&#x${hexOf(c)};`), named: each((c) => ({ "+": "&plus;", "/": "&sol;", "=": "&equals;" })[c]), twice: each((c) => `&amp;#${c.charCodeAt(0)};`),
    url: each(encodeURIComponent), u: each((c) => `\\u00${hexOf(c)}`), braced: each((c) => `\\u{${hexOf(c)}}`), x: each((c) => `\\x${hexOf(c)}`), slash: (t) => t.replaceAll("/", "\\/"), octal: each((c) => `\\0${c.charCodeAt(0).toString(8)}`), mail: each((c) => `=${hexOf(c).toUpperCase()}`),
  };
  for (const [way, write] of Object.entries(written)) for (const width of [60, 64, 76]) for (const fill of ["~", "?", "\u00ff"]) for (let user = 1; user < 70; user++) for (const wide of user % 9 ? [false] : [false, true]) {
    const lines = Buffer.from(`${fill.repeat(user)}:${k}`).toString("base64").replace(new RegExp(`.{${width}}`, "g"), "$&\r\n").split(/(?<=\n)/).map((l) => Buffer.from(write(l), wide ? "utf16le" : "latin1"));
    const want = asText(await read([Buffer.concat(lines)], new Set([k])));
    const got = asText(await read(lines, new Set([k])));
    ok(`${way} ${width} ${user} ${wide}: ${got}`, got === want && want.includes("***"));
  }
  // Text folded at a width, so that the first line ends in however little of the base64; with
  // a blank line after each, and with line breaks of three kinds (the review after that one).
  for (const [way, write] of Object.entries(written)) for (const eol of ["\n", "\r\n", "\r\r\n", "\n\n"]) for (let before = 0; before < 76; before += 1 + (before % 3)) {
    const text = `${"a word ".repeat(12).slice(0, before)} authorization: Basic ${Buffer.from(`u${"~".repeat(before % 5)}:${k}`).toString("base64")} and more of it`;
    const lines = text.match(/.{1,76}/g).map((l) => te.encode(write(l) + eol));
    const want = asText(await read([Buffer.concat(lines)], new Set([k])));
    const got = asText(await read(lines, new Set([k])));
    ok(`folded ${way} ${JSON.stringify(eol)} ${before}: ${got}`, got === want && want.includes("***"));
  }
  // Folded twice, at two widths, which leaves lines of a few characters; and cut at every so
  // many characters whatever line breaks are in it, the program's own among them.
  const oneByOne = async (what, lines) => {
    const want = asText(await read([Buffer.concat(lines)], new Set([k])));
    const got = asText(await read(lines, new Set([k])));
    ok(`${what}: ${got}`, got === want && want.includes("***"));
  };
  const ended = (text) => text.match(/[^\n]*\n|[^\n]+$/g).map((l) => te.encode(l));
  for (const [first, second] of [[76, 72], [76, 64], [76, 70], [64, 60]]) for (let user = 1; user < 60; user++) {
    const once = Buffer.from(`${"u".repeat(user)}:${k}`).toString("base64").match(new RegExp(`.{1,${first}}`, "g"));
    await oneByOne(`folded at ${first} and ${second}, ${user}`, ended(once.flatMap((l) => l.match(new RegExp(`.{1,${second}}`, "g"))).join("\n")));
  }
  for (const label of ["", "auth=", "authorization: Basic "]) for (const eol of [".\n", "\n", " \n"]) for (let n = 0; n < 76; n++) {
    await oneByOne(`cut at 76, ${label} ${n}`, ended(`${"n".repeat(n)}${eol}${label}${Buffer.from(`u:${k}`).toString("base64")}`.match(/[\s\S]{1,76}/g).join("\n")));
  }
  // A key whose base64 has `+` and `/` in it, those in every escape inside every other, folded
  // at every width a character may then end a line at.
  {
    const awkward = "pass~word?51HxT0~Qw8Zb>>??~~zz";
    const ways = { ...written, marked: WAYS.marked, zeros: each((c) => `&#00000000000${c.charCodeAt(0)};`), all: (t) => t.replace(/[^A-Za-z0-9\r\n]/g, (c) => `&#${c.charCodeAt(0)};`), some: (t) => t.replace(/[&<>;\\]/g, (c) => `\\u00${hexOf(c)}`), amp: (t) => t.replaceAll("&", "&amp;"), pct: (t) => t.replace(/[&#%\\+/=]/g, (c) => `%${hexOf(c).toUpperCase()}`), braces: (t) => t.replace(/[&#\\]/g, (c) => `\\u{${hexOf(c)}}`) };
    const hide = new Set([awkward]);
    const chain = async (names, user, width) => {
      const lines = Buffer.from(`${"u".repeat(user)}:${awkward}`).toString("base64").match(new RegExp(`.{1,${width}}`, "g")).map((l) => te.encode(`${names.reduce((t, w) => ways[w](t), l)}\n`));
      const want = asText(await read([Buffer.concat(lines)], hide));
      const got = asText(await read(lines, hide));
      ok(`${names.join(" in ")} at ${width}, ${user}: ${got}`, got === want);
    };
    const all = Object.keys(ways);
    for (const x of all) for (const y of all) for (let user = 0; user < 3; user++) for (const width of [16, 20, 24, 28]) await chain([x, y], user, width);
    for (let i = 0; i < 3000; i++) await chain([0, 0, 0].map((_, n) => all[Math.floor(i / all.length ** n) % all.length]), i % 3, [16, 20, 24, 28][i % 4]);
  }
  for (const eaten of ["\r", "\0"]) await oneByOne(`${JSON.stringify(eaten)} many times over`, Buffer.from(`user:${k}`).toString("base64").match(/.{1,20}/g).map((l) => te.encode(`${l}${eaten.repeat(600)}\n`)));
  // A service that lets its caller say an answer is events, and one that writes UTF-32.
  {
    const double = Buffer.from(`user:${k}`).toString("base64").match(/.{1,20}/g).map((l) => te.encode(`${l}\n\n`));
    ok("not an event", asText(await read(double, new Set([k]), { events: true })) === asText(await read([Buffer.concat(double)], new Set([k]))));
    const wide = Buffer.from(`user:${k}`).toString("base64").match(/.{1,20}/g).map((l) => new Uint8Array(new Uint32Array([...`${l}\n`].map((c) => c.charCodeAt(0))).buffer));
    await oneByOne("UTF-32", wide);
  }
  // Ordinary answers with a file in them, which cost the most to read, come as they are, and
  // do with a third less work allowed than there is.
  {
    let x = 7;
    const file = Buffer.from(Uint8Array.from({ length: 150_000 }, () => ((x = Math.imul(x, 1103515245) + 12345) >>> 16) & 255)).toString("base64");
    const lined = file.replace(/.{76}/g, "$&\r\n");
    const json = JSON.stringify({ url: "https://e.example/?x=12&y=a%20b", pdf: file });
    const mail = `Subject: =?utf-8?Q?Caf=C3=A9?=\r\n\r\nHello =3D there, a long line=\r\n goes on. https://e.example/?a=3D1%20\r\n--b\r\n${lined}\r\n--b--\r\n`;
    const less = lift(source.replace("text.length * 192", "text.length * 128")).hideReader;
    ok("the work allowed is as the test reads it", source.includes("text.length * 192"));
    for (const [what, text] of Object.entries({ json, "json in json": JSON.stringify({ body: json }), mail, "mail in json": JSON.stringify({ raw: Buffer.from(mail).toString("base64"), n: "a%20b=12" }), "mail as text in json": JSON.stringify({ raw: mail }) })) {
      const bytes = te.encode(text);
      const parts = Array.from({ length: Math.ceil(bytes.length / 65536) }, (_, i) => bytes.slice(i * 65536, (i + 1) * 65536));
      for (const options of [{}, { whole: true }]) ok(`an ordinary answer, ${what}, ${JSON.stringify(options)}`, Buffer.compare(await read(parts, new Set([k]), options, less), bytes) === 0);
    }
  }
  // Mail's own way inside each other way.
  const mailed = `to you: Bearer ${k.slice(0, 7)}=\r\n${k.slice(7)} end`;
  for (const way of ["json", "b64", "url", "hex", "ascii", "octal"]) ok(`mail in ${way}`, asText(await read([te.encode(WAYS[way](mailed))], new Set([k]))).includes("***"));
  // Mail's own way, its lines broken anywhere, in the key too.
  for (let from = 0; from < 40; from++) {
    const lines = [...`${"z".repeat(from)} ${k}= end`].map((c) => (/[_=]/.test(c) ? `=${hexOf(c).toUpperCase()}` : c)).join("").match(/(?:=..|.){1,20}/g).map((l) => te.encode(`${l}=\r\n`));
    const got = asText(await read(lines, new Set([k])));
    ok(`mail ${from}: ${got}`, got.includes("***") && !/demo|51Hx|0kQw|ZbN3|cD2e/.test(got.replace(/=\r\n/g, "")));
  }
  ok("a form's `=`", hideText("key=12%2F34567890", new Set(["12/34567890"])) === "key=***");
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
  for (let i = 0; i < 12; i++) text += random(3) === 0 ? WAYS[names[random(names.length)]](WAYS[names[random(names.length)]](filler[random(filler.length)] + k)) + filler[random(filler.length)] : filler[random(filler.length)].repeat(1 + random(5));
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
  // So do lines of JSON, prose with its full stop, and events whatever they end in.
  for (const [sent, events] of [['{"id":0,"ts":1766510000123450}\n', false], ["12.5%\n", false], ["    return x;\n", false], ["The first of its sentences.\n", false], ["data: 550e8400-e29b-41d4-a716-446655440000\n\n", true]]) {
    let i = 0;
    const r = hideReader({ cancel() {}, read: async () => (i++ < 3 ? { done: false, value: te.encode(sent) } : { done: true }) }, new Set([cutting[0]]), { events });
    for (let k = 1; k <= 3; k++) ok(`${sent} waits for nothing`, td.decode((await r.read()).value) === sent && i === k);
  }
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
