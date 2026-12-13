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
// A buffer of one element type isn't accepted where another is wanted: the engine refuses
// it at the boundary, so `Sum` can't read doubles as bytes or run past the end.
let refused = false;
try {
  exports.Sum(exports.Samples(4));
} catch (e) {
  refused = e instanceof TypeError;
}
console.log("wrong element type refused:", refused);
// A view keeps its buffer alive: the buffer object is dropped here, the collector runs,
// and the bytes are still the ones Cairn wrote.
const kept = view(exports, exports.Make(64));
for (let i = 0; i < 3; i++) {
  await new Promise((r) => setTimeout(r, 0));
  globalThis.gc?.();
  await new Promise((r) => setTimeout(r, 5));
}
console.log("view intact after gc:", Array.from(kept.slice(0, 4)).join(","));
// A `live` handle keeps giving a usable array when the memory moves: here a 4 MB buffer
// makes it grow. (`view` itself stays attached too, where the engine has resizable memory.)
import { live, viewsAreStable } from "./p.mjs";
const handle = live(exports, exports.Make(8));
const before = handle.array[1];
const plain = view(exports, handle.buffer);
exports.Make(4000000);
console.log("live after growth:", before, handle.array[1], handle.array.length);
// Where the engine says views are stable, the plain one is still attached. (Elsewhere it
// may or may not be: that depends on whether this call had to grow the memory.)
console.log("stable views stay attached:", plain.length === 8 || !viewsAreStable(exports));
// A `live` handle on a buffer that's been freed is empty; it doesn't go on reading the
// block's next owner.
const doomed = exports.Make(16);
const doomedHandle = live(exports, doomed);
exports.Drop(doomed);
const next = exports.Make(16);
console.log("live after Free:", doomedHandle.array.length, view(exports, next)[1]);
// 20,000 turns of temporary buffers, 5 KB a turn if none were freed: the memory stays the
// size it was.
const sizeBefore = exports.memory.buffer.byteLength;
exports.Temporaries("x".repeat(1000), 20000);
console.log("temporaries grew the memory by:", exports.memory.buffer.byteLength - sizeBefore);
