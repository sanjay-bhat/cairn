//! `async extern` (decisions 0048 and 0078): a binding whose JavaScript returns a promise,
//! waited for by the task that called it. What it gives is checked as any binding's is;
//! two calls wait side by side; a cancelled task stops waiting at once, and a function that
//! takes `signal: true` is told. Needs Node.js 24 or later, which can wait on a promise;
//! without it these tests say so and pass.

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

/// Builds `program` and runs `host` beside it with Node: what both streams said.
fn run(name: &str, program: &str, host: &str) -> Option<(String, String)> {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return None;
    };
    let dir = std::env::temp_dir().join(format!("cairn-async-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.crn"), program).unwrap();
    std::fs::write(dir.join("host.mjs"), host).unwrap();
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
    Some((
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

const PROGRAM: &str = r#"using Std.Time;
uses Dom, Clock;

record Quote(string Symbol, int Cents);

[Js("quote", module: "shop")]
async extern Quote GetQuote(string symbol) uses Dom;

[Js("flaky", module: "shop")]
async extern Result<int, JsError> Flaky(bool fail) uses Dom;

[Js("wrong", module: "shop")]
async extern Result<Quote, JsError> Wrong() uses Dom;

[Js("slow", module: "shop", signal: true)]
async extern string Slow(int ms) uses Dom;

[Js("deaf", module: "shop")]
async extern long Deaf() uses Dom;

[Js("plain", module: "shop")]
async extern int NotAPromise() uses Dom;

Console.Print(await GetQuote("CRN"));
Console.Print(await Flaky(false));
Console.Print(await Flaky(true));
Console.Print(await Wrong());
Console.Print(await NotAPromise());
let a = Slow(40);
let b = Slow(5);
Console.Print(await b);
Console.Print(await a);
Console.Print(await Slow(60000).WithTimeout(Duration.Milliseconds(20L)));
Console.Print(await Deaf().WithTimeout(Duration.Milliseconds(20L)));
Console.Print("done");
"#;

const HOST: &str = r#"
const finished = [];
let aborted = 0;
const shop = {
  quote: async (symbol) => ({ Symbol: symbol, Cents: 1250 }),
  flaky: async (fail) => {
    if (fail) throw new RangeError("no stock");
    return 7;
  },
  wrong: async () => ({ Symbol: "CRN", Cents: "many" }),
  slow: (ms, signal) =>
    new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        finished.push(ms);
        resolve(`slow ${ms}`);
      }, ms);
      signal.addEventListener("abort", () => {
        aborted += 1;
        clearTimeout(timer);
        reject(new Error("aborted"));
      });
    }),
  deaf: () => new Promise(() => {}),
  plain: () => 3,
};
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const { call } = await instantiate({ grant: ["Dom", "Clock"], modules: { shop }, output });
await call("main");
console.log(lines.join("\n"));
console.log(`finished: ${finished.join(",")}`);
console.log(`aborted: ${aborted}`);
"#;

#[test]
fn an_async_binding_is_waited_for_checked_and_cancelled() {
    let Some((said, err)) = run("values", PROGRAM, HOST) else {
        return;
    };
    assert_eq!(
        said,
        "Quote(Symbol: \"CRN\", Cents: 1250)\n\
         Ok(7)\n\
         Err(JsError(Name: \"RangeError\", Message: \"no stock\"))\n\
         Err(JsError(Name: \"TypeError\", Message: \"`Wrong` gave a string at `.Cents` from JavaScript, where its type says `int`\"))\n\
         3\n\
         slow 5\n\
         slow 40\n\
         Err(TimedOut(After: 20ms))\n\
         Err(TimedOut(After: 20ms))\n\
         done\n\
         finished: 5,40\n\
         aborted: 1\n",
        "{err}"
    );
}

const THROWS: &str = r#"uses Dom;

[Js("boom", module: "shop")]
async extern int Boom() uses Dom;

Console.Print("before");
Console.Print(await Boom());
Console.Print("after");
"#;

const THROWS_HOST: &str = r#"
const shop = { boom: async () => { throw new Error("no"); } };
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const { call } = await instantiate({ grant: ["Dom"], modules: { shop }, output });
try {
  await call("main");
  console.log("no panic");
} catch (e) {
  console.log(`${e.name}: ${e.message}`);
}
console.log(lines.join(","));
"#;

/// A promise rejected where the binding's type has no `Result` for it is a panic, as a
/// throw is from a binding that doesn't wait: the program ends, and nothing after it runs.
#[test]
fn a_rejected_promise_with_no_result_to_hold_it_is_a_panic() {
    let Some((said, err)) = run("throws", THROWS, THROWS_HOST) else {
        return;
    };
    assert_eq!(
        said, "CairnPanic: `Boom`'s JavaScript threw: no\nbefore\n",
        "{err}"
    );
}
