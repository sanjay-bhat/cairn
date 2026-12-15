// `Json.Read`'s quick reader and its long way give one answer (decision 0079). See
// `json-quick.crn` for how a text is sent each way.
import { instantiate } from "./p.mjs";
const { exports } = await instantiate();

const READERS = [
  ["Ask", exports.AskAlone, exports.AskInside],
  ["Mixed", exports.MixedAlone, exports.MixedInside],
  ["Rare", exports.RareAlone, exports.RareInside],
];
const inside = (text) => `{"z":1,"value":${text}}`;

// Texts that are the value wanted, as a careful caller and a careless one write them.
const turn = (role, text) => `{"role":${JSON.stringify(role)},"text":${JSON.stringify(text)}}`;
const GOOD = {
  Ask: [
    `{"user":"u","question":"q","history":[]}`,
    `{"user":"user-1","question":" Where is my order? ","history":[${turn("user", "  hi  ")},${turn("assistant", "It has shipped.")}]}`,
    `{"user":"caf\\u00e9 \\ud83d\\ude00","question":"tab\\there \\"quoted\\" back\\\\slash \\/","history":[${turn("user", "12 Café Street, flat 3 \u{1F600}")}]}`,
    `  {  "user" : "u" ,\n\t"question":"q" , "history" : [ ${turn("a", "b")} , ${turn("c", "")} ]  }\r\n`,
    `{"user":"","question":"","history":[${Array.from({ length: 40 }, (_, i) => turn("user", `turn ${i}`)).join(",")}]}`,
  ],
  Mixed: [
    `{"count":3,"big":9000000000000000001,"ratio":2.5,"on":true,"note":"n","cites":[1,2,3],"tint":"Green","tags":["a",null,"b"],"last":${turn("user", "x")},"qty":4,"odd name":7}`,
    `{"count":-2147483648,"big":-9223372036854775808,"ratio":-1e-3,"on":false,"cites":[],"tint":"Red","tags":[],"odd name":0}`,
    `{"count":0,"big":12,"ratio":1E+2,"on":true,"note":null,"cites":[0],"tint":"Blue","tags":[null],"last":null,"qty":null,"odd name":-1}`,
    `{"count":2147483647,"big":9007199254740993,"ratio":0,"on":false,"cites":[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17],"tint":"Red","tags":["x"],"qty":0,"odd name":1}`,
    `{"count":1,"big":0,"ratio":3,"on":true,"cites":[ 1 , 2 ],"tint":"Green","tags":[ ],"odd name":2}`,
  ],
  Rare: [
    `{"counts":{"a":1,"b":2},"pair":[1,"x"],"seen":[3,1,2],"form":{"kind":"Rect","width":1.5,"height":2},"done":{"ok":true,"value":3},"quoted":{"say \\"hi\\"":1,"plain":2}}`,
    `{"counts":{},"pair":[0,""],"seen":[],"form":{"kind":"Dot"},"done":{"ok":false,"error":"no"},"quoted":{"say \\"hi\\"":0,"plain":0}}`,
  ],
};

// A place in a text where the reader's answer was not the long way's.
const differ = [];
const same = (name, alone, within, text, strict) => {
  const a = alone(text, strict);
  const b = within(inside(text), strict);
  // A wrong text is wrong both ways; what is said of it comes from the long way either
  // way, and names a different place when the text is inside another.
  const ok = a.startsWith("OK ") ? a === b : b.startsWith("ERR ");
  if (!ok) differ.push(`${name} ${strict ? "strict" : "loose"}: ${JSON.stringify(text)}\n  alone:  ${a}\n  inside: ${b}`);
  return a.startsWith("OK ");
};

// 1. The good texts are read, and read the same both ways.
let good = 0;
for (const [name, alone, within] of READERS) for (const text of GOOD[name]) for (const strict of [true, false]) good += same(name, alone, within, text, strict) ? 1 : 0;
console.log(`good texts read both ways: ${good}`);

// 2. The quick way is the way they went. Only the long way asks a string what it starts
//    with (`true`, `false`, `null`), so a reading that never asks went the quick way; if
//    the long way stops asking, the second count here says so.
const asked = (f) => {
  const real = String.prototype.startsWith;
  let n = 0;
  String.prototype.startsWith = function (...args) {
    n++;
    return Reflect.apply(real, this, args);
  };
  try {
    f();
  } finally {
    String.prototype.startsWith = real;
  }
  return n;
};
console.log(`quick for a text in order: ${asked(() => exports.MixedAlone(GOOD.Mixed[0], true)) === 0 && asked(() => exports.AskAlone(GOOD.Ask[1], true)) === 0}`);
console.log(`long for the same text inside another: ${asked(() => exports.MixedInside(inside(GOOD.Mixed[0]), true)) > 0}`);
console.log(`long for a property out of order: ${asked(() => exports.MixedAlone(`{"on":true,"count":3,"big":1,"ratio":2,"cites":[],"tint":"Red","tags":[],"odd name":1}`, true)) > 0}`);

// 3. Every small change to a good text: a character gone, another in its place, one more,
//    two swapped, the text cut short. Most are no longer the value, some still are.
const MARKS = ['"', "\\", ",", ":", "{", "}", "[", "]", "0", "9", "-", ".", "e", "n", "t", " ", "\n", "\u0001", "é"];
let changed = 0;
let still = 0;
for (const [name, alone, within] of READERS) {
  for (const text of GOOD[name].slice(0, 4)) {
    if (text.length > 400) continue;
    const tries = [];
    for (let i = 0; i < text.length; i++) {
      tries.push(text.slice(0, i) + text.slice(i + 1), text.slice(0, i));
      if (i + 1 < text.length) tries.push(text.slice(0, i) + text[i + 1] + text[i] + text.slice(i + 2));
      for (const mark of MARKS) tries.push(text.slice(0, i) + mark + text.slice(i + 1), text.slice(0, i) + mark + text.slice(i));
    }
    for (const t of tries) {
      changed++;
      if (same(name, alone, within, t, true)) still++;
    }
  }
}
console.log(`changed texts: ${changed}, still the value: ${still}`);

// 4. What a careless caller sends, read forgivingly: names in another case, properties in
//    another order, one the type doesn't have, a `None` left out or written `null`.
const LOOSE = {
  Ask: [
    `{"User":"u","QUESTION":"q","history":[]}`,
    `{"history":[${turn("user", "x")}],"question":"q","user":"u"}`,
    `{"user":"u","question":"q","history":[{"role":"a","text":"b","extra":1}],"more":[1,{"x":null}]}`,
    `{"user":"u","question":"q","history":[{"text":"b","role":"a"}]}`,
  ],
  Mixed: [
    `{"count":3,"big":1,"ratio":2.5,"on":true,"cites":[1],"tint":"Green","tags":[],"odd name":7,"ODD NAME":8}`,
    `{"Count":3,"big":1,"ratio":2.5,"on":true,"cites":[1],"tint":"Green","tags":[],"odd_name":7}`,
    `{"count":3,"big":1,"ratio":2.5,"on":true,"note":"n","cites":[1],"tint":"Green","tags":[],"last":{"Role":"r","TEXT":"t"},"oddname":7}`,
    `{"count":3,"big":1,"ratio":2.5,"on":true,"cites":[1],"tint":"Green","tags":[],"qty":2,"odd name":7,"Qty":3}`,
  ],
  Rare: [`{"Counts":{"a":1},"pair":[1,"x"],"seen":[1],"form":{"kind":"Circle","Radius":1},"done":{"ok":true,"value":3},"quoted":{"plain":2,"say \\"hi\\"":1}}`],
};
let loose = 0;
for (const [name, alone, within] of READERS) for (const text of LOOSE[name]) for (const strict of [true, false]) loose += same(name, alone, within, text, strict) ? 1 : 0;
console.log(`careless texts read: ${loose}`);

console.log(differ.length === 0 ? "the two ways agree on every text" : `THE TWO WAYS DIFFER on ${differ.length}:\n${differ.slice(0, 12).join("\n")}`);
