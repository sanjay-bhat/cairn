// `Std.Db`'s host half: the processes that ask the database (decision 0123), and what stops a
// statement. `test-db.mjs` runs these. Each has a database in a file, asked through real
// processes, whatever the other tests use.
import * as childProcess from "node:child_process";
import * as fs from "node:fs";
import { syncBuiltinESMExports } from "node:module";
import { join } from "node:path";
import { again, said, sleep, ready, raw, program, read, write, test, same, yes, fails, live, ADD, NAMES, COUNT, n } from "./test-db-kit.mjs";

// Every process a test starts, and what it was started with.
const started = [];
const { spawn } = childProcess.default;
childProcess.default.spawn = (...given) => {
  const child = spawn(...given);
  if (given[1].includes("--input-type=module")) started.push({ child, given });
  return child;
};
syncBuiltinESMExports();
const alive = (pid) => {
  try {
    return process.kill(pid, 0);
  } catch {
    return false;
  }
};
const until = async (f, what, ms = 5_000) => {
  const from = performance.now();
  while (!f()) {
    if (performance.now() - from > ms) throw new Error(`waited ${ms} ms, and ${what}`);
    await sleep(5);
  }
  return performance.now() - from;
};

// Goes on for days: 2,000 rows joined to themselves twice.
const SLOW = read("select count(*) from pairs a, pairs b, pairs c where a.a + b.a + c.a < 0", "", "n:long");
// Sorts 8,000,000,000 rows, each with a text of 200 letters.
const GREEDY = read(`select a.a from pairs a, pairs b, pairs c order by a.a || '${"x".repeat(200)}', b.a`, "", "a:long");
const GREEDY_WRITE = write("insert into people (name) select 'n' || a.a from pairs a, pairs b, pairs c");
// Some 100,000 pairs: a few milliseconds.
const SHORT = read("select count(*) from pairs a, pairs b where a.a <= 50 and a.a + b.a < 0", "", "n:long");
// Refers to nobody, which is looked at when the transaction is saved.
const LATE = write("insert into late (person) values (99)");
const ALL = [ADD, COUNT, SLOW, GREEDY, GREEDY_WRITE, NAMES, SHORT, LATE];
const full = async () => {
  const root = await ready();
  raw(root, "with recursive c (x) as (select 1 union all select x + 1 from c where x < 2000) insert into pairs select x, x, null from c");
  return root;
};
const run = async (options) => {
  const db = program(ALL, { processes: true, seconds: 0.4, wait: 5_000, ...options });
  return [db, await db.open()];
};
const timed = async (f) => {
  const from = performance.now();
  await f();
  return performance.now() - from;
};
const adds = (db, on, name = "x") => db.execute(on, 0, `["${name}",null,null]`);
const kept = (root) => raw(root, "select count(*) c from people")[0].c;

test("a statement that runs too long is stopped, and the program goes on meanwhile and after", async () => {
  const [db, h] = await run({ root: await full() });
  let ticks = 0;
  const timer = setInterval(() => ticks++, 5);
  const took = await timed(() => fails(db.query(h, 2, "[]"), "TimedOut", "400"));
  clearInterval(timer);
  yes(took > 380 && took < 1_500, `it was stopped after ${took} ms`);
  yes(ticks > 30, `a timer due every 5 ms ran ${ticks} times`);
  await adds(db, h);
  same(await n(db, h, 1), 1);
  // Its limit is for each statement, not for all of them.
  for (let i = 0; i < 30; i++) {
    await n(db, h, 1);
    await sleep(20);
  }
  // With nothing to watch, the watch sleeps.
  await sleep(700);
  yes((await timed(() => fails(db.query(h, 2, "[]"), "TimedOut"))) < 1_500, "after a while with nothing to do, nobody watched");
});
test("a commit that is refused costs no process", async () => {
  const root = await full();
  const at = started.length;
  const [db, h] = await run({ root });
  const t = await db.begin(h);
  await adds(db, t);
  await db.execute(t, 7, "[]");
  await fails(db.commit(t), "BrokenReference");
  same([await n(db, h, 1), kept(root), started.length], [0, 0, at + 1]);
});
test("a transaction whose statement was stopped is undone, and nothing after it is saved by itself", async () => {
  const root = await full();
  const [db, h] = await run({ root });
  const t = await db.begin(h);
  await adds(db, t);
  const inner = await db.begin(t);
  await fails(db.query(inner, 2, "[]"), "TimedOut");
  for (const on of [inner]) await fails(adds(db, on), "Failed", /ended this transaction by itself/);
  await fails(db.commit(inner), "Failed", /ended this transaction by itself/);
  await fails(adds(db, t), "Failed", /ended this transaction by itself/);
  await fails(db.commit(t), "Failed", /ended this transaction by itself/);
  same(kept(root), 0);
  const next = await db.begin(h);
  await adds(db, next);
  await db.commit(next);
  same(kept(root), 1);
});
test("what a stopped statement wrote is undone, and the disk has its room back", async () => {
  const root = await full();
  const [db, h] = await run({ root, seconds: 30 });
  const size = (of) => fs.statSync(join(root, of), { throwIfNoEntry: false })?.size ?? 0;
  const before = size("app.db");
  // Stopped once it has written enough, however long this machine takes over it.
  const stop = new AbortController();
  const stopped = fails(db.execute(h, 4, "[]", stop.signal), "Busy");
  await until(() => size("app.db-wal") > 20_000_000, "it wrote too little", 25_000);
  stop.abort();
  await stopped;
  same(await n(db, h, 1), 0);
  same(size("app.db"), before);
  await adds(db, h);
  await adds(db, h);
  same(kept(root), 2);
  yes(size("app.db-wal") < 17_000_000, `${size("app.db-wal")} bytes are still kept beside it`);
});
test("a statement that sorts more than there is room for is stopped, and writes no file to do it", async () => {
  const [db, h] = await run({ root: await full(), seconds: 6, room: 100_000_000 });
  const took = await timed(() => fails(db.query(h, 3, "[]"), "TooLarge", "100000000"));
  yes(took < 15_000, `it was stopped after ${took} ms`);
  same(await n(db, h, 1), 0);
});
test("the largest answer there may be has room", async () => {
  const root = await ready();
  // Two bytes a letter in memory, which is the most there is, and sorted.
  raw(root, `with recursive c (x) as (select 1 union all select x + 1 from c where x < 100000) insert into people (name) select '${"é".repeat(300)}' from c`);
  const [db, h] = await run({ root, seconds: 30 });
  for (let i = 0; i < 2; i++) same(JSON.parse(await db.query(h, 5, "[]")).length, 100_000);
});
test("a cancelled task's statement is stopped, and one that is nearly done isn't", async () => {
  const [db, h] = await run({ root: await full(), seconds: 30 });
  const at = started.length;
  const stop = new AbortController();
  const slow = db.query(h, 2, "[]", stop.signal);
  await sleep(50);
  stop.abort();
  yes((await timed(() => fails(slow, "Busy"))) < 500, "it took too long to stop");
  same(await n(db, h, 1), 0);
  same(started.length, at + 1, "processes started in place of it");
  // Each is over long before anyone would stop it, so it costs no process.
  for (let i = 0; i < 20; i++) {
    const soon = new AbortController();
    const quick = db.query(h, 6, "[]", soon.signal);
    await sleep(0);
    soon.abort();
    await quick.catch(() => {});
  }
  same(started.length, at + 1, "processes started for 20 quick ones");
});
test("a transaction whose holder ends while a statement of it runs is undone", async () => {
  const root = await full();
  const [db, h] = await run({ root, seconds: 30 });
  const holder = new AbortController();
  const which = db.ticket();
  const done = db.hold(which, holder.signal);
  const t = await db.beginHeld(h, which);
  await adds(db, t);
  const slow = fails(db.query(t, 2, "[]"), "Refused", /isn't open/);
  const waits = fails(adds(db, t), "Refused", /isn't open/);
  const after = n(db, h, 1);
  await sleep(50);
  holder.abort();
  yes((await timed(async () => same(await after, 0))) < 1_000, "what came after it waited too long");
  await Promise.all([slow, waits, done]);
  same(kept(root), 0);
});
test("what is begun as its holder ends is undone with it", async () => {
  const root = await full();
  const [db, h] = await run({ root });
  for (let i = 0; i < 20; i++) {
    const holder = new AbortController();
    const which = db.ticket();
    db.hold(which, holder.signal);
    const t = await db.beginHeld(h, which);
    const inner = db.begin(t).catch(() => {});
    if (i % 2 === 0) await sleep(0);
    holder.abort();
    await inner;
    await adds(db, h);
  }
  same(kept(root), 20);
});
test("things asked of one `Db` at once are done in the order they were asked", async () => {
  const root = await full();
  const [db, h] = await run({ root });
  const t = await db.begin(h);
  const names = Array.from({ length: 50 }, (_, i) => `n${i}`);
  // The commit is asked for before any of them is answered, and waits for them all.
  await Promise.all([...names.map((name) => adds(db, t, name)), db.commit(t)]);
  same(JSON.parse(await db.query(h, 5, "[]")).map((r) => r.name), names);
});
test("runs of one program share their processes, and a slow statement of one is the others' business no more", async () => {
  const root = await full();
  const at = started.length;
  const of = {};
  const runs = await Promise.all(Array.from({ length: 20 }, () => run({ root, of, seconds: 1 })));
  same(started.length, at + 1, "processes for 20 runs");
  const [[slow, h], ...others] = runs;
  const stuck = fails(slow.query(h, 2, "[]"), "TimedOut");
  await sleep(20);
  const took = await timed(() => Promise.all(others.map(([db, on]) => n(db, on, 1))));
  yes(took < 800, `the others waited ${took} ms`);
  same(started.length, at + 2, "processes, once one was slow");
  await stuck;
  for (const [db] of runs) db.close();
  await until(() => started.slice(at).every(({ child }) => !alive(child.pid)), "a process is still there, with no run left");
});
test("four slow statements at once keep the next one waiting, and no longer than it waits for anything", async () => {
  const root = await full();
  const of = {};
  const at = started.length;
  const runs = await Promise.all(Array.from({ length: 5 }, () => run({ root, of, seconds: 2, wait: 700 })));
  const stuck = runs.slice(0, 4).map(([db, h]) => fails(db.query(h, 2, "[]"), "TimedOut"));
  await until(() => started.length === at + 4, "four processes weren't started");
  await sleep(150);
  const [last, h] = runs[4];
  const took = await timed(() => fails(n(last, h, 1), "Busy"));
  yes(took > 600 && took < 1_500, `it waited ${took} ms`);
  same(started.length, at + 4, "processes in all");
  await Promise.all(stuck);
  same(await n(last, h, 1), 0);
});
test("a transaction that waits for the lock leaves the processes to others", async () => {
  const root = await full();
  const of = {};
  const [[first, h], ...rest] = await Promise.all(Array.from({ length: 12 }, () => run({ root, of, seconds: 1 })));
  const t = await first.begin(h);
  await adds(first, t);
  const writers = rest.slice(0, 8).map(async ([db, on]) => {
    const mine = await db.begin(on);
    await adds(db, mine);
    await db.commit(mine);
  });
  await sleep(100);
  const took = await timed(() => Promise.all(rest.slice(8).map(([db, on]) => n(db, on, 1))));
  yes(took < 300, `those that read waited ${took} ms`);
  await first.commit(t);
  await Promise.all(writers);
  same(kept(root), 9);
});
test("a process ended by someone else costs what it was asked, and no more", async () => {
  const root = await full();
  const at = started.length;
  const [db, h] = await run({ root, seconds: 30 });
  await adds(db, h);
  started[at].child.kill("SIGKILL");
  await until(() => started.length === at + 2, "none was started in its place");
  same(await n(db, h, 1), 1);
  const t = await db.begin(h);
  await adds(db, t);
  const slow = fails(db.query(t, 2, "[]"), "Failed", /ended before it answered/);
  await sleep(50);
  started[at + 1].child.kill("SIGKILL");
  await slow;
  await fails(db.commit(t), "Failed", /ended this transaction by itself/);
  same(await n(db, h, 1), 1);
});
test("the processes are told nothing of the program's environment, and a signal to stop doesn't end them", async () => {
  const at = started.length;
  process.env.CAIRN_TEST_SECRET = "s3cret";
  const root = await full();
  const [db, h] = await run({ root });
  delete process.env.CAIRN_TEST_SECRET;
  const [, given, options] = started[at].given;
  same(Object.keys(options.env).filter((name) => !["ELECTRON_RUN_AS_NODE", "SystemRoot", "NODE_CHANNEL_FD", "NODE_CHANNEL_SERIALIZATION_MODE"].includes(name)), []);
  // Nor of its database, which anyone who lists the processes could read.
  yes(!given.join(" ").includes("app.db"), given.join(" "));
  if (process.platform === "win32") return;
  const t = await db.begin(h);
  await adds(db, t);
  for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) started[at].child.kill(signal);
  await sleep(50);
  await adds(db, t);
  await db.commit(t);
  same(kept(root), 2);
  same(started.length, at + 1, "processes");
});
test("a program that ends leaves no process, however it ends and whatever they were doing", async () => {
  const root = await full();
  for (const how of ["runs out", "exits", "is killed", "is killed, asking"]) {
    const child = again(["--child", "asks", root, how]);
    let out = "";
    child.stdout.on("data", (d) => (out += d));
    await until(() => /pid \d+/.test(out), `"${how}" said nothing but ${out}`, 15_000);
    const pid = Number(/pid (\d+)/.exec(out)[1]);
    const from = performance.now();
    if (how.startsWith("is killed")) child.kill("SIGKILL");
    if (child.exitCode === null && child.signalCode === null) await new Promise((end) => child.once("exit", end));
    yes(performance.now() - from < 3_000, `"${how}" took ${performance.now() - from} ms to end`);
    await until(() => !alive(pid), `the process of a program that ${how} is still there`);
    // What it had begun is undone.
    same(kept(root), 0, how);
  }
});
test("a program that has ended has all that it saved in the one file", async () => {
  for (const how of ["closes it", "leaves it open"]) {
    const root = await full();
    const { code, out } = await said(again(["--child", "saves", root, how]));
    // Looked at the moment it has ended, as `cairn run && cp data/shop.db ...` does.
    same([fs.readdirSync(root), code, out.trim()], [["app.db"], 0, "saved"], how);
    same(kept(root), 1);
  }
});
test("a program that may start no process is told what to add", async () => {
  const root = await full();
  const may = ["--permission", "--allow-fs-read=*", "--allow-fs-write=*"];
  const opens = async (flags) => (await said(again(["--child", "opens", root], flags))).out.trim();
  same(await opens(may), "Unavailable: Node was started with `--permission`, and asking the database takes a process of its own, with a thread that watches it: add `--allow-child-process --allow-worker`");
  same(await opens([...may, "--allow-child-process", "--allow-worker", "--no-warnings"]), "opened");
});
test("the watch covers a statement, and never the saving of what it wrote", async () => {
  const { dbEngine } = await engine();
  const root = await full();
  const did = [];
  const { DatabaseSync } = await import("node:sqlite");
  const driver = () =>
    class extends DatabaseSync {
      exec(sql) {
        did.push(sql);
        return super.exec(sql);
      }
    };
  const { db } = program(ALL, { root }).given;
  const c = await dbEngine({ file: "app.db", root, section: structuredClone(db.section), reads: false, driver }, { begin: () => did.push("watched"), end: () => did.push("not watched") });
  did.length = 0;
  c.ask("execute", 0, '["x",null,null]');
  same(did, ["begin immediate", "watched", "not watched", "commit"]);
  c.close();
});

const CHILD = {
  saves: async (root, how) => {
    const db = program(ALL, { processes: true, root });
    await adds(db, await db.open());
    // On a busy machine it may be a while before the process gets round to closing the file.
    const { pid } = started[0].child;
    if (process.platform !== "win32") {
      process.kill(pid, "SIGSTOP");
      spawn("/bin/sh", ["-c", `sleep 0.5; kill -CONT ${pid}`], { detached: true, stdio: "ignore" }).unref();
    }
    if (how === "closes it") db.close();
    live.clear();
    console.log("saved");
  },
  opens: async (root) => {
    try {
      await program(ALL, { processes: true, root }).open();
      console.log("opened");
    } catch (e) {
      console.log(`${e.name}: ${e.message}`);
    }
  },
  asks: async (root, how) => {
    const db = program(ALL, { processes: true, root, seconds: 30 });
    const h = await db.open();
    const t = await db.begin(h);
    await adds(db, t);
    if (how === "is killed, asking") db.query(t, 2, "[]").catch(() => {});
    await sleep(100);
    console.log(`pid ${started[0].child.pid}`);
    if (how === "exits") process.exit(0);
    // It mustn't close its database, which would end the process by itself.
    if (how.startsWith("is killed")) await new Promise(() => setInterval(() => {}, 1_000));
    // Nothing else keeps it: a connection that is open is no reason to go on.
    live.clear();
  },
};
const engine = async () => {
  const { pathToFileURL } = await import("node:url");
  const { FROM } = await import("./test-db-kit.mjs");
  return import(pathToFileURL(join(FROM, "db-engine.mjs")));
};
export { CHILD };
