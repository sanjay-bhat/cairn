//! A top-level name read before its `let` has run (C0236).
//!
//! Top-level statements run in order, and a top-level `let` is a global that isn't set until
//! its statement runs. A statement that calls a function which reads a later one is an error
//! (decision 0141): the call is made there and then, by the statement or by what it calls.
//! Those calls are followed by what the checker found each name to mean, and only outside
//! lambdas, so one that is reported is there.
//!
//! What a statement only names, a function handed to another or kept, may be called before the
//! `let` or after it. That is a warning, found by names and not by types, and the built program
//! panics with the name if it does happen (`Gen::guard_early_reads`).

use super::ty::Ty;
use super::{Locals, Named, Types};
use crate::diag::{Diagnostic, Edit, Span};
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

/// A top-level name: which statement gives it its value, and how it is declared.
struct TopName {
    name: String,
    /// The position of its statement among the file's.
    nth: usize,
    at: Span,
    mutable: bool,
}

impl TopName {
    fn word(&self) -> &'static str {
        match self.mutable {
            true => "var",
            false => "let",
        }
    }
}

fn pattern_idents<'a>(p: &'a Pattern, out: &mut Vec<&'a Ident>) {
    match &p.kind {
        PatternKind::Name(id) if id.name != "_" => out.push(id),
        PatternKind::Tuple(ps) | PatternKind::List { items: ps, .. } => {
            ps.iter().for_each(|p| pattern_idents(p, out))
        }
        PatternKind::Case { args: Some(ps), .. } => ps.iter().for_each(|p| pattern_idents(p, out)),
        _ => {}
    }
}

fn statements(file: &File) -> Vec<&Stmt> {
    let all = file.decls.iter().filter_map(|d| match d {
        TopDecl::Stmt(s) => Some(s),
        _ => None,
    });
    all.collect()
}

/// The names the file's top-level statements declare, in order: not a case's, `let (a, Only) =`.
fn top_names(stmts: &[&Stmt], locals: &Locals) -> Vec<TopName> {
    let declared: HashSet<(u32, u32)> = locals.defs.iter().map(|d| place(d.span)).collect();
    let mut out = Vec::new();
    for (nth, s) in stmts.iter().enumerate() {
        let StmtKind::Let { pat, mutable, .. } = &s.kind else {
            continue;
        };
        let mut ids = Vec::new();
        pattern_idents(pat, &mut ids);
        ids.retain(|id| declared.contains(&place(id.span)));
        out.extend(ids.into_iter().map(|id| TopName {
            name: id.name.clone(),
            nth,
            at: id.span,
            mutable: *mutable,
        }));
    }
    out
}

/// A top-level name declared twice (C0211): functions would read the last of them, whichever
/// ran, and the statements the nearest. `taken` says what else of the file has a name.
pub(super) fn twice(
    file: &File,
    locals: &Locals,
    types: &Types,
    taken: impl Fn(&str) -> Option<&'static str>,
) -> Vec<Diagnostic> {
    let stmts = statements(file);
    let mut first: HashMap<String, TopName> = HashMap::new();
    let mut diags = Vec::new();
    for n in top_names(&stmts, locals) {
        let d = Diagnostic::error("C0211", format!("`{}` is declared twice", n.name), n.at);
        if let Some(what) = taken(&n.name) {
            diags.push(
                d.with_label(format!("{what} of this file has this name"))
                    .with_note(
                        "a top-level name, a function and a type of one file can't share a name",
                    ),
            );
            continue;
        }
        let Some(before) = first.get(&n.name) else {
            first.insert(n.name.clone(), n);
            continue;
        };
        let d = d.with_label("second declaration").with_note(format!(
            "a top-level name is declared once; to give it another value, make the first a `var` and write `{} = ...;` here",
            n.name
        ));
        diags.push(match set_again(stmts[before.nth], stmts[n.nth], types) {
            Some(edits) => d.with_fix("give it another value instead", edits),
            None => d,
        });
    }
    diags
}

/// What turns `let x = 1; let x = 2;` into `var x = 1; x = 2;`, if both are that simple and
/// of one type.
fn set_again(first: &Stmt, second: &Stmt, types: &Types) -> Option<Vec<Edit>> {
    let parts = |s: &Stmt| match &s.kind {
        StmtKind::Let {
            mutable,
            pat,
            ty,
            init: Some(e),
            public: false,
            private: false,
            scoped: false,
            otherwise: None,
        } if matches!(pat.kind, PatternKind::Name(_)) => {
            Some((*mutable, pat.span, ty.is_some(), types.of(e)))
        }
        _ => None,
    };
    let (mutable, _, _, was) = parts(first)?;
    let (_, at, written, is) = parts(second)?;
    if written || was != is || is.has_unknown() {
        return None;
    }
    let mut edits = vec![Edit {
        span: Span {
            start: second.span.start,
            end: at.start,
        },
        replacement: String::new(),
    }];
    if !mutable {
        let start = first.span.start;
        edits.push(Edit {
            span: Span {
                start,
                end: start + "let".len() as u32,
            },
            replacement: "var".into(),
        });
    }
    Some(edits)
}

/// Something of the file's that runs when it is called: a function, a member of a type, or
/// what making a value of a class runs.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Callee {
    Fn(String),
    Member(String, String),
    Make(String),
}

impl Callee {
    fn said(&self) -> String {
        match self {
            Callee::Fn(n) | Callee::Make(n) => crate::project::short(n).to_string(),
            Callee::Member(t, n) => format!("{}.{n}", crate::project::short(t)),
        }
    }
}

/// A place that may run a `Callee`: only named there, called, or called and waited for.
struct Mention {
    of: Callee,
    at: Span,
    called: bool,
    awaited: bool,
}

/// What a piece of code does as it runs, outside any lambda.
#[derive(Default)]
struct Found {
    /// Where each local or top-level name it reads is declared.
    reads: Vec<Span>,
    mentions: Vec<Mention>,
    /// It gives a stream, and nothing of it runs until that is read.
    yields: bool,
}

struct Code {
    found: Found,
    is_async: bool,
    is_property: bool,
}

impl Code {
    /// Whether all of it has run where `m` is over. An `async` call that isn't waited for goes
    /// on after the statement that made it.
    fn runs_at(&self, m: &Mention) -> bool {
        !self.found.yields && (self.is_property || m.called) && (!self.is_async || m.awaited)
    }
}

struct Follow<'a> {
    types: &'a Types,
    /// Where each use of a local or a top-level name was declared, by where it is.
    uses: HashMap<(u32, u32), Span>,
    named: HashMap<(u32, u32), &'a Named>,
    /// The type whose `From` a `?` turns its error with, by where the `?` is.
    turns: HashMap<(u32, u32), String>,
}

fn place(s: Span) -> (u32, u32) {
    (s.start, s.end)
}

impl Follow<'_> {
    fn callee(&self, e: &Expr) -> Option<Callee> {
        match &e.kind {
            ExprKind::Name(id) => match self.named.get(&place(id.span))? {
                Named::Func(n) => Some(Callee::Fn(n.clone())),
                Named::Type(n) => Some(Callee::Make(n.clone())),
                Named::Member(t, n) => Some(Callee::Member(t.clone(), n.clone())),
                Named::Case(..) => None,
            },
            ExprKind::Field { base, name } | ExprKind::OptField { base, name, .. } => {
                let of = match self.types.at(base.span) {
                    Ty::Option(t) if matches!(e.kind, ExprKind::OptField { .. }) => *t,
                    t => t,
                };
                match of {
                    Ty::Named(t, _) | Ty::TypeName(t) => Some(Callee::Member(t, name.name.clone())),
                    _ => None,
                }
            }
            ExprKind::Generic { base, .. } => self.callee(base),
            _ => None,
        }
    }

    fn walk(&self, e: &Expr, awaited: bool, out: &mut Found) {
        let mention = |callee: Option<Callee>, called: bool, out: &mut Found| {
            out.mentions.extend(callee.map(|of| Mention {
                of,
                at: e.span,
                called,
                awaited,
            }));
        };
        match &e.kind {
            ExprKind::Lambda { .. } => {}
            ExprKind::Await(inner) => self.walk(inner, true, out),
            // `F()?` may call the `From` of what the function fails with.
            ExprKind::Try(inner) => {
                self.walk(inner, false, out);
                let from = |t: &String| Callee::Member(t.clone(), "From".into());
                mention(self.turns.get(&place(e.span)).map(from), true, out);
            }
            ExprKind::Name(id) => match self.uses.get(&place(id.span)) {
                Some(def) => out.reads.push(*def),
                None => mention(self.callee(e), false, out),
            },
            ExprKind::Call { callee, args } => {
                let of = self.callee(callee);
                match (&callee.kind, &of) {
                    // What is called is counted with the call.
                    (ExprKind::Name(_) | ExprKind::Generic { .. }, Some(_)) => {}
                    (ExprKind::Field { base, .. } | ExprKind::OptField { base, .. }, Some(_)) => {
                        self.walk(base, false, out)
                    }
                    _ => self.walk(callee, false, out),
                }
                args.iter().for_each(|a| self.walk(&a.value, false, out));
                mention(of, true, out);
            }
            // `x = 1` gives `x` a value, and doesn't read it.
            ExprKind::Assign {
                op: AssignOp::Set,
                target,
                value,
            } if matches!(target.kind, ExprKind::Name(_)) => self.walk(value, false, out),
            _ => {
                out.yields |= matches!(e.kind, ExprKind::Yield(_));
                walk::children(e, &mut |c| self.walk(c, false, out));
                if matches!(e.kind, ExprKind::Field { .. } | ExprKind::OptField { .. }) {
                    mention(self.callee(e), false, out);
                }
            }
        }
    }

    fn function(&self, f: &FnDecl) -> Option<Code> {
        let mut found = Found::default();
        match f.body.as_ref()? {
            FnBody::Expr(e) => self.walk(e, false, &mut found),
            FnBody::Block(b) => walk::block_children(b, &mut |c| self.walk(c, false, &mut found)),
        }
        Some(Code {
            found,
            is_async: f.is_async,
            is_property: false,
        })
    }

    fn members(&self, owner: &str, members: &[Item], out: &mut HashMap<Callee, Code>) {
        let mut made = Found::default();
        for m in members {
            let member = |name: &Ident| Callee::Member(owner.to_string(), name.name.clone());
            match &m.kind {
                ItemKind::Function(f) => {
                    out.extend(self.function(f).map(|c| (member(&f.name), c)));
                }
                ItemKind::Property(p) => {
                    let mut found = Found::default();
                    self.walk(&p.body, false, &mut found);
                    let code = Code {
                        found,
                        is_async: false,
                        is_property: true,
                    };
                    out.insert(member(&p.name), code);
                }
                ItemKind::Constructor(c) => {
                    walk::block_children(&c.body, &mut |c| self.walk(c, false, &mut made))
                }
                ItemKind::Field(f) => {
                    if let Some(e) = &f.init {
                        self.walk(e, false, &mut made);
                    }
                }
                _ => {}
            }
        }
        if !made.reads.is_empty() || !made.mentions.is_empty() {
            let code = Code {
                found: made,
                is_async: false,
                is_property: false,
            };
            out.insert(Callee::Make(owner.to_string()), code);
        }
    }

    /// The file's code, by what runs it. An interface's defaults are left out: which type's
    /// method a call of one runs isn't known here.
    fn code(&self, file: &File, full: impl Fn(&str) -> String) -> HashMap<Callee, Code> {
        let mut out = HashMap::new();
        for d in &file.decls {
            let TopDecl::Item(item) = d else { continue };
            match &item.kind {
                ItemKind::Function(f) => {
                    out.extend(
                        self.function(f)
                            .map(|c| (Callee::Fn(f.name.name.clone()), c)),
                    );
                }
                ItemKind::Record(r) => self.members(&r.name.name, &r.members, &mut out),
                ItemKind::Class(c) => self.members(&c.name.name, &c.members, &mut out),
                ItemKind::Enum(e) => self.members(&e.name.name, &e.members, &mut out),
                ItemKind::Extend(x) => {
                    if let TypeKind::Named { path, .. } = &x.target.kind {
                        self.members(&full(&path.to_string()), &x.members, &mut out);
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// The reads that are certain: by a call that a statement makes, or that what it calls makes,
/// of a name whose `let` is that statement or a later one.
fn certain(
    file: &File,
    names: &[TopName],
    stmts: &[&Stmt],
    follow: &Follow,
    full: impl Fn(&str) -> String,
) -> (Vec<Diagnostic>, HashSet<String>) {
    let code = follow.code(file, full);
    let by_place: HashMap<(u32, u32), &TopName> = names.iter().map(|n| (place(n.at), n)).collect();
    let mut diags = Vec::new();
    let mut told = HashSet::new();
    for (i, s) in stmts.iter().enumerate() {
        let mut found = Found::default();
        walk::stmt_children(s, &mut |e| follow.walk(e, false, &mut found));
        let mut seen: HashSet<&Callee> = HashSet::new();
        for first in &found.mentions {
            let mut todo = vec![first];
            while let Some(m) = todo.pop() {
                let Some((of, c)) = code.get_key_value(&m.of).filter(|(_, c)| c.runs_at(m)) else {
                    continue;
                };
                if !seen.insert(of) {
                    continue;
                }
                todo.extend(&c.found.mentions);
                for n in c
                    .found
                    .reads
                    .iter()
                    .filter_map(|at| by_place.get(&place(*at)))
                {
                    if n.nth < i || !told.insert(n.name.clone()) {
                        continue;
                    }
                    let (name, word, via) = (&n.name, n.word(), first.of.said());
                    let how = if m.of == first.of {
                        format!("`{via}` reads `{name}`")
                    } else {
                        format!("`{via}` reaches `{}`, which reads `{name}`", m.of.said())
                    };
                    let note = if n.nth == i {
                        format!("this statement is what gives `{name}` its value: hand `{via}` what it needs instead")
                    } else {
                        format!("top-level statements run in order: move the `{word} {name}` above this line")
                    };
                    diags.push(
                        Diagnostic::error(
                            "C0236",
                            format!("{how} before its `{word}` has run"),
                            first.at,
                        )
                        .with_label(format!("`{name}` isn't set yet here"))
                        .with_note(note),
                    );
                }
            }
        }
    }
    (diags, told)
}

/// Whose `From` each `?` of `conversions` calls, among the types this file says one for.
fn turns(
    file: &File,
    conversions: &[(Span, Span)],
    full: &impl Fn(&str) -> String,
) -> HashMap<(u32, u32), String> {
    let mut from: HashMap<(u32, u32), String> = HashMap::new();
    for d in &file.decls {
        let TopDecl::Item(item) = d else { continue };
        let (owner, members) = match &item.kind {
            ItemKind::Record(r) => (r.name.name.clone(), &r.members),
            ItemKind::Class(c) => (c.name.name.clone(), &c.members),
            ItemKind::Enum(e) => (e.name.name.clone(), &e.members),
            ItemKind::Extend(x) => match &x.target.kind {
                TypeKind::Named { path, .. } => (full(&path.to_string()), &x.members),
                _ => continue,
            },
            _ => continue,
        };
        for m in members {
            match &m.kind {
                ItemKind::Function(f) if f.name.name == "From" => {
                    from.insert(place(f.name.span), owner.clone());
                }
                _ => {}
            }
        }
    }
    let known = |(at, of): &(Span, Span)| Some((place(*at), from.get(&place(*of))?.clone()));
    conversions.iter().filter_map(known).collect()
}

pub(super) fn early_reads(
    file: &File,
    locals: &Locals,
    types: &Types,
    conversions: &[(Span, Span)],
    full: impl Fn(&str) -> String,
) -> Vec<Diagnostic> {
    // The top-level statements, and where each top-level name is set.
    let stmts = statements(file);
    let names = top_names(&stmts, locals);
    if names.is_empty() {
        return Vec::new();
    }
    let follow = Follow {
        types,
        uses: locals.uses.iter().map(|(u, d)| (place(*u), *d)).collect(),
        named: locals.names.iter().map(|(u, n)| (place(*u), n)).collect(),
        turns: turns(file, conversions, &full),
    };
    let (mut diags, mut reported) = certain(file, &names, &stmts, &follow, full);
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
    let mut set_at: HashMap<&str, &TopName> = HashMap::new();
    for n in &names {
        set_at.entry(&n.name).or_insert(n);
    }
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
                let Some(set) = set_at.get(name.as_str()) else {
                    continue;
                };
                // A function shadows a global of the same name; it isn't one.
                if set.nth < i || units.contains_key(name) || !reported.insert(name.clone()) {
                    continue;
                }
                let how = if unit == via {
                    format!("`{via}` uses `{name}`")
                } else {
                    format!("`{via}` reaches `{unit}`, which uses `{name}`")
                };
                let word = set.word();
                diags.push(
                    Diagnostic::warning(
                        "C0236",
                        format!("{how}, whose `{word}` hasn't run yet"),
                        expr.span,
                    )
                    .with_label(format!("`{name}` isn't set yet here"))
                    .with_note(format!(
                        "until then, reading `{name}` panics and what it is given is lost: move the `{word} {name}` above this line"
                    )),
                );
            }
        }
    }
    diags
}
