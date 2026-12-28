//! A warning for a function that reads a top-level `let` before that `let` has run.
//!
//! Top-level statements run in order, and a top-level `let` is a global that isn't set
//! until its statement runs. A statement that calls a function which reads a later global
//! gets a zero or an unset reference. This pass follows names, not types: from each
//! statement, the functions it mentions and the ones those mention; and the methods of
//! any type they mention. It can miss a read (a function value stored earlier and called
//! later) and it can flag one that never happens (a function mentioned but not called
//! yet), which is why it's a warning.

use crate::diag::{Diagnostic, Span};
use crate::syntax::ast::*;
use crate::syntax::walk;
use std::collections::{HashMap, HashSet};

/// The names a body mentions, without the ones it declares itself.
#[derive(Default)]
struct Unit {
    mentions: HashSet<String>,
}

pub(super) fn pattern_names(p: &Pattern, out: &mut HashSet<String>) {
    match &p.kind {
        PatternKind::Name(id) => {
            out.insert(id.name.clone());
        }
        PatternKind::Tuple(ps) | PatternKind::List { items: ps, .. } => {
            ps.iter().for_each(|p| pattern_names(p, out))
        }
        PatternKind::Case { args: Some(ps), .. } => ps.iter().for_each(|p| pattern_names(p, out)),
        _ => {}
    }
}

/// Names declared anywhere inside `e`: `let`s, loop variables, lambda parameters, patterns.
fn declared(e: &Expr, out: &mut HashSet<String>) {
    match &e.kind {
        ExprKind::Block(b) => block_declared(b, out),
        ExprKind::For { init: Some(s), .. } => stmt_declared(s, out),
        ExprKind::Foreach { pat, .. } | ExprKind::Is { pat, .. } => pattern_names(pat, out),
        ExprKind::Lambda { params, .. } => {
            out.extend(params.iter().map(|p| p.name.name.clone()));
        }
        ExprKind::Match { arms, .. } => arms.iter().for_each(|a| pattern_names(&a.pat, out)),
        _ => {}
    }
    walk::children(e, &mut |c| declared(c, out));
}

fn stmt_declared(s: &Stmt, out: &mut HashSet<String>) {
    if let StmtKind::Let { pat, .. } = &s.kind {
        pattern_names(pat, out);
    }
}

fn block_declared(b: &Block, out: &mut HashSet<String>) {
    b.stmts.iter().for_each(|s| stmt_declared(s, out));
}

impl Unit {
    /// A type reaches the default bodies of the interfaces it implements.
    fn implements(&mut self, interfaces: &[Type]) {
        for i in interfaces {
            if let TypeKind::Named { path, .. } = &i.kind {
                self.mentions.insert(path.to_string());
            }
        }
    }

    fn add(&mut self, body: &Expr, params: &[Param]) {
        let mut names = HashSet::new();
        walk::names(body, &mut names);
        let mut own: HashSet<String> = params.iter().map(|p| p.name.name.clone()).collect();
        declared(body, &mut own);
        self.mentions.extend(names.difference(&own).cloned());
    }

    fn add_block(&mut self, b: &Block, params: &[Param]) {
        let mut names = HashSet::new();
        walk::block_children(b, &mut |c| walk::names(c, &mut names));
        let mut own: HashSet<String> = params.iter().map(|p| p.name.name.clone()).collect();
        block_declared(b, &mut own);
        walk::block_children(b, &mut |c| declared(c, &mut own));
        self.mentions.extend(names.difference(&own).cloned());
    }

    fn add_fn(&mut self, f: &FnDecl) {
        match &f.body {
            Some(FnBody::Expr(e)) => self.add(e, &f.params),
            Some(FnBody::Block(b)) => self.add_block(b, &f.params),
            None => {}
        }
    }

    /// A type's members. Its own fields (and `fields`, a record's components) are in scope
    /// by name inside them, so those names aren't globals there.
    fn add_members(&mut self, members: &[Item], fields: &[Param]) {
        let mut own: HashSet<String> = fields.iter().map(|p| p.name.name.clone()).collect();
        for m in members {
            if let ItemKind::Field(f) = &m.kind {
                own.insert(f.name.name.clone());
            }
        }
        let mut inside = Unit::default();
        inside.add_members_inner(members);
        self.mentions
            .extend(inside.mentions.difference(&own).cloned());
    }

    fn add_members_inner(&mut self, members: &[Item]) {
        for m in members {
            match &m.kind {
                ItemKind::Function(f) => self.add_fn(f),
                ItemKind::Property(p) => self.add(&p.body, &[]),
                ItemKind::Constructor(c) => self.add_block(&c.body, &c.params),
                ItemKind::Field(f) => {
                    if let Some(init) = &f.init {
                        self.add(init, &[]);
                    }
                }
                _ => {}
            }
        }
    }
}

pub fn early_reads(file: &File) -> Vec<Diagnostic> {
    // Each function and each type, and what its code mentions, by the name the file's
    // statements call it: in a project's entry file, declarations have their full names.
    let key = |name: &Ident| crate::project::short(&name.name).to_string();
    let mut units: HashMap<String, Unit> = HashMap::new();
    for d in &file.decls {
        let TopDecl::Item(item) = d else { continue };
        match &item.kind {
            ItemKind::Function(f) => units.entry(key(&f.name)).or_default().add_fn(f),
            ItemKind::Record(r) => {
                let u = units.entry(key(&r.name)).or_default();
                u.add_members(&r.members, &r.params);
                u.implements(&r.implements);
                for p in &r.params {
                    if let Some(d) = &p.default {
                        u.add(d, &[]);
                    }
                }
            }
            ItemKind::Class(c) => {
                let u = units.entry(key(&c.name)).or_default();
                u.add_members(&c.members, &[]);
                u.implements(&c.implements);
            }
            ItemKind::Enum(e) => {
                let u = units.entry(key(&e.name)).or_default();
                u.add_members(&e.members, &[]);
                u.implements(&e.implements);
            }
            ItemKind::Interface(i) => {
                let u = units.entry(key(&i.name)).or_default();
                u.add_members(&i.members, &[]);
            }
            ItemKind::Extend(x) => {
                if let TypeKind::Named { path, .. } = &x.target.kind {
                    let u = units.entry(path.to_string()).or_default();
                    u.add_members(&x.members, &[]);
                    u.implements(&x.implements);
                }
            }
            _ => {}
        }
    }
    // The top-level statements, and where each top-level name is set.
    let stmts: Vec<&Stmt> = file
        .decls
        .iter()
        .filter_map(|d| match d {
            TopDecl::Stmt(s) => Some(s),
            _ => None,
        })
        .collect();
    let mut set_at: HashMap<String, (usize, Span)> = HashMap::new();
    for (i, s) in stmts.iter().enumerate() {
        if let StmtKind::Let { pat, .. } = &s.kind {
            let mut names = HashSet::new();
            pattern_names(pat, &mut names);
            for n in names {
                set_at.entry(n).or_insert((i, s.span));
            }
        }
    }
    if set_at.is_empty() {
        return Vec::new();
    }
    let mut diags = Vec::new();
    let mut reported: HashSet<String> = HashSet::new();
    for (i, s) in stmts.iter().enumerate() {
        let expr = match &s.kind {
            StmtKind::Let { init: Some(e), .. } => e,
            StmtKind::Expr { expr, .. } => expr,
            _ => continue,
        };
        let mut seen: HashSet<String> = HashSet::new();
        let mut todo: Vec<(String, String)> = Vec::new();
        let mut first = HashSet::new();
        walk::names(expr, &mut first);
        for n in first {
            if units.contains_key(&n) {
                todo.push((n.clone(), n));
            }
        }
        // Each entry: a function or type reached, and the one the statement names.
        while let Some((unit, via)) = todo.pop() {
            if !seen.insert(unit.clone()) {
                continue;
            }
            let Some(u) = units.get(&unit) else { continue };
            let mut mentions: Vec<&String> = u.mentions.iter().collect();
            mentions.sort();
            for name in mentions {
                if units.contains_key(name) {
                    todo.push((name.clone(), via.clone()));
                }
                let Some(&(at, _)) = set_at.get(name) else {
                    continue;
                };
                // A function shadows a global of the same name; it isn't one.
                if at < i || units.contains_key(name) || !reported.insert(name.clone()) {
                    continue;
                }
                let how = if unit == via {
                    format!("`{via}` reads `{name}`")
                } else {
                    format!("`{via}` reaches `{unit}`, which reads `{name}`")
                };
                diags.push(
                    Diagnostic::warning(
                        "C0236",
                        format!("{how} before its `let` has run"),
                        expr.span,
                    )
                    .with_label(format!("`{name}` isn't set yet here"))
                    .with_note(format!(
                        "top-level statements run in order: move the `let {name}` above this line"
                    )),
                );
            }
        }
    }
    diags
}
