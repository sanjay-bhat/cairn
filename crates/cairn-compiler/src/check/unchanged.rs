//! Values whose type can change, and that never do (`state.rs`).
//!
//! A list of users written at the top of a program and only read is a constant in all but
//! its type, and a handler that reads it keeps nothing. This says when that is sure. What it
//! can't show stays an error (C0295): it is there to let honest programs through, never to
//! guess. So each of these is a list of what is known to be harmless, asked of what the
//! checker found a name to mean and never of how it is written: an `extend` can give a type
//! a method of any name. What isn't on a list is taken to change the value.
//!
//! - **A list, a map, a set or a deque** written out in a `let`, whose parts can't change,
//!   where every use of the name in the file only reads it, by an index, a loop, one of the
//!   language's own members (`READS`) or the library's JSON. Nothing else can have it: what
//!   it was made from was written there, and no use hands it on.
//! - **An answer** made by `Response.Text` and its like in a `let`. The type is opaque, and
//!   nothing it offers changes one. Not one that streams: a stream is used up.
//! - **A class** of the entry file whose fields hold what can't change, and are assigned
//!   only by its constructor, on the object it makes.

use super::state::{changes, Change};
use super::state_report::{held, Unless};
use super::symbols::{DefKind, FnSig};
use super::ty::Ty;
use super::{std_ns, Checker};
use crate::project::Role;
use crate::reach::item_exprs;
use crate::syntax::ast::{Arg, Expr, ExprKind, File, Ident, TopDecl};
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
        // The library's own method, and not one an `extend` gave the type.
        let theirs = |owner: &str, is_static: bool| {
            let of = self
                .def(owner)
                .filter(|d| std_ns::is_std(d.span) && crate::project::short(&d.name) == "Response");
            of.and_then(|_| self.method_of(owner, &name.name))
                .is_some_and(|m| std_ns::is_std(m.span) && m.is_static == is_static)
        };
        if let ExprKind::Name(id) = &base.kind {
            return ANSWERS.contains(&name.name.as_str())
                && self.lookup_local(&id.name).is_none()
                && self.self_member(&id.name).is_none()
                && theirs(&id.name, true);
        }
        COPIES.contains(&name.name.as_str())
            && matches!(self.types.at(base.span), Ty::Named(n, _) if theirs(&n, false))
            && self.same_answer(base)
    }

    /// `name` is found to be a member the language itself gives a type, and no `extend`'s.
    #[inline(never)]
    pub(super) fn note_own_member(&mut self, name: &Ident) {
        if READS.contains(&name.name.as_str()) {
            self.state.reading.insert(name.span.start);
        }
    }

    /// The function `sig` is called with `args`: what the library writes as JSON
    /// (`Response.Json(users)`, `Json.Write(users)`) is read there and then, and not kept.
    #[inline(never)]
    pub(super) fn note_written(&mut self, sig: &FnSig, args: &[Arg]) {
        let writes = std_ns::is_std(sig.span)
            && sig.is_static
            && matches!(sig.name.as_str(), "Json" | "Write");
        if writes {
            for a in args {
                if let ExprKind::Name(id) = &a.value.kind {
                    self.state.read.insert(id.span.start);
                }
            }
        }
    }

    /// `users[0] = x`, `users[0] += x`, `(users[0], n) = (x, 1)`: a part of `base` is
    /// assigned to, however far in it is.
    #[inline(never)]
    pub(super) fn note_part_assigned(&mut self, base: &Expr) {
        let mut at = base;
        while let ExprKind::Index { base, .. } | ExprKind::Field { base, .. } = &at.kind {
            at = base;
        }
        if let ExprKind::Name(id) = &at.kind {
            self.state.changed.insert(id.span.start);
        }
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

    /// A field of the class `owner` is assigned. In its constructor, on the object it is
    /// making (`own`), that changes nothing anyone has. On another's, or in a function
    /// written there, which may run later, it does.
    pub(super) fn note_field_assigned(&mut self, owner: &str, own: bool) {
        if !own || !self.ctx.in_ctor || !self.lambdas.is_empty() {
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
            self.see_reads(file);
            let (reads, changed) = (&self.state.read, &self.state.changed);
            // Any use not seen to be a read is taken to change it.
            for (at, def) in &self.locals.uses {
                if !reads.contains(&at.start) || changed.contains(&at.start) {
                    read.remove(&def.start);
                }
            }
            // The same of `args`, which no declaration of the program's is behind.
            let written =
                |at: &crate::diag::Span| !reads.contains(&at.start) || changed.contains(&at.start);
            if self.args_uses.iter().any(written) {
                read.remove(&self.base);
            }
        }
        let assigned = std::mem::take(&mut self.state.assigned);
        self.state.kept.excuse(|u| match u {
            Unless::Read(def) => read.contains(def),
            Unless::Class(name) => !assigned.contains(name),
        });
    }

    /// Finds where the file names something only to read what it holds: `users[0]`,
    /// `users.Count`, `foreach (u in users)`. The language's own index and loop are the only
    /// ones a collection has; a member is asked for where it was found (`note_own_member`).
    fn see_reads(&mut self, file: &File) {
        let mut found = Vec::new();
        let reading = &self.state.reading;
        for decl in &file.decls {
            match decl {
                TopDecl::Stmt(s) => {
                    walk::stmt_children(s, &mut |e| read_in(e, reading, &mut found));
                }
                TopDecl::Item(it) => item_exprs(it, &mut |e| read_here(e, reading, &mut found)),
                _ => {}
            }
        }
        self.state.read.extend(found);
    }
}

fn read_in(e: &Expr, reading: &HashSet<u32>, out: &mut Vec<u32>) {
    read_here(e, reading, out);
    walk::children(e, &mut |c| read_in(c, reading, out));
}

fn read_here(e: &Expr, reading: &HashSet<u32>, out: &mut Vec<u32>) {
    let read = match &e.kind {
        ExprKind::Index { base, .. } => base,
        ExprKind::Field { base, name } if reading.contains(&name.span.start) => base,
        ExprKind::Foreach { iter, .. } => iter,
        _ => return,
    };
    if let ExprKind::Name(id) = &read.kind {
        out.push(id.span.start);
    }
}
