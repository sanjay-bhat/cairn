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
uses Net, Dom;

[Js("base", module: "test")]
extern string Base() uses Dom;

record Repo(string FullName, [Name("stargazers_count")] int Stars, string? Description);
record NewOrder(string Sku, int Qty);
record Echo(string Method, string Body, string ContentType, string Accept);

async void Run(string base) uses Net {
    let got = await Http.Get($"{base}/repo");
    if (got is Ok(r)) {
        Console.Print($"{r.Status} {r.Ok} {r.Header("Content-Type")} {r.Header("x-missing")}");
        Console.Print(r.Json<Repo>());
        Console.Print(r.Json<Repo>(strict: true));
    }
    let posted = await Http.Post($"{base}/echo", Body.Json(NewOrder("pen", 2)), headers: ["Accept": "application/json"]);
    Console.Print(posted.Unwrap().Json<Echo>());
    let put = await Http.Put($"{base}/echo", Body.Text("plain words"));
    Console.Print(put.Unwrap().Json<Echo>());
    Console.Print((await Http.Delete($"{base}/missing")).Unwrap().Status);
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
    Console.Print((await Http.Send(Request.Get($"{base}/text"))).Unwrap().Status);
    Console.Print((await Http.Get($"{base}/auth-hop", headers: ["Authorization": "secret"])).Unwrap().Text());
}

await Run(Base());
"##;

const HOST: &str = r##"import { createServer } from "node:http";
const other = createServer((req, res) => res.end(`other saw authorization: ${req.headers.authorization ?? "none"}`));
await new Promise((r) => other.listen(0, "127.0.0.1", r));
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
const { call } = await instantiate({ grant: ["Net", "Dom"], output, modules: { test: { base: () => base } } });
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
         Err(Decode(Path: \"$.full_name\", Wanted: \"a property of Repo; the nearest is `fullName`\", Found: \"a property it doesn't have\"))\n\
         Ok(Echo(Method: \"POST\", Body: \"{\\\"sku\\\":\\\"pen\\\",\\\"qty\\\":2}\", ContentType: \"application/json\", Accept: \"application/json\"))\n\
         Ok(Echo(Method: \"PUT\", Body: \"plain words\", ContentType: \"text/plain; charset=utf-8\", Accept: \"*/*\"))\n\
         404\n\
         héllo\n\
         6\n\
         6 137 255 0 true\n\
         Err(Decode(Path: \"$\", Wanted: \"JSON\", Found: \"bytes that aren't UTF-8\"))\n\
         POST image/png 00ff1080\n\
         PUT application/octet-stream 09ff1080\n\
         arrived\n\
         Err(TooManyRedirects(Limit: 5))\n\
         Err(TimedOut(After: 50ms))\n\
         Err(TooLarge(Limit: 10485760))\n\
         Err(Refused(Why: \"only http and https are requested, not `ftp:`\"))\n\
         Err(Refused(Why: \"that isn't a URL\"))\n\
         Err(Decode(Path: \"$.sku\", Wanted: \"string\", Found: \"nothing\"))\n\
         200\n\
         other saw authorization: none\n",
        "{err}"
    );
}
