//! A project of several files (decision 0039): which namespace each file is in, what each
//! file calls the declarations it can see, and the one name every declaration has inside
//! the compiler.
//!
//! **Full names.** Inside a project every top-level declaration is known by its full name,
//! `Acme.Orders.Find`, so that two namespaces can each have a `Find`. Before a file is
//! checked its declarations are renamed to their full names (`rename`), and every name the
//! file writes is turned into a full one by asking `Names::full` with the name's span, which
//! says which file it was written in. A program of one file has no `Names`, and its names
//! are what was written.
//!
//! **Who sees what.** A file sees its own declarations, those of its namespace's source
//! files, and those of the namespaces it opens with `using`. The entry file and the files
//! under `tests/` are guests: they see their namespace, and nothing sees them, so their
//! declarations get a full name no other file can write. So does a declaration written
//! `private`, which is its file's own.
//!
//! **Packages** (decision 0145). The files of the packages a program uses are members of its
//! project too, each with its package's number; the program's own have 0. A package's
//! declarations have full names that no file can write (`Slugs.<package>.Find`), and what a
//! file writes, `Find` or `Slugs.Find`, means one only if the file is its package's, or the
//! declaration is `public` and the file's package names that one in its `cairn.toml`.

use crate::diag::{Diagnostic, Edit, Span};
use crate::syntax::ast::{
    Expr, ExprKind, File, Ident, ItemKind, Lit, PatternKind, Stmt, StmtKind, StrSegment, TopDecl,
    UnOp,
};
use std::collections::HashMap;

/// What part a file plays in its project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// `src/main.crn`: the one file whose statements run. A guest of the root namespace.
    Entry,
    /// Any other file under `src/`.
    Source,
    /// A file under `tests/`: a guest of the namespace its folder mirrors.
    Test,
}

/// One file of a project.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Member {
    /// The path the database knows the file by.
    pub path: String,
    /// The namespace its folder gives it: `Acme.Orders`.
    pub namespace: String,
    pub role: Role,
    /// Which package it is of: 0 is the program's own, and 1 the first of
    /// `Layout::packages`.
    pub package: usize,
}

/// A package the program uses (decision 0145), or one that such a package uses.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Package {
    /// The name its `cairn.toml` gives it, and the `[dependencies]` of those who use it.
    pub name: String,
    /// Its root namespace, which is its name's.
    pub root: String,
    /// The folder it is in, as whoever read it writes one.
    pub folder: String,
    /// Who uses it, and what each lets it do.
    pub needed_by: Vec<Need>,
    /// The JavaScript its own `[modules]` lists, by the name its bindings use.
    pub modules: Vec<(String, crate::manifest::Source)>,
}

/// A line of somebody's `[dependencies]` that names a package (decision 0146).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Need {
    /// Whose line it is, by number: 0 is the program's own.
    pub by: usize,
    /// The `cairn.toml` it is in, as a message shows it.
    pub shown: String,
    /// What it lets the package use, as it is written.
    pub uses: Vec<String>,
    /// The JavaScript it lets the package bind.
    pub modules: Vec<String>,
}

impl Package {
    /// The line that package number `by` has for it.
    pub fn line_of(&self, by: usize) -> Option<&Need> {
        self.needed_by.iter().find(|n| n.by == by)
    }
}

/// A project's files, in the order that gives each its number (and so its range of
/// offsets, `diag::file_base`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Layout {
    /// The project's root namespace: `Acme`.
    pub root: String,
    pub members: Vec<Member>,
    /// The JavaScript modules `cairn.toml`'s `[modules]` lists, by the name bindings use
    /// (decision 0063). An `extern` that names another is C0276. `None` where nothing
    /// was read from a manifest, as in a test of the compiler alone.
    pub modules: Option<Vec<(String, crate::manifest::Source)>>,
    /// The models its `[llm.<name>]` tables name (decision 0114). A call that names another
    /// is C0308. `None` where nothing was read from a manifest.
    pub models: Option<Vec<String>>,
    /// Its database (decision 0113): the migrations in `db` and what they make. `None` where
    /// its `cairn.toml` has no `[database]`, or nothing was read.
    pub database: Option<crate::migrations::Database>,
    /// `[package]`'s name and version, which log records carry as `service` and `version`
    /// (decision 0073). `None` where nothing was read from a manifest.
    pub package: Option<(String, String)>,
    /// `[log]`'s settings (decision 0087), and whether this is a release build.
    pub log: LogSettings,
    /// The packages the program uses, those that they use among them. The first is number 1.
    pub packages: Vec<Package>,
}

/// A JavaScript module that a run hands a program: its name in the build, where it comes from,
/// and the folder that is from, where that isn't the program's own.
pub type Handed = (String, crate::manifest::Source, Option<String>);

impl Layout {
    /// What a module that package number `package` calls `module` is called in the build. Two
    /// packages may each have a `shapes`, so a file of one's is `package:stripe/shapes`. An npm
    /// package is the program's to pin, for everything in it: whatever a package calls it, it
    /// is the one the program lists (decision 0146). `None` where nobody lists it.
    pub fn module_in(&self, package: usize, module: &str) -> Option<String> {
        use crate::manifest::Source;
        let own = self.modules.as_deref().unwrap_or(&[]);
        let Some(of) = package.checked_sub(1).and_then(|k| self.packages.get(k)) else {
            return Some(module.to_string());
        };
        match of.modules.iter().find(|(n, _)| n == module)? {
            (_, Source::File(_)) => Some(format!("package:{}/{module}", of.name)),
            (_, Source::Npm(pin)) => {
                let same = |s: &Source| matches!(s, Source::Npm(p) if p.npm == pin.npm);
                own.iter().find(|(_, s)| same(s)).map(|(n, _)| n.clone())
            }
        }
    }

    /// The same where nobody lists it: a name that no run hands anything over by. It is never
    /// the program's own module of that name, which was allowed to the program alone.
    pub fn module_of(&self, package: usize, module: &str) -> String {
        self.module_in(package, module).unwrap_or_else(|| {
            let of = package.checked_sub(1).and_then(|k| self.packages.get(k));
            format!("package:{}/{module}", of.map_or("", |p| &p.name))
        })
    }

    /// Every module that a run of the program can hand over: its own, and the files of its
    /// packages that its own lines for them allow. A module is run by being handed over, called
    /// or not, so this holds whatever the build has said.
    pub fn handed(&self) -> Vec<Handed> {
        use crate::manifest::Source;
        let own = self.modules.iter().flatten();
        let mut out: Vec<Handed> = own.map(|(n, s)| (n.clone(), s.clone(), None)).collect();
        for of in &self.packages {
            let allowed = of.line_of(0).map_or(&[][..], |line| &line.modules);
            for (name, from) in &of.modules {
                let yes = allowed.iter().any(|m| m == from.specifier());
                if yes && matches!(from, Source::File(_)) {
                    let name = format!("package:{}/{name}", of.name);
                    out.push((name, from.clone(), Some(of.folder.clone())));
                }
            }
        }
        out
    }
}

/// `cairn.toml`'s `[log]`: the level a release build keeps from (`release = "info"`), and
/// the crash trail's length (`crumbs = 50`), with whether the build is a release one, which
/// the command that builds says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct LogSettings {
    pub release: Option<String>,
    pub crumbs: Option<u32>,
    pub building_release: bool,
}

impl Layout {
    /// The number of the file at `path`.
    pub fn index(&self, path: &str) -> Option<usize> {
        self.members.iter().position(|m| m.path == path)
    }

    /// The program's own files, without its packages'.
    pub fn own(&self) -> impl Iterator<Item = &Member> {
        self.members.iter().filter(|m| m.package == 0)
    }

    /// The project without its program, `src/main.crn`: what others get of it (decision 0148).
    /// Nothing else can see what that file declares, so nothing else needs it.
    pub fn without_program(mut self) -> Layout {
        self.members.retain(|m| m.role != Role::Entry);
        self
    }

    /// Whether the file at `path` is a package's, and not the program's own.
    pub fn is_a_packages(&self, path: &str) -> bool {
        (self.index(path)).is_some_and(|i| self.members[i].package != 0)
    }
}

impl Member {
    /// The full name of something this file declares at its top level. A guest's, and a
    /// `private` declaration's, can't be written by any other file: the file's path is in
    /// the middle of it.
    pub fn full(&self, name: &str, private: bool) -> String {
        match self.role {
            Role::Source if !private && self.package == 0 => self.offered(name),
            Role::Source if !private => format!("{}{WALL}.{name}", self.namespace),
            _ => format!("{}.<{}>.{name}", self.namespace, self.path),
        }
    }

    /// The name `name` would have as one of this file's namespace's own: what someone
    /// writing it in full would write.
    fn offered(&self, name: &str) -> String {
        format!("{}.{name}", self.namespace)
    }
}

/// Is `name` one the language already gives every file: a standard module or type
/// (`Math`, `Console`, `Std`, `List`, `Option`...)? A project's root namespace can't be
/// called that: a dotted name's first part is looked for as a bare name first, so the
/// project's `Math.Max` would be the standard `Math`'s, or take its place (decision 0039).
pub fn prelude_name(name: &str) -> bool {
    use crate::check::ty::{STD_TYPES, STD_VALUES};
    STD_VALUES.contains(&name)
        || STD_TYPES.contains(&name)
        || [
            "Option", "Result", "List", "Map", "Set", "Some", "None", "Ok", "Err",
        ]
        .contains(&name)
}

/// What the full names of a package's declarations have before the last part, so that no file
/// can write one: what a file writes is looked up (`Names::full`), and that is where it is
/// seen whether the file may.
const WALL: &str = ".<package>";

/// A message with a package's full names in it as a file would write them.
pub fn written(text: &str) -> std::borrow::Cow<'_, str> {
    match text.contains(WALL) {
        true => text.replace(WALL, "").into(),
        false => text.into(),
    }
}

/// A full name as a person wrote it: its last part.
pub fn short(full: &str) -> &str {
    full.rsplit('.').next().unwrap_or(full)
}

/// A folder's or a package's name as a namespace's: `order_lines` and `order-lines` are
/// `OrderLines`.
pub fn pascal(name: &str) -> String {
    name.split(['_', '-', ' '])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            let first = chars.next().map(|c| c.to_uppercase().collect::<String>());
            first.unwrap_or_default() + chars.as_str()
        })
        .collect()
}

/// Something a file declares at its top level: a type, a function, or a constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Declared<'a> {
    pub name: &'a str,
    /// Where the name is written.
    pub span: Span,
    /// Written `private`: the file's own.
    pub private: bool,
    /// Written `public`: other packages' too.
    pub public: bool,
    /// A top-level `let` of one name. It is a constant of its namespace if its file is a
    /// source file; in the entry file and in a test file it is a global, which is the
    /// file's own business and no declaration.
    pub constant: bool,
}

/// The name a top-level statement declares, if it has the shape of a constant: `let`,
/// not `var`, of one name. With whether it is written `private`.
pub fn constant_name(stmt: &Stmt) -> Option<(&Ident, bool)> {
    constant(stmt).map(|(id, private, _)| (id, private))
}

/// The same, with whether it is written `public`.
fn constant(stmt: &Stmt) -> Option<(&Ident, bool, bool)> {
    match &stmt.kind {
        StmtKind::Let {
            mutable: false,
            scoped: false,
            pat,
            private,
            public,
            ..
        } => match &pat.kind {
            PatternKind::Name(id) => Some((id, *private, *public)),
            _ => None,
        },
        _ => None,
    }
}

/// The type a constant has with none written: its value is a single literal, a number
/// (with a minus sign or without), a string with nothing worked out inside it, `true` or
/// `false` (decision 0039). `None` for any other value: that constant's type is written.
pub fn literal_kind(value: &Expr) -> Option<&'static str> {
    let lit = match &value.kind {
        ExprKind::Lit(lit) => lit,
        ExprKind::Unary {
            op: UnOp::Neg,
            expr,
        } => match &expr.kind {
            ExprKind::Lit(lit @ (Lit::Int { .. } | Lit::Float { .. })) => lit,
            _ => return None,
        },
        _ => return None,
    };
    match lit {
        Lit::Int {
            suffix: Some('L'), ..
        } => Some("long"),
        Lit::Int { .. } => Some("int"),
        Lit::Float {
            suffix: Some('f'), ..
        } => Some("float"),
        Lit::Float { .. } => Some("double"),
        Lit::Bool(_) => Some("bool"),
        Lit::Str(segments) => segments
            .iter()
            .all(|s| matches!(s, StrSegment::Text(_) | StrSegment::Half(_)))
            .then_some("string"),
        Lit::Unit => None,
    }
}

/// What a file declares at its top level: its types and functions, and the `let`s that
/// are constants if the file is a source file.
pub fn declared(file: &File) -> Vec<Declared<'_>> {
    file.decls
        .iter()
        .filter_map(|d| match d {
            TopDecl::Stmt(stmt) => constant(stmt).map(|(id, private, public)| Declared {
                name: id.name.as_str(),
                span: id.span,
                private,
                public,
                constant: true,
            }),
            TopDecl::Item(item) => {
                let name = match &item.kind {
                    ItemKind::Function(f) | ItemKind::Extern(f) => &f.name,
                    ItemKind::Record(r) => &r.name,
                    ItemKind::Class(c) => &c.name,
                    ItemKind::Enum(e) => &e.name,
                    ItemKind::Interface(i) => &i.name,
                    _ => return None,
                };
                Some(Declared {
                    name: name.name.as_str(),
                    span: name.span,
                    private: item.private,
                    public: item.public,
                    constant: false,
                })
            }
            _ => None,
        })
        .collect()
}

/// Gives every top-level declaration of a file its full name. A class's constructors are
/// named after the class, so they follow it. A source file's constants are declarations
/// too.
pub fn rename(file: &mut File, member: &Member) {
    for decl in &mut file.decls {
        if let TopDecl::Stmt(stmt) = decl {
            if member.role != Role::Source {
                continue;
            }
            let Some((_, private)) = constant_name(stmt) else {
                continue;
            };
            if let StmtKind::Let { pat, .. } = &mut stmt.kind {
                if let PatternKind::Name(id) = &mut pat.kind {
                    id.name = member.full(&id.name, private);
                }
            }
            continue;
        }
        let TopDecl::Item(item) = decl else { continue };
        let private = item.private;
        match &mut item.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => {
                f.name.name = member.full(&f.name.name, private)
            }
            ItemKind::Record(r) => r.name.name = member.full(&r.name.name, private),
            ItemKind::Enum(e) => e.name.name = member.full(&e.name.name, private),
            ItemKind::Interface(i) => i.name.name = member.full(&i.name.name, private),
            ItemKind::Class(c) => {
                let short = c.name.name.clone();
                c.name.name = member.full(&short, private);
                for m in &mut c.members {
                    if let ItemKind::Constructor(ctor) = &mut m.kind {
                        if ctor.name.name == short {
                            ctor.name.name = c.name.name.clone();
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// What a name written in one file means.
#[derive(Clone, Debug, Default)]
struct FileNames {
    /// A bare name, and the full name of the one declaration it means.
    one: HashMap<String, String>,
    /// A bare name two opened namespaces both have, and the full names it could mean.
    several: HashMap<String, Vec<String>>,
    /// A `using` of one of the project's own namespaces that doesn't exist: where it is
    /// written, and the name.
    unknown: Vec<(Span, String)>,
    /// A bare name this file can't use though a namespace it sees has it, and why.
    unseen: HashMap<String, Unseen>,
    /// This file's own declarations that hide one its namespace offers.
    hides: Vec<Hides>,
    /// This file's declarations named so that they would hide a namespace.
    clashes: Vec<Clash>,
    /// A `private` declaration of this file with the name of another of its declarations
    /// that isn't: where, and the name.
    twice: Vec<(Span, String)>,
    /// Where a new `using` line goes: after the file's last one, or at its start.
    using_at: (Span, bool),
    /// Whose additions to other people's types the file sees.
    sight: Sight,
}

/// Whose additions to other packages' types a file sees (decision 0145): those of its own
/// package, and those of the namespaces it opens of other packages. Files with the same sight
/// see the same members on every type.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Sight {
    pub package: usize,
    /// In order.
    pub opened: Vec<String>,
}

/// A declaration with a name that would hide a namespace (decision 0039). The first part of
/// a dotted name is looked for as a bare name first, so a declaration called `Acme` would
/// cut every file that sees it off from `Acme.Orders.Find`, and one whose full name is a
/// folder's namespace would make that namespace's full names mean its members.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clash {
    /// Where the declaration's name is written.
    pub at: Span,
    pub name: String,
    pub with: Hidden,
}

/// What a clashing declaration would hide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hidden {
    /// A root namespace the package sees: its own, or `Std`.
    Root(String),
    /// The namespace of a package that this one names in its `cairn.toml`: the first part of
    /// it, and the package.
    Package { root: String, package: String },
    /// The namespace a folder gives: its full name, and the folder.
    Folder { namespace: String, folder: String },
}

impl Clash {
    pub fn diagnostic(&self) -> Diagnostic {
        let name = &self.name;
        match &self.with {
            Hidden::Root(root) => {
                let whose = if root == "Std" {
                    "the standard library's namespace"
                } else {
                    "this project's root namespace"
                };
                let d = Diagnostic::error("C0248", format!("`{name}` is the name of {whose}"), self.at)
                    .with_label("a declaration can't take it")
                    .with_note(format!(
                        "a dotted name's first part is looked for as a bare name first, so this would hide every full name under `{root}`, as in `{root}.Name`"
                    ));
                if root == "Std" {
                    return d.with_note("give it another name");
                }
                // The project got its namespace from its own name, most of the time: that
                // is the one nobody chose, and so the one to change.
                d.with_note(format!(
                    "to keep `{name}`, give the namespace another name: `namespace = \"{root}App\"` under `[package]` in cairn.toml. It comes from the project's name when that line isn't there. Or give the declaration another name"
                ))
            }
            Hidden::Package { root, package } => Diagnostic::error(
                "C0248",
                format!("`{name}` is the name of the package `{package}`'s namespace"),
                self.at,
            )
            .with_label("a declaration can't take it")
            .with_note(format!(
                "a dotted name's first part is looked for as a bare name first, so this would hide every full name under `{root}`; give it another name"
            )),
            Hidden::Folder { namespace, folder } => Diagnostic::error(
                "C0249",
                format!("`{name}` would have the full name `{namespace}`, the namespace of `{folder}`"),
                self.at,
            )
            .with_label("a folder gives this name")
            .with_note(format!(
                "`{namespace}.Name` would mean a member of this declaration, not the namespace's `Name`; rename the declaration or the folder"
            )),
        }
    }
}

/// Why a declaration can't be used from another file, and the file it is in, or for one that
/// another package keeps, the package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unseen {
    pub why: Why,
    pub path: String,
}

/// A declaration of a package the program uses, by the full name someone would write.
#[derive(Clone, Debug)]
struct Outside {
    package: usize,
    public: bool,
    /// The full name it has inside the compiler.
    full: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// It is written `private`.
    Private,
    /// It is in the entry file, which nothing sees.
    Entry,
    /// It is another package's, and not written `public`.
    Package,
    /// It is in a package that this one doesn't name in its `cairn.toml`.
    NotNeeded,
}

/// A file's own declaration (a `private` one, or a guest's) with the name of one its
/// namespace offers. The file's own is the one its code means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hides {
    /// Where the file's own is declared.
    pub at: Span,
    pub name: String,
    /// The file the namespace's is in.
    pub other: String,
}

/// A declaration that a namespace offers.
struct Offer<'a> {
    name: &'a str,
    full: String,
    /// The number of its file.
    file: usize,
    public: bool,
}

/// The name of package number `package` of `layout`.
fn name_of(layout: &Layout, package: usize) -> String {
    let theirs = package.checked_sub(1).and_then(|k| layout.packages.get(k));
    theirs.map_or_else(String::new, |p| p.name.clone())
}

/// What every name written in a project means: the answer to "which declaration is `Find`,
/// written here?".
#[derive(Clone, Debug, Default)]
pub struct Names {
    files: Vec<FileNames>,
    /// Each file's path, by its number.
    paths: Vec<String>,
    /// By the full name someone would write (`Acme.Orders.Helper`): what no other file
    /// can use, and why.
    unseen: HashMap<String, Unseen>,
    /// Each name the namespaces offer, with the namespaces that offer it, in order, each with
    /// its package and whether it offers the name to other packages.
    offers: HashMap<String, Vec<(String, usize, bool)>>,
    /// The project's root namespace.
    root: String,
    /// Which package each file is of, and its namespace.
    package_of: Vec<usize>,
    namespaces: Vec<String>,
    packages: Vec<Package>,
    /// Whose JavaScript each module is: the program's, and each package's.
    listed: Layout,
    /// What the packages declare, by the full name someone would write.
    outside: HashMap<String, Outside>,
}

impl Names {
    /// Works the names out from the project's files as they were parsed (before `rename`),
    /// in the layout's order.
    pub fn new(layout: &Layout, files: &[&File]) -> Names {
        // Every namespace, with what its source files offer: each name, its full name
        // and its file's number. Guests and `private` declarations add nothing here:
        // nothing else sees them. They are kept apart, so that a file reaching for one
        // can be told why it can't have it.
        let mut spaces: HashMap<&str, Vec<Offer>> = HashMap::new();
        let mut outside: HashMap<String, Outside> = HashMap::new();
        // The package each namespace is of: no two have one in common (`manifest::with_packages`).
        let owner: HashMap<&str, usize> = (layout.members.iter())
            .map(|m| (m.namespace.as_str(), m.package))
            .collect();
        let mut kept: HashMap<&str, Vec<(&str, Unseen, usize)>> = HashMap::new();
        let mut unseen: HashMap<String, Unseen> = HashMap::new();
        for (i, (member, file)) in layout.members.iter().zip(files).enumerate() {
            // The entry file's globals are its own, like the rest of it.
            if member.role == Role::Entry {
                for decl in &file.decls {
                    let TopDecl::Stmt(Stmt {
                        kind: StmtKind::Let { pat, .. },
                        ..
                    }) = decl
                    else {
                        continue;
                    };
                    let PatternKind::Name(id) = &pat.kind else {
                        continue;
                    };
                    let what = Unseen {
                        why: Why::Entry,
                        path: member.path.clone(),
                    };
                    kept.entry(member.namespace.as_str()).or_default().push((
                        id.name.as_str(),
                        what.clone(),
                        i,
                    ));
                    unseen.entry(member.offered(&id.name)).or_insert(what);
                }
            }
            let space = spaces.entry(member.namespace.as_str()).or_default();
            for d in declared(file) {
                if d.constant && member.role != Role::Source {
                    continue;
                }
                let why = match member.role {
                    Role::Source if !d.private => {
                        let full = member.full(d.name, false);
                        if member.package != 0 {
                            let what = Outside {
                                package: member.package,
                                public: d.public,
                                full: full.clone(),
                            };
                            outside.entry(member.offered(d.name)).or_insert(what);
                        }
                        space.push(Offer {
                            name: d.name,
                            full,
                            file: i,
                            public: d.public,
                        });
                        continue;
                    }
                    Role::Source => Why::Private,
                    Role::Entry => Why::Entry,
                    Role::Test => continue,
                };
                let what = Unseen {
                    why,
                    path: member.path.clone(),
                };
                kept.entry(member.namespace.as_str())
                    .or_default()
                    .push((d.name, what.clone(), i));
                // Two files may each keep a `Helper`: the first is the one named.
                unseen.entry(member.offered(d.name)).or_insert(what);
            }
        }
        // A name the namespace does offer isn't out of reach, whatever else has it.
        unseen.retain(|full, _| {
            !outside.contains_key(full) && !spaces.values().flatten().any(|o| o.full == *full)
        });
        let reaches = |from: usize, to: usize| {
            from == to
                || (to.checked_sub(1).and_then(|k| layout.packages.get(k)))
                    .is_some_and(|p| p.line_of(from).is_some())
        };
        let root_of = |package: usize| match package.checked_sub(1) {
            Some(k) => layout.packages.get(k).map_or("", |p| p.root.as_str()),
            None => layout.root.as_str(),
        };
        // Every namespace a folder under `src/` gives, with the folder, by full name: a
        // folder's own and those of the folders it is in. A guest's folder gives none.
        let mut folders: HashMap<String, String> = HashMap::new();
        for member in &layout.members {
            if member.role == Role::Test {
                continue;
            }
            let root = root_of(member.package);
            let below: Vec<&str> = match member.namespace.strip_prefix(&format!("{root}.")) {
                Some(rest) => rest.split('.').collect(),
                None => continue,
            };
            let dirs: Vec<&str> = member.path.split('/').collect();
            // The file's own folder is the last of `dirs` before its name.
            let Some(file_at) = dirs.len().checked_sub(1) else {
                continue;
            };
            for depth in 1..=below.len() {
                let up = below.len() - depth;
                let Some(end) = file_at.checked_sub(up) else {
                    continue;
                };
                let namespace = format!("{root}.{}", below[..depth].join("."));
                // From inside the folder itself, it is `./`.
                let folder = match end {
                    0 => ".".to_string(),
                    _ => dirs[..end].join("/"),
                };
                folders
                    .entry(namespace)
                    .or_insert_with(|| format!("{folder}/"));
            }
        }
        let first = |root: &str| root.split('.').next().unwrap_or(root).to_string();
        // The namespaces a file under `src/` is in.
        let from_src: std::collections::HashSet<&str> = layout
            .members
            .iter()
            .filter(|m| m.role != Role::Test)
            .map(|m| m.namespace.as_str())
            .collect();
        let files = layout
            .members
            .iter()
            .zip(files)
            .enumerate()
            .map(|(i, (member, file))| {
                let mut names = FileNames::default();
                names.sight.package = member.package;
                let root = root_of(member.package);
                let first_root = first(root);
                // The packages this file's names in its `cairn.toml`.
                let needed =
                    (layout.packages.iter()).filter(|p| p.line_of(member.package).is_some());
                let needed: Vec<(String, &str)> =
                    needed.map(|p| (first(&p.root), p.name.as_str())).collect();
                let own = spaces.get(member.namespace.as_str());
                // The file's own declarations come first, then its namespace's.
                for d in declared(file) {
                    // The entry file's and a test file's top-level `let`s: globals, which
                    // the checker finds in the file's own scope.
                    let global = d.constant && member.role != Role::Source;
                    let full = member.full(d.name, d.private);
                    // One of its own that only it can see, with the name of one its
                    // namespace offers from another file: its own is what it means.
                    let hidden = own
                        .into_iter()
                        .flatten()
                        .find(|o| o.name == d.name && o.full != full);
                    match hidden {
                        // From this file too: one name declared twice in one file.
                        Some(o) if o.file == i => {
                            names.twice.push((d.span, d.name.to_string()));
                        }
                        Some(o) => names.hides.push(Hides {
                            at: d.span,
                            name: d.name.to_string(),
                            other: layout.members[o.file].path.clone(),
                        }),
                        None => {}
                    }
                    if global {
                        continue;
                    }
                    // Its own `private` one may be written in full, as any declaration may.
                    if d.private && member.role == Role::Source {
                        names.one.insert(member.offered(d.name), full.clone());
                    }
                    names.one.insert(d.name.to_string(), full);
                }
                for d in declared(file) {
                    let own_package = (member.package.checked_sub(1)).map(|k| &layout.packages[k]);
                    let with = if let Some(p) = own_package.filter(|_| d.name == first_root) {
                        Hidden::Package {
                            root: root.to_string(),
                            package: p.name.clone(),
                        }
                    } else if d.name == first_root || d.name == "Std" {
                        Hidden::Root(if d.name == "Std" { "Std" } else { root }.to_string())
                    } else if let Some((root, package)) = needed.iter().find(|n| n.0 == d.name) {
                        Hidden::Package {
                            root: root.clone(),
                            package: package.to_string(),
                        }
                    } else {
                        let namespace = member.offered(d.name);
                        match folders.get(&namespace) {
                            Some(folder) => Hidden::Folder {
                                namespace,
                                folder: folder.clone(),
                            },
                            None => continue,
                        }
                    };
                    names.clashes.push(Clash {
                        at: d.span,
                        name: d.name.to_string(),
                        with,
                    });
                }
                for o in own.into_iter().flatten() {
                    names
                        .one
                        .entry(o.name.to_string())
                        .or_insert_with(|| o.full.clone());
                }
                // Then what it opens. A name its own namespace has wins; a name two opened
                // namespaces both have means neither until it is written in full.
                // Each with the name someone would write for it in full.
                let mut opened: HashMap<String, Vec<(String, String)>> = HashMap::new();
                for decl in &file.decls {
                    let TopDecl::Using(path, span) = decl else {
                        continue;
                    };
                    let wanted = path.to_string();
                    // A namespace that only a folder under `tests/` gives has nothing a
                    // source file could use: for one, it isn't there.
                    // Nor is one of a package that this file's doesn't name.
                    let theirs = owner.get(wanted.as_str()).copied().unwrap_or(0);
                    let found = spaces.get(wanted.as_str()).filter(|_| {
                        (member.role == Role::Test || from_src.contains(wanted.as_str()))
                            && reaches(member.package, theirs)
                    });
                    match found {
                        Some(space) if wanted != member.namespace => {
                            let outside = theirs != member.package;
                            if outside && !names.sight.opened.contains(&wanted) {
                                names.sight.opened.push(wanted.clone());
                            }
                            for o in space {
                                if outside && !o.public {
                                    let what = Unseen {
                                        why: Why::Package,
                                        path: name_of(layout, theirs),
                                    };
                                    names.unseen.entry(o.name.to_string()).or_insert(what);
                                    continue;
                                }
                                let all = opened.entry(o.name.to_string()).or_default();
                                if !all.iter().any(|(_, full)| *full == o.full) {
                                    let offered = format!("{wanted}.{}", o.name);
                                    all.push((offered, o.full.clone()));
                                }
                            }
                            for (name, what, _) in kept.get(wanted.as_str()).into_iter().flatten() {
                                names
                                    .unseen
                                    .entry(name.to_string())
                                    .or_insert_with(|| what.clone());
                            }
                        }
                        Some(_) => {}
                        // `Std`'s are the checker's to look at (`std_ns::wrong_using`).
                        None if crate::check::std_ns::is_std_path(&wanted) => {}
                        None => names.unknown.push((*span, wanted)),
                    }
                }
                for (name, mut all) in opened {
                    if names.one.contains_key(&name) {
                        continue;
                    }
                    if all.len() == 1 {
                        names.one.insert(name, all.remove(0).1);
                    } else {
                        let mut all: Vec<String> = all.into_iter().map(|(w, _)| w).collect();
                        all.sort();
                        names.several.insert(name, all);
                    }
                }
                names.sight.opened.sort();
                // What its own namespace keeps from it: another file's `private`
                // declarations, and the entry file's.
                for (name, what, from) in kept.get(member.namespace.as_str()).into_iter().flatten()
                {
                    if *from != i {
                        names
                            .unseen
                            .entry(name.to_string())
                            .or_insert_with(|| what.clone());
                    }
                }
                let last_using = file
                    .decls
                    .iter()
                    .filter_map(|d| match d {
                        TopDecl::Using(_, span) => Some(*span),
                        _ => None,
                    })
                    .max_by_key(|s| s.end);
                names.using_at = match last_using {
                    Some(span) => (Span::at(span.end), true),
                    None => (Span::at(crate::diag::file_base(i)), false),
                };
                let FileNames {
                    one,
                    several,
                    unseen,
                    ..
                } = &mut names;
                unseen.retain(|name, _| !one.contains_key(name) && !several.contains_key(name));
                names
            })
            .collect();
        let mut offers: HashMap<String, Vec<(String, usize, bool)>> = HashMap::new();
        for (namespace, space) in &spaces {
            for o in space {
                let all = offers.entry(o.name.to_string()).or_default();
                if !all.iter().any(|(n, ..)| n == namespace) {
                    let package = owner.get(namespace).copied().unwrap_or(0);
                    all.push((namespace.to_string(), package, o.public));
                }
            }
        }
        for all in offers.values_mut() {
            all.sort();
        }
        Names {
            listed: Layout {
                modules: layout.modules.clone(),
                packages: layout.packages.clone(),
                ..Layout::default()
            },
            files,
            paths: layout.members.iter().map(|m| m.path.clone()).collect(),
            unseen,
            offers,
            root: layout.root.clone(),
            package_of: layout.members.iter().map(|m| m.package).collect(),
            namespaces: layout.members.iter().map(|m| m.namespace.clone()).collect(),
            packages: layout.packages.clone(),
            outside,
        }
    }

    /// What the module that the file `at` is in calls `module` is called in the build
    /// (`Layout::module_in`).
    pub fn module(&self, module: String, at: Span) -> String {
        self.listed.module_of(self.package(at), &module)
    }

    /// Whether the program uses any package. Where it uses none, nothing here says anything
    /// that it didn't before there were packages.
    pub fn has_packages(&self) -> bool {
        !self.packages.is_empty()
    }

    /// The package of the file `at` is in, by number: 0 is the program's own.
    pub fn package(&self, at: Span) -> usize {
        self.package_of.get(at.file()).copied().unwrap_or(0)
    }

    /// Whether a file with the sight `s` sees what is added in the file `at` is in: one of its
    /// own package, or of a namespace it opens.
    pub fn opens(&self, s: &Sight, at: Span) -> bool {
        self.package(at) == s.package || s.opened.iter().any(|n| n == self.namespace(at))
    }

    /// The root namespace of package number `package`.
    pub fn root_of(&self, package: usize) -> &str {
        match package.checked_sub(1) {
            Some(k) => self.packages.get(k).map_or("", |p| p.root.as_str()),
            None => &self.root,
        }
    }

    /// Whether what `name`, written at `at`, means is another package's.
    pub fn is_another_s(&self, name: &str, at: Span) -> bool {
        let full = written(self.full(name, at));
        (self.outside.get(&*full)).is_some_and(|o| o.package != self.package(at))
    }

    /// The namespace of the file `at` is in.
    pub fn namespace(&self, at: Span) -> &str {
        self.namespaces.get(at.file()).map_or("", String::as_str)
    }

    /// The packages the program uses.
    pub fn packages(&self) -> &[Package] {
        &self.packages
    }

    /// Package number `package`, if it isn't the program's own.
    pub fn used(&self, package: usize) -> Option<&Package> {
        self.packages.get(package.checked_sub(1)?)
    }

    /// The numbers of the files of package number `package`, which follow one another.
    pub fn files_of(&self, package: usize) -> std::ops::Range<usize> {
        let first = self.package_of.iter().position(|p| *p == package);
        let last = self.package_of.iter().rposition(|p| *p == package);
        first.map_or(0..0, |f| f..last.map_or(f, |l| l + 1))
    }

    /// The name of package number `package`: for a message.
    pub fn package_name(&self, package: usize) -> &str {
        match package.checked_sub(1) {
            Some(k) => self.packages.get(k).map_or("", |p| p.name.as_str()),
            None => "",
        }
    }

    /// Whether package `from` can use what package `to` offers: it is the same, or its
    /// `cairn.toml` names it.
    pub fn reaches(&self, from: usize, to: usize) -> bool {
        from == to
            || (to.checked_sub(1).and_then(|k| self.packages.get(k)))
                .is_some_and(|p| p.line_of(from).is_some())
    }

    /// Whose additions the file `at` is in sees.
    pub fn sight(&self, at: Span) -> Option<&Sight> {
        self.file(at).map(|f| &f.sight)
    }

    /// The root namespaces of the project and of every package it uses.
    pub fn roots(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.root.as_str()).chain(self.packages.iter().map(|p| p.root.as_str()))
    }

    /// The package that has the namespace `name`, if it is one that the package of `at` doesn't
    /// name in its `cairn.toml`.
    pub fn not_needed(&self, name: &str, at: Span) -> Option<&str> {
        let here = self.package(at);
        let of = |ns: &str| ns == name || ns.starts_with(&format!("{name}."));
        let mut all = self.offers.values().flatten();
        let (_, package, _) = all.find(|(ns, p, _)| of(ns) && !self.reaches(here, *p))?;
        Some(self.package_name(*package))
    }

    /// A name written at `at` that means nothing there, and that a namespace the file
    /// doesn't open has: `d` with the `using` that would make it mean that one, as a fix,
    /// or with the namespaces that have it, if there are several.
    pub fn open_hint(&self, d: Diagnostic, name: &str, at: Span) -> Diagnostic {
        let (Some(all), Some(file)) = (self.offers.get(name), self.file(at)) else {
            return d;
        };
        let here = file.sight.package;
        let all: Vec<&String> = (all.iter())
            .filter(|(_, p, public)| *p == here || (*public && self.reaches(here, *p)))
            .map(|(namespace, ..)| namespace)
            .collect();
        self.open_one_of(d, &all, name, "or write the full name", at)
    }

    /// `d`, about a `name` at `at` that the namespaces `all` have, with how to open one of
    /// them. `otherwise` is what else could be done where there are several.
    pub fn open_one_of(
        &self,
        d: Diagnostic,
        all: &[&String],
        name: &str,
        otherwise: &str,
        at: Span,
    ) -> Diagnostic {
        let Some(file) = self.file(at) else {
            return d;
        };
        match all {
            [] => d,
            [namespace] => {
                let (place, after) = file.using_at;
                let replacement = match after {
                    true => format!("\nusing {namespace};"),
                    false => format!("using {namespace};\n\n"),
                };
                d.with_label("in a namespace this file doesn't open")
                    .with_note(format!("the namespace `{namespace}` has a `{name}`"))
                    .with_certain_fix(
                        format!("add `using {namespace};`"),
                        vec![Edit {
                            span: place,
                            replacement,
                        }],
                    )
            }
            several => {
                let list: Vec<String> = several.iter().map(|n| format!("`{n}`")).collect();
                d.with_label("in namespaces this file doesn't open")
                    .with_note(format!(
                        "{} each have a `{name}`: open one with `using`, {otherwise}",
                        list.join(" and ")
                    ))
            }
        }
    }

    fn file(&self, at: Span) -> Option<&FileNames> {
        self.files.get(at.file())
    }

    /// The full name of what `name`, written at `at`, means. A name that is already full,
    /// or that means nothing the project declares, comes back as it is.
    pub fn full<'a>(&'a self, name: &'a str, at: Span) -> &'a str {
        let Some(file) = self.file(at) else {
            return name;
        };
        if let Some(full) = file.one.get(name) {
            return full;
        }
        // A package's, written in full by a file that can have it.
        let theirs = (self.outside.get(name)).filter(|o| self.offered(o, file.sight.package));
        theirs.map_or(name, |o| o.full.as_str())
    }

    /// Whether package `here` can use `o`.
    fn offered(&self, o: &Outside, here: usize) -> bool {
        o.package == here || (o.public && self.reaches(here, o.package))
    }

    /// The declarations `name`, written at `at`, could mean, if two opened namespaces both
    /// have it.
    pub fn several(&self, name: &str, at: Span) -> Option<&[String]> {
        self.file(at)?.several.get(name).map(Vec::as_slice)
    }

    /// The bare names the file `at` is in can use, for "did you mean".
    pub fn visible(&self, at: Span) -> impl Iterator<Item = &str> {
        self.file(at)
            .into_iter()
            .flat_map(|f| f.one.keys().map(String::as_str))
    }

    /// The namespaces a `using` in the file `at` is in can open, in order.
    pub fn namespaces(&self, at: Span) -> Vec<&str> {
        let here = self.package(at);
        let mut all: Vec<&str> = (self.offers.values().flatten())
            .filter(|(_, p, _)| self.reaches(here, *p))
            .map(|(namespace, ..)| namespace.as_str())
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// The `using`s of file number `file` that name a namespace the project doesn't have.
    pub fn unknown_usings(&self, file: usize) -> &[(Span, String)] {
        self.files.get(file).map_or(&[], |f| f.unknown.as_slice())
    }

    /// Why `name`, written at `at` (bare, or in full), can't be used there, if a
    /// namespace has it and keeps it: it is `private` to another file, or the entry
    /// file's.
    pub fn unseen(&self, name: &str, at: Span) -> Option<Unseen> {
        if !name.contains('.') {
            return self.file(at)?.unseen.get(name).cloned();
        }
        let here = self.package(at);
        if let Some(o) = self.outside.get(name).filter(|o| !self.offered(o, here)) {
            return Some(Unseen {
                why: match self.reaches(here, o.package) {
                    true => Why::Package,
                    false => Why::NotNeeded,
                },
                path: self.package_name(o.package).to_string(),
            });
        }
        self.unseen.get(name).cloned()
    }

    /// For file number `file`: each full name it can write a short name for, and that
    /// name. (A file's own `private` declaration also goes by its namespace's name for
    /// it; the bare one is the one given.)
    pub fn short_names(&self, file: usize) -> HashMap<String, String> {
        let mut out: HashMap<String, String> = HashMap::new();
        for (short, full) in self.files.get(file).into_iter().flat_map(|f| &f.one) {
            if !short.contains('.') {
                out.insert(full.clone(), short.clone());
            }
        }
        out
    }

    /// How many files the project has.
    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    /// The project's root namespace.
    pub fn root(&self) -> &str {
        &self.root
    }

    /// The declarations of file number `file` named so that they would hide a namespace.
    pub fn clashes(&self, file: usize) -> &[Clash] {
        self.files.get(file).map_or(&[], |f| f.clashes.as_slice())
    }

    /// The `private` declarations of file number `file` that share a name with another
    /// declaration of the same file.
    pub fn declared_twice(&self, file: usize) -> &[(Span, String)] {
        self.files.get(file).map_or(&[], |f| f.twice.as_slice())
    }

    /// The declarations of file number `file` that hide one its namespace offers.
    pub fn hides(&self, file: usize) -> &[Hides] {
        self.files.get(file).map_or(&[], |f| f.hides.as_slice())
    }

    /// The path of the file a place is in.
    pub fn path(&self, at: Span) -> &str {
        self.paths.get(at.file()).map_or("", String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::file_base;
    use crate::syntax::parse_file_at;

    fn member(path: &str, namespace: &str, role: Role) -> Member {
        Member {
            path: path.into(),
            namespace: namespace.into(),
            role,
            package: 0,
        }
    }

    #[test]
    fn folders_become_namespaces() {
        assert_eq!(pascal("orders"), "Orders");
        assert_eq!(pascal("order_lines"), "OrderLines");
        assert_eq!(pascal("order-lines"), "OrderLines");
        assert_eq!(pascal("acme-support"), "AcmeSupport");
        assert_eq!(short("Acme.Orders.Find"), "Find");
        assert_eq!(short("Acme.<src/main.crn>.Run"), "Run");
    }

    #[test]
    fn a_name_means_what_its_file_can_see() {
        let layout = Layout {
            modules: None,
            models: None,
            database: None,
            package: None,
            log: Default::default(),
            packages: Vec::new(),
            root: "Acme".into(),
            members: vec![
                member("src/main.crn", "Acme", Role::Entry),
                member("src/money.crn", "Acme", Role::Source),
                member("src/orders/lookup.crn", "Acme.Orders", Role::Source),
                member("src/billing/find.crn", "Acme.Billing", Role::Source),
                member("tests/orders/lookup.crn", "Acme.Orders", Role::Test),
            ],
        };
        let texts = [
            "using Acme.Orders;\nusing Acme.Billing;\nusing Acme.Nope;\nusing Banana;\nusing Std.Json;\nint Helper() => 1;\n",
            "record Money(int Cents);\n",
            "record Order(string Id);\nOrder? Find(string id) => None;\n",
            "int Find(int n) => n;\nint Total() => 0;\n",
            "int Fixture() => 1;\n",
        ];
        let parsed: Vec<File> = texts
            .iter()
            .enumerate()
            .map(|(i, t)| parse_file_at(t, file_base(i)).0)
            .collect();
        let files: Vec<&File> = parsed.iter().collect();
        let names = Names::new(&layout, &files);
        let at = |file: usize| Span::at(file_base(file));
        // The entry file: its own, its namespace's, and what it opens.
        assert_eq!(names.full("Helper", at(0)), "Acme.<src/main.crn>.Helper");
        // The entry file's `Helper` is out of its namespace's reach, and the reason is known.
        assert_eq!(
            names.unseen("Helper", at(1)),
            Some(Unseen {
                why: Why::Entry,
                path: "src/main.crn".into()
            })
        );
        assert_eq!(
            names.unseen("Acme.Helper", at(2)).map(|u| u.why),
            Some(Why::Entry)
        );
        assert_eq!(names.unseen("Helper", at(2)), None);
        assert_eq!(names.full("Money", at(0)), "Acme.Money");
        assert_eq!(names.full("Order", at(0)), "Acme.Orders.Order");
        assert_eq!(names.full("Total", at(0)), "Acme.Billing.Total");
        // Two opened namespaces both have `Find`.
        assert_eq!(names.full("Find", at(0)), "Find");
        assert_eq!(
            names.several("Find", at(0)).unwrap(),
            ["Acme.Billing.Find", "Acme.Orders.Find"]
        );
        // Namespaces the project doesn't have; `Std` is the checker's to look at.
        let unknown: Vec<&str> = names
            .unknown_usings(0)
            .iter()
            .map(|(_, n)| n.as_str())
            .collect();
        assert_eq!(unknown, ["Acme.Nope", "Banana"]);
        // A source file sees its namespace, and not its parent's, nor a guest's.
        assert_eq!(names.full("Find", at(2)), "Acme.Orders.Find");
        assert_eq!(names.full("Money", at(2)), "Money");
        assert_eq!(names.full("Helper", at(1)), "Helper");
        assert_eq!(names.full("Fixture", at(2)), "Fixture");
        // A test file is a guest of the namespace it mirrors.
        assert_eq!(names.full("Find", at(4)), "Acme.Orders.Find");
        assert_eq!(
            names.full("Fixture", at(4)),
            "Acme.Orders.<tests/orders/lookup.crn>.Fixture"
        );
        // A full name is already what it means.
        assert_eq!(names.full("Acme.Orders.Find", at(1)), "Acme.Orders.Find");
    }

    #[test]
    fn nothing_is_named_after_a_namespace() {
        let layout = Layout {
            modules: None,
            models: None,
            database: None,
            package: None,
            log: Default::default(),
            packages: Vec::new(),
            root: "Acme".into(),
            members: vec![
                member("src/main.crn", "Acme", Role::Entry),
                member("src/a.crn", "Acme", Role::Source),
                member("src/orders/lines/b.crn", "Acme.Orders.Lines", Role::Source),
                member("tests/billing/c.crn", "Acme.Billing", Role::Test),
            ],
        };
        let texts = [
            "let Acme = 1;\n",
            "record Orders(int X);\nint Std() => 0;\nint Billing() => 0;\nint Fine() => 0;\n",
            "int Lines() => 0;\n",
            "int Orders() => 0;\n",
        ];
        let parsed: Vec<File> = texts
            .iter()
            .enumerate()
            .map(|(i, t)| parse_file_at(t, file_base(i)).0)
            .collect();
        let files: Vec<&File> = parsed.iter().collect();
        let names = Names::new(&layout, &files);
        let said = |i: usize| -> Vec<(String, Hidden)> {
            names
                .clashes(i)
                .iter()
                .map(|c| (c.name.clone(), c.with.clone()))
                .collect()
        };
        assert_eq!(said(0), [("Acme".into(), Hidden::Root("Acme".into()))]);
        // A folder that holds only folders still gives its namespace; a test folder
        // gives none.
        assert_eq!(
            said(1),
            [
                (
                    "Orders".into(),
                    Hidden::Folder {
                        namespace: "Acme.Orders".into(),
                        folder: "src/orders/".into()
                    }
                ),
                ("Std".into(), Hidden::Root("Std".into())),
            ]
        );
        assert_eq!(said(2), []);
        // A guest of `Acme.Billing` declaring `Orders` would be `Acme.Billing.Orders`.
        assert_eq!(said(3), []);
    }

    #[test]
    fn declarations_take_their_full_names() {
        let (mut file, _) = parse_file_at(
            "class Stack {\n    int n;\n    Stack() { n = 0; }\n}\nint Size() => 0;\n",
            0,
        );
        rename(&mut file, &member("src/a.crn", "Acme", Role::Source));
        let names: Vec<&str> = declared(&file).iter().map(|d| d.name).collect();
        assert_eq!(names, ["Acme.Stack", "Acme.Size"]);
        let TopDecl::Item(item) = &file.decls[0] else {
            panic!()
        };
        let ItemKind::Class(c) = &item.kind else {
            panic!()
        };
        let ctor = c
            .members
            .iter()
            .find_map(|m| match &m.kind {
                ItemKind::Constructor(c) => Some(c.name.name.as_str()),
                _ => None,
            })
            .unwrap();
        assert_eq!(ctor, "Acme.Stack");
    }

    #[test]
    fn private_is_the_files_own() {
        let layout = Layout {
            modules: None,
            models: None,
            database: None,
            package: None,
            log: Default::default(),
            packages: Vec::new(),
            root: "Acme".into(),
            members: vec![
                member("src/orders/a.crn", "Acme.Orders", Role::Source),
                member("src/orders/b.crn", "Acme.Orders", Role::Source),
                member("src/billing/c.crn", "Acme.Billing", Role::Source),
                member("tests/orders/t.crn", "Acme.Orders", Role::Test),
            ],
        };
        let texts = [
            "private int Helper() => 1;\nint Find() => Helper();\nprivate int Shared() => 0;\n",
            "private int Helper() => 2;\nint Shared() => Helper();\n",
            "using Acme.Orders;\nint Use() => Find();\n",
            "int Find() => 0;\n",
        ];
        let parsed: Vec<File> = texts
            .iter()
            .enumerate()
            .map(|(i, t)| parse_file_at(t, file_base(i)).0)
            .collect();
        let files: Vec<&File> = parsed.iter().collect();
        let names = Names::new(&layout, &files);
        let at = |file: usize| Span::at(file_base(file));
        // Two files of one namespace each have their own `Helper`.
        assert_eq!(
            names.full("Helper", at(0)),
            "Acme.Orders.<src/orders/a.crn>.Helper"
        );
        assert_eq!(
            names.full("Helper", at(1)),
            "Acme.Orders.<src/orders/b.crn>.Helper"
        );
        // A file that opens the namespace gets neither, and is told why.
        assert_eq!(names.full("Helper", at(2)), "Helper");
        assert_eq!(
            names.unseen("Helper", at(2)).map(|u| u.why),
            Some(Why::Private)
        );
        assert_eq!(
            names.unseen("Acme.Orders.Helper", at(2)).map(|u| u.why),
            Some(Why::Private)
        );
        // `a.crn` has a private `Shared` and its namespace offers one: its own wins, and
        // that is worth saying. To everyone else `Shared` is the namespace's.
        assert_eq!(
            names.full("Shared", at(0)),
            "Acme.Orders.<src/orders/a.crn>.Shared"
        );
        assert_eq!(names.full("Shared", at(1)), "Acme.Orders.Shared");
        assert_eq!(names.unseen("Acme.Orders.Shared", at(2)), None);
        assert_eq!(
            names.hides(0),
            [Hides {
                at: declared(&parsed[0])[2].span,
                name: "Shared".into(),
                other: "src/orders/b.crn".into()
            }]
        );
        // A guest's own hides its namespace's too.
        assert_eq!(names.hides(3).len(), 1);
        assert_eq!(names.hides(3)[0].other, "src/orders/a.crn");
        assert_eq!(names.path(at(2)), "src/billing/c.crn");
    }
}
