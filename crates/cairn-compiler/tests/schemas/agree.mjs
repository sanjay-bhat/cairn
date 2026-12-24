// Whether a type's schema and `Json.Read` say the same of a value (decision 0114). Run by
// `src/schema/tests.rs` beside a program that has, for each type of `asked.crn`, its schema
// and a function that reads a text as it and writes back what it read.
//
// Values are made from the schema alone, by a generator that starts from a fixed seed, and
// checked by a small JSON Schema checker that knows the keywords schemas here use and throws
// at any other.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { instantiate } from "./p.mjs";
const { exports } = await instantiate();
const [dir, names] = process.argv.slice(2);

const PER_TYPE = 300;
const problems = [];
const problem = (text) => problems.length < 20 && problems.push(text);

let seed = 0x2f6e2b1;
const random = () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
const below = (n) => Math.floor(random() * n);
const pick = (xs) => xs[below(xs.length)];

// ---------------------------------------------------------------- what every provider takes

const isObject = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const KEYWORDS = {
  object: ["type", "description", "properties", "required", "additionalProperties"],
  array: ["type", "description", "items"],
  string: ["type", "description", "enum"],
  integer: ["type", "description"],
  number: ["type", "description"],
  boolean: ["type", "description"],
  null: ["type"],
};
/** Throws unless `s` keeps to the shapes all providers take. Gives how deep it goes. */
function wellFormed(s, root = true) {
  const only = (keys) => {
    for (const k of Object.keys(s)) if (!keys.includes(k)) throw new Error(`the keyword ${k} in ${JSON.stringify(s)}`);
  };
  if ("description" in s && (typeof s.description !== "string" || s.description.trim() !== s.description || s.description === "")) throw new Error("a description that isn't trimmed");
  if ("anyOf" in s) {
    if (root) throw new Error("a choice at the root");
    only(["description", "anyOf"]);
    return Math.max(...s.anyOf.map((x) => wellFormed(x, false)));
  }
  if (root && s.type !== "object") throw new Error("a root that isn't an object");
  only(KEYWORDS[s.type] ?? []);
  if (s.type === "array") return 1 + wellFormed(s.items, false);
  if (s.type !== "object") return 0;
  if (s.additionalProperties !== false) throw new Error("an open object");
  if (JSON.stringify(Object.keys(s.properties)) !== JSON.stringify(s.required)) throw new Error("a property that isn't required");
  return 1 + Math.max(0, ...Object.values(s.properties).map((x) => wellFormed(x, false)));
}
const choices = (s) => (isObject(s) || Array.isArray(s) ? Object.entries(s).reduce((n, [k, v]) => n + choices(v) + (k === "anyOf" && Array.isArray(v) ? 1 : 0), 0) : 0);

/** Whether `v` satisfies `s`. With `written`, as Cairn writes: a `None` is left out. */
function fits(s, v, written = false) {
  if (s.anyOf) return s.anyOf.some((x) => fits(x, v, written));
  if (s.enum) return s.enum.includes(v);
  switch (s.type) {
    case "null":
      return v === null;
    case "string":
      return typeof v === "string";
    case "boolean":
      return typeof v === "boolean";
    case "number":
      return typeof v === "number";
    case "integer":
      return Number.isInteger(v);
    case "array":
      return Array.isArray(v) && v.every((x) => fits(s.items, x, written));
  }
  if (!isObject(v)) return false;
  if (!Object.keys(v).every((k) => Object.hasOwn(s.properties, k))) return false;
  return s.required.every((k) => (Object.hasOwn(v, k) ? fits(s.properties[k], v[k], written) : written && fits(s.properties[k], null)));
}

// ------------------------------------------------------------------------- values from it

const STRINGS = ["", "a", "Positive", "null", "0", "two words", 'a "quote" and a \\', "line\nline\ttab", "\u0000\u001f", "Последняя 🐸", "\u2028", "x".repeat(300)];
// The ends of what an `int` holds: the schema can't say them (see the last part).
const WHOLE = [0, 1, -1, 5, 1000, 2147483647, -2147483648];
const PARTS = [0, 0.5, -0.25, 3, 1e6, -1234.75];
function make(s) {
  if (s.anyOf) return make(pick(s.anyOf));
  if (s.enum) return pick(s.enum);
  if (s.type === "null") return null;
  if (s.type === "string") return pick(STRINGS);
  if (s.type === "boolean") return random() < 0.5;
  if (s.type === "number") return pick(PARTS);
  if (s.type === "integer") return s.description?.includes("from 0 to 255.") ? pick([0, 1, 128, 255]) : pick(WHOLE);
  if (s.type === "array") return Array.from({ length: below(4) }, () => make(s.items));
  const entries = Object.entries(s.properties).map(([k, x]) => [k, make(x)]);
  // JSON has no order of properties, and neither has the reader.
  if (random() < 0.3) entries.sort(() => random() - 0.5);
  return Object.fromEntries(entries);
}

/** A copy of `v` with one part of it changed: what a model that isn't held to it might say. */
function spoiled(v) {
  const copy = structuredClone(v);
  const places = [];
  const walk = (x, set) => {
    places.push([x, set]);
    if (Array.isArray(x)) x.forEach((y, i) => walk(y, (z) => (x[i] = z)));
    else if (isObject(x)) for (const k of Object.keys(x)) walk(x[k], (z) => (x[k] = z));
  };
  const holder = { all: copy };
  walk(copy, (z) => (holder.all = z));
  const [at, set] = pick(places);
  const keys = isObject(at) ? Object.keys(at) : [];
  if (keys.length > 0 && random() < 0.6) {
    const k = pick(keys);
    const how = below(4);
    if (how === 0) delete at[k];
    else if (how === 1) at.extra = 1;
    else if (how === 2) at[k.toUpperCase()] = at[k];
    else {
      at[`${k}_`] = at[k];
      delete at[k];
    }
  } else if (typeof at === "string" && random() < 0.5) set(pick([at.toLowerCase(), `${at} `, at.slice(1)]));
  else set(pick([null, "text", 1.5, 7, true, [], {}, [null], { kind: "Nope" }, { kind: "Empty" }, "7"]));
  return holder.all;
}

// A `None` is written as a property left out; both readings are one value.
const settled = (v) => (Array.isArray(v) ? v.map(settled) : isObject(v) ? Object.fromEntries(Object.entries(v).filter(([, x]) => x !== null).map(([k, x]) => [k, settled(x)]).sort(([a], [b]) => (a < b ? -1 : 1))) : v);
const one = (v) => JSON.stringify(settled(v));

const seen = { types: 0, good: 0, left: 0, bad: 0, harmless: 0, looser: 0 };
names.split(",").forEach((name, i) => {
  const text = exports[`Schema${i}`]();
  if (`${text}\n` !== readFileSync(join(dir, `${name}.json`), "utf8")) problem(`${name}: the program was given another schema: ${text}`);
  const schema = JSON.parse(text);
  if (JSON.stringify(schema) !== text) problem(`${name}: the schema isn't compact`);
  const levels = wellFormed(schema);
  if (levels > 10) problem(`${name}: ${levels} levels`);
  if (choices(schema) > 16) problem(`${name}: ${choices(schema)} choices`);
  seen.types++;
  const read = exports[`Read${i}`];
  const wrapped = exports[`Wrapped${i}`]();
  for (let n = 0; n < PER_TYPE; n++) {
    const value = make(schema);
    if (!fits(schema, value)) throw new Error("the test's own generator and checker differ");
    const got = read(JSON.stringify(value));
    if (!got.startsWith("OK ")) {
      problem(`${name}: refused ${JSON.stringify(value)}: ${got}`);
      continue;
    }
    seen.good++;
    const back = JSON.parse(got.slice(3));
    const written = wrapped ? { value: back } : back;
    if (!fits(schema, written, true)) problem(`${name}: wrote what breaks the schema: ${got}`);
    if (!fits(schema, written)) seen.left++;
    if (one(written) !== one(value)) problem(`${name}: read ${JSON.stringify(value)} and wrote ${got}`);

    const wrong = spoiled(value);
    const said = read(JSON.stringify(wrong));
    const taken = said.startsWith("OK ");
    if (fits(schema, wrong)) {
      seen.harmless++;
      if (!taken) problem(`${name}: refused ${JSON.stringify(wrong)}: ${said}`);
    } else if (fits(schema, wrong, true)) {
      // The one place the reader is looser: a `T?` left out is `None`, as `null` is.
      seen.looser++;
      if (!taken) problem(`${name}: refused one with a \`T?\` left out: ${JSON.stringify(wrong)}: ${said}`);
    } else {
      seen.bad++;
      if (taken) problem(`${name}: took ${JSON.stringify(wrong)}`);
    }
  }
});

// Where the reader is stricter: the schema has no words for how large a number may be, or
// for a property given twice.
const at = (name) => exports[`Read${names.split(",").indexOf(name)}`];
const strict = [
  ["int", '{"value":2147483648}'],
  ["int", '{"value":-2147483649}'],
  ["byte", '{"value":256}'],
  ["byte", '{"value":-1}'],
  ["long", '{"value":9223372036854775808}'],
  ["long", '{"value":1e19}'],
  ["double", '{"value":1e400}'],
  ["plain", '{"text":"a","text":"b"}'],
];
for (const [name, text] of strict) if (at(name)(text).startsWith("OK")) problem(`${name}: took ${text}`);
// A `long` is a number in the schema, and every digit of it is kept.
for (const n of ["9007199254740993", "9223372036854775807", "-9223372036854775808"]) if (at("long")(`{"value":${n}}`) !== `OK ${n}`) problem(`a long lost digits: ${n}`);
// A whole number may be written with a fraction of nothing, to both.
if (at("int")('{"value":1.0}') !== "OK 1") problem("an int written 1.0");

console.log(JSON.stringify(seen));
for (const k of Object.keys(seen)) if (seen[k] === 0) problem(`nothing tried ${k}`);
for (const p of problems) console.log(p);
if (problems.length > 0) process.exit(1);
console.log("the schema and the reader agree");
