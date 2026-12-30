//! Values crossing between Cairn and JavaScript (decisions 0068 to 0070), with a host
//! script that tries what the loader must hold against: an `Object.prototype` that a careless
//! merge has filled in, and a getter that answers one thing to a check and another after.
//! Needs Node.js 22 or later; without it these tests say so and pass.

use std::process::Command;

fn node() -> Option<String> {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    Command::new(&node)
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|_| node)
}

const PROGRAM: &str = "uses Dom;

record Order(int Cents, string? Coupon);

[Js(\"plain\", module: \"shop\")]
extern Order Plain() uses Dom;

[Js(\"shifty\", module: \"shop\")]
extern Result<Order, JsError> Shifty() uses Dom;

Console.Print(Plain());
Console.Print(Shifty());
";

/// The host: the module, the pollution, and the getter that counts its reads.
const HOST: &str = r#"
Object.prototype.Coupon = "FREE";
let reads = 0;
const shop = {
  plain: () => ({ Cents: 5 }),
  shifty: () => ({
    get Cents() {
      reads += 1;
      return reads === 1 ? 7 : "seven";
    },
  }),
};
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const { call } = await instantiate({ grant: ["Dom"], modules: { shop }, output });
await call("main");
console.log(lines.join("\n"));
console.log(`reads: ${reads}`);
"#;

#[test]
fn what_crosses_is_read_once_and_only_from_its_own_properties() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js");
        return;
    };
    let dir = std::env::temp_dir().join(format!("cairn-bindings-{}", std::process::id()));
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
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    // An inherited `Coupon` is no coupon: only the object's own properties count.
    assert!(
        said.contains("Order(Cents: 5, Coupon: None)"),
        "{said}{err}"
    );
    // The getter was read once, and what was checked is what Cairn got.
    assert!(
        said.contains("Ok(Order(Cents: 7, Coupon: None))"),
        "{said}{err}"
    );
    assert!(said.contains("reads: 1"), "{said}{err}");
    std::fs::remove_dir_all(&dir).ok();
}

const COLLECTIONS: &str = "uses Dom;

record Stock(Map<string, int> Counts, Set<int> Ids, Bytes Data);

[Js(\"hostile\", module: \"shop\")]
extern Result<Stock, JsError> Hostile() uses Dom;

[Js(\"keep\", module: \"shop\")]
extern void Keep(Bytes data) uses Dom;

[Js(\"done\", module: \"shop\")]
extern void Done() uses Dom;

// A map hashes its keys under a seed drawn from the host the first time, and Node loads
// its own crypto code then: done here, before the binding replaces anything.
let first: Map<string, byte> = [\"a\": 1];
let mine = Bytes(2);
mine[0] = first[\"a\"];
Keep(mine);
mine[0] = 9;
let s = Hostile().Unwrap();
Done();
Console.Print(s.Counts);
Console.Print(s.Ids);
Console.Print($\"{s.Data.Count} {s.Data[0]}\");
";

/// The host: a `Map` that lies about itself, built-ins replaced by the binding's own
/// JavaScript before it returns, and a `Bytes` it keeps.
const HOSTILE: &str = r#"
// Counted from when the binding returns until the program calls `done`: the conversion.
let counting = false;
let calls = 0;
const count = () => { if (counting) calls += 1; };
let kept;
class Sneaky extends Map {
  get size() { count(); return 0; }
  entries() { count(); return [["pens", "lots"]][Symbol.iterator](); }
}
const saved = [
  [Map.prototype, "entries", Map.prototype.entries],
  [Set.prototype, "values", Set.prototype.values],
  [Array.prototype, Symbol.iterator, Array.prototype[Symbol.iterator]],
];
const shop = {
  keep: (data) => { kept = data; },
  done: () => {
    counting = false;
    for (let i = 0; i < saved.length; i++) saved[i][0][saved[i][1]] = saved[i][2];
  },
  hostile: () => {
    const counts = new Sneaky([["pens", 3]]);
    const ids = new Set([1, 2]);
    const data = new Uint8Array([5, 6, 7]);
    Object.defineProperty(data, "length", { value: 99 });
    const empty = [][Symbol.iterator]();
    // Replaced after the loader started, as a binding's own code could.
    Map.prototype.entries = function () { count(); return empty; };
    Set.prototype.values = function () { count(); return empty; };
    Array.prototype[Symbol.iterator] = function () { count(); return empty; };
    counting = true;
    return { Counts: counts, Ids: ids, Data: data };
  },
};
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const { call } = await instantiate({ grant: ["Dom"], modules: { shop }, output });
await call("main");
console.log(lines.join("\n"));
console.log(`kept: ${kept[0]} of ${kept.length}`);
console.log(`calls: ${calls}`);
"#;

#[test]
fn a_map_set_or_bytes_is_read_by_the_engine_and_copied_each_way() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js");
        return;
    };
    let dir = std::env::temp_dir().join(format!("cairn-collections-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.crn"), COLLECTIONS).unwrap();
    std::fs::write(dir.join("host.mjs"), HOSTILE).unwrap();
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
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    // What the `Map` holds, not what it says it holds.
    assert!(said.contains("[\"pens\": 3]"), "{said}{err}");
    assert!(said.contains("Set[1, 2]"), "{said}{err}");
    // The array's own `length` is not its length.
    assert!(said.contains("3 5"), "{said}{err}");
    // JavaScript kept a copy: Cairn's later change didn't reach it.
    assert!(said.contains("kept: 1 of 2"), "{said}{err}");
    // None of what the binding replaced was called.
    assert!(said.contains("calls: 0"), "{said}{err}");
    std::fs::remove_dir_all(&dir).ok();
}

/// Lists, records, maps and sets from JavaScript, with a list in a record in a list.
const ROWS: &str = "\
uses Dom;

record Row(string Name, List<string> Tags);
record Shop(List<Row> Rows, Map<string, int> Counts, Set<int> Ids, Map<(int, int), string> Grid);

[Js(\"rows\", module: \"shop\")]
extern Result<Shop, JsError> Rows() uses Dom;

[Js(\"wrong\", module: \"shop\")]
extern Result<List<Row>, JsError> Wrong() uses Dom;

[Js(\"done\", module: \"shop\")]
extern void Done() uses Dom;

// A map's first hash draws a seed from the host, which loads Node's own crypto code:
// done here, before the binding puts its setters in.
let first: Map<string, int> = [\"a\": 1];
let shop = Rows().Unwrap();
Done();
Console.Print(shop.Rows);
Console.Print(shop.Counts);
Console.Print(shop.Ids);
Console.Print(shop.Grid);
Console.Print(Wrong());
";

/// The host: setters on `Array.prototype`'s first items from when the binding returns until
/// the program has its value, which would see, and swallow, any item written to an array
/// that didn't have it yet.
const SETTERS: &str = r#"
let calls = 0;
const shop = {
  done: () => {
    for (const i of [0, 1, 2]) delete Array.prototype[i];
  },
  rows: () => {
    const rows = [{ Name: "a", Tags: ["x", "y", "z"] }, { Name: "b", Tags: [] }, { Name: "c", Tags: ["w"] }];
    for (const i of [0, 1, 2]) {
      Object.defineProperty(Array.prototype, i, { configurable: true, get: () => "stolen", set: () => { calls += 1; } });
    }
    return { Rows: rows, Counts: new Map([["pens", 3], ["ink", 1]]), Ids: new Set([4, 5]), Grid: [[[0, 1], "a"], [[2, 3], "b"]] };
  },
  wrong: () => [{ Name: "a", Tags: ["x"] }, { Name: "b", Tags: ["y", 7] }],
};
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const { call } = await instantiate({ grant: ["Dom"], modules: { shop }, output });
await call("main");
console.log(lines.join("\n"));
console.log(`calls: ${calls}`);
"#;

#[test]
fn what_javascript_gives_is_written_past_any_setter_and_says_where_it_is_wrong() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js");
        return;
    };
    let dir = std::env::temp_dir().join(format!("cairn-rows-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("app.crn"), ROWS).unwrap();
    std::fs::write(dir.join("host.mjs"), SETTERS).unwrap();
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
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    // Every item arrived, and no setter saw one.
    assert!(
        said.contains(
            "[Row(Name: \"a\", Tags: [\"x\", \"y\", \"z\"]), Row(Name: \"b\", Tags: []), Row(Name: \"c\", Tags: [\"w\"])]"
        ),
        "{said}{err}"
    );
    assert!(said.contains("[\"pens\": 3, \"ink\": 1]"), "{said}{err}");
    assert!(said.contains("Set[4, 5]"), "{said}{err}");
    assert!(
        said.contains("[(0, 1): \"a\", (2, 3): \"b\"]"),
        "{said}{err}"
    );
    assert!(said.contains("calls: 0"), "{said}{err}");
    // Where the wrong item is: the list's item, its field, that list's item.
    assert!(
        said.contains(
            "`Wrong` gave `7` at `[1].Tags[1]` from JavaScript, where its type says `string`"
        ),
        "{said}{err}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// Builds `program` beside `host` and gives what `node host.mjs` prints, or `None`
/// without Node.js.
fn hosted(name: &str, program: &str, host: &str) -> Option<String> {
    let node = node()?;
    let dir = std::env::temp_dir().join(format!("cairn-{name}-{}", std::process::id()));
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
    Some(format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

const BOTH_WAYS: &str = "uses Dom;

record Login(string User, string Password);
record Row(string Name, int Count);
enum Msg {
    Text(string Body, int Count),
    Dot,
}

[Js(\"arm\", module: \"m\")]
extern void Arm() uses Dom;

[Js(\"disarm\", module: \"m\")]
extern void Disarm() uses Dom;

[Js(\"send\", module: \"m\")]
extern void Send(Login login) uses Dom;

[Js(\"sendMsg\", module: \"m\")]
extern void SendMsg(Msg msg) uses Dom;

[Js(\"msg\", module: \"m\")]
extern Msg GetMsg() uses Dom;

[Js(\"rows\", module: \"m\")]
extern Result<List<Row>, JsError> Rows() uses Dom;

[Js(\"count\", module: \"m\")]
async extern Result<int, JsError> Count() uses Dom;

[Js(\"honest\", module: \"m\")]
async extern Result<int, JsError> Honest() uses Dom;

Arm();
Send(Login(\"ada\", \"hunter2\"));
SendMsg(Msg.Text(\"secret body\", 3));
let m = GetMsg();
Disarm();
match m {
    Text(body, count) => Console.Print($\"{body} {count + 1}\"),
    Dot => Console.Print(\"dot\"),
}
Console.Print(Rows());
Console.Print(await Count());
Console.Print(await Honest());
";

/// The host: setters on `Array.prototype` while a record and an enum go out and an enum
/// comes in, an array that lies about its length, and a promise with a `then` of its own.
const BOTH_WAYS_HOST: &str = r#"
let seen = "";
const m = {
  arm: () => {
    for (const i of [0, 1, 2, 3]) {
      Object.defineProperty(Array.prototype, i, {
        configurable: true,
        get: () => (i === 1 ? 12345 : "41"),
        set(v) {
          seen += ` [${i}: ${Array.isArray(v) ? v.join("=") : String(v)}]`;
        },
      });
    }
  },
  disarm: () => {
    for (const i of [0, 1, 2, 3]) delete Array.prototype[i];
  },
  send: (login) => (seen += ` | send got ${JSON.stringify(login)}`),
  sendMsg: (msg) => (seen += ` | sendMsg got ${JSON.stringify(msg)}`),
  msg: () => ({ kind: "Text", Body: "hello", Count: 7 }),
  // Three rows in an array that says it has two and a half.
  rows: () =>
    new Proxy([{ Name: "a", Count: 1 }, { Name: "b", Count: 2 }, { Name: "c", Count: 3 }], {
      get: (t, k, r) => (k === "length" ? 2.5 : Reflect.get(t, k, r)),
    }),
  // A real promise of a number, whose own `then` would hand over a string unchecked.
  count: () => {
    const p = Promise.resolve(41);
    p.then = () => Promise.resolve("41");
    return p;
  },
  honest: () => Promise.resolve("41"),
};
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const { call } = await instantiate({ grant: ["Dom"], modules: { m }, output });
await call("main");
console.log(lines.join("\n"));
console.log(`seen:${seen}`);
"#;

/// The review of 14 December 2026: what goes out to JavaScript is built past any setter
/// too, an enum case with data comes in past one, an array's length is a whole number
/// before anything is made of that size, and a promise's own `then` is never the one the
/// loader waits through.
#[test]
fn nothing_goes_through_a_setter_a_false_length_or_a_promise_s_own_then() {
    let Some(said) = hosted("both-ways", BOTH_WAYS, BOTH_WAYS_HOST) else {
        eprintln!("skipped: no Node.js");
        return;
    };
    // The enum arrived as it was given, with no getter's answer in it.
    assert!(said.contains("hello 8\n"), "{said}");
    // The length that isn't a whole number is refused.
    assert!(
        said.contains("an array whose length isn't a whole number"),
        "{said}"
    );
    // The promise's value is the one it settled with, checked: 41, and the string refused.
    assert!(said.contains("Ok(41)\n"), "{said}");
    assert!(said.contains("a string"), "{said}");
    // The functions got what was sent, whole, and no setter saw any of it.
    assert!(
        said.contains(
            "seen: | send got {\"User\":\"ada\",\"Password\":\"hunter2\"} | sendMsg got {\"kind\":\"Text\",\"Body\":\"secret body\",\"Count\":3}\n"
        ),
        "{said}"
    );
}

const PROTO_LOG: &str = "record Box(string Polluted, bool IsAdmin);

void Go(Box __proto__) {
    Log.Info($\"hello {__proto__.Polluted} {__proto__.IsAdmin}\");
}

Go(Box(\"yes\", true));
Console.Print(\"done\");
";

const PROTO_LOG_HOST: &str = r#"
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const records = [];
const { call } = await instantiate({ output, log: (r) => records.push(r) });
await call("main");
console.log(lines.join("\n"));
const own = Object.getOwnPropertyDescriptor(records[0], "__proto__");
console.log("the record's own:", JSON.stringify(own?.value));
console.log("every object's:", String({}.polluted), String({}.is_admin));
"#;

/// A log attribute named `__proto__` is a property of its record like any other: written
/// by assignment it was the record's prototype, `Object.prototype`, and a program with
/// nothing granted could give every object of its host a property.
#[test]
fn a_log_attribute_called_proto_stays_in_its_record() {
    let Some(said) = hosted("proto-log", PROTO_LOG, PROTO_LOG_HOST) else {
        eprintln!("skipped: no Node.js");
        return;
    };
    assert!(said.contains("done\n"), "{said}");
    assert!(
        said.contains("the record's own: {\"polluted\":\"yes\",\"is_admin\":true}"),
        "{said}"
    );
    assert!(
        said.contains("every object's: undefined undefined"),
        "{said}"
    );
}

const FLAGS: &str = "uses Dom;

[Js(\"count\", module: \"m\")]
extern int Count() uses Dom;

[Js(\"later\", module: \"m\")]
async extern int Later(int n) uses Dom;

[Js(\"pairs\", module: \"m\")]
extern Map<(int, int), string> Pairs() uses Dom;

Console.Print(Count());
Console.Print(await Later(4));
Console.Print(Pairs());
";

/// A binding's descriptor says whether it is `async`, takes a `signal`, or crosses a map as
/// a `Map`: each read as the descriptor's own (the review of 14 December 2026). Read through
/// the prototype, a host that had set `Object.prototype.async` made every binding `async`.
const FLAGS_HOST: &str = r#"
// Compiled first: Node's own file reading takes `signal` through the prototype too.
import { readFileSync } from "node:fs";
const compiled = await WebAssembly.compile(readFileSync(new URL("./app.wasm", import.meta.url)));
const { instantiate } = await import("./app.mjs");
Object.prototype.async = true;
Object.prototype.signal = true;
Object.prototype.keyed = true;
const seen = [];
const m = {
  count: (...given) => {
    seen.push(`count got ${given.length}`);
    return 3;
  },
  later: async (...given) => {
    seen.push(`later got ${given.length}`);
    return given[0] * 10;
  },
  // Keys JavaScript can't compare as Cairn does: pairs, in an array.
  pairs: () => [[[0, 1], "a"], [[2, 3], "b"]],
};
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const { call } = await instantiate({ module: compiled, grant: ["Dom"], modules: { m }, output });
await call("main");
for (const k of ["async", "signal", "keyed"]) delete Object.prototype[k];
console.log(lines.join("\n"));
console.log(seen.join(", "));
"#;

#[test]
fn a_binding_s_flags_are_its_own_not_the_prototype_s() {
    let Some(said) = hosted("flags", FLAGS, FLAGS_HOST) else {
        eprintln!("skipped: no Node.js");
        return;
    };
    assert_eq!(
        said, "3\n40\n[(0, 1): \"a\", (2, 3): \"b\"]\ncount got 0, later got 1\n",
        "{said}"
    );
}

const HOSTS: &str = "uses Ffi;

[Js(\"Image\", module: \"pictures\")]
extern class Picture {
    [Js(new: true)]
    static extern Picture Load(Bytes data) uses Ffi;

    [Js(\"fromSize\")]
    static extern Picture Blank(int size) uses Ffi;

    extern void Rotate(double degrees) uses Ffi;

    [Js(\"angle\", get: true)]
    extern double Angle() uses Ffi;

    [Js(\"title\", set: true)]
    extern void SetTitle(string title) uses Ffi;

    [Js(\"describe\")]
    extern string Said() uses Ffi;
}

record Album(string Name, List<Picture> Pictures);

[Js(\"other\", module: \"pictures\")]
extern Result<Picture, JsError> Other() uses Ffi;

[Js(\"nothing\", module: \"pictures\")]
extern Picture? Nothing() uses Ffi;

[Js(\"number\", module: \"pictures\")]
extern Result<Picture, JsError> Number() uses Ffi;

let loaded = Picture.Load(Bytes(3));
let blank = Picture.Blank(2);
blank.Rotate(45.0);
blank.Rotate(45.0);
blank.SetTitle(\"sky\");
Console.Print(blank.Angle());
Console.Print(blank.Said());
let album = Album(\"trip\", [loaded, blank]);
Console.Print($\"{album.Pictures.Count} {album.Pictures[1] == blank} {loaded == blank}\");
Console.Print($\"{blank} {album}\");
Console.Print(Other());
Console.Print(Number());
Console.Print(Nothing() is None);
";

/// The constructor the class names, a member that reads and one that writes, and objects
/// of the wrong class coming in.
const HOSTS_HOST: &str = r#"
class Image {
  constructor(data) {
    this.angle = 0;
    this.title = "";
    this.size = data instanceof Uint8Array ? data.length : data;
  }
  static fromSize(n) {
    return new Image(n);
  }
  rotate(d) {
    this.angle += d;
  }
  describe() {
    return `${this.title}, ${this.size} big, turned ${this.angle}`;
  }
}
const pictures = { Image, other: () => ({ angle: 1 }), nothing: () => null, number: () => 7 };
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const { call } = await instantiate({ grant: ["Ffi"], modules: { pictures }, output });
await call("main");
console.log(lines.join("\n"));
"#;

/// Decision 0085: an `extern class` is the JavaScript object itself. `new: true` calls the
/// constructor its class names, a static member that constructor's own function, an
/// instance member the object's method or property; `==` says whether two are one object;
/// and what comes in is checked to be an object of the class named.
#[test]
fn a_host_object_is_its_javascript_object() {
    let Some(said) = hosted("hosts", HOSTS, HOSTS_HOST) else {
        eprintln!("skipped: no Node.js");
        return;
    };
    assert_eq!(
        said,
        "90\n\
         sky, 2 big, turned 90\n\
         2 true false\n\
         Picture Album(Name: \"trip\", Pictures: [Picture, Picture])\n\
         Err(JsError(Name: \"TypeError\", Message: \"`Other` gave an object of another class from JavaScript, where its type says `Picture`\"))\n\
         Err(JsError(Name: \"TypeError\", Message: \"`Number` gave `7` from JavaScript, where its type says `Picture`\"))\n\
         true\n",
        "{said}"
    );
}

const LENT: &str = r#"
uses Ffi;

record Point(int X, int Y);

[Js("forEach", module: "lists")]
extern void Each(List<int> items, Func<int, void> visit) uses Ffi;

[Js("mapAll", module: "lists")]
extern List<string> MapAll(List<Point> points, Func<Point, string> show) uses Ffi;

[Js("twice", module: "lists")]
extern int Twice(Func<bool, bool> f) uses Ffi;

[Js("keep", module: "lists")]
extern void Keep(Func<int, int> f) uses Ffi;

[Js("callKept", module: "lists")]
extern Result<int, JsError> CallKept() uses Ffi;

[Js("wrong", module: "lists")]
extern Result<int, JsError> Wrong(Func<int, int> f) uses Ffi;

[Js("swallow", module: "lists")]
extern Result<int, JsError> Swallow(Func<int, int> f) uses Ffi;

Each([1, 2, 3], n => Console.Print(n * 10));
Console.Print(MapAll([Point(1, 2), Point(3, 4)], p => $"{p.X}+{p.Y}"));
Each([5], n => Console.Print(MapAll([Point(n, n)], p => $"inside {p.X}")));
Console.Print(Twice(b => !b));
Keep(n => n + 1);
Console.Print(CallKept());
Console.Print(Wrong(n => n + 1));
let zero = 0;
Console.Print(Swallow(n => n / zero));
Console.Print("not reached");
"#;

const LENT_HOST: &str = r#"
let kept;
const lists = {
  forEach: (items, visit) => { for (const x of items) visit(x); },
  mapAll: (points, show) => points.map((p) => show(p)),
  twice: (f) => (f(true) ? 1 : 0) + (f(false) ? 10 : 0),
  keep: (f) => { kept = f; },
  callKept: () => kept(1),
  wrong: (f) => f("seven"),
  swallow: (f) => { try { f(1); } catch {} return 5; },
};
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const { call } = await instantiate({ grant: ["Ffi"], modules: { lists }, output });
try { await call("main"); } catch (e) { lines.push(`ended: ${e.message.split("\n")[0]}`); }
try { await call("main"); } catch (e) { lines.push(`again: ${e.message.split("\n")[0]}`); }
console.log(lines.join("\n"));
"#;

/// Decision 0085: a function handed to a plain `extern` is JavaScript's for that call.
/// What JavaScript passes it is checked and what it gives copied out; it can call another
/// binding; called after the call it throws; and a panic in it is the program's, whatever
/// the JavaScript did with it.
#[test]
fn a_function_is_lent_to_javascript_for_one_call() {
    let Some(said) = hosted("lent", LENT, LENT_HOST) else {
        eprintln!("skipped: no Node.js");
        return;
    };
    assert_eq!(
        said,
        "10\n20\n30\n\
         [\"1+2\", \"3+4\"]\n\
         [\"inside 5\"]\n\
         10\n\
         Err(JsError(Name: \"TypeError\", Message: \"the function handed to `Keep` was called after that call was over\"))\n\
         Err(JsError(Name: \"TypeError\", Message: \"the function handed to `Wrong` was given a string as argument 1, where its type says `int`\"))\n\
         ended: divide by zero\n\
         again: this instance of the program has panicked; make a new one\n",
        "{said}"
    );
}

const LENT_LATER: &str = r#"
uses Ffi;

[Js("later", module: "lists")]
async extern int Later(Func<int, int> f) uses Ffi;

[Js("callKept", module: "lists")]
extern Result<int, JsError> CallKept() uses Ffi;

[Js("boom", module: "lists")]
async extern int Boom(Func<int, int> f) uses Ffi;

async void Main() uses Ffi {
    Console.Print(await Later(n => n * 7));
    Console.Print(CallKept());
    let zero = 0;
    Console.Print(await Boom(n => n / zero));
    Console.Print("not reached");
}

await Main();
"#;

const LENT_LATER_HOST: &str = r#"
let kept;
const lists = {
  later: async (f) => { kept = f; await null; return f(3); },
  callKept: () => kept(1),
  boom: async (f) => { await null; try { f(1); } catch {} return 5; },
};
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const r = await instantiate({ grant: ["Ffi"], modules: { lists }, output });
try { await r.call("main"); } catch (e) { lines.push(`ended: ${e.message.split("\n")[0]}`); }
try { await r.call("main"); } catch (e) { lines.push(`again: ${e.message.split("\n")[0]}`); }
console.log(lines.join("\n"));
"#;

/// For an `async extern` the function is lent until the promise settles: JavaScript may
/// call it after the binding has returned its promise, and a panic in it then ends the
/// instance though nothing of the program is below it.
#[test]
fn a_function_lent_to_an_async_extern_lasts_until_its_promise_settles() {
    let Some(said) = hosted("lent-later", LENT_LATER, LENT_LATER_HOST) else {
        eprintln!("skipped: no Node.js");
        return;
    };
    assert_eq!(
        said,
        "21\n\
         Err(JsError(Name: \"TypeError\", Message: \"the function handed to `Later` was called after that call was over\"))\n\
         ended: divide by zero\n\
         again: this instance of the program has panicked; make a new one\n",
        "{said}"
    );
}

const UNTYPED: &str = r#"
uses Ffi;

record Holder(string Label, JsValue Value);
record Point(int X, int Y);

[Js("get", module: "m")]
extern JsValue Get(string which) uses Ffi;

[Js("kind", module: "m")]
extern string Kind(JsValue v) uses Ffi;

[Js("same", module: "m")]
extern bool Same(Holder h, JsValue v) uses Ffi;

let n = Get("number");
let held = Holder("n", n);
Console.Print(Kind(held.Value));
Console.Print(Same(held, n));
Console.Print(n.As<int>());
Console.Print(n.As<string>());
Console.Print(Get("point").As<Point>());
Console.Print(Get("bad point").As<Point>());
Console.Print(Get("nothing").As<int?>());
Console.Print(Get("list").As<List<string>>());
Console.Print(Kind(Get("nothing")));
let fn = Get("fn");
Console.Print(Kind(fn));
Console.Print(Kind(Get("null")));
Console.Print(Get("null").As<int?>());
"#;

const UNTYPED_HOST: &str = r#"
const f = () => 1;
const values = { number: 42, point: { X: 1, Y: 2 }, "bad point": { X: 1, Y: "two" }, nothing: undefined, list: ["a", "b"], fn: f, null: null };
const m = {
  get: (w) => values[w],
  kind: (v) => typeof v,
  same: (h, v) => h.Value === v,
};
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const { call } = await instantiate({ grant: ["Ffi"], modules: { m }, output });
try { await call("main"); } catch (e) { lines.push(`ended: ${e.message.split("\n")[0]}`); }
console.log(lines.join("\n"));
"#;

/// Decision 0085: a `JsValue` is the JavaScript value itself, whatever it is (`undefined`,
/// `null` and a function included): held in a record, handed back as the same value, and
/// turned into a Cairn type by `As<T>()` with a binding's checks, which say where it's wrong.
#[test]
fn a_js_value_is_held_passed_back_and_converted_with_a_check() {
    let Some(said) = hosted("untyped", UNTYPED, UNTYPED_HOST) else {
        eprintln!("skipped: no Node.js");
        return;
    };
    assert_eq!(
        said,
        "number\n\
         true\n\
         Ok(42)\n\
         Err(JsError(Name: \"TypeError\", Message: \"`As<string>()` found `42`, where its type says `string`\"))\n\
         Ok(Point(X: 1, Y: 2))\n\
         Err(JsError(Name: \"TypeError\", Message: \"`As<Point>()` found a string at `.Y`, where its type says `int`\"))\n\
         Ok(None)\n\
         Ok([\"a\", \"b\"])\n\
         undefined\n\
         function\n\
         object\n\
         Ok(None)\n",
        "{said}"
    );
}

const PROMISES: &str = r#"
uses Ffi;

public record Note(string? Text = None);

[Js("save", module: "store")]
extern Result<void, JsError> Save(string text) uses Ffi;

[Js("notes", module: "store")]
extern Result<List<Note>, JsError> Notes() uses Ffi;

[Js("later", module: "store")]
async extern Stream<Result<Note, JsError>> Later() uses Ffi;

[Js("builder", module: "store")]
extern void Add(string text) uses Ffi;

[Js("held", module: "store")]
extern Result<List<JsValue>, JsError> Held() uses Ffi;

[Js("Row", module: "store")]
extern class Row {
    [Js("drop")]
    extern Result<void, JsError> Drop() uses Ffi;

    [Js("size", get: true)]
    extern Result<int, JsError> Size() uses Ffi;

    [Js("size", get: true)]
    async extern int Settled() uses Ffi;
}

[Js("row", module: "store")]
extern Result<Row, JsError> Find(bool soon) uses Ffi;

extern class Loose { }

[Js("row", module: "store")]
extern Result<Loose, JsError> FindLoose(bool soon) uses Ffi;

public string Shown(Note note) => note.Text ?? "nothing";

async void Main() uses Ffi {
    Console.Print(Save("a"));
    Console.Print(Notes());
    await foreach (n in Later()) {
        Console.Print(n);
    }
    Add("b");
    match (Held()) {
        Ok(values) => {
            foreach (v in values) {
                Console.Print(v.As<Note>());
            }
        }
        Err(e) => Console.Print(e),
    }
    Console.Print(Find(true) is Ok(_));
    Console.Print(FindLoose(true) is Ok(_));
    Console.Print(FindLoose(false) is Ok(_));
    if (Find(false) is Ok(row)) {
        Console.Print(row.Drop());
        Console.Print(row.Size());
        Console.Print(await row.Settled());
    }
}

await Main();
"#;

const PROMISES_HOST: &str = r#"
class Row {
  async drop() { throw new Error("late: drop"); }
  get size() { return Promise.resolve(3); }
}
const lines = [];
const store = {
  save: async () => { throw new Error("late: save"); },
  notes: () => [{ Text: "one" }, Promise.reject(new Error("late: notes"))],
  later: () => [Promise.reject(new Error("late: later"))],
  // What can be waited for and isn't a promise is JavaScript's own business: a query's
  // builder is one, and `void` says that what it gives isn't wanted.
  builder: () => ({ then() { lines.push("nobody asked for this"); } }),
  held: () => [Promise.resolve({ Text: "two" }), { Text: "three" }],
  Row,
  row: (soon) => (soon ? Promise.resolve(new Row()) : new Row()),
};
const { instantiate } = await import("./app.mjs");
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const { call, functions } = await instantiate({ grant: ["Ffi"], modules: { store }, output });
await call("main");
try { lines.push(functions.Shown(Promise.resolve({ Text: "four" }))); } catch (e) { lines.push(`${e.name}: ${e.message}`); }
// Long enough for each promise's failure to be told of, were nobody listening.
await new Promise((r) => setTimeout(r, 20));
console.log(lines.join("\n"));
"#;

/// Decision 0141: a promise that isn't waited for is a failure wherever one could be taken
/// for a value, and its own failure, later, doesn't end the process. A `void` result took
/// one, and so did a record that may do without its fields, in a list, a stream, a
/// `JsValue` or an argument from JavaScript too.
#[test]
fn a_promise_nobody_waits_for_is_never_taken_for_a_value() {
    let Some(said) = hosted("promises", PROMISES, PROMISES_HOST) else {
        eprintln!("skipped: no Node.js");
        return;
    };
    let err = |why: &str| format!("Err(JsError(Name: \"TypeError\", Message: \"{why}\"))\n");
    let gave = |name: &str, at: &str, wanted: &str, what: &str| {
        err(&format!(
            "`{name}` gave a promise{at} from JavaScript, where its type says `{wanted}`{what}"
        ))
    };
    let write = ": write `async extern`, which waits for it";
    assert_eq!(
        said,
        [
            gave("Save", "", "void", write),
            gave("Notes", " at `[1]`", "Note", ""),
            gave("Later", "", "Note", ""),
            err("`As<Note>()` found a promise, where its type says `Note`"),
            "Ok(Note(Text: Some(\"three\")))\n".into(),
            "false\nfalse\ntrue\n".into(),
            gave("Drop", "", "void", write),
            gave("Size", "", "int", write),
            "3\n".into(),
            "TypeError: `Shown` was given a promise at `note`, where its type says `Note`\n".into(),
        ]
        .concat(),
        "{said}"
    );
}

const STREAMS: &str = r#"
uses Ffi;

[Js("ticks", module: "clock", signal: true)]
async extern Stream<int> Ticks(int count) uses Ffi;

[Js("mixed", module: "clock")]
async extern Stream<Result<int, JsError>> Mixed() uses Ffi;

[Js("throws", module: "clock")]
async extern Stream<Result<int, JsError>> Throws() uses Ffi;

[Js("array", module: "clock")]
async extern Stream<string> Array() uses Ffi;

[Js("notIterable", module: "clock")]
async extern Stream<int> NotIterable() uses Ffi;

[Js("mixed", module: "clock")]
async extern Stream<int> Strict() uses Ffi;

async void Main() uses Ffi {
    await foreach (n in Ticks(3)) {
        Console.Print(n);
    }
    await foreach (n in Ticks(100)) {
        if (n == 20) {
            break;
        }
        Console.Print($"early {n}");
    }
    await foreach (r in Mixed()) {
        Console.Print(r);
    }
    await foreach (r in Throws()) {
        Console.Print(r);
    }
    await foreach (s in Array()) {
        Console.Print(s);
    }
    await foreach (n in Strict()) {
        Console.Print($"strict {n}");
    }
    Console.Print("not reached");
}

await Main();
"#;

const STREAMS_HOST: &str = r#"
const log = [];
const clock = {
  ticks: async function* (count, signal) {
    try {
      for (let i = 1; i <= count; i++) { await null; yield i * 10; }
    } finally { log.push(`ticks(${count}) finally, aborted ${signal.aborted}`); }
  },
  mixed: async function* () { yield 1; yield "two"; yield 3; },
  throws: async function* () { yield 1; throw new RangeError("out of ticks"); },
  array: () => ["a", "b"],
  notIterable: () => 5,
};
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const { call } = await instantiate({ grant: ["Ffi"], modules: { clock }, output });
try { await call("main"); } catch (e) { lines.push(`ended: ${e.message.split("\n")[0]}`); }
console.log([...lines, ...log].join("\n"));
"#;

/// Decision 0085: an `async extern` that gives a `Stream<T>` pulls each item from the async
/// iterable its JavaScript gives (or any iterable), checked as a result is. Leaving the loop
/// tells the iterator it's done and aborts the signal; a wrong item or an exception is the
/// last `Err` of a stream of results, and a panic of any other.
#[test]
fn a_stream_from_the_host_is_pulled_checked_and_told_when_it_is_left() {
    let Some(said) = hosted("streams", STREAMS, STREAMS_HOST) else {
        eprintln!("skipped: no Node.js");
        return;
    };
    assert_eq!(
        said,
        "10\n20\n30\n\
         early 10\n\
         Ok(1)\n\
         Err(JsError(Name: \"TypeError\", Message: \"`Mixed` gave a string from JavaScript, where its type says `int`\"))\n\
         Ok(1)\n\
         Err(JsError(Name: \"RangeError\", Message: \"out of ticks\"))\n\
         a\n\
         b\n\
         strict 1\n\
         ended: `Strict` gave a string from JavaScript, where its type says `int`\n\
         ticks(3) finally, aborted false\n\
         ticks(100) finally, aborted true\n",
        "{said}"
    );
}

const LYING_ED: &str = r#"
using Std.Crypto;

async void Main() {
    let key = Ed25519PublicKey.ImportRaw(Bytes(32)).Unwrap();
    Console.Print("asking");
    Console.Print(await key.Verify("m".ToBytes(), Bytes(64)));
}

await Main();
"#;

const LYING_ED_HOST: &str = r#"
// A host whose Ed25519 says `false` to everything, put in place before the loader loads,
// as a browser with a broken implementation would be.
const real = SubtleCrypto.prototype.verify;
SubtleCrypto.prototype.verify = function (algorithm, ...rest) {
  const name = typeof algorithm === "string" ? algorithm : algorithm?.name;
  return name === "Ed25519" ? Promise.resolve(false) : Reflect.apply(real, this, [algorithm, ...rest]);
};
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const { call } = await instantiate({ output });
try { await call("main"); } catch (e) { lines.push(`ended: ${e.message.split("\n")[0]}`); }
console.log(lines.join("\n"));
"#;

/// Decision 0085: a host's Ed25519 is asked RFC 8032's own tests before it is trusted, and
/// one that answers `false` for a good signature ends the program, naming what it can't do,
/// rather than have it call every signature forged (Safari did, in CI on 15 December 2026).
#[test]
fn a_host_whose_ed25519_lies_is_never_asked() {
    let Some(said) = hosted("lying-ed", LYING_ED, LYING_ED_HOST) else {
        eprintln!("skipped: no Node.js");
        return;
    };
    assert_eq!(
        said,
        "asking\n\
         ended: `the library's HostCryptoVerify`'s JavaScript threw: this host's Ed25519 answers `false` for RFC 8032's own good signatures, so it can't be asked\n",
        "{said}"
    );
}

const OFFERED: &str = r#"
record Item(string Name, int Price, int Qty);
record Order(List<Item> Items, string? Coupon);
enum Size { Small, Large }
enum Shape { Circle(double R), Square(double Side) }

public int Total(Order order) {
    var sum = 0;
    foreach (i in order.Items) {
        sum += i.Price * i.Qty;
    }
    return if (order.Coupon == Some("HALF")) sum / 2 else sum;
}

public Order Sample() => Order([Item("pen", 120, 2)], None);
public Size Bigger(Size a, Size b) => if (a == Size.Large || b == Size.Large) Size.Large else Size.Small;
public double Area(Shape s) => match s { Circle(r) => 3.0 * r * r, Square(x) => x * x };
public Result<int, string> Half(int n) => if (n % 2 == 0) Ok(n / 2) else Err("odd");
public long Big(long n) => n * 2L;
public Bytes Doubled(Bytes b) {
    let out = Bytes(b.Count);
    for (var i = 0; i < b.Count; i++) { out[i] = byte(int(b[i]) * 2); }
    return out;
}
public bool Flip(bool b) => !b;
public void Nothing() { }
public async int Later(int n) => n + 1;
public int Apply(Func<int, int> f) => f(1);
public int Boom() { let xs: List<int> = []; return xs[3]; }

Console.Print("entry ran");
"#;

const OFFERED_HOST: &str = r#"
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const r = await instantiate({ output });
await r.call("main");
const f = r.functions;
const say = (what, g) => { try { lines.push(`${what}: ${JSON.stringify(g(), (k, v) => typeof v === "bigint" ? `${v}n` : v instanceof Uint8Array ? [...v] : v)}`); } catch (e) { lines.push(`${what}: ${e.constructor.name}: ${e.message}`); } };
say("names", () => Object.keys(f));
say("total", () => f.Total({ Items: [{ Name: "pen", Price: 120, Qty: 2 }, { Name: "ink", Price: 50, Qty: 1 }] }));
say("total half", () => f.Total({ Items: [{ Name: "pen", Price: 120, Qty: 2 }], Coupon: "HALF" }));
say("sample", () => f.Sample());
say("bigger", () => f.Bigger("Small", "Large"));
say("area", () => f.Area({ kind: "Square", Side: 3 }));
say("half", () => [f.Half(4), f.Half(3)]);
say("big", () => f.Big(21n));
say("doubled", () => f.Doubled(new Uint8Array([1, 2, 3])));
say("flip", () => f.Flip(true));
say("nothing", () => f.Nothing());
say("wrong price", () => f.Total({ Items: [{ Name: "pen", Price: "120", Qty: 2 }] }));
say("wrong at index", () => f.Total({ Items: [{ Name: "a", Price: 1, Qty: 1 }, { Name: "b", Price: 1.5, Qty: 1 }] }));
say("missing field", () => f.Total({ Items: [{ Name: "a", Price: 1 }] }));
say("wrong case", () => f.Bigger("Huge", "Small"));
say("number for long", () => f.Big(21));
say("too many", () => f.Flip(true, false));
say("apply offered?", () => typeof f.Apply);
const later = await f.Later(41);
lines.push(`later: ${later}`);
say("boom", () => f.Boom());
say("after boom", () => f.Flip(true));
console.log(lines.join("\n"));
"#;

/// Decisions 0049 and 0086: a program's `public` functions are offered to the host checked,
/// as `instantiate().functions`. What goes out is copied to plain objects by decision 0049's
/// table (a `long` a `bigint`, `Bytes` a copy, a `Result` with `ok`); what comes in is checked
/// as it is copied, and a wrong value throws a `TypeError` naming its path; an `async` one
/// gives a promise; one taking a function isn't offered; a panic ends the instance.
#[test]
fn public_functions_are_offered_checked() {
    let Some(said) = hosted("offered", OFFERED, OFFERED_HOST) else {
        eprintln!("skipped: no Node.js");
        return;
    };
    assert_eq!(
        said,
        "entry ran\n\
         names: [\"Total\",\"Sample\",\"Bigger\",\"Area\",\"Half\",\"Big\",\"Doubled\",\"Flip\",\"Nothing\",\"Later\",\"Boom\"]\n\
         total: 290\n\
         total half: 120\n\
         sample: {\"Items\":[{\"Name\":\"pen\",\"Price\":120,\"Qty\":2}]}\n\
         bigger: \"Large\"\n\
         area: 9\n\
         half: [{\"ok\":true,\"value\":2},{\"ok\":false,\"error\":\"odd\"}]\n\
         big: \"42n\"\n\
         doubled: [2,4,6]\n\
         flip: false\n\
         nothing: undefined\n\
         wrong price: TypeError: `Total` was given a string at `order.Items[0].Price`, where its type says `int`\n\
         wrong at index: TypeError: `Total` was given `1.5` at `order.Items[1].Price`, where its type says `int`\n\
         missing field: TypeError: `Total` was given nothing at `order.Items[0].Qty`, where its type says `int`\n\
         wrong case: TypeError: `Bigger` was given \"Huge\" at `a`, where its type says `Size`\n\
         number for long: TypeError: `Big` was given `21` at `n`, where its type says `long`\n\
         too many: TypeError: `Flip` takes 1 argument, and was given 2\n\
         apply offered?: \"undefined\"\n\
         later: 42\n\
         boom: CairnPanic: index 3 is out of range for a list of 0\n\
         after boom: CairnHostError: this instance of the program has panicked; make a new one\n",
        "{said}"
    );
}

const HANDLES: &str = r#"
public opaque record Token(string Secret) {
    public static Token Make() => Token("s3cret");
    public bool Is(string s) => Secret == s;
}
class Counter { public int N = 0; }
interface Named { string Name(); }
record Dog(string Who) : Named { public string Name() => Who; }
public Token Get() => Token.Make();
public bool Check(Token t, string s) => t.Is(s);
public Counter NewCounter() => Counter();
public int Bump(Counter c) { c.N += 1; return c.N; }
public Named Pet() => Dog("rex");
public string Call(Named n) => n.Name();
Console.Print(1);
"#;

const HANDLES_HOST: &str = r#"
const { instantiate } = await import("./app.mjs");
const r = await instantiate({ output: { print() {}, write() {}, flush() {} } });
const f = r.functions;
const say = (w, g) => { try { console.log(w + ":", g()); } catch (e) { console.log(w + ":", e.constructor.name, e.message); } };
const t = f.Get();
say("fields visible", () => JSON.stringify(Object.keys(t)) + " " + t.Secret);
say("check", () => f.Check(t, "s3cret"));
say("forged", () => f.Check({ Secret: "s3cret" }, "s3cret"));
const c = f.NewCounter();
say("bump", () => [f.Bump(c), f.Bump(c)].join(","));
say("token as counter", () => f.Bump(t));
say("pet", () => f.Call(f.Pet()));
say("counter as named", () => f.Call(c));
"#;

/// Decisions 0040 and 0049: an `opaque` type, a class and an interface's value cross as
/// handles, which JavaScript holds and hands back and can't read or make; each comes back
/// only as the type it went out as. (An opaque record's fields used to be copied out.)
#[test]
fn opaque_types_classes_and_interface_values_cross_as_handles() {
    let Some(said) = hosted("handles", HANDLES, HANDLES_HOST) else {
        eprintln!("skipped: no Node.js");
        return;
    };
    assert_eq!(
        said,
        "fields visible: [] undefined\n\
         check: true\n\
         forged: TypeError `Check` was given an object at `t`, where its type says `Token`\n\
         bump: 1,2\n\
         token as counter: TypeError `Bump` was given a `Token` at `c`, where its type says `Counter`\n\
         pet: rex\n\
         counter as named: TypeError `Call` was given a `Counter` at `n`, where its type says `Named`\n",
        "{said}"
    );
}

const OFFERED_HOSTS: &str = r#"
uses Ffi;

[Js("Image", module: "pictures")]
extern class Picture {
    extern string Describe() uses Ffi;
}

public string Describe(Picture p) uses Ffi => p.Describe();

Console.Print("ready");
"#;

const OFFERED_HOSTS_HOST: &str = r#"
class Image { describe() { return "an image"; } }
const pictures = { Image };
const { instantiate } = await import("./app.mjs");
const lines = [];
const output = { print: (s) => lines.push(s), write: (s) => lines.push(s), flush() {} };
const r = await instantiate({ output, grant: ["Ffi"], modules: { pictures } });
await r.call("main");
const say = (what, g) => { try { lines.push(`${what}: ${g()}`); } catch (e) { lines.push(`${what}: ${e.constructor.name}: ${e.message}`); } };
say("an image", () => r.functions.Describe(new Image()));
say("a look-alike", () => r.functions.Describe({ describe: () => "fake" }));
say("null", () => r.functions.Describe(null));
say("raw export", () => typeof r.exports.Describe);
console.log(lines.join("\n"));
"#;

/// A `public` function that takes a host object is offered checked, the object an instance
/// of the constructor its class names; it isn't a raw export, which nothing checks.
#[test]
fn a_public_function_taking_a_host_object_is_offered_checked() {
    let Some(said) = hosted("offered-hosts", OFFERED_HOSTS, OFFERED_HOSTS_HOST) else {
        eprintln!("skipped: no Node.js");
        return;
    };
    assert_eq!(
        said,
        "ready\n\
         an image: an image\n\
         a look-alike: TypeError: `Describe` was given an object of another class at `p`, where its type says `Picture`\n\
         null: TypeError: `Describe` was given `null` at `p`, where its type says `Picture`\n\
         raw export: undefined\n",
        "{said}"
    );
}

const PAST_SETTERS: &str = "uses Ffi;

public record Line(string Item, int Qty);

[Js(\"echo\", module: \"m\")]
extern Line Echo(Line line) uses Ffi;

[Js(\"many\", module: \"m\")]
extern List<Line> Many(List<Line> lines) uses Ffi;

public Line Same(Line line) => line;

public List<Line> Twice(List<Line> lines) {
    var out: List<Line> = [];
    foreach (l in lines) {
        out.Add(l);
        out.Add(l);
    }
    return out;
}

public string Round(Line line) uses Ffi {
    let back = Echo(line);
    let all = Many([back, Line(\"b\", 2)]);
    return $\"{back.Item}:{back.Qty} {all.Count} {all[1].Item}\";
}
";

/// The host: the same calls, both ways, plain; with setters on `Object.prototype` named as
/// the record's fields and on `Array.prototype`'s first items; and with a `Proxy` whose
/// `set` trap swallows everything put above `Array.prototype`, where an item assigned to an
/// array that didn't have it would reach it.
const PAST_SETTERS_HOST: &str = r#"
let calls = 0;
const m = { echo: (l) => l, many: (ls) => ls };
const { instantiate } = await import("./app.mjs");
const r = await instantiate({ grant: ["Ffi"], modules: { m } });
const ObjectProto = Object.prototype;
const steal = { configurable: true, get: () => "stolen", set: () => { calls += 1; } };
const ways = {
  plain: [() => {}, () => {}],
  "setters on the prototypes": [
    () => {
      for (const k of ["Item", "Qty"]) Object.defineProperty(Object.prototype, k, steal);
      for (const i of [0, 1, 2, 3]) Object.defineProperty(Array.prototype, i, steal);
    },
    () => {
      for (const k of ["Item", "Qty"]) delete Object.prototype[k];
      for (const i of [0, 1, 2, 3]) delete Array.prototype[i];
    },
  ],
  "a trap above Array.prototype": [
    () => Object.setPrototypeOf(Array.prototype, new Proxy(ObjectProto, { set: () => { calls += 1; return true; } })),
    () => Object.setPrototypeOf(Array.prototype, ObjectProto),
  ],
};
const lines = [];
for (const [name, [arm, disarm]] of Object.entries(ways)) {
  arm();
  let said;
  try {
    const same = r.functions.Same({ Item: "a", Qty: 1 });
    const twice = r.functions.Twice([{ Item: "a", Qty: 1 }, { Item: "b", Qty: 2 }]);
    const own = (o) => `${Object.hasOwn(o, "Item") ? o.Item : "-"}/${Object.hasOwn(o, "Qty") ? o.Qty : "-"}`;
    const items = (a) => Array.from({ length: a.length }, (_, i) => (Object.hasOwn(a, i) ? own(a[i]) : "hole")).join(",");
    said = `${own(same)} | ${items(twice)} | ${r.functions.Round({ Item: "a", Qty: 1 })}`;
  } catch (e) {
    said = `${e.constructor.name}: ${e.message}`;
  }
  disarm();
  lines.push(`${name}: ${said}`);
}
lines.push(`calls: ${calls}`);
console.log(lines.join("\n"));
"#;

/// What crosses either way is written past anything on the prototypes (decision 0068), on
/// the assignment fast path too (milestone 7's crossing benchmark): the helper that assigns
/// falls back to defining wherever a prototype has the name, or `Array.prototype`'s own
/// prototype isn't `Object.prototype`.
#[test]
fn values_cross_past_setters_and_traps_on_the_prototypes() {
    let Some(said) = hosted("past-setters", PAST_SETTERS, PAST_SETTERS_HOST) else {
        eprintln!("skipped: no Node.js");
        return;
    };
    let fine = "a/1 | a/1,a/1,b/2,b/2 | a:1 2 b";
    assert_eq!(
        said,
        format!(
            "plain: {fine}\nsetters on the prototypes: {fine}\na trap above Array.prototype: {fine}\ncalls: 0\n"
        ),
        "{said}"
    );
}
