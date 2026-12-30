//! `Std.Http`'s requests (decision 0078), against a server on this machine: a response of
//! any status is `Ok`; JSON is read as a client reads it, or exactly; a request body is JSON
//! or text; redirects are followed by the loader, at most five, and a caller's
//! `Authorization` doesn't follow one to another origin; a request that takes too long, a
//! response that is too large, and a URL that isn't `http` or `https` are each their own
//! `Err`. Needs Node.js 24 or later; without it this test says so and passes.

use std::process::Command;

fn node() -> Option<String> {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let out = Command::new(&node).arg("--version").output().ok()?;
    let version = String::from_utf8_lossy(&out.stdout);
    let major: u32 = version
        .trim()
        .trim_start_matches('v')
        .split('.')
        .next()?
        .parse()
        .ok()?;
    (out.status.success() && major >= 24).then_some(node)
}

const PROGRAM: &str = r##"using Std.Http;
using Std.Time;
uses Net, Dom, Clock;

[Js("base", module: "test")]
extern string Base() uses Dom;

record Repo(string FullName, [Name("stargazers_count")] int Stars, string? Description);
record NewOrder(string Sku, int Qty);
record Echo(string Method, string Body, string ContentType, string Accept);

async void Run(string base) uses Net, Clock {
    let got = await Http.Get($"{base}/repo");
    if (got is Ok(r)) {
        Console.Print($"{r.StatusCode} {r.Ok} {r.Header("Content-Type")} {r.Header("x-missing")}");
        Console.Print(r.Json<Repo>());
        Console.Print(r.Json<Repo>(strict: true));
    }
    let posted = await Http.Post($"{base}/echo", Body.Json(NewOrder("pen", 2)), headers: ["Accept": "application/json"]);
    Console.Print(posted.Unwrap().Json<Echo>());
    let put = await Http.Put($"{base}/echo", Body.Text("plain words"));
    Console.Print(put.Unwrap().Json<Echo>());
    Console.Print((await Http.Delete($"{base}/missing")).Unwrap().StatusCode);
    Console.Print((await Http.Get($"{base}/text")).Unwrap().Text());
    Console.Print((await Http.Get($"{base}/binary")).Unwrap().Text().Length);
    // Bytes, as they came, and as text forgivingly; and not JSON (decision 0082).
    let image = (await Http.Get($"{base}/binary")).Unwrap();
    let got = image.Bytes();
    Console.Print($"{got.Count} {got[0]} {got[4]} {got[5]} {image.Text().Contains("PNG")}");
    Console.Print(image.Json<NewOrder>());
    // Bytes sent: copied when the body is made, so changing the buffer after sends nothing new.
    let blob = Bytes(4);
    blob[0] = byte(0);
    blob[1] = byte(255);
    blob[2] = byte(16);
    blob[3] = byte(128);
    let body = Body.Bytes(blob, "image/png");
    blob[0] = byte(9);
    Console.Print((await Http.Post($"{base}/bytes", body)).Unwrap().Text());
    Console.Print((await Http.Put($"{base}/bytes", Body.Bytes(blob))).Unwrap().Text());
    Console.Print((await Http.Get($"{base}/hop/2")).Unwrap().Text());
    Console.Print(await Http.Get($"{base}/hop/9"));
    Console.Print(await Http.Get($"{base}/slow", timeout: Duration.Milliseconds(50L)));
    Console.Print(await Http.Get($"{base}/huge"));
    Console.Print(await Http.Get("ftp://example.com/file"));
    Console.Print(await Http.Get("not a url"));
    Console.Print((await Http.Get($"{base}/repo")).Unwrap().Json<NewOrder>());
    Console.Print((await Http.Send(Request.Get($"{base}/text"))).Unwrap().StatusCode);
    Console.Print((await Http.Get($"{base}/auth-hop", headers: ["Authorization": "secret", "X-Api-Key": "sk-ant-SECRET", "X-Whatever-Token": "t0k", "Accept-Language": "fr"])).Unwrap().Text());
    await Streams(base);
}

// Streamed answers (decision 0083): each reading a stream of `Result`s whose failure is
// its last item.
async void Streams(string base) uses Net, Clock {
    let lines = (await Http.Stream(Request.Get($"{base}/lines"))).Unwrap();
    Console.Print($"{lines.StatusCode} {lines.Ok} {lines.Header("Content-Type")}");
    await foreach (item in lines.Lines()) {
        Console.Print(item);
    }
    let events = (await Http.Stream(Request.Get($"{base}/events"))).Unwrap();
    await foreach (item in events.Events()) {
        Console.Print(item);
    }
    let read = (await Http.Stream(Request.Get($"{base}/events"))).Unwrap();
    await foreach (item in read.Events()) {
        if (item is Ok(e)) {
            if (e.Event == "token") {
                Console.Print(e.Json<NewOrder>());
            }
        }
    }
    foreach (path in ["/cut", "/bad"]) {
        let s = (await Http.Stream(Request.Get($"{base}{path}"))).Unwrap();
        await foreach (item in s.Lines()) {
            Console.Print(item);
        }
    }
    let quiet = (await Http.Stream(Request.Get($"{base}/quiet"), idle: Duration.Milliseconds(150L))).Unwrap();
    await foreach (item in quiet.Lines()) {
        Console.Print(item);
    }
    let long = (await Http.Stream(Request.Get($"{base}/long"))).Unwrap();
    await foreach (item in long.Lines()) {
        Console.Print(if (item is Ok(line)) $"a line of {line.Length}" else $"{item}");
    }
    let image = (await Http.Stream(Request.Get($"{base}/binary"))).Unwrap();
    var bytes = 0;
    await foreach (item in image.Bytes()) {
        bytes += item.Unwrap().Count;
    }
    Console.Print($"bytes: {bytes}");
    // Read once: lines after bytes find it ended.
    var after = 0;
    await foreach (item in image.Lines()) {
        after += 1;
    }
    Console.Print($"lines after: {after}");
    let missing = (await Http.Stream(Request.Get($"{base}/missing"))).Unwrap();
    Console.Print($"{missing.StatusCode} {(await missing.Collect()).Unwrap().Text()}");
    // Leaving the loop ends the request: the server sees the connection close.
    let forever = (await Http.Stream(Request.Get($"{base}/forever"))).Unwrap();
    var n = 0;
    await foreach (item in forever.Lines()) {
        n += 1;
        if (n == 2) {
            break;
        }
    }
    await Time.Sleep(Duration.Milliseconds(300L));
    Console.Print((await Http.Get($"{base}/forever-ended")).Unwrap().Text());
    // An answer nobody starts to read is ended after `idle`.
    let unread = (await Http.Stream(Request.Get($"{base}/unread"), idle: Duration.Milliseconds(100L))).Unwrap();
    Console.Print($"unread: {unread.StatusCode}");
    await Time.Sleep(Duration.Milliseconds(400L));
    Console.Print((await Http.Get($"{base}/unread-ended")).Unwrap().Text());
}

await Run(Base());
"##;

const HOST: &str = r##"import { createServer } from "node:http";
// A redirect to another origin keeps only headers that carry no credential (the security
// audit of Phase 4, 4-5): a key in a header of the program's own naming goes no further.
const other = createServer((req, res) =>
  res.end(`other saw authorization: ${req.headers.authorization ?? "none"}, x-api-key: ${req.headers["x-api-key"] ?? "none"}, x-whatever-token: ${req.headers["x-whatever-token"] ?? "none"}, accept-language: ${req.headers["accept-language"] ?? "none"}`),
);
await new Promise((r) => other.listen(0, "127.0.0.1", r));
let foreverEnded = "still sending";
let unreadEnded = "still sending";
const server = createServer((req, res) => {
  const hop = /^\/hop\/(\d+)$/.exec(req.url);
  if (req.url === "/repo") {
    res.setHeader("content-type", "application/json");
    res.end('{"full_name": "cairn/cairn", "stargazers_count": 42, "fork": false}');
  } else if (req.url === "/echo") {
    let body = "";
    req.on("data", (d) => (body += d));
    req.on("end", () => {
      res.setHeader("content-type", "application/json");
      res.end(JSON.stringify({ method: req.method, body, contentType: req.headers["content-type"] ?? "", accept: req.headers.accept ?? "" }));
    });
  } else if (req.url === "/lines") {
    res.setHeader("content-type", "text/plain; charset=utf-8");
    // A line split across pieces, one ended `\r\n`, and `é` cut between two pieces.
    const pieces = [Buffer.from("one\ntw"), Buffer.from("o\r\ncaf"), Buffer.from([0xc3]), Buffer.from([0xa9]), Buffer.from("\nlast")];
    const next = () => (pieces.length ? res.write(pieces.shift(), () => setTimeout(next, 10)) : res.end());
    next();
  } else if (req.url === "/events") {
    res.setHeader("content-type", "text/event-stream");
    res.end('data: hello\n\n: a comment\nevent: token\nid: 7\ndata: {"sku": "pen",\ndata: "qty": 2}\n\nretry: 10\ndata: unfinished');
  } else if (req.url === "/cut") {
    res.write("first\n", () => setTimeout(() => res.destroy(), 20));
  } else if (req.url === "/bad") {
    res.end(Buffer.from([0x68, 0x69, 0x0a, 0xff, 0x0a]));
  } else if (req.url === "/quiet") {
    res.write("a\n");
    setTimeout(() => res.end("b\n"), 1500);
  } else if (req.url === "/long") {
    res.end("x".repeat(1048577 + 10));
  } else if (req.url === "/forever") {
    let sent = 0;
    const timer = setInterval(() => res.write(`${sent++}\n`), 20);
    res.on("close", () => {
      clearInterval(timer);
      foreverEnded = `the server saw its reader leave after ${sent < 10 ? "a few lines" : "many lines"}`;
    });
  } else if (req.url === "/forever-ended") {
    res.end(foreverEnded);
  } else if (req.url === "/unread") {
    const timer = setInterval(() => res.write("more\n"), 20);
    res.on("close", () => {
      clearInterval(timer);
      unreadEnded = "the server saw the unread answer ended";
    });
  } else if (req.url === "/unread-ended") {
    res.end(unreadEnded);
  } else if (req.url === "/bytes") {
    const chunks = [];
    req.on("data", (d) => chunks.push(d));
    req.on("end", () => res.end(`${req.method} ${req.headers["content-type"]} ${Buffer.concat(chunks).toString("hex")}`));
  } else if (req.url === "/text") {
    res.setHeader("content-type", "text/plain; charset=utf-8");
    res.end("héllo");
  } else if (req.url === "/binary") {
    res.setHeader("content-type", "image/png");
    res.end(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0xff, 0x00]));
  } else if (hop) {
    const n = Number(hop[1]);
    if (n === 0) res.end("arrived");
    else {
      res.statusCode = 302;
      res.setHeader("location", `/hop/${n - 1}`);
      res.end();
    }
  } else if (req.url === "/slow") {
    setTimeout(() => res.end("late"), 2000);
  } else if (req.url === "/huge") {
    res.setHeader("content-type", "application/octet-stream");
    const chunk = Buffer.alloc(1024 * 1024);
    let sent = 0;
    const more = () => {
      if (sent++ > 12 || res.destroyed) return res.end();
      res.write(chunk, more);
    };
    more();
  } else if (req.url === "/auth-hop") {
    res.statusCode = 307;
    res.setHeader("location", `http://127.0.0.1:${other.address().port}/`);
    res.end();
  } else {
    res.statusCode = 404;
    res.end("no");
  }
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}`;
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const { call } = await instantiate({ grant: ["Net", "Net(127.0.0.1:*)", "Dom", "Clock"], output, modules: { test: { base: () => base } } });
try {
  await call("main");
} catch (e) {
  lines.push(`threw ${e.name}: ${e.message}`);
}
console.log(lines.join("\n").replaceAll(base, "BASE"));
server.close();
other.close();
server.closeAllConnections();
other.closeAllConnections();
"##;

#[test]
fn requests_go_out_and_come_back_as_decision_0078_says() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    let dir = std::env::temp_dir().join(format!("cairn-http-client-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.crn"), PROGRAM).unwrap();
    std::fs::write(dir.join("host.mjs"), HOST).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(["build", "app.crn"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let out = Command::new(&node)
        .arg("host.mjs")
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        said,
        "200 true Some(\"application/json\") None\n\
         Ok(Repo(FullName: \"cairn/cairn\", Stars: 42, Description: None))\n\
         Err(Mismatch(Path: \"$.full_name\", Wanted: \"a property of Repo; the nearest is `fullName`\", Found: \"a property it doesn't have\"))\n\
         Ok(Echo(Method: \"POST\", Body: \"{\\\"sku\\\":\\\"pen\\\",\\\"qty\\\":2}\", ContentType: \"application/json\", Accept: \"application/json\"))\n\
         Ok(Echo(Method: \"PUT\", Body: \"plain words\", ContentType: \"text/plain; charset=utf-8\", Accept: \"*/*\"))\n\
         404\n\
         héllo\n\
         6\n\
         6 137 255 0 true\n\
         Err(Mismatch(Path: \"$\", Wanted: \"JSON\", Found: \"bytes that aren't UTF-8\"))\n\
         POST image/png 00ff1080\n\
         PUT application/octet-stream 09ff1080\n\
         arrived\n\
         Err(TooManyRedirects(Limit: 5))\n\
         Err(TimedOut(After: 50ms))\n\
         Err(TooLarge(Limit: 10485760))\n\
         Err(Refused(Why: \"only http and https are requested, not `ftp:`\"))\n\
         Err(Refused(Why: \"that isn't a URL\"))\n\
         Err(Mismatch(Path: \"$.sku\", Wanted: \"string\", Found: \"nothing\"))\n\
         200\n\
         other saw authorization: none, x-api-key: none, x-whatever-token: none, accept-language: fr\n\
         200 true Some(\"text/plain; charset=utf-8\")\n\
         Ok(\"one\")\n\
         Ok(\"two\")\n\
         Ok(\"café\")\n\
         Ok(\"last\")\n\
         Ok(ServerEvent(Data: \"hello\", Event: \"\", Id: \"\"))\n\
         Ok(ServerEvent(Data: \"{\\\"sku\\\": \\\"pen\\\",\\n\\\"qty\\\": 2}\", Event: \"token\", Id: \"7\"))\n\
         Ok(NewOrder(Sku: \"pen\", Qty: 2))\n\
         Ok(\"first\")\n\
         Err(Unreachable(Why: \"the response ended early\"))\n\
         Err(Mismatch(Path: \"$\", Wanted: \"text in UTF-8\", Found: \"bytes that aren't\"))\n\
         Ok(\"a\")\n\
         Err(TimedOut(After: 150ms))\n\
         Err(TooLarge(Limit: 1048576))\n\
         bytes: 6\n\
         lines after: 0\n\
         404 no\n\
         the server saw its reader leave after a few lines\n\
         unread: 200\n\
         the server saw the unread answer ended\n",
        "{err}"
    );
}

const TRACED: &str = r##"using Std.Http;
uses Net, Dom;

[Js("port", module: "test")]
extern string Port() uses Dom;

async void Run(string port) uses Net {
    let listed = $"http://localhost:{port}";
    let other = $"http://127.0.0.1:{port}";
    Console.Print((await Http.Get($"{listed}/trace")).Unwrap().Text());
    Console.Print((await Http.Get($"{listed}/trace")).Unwrap().Text());
    Console.Print((await Http.Get($"{other}/trace")).Unwrap().Text());
    Console.Print((await Http.Get($"{listed}/hop")).Unwrap().Text());
    let mine = "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-00";
    Console.Print((await Http.Get($"{listed}/trace", headers: ["traceparent": mine])).Unwrap().Text());
}

await Run(Port());
"##;

const TRACE_HOST: &str = r##"import { createServer } from "node:http";
const traces = new Set();
const server = createServer((req, res) => {
  if (req.url === "/hop") {
    res.statusCode = 302;
    res.setHeader("location", `http://127.0.0.1:${server.address().port}/trace`);
    return res.end();
  }
  const t = req.headers.traceparent;
  if (t === undefined) return res.end("no trace");
  const m = /^00-([0-9a-f]{32})-[0-9a-f]{16}-0[01]$/.exec(t);
  if (m) traces.add(m[1]);
  res.end(t.startsWith("00-0af7") ? `its own: ${t}` : m ? `a trace, ${traces.size === 1 ? "the run's one" : "another"}` : `malformed: ${t}`);
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const { call } = await instantiate({ grant: ["Net(127.0.0.1:*)", "Net(localhost:*)", "Dom"], output, modules: { test: { port: () => String(server.address().port) } } });
try {
  await call("main");
} catch (e) {
  lines.push(`threw ${e.name}: ${e.message}`);
}
console.log(lines.join("\n"));
server.close();
server.closeAllConnections();
"##;

/// `traceparent` goes out only to a host `CAIRN_TRACE_TO` lists, one trace for the run,
/// never past a redirect to a host it doesn't, and never over the program's own (decision
/// 0087).
#[test]
fn a_trace_goes_only_where_the_host_lists() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    let dir = std::env::temp_dir().join(format!("cairn-http-trace-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.crn"), TRACED).unwrap();
    std::fs::write(dir.join("host.mjs"), TRACE_HOST).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(["build", "app.crn"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let run = |listed: Option<&str>| {
        let mut c = Command::new(&node);
        c.arg("host.mjs")
            .current_dir(&dir)
            .env_remove("CAIRN_TRACE_TO");
        if let Some(l) = listed {
            c.env("CAIRN_TRACE_TO", l);
        }
        let out = c.output().unwrap();
        (
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let (none, err) = run(None);
    assert_eq!(
        none,
        "no trace\nno trace\nno trace\nno trace\nits own: 00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-00\n",
        "{err}"
    );
    let (listed, err) = run(Some("example.com, localhost"));
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(
        listed,
        "a trace, the run's one\na trace, the run's one\nno trace\nno trace\nits own: 00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-00\n",
        "{err}"
    );
}
