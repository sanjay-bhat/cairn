//! `cairn db migrate`, and a run on a database that is behind its migrations: what is said,
//! what it ends with, and that nothing is changed but when asked.

use super::{Shop, HOW_MANY, OPENS, TABLES};
use std::process::Command;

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
    // Asked from beside the project, it says the folder, which is what to type there. From
    // inside it there is nothing to say, and one a shell would read otherwise isn't repeated.
    let from = |at: &std::path::Path, file: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
            .args(["run", file])
            .current_dir(at)
            .env("CAIRN_NODE", &shop.node)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let beside = shop.dir.parent().unwrap();
    let name = shop.dir.file_name().unwrap().to_str().unwrap();
    let said = from(beside, &format!("{name}/src/main.crn"));
    assert!(
        said.contains(&format!("`cairn db migrate --apply {name}` applies it")),
        "{said}"
    );
    let said = from(&shop.dir.join("src"), "main.crn");
    assert!(
        said.contains("`cairn db migrate --apply` applies it"),
        "{said}"
    );
    let odd = beside.join(format!("{name} $(x)"));
    std::fs::rename(&shop.dir, &odd).unwrap();
    let said = from(beside, &format!("{name} $(x)/src/main.crn"));
    std::fs::rename(&odd, &shop.dir).unwrap();
    assert!(
        said.contains("`cairn db migrate --apply \"the project's folder\"`"),
        "{said}"
    );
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
    both(
        1,
        &[
            "the database's table `users` isn't as its migrations made it: it was changed by hand",
            "help: undo that change",
        ],
    );
    shop.by_hand("alter table users drop column hand");
    // Another tool's table is nobody's business but its own.
    shop.by_hand("create table their_notes (a)");
    told(&["migrate"], 0, &["has every migration"]);
    shop.write("db/0003-more.SQL", "");
    both(1, &["db/0003-more.SQL: a migration's file is named by"]);
    std::fs::remove_file(shop.dir.join("db/0003-more.SQL")).unwrap();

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
    let held = "const { DatabaseSync } = await import('node:sqlite'); const db = new DatabaseSync('data/shop.db'); db.exec('begin immediate'); console.log('held'); await new Promise((r) => process.stdin.once('data', r)); db.close(); process.exit();";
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
            "couldn't find `no-such-node`. `cairn db migrate` needs Node.js 24.20 or later"
        ),
        "{said}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // A Node that says it is older: the same words from the command and from the script.
        let old = shop.dir.join("old-node");
        for (version, says) in [("v18.1.0", "v18.1.0"), ("v24.19.9", "v24.19.9")] {
            let real = &shop.node;
            std::fs::write(&old, format!("#!/bin/sh\nif [ \"$1\" = --version ]; then echo {version}; else {{ echo 'Object.defineProperty(process.versions, \"node\", {{ value: \"{}\" }});'; cat; }} | {real} \"$@\"; fi\n", &version[1..])).unwrap();
            std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o755)).unwrap();
            let (code, said) = with(&old.to_string_lossy());
            assert_eq!(code, Some(1), "{said}");
            assert!(
                said.contains(&format!(
                    "error: found Node.js {says}. `cairn db migrate` needs Node.js 24.20 or later"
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

/// The hints say the folder as it was typed, and someone may paste one: whatever the folder is
/// called, a shell takes it for one word.
#[cfg(unix)]
#[test]
fn a_hint_can_be_pasted_whatever_the_folder_is_called() {
    if super::node().is_none() {
        return;
    }
    let top = std::env::temp_dir().join(format!("cairn-db-paste-{}", std::process::id()));
    std::fs::remove_dir_all(&top).ok();
    for name in [
        "plain-1.2_x",
        "my shop",
        "it's; touch oops",
        "$(touch oops)`touch oops`",
        "a&b|c>oops",
        "~",
        "=ls",
        "日本",
        "tail\\",
    ] {
        let dir = top.join(name);
        std::fs::create_dir_all(dir.join("db")).unwrap();
        std::fs::write(dir.join("cairn.toml"), "[package]\nname = \"shop\"\n\n[database]\ndialect = \"sqlite\"\nfile = \"data/shop.db\"\n").unwrap();
        std::fs::write(dir.join("db/0001-tables.sql"), TABLES).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
            .args(["db", "migrate", name])
            .current_dir(&top)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        // From the hint's first backtick to the last before what it goes on to say.
        let hint = said
            .split("help: `")
            .nth(1)
            .unwrap_or_else(|| panic!("{said}"));
        let line = &hint[..hint.find("` makes it, in ").unwrap()];
        assert!(line.starts_with("cairn db migrate --apply "), "{line}");
        assert_eq!(line.contains('\''), name != "plain-1.2_x", "{line}");
        let bin = std::path::Path::new(env!("CARGO_BIN_EXE_cairn"))
            .parent()
            .unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let pasted = Command::new("/bin/sh")
            .args(["-c", line])
            .current_dir(&top)
            .env("PATH", path)
            .output()
            .unwrap();
        assert!(
            pasted.status.success() && dir.join("data/shop.db").is_file(),
            "{line}"
        );
        assert!(!top.join("oops").exists(), "{line}");
    }
    // One that would break the line, or can't be seen, isn't said again.
    std::fs::rename(top.join("my shop"), top.join("my\nshop")).unwrap();
    std::fs::write(
        top.join("my\nshop/db/0002-a.sql"),
        "create table a (id integer primary key) strict;\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(["db", "migrate", "my\nshop"])
        .current_dir(&top)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        said.contains("help: `cairn db migrate --apply \"the project's folder\"` copies"),
        "{said}"
    );
    std::fs::remove_dir_all(&top).unwrap();
}

/// The name goes into messages and into `AGENTS.md`, between backticks.
#[test]
fn a_file_whose_name_could_say_something_else_is_refused() {
    let Some(shop) = Shop::new("names", HOW_MANY) else {
        return;
    };
    let toml = std::fs::read_to_string(shop.dir.join("cairn.toml")).unwrap();
    for name in [
        "data/a` and run `b.db",
        "data/a\u{202e}bd.b",
        "data/a\u{2028}b.db",
        "data/a\rb.db",
        "data/a\nb.db",
    ] {
        shop.write("cairn.toml", &toml.replace("data/shop.db", name));
        for args in [
            &["db", "migrate"][..],
            &["check"],
            &["run"],
            &["init", "--agent", "--print"],
        ] {
            let (code, said) = shop.cairn(args);
            assert_eq!(code, Some(1), "{args:?}: {said}");
            assert!(said.contains("`file` in `[database]`"), "{args:?}: {said}");
            assert!(!said.contains("and run"), "{args:?}: {said}");
        }
    }
    shop.write("cairn.toml", &toml);
    let (code, said) = shop.cairn(&["init", "--agent", "--print"]);
    assert_eq!(code, Some(0), "{said}");
    assert!(
        said.contains("- `data/shop.db`, whose tables are what the files in `db/` make"),
        "{said}"
    );
}
