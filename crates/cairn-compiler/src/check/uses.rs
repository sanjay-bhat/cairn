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
use super::ty::{Declared, Ty, NEWER};
use super::Checker;
use crate::diag::{Diagnostic, Edit, Span};
use crate::syntax::ast::{Attribute, Expr, ExprKind, FnDecl, Ident};

/// What tests and evals run with (chapter 3's sixth rule): a clock and random numbers made
/// deterministic, model calls answered from recordings, a fresh database. An agent there runs
/// the tools the test names, and what those use the test allows by name, like anything else.
/// The database there is the test's own, so everybody's rows are the test's, and so is the
/// folder its files are in (decision 0132).
const GRANTED_IN_TESTS: &[&str] = &["Clock", "Random", "Llm", "Agent", "Db", "Fs", EVERY_OWNER];

/// What a function uses that reaches rows of a table with an owner and doesn't say whose
/// (decision 0129). Not `Db.EveryOwner`: whoever grants or declares `Db` hasn't said this.
pub(super) const EVERY_OWNER: &str = "EveryOwner";

/// Those of them that are the language's in this program: where a project has a group of its
/// own by the name of a newer one (`ty::NEWER`), a test allows it by name, as it does the rest
/// of what the project declares.
fn granted_in_tests(declared: &Declared) -> impl Iterator<Item = &'static str> + '_ {
    GRANTED_IN_TESTS.iter().copied().filter(|g| {
        let newer = NEWER.iter().any(|(n, _)| n == g);
        let in_it = |n: &str| n.strip_prefix(g).is_some_and(|rest| rest.starts_with('.'));
        !(newer && declared.0.iter().any(|(n, _)| in_it(n)))
    })
}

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
    /// In an eval, a lambda in one included: the one place `Dataset` and `Score` are for
    /// (`evals.rs`).
    pub(super) in_eval: bool,
    /// In a lambda, whether the function it is written in may reach every owner's rows.
    every: bool,
    /// This is of a package's function that nobody may call, using more than the package may
    /// (`allowed.rs`), or of a test of a package's, which nobody else runs.
    unreached: bool,
    /// Where the code is: the number of its file.
    file: usize,
}

impl Under {
    pub(super) fn pure(what: &str) -> Under {
        Under {
            what: what.to_string(),
            ..Under::default()
        }
    }

    /// One written under `self`.
    pub(super) fn lambda(&self, declared: &Declared) -> Under {
        Under {
            kind: Kind::Lambda,
            in_eval: self.in_eval,
            every: self.every_owner(declared),
            unreached: self.unreached,
            file: self.file,
            ..Under::default()
        }
    }

    /// Whether the code here has said that it reaches every owner's rows. In a lambda, the
    /// function around it has: it is told there, where the statement is, and not only where
    /// the lambda is lent. In a project with a group of its own called that (`ty::NEWER`), the
    /// name is the project's, and says nothing of whose rows are meant.
    pub(super) fn every_owner(&self, declared: &Declared) -> bool {
        let theirs = declared.parent(EVERY_OWNER).is_some();
        !theirs && (self.every || self.allows(EVERY_OWNER, declared))
    }

    pub(super) fn unreached(&self) -> bool {
        self.unreached
    }

    /// A lambda's own needs, once its body is checked.
    pub(super) fn collected(&self) -> Vec<String> {
        self.needed.clone()
    }

    fn allows(&self, cap: &str, declared: &Declared) -> bool {
        (self.declared.iter())
            .any(|d| declared.covers(d, cap) || declared.stands(d, cap, self.file))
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
}

/// The capabilities a test or an eval allows itself with `[Allow(...)]`, for whoever runs
/// it to grant (decision 0063). A name that isn't one was reported by the check, and one
/// of those every test has anyway needs no grant.
pub fn allows(attrs: &[Attribute], declared: &Declared) -> Vec<String> {
    let mut out = allowed(attrs, declared, &mut Vec::new());
    out.retain(|c| {
        !granted_in_tests(declared)
            .any(|g| c == g || c.strip_prefix(g).is_some_and(|rest| rest.starts_with('.')))
    });
    out
}

/// The names in `[Allow(Net, Fs)]`, each one a capability that exists.
fn allowed(attrs: &[Attribute], declared: &Declared, diags: &mut Vec<Diagnostic>) -> Vec<String> {
    let mut out = Vec::new();
    for a in attrs.iter().filter(|a| a.path.to_string() == "Allow") {
        if a.args.is_empty() {
            diags.push(
                Diagnostic::error("C0262", "`Allow` takes capabilities by name", a.span)
                    .with_label("allows nothing")
                    .with_note("as in `[Allow(Net)]`"),
            );
        }
        for arg in &a.args {
            let Some(name) = dotted(&arg.value).filter(|_| arg.name.is_none()) else {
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
                Err(d) => {
                    out.extend(super::ty::instead_of(&id.name));
                    diags.push(*d);
                }
            }
        }
    }
    out
}

/// The names of a clause's capabilities, one written twice once.
fn each_once<'a>(uses: &[&'a Ident]) -> Vec<&'a str> {
    let mut names: Vec<&str> = Vec::new();
    for u in uses {
        if !names.contains(&u.name.as_str()) {
            names.push(&u.name);
        }
    }
    names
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
        ["Llm", ..] | ["Ai", ..] => &["Llm"],
        ["Agent", ..] | ["Chat", ..] => &["Llm", "Agent"],
        ["Time", ..] => &["Clock"],
        ["Random", ..] => &["Random"],
        ["Dom", ..] => &["Dom"],
        ["Console", "ReadLine" | "ReadAll", ..] => &["Stdin"],
        ["Console", ..]
        | ["Log", ..]
        | ["Math", ..]
        | ["Assert", ..]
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
            unreached: !self.beyond(self.package(), declared).is_empty(),
            file: f.name.span.file(),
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
            file: Span::at(self.base).file(),
            declared,
            add_at: Some(add_at),
            ..Under::default()
        }
    }

    /// A test or an eval: what tests are granted, and what this one allows.
    pub(super) fn under_test(&mut self, what: &str, attrs: &[Attribute], start: Span) -> Under {
        let mut diags = Vec::new();
        let mut declared: Vec<String> = granted_in_tests(&self.syms.capabilities)
            .map(String::from)
            .collect();
        declared.extend(allowed(attrs, &self.syms.capabilities, &mut diags));
        self.diags.extend(diags);
        // A test with a recording has its web requests answered from it, and the project's
        // secrets with nothing in them (decision 0152).
        if what != "an eval" && super::attrs::replay(attrs).is_some() {
            declared.extend(["Net", "Env"].map(String::from));
        }
        Under {
            kind: Kind::Test,
            what: what.to_string(),
            unreached: self.package() != 0,
            file: Span::at(self.base).file(),
            declared,
            add_at: Some((Span::at(start.start), false)),
            in_eval: what == "an eval",
            ..Under::default()
        }
    }

    /// The code being checked needs `caps` at `span`. Allowed, it is noted as used; in a
    /// lambda it is collected; anywhere else it is an error, with the fix that declares it.
    pub(super) fn need(&mut self, caps: &[String], span: Span, why: Why) {
        if caps.is_empty() {
            return;
        }
        // A lambda that a package writes is held to the package's line here, since whoever
        // calls it has only its type.
        let package = self.package();
        if package != 0 && self.ctx.uses.kind == Kind::Lambda && !self.ctx.uses.unreached {
            let mut beyond = self.beyond(package, caps);
            beyond.retain(|c| !self.ctx.uses.reported.contains(c));
            if !beyond.is_empty() {
                self.ctx.uses.reported.extend(beyond.iter().cloned());
                self.not_allowed(package, &beyond, span, "this function uses");
            }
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
        let missing_net = missing.iter().any(|m| m == "Net") && !under.in_eval;
        let all = caps.join(", ");
        // Everybody's rows are for a person to mean, and no fix's to add.
        let every = missing.iter().any(|m| m == EVERY_OWNER);
        let add_at = under.add_at.filter(|_| !under.fix_offered && !every);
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
        };
        let label = match &why {
            Why::Calls(_) | Why::Offers(_) => format!("uses {all}"),
            Why::Lends(_) => format!("this function uses {all}"),
        };
        let d = match kind {
            Kind::Function | Kind::Statements => {
                self.undeclared.extend(missing);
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
                if every {
                    d = d.with_note(format!("`{EVERY_OWNER}` is for reaching the rows of every owner of a table. If that is meant here too, declare it"));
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
                if missing_net {
                    d = d.with_note("to have its requests answered from a file instead: `[Replay(\"recordings/name.jsonl\")]`, and `cairn test --record` once");
                }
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
            // `Std.Time.Duration.Seconds(2L)`: a type of the library's written in full, whose
            // own declarations say what each call needs, as they do when it isn't. A file that
            // hasn't opened the namespace is told that, and nothing else.
            if self.std_in_full(at).is_some() {
                return false;
            }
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
        let holds =
            |name: &str, n: &str| declared.covers(name, n) || declared.stands(name, n, under.file);
        let spare = |name: &str| !under.needed.iter().any(|n| holds(name, n));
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
        let names = each_once(&dropped);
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
        self.spare.push((
            dropped[0].span,
            names.iter().map(|n| n.to_string()).collect(),
        ));
        let d = with_nothing_yet(&dropped, d)
            .with_certain_fix(format!("remove {}", names.join(", ")), vec![edit]);
        self.err(d);
    }

    /// Takes back each warning about a capability that a function here was just told to
    /// declare: once it does, whoever calls it needs theirs, and `cairn fix` had taken it
    /// away for good (found by the readiness score of 26 December 2026).
    pub(super) fn spare_after_all(&mut self) {
        let declared = &self.syms.capabilities;
        let wanted = |name: &String| {
            let covers = |n: &String| declared.covers(name, n) || declared.covers(n, name);
            self.undeclared.iter().any(covers)
        };
        let back: Vec<Span> = self
            .spare
            .iter()
            .filter(|(_, names)| names.iter().any(wanted))
            .map(|(at, _)| *at)
            .collect();
        self.diags
            .retain(|d| d.code != "C0266" || !back.contains(&d.span));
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
        let names = each_once(&dropped);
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
        self.spare.push((
            dropped[0].span,
            names.iter().map(|n| n.to_string()).collect(),
        ));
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
                for mark in self.lambdas.iter_mut().filter(|m| m.0 > depth) {
                    mark.1.get_or_insert_with(|| n.clone());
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
            None => Diagnostic::error(
                "C0264",
                "this lambda uses a borrowed function, so it is borrowed too: it can be called, or passed to a parameter that borrows it, and not kept",
                e.span,
            )
            .with_label("this would keep it"),
        };
        self.err(d);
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
