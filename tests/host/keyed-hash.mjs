// The keyed hash of map and set keys is SipHash-1-3 (decision 0046): held here to Rust's
// own answers, and to a second implementation written from the paper.
import { instantiate } from "./p.mjs";

const M = (1n << 64n) - 1n;
const rotl = (x, b) => ((x << b) | (x >> (64n - b))) & M;
/** SipHash-c-d of `bytes` under the key (k0, k1). */
function siphash(c, d, k0, k1, bytes) {
  let v0 = k0 ^ 0x736f6d6570736575n, v1 = k1 ^ 0x646f72616e646f6dn;
  let v2 = k0 ^ 0x6c7967656e657261n, v3 = k1 ^ 0x7465646279746573n;
  const round = () => {
    v0 = (v0 + v1) & M; v1 = rotl(v1, 13n); v1 ^= v0; v0 = rotl(v0, 32n);
    v2 = (v2 + v3) & M; v3 = rotl(v3, 16n); v3 ^= v2;
    v0 = (v0 + v3) & M; v3 = rotl(v3, 21n); v3 ^= v0;
    v2 = (v2 + v1) & M; v1 = rotl(v1, 17n); v1 ^= v2; v2 = rotl(v2, 32n);
  };
  const block = (m) => { v3 ^= m; for (let i = 0; i < c; i++) round(); v0 ^= m; };
  const word = (at, n) => {
    let m = 0n;
    for (let i = 0; i < n; i++) m |= BigInt(bytes[at + i]) << BigInt(8 * i);
    return m;
  };
  const whole = bytes.length - (bytes.length % 8);
  for (let at = 0; at < whole; at += 8) block(word(at, 8));
  block(word(whole, bytes.length - whole) | (BigInt(bytes.length & 0xff) << 56n));
  v2 ^= 0xffn;
  for (let i = 0; i < d; i++) round();
  return v0 ^ v1 ^ v2 ^ v3;
}
const fold = (h) => Number(BigInt.asIntN(32, h ^ (h >> 32n)));
const int = (n) => new Uint8Array(new Int32Array([n]).buffer);
const long = (n) => new Uint8Array(new BigInt64Array([n]).buffer);
const utf16 = (s) => new Uint8Array(Uint16Array.from(s, (ch) => ch.charCodeAt(0)).buffer);

// The reference is right: the paper's own vector for SipHash-2-4 (key 00..0f, no message).
const K0 = 0x0706050403020100n, K1 = 0x0f0e0d0c0b0a0908n;
console.log("reference matches the paper:", siphash(2, 4, K0, K1, new Uint8Array(0)) === 0x726fdb47dd0e0e31n);

// A module whose seed is what `seed` gives: the program asks the host twice.
async function withSeed(words) {
  const real = globalThis.crypto.getRandomValues.bind(globalThis.crypto);
  let asked = 0;
  globalThis.crypto.getRandomValues = (a) => {
    a[0] = words[asked++];
    return a;
  };
  const { exports } = await instantiate();
  const shown = exports.Show();
  globalThis.crypto.getRandomValues = real;
  return { exports, shown, asked };
}

// Under a key of zeros, what Rust's DefaultHasher (SipHash-1-3) gives.
const zero = await withSeed([0n, 0n]);
const RUST = [
  ["cairn.hash.int", 0, 0xcc2247b79ac48af0n],
  ["cairn.hash.int", 5, 0xcdc915681702006fn],
  ["cairn.hash.int", -1, 0x52c40c8874cad6e2n],
  ["cairn.hash.long", 5n, 0xdb30eb0519197f1cn],
  ["cairn.hash.long", -(1n << 63n), 0xef0826fa9ec09086n],
  ["cairn.hash.string", "", 0xd1fba762150c532cn],
  ["cairn.hash.string", "a", 0x9b310fba2c6d84d2n],
  ["cairn.hash.string", "ab", 0x2c6ea1c831fe18f3n],
  ["cairn.hash.string", "abc", 0xc24f63cbd86a33e3n],
  ["cairn.hash.string", "abcd", 0xcac139f1a7b39f3an],
  ["cairn.hash.string", "abcde", 0x854779d83f574eccn],
  ["cairn.hash.string", "hello, world", 0x0e2833a472787969n],
  ["cairn.hash.string", "naïve 🐸", 0x19bf7d63c0bfae0bn],
];
const wrong = RUST.filter(([f, x, want]) => zero.exports[f](x) !== fold(want));
console.log("seed asked for twice, on the first key:", zero.asked === 2);
console.log("matches Rust's SipHash-1-3:", wrong.length === 0 ? "all 13" : wrong.map((w) => `${w[0]}(${w[1]})`).join(", "));

// Under another key, the reference, for many keys: every length of a string's last block.
const keyed = await withSeed([K0, K1]);
let differ = 0;
for (let i = -200; i < 200; i++) {
  const n = Math.imul(i, 0x9e3779b1) | 0;
  if (keyed.exports["cairn.hash.int"](n) !== fold(siphash(1, 3, K0, K1, int(n)))) differ++;
  const big = BigInt.asIntN(64, BigInt(n) * 0x100000001b3n + BigInt(i));
  if (keyed.exports["cairn.hash.long"](big) !== fold(siphash(1, 3, K0, K1, long(big)))) differ++;
}
for (let len = 0; len <= 40; len++) {
  const s = Array.from({ length: len }, (_, i) => String.fromCharCode(0x30 + ((i * 7 + len) % 0x2000))).join("");
  if (keyed.exports["cairn.hash.string"](s) !== fold(siphash(1, 3, K0, K1, utf16(s)))) differ++;
}
console.log("matches the reference under another key:", differ === 0 ? "all 841" : `${differ} differ`);

// A key made only of numbers is one message: its numbers' bytes in order, four to an
// `int` or a `bool` and eight to a `long` or a `double`.
const cat = (...parts) => Uint8Array.from(parts.flatMap((p) => Array.from(p)));
const double = (x) => new Uint8Array(new Float64Array([x]).buffer);
let flat = 0;
for (let i = -30; i < 30; i++) {
  const cell = keyed.exports["cairn.hash.Cell"](keyed.exports.At(i, i * 977));
  if (cell !== fold(siphash(1, 3, K0, K1, cat(int(i), int(i * 977))))) flat++;
  const id = BigInt(i) * 0x100000001n, x = i / 8;
  const mix = keyed.exports["cairn.hash.Mixed"](keyed.exports.Mix(id, i, x, i % 2 === 0));
  if (mix !== fold(siphash(1, 3, K0, K1, cat(long(id), int(i), double(x), int(i % 2 === 0 ? 1 : 0))))) flat++;
}
// -0.0 equals 0.0, so it hashes the same.
const zeros = keyed.exports["cairn.hash.Mixed"](keyed.exports.Mix(1n, 2, -0, true)) === keyed.exports["cairn.hash.Mixed"](keyed.exports.Mix(1n, 2, 0, true));
console.log("keys made of numbers, as one message:", flat === 0 && zeros ? "all 120" : `${flat} differ, zeros ${zeros}`);

// Two programs draw two seeds: the same key hashes differently, and each prints the same.
const a = await instantiate(), b = await instantiate();
const [sa, sb] = [a.exports.Show(), b.exports.Show()];
let same = 0;
for (let i = 0; i < 64; i++) if (a.exports["cairn.hash.int"](i) === b.exports["cairn.hash.int"](i)) same++;
console.log("two instances hash differently:", same < 4);
console.log("and print the same:", sa === sb && sa === zero.shown && sa === keyed.shown, sa);
// The seed stays inside: nothing the module exports is it.
console.log("no seed among the exports:", !Object.keys(a.exports).some((k) => /seed/i.test(k)));
