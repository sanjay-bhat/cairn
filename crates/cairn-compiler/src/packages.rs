//! The packages a program uses (decision 0145): the lines of `[dependencies]`, and the one
//! project that a program's files make with those of its packages. Pure, as `manifest.rs` is:
//! the native command reads the folders from disk and the compiler built for npm is handed
//! them, and both make the same project.

use crate::broken::Broken;
use crate::lock::Version;
use crate::manifest::{self, is_name, Found, Manifest};
use crate::project::{pascal, Layout, Member, Need, Package, Role};
use std::collections::{HashMap, HashSet};

/// A line of `[dependencies]`: `slugs = { version = "1.2.0" }`, or `{ path = "../slugs", uses =
/// ["Clock"] }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dependency {
    /// The package's name, as its own `cairn.toml` has it.
    pub name: String,
    /// Its folder, from the folder of the `cairn.toml` that has the line. Empty where the line
    /// has a version.
    pub path: String,
    /// The oldest version of it that will do, where it comes from npm's registry (decision
    /// 0147). `cairn.lock` has the one that is used.
    pub version: Option<Version>,
    /// What it may use (decision 0146): nothing that isn't here. Written as a grant is, and
    /// also without the brackets: `Fs.Read` is every folder that whoever has the line may read.
    pub uses: Vec<String>,
    /// The JavaScript it may bind: each a file of its own, as its own `[modules]` names it
    /// (`./js/shapes.mjs`), or an npm package by its name.
    pub modules: Vec<String>,
}

/// The package that `d`, a line of the `cairn.toml` that `shown` names, leads to: the line, and
/// the package's folder. `at` is that folder, if it has a `cairn.toml`, and `own` that of the file with
/// the line, both written as `Read::folder` is.
pub fn leads(d: &Dependency, at: Option<String>, own: &str, shown: &str) -> Result<Used, Broken> {
    let why = match at {
        Some(folder) if folder != own => {
            let line = d.clone();
            return Ok(Used { line, folder });
        }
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
        format!("a line of `[dependencies]` names a package and its version, or its folder: `{name} = {{ version = \"1.0.0\" }}`, which `cairn add {}` writes, or `{name} = {{ path = \"../{}\" }}`", name.trim_matches('"'), bare(name))
    };
    let Some((key, value)) = line.split_once('=') else {
        return Err(shape("slugs"));
    };
    let key = key.trim();
    let quoted = key.strip_prefix('"').and_then(|k| k.strip_suffix('"'));
    let name = quoted.unwrap_or(key).to_string();
    if !is_package(&name) {
        return Err(format!(
            "`{name}` in `[dependencies]` isn't a package's name: lower-case letters, digits, `-`, `_` and `.`, maybe after a scope, like `slugs` or `\"@acme/slugs\"`"
        ));
    }
    let table = table(value).ok_or_else(|| shape(key))?;
    let mut d = Dependency {
        name: name.clone(),
        ..Dependency::default()
    };
    let mut seen: Vec<String> = Vec::new();
    for (key, value) in table {
        if seen.contains(&key) {
            return Err(format!(
                "`{key}` is there twice in `{name}`'s line of `[dependencies]`"
            ));
        }
        let wants =
            |what: &str| format!("`{key}` in `{name}`'s line of `[dependencies]` is {what}");
        match (key.as_str(), value) {
            ("path", Value::Text(path)) => d.path = path,
            ("path", _) => return Err(wants("a folder, in double quotes")),
            ("version", Value::Text(v)) => {
                d.version = Some(Version::read(&v).ok_or_else(|| {
                    wants(&format!("the oldest version that will do, three numbers as in `\"1.2.0\"`, not `\"{v}\"`"))
                })?)
            }
            ("version", _) => return Err(wants("three numbers in double quotes, as in `\"1.2.0\"`")),
            ("uses", Value::List(all)) => {
                for one in &all {
                    may_use(one).map_err(|why| format!("in `{name}`'s line of `[dependencies]`, {why}"))?;
                }
                d.uses = all;
            }
            ("uses", _) => return Err(wants("a list, as in `uses = [\"Net(api.example.com)\"]`")),
            ("modules", Value::List(all)) => {
                if let Some(wrong) = all.iter().find(|m| !m.starts_with("./") && !is_package(m)) {
                    return Err(format!(
                        "`{wrong}` in the `modules` of `{name}`'s line of `[dependencies]` is neither a file of the package's, as in `./js/shapes.mjs`, nor an npm package's name"
                    ));
                }
                d.modules = all;
            }
            ("modules", _) => return Err(wants("a list, as in `modules = [\"./js/shapes.mjs\"]`")),
            (other, _) => {
                return Err(format!(
                    "`{other}` in `{name}`'s line of `[dependencies]` isn't one Cairn reads: it reads `version`, `path`, `uses` and `modules`"
                ))
            }
        }
        seen.push(key);
    }
    match (d.path.is_empty(), d.version) {
        (true, None) => Err(shape(key)),
        (false, Some(_)) => Err(format!(
            "`{name}`'s line of `[dependencies]` has a `path` and a `version`: a package comes from a folder or from npm's registry"
        )),
        _ => Ok(d),
    }
}

/// What a line may say of a capability: what a grant may, and also a name alone where a grant
/// has to say which (`Fs.Read`, `Env`), and a package's own capability with what it is held to
/// (`Stripe.Read(api.stripe.com)`).
pub(crate) fn may_use(one: &str) -> Result<(), String> {
    if matches!(one, "Env" | "Fs" | "Fs.Read" | "Fs.Write") {
        return Ok(());
    }
    if let Some((what, inside)) = one.strip_suffix(')').and_then(|n| n.split_once('(')) {
        let theirs = what.contains('.') && !what.starts_with("Fs.");
        if theirs && manifest::capabilities(what).is_ok() {
            return manifest::host_named(inside).map_err(|why| format!("`{one}`: {why}"));
        }
    }
    match manifest::capabilities(one)?.len() {
        1 => Ok(()),
        _ => Err(format!("`{one}` is one capability to each pair of quotes")),
    }
}

/// What an inline table's key holds: a text, or a list of them.
pub(crate) enum Value {
    Text(String),
    List(Vec<String>),
}

pub(crate) fn text_of(v: Value) -> Option<String> {
    match v {
        Value::Text(t) => Some(t),
        Value::List(_) => None,
    }
}

pub(crate) fn list_of(v: Value) -> Option<Vec<String>> {
    match v {
        Value::List(all) => Some(all),
        Value::Text(_) => None,
    }
}

/// An inline table on one line: `{ path = "../a", uses = ["Net", "Clock"] }`. `None` where it
/// isn't one, or holds anything but texts and lists of them.
pub(crate) fn table(text: &str) -> Option<Vec<(String, Value)>> {
    let mut at = Reader(text.trim());
    at.eat('{')?;
    let mut out = Vec::new();
    while at.eat('}').is_none() {
        let key = at.word()?;
        at.eat('=')?;
        let value = match at.eat('[') {
            None => Value::Text(at.text()?),
            Some(()) => {
                let mut all = Vec::new();
                while at.eat(']').is_none() {
                    all.push(at.text()?);
                    if at.eat(',').is_none() && !at.0.starts_with(']') {
                        return None;
                    }
                }
                Value::List(all)
            }
        };
        out.push((key, value));
        if at.eat(',').is_none() && !at.0.starts_with('}') {
            return None;
        }
    }
    at.0.is_empty().then_some(out)
}

/// What is left of a line to read.
struct Reader<'a>(&'a str);

impl Reader<'_> {
    fn eat(&mut self, c: char) -> Option<()> {
        self.0 = self.0.trim_start().strip_prefix(c)?.trim_start();
        Some(())
    }

    fn word(&mut self) -> Option<String> {
        let end = self
            .0
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')?;
        let (word, rest) = self.0.split_at(end);
        self.0 = rest;
        (!word.is_empty()).then(|| word.to_string())
    }

    /// A text in double quotes, with nothing escaped: neither a path nor a name needs it.
    fn text(&mut self) -> Option<String> {
        let rest = self.0.strip_prefix('"')?;
        let (text, rest) = rest.split_once('"')?;
        self.0 = rest.trim_start();
        (!text.contains(|c: char| c == '\\' || c.is_control())).then(|| text.to_string())
    }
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

/// A line of `[dependencies]`, and the folder that it leads to.
#[derive(Clone, Debug, PartialEq)]
pub struct Used {
    pub line: Dependency,
    /// Written as `Read::folder` is.
    pub folder: String,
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
    /// Each package of its `[dependencies]`.
    pub uses: Vec<Used>,
}

/// `layout`, the program's own, with its packages. `uses` is what its `cairn.toml`, which
/// `shown` names, has under `[dependencies]`, each with the folder it leads to.
/// `packages` has every folder that `uses` or a package leads to, once.
pub fn join(
    mut layout: Layout,
    uses: &[Used],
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
        // What an author names is shown to whoever uses it, and to their agents.
        if let Some(wrong) = odd(&p.manifest) {
            return Err(Broken::new(&p.shown, format!(
                "{}: `{}` isn't a name that a package can give a module, a file or what it allows: letters, digits and `_ - . / @ : ~ + ( ) [ ]`, with no space, and 200 of them at most",
                p.shown,
                wrong.chars().filter(|c| c.is_ascii_graphic() && *c != '`').take(40).collect::<String>()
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
            folder: p.folder.clone(),
            needed_by: Vec::new(),
            modules: p.manifest.modules.clone(),
        });
    }
    let own = (0, shown, uses);
    let theirs = packages.iter().enumerate();
    let theirs = theirs.map(|(i, p)| (i + 1, p.shown.as_str(), p.uses.as_slice()));
    for (from, shown, uses) in std::iter::once(own).chain(theirs) {
        for Used { line, folder } in uses {
            let name = &line.name;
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
            theirs.needed_by.push(Need {
                by: from,
                shown: shown.to_string(),
                uses: line.uses.clone(),
                modules: line.modules.clone(),
            });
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

/// A text in a package's `cairn.toml` that says more than a name does: one that could be read as
/// a sentence, where only names are looked for.
fn odd(m: &Manifest) -> Option<&str> {
    let modules = m.modules.iter();
    let modules = modules.flat_map(|(name, from)| [name.as_str(), from.specifier()]);
    let lines = m.dependencies.iter();
    let lines = lines.flat_map(|d| d.uses.iter().chain(&d.modules));
    let mut all = modules.chain(lines.map(String::as_str));
    all.find(|t| {
        let fits = |c: char| c.is_ascii_alphanumeric() || "_-./@:~+()[]*".contains(c);
        t.len() > 200 || !t.chars().all(fits)
    })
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
            let needs = |p: &Package| p.needed_by.iter().any(|n| n.by == from + 1);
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
                ..Dependency::default()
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
            ("slugs", "names a package and its version"),
            ("slugs = \"../slugs\"", "names a package and its version"),
            ("slugs = { }", "names a package and its version"),
            ("slugs = { path = \"\" }", "names a package and its version"),
            (
                "slugs = { path = ../slugs }",
                "names a package and its version",
            ),
            (
                "slugs = { path = \"a\", path = \"b\" }",
                "`path` is there twice",
            ),
            (
                "slugs = { version = \"1.2\" }",
                "is the oldest version that will do",
            ),
            ("slugs = { version = [\"1.2.0\"] }", "is three numbers"),
            (
                "slugs = { version = \"1.2.0\", path = \"a\" }",
                "has a `path` and a `version`",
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
    fn a_line_says_what_the_package_may_do() {
        let d = line("charts = { path = \"../charts\", uses = [\"Net(a.example, b.example)\"], modules = [ \"./js/a.mjs\" , \"d3\", ] }");
        assert!(d.is_err(), "two hosts in one: {d:?}");
        let said = "charts = { path = \"../charts\", uses = [\"Net(a.example)\", \"Fs.Read\", \"Env\", \"Charts.Draw(b.example)\", \"Db\"], modules = [ \"./js/a.mjs\" , \"d3\", ] }";
        let d = line(said).unwrap();
        assert_eq!(
            d.uses,
            [
                "Net(a.example)",
                "Fs.Read",
                "Env",
                "Charts.Draw(b.example)",
                "Db"
            ]
        );
        assert_eq!(d.modules, ["./js/a.mjs", "d3"]);
        for (wrong, why) in [
            (
                "uses = \"Net\"",
                "`uses` in `a`'s line of `[dependencies]` is a list",
            ),
            ("uses = [\"Nett\"]", "there is no capability `Nett`"),
            ("uses = [\"Net,Db\"]", "one capability to each"),
            ("uses = [\"Env(a b)\"]", "doesn't name a setting"),
            ("uses = [\"Charts.Draw(https://b)\"]", "without a scheme"),
            ("uses = [\"Net\" \"Db\"]", "names a package and its version"),
            (
                "modules = [\"../a.mjs\"]",
                "neither a file of the package's",
            ),
            ("modules = \"d3\"", "is a list"),
        ] {
            let said = line(&format!("a = {{ path = \"a\", {wrong} }}")).expect_err(wrong);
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

    fn used(name: &str, folder: &str) -> Used {
        let line = line(&format!("{name} = {{ path = \"x\" }}")).unwrap();
        let folder = folder.to_string();
        Used { line, folder }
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
            uses: uses.iter().map(|u| used(u, &format!("/{u}"))).collect(),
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
        let by: Vec<usize> = layout.packages[1].needed_by.iter().map(|n| n.by).collect();
        assert_eq!(by, [0, 1]);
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
        second.uses = vec![used("a", "/elsewhere")];
        let said = joined(&["a", "b"], vec![read("a", &[]), second, twin]).unwrap_err();
        assert!(said.contains("two packages are called `a`"), "{said}");
        let said = joined(&["a", "b"], vec![read("a", &[])]).unwrap_err();
        assert!(said.contains("the package `b` wasn't read"), "{said}");
    }
}
