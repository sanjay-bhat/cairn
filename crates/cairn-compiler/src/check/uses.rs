//! The `uses` rule (chapter 3, decision 0048): every piece of I/O happens under a function
//! that declared it.
//!
//! Each body being checked has an [`Under`]: what it may use, and what it has been found to
//! need. A call needs what its callee declares, and what each function it lends the callee
//! uses (a borrowed parameter: the caller pays). A function's body is held to its `uses`
//! clause, the entry file's statements to the `uses` line, a test to what tests are
//! granted and what it allows, and a lambda collects: what it needs is its type's, and is
//! needed of whoever calls it or lends it on.
//!
//! The other half is what may be done with a borrowed function: it is called, or handed as
//! it is to another borrowed parameter, and nothing else ([`Checker::mention`]).

use super::symbols;
use super::ty::{Declared, Ty};
use super::{Checker, Inner};
use crate::diag::{Diagnostic, Edit, Span};
use crate::syntax::ast::{Attribute, Expr, ExprKind, FnDecl, Ident};

/// What tests and evals run with (chapter 3's sixth rule): a clock and random numbers made
/// deterministic, model calls answered from recordings, a fresh database. Anything else a
/// test allows by name.
const GRANTED_IN_TESTS: &[&str] = &["Clock", "Random", "Llm", "Db"];

#[derive(Clone, Default, PartialEq)]
enum Kind {
    /// Code with no clause to declare anything in: a constant's value, a field's default,
    /// a property, a constructor. It uses nothing.
    #[default]
    Pure,
    /// A function or a method, held to its `uses` clause.
    Function,
    /// The entry file's statements, held to its `uses` line.
    Statements,
    /// A test or an eval.
    Test,
    /// A lambda: what it needs is collected, and becomes its type's.
    Lambda,
}

/// What the code being checked may use, and what it has needed so far.
#[derive(Clone, Default)]
pub(super) struct Under {
    kind: Kind,
    /// How a message names it: `` `Load` ``, "a test", "a field's default value".
    what: String,
    declared: Vec<String>,
    /// Everything needed here, allowed or not.
    needed: Vec<String>,
    /// Capabilities already reported missing here: one error for each is enough, and one
    /// fix for the body, since each would write in the same place.
    reported: Vec<String>,
    fix_offered: bool,
    /// Something here was called that the checker knows nothing of (a member of a value
    /// from the standard library), so "declared and not used" can't be said.
    pub(super) unsure: bool,
    /// Where a fix writes a capability: the place, and whether a clause is already there.
    add_at: Option<(Span, bool)>,
    /// In a test or an eval, a lambda in one included: the runner reads a dataset there,
    /// so `Dataset` needs nothing (chapter 5).
    pub(super) in_test: bool,
    /// How many scopes there were where this code began, and the same of each function,
    /// the statements or the test it is written in, outermost first, with what that one
    /// declares.
    from: usize,
    around: Vec<(usize, Vec<String>)>,
}

impl Under {
    /// What the function declares that a value belongs to, where the value is in the scope
    /// numbered `at`: the innermost one that had begun by then.
    pub(super) fn owner(&self, at: usize) -> Vec<String> {
        let mut layers = self.layers();
        layers.retain(|l| l.0 <= at);
        layers.pop().map(|l| l.1).unwrap_or_default()
    }

    /// This code and what it is written in; a lambda declares nothing, so it isn't one.
    fn layers(&self) -> Vec<(usize, Vec<String>)> {
        let mut layers = self.around.clone();
        if self.kind != Kind::Lambda {
            layers.push((self.from, self.declared.clone()));
        }
        layers
    }

    /// The same, of a function declared where there are `scopes` scopes, inside `within`.
    pub(super) fn inside(self, within: &Under, scopes: usize) -> Under {
        Under {
            from: scopes,
            around: within.layers(),
            ..self
        }
    }

    pub(super) fn pure(what: &str) -> Under {
        Under {
            what: what.to_string(),
            ..Under::default()
        }
    }

    pub(super) fn lambda(within: &Under) -> Under {
        Under {
            kind: Kind::Lambda,
            in_test: within.in_test,
            around: within.layers(),
            ..Under::default()
        }
    }

    /// A lambda's own needs, once its body is checked.
    pub(super) fn collected(&self) -> Vec<String> {
        self.needed.clone()
    }

    fn allows(&self, cap: &str, declared: &Declared) -> bool {
        self.declared.iter().any(|d| declared.covers(d, cap))
    }
}

/// Why a capability is needed, for the message.
pub(super) enum Why<'a> {
    /// A call of something that declares it.
    Calls(&'a str),
    /// A function that uses it, handed to a borrowed parameter of this.
    Lends(&'a str),
    /// A tool that uses it, by its name where one is wanted (decision 0125).
    Offers(&'a str),
    /// A value written outside the code that holds a tool, whose type doesn't say what it uses.
    Holds(&'a str),
}

/// The capabilities a test or an eval allows itself with `[Allow(...)]`, for whoever runs
/// it to grant (decision 0063). A name that isn't one was reported by the check, and one
/// of the four every test has anyway needs no grant.
pub fn allows(attrs: &[Attribute], declared: &Declared) -> Vec<String> {
    let mut out = allowed(attrs, declared, &mut Vec::new());
    out.retain(|c| {
        !GRANTED_IN_TESTS
            .iter()
            .any(|g| c == g || c.strip_prefix(g).is_some_and(|rest| rest.starts_with('.')))
    });
    out
}

/// The names in `[Allow(Net, Fs)]`, each one a capability that exists.
fn allowed(attrs: &[Attribute], declared: &Declared, diags: &mut Vec<Diagnostic>) -> Vec<String> {
    let mut out = Vec::new();
    for a in attrs.iter().filter(|a| a.path.to_string() == "Allow") {
        for arg in &a.args {
            let Some(name) = dotted(&arg.value) else {
                diags.push(
                    Diagnostic::error(
                        "C0262",
                        "`Allow` takes capabilities by name",
                        arg.value.span,
                    )
                    .with_label("not a capability")
                    .with_note("as in `[Allow(Net)]`"),
                );
                continue;
            };
            let id = Ident {
                name,
                span: arg.value.span,
            };
            match symbols::capability(&id, declared) {
                Ok(()) => out.push(id.name),
                Err(d) => diags.push(*d),
            }
        }
    }
    out
}

/// `Net`, or `Db.Read`, as an attribute's argument writes one.
fn dotted(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Name(id) => Some(id.name.clone()),
        ExprKind::Field { base, name } => Some(format!("{}.{}", dotted(base)?, name.name)),
        _ => None,
    }
}

/// What a call into the standard library needs, by the names it is written with, until
/// the library's own declarations say (milestone 6's bindings, and Phase 6 for `Llm`).
/// `None`: nothing is known of it.
pub(super) fn std_needs(path: &[&str]) -> Option<&'static [&'static str]> {
    // `Std.Http.Get` is `Http.Get` written in full.
    let path = match path {
        ["Std", rest @ ..] if !rest.is_empty() => rest,
        other => other,
    };
    Some(match path {
        ["Http", "Serve", ..] => &["Serve"],
        ["Http", ..] => &["Net"],
        ["Llm", ..] | ["Agent", ..] | ["Chat", ..] | ["Ai", ..] => &["Llm"],
        ["Score", "Judge", ..] => &["Llm"],
        ["Dataset", ..] => &["Fs"],
        ["Time", ..] => &["Clock"],
        ["Random", ..] => &["Random"],
        ["Dom", ..] => &["Dom"],
        ["Console", ..]
        | ["Log", ..]
        | ["Math", ..]
        | ["Assert", ..]
        | ["Score", ..]
        | ["Schema", ..]
        | ["Task", ..]
        | ["Crypto", ..] => &[],
        _ => return None,
    })
}

/// A method the language calls itself: `ToString` wherever a value is printed or put in
/// a string, `CompareTo` wherever two are compared or a list is sorted. Nothing there can
/// be asked for what the method uses, so it uses nothing. How a message names it.
pub(super) fn called_by_the_language(f: &FnDecl, is_static: bool) -> Option<&'static str> {
    if is_static {
        return None;
    }
    match (f.name.name.as_str(), f.params.len()) {
        ("ToString", 0) => Some("a `ToString` method"),
        ("CompareTo", 1) => Some("a `CompareTo` method"),
        _ => None,
    }
}

impl Checker<'_> {
    /// A method's body: held to its clause, as a function's is, unless the language
    /// calls the method itself. A clause on one of those is an error (C0268).
    pub(super) fn under_method(
        &mut self,
        f: &FnDecl,
        declared: &[String],
        is_static: bool,
    ) -> Under {
        let Some(what) = called_by_the_language(f, is_static) else {
            return self.under_function(f, declared);
        };
        if let (Some(first), Some(last)) = (f.uses.first(), f.uses.last()) {
            let name = &f.name.name;
            self.err(
                Diagnostic::error(
                    "C0268",
                    format!("`{name}` can't declare what it uses: the language calls it itself"),
                    Span::new(first.span.start as usize, last.span.end as usize),
                )
                .with_label("nothing that calls it can be asked for this")
                .with_note(format!(
                    "`{name}` runs wherever a value is printed, put in a string, compared or sorted, and those places declare nothing. It uses nothing; do this in a method with another name"
                )),
            );
        }
        Under::pure(what)
    }

    /// A function's or a method's body: held to its clause.
    pub(super) fn under_function(&self, f: &FnDecl, declared: &[String]) -> Under {
        let add_at = match f.uses.last() {
            Some(last) => (Span::at(last.span.end), true),
            None => (Span::at(f.params_end), false),
        };
        Under {
            kind: Kind::Function,
            what: format!("`{}`", f.name.name),
            declared: declared.to_vec(),
            add_at: Some(add_at),
            ..Under::default()
        }
    }

    /// The entry file's statements: held to its `uses` line.
    pub(super) fn under_statements(&mut self, line: Option<&[Ident]>) -> Under {
        let mut diags = Vec::new();
        let declared = symbols::declared(
            line.unwrap_or_default(),
            &self.syms.capabilities,
            &mut diags,
        );
        self.diags.extend(diags);
        let add_at = match line.and_then(|l| l.last()) {
            Some(last) => (Span::at(last.span.end), true),
            None => (Span::at(self.base), false),
        };
        Under {
            kind: Kind::Statements,
            what: "this file's statements".to_string(),
            declared,
            add_at: Some(add_at),
            ..Under::default()
        }
    }

    /// A test or an eval: what tests are granted, and what this one allows.
    pub(super) fn under_test(&mut self, what: &str, attrs: &[Attribute], start: Span) -> Under {
        let mut diags = Vec::new();
        let mut declared: Vec<String> = GRANTED_IN_TESTS.iter().map(|c| c.to_string()).collect();
        declared.extend(allowed(attrs, &self.syms.capabilities, &mut diags));
        self.diags.extend(diags);
        Under {
            kind: Kind::Test,
            what: what.to_string(),
            declared,
            add_at: Some((Span::at(start.start), false)),
            in_test: true,
            ..Under::default()
        }
    }

    /// The code being checked needs `caps` at `span`. Allowed, it is noted as used; in a
    /// lambda it is collected; anywhere else it is an error, with the fix that declares it.
    pub(super) fn need(&mut self, caps: &[String], span: Span, why: Why) {
        if caps.is_empty() {
            return;
        }
        let under = &mut self.ctx.uses;
        let mut missing: Vec<String> = Vec::new();
        for c in caps {
            if !under.needed.contains(c) {
                under.needed.push(c.clone());
            }
            if under.kind != Kind::Lambda
                && !under.allows(c, &self.syms.capabilities)
                && !under.reported.contains(c)
            {
                under.reported.push(c.clone());
                missing.push(c.clone());
            }
        }
        if missing.is_empty() {
            return;
        }
        let list = missing.join(", ");
        let all = caps.join(", ");
        let add_at = under.add_at.filter(|_| !under.fix_offered);
        under.fix_offered = true;
        let (what, kind) = (under.what.clone(), under.kind.clone());
        // "`Load` calls", "this file's statements call".
        let s = if kind == Kind::Statements { "" } else { "s" };
        let does = match &why {
            // `fs[0]()`: what is called has no name.
            Why::Calls("this") => format!("call{s} a function that uses {all}"),
            Why::Calls(callee) => format!("call{s} `{callee}`, which uses {all}"),
            Why::Lends(callee) => format!("give{s} `{callee}` a function that uses {all}"),
            Why::Offers(tool) => format!("offer{s} a model `{tool}`, which uses {all}"),
            Why::Holds(value) => format!(
                "read{s} `{value}`, which may hold a tool, and the code that made it may use {all}"
            ),
        };
        let label = match &why {
            Why::Calls(_) | Why::Offers(_) => format!("uses {all}"),
            Why::Lends(_) => format!("this function uses {all}"),
            Why::Holds(_) => "named here itself, a tool needs only what it uses".to_string(),
        };
        let d = match kind {
            Kind::Function | Kind::Statements => {
                let mut d = Diagnostic::error("C0261", format!("{what} {does}"), span)
                    .with_label(label);
                if let Some((at, has_clause)) = add_at {
                    let (help, text) = match (&kind, has_clause) {
                        (_, true) => (format!("declare it on {what}"), format!(", {list}")),
                        (Kind::Function, false) => {
                            (format!("declare it on {what}"), format!(" uses {list}"))
                        }
                        (_, false) => (
                            format!("add `uses {list};` at the top of the file"),
                            format!("uses {list};\n"),
                        ),
                    };
                    let help = if kind == Kind::Statements && has_clause {
                        "add it to the file's `uses` line".to_string()
                    } else {
                        help
                    };
                    d = d.with_fix(
                        help,
                        vec![Edit {
                            span: at,
                            replacement: text,
                        }],
                    );
                }
                d
            }
            Kind::Test => {
                let mut d = Diagnostic::error(
                    "C0267",
                    format!("{what} {does}, and is given no {list} unless it allows it"),
                    span,
                )
                .with_label(label)
                .with_note("tests and evals run with `Clock` and `Random` made the same every time, `Llm` answered from recordings and a fresh `Db`; anything else one allows by name");
                if let Some((at, _)) = add_at {
                    d = d.with_fix(
                        format!("allow it: add `[Allow({list})]`"),
                        vec![Edit {
                            span: at,
                            replacement: format!("[Allow({list})]\n"),
                        }],
                    );
                }
                d
            }
            Kind::Pure | Kind::Lambda => Diagnostic::error(
                "C0268",
                format!("{what} {does}, and has nowhere to declare it"),
                span,
            )
            .with_label(label)
            .with_note(if what.ends_with(" method") {
                "the language calls this method itself, wherever a value is printed, put in a string, compared or sorted, and nothing there can be asked for what it uses; do this in a method with another name"
            } else {
                "only a function, a method and the entry file's statements declare what they use; do this in one of them"
            }),
        };
        self.err(d);
    }

    /// What a call written as a path into the standard library needs: `Http.Get(...)`,
    /// `Llm.Ask<T>(...)`, `Agent(...)`. True if it is such a call and its needs are known.
    pub(super) fn need_std(&mut self, callee: &Expr, span: Span) -> bool {
        let mut names: Vec<&str> = Vec::new();
        let mut at = callee;
        loop {
            match &at.kind {
                ExprKind::Generic { base, .. } => at = base,
                ExprKind::Field { base, name } => {
                    names.push(&name.name);
                    at = base;
                }
                ExprKind::Name(_) => break,
                _ => return false,
            }
        }
        let Some(module) = self.std_module(at) else {
            return false;
        };
        names.push(module);
        names.reverse();
        let Some(caps) = std_needs(&names) else {
            return false;
        };
        // An eval's dataset is read by the runner, from the package's `evals/` folder.
        let module = names.iter().find(|n| **n != "Std");
        if module == Some(&"Dataset") && self.ctx.uses.in_test {
            return true;
        }
        let caps: Vec<String> = caps.iter().map(|c| c.to_string()).collect();
        let label = names.join(".");
        self.need(&caps, span, Why::Calls(&label));
        true
    }

    /// At the end of a function's body: a capability it declares and nothing in it needed
    /// is a warning, with the fix that removes it. Not where something was called that
    /// the checker knows nothing of, and not while the body still has a hole.
    pub(super) fn unused(&mut self, f: &FnDecl, body: Span) {
        let under = &self.ctx.uses;
        if under.unsure
            || self
                .holes
                .iter()
                .any(|h| body.start <= h.start && h.end <= body.end)
        {
            return;
        }
        let declared = &self.syms.capabilities;
        let spare = |name: &str| !under.needed.iter().any(|n| declared.covers(name, n));
        let (kept, dropped): (Vec<&Ident>, Vec<&Ident>) =
            f.uses.iter().partition(|u| !spare(&u.name));
        let (Some(first), Some(last)) = (f.uses.first(), f.uses.last()) else {
            return;
        };
        // A name that isn't a capability has its own error.
        let dropped: Vec<&Ident> = dropped
            .into_iter()
            .filter(|u| symbols::capability(u, declared).is_ok())
            .collect();
        if dropped.is_empty() {
            return;
        }
        let names: Vec<&str> = dropped.iter().map(|u| u.name.as_str()).collect();
        let edit = if kept.is_empty() && dropped.len() == f.uses.len() {
            // ` uses Net`, the whole clause.
            Edit {
                span: Span::new(f.params_end as usize, last.span.end as usize),
                replacement: String::new(),
            }
        } else {
            let rest: Vec<&str> = f
                .uses
                .iter()
                .filter(|u| !dropped.iter().any(|d| d.span == u.span))
                .map(|u| u.name.as_str())
                .collect();
            Edit {
                span: Span::new(first.span.start as usize, last.span.end as usize),
                replacement: rest.join(", "),
            }
        };
        let d = Diagnostic::warning(
            "C0266",
            format!(
                "`{}` declares {}, and nothing in it uses {}",
                f.name.name,
                names.join(", "),
                if names.len() == 1 { "it" } else { "them" }
            ),
            dropped[0].span,
        )
        .with_label("not used")
        .with_note(
            "a function declares only what it uses, so that its callers aren't asked for more",
        );
        let d = with_nothing_yet(&dropped, d)
            .with_certain_fix(format!("remove {}", names.join(", ")), vec![edit]);
        self.err(d);
    }

    /// The entry file's `uses` line: a capability on it that neither the statements nor
    /// a test or an eval needed is a warning, as on a function.
    pub(super) fn unused_line(&mut self, file: &crate::syntax::ast::File) {
        use crate::syntax::ast::TopDecl;
        let Some((caps, whole)) = file.decls.iter().find_map(|d| match d {
            TopDecl::Uses(caps, span) => Some((caps, *span)),
            _ => None,
        }) else {
            return;
        };
        // A hole among the statements, or in a test, may come to use what the line says.
        let hole = file
            .decls
            .iter()
            .any(|d| matches!(d, TopDecl::Stmt(s) if self.hole_within(s.span)));
        if self.ctx.uses.unsure || self.tests_unsure || hole {
            return;
        }
        let needed: Vec<&String> = self
            .ctx
            .uses
            .needed
            .iter()
            .chain(&self.tests_needed)
            .collect();
        let declared = &self.syms.capabilities;
        let dropped: Vec<&Ident> = caps
            .iter()
            .filter(|u| symbols::capability(u, declared).is_ok())
            .filter(|u| !needed.iter().any(|n| declared.covers(&u.name, n)))
            .collect();
        let (Some(first), Some(last)) = (caps.first(), caps.last()) else {
            return;
        };
        if dropped.is_empty() {
            return;
        }
        let names: Vec<&str> = dropped.iter().map(|u| u.name.as_str()).collect();
        let edit = if dropped.len() == caps.len() {
            Edit {
                span: whole,
                replacement: String::new(),
            }
        } else {
            let rest: Vec<&str> = caps
                .iter()
                .filter(|u| !dropped.iter().any(|d| d.span == u.span))
                .map(|u| u.name.as_str())
                .collect();
            Edit {
                span: Span::new(first.span.start as usize, last.span.end as usize),
                replacement: rest.join(", "),
            }
        };
        let d = Diagnostic::warning(
            "C0266",
            format!(
                "this file declares {}, and none of its statements, tests or evals uses {}",
                names.join(", "),
                if names.len() == 1 { "it" } else { "them" }
            ),
            dropped[0].span,
        )
        .with_label("not used")
        .with_note("the `uses` line is for the file's own statements; a function declares what it uses in its own clause");
        let d = with_nothing_yet(&dropped, d)
            .with_certain_fix(format!("remove {}", names.join(", ")), vec![edit]);
        self.err(d);
    }

    /// A value of a function type is mentioned at `e`. A borrowed function (chapter 3) is
    /// called, or handed as it is to another borrowed parameter; `lent` says this mention
    /// is one of those. Anything else would keep it past the call it was lent for.
    pub(super) fn mention(&mut self, e: &Expr, t: &Ty, lent: bool) {
        let Ty::Func(_, _, caps) = t else { return };
        if !caps.open {
            return;
        }
        let name = match &e.kind {
            ExprKind::Name(id) => Some(id.name.clone()),
            ExprKind::Lambda { .. } => None,
            _ => return,
        };
        // A lambda (or a local function) that calls or passes on a function borrowed from
        // outside it is borrowed too. One that would keep it is told so below, once.
        if let Some(n) = name.as_ref().filter(|_| lent) {
            let depth = self.scopes.iter().rposition(|s| s.contains_key(n));
            if let Some(depth) = depth {
                for l in self.lambdas.iter_mut().filter(|l| l.from > depth) {
                    l.borrows.get_or_insert_with(|| n.clone());
                }
            }
        }
        if lent {
            return;
        }
        let d = match &name {
            Some(n) => {
                let d = Diagnostic::error(
                    "C0264",
                    format!("`{n}` is borrowed: it can be called, or passed on to a parameter that borrows it, and not kept"),
                    e.span,
                )
                .with_label("this would keep it")
                .with_note(format!(
                    "a parameter whose function type has no `uses` clause is borrowed, so that it can be given a function that uses anything. To keep `{n}`, say what it may use on its type: `uses Nothing`, or the capabilities"
                ));
                // The fix is offered once for a parameter, where its type is written.
                let type_end = self
                    .scopes
                    .iter()
                    .rev()
                    .find_map(|s| s.get(n))
                    .and_then(|l| self.borrowed_types.remove(&l.def.start));
                match type_end {
                    Some(at) => d.with_fix(
                        format!("say that `{n}` uses nothing, so it can be kept"),
                        vec![Edit {
                            span: Span::at(at),
                            replacement: " uses Nothing".to_string(),
                        }],
                    ),
                    None => d,
                }
            }
            None => {
                let tool = self.with_tools_of(e).filter(|i| i.a_tool);
                let (what, note) = match tool.and_then(|i| i.borrows.as_deref()) {
                    Some(name) => (
                        format!("`{name}`, which may hold a tool that was given here, so it is borrowed"),
                        Some("what a tool uses isn't in any type, so a lambda kept with one would hide it. Keep the tool itself, and run the agent in a function that is given it, or name the tool in the lambda"),
                    ),
                    None => ("a borrowed function, so it is borrowed too".to_string(), None),
                };
                let d = Diagnostic::error(
                    "C0264",
                    format!("this lambda uses {what}: it can be called, or passed to a parameter that borrows it, and not kept"),
                    e.span,
                )
                .with_label("this would keep it");
                match note {
                    Some(n) => d.with_note(n),
                    None => d,
                }
            }
        };
        self.err(d);
    }

    /// What is known of the lambda `e` where it uses a tool from outside it.
    pub(super) fn with_tools_of(&self, e: &Expr) -> Option<&Inner> {
        match &e.kind {
            ExprKind::Lambda { body, .. } => self.with_tools.get(&body.span.start),
            _ => None,
        }
    }

    /// `found` would do where `expected` is wanted if capabilities weren't looked at, so
    /// what is wrong is what a function uses: the message says that (C0263). `None` where
    /// it has been said already: a borrowed function, which was reported where it is kept.
    pub(super) fn uses_too_much(&self, found: &Ty, expected: &Ty) -> Option<Diagnostic> {
        let outer = match (found, expected) {
            (Ty::Func(_, _, have), Ty::Func(_, _, allowed)) => Some((have, allowed)),
            _ => None,
        };
        if let Some((have, allowed)) = outer {
            if have.open {
                return None;
            }
            let declared = &self.syms.capabilities;
            if !have.within(allowed, declared) {
                let extra: Vec<&str> = have
                    .names
                    .iter()
                    .filter(|n| !allowed.names.iter().any(|a| declared.covers(a, n)))
                    .map(String::as_str)
                    .collect();
                let wanted = if allowed.names.is_empty() {
                    "a function that uses nothing".to_string()
                } else {
                    format!("a function that uses no more than {}", allowed.list())
                };
                return Some(
                    Diagnostic::error(
                        "C0263",
                        format!(
                            "this function uses {}, and {wanted} is wanted here",
                            extra.join(", ")
                        ),
                        Span::at(0u32),
                    )
                    .with_label(format!("uses {}", extra.join(", ")))
                    .with_note(format!("the type wanted is `{expected}`; a function type says what calling it needs, so that whoever calls it can be asked for that")),
                );
            }
        }
        // The difference is inside: a type argument, or a function's own parameter or
        // result, where the two must say the same.
        Some(
            Diagnostic::error(
                "C0263",
                format!(
                    "expected `{}`, found `{}`: the function types inside use different capabilities",
                    spelled(expected, false),
                    spelled(found, false)
                ),
                Span::at(0u32),
            )
            .with_label("the function types inside differ in what they use")
            .with_note("one function passed or assigned may use fewer capabilities than its place allows; inside another type (a list's items, a function's own parameters) the two must say the same, since a list can be both read and added to"),
        )
    }
}

/// A type written so that what each function type inside it uses shows: a borrowed
/// parameter as it is written (no clause), and a function that uses nothing, where it is a
/// parameter, with `uses Nothing`.
pub(super) fn spelled(t: &Ty, param: bool) -> String {
    let list = |ts: &[Ty], param: bool| {
        ts.iter()
            .map(|t| spelled(t, param))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match t {
        Ty::Func(ps, r, c) => {
            let mut s = format!(
                "Func<{}{}{}>",
                list(ps, true),
                if ps.is_empty() { "" } else { ", " },
                spelled(r, false)
            );
            if !c.names.is_empty() {
                s.push_str(&format!(" uses {}", c.list()));
            } else if param && !c.open {
                s.push_str(" uses Nothing");
            }
            s
        }
        Ty::Option(t) => format!("{}?", spelled(t, false)),
        Ty::List(t) => format!("List<{}>", spelled(t, false)),
        Ty::Set(t) => format!("Set<{}>", spelled(t, false)),
        Ty::Deque(t) => format!("Deque<{}>", spelled(t, false)),
        Ty::Task(t) => format!("Task<{}>", spelled(t, false)),
        Ty::Stream(t) => format!("Stream<{}>", spelled(t, false)),
        Ty::Result(a, b) => format!("Result<{}, {}>", spelled(a, false), spelled(b, false)),
        Ty::Map(a, b) => format!("Map<{}, {}>", spelled(a, false), spelled(b, false)),
        Ty::Tuple(ts) => format!("({})", list(ts, false)),
        Ty::Named(n, args) if !args.is_empty() => {
            format!("{}<{}>", crate::project::short(n), list(args, false))
        }
        other => other.to_string(),
    }
}

/// Says of an unused capability that nothing in the standard library needs yet why nothing
/// uses it: someone who wrote `uses Fs` was looking for a way to read a file.
fn with_nothing_yet(dropped: &[&Ident], d: Diagnostic) -> Diagnostic {
    dropped
        .iter()
        .filter_map(|u| {
            Some(match u.name.split('.').next()? {
                "Fs" => ("Fs", "files"),
                "Spawn" => ("Spawn", "other programs"),
                _ => return None,
            })
        })
        .fold(d, |d, (name, what)| {
            d.with_note(format!(
                "nothing in the standard library uses `{name}` yet: today a program reaches {what} only through JavaScript, with an `extern` that says `uses {name}`"
            ))
        })
}
