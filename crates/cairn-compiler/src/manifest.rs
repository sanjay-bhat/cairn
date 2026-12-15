//! `cairn.toml` as Phase 4 reads it, and the project its files make (decision 0039). Pure:
//! the native command line reads the files from disk and the compiler built for npm is handed
//! them by its JavaScript, and both make the same project from them.

use crate::project::{pascal, Layout, Member, Role};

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
        let id = crate::syntax::ast::Ident {
            name: name.to_string(),
            span: crate::diag::Span::new(0, 0),
        };
        if let Err(d) = crate::check::symbols::capability(&id) {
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
    if crate::project::prelude_name(first) {
        return Err(format!(
            "the root namespace `{first}` is the name of the standard `{first}`, which every file already has: add `namespace = \"...\"` under `[package]` with another name"
        ));
    }
    Ok(m)
}

/// A name a namespace's part can be: letters, digits and `_`, not starting with a digit.
pub fn is_name(part: &str) -> bool {
    let mut chars = part.chars();
    chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && chars.all(|c| c.is_alphanumeric() || c == '_')
}

/// A `.crn` file found under a project's `src/` or `tests/`: the folders between that and
/// it, its path as the commands report it, its folder's path, and whether it is a test.
pub struct Found {
    pub folders: Vec<String>,
    pub path: String,
    pub folder: String,
    pub test: bool,
}

/// The project a manifest and its files make (decision 0039): each file's namespace from its
/// folders, the entry `src/main.crn`, the files under `tests/` tests, in the order given,
/// which numbers them. `shown` names the manifest in a message. Pure, so the compiler built
/// for npm makes a project from what its JavaScript read, as the native one does from disk.
pub fn layout(m: &Manifest, files: Vec<Found>, shown: &str) -> Result<Layout, String> {
    let root_space = m.namespace.clone().unwrap_or_else(|| pascal(&m.name));
    let mut members = Vec::new();
    // Which folder gave each namespace, to catch two that give the same one.
    let mut gave: std::collections::HashMap<String, Vec<String>> = Default::default();
    for f in files {
        let mut namespace = root_space.clone();
        for folder in &f.folders {
            let part = pascal(folder);
            if !is_name(&part) {
                return Err(format!(
                    "the folder `{}` can't be a namespace: name it with letters, digits, `_` or `-`, not starting with a digit",
                    f.folder
                ));
            }
            namespace.push('.');
            namespace.push_str(&part);
        }
        if !f.test {
            let folder = f.folders.join("/");
            let all = gave.entry(namespace.clone()).or_default();
            if !all.contains(&folder) {
                all.push(folder);
            }
        }
        let file_name = f.path.rsplit('/').next().unwrap_or(&f.path);
        let role = match (f.test, f.folders.is_empty(), file_name) {
            (true, _, _) => Role::Test,
            (false, true, "main.crn") => Role::Entry,
            _ => Role::Source,
        };
        members.push(Member {
            path: f.path,
            namespace,
            role,
        });
    }
    if let Some((namespace, folders)) = gave.iter().find(|(_, f)| f.len() > 1) {
        let mut folders = folders.clone();
        folders.sort();
        return Err(format!(
            "{shown}: the folders `src/{}` both give the namespace `{namespace}`: rename one",
            folders.join("` and `src/")
        ));
    }
    if members.len() > crate::diag::MAX_USER_FILES {
        return Err(format!(
            "{shown}: this project has {} files, and the most a project can have is {}",
            members.len(),
            crate::diag::MAX_USER_FILES
        ));
    }
    Ok(Layout {
        modules: Some(m.modules.iter().map(|(n, _)| n.clone()).collect()),
        root: root_space,
        members,
        package: Some((m.name.clone(), m.version.clone().unwrap_or_default())),
    })
}
