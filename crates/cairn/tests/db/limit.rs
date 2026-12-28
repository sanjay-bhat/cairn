//! How long a statement may run (decision 0123), from `cairn.toml` and from the command line, in
//! a program and in a server. What stops one is `scripts/test-db-process.mjs`'s to try.

use super::Shop;
use std::path::Path;
use std::process::Command;

/// `Slow` goes on for hours: 2,000 rows joined to themselves twice.
const SLOW: &str = r#"using Std.Db;
using Std.Http;
using Std.Time;

USES

let db = (await Db.Open())?;

async Result<Count?, DbError> Slow(Db on) uses Db.Read
    => await on.First<Count>("select count(*) as n from users a, users b, users c where a.id + b.id + c.id < 0");
"#;

const FILL: &str = "with recursive c (x) as (select 1 union all select x + 1 from c where x < 2000) insert into users (email, name) select x, x from c";

fn shop(name: &str, uses: &str, seconds: u32, main: &str) -> Option<Shop> {
    let shop = Shop::new(name, &format!("{}{main}", SLOW.replace("USES", uses)))?;
    let manifest = std::fs::read_to_string(shop.dir.join("cairn.toml")).unwrap();
    let manifest = manifest
        .replace("shop.db\"\n", &format!("shop.db\"\nseconds = {seconds}\n"))
        .replace("\"Clock\"", "\"Clock\", \"Serve\"");
    shop.write("cairn.toml", &manifest);
    shop.by_hand(FILL);
    Some(shop)
}

#[test]
fn a_statement_runs_for_as_long_as_the_project_lets_it() {
    let main = r#"
async void Tick() uses Clock {
    foreach (i in 1..=3) {
        await Time.Sleep(Duration.Milliseconds(250));
        Console.Print($"tick {i}");
    }
}
let ticking = Tick();
Console.Print($"{await Slow(db)}");
await ticking;
// Its own limit, shorter than the project's.
Console.Print($"{await Slow(db).WithTimeout(Duration.Milliseconds(200))}");
// All that a transaction did goes with the statement that was stopped.
let made = await db.Transaction<long, DbError>(inside => {
    let _ = (await Add(inside, "lost"))?;
    let _ = (await Slow(inside))?;
    return Ok(1L);
});
Console.Print($"{made}");
Console.Print($"{await Users(db)}");
"#;
    let Some(shop) = shop("limit", "uses Db, Clock;", 1, main) else {
        return;
    };
    let took = "tick 1\ntick 2\ntick 3\nErr(TimedOut(After: 1s))\nErr(TimedOut(After: 200ms))\nOk(Err(TimedOut(After: 1s)))\n2000\n";
    assert_eq!(shop.run(), took);
    // It has ended, so all it saved is in the one file, for whoever copies that next.
    assert_eq!(shop.beside(), ["shop.db"]);

    // Built, it is told on its command line, as it is where its database is.
    let (code, said) = shop.cairn(&["build"]);
    assert_eq!(code, Some(0), "{said}");
    let built = |seconds: &str| {
        let out = Command::new(&shop.node)
            .args(["shop.mjs", "--grant", "Db,Clock,Serve"])
            .args(["--database", "data/shop.db", "--database-seconds", seconds])
            .current_dir(&shop.dir)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
        (out.status.code(), said.into_owned())
    };
    let (code, said) = built("2");
    assert!(
        code == Some(0) && said.contains("Err(TimedOut(After: 2s))"),
        "{said}"
    );
    for wrong in ["0", "1.5", "soon", "3601"] {
        let (code, said) = built(wrong);
        assert!(
            code == Some(2) && said.contains("a whole number of seconds, from 1 to 3600"),
            "{wrong}: {said}"
        );
    }
}

/// What a program does with a real process and never sees in `cairn test`, which has none (the
/// review of decision 0123).
#[test]
fn a_program_goes_on_after_what_gave_up() {
    let main = r#"
// The processes that looked at the database before this ran are let go after a second.
await Time.Sleep(Duration.Milliseconds(1300L));
let db = (await Db.Open())?;

async Result<long, string> GivesUp(Db on, string name) uses Db {
    let _ = await Add(on, name);
    let _ = await on.Transaction(inside => Deeper(inside, name));
    return Err("no");
}
async Result<long, string> Deeper(Db on, string name) uses Db {
    let _ = await Add(on, $"{name} deeper");
    return Err("no");
}
async Result<string, string> GoesOn(Db on, int i) uses Db {
    let _ = await Add(on, $"kept {i}");
    let _ = await on.Transaction(inside => GivesUp(inside, $"gone {i}"));
    return Ok("saved");
}
// Another row has that already, which only the last of the three is told.
async Result<long, DbError> Again(Db on) uses Db {
    let _ = await on.Transaction(inside => GivesUp(inside, "gone"));
    return await Add(on, "kept 1");
}
var right = 0;
foreach (i in 1..=20) {
    if (await db.Transaction(on => GoesOn(on, i)) is Ok(Ok("saved")) && await Users(db) == long(i)) { right += 1; }
}
Console.Print($"{right} {await db.Transaction(on => Again(on))} {await Users(db)}");
"#;
    let main = format!("using Std.Db;\nusing Std.Time;\n\nuses Db, Clock;\n{main}");
    let Some(shop) = Shop::new("gave-up", &main) else {
        return;
    };
    assert_eq!(
        shop.run(),
        "20 Ok(Err(Duplicate(Key: \"users.email\"))) 20\n"
    );
    assert_eq!(shop.beside(), ["shop.db"]);
}

#[test]
fn one_visitors_slow_question_is_not_everyones() {
    if !cfg!(unix) {
        eprintln!("skipped: the script stops the server with a signal");
        return;
    }
    let main = r#"
async Result<long, DbError> Breaks(Db on) uses Db {
    let _ = (await Add(on, "undone"))?;
    panic("a mistake in the middle of a transaction");
}
async Response Handle(Request request) uses Db, Clock => match request.Path {
    "/breaks" => Response.Text($"{await db.Transaction(on => Breaks(on))}"),
    "/slow" => match await Slow(db) {
        Err(DbError.TimedOut(_)) => Response.Text("too slow").WithStatus(503),
        other => Response.Text($"{other}").WithStatus(500),
    },
    "/add" => Response.Text($"{await Add(db, request.Query("email") ?? "")}"),
    _ => Response.Text($"{await Users(db)}"),
};
await Http.Serve(Handle);
"#;
    let Some(shop) = shop("visitors", "uses Db, Clock, Serve;", 5, main) else {
        return;
    };
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = Command::new(&shop.node)
        .arg(top.join("tests/host/slow-requests.mjs"))
        .args(["--", env!("CARGO_BIN_EXE_cairn")])
        .current_dir(&shop.dir)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success() && said.trim() == "ok", "{said}");
    assert_eq!(shop.beside(), ["shop.db"]);
}
