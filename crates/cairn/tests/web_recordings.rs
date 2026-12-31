//! A test's web requests, answered from its recording (decision 0152), against a stand-in for
//! a service on this machine. Needs Node.js 24 or later; without it these tests say so and
//! pass.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

const KEY: &str = "sk_demo_not_a_real_key_0123456789";

/// Answers by the path, and keeps a list of what it was sent.
const SERVICE: &str = r#"
const { appendFileSync } = require("node:fs");
let n = 0;
const server = require("node:http").createServer(async (q, r) => {
  let text = "";
  for await (const part of q) text += part;
  appendFileSync(process.argv[1], `${q.method} ${q.url} ${q.headers.authorization ?? "-"} ${text}\n`);
  const json = (value, status = 200, more = {}) => r.writeHead(status, { "content-type": "application/json", ...more }).end(JSON.stringify(value));
  if (q.url === "/old") return r.writeHead(302, { location: "/orders/7" }).end();
  if (q.url === "/away") return r.writeHead(302, { location: "http://elsewhere.invalid/x" }).end();
  if (q.url === "/busy") return r.writeHead(503).end("busy");
  if (q.url === "/echo") return json({ id: 1, total: 2, said: q.headers.authorization });
  if (q.url === "/login") return json({ id: 1, total: 2, access_token: "abcdefghijkl" });
  if (q.url === "/bytes") return r.writeHead(200).end(Buffer.from([0, 255, 254, 1]));
  if (q.url === "/slow") await new Promise((ok) => setTimeout(ok, 300));
  json({ id: 7, total: 1250 + n++ }, 200, { "set-cookie": "a=b" });
});
server.listen(0, "127.0.0.1", () => console.log(server.address().port));
process.stdin.resume().on("end", () => process.exit());
"#;

const MAIN: &str = r#"using Std.Http;
using Std.Env;
using Std.Time;

public record Order(int Id, int Total);

public async Result<int, HttpError> TotalOf(string path) uses Net {
    let r = await Http.Get("AT" + path)?;
    if (r.StatusCode != 200) { return Ok(0 - r.StatusCode); }
    return Ok((r.Json<Order>()?).Total);
}

public async Result<int, HttpError> Buy(int id, string note = "") uses Net {
    let r = await Http.Post("AT/orders", Body.Json(Order(id, 1)), headers: ["x-note": note])?;
    return Ok((r.Json<Order>()?).Total);
}

public async Result<int, HttpError> WithKey(string path) uses Net, Env {
    let key = Env.Secret("SHOP_KEY").Unwrap();
    let r = await Http.Get("AT" + path, auth: Auth.Bearer(key))?;
    return Ok((r.Json<Order>()?).Total);
}

public async Result<int, HttpError> Hasty() uses Net {
    let r = await Http.Get("AT/slow", timeout: Duration.Milliseconds(1L))?;
    return Ok((r.Json<Order>()?).Total);
}

public async Result<int, HttpError> Size() uses Net {
    let r = await Http.Get("AT/bytes")?;
    using let bytes = r.Bytes();
    return Ok(bytes.Count);
}
"#;

/// A project with a stand-in for the service it calls.
struct Shop {
    dir: PathBuf,
    service: Child,
    at: String,
}

impl Shop {
    fn new(name: &str) -> Option<Shop> {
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
        let dir = std::env::temp_dir().join(format!("cairn-web-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("tests")).unwrap();
        std::fs::create_dir_all(dir.join("recordings")).unwrap();
        let mut service = Command::new(node)
            .arg("-e")
            .arg(SERVICE)
            .arg(dir.join("sent.txt"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut port = String::new();
        BufReader::new(service.stdout.as_mut().unwrap())
            .read_line(&mut port)
            .unwrap();
        let at = format!("127.0.0.1:{}", port.trim());
        let shop = Shop { dir, service, at };
        shop.manifest(&shop.at);
        shop.write("src/shop.crn", &MAIN.replace("AT", &shop.url("")));
        Some(shop)
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.at)
    }

    /// `cairn.toml`, with the host a run of the program may reach.
    fn manifest(&self, host: &str) {
        self.write(
            "cairn.toml",
            &format!("[package]\nname = \"shop\"\nversion = \"0.1.0\"\n\n[run]\ngrant = [\"Net({host})\"]\n\n[run.secrets]\nSHOP_KEY = \"{}\"\n", self.at),
        );
    }

    fn write(&self, path: &str, text: &str) {
        std::fs::write(self.dir.join(path), text).unwrap();
    }

    fn recording(&self) -> String {
        std::fs::read_to_string(self.dir.join("recordings/a.jsonl")).unwrap_or_default()
    }

    /// `recordings/a.jsonl`, written by hand: `AT` is where the service is.
    fn by_hand(&self, lines: &[&str]) {
        self.write(
            "recordings/a.jsonl",
            &(lines.join("\n").replace("AT", &self.url("")) + "\n"),
        );
    }

    /// `tests/a.crn`: each a name and what it asserts, with the recording.
    fn tests(&self, tests: &[(&str, &str)]) {
        let mut text = String::from("using Std.Http;\n");
        for (name, body) in tests {
            text.push_str(&format!(
                "\n[Replay(\"recordings/a.jsonl\")]\ntest \"{name}\" {{\n    {body}\n}}\n"
            ));
        }
        self.write("tests/a.crn", &text);
    }

    /// `cairn test` with these. The key is there only where something is recorded.
    fn test(&self, args: &[&str]) -> (bool, String) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cairn"));
        command
            .arg("test")
            .args(args)
            .current_dir(&self.dir)
            .env_remove("SHOP_KEY");
        if args.iter().any(|a| a.starts_with("--record")) {
            command.env("SHOP_KEY", KEY);
        }
        let out = command.output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
        assert!(!said.contains(KEY), "{said}");
        assert!(!self.recording().contains(KEY), "{}", self.recording());
        (out.status.success(), said.into_owned())
    }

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

    /// What the service was sent since this was last called.
    fn sent(&self) -> Vec<String> {
        let file = self.dir.join("sent.txt");
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        std::fs::remove_file(file).ok();
        text.lines().map(|l| l.trim_end().to_string()).collect()
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        self.service.kill().ok();
        self.service.wait().ok();
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

const READS: (&str, &str) = (
    "reads",
    "Assert.Equal((await TotalOf(\"/orders/7\")).Unwrap(), 1250);",
);

#[test]
fn an_answer_is_kept_and_given_back_with_nothing_sent() {
    let Some(shop) = Shop::new("record") else {
        return;
    };
    shop.tests(&[
        READS,
        (
            "moved",
            "Assert.Equal((await TotalOf(\"/old\")).Unwrap(), 1250);",
        ),
        ("buys", "Assert.Equal((await Buy(3)).Unwrap(), 1251);"),
        ("bytes", "Assert.Equal((await Size()).Unwrap(), 4);"),
    ]);
    shop.fails(
        &[],
        &["recordings/a.jsonl isn't there yet, and a request is sent: `GET http://127.0.0.1:"],
    );
    assert!(shop.sent().is_empty());

    let said = shop.passes(&["--record"]);
    let does = format!("Recording 4 tests, which send requests to `{}`.", shop.at);
    assert!(said.contains(&does), "{said}");
    assert!(said.contains("Recorded 4 answers"), "{said}");
    assert_eq!(
        shop.sent(),
        [
            "GET /orders/7 -",
            "GET /old -",
            "POST /orders - {\"id\":3,\"total\":1}",
            "GET /bytes -"
        ]
    );
    let kept = shop.recording();
    assert!(kept.starts_with("{\"cairn\":\"recording\",\"version\":3}\n"));
    assert!(kept.contains("\"sent\":{\"id\":3,\"total\":1}"), "{kept}");
    assert!(
        kept.contains("\"body\":{\"base64\":\"AP/+AQ==\"}"),
        "{kept}"
    );
    assert!(!kept.contains("set-cookie"), "{kept}");

    shop.passes(&[]);
    assert!(shop.sent().is_empty());
    let said = shop.passes(&["--record"]);
    assert!(said.contains("Nothing to record"), "{said}");
    assert!(shop.sent().is_empty());
    assert_eq!(shop.recording(), kept);
}

#[test]
fn a_request_that_changed_is_another_request() {
    let Some(shop) = Shop::new("changed") else {
        return;
    };
    let buys = |call: &str| {
        let body = format!("Assert.Equal((await {call}).Unwrap(), 1250);");
        shop.tests(&[("buys", &body)]);
    };
    buys("Buy(3, note: \"a\")");
    shop.passes(&["--record"]);
    shop.passes(&[]);
    buys("Buy(4, note: \"a\")");
    shop.fails(&[], &["is to another request: what was sent changed since"]);
    buys("Buy(3, note: \"b\")");
    shop.fails(&[], &["is to another request: its headers changed since"]);
    // A line of a person's asks only for what it says.
    shop.by_hand(&["{\"request\":\"POST AT/orders\",\"body\":{\"id\":1,\"total\":1250}}"]);
    shop.passes(&[]);
}

#[test]
fn what_goes_wrong_is_written_by_hand() {
    let Some(shop) = Shop::new("wrong") else {
        return;
    };
    shop.tests(&[
        ("late", "Assert.True(await TotalOf(\"/late\") is Err(HttpError.TimedOut(_)));"),
        ("gone", "Assert.True(await TotalOf(\"/gone\") is Err(HttpError.Unreachable(_)));"),
        ("cut", "Assert.True(await TotalOf(\"/cut\") is Err(HttpError.Unreachable(_)));"),
        (
            "busy, then not",
            "Assert.Equal((await TotalOf(\"/busy\")).Unwrap(), -503);\n    Assert.Equal((await TotalOf(\"/busy\")).Unwrap(), 3);",
        ),
    ]);
    let lines = [
        "{\"request\":\"GET AT/late\",\"error\":{\"kind\":\"TimedOut\"}}",
        "{\"request\":\"GET AT/gone\",\"error\":{\"kind\":\"Unreachable\",\"why\":\"no such host\"}}",
        "{\"request\":\"GET AT/cut\",\"body\":\"{\\\"id\\\":1,\",\"cut\":true}",
        "{\"request\":\"GET AT/busy\",\"status\":503}",
        "{\"request\":\"GET AT/busy\",\"body\":{\"id\":1,\"total\":3}}",
    ];
    shop.by_hand(&lines);
    let before = shop.recording();
    shop.passes(&[]);
    // They are a person's: asking for everything again asks for none of them.
    shop.passes(&["--record=all"]);
    assert!(shop.sent().is_empty());
    assert_eq!(shop.recording(), before);
}

#[test]
fn a_line_that_is_wrong_is_said_and_ends_the_test_at_once() {
    let Some(shop) = Shop::new("lines") else {
        return;
    };
    shop.tests(&[READS]);
    for (line, why) in [
        (
            "{\"request\":\"/orders/7\",\"status\":200}",
            "a method and a whole address",
        ),
        ("{\"request\":\"GET AT/orders/7\"}", "says what came of it"),
        (
            "{\"request\":\"GET AT/orders/7\",\"status\":99}",
            "from 200 to 599",
        ),
        (
            "{\"request\":\"GET AT/orders/7\",\"body\":1,\"cutt\":true}",
            "has no `cutt`",
        ),
        (
            "{\"request\":\"GET AT/orders/7\",\"prompt\":\"a\",\"body\":1}",
            "has no `prompt`",
        ),
        (
            "{\"request\":\"GET AT/orders/7\",\"error\":{\"kind\":\"Odd\"}}",
            "`error` is",
        ),
        (
            "{\"request\":\"GET AT/orders/7\",\"with\":{\"a\":1},\"status\":200}",
            "an object of texts",
        ),
        (
            "{\"request\":\"GET AT/orders/7\",\"headers\":{\"a b\":\"c\"},\"status\":200}",
            "HTTP doesn't allow",
        ),
    ] {
        shop.by_hand(&[line]);
        // A request's time limit is half a minute, and a test that ended waits for none: one
        // that did would be over this.
        shop.fails(&["--timeout", "20"], &["recordings/a.jsonl:1: ", why]);
    }
    assert!(shop.sent().is_empty());
}

#[test]
fn a_recording_is_sent_only_where_a_run_may_go() {
    let Some(shop) = Shop::new("hosts") else {
        return;
    };
    shop.tests(&[READS]);
    shop.manifest("example.invalid");
    let grant = format!("Net({})", shop.at);
    let said = shop.fails(
        &["--record"],
        &[
            "recording may send requests only where a run of the program may",
            &grant,
        ],
    );
    assert!(said.contains("no requests sent"), "{said}");
    assert!(shop.sent().is_empty() && shop.recording().is_empty());
    shop.passes(&["--record", "--grant", &grant]);
    assert_eq!(shop.sent(), ["GET /orders/7 -"]);

    // A redirect is a request of its own, and held to the same hosts.
    shop.manifest(&shop.at);
    shop.tests(&[(
        "away",
        "Assert.Equal((await TotalOf(\"/away\")).Unwrap(), 1);",
    )]);
    shop.fails(&["--record"], &["not to `elsewhere.invalid`"]);
}

#[test]
fn a_key_is_in_no_recording_and_a_test_needs_none() {
    let Some(shop) = Shop::new("keys") else {
        return;
    };
    shop.tests(&[
        (
            "echo",
            "Assert.Equal((await WithKey(\"/echo\")).Unwrap(), 2);",
        ),
        (
            "login",
            "Assert.Equal((await WithKey(\"/login\")).Unwrap(), 2);",
        ),
    ]);
    let said = shop.passes(&["--record"]);
    assert_eq!(shop.sent()[0], format!("GET /echo Bearer {KEY}"));
    let kept = shop.recording();
    assert!(
        kept.contains("\"with\":{\"authorization\":\"***\"}"),
        "{kept}"
    );
    assert!(kept.contains("\"said\":\"Bearer ***\""), "{kept}");
    // What the service gave out is no key of the project's, so it is said and not hidden.
    assert!(said.contains("has a `access_token` in it"), "{said}");
    // `test` sets no key where nothing is recorded.
    shop.passes(&[]);
}

#[test]
fn what_is_about_today_isnt_kept() {
    let Some(shop) = Shop::new("today") else {
        return;
    };
    shop.tests(&[(
        "busy",
        "Assert.Equal((await TotalOf(\"/busy\")).Unwrap(), -503);",
    )]);
    shop.fails(
        &["--record"],
        &["was answered 503", "write the line by hand"],
    );
    assert_eq!(shop.sent().len(), 1);
    assert!(shop.recording().is_empty());
}

#[test]
fn a_programs_time_limit_is_no_part_of_a_replay() {
    let Some(shop) = Shop::new("hasty") else {
        return;
    };
    shop.tests(&[("hasty", "Assert.Equal((await Hasty()).Unwrap(), 1250);")]);
    shop.passes(&["--record"]);
    shop.passes(&[]);
    assert_eq!(shop.sent().len(), 1);
}

#[test]
fn a_test_that_allows_the_network_is_given_it() {
    let Some(shop) = Shop::new("allows") else {
        return;
    };
    let test = "using Std.Http;\n\n[Allow(Net)]\ntest \"for real\" {\n    Assert.Equal((await TotalOf(\"/orders/7\")).Unwrap(), 1250);\n}\n";
    shop.write("tests/a.crn", test);
    let grant = format!("Net({})", shop.at);
    shop.passes(&["--grant", &grant]);
    assert_eq!(shop.sent(), ["GET /orders/7 -"]);
    // One that has neither is told of both.
    shop.write("tests/a.crn", &test.replace("[Allow(Net)]\n", ""));
    shop.fails(
        &[],
        &[
            "C0267",
            "[Allow(Net)]",
            "[Replay(\"recordings/name.jsonl\")]",
        ],
    );
}
