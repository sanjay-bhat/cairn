//! Finding a project on disk (decision 0039): the nearest `cairn.toml`, the files under its
//! `src/` and `tests/`, and the namespace each folder gives.

use cairn_compiler::project::{pascal, Layout, Member, Role};
use std::path::{Component, Path, PathBuf};

/// A project found on disk.
#[derive(Debug)]
pub struct Found {
    /// The folder that holds `cairn.toml`.
    pub root: PathBuf,
    /// The package's name, from its manifest.
    pub name: String,
    /// Its files, each by the path the commands report it under.
    pub layout: Layout,
    /// What its manifest grants a run and a test run (decision 0063).
    pub run_grant: Vec<String>,
    pub test_grant: Vec<String>,
    /// The JavaScript modules its manifest lists, and where each comes from.
    pub modules: Vec<(String, String)>,
}

/// What Phase 4 reads of `cairn.toml`: two keys under `[package]`, and what a run and a
/// test run are granted (decision 0063).
#[derive(Debug, Default, PartialEq)]
pub struct Manifest {
    pub name: String,
    /// `[package]`'s `version`, which log records carry (decision 0073).
    pub version: Option<String>,
    pub namespace: Option<String>,
    /// `[run]`'s `grant`: the capabilities `cairn run` gives the project's program.
    pub run_grant: Vec<String>,
    /// `[test]`'s `grant`: the capabilities `cairn test` gives tests that allow themselves
    /// one.
    pub test_grant: Vec<String>,
    /// `[modules]`: each JavaScript module the bindings may name, and where it comes from:
    /// a file in the project (`./js/shapes.mjs`) or an npm package's name (decision 0063).
    pub modules: Vec<(String, String)>,
}

/// One `[modules]` line: `"shapes" = "./js/shapes.mjs"`. Keys may be bare or quoted.
fn module_line(line: &str) -> Result<Option<(String, String)>, String> {
    let Some((key, value)) = line.split_once('=') else {
        return Ok(None);
    };
    let unquote = |s: &str| {
        let s = s.trim();
        s.strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .map(str::to_string)
    };
    let key = unquote(key).unwrap_or_else(|| key.trim().to_string());
    let Some(value) = unquote(value) else {
        return Err(format!(
            "`{key}` in `[modules]` must be text in double quotes: an npm package's name, or a file in the project such as \"./js/{key}.mjs\""
        ));
    };
    if key.is_empty() || value.is_empty() {
        return Err("a line of `[modules]` names a module and where it comes from".into());
    }
    if value.starts_with('/') || value.split('/').any(|part| part == "..") {
        return Err(format!(
            "`{key}` in `[modules]` leads out of the project: a file is written from the project's folder, as \"./js/{key}.mjs\""
        ));
    }
    Ok(Some((key, value)))
}

/// Capabilities as a host is told them: `Net,Db.Read`. Each must be one that exists.
pub fn capabilities(list: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for name in list.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        let id = cairn_compiler::syntax::ast::Ident {
            name: name.to_string(),
            span: cairn_compiler::diag::Span::new(0, 0),
        };
        if let Err(d) = cairn_compiler::check::symbols::capability(&id) {
            let hint = d.notes.first().map_or(String::new(), |n| format!(" ({n})"));
            return Err(format!("{}{hint}", d.message));
        }
        if !out.iter().any(|c| c == name) {
            out.push(name.to_string());
        }
    }
    Ok(out)
}

/// `grant = ["Net", "Db.Read"]`: the list, from what follows the `=`.
fn grant_list(table: &str, value: &str) -> Result<Vec<String>, String> {
    let shape = || {
        format!("`grant` in `[{table}]` must be a list of capabilities on one line, like `grant = [\"Net\"]`, not `{value}`")
    };
    let inner = value
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .ok_or_else(shape)?;
    let mut names = Vec::new();
    for part in inner.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let name = part
            .strip_prefix('"')
            .and_then(|p| p.strip_suffix('"'))
            .ok_or_else(shape)?;
        names.push(name);
    }
    capabilities(&names.join(",")).map_err(|why| format!("in `[{table}]`'s `grant`, {why}"))
}

/// Reads `name` and `namespace` from a manifest's `[package]` table. The rest of the file
/// (dependencies, `uses`, `[llm]`) belongs to later phases and is let pass.
pub fn manifest(text: &str) -> Result<Manifest, String> {
    let mut m = Manifest::default();
    let mut table = String::new();
    let mut name = None;
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if let Some(rest) = line.strip_prefix('[') {
            table = rest.trim_end_matches(']').trim().to_string();
            continue;
        }
        if table == "modules" {
            if let Some((name, from)) = module_line(line)? {
                if m.modules.iter().any(|(n, _)| *n == name) {
                    return Err(format!("`{name}` is in `[modules]` twice"));
                }
                m.modules.push((name, from));
            }
            continue;
        }
        if table == "run" || table == "test" {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim() == "grant" {
                    let list = grant_list(&table, value.trim())?;
                    match table.as_str() {
                        "run" => m.run_grant = list,
                        _ => m.test_grant = list,
                    }
                }
            }
            continue;
        }
        if table != "package" {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        let text = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .map(str::to_string);
        match (key.trim(), text) {
            ("name", Some(v)) => name = Some(v),
            ("namespace", Some(v)) => m.namespace = Some(v),
            ("version", Some(v)) => m.version = Some(v),
            ("name" | "namespace", None) => {
                return Err(format!(
                    "`{}` in `[package]` must be text in double quotes, not `{value}`",
                    key.trim()
                ))
            }
            _ => {}
        }
    }
    m.name = name.ok_or("it has no `name` under `[package]`")?;
    let root = m.namespace.clone().unwrap_or_else(|| pascal(&m.name));
    if !root.split('.').all(is_name) {
        return Err(match &m.namespace {
            Some(n) => format!(
                "`namespace = \"{n}\"` isn't a namespace: each part is a name such as `Acme`"
            ),
            None => format!(
                "the name `{}` gives no namespace: add `namespace = \"...\"` under `[package]`",
                m.name
            ),
        });
    }
    let first = root.split('.').next().unwrap_or_default();
    if cairn_compiler::project::prelude_name(first) {
        return Err(format!(
            "the root namespace `{first}` is the name of the standard `{first}`, which every file already has: add `namespace = \"...\"` under `[package]` with another name"
        ));
    }
    Ok(m)
}

/// A name a namespace's part can be: letters, digits and `_`, not starting with a digit.
fn is_name(part: &str) -> bool {
    let mut chars = part.chars();
    chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && chars.all(|c| c.is_alphanumeric() || c == '_')
}

/// The folder of the nearest `cairn.toml` at or above `start`, looking no higher than a
/// folder that holds a `.git`.
pub fn root_above(start: &Path) -> Option<PathBuf> {
    let start = std::fs::canonicalize(start).ok()?;
    let mut dir = if start.is_dir() {
        Some(start.as_path())
    } else {
        start.parent()
    };
    while let Some(d) = dir {
        if d.join("cairn.toml").is_file() {
            return Some(d.to_path_buf());
        }
        if d.join(".git").exists() {
            return None;
        }
        dir = d.parent();
    }
    None
}

/// `to`, as someone standing in `from` would write it. Both are absolute.
pub fn relative(from: &Path, to: &Path) -> String {
    let (a, b): (Vec<Component>, Vec<Component>) =
        (from.components().collect(), to.components().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in same..a.len() {
        out.push("..");
    }
    for part in &b[same..] {
        out.push(part);
    }
    out.to_string_lossy().replace('\\', "/")
}

/// Every `.crn` file under `dir`, with the folders between `dir` and it.
fn walk(dir: &Path, folders: &mut Vec<String>, out: &mut Vec<(Vec<String>, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.starts_with('.') {
            continue;
        }
        // A link isn't followed, as `cairn fmt` doesn't follow one: it could lead out of
        // the project, or round in a circle that names namespaces without end.
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            // A folder with a manifest of its own is another project.
            if path.join("cairn.toml").is_file() {
                continue;
            }
            folders.push(name);
            walk(&path, folders, out);
            folders.pop();
        } else if name.ends_with(".crn") {
            out.push((folders.clone(), path));
        }
    }
}

/// The project whose `cairn.toml` is in `root`: its manifest, and its files in the order
/// that numbers them.
pub fn load(root: &Path) -> Result<Found, String> {
    let root =
        std::fs::canonicalize(root).map_err(|e| format!("can't read {}: {e}", root.display()))?;
    let cwd = std::env::current_dir()
        .and_then(std::fs::canonicalize)
        .unwrap_or_else(|_| root.clone());
    let toml = root.join("cairn.toml");
    let shown = relative(&cwd, &toml);
    let text = std::fs::read_to_string(&toml).map_err(|e| format!("can't read {shown}: {e}"))?;
    let m = manifest(&text).map_err(|why| format!("{shown}: {why}"))?;
    let root_space = m.namespace.clone().unwrap_or_else(|| pascal(&m.name));

    let mut members = Vec::new();
    // Which folder gave each namespace, to catch two that give the same one.
    let mut gave: std::collections::HashMap<String, Vec<String>> = Default::default();
    for (top, test) in [("src", false), ("tests", true)] {
        // A project's files are inside its folder: a `src` that is a link to somewhere
        // else would let a tool kept to one folder read another.
        let linked =
            std::fs::symlink_metadata(root.join(top)).is_ok_and(|m| m.file_type().is_symlink());
        if linked {
            return Err(format!(
                "{shown}: `{top}` is a link, and a project's files have to be inside its own folder"
            ));
        }
        let mut files = Vec::new();
        walk(&root.join(top), &mut Vec::new(), &mut files);
        for (folders, path) in files {
            let mut namespace = root_space.clone();
            for folder in &folders {
                let part = pascal(folder);
                if !is_name(&part) {
                    return Err(format!(
                        "the folder `{}` can't be a namespace: name it with letters, digits, `_` or `-`, not starting with a digit",
                        relative(&cwd, path.parent().unwrap_or(&root))
                    ));
                }
                namespace.push('.');
                namespace.push_str(&part);
            }
            if !test {
                let folder = folders.join("/");
                let all = gave.entry(namespace.clone()).or_default();
                if !all.contains(&folder) {
                    all.push(folder);
                }
            }
            let role = match (test, folders.is_empty(), path.file_name()) {
                (true, _, _) => Role::Test,
                (false, true, Some(n)) if n == "main.crn" => Role::Entry,
                _ => Role::Source,
            };
            members.push(Member {
                path: relative(&cwd, &path),
                namespace,
                role,
            });
        }
    }
    if let Some((namespace, folders)) = gave.iter().find(|(_, f)| f.len() > 1) {
        let mut folders = folders.clone();
        folders.sort();
        return Err(format!(
            "{shown}: the folders `src/{}` both give the namespace `{namespace}`: rename one",
            folders.join("` and `src/")
        ));
    }
    if members.len() > cairn_compiler::diag::MAX_PROJECT_FILES {
        return Err(format!(
            "{shown}: this project has {} files, and the most a project can have is {}",
            members.len(),
            cairn_compiler::diag::MAX_PROJECT_FILES
        ));
    }
    Ok(Found {
        root,
        layout: Layout {
            modules: Some(m.modules.iter().map(|(n, _)| n.clone()).collect()),
            root: root_space,
            members,
            package: Some((m.name.clone(), m.version.clone().unwrap_or_default())),
        },
        name: m.name,
        run_grant: m.run_grant,
        test_grant: m.test_grant,
        modules: m.modules,
    })
}

/// What the project's namespaces offer, as declarations without bodies (decision 0040):
/// `cairn check --emit interface` and the `interface` tool of `cairn mcp`. `under` is
/// the files and folders asked about, or none for the whole project; `read` gives a
/// member's text. The entry file and the files under `tests/` offer nothing. A file
/// that can't be read or parsed is left out, and named.
pub fn interface_text(
    found: &Found,
    under: &[PathBuf],
    public_only: bool,
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<String, String> {
    let wanted: Vec<PathBuf> = under
        .iter()
        .map(|p| std::fs::canonicalize(p).map_err(|e| format!("can't read {}: {e}", p.display())))
        .collect::<Result<_, _>>()?;
    let mut spaces: std::collections::BTreeMap<&str, String> = Default::default();
    let mut any = false;
    for m in &found.layout.members {
        if m.role != Role::Source {
            continue;
        }
        let real = std::fs::canonicalize(&m.path).unwrap_or_else(|_| PathBuf::from(&m.path));
        if !wanted.is_empty() && !wanted.iter().any(|w| real.starts_with(w)) {
            continue;
        }
        any = true;
        let text = read(&m.path).ok_or_else(|| format!("can't read {}", m.path))?;
        let (file, diags) = cairn_compiler::syntax::parse_file(&text);
        if diags.iter().any(|d| d.is_error()) {
            return Err(format!("{} has syntax errors: fix them first", m.path));
        }
        let offered = cairn_compiler::syntax::outline::declarations(&file, public_only);
        let space = spaces.entry(m.namespace.as_str()).or_default();
        if !offered.is_empty() {
            if !space.is_empty() {
                space.push('\n');
            }
            space.push_str(&offered);
        }
    }
    if !any {
        return Err(
            "nothing there offers an interface: it is what a namespace's files under `src/` offer other files, and the entry file and test files offer none"
                .into(),
        );
    }
    let mut out = String::new();
    for (namespace, text) in spaces {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("namespace {namespace}\n\n"));
        out.push_str(if text.is_empty() {
            "// nothing other files can use\n"
        } else {
            &text
        });
    }
    Ok(out)
}

/// The project a file would belong to: the root of the nearest one above it, if the file
/// is under that project's `src/` or `tests/`, and the path the project knows the file
/// by. The project isn't read: `load` does that.
pub fn root_of(file: &Path) -> Option<(PathBuf, String)> {
    let root = root_above(file)?;
    let real = std::fs::canonicalize(file).ok()?;
    let inside = ["src", "tests"]
        .iter()
        .any(|top| real.starts_with(root.join(top)));
    if !inside {
        return None;
    }
    let cwd = std::env::current_dir()
        .and_then(std::fs::canonicalize)
        .unwrap_or_else(|_| root.clone());
    Some((root, relative(&cwd, &real)))
}

/// The project a file belongs to: the nearest one above it, if the file is under that
/// project's `src/` or `tests/`. Any other file is a program of one file.
pub fn of_file(file: &Path) -> Result<Option<(Found, String)>, String> {
    let Some((root, path)) = root_of(file) else {
        return Ok(None);
    };
    let found = load(&root)?;
    Ok(found.layout.index(&path).is_some().then_some((found, path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_gives_a_name_and_a_namespace() {
        let m = manifest("[package]\nname = \"acme-support\"  # the package\nversion = \"0.3.0\"\nuses = [\"Net\"]\n\n[dependencies]\nname = \"not this one\"\n").unwrap();
        assert_eq!(
            m,
            Manifest {
                name: "acme-support".into(),
                version: Some("0.3.0".into()),
                namespace: None,
                ..Manifest::default()
            }
        );
        let m = manifest("[package]\nname = \"acme-support\"\nnamespace = \"Acme\"\n").unwrap();
        assert_eq!(m.namespace.as_deref(), Some("Acme"));
        assert!(manifest("[package]\nversion = \"1\"\n")
            .unwrap_err()
            .contains("no `name`"));
        assert!(manifest("[package]\nname = acme\n")
            .unwrap_err()
            .contains("double quotes"));
        assert!(manifest("[package]\nname = \"9lives\"\n")
            .unwrap_err()
            .contains("gives no namespace"));
        // A root namespace named after a standard module would take its place.
        for name in ["math", "console", "std", "option"] {
            assert!(manifest(&format!("[package]\nname = \"{name}\"\n"))
                .unwrap_err()
                .contains("the name of the standard"));
        }
        assert!(
            manifest("[package]\nname = \"x\"\nnamespace = \"Assert.Tools\"\n")
                .unwrap_err()
                .contains("`Assert`")
        );
        assert!(
            manifest("[package]\nname = \"a\"\nnamespace = \"Acme.9\"\n")
                .unwrap_err()
                .contains("isn't a namespace")
        );
    }

    #[test]
    fn a_project_is_found_from_any_file_in_it() {
        let base = std::env::temp_dir().join(format!("cairn-project-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let write = |rel: &str, text: &str| {
            let path = base.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(".git/HEAD", "");
        write(
            "app/cairn.toml",
            "[package]\nname = \"acme-support\"\nnamespace = \"Acme\"\n",
        );
        write("app/src/main.crn", "Console.Print(1);\n");
        write("app/src/money.crn", "");
        write("app/src/order_lines/total.crn", "");
        write("app/tests/order_lines/total.crn", "");
        write("app/scripts/once.crn", "");
        write(
            "app/src/vendored/cairn.toml",
            "[package]\nname = \"other\"\n",
        );
        write("app/src/vendored/src/x.crn", "");
        write("loose.crn", "");

        let found = load(&base.join("app")).unwrap();
        let seen: Vec<(String, &str, Role)> = found
            .layout
            .members
            .iter()
            .map(|m| {
                let rel = m.path.rsplit("app/").next().unwrap().to_string();
                (rel, m.namespace.as_str(), m.role)
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("src/main.crn".to_string(), "Acme", Role::Entry),
                ("src/money.crn".to_string(), "Acme", Role::Source),
                (
                    "src/order_lines/total.crn".to_string(),
                    "Acme.OrderLines",
                    Role::Source
                ),
                (
                    "tests/order_lines/total.crn".to_string(),
                    "Acme.OrderLines",
                    Role::Test
                ),
            ]
        );
        // A file under `src/` or `tests/` belongs to the project; any other is on its own.
        assert!(of_file(&base.join("app/src/order_lines/total.crn"))
            .unwrap()
            .is_some());
        assert!(of_file(&base.join("app/tests/order_lines/total.crn"))
            .unwrap()
            .is_some());
        assert!(of_file(&base.join("app/scripts/once.crn"))
            .unwrap()
            .is_none());
        // Nothing is looked for above a folder that holds a `.git`.
        assert!(of_file(&base.join("loose.crn")).unwrap().is_none());
        // A folder with its own manifest is its own project.
        let inner = of_file(&base.join("app/src/vendored/src/x.crn"))
            .unwrap()
            .unwrap();
        assert_eq!(inner.0.layout.members.len(), 1);
        assert_eq!(inner.0.layout.members[0].namespace, "Other");

        // Two folders that give one namespace.
        write("app/src/order-lines/more.crn", "");
        let why = load(&base.join("app")).unwrap_err();
        assert!(
            why.contains("both give the namespace `Acme.OrderLines`"),
            "{why}"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
