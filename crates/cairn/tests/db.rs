//! `Std.Db` (decision 0113), from the text of a program to the rows of a file: projects with
//! migrations, run and tested by `cairn`. The host's half alone is `scripts/test-db.mjs`, and
//! what SQL is accepted is `scripts/test-sql.mjs`. Needs Node.js 24 or later; without it these
//! tests say so and pass.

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
        "Err(Refused(Why: \"a statement was given a value that isn't a finite number\"))",
        "Err(Refused(Why: \"a statement was given a value that isn't a finite number\"))",
        "Err(Refused(Why: ",
        "Err(Refused(Why: ",
        "Err(TooLarge(Limit: 100000))",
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

const OPENS: &str =
    "using Std.Db;\nuses Db.Read;\nConsole.Print($\"{(await Db.Open()).Map(_ => 0)}\");\n";

/// `cairn run` says what the database lacks and what to type. It never migrates.
#[test]
fn a_run_never_starts_on_a_database_that_is_behind() {
    let Some(shop) = Shop::new("behind", OPENS) else {
        return;
    };
    assert_eq!(shop.run(), "Ok(0)\n");
    let refused = |parts: &[&str]| {
        let before = shop.everything();
        let (code, said) = shop.cairn(&["run"]);
        assert_eq!(code, Some(2), "{said}");
        assert!(!said.contains("Ok(") && !said.contains("Err("), "{said}");
        for part in parts {
            assert!(said.contains(part), "{said}\nhas no {part}");
        }
        assert!(before == shop.everything(), "the run changed something");
    };
    shop.write(
        "db/0002-ages.sql",
        "alter table users add column age integer;\n",
    );
    refused(&[
        "without migration `0002-ages`",
        "`cairn db migrate --apply` applies it",
    ]);
    shop.write(
        "db/0003-more.sql",
        "alter table users add column more integer;\n",
    );
    refused(&["without 2 migrations, from `0002-ages` on"]);
    shop.migrate();
    assert_eq!(shop.run(), "Ok(0)\n");
    shop.write(
        "db/0002-ages.sql",
        "alter table users add column age text;\n",
    );
    refused(&[
        "migration 2 was changed after it was applied",
        "help: `cairn db migrate` says what to do",
    ]);
    shop.write(
        "db/0002-ages.sql",
        "alter table users add column age integer;\n",
    );
    std::fs::remove_file(shop.dir.join("data/shop.db")).unwrap();
    refused(&["there is no database yet", "`cairn db migrate --apply`"]);
    std::fs::remove_dir_all(shop.dir.join("data")).unwrap();
    refused(&["there is no database yet", "`cairn db migrate --apply`"]);
    // A program of the project that uses no database runs without one.
    shop.write("src/shared.crn", "");
    assert_eq!(shop.then("Console.Print(1);\n"), "1\n");
}

/// Without `--apply` it only says, and with it, all or nothing.
#[test]
fn migrating_says_what_it_would_do_and_does_it_only_when_asked() {
    let Some(shop) = Shop::new("migrates", HOW_MANY) else {
        return;
    };
    std::fs::remove_dir_all(shop.dir.join("data")).unwrap();
    let says = |args: &[&str], want: &str| {
        let before = shop.everything();
        let (code, said) = shop.cairn(&[&["db", "migrate"], args].concat());
        assert_eq!((code, said.as_str()), (Some(0), want));
        assert!(before == shop.everything(), "it changed something");
    };
    says(
        &[],
        "  pending  0001-tables

There is no database yet, and nothing was changed.
help: `cairn db migrate --apply` makes it, in `data/shop.db`
",
    );
    says(
        &["--format", "json"],
        "{\"database\":\"data/shop.db\",\"made\":false,\"applied\":[],\"pending\":[{\"number\":1,\"name\":\"0001-tables\",\"destroys\":[],\"deletes\":[],\"updates\":[]}]}\n",
    );
    let (code, said) = shop.cairn(&["db", "migrate", "--apply"]);
    let made = "  applied  0001-tables\n\nMade `data/shop.db`, with every migration.\n";
    assert_eq!((code, said.as_str()), (Some(0), made));
    assert_eq!(shop.beside(), ["shop.db"]);
    let all = "  applied  0001-tables\n\n`data/shop.db` has every migration.\n";
    says(&[], all);
    says(&["--apply"], "`data/shop.db` has every migration.\n");
    // By its folder, or from one inside it, it is the same project.
    says(&["."], all);
    let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(["db", "migrate"])
        .current_dir(shop.dir.join("src"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("`../data/shop.db` has every migration."),
        "{said}"
    );

    shop.by_hand("insert into users (email, name, nick) values ('a', 'a', 'kept')");
    let nick = "-- destroys: users.nick\nalter table users drop column nick;\ndelete from orders where true;\n";
    shop.write("db/0002-no-nicks.sql", nick);
    says(
        &[],
        "  applied  0001-tables
  pending  0002-no-nicks
           destroys `users.nick`
           deletes rows of `orders`

Nothing was changed.
help: `cairn db migrate --apply` copies `data/shop.db`, then applies what is pending: all of it, or nothing
",
    );
    let (code, said) = shop.cairn(&["db", "migrate", "--apply"]);
    assert_eq!(code, Some(0), "{said}");
    let there = shop.beside();
    assert_eq!(there.len(), 2, "{there:?}");
    let copy = &there[1];
    assert!(copy.starts_with("shop.db.backup-"), "{copy}");
    assert!(
        said.contains(&format!("As it was before, it is in `data/{copy}`.")),
        "{said}"
    );
    // The copy is the database it was: put back, it has what the migration destroyed.
    std::fs::rename(
        shop.dir.join("data").join(copy),
        shop.dir.join("data/shop.db"),
    )
    .unwrap();
    std::fs::remove_file(shop.dir.join("db/0002-no-nicks.sql")).unwrap();
    assert_eq!(
        shop.then("using Std.Db;\nuses Db.Read;\nrecord Nick(string? Nick);\nlet db = (await Db.Open())?;\nConsole.Print($\"{await db.Query<Nick>(\"select nick from users\")}\");\n"),
        "Ok([Nick(Nick: Some(\"kept\"))])\n"
    );
}

/// Each thing that is wrong is told, with what to do, and nothing is changed by finding it.
#[test]
fn what_stops_a_migration_is_told_and_changes_nothing() {
    let Some(shop) = Shop::new("stops", HOW_MANY) else {
        return;
    };
    shop.by_hand("insert into users (email, name) values ('a', 'same'), ('b', 'same')");
    let told = |args: &[&str], code: i32, parts: &[&str]| {
        let before = shop.everything();
        let (got, said) = shop.cairn(&[&["db"], args].concat());
        assert_eq!(got, Some(code), "{said}");
        for part in parts {
            assert!(said.contains(part), "{said}\nhas no {part}");
        }
        assert!(before == shop.everything(), "it changed something:\n{said}");
    };
    let both = |code: i32, parts: &[&str]| {
        told(&["migrate"], code, parts);
        told(&["migrate", "--apply"], code, parts);
    };
    told(&[], 2, &["Usage: cairn db migrate"]);
    told(&["migrate", "--now"], 2, &["unknown option `--now`"]);
    told(&["migrate", "nowhere"], 1, &["can't read nowhere"]);

    // The second fails, half way: what the first did is undone, and the copy goes with it.
    shop.write("db/0002-ages.sql", "alter table users add column age integer;\nupdate users set name = 'other' where id = 1;\n");
    shop.write(
        "db/0003-names.sql",
        "update users set name = 'same' where true;\ncreate unique index names on users (name);\n",
    );
    told(
        &["migrate"],
        0,
        &["pending  0002-ages", "changes rows of `users`"],
    );
    told(
        &["migrate", "--apply"],
        1,
        &[
            "error: migration 3 can't be applied: two rows have the same `users.name`",
            "Nothing was applied: the database is as it was.",
        ],
    );
    std::fs::remove_file(shop.dir.join("db/0003-names.sql")).unwrap();

    // What the compiler finds, before the database is looked at.
    shop.write("db/0003-gone.sql", "drop table orders;\n");
    both(
        1,
        &[
            "error: db/0003-gone.sql:1:1: this destroys what is in `orders`",
            "`-- destroys: orders`",
        ],
    );
    shop.write("db/0003-gone.sql", "alter table user drop column x;\n");
    both(1, &["db/0003-gone.sql:1:13: "]);
    std::fs::remove_file(shop.dir.join("db/0003-gone.sql")).unwrap();
    shop.write("db/0002-again.sql", "create index i on users (name);\n");
    both(1, &["the same number"]);
    std::fs::remove_file(shop.dir.join("db/0002-again.sql")).unwrap();
    shop.write("db/later.sql", "select 1;\n");
    both(
        1,
        &["db/later.sql: a migration's file is named by its number"],
    );
    std::fs::remove_file(shop.dir.join("db/later.sql")).unwrap();

    // What the files and the database disagree on.
    std::fs::rename(
        shop.dir.join("db/0002-ages.sql"),
        shop.dir.join("db/0003-ages.sql"),
    )
    .unwrap();
    shop.migrate();
    std::fs::rename(shop.dir.join("db/0003-ages.sql"), shop.dir.join("ages")).unwrap();
    both(
        1,
        &[
            "has migration 3, which isn't among the project's",
            "help: put its file back in `db`",
        ],
    );
    std::fs::rename(shop.dir.join("ages"), shop.dir.join("db/0003-ages.sql")).unwrap();
    shop.write(
        "db/0002-late.sql",
        "alter table users add column late integer;\n",
    );
    both(
        1,
        &["migration 2 wasn't applied, and 3, which comes after it, was: give it the next number"],
    );
    std::fs::remove_file(shop.dir.join("db/0002-late.sql")).unwrap();
    shop.write("db/0001-tables.sql", &TABLES.replace("nick", "nack"));
    both(
        1,
        &["migration 1 was changed after it was applied", "help: "],
    );
    shop.write("db/0001-tables.sql", TABLES);
    shop.by_hand("alter table users add column hand integer");
    both(1, &["they were changed by hand", "help: undo that change"]);
    shop.by_hand("alter table users drop column hand");
    told(&["migrate"], 0, &["has every migration"]);

    // The file and the project.
    let toml = std::fs::read_to_string(shop.dir.join("cairn.toml")).unwrap();
    shop.write("cairn.toml", &toml.replace("data/shop.db", "../shop.db"));
    both(1, &["cairn.toml: ", "`file` in `[database]`"]);
    shop.write("cairn.toml", "[package]\nname = \"shop\"\n");
    both(
        1,
        &[
            "cairn.toml: this project has no database",
            "help: ",
            "file = \"data/shop.db\"",
        ],
    );
    shop.write("cairn.toml", &toml.replace("data/shop.db", "cairn.toml"));
    both(
        1,
        &["isn't a SQLite database", "help: the file is `cairn.toml`"],
    );
    shop.write("cairn.toml", &toml);
    std::fs::rename(shop.dir.join("cairn.toml"), shop.dir.join("toml")).unwrap();
    both(1, &["there is no `cairn.toml` in or above .", "help: "]);
    std::fs::rename(shop.dir.join("toml"), shop.dir.join("cairn.toml")).unwrap();
    std::fs::rename(shop.dir.join("db"), shop.dir.join("later")).unwrap();
    both(1, &["has migration 1, which isn't among the project's"]);
    std::fs::rename(shop.dir.join("data"), shop.dir.join("old")).unwrap();
    both(0, &["There are no migrations in `db` yet."]);
    std::fs::rename(shop.dir.join("later"), shop.dir.join("db")).unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        // No file is read or made outside the project, whatever links say.
        let outside = std::env::temp_dir().join(format!("cairn-db-out-{}", std::process::id()));
        std::fs::remove_dir_all(&outside).ok();
        std::fs::create_dir_all(&outside).unwrap();
        symlink(&outside, shop.dir.join("data")).unwrap();
        both(
            1,
            &[
                "is outside the project's folder",
                "help: the file is `data/shop.db`",
            ],
        );
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
        std::fs::remove_file(shop.dir.join("data")).unwrap();
        std::fs::rename(shop.dir.join("old"), shop.dir.join("data")).unwrap();
        std::fs::write(outside.join("0004-far.sql"), "secret").unwrap();
        symlink(
            outside.join("0004-far.sql"),
            shop.dir.join("db/0004-far.sql"),
        )
        .unwrap();
        both(1, &["db/0004-far.sql is a link"]);
        let (_, said) = shop.cairn(&["db", "migrate"]);
        assert!(!said.contains("secret"), "{said}");
        std::fs::remove_file(shop.dir.join("db/0004-far.sql")).unwrap();
        std::fs::remove_dir_all(&outside).unwrap();
    }
}

/// Another program that holds the database, and a machine with no Node, or an old one.
#[test]
fn a_locked_database_and_a_missing_node_are_told() {
    let Some(shop) = Shop::new("locked", HOW_MANY) else {
        return;
    };
    shop.write(
        "db/0002-ages.sql",
        "alter table users add column age integer;\n",
    );
    let held = "const { DatabaseSync } = await import('node:sqlite'); const db = new DatabaseSync('data/shop.db'); db.exec('begin immediate'); console.log('held'); await new Promise((r) => process.stdin.once('data', r)); process.exit();";
    let mut other = Command::new(&shop.node)
        .args(["--input-type=module", "-e", held])
        .current_dir(&shop.dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = [0; 4];
    std::io::Read::read_exact(other.stdout.as_mut().unwrap(), &mut first).unwrap();
    // One that only holds the lock to write stops nobody from looking.
    let (code, said) = shop.cairn(&["db", "migrate"]);
    assert!(
        code == Some(0) && said.contains("pending  0002-ages"),
        "{said}"
    );
    let (code, said) = shop.cairn(&["db", "migrate", "--apply"]);
    std::io::Write::write_all(other.stdin.as_mut().unwrap(), b"go").unwrap();
    other.wait().unwrap();
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains("error: another program held the database for 5 seconds, and this gave up\nhelp: stop that program")
            && said.contains("Nothing was applied"),
        "{said}"
    );
    assert_eq!(shop.beside(), ["shop.db"]);

    let with = |node: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
            .args(["db", "migrate", "--apply"])
            .current_dir(&shop.dir)
            .env("CAIRN_NODE", node)
            .output()
            .unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let (code, said) = with("no-such-node");
    assert_eq!(code, Some(1), "{said}");
    assert!(
        said.contains(
            "couldn't find `no-such-node`. `cairn db migrate` needs Node.js 24.15 or later"
        ),
        "{said}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // A Node that says it is older: the same words from the command and from the script.
        let old = shop.dir.join("old-node");
        for (version, says) in [("v18.1.0", "v18.1.0"), ("v24.14.9", "v24.14.9")] {
            let real = &shop.node;
            std::fs::write(&old, format!("#!/bin/sh\nif [ \"$1\" = --version ]; then echo {version}; else {{ echo 'Object.defineProperty(process.versions, \"node\", {{ value: \"{}\" }});'; cat; }} | {real} \"$@\"; fi\n", &version[1..])).unwrap();
            std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o755)).unwrap();
            let (code, said) = with(&old.to_string_lossy());
            assert_eq!(code, Some(1), "{said}");
            assert!(
                said.contains(&format!(
                    "error: found Node.js {says}. `cairn db migrate` needs Node.js 24.15 or later"
                )),
                "{said}"
            );
        }
        std::fs::remove_file(old).unwrap();
        let (code, said) = shop.cairn(&["db", "migrate"]);
        assert!(
            code == Some(0) && said.contains("pending  0002-ages"),
            "{said}"
        );
    }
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
        said.contains("error[C0261]") && said.contains("Db.Write") && !said.contains("C0313"),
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
    let edited = replaced(&edited, b" \",\"kind\":\"read\"", b"\",\"kind\":\"write\"");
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
