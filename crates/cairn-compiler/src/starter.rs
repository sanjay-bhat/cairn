//! `cairn new`: the starters (decisions 0049 and 0086), each a working project kept in the
//! repository under `templates/`, named there for itself (`edge-starter`). `cairn new edge
//! shop` gives the same files with the folder's name in its place. Pure, so the native
//! command and the one from npm write the same files: each writes what this gives.

/// The edge worker's starter: `templates/edge/`, every file of it.
const EDGE: &[(&str, &str)] = &[
    (
        "cairn.toml",
        include_str!("../../../templates/edge/cairn.toml"),
    ),
    (
        "src/handler.crn",
        include_str!("../../../templates/edge/src/handler.crn"),
    ),
    (
        "src/main.crn",
        include_str!("../../../templates/edge/src/main.crn"),
    ),
    (
        "tests/handler.crn",
        include_str!("../../../templates/edge/tests/handler.crn"),
    ),
    (
        "worker.mjs",
        include_str!("../../../templates/edge/worker.mjs"),
    ),
    (
        "wrangler.toml",
        include_str!("../../../templates/edge/wrangler.toml"),
    ),
    (
        "package.json",
        include_str!("../../../templates/edge/package.json"),
    ),
    (
        "README.md",
        include_str!("../../../templates/edge/README.md"),
    ),
    (
        ".gitignore",
        include_str!("../../../templates/edge/.gitignore"),
    ),
    // npm runs no package's install script here (decision 0068), whoever installs it.
    (".npmrc", include_str!("../../../templates/edge/.npmrc")),
];

/// The starters, by the name `cairn new` takes, and what each one is.
pub const KINDS: &[(&str, &str)] = &[("edge", "an edge worker, for Cloudflare Workers")];

/// Where Cairn's releases are, each with the npm package as a file.
pub const RELEASES: &str = "https://github.com/sanjay-bhat/cairn/releases";

/// What the template calls itself, which the project's name replaces.
const PLACEHOLDER: &str = "edge-starter";

/// The files of the starter `kind` for a project called `name`, each a path and its text.
/// `version` is the compiler's, which the project's `package.json` asks for. A name is
/// what a worker and an npm package may be called: lower-case letters, digits and `-`,
/// starting with a letter.
pub fn starter(kind: &str, name: &str, version: &str) -> Result<Vec<(String, String)>, String> {
    let files = match kind {
        "edge" => EDGE,
        _ => {
            let kinds: Vec<String> = KINDS
                .iter()
                .map(|(k, what)| format!("`{k}`, {what}"))
                .collect();
            return Err(format!(
                "there is no starter `{kind}`: there is {}",
                kinds.join("; ")
            ));
        }
    };
    let ok = name.len() <= 63
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.ends_with('-');
    if !ok {
        return Err(format!(
            "`{name}` can't name the project: it becomes the worker's and the package's name, so it is lower-case letters, digits and `-`, starting with a letter, as `my-worker`"
        ));
    }
    // The manifest has to make a project: a name whose namespace is a standard one's isn't.
    let manifest = EDGE[0].1.replace(PLACEHOLDER, name);
    crate::manifest::manifest(&manifest)
        .map_err(|why| format!("`{name}` can't name the project: {why}"))?;
    // The package of this very version, from npm: exact, so everyone on the project gets the
    // compiler it was made with. A version is on npm only once a person has approved it, so
    // the starter's README says what to do when this one isn't there yet. A build of no
    // release asks for any.
    let asked = if version.is_empty() || version == "0.0.0" {
        "*"
    } else {
        version
    };
    Ok(files
        .iter()
        .map(|(path, text)| {
            let text = text.replace(PLACEHOLDER, name);
            let text = if *path == "package.json" {
                text.replace(
                    "\"cairn-lang\": \"*\"",
                    &format!("\"cairn-lang\": \"{asked}\""),
                )
            } else if *path == "cairn.toml" {
                text.replace(
                    "cairn = \"0.0.0\"",
                    &format!("cairn = \"{}\"", line(version)),
                )
            } else {
                text
            };
            (path.to_string(), text)
        })
        .collect())
}

/// The `cairn` a project made by `version` asks for: that very version, the oldest the
/// project is known to work with, since a later `0.1.x` may add what it uses (decision 0108).
fn line(version: &str) -> &str {
    if version.is_empty() {
        "0.0.0"
    } else {
        version
    }
}

/// What `cairn new` says when it has made the project in `folder`: what it is, and what to
/// type next.
pub fn made(kind: &str, folder: &str) -> String {
    let what = KINDS
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or("a project", |(_, w)| w);
    format!(
        "Made {folder}, {what}. Next:\n\n  cd {folder}\n  npm install --ignore-scripts\n  npm test          # its tests, with no network\n  npm run dev       # it, on your machine\n\nIf npm doesn't have this version of `cairn-lang` yet, README.md says what to do.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A database holds people's data, and so does each copy of it: whoever starts from one of
    /// these keeps all of them out of git.
    #[test]
    fn every_gitignore_we_give_leaves_out_a_database_and_its_copies() {
        let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |p: &str| std::fs::read_to_string(top.join(p)).unwrap();
        let page = read("docs/database.md");
        let shown = page.split("```text file=.gitignore\n").nth(1).unwrap();
        for (of, text) in [
            ("templates/edge", read("templates/edge/.gitignore").as_str()),
            ("17-orders", &read("examples/17-orders/.gitignore")),
            ("18-help-desk", &read("examples/18-help-desk/.gitignore")),
            ("docs/database.md", shown.split("```").next().unwrap()),
        ] {
            for line in "*.db *.db-wal *.db-shm *.db-journal *.backup-* *.partial*".split(' ') {
                assert!(text.lines().any(|l| l == line), "{of} has no `{line}`");
            }
        }
    }

    #[test]
    fn the_edge_starter_is_named_for_its_project() {
        let files = starter("edge", "shop", "0.0.90").unwrap();
        assert_eq!(files.len(), EDGE.len());
        let all: String = files.iter().map(|(_, t)| t.as_str()).collect();
        assert!(
            !all.contains(PLACEHOLDER),
            "the template's own name is left"
        );
        let text = |p: &str| files.iter().find(|(f, _)| f == p).unwrap().1.clone();
        assert!(text("cairn.toml").contains("name = \"shop\""));
        assert!(text("cairn.toml").contains("cairn = \"0.0.90\""));
        assert_eq!(line("0.1.3"), "0.1.3");
        assert_eq!(line(""), "0.0.0");
        assert_eq!(line("0.0.0"), "0.0.0");
        assert!(text("worker.mjs").contains("import compiled from \"./shop.wasm\";"));
        assert!(text("wrangler.toml").starts_with("name = \"shop\"\n"));
        // From npm, and that version exactly: no address, no range.
        assert!(text("package.json").contains("\"cairn-lang\": \"0.0.90\""));
        assert!(text("README.md").contains("cairn-lang@latest"));
        assert!(starter("edge", "shop", "0.0.0")
            .unwrap()
            .iter()
            .any(|(p, t)| p == "package.json" && t.contains("\"cairn-lang\": \"*\"")));
    }

    #[test]
    fn a_name_that_cant_be_a_worker_or_a_kind_that_isnt_is_refused() {
        for name in [
            "Shop",
            "my_shop",
            "1shop",
            "shop-",
            "",
            "a b",
            &"x".repeat(64),
        ] {
            assert!(
                starter("edge", name, "")
                    .unwrap_err()
                    .contains("can't name the project"),
                "{name}"
            );
        }
        // `std` would make the namespace `Std`, the standard library's.
        assert!(starter("edge", "std", "").is_err());
        assert!(starter("web", "shop", "")
            .unwrap_err()
            .contains("there is no starter `web`"));
    }
}
