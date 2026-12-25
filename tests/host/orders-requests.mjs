// examples/17-orders as a real service (decision 0113), in the project this is run in, with
// everything after `--` the command that is `cairn`. It is migrated and started twice over, on
// one database, and both are sent orders and questions at once. Then it is migrated while it
// runs, which the guide says not to do, to see what that costs and what it doesn't.
//
// How many instances of the program a server has made by some moment, and how long a write
// waits, are the machine's business. So nothing here counts on either: what is held is what
// has to be so however they turn out.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { writeFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";

const [command, ...first] = process.argv.slice(process.argv.indexOf("--") + 1);
const cairn = (...args) => {
  const r = spawnSync(command, [...first, ...args], { encoding: "utf8" });
  return { code: r.status, said: r.stdout + r.stderr };
};
const running = [];
const serve = async () => {
  const child = spawn(command, [...first, "run", "--listen", "127.0.0.1:0"], { stdio: ["ignore", "ignore", "pipe"] });
  const ended = new Promise((resolve) => child.on("exit", (code, signal) => resolve(code ?? signal)));
  const server = {
    err: "",
    // To the command alone, as `kill` and `docker stop` send it, and it hands it on. Sent to
    // both, as a terminal's Ctrl-C is, the second can reach the program as it is ending, when
    // Node has let go of its handlers, and the code is then 130 and not 0. That is
    // `cairn run`'s to settle, for any server, and has nothing to do with a database.
    // Asked again, or of one that ended by itself, this only says how it ended.
    stop() {
      if (child.exitCode === null && child.signalCode === null) child.kill("SIGINT");
      return ended;
    },
  };
  running.push(server);
  const port = await new Promise((resolve, reject) => {
    child.stderr.on("data", (d) => {
      server.err += d;
      const found = /"event":"http\.listening".*?"port":(\d+)/.exec(server.err);
      if (found) resolve(found[1]);
    });
    ended.then((how) => reject(new Error(`it ended before it listened (${how}): ${server.err}`)));
  });
  server.ask = async (path, order) => {
    const sent = order && { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(order) };
    const r = await fetch(`http://127.0.0.1:${port}${path}`, sent);
    const text = await r.text();
    return { status: r.status, text, json: r.headers.get("content-type")?.includes("json") ? JSON.parse(text) : null };
  };
  // As a customer does who is told it is too busy: the same order again, which is one order.
  server.order = async (order) => {
    for (;;) {
      const r = await server.ask("/orders", order);
      if (r.status !== 503) return r;
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
  };
  return server;
};
const references = async (server, item) => (await server.ask(`/orders?item=${item}`)).json.map((o) => o.reference).sort();
const stock = async (server) => Object.fromEntries((await server.ask("/items")).json.map((i) => [i.name, i.stock]));

try {
  // It doesn't start before its database is there.
  const early = cairn("run", "--listen", "127.0.0.1:0");
  assert.equal(early.code, 2);
  assert.match(early.said, /there is no database yet[\s\S]*cairn db migrate --apply/);
  assert.equal(cairn("db", "migrate", "--apply").code, 0);

  const [a, b] = [await serve(), await serve()];
  // Twenty orders for a mug, of which there are twelve, each sent to both at once as someone
  // does who isn't answered soon enough; and questions among them.
  const orders = Array.from({ length: 20 }, (_, i) => ({ reference: `mug-${i}`, item: 2, count: 1, note: i % 2 ? null : `n'${i}"; --` }));
  const asks = [];
  const reads = [];
  for (const order of orders) {
    asks.push(Promise.all([a.order(order), b.order(order)]));
    reads.push(a.ask("/items"), b.ask("/orders?item=2"));
  }
  const made = [];
  for (const [i, [one, two]] of (await Promise.all(asks)).entries()) {
    assert.equal(one.status, two.status, `${one.text} ${two.text}`);
    if (one.status !== 201) {
      assert.equal(one.status, 409, one.text);
      continue;
    }
    assert.deepEqual(one.json, two.json, "one reference is one order");
    assert.equal(one.json.note ?? null, orders[i].note);
    made.push(one.json);
  }
  assert.equal(new Set(made.map((o) => o.id)).size, 12);
  for (const r of await Promise.all(reads)) {
    assert.ok(r.status === 200 || r.status === 503, r.text);
    for (const item of r.json ?? []) if ("stock" in item) assert.ok(item.stock >= 0 && item.stock <= 12);
  }
  assert.deepEqual(await stock(b), { Mug: 0, Teapot: 3 });
  assert.deepEqual(await references(b, 2), made.map((o) => o.reference).sort());
  assert.equal((await a.order({ reference: made[0].reference, item: 1, count: 1 })).status, 409);
  assert.equal((await a.order({ reference: "x", item: 77, count: 1 })).status, 404);
  assert.equal((await a.order({ reference: "x", item: 1, count: -1 })).status, 400);
  assert.equal((await a.order({ reference: "x", item: 1 })).status, 400);
  assert.equal((await a.ask("/orders?item=' or 1=1")).status, 400);
  assert.deepEqual(await stock(a), { Mug: 0, Teapot: 3 });
  assert.equal(await a.stop(), 0);
  assert.equal(await b.stop(), 0);

  // A new column, and a server still running with the program it had. Something else writes
  // for a while, so orders wait, and the server makes more instances of the program if it
  // hasn't enough: each of those opens the database, finds it changed, and takes no request.
  const old = await serve();
  assert.equal((await old.ask("/items")).status, 200);
  writeFileSync("db/0003-colour.sql", "alter table items add column colour text;\n");
  const applied = cairn("db", "migrate", "--apply");
  assert.equal(applied.code, 0, applied.said);
  const other = new DatabaseSync("data/orders.db");
  other.exec("begin immediate");
  const waiting = [1, 2, 3].map(async (n) => [`t-${n}`, await old.ask("/orders", { reference: `t-${n}`, item: 1, count: 1 })]);
  setTimeout(() => (other.exec("commit"), other.close()), 500);
  const answered = await Promise.all(waiting);
  // Each was made, and said so, or wasn't, and was told to come back. Never anything between.
  for (const [, r] of answered) assert.ok(r.status === 201 || r.status === 503, `${r.status} ${r.text}`);
  await old.stop();

  // Started again, it has every order there was, those it said it made, and no others.
  const again = await serve();
  assert.deepEqual(await references(again, 2), made.map((o) => o.reference).sort());
  const told = answered.filter(([, r]) => r.status === 201).map(([reference]) => reference);
  assert.deepEqual(await references(again, 1), told);
  assert.deepEqual(await stock(again), { Mug: 0, Teapot: 3 - told.length });
  // And those it turned away can be made now, each once.
  for (const n of [1, 2, 3]) assert.equal((await again.order({ reference: `t-${n}`, item: 1, count: 1 })).status, 201);
  assert.deepEqual(await references(again, 1), ["t-1", "t-2", "t-3"]);
  assert.equal(await again.stop(), 0);
  console.log("ok");
} catch (e) {
  for (const s of running) await s.stop();
  console.log(e.stack, "\n", running.map((s) => s.err.split("\n").filter((l) => !l.includes('"INFO"')).join("\n")).join("\n--\n"));
  process.exitCode = 1;
}
