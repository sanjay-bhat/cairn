// What the old generation grows by over 60,000 waits of each kind (see `brief-waits.crn`).
// Before the loader's `brief`, a wait for a binding's promise left 43 bytes there, 2.6 MB
// over this many, and a function value awaited where it was called 78 bytes, 4.7 MB; a
// full megabyte is far over anything else a wait leaves.
import v8 from "node:v8";
import { instantiate } from "./p.mjs";

const old = () => v8.getHeapSpaceStatistics().find((s) => s.space_name === "old_space").space_used_size;
const LIMIT = 1 << 20;
let before = 0;
const lines = [];
const host = {
  mark: (phase) => {
    const now = old();
    if (phase !== "start") {
      const grew = now - before;
      lines.push(grew < LIMIT ? `${phase}: nothing kept` : `${phase}: the old generation grew by ${grew} bytes`);
    }
    before = old();
  },
};
const { call } = await instantiate({ grant: ["Ffi"], modules: { host }, output: { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} } });
await call("main");
console.log(lines.join("\n"));
