// `cairn db backup` (decision 0137), the host's half: `backUp` in `codegen/db.mjs`.
import { spawn } from "node:child_process";
import * as fs from "node:fs";
import { syncBuiltinESMExports } from "node:module";
import * as sqlite from "node:sqlite";
import { join } from "node:path";
import { backUp, fails, folder, migrate, open, Raw, raw, ready, older, same, test, yes } from "./test-db-kit.mjs";

const copyOf = (root, more = {}) => backUp({ file: "app.db", root, to: null, open, ...more });
const people = (root, file) => raw(root, "select count(*) as n from people", file)[0].n;
const files = (root) => fs.readdirSync(root).filter((f) => !/-(wal|shm)$/.test(f)).sort();
const nothing = (root, was, what) => same(files(root), was, `${what} left something:`);
// `node:sqlite` with its copying as `made` has it.
const copying = (made) => () => ({ ...sqlite, DatabaseSync: sqlite.DatabaseSync, backup: made });

// Saves two rows at a time, without a pause, until it is stopped. The first line it prints
// says that it has begun.
const saver = async (root, body = "begin immediate; insert into people (name) values ('a'); insert into people (name) values ('b'); commit") => {
  const text = `const { DatabaseSync } = require("node:sqlite"); const db = new DatabaseSync(process.argv[1], { timeout: 5000 }); for (let i = 0; ; i++) { db.exec(${JSON.stringify(body)}); if (i === 20) console.log("on"); }`;
  const child = spawn(process.execPath, ["-e", text, join(root, "app.db")], { stdio: ["ignore", "pipe", "inherit"] });
  await new Promise((go) => child.stdout.once("data", go));
  return () => new Promise((gone) => (child.once("close", gone), child.kill("SIGKILL")));
};

test("a backup is all there was, what is still beside the file included, and changes nothing", async () => {
  const root = await ready();
  fs.chmodSync(join(root, "app.db"), 0o600);
  // Kept open, so that what it saves stays in the `-wal`.
  const db = raw(root);
  db.exec("insert into people (name) values ('ann'), ('bob')");
  const before = fs.readFileSync(join(root, "app.db"));
  const { name, bytes } = await copyOf(root, { now: () => Date.UTC(2026, 11, 28, 9, 8, 7, 6) });
  same(name, "app.db.backup-20261228T090807-006Z");
  same(bytes, fs.statSync(join(root, name)).size);
  same(files(root), ["app.db", name]);
  yes(before.equals(fs.readFileSync(join(root, "app.db"))), "the database's file was written to");
  if (process.platform !== "win32") same(fs.statSync(join(root, name)).mode & 0o777, 0o600);
  db.close();
  same(people(root, name), 2);
  same(raw(root, "select count(*) as n from _cairn_migrations", name)[0].n, 3);
});

test("a database somebody saves to without a pause is copied, as it was at one moment", async () => {
  const root = await ready();
  // Some 40 MB, so that there are many saves while it is copied.
  raw(root, "insert into people (name) with n (i) as (select 1 union all select i + 1 from n where i < 40000) select hex(zeroblob(500)) from n");
  const stop = await saver(root);
  const slow = copyOf(root).then((made) => ({ made }), (why) => ({ why }));
  // One that began again at each save would never end. A slow machine's own copy took more than
  // six seconds once (Windows, 30 December 2026), so this only has to be less than for ever.
  const late = new Promise((r) => setTimeout(r, 30_000, { why: new Error("it wasn't done in 30 seconds") }).unref());
  const { made, why } = await Promise.race([slow, late]);
  const now = people(root);
  await stop();
  if (why !== undefined) throw why;
  const then = people(root, made.name);
  same(then % 2, 0, "the rows of a save that was half in the copy");
  yes(then >= 40_000 && then < now, `the copy has ${then} rows, and the database ${now}`);
});

// The same with one save, made in the middle whatever the machine: on a quick one the copy
// above can be done between two saves, and then says nothing of the look it is made by.
test("what is saved in the middle of a copy isn't in it", async () => {
  const root = await ready();
  raw(root, "insert into people (name) with n (i) as (select 1 union all select i + 1 from n where i < 200) select hex(zeroblob(500)) from n");
  let saves = 0;
  const midway = (from, to) =>
    sqlite.backup(from, to, {
      rate: 5,
      progress: () => {
        if (saves++ === 0) raw(root, "insert into people (name) values ('late')");
      },
    });
  const { name } = await copyOf(root, { open: copying(midway) });
  yes(saves > 1, "the copy was made in one go, so nothing was saved in the middle");
  same([people(root, name), people(root)], [200, 201]);
});

test("a database that keeps a journal is copied too, and one that is locked is waited for", async () => {
  const root = older(await ready());
  raw(root, "insert into people (name) values ('ann')");
  same(people(root, (await copyOf(root)).name), 1);
  const db = raw(root);
  db.exec("begin exclusive");
  const was = files(root);
  await fails(copyOf(root, { wait: 100 }), "Busy");
  nothing(root, was, "one that gave up");
  setTimeout(() => (db.exec("commit"), db.close()), 150);
  await copyOf(root, { wait: 5_000 });
});

test("a backup goes where it is told, and takes nothing's place", async () => {
  const root = await ready();
  const to = folder();
  same((await copyOf(root, { to: join(to, "monday.db") })).name, "monday.db");
  same(people(to, "monday.db"), 0);
  const { name } = await copyOf(root, { to, now: () => 0 });
  same(name, "app.db.backup-19700101T000000-000Z");
  same(files(to), [name, "monday.db"].sort());
  const taken = /^there is something under that name already, and it was left as it is$/;
  fs.writeFileSync(join(to, "note"), "mine");
  await fails(copyOf(root, { to: join(to, "note") }), "Unavailable", taken);
  same(fs.readFileSync(join(to, "note"), "utf8"), "mine");
  await fails(copyOf(root, { to: join(root, "app.db") }), "Unavailable", taken);
  await fails(copyOf(root, { to, now: () => 0 }), "Unavailable", taken);
  if (process.platform !== "win32") {
    fs.symlinkSync(join(to, "nowhere"), join(to, "link"));
    await fails(copyOf(root, { to: join(to, "link") }), "Unavailable", taken);
    yes(!fs.existsSync(join(to, "nowhere")), "it wrote where a link pointed");
  }
  await fails(copyOf(root, { to: join(to, "no", "such") }), "Unavailable", "the folder for the copy isn't there");
  // A folder by its name, on a disk that isn't there today: a file would look like the copy.
  await fails(copyOf(root, { to: `${join(to, "disk")}/` }), "Unavailable", "the folder for the copy isn't there");
  yes(!fs.existsSync(join(to, "disk")), "it made a file of the folder's name");
  // Made while the copy was: whoever made it keeps it.
  const late = join(to, "late");
  const meanwhile = copying(async (...a) => (await sqlite.backup(...a), fs.writeFileSync(late, "theirs")));
  await fails(copyOf(root, { to: late, open: meanwhile }), "Unavailable", taken);
  same(fs.readFileSync(late, "utf8"), "theirs");
  same(files(to).filter((f) => f.endsWith(".partial")), []);
});

test("a backup never has a name that SQLite would read as the database's own", async () => {
  const root = await ready();
  const was = files(root);
  for (const end of ["-journal", "-wal", "-shm", "-JOURNAL"]) {
    fs.rmSync(join(root, `app.db${end}`), { force: true });
    await fails(copyOf(root, { to: join(root, `app.db${end}`) }), "Unavailable", /SQLite keeps a file of its own under that name/, end);
  }
  nothing(root, was, "a refused name");
});

test("a disk that has no links gets its backup, and still keeps what is there", async () => {
  const root = await ready();
  const link = fs.default.linkSync;
  fs.default.linkSync = () => {
    throw Object.assign(new Error("ENOTSUP"), { code: "ENOTSUP", syscall: "link" });
  };
  syncBuiltinESMExports();
  try {
    same(people(root, (await copyOf(root)).name), 0);
    const at = join(root, "late");
    const meanwhile = copying(async (...a) => (await sqlite.backup(...a), fs.writeFileSync(at, "theirs")));
    await fails(copyOf(root, { to: at, open: meanwhile }), "Unavailable", /left as it is/);
    same(fs.readFileSync(at, "utf8"), "theirs");
  } finally {
    fs.default.linkSync = link;
    syncBuiltinESMExports();
  }
});

test("a copy that doesn't hold together isn't kept, nor one that stopped half way", async () => {
  const root = await ready();
  raw(root, "insert into people (name) with n (i) as (select 1 union all select i + 1 from n where i < 2000) select hex(zeroblob(200)) from n; pragma wal_checkpoint(truncate)");
  const path = join(root, "app.db");
  const whole = fs.readFileSync(path);
  const was = files(root);
  // A page in the middle, as a bad disk leaves one.
  fs.writeFileSync(path, Buffer.concat([whole.subarray(0, 40_960), Buffer.alloc(4_096, 7), whole.subarray(45_056)]));
  await fails(copyOf(root), "Failed", /^the copy doesn't hold together, so the database may be damaged/);
  nothing(root, was, "a damaged one");
  fs.writeFileSync(path, whole);
  const half = copying(async (from, to) => {
    fs.writeFileSync(to, whole.subarray(0, 50_000));
    throw Object.assign(new Error("database or disk is full"), { errcode: 13 });
  });
  await fails(copyOf(root, { open: half }), "Unavailable", "the copy couldn't be made: its disk is full");
  nothing(root, was, "a full disk");
});

test("what is wrong with the copy's place is said of that, and not of the database", async () => {
  const root = await ready();
  const was = files(root);
  fs.writeFileSync(join(root, "note"), "mine");
  // Windows says of all these that there is no such place.
  const says = (why) => (process.platform === "win32" ? /^the (copy can't be put there: |folder for the copy isn't there)/ : `the copy can't be put there: ${why}`);
  await fails(copyOf(root, { to: join(root, "note", "copy.db") }), "Unavailable", says("what would be its folder is a file"));
  await fails(copyOf(root, { to: join(root, "x".repeat(300)) }), "Unavailable", says("its name is too long"));
  if (process.platform !== "win32" && process.getuid() !== 0) {
    fs.mkdirSync(join(root, "shut"), 0o500);
    await fails(copyOf(root, { to: join(root, "shut") }), "Unavailable", "the copy can't be put there: its folder can't be written to");
    fs.rmdirSync(join(root, "shut"));
  }
  fs.rmSync(join(root, "note"));
  nothing(root, was, "a place it can't be put");
});

test("a database that may only be read has a copy that may only be read", async () => {
  const root = await ready();
  fs.chmodSync(join(root, "app.db"), 0o444);
  const { name } = await copyOf(root);
  if (process.platform !== "win32") same(fs.statSync(join(root, name)).mode & 0o777, 0o444);
  same(people(root, name), 0);
  for (const f of ["app.db", name]) fs.chmodSync(join(root, f), 0o644);
});

test("a database that a link has in another folder is copied beside itself, and that is said", async () => {
  if (process.platform === "win32") return;
  const root = await ready();
  same((await copyOf(root)).moved, false);
  fs.mkdirSync(join(root, "far"));
  for (const f of fs.readdirSync(root).filter((f) => /^app\.db(-wal|-shm)?$/.test(f))) fs.renameSync(join(root, f), join(root, "far", f));
  fs.symlinkSync(join("far", "app.db"), join(root, "app.db"));
  const { name, whole, moved } = await copyOf(root);
  same(moved, true);
  same(fs.realpathSync(whole), fs.realpathSync(join(root, "far", name)));
});

test("the database is let go of before the copy is read, and giving up then is heard", async () => {
  const root = await ready();
  const at = join(root, "copy.db");
  const order = [];
  let named;
  class Watched extends Raw {
    prepare(sql) {
      if (sql.includes("quick_check")) {
        order.push("read");
        setImmediate(() => (named = fs.existsSync(at)));
      }
      return super.prepare(sql);
    }
    close() {
      order.push("close");
      super.close();
    }
  }
  let undo;
  await copyOf(root, { to: at, open: () => ({ Database: Watched, backup: sqlite.backup }), making: (f) => (undo = f) });
  same(order.slice(0, 2), ["close", "read"]);
  same(named, false, "it had its name before anybody could say stop:");
  // What a command does that is told to stop half way.
  let left;
  const stopped = copying(async (...a) => (await sqlite.backup(...a), undo(), (left = files(root))));
  await copyOf(root, { to: join(root, "two.db"), open: stopped, making: (f) => (undo = f) }).catch(() => {});
  same(left.filter((f) => f.endsWith(".partial")), []);
});

test("who says stop while the copy is read is heard before it has its name", async () => {
  const root = await ready();
  const at = join(root, "copy.db");
  // Asked the moment before, and what it throws leaves nothing.
  let asked;
  const over = () => {
    asked = files(root);
    throw Object.assign(new Error("the command is gone"), { code: "GONE" });
  };
  await copyOf(root, { to: at, naming: over }).then(() => yes(false, "it was named"), () => {});
  same(asked.filter((f) => f.endsWith(".partial")).length, 1);
  nothing(root, ["app.db"], "a command that is gone");
  // A signal comes in while SQLite reads, which lets nothing else run.
  if (process.platform === "win32") return;
  let named;
  const heard = () => (named = fs.existsSync(at));
  class Told extends Raw {
    prepare(sql) {
      if (sql.includes("quick_check")) process.kill(process.pid, "SIGUSR2");
      return super.prepare(sql);
    }
  }
  process.once("SIGUSR2", heard);
  await copyOf(root, { to: at, open: () => ({ Database: Told, backup: sqlite.backup }) });
  await new Promise((go) => setTimeout(go, 20));
  same(named, false, "it had its name when the signal was heard:");
});

test("where there is no database, nothing is made", async () => {
  const root = folder();
  await fails(copyOf(root), "Unavailable", /^there is no database yet/);
  same(files(root), []);
  fs.writeFileSync(join(root, "app.db"), "");
  await fails(copyOf(root), "Unavailable", /is an empty file/);
  fs.writeFileSync(join(root, "app.db"), "a note, and no database at all, whatever its name says. ".repeat(20));
  await fails(copyOf(root), "Unavailable");
  same(files(root), ["app.db"]);
  await fails(copyOf(root, { file: "../app.db" }), "Refused", /outside the project's folder/);
  await fails(copyOf(root, { open: () => ({ DatabaseSync: sqlite.DatabaseSync }) }), "Unavailable", /can't copy a database/);
});
