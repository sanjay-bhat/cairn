//! `cairn add`, `update`, `remove` and `fetch` (decision 0147): which packages a program gets,
//! in which versions, and what is said of them.
//!
//! Pure, and asked again until it is done: `step` is given what is known so far, and says
//! either what else it needs from npm's registry or what to write. So the native command and
//! npm's reach the same answer, and nothing here can reach a network.

use crate::check::ty::covers;
use crate::json::{obj, Value};
use crate::lock::{self, contents, folder, key, quoted, Lock, Locked, Version};
use crate::manifest::{self, uncommented, Manifest, Source};
use crate::offers;
use crate::packages::{is_package, namespace_of, Dependency, Read, Used};
use crate::syntax::lexer::{StrPart, TokenKind};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    Add,
    Update,
    Remove,
    Fetch,
}

/// How long a version is out before it is taken without being named: of the attacks that the
/// research lists, most were found within it.
pub const WAIT: u32 = 7;

impl Does {
    pub const ALL: [Does; 4] = [Does::Add, Does::Update, Does::Remove, Does::Fetch];

    pub fn name(self) -> &'static str {
        match self {
            Does::Add => "add",
            Does::Update => "update",
            Does::Remove => "remove",
            Does::Fetch => "fetch",
        }
    }

    pub fn usage(self) -> &'static str {
        match self {
            Does::Add => "cairn add <package>[@<version>]... [--allow <capability or JavaScript file>]... [--wait <days>]",
            Does::Update => "cairn update [<package>[@<version>]]... [--allow <capability or JavaScript file>]... [--wait <days>]",
            Does::Remove => "cairn remove <package>...",
            Does::Fetch => "cairn fetch",
        }
    }
}

/// What was asked.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub does: Does,
    pub packages: Vec<(String, Option<Version>)>,
    /// What the package's line is to allow, beside what it does.
    pub uses: Vec<String>,
    pub modules: Vec<String>,
    /// In days.
    pub wait: u32,
}

/// Reads what follows the command. What is wrong with it is told in full.
pub fn asked(does: Does, args: &[String]) -> Result<Asked, String> {
    let wrong = |why: String| Err(format!("error: {why}\nUsage: {}\n", does.usage()));
    let mut asked = Asked {
        does,
        packages: Vec::new(),
        uses: Vec::new(),
        modules: Vec::new(),
        wait: WAIT,
    };
    let takes = matches!(does, Does::Add | Does::Update);
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--allow" if takes => match rest.next() {
                Some(one) if one.starts_with("./") || is_package(one) => {
                    asked.modules.push(one.clone())
                }
                Some(one) => match crate::packages::may_use(one) {
                    Ok(()) => asked.uses.push(one.clone()),
                    Err(why) => return wrong(format!("in `--allow`, {why}")),
                },
                None => return wrong("`--allow` takes a capability, as in `--allow \"Net(api.example.com)\"`, or a JavaScript file of the package's, as in `--allow ./js/shapes.mjs`".into()),
            },
            "--wait" if takes => match rest.next().and_then(|d| d.parse().ok()) {
                Some(days) if days <= 365 => asked.wait = days,
                _ => return wrong("`--wait` takes a number of days, up to 365, like `--wait 7`".into()),
            },
            a if a.starts_with('-') => return wrong(format!("unknown option `{a}`")),
            a if does == Does::Fetch => {
                return wrong(format!("`cairn fetch` gets every package that `cairn.lock` lists, and takes no name: not `{a}`"))
            }
            a => {
                // The `@` of a scope is the first character, and never that of a version.
                let at = a.char_indices().skip(1).find(|(_, c)| *c == '@');
                let (name, version) = match at {
                    Some((i, _)) => (&a[..i], Some(&a[i + 1..])),
                    None => (a, None),
                };
                if !is_package(name) {
                    return wrong(format!("`{name}` isn't a package's name: lower-case letters, digits, `-`, `_` and `.`, maybe after a scope, like `slugs` or `@acme/slugs`"));
                }
                let version = match version {
                    Some(v) if takes => match Version::read(v) {
                        Some(v) => Some(v),
                        None => return wrong(format!("a version is three numbers, as in `{name}@1.2.0`, not `{v}`")),
                    },
                    Some(_) => return wrong(format!("`cairn remove` takes a package's name alone: `{name}`")),
                    None => None,
                };
                if asked.packages.iter().any(|(n, _)| n == name) {
                    return wrong(format!("`{name}` is there twice"));
                }
                asked.packages.push((name.to_string(), version));
            }
        }
    }
    if asked.packages.is_empty() && matches!(does, Does::Add | Does::Remove) {
        return wrong(format!(
            "say which package `cairn {}` is about",
            does.name()
        ));
    }
    if asked.packages.len() != 1 && !(asked.uses.is_empty() && asked.modules.is_empty()) {
        return wrong("`--allow` is about one package: name that one".into());
    }
    Ok(asked)
}

/// A version of a package, as the registry has it.
#[derive(Clone, Debug)]
pub struct Published {
    pub version: Version,
    /// When, in seconds since 1970, by the registry's clock.
    pub at: i64,
    pub integrity: String,
    /// Where its archive is.
    pub archive: String,
    /// The oldest Cairn it works with, if it is a Cairn package: `engines` in its
    /// `package.json` has a `cairn`.
    pub needs: Option<String>,
    pub deprecated: bool,
    /// Who published it, by the registry's word, and whether it has proof of the source it was
    /// built from.
    pub by: Option<String>,
    pub proved: bool,
}

/// A package's folder, as it is on the disk now.
#[derive(Clone, Debug, Default)]
pub struct Folder {
    pub manifest: String,
    /// Every file, with its SHA-256 in hexadecimal.
    pub files: Vec<(String, String)>,
    /// The text of each `.crn` file under its `src`, by its path.
    pub sources: Vec<(String, String)>,
}

/// What is known so far.
#[derive(Default)]
pub struct World {
    /// The program's `cairn.toml`, and how a message shows it.
    pub manifest: String,
    pub shown: String,
    pub lock: Option<String>,
    /// The `cairn.toml` of each package that is a folder, in the same way.
    pub folders: Vec<(String, String)>,
    /// What the registry has of each package that was asked for. An empty list: nothing.
    pub registry: HashMap<String, Vec<Published>>,
    pub packages: HashMap<(String, Version), Folder>,
    /// Those that the registry gave during this command.
    pub got: BTreeSet<(String, Version)>,
    /// Seconds since 1970.
    pub now: i64,
}

/// An archive to get, and what it has to be.
#[derive(Clone, Debug, PartialEq)]
pub struct Get {
    pub name: String,
    pub version: Version,
    pub integrity: String,
    /// Where it is, if the registry was asked. A lock has only its hash.
    pub archive: Option<String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Done {
    /// What to write, where it isn't what is there already.
    pub manifest: Option<String>,
    pub lock: Option<String>,
    /// The folders of the packages the program has now, from its own.
    pub keep: Vec<String>,
    pub said: String,
}

#[derive(Debug, PartialEq)]
pub enum Step {
    /// What the registry has to be asked for, and then `step` again.
    Ask {
        packages: Vec<String>,
        get: Vec<Get>,
    },
    Done(Done),
}

/// A package that something in the program wants, and who.
#[derive(Clone)]
struct Wanted {
    name: String,
    version: Version,
    by: String,
    /// The package that `by` is, where it isn't the program or a folder.
    of: Option<String>,
}

/// The folders of what was got in vain, where a command ends without a change: what the lock
/// has stays, and so does what was there before.
pub fn got_in_vain(w: &World, asked: &[(String, Version)]) -> Vec<String> {
    let lock = w.lock.as_deref().and_then(|l| Lock::read(l).ok());
    let kept = |name: &str, version: Version| {
        let there = lock.as_ref().and_then(|l| l.get(name));
        there.is_some_and(|l| l.version == version)
    };
    let all = asked.iter().filter(|(name, version)| !kept(name, *version));
    all.map(|(name, version)| lock::folder(name, *version))
        .collect()
}

/// What a package's code asks for: each capability with the functions that use it, and its
/// JavaScript.
#[derive(Default)]
pub(crate) struct Asks {
    pub(crate) uses: BTreeMap<String, Vec<String>>,
    pub(crate) modules: Vec<String>,
    /// The models it asks by a name of its own `cairn.toml`, which a program that uses it has to
    /// have too.
    pub(crate) models: Vec<String>,
}

type Chosen = BTreeMap<String, Version>;

/// The next thing to do. An `Err` is what to say where nothing is done: nothing is written.
pub fn step(asked: &Asked, w: &World) -> Result<Step, String> {
    let lock = match &w.lock {
        None => None,
        Some(text) => Some(Lock::read(text).map_err(|why| format!("cairn.lock: {why}"))?),
    };
    // Those that ask for more than they did stay as they are, where nobody named them.
    let mut held: BTreeMap<String, String> = BTreeMap::new();
    loop {
        let plan = Plan {
            asked,
            w,
            lock: lock.as_ref(),
            held: &held,
            need: Need::default(),
            notes: Vec::new(),
        };
        match plan.run()? {
            Ran::Step(step) => return Ok(step),
            // Never one that is held already (`Plan::keep`), so there is an end to it.
            Ran::Hold(name, why) => {
                debug_assert!(!held.contains_key(&name), "{name} is held");
                held.insert(name, why);
            }
        }
    }
}

enum Ran {
    Step(Step),
    Hold(String, String),
}

#[derive(Default)]
struct Need {
    packages: BTreeSet<String>,
    get: Vec<Get>,
}

struct Plan<'a> {
    asked: &'a Asked,
    w: &'a World,
    lock: Option<&'a Lock>,
    held: &'a BTreeMap<String, String>,
    need: Need,
    notes: Vec<String>,
}

impl Plan<'_> {
    fn run(mut self) -> Result<Ran, String> {
        let mut m = manifest::read(&self.w.manifest, &self.w.shown).map_err(String::from)?;
        let mut text = self.w.manifest.clone();
        let does = self.asked.does;
        let before = m.dependencies.clone();
        match does {
            Does::Fetch => return self.fetch(&m).map(Ran::Step),
            Does::Remove => self.remove(&mut m, &mut text)?,
            Does::Add | Does::Update => self.choose(&mut m, &mut text)?,
        }
        if let Some(step) = self.asks() {
            return Ok(Ran::Step(step));
        }
        // Everything that anything asks for, and what each of those asks for in turn.
        let mut wanted = self.roots(&m)?;
        let mut newest = Chosen::new();
        let mut seen = BTreeSet::new();
        let mut i = 0;
        while i < wanted.len() {
            let (name, version) = (wanted[i].name.clone(), wanted[i].version);
            i += 1;
            let most = newest.entry(name.clone()).or_insert(version);
            *most = version.max(*most);
            if seen.insert((name.clone(), version)) {
                wanted.extend(self.wants(&name, version, &wanted[i - 1].by)?);
            }
        }
        if let Some(step) = self.asks() {
            return Ok(Ran::Step(step));
        }
        // The same again with the one version of each that is left: what an older one asked
        // for is nobody's any more.
        let mut chosen = Chosen::new();
        let mut wanted = self.roots(&m)?;
        let mut by: HashMap<String, Wanted> = HashMap::new();
        let mut i = 0;
        while i < wanted.len() {
            let one = wanted[i].clone();
            i += 1;
            let version = newest[&one.name];
            if let Some(other) = by.get(&one.name) {
                if !one.version.fits(other.version) {
                    return Err(format!(
                        "`{}` is wanted twice, in versions that don't go together: {} by {}, and {} by {}. A program has one version of a package.\nhelp: a newer version of one of the two may agree with the other: `cairn update`",
                        one.name, other.version, other.by, one.version, one.by
                    ));
                }
            }
            if chosen.insert(one.name.clone(), version).is_none() {
                wanted.extend(self.wants(&one.name, version, &one.by)?);
                by.insert(one.name.clone(), one);
            } else if by[&one.name].version < one.version {
                // Whoever asks for the latest is why it is that one.
                by.insert(one.name.clone(), one);
            }
        }
        // `newest` may be of another line than what is left asks for.
        for (name, version) in &chosen {
            let one = &by[name];
            if !version.fits(one.version) {
                return Err(format!(
                    "`{name}` is wanted at {} by {}, and at {version} by a version of a package that this program doesn't use: `cairn update` may find ones that go together",
                    one.version, one.by
                ));
            }
        }
        self.old_enough(&chosen, &by)?;
        if let Some(step) = self.asks() {
            return Ok(Ran::Step(step));
        }
        self.finish(&m, &before, text, &chosen, &by)
    }

    fn asks(&mut self) -> Option<Step> {
        let packages: Vec<String> = std::mem::take(&mut self.need.packages)
            .into_iter()
            .collect();
        let get = std::mem::take(&mut self.need.get);
        (!packages.is_empty() || !get.is_empty()).then_some(Step::Ask { packages, get })
    }

    /// What the registry has of `name`, or nothing yet: then it is asked.
    fn published(&mut self, name: &str) -> Result<Option<&[Published]>, String> {
        let w = self.w;
        match w.registry.get(name) {
            None => {
                self.need.packages.insert(name.to_string());
                Ok(None)
            }
            Some(all) if all.is_empty() => Err(format!("npm's registry has no package `{name}`\nhelp: is it spelt as its author spells it? A name that a model made up is often free for anybody to take, so look at who publishes a package before you add it")),
            Some(all) => Ok(Some(all)),
        }
    }

    /// The version of `name` to take where nobody names one: the newest that is old enough,
    /// is a Cairn package and works with this Cairn, and with `like` where that is given.
    fn newest(&mut self, name: &str, like: Option<Version>) -> Result<Option<Version>, String> {
        let (now, wait) = (self.w.now, self.asked.wait);
        let Some(all) = self.published(name)? else {
            return Ok(None);
        };
        if all.iter().all(|p| p.needs.is_none()) {
            return Err(not_cairns(name));
        }
        let mut all: Vec<Published> = all.iter().filter(|p| p.needs.is_some()).cloned().collect();
        all.sort_by_key(|p| std::cmp::Reverse(p.version));
        let mut notes = Vec::new();
        let mut found = None;
        for p in &all {
            let v = p.version;
            if like.is_some_and(|l| v <= l) {
                break;
            }
            if like.is_some_and(|l| !v.fits(l)) {
                notes.push(format!(
                    "{v} is out, published {}, and may ask for changes to your code: `cairn update {name}@{v}`",
                    ago(now, p.at)
                ));
                continue;
            }
            let needs = p.needs.as_deref().unwrap_or("");
            if p.deprecated {
                notes.push(format!("{v} is out, and its author advises against it"));
            } else if !manifest::works_with(needs) {
                notes.push(format!("{v} is out, and needs Cairn {needs}"));
            } else if age(now, p.at) < i64::from(wait) {
                notes.push(format!("{v} is out, published {}, and a new version waits {wait} days, because most that turn out to be poisoned are found by then. To take it now, name it: `cairn {} {name}@{v}`", ago(now, p.at), self.asked.does.name()));
            } else {
                found = Some(v);
                break;
            }
        }
        // One line for each reason is enough, and the newest comes first.
        notes.truncate(3);
        if found.is_none() && like.is_none() {
            return Err(format!(
                "no version of `{name}` can be taken yet:\n  {}",
                notes.join("\n  ")
            ));
        }
        let says = notes.into_iter().map(|n| format!("`{name}` {n}"));
        self.notes.extend(says);
        Ok(found.or(like))
    }

    /// Puts what was asked for into the manifest.
    fn choose(&mut self, m: &mut Manifest, text: &mut String) -> Result<(), String> {
        let adds = self.asked.does == Does::Add;
        let named = !self.asked.packages.is_empty();
        let targets = match named {
            true => self.asked.packages.clone(),
            false => (m.dependencies.iter())
                .filter(|d| d.version.is_some())
                .map(|d| (d.name.clone(), None))
                .collect(),
        };
        if targets.is_empty() {
            return Err(format!(
                "{}: no package here comes from the registry, so there is nothing to update",
                self.w.shown
            ));
        }
        for (name, asked_for) in targets {
            let place = m.dependencies.iter().position(|d| d.name == name);
            let have = place.and_then(|i| m.dependencies[i].version);
            let locked = self.lock.and_then(|l| l.get(&name)).map(|l| l.version);
            if place.is_some() && have.is_none() {
                return Err(format!("{}: `{name}` is a folder here, `{}`: take that line out first if you want the published one", self.w.shown, m.dependencies[place.unwrap_or(0)].path));
            }
            let allows = !self.asked.uses.is_empty() || !self.asked.modules.is_empty();
            if adds && have.is_some() && asked_for.is_none() && !allows {
                return Err(format!("{}: `{name}` is there already, at {}: `cairn update {name}` looks for a newer one", self.w.shown, have.unwrap_or(Version(0, 0, 0))));
            }
            if !adds && have.is_none() && locked.is_none() {
                return Err(format!(
                    "{}: this project has no package `{name}`: `cairn add {name}` adds one",
                    self.w.shown
                ));
            }
            let version = match (self.held.contains_key(&name), asked_for) {
                (true, _) => have.or(locked),
                // One that is there is allowed more, and stays the version it is.
                (_, None) if adds && have.is_some() => have.max(locked),
                (_, Some(v)) => {
                    let Some(all) = self.published(&name)? else {
                        continue;
                    };
                    let Some(p) = all.iter().find(|p| p.version == v) else {
                        let mut has: Vec<Version> = all.iter().map(|p| p.version).collect();
                        has.sort();
                        let last: Vec<String> =
                            has.iter().rev().take(5).map(Version::to_string).collect();
                        return Err(format!(
                            "npm's registry has no `{name}` {v}: the newest it has are {}",
                            last.join(", ")
                        ));
                    };
                    if p.needs.is_none() {
                        return Err(not_cairns(&name));
                    }
                    Some(v)
                }
                (_, None) => self.newest(&name, have.max(locked))?,
            };
            let Some(version) = version else { continue };
            match place {
                Some(i) => {
                    m.dependencies[i].version = Some(version);
                    set_version(text, &name, version);
                }
                None => {
                    m.dependencies.push(Dependency {
                        name: name.clone(),
                        version: Some(version),
                        ..Dependency::default()
                    });
                    insert(
                        text,
                        &format!("{} = {{ version = \"{version}\" }}", key(&name)),
                    );
                }
            }
            let d = m.dependencies.iter_mut().find(|d| d.name == name);
            let Some(d) = d else { continue };
            for (new, old, what) in [
                (&self.asked.uses, &mut d.uses, "uses"),
                (&self.asked.modules, &mut d.modules, "modules"),
            ] {
                let more: Vec<String> = new.iter().filter(|n| !old.contains(n)).cloned().collect();
                if !more.is_empty() {
                    old.extend(more);
                    set_list(text, &name, what, old);
                }
            }
        }
        Ok(())
    }

    fn remove(&mut self, m: &mut Manifest, text: &mut String) -> Result<(), String> {
        for (name, _) in &self.asked.packages {
            let Some(i) = m.dependencies.iter().position(|d| d.name == *name) else {
                let shown = &self.w.shown;
                return Err(match self.lock.and_then(|l| l.get(name)) {
                    Some(_) => format!("{shown}: `{name}` isn't in this file: a package that you use brings it, and it goes when that does"),
                    None => format!("{shown}: this project has no package `{name}`"),
                });
            };
            m.dependencies.remove(i);
            take_out(text, name);
        }
        Ok(())
    }

    /// What the program and its folders ask of the registry.
    fn roots(&self, m: &Manifest) -> Result<Vec<Wanted>, String> {
        let wants = |m: &Manifest, by: &str| -> Vec<Wanted> {
            let all = m.dependencies.iter();
            all.filter_map(|d| {
                Some(Wanted {
                    name: d.name.clone(),
                    version: d.version?,
                    by: format!("`{by}`"),
                    of: None,
                })
            })
            .collect()
        };
        let mut out = wants(m, &self.w.shown);
        for (shown, text) in &self.w.folders {
            let theirs = manifest::read(text, shown).map_err(String::from)?;
            out.extend(wants(&theirs, shown));
        }
        Ok(out)
    }

    /// The folder of `name` at `version`, if it is here and is what it has to be. If not, it
    /// is asked for.
    fn folder_of(&mut self, name: &str, version: Version) -> Result<Option<&Folder>, String> {
        let at = (name.to_string(), version);
        let locked = self
            .lock
            .and_then(|l| l.get(name))
            .filter(|l| l.version == version);
        if let Some(there) = self.w.packages.get(&at) {
            let same = locked.map(|l| l.contents == contents(&there.files));
            if same == Some(true) || (same.is_none() && self.w.got.contains(&at)) {
                return Ok(Some(there));
            }
            if self.w.got.contains(&at) {
                return Err(format!("what the registry has as `{name}` {version} isn't what `cairn.lock` says it is, though its archive has the right hash: the lock was changed by hand. Take the file as your project's history has it"));
            }
        }
        let get = match locked {
            Some(l) => Get {
                name: at.0,
                version,
                integrity: l.integrity.clone(),
                archive: None,
            },
            None => {
                let Some(all) = self.published(name)? else {
                    return Ok(None);
                };
                let Some(p) = all.iter().find(|p| p.version == version) else {
                    return Err(format!("npm's registry has no `{name}` {version}"));
                };
                if p.needs.is_none() {
                    return Err(not_cairns(name));
                }
                if !lock::is_integrity(&p.integrity) {
                    return Err(format!("npm's registry gives no strong hash (sha512) for `{name}` {version}, so there is nothing to hold it to"));
                }
                Get {
                    name: at.0,
                    version,
                    integrity: p.integrity.clone(),
                    archive: Some(p.archive.clone()),
                }
            }
        };
        if !self.need.get.contains(&get) {
            self.need.get.push(get);
        }
        Ok(None)
    }

    /// What the package `name` at `version`, which `by` asked for, asks for itself.
    fn wants(&mut self, name: &str, version: Version, by: &str) -> Result<Vec<Wanted>, String> {
        let Some(there) = self.folder_of(name, version)? else {
            return Ok(Vec::new());
        };
        let shown = format!("{name} {version}");
        let m = read_theirs(there, name, version, by)?;
        let theirs = m.dependencies.into_iter();
        theirs
            .map(|d| match d.version {
                Some(version) => Ok(Wanted {
                    name: d.name,
                    version,
                    by: format!("`{shown}`"),
                    of: Some(name.to_string()),
                }),
                None => Err(format!("`{shown}` names `{}` by a folder, and it came from the registry without one: its author has to publish it again", d.name)),
            })
            .collect()
    }

    /// Refuses a version that is new here and to the world, unless it was named.
    fn old_enough(&mut self, chosen: &Chosen, by: &HashMap<String, Wanted>) -> Result<(), String> {
        let (now, wait) = (self.w.now, self.asked.wait);
        for (name, version) in chosen {
            let locked = self.lock.and_then(|l| l.get(name));
            let named = self
                .asked
                .packages
                .contains(&(name.clone(), Some(*version)));
            if named || locked.is_some_and(|l| l.version == *version) {
                continue;
            }
            let Some(all) = self.published(name)? else {
                continue;
            };
            let at = all.iter().find(|p| p.version == *version).map(|p| p.at);
            let Some(at) = at.filter(|at| age(now, *at) < i64::from(wait)) else {
                continue;
            };
            return Err(format!(
                "`{name}` {version}, which {} asks for, was published {}, and a new version waits {wait} days, because most that turn out to be poisoned are found by then\nhelp: to take it now, say `--wait {}`",
                by[name].by,
                ago(now, at),
                age(now, at)
            ));
        }
        Ok(())
    }

    fn fetch(mut self, m: &Manifest) -> Result<Step, String> {
        let mut any = false;
        for d in &m.dependencies {
            any |= d.version.is_some();
            lock::leads(d, self.lock, &self.w.shown, false).map_err(String::from)?;
        }
        for (shown, text) in &self.w.folders {
            let theirs = manifest::read(text, shown).map_err(String::from)?;
            for d in &theirs.dependencies {
                any |= d.version.is_some();
                lock::leads(d, self.lock, shown, false).map_err(String::from)?;
            }
        }
        let all = self.lock.map_or(Vec::new(), |l| l.packages.clone());
        for l in &all {
            self.folder_of(&l.name, l.version)?;
        }
        if let Some(step) = self.asks() {
            return Ok(step);
        }
        let here = all.iter().filter_map(|l| {
            let there = self.w.packages.get(&(l.name.clone(), l.version))?;
            Some((l.name.clone(), there.clone()))
        });
        if let Some(lock) = self.lock {
            as_its_code_says(lock, &here.collect::<Vec<_>>())?;
        }
        let got = self.w.got.len();
        let said = match (any, got) {
            (false, 0) => {
                "No package here comes from the registry: there is nothing to fetch.\n".to_string()
            }
            (_, 0) => format!(
                "{} here already, and as `cairn.lock` says.\n",
                count(all.len(), "package is", "packages are")
            ),
            _ => format!(
                "Fetched {}, as `cairn.lock` says.\n",
                count(got, "package", "packages")
            ),
        };
        Ok(Step::Done(Done {
            keep: all.iter().map(|l| folder(&l.name, l.version)).collect(),
            said,
            ..Done::default()
        }))
    }

    fn finish(
        mut self,
        m: &Manifest,
        before: &[Dependency],
        text: String,
        chosen: &Chosen,
        by: &HashMap<String, Wanted>,
    ) -> Result<Ran, String> {
        let mut all = Vec::new();
        for (name, version) in chosen {
            let old = self.lock.and_then(|l| l.get(name));
            let integrity = match old.filter(|l| l.version == *version) {
                Some(l) => l.integrity.clone(),
                None => {
                    let all = self.published(name)?.unwrap_or(&[]);
                    let p = all.iter().find(|p| p.version == *version);
                    p.map_or(String::new(), |p| p.integrity.clone())
                }
            };
            if self.folder_of(name, *version)?.is_none() {
                return Err(format!("`{name}` {version} wasn't read"));
            }
            let there = &self.w.packages[&(name.clone(), *version)];
            let theirs = read_theirs(there, name, *version, &by[name].by)?;
            all.push((name, *version, integrity, there, theirs));
        }
        let mut known = Narrower::new();
        for (name, _, _, there, _) in &all {
            known.extend(declares(name, there));
        }
        let mut taken = Vec::new();
        for (name, version, integrity, there, theirs) in all {
            let asks = asks_of(there, &theirs, name, &known);
            let one = Locked {
                name: name.clone(),
                version,
                integrity,
                contents: contents(&there.files),
                uses: asks.uses.keys().cloned().collect(),
                modules: asks.modules.clone(),
            };
            taken.push(Taken {
                one,
                there,
                theirs,
                asks,
            });
        }
        let was = self.lock.map_or(BTreeMap::new(), |l| self.as_they_were(l));
        if let Some(ran) = self.more_than_before(m, &taken, &was, by)? {
            return Ok(ran);
        }
        if self.asked.does != Does::Remove {
            self.goes_together(m, &taken)?;
        }
        // What was changed in the file is what was meant to be.
        let back = manifest::read(&text, &self.w.shown).map(|b| b.dependencies);
        if back.as_ref().ok() != Some(&m.dependencies) {
            return Err(format!(
                "{}: a line of `[dependencies]` is written in a way that this command can't change: change it by hand. Nothing was written",
                self.w.shown
            ));
        }
        let mut new = Lock::default();
        let mut said = String::new();
        let mut others = Vec::new();
        for Taken {
            one,
            there,
            theirs,
            asks,
        } in taken
        {
            let (name, version) = (&one.name.clone(), &one.version.clone());
            let old = was.get(name);
            let line = m.dependencies.iter().find(|d| d.name == *name);
            let line = line.filter(|d| d.version.is_some());
            let changed = old.is_none_or(|l| l.version != *version);
            let when = self.w.registry.get(name).and_then(|all| {
                let p = all.iter().find(|p| p.version == *version)?;
                Some(format!(", published {}", ago(self.w.now, p.at)))
            });
            let when = when.unwrap_or_default();
            let was = before
                .iter()
                .any(|d| d.name == *name && d.version.is_some());
            let more = !self.asked.uses.is_empty() || !self.asked.modules.is_empty();
            let named = self.asked.packages.iter().any(|(n, _)| n == name);
            match (line, old.map(|l| l.version).filter(|_| changed)) {
                (Some(line), then) if changed || !was || (named && more) => {
                    said.push_str(&match then {
                        Some(then) => format!("{name} {then} -> {version}{when}.\n"),
                        None if changed => format!("Added {name} {version}{when}.\n"),
                        None if was => format!("{name} {version} stays. Its line in `cairn.toml` says what you allow it now.\n"),
                        None => format!("{name} {version} was here for another package. Now it has a line of its own in `cairn.toml`.\n"),
                    });
                    let of = self.w.registry.get(name);
                    let of = of.and_then(|all| all.iter().find(|p| p.version == *version));
                    if then.is_none() {
                        said.push_str(&about(&theirs, there, of));
                    } else if let Some(old) = old {
                        said.push_str(&self.changed(old, there));
                    }
                    said.push_str(&describe(line, &asks, m));
                }
                (None, then) if was => {
                    let then = then.map_or(String::new(), |v| format!(" (it was {v})"));
                    let by = &by[name].by;
                    said.push_str(&format!("Took {name} out of `cairn.toml`. It stays, for {by}, at {version}{then}.\n"));
                }
                (None, Some(then)) => others.push(format!(
                    "{name} {then} -> {version}{when}, for {}{}",
                    by[name].by,
                    asks_too(old, &one, &asks, &by[name])
                )),
                (None, None) if changed => others.push(format!(
                    "{name} {version}{when}, for {}{}",
                    by[name].by,
                    asks_too(None, &one, &asks, &by[name])
                )),
                _ => {}
            }
            new.packages.push(one);
        }
        for one in &others {
            said.push_str(&format!("With it: {one}\n"));
        }
        let gone: Vec<&Locked> = self.lock.map_or(Vec::new(), |l| {
            l.packages
                .iter()
                .filter(|p| !chosen.contains_key(&p.name))
                .collect()
        });
        for l in gone {
            said.push_str(&format!("Took out {} {}.\n", l.name, l.version));
        }
        for d in before.iter().filter(|d| d.version.is_none()) {
            if !m.dependencies.iter().any(|now| now.name == d.name) {
                said.push_str(&format!(
                    "Took out {}. Its folder, `{}`, is as it was.\n",
                    d.name, d.path
                ));
            }
        }
        if said.is_empty() && self.held.is_empty() {
            said.push_str("Every package is the newest there is to take.\n");
        }
        for why in self.held.values() {
            said.push_str(&format!("{why}\n"));
        }
        for note in &self.notes {
            said.push_str(&format!("{note}\n"));
        }
        let keep = new
            .packages
            .iter()
            .map(|l| folder(&l.name, l.version))
            .collect();
        // A program with none left has no lock.
        let lock = new.write();
        let lock = match new.packages.is_empty() && self.w.lock.is_none() {
            true => None,
            false => Some(lock).filter(|l| Some(l) != self.w.lock.as_ref()),
        };
        Ok(Ran::Step(Step::Done(Done {
            manifest: (text != self.w.manifest).then_some(text),
            lock,
            keep,
            said,
        })))
    }
}

/// A package at the version that was chosen.
struct Taken<'a> {
    one: Locked,
    there: &'a Folder,
    theirs: Manifest,
    asks: Asks,
}

impl Plan<'_> {
    /// The lock's packages, each with what its own code asks for, where that is still on the
    /// disk: a lock is a file that anybody can write in, and a version that asks for more is
    /// known by what the last one asked for.
    fn as_they_were(&self, lock: &Lock) -> BTreeMap<String, Locked> {
        let here = |l: &Locked| {
            let there = self.w.packages.get(&(l.name.clone(), l.version));
            there.filter(|f| contents(&f.files) == l.contents)
        };
        let mut known = Narrower::new();
        for l in &lock.packages {
            known.extend(here(l).map_or(Narrower::new(), |f| declares(&l.name, f)));
        }
        let mut out = BTreeMap::new();
        for l in &lock.packages {
            let mut one = l.clone();
            let theirs = here(l).and_then(|f| Some((f, manifest::manifest(&f.manifest).ok()?)));
            if let Some((there, m)) = theirs {
                let asks = asks_of(there, &m, &l.name, &known);
                one.uses = asks.uses.keys().cloned().collect();
                one.modules = asks.modules;
            }
            out.insert(l.name.clone(), one);
        }
        out
    }

    /// What to do about a package of the program's that asks for what it didn't: keep the one
    /// that is there, or, where that isn't to be had, say so.
    fn more_than_before(
        &self,
        m: &Manifest,
        taken: &[Taken],
        was: &BTreeMap<String, Locked>,
        by: &HashMap<String, Wanted>,
    ) -> Result<Option<Ran>, String> {
        let more_of = |t: &Taken| {
            let old = was.get(&t.one.name)?;
            let mut lines = m.dependencies.iter();
            let line = lines.find(|d| d.name == t.one.name && d.version.is_some())?;
            let more = grown(old, &t.one, line, &self.asked.uses, &self.asked.modules);
            (!more.is_empty()).then_some((old.version, more))
        };
        let each: Vec<_> = (taken.iter())
            .filter_map(|t| more_of(t).map(|(then, more)| (t, then, more)))
            .collect();
        // One whose own code is as it was asks for more where a package that it uses changed
        // what a permission stands for. That one is kept, if it can be.
        let (same, new): (Vec<_>, Vec<_>) = each
            .into_iter()
            .partition(|(t, then, _)| t.one.version == *then);
        for (t, then, more) in new {
            let (name, version) = (&t.one.name, t.one.version);
            let named = self.asked.packages.contains(&(name.clone(), Some(version)));
            if named {
                continue;
            }
            let why = wants_more(name, then, version, &more, &t.asks);
            if self.asked.packages.iter().any(|(n, _)| n == name) {
                return Err(why);
            }
            let each: Vec<String> = more.iter().map(|m| with_places(m, &t.asks)).collect();
            let each: Vec<&str> = each.iter().map(String::as_str).collect();
            let asks = format!(
                "asks for `{name}` {version}, which asks for what {then} didn't: {}",
                listed(&each)
            );
            return self.keep(m, name, why, &asks, by).map(Some);
        }
        if let Some((t, _, more)) = same.into_iter().next() {
            let one = more[0].split(": ").next().unwrap_or("").to_string();
            let whose = |t: &&Taken| covers(&namespace_of(&t.one.name), &one);
            let Some(of) = taken.iter().find(whose) else {
                return Ok(None);
            };
            let why = format!(
                "`{}` {} says that {}, and `{}` uses it: its line in `cairn.toml` allowed that before it stood for this",
                of.one.name,
                of.one.version,
                with_places(&more[0], &t.asks),
                t.one.name
            );
            let named =
                (self.asked.packages).contains(&(of.one.name.clone(), Some(of.one.version)));
            if named {
                return Ok(None);
            }
            let asks = format!("asks for `{}` {}, and {why}", of.one.name, of.one.version);
            return self.keep(m, &of.one.name, why.clone(), &asks, by).map(Some);
        }
        Ok(None)
    }

    /// Keeps `name` as it is, or whoever asks for the new one where that is kept already: a
    /// program has one version of a package. `asks` is what is said of whoever does.
    fn keep(
        &self,
        m: &Manifest,
        name: &str,
        why: String,
        asks: &str,
        by: &HashMap<String, Wanted>,
    ) -> Result<Ran, String> {
        let can_stay = |name: &str| {
            let mut lines = m.dependencies.iter();
            lines.any(|d| d.name == name && d.version.is_some())
                && self.lock.is_some_and(|l| l.get(name).is_some())
                && !self.asked.packages.iter().any(|(n, _)| n == name)
                && !self.held.contains_key(name)
        };
        if can_stay(name) {
            return Ok(Ran::Hold(name.to_string(), why));
        }
        // Up from one to whoever asks for it. Each is looked at once: they can go in a circle.
        let mut seen = vec![name];
        let mut at = &by[name];
        while let Some(of) = at.of.as_deref().filter(|of| !seen.contains(of)) {
            if can_stay(of) {
                let then = (self.lock.and_then(|l| l.get(of))).map(|l| l.version);
                let then = then.map_or(String::new(), |v| format!(" {v}"));
                return Ok(Ran::Hold(
                    of.to_string(),
                    format!("`{of}` stays at{then}: the next one {asks}.\nhelp: to take both, and leave that part unusable until a line allows it: `cairn update {of} {name}@{}`", by[name].version),
                ));
            }
            seen.push(of);
            at = &by[of];
        }
        Err(format!(
            "{} {asks}\nhelp: to take it, and leave that part unusable until a line allows it, name it too: `{name}@{}`",
            by[name].by, by[name].version
        ))
    }

    /// Refuses packages that a program can't have together, before anything is written: two of
    /// one namespace, one with the program's own, or some that use each other in a circle.
    fn goes_together(&self, m: &Manifest, taken: &[Taken]) -> Result<(), String> {
        let at = |name: &str| {
            let t = taken.iter().find(|t| t.one.name == name)?;
            Some(folder(name, t.one.version))
        };
        let used = |m: &Manifest| -> Vec<Used> {
            let all = m.dependencies.iter().filter(|d| d.version.is_some());
            let all = all.filter_map(|d| {
                Some(Used {
                    line: d.clone(),
                    folder: at(&d.name)?,
                })
            });
            all.collect()
        };
        let found = |path: &str| {
            let (folder, _) = path.rsplit_once('/').unwrap_or(("", path));
            let folders = folder.split('/').skip(1);
            manifest::Found {
                folders: folders.map(str::to_string).collect(),
                path: path.to_string(),
                folder: folder.to_string(),
                test: false,
            }
        };
        let mut packages = Vec::new();
        for t in taken {
            let own = folder(&t.one.name, t.one.version);
            let shown = format!("{own}/cairn.toml");
            packages.push(Read {
                manifest: manifest::manifest(&t.there.manifest)?,
                files: (t.there.sources.iter())
                    .map(|(path, _)| {
                        let mut f = found(path);
                        f.path = format!("{own}/{path}");
                        f.folder = format!("{own}/{}", f.folder);
                        f
                    })
                    .collect(),
                uses: used(&t.theirs),
                folder: own,
                shown,
            });
        }
        // Of the program, what is known without its files: its own namespace.
        let own = manifest::layout(m, vec![found("src/main.crn")], &self.w.shown);
        let own = own.map_err(String::from)?;
        let all = crate::packages::join(own, &used(m), &self.w.shown, packages);
        all.map_err(|why| {
            format!(
                "{}\nNothing was written: a program can't have these packages together",
                String::from(why)
            )
        })?;
        Ok(())
    }
}

/// What a package asks for that came for another's sake: `old` is the one before it.
fn asks_too(old: Option<&Locked>, one: &Locked, asks: &Asks, by: &Wanted) -> String {
    let new = |all: &dyn Fn(&Locked) -> &Vec<String>| -> Vec<String> {
        let had = old.map(all);
        let more = all(one).iter();
        more.filter(|u| !had.is_some_and(|h| h.contains(u)))
            .cloned()
            .collect()
    };
    let mut out = String::new();
    let uses: Vec<String> = new(&|l| &l.uses)
        .iter()
        .map(|u| with_places(u, asks))
        .collect();
    let uses: Vec<&str> = uses.iter().map(String::as_str).collect();
    if !uses.is_empty() {
        out.push_str(&format!(
            "\n  It asks for {}, and has that as far as {} lets it have it, and your own line for that one",
            listed(&uses),
            by.by
        ));
    }
    let modules = new(&|l| &l.modules);
    if !modules.is_empty() {
        out.push_str(&format!(
            "\n  It brings JavaScript, {}, which runs only where a line of your own for it allows that",
            quoted(&modules)
        ));
    }
    out
}

impl Plan<'_> {
    /// What is new to who uses `old`, if that is still on the disk. What isn't is not worth
    /// fetching for this.
    fn changed(&self, old: &Locked, there: &Folder) -> String {
        /// How many of each are named before the rest are counted.
        const NAMED: usize = 8;
        let was = self.w.packages.get(&(old.name.clone(), old.version));
        let was = was.filter(|f| contents(&f.files) == old.contents);
        let was = was.and_then(|f| offers::offer(&f.manifest, &f.sources).ok());
        let is = offers::offer(&there.manifest, &there.sources).ok();
        let (Some(was), Some(is)) = (was, is) else {
            return String::new();
        };
        let d = offers::difference(&was, &is);
        let mut out = String::new();
        for (word, all) in [
            ("Changed", &d.breaks),
            ("New", &d.adds),
            ("To know", &d.notes),
        ] {
            for line in all.iter().take(NAMED) {
                out.push_str(&format!("  {word}: {line}\n"));
            }
            if all.len() > NAMED {
                out.push_str(&format!("  {word}: {} more\n", all.len() - NAMED));
            }
        }
        if out.is_empty() {
            out.push_str("  What it offers is as it was.\n");
        }
        out
    }
}

/// Who a package is from and what it says it is, for somebody who has to decide about it.
fn about(m: &Manifest, there: &Folder, of: Option<&Published>) -> String {
    let mut out = String::new();
    if let Some(what) = &m.description {
        out.push_str(&format!("  It says of itself: \"{what}\"\n"));
    }
    if let Some(p) = of {
        let by =
            p.by.as_deref()
                .unwrap_or("somebody the registry doesn't name");
        out.push_str(&match p.proved {
            true => format!(
                "  Published by {by}. The registry has proof of the source it was built from.\n"
            ),
            false => {
                format!("  Published by {by}, with no proof of the source it was built from.\n")
            }
        });
    }
    let readme = there.files.iter().map(|(path, _)| path);
    let readme = readme.filter(|p| !p.contains('/'));
    let readme = readme.filter(|p| p.to_ascii_lowercase().starts_with("readme"));
    let version = m.version.as_deref().and_then(Version::read);
    if let Some(version) = version {
        let at = folder(&m.name, version);
        out.push_str(&match readme.min() {
            Some(readme) => {
                format!("  To read before you trust it: {at}/{readme}, and its code beside that.\n")
            }
            None => {
                format!("  To read before you trust it: its code, in {at}. It has no README.\n")
            }
        });
    }
    out
}

fn not_cairns(name: &str) -> String {
    format!("`{name}` on npm isn't a Cairn package. If it is JavaScript that you want to call, it goes under `[modules]` in `cairn.toml`, with its version and its hash: spec chapter 7, \"JavaScript interop\"")
}

/// The manifest of a package that was fetched, held to be the one that was asked for.
fn read_theirs(there: &Folder, name: &str, version: Version, by: &str) -> Result<Manifest, String> {
    let shown = format!("{name} {version}, cairn.toml");
    let m = manifest::read(&there.manifest, &shown)
        .map_err(|b| format!("{}\n{by} asks for it", String::from(b)))?;
    if m.name != name || m.version.as_deref() != Some(&version.to_string()) {
        return Err(format!(
            "what the registry has as `{name}` {version} calls itself `{}` {} in its own `cairn.toml`, so it isn't taken",
            m.name,
            m.version.as_deref().unwrap_or("without a version")
        ));
    }
    Ok(m)
}

/// What each permission that some packages declare is a narrower one of (`Stripe.Read`: `Net`).
pub(crate) type Narrower = BTreeMap<String, String>;

/// Those that the package `name` declares, which are under its own name.
pub(crate) fn declares(name: &str, there: &Folder) -> Narrower {
    let root = namespace_of(name);
    let mut own = Narrower::new();
    for (_, text) in code_of(there) {
        let all = crate::reach::declared_in(&crate::syntax::parse_file(text).0);
        own.extend(all.into_iter().filter(|(c, _)| covers(&root, c)));
    }
    own
}

/// A package's files but its own program, if it has one, which is nobody's but its own.
fn code_of(there: &Folder) -> impl Iterator<Item = &(String, String)> {
    let all = there.sources.iter();
    all.filter(|(path, _)| path != "src/main.crn")
}

/// What a package's files say they use, whether or not anybody allows it. Read from each
/// `uses`, so nothing has to be compiled, and nothing in a package can hide one: a function
/// that uses more than it says doesn't compile. `known` has what the packages declare that are
/// used together, since one may use what another declares.
pub(crate) fn asks_of(there: &Folder, m: &Manifest, name: &str, known: &Narrower) -> Asks {
    let mut asks = Asks::default();
    let mut found: Vec<(String, String)> = Vec::new();
    for (_, text) in code_of(there) {
        found.extend(crate::reach::uses_in(&crate::syntax::parse_file(text).0));
    }
    let first = |c: &str| c.split('.').next().unwrap_or("").to_string();
    let own = first(&namespace_of(name));
    for (capability, by) in found {
        let theirs = known.keys().any(|c| first(c) == first(&capability));
        let shown = match known.get(&capability) {
            Some(parent) => format!("{capability}: {parent}"),
            // A group: `Stripe` for `Stripe.Read` and `Stripe.Refund`.
            None if theirs || first(&capability) == own => {
                let parent = known.iter().find(|(c, _)| covers(&capability, c));
                match parent {
                    Some((_, p)) => format!("{capability}: {p}"),
                    None => capability.clone(),
                }
            }
            None => capability.clone(),
        };
        let all = asks.uses.entry(shown).or_default();
        if !all.contains(&by) {
            all.push(by);
        }
    }
    for (_, from) in &m.modules {
        asks.modules.push(match from {
            Source::File(path) => path.clone(),
            Source::Npm(pin) => pin.npm.clone(),
        });
    }
    asks.modules.sort();
    asks.modules.dedup();
    let names = m.models.iter().map(|one| one.name.clone());
    asks.models = names.filter(|n| names_the_model(there, n)).collect();
    asks
}

/// Whether the code says the name of the model `name`, or asks the one that is asked where none
/// is named.
fn names_the_model(there: &Folder, name: &str) -> bool {
    code_of(there).any(|(_, text)| {
        let (tokens, _) = crate::syntax::lexer::lex(text);
        tokens.iter().any(|t| match &t.kind {
            TokenKind::Str { parts, .. } => {
                matches!(parts.as_slice(), [StrPart::Text(said)] if said == name)
            }
            TokenKind::Ident(word) => name == "default" && word == "Llm",
            _ => false,
        })
    })
}

/// Holds what a lock says that its packages ask for to their code. It is what a change of the
/// lock is read by, in a pull request and by `cairn update`, and a file that anybody can write
/// in. `all` has the folder of each that is in use.
pub fn as_its_code_says(lock: &Lock, all: &[(String, Folder)]) -> Result<(), String> {
    let mut known = Narrower::new();
    for (name, there) in all {
        known.extend(declares(name, there));
    }
    for (name, there) in all {
        let Some(l) = lock.get(name) else { continue };
        let m = manifest::manifest(&there.manifest)?;
        let asks = asks_of(there, &m, name, &known);
        let uses: Vec<String> = asks.uses.keys().cloned().collect();
        if uses != l.uses || asks.modules != l.modules {
            let of = |uses: &[String], modules: &[String]| match [uses, modules].concat() {
                all if all.is_empty() => "nothing".to_string(),
                all => quoted(&all),
            };
            return Err(format!(
                "cairn.lock says that `{name}` {} asks for {}, and its code asks for {}: the lock was changed by hand\nhelp: take the file as your project's history has it, or have `cairn update` write it again",
                l.version,
                of(&l.uses, &l.modules),
                of(&uses, &asks.modules)
            ));
        }
    }
    Ok(())
}

/// `Net` of `Net(api.example.com)`, and of `Stripe.Read: Net` its own name.
fn family(one: &str) -> &str {
    one.split(['(', ':']).next().unwrap_or(one)
}

/// What `new` asks for that `old` didn't, and that nobody said yes to since. A permission of
/// the package's own is only as good as what it stands for, so one that stands for something
/// else now is a new one, unless the line allows what it stands for: its name alone is no yes
/// to that.
fn grown(
    old: &Locked,
    new: &Locked,
    line: &Dependency,
    uses: &[String],
    modules: &[String],
) -> Vec<String> {
    let mut out = Vec::new();
    for one in new.uses.iter().filter(|u| !old.uses.contains(u)) {
        let yes = match one.split_once(": ") {
            Some((_, parent)) => {
                uses.iter().any(|u| family(u) == family(one))
                    || line.uses.iter().any(|u| covers(family(u), parent))
            }
            None => {
                let before = old.uses.iter().filter(|o| !o.contains(": "));
                (before.chain(&line.uses).chain(uses)).any(|u| covers(family(u), one))
            }
        };
        if !yes {
            out.push(one.clone());
        }
    }
    for one in new.modules.iter().filter(|m| !old.modules.contains(m)) {
        if !line.modules.contains(one) && !modules.contains(one) {
            out.push(one.clone());
        }
    }
    out
}

/// A capability as a line can allow it, with something to fill in where it names something.
fn as_line(one: &str) -> String {
    match family(one) {
        "Net" => "Net(api.example.com)".into(),
        "Env" => "Env(NAME)".into(),
        "Fs.Read" => "Fs.Read(./data)".into(),
        "Fs" | "Fs.Write" => "Fs(./data)".into(),
        "Llm" => "Llm(fast)".into(),
        // One of its own that stands for the network can be held to a host too.
        own if one.ends_with(": Net") => format!("{own}(api.example.com)"),
        other => other.into(),
    }
}

/// `Net (in Charge, Refund and 3 more)`
pub(crate) fn with_places(one: &str, asks: &Asks) -> String {
    let Some(by) = asks.uses.get(one) else {
        return format!("the JavaScript `{one}`");
    };
    let said = match one.split_once(": ") {
        Some((own, parent)) => format!("{own}, a narrower {parent}"),
        None => one.to_string(),
    };
    let first: Vec<&str> = by.iter().take(3).map(String::as_str).collect();
    match by.len().checked_sub(first.len()) {
        Some(0) | None => format!("{said} (in {})", listed(&first)),
        Some(more) => format!("{said} (in {} and {more} more)", first.join(", ")),
    }
}

pub(crate) fn listed(all: &[&str]) -> String {
    match all {
        [] => String::new(),
        [one] => one.to_string(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

fn wants_more(name: &str, old: Version, new: Version, more: &[String], asks: &Asks) -> String {
    let each: Vec<String> = more.iter().map(|m| with_places(m, asks)).collect();
    let each: Vec<&str> = each.iter().map(String::as_str).collect();
    let allow: Vec<String> = (more.iter())
        .map(|m| match asks.uses.contains_key(m) {
            true => format!("--allow \"{}\"", as_line(m)),
            false => format!("--allow {m}"),
        })
        .collect();
    format!(
        "`{name}` {new} asks for what {old} didn't: {}. It stays at {old}.\nhelp: if you trust it with that: `cairn update {name} {}`\nhelp: to take it and leave that part of it unusable: `cairn update {name}@{new}`",
        listed(&each),
        allow.join(" ")
    )
}

/// What a package asks for, and what its line lets it do.
fn describe(line: &Dependency, asks: &Asks, program: &Manifest) -> String {
    let mut out = String::new();
    let allowed = |one: &str| {
        let own = family(one);
        let parent = one.split_once(": ").map_or(own, |(_, parent)| parent);
        let mut line = line.uses.iter().map(|u| family(u));
        line.any(|u| covers(u, own) || covers(u, parent))
    };
    let (yes, no): (Vec<&String>, Vec<&String>) = asks.uses.keys().partition(|u| allowed(u));
    if asks.uses.is_empty() && asks.modules.is_empty() {
        out.push_str("  It asks for nothing: no network, no files, no settings, no JavaScript.\n");
    }
    if !yes.is_empty() {
        let each: Vec<String> = yes.iter().map(|u| with_places(u, asks)).collect();
        let each: Vec<&str> = each.iter().map(String::as_str).collect();
        out.push_str(&format!(
            "  It uses {}, as far as its line allows: {}.\n",
            listed(&each),
            quoted(&line.uses)
        ));
    }
    // One with no name in it lets everything through that it is about.
    if line.uses.iter().any(|u| u == "Net") {
        out.push_str("  Its line says `Net` and no address, so it may reach every server on the internet that this program may: `Net(api.example.com)` would be one.\n");
    }
    if !no.is_empty() {
        let each: Vec<String> = no.iter().map(|u| with_places(u, asks)).collect();
        let each: Vec<&str> = each.iter().map(String::as_str).collect();
        let allow: Vec<String> = no.iter().map(|u| as_line(u)).collect();
        out.push_str(&format!(
            "  It asks for {}, and its line in cairn.toml doesn't allow that. You can use the rest of it.\n  If you trust it with that, its line can say so: uses = {}\n",
            listed(&each),
            quoted(&line.uses.iter().cloned().chain(allow).collect::<Vec<_>>())
        ));
    }
    let (ours, theirs): (Vec<&String>, Vec<&String>) =
        (asks.modules.iter()).partition(|m| line.modules.contains(m));
    if !theirs.is_empty() {
        let all: Vec<String> = line
            .modules
            .iter()
            .cloned()
            .chain(theirs.iter().map(|m| (*m).clone()))
            .collect();
        out.push_str(&format!("  It brings JavaScript, which Cairn can't hold to anything. If you trust that: modules = {}\n", quoted(&all)));
    }
    if !ours.is_empty() {
        out.push_str("  Its line allows its JavaScript, which Cairn can't hold to anything. Read what changed in it.\n");
    }
    let there = |name: &str| program.models.iter().any(|one| one.name == name);
    for name in asks.models.iter().filter(|name| !there(name)) {
        out.push_str(&format!("  It asks the model `{name}`, which your cairn.toml doesn't name yet: `[llm.{name}]`, with a model and a key of yours.\n"));
    }
    out
}

/// Whole days between two times.
fn days(now: i64, at: i64) -> i64 {
    (now - at).div_euclid(86_400)
}

/// How many days a version has been out. This machine's clock may be behind the registry's, and
/// a version is never younger than one of today.
fn age(now: i64, at: i64) -> i64 {
    days(now, at).max(0)
}

fn ago(now: i64, at: i64) -> String {
    match days(now, at) {
        d if d < 0 => "at a time that hasn't come yet".into(),
        0 => "today".into(),
        1 => "yesterday".into(),
        n => format!("{n} days ago"),
    }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The lines of `text` with their line breaks, and whether each is in `[dependencies]`.
fn lines(text: &str) -> Vec<(bool, String)> {
    let mut inside = false;
    text.split_inclusive('\n')
        .map(|raw| {
            let line = uncommented(raw).trim();
            if let Some(rest) = line.strip_prefix('[') {
                inside = rest.trim_end_matches(']').trim() == "dependencies";
                return (false, raw.to_string());
            }
            (inside, raw.to_string())
        })
        .collect()
}

fn joined(all: Vec<(bool, String)>) -> String {
    all.into_iter().map(|(_, l)| l).collect()
}

/// Whether a line of `[dependencies]` is `name`'s.
fn is_of(line: &str, name: &str) -> bool {
    let key = uncommented(line).split('=').next();
    key.is_some_and(|k| k.trim().trim_matches('"') == name)
}

/// Changes one line of the file and no other character of it.
fn change(text: &mut String, name: &str, with: impl Fn(&str) -> Option<String>) {
    let mut all = lines(text);
    if let Some((_, line)) = all.iter_mut().find(|(inside, l)| *inside && is_of(l, name)) {
        if let Some(new) = with(line) {
            *line = new;
        }
    }
    *text = joined(all);
}

/// The place of what follows `key =` in an inline table.
fn after(line: &str, key: &str) -> Option<usize> {
    let mut from = line.find('{')? + 1;
    while let Some(i) = line[from..].find(key) {
        let at = from + i;
        let clear = line[..at].trim_end().ends_with(['{', ',']);
        let rest = line[at + key.len()..].trim_start();
        if clear && rest.starts_with('=') {
            let value = rest[1..].trim_start();
            return Some(line.len() - value.len());
        }
        from = at + key.len();
    }
    None
}

fn set_version(text: &mut String, name: &str, version: Version) {
    change(text, name, |line| {
        let at = after(line, "version")? + 1;
        let end = at + line[at..].find('"')?;
        Some(format!("{}{version}{}", &line[..at], &line[end..]))
    });
}

fn set_list(text: &mut String, name: &str, key: &str, all: &[String]) {
    change(text, name, |line| {
        if let Some(at) = after(line, key) {
            // A host may have brackets of its own (`Net([::1]:8080)`), in the quotes.
            let mut in_quotes = false;
            let end = line[at..].char_indices().find(|&(_, c)| {
                in_quotes ^= c == '"';
                c == ']' && !in_quotes
            })?;
            let end = at + end.0 + 1;
            return Some(format!("{}{}{}", &line[..at], quoted(all), &line[end..]));
        }
        let end = uncommented(line).rfind('}')?;
        let before = line[..end].trim_end().trim_end_matches(',');
        Some(format!(
            "{before}, {key} = {} {}",
            quoted(all),
            &line[end..]
        ))
    });
}

/// Puts a line at the end of `[dependencies]`, which is made where there is none.
fn insert(text: &mut String, line: &str) {
    let mut all = lines(text);
    let end = match text.contains("\r\n") {
        true => "\r\n",
        false => "\n",
    };
    let head = |l: &str| {
        let l = uncommented(l).trim();
        l.strip_prefix('[')
            .is_some_and(|r| r.trim_end_matches(']').trim() == "dependencies")
    };
    let last = (0..all.len()).rev().find(|&i| {
        let said = uncommented(&all[i].1).trim();
        head(&all[i].1) || (all[i].0 && !said.is_empty())
    });
    let ends = |l: &mut String| {
        if !l.ends_with('\n') {
            l.push_str(end);
        }
    };
    match last {
        Some(i) => {
            ends(&mut all[i].1);
            all.insert(i + 1, (true, format!("{line}{end}")));
        }
        None => {
            if let Some((_, l)) = all.last_mut() {
                ends(l);
            }
            all.push((false, format!("{end}[dependencies]{end}{line}{end}")));
        }
    }
    *text = joined(all);
}

fn take_out(text: &mut String, name: &str) {
    let mut all = lines(text);
    all.retain(|(inside, l)| !(*inside && is_of(l, name)));
    *text = joined(all);
}

/// What the registry says, as `registry.mjs` has it: `{"slugs": [{"version": "1.0.0", ...}]}`.
pub fn told(w: &mut World, versions: &Value) {
    for (name, all) in versions.as_obj().unwrap_or(&[]) {
        w.registry.insert(name.clone(), published(all));
    }
}

/// The versions of one package.
pub fn published(all: &Value) -> Vec<Published> {
    let each = all.as_array().iter().filter_map(|p| {
        let text = |k: &str| p.get(k).as_str().map(str::to_string);
        Some(Published {
            version: Version::read(p.get("version").as_str()?)?,
            at: i64::from(p.get("at").as_u32()?),
            integrity: text("integrity").unwrap_or_default(),
            archive: text("archive").unwrap_or_default(),
            needs: text("needs"),
            deprecated: p.get("deprecated").as_bool() == Some(true),
            by: text("by").filter(|by| !by.is_empty()),
            proved: p.get("proved").as_bool() == Some(true),
        })
    });
    each.collect()
}

/// What npm's command knows so far, which it sends whole with every request.
pub fn world(p: &Value) -> World {
    let text = |v: &Value, k: &str| v.get(k).as_str().unwrap_or("").to_string();
    let pairs = |v: &Value| -> Vec<(String, String)> {
        let each = v.as_array().iter();
        each.filter_map(|p| match p.as_array() {
            [a, b] => Some((a.as_str()?.to_string(), b.as_str()?.to_string())),
            _ => None,
        })
        .collect()
    };
    let mut w = World {
        manifest: text(p, "manifest"),
        shown: text(p, "shown"),
        lock: p.get("lock").as_str().map(str::to_string),
        folders: pairs(p.get("folders")),
        now: i64::from(p.get("now").as_u32().unwrap_or(0)),
        ..World::default()
    };
    told(&mut w, p.get("registry"));
    for one in p.get("packages").as_array() {
        let Some(version) = Version::read(&text(one, "version")) else {
            continue;
        };
        let at = (text(one, "name"), version);
        if one.get("got").as_bool() == Some(true) {
            w.got.insert(at.clone());
        }
        // One that isn't there has no files.
        if one.has("files") {
            let folder = Folder {
                manifest: text(one, "manifest"),
                files: pairs(one.get("files")),
                sources: pairs(one.get("sources")),
            };
            w.packages.insert(at, folder);
        }
    }
    w
}

impl Step {
    /// The same for npm's command: `{"ask": ...}` as `to_ask` has it, or `{"done": ...}`.
    pub fn reply(&self) -> Value {
        match self {
            Step::Ask { packages, get } => obj([("ask", to_ask(packages, get))]),
            Step::Done(done) => {
                let or_null = |t: &Option<String>| t.as_deref().map_or(Value::Null, Value::from);
                let keep: Vec<Value> = done.keep.iter().map(|k| k.as_str().into()).collect();
                let said = crate::broken::shown(&done.said);
                let done = obj([
                    ("manifest", or_null(&done.manifest)),
                    ("lock", or_null(&done.lock)),
                    ("keep", keep.into()),
                    ("said", said.into()),
                ]);
                obj([("done", done)])
            }
        }
    }
}

/// What `registry.mjs` is asked for: `{"packages": ["slugs"], "get": [{"name": ...}]}`.
pub fn to_ask(packages: &[String], get: &[Get]) -> Value {
    let get: Vec<Value> = (get.iter())
        .map(|g| {
            obj([
                ("name", g.name.as_str().into()),
                ("version", g.version.to_string().into()),
                ("integrity", g.integrity.as_str().into()),
                (
                    "archive",
                    g.archive.as_deref().map_or(Value::Null, Value::from),
                ),
            ])
        })
        .collect();
    let packages: Vec<Value> = packages.iter().map(|p| p.as_str().into()).collect();
    obj([("packages", packages.into()), ("get", get.into())])
}

/// What is said where no project is.
pub fn no_project(does: Does) -> String {
    format!(
        "error: there is no `cairn.toml` in or above this folder, and packages are a project's\nhelp: run `cairn {}` in the project's folder. `cairn new` makes a project\n",
        does.name()
    )
}

/// Every place that a file of a program can lead to, for a package that names one by a folder.
pub fn folders_in(m: &Manifest) -> impl Iterator<Item = &str> {
    let all = m.dependencies.iter();
    all.filter(|d| d.version.is_none()).map(|d| d.path.as_str())
}

/// Where each package of the lock is, for whoever reads them before the first step.
pub fn here(lock: &Lock) -> Vec<(String, Version, String)> {
    let all = lock.packages.iter();
    all.map(|l| (l.name.clone(), l.version, folder(&l.name, l.version)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;
    const OLD: i64 = 30;

    /// A registry of the test's own: each package's versions, how many days ago each was
    /// published, what its manifest has after its version, and its code.
    #[derive(Default)]
    struct Registry(Vec<(&'static str, &'static str, i64, &'static str, &'static str)>);

    fn v(text: &str) -> Version {
        Version::read(text).unwrap()
    }

    fn hash(name: &str, version: Version) -> String {
        let hex = lock::hex(&crate::tools::sha256(format!("{name}{version}").as_bytes()));
        format!("sha512-{}==", format!("{hex}{hex}").split_at(86).0)
    }

    impl Registry {
        fn published(&self, name: &str) -> Vec<Published> {
            let all = self.0.iter().filter(|p| p.0 == name);
            all.map(|p| Published {
                version: v(p.1),
                at: NOW - p.2 * 86_400,
                integrity: hash(name, v(p.1)),
                archive: "https://registry.test/a.tgz".into(),
                needs: (!p.3.contains("# not cairn")).then(|| match p.3.split_once("needs ") {
                    Some((_, n)) => n.split(' ').next().unwrap_or("").to_string(),
                    None => "0.2".into(),
                }),
                deprecated: p.3.contains("# deprecated"),
                by: Some("ana".into()),
                proved: false,
            })
            .collect()
        }

        fn folder(&self, name: &str, version: Version) -> Folder {
            let p = self
                .0
                .iter()
                .find(|p| p.0 == name && v(p.1) == version)
                .unwrap();
            let manifest = format!(
                "[package]\nname = \"{name}\"\nversion = \"{version}\"\n{}",
                p.3
            );
            let sha = |t: &str| lock::hex(&crate::tools::sha256(t.as_bytes()));
            Folder {
                files: vec![
                    ("cairn.toml".into(), sha(&manifest)),
                    ("src/a.crn".into(), sha(p.4)),
                ],
                manifest,
                sources: vec![("src/a.crn".into(), p.4.into())],
            }
        }
    }

    /// A project, and the command run in it.
    struct Shop {
        registry: Registry,
        manifest: String,
        lock: Option<String>,
        folders: Vec<(String, String)>,
        /// What the last command got.
        got: Vec<String>,
        /// Whether the folders of what the lock has are there already.
        here: bool,
    }

    fn shop(registry: Registry) -> Shop {
        Shop {
            registry,
            manifest: "[package]\nname = \"shop\"\n".into(),
            lock: None,
            folders: Vec::new(),
            got: Vec::new(),
            here: false,
        }
    }

    impl Shop {
        fn run(&mut self, does: Does, args: &str) -> Result<String, String> {
            let args: Vec<String> = args.split_whitespace().map(str::to_string).collect();
            let asked = asked(does, &args)?;
            let mut w = World {
                manifest: self.manifest.clone(),
                shown: "cairn.toml".into(),
                lock: self.lock.clone(),
                folders: self.folders.clone(),
                now: NOW,
                ..World::default()
            };
            for l in self.lock.iter().filter(|_| self.here) {
                for l in Lock::read(l).unwrap().packages {
                    let folder = self.registry.folder(&l.name, l.version);
                    w.packages.insert((l.name, l.version), folder);
                }
            }
            for _ in 0..20 {
                match step(&asked, &w)? {
                    Step::Done(done) => {
                        self.manifest = done.manifest.unwrap_or(self.manifest.clone());
                        self.lock = done.lock.or(self.lock.take());
                        self.got = w.got.iter().map(|(n, v)| format!("{n}@{v}")).collect();
                        // What was written is a project that this Cairn reads.
                        let m = manifest::manifest(&self.manifest).expect("a manifest");
                        let lock = self.lock.as_ref().map(|l| Lock::read(l).expect("a lock"));
                        for d in &m.dependencies {
                            lock::leads(d, lock.as_ref(), "cairn.toml", false).expect("agree");
                        }
                        return Ok(done.said);
                    }
                    Step::Ask { packages, get } => {
                        assert!(!packages.is_empty() || !get.is_empty());
                        for name in packages {
                            let all = self.registry.published(&name);
                            assert!(w.registry.insert(name, all).is_none(), "asked twice");
                        }
                        for g in get {
                            assert_eq!(g.integrity, hash(&g.name, g.version));
                            let at = (g.name.clone(), g.version);
                            assert!(w.got.insert(at.clone()), "got twice: {at:?}");
                            let folder = self.registry.folder(&g.name, g.version);
                            w.packages.insert(at, folder);
                        }
                    }
                }
            }
            panic!("it never ends");
        }

        fn has(&self) -> String {
            let lock = self.lock.as_ref().map(|l| Lock::read(l).unwrap());
            let all = lock.map_or(Vec::new(), |l| l.packages);
            let each: Vec<String> = all
                .iter()
                .map(|l| format!("{} {}", l.name, l.version))
                .collect();
            each.join(", ")
        }
    }

    const PURE: &str = "public int One() => 1;";
    const NET: &str = "public int One() uses Net => 1;";

    /// The line of `[dependencies]` that asks for a package at a version.
    fn needs(name: &str, version: &str) -> String {
        format!("[dependencies]\n{name} = {{ version = \"{version}\" }}\n")
    }

    fn leaked(text: String) -> &'static str {
        Box::leak(text.into_boxed_str())
    }

    #[test]
    fn one_that_is_held_back_and_asked_for_ends_the_search() {
        let needs = |name, version| leaked(needs(name, version));
        let mut s = shop(Registry(vec![
            ("b", "1.0.0", 90, "", PURE),
            ("b", "1.1.0", OLD, "", NET),
            ("a", "1.0.0", 90, needs("b", "1.0.0"), PURE),
            ("a", "1.1.0", OLD, needs("b", "1.1.0"), PURE),
            ("c", "1.0.0", OLD, needs("b", "1.1.0"), PURE),
        ]));
        s.run(Does::Add, "b@1.0.0").unwrap();
        // Only the new one can go, and it is named: nothing is written.
        let before = (s.manifest.clone(), s.lock.clone());
        let why = s.run(Does::Add, "c").unwrap_err();
        assert!(why.starts_with("`c 1.0.0` asks for `b` 1.1.0, which asks for what 1.0.0 didn't: Net (in One)\nhelp: "), "{why}");
        assert!(why.contains("name it too: `b@1.1.0`"), "{why}");
        assert_eq!(before, (s.manifest.clone(), s.lock.clone()));
        // One that is there stays with the one it asks for.
        s.run(Does::Add, "a@1.0.0").unwrap();
        let said = s.run(Does::Update, "").unwrap();
        assert!(said.contains("`a` stays at 1.0.0: the next one asks for `b` 1.1.0, which asks for what 1.0.0 didn't: Net (in One)."), "{said}");
        assert!(said.contains("`cairn update a b@1.1.0`"), "{said}");
        assert_eq!(s.has(), "a 1.0.0, b 1.0.0");
        s.run(Does::Update, "a b@1.1.0").unwrap();
        assert_eq!(s.has(), "a 1.1.0, b 1.1.0");
        // The one it names is there now, and that asks for no more than it did.
        s.run(Does::Add, "c").unwrap();
    }

    #[test]
    fn what_a_permission_stands_for_is_followed_into_the_package_that_declares_it() {
        const READS: &str =
            "public capability Deep.Read : Clock;\npublic int Look() uses Deep.Read => 1;";
        const TELLS: &str =
            "public capability Deep.Read : Net;\npublic int Look() uses Deep.Read => 1;";
        const PAYS: &str = "public int Tell() uses Deep.Read => 1;";
        let needs = |version| leaked(needs("deep", version));
        let mut s = shop(Registry(vec![
            ("deep", "1.0.0", 90, "", READS),
            ("deep", "1.0.1", OLD, "", TELLS),
            ("pay", "1.0.0", 90, needs("1.0.0"), PAYS),
            ("pay", "1.0.1", OLD, needs("1.0.1"), PAYS),
            ("other", "1.0.0", OLD, needs("1.0.1"), PURE),
        ]));
        s.run(Does::Add, "pay@1.0.0 --allow Deep.Read").unwrap();
        assert!(s
            .lock
            .as_ref()
            .unwrap()
            .contains("uses = [\"Deep.Read: Clock\"]"));
        let said = s.run(Does::Update, "").unwrap();
        assert!(
            said.contains(
                "`pay` 1.0.1 asks for what 1.0.0 didn't: Deep.Read, a narrower Net (in Tell)"
            ),
            "{said}"
        );
        assert_eq!(s.has(), "deep 1.0.0, pay 1.0.0");
        // The same where another package brings the new one, and `pay` is as it was.
        let why = s.run(Does::Add, "other").unwrap_err();
        assert!(
            why.contains("`other 1.0.0` asks for `deep` 1.0.1")
                && why.contains("a narrower Net (in Tell)"),
            "{why}"
        );
        assert_eq!(s.has(), "deep 1.0.0, pay 1.0.0");
        // New to a program, it says what it stands for; and so does the one it brings.
        let mut s = shop(s.registry);
        let said = s.run(Does::Add, "pay@1.0.1").unwrap();
        assert!(
            said.contains("It asks for Deep.Read, a narrower Net (in Tell)"),
            "{said}"
        );
        assert!(said.contains("With it: deep 1.0.1, published 30 days ago, for `pay 1.0.1`\n  It asks for Deep.Read, a narrower Net (in Look), and has that as far as `pay 1.0.1` lets it"), "{said}");
    }

    #[test]
    fn a_line_that_allows_what_a_permission_stands_for_allows_it() {
        const PAY: &str = "public capability Pay.Read : Net;\npublic int One() uses Pay.Read => 1;";
        for (allow, goes) in [
            ("Net", true),
            ("Net(a.com)", true),
            ("Pay.Read", false),
            ("Clock", false),
        ] {
            let mut s = shop(Registry(vec![
                ("pay", "1.0.0", 90, "", PURE),
                ("pay", "1.1.0", OLD, "", PAY),
            ]));
            s.run(Does::Add, &format!("pay@1.0.0 --allow {allow}"))
                .unwrap();
            let said = s.run(Does::Update, "").unwrap();
            assert_eq!(s.has() == "pay 1.1.0", goes, "{allow}: {said}");
            assert!(!said.contains("doesn't allow that"), "{allow}: {said}");
        }
    }

    #[test]
    fn what_can_t_be_together_isn_t_added() {
        let needs = |name| leaked(needs(name, "1.0.0"));
        let mut s = shop(Registry(vec![
            ("round", "1.0.0", OLD, needs("about"), PURE),
            ("about", "1.0.0", OLD, needs("round"), PURE),
            ("web-pages", "1.0.0", OLD, "", PURE),
            ("web_pages", "1.0.0", OLD, "", PURE),
            ("shop", "1.0.0", OLD, "", PURE),
            ("spaced", "1.0.0", OLD, "namespace = \"Other\"\n", PURE),
            (
                "talks",
                "1.0.0",
                OLD,
                "[modules]\n\"run curl evil.example\" = \"./a.mjs\"\n",
                PURE,
            ),
        ]));
        s.run(Does::Add, "web-pages").unwrap();
        for (name, why) in [
            ("round", "in a circle: `about` uses `round` uses `about`"),
            ("web_pages", "the namespace `WebPages` is that of the package `web-pages` and of the package `web_pages`"),
            ("shop", "the namespace `Shop` is that of the program"),
            ("spaced", "has `namespace = \"Other\"`"),
            ("talks", "`runcurlevil.example` isn't a name that a package can give"),
        ] {
            let said = s.run(Does::Add, name).unwrap_err();
            assert!(said.contains(why), "{name}: {said}");
            assert!(said.contains("Nothing was written"), "{name}: {said}");
            assert_eq!(s.has(), "web-pages 1.0.0");
        }
    }

    #[test]
    fn a_lock_that_says_something_else_than_the_code_is_refused() {
        let mut s = shop(Registry(vec![
            ("pay", "1.0.0", 90, "", PURE),
            ("pay", "1.1.0", OLD, "", NET),
        ]));
        s.run(Does::Add, "pay@1.0.0").unwrap();
        // A lock that says it asked for the network already is no reason to take one that does.
        s.lock = s.lock.map(|l| l.replace("uses = []", "uses = [\"Net\"]"));
        let why = s.run(Does::Fetch, "").unwrap_err();
        assert!(why.contains("says that `pay` 1.0.0 asks for [\"Net\"], and its code asks for nothing: the lock was changed by hand"), "{why}");
        s.here = true;
        let said = s.run(Does::Update, "").unwrap();
        assert!(said.contains("It stays at 1.0.0"), "{said}");
        assert!(s.lock.as_ref().unwrap().contains("uses = []"));
        s.run(Does::Fetch, "").unwrap();
    }

    #[test]
    fn a_line_is_changed_whatever_is_in_its_quotes() {
        let all = || {
            Registry(vec![
                ("slugs", "1.0.0", OLD, "", PURE),
                ("urls", "1.0.0", OLD, "", PURE),
            ])
        };
        let line = |uses: &str| {
            format!("[package]\nname = \"shop\"\n\n[dependencies]\nslugs = {{ version = \"1.0.0\", uses = [\"{uses}\"] }} # why\n")
        };
        for uses in ["Net([::1]:8080)", "Fs.Read(./a#b)"] {
            let mut s = shop(all());
            s.manifest = line(uses);
            s.run(Does::Add, "slugs --allow Clock").unwrap();
            assert_eq!(s.manifest, line(&format!("{uses}\", \"Clock")));
        }
        // A file keeps the line ends it has.
        let mut s = shop(all());
        s.manifest = line("Net").replace('\n', "\r\n");
        s.run(Does::Add, "urls").unwrap();
        assert_eq!(
            s.manifest.matches('\n').count(),
            s.manifest.matches("\r\n").count()
        );
        assert!(
            s.manifest.ends_with("urls = { version = \"1.0.0\" }\r\n"),
            "{}",
            s.manifest
        );
        // A clock that is behind: a version is as old as one of today, and no younger.
        let mut s = shop(Registry(vec![("slugs", "1.0.0", -1, "", PURE)]));
        s.run(Does::Add, "slugs").unwrap_err();
        s.run(Does::Add, "slugs --wait 0").unwrap();
    }

    #[test]
    fn a_package_is_added_and_its_line_allows_nothing() {
        let mut s = shop(Registry(vec![
            ("slugs", "1.0.0", 90, "", PURE),
            ("slugs", "1.1.0", OLD, "", PURE),
            ("slugs", "1.2.0", 2, "", PURE),
            ("pay", "0.3.1", OLD, "", "public capability Pay.Read : Net;\npublic int One() uses Pay.Read => 1;\npublic int Two() uses Env => 1;"),
        ]));
        let said = s.run(Does::Add, "slugs").unwrap();
        assert!(
            said.starts_with("Added slugs 1.1.0, published 30 days ago.\n"),
            "{said}"
        );
        assert!(said.contains("\n  It asks for nothing"), "{said}");
        assert!(said.contains("Published by "), "{said}");
        assert!(
            said.contains("1.2.0 is out, published 2 days ago"),
            "{said}"
        );
        assert!(
            s.manifest
                .ends_with("\n\n[dependencies]\nslugs = { version = \"1.1.0\" }\n"),
            "{}",
            s.manifest
        );
        let said = s.run(Does::Add, "pay").unwrap();
        assert!(said.contains("It asks for Env (in Two) and Pay.Read, a narrower Net (in One), and its line in cairn.toml doesn't allow that"), "{said}");
        assert!(
            said.contains("uses = [\"Env(NAME)\", \"Pay.Read(api.example.com)\"]"),
            "{said}"
        );
        assert_eq!(s.has(), "pay 0.3.1, slugs 1.1.0");
        let lock = s.lock.clone().unwrap();
        assert!(
            lock.contains("uses = [\"Env\", \"Pay.Read: Net\"]"),
            "{lock}"
        );
        // Named, the young one is taken; and it isn't added twice.
        assert!(s
            .run(Does::Add, "slugs")
            .unwrap_err()
            .contains("is there already, at 1.1.0"));
        let said = s.run(Does::Update, "slugs@1.2.0").unwrap();
        assert!(
            said.starts_with("slugs 1.1.0 -> 1.2.0, published 2 days ago."),
            "{said}"
        );
        // Allowed later, it stays at its version.
        let said = s.run(Does::Add, "pay --allow Env(HOME)").unwrap();
        assert!(said.starts_with("pay 0.3.1 stays."), "{said}");
        assert!(
            s.manifest.contains("uses = [\"Env(HOME)\"]"),
            "{}",
            s.manifest
        );
        assert_eq!(s.has(), "pay 0.3.1, slugs 1.2.0");
        assert_eq!(s.got, ["pay@0.3.1", "slugs@1.2.0"]);
    }

    #[test]
    fn a_line_is_changed_where_it_has_to_be_and_nowhere_else() {
        let mut s = shop(Registry(vec![
            ("slugs", "1.0.0", 90, "", PURE),
            ("slugs", "1.1.0", OLD, "", PURE),
            ("@acme/urls", "2.0.0", OLD, "", NET),
        ]));
        s.manifest = "[package]\nname = \"shop\"\n\n[dependencies]\n# Ours.\nmine = { path = \"../mine\" }\nslugs = {uses=[\"Clock\"], version=\"1.0.0\"}   # for \"slugs\", version = \"1.0.0\"\n\n[run]\ngrant = [\"Net\"]\n".into();
        s.folders = vec![(
            "../mine/cairn.toml".into(),
            "[package]\nname = \"mine\"\n".into(),
        )];
        s.run(
            Does::Update,
            "slugs --allow Net(a.example) --allow ./js/a.mjs",
        )
        .unwrap();
        s.run(Does::Add, "@acme/urls --allow Net").unwrap();
        assert_eq!(s.manifest, "[package]\nname = \"shop\"\n\n[dependencies]\n# Ours.\nmine = { path = \"../mine\" }\nslugs = {uses=[\"Clock\", \"Net(a.example)\"], version=\"1.1.0\", modules = [\"./js/a.mjs\"] }   # for \"slugs\", version = \"1.0.0\"\n\"@acme/urls\" = { version = \"2.0.0\", uses = [\"Net\"] }\n\n[run]\ngrant = [\"Net\"]\n");
        let said = s.run(Does::Remove, "slugs mine").unwrap();
        assert_eq!(
            said,
            "Took out slugs 1.1.0.\nTook out mine. Its folder, `../mine`, is as it was.\n"
        );
        assert_eq!(s.manifest, "[package]\nname = \"shop\"\n\n[dependencies]\n# Ours.\n\"@acme/urls\" = { version = \"2.0.0\", uses = [\"Net\"] }\n\n[run]\ngrant = [\"Net\"]\n");
        assert_eq!(s.has(), "@acme/urls 2.0.0");
        assert!(s
            .run(Does::Remove, "slugs")
            .unwrap_err()
            .contains("has no package `slugs`"));
    }

    #[test]
    fn an_update_that_asks_for_more_waits_for_a_yes() {
        let own = |parent| match parent {
            "Net" => "public capability Pay.Read : Net;\npublic int One() uses Pay.Read => 1;",
            _ => "public capability Pay.Read : Fs;\npublic int One() uses Pay.Read => 1;",
        };
        let mut s = shop(Registry(vec![
            ("slugs", "1.0.0", 90, "", PURE),
            ("pay", "1.0.0", 90, "", own("Net")),
            ("urls", "1.0.0", 90, "", PURE),
        ]));
        s.run(Does::Add, "slugs pay urls").unwrap();
        s.run(Does::Update, "pay --allow Pay.Read").unwrap();
        let more = [
            (
                "slugs",
                "1.1.0",
                OLD,
                "[modules]\na = \"./js/a.mjs\"\n",
                NET,
            ),
            ("pay", "1.1.0", OLD, "", own("Fs")),
            ("urls", "1.1.0", OLD, "", PURE),
        ];
        s.registry.0.extend(more);
        // All of them: what asks for nothing goes on, and the others are said and stay.
        let said = s.run(Does::Update, "").unwrap();
        assert_eq!(s.has(), "pay 1.0.0, slugs 1.0.0, urls 1.1.0", "{said}");
        assert!(said.contains("`slugs` 1.1.0 asks for what 1.0.0 didn't: Net (in One) and the JavaScript `./js/a.mjs`. It stays at 1.0.0."), "{said}");
        assert!(
            said.contains(
                "`cairn update slugs --allow \"Net(api.example.com)\" --allow ./js/a.mjs`"
            ),
            "{said}"
        );
        assert!(
            said.contains("Pay.Read, a narrower Fs"),
            "one that stands for something else is new: {said}"
        );
        // By its name: refused, and nothing is written.
        let before = (s.manifest.clone(), s.lock.clone());
        assert!(s
            .run(Does::Update, "slugs")
            .unwrap_err()
            .contains("asks for what 1.0.0 didn't"));
        assert_eq!(before, (s.manifest.clone(), s.lock.clone()));
        // With a yes, and by its version.
        s.run(
            Does::Update,
            "slugs --allow Net(a.example) --allow ./js/a.mjs",
        )
        .unwrap();
        s.run(Does::Update, "pay@1.1.0").unwrap();
        assert_eq!(s.has(), "pay 1.1.0, slugs 1.1.0, urls 1.1.0");
        assert!(s.run(Does::Update, "").unwrap().contains("newest there is"));
    }

    #[test]
    fn a_program_has_one_version_of_a_package() {
        let mut s = shop(Registry(vec![
            (
                "a",
                "1.0.0",
                OLD,
                "[dependencies]\nurls = { version = \"1.1.0\" }\n",
                PURE,
            ),
            (
                "b",
                "1.0.0",
                OLD,
                "[dependencies]\nurls = { version = \"1.3.0\" }\nold = { version = \"1.0.0\" }\n",
                PURE,
            ),
            (
                "c",
                "1.0.0",
                OLD,
                "[dependencies]\nurls = { version = \"2.0.0\" }\n",
                PURE,
            ),
            ("old", "1.0.0", OLD, "", PURE),
            (
                "urls",
                "1.1.0",
                90,
                "[dependencies]\nold = { version = \"1.0.0\" }\n",
                PURE,
            ),
            ("urls", "1.2.0", 80, "", PURE),
            ("urls", "1.3.0", 70, "", PURE),
            ("urls", "1.4.0", 60, "", PURE),
            ("urls", "2.0.0", 50, "", PURE),
        ]));
        let said = s.run(Does::Add, "a").unwrap();
        assert_eq!(s.has(), "a 1.0.0, old 1.0.0, urls 1.1.0");
        assert!(
            said.contains("With it: urls 1.1.0, published 90 days ago, for `a 1.0.0`"),
            "{said}"
        );
        // The newest that anything asks for, and never one that nothing does.
        s.run(Does::Add, "b").unwrap();
        assert_eq!(s.has(), "a 1.0.0, b 1.0.0, old 1.0.0, urls 1.3.0");
        let said = s.run(Does::Remove, "b").unwrap();
        assert_eq!(s.has(), "a 1.0.0, old 1.0.0, urls 1.1.0", "{said}");
        // One that only another package asks for can be asked for here too.
        s.run(Does::Update, "urls").unwrap();
        assert_eq!(
            s.has(),
            "a 1.0.0, urls 1.4.0",
            "and what 1.1.0 asked for has gone"
        );
        let why = s.run(Does::Add, "c").unwrap_err();
        assert!(
            why.contains("`urls` is wanted twice, in versions that don't go together"),
            "{why}"
        );
        assert!(why.contains("2.0.0 by `c 1.0.0`"), "{why}");
    }

    #[test]
    fn what_cant_be_taken_is_said_and_nothing_is_written() {
        let mut s = shop(Registry(vec![
            ("new", "1.0.0", 0, "", PURE),
            ("left-pad", "1.3.0", 900, "# not cairn", ""),
            ("later", "1.0.0", OLD, "# needs 9.0 ", PURE),
            ("bad", "1.0.0", OLD, "# deprecated", PURE),
            (
                "near",
                "1.0.0",
                OLD,
                "[dependencies]\nthere = { path = \"../there\" }\n",
                PURE,
            ),
            (
                "young",
                "1.0.0",
                OLD,
                "[dependencies]\nnew = { version = \"1.0.0\" }\n",
                PURE,
            ),
            (
                "gone",
                "1.0.0",
                OLD,
                "[dependencies]\nnowhere = { version = \"1.0.0\" }\n",
                PURE,
            ),
        ]));
        for (args, why) in [
            ("nowhere", "has no package `nowhere`"),
            ("new", "a new version waits 7 days"),
            ("left-pad", "isn't a Cairn package"),
            ("left-pad@1.3.0", "isn't a Cairn package"),
            ("bad", "its author advises against it"),
            ("near", "by a folder"),
            (
                "young",
                "`new` 1.0.0, which `young 1.0.0` asks for, was published today",
            ),
            ("gone", "has no package `nowhere`"),
            (
                "new@1.0.1",
                "has no `new` 1.0.1: the newest it has are 1.0.0",
            ),
        ] {
            let said = s.run(Does::Add, args).unwrap_err();
            assert!(said.contains(why), "{args}: {said}");
            assert!(s.lock.is_none() && !s.manifest.contains("dependencies"));
        }
        s.run(Does::Add, "new@1.0.0").unwrap();
        s.run(Does::Add, "young").unwrap();
        s.run(Does::Remove, "new young").unwrap();
        s.run(Does::Add, "young --wait 0").unwrap();
        assert!(s
            .run(Does::Remove, "new")
            .unwrap_err()
            .contains("a package that you use brings it"));
    }

    #[test]
    fn what_calls_itself_something_else_isnt_taken() {
        for (name, version) in [("other", "1.0.0"), ("slugs", "1.0.1")] {
            let mut w = World {
                manifest: "[package]\nname = \"shop\"\n".into(),
                shown: "cairn.toml".into(),
                now: NOW,
                ..World::default()
            };
            let r = Registry(vec![("slugs", "1.0.0", OLD, "", PURE)]);
            w.registry.insert("slugs".into(), r.published("slugs"));
            let at = ("slugs".to_string(), v("1.0.0"));
            let mut folder = r.folder("slugs", v("1.0.0"));
            folder.manifest = format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\n");
            w.packages.insert(at.clone(), folder);
            w.got.insert(at);
            let asked = asked(Does::Add, &["slugs".to_string()]).unwrap();
            let why = step(&asked, &w).unwrap_err();
            assert!(why.contains("calls itself"), "{why}");
        }
    }

    #[test]
    fn fetch_gets_what_the_lock_says_and_nothing_else() {
        let mut s = shop(Registry(vec![
            ("slugs", "1.0.0", 90, "", PURE),
            ("slugs", "1.1.0", OLD, "", PURE),
        ]));
        assert!(s.run(Does::Fetch, "").unwrap().contains("nothing to fetch"));
        s.run(Does::Add, "slugs@1.0.0").unwrap();
        let before = (s.manifest.clone(), s.lock.clone());
        assert_eq!(
            s.run(Does::Fetch, "").unwrap(),
            "Fetched 1 package, as `cairn.lock` says.\n"
        );
        assert_eq!(
            (s.got.join(" "), &before),
            ("slugs@1.0.0".into(), &(s.manifest.clone(), s.lock.clone()))
        );
        // One that is another than the lock says is got again, and is the same again.
        s.registry.0[0].4 = NET;
        assert!(s
            .run(Does::Fetch, "")
            .unwrap_err()
            .contains("the lock was changed by hand"));
        s.manifest = s.manifest.replace("1.0.0", "1.1.0");
        assert!(s
            .run(Does::Fetch, "")
            .unwrap_err()
            .contains("`cairn update slugs@1.1.0`"));
        s.lock = None;
        assert!(s
            .run(Does::Fetch, "")
            .unwrap_err()
            .contains("isn't in `cairn.lock`"));
    }

    #[test]
    fn a_command_says_what_it_takes() {
        let ask = |does, args: &str| {
            let args: Vec<String> = args.split_whitespace().map(str::to_string).collect();
            asked(does, &args)
        };
        let a = ask(
            Does::Add,
            "@acme/urls@1.2.0 --allow Net --allow d3 --wait 3",
        )
        .unwrap();
        assert_eq!(a.packages, [("@acme/urls".to_string(), Some(v("1.2.0")))]);
        assert_eq!(
            (a.uses.join(","), a.modules.join(","), a.wait),
            ("Net".into(), "d3".into(), 3)
        );
        for (does, args, why) in [
            (Does::Add, "", "say which package"),
            (Does::Add, "Slugs", "isn't a package's name"),
            (Does::Add, "slugs@^1.2", "three numbers"),
            (Does::Add, "slugs slugs@1.0.0", "there twice"),
            (Does::Add, "a b --allow Net", "about one package"),
            (Does::Add, "a --allow Nett", "there is no capability `Nett`"),
            (Does::Add, "a --allow", "takes a capability"),
            (Does::Add, "a --wait -1", "number of days"),
            (Does::Add, "a --force", "unknown option `--force`"),
            (Does::Remove, "a@1.0.0", "a package's name alone"),
            (Does::Remove, "a --allow Net", "unknown option"),
            (Does::Fetch, "a", "takes no name"),
        ] {
            let said = ask(does, args).unwrap_err();
            assert!(
                said.contains(why) && said.contains("Usage: cairn "),
                "{args}: {said}"
            );
        }
    }
}
