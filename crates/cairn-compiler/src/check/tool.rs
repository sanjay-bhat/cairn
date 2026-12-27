//! A function marked `[Tool]`, and its name where a `Tool` is wanted (decision 0125): what a
//! model may be given to call.
//!
//! A tool's parameters are what the model fills in, so they need a schema and a reader, as an
//! answer does. They get both from a record the compiler adds for each tool, `records`, whose
//! name no program can write. The code generator makes the value (`FnGen::tool_value`): the
//! tool's name, its comment, that record's schema, and a function from it to the answer.
//!
//! What a tool uses is needed of whoever makes the value, since an agent calls it with no
//! more to declare.

use super::state::any_part;
use super::symbols::FnSig;
use super::ty::Ty;
use super::uses::Why;
use super::{std_ns, Checker};
use crate::diag::{Diagnostic, Span};
use std::collections::HashMap;

use crate::syntax::ast::{
    Expr, ExprKind, File, FnDecl, Ident, Item, ItemKind, Lit, RecordDecl, TopDecl,
};

/// `Std.Agents`' type for one.
pub const TOOL: &str = "Tool";

/// The longest name every provider takes.
const LONGEST: usize = 64;

/// What uses one of these changes nothing by it: anything else may, a request included,
/// since `Net` is the same word for reading a page and for sending a payment.
const ONLY_READS: &[&str] = &["Clock", "Random", "Env", "Db.Read", "Llm"];

/// What uses only these gives back what is the program's own: anything else may hold text
/// that somebody else wrote.
const OWN: &[&str] = &["Clock", "Random", "Env", "Db", "Db.Read", "Db.Write", "Llm"];

/// The record of the arguments of the tool `name`.
pub fn arguments(name: &str) -> String {
    format!("{name}'s arguments")
}

/// Whether a message is about such a record, which nobody wrote.
pub fn of_arguments(message: &str) -> bool {
    message.contains("'s arguments`")
}

fn marked(item: &Item) -> bool {
    item.attrs.iter().any(|a| a.path.to_string() == TOOL)
}

/// The record of each tool's arguments: its parameters as fields, comments and all. One with
/// a default is asked for like the rest, since a schema has no word for it.
pub fn records<'a>(decls: impl Iterator<Item = &'a TopDecl>) -> Vec<TopDecl> {
    let mut out = Vec::new();
    for d in decls {
        let TopDecl::Item(item) = d else { continue };
        let ItemKind::Function(f) = &item.kind else {
            continue;
        };
        if !marked(item) || !f.generics.is_empty() {
            continue;
        }
        let mut name = f.name.clone();
        name.name = arguments(&name.name);
        let mut params = f.params.clone();
        for p in &mut params {
            p.default = None;
        }
        out.push(TopDecl::Item(Item {
            attrs: Vec::new(),
            doc: None,
            public: false,
            private: false,
            opaque: false,
            is_static: false,
            kind: ItemKind::Record(RecordDecl {
                name,
                generics: Vec::new(),
                params,
                implements: Vec::new(),
                members: Vec::new(),
            }),
            span: item.span,
        }));
    }
    out
}

/// What a tool counts as (`state_report::tools_count_as`), for the value made of it.
#[derive(Clone, Copy)]
pub struct Said {
    /// Whether a call of it may change something, and whether what it gives may hold text
    /// from outside the program: what decides when an agent asks (`Agent.Run`).
    pub changes: bool,
    pub outside: bool,
}

/// What a tool's declaration says of it: what is written in `[Tool(...)]`, and what its
/// `uses` alone would say.
pub(crate) struct Declared {
    pub changes: Option<bool>,
    pub outside: Option<bool>,
    pub uses_change: bool,
    pub uses_outside: bool,
}

/// What each tool of `file` says of itself, by its name there.
pub(crate) fn declared(file: &File) -> HashMap<String, Declared> {
    let tools = file.decls.iter().filter_map(|d| match d {
        TopDecl::Item(item) if marked(item) => match &item.kind {
            ItemKind::Function(f) => Some((item, f)),
            _ => None,
        },
        _ => None,
    });
    tools
        .map(|(item, f)| {
            let only = |known: &[&str]| f.uses.iter().all(|u| known.contains(&u.name.as_str()));
            let says = Declared {
                changes: option(item, "readOnly").map(|reads| !reads),
                outside: option(item, "outside"),
                uses_change: !only(ONLY_READS),
                uses_outside: !only(OWN),
            };
            (f.name.name.clone(), says)
        })
        .collect()
}

/// `[Tool(readOnly: true)]`: what is written for `name`, if anything is.
fn option(item: &Item, name: &str) -> Option<bool> {
    let args = item.attrs.iter().filter(|a| a.path.to_string() == TOOL);
    args.flat_map(|a| &a.args)
        .find_map(|arg| match (&arg.name, &arg.value.kind) {
            (Some(n), ExprKind::Lit(Lit::Bool(b))) if n.name == name => Some(*b),
            _ => None,
        })
}

fn wrong(what: String, at: Span, label: &str, note: &str) -> Diagnostic {
    Diagnostic::error("C0316", what, at)
        .with_label(label)
        .with_note(note)
}

/// `[Tool]` where there is no function a model could call: C0316.
pub fn misplaced(file: &File) -> Vec<Diagnostic> {
    fn each(item: &Item, top: bool, out: &mut Vec<Diagnostic>) {
        if !(top && matches!(item.kind, ItemKind::Function(_))) {
            for a in item.attrs.iter().filter(|a| a.path.to_string() == TOOL) {
                let extern_ = matches!(item.kind, ItemKind::Extern(_));
                out.push(wrong(
                    "`[Tool]` goes on a function of its own, outside any type".into(),
                    a.span,
                    "a model can't call this",
                    match extern_ {
                        true => "an `extern` is JavaScript's: write a function that calls it, and mark that",
                        false => "write a function that does what the model may ask for, and mark that",
                    },
                ));
            }
        }
        let members = match &item.kind {
            ItemKind::Record(r) => &r.members,
            ItemKind::Class(c) => &c.members,
            ItemKind::Enum(e) => &e.members,
            _ => return,
        };
        for m in members {
            each(m, false, out);
        }
    }
    let mut out = Vec::new();
    for d in &file.decls {
        if let TopDecl::Item(item) = d {
            each(item, true, &mut out);
        }
    }
    out
}

impl Checker<'_> {
    /// Holds the `[Tool]` function `f` to what a model can call: C0316.
    pub(super) fn tool_declared(&mut self, item: &Item, f: &FnDecl, sig: &FnSig) {
        self.tool_options(item);
        let name = crate::project::short(&sig.name).to_string();
        let at = f.name.span;
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
        if name.len() > LONGEST || !name.chars().all(plain) {
            self.err(wrong(
                format!("a tool's name is at most {LONGEST} letters without accents, digits and `_`, which every provider takes"),
                at,
                "not a name a provider takes",
                "give the function a shorter or plainer name",
            ));
        }
        if !f.generics.is_empty() {
            self.err(wrong(
                format!("`{name}` is generic, and a model can't say which types it means"),
                at,
                "not one function but many",
                "write a function for the type the model needs, and mark that",
            ));
            return;
        }
        let mut fine = true;
        for (p, s) in f.params.iter().zip(&sig.params) {
            if s.ty.is_vague() || s.ty.has_unknown() {
                fine = false;
                continue;
            }
            if let Err(no) = crate::schema::of(&s.ty, &self.syms, &Default::default()) {
                fine = false;
                let what = format!("a model can't give `{name}` a `{}`: {}", s.ty, no.what);
                self.err(wrong(what, p.span, "no schema for this", &no.instead));
            }
        }
        // Each may be small enough and all of them together too much, or two have one name in
        // JSON. (Two of one name here is C0211.)
        let mut names = std::collections::HashSet::new();
        fine &= f.params.iter().all(|p| names.insert(&p.name.name));
        let all = arguments(&self.full(&sig.name));
        if fine && self.syms.types.contains_key(&all) {
            let all = Ty::Named(all, Vec::new());
            if let Err(no) = crate::schema::of(&all, &self.syms, &Default::default()) {
                let no_what = no.what.replace(&format!("{}.", arguments(&name)), "");
                let what = format!("a model can't be asked for all `{name}` takes: {no_what}");
                // A parameter can't be given another name in JSON, as a field can.
                let instead = match no.instead.contains("[Name(") {
                    true => "call one of the parameters something else",
                    false => &no.instead,
                };
                self.err(wrong(what, at, "not as they are", instead));
            }
        }
        let answer = match &sig.ret {
            Ty::Result(t, _) => t,
            t => t,
        };
        if answer.is_vague() || answer.has_unknown() {
            return;
        }
        if *answer == Ty::Void {
            self.err(wrong(
                format!("`{name}` gives nothing back, so a model can't tell whether it worked"),
                f.ret.span,
                "nothing to tell the model",
                "give a `string` that says what was done, or a record of it",
            ));
        } else if let Some(why) = self.carried_as_json(answer, &mut Default::default()) {
            self.err(wrong(
                format!("a model can't be given `{name}`'s `{answer}`: {why}"),
                f.ret.span,
                "no JSON for this",
                "give a record of what the model needs to know, or a `string`",
            ));
        }
        // An error is written as text, as `$"{e}"` would write it.
        if let Ty::Result(_, error) = &sig.ret {
            let held = Ty::List(error.clone());
            if let Some(what) = self.holds_unprintable(&held, true, &mut Vec::new()) {
                self.err(wrong(
                    format!("a model can't be told `{name}`'s error `{error}`: {what} has no text"),
                    f.ret.span,
                    "no text for this",
                    "give an error that says what went wrong: a `string`, or a record or an enum of what the model needs to know",
                ));
            }
        }
        if item.doc.as_deref().is_none_or(|d| d.trim().is_empty()) {
            self.err(
                Diagnostic::warning(
                    "C0317",
                    format!("`{name}` has no `///` comment, and that is all a model is told of what a tool does"),
                    at,
                )
                .with_label("when should a model call this?")
                .with_note("say above it what it does and when to use it, and above a parameter what goes there: `/// Look up an order by its id.`"),
            );
        }
    }

    /// `id` is a value written outside the code being checked. Where it holds a tool, what
    /// that uses goes with it, and its type doesn't say what that is: whoever made it had to
    /// declare it, so the code needs all that they did. A function or a test needs what the
    /// file's statements declare for one of their values, and a lambda or a function in
    /// another what the one the value is in declares. Without this a tool in a top-level
    /// `let` lent what it uses to every function of the file, unsaid.
    pub(super) fn tool_from_outside(&mut self, id: &Ident) {
        if !self
            .syms
            .types
            .get(TOOL)
            .is_some_and(|d| std_ns::is_std(d.span))
        {
            return;
        }
        let Some(ty) = self.lookup_local(&id.name).map(|l| l.ty.clone()) else {
            return;
        };
        let at = self.scopes.iter().rposition(|s| s.contains_key(&id.name));
        let caps = match at {
            None => self.statements_use.clone(),
            Some(at) if self.lambdas.iter().any(|m| m.0 > at) => self.ctx.uses.owner(at),
            Some(_) => return,
        };
        if caps.is_empty() || !any_part(self, &ty, &|t| matches!(t, Ty::Named(n, _) if n == TOOL)) {
            return;
        }
        self.need(&caps, id.span, Why::Holds(&id.name));
    }

    /// `[Tool]`, `[Tool(readOnly: true)]`, `[Tool(outside: false)]`, and nothing else.
    fn tool_options(&mut self, item: &Item) {
        const NOTE: &str = "`readOnly: true` says that a call changes nothing and tells nobody anything, and `outside: true` that what it gives may hold text from strangers; `false` says the opposite, and where neither is written its `uses` decides";
        let mut marks = item.attrs.iter().filter(|a| a.path.to_string() == TOOL);
        if let Some(again) = marks.nth(1) {
            self.err(wrong(
                "`[Tool]` is here twice".into(),
                again.span,
                "say it once",
                "both options go in one: `[Tool(readOnly: true, outside: true)]`",
            ));
        }
        for a in item.attrs.iter().filter(|a| a.path.to_string() == TOOL) {
            let mut seen: Vec<&str> = Vec::new();
            for arg in &a.args {
                let name = arg.name.as_ref().map_or("", |n| n.name.as_str());
                let what = if !["readOnly", "outside"].contains(&name) {
                    "`[Tool]` takes `readOnly:` and `outside:`, and nothing else"
                } else if !matches!(arg.value.kind, ExprKind::Lit(Lit::Bool(_))) {
                    "what `[Tool]` says is `true` or `false`, written there"
                } else if seen.contains(&name) {
                    "`[Tool]` says this twice"
                } else {
                    seen.push(name);
                    continue;
                };
                // The first thing a model writes there is what the tool does.
                let text = matches!(arg.value.kind, ExprKind::Lit(Lit::Str(_)))
                    || matches!(name, "description" | "name");
                let note = match text {
                    true => "a tool is called what its function is, and what it does goes in a comment above it: `/// Look up an order by its id.`",
                    false => NOTE,
                };
                self.err(wrong(what.into(), arg.value.span, "not this", note));
            }
        }
    }

    /// The function `e` names, of type `t`, where `wanted` is a `Tool`: a tool, if it is
    /// marked as one, and an error if not. Not inlined: `expr` is on the stack once for each
    /// part of an expression, and its frame stays small.
    #[inline(never)]
    pub(super) fn as_tool(&mut self, e: &Expr, t: Ty, wanted: &Ty) -> Ty {
        // `let t: Tool? = Pay;`: a tool where one or none is wanted, which `Some(...)` makes.
        let maybe = match wanted {
            Ty::Option(inner) if self.wants_tool(inner) => Some(&**inner),
            _ => None,
        };
        if maybe.is_none() && !self.wants_tool(wanted) {
            return t;
        }
        let sig = match &e.kind {
            ExprKind::Name(id) if self.lookup_local(&id.name).is_none() => {
                self.func(&id.name).cloned()
            }
            ExprKind::Field { .. } => self
                .written_in_full(e)
                .and_then(|full| self.syms.funcs.get(&full).cloned()),
            _ => None,
        };
        let is_tool = |sig: &FnSig| {
            let all = arguments(&self.full(&sig.name));
            self.syms.types.contains_key(&all)
        };
        if let Some(inner) = maybe {
            return match sig {
                Some(sig) if is_tool(&sig) => inner.clone(),
                _ => t,
            };
        }
        let Some(sig) = sig else {
            self.err(wrong(
                "a tool is a function marked `[Tool]`, by its name".into(),
                e.span,
                "not one",
                "a model is told a tool's name, its comment and its parameters, which this hasn't got: write a function with `[Tool]` above it, and name it here",
            ));
            return Ty::Unknown;
        };
        let name = crate::project::short(&sig.name).to_string();
        if !is_tool(&sig) {
            self.err(wrong(
                format!("`{name}` isn't a tool"),
                e.span,
                "not marked `[Tool]`",
                "write `[Tool]` above the function, with a `///` comment that says what it does: that is what makes it something a model may call",
            ));
            return Ty::Unknown;
        }
        self.need(&sig.uses, e.span, Why::Offers(&name));
        wanted.clone()
    }

    fn wants_tool(&self, wanted: &Ty) -> bool {
        matches!(wanted, Ty::Named(n, _) if n == TOOL)
            && self.def(TOOL).is_some_and(|d| std_ns::is_std(d.span))
    }
}
