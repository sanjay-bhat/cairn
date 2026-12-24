//! Values whose type can change, and that never do (`state.rs`).
//!
//! A list of users written at the top of a program and only read is a constant in all but
//! its type, and a handler that reads it keeps nothing. This says when that is sure. What it
//! can't show stays an error (C0295): it is there to let honest programs through, never to
//! guess.
//!
//! - **A list, a map, a set or a deque** written out in a `let`, whose parts can't change,
//!   where every use of the name in the file only reads it. Nothing else can have it: what
//!   it was made from was written there, and no use hands it on.
//! - **An answer** made by `Response.Text` and its like in a `let`. The type is opaque, and
//!   nothing it offers changes one. Not one that streams: a stream is used up.
//! - **A class** of the entry file whose fields hold what can't change, and are assigned
//!   only in the constructor.

use super::state::{changes, Change};
use super::state_report::{held, Unless};
use super::symbols::DefKind;
use super::ty::Ty;
use super::{std_ns, Checker, Named};
use crate::project::Role;
use crate::reach::item_exprs;
use crate::syntax::ast::{Expr, ExprKind, File, TopDecl};
use crate::syntax::walk;
use std::collections::HashSet;

/// The members of a list, a map, a set or a deque that only read it, and that give back
/// something of its own or a part of it. A new member isn't here until it is looked at.
const READS: &[&str] = &[
    "All",
    "Any",
    "Contains",
    "ContainsKey",
    "Count",
    "CountBy",
    "CountWhere",
    "Find",
    "FindIndex",
    "First",
    "Fold",
    "ForEach",
    "Get",
    "IndexOf",
    "IsEmpty",
    "Join",
    "Last",
    "Max",
    "MaxBy",
    "Min",
    "MinBy",
    "PeekBack",
    "PeekFront",
    "Select",
    "Sum",
    "Where",
];

/// How `Response` makes an answer that is there whole, and how it gives a changed copy.
const ANSWERS: &[&str] = &["Text", "Json", "Bytes", "Status", "Invalid"];
const COPIES: &[&str] = &["WithStatus", "WithHeader", "Public"];

impl Checker<'_> {
    /// Whether `init`, checked, in a `let` of type `ty`, is a collection written out whose
    /// parts can't change, or are followed.
    pub(super) fn is_table(&self, init: &Expr, ty: &Ty) -> bool {
        let parts: Vec<&Ty> = match ty {
            Ty::List(t) | Ty::Set(t) | Ty::Deque(t) => vec![t],
            Ty::Map(k, v) => vec![k, v],
            _ => return false,
        };
        let written: Vec<&Expr> = match &init.kind {
            ExprKind::List(items) => items.iter().collect(),
            ExprKind::Map(pairs) => pairs.iter().flat_map(|(k, v)| [k, v]).collect(),
            _ => return false,
        };
        let most = parts.iter().map(|t| changes(self, t)).max();
        !ty.has_unknown()
            && match most {
                Some(Change::No) => true,
                Some(Change::Unseen) => written.iter().all(|e| self.part_followed(e, true)),
                _ => false,
            }
    }

    /// Whether `e`, checked, is an answer nothing can change: `Response.Status(404)`.
    pub(super) fn same_answer(&self, e: &Expr) -> bool {
        let ExprKind::Call { callee, .. } = &e.kind else {
            return false;
        };
        let ExprKind::Field { base, name } = &callee.kind else {
            return false;
        };
        let made = ANSWERS.contains(&name.name.as_str())
            && matches!(&base.kind, ExprKind::Name(id)
                if self.lookup_local(&id.name).is_none()
                    && self.self_member(&id.name).is_none()
                    && self.is_std_type(&id.name, "Response"));
        made || (COPIES.contains(&name.name.as_str()) && self.same_answer(base))
    }

    /// Whether the type `name` is the standard library's `short`.
    fn is_std_type(&self, name: &str, short: &str) -> bool {
        self.def(name)
            .is_some_and(|d| std_ns::is_std(d.span) && crate::project::short(&d.name) == short)
    }

    /// If `t` is a class that never changes so long as nothing assigns its fields: which.
    pub(super) fn class_of_values(&self, t: &Ty) -> Option<Unless> {
        let Ty::Named(n, args) = t else { return None };
        let d = self.def(n)?;
        // Another file's could be assigned to from anywhere.
        let ours = d.span.file() == crate::diag::Span::at(self.base).file()
            && (self.names.is_none() || self.role == Role::Entry);
        let values = ours
            && args.is_empty()
            && d.kind == DefKind::Class
            && held(d).all(|t| !t.has_unknown() && changes(self, t) == Change::No);
        values.then(|| Unless::Class(d.name.clone()))
    }

    /// The same of what the `let` or parameter named at `def` holds.
    pub(super) fn kept_class(&self, def: u32) -> Option<Unless> {
        let mut scopes = self.scopes.iter().rev().chain([&self.globals]);
        let local = scopes.find_map(|s| s.values().find(|l| l.def.start == def))?;
        self.class_of_values(&local.ty)
    }

    /// A field of the class `owner` is assigned. In its constructor, before there is a value
    /// for anyone to have, that changes nothing; in a lambda there, it may run later.
    pub(super) fn note_field_assigned(&mut self, owner: &str) {
        if !self.ctx.in_ctor || !self.lambdas.is_empty() {
            self.state.assigned.insert(owner.to_string());
        }
    }

    /// The whole file is checked: what was touched and turns out never to change doesn't
    /// count.
    pub(super) fn excuse_unchanged(&mut self, file: &File) {
        let unsure = self.state.kept.unsure();
        if unsure.is_empty() {
            return;
        }
        let tables: HashSet<u32> = unsure
            .iter()
            .filter_map(|u| match u {
                Unless::Read(def) => Some(*def),
                Unless::Class(_) => None,
            })
            .collect();
        let mut read = tables.clone();
        if !tables.is_empty() {
            let reads = self.reads(file);
            // Any use not seen to be a read is taken to change it.
            for (at, def) in &self.locals.uses {
                if !reads.contains(&at.start) {
                    read.remove(&def.start);
                }
            }
        }
        let assigned = std::mem::take(&mut self.state.assigned);
        self.state.kept.excuse(|u| match u {
            Unless::Read(def) => read.contains(def),
            Unless::Class(name) => !assigned.contains(name),
        });
    }

    /// Where the file writes a name only to read what a collection holds: `users[0]`,
    /// `users.Count`, `foreach (u in users)`, `Response.Json(users)`.
    fn reads(&self, file: &File) -> HashSet<u32> {
        let mut out = Reads::default();
        for (at, named) in &self.locals.names {
            if let Named::Type(n) = named {
                if self.is_std_type(n, "Response") || self.is_std_type(n, "Json") {
                    out.writers.insert(at.start);
                }
            }
        }
        for decl in &file.decls {
            match decl {
                TopDecl::Stmt(s) => walk::stmt_children(s, &mut |e| Self::read_in(e, &mut out)),
                TopDecl::Item(it) => item_exprs(it, &mut |e| Self::read_here(e, &mut out)),
                _ => {}
            }
        }
        out.changed.iter().for_each(|at| {
            out.read.remove(at);
        });
        out.read
    }

    fn read_in(e: &Expr, out: &mut Reads) {
        Self::read_here(e, out);
        walk::children(e, &mut |c| Self::read_in(c, out));
    }

    fn read_here(e: &Expr, out: &mut Reads) {
        match &e.kind {
            ExprKind::Index { base, .. } => out.reads(base),
            ExprKind::Field { base, name } if READS.contains(&name.name.as_str()) => {
                out.reads(base);
            }
            ExprKind::Foreach { iter, .. } => out.reads(iter),
            // The library writes it as JSON there and then.
            ExprKind::Call { callee, args } => {
                let callee = match &callee.kind {
                    ExprKind::Generic { base, .. } => base,
                    _ => callee,
                };
                let ExprKind::Field { base, name } = &callee.kind else {
                    return;
                };
                // `Response.Json` and `Json.Write`: the only ones of those two types with a
                // name of these.
                let writes = matches!(name.name.as_str(), "Json" | "Write")
                    && matches!(&base.kind, ExprKind::Name(_));
                if writes && out.writers.contains(&base.span.start) {
                    args.iter().for_each(|a| out.reads(&a.value));
                }
            }
            // `users[0] = x;`: what is assigned to is changed, however far in it is.
            ExprKind::Assign { target, .. } | ExprKind::IncDec { target, .. } => {
                let mut at = target;
                while let ExprKind::Index { base, .. } | ExprKind::Field { base, .. } = &at.kind {
                    at = base;
                }
                if let ExprKind::Name(id) = &at.kind {
                    out.changed.insert(id.span.start);
                }
            }
            _ => {}
        }
    }
}

/// Where names are written, by what is done with what they hold.
#[derive(Default)]
struct Reads {
    read: HashSet<u32>,
    changed: HashSet<u32>,
    /// Where `Response` and `Json`, the standard library's, are named.
    writers: HashSet<u32>,
}

impl Reads {
    fn reads(&mut self, e: &Expr) {
        if let ExprKind::Name(id) = &e.kind {
            self.read.insert(id.span.start);
        }
    }
}
