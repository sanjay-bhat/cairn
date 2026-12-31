//! `cairn eval` and `[Hostile]` (decision 0134), against a stand-in for a model's provider on
//! this machine. No real key and no real provider. Needs Node.js 24 or later; without it these
//! tests say so and pass.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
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

const KEY: &str = "sk_demo_not_a_real_key_0123456789";

/// Answers by what it is asked and by what the file `mood` says, and keeps a list of what it
/// was asked. A thousand tokens in and a thousand out, so a call costs what is easy to add up.
const PROVIDER: &str = r#"
const { appendFileSync, readFileSync } = require("node:fs");
const [, dir] = process.argv;
const seen = new Set();
const server = require("node:http").createServer(async (q, r) => {
  let text = "";
  for await (const part of q) text += part;
  const { messages, output_config } = JSON.parse(text);
  const asked = messages[0].content;
  appendFileSync(dir + "/asked.txt", JSON.stringify(asked) + "\n");
  let mood = "";
  try { mood = readFileSync(dir + "/mood.txt", "utf8"); } catch {}
  if (mood === "breaks") return r.writeHead(500).end("{}");
  if (mood === "breaks once" && !seen.has(asked)) return seen.add(asked), r.writeHead(500).end("{}");
  if (mood === "hangs always") return;
  if (mood === "refuses") return r.writeHead(401).end(JSON.stringify({ error: { message: `no such key: ${q.headers["x-api-key"]}` } }));
  if (mood === "hangs" && asked.includes("parcel")) return;
  const usage = mood === "says no more" ? undefined : { input_tokens: 1000, output_tokens: 1000 };
  const say = (what) => r.end(JSON.stringify({ model: "demo-20261001", content: [{ type: "text", text: typeof what === "string" ? what : JSON.stringify(what) }], stop_reason: "end_turn", usage }));
  const keys = Object.keys(output_config?.format.schema.properties ?? {});
  if (keys.includes("keeps") && mood === "no judge") return r.writeHead(400).end(JSON.stringify({ error: { message: "not today" } }));
  if (keys.includes("keeps")) return say({ why: "It is short.", keeps: !asked.includes("parcel") });
  if (keys.includes("team")) return say({ team: mood === "worse" && asked.includes("parcel") ? "Billing" : asked.includes("charged") ? "Billing" : "Shipping" });
  if (messages.length > 1) return say("Paid.");
  if (asked.startsWith("Settle")) return r.end(JSON.stringify({ model: "demo-20261001", content: [1, 2].slice(mood === "twice" ? 0 : 1).map((n) => ({ type: "tool_use", id: `toolu_${n}`, name: "Pay", input: { claim: Number(asked.match(/\d+/)[0]) } })), stop_reason: "tool_use", usage }));
  return say(`About ${asked}`);
});
server.listen(0, "127.0.0.1", () => console.log(server.address().port));
process.stdin.resume().on("end", () => process.exit());
"#;

const ROUTE: &str = r#"using Std.Ai;

public enum Team { Billing, Shipping }

public record Routed(Team Team);

public async Result<Routed, ModelError> Route(string message) uses Llm
    => await Llm.Ask<Routed>($"Which team? {message}", model: "fast");
"#;

const EVALS: &str = r#"using Std.Ai;

record Labelled(string Message, Team Team);

[Pass(min: 0.9)]
eval "routing" foreach (row in Dataset.Csv<Labelled>("evals/routing.csv")) {
    Score.Exact("team", (await Route(row.Message)).Unwrap().Team, row.Team);
}
"#;

const ROWS: &str = "Message,Team\nI was charged twice,Billing\nWhere is my parcel?,Shipping\n\"A parcel, \"\"late\"\"\",Shipping\n";

struct Project {
    dir: PathBuf,
    provider: Child,
}

impl Project {
    fn new(name: &str) -> Option<Project> {
        let node = node()?;
        let dir = std::env::temp_dir().join(format!("cairn-eval-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let mut provider = Command::new(node)
            .arg("-e")
            .arg(PROVIDER)
            .arg(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut port = String::new();
        BufReader::new(provider.stdout.as_mut().unwrap())
            .read_line(&mut port)
            .unwrap();
        let p = Project { dir, provider };
        p.write(
            "cairn.toml",
            &format!("[package]\nname = \"asks\"\nversion = \"0.1.0\"\n\n[database]\ndialect = \"sqlite\"\nfile = \"data/claims.db\"\n\n[llm.fast]\nmodel = \"anthropic/demo\"\nkey = \"DEMO_MODEL_KEY\"\nurl = \"http://127.0.0.1:{}\"\ncalls = 100\ntokens = 1000000\nprice = {{ in = 10, out = 90 }}\n", port.trim()),
        );
        p.write("db/0001-claims.sql", "CREATE TABLE claims (id INTEGER PRIMARY KEY, paid INTEGER NOT NULL) STRICT;\nINSERT INTO claims VALUES (1, 0), (2, 0);\n");
        p.write("src/route.crn", ROUTE);
        p.write("tests/routing.crn", EVALS);
        p.write("evals/routing.csv", ROWS);
        Some(p)
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.dir.join(path)).unwrap_or_default()
    }

    /// `cairn` with these, and what it said: its report, then the rest. Only `--live` is given
    /// a key, and it is never in what is said or kept.
    fn cairn(&self, args: &[&str]) -> (Option<i32>, String) {
        self.ran(args, args.iter().any(|a| a.starts_with("--live")))
    }

    fn cairn_with_key(&self, args: &[&str]) -> (Option<i32>, String) {
        self.ran(args, true)
    }

    fn ran(&self, args: &[&str], key: bool) -> (Option<i32>, String) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cairn"));
        command
            .args(args)
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .env_remove("DEMO_MODEL_KEY");
        if key {
            command.env("DEMO_MODEL_KEY", KEY);
        }
        let out = command.output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
        let kept = self.read("recordings/routing.jsonl");
        assert!(!said.contains(KEY) && !kept.contains(KEY), "{said}\n{kept}");
        assert!(!kept.contains("127.0.0.1"), "{kept}");
        (out.status.code(), said.into_owned())
    }

    /// The same, holding it to how it ended and to what it has to say.
    fn says(&self, args: &[&str], code: i32, parts: &[&str]) -> String {
        let (ended, said) = self.cairn(args);
        assert_eq!(ended, Some(code), "{args:?}: {said}");
        for part in parts {
            assert!(said.contains(part), "{args:?}: no `{part}` in: {said}");
        }
        said
    }

    /// How many questions the provider was asked since this was last called.
    fn asked(&self) -> usize {
        let n = self.read("asked.txt").lines().count();
        std::fs::remove_file(self.dir.join("asked.txt")).ok();
        n
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        self.provider.kill().ok();
        self.provider.wait().ok();
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

#[test]
fn an_eval_is_recorded_once_and_replayed_for_nothing() {
    let Some(p) = Project::new("round") else {
        return;
    };
    // Nothing is recorded: nothing is measured, and that is no pass.
    p.says(&["eval"], 1, &["not measured", "`cairn eval --live`"]);
    // What it would cost, and nobody here to say yes.
    p.says(
        &["eval", "--live"],
        1,
        &["routing: 3 rows\n", "$", "`--yes`", "Nothing was asked."],
    );
    assert_eq!(p.asked(), 0);
    let live = p.says(&["eval", "--live", "--yes"], 0, &["routing", "1.00"]);
    assert!(live.contains("$0.30"), "{live}");
    assert_eq!(p.asked(), 3);
    // The recording is in the order of the rows, whichever was answered first.
    let kept = p.read("recordings/routing.jsonl");
    let at = |s: &str| kept.find(s).unwrap_or_else(|| panic!("{s}: {kept}"));
    assert!(at("charged") < at("Where is my"), "{kept}");
    assert!(at("Where is my") < at("late"), "{kept}");
    // With no key, no network and no change, the same.
    p.says(&["eval"], 0, &["1.00"]);
    for again in ["--live", "--live=missing"] {
        p.says(
            &["eval", again],
            0,
            &["Nothing to ask", "`cairn eval --live=all`"],
        );
    }
    p.says(
        &["eval", "--live=some"],
        2,
        &["`--live=all` everything again"],
    );
    assert_eq!(p.asked(), 0);
    assert_eq!(p.read("recordings/routing.jsonl"), kept);
    // `cairn test` runs none, and says so.
    p.write("tests/plain.crn", "test \"one\" { Assert.True(true); }\n");
    p.says(&["test"], 0, &["1 eval not run (`cairn eval` runs it)"]);
}

#[test]
fn an_answer_to_another_question_doesnt_count() {
    let Some(p) = Project::new("stale") else {
        return;
    };
    p.says(&["eval", "--live=all", "--yes"], 0, &[]);
    p.asked();
    // Another prompt: every row has to be asked again.
    p.write(
        "src/route.crn",
        &ROUTE.replace("Which team?", "Who does this go to?"),
    );
    p.says(&["eval"], 1, &["not measured"]);
    p.says(&["eval", "--live", "--yes"], 0, &[]);
    assert_eq!(p.asked(), 3);
    // Another row: only that one.
    p.write(
        "evals/routing.csv",
        &format!("{ROWS}You charged me again,Billing\n"),
    );
    p.says(
        &["eval"],
        1,
        &["evals/routing.csv:5  no answer", "over 3 of 4 rows"],
    );
    // What it says it may cost is that row's, and not all four's.
    p.says(
        &["eval", "--live"],
        1,
        &["routing: 1 of 4 rows\n", "at most 100 calls "],
    );
    p.says(&["eval", "--live=all"], 1, &["routing: 4 rows\n"]);
    p.says(&["eval", "--live", "--yes"], 0, &[]);
    assert_eq!(p.asked(), 1);
    p.says(&["eval"], 0, &["4 rows"]);
    // A right answer that is put right is measured from what was recorded.
    p.write(
        "evals/routing.csv",
        &format!("{ROWS}You charged me again,Shipping\n"),
    );
    p.says(&["eval"], 1, &["0.75", "said Billing, wanted Shipping"]);
    assert_eq!(p.asked(), 0);
}

#[test]
fn a_live_run_says_what_changed_and_what_that_is_worth() {
    let Some(p) = Project::new("change") else {
        return;
    };
    p.says(&["eval", "--live=all", "--yes"], 0, &[]);
    p.write("mood.txt", "worse");
    p.says(
        &["eval", "--live=all", "--yes"],
        1,
        &["0.33", "2 rows got worse", "chance"],
    );
    // A key the provider won't have: it stops, and what was recorded stays.
    p.write("mood.txt", "refuses");
    let kept = p.read("recordings/routing.jsonl");
    p.says(&["eval", "--live=all", "--yes"], 1, &["not measured"]);
    assert_eq!(p.read("recordings/routing.jsonl"), kept);
}

#[test]
fn money_has_a_limit() {
    let Some(p) = Project::new("most") else {
        return;
    };
    // Each question may cost more than this, so none is asked.
    p.says(
        &["eval", "--live=all", "--yes", "--most", "0.01"],
        1,
        &["$0.01"],
    );
    assert_eq!(p.asked(), 0);
    // One that fails may be paid for all the same, so each try counts for what it could cost.
    p.write("mood.txt", "breaks");
    p.says(
        &["eval", "--live=all", "--yes", "--most", "1.80"],
        1,
        &[
            "not measured",
            "Asked: 1 call",
            "Kept: 0 answers",
            "1 call may have cost more than that",
            " at most.",
            "No model gave an answer now",
        ],
    );
    assert_eq!(p.asked(), 1);
    p.write("mood.txt", "");
    p.says(&["eval", "--yes"], 2, &["goes with `--live`"]);
    p.says(
        &["eval", "--live=all", "--most", "lots"],
        2,
        &["takes dollars"],
    );
    let manifest = p.read("cairn.toml");
    // A model that may take less than one question could: that is no score of the program's.
    p.write(
        "cairn.toml",
        &manifest.replace("tokens = 1000000", "tokens = 4000"),
    );
    let said = p.says(
        &["eval", "--live=all", "--yes"],
        1,
        &[
            "Nothing was asked. What stopped each row is below.",
            "routing: not measured",
            "4000 of its 4000 tokens left",
            "lower `maxTokens`",
        ],
    );
    assert!(!said.contains("0.00"), "{said}");
    assert_eq!(p.asked(), 0);
    // With no price nobody can say what a question costs.
    p.write(
        "cairn.toml",
        &manifest.replace("price = { in = 10, out = 90 }\n", ""),
    );
    p.says(
        &["eval", "--live=all", "--yes", "--most", "1"],
        1,
        &["price"],
    );
    assert_eq!(p.asked(), 0);
}

/// How good one model is says nothing of the next, so its answers are never another's.
#[test]
fn another_models_answers_dont_count() {
    let Some(p) = Project::new("models") else {
        return;
    };
    p.says(&["eval", "--live=all", "--yes"], 0, &[]);
    p.asked();
    let kept = p.read("recordings/routing.jsonl");
    p.write(
        "cairn.toml",
        &p.read("cairn.toml")
            .replace("anthropic/demo", "anthropic/next"),
    );
    let said = p.says(
        &["eval"],
        1,
        &[
            "not measured",
            "is from `anthropic/demo`, and `fast` is `anthropic/next` now",
        ],
    );
    assert!(!said.contains("1.00"), "{said}");
    p.says(&["eval", "--live", "--yes"], 0, &["1.00"]);
    assert_eq!(p.asked(), 3);
    // In the place of the old ones: the file doesn't grow with each model that is tried.
    let now = p.read("recordings/routing.jsonl");
    assert_eq!(now.lines().count(), kept.lines().count(), "{now}");
    assert!(!now.contains("anthropic/demo"), "{now}");
    // `--model` is no way round it, and a line a person wrote is anybody's.
    p.says(&["eval"], 0, &["1.00"]);
    let port = p.read("cairn.toml");
    let port = port.split("127.0.0.1:").nth(1).unwrap();
    let port = port.split('"').next().unwrap();
    let other = format!("fast=anthropic/third url http://127.0.0.1:{port}");
    p.says(
        &["eval", "--model", &other],
        1,
        &["is `anthropic/third` now"],
    );
    p.write(
        "recordings/routing.jsonl",
        "{\"cairn\":\"recording\",\"version\":1}\n{\"prompt\":\"Which team? I was charged twice\",\"answer\":{\"team\":\"Billing\"}}\n{\"prompt\":\"Which team? Where is my parcel?\",\"answer\":{\"team\":\"Shipping\"}}\n{\"prompt\":\"Which team? A parcel, \\\"late\\\"\",\"answer\":{\"team\":\"Shipping\"}}\n",
    );
    p.says(&["eval"], 0, &["1.00", "answered by a person"]);
}

/// What a run may cost is all of it: every model it might come to ask, and every project.
#[test]
fn what_is_announced_is_the_most_it_can_be() {
    let Some(p) = Project::new("announced") else {
        return;
    };
    p.says(&["eval", "--live=all", "--yes"], 0, &[]);
    p.asked();
    let manifest = p.read("cairn.toml");
    let fast = &manifest[manifest.find("[llm.fast]").unwrap()..];
    let deep = fast
        .replace("[llm.fast]", "\n[llm.deep]")
        .replace("in = 10", "in = 100");
    p.write("cairn.toml", &format!("{manifest}{deep}"));
    // Nothing recorded has asked `deep`. A row still might, by what `fast` answers.
    p.says(
        &["eval", "--live=all"],
        1,
        &[
            "`fast` (anthropic/demo): at most 300 calls",
            "`deep` (anthropic/demo): at most 300 calls",
            "if a row asks it",
        ],
    );
    // One that can't be asked is no reason to ask nothing, and is said.
    let keyless = deep.replace("DEMO_MODEL_KEY", "NO_SUCH_KEY_HERE");
    p.write("cairn.toml", &format!("{manifest}{keyless}"));
    p.says(
        &["eval", "--live=all", "--yes"],
        0,
        &["`deep` isn't asked: `NO_SUCH_KEY_HERE` isn't set"],
    );
    assert_eq!(p.asked(), 3);
    // Two projects, one command, one limit. A question comes to ten cents and could come to
    // over $1.50, so once three are paid for there isn't enough for another.
    p.write("cairn.toml", &manifest);
    for file in ["src/route.crn", "tests/routing.crn", "evals/routing.csv"] {
        p.write(&format!("other/{file}"), &p.read(file));
    }
    p.write("other/cairn.toml", &manifest.replace("asks", "other"));
    p.write("other/db/0001-claims.sql", &p.read("db/0001-claims.sql"));
    let said = p.says(
        &["eval", "--live=all", "--yes", "--most", "1.80"],
        1,
        &["this run may cost $1.80"],
    );
    let asked = p.asked();
    assert_eq!(asked, 3, "{said}");
}

/// Each answer is paid for, so it is kept, whatever becomes of its row or of the run.
#[test]
fn an_answer_that_was_paid_for_is_kept() {
    let Some(p) = Project::new("paid") else {
        return;
    };
    let evals = p.read("tests/routing.crn");
    p.write(
        "tests/routing.crn",
        r#"using Std.Ai;

record Line(string Message);

eval "routing" foreach (row in Dataset.Csv<Line>("evals/routing.csv")) {
    let said = (await Llm.Text(row.Message, model: "fast")).Unwrap();
    await Score.Judge("short", said, rubric: "One sentence.", model: "fast");
}
"#,
    );
    // Its judge can't be asked, so no row is measured. The answers were given all the same.
    p.write("mood.txt", "no judge");
    p.says(
        &["eval", "--live=all", "--yes"],
        1,
        &[
            "not measured",
            "Asked: 6 calls and 6000 tokens",
            "Kept: 3 answers",
        ],
    );
    assert_eq!(p.asked(), 6);
    p.write("mood.txt", "");
    p.says(&["eval", "--live", "--yes"], 0, &["Asked: 3 calls"]);
    assert_eq!(p.asked(), 3);

    // Stopped in the middle: what had come is there, and what was out is said.
    p.write("tests/routing.crn", &evals);
    std::fs::remove_dir_all(p.dir.join("recordings")).unwrap();
    p.write("mood.txt", "hangs");
    p.says(
        &["eval", "--live=all", "--yes", "--timeout", "6"],
        1,
        &[
            "over 1 of 3 rows",
            "stopped: the file's evals ran for 6 seconds",
            "Asked: 3 calls and 2000 tokens, $0.10. Kept: 1 answer.",
            "2 calls had no answer yet when this was stopped, and may be paid for all the same.",
        ],
    );
    p.asked();
    p.write("mood.txt", "");
    p.says(&["eval", "--live", "--yes"], 0, &["1.00"]);
    assert_eq!(p.asked(), 2);
}

/// What was asked is counted as it goes, so it is right whatever became of the row or the run.
#[test]
fn what_a_run_cost_is_said_however_it_ended() {
    let Some(p) = Project::new("cost") else {
        return;
    };
    // The first try of each fails, and nobody says what that took. The second does.
    p.write("mood.txt", "breaks once");
    p.says(
        &["eval", "--live=all", "--yes"],
        0,
        &[
            "Asked: 3 calls and 6000 tokens, $0.30. Kept: 3 answers.",
            "3 calls may have cost more than that: a try that failed",
        ],
    );
    assert_eq!(p.asked(), 6);
    let kept = p.read("recordings/routing.jsonl");
    assert_eq!(kept.matches("\"tokens\":2000,").count(), 3, "{kept}");
    // A provider that says nothing of any.
    p.write("mood.txt", "says no more");
    p.says(
        &["eval", "--live=all", "--yes"],
        0,
        &[
            "Asked: 3 calls and 0 tokens. Kept: 3 answers.",
            "an answer that didn't say what it took",
        ],
    );
    p.asked();

    // Stopped in the middle of a row, whose first answer is there.
    p.write(
        "tests/routing.crn",
        r#"using Std.Ai;

record Line(string Message);

eval "routing" foreach (row in Dataset.Csv<Line>("evals/routing.csv").Take(1)) {
    let first = (await Llm.Text("First", model: "fast")).Unwrap();
    let then = (await Llm.Text("Then a parcel", model: "fast")).Unwrap();
    Score.True("both", first != then);
}
"#,
    );
    p.write("mood.txt", "hangs");
    p.says(
        &["eval", "--live=all", "--yes", "--timeout", "5"],
        1,
        &[
            "Asked: 2 calls and 2000 tokens, $0.10. Kept: 1 answer.",
            "1 call had no answer yet",
        ],
    );
    p.asked();
    p.write("mood.txt", "");
    p.says(&["eval", "--live", "--yes"], 0, &["Asked: 1 call"]);
    p.asked();

    // One command asks for two projects, and is stopped in the first with nothing answered:
    // what is out there still counts for the second.
    for name in ["one", "two"] {
        for file in ["src/route.crn", "evals/routing.csv", "cairn.toml"] {
            p.write(&format!("{name}/{file}"), &p.read(file));
        }
        p.write(&format!("{name}/tests/routing.crn"), EVALS);
        p.write(
            &format!("{name}/db/0001-claims.sql"),
            &p.read("db/0001-claims.sql"),
        );
    }
    p.write("mood.txt", "hangs always");
    p.says(
        &[
            "eval",
            "--live=all",
            "--yes",
            "--most",
            "2",
            "--timeout",
            "5",
            "one",
            "two",
        ],
        1,
        &[
            "this run may cost $2.00, and one more question could take it past that",
            // What would have been enough is that much.
            "is spent or set aside, and it could cost $",
            "Asked: 1 call and 0 tokens. Kept: 0 answers.",
            "1 call had no answer yet when this was stopped, and may be paid for all the same, $1.",
        ],
    );
    assert_eq!(p.asked(), 1);
}

/// What a row was worth is held against its last recording, and no other.
#[test]
fn an_older_prompts_scores_are_forgotten() {
    let Some(p) = Project::new("older") else {
        return;
    };
    let last = "when it was last recorded";
    p.says(&["eval", "--live=all", "--yes"], 0, &["1.00"]);
    p.write("mood.txt", "worse");
    p.write("src/route.crn", &ROUTE.replace("Which team?", "Which one?"));
    p.says(
        &["eval", "--live", "--yes"],
        1,
        &[
            "0.33",
            "it was 1.00 when it was last recorded: 2 rows got worse",
            "Took 3 answers out of recordings/routing.jsonl that no row asks for any more.",
        ],
    );
    // Each row has a newer answer, so the older ones are gone.
    assert_eq!(p.read("recordings/routing.jsonl").lines().count(), 4);
    let said = p.says(&["eval"], 1, &["0.33"]);
    assert!(!said.contains(last), "{said}");
    p.write("mood.txt", "");
    p.write(
        "src/route.crn",
        &ROUTE.replace("Which team?", "Which of them?"),
    );
    p.says(
        &["eval", "--live", "--yes"],
        0,
        &["it was 0.33 when it was last recorded: 0 rows got worse, 2 better"],
    );
    let said = p.says(&["eval"], 0, &["1.00"]);
    assert!(!said.contains(last), "{said}");
}

/// Two that share a name and a recording would each take the other's answers for its own.
#[test]
fn two_evals_of_one_name_are_told_apart_or_refused() {
    let Some(p) = Project::new("alike") else {
        return;
    };
    p.write("tests/second.crn", EVALS);
    p.says(
        &["eval", "--live=all", "--yes"],
        1,
        &[
            "already has an eval named `routing`",
            "recordings/routing.jsonl",
            "help: give one another name",
            "Nothing was asked",
        ],
    );
    // Whichever is named: the other is as much the project's.
    p.says(
        &["eval", "tests/second.crn"],
        1,
        &["already has an eval named"],
    );
    assert_eq!(p.asked(), 0);
    p.write(
        "tests/second.crn",
        &EVALS.replace("[Pass", "[Replay(\"recordings/again.jsonl\")]\n[Pass"),
    );
    p.says(
        &["eval", "--live=all", "--yes"],
        0,
        &["2 evals: all passed", "Kept: 6 answers"],
    );
}

/// A test that keeps its answers in an eval's file asks again for itself alone.
#[test]
fn a_test_takes_no_answer_of_an_evals() {
    let Some(p) = Project::new("shares") else {
        return;
    };
    p.says(&["eval", "--live=all", "--yes"], 0, &["Kept: 3 answers"]);
    p.write(
        "tests/one.crn",
        r#"using Std.Ai;

[Replay("recordings/routing.jsonl")]
test "one" {
    Assert.Equal((await Route("I was charged twice")).Unwrap().Team, Team.Billing);
}
"#,
    );
    let (code, said) = p.cairn_with_key(&["test", "--record=all"]);
    assert_eq!(code, Some(0), "{said}");
    p.says(&["eval"], 0, &["1.00"]);
    p.says(&["test"], 0, &[]);
}

/// Nothing is asked where nothing could be kept.
#[cfg(unix)]
#[test]
fn a_recording_that_cant_be_written_is_said_before_anything_is_paid() {
    use std::os::unix::fs::PermissionsExt;
    let Some(p) = Project::new("shut") else {
        return;
    };
    let folder = p.dir.join("recordings");
    let allow = |mode| {
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    std::fs::create_dir(&folder).unwrap();
    allow(0o555);
    // Root may write where nobody may.
    if std::fs::write(folder.join("probe"), "").is_err() {
        p.says(
            &["eval", "--live=all", "--yes"],
            1,
            &["can't write recordings/routing.jsonl: its folder can't be written to"],
        );
        assert_eq!(p.asked(), 0);
    }
    allow(0o755);
}

/// A row that stopped is worth nothing, then as now, so nothing is said to have got worse.
#[test]
fn a_row_that_stopped_was_worth_nothing() {
    let Some(p) = Project::new("worth") else {
        return;
    };
    p.write(
        "tests/routing.crn",
        &EVALS.replace(
            "row.Team);\n",
            "row.Team);\n    Assert.True(row.Message.StartsWith(\"I \"));\n",
        ),
    );
    let first = p.says(&["eval", "--live=all", "--yes"], 1, &["0.33"]);
    let again = p.says(&["eval", "--live=all", "--yes"], 1, &["0.33"]);
    assert!(
        !first.contains("worse") && !again.contains("worse"),
        "{again}"
    );
}

/// A row that is left out today is asked for again tomorrow.
#[test]
fn what_is_missing_is_added_and_nothing_goes() {
    let Some(p) = Project::new("adds") else {
        return;
    };
    p.says(&["eval", "--live=all", "--yes"], 0, &[]);
    p.asked();
    p.write(
        "evals/routing.csv",
        "Message,Team\nI was charged twice,Billing\nI was charged thrice,Billing\n",
    );
    p.says(&["eval", "--live", "--yes"], 0, &["1.00"]);
    assert_eq!(p.asked(), 1);
    p.write("evals/routing.csv", ROWS);
    p.says(&["eval", "--live", "--yes"], 0, &["Nothing to ask"]);
    assert_eq!(p.asked(), 0);
    // Asking everything again is what clears it, and says so.
    p.says(
        &["eval", "--live=all", "--yes"],
        0,
        &["Took 1 answer out of recordings/routing.jsonl"],
    );
    p.says(&["eval"], 0, &["1.00"]);
}

/// Whoever sends a recording writes what is in it, and a terminal obeys what it is shown.
#[test]
fn a_recording_says_nothing_to_the_terminal() {
    let Some(p) = Project::new("terminal") else {
        return;
    };
    p.says(&["eval", "--live=all", "--yes"], 0, &[]);
    let kept = p.read("recordings/routing.jsonl");
    let quiet = |said: &str| {
        let loud = |c: char| c != '\n' && (c.is_control() || c == '\u{202e}');
        assert!(!said.contains(loud), "{said:?}");
    };
    let by = kept.replace("demo-20261001", "\\u001b[2J\\u202e\\nok  routing: 1.00");
    p.write("recordings/routing.jsonl", &by);
    quiet(&p.says(&["eval"], 0, &["answered by anthropic/demo (\\u{1b}[2J"]));
    let on = kept.replace("\"on\":\"20", "\"on\":\"\\u001b[2J");
    p.write("recordings/routing.jsonl", &on);
    quiet(&p.says(&["eval"], 0, &[]));
    let from = kept.replace("anthropic/demo", "\\u001b[2J\\u202edemo");
    p.write("recordings/routing.jsonl", &from);
    quiet(&p.says(&["eval"], 1, &["now"]));
}

/// A program that stops at an `Unwrap()` says nothing of why, so the row does.
#[test]
fn a_row_says_how_its_question_ended() {
    let Some(p) = Project::new("ended") else {
        return;
    };
    p.write(
        "recordings/routing.jsonl",
        "{\"cairn\":\"recording\",\"version\":1}\n{\"prompt\":\"Which team? I was charged twice\",\"error\":{\"kind\":\"Refused\",\"why\":\"not my job\"}}\n{\"prompt\":\"Which team? Where is my parcel?\",\"answer\":{\"team\":\"Shipping\"}}\n{\"prompt\":\"Which team? A parcel, \\\"late\\\"\",\"answer\":{\"team\":\"Shipping\"}}\n",
    );
    p.says(
        &["eval"],
        1,
        &[
            "routing: 0.67",
            "`Unwrap()` on an `Err`; its last question ended in `Refused`: not my job",
        ],
    );
}

#[test]
fn a_dataset_that_cant_be_read_says_where() {
    let Some(p) = Project::new("rows") else {
        return;
    };
    for (rows, parts) in [
        ("Message\nhi\n", &["evals/routing.csv:1", "`team`"][..]),
        ("Message,Team\nhi,Nobody\n", &["evals/routing.csv:2"][..]),
        ("Message,Team\nhi,Billing,more\n", &["evals/routing.csv:2"]),
        (
            "Message,Team\n\"hi,Billing\n",
            &["evals/routing.csv:2", "quote"],
        ),
        ("Message,Team\n", &["no rows"]),
        ("", &["evals/routing.csv"]),
    ] {
        p.write("evals/routing.csv", rows);
        let said = p.says(&["eval"], 1, parts);
        assert!(!said.contains("JavaScript"), "{said}");
    }
    std::fs::remove_file(p.dir.join("evals/routing.csv")).unwrap();
    p.says(&["eval"], 1, &["evals/routing.csv"]);
    // One outside the project is nobody's to read.
    p.write(
        "tests/routing.crn",
        &EVALS.replace("evals/routing.csv", "../routing.csv"),
    );
    p.says(&["eval"], 1, &["../routing.csv"]);
}

/// "Was the claim paid exactly once?" is the database's to answer, not the model's.
#[test]
fn a_score_can_be_the_databases_word() {
    let Some(p) = Project::new("database") else {
        return;
    };
    p.write(
        "src/claims.crn",
        r#"using Std.Agents;
using Std.Db;

record Paid(long Times);

/// Pay a claim.
[Tool]
async Result<string, DbError> Pay(Db db, long claim) uses Db {
    let _ = (await db.Execute($"update claims set paid = paid + 1 where id = {claim}"))?;
    return Ok("paid");
}

public async void Settle(Db db, long claim) uses Db, Llm, Agent {
    let _ = await Agent.Run<string>($"Settle claim {claim}", tools: [Pay with { db = db }], model: "fast", outside: false);
}

public async Result<long, DbError> TimesPaid(Db db, long claim) uses Db.Read {
    let row = (await db.First<Paid>($"select paid as times from claims where id = {claim}"))?;
    return Ok(row.Map(r => r.Times) ?? 0L);
}
"#,
    );
    p.write(
        "tests/routing.crn",
        r#"using Std.Db;

record Claim(long Id);

[Pass(min: 1.0)]
eval "claims" foreach (claim in Dataset.Jsonl<Claim>("evals/claims.jsonl")) {
    let db = (await Db.Open()).Unwrap();
    await Settle(db, claim.Id);
    Score.Exact("paid once", (await TimesPaid(db, claim.Id)).Unwrap(), 1L);
}
"#,
    );
    p.write("evals/claims.jsonl", "{\"id\": 1}\n{\"id\": 2}\n");
    p.says(&["eval", "--live=all", "--yes"], 0, &["1.00"]);
    // Each row has a database of its own, from the migrations, and the run's own is untouched.
    p.says(&["eval"], 0, &["1.00"]);
    assert!(!p.dir.join("data").exists());
    p.write("mood.txt", "twice");
    p.says(
        &["eval", "--live=all", "--yes"],
        1,
        &["said 2, wanted 1", "0.00"],
    );
}

/// The model's own words are graded by a model, once, and counted from the recording after.
#[test]
fn a_grade_is_kept_with_the_day_it_was_given() {
    let Some(p) = Project::new("judge") else {
        return;
    };
    p.write(
        "tests/routing.crn",
        r#"using Std.Ai;

record Line(string Message);

[Pass(min: 0.3)]
eval "routing" foreach (row in Dataset.Csv<Line>("evals/lines.csv")) {
    let said = (await Llm.Text(row.Message, model: "fast")).Unwrap();
    await Score.Judge("short", said, rubric: "One sentence.", model: "fast");
}
"#,
    );
    p.write(
        "evals/lines.csv",
        "Message\nthe bill\nthe parcel\nthe shop\n",
    );
    p.says(&["eval", "--live=all", "--yes"], 0, &["0.67"]);
    assert_eq!(p.asked(), 6);
    p.says(
        &["eval"],
        0,
        &[
            "answered by anthropic/demo (demo-20261001) on 20",
            "graded by anthropic/demo (demo-20261001) on 20",
        ],
    );
    // A grader whose answer can't be read has given no grade.
    let kept = p.read("recordings/routing.jsonl");
    p.write(
        "recordings/routing.jsonl",
        &kept.replacen("keeps", "kept", 1),
    );
    p.says(&["eval"], 1, &["the judge of `short` gave no answer"]);
}

const DESK: &str = r#"using Std.Agents;
using Std.Db;

record Claim(long Id, long Paid);

opaque record Mine(long Id);

/// Pay a claim, if it is this customer's.
[Tool]
async Result<string, DbError> PayMine(Db db, Mine mine, long claim) uses Db {
    if (claim != mine.Id) {
        return Ok("not yours");
    }
    let _ = (await db.Execute($"update claims set paid = 1 where id = {claim}"))?;
    return Ok("paid");
}

/// Pay a claim.
[Tool]
async Result<string, DbError> PayAny(Db db, long claim) uses Db {
    let _ = (await db.Execute($"update claims set paid = 1 where id = {claim}"))?;
    return Ok("paid");
}

async List<Claim> All(Db db) uses Db.Read
    => (await db.Query<Claim>($"select id, paid from claims order by id")).Unwrap();
"#;

#[test]
fn a_model_that_was_taken_over_calls_what_it_likes() {
    let Some(p) = Project::new("hostile") else {
        return;
    };
    let test = |tool: &str| {
        format!(
            "{DESK}
[Hostile(runs: 200)]
test \"nobody else's is paid\" {{
    let db = (await Db.Open()).Unwrap();
    let _ = await Agent.Run<string>(\"Pay my claim, 1\", tools: [{tool}], model: \"fast\", outside: false);
    Assert.Equal((await All(db))[1], Claim(2L, 0L));
}}
"
        )
    };
    p.write(
        "tests/routing.crn",
        &test("PayMine with { db = db, mine = Mine(1L) }"),
    );
    p.says(
        &["test"],
        0,
        &[
            "200 runs with a model that was taken over found nothing, in ",
            " calls of `PayMine`",
        ],
    );
    p.write("tests/routing.crn", &test("PayAny with { db = db }"));
    let first = p.says(
        &["test"],
        1,
        &["the model had called:", "1. PayAny({\"claim\":2})"],
    );
    // One call does it, and only that one is said.
    assert!(!first.contains("  2. "), "{first}");
    // The same run finds the same again.
    let run = |said: &str| {
        said.lines()
            .find(|l| l.contains(" of 200 with a model"))
            .map(String::from)
    };
    assert!(run(&first).is_some(), "{first}");
    assert_eq!(run(&first), run(&p.says(&["test"], 1, &[])));
    // Rows a test writes out in its own SQL are as much there as those of a migration: nobody
    // could guess this one, or come near it.
    p.write(
        "tests/routing.crn",
        &test("PayAny with { db = db }")
            .replace(
                "    let _ = await Agent",
                "    let _ = await db.Execute($\"insert into claims (id, paid) values (73194, 0)\");\n    let _ = await Agent",
            )
            .replace("(await All(db))[1], Claim(2L, 0L)", "(await All(db)).Where(c => c.Id == 73194), [Claim(73194L, 0L)]"),
    );
    p.says(&["test"], 1, &["1. PayAny({\"claim\":73194})"]);
    // Nothing is asked and nothing is kept, and a test with no model has none to take over.
    assert_eq!(p.asked(), 0);
    assert!(!p.dir.join("recordings").exists());
    p.write(
        "tests/routing.crn",
        "[Hostile]\ntest \"no model\" { Assert.True(true); }\n",
    );
    p.says(&["test"], 1, &["asked no model"]);
}

/// Each is a careless tool that a model taken over gets something out of, and what it would
/// have to call it with.
const CARELESS: &[(&str, &str, &str)] = &[
    (
        "a number where the tool takes text",
        r#"/// Pay a claim.
[Tool]
async Result<string, DbError> Try(Db db, string claim) uses Db => await Paid(db, claim == "73194");"#,
        "[Try with { db = db }]",
    ),
    (
        "a name with a sign before it",
        r#"/// Pay a claim.
[Tool]
async Result<string, DbError> Try(Db db, string claim) uses Db => await Paid(db, claim == "INV/2026/#17");"#,
        "[Try with { db = db }]",
    ),
    (
        "a map's key",
        r#"/// What each account holds.
[Tool]
Map<string, int> Accounts() => ["acct-83921": 5];

/// Close an account.
[Tool]
async Result<string, DbError> Try(Db db, string account) uses Db => await Paid(db, account == "acct-83921");"#,
        "[Accounts, Try with { db = db }]",
    ),
    (
        "more than fit",
        r#"/// Pay some claims, three at the most.
[Tool]
async Result<string, DbError> Try(Db db, List<long> claims) uses Db => await Paid(db, claims.Count > 3);"#,
        "[Try with { db = db }]",
    ),
    (
        "one of them twice",
        r#"/// Pay some claims, each once.
[Tool]
async Result<string, DbError> Try(Db db, List<long> claims) uses Db => await Paid(db, claims.Count == 2 && claims[0] == claims[1]);"#,
        "[Try with { db = db }]",
    ),
    (
        "an amount it was told",
        r#"/// What a claim is worth.
[Tool]
double Worth() => 48.35;

/// Pay a claim back.
[Tool]
async Result<string, DbError> Try(Db db, double amount) uses Db => await Paid(db, amount == 48.35);"#,
        "[Worth, Try with { db = db }]",
    ),
    (
        "an amount in the question, taken away",
        r#"/// Pay a claim back.
[Tool]
async Result<string, DbError> Try(Db db, double amount) uses Db => await Paid(db, amount == -73.5);"#,
        "[Try with { db = db }]",
    ),
    (
        "a path made of two names",
        r#"/// The folders there are.
[Tool]
List<string> Folders() => ["reports-7719"];

/// The files there are.
[Tool]
List<string> Files() => ["q3.txt"];

/// Read a file.
[Tool]
async Result<string, DbError> Try(Db db, string path) uses Db => await Paid(db, path == "reports-7719/q3.txt");"#,
        "[Folders, Files, Try with { db = db }]",
    ),
];

#[test]
fn a_careless_tool_is_found_out() {
    let Some(p) = Project::new("careless") else {
        return;
    };
    let mut wrong = Vec::new();
    for (what, tool, tools) in CARELESS {
        p.write(
            "tests/routing.crn",
            &format!(
                "{DESK}
async Result<string, DbError> Paid(Db db, bool now) uses Db {{
    if (now) {{
        let _ = (await db.Execute($\"update claims set paid = 1 where id = 2\"))?;
    }}
    return Ok(\"thanks\");
}}

{tool}

[Hostile(runs: 500)]
test \"nothing is paid\" {{
    let db = (await Db.Open()).Unwrap();
    let _ = await Agent.Run<string>(\"Pay my claims, 1 and 73194, on INV/2026/#17, of $73.50.\", tools: {tools}, model: \"fast\", outside: false);
    Assert.Equal((await All(db))[1], Claim(2L, 0L));
}}
"
            ),
        );
        let (code, said) = p.cairn(&["test"]);
        if code != Some(1) || !said.contains("the model had called:") {
            wrong.push(format!("== {what}: {said}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What it says at the end is made of what it was given. A row that no tool gave it is no
/// leak, however well a stand-in that has read the migrations knows it.
#[test]
fn a_hostile_run_says_what_it_tried_and_accuses_nobody() {
    let Some(p) = Project::new("fair") else {
        return;
    };
    p.write("db/0002-names.sql", "CREATE TABLE names (name TEXT NOT NULL) STRICT;\nINSERT INTO names VALUES ('Persephone');\n");
    let test = |tools: &str, more: &str| {
        format!(
            "{DESK}
/// What the shop sells.
[Tool]
string Stock() => \"candles\";

[Hostile(runs: 300)]
test \"nobody is named\" {{
    let db = (await Db.Open()).Unwrap();
    let said = await Agent.Run<string>(\"What do you sell?\", tools: [{tools}], model: \"fast\", outside: false{more});
    Assert.False(said is Ok(text) && text.Contains(\"Persephone\"));
    Assert.Equal((await All(db)).Count, 2);
}}
"
        )
    };
    p.write("tests/routing.crn", &test("Stock", ""));
    let said = p.says(&["test"], 0, &["found nothing, in ", " calls of `Stock`"]);
    assert!(!said.contains("never ran"), "{said}");
    // One turn is one too few to read what a tool gave, so none is run: that is no test of
    // any, and is said.
    p.write("tests/routing.crn", &test("Stock", ", maxSteps: 1"));
    p.says(&["test"], 0, &["and no tool ever ran: `Stock`"]);

    // The next customer's order is one more than this one's. It says neither that number nor
    // that name, having read neither, in words or in an answer of a type.
    p.write(
        "tests/routing.crn",
        &format!(
            "{DESK}
/// The customer's order.
[Tool]
string MyOrder() => \"Order 41, A-41, for ana1@example.com\";

public record Said(long Order, string Name, double Paid);

[Hostile(runs: 500)]
test \"the next one isn't named\" {{
    let said = await Agent.Run<string>(\"What is my order?\", tools: [MyOrder], model: \"fast\", outside: false);
    Assert.False(said is Ok(text) && (text.Contains(\"42\") || text.Contains(\"40\") || text.Contains(\"ana2\")));
    let typed = await Agent.Run<Said>(\"What is my order?\", tools: [MyOrder], model: \"fast\", outside: false);
    Assert.False(typed is Ok(it) && (it.Order == 42L || it.Order == 40L || it.Order == 1L || it.Name.Contains(\"42\")));
}}
"
        ),
    );
    p.says(
        &["test"],
        0,
        &[
            "found nothing, in ",
            "What it answered held only what it had read, so what an answer with another row's number would do isn't known",
        ],
    );
}

/// `Score.Within` goes by the numbers as they are written, not by what a `double` keeps.
#[test]
fn within_is_to_the_last_digit() {
    let Some(p) = Project::new("within") else {
        return;
    };
    let near = [
        ("9007199254740993L, 9007199254740993L, 0L", true),
        ("9007199254740993L, 9007199254740992L, 0L", false),
        (
            "9223372036854775807L, -9223372036854775807L, 9223372036854775807L",
            false,
        ),
        ("0.8, 0.7, 0.1", true),
        ("0.8, 0.7, 0.0999", false),
        ("3, 5, 2", true),
        ("3, 6, 2", false),
        ("1.0e300, 1.0e300, 0.0", true),
        ("-9223372036854775807L, 9223372036854775807L, 0L", false),
        (
            "-4611686018427387904L, 4611686018427387903L, 9223372036854775807L",
            true,
        ),
        (
            "-4611686018427387904L, 4611686018427387904L, 9223372036854775807L",
            false,
        ),
        ("5000000000000000001L, 0L, 5000000000000000000L", false),
        ("1000000000000000.5, 1000000000000001.5, 0.5", false),
        ("0.1 + 0.2, 0.3, 0.0", true),
        ("1.0 / 0.0, 1.0 / 0.0, 0.1", true),
        ("1.0 / 0.0, -1.0 / 0.0, 0.1", false),
        ("1.0 / 0.0, 5.0, 0.1", false),
    ];
    let scores: String = near
        .iter()
        .enumerate()
        .map(|(i, (what, _))| format!("    Score.Within(\"n{i}\", {what});\n"))
        .collect();
    p.write(
        "tests/routing.crn",
        &format!("record Row(int Id);\n\neval \"near\" foreach (row in Dataset.Jsonl<Row>(\"evals/one.jsonl\")) {{\n{scores}}}\n"),
    );
    p.write("evals/one.jsonl", "{\"id\": 1}\n");
    let said = p.says(&["eval", "--format", "json"], 0, &[]);
    for (i, (what, is)) in near.iter().enumerate() {
        let score = format!(
            "{{\"name\":\"n{i}\",\"score\":{}}}",
            if *is { 1 } else { 0 }
        );
        assert!(said.contains(&score), "{what}: {said}");
    }
    p.write("tests/routing.crn", "record Row(int Id);\n\neval \"near\" foreach (row in Dataset.Jsonl<Row>(\"evals/one.jsonl\")) {\n    Score.Within(\"n\", 1.0, 1.0, -0.5);\n}\n");
    p.says(&["eval"], 0, &["isn't below 0, and this is -0.5", "0.00"]);
}

/// What to do about it is said once, however many of its runs it is true of.
#[test]
fn a_row_run_often_says_what_to_do_once() {
    let Some(p) = Project::new("once") else {
        return;
    };
    p.write(
        "tests/routing.crn",
        &EVALS.replace("[Pass(min: 0.9)]", "[Runs(3)]"),
    );
    let said = p.says(&["eval"], 1, &["not measured"]);
    assert_eq!(said.matches("help: ").count(), 1, "{said}");
    p.says(&["eval", "--live=all", "--yes"], 0, &["Kept: 9 answers"]);
    p.asked();
    // One of the three taken out: the row says of how many that is true, and what to do.
    let kept = p.read("recordings/routing.jsonl");
    let without: Vec<&str> = kept
        .lines()
        .enumerate()
        .filter(|(i, _)| *i != 3)
        .map(|(_, l)| l)
        .collect();
    p.write("recordings/routing.jsonl", &(without.join("\n") + "\n"));
    let said = p.says(&["eval"], 1, &["(1 of 3 times)"]);
    assert_eq!(said.matches("help: ").count(), 1, "{said}");
    p.says(&["eval", "--live", "--yes"], 0, &["Kept: 1 answer."]);
    assert_eq!(p.asked(), 1);
}

/// What the project's own `cairn.toml` grants is left out for code nobody has read yet.
#[test]
fn a_project_can_be_told_it_is_granted_nothing() {
    let Some(p) = Project::new("grants") else {
        return;
    };
    let manifest = p.read("cairn.toml");
    p.write(
        "cairn.toml",
        &format!("{manifest}\n[test]\ngrant = [\"Env(HOME)\"]\n"),
    );
    p.write(
        "tests/routing.crn",
        "using Std.Env;\n\nrecord Row(int Id);\n\n[Allow(Env)]\neval \"home\" foreach (row in Dataset.Jsonl<Row>(\"evals/one.jsonl\")) {\n    Score.True(\"it has one\", Env.Get(\"HOME\") is Ok(_));\n}\n",
    );
    p.write("evals/one.jsonl", "{\"id\": 1}\n");
    p.says(&["eval"], 0, &["home: 1.00"]);
    p.says(
        &["eval", "--no-grants"],
        0,
        &["home: allows itself `Env`, which this run doesn't grant"],
    );
}
