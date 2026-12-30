// `Std.Db`'s host half: the processes that ask the database (decision 0123), and what stops a
// statement. `test-db.mjs` runs these. Each has a database in a file, asked through real
// processes, whatever the other tests use.
import * as childProcess from "node:child_process";
import * as fs from "node:fs";
import { syncBuiltinESMExports } from "node:module";
import * as sqlite from "node:sqlite";
import { join } from "node:path";
import { again, said, sleep, ready, raw, older, program, read, write, test, same, yes, fails, live, ADD, NAMES, COUNT, n, transaction, dbThere } from "./test-db-kit.mjs";

// Every process a test starts, and what it was started with.
const started = [];
const { spawn } = childProcess.default;
// What a test changes in the text a process is given, to try what is otherwise rare.
let changed = (text) => text;
// What it does with one that is about to start.
let born = () => {};
childProcess.default.spawn = (...given) => {
  const child = spawn(...given);
  const end = child.stdin?.end;
  if (end) child.stdin.end = (text) => end.call(child.stdin, changed(text));
  if (given[1].includes("--input-type=module")) {
    started.push({ child, given });
    born(child);
  }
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
// Half a second or more, whatever else is asked.
const LONG = read("select count(*) from pairs a, pairs b, pairs c where a.a <= 4 and a.a + b.a + c.a < 0", "", "n:long");
const ALL = [ADD, COUNT, SLOW, GREEDY, GREEDY_WRITE, NAMES, SHORT, LATE, LONG];
const full = async () => {
  const root = await ready();
  raw(root, "with recursive c (x) as (select 1 union all select x + 1 from c where x < 2000) insert into pairs select x, x, null from c");
  return root;
};
const run = async ({ statements = ALL, ...options }) => {
  const db = program(statements, { processes: true, seconds: options.of === undefined ? 0.4 : 1, wait: 5_000, ...options });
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
  // Windows' clock goes in steps of about 15 ms, so 26 of them are all there are. A program that
  // waited for the statement would have none.
  yes(ticks > took / 40, `a timer due every 5 ms ran ${ticks} times in ${took} ms`);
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
  const took = await timed(() => fails(db.query(h, 3, "[]"), "TooMuchMemory", "100000000"));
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
// The processes a test starts from here on, until `free`, end no statement before `go`, and none
// begun after `stay` before the next `go`. So one runs for as long as the test needs, on a machine
// of any speed.
const holding = (root) => {
  const sign = join(root, "go");
  const over = "const end = () => {";
  changed = (text) => {
    same(text.split(over).length, 2, "places where a process ends a statement");
    return text.replace(over, () => `${over} for (let i = 0; i < 5000 && !process.getBuiltinModule("node:fs").existsSync(${JSON.stringify(sign)}); i++) Atomics.wait(bell, 2, 0, 2);`);
  };
  return {
    go: () => fs.writeFileSync(sign, ""),
    stay: () => fs.rmSync(sign, { force: true }),
    free: () => {
      changed = (text) => text;
    },
  };
};
// A timer of Windows' is late by up to 15 milliseconds.
const exactly = async (ms) => {
  const until = performance.now() + ms;
  while (performance.now() < until) await new Promise(setImmediate);
};
// The program works something out, and hears nothing meanwhile.
const stall = (ms) => {
  const until = performance.now() + ms;
  while (performance.now() < until);
};
test("a write that was cancelled before it was over is never saved, though it had the time to be", async () => {
  const root = await full();
  const { go, stay, free } = holding(root);
  const [db, h] = await run({ root, seconds: 30 });
  free();
  const at = started.length;
  for (let i = 0; i < 15; i++) {
    const stop = new AbortController();
    stay();
    const asked = fails(db.execute(h, 0, `["n${i}",null,null]`, stop.signal), "Busy");
    await exactly(5);
    stop.abort();
    // Well within what it is given to end by itself.
    go();
    await asked;
    // The next isn't taken for the one that was cancelled.
    await adds(db, h, "kept");
  }
  same([await n(db, h, 1), kept(root), started.length], [15, 15, at]);
});
test("one cancelled as it gets a process is never asked", async () => {
  // Counted from where the one before it hears how many rows it has, which is as the process is
  // handed on: once its whole call is over, it is too late to be in between.
  let heard;
  const call = (what, signal, job) => {
    Object.defineProperty(what, "rows", { set: () => heard?.() });
    return job();
  };
  const [db, h] = await run({ root: await full(), seconds: 2, call });
  for (let hops = 0; hops < 14; hops++) {
    const stop = new AbortController();
    heard = async () => {
      heard = undefined;
      for (let i = 0; i < hops; i++) await null;
      stop.abort();
    };
    const before = db.query(h, 1, "[]");
    const took = await timed(() => fails(db.query(h, 2, "[]", stop.signal), "Busy"));
    yes(took < 1_000, `${hops} turns after the one before it, it ran for ${took} ms`);
    await before;
  }
});
test("a statement is stopped or saved, never both", async () => {
  const root = await full();
  const saved = (name) => raw(root, `select count(*) c from people where name = '${name}'`)[0].c;
  // Its end and the watch each wait here until the other is where the test wants it, whatever the
  // machine is busy with: `bell` gets a fourth number, which one of them sets for the other.
  const until = (what) => `for (let i = 0; i < 5000 && !(${what}); i++) Atomics.wait(bell, 2, 0, 2);`;
  const set = "Atomics.store(bell, 3, 1);";
  const isSet = until("Atomics.load(bell, 3) === 1");
  const pause = (ms) => `Atomics.wait(bell, 2, 0, ${ms});`;
  const [over, stop, kill] = ["const end = () => {", "const stop = (why) => {", 'process.kill(process.pid, "SIGKILL");'];
  const held = async (then, seconds, ...changes) => {
    changed = (text) =>
      [["new SharedArrayBuffer(12)", "new SharedArrayBuffer(16)"], ...changes].reduce((now, [from, to]) => {
        same(now.split(from).length, 2, `places where the process says ${from}`);
        return now.replace(from, () => to);
      }, text);
    try {
      // How long a statement may run says whose processes these are, so each has its own.
      const [db, h] = await run({ root, seconds });
      let at = null;
      for (let i = 0; i < 4; i++) {
        const name = `${then} ${i}`;
        const how = await db.execute(h, 0, `["${name}",null,null]`).then(() => "saved", (e) => (e.name === "TimedOut" ? "stopped" : e.message));
        same([how, saved(name)], [then, then === "saved" ? 1 : 0]);
        at ??= started.length;
      }
      if (then === "saved") same(started.length, at, "one that had stopped nothing was ended");
    } finally {
      changed = (text) => text;
    }
  };
  // It is over as the watch is about to say that it is stopped: it is saved, and nothing is ended.
  await held("saved", 0.06, [over, `${over} ${isSet} Atomics.store(bell, 3, 0);`], [stop, `${stop} ${set} ${until("Atomics.load(bell, 0) !== last")} ${pause(50)}`]);
  // The watch has said so, and it is over before it is ended: it is not saved.
  await held("stopped", 0.061, [over, `${over} ${until("Atomics.load(bell, 0) !== rung")} ${set}`], [kill, `${isSet} ${pause(250)} ${kill}`]);
});
test("two things asked of one process at once get neither's answer", async () => {
  const root = await full();
  const { db } = program(ALL, { root }).given;
  const line = await dbThere({ file: "app.db", root, section: db.section, reads: false, wait: 250, seconds: 10, room: 512_000_000 });
  const both = [["first", 1, "[]"], ["execute", 0, '["x",null,null]']].map((message) => line.ask(message));
  await Promise.all([fails(both[0], "Failed", /ended before/), fails(both[1], "Failed", /two things at once/)]);
  await line.ended;
  same(kept(root), 0);
});
test("a transaction goes on after one inside it gave up, and each hears of its own", async () => {
  // In a process, and in the program's own, as in `cairn test`: the two must do the same.
  for (const driver of [undefined, () => sqlite]) {
    const root = await full();
    const [db, h] = await run({ root, driver });
    // One inside it gives up, and so does one inside that.
    const gaveUp = (on) =>
      transaction(db, on, async (x) => {
        await adds(db, x, "undone");
        await transaction(db, x, async (y) => (await adds(db, y, "undone"), false));
        return false;
      });
    const wanted = [];
    for (let i = 0; i < 25; i++) {
      // Saved at once after it, and after one thing more.
      await transaction(db, h, async (t) => (await adds(db, t, `a${i}`), await gaveUp(t), true));
      await transaction(db, h, async (t) => (await gaveUp(t), same(await adds(db, t, `b${i}`), 1n), true));
      wanted.push(`a${i}`, `b${i}`);
      // What can't be saved is said to be so, and never the answer before it.
      await fails(transaction(db, h, async (t) => (await gaveUp(t), same(await db.execute(t, 7, "[]"), 1n), true)), "BrokenReference");
      same(await n(db, h, 1), wanted.length);
    }
    same(raw(root, "select name from people order by id").map((r) => r.name), wanted);
  }
});
test("one that is ending is waited for by the one it is in, whoever ends that", async () => {
  const root = await full();
  const at = started.length;
  const [db, h] = await run({ root, seconds: 30 });
  for (let i = 0; i < 20; i++) {
    let asked;
    await transaction(db, h, async (t, outer) => {
      await adds(db, t, "undone");
      await transaction(db, t, async (u) => {
        // Both end while a statement of the inner one runs, one after the other.
        asked = db.query(u, 6, "[]").catch(() => {});
        await sleep(0);
        if (i % 4 === 0) outer.abort();
        return false;
      });
      return false;
    });
    await asked;
    await adds(db, h, `n${i}`);
    same([await n(db, h, 1), JSON.parse(await db.first(h, 5, "[]")).name], [i + 1, "n0"]);
  }
  same(started.length, at + 1, "processes");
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
test("a database is opened again after its processes were let go", async () => {
  const root = await full();
  const of = {};
  for (let i = 0; i < 3; i++) {
    const [db, h] = await run({ root, of });
    await adds(db, h);
    same(await n(db, h, 1), i + 1, `run ${i}`);
    db.close();
    // Longer than they are kept for.
    if (i < 2) await sleep(1_200);
  }
  // One that is told to close is over at once, and counts as one no more. Four that did would
  // leave no room for another.
  const { db } = program(ALL, { root }).given;
  const line = await dbThere({ file: "app.db", root, section: db.section, reads: false, wait: 250, seconds: 10, room: 512_000_000 });
  line.end();
  same(await Promise.race([line.ended.then(() => "over"), sleep(1_000)]), "over");
});
test("runs that end with a transaction open are undone, and cost nobody a process", async () => {
  const root = await full();
  const of = {};
  const at = started.length;
  const [last, h] = await run({ root, of });
  for (let i = 0; i < 8; i++) {
    const [db, on] = await run({ root, of });
    const t = await db.begin(on);
    await adds(db, t);
    await adds(db, await db.begin(t));
    db.close();
    same(await n(last, h, 1), 0, `after ${i + 1}`);
    await adds(last, h);
    raw(root, "delete from people");
  }
  // One more, at most, if one was slow to be undone. Not one for each of them.
  yes(started.length - at < 4, `${started.length - at} processes`);
});
test("opening a database waits for nobody who uses it", async () => {
  const root = await full();
  const of = {};
  const reads = { root, of, grant: "Db.Read", statements: [NAMES, COUNT] };
  const busy = await Promise.all(Array.from({ length: 4 }, () => run(reads)));
  const held = await Promise.all(busy.map(([db, h]) => db.begin(h)));
  let last;
  const took = await timed(async () => (last = await run({ ...reads, wait: 400 })));
  yes(took < 200, `it took ${took} ms to open`);
  // What it asks waits as long as anything does, and is told so.
  await fails(n(...last, 1), "Busy");
  await Promise.all(busy.map(([db], i) => db.commit(held[i])));
  same(await n(...last, 1), 0);
});
test("what a stopped write left is put right at once, for a program that may only read", async () => {
  // Without a WAL: there a write that wasn't finished is in nobody's way.
  const root = older(await full());
  const of = {};
  const runs = await Promise.all([run({ root, of, seconds: 1 }), run({ root, of, seconds: 1 })]);
  // Two processes, of which one has nothing to do.
  const at = started.length;
  const [[db, h], [other, beside]] = runs;
  const t = await db.begin(h);
  await n(other, beside, 1);
  await db.commit(t);
  same(started.length, at + 1, "a second process");
  const [reader, on] = await run({ root, grant: "Db.Read", statements: [NAMES, COUNT] });
  await fails(db.execute(h, 4, "[]"), "TimedOut");
  const from = performance.now();
  for (;;) {
    const got = await n(reader, on, 1).catch((e) => e.message);
    if (got === 0) break;
    yes(performance.now() - from < 4_000, `four seconds after, it gave: ${got}`);
    await sleep(20);
  }
});
test("four slow statements at once keep the next one waiting, and no longer than it waits for anything", async () => {
  const root = await full();
  const of = {};
  const at = started.length;
  // The four have all the time they need: processes start one after another, and a busy machine
  // takes a second for each.
  const runs = await Promise.all(Array.from({ length: 4 }, () => run({ root, of, seconds: 5, wait: 30_000 })));
  const [last, h] = await run({ root, of, seconds: 5, wait: 700 });
  const stuck = runs.map(([db, h]) => fails(db.query(h, 2, "[]"), "TimedOut"));
  await until(() => started.length === at + 4, "four processes weren't started");
  await sleep(150);
  const took = await timed(() => fails(n(last, h, 1), "Busy"));
  yes(took > 600 && took < 2_500, `it waited ${took} ms`);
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
test("whether a transaction was saved isn't known where its process went as it was", async () => {
  if (process.platform === "win32") return;
  const at = started.length;
  const ends = [];
  const [db, h] = await run({ root: await full(), seconds: 30, began: () => Object.assign((how) => ends.push(how), { n: 1 }) });
  const holder = new AbortController();
  const which = db.ticket();
  db.hold(which, holder.signal);
  const t = await db.beginHeld(h, which, holder.signal);
  await adds(db, t);
  // It has been asked, and will never answer.
  started[at].child.kill("SIGSTOP");
  const saving = fails(db.commit(t), "Failed", /ended before it answered/);
  await sleep(50);
  started[at].child.kill("SIGKILL");
  await saving;
  holder.abort();
  same(ends[0], "stopped");
  // One that ended before it was asked to save was undone, and that is known.
  ends.length = 0;
  await transaction(db, h, async (t) => {
    await adds(db, t);
    started.at(-1).child.kill("SIGKILL");
    await sleep(100);
    return true;
  }).then(() => yes(false, "it was saved"), (e) => same(e.name, "Failed"));
  same(ends[0], "undone");
});
test("one that is on its way out is handed to nobody", async () => {
  const root = await full();
  const { go, stay, free } = holding(root);
  const of = {};
  const [b, hb] = await run({ root, of, seconds: 30 });
  for (let i = 0; i < 4; i++) {
    // A run ends as the answer to its statement is on its way, which costs the next run nothing.
    const [a, ha] = await run({ root, of, seconds: 30 });
    stay();
    adds(a, ha, "a").catch(() => {});
    await exactly(5);
    go();
    stall(120);
    a.close();
    same(await adds(b, hb, "b"), 1n);
  }
  free();
  same(raw(root, "select count(*) c from people where name = 'b'")[0].c, 4);
});
test("nor is one that was ended from outside, between the end of its channel and its own", async () => {
  const at = started.length;
  const [db, h] = await run({ root: await full(), seconds: 30 });
  await adds(db, h);
  const { child } = started[at];
  const next = new Promise((resolve) => child.once("disconnect", () => resolve(n(db, h, 1))));
  child.kill("SIGKILL");
  // A program with nothing left to do would close it before that.
  await sleep(200);
  same(await next, 1);
});
test("a transaction on one that was ended is over, whatever the last answer was", async () => {
  const root = await full();
  const { go, free } = holding(root);
  const [db, h] = await run({ root, seconds: 30 });
  free();
  const t = await db.begin(h);
  // The answer has come when the time it was given to end by itself is over, and nobody has
  // read it: the thread was busy.
  const stop = new AbortController();
  const asked = db.execute(t, 0, '["x",null,null]', stop.signal);
  await exactly(1);
  stop.abort();
  await exactly(5);
  go();
  stall(150);
  same(await asked, 1n);
  yes((await timed(() => fails(db.commit(t), "Failed", /ended this transaction by itself/))) < 1_000, "it tried for a long while to save it");
  same(kept(root), 0);
});
test("a process that is ended as soon as it starts isn't started for ever", async () => {
  const [db, h] = await run({ root: await full(), seconds: 30 });
  await adds(db, h);
  const at = started.length;
  // As a system does that is short of memory.
  born = (child) => child.once("message", () => child.kill("SIGKILL"));
  started.at(-1).child.kill("SIGKILL");
  await sleep(1_500);
  born = () => {};
  same(started.length, at + 1, "processes");
  same(await n(db, h, 1), 1);
});
test("one the system can't end holds up nobody for ever", async () => {
  const root = await full();
  const [db, h] = await run({ root, seconds: 30 });
  const { child } = started.at(-1);
  const { kill } = child;
  child.kill = () => true;
  try {
    const stop = new AbortController();
    const slow = fails(db.query(h, 2, "[]", stop.signal), "Busy");
    await sleep(20);
    stop.abort();
    const took = await timed(() => slow);
    yes(took < 8_000, `whoever asked was told after ${took} ms`);
    same(await n(db, h, 1), 0);
  } finally {
    kill.call(child, "SIGKILL");
  }
  // Nor the end of the program, which has another to close.
  const from = performance.now();
  same((await said(again(["--child", "has one that hangs", await full()]))).out.trim(), "the other has closed it");
  yes(performance.now() - from < 16_000, `the program ended after ${performance.now() - from} ms`);
});
test("a program with no file left to open goes on, and asks again once it has", async () => {
  if (process.platform === "win32") return;
  const { code, out } = await said(again(["--child", "opens all it may", await full()], [], 150));
  same([code, out.trim().split("\n")], [0, ["Unavailable: the process that asks the database didn't start", "1"]]);
});
test("what was saved is in the one file, though a program that may only read goes on", async () => {
  const { dbEngine } = await engine();
  const root = await full();
  const reader = new sqlite.DatabaseSync(join(root, "app.db"), { readOnly: true });
  try {
    same(reader.prepare("select count(*) c from people").get().c, 0);
    const { db } = program(ALL, { root }).given;
    const c = await dbEngine({ file: "app.db", root, section: structuredClone(db.section), reads: false, driver: () => sqlite });
    await c.ask("execute", 0, '["x",null,null]');
    await c.ask("begin", 1);
    await c.ask("execute", 0, '["never saved",null,null]');
    c.close();
    fs.mkdirSync(join(root, "copy"));
    fs.copyFileSync(join(root, "app.db"), join(root, "copy", "app.db"));
    same(kept(join(root, "copy")), 1);
  } finally {
    reader.close();
  }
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
  // Four of them at the end, and each may be the last.
  const root = await full();
  const { code, out } = await said(again(["--child", "saves by four", root]));
  same([fs.readdirSync(root), code, out.trim()], [["app.db"], 0, "4 processes, ending 1 at a time"], "four at once");
  same(kept(root), 4);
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
  await c.ask("execute", 0, '["x",null,null]');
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
  "saves by four": async (root) => {
    const runs = await Promise.all(Array.from({ length: 4 }, () => run({ root, of: CHILD, seconds: 30, wait: 30_000 })));
    // Four who ask at once need four, and then none of them has anything to do.
    await Promise.all(runs.map(([db, h]) => db.query(h, 8, "[]")));
    await Promise.all(runs.map(([db, h]) => adds(db, h)));
    live.clear();
    // Two that close it at the same moment may leave files behind, and rarely do.
    let ending = 0;
    let most = 0;
    for (const { child } of started) {
      const { disconnect } = child;
      child.disconnect = () => {
        most = Math.max(most, ++ending);
        child.once("exit", () => ending--);
        disconnect.call(child);
      };
    }
    process.on("exit", () => console.log(`${started.length} processes, ending ${most} at a time`));
  },
  "has one that hangs": async (root) => {
    const closes = 'process.on("disconnect", () => {';
    changed = (text) => (yes(text.includes(closes)), text.replace(closes, `${closes} Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 20_000);`));
    await run({ root });
    changed = (text) => text;
    started[0].child.kill = () => true;
    await run({ root });
    started[1].child.once("exit", () => console.log("the other has closed it"));
    live.clear();
  },
  "opens all it may": async (root) => {
    const [db, h] = await run({ root });
    await adds(db, h);
    const all = [];
    try {
      for (;;) all.push(fs.openSync("/dev/null"));
    } catch {}
    started[0].child.kill("SIGKILL");
    await sleep(100);
    await n(db, h, 1).catch((e) => console.log(`${e.name}: ${e.message}`));
    for (const f of all) fs.closeSync(f);
    console.log(await n(db, h, 1));
    db.close();
    live.clear();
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
