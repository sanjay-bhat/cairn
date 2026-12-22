//! Functions that keep state across calls (decision 0072, from research H-2).
//!
//! Chapter 3 says a function with no `uses`, given nothing that uses something, is pure:
//! the same arguments give the same result, which replay, durable runs and a handler that
//! shares nothing between requests rely on. A function that reaches a top-level value that
//! changes is not: an answer cache in a top-level `Map` gives Bob what was written for
//! Alice. This works out which functions keep state.
//!
//! A function keeps state if it writes a top-level `var`, reads or changes a top-level
//! value whose type can change (a class, a list, a map, a set, a deque, a buffer, or a
//! record, tuple or option holding one), or mentions a function or method that keeps
//! state. Only the entry file has top-level values that live between calls: anywhere else
//! a top-level `let` is a constant, written in where it is used (decision 0039), and no
//! other file can name the entry file's declarations. So the whole graph is in one file's
//! check.
//!
//! A `[Tool]` refuses a function that keeps state, and so does a handler given to
//! `Http.Serve` (C0295): each request in flight has an instance of the program to itself
//! (decision 0078), so what a handler kept would be there for some requests and not for
//! others. A `[Durable]` function and compile-time evaluation do the same when each is
//! built.

use super::ty::Ty;
use super::Checker;
use crate::diag::{Diagnostic, Span};
use std::collections::HashMap;

/// What the entry file's functions touch and call, as their bodies are checked.
#[derive(Default)]
pub(super) struct StateGraph {
    /// A function's or method's first touch of a top-level value: where, and its name.
    touches: HashMap<String, (Span, String)>,
    /// What each function or method mentions, in order: `Answer`, `Cache.Get`.
    calls: HashMap<String, Vec<String>>,
    /// The `[Tool]` functions, by key, with where their names are written.
    tools: Vec<(String, Span)>,
    /// The handlers given to `Http.Serve`, each under a key of its own, with where the
    /// handler is written.
    handlers: Vec<(String, Span)>,
}

/// Whether a value of `t` can be changed in place: a class, a collection or a buffer, or
/// something holding one. Or something holding a function: a function value inside a
/// top-level record, tuple or option can be a lambda that changes what it captured, and
/// the calls followed by name don't reach it there (the security audit of Phase 4, 4-4:
/// `holder.Add(x)` gave each request what the one before it had added). A top-level
/// function value on its own is followed through its calls, by name, so it isn't counted.
pub(super) fn can_change(c: &Checker, t: &Ty) -> bool {
    can_change_seen(c, t, false, &mut std::collections::HashSet::new())
}

/// The same, with the named types already looked into: a record can hold itself
/// (`record Node(int Value, Node? Next)`), and looking again would never end (fuzz seed 46).
/// `held` says `t` is inside another value.
fn can_change_seen(
    c: &Checker,
    t: &Ty,
    held: bool,
    seen: &mut std::collections::HashSet<String>,
) -> bool {
    match t {
        Ty::List(_) | Ty::Map(..) | Ty::Set(_) | Ty::Deque(_) | Ty::Buffer(_) => true,
        Ty::Func(..) => held,
        Ty::Option(x) => can_change_seen(c, x, true, seen),
        Ty::Result(a, b) => can_change_seen(c, a, true, seen) || can_change_seen(c, b, true, seen),
        Ty::Tuple(xs) => xs.iter().any(|x| can_change_seen(c, x, true, seen)),
        Ty::Named(n, args) => {
            if args.iter().any(|a| can_change_seen(c, a, true, seen)) {
                return true;
            }
            if !seen.insert(n.clone()) {
                return false;
            }
            c.def(n).is_some_and(|d| {
                d.kind == super::symbols::DefKind::Class
                    || d.fields
                        .iter()
                        .any(|f| can_change_seen(c, &f.ty, true, seen))
                    || d.cases
                        .iter()
                        .flat_map(|k| k.fields.iter().flatten())
                        .any(|f| can_change_seen(c, &f.ty, true, seen))
            })
        }
        _ => false,
    }
}

impl Checker<'_> {
    /// `name`, written at `span`, is a top-level value of the entry file: the function
    /// being checked touches it, if reading it can see a change (`write` for an
    /// assignment to it).
    pub(super) fn touch_global(&mut self, name: &str, span: Span, ty: &Ty, var: bool, write: bool) {
        let Some(key) = self.ctx.state_key.clone() else {
            return;
        };
        if !(write && var) && !can_change(self, ty) {
            return;
        }
        self.state
            .touches
            .entry(key)
            .or_insert((span, name.to_string()));
    }

    /// The function being checked mentions the function or method `callee`.
    pub(super) fn note_call(&mut self, callee: String) {
        let Some(key) = self.ctx.state_key.clone() else {
            return;
        };
        if key != callee {
            self.state.calls.entry(key).or_default().push(callee);
        }
    }

    /// A call of the method `name` of the type `owner`. Not inlined: `method_call` is on
    /// the stack once for each call of a chain, and its frame stays small.
    #[inline(never)]
    pub(super) fn note_method_call(&mut self, owner: &str, name: &str) {
        if self.ctx.state_key.is_some() {
            self.note_call(format!("{owner}#{name}"));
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

    /// The chain by which `key` keeps state, `[Answer]` then the value, or `None` if it
    /// doesn't: the shortest found, so the message names the nearest cause.
    pub(super) fn keeps_state(&self, key: &str) -> Option<(Vec<String>, Span, String)> {
        let mut seen = std::collections::HashSet::new();
        let mut queue = std::collections::VecDeque::new();
        queue.push_back(vec![key.to_string()]);
        while let Some(path) = queue.pop_front() {
            let last = path.last()?.clone();
            if !seen.insert(last.clone()) {
                continue;
            }
            if let Some((span, name)) = self.state.touches.get(&last) {
                return Some((path, *span, name.clone()));
            }
            for next in self.state.calls.get(&last).into_iter().flatten() {
                let mut p = path.clone();
                p.push(next.clone());
                queue.push_back(p);
            }
        }
        None
    }

    /// After the file's items are checked: each `[Tool]` that keeps state is an error, and
    /// so is each handler given to `Http.Serve`.
    pub(super) fn report_state(&mut self) {
        let tools = std::mem::take(&mut self.state.tools);
        let handlers = std::mem::take(&mut self.state.handlers);
        let all = tools
            .into_iter()
            .map(|t| (t, true))
            .chain(handlers.into_iter().map(|h| (h, false)));
        for ((key, span), tool) in all {
            let Some((path, at, value)) = self.keeps_state(&key) else {
                continue;
            };
            let shown = shown;
            let how = if path.len() == 1 {
                format!("it changes or reads `{value}`")
            } else {
                let chain: Vec<String> = path[1..]
                    .iter()
                    .map(|k| format!("`{}`", shown(k)))
                    .collect();
                format!(
                    "it calls {}, which changes or reads `{value}`",
                    chain.join(", which calls ")
                )
            };
            let (message, label, instead) = if tool {
                (
                    format!("the tool `{}` keeps state between calls: {how}, a top-level value that outlives the call", shown(&key)),
                    "a tool gives the same result for the same arguments",
                    "pass what it needs as an argument",
                )
            } else {
                (
                    format!("the handler given to `Http.Serve` keeps state between requests: {how}, which is there before the request and after it"),
                    "each request in flight has an instance of the program to itself, so what this keeps is there for some requests and not for others",
                    "make it inside the handler, or a constant the handler only reads (a number, a string, a record of them)",
                )
            };
            self.err(
                Diagnostic::error("C0295", message, span)
                    .with_label(label)
                    .with_note(format!(
                        "`{value}` is touched at line {}; {instead}, or keep it in the host's store (`Kv`, after v0.1), keyed by whom it is for",
                        self.line_of(at)
                    )),
            );
        }
    }

    /// The line, counted from 1, of a place in this file.
    fn line_of(&self, at: Span) -> usize {
        let local = at.start.saturating_sub(self.base) as usize;
        self.src[..local.min(self.src.len())].matches('\n').count() + 1
    }
}

/// A function's or method's key as a message names it: `Answer`, `Cache.Get`. A method's
/// key is `Type#Method`.
fn shown(key: &str) -> String {
    match key.split_once('#') {
        Some((owner, m)) => format!("{}.{m}", owner.rsplit('.').next().unwrap_or(owner)),
        None => key.rsplit('.').next().unwrap_or(key).to_string(),
    }
}
