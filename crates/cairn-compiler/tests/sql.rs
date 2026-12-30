//! The rules a query is held to (spec chapter 8), and text written to break the checker.
//! Whether it reads SQL as SQLite does is `scripts/test-sql.mjs`'s to say, which has the
//! real one to ask.

use cairn_compiler::sql::{
    check_query, losses, At, Checked, Kind, Migration, Part, Schema, SqlError, SqlType, MAX_QUERY,
};
use std::time::{Duration, Instant};

const SHOP: &str = "
    create table users (
      id integer primary key, email text not null unique, name text, age integer,
      created integer not null
    ) strict;
    create table orders (
      id integer primary key, user_id integer not null references users (id),
      cents integer not null, weight real
    ) strict;";

fn migrate(texts: &[&str]) -> Result<Schema, Vec<(usize, SqlError)>> {
    let migrations: Vec<Migration> = texts
        .iter()
        .enumerate()
        .map(|(i, text)| Migration {
            number: i as u32 + 1,
            name: "m",
            text,
        })
        .collect();
    Schema::from_migrations(&migrations)
}

fn shop() -> Schema {
    migrate(&[SHOP]).expect("the shop's schema")
}

/// The parts of a query written with `{}` for each value.
fn parts(sql: &str) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    for (i, text) in sql.split("{}").enumerate() {
        if i > 0 {
            parts.push(Part::Hole);
        }
        parts.push(Part::Text(text));
    }
    parts
}

fn good(sql: &str) -> Checked {
    check_query(&shop(), &parts(sql)).unwrap_or_else(|e| panic!("{sql}: {e:?}"))
}

/// The first error of a query.
fn error(sql: &str) -> SqlError {
    match check_query(&shop(), &parts(sql)) {
        Ok(c) => panic!("taken: {}", c.sql),
        Err(es) => es.into_iter().next().expect("an error"),
    }
}

/// `sql` with the first error's fix made.
fn fixed(sql: &str) -> String {
    let e = error(sql);
    let (at, new) = e.fix.unwrap_or_else(|| panic!("no fix: {}", e.message));
    let mut out = String::new();
    for (i, part) in parts(sql).iter().enumerate() {
        match part {
            Part::Hole => out.push_str("{}"),
            Part::Text(t) if i == at.part => {
                out.push_str(&t[..at.range.start]);
                out.push_str(&new);
                out.push_str(&t[at.range.end..]);
            }
            Part::Text(t) => out.push_str(t),
        }
    }
    out
}

/// SQLite takes a limit below zero for every row, so one that isn't a number written out is
/// written as text where it is below zero, which SQLite stops at (decision 0141).
#[test]
fn a_limit_is_written_so_that_one_below_zero_stops() {
    for (sql, written) in [
        ("select id from users limit 5", "limit 5"),
        // Written out, it says what it means: this is how SQLite skips rows and takes the rest.
        ("select id from users limit -1 offset 5", "limit -1 offset 5"),
        (
            "select id from users limit {} - 1 offset {}",
            "limit case when (?1 - 1) < 0 then 'x' else (?1 - 1) end offset ?2",
        ),
        (
            "select id from users limit({})offset 2",
            "limit( case when (?1) < 0 then 'x' else (?1) end )offset 2",
        ),
        (
            "select id from users limit ({} - 1) * 10 offset (({} - 1) * 10)",
            "limit case when (( ?1 - 1) * 10) < 0 then 'x' else (( ?1 - 1) * 10) end offset (( ?2 - 1) * 10)",
        ),
        (
            "select id from users limit 2 * ({})",
            "limit case when (2 * ( ?1 )) < 0 then 'x' else (2 * ( ?1 )) end",
        ),
        (
            "select id from users where id > {} limit ifnull((select id from orders where id < {} limit {}), 0)",
            "where id > ?1 limit case when (ifnull((select id from orders where id < ?2 limit case when (?3) < 0 then 'x' else (?3) end ), 0)) < 0 then 'x' else (ifnull((select id from orders where id < ?2 limit case when (?3) < 0 then 'x' else (?3) end ), 0)) end",
        ),
        (
            "delete from users where id in (select id from users where id < {} limit {}) and id > {}",
            "id < ?1 limit case when (?2) < 0 then 'x' else (?2) end ) and id > ?3",
        ),
    ] {
        let c = good(sql);
        assert!(c.sql.ends_with(written), "{}", c.sql);
    }
}

#[test]
fn what_is_written_out() {
    let c = good(
        "select id, name -- the user\n  from users\n where id = {} and email in {}\n limit {};",
    );
    assert_eq!(
        c.sql,
        "select id, name from users where id = ?1 and email in \
         (select value from json_each(?2)) limit case when (?3) < 0 then 'x' else (?3) end"
    );
    assert_eq!(c.kind, Kind::Read);
    assert_eq!(c.tables, [("users".to_string(), Kind::Read)]);
    let params: Vec<_> = c
        .params
        .iter()
        .map(|p| (p.ty, p.nullable, p.list))
        .collect();
    assert_eq!(
        params,
        [
            (SqlType::Integer, false, false),
            (SqlType::Text, false, true),
            (SqlType::Integer, false, false),
        ]
    );
    let columns: Vec<_> = c
        .columns
        .iter()
        .map(|c| (c.name.as_str(), c.ty, c.nullable))
        .collect();
    assert_eq!(
        columns,
        [
            ("id", SqlType::Integer, false),
            ("name", SqlType::Text, true)
        ]
    );
}

#[test]
fn a_query_is_one_statement() {
    good("select id from users;");
    for sql in [
        "select id from users; select 1",
        "select id from users; drop table users",
        "select id from users; -- and\n delete from users where true",
        "select id from users;;",
    ] {
        assert!(error(sql).message.contains("one statement"), "{sql}");
    }
    for sql in [
        "",
        "drop table users",
        "pragma foreign_keys",
        "begin",
        "vacuum into 'x'",
    ] {
        assert!(error(sql).message.starts_with("expected `select`"), "{sql}");
    }
}

#[test]
fn a_value_stands_only_where_a_value_may() {
    for (sql, words) in [
        ("select id from users where name = '{}'", "quoted text"),
        (
            "select id from users where name = 'a' || '{}",
            "quoted text",
        ),
        ("select id from users where \"{}\" = 1", "quoted text"),
        ("select id from users -- {}", "a comment"),
        ("select id from users /* {} */", "a comment"),
        ("select id from {}", "a table's name"),
        ("select {}.id from users", "expected"),
        ("select id from users order by {}", "`order by`"),
        ("select id from users order by age + {}", "`order by`"),
        ("select id as {} from users", "a name"),
        ("select id from users limit 1{}", "expected"),
        ("{} id from users", "expected"),
    ] {
        let e = error(sql);
        assert!(e.message.contains(words), "{sql}: {}", e.message);
        // The hole itself is what is pointed at.
        if !sql.starts_with("select {}.") {
            assert_eq!(
                e.at,
                At {
                    part: 1,
                    range: 0..0
                },
                "{sql}"
            );
        }
    }
}

#[test]
fn a_zero_byte_isnt_a_hole() {
    let schema = shop();
    let made = check_query(&schema, &[Part::Text("select id from users where id = \0")]);
    assert!(made.unwrap_err()[0].message.contains("zero byte"));
    assert!(migrate(&["create table t (a integer) strict; \0"]).is_err());
}

#[test]
fn the_type_of_a_value() {
    let of = |sql: &str| {
        let c = good(sql);
        let p = &c.params[0];
        (p.ty, p.nullable, p.null_safe.as_ref().map(|s| s.1))
    };
    use SqlType::{Integer, Real, Text};
    let sql = "select id from users where age = {}";
    assert_eq!(of(sql), (Integer, false, Some("is")));
    let place = good(sql).params[0].null_safe.clone().unwrap().0;
    assert_eq!(&sql[place.range], "=");
    assert_eq!(
        of("select id from users where {} <> name"),
        (Text, false, Some("is not"))
    );
    assert_eq!(
        of("select id from users where age is {}"),
        (Integer, true, None)
    );
    assert_eq!(
        of("select id from orders where weight > {}"),
        (Real, false, None)
    );
    assert_eq!(
        of("update users set name = {} where id = 1"),
        (Text, true, None)
    );
    assert_eq!(
        of("update users set email = {} where id = 1"),
        (Text, false, None)
    );
    assert_eq!(
        of("update users set name = coalesce({}, name) where id = 1"),
        (Text, true, None)
    );
    assert_eq!(
        of("update users set id = {} where id = 1"),
        (Integer, false, None)
    );
    assert_eq!(
        of("insert into users (id, email, created) values ({}, 'a', 1)"),
        (Integer, true, None)
    );
    let unknown = error("select {} as x");
    assert!(unknown.message.contains("what type"));
    assert!(unknown.help.unwrap().contains("cast({value} as text)"));
}

/// `(select count(*) ...)` has a row whatever is in the tables, so only what it counts can
/// make it null. Anything that can leave that row out makes it null again.
#[test]
fn a_subquery_that_always_has_a_row() {
    let null = |sql: &str| good(&format!("select ({sql}) as x")).columns[0].nullable;
    for always in [
        "select count(*) from orders",
        "select count(*) from orders where id = 1",
        "select total(weight) from orders",
        "select 1",
        "select 'a'",
    ] {
        assert!(!null(always), "{always}");
    }
    for sometimes in [
        "select id from orders",
        "select max(cents) from orders",
        "select cast(null as text)",
        "select 1 where false",
        "select 1 from orders",
        "select count(*) from orders group by user_id",
        "select count(*) from orders having count(*) > 1",
        "select count(*) from orders limit 0",
        "select count(*) from orders limit 1 offset 1",
    ] {
        assert!(null(sometimes), "{sometimes}");
    }
}

#[test]
fn every_row_has_to_be_meant() {
    let sql = "delete from users";
    assert!(error(sql).message.contains("every row"));
    assert_eq!(fixed(sql), "delete from users where true");
    good("delete from users where true");
    let sql = "update users set age = {} returning id";
    assert_eq!(
        fixed(sql),
        "update users set age = {} where true returning id"
    );
}

#[test]
fn the_nearest_name() {
    for (sql, right) in [
        ("select nmae from users", "select name from users"),
        (
            "select id from user where id = {}",
            "select id from users where id = {}",
        ),
        ("select u.emial from users u", "select u.email from users u"),
        (
            "select id from users where id = {} and agee = 3",
            "select id from users where id = {} and age = 3",
        ),
        (
            "update users set nam = {} where id = 1",
            "update users set name = {} where id = 1",
        ),
        (
            "select lenght(name) as n from users",
            "select length(name) as n from users",
        ),
        // SQLite would read this name as text.
        (
            "select id from users where email = \"paid\"",
            "select id from users where email = 'paid'",
        ),
        (
            "select id from users where name = null",
            "select id from users where name is null",
        ),
    ] {
        assert_eq!(fixed(sql), right);
        good(right);
    }
}

#[test]
fn names_that_belong_to_the_tools() {
    for sql in [
        "select name from _cairn_migrations",
        "select name from sqlite_schema",
        "select id as _cairn_x from users",
        "delete from \"_CAIRN_migrations\" where true",
    ] {
        assert!(error(sql).message.contains("belong to the tools"), "{sql}");
    }
}

#[test]
fn an_ambiguous_column() {
    let e = error("select id from users join orders on user_id = users.id");
    assert!(e.message.contains("more than one table"), "{}", e.message);
}

#[test]
fn only_functions_on_the_list() {
    for name in [
        "random",
        "load_extension",
        "readfile",
        "last_insert_rowid",
        "changes",
        "now",
    ] {
        let e = error(&format!("select {name}() as x"));
        assert!(
            e.message.contains("isn't a function"),
            "{name}: {}",
            e.message
        );
    }
    assert!(error("select date(created, 'localtime') as x from users")
        .message
        .contains("machine"));
    assert!(error("select current_timestamp as x")
        .message
        .contains("clock"));
}

/// What `cairn db migrate` says of one before it is applied: rows go by `delete` and `update`
/// too, which need no comment.
#[test]
fn what_a_migration_takes_from_the_rows_there_are_is_listed() {
    let l = losses(
        "-- destroys: Users.age, orders
        alter table users drop column age; drop table orders;
        delete from users where id = 1; delete from Users where id = 2;
        update users set name = 'x' where true;
        create table fresh (id integer primary key) strict;
        insert into fresh (id) select id from users;
        update fresh set id = id + 1 where true; delete from fresh where id = 1;",
    );
    assert_eq!(l.destroys, ["users.age", "orders"]);
    assert_eq!(
        (l.deletes, l.updates),
        (vec!["users".into()], vec!["users".into()])
    );
    assert_eq!(losses(SHOP), Default::default());
}

// The review of 25 December 2026: both were listed as taking nothing.
#[test]
fn what_a_migration_takes_is_listed_whatever_it_calls_the_table() {
    let of = |text: &str| {
        let l = losses(text);
        [l.destroys, l.deletes, l.updates].map(|names| names.join(" "))
    };
    let over = "insert into users (id, name) select id, name from users where true
        on conflict (id) do update set name = '';";
    assert_eq!(of(over), ["", "", "users"]);
    let kept = "insert into users (id, name) values (1, 'a') on conflict (id) do nothing;";
    assert_eq!(of(kept), ["", "", ""]);
    // The old table comes back under its own name.
    let round = "alter table users rename to old_users;
        create table users (id integer primary key) strict;
        alter table users rename to fresh_users;
        alter table old_users rename to users;
        delete from users where true; delete from fresh_users where true;";
    assert_eq!(of(round), ["", "users", ""]);
    let aside = "alter table Users rename to gone; update gone set name = '' where true;
        delete from gone where id = 1;";
    assert_eq!(of(aside), ["", "users", "users"]);
    // What goes is named as it was before, too.
    let dropped = "-- destroys: gone, orders.total
        alter table users rename to gone; drop table gone;
        alter table orders rename column cents to total; alter table orders drop column total;";
    assert_eq!(of(dropped), ["users orders.cents", "", ""]);
    // A table made again after it was dropped is another one: rows of the first were
    // deleted, and the second's are its own.
    let again = "-- destroys: users
        delete from users where id = 1; drop table users;
        create table users (id integer primary key) strict; delete from users where id = 2;";
    assert_eq!(of(again), ["users", "users", ""]);
}

#[test]
fn a_migration_that_destroys_says_so() {
    let made = migrate(&[SHOP, "alter table users drop column age;"]);
    let (file, e) = made.unwrap_err().remove(0);
    assert_eq!(file, 1);
    let (at, text) = e.fix.unwrap();
    assert_eq!(
        (at.range, text.as_str()),
        (0..0, "-- destroys: users.age\n")
    );
    let schema = migrate(&[
        SHOP,
        "-- destroys: users.age\nalter table users drop column age;",
    ]);
    assert!(schema
        .unwrap()
        .table("USERS")
        .unwrap()
        .column("age")
        .is_none());
    assert!(migrate(&[SHOP, "drop table orders;"]).is_err());
    assert!(migrate(&[SHOP, "-- destroys: orders\ndrop table orders;"]).is_ok());
    // It has to be a comment, not text.
    assert!(migrate(&[
        SHOP,
        "update users set name = '-- destroys: orders' where true; drop table orders;"
    ])
    .is_err());
}

#[test]
fn migrations_go_by_their_numbers() {
    let one = Migration {
        number: 1,
        name: "0001-a",
        text: "create table a (x integer) strict;",
    };
    let two = Migration {
        number: 2,
        name: "0002-b",
        text: "alter table a add column y text;",
    };
    let schema = Schema::from_migrations(&[two, one]).unwrap();
    assert_eq!(schema.table("a").unwrap().columns.len(), 2);
    let same = Migration { number: 1, ..two };
    let e = Schema::from_migrations(&[one, same]).unwrap_err();
    assert!(e[0].0 == 1 && e[0].1.message.contains("same number"));
}

#[test]
fn a_type_strict_tables_dont_have() {
    let e = migrate(&["create table t (a varchar(20)) strict;"])
        .unwrap_err()
        .remove(0)
        .1;
    assert_eq!(e.fix.unwrap().1, "text");
    let e = migrate(&["create table t (a blob) strict;"])
        .unwrap_err()
        .remove(0)
        .1;
    assert!(e.message.contains("later version"));
    let e = migrate(&["create table t (a integer);"])
        .unwrap_err()
        .remove(0)
        .1;
    assert_eq!((e.fix.unwrap().1).as_str(), " strict");
}

// ---- Text written to break it ----

/// Far more than any of these takes in a debug build.
const LIMIT: Duration = Duration::from_secs(10);

/// Checks `sql` within the limit, on 4 MB of stack: the least the compiler ever has is the
/// 16 MB of the browser's, and a debug build's frames are several times a release's.
fn hostile(what: &str, sql: &str) -> bool {
    let start = Instant::now();
    let taken = std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(4 << 20)
            .spawn_scoped(s, || check_query(&shop(), &parts(sql)).is_ok())
            .expect("a thread")
            .join()
            .expect("an answer")
    });
    assert!(start.elapsed() < LIMIT, "{what}: {:?}", start.elapsed());
    taken
}

#[test]
fn nested_too_deeply() {
    let n = 12_000;
    let around = |open: &str, inner: &str, close: &str| {
        format!(
            "select {}{inner}{} as x from users",
            open.repeat(n),
            close.repeat(n)
        )
    };
    for (what, sql) in [
        ("brackets", around("(", "1", ")")),
        ("not", around("not ", "1", "")),
        ("minus", around("- ", "1", "")),
        ("minus in brackets", around("-(", "1", ")")),
        ("sums", around("", "1", "+1")),
        ("or", around("", "1", " or 1")),
        ("collate", around("", "name", " collate nocase")),
        ("in", around("", "1", " in(1)")),
        ("case", around("case when ", "1", "")),
        ("functions", around("abs(", "1", ")")),
        ("casts", around("cast(", "1", "")),
        ("subqueries", around("(select ", "1", ")")),
        ("exists", around("exists(select ", "1", ")")),
        (
            "from",
            format!("select 1 as x from {}", "(select 1 as x from ".repeat(3000)),
        ),
        ("with", "with a as (".repeat(5000)),
        ("open", "(".repeat(MAX_QUERY)),
        ("between", around("1 between ", "1", " and 1")),
    ] {
        assert!(!hostile(what, &sql[..sql.len().min(MAX_QUERY)]), "{what}");
    }
    // What is allowed has to fit too, in a tree as deep as it may be.
    let deep = |n: usize| {
        let (open, close) = ("coalesce(name, ".repeat(n), ")".repeat(n));
        format!("select {open}'x'{close} as x from users")
    };
    assert!(hostile("just deep enough", &deep(95)));
    assert!(!hostile("one too deep", &deep(101)));
    let long = |n: usize| format!("select 1{} as x", " + 1".repeat(n));
    assert!(hostile("just long enough", &long(198)));
    assert!(!hostile("one too long", &long(199)));
}

#[test]
fn long_text_doesnt_take_long() {
    let list = |n: usize, f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<Vec<_>>().join(", ");
    let columns = list(499, &|i| format!("c{i} integer"));
    let schema = migrate(&[&format!("create table wide ({columns}) strict;")]).unwrap();
    let many = |sql: String| {
        let start = Instant::now();
        let end = sql.len().min(MAX_QUERY);
        let _ = check_query(&schema, &parts(&sql[..end]));
        assert!(
            start.elapsed() < LIMIT,
            "{:?}: {}",
            start.elapsed(),
            &sql[..60]
        );
    };
    many(format!(
        "select {} from wide",
        list(9_000, &|i| format!("c{}", i % 499))
    ));
    many(format!(
        "select {} from wide",
        list(6_000, &|i| format!("1 as c{i}"))
    ));
    many(format!(
        "select {} from wide",
        list(499, &|_| "wide.*".to_string())
    ));
    many(format!(
        "select {} from wide",
        list(9_000, &|i| format!("x{i}"))
    ));
    many(format!(
        "select 1 as x from wide where c0 in ({})",
        list(20_000, &|i| i.to_string())
    ));
    many(format!(
        "select 1 as x from wide where c0 in ({})",
        list(9_000, &|_| "nope".to_string())
    ));
    many(format!(
        "select count(*) as n from wide group by {}",
        list(9_000, &|i| format!("c{}+1", i % 499))
    ));
    many(format!(
        "select {} from wide group by {}",
        list(400, &|_| format!("c0{}", "+1".repeat(60))).replace(',', " +2 , "),
        list(60, &|_| format!("c0{}", "+1".repeat(60)))
    ));
    many(format!(
        "select 1 as x from {}",
        list(60, &|i| format!("wide w{i}"))
    ));
    many(format!(
        "select c0 as x from {}",
        list(9_000, &|i| format!("wide w{i}"))
    ));
    many(format!(
        "insert into wide values {}",
        list(9_000, &|_| "(1)".to_string())
    ));
    many(format!(
        "insert into wide ({}) values (1)",
        list(9_000, &|_| "c1".to_string())
    ));
    many(format!(
        "with {} select 1 as x",
        list(3_000, &|i| format!("a{i} as (select 1 as x)"))
    ));
    many(format!("select 1 as x{}", " union select 1".repeat(4_000)));
    many(format!("select '{}' as x", "''".repeat(30_000)));
    many(format!("select 1 as x /*{}*/", "/*".repeat(30_000)));
    many(format!("select {} as x", "a".repeat(60_000)));
    many(format!("select {} as x", "9".repeat(60_000)));
    assert!(check_query(&schema, &[Part::Text(&" ".repeat(MAX_QUERY + 1))]).is_err());
    assert!(check_query(&schema, &vec![Part::Hole; 5_000]).is_err());

    let start = Instant::now();
    let big = "create table a (x integer) strict; -- destroys: a\ndrop table a;\n".repeat(15_000);
    assert!(migrate(&[&big]).is_ok());
    let big = (0..15_000).fold(String::new(), |s, i| {
        s + &format!("create table t{i} (x integer) strict;\n")
    });
    assert!(migrate(&[&big]).is_err());
    let rows = "insert into users (email, created) values ('a', 1);\n".repeat(19_000);
    assert!(migrate(&[SHOP, &rows]).is_ok());
    assert!(start.elapsed() < LIMIT, "{:?}", start.elapsed());
}

/// Numbers that are the same every time (xorshift).
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

const SEEDS: &[&str] = &[
    "with t (a, b) as (select id, name from users where age > {}) select t.a, count(*) filter (where b like '%x' escape '!') as n from t left join orders o on o.user_id = t.a group by t.a having n > 1 order by n desc nulls last, 1 limit {} offset 2",
    "insert into users (email, name, created) values ({}, null, -1.5e3), (lower({}), 'it''s', {}) on conflict (email) do update set name = coalesce(excluded.name, name), age = case age when 1 then {} else 3 end where users.age is not null returning id, \"name\" as n",
    "update orders as o set weight = cast({} as real) * 2 / 3 % 4, cents = ~cents & 3 | 1 << 2 where o.id in {} and not exists (select 1 from users u where u.id = o.user_id and u.age between 1 and {}) returning *",
    "delete from users where id not in (select user_id from orders union all select max(id, 3) from users except select 1) or name || 'a' <> {}",
    "select strftime('%Y', created, 'unixepoch') as y, sum(age) + total(age) as s, group_concat(distinct name) as g from (select * from users) group by 1",
    "create table if not exists t (a integer primary key autoincrement, b text not null default ('x' || 'y') check (length(b) > 1), c real references users (id) on delete set null, unique (b, c), foreign key (a) references t (a)) strict; -- destroys: t.d, t",
    "create unique index i on users (lower(name), age desc) where age is not null; alter table users rename column age to years; alter table users add column z integer not null default -1; drop index i; alter table orders rename to o2;",
];

/// Whatever the text, there is an answer, and its errors point into what was given.
#[test]
fn changed_queries_dont_stop_it() {
    let schema = shop();
    let words: Vec<&str> = SEEDS
        .iter()
        .flat_map(|s| s.split(' '))
        .chain([
            "'", "\"", "--", "/*", "*/", "\0", "é", "''", "`", ";", "(", ")", ".", "{}", "9e999",
            "x'", "\n",
        ])
        .collect();
    let mut r = Random(0x9e37_79b9_7f4a_7c15);
    let mut taken = 0;
    for _ in 0..30_000 {
        let seed = SEEDS[r.below(SEEDS.len())];
        let text = if r.below(3) == 0 {
            // Characters.
            let mut chars: Vec<char> = seed.chars().collect();
            for _ in 0..1 + r.below(4) {
                let i = r.below(chars.len());
                if chars.is_empty() {
                    break;
                }
                match r.below(3) {
                    0 => drop(chars.remove(i)),
                    1 => chars.insert(
                        i,
                        [' ', '\'', '"', '(', ')', '\u{0}', '\u{1F41B}', '-', '{'][r.below(9)],
                    ),
                    _ => chars.truncate(i.max(1)),
                }
            }
            chars.into_iter().collect::<String>()
        } else {
            let mut own: Vec<&str> = seed.split(' ').collect();
            for _ in 0..1 + r.below(4) {
                let (i, j) = (r.below(own.len()), r.below(own.len()));
                match r.below(5) {
                    0 => drop(own.remove(i)),
                    1 => own.insert(i, words[r.below(words.len())]),
                    2 => own.swap(i, j),
                    3 => own[i] = words[r.below(words.len())],
                    _ => own.truncate(i.max(1)),
                }
                if own.is_empty() {
                    own.push("select");
                }
            }
            own.join(" ")
        };
        let parts = parts(&text);
        match check_query(&schema, &parts) {
            Ok(c) => {
                taken += 1;
                assert_eq!(
                    c.params.len(),
                    parts.iter().filter(|p| matches!(p, Part::Hole)).count()
                );
                // What is written out is read the same again.
                let again: Vec<Part> = vec![Part::Text(&c.sql)];
                if c.params.is_empty() {
                    let mut read = check_query(&schema, &again).unwrap();
                    // But for where a column stands: comments and line ends are gone.
                    for (one, other) in read.columns.iter_mut().zip(&c.columns) {
                        one.at = other.at.clone();
                    }
                    assert_eq!(read, c, "{text}");
                }
            }
            Err(es) => {
                assert!(!es.is_empty());
                for at in es
                    .iter()
                    .flat_map(|e| [Some(&e.at), e.fix.as_ref().map(|f| &f.0)])
                    .flatten()
                {
                    match parts[at.part] {
                        Part::Text(t) => {
                            assert!(t.get(at.range.clone()).is_some(), "{text}: {at:?}")
                        }
                        Part::Hole => assert_eq!(at.range, 0..0, "{text}"),
                    }
                }
            }
        }
        if let Err(es) = migrate(&[SHOP, &text]) {
            for (file, e) in es {
                let given = [SHOP, &text][file];
                assert!(
                    given.get(e.at.range.clone()).is_some(),
                    "{text}: {:?}",
                    e.at
                );
            }
        }
    }
    assert!(
        taken > 100,
        "{taken} of the changed queries are still right"
    );
}

/// What `cairn db plans` is told of each part of a statement (decision 0137).
#[test]
fn what_each_part_looks_for() {
    // As `table a.b=, c< order d`, the columns it holds to a value, between two, and sorts by.
    let said = |sql: &str| -> Vec<String> {
        let one = |of: &[(Option<String>, String)], sign: &str| -> Vec<String> {
            let named = |(t, c): &(Option<String>, String)| match t {
                Some(t) => format!("{t}.{c}{sign}"),
                None => format!("{c}{sign}"),
            };
            of.iter().map(named).collect()
        };
        let part = |l: &cairn_compiler::sql::Looks| {
            let from = l
                .from
                .iter()
                .map(|(called, table)| format!("{table} {called}"));
            let mut all: Vec<String> = from.collect();
            all.extend(l.filtered.then(|| "where".into()));
            all.extend(one(&l.equal, "="));
            all.extend(one(&l.range, "<"));
            all.extend(one(&l.either, "?"));
            all.extend(l.sorted.then(|| "sorted".into()));
            all.extend(one(&l.order, " sorts"));
            all.extend(l.limited.then(|| "limit".into()));
            all.join(", ")
        };
        good(sql).looks.iter().map(part).collect()
    };
    for (sql, parts) in [
        ("select id from users", &["users users"][..]),
        (
            "select id from users u where u.name = {} and id > 3 order by email limit 2",
            &["users u, where, u.name=, id<, sorted, email sorts, limit"],
        ),
        // Either side of an `or` may be the one.
        (
            "select id from users where name = 'a' or email = 'b' and id > 3",
            &["users users, where, name?, email?, id?"],
        ),
        (
            "select id from users where name like 'a%' order by lower(name) limit 1",
            &["users users, where, name<, sorted, limit"],
        ),
        (
            "select id from users where not name = 'a'",
            &["users users, where"],
        ),
        (
            "select max(name) as m from users",
            &["users users, name sorts"],
        ),
        (
            "select coalesce(max(name), '') as m from users",
            &["users users, name sorts"],
        ),
        // What groups are sorted by, no index has.
        (
            "select name from users group by name order by count(*) limit 3",
            &["users users, limit"],
        ),
        // What is asked of a query that is read as a table is asked of the table in it.
        (
            "select x.n from (select name as n, id from users u) as x where x.n = 'a' order by id limit 1",
            &[
                "users u, where, name=, sorted, id sorts, limit",
                "where, x.n=, sorted, id sorts, limit",
            ],
        ),
        (
            "with x as (select * from users), y as (select id, email as e from x) select id from y as z where z.e > 'a'",
            &["users users, where, email<", "x x, where, email<", "y z, where, z.e<"],
        ),
        // Not of one that takes its first few, or groups them: those are others' rows.
        (
            "select n from (select name as n from users limit 3) as x where n = 'a'",
            &["users users, limit", "where, n="],
        ),
        // Only how two are joined, and nothing at all.
        (
            "select u.id from users u, orders o where o.user_id = u.id",
            &["users u, orders o, o.user_id=, u.id="],
        ),
        ("select id from users where 1 = 1", &["users users"]),
        (
            "select id from users where name in ('a', 'b') and id between 1 and 9",
            &["users users, where, name=, id<"],
        ),
        // One inside another is a part of its own, and so is each side of a `union`.
        (
            "select id from users where id in (select user_id from orders where cents = 5)",
            &["users users, where, id=", "orders orders, where, cents="],
        ),
        (
            "select id from users union select id from orders order by 1",
            &["users users", "orders orders"],
        ),
        // Every row is what these want.
        ("delete from users where true", &["users users"]),
        (
            "update users set name = 'x' where name = 'y'",
            &["users users, where, name="],
        ),
        ("insert into users (email, created) values ('a', 1)", &[]),
    ] {
        assert_eq!(said(sql), parts, "{sql}");
    }
}
