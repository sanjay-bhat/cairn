//! Every class field is set before it can be read (decision 0017, error C0232).
//!
//! A field with no initialiser must be assigned by a statement directly in the constructor's
//! body, before any `return` and before `this` is used in any other way. Initialisers run
//! in order before the constructor, and can read only the fields above them that have
//! initialisers. The check is on the syntax tree: which names are fields, properties and
//! methods comes from the class's declarations.

use super::symbols::TypeDef;
use crate::diag::{Diagnostic, Span};
use crate::syntax::ast::*;
use crate::syntax::outline::type_str;
use std::collections::HashSet;

/// Checks a class's field initialisers and constructor.
pub fn check_class(c: &ClassDecl, def: &TypeDef, diags: &mut Vec<Diagnostic>) {
    let decls: Vec<&FieldDecl> = c
        .members
        .iter()
        .filter(|m| !m.is_static)
        .filter_map(|m| match &m.kind {
            ItemKind::Field(f) => Some(f),
            _ => None,
        })
        .collect();
    let fields: Vec<(&Ident, bool)> = decls.iter().map(|f| (&f.name, f.init.is_some())).collect();
    let written = |name: &str| {
        decls
            .iter()
            .find(|f| f.name.name == name)
            .map(|f| format!("{} {name} = ...;", type_str(&f.ty)))
            .unwrap_or_default()
    };
    let class = Class {
        fields: fields.iter().map(|(n, _)| n.name.as_str()).collect(),
        def,
    };

    // Initialisers: each sees only the fields above it that have initialisers.
    for m in c.members.iter().filter(|m| !m.is_static) {
        let ItemKind::Field(f) = &m.kind else {
            continue;
        };
        let Some(init) = &f.init else { continue };
        let pos = fields
            .iter()
            .position(|(n, _)| n.name == f.name.name)
            .unwrap_or(0);
        let unset: Vec<String> = fields
            .iter()
            .enumerate()
            .filter(|(j, (_, has_init))| *j >= pos || !has_init)
            .map(|(_, (n, _))| n.name.clone())
            .collect();
        let mut w = Walk::new(&class, unset, true);
        w.expr(init);
        if let Some((span, problem)) = w.found {
            diags.push(problem.initialiser_error(&f.name.name, span));
        }
    }

    let required: Vec<&Ident> = fields
        .iter()
        .filter(|(_, has_init)| !has_init)
        .map(|(n, _)| *n)
        .collect();
    let ctor = c.members.iter().find_map(|m| match &m.kind {
        ItemKind::Constructor(ctor) => Some(ctor),
        _ => None,
    });
    let Some(ctor) = ctor else {
        for f in required {
            diags.push(
                Diagnostic::error(
                    "C0232",
                    format!(
                        "`{}` has no initialiser, and `{}` has no constructor to set it",
                        f.name, c.name.name
                    ),
                    f.span,
                )
                .with_label("never set")
                .with_note(format!(
                    "give it an initialiser, as in `{}`, or add a constructor that sets it",
                    written(&f.name)
                )),
            );
        }
        return;
    };

    let mut w = Walk::new(
        &class,
        required.iter().map(|f| f.name.clone()).collect(),
        false,
    );
    w.scopes = vec![ctor.params.iter().map(|p| p.name.name.clone()).collect()];
    let tail = ctor.body.tail.as_deref();
    for s in &ctor.body.stmts {
        if w.unset.is_empty() || w.found.is_some() {
            break;
        }
        match &s.kind {
            StmtKind::Expr { expr, .. } => w.statement(expr),
            _ => w.stmt(s),
        }
    }
    if let Some(e) = tail {
        if !w.unset.is_empty() && w.found.is_none() {
            w.statement(e);
        }
    }
    if let Some((span, problem)) = w.found {
        diags.push(problem.constructor_error(span));
        return;
    }
    for name in &w.unset {
        let Some(f) = required.iter().find(|f| f.name == *name) else {
            continue;
        };
        let mut d = Diagnostic::error(
            "C0232",
            format!(
                "the constructor of `{}` never sets `{}`",
                c.name.name, f.name
            ),
            f.span,
        )
        .with_label("no initialiser, and not set by the constructor");
        d = match w.nested.iter().find(|n| *n == name) {
            Some(_) => d.with_note(format!(
                "it's only set inside an `if`, loop, `match` or lambda; set it with a statement directly in the constructor, as in `{} = if (...) a else b;`",
                f.name
            )),
            None => d.with_note(format!(
                "add `this.{} = ...;` at the start of the constructor, or give it an initialiser, as in `{}`",
                f.name,
                written(&f.name)
            )),
        };
        diags.push(d);
    }
}

struct Class<'a> {
    fields: Vec<&'a str>,
    def: &'a TypeDef,
}

impl Class<'_> {
    fn is_field(&self, name: &str) -> bool {
        self.fields.contains(&name)
    }

    /// A property, or a method that isn't static: using one uses `this`.
    fn uses_this(&self, name: &str) -> bool {
        self.def.properties.iter().any(|(p, _)| p == name)
            || self
                .def
                .methods
                .iter()
                .any(|m| m.name == name && !m.is_static)
    }
}

enum Problem {
    /// A field read before it's set.
    Read(String),
    /// `thing` (`this`, a property or an instance method) used while `unset` isn't set.
    UseThis { thing: String, unset: String },
    /// A `return` while the field is unset.
    Return(String),
}

impl Problem {
    fn constructor_error(self, span: Span) -> Diagnostic {
        let note = "set every field without an initialiser first, with statements directly in the constructor's body";
        match self {
            Problem::Read(f) => {
                Diagnostic::error("C0232", format!("`{f}` is read before it's set"), span)
                    .with_label("not set yet")
                    .with_note(note)
            }
            Problem::UseThis { thing, unset } => Diagnostic::error(
                "C0232",
                format!("{thing} is used before `{unset}` is set"),
                span,
            )
            .with_label(format!("`{unset}` isn't set yet"))
            .with_note(note),
            Problem::Return(f) => Diagnostic::error(
                "C0232",
                format!("the constructor returns before setting `{f}`"),
                span,
            )
            .with_label(format!("`{f}` isn't set yet"))
            .with_note(note),
        }
    }

    fn initialiser_error(self, field: &str, span: Span) -> Diagnostic {
        let note = "initialisers run in order, before the constructor; they can read only the fields above them that have initialisers";
        match self {
            Problem::Read(f) => Diagnostic::error(
                "C0232",
                format!("the initialiser of `{field}` reads `{f}`, which isn't set yet"),
                span,
            )
            .with_label("not set yet")
            .with_note(note),
            Problem::UseThis { thing, .. } => Diagnostic::error(
                "C0232",
                format!("the initialiser of `{field}` can't use {thing}"),
                span,
            )
            .with_label("uses `this`")
            .with_note(note),
            Problem::Return(_) => Diagnostic::error("C0232", "an initialiser can't `return`", span),
        }
    }
}

/// Walks code in the constructor (or an initialiser) in evaluation order, looking for the
/// first use of a field that isn't set.
struct Walk<'a> {
    class: &'a Class<'a>,
    /// Fields not set yet.
    unset: Vec<String>,
    /// In an initialiser, `this`, properties and methods are never allowed.
    initialiser: bool,
    /// Local names, which hide fields.
    scopes: Vec<HashSet<String>>,
    /// Unset fields assigned in nested code, which doesn't count; for the error's note.
    nested: Vec<String>,
    found: Option<(Span, Problem)>,
}

impl<'a> Walk<'a> {
    fn new(class: &'a Class<'a>, unset: Vec<String>, initialiser: bool) -> Walk<'a> {
        Walk {
            class,
            unset,
            initialiser,
            scopes: vec![HashSet::new()],
            nested: Vec::new(),
            found: None,
        }
    }

    fn report(&mut self, span: Span, p: Problem) {
        if self.found.is_none() {
            self.found = Some((span, p));
        }
    }

    fn local(&self, name: &str) -> bool {
        self.scopes.iter().any(|s| s.contains(name))
    }

    fn bind(&mut self, name: &str) {
        if let Some(s) = self.scopes.last_mut() {
            s.insert(name.to_string());
        }
    }

    fn bind_pattern(&mut self, p: &Pattern) {
        match &p.kind {
            PatternKind::Name(id) => self.bind(&id.name),
            PatternKind::Tuple(ps) => ps.iter().for_each(|p| self.bind_pattern(p)),
            PatternKind::Case { args: Some(ps), .. } => {
                ps.iter().for_each(|p| self.bind_pattern(p))
            }
            _ => {}
        }
    }

    /// The field an assignment target names: `f` (not hidden by a local) or `this.f`.
    fn target_field(&self, target: &Expr) -> Option<String> {
        match &target.kind {
            ExprKind::Name(id) if !self.local(&id.name) && self.class.is_field(&id.name) => {
                Some(id.name.clone())
            }
            ExprKind::Field { base, name }
                if matches!(base.kind, ExprKind::This) && self.class.is_field(&name.name) =>
            {
                Some(name.name.clone())
            }
            _ => None,
        }
    }

    /// A statement directly in the constructor's body: an assignment here sets the field.
    fn statement(&mut self, e: &Expr) {
        if let ExprKind::Assign {
            op: AssignOp::Set,
            target,
            value,
        } = &e.kind
        {
            if let Some(f) = self.target_field(target) {
                self.expr(value);
                self.unset.retain(|u| *u != f);
                return;
            }
        }
        self.expr(e);
    }

    /// Something that needs `this`, while some field isn't set.
    fn this_use(&mut self, thing: String, span: Span) {
        if self.initialiser || !self.unset.is_empty() {
            let unset = self.unset.first().cloned().unwrap_or_default();
            self.report(span, Problem::UseThis { thing, unset });
        }
    }

    fn name_use(&mut self, id: &Ident) {
        if self.local(&id.name) {
            return;
        }
        if self.class.is_field(&id.name) {
            if self.unset.contains(&id.name) {
                self.report(id.span, Problem::Read(id.name.clone()));
            }
        } else if self.class.uses_this(&id.name) {
            self.this_use(format!("`{}`", id.name), id.span);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let { pat, init, .. } => {
                if let Some(e) = init {
                    self.expr(e);
                }
                self.bind_pattern(pat);
            }
            StmtKind::Expr { expr, .. } => self.expr(expr),
            StmtKind::Item(_) => {}
        }
    }

    fn block(&mut self, b: &Block) {
        self.scopes.push(HashSet::new());
        for s in &b.stmts {
            self.stmt(s);
        }
        if let Some(t) = &b.tail {
            self.expr(t);
        }
        self.scopes.pop();
    }

    fn expr(&mut self, e: &Expr) {
        if self.found.is_some() {
            return;
        }
        match &e.kind {
            ExprKind::Lit(Lit::Str(segs)) => {
                for s in segs {
                    if let StrSegment::Expr { expr, .. } = s {
                        self.expr(expr);
                    }
                }
            }
            ExprKind::Lit(_) | ExprKind::Break | ExprKind::Continue | ExprKind::Error => {}
            ExprKind::Name(id) => self.name_use(id),
            ExprKind::This => self.this_use("`this`".into(), e.span),
            ExprKind::Field { base, name } | ExprKind::OptField { base, name, .. } => {
                if matches!(base.kind, ExprKind::This) {
                    if self.class.is_field(&name.name) {
                        if self.unset.contains(&name.name) {
                            self.report(name.span, Problem::Read(name.name.clone()));
                        }
                    } else {
                        self.this_use(format!("`this.{}`", name.name), e.span);
                    }
                } else {
                    self.expr(base);
                }
            }
            ExprKind::Generic { base, .. } => self.expr(base),
            ExprKind::Call { callee, args } => {
                self.expr(callee);
                for a in args {
                    self.expr(&a.value);
                }
            }
            ExprKind::Index { base, index } => {
                self.expr(base);
                self.expr(index);
            }
            ExprKind::Unary { expr, .. } | ExprKind::Try(expr) | ExprKind::Await(expr) => {
                self.expr(expr)
            }
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::Assign { op, target, value } => {
                match (op, self.target_field(target)) {
                    // Assigning isn't reading, but a nested assignment doesn't count as
                    // setting the field either.
                    (AssignOp::Set, Some(f)) => {
                        self.expr(value);
                        if self.unset.contains(&f) {
                            self.nested.push(f);
                        }
                    }
                    _ => {
                        self.expr(target);
                        self.expr(value);
                    }
                }
            }
            ExprKind::IncDec { target, .. } => self.expr(target),
            ExprKind::If {
                cond,
                then,
                otherwise,
            } => {
                self.scopes.push(HashSet::new());
                self.expr(cond);
                self.expr(then);
                self.scopes.pop();
                if let Some(o) = otherwise {
                    self.expr(o);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                for arm in arms {
                    self.scopes.push(HashSet::new());
                    self.bind_pattern(&arm.pat);
                    if let Some(g) = &arm.guard {
                        self.expr(g);
                    }
                    self.expr(&arm.body);
                    self.scopes.pop();
                }
            }
            ExprKind::Block(b) => self.block(b),
            ExprKind::While { cond, body } => {
                self.scopes.push(HashSet::new());
                self.expr(cond);
                self.expr(body);
                self.scopes.pop();
            }
            ExprKind::For {
                init,
                cond,
                step,
                body,
            } => {
                self.scopes.push(HashSet::new());
                if let Some(s) = init {
                    self.stmt(s);
                }
                if let Some(c) = cond {
                    self.expr(c);
                }
                self.expr(body);
                if let Some(s) = step {
                    self.expr(s);
                }
                self.scopes.pop();
            }
            ExprKind::Foreach {
                pat, iter, body, ..
            } => {
                self.expr(iter);
                self.scopes.push(HashSet::new());
                self.bind_pattern(pat);
                self.expr(body);
                self.scopes.pop();
            }
            ExprKind::Return(value) => {
                if let Some(v) = value {
                    self.expr(v);
                }
                if let Some(f) = self.unset.first().cloned() {
                    self.report(e.span, Problem::Return(f));
                }
            }
            ExprKind::Lambda { params, body } => {
                self.scopes
                    .push(params.iter().map(|p| p.name.name.clone()).collect());
                self.expr(body);
                self.scopes.pop();
            }
            ExprKind::List(es) | ExprKind::Tuple(es) => es.iter().for_each(|e| self.expr(e)),
            ExprKind::Map(pairs) => {
                for (k, v) in pairs {
                    self.expr(k);
                    self.expr(v);
                }
            }
            ExprKind::Range { start, end, .. } => {
                if let Some(s) = start {
                    self.expr(s);
                }
                if let Some(e) = end {
                    self.expr(e);
                }
            }
            ExprKind::Is { expr, pat } => {
                self.expr(expr);
                // Bound from here on, as far as hiding fields goes.
                self.bind_pattern(pat);
            }
            ExprKind::With { base, fields } => {
                self.expr(base);
                for (_, v) in fields {
                    self.expr(v);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::check::check_file;
    use crate::syntax::parse_file;

    fn codes(src: &str) -> Vec<(String, String)> {
        let (file, _) = parse_file(src);
        check_file(&file, src)
            .into_iter()
            .filter(|d| d.code == "C0232")
            .map(|d| (d.code.to_string(), d.message))
            .collect()
    }

    #[test]
    fn fields_set_at_the_top_are_fine() {
        let src = "class A {
            string name;
            int n = 1;
            int m = n + 1;
            public A(string name) {
                let upper = name;
                this.name = upper;
                Show();
                if (n > 0) { return; }
            }
            void Show() => Console.Print(name);
        }";
        assert!(codes(src).is_empty(), "{:?}", codes(src));
    }

    #[test]
    fn a_field_set_only_inside_an_if_is_never_set() {
        let src =
            "class A { string s; public A(bool b) { if (b) { s = \"x\"; } else { s = \"y\"; } } }";
        let errs = codes(src);
        assert_eq!(errs.len(), 1);
        assert!(errs[0].1.contains("never sets `s`"), "{errs:?}");
    }

    #[test]
    fn using_this_too_early() {
        let cases = [
            ("class A { string s; public A() { Show(); s = \"\"; } void Show() {} }", "`Show` is used before `s` is set"),
            ("class A { string s; public A() { Console.Print(s); s = \"\"; } }", "`s` is read before"),
            ("class A { string s; public A() { let t = this; s = \"\"; } }", "`this` is used before"),
            ("class A { string s; public A() { return; } }", "returns before setting `s`"),
            ("class A { string s; int n; public A() { s = \"\"; n = s.Length + P; } int P => 1; }", "`P` is used before `n`"),
            ("class A { string s; }", "no constructor"),
            ("class A { int a = b; int b = 1; }", "reads `b`"),
            ("class A { int a = F(); int F() => 1; }", "can't use `F`"),
        ];
        for (src, want) in cases {
            let errs = codes(src);
            assert_eq!(errs.len(), 1, "{src}: {errs:?}");
            assert!(errs[0].1.contains(want), "{src}: {errs:?}");
        }
    }

    #[test]
    fn locals_and_static_methods_dont_count() {
        let src = "class A {
            string s;
            public A(string s) {
                Console.Print(s);
                let n = Twice(2);
                this.s = s;
            }
            static int Twice(int x) => x * 2;
        }";
        assert!(codes(src).is_empty(), "{:?}", codes(src));
    }
}
