// Benchmark: build a JSON text, parse it by hand into a tree, and add the tree up.
// The same parser as the Cairn version, written by hand: JSON.parse isn't the comparison.

type Json =
  | { kind: "null" }
  | { kind: "bool"; value: boolean }
  | { kind: "num"; value: number }
  | { kind: "str"; value: string }
  | { kind: "arr"; items: Json[] }
  | { kind: "obj"; fields: Map<string, Json> };

const isDigit = (c: string) => c >= "0" && c <= "9";

function parseString(s: string, at: number): [string, number] {
  let end = at;
  while (s[end] !== '"') end += 1;
  return [s.slice(at, end), end + 1];
}

function parseArray(s: string, at: number): [Json, number] {
  const items: Json[] = [];
  if (s[at] === "]") return [{ kind: "arr", items }, at + 1];
  let pos = at;
  while (true) {
    const [item, next] = parseValue(s, pos);
    items.push(item);
    pos = next + 1;
    if (s[next] === "]") return [{ kind: "arr", items }, pos];
  }
}

function parseObject(s: string, at: number): [Json, number] {
  const fields = new Map<string, Json>();
  if (s[at] === "}") return [{ kind: "obj", fields }, at + 1];
  let pos = at;
  while (true) {
    const [key, afterKey] = parseString(s, pos + 1);
    const [value, next] = parseValue(s, afterKey + 1);
    fields.set(key, value);
    pos = next + 1;
    if (s[next] === "}") return [{ kind: "obj", fields }, pos];
  }
}

function parseValue(s: string, at: number): [Json, number] {
  const c = s[at];
  if (c === "{") return parseObject(s, at + 1);
  if (c === "[") return parseArray(s, at + 1);
  if (c === '"') {
    const [text, next] = parseString(s, at + 1);
    return [{ kind: "str", value: text }, next];
  }
  if (c === "t") return [{ kind: "bool", value: true }, at + 4];
  if (c === "f") return [{ kind: "bool", value: false }, at + 5];
  if (c === "n") return [{ kind: "null" }, at + 4];
  let end = at;
  while (end < s.length && isDigit(s[end])) end += 1;
  return [{ kind: "num", value: parseInt(s.slice(at, end), 10) }, end];
}

function weigh(value: Json): number {
  switch (value.kind) {
    case "null": return 1;
    case "bool": return value.value ? 2 : 3;
    case "num": return value.value;
    case "str": return value.value.length;
    case "arr": return value.items.reduce((sum, item) => sum + weigh(item), value.items.length);
    case "obj": {
      let sum = 0;
      for (const [key, v] of value.fields) sum += key.length + weigh(v);
      return sum;
    }
  }
}

function document(count: number): string {
  let seed = 2024;
  const parts: string[] = ["["];
  for (let i = 0; i < count; i++) {
    seed = (seed * 48271) % 2147483647;
    const score = seed % 1000;
    const active = seed % 2 === 0 ? "true" : "false";
    if (i > 0) parts.push(",");
    parts.push(`{"id":${i},"name":"item-${i}","tags":["red","green","blue"],"score":${score},"active":${active},"meta":{"depth":${i % 7},"note":null}}`);
  }
  parts.push("]");
  return parts.join("");
}

export function run(count: number): bigint {
  const text = document(count);
  const [tree, end] = parseValue(text, 0);
  return BigInt(weigh(tree)) * 10n + BigInt(end % 10);
}
