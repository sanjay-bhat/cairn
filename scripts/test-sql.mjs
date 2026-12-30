// Holds the SQL checker (crates/cairn-compiler/src/sql) to the real SQLite, which Node has
// built in. For known queries, and for thousands made at random:
//
//   - what the checker takes, SQLite prepares;
//   - the columns have the names and the number it says, and in real rows the types and
//     nulls it says;
//   - SQLite's authorizer sees a write where it says `write`, no write where it says
//     `read`, and no table it doesn't name (but for those a foreign key leads to);
//   - running a `read` changes nothing;
//   - what the checker refuses and SQLite takes is on a list below, with why.
//
//   cargo build -p cairn-compiler --example sql_check
//   node scripts/test-sql.mjs [--checker path] [--seed 1] [--count 6000]
//
// It needs Node 24.20 or later, as `Std.Db` does.

import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { constants, DatabaseSync } from "node:sqlite";
import { mutate, random, statements } from "./sql/generate.mjs";
import { bad, good, holes, strict } from "./sql/queries.mjs";
import { badMigrations, goodMigrations, shop, strictMigrations, wide } from "./sql/schemas.mjs";

const option = (name, otherwise) => {
  const at = process.argv.indexOf(`--${name}`);
  return at > 0 ? process.argv[at + 1] : otherwise;
};
const root = resolve(import.meta.dirname, "..");
const checker = resolve(option("checker", join(root, "target/debug/examples/sql_check")));
const seed = Number(option("seed", 1));
const count = Number(option("count", 6000));
if (!existsSync(checker)) {
  console.error(`no ${checker}: run \`cargo build -p cairn-compiler --example sql_check\``);
  process.exit(2);
}

// Why a query made at random may be refused though SQLite takes it, by the checker's words.
// Each is a rule of the design, with its reason beside it in the checker or in spec chapter
// 8. A refusal in other words fails this test.
const ON_PURPOSE = [
  // Types: SQLite converts without a word, and what it makes of `'x' + 1` is 1.
  /beside `(text|integer|real)`/, /, and this is (text|`)/, /whole number or a comparison/, /is always null/,
  /says what type this/, /can't be null/, /comparing with `null`/, /needs a value: it/,
  // Groups: SQLite takes any row's value.
  /differ from row to row|many a `/, /reads only the query around it/,
  // Names that would mean another thing than they seem to.
  /are called `/, /already a table/, /isn't known here yet/, /joined later/, /before it is defined/, /letters a to z/,
  /this column needs a name/, /could be a column of more than one/, /belong to the tools/, /set twice|given twice/,
  // What a change does to every row, and what does nothing at all.
  /every row of the table/, /for every row, so/, /so no row can be in conflict/, /this list is empty/,
  // Parts of SQL left out.
  /isn't in Cairn's SQL|aren't in Cairn's SQL/, /isn't a function Cairn's SQL has/, /isn't called like this/,
  /isn't given a group of rows/, /date's format and its changes/, /later version of Cairn/, /takes \d+ or more values/,
  /isn't a number Cairn's SQL/, /too large to store/, /one character in quotes/, /^`iif` takes 3/, /(no|has a) column `(rowid|oid|_rowid_)`/, /no table `(pragma_|json_)/,
  /isn't the number of a selected/, /has no place in Cairn's SQL/, /sorted by a selected column/,
  /`having` is for groups/, /has no type `/, /can't stand in `order by`/, /nested too deeply/,
  // Node runs the first statement and says nothing of the rest.
  /a query is one statement/,
  // SQLite drops what follows `0 and` before it looks a name up.
  /no table here to have a column/,
  // Left out by its grammar, which is smaller than SQLite's.
  /^expected /,
];

let failures = 0;
const fail = (what, why) => {
  failures++;
  if (failures <= 40) console.log(`FAIL ${what}\n     ${why}`);
};

/** The checker's answers to a schema and the queries on it. */
function ask(requests) {
  const input = requests.map((r) => JSON.stringify(r)).join("\n");
  const run = spawnSync(checker, { input, encoding: "utf8", maxBuffer: 1 << 30 });
  if (run.status !== 0) {
    console.error(run.stderr);
    throw new Error(`the checker stopped: ${run.status ?? run.signal}`);
  }
  return run.stdout.trimEnd().split("\n").map((line) => JSON.parse(line));
}
const migrations = (texts) => ({ migrations: texts.map((text, i) => ({ number: i + 1, name: `000${i + 1}`, text })) });
/** `{}` and `{list}` are holes. */
const parts = (sql) => {
  const texts = sql.split(/\{\w*\}/);
  return { parts: texts.flatMap((t, i) => (i ? [null, t] : [t])) };
};

/** A database after some migrations, or why it isn't one. */
function open(texts) {
  const db = new DatabaseSync(":memory:");
  for (const text of texts) {
    try {
      // As the documentation has it for a change of a table others refer to.
      db.exec("pragma foreign_keys = off; begin;");
      db.exec(text);
      db.exec("commit; pragma foreign_keys = on;");
    } catch (e) {
      return { error: e.message };
    }
  }
  return { db };
}

// ---- Migrations ----

for (const texts of [shop, wide, ...goodMigrations]) {
  const name = texts.at(-1);
  const [answer] = ask([migrations(texts)]);
  const { db, error } = open(texts);
  if (error) fail(name, `SQLite: ${error}`);
  else if (answer.errors) fail(name, `Cairn: ${answer.errors[0].message}`);
  else {
    const theirs = db.prepare("select name from sqlite_schema where type = 'table' and name not like 'sqlite_%' order by lower(name)").all();
    const told = theirs.map(({ name }) => {
      const columns = db.prepare(`select * from pragma_table_info('${name}')`).all();
      return `${name}(${columns.map((c) => `${c.name} ${c.type.toLowerCase().replace(/^int$/, "integer")}${c.pk ? ` key${c.pk}` : c.notnull ? " not null" : ""}`)})`;
    });
    const ours = answer.tables.map((t) => `${t.name}(${t.columns.map((c) => {
      const key = t.key.indexOf(c.name) + 1;
      return `${c.name} ${c.type}${key ? ` key${key}` : c.null ? "" : " not null"}`;
    })})`);
    if (told.join("\n") !== ours.join("\n")) fail(name, `SQLite has ${told}, and Cairn ${ours}`);
  }
}
for (const texts of badMigrations) {
  const [answer] = ask([migrations(texts)]);
  if (!answer.errors) fail(texts.at(-1), "Cairn takes this migration");
  if (!open(texts).error) fail(texts.at(-1), "SQLite takes this migration: it belongs in strictMigrations");
}
for (const [texts, words] of strictMigrations) {
  const [answer] = ask([migrations(texts)]);
  const message = answer.errors?.[0].message;
  if (!message) fail(texts.at(-1), "Cairn takes this migration");
  else if (!words.split("|").some((w) => message.includes(w))) fail(texts.at(-1), `Cairn says: ${message}`);
}

// ---- Queries ----

const INTEGERS = [0, 1, 2, 3, 5, 10, 11, -1, -7, 100];
const REALS = [0, 0.5, 1, -1.25, 2, 3.5, 10, 99.9];
const TEXTS = ["", "a", "b", "A", "Ada", "x y", "10", "2.5", "it's", "é", "%", "new", "paid"];

/** A database of a schema with rows in it, and what it takes to ask it things. */
class Database {
  constructor(texts, answer, r) {
    this.db = open(texts).db;
    this.empty = open(texts).db;
    this.r = r;
    this.tables = answer.tables;
    this.reachable = new Map();
    for (const { name } of this.tables) {
      const table = name.toLowerCase();
      const linked = (list) => list.map((k) => k.toLowerCase());
      const out = linked(this.db.prepare(`select "table" as t from pragma_foreign_key_list('${name}')`).all().map((k) => k.t));
      for (const other of out) {
        this.reachable.set(other, [...(this.reachable.get(other) ?? []), table]);
        this.reachable.set(table, [...(this.reachable.get(table) ?? []), other]);
      }
    }
    this.fill();
    for (const db of [this.db, this.empty]) {
      db.setAuthorizer((action, one, two) => {
        this.seen.push([action, one, two]);
        return constants.SQLITE_OK;
      });
    }
    this.seen = [];
  }

  value(type) {
    if (type === "integer") return BigInt(this.r.pick(INTEGERS));
    return this.r.pick(type === "real" ? REALS : TEXTS);
  }

  fill() {
    // Off, or few rows would find the one they refer to.
    this.db.exec("pragma foreign_keys = off");
    for (const t of this.tables) {
      for (let tries = 0, made = 0; tries < 1000 && made < 20; tries++) {
        const values = t.columns.map((c) => (c.null && this.r.chance(0.3) ? null : this.value(c.type)));
        try {
          this.db.prepare(`insert into "${t.name}" values (${values.map(() => "?")})`).run(...values);
          made++;
        } catch {
          // A key taken, or a `check`: another row will do.
        }
      }
    }
    this.db.exec("pragma foreign_keys = on");
    for (const t of this.tables) {
      const { n } = this.db.prepare(`select count(*) as n from "${t.name}"`).get();
      if (n < 3) throw new Error(`${t.name} has ${n} rows`);
    }
  }

  prepares(sql) {
    try {
      this.db.prepare(sql.replace(/\{\w*\}/g, "?"));
      return null;
    } catch (e) {
      return e.message;
    }
  }

  /** What is wrong with an answer, or `null`. */
  wrong(answer) {
    this.seen = [];
    let statement;
    try {
      statement = this.db.prepare(answer.sql);
    } catch (e) {
      return `SQLite doesn't prepare it: ${e.message}`;
    }
    const names = statement.columns().map((c) => c.name).join("|");
    if (names !== answer.columns.map((c) => c.name).join("|")) {
      return `SQLite's columns are ${names}, and Cairn's ${answer.columns.map((c) => c.name).join("|")}`;
    }
    return this.touched(answer) ?? this.rows(answer);
  }

  /** What SQLite's authorizer saw, against the kind and the tables. */
  touched(answer) {
    const named = new Map(answer.tables.map((t) => [t.name.toLowerCase(), t.kind]));
    const near = new Set([...named.keys()]);
    for (const name of near) (this.reachable.get(name) ?? []).forEach((n) => near.add(n));
    const wrote = new Set();
    const read = new Set();
    for (const [action, one, two] of this.seen) {
      const table = one?.toLowerCase();
      switch (action) {
        case constants.SQLITE_SELECT: break;
        case constants.SQLITE_FUNCTION: used.add(two); break;
        case constants.SQLITE_READ: read.add(table); break;
        case constants.SQLITE_INSERT:
        case constants.SQLITE_UPDATE:
        case constants.SQLITE_DELETE: wrote.add(table); break;
        default: return `SQLite was asked for action ${action} (${one}, ${two})`;
      }
    }
    const wrongly = [...wrote].find((t) => named.get(t) !== "write" && !(answer.kind === "write" && near.has(t)));
    if (wrongly) return `SQLite writes ${wrongly}, and Cairn doesn't say so`;
    if ((wrote.size > 0) !== (answer.kind === "write")) return `Cairn says ${answer.kind}, and SQLite wrote ${[...wrote]}`;
    const quietly = [...named].find(([t, kind]) => kind === "write" && !wrote.has(t));
    if (quietly) return `Cairn says it writes ${quietly[0]}, and SQLite doesn't`;
    // `json_each` is Cairn's own, for a list; "" is a subquery's.
    const lists = answer.params.some((p) => p.list);
    const unsaid = [...read].find((t) => t && !named.has(t) && !(lists && t === "json_each")
      && !this.temporary(t) && !(answer.kind === "write" && near.has(t)));
    return unsaid ? `SQLite reads ${unsaid}, and Cairn doesn't say so` : null;
  }

  /** A subquery's or a `with`'s name, which the authorizer gives like a table's. */
  temporary(name) {
    return !this.tables.some((t) => t.name.toLowerCase() === name);
  }

  /** Runs it on a few values, with rows in the tables and without. */
  rows(answer) {
    for (const db of [this.db, this.db, this.db, this.empty]) {
      const values = answer.params.map((p) => {
        if (p.list) {
          const list = Array.from({ length: this.r.below(4) }, () => this.value(p.type));
          return JSON.stringify(list, (_, v) => (typeof v === "bigint" ? Number(v) : v));
        }
        return p.null && this.r.chance(0.4) ? null : this.value(p.type);
      });
      // Past 64 bits SQLite goes on with a `real`, which a program is told of as `Failed`
      // (chapter 8): that depends on the values, and no type could say it.
      const vast = /\d{19}/.test(answer.sql + show(values));
      const before = db.prepare("select total_changes() as n").get().n;
      db.exec("savepoint test");
      let rows;
      try {
        const statement = db.prepare(answer.sql);
        statement.setReadBigInts(true);
        statement.setReturnArrays(true);
        // Enough to see each kind of row: joins made at random can have millions.
        rows = [];
        for (const row of statement.iterate(...values)) {
          rows.push(row);
          if (rows.length === 500) break;
        }
        ran++;
      } catch (e) {
        // By its number, as Cairn goes by, and not by its words: once they came out garbled.
        const constraint = (e.errcode & 0xff) === 19;
        // A `limit` below zero is written as text, which is no limit (decision 0141).
        const mismatch = (e.errcode & 0xff) === 20 && (vast || / < 0 then 'x' else /.test(answer.sql));
        // An `update` that joins a column's texts into that column can double it with each row.
        const long = (e.errcode & 0xff) === 18;
        if (!constraint && !mismatch && !long && !/pattern too complex/.test(e.message)) return `run on ${show(values)}: ${e.message}`;
        rows = [];
        stopped++;
      } finally {
        db.exec("rollback to test; release test");
      }
      if (answer.kind === "read" && db.prepare("select total_changes() as n").get().n !== before) return "it changed something";
      for (const row of rows) {
        for (const [i, c] of answer.columns.entries()) {
          const v = row[i];
          seenRows++;
          const is = v === null ? "null" : typeof v === "bigint" ? "integer" : typeof v === "number" ? "real" : "text";
          const fits = v === null ? c.null : is === c.type || (c.type === "real" && is === "integer") || (c.type === "integer" && is === "real" && vast);
          if (!fits) return `${c.name} is said to be ${c.type}${c.null ? " or null" : ""}, and on ${show(values)} it was ${is} (${v})`;
        }
      }
    }
    return null;
  }
}
/** Whether a `with` is never read: SQLite then doesn't look at what is in it. */
const unread = (sql) =>
  [...sql.matchAll(/(?:^with|,) (\w+)(?: ?\([\w, ]+\))? as ?\(/gi)].some(([, name]) => !new RegExp(`(from|join|,) ${name}\\b(?! ?(\\([\\w, ]+\\) ?)?as ?\\()`, "i").test(sql));
/** The same query, with a value to come where one is false whatever the rows are. SQLite drops all
    that such a thing is `and`ed to before it looks at it, a column that isn't there included. */
const undecided = (sql) =>
  sql
    .replace(/(?<![\w.'{])(?:\d+(?:\.\d+)?|'[^']*')(?= is null\b)/gi, "{}")
    .replace(/\band (?:0|false)\b(?!\.)|(?<![\w.])(?:0|false) and\b/gi, (m) => m.replace(/0|false/i, "{}"));
/** Whether what has no such column is a name two tables have, one in a query inside the other's.
    SQLite then looks at the outer one, and Cairn doesn't: it would mean another than it seems to. */
const hidden = (sql, answer) =>
  answer.errors.some((e) => {
    const name = /^`(\w+)` has no column `/.exec(e.message)?.[1];
    return name !== undefined && [...sql.matchAll(new RegExp(`(?:\\bas|[\\w)]) ${name}\\b(?= (?:on|where|join|left|cross|group|order|limit)\\b|[,)]| ?$)`, "gi"))].length > 1;
  });
const show = (values) => JSON.stringify(values, (_, v) => (typeof v === "bigint" ? Number(v) : v));

const used = new Set();
let ran = 0;
let stopped = 0;
let seenRows = 0;
const r = random(seed);
const [shopAnswer, wideAnswer] = [shop, wide].map((s) => ask([migrations(s)])[0]);
const databases = [new Database(shop, shopAnswer, r), new Database(wide, wideAnswer, r)];
const [shopDb] = databases;
const first = (answer) => answer.errors[0].message;

const known = [...good, ...bad, ...strict.map((s) => s[0]), ...holes.map((h) => h[0])];
const answers = ask([migrations(shop), ...known.map(parts)]).slice(1);
known.forEach((sql, i) => {
  const answer = answers[i];
  for (const e of answer.errors ?? []) {
    // Where an error points, and what its fix changes, has to be in the part it names.
    for (const at of [e.at, e.fix?.at].filter(Boolean)) {
      const part = parts(sql).parts[at.part];
      const length = Buffer.byteLength(part ?? "");
      if (part === undefined || at.start > at.end || at.end > length) fail(sql, `"${e.message}" points at ${show(at)}`);
    }
  }
  if (i < good.length) {
    const wrong = answer.errors ? `Cairn: ${first(answer)}` : shopDb.wrong(answer);
    if (wrong) fail(sql, wrong);
    return;
  }
  const said = strict[i - good.length - bad.length] ?? holes[i - good.length - bad.length - strict.length];
  if (!answer.errors) {
    // A list where one value stands is for the type checker to refuse.
    if (said?.[1] !== "") fail(sql, `Cairn takes it, as ${answer.sql}`);
  } else if (i < good.length + bad.length) {
    if (!shopDb.prepares(sql)) fail(sql, `SQLite takes it, and Cairn says: ${first(answer)}`);
  } else if (!said[1].split("|").some((w) => answer.errors.some((e) => e.message.includes(w)))) {
    fail(sql, `Cairn says: ${first(answer)}`);
  }
});

// What no check of the text can rule out (the head of sql/mod.rs says so): whoever reads
// the rows has to look at each value. If SQLite stops doing one of these, say so there.
for (const [sql, said, is] of [
  ["select 9223372036854775807 + 1 as x", "integer", 9223372036854775808],
  ["select 1e308 * 10 - 1e308 * 10 as x", "real", null],
  ["select coalesce(null, 1, 2.5) as x", "real", 1],
]) {
  const [, answer] = ask([migrations(shop), parts(sql)]);
  const { x } = shopDb.db.prepare(answer.sql).get();
  if (answer.columns[0].type !== said || answer.columns[0].null || x !== is) fail(sql, `it is ${x}, and said to be ${show(answer.columns[0])}`);
}

// ---- Queries made at random ----

const tally = new Map();
let taken = 0;
let refused = 0;
const told = { warnings: 0, indexes: 0, proved: 0 };
/**
 * What `cairn db plans` says of queries the checker takes (decision 0137): it has something to
 * say of each, whatever it is, and every index it names is one a migration may make.
 */
function plans(texts, queries, reserved) {
  const source = (f) => readFileSync(join(root, "crates/cairn-compiler/src/codegen", f), "utf8");
  const own = source("db.mjs").split("// @region db-migrate")[1].split("// @end db-migrate")[0].replace(/^.*\n/, "");
  const given = { does: "plans", queries: queries.map(({ sql, does, looks }, i) => ({ sql, does, looks, at: [["made.crn", i + 1, 1]] })), migrations: migrations(texts).migrations, reserved, json: true, needs: "" };
  const input = `const GIVEN = ${JSON.stringify(given)};\n${source("db-sqlite.mjs").replace(/^export \{.*$/gm, "")}\n${own}${source("db-command.mjs")}`;
  const run = spawnSync(process.execPath, ["--input-type=module", "-"], { input, encoding: "utf8", maxBuffer: 1 << 30 });
  if (run.status !== 0) return fail("cairn db plans", run.stderr.slice(-600));
  const said = JSON.parse(run.stdout);
  if (said.queries !== queries.length) fail("cairn db plans", `${said.queries} queries of ${queries.length}`);
  told.warnings += new Set(said.warnings.map((w) => w.sql)).size;
  const makes = [...new Set(said.warnings.flatMap((w) => w.indexes))];
  told.indexes += makes.length;
  for (const [i, answer] of ask(makes.map((text) => migrations([...texts, text]))).entries()) {
    if (answer.errors) fail(makes[i], `Cairn: ${first(answer)}`);
    const { error } = open([...texts, makes[i]]);
    if (error) fail(makes[i], `SQLite: ${error}`);
  }
  // SQLite's plan again, read here by itself: with the indexes there, what was said to end has
  // ended; and where nothing was said, nothing is read whole that plainly need not be.
  const { db } = open(texts);
  // A query in brackets that is asked for twice, as `(select ...) between y and y` asks once for
  // each side of an index's range, is in the plan twice under one number, and counts once.
  const plan = (sql) => {
    const [seen, gone] = [new Set(), new Set()];
    return db.prepare(`explain query plan ${sql}`).all().filter((r) => {
      const again = /SUBQUERY \d+$/.test(r.detail) && seen.has(r.detail);
      seen.add(r.detail);
      if (again || gone.has(r.parent)) gone.add(r.id);
      return !gone.has(r.id);
    });
  };
  const scans = (rows) => rows.filter((r) => /^SCAN \w+/.test(r.detail) && !/ VIRTUAL TABLE /.test(r.detail));
  // An index SQLite makes for the one query is a read of the whole table too. Of a query in brackets
  // that is in the plan twice, one may have that where the other has a `SCAN` (seed 626).
  const made = (rows) => rows.filter((r) => /AUTOMATIC/.test(r.detail)).length;
  // How many parts of it sort what they read, beginning at a table read whole. One found by an
  // index for each side of an `or` isn't, and is listed under a line of its own; nor is what a
  // query in brackets gives, where the names of the tables are known.
  const sorts = (rows, names) => rows.filter((r) => r.detail === "USE TEMP B-TREE FOR ORDER BY" && scans(rows).filter((s) => names === undefined || names.has(/^SCAN (\w+)/.exec(s.detail)[1].toLowerCase())).includes(rows.find((s) => s.parent === r.parent && /^(SCAN|SEARCH|MULTI-INDEX OR)\b/.test(s.detail)))).length;
  const builds = (rows, names) => rows.filter((r) => /AUTOMATIC/.test(r.detail) && names.has(/^SEARCH (\w+)/.exec(r.detail)?.[1].toLowerCase())).length;
  for (const { sql, message, indexes } of said.warnings.filter((w) => w.indexes.length > 0)) {
    const { sql: full, looks } = queries.find((q) => q.sql.replace(/\s+/g, " ").trim() === sql);
    const called = new Set(looks.flatMap((l) => l.from.map(([name]) => name.toLowerCase())));
    const before = plan(full);
    db.exec(`begin; ${indexes.join(" ")}`);
    const after = plan(full);
    const tables = new Set(looks.flatMap((l) => l.from.filter(([, table]) => db.prepare("select 1 from sqlite_schema where type = 'table' and lower(name) = lower(?)").get(table) !== undefined).map(([name]) => name.toLowerCase())));
    const count = /^reads and sorts/.test(message) ? (rows) => sorts(rows, tables) : /^makes an index/.test(message) ? (rows) => builds(rows, tables) : /greatest/.test(message) ? (rows) => rows.filter((r) => /^SEARCH \w+$/.test(r.detail) && called.has(r.detail.slice(7).toLowerCase())).length : (rows) => scans(rows).length + made(rows);
    const still = count(after) >= count(before);
    if (still) fail(sql, `it ${message}, and ${indexes.join(" ")} doesn't end that: ${after.map((r) => r.detail).join("; ")}`);
    told.proved++;
    db.exec("rollback");
  }
  const heard = new Set(said.warnings.map((w) => w.sql));
  for (const { sql, does, looks } of queries) {
    if (does !== "select" || heard.has(sql.replace(/\s+/g, " ").trim())) continue;
    if (looks.length !== 1 || / (group by|having|union|intersect|except) /i.test(sql.replace(/\s+/g, " "))) continue;
    const rows = plan(sql);
    if (/\blimit\b/i.test(sql) && sorts(rows) > 0) fail(sql, `nothing is said of it, and it sorts all it reads: ${rows.map((r) => r.detail).join("; ")}`);
    // One table, and a condition on a column of it.
    const [{ from, equal, range, either }] = looks;
    if (from.length === 1 && scans(rows).length > 0 && equal.length + range.length + either.length > 0) fail(sql, `nothing is said of it: ${rows.map((r) => r.detail).join("; ")}`);
  }
}
for (const [n, database] of databases.entries()) {
  const shape = Object.fromEntries(database.tables.filter((t) => t.name !== "odd").map((t) => [t.name, t.columns.map((c) => [c.name, c.type])]));
  const make = statements(r, shape);
  const words = [...new Set([...good, ...strict.map((s) => s[0])].join(" ").match(/\w+|[^\s\w]/g))].filter((w) => !"{}'\"`[]?:@$".includes(w));
  const made = Array.from({ length: count / 2 }, make);
  const near = n === 0 ? good : made;
  for (let i = 0; i < count / 2; i++) made.push(mutate(r, r.pick(near), words));
  const [{ reserved }, ...replies] = ask([migrations(n ? wide : shop), ...made.map(parts)]);
  // Each query taken, for `cairn db plans` below.
  const read = [];
  made.forEach((sql, i) => {
    const answer = replies[i];
    if (!answer.errors) {
      taken++;
      read.push(answer);
      const wrong = database.wrong(answer);
      if (wrong) fail(sql, wrong);
      return;
    }
    refused++;
    if (database.prepares(sql)) return;
    const why = ON_PURPOSE.find((w) => answer.errors.some((e) => w.test(e.message)));
    if (!why && (unread(sql) || hidden(sql, answer) || database.prepares(undecided(sql)))) return;
    if (!why) fail(sql, `SQLite takes it, and Cairn says: ${first(answer)}`);
    else {
      tally.set(why, (tally.get(why) ?? 0) + 1);
      if (process.env.SHOW && why.source.includes(process.env.SHOW)) console.log(sql);
    }
  });
  plans(n ? wide : shop, read, reserved);
}

console.log(`${told.warnings} of the ${taken} read more the more rows there are, and ${told.indexes} indexes end that, which SQLite's own plan said ${told.proved} times`);
console.log(`${known.length} known queries (${good.length} taken, ${bad.length} refused by both, ${strict.length + holes.length} refused on purpose), ${3 + goodMigrations.length - 1 + badMigrations.length + strictMigrations.length} sets of migrations`);
console.log(`${taken + refused} made at random with seed ${seed}: ${taken} taken, ${refused} refused, of which SQLite takes ${[...tally.values()].reduce((a, b) => a + b, 0)}`);
console.log(`${ran} runs, ${stopped} more stopped by a constraint, a pattern or a limit; ${seenRows} values looked at`);
console.log(`functions SQLite was asked for: ${[...used].sort().join(" ")}`);
if (process.argv.includes("--reasons")) {
  for (const [why, n] of [...tally].sort((a, b) => b[1] - a[1])) console.log(`${String(n).padStart(6)}  ${why.source}`);
}
if (failures) {
  console.log(`${failures} failures`);
  process.exit(1);
}
console.log("sql: ok");
