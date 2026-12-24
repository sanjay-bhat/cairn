// The schemas `scripts/test-sql.mjs` compares on: what a checked query may read, and
// migrations that both, one or neither of Cairn and SQLite take.

export const shop = [
  `create table users (
     id integer primary key,
     email text not null unique,
     name text,
     age integer,
     score real not null default 0,
     active integer not null default true check (active in (0, 1)),
     created integer not null
   ) strict;
   -- Orders belong to a user, and go when the user does.
   create table orders (
     id integer primary key autoincrement,
     user_id integer not null references users(id) on delete cascade on update cascade,
     status text not null default 'new' check (status in ('new', 'paid', 'sent')),
     cents integer not null,
     note text,
     weight real,
     constraint not_free check (cents >= 0 or note is not null)
   ) strict;
   create index orders_by_user on orders (user_id, id desc);`,
  `create table if not exists items (
     order_id integer not null,
     line integer not null,
     sku text not null collate nocase,
     count integer not null default 1,
     price real,
     primary key (order_id, line),
     foreign key (order_id) references orders (id) on delete cascade
   ) strict, without rowid;
   create unique index items_sku on items (order_id, sku);
   create unique index paid_once on orders (user_id) where status = 'paid';
   create table tags (name text primary key, parent text references tags, uses int not null default 0) strict;
   create table odd ("order" integer, "group" text not null default '', key text, "end" real, plan integer) strict;`,
  `insert into tags (name, uses) values ('root', 0), ('it''s', 1);
   update tags set parent = 'root' where name <> 'root';
   alter table tags add column colour text not null default 'grey';
   alter table odd rename column plan to scheme;
   delete from tags where true;`,
];

export const wide = [
  `create table a (id integer primary key, x integer, y text, z real) strict;
   create table b (id integer primary key, a_id integer references a on delete set null, x integer not null, y text not null, z real not null) strict;
   create table c (k text not null, v integer, primary key (k)) strict;
   create table log (at integer not null, what text not null default (lower('NOTE')), n integer default -1) strict;`,
];

const t = "create table t (id integer primary key, a integer, b text, c real) strict;";

// Both take these, one after the other in one database.
export const goodMigrations = [
  [t, "alter table t add column d integer not null default 0;"],
  [t, "alter table t add d text default 'x' check (d <> 'y');"],
  [t, "alter table t add column d real default -1.5;"],
  [t, "alter table t add column d integer references t(id) on delete set null;"],
  [t, "alter table t add column d integer not null default true;"],
  [t, "alter table t add column d integer default (1);"],
  [t, "-- destroys: t.a\nalter table t drop column a;"],
  [t, "-- Destroys: T.A, t.b\nalter table T drop A; alter table t drop column b;"],
  [t, "-- destroys: t\ndrop table t;", t],
  [t, "alter table t rename to u; create table t (id integer primary key) strict; insert into u (a) values (1);"],
  [t, "alter table t rename column a to aa; create index i on t (aa); update t set aa = 1 where true;"],
  [t, "alter table t rename a to aa; alter table t rename to v; alter table v rename aa to a;"],
  [t, "create index i on t (a, b desc);", "drop index i;", "create index i on t (b collate nocase);"],
  [t, "create index i on t (lower(b)) where a is not null;", "drop index if exists i; -- destroys: t.a\nalter table t drop column a;"],
  [t, "create index i on t (a + 1, coalesce(b, ''));"],
  // The recipe for changing a column.
  [t, `create table t_new (id integer primary key, a text, b text, c real) strict;
       insert into t_new select id, cast(a as text), b, c from t;
       -- destroys: t
       drop table t;
       alter table t_new rename to t;`, "update t set a = 'x' where true;"],
  ["create table p (id integer primary key) strict; create table q (id integer primary key, p integer references p (id)) strict;",
    "create table p2 (id integer primary key, n text) strict; insert into p2 (id) select id from p; -- destroys: p\ndrop table p; alter table p2 rename to p;",
    "insert into q (p) values (null);"],
  ["create table p (id integer primary key) strict; create table q (p integer references p (id)) strict;", "alter table p rename column id to pid; alter table p rename to pp;", "insert into pp default values; insert into q values (1);"],
  ["create table p (a integer, b integer, primary key (a, b)) strict; create table q (x integer, y integer, foreign key (x, y) references p) strict; insert into q values (null, 1);"],
  ["create table p (a integer, b integer, unique (a, b)) strict; create table q (x integer, y integer, foreign key (y, x) references p (b, a)) strict; insert into q values (null, 1);"],
  ["create table p (a integer) strict; create unique index pa on p (a); create table q (x integer references p (a) deferrable initially deferred) strict; insert into q values (null);"],
  ["create table t (a integer check (a > 0), b integer) strict; -- destroys: t.a\nalter table t drop column a;"],
  ["create table t (a integer check (b > 0), b integer) strict;"],
  ["create table t (a int primary key, b text) strict; insert into t (a) values (1);"],
  ["create table t (a integer, primary key (a)) strict; insert into t default values;"],
  ["create table t (a text, b text default ('x' || 'y'), check (length(a) > 1), constraint c unique (a, b)) strict; insert into t (a) values ('ab');"],
  ["create table t (a real default 1, b real default 1e3, c text default 'it''s') strict; insert into t (b) values (2);"],
  ["/* one */ create /* two */ table t -- three\n (a integer -- four\n) strict -- five"],
  [";;create table t (a integer) strict;;; create index i on t (a);;"],
  ["create table \"order\" (\"select\" integer, key text, first integer, action text, row integer) strict; insert into \"order\" (\"select\", key) values (1, 'a'); update \"order\" set first = \"select\" where action is null;"],
  ["create table t (a integer not null default (1 + 2), b text) strict; with x as (select 1 as n) insert into t (a) select n from x;"],
  ["CREATE TABLE T (A INTEGER NOT NULL, B TEXT DEFAULT NULL) STRICT; INSERT INTO t (a) VALUES (1);"],
  ["create table t (a integer primary key autoincrement) strict; insert into t default values; -- destroys: t\ndrop table t;"],
];

// Neither takes the last of these.
export const badMigrations = [
  ["create table t (a integer, a text) strict;"],
  ["create table t (a integer primary key, b integer primary key) strict;"],
  ["create table t (a integer primary key, b integer, primary key (b)) strict;"],
  ["create table t (a varchar(20)) strict;"],
  ["create table t (a) strict;"],
  ["create table t (a bigint) strict;"],
  ["create table t (a boolean) strict;"],
  ["create table t (a text primary key autoincrement) strict;"],
  ["create table t (a int primary key autoincrement) strict;"],
  ["create table t (a integer) strict, without rowid;"],
  ["create table t (a integer check (nothing > 1)) strict;"],
  ["create table t (a integer check (count(a) > 1)) strict;"],
  ["create table t (a integer check (a in (select 1))) strict;"],
  ["create table t (a integer, unique (b)) strict;"],
  ["create table t (a integer, foreign key (b) references t (a)) strict;"],
  ["create table t (a integer, foreign key (a) references t (a, b)) strict;"],
  ["create table t (a integer default (b)) strict;"],
  ["create table t (a integer default b + 1) strict;"],
  [t, t],
  [t, "create index i on t (nothing);"],
  [t, "create index i on nothing (a);"],
  [t, "create index i on t (a); create index i on t (b);"],
  [t, "create index t on t (a);"],
  [t, "create index i on t (a) where b in (select 'x');"],
  [t, "create index i on t (count(a));"],
  [t, "drop table nothing;"],
  [t, "drop index nothing;"],
  [t, "alter table nothing add column a integer;"],
  [t, "alter table t add column a integer;"],
  [t, "alter table t add column d integer primary key;"],
  [t, "alter table t add column d integer unique;"],
  [t, "alter table t rename column a to b;"],
  [t, "alter table t rename column nothing to d;"],
  [t, "alter table t rename to t;"],
  [t, "create table u (a integer) strict; alter table t rename to u;"],
  [t, "create index i on t (a); alter table t rename to i;"],
  [t, "-- destroys: t.id\nalter table t drop column id;"],
  [t, "create index i on t (a); -- destroys: t.a\nalter table t drop column a;"],
  [t, "create index i on t (b) where a > 1; -- destroys: t.a\nalter table t drop column a;"],
  ["create table t (a integer, b integer check (a > b)) strict; -- destroys: t.a\nalter table t drop column a;"],
  ["create table t (a integer, b integer, check (a > b)) strict; -- destroys: t.a\nalter table t drop column a;"],
  ["create table t (a integer, b integer unique) strict; -- destroys: t.b\nalter table t drop column b;"],
  ["create table t (a integer) strict; -- destroys: t.a\nalter table t drop column a;"],
  ["create table t (a integer primary key, b integer references t) strict; create table u (b integer, foreign key (b) references t) strict; -- destroys: u.b\nalter table u drop column b;"],
  [t, "insert into t (nothing) values (1);"],
  [t, "insert into nothing values (1);"],
  [t, "create table u (a integer) strict"  + " create table v (a integer) strict;"],
  [t, "create table sqlite_u (a integer) strict;"],
];

// SQLite takes these, and Cairn refuses them on purpose: each with words from its message.
export const strictMigrations = [
  [["create table t (a integer);"], "strict"],
  [["create table t (a text primary key) without rowid;"], "strict"],
  [["create table t (a blob) strict;"], "later version"],
  [["create table t (a any) strict;"], "later version"],
  [["create table t (a integer, b integer generated always as (a)) strict;"], "generated"],
  [["create table t (a integer) strict; create view v as select a from t;"], "create view"],
  [["create table t (a integer) strict; create trigger g after insert on t begin select 1; end;"], "create trigger"],
  [["create temp table t (a integer) strict;"], "temporary"],
  [["create table t as select 1 as a;"], "create table ... as"],
  [["create virtual table t using fts5(a);"], "create virtual"],
  [["pragma user_version = 3;"], "step of a migration"],
  [["vacuum;"], "step of a migration"],
  [["begin; create table t (a integer) strict; commit;"], "transaction"],
  [["attach ':memory:' as other;"], "step of a migration"],
  [["select 1;"], "does nothing"],
  [["create table _cairn_x (a integer) strict;"], "belong to the tools"],
  [["create table json_each (a integer) strict;"], "something else"],
  [["create table excluded (a integer) strict;"], "something else"],
  [["create table t (rowid integer) strict;"], "row's number"],
  [["create table t (a integer references missing) strict;"], "isn't there"],
  [["create table p (a integer) strict; create table t (a integer references p (a)) strict;"], "isn't its primary key"],
  [["create table p (a integer primary key) strict; create table t (a integer references p (b)) strict;"], "doesn't have"],
  [["create table p (a integer primary key) strict; create table t (a text references p) strict;"], "another type"],
  [["create table p (a integer, b integer, primary key (a, b)) strict; create table t (a integer references p) strict;"], "another number of columns"],
  [["create table t (a text default pending) strict;"], "expected a value"],
  [["create table t (a integer default current_timestamp) strict;"], "clock"],
  [["create table t (a integer default 'x') strict;"], "`a` is `integer`"],
  [["create table t (a integer not null default (null)) strict;"], "can't be null"],
  [["create table t (a integer unique on conflict replace) strict;"], "on conflict"],
  [["create table t (a integer primary key desc) strict;"], "an order in a key"],
  [["create table t (a integer, primary key (a desc)) strict;"], "expected|an order"],
  [["create table t (`a` integer) strict;"], "no place"],
  [["create table t ([a] integer) strict;"], "no place"],
  [["create table t (\"a b\" integer) strict;"], "letters"],
  [["create table main.t (a integer) strict;"], "database's name"],
  [["create table t (a integer) strict; create index i on t ('a');"], "by their names"],
  [["create table t (a integer) strict; drop table if exists u;"], "no table"],
  [["create table t (a integer) strict; create table if not exists t (a integer) strict;"], "already"],
  // SQLite takes this one while the table is empty, and the next only since 3.53.
  [[t, "alter table t add column d integer default (1 + 1);"], "plain value"],
  [[t, "alter table t alter column a set not null;"], "`add`, `rename` or `drop`"],
  [[t, "drop table t;"], "destroys"],
  [[t, "alter table t drop column a;"], "destroys"],
  [[t, "-- destroys: t.b\nalter table t drop column a;"], "destroys"],
  [[t, "delete from t;"], "every row"],
  [[t, "update t set a = 1;"], "every row"],
  [[t, "alter table t add column d integer not null;"], "would have no"],
  [[t, "alter table t add column d integer default 1 references t (id);"], "refers to a table and has a default"],
  [[t, "create table u (t integer references t) strict; -- destroys: t\ndrop table t;"], "isn't there"],
  [[t, "create table u (a integer, unique (a, a)) strict;"], "twice"],
];
