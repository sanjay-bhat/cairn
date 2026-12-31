//! What a package offers whoever uses it, and what a change to that asks of its next version
//! (decision 0148). It is read from what is declared `public`, without checking anything:
//! two versions are compared, and the older may have been written for another Cairn.
//!
//! An offer is a list of facts, each a line that people read. One that went or changed breaks
//! somebody. One that came doesn't, but for a few that the ones who are there already have to
//! do something about: a case of an enum that was complete, or a method that every type which
//! is an interface now has to have.

use crate::likeness::{likenesses, Likeness, Made};
use crate::lock::Version;
use crate::manifest;
use crate::project::{constant_name, literal_kind, Names};
use crate::syntax::ast::*;
use crate::syntax::outline::type_str;
use std::collections::{BTreeMap, HashMap};

/// What a change is to the ones who use the package, the least of it first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    /// Nothing that is offered changed.
    Fix,
    Adds,
    Breaks,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Fact {
    line: String,
    /// The line as it is compared: what changes nothing for anybody is written in one way.
    is: String,
    came: Change,
    gone: Change,
    /// The type it is news of. Where that is new itself, nobody has done anything about it yet.
    of: Option<String>,
}

/// What builds as it did where it changes, and may still matter.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Note {
    /// A constant: its name, and how its value is written.
    Constant(String, String),
    /// How a line on it begins, and what it is: an argument left out, a field's name in JSON.
    Is(String, String),
    /// An enum, and its cases as they come.
    Order(String, Vec<String>),
    /// A method that an interface has with a body: the interface in full, and the line.
    Given(String, String),
}

/// Each fact by what it is about. Of a class with two constructors there are two about one.
/// Beside them the notes, each by what it is of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer(BTreeMap<String, Vec<Fact>>, BTreeMap<String, Note>);

impl Offer {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn constants(&self) -> impl Iterator<Item = &str> {
        self.1.values().filter_map(|n| match n {
            Note::Constant(name, _) => Some(name.as_str()),
            _ => None,
        })
    }
}

/// What changed from one version of a package to the next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    pub change: Change,
    /// What breaks somebody, each a line to read, and what came.
    pub breaks: Vec<String>,
    pub adds: Vec<String>,
    /// What builds as it did and may still matter: a constant that is something else now.
    pub notes: Vec<String>,
}

/// The least version that says what `change` is, after `old`. Before 1.0 the second number is
/// what the first is later.
pub fn least(old: Version, change: Change) -> Version {
    let Version(major, minor, patch) = old;
    match (change, major) {
        (Change::Breaks, 0) => Version(0, minor + 1, 0),
        (Change::Breaks, _) => Version(major + 1, 0, 0),
        (Change::Adds, 1..) => Version(major, minor + 1, 0),
        _ => Version(major, minor, patch + 1),
    }
}

pub fn difference(old: &Offer, new: &Offer) -> Difference {
    let (mut breaks, mut adds) = (Vec::new(), Vec::new());
    let none = Vec::new();
    let mut about: Vec<&String> = old.0.keys().chain(new.0.keys()).collect();
    about.sort();
    about.dedup();
    for name in about {
        let was = old.0.get(name).unwrap_or(&none);
        let is = new.0.get(name).unwrap_or(&none);
        let gone: Vec<&Fact> = (was.iter())
            .filter(|f| !is.iter().any(|g| g.is == f.is))
            .collect();
        let came: Vec<&Fact> = (is.iter())
            .filter(|f| !was.iter().any(|g| g.is == f.is))
            .collect();
        // One that is another now is one piece of news.
        if let ([a], [b]) = (gone.as_slice(), came.as_slice()) {
            breaks.push(format!("{} is now {}", a.line, b.line));
            continue;
        }
        let there = |of: &Option<String>, offer: &Offer| {
            (of.as_ref()).is_none_or(|name| offer.0.contains_key(name))
        };
        for f in gone {
            // What was of a type that went is said of the type.
            if !there(&f.of, new) {
                continue;
            }
            match f.gone {
                Change::Breaks => breaks.push(format!("{} is gone", f.line)),
                _ => adds.push(format!("{} no longer", f.line)),
            }
        }
        for f in came {
            if !there(&f.of, old) {
                continue;
            }
            match f.came {
                Change::Breaks => breaks.push(format!("{} is new", f.line)),
                _ => adds.push(f.line.clone()),
            }
        }
    }
    let notes = (new.1.iter()).filter_map(|(about, is)| note(old, about, is));
    let notes = notes.collect();
    let change = match (breaks.is_empty(), adds.is_empty()) {
        (false, _) => Change::Breaks,
        (true, false) => Change::Adds,
        (true, true) => Change::Fix,
    };
    Difference {
        change,
        breaks,
        adds,
        notes,
    }
}

/// What is said of a note that isn't what it was in `old`.
fn note(old: &Offer, about: &str, is: &Note) -> Option<String> {
    match (old.1.get(about), is) {
        (None, Note::Given(of, line)) => old.0.contains_key(of).then(|| line.clone()),
        (Some(Note::Constant(_, was)), Note::Constant(name, is)) if was != is => {
            Some(now(&format!("`{name}`"), is, was))
        }
        (Some(Note::Is(_, was)), Note::Is(of, is)) if was != is => Some(now(of, is, was)),
        (Some(Note::Order(_, was)), Note::Order(name, is)) => {
            let both = |all: &[String], other: &[String]| -> Vec<String> {
                let there = all.iter().filter(|c| other.contains(c));
                there.cloned().collect()
            };
            (both(was, is) != both(is, was)).then(|| {
                format!(
                    "the cases of `{name}` are in another order now, which `<` and sorting go by"
                )
            })
        }
        _ => None,
    }
}

fn now(of: &str, is: &str, was: &str) -> String {
    match was.len().max(is.len()) <= 40 {
        true => format!("{of} is {is} now, and was {was}"),
        false => format!("{of} is something else now"),
    }
}

/// What the package in `text`, its `cairn.toml`, offers with `sources`: each file's path from
/// the package's folder, and what is in it. The error is for people.
pub fn offer(text: &str, sources: &[(String, String)]) -> Result<Offer, String> {
    let m = manifest::read(text, "cairn.toml").map_err(String::from)?;
    let mut found = Vec::new();
    let mut files = Vec::new();
    let mut codes = Vec::new();
    for (path, code) in sources {
        if path == "src/main.crn" {
            continue;
        }
        let (file, diags) = crate::syntax::parse_file(code);
        if diags.iter().any(|d| d.is_error()) {
            return Err(format!("`{path}` can't be read by this Cairn"));
        }
        let below = path.strip_prefix("src/").unwrap_or(path);
        let folder = below.rsplit_once('/').map_or("", |(folder, _)| folder);
        found.push(manifest::Found {
            path: path.clone(),
            folders: folder
                .split('/')
                .filter(|f| !f.is_empty())
                .map(String::from)
                .collect(),
            folder: folder.to_string(),
            test: false,
        });
        files.push(file);
        codes.push(code.as_str());
    }
    let layout = manifest::layout(&m, found, "cairn.toml").map_err(String::from)?;
    let names = Names::new(&layout, &files.iter().collect::<Vec<_>>());
    let mut out = Reading::default();
    for (k, file) in files.iter().enumerate() {
        let short = names.short_names(k).into_iter();
        out.short = short.map(|(full, short)| (short, full)).collect();
        out.space = layout.members[k].namespace.clone();
        out.code = codes[k];
        let root = names.root();
        let own = |path: &str| path.split('.').next() == root.split('.').next();
        out.opened = (file.decls.iter())
            .filter_map(|d| match d {
                TopDecl::Using(path, _) => Some(path.to_string()),
                _ => None,
            })
            .filter(|path| !own(path) && path.split('.').next() != Some("Std"))
            .collect();
        out.opened.sort();
        file.decls.iter().for_each(|d| out.decl(d));
    }
    out.compared();
    Ok(out.offer)
}

/// A line as people read it, and as it is compared.
type Said = (String, String);

fn same(line: String) -> Said {
    (line.clone(), line)
}

#[derive(Default)]
struct Reading<'a> {
    offer: Offer,
    /// Each type the package declares, and each it offers whose values are compared by what
    /// they hold: its full name and its own.
    made: BTreeMap<String, Made>,
    by_value: Vec<(String, String)>,
    /// The namespaces of other packages that the file opens.
    opened: Vec<String>,
    /// The type parameters in reach, the type's before the function's.
    generic: Vec<String>,
    /// Whether a line is written to be compared and not to be read.
    plain: bool,
    /// The file as it is written.
    code: &'a str,
    /// The file's namespace, and what each short name in it is in full.
    space: String,
    short: HashMap<String, String>,
}

/// The language's own types, which nothing declares.
const OWN: &[&str] = &[
    "List", "Map", "Set", "Option", "Result", "Task", "Stream", "Func", "JsValue",
];

fn is_the_librarys(name: &str) -> bool {
    use crate::check::{std_ns, ty};
    [ty::PRIMITIVE_NAMES, ty::STD_TYPES, OWN]
        .iter()
        .any(|all| all.contains(&name))
        || std_ns::declaring(name).is_some()
}

impl Reading<'_> {
    fn fact(&mut self, about: String, line: Said) {
        self.with(about, line, Change::Adds, Change::Breaks, None);
    }

    fn with(&mut self, about: String, line: Said, came: Change, gone: Change, of: Option<&str>) {
        let of = of.map(str::to_string);
        let (line, is) = line;
        let fact = Fact {
            line,
            is,
            came,
            gone,
            of,
        };
        self.offer.0.entry(about).or_default().push(fact);
    }

    /// `write`'s line, both to be read and to be compared.
    fn said(&mut self, write: impl Fn(&Self) -> String) -> Said {
        let read = write(self);
        self.plain = true;
        let is = write(self);
        self.plain = false;
        (read, is)
    }

    /// Runs `read` with the type parameters `all` in reach beside those that are.
    fn below(&mut self, all: &[GenericParam], read: impl FnOnce(&mut Self)) {
        let before = self.generic.len();
        self.generic.extend(all.iter().map(|g| g.name.name.clone()));
        read(self);
        self.generic.truncate(before);
    }

    /// What a type parameter goes by: whoever gives one gives it by its place.
    fn parameter(&self, name: &str) -> String {
        match self.generic.iter().rposition(|g| g == name) {
            Some(k) if self.plain => format!("#{k}"),
            _ => name.to_string(),
        }
    }

    fn generics(&self, all: &[GenericParam]) -> String {
        let all: Vec<String> = all.iter().map(|g| self.parameter(&g.name.name)).collect();
        match all.is_empty() {
            true => String::new(),
            false => format!("<{}>", all.join(", ")),
        }
    }

    /// A type as it is written, with each name of the package's own in full: what a name means
    /// is the file's business, and changes with its `using` lines.
    fn ty(&self, t: &Type) -> String {
        type_str(&self.full(t))
    }

    fn full(&self, t: &Type) -> Type {
        let mut t = t.clone();
        self.fill(&mut t);
        t
    }

    fn fill(&self, t: &mut Type) {
        match &mut t.kind {
            TypeKind::Named { path, args, uses } => {
                args.iter_mut().for_each(|a| self.fill(a));
                uses.sort_by(|a, b| a.name.cmp(&b.name));
                let name = path.to_string();
                if self.plain && name == "Option" && args.len() == 1 {
                    let inner = args.remove(0);
                    t.kind = TypeKind::Optional(Box::new(inner));
                    return;
                }
                let full = match self.short.get(&name) {
                    _ if self.generic.contains(&name) => self.parameter(&name),
                    Some(full) => full.clone(),
                    // The library's, whether it is written in full or not.
                    None if self.plain && name.starts_with("Std.") => {
                        let last = path.segments.pop().into_iter();
                        path.segments = last.collect();
                        return;
                    }
                    None if name.contains('.') || is_the_librarys(&name) => return,
                    // Another package's, which a namespace that the file opens has.
                    None => match self.opened.as_slice() {
                        [] => return,
                        [one] => format!("{one}.{name}"),
                        all => format!("{name} (of {})", all.join(" or ")),
                    },
                };
                let span = path.segments[0].span;
                let part = |name: &str| Ident {
                    name: name.to_string(),
                    span,
                };
                path.segments = match full.contains(' ') {
                    true => vec![part(&full)],
                    false => full.split('.').map(part).collect(),
                };
            }
            TypeKind::Tuple(all) => all.iter_mut().for_each(|a| self.fill(a)),
            TypeKind::Optional(inner) => self.fill(inner),
            TypeKind::Unknown => {}
        }
    }

    /// The names count: an argument can be given by its own.
    fn params(&self, all: &[Param]) -> String {
        let one = |p: &Param| {
            let default = if p.default.is_some() { " = ..." } else { "" };
            let ty = p.ty.as_ref().map_or(String::new(), |t| self.ty(t) + " ");
            format!("{ty}{}{default}", p.name.name)
        };
        all.iter().map(one).collect::<Vec<_>>().join(", ")
    }

    /// What is written at `at`, with one space where there are any.
    fn written(&self, at: crate::diag::Span) -> Option<String> {
        let text = self.code.get(at.start as usize..at.end as usize)?;
        Some(text.split_whitespace().collect::<Vec<_>>().join(" "))
    }

    /// Notes what each parameter is when it isn't given.
    fn left_out(&mut self, about: &str, of: &str, all: &[Param]) {
        for p in all {
            let Some(is) = (p.default.as_ref()).and_then(|e| self.written(e.span)) else {
                continue;
            };
            let name = &p.name.name;
            let note = Note::Is(format!("left out, `{name}` of `{of}`"), is);
            self.offer.1.insert(format!("{about}({name})"), note);
        }
    }

    /// Notes what `name`, a field or a case of `of`, is called in JSON.
    fn in_json(&mut self, about: &str, of: &str, name: &str, attrs: &[Attribute]) {
        let given = attrs.iter().find(|a| a.path.to_string() == "Name");
        let given = given.and_then(|a| a.args.first());
        let is = given.and_then(|a| self.written(a.value.span));
        let is = is.unwrap_or_else(|| format!("\"{}\"", crate::check::symbols::camel(name)));
        let note = Note::Is(format!("in JSON, `{name}` of `{of}`"), is);
        self.offer.1.insert(format!("{about}.{name} JSON"), note);
    }

    fn signature(&self, item: &Item, f: &FnDecl) -> String {
        let mut uses: Vec<&str> = f.uses.iter().map(|u| u.name.as_str()).collect();
        uses.sort();
        let uses = match uses.is_empty() {
            true => String::new(),
            false => format!(" uses {}", uses.join(", ")),
        };
        let bounds = |w: &WhereClause| {
            let mut all: Vec<String> = w.bounds.iter().map(|b| self.ty(b)).collect();
            if self.plain {
                all.sort();
            }
            let name = self.parameter(&w.param.name);
            format!(" where {name} : {}", all.join(", "))
        };
        let mut wheres: Vec<String> = f.where_clauses.iter().map(bounds).collect();
        if self.plain {
            wheres.sort();
        }
        format!(
            "{}{}{} {}{}({}){uses}{}",
            if item.is_static { "static " } else { "" },
            if f.is_async { "async " } else { "" },
            self.ty(&f.ret),
            f.name.name,
            self.generics(&f.generics),
            self.params(&f.params),
            wheres.concat()
        )
    }

    /// What values can be compared by, of each type that is offered.
    fn compared(&mut self) {
        let all = likenesses(&self.made);
        for (full, name) in std::mem::take(&mut self.by_value) {
            let is = all.get(&full).copied().unwrap_or(Likeness::Key);
            for (least, line) in [
                (Likeness::Compared, format!("`==` between two `{name}`s")),
                (Likeness::Key, format!("`{name}` as a key of a `Map`")),
            ] {
                if is >= least {
                    let about = format!("{full} {least:?}");
                    let (adds, breaks) = (Change::Adds, Change::Breaks);
                    self.with(about, same(line), adds, breaks, Some(&full));
                }
            }
        }
    }

    fn decl(&mut self, d: &TopDecl) {
        match d {
            TopDecl::Item(item) => self.item(item),
            TopDecl::Capability(c) if c.public => {
                let line = format!("`capability {} : {}`", c.name.name, c.parent.name);
                self.fact(c.name.name.clone(), same(line));
            }
            TopDecl::Stmt(stmt) => {
                let StmtKind::Let {
                    public: true,
                    ty,
                    init,
                    ..
                } = &stmt.kind
                else {
                    return;
                };
                let Some((name, false)) = constant_name(stmt) else {
                    return;
                };
                let of = match (ty, init.as_ref().and_then(literal_kind)) {
                    (Some(t), _) => self.ty(t),
                    (None, kind) => kind.unwrap_or("_").to_string(),
                };
                let full = format!("{}.{}", self.space, name.name);
                if let Some(value) = init.as_ref().and_then(|e| self.written(e.span)) {
                    let note = Note::Constant(name.name.clone(), value);
                    self.offer.1.insert(full.clone(), note);
                }
                self.fact(full, same(format!("`let {}: {of}`", name.name)));
            }
            _ => {}
        }
    }

    /// The type parameters of what an `extend` block adds to: `T` of `extend List<T>`.
    fn of_target(&self, target: &Type) -> Vec<GenericParam> {
        let TypeKind::Named { args, .. } = &target.kind else {
            return Vec::new();
        };
        let named = args.iter().filter_map(|a| match &a.kind {
            TypeKind::Named { path, args, .. } if args.is_empty() => path.segments.first(),
            _ => None,
        });
        let free = |id: &&Ident| {
            let letter = id.name.len() == 1 || self.opened.is_empty();
            letter && !self.short.contains_key(&id.name) && !is_the_librarys(&id.name)
        };
        let named = named.filter(free).cloned();
        named.map(|name| GenericParam { name }).collect()
    }

    fn extend(&mut self, x: &ExtendDecl) {
        // The package's own type has it wherever it is written. Somebody else's has it where
        // a file opens this namespace.
        let (target, plain) = self.said(|s| s.ty(&x.target));
        let own = match &x.target.kind {
            TypeKind::Named { path, .. } => self.short.contains_key(&path.to_string()),
            _ => false,
        };
        let whose = match own {
            true => target.split('<').next().unwrap_or(&target).to_string(),
            false => format!("{}: {plain}", self.space),
        };
        // Both versions may write a parameter in their own way, and are compared by this.
        let shown = (target, plain);
        self.implements(&whose, &shown, &x.implements);
        for m in x.members.iter().filter(|m| m.public) {
            self.member(&whose, &shown, m, None);
        }
    }

    /// What a type is made of, offered or not: one that is offered may hold it.
    fn declared(&mut self, item: &Item) {
        let params = |all: &[Param]| -> Vec<Type> {
            let types = all.iter().filter_map(|p| p.ty.as_ref());
            types.map(|t| self.full(t)).collect()
        };
        let (name, made) = match &item.kind {
            ItemKind::Record(r) => (&r.name, Made::Of(params(&r.params))),
            ItemKind::Enum(e) => {
                let all = e.cases.iter().flat_map(|c| c.params.iter());
                (&e.name, Made::Of(all.flat_map(|p| params(p)).collect()))
            }
            ItemKind::Class(c) if c.is_extern => (&c.name, Made::Is(Likeness::Not)),
            ItemKind::Class(c) => (&c.name, Made::Is(Likeness::Compared)),
            ItemKind::Interface(i) => (&i.name, Made::Is(Likeness::Not)),
            _ => return,
        };
        let full = format!("{}.{}", self.space, name.name);
        let value = matches!(made, Made::Of(_));
        if value && item.public && !item.private {
            self.by_value.push((full.clone(), name.name.clone()));
        }
        self.made.insert(full, made);
    }

    fn item(&mut self, item: &Item) {
        if let ItemKind::Extend(x) = &item.kind {
            if !item.private {
                let generics = self.of_target(&x.target);
                self.below(&generics, |s| s.extend(x));
            }
            return;
        }
        self.declared(item);
        if !item.public || item.private {
            return;
        }
        let generics = match &item.kind {
            ItemKind::Record(r) => &r.generics,
            ItemKind::Class(c) => &c.generics,
            ItemKind::Enum(e) => &e.generics,
            ItemKind::Interface(i) => &i.generics,
            ItemKind::Function(f) | ItemKind::Extern(f) => &f.generics,
            _ => return,
        };
        self.below(generics, |s| s.offered(item));
    }

    fn offered(&mut self, item: &Item) {
        let opaque = if item.opaque { "opaque " } else { "" };
        let (name, params, implements, members) = match &item.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => {
                let full = format!("{}.{}", self.space, f.name.name);
                if item.attrs.iter().any(|a| a.path.to_string() == "Tool") {
                    let line = format!("`{}` as a tool", f.name.name);
                    self.fact(format!("{full} [Tool]"), same(line));
                }
                self.left_out(&full, &f.name.name, &f.params);
                let line = self.said(|s| format!("`{}`", s.signature(item, f)));
                return self.fact(full, line);
            }
            ItemKind::Record(r) => {
                let head = self.said(|s| {
                    let made_of = match item.opaque {
                        true => String::new(),
                        false => format!("({})", s.params(&r.params)),
                    };
                    let generics = s.generics(&r.generics);
                    format!("`{opaque}record {}{generics}{made_of}`", r.name.name)
                });
                (&r.name, head, &r.implements, &r.members)
            }
            ItemKind::Class(c) => {
                let head = self.said(|s| {
                    let kind = if c.is_extern { "extern " } else { "" };
                    let generics = s.generics(&c.generics);
                    format!("`{kind}{opaque}class {}{generics}`", c.name.name)
                });
                (&c.name, head, &c.implements, &c.members)
            }
            ItemKind::Enum(e) => {
                let head = self
                    .said(|s| format!("`{opaque}enum {}{}`", e.name.name, s.generics(&e.generics)));
                (&e.name, head, &e.implements, &e.members)
            }
            ItemKind::Interface(i) => return self.interface(i),
            _ => return,
        };
        let full = format!("{}.{}", self.space, name.name);
        let shown = same(full.clone());
        self.fact(full.clone(), params);
        self.implements(&full, &shown, implements);
        match &item.kind {
            ItemKind::Enum(e) if !item.opaque => self.cases(e, &full, item),
            ItemKind::Record(r) if !item.opaque => {
                self.left_out(&full, &r.name.name, &r.params);
                for p in &r.params {
                    self.in_json(&full, &r.name.name, &p.name.name, &p.attrs);
                }
            }
            // One that says nothing of how it is made is made with nothing.
            ItemKind::Class(c) if !item.opaque && !c.is_extern => {
                let makes = |m: &Item| matches!(m.kind, ItemKind::Constructor(_));
                if !c.members.iter().any(makes) {
                    let line = same(format!("`new {}()` of `{full}`", name.name));
                    let about = format!("{full}.{}", name.name);
                    self.with(about, line, Change::Adds, Change::Breaks, Some(&full));
                }
            }
            _ => {}
        }
        for m in members.iter().filter(|m| m.public && !m.private) {
            if item.opaque && matches!(m.kind, ItemKind::Field(_) | ItemKind::Constructor(_)) {
                continue;
            }
            self.member(&full, &shown, m, Some(&full));
        }
    }

    fn cases(&mut self, e: &EnumDecl, full: &str, item: &Item) {
        let name = &e.name.name;
        let grows = item.attrs.iter().any(|a| a.path.to_string() == "MayGrow");
        if grows {
            let line = same(format!("`[MayGrow]` on `{name}`"));
            let about = format!("{full} [MayGrow]");
            self.with(about, line, Change::Breaks, Change::Adds, Some(full));
        }
        let order = e.cases.iter().map(|c| c.name.name.clone()).collect();
        let order = Note::Order(name.clone(), order);
        self.offer.1.insert(format!("{full} order"), order);
        for c in &e.cases {
            let case = &c.name.name;
            let line = self.said(|s| {
                let with = c.params.as_ref();
                let with = with.map_or(String::new(), |p| format!("({})", s.params(p)));
                format!("`{name}.{case}{with}`")
            });
            self.in_json(full, name, case, &c.attrs);
            let of = format!("{name}.{case}");
            for p in c.params.iter().flatten() {
                self.in_json(&format!("{full}.{case}"), &of, &p.name.name, &p.attrs);
            }
            let came = if grows { Change::Adds } else { Change::Breaks };
            let about = format!("{full}.{case}");
            self.with(about, line, came, Change::Breaks, Some(full));
        }
    }

    fn interface(&mut self, i: &InterfaceDecl) {
        let name = &i.name.name;
        let full = format!("{}.{name}", self.space);
        let shown = same(full.clone());
        let line = self.said(|s| format!("`interface {name}{}`", s.generics(&i.generics)));
        self.fact(full.clone(), line);
        for m in i.members.iter().filter(|m| !m.private) {
            self.member(&full, &shown, m, Some(&full));
            let (one, written) = match &m.kind {
                ItemKind::Function(f) => (&f.name.name, f.body.is_none()),
                ItemKind::Property(p) => (&p.name.name, false),
                _ => continue,
            };
            // What every type that is one has to have.
            if written {
                let line = same(format!("`{one}`, which every `{name}` has to have,"));
                let about = format!("{full}.{one} !");
                self.with(about, line, Change::Breaks, Change::Adds, Some(&full));
            }
            let line = format!("every `{name}` has `{one}` now, and one that has another by that name no longer builds");
            let note = Note::Given(full.clone(), line);
            self.offer.1.insert(format!("{full}.{one} given"), note);
        }
    }

    fn implements(&mut self, whose: &str, shown: &Said, all: &[Type]) {
        for i in all {
            let (i, is) = self.said(|s| s.ty(i));
            let about = format!("{whose} : {is}");
            let line = (format!("`{}` as a `{i}`", shown.0), about.clone());
            self.fact(about, line);
        }
    }

    fn member(&mut self, whose: &str, shown: &Said, m: &Item, of: Option<&str>) {
        let fixed = if m.is_static { "static " } else { "" };
        let (name, generics) = match &m.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => (&f.name.name, f.generics.as_slice()),
            ItemKind::Field(f) => (&f.name.name, &[][..]),
            ItemKind::Property(p) => (&p.name.name, &[][..]),
            ItemKind::Constructor(c) => (&c.name.name, &[][..]),
            _ => return,
        };
        let about = format!("{whose}.{name}");
        match &m.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => {
                self.left_out(&about, &format!("{}.{name}", shown.0), &f.params);
            }
            ItemKind::Constructor(c) => self.left_out(&about, name, &c.params),
            _ => {}
        }
        let mut line = Said::default();
        self.below(generics, |s| {
            line = s.said(|s| match &m.kind {
                ItemKind::Function(f) | ItemKind::Extern(f) => s.signature(m, f),
                ItemKind::Field(f) => format!("{fixed}{} {name}", s.ty(&f.ty)),
                ItemKind::Property(p) => format!("{fixed}{} {name} => ...", s.ty(&p.ty)),
                ItemKind::Constructor(c) => format!("new {name}({})", s.params(&c.params)),
                _ => String::new(),
            });
        });
        let of_it = |line: &str, of: &str| format!("`{line}` of `{of}`");
        let line = (of_it(&line.0, &shown.0), of_it(&line.1, &shown.1));
        self.with(about, line, Change::Adds, Change::Breaks, of);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOML: &str = "[package]\nname = \"shop\"\nversion = \"1.0.0\"\n";

    fn of(files: &[(&str, &str)]) -> Offer {
        let files: Vec<_> = (files.iter())
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect();
        offer(TOML, &files).unwrap()
    }

    fn change(old: &str, new: &str) -> Difference {
        difference(&of(&[("src/a.crn", old)]), &of(&[("src/a.crn", new)]))
    }

    #[test]
    fn what_a_change_asks_of_the_version() {
        use Change::*;
        let enums = |attr: &str, cases: &str| format!("{attr}public enum Kind {{ {cases} }}\n");
        let face = |more: &str| format!("public interface IShow {{ string Show(); {more} }}\n");
        let on = |word: &str, more: &str| format!("public {word} P(int X) {{ {more} }}\n");
        let f = "public int F(int a) => a;\n".to_string();
        let grow = "[MayGrow]\n";
        for (old, new, wanted, said) in [
            // Nothing that anybody outside sees.
            (
                f.clone(),
                "/// Better.\npublic int F(int a) { return a * 2; }\nint G() => 1;\n".into(),
                Fix,
                "",
            ),
            (
                f.clone(),
                format!("{f}public int G() => 1;\n"),
                Adds,
                "`int G()`",
            ),
            (
                format!("{f}public int G() => 1;\n"),
                f.clone(),
                Breaks,
                "`int G()` is gone",
            ),
            (
                f.clone(),
                "int F(int a) => a;\n".into(),
                Breaks,
                "`int F(int a)` is gone",
            ),
            // An argument may be given by its name, and a function that uses more has to be
            // declared by everybody who calls it.
            (
                f.clone(),
                "public int F(int b) => b;\n".into(),
                Breaks,
                "`int F(int a)` is now `int F(int b)`",
            ),
            (
                f.clone(),
                "public int F(int a) uses Net => a;\n".into(),
                Breaks,
                "is now `int F(int a) uses Net`",
            ),
            (
                f.clone(),
                "public int F(int a, int b = 1) => a;\n".into(),
                Breaks,
                "`int F(int a, int b = ...)`",
            ),
            (
                "public int F() uses Net, Clock => 1;\n".into(),
                "public int F() uses Clock, Net => 1;\n".into(),
                Fix,
                "",
            ),
            // Whoever matches on every case has to add one, unless they were told.
            (enums("", "A"), enums("", "A, B"), Breaks, "`Kind.B` is new"),
            (
                enums(grow, "A"),
                enums(grow, "A, B(int N)"),
                Adds,
                "`Kind.B(int N)`",
            ),
            (
                enums(grow, "A"),
                enums(grow, "B"),
                Breaks,
                "`Kind.A` is gone",
            ),
            (
                enums("", "A"),
                enums(grow, "A"),
                Breaks,
                "`[MayGrow]` on `Kind` is new",
            ),
            (
                enums(grow, "A"),
                enums("", "A"),
                Adds,
                "`[MayGrow]` on `Kind` no longer",
            ),
            // A method that everybody who is one now has to have.
            (
                face(""),
                face("int N();"),
                Breaks,
                "`N`, which every `IShow` has to have, is new",
            ),
            (
                face(""),
                face("int N() => 1;"),
                Adds,
                "`int N()` of `Shop.IShow`",
            ),
            (
                face("int N();"),
                face("int N() => 1;"),
                Adds,
                "has to have, no longer",
            ),
            (
                face("int N() => 1;"),
                face("int N();"),
                Breaks,
                "has to have, is new",
            ),
            (
                f.clone(),
                format!("{f}{}{}", face(""), enums("", "A")),
                Adds,
                "`interface IShow`",
            ),
            // A type.
            (
                on("record", ""),
                on("record", "public int Two() => 2;"),
                Adds,
                "`int Two()` of `Shop.P`",
            ),
            (on("record", "int Two() => 2;"), on("record", ""), Fix, ""),
            (
                on("record", ""),
                "public record P(int X, int Y);\n".into(),
                Breaks,
                "is now `record P(int X, int Y)`",
            ),
            (
                on("opaque record", ""),
                "public opaque record P(string Z);\n".into(),
                Fix,
                "",
            ),
            (
                format!("{}{}", face(""), on("record", "")),
                format!(
                    "{}{}extend P : IShow {{ public string Show() => \"p\"; }}\n",
                    face(""),
                    on("record", "")
                ),
                Adds,
                "`Shop.P` as a `Shop.IShow`",
            ),
            // It is one type's method, wherever it is written.
            (
                on("record", "public int Two() => 2;"),
                format!(
                    "{}extend P {{ public int Two() => 2; }}\n",
                    on("record", "")
                ),
                Fix,
                "",
            ),
            (
                "extend string { public string Slug() => this; }\n".into(),
                "extend string { public string Slug() => this; public int N() => 1; }\n".into(),
                Adds,
                "`int N()` of `string`",
            ),
            (
                "public let Most = 10;\n".into(),
                "public let Most = 20;\n".into(),
                Fix,
                "",
            ),
            (
                "public let Most = 10;\n".into(),
                "public let Most = \"20\";\n".into(),
                Breaks,
                "`let Most: int` is now `let Most: string`",
            ),
            (
                "public capability Shop.Read : Net;\n".into(),
                "public capability Shop.Read : Fs;\n".into(),
                Breaks,
                "is now `capability Shop.Read : Fs`",
            ),
            ("capability Shop.Read : Net;\n".into(), "\n".into(), Fix, ""),
            // What it holds is nobody's business, but for what that lets its users do.
            (
                on("opaque record", ""),
                "public opaque record P(Func<int, int> F);\n".into(),
                Breaks,
                "`P` as a key of a `Map` is gone",
            ),
            (
                on("opaque record", ""),
                "public opaque record P(List<int> X);\n".into(),
                Breaks,
                "`P` as a key of a `Map` is gone",
            ),
            (
                "public opaque record P(In I);\nrecord In(int X, In? I);\n".into(),
                "public opaque record P(In I);\nrecord In(Task<int> X, In? I);\n".into(),
                Breaks,
                "`==` between two `P`s is gone",
            ),
            (
                "public opaque record P(List<int> X);\n".into(),
                on("opaque record", ""),
                Adds,
                "`P` as a key of a `Map`",
            ),
            // One without a constructor is made with nothing.
            (
                "public class C { int n = 1; }\n".into(),
                "public class C { int n = 1; public C() { } }\n".into(),
                Fix,
                "",
            ),
            (
                "public class C { int n = 1; }\n".into(),
                "public class C { int n; public C(int a) { n = a; } }\n".into(),
                Breaks,
                "`new C()` of `Shop.C` is now `new C(int a)` of `Shop.C`",
            ),
            (
                "public class C { int n = 1; }\n".into(),
                "public class C { int n; C(int a) { n = a; } }\n".into(),
                Breaks,
                "`new C()` of `Shop.C` is gone",
            ),
            // The same, written in another way.
            (
                "public T F<T, K>(T a, Option<K> b) where T : Hashable, Comparable<T> where K : Hashable => a;\n".into(),
                "public A F<A, B>(A a, B? b) where B : Hashable where A : Comparable<A>, Hashable => a;\n".into(),
                Fix,
                "",
            ),
            (
                "public T F<T, K>(T a, K b) => a;\n".into(),
                "public K F<T, K>(T a, K b) => b;\n".into(),
                Breaks,
                "`T F<T, K>(T a, K b)` is now `K F<T, K>(T a, K b)`",
            ),
            (
                "public class Box<T> { public T? One<U>(U u) => None; }\nextend List<T> { public T? Two() => None; }\n".into(),
                "public class Box<A> { public A? One<B>(B u) => None; }\nextend List<A> { public A? Two() => None; }\n".into(),
                Fix,
                "",
            ),
            // A type of another package's is that package's.
            (
                "using Words;\npublic Item F() => Item();\n".into(),
                "using Names;\npublic Item F() => Item();\n".into(),
                Breaks,
                "`Words.Item F()` is now `Names.Item F()`",
            ),
            (
                "using Words;\nusing Std.Json;\npublic Item F(JsonError e) => Item();\n".into(),
                "public Words.Item F(Std.Json.JsonError e) => Words.Item();\n".into(),
                Fix,
                "",
            ),
        ] {
            let got = change(&old, &new);
            let all = [got.breaks.clone(), got.adds.clone()].concat().join("; ");
            assert_eq!(got.change, wanted, "{old}{new}{all}");
            assert!(all.contains(said), "{old}{new}{all}");
        }
    }

    #[test]
    fn a_constant_that_is_something_else_is_said() {
        let of = |value: &str| format!("public let Most: int = {value};\n");
        let got = change(&of("60 * 60"), &of("60  *  30"));
        assert_eq!(got.change, Change::Fix);
        assert_eq!(got.notes, ["`Most` is 60 * 30 now, and was 60 * 60"]);
        assert!(change(&of("60 * 60"), &of("60  *  60")).notes.is_empty());
        let long = format!("{}1", "1 + ".repeat(20));
        assert_eq!(
            change(&of("1"), &of(&long)).notes,
            ["`Most` is something else now"]
        );
    }

    #[test]
    fn what_builds_as_it_did_and_does_something_else_is_said() {
        let face = "public interface I { int M(); }\n";
        for (old, new, change_is, said) in [
            (
                "public int F(int a = 1, int b = 2) => a;\n",
                "public int F(int a = 1, int b = 3) => a;\n",
                Change::Fix,
                "left out, `b` of `F` is 3 now, and was 2",
            ),
            (
                "public class C { public void Go(bool fast = true) { } }\n",
                "public class C { public void Go(bool fast = false) { } }\n",
                Change::Fix,
                "left out, `fast` of `Shop.C.Go` is false now, and was true",
            ),
            (
                "public record R(int HttpStatus);\n",
                "public record R([Name(\"status\")] int HttpStatus);\n",
                Change::Fix,
                "in JSON, `HttpStatus` of `R` is \"status\" now, and was \"httpStatus\"",
            ),
            (
                "[MayGrow]\npublic enum E { A, B }\n",
                "[MayGrow]\npublic enum E { B, C, A }\n",
                Change::Adds,
                "the cases of `E` are in another order now, which `<` and sorting go by",
            ),
            (
                face,
                "public interface I { int M(); int N() => 1; }\n",
                Change::Adds,
                "every `I` has `N` now, and one that has another by that name no longer builds",
            ),
        ] {
            let got = change(old, new);
            assert_eq!(got.change, change_is, "{old}{new}");
            assert_eq!(got.notes, [said], "{old}{new}");
        }
        assert!(change("\n", face).notes.is_empty());
    }

    #[test]
    fn a_name_is_what_its_file_means_by_it() {
        let a = ("src/a/t.crn", "public record T(int X);\n");
        let b = ("src/b/t.crn", "public record T(int X);\n");
        let using = |space: &str| format!("using Shop.{space};\n\npublic T F(T t) => t;\n");
        let (old, new) = (using("A"), using("B"));
        let full = "public Shop.A.T F(Shop.A.T t) => t;\n";
        let old = of(&[a, b, ("src/f.crn", &old)]);
        assert_eq!(
            difference(&old, &of(&[a, b, ("src/f.crn", full)])).change,
            Change::Fix
        );
        let got = difference(&old, &of(&[a, b, ("src/f.crn", &new)]));
        assert_eq!(
            got.breaks,
            ["`Shop.A.T F(Shop.A.T t)` is now `Shop.B.T F(Shop.B.T t)`"]
        );
        // A type that went is said once, and not each of what it had.
        let got = difference(&old, &of(&[a, ("src/f.crn", full)]));
        assert_eq!(got.breaks, ["`record T(int X)` is gone"]);
    }

    #[test]
    fn the_least_version_that_says_so() {
        use Change::*;
        for (old, change, new) in [
            ("1.2.3", Fix, "1.2.4"),
            ("1.2.3", Adds, "1.3.0"),
            ("1.2.3", Breaks, "2.0.0"),
            ("0.2.3", Fix, "0.2.4"),
            ("0.2.3", Adds, "0.2.4"),
            ("0.2.3", Breaks, "0.3.0"),
        ] {
            assert_eq!(least(Version::read(old).unwrap(), change).to_string(), new);
        }
    }
}
