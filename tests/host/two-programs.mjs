// Two programs in one page: a panic's lines come from its own module, whichever was
// loaded last, and a module whose table of lines is damaged still reports its panic.
import { readFileSync } from "node:fs";
import { instantiate, asPanic, cairnFrames } from "./p.mjs";
const here = new URL(".", import.meta.url);
const load = (name) => instantiate({ bytes: readFileSync(new URL(name, here)) });
const first = await load("p.wasm");
const second = await load("second.wasm");
const frames = (program, call) => {
  try {
    call();
  } catch (error) {
    return cairnFrames(asPanic(error), program.module).join(" < ");
  }
  return "no panic";
};
// A trap the engine raises says nothing of its module: the caller passes it.
console.log(frames(first, () => first.exports.Divide(1, 0)));
console.log(frames(second, () => second.exports.Divide(1, 0)));
// A `panic(...)` knows its own.
try {
  first.exports.Stop();
} catch (error) {
  console.log(cairnFrames(error).join(" < "));
}
const damaged = await load("damaged.wasm");
console.log(frames(damaged, () => damaged.exports.Divide(1, 0)));
