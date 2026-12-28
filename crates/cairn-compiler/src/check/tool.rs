//! A function marked `[Tool]`, and its name where a `Tool` is wanted (decision 0125): what a
//! model may be given to call.
//!
//! A tool's parameters are what the model fills in, so they need a schema and a reader, as an
//! answer does. They get both from a record the compiler adds for each tool, `records`, whose
//! name no program can write. The code generator makes the value (`FnGen::tool_value`): the
//! tool's name, its comment, that record's schema, and a function from it to the answer.
//!
//! A parameter of a type no model could make (an opaque record, a class, an interface, a
//! secret) is the program's to give, where it names the tool (decision 0128):
//! `CancelOrder with { db = db, me = me }`. It isn't in the record, so no model hears of it.
//!
//! What a tool uses is needed of whoever makes the value. Its type doesn't say what that is,
//! so whoever runs an agent with one declares `Agent`: that a model picks what is done, from
//! tools this code may only have been given. Every function that can end in a tool's running
//! has it, by the rule each capability goes by, wherever the tool was kept in between.

use super::state::{changes, Change};
use super::symbols::{suggest, FnSig, ParamSig, Symbols};
use super::ty::Ty;
use super::uses::Why;
use super::{std_ns, Checker};
use crate::diag::{Diagnostic, Span};
use std::collections::HashMap;

use crate::schema;
use crate::syntax::ast::{
    Expr, ExprKind, File, FnDecl, Ident, Item, ItemKind, Lit, RecordDecl, TopDecl,
};

/// `Std.Agents`' type for one.
pub const TOOL: &str = "Tool";

/// The longest name every provider takes.
const LONGEST: usize = 64;

/// What uses one of these changes nothing by it: anything else may, a request included,
/// since `Net` is the same word for reading a page and for sending a payment. What an agent
/// inside a tool does is asked about there, in the conversation it goes on with, and is in no
/// need of being asked about twice.
const ONLY_READS: &[&str] = &[
    "Clock",
    "Random",
    "Env",
    "Db.Read",
    "Fs.Read",
    "Stdin",
    "EveryOwner",
    "Llm",
    "Agent",
];

/// What uses only these gives back what is the program's own: anything else may hold text
/// that somebody else wrote, a file as much as an answer.
const OWN: &[&str] = &[
    "Clock",
    "Random",
    "Env",
    "Db",
    "Db.Read",
    "Db.Write",
    "EveryOwner",
    "Llm",
    "Agent",
];

const ARGUMENTS: &str = "'s arguments";

/// The record of the arguments of the tool `name`.
pub fn arguments(name: &str) -> String {
    format!("{name}{ARGUMENTS}")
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

/// Takes out of each tool's record what only the program could give (decision 0128), once
/// the types it names are known: what is left is what a model is asked for.
pub(super) fn leave_out(file: &File, symbols: &mut Symbols) {
    let kept = schema::Docs::default();
    for d in &file.decls {
        let TopDecl::Item(Item {
            kind: ItemKind::Record(r),
            ..
        }) = d
        else {
            continue;
        };
        if !r.name.name.ends_with(ARGUMENTS) {
            continue;
        }
        let Some(def) = symbols.types.get(&r.name.name).cloned() else {
            continue;
        };
        let ours = |t: &Ty| schema::of(t, symbols, &kept).is_err_and(|no| no.ours);
        let out: Vec<&str> = def
            .fields
            .iter()
            .filter(|f| ours(&f.ty))
            .map(|f| f.name.as_str())
            .collect();
        if out.is_empty() {
            continue;
        }
        let mut left = (*def).clone();
        left.fields.retain(|f| !out.contains(&f.name.as_str()));
        if let Some(ctor) = &mut left.ctor {
            ctor.retain(|p| !out.contains(&p.name.as_str()));
        }
        symbols.types.insert(r.name.name.clone(), left.into());
    }
}

/// What a tool counts as (`state_report::tools_count_as`), for the value made of it.
#[derive(Clone, Copy)]
pub struct Said {
    /// Whether a call of it may change something, and whether what it gives may hold text
    /// from outside the program: what decides when an agent asks (`Agent.Run`).
    pub changes: bool,
    pub outside: bool,
    /// Whether its declaration says the second, so that nothing it is given changes it.
    pub settled: bool,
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

const GIVES: &str = "`with` gives a tool those of its parameters that no model could, by name, each once: `CancelOrder with { db = db, me = me }`";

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
            if let Err(no) = crate::schema::of(&s.ty, &self.syms, &self.schemas) {
                // The program's to give, where it names the tool. What a tool does to it is
                // there after the call, and no `uses` says so.
                if no.ours {
                    if changes(self, &s.ty) != Change::No {
                        let all = self.full(&sig.name).to_string();
                        self.state.kept.given_open.insert(all);
                    }
                    continue;
                }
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
            if let Err(no) = crate::schema::of(&all, &self.syms, &self.schemas) {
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
            // `Mcp.Answer(request, [Pay])` in a file that hasn't opened where `Tool` is.
            let unopened = matches!(wanted, Ty::Named(n, _) if n == TOOL && self.def(n).is_none());
            if unopened && self.function_named(e).is_some_and(|sig| self.is_tool(&sig)) {
                self.err(wrong(
                    "a function is a `Tool` where `Std.Agents` is opened".into(),
                    e.span,
                    "a tool, by its name",
                    "add `using Std.Agents;` at the top of the file",
                ));
                return Ty::Unknown;
            }
            return t;
        }
        let sig = self.function_named(e);
        if let Some(inner) = maybe {
            return match sig {
                Some(sig) if self.is_tool(&sig) => inner.clone(),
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
        if !self.marked_as_tool(&sig, e.span) {
            return Ty::Unknown;
        }
        self.need_given(&sig, &[], e.span, true);
        let name = crate::project::short(&sig.name).to_string();
        self.need(&sig.uses, e.span, Why::Offers(&name));
        wanted.clone()
    }

    /// `CancelOrder with { db = db, me = me }`: a tool and what the program gives it
    /// (decision 0128). `None` where `base` names no function, and this is a record's `with`.
    #[inline(never)]
    pub(super) fn tool_with(&mut self, base: &Expr, fields: &[(Ident, Expr)]) -> Option<Ty> {
        let sig = self.function_named(base)?;
        self.value(base, None);
        if !self.marked_as_tool(&sig, base.span) {
            for (_, value) in fields {
                self.value(value, None);
            }
            return Some(Ty::Unknown);
        }
        let name = crate::project::short(&sig.name).to_string();
        let ours: Vec<ParamSig> = self.programs(&sig).into_iter().cloned().collect();
        let mut given: Vec<&str> = Vec::new();
        let mut known = true;
        let mut brings = false;
        for (field, value) in fields {
            let is = |p: &&ParamSig| p.name == field.name;
            let Some(p) = sig.params.iter().find(is) else {
                let near = suggest(&field.name, sig.params.iter().map(|p| p.name.as_str()));
                let label = match near {
                    Some(near) => format!("did you mean `{near}`?"),
                    None => "not one of its parameters".into(),
                };
                let what = format!("`{name}` has no parameter `{}`", field.name);
                self.err(wrong(what, field.span, &label, GIVES));
                self.value(value, None);
                known = false;
                continue;
            };
            self.locals.uses.push((field.span, p.span));
            let found = self.value(value, Some(&p.ty));
            self.expect_expr(value, &found, &p.ty);
            brings |= !self.written_out(value) && self.may_bring_text(&p.ty);
            if given.contains(&field.name.as_str()) {
                let what = format!("`{}` is given twice", field.name);
                self.err(wrong(what, field.span, "given above", GIVES));
            } else if !ours.iter().any(|p| p.name == field.name) {
                self.err(wrong(
                    format!("the model gives `{name}` its `{}`, so the program can't", field.name),
                    field.span,
                    "the model fills this in",
                    "a parameter is the program's when no model could make its type, which shows where the tool is declared: give it an opaque type of its own (`opaque record Limit(long Cents);`)",
                ));
            }
            given.push(&field.name);
        }
        if let (true, Some((first, _))) = (brings, fields.first()) {
            let tool = self.full(&sig.name).to_string();
            self.note_given(first.span.start, tool);
        }
        // One written wrong is likely the one that is missing.
        if known {
            self.need_given(&sig, &given, base.span, false);
        }
        self.need(&sig.uses, base.span, Why::Offers(&name));
        Some(Ty::Named(TOOL.into(), Vec::new()))
    }

    /// The function `e` names, if that is what it is.
    fn function_named(&self, e: &Expr) -> Option<FnSig> {
        match &e.kind {
            ExprKind::Name(id) if self.lookup_local(&id.name).is_none() => {
                self.func(&id.name).cloned()
            }
            ExprKind::Field { .. } => {
                let full = self.written_in_full(e)?;
                self.syms.funcs.get(&full).cloned()
            }
            _ => None,
        }
    }

    fn is_tool(&self, sig: &FnSig) -> bool {
        let all = arguments(&self.full(&sig.name));
        self.syms.types.contains_key(&all)
    }

    /// Whether the function is a tool, once it has been said if it isn't.
    fn marked_as_tool(&mut self, sig: &FnSig, at: Span) -> bool {
        let marked = self.is_tool(sig);
        if !marked {
            let name = crate::project::short(&sig.name);
            self.err(wrong(
                format!("`{name}` isn't a tool"),
                at,
                "not marked `[Tool]`",
                "write `[Tool]` above the function, with a `///` comment that says what it does: that is what makes it something a model may call",
            ));
        }
        marked
    }

    /// The parameters of a tool that the program gives: those a model isn't asked for.
    fn programs<'s>(&self, sig: &'s FnSig) -> Vec<&'s ParamSig> {
        let all = arguments(&self.full(&sig.name));
        let Some(asked) = self.syms.types.get(&all) else {
            return Vec::new();
        };
        let ours = |p: &&ParamSig| asked.field(&p.name).is_none();
        sig.params.iter().filter(ours).collect()
    }

    /// Says which of its parameters the tool named at `at` still needs of the program, when
    /// `given` are the ones it was given. `bare` says there is no `with` there yet.
    fn need_given(&mut self, sig: &FnSig, given: &[&str], at: Span, bare: bool) {
        let ours = self.programs(sig);
        let missing = |p: &&&ParamSig| !given.contains(&p.name.as_str());
        let Some(first) = ours.iter().find(missing) else {
            return;
        };
        let name = crate::project::short(&sig.name);
        let a = super::article(&first.ty.to_string());
        let what = format!(
            "`{name}` needs its `{}` from the program: no model could make {a} `{}`",
            first.name, first.ty
        );
        let all: Vec<String> = ours.iter().map(|p| format!("{0} = ...", p.name)).collect();
        let note = format!(
            "give it where the tool is named, and no model hears of it: `{name} with {{ {} }}`",
            all.join(", ")
        );
        // The program may well have a value of that name and type here.
        let here = |p: &&ParamSig| self.lookup_local(&p.name).is_some_and(|l| l.ty == p.ty);
        let mut d = wrong(what, at, "the program has to give this", &note);
        // Of a type that only holds one, which part it is.
        if let Err(no) = schema::of(&first.ty, &self.syms, &self.schemas) {
            if no.what.starts_with('`') {
                d = d.with_note(no.what);
            }
        }
        if bare && ours.iter().all(here) {
            let all: Vec<String> = ours.iter().map(|p| format!("{0} = {0}", p.name)).collect();
            let edit = crate::diag::Edit {
                span: Span::new(at.end as usize, at.end as usize),
                replacement: format!(" with {{ {} }}", all.join(", ")),
            };
            d = d.with_fix("give it what is here", vec![edit]);
        }
        self.err(d);
    }

    fn wants_tool(&self, wanted: &Ty) -> bool {
        matches!(wanted, Ty::Named(n, _) if n == TOOL)
            && self.def(TOOL).is_some_and(|d| std_ns::is_std(d.span))
    }
}
