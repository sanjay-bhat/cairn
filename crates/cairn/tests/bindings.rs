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
