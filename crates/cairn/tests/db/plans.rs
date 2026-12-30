//! `cairn db plans` (decision 0137): which queries do more work the more rows there are, and
//! what ends that. Each index it names is put in a migration here, and it has to be right.

use super::Shop;

const TABLES: &str = "create table things (id integer primary key, title text not null, made integer not null) strict;
create table loans (id integer primary key, thing_id integer not null references things (id), who text not null, back integer) strict;
create table \"order\" (id integer primary key, \"group\" text not null, at integer not null) strict;
create index things_made on things (made);
";

const START: &str = "using Std.Db;\nuses Db;\n\nlet db = (await Db.Open())?;\nConsole.Print($\"{await db.First<Id>(\"select id from things\")}\");\n";

/// Slow ones, and after them those that are quick, or want every row there is.
const ASKS: &str = r#"using Std.Db;

public record Id(long Id);
public record N(long N);
public record Name(string? Name);

public async Result<void, DbError> Slow(Db db, string who) uses Db {
    let _ = (await db.Query<Id>($"select id from loans where who = {who}"))?;
    let _ = (await db.Query<Name>($"select l.who as name from things t join loans l on l.thing_id = t.id where t.id = {1}"))?;
    let _ = (await db.Query<N>("select (select count(*) from loans l where l.thing_id = t.id) as n from things t"))?;
    let _ = (await db.Query<Name>("select max(who) as name from loans"))?;
    let _ = (await db.Query<Id>("select id from things order by title limit 20"))?;
    let _ = (await db.Query<Id>("select id from things t where exists (select 1 from loans l where l.thing_id = t.id)"))?;
    let _ = (await db.Execute($"delete from things where id = {1}"))?;
    let _ = (await db.Query<Id>($"select id from things where title like {who}"))?;
    let _ = (await db.Query<N>($"select count(*) as n from \"order\" where \"group\" = {who} and at > {3}"))?;
    let _ = (await db.Query<Id>($"select id from loans where who = {who}"))?;
    return Ok(());
}

public async Result<void, DbError> Quick(Db db, string who) uses Db {
    let _ = (await db.Query<Id>("select id from things"))?;
    let _ = (await db.Query<Id>($"select id from things where id = {1}"))?;
    let _ = (await db.Query<Id>("select id from things order by made desc limit 20"))?;
    let _ = (await db.Query<Id>("select id from things order by title"))?;
    let _ = (await db.Query<Name>("select l.who as name from things t join loans l on l.thing_id = t.id"))?;
    let _ = (await db.Query<N>("select count(*) as n from loans"))?;
    let _ = (await db.Query<Id>("with old as (select id from things where made < 5) select id from old where id = 3"))?;
    let _ = (await db.Execute($"insert into loans (thing_id, who) values ({1}, {who})"))?;
    let _ = (await db.Execute($"update loans set back = {1} where id = {2}"))?;
    let _ = (await db.Execute("delete from loans where true"))?;
    return Ok(());
}
"#;

const SAID: &str = "warning: this query reads all of `loans` to find what its `where` asks for
  --> src/asks.crn:8:33
  --> src/asks.crn:17:33
   | select id from loans where who = ?1
   = help: `create index loans_by_who on loans (who);` ends that

warning: this query reads all of `loans` again for each row it is joined to
  --> src/asks.crn:9:35
   | select l.who as name from things t join loans l on l.thing_id = t.id where t.id = ?1
   = help: `create index loans_by_thing_id on loans (thing_id);` ends that

warning: this query reads all of `loans` again for each row of the query around it
  --> src/asks.crn:10:32
   | select (select count(*) from loans l where l.thing_id = t.id) as n from things t
   = help: `create index loans_by_thing_id on loans (thing_id);` ends that

warning: this query reads all of `loans` to find its greatest or its least
  --> src/asks.crn:11:35
   | select max(who) as name from loans
   = help: `create index loans_by_who on loans (who);` ends that

warning: this query reads and sorts all of `things` to give the first few
  --> src/asks.crn:12:33
   | select id from things order by title limit 20
   = help: `create index things_by_title on things (title);` ends that
";

#[test]
fn a_query_that_reads_a_whole_table_is_told_of_with_the_index_that_ends_it() {
    let Some(shop) = Shop::new("plans", "") else {
        return;
    };
    shop.write("db/0001-tables.sql", TABLES);
    shop.write("src/shared.crn", "");
    shop.write("src/asks.crn", ASKS);
    shop.write("src/main.crn", START);
    // A test's own queries aren't the program's.
    shop.write("tests/asks.crn", "using Std.Db;\n\ntest \"its own\" {\n    let db = (await Db.Open()).Unwrap();\n    Assert.True((await db.Query<Id>(\"select id from loans where back = 3\")).IsOk);\n}\n");
    // It needs no database, and makes nothing: not even one that is behind is looked at.
    let before = shop.everything();
    let plans = |args: &[&str], code: i32| {
        let (got, said) = shop.cairn(&[&["db", "plans"], args].concat());
        assert_eq!(got, Some(code), "{said}");
        said
    };
    let said = plans(&[], 0);
    assert!(before == shop.everything(), "it changed something");
    assert!(said.starts_with(SAID), "{said}\nisn't\n{SAID}");
    for part in [
        "makes an index of `loans` each time it runs, and throws it away\n",
        "reads all of `loans` to find the rows there that point at what it changes\n  --> src/asks.crn:14:31\n   | delete from things where id = ?1\n   = help: `create index loans_by_thing_id on loans (thing_id);` ends that\n",
        "   | select id from things where title like ?1\n   = help: no index that this tried ends that\n",
        "   = help: `create index order_by_group_at on \"order\" (\"group\", at);` ends that\n",
        "\n19 queries, and 9 do more work the more rows there are. That is fine while a table is small.\nAn index goes in a new migration,",
    ] {
        assert!(said.contains(part), "{said}\nhas no {part}");
    }
    assert!(!said.contains("back = 3"), "{said}");
    let json = plans(&["--format", "json"], 0);
    assert!(
        json.starts_with(r#"{"queries":19,"warnings":10,"slow":[{"message":"reads all of `loans` to find what its `where` asks for","table":"loans","sql":"select id from loans where who = ?1","places":[{"file":"src/asks.crn","line":8,"column":33},{"file":"src/asks.crn","line":17,"column":33}],"indexes":["create index loans_by_who on loans (who);"]},"#),
        "{json}"
    );

    // Every index it named, in a migration, which the compiler reads as any other.
    let mut indexes: Vec<&str> = said
        .split('`')
        .filter(|part| part.starts_with("create index "))
        .collect();
    indexes.sort_unstable();
    indexes.dedup();
    assert_eq!(indexes.len(), 4, "{indexes:?}");
    shop.write("db/0002-indexes.sql", &indexes.join("\n"));
    let said = plans(&[], 0);
    assert_eq!(said.matches("create index").count(), 0, "{said}");
    assert!(
        said.ends_with("19 queries, and 2 do more work the more rows there are. That is fine while a table is small.\n"),
        "{said}"
    );

    // One that isn't to be built has no plans, and is told what is wrong as a build is.
    shop.write("src/more.crn", "public long More() => \"one\";\n");
    let said = plans(&[], 1);
    assert!(
        said.contains("  --> src/more.crn:1:") && said.ends_with("error: the project has 1 error, and its queries have no plan until it is put right\n"),
        "{said}"
    );
}

/// An index that SQLite uses isn't one that helps: read whole and sorted, an index is a table.
/// And what isn't told of is told to be well.
#[test]
fn an_index_is_named_only_where_it_ends_the_work_and_no_slow_query_is_called_quick() {
    let Some(shop) = Shop::new("named", "") else {
        return;
    };
    shop.write(
        "db/0001-tables.sql",
        "create table people (id integer primary key, name text not null, email text not null, town text not null, age integer not null) strict;
create table loans (id integer primary key, person_id integer not null references people (id), made integer not null, what text not null) strict;
create table notes (id integer primary key, loan_id integer not null references loans (id)) strict;
create table bans (id integer primary key, person_id integer not null) strict;
create index people_by_town_age on people (town, age);
create index bans_by_person on bans (person_id);
",
    );
    let one = |on: &str| format!("`create index {on};` ends that");
    let two = |a: &str, b: &str| format!("`create index {a};` and `create index {b};` end that");
    let none = "no index that this tried ends that".to_string();
    let slow = [
        (
            "select p.id from people p join loans l on l.person_id = p.id order by l.made desc limit 5",
            one("loans_by_made on loans (made)"),
        ),
        (
            "select id from people order by age limit 5",
            one("people_by_age on people (age)"),
        ),
        (
            "select id from people where name = 'a' or email = 'b'",
            two("people_by_name on people (name)", "people_by_email on people (email)"),
        ),
        (
            "select coalesce(max(made), 0) as id from loans",
            one("loans_by_made on loans (made)"),
        ),
        (
            "select coalesce(max(made), 0) as id from loans where person_id = 3",
            one("loans_by_person_id_made on loans (person_id, made)"),
        ),
        (
            "select id from people where name glob 'abc*'",
            one("people_by_name on people (name)"),
        ),
        // Neither of them helps without the other.
        (
            "select n.id from people p join loans l on l.person_id = p.id join notes n on n.loan_id = l.id where p.id = 3",
            two("notes_by_loan_id on notes (loan_id)", "loans_by_person_id on loans (person_id)"),
        ),
        // Read through a query that is read as a table.
        (
            "select id from (select id, name from people) as x where x.name = 'a'",
            one("people_by_name on people (name)"),
        ),
        (
            "with x as (select id, name as called from people) select y.id from x as y where y.called = 'a'",
            one("people_by_name on people (name)"),
        ),
        ("select id from people order by lower(name) limit 5", none.clone()),
        ("select id from people order by name collate nocase limit 5", none),
        (
            "select id from loans where what = 'a' order by made limit 5",
            one("loans_by_what_made on loans (what, made)"),
        ),
        // With one on both of its columns, SQLite reads every ban there is, each time.
        (
            "select id from loans where what = 'b' and person_id in (select person_id from bans)",
            one("loans_by_what on loans (what)"),
        ),
    ];
    let quick = [
        "select id from people where town = 'a' order by age limit 5",
        "select id from people where town = 'a' order by name limit 5",
        "select b.id from people a, loans b where b.person_id = a.id",
        "select id from people where 1 = 1",
        "select count(*) as id from people group by town order by count(*) desc limit 5",
    ];
    // SQLite lists a table that points at this one, and reads it only while a row is without
    // what it points at.
    let adds = [
        "insert into people (name, email, town, age) values ('a', 'a', 'a', 1), ('b', 'b', 'b', 2)",
        "insert into people (name, email, town, age) select what, what, what, 1 from loans",
    ];
    let mut main = String::from(
        "using Std.Db;\nuses Db;\n\nrecord Id(long Id);\nlet db = (await Db.Open())?;\n",
    );
    for sql in slow.iter().map(|(sql, _)| sql).chain(&quick) {
        main.push_str(&format!("let _ = await db.Query<Id>(\"{sql}\");\n"));
    }
    for sql in adds {
        main.push_str(&format!("let _ = await db.Execute(\"{sql}\");\n"));
    }
    shop.write("src/shared.crn", "");
    shop.write("src/main.crn", &main);
    let (code, said) = shop.cairn(&["db", "plans"]);
    assert_eq!(code, Some(0), "{said}");
    for (sql, help) in &slow {
        // A long one is cut short.
        let shown: String = sql.chars().take(100).collect();
        let at = said.find(&format!("   | {shown}"));
        let at = at.unwrap_or_else(|| panic!("nothing is said of {sql}\n{said}"));
        let help = format!("   = help: {help}");
        assert_eq!(said[at..].lines().nth(1), Some(help.as_str()), "{sql}");
    }
    for sql in quick.iter().chain(&adds) {
        assert!(!said.contains(&format!("   | {sql}")), "{sql}\n{said}");
    }

    // With all of them there, what is left is what no index ends, and it isn't called quick.
    let mut indexes: Vec<&str> = said
        .split('`')
        .filter(|part| part.starts_with("create index "))
        .collect();
    indexes.sort_unstable();
    indexes.dedup();
    shop.write("db/0002-indexes.sql", &indexes.join("\n"));
    let (_, said) = shop.cairn(&["db", "plans"]);
    assert!(
        said.contains("20 queries, and 2 do more work") && !said.contains("create index"),
        "{said}"
    );
}

/// Two indexes may each end a thing of their own. One was once left out because the query had
/// as much wrong without it as with it, and what was wrong was what that index had ended.
#[test]
fn an_index_is_left_out_only_if_nothing_comes_back_without_it() {
    let Some(shop) = Shop::new("two", "") else {
        return;
    };
    shop.write(
        "db/0001-tables.sql",
        "create table people (id integer primary key, name text not null, age integer not null) strict;
create table loans (id integer primary key, person_id integer not null, what text not null) strict;
create table notes (id integer primary key, loan_id integer not null) strict;
",
    );
    let sql =
        "select n.id from loans l left join people p on l.what = 'a' join notes n on p.age > 5";
    shop.write("src/shared.crn", "");
    shop.write(
        "src/main.crn",
        &format!("using Std.Db;\nuses Db;\n\nrecord Id(long Id);\nlet db = (await Db.Open())?;\nlet _ = await db.Query<Id>(\"{sql}\");\n"),
    );
    let (code, said) = shop.cairn(&["db", "plans"]);
    assert_eq!(code, Some(0), "{said}");
    let made =
        "warning: this query makes an index of `loans` each time it runs, and throws it away\n";
    let at = said.find(made).unwrap_or_else(|| panic!("{said}"));
    assert_eq!(
        said[at..].lines().nth(3),
        Some("   = help: `create index loans_by_what on loans (what);` and `create index people_by_age on people (age);` end that"),
        "{said}"
    );
}

/// A migration that never ends: nine sums of a hundred rows each. All of what it adds is in the
/// migration, so its tables have rows here too.
#[cfg(unix)]
fn endless() -> String {
    let rows: Vec<String> = (1..=100).map(|i| format!("({i}, {i})")).collect();
    let more: Vec<String> = (1..8)
        .map(|i| format!("join t t{i} on t{i}.a >= 0"))
        .collect();
    format!(
        "create table t (id integer primary key, a integer not null) strict;\ninsert into t (id, a) values {};\ncreate table n (c integer not null) strict;\ninsert into n (c) select count(*) from t t0 {};\n",
        rows.join(", "),
        more.join(" ")
    )
}

/// The processes that `parent` started.
#[cfg(unix)]
fn children(parent: u32) -> Vec<String> {
    let out = std::process::Command::new("ps")
        .args(["-A", "-o", "pid=,ppid="])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            let (own, of) = (words.next()?, words.next()?);
            (of == parent.to_string()).then(|| own.to_string())
        })
        .collect()
}

/// Nothing outlives the command that started it, whose caller was told that it failed: not one
/// that works out plans, nor one that changes the database (Phase 7's audit, 7-4).
#[test]
#[cfg(unix)]
fn what_a_command_started_is_over_when_it_is() {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let Some(shop) = Shop::new("endless", "") else {
        return;
    };
    let good = shop.beside();
    shop.write("db/0002-endless.sql", &endless());
    for args in [["db", "plans"].as_slice(), &["db", "migrate", "--apply"]] {
        for signal in ["-TERM", "-KILL"] {
            let mut child = Command::new(env!("CARGO_BIN_EXE_cairn"))
                .args(args)
                .current_dir(&shop.dir)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            let end = Instant::now() + Duration::from_secs(20);
            // By then the database was copied, and the migration is running.
            let copied = || shop.beside().iter().any(|n| n.contains(".db.backup-"));
            // The version is asked first, of a process of its own. The one that works is the one
            // that stays.
            let node = loop {
                assert!(Instant::now() < end, "{args:?}: it never began");
                std::thread::sleep(Duration::from_millis(300));
                let now = children(child.id());
                let began = args[1] == "plans" || copied();
                std::thread::sleep(Duration::from_millis(700));
                if let Some(same) = children(child.id()).into_iter().find(|p| now.contains(p)) {
                    if began {
                        break same;
                    }
                }
            };
            let own = child.id().to_string();
            assert!(Command::new("kill")
                .args([signal, &own])
                .status()
                .unwrap()
                .success());
            child.wait().unwrap();
            let there = || {
                let asked = Command::new("ps")
                    .args(["-o", "stat=", "-p", &node])
                    .output();
                let stat = String::from_utf8_lossy(&asked.unwrap().stdout)
                    .trim()
                    .to_string();
                !stat.is_empty() && !stat.starts_with('Z')
            };
            let end = Instant::now() + Duration::from_secs(10);
            while there() {
                if Instant::now() > end {
                    let _ = Command::new("kill").args(["-KILL", &node]).status();
                    panic!("{args:?}: it goes on after {signal}");
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            // SQLite puts its own two right, when the database is next opened.
            let mut left = shop.beside();
            left.retain(|n| !n.ends_with("-wal") && !n.ends_with("-shm"));
            assert_eq!(left, good, "{args:?} left something after {signal}");
        }
    }
}

/// Plans are worked out on tables with nothing in them, so what takes long is a migration.
#[test]
#[cfg(unix)]
fn plans_that_take_too_long_are_given_up_on() {
    use std::os::unix::fs::PermissionsExt;
    let Some(shop) = Shop::new("forever", "") else {
        return;
    };
    shop.write("db/0002-endless.sql", &endless());
    // The same program with a second in place of a minute.
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    shop.write(
        "sooner.sh",
        &format!("#!/bin/sh\ncase \"$1\" in --version) exec \"{node}\" --version;; esac\nsed 's/const DB_PLANS_MS = 60_000;/const DB_PLANS_MS = 1_000;/' > sooner.mjs\nexec \"{node}\" sooner.mjs\n"),
    );
    let sooner = shop.dir.join("sooner.sh");
    std::fs::set_permissions(&sooner, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(["db", "plans"])
        .current_dir(&shop.dir)
        .env("CAIRN_NODE", &sooner)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.starts_with(
            "error: after 1 seconds `0002-endless` was still running, so this gave up\nhelp: "
        ),
        "{said}"
    );
}
