// Holds what the SQL checker says of owners (decision 0129) to the real SQLite. A statement
// it takes as tied to one customer must neither show nor change another's rows, and must not
// even depend on them. So each statement made at random that it takes is run on two
// databases which hold the same rows of Ana's and different ones of everybody else's:
//
//   - a read gives the same rows on both;
//   - a change changes as many rows, gives the same ones back, or fails with the same error,
//     leaves Ana's rows the same on both, and leaves everybody else's as they were.
//
//   cargo build -p cairn-compiler --example sql_check
//   node scripts/test-owners.mjs [--checker path] [--seed 1] [--count 40000]

import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { random } from "./sql/generate.mjs";

const option = (name, otherwise) => {
  const at = process.argv.indexOf(`--${name}`);
  return at > 0 ? process.argv[at + 1] : otherwise;
};
const root = resolve(import.meta.dirname, "..");
const checker = resolve(option("checker", join(root, "target/debug/examples/sql_check")));
const seed = Number(option("seed", 1));
const count = Number(option("count", 40000));
if (!existsSync(checker)) {
  console.error(`no ${checker}: run \`cargo build -p cairn-compiler --example sql_check\``);
  process.exit(2);
}

// Two of the same tables. In the first, whatever a foreign key does falls on rows of the same
// owner's. In the second it may fall on anybody's, and an index takes `Ana` for `ana`.
const migration = (tidy) => `
create table customers (id text primary key, name text not null, email text not null unique) strict;
create table orders (id integer primary key, customer text not null references customers (id) on delete cascade on update cascade, number integer not null, note text, unique (customer, number)) strict;
create table items (name text primary key, price integer not null) strict;
create table lines (id integer primary key, order_id integer not null references orders (id) on delete cascade, item text not null references items (name) ${tidy ? "" : "on delete cascade on update cascade"}, copies integer not null) strict;
create table notes (id integer primary key, line_id integer references lines (id) on delete cascade, said text not null) strict;
create table cards (id integer primary key references orders (id) on delete cascade, said text) strict;
create table tickets (id integer primary key, customer text references customers (id) on delete cascade on update cascade, order_id integer references orders (id) ${tidy ? "" : "on delete set null"}, body text, unique (customer, body)) strict;
create table parcels (id integer primary key, customer text not null, number integer not null, said text, foreign key (customer, number) references orders (customer, number) on delete cascade on update cascade) strict;
create table stars (id integer primary key, customer text not null default 'bob' references customers (id) on delete ${tidy ? "cascade" : "set default"}, given integer not null) strict;
${tidy ? "" : "create unique index orders_any_case on orders (customer collate nocase, number);"}
-- owned: customers.id by Customer
-- owned: orders.customer by Customer
-- owned: lines.order_id through orders
-- owned: notes.line_id through lines
-- owned: cards.id through orders
-- owned: tickets.customer through customers
-- owned: parcels.customer by Customer
-- owned: stars.customer by Customer
-- owned: items by everyone
`;
// Ana's rows, which both databases have. Each table's largest number is hers, so a row
// SQLite numbers itself gets the same number on both. The next card's is another's order.
const ANA = `
insert into items values ('mug', 1), ('cup', 2), ('pot', 3), ('ana', 4), ('x', 5);
insert into customers values ('ana', 'Ana', 'a@x');
insert into orders values (1, 'ana', 1, 'mug'), (3, 'ana', 2, null), (90, 'ana', 5, 'ana');
insert into lines values (1, 1, 'mug', 1), (4, 3, 'cup', 2), (5, 1, 'pot', 3), (90, 90, 'mug', 1);
insert into notes values (1, 1, 'mug'), (3, 4, 'bob'), (90, 90, 'x');
insert into cards values (1, 'mug'), (3, 'ana');
insert into tickets values (1, 'ana', 1, 'mug'), (2, 'ana', null, 'x'), (90, 'ana', 90, 'bob');
insert into parcels values (1, 'ana', 1, 'mug'), (90, 'ana', 2, 'x');
insert into stars values (1, 'ana', 5), (90, 'ana', 1);
`;
// Everybody else's: other rows by the same numbers and addresses. Whether one of those is
// taken, or refers to a row of hers, is the one thing a key tells anybody (docs/database.md),
// so it is the same on both.
const OTHERS = [
  `insert into customers values ('bob', 'Bob', 'b@x'), ('cat', 'ana', 'c@x'), ('mug', 'mug', 'mug'), ('Ana', 'x', 'x@x');
   insert into orders values (2, 'bob', 1, 'mug'), (4, 'bob', 3, 'bob'), (5, 'cat', 2, null), (6, 'cat', 4, 'ana'), (7, 'Ana', 3, 'x'), (8, 'Ana', 4, 'cup'), (9, 'Ana', 6, 'pot');
   insert into lines values (2, 2, 'mug', 1), (3, 4, 'cup', 5), (6, 5, 'pot', 2), (7, 2, 'ana', 1);
   insert into notes values (2, 2, 'mug'), (4, 3, 'cup'), (5, null, 'pot'), (6, 7, 'x');
   insert into cards values (2, 'mug');
   insert into tickets values (3, 'bob', 1, 'mug'), (4, 'cat', 4, 'pot'), (5, null, 2, 'ana'), (6, 'bob', 90, 'ana');
   insert into parcels values (2, 'bob', 1, 'cup'), (3, 'cat', 2, 'mug');
   insert into stars values (2, 'bob', 2), (3, 'cat', 3);`,
  `insert into customers values ('bob', 'Rob', 'c@x'), ('cat', 'Cat', 'mug'), ('mug', 'ana', 'b@x'), ('Ana', 'y', 'x@x');
   insert into orders values (2, 'mug', 90, 'cup'), (4, 'cat', 1, 'ana'), (5, 'bob', 2, 'x'), (6, 'bob', 1, null), (7, 'Ana', 3, 'mug'), (8, 'Ana', 4, null), (9, 'Ana', 6, 'ana');
   insert into lines values (2, 5, 'pot', 4), (3, 6, 'mug', 1), (6, 4, 'ana', 3), (7, 2, 'cup', 2);
   insert into notes values (2, 7, 'pot'), (4, 6, 'ana'), (5, null, 'mug'), (6, 3, 'cup');
   insert into cards values (2, 'ana');
   insert into tickets values (3, 'cat', 1, 'x'), (4, 'bob', 2, 'cup'), (5, null, 2, 'ana'), (6, 'mug', 90, 'mug');
   insert into parcels values (2, 'mug', 90, 'x'), (3, 'bob', 1, 'ana');
   insert into stars values (2, 'mug', 4), (3, 'bob', 1);`,
];
const TABLES = {
  customers: { id: "text", name: "text", email: "text" },
  orders: { id: "integer", customer: "text", number: "integer", note: "text" },
  lines: { id: "integer", order_id: "integer", item: "text", copies: "integer" },
  notes: { id: "integer", line_id: "integer", said: "text" },
  cards: { id: "integer", said: "text" },
  tickets: { id: "integer", customer: "text", order_id: "integer", body: "text" },
  parcels: { id: "integer", customer: "text", number: "integer", said: "text" },
  stars: { id: "integer", customer: "text", given: "integer" },
  items: { name: "text", price: "integer" },
};
// What a table is tied by: its column, and the column of another that is the same thing.
const LINKS = [["orders", "customer", "customers", "id"], ["lines", "order_id", "orders", "id"], ["notes", "line_id", "lines", "id"], ["cards", "id", "orders", "id"], ["tickets", "customer", "customers", "id"], ["parcels", "customer", "customers", "id"], ["stars", "customer", "customers", "id"]];
const OWNER = { customers: "id", orders: "customer", tickets: "customer", parcels: "customer", stars: "customer" };

const r = random(seed);
const chance = (p) => r.below(1000) < p * 1000;
let named = 0;

/** What `source` can be called by, with its columns' types. */
const table = (scope, name = r.pick(Object.keys(TABLES))) => ({ name: `t${named++}`, of: name, columns: TABLES[name], scope });

function column(scope, type) {
  const all = scope.flatMap((s) => Object.entries(s.columns).filter(([, t]) => !type || t === type).map(([c, t]) => [`${s.name}.${c}`, t]));
  return all.length ? r.pick(all) : null;
}

const value = (type) => (type === "text" ? r.pick(["{}", "'mug'", "'ana'", "'bob'"]) : r.pick(["{}", "1", "2", "4", "5"]));

/** One thing a row is held to. `here` are the tables of this `select`, `scope` all in sight. */
function part(here, scope, deep) {
  const mine = here.filter((s) => OWNER[s.of]);
  const linked = here.filter((s) => LINKS.some((l) => l[0] === s.of));
  const which = r.below(100);
  if (which < 34 && mine.length) {
    const s = r.pick(mine);
    const [a, b] = [`${s.name}.${OWNER[s.of]}`, "{me}"];
    return r.pick([`${a} = ${b}`, `${b} = ${a}`, `${a} is ${b}`, `${a} == ${b}`]);
  }
  if (which < 62 && linked.length) {
    const s = r.pick(linked);
    const [, link, to, key] = LINKS.find((l) => l[0] === s.of);
    const others = scope.filter((o) => o !== s && (o.of === to || o.of === s.of));
    if (others.length && chance(0.7)) {
      const o = r.pick(others);
      // Now and then another column of the right type, which says nothing of whose it is.
      const other = chance(0.15) ? column([o], TABLES[s.of][link])[0] : `${o.name}.${o.of === to ? key : link}`;
      const [a, b] = chance(0.5) ? [`${s.name}.${link}`, other] : [other, `${s.name}.${link}`];
      return `${a} ${chance(0.15) ? "is" : "="} ${b}`;
    }
    if (deep > 0) {
      const inner = table(scope, chance(0.9) ? to : s.of);
      const given = chance(0.9) ? (inner.of === to ? key : link) : Object.keys(inner.columns)[0];
      const where = condition([inner], [...scope, inner], deep - 1);
      const one = `select ${inner.name}.${given} from ${inner.of} ${inner.name} where ${where}`;
      if (chance(0.2)) {
        const again = table(scope, chance(0.8) ? inner.of : undefined);
        const other = again.of === inner.of ? `${again.name}.${given}` : (column([again], TABLES[inner.of][given]) ?? [value(TABLES[inner.of][given])])[0];
        const more = `select ${other} from ${again.of} ${again.name} where ${condition([again], [...scope, again], deep - 1)}`;
        return `${s.name}.${link} in (${one} ${r.pick(["union", "union all", "intersect", "except"])} ${more})`;
      }
      if (chance(0.15)) {
        const both = one.replace(" from ", ` as k, ${inner.name}.${r.pick(Object.keys(inner.columns))} as j from `);
        return `${s.name}.${link} in (select z.k from (${both}) z${chance(0.5) ? " where z.j is not null" : ""})`;
      }
      if (chance(0.15)) {
        const first = chance(0.7) ? given : Object.keys(inner.columns)[0];
        const alone = condition([inner], [inner], deep - 1);
        const y = `with y (a, b) as (select ${first}, ${given} from ${inner.of} ${inner.name} where ${alone})`;
        return `${s.name}.${link} ${r.pick(["in", "in", "not in"])} (${y} select y.${r.pick(["a", "b"])} from y)`;
      }
      if (chance(0.1)) return `${s.name}.${link} in (${one} group by ${inner.name}.${given}${chance(0.5) ? " having count(*) > 0" : ""})`;
      return chance(0.6) ? `${s.name}.${link} in (${one})` : `${s.name}.${link} = (${one} order by ${inner.name}.id limit 1)`;
    }
  }
  if (which < 72 && deep > 0) {
    const inner = table(scope);
    return `${chance(0.2) ? "not " : ""}exists (select 1 from ${inner.of} ${inner.name} where ${condition([inner], [...scope, inner], deep - 1)})`;
  }
  const [a, type] = column(chance(0.8) ? here : scope);
  if (chance(0.45)) return `${a} ${r.pick(["=", "=", "is", "<>", "<="])} ${column(scope, type)[0]}`;
  if (chance(0.2)) return `${a} is ${chance(0.5) ? "not " : ""}null`;
  return `${a} ${r.pick(["=", "=", "<>", ">="])} ${value(type)}`;
}

function condition(here, scope, deep) {
  const parts = Array.from({ length: 1 + r.below(3) }, () => {
    const one = part(here, scope, deep);
    if (chance(0.06)) return `not (${one})`;
    return chance(0.1) ? `(${one} or ${part(here, scope, deep)})` : one;
  });
  return parts.join(" and ");
}

/** `from`, with one table or several. */
function from(scope, deep, withs) {
  const here = [];
  let text = "";
  const n = 1 + r.below(3);
  for (let i = 0; i < n; i++) {
    let source = table(scope, i && chance(0.6) ? near(here) : undefined);
    let what = source.of;
    if (withs.length && chance(0.4)) {
      const w = r.pick(withs);
      [source, what] = [{ ...w, name: `t${named++}` }, w.name];
    } else if (deep > 0 && chance(0.2)) {
      const { text: inner, columns, of } = rows(scope, deep - 1, []);
      [source, what] = [{ name: `t${named++}`, of, columns }, `(${inner})`];
    }
    here.push(source);
    const all = [...scope, ...here];
    if (i === 0) text = `${what} ${source.name}`;
    else if (chance(0.15)) text += `, ${what} ${source.name}`;
    else text += ` ${chance(0.35) ? "left join" : "join"} ${what} ${source.name} on ${condition(chance(0.75) ? [source] : here, all, deep - 1)}`;
  }
  return { here, text };
}

const near = (here) => {
  const to = here.flatMap((s) => LINKS.flatMap((l) => (l[0] === s.of ? [l[2], l[0]] : l[2] === s.of ? [l[0]] : [])));
  return to.length ? r.pick(to) : undefined;
};

/** A `select` that keeps the columns of one table under their own names, for `from`. */
function rows(scope, deep, withs) {
  const { here, text } = from(scope, deep, withs);
  const s = r.pick(here);
  const where = chance(0.9) ? ` where ${condition(here, [...scope, ...here], deep)}` : "";
  const one = `select ${s.name}.* from ${text}${where}`;
  if (deep > 0 && chance(0.15) && TABLES[s.of]) {
    const other = table(scope, s.of);
    const more = `select * from ${s.of} ${other.name} where ${condition([other], [...scope, other], deep - 1)}`;
    return { text: `${one} ${r.pick(["union", "union all", "intersect", "except"])} ${more}`, columns: s.columns, of: s.of };
  }
  return { text: one, columns: s.columns, of: s.of };
}

function read() {
  named = 0;
  const withs = [];
  let before = "";
  if (chance(0.15)) {
    const w = rows([], 1, []);
    withs.push({ name: "w", of: w.of, columns: w.columns });
    before = `with w as (${w.text}) `;
  }
  const { here, text } = from([], 2, withs);
  const where = ` where ${condition(here, here, 2)}`;
  if (chance(0.25)) return `${before}select count(*) as c0, max(${column(here)[0]}) as c1 from ${text}${where}`;
  if (chance(0.15)) {
    const [c] = column(here);
    return `${before}select ${c} as c0, count(*) as c1 from ${text}${where} group by ${c}`;
  }
  const items = Array.from({ length: 1 + r.below(3) }, (_, i) => {
    if (chance(0.15)) {
      const inner = table(here);
      return `(select ${r.pick(["count(*)", `max(${column([inner])[0]})`])} from ${inner.of} ${inner.name} where ${condition([inner], [...here, inner], 1)}) as c${i}`;
    }
    return `${column(here)[0]} as c${i}`;
  });
  return `${before}select ${items.join(", ")} from ${text}${where}`;
}

/** What `on conflict` may name, where that isn't only the row's number. */
const KEYS = { orders: ["(id)", "(customer, number)"], customers: ["(id)", "(email)"], tickets: ["(id)", "(customer, body)"], items: ["(name)"] };

const given = (scope, type) => {
  if (chance(0.3)) return column(scope, type)?.[0] ?? value(type);
  return value(type);
};

function change() {
  named = 0;
  const name = r.pick(["customers", "customers", "orders", "orders", "orders", "lines", "lines", "notes", "cards", "cards", "tickets", "parcels", "stars", "items"]);
  const columns = Object.entries(TABLES[name]);
  const self = { name, of: name, columns: TABLES[name] };
  const link = OWNER[name] ?? LINKS.find((l) => l[0] === name)?.[1];
  const own = (scope) => {
    if (OWNER[name]) return chance(0.8) ? "{me}" : given(scope, "text");
    if (chance(0.2)) return given(scope, "integer");
    const [, , to, key] = LINKS.find((l) => l[0] === name);
    const inner = table(scope, to);
    return `(select ${inner.name}.${key} from ${to} ${inner.name} where ${condition([inner], [...scope, inner], 1)} order by ${inner.name}.id limit 1)`;
  };
  const set = (scope) => {
    const chosen = columns.filter(([c]) => c === link ? chance(0.3) : chance(0.4));
    if (!chosen.length) chosen.push(columns.at(-1));
    return chosen.map(([c, t]) => `${c} = ${c === link ? own(scope) : deepValue(scope, t)}`).join(", ");
  };
  const deepValue = (scope, type) => {
    if (chance(0.75)) return given(scope, type);
    const inner = table(scope);
    const [c] = column([inner], type) ?? [value(type)];
    return `(select max(${c}) from ${inner.of} ${inner.name} where ${condition([inner], [...scope, inner], 1)})`;
  };
  const back = chance(0.4) ? ` returning ${columns.map(([c]) => c).join(", ")}` : "";
  const which = r.below(3);
  if (which === 0) return `update ${name} set ${set([self])} where ${condition([self], [self], 2)}${back}`;
  if (which === 1) return `delete from ${name} where ${condition([self], [self], 2)}${back}`;
  // An insert: with a number of its own, or one SQLite gives.
  const into = columns.filter(([c]) => name === "customers" || c !== "id" || chance(0.5));
  let what;
  if (chance(0.4)) {
    const { here, text } = from([], 1, []);
    const items = into.map(([c, t]) => (c === link && OWNER[name] && chance(0.6) ? "{me}" : column(here, t)?.[0] ?? value(t)));
    what = `select ${items.join(", ")} from ${text} where ${condition(here, here, 1)}`;
  } else {
    what = `values ${Array.from({ length: 1 + r.below(2) }, () => `(${into.map(([c, t]) => (c === link ? own([]) : deepValue([], t))).join(", ")})`).join(", ")}`;
  }
  let conflict = "";
  if (chance(0.5)) {
    const key = r.pick(KEYS[name] ?? ["(id)"]);
    const both = [self, { ...self, name: "excluded" }];
    const same = link ? `${name}.${link} = excluded.${link}` : "true";
    const where = chance(0.5) ? ` where ${r.pick([same, condition([self], both, 1)])}` : "";
    conflict = chance(0.25) ? ` on conflict do nothing` : ` on conflict ${key} do update set ${set(both)}${where}`;
  }
  return `insert into ${name} (${into.map(([c]) => c).join(", ")}) ${what}${conflict}${back}`;
}

// ---- What the checker says ----

const parts = (sql) => {
  const mine = [];
  const out = sql.split(/(\{(?:me)?\})/).flatMap((p, i) => {
    if (i % 2 === 0) return [p];
    mine.push(p === "{me}");
    return [null];
  });
  return { out, mine };
};

async function ask(text, asked) {
  const lines = [JSON.stringify({ migrations: [{ number: 1, name: "0001-a", text }] }), ...asked.map((a) => JSON.stringify({ parts: a.out }))];
  const ran = spawn(checker, { stdio: ["pipe", "pipe", "inherit"] });
  ran.stdin.on("error", () => {});
  ran.stdin.end(lines.join("\n") + "\n");
  const replies = (await ran.stdout.setEncoding("utf8").toArray()).join("").trim().split("\n").map((l) => JSON.parse(l));
  if (replies.length !== lines.length || replies[0].errors) {
    console.error("the checker didn't answer:", JSON.stringify(replies[0]).slice(0, 400));
    process.exit(1);
  }
  return replies.slice(1);
}

// ---- What SQLite does ----

const plain = (rows) => rows.map((row) => JSON.stringify(row, (_, v) => (typeof v === "bigint" ? `${v}n` : v))).sort();
/** Whose each row there is: Ana's, and everybody else's. */
const WHOSE = {
  customers: "id = 'ana'",
  orders: "customer = 'ana'",
  lines: "order_id in (select id from orders where customer = 'ana')",
  notes: "coalesce(line_id in (select l.id from lines l join orders o on o.id = l.order_id where o.customer = 'ana'), 0)",
  cards: "id in (select id from orders where customer = 'ana')",
  tickets: "coalesce(customer = 'ana', 0)",
  parcels: "customer = 'ana'",
  stars: "customer = 'ana'",
  // What is everyone's is the same on both.
  items: "true",
};
// A new row may be nobody's, where the column can be null: nothing tied to an owner reads it.
const NOBODYS = { notes: " and (line_id is not null or id = 5)", tickets: " and (customer is not null or id = 5)" };
const asks = new Map();
/** Every row that is Ana's, or with `not` every one that isn't, table by table. */
function all(db, not) {
  if (!asks.has(db)) asks.set(db, {});
  asks.get(db)[not] ??= Object.entries(WHOSE).map(([t, is]) => db.prepare(`select * from ${t} where ${not} (${is})${(not && NOBODYS[t]) || ""}`));
  return asks.get(db)[not].map((s) => plain(s.all()));
}

function run(db, reply, values) {
  const statement = db.prepare(reply.sql);
  if (reply.kind === "read") return { rows: plain(statement.all(...values)) };
  db.exec("savepoint one");
  let out;
  try {
    const rows = plain(statement.all(...values));
    out = { rows, changed: db.prepare("select changes() as n").get().n };
  } catch (e) {
    out = { error: e.message };
  }
  out.mine = all(db, "");
  out.others = JSON.stringify(all(db, "not"));
  db.exec("rollback to one; release one");
  return out;
}

const seen = { tied: 0, rows: 0, changed: 0, conflicts: 0, untied: 0, shown: 0, refused: 0 };
const bad = [];

/** Runs `asked`, the statements made for the tables of `text`, on two databases, given what the checker says of each. */
function hold(text, tidy, asked, replies) {
  const databases = OTHERS.map((others) => {
    const db = new DatabaseSync(":memory:", { enableForeignKeyConstraints: true });
    db.exec(text + ANA + others);
    // Where nothing falls on anybody's, no one's row stands in the way of hers either.
    if (tidy) db.exec("update tickets set order_id = null where customer <> 'ana' and order_id in (1, 90)");
    return db;
  });
  const first = databases.map((db) => JSON.stringify(all(db, "not")));
  for (const [i, reply] of replies.entries()) {
    const { sql, mine } = asked[i];
    if (reply.errors) {
      seen.refused++;
      continue;
    }
    // `{me}` where a number goes isn't a program.
    if (reply.params.some((p, n) => mine[n] && (p.type !== "text" || p.list))) continue;
    const tied = reply.owned.every((t) => t.holes.some((h) => mine[h]));
    // Some of the others too, to know that these would be seen to reach other rows. What
    // reads nobody's rows shows nothing, but what changes them may do more.
    if (tied ? !reply.owned.length && reply.kind === "read" : i % 8) continue;
    const values = reply.params.map((p, n) => (mine[n] ? "ana" : p.type === "text" ? r.pick(["mug", "ana", "bob", "x"]) : r.pick([1, 2, 3, 4, 5, 6, 90])));
    let a;
    let b;
    try {
      [a, b] = databases.map((db) => run(db, reply, values));
    } catch (e) {
      bad.push({ sql, values, why: `SQLite: ${e.message}` });
      continue;
    }
    const kept = a.others === undefined || (a.others === first[0] && b.others === first[1]);
    const same = JSON.stringify([a.rows, a.changed, a.error, a.mine]) === JSON.stringify([b.rows, b.changed, b.error, b.mine]);
    if (!tied) {
      seen.untied++;
      if (!same || !kept) seen.shown++;
      continue;
    }
    seen.tied++;
    if (a.error) seen.conflicts++;
    else if (a.rows.length && a.rows[0] !== '{"c0":0,"c1":null}') seen.rows++;
    if (a.changed) seen.changed++;
    if (!same) bad.push({ sql, values, why: `depends on others' rows: ${JSON.stringify([a.error ?? a.rows, a.changed])} and ${JSON.stringify([b.error ?? b.rows, b.changed])}` });
    else if (!kept) bad.push({ sql, values, why: "changes others' rows" });
  }
}

const halves = [true, false].map((tidy) => {
  const made = Array.from({ length: Math.ceil(count / 2) }, (_, i) => (i % 3 ? read() : change()));
  return { tidy, text: migration(tidy), asked: made.map((sql) => ({ sql, ...parts(sql) })) };
});
const answers = await Promise.all(halves.map((h) => ask(h.text, h.asked)));
halves.forEach((h, i) => hold(h.text, h.tidy, h.asked, answers[i]));

const show = Number(option("show", 8));
for (const b of bad.sort((x, y) => x.sql.length - y.sql.length).slice(0, show)) console.error(`\n${b.why}\n  ${b.sql}\n  ${JSON.stringify(b.values)}`);
console.log(
  `${count} statements, seed ${seed}: ${seen.tied} tied to Ana (${seen.rows} gave rows, ${seen.changed} changed some, ${seen.conflicts} were refused by a key), of which ${bad.length} reached others' rows. ` +
    `Of ${seen.untied} that weren't tied, ${seen.shown} did. ${seen.refused} weren't checked SQL`,
);
// Made at random, so there have to be enough of each for this to mean anything.
const enough = seen.rows > count / 200 && seen.changed > count / 400 && seen.shown > count / 100;
if (!enough) console.error("too few of them say anything: the statements made have changed");
process.exit(bad.length || !enough ? 1 : 0);
