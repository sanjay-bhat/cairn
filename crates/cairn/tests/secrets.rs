//! Settings, secrets and the hosts a run may reach (decision 0100): the attacks of
//! `tests/host/secrets.crn` on the built program, and `cairn run`'s own options and
//! manifest. Needs Node.js 24 or later; without it these tests say so and pass.
//! `CAIRN_BLESS=1` records `secrets.txt`, which `scripts/test-hosts.mjs` holds Deno and Bun
//! to as well.

use std::path::{Path, PathBuf};
use std::process::Command;

fn node() -> Option<String> {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let out = Command::new(&node)
        .args(["-p", "process.versions.node.split('.')[0]"])
        .output()
        .ok()?;
    let major: u32 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
    (major >= 24).then_some(node)
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cairn-secrets-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn cairn(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> (Option<i32>, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cairn"));
    command
        .args(args)
        .current_dir(dir)
        .envs(env.iter().copied());
    let out = command.output().unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// Builds `tests/host/<name>.crn`, runs it under `<name>.mjs`, and holds what that prints to
/// `<name>.txt`.
fn attack(name: &str) {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    let host = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/host");
    let dir = folder(name);
    let program = host.join(format!("{name}.crn"));
    let (code, _, err) = cairn(
        &dir,
        &[
            "build",
            "--no-opt",
            &program.to_string_lossy(),
            "-o",
            &format!("{name}.wasm"),
        ],
        &[],
    );
    assert_eq!(code, Some(0), "{err}");
    let script = format!("{name}.mjs");
    std::fs::rename(dir.join(&script), dir.join(format!("{script}.loader.mjs"))).unwrap();
    std::fs::copy(host.join(&script), dir.join(&script)).unwrap();
    let run = |fetched: &[&str]| {
        let out = Command::new(&node)
            .arg(&script)
            .args(fetched)
            .current_dir(&dir)
            .output()
            .unwrap();
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    };
    let got = run(&[]);
    if name == "secrets" {
        assert_eq!(
            run(&["fetched"]),
            got,
            "a host that has used `fetch` itself"
        );
    }
    std::fs::remove_dir_all(&dir).ok();
    let path = host.join(format!("{name}.txt"));
    if std::env::var_os("CAIRN_BLESS").is_some() {
        std::fs::write(&path, got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(got, want, "{name}.txt (CAIRN_BLESS=1 records it)");
}

#[test]
fn a_key_goes_to_its_host_and_nowhere_else() {
    attack("secrets");
}

/// Phase 5's security audit, 5-4 to 5-7 and 5-10.
#[test]
fn a_key_nobody_asked_for_is_hidden_in_every_way_it_is_written() {
    attack("unasked");
}

/// A top-level value read before the program's own statements set it was 0, or a null pointer,
/// in a page and on a server alike, and nothing said so (the newcomer's test of 24 December
/// 2026, decision 0119).
#[test]
fn a_function_called_before_the_values_it_needs_are_set_says_so() {
    attack("early");
}

/// The review before v0.1.0: on one Node a host's proxy was gone round, on another a name led
/// where it liked, and both in silence.
#[test]
fn what_a_host_connects_with_is_kept_and_names_are_still_checked() {
    attack("host-agents");
}

/// The review of those fixes: a pattern made of a key grew with each name it was sent under,
/// and one too long to compile was quoted, the key first, in the engine's error.
#[test]
fn hiding_a_key_costs_its_host_little_and_tells_nothing() {
    attack("costly");
}

/// The review of 23 December 2026 (decision 0111): what a service shows a line at a time, under
/// another of its names, or in a header's name; and honest answers that come slowly.
#[test]
fn a_service_that_repeats_a_key_shows_none_of_it() {
    attack("echoes");
}

/// The search for a key by itself, in every way one is written and wherever an answer is cut
/// (`scripts/test-hiding.mjs`).
#[test]
fn a_key_is_found_however_it_is_written_and_cut() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/test-hiding.mjs");
    let out = Command::new(node).arg(script).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    let last: Vec<&str> = said.lines().rev().take(20).collect();
    let wrong = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{last:#?}\n{wrong}");
}

/// Which lists of pictures a page kit without `Net` sets, read as a browser reads them: it
/// drops a character from a host's name that JavaScript calls white space, so what looked
/// like this site and a word was one address elsewhere.
#[test]
fn a_list_of_pictures_names_only_this_site() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    };
    let loader = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../cairn-compiler/src/codegen/loader.mjs")
        .canonicalize()
        .unwrap();
    let script = r##"
const text = require("node:fs").readFileSync(process.argv[1], "utf8");
const code = /const DOM_PICTURE = .*/.exec(text)[0] + text.slice(text.indexOf("const domOwnSite ="), text.indexOf("// Whether CSS could name"));
const own = new Function("document", "location", `${code}; return domOwnSet;`)({ baseURI: "https://page.test/a/" }, { origin: "https://page.test" });
const yes = ["/a.png 1x, /b.png 2x", "a.png", "https://page.test/a.png 2x,b.png", "data:image/png;base64,iVBORw0KGgo= 1x"];
const no = ["//page.test\ufeff.evil.test/x", "//page.test\u00a0.evil.test/x 1x", "/a.png,//evil.test/b", "/a.png, //evil.test/b 2x", "a.png 1x,https://evil.test/", "/a,b //evil.test/c", ""];
console.log(yes.every(own), no.filter(own).length);
"##;
    let out = Command::new(node)
        .args(["-e", script])
        .arg(loader)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "true 0\n",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Phase 6's security audit, 6-1: the check that a model's key is no setting to grant went
/// with the code that asks models, so a program that asks none was given the key.
#[test]
fn a_models_key_is_no_setting_of_a_program_that_asks_none() {
    if node().is_none() {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    }
    let dir = folder("model-key");
    let source = "using Std.Env;\nuses Env;\nConsole.Print(Env.Get(\"DEMO_MODEL_KEY\"));\n";
    std::fs::write(dir.join("app.crn"), source).unwrap();
    let model = "fast=openai/demo key DEMO_MODEL_KEY";
    let args = [
        "run",
        "--grant",
        "Env(DEMO_MODEL_KEY)",
        "--model",
        model,
        "app.crn",
    ];
    let (code, out, err) = cairn(&dir, &args, &[("DEMO_MODEL_KEY", "sk_demo_not_a_real_key")]);
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!((code, out.as_str()), (Some(2), ""), "{err}");
    assert!(err.contains("leave out the grant"), "{err}");
    assert!(!err.contains("sk_demo"), "{err}");
}

const PROGRAM: &str = "using Std.Env;
uses Env;

Console.Print(Env.Get(\"PORT\"));
Console.Print(Env.Secret(\"API_KEY\"));
";

#[test]
fn a_run_is_told_its_settings_and_secrets_by_name() {
    if node().is_none() {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    }
    let dir = folder("run");
    std::fs::write(dir.join("app.crn"), PROGRAM).unwrap();
    let env = [("PORT", "8080"), ("API_KEY", "sk_live_do_not_show")];
    let run = |args: &[&str]| {
        let mut all = vec!["run"];
        all.extend(args);
        all.push("app.crn");
        let (code, out, err) = cairn(&dir, &all, &env);
        assert!(
            !out.contains("sk_live") && !err.contains("sk_live"),
            "{out}{err}"
        );
        (code, out, err)
    };
    let (code, _, err) = run(&[]);
    assert_eq!(code, Some(2));
    assert!(
        err.contains("`cairn run --grant \"Env(NAME)\" app.crn`"),
        "{err}"
    );
    assert!(err.contains("--secret STRIPE_KEY=api.stripe.com"), "{err}");
    let (code, out, err) = run(&[
        "--grant",
        "Env(PORT)",
        "--secret",
        "API_KEY=api.example.com",
    ]);
    assert_eq!(
        (code, out.as_str()),
        (Some(0), "Ok(\"8080\")\nOk(Secret(***))\n"),
        "{err}"
    );
    let (_, out, _) = run(&["--secret", "API_KEY=api.example.com in x-api-key"]);
    assert!(out.contains("isn't granted `Env(PORT)`"), "{out}");
    // What isn't a grant, said in words. The likeliest mistake with a secret is giving its
    // value, which no message repeats.
    for (args, why) in [
        (["--grant", "Env"], "`Env` is granted by name"),
        (["--grant", "Env()"], "doesn't name a setting"),
        (
            ["--grant", "Net(https://a.example)"],
            "without a scheme or a path",
        ),
        (["--grant", "Net(a.example:99999)"], "that isn't a port"),
        (
            ["--grant", "Net(*.com)"],
            "`*.` goes before a name with a dot in it",
        ),
        (
            ["--grant", "Clock(now)"],
            "only `Net`, `Env`, `Fs` and `Llm`",
        ),
        (
            ["--secret", "API_KEY=sk_live_do_not_show"],
            "never its value",
        ),
        (["--secret", "API_KEY"], "never its value"),
        (
            ["--secret", "sk_live_do-not-show"],
            "named as the environment variable",
        ),
    ] {
        let (code, _, err) = run(&args);
        assert_eq!(code, Some(2), "{args:?}: {err}");
        assert!(err.contains(why), "{args:?}: {err}");
    }
    // A project names them in its manifest.
    std::fs::create_dir_all(dir.join("shop/src")).unwrap();
    std::fs::write(dir.join("shop/src/main.crn"), PROGRAM).unwrap();
    let manifest = |secrets: &str| {
        std::fs::write(
            dir.join("shop/cairn.toml"),
            format!("[package]\nname = \"shop\"\n\n[run]\ngrant = [\"Env(PORT)\"]\n\n[run.secrets]\n{secrets}\n"),
        )
        .unwrap();
        cairn(&dir, &["run", "shop"], &env)
    };
    let (code, out, err) = manifest("API_KEY = \"api.example.com\"");
    assert_eq!(
        (code, out.as_str()),
        (Some(0), "Ok(\"8080\")\nOk(Secret(***))\n"),
        "{err}"
    );
    let (code, _, err) = manifest("API_KEY = \"sk_live_do_not_show\"");
    assert_ne!(code, Some(0));
    assert!(
        err.contains("never its value") && !err.contains("sk_live"),
        "{err}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// A test run granted one host reaches that one and no other: once it was given plain `Net`.
#[test]
fn a_test_run_reaches_only_the_hosts_it_is_granted() {
    if node().is_none() {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    }
    let dir = folder("test");
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for stream in server.incoming() {
            let Ok(mut s) = stream else { return };
            let _ = s.read(&mut [0; 4096]);
            let _ =
                s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nhi");
        }
    });
    std::fs::write(
        dir.join("t.crn"),
        format!(
            "using Std.Http;\nusing Std.Env;\n\n[Allow(Net)]\ntest \"the host\" {{\n    let r = await Http.Get(\"http://127.0.0.1:{port}/\");\n    Assert.True(r is Ok(_));\n}}\n\n[Allow(Net)]\ntest \"another\" {{\n    let r = await Http.Get(\"https://example.com/\");\n    Assert.True(r is Err(HttpError.Refused(_)));\n}}\n\n[Allow(Env)]\ntest \"a setting\" {{\n    Assert.Equal(Env.Get(\"PORT\").Unwrap(), \"8080\");\n}}\n"
        ),
    )
    .unwrap();
    let env = [("PORT", "8080")];
    let grant = format!("--grant=Net(127.0.0.1:{port}),Env(PORT)");
    let (code, out, err) = cairn(&dir, &["test", &grant, "t.crn"], &env);
    assert!(
        code == Some(0) && out.contains("3 tests: all passed"),
        "{out}{err}"
    );
    // The two that need what isn't granted aren't run, and the command to type says how.
    let (code, out, err) = cairn(&dir, &["test", "--grant", "Env(PORT)", "t.crn"], &env);
    assert!(
        code == Some(0) && out.contains("2 tests not run"),
        "{out}{err}"
    );
    let (_, out, _) = cairn(&dir, &["test", "t.crn"], &env);
    assert!(
        out.contains("--grant \"Env(NAME),Net\"") || out.contains("--grant \"Net,Env(NAME)\""),
        "{out}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// A key the host holds makes tags, seals or signs where the host said so and does nothing
/// else, nor is it sent; one that is for an address is no key for any of them (decision 0150).
#[test]
fn a_key_is_used_for_what_its_host_said() {
    if node().is_none() {
        eprintln!("skipped: no Node.js 24 or later");
        return;
    }
    const KEY: &str = "000102030405060708090a0b0c0d0e0f000102030405060708090a0b0c0d0e0f";
    let dir = folder("keys");
    let program = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/host/keys.crn");
    std::fs::copy(program, dir.join("keys.crn")).unwrap();
    let tried = |to: &str, key: &str| {
        let secret = format!("KEY={to}");
        let args = [
            "run",
            "--grant",
            "Random",
            "--grant",
            "Net(127.0.0.1:9)",
            "--secret",
            &secret,
            "keys.crn",
        ];
        let (code, out, err) = cairn(&dir, &args, &[("KEY", key)]);
        assert!(
            !format!("{out}{err}").contains(&key[..key.len().min(12)]),
            "{out}{err}"
        );
        (code, out, err)
    };
    // What each of the four did: made a tag, sealed and opened, signed, and was sent.
    let worked = |to: &str| {
        let (code, out, err) = tried(to, KEY);
        assert_eq!(code, Some(0), "{out}{err}");
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 4, "{out}");
        assert!(lines[3].starts_with("Refused("), "{out}");
        [
            "HmacKey(***) a4f309015ae56e68",
            "AeadKey(***) Ok(Some(\"hi\")) Err(Rejected)",
            "SigningKey(***) true",
        ]
        .iter()
        .zip(&lines)
        .map(|(want, line)| {
            assert!(
                line.starts_with(want) || line.starts_with("Refused("),
                "{out}"
            );
            line.starts_with(want)
        })
        .collect::<Vec<bool>>()
    };
    assert_eq!(worked("crypto:hmac"), [true, false, false]);
    assert_eq!(worked("crypto:seal"), [false, true, false]);
    assert_eq!(worked("crypto:sign"), [false, false, true]);
    assert_eq!(
        worked("crypto:hmac, api.example.com, crypto:seal"),
        [true, true, false]
    );
    assert_eq!(worked("api.example.com"), [false, false, false]);
    // One that could be guessed, and one that is no key.
    let (_, out, _) = tried("crypto:hmac,crypto:seal,crypto:sign", "swordfish");
    assert_eq!(out.matches("BadKey(").count(), 3, "{out}");
    assert!(out.contains("shorter than 16 bytes"), "{out}");
    for wrong in [
        "crypto:hmc",
        "crypto:",
        "crypto:HMAC",
        "crypto:hmac in x-key",
        "crypto",
    ] {
        let (code, out, err) = tried(wrong, KEY);
        assert_eq!(code, Some(2), "{wrong}: {out}{err}");
        assert!(err.contains("`--secret`"), "{err}");
    }
    std::fs::remove_dir_all(&dir).ok();
}
