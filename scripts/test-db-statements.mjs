// `Std.Db`'s host half: opening a database, what a grant allows, values, rows, limits and
// failures. `test-db.mjs` runs these.
import * as fs from "node:fs";
import { basename, join } from "node:path";
import { Raw, sleep, FILES, hashed, read, write, folder, open, ready, raw, program, opened, test, same, yes, fails, refuses, ADD, NAMES, COUNT, n, OWN_DB, makeDb, migrate } from "./test-db-kit.mjs";

// ---- Opening, and where the file is ----

test("a program reads and writes", async () => {
  const [db, h] = await opened([ADD, NAMES, read("select name from people where id = ?1", "long", "name:string")], { root: await ready() });
  same(await db.execute(h, 0, '["Ada","a@x",36]'), 1n);
  same(await db.execute(h, 0, '["Grace",null,null]'), 1n);
  same(await db.query(h, 1, "[]"), '[{"id":1,"name":"Ada"},{"id":2,"name":"Grace"}]');
  same(await db.first(h, 2, "[2]"), '{"name":"Grace"}');
  same(await db.first(h, 2, "[9]"), undefined);
});
test("one connection for a run, and the same `Db` each time it is asked for", async () => {
  let made = 0;
  const Counted = class extends Raw {
    constructor(...a) {
      super(...a);
      made++;
    }
  };
  const db = program([NAMES], { root: await ready(), driver: () => ({ DatabaseSync: Counted }) });
  const [a, b] = await Promise.all([db.open(), db.open()]);
  same([a, await db.open(), made], [b, a, 1]);
  // The class itself, or a module with it under either of the names Node has given it.
  for (const given of [Raw, { Database: Raw }, { DatabaseSync: Raw }]) await opened([NAMES], { root: await ready(), driver: () => given });
});
test("a database that isn't there, or a host with none, is Unavailable", async () => {
  const root = folder();
  await fails(program([NAMES], { root }).open(), "Unavailable", /^there is no database yet/);
  same(fs.readdirSync(root), [], "opening it");
  await fails(program([NAMES], { root, file: undefined }).open(), "Unavailable", /./);
  await fails(program([NAMES], { root: join(root, "no") }).open(), "Unavailable", /folder/);
  for (const opens of [null, () => undefined, () => ({}), () => { throw new Error("no such module"); }]) await fails(program([NAMES], { root, driver: opens }).open(), "Unavailable", /Node 24\.20/);
  const bare = makeDb({ granted: () => true, panic: () => {} });
  await fails(bare.open(), "Unavailable", /gives it no database/);
  fs.writeFileSync(join(root, "app.db"), "this isn't a database, whatever its name says it is. ".repeat(40));
  await fails(program([NAMES], { root }).open(), "Unavailable", /isn't a SQLite database/);
});
test("a file outside the project is refused, whatever its path says", async () => {
  const root = await ready();
  const outside = await ready();
  fs.mkdirSync(join(root, "data"));
  fs.symlinkSync(join(outside, "app.db"), join(root, "link.db"));
  fs.symlinkSync(outside, join(root, "far"));
  for (const file of [join(outside, "app.db"), `../${basename(outside)}/app.db`, "link.db", "far/app.db", "data/../../x.db"]) {
    await fails(program([NAMES], { root, file }).open(), "Refused", /outside the project/, file);
    await fails(migrate({ file, root, migrations: FILES, open }), "Refused", /outside the project/, file);
  }
  await fails(migrate({ file: "far/new.db", root, migrations: FILES, open }), "Refused", /outside/);
  fs.symlinkSync(join(outside, "nothing.db"), join(root, "nowhere.db"));
  await fails(migrate({ file: "nowhere.db", root, migrations: FILES, open }), "Refused", /link to nothing/);
  same(fs.existsSync(join(outside, "nothing.db")) || fs.existsSync(join(outside, "new.db")), false);
  // A link to a file inside is that file.
  fs.symlinkSync(join(root, "app.db"), join(root, "data", "in.db"));
  await opened([NAMES], { root, file: "data/in.db" });
});
test("a `file:` address, a special name and what isn't a file are refused", async () => {
  const root = await ready();
  for (const file of ["file:app.db", "FILE:app.db?mode=rwc", `file://${root}/app.db`, ":memory:", ":x", "a\0.db"]) {
    await fails(program([NAMES], { root, file }).open(), "Refused", /named by its path/, file);
    await fails(migrate({ file, root, migrations: FILES, open }), "Refused", /named by its path/, file);
  }
  fs.mkdirSync(join(root, "folder"));
  for (const file of ["folder", "."]) await fails(program([NAMES], { root, file }).open(), "Refused", /./, file);
  same(fs.readdirSync(root).sort(), ["app.db", "folder"]);
});

// ---- What a grant allows ----

test("without a grant the program ends", async () => {
  await fails(program([NAMES], { grant: "none", root: await ready() }).open(), "Error", /^panic: .*`Db\.Read`/);
  same(OWN_DB.needs, "Db.Read");
});
test("the loader is handed its functions, and closes them when the run ends", async () => {
  const enders = [];
  const own = OWN_DB.exports({ granted: () => true, panic: () => {}, atEnd: (f) => enders.push(f), db: { memory: FILES, open, section: { v: 1, dialect: "sqlite", migrations: hashed(FILES), statements: [NAMES] } } });
  same(Object.keys(own), ["open", "query", "first", "execute", "begin", "commit", "ticket", "hold"]);
  const h = await own.open();
  same([await own.query(h, 0, "[]"), enders.length], ["[]", 1]);
  enders[0]();
  await fails(own.query(h, 0, "[]"), "Refused");
});
test("under `Db.Read` nothing that writes is prepared, whatever the module says of it", async () => {
  const root = await ready();
  const o = { grant: "Db.Read", root };
  for (const s of ["insert into people (name) values ('x')", "update people set name = 'x' where true", "delete from people where true", "insert into people (name) values ('x') on conflict do nothing", "with x as (select 1) delete from people where id in x", "replace into people (id, name) values (1, 'x')"]) {
    for (const kind of [read, write]) await refuses(kind(s), /isn't granted/, o);
    await refuses(read(`${s} returning id`, "", "id:long"), /isn't granted/, o);
  }
  same(await n(...(await opened([COUNT], o)), 0), 0);
});
test("under `Db.Read` the file is open for reading only, and so is one in memory", async () => {
  // The guard is told to allow writing: what is left is the engine's own mode.
  const root = await ready();
  for (const where of [{ root }, {}]) {
    let made;
    const Kept = class extends Raw {
      constructor(...a) {
        super(...a);
        made = this;
      }
    };
    await opened([NAMES], { grant: "Db.Read", driver: () => Kept, ...where });
    made.setAuthorizer(null);
    let code = 0;
    try {
      made.exec("insert into people (name) values ('x')");
    } catch (e) {
      code = e.errcode;
    }
    same(code, 8, "a write past the authorizer");
  }
});
test("a statement that lies about what it does is refused", async () => {
  await refuses(read("delete from people where true"), /says it reads, and it writes/);
  await refuses(read("with x as (select 1 as id) update people set name = 'x' from x where people.id = x.id"), /says it reads/);
  await refuses(read("insert into people (name) values ('x') returning id", "", "id:long"), /says it reads/);
  await refuses(write("select id from people", "", "id:long"), /says it writes, and it reads/);
  await refuses(read("select id, email from people", "", "id:long"), /other columns/);
  await refuses(read("select id from people", "", "id:long email:string"), /other columns/);
  await refuses(read("select id from people where id = ?1 or id = ?2", "long", "id:long"), /other parameters/);
  await refuses(read("select id from people where id = ?1", "long long", "id:long"), /other parameters/);
  await refuses(write("delete from people where id = ?1"), /other parameters/);
});
test("more than one statement, or none, is refused", async () => {
  const root = await ready();
  const o = { root };
  for (const more of ["; delete from people", "; select 2", ";;", "; -- and more", ";\n/* */ drop table people", ";\0"]) await refuses(read(`select id from people${more}`, "", "id:long"), /more than one statement|zero character/, o);
  await refuses(read("select id from people\0; delete from people", "", "id:long"), /zero character/, o);
  for (const none of ["", "   ", "-- select 1", "/* select 1 */", ";"]) await refuses(read(none), /isn't a `select`/, o);
  // A comment hides nothing from SQLite: these are what they do.
  await refuses(read("/* select */ delete from people where true"), /says it reads/, o);
  await refuses(read("select id from people /* ; */; delete from people -- select", "", "id:long"), /more than one/, o);
  await opened([read("select id -- the ; one\n from people /* all */;", "", "id:long")], o);
});
test("`vacuum into` copies nothing out", async () => {
  const root = await ready();
  for (const grant of ["Db.Read", "Db"]) {
    for (const kind of [read, write]) await refuses(kind(`vacuum into '${join(root, "copy.db")}'`), /isn't a `select`/, { root, grant });
    await refuses(write("vacuum"), /isn't a `select`/, { root, grant });
  }
  same(fs.readdirSync(root), ["app.db"]);
});
test("nothing but reading and writing rows is allowed", async () => {
  const root = await ready();
  const shut = [
    `attach '${join(root, "b.db")}' as b`, "attach ':memory:' as b", "detach main", "pragma user_version", "pragma writable_schema = on", "pragma journal_mode = off", "pragma foreign_keys = off", "pragma query_only = off",
    "create table t (a)", "create temp table t (a)", "create table temp.t (a)", "create view v as select 1", "create temp view v as select 1", "create trigger t after insert on people begin select 1; end", "create temp trigger t after insert on people begin select 1; end",
    "create index i on people (name)", "create virtual table t using fts5 (a)", "drop table people", "drop index orders_person", "alter table people add column z", "alter table people rename to folk", "alter table people drop column age", "reindex", "analyze",
    "begin", "begin immediate", "commit", "end", "rollback", "savepoint s", "release s", "rollback to s",
  ];
  for (const grant of ["Db.Read", "Db"]) for (const sql of shut) for (const kind of [read, write]) await refuses(kind(sql), /no program may|can't be prepared/, { root, grant });
  same(fs.readdirSync(root), ["app.db"]);
});
test("SQLite's own tables, the tool's, and tables that run code can't be read or written", async () => {
  const root = await ready();
  for (const from of ["sqlite_schema", "sqlite_master", "sqlite_temp_master", "SQLITE_SCHEMA", "_cairn_migrations", "_CAIRN_Migrations", "_cairn_schema", "main._cairn_schema", "pragma_table_info('people')", "pragma_database_list", "dbstat", "sqlite_dbpage", "json_tree('[1]')"]) {
    for (const grant of ["Db.Read", "Db"]) await refuses(read(`select count(*) from ${from}`, "", "n:long"), /no program may|can't be prepared/, { root, grant });
  }
  await refuses(read("select (select sql from sqlite_schema) from people", "", "x:string?"), /no program may/, { root });
  for (const sql of ["delete from _cairn_migrations where true", "update _cairn_schema set made = 'x' where true", "insert into _cairn_migrations values (9, 'x', 'x', 1)", "delete from sqlite_schema where true", "insert into people (name) select name from _cairn_migrations"]) await refuses(write(sql), /no program may|can't be prepared/, { root });
});
test("a function that isn't on the list is refused, and so is `with recursive`", async () => {
  const root = await ready();
  for (const f of ["load_extension('x')", "random()", "randomblob(9)", "zeroblob(9)", "current_timestamp", "current_date", "typeof(1)", "json_extract('{}', '$')", "sqlite_version()", "sqlite_source_id()", "changes()", "total_changes()", "last_insert_rowid()", "printf('%d', 1)", "format('%d', 1)", "sqlite_compileoption_get(1)", "likely(1)"]) {
    for (const grant of ["Db.Read", "Db"]) await refuses(read(`select ${f}`, "", "x:string?"), /no program may|can't be prepared/, { root, grant });
  }
  for (const recursive of ["with recursive c (x) as (select 1 union all select x + 1 from c) select x from c", "with c (x) as (select 1 union all select x + 1 from c) select x from c"]) await refuses(read(recursive, "", "x:long"), /no program may/, { root });
  const [db, h] = await opened([read("select upper(name), length(name), name like 'a%', coalesce(age, 0), max(id) from people where name glob '*'", "", "u:string? l:long? k:bool? a:long? m:long?"), read("with a as (select id from people) select count(*) from a", "", "n:long")], { root, grant: "Db.Read" });
  same(await n(db, h, 1), 0);
});
test("extensions are off, attaching is limited to none, and the engine is on its guard", async () => {
  let made;
  const Kept = class extends Raw {
    constructor(...a) {
      super(...a);
      made = this;
    }
  };
  await opened([NAMES], { driver: () => Kept, root: await ready() });
  const attempt = (f) => {
    try {
      f();
    } catch (e) {
      return e.message;
    }
    return "let by";
  };
  yes(/not allowed|disabled|not authorized|extension/i.test(attempt(() => made.loadExtension("x"))) && attempt(() => made.enableLoadExtension(true)) !== "let by", "extensions can be loaded");
  same(made.limits.attach, 0);
  made.setAuthorizer(null);
  yes(/too many attached/.test(attempt(() => made.exec("attach ':memory:' as x"))), "a second database can be attached");
  yes(/may not be modified/.test(attempt(() => made.exec("pragma writable_schema = on; update sqlite_schema set sql = '' where true"))), "the list of tables can be written to");
  same(made.prepare("pragma trusted_schema").get(), [0n]);
});
test("a host that can't hold a program to its grant is refused", async () => {
  const root = await ready();
  // A host's class as it might be: a real database, with some of it missing.
  const without = (change) => () =>
    class {
      constructor(...a) {
        const real = new Raw(...a);
        const as = { get isTransaction() { return real.isTransaction; }, get isOpen() { return real.isOpen; }, limits: real.limits };
        for (const name of ["prepare", "exec", "setAuthorizer", "enableDefensive", "enableLoadExtension", "close"]) as[name] = (...b) => real[name](...b);
        return Object.assign(as, typeof change === "function" ? change(real) : change);
      }
    };
  await opened([NAMES], { root, driver: without({}) });
  const has = { root };
  await fails(program([NAMES], { ...has, driver: without({ setAuthorizer: undefined }) }).open(), "Unavailable", /to its grant/);
  await fails(program([NAMES], { ...has, driver: without({ setAuthorizer: () => {} }) }).open(), "Unavailable", /doesn't ask/);
  const quiet = (d) => ({ prepare: (sql) => Object.assign(d.prepare(sql), { iterate: () => ({ next: () => ({ done: true }) }) }) });
  await fails(program([NAMES], { ...has, driver: without(quiet) }).open(), "Unavailable", /every failure/);
  await fails(program([NAMES], { ...has, driver: without((d) => ({ exec: (sql) => { try { return d.exec(sql); } catch { throw new Error("no"); } } })) }).open(), "Unavailable", /every failure/);
  await fails(program([NAMES], { ...has, driver: without({ limits: undefined }) }).open(), "Unavailable", /to its grant/);
  await fails(program([NAMES], { ...has, driver: without({ limits: { attach: 10 } }) }).open(), "Unavailable", /limits/);
  // For a test, whose limits are set again once its migrations are in.
  await opened([NAMES], { driver: without({}) });
  const fixed = (d) => ({ limits: new Proxy(d.limits, { get: (l, k) => l[k], set: () => true }) });
  await fails(program([NAMES], { driver: without(fixed) }).open(), "Unavailable", /limits/);
});
test("a section that isn't one is refused", async () => {
  const good = { v: 1, dialect: "sqlite", migrations: hashed(FILES), statements: [NAMES] };
  for (const section of [null, 7, [], {}, { ...good, v: 2 }, { ...good, dialect: "postgres" }, { ...good, statements: {} }, { ...good, migrations: undefined }, { ...good, statements: [null] }, { ...good, statements: [{ ...NAMES, sql: 7 }] }, { ...good, statements: [{ ...NAMES, kind: "either" }] }, { ...good, statements: [{ ...NAMES, columns: [{ key: "id", type: "blob" }] }] }, { ...good, statements: [{ ...NAMES, params: [{ type: "any" }] }] }]) {
    const db = makeDb({ granted: () => true, panic: () => {}, db: { memory: FILES, open, section } });
    await fails(db.open(), "Refused", /list of statements/, JSON.stringify(section));
  }
});
test("a statement too long, or too deep, is refused", async () => {
  await refuses(read(`select id from people where name = '${"x".repeat(150_000)}'`, "", "id:long"), /too long|can't be prepared/);
  await refuses(read(`select ${"1 + ".repeat(300)}1`, "", "x:long"), /can't be prepared/);
  await refuses(read("select id from people where id = ?1001", "long", "id:long"), /can't be prepared/);
});

// ---- The tables are what the program was compiled for ----

test("a database short of a migration, or ahead of the program, is WrongSchema", async () => {
  const root = await ready(FILES.slice(0, 2));
  await fails(program([NAMES], { root }).open(), "WrongSchema", /without migration 3/);
  await fails(program([NAMES], { root, files: FILES.slice(0, 1) }).open(), "WrongSchema", /has migration 2/);
  const changed = [FILES[0], { ...FILES[1], text: `${FILES[1].text} ` }];
  await fails(program([NAMES], { root, files: changed }).open(), "WrongSchema", /migration 2 was changed/);
  fs.writeFileSync(join(root, "empty.db"), "");
  await fails(program([NAMES], { root, file: "empty.db" }).open(), "WrongSchema", /without migration 1/);
  await fails(program([NAMES], { files: [FILES[0], { ...FILES[1], number: 1 }] }).open(), "WrongSchema", /two migrations/);
});
test("tables changed by hand are WrongSchema, under any name", async () => {
  for (const [by, why] of [
    ["alter table people add column z text", /table `people` isn't as its migrations made it: it was changed by hand/],
    ["drop index orders_person", /index `orders_person` isn't as its migrations made it: it was taken away by hand/],
    ["drop index orders_person; create index orders_person on orders (cents)", /index `orders_person`.*changed by hand/],
    ["drop table pairs; create view pairs as select 1 a, 2 b", /table `pairs`.*taken away by hand/],
    ["create trigger t after insert on people begin delete from orders; end", /trigger `t`, which was added by hand/],
    ["create trigger _cairn_t after insert on people begin delete from orders; end", /trigger `_cairn_t`/],
    ["create trigger t after insert on _cairn_schema begin delete from orders; end", /trigger `t`/],
    ["create table more (a); create trigger t after insert on more begin delete from orders; end", /trigger `t`/],
    ['create trigger "a\u001b[2J\u202eb" after insert on people begin delete from orders; end', /trigger `a\?\[2J\?b`/],
    ["delete from _cairn_schema", /the list the database keeps of its tables was changed by hand/],
    ["update _cairn_schema set made = '[[1]]'", /the list the database keeps/],
    ["drop table _cairn_schema", /the list the database keeps/],
    ["delete from _cairn_migrations", /already, which no migration made/],
  ]) {
    const root = await ready();
    raw(root, by);
    await fails(program([NAMES], { root }).open(), "WrongSchema", why, by);
    await fails(migrate({ file: "app.db", root, migrations: FILES, open }), "WrongSchema", why, by);
  }
  // Another program's file.
  const root = folder();
  raw(root, "create table theirs (a)");
  await fails(migrate({ file: "app.db", root, migrations: FILES, open }), "WrongSchema", /has a table `theirs` already, which no migration made/);
  same(raw(root, "select count(*) n from sqlite_schema"), [{ n: 1 }]);
});
// `analyze` makes tables of SQLite's own; tools that copy a database, or look into it, make
// some of theirs, and an index is anyone's to add.
test("what another tool adds is let be, and no program can name it", async () => {
  const root = await ready(FILES.slice(0, 2));
  raw(root, "analyze; create table _tool_seq (id integer primary key, seq integer); insert into _tool_seq values (1, 7); create index theirs on people (age); create view _cairn_v as select 1");
  const { applied } = await migrate({ file: "app.db", root, migrations: FILES, open });
  same(applied.length, 1);
  await opened([NAMES], { root });
  for (const statement of [read("select seq from _tool_seq", "", "seq:long"), write("delete from _tool_seq where true")]) await fails(program([statement], { root }).open(), "Refused", /isn't granted, or no program may/);
  // They stay the tool's, so it may change them, and take them away.
  raw(root, "alter table _tool_seq add column more text; drop index theirs");
  await opened([NAMES], { root });
  same((await migrate({ file: "app.db", root, migrations: FILES, open })).applied, []);
  raw(root, "drop table _tool_seq; drop view _cairn_v");
  await opened([NAMES], { root });
});
test("tables changed while the program runs are WrongSchema, and a grant still holds", async () => {
  const root = await ready();
  const [db, h] = await opened([read("select age from people", "", "age:int?"), NAMES], { root, grant: "Db.Read" });
  raw(root, "alter table people drop column age");
  await fails(db.query(h, 0, "[]"), "WrongSchema", /changed while/);
  same(await db.query(h, 1, "[]"), "[]");
});

// ---- Values and rows ----

const ECHO = (type) => read("select ?1", type, `v:${type}?`);
test("values go in and come out exactly", async () => {
  const cases = [
    ["long", "9223372036854775807"], ["long", "-9223372036854775808"], ["long", "9007199254740993"], ["int", "-2147483648"], ["int", "2147483647"], ["double", "0.1"], ["double", "5e-324"], ["double", "1.7976931348623157e+308"], ["bool", "true"], ["bool", "false"],
    ["string", '"é\\u0001😀\\"\\\\"'], ["string", '""'], ["string", '"\\\\"'], ["instant", "1767225600123000000"], ["instant", "-1000000"], ["long", "null"], ["string", "null"],
  ];
  const [db, h] = await opened(cases.map(([type]) => ECHO(type)));
  for (let i = 0; i < cases.length; i++) same(JSON.parse(await db.query(h, i, `[${cases[i][1]}]`), (k, v, c) => (typeof v === "number" ? c.source : v))[0].v, JSON.parse(cases[i][1], (k, v, c) => (typeof v === "number" ? c.source : v)), cases[i].join(" "));
  same(await db.query(h, 0, " [ 7 ] \n"), '[{"v":7}]');
});
test("a value that isn't of its type is refused, never converted", async () => {
  const cases = {
    long: ['"5"', "5.0", "5e3", "9223372036854775808", "-9223372036854775809", "true", "[5]", "{}", "1".repeat(400), "05", "-", "+5"],
    int: ["2147483648", "-2147483649", "1.5", '"1"'],
    double: ['"1"', "1e999", "-1e999", "NaN", "Infinity", "true"],
    bool: ["0", "1", '"true"'],
    string: ["5", "true", '"a\\u0000b"', '"\\ud800"', '"\\udc00x"', '"a\nb"', '"', '"\\"', "'a'"],
    instant: ['"2026-01-01T00:00:00Z"', "1.5", "9223372036854775808"],
  };
  const types = Object.keys(cases);
  const [db, h] = await opened(types.map(ECHO));
  for (let i = 0; i < types.length; i++) for (const v of cases[types[i]]) await fails(db.query(h, i, `[${v}]`), "Refused", /value/, `${types[i]} ${v.slice(0, 30)}`);
  for (const [values, why] of [["[]", /too few|aren't JSON/], ["[1,2]", /too many/], ["", /aren't JSON/], ["1", /aren't JSON/], ["[1", /too many|aren't JSON/], ["[1]]", /aren't JSON/], ["[1] 2", /aren't JSON/], [undefined, /aren't JSON/]]) await fails(db.query(h, 0, values), "Refused", why, `${values}`);
  // What is refused says which value, and not what it was.
  const e = await fails(db.query(h, 0, '["hunter2"]'), "Refused");
  yes(!e.message.includes("hunter2"), e.message);
});
test("a moment is stored as whole milliseconds, any part of one dropped towards the past", async () => {
  const root = await ready();
  const [db, h] = await opened([write("insert into people (name, joined) values ('x', ?1)", "instant"), read("select joined from people order by id", "", "joined:instant?")], { root });
  for (const v of ["1767225600123999999", "-1", "-1000000", "0"]) await db.execute(h, 0, `[${v}]`);
  same(raw(root, "select joined from people order by id").map((r) => r.joined), [1767225600123, -1, -1, 0]);
  same(await db.query(h, 1, "[]"), '[{"joined":1767225600123000000},{"joined":-1000000},{"joined":-1000000},{"joined":0}]');
  raw(root, "update people set joined = 9223372036855 where true");
  await fails(db.query(h, 1, "[]"), "Failed", /`joined`/);
});
test("a list is one value, and an empty one is none", async () => {
  const [db, h] = await opened([
    ADD,
    read("select id from people where id in (select value from json_each(?1)) order by id", "long[]", "id:long"),
    read("select id from people where name in (select value from json_each(?1))", "string[]", "id:long"),
    ...["double", "bool", "long", "instant"].map((t) => read("select value from json_each(?1)", `${t}[]`, `v:${t}`)),
    read("select value || '' from json_each(?1)", "double[]", "t:string"),
  ]);
  for (const name of ["a", "b'); drop table people; --", "c", "\\u0001é"]) await db.execute(h, 0, `["${name}",null,null]`);
  same(await db.query(h, 1, "[[1,3,3,9]]"), '[{"id":1},{"id":3}]');
  same(await db.query(h, 1, "[[]]"), "[]");
  same(await db.query(h, 2, '[["b\'); drop table people; --","\\u0001é","zz"]]'), '[{"id":2},{"id":4}]');
  same(await db.query(h, 3, "[[1.5,2,1e300,-0.0]]"), '[{"v":1.5},{"v":2},{"v":1e+300},{"v":0}]');
  same(await db.query(h, 4, "[[true,false]]"), '[{"v":true},{"v":false}]');
  same(await db.query(h, 5, "[[9223372036854775807]]"), '[{"v":9223372036854775807}]');
  same(await db.query(h, 6, "[[1767225600123000000]]"), '[{"v":1767225600123000000}]');
  same(await db.query(h, 7, "[[1,2.5,1e21]]"), '[{"t":"1.0"},{"t":"2.5"},{"t":"1.0e+21"}]', "whole numbers in it are real ones");
  for (const bad of ["[1]", '["1,2"]', "[[1,null]]", '[["1"]]', "[[1,]]", "[[1]", "[null]", "[[[1]]]"]) await fails(db.query(h, 1, bad), "Refused", /./, bad);
  await fails(db.query(h, 1, "[[1,null]]"), "Refused", /with a `null` in it/);
});
test("a value never becomes part of a statement", async () => {
  const [db, h] = await opened([ADD, read("select count(*) from people where name = ?1", "string", "n:long"), COUNT]);
  for (const name of ["x' or '1'='1", "x\\\"; drop table people; --", "x', 'y', 1); delete from people; --"]) {
    await db.execute(h, 0, `["${name}",null,null]`);
    same((await db.query(h, 1, `["${name}"]`)), '[{"n":1}]');
  }
  same(await n(db, h, 2), 3);
});
test("a column that isn't what the program's type says is Failed, and names no value", async () => {
  const root = await ready();
  raw(root, "insert into people (id, name, email, active, age, balance) values (1, 'hunter2', null, 7, 4294967296, 9e999), (2, 'b', 'b', 1, 1, 2)");
  raw(root, "insert into pairs values (1, 1, 'text'), (2, 2, x'00'), (3, 3, 1.5), (4, 4, 9007199254740993)");
  const one = (sql, column) => read(`select ${sql} where id = 1`, "", column);
  const note = (type) => read("select note from pairs where a = ?1", "long", `note:${type}`);
  const bad = [one("active from people", "active:bool"), one("age from people", "age:int"), one("balance from people", "balance:double"), one("email from people", "email:string"), one("name from people", "name:long"), one("name from people", "name:double"), one("name from people", "name:bool"), one("name from people", "name:instant"), one("id from people", "id:string"), one("balance from people", "balance:long")];
  const [db, h] = await opened([...bad, note("string"), note("long"), note("double")], { root });
  for (let i = 0; i < bad.length; i++) {
    const key = bad[i].columns[0].key;
    const e = await fails(db.query(h, i, "[]"), "Failed", new RegExp(`^the column \`${key}\` `), bad[i].sql);
    yes(!/hunter2|4294967296|7/.test(e.message), e.message);
  }
  await fails(db.query(h, 10, "[2]"), "Failed", /`note`/, "a blob as text");
  await fails(db.query(h, 11, "[3]"), "Failed", /`note`/, "1.5 as a long");
  await fails(db.query(h, 12, "[4]"), "Failed", /`note`/, "a whole number a double can't hold");
});
test("a whole number from `coalesce(price, 0)` is a double", async () => {
  const [db, h] = await opened([ADD, read("select coalesce(balance, 0) from people", "", "b:double")]);
  await db.execute(h, 0, '["a",null,null]');
  same(await db.query(h, 1, "[]"), '[{"b":0}]');
});

// ---- Limits ----

test("too many rows is TooManyRows, too many bytes TooManyBytes, and reading stops there", async () => {
  const root = await ready();
  raw(root, "with recursive c (x) as (select 1 union all select x + 1 from c where x < 100001) insert into pairs select x, x, null from c");
  raw(root, `insert into people (id, name) values (1, '${"x".repeat(9_000_000)}'), (2, '${"é".repeat(4_000_000)}')`);
  let steps = 0;
  const Counted = class extends Raw {
    prepare(sql) {
      const s = super.prepare(sql);
      const iterate = s.iterate;
      s.iterate = function (...a) {
        const it = iterate.apply(this, a);
        return { next: () => (steps++, it.next()), return: () => it.return?.() };
      };
      return s;
    }
  };
  const many = "from pairs a join pairs b on b.a <= 4";
  const [db, h] = await opened([read("select a from pairs", "", "a:long"), read("select a from pairs where a <= 100000", "", "a:long"), read("select name from people, pairs where people.id = 1 and pairs.a <= 9", "", "name:string"), read(`select a.a ${many}`, "", "a:long"), read("select name from people, pairs where people.id = 2 and pairs.a <= 9", "", "name:string"), NAMES], { root, driver: () => Counted });
  await fails(db.query(h, 0, "[]"), "TooManyRows", "100000");
  same(JSON.parse(await db.query(h, 1, "[]")).length, 100_000);
  steps = 0;
  await fails(db.query(h, 3, "[]"), "TooManyRows", "100000");
  same(steps, 100_001, "rows read of 400,004");
  steps = 0;
  await fails(db.query(h, 2, "[]"), "TooManyBytes", "64000000");
  same(steps, 8, "rows of 9 MB read");
  steps = 0;
  await fails(db.query(h, 4, "[]"), "TooManyBytes", "64000000", "text of two bytes a letter");
  same(steps, 8, "rows of 8 MB, in half as many letters");
  same(JSON.parse(await db.first(h, 5, "[]")).id, 1);
});
test("a limit below zero is Refused before a row is read, and never every row", async () => {
  const root = await ready();
  // As the compiler writes them (`sql/lexer.rs`).
  const held = (n) => `case when (${n}) < 0 then 'x' else (${n}) end`;
  const [db, h] = await opened([ADD, read(`select id from people order by id limit ${held("?1")}`, "long", "id:long"), read(`select id from people order by id limit ${held("?1 - 1")} offset ?2`, "long long", "id:long"), write(`delete from people where id in (select id from people limit ${held("?1")})`, "long"), COUNT, write("insert into people (id, name) values (9223372036854775807 + ?1, 'd')", "long")], { root });
  for (const name of ["a", "b", "c"]) await db.execute(h, 0, `["${name}",null,null]`);
  for (const [n, rows] of [[0, 0], [2, 2], [9, 3]]) same(JSON.parse(await db.query(h, 1, `[${n}]`)).length, rows, `${n}`);
  same(JSON.parse(await db.query(h, 2, "[3,1]")).length, 2);
  for (const n of ["-1", "-9223372036854775808"]) await fails(db.query(h, 1, `[${n}]`), "Refused", "a `limit` is below zero, which SQLite takes for every row, or past 64 bits");
  await fails(db.query(h, 2, "[0,1]"), "Refused");
  // Past 64 bits, a whole number is a `double` to SQLite, which is no limit and no key either.
  await fails(db.query(h, 2, "[-9223372036854775808,1]"), "Refused");
  await fails(db.execute(h, 5, "[1]"), "Failed", "a value isn't of its column's type");
  await fails(db.execute(h, 3, "[-1]"), "Refused");
  same(await n(db, h, 4), 3);
});
test("a value too long is TooManyBytes", async () => {
  const root = await ready();
  const [db, h] = await opened([ADD, read("select replace(name, 'x', name) from people", "", "v:string"), read("select name from people where id = ?1", "long", "name:string"), read("select count(*) from people where id in (select value from json_each(?1))", "long[]", "n:long"), COUNT], { root });
  await fails(db.execute(h, 0, `["${"x".repeat(16_000_001)}",null,null]`), "TooManyBytes", "16000000");
  await db.execute(h, 0, `["${"x".repeat(5_000)}",null,null]`);
  await fails(db.query(h, 1, "[]"), "TooManyBytes", "16000000");
  await fails(db.query(h, 3, `[[${"1000000,".repeat(2_100_000)}1]]`), "TooManyBytes", "16000000");
  raw(root, `insert into people (id, name) values (7, '${"x".repeat(16_100_000)}')`);
  await fails(db.query(h, 2, "[7]"), "TooManyBytes", "16000000");
  same(await n(db, h, 4), 2);
});
test("a statement that writes and then answers too much, or wrongly, writes nothing", async () => {
  const root = await ready();
  raw(root, "with recursive c (x) as (select 1 union all select x + 1 from c where x < 100001) insert into pairs select x, x, null from c; insert into people (name, active) values ('a', 1), ('b', 7)");
  const [db, h] = await opened([write("update pairs set note = 'new' where true returning a", "", "a:long"), write("update people set name = 'new' where true returning active", "", "active:bool"), read("select count(*) from pairs where note = 'new'", "", "n:long"), read("select count(*) from people where name = 'new'", "", "n:long"), write("update people set name = 'new' where true returning id", "", "id:long"), ADD, COUNT], { root });
  for (const nested of [false, true]) {
    const on = nested ? await db.begin(h) : h;
    if (nested) await db.execute(on, 5, '["c",null,null]');
    await fails(db.query(on, 0, "[]"), "TooManyRows", "100000");
    await fails(db.query(on, 1, "[]"), "Failed", /`active`/);
    same([await n(db, on, 2), await n(db, on, 3)], [0, 0]);
    if (nested) {
      same(await n(db, on, 6), 3, "what the transaction had done before");
      await db.commit(on);
    }
  }
  // The first row of several is the answer, and every row is written.
  same(await db.first(h, 4, "[]"), '{"id":1}');
  same(await n(db, h, 3), 3);
});

// ---- Failures ----

test("each failure is its own case, and says nothing of the values", async () => {
  const root = await ready();
  const [db, h] = await opened([
    ADD,
    write("insert into orders (person, cents) values (?1, ?2)", "long long"),
    write("insert into pairs (a, b) values (?1, ?2)", "long long"),
    write("insert into people (id, name) values (?1, ?2)", "long string"),
    read("select abs(?1)", "long", "v:long"),
    read("select sum(id) from people", "", "v:long?"),
    read("select value from json_each(?1)", "string", "v:string"),
    read("select count(*) from people where name like ?1", "string", "n:long"),
    write("insert into people (id, name) values (9223372036854775807, 'z'), (9223372036854775806, 'z')"),
    write("delete from people where id = ?1", "long"),
  ], { root });
  await db.execute(h, 0, '["Ada","hunter2",1]');
  await fails(db.execute(h, 0, '["Bob","hunter2",1]'), "Duplicate", "people.email");
  await db.execute(h, 2, "[1,2]");
  await fails(db.execute(h, 2, "[1,2]"), "Duplicate", "pairs.a, pairs.b");
  await fails(db.execute(h, 3, '[1,"x"]'), "Duplicate", "people.id");
  await fails(db.execute(h, 1, "[99,1]"), "BrokenReference", "");
  await fails(db.execute(h, 1, "[1,0]"), "CheckFailed", "the check `some_cents` on `orders`");
  await fails(db.execute(h, 0, '["Bob","b",-4]'), "CheckFailed", "a check on `people` that has no name");
  await fails(db.execute(h, 0, '[null,"b",4]'), "CheckFailed", "`people.name` may not be null");
  await fails(db.query(h, 4, "[-9223372036854775808]"), "Failed", "a whole number went past 64 bits");
  await fails(db.query(h, 6, '["hunter2"]'), "Failed", "a text read as JSON isn't JSON");
  await fails(db.query(h, 7, `["${"%a".repeat(2000)}"]`), "Failed", /pattern is longer/);
  await db.execute(h, 8, "[]");
  await fails(db.query(h, 5, "[]"), "Failed", "a whole number went past 64 bits");
  // Foreign keys are on: what refers to a row goes with it, and isn't in the count.
  await db.execute(h, 1, "[1,5]");
  same([await db.execute(h, 9, "[1]"), raw(root, "select count(*) c from orders")[0].c], [1n, 0]);
});
test("a number that names no statement, or the wrong sort, is refused", async () => {
  const [db, h] = await opened([ADD, NAMES]);
  for (const i of [-1, 2, 0.5, NaN, "0", undefined, "__proto__"]) {
    await fails(db.query(h, i, "[]"), "Refused", /no such statement/, `${i}`);
    await fails(db.execute(h, i, "[]"), "Refused", /no such statement/, `${i}`);
  }
  await fails(db.execute(h, 1, "[]"), "Refused", /changes nothing/);
  await fails(db.query(h, 0, '["a",null,null]'), "Refused", /gives no rows/);
});

// ---- A database for each test ----

test("each test has a fresh database, with the migrations applied", async () => {
  const o = { files: [...FILES] };
  const all = await Promise.all(Array.from({ length: 20 }, () => opened([ADD, COUNT], o)));
  await Promise.all(all.slice(0, 10).map(([db, h]) => db.execute(h, 0, '["x",null,null]')));
  same(await Promise.all(all.map(([db, h]) => n(db, h, 1))), all.map((_, i) => (i < 10 ? 1 : 0)));
  // It grows as a file does, and a grant holds on it as on a file.
  const [db, h] = await opened([ADD, COUNT, NAMES], o);
  for (let i = 0; i < 40; i++) await db.execute(h, 0, `["${"x".repeat(100_000)}",null,null]`);
  same(await n(db, h, 1), 40);
  await refuses(ADD, /isn't granted/, { ...o, grant: "Db.Read" });
  await opened([NAMES], { ...o, grant: "Db.Read" });
  await fails(program([NAMES], { files: [{ number: 1, name: "bad", text: "nonsense" }] }).open(), "Failed", /migration 1 can't be applied/);
  await fails(program([NAMES], { section: { v: 1, dialect: "sqlite", migrations: [...hashed(FILES.slice(0, 2)), { number: 3, name: "x", sha256: "0" }], statements: [] } }).open(), "WrongSchema", /was changed/);
});
test("a test's database is held to 100 MB, and says so", async () => {
  const rows = "insert into t (b) select hex(zeroblob(500000)) from json_each('[1,2,3,4,5,6,7,8,9,10,11,12]') a, json_each('[1,2,3,4,5,6,7,8,9,10,11,12]') b";
  const files = [{ number: 1, name: "0001-t", text: `create table t (b text) strict; ${rows};` }];
  await fails(program([read("select count(*) from t", "", "n:long")], { files }).open(), "Unavailable", /a test's database is over 100 MB/);
});
test("a test's database is the program's once its migrations are in", async () => {
  // One connection has both been a migration's and the program's: nothing of the first is left.
  for (const grant of ["Db.Read", "Db"]) {
    let made;
    const Kept = class extends Raw {
      constructor(...a) {
        super(...a);
        made = this;
      }
    };
    const [db] = await opened([NAMES, COUNT], { grant, driver: () => Kept });
    const code = (sql) => {
      try {
        made.exec(sql);
      } catch (e) {
        return e.errcode;
      }
      return "let by";
    };
    // A migration may do each of these, and no program may. Asked of the connection, not of
    // the program, whose statements are looked at in other ways as well.
    for (const sql of ["create table more (a)", "drop table orders", "alter table people add column z text", "drop index orders_person", "create index i on people (name)"]) same(code(sql), 23, `${grant}: ${sql}`);
    same(code("insert into people (name) values ('x')"), grant === "Db.Read" ? 23 : "let by", "a row");
    same(Object.fromEntries(["sqlLength", "variableNumber", "length", "attach"].map((l) => [l, made.limits[l]])), { sqlLength: 150_000, variableNumber: 1_000, length: 16_000_000, attach: 0 }, "the limits");
    // What the engine holds to by itself.
    made.setAuthorizer(null);
    same(code("insert into people (name) values ('y')"), grant === "Db.Read" ? 8 : "let by", "a write past the authorizer");
    same(Number(made.prepare("pragma foreign_keys").get()[0]), 1, "references");
    db.close();
  }
});
