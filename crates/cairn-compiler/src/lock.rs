//! `cairn.lock` (decision 0147): which version of each package a program has, and what is in it
//! to the byte. `cairn add` and `cairn update` write it, and every command holds a package's
//! folder to it. Pure, as `packages.rs` is.

use crate::broken::Broken;
use crate::packages::{is_package, list_of, table, text_of, Dependency};
use std::fmt;

/// The file, beside the program's `cairn.toml`.
pub const FILE: &str = "cairn.lock";
/// Where the packages that npm's registry gave are, from the program's folder.
pub const FOLDER: &str = ".cairn/packages";

/// A package's version: `1.2.0`, and nothing after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    pub fn read(text: &str) -> Option<Version> {
        let mut parts = text.split('.').map(|p| {
            let plain = !p.is_empty()
                && p.len() <= 9
                && p.bytes().all(|b| b.is_ascii_digit())
                && (p == "0" || !p.starts_with('0'));
            plain.then(|| p.parse().ok()).flatten()
        });
        let version = Version(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }

    /// Whether a package that was written for one of the two works with the other, by what
    /// their numbers say: the same first number, and before 1.0 the same second.
    pub fn fits(self, other: Version) -> bool {
        self.0 == other.0 && (self.0 > 0 || self.1 == other.1)
    }

    /// What `fits` goes by, in words: `1.x`, `0.3.x`.
    pub fn line(self) -> String {
        match self.0 {
            0 => format!("0.{}.x", self.1),
            n => format!("{n}.x"),
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// One package, as the lock has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locked {
    pub name: String,
    pub version: Version,
    /// The registry's hash of the archive: `sha512-` and base64.
    pub integrity: String,
    /// The hash of the files that came out of it: `sha256:` and hexadecimal (`contents`).
    pub contents: String,
    /// What its code says it uses, whether or not its line allows it. One of the package's own
    /// has what it is narrower than: `Stripe.Read: Net`.
    pub uses: Vec<String>,
    /// The JavaScript it brings or binds, as a line of `[dependencies]` names it.
    pub modules: Vec<String>,
}

/// The whole file: its packages by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lock {
    pub packages: Vec<Locked>,
}

impl Lock {
    pub fn get(&self, name: &str) -> Option<&Locked> {
        self.packages.iter().find(|p| p.name == name)
    }

    /// Reads the file's text. Whatever isn't what `write` writes is refused: a lock that was
    /// half merged must not be half believed.
    pub fn read(text: &str) -> Result<Lock, String> {
        let mut lock = Lock::default();
        let mut head = 0;
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let wrong = |why: &str| {
                format!("line {} {why}: `cairn.lock` is written by `cairn add` and `cairn update`. After a merge that went wrong, take one side's `cairn.toml` and `cairn.lock` whole, and run the command again", i + 1)
            };
            match (head, line) {
                (0, "lock = 1") => head = 1,
                (0, l) if l.starts_with("lock = ") => {
                    return Err(format!("`{l}` is of a newer Cairn than this: update Cairn"))
                }
                (1, "[packages]") => head = 2,
                (2, l) => {
                    let one = Locked::read(l).ok_or_else(|| wrong("isn't a package"))?;
                    if lock.get(&one.name).is_some() {
                        return Err(wrong("has a package that is there already"));
                    }
                    lock.packages.push(one);
                }
                _ => return Err(wrong("isn't what belongs there")),
            }
        }
        match head {
            2 => Ok(lock),
            _ => Err(
                "it has no `[packages]`: `cairn.lock` is written by `cairn add` and `cairn update`"
                    .into(),
            ),
        }
    }

    pub fn write(&self) -> String {
        let mut all: Vec<&Locked> = self.packages.iter().collect();
        all.sort_by(|a, b| a.name.cmp(&b.name));
        let mut out = String::from("# What this project's packages are, to the byte. `cairn add` and `cairn update` write this\n# file. Keep it with the project's code.\nlock = 1\n\n[packages]\n");
        for p in all {
            out.push_str(&p.write());
            out.push('\n');
        }
        out
    }
}

/// `["a", "b"]`
pub fn quoted(all: &[String]) -> String {
    let each: Vec<String> = all.iter().map(|a| format!("\"{a}\"")).collect();
    format!("[{}]", each.join(", "))
}

/// A package's name as a key of a TOML table.
pub fn key(name: &str) -> String {
    let bare = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    match name.chars().all(bare) {
        true => name.to_string(),
        false => format!("\"{name}\""),
    }
}

impl Locked {
    fn read(line: &str) -> Option<Locked> {
        let (key, value) = line.split_once('=')?;
        let key = key.trim();
        let name = key
            .strip_prefix('"')
            .and_then(|k| k.strip_suffix('"'))
            .unwrap_or(key);
        let mut table = table(value)?.into_iter();
        let mut next = |want: &str| {
            let (key, value) = table.next()?;
            (key == want).then_some(value)
        };
        let one = Locked {
            name: name.to_string(),
            version: Version::read(&text_of(next("version")?)?)?,
            integrity: text_of(next("integrity")?)?,
            contents: text_of(next("contents")?)?,
            uses: list_of(next("uses")?)?,
            modules: list_of(next("modules")?)?,
        };
        let hex = one.contents.strip_prefix("sha256:")?;
        let sound = is_package(name)
            && table.next().is_none()
            && hex.len() == 64
            && hex.bytes().all(|b| b.is_ascii_hexdigit())
            && is_integrity(&one.integrity);
        sound.then_some(one)
    }

    fn write(&self) -> String {
        format!(
            "{} = {{ version = \"{}\", integrity = \"{}\", contents = \"{}\", uses = {}, modules = {} }}",
            key(&self.name),
            self.version,
            self.integrity,
            self.contents,
            quoted(&self.uses),
            quoted(&self.modules)
        )
    }
}

/// A registry's hash of an archive that is strong enough to hold it to: `sha512-` and the
/// base64 of 64 bytes.
pub fn is_integrity(text: &str) -> bool {
    text.strip_prefix("sha512-").is_some_and(|b| {
        b.len() == 88
            && b.ends_with("==")
            && b[..86]
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
    })
}

/// The folder of a package that was fetched, from the program's own. `@` is in no package's
/// name but at its start, so two packages never have one folder.
pub fn folder(name: &str, version: Version) -> String {
    format!("{FOLDER}/{name}@{version}")
}

/// The hash of a package's contents, from each of its files: its path in the package, with
/// `/`, and the SHA-256 of its bytes in hexadecimal. A file that is added, goes, changes or
/// moves gives another.
pub fn contents(files: &[(String, String)]) -> String {
    let mut files: Vec<&(String, String)> = files.iter().collect();
    files.sort();
    let mut all = String::new();
    for (path, hash) in files {
        // No path that `cairn add` unpacks has a line break in it, so a line is one file.
        all.push_str(&format!("{hash}  {path}\n"));
    }
    format!("sha256:{}", hex(&crate::tools::sha256(all.as_bytes())))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Where a line of `[dependencies]` leads: to a folder, from its own file's, or to a package
/// that was fetched, whose folder is written from the program's.
pub enum Leads<'a> {
    Path(&'a str),
    Fetched(&'a Locked),
}

/// Where `d` leads. `shown` is the `cairn.toml` it is in, and `fetched` whether that came from
/// the registry itself. `lock` is the program's, if it has one.
pub fn leads<'a>(
    d: &'a Dependency,
    lock: Option<&'a Lock>,
    shown: &str,
    fetched: bool,
) -> Result<Leads<'a>, Broken> {
    let name = &d.name;
    let says = |why: String| Broken::new(shown, format!("{shown}: {why}"));
    let Some(version) = d.version else {
        if fetched {
            return Err(says(format!(
                "this package names `{name}` by a folder, and it came from the registry without one: whoever publishes it has to name a version"
            )));
        }
        return Ok(Leads::Path(&d.path));
    };
    let Some(locked) = lock.and_then(|l| l.get(name)) else {
        return Err(says(match fetched {
            false => format!("`{name}` {version} isn't in `cairn.lock`: `cairn add {name}@{version}` fetches it and writes it there"),
            true => format!("this package uses `{name}` {version}, which isn't in `cairn.lock`: `cairn update` writes it there"),
        }));
    };
    if locked.version < version || !locked.version.fits(version) {
        return Err(says(format!(
            "`{name}` is {version} here and {} in `cairn.lock`: `cairn update {name}@{}` makes them one",
            locked.version,
            version.max(locked.version)
        )));
    }
    Ok(Leads::Fetched(locked))
}

/// Holds a fetched package to the lock: `files` is every file of its folder, with its hash.
pub fn holds(locked: &Locked, files: &[(String, String)]) -> Result<(), Broken> {
    let at = folder(&locked.name, locked.version);
    if contents(files) == locked.contents {
        return Ok(());
    }
    Err(Broken::new(
        FILE,
        format!(
            "`{at}` isn't what `cairn.lock` says it is: a file in it was changed, added or taken away\nhelp: `cairn fetch` puts it back as it was published. To change a package, copy its folder and name that: `{} = {{ path = \"...\" }}`",
            key(&locked.name)
        ),
    ))
}

/// What is said of a package that isn't where the lock says.
pub fn not_here(locked: &Locked) -> Broken {
    Broken::new(
        FILE,
        format!(
            "the package `{}` {} isn't in this folder yet\nhelp: `cairn fetch` gets what `cairn.lock` lists",
            locked.name, locked.version
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::read(text).unwrap()
    }

    #[test]
    fn a_version_is_three_numbers() {
        assert_eq!(v("1.20.3").to_string(), "1.20.3");
        assert!(v("1.10.0") > v("1.9.9"));
        for wrong in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.03",
            "v1.2.3",
            "1.2.3-beta",
            "1.2.x",
            "1..2",
            " 1.2.3",
            "1.2.9999999999",
            "1.2.+3",
        ] {
            assert_eq!(Version::read(wrong), None, "{wrong}");
        }
        assert!(v("1.2.0").fits(v("1.9.1")) && !v("1.2.0").fits(v("2.0.0")));
        assert!(v("0.2.0").fits(v("0.2.9")) && !v("0.2.0").fits(v("0.3.0")));
        assert_eq!(
            (v("0.2.1").line(), v("3.2.1").line()),
            ("0.2.x".into(), "3.x".into())
        );
    }

    fn one(name: &str) -> Locked {
        Locked {
            name: name.into(),
            version: v("1.2.0"),
            integrity: format!("sha512-{}==", "A".repeat(86)),
            contents: contents(&[("cairn.toml".into(), "ab".into())]),
            uses: vec!["Net".into(), "Stripe.Read: Net".into()],
            modules: vec![],
        }
    }

    #[test]
    fn a_lock_is_read_as_it_was_written_and_no_other_way() {
        let lock = Lock {
            packages: vec![one("@acme/urls"), one("slugs")],
        };
        let text = lock.write();
        assert_eq!(Lock::read(&text), Ok(lock.clone()));
        let other = Lock {
            packages: vec![one("slugs"), one("@acme/urls")],
        };
        assert_eq!(other.write(), text, "in the same order whoever wrote it");
        for (from, to) in [
            ("lock = 1", "lock = 2"),
            ("[packages]\n", ""),
            ("slugs =", "<<<<<<< HEAD\nslugs ="),
            ("slugs =", "\"@acme/urls\" ="),
            ("sha256:", "sha1:"),
            ("sha512-A", "sha512-!"),
            ("1.2.0", "1.2"),
            (", modules = []", ""),
            ("slugs", "Slugs"),
        ] {
            assert!(text.contains(from), "{from}");
            assert!(
                Lock::read(&text.replacen(from, to, 1)).is_err(),
                "{from} -> {to}"
            );
        }
    }

    #[test]
    fn every_change_to_a_folder_is_another_hash() {
        let at = |files: &[(&str, &str)]| {
            let owned = files.iter().map(|(a, b)| (a.to_string(), b.to_string()));
            contents(&owned.collect::<Vec<_>>())
        };
        let first = at(&[("a", "11"), ("b", "22")]);
        assert_eq!(first, at(&[("b", "22"), ("a", "11")]));
        for other in [
            at(&[("a", "11")]),
            at(&[("a", "11"), ("b", "23")]),
            at(&[("a", "11"), ("c", "22")]),
            at(&[("a", "22"), ("b", "11")]),
            at(&[("a", "11"), ("b", "22"), ("c", "33")]),
        ] {
            assert_ne!(first, other);
        }
    }

    #[test]
    fn a_line_leads_to_what_the_lock_has() {
        let lock = Lock {
            packages: vec![one("slugs")],
        };
        let d = |version: &str| Dependency {
            name: "slugs".into(),
            version: Some(v(version)),
            ..Dependency::default()
        };
        let ask = |d: &Dependency, lock: Option<&Lock>, fetched: bool| match leads(
            d,
            lock,
            "cairn.toml",
            fetched,
        ) {
            Ok(Leads::Fetched(l)) => folder(&l.name, l.version),
            Ok(Leads::Path(p)) => p.to_string(),
            Err(why) => why.text(),
        };
        assert_eq!(
            ask(&d("1.1.0"), Some(&lock), false),
            ".cairn/packages/slugs@1.2.0"
        );
        assert!(ask(&d("1.3.0"), Some(&lock), false).contains("`cairn update slugs@1.3.0`"));
        assert!(ask(&d("0.9.0"), Some(&lock), false).contains("is 0.9.0 here and 1.2.0"));
        assert!(ask(&d("1.1.0"), None, false).contains("`cairn add slugs@1.1.0`"));
        let path = Dependency {
            name: "slugs".into(),
            path: "../slugs".into(),
            ..Dependency::default()
        };
        assert_eq!(ask(&path, None, false), "../slugs");
        assert!(ask(&path, None, true).contains("by a folder"));
    }
}
