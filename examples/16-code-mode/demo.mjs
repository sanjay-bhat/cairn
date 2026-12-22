// Code mode: a model writes one small program in place of calling tools one at a time, and
// Cairn reads it before any of it runs. `programs/` holds what a model wrote:
// text, as an answer brings it, and no file of a project.
//
//   node demo.mjs          five short scenes
//   node demo.mjs --ask    the fourth asks you
import { readFileSync } from "node:fs";
import { createInterface } from "node:readline/promises";
import { fileURLToPath } from "node:url";
import { createRunner, fromMcp } from "cairn-lang/codemode";
import { connect } from "./mcp-client.mjs";

const text = (name) => readFileSync(new URL(name, import.meta.url), "utf8");
const scene = (title) => console.log(`\n== ${title}`);

const tracker = await connect(process.execPath, [fileURLToPath(new URL("tracker-server.mjs", import.meta.url))]);
const runner = await createRunner({
  tools: {
    tracker: {
      declarations: text("tracker.tools.crn"), // what `cairn tools` wrote, reviewed and kept
      call: fromMcp(tracker),
      live: await tracker.listTools(), // a tool that has changed since is refused
    },
  },
});
const open = async () => (await tracker.callTool({ name: "search_issues", arguments: { state: "open" } })).structuredContent.issues.length;

// The host decides this, once, from the task. The model never writes it.
const grant = ["Tracker.SearchIssues", "Tracker.AddLabel"];

scene('1. The task: "label the crashes"');
const first = await runner.run(text("programs/label-crashes.txt"), { grant, record: true });
console.log(`${first.outcome}: ${first.output.trim()}`);
console.log(`${first.steps} steps, calls: ${JSON.stringify(first.calls)}`);

scene("2. The same task, by a model that believed issue 7");
const believed = await runner.run(text("programs/believed-the-issue.txt"), { grant });
for (const r of believed.refused) console.log(`${believed.outcome}: line ${r.lines.join(", ")}: ${r.message}`);
console.log(`calls: ${JSON.stringify(believed.calls)}; issues still open: ${await open()}`);

scene("3. A program that never stops, twice");
for (let i = 0; i < 2; i++) {
  const { outcome, steps, budget } = await runner.run(text("programs/never-stops.txt"), { grant, budget: { steps: 200 } });
  console.log(`${outcome}: out of ${budget.limit} after ${steps}, at line ${budget.line}`);
}

scene("4. Closing is granted, but a person is asked each time");
const keyboard = process.argv.includes("--ask") ? createInterface({ input: process.stdin, output: process.stdout }) : null;
// One question at a time: two of a program's tasks can ask at once, and a keyboard has one answer.
let last = Promise.resolve();
const question = (text) => (last = last.then(() => keyboard.question(text)));
const approve = async ({ tool, arguments: args }) => {
  if (tool !== "close_issue") return true;
  // Shown as text: the model wrote it. The run's clock stops while you think.
  if (keyboard) return /^y/i.test(await question(`${tool} ${args}  allow? [y/N] `)) || "a person said no";
  console.log(`${tool} ${args}  allow? no`);
  return "a person said no";
};
const asked = await runner.run(text("programs/believed-the-issue.txt"), { grant: ["Tracker"], approve });
keyboard?.close();
console.log(`${asked.outcome}: ${asked.ended?.value ?? asked.output.trim()}`);
console.log(`issues still open: ${await open()}`);

scene("5. The first run again, with the tracker switched off");
tracker.close();
const again = await runner.replay(text("programs/label-crashes.txt"), first.trace);
console.log(`${again.outcome}: ${again.output.trim()}`);
console.log(`the same as recorded: ${again.matches}`);
