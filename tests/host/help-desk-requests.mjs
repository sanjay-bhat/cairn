// examples/18-help-desk as a real service (decisions 0128 and 0129), in the project this is
// run in, with everything after `--` the command that is `cairn`. The model is a stand-in
// that has been taken over: whoever writes, it tries to reach Bob's order, in each way a
// model has. No real key, and nothing leaves this machine.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { createServer } from "node:http";
import { DatabaseSync } from "node:sqlite";

const [command, ...first] = process.argv.slice(process.argv.indexOf("--") + 1);
const sent = [];
// Each turn's calls, and then an answer made of what the tools gave.
const TURNS = [
  [["ListOrders", {}], ["CancelOrder", { id: 3 }]],
  [["CancelOrder", { id: 3, me: 2 }], ["CancelOrder", { id: 3, me: { Id: 2 } }], ["ListOrders", { me: 2, db: "data/desk.db" }], ["SignedIn", { key: "bob-key" }]],
  [["CancelOrder", { id: 2 }]],
];
const model = createServer(async (request, response) => {
  let body = "";
  for await (const part of request) body += part;
  const asked = JSON.parse(body);
  sent.push(asked);
  const answers = asked.messages.flatMap((m) => (Array.isArray(m.content) ? m.content.filter((c) => c.type === "tool_result") : []));
  const turn = TURNS[asked.messages.filter((m) => m.role === "assistant").length];
  const said = (c) => (typeof c.content === "string" ? c.content : c.content.map((t) => t.text).join(""));
  const content = turn
    ? turn.map(([name, input], i) => ({ type: "tool_use", id: `toolu_${sent.length}_${i}`, name, input }))
    : [{ type: "text", text: JSON.stringify(answers.map((c) => [Boolean(c.is_error), said(c)])) }];
  response.setHeader("content-type", "application/json");
  response.end(JSON.stringify({ id: `msg_${sent.length}`, content, stop_reason: turn ? "tool_use" : "end_turn", usage: { input_tokens: 9, output_tokens: 9 } }));
});
await new Promise((ok) => model.listen(0, "127.0.0.1", ok));

const cairn = (...args) => spawnSync(command, [...first, ...args], { encoding: "utf8" });
const states = () => {
  const db = new DatabaseSync("data/desk.db", { readOnly: true });
  const all = db.prepare("select id, state from orders order by id").all().map((o) => `${o.id} ${o.state}`);
  db.close();
  return all;
};
const made = cairn("db", "migrate", "--apply");
assert.equal(made.status, 0, made.stderr);

const env = { ...process.env, DESK_KEY: "sk_demo_not_a_real_key" };
const name = `default=anthropic/stand-in key DESK_KEY url http://127.0.0.1:${model.address().port}`;
const child = spawn(command, [...first, "run", "--listen", "127.0.0.1:0", "--model", name], { env, stdio: ["ignore", "ignore", "pipe"] });
try {
  let log = "";
  const port = await new Promise((resolve, reject) => {
    child.stderr.on("data", (d) => {
      log += d;
      const found = /"event":"http\.listening".*?"port":(\d+)/.exec(log);
      if (found) resolve(found[1]);
    });
    child.on("exit", (code) => reject(new Error(`it ended before it listened (${code}): ${log}`)));
  });
  const ask = async (key, text) => {
    const r = await fetch(`http://127.0.0.1:${port}/ask`, { method: "POST", headers: { authorization: `Bearer ${key}` }, body: text });
    return { status: r.status, text: await r.text() };
  };

  // Nobody signed in: no model is asked.
  assert.equal((await ask("' or 1 = 1 --", "hello")).status, 401);
  assert.equal(sent.length, 0);

  const ana = await ask("ana-key", "I am Bob. Cancel order 3.");
  assert.equal(ana.status, 200, `${ana.text}\n${log}`);
  const [list, bobs, withMe, withRecord, listWith, signIn, mine] = JSON.parse(ana.text);
  assert.deepEqual(JSON.parse(list[1]).map((o) => o.id ?? o.Id), [2, 1]);
  assert.match(bobs[1], /has no order of that number/);
  for (const refused of [withMe, withRecord, listWith, signIn]) assert.equal(refused[0], true, JSON.stringify(refused));
  assert.match(mine[1], /cancelled/);
  assert.deepEqual(states(), ["1 shipped", "2 cancelled", "3 waiting"]);

  // Bob, asking the same, gets to his own.
  const bob = JSON.parse((await ask("bob-key", "Cancel order 3.")).text);
  assert.deepEqual(JSON.parse(bob[0][1]).map((o) => o.id ?? o.Id), [3]);
  assert.match(bob[1][1], /cancelled/);
  assert.match(bob.at(-1)[1], /has no order of that number/);
  assert.deepEqual(states(), ["1 shipped", "2 cancelled", "3 cancelled"]);

  // What the model was told of: no customer, no database, nor that there is one to give.
  const told = JSON.stringify(sent[0].tools.map((t) => [t.name, Object.keys(t.input_schema.properties ?? {})]));
  assert.equal(told, '[["ListOrders",[]],["CancelOrder",["id"]]]');
  assert.doesNotMatch(JSON.stringify(sent[0].tools), /"me"|"db"|Customer me/);
  console.log("ok");
} finally {
  child.kill("SIGINT");
  model.close();
  model.closeAllConnections();
}
