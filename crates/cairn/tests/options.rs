//! What a host may say as it starts a built program: `instantiate`'s options, with `cairn`
//! run as a process. One that nothing reads is refused by name (decision 0141), since a
//! misspelt limit held a program to nothing; one that this program has no use for isn't.
//! Needs Node.js; without it these tests say so and pass.

use std::process::Command;

fn node() -> String {
    std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into())
}

/// Builds `program` and says how `instantiate` takes each of `options`: `ran`, or why not.
fn said(name: &str, program: &str, options: &[&str]) -> Option<Vec<String>> {
    let version = Command::new(node()).arg("--version").output();
    if !version.is_ok_and(|o| o.status.success()) {
        eprintln!("skipped: no Node.js");
        return None;
    }
    let dir = std::env::temp_dir().join(format!("cairn-options-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.crn"), program).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(["build", "p.crn", "-o", "p.wasm"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let host = format!(
        "import {{ instantiate, CairnHostError }} from \"./p.mjs\";
const output = {{ print() {{}}, write() {{}}, flush() {{}} }};
// What an object inherits is no option of anybody's, known or not.
Object.prototype.stpes = 5;
for (const options of [{}]) {{
  try {{
    await instantiate(options);
    console.log(\"ran\");
  }} catch (e) {{
    console.log(`${{e instanceof CairnHostError ? \"refused\" : e.name}}: ${{e.message}}`);
  }}
}}
",
        options.join(", ")
    );
    std::fs::write(dir.join("host.mjs"), host).unwrap();
    let run = Command::new(node())
        .arg("host.mjs")
        .current_dir(&dir)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&run.stdout).into_owned();
    assert!(
        run.status.success(),
        "{text}{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    assert_eq!(lines.len(), options.len(), "{text}");
    Some(lines)
}

#[test]
fn an_option_nobody_reads_is_refused_and_one_not_needed_isnt() {
    let options = [
        "undefined",
        "null",
        "{}",
        "{ output }",
        // This program asks no model, reads no file and serves nobody: a host says them anyway.
        "{ output, llm: {}, files: { folder: \"/srv\" }, database: { file: \"a.db\" }, args: [\"a\"], input: \"\", trace() {}, serve: { listen: false }, env: {}, log() {}, logLevel: \"off\" }",
        "{ output, step: 5 }",
        "{ output, Grant: [\"Net\"] }",
        "{ output, stpes: undefined }",
        "{ output, [Symbol(\"steps\")]: 5 }",
        "Object.defineProperty({ output }, \"step\", { value: 5 })",
        "{ output, asks: () => {} }",
        "{ output, evals: {} }",
        "[\"Net\"]",
        "\"Net\"",
    ];
    let Some(said) = said("plain", "Console.Print(\"hello\");\n", &options) else {
        return;
    };
    assert_eq!(said[..5], ["ran"; 5]);
    let named = [
        "step",
        "Grant",
        "stpes",
        "Symbol(steps)",
        "step",
        "asks",
        "evals",
        "0",
        "0",
    ];
    for ((option, said), name) in options[5..].iter().zip(&said[5..]).zip(named) {
        assert!(
            said.starts_with(&format!(
                "refused: `instantiate` has no `{name}`: it takes `grant`, `modules`, "
            )),
            "{option}: {said}"
        );
        // The loader's own aren't offered.
        assert!(!said.contains("`seated`"), "{said}");
    }
}

#[test]
fn so_is_one_inside_an_option() {
    let serving =
        "using Std.Http;\nuses Serve;\nawait Http.Serve(request => Response.Text(\"hello\"));\n";
    let options = [
        "{ output, grant: [\"Serve\"], serve: { listen: false, maxBody: 1024, hosts: [\"a.test\"], fresh: true } }",
        "{ output, grant: [\"Serve\"], serve: { listen: false, maxbody: 1024 } }",
        "{ output, grant: [\"Serve\"], serve: { listen: false, maxBody: \"1mb\" } }",
        "{ output, grant: [\"Serve\"], serve: { listen: false, instances: 0 } }",
        // One that isn't listed is an option as well: it was looked at, and then left out.
        "Object.defineProperty({ output, grant: [\"Serve\"] }, \"serve\", { value: { listen: false, maxbody: 1024 } })",
    ];
    if let Some(said) = said("serve", serving, &options) {
        assert_eq!(said[0], "ran");
        assert!(
            said[1].starts_with(
                "refused: `serve` has no `maxbody`: it takes `listen`, `hosts`, `fresh`, "
            ),
            "{}",
            said[1]
        );
        assert_eq!(
            said[2],
            "refused: `serve.maxBody` is a whole number, 1 or more"
        );
        assert_eq!(said[4], said[1]);
        assert_eq!(
            said[3],
            "refused: `serve.instances` is a whole number, 1 or more"
        );
    }
    let reading =
        "using Std.Fs;\nuses Fs.Read;\nConsole.Print(await Fs.ReadText(\"data/a.txt\"));\n";
    let options = [
        "{ output, grant: [\"Fs.Read(./data)\"], files: { foldr: \"/srv\" } }",
        "{ output, grant: [\"Fs.Read(./data)\"], database: { flie: \"a.db\" } }",
    ];
    if let Some(said) = said("files", reading, &options) {
        assert_eq!(
            said,
            [
                "refused: `files` has no `foldr`: it takes `folder`, `program`",
                "refused: `database` has no `flie`: it takes `file`, `root`, `seconds`",
            ]
        );
    }
    let sending = "using Std.Env;\nusing Std.Http;\nuses Net, Env;\nlet key = Env.Secret(\"KEY\").Unwrap();\nConsole.Print((await Http.Get(\"https://a.test/\", auth: Auth.Bearer(key))) is Ok(_));\n";
    let options = ["{ output, grant: [\"Net(a.test)\"], secrets: { KEY: { to: \"a.test\", headr: \"x-api-key\" } } }"];
    if let Some(said) = said("secret", sending, &options) {
        assert_eq!(
            said,
            ["refused: the secret `KEY` has no `headr`: it takes `to`, `header`, `value`"]
        );
    }
}
