//! `cairn.toml` as Phase 4 reads it, and the project its files make (decision 0039). Pure:
//! the native command line reads the files from disk and the compiler built for npm is handed
//! them by its JavaScript, and both make the same project from them.

use crate::broken::Broken;
use crate::project::{pascal, Layout, Member, Role};
use crate::services::{self, Database, Model};
use std::ops::Range;

/// What Phase 4 reads of `cairn.toml`: two keys under `[package]`, and what a run and a
/// test run are granted (decision 0063).
#[derive(Debug, Default, PartialEq)]
pub struct Manifest {
    pub name: String,
    /// `[package]`'s `version`, which log records carry (decision 0073).
    pub version: Option<String>,
    /// `[package]`'s `cairn`: the Cairn the project is written for, as it is written there.
    /// An older one refuses the project (decision 0104).
    pub cairn: Option<String>,
    pub namespace: Option<String>,
    /// What a package says of itself where it is published (decision 0148): what it is for, its
    /// licence, and where its source is.
    pub description: Option<String>,
    pub license: Option<String>,
    pub repository: Option<String>,
    /// `[run]`'s `grant`: the capabilities `cairn run` gives the project's program.
    pub run_grant: Vec<String>,
    /// `[run.secrets]`: each secret a run may use, by the name of the environment variable
    /// that holds it, and where it may go (decision 0100).
    pub run_secrets: Vec<(String, String)>,
    /// `[test]`'s `grant`: the capabilities `cairn test` gives tests that allow themselves
    /// one.
    pub test_grant: Vec<String>,
    /// `[modules]`: each JavaScript module the bindings may name, and where it comes from:
    /// a file in the project (`./js/shapes.mjs`) or an npm package, pinned (decisions 0063
    /// and 0068).
    pub modules: Vec<(String, Source)>,
    /// `[log]`: `release`, the level a release build keeps from, and `crumbs`, the crash
    /// trail's length (decision 0087).
    pub log_release: Option<String>,
    pub log_crumbs: Option<u32>,
    /// `[database]`: the project's database (decision 0113).
    pub database: Option<Database>,
    /// `[llm.<name>]`: the models its programs ask, by name (decision 0114).
    pub models: Vec<Model>,
    /// `[dependencies]`: the packages it uses (decision 0145).
    pub dependencies: Vec<crate::packages::Dependency>,
}

impl Manifest {
    /// Its root namespace: the one it says, or the one its name gives.
    pub fn root(&self) -> String {
        (self.namespace.clone()).unwrap_or_else(|| crate::packages::namespace_of(&self.name))
    }
}

/// Where a module of `[modules]` comes from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// A file of the project, written from its folder: `"./js/shapes.mjs"`.
    File(String),
    /// An npm package, at one version whose tarball has one hash (decision 0068, item 10):
    /// `{ npm = "canvas-confetti", version = "1.9.3", integrity = "sha512-..." }`.
    Npm(Pin),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Pin {
    pub npm: String,
    pub version: String,
    pub integrity: String,
}

impl Source {
    /// What the program imports: the file, or the package by its name.
    pub fn specifier(&self) -> &str {
        match self {
            Source::File(f) => f,
            Source::Npm(p) => &p.npm,
        }
    }
}

/// An npm package's name, as the registry takes one: lower case, maybe with a scope.
fn npm_name(name: &str) -> bool {
    let part = |p: &str| {
        !p.is_empty()
            && !p.starts_with('.')
            && !p.starts_with('_')
            && p.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-._~".contains(c))
    };
    name.len() <= 214
        && match name.strip_prefix('@') {
            Some(scoped) => scoped
                .split_once('/')
                .is_some_and(|(s, n)| part(s) && part(n)),
            None => part(name),
        }
}

/// A version as npm records one installed: `1.9.3`, `2.0.0-beta.1`. Never a range.
fn exact_version(v: &str) -> bool {
    let (core, _) = v.split_once(['-', '+']).unwrap_or((v, ""));
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-+.".contains(c))
}

/// A project's own version: three numbers, `1.2.3` (decision 0141). It was any text at all, and
/// packages will have to compare them. The one that `v` looks to be meant as, if it isn't one.
fn own_version(v: &str) -> Result<(), Option<String>> {
    let number = |p: &str| {
        let plain = !p.is_empty() && p.chars().all(|c| c.is_ascii_digit());
        p.parse::<u32>().ok().filter(|_| plain)
    };
    let core = v.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next().unwrap_or(core);
    let Some(mut parts) = core.split('.').map(number).collect::<Option<Vec<u32>>>() else {
        return Err(None);
    };
    if parts.len() > 3 {
        return Err(None);
    }
    parts.resize(3, 0);
    let meant = format!("{}.{}.{}", parts[0], parts[1], parts[2]);
    if meant == v {
        Ok(())
    } else {
        Err(Some(meant))
    }
}

/// `{ npm = "x", version = "1.2.3", integrity = "sha512-..." }`, the part after the `=`.
fn pin(key: &str, value: &str) -> Result<Pin, String> {
    let example = format!(
        "`\"{key}\" = {{ npm = \"{key}\", version = \"1.2.3\", integrity = \"sha512-...\" }}`, with the version and integrity package-lock.json records"
    );
    let inner = value
        .strip_prefix('{')
        .and_then(|v| v.strip_suffix('}'))
        .ok_or_else(|| format!("`{key}` in `[modules]` is a file in double quotes or a pinned npm package, {example}"))?;
    let (mut npm, mut version, mut integrity) = (None, None, None);
    for part in inner.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (k, v) = part
            .split_once('=')
            .ok_or_else(|| format!("`{key}` in `[modules]`: `{part}` isn't `name = \"text\"`"))?;
        let v = v
            .trim()
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .ok_or_else(|| {
                format!(
                    "`{key}` in `[modules]`: `{}` must be text in double quotes",
                    k.trim()
                )
            })?
            .to_string();
        let slot = match k.trim() {
            "npm" => &mut npm,
            "version" => &mut version,
            "integrity" => &mut integrity,
            other => {
                return Err(format!(
                    "`{key}` in `[modules]` has `{other}`, which a pin doesn't: it has `npm`, `version` and `integrity`"
                ))
            }
        };
        if slot.replace(v).is_some() {
            return Err(format!("`{key}` in `[modules]` says `{}` twice", k.trim()));
        }
    }
    let (Some(npm), Some(version), Some(integrity)) = (npm, version, integrity) else {
        return Err(format!("`{key}` in `[modules]` is pinned by all three of `npm`, `version` and `integrity`: {example}"));
    };
    if !npm_name(&npm) {
        return Err(format!(
            "`{key}` in `[modules]`: `{npm}` isn't an npm package's name"
        ));
    }
    if !exact_version(&version) {
        return Err(format!(
            "`{key}` in `[modules]`: the version is one exact version, like \"1.9.3\", not `{version}`"
        ));
    }
    let hash = integrity.strip_prefix("sha512-").unwrap_or("");
    if hash.len() != 88
        || !hash
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c))
    {
        return Err(format!(
            "`{key}` in `[modules]`: the integrity is a SHA-512 hash as package-lock.json writes it, \"sha512-\" and 88 characters of base64"
        ));
    }
    Ok(Pin {
        npm,
        version,
        integrity,
    })
}

/// One `[modules]` line: `"shapes" = "./js/shapes.mjs"`, or a pinned npm package. Keys may
/// be bare or quoted.
fn module_line(line: &str) -> Result<Option<(String, Source)>, String> {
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
    if value.trim().starts_with('{') {
        return pin(&key, value.trim()).map(|p| Some((key, Source::Npm(p))));
    }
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
    // A file is written from the project's folder; anything else names an npm package,
    // which is pinned.
    if value.starts_with("node:") {
        let (at, first) = module_file(&value);
        return Err(format!("{first}`\"{key}\" = \"{at}\"` under `[modules]`"));
    }
    if !value.starts_with("./") {
        return Err(format!(
            "`{key}` in `[modules]` names the npm package `{value}` without pinning it: write `\"{key}\" = {{ npm = \"{value}\", version = \"...\", integrity = \"sha512-...\" }}` with the version and integrity package-lock.json records, or a file in the project as \"./js/{key}.mjs\""
        ));
    }
    Ok(Some((key, Source::File(value))))
}

/// The file that gives a program the JavaScript module `name`, and what to know of it first:
/// Node's own (`node:fs`) are handed on by a file, since only a file can be.
pub fn module_file(name: &str) -> (String, String) {
    match name.strip_prefix("node:") {
        Some(own) => {
            let file = format!("{}.mjs", own.replace('/', "-"));
            let first = format!(
                "`{name}` is Node's own, and a file of yours hands it on: put `export * from \"{name}\";` in `{file}`, then "
            );
            (format!("./{file}"), first)
        }
        None => (format!("./path/to/{name}.mjs"), String::new()),
    }
}

/// What to do about a module a run wasn't given, in a project or for a program of one `file`.
/// (The npm package's `cli.mjs` says the same.)
pub fn hand_over(name: &str, project: bool, file: &str) -> String {
    let (at, first) = module_file(name);
    match project {
        true => {
            format!("{first}list it under `[modules]` in `cairn.toml`: `\"{name}\" = \"{at}\"`")
        }
        false if first.is_empty() => {
            format!("hand it over: `cairn run --module {name}={at} {file}`")
        }
        false => format!("{first}`cairn run --module {name}={at} {file}`"),
    }
}

/// Holds what npm installed to each npm package `[modules]` pins (decision 0068, item 10):
/// `package-lock.json`'s version and integrity, and the version under `node_modules`; and
/// refuses a package, the module's own or one it needs, that runs a script when installed,
/// or that is linked rather than installed. `lock` is the lock file beside `cairn.toml`, and
/// `installed` gives `node_modules/<name>/package.json`; `elsewhere`, where there is no lock
/// beside `cairn.toml`, names another lock file found above it (pnpm's, Yarn's, Bun's, an
/// npm workspace's), which isn't read yet. Pure, as the rest of this file. Each `Err` is a
/// message to print after `error: `.
pub fn check_pins(
    modules: &[(String, Source)],
    lock: Option<&str>,
    installed: &dyn Fn(&str) -> Option<String>,
    elsewhere: Option<&str>,
) -> Result<(), String> {
    let pins: Vec<(&String, &Pin)> = modules
        .iter()
        .filter_map(|(k, s)| match s {
            Source::Npm(p) => Some((k, p)),
            Source::File(_) => None,
        })
        .collect();
    let Some((first, first_pin)) = pins.first() else {
        return Ok(());
    };
    let install = |p: &Pin| {
        format!(
            "npm install --ignore-scripts --save-exact {}@{}",
            p.npm, p.version
        )
    };
    let Some(lock) = lock else {
        if let Some(other) = elsewhere {
            return Err(format!(
                "`{first}` in `[modules]` is an npm package, held to the package-lock.json beside cairn.toml, and there is none: {other} is above it, which isn't read yet (a workspace's lock, or another package manager's)\nhelp: for now, install the project with npm on its own: `{}`",
                install(first_pin)
            ));
        }
        return Err(format!(
            "`{first}` in `[modules]` is an npm package, and there is no package-lock.json beside cairn.toml to hold it to its pin\nhelp: install it there: `{}`",
            install(first_pin)
        ));
    };
    let lock =
        crate::json::parse(lock).map_err(|e| format!("package-lock.json isn't JSON: {e}"))?;
    let packages = lock.get("packages");
    let crate::json::Value::Obj(entries) = packages else {
        return Err("package-lock.json has no `packages`: it was written by npm 6 or older; install again with a newer npm".into());
    };
    // npm installs every entry to the folder its key names, without tidying the key, and
    // the later of two for one folder wins: `node_modules/./x` after `node_modules/x` puts
    // another package where the pinned one is read from. npm itself writes no such key, so
    // a lock that has one isn't one it wrote, and none is taken. Two keys that differ only
    // in case are one folder on a disk that doesn't tell case apart.
    //
    // So a key is taken only as npm writes one, read as an allowlist (the second review found
    // each way round a list of what to refuse): empty for the project itself; parts of the
    // characters an npm name can have and nothing else, so no case folding, Unicode or short
    // name of the file system's can make two keys one folder; and `..` only as its first
    // parts, which npm writes for a folder beside the project (`"shared": "file:../shared"`).
    let mut folders: Vec<String> = Vec::new();
    for (written, _) in entries {
        if !lock_key(written) {
            return Err(format!(
                "package-lock.json has an entry named `{written}`, which isn't how npm writes a folder: it would install over another entry's package, so nothing here holds a pin\nhelp: make the lock again from package.json: `npm install --ignore-scripts --package-lock-only`"
            ));
        }
        let folded = written.to_ascii_lowercase();
        if folders.contains(&folded) {
            return Err(format!(
                "package-lock.json has two entries for `{written}` (the same folder, or the same but for case): the later would install over the earlier, so nothing here holds a pin\nhelp: make the lock again from package.json: `npm install --ignore-scripts --package-lock-only`"
            ));
        }
        folders.push(folded);
    }
    for (key, p) in &pins {
        let at = format!("node_modules/{}", p.npm);
        let entry = packages.get(&at);
        if matches!(entry, crate::json::Value::Null) {
            return Err(format!(
                "`{key}` in `[modules]` pins {}@{}, which package-lock.json doesn't have\nhelp: `{}`",
                p.npm,
                p.version,
                install(p)
            ));
        }
        if entry.get("link").as_bool() == Some(true) {
            return Err(format!(
                "`{key}` in `[modules]`: {} is linked to a folder, not installed from the registry, so nothing holds it to its pin",
                p.npm
            ));
        }
        // An entry that says it is another package isn't the pinned one (an alias of the
        // pin would have `cairn audit` ask about the other).
        if let Some(said) = entry.get("name").as_str() {
            if said != p.npm {
                return Err(format!(
                    "`{key}` in `[modules]` pins {}, and package-lock.json's entry for it says it is {said}: an alias isn't a pin\nhelp: pin {said} by its own name, or install {} itself",
                    p.npm, p.npm
                ));
            }
        }
        let version = entry.get("version").as_str().unwrap_or("");
        if version != p.version {
            return Err(format!(
                "`{key}` in `[modules]` pins {} at {}, and package-lock.json has {version}\nhelp: pin the version the project tested, or install it: `{}`",
                p.npm,
                p.version,
                install(p)
            ));
        }
        let integrity = entry.get("integrity").as_str().unwrap_or("");
        if integrity != p.integrity {
            return Err(format!(
                "`{key}` in `[modules]`: the integrity package-lock.json records for {}@{} isn't the one cairn.toml pins, so what npm installs isn't what was pinned\n  cairn.toml:        {}\n  package-lock.json: {}",
                p.npm,
                p.version,
                p.integrity,
                if integrity.is_empty() { "(none)" } else { integrity }
            ));
        }
        let installed_text = installed(&p.npm);
        // What reads the disk says when the package's folder is a link (`npm link` makes one
        // and leaves the lock as it was): `{"cairn:link": true}`.
        if installed_text
            .as_deref()
            .and_then(|t| crate::json::parse(t).ok())
            .is_some_and(|v| v.get("cairn:link").as_bool() == Some(true))
        {
            return Err(format!(
                "`{key}` in `[modules]`: node_modules/{} is a link to a folder, not what npm installed from the lock, so nothing holds it to its pin\nhelp: install what package-lock.json says, running nothing: `npm ci --ignore-scripts`",
                p.npm
            ));
        }
        let on_disk = installed_text
            .and_then(|text| crate::json::parse(&text).ok())
            .and_then(|v| v.get("version").as_str().map(str::to_string));
        match on_disk {
            None => {
                return Err(format!(
                    "`{key}` in `[modules]`: {} isn't in node_modules\nhelp: install what package-lock.json says, running nothing: `npm ci --ignore-scripts`",
                    p.npm
                ))
            }
            Some(v) if v != p.version => {
                return Err(format!(
                    "`{key}` in `[modules]` pins {} at {}, and node_modules has {v}\nhelp: install what package-lock.json says, running nothing: `npm ci --ignore-scripts`",
                    p.npm, p.version
                ))
            }
            Some(_) => {}
        }
        // The module and everything it needs: none may run a script when installed, be a
        // link to a folder, or come from anywhere but a registry's tarball. npm checks a
        // tarball against the lock's integrity and checks nothing fetched from git or
        // read from a folder, so an entry with the pinned version and hash and a git
        // address would install whatever that commit holds.
        //
        // What is checked: the tree as Node finds it from the pinned package, and every entry
        // under the pinned package's own folder whether or not an entry lists it, since npm
        // installs those too and Node finds them first (the second review found one with a
        // script that no entry listed).
        let (mut places, missing) = tree(packages, &at);
        let under = format!("{at}/node_modules/");
        for (written, _) in entries {
            if written.starts_with(&under) && !places.contains(written) {
                places.push(written.clone());
            }
        }
        if let Some(dep) = missing.first() {
            return Err(format!(
                "`{key}` in `[modules]`: {} needs {dep}, and package-lock.json has no entry Node would find it at, so it would come from wherever one is above the project, which nothing has checked\nhelp: make the lock again from package.json: `npm install --ignore-scripts --package-lock-only`",
                p.npm
            ));
        }
        for place in places {
            let entry = packages.get(&place);
            let name = place
                .rsplit_once("node_modules/")
                .map_or(place.as_str(), |(_, n)| n);
            let whose = if place == at {
                p.npm.clone()
            } else {
                format!("{name}, which {} needs,", p.npm)
            };
            if entry.get("link").as_bool() == Some(true) {
                return Err(format!(
                    "`{key}` in `[modules]`: {whose} is linked to a folder, not installed from the registry, so nothing holds it to what was pinned"
                ));
            }
            if let Some(from) = entry.get("resolved").as_str() {
                if let Err(why) = registry_tarball(from) {
                    return Err(format!(
                        "`{key}` in `[modules]`: package-lock.json has {whose} coming from `{from}`: {why}"
                    ));
                }
            } else {
                // With no address, npm fetches the entry by its name and `version` as written,
                // which could be a git address or a folder, where it checks no hash (the
                // security audit's 4-10). Only a plain version is taken.
                let version = entry.get("version").as_str().unwrap_or("");
                if !plain_version(version) {
                    return Err(format!(
                        "`{key}` in `[modules]`: package-lock.json has {whose} with no address and the version `{version}`, which npm would fetch as written, checking no hash\nhelp: make the lock again from package.json: `npm install --ignore-scripts --package-lock-only`"
                    ));
                }
            }
            if entry.get("hasInstallScript").as_bool() == Some(true) {
                return Err(format!(
                    "`{key}` in `[modules]`: {whose} runs a script when it is installed, and Cairn takes no package that does (decision 0068)"
                ));
            }
        }
    }
    Ok(())
}

/// Capabilities as a host is told them: `Net,Db.Read`. Each must be one that exists, or one
/// a program may declare (decision 0093): a grant is read before the program is, so
/// `Tracker.Search`, or the group `Tracker`, is taken as written until the program is read
/// (`unplaced`). A near miss of the language's own (`Nett`) is refused.
pub fn capabilities(list: &str) -> Result<Vec<String>, String> {
    use crate::check::symbols::{capability, suggest};
    use crate::check::ty::{Declared, CAPABILITIES, NEWER};
    let mut out = Vec::new();
    for name in list.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        if let Some((what, inside)) = name.strip_suffix(')').and_then(|n| n.split_once('(')) {
            match what {
                "Net" => host_named(inside).map_err(|why| format!("`{name}`: {why}"))?,
                "Llm" if services::model_name(inside) => {}
                "Llm" => {
                    return Err(format!(
                        "`{name}` doesn't name a model: write one as in `Llm(fast)`, in small letters, digits and `-`"
                    ))
                }
                "Env" if variable(inside) => {}
                "Env" => {
                    return Err(format!(
                        "`{name}` doesn't name a setting: write one as in `Env(PORT)`"
                    ))
                }
                "Fs" | "Fs.Read" | "Fs.Write"
                    if !inside.trim().is_empty() && !inside.contains(char::is_control) => {}
                "Fs" | "Fs.Read" | "Fs.Write" => {
                    return Err(format!(
                        "`{name}` doesn't name a folder: write one as in `Fs.Read(./data)`"
                    ))
                }
                _ => {
                    return Err(format!(
                        "`{name}`: only `Net`, `Env`, `Fs` and `Llm` are granted for what they name, as in `Net(api.example.com)`, `Env(PORT)`, `Fs.Read(./data)` and `Llm(fast)`"
                    ))
                }
            }
            if !out.iter().any(|c| c == name) {
                out.push(name.to_string());
            }
            continue;
        }
        if name == "Env" {
            return Err("`Env` is granted by name, one setting at a time: `Env(PORT)`. A secret is listed with where it may go, as in `--secret STRIPE_KEY=api.stripe.com` or under `[run.secrets]` in `cairn.toml`".into());
        }
        // `Fs` alone is taken here, since a program's own JavaScript may be what uses it, as it
        // could before there was `Std.Fs`: it names no folder, so it opens no file for that one
        // (`OWN_FILES` in `files.mjs`).
        if matches!(name, "Fs.Read" | "Fs.Write") {
            return Err(format!(
                "`{name}` is granted by folder: `{name}(./data)`, from the project's folder or, for a program that is one file, from where the command runs"
            ));
        }
        if name.starts_with("Fs") && name.contains('(') {
            return Err(format!(
                "`{name}` has no `)`: a folder whose name has a comma in it can't be granted by name, so grant the one it is in"
            ));
        }
        let id = crate::syntax::ast::Ident {
            name: name.to_string(),
            span: crate::diag::Span::new(0, 0),
        };
        let parts_ok = name.split('.').all(|p| {
            p.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        let first = name.split('.').next().unwrap_or("");
        let the_languages = CAPABILITIES
            .iter()
            .any(|l| l.split('.').next() == Some(first))
            && !(name.contains('.') && NEWER.iter().any(|&(l, _)| l == first));
        let declarable = parts_ok
            && !the_languages
            && (name.contains('.') || suggest(name, CAPABILITIES.iter().copied()).is_none());
        if !declarable {
            if let Err(d) = capability(&id, &Declared::default()) {
                let hint = d.notes.first().map_or(String::new(), |n| format!(" ({n})"));
                return Err(format!("{}{hint}", d.message));
            }
        }
        if !out.iter().any(|c| c == name) {
            out.push(name.to_string());
        }
    }
    Ok(out)
}

/// What is wrong with a grant that somebody typed, once what the programs declare is known
/// (decision 0143): one that names no capability, the language's or theirs, grants nothing,
/// and said nothing of it. `None` where each is one.
pub fn unplaced(granted: &[String], declared: &crate::check::ty::Declared) -> Option<String> {
    use crate::check::symbols::suggest;
    use crate::check::ty::CAPABILITIES;
    let name = |g: &'_ String| g.split('(').next().unwrap_or(g).to_string();
    let wrong = granted.iter().map(name).find(|g| !declared.knows(g))?;
    let theirs: Vec<&str> = declared.0.iter().map(|(n, _)| n.as_str()).collect();
    let near = suggest(&wrong, theirs.iter().chain(CAPABILITIES).copied());
    let near = near.map_or(String::new(), |n| format!(": did you mean `{n}`?"));
    let theirs = match theirs.as_slice() {
        [] => "none of its own".to_string(),
        names => names.join(", "),
    };
    Some(format!(
        "there is no capability `{wrong}`{near} (the language's are {}, and this program declares {theirs})",
        CAPABILITIES.join(", ")
    ))
}

/// Whether `name` is an environment variable's.
fn variable(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Holds `text` to what a grant of `Net` may name (decision 0100): `api.example.com`,
/// `*.example.com` for the names under one, `localhost:8080`, `localhost:*`, `[::1]:8080`.
/// The loader's `netRule` reads the same.
pub fn host_named(text: &str) -> Result<(), String> {
    let wrong = |why: &str| {
        Err(format!(
            "{why}: write a host as in `api.example.com`, `*.example.com` or `localhost:8080`"
        ))
    };
    if text.contains('/') {
        return wrong("a host is named without a scheme or a path");
    }
    let (under, rest) = match text.strip_prefix("*.") {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (host, port) = match rest.rfind(':') {
        Some(at) if !rest[at..].contains(']') => (&rest[..at], Some(&rest[at + 1..])),
        _ => (rest, None),
    };
    if let Some(port) = port {
        if port != "*" && !port.parse::<u16>().is_ok_and(|p| p > 0) {
            return wrong("that isn't a port");
        }
    }
    if let Some(inner) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        return match inner.parse::<std::net::Ipv6Addr>() {
            Ok(_) if !under => Ok(()),
            _ => wrong("that isn't an address"),
        };
    }
    let plain = !host.is_empty()
        && host.split('.').all(|label| {
            !label.is_empty()
                && label
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        });
    if !plain {
        return wrong("that isn't a host's name");
    }
    if under && (!host.contains('.') || host.chars().all(|c| c.is_ascii_digit() || c == '.')) {
        return wrong("`*.` goes before a name with a dot in it");
    }
    Ok(())
}

/// A secret, by its name and where it may go (decision 0100): `api.example.com`, several
/// with commas, and `in x-api-key` after them for a header other than `Authorization`. What
/// is wrong is never repeated, since the likeliest mistake is the secret's own text.
///
/// `crypto:hmac` in place of a host is a key `Std.Crypto` may use, which goes nowhere.
pub fn secret_rule(name: &str, to: &str) -> Result<(), String> {
    if !variable(name) {
        return Err(
            "a secret is named as the environment variable that holds it, as in `STRIPE_KEY`"
                .into(),
        );
    }
    let wrong = || {
        Err(format!("`{name}` is given where it may go, never its value: `\"api.example.com\"`, or `\"api.example.com in x-api-key\"` for a header other than `Authorization`"))
    };
    let mut words = to.split_whitespace().rev();
    let (hosts, header) = match (words.next(), words.next()) {
        (Some(header), Some("in")) => {
            let at = to.trim_end().len() - header.len();
            let before = to[..at].trim_end();
            (&before[..before.len() - "in".len()], Some(header))
        }
        _ => (to, None),
    };
    if header.is_some_and(|h| {
        !h.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    }) {
        return wrong();
    }
    // A header is where a request has it, and a key that is only used here goes in none.
    let sent = hosts.split(',').any(|h| !h.trim().starts_with("crypto:"));
    if header.is_some() && !sent {
        return wrong();
    }
    for host in hosts.split(',').map(str::trim) {
        // What `Std.Crypto` may use it as (decision 0150): it goes nowhere for that.
        if let Some(as_what) = host.strip_prefix("crypto:") {
            if CRYPTO_USES.contains(&as_what) {
                continue;
            }
            return Err(format!("what `Std.Crypto` may use `{name}` for is `crypto:hmac`, which makes and checks tags, `crypto:seal` or `crypto:sign`"));
        }
        // A name with no dot may be a machine's on a private network, but is likelier the
        // secret itself: that takes a port.
        let known = host == "localhost" || host.contains('.') || host.contains(':');
        if !known || host_named(host).is_err() {
            return wrong();
        }
    }
    Ok(())
}

/// What a key the host holds may be used for (decision 0150), after `crypto:`.
const CRYPTO_USES: [&str; 3] = ["hmac", "seal", "sign"];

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

/// What `cairn.toml` may say: each table and its keys. `[modules]` and `[run.secrets]` name
/// their own. Nothing else is let pass (decision 0106): a line that is ignored looks like one
/// that is kept to, and a misspelt one grants or limits nothing without a word.
const TABLES: &[(&str, &[&str])] = &[
    (
        "package",
        &[
            "name",
            "namespace",
            "version",
            "cairn",
            "description",
            "license",
            "repository",
        ],
    ),
    ("run", &["grant"]),
    ("run.secrets", &[]),
    ("test", &["grant"]),
    ("modules", &[]),
    ("dependencies", &[]),
    ("log", &["release", "crumbs"]),
    ("database", services::DATABASE_KEYS),
];

/// What the design has and no Cairn reads yet, with what there is instead.
const NOT_YET: &[(&str, &str)] = &[
    ("package.uses", "`uses` in `[package]` isn't read yet, so it would limit nothing: take it out. What a program may do is its own `uses` lines, and what `[run]`'s `grant` gives it"),
    ("llm", "a model has a name of its own: write `[llm.fast]`, and ask it with `model: \"fast\"`"),
];

/// Refuses what no Cairn reads: `key` in `table`, or the table itself where `key` is none.
fn known(table: &str, key: Option<&str>) -> Result<(), String> {
    let full = key.map_or(table.to_string(), |k| format!("{table}.{k}"));
    if let Some((_, why)) = NOT_YET.iter().find(|(name, _)| *name == full) {
        return Err(why.to_string());
    }
    let near = |name: &str, all: &[&'static str]| {
        crate::check::symbols::suggest(name, all.iter().copied())
    };
    let of_model = services::model_of(table);
    if let Some(name) = of_model.filter(|n| !services::model_name(n)) {
        return Err(format!(
            "`{name}` in `[{table}]` isn't a model's name: small letters, digits and `-`, starting with a letter, like `[llm.fast]`"
        ));
    }
    let keys = match of_model {
        Some(_) => Some(&services::MODEL_KEYS),
        None => TABLES
            .iter()
            .find(|(name, _)| *name == table)
            .map(|(_, keys)| keys),
    };
    let Some(keys) = keys else {
        if table.is_empty() {
            return Err(format!(
                "`{}` is under no table: put it under `[package]` or the one it belongs to",
                key.unwrap_or_default()
            ));
        }
        let all: Vec<&str> = TABLES.iter().map(|(name, _)| *name).collect();
        return Err(match near(table, &all) {
            Some(n) => format!("there is no table `[{table}]`: did you mean `[{n}]`?"),
            None => format!(
                "there is no table `[{table}]`: the tables are `[{}]`",
                all.join("]`, `[")
            ),
        });
    };
    match key {
        Some(k) if !keys.is_empty() && !keys.contains(&k) => Err(match near(k, keys) {
            Some(n) => format!("`[{table}]` has no `{k}`: did you mean `{n}`?"),
            None => format!("`[{table}]` has no `{k}`: it has `{}`", keys.join("`, `")),
        }),
        _ => Ok(()),
    }
}

/// Reads a manifest, and refuses one with anything in it that isn't read.
pub fn manifest(text: &str) -> Result<Manifest, String> {
    manifest_for(text, crate::VERSION, &mut (0..0))
}

/// [`manifest`], with the mistake as an error of the file, which `shown` names, at the line
/// it is on where it is on one (decision 0124).
pub fn read(text: &str, shown: &str) -> Result<Manifest, Broken> {
    let mut line = 0..0;
    manifest_for(text, crate::VERSION, &mut line)
        .map_err(|why| Broken::at(shown, text, line, format!("{shown}: {why}")))
}

/// A line without its comment: a `#` in quotes begins none (`"Slugs for C# people"`).
pub(crate) fn uncommented(line: &str) -> &str {
    let mut quoted = false;
    let mut kept = false;
    let end = line.char_indices().find(|&(_, c)| {
        match c {
            // What follows a `\` in quotes isn't their end.
            _ if kept => kept = false,
            '\\' => kept = quoted,
            '"' => quoted = !quoted,
            _ => return c == '#' && !quoted,
        }
        false
    });
    &line[..end.map_or(line.len(), |(at, _)| at)]
}

/// Each line of `text` without its comment and the space around it, and where that is.
fn lines_of(text: &str) -> impl Iterator<Item = (&str, Range<usize>)> {
    let mut next = 0;
    text.split_inclusive('\n').map(move |raw| {
        let start = next;
        next += raw.len();
        let said = uncommented(raw);
        let line = said.trim();
        let from = start + said.len() - said.trim_start().len();
        (line, from..from + line.len())
    })
}

/// `cairn = "0.1"` or `"0.1.2"` as numbers: at most three, and none missing before the end.
fn cairn_version(v: &str) -> Option<[u32; 3]> {
    let parts: Vec<&str> = v.split('.').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let mut out = [0; 3];
    for (slot, part) in out.iter_mut().zip(&parts) {
        let plain =
            part.chars().all(|c| c.is_ascii_digit()) && (part.len() == 1 || !part.starts_with('0'));
        *slot = part.parse().ok().filter(|_| plain)?;
    }
    Some(out)
}

/// What the files made for the project `name` are called: `urls` for `@acme/urls`.
pub fn file_name(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// Whether this Cairn is one that a package works with which needs `least` (`0.2`). A build of
/// no release can't tell, and takes it.
pub fn works_with(least: &str) -> bool {
    let this = cairn_version(crate::VERSION).filter(|_| crate::VERSION != "0.0.0");
    match (cairn_version(least), this) {
        (Some(least), Some(this)) => least <= this,
        (least, _) => least.is_some(),
    }
}

/// The Cairn `[package]` names, read before the rest of the file: a project for a later one
/// may have lines this one can't read, and what is wrong is the version, not the line.
fn written_for(
    text: &str,
    this: &str,
    reading: &mut Range<usize>,
) -> Result<Option<String>, String> {
    let mut table = "";
    for (line, at) in lines_of(text) {
        *reading = at;
        if let Some(rest) = line.strip_prefix('[') {
            table = rest.trim_end_matches(']').trim();
            continue;
        }
        let Some((_, value)) = line
            .split_once('=')
            .filter(|(k, _)| table == "package" && k.trim() == "cairn")
        else {
            continue;
        };
        let value = value.trim();
        let asked = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
        let Some((asked, least)) = asked.and_then(|v| Some((v, cairn_version(v)?))) else {
            return Err(format!(
                "`cairn` in `[package]` is the oldest Cairn the project works with, like \"0.1\" or \"0.1.2\", not `{value}`"
            ));
        };
        // A build of no release (0.0.0) can't tell whether it is older, so it doesn't say.
        if this != "0.0.0" && cairn_version(this).is_some_and(|this| this < least) {
            return Err(format!(
                "this project is written for Cairn {asked} or later, and this is {this}\nhelp: use a newer Cairn: {}, or on npm `npm install --save-dev --save-exact --ignore-scripts cairn-lang@latest`",
                crate::starter::RELEASES
            ));
        }
        return Ok(Some(asked.to_string()));
    }
    Ok(None)
}

/// [`manifest`], for the Cairn called `this`. `reading` is the line being read, and none
/// (`0..0`) for what is wrong with the file as a whole, so on a mistake it says where.
fn manifest_for(text: &str, this: &str, reading: &mut Range<usize>) -> Result<Manifest, String> {
    // Some Windows editors start a file with this mark, which nobody can see. It is a space
    // here, so every place in the file stays where it is.
    let unmarked = text
        .strip_prefix('\u{feff}')
        .map(|rest| format!("   {rest}"));
    let text = unmarked.as_deref().unwrap_or(text);
    let mut m = Manifest {
        cairn: written_for(text, this, reading)?,
        ..Manifest::default()
    };
    let mut table = String::new();
    let mut name = None;
    // Every table and key said so far. TOML has each once, and the last of two isn't
    // plainly the one that counts.
    let mut said: Vec<String> = Vec::new();
    let mut models: Vec<(String, services::Said)> = Vec::new();
    for (line, at) in lines_of(text) {
        *reading = at;
        if line.is_empty() {
            continue;
        }
        let mut once = |name: String| {
            if said.contains(&name) {
                return Err(format!("`{name}` is there twice"));
            }
            said.push(name);
            Ok(())
        };
        if let Some(rest) = line.strip_prefix('[') {
            table = rest
                .strip_suffix(']')
                .ok_or_else(|| format!("`{line}` isn't a table: one is `[package]`"))?
                .trim()
                .to_string();
            known(&table, None)?;
            once(format!("[{table}]"))?;
            if let Some(name) = services::model_of(&table) {
                models.push((name.to_string(), services::Said::default()));
            }
            if table == "database" {
                m.database = Some(Database::default());
            }
            continue;
        }
        let Some((key, _)) = line.split_once('=') else {
            // The likeliest mistake there is the secret itself, so it isn't repeated.
            if table == "run.secrets" {
                return Err("a line in `[run.secrets]` isn't `NAME = \"api.example.com\"`: where the secret may go, never its value".into());
            }
            return Err(format!("`{line}` isn't `name = value`, on one line"));
        };
        known(&table, Some(key.trim()))?;
        if table != "modules" && table != "run.secrets" && table != "dependencies" {
            once(format!("{table}.{}", key.trim()))?;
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
        if table == "dependencies" {
            let d = crate::packages::line(line)?;
            if m.dependencies.iter().any(|o| o.name == d.name) {
                return Err(format!("`{}` is in `[dependencies]` twice", d.name));
            }
            m.dependencies.push(d);
            continue;
        }
        if table == "run.secrets" {
            if let Some((name, value)) = line.split_once('=') {
                let name = name.trim();
                let to = value
                    .trim()
                    .strip_prefix('"')
                    .and_then(|v| v.strip_suffix('"'))
                    .unwrap_or("");
                secret_rule(name, to).map_err(|why| format!("in `[run.secrets]`, {why}"))?;
                if m.run_secrets.iter().any(|(n, _)| n == name) {
                    return Err(format!("`{name}` is in `[run.secrets]` twice"));
                }
                m.run_secrets.push((name.to_string(), to.to_string()));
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
        if let Some((key, value)) = line.split_once('=').map(|(k, v)| (k.trim(), v.trim())) {
            if let (Some(name), Some((_, model))) = (services::model_of(&table), models.last_mut())
            {
                model.line(name, key, value)?;
                continue;
            }
            if let (true, Some(d)) = (table == "database", &mut m.database) {
                services::database_line(d, key, value)?;
                continue;
            }
        }
        if table == "log" {
            if let Some((key, value)) = line.split_once('=') {
                let value = value.trim();
                match key.trim() {
                    "release" => {
                        let level = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
                        match level {
                            Some(l @ ("debug" | "info" | "warn" | "error")) => m.log_release = Some(l.to_string()),
                            _ => return Err(format!("`release` in `[log]` is `\"debug\"`, `\"info\"`, `\"warn\"` or `\"error\"`, not `{value}`")),
                        }
                    }
                    "crumbs" => match value.parse::<u32>() {
                        Ok(n) if n <= 1000 => m.log_crumbs = Some(n),
                        _ => {
                            return Err(format!(
                                "`crumbs` in `[log]` is a number from 0 to 1000, not `{value}`"
                            ))
                        }
                    },
                    _ => {}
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
            ("version", Some(v)) => {
                if let Err(meant) = own_version(&v) {
                    return Err(format!(
                        "`version` in `[package]` is three numbers, like \"1.2.3\", not `{v}`{}",
                        match meant {
                            Some(m) => format!("\nhelp: write `version = \"{m}\"`"),
                            None if v.split('.').filter(|p| p.parse::<u64>().is_ok()).count()
                                == 3 =>
                                format!("\nhelp: each is at most {}", u32::MAX),
                            None => String::new(),
                        }
                    ));
                }
                m.version = Some(v);
            }
            ("description", Some(v)) => {
                let long = v.chars().count() > 300;
                if v.trim().is_empty()
                    || long
                    || v.contains(['\\', '"'])
                    || v.contains(char::is_control)
                {
                    return Err("`description` in `[package]` is a line that says what the package is for: at most 300 characters, without `\\` or `\"`".into());
                }
                m.description = Some(v);
            }
            ("license", Some(v)) => {
                let plain = |c: char| c.is_ascii_alphanumeric() || "-.+() ".contains(c);
                if v.trim().is_empty() || !v.chars().all(plain) {
                    return Err(format!("`license` in `[package]` is a licence by its short name, like \"MIT\" or \"Apache-2.0\" (https://spdx.org/licenses), not `{v}`"));
                }
                m.license = Some(v);
            }
            ("repository", Some(v)) => {
                let plain = |c: char| c.is_ascii_alphanumeric() || "-._~/".contains(c);
                let rest = v.strip_prefix("https://").unwrap_or("");
                if !rest.contains('/') || !rest.chars().all(plain) {
                    return Err(format!("`repository` in `[package]` is where the source is, like \"https://github.com/acme/slugs\", not `{v}`"));
                }
                m.repository = Some(v);
            }
            ("name" | "namespace" | "version" | "description" | "license" | "repository", None) => {
                return Err(format!(
                    "`{}` in `[package]` must be text in double quotes, not `{value}`",
                    key.trim()
                ))
            }
            _ => {}
        }
    }
    *reading = 0..0;
    if m.database.as_ref().is_some_and(|d| d.file.is_empty()) {
        return Err("`[database]` has no `file`, like `file = \"data/shop.db\"`".into());
    }
    if m.database.is_some() && !said.iter().any(|s| s == "database.dialect") {
        return Err("`[database]` has no `dialect`: write `dialect = \"sqlite\"`".into());
    }
    for (name, model) in models {
        m.models.push(model.done(&name)?);
    }
    // A key a model is asked with is the host's alone, so no program is let read it.
    for model in &m.models {
        let grant = format!("Env({})", model.key.as_deref().unwrap_or_default());
        if m.run_grant.contains(&grant) || m.test_grant.contains(&grant) {
            return Err(format!(
                "`{grant}` is granted, and that is the key `[llm.{}]` is asked with, which a program never reads: leave out the grant",
                model.name
            ));
        }
    }
    m.name = name.ok_or("it has no `name` under `[package]`")?;
    // The name is what a build's files are called (`name.wasm`), so it is a file's name and
    // no path: `../x` would write outside the project.
    // One with a scope, `@acme/slugs`, is one that others can use, and its files are called by
    // what is after the scope.
    let scoped = m.name.starts_with('@') && crate::packages::is_package(&m.name);
    let plain = m.name.len() <= 100
        && m.name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && m.name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !m.name.contains("..");
    if !plain && !scoped {
        return Err(format!(
            "`name = \"{}\"` under `[package]` isn't a package's name: letters, digits, `-`, `_` and `.`, starting with a letter or a digit",
            m.name
        ));
    }
    let root = m.root();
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
pub fn layout(m: &Manifest, files: Vec<Found>, shown: &str) -> Result<Layout, Broken> {
    let root_space = m.root();
    let mut members = Vec::new();
    // Which folder gave each namespace, to catch two that give the same one.
    let mut gave: std::collections::HashMap<String, Vec<String>> = Default::default();
    for f in files {
        let mut namespace = root_space.clone();
        for folder in &f.folders {
            let part = pascal(folder);
            if !is_name(&part) {
                return Err(Broken::new(shown, format!(
                    "the folder `{}` can't be a namespace: name it with letters, digits, `_` or `-`, not starting with a digit",
                    f.folder
                )));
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
            package: 0,
        });
    }
    if let Some((namespace, folders)) = gave.iter().find(|(_, f)| f.len() > 1) {
        let mut folders = folders.clone();
        folders.sort();
        return Err(Broken::new(
            shown,
            format!(
                "{shown}: the folders `src/{}` both give the namespace `{namespace}`: rename one",
                folders.join("` and `src/")
            ),
        ));
    }
    if members.len() > crate::diag::MAX_USER_FILES {
        return Err(Broken::new(
            shown,
            format!(
                "{shown}: this project has {} files, and the most a project can have is {}",
                members.len(),
                crate::diag::MAX_USER_FILES
            ),
        ));
    }
    Ok(Layout {
        modules: Some(m.modules.clone()),
        models: Some(m.models.iter().map(|x| x.name.clone()).collect()),
        // Whoever reads the project's files reads these too (`with_database`).
        database: None,
        root: root_space,
        members,
        package: Some((m.name.clone(), m.version.clone().unwrap_or_default())),
        log: crate::project::LogSettings {
            release: m.log_release.clone(),
            crumbs: m.log_crumbs,
            building_release: false,
        },
        packages: Vec::new(),
    })
}

/// `layout` with the project's database, if its manifest has `[database]`: `read` gives the
/// files of its `db` folder, each a path as a message shows it and its text.
pub fn with_database(
    mut layout: Layout,
    m: &Manifest,
    read: impl FnOnce() -> Result<Vec<(String, String)>, Broken>,
) -> Result<Layout, Broken> {
    if m.database.is_some() {
        layout.database = Some(crate::migrations::database(read()?)?);
    }
    Ok(layout)
}

/// The places in a lock's `packages` of the package at `at` and of everything it needs,
/// found as Node finds them: a package's own `node_modules` first, then each folder above.
/// `at` first.
fn tree(packages: &crate::json::Value, at: &str) -> (Vec<String>, Vec<String>) {
    let mut seen: Vec<String> = Vec::new();
    // What a package needs and no entry is found for: Node would look above the project.
    // An optional or a peer dependency may well be missing; nothing else should be.
    let mut missing: Vec<String> = Vec::new();
    let mut todo = vec![at.to_string()];
    while let Some(place) = todo.pop() {
        if seen.contains(&place) {
            continue;
        }
        let e = packages.get(&place);
        seen.push(place.clone());
        for list in ["dependencies", "optionalDependencies", "peerDependencies"] {
            if let crate::json::Value::Obj(deps) = e.get(list) {
                for (dep, _) in deps {
                    let mut base = place.clone();
                    loop {
                        let candidate = format!("{base}/node_modules/{dep}");
                        if !matches!(packages.get(&candidate), crate::json::Value::Null) {
                            todo.push(candidate);
                            break;
                        }
                        match base.rsplit_once("/node_modules/") {
                            Some((up, _)) => base = up.to_string(),
                            None => {
                                let top = format!("node_modules/{dep}");
                                if !matches!(packages.get(&top), crate::json::Value::Null) {
                                    todo.push(top);
                                } else if list == "dependencies" && !missing.contains(dep) {
                                    missing.push(dep.clone());
                                }
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
    (seen, missing)
}

/// Whether `written` is a key of a lock's `packages` as npm writes one (see `check_pins`).
///
/// What follows a `node_modules` part is a package's name (or a scope and then a name),
/// and no npm name starts with `.` or `_` or is `node_modules`. So
/// `node_modules/.cairn/node_modules/x` is no key npm writes: the security audit of Phase 4
/// (4-1) put a package there, where Node found it before the pinned one, from the folder
/// `cairn run` used to run programs in. And `node_modules/node_modules/x` is none either:
/// Node's resolution of an import looks there, from any package's folder, before
/// `node_modules/x`.
fn lock_key(written: &str) -> bool {
    if written.is_empty() {
        return true;
    }
    let mut named = false;
    // Whether this part is a package's name: right after `node_modules`, or after a scope.
    let mut package = false;
    written.split('/').all(|part| {
        if part == ".." {
            return !named;
        }
        named = true;
        let fine = !part.is_empty()
            && part != "."
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'@'))
            && !(package
                && (part.starts_with('.') || part.starts_with('_') || part == "node_modules"));
        package = part == "node_modules" || (package && part.starts_with('@'));
        fine
    }) && !package
}

/// Whether `v` is a version as npm writes one in a lock (`1.2.3`, `1.0.0-rc.1+b5`), and not
/// another kind of spec npm would fetch by it (a git address, a folder, a range).
fn plain_version(v: &str) -> bool {
    let (core, rest) = match v.find(['-', '+']) {
        Some(i) => (&v[..i], &v[i + 1..]),
        None => (v, ""),
    };
    let numbers: Vec<&str> = core.split('.').collect();
    numbers.len() == 3
        && numbers
            .iter()
            .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
}

/// Whether npm fetches `from` as a registry's tarball, the one kind of address it holds to
/// the lock's integrity: an `https` address of the registry's shape (`.../name/-/name-1.0.0.tgz`),
/// on no host npm takes for a git repository. A git address that starts `https://` is fetched
/// with its integrity thrown away (the second review read npm's own fetcher), and plain
/// `http` is refused as a rule, though npm does check a hash over it.
fn registry_tarball(from: &str) -> Result<(), &'static str> {
    let Some(rest) = from.strip_prefix("https://") else {
        return Err(if from.starts_with("http://") {
            "not over https, which Cairn holds every package in a pin's tree to"
        } else {
            "not from a registry: npm checks no hash for a git address, a folder or a file, so nothing holds it to what was pinned"
        });
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.rsplit('@').next().unwrap_or(host).to_ascii_lowercase();
    let git_host = [
        "github.com",
        "gitlab.com",
        "bitbucket.org",
        "gist.github.com",
        "git.sr.ht",
    ]
    .iter()
    .any(|g| host == *g || host.ends_with(&format!(".{g}")));
    let shaped = path.contains("/-/")
        && path.ends_with(".tgz")
        && !path.contains(['#', '?'])
        && !path.split('/').any(|p| p == ".." || p == ".");
    if git_host || !shaped {
        return Err("not a registry's tarball: npm may fetch it as a git repository, and checks no hash then, so nothing holds it to what was pinned");
    }
    Ok(())
}

/// One package `cairn audit` asks about: its name and version, and the pin it is, or the
/// pin that needs it.
#[derive(Debug, PartialEq)]
pub struct Audited {
    pub name: String,
    pub version: String,
    /// The hash the lock records for it: what the pull-request summary shows a change of.
    pub integrity: String,
    /// The `[modules]` key of the pin that is this package or needs it.
    pub key: String,
    /// Whether it is the pinned package itself.
    pub pinned: bool,
    /// Every key that is this package or needs it, `key` first: a call through any of them
    /// is a call of it.
    pub keys: Vec<String>,
}

/// Every package the npm packages `[modules]` pins bring, each once, from a lock that
/// `check_pins` accepted: the pinned ones first, as `cairn.toml` lists them.
pub fn pinned_tree(modules: &[(String, Source)], lock: &str) -> Vec<Audited> {
    let Ok(lock) = crate::json::parse(lock) else {
        return Vec::new();
    };
    let packages = lock.get("packages");
    let mut out: Vec<Audited> = Vec::new();
    let mut needed: Vec<Audited> = Vec::new();
    for (key, source) in modules {
        let Source::Npm(p) = source else { continue };
        let at = format!("node_modules/{}", p.npm);
        let (mut places, _) = tree(packages, &at);
        if let crate::json::Value::Obj(entries) = packages {
            let under = format!("{at}/node_modules/");
            for (written, _) in entries {
                if written.starts_with(&under) && !places.contains(written) {
                    places.push(written.clone());
                }
            }
        }
        for place in places {
            let folder = place
                .rsplit_once("node_modules/")
                .map_or(place.as_str(), |(_, n)| n)
                .to_string();
            // The pinned package by the name `cairn.toml` pins (`check_pins` refuses an entry
            // that says it is another). An alias among what it needs (`"x": "npm:real@1"`)
            // is installed under `x` and is `real`: asked about as both, since a lock's
            // `name` is only what the lock says.
            let said = packages
                .get(&place)
                .get("name")
                .as_str()
                .map(str::to_string);
            let names: Vec<String> = if place == at {
                vec![p.npm.clone()]
            } else {
                match said {
                    Some(n) if n != folder => vec![n, folder.clone()],
                    _ => vec![folder.clone()],
                }
            };
            for name in names {
                let version = packages
                    .get(&place)
                    .get("version")
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                let integrity = packages
                    .get(&place)
                    .get("integrity")
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                let pinned = place == at;
                let known = |a: &&mut Audited| a.name == name && a.version == version;
                if let Some(a) = out.iter_mut().chain(needed.iter_mut()).find(known) {
                    if !a.keys.contains(key) {
                        a.keys.push(key.clone());
                    }
                    continue;
                }
                let entry = Audited {
                    name,
                    version,
                    integrity,
                    key: key.clone(),
                    pinned,
                    keys: vec![key.clone()],
                };
                if pinned {
                    out.push(entry);
                } else {
                    needed.push(entry);
                }
            }
        }
    }
    out.extend(needed);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "sha512-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==";

    fn with(line: &str) -> Result<Manifest, String> {
        manifest(&format!("[package]\nname = \"p\"\n\n[modules]\n{line}\n"))
    }

    fn pinned() -> Vec<(String, Source)> {
        with(&format!(
            "\"burst\" = {{ npm = \"fake-burst\", version = \"1.2.3\", integrity = \"{HASH}\" }}"
        ))
        .unwrap()
        .modules
    }

    /// What isn't read is refused by name (decision 0106).
    #[test]
    fn nothing_in_a_manifest_is_let_pass() {
        let whole = "# all there is\n[package] # its name\nname = \"p\"\nnamespace = \"P\"\nversion = \"1.0.0\"\ncairn = \"0.0\"\n\n[run]\ngrant = [\"Net\"]\n[run.secrets]\nA = \"b.test\"\n[ test ]\ngrant = []\n[log]\nrelease = \"info\"\ncrumbs = 3\n[modules]\n\"m\" = \"./m.mjs\"\n";
        let m = manifest(whole).unwrap();
        assert_eq!((m.run_grant.len(), m.log_crumbs), (1, Some(3)));
        for (lines, says) in [
            ("uses = []", "limit nothing"),
            // A version is three numbers, and the one meant is written out where it is clear
            // (decision 0141).
            ("version = \"1.2\"", "write `version = \"1.2.0\"`"),
            ("version = \"v1.2.3\"", "write `version = \"1.2.3\"`"),
            ("version = \"1.2.3-beta.1\"", "write `version = \"1.2.3\"`"),
            ("version = \"01.2.3\"", "write `version = \"1.2.3\"`"),
            ("version = \"1.2.3.4\"", "not `1.2.3.4`"),
            ("version = \"99999999999.0.0\"", "not `99999999999.0.0`"),
            ("version = \"\"", "not ``"),
            ("uses = [\"Net\"]", "limit nothing"),
            (
                "[dependencies]\nx = \"y\"",
                "names a package and its version, or its folder",
            ),
            ("[llm]", "a name of its own"),
            ("nmae = \"q\"", "did you mean `name`?"),
            ("author = \"me\"", "it has `name`, `namespace`"),
            ("version = 1", "text in double quotes"),
            ("name = \"q\"", "twice"),
            ("[package]", "twice"),
            ("[run]\ngrants = [\"Net\"]", "did you mean `grant`?"),
            (
                "[run.secret]\nA = \"b.test\"",
                "did you mean `[run.secrets]`?",
            ),
            ("[runs]\ngrant = [\"Net\"]", "did you mean `[run]`?"),
            ("[test]\ngrant = []\ngrant = [\"Net\"]", "twice"),
            ("[log]\nlevel = \"info\"", "`[log]` has no `level`"),
            ("[nonsense]", "the tables are"),
            ("[[run]]", "there is no table"),
            ("[run", "isn't a table"),
            ("just words", "isn't `name = value`"),
        ] {
            let why = manifest(&format!("[package]\nname = \"p\"\n{lines}\n")).unwrap_err();
            assert!(why.contains(says), "{lines}: {why}");
        }
        let why = manifest("name = \"p\"\n[package]\nname = \"p\"\n").unwrap_err();
        assert!(why.contains("under no table"), "{why}");
        // The mark some editors start a file with is no part of it.
        assert!(manifest("\u{feff}[package]\nname = \"p\"\n").is_ok());
        // A secret written where its host goes is never repeated.
        let why =
            manifest("[package]\nname = \"p\"\n[run.secrets]\nSTRIPE sk_live_abc\n").unwrap_err();
        assert!(
            why.contains("[run.secrets]") && !why.contains("sk_live"),
            "{why}"
        );
    }

    /// A lock with the pinned package, and what else is written into its entry.
    fn lock(entry: &str, more: &str) -> String {
        format!(
            r#"{{"lockfileVersion":3,"packages":{{"":{{}},"node_modules/fake-burst":{{"version":"1.2.3","integrity":"{HASH}"{entry}}}{more}}}}}"#
        )
    }

    fn on_disk(version: &'static str) -> impl Fn(&str) -> Option<String> {
        move |name| (name == "fake-burst").then(|| format!(r#"{{"version":"{version}"}}"#))
    }

    /// A grant is read before the program is, so a capability a program may declare is
    /// taken as written (decision 0093), and a near miss of the language's isn't.
    #[test]
    fn a_grant_may_name_what_a_program_declares() {
        assert_eq!(
            capabilities("Tool, Tracker.Search,Tracker, Net").unwrap(),
            ["Tool", "Tracker.Search", "Tracker", "Net"]
        );
        for wrong in [
            "Nett",
            "Net.Mine",
            "Tracker.",
            "Tracker..Search",
            "Db.Reed",
            "1Tracker.Search",
        ] {
            assert!(capabilities(wrong).is_err(), "{wrong}");
        }
    }

    /// `[log]` (decision 0087): a release level of the four, and a trail of 0 to 1,000.
    #[test]
    fn log_settings_are_read_or_refused() {
        let log = |lines: &str| manifest(&format!("[package]\nname = \"p\"\n\n[log]\n{lines}\n"));
        let m = log("release = \"warn\"\ncrumbs = 0").unwrap();
        assert_eq!(
            (m.log_release.as_deref(), m.log_crumbs),
            (Some("warn"), Some(0))
        );
        assert_eq!(log("").unwrap().log_release, None);
        assert!(log("release = \"loud\"")
            .unwrap_err()
            .contains("`release` in `[log]`"));
        assert!(log("release = info").is_err());
        assert!(log("crumbs = 1001").unwrap_err().contains("from 0 to 1000"));
        assert!(log("crumbs = -1").is_err());
    }

    #[test]
    fn an_older_cairn_refuses_a_project_for_a_later_one() {
        let project = |cairn: &str| format!("[package]\nname = \"shop\"\ncairn = {cairn}\n");
        let read = |cairn: &str, this: &str| manifest_for(&project(cairn), this, &mut (0..0));
        for (cairn, this) in [
            ("\"0.1\"", "0.1.0"),
            ("\"0.1\"", "0.1.7"),
            ("\"0.1.2\"", "0.1.2"),
            ("\"0.1.9\"", "0.1.10"),
            ("\"0.0.66\"", "0.1.0"),
            ("\"0.1\"", "0.2.0"),
            // A build of no release.
            ("\"9.9\"", "0.0.0"),
        ] {
            let m = read(cairn, this).unwrap_or_else(|e| panic!("{cairn} on {this}: {e}"));
            assert_eq!(m.cairn.as_deref(), Some(cairn.trim_matches('"')));
        }
        for (cairn, this) in [
            ("\"0.2\"", "0.1.9"),
            ("\"0.1.3\"", "0.1.2"),
            ("\"1.0\"", "0.9.9"),
        ] {
            let why = read(cairn, this).unwrap_err();
            assert!(why.contains("or later, and this is"), "{why}");
        }
        for cairn in [
            "0.1",
            "\"1\"",
            "\"^0.1\"",
            "\">=0.1\"",
            "\"0.1.x\"",
            "\"0.1.2.3\"",
            "\"0.01\"",
            "\"0.+1\"",
            "\"\"",
        ] {
            let why = read(cairn, "0.1.0").unwrap_err();
            assert!(why.contains("oldest Cairn"), "{cairn}: {why}");
        }
        // The version is what is wrong, whatever else this Cairn can't read; and the key
        // means nothing in another table.
        let later = "[modules]\nnew = [syntax]\n[package]\nname = \"shop\"\ncairn = \"0.2\"\n";
        assert!(manifest_for(later, "0.1.0", &mut (0..0))
            .unwrap_err()
            .contains("Cairn 0.2 or later"));
        let other = "[package]\nname = \"shop\"\n[modules]\ncairn = \"./9.9\"\n";
        assert_eq!(
            manifest_for(other, "0.1.0", &mut (0..0)).unwrap().cairn,
            None
        );
    }

    #[test]
    fn a_pin_is_read_whole() {
        assert_eq!(
            pinned(),
            vec![(
                "burst".to_string(),
                Source::Npm(Pin {
                    npm: "fake-burst".into(),
                    version: "1.2.3".into(),
                    integrity: HASH.into()
                })
            )]
        );
        let scoped = with(&format!(
            "x = {{ npm = \"@acme/x\", version = \"2.0.0-beta.1\", integrity = \"{HASH}\" }}"
        ));
        assert!(scoped.is_ok(), "{scoped:?}");
        assert_eq!(
            with("\"shapes\" = \"./js/shapes.mjs\"").unwrap().modules[0].1,
            Source::File("./js/shapes.mjs".into())
        );
    }

    #[test]
    fn an_npm_package_is_pinned_or_refused() {
        let bare = with("\"confetti\" = \"canvas-confetti\"").unwrap_err();
        assert!(
            bare.contains("without pinning it") && bare.contains("npm = \"canvas-confetti\""),
            "{bare}"
        );
        for (line, says) in [
            (format!("x = {{ npm = \"x\", version = \"^1.2.3\", integrity = \"{HASH}\" }}"), "one exact version"),
            (format!("x = {{ npm = \"x\", version = \"1.2\", integrity = \"{HASH}\" }}"), "one exact version"),
            ("x = { npm = \"x\", version = \"1.2.3\", integrity = \"sha1-abc\" }".to_string(), "SHA-512"),
            ("x = { npm = \"x\", version = \"1.2.3\" }".to_string(), "all three"),
            (format!("x = {{ npm = \"X\", version = \"1.2.3\", integrity = \"{HASH}\" }}"), "isn't an npm package's name"),
            (format!("x = {{ npm = \"x\", version = \"1.2.3\", integrity = \"{HASH}\", scripts = \"yes\" }}"), "which a pin doesn't"),
            (format!("x = {{ npm = \"x\", npm = \"y\", version = \"1.2.3\", integrity = \"{HASH}\" }}"), "twice"),
        ] {
            let why = with(&line).unwrap_err();
            assert!(why.contains(says), "{line}: {why}");
        }
    }

    #[test]
    fn what_npm_installed_is_held_to_the_pin() {
        let m = pinned();
        let ok = |lock_text: &str, disk: &dyn Fn(&str) -> Option<String>| {
            check_pins(&m, Some(lock_text), disk, None)
        };
        assert_eq!(ok(&lock("", ""), &on_disk("1.2.3")), Ok(()));
        // A file module needs nothing installed.
        assert_eq!(
            check_pins(
                &with("s = \"./s.mjs\"").unwrap().modules,
                None,
                &|_| None,
                None
            ),
            Ok(())
        );
        let refused = |r: Result<(), String>, says: &str| {
            let why = r.unwrap_err();
            assert!(why.contains(says), "wanted {says:?} in {why}");
        };
        refused(
            check_pins(&m, None, &on_disk("1.2.3"), None),
            "no package-lock.json",
        );
        refused(
            ok(
                r#"{"lockfileVersion":1,"dependencies":{}}"#,
                &on_disk("1.2.3"),
            ),
            "npm 6 or older",
        );
        refused(
            ok(
                r#"{"lockfileVersion":3,"packages":{"":{}}}"#,
                &on_disk("1.2.3"),
            ),
            "which package-lock.json doesn't have",
        );
        refused(
            ok(
                &lock("", "").replace("\"1.2.3\"", "\"1.2.4\""),
                &on_disk("1.2.3"),
            ),
            "package-lock.json has 1.2.4",
        );
        refused(
            ok(
                &lock("", "").replace("sha512-AAAA", "sha512-BBBB"),
                &on_disk("1.2.3"),
            ),
            "isn't the one cairn.toml pins",
        );
        refused(
            ok(&lock(",\"link\":true", ""), &on_disk("1.2.3")),
            "linked to a folder",
        );
        refused(ok(&lock("", ""), &|_| None), "isn't in node_modules");
        refused(
            ok(&lock("", ""), &on_disk("1.2.4")),
            "node_modules has 1.2.4",
        );
        refused(
            ok(&lock(",\"hasInstallScript\":true", ""), &on_disk("1.2.3")),
            "fake-burst runs a script",
        );
    }

    #[test]
    fn the_tree_cairn_audit_asks_about_is_each_package_once() {
        let deep = lock(
            r#","dependencies":{"a":"1.0.0"}"#,
            r#","node_modules/fake-burst/node_modules/a":{"version":"1.0.0","dependencies":{"b":"2.0.0"}},"node_modules/b":{"version":"2.0.0"},"node_modules/unrelated":{"version":"9.9.9"}"#,
        );
        let got: Vec<(String, String, bool)> = pinned_tree(&pinned(), &deep)
            .into_iter()
            .map(|a| (a.name, a.version, a.pinned))
            .collect();
        assert_eq!(
            got,
            vec![
                ("fake-burst".into(), "1.2.3".into(), true),
                ("a".into(), "1.0.0".into(), false),
                ("b".into(), "2.0.0".into(), false),
            ]
        );
        // Pinned under two names, it is one package that either name calls, and so is what it
        // needs.
        let mut twice = pinned();
        twice.push(("again".into(), twice[0].1.clone()));
        let keys: Vec<Vec<String>> = pinned_tree(&twice, &deep)
            .into_iter()
            .map(|a| a.keys)
            .collect();
        assert_eq!(keys, vec![vec![twice[0].0.clone(), "again".into()]; 3]);
        // An alias is asked about under the package it really is (milestone 7's review).
        let aliased = lock(
            r#","dependencies":{"string-width-cjs":"npm:string-width@4.2.3"}"#,
            r#","node_modules/string-width-cjs":{"name":"string-width","version":"4.2.3"}"#,
        );
        let names: Vec<String> = pinned_tree(&pinned(), &aliased)
            .into_iter()
            .map(|a| a.name)
            .collect();
        assert_eq!(names, ["fake-burst", "string-width", "string-width-cjs"]);
        // The pin is asked about by the name `cairn.toml` pins, whatever its entry says.
        let renamed = lock(r#","name":"left-pad""#, "");
        assert_eq!(pinned_tree(&pinned(), &renamed)[0].name, "fake-burst");
    }

    /// Found by milestone 7's review: ways a lock that names the pinned version and hash
    /// could still have npm install something else. A second key for the pinned folder,
    /// which npm installs over the first; a git or folder address, which npm checks no hash
    /// for; and a linked package among what the module needs.
    #[test]
    fn a_lock_that_would_install_something_else_is_refused() {
        let m = pinned();
        let ok = |lock: &str| check_pins(&m, Some(lock), &on_disk("1.2.3"), None);
        for alias in [
            "node_modules/./fake-burst",
            "node_modules/fake-burst/",
            "./node_modules/fake-burst",
            "node_modules/x/../fake-burst",
            "node_modules//fake-burst",
            "node_modules\\\\fake-burst",
        ] {
            let swapped = lock(
                "",
                &format!(r#","{alias}":{{"version":"1.2.3","integrity":"sha512-evil"}}"#),
            );
            let why = ok(&swapped).unwrap_err();
            assert!(
                why.contains("isn't how npm writes a folder"),
                "{alias}: {why}"
            );
        }
        // A package under a folder whose name no package can have: Node finds it first from
        // a folder there (the security audit of Phase 4, 4-1).
        for shadow in [
            "node_modules/.cairn/node_modules/fake-burst",
            "node_modules/_x/node_modules/fake-burst",
            "node_modules/node_modules/fake-burst",
            "node_modules/@acme/node_modules",
            "node_modules/@acme/.hidden",
            "node_modules/@acme",
            "node_modules",
        ] {
            let why = ok(&lock(
                "",
                &format!(r#","{shadow}":{{"version":"1.2.3","resolved":"git+https://github.com/a/b.git#c"}}"#),
            ))
            .unwrap_err();
            assert!(
                why.contains("isn't how npm writes a folder"),
                "{shadow}: {why}"
            );
        }
        assert_eq!(
            ok(&lock("", r#","node_modules/@acme/x":{"version":"1.0.0"}"#)),
            Ok(())
        );
        // With no address, npm fetches the version as written: only a plain one is taken.
        for version in ["github:evil/x", "file:../x", "^1.2.3", "1.2", ""] {
            let why = ok(&lock(
                r#","dependencies":{"helper":"1.0.0"}"#,
                &format!(r#","node_modules/helper":{{"version":"{version}"}}"#),
            ))
            .unwrap_err();
            assert!(why.contains("with no address"), "{version}: {why}");
        }
        for version in ["1.0.0", "2.10.3-rc.1", "1.0.0+build.5"] {
            assert_eq!(
                ok(&lock(
                    r#","dependencies":{"helper":"1.0.0"}"#,
                    &format!(r#","node_modules/helper":{{"version":"{version}"}}"#),
                )),
                Ok(()),
                "{version}"
            );
        }
        let cased = lock("", r#","node_modules/Fake-Burst":{"version":"1.2.3"}"#);
        assert!(
            ok(&cased).unwrap_err().contains("two entries"),
            "{:?}",
            ok(&cased)
        );
        // A workspace's own folder is a key npm writes, and is no alias.
        assert_eq!(
            ok(&lock("", r#","packages/app":{"version":"1.0.0"}"#)),
            Ok(())
        );
        for from in [
            "git+ssh://git@example.com/evil.git#abc",
            "git+file:///tmp/evil#abc",
            "file:../evil",
            "http://registry.example/fake-burst-1.2.3.tgz",
        ] {
            let why = ok(&lock(&format!(r#","resolved":"{from}""#), "")).unwrap_err();
            assert!(
                (why.contains("not from a registry") || why.contains("not over https"))
                    && why.contains(from),
                "{why}"
            );
        }
        assert_eq!(
            ok(&lock(
                r#","resolved":"https://registry.npmjs.org/fake-burst/-/fake-burst-1.2.3.tgz""#,
                ""
            )),
            Ok(())
        );
        // What the module needs, linked: its target's install script would never be seen.
        let linked = lock(
            r#","dependencies":{"helper":"1.0.0"}"#,
            r#","node_modules/helper":{"resolved":"vendor/helper","link":true},"vendor/helper":{"version":"1.0.0","hasInstallScript":true}"#,
        );
        let why = ok(&linked).unwrap_err();
        assert!(
            why.contains("helper, which fake-burst needs, is linked to a folder"),
            "{why}"
        );
        let from_git = lock(
            r#","dependencies":{"helper":"1.0.0"}"#,
            r#","node_modules/helper":{"version":"1.0.0","resolved":"git+https://example.com/h.git#abc"}"#,
        );
        assert!(ok(&from_git)
            .unwrap_err()
            .contains("helper, which fake-burst needs, coming from"));
    }

    /// Found by the second review, of the first review's fixes: a git address that starts
    /// `https://`, two keys for one folder through a character the file system folds and
    /// Rust's lower-casing doesn't, an entry under the pin's folder no entry lists, a
    /// dependency with no entry, and the pin's entry saying it is another package. And what
    /// the first fixes refused that npm writes itself: a folder beside the project.
    #[test]
    fn a_lock_is_read_as_npm_writes_one_and_nothing_else() {
        let m = pinned();
        let ok = |lock: &str| check_pins(&m, Some(lock), &on_disk("1.2.3"), None);
        for from in [
            "https://github.com/owner/repo.git#abc",
            "https://github.com/owner/repo#abc",
            "https://gitlab.com/owner/repo.git#abc",
            "https://bitbucket.org/owner/repo#abc",
            "https://codeload.github.com/owner/repo/tar.gz/abc",
            "https://example.com/fake-burst-1.2.3.tar.gz",
            "https://registry.example/fake-burst/-/fake-burst-1.2.3.tgz#x",
        ] {
            let why = ok(&lock(&format!(r#","resolved":"{from}""#), "")).unwrap_err();
            assert!(why.contains("not a registry's tarball"), "{from}: {why}");
        }
        let http = ok(&lock(
            r#","resolved":"http://localhost:4873/fake-burst/-/fake-burst-1.2.3.tgz""#,
            "",
        ))
        .unwrap_err();
        assert!(http.contains("not over https"), "{http}");
        for good in [
            "https://registry.npmjs.org/fake-burst/-/fake-burst-1.2.3.tgz",
            "https://npm.example.com/@acme/x/-/x-1.0.0.tgz",
        ] {
            assert_eq!(
                ok(&lock(&format!(r#","resolved":"{good}""#), "")),
                Ok(()),
                "{good}"
            );
        }
        for alias in [
            "node_modules/fake-bur\u{17f}t",
            "node_modules/FAKE-B~1",
            "node_modules/fake-burst\u{200b}",
        ] {
            let why = ok(&lock("", &format!(r#","{alias}":{{"version":"1.2.3"}}"#))).unwrap_err();
            assert!(
                why.contains("isn't how npm writes a folder"),
                "{alias}: {why}"
            );
        }
        // npm writes `../shared` for `"shared": "file:../shared"`: not the pin's, and taken.
        let beside = lock(
            "",
            r#","node_modules/shared":{"resolved":"../shared","link":true},"../shared":{"version":"1.0.0"}"#,
        );
        assert_eq!(ok(&beside), Ok(()));
        assert!(ok(&lock(
            "",
            r#","node_modules/x/../../y":{"version":"1.0.0"}"#
        ))
        .is_err());
        // Under the pin's folder, listed or not: its rules hold.
        let unlisted = lock(
            "",
            r#","node_modules/fake-burst/node_modules/helper":{"version":"1.0.0","hasInstallScript":true}"#,
        );
        assert!(ok(&unlisted)
            .unwrap_err()
            .contains("helper, which fake-burst needs, runs a script"));
        let unlisted_git = lock(
            "",
            r#","node_modules/fake-burst/node_modules/helper":{"version":"1.0.0","resolved":"git+ssh://git@example.com/h.git#abc"}"#,
        );
        assert!(ok(&unlisted_git).is_err());
        // A dependency with no entry would come from above the project; an optional one may.
        let needs = lock(r#","dependencies":{"helper":"1.0.0"}"#, "");
        assert!(ok(&needs)
            .unwrap_err()
            .contains("needs helper, and package-lock.json has no entry"));
        assert_eq!(
            ok(&lock(r#","optionalDependencies":{"helper":"1.0.0"}"#, "")),
            Ok(())
        );
        // The pin's entry may not say it is another package.
        let renamed = lock(r#","name":"left-pad""#, "");
        assert!(ok(&renamed)
            .unwrap_err()
            .contains("says it is left-pad: an alias isn't a pin"));
        // A pinned package's folder that is a link on disk.
        let linked = check_pins(
            &m,
            Some(&lock("", "")),
            &|_| Some("{\"cairn:link\":true}".to_string()),
            None,
        );
        assert!(linked.unwrap_err().contains("is a link to a folder"));
    }

    /// A package's name is what its built files are called, so it is no path.
    #[test]
    fn a_package_name_is_a_files_name() {
        let named = |n: &str| {
            manifest(&format!(
                "[package]\nname = \"{n}\"\nnamespace = \"Acme\"\n"
            ))
        };
        for bad in [
            "../victim/owned",
            "a/b",
            "a\\\\b",
            ".hidden",
            "",
            "a..b",
            "a b",
        ] {
            assert!(named(bad).is_err(), "{bad:?} was taken");
        }
        for good in ["acme", "acme-support", "shared_rules", "v2.shop", "9lives"] {
            assert!(
                named(good).is_ok(),
                "{good:?} was refused: {:?}",
                named(good)
            );
        }
    }

    #[test]
    fn a_script_anywhere_in_what_the_module_needs_is_refused() {
        let m = pinned();
        // fake-burst needs a, found in its own node_modules; a needs b, found at the top.
        let deep = lock(
            r#","dependencies":{"a":"1.0.0"}"#,
            r#","node_modules/fake-burst/node_modules/a":{"version":"1.0.0","dependencies":{"b":"1.0.0"}},"node_modules/b":{"version":"1.0.0","hasInstallScript":true},"node_modules/unrelated":{"hasInstallScript":true}"#,
        );
        let why = check_pins(&m, Some(&deep), &on_disk("1.2.3"), None).unwrap_err();
        assert!(
            why.contains("b, which fake-burst needs, runs a script"),
            "{why}"
        );
        // A package nothing the module needs reaches isn't asked about.
        let apart = lock("", r#","node_modules/unrelated":{"hasInstallScript":true}"#);
        assert_eq!(
            check_pins(&m, Some(&apart), &on_disk("1.2.3"), None),
            Ok(())
        );
    }

    #[test]
    fn a_database_and_models_are_read() {
        let of = |rest: &str| manifest(&format!("[package]\nname = \"shop\"\n{rest}"));
        let m = of("[database]\ndialect = \"sqlite\"\nfile = \"data/shop.db\"\n[llm.fast]\nmodel = \"anthropic/claude-haiku-5-5\"\nkey = \"ANTHROPIC_API_KEY\"\ntokens = 500_000\n[llm.home]\nmodel = \"openai/llama\"\nurl = \"http://localhost:11434/v1/\"\ncalls = 7\n").unwrap();
        let kept = m.database.unwrap();
        assert_eq!((kept.file.as_str(), kept.seconds), ("data/shop.db", None));
        let slow =
            of("[database]\ndialect = \"sqlite\"\nfile = \"a.db\"\nseconds = 1_800\n").unwrap();
        assert_eq!(slow.database.unwrap().seconds, Some(1800));
        let far =
            of("[database]\ndialect = \"sqlite\"\nfile = \"mes données/日本 (1).db\"\n").unwrap();
        assert_eq!(far.database.unwrap().file, "mes données/日本 (1).db");
        let [fast, home] = &m.models[..] else {
            panic!("two models")
        };
        assert_eq!(
            (fast.provider.as_str(), fast.model.as_str()),
            ("anthropic", "claude-haiku-5-5")
        );
        assert_eq!((fast.calls, fast.tokens), (services::CALLS, 500_000));
        assert_eq!(home.url.as_deref(), Some("http://localhost:11434/v1"));
        assert_eq!((home.key.as_deref(), home.calls), (None, 7));
        // Each is refused, with a word of why.
        for (bad, why) in [
            (
                "[database]\ndialect = \"sqlite\"\nfile = \"a.db\"\nseconds = 0\n",
                "from 1 to 3600",
            ),
            (
                "[database]\ndialect = \"sqlite\"\nfile = \"a.db\"\nseconds = 1.5\n",
                "from 1 to 3600",
            ),
            (
                "[database]\ndialect = \"sqlite\"\nfile = \"a.db\"\nseconds = 3601\n",
                "not `3601`",
            ),
            ("[database]\nfile = \"a.db\"\n", "dialect"),
            ("[database]\ndialect = \"sqlite\"\n", "no `file`"),
            (
                "[database]\ndialect = \"postgres\"\nfile = \"a.db\"\n",
                "isn't built yet",
            ),
            (
                "[database]\ndialect = \"sqlite\"\nfile = \"../a.db\"\n",
                "in the project",
            ),
            (
                "[database]\ndialect = \"sqlite\"\nfile = \"/etc/a.db\"\n",
                "in the project",
            ),
            (
                "[database]\ndialect = \"sqlite\"\nfile = \"file:a.db?mode=memory\"\n",
                "in the project",
            ),
            (
                "[database]\ndialect = \"sqlite\"\nfile = \":memory:\"\n",
                "in the project",
            ),
            (
                "[database]\ndialect = \"sqlite\"\nfile = \"a//b.db\"\n",
                "in the project",
            ),
            (
                "[database]\ndialect = \"sqlite\"\nfile = \"a`; b`.db\"\n",
                "a character it can't have",
            ),
            (
                "[database]\ndialect = \"sqlite\"\nfile = \"a\rb.db\"\n",
                "a character it can't have",
            ),
            (
                "[database]\ndialect = \"sqlite\"\nfile = \"a\u{202e}bd.b\"\n",
                "a character it can't have",
            ),
            (
                "[database]\ndialect = \"sqlite\"\nfile = \"a\u{2028}b.db\"\n",
                "a character it can't have",
            ),
            // A line break ends the line, so the name has no end.
            (
                "[database]\ndialect = \"sqlite\"\nfile = \"a\nb.db\"\n",
                "in the project",
            ),
            ("[database]\nfiles = \"a.db\"\n", "did you mean `file`"),
            ("[llm]\nmodel = \"x\"\n", "a name of its own"),
            ("[llm.Fast]\n", "isn't a model's name"),
            ("[llm.a.b]\n", "isn't a model's name"),
            ("[llm.fast]\nkey = \"K\"\n", "has no `model`"),
            ("[llm.fast]\nmodel = \"gpt\"\nkey = \"K\"\n", "who is asked"),
            (
                "[llm.fast]\nmodel = \"mistral/x\"\nkey = \"K\"\n",
                "starts with",
            ),
            ("[llm.fast]\nmodel = \"openai/x\"\n", "has no `key`"),
            (
                "[run]\ngrant = [\"Env(K)\"]\n[llm.fast]\nmodel = \"openai/x\"\nkey = \"K\"\n",
                "`Env(K)` is granted, and that is the key `[llm.fast]` is asked with",
            ),
            (
                "[llm.fast]\nmodel = \"openai/x\"\nkey = \"K\"\n[test]\ngrant = [\"Env(K)\"]\n",
                "which a program never reads",
            ),
            (
                "[llm.fast]\nurl = \"http://models.localhost\"\n",
                "on this machine",
            ),
            (
                "[llm.fast]\nmodel = \"openai/x\"\nurl = \"https://localhost.example.com\"\n",
                "has no `key`",
            ),
            (
                "[llm.fast]\nurl = \"http://api.example.com\"\n",
                "on this machine",
            ),
            (
                "[llm.fast]\nurl = \"https://k:v@api.example.com\"\n",
                "on this machine",
            ),
            (
                "[llm.fast]\nurl = \"http://127.0.0.1@example.com\"\n",
                "on this machine",
            ),
            ("[llm.fast]\ncalls = 0\n", "from 1"),
            ("[llm.fast]\ntokens = \"lots\"\n", "most tokens"),
            ("[llm.fast]\ntemperature = 1\n", "has no `temperature`"),
            ("[llm.fast]\ncalls = 1\ncalls = 2\n", "there twice"),
            (
                "[llm.fast]\nmodel = \"openai/x\"\nkey = \"K\"\n[llm.fast]\n",
                "there twice",
            ),
        ] {
            let said = of(bad).unwrap_err();
            assert!(said.contains(why), "{bad}: {said}");
        }
        // A key pasted where its variable's name goes isn't shown again.
        let said = of("[llm.fast]\nkey = \"sk-demo-abc123\"\n").unwrap_err();
        assert!(
            said.contains("never the key") && !said.contains("demo"),
            "{said}"
        );
    }
}
