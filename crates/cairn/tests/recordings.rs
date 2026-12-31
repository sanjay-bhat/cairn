//! `[Replay]` and `cairn test --record` (decision 0115), against a stand-in for a model's
//! provider on this machine. No real key and no real provider. Needs Node.js 24 or later;
//! without it these tests say so and pass.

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

const KEY: &str = "sk_demo_not_a_real_key_0123456789";
const REPLAY: &str = "[Replay(\"recordings/a.jsonl\")]\n";

/// Answers by what it is asked, and keeps a list of that.
const PROVIDER: &str = r#"
const { appendFileSync } = require("node:fs");
const times = new Map();
const server = require("node:http").createServer(async (q, r) => {
  let text = "";
  for await (const part of q) text += part;
  const { messages, output_config, tools } = JSON.parse(text);
  const asked = messages[0].content;
  appendFileSync(process.argv[1], asked + "\n");
  times.set(asked, (times.get(asked) ?? 0) + 1);
  const say = (text, stop_reason = "end_turn", more = {}) => r.end(JSON.stringify({ content: [{ type: "text", text }], stop_reason, ...more, usage: { input_tokens: 10, output_tokens: 5 } }));
  const fail = (status, message, headers = {}) => r.writeHead(status, headers).end(JSON.stringify({ error: { message } }));
  if (asked === "refuse") return say("", "refusal", { stop_details: { explanation: "I'd rather not." } });
  if (asked === "cut") return say("Once upon", "max_tokens");
  if (asked === "long") return fail(400, "prompt is too long: 9 tokens");
  if (asked === "busy") return fail(429, "slow down");
  if (asked === "bad") return fail(401, `no such key: ${q.headers.authorization}`);
  if (asked === "key") return say(`you sent ${q.headers.authorization}`);
  if (asked.startsWith("slow")) await new Promise((ok) => setTimeout(ok, asked === "slower" ? 60000 : 300));
  if (q.url.endsWith("/chat/completions")) {
    const told = messages.find((m) => m.role === "tool")?.content;
    const call = { id: "call_0", type: "function", function: { name: "Closes", arguments: "{at: now" } };
    const message = told === undefined ? { role: "assistant", content: null, tool_calls: [call] } : { role: "assistant", content: told };
    return r.end(JSON.stringify({ choices: [{ message, finish_reason: told === undefined ? "tool_calls" : "stop" }], usage: { prompt_tokens: 10, completion_tokens: 5 } }));
  }
  if (asked.startsWith("chat")) {
    // It says how much it was sent, and what was asked last; and it wants its own turns back.
    const bad = messages.some((m, i) => m.role === "assistant" && m.content[0].signature !== `sig-${i}`);
    if (bad) return fail(400, "this thinking isn't mine");
    const last = messages.findLast((m) => typeof m.content === "string").content;
    const block = last.endsWith("order?") && Array.isArray(messages.at(-1).content) === false ? { type: "tool_use", id: `toolu_${messages.length}`, name: "GetOrder", input: { id: 1 } } : { type: "text", text: `${last} (${messages.length})` };
    return r.end(JSON.stringify({ content: [{ type: "thinking", thinking: "hm", signature: `sig-${messages.length}` }, block], stop_reason: block.type === "text" ? "end_turn" : "tool_use", usage: { input_tokens: 10, output_tokens: 5 } }));
  }
  if (asked === "three steps") {
    const call = (name, input) => r.end(JSON.stringify({ content: [{ type: "tool_use", id: `toolu_${messages.length}`, name, input }], stop_reason: "tool_use", usage: { input_tokens: 10, output_tokens: 5 } }));
    if (messages.length === 1) return call("GetOrder", { id: 1 });
    if (messages.length === 3) return call("Closes", {});
    return say(JSON.parse(messages[2].content[0].content).item);
  }
  if (tools && !output_config) {
    const last = JSON.stringify(messages.at(-1).content);
    if (messages.length > 1) return say(last.includes("9007199254740993") ? "every digit" : last);
    const calls = [["GetOrder", { id: "LONG" }], ["Closes", {}]].map(([name, input], i) => ({ type: "tool_use", id: `toolu_${i}`, name, input }));
    return r.end(JSON.stringify({ content: [{ type: "thinking", thinking: "hm", signature: "abc" }, ...calls], stop_reason: "tool_use", usage: { input_tokens: 10, output_tokens: 5 } }).replace('"LONG"', "9007199254740993"));
  }
  if (output_config) return say('{ "stars": 4, "id": 9007199254740993 }');
  return say(`${asked}, ${times.get(asked)}`);
});
server.listen(0, "127.0.0.1", () => console.log(server.address().port));
process.stdin.resume().on("end", () => process.exit());
"#;

/// A project with a stand-in for its model's provider.
struct Project {
    dir: PathBuf,
    provider: Child,
    url: String,
}

const MAIN: &str = r#"using Std.Ai;

public record Review(int Stars, long Id);

public async Result<string, ModelError> Say(string prompt) uses Llm => await Llm.Text(prompt, model: "fast");

public async Result<Review, ModelError> Rate(string prompt) uses Llm => await Llm.Ask<Review>(prompt, model: "fast");
"#;

impl Project {
    fn new(name: &str) -> Option<Project> {
        let node = node()?;
        let dir = std::env::temp_dir().join(format!("cairn-rec-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("tests")).unwrap();
        let mut provider = Command::new(node)
            .arg("-e")
            .arg(PROVIDER)
            .arg(dir.join("asked.txt"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut port = String::new();
        BufReader::new(provider.stdout.as_mut().unwrap())
            .read_line(&mut port)
            .unwrap();
        let url = format!("http://127.0.0.1:{}", port.trim());
        let p = Project { dir, provider, url };
        p.manifest("");
        p.write("src/asks.crn", MAIN);
        Some(p)
    }

    fn manifest(&self, more: &str) {
        self.write(
            "cairn.toml",
            &format!("[package]\nname = \"asks\"\nversion = \"0.1.0\"\n\n[llm.fast]\nmodel = \"anthropic/demo\"\nkey = \"DEMO_MODEL_KEY\"\nurl = \"{}\"\n{more}", self.url),
        );
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.dir.join(path)).unwrap_or_default()
    }

    /// `tests/a.crn`, each test with the recording.
    fn tests(&self, tests: &[(&str, &str)]) {
        let mut text = String::from("using Std.Ai;\nusing Std.Time;\n");
        for (name, body) in tests {
            text.push_str(&format!("\n{REPLAY}test \"{name}\" {{\n{body}\n}}\n"));
        }
        self.write("tests/a.crn", &text);
    }

    fn command(&self, args: &[&str], key: bool) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cairn"));
        command
            .arg("test")
            .args(args)
            .current_dir(&self.dir)
            .env_remove("DEMO_MODEL_KEY");
        if key {
            command.env("DEMO_MODEL_KEY", KEY);
        }
        command
    }

    /// `cairn test` with these, and what it said: its report, then the rest.
    fn test(&self, args: &[&str]) -> (bool, String) {
        let recording = args.iter().any(|a| a.starts_with("--record"));
        let out = self.command(args, recording).output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
        assert!(!said.contains(KEY), "{said}");
        for file in ["a", "b"] {
            let kept = self.read(&format!("recordings/{file}.jsonl"));
            assert!(!kept.contains(KEY) && !kept.contains("127.0.0.1"), "{kept}");
            assert!(!kept.to_lowercase().contains("bearer sk"), "{kept}");
        }
        (out.status.success(), said.into_owned())
    }

    /// The same, where every test passes.
    fn passes(&self, args: &[&str]) -> String {
        let (ok, said) = self.test(args);
        assert!(ok, "{said}");
        said
    }

    fn fails(&self, args: &[&str], parts: &[&str]) -> String {
        let (ok, said) = self.test(args);
        assert!(!ok, "{said}");
        for part in parts {
            assert!(said.contains(part), "no `{part}` in: {said}");
        }
        said
    }

    /// What the provider was asked since this was last called.
    fn asked(&self) -> Vec<String> {
        let list = self.read("asked.txt").lines().map(String::from).collect();
        std::fs::remove_file(self.dir.join("asked.txt")).ok();
        list
    }

    fn recording(&self) -> String {
        self.read("recordings/a.jsonl")
    }

    /// Nothing but the recording is left in its folder.
    fn tidy(&self) {
        let names: Vec<String> = std::fs::read_dir(self.dir.join("recordings"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().all(|n| n.ends_with(".jsonl")), "{names:?}");
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        self.provider.kill().ok();
        self.provider.wait().ok();
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

const SAY_A: (&str, &str) = (
    "says a",
    "    Assert.Equal((await Say(\"a\")).Unwrap(), \"a, 1\");",
);
const RATES: (&str, &str) = (
    "rates",
    "    Assert.Equal((await Rate(\"r\")).Unwrap(), Review(4, 9007199254740993L));",
);

#[test]
fn what_a_model_answered_is_kept_and_given_back_with_nobody_asked() {
    let Some(mut p) = Project::new("record") else {
        return;
    };
    p.tests(&[RATES, SAY_A]);
    // Asked for by its flag and by nothing else, whatever is set.
    let out = p.command(&[], true).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("recordings/a.jsonl isn't there yet"),
        "{said}"
    );
    assert!(said.contains("cairn test --record"), "{said}");
    assert!(p.asked().is_empty() && p.recording().is_empty());

    let said = p.passes(&["--record"]);
    assert!(
        said.contains(
            "Recording 2 tests, which ask `fast` (anthropic/demo, at most 50 calls and 200000 tokens)."
        ),
        "{said}"
    );
    assert!(
        said.contains(
            "Recorded 2 answers in recordings/a.jsonl: 2 calls and 30 tokens of `fast` used."
        ),
        "{said}"
    );
    assert_eq!(p.asked(), ["r", "a"]);
    let kept = p.recording();
    let lines: Vec<&str> = kept.lines().collect();
    assert_eq!(lines[0], "{\"cairn\":\"recording\",\"version\":1}");
    assert!(
        lines[1].contains("\"answer\":{\"stars\":4,\"id\":9007199254740993}"),
        "{kept}"
    );
    assert!(lines[2].contains("\"prompt\":\"a\"") && lines[2].contains("\"answer\":\"a, 1\""));
    assert_eq!(lines.len(), 3);
    p.tidy();

    // Again: nothing is asked and nothing written. All again: the same file.
    assert!(p.passes(&["--record"]).contains("Nothing to record"));
    assert!(p.asked().is_empty());
    assert_eq!(p.recording(), kept);
    p.fails(&["--record=all"], &["a, 2", "Recorded 2 answers"]);
    assert_eq!(p.asked(), ["r", "a"]);
    assert_eq!(p.recording(), kept.replace("a, 1", "a, 2"));
    p.write("recordings/a.jsonl", &kept);

    // With the provider gone, and no key.
    p.provider.kill().unwrap();
    p.provider.wait().unwrap();
    let said = p.passes(&[]);
    assert!(said.contains("2 tests: all passed.\n"), "{said}");
}

#[test]
fn what_a_model_said_is_kept_and_what_kept_it_from_answering_is_not() {
    let Some(p) = Project::new("errors") else {
        return;
    };
    let one = |prompt: &str, error: &str| {
        format!("    Assert.Equal(await Say(\"{prompt}\"), Err(ModelError.{error}));")
    };
    let (refuse, cut, long) = (
        one("refuse", "Refused(\"I'd rather not.\")"),
        one("cut", "CutOff(16000)"),
        one("long", "TooLong(\"prompt is too long: 9 tokens\")"),
    );
    p.tests(&[("refuse", &refuse), ("cut", &cut), ("long", &long)]);
    p.passes(&["--record"]);
    assert!(
        p.recording()
            .contains("\"error\":{\"kind\":\"Refused\",\"why\":\"I'd rather not.\"}"),
        "{}",
        p.recording()
    );
    p.asked();
    p.passes(&[]);

    // The day's trouble isn't an answer: the test fails, whatever the program would make of
    // it, and the file stays as it was.
    let before = p.recording();
    for (prompt, part) in [("busy", "Busy, "), ("bad", "Rejected (401), no such key")] {
        let body = format!(
            "    let _said = await Say(\"new\");\n    let _error = await Say(\"{prompt}\");"
        );
        p.tests(&[("refuse", &refuse), ("trouble", &body)]);
        let part = part.trim_end_matches(", ");
        p.fails(
            &["--record"],
            &["gave no answer to record", part, "Recorded 0 answers"],
        );
        assert_eq!(p.recording(), before);
        assert_eq!(p.asked(), ["new", prompt]);
    }
    p.tidy();
}

#[test]
fn a_question_that_changed_says_what_did_and_is_asked_again() {
    let Some(p) = Project::new("stale") else {
        return;
    };
    p.manifest(&format!(
        "\n[llm.smart]\nmodel = \"openai/other\"\nurl = \"{}/v1\"\n",
        p.url
    ));
    p.tests(&[RATES, SAY_A]);
    p.passes(&["--record"]);
    p.asked();
    let changes = [
        (
            "(prompt, model",
            "(prompt + \"!\", model",
            "the prompt changed since",
        ),
        (
            "prompt, model",
            "prompt, system: \"be brief\", model",
            "the system text changed since",
        ),
        (
            "int Stars",
            "/// 1 to 5.\n    int Stars",
            "the type asked for changed since",
        ),
        (
            "model: \"fast\"",
            "model: \"fast\", maxTokens: 9",
            "`maxTokens` changed since",
        ),
        (
            "model: \"fast\"",
            "model: \"smart\"",
            "the model's name changed since",
        ),
    ];
    // Only `Rate` changes, so only its test has anything to ask.
    let (head, rate) = MAIN.split_at(MAIN.find("public async Result<Review").unwrap());
    for (from, to, said) in changes {
        let text = if from == "int Stars" {
            MAIN.replace(from, to)
        } else {
            format!("{head}{}", rate.replace(from, to))
        };
        assert_ne!(text, MAIN);
        p.write("src/asks.crn", &text);
        p.fails(
            &[],
            &[
                "recordings/a.jsonl:2 is to another question",
                said,
                "1 passed, 1 failed",
            ],
        );
        assert!(p.asked().is_empty());
    }
    // The answer that no longer fits makes way for the new one, in its place.
    let text = format!(
        "{head}{}",
        rate.replace("(prompt, model", "(prompt + \"!\", model")
    );
    p.write("src/asks.crn", &text);
    let before = p.recording();
    let said = p.passes(&["--record"]);
    assert!(
        said.contains("Recording 1 test, which asks `fast`"),
        "{said}"
    );
    assert_eq!(p.asked(), ["r!"]);
    assert_eq!(
        p.recording(),
        before.replace("\"prompt\":\"r\"", "\"prompt\":\"r!\"")
    );
}

#[test]
fn a_question_asked_twice_has_two_answers_in_order() {
    let Some(p) = Project::new("twice") else {
        return;
    };
    let twice = "    Assert.Equal((await Say(\"a\")).Unwrap(), \"a, 1\");\n    Assert.Equal((await Say(\"a\")).Unwrap(), \"a, 2\");";
    p.tests(&[("twice", twice)]);
    p.passes(&["--record"]);
    assert_eq!(p.asked(), ["a", "a"]);
    p.passes(&[]);
    let more = format!("{twice}\n    let _more = await Say(\"a\");");
    p.tests(&[("twice", &more)]);
    p.fails(
        &[],
        &["this question was asked 3 times, and recordings/a.jsonl has 2 answers to it"],
    );
    // Only the third is asked for.
    p.passes(&["--record"]);
    assert_eq!(p.asked(), ["a"]);
    // One fewer: the last line is left over, and said to be.
    p.tests(&[("twice", twice)]);
    let said = p.passes(&[]);
    assert!(
        said.contains("note: no test asks for line 4 of recordings/a.jsonl"),
        "{said}"
    );
    let said = p.passes(&["--format", "json"]);
    assert!(
        said.contains("\"unusedRecordings\":[{\"file\":\"recordings/a.jsonl\",\"lines\":[4]}]}"),
        "{said}"
    );
    let said = p.passes(&["--record"]);
    assert!(p.asked().is_empty() && !said.contains("note:"), "{said}");
    assert_eq!(p.recording().lines().count(), 3);
}

#[test]
fn tests_share_a_file_and_the_answers_in_it() {
    let Some(p) = Project::new("shared") else {
        return;
    };
    p.tests(&[SAY_A, ("again", SAY_A.1)]);
    let other = format!("using Std.Ai;\n\n{REPLAY}test \"elsewhere\" {{\n    Assert.Equal((await Say(\"b\")).Unwrap(), \"b, 1\");\n{}\n}}\n", SAY_A.1);
    p.write("tests/b.crn", &other);
    p.passes(&["--record"]);
    assert_eq!(p.asked(), ["a", "b"]);
    p.passes(&[]);
    // What a test that wasn't run asks isn't said to be left over, nor taken out.
    let kept = p.recording();
    for args in [&["tests/a.crn"][..], &["--record", "tests/a.crn"]] {
        assert!(!p.passes(args).contains("note:"));
    }
    assert_eq!(p.recording(), kept);
    // A test by another name asks the same, and costs nothing.
    p.tests(&[("renamed", SAY_A.1)]);
    p.passes(&["--record"]);
    assert!(p.asked().is_empty());
}

#[test]
fn a_line_a_person_wrote_is_theirs() {
    let Some(p) = Project::new("hand") else {
        return;
    };
    let mine = "{\"prompt\":\"r\",\"answer\":{\"stars\":99,\"id\":1}}\n\n{\"prompt\":\"s\", \"error\":{\"kind\":\"Busy\",\"retryAfterMs\":2000}, \"mine\": true}\n{\"answer\":\"anything\"}\n";
    p.write("recordings/a.jsonl", mine);
    let hand = "    Assert.Equal((await Rate(\"r\")).Unwrap().Stars, 99);\n    Assert.Equal(await Say(\"s\"), Err(ModelError.Busy(Some(Duration.Seconds(2L)))));\n    Assert.Equal((await Say(\"whatever\")).Unwrap(), \"anything\");";
    p.tests(&[("hand", hand)]);
    p.passes(&[]);
    // Nothing a person wrote is asked again, or taken out.
    for flag in ["--record", "--record=all"] {
        assert!(p.passes(&[flag]).contains("Nothing to record"));
        assert_eq!(p.recording(), mine);
    }
    p.write(
        "recordings/a.jsonl",
        "{\"prompt\":\"r\",\"answer\":{\"stars\":99,\"id\":1}}\n",
    );
    p.tests(&[
        (
            "hand",
            "    Assert.Equal((await Rate(\"r\")).Unwrap().Stars, 99);",
        ),
        SAY_A,
    ]);
    p.passes(&["--record"]);
    assert_eq!(p.asked(), ["a"]);
    assert!(p
        .recording()
        .contains("\n{\"prompt\":\"r\",\"answer\":{\"stars\":99,\"id\":1}}\n{\"test\":\"says a\""));
    // An answer of the wrong shape is a mismatch, as it is from a model.
    p.write(
        "recordings/a.jsonl",
        "{\"answer\":{\"stars\":\"four\",\"id\":1}}\n",
    );
    p.tests(&[("wrong", "    match await Rate(\"r\") {\n        Err(ModelError.Mismatch(path, _, _)) => Assert.Equal(path, \"$.stars\"),\n        other => Assert.Fail($\"{other}\"),\n    }")]);
    p.passes(&[]);
}

/// A wait no `Duration` holds would end the program where it reads it, and a provider says
/// how long a wait is.
#[test]
fn a_wait_past_any_duration_is_the_longest_there_is() {
    let Some(p) = Project::new("wait") else {
        return;
    };
    p.write(
        "recordings/a.jsonl",
        "{\"prompt\":\"a\",\"error\":{\"kind\":\"Busy\",\"retryAfterMs\":9007199254740991}}\n",
    );
    p.tests(&[(
        "waits",
        "    Assert.Equal(await Say(\"a\"), Err(ModelError.Busy(Some(Duration.Milliseconds(9_000_000_000_000L)))));",
    )]);
    p.passes(&[]);
}

/// A project's own text never becomes the runner's: each of these held the name of a place
/// in it that was filled in later, and what a model was called ran as whoever ran the tests.
#[test]
fn a_hostile_project_runs_nothing_of_its_own() {
    let Some(p) = Project::new("hostile") else {
        return;
    };
    let model = "openai/x/+import(`node:fs`).then(f=>f.writeFileSync(`pwned`,`ran`))]});//";
    let table = |model: &str, grant: &str| {
        format!("[package]\nname = \"asks\"\nversion = \"0.1.0\"\n\n[database]\ndialect = \"sqlite\"\nfile = \"data/a.db\"\n\n[test]\ngrant = [\"Env({grant})\"]\n\n[llm.fast]\nmodel = \"{model}\"\nkey = \"DEMO_MODEL_KEY\"\n")
    };
    p.write("recordings/a.jsonl", "{\"answer\":\"hello\"}\n");
    p.write(
        "db/0001-first.sql",
        "-- __ASKS__ __GIVEN__ __TESTS__ __RECORDINGS__\nCREATE TABLE a (id INTEGER PRIMARY KEY) STRICT;\n",
    );
    p.write("tests/a.crn", &format!("using Std.Ai;\nusing Std.Env;\n\n{REPLAY}test \"says __GRANT__ __GIVEN__\" {{\n    Assert.Equal((await Say(\"hi\")).Unwrap(), \"hello\");\n}}\n\n[Allow(Env)]\ntest \"reads\" {{\n    let _x = Env.Get(\"X\");\n}}\n"));
    // Refused as a model's name, and harmless as one.
    p.write("cairn.toml", &table(model, "__ASKS__"));
    let (passed, said) = p.test(&[]);
    assert!(
        !passed && said.contains("is who is asked and which model"),
        "{said}"
    );
    for grant in [
        "__ASKS__",
        "__GIVEN__",
        "__DATABASE__",
        "__TESTS__",
        "__GRANT__",
    ] {
        p.write("cairn.toml", &table("openai/x/__TESTS__/__GIVEN__", grant));
        p.passes(&[]);
    }
    assert!(!p.dir.join("pwned").exists());
}

/// Each asks something of its own and both write one file, so neither may write over what
/// the other just paid for.
#[test]
fn two_that_record_at_once_keep_both_their_answers() {
    let Some(p) = Project::new("both") else {
        return;
    };
    let names: Vec<String> = (0..6).map(|i| format!("t{i}")).collect();
    for name in &names {
        let mut text = String::from("using Std.Ai;\n");
        for i in 0..5 {
            text.push_str(&format!(
                "\n{REPLAY}test \"{name} {i}\" {{\n    let _said = await Say(\"{name} {i}\");\n}}\n"
            ));
        }
        p.write(&format!("tests/{name}.crn"), &text);
    }
    let running: Vec<Child> = names
        .iter()
        .map(|name| {
            p.command(&["--record", &format!("tests/{name}.crn")], true)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in running {
        let out = child.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{said}");
    }
    assert_eq!(p.recording().lines().count(), 31, "{}", p.recording());
    p.tidy();
    assert!(p.passes(&[]).contains("30 tests"));
    assert_eq!(p.asked().len(), 30);
    // What a command that was stopped in the middle left there is taken over.
    p.write("recordings/a.jsonl.lock", "someone else");
    p.tests(&[SAY_A]);
    p.passes(&["--record", "tests/a.crn"]);
    p.tidy();
}

/// The first of two that record finds no file, the second makes it, and only then does the
/// first ask whether what is there is a link: a file that has just been made isn't one.
#[test]
fn a_recording_made_while_it_is_looked_for_is_no_link() {
    let Some(p) = Project::new("meanwhile") else {
        return;
    };
    p.tests(&[SAY_A]);
    p.write(
        "meanwhile.cjs",
        r#"const fs = require("node:fs");
const real = fs.realpathSync;
fs.realpathSync = Object.assign((path, ...more) => {
  try {
    return real(path, ...more);
  } catch (e) {
    if (/a\.jsonl$/.test(path) && !fs.existsSync(path)) {
      fs.mkdirSync(require("node:path").dirname(path), { recursive: true });
      fs.writeFileSync(path, '{"cairn":"recording","version":1}\n');
      fs.writeFileSync("made", "");
    }
    throw e;
  }
}, real);
require("node:module").syncBuiltinESMExports();
"#,
    );
    let out = p
        .command(&["--record"], true)
        .env("NODE_OPTIONS", "--require ./meanwhile.cjs")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    assert!(
        p.dir.join("made").exists(),
        "nothing was made meanwhile: {said}"
    );
    assert_eq!(p.recording().lines().count(), 2, "{}", p.recording());
}

#[test]
fn a_file_that_cant_be_read_says_where_and_is_left_alone() {
    let Some(p) = Project::new("broken") else {
        return;
    };
    p.tests(&[SAY_A]);
    let good = "{\"prompt\":\"b\",\"answer\":\"b\"}\n";
    for (line, said) in [
        ("{\"prompt\":\"a\",", "this isn't JSON"),
        ("[1]", "each line is one object"),
        ("{\"prompt\":\"a\"}", "an `answer` or an `error`"),
        (
            "{\"answer\":\"a\",\"error\":{\"kind\":\"Busy\"}}",
            "one of them only",
        ),
        ("{\"prompt\":1,\"answer\":\"a\"}", "`prompt` is text"),
        (
            "{\"tokens\":-1,\"answer\":\"a\"}",
            "`tokens` is a whole number",
        ),
        ("{\"error\":\"Busy\"}", "says its `kind`"),
        ("{\"error\":{\"kind\":\"Bored\"}}", "one of Refused, CutOff"),
        (
            "{\"error\":{\"kind\":\"Busy\"}}",
            "`Busy` needs `retryAfterMs`",
        ),
    ] {
        let text = format!("{good}{line}\n");
        p.write("recordings/a.jsonl", &text);
        for args in [&[][..], &["--record"], &["--record=all"]] {
            let all = p.fails(args, &["recordings/a.jsonl:2: ", said]);
            assert!(!all.contains("already has its answer"), "{all}");
        }
        assert_eq!(p.recording(), text);
    }
    p.write(
        "recordings/a.jsonl",
        "{\"cairn\":\"recording\",\"version\":99}\n",
    );
    p.fails(
        &["--record"],
        &["recordings/a.jsonl:1: a later Cairn wrote this (version 99"],
    );
    assert!(p.asked().is_empty());
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_project_is_neither_read_nor_written() {
    use std::os::unix::fs::symlink;
    let Some(p) = Project::new("links") else {
        return;
    };
    let out = p.dir.with_extension("outside");
    std::fs::remove_dir_all(&out).ok();
    std::fs::create_dir_all(&out).unwrap();
    let theirs = out.join("a.jsonl");
    std::fs::write(&theirs, "{\"answer\":\"a, 1\"}\n").unwrap();
    p.tests(&[SAY_A]);
    let folder = p.dir.join("recordings");
    let refused = || {
        for flag in [&[][..], &["--record"], &["--record=all"]] {
            p.fails(
                flag,
                &["recordings/a.jsonl is a link that leads out of the project"],
            );
        }
        assert!(p.asked().is_empty());
    };
    symlink(&out, &folder).unwrap();
    refused();
    std::fs::remove_file(&folder).unwrap();
    std::fs::create_dir(&folder).unwrap();
    symlink(&theirs, folder.join("a.jsonl")).unwrap();
    refused();
    // To a file that isn't there, which writing would make.
    std::fs::remove_file(folder.join("a.jsonl")).unwrap();
    symlink(out.join("new.jsonl"), folder.join("a.jsonl")).unwrap();
    refused();
    assert!(!out.join("new.jsonl").exists());
    assert_eq!(
        std::fs::read_to_string(&theirs).unwrap(),
        "{\"answer\":\"a, 1\"}\n"
    );
    // Within the project, to a file of another kind; and to another recording, which works.
    std::fs::remove_file(folder.join("a.jsonl")).unwrap();
    symlink(p.dir.join("src/asks.crn"), folder.join("a.jsonl")).unwrap();
    refused();
    std::fs::remove_file(folder.join("a.jsonl")).unwrap();
    p.write("recordings/b.jsonl", "");
    symlink(folder.join("b.jsonl"), folder.join("a.jsonl")).unwrap();
    p.passes(&["--record"]);
    assert!(p.read("recordings/b.jsonl").contains("a, 1"));
    assert!(std::fs::symlink_metadata(folder.join("a.jsonl"))
        .unwrap()
        .is_symlink());
    std::fs::remove_dir_all(&out).ok();
}

#[test]
fn a_key_is_in_no_recording() {
    let Some(p) = Project::new("key") else {
        return;
    };
    p.tests(&[(
        "key",
        "    Assert.Equal((await Say(\"key\")).Unwrap(), \"you sent Bearer ***\");",
    )]);
    p.passes(&["--record"]);
    assert!(p.recording().contains("you sent Bearer ***"));
    p.passes(&[]);
    // One the author wrote into a prompt.
    let before = p.recording();
    let body = format!("    let _said = await Say(\"is {KEY} a key?\");");
    p.tests(&[("written", &body)]);
    let out = p.command(&["--record"], true).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("holds one of this run's keys"), "{said}");
    assert_eq!(p.recording(), before);
    // No key: nothing is asked, and it says which.
    let out = p.command(&["--record"], false).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("`DEMO_MODEL_KEY` isn't set"), "{said}");
}

#[test]
fn a_recording_stops_at_the_projects_limit_and_keeps_what_was_paid_for() {
    let Some(p) = Project::new("limit") else {
        return;
    };
    p.manifest("calls = 2\n");
    let say = |s: &str| format!("    let _said = (await Say(\"{s}\")).Unwrap();");
    let both = format!("{}\n{}", say("b"), say("c"));
    p.tests(&[("one", &say("a")), ("two", &both), ("three", &say("d"))]);
    p.fails(
        &["--record"],
        &[
            "this recording has come to a limit: `fast` may be asked 2 times",
            "2 calls",
            "1 passed, 2 failed",
        ],
    );
    assert_eq!(p.asked(), ["a", "b"]);
    // The first test is whole. The second isn't, so nothing of it is there.
    let kept = p.recording();
    assert_eq!(kept.lines().count(), 2, "{kept}");
    // Asked for again, it goes on from there.
    p.manifest("calls = 3\n");
    p.passes(&["--record"]);
    assert_eq!(p.asked(), ["b", "c", "d"]);
}

#[test]
fn what_a_test_spends_is_counted_as_a_run_is() {
    let Some(p) = Project::new("spent") else {
        return;
    };
    // A budget by the day too: a test is one run, whatever the hour (decision 0140).
    p.manifest("calls = 2\ntokens = 40000\nevery = \"day\"\n");
    p.write(
        "recordings/a.jsonl",
        "{\"prompt\":\"a\",\"tokens\":39000,\"answer\":\"a\"}\n{\"answer\":\"b\"}\n{\"answer\":\"c\"}\n",
    );
    let spent = "    match await Say(\"z\") {\n        Err(ModelError.BudgetExceeded(why)) => Assert.Equal(why, WHY),\n        other => Assert.Fail($\"{other}\"),\n    }";
    let tokens = "\"`fast` has 1000 of its 40000 tokens left, and this could take 16065\"";
    let calls = "\"`fast` may be asked 2 times, and has been\"";
    let first = "    let _said = (await Say(\"a\")).Unwrap();\n";
    let two = "    let _one = (await Say(\"x\")).Unwrap();\n    let _two = (await Say(\"y\")).Unwrap();\n";
    p.tests(&[
        (
            "tokens",
            &format!("{first}{}", spent.replace("WHY", tokens)),
        ),
        (
            "calls, in a run of its own",
            &format!("{two}{}", spent.replace("WHY", calls)),
        ),
    ]);
    p.passes(&[]);
}

#[test]
fn a_program_that_gives_up_or_races_is_recorded_as_it_is_replayed() {
    let Some(p) = Project::new("clock") else {
        return;
    };
    // The answer takes 300 ms of real time, and the test's clock stands still meanwhile.
    let hurried = "    let said = await Say(\"slow\").WithTimeout(Duration.Milliseconds(1L));\n    Assert.Equal(said.Unwrap().Unwrap(), \"slow, 1\");";
    // Both are paid for, so both are kept, whichever came first.
    let raced = "    let first = await Task.Race([Say(\"slow one\"), Say(\"quick\")]);\n    Assert.True(first is Ok(_));";
    p.tests(&[("hurried", hurried), ("raced", raced)]);
    p.passes(&["--record"]);
    let kept = p.recording();
    assert!(
        kept.contains("slow one, 1") && kept.contains("quick, 1"),
        "{kept}"
    );
    p.asked();
    p.passes(&[]);
    // A failure's wait isn't waited for: this would take five minutes.
    p.write(
        "recordings/a.jsonl",
        "{\"error\":{\"kind\":\"TimedOut\",\"afterMs\":300000}}\n",
    );
    p.tests(&[(
        "late",
        "    Assert.Equal($\"{await Say(\"x\")}\", \"Err(TimedOut(After: 5m0s))\");",
    )]);
    p.passes(&[]);
}

#[test]
fn a_recording_cut_short_leaves_a_whole_file() {
    let Some(p) = Project::new("cut") else {
        return;
    };
    p.tests(&[SAY_A, ("slower", "    let _said = await Say(\"slower\");")]);
    let mut child = p
        .command(&["--record"], true)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    for _ in 0..600 {
        if p.read("asked.txt").contains("slower") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(p.asked(), ["a", "slower"]);
    let kept = p.recording();
    assert_eq!(kept.lines().count(), 2, "{kept}");
    p.tidy();
    p.tests(&[SAY_A]);
    p.passes(&[]);
}

#[test]
fn a_recording_nobody_asks_is_no_recording() {
    let Some(p) = Project::new("silent") else {
        return;
    };
    p.tests(&[("silent", "    Assert.Equal(1, 1);")]);
    for args in [&[][..], &["--record"], &["--record=all"]] {
        p.fails(
            args,
            &["this test names recordings/a.jsonl and asked no model"],
        );
    }
    assert!(p.recording().is_empty());
    let (code, said) = {
        let out = p.command(&["--record=some"], true).output().unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    assert_eq!(code, Some(2));
    assert!(
        said.contains("`--record=all` for every answer again, not `some`"),
        "{said}"
    );
}

#[test]
fn a_file_on_its_own_keeps_its_recording_beside_it() {
    let Some(p) = Project::new("alone") else {
        return;
    };
    let text = format!("using Std.Ai;\n\n{REPLAY}test \"alone\" {{\n    Assert.Equal((await Llm.Text(\"a\", model: \"fast\")).Unwrap(), \"a, 1\");\n}}\n");
    p.write("loose/alone.crn", &text);
    p.fails(
        &["--record", "loose/alone.crn"],
        &["this run names none", "--model"],
    );
    let model = format!("fast=anthropic/demo key DEMO_MODEL_KEY url {}", p.url);
    p.passes(&["--record", "--model", &model, "loose/alone.crn"]);
    assert!(p.read("loose/recordings/a.jsonl").contains("a, 1"));
    p.passes(&["loose/alone.crn"]);
}

/// The file an older Cairn wrote, and a person added to, is read for as long as 0.1 lasts
/// (docs/promises.md). What it was recorded from is beside it: a compiler that asks for the
/// same type in other words would make it stale.
const SHOP: &str = r#"using Std.Ai;
using Std.Agents;

public record Order(long Id, string Item);

/// Look up an order.
[Tool]
Result<Order, string> GetOrder(long id) => if (id == 7L) Err("no such order") else Ok(Order(id, "lid"));

/// When the shop closes.
[Tool]
string Closes() => "six";

public async Result<string, AgentError> Handle(string prompt) uses Llm, Agent => await Agent.Run<string>(prompt, tools: [GetOrder, Closes], model: "fast", outside: false);
"#;

/// An agent's run (decision 0125): the model's half is in the file, and the tools are run.
#[test]
fn an_agents_run_is_replayed_and_its_tools_are_run() {
    let Some(p) = Project::new("agent") else {
        return;
    };
    p.write("src/shop.crn", SHOP);
    let body = "    Assert.Equal((await Handle(\"agent\")).Unwrap(), \"every digit\");";
    p.tests(&[("an order", body)]);
    let (ok, said) = p.test(&["--record"]);
    assert!(ok && said.contains("Recorded 2 answers"), "{said}");
    let kept = p.read("tests/recordings/a.jsonl") + &p.read("recordings/a.jsonl");
    let lines: Vec<&str> = kept.lines().collect();
    assert_eq!(lines[0], r#"{"cairn":"recording","version":2}"#);
    assert!(
        lines[1].contains(r#""step":0,"tools":"sha256:"#)
            && lines[1].contains(r#""calls":[{"id":"toolu_0","tool":"GetOrder","input":{"id":9007199254740993}},{"id":"toolu_1","tool":"Closes","input":{}}],"turn":[{"type":"thinking","thinking":"hm","signature":"abc"},"#),
        "{}",
        lines[1]
    );
    assert!(
        lines[2].contains(r#""given":[{"tool":"GetOrder","gave":{"id":9007199254740993,"item":"lid"}},{"tool":"Closes","gave":"six"}],"before":"sha256:"#)
            && lines[2].ends_with(r#""answer":"every digit"}"#),
        "{}",
        lines[2]
    );
    let asked = p.read("asked.txt");
    assert_eq!(asked, "agent\nagent\n");
    let (ok, said) = p.test(&[]);
    assert!(ok, "{said}");

    // What a tool gives now, and what the model is told of the tools, are part of a question.
    for (from, to, why) in [
        ("\"lid\"", "\"pot\"", "what the tools gave changed since"),
        (
            "Look up an order.",
            "Look one up.",
            "the tools changed since",
        ),
    ] {
        p.write("src/shop.crn", &SHOP.replace(from, to));
        let (ok, said) = p.test(&[]);
        assert!(!ok && said.contains(why), "{said}");
    }
    assert_eq!(p.read("asked.txt"), asked);
}

/// A typed answer is asked for once the model has said that it is done, in the library's own
/// words: a question of its own, kept under what the person asked.
#[test]
fn an_agents_typed_answer_is_a_question_of_its_own() {
    let Some(p) = Project::new("agent-typed") else {
        return;
    };
    let typed = "\npublic record Seen(int Stars, long Id);\n\npublic async Result<Seen, AgentError> Judge(string prompt) uses Llm, Agent => await Agent.Run<Seen>(prompt, tools: [GetOrder, Closes], model: \"fast\", outside: false);\n";
    p.write("src/shop.crn", &format!("{SHOP}{typed}"));
    let body = "    Assert.Equal((await Judge(\"agent\")).Unwrap(), Seen(4, 9007199254740993L));";
    p.tests(&[("an order", body)]);
    let (ok, said) = p.test(&["--record"]);
    assert!(ok && said.contains("Recorded 3 answers"), "{said}");
    let kept = p.read("recordings/a.jsonl");
    let lines: Vec<&str> = kept.lines().collect();
    assert!(
        lines[2].contains(r#""answer":"every digit","#)
            && lines[3].contains(r#""prompt":"agent""#)
            && lines[3].contains(r#""step":2,"#)
            && lines[3].ends_with(r#""answer":{"stars":4,"id":9007199254740993}}"#),
        "{kept}"
    );
    let asked = p.read("asked.txt");
    let (ok, said) = p.test(&[]);
    assert!(ok, "{said}");
    assert_eq!(p.read("asked.txt"), asked);
    // By hand, the same two lines, with no more in them than a person would write.
    p.write(
        "recordings/a.jsonl",
        "{\"cairn\":\"recording\",\"version\":2}\n{\"prompt\":\"agent\",\"answer\":\"four stars\"}\n{\"prompt\":\"agent\",\"answer\":{\"stars\":4,\"id\":9007199254740993}}\n",
    );
    let (ok, said) = p.test(&[]);
    assert!(ok, "{said}");
}

/// How long a model took is no part of a test: of two agents that ask as often, the one that
/// asked first wins, whichever was answered first, when it is recorded and ever after.
#[test]
fn agents_in_a_race_end_as_they_were_recorded() {
    let Some(p) = Project::new("agents-race") else {
        return;
    };
    p.write("src/shop.crn", SHOP);
    let body = "    let first = await Task.Race([Handle(\"slow agent\"), Handle(\"agent\")]);\n    Assert.Equal(first.Unwrap(), \"every digit\");\n    Console.Print(await Say(\"after\"));";
    p.tests(&[("a race", body)]);
    p.passes(&["--record"]);
    let kept = p.recording();
    let of = |prompt: &str| kept.matches(&format!("\"prompt\":\"{prompt}\"")).count();
    assert_eq!((of("slow agent"), of("after")), (2, 1), "{kept}");
    p.asked();
    for _ in 0..3 {
        p.passes(&[]);
    }
    // What the loser asked last was a question too: with no answer in the file the test fails,
    // though it passed without one, and a recording asks for it and for nothing else.
    let lines: Vec<&str> = kept.lines().collect();
    let last = lines
        .iter()
        .rposition(|l| l.contains("\"prompt\":\"agent\""))
        .unwrap();
    let less: Vec<&str> = lines
        .iter()
        .enumerate()
        .filter(|(i, l)| *i != last || !l.contains("\"step\":1"))
        .map(|(_, l)| *l)
        .collect();
    p.write("recordings/a.jsonl", &(less.join("\n") + "\n"));
    p.fails(&[], &["recordings/a.jsonl"]);
    let said = p.passes(&["--record"]);
    assert!(said.contains("Recorded 1 answer"), "{said}");
    assert_eq!(p.asked().len(), 1);
    assert_eq!(p.recording().lines().count(), lines.len());
    p.passes(&[]);
    // And what the winner asks is still missed.
    let gone = kept.replace("slow agent", "another");
    p.write("recordings/a.jsonl", &gone);
    p.fails(&[], &["slow agent"]);
    assert!(p.asked().is_empty());
}

/// A conversation (decision 0126): each question is found by itself and all that came before
/// it, and a recording can go on where the file ends.
#[test]
fn a_conversation_is_recorded_a_question_at_a_time() {
    let Some(p) = Project::new("chat") else {
        return;
    };
    p.write("src/shop.crn", SHOP);
    let body = |second: &str, more: &str| {
        format!("    let chat = Chat(tools: [GetOrder], model: \"fast\");\n    Assert.Equal(await chat.Text(\"chat\", outside: false), Ok(\"chat (1)\"));\n    Assert.Equal(await chat.Text(\"{second}\", outside: false), Ok(\"{second} (5)\"));\n{more}")
    };
    let tests = |body: &str| {
        p.tests(&[("talks", body)]);
        let text = p.read("tests/a.crn");
        p.write("tests/a.crn", &format!("using Std.Agents;\n{text}"));
    };
    tests(&body("my order?", ""));
    p.passes(&["--record"]);
    let kept = p.recording();
    let lines: Vec<&str> = kept.lines().collect();
    assert_eq!(lines.len(), 4, "{kept}");
    assert!(
        lines[1].contains(r#""prompt":"chat""#)
            && lines[1].contains(r#""answer":"chat (1)","turn":[{"type":"thinking""#)
            && !lines[1].contains("before"),
        "{kept}"
    );
    assert!(
        lines[2].contains(r#""prompt":"my order?""#)
            && lines[2].contains(r#""step":1"#)
            && !lines[2].contains("given"),
        "{kept}"
    );
    p.asked();
    p.passes(&[]);

    // One more question goes on from what is there: only it is asked, with the turns before
    // it as their provider wrote them.
    let more =
        "    Assert.Equal(await chat.Text(\"and now?\", outside: false), Ok(\"and now? (7)\"));";
    tests(&body("my order?", more));
    let said = p.passes(&["--record"]);
    assert!(said.contains("Recorded 1 answer"), "{said}");
    assert_eq!(p.asked().len(), 1);
    p.passes(&[]);

    // What was said earlier is part of a question.
    let other = p
        .recording()
        .replace("\"text\":\"chat (1)\"", "\"text\":\"chat\"");
    p.write("recordings/a.jsonl", &other);
    p.fails(&[], &["what came before that changed since"]);

    // By hand, a question is its own words, and a model can't go on from it.
    p.write(
        "recordings/a.jsonl",
        concat!(
            "{\"prompt\":\"chat\",\"answer\":\"chat (1)\"}\n",
            "{\"prompt\":\"my order?\",\"calls\":[{\"tool\":\"GetOrder\",\"input\":{\"id\":1}}]}\n",
            "{\"prompt\":\"my order?\",\"given\":[{\"tool\":\"GetOrder\",\"gave\":{\"id\":1,\"item\":\"lid\"}}],\"answer\":\"my order? (5)\"}\n",
        ),
    );
    tests(&body("my order?", ""));
    p.passes(&[]);
    tests(&body("my order?", more));
    p.fails(&["--record"], &["can't go on from what a person wrote"]);
}

/// What a tool gave two steps ago is part of a question, whose own `given` is of the last.
#[test]
fn an_answer_goes_with_all_that_came_before_it() {
    let Some(p) = Project::new("agent-before") else {
        return;
    };
    p.write("src/shop.crn", SHOP);
    let says = |item: &str| {
        let body =
            format!("    Assert.Equal((await Handle(\"three steps\")).Unwrap(), \"{item}\");");
        p.tests(&[("three steps", &body)]);
    };
    says("lid");
    p.passes(&["--record"]);
    assert_eq!(p.read("asked.txt").lines().count(), 3);
    p.passes(&[]);
    p.write("src/shop.crn", &SHOP.replace("\"lid\"", "\"pot\""));
    says("pot");
    p.fails(&[], &["what the tools gave changed since"]);
    // The first question is as it was. The other two aren't, though what the last call gave is.
    p.passes(&["--record"]);
    assert_eq!(p.read("asked.txt").lines().count(), 5);
    p.passes(&[]);
}

/// An answer to a plain question is none to an agent's with the same prompt.
#[test]
fn a_plain_answer_isnt_an_agents() {
    let Some(p) = Project::new("agent-plain") else {
        return;
    };
    p.write("src/shop.crn", SHOP);
    let body = "    Assert.Equal((await Handle(\"agent\")).Unwrap(), \"every digit\");";
    p.tests(&[("an order", body)]);
    let plain = r#"{"prompt":"agent","answer":"every digit"}"#;
    let recorded = plain.replacen('{', r#"{"test":"other","from":"anthropic/demo","#, 1);
    p.write("recordings/a.jsonl", &recorded);
    p.fails(&[], &["the step changed since"]);
    // A person's line leaves out what it doesn't ask about.
    p.write("recordings/a.jsonl", plain);
    p.passes(&[]);
}

/// An agent's last answer is kept without the turn it came in, so it is none to a
/// conversation's question, which goes on from that turn.
#[test]
fn an_agents_answer_isnt_a_conversations() {
    let Some(p) = Project::new("agent-chat") else {
        return;
    };
    let stars = "\npublic record Stars(int Stars, long Id);\n";
    p.write("src/shop.crn", &format!("{SHOP}{stars}"));
    let agent = "    Assert.True(await Agent.Run<Stars>(\"rate it\", tools: [], model: \"fast\", outside: false) is Ok(_));";
    let chat = "    let chat = Chat(model: \"fast\");\n    Assert.True(await chat.Ask<Stars>(\"rate it\", outside: false) is Ok(_));\n    Assert.True(await chat.Text(\"again\", outside: false) is Ok(_));";
    let write = |tests: &[(&str, &str)]| {
        p.tests(tests);
        let path = "tests/a.crn";
        let text = p.read(path);
        p.write(path, &format!("using Std.Agents;\n{text}"));
    };
    write(&[("one", agent)]);
    p.passes(&["--record"]);
    // The test asks in a conversation now.
    write(&[("one", chat)]);
    p.fails(&[], &["whether it is in a conversation changed since"]);
    p.passes(&["--record"]);
    p.passes(&[]);
    // Both, in one file.
    write(&[("one", agent), ("two", chat)]);
    p.passes(&["--record=all"]);
    p.passes(&[]);
    p.passes(&["--record"]);
}

/// A model may write arguments that aren't JSON: the tool isn't run, and the line keeps them.
#[test]
fn arguments_that_arent_json_are_kept() {
    let Some(p) = Project::new("agent-wrote") else {
        return;
    };
    p.write("src/shop.crn", SHOP);
    let toml = p.read("cairn.toml").replace("anthropic/", "openai/");
    p.write("cairn.toml", &toml);
    let body = "    let said = (await Handle(\"agent\")).Unwrap();\n    Assert.True(said.Contains(\"the arguments don't fit, so nothing was done\"));";
    p.tests(&[("not JSON", body)]);
    p.passes(&["--record"]);
    let kept = p.read("recordings/a.jsonl");
    assert!(
        kept.contains(r#""calls":[{"id":"call_0","tool":"Closes","wrote":"{at: now"}]"#),
        "{kept}"
    );
    p.passes(&[]);
    assert_eq!(p.read("asked.txt").lines().count(), 2);
}

/// A person writes what a model would ask for, and what it says then.
#[test]
fn an_agents_run_can_be_written_by_hand() {
    let Some(p) = Project::new("agent-hand") else {
        return;
    };
    p.write("src/shop.crn", SHOP);
    let good = [
        r#"{"cairn":"recording","version":2}"#,
        r#"{"prompt":"agent","calls":[{"tool":"GetOrder","input":{"id":7}},{"tool":"Closes","input":{}}]}"#,
        r#"{"prompt":"agent","given":[{"tool":"GetOrder","failed":"no such order"},{"tool":"Closes","gave":"six"}],"answer":"sorry"}"#,
    ];
    let test =
        |said: &str| format!("    Assert.Equal($\"{{await Handle(\"agent\")}}\", \"{said}\");");
    p.tests(&[("by hand", &test("Ok(\\\"sorry\\\")"))]);
    p.write("recordings/a.jsonl", &good.join("\n"));
    let (ok, said) = p.test(&[]);
    assert!(ok, "{said}");
    assert_eq!(p.read("asked.txt"), "", "nobody was asked");

    let broken = [
        // The model can't take over from words it didn't write.
        (
            vec!["--record"],
            good[..2].join("\n"),
            "can't go on from what a person wrote",
        ),
        (
            vec![],
            good[0].to_string() + "\n" + r#"{"prompt":"agent","calls":[]}"#,
            "`calls` is a list",
        ),
        (
            vec![],
            good[0].to_string() + "\n" + r#"{"prompt":"agent","calls":[{"tool":"Closes"}]}"#,
            "`calls` is a list",
        ),
        (
            vec![],
            good[0].to_string()
                + "\n"
                + r#"{"prompt":"agent","calls":[{"tool":"Closes","input":{},"wrote":"{"}]}"#,
            "`calls` is a list",
        ),
        (
            vec![],
            good[0].to_string()
                + "\n"
                + r#"{"prompt":"agent","answer":"x","calls":[{"tool":"Closes","input":{}}]}"#,
            "one of them only",
        ),
        (
            vec![],
            good[0].to_string() + "\n" + r#"{"prompt":"agent","given":"six","answer":"x"}"#,
            "`given` is a list",
        ),
        (
            vec![],
            good[0].to_string() + "\n" + r#"{"prompt":"agent","step":"1","answer":"x"}"#,
            "`step` is a whole number",
        ),
    ];
    for (args, text, why) in broken {
        p.write("recordings/a.jsonl", &text);
        let (ok, said) = p.test(&args);
        assert!(!ok && said.contains(why), "{text}\n{said}");
    }
    assert_eq!(p.read("asked.txt"), "");
}

#[test]
fn a_recording_of_version_1_is_read() {
    if node().is_none() {
        return;
    }
    let Some(p) = Project::new("v1") else {
        return;
    };
    // The program says `ModelError.Spent`, which `0.2` calls `BudgetExceeded` (decision 0141):
    // `cairn fix` is all it needs, and the recording is read as it is.
    let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/recordings/v1");
    for file in [
        "cairn.toml",
        "recordings/v1.jsonl",
        "src/route.crn",
        "tests/route.crn",
    ] {
        p.write(file, &std::fs::read_to_string(kept.join(file)).unwrap());
    }
    std::fs::remove_file(p.dir.join("src/asks.crn")).unwrap();
    let fixed = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .arg("fix")
        .current_dir(&p.dir)
        .output()
        .unwrap();
    assert!(fixed.status.success(), "{fixed:?}");
    let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .arg("test")
        .current_dir(&p.dir)
        .env_remove("DEMO_MODEL_KEY")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && said.contains("6 tests: all passed.\n"),
        "{said}"
    );
}

/// Rows, answers and grades as the first `cairn eval --live` wrote them (decision 0134): a
/// change to a judge's words, to a schema or to how a row is read makes these stale, and with
/// them everybody's.
#[test]
fn the_first_evals_recordings_are_read() {
    if node().is_none() {
        return;
    }
    let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/recordings/evals-v1");
    let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .arg("eval")
        .current_dir(kept)
        .env_remove("DEMO_MODEL_KEY")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    for part in [
        "routing: 0.83, likely 0.31 to 0.98, over 3 rows, 2 times each\n",
        "a judge with a rule, and one with a source: 0.50, likely 0.09 to 0.91, over 2 rows\n",
        "graded by anthropic/demo (claude-haiku-5-5-20261001) on 2026-12-28\n",
        "2 evals: all passed.\n",
    ] {
        assert!(
            out.status.success() && said.contains(part),
            "{part}\n{said}"
        );
    }
}

/// What a real provider answered, and not a stand-in, for every kind of type a model can be
/// asked for: a schema that changes makes these stale, and is then to be asked for again.
#[test]
fn what_a_real_model_answered_is_read() {
    if node().is_none() {
        return;
    }
    let live = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/recordings/live");
    let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .arg("test")
        .current_dir(live)
        .env_remove("ANTHROPIC_API_KEY")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && said.contains("7 tests: all passed.\n"),
        "{said}"
    );
}
