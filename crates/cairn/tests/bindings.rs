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
