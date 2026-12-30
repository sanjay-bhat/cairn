//! What packages give each other's types, and which file sees it (decision 0145).
//!
//! An `extend` block may add a method to any type: to `string`, or to a type of a package. In
//! one project everybody sees it. Between packages a file sees what its own package added, and
//! what was added in the namespaces it opens with `using`, so two packages can both add `Slug()`
//! to `string` in one program and each keep its own.
//!
//! The whole program's symbols have every addition, each by a name that no program can write
//! (`Added::stored`). A file is checked against its own view of them (`Symbols::seen_from`), in
//! which each member it sees has the name it writes. The code generator has the whole, and asks
//! what a name means where it stands (`TypeDef::meant`): the two ask the same function, so they
//! can't disagree. A program without packages has none of this: what it adds to a type has the
//! name it is written by, and every file has the one view.

use super::symbols::{FnSig, Symbols, TypeDef};
use super::ty::Ty;
use super::{std_ns, stdlib};
use crate::diag::Span;
use crate::project::{Names, Sight};
use crate::syntax::ast::{Item, ItemKind};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Members that the library has gained since programs could use packages, each with its type.
/// Any other member the library has was there first, so a package can't add one by that name
/// (C0211); one of these came to a type that a package may have given its own already, and the
/// package's is the one its readers mean (decision 0145).
const LATER: &[(&str, &str)] = &[];

/// Whether the library gained its `name` on `ty` when a package could have added one already.
pub fn later(ty: &str, name: &str) -> bool {
    LATER.contains(&(ty, name))
}

/// A member that a package, or the program that uses some, gave a type of another's or of the
/// library's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Added {
    pub package: usize,
    /// The namespace that shows it to a file that opens it.
    pub namespace: String,
    /// Written `public`: other packages can see it.
    pub public: bool,
    /// The name it has among the type's members.
    pub stored: String,
    /// Where its name is written.
    pub span: Span,
}

/// What a type has from others than its own package.
#[derive(Clone, Debug, Default)]
pub struct Apart {
    /// What packages added, by the name written.
    pub added: HashMap<String, Vec<Added>>,
    /// The members that aren't `public`, with where each is written: another package can't use
    /// them.
    pub inside: HashMap<String, Span>,
    /// The interfaces that another package's `extend` block says it implements, and where.
    pub by: Vec<(Ty, Span)>,
    /// In a file's view: a name that two could be meant by, with the namespaces and packages
    /// that have it.
    pub unclear: HashMap<String, Vec<String>>,
    /// In a file's view: the interfaces it implements by a block in a namespace that the file
    /// doesn't open. A value of it is one of theirs all the same; it has no methods from them.
    pub unopened: HashSet<String>,
    /// In a file's view: the names it doesn't see, with the namespaces that would show them.
    pub elsewhere: HashMap<String, Vec<String>>,
    /// An enum that says it may get another case: `[MayGrow]`.
    pub grows: bool,
}

impl Apart {
    /// How a message says a member's name, whatever name it is stored by.
    pub fn shown(name: &str) -> &str {
        name.split_once(" <").map_or(name, |(plain, _)| plain)
    }

    /// The name that a package's addition is stored by.
    pub fn stored(name: &str, root: &str) -> String {
        format!("{name} <{root}>")
    }
}

/// Which member a name means, to a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Meant<'a> {
    /// The type's own.
    Own,
    /// What a package added. `true` if the type has one of its own by that name too.
    Added(&'a Added, bool),
    /// It could be any of these, and with `true` the type's own.
    Unclear(Vec<&'a Added>, bool),
    /// None that the file sees.
    Nothing,
}

impl TypeDef {
    fn has(&self, name: &str) -> bool {
        self.method(name).is_some()
            || self.property(name).is_some()
            || self.field(name).is_some()
            || self.case(name).is_some()
    }

    /// What `name`, after a value of this type or after the type, means to a file with the
    /// sight `s`. `of` is the type, where it is one no declaration makes (`string`).
    ///
    /// What the file's own package added comes first, as what a program adds comes before the
    /// library's (decision 0141). Then the type's own, but for a member that the library gained
    /// later. Then what the file opens, if that is one.
    pub fn meant(&self, name: &str, s: &Sight, of: Option<&Ty>) -> Meant<'_> {
        let added = self.apart.added.get(name).map_or(&[][..], Vec::as_slice);
        let had = self.has(name) || of.is_some_and(|t| stdlib::has_member(t, name));
        // One that isn't `public` is nothing to another package, which can have its own.
        let kept = self.apart.inside.contains_key(name) || self.private_members.contains_key(name);
        if let Some(a) = added.iter().find(|a| a.package == s.package) {
            return Meant::Added(a, had);
        }
        let opened = |a: &&Added| a.public && s.opened.contains(&a.namespace);
        let opened: Vec<&Added> = added.iter().filter(opened).collect();
        let library_s = of.is_some() || self.is_the_librarys();
        let ty = of.map_or_else(|| self.name.clone(), Ty::to_string);
        match opened.as_slice() {
            [] if !had => Meant::Nothing,
            [] => Meant::Own,
            _ if had && library_s && !later(&ty, name) => Meant::Own,
            [one] if !had || library_s || kept => Meant::Added(one, had),
            _ => Meant::Unclear(opened, had && !library_s && !kept),
        }
    }

    /// Whether `name` could mean two things to a file with the sight `s`, and the namespaces
    /// and packages that have it.
    fn unclear(&self, meant: &Meant, names: &Names) -> Option<Vec<String>> {
        let Meant::Unclear(all, own) = meant else {
            return None;
        };
        let mut list: Vec<String> = all.iter().map(|a| a.namespace.clone()).collect();
        if *own {
            let of = names.package(self.span);
            list.insert(0, names.package_name(of).to_string());
        }
        Some(list)
    }

    /// This type as a file with the sight `s` sees it.
    fn seen_from(&mut self, s: &Sight, names: &Names, of: Option<&Ty>) {
        let mut every: Vec<&String> = self.apart.added.keys().collect();
        every.sort();
        let mut seen: Vec<(String, Option<(String, bool)>)> = Vec::new();
        let mut unclear = HashMap::new();
        let mut elsewhere: HashMap<String, Vec<String>> = HashMap::new();
        for name in every {
            let meant = self.meant(name, s, of);
            if let Some(list) = self.unclear(&meant, names) {
                unclear.insert(name.clone(), list);
            }
            let one = match &meant {
                Meant::Added(a, had) => Some((a.stored.clone(), *had)),
                // The file has an error at each use of it, and what follows from the first
                // isn't another.
                Meant::Unclear(all, own) => all.first().map(|a| (a.stored.clone(), *own)),
                Meant::Own | Meant::Nothing => None,
            };
            if meant == Meant::Nothing {
                let shown = (self.apart.added[name].iter())
                    .filter(|a| a.public && names.reaches(s.package, a.package))
                    .map(|a| a.namespace.clone());
                let shown: Vec<String> = shown.collect();
                if !shown.is_empty() {
                    elsewhere.insert(name.clone(), shown);
                }
            }
            seen.push((name.clone(), one));
        }
        let Apart {
            added,
            mut inside,
            by,
            ..
        } = std::mem::take(&mut self.apart);
        let mut private = std::mem::take(&mut self.private_members);
        // What the file doesn't see goes, and what it sees gets the name it writes.
        const GONE: &str = "\u{0}";
        for (name, one) in seen {
            let mut rename = |from: &str, to: &str| {
                for m in self.methods.iter_mut().filter(|m| m.name == from) {
                    m.name = to.to_string();
                }
                for (p, _) in self.properties.iter_mut().filter(|(p, _)| p == from) {
                    *p = to.to_string();
                }
                for at in [&mut private, &mut inside] {
                    if let Some(span) = at.remove(from) {
                        at.insert(to.to_string(), span);
                    }
                }
            };
            let took = one.as_ref().map(|(stored, _)| stored.as_str());
            for a in added.get(&name).into_iter().flatten() {
                if Some(a.stored.as_str()) != took {
                    rename(&a.stored, GONE);
                }
            }
            if let Some((stored, had)) = &one {
                rename(&name, &std_ns::unsaid(&name));
                rename(stored, &name);
                if *had {
                    self.own.insert(name.clone());
                }
            }
        }
        self.methods.retain(|m| m.name != GONE);
        self.properties.retain(|(p, _)| p != GONE);
        for (name, at) in inside {
            if names.package(at) != s.package && name != GONE {
                private.entry(name).or_insert(at);
            }
        }
        private.remove(GONE);
        self.private_members = private;
        self.apart.unopened = (by.iter())
            .filter(|(_, at)| !names.opens(s, *at))
            .filter_map(|(i, _)| match i {
                Ty::Named(n, _) => Some(n.clone()),
                _ => None,
            })
            .collect();
        self.apart.by = by;
        self.apart.unclear = unclear;
        self.apart.elsewhere = elsewhere;
        self.places = Default::default();
    }

    /// Whether a file with the sight `s` sees this type as another might not.
    fn differs(&self, s: &Sight, names: &Names) -> bool {
        let a = &self.apart;
        !a.added.is_empty()
            || !a.by.is_empty()
            || a.inside.values().any(|at| names.package(*at) != s.package)
    }
}

impl Symbols {
    /// The members that `def` gets from the defaults of two interfaces that a file sees, each
    /// with those: two packages made it one of theirs.
    fn given_twice(&self, def: &TypeDef) -> HashMap<String, Vec<String>> {
        let mut given: HashMap<String, Vec<String>> = HashMap::new();
        for i in def.seen_interfaces() {
            let Ty::Named(n, _) = i else { continue };
            let Some(theirs) = self.types.get(n) else {
                continue;
            };
            let methods = theirs.methods.iter().filter(|m| m.has_body && !m.is_static);
            let names = methods.map(|m| &m.name);
            for name in names.chain(theirs.properties.iter().map(|(n, _)| n)) {
                if !def.has(name) {
                    given.entry(name.clone()).or_default().push(i.to_string());
                }
            }
        }
        given.retain(|_, all| all.len() > 1);
        given
    }

    /// The program's symbols as a file with the sight `s` sees them.
    pub fn seen_from(&self, s: &Sight, names: &Names) -> Symbols {
        let mut out = self.clone();
        for def in out.types.values_mut().filter(|d| d.differs(s, names)) {
            Arc::make_mut(def).seen_from(s, names, None);
        }
        let made: Vec<&String> = (self.types.iter())
            .filter(|(_, d)| d.apart.by.len() > 1)
            .map(|(name, _)| name)
            .collect();
        for name in made {
            let twice = out.given_twice(&out.types[name]);
            if let Some(def) = out.types.get_mut(name).filter(|_| !twice.is_empty()) {
                Arc::make_mut(def).apart.unclear.extend(twice);
            }
        }
        for (t, def) in &mut out.std_ext {
            let t = t.clone();
            def.seen_from(s, names, Some(&t));
        }
        // A type that only others added to has nothing added, for this file.
        let std_ext = &out.std_ext;
        let some = |i: &usize| {
            let d: &TypeDef = &std_ext[*i].1;
            !(d.methods.is_empty() && d.properties.is_empty() && d.implements.is_empty())
                || !d.apart.elsewhere.is_empty()
        };
        out.std_ext_of.retain(|_, i| some(i));
        out.std_ext_named.retain(|_, i| some(i));
        out
    }
}

/// Moves what `block`, one `extend` block's members on their own, holds into `def`, each
/// stored by a name that says which package added it. `items` are the block's.
pub fn keep_apart(def: &mut TypeDef, block: &TypeDef, items: &[Item], names: &Names) {
    for item in items {
        let id = match &item.kind {
            ItemKind::Function(f) => &f.name,
            ItemKind::Property(p) => &p.name,
            _ => continue,
        };
        let package = names.package(id.span);
        let stored = Apart::stored(&id.name, names.root_of(package));
        let method = (block.method(&id.name)).filter(|m| m.span == id.span);
        match (&item.kind, method, block.property(&id.name)) {
            (ItemKind::Function(_), Some(m), _) => def.methods.push(FnSig {
                name: stored.clone(),
                ..m.clone()
            }),
            (ItemKind::Property(_), _, Some((_, ty))) => {
                def.properties.push((stored.clone(), ty.clone()))
            }
            // The second of two by one name, which was said.
            _ => continue,
        }
        for (from, to) in [
            (&block.private_members, &mut def.private_members),
            (&block.apart.inside, &mut def.apart.inside),
        ] {
            if let Some(at) = from.get(&id.name) {
                to.insert(stored.clone(), *at);
            }
        }
        let all = def.apart.added.entry(id.name.clone()).or_default();
        all.push(Added {
            package,
            namespace: names.namespace(id.span).to_string(),
            public: item.public,
            stored,
            span: id.span,
        });
    }
}
