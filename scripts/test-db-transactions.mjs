// `Std.Db`'s host half: transactions, locks and migrations. `test-db.mjs` runs these.
import * as fs from "node:fs";
import { syncBuiltinESMExports } from "node:module";
import { join } from "node:path";
import { Raw, again, said, sleep, FILES, hashed, read, write, folder, open, ready, raw, older, unlocked, program, opened, test, same, yes, fails, ADD, NAMES, COUNT, n, transaction, migrate, plan } from "./test-db-kit.mjs";

// ---- Transactions ----

test("a transaction is saved, or undone, and one inside it by itself", async () => {
  const root = await ready();
  const [db, h] = await opened([ADD, COUNT], { root });
  const add = (on) => db.execute(on, 0, '["x",null,null]');
  const t = await db.begin(h);
  await add(t);
  same([await n(db, t, 1), raw(root, "select count(*) c from people")[0].c], [1, 0]);
  const inner = await db.begin(t);
  await add(inner);
  const third = await db.begin(inner);
  await add(third);
  await db.commit(third);
  same(await n(db, inner, 1), 3);
  await db.rollback(inner);
  same(await n(db, t, 1), 1);
  const kept = await db.begin(t);
  await add(kept);
  await db.commit(kept);
  await db.commit(t);
  same([await n(db, h, 1), raw(root, "select count(*) c from people")[0].c], [2, 2]);
  const lost = await db.begin(h);
  await add(lost);
  await db.rollback(lost);
  same(await n(db, h, 1), 2);
});
test("what was begun on a ticket is undone when its holder ends, whatever is open", async () => {
  const root = await ready();
  const [db, h] = await opened([ADD, COUNT], { root });
  const add = (on) => db.execute(on, 0, '["x",null,null]');
  const kept = () => raw(root, "select count(*) c from people")[0].c;
  const held = () => {
    const stop = new AbortController();
    const which = db.ticket();
    return { stop: () => stop.abort(), which, done: db.hold(which, stop.signal) };
  };
  // Saved: ending afterwards changes nothing.
  const a = held();
  const t = await db.beginHeld(h, a.which);
  await add(t);
  await db.commit(t);
  a.stop();
  await a.done;
  same([kept(), await n(db, h, 1)], [1, 1]);
  // Not saved, with two more open inside it, all undone in the same turn.
  const b = held();
  const outer = await db.beginHeld(h, b.which);
  await add(outer);
  const inner = held();
  const second = await db.beginHeld(outer, inner.which);
  await add(second);
  await add(await db.beginHeld(second, held().which));
  const after = db.execute(h, 0, '["after",null,null]');
  b.stop();
  await after;
  same(kept(), 2);
  for (const id of [outer, second]) await fails(add(id), "Refused", /isn't open/);
  inner.stop();
  same(await n(db, h, 1), 2);
  // Inside one that goes on: undone alone.
  const c = held();
  const whole = await db.beginHeld(h, c.which);
  const part = held();
  await add(await db.beginHeld(whole, part.which));
  part.stop();
  await add(whole);
  await db.commit(whole);
  same(kept(), 3);
  // Ended while it waited for its turn, and in the turn it got it: nothing is left open.
  const d = held();
  const open1 = await db.beginHeld(h, d.which);
  const e = held();
  const late = db.beginHeld(h, e.which);
  e.stop();
  d.stop();
  await fails(late, "Busy");
  const f = held();
  const now = db.beginHeld(h, f.which);
  f.stop();
  await fails(now, "Busy");
  await add(h);
  same(kept(), 4);
  // A ticket is for one transaction, by whoever holds it.
  const g = held();
  const one = await db.beginHeld(h, g.which);
  await fails(db.beginHeld(one, g.which), "Refused", /ticket/);
  await fails(db.beginHeld(one, 9999), "Refused", /ticket/);
  await db.commit(one);
  yes(open1 !== one, "two transactions of one number");
});
test("a commit that waits for a reader is given up when nobody wants it", async () => {
  const root = older(await ready());
  const [db, h] = await opened([ADD, COUNT], { root, wait: 10_000 });
  const reader = raw(root);
  reader.exec("begin");
  reader.prepare("select count(*) from people").get();
  let saved;
  const from = performance.now();
  await transaction(db, h, async (t, holder) => {
    await db.execute(t, 0, '["x",null,null]');
    saved = db.commit(t).then(() => "saved", (e) => e.name);
    await sleep(60);
    holder.abort();
    return false;
  });
  same(await saved, "Busy");
  yes(performance.now() - from < 2_000, "it was tried until its time was over");
  reader.exec("commit");
  reader.close();
  same(await n(db, h, 1), 0);
});
test("one inside another is kept or undone as its commit said, whenever its holder ends", async () => {
  const root = await ready();
  const [db, h] = await opened([ADD, COUNT], { root });
  const said = [];
  for (let hops = 0; hops < 12; hops++) {
    await transaction(db, h, async (t) => {
      await transaction(db, t, async (u, holder) => {
        await db.execute(u, 0, '["x",null,null]');
        const saved = db.commit(u).then(() => 1, () => 0);
        for (let i = 0; i < hops; i++) await null;
        holder.abort();
        said.push(await saved);
        return false;
      });
      return true;
    });
    same(await n(db, h, 1), said.reduce((a, b) => a + b), `${hops} turns after it was asked to be saved`);
  }
  yes(said.includes(0) && said.includes(1), `it was never in time, or always: ${said}`);
});
test("a statement beside a transaction waits for it, and never joins it", async () => {
  const root = await ready();
  const [db, h] = await opened([ADD, COUNT], { root, wait: 5000 });
  const t = await db.begin(h);
  await db.execute(t, 0, '["inside",null,null]');
  // The lock holds up nobody who only reads, on a connection of its own: its turn does.
  let done = false;
  const read = n(db, h, 1).then((rows) => ((done = true), rows));
  const beside = db.execute(h, 0, '["beside",null,null]').then(() => (done = true));
  const second = db.begin(h);
  await Promise.race([read, beside, sleep(1_000)]);
  same(done, false, "a statement beside it was done");
  await db.rollback(t);
  same(await read, 0);
  await beside;
  const s = await second;
  same(raw(root, "select name from people"), [{ name: "beside" }]);
  await db.commit(s);
});
test("a wait that is over is Busy, and the thread was free meanwhile", async () => {
  const [db, h] = await opened([ADD, COUNT], { wait: 200 });
  const t = await db.begin(h);
  const inner = await db.begin(t);
  let ticks = 0;
  const timer = setInterval(() => ticks++, 5);
  const from = performance.now();
  await Promise.all([fails(db.query(h, 1, "[]"), "Busy", ""), fails(db.begin(h), "Busy", ""), fails(db.execute(t, 0, '["x",null,null]'), "Busy", "")]);
  const took = performance.now() - from;
  clearInterval(timer);
  yes(took >= 190 && took < 2000 && ticks >= 5, `it took ${took} ms, with ${ticks} ticks`);
  await db.rollback(inner);
  same(await n(db, t, 1), 0);
  await db.rollback(t);
});
test("those that wait go in the order they came", async () => {
  const [db, h] = await opened([ADD, NAMES], { wait: 5000 });
  const t = await db.begin(h);
  const all = [];
  for (let i = 0; i < 20; i++) {
    all.push(i % 4 === 0 ? db.begin(h).then(async (x) => (await db.execute(x, 0, `["${i}",null,null]`), await sleep(1), await db.commit(x))) : db.execute(h, 0, `["${i}",null,null]`));
  }
  await db.commit(t);
  await Promise.all(all);
  same(JSON.parse(await db.query(h, 1, "[]")).map((r) => +r.name), Array.from({ length: 20 }, (_, i) => i));
});
test("a `Db` that is closed, wrong, or another program's is refused", async () => {
  const root = await ready();
  const [db, h] = await opened([ADD, COUNT], { root });
  const [other, theirs] = await opened([ADD, COUNT], { root });
  yes(h !== theirs && Number.isInteger(h) && h > 0 && h < 2 ** 31, `${h} and ${theirs}`);
  const t = await db.begin(h);
  await db.commit(t);
  for (const bad of [t, theirs, 0, 1, h + 1, -1, `${h}`, undefined, null, h + 2 ** 32]) {
    for (const f of [() => db.query(bad, 1, "[]"), () => db.first(bad, 1, "[]"), () => db.execute(bad, 0, '["x",null,null]'), () => db.begin(bad), () => db.commit(bad), () => db.rollback(bad)]) await fails(f, "Refused", /isn't open/, `${bad}`);
  }
  other.close();
});
test("a transaction ended out of order is refused, and stays as it was", async () => {
  const [db, h] = await opened([ADD, COUNT]);
  await fails(db.commit(h), "Refused", /isn't a transaction/);
  await fails(db.rollback(h), "Refused", /isn't a transaction/);
  const t = await db.begin(h);
  const inner = await db.begin(t);
  await db.execute(inner, 0, '["x",null,null]');
  await fails(db.commit(t), "Refused", /still open/);
  await fails(db.rollback(t), "Refused", /still open/);
  await db.commit(inner);
  await fails(db.commit(inner), "Refused", /isn't open/);
  await db.commit(t);
  same(await n(db, h, 1), 1);
});
test("a transaction the database ended itself saves nothing after", async () => {
  const root = await ready();
  const [db, h] = await opened([ADD, write("insert or rollback into people (name, email) values ('y', 'taken')"), COUNT], { root });
  await db.execute(h, 0, '["a","taken",1]');
  const t = await db.begin(h);
  const inner = await db.begin(t);
  await db.execute(inner, 0, '["b",null,1]');
  await fails(db.execute(inner, 1, "[]"), "Duplicate", "people.email");
  // Without its transaction, this would be saved by itself, whatever the program did next.
  await fails(db.execute(inner, 0, '["c",null,1]'), "Failed", /ended this transaction/);
  await fails(db.begin(inner), "Failed", /ended this transaction/);
  await db.rollback(inner);
  await fails(db.query(t, 2, "[]"), "Failed", /ended this transaction/);
  await fails(db.commit(t), "Failed", /ended this transaction/);
  same(raw(root, "select name from people"), [{ name: "a" }]);
  same(await n(db, h, 2), 1);
});
test("a commit that is refused undoes the transaction and ends it", async () => {
  const root = await ready();
  const [db, h] = await opened([write("insert into late (person) values (99)"), read("select count(*) from late", "", "n:long")], { root });
  const t = await db.begin(h);
  await db.execute(t, 0, "[]");
  await fails(db.commit(t), "BrokenReference", "");
  same(await n(db, h, 1), 0);
  await fails(db.commit(t), "Refused", /isn't open/);
});
test("a task cancelled while it waits runs nothing, and leaves no transaction behind", async () => {
  const root = await ready();
  const [db, h] = await opened([ADD, COUNT], { root, wait: 5000 });
  const t = await db.begin(h);
  const stop = new AbortController();
  const waiting = [db.execute(h, 0, '["x",null,null]', stop.signal), db.begin(h, stop.signal), db.query(h, 1, "[]", stop.signal), db.first(h, 1, "[]", stop.signal)].map((p) => p.catch((e) => e.name));
  await sleep(5);
  const from = performance.now();
  stop.abort();
  await Promise.all(waiting);
  yes(performance.now() - from < 100, "it kept waiting");
  await db.commit(t);
  // Cancelled between the transaction beginning and its task being told its number.
  const late = new AbortController();
  const begun = db.begin(h, late.signal);
  begun.then(() => late.abort());
  await begun;
  await sleep(1);
  same(await n(db, h, 1), 0);
  // One that is in use is its task's to end.
  const used = new AbortController();
  const mine = await db.begin(h, used.signal);
  await db.execute(mine, 0, '["x",null,null]');
  used.abort();
  await db.commit(mine);
  same(await n(db, h, 1), 1);
});
test("a `begin` cancelled at any moment leaves nothing open", async () => {
  const root = await ready();
  const [db, h] = await opened([ADD, COUNT], { root, wait: 200 });
  for (const inside of [false, true]) {
    for (let ticks = 0; ticks < 12; ticks++) {
      const outer = inside ? await db.begin(h) : h;
      const stop = new AbortController();
      const begun = db.begin(outer, stop.signal).catch((e) => e.name);
      for (let i = 0; i < ticks; i++) await null;
      stop.abort();
      await begun;
      same(await n(db, outer, 1), 0, `${ticks} ticks`);
      if (inside) await db.commit(outer);
    }
  }
  // One that waited its turn, cancelled as it gets it.
  for (let ticks = 0; ticks < 12; ticks++) {
    const t = await db.begin(h);
    const stop = new AbortController();
    const waiting = db.begin(h, stop.signal).catch((e) => e.name);
    await sleep(1);
    const ended = db.rollback(t);
    for (let i = 0; i < ticks; i++) await null;
    stop.abort();
    await Promise.all([waiting, ended]);
    same(await n(db, h, 1), 0, `${ticks} ticks after a wait`);
  }
});
test("what is asked of one `Db` is done in the order it was asked, though somebody else is saving", async () => {
  const root = await ready();
  const [db, h] = await opened([ADD, COUNT, NAMES], { root, wait: 30_000 });
  const wanted = [];
  for (let i = 0; i < 10; i++) {
    const other = new Raw(join(root, "app.db"));
    other.exec("begin immediate");
    const saved = sleep(5 + 5 * i).then(() => (other.exec("commit"), other.close()));
    const names = ["a", "b", "c", "d", "e", "f"].map((name) => `${name}${i}`);
    wanted.push(...names);
    const all = names.map((name) => db.execute(h, 0, `["${name}",null,null]`));
    same(await n(db, h, 1), wanted.length);
    await Promise.all([saved, ...all]);
  }
  same(raw(root, "select name from people order by id").map((r) => r.name), wanted);
});
test("those that wait have their turns one after another, and none is forgotten", async () => {
  const root = await ready();
  const [db, h] = await opened([ADD, COUNT], { root, wait: 60_000 });
  const one = async (i) => {
    // Some begin a transaction, some ask, and some give up while they wait.
    if (i % 3 === 0) return db.execute(h, 0, `["s${i}",null,null]`);
    if (i % 3 === 1) {
      const stop = new AbortController();
      const asked = db.query(h, 1, "[]", stop.signal).catch(() => {});
      if (i % 2) stop.abort();
      return asked;
    }
    const t = await db.begin(h);
    await db.execute(t, 0, `["t${i}",null,null]`);
    return i % 2 ? db.commit(t) : db.rollback(t);
  };
  const first = performance.now();
  await Promise.all(Array.from({ length: 300 }, (_, i) => one(i)));
  // One that nobody wakes runs when its patience is over, a minute on.
  yes(performance.now() - first < 40_000, `${Math.round(performance.now() - first)} ms`);
  same(await n(db, h, 1), 150);
  // All at once they take no longer than one after another. Waking all of them each time took
  // fifty times as long.
  const alone = performance.now();
  for (let i = 0; i < 4000; i++) await db.rollback(await db.begin(h));
  const from = performance.now();
  await Promise.all(Array.from({ length: 4000 }, () => db.begin(h).then((t) => db.rollback(t))));
  yes(performance.now() - from < 500 + 3 * (from - alone), `${Math.round(performance.now() - from)} ms, and ${Math.round(from - alone)} one after another`);
  // Those who wait inside a transaction that is over are told at once.
  const t = await db.begin(h);
  const inner = await db.begin(t);
  const waits = [db.query(t, 1, "[]"), db.query(t, 1, "[]")].map((p) => p.then(() => "ran", (e) => e.name));
  await sleep(1);
  const asked = performance.now();
  const done = db.rollback(inner).then(() => db.rollback(t));
  await Promise.all([done, ...waits]);
  yes(performance.now() - asked < 100, "they waited on");
});
test("when the run ends everything is undone and closed, and nothing waits on", async () => {
  const root = await ready();
  const [db, h] = await opened([ADD, COUNT], { root, wait: 60_000 });
  await db.execute(h, 0, '["kept",null,null]');
  const t = await db.begin(h);
  await db.execute(t, 0, '["undone",null,null]');
  const waiting = db.query(h, 1, "[]");
  await sleep(5);
  db.close();
  db.close();
  await fails(waiting, "Refused");
  await fails(db.query(t, 1, "[]"), "Refused");
  await fails(db.open(), "Refused", /run is over/);
  await unlocked(root);
  same(raw(root, "select name from people"), [{ name: "kept" }]);
  // Closed while it was being opened.
  const early = program([NAMES], { root });
  const opening = early.open();
  early.close();
  await fails(opening, "Refused", /run is over/);
  await unlocked(root);
});

// ---- Locks ----

test("nobody who reads holds up one who saves, however long they read", async () => {
  const root = await ready();
  same(raw(root, "select * from pragma_journal_mode"), [{ journal_mode: "wal" }]);
  // Nobody has it open: it is one file.
  same(fs.readdirSync(root), ["app.db"]);
  const [db, h] = await opened([ADD, COUNT], { root, wait: 200 });
  const reader = raw(root);
  reader.exec("begin");
  const seen = () => reader.prepare("select count(*) c from people").get().c;
  same(seen(), 0);
  same(await db.execute(h, 0, '["x",null,null]'), 1n);
  const t = await db.begin(h);
  await db.execute(t, 0, '["y",null,null]');
  await db.commit(t);
  // What they read is as it was when they began.
  same([seen(), await n(db, h, 1)], [0, 2]);
  reader.exec("commit");
  same(seen(), 2);
  reader.close();
  // One made before is let be.
  const old = older(await ready(FILES.slice(0, 1)));
  await migrate({ file: "app.db", root: old, migrations: FILES, open });
  same(raw(old, "select * from pragma_journal_mode"), [{ journal_mode: "delete" }]);
});

test("an empty file in the database's place becomes one like any new one", async () => {
  const root = folder();
  fs.writeFileSync(join(root, "app.db"), "");
  same((await migrate({ file: "app.db", root, migrations: FILES, open })).applied.length, FILES.length);
  same(raw(root, "select * from pragma_journal_mode"), [{ journal_mode: "wal" }]);
  same(fs.readdirSync(root), ["app.db"]);
});

test("a lock someone else holds is waited for, with the thread free, and then Busy", async () => {
  const root = older(await ready());
  const [db, h] = await opened([ADD, COUNT], { root, wait: 200 });
  const holder = raw(root);
  // A process that asks for the lock has it for a moment to look, and a commit that comes just
  // then is refused, unless it waits.
  holder.exec("pragma busy_timeout = 2000");
  holder.exec("begin immediate");
  let ticks = 0;
  const timer = setInterval(() => ticks++, 5);
  const from = performance.now();
  await fails(db.execute(h, 0, '["x",null,null]'), "Busy", "");
  yes(performance.now() - from >= 190 && ticks >= 5, `${performance.now() - from} ms, ${ticks} ticks`);
  await fails(db.begin(h), "Busy", "");
  clearInterval(timer);
  same(await n(db, h, 1), 0, "reading beside a writer");
  setTimeout(() => holder.exec("commit"), 40);
  same(await db.execute(h, 0, '["x",null,null]'), 1n);
  // A reader elsewhere holds up a commit, which is tried until the reader has gone.
  holder.exec("begin");
  holder.prepare("select count(*) from people").get();
  const t = await db.begin(h);
  await db.execute(t, 0, '["y",null,null]');
  const committed = db.commit(t);
  await fails(db.execute(t, 0, '["z",null,null]'), "Refused", /isn't open/, "a statement while it commits");
  setTimeout(() => holder.exec("commit"), 40);
  await committed;
  holder.exec("begin");
  holder.prepare("select count(*) from people").get();
  const u = await db.begin(h);
  await db.execute(u, 0, '["z",null,null]');
  await fails(db.commit(u), "Busy", "");
  holder.exec("commit");
  same(await n(db, h, 1), 2);
  // Opening waits as well.
  holder.exec("begin exclusive");
  setTimeout(() => holder.exec("commit"), 40);
  await opened([NAMES], { root });
  holder.exec("begin exclusive");
  await fails(program([NAMES], { root }).open(), "Busy", "");
  holder.close();
});
test("a statement waiting for a lock doesn't join a transaction that began meanwhile", async () => {
  const root = await ready();
  const [db, h] = await opened([ADD, COUNT], { root, wait: 3000 });
  const holder = raw(root);
  holder.exec("begin immediate");
  const beside = db.execute(h, 0, '["beside",null,null]');
  // By now it asks every 50 ms, so the transaction, which asks at once, gets there first.
  await sleep(120);
  const begun = db.begin(h);
  await sleep(0);
  holder.exec("commit");
  holder.close();
  const t = await begun;
  await sleep(80);
  await db.rollback(t);
  same(await beside, 1n);
  same(raw(root, "select name from people"), [{ name: "beside" }]);
});
test("two processes writing at once lose nothing", async () => {
  const root = await ready();
  const each = 150;
  const results = await Promise.all([1, 2, 3].map((w) => said(again(["--child", "write", root, `${w}`, `${each}`]))));
  same(results.map((r) => [r.code, r.out.trim()]), [[0, "done"], [0, "done"], [0, "done"]]);
  same(raw(root, "select count(*) c, count(distinct name) d, max(age) m from people"), [{ c: each * 3, d: each * 3, m: each * 3 - 1 }]);
});
test("a database in WAL mode is read under `Db.Read`, its last writes too", async () => {
  const root = await ready();
  raw(root, "pragma journal_mode = wal");
  const writer = raw(root);
  writer.exec("insert into people (name) values ('in the wal')");
  const [db, h] = await opened([NAMES], { root, grant: "Db.Read" });
  same(await db.query(h, 0, "[]"), '[{"id":1,"name":"in the wal"}]');
  writer.exec("begin immediate; insert into people (name) values ('later')");
  same(JSON.parse(await db.query(h, 0, "[]")).length, 1);
  writer.exec("commit");
  same(JSON.parse(await db.query(h, 0, "[]")).length, 2);
  writer.close();
  db.close();
  // A folder that can't be written to, which root can write to all the same, and which on
  // Windows is another thing.
  if (process.getuid?.() !== 0 && process.platform !== "win32") {
    raw(root, "pragma wal_checkpoint(truncate)");
    for (const f of ["app.db-wal", "app.db-shm"]) fs.rmSync(join(root, f), { force: true });
    fs.chmodSync(root, 0o555);
    try {
      await fails(program([NAMES], { root, grant: "Db.Read" }).open(), "Unavailable", /WAL/);
    } finally {
      fs.chmodSync(root, 0o755);
    }
  }
});
test("a write cut short is put right by a run that may write, and said to one that may not", async () => {
  const root = older(await ready());
  const writer = raw(root);
  writer.exec("insert into people (name) values ('kept'); pragma cache_size = 1; begin");
  const add = writer.prepare("insert into people (name) values (?)");
  for (let i = 0; i < 300; i++) add.run("x".repeat(3000));
  // The file and its journal as a killed process leaves them.
  for (const f of ["app.db", "app.db-journal"]) fs.copyFileSync(join(root, f), join(root, f.replace("app", "cut")));
  writer.exec("rollback");
  writer.close();
  await fails(program([NAMES], { root, file: "cut.db", grant: "Db.Read" }).open(), "Unavailable", /didn't finish/);
  const [db, h] = await opened([NAMES], { root, file: "cut.db" });
  same(await db.query(h, 0, "[]"), '[{"id":1,"name":"kept"}]');
});
test("a file that can't be written to is Unavailable to a run that writes", async () => {
  if (process.getuid?.() === 0 || process.platform === "win32") return;
  const root = await ready();
  fs.chmodSync(join(root, "app.db"), 0o444);
  const [db, h] = await opened([ADD, COUNT], { root });
  await fails(db.execute(h, 0, '["x",null,null]'), "Unavailable", /can't be written to/);
  same(await n(db, h, 1), 0);
});

// ---- Migrations ----

test("`plan` says what is pending and changes nothing", async () => {
  const root = folder();
  const o = { file: "app.db", root, migrations: FILES, open };
  const all = FILES.map(({ number, name }) => ({ number, name }));
  same(await plan(o), { made: false, applied: 0, pending: all });
  same(fs.readdirSync(root), []);
  await migrate({ ...o, migrations: FILES.slice(0, 1) });
  const before = fs.readFileSync(join(root, "app.db"));
  same(await plan(o), { made: true, applied: 1, pending: all.slice(1) });
  yes(before.equals(fs.readFileSync(join(root, "app.db"))), "the file changed");
  same(await plan({ ...o, migrations: FILES.slice(0, 1) }), { made: true, applied: 1, pending: [] });
  await fails(plan({ ...o, migrations: [{ ...FILES[0], text: "select 1" }] }), "WrongSchema", /was changed/);
});
test("`plan` leaves nothing beside a database in WAL mode, and reads what is in the WAL", async () => {
  const root = await ready(FILES.slice(0, 1));
  const o = { file: "app.db", root, migrations: FILES, open };
  raw(root, "pragma journal_mode = wal");
  same(fs.readdirSync(root), ["app.db"]);
  same((await plan(o)).applied, 1);
  same(fs.readdirSync(root), ["app.db"], "files beside it");
  // Migrated by someone who has it open: the file itself doesn't hold that yet.
  const writer = raw(root);
  writer.prepare("select 1 from people").all();
  await migrate(o);
  yes(fs.existsSync(join(root, "app.db-wal")), "there is no WAL to read");
  same((await plan(o)).applied, 3);
  writer.close();
});
test("a database made for the first time is there whole or not at all", async () => {
  const root = folder();
  const o = { file: "a/b/app.db", root, open };
  same(await plan({ ...o, migrations: FILES }), { made: false, applied: 0, pending: FILES.map(({ number, name }) => ({ number, name })) });
  same(fs.readdirSync(root), [], "`plan` made something");
  const bad = [...FILES, { number: 4, name: "0004-bad", text: "insert into nope values (1)" }];
  await fails(migrate({ ...o, migrations: bad }), "Failed", /there is no table `nope`/);
  same(fs.readdirSync(root), [], "what failed left something");
  // A folder that was there stays, and so does what is in it.
  fs.mkdirSync(join(root, "a"));
  await fails(migrate({ ...o, migrations: bad }), "Failed", /there is no table `nope`/);
  same([fs.readdirSync(root), fs.readdirSync(join(root, "a"))], [["a"], []]);
  // Nor is a folder that was there taken away because Windows spells what was made in its own way.
  const make = fs.default.mkdirSync;
  try {
    fs.default.mkdirSync = (at, how) => (make(at, how) === undefined ? undefined : `\\\\?\\${at}`);
    syncBuiltinESMExports();
    await fails(migrate({ ...o, migrations: bad }), "Failed", /there is no table `nope`/);
  } finally {
    fs.default.mkdirSync = make;
    syncBuiltinESMExports();
  }
  same([fs.readdirSync(root), fs.readdirSync(join(root, "a"))], [["a"], []]);
  same(await migrate({ ...o, migrations: [] }), { applied: [], backup: null });
  same(fs.readdirSync(join(root, "a")), [], "no migrations made something");
  const { applied, backup } = await migrate({ ...o, migrations: FILES });
  same([applied.length, backup, fs.readdirSync(join(root, "a/b"))], [3, null, ["app.db"]]);
  // One made meanwhile by someone else is kept, not replaced.
  const other = folder();
  const { linkSync } = fs.default;
  let first = true;
  const linked = (link) => {
    fs.default.linkSync = link;
    syncBuiltinESMExports();
  };
  try {
    linked((from, to) => {
      if (first) {
        first = false;
        fs.copyFileSync(from, to);
        raw(other, "insert into people (name) values ('theirs')");
      }
      return linkSync(from, to);
    });
    same((await migrate({ file: "app.db", root: other, migrations: FILES, open })).applied, []);
    same([raw(other, "select name from people"), fs.readdirSync(other)], [[{ name: "theirs" }], ["app.db"]]);
    // On a disk with no links it is made in its place.
    linked(() => {
      throw Object.assign(new Error("no links"), { code: "ENOTSUP" });
    });
    const third = folder();
    same((await migrate({ file: "app.db", root: third, migrations: FILES, open })).applied.length, 3);
    same(fs.readdirSync(third), ["app.db"]);
  } finally {
    linked(linkSync);
  }
});
test("a folder that would be made outside the project isn't", async () => {
  const root = folder();
  const far = folder();
  fs.symlinkSync(far, join(root, "far"));
  fs.symlinkSync(join(far, "gone"), join(root, "gone"));
  for (const [file, why] of [["far/a/b/new.db", /outside the project/], ["../a/new.db", /outside the project/], [join(far, "a/new.db"), /outside the project/], ["gone/new.db", /link to nothing/]]) {
    for (const does of [plan, migrate]) await fails(does({ file, root, migrations: FILES, open }), "Refused", why, file);
  }
  same([fs.readdirSync(far), fs.readdirSync(root)], [[], ["far", "gone"]]);
  yes(!fs.existsSync(join(root, "../a")), "a folder was made beside the project");
});
test("what another command makes while this one looks for it is found", async () => {
  // Each time a path isn't there, up to the `at`th, another command makes it at once.
  const { native } = fs.realpathSync;
  const meanwhile = async (at, make, job) => {
    let missing = 0;
    fs.realpathSync.native = (p) => {
      try {
        return native(p);
      } catch (e) {
        if (++missing === at) make();
        throw e;
      }
    };
    try {
      const done = await job();
      yes(missing >= at, "nothing was made meanwhile");
      return done;
    } finally {
      fs.realpathSync.native = native;
    }
  };
  const before = folder();
  await migrate({ file: "app.db", root: before, migrations: FILES, open });
  const root = folder();
  same(await meanwhile(1, () => fs.copyFileSync(join(before, "app.db"), join(root, "app.db")), () => migrate({ file: "app.db", root, migrations: FILES, open })), { applied: [], backup: null });
  for (const at of [2, 3]) {
    const root = folder();
    const make = () => fs.mkdirSync(join(root, "data"));
    same((await meanwhile(at, make, () => migrate({ file: "data/app.db", root, migrations: FILES, open }))).applied.length, 3);
  }
});
test("`migrate` applies what is pending, in order, with a copy made first", async () => {
  const root = folder();
  const o = { file: "app.db", root, open, now: () => 1767225600123 };
  same(await migrate({ ...o, migrations: FILES.slice(0, 1) }), { applied: [{ number: 1, name: "0001-people" }], backup: null });
  raw(root, "insert into people (name) values ('kept')");
  fs.chmodSync(join(root, "app.db"), 0o600);
  const { applied, backup } = await migrate({ ...o, migrations: [FILES[2], FILES[0], FILES[1]] });
  same([applied.map((m) => m.number), backup], [[2, 3], "app.db.backup-20260101T000000-123Z"]);
  if (process.platform !== "win32") same(fs.statSync(join(root, backup)).mode & 0o777, 0o600);
  same(raw(root, "select name from people", backup), [{ name: "kept" }]);
  same(raw(root, "select number from _cairn_migrations", backup), [{ number: 1 }]);
  same(raw(root, "select number, name, sha256, applied from _cairn_migrations"), hashed(FILES).map((m) => ({ ...m, applied: 1767225600123 })));
  same(await migrate({ ...o, migrations: FILES }), { applied: [], backup: null });
  await opened([NAMES], { root });
});
test("the copy holds what is still in the WAL", async () => {
  const root = await ready(FILES.slice(0, 1));
  raw(root, "pragma journal_mode = wal");
  const writer = raw(root);
  writer.exec("insert into people (name) values ('in the wal')");
  const { backup } = await migrate({ file: "app.db", root, migrations: FILES, open });
  writer.close();
  same(raw(root, "select name from people", backup), [{ name: "in the wal" }]);
});
test("no copy, no migration", async () => {
  const root = await ready(FILES.slice(0, 1));
  const before = fs.readFileSync(join(root, "app.db"));
  const at = 1767225600123;
  fs.writeFileSync(join(root, "app.db.backup-20260101T000000-123Z"), "someone's");
  await fails(migrate({ file: "app.db", root, migrations: FILES, open, now: () => at }), "Unavailable", /couldn't be copied/);
  same(fs.readFileSync(join(root, "app.db.backup-20260101T000000-123Z"), "utf8"), "someone's");
  const broken = async () => { throw new Error("no room"); };
  await fails(migrate({ file: "app.db", root, migrations: FILES, open: () => ({ DatabaseSync: Raw, backup: broken }) }), "Unavailable", /couldn't be copied/);
  await fails(migrate({ file: "app.db", root, migrations: FILES, open: () => Raw }), "Unavailable", /couldn't be copied/);
  yes(before.equals(fs.readFileSync(join(root, "app.db"))), "the database changed");
  same(fs.readdirSync(root).length, 2, "files left behind");
});
test("the first failure undoes them all", async () => {
  const root = await ready(FILES.slice(0, 1));
  raw(root, "insert into people (name) values ('kept'), ('kept')");
  const tables = () => raw(root, "select name, sql from sqlite_schema order by name");
  const before = tables();
  const attempt = (text, message, name = "Failed") => fails(migrate({ file: "app.db", root, migrations: [...FILES.slice(0, 2), { number: 3, name: "0003-bad", text }], open }), name, message, text);
  await attempt("create table a (id integer) strict; insert into nope values (1)", /^migration 3 can't be applied: there is no table `nope`$/);
  await attempt("delete from people where true; create table people (a)", /there is a table `people` already/);
  await attempt("create unique index one on people (name)", /two rows have the same `people.name`/);
  await attempt("selct 1", /isn't SQL near `selct`/);
  await attempt("insert into orders (person, cents) values (99, 1)", /a row of `orders` that refers to one that isn't there/);
  await attempt("insert into people (name) values ('x'); insert or rollback into people (id, name) values (1, 'x')", /two rows have the same/);
  same(tables(), before);
  same(raw(root, "select name from people"), [{ name: "kept" }, { name: "kept" }]);
  // Each had copied the database first, and nothing had changed.
  same(fs.readdirSync(root), ["app.db"]);
  same((await plan({ file: "app.db", root, migrations: FILES, open })).applied, 1);
});
for (const kept of ["journal", "wal"]) test(`a run of \`migrate\` killed half way leaves the database as it was, with a ${kept}`, async () => {
  const root = await ready(FILES.slice(0, 1));
  if (kept === "journal") older(root);
  raw(root, "insert into people (name, age) select 'x', 1 from json_each('[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20]')");
  // The second is done and the third never ends by itself: too many rows to write.
  const slow = [FILES[0], { number: 2, name: "0002-ages", text: "update people set age = 2 where true;" }, { number: 3, name: "0003-slow", text: `create table t (a integer) strict; insert into t select 1 from ${"abcdefg".split("").map((t) => `people ${t}`).join(", ")};` }];
  fs.writeFileSync(join(root, "slow.json"), JSON.stringify(slow));
  const child = again(["--child", "migrate", root]);
  const ended = said(child);
  // Killed once it writes: to the file, whose journal is there, or to the WAL.
  const grows = join(root, kept === "wal" ? "app.db-wal" : "app.db");
  const size = () => fs.statSync(grows, { throwIfNoEntry: false })?.size ?? 0;
  const before = size();
  for (let i = 0; i < 1000 && size() <= before + 100_000; i++) await sleep(10);
  child.kill("SIGKILL");
  yes((await ended).out === "" && size() > before && fs.existsSync(join(root, `app.db-${kept}`)), "it wasn't stopped half way");
  // Read or written next, the file is put back first. What a WAL holds that wasn't saved is
  // nobody's.
  if (kept === "journal") await fails(plan({ file: "app.db", root, migrations: slow, open }), "Unavailable", /last write to the database didn't finish/);
  same((await migrate({ file: "app.db", root, migrations: slow.slice(0, 1), open })).applied, []);
  same(raw(root, "select distinct age from people"), [{ age: 1 }]);
  same((await plan({ file: "app.db", root, migrations: slow, open })).pending.length, 2);
  same(raw(root, "select name from sqlite_schema where name = 't'"), []);
});
test("a journal that names another file is never handed to SQLite", async () => {
  const root = await ready();
  const journal = join(root, "app.db-journal");
  // How SQLite ends one of a write to several databases: a name, its length, its sum, and these.
  const other = join(folder(), "keep");
  const name = Buffer.from(other);
  const [length, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
  length.writeUInt32BE(name.length);
  sum.writeUInt32BE(name.reduce((a, b) => a + b, 0));
  fs.writeFileSync(other, "");
  fs.writeFileSync(journal, Buffer.concat([Buffer.alloc(516), name, length, sum, Buffer.from("d9d505f920a163d7", "hex")]));
  const every = [() => program([NAMES], { root }).open(), () => plan({ file: "app.db", root, migrations: FILES, open }), () => migrate({ file: "app.db", root, migrations: FILES, open })];
  for (const f of every) await fails(f(), "Refused", /journal beside the database's file names a file of another program's/);
  yes(fs.existsSync(other) && fs.existsSync(journal), "a file is gone");
  fs.rmSync(journal);
  fs.mkdirSync(journal);
  for (const f of every) await fails(f(), "Refused", /journal beside the database's file isn't a file/);
  fs.rmdirSync(journal);
  // One of nothing is nothing.
  fs.writeFileSync(journal, "");
  await opened([NAMES], { root });
});
test("a copy has a backup's name only when it is whole", async () => {
  const root = await ready(FILES.slice(0, 1));
  const { DatabaseSync, backup } = await import("node:sqlite");
  let during;
  const watched = async (...given) => {
    during = fs.readdirSync(root).filter((f) => f.includes("backup"));
    return backup(...given);
  };
  const made = await migrate({ file: "app.db", root, migrations: FILES, now: () => Date.UTC(2026, 0, 1), open: () => ({ DatabaseSync, backup: watched }) });
  same(during, ["app.db.backup-20260101T000000-000Z.partial"]);
  same(fs.readdirSync(root).filter((f) => f.includes("backup")), [made.backup]);
});
// So that whoever ends this one from outside, `cairn db`'s watch, knows what to take with it.
test("what is only half made is told of while it is, and that the change is about to be saved", async () => {
  const root = folder();
  const { basename } = await import("node:path");
  const other = () => raw(root, "select count(*) as n from _cairn_migrations")[0].n;
  let told = [];
  // Each as it was when it was told of: whether the file was there, and what was saved.
  const given = {
    file: "app.db", root, open, now: () => Date.UTC(2026, 0, 1),
    half: (file) => told.push([basename(file).replace(/[0-9a-f-]{36}/, "ID"), fs.existsSync(file)]),
    saving: () => told.push(["saving", other()]),
  };
  await migrate({ ...given, migrations: FILES.slice(0, 1) });
  same(told, [["app.db.ID.partial", true]]);
  told = [];
  await migrate({ ...given, migrations: FILES });
  const copy = "app.db.backup-20260101T000000-000Z";
  same(told, [[`${copy}.partial`, true], [copy, true], ["saving", 1]]);
});
test("a migration's line endings may change, as git changes them on Windows", async () => {
  const root = folder();
  const lines = (end) => [{ number: 1, name: "0001-a", text: `create table a (${end}  id integer primary key${end}) strict;${end}` }];
  await migrate({ file: "app.db", root, migrations: lines("\n"), open });
  same((await plan({ file: "app.db", root, migrations: lines("\r\n"), open })).pending, []);
  // The hash the compiler gives the same text (`migrations.rs` holds the other end).
  const other = folder();
  await migrate({ file: "app.db", root: other, migrations: [{ number: 1, name: "t", text: "-- a\r\ncreate table t (id integer primary key) strict;\n" }], open });
  same(raw(other, "select sha256 from _cairn_migrations")[0].sha256, "9e19d854d037ad902b2b0b982cbddbaf9693bbd3439b961de4f749c016667560");
  await fails(plan({ file: "app.db", root, migrations: lines(" \n"), open }), "WrongSchema", /was changed after/);
});
test("a migration may change tables, indexes and rows, and nothing else", async () => {
  const root = await ready(FILES.slice(0, 1));
  for (const text of ["commit", "commit; create table t (a); begin", "end; select 1", "rollback", "savepoint s", `attach '${join(root, "b.db")}' as b`, "pragma foreign_keys = off", "create view v as select 1", "create trigger t after insert on people begin select 1; end", "create temp table t (a)", "create virtual table t using fts5 (a)", "select load_extension('x')", "drop table _cairn_migrations", "delete from _cairn_migrations where true", "insert into _cairn_migrations values (9, 'x', 'x', 1)", "create table _cairn_mine (a)", "create table _CAIRN_mine (a)", "create index _cairn_i on people (name)", "create index i on _cairn_migrations (name)", "alter table _cairn_migrations add column z", "select made from _cairn_schema"]) {
    await fails(migrate({ file: "app.db", root, migrations: [FILES[0], { number: 2, name: "0002-bad", text }], open }), "Failed", /a migration may not|may not call/, text);
  }
  await fails(migrate({ file: "app.db", root, migrations: [FILES[0], { number: 2, name: "0002-bad", text: "alter table people rename to _cairn_people" }], open }), "Failed", /`_cairn`/);
  await fails(migrate({ file: "app.db", root, migrations: [FILES[0], { number: 2, name: "0002-bad", text: "create table a (id integer);\0 drop table people" }], open }), "Failed", /zero character/);
  same(fs.readdirSync(root).filter((f) => !f.includes("backup")), ["app.db"]);
});
test("the usual ways to change a table work, and keep what refers to it", async () => {
  const root = await ready(FILES);
  raw(root, "insert into people (id, name) values (1, 'a'); insert into orders (person, cents) values (1, 5)");
  const change = [
    { number: 4, name: "0004-again", text: "create table fresh (id integer primary key, name text not null, email text unique, city text not null default 'x') strict; insert into fresh (id, name, email) select id, name, email from people; drop table people; alter table fresh rename to people;" },
    { number: 5, name: "0005-columns", text: "alter table orders add column note text; alter table orders rename column cents to pence; alter table people drop column city; create unique index note on orders (note); drop index orders_person; create table seq (id integer primary key autoincrement, at text default (lower('X'))) strict; insert into seq (at) values ('x'); drop table pairs;" },
  ];
  await migrate({ file: "app.db", root, migrations: [...FILES, ...change], open });
  same(raw(root, "select person, pence from orders"), [{ person: 1, pence: 5 }]);
  const [db, h] = await opened([write("delete from people where true"), write("insert into seq (id) values (null) returning id", "", "id:long")], { root, files: [...FILES, ...change] });
  same(await db.query(h, 1, "[]"), '[{"id":2}]');
  await db.execute(h, 0, "[]");
  same(raw(root, "select * from orders"), []);
});
test("a migration changed, missing, or slipped in before one that was applied is refused", async () => {
  const root = await ready();
  const o = { file: "app.db", root, open };
  await fails(migrate({ ...o, migrations: [FILES[0], { ...FILES[1], text: "select 1" }, FILES[2]] }), "WrongSchema", /migration 2 was changed/);
  await fails(migrate({ ...o, migrations: [FILES[0], FILES[2]] }), "WrongSchema", /migration 2, which isn't among/);
  await fails(migrate({ ...o, migrations: FILES.slice(0, 2) }), "WrongSchema", /migration 3, which isn't among/);
  const other = await ready([FILES[0], FILES[2]]);
  await fails(migrate({ ...o, root: other, migrations: FILES }), "WrongSchema", /migration 2 wasn't applied, and 3/);
  await fails(migrate({ ...o, migrations: [...FILES, FILES[0]] }), "WrongSchema", /two migrations have the number 1/);
  for (const number of [0, -1, 1.5, "1", undefined]) await fails(migrate({ ...o, migrations: [{ number, name: "x", text: "select 1" }] }), "WrongSchema", /has no number/);
  same(fs.readdirSync(root), ["app.db"]);
});
test("two runs of `migrate` at once apply each migration once", async () => {
  const slow = { number: 2, name: "0002-slow", text: "create table t (a integer) strict; insert into t select 1 from people, people b, people c; update people set age = age + 1 where true;" };
  for (const processes of [false, true]) {
    const root = await ready(FILES.slice(0, 1));
    raw(root, "insert into people (name, age) select 'x', 1 from json_each('[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20]')");
    const o = { file: "app.db", root, migrations: [FILES[0], slow], open };
    let applied;
    if (processes) {
      fs.writeFileSync(join(root, "slow.json"), JSON.stringify(o.migrations));
      applied = (await Promise.all([1, 2, 3].map(() => said(again(["--child", "migrate", root]))))).map((r) => r.out.trim());
      fs.rmSync(join(root, "slow.json"));
    } else applied = (await Promise.all([migrate(o), migrate(o), migrate(o)])).map((r) => `${r.applied.length}`);
    same(applied.sort(), ["0", "0", "1"]);
    same(raw(root, "select min(age) a, max(age) b from people"), [{ a: 2, b: 2 }]);
    same(fs.readdirSync(root).filter((f) => f.includes("backup")).length, 1, "copies");
  }
  // From nothing, where the file is made by whichever comes first.
  const root = folder();
  const o = { file: "app.db", root, migrations: FILES, open };
  same((await Promise.all([migrate(o), migrate(o)])).map((r) => r.applied.length).sort(), [0, 3]);
  const holder = raw(root);
  holder.exec("begin immediate");
  await fails(migrate({ ...o, migrations: [...FILES, { number: 4, name: "x", text: "select 1" }], wait: 60 }), "Busy", "");
  holder.close();
});
