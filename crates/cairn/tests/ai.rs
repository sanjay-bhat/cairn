//! `Std.Ai` (decision 0114): `tests/host/ai.crn` against a stand-in for a model's provider,
//! and what `cairn run`, `cairn check` and `cairn test` make of a project that asks one. No
//! real key and no real provider. Needs Node.js 24 or later; without it these tests say so
//! and pass. `CAIRN_BLESS=1` records `ai.txt`.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

fn node() -> Option<String> {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let out = Command::new(&node)
        .args(["-p", "process.versions.node.split('.')[0]"])
        .output()
        .ok()?;
    let major: u32 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
    if major < 24 {
        eprintln!("skipped: no Node.js 24 or later");
        return None;
    }
    Some(node)
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cairn-ai-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const KEY: &str = "sk_demo_not_a_real_key_0123456789";

fn cairn(dir: &Path, args: &[&str], key: bool) -> (Option<i32>, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cairn"));
    command
        .args(args)
        .current_dir(dir)
        .env_remove("DEMO_MODEL_KEY");
    if key {
        command.env("DEMO_MODEL_KEY", KEY);
    }
    let out = command.output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    assert!(!said.contains(KEY), "{said}");
    (out.status.code(), said.into_owned())
}

/// A stand-in that answers every question with what it was sent.
struct Provider {
    child: Child,
    at: String,
}

impl Provider {
    fn start(node: &str) -> Provider {
        let script = r#"
const server = require("node:http").createServer(async (q, r) => {
  let text = "";
  for await (const part of q) text += part;
  const { model, messages } = JSON.parse(text);
  const said = `${model} was asked ${messages[0].content} with ${q.headers.authorization}`;
  r.end(JSON.stringify({ content: [{ type: "text", text: said }], stop_reason: "end_turn", usage: { input_tokens: 1, output_tokens: 1 } }));
});
server.listen(0, "127.0.0.1", () => console.log(server.address().port));
process.stdin.resume().on("end", () => process.exit());
"#;
        let mut child = Command::new(node)
            .args(["-e", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut port = String::new();
        BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut port)
            .unwrap();
        let at = format!("http://127.0.0.1:{}", port.trim());
        Provider { child, at }
    }
}

impl Drop for Provider {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

/// `tests/host/<name>.crn`, built, driven by the `.mjs` beside it and held to the `.txt`.
fn driven(name: &str) {
    let Some(node) = node() else { return };
    let host = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/host");
    let dir = folder(name);
    let program = host.join(format!("{name}.crn"));
    let (code, said) = cairn(
        &dir,
        &[
            "build",
            "--no-opt",
            &program.to_string_lossy(),
            "-o",
            &format!("{name}.wasm"),
        ],
        false,
    );
    assert_eq!(code, Some(0), "{said}");
    let driver = format!("{name}.mjs");
    std::fs::rename(dir.join(&driver), dir.join(format!("{driver}.loader.mjs"))).unwrap();
    std::fs::copy(host.join(&driver), dir.join(&driver)).unwrap();
    let out = Command::new(node)
        .arg(&driver)
        // Never edited: whoever saved a conversation then goes on with it now.
        .env("CHAT_V1", host.join("chat-v1.jsonl"))
        .current_dir(&dir)
        .output()
        .unwrap();
    let got = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    std::fs::remove_dir_all(&dir).ok();
    assert!(out.status.success(), "{got}");
    assert!(!got.contains("not_a_real_key"), "{got}");
    let path = host.join(format!("{name}.txt"));
    if std::env::var_os("CAIRN_BLESS").is_some() {
        std::fs::write(&path, &*got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(got, want, "{name}.txt (CAIRN_BLESS=1 records it)");
}

#[test]
fn a_program_is_given_an_answer_or_why_there_is_none() {
    driven("ai");
}

/// An agent (decision 0125): what each provider is sent, what a model is told of each call,
/// and which calls a person is asked about.
#[test]
fn an_agent_runs_its_tools_and_asks_before_some() {
    driven("agents");
}

/// A conversation (decision 0126): what each question sends again, what stays when one fails,
/// and that one saved and opened goes on as if it never had been.
#[test]
fn a_conversation_goes_on_where_it_was() {
    driven("chat");
}

/// Answers read as they are written (decision 0135), from both providers: what comes of each,
/// however it ends, what a conversation keeps, and what it used.
#[test]
fn an_answer_is_read_as_it_is_written() {
    driven("streamed");
}

/// The agent of the examples, whose test allows itself `Net` and never uses it: nobody said
/// yes. `cairn test examples` grants nothing, so it is run here.
#[test]
fn the_agent_example_asks_before_it_cancels() {
    let Some(_) = node() else { return };
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let args = ["test", "--grant", "Net", "09-ai-agent-tools.crn"];
    let (code, said) = cairn(&examples, &args, false);
    assert!(
        code == Some(0) && said.contains("1 test: all passed"),
        "{said}"
    );
}

/// The adapters, the limits and what is asked again, each against a server that plays a
/// provider's part (`scripts/test-llm.mjs`).
#[test]
fn each_provider_is_spoken_to_and_read_as_it_should_be() {
    let Some(node) = node() else { return };
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/test-llm.mjs");
    let out = Command::new(node).arg(script).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    let last: Vec<&str> = said.lines().rev().take(20).collect();
    let wrong = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{last:#?}\n{wrong}");
}

const ASKS: &str = r#"using Std.Ai;

public async string Asked(string prompt) uses Llm => $"{await Llm.Text(prompt, model: "fast")}";
"#;
const MAIN: &str = "uses Llm;\n\nConsole.Print(await Asked(\"hello\"));\n";

#[test]
fn a_command_names_a_model_and_the_variable_that_holds_its_key() {
    let Some(node) = node() else { return };
    let provider = Provider::start(&node);
    let dir = folder("run");
    std::fs::write(
        dir.join("asks.crn"),
        ASKS.replace(";\n\n", ";\nuses Llm;\n\n") + "\nConsole.Print(await Asked(\"hello\"));\n",
    )
    .unwrap();
    let fast = format!("fast=anthropic/demo key DEMO_MODEL_KEY url {}", provider.at);
    let answer = "Ok(\"demo was asked hello with Bearer ***\")\n";
    for grant in ["Llm", "Llm(fast)"] {
        let args = ["run", "--grant", grant, "--model", &fast, "asks.crn"];
        assert_eq!(cairn(&dir, &args, true), (Some(0), answer.into()));
    }
    let none = format!("{fast} calls 0");
    let bad = [
        (
            vec!["--model", &fast],
            true,
            "`cairn run --grant Llm asks.crn`",
        ),
        (vec!["--grant", "Llm"], true, "this run names none"),
        (
            vec!["--grant", "Llm", "--model", &fast],
            false,
            "`DEMO_MODEL_KEY` isn't set",
        ),
        (
            vec!["--grant", "Llm(smart)", "--model", &fast],
            true,
            "names no model `smart`: it has `fast`",
        ),
        (
            vec!["--grant", "Llm(Fast!)", "--model", &fast],
            true,
            "doesn't name a model",
        ),
        (
            vec!["--grant", "Llm", "--model"],
            true,
            "a model is given as",
        ),
        (
            vec!["--grant", "Llm", "--model", "fast"],
            true,
            "a model is given as",
        ),
        (vec!["--grant", "Llm", "--model", &none], true, "`calls`"),
        (
            vec!["--grant", "Llm", "--model", "fast=anthropic/demo"],
            true,
            "has no `key`",
        ),
        (
            vec!["--grant", "Llm,Env(DEMO_MODEL_KEY)", "--model", &fast],
            true,
            "grants `Env(DEMO_MODEL_KEY)`",
        ),
        // A key given in place of its name is never said back.
        (
            vec![
                "--grant",
                "Llm",
                "--model",
                "fast=anthropic/demo sk_demo_other",
            ],
            true,
            "a model is given as",
        ),
    ];
    for (args, key, part) in bad {
        let mut all = vec!["run"];
        all.extend(&args);
        if args.last() != Some(&"--model") {
            all.push("asks.crn");
        }
        let (code, said) = cairn(&dir, &all, key);
        assert_eq!(code, Some(2), "{all:?}: {said}");
        assert!(said.contains(part), "{all:?}: {said}");
        assert!(!said.contains("sk_demo_other"), "{said}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_project_names_its_models_once() {
    let Some(node) = node() else { return };
    let provider = Provider::start(&node);
    let dir = folder("project");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("tests")).unwrap();
    let manifest = |models: &str| {
        let text = format!("[package]\nname = \"asks\"\nversion = \"0.1.0\"\n\n[run]\ngrant = [\"Llm(fast)\"]\n{models}");
        std::fs::write(dir.join("cairn.toml"), text).unwrap();
    };
    let table = |name: &str| {
        format!(
            "\n[llm.{name}]\nmodel = \"anthropic/demo\"\nkey = \"DEMO_MODEL_KEY\"\nurl = \"{}\"\n",
            provider.at
        )
    };
    let main = dir.join("src/asks.crn");
    std::fs::write(dir.join("src/main.crn"), MAIN).unwrap();
    std::fs::write(&main, ASKS).unwrap();
    manifest(&table("fast"));
    assert_eq!(
        cairn(&dir, &["run"], true),
        (
            Some(0),
            "Ok(\"demo was asked hello with Bearer ***\")\n".into()
        )
    );
    // The command's own comes after the project's.
    let other = format!(
        "fast=anthropic/other key DEMO_MODEL_KEY url {}",
        provider.at
    );
    let (_, said) = cairn(&dir, &["run", "--model", &other], true);
    assert!(said.contains("other was asked"), "{said}");
    let (code, said) = cairn(&dir, &["run"], false);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("`DEMO_MODEL_KEY` isn't set"), "{said}");

    // A model the project doesn't have, before anything runs: in both commands that check.
    manifest(&(table("fast") + &table("smart")));
    std::fs::write(&main, ASKS.replace("model: \"fast\"", "model: \"fats\"")).unwrap();
    for command in ["check", "build", "run"] {
        let (code, said) = cairn(&dir, &[command], true);
        assert_eq!(code, Some(1), "{command}: {said}");
        assert!(
            said.contains("error[C0308]: this project has no model `fats`"),
            "{command}: {said}"
        );
        assert!(said.contains("change it to `fast`"), "{command}: {said}");
    }
    std::fs::write(&main, ASKS.replace(", model: \"fast\"", "")).unwrap();
    let (_, said) = cairn(&dir, &["check"], true);
    assert!(
        said.contains("this project has no model `default`"),
        "{said}"
    );
    // One worked out while running is the host's to refuse.
    std::fs::write(&main, ASKS.replace("\"fast\"", "$\"fa{\"ts\"}\"")).unwrap();
    let (code, said) = cairn(&dir, &["run"], true);
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("Rejected(Status: 0"), "{said}");

    // A test never asks, whatever it is granted, and says so.
    std::fs::write(&main, ASKS).unwrap();
    std::fs::write(
        dir.join("tests/asks.crn"),
        "test \"asks\" {\n    Assert.Equal(await Asked(\"hi\"), \"x\");\n}\n\ntest \"doesn't\" {\n    Assert.Equal(1, 1);\n}\n",
    )
    .unwrap();
    let (code, said) = cairn(&dir, &["test"], true);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("a test never asks a model"), "{said}");
    assert!(
        said.contains("1 passed") && said.contains("1 failed"),
        "{said}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// `every = "day"` (decision 0140), from `cairn.toml` to the program: what a day's budget has
/// no more of is told as `BudgetExceeded`, and the same run asks again once the day is over.
#[test]
fn a_projects_budget_by_the_day_begins_again_with_the_next() {
    let Some(node) = node() else { return };
    let provider = Provider::start(&node);
    let dir = folder("daily");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("src/main.crn"),
        r#"using Std.Ai;
using Std.Time;
uses Llm, Clock;

foreach (i in 1..=3) {
    match await Llm.Text($"{i}", model: "fast") {
        Ok(said) => Console.Print(said),
        Err(ModelError.BudgetExceeded(why)) => Console.Print(why),
        Err(e) => Console.Print($"{e}"),
    }
    if (i == 2) {
        await Time.Sleep(Duration.Milliseconds(1234L));
    }
}
"#,
    )
    .unwrap();
    // The program's one wait takes no time, and the host's clock moves on by a day.
    std::fs::write(
        dir.join("clock.mjs"),
        "const [now, wait] = [Date.now, setTimeout];\nlet days = 0;\nDate.now = () => now() + days * 86_400_000;\nglobalThis.setTimeout = (f, ms, ...rest) => (ms === 1234 ? (days++, wait(f, 0, ...rest)) : wait(f, ms, ...rest));\n",
    )
    .unwrap();
    let asked = |i: u32| format!("demo was asked {i} with Bearer ***\n");
    let run = |every: &str| {
        let text = format!(
            "[package]\nname = \"asks\"\nversion = \"0.1.0\"\n\n[run]\ngrant = [\"Llm(fast)\", \"Clock\"]\n\n[llm.fast]\nmodel = \"anthropic/demo\"\nkey = \"DEMO_MODEL_KEY\"\nurl = \"{}\"\ncalls = 1\n{every}",
            provider.at
        );
        std::fs::write(dir.join("cairn.toml"), text).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
            .arg("run")
            .current_dir(&dir)
            .env("DEMO_MODEL_KEY", KEY)
            .env("NODE_OPTIONS", "--import ./clock.mjs")
            .output()
            .unwrap();
        let text = |out: &[u8]| String::from_utf8_lossy(out).into_owned();
        text(&out.stdout) + &text(&out.stderr)
    };
    let once = "`fast` may be asked 1 times, and has been\n";
    assert_eq!(run(""), asked(1) + once + once);
    let today = "`fast` may be asked 1 times a day, and has been: its day ends at midnight, UTC\n";
    assert_eq!(run("every = \"day\"\n"), asked(1) + today + &asked(3));
    std::fs::remove_dir_all(&dir).ok();
}
