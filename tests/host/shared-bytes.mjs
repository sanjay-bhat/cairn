import { instantiate, view, newBytes } from "./p.mjs";
const { exports } = await instantiate();
const b = exports.Make(5);
const v = view(exports, b);
console.log(v.constructor.name, Array.from(v), exports.Sum(b));
v[0] = 200;                                  // JS writes; Cairn sees it
console.log(exports.Sum(b), v.buffer === exports.memory.buffer);
const s = view(exports, exports.Samples(4));
console.log(s.constructor.name, Array.from(s));
const mine = newBytes(exports, 3);
view(exports, mine).set([10, 20, 30]);
console.log(exports.Sum(mine));
// Without Free(): the collector has to give the blocks back, or memory grows without end.
for (let i = 0; i < 40; i++) {
  exports.Churn(50);
  await new Promise((r) => setTimeout(r, 0));
  globalThis.gc?.();
  await new Promise((r) => setTimeout(r, 0));
}
console.log("memory MB after 2000 x 1 MB buffers:", Math.round(exports.memory.buffer.byteLength / 1048576));
