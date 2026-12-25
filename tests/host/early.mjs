// The host's half of `early.crn`: calls each function before the program's own statements
// have run, and after.
import { instantiate } from "./early.mjs.loader.mjs";

const { functions, call } = await instantiate();
const all = (when) => {
  console.log(when);
  for (const [name, ...args] of [["Plain", 1], ["Direct", 2], ["ThroughAnInterface", 2], ["NotThroughIt", 2], ["ThroughALambda"], ["ThroughAValue", 3], ["ThroughALaterValue", 3], ["First"], ["Widest"], ["Asked"], ["Asked"], ["Many"]]) {
    try {
      console.log(`  ${name}: ${functions[name](...args)}`);
    } catch (e) {
      console.log(`  ${name}: ${e.name}: ${e.message}`);
    }
  }
};
all("before");
await call("main");
all("after");
