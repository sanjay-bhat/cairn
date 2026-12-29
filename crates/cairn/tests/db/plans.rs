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
        "   | select id from things where title like ?1\n   = help: no index of the columns it names ends that\n",
        "   = help: `create index order_by_group_at on \"order\" (\"group\", at);` ends that\n",
        "\n19 queries, and 9 do more work the more rows there are. That is fine while a table is small.\nAn index goes in a new migration,",
    ] {
        assert!(said.contains(part), "{said}\nhas no {part}");
    }
    assert!(!said.contains("back = 3"), "{said}");
    let json = plans(&["--format", "json"], 0);
    assert!(
        json.starts_with(r#"{"queries":19,"warnings":[{"message":"reads all of `loans` to find what its `where` asks for","table":"loans","sql":"select id from loans where who = ?1","at":[{"file":"src/asks.crn","line":8,"column":33},{"file":"src/asks.crn","line":17,"column":33}],"indexes":["create index loans_by_who on loans (who);"]},"#),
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
