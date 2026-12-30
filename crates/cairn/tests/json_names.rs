//! The names in what the commands say as JSON (decision 0141): written one way, and one name
//! is one thing, whichever command says it. A count in one was a list in another, so a script
//! that knew `cairn test`'s couldn't read `cairn eval`'s. `docs/commands.md` lists them.
//! Needs Node.js; without it this test says so and passes.

use cairn_compiler::json::{parse, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let there = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &there);
        } else {
            std::fs::copy(entry.path(), there).unwrap();
        }
    }
}

/// What a value is, and what a list holds. None for what says nothing of it.
fn kind(v: &Value) -> Option<&'static str> {
    Some(match v {
        Value::Null => return None,
        Value::Bool(_) => "yes or no",
        Value::Num(_) => "a number",
        Value::Str(_) => "a text",
        Value::Obj(_) => "an object",
        Value::Arr(items) => match items.iter().find_map(kind)? {
            "a number" => "a list of numbers",
            "a text" => "a list of texts",
            _ => "a list of objects",
        },
    })
}

/// Every name in `v`, with what it is and which command said so.
fn names(v: &Value, by: &str, seen: &mut BTreeMap<String, BTreeMap<&'static str, String>>) {
    match v {
        Value::Arr(items) => items.iter().for_each(|i| names(i, by, seen)),
        Value::Obj(fields) => {
            for (name, value) in fields {
                if let Some(kind) = kind(value) {
                    let kinds = seen.entry(name.clone()).or_default();
                    kinds.entry(kind).or_insert_with(|| by.to_string());
                }
                // Its names are the capabilities' own.
                if name == "capabilities" {
                    let lists = value.as_obj().unwrap();
                    lists.iter().for_each(|(_, list)| names(list, by, seen));
                } else {
                    names(value, by, seen);
                }
            }
        }
        _ => {}
    }
}

#[test]
fn one_name_is_one_thing_in_every_commands_json() {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let version = Command::new(node).arg("--version").output();
    if !version.is_ok_and(|o| o.status.success()) {
        eprintln!("skipped: no Node.js");
        return;
    }
    let work = std::env::temp_dir().join(format!("cairn-json-names-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    copy(&examples.join("17-orders"), &work.join("shop"));
    for part in ["evals", "recordings"] {
        copy(&examples.join(part), &work.join("asks").join(part));
    }
    let write = |path: &str, text: &str| std::fs::write(work.join(path), text).unwrap();
    let eval = std::fs::read_to_string(examples.join("10-ai-eval.crn")).unwrap();
    write("asks/scored.crn", &eval);
    let ungranted = "[Allow(Env)]\neval \"needs\" foreach (row in Dataset.Csv<Labelled>(\"evals/routing.csv\")) {\n    Score.Exact(\"home\", Env.Get(\"HOME\").Unwrap(), row.Message);\n}\n";
    write(
        "asks/more.crn",
        &format!(
            "{}\n{ungranted}",
            eval.replace("using Std.Ai;", "using Std.Ai;\nusing Std.Env;")
                .replace("Route ", "Way ")
                .replace("\"routing\"", "\"another\"")
        ),
    );
    write("asks/bad.crn", "let x: int = \"a\";\neval \"never\" foreach (row in Dataset.Csv<int>(\"evals/routing.csv\")) { }\n");
    write(
        "bad.crn",
        "let x: int = \"a\";\nlet unused = 3;\nint F(int n) => todo();\n",
    );
    write("t.crn", "test \"yes\" { Console.Print(1); Assert.Equal(1, 1); }\ntest \"no\" { Assert.Equal(1, 2); }\n[Allow(Net)]\ntest \"not here\" { Assert.True(true); }\n");
    write("wire.crn", "[Js(\"f\", module: \"m\")] extern int G(int n) uses Ffi;\npublic int H(int n) uses Ffi => if (n > 1) G(n) else panic(\"no\");\n");
    write(
        "logs.crn",
        "let id = 3;\nLog.Info($\"order {id} placed\");\n",
    );

    // A query that reads a whole table.
    write("shop/src/slow.crn", "using Std.Db;\npublic record Many(string Reference);\npublic async Result<List<Many>, DbError> Big(Db db) uses Db.Read =>\n    await db.Query<Many>(\"select reference from orders where count = 9\");\n");
    // A recorded answer that nothing asks for.
    write("asks/recordings/kept.jsonl", "{\"cairn\":\"recording\",\"version\":1}\n{\"prompt\":\"hi\",\"answer\":\"Hello.\"}\n{\"prompt\":\"bye\",\"answer\":\"Bye.\"}\n");
    write("asks/kept.crn", "using Std.Ai;\n[Replay(\"recordings/kept.jsonl\")]\ntest \"asks\" { Assert.Equal((await Llm.Text(\"hi\")).Unwrap(), \"Hello.\"); }\n");

    let mut seen = BTreeMap::new();
    let mut said = |at: &str, args: &[&str]| {
        let by = format!("cairn {}", args.join(" "));
        let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
            .args(args)
            .current_dir::<PathBuf>(work.join(at))
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        let v = parse(text.trim()).unwrap_or_else(|e| {
            let why = String::from_utf8_lossy(&out.stderr);
            panic!("{by}: {e}: {text}{why}")
        });
        println!("{by}: {}", text.chars().take(400).collect::<String>());
        names(&v, &by, &mut seen);
    };
    let json = ["--format", "json"];
    said(
        "",
        &[&["check"][..], &json, &["bad.crn", "logs.crn"]].concat(),
    );
    said("", &[&["test"][..], &json, &["bad.crn", "t.crn"]].concat());
    said("asks", &[&["eval"][..], &json, &["."]].concat());
    said("asks", &[&["test"][..], &json, &["scored.crn"]].concat());
    said("asks", &[&["test"][..], &json, &["kept.crn"]].concat());
    said("asks", &["check", "--emit", "reach", "scored.crn"]);
    said("", &["check", "--emit", "reach", "wire.crn"]);
    said("", &["check", "--emit", "wire", "wire.crn"]);
    said("", &["check", "--emit", "logs", "logs.crn"]);
    said("", &[&["why", "panic"][..], &json, &["wire.crn"]].concat());
    said(
        "asks",
        &[&["why", "Llm"][..], &json, &["scored.crn"]].concat(),
    );
    for args in [
        &["check", "--emit", "reach", "."][..],
        &[&["db", "migrate"][..], &json].concat(),
        &[&["db", "migrate", "--apply"][..], &json].concat(),
        &[&["db", "backup"][..], &json].concat(),
        &[&["db", "plans"][..], &json].concat(),
    ] {
        said("shop", args);
    }

    let wrong: Vec<String> = seen
        .iter()
        .filter(|(name, kinds)| {
            let plain = name.starts_with(|c: char| c.is_ascii_lowercase())
                && name.chars().all(|c| c.is_ascii_alphanumeric());
            !plain || kinds.len() > 1
        })
        .map(|(name, kinds)| format!("`{name}`: {kinds:?}"))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // Each command said what it was asked for.
    for name in [
        "checked",
        "unusedRecordings",
        "notRun",
        "evalsNotRun",
        "change",
        "slow",
        "calledBy",
        "backup",
        "sites",
    ] {
        assert!(seen.contains_key(name), "no `{name}` in {:?}", seen.keys());
    }
    let _ = std::fs::remove_dir_all(&work);

    // docs/promises.md says that they are listed, all but what `check --emit` says, whose shape
    // isn't settled. What `cairn db` says is in chapter 8.
    let read = |page: &str| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        std::fs::read_to_string(root.join(page)).unwrap()
    };
    let (page, databases) = (read("docs/commands.md"), read("spec/08-databases.md"));
    let part = page.split("## What `--format json` says").nth(1).unwrap();
    let part = part.split("\nA script written for `0.1`").next().unwrap();
    let unlisted: Vec<String> = (seen.iter())
        .filter(|(name, kinds)| {
            let named = format!("`{name}`");
            kinds.values().any(|by| {
                let there = by.contains("--emit")
                    || (by.contains("cairn db") && databases.contains(&named));
                !there && !part.contains(&named)
            })
        })
        .map(|(name, kinds)| format!("{name} ({})", kinds.values().next().unwrap()))
        .collect();
    assert!(
        unlisted.is_empty(),
        "docs/commands.md doesn't list {unlisted:#?}"
    );
}
