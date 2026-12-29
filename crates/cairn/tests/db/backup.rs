//! `cairn db backup` (decision 0137): a copy that is whole, made when the project is in no
//! state to be built. What a copy is made of while others save is `scripts/test-db-backup.mjs`.

use super::Shop;

const ADDS: &str = r#"using Std.Db;
uses Db;

let db = (await Db.Open())?;
Console.Print($"{await Add(db, "ann")}");
Console.Print($"{await Users(db)}");
"#;

#[test]
fn a_backup_is_the_database_and_takes_nothing_s_place() {
    let Some(shop) = Shop::new("backup", ADDS) else {
        return;
    };
    assert_eq!(shop.run(), "Ok(1)\n1\n");
    // The program and a migration are half written, which is when a copy is wanted.
    shop.write("src/shared.crn", "public record Count(");
    shop.write("db/0002-half.sql", "alter table users add");
    let said = |args: &[&str], code: i32, parts: &[&str]| {
        let (got, said) = shop.cairn(&[&["db", "backup"], args].concat());
        assert_eq!(got, Some(code), "{said}");
        for part in parts {
            assert!(said.contains(part), "{said}\nhas no {part}");
        }
        said
    };
    said(
        &[],
        0,
        &[
            "Copied `data/shop.db` to `data/shop.db.backup-",
            "the copy holds together.",
        ],
    );
    let beside = shop.beside();
    let copy = beside.iter().find(|n| n.contains(".backup-")).unwrap();
    assert!(
        !beside.iter().any(|n| n.ends_with(".partial")),
        "{beside:?}"
    );

    // To a folder, under the same kind of name; and to a file, which is never written over.
    std::fs::create_dir(shop.dir.join("kept")).unwrap();
    said(&["--to", "kept"], 0, &["to `kept/shop.db.backup-"]);
    said(&["--to", "kept/monday.db"], 0, &["to `kept/monday.db`"]);
    let before = shop.everything();
    let there = "there is something under that name already, and it was left as it is";
    said(
        &["--to", "kept/monday.db"],
        1,
        &[there, "No copy was made."],
    );
    said(&["--to", "data/shop.db"], 1, &[there]);
    said(
        &["--to", "no/such/place"],
        1,
        &["the folder for the copy isn't there"],
    );
    said(
        &["--to", "data/shop.db-wal"],
        1,
        &["SQLite keeps a file of its own under that name"],
    );
    assert!(
        before == shop.everything(),
        "a refused copy changed something"
    );
    let json = said(&["--format", "json", "--to", "kept/json.db"], 0, &[]);
    assert!(
        json.starts_with(r#"{"database":"data/shop.db","backup":"kept/json.db","bytes":"#),
        "{json}"
    );

    // Put back in the database's place, it is the database.
    std::fs::remove_file(shop.dir.join("db/0002-half.sql")).unwrap();
    shop.write("src/shared.crn", super::SHARED);
    shop.by_hand("delete from users");
    for part in ["-wal", "-shm"] {
        std::fs::remove_file(shop.dir.join(format!("data/shop.db{part}"))).ok();
    }
    std::fs::copy(
        shop.dir.join("data").join(copy),
        shop.dir.join("data/shop.db"),
    )
    .unwrap();
    shop.write(
        "src/main.crn",
        "using Std.Db;\nuses Db;\n\nlet db = (await Db.Open())?;\nConsole.Print($\"{await Users(db)}\");\n",
    );
    assert_eq!(shop.run(), "1\n");

    // A folder on a disk that isn't there today.
    said(
        &["--to", "gone/"],
        1,
        &["the folder for the copy isn't there", "No copy was made."],
    );
    assert!(!shop.dir.join("gone").exists());

    std::fs::remove_dir_all(shop.dir.join("data")).unwrap();
    said(&[], 1, &["there is no database yet", "No copy was made."]);
    assert!(!shop.dir.join("data").exists(), "it made the folder");
}

/// Half a copy holds people's data, and nobody would look for it.
#[test]
#[cfg(unix)]
fn a_backup_that_is_stopped_leaves_nothing() {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let Some(shop) = Shop::new("stopped", ADDS) else {
        return;
    };
    shop.run();
    // Some 60 MB, so that there is time to stop it in.
    shop.by_hand("create table big (x text); insert into big with n (i) as (select 1 union all select i + 1 from n where i < 60000) select hex(randomblob(500)) from n");
    let partial = || shop.beside().iter().any(|n| n.ends_with(".partial"));
    let until = |what: &str, is: &dyn Fn() -> bool| {
        let end = Instant::now() + Duration::from_secs(20);
        while !is() {
            assert!(Instant::now() < end, "{what}: {:?}", shop.beside());
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    // All of it is copied, and it is being read: the last moment there is.
    let size =
        |name: &str| std::fs::metadata(shop.dir.join("data").join(name)).map_or(0, |m| m.len());
    let whole = size("app.db");
    let copied = || {
        let part = shop.beside().into_iter().find(|n| n.ends_with(".partial"));
        part.is_none_or(|n| size(&n) >= whole)
    };
    // Told to stop, as a terminal tells both; and with only the command gone, which is what
    // somebody who ends it by its number does, whose caller is told that it failed.
    for (both, late) in [(true, false), (false, false), (true, true), (false, true)] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cairn"));
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command
            .args(["db", "backup", "--to", "data/copy.db"])
            .current_dir(&shop.dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        until("it never began", &partial);
        if late {
            until("it was never copied", &copied);
        }
        let whom = format!("{}{}", if both { "-" } else { "" }, child.id());
        let how = if both { "-TERM" } else { "-KILL" };
        let told = Command::new("kill")
            .args([how, "--", &whom])
            .status()
            .unwrap();
        // One that is over already can't be told anything.
        assert!(told.success() || late);
        let copy = shop.dir.join("data/copy.db");
        if child.wait().unwrap().success() {
            // It was over before it was told, and then it has to have made one.
            assert!(late && copy.exists(), "both: {both}, late: {late}");
            std::fs::remove_file(copy).unwrap();
            continue;
        }
        until("the half copy is there still", &|| !partial());
        std::thread::sleep(Duration::from_millis(300));
        assert!(!copy.exists(), "both: {both}, late: {late}");
    }
}
