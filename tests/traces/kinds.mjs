// Every way a call can end, and what is told of it (decision 0133): the project `kinds`, whose
// functions are called here, and whose database was made beside it.
//
//   node kinds.mjs <kinds.mjs, built from it> <its folder>
//   node kinds.mjs <the same two> --defences    takes a part of the trace away in turn, and
//                                               expects one of these to fail without it
//
// The word "hush" is in everything a line has no business with. The models are stand-ins.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [loader, folder] = process.argv.slice(2).map((p) => resolve(p));

// ---- The stand-ins ----

// What is asked of a model is what it answers: `{ turns: [[["Look", { url }]]], wait: 20 }`, a
// list of calls for each turn before it is done.
const USED = { input_tokens: 100, output_tokens: 10, cache_creation_input_tokens: 0, cache_read_input_tokens: 0 };
const model = async (request, response) => {
  let body = "";
  for await (const part of request) body += part;
  const { messages } = JSON.parse(body);
  const { turns = [], wait = 0 } = JSON.parse([messages[0].content].flat().map((c) => c.text ?? c).join(""));
  await new Promise((ok) => setTimeout(ok, wait));
  const calls = turns[(messages.length - 1) / 2];
  response.setHeader("content-type", "application/json");
  response.end(JSON.stringify({ id: "msg_1", content: calls?.map(([name, input], i) => ({ type: "tool_use", id: `toolu_${messages.length}_${i}`, name, input })) ?? [{ type: "text", text: "hush" }], stop_reason: calls ? "tool_use" : "end_turn", usage: USED }));
};
const server = createServer((request, response) => {
  const { pathname } = new URL(request.url, "http://localhost");
  if (pathname.endsWith("/messages")) return model(request, response);
  if (pathname === "/never") return;
  if (pathname === "/moved") return response.writeHead(302, { location: "/hush" }).end();
  if (pathname === "/away") return response.writeHead(307, { location: "http://hush:hush@elsewhere.test/hush" }).end();
  if (pathname === "/cut" || pathname === "/stops") {
    // More than is held back, since what comes last could be the start of a key.
    response.writeHead(200, { "content-length": "20000" });
    return void response.write("hush\n".repeat(2000), () => pathname === "/cut" && setTimeout(() => response.destroy(), 30));
  }
  if (pathname === "/slow") {
    response.write("hush\n");
    return void setTimeout(() => response.end("hush\n"), 120);
  }
  response.end("hush\nhush\n");
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const { port } = server.address();
const at = `http://localhost:${port}`;
const here = `localhost:${port}`;

// ---- One run of a program, in a folder of its own ----

const scratch = mkdtempSync(join(tmpdir(), "cairn-kinds-"));
let runs = 0;
const start = async (made, trace, more) => {
  const root = join(scratch, `${++runs}`);
  mkdirSync(join(root, "data"), { recursive: true });
  for (const name of ["data/shop.db", "cairn.toml"]) copyFileSync(join(folder, name), join(root, name));
  writeFileSync(join(root, "data/hush.txt"), "hush\n".repeat(40_000));
  const given = {
    grant: ["Net(localhost:*)", "Db", "Fs(./data)", "Llm", "Agent", "Clock"],
    env: { SHOP_KEY: "sk_demo_hush_not_a_real_key" },
    llm: { default: { provider: "anthropic", model: "claude-demo", key: "SHOP_KEY", url: `http://127.0.0.1:${port}`, calls: 1000, tokens: 1e8, price: { in: 1, out: 5 } } },
    database: { file: "data/shop.db", root },
    files: { folder: root },
    output: { print() {}, write() {}, flush() {} },
    log() {},
    trace,
    ...more,
  };
  return (await made.instantiate(given)).functions;
};
// What `call` comes to, and the lines it left, each once whatever it was made for is known: in
// the order they began, and further in where one was made for another.
const watch = async (made, call, more) => {
  const lines = [];
  const functions = await start(made, (line) => lines.push(line), more);
  const settled = async () => {
    // What was given up on ends a moment later.
    for (let had = -1; had !== lines.length; ) {
      had = lines.length;
      await new Promise((ok) => setTimeout(ok, 60));
    }
  };
  const got = await call(functions, lines, settled);
  await settled();
  assert.doesNotMatch(JSON.stringify(lines), /hush|sk_demo/i);
  return [got, lines];
};
const drawn = (lines) => {
  const depth = new Map([[undefined, -1]]);
  return [...lines]
    .sort((a, b) => a.n - b.n)
    .map(({ n, by, at, ms, ended, ...rest }) => {
      assert.ok(depth.has(by), `${n} was made for ${by}, which isn't there`);
      depth.set(n, depth.get(by) + 1);
      return `${"  ".repeat(depth.get(n))}${Object.entries(rest).map(([k, v]) => `${k}=${v}`).join(" ")}: ${ended}`;
    });
};
const script = (turns, more) => JSON.stringify({ turns, ...more });
const asked = "llm=default model=claude-demo tries=1 in=100 out=10 cost=0.00015";
const http = `http=GET host=${here} status=200: ok`;

const CASES = {
  async "an address"(made) {
    const long = `${"a".repeat(60)}.`.repeat(500);
    const [got, lines] = await watch(made, async (f) => {
      const all = [];
      for (const url of [`${at}/hush?hush=hush#hush`, `${at.replace("//", "//hush:hush@")}/`, `${at}/moved`, `${at}/away`, `${at}/cut`, "http://nowhere.test/hush", "file:///hush", "hush://hush,was;asked(hush)/", "hush", `http://${long}test/`]) all.push(await f.Get(url));
      return all.join(" ");
    });
    assert.equal(got, "200 - 200 - - - - - - -");
    assert.deepEqual(drawn(lines), [
      http,
      `http=GET host=${here}: Unreachable`,
      `http=GET host=${here} status=200 to=${here}: ok`,
      `http=GET host=${here} status=307 to=elsewhere.test: Refused`,
      `http=GET host=${here} status=200: Unreachable`,
      "http=GET host=nowhere.test: Refused",
      "http=GET host=: Refused",
      "http=GET host=: Refused",
      "http=GET host=: Refused",
      `http=GET host=${long.slice(0, 260)}: Refused`,
    ]);
  },
  // Its line is for the whole of it, not for its first word.
  async "an answer read as it comes"(made) {
    const [got, lines] = await watch(made, async (f) => [await f.Lines(`${at}/slow`), await f.Lines(`${at}/cut`), await f.Lines(`${at}/stops`), await f.FirstLine(`${at}/stops`), await f.Late(`${at}/stops`, 100n), await f.Lines(`${at}/away`)]);
    assert.deepEqual(got, ["2", "an error", "an error", "one", true, "-"]);
    const line = `http=GET host=${here} status=200`;
    assert.deepEqual(drawn(lines), [`${line}: ok`, `${line}: Unreachable`, `${line}: TimedOut`, `${line}: stopped`, `${line}: stopped`, `http=GET host=${here} status=307 to=elsewhere.test: Refused`]);
    assert.ok(lines[0].ms >= 100, `${lines[0].ms} ms`);
  },
  async "a file read by the line"(made) {
    const [got, lines] = await watch(made, async (f) => [await f.Read("data/hush.txt"), await f.ReadOne("data/hush.txt"), await f.ReadLate("data/hush.txt"), await f.Read("data/hush-none.txt")]);
    assert.deepEqual(got, [40_000, 1, true, 0]);
    const line = "fs=read folder=./data";
    assert.deepEqual(drawn(lines), [`${line} bytes=200000: ok`, `${line} bytes=65536: stopped`, `${line} bytes=65536: stopped`, `${line}: NotFound`]);
  },
  // What was written, not what would have been.
  async "a file that is saved"(made) {
    const [got, lines] = await watch(made, async (f) => [await f.Save("data/new.txt", "four"), await f.Save("data/none/new.txt", "four"), await f.Save("away.txt", "four"), await f.SaveMore("data/new.txt", "s"), await f.SaveMore("data/none/new.txt", "s")]);
    assert.deepEqual(got, [true, false, false, true, false]);
    const line = "fs=write folder=./data";
    assert.deepEqual(drawn(lines), [`${line} bytes=4: ok`, `${line}: NotFound`, "fs=write: Refused", `fs=append folder=./data bytes=1: ok`, `fs=append folder=./data: NotFound`]);
  },
  async "a statement"(made) {
    const [got, lines] = await watch(made, (f) => f.Statements());
    assert.equal(got, "1 1 2 2 2 true true");
    assert.deepEqual(drawn(lines), [
      "db=select table=pet rows=1: ok",
      "db=select table=pet rows=1: ok",
      "db=insert table=pet rows=2: ok",
      "db=update table=pet rows=2: ok",
      "db=delete table=pet rows=2: ok",
      "db=select table=owner rows=0: ok",
      "db=insert table=pet: Duplicate",
    ]);
  },
  async "a transaction in one that is undone"(made) {
    const [got, lines] = await watch(made, (f) => f.InOneUndone());
    assert.equal(got, false);
    assert.deepEqual(drawn(lines), ["db=transaction: undone", "  db=transaction: ok", "    db=update table=pet rows=1: ok"]);
  },
  // Given up on at any moment: what says it was saved was, what says it was undone wasn't, and
  // only what was stopped while it was being saved may be either.
  async "what was given up on"(made) {
    const [, lines] = await watch(made, async (f, lines, settled) => {
      const said = new Map();
      for (let id = 100; id < 340; id++) {
        const from = lines.length;
        await f.AddIn(id, BigInt(1 + (id % 3)), id % 2 === 0);
        // Its line comes when the database has answered, which takes a busy machine its time.
        for (let i = 0; i < 5000 && !lines.slice(from).some((l) => l.db === (id % 2 === 0 ? "insert" : "transaction")); i++) await new Promise((ok) => setTimeout(ok, 1));
        const last = lines.slice(from).findLast((l) => l.db !== "select");
        assert.ok(last, `nothing was said of ${id}`);
        said.set(id, last);
      }
      await settled();
      for (const [id, { db, ended }] of said) {
        const has = await f.Has(id);
        if (ended === "ok") assert.ok(has, `${db} ${id} is ok, and isn't there`);
        if (ended === "undone") assert.ok(!has, `${db} ${id} is undone, and is there`);
        if (db === "transaction") assert.notEqual(ended, "stopped", `${id} is there: ${has}`);
      }
      return true;
    });
    assert.ok(lines.length > 400);
  },
  // Whose each was, with agents inside agents, two at once and one that is given up on.
  async "what a call was made for"(made) {
    const look = [["Look", { url: at }]];
    const twice = [["LookTwice", { url: at }]];
    const [got, lines] = await watch(made, (f) => f.AskTwo(script([[["Helpers", { one: script([look, twice], { wait: 15 }), two: script([twice, look]) }]], look], { wait: 5 }), script([[["LookLate", { url: `${at}/never` }], ...look], twice])));
    assert.equal(got, true);
    // Which of two is first is nobody's business: each call as what it was made for, and so on
    // up, however many there were.
    const said = new Map(lines.map((l) => [l.n, l]));
    const up = (l) => (l === undefined ? [] : [l.llm ? "ask" : l.tool ?? "http", ...up(said.get(l.by))]);
    const count = {};
    for (const l of lines) {
      const way = up(l).reverse().join(" ");
      count[way] = (count[way] ?? 0) + 1;
    }
    assert.deepEqual(count, {
      ask: 6,
      "ask Helpers": 1,
      "ask Helpers ask": 6,
      "ask Helpers ask Look": 2,
      "ask Helpers ask Look http": 2,
      "ask Helpers ask LookTwice": 2,
      "ask Helpers ask LookTwice http": 4,
      "ask Look": 2,
      "ask Look http": 2,
      "ask LookLate": 1,
      "ask LookLate http": 1,
      "ask LookTwice": 1,
      "ask LookTwice http": 2,
    });
    // And each of its own: a tool that looks twice has two under it, and no question has a tool
    // another asked for.
    for (const l of lines.filter((l) => l.tool === "LookTwice")) assert.equal(lines.filter((x) => x.by === l.n).length, 2);
    const asks = lines.filter((l) => l.tool).map((l) => l.by);
    assert.equal(new Set(asks).size, 8);
    assert.equal(lines.find((l) => l.http && l.ended === "stopped").by, lines.find((l) => l.tool === "LookLate").n);
  },
  async "what was looked up to allow a call"(made) {
    const [got, lines] = await watch(made, (f) => f.AskFirst(script([[["Letter", {}]], [["Change", { url: `${at}/moved` }]]]), at));
    assert.equal(got, true);
    assert.deepEqual(drawn(lines), [`${asked}: tools`, "  tool=Letter changes=false: ok", `${asked}: tools`, `  ${http}`, "  tool=Change changes=true: ok", `    http=GET host=${here} status=200 to=${here}: ok`, `${asked}: answer`, http]);
  },
  // One that a limit stops says how often it was asked, and that nobody knows what it cost.
  async "an agent that is given up on"(made) {
    const [got, lines] = await watch(made, async (f) => [await f.AskLate(script([], { wait: 1500 }), 80n), await f.AskLate(script([[["Look", { url: `${at}/never` }]]]), 400n)]);
    assert.deepEqual(got, [true, true]);
    assert.deepEqual(drawn(lines), ["llm=default model=claude-demo tries=1 cost=null: stopped", `${asked}: tools`, "  tool=Look changes=false: stopped", `    http=GET host=${here}: stopped`]);
  },
  // What a host does with a line can go wrong later too.
  async "a host that sends them on"(made) {
    let lines = 0;
    const loose = [];
    const heard = (e) => loose.push(e);
    process.on("unhandledRejection", heard);
    const functions = await start(made, async () => {
      lines++;
      throw new Error("the collector is down");
    });
    assert.equal(await functions.Get(at), "200");
    await new Promise((ok) => setTimeout(ok, 50));
    process.off("unhandledRejection", heard);
    assert.deepEqual([lines, loose], [1, []]);
  },
  // The trail a crash leaves: the calls, each as the trace has it, and what the program said,
  // which sixty looks at a file don't push out.
  async "what led to a crash"(made) {
    const lines = [];
    const records = [];
    const functions = await start(made, (line) => lines.push(line), { log: (r) => records.push(r) });
    const panic = await functions.Falls("data/hush.txt", at).then(() => null, (e) => e);
    assert.match(panic.message, /after 200/);
    const { crumbs } = records.at(-1).cairn;
    assert.equal(crumbs.length, 50);
    assert.deepEqual(crumbs[0], { level: "INFO", event: "said first, of {path}", seq: crumbs[0].seq });
    assert.equal(crumbs.at(-2).event, "said last");
    const { n, at: when, ended, ...line } = lines.at(-1);
    assert.deepEqual(crumbs.at(-1), line);
    const { n: _, at: __, ...info } = lines[59];
    assert.deepEqual(crumbs[47], info);
    assert.deepEqual(info, { fs: "info", folder: "./data", ms: info.ms, ended: "ok" });
    assert.doesNotMatch(JSON.stringify(crumbs), /hush/);
  },
  // Of what is still out then, all that is known.
  async "what a crash broke off"(made) {
    const [, lines] = await watch(made, (f) => assert.rejects(f.FallsAsking(script([], { wait: 1000 }))));
    assert.deepEqual(drawn(lines), ["llm=default model=claude-demo tries=1 cost=null: stopped"]);
  },
  async "a price"(made) {
    for (const price of [{ in: 1 }, { in: 1, out: -1 }, { in: 1, out: 5, hush: 1 }, { in: "1", out: 5 }, { in: 1, out: 5, cacheRead: null }]) {
      await assert.rejects(start(made, () => {}, { llm: { default: { provider: "anthropic", model: "m", key: "SHOP_KEY", price } } }), /`price` that isn't dollars/, JSON.stringify(price));
    }
    await start(made, () => {}, { llm: { default: { provider: "anthropic", model: "m", key: "SHOP_KEY", price: { in: 1, out: 5, cacheRead: undefined } } } });
    // Said twice to the program itself, neither counts.
    const twice = spawnSync(process.execPath, [loader, "--grant", "Llm", "--model", "default=anthropic/m key SHOP_KEY price in=1,out=5 price in=2,out=5"], { encoding: "utf8", env: { ...process.env, SHOP_KEY: "sk_demo_hush_not_a_real_key" } });
    assert.match(twice.stderr, /`price` that isn't dollars/);
    assert.notEqual(twice.status, 0);
  },
};

// Every case, and what each that failed has to say.
const all = async (made) => {
  const names = Object.keys(CASES);
  const ended = await Promise.allSettled(names.map((name) => CASES[name](made)));
  return ended.flatMap((e, i) => (e.status === "rejected" ? [`${names[i]}: ${e.reason.message}`] : []));
};
const load = (file) => import(pathToFileURL(file));

// What each of these holds up, taken away: `[what, from, to]`, as the loader is shipped.
const DEFENCES = [
  ["a task's own `by`", /(id, owner, cancelled: false[^\n]*), by: from\.by \} \};/, "$1 } };"],
  ["`by` put back after a tool", /ctx\.by = by;\n/, ""],
  ["`by` put back after an agent", "[ctx.by, ctx.talk] = [at.by, at.above]", "ctx.talk = at.above"],
  ["what an answer asks for being its own", /if \(ctx\?\.talk\) ctx\.by = n;/, ""],
  ["the transaction one is in", ', nodes.get(id)?.told?.n);\nlet made;', ");\nlet made;"],
  ["a tool left behind", "toolsLeft(task.ctx);", ""],
  ["a transaction saying how it ended", /return void n\.told\?\.\("ok"\);/, "return;"],
  ["a statement's own word", /for \(let t = ctx\.tool; t; t = t\.above\) t\.over\("stopped"\);/, 'for (const [over] of CALLS) over("stopped");'],
  ["a stream's end", /const over = policy\.began\(said\);/, 'const over = policy.began(said); setTimeout(() => over("ok"), 20);'],
  ["a stream that breaks", 'httpClose(id, signal.aborted ? "stopped" : "Unreachable")', "httpClose(id)"],
  ["a stream that goes quiet", 'httpClose(id, "TimedOut")', "httpClose(id)"],
  ["what was saved, once it is", /if \(said\) said\.bytes = bytes\.length;\n\}\);\n\},\nappend/, "});\n},\nappend"],
  ["and what was added", /await put\(h, bytes\);\nif \(said\) said\.bytes = bytes\.length;/, "await put(h, bytes);"],
  ["a file read to its end", /if \(got === null\) over\?\.\("ok"\);/, ""],
  ["a file that isn't there", /over\(e\.name\);\nthrow e;\n\}\nif \(readers/, "throw e;\n}\nif (readers"],
  ["the web's hosts alone", "/^https?:$/.test(protocol)", "true"],
  ["a host's length", "host.slice(0, 260)", "host"],
  ["no name before a host", "const { protocol, host } = new URL(url);", "const { protocol, host: name, username } = new URL(url); const host = username + name;"],
  ["where a redirect went", /if \(said\) said\.to = [^\n]*/, ""],
  ["the status of a body that broke", "if (said) said.status = response.status;", ""],
  ["how often it was asked", "line.tries++;", ""],
  ["a cost nobody knows yet", "if (model.price) line.cost = null;", ""],
  ["a host's own failure", "?.then?.(undefined, () => {});", ";"],
  ["what a program said", "if (root.calls * 2 > TRAIL.length)", "if (false)"],
  ["calls on the trail", /crumb\(ctx\.root, \{ \.\.\.line, [^\n]*/, ""],
  ["names alone on the trail", "crumb(ctx.root, { ...line,", "crumb(ctx.root, { n, ...line,"],
  ["an error's name alone", 'e instanceof Error ? e.name : "Error"', 'e instanceof Error ? e.name + e.message : "Error"'],
];

let bad = 0;
if (!process.argv.includes("--defences")) {
  const wrong = await all(await load(loader));
  bad = wrong.length;
  for (const why of wrong) console.log(why);
} else {
  const text = readFileSync(loader, "utf8");
  // The first is the loader as it is, which has to pass.
  for (const [i, [what, from, to]] of [["nothing", "", ""], ...DEFENCES].entries()) {
    const without = text.replace(from, to);
    const file = join(dirname(loader), `without-${i}.mjs`);
    writeFileSync(file, without);
    const made = without === text && i > 0 ? null : await load(file).catch(() => null);
    const wrong = made === null ? [] : await all(made);
    rmSync(file);
    const right = (wrong.length === 0) === (i === 0);
    if (!right) bad++;
    console.log(`${right ? "" : "BAD "}without ${what}: ${made === null ? "the loader isn't as it was when this was written" : (wrong[0] ?? "nothing failed").replaceAll("\n", " ").slice(0, 110)}`);
  }
}
rmSync(scratch, { recursive: true, force: true });
server.closeAllConnections();
server.close();
if (bad === 0) console.log("ok");
process.exit(bad === 0 ? 0 : 1);
