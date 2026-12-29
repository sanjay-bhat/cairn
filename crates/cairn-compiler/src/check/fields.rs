//! Every class field is set before it can be read (decision 0017, error C0232).
//!
//! A field with no initialiser must be assigned by a statement directly in the constructor's
//! body, before any `return` and before `this` is used in any other way. Initialisers run
//! in order before the constructor, and can read only the fields above them that have
//! initialisers.
//!
//! Which names are fields, properties, methods or locals isn't worked out again here: the
//! checker records what each name resolved to (`Resolved`), so this sees exactly the scopes
//! it used, including where names bound by `is` are visible.

use super::symbols::TypeDef;
use super::Resolved;
use crate::diag::{Diagnostic, Span};
use crate::syntax::ast::*;
use crate::syntax::outline::type_str;
use std::collections::{BTreeSet, HashMap, HashSet};

type Resolutions = HashMap<(u32, u32), Resolved>;

/// `var last;`: a field whose type nobody wrote has been told so, and what to write next to
/// its name can't be said before that.
fn untyped(f: &FieldDecl) -> bool {
    matches!(f.ty.kind, TypeKind::Unknown)
}

/// Fields declared in a record's or enum's body: nothing would ever set one without an
/// initialiser, and Cairn has no static state.
pub fn check_body_fields(name: &str, what: &str, members: &[Item], diags: &mut Vec<Diagnostic>) {
    for m in members {
        let ItemKind::Field(f) = &m.kind else {
            continue;
        };
        if m.is_static {
            diags.push(static_field(f));
        } else if f.init.is_none() && !untyped(f) {
            diags.push(
                Diagnostic::error(
                    "C0232",
                    format!(
                        "`{}` has no initialiser, and {what} has no constructor to set it",
                        f.name.name
                    ),
                    f.name.span,
                )
                .with_label("never set")
                .with_note(format!(
                    "`{name}` is {what}: put the field in its parameters, or give it an initialiser"
                )),
            );
        }
    }
}

fn static_field(f: &FieldDecl) -> Diagnostic {
    Diagnostic::error(
        "C0232",
        format!("`{}` can't be `static`", f.name.name),
        f.name.span,
    )
    .with_label("a static field")
    .with_note("Cairn has no static state: make it an instance field, or a top-level `let`")
}

/// Checks a class's field initialisers and constructor.
pub fn check_class(
    c: &ClassDecl,
    def: &TypeDef,
    resolved: &Resolutions,
    diags: &mut Vec<Diagnostic>,
) {
    let mut decls: Vec<&FieldDecl> = Vec::new();
    for m in &c.members {
        if let ItemKind::Field(f) = &m.kind {
            if m.is_static {
                diags.push(static_field(f));
            } else {
                decls.push(f);
            }
        }
    }
    let written = |f: &FieldDecl| format!("{} {} = ...;", type_str(&f.ty), f.name.name);
    let ctors: Vec<&CtorDecl> = c
        .members
        .iter()
        .filter_map(|m| match &m.kind {
            ItemKind::Constructor(ctor) => Some(ctor),
            _ => None,
        })
        .collect();
    for extra in ctors.iter().skip(1) {
        diags.push(
            Diagnostic::error(
                "C0211",
                format!("`{}` has more than one constructor", c.name.name),
                extra.name.span,
            )
            .with_label("second constructor")
            .with_note("a class has one constructor; give parameters default values instead"),
        );
    }
    // Each field by its place, so that a class of thousands doesn't have a list of names
    // copied or read through for each of them. Of two with one name, the first.
    let mut places: HashMap<&str, usize> = HashMap::new();
    for (i, f) in decls.iter().enumerate() {
        places.entry(&f.name.name).or_insert(i);
    }
    let class = Class {
        names: decls.iter().map(|f| f.name.name.as_str()).collect(),
        static_methods: def
            .methods
            .iter()
            .filter(|m| m.is_static)
            .map(|m| m.name.as_str())
            .collect(),
        places,
        resolved,
    };

    // Initialisers: each sees only the fields above it that have initialisers.
    let mut w = Walk::new(&class, class.places.values().copied().collect(), true);
    for (pos, f) in decls.iter().enumerate() {
        let Some(init) = &f.init else { continue };
        w.nested.clear();
        w.expr(init);
        if let Some((span, problem)) = w.found.take() {
            diags.push(problem.initialiser_error(&f.name.name, span));
        }
        w.unset.remove(&pos);
    }

    let required: Vec<&&FieldDecl> = decls
        .iter()
        .filter(|f| f.init.is_none() && !untyped(f))
        .collect();
    let Some(ctor) = ctors.first() else {
        for f in required {
            diags.push(
                Diagnostic::error(
                    "C0232",
                    format!(
                        "`{}` has no initialiser, and `{}` has no constructor to set it",
                        f.name.name, c.name.name
                    ),
                    f.name.span,
                )
                .with_label("never set")
                .with_note(format!(
                    "give it an initialiser, as in `{}`, or add a constructor that sets it",
                    written(f)
                )),
            );
        }
        return;
    };

    let mut w = Walk::new(
        &class,
        required
            .iter()
            .filter_map(|f| class.places.get(f.name.name.as_str()).copied())
            .collect(),
        false,
    );
    for s in &ctor.body.stmts {
        if w.unset.is_empty() || w.found.is_some() {
            break;
        }
        match &s.kind {
            StmtKind::Expr { expr, .. } => w.statement(expr),
            _ => w.stmt(s),
        }
    }
    if let Some(e) = &ctor.body.tail {
        if !w.unset.is_empty() && w.found.is_none() {
            w.statement(e);
        }
    }
    if let Some((span, problem)) = w.found {
        diags.push(problem.constructor_error(span));
        return;
    }
    let mut nested: HashMap<usize, (Span, Inside)> = HashMap::new();
    for (at, span, inside) in &w.nested {
        nested.entry(*at).or_insert((*span, *inside));
    }
    for at in &w.unset {
        let decl = decls[*at];
        let f = &decl.name;
        let message = format!(
            "the constructor of `{}` never sets `{}`",
            c.name.name, f.name
        );
        let d = match nested.get(at) {
            // Point at the assignment that doesn't count, and say what to do instead.
            Some((span, inside)) => {
                let advice = match inside {
                    Inside::If => format!(
                        "choose the value in one statement: `{} = if (...) a else b;`",
                        f.name
                    ),
                    Inside::Match => format!(
                        "choose the value in one statement: `{} = match ... {{ ... }};`",
                        f.name
                    ),
                    _ => "move the assignment out, directly into the constructor's body".into(),
                };
                Diagnostic::error("C0232", message, *span)
                    .with_label(format!("inside {}, so it doesn't count", inside.name()))
                    .with_note(format!(
                        "a field without an initialiser must be set by a statement directly in the constructor's body; {advice}"
                    ))
            }
            None => Diagnostic::error("C0232", message, f.span)
                .with_label("no initialiser, and not set by the constructor")
                .with_note(format!(
                    "add `this.{} = ...;` at the start of the constructor, or give it an initialiser, as in `{}`",
                    f.name,
                    written(decl)
                )),
        };
        diags.push(d);
    }
}

struct Class<'a> {
    /// The fields' names, in the order they are written, and each one's place.
    names: Vec<&'a str>,
    places: HashMap<&'a str, usize>,
    static_methods: HashSet<&'a str>,
    resolved: &'a Resolutions,
}

impl Class<'_> {
    fn field(&self, name: &str) -> Option<usize> {
        self.places.get(name).copied()
    }

    fn resolved(&self, id: &Ident) -> Option<Resolved> {
        self.resolved.get(&(id.span.start, id.span.end)).copied()
    }

    /// `this.name` that isn't a field: a property or method, both of which use `this`
    /// (a static method can't be reached through `this`, but the checker reports that).
    fn member_uses_this(&self, name: &str) -> bool {
        !self.static_methods.contains(name)
    }
}

/// The code an assignment is nested in, which keeps it from counting.
#[derive(Clone, Copy, PartialEq)]
enum Inside {
    If,
    Loop,
    Match,
    Lambda,
    Block,
}

impl Inside {
    fn name(self) -> &'static str {
        match self {
            Inside::If => "an `if`",
            Inside::Loop => "a loop",
            Inside::Match => "a `match`",
            Inside::Lambda => "a lambda",
            Inside::Block => "a block",
        }
    }
}

enum Problem {
    /// A field read before it's set; `how` says how it's read.
    Read { field: String, how: String },
    /// `thing` (`this`, a property or an instance method) used while `unset` aren't set.
    UseThis { thing: String, unset: Vec<String> },
    /// A `return` while `unset` aren't set.
    Return(Vec<String>),
}

fn list(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    match quoted.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

impl Problem {
    fn constructor_error(self, span: Span) -> Diagnostic {
        match self {
            Problem::Read { field, how } => {
                Diagnostic::error("C0232", format!("{how} before `{field}` is set"), span)
                    .with_label("not set yet")
                    .with_note(format!(
                        "move this below the statement that sets it, such as `this.{field} = ...;`"
                    ))
            }
            Problem::UseThis { thing, unset } => Diagnostic::error(
                "C0232",
                format!("{thing} is used before {} is set", list(&unset)),
                span,
            )
            .with_label("uses `this`")
            .with_note(format!(
                "a method or property could read {}; set it first, with a statement directly in the constructor's body",
                list(&unset)
            )),
            Problem::Return(unset) => Diagnostic::error(
                "C0232",
                format!("the constructor returns before setting {}", list(&unset)),
                span,
            )
            .with_label("returns here")
            .with_note("set every field without an initialiser before the first `return`"),
        }
    }

    fn initialiser_error(self, field: &str, span: Span) -> Diagnostic {
        let note = "initialisers run in order, before the constructor; they can read only the fields above them that have initialisers";
        match self {
            Problem::Read { field: read, .. } => Diagnostic::error(
                "C0232",
                format!("the initialiser of `{field}` reads `{read}`, which isn't set yet"),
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
            // Only a lambda can contain a `return` in an initialiser, and that's not reported.
            Problem::Return(_) => Diagnostic::error("C0232", "an initialiser can't `return`", span),
        }
    }
}

/// Walks code in the constructor (or an initialiser) in evaluation order, looking for the
/// first use of a field that isn't set.
struct Walk<'a> {
    class: &'a Class<'a>,
    /// Fields not set yet, by their places.
    unset: BTreeSet<usize>,
    /// In an initialiser: `this`, properties and methods are never allowed.
    initialiser: bool,
    /// The nested code being walked, innermost last.
    inside: Vec<Inside>,
    /// Unset fields assigned in nested code, which doesn't count; for the error.
    nested: Vec<(usize, Span, Inside)>,
    found: Option<(Span, Problem)>,
}

impl<'a> Walk<'a> {
    fn new(class: &'a Class<'a>, unset: BTreeSet<usize>, initialiser: bool) -> Walk<'a> {
        Walk {
            class,
            unset,
            initialiser,
            inside: Vec::new(),
            nested: Vec::new(),
            found: None,
        }
    }

    fn report(&mut self, span: Span, p: Problem) {
        if self.found.is_none() {
            self.found = Some((span, p));
        }
    }

    fn nested(&mut self, inside: Inside, f: impl FnOnce(&mut Self)) {
        self.inside.push(inside);
        f(self);
        self.inside.pop();
    }

    /// The field an assignment target names: `f` resolved to the field, or `this.f`.
    fn target_field(&self, target: &Expr) -> Option<usize> {
        match &target.kind {
            ExprKind::Name(id) if self.class.resolved(id) == Some(Resolved::Field) => {
                self.class.field(&id.name)
            }
            ExprKind::Field { base, name } if matches!(base.kind, ExprKind::This) => {
                self.class.field(&name.name)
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
                self.unset.remove(&f);
                return;
            }
        }
        self.expr(e);
    }

    /// Something that needs `this`, while some field isn't set.
    fn this_use(&mut self, thing: String, span: Span) {
        if self.found.is_none() && (self.initialiser || !self.unset.is_empty()) {
            // An initialiser's error doesn't name them, and there can be one for each.
            let unset = match self.initialiser {
                true => Vec::new(),
                false => self.still_unset(),
            };
            self.report(span, Problem::UseThis { thing, unset });
        }
    }

    fn still_unset(&self) -> Vec<String> {
        let name = |&at: &usize| self.class.names[at].to_string();
        self.unset.iter().map(name).collect()
    }

    fn read(&mut self, field: &str, how: String, span: Span) {
        if self
            .class
            .field(field)
            .is_some_and(|at| self.unset.contains(&at))
        {
            self.report(
                span,
                Problem::Read {
                    field: field.to_string(),
                    how,
                },
            );
        }
    }

    fn name_use(&mut self, id: &Ident) {
        match self.class.resolved(id) {
            Some(Resolved::Field) => self.read(&id.name, format!("`{}` is read", id.name), id.span),
            Some(Resolved::Member) => self.this_use(format!("`{}`", id.name), id.span),
            Some(Resolved::Local | Resolved::Static) | None => {}
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let {
                init: Some(e),
                otherwise,
                ..
            } => {
                self.expr(e);
                if let Some(b) = otherwise {
                    self.nested(Inside::Block, |w| {
                        for s in &b.stmts {
                            w.stmt(s);
                        }
                        if let Some(t) = &b.tail {
                            w.expr(t);
                        }
                    });
                }
            }
            StmtKind::Let { init: None, .. } => {}
            StmtKind::Expr { expr, .. } => self.expr(expr),
            // A local function can't see fields or `this` (the checker reports it).
            StmtKind::Item(_) => {}
        }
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
                    if self.class.field(&name.name).is_some() {
                        self.read(&name.name, format!("`this.{}` is read", name.name), e.span);
                    } else if self.class.member_uses_this(&name.name) {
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
            ExprKind::Assign { op, target, value } => match (op, self.target_field(target)) {
                // Assigning isn't reading, but a nested assignment doesn't count as
                // setting the field either.
                (AssignOp::Set, Some(f)) => {
                    self.expr(value);
                    if self.unset.contains(&f) {
                        let inside = *self.inside.first().unwrap_or(&Inside::Block);
                        self.nested.push((f, target.span, inside));
                    }
                }
                (_, Some(f)) => {
                    let f = self.class.names[f];
                    self.read(f, format!("`{}` reads `{f}`", op_text(*op)), e.span);
                    self.expr(value);
                }
                _ => {
                    self.expr(target);
                    self.expr(value);
                }
            },
            ExprKind::IncDec { target, inc } => match self.target_field(target) {
                Some(f) => {
                    let op = if *inc { "++" } else { "--" };
                    let f = self.class.names[f];
                    self.read(f, format!("`{op}` reads `{f}`"), e.span);
                }
                None => self.expr(target),
            },
            ExprKind::If {
                cond,
                then,
                otherwise,
            } => {
                self.expr(cond);
                self.nested(Inside::If, |w| {
                    w.expr(then);
                    if let Some(o) = otherwise {
                        w.expr(o);
                    }
                });
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                self.nested(Inside::Match, |w| {
                    for arm in arms {
                        if let Some(g) = &arm.guard {
                            w.expr(g);
                        }
                        w.expr(&arm.body);
                    }
                });
            }
            ExprKind::Block(b) => self.nested(Inside::Block, |w| {
                for s in &b.stmts {
                    w.stmt(s);
                }
                if let Some(t) = &b.tail {
                    w.expr(t);
                }
            }),
            ExprKind::While { cond, body } => {
                self.expr(cond);
                self.nested(Inside::Loop, |w| w.expr(body));
            }
            ExprKind::For {
                init,
                cond,
                step,
                body,
            } => {
                if let Some(s) = init {
                    self.stmt(s);
                }
                self.nested(Inside::Loop, |w| {
                    if let Some(c) = cond {
                        w.expr(c);
                    }
                    w.expr(body);
                    if let Some(s) = step {
                        w.expr(s);
                    }
                });
            }
            ExprKind::Foreach { iter, body, .. } => {
                self.expr(iter);
                self.nested(Inside::Loop, |w| w.expr(body));
            }
            ExprKind::Return(value) => {
                if let Some(v) = value {
                    self.expr(v);
                }
                // A `return` in a lambda leaves the lambda, not the constructor.
                if self.found.is_none()
                    && !self.unset.is_empty()
                    && !self.inside.contains(&Inside::Lambda)
                {
                    let unset = self.still_unset();
                    self.report(e.span, Problem::Return(unset));
                }
            }
            ExprKind::Yield(value) => self.expr(value),
            ExprKind::Lambda { body, .. } => self.nested(Inside::Lambda, |w| w.expr(body)),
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
            ExprKind::Is { expr, .. } => self.expr(expr),
            ExprKind::With { base, fields } => {
                self.expr(base);
                for (_, v) in fields {
                    self.expr(v);
                }
            }
        }
    }
}

fn op_text(op: AssignOp) -> &'static str {
    match op {
        AssignOp::Set => "=",
        AssignOp::Add => "+=",
        AssignOp::Sub => "-=",
        AssignOp::Mul => "*=",
        AssignOp::Div => "/=",
        AssignOp::Rem => "%=",
    }
}

#[cfg(test)]
mod tests {
    use crate::check::check_file;
    use crate::syntax::parse_file;

    fn errors(src: &str) -> Vec<(String, String)> {
        let (file, _) = parse_file(src);
        check_file(&file, src)
            .into_iter()
            .filter(|d| d.is_error())
            .map(|d| (d.code.to_string(), d.message))
            .collect()
    }

    #[test]
    fn fields_set_at_the_top_are_fine() {
        let src = "class A {
            string name;
            int n = 1;
            int m = n + this.n;
            public A(string name) {
                let upper = name;
                this.name = upper;
                Show();
                if (n > 0) { return; }
            }
            void Show() => Console.Print(name);
        }";
        assert!(errors(src).is_empty(), "{:?}", errors(src));
    }

    #[test]
    fn a_field_set_only_inside_an_if_is_never_set() {
        let src =
            "class A { string s; public A(bool b) { if (b) { s = \"x\"; } else { s = \"y\"; } } }";
        let errs = errors(src);
        assert_eq!(errs.len(), 1);
        assert!(errs[0].1.contains("never sets `s`"), "{errs:?}");
    }

    #[test]
    fn using_this_too_early() {
        let cases = [
            (
                "class A { string s; public A() { Show(); s = \"\"; } void Show() {} }",
                "`Show` is used before `s` is set",
            ),
            (
                "class A { string s; public A() { Console.Print(s); s = \"\"; } }",
                "`s` is read before `s` is set",
            ),
            (
                "class A { string s; public A() { let t = this; s = \"\"; } }",
                "`this` is used before",
            ),
            (
                "class A { string s; public A() { return; } }",
                "returns before setting `s`",
            ),
            (
                "class A { string s; int n; public A() { s = \"\"; n = s.Length + P; } int P => 1; }",
                "`P` is used before `n`",
            ),
            ("class A { int n; public A() { n += 1; } }", "`+=` reads `n`"),
            ("class A { string s; }", "no constructor"),
            ("class A { int a = b; int b = 1; }", "reads `b`"),
            ("class A { int a = F(); int F() => 1; }", "can't use `F`"),
            ("class A { static string s = \"\"; }", "can't be `static`"),
            (
                "record P(int X) { string extra; }",
                "a record has no constructor",
            ),
            (
                "class A { string s = \"\"; public A() {} public A(int n) {} }",
                "more than one constructor",
            ),
        ];
        for (src, want) in cases {
            let errs = errors(src);
            assert_eq!(errs.len(), 1, "{src}: {errs:?}");
            assert!(errs[0].1.contains(want), "{src}: {errs:?}");
        }
    }

    #[test]
    fn names_bound_by_is_resolve_as_the_checker_says() {
        let enum_ = "enum Box { Full(string Value), Empty }\n";
        // `s` after the statement, and under `!` or `||`, is the field.
        for body in [
            "let b = o is Full(s); Console.Print(s); this.s = \"\";",
            "if (!(o is Full(s))) { Console.Print(s); } this.s = \"\";",
            "if (o is Full(s) || s.Length > 0) {} this.s = \"\";",
        ] {
            let src = format!("{enum_}class A {{ string s; public A(Box o) {{ {body} }} }}");
            let errs = errors(&src);
            assert_eq!(errs.len(), 1, "{body}: {errs:?}");
            assert!(errs[0].1.contains("`s` is read"), "{body}: {errs:?}");
        }
        // In `then` and on the right of `&&`, `s` is the pattern's.
        let src = format!(
            "{enum_}class A {{ string s; public A(Box o) {{ if (o is Full(s) && s.Length > 0) {{ Console.Print(s); }} s = \"\"; }} }}"
        );
        assert!(errors(&src).is_empty(), "{:?}", errors(&src));
    }

    #[test]
    fn locals_lambdas_and_static_methods_dont_count() {
        let src = "class A {
            string s;
            public A(string s) {
                Console.Print(s);
                let n = Twice(2);
                let f = (int x) => { return x + 1; };
                string Clean(string x) => x;
                this.s = Clean(s);
            }
            static int Twice(int x) => x * 2;
            string Clean(string x) => x;
        }";
        assert!(errors(src).is_empty(), "{:?}", errors(src));
    }
}
