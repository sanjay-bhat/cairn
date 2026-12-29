// What the tests of `Std.Db`'s host half are written with (`test-db.mjs`).
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import * as fs from "node:fs";
import * as sqlite from "node:sqlite";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const args = process.argv.slice(2);
const option = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
const SOURCE = resolve(import.meta.dirname, "../crates/cairn-compiler/src/codegen");
const FROM = resolve(option("--from") ?? SOURCE);
const { OWN_DB, makeDb, dbThere, migrate, plan, backUp } = await import(pathToFileURL(join(FROM, "db.mjs")));
const Raw = sqlite.Database ?? sqlite.DatabaseSync;
const self = join(import.meta.dirname, "test-db.mjs");
// `files` is how many it may have open.
const again = (more, flags = [], files) => {
  const command = [process.execPath, ...(typeof Deno === "undefined" ? flags : ["run", "-A"]), self, "--from", FROM, ...more];
  if (files !== undefined) command.unshift("/bin/sh", "-c", `ulimit -n ${files}; exec "$@"`, "sh");
  return spawn(command[0], command.slice(1), { stdio: ["ignore", "pipe", args.includes("--first") ? "ignore" : "inherit"] });
};
const said = (child) =>
  new Promise((done) => {
    let out = "";
    child.stdout.on("data", (d) => (out += d));
    child.on("close", (code) => done({ code, out }));
  });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ---- What the tests are written with ----

const FILES = [
  { number: 1, name: "0001-people", text: "create table people (id integer primary key, name text not null, email text unique, age integer check (age >= 0), balance real, active integer not null default 1, joined integer) strict;" },
  { number: 2, name: "0002-orders", text: "create table orders (id integer primary key, person integer not null references people (id) on delete cascade, cents integer not null, constraint some_cents check (cents > 0)) strict;\ncreate index orders_person on orders (person);" },
  { number: 3, name: "0003-pairs", text: "create table pairs (a integer not null, b integer not null, note any, unique (a, b)) strict; create table late (id integer primary key, person integer references people (id) deferrable initially deferred) strict;" },
];
const sha = (text) => createHash("sha256").update(text).digest("hex");
const hashed = (files) => files.map(({ number, name, text }) => ({ number, name, sha256: sha(text) }));
const typed = (list = "") => list.split(" ").filter(Boolean);
// A statement as the compiler writes one: `read("select ...", "long string[]", "id:long name:string?")`.
const made = (kind) => (sql, params, columns) => ({
  sql,
  kind,
  tables: [],
  params: typed(params).map((t) => ({ type: t.replace("[]", ""), list: t.endsWith("[]") })),
  columns: typed(columns).map((c) => ({ key: c.split(":")[0], type: c.split(":")[1].replace("?", ""), null: c.endsWith("?") })),
});
const read = made("select");
const write = made("update");

const roots = [];
const folder = () => {
  const root = fs.mkdtempSync(join(fs.realpathSync(tmpdir()), "cairn-db-"));
  roots.push(root);
  return root;
};
const open = () => sqlite;
const ready = async (files = FILES) => {
  const root = folder();
  await migrate({ file: "app.db", root, migrations: files, open });
  return root;
};
const raw = (root, sql, file = "app.db") => {
  const db = new Raw(join(root, file), { timeout: 0 });
  try {
    return sql === undefined ? db : sql.startsWith("select") ? db.prepare(sql).all().map((r) => ({ ...r })) : db.exec(sql);
  } finally {
    if (sql !== undefined) db.close();
  }
};
// A database as `migrate` made one before decision 0123: it keeps a journal, and not a WAL.
const older = (root) => {
  const db = raw(root);
  same(db.prepare("pragma journal_mode = delete").get().journal_mode, "delete");
  db.close();
  return root;
};
// Nobody has it locked: at once, or, where a process of its own had it, once that has ended.
const unlocked = async (root) => {
  for (let i = 0; ; i++) {
    try {
      return raw(root, "begin exclusive; commit");
    } catch (e) {
      if (!args.includes("--processes") || i === 100) throw e;
    }
    await sleep(10);
  }
};
const live = new Set();
const COVERS = { "Db.Read": ["Db.Read"], "Db.Write": ["Db.Read", "Db.Write"], Db: ["Db", "Db.Read", "Db.Write"], none: [] };
const program = (statements, { grant = "Db.Write", root, file = "app.db", files = FILES, section, processes = args.includes("--processes"), driver = processes ? undefined : open, call, began, ...rest } = {}) => {
  const given = {
    call,
    began,
    granted: (c) => COVERS[grant].includes(c),
    panic: (text) => {
      throw new Error(`panic: ${text}`);
    },
    db: { file: root === undefined ? undefined : file, root, section: section ?? { v: 1, dialect: "sqlite", migrations: hashed(files), statements }, driver, memory: root === undefined ? files : null, wait: 250, ...rest },
  };
  const db = Object.assign(makeDb(given), { given });
  live.add(db);
  return db;
};
// The program with its database open: `[db, handle]`.
const opened = async (statements, options) => {
  const db = program(statements, options);
  return [db, await db.open()];
};

const tests = [];
const test = (name, f) => tests.push([name, f]);
const same = (got, want, what = "") => {
  const show = (v) => JSON.stringify(v, (_, x) => (typeof x === "bigint" ? `${x}n` : x === undefined ? "undefined" : x));
  if (show(got) !== show(want)) throw new Error(`${what} gave ${show(got)}, not ${show(want)}`);
};
const yes = (v, what) => {
  if (!v) throw new Error(what);
};
// That `f` fails with this case of `DbError`, and what it carries.
const fails = async (f, name, message, what = "") => {
  let got;
  try {
    got = await (typeof f === "function" ? f() : f);
  } catch (e) {
    const right = e.name === name && (message === undefined || (typeof message === "string" ? e.message === message : message.test(e.message)));
    if (!right) throw new Error(`${what} failed with ${e.name}: ${e.message}\n     not ${name}: ${message ?? "anything"}`);
    return e;
  }
  throw new Error(`${what} was let by, not refused with ${name} (gave ${typeof got === "string" ? got.slice(0, 80) : typeof got})`);
};
const refuses = (statement, message, options) => fails(program([statement], options).open(), "Refused", message, statement.sql);

const ADD = write("insert into people (name, email, age) values (?1, ?2, ?3)", "string string int");
const NAMES = read("select id, name from people order by id", "", "id:long name:string");
const COUNT = read("select count(*) from people", "", "n:long");
const n = async (db, h, i) => JSON.parse(await db.query(h, i, "[]"))[0].n;
// `Db.Transaction`, as the standard library asks for one: `work` says whether it is to be saved.
const transaction = async (db, on, work) => {
  const holder = new AbortController();
  const which = db.ticket();
  db.hold(which, holder.signal);
  try {
    const t = await db.beginHeld(on, which, holder.signal);
    const fine = await work(t, holder);
    if (fine) await db.commit(t);
    return fine;
  } finally {
    holder.abort();
  }
};

export { args, option, SOURCE, FROM, Raw, self, again, said, sleep, FILES, sha, hashed, read, write, roots, folder, open, ready, raw, older, unlocked, live, COVERS, program, opened, tests, test, same, yes, fails, refuses, ADD, NAMES, COUNT, n, transaction, OWN_DB, makeDb, dbThere, migrate, backUp, plan };
