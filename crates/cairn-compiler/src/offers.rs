//! What a package offers whoever uses it, and what a change to that asks of its next version
//! (decision 0148). It is read from what is declared `public`, without checking anything:
//! two versions are compared, and the older may have been written for another Cairn.
//!
//! An offer is a list of facts, each a line that people read. One that went or changed breaks
//! somebody. One that came doesn't, but for a few that the ones who are there already have to
//! do something about: a case of an enum that was complete, or a method that every type which
//! is an interface now has to have.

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
    came: Change,
    gone: Change,
    /// The type it is news of. Where that is new itself, nobody has done anything about it yet.
    of: Option<String>,
}

/// Each fact by what it is about. Of a class with two constructors there are two about one.
/// Beside them, what each constant is: its full name, its own, and how its value is written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer(
    BTreeMap<String, Vec<Fact>>,
    BTreeMap<String, (String, String)>,
);

impl Offer {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn constants(&self) -> impl Iterator<Item = &str> {
        self.1.values().map(|(name, _)| name.as_str())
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
            .filter(|f| !is.iter().any(|g| g.line == f.line))
            .collect();
        let came: Vec<&Fact> = (is.iter())
            .filter(|f| !was.iter().any(|g| g.line == f.line))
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
    let notes = new.1.iter().filter_map(|(full, (name, is))| {
        let (_, was) = old.1.get(full).filter(|(_, was)| was != is)?;
        Some(match was.len().max(is.len()) <= 40 {
            true => format!("`{name}` is {is} now, and was {was}"),
            false => format!("`{name}` is something else now"),
        })
    });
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
        file.decls.iter().for_each(|d| out.decl(d));
    }
    Ok(out.offer)
}

#[derive(Default)]
struct Reading<'a> {
    offer: Offer,
    /// The file as it is written.
    code: &'a str,
    /// The file's namespace, and what each short name in it is in full.
    space: String,
    short: HashMap<String, String>,
}

impl Reading<'_> {
    fn fact(&mut self, about: String, line: String) {
        self.with(about, line, Change::Adds, Change::Breaks, None);
    }

    fn with(&mut self, about: String, line: String, came: Change, gone: Change, of: Option<&str>) {
        let of = of.map(str::to_string);
        let fact = Fact {
            line,
            came,
            gone,
            of,
        };
        self.offer.0.entry(about).or_default().push(fact);
    }

    /// A type as it is written, with each name of the package's own in full: what a name means
    /// is the file's business, and changes with its `using` lines.
    fn ty(&self, t: &Type) -> String {
        let mut t = t.clone();
        self.fill(&mut t);
        type_str(&t)
    }

    fn fill(&self, t: &mut Type) {
        match &mut t.kind {
            TypeKind::Named { path, args, uses } => {
                if let Some(full) = self.short.get(&path.to_string()) {
                    let span = path.segments[0].span;
                    let part = |name: &str| Ident {
                        name: name.to_string(),
                        span,
                    };
                    path.segments = full.split('.').map(part).collect();
                }
                args.iter_mut().for_each(|a| self.fill(a));
                uses.sort_by(|a, b| a.name.cmp(&b.name));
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

    fn signature(&self, item: &Item, f: &FnDecl) -> String {
        let mut uses: Vec<&str> = f.uses.iter().map(|u| u.name.as_str()).collect();
        uses.sort();
        let uses = match uses.is_empty() {
            true => String::new(),
            false => format!(" uses {}", uses.join(", ")),
        };
        let bounds = |w: &WhereClause| {
            let all: Vec<String> = w.bounds.iter().map(|b| self.ty(b)).collect();
            format!(" where {} : {}", w.param.name, all.join(", "))
        };
        format!(
            "{}{}{} {}{}({}){uses}{}",
            if item.is_static { "static " } else { "" },
            if f.is_async { "async " } else { "" },
            self.ty(&f.ret),
            f.name.name,
            generics(&f.generics),
            self.params(&f.params),
            f.where_clauses.iter().map(bounds).collect::<String>()
        )
    }

    fn decl(&mut self, d: &TopDecl) {
        match d {
            TopDecl::Item(item) => self.item(item),
            TopDecl::Capability(c) if c.public => {
                let line = format!("`capability {} : {}`", c.name.name, c.parent.name);
                self.fact(c.name.name.clone(), line);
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
                let value = init.as_ref().and_then(|e| {
                    let at = e.span.start as usize..e.span.end as usize;
                    Some(self.code.get(at)?.split_whitespace().collect::<Vec<_>>())
                });
                if let Some(value) = value {
                    let value = (name.name.clone(), value.join(" "));
                    self.offer.1.insert(full.clone(), value);
                }
                self.fact(full, format!("`let {}: {of}`", name.name));
            }
            _ => {}
        }
    }

    fn item(&mut self, item: &Item) {
        if let ItemKind::Extend(x) = &item.kind {
            if item.private {
                return;
            }
            // The package's own type has it wherever it is written. Somebody else's has it where
            // a file opens this namespace.
            let target = self.ty(&x.target);
            let own = match &x.target.kind {
                TypeKind::Named { path, .. } => self.short.contains_key(&path.to_string()),
                _ => false,
            };
            let whose = match own {
                true => target.split('<').next().unwrap_or(&target).to_string(),
                false => format!("{}: {target}", self.space),
            };
            self.implements(&whose, &target, &x.implements);
            for m in x.members.iter().filter(|m| m.public) {
                self.member(&whose, &target, m, None);
            }
            return;
        }
        if !item.public || item.private {
            return;
        }
        let opaque = if item.opaque { "opaque " } else { "" };
        let (name, params, implements, members) = match &item.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => {
                let full = format!("{}.{}", self.space, f.name.name);
                let line = format!("`{}`", self.signature(item, f));
                if item.attrs.iter().any(|a| a.path.to_string() == "Tool") {
                    self.fact(
                        format!("{full} [Tool]"),
                        format!("`{}` as a tool", f.name.name),
                    );
                }
                return self.fact(full, line);
            }
            ItemKind::Record(r) => {
                let made_of = match item.opaque {
                    true => String::new(),
                    false => format!("({})", self.params(&r.params)),
                };
                let head = format!(
                    "{opaque}record {}{}{made_of}",
                    r.name.name,
                    generics(&r.generics)
                );
                (&r.name, head, &r.implements, &r.members)
            }
            ItemKind::Class(c) => {
                let head = format!(
                    "{}{opaque}class {}{}",
                    if c.is_extern { "extern " } else { "" },
                    c.name.name,
                    generics(&c.generics)
                );
                (&c.name, head, &c.implements, &c.members)
            }
            ItemKind::Enum(e) => {
                let head = format!("{opaque}enum {}{}", e.name.name, generics(&e.generics));
                (&e.name, head, &e.implements, &e.members)
            }
            ItemKind::Interface(i) => {
                let full = format!("{}.{}", self.space, i.name.name);
                self.fact(
                    full.clone(),
                    format!("`interface {}{}`", i.name.name, generics(&i.generics)),
                );
                for m in i.members.iter().filter(|m| !m.private) {
                    self.member(&full, &full, m, Some(&full));
                    // What every type that is one has to have.
                    let (name, written) = match &m.kind {
                        ItemKind::Function(f) => (&f.name.name, f.body.is_none()),
                        ItemKind::Property(p) => (&p.name.name, false),
                        _ => continue,
                    };
                    if written {
                        let line = format!("`{name}`, which every `{}` has to have,", i.name.name);
                        let about = format!("{full}.{name} !");
                        self.with(about, line, Change::Breaks, Change::Adds, Some(&full));
                    }
                }
                return;
            }
            _ => return,
        };
        let full = format!("{}.{}", self.space, name.name);
        self.fact(full.clone(), format!("`{params}`"));
        self.implements(&full, &full, implements);
        if let (ItemKind::Enum(e), false) = (&item.kind, item.opaque) {
            let grows = item.attrs.iter().any(|a| a.path.to_string() == "MayGrow");
            if grows {
                let line = format!("`[MayGrow]` on `{}`", name.name);
                self.with(
                    format!("{full} [MayGrow]"),
                    line,
                    Change::Breaks,
                    Change::Adds,
                    Some(&full),
                );
            }
            for c in &e.cases {
                let with = c
                    .params
                    .as_ref()
                    .map_or(String::new(), |p| format!("({})", self.params(p)));
                let line = format!("`{}.{}{with}`", name.name, c.name.name);
                let came = if grows { Change::Adds } else { Change::Breaks };
                self.with(
                    format!("{full}.{}", c.name.name),
                    line,
                    came,
                    Change::Breaks,
                    Some(&full),
                );
            }
        }
        for m in members.iter().filter(|m| m.public && !m.private) {
            if item.opaque && matches!(m.kind, ItemKind::Field(_) | ItemKind::Constructor(_)) {
                continue;
            }
            self.member(&full, &full, m, Some(&full));
        }
    }

    fn implements(&mut self, whose: &str, shown: &str, all: &[Type]) {
        for i in all {
            let i = self.ty(i);
            self.fact(format!("{whose} : {i}"), format!("`{shown}` as a `{i}`"));
        }
    }

    fn member(&mut self, whose: &str, shown: &str, m: &Item, of: Option<&str>) {
        let fixed = if m.is_static { "static " } else { "" };
        let (name, line) = match &m.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => (&f.name.name, self.signature(m, f)),
            ItemKind::Field(f) => (
                &f.name.name,
                format!("{fixed}{} {}", self.ty(&f.ty), f.name.name),
            ),
            ItemKind::Property(p) => (
                &p.name.name,
                format!("{fixed}{} {} => ...", self.ty(&p.ty), p.name.name),
            ),
            ItemKind::Constructor(c) => (
                &c.name.name,
                format!("new {}({})", c.name.name, self.params(&c.params)),
            ),
            _ => return,
        };
        let line = format!("`{line}` of `{shown}`");
        self.with(
            format!("{whose}.{name}"),
            line,
            Change::Adds,
            Change::Breaks,
            of,
        );
    }
}

fn generics(all: &[GenericParam]) -> String {
    match all.is_empty() {
        true => String::new(),
        false => {
            let all: Vec<&str> = all.iter().map(|g| g.name.name.as_str()).collect();
            format!("<{}>", all.join(", "))
        }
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
