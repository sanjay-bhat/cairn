//! Functions that keep state across calls (decision 0072, from research H-2).
//!
//! Chapter 3 says a function with no `uses`, given nothing that uses something, is pure:
//! the same arguments give the same result, which replay, durable runs and a handler that
//! shares nothing between requests rely on. A function that reaches a top-level value that
//! changes is not: an answer cache in a top-level `Map` gives Bob what was written for
//! Alice. This works out which functions keep state.
//!
//! A function keeps state if it writes a top-level `var`, reads or changes a top-level
//! value whose type can change (a class, a list, a map, a set, a deque, a buffer, a stream,
//! or a record, tuple or option holding one), or mentions a function or method that keeps
//! state. Only the entry file has top-level values that live between calls: anywhere else
//! a top-level `let` is a constant, written in where it is used (decision 0039). But code
//! anywhere can come to them: no other file can name the entry file's declarations, and any
//! can call a method that an `extend` block there gave to a type it knows. So each file's
//! check keeps what its own code mentions, and a project's are joined (`state_report.rs`).
//!
//! **Some types don't say.** A function value may be a lambda that changes what it captured,
//! and an interface or a type parameter may stand for a record that holds a list. So a
//! `let` of such a type is followed to what it was given: a lambda or a named function is a
//! place in the graph like any function, and so is a value of an interface made there of a
//! type that can't change. Any other (what a call gave back, a parameter) can't be seen
//! into, and counts as state (the security review of 23 December 2026: `store.Put(x)`,
//! `store` being an interface over a list, gave each caller what the one before had sent).
//!
//! **Some calls aren't written.** `$"{x}"` calls `ToString`, `<` calls `CompareTo`, and a
//! call through an interface reaches whichever type is behind it. A value of a type has to
//! come from somewhere the function reaches, so mentioning a type counts as a call of the
//! methods it has that can be called without being named (`made_edges`).
//!
//! **A way the rule doesn't know of must not pass in silence.** Every call of a declaration
//! goes through `call_sig`, and every use of one as a value through `as_value`: both keep the
//! place it is declared at (`note_decl`), whatever it was found by. A place whose body
//! wasn't followed counts as state, and stops a debug build. And the tests hold what is kept
//! against the calls the compiled program makes (`unfollowed.rs`).
//!
//! A `[Tool]` refuses a function that keeps state, and so does a handler given to
//! `Http.Serve` (C0295): each request in flight has an instance of the program to itself
//! (decision 0078), so what a handler kept would be there for some requests and not for
//! others. A `[Durable]` function and compile-time evaluation do the same when each is
//! built.

use super::state_report::{self, decl_key, made_key, Kept, Touch, Unless};
use super::symbols::{DefKind, FnSig};
use super::ty::Ty;
use super::{std_ns, Checker};
use crate::diag::Span;
use crate::syntax::ast::{Expr, ExprKind, File, Ident, Lit, StrSegment};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// What a file's functions touch and call, as their bodies are checked, and what is worked
/// out on the way.
#[derive(Default)]
pub(super) struct StateGraph {
    pub(super) kept: Kept,
    /// The `let`s whose value is followed, by where the name is written: the key what they
    /// were given is kept under.
    values: HashMap<u32, String>,
    /// What the type of each value says, by where its name is written: it may be a thousand
    /// parts to read through, and is asked about at each mention.
    known: HashMap<u32, Rc<Known>>,
    /// What each type asked about says (`changes`).
    asked: RefCell<HashMap<Ty, Change>>,
    /// The `let`s that can't change whatever their type says, by where the name is written.
    pub(super) settled: HashSet<u32>,
    /// The `let`s that hold a list, a map, a set or a deque written there, whose parts can't
    /// change (`unchanged.rs`).
    pub(super) tables: HashSet<u32>,
    /// The classes of this file with a field assigned other than by a constructor on the
    /// object it makes.
    pub(super) assigned: HashSet<String>,
    /// Where a member's name is written and is one of the language's own that only read.
    pub(super) reading: HashSet<u32>,
    /// The top-level `let`s whose value is written out there, by where the name is.
    pub(super) plain: HashSet<u32>,
    /// The `let`s of a function whose own mentions are followed (`values`), so that what it
    /// reads is counted there.
    told: HashSet<u32>,
    /// Where a value's name is written only to read what the value holds.
    pub(super) read: HashSet<u32>,
    /// Where a value's name is written to assign to a part of it.
    pub(super) changed: HashSet<u32>,
}

/// What a value's type says of it: whether it can change, the types in it, each once, as the
/// keys their making is counted under, and whether it may hold text.
struct Known {
    change: Change,
    made: Vec<String>,
    text: bool,
}

/// Whether a value of `ty` may hold text. One that can't brings none from outside. What an
/// interface or an object of JavaScript's holds isn't said, so it may.
fn may_hold_text(c: &Checker, ty: &Ty) -> bool {
    any_part(c, ty, &|t| holds_text(c, t))
}

/// The same of `t` alone, whatever its parts and its fields are.
fn holds_text(c: &Checker, t: &Ty) -> bool {
    let unsaid = |n: &str| match c.syms.types.get(n) {
        Some(d) => d.kind == DefKind::Interface || c.syms.hosts.contains_key(n),
        None => true,
    };
    !matches!(
        t,
        Ty::Int
            | Ty::Long
            | Ty::Byte
            | Ty::Float
            | Ty::Double
            | Ty::Bool
            | Ty::Void
            | Ty::Option(_)
            | Ty::Result(..)
            | Ty::Tuple(_)
            | Ty::List(_)
            | Ty::Map(..)
            | Ty::Set(_)
            | Ty::Deque(_)
            | Ty::Named(..)
    ) || matches!(t, Ty::Named(n, _) if unsaid(n))
}

/// Whether a value of `ty` that a tool is given may bring it text from outside. An owner (a
/// type a migration names, decision 0129) says who somebody is, and a secret never becomes
/// text: neither does, by itself or in something that holds one.
fn may_bring_text(c: &mut Checker, ty: &Ty) -> bool {
    let mut seen = HashSet::new();
    let mut stack = vec![ty.clone()];
    while let Some(t) = stack.pop() {
        if c.is_secret(&t) || c.owner_type(&t).is_some() {
            continue;
        }
        if holds_text(c, &t) {
            return true;
        }
        if let Ty::Named(n, _) = &t {
            if let Some(d) = c.syms.types.get(n).filter(|_| seen.insert(n.clone())) {
                stack.extend(state_report::held(d).cloned());
            }
        }
        if !matches!(t, Ty::Func(..)) {
            stack.extend(t.parts().into_iter().cloned());
        }
    }
    false
}

/// The keys under which the making of each type in `ty` is counted, each once.
fn made_keys(ty: &Ty) -> Vec<String> {
    let mut stack = vec![ty];
    let mut seen = HashSet::new();
    let mut keys = Vec::new();
    while let Some(t) = stack.pop() {
        if let Ty::Named(n, _) = t {
            if seen.insert(n) {
                keys.push(made_key(n));
            }
        }
        stack.extend(t.parts());
    }
    keys
}

/// Whether a value of a type can change in place.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Change {
    No,
    /// The type doesn't say: a function, an interface, a type parameter, or something
    /// holding one.
    Unseen,
    /// A class, a collection, a buffer, a stream, or something holding one.
    Yes,
}

/// Whether a value of `t` can be changed in place. A type's answer is kept: each mention of
/// a value asks, and a record may have thousands of fields.
pub(super) fn changes(c: &Checker, t: &Ty) -> Change {
    if let Some(known) = c.state.asked.borrow().get(t) {
        return *known;
    }
    let found = changes_in(c, t, false, &mut HashSet::new());
    c.state.asked.borrow_mut().insert(t.clone(), found);
    found
}

/// The same, with the named types already looked into: a record can hold itself
/// (`record Node(int Value, Node? Next)`), and looking again would never end (fuzz seed 46).
/// `inside` says `t` is a field's type, where a type parameter is the type's own: what it
/// stands for is among the type's arguments, which are asked about where it is used.
fn changes_in(c: &Checker, t: &Ty, inside: bool, seen: &mut HashSet<String>) -> Change {
    match t {
        Ty::List(_) | Ty::Map(..) | Ty::Set(_) | Ty::Deque(_) | Ty::Buffer(_) => Change::Yes,
        // Taking a stream's next item leaves it one item further on.
        Ty::Stream(_) => Change::Yes,
        Ty::Func(..) => Change::Unseen,
        Ty::Param(_) if !inside => Change::Unseen,
        // The language's own interfaces (`Comparable<T>`) say no more than a program's.
        Ty::Opaque(..) => Change::Unseen,
        // A finished task gives every caller the same value.
        Ty::Option(x) | Ty::Task(x) => changes_in(c, x, inside, seen),
        Ty::Result(a, b) => changes_in(c, a, inside, seen).max(changes_in(c, b, inside, seen)),
        Ty::Tuple(xs) => most(xs.iter(), |x| changes_in(c, x, inside, seen)),
        Ty::Named(n, args) => {
            let of_args = most(args.iter(), |a| changes_in(c, a, inside, seen));
            if of_args == Change::Yes || !seen.insert(n.clone()) {
                return of_args;
            }
            let Some(d) = c.syms.types.get(n) else {
                return of_args;
            };
            // A `Secret` holds the host's own function that opens it, which keeps nothing.
            if std_ns::is_std(d.span) && crate::project::short(n) == super::symbols::SECRET {
                return of_args;
            }
            of_args.max(match d.kind {
                DefKind::Class => Change::Yes,
                DefKind::Interface => Change::Unseen,
                DefKind::Record | DefKind::Enum => {
                    let cases = d.cases.iter().flat_map(|k| k.fields.iter().flatten());
                    let fields = d.fields.iter().map(|f| &f.ty);
                    most(fields.chain(cases.map(|f| &f.ty)), |t| {
                        changes_in(c, t, true, seen)
                    })
                }
            })
        }
        _ => Change::No,
    }
}

/// Whether `is` holds of `ty` or of anything a value of it holds: its parts, and the fields
/// of the types named in it. What a function takes and gives isn't held.
pub(super) fn any_part(c: &Checker, ty: &Ty, is: &dyn Fn(&Ty) -> bool) -> bool {
    let mut seen = HashSet::new();
    let mut stack = vec![ty.clone()];
    while let Some(t) = stack.pop() {
        if is(&t) {
            return true;
        }
        if let Ty::Named(n, _) = &t {
            if let Some(d) = c.syms.types.get(n).filter(|_| seen.insert(n.clone())) {
                stack.extend(state_report::held(d).cloned());
            }
        }
        if !matches!(t, Ty::Func(..)) {
            stack.extend(t.parts().into_iter().cloned());
        }
    }
    false
}

/// The most any of them says, asking no further once one says yes.
fn most<'t>(types: impl Iterator<Item = &'t Ty>, mut ask: impl FnMut(&'t Ty) -> Change) -> Change {
    let mut found = Change::No;
    for t in types {
        found = found.max(ask(t));
        if found == Change::Yes {
            break;
        }
    }
    found
}

impl Checker<'_> {
    /// Who a mention of a name counts against, the name being declared in the scope `at`:
    /// each value being followed that the name is outside of, and, for a top-level name
    /// seen from a function (`None`), the function. A lambda in a function counts as it.
    pub(super) fn holders(&self, at: Option<usize>) -> Vec<String> {
        let outside = |depth: &usize| at.is_none_or(|at| at < *depth);
        let frames = self.ctx.frames.iter().filter(|(_, d)| outside(d));
        let own = self.ctx.state_key.iter().filter(|_| at.is_none());
        frames.map(|(k, _)| k).chain(own).cloned().collect()
    }

    fn touch(
        &mut self,
        holders: Vec<String>,
        name: &str,
        span: Span,
        unseen: bool,
        unless: Option<Unless>,
    ) {
        for key in holders {
            let touch = Touch {
                span,
                name: name.to_string(),
                unseen,
                given: false,
                unless: unless.clone(),
            };
            self.state.kept.touch(key, touch);
        }
    }

    /// The local or top-level value `id` is mentioned, or assigned to (`write`): whatever
    /// it outlives touches it, if it can see a change.
    pub(super) fn touch_value(&mut self, id: &Ident, write: bool) {
        let at = self.scopes.iter().rposition(|s| s.contains_key(&id.name));
        let holders = self.holders(at);
        if holders.is_empty() {
            return;
        }
        let Some(local) = self.lookup_local(&id.name) else {
            return;
        };
        let (place, var) = (local.def, local.mutable());
        let def = place.start;
        let known = match self.state.known.get(&def).cloned() {
            Some(known) => known,
            None => {
                let known = Rc::new(Known {
                    change: changes(self, &local.ty),
                    made: made_keys(&local.ty),
                    text: may_hold_text(self, &local.ty),
                });
                // A type not all known yet may still turn out to change.
                if !place.is_empty() && !local.ty.has_unknown() {
                    self.state.known.insert(def, known.clone());
                }
                known
            }
        };
        for key in &known.made {
            self.count_call(holders.clone(), key.clone());
        }
        let top = at.is_none() || self.ctx.state_key.is_none();
        let said = self.state.plain.contains(&def) || self.state.told.contains(&def);
        if top && !said && known.text {
            self.state.kept.reads.extend(holders.iter().cloned());
        }
        let change = known.change;
        if write && var {
            self.touch(holders, &id.name, id.span, false, None);
        } else if change != Change::No && !self.state.settled.contains(&def) {
            let value = self.state.values.get(&def).cloned();
            let followed = value.is_some();
            if let Some(value) = value {
                self.count_call(holders.clone(), value);
            }
            let unless = match self.state.tables.contains(&def) {
                true => Some(Unless::Read(def)),
                false if var => None,
                false => self.kept_class(def),
            };
            if !followed || unless.is_some() {
                self.touch(holders, &id.name, id.span, change == Change::Unseen, unless);
            }
        }
    }

    /// Whether what a tool is given may hold text from outside, by its type.
    pub(super) fn may_bring_text(&mut self, ty: &Ty) -> bool {
        may_bring_text(self, ty)
    }

    /// `tool` is given such a value in the code being checked, the first named at `at`.
    pub(super) fn note_given(&mut self, at: u32, tool: String) {
        let by = self.holders(None);
        let given = &mut self.state.kept.given;
        given.insert(at, state_report::Given { tool, by });
    }

    /// `this`, or a member of it by its bare name, is mentioned: a lambda in a method that
    /// is followed, or given to `Http.Serve`, has it from outside.
    pub(super) fn touch_this(&mut self, member: Option<&Ident>, span: Span) {
        if self.ctx.frames.is_empty() {
            return;
        }
        let field = member.and_then(|m| {
            let def = self.def(self.ctx.self_def.as_ref()?)?;
            let f = def.field(&m.name)?;
            Some((f.ty.clone(), f.mutable))
        });
        let change = match &field {
            Some((_, true)) => Change::Yes,
            Some((ty, false)) => changes(self, ty),
            None => match self.ctx.self_ty.clone() {
                Some(ty) => changes(self, &ty),
                None => return,
            },
        };
        if change != Change::No {
            let name = field.and(member).map_or("this", |m| m.name.as_str());
            let holders = self.ctx.frames.iter().map(|(k, _)| k.clone()).collect();
            let unless = self
                .ctx
                .self_ty
                .clone()
                .and_then(|t| self.class_of_values(&t));
            self.touch(holders, name, span, change == Change::Unseen, unless);
        }
    }

    fn count_call(&mut self, holders: Vec<String>, callee: String) {
        for key in holders {
            if key != callee {
                self.state
                    .kept
                    .calls
                    .entry(key)
                    .or_default()
                    .add(callee.clone());
            }
        }
    }

    /// The code being checked mentions the function or method `callee`.
    pub(super) fn note_call(&mut self, callee: String) {
        let holders = self.holders(None);
        self.count_call(holders, callee);
    }

    /// The function or method that `sig` is of is called, or used as a value: kept by where it
    /// is declared, however it was found, so that no way of finding one can be forgotten.
    pub(super) fn note_decl(&mut self, sig: &FnSig) {
        if self.ctx.state_key.is_none() && self.ctx.frames.is_empty() {
            return;
        }
        let holders = self.holders(None);
        self.note_held(sig, holders);
    }

    /// The same, said later of code that was written in `holders`.
    pub(super) fn note_held(&mut self, sig: &FnSig, holders: Vec<String>) {
        let key = decl_key(sig.span, &sig.name, Span::at(self.base).file());
        let called = &mut self.state.kept.called;
        if !called.contains_key(&key) {
            called.insert(key.clone(), (sig.span, sig.name.clone()));
        }
        self.count_call(holders, key);
    }

    /// The function or method `sig` as a value, at `span`: its type.
    pub(super) fn as_value(&mut self, sig: &FnSig, span: Span) -> Ty {
        self.note_decl(sig);
        self.may_use(sig, span, false);
        sig.func_ty()
    }

    /// The body of what `sig` is of is checked under `key`. `written` is where
    /// the code is, and `open` says its types are its callers' (a generic, an interface's).
    pub(super) fn note_body(&mut self, sig: &FnSig, key: &str, written: Span, open: bool) {
        // By the key this file's mentions have, and by the one another file's have.
        let file = sig.span.file();
        for from in [file, usize::MAX] {
            let by = decl_key(sig.span, &sig.name, from);
            let bodies = self.state.kept.bodies.entry(by).or_default();
            bodies.push(key.to_string());
        }
        if cfg!(debug_assertions) {
            let declares = self.state.kept.declares.entry(key.to_string()).or_default();
            declares.extend(sig.uses.iter().cloned());
        }
        self.note_place(key, written, open);
    }

    /// What `sig` is of is written in JavaScript: there is nothing here to follow.
    pub(super) fn note_bodyless(&mut self, sig: &FnSig) {
        let key = decl_key(sig.span, &sig.name, sig.span.file());
        self.note_body(sig, &key, Span::at(sig.span.start), true);
    }

    /// Code checked under `key` that nothing calls by its name: a field's first value.
    pub(super) fn note_place(&mut self, key: &str, written: Span, open: bool) {
        if cfg!(debug_assertions) {
            self.state
                .kept
                .places
                .push((written, key.to_string(), open));
        }
    }

    /// A use of the member `name` of the type `owner`. Not inlined: `method_call` is on
    /// the stack once for each call of a chain, and its frame stays small.
    #[inline(never)]
    pub(super) fn note_member(&mut self, owner: &str, name: &str) {
        if self.ctx.state_key.is_some() || !self.ctx.frames.is_empty() {
            self.note_call(self.member_key(owner, name));
        }
    }

    /// The key of the member `name` of a type, by the type's full name: a file's own code
    /// calls it by its short one. A type's constructor, with its fields' first values, is
    /// `()`.
    pub(super) fn member_key(&self, owner: &str, name: &str) -> String {
        let owner = self.def(owner).map_or(owner, |d| &d.name);
        format!("{owner}#{name}")
    }

    /// The type `owner` is named where a value of it can come from: `Cache.Shared()`, an
    /// enum's case, `Json.Read<Cache>(text)`.
    pub(super) fn note_type(&mut self, owner: &str) {
        self.note_member(owner, "<made>");
        // An enum's case is made by naming it, and its fields may have first values.
        if self.def(owner).is_some_and(|d| d.kind == DefKind::Enum) {
            self.note_member(owner, "()");
        }
    }

    /// `Cache(...)`: its constructor runs, and there is a value of it.
    pub(super) fn note_construct(&mut self, owner: &str) {
        self.note_member(owner, "()");
        self.note_member(owner, "<made>");
    }

    /// A value of `ty`, declared in the scope `at`, is here: so are the methods of its types
    /// that are called without being named.
    fn made(&mut self, ty: &Ty, at: Option<usize>) {
        for key in made_keys(ty) {
            let holders = self.holders(at);
            self.count_call(holders, key);
        }
    }

    /// A type written in the code being checked, or in the signature of the function it is
    /// in: a value of it may be made there from data.
    pub(super) fn note_written_type(&mut self, ty: &Ty) {
        if self.ctx.state_key.is_some() || !self.ctx.frames.is_empty() {
            self.made(ty, None);
        }
    }

    pub(super) fn note_tool(&mut self, key: String, span: Span) {
        self.state.kept.tools.push((key, span));
    }

    /// `Http.Serve(handler)`, called at `call` with the handler written at `span`: the key
    /// under which what the handler touches and mentions is kept while the call is checked.
    pub(super) fn note_handler(&mut self, call: Span, span: Span) -> String {
        let key = format!("<handler {}>", call.start);
        self.state.kept.handlers.push((key.clone(), span));
        self.note_place(&key, span, false);
        key
    }

    /// The handler of that call is written `e`. One that isn't followed (`Make()`, a field)
    /// may have captured something that changes.
    pub(super) fn note_handler_value(&mut self, key: &str, e: &Expr) {
        if !self.followed(e, true) && !self.is_hole(e) {
            let from = e.span.start.saturating_sub(self.base) as usize;
            let to = e.span.end.saturating_sub(self.base) as usize;
            let written = self.src.get(from..to).unwrap_or_default();
            let line = written.lines().next().unwrap_or_default();
            let mut name: String = line.chars().take(40).collect();
            if name.len() < written.len() {
                name.push_str("...");
            }
            let touch = Touch {
                span: e.span,
                name,
                unseen: true,
                given: true,
                unless: None,
            };
            self.state.kept.touch(key.to_string(), touch);
        }
    }

    /// The key a `let`'s value is kept under while it is checked, if the value can be
    /// followed.
    pub(super) fn follow_let(
        &mut self,
        name: &Ident,
        init: &Expr,
        declared: bool,
    ) -> Option<String> {
        // A collection written out and what a method gives may never change (`unchanged.rs`),
        // which `followed_let` can say once their types are known.
        let may_stay = matches!(init.kind, ExprKind::List(_) | ExprKind::Map(_))
            || matches!(&init.kind, ExprKind::Call { callee, .. }
                if matches!(callee.kind, ExprKind::Field { .. }));
        if !declared && !may_stay && !self.followed(init, false) {
            return None;
        }
        let key = format!("<value {}>{}", name.span.start, name.name);
        self.ctx.frames.push((key.clone(), self.scopes.len()));
        Some(key)
    }

    /// The value of the `let` that `key` is for has been checked, and is a `found` in a name
    /// of type `ty`. It is kept as followed only where its type doesn't say what it can do.
    pub(super) fn followed_let(
        &mut self,
        key: String,
        name: &Ident,
        init: &Expr,
        found: &Ty,
        ty: &Ty,
        mutable: bool,
    ) {
        self.ctx.frames.pop();
        // A call says exactly what it gives (`Mem(2)`, for a `Store`); an `if` or a `match`
        // may say the type of one of its branches.
        let exact = matches!(init.kind, ExprKind::Call { .. } | ExprKind::Name(_));
        let known = !found.has_unknown() && changes(self, found) == Change::No;
        let at = name.span.start;
        let mut seen = !mutable
            && changes(self, ty) == Change::Unseen
            && (self.followed(init, true) || (exact && known));
        if !mutable && self.is_table(init, ty) {
            self.state.tables.insert(at);
            seen = true;
        }
        if !mutable && found == ty && self.same_answer(init) {
            self.state.settled.insert(at);
        }
        if seen {
            self.state.values.insert(at, key);
            // A record of functions may hold more than them.
            if matches!(ty, Ty::Func(..)) && self.followed(init, true) {
                self.state.told.insert(at);
            }
        } else {
            self.state.kept.forget(&key);
        }
    }

    /// Whether `e` is a value written out in the program: a literal, a list, a map, a tuple,
    /// a record or an enum's case made of such, or a name for one that can't be changed: what
    /// a list was made of says nothing of what was added to it since. Nothing in it was
    /// fetched or worked out by a call.
    pub(super) fn written_out(&self, e: &Expr) -> bool {
        let all = |parts: &[Expr]| parts.iter().all(|p| self.written_out(p));
        match &e.kind {
            ExprKind::Lit(Lit::Str(parts)) => parts.iter().all(|p| match p {
                StrSegment::Expr { expr, .. } => self.written_out(expr),
                _ => true,
            }),
            ExprKind::Lit(_) => true,
            ExprKind::Tuple(parts) | ExprKind::List(parts) => all(parts),
            ExprKind::Map(pairs) => pairs
                .iter()
                .all(|(k, v)| self.written_out(k) && self.written_out(v)),
            ExprKind::Unary { expr, .. } => self.written_out(expr),
            ExprKind::Binary { lhs, rhs, .. } => self.written_out(lhs) && self.written_out(rhs),
            ExprKind::Name(id) => match self.lookup_local(&id.name) {
                Some(l) => {
                    let kept = !l.mutable() && changes(self, &l.ty) == Change::No;
                    kept && self.state.plain.contains(&l.def.start)
                }
                None => id.name == "None",
            },
            // An enum's case with nothing in it.
            ExprKind::Field { base, name } => self.case_of(base, name) == Some(0),
            ExprKind::Call { callee, args } => {
                // As many as it has: a field's first value could be anything.
                let takes = match &callee.kind {
                    // A lambda may have the name of a record.
                    ExprKind::Name(id) if self.lookup_local(&id.name).is_some() => None,
                    ExprKind::Name(id) if ["Some", "Ok", "Err"].contains(&id.name.as_str()) => {
                        Some(1)
                    }
                    ExprKind::Name(id) => self
                        .def(&id.name)
                        .filter(|d| d.kind == DefKind::Record && self.func(&id.name).is_none())
                        .map(|d| d.fields.len()),
                    ExprKind::Field { base, name } => self.case_of(base, name),
                    _ => None,
                };
                takes == Some(args.len()) && args.iter().all(|a| self.written_out(&a.value))
            }
            _ => false,
        }
    }

    /// How many fields the case `name` of the enum `base` has, where they are that.
    fn case_of(&self, base: &Expr, name: &Ident) -> Option<usize> {
        let ExprKind::Name(id) = &base.kind else {
            return None;
        };
        if self.lookup_local(&id.name).is_some() {
            return None;
        }
        let d = self.def(&id.name).filter(|d| d.kind == DefKind::Enum)?;
        Some(d.case(&name.name)?.fields.as_ref().map_or(0, Vec::len))
    }

    /// A local function is followed as a lambda is: the key its body is kept under.
    pub(super) fn follow_local_fn(&mut self, name: &str, span: Span) -> (String, usize) {
        let key = format!("<value {}>{name}", span.start);
        self.state.values.insert(span.start, key.clone());
        (key, self.scopes.len())
    }

    /// Whether everything the value of `e` can do later is in what checking `e` mentions: a
    /// lambda, a function or a value by its name, a method, a choice of these, or a record or
    /// a tuple of them. (What a name stands for is asked where it is mentioned.) `checked`
    /// says `e` has been, so that the types of its parts are known: until then, whatever may
    /// turn out to be followed is.
    pub(super) fn followed(&self, e: &Expr, checked: bool) -> bool {
        match &e.kind {
            ExprKind::Lambda { .. } | ExprKind::Name(_) => true,
            ExprKind::If {
                then,
                otherwise: Some(other),
                ..
            } => self.followed(then, checked) && self.followed(other, checked),
            // A record's constructor keeps what it is given and does nothing more, and its
            // fields' first values are its own (`()`).
            ExprKind::Call { callee, args } => {
                let ExprKind::Name(id) = &callee.kind else {
                    return false;
                };
                self.lookup_local(&id.name).is_none()
                    && self.self_member(&id.name).is_none()
                    && self
                        .def(&id.name)
                        .is_some_and(|d| d.kind == DefKind::Record)
                    && args.iter().all(|a| self.part_followed(&a.value, checked))
            }
            ExprKind::Tuple(parts) => parts.iter().all(|p| self.part_followed(p, checked)),
            // A tool holds what the program gives it, and does what its function does.
            ExprKind::With { base, fields } => {
                let tool = Ty::Named(super::tool::TOOL.into(), Vec::new());
                (!checked || self.types.at(e.span) == tool)
                    && self.followed(base, checked)
                    && fields.iter().all(|(_, v)| self.part_followed(v, checked))
            }
            ExprKind::Field { base, name } => {
                let owner = match &base.kind {
                    ExprKind::This => self.ctx.self_def.clone(),
                    ExprKind::Name(id) => match self.lookup_local(&id.name).map(|l| &l.ty) {
                        Some(Ty::Named(n, _)) => Some(n.clone()),
                        Some(_) => None,
                        None => Some(self.full(&id.name)),
                    },
                    _ => None,
                };
                owner.is_some_and(|o| self.method_of(&o, &name.name).is_some())
            }
            _ => false,
        }
    }

    /// The same of a part of a larger value, which may also be of a type that can't change.
    pub(super) fn part_followed(&self, e: &Expr, checked: bool) -> bool {
        let t = self.types.at(e.span);
        !checked || self.followed(e, true) || (!t.has_unknown() && changes(self, &t) == Change::No)
    }

    /// After the file's items are checked: each `[Tool]` that keeps state is an error, and
    /// so is each handler given to `Http.Serve`. In a project the other files' code may show
    /// more (`Database`).
    pub(super) fn report_state(&mut self, file: &File) {
        self.excuse_unchanged(file);
        let (src, base) = (self.src, self.base);
        self.state.kept.file = Span::at(base).file();
        // A file that doesn't check may have a call of something with no body.
        let clean = !self.diags.iter().any(|d| d.is_error());
        let found = {
            let line = |at: Span| {
                let local = at.start.saturating_sub(base) as usize;
                let line = src[..local.min(src.len())].matches('\n').count() + 1;
                format!("line {line}")
            };
            state_report::report(
                &[&self.state.kept],
                &self.state.kept,
                &self.syms,
                &line,
                clean,
            )
        };
        for d in found {
            self.err(d);
        }
    }
}
