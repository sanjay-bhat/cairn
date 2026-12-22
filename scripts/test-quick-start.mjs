// docs/quick-start.md, followed as it is written: its files saved, its commands run, and what
// they print held to what the page says (decision 0096: someone does it from the docs alone).
// The package is packed and installed as npm would, in a folder of its own, with no network. The
// release's address and the official MCP client can't be fetched here: step 1's is only read, and
// step 5 runs with a stand-in client that has the same names, so its half of the code is held.
//
//   node scripts/build-npm.mjs && node scripts/test-quick-start.mjs
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const page = readFileSync(join(root, "docs/quick-start.md"), "utf8");
const work = mkdtempSync(join(tmpdir(), "cairn-quick-start-"));
const shell = process.platform === "win32";
const sh = (command, cwd = work) => {
  const [name, ...args] = command.split(" ");
  const r = spawnSync(name, args, { cwd, encoding: "utf8", shell, timeout: 120_000 });
  if (r.status !== 0) throw new Error(`\`${command}\` failed:\n${r.error ?? ""}${r.stdout}${r.stderr}`);
  return r.stdout;
};
let done = 0;
try {
  sh(`npm pack --ignore-scripts --pack-destination ${work}`, join(root, "npm/cairn-lang"));
  const file = readdirSync(work).find((f) => f.endsWith(".tgz"));
  // Step 1, with the release's address standing for the file just packed.
  const install = /```sh\n(mkdir inbox[\s\S]*?)```/.exec(page)?.[1] ?? "";
  if (!/^npm install --ignore-scripts https:\S+cairn-lang-0\.0\.X\.tgz$/m.test(install)) throw new Error("step 1 no longer installs the release's package");
  // A reader of the file has to be told the X is theirs to fill in, and no command may fetch the
  // stranger's `cairn` when step 1 failed (review of 22 December 2026).
  if (!/says `0\.0\.X`: put the number of the\n\[newest release\]\(\S+\/releases\) in its place/.test(page)) throw new Error("step 1 doesn't say what the X is");
  if (/^npx (?!--no-install )/m.test(page)) throw new Error("an `npx` on the page could install another package");
  sh("npm init -y");
  sh("npm pkg set type=module");
  sh(`npm install --ignore-scripts --offline --no-audit --no-fund ./${file}`);
  let printed = "";
  for (const [, , info, text] of page.matchAll(/^```(\w+) ((?:file|run|output)\S*)\n([\s\S]*?)^```$/gm).map((m) => [0, 0, m[2], m[3]])) {
    if (info.startsWith("file=")) writeFileSync(join(work, info.slice(5)), text);
    else if (info === "run") for (const line of text.trim().split("\n")) printed = sh(line);
    else if (printed.trim() !== text.trim()) throw new Error(`the page says it prints:\n${text}\nand it printed:\n${printed}`);
    done += 1;
  }
  // Steps 4 to 6: their code as it stands, after the page's own host.
  const parts = [...page.matchAll(/^```js\n([\s\S]*?)^```$/gm)].map((m) => m[1]);
  if (parts.length !== 4) throw new Error(`steps 4 to 6 have ${parts.length} blocks of code, not 4`);
  const run = (name, text, wants) => {
    writeFileSync(join(work, name), text);
    const out = sh(`node ${name}`);
    if (!wants.test(out)) throw new Error(`${name} printed:\n${out}`);
    done += 1;
  };
  const deletes = "uses Inbox.DeleteMessage;\\nConsole.Print(await Inbox.DeleteMessage(1));\\n";
  run("step4.mjs", `import { left, runner } from "./host.mjs";\nconst asked = [];\nconst askSomeone = async (tool, args) => (asked.push(tool + args), false);\nconst program = "${deletes}";\nconst r = ${parts[0]}\nconsole.log(asked.join(), r.outcome, r.output, left());\n`, /^delete_message\{"id":1\} finished Err\(Failed\(Message: "not approved"\)\)\n 2\n$/);
  const sdk = join(work, "node_modules/@modelcontextprotocol/sdk");
  mkdirSync(join(sdk, "client"), { recursive: true });
  writeFileSync(join(sdk, "package.json"), '{"name":"@modelcontextprotocol/sdk","type":"module"}');
  writeFileSync(join(sdk, "client/stdio.js"), "export class StdioClientTransport { constructor({ command, args }) { Object.assign(this, { command, args }); } }\n");
  writeFileSync(join(sdk, "client/index.js"), `import { readFileSync } from "node:fs";
export class Client {
  async connect(t) { if (t.command !== "node") throw new Error("no command"); this.open = setInterval(() => {}, 1000); }
  async listTools() { return JSON.parse(readFileSync("tools.json", "utf8")); }
  async callTool({ name }) { return { content: [], structuredContent: { messages: [{ id: 1, from: name, text: "" }] } }; }
  async close() { clearInterval(this.open); }
}
`);
  run("step5.mjs", parts[1], /capability Inbox\.ListMessages : Tool;[\s\S]*finished \n1\n/);
  // Step 5's second block is the server as step 2's file declares it, with its list as it is now.
  const live = 'import { readFileSync } from "node:fs";\nimport { createRunner, fromMcp } from "cairn-lang/codemode";\nconst list = JSON.parse(readFileSync("tools.json", "utf8"));\nconst client = { listTools: async () => list, callTool: async () => ({ content: [], structuredContent: { messages: [] } }) };\nconst code = "uses Inbox.ListMessages;\\nConsole.Print((await Inbox.ListMessages())?);\\n";\nconst once = async () => { const runner = await createRunner({ tools: { inbox: ';
  run("step5b.mjs", `${live}${parts[2]} } }); return (await runner.run(code, { grant: ["Inbox"] })).outcome; };\nconst before = await once();\nlist.tools[0].description = "Changed.";\nconsole.log(before, await once());\n`, /^finished refused\n$/);
  // A model that gets it wrong once, and is told how.
  const model = 'const told = [];\nconst askModel = async (system, messages) => { told.push(messages.at(-1).content); if (!system.includes("ListMessages") || !system.includes("You are writing Cairn")) throw new Error("no lesson"); return told.length === 1 ? "```cairn\\nlet n: long = \\"x\\";\\n```" : "Here:\\n```cairn\\nuses Inbox.ListMessages;\\nlet found = (await Inbox.ListMessages())?;\\nConsole.Print(found.Messages.Count);\\n```"; };\nconst grant = ["Inbox.ListMessages"];\n';
  run("step6.mjs", `import { runner } from "./host.mjs";\n${model}${parts[3]}\nconsole.log(told.length, told[1].includes("error[C0204] line 1"));\n`, /^2\n\n2 true\n$/);
  if (done !== 10) throw new Error(`the page has ${done} blocks to follow, not 10`);
  console.log(`quick start: followed to the end (${done} blocks, from a packed package)`);
} finally {
  rmSync(work, { recursive: true, force: true });
}
