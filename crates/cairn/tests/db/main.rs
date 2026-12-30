//! `Std.Db` (decision 0113), from the text of a program to the rows of a file: projects with
//! migrations, run and tested by `cairn`. The host's half alone is `scripts/test-db.mjs`, and
//! what SQL is accepted is `scripts/test-sql.mjs`. Needs Node.js 24 or later; without it these
//! tests say so and pass.

mod backup;
mod example;
mod limit;
mod migrate;
mod plans;

use std::path::{Path, PathBuf};
use std::process::Command;

fn node() -> Option<String> {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let out = Command::new(&node)
        .args(["-p", "process.versions.node.split('.')[0]"])
        .output()
        .ok()?;
    let major: u32 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
    if major < 24 {
        let required = std::env::var_os("CAIRN_REQUIRE_NODE").is_some();
        assert!(!required, "these need Node.js 24 or later");
        eprintln!("skipped: no Node.js 24 or later");
        return None;
    }
    Some(node)
}

const TABLES: &str = "create table users (
    id integer primary key,
    email text not null unique,
    name text not null,
    nick text,
    score real not null default 0,
    made_at integer not null default 0
) strict;
create table orders (
    id integer primary key,
    user_id integer not null references users(id),
    cents integer not null constraint paid check (cents > 0)
) strict;
";

/// What the programs below share.
const SHARED: &str = r#"using Std.Db;

public record Count(long N);
public enum Why { Asked, Db(DbError Why) }

public async Result<long, DbError> Add(Db db, string email) uses Db
    => await db.Execute($"insert into users (email, name) values ({email}, {email})");

public async long Users(Db db) uses Db.Read {
    let n = await db.First<Count>("select count(*) as n from users");
    return match n { Ok(Some(c)) => c.N, _ => -1L };
}
"#;

struct Shop {
    dir: PathBuf,
    node: String,
}

impl Drop for Shop {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

impl Shop {
    /// A project whose entry file is `main`, with its database's file made.
    fn new(name: &str, main: &str) -> Option<Shop> {
        let node = node()?;
        let dir = std::env::temp_dir().join(format!("cairn-db-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        for part in ["src", "db", "data", "tests"] {
            std::fs::create_dir_all(dir.join(part)).unwrap();
        }
        let shop = Shop { dir, node };
        shop.write(
            "cairn.toml",
            "[package]\nname = \"shop\"\n\n[database]\ndialect = \"sqlite\"\nfile = \"data/shop.db\"\n\n[run]\ngrant = [\"Db\", \"Clock\"]\n",
        );
        shop.write("db/0001-tables.sql", TABLES);
        shop.write("src/shared.crn", SHARED);
        shop.write("src/main.crn", main);
        shop.migrate();
        Some(shop)
    }

    fn write(&self, path: &str, text: &str) {
        std::fs::write(self.dir.join(path), text).unwrap();
    }

    /// Applies the project's migrations.
    fn migrate(&self) {
        let (code, said) = self.cairn(&["db", "migrate", "--apply"]);
        assert_eq!(code, Some(0), "{said}");
    }

    /// Every file and folder of the project but its programs, each file with what is in it.
    fn everything(&self) -> Vec<(PathBuf, Vec<u8>)> {
        fn walk(at: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
            let mut there: Vec<PathBuf> = std::fs::read_dir(at)
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
            there.sort();
            for path in there {
                if path.is_dir() {
                    out.push((path.clone(), Vec::new()));
                    walk(&path, out);
                } else {
                    let bytes = std::fs::read(&path).unwrap();
                    out.push((path, bytes));
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.dir, &mut out);
        out
    }

    /// The names of what is beside the database.
    fn beside(&self) -> Vec<String> {
        let there = std::fs::read_dir(self.dir.join("data")).unwrap();
        let mut names: Vec<String> = there
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// Runs SQL on the database as its owner might by hand.
    fn by_hand(&self, sql: &str) {
        let script = "const { DatabaseSync } = await import('node:sqlite'); const db = new DatabaseSync('data/shop.db'); db.exec(process.argv[1]); db.close();";
        let out = Command::new(&self.node)
            .args(["--input-type=module", "-e", script, sql])
            .current_dir(&self.dir)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{said}");
    }

    fn cairn(&self, args: &[&str]) -> (Option<i32>, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
            .args(args)
            .current_dir(&self.dir)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
        (out.status.code(), said.into_owned())
    }

    /// Runs the project, which has to end well, and gives what it printed.
    fn run(&self) -> String {
        let (code, said) = self.cairn(&["run"]);
        assert_eq!(code, Some(0), "{said}");
        said
    }

    /// Runs `main` in place of the entry file.
    fn then(&self, main: &str) -> String {
        self.write("src/main.crn", main);
        self.run()
    }

    /// How many users the file has, asked by a program of its own.
    fn users(&self) -> String {
        self.then(HOW_MANY).trim().to_string()
    }
}

const HOW_MANY: &str = "using Std.Db;\nuses Db.Read;\nlet db = (await Db.Open())?;\nConsole.Print($\"{await Users(db)}\");\n";

const OPENS: &str =
    "using Std.Db;\nuses Db.Read;\nConsole.Print($\"{(await Db.Open()).Map(_ => 0)}\");\n";

#[test]
fn rows_come_back_as_the_records_they_were_put_in_as() {
    let main = r#"using Std.Db;
using Std.Time;
uses Db;

record User(long Id, string Email, string Name, string? Nick, double Score, Instant MadeAt);
record Pair(int Id, bool Good);

let db = (await Db.Open())?;
let bad = "Robert'); drop table users;--";
let odd = "{x} \"q\" \\ é 🦀";
let none: string? = None;
let now = Instant.Parse("2026-12-24T10:00:00.250Z").Unwrap();
Console.Print($"{await db.Execute($"insert into users (email, name, nick, score, made_at) values ({"a@x.test"}, {bad}, {none}, {-0.1}, {now})")}");
Console.Print($"{await db.Execute($"insert into users (email, name, nick, made_at) values ({"b@x.test"}, {odd}, {Some("bo")}, {now})")}");
let rows = await db.Query<User>($"""
    select u.id, u.email, u.name, u.nick, u.score, u.made_at  -- "one's own"
    from users u
    where u.made_at = {now} and u.nick is {none}
    """);
Console.Print($"{rows}");
let bo = (await db.First<User>($"select id, email, name, nick, score, made_at from users where nick = {"bo"}"))?;
Console.Print(bo.Unwrap().Name);
Console.Print($"{await db.First<User>($"select id, email, name, nick, score, made_at from users where name = {"' or 1=1 --"}")}");
Console.Print($"{await db.Query<Pair>($"select id, score = {0.0} as good from users where id in {[1L, 2L, 3L]} order by id")}");
Console.Print($"{await db.Query<Pair>($"select id, true as good from users where id in {[]}")}");
Console.Print($"{await db.Query<Count>($"update users set score = score + {1.5} where id > {0} returning id as n")}");
"#;
    let Some(shop) = Shop::new("rows", main) else {
        return;
    };
    let want = "Ok(1)
Ok(1)
Ok([User(Id: 1, Email: \"a@x.test\", Name: \"Robert'); drop table users;--\", Nick: None, Score: -0.1, MadeAt: 2026-12-24T10:00:00.250Z)])
{x} \"q\" \\ é 🦀
Ok(None)
Ok([Pair(Id: 1, Good: false), Pair(Id: 2, Good: true)])
Ok([])
Ok([Count(N: 1), Count(N: 2)])
";
    assert_eq!(shop.run(), want);
    assert_eq!(shop.users(), "2");
}

#[test]
fn each_failure_says_which_it_is() {
    let main = r#"using Std.Db;
uses Db;

let db = (await Db.Open())?;
let _ = await Add(db, "a");
Console.Print($"{await Add(db, "a")}");
Console.Print($"{await db.Execute($"insert into orders (user_id, cents) values ({99}, {1})")}");
Console.Print($"{await db.Execute($"insert into orders (user_id, cents) values ({1}, {-1})")}");
Console.Print($"{await db.Query<Count>("select 9223372036854775807 + id as n from users")}");
Console.Print($"{await db.Query<Count>($"select id as n from users limit {0 - 1}")}");
Console.Print($"{await db.Execute($"update users set score = {0.0 / 0.0} where true")}");
Console.Print($"{await db.Execute($"update users set score = {-1.0 / 0.0} where true")}");
var kept: Db? = None;
let _ = await db.Transaction<long, DbError>(tx => { kept = Some(tx); Add(tx, "b") });
Console.Print($"{await Add(kept.Unwrap(), "c")}");
Console.Print($"{await kept.Unwrap().Transaction(tx => Add(tx, "c"))}");
for (var i = 0; i < 330; i += 1) { let _ = await Add(db, $"u{i}"); }
Console.Print($"{await db.Query<Count>("select a.id as n from users a cross join users b")}");
"#;
    let Some(shop) = Shop::new("cases", main) else {
        return;
    };
    let said = shop.run();
    let want = [
        "Err(Duplicate(Key: \"users.email\"))",
        "Err(BrokenReference)",
        "Err(CheckFailed(Why: \"the check `paid` on `orders`\"))",
        "Err(Failed(Why: ",
        "Err(Refused(Why: \"a `limit` is below zero, which SQLite takes for every row, or past 64 bits\"))",
        "Err(Refused(Why: \"a statement was given a value that isn't a finite number\"))",
        "Err(Refused(Why: \"a statement was given a value that isn't a finite number\"))",
        "Err(Refused(Why: ",
        "Err(Refused(Why: ",
        "Err(TooManyRows(Limit: 100000))",
    ];
    assert_eq!(said.lines().count(), want.len(), "{said}");
    for (line, want) in said.lines().zip(want) {
        assert!(line.starts_with(want), "{line}\nnot {want}");
    }

    // Trouble with the file itself is the program's to hear of. (One that is behind, or isn't
    // there, stops the run before it starts: `a_run_never_starts_on_a_database_that_is_behind`.)
    shop.write("src/main.crn", OPENS);
    // The endings of its lines aren't what a migration says.
    shop.write("db/0001-tables.sql", &TABLES.replace('\n', "\r\n"));
    assert_eq!(shop.run(), "Ok(0)\n");
    shop.write(
        "data/shop.db",
        "not a database, and long enough to be looked at as one",
    );
    let said = shop.run();
    assert!(
        said.starts_with("Err(Unavailable(Why: ") && said.contains("isn't a SQLite database"),
        "{said}"
    );
}

/// Every way out of a transaction that isn't `Ok` leaves the file as it was.
#[test]
fn what_a_transaction_did_is_kept_only_when_it_ends_well() {
    let main = r#"using Std.Db;
using Std.Time;
uses Db, Clock;

async Result<long, Why> Says(Db tx, string email, bool well) uses Db {
    let n = (await Add(tx, email)).MapErr(e => Why.Db(e))?;
    if (!well) { return Err(Why.Asked); }
    return Ok(n);
}
async Result<long, Why> Slow(Db tx, string email) uses Db, Clock {
    let n = (await Add(tx, email)).MapErr(e => Why.Db(e))?;
    await Time.Sleep(Duration.Seconds(30L));
    return Ok(n);
}
async Result<long, Why> Outer(Db tx, bool well, bool then) uses Db {
    let _ = await Add(tx, "outer");
    Console.Print($"  inner: {await tx.Transaction(inner => Says(inner, "inner", well))}");
    Console.Print($"  inside: {await Users(tx)}");
    if (!then) { return Err(Why.Asked); }
    return Ok(0L);
}

let db = (await Db.Open())?;
Console.Print($"{await db.Transaction(tx => Says(tx, "a", true))} {await Users(db)}");
Console.Print($"{await db.Transaction(tx => Says(tx, "b", false))} {await Users(db)}");
Console.Print($"{await db.Transaction(tx => Says(tx, "a", true))} {await Users(db)}");
Console.Print($"{await db.Transaction(tx => Slow(tx, "c")).WithTimeout(Duration.Milliseconds(50L))} {await Users(db)}");
Console.Print($"{await db.Transaction(tx => Outer(tx, false, true))} {await Users(db)}");
Console.Print($"{await db.Execute("delete from users where email = 'outer'")}");
Console.Print($"{await db.Transaction(tx => Outer(tx, true, false))} {await Users(db)}");

// Two at once: one waits for the other.
let one = db.Transaction(tx => Says(tx, "one", true));
let two = db.Transaction(tx => Says(tx, "two", true));
let three = Add(db, "three");
Console.Print($"{await one} {await two} {await three} {await Users(db)}");

// A task cancelled while it waits for its turn, and one cancelled inside a transaction
// inside a transaction.
let slow = db.Transaction(tx => Slow(tx, "s"));
let late = db.Transaction(tx => Says(tx, "late", true)).WithTimeout(Duration.Milliseconds(20L));
Console.Print($"{await late}");
Console.Print($"{await slow.WithTimeout(Duration.Milliseconds(20L))} {await Users(db)}");
let deep = db.Transaction(tx => Deep(tx));
Console.Print($"{await deep.WithTimeout(Duration.Milliseconds(30L))} {await Users(db)}");
async Result<Result<long, Why>, DbError> Deep(Db tx) uses Db, Clock {
    let _ = await Add(tx, "deep");
    return await tx.Transaction(inner => Slow(inner, "deeper"));
}
"#;
    let Some(shop) = Shop::new("transactions", main) else {
        return;
    };
    let said = shop.run();
    let want = r#"Ok(Ok(1)) 1
Ok(Err(Asked)) 1
Ok(Err(Db(Why: Duplicate(Key: "users.email")))) 1
Err(TimedOut(After: 50ms)) 1
  inner: Ok(Err(Asked))
  inside: 2
Ok(Ok(0)) 2
Ok(1)
  inner: Ok(Ok(1))
  inside: 3
Ok(Err(Asked)) 1
Ok(Ok(1)) Ok(Ok(1)) Ok(1) 4
Err(TimedOut(After: 20ms))
Err(TimedOut(After: 20ms)) 4
Err(TimedOut(After: 30ms)) 4
"#;
    assert_eq!(said, want);
    assert_eq!(shop.users(), "4");

    // A panic ends the program, and so does the limit on its steps.
    let ends = |body: &str| {
        shop.write(
            "src/main.crn",
            &format!(
                "using Std.Db;\nuses Db;\nlet db = (await Db.Open())?;\nlet _ = await db.Transaction(tx => Work(tx));\nasync Result<long, DbError> Work(Db tx) uses Db {{\n    let n = (await Add(tx, \"gone\"))?;\n    Console.Print($\"added {{n}}\");\n    {body}\n    return Ok(n);\n}}\n"
            ),
        );
    };
    ends("if (n > 0L) { panic(\"no\"); }");
    let (code, said) = shop.cairn(&["run"]);
    assert!(
        code != Some(0) && said.contains("added 1") && said.contains("panic"),
        "{said}"
    );
    assert_eq!(shop.users(), "4");
    ends("var i = 0; while (n > 0L) { i = (i + 1) % 7; }");
    let (code, said) = shop.cairn(&["run", "--steps", "20000"]);
    assert!(code != Some(0) && said.contains("added 1"), "{said}");
    assert_eq!(shop.users(), "4");
}

/// A stream that is left, a `?` in the middle, the same database asked for twice, and rows
/// given by a statement that writes.
#[test]
fn a_transaction_left_in_the_middle_is_undone() {
    let main = r#"using Std.Db;
uses Db;

async Stream<long> Kept(Db db) uses Db {
    let _ = await db.Transaction(tx => Add(tx, "kept"));
    yield 1L;
    let _ = await db.Transaction(tx => Add(tx, "never"));
    yield 2L;
}
async Result<long, DbError> Twice(Db tx) uses Db {
    let _ = (await Add(tx, "same"))?;
    let _ = (await Add(tx, "same"))?;
    return Ok(2L);
}
async Result<long, DbError> Goes(Db tx) uses Db {
    let deep = await tx.Transaction(inner => Twice(inner));
    let rows = await tx.Query<Count>("insert into users (email, name) values ('r', 'r'), ('s', 's') returning id as n");
    Console.Print($"{deep} {rows}");
    return Ok(3L);
}

let db = (await Db.Open())?;
let same = (await Db.Open())?;
await foreach (x in Kept(db)) { Console.Print($"got {x}"); break; }
Console.Print($"{await Users(db)}");
Console.Print($"{await same.Transaction(tx => Twice(tx))} {await Users(db)}");
Console.Print($"{await same.Transaction(tx => Goes(tx))} {await Users(db)}");
Console.Print($"{await Task.All([db.Transaction(tx => Twice(tx)), same.Transaction(tx => Twice(tx))])} {await Users(db)}");
"#;
    let Some(shop) = Shop::new("left", main) else {
        return;
    };
    let want = "got 1
1
Ok(Err(Duplicate(Key: \"users.email\"))) 1
Ok(Err(Duplicate(Key: \"users.email\"))) Ok([Count(N: 2), Count(N: 3)])
Ok(Ok(3)) 3
Ok([Err(Duplicate(Key: \"users.email\")), Err(Duplicate(Key: \"users.email\"))]) 3
";
    assert_eq!(shop.run(), want);
    assert_eq!(shop.users(), "3");
}

/// The `Db` outside waits while a transaction is open, and says so when it has waited long.
#[test]
fn a_db_used_inside_its_own_transaction_is_busy() {
    let main = r#"using Std.Db;
uses Db;
let db = (await Db.Open())?;
Console.Print($"{await db.Transaction<long, DbError>(tx => Add(db, "a"))} {await Users(db)}");
"#;
    let Some(shop) = Shop::new("busy", main) else {
        return;
    };
    assert_eq!(shop.run(), "Ok(Err(Busy)) 0\n");
}

/// What a run may do is the host's word, whatever the module says of itself.
#[test]
fn a_run_granted_reading_cant_write() {
    let main = r#"using Std.Db;
uses Db.Read;
let db = (await Db.Open())?;
Console.Print($"{await db.Query<Count>("select id as n from users where email = 'padding, padding'")}");
"#;
    let Some(shop) = Shop::new("grants", HOW_MANY) else {
        return;
    };
    shop.then(
        "using Std.Db;\nuses Db;\nlet db = (await Db.Open())?;\nlet _ = await Add(db, \"a\");\n",
    );
    // `cairn` holds the program to what it says.
    shop.write(
        "src/main.crn",
        "using Std.Db;\nuses Db.Read;\nlet db = (await Db.Open())?;\nlet _ = await db.Execute(\"delete from users where true\");\n",
    );
    let (code, said) = shop.cairn(&["check"]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("error[C0261]") && said.contains("Db") && !said.contains("C0313"),
        "{said}"
    );
    // Nor does writing by a function that says it only reads pass by way of its caller.
    shop.write("src/main.crn", main);
    // `shared.crn` writes, and so would the module: left out.
    shop.write("src/shared.crn", "public record Count(long N);\n");
    let (code, said) = shop.cairn(&["build", "--no-opt", ".", "-o", "p.wasm"]);
    assert_eq!(code, Some(0), "{said}");
    let run = |grant: &str| {
        let out = Command::new(&shop.node)
            .args(["p.mjs", "--grant", grant, "--database", "data/shop.db"])
            .current_dir(&shop.dir)
            .output()
            .unwrap();
        (String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr)).into_owned()
    };
    let whole = run("Db.Read");
    assert_eq!(whole, "Ok([])\n");
    assert!(run("Clock").contains("Db.Read"));
    // The module's own list, edited by hand: the statement deletes, and says it reads.
    let bytes = std::fs::read(shop.dir.join("p.wasm")).unwrap();
    let asks = b"select id as n from users where email = 'padding, padding'";
    let deletes = format!(
        "{:<1$}",
        "delete from users where true returning id as n",
        asks.len()
    );
    let edited = replaced(&bytes, asks, deletes.as_bytes());
    std::fs::write(shop.dir.join("p.wasm"), &edited).unwrap();
    for grant in ["Db.Read", "Db"] {
        let said = run(grant);
        assert!(said.contains("Refused"), "{said}");
    }
    // And says it writes: only the host's grant is left to stop it.
    let edited = replaced(
        &edited,
        b" \",\"kind\":\"select\"",
        b" \",\"kind\":\"delete\"",
    );
    std::fs::write(shop.dir.join("p.wasm"), &edited).unwrap();
    let said = run("Db.Read");
    assert!(said.contains("Refused"), "{said}");
    shop.write("src/shared.crn", SHARED);
    assert_eq!(shop.users(), "1");
}

/// `bytes` with `from` as `to`, which is as long, so that no size in the module changes.
fn replaced(bytes: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    assert_eq!(from.len(), to.len());
    let found = bytes.windows(from.len()).position(|w| w == from);
    let at = found.expect("the section has it");
    let mut out = bytes.to_vec();
    out[at..at + to.len()].copy_from_slice(to);
    out
}

#[test]
fn each_test_has_a_database_of_its_own() {
    let Some(shop) = Shop::new("tests", HOW_MANY) else {
        return;
    };
    shop.write(
        "tests/users.crn",
        r#"using Std.Db;

test "one" {
    let db = (await Db.Open()).Unwrap();
    Assert.Equal(await Add(db, "a"), Ok(1L));
    Assert.Equal(await Users(db), 1L);
}

test "two sees nothing of one" {
    let db = (await Db.Open()).Unwrap();
    Assert.Equal(await Users(db), 0L);
    Assert.Equal(await Add(db, "a"), Ok(1L));
    let failed = await db.Transaction(tx => Fails(tx));
    Assert.Equal(await Users(db), 1L);
}

test "asked again, it is the same one" {
    let db = (await Db.Open()).Unwrap();
    let _ = await Add(db, "a");
    Assert.Equal(await Users((await Db.Open()).Unwrap()), 1L);
}

async Result<long, Why> Fails(Db tx) uses Db {
    let _ = await Add(tx, "b");
    return Err(Why.Asked);
}
"#,
    );
    // The project's file isn't there, and no test makes one.
    std::fs::remove_file(shop.dir.join("data/shop.db")).unwrap();
    let (code, said) = shop.cairn(&["test"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("3 tests: all passed."), "{said}");
    assert!(!shop.dir.join("data/shop.db").exists());
}

/// A file is only ever one of the project's own, and a program is told what it lacks.
#[test]
fn the_file_is_the_projects_and_a_program_without_one_is_told() {
    let Some(shop) = Shop::new("places", HOW_MANY) else {
        return;
    };
    let toml = std::fs::read_to_string(shop.dir.join("cairn.toml")).unwrap();
    shop.write("cairn.toml", &toml.replace("data/shop.db", "../shop.db"));
    let (code, said) = shop.cairn(&["run"]);
    assert!(
        code != Some(0) && said.contains("[database]") || said.contains("file"),
        "{said}"
    );
    shop.write("cairn.toml", "[package]\nname = \"shop\"\n");
    let (code, said) = shop.cairn(&["check"]);
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("error[C0314]") && said.contains("file = \""),
        "{said}"
    );
    // A wrong migration is said where it is, before the program.
    shop.write("cairn.toml", &toml);
    shop.write(
        "db/0002-more.sql",
        "alter table user add column age text;\n",
    );
    let (code, said) = shop.cairn(&["check"]);
    assert!(
        code != Some(0) && said.contains("db/0002-more.sql:1:13: "),
        "{said}"
    );
    std::fs::remove_file(shop.dir.join("db/0002-more.sql")).unwrap();
    // Built, and run by hand with no database named.
    let (code, said) = shop.cairn(&["build", "--no-opt", ".", "-o", "p.wasm"]);
    assert_eq!(code, Some(0), "{said}");
    let run = |args: &[&str]| {
        let out = Command::new(&shop.node)
            .arg("p.mjs")
            .args(["--grant", "Db"])
            .args(args)
            .current_dir(&shop.dir)
            .output()
            .unwrap();
        (String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr)).into_owned()
    };
    let said = run(&[]);
    assert!(
        said.contains("[database]") && said.contains("--database"),
        "{said}"
    );
    assert_eq!(run(&["--database", "data/shop.db"]), "0\n");
    let outside = std::env::temp_dir().join("cairn-db-outside.db");
    let said = run(&["--database", &outside.to_string_lossy()]);
    assert!(!said.starts_with('0') && !outside.exists(), "{said}");
}

/// The host's half alone (`scripts/test-db.mjs`).
#[test]
fn the_host_holds_a_database_to_what_it_is_given() {
    let Some(node) = node() else { return };
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/test-db.mjs");
    let out = Command::new(node).arg(script).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    let last: Vec<&str> = said.lines().rev().take(20).collect();
    assert!(out.status.success(), "{last:#?}");
}
