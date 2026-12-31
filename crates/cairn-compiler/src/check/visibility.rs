//! A signature names only what its readers can see (decision 0039, C0247).
//!
//! A declaration may mention only types at least as visible as itself: in its parameters
//! and result, a record's fields, an enum's cases, its `where` bounds and the interfaces it
//! implements. A member is as visible as its own word says, and never more than its type.
//! So whoever can use a declaration can name every type it hands them.
//!
//! Only a project has these levels: in a program of one file, `private` changes nothing
//! and everything is the program's own.

use crate::diag::Diagnostic;
use crate::project::{short, Names};
use crate::syntax::ast::*;
use std::collections::HashMap;

/// How far a declaration can be seen, least first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Vis {
    /// Written `private`: its file.
    File,
    /// No word: the package.
    Package,
    /// Written `public`: other packages too.
    Public,
}

impl Vis {
    pub fn of(public: bool, private: bool) -> Vis {
        match (public, private) {
            (_, true) => Vis::File,
            (true, false) => Vis::Public,
            (false, false) => Vis::Package,
        }
    }

    fn says(self) -> &'static str {
        match self {
            Vis::File => "`private` to its file",
            Vis::Package => "the package's own (it isn't `public`)",
            Vis::Public => "`public`",
        }
    }

    /// What a type would have to be written to be seen this far.
    fn written(self) -> &'static str {
        match self {
            Vis::File => "`private`",
            Vis::Package => "without `private`",
            Vis::Public => "`public`",
        }
    }
}

/// The name a type declaration is known by.
fn type_name(item: &Item) -> Option<&Ident> {
    match &item.kind {
        ItemKind::Record(r) => Some(&r.name),
        ItemKind::Class(c) => Some(&c.name),
        ItemKind::Enum(e) => Some(&e.name),
        ItemKind::Interface(i) => Some(&i.name),
        _ => None,
    }
}

/// What a capability is kept by among the levels: no type has such a name.
fn uses(capability: &str) -> String {
    format!("uses {capability}")
}

/// How far each of the project's types can be seen, by full name, and each capability it
/// declares. `decls` is every file's
/// declarations, renamed.
pub fn levels(decls: &File) -> HashMap<String, Vis> {
    decls
        .decls
        .iter()
        .filter_map(|d| match d {
            TopDecl::Item(item) => {
                type_name(item).map(|n| (n.name.clone(), Vis::of(item.public, item.private)))
            }
            TopDecl::Capability(c) => Some((uses(&c.name.name), Vis::of(c.public, false))),
            _ => None,
        })
        .collect()
}

/// C0247 for each signature of `file` (renamed) that names a type less visible than the
/// declaration it is part of.
pub fn check(file: &File, names: &Names, levels: &HashMap<String, Vis>) -> Vec<Diagnostic> {
    let mut c = Check {
        names,
        levels,
        generics: Vec::new(),
        out: Vec::new(),
    };
    for decl in &file.decls {
        if let TopDecl::Item(item) = decl {
            c.item(item, None);
        }
    }
    c.out
}

struct Check<'a> {
    names: &'a Names,
    levels: &'a HashMap<String, Vis>,
    /// The type parameters in scope: a name among them is no type of the project's.
    generics: Vec<String>,
    out: Vec<Diagnostic>,
}

fn generic_names(gs: &[GenericParam]) -> Vec<String> {
    gs.iter().map(|g| g.name.name.clone()).collect()
}

impl Check<'_> {
    /// `owner`: how far the type the item is a member of is seen.
    fn item(&mut self, item: &Item, owner: Option<Vis>) {
        let own = Vis::of(item.public, item.private);
        self.item_as(item, owner.map_or(own, |o| own.min(o)));
    }

    /// An item seen as far as `vis`, with its own type parameters in scope.
    fn item_as(&mut self, item: &Item, vis: Vis) {
        let own = match &item.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => generic_names(&f.generics),
            ItemKind::Record(r) => generic_names(&r.generics),
            ItemKind::Class(c) => generic_names(&c.generics),
            ItemKind::Enum(e) => generic_names(&e.generics),
            ItemKind::Interface(i) => generic_names(&i.generics),
            _ => Vec::new(),
        };
        let mark = self.generics.len();
        self.generics.extend(own);
        self.item_inner(item, vis);
        self.generics.truncate(mark);
    }

    fn item_inner(&mut self, item: &Item, vis: Vis) {
        match &item.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => {
                let name = short(&f.name.name).to_string();
                self.function(f, &name, vis);
            }
            ItemKind::Record(r) => {
                let name = short(&r.name.name).to_string();
                for p in &r.params {
                    self.param(p, &name, vis);
                }
                self.types(&r.implements, &name, vis);
                self.members(&r.members, vis);
            }
            ItemKind::Class(c) => {
                let name = short(&c.name.name).to_string();
                self.types(&c.implements, &name, vis);
                self.members(&c.members, vis);
            }
            ItemKind::Enum(e) => {
                let name = short(&e.name.name).to_string();
                for case in &e.cases {
                    for p in case.params.iter().flatten() {
                        self.param(p, &name, vis);
                    }
                }
                self.types(&e.implements, &name, vis);
                self.members(&e.members, vis);
            }
            // What an interface asks for is the interface: as visible as it is.
            ItemKind::Interface(i) => {
                for m in &i.members {
                    self.item_as(m, vis);
                }
            }
            ItemKind::Extend(x) => {
                // Its members are no more visible than the type they extend.
                let target = self.level_of(&x.target).unwrap_or(Vis::Public);
                if let TypeKind::Named { path, .. } = &x.target.kind {
                    let name = path.to_string();
                    // That another package's type is one of an interface of this one's is no
                    // part of what that package offers, and is seen where the interface is.
                    if !self.names.is_another_s(&name, path.span) {
                        self.types(&x.implements, short(&name), target);
                    }
                }
                self.members(&x.members, target);
            }
            ItemKind::Field(f) => self.ty(&f.ty, &f.name.name, vis),
            ItemKind::Property(p) => self.ty(&p.ty, &p.name.name, vis),
            ItemKind::Constructor(k) => {
                for p in &k.params {
                    self.param(p, &k.name.name, vis);
                }
            }
            ItemKind::Test(_) | ItemKind::Eval(_) => {}
        }
    }

    fn members(&mut self, members: &[Item], owner: Vis) {
        for m in members {
            self.item(m, Some(owner));
        }
    }

    fn function(&mut self, f: &FnDecl, name: &str, vis: Vis) {
        for p in &f.params {
            self.param(p, name, vis);
        }
        self.ty(&f.ret, name, vis);
        for w in &f.where_clauses {
            self.types(&w.bounds, name, vis);
        }
        for u in &f.uses {
            // Only of a package: a project of its own has nobody who couldn't name it.
            let level = self.levels.get(&uses(&u.name));
            if self.names.package(u.span) == 0 || vis < Vis::Public || level != Some(&Vis::Package)
            {
                continue;
            }
            self.out.push(
                Diagnostic::error(
                    "C0247",
                    format!("`{name}` is `public` and uses `{}`, which isn't", u.name),
                    u.span,
                )
                .with_label("the package's own")
                .with_note(format!("whoever calls `{name}` declares what it uses, and can't name this: write `public capability {} : ...;`", u.name)),
            );
        }
    }

    fn param(&mut self, p: &Param, decl: &str, vis: Vis) {
        if let Some(t) = &p.ty {
            self.ty(t, decl, vis);
        }
    }

    fn types(&mut self, ts: &[Type], decl: &str, vis: Vis) {
        for t in ts {
            self.ty(t, decl, vis);
        }
    }

    /// How far the type a written type names can be seen, if it is one of the project's.
    fn level_of(&self, t: &Type) -> Option<Vis> {
        let TypeKind::Named { path, .. } = &t.kind else {
            return None;
        };
        let written = path.to_string();
        if self.generics.contains(&written) {
            return None;
        }
        self.levels
            .get(self.names.full(&written, path.span))
            .copied()
    }

    /// Each type named in `t`, against how far `decl` is seen.
    fn ty(&mut self, t: &Type, decl: &str, vis: Vis) {
        match &t.kind {
            TypeKind::Named { path, args, .. } => {
                if let Some(level) = self.level_of(t) {
                    if level < vis {
                        let named = path.to_string();
                        self.out.push(
                            Diagnostic::error(
                                "C0247",
                                format!("`{decl}` names `{named}`, which fewer can see"),
                                path.span,
                            )
                            .with_label(format!(
                                "`{named}` is {}; `{decl}` is {}",
                                level.says(),
                                vis.says()
                            ))
                            .with_note(format!(
                                "whoever can use a declaration has to be able to name the types in its signature: declare `{named}` {}, or `{decl}` no further than `{named}`",
                                vis.written()
                            )),
                        );
                    }
                }
                for a in args {
                    self.ty(a, decl, vis);
                }
            }
            TypeKind::Tuple(ts) => {
                for t in ts {
                    self.ty(t, decl, vis);
                }
            }
            TypeKind::Optional(inner) => self.ty(inner, decl, vis),
            TypeKind::Unknown => {}
        }
    }
}
