//! `cairn publish` (decision 0148): what has to be so before a package is given away, what its
//! new version may be, and what goes in the archive. Both commands build it, test it and ask
//! the registry themselves; what they say is said here.

use crate::fetching::{asks_of, declares, listed, with_places, Folder, Published};
use crate::json::{obj, Value};
use crate::lock::Version;
use crate::manifest::{self, Manifest, Source};
use crate::offers::{difference, least, offer, Change};
use crate::packages::{namespace_of, Dependency};
use crate::syntax::lexer::{TokenKind, P};

pub const USAGE: &str = "cairn publish [--dry-run] [--yes] [-- <options for npm publish>]";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asked {
    /// Everything but the publishing.
    pub dry: bool,
    pub yes: bool,
    /// What follows `--`, which npm is given.
    pub npm: Vec<String>,
}

pub fn asked(args: &[String]) -> Result<Asked, String> {
    let mut out = Asked::default();
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--dry-run" => out.dry = true,
            "--yes" => out.yes = true,
            "--" => {
                out.npm = rest.by_ref().cloned().collect();
                // They reach npm through a shell on Windows.
                let plain = |c: char| c.is_ascii_alphanumeric() || "-_=.,/:@".contains(c);
                let ours = |a: &str| ["--registry", "--dry-run"].iter().any(|o| a == *o || a.starts_with(&format!("{o}=")));
                if let Some(a) = out.npm.iter().find(|a| ours(a) || a.contains(":registry")) {
                    return Err(format!("error: `{a}` isn't for npm to be told: `CAIRN_NPM_REGISTRY` names another registry, and `cairn publish --dry-run` publishes nothing\n"));
                }
                if let Some(odd) = out.npm.iter().find(|a| !a.chars().all(plain)) {
                    return Err(format!("error: `{odd}` can't be handed to npm: letters, digits and `-_=.,/:@`\n"));
                }
            }
            other => {
                return Err(format!(
                    "error: `cairn publish` doesn't take `{other}`: it publishes the project it is run in\nusage: {USAGE}\n"
                ))
            }
        }
    }
    Ok(out)
}

pub const NO_PROJECT: &str =
    "error: there is no `cairn.toml` here or in a folder above, so there is nothing to publish\n";

/// A package that could be published, as far as its `cairn.toml` says.
#[derive(Debug)]
pub struct Ready {
    pub m: Manifest,
    pub name: String,
    pub version: Version,
}

/// Whether the package that `text`, its `cairn.toml`, describes can be given to others. All that
/// is in the way is said at once.
pub fn ready(text: &str, shown: &str) -> Result<Ready, String> {
    let m = manifest::read(text, shown).map_err(String::from)?;
    let mut wrong: Vec<String> = Vec::new();
    if !crate::packages::is_package(&m.name) {
        wrong.push(format!("`{}` can't be a package's name on npm: lower-case letters, digits, `-`, `_` and `.`, maybe after a scope, like `slugs` or `@acme/slugs`", m.name));
    }
    let root = namespace_of(&m.name);
    if let Some(own) = m.namespace.as_ref().filter(|n| **n != root) {
        wrong.push(format!("it has `namespace = \"{own}\"`, and a package that others use has the one its name gives, `{root}`: take the line out"));
    }
    let version = m.version.as_deref().and_then(Version::read);
    if version.is_none() {
        wrong.push("it has no version: `version = \"0.1.0\"` for a first one".into());
    }
    if m.description.is_none() {
        wrong.push(
            "it doesn't say what it is for: `description = \"Titles as web addresses\"`".into(),
        );
    }
    if m.license.is_none() {
        wrong.push("it has no licence, and without one nobody may use it: `license = \"MIT\"`, say, and the licence's text in a file called LICENSE".into());
    }
    for d in m.dependencies.iter().filter(|d| d.version.is_none()) {
        wrong.push(format!("`{}` under `[dependencies]` is a folder of yours, which nobody else has: publish that one first, and then `cairn add {}`", d.name, d.name));
    }
    match (wrong.is_empty(), version) {
        (true, Some(version)) => Ok(Ready {
            name: m.name.clone(),
            version,
            m,
        }),
        _ => Err(format!(
            "{shown} isn't one that can be published:\n  - {}",
            wrong.join("\n  - ")
        )),
    }
}

/// A program that uses the package and does nothing else, and lets it do all it can. It is
/// checked as this one sees it: what is wrong only for others is seen by nobody at home.
pub fn user_of(m: &Manifest) -> Manifest {
    let npm = |s: &Source| matches!(s, Source::Npm(_));
    Manifest {
        name: "whoever-uses-it".into(),
        modules: (m.modules.iter().filter(|(_, s)| npm(s)).cloned()).collect(),
        models: m.models.clone(),
        dependencies: vec![Dependency {
            name: m.name.clone(),
            path: ".".into(),
            uses: (crate::check::ty::CAPABILITIES.iter())
                .map(|c| c.to_string())
                .collect(),
            modules: (m.modules.iter())
                .map(|(_, s)| match s {
                    Source::File(path) => path.clone(),
                    Source::Npm(pin) => pin.npm.clone(),
                })
                .collect(),
            ..Dependency::default()
        }],
        ..Manifest::default()
    }
}

/// The version to compare this one with: the last before it. The error is a version that is
/// there already.
pub fn before(r: &Ready, there: &[Published]) -> Result<Option<Version>, String> {
    if there.iter().any(|p| p.version == r.version) {
        let last = there.iter().map(|p| p.version).max().unwrap_or(r.version);
        return Err(format!(
            "`{}` {} is out already, and a version is never published twice\nhelp: write a later one in cairn.toml. The last is {last}",
            r.name, r.version
        ));
    }
    Ok(there
        .iter()
        .map(|p| p.version)
        .filter(|v| *v < r.version)
        .max())
}

/// What is new since `old`, the version `before` gave with what is in it. The error is a version
/// that says less than what changed.
pub fn compared(
    r: &Ready,
    now: &Folder,
    old: Option<(Version, &Folder)>,
    out_already: &[Published],
) -> Result<String, String> {
    let offers = offer(&now.manifest, &now.sources)?;
    if offers.is_empty() {
        return Err(format!(
            "`{}` offers nothing: another package sees what is `public` in the files under `src/`, and nothing of `src/main.crn`",
            r.name
        ));
    }
    let asks = asks_of(now, &r.m, &r.name, &declares(&r.name, now));
    let mut out = format!("{} {}", r.name, r.version);
    let last = later(r, out_already);
    match old {
        None if last.is_some() => {
            out.push_str(", which is before every version that is out, so there is nothing to compare it with.\n");
        }
        None => out.push_str(", its first version.\n"),
        Some((v, _)) if v.0 == 0 && r.version.0 > 0 => {
            out.push_str(&format!(", after {v}. From 1.0 on, a change that breaks somebody needs a new first number.\n"));
        }
        Some((v, _)) => out.push_str(&format!(", after {v}.\n")),
    }
    if let Some(last) = last {
        out.push_str(&format!("  {last} is out, which is later: `cairn add {}` goes on taking that one, and so does npm. This one goes out as `older`.\n", r.name));
    }
    if let Some((version, there)) = old {
        // One that an older Cairn took and this one can't read can't be compared.
        let was = offer(&there.manifest, &there.sources)
            .map_err(|why| format!("{} {version} can't be compared with: {why}", r.name))?;
        let theirs = manifest::read(&there.manifest, "cairn.toml").map_err(String::from)?;
        let mut d = difference(&was, &offers);
        for line in &theirs.dependencies {
            let same = r.m.dependencies.iter().find(|n| n.name == line.name);
            if let (Some(a), Some(b)) = (line.version, same.and_then(|n| n.version)) {
                if !a.fits(b) {
                    d.change = Change::Breaks;
                    d.breaks.push(format!(
                        "`{}` {} is now {}, and there is one version of it in a program",
                        line.name,
                        a.line(),
                        b.line()
                    ));
                }
            }
        }
        // Whoever has it has to let it do more before it goes on: in its line in `cairn.toml`,
        // and from JavaScript in what `instantiate` is given, where npm takes a version that
        // fits without a word.
        let was = asks_of(there, &theirs, &r.name, &declares(&r.name, there));
        let more = asks.uses.keys().filter(|u| !was.uses.contains_key(*u));
        let more = more.map(|u| format!("it asks for {}, and didn't", with_places(u, &asks)));
        let scripts = asks.modules.iter().filter(|m| !was.modules.contains(m));
        let scripts = scripts.map(|m| format!("it brings the JavaScript `{m}`, and didn't"));
        let more: Vec<String> = more.chain(scripts).collect();
        if !more.is_empty() {
            d.change = Change::Breaks;
            d.breaks.extend(more);
        }
        let least = least(version, d.change);
        if r.version < least {
            let (what, all) = match d.change {
                Change::Breaks => ("this can break whoever uses it", &d.breaks),
                _ => ("this is there to use now, and wasn't", &d.adds),
            };
            let help = match d.change {
                Change::Breaks => "help: write that version in cairn.toml, or put what was there back beside what is new",
                _ => "help: write that version in cairn.toml",
            };
            return Err(format!(
                "`{}` {} has to be {least} or later, since {version} is out and {what}:\n  - {}\n{help}",
                r.name,
                r.version,
                all.join("\n  - ")
            ));
        }
        for line in d.breaks.iter().map(|l| format!("  Changed: {l}\n")) {
            out.push_str(&line);
        }
        for line in d.adds.iter().map(|l| format!("  New: {l}\n")) {
            out.push_str(&line);
        }
        if d.change == Change::Fix {
            out.push_str("  What it offers is as it was.\n");
        }
        for line in d.notes.iter().map(|l| format!("  To know: {l}\n")) {
            out.push_str(&line);
        }
    }
    // What the ones who add it are told, said here first.
    let each: Vec<String> = asks.uses.keys().map(|u| with_places(u, &asks)).collect();
    let each: Vec<&str> = each.iter().map(String::as_str).collect();
    match (each.is_empty(), asks.modules.is_empty()) {
        (true, true) => out.push_str("  It asks for nothing.\n"),
        (false, _) => out.push_str(&format!("  It asks for {}.\n", listed(&each))),
        _ => {}
    }
    if !asks.modules.is_empty() {
        let all: Vec<String> = asks.modules.iter().map(|m| format!("`{m}`")).collect();
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        out.push_str(&format!(
            "  It brings JavaScript, {}, which Cairn can hold to nothing.\n",
            listed(&all)
        ));
    }
    for name in &asks.models {
        out.push_str(&format!("  It asks the model `{name}`, which whoever uses it has to have in their own cairn.toml, as `[llm.{name}]`.\n"));
    }
    Ok(out)
}

/// The last version that is out, if this one is before it: an older line that is still looked
/// after.
fn later(r: &Ready, there: &[Published]) -> Option<Version> {
    let last = there.iter().map(|p| p.version).max();
    last.filter(|v| *v > r.version)
}

/// Which of the project's files go in the archive, from its folder. `top` is what is in that
/// folder, by name. The JavaScript is apart, since what it imports comes too.
pub fn files(
    r: &Ready,
    top: &[String],
    sources: &[(String, String)],
) -> (Vec<String>, Vec<String>) {
    let shown = [
        "readme",
        "license",
        "licence",
        "copying",
        "notice",
        "changelog",
    ];
    let named = |n: &&String| {
        let stem = n.split('.').next().unwrap_or(n).to_ascii_lowercase();
        shown.contains(&stem.as_str())
    };
    let mut out = vec!["cairn.toml".to_string()];
    out.extend(top.iter().filter(named).cloned());
    let code = sources.iter().map(|(path, _)| path);
    out.extend(code.filter(|p| *p != "src/main.crn").cloned());
    out.sort();
    let scripts = (r.m.modules.iter()).filter_map(|(_, s)| match s {
        Source::File(path) => Some(path.trim_start_matches("./").to_string()),
        Source::Npm(_) => None,
    });
    (out, scripts.collect())
}

/// The `package.json` in the archive. The project may have one of its own, for the JavaScript it
/// binds, and that one stays at home. `built`: whether what TypeScript can use is in there.
pub fn package_json(r: &Ready, built: bool) -> String {
    let least = r.m.cairn.clone().unwrap_or_else(|| "0.2".into());
    let mut out: Vec<(&str, Value)> = vec![
        ("name", r.name.as_str().into()),
        ("version", r.version.to_string().as_str().into()),
        (
            "description",
            r.m.description.as_deref().unwrap_or("").into(),
        ),
        ("license", r.m.license.as_deref().unwrap_or("").into()),
        ("keywords", vec![Value::from("cairn")].into()),
    ];
    if let Some(at) = &r.m.repository {
        let url = format!("git+{at}");
        out.push((
            "repository",
            obj([("type", "git".into()), ("url", url.as_str().into())]),
        ));
    }
    out.push((
        "engines",
        obj([("cairn", format!(">={least}").as_str().into())]),
    ));
    out.push(("type", "module".into()));
    let mut exports: Vec<(String, Value)> = Vec::new();
    if built {
        let at = format!("./dist/{}", manifest::file_name(&r.name));
        let types = format!("{at}.d.mts");
        let main = format!("{at}.mjs");
        exports.push((
            ".".into(),
            obj([
                ("types", types.as_str().into()),
                ("default", main.as_str().into()),
            ]),
        ));
    }
    let mut needs: Vec<(String, Value)> = Vec::new();
    for (_, from) in &r.m.modules {
        match from {
            Source::File(path) => exports.push((path.clone(), path.as_str().into())),
            Source::Npm(pin) => needs.push((pin.npm.clone(), pin.version.as_str().into())),
        }
    }
    if !exports.is_empty() {
        out.push(("exports", Value::Obj(exports)));
    }
    if built && !needs.is_empty() {
        out.push(("dependencies", Value::Obj(needs)));
    }
    let out = out.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    pretty(&Value::Obj(out), 0) + "\n"
}

/// JSON as people write it.
fn pretty(v: &Value, depth: usize) -> String {
    let Value::Obj(all) = v else {
        return v.to_json();
    };
    let pad = "  ".repeat(depth + 1);
    let each: Vec<String> = (all.iter())
        .map(|(k, v)| {
            format!(
                "{pad}{}: {}",
                crate::diag::json_str(k),
                pretty(v, depth + 1)
            )
        })
        .collect();
    format!("{{\n{}\n{}}}", each.join(",\n"), "  ".repeat(depth))
}

/// What there is to read before anybody says yes. `packed` is what `registry.mjs` made: the
/// folder's path from the project, its files, and how big their archive is. `left` is which
/// functions JavaScript isn't given, and why.
pub fn packed_as(
    r: &Ready,
    now: &Folder,
    packed: &Value,
    tests: Tests,
    left: &[(String, String)],
) -> String {
    /// How many are named before the rest are counted.
    const NAMED: usize = 5;
    let text = |k: &str| packed.get(k).as_str().unwrap_or("").to_string();
    let files: Vec<&str> = packed
        .get("files")
        .as_array()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let bytes = packed.get("size").as_u32().unwrap_or(0);
    let mut out = String::new();
    out.push_str(&match (tests.passed, tests.not_run) {
        (0, 0) => "  It has no tests, so nothing says that it works.\n".to_string(),
        (n, 0) => format!("  Its tests pass: {n}.\n"),
        (n, m) => format!("  Its tests pass: {n}. {m} didn't run, for want of a grant: `cairn test` says which.\n"),
    });
    if !files
        .iter()
        .any(|f| f.to_ascii_lowercase().starts_with("readme"))
    {
        out.push_str("  It has no README.md, which is what npm shows of it.\n");
    }
    let of_law = ["license", "licence", "copying"];
    if !files
        .iter()
        .any(|f| of_law.iter().any(|w| f.to_ascii_lowercase().starts_with(w)))
    {
        out.push_str("  It has no LICENSE, the file with its licence's text. Most licences want that to come along.\n");
    }
    // It is one file, and what of it is about the package's own programs goes out with the rest.
    let own = tables(&now.manifest);
    let own: Vec<&str> = own.iter().map(String::as_str).collect();
    if !own.is_empty() {
        out.push_str(&format!("  Its cairn.toml goes out whole, with {} in it, which is about programs of yours and does nothing for whoever uses it.\n", listed(&own)));
    }
    let holes = holes(now);
    let holes: Vec<&str> = holes.iter().map(String::as_str).collect();
    if !holes.is_empty() {
        out.push_str(&format!("  It isn't finished: there is a `todo()` in {}, which stops the program of whoever gets there.\n", listed(&holes)));
    }
    for path in packed
        .get("unfollowed")
        .as_array()
        .iter()
        .filter_map(Value::as_str)
    {
        out.push_str(&format!("  `{path}` imports or opens something by a name that it works out while it runs. What that is doesn't come along.\n"));
    }
    if !files.iter().any(|f| f.starts_with("dist/")) {
        out.push_str(&format!(
            "  TypeScript can't use it: nothing that `{}` offers can cross to JavaScript.\n",
            r.name
        ));
    } else {
        let offers = offer(&now.manifest, &now.sources).unwrap_or_default();
        let functions = left.iter().map(|(name, why)| format!("`{name}` ({why})"));
        let constants = offers.constants().map(|c| format!("`{c}` (a constant)"));
        let all: Vec<String> = functions.chain(constants).collect();
        let more = all.len().saturating_sub(NAMED);
        let mut named: Vec<String> = all.into_iter().take(NAMED).collect();
        if more > 0 {
            named.push(format!("{more} more"));
        }
        let named: Vec<&str> = named.iter().map(String::as_str).collect();
        if !named.is_empty() {
            out.push_str(&format!("  TypeScript isn't given {}.\n", listed(&named)));
        }
    }
    out.push_str(&format!(
        "  {} is what others get, {} KB packed:\n",
        text("folder"),
        bytes.div_ceil(1024)
    ));
    for f in files {
        out.push_str(&format!("    {f}\n"));
    }
    out
}

/// The tables of a `cairn.toml` that are about the programs in its folder.
fn tables(manifest: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in manifest.lines().filter_map(|l| l.trim().strip_prefix('[')) {
        let name = line.split([']', '.']).next().unwrap_or("").trim();
        let shown = format!("`[{name}]`");
        let of_it = ["package", "dependencies", "modules"].contains(&name);
        let plain = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric());
        if plain && !of_it && !out.contains(&shown) {
            out.push(shown);
        }
    }
    out
}

/// Where what goes out says `todo()`: each file, and the first line there.
fn holes(now: &Folder) -> Vec<String> {
    let all = now.sources.iter().filter(|(p, _)| p != "src/main.crn");
    let found = all.filter_map(|(path, text)| {
        let (tokens, _) = crate::syntax::lexer::lex(text);
        let at = tokens.windows(2).find(|two| {
            matches!(&two[0].kind, TokenKind::Ident(name) if name == "todo")
                && two[1].kind == TokenKind::Punct(P::LParen)
        })?;
        let before = &text[..at[0].span.start as usize];
        Some(format!("`{path}:{}`", before.matches('\n').count() + 1))
    });
    found.collect()
}

/// What is asked before it goes out, and what is said when it has.
pub fn question(r: &Ready, registry: &str) -> String {
    format!(
        "\n{} {} goes to {registry}, for everybody to read. A version can't be changed once it is out, and after three days it can hardly be taken back.\n",
        r.name, r.version
    )
}

pub fn done(r: &Ready, registry: &str) -> String {
    format!(
        "{0} {1} is on {registry}. `cairn add {0}@{1}` takes it now, and `cairn add {0}` when it is a week old.\n",
        r.name, r.version
    )
}

/// What `cairn test` said.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tests {
    pub passed: u32,
    pub not_run: u32,
}

impl Tests {
    /// From what it writes with `--format json`.
    pub fn of(said: &Value) -> Tests {
        let count = |k: &str| said.get(k).as_u32().unwrap_or(0);
        Tests {
            passed: count("passed"),
            not_run: count("notRun"),
        }
    }
}

/// Whether the tests let it go, or why it can't be published. `said` is what `cairn test`
/// writes with `--format json`, `stderr` what it writes where it can't run any, and `root` the
/// package's folder, as `said` has it.
pub fn tested(all: bool, said: &Value, stderr: &str, root: &str) -> Result<(), String> {
    /// How many are named before the rest are counted.
    const NAMED: usize = 5;
    if all {
        return Ok(());
    }
    let text = |v: &Value, k: &str| v.get(k).as_str().unwrap_or("").to_string();
    let files = said.get("files").as_array();
    // A file that doesn't build holds up everything after it, so it comes alone.
    let broken = files.iter().find(|f| f.get("error").as_str().is_some());
    if let Some(f) = broken {
        return Err(format!(
            "its tests don't build, so it isn't published\n{}",
            text(f, "error").trim_end()
        ));
    }
    let mut failed = Vec::new();
    for f in files {
        let path = text(f, "file");
        let path = path.strip_prefix(root).unwrap_or(&path);
        let path = path.trim_start_matches(['.', '/', '\\']).replace('\\', "/");
        let one = f.get("tests").as_array().iter();
        for t in one.filter(|t| !["passed", "notRun"].contains(&text(t, "status").as_str())) {
            failed.push(format!(
                "\n  - `{}` in {path}: {}",
                text(t, "name"),
                text(t, "message").lines().next().unwrap_or("it failed")
            ));
        }
    }
    let more = failed.len().saturating_sub(NAMED);
    failed.truncate(NAMED);
    if more > 0 {
        failed.push(format!("\n  - and {more} more"));
    }
    let why = match stderr.trim() {
        "" => String::new(),
        why => format!("\n{why}"),
    };
    Err(format!(
        "its tests don't pass, so it isn't published{}\nhelp: `cairn test` shows each{why}",
        failed.concat()
    ))
}

/// What `older` in `registry.mjs` is asked for, and what it gives back.
pub fn to_get(name: &str, one: &Published) -> Value {
    obj([
        ("name", name.into()),
        ("version", one.version.to_string().as_str().into()),
        ("integrity", one.integrity.as_str().into()),
        ("archive", one.archive.as_str().into()),
    ])
}

pub fn folder(got: &Value) -> Folder {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let sources = got.get("sources").as_array().iter();
    Folder {
        manifest: text(got.get("manifest")),
        sources: sources
            .filter_map(|p| match p.as_array() {
                [path, code] => Some((text(path), text(code))),
                _ => None,
            })
            .collect(),
        ..Folder::default()
    }
}

/// What `packed` in `registry.mjs` is asked for. `built` is the module that was built, without
/// what its name ends in.
pub fn to_pack(r: &Ready, top: &[String], now: &Folder, built: Option<&std::path::Path>) -> Value {
    let (files, scripts) = files(r, top, &now.sources);
    let list = |all: Vec<String>| Value::Arr(all.into_iter().map(Value::from).collect());
    let mut dist = Vec::new();
    if let Some(at) = built {
        let name = manifest::file_name(&r.name);
        for end in ["wasm", "mjs", "d.mts"] {
            let from = format!("{}.{end}", at.to_string_lossy());
            dist.push(Value::Arr(vec![
                format!("dist/{name}.{end}").into(),
                from.into(),
            ]));
        }
    }
    let folder = format!(
        "{}-{}",
        r.name.trim_start_matches('@').replace('/', "-"),
        r.version
    );
    obj([
        ("folder", format!(".cairn/publish/{folder}").into()),
        ("files", list(files)),
        ("scripts", list(scripts)),
        ("built", Value::Arr(dist)),
        ("package", package_json(r, built.is_some()).into()),
    ])
}

/// The words for `npm`. It signs in, asks for the code from a phone and signs the release where
/// CI does it: all of that is its own, and Cairn sees none of it.
pub fn npm(
    r: &Ready,
    folder: &str,
    registry: &str,
    out_already: &[Published],
    more: &[String],
) -> Vec<String> {
    let mut out: Vec<String> = vec!["publish".into(), format!("./{folder}")];
    out.extend(["--ignore-scripts", "--access=public"].map(String::from));
    out.push(format!("--registry={registry}"));
    // npm calls what is published the latest, unless it is told another word for it.
    if later(r, out_already).is_some() {
        out.push("--tag=older".into());
    }
    // A scope may have a registry of its own in npm's settings, which would be another than the
    // one this was compared with and asked about.
    if let Some((scope, _)) = r.name.split_once('/') {
        out.push(format!("--{scope}:registry={registry}"));
    }
    out.extend(more.iter().cloned());
    out
}

pub fn refused(registry: &str) -> String {
    format!("npm didn't publish it, and says why above\nhelp: `npm login --registry {registry}` signs in, and `npm whoami --registry {registry}` says who is. An `.npmrc` beside `cairn.toml` is read only if a `package.json` is there too: npm looks in your home folder, and in the nearest folder that has one")
}

pub fn no_npm(why: &str) -> String {
    format!("couldn't start npm, which publishes it: {why}\nhelp: it comes with Node.js (https://nodejs.org)")
}

/// What npm's command is told of the words it was given.
pub fn told(asked: &Asked) -> Value {
    obj([
        ("ok", true.into()),
        ("dry", asked.dry.into()),
        ("yes", asked.yes.into()),
        ("none", NO_PROJECT.into()),
        ("nobody", crate::evals::NOBODY.into()),
        ("nothing", NOTHING.into()),
        ("not", NOT.into()),
    ])
}

/// One step of npm's command, which reads, builds and asks what the native one does and comes
/// back with it: `{"step": "before", "project": {"manifest": ..., "sources": ...}, ...}`.
pub fn step(req: &Value) -> Result<Value, String> {
    let project = req.get("project");
    let text = |v: &Value, k: &str| v.get(k).as_str().unwrap_or("").to_string();
    let now = folder(project);
    let r = ready(&now.manifest, &text(project, "shown"))?;
    let shown = |s: String| Value::from(crate::broken::shown(&s));
    match req.get("step").as_str().unwrap_or("") {
        "ready" => Ok(r.name.as_str().into()),
        "tested" => {
            let all = req.get("passes").as_bool() == Some(true);
            let (stderr, root) = (text(req, "stderr"), text(req, "root"));
            tested(all, req.get("tests"), &stderr, &root).map(|()| Value::Null)
        }
        // Which version to compare this one with.
        "before" => {
            let there = crate::fetching::published(req.get("there"));
            let version = before(&r, &there)?;
            let one = there.iter().find(|p| Some(p.version) == version);
            Ok(one.map_or(Value::Null, |one| to_get(&r.name, one)))
        }
        "compared" => {
            let old = Version::read(&text(req, "version")).map(|v| (v, folder(req.get("older"))));
            let old = old.as_ref().map(|(v, f)| (*v, f));
            let there = crate::fetching::published(req.get("there"));
            Ok(shown(compared(&r, &now, old, &there)?))
        }
        "pack" => {
            let top: Vec<String> = (project.get("top").as_array().iter())
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            let built = req.get("built").as_str().map(std::path::Path::new);
            Ok(to_pack(&r, &top, &now, built))
        }
        // Everything that is left to say, whatever comes of it.
        _ => {
            let registry = text(req, "registry");
            let packed = req.get("packed");
            let tests = Tests::of(req.get("tests"));
            let asked = asked(
                &(req.get("args").as_array().iter())
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect::<Vec<_>>(),
            )?;
            let there = crate::fetching::published(req.get("there"));
            let words = npm(&r, &text(packed, "folder"), &registry, &there, &asked.npm);
            let left = req.get("left").as_array().iter();
            let left: Vec<(String, String)> = left
                .filter_map(|p| match p.as_array() {
                    [name, why] => Some((name.as_str()?.into(), why.as_str()?.into())),
                    _ => None,
                })
                .collect();
            Ok(obj([
                ("packed", shown(packed_as(&r, &now, packed, tests, &left))),
                ("dry", DRY.into()),
                ("question", question(&r, &registry).into()),
                (
                    "npm",
                    Value::Arr(words.into_iter().map(Value::from).collect()),
                ),
                ("done", done(&r, &registry).into()),
                ("refused", shown(refused(&registry))),
                ("noNpm", shown(no_npm("WHY"))),
            ]))
        }
    }
}

pub const DRY: &str = "Nothing was published: `--dry-run`.\n";
pub const NOT: &str = "nothing was published";
pub const NOTHING: &str = "it has no `.crn` files under `src/` but the program's own, `src/main.crn`, which another package sees nothing of";
