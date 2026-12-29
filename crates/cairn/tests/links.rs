//! What `cairn` makes goes into a file of its own, never through a link (Phase 7's audit, 7-7).
//! A copied project brings its links with it. One named as the file made of it could lead
//! anywhere, and what is written there holds text that the project's author chose.
//! `scripts/test-npm.mjs` holds npm's command to the same.
#![cfg(unix)]

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Copied(PathBuf);

impl Drop for Copied {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

impl Copied {
    /// A project in a folder of its own, beside which `there` is, if it is anything.
    fn new(name: &str, there: Option<&str>) -> Copied {
        let base = std::env::temp_dir().join(format!("cairn-links-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&base).ok();
        std::fs::create_dir_all(base.join("p/src")).unwrap();
        let it = Copied(base);
        it.write(
            "p/cairn.toml",
            "[package]\nname = \"p\"\nversion = \"0.1.0\"\n",
        );
        it.write(
            "p/src/main.crn",
            "/// Theirs to say.\npublic int F(int a) => a;\nConsole.Print(\"hi\");\n",
        );
        it.write("p/tools.json", "{\"tools\":[{\"name\":\"look\",\"description\":\"Looks.\",\"inputSchema\":{\"type\":\"object\",\"properties\":{}}}]}");
        if let Some(text) = there {
            it.write("outside", text);
        }
        it
    }

    fn write(&self, path: &str, text: &str) {
        std::fs::write(self.0.join(path), text).unwrap();
    }

    fn outside(&self) -> Option<String> {
        std::fs::read(self.0.join("outside"))
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    fn cairn(&self, args: &[&str]) -> (Option<i32>, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_cairn"))
            .args(args)
            .current_dir(self.0.join("p"))
            .output()
            .unwrap();
        let said = [out.stdout, out.stderr].concat();
        (
            out.status.code(),
            String::from_utf8_lossy(&said).into_owned(),
        )
    }
}

/// Every command that makes a file, with the names of what it makes.
const MAKES: [(&[&str], &[&str]); 6] = [
    (
        &["build", "."],
        &[
            "p.wasm",
            "p.mjs",
            "p.d.mts",
            "p.lines-in.map",
            "p.lines-out.map",
        ],
    ),
    (
        &["build", "src/main.crn", "-o", "out.wasm"],
        &["out.wasm", "out.mjs", "out.d.mts"],
    ),
    (&["types", "src/main.crn"], &["src/main.crn.d.ts"]),
    (&["tools", "shop", "tools.json"], &["shop.tools.crn"]),
    (
        &["tools", "shop", "tools.json", "-o", "src/shop.crn"],
        &["src/shop.crn"],
    ),
    (&["init", "--agent"], &["AGENTS.md"]),
];

#[test]
fn nothing_made_goes_through_a_link() {
    // What the link leads to: nothing yet, an empty file, somebody's, and one of Cairn's own.
    let mine = "// Written by `cairn` from other.crn\n// Loader written by `cairn build`\n";
    for (n, there) in [None, Some(""), Some("mine\n"), Some(mine)]
        .into_iter()
        .enumerate()
    {
        for (args, files) in MAKES {
            for file in files {
                let p = Copied::new(&format!("{n}-{}", file.replace('/', "-")), there);
                let up = if file.contains('/') {
                    "../../outside"
                } else {
                    "../outside"
                };
                let link = p.0.join("p").join(file);
                symlink(up, &link).unwrap();
                let (code, said) = p.cairn(args);
                assert_eq!(p.outside().as_deref(), there, "{args:?}, {file}: {said}");
                assert_eq!(code, Some(1), "{args:?}, {file}: {said}");
                assert!(
                    said.contains(&format!("{file} is a link, and `cairn {}", args[0])),
                    "{args:?}: {said}"
                );
                assert!(is_link(&link), "{args:?} took {file} away");
                // Nothing else of it was made either.
                let made = std::fs::read_dir(p.0.join("p")).unwrap().count();
                assert_eq!(
                    made,
                    3 + usize::from(!file.contains('/')),
                    "{args:?}, {file}"
                );
            }
        }
    }
}

/// And each of them makes its files where there is no link.
#[test]
fn what_is_made_where_there_is_no_link() {
    for (args, files) in MAKES {
        let p = Copied::new(&format!("none-{}-{}", args[0], args.len()), None);
        let (code, said) = p.cairn(args);
        assert_eq!(code, Some(0), "{args:?}: {said}");
        for file in files.iter().filter(|f| !f.ends_with(".map")) {
            assert!(p.0.join("p").join(file).is_file(), "{args:?}: no {file}");
        }
    }
}

/// `fmt` and `fix` look through a project, and what a link in it leads to isn't the project's.
#[test]
fn a_projects_links_are_neither_formatted_nor_fixed() {
    let text =
        "namespace P;\npublic int   G( int a )=>a;\npublic int H() { var x: int = 1; return x; }\n";
    for args in [&["fmt", "."][..], &["fmt", "src"], &["fix", "."], &["fix"]] {
        let p = Copied::new(&args.join("-").replace('.', "here"), Some(text));
        symlink("../../outside", p.0.join("p/src/x.crn")).unwrap();
        let (_, said) = p.cairn(args);
        assert_eq!(p.outside().as_deref(), Some(text), "{args:?}: {said}");
    }
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}
