//! `cairn build`'s `.d.mts` and `cairn types`'s `.crn.d.ts` (decisions 0049 and 0086): what
//! TypeScript is told a program's `public` functions take and give. The declarations are
//! held to the files beside the programs in `tests/types/` (`CAIRN_BLESS=1` records them);
//! where a TypeScript compiler is found, `use.mts` and `import.ts` are checked with it in
//! strict mode, each wrong call marked `@ts-expect-error`, so a declaration that let one
//! through fails here too.

use std::path::{Path, PathBuf};
use std::process::Command;

fn cairn(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

fn here() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/types")
}

/// A TypeScript compiler: `CAIRN_TSC`, or one installed under `tests/hosts`.
fn tsc() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("CAIRN_TSC") {
        return Some(PathBuf::from(p));
    }
    let p = here().join("../hosts/node_modules/typescript/bin/tsc");
    p.exists().then_some(p)
}

fn expect(name: &str, got: &str) {
    let path = here().join(name);
    if std::env::var("CAIRN_BLESS").is_ok_and(|v| v == "1") {
        std::fs::write(&path, got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(
        got,
        want,
        "{} differs; CAIRN_BLESS=1 records it after reading the diff",
        path.display()
    );
}

#[test]
fn typescript_is_told_what_the_functions_take_and_give() {
    let dir = std::env::temp_dir().join(format!("cairn-types-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for f in [
        "shop.crn",
        "handles.crn",
        "names.crn",
        "docs.crn",
        "gives-way.crn",
        "use.mts",
        "import.ts",
    ] {
        std::fs::copy(here().join(f), dir.join(f)).unwrap();
    }
    for f in ["shop.crn", "handles.crn", "docs.crn"] {
        let (ok, said) = cairn(&dir, &["build", f]);
        assert!(ok, "{said}");
    }
    let (ok, said) = cairn(&dir, &["types", "shop.crn"]);
    assert!(ok, "{said}");
    let (ok, said) = cairn(&dir, &["types", "names.crn"]);
    assert!(ok, "{said}");
    let (ok, said) = cairn(&dir, &["types", "gives-way.crn"]);
    assert!(ok, "{said}");
    let (ok, said) = cairn(&dir, &["types", "docs.crn"]);
    assert!(ok, "{said}");
    for (made, kept) in [
        ("shop.d.mts", "shop.d.mts.expected"),
        ("handles.d.mts", "handles.d.mts.expected"),
        ("shop.crn.d.ts", "shop.crn.d.ts.expected"),
        ("names.crn.d.ts", "names.crn.d.ts.expected"),
        ("docs.d.mts", "docs.d.mts.expected"),
        ("docs.crn.d.ts", "docs.crn.d.ts.expected"),
        ("gives-way.crn.d.ts", "gives-way.crn.d.ts.expected"),
    ] {
        expect(kept, &std::fs::read_to_string(dir.join(made)).unwrap());
    }
    // `--check`: up to date, then out of date.
    let (ok, said) = cairn(&dir, &["types", "--check", "shop.crn"]);
    assert!(ok, "{said}");
    std::fs::write(dir.join("shop.crn.d.ts"), "// edited\n").unwrap();
    let (ok, said) = cairn(&dir, &["types", "--check", "shop.crn"]);
    assert!(!ok && said.contains("out of date"), "{said}");
    cairn(&dir, &["types", "shop.crn"]);
    // TypeScript itself, where there is one.
    match tsc() {
        None => eprintln!("skipped the TypeScript check: no tsc (`npm ci --ignore-scripts` in tests/hosts, or set CAIRN_TSC)"),
        Some(tsc) => {
            // The awkward names' declarations, on their own, as a strict project reads them.
            let out = Command::new("node")
                .arg(&tsc)
                .args(["--noEmit", "--strict", "--target", "es2022", "--module", "esnext"])
                .arg("names.crn.d.ts")
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "names.crn.d.ts: {}",
                String::from_utf8_lossy(&out.stdout)
            );
            for (file, module) in [
                (
                    "use.mts",
                    ["--module", "nodenext", "--moduleResolution", "nodenext"],
                ),
                (
                    "import.ts",
                    ["--module", "esnext", "--moduleResolution", "bundler"],
                ),
            ] {
                let out = Command::new("node")
                    .arg(&tsc)
                    .args([
                        "--noEmit",
                        "--strict",
                        "--target",
                        "es2022",
                        "--skipLibCheck",
                        "--allowArbitraryExtensions",
                    ])
                    .args(module)
                    .arg(file)
                    .current_dir(&dir)
                    .output()
                    .unwrap();
                assert!(
                    out.status.success(),
                    "{file}: {}",
                    String::from_utf8_lossy(&out.stdout)
                );
            }
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_public_function_javascript_doesnt_get_is_named() {
    let dir = std::env::temp_dir().join(format!("cairn-left-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let build = |text: &str| {
        std::fs::write(dir.join("kit.crn"), text).unwrap();
        let (ok, said) = cairn(&dir, &["build", "kit.crn"]);
        assert!(ok, "{said}");
        let types = std::fs::read_to_string(dir.join("kit.d.mts")).unwrap();
        (said, types)
    };
    let one = "public int One() => 1;\n";
    let left = "public Deque<int> Queue(Deque<int> q) => q;\npublic T Same<T>(T x) => x;\n";
    let (said, types) = build(&format!("{one}{left}"));
    assert!(
        said.contains("except `Queue` (a `Deque<int>` doesn't cross), `Same` (it is generic)."),
        "{said}"
    );
    assert!(
        types.contains("//   Queue: a `Deque<int>` doesn't cross\n//   Same: it is generic\n"),
        "{types}"
    );
    let (said, _) = build(left);
    assert!(
        said.contains("JavaScript can't import what it makes `public`: `Queue`"),
        "{said}"
    );
    let (said, types) = build(one);
    assert!(
        said.contains("JavaScript can import its `public` functions.\n"),
        "{said}"
    );
    assert!(!types.contains("Not given"), "{types}");
    let (said, _) = build("int One() => 1;\n");
    assert!(
        said.contains("nothing to run, and it has no `public` function"),
        "{said}"
    );
    // A program that runs isn't there to be imported: it says nothing, and carries nothing.
    let (said, types) = build(&format!("{one}{left}Console.Print(One());\n"));
    assert!(
        said.contains("Run it with") && !types.contains("Not given"),
        "{said}{types}"
    );
    // One that uses something is run with it granted: the command said is one that works.
    let (said, _) =
        build("using Std.Time;\nuses Clock;\nConsole.Print(Time.Now() == Time.Now());\n");
    assert!(said.contains(".mjs --grant Clock`."), "{said}");
    let (said, _) = build(
        "[Js(\"Q\", module: \"m\")]\nextern int Q() uses Ffi;\nuses Ffi;\nConsole.Print(Q());\n",
    );
    assert!(
        said.contains(".mjs --grant Ffi --module m=<its file>`."),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
