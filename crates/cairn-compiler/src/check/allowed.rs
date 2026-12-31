//! What a package may use (decision 0146): what the line for it in `cairn.toml` says, and
//! nothing without one.
//!
//! A function says what it uses, and is held to it (`uses.rs`). So a package is held to its
//! line where one of its functions is used: one that uses more than the line says can't be
//! called, or handed on, by anybody who isn't in the same position. What nobody can call does
//! no harm, so a package with a part that needs `Net` can be used without it, for the rest.
//!
//! That leaves what runs without being called by its name: a lambda that a package writes, and
//! a method by which one of its types is somebody's interface. Those are held where they are
//! written.
//!
//! A line may name what it allows, as a grant does: `Net(api.stripe.com)`. Here only the
//! capability counts. The run holds each call to the name (`codegen/limits.rs`).

use super::symbols::FnSig;
use super::ty::{covers, Declared};
use super::Checker;
use crate::diag::{Diagnostic, Span};
use crate::project::{short, Names, Package};

/// One thing that a line lets a package use: `Net(api.stripe.com)`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Allowed {
    pub capability: String,
    /// What it is allowed for, if the line says: a host, a folder, a setting, a model.
    pub named: Option<String>,
}

impl Allowed {
    pub fn read(text: &str) -> Allowed {
        let split = text.strip_suffix(')').and_then(|t| t.split_once('('));
        let (capability, named) = match split {
            Some((what, inside)) => (what, Some(inside.to_string())),
            None => (text, None),
        };
        Allowed {
            capability: capability.to_string(),
            named,
        }
    }

    /// What both `self` and `other` allow, if that is anything.
    fn and(&self, other: &Allowed, declared: &Declared) -> Option<Allowed> {
        let capability = if declared.covers(&other.capability, &self.capability) {
            &self.capability
        } else if declared.covers(&self.capability, &other.capability) {
            &other.capability
        } else {
            return None;
        };
        let named = match (&self.named, &other.named) {
            (None, one) | (one, None) => one.clone(),
            (Some(a), Some(b)) => Some(both(&self.capability, a, b)?),
        };
        Some(Allowed {
            capability: capability.clone(),
            named,
        })
    }
}

/// What two names of one capability's both reach: the narrower of two hosts, or of two
/// folders where one is in the other. `None` where they share nothing.
fn both(capability: &str, a: &str, b: &str) -> Option<String> {
    if a == b {
        return Some(a.to_string());
    }
    if capability.starts_with("Fs") {
        let parts = |f: &str| -> Option<Vec<String>> {
            let all: Vec<&str> = f
                .split('/')
                .filter(|p| !p.is_empty() && *p != ".")
                .collect();
            let plain = !f.starts_with('/') && !all.contains(&"..");
            plain.then(|| all.into_iter().map(String::from).collect())
        };
        let (x, y) = (parts(a)?, parts(b)?);
        return match (x.starts_with(&y), y.starts_with(&x)) {
            (true, _) => Some(a.to_string()),
            (_, true) => Some(b.to_string()),
            _ => None,
        };
    }
    if matches!(capability, "Env" | "Llm") {
        return None;
    }
    // Hosts: `*.example.com` has `api.example.com` in it, and `localhost:*` any port of it.
    let host = |h: &str| {
        let (under, rest) = match h.strip_prefix("*.") {
            Some(rest) => (true, rest),
            None => (false, h),
        };
        let (name, port) = match rest.rsplit_once(':') {
            Some((name, port)) if !port.contains(']') => (name, Some(port.to_string())),
            _ => (rest, None),
        };
        (under, name.trim_end_matches('.').to_lowercase(), port)
    };
    let ((ua, na, pa), (ub, nb, pb)) = (host(a), host(b));
    let within =
        |inner: &str, outer: &str| inner.strip_suffix(outer).is_some_and(|r| r.ends_with('.'));
    let (under, name) = match (ua, ub) {
        (false, false) if na == nb => (false, na),
        (true, true) if na == nb || within(&na, &nb) => (true, na),
        (true, true) if within(&nb, &na) => (true, nb),
        (true, false) if within(&nb, &na) => (false, nb),
        (false, true) if within(&na, &nb) => (false, na),
        _ => return None,
    };
    let any = |p: &Option<String>| p.as_deref() == Some("*");
    let port = match (&pa, &pb) {
        _ if pa == pb => pa,
        (_, p) if any(&pa) => p.clone(),
        (p, _) if any(&pb) => p.clone(),
        _ => return None,
    };
    let port = port.map_or(String::new(), |p| format!(":{p}"));
    Some(format!("{}{name}{port}", if under { "*." } else { "" }))
}

/// What each package may use.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Allowances {
    /// By number: the first is package 1's.
    of: Vec<Vec<Allowed>>,
}

impl Allowances {
    /// `declared` is what the program and its packages declare. A package that two others use
    /// may do what the line of either allows, and no line allows more than the package it is
    /// in may do itself.
    pub fn new(packages: &[Package], declared: &Declared) -> Allowances {
        let mut of: Vec<Option<Vec<Allowed>>> = vec![None; packages.len()];
        for i in 0..packages.len() {
            Allowances::work_out(i, packages, declared, &mut of);
        }
        Allowances {
            of: of.into_iter().map(Option::unwrap_or_default).collect(),
        }
    }

    fn work_out(
        i: usize,
        packages: &[Package],
        declared: &Declared,
        of: &mut Vec<Option<Vec<Allowed>>>,
    ) -> Vec<Allowed> {
        if let Some(known) = &of[i] {
            return known.clone();
        }
        // Packages in a circle are refused before this; one that got here would allow nothing.
        of[i] = Some(Vec::new());
        let mut all: Vec<Allowed> = Vec::new();
        for need in &packages[i].needed_by {
            let line = need.uses.iter().map(|u| Allowed::read(u));
            let found: Vec<Allowed> = match need.by.checked_sub(1) {
                None => line.collect(),
                Some(by) => {
                    let theirs = Allowances::work_out(by, packages, declared, of);
                    line.flat_map(|l| {
                        let both = theirs.iter().filter_map(|t| l.and(t, declared));
                        both.collect::<Vec<_>>()
                    })
                    .collect()
                }
            };
            for a in found {
                if !all.contains(&a) {
                    all.push(a);
                }
            }
        }
        all.sort();
        of[i] = Some(all.clone());
        all
    }

    /// What package number `package` may use. Not for 0, the program's own, which nothing here
    /// holds to anything.
    pub fn of(&self, package: usize) -> &[Allowed] {
        let of = package.checked_sub(1).and_then(|i| self.of.get(i));
        of.map_or(&[], Vec::as_slice)
    }

    /// Whether package number `package` may use `capability`.
    pub fn allow(&self, package: usize, capability: &str, declared: &Declared) -> bool {
        let has = |c: &str| (self.of(package).iter()).any(|a| declared.covers(&a.capability, c));
        // To read here and to write there are both halves of `Fs`, as they are of a grant.
        package == 0 || has(capability) || (capability == "Fs" && has("Fs.Read") && has("Fs.Write"))
    }
}

/// Where what `package` lacks is missing: the `cairn.toml` whose line for it doesn't say
/// `capability`, the package that the line is for, and what the line does say. Followed up from
/// a line that does say it to the one that holds whoever wrote that.
fn lacking<'a>(
    names: &'a Names,
    allowances: &Allowances,
    declared: &Declared,
    package: usize,
    capability: &str,
) -> Option<(&'a str, &'a str, &'a [String])> {
    let of = names.used(package)?;
    let says = |uses: &[String]| {
        (uses.iter()).any(|u| declared.covers(&Allowed::read(u).capability, capability))
    };
    let mut held = None;
    for need in &of.needed_by {
        if !says(&need.uses) {
            return Some((&need.shown, &of.name, &need.uses));
        }
        if held.is_none() && need.by != 0 && !allowances.allow(need.by, capability, declared) {
            held = lacking(names, allowances, declared, need.by, capability);
        }
    }
    held
}

/// How a line would say it, for `capability`.
fn as_a_line_says(capability: &str, declared: &Declared) -> String {
    let named = match declared.parent(capability).unwrap_or(capability) {
        "Net" => "(api.example.com)",
        "Env" => "(PORT)",
        "Fs" | "Fs.Read" | "Fs.Write" => "(./data)",
        _ => "",
    };
    format!("\"{capability}{named}\"")
}

impl Checker<'_> {
    /// The package this file is of.
    pub(super) fn package(&self) -> usize {
        self.names.map_or(0, |n| n.package(Span::at(self.base)))
    }

    /// Those of `caps` that package number `package` may not use.
    pub(super) fn beyond(&self, package: usize, caps: &[String]) -> Vec<String> {
        let declared = &self.syms.capabilities;
        let allowed = &self.syms.allowances;
        let no = |c: &&String| !allowed.allow(package, c, declared);
        caps.iter().filter(no).cloned().collect()
    }

    /// The function `sig` is used here, at `span`: called, or as a value. If it is a package's
    /// and uses more than the package may, that is said, unless this code can't be reached
    /// either, being itself of a function that nobody may call.
    pub(super) fn may_use(&mut self, sig: &FnSig, span: Span, called: bool) {
        let Some(names) = self.names.filter(|n| n.has_packages()) else {
            return;
        };
        let owner = names.package(sig.span);
        if owner == 0 || self.ctx.uses.unreached() {
            return;
        }
        // In the package itself, a call asks its function to declare the same (`need`).
        if called && owner == self.package() {
            return;
        }
        let beyond = self.beyond(owner, &sig.uses);
        if !beyond.is_empty() {
            let what = format!("`{}` uses", short(&sig.name));
            self.not_allowed(owner, &beyond, span, &what);
        }
    }

    /// C0329: `what`, code of package number `package`'s, uses what the package may not.
    pub(super) fn not_allowed(&mut self, package: usize, caps: &[String], span: Span, what: &str) {
        let Some(names) = self.names else { return };
        let list = caps.join(", ");
        let name = names.package_name(package);
        let mut d = Diagnostic::error(
            "C0329",
            format!("{what} {list}, and nothing allows the package `{name}` that"),
            span,
        )
        .with_label(format!("needs {list}"));
        let declared = &self.syms.capabilities;
        for cap in caps {
            let Some((shown, line_for, says)) =
                lacking(names, &self.syms.allowances, declared, package, cap)
            else {
                d = d.with_note(format!(
                    "the lines on the way to `{name}` each allow {cap}, and for nothing in common"
                ));
                continue;
            };
            let mut all: Vec<String> = says.iter().map(|u| format!("\"{u}\"")).collect();
            all.push(as_a_line_says(cap, declared));
            let all = all.join(", ");
            let via = match line_for == name {
                true => String::new(),
                false => format!(", which uses `{name}`,"),
            };
            d = d.with_note(format!(
                "a package may use what the line for it in `cairn.toml` says, and nothing else. If you trust `{line_for}`{via} with this, its line in {shown} can say `uses = [{all}]`"
            ));
        }
        // A line's capabilities are read before the program is, so a wrong name in one is found
        // out here, where it allowed nothing.
        for need in names.used(package).iter().flat_map(|p| &p.needed_by) {
            for said in &need.uses {
                let is = said.split('(').next().unwrap_or(said);
                if declared.knows(is) {
                    continue;
                }
                let theirs = declared.0.iter().map(|(n, _)| n.as_str());
                let near = super::symbols::suggest(is, theirs);
                let near = near.map_or(String::new(), |n| format!(": did you mean `{n}`?"));
                d = d.with_note(format!(
                    "`{is}`, which its line in {} says, is no capability{near}",
                    need.shown
                ));
            }
        }
        self.err(d);
    }
}

/// The capabilities that a declared one stands for in its own package (decision 0146): all of
/// the language's but those that are asked for by name wherever they are used.
pub fn stands_for(parent: &str) -> bool {
    !["Ffi", "Tool", "Agent", "Reveal", "EveryOwner"]
        .iter()
        .any(|c| covers(c, parent))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Need;

    fn package(name: &str, needs: &[(usize, &[&str])]) -> Package {
        Package {
            name: name.into(),
            root: crate::packages::namespace_of(name),
            needed_by: (needs.iter())
                .map(|(by, uses)| Need {
                    by: *by,
                    uses: uses.iter().map(|u| u.to_string()).collect(),
                    ..Need::default()
                })
                .collect(),
            ..Package::default()
        }
    }

    fn said(all: &[Allowed]) -> Vec<String> {
        let one = |a: &Allowed| match &a.named {
            Some(n) => format!("{}({n})", a.capability),
            None => a.capability.clone(),
        };
        all.iter().map(one).collect()
    }

    #[test]
    fn a_line_never_gives_more_than_its_package_has() {
        let declared = Declared(vec![("Pay.Read".into(), "Net".into())], Vec::new());
        let packages = [
            package(
                "a",
                &[(0, &["Net(*.a.example)", "Fs.Read(./data)", "Clock"])],
            ),
            package(
                "b",
                &[(
                    1,
                    &["Net(api.a.example)", "Net(evil.example)", "Fs", "Env", "Db"],
                )],
            ),
            package("pay", &[(1, &["Pay.Read"]), (0, &["Env(KEY)"])]),
            package("c", &[(2, &["Net"])]),
        ];
        let got = Allowances::new(&packages, &declared);
        assert_eq!(
            said(got.of(1)),
            ["Clock", "Fs.Read(./data)", "Net(*.a.example)"]
        );
        assert_eq!(said(got.of(2)), ["Fs.Read(./data)", "Net(api.a.example)"]);
        assert_eq!(said(got.of(3)), ["Env(KEY)", "Pay.Read(*.a.example)"]);
        assert_eq!(said(got.of(4)), ["Net(api.a.example)"]);
        assert!(got.allow(3, "Pay.Read", &declared));
        assert!(!got.allow(3, "Net", &declared));
        assert!(!got.allow(2, "Fs", &declared));
        assert!(!got.allow(4, "Db", &declared));
        assert!(got.allow(0, "Ffi", &declared));
    }

    #[test]
    fn two_names_meet_in_the_narrower() {
        for (of, a, b, want) in [
            ("Net", "*.x.io", "a.x.io", Some("a.x.io")),
            ("Net", "*.x.io", "x.io", None),
            ("Net", "*.x.io", "*.b.x.io", Some("*.b.x.io")),
            ("Net", "*.x.io", "evilx.io", None),
            ("Net", "localhost:*", "localhost:80", Some("localhost:80")),
            ("Net", "localhost", "localhost:80", None),
            ("Net", "[::1]:80", "[::1]:*", Some("[::1]:80")),
            ("Net", "API.x.io", "api.x.io", Some("api.x.io")),
            ("Fs.Read", "./data", "./data/in", Some("./data/in")),
            ("Fs.Read", "./data", "./database", None),
            ("Fs.Read", ".", "./data", Some("./data")),
            ("Fs.Read", "./data", "./data/../src", None),
            ("Env", "A", "B", None),
        ] {
            assert_eq!(both(of, a, b).as_deref(), want, "{of}: {a} and {b}");
            assert_eq!(both(of, b, a).as_deref(), want, "{of}: {b} and {a}");
        }
    }
}
