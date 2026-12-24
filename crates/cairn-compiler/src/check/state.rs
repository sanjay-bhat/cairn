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
//! a top-level `let` is a constant, written in where it is used (decision 0039), and no
//! other file can name the entry file's declarations. So the whole graph is in one file's
//! check.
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
//! A `[Tool]` refuses a function that keeps state, and so does a handler given to
//! `Http.Serve` (C0295): each request in flight has an instance of the program to itself
//! (decision 0078), so what a handler kept would be there for some requests and not for
//! others. A `[Durable]` function and compile-time evaluation do the same when each is
//! built.

use super::symbols::DefKind;
use super::ty::Ty;
use super::{std_ns, Checker};
use crate::diag::{Diagnostic, Span};
use crate::syntax::ast::{Expr, ExprKind, Ident};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

/// What the entry file's functions touch and call, as their bodies are checked.
#[derive(Default)]
pub(super) struct StateGraph {
    /// A function's or method's first touch of a value that outlives it.
    touches: HashMap<String, Touch>,
    /// What each function or method mentions: `Answer`, `Cache#Get`.
    calls: HashMap<String, Mentions>,
    /// The `[Tool]` functions, by key, with where their names are written.
    tools: Vec<(String, Span)>,
    /// The handlers given to `Http.Serve`, each under a key of its own, with where the
    /// handler is written.
    handlers: Vec<(String, Span)>,
    /// The `let`s whose value is followed, by where the name is written: the key what they
    /// were given is kept under.
    values: HashMap<u32, String>,
    /// What the type of each value says, by where its name is written: it may be a thousand
    /// parts to read through, and is asked about at each mention.
    known: HashMap<u32, Rc<Known>>,
    /// What each type asked about says (`changes`).
    asked: RefCell<HashMap<Ty, Change>>,
}

/// What a value's type says of it: whether it can change, and the types in it, each once, as
/// the keys their making is counted under.
struct Known {
    change: Change,
    made: Vec<String>,
}

struct Touch {
    span: Span,
    name: String,
    /// It may hold something that changes, and nothing says whether it does.
    unseen: bool,
    /// It is the handler itself, written as something that isn't followed.
    given: bool,
}

/// What a function mentions, each once, in the order first met.
#[derive(Default)]
struct Mentions {
    order: Vec<String>,
    seen: HashSet<String>,
}

impl Mentions {
    fn add(&mut self, callee: String) {
        if self.seen.insert(callee.clone()) {
            self.order.push(callee);
        }
    }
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
enum Change {
    No,
    /// The type doesn't say: a function, an interface, a type parameter, or something
    /// holding one.
    Unseen,
    /// A class, a collection, a buffer, a stream, or something holding one.
    Yes,
}

/// Whether a value of `t` can be changed in place. A type's answer is kept: each mention of
/// a value asks, and a record may have thousands of fields.
fn changes(c: &Checker, t: &Ty) -> Change {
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
        Ty::Opaque(n, _) if !matches!(n.as_str(), "AgentError" | "ModelError" | "Schema") => {
            Change::Unseen
        }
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

/// The methods the language calls without their being named.
const UNNAMED: &[&str] = &["ToString", "CompareTo"];

/// The key that stands for having a value of a type: `Cache#<made>`.
fn made_key(owner: &str) -> String {
    format!("{owner}#<made>")
}

impl Checker<'_> {
    /// Who a mention of a name counts against, the name being declared in the scope `at`:
    /// each value being followed that the name is outside of, and, for a top-level name
    /// seen from a function (`None`), the function. A lambda in a function counts as it.
    fn holders(&self, at: Option<usize>) -> Vec<String> {
        let outside = |depth: &usize| at.is_none_or(|at| at < *depth);
        let frames = self.ctx.frames.iter().filter(|(_, d)| outside(d));
        let own = self.ctx.state_key.iter().filter(|_| at.is_none());
        frames.map(|(k, _)| k).chain(own).cloned().collect()
    }

    fn touch(&mut self, holders: Vec<String>, name: &str, span: Span, unseen: bool) {
        for key in holders {
            self.state.touches.entry(key).or_insert_with(|| Touch {
                span,
                name: name.to_string(),
                unseen,
                given: false,
            });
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
        let change = known.change;
        if write && var {
            self.touch(holders, &id.name, id.span, false);
        } else if change != Change::No {
            match self.state.values.get(&def).cloned() {
                Some(value) => self.count_call(holders, value),
                None => self.touch(holders, &id.name, id.span, change == Change::Unseen),
            }
        }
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
            self.touch(holders, name, span, change == Change::Unseen);
        }
    }

    fn count_call(&mut self, holders: Vec<String>, callee: String) {
        for key in holders {
            if key != callee {
                self.state.calls.entry(key).or_default().add(callee.clone());
            }
        }
    }

    /// The code being checked mentions the function or method `callee`.
    pub(super) fn note_call(&mut self, callee: String) {
        let holders = self.holders(None);
        self.count_call(holders, callee);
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
        self.state.tools.push((key, span));
    }

    /// `Http.Serve(handler)`, called at `call` with the handler written at `span`: the key
    /// under which what the handler touches and mentions is kept while the call is checked.
    pub(super) fn note_handler(&mut self, call: Span, span: Span) -> String {
        let key = format!("<handler {}>", call.start);
        self.state.handlers.push((key.clone(), span));
        key
    }

    /// The handler of that call is written `e`. One that isn't followed (`Make()`, a field)
    /// may have captured something that changes.
    pub(super) fn note_handler_value(&mut self, key: &str, e: &Expr) {
        if !self.followed(e) && !self.is_hole(e) {
            let from = e.span.start.saturating_sub(self.base) as usize;
            let to = e.span.end.saturating_sub(self.base) as usize;
            let written = self.src.get(from..to).unwrap_or_default();
            let line = written.lines().next().unwrap_or_default();
            let mut name: String = line.chars().take(40).collect();
            if name.len() < written.len() {
                name.push_str("...");
            }
            self.state.touches.entry(key.to_string()).or_insert(Touch {
                span: e.span,
                name,
                unseen: true,
                given: true,
            });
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
        if !declared && !self.followed(init) {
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
        let seen = !mutable
            && changes(self, ty) == Change::Unseen
            && (self.followed(init) || (exact && changes(self, found) == Change::No));
        if seen {
            self.state.values.insert(name.span.start, key);
        } else {
            self.state.touches.remove(&key);
            self.state.calls.remove(&key);
        }
    }

    /// A local function is followed as a lambda is: the key its body is kept under.
    pub(super) fn follow_local_fn(&mut self, name: &str, span: Span) -> (String, usize) {
        let key = format!("<value {}>{name}", span.start);
        self.state.values.insert(span.start, key.clone());
        (key, self.scopes.len())
    }

    /// Whether everything the value of `e` can do later is in what checking `e` mentions: a
    /// lambda, a function or a value by its name, a method, or a choice of these. (What a
    /// name stands for is asked where it is mentioned.)
    fn followed(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Lambda { .. } | ExprKind::Name(_) => true,
            ExprKind::If {
                then,
                otherwise: Some(other),
                ..
            } => self.followed(then) && self.followed(other),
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

    /// What having a value of each type of this file lets happen without its being written:
    /// its `ToString` and `CompareTo`, whatever it has that an interface of its asks for,
    /// and the same for what its fields hold. And a member it has from an interface's
    /// default body is the interface's.
    fn made_edges(&mut self) {
        let here = Span::at(self.base).file();
        let mut edges: Vec<(String, String)> = Vec::new();
        for d in self.syms.types.values() {
            if d.span.file() != here {
                continue;
            }
            let made = made_key(&d.name);
            for m in d
                .methods
                .iter()
                .filter(|m| UNNAMED.contains(&m.name.as_str()))
            {
                edges.push((made.clone(), format!("{}#{}", d.name, m.name)));
            }
            for i in &d.implements {
                let Ty::Named(i, _) = i else { continue };
                let Some(def) = self.syms.types.get(i) else {
                    continue;
                };
                let methods = def.methods.iter().map(|m| &m.name);
                for m in methods.chain(def.properties.iter().map(|(n, _)| n)) {
                    let own = format!("{}#{m}", d.name);
                    let default = format!("{i}#{m}");
                    edges.push((made.clone(), own.clone()));
                    edges.push((made.clone(), default.clone()));
                    let has = d.method(m).is_some() || d.property(m).is_some();
                    if !has {
                        edges.push((own, default));
                    }
                }
            }
            let cases = d.cases.iter().flat_map(|k| k.fields.iter().flatten());
            let fields = d.fields.iter().map(|f| &f.ty);
            let mut stack: Vec<&Ty> = fields.chain(cases.map(|f| &f.ty)).collect();
            while let Some(t) = stack.pop() {
                if let Ty::Named(n, _) = t {
                    edges.push((made.clone(), made_key(n)));
                }
                stack.extend(t.parts());
            }
        }
        // By name, so that of two ways to the same value the same one is always told.
        edges.sort_unstable();
        for (from, to) in edges {
            if from != to {
                self.state.calls.entry(from).or_default().add(to);
            }
        }
    }

    /// How many calls each function that keeps state is from a value that changes. Worked
    /// out once, from the values back, for all who ask.
    fn steps_to_state(&self) -> HashMap<&str, usize> {
        let mut callers: HashMap<&str, Vec<&str>> = HashMap::new();
        for (from, to) in &self.state.calls {
            for t in &to.order {
                callers.entry(t).or_default().push(from);
            }
        }
        let mut steps: HashMap<&str, usize> = HashMap::new();
        let mut queue: VecDeque<&str> = VecDeque::new();
        for key in self.state.touches.keys() {
            steps.insert(key, 0);
            queue.push_back(key);
        }
        while let Some(key) = queue.pop_front() {
            let n = steps[key] + 1;
            for from in callers.get(key).into_iter().flatten() {
                if !steps.contains_key(from) {
                    steps.insert(from, n);
                    queue.push_back(from);
                }
            }
        }
        steps
    }

    /// The chain by which `key` keeps state, `[Answer]` and then the value, or `None` if it
    /// doesn't: the shortest, so the message names the nearest cause, and of two as short
    /// the one met first.
    fn keeps_state<'s>(
        &'s self,
        steps: &HashMap<&'s str, usize>,
        key: &'s str,
    ) -> Option<(Vec<&'s str>, &'s Touch)> {
        let mut left = *steps.get(key)?;
        let mut path = vec![key];
        let mut at = key;
        while left > 0 {
            left -= 1;
            let next = self.state.calls.get(at)?.order.iter();
            at = next
                .map(String::as_str)
                .find(|n| steps.get(n) == Some(&left))?;
            path.push(at);
        }
        Some((path, self.state.touches.get(at)?))
    }

    /// After the file's items are checked: each `[Tool]` that keeps state is an error, and
    /// so is each handler given to `Http.Serve`.
    pub(super) fn report_state(&mut self) {
        let tools = std::mem::take(&mut self.state.tools);
        let handlers = std::mem::take(&mut self.state.handlers);
        if tools.is_empty() && handlers.is_empty() {
            return;
        }
        self.made_edges();
        let tools = tools.iter().map(|t| (t, true));
        let mut found = Vec::new();
        {
            let steps = self.steps_to_state();
            for ((key, span), tool) in tools.chain(handlers.iter().map(|h| (h, false))) {
                if let Some((path, touch)) = self.keeps_state(&steps, key) {
                    found.push(self.state_error(key, *span, tool, &path, touch));
                }
                if found.len() > super::MAX_ERRORS {
                    break;
                }
            }
        }
        for d in found {
            self.err(d);
        }
    }

    fn state_error(
        &self,
        key: &str,
        span: Span,
        tool: bool,
        path: &[&str],
        touch: &Touch,
    ) -> Diagnostic {
        let value = &touch.name;
        let outlives = match tool {
            true => "a top-level value that outlives the call",
            false => "which is there before the request and after it",
        };
        let does = match touch.unseen {
            false => format!("changes or reads `{value}`, {outlives}"),
            true => format!("uses `{value}`, {outlives}, and what `{value}` keeps can't be seen"),
        };
        // The calls as they are written; the ones nothing writes only join them.
        let calls: Vec<String> = path[1..]
            .iter()
            .filter(|k| !k.ends_with("#<made>"))
            .map(|k| format!("`{}`", shown(k)))
            .collect();
        let how = match calls.len() {
            _ if touch.given => format!("it is what `{value}` gives back, made before the first request, and what that keeps can't be seen"),
            0 => format!("it {does}"),
            1..=6 => format!("it calls {}, which {does}", calls.join(", which calls ")),
            n => format!(
                "it calls {}, and {} calls on, {}, which {does}",
                calls[..3].join(", which calls "),
                n - 4,
                calls[n - 1]
            ),
        };
        let may = if touch.unseen { "may keep" } else { "keeps" };
        let (message, label, instead) = if tool {
            (
                format!("the tool `{}` {may} state between calls: {how}", shown(key)),
                "a tool gives the same result for the same arguments",
                "pass what it needs as an argument",
            )
        } else {
            (
                format!("the handler given to `Http.Serve` {may} state between requests: {how}"),
                "each request in flight has an instance of the program to itself, so what this keeps is there for some requests and not for others",
                "make it inside the handler, or a constant the handler only reads (a number, a string, a record of them)",
            )
        };
        let line = self.line_of(touch.span);
        let note = if touch.given {
            format!("a function another one made may have captured a list or a `var` that one request changes and the next reads; write the handler as a lambda or a function of its own, which is followed, and make what it needs inside it: `request => {value}(request)` makes it for each request")
        } else if touch.unseen {
            format!("`{value}`, at line {line}, is or holds a function or a value whose own type isn't known here, so it may have captured a list or a `var` that one call changes and the next reads; say what it is where it is declared (a lambda, a function's name, or a value by its own type, `let store = Fixed(2);` and not `let store: Store = ...`), or {instead}")
        } else {
            format!("`{value}` is touched at line {line}; {instead}, or keep it in the host's store (`Kv`, after v0.1), keyed by whom it is for")
        };
        Diagnostic::error("C0295", message, span)
            .with_label(label)
            .with_note(note)
    }

    /// The line, counted from 1, of a place in this file.
    fn line_of(&self, at: Span) -> usize {
        let local = at.start.saturating_sub(self.base) as usize;
        self.src[..local.min(self.src.len())].matches('\n').count() + 1
    }
}

/// A function's or method's key as a message names it: `Answer`, `Cache.Get`. A method's
/// key is `Type#Method`, a constructor's `Type#()`, and a followed value's
/// `<value 12>name`.
fn shown(key: &str) -> String {
    let short = |n: &str| n.rsplit('.').next().unwrap_or(n).to_string();
    if let Some((_, name)) = key.strip_prefix("<value ").and_then(|k| k.split_once('>')) {
        return name.to_string();
    }
    match key.split_once('#') {
        Some((owner, "()")) => short(owner),
        Some((owner, m)) => format!("{}.{m}", short(owner)),
        None => short(key),
    }
}
