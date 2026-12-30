//! The packages a program uses (decision 0145): the lines of `[dependencies]`, and the one
//! project that a program's files make with those of its packages. Pure, as `manifest.rs` is:
//! the native command reads the folders from disk and the compiler built for npm is handed
//! them, and both make the same project.

use crate::broken::Broken;
use crate::manifest::{is_name, Found, Manifest};
use crate::project::{pascal, Layout, Member, Package, Role};
use std::collections::{HashMap, HashSet};

/// A line of `[dependencies]`: `slugs = { path = "../slugs" }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Dependency {
    /// The package's name, as its own `cairn.toml` has it.
    pub name: String,
    /// Its folder, from the folder of the `cairn.toml` that has the line.
    pub path: String,
}

/// The package that `d`, a line of the `cairn.toml` that `shown` names, leads to: its name and
/// its folder. `at` is that folder, if it has a `cairn.toml`, and `own` that of the file with
/// the line, both written as `Read::folder` is.
pub fn leads(
    d: &Dependency,
    at: Option<String>,
    own: &str,
    shown: &str,
) -> Result<(String, String), Broken> {
    let why = match at {
        Some(at) if at != own => return Ok((d.name.clone(), at)),
        Some(_) => "leads to this project itself".to_string(),
        None => format!(
            "is `{}`, and there is no `cairn.toml` there: the path is written from this file's folder",
            d.path
        ),
    };
    let said = format!("{shown}: `{}` in `[dependencies]` {why}", d.name);
    Err(Broken::new(shown, said))
}

/// Reads a line of `[dependencies]`.
pub fn line(line: &str) -> Result<Dependency, String> {
    let shape = |name: &str| {
        format!("a line of `[dependencies]` names a package and its folder: `{name} = {{ path = \"../{}\" }}`", bare(name))
    };
    let unquote = |s: &str| {
        let s = s.trim();
        let inner = s.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
        inner.map(str::to_string)
    };
    let Some((key, value)) = line.split_once('=') else {
        return Err(shape("slugs"));
    };
    let name = unquote(key).unwrap_or_else(|| key.trim().to_string());
    if !is_package(&name) {
        return Err(format!(
            "`{name}` in `[dependencies]` isn't a package's name: lower-case letters, digits, `-`, `_` and `.`, maybe after a scope, like `slugs` or `\"@acme/slugs\"`"
        ));
    }
    let shown = match key.trim().starts_with('"') {
        true => format!("\"{name}\""),
        false => name.clone(),
    };
    let table = (value.trim().strip_prefix('{')).and_then(|v| v.strip_suffix('}'));
    let table = table.ok_or_else(|| shape(&shown))?;
    let mut path = None;
    for part in table.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (key, value) = part.split_once('=').ok_or_else(|| shape(&shown))?;
        let value = unquote(value).ok_or_else(|| shape(&shown))?;
        match key.trim() {
            "path" if path.is_some() => {
                return Err(format!("`path` is there twice in `{name}`'s line of `[dependencies]`"))
            }
            "path" => path = Some(value),
            other => {
                return Err(format!(
                    "`{other}` in `{name}`'s line of `[dependencies]` isn't one Cairn reads: it reads `path`"
                ))
            }
        }
    }
    let path = path
        .filter(|p| !p.is_empty())
        .ok_or_else(|| shape(&shown))?;
    Ok(Dependency { name, path })
}

/// A name that a package others use can have: as npm's registry takes one.
pub fn is_package(name: &str) -> bool {
    let part = |p: &str| {
        !p.is_empty()
            && p.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
            && p.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_.".contains(c))
            && !p.contains("..")
    };
    name.len() <= 100
        && match name.strip_prefix('@') {
            Some(rest) => rest
                .split_once('/')
                .is_some_and(|(scope, name)| part(scope) && part(name)),
            None => part(name),
        }
}

/// A package's name without its scope: `slugs` of `@acme/slugs`. What a build's files are
/// called.
pub fn bare(name: &str) -> &str {
    let name = name.trim_matches('"');
    name.rsplit('/').next().unwrap_or(name)
}

/// The root namespace that a package's name gives: `Slugs` for `slugs`, and `Acme.Slugs` for
/// `@acme/slugs`.
pub fn namespace_of(name: &str) -> String {
    let name = name.strip_prefix('@').unwrap_or(name);
    name.split('/').map(pascal).collect::<Vec<_>>().join(".")
}

/// A package as it was read: its folder, which is what makes it the one it is, its manifest,
/// the files under its `src/`, and what it uses itself.
pub struct Read {
    /// Its folder, written one way whoever names it.
    pub folder: String,
    /// Its `cairn.toml`, as a message shows it.
    pub shown: String,
    pub manifest: Manifest,
    pub files: Vec<Found>,
    /// Each package of its `[dependencies]`: the name there, and its folder.
    pub uses: Vec<(String, String)>,
}

/// `layout`, the program's own, with its packages. `uses` is what its `cairn.toml`, which
/// `shown` names, has under `[dependencies]`: each name, and the folder it leads to.
/// `packages` has every folder that `uses` or a package leads to, once.
pub fn join(
    mut layout: Layout,
    uses: &[(String, String)],
    shown: &str,
    packages: Vec<Read>,
) -> Result<Layout, Broken> {
    let number: HashMap<&str, usize> = (packages.iter().enumerate())
        .map(|(i, p)| (p.folder.as_str(), i + 1))
        .collect();
    let mut all: Vec<Package> = Vec::new();
    for p in &packages {
        let name = &p.manifest.name;
        let root = namespace_of(name);
        if !is_package(name) || !root.split('.').all(is_name) {
            return Err(Broken::new(&p.shown, format!(
                "{}: `{name}` can't be used by another package under this name: lower-case letters, digits, `-`, `_` and `.`, maybe after a scope, like `slugs` or `@acme/slugs`",
                p.shown
            )));
        }
        // Names are given out once, by whoever keeps the packages, and namespaces by nobody.
        // So a package has the one its name gives, and two packages never have the same.
        if let Some(own) = p.manifest.namespace.as_ref().filter(|n| **n != root) {
            return Err(Broken::new(&p.shown, format!(
                "{}: the package `{name}` has `namespace = \"{own}\"`, and a package that others use has the namespace its name gives, `{root}`, so that no two have one: take the line out, or give the package the name",
                p.shown
            )));
        }
        if let Some(other) = all.iter().position(|o| o.name == *name) {
            return Err(Broken::new(
                &p.shown,
                format!(
                    "two packages are called `{name}`, {} and {}, and a program has one of each",
                    packages[other].shown, p.shown
                ),
            ));
        }
        all.push(Package {
            name: name.clone(),
            root,
            needed_by: Vec::new(),
        });
    }
    let own = (0, shown, uses);
    let theirs = packages.iter().enumerate();
    let theirs = theirs.map(|(i, p)| (i + 1, p.shown.as_str(), p.uses.as_slice()));
    for (from, shown, uses) in std::iter::once(own).chain(theirs) {
        for (name, folder) in uses {
            let Some(&to) = number.get(folder.as_str()) else {
                return Err(Broken::new(
                    shown,
                    format!("{shown}: the package `{name}` wasn't read"),
                ));
            };
            let theirs = &mut all[to - 1];
            if theirs.name != *name {
                return Err(Broken::new(shown, format!(
                    "{shown}: `{name}` in `[dependencies]` leads to a package that calls itself `{}`: write that name",
                    theirs.name
                )));
            }
            if !theirs.needed_by.contains(&from) {
                theirs.needed_by.push(from);
            }
        }
    }
    if let Some(circle) = circle(&all) {
        let first = circle[0];
        return Err(Broken::new(
            &packages[first].shown,
            format!(
                "packages use each other in a circle: {}. What both need belongs in a third",
                circle
                    .iter()
                    .chain([&first])
                    .map(|i| format!("`{}`", all[*i].name))
                    .collect::<Vec<_>>()
                    .join(" uses ")
            ),
        ));
    }
    for (i, p) in packages.into_iter().enumerate() {
        let mut theirs = crate::manifest::layout(&p.manifest, p.files, &p.shown)?;
        for m in &mut theirs.members {
            m.package = i + 1;
        }
        let offered = theirs.members.into_iter();
        // A package's own program and its tests are its own: nobody runs them but it.
        layout
            .members
            .extend(offered.filter(|m| m.role == Role::Source));
    }
    one_package_each(&layout.members, &all, shown)?;
    if layout.members.len() > crate::diag::MAX_USER_FILES {
        return Err(Broken::new(
            shown,
            format!(
                "{shown}: this project has {} files with those of its packages, and the most a program can have is {}",
                layout.members.len(),
                crate::diag::MAX_USER_FILES
            ),
        ));
    }
    layout.packages = all;
    Ok(layout)
}

/// Refuses a namespace that two packages have, or the program and a package: `Acme.Slugs`
/// is the package `@acme/slugs`, and what a program called `acme` has in a folder `slugs`.
fn one_package_each(members: &[Member], all: &[Package], shown: &str) -> Result<(), Broken> {
    let mut of: HashMap<&str, &Member> = HashMap::new();
    for m in members {
        let first = *of.entry(m.namespace.as_str()).or_insert(m);
        if first.package == m.package {
            continue;
        }
        let whose = |m: &Member| match m.package.checked_sub(1) {
            Some(k) => format!("the package `{}`", all[k].name),
            None => {
                let folder = m.path.rsplit_once('/').map_or(".", |(folder, _)| folder);
                format!("the program, in `{folder}`")
            }
        };
        return Err(Broken::new(
            shown,
            format!(
                "{shown}: the namespace `{}` is that of {} and of {}: give a folder another name",
                m.namespace,
                whose(first),
                whose(m)
            ),
        ));
    }
    Ok(())
}

/// Packages that use each other in a circle, by their places in `all`, if any do.
fn circle(all: &[Package]) -> Option<Vec<usize>> {
    // Each package's own: who it uses.
    let uses: Vec<Vec<usize>> = (0..all.len())
        .map(|from| {
            let needs = |p: &Package| p.needed_by.contains(&(from + 1));
            (0..all.len()).filter(|&to| needs(&all[to])).collect()
        })
        .collect();
    fn from(
        at: usize,
        uses: &[Vec<usize>],
        way: &mut Vec<usize>,
        done: &mut HashSet<usize>,
    ) -> Option<Vec<usize>> {
        if let Some(i) = way.iter().position(|&w| w == at) {
            return Some(way[i..].to_vec());
        }
        if !done.insert(at) {
            return None;
        }
        way.push(at);
        let found = uses[at].iter().find_map(|&to| from(to, uses, way, done));
        way.pop();
        found
    }
    let mut done = HashSet::new();
    (0..all.len()).find_map(|p| from(p, &uses, &mut Vec::new(), &mut done))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest;

    #[test]
    fn a_line_names_a_package_and_its_folder() {
        let is = |name: &str, path: &str| {
            Ok(Dependency {
                name: name.into(),
                path: path.into(),
            })
        };
        assert_eq!(
            line("slugs = { path = \"../slugs\" }"),
            is("slugs", "../slugs")
        );
        assert_eq!(
            line("\"@acme/slugs\" = {path=\"p\",}"),
            is("@acme/slugs", "p")
        );
        for (wrong, why) in [
            ("slugs", "names a package and its folder"),
            ("slugs = \"../slugs\"", "names a package and its folder"),
            ("slugs = { }", "names a package and its folder"),
            ("slugs = { path = \"\" }", "names a package and its folder"),
            (
                "slugs = { path = ../slugs }",
                "names a package and its folder",
            ),
            (
                "slugs = { path = \"a\", path = \"b\" }",
                "`path` is there twice",
            ),
            ("slugs = { git = \"a\" }", "`git` in `slugs`'s line"),
            ("Slugs = { path = \"a\" }", "isn't a package's name"),
            ("\"@acme\" = { path = \"a\" }", "isn't a package's name"),
            ("\"a/b\" = { path = \"a\" }", "isn't a package's name"),
            ("\"../a\" = { path = \"a\" }", "isn't a package's name"),
        ] {
            let said = line(wrong).expect_err(wrong);
            assert!(said.contains(why), "{wrong}: {said}");
        }
    }

    #[test]
    fn a_name_gives_a_namespace_and_a_file_name() {
        for (name, namespace, file) in [
            ("slugs", "Slugs", "slugs"),
            ("two-words", "TwoWords", "two-words"),
            ("@acme/slugs", "Acme.Slugs", "slugs"),
        ] {
            assert_eq!(namespace_of(name), namespace);
            assert_eq!(bare(name), file);
        }
    }

    /// A package `name` in the folder `/name` that uses `uses`, with one file.
    fn read(name: &str, uses: &[&str]) -> Read {
        let shown = format!("{name}/cairn.toml");
        let mut toml = format!("[package]\nname = \"{name}\"\n[dependencies]\n");
        for u in uses {
            toml += &format!("{u} = {{ path = \"../{u}\" }}\n");
        }
        Read {
            folder: format!("/{name}"),
            manifest: manifest::read(&toml, &shown).unwrap(),
            files: ["src/a.crn", "src/main.crn", "tests/t.crn"]
                .iter()
                .map(|f| Found {
                    folders: Vec::new(),
                    path: format!("{name}/{f}"),
                    folder: format!("{name}/src"),
                    test: f.starts_with("tests"),
                })
                .collect(),
            uses: uses
                .iter()
                .map(|u| (u.to_string(), format!("/{u}")))
                .collect(),
            shown,
        }
    }

    fn joined(uses: &[&str], packages: Vec<Read>) -> Result<Layout, String> {
        let own = read("own", uses);
        let layout = manifest::layout(&own.manifest, own.files, &own.shown).unwrap();
        join(layout, &own.uses, &own.shown, packages).map_err(|b| b.to_string())
    }

    #[test]
    fn a_package_gives_its_source_and_nothing_else() {
        // `b` is used twice, and is one package.
        let all = vec![read("a", &["b"]), read("b", &[])];
        let layout = joined(&["a", "b"], all).unwrap();
        let theirs: Vec<&str> = (layout.members.iter().filter(|m| m.package != 0))
            .map(|m| m.path.as_str())
            .collect();
        assert_eq!(theirs, ["a/src/a.crn", "b/src/a.crn"]);
        assert_eq!(layout.own().count(), 3);
        assert_eq!(layout.packages[1].needed_by, [0, 1]);
        assert!(layout.is_a_packages("b/src/a.crn") && !layout.is_a_packages("own/src/a.crn"));
    }

    #[test]
    fn what_no_program_can_be_made_of_is_refused() {
        let circle = vec![read("a", &["b"]), read("b", &["c"]), read("c", &["b"])];
        let said = joined(&["a"], circle).unwrap_err();
        assert!(said.contains("`b` uses `c` uses `b`"), "{said}");
        let mut twin = read("a", &[]);
        twin.folder = "/elsewhere".into();
        let mut second = read("b", &[]);
        second.uses = vec![("a".into(), "/elsewhere".into())];
        let said = joined(&["a", "b"], vec![read("a", &[]), second, twin]).unwrap_err();
        assert!(said.contains("two packages are called `a`"), "{said}");
        let said = joined(&["a", "b"], vec![read("a", &[])]).unwrap_err();
        assert!(said.contains("the package `b` wasn't read"), "{said}");
    }
}
