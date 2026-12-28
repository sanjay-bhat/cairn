//! What the files' checks kept of who touches and calls what (`state.rs`), joined, and what
//! it says: which tools and handlers keep state (C0295).
//!
//! One file's check answers for a file on its own. In a project, what a handler calls may be
//! in another file, which may call a method that an `extend` block in the entry file gave to
//! a type both know, so the files' are joined and asked again (`Database`).

use super::std_ns;
use super::symbols::{Symbols, TypeDef};
use super::tool::{Declared, Said};
use super::ty::Ty;
use crate::diag::{Diagnostic, Span};
use crate::syntax::ast::File;
use std::collections::{HashMap, HashSet, VecDeque};

/// What one file's functions touch and call.
#[derive(Default)]
pub(crate) struct Kept {
    /// The file's number.
    pub(super) file: usize,
    /// A function's or method's first touch of a value that outlives it, after those that
    /// don't count if the value turns out never to change (`Unless`).
    touches: HashMap<String, Vec<Touch>>,
    /// What each function or method mentions: `Answer`, `Cache#Get`, or a declaration by its
    /// place (`place_key`).
    pub(super) calls: HashMap<String, Mentions>,
    /// The functions that read a top-level value that may hold text and isn't written out
    /// where it is declared: what is in it may have come from outside (decision 0125).
    pub(super) reads: HashSet<String>,
    /// Each `Tool with { ... }` that is given something that may hold text from outside
    /// (decision 0128), by where the first of what it is given is named.
    pub(super) given: HashMap<u32, Given>,
    /// The tools that are given something that can be changed in place, or whose type doesn't
    /// say: what they do to it is there after the call.
    pub(super) given_open: HashSet<String>,
    /// The keys that the bodies of the file's declarations are checked under, by the two keys
    /// a mention may have (`decl_key`). What has no body in Cairn (an `extern`) has one with
    /// nothing in it.
    pub(super) bodies: HashMap<String, Vec<String>>,
    /// The declarations mentioned: where each is, and its name.
    pub(super) called: HashMap<String, (Span, String)>,
    /// The `[Tool]` functions, by key, with where their names are written.
    pub(super) tools: Vec<(String, Span)>,
    /// The handlers given to `Http.Serve`, each under a key of its own, with where the
    /// handler is written.
    pub(super) handlers: Vec<(String, Span)>,
    /// Where the code checked under each key is, and whether its types are its callers': what
    /// `unfollowed.rs` holds the compiled program against. Kept in debug builds only.
    pub(crate) places: Vec<(Span, String, bool)>,
    /// What the function or method checked under each key declares that it uses. Kept in debug
    /// builds only, for `unfollowed.rs`.
    pub(crate) declares: HashMap<String, Vec<String>>,
}

/// A tool given text that may be from outside, and the functions it is written in.
pub(super) struct Given {
    pub(super) tool: String,
    pub(super) by: Vec<String>,
}

#[derive(Clone)]
pub(super) struct Touch {
    pub(super) span: Span,
    pub(super) name: String,
    /// It may hold something that changes, and nothing says whether it does.
    pub(super) unseen: bool,
    /// It is the handler itself, written as something that isn't followed.
    pub(super) given: bool,
    /// It doesn't count if this holds, which is known once the whole file is checked.
    pub(super) unless: Option<Unless>,
}

/// What would show that a value whose type can change never does (`unchanged.rs`).
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum Unless {
    /// The list, map, set or deque in the `let` whose name is written here is only read.
    Read(u32),
    /// No field of the class is assigned outside its constructor.
    Class(String),
}

/// How many touches that may not count one function keeps. Past it, one counts: a function
/// that reads thousands of tables is told to make them inside, and looking through those
/// kept at each mention stays quick.
const MOST_UNSURE: usize = 64;

impl Kept {
    pub(super) fn touch(&mut self, key: String, mut touch: Touch) {
        let kept = self.touches.entry(key).or_default();
        let sure = kept.last().is_some_and(|t| t.unless.is_none());
        if sure || (touch.unless.is_some() && kept.iter().any(|t| t.unless == touch.unless)) {
            return;
        }
        if kept.len() >= MOST_UNSURE {
            touch.unless = None;
        }
        kept.push(touch);
    }

    /// Nothing under `key` counts: it was for a value that isn't followed after all.
    pub(super) fn forget(&mut self, key: &str) {
        self.touches.remove(key);
        self.calls.remove(key);
    }

    /// What `holds` says is so of the values touched: those touches no longer count.
    pub(super) fn excuse(&mut self, holds: impl Fn(&Unless) -> bool) {
        self.touches.retain(|_, kept| {
            kept.retain(|t| !t.unless.as_ref().is_some_and(&holds));
            !kept.is_empty()
        });
    }

    /// What may be excused, each once.
    pub(super) fn unsure(&self) -> HashSet<Unless> {
        let all = self.touches.values().flatten();
        all.filter_map(|t| t.unless.clone()).collect()
    }

    /// Whether what a tool is given there may hold text from outside: `at` is the place of
    /// the first name in its `with { ... }`.
    pub(crate) fn brings_text(&self, at: u32) -> bool {
        self.given.contains_key(&at)
    }

    pub(crate) fn number(&self) -> usize {
        self.file
    }

    /// Whether `key` is one of the file's tools or handlers.
    pub(crate) fn asks_about(&self, key: &str) -> bool {
        let mut all = self.tools.iter().chain(&self.handlers);
        all.any(|(k, _)| k == key)
    }

    /// Whether the file has a tool or a handler to ask about.
    pub(crate) fn asks(&self) -> bool {
        !self.tools.is_empty() || !self.handlers.is_empty()
    }
}

/// What a function mentions, each once, in the order first met.
#[derive(Default)]
pub(super) struct Mentions {
    order: Vec<String>,
    seen: HashSet<String>,
}

impl Mentions {
    pub(super) fn add(&mut self, callee: String) {
        if self.seen.insert(callee.clone()) {
            self.order.push(callee);
        }
    }
}

/// The key that stands for having a value of a type: `Cache#<made>`.
pub(super) fn made_key(owner: &str) -> String {
    format!("{owner}#<made>")
}

/// The key a declaration is mentioned by, which is looked up in `Kept::bodies`: where it is
/// written, or from another file its name there. A file's check is kept while the bodies of
/// others are edited, and what is written after an edit is somewhere else.
pub(super) fn decl_key(at: Span, name: &str, from: usize) -> String {
    match at.file() == from {
        true => format!("@{}", at.start),
        false => format!("@{}/{name}", at.file()),
    }
}

/// The methods the language calls without their being named.
const UNNAMED: &[&str] = &["ToString", "CompareTo"];

/// The files' graphs as one.
pub(crate) struct Joined<'a> {
    calls: HashMap<&'a str, Vec<&'a str>>,
    touches: HashMap<&'a str, &'a Touch>,
    /// The declarations mentioned whose bodies no file has followed, by key and name: none,
    /// or the rule has a hole.
    lost: Vec<(&'a str, Span, &'a str)>,
}

impl<'a> Joined<'a> {
    pub(crate) fn new(files: &[&'a Kept], made: &'a [(String, String)]) -> Joined<'a> {
        let mut bodies: HashMap<&str, &Vec<String>> = HashMap::new();
        for f in files {
            bodies.extend(f.bodies.iter().map(|(at, keys)| (at.as_str(), keys)));
        }
        let mut calls: HashMap<&str, Vec<&str>> = HashMap::new();
        let mut touches: HashMap<&str, &Touch> = HashMap::new();
        let mut lost = Vec::new();
        for f in files {
            for (from, to) in &f.calls {
                let known = calls.entry(from).or_default();
                for t in &to.order {
                    let Some((at, name)) = f.called.get(t) else {
                        known.push(t);
                        continue;
                    };
                    match bodies.get(t.as_str()) {
                        // A name in another file may have many bodies: they are its once.
                        Some(_) if f.file != at.file() => known.push(t),
                        Some(keys) => known.extend(keys.iter().map(String::as_str)),
                        None if files.iter().any(|f| f.file == at.file()) => {
                            known.push(t);
                            lost.push((t.as_str(), *at, name.as_str()));
                        }
                        // The standard library's, or, for a file asked about on its own, one
                        // of another file's.
                        None => {}
                    }
                }
            }
            for (key, kept) in &f.touches {
                touches.entry(key).or_insert(&kept[0]);
            }
        }
        for (named, keys) in &bodies {
            if named.contains('/') {
                calls.insert(named, keys.iter().map(String::as_str).collect());
            }
        }
        for (from, to) in made {
            calls.entry(from).or_default().push(to);
        }
        lost.sort_unstable_by_key(|(key, ..)| *key);
        lost.dedup();
        Joined {
            calls,
            touches,
            lost,
        }
    }

    /// Everything `key` comes to.
    pub(crate) fn reached(&self, key: &'a str) -> HashSet<&'a str> {
        let mut seen = HashSet::from([key]);
        let mut stack = vec![key];
        while let Some(at) = stack.pop() {
            for to in self.calls.get(at).into_iter().flatten() {
                if seen.insert(to) {
                    stack.push(to);
                }
            }
        }
        seen
    }

    /// Whether `key` keeps state.
    pub(crate) fn keeps(&self, key: &'a str) -> bool {
        self.reached(key)
            .iter()
            .any(|k| self.touches.contains_key(k))
    }

    /// Who calls each.
    fn callers(&self) -> HashMap<&'a str, Vec<&'a str>> {
        let mut callers: HashMap<&str, Vec<&str>> = HashMap::new();
        for (from, to) in &self.calls {
            for t in to {
                callers.entry(t).or_default().push(from);
            }
        }
        callers
    }

    /// How many calls each function that keeps state is from a value that changes. Worked
    /// out once, from the values back, for all who ask.
    fn steps_to_state(&self) -> HashMap<&'a str, usize> {
        let callers = self.callers();
        let mut steps: HashMap<&str, usize> = HashMap::new();
        let mut queue: VecDeque<&str> = VecDeque::new();
        for key in self.touches.keys() {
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
    fn keeps_state(
        &self,
        steps: &HashMap<&'a str, usize>,
        key: &'a str,
    ) -> Option<(Vec<&'a str>, &'a Touch)> {
        let mut left = *steps.get(key)?;
        let mut path = vec![key];
        let mut at = key;
        while left > 0 {
            left -= 1;
            let next = self.calls.get(at)?;
            at = next.iter().find(|n| steps.get(*n) == Some(&left))?;
            path.push(at);
        }
        Some((path, self.touches.get(at)?))
    }
}

/// What each `[Tool]` of `file`, a whole program, counts as when an agent decides whether to
/// ask (decision 0125): what its declaration says, and where that says nothing, what its
/// `uses` says and what everything it comes to does. A tool that calls one marked
/// `outside: true`, or hands it to an agent of its own, gives what that one gave.
pub(crate) fn tools_count_as(
    files: &[&Kept],
    syms: &Symbols,
    file: &File,
) -> HashMap<String, Said> {
    let own = super::tool::declared(file);
    let made = made_edges(syms, files);
    let joined = Joined::new(files, &made);
    let callers = joined.callers();
    // All that comes to something that counts, found from there back to its callers, once for
    // every tool: tools that call each other, asked one by one, took time by the square of
    // their number (Phase 6's security audit, 6-3).
    let comes_to =
        |written: fn(&Declared) -> Option<bool>, uses: fn(&Declared) -> bool, more: Vec<&str>| {
            // Another tool's own word is taken for it, and for what it comes to.
            let unsaid = |key: &str| own.get(key).and_then(written).is_none();
            let says = |d: &Declared| written(d).unwrap_or_else(|| uses(d));
            let counts = own.iter().filter(|(_, d)| says(d)).map(|(k, _)| k.as_str());
            let mut found: HashSet<String> = HashSet::new();
            let mut stack: Vec<&str> = counts
                .chain(more.into_iter().filter(|k| unsaid(k)))
                .collect();
            while let Some(at) = stack.pop() {
                if found.insert(at.to_string()) {
                    let from = callers.get(at).into_iter().flatten();
                    stack.extend(from.copied().filter(|k| unsaid(k)));
                }
            }
            found
        };
    let read = files.iter().flat_map(|f| &f.reads).map(String::as_str);
    // Whoever makes a tool of what may be from outside may hand on what it gives.
    let given = files.iter().flat_map(|f| f.given.values());
    let given = given.filter(|g| own.get(&g.tool).is_none_or(|d| d.outside.is_none()));
    let read = read.chain(given.flat_map(|g| &g.by).map(String::as_str));
    let open = files.iter().flat_map(|f| &f.given_open).map(String::as_str);
    let changes = comes_to(|d| d.changes, |d| d.uses_change, open.collect());
    let outside = comes_to(|d| d.outside, |d| d.uses_outside, read.collect());
    own.iter()
        .map(|(tool, declared)| {
            let said = Said {
                changes: changes.contains(tool),
                outside: outside.contains(tool),
                settled: declared.outside.is_some(),
            };
            (tool.clone(), said)
        })
        .collect()
}

/// What having a value of each type lets happen without its being written: its `ToString`
/// and `CompareTo`, whatever it has that an interface of its asks for, and the same for what
/// its fields hold. And a member it has from an interface's default body is the interface's.
///
/// A type of the standard library's can be added to like any (`extend Request : Tag`), and
/// its values come from the host and the library's own code, which name no type here. So
/// each of `asking`, the tools and handlers, is taken to have one of every such type.
pub(crate) fn made_edges(syms: &Symbols, asking: &[&Kept]) -> Vec<(String, String)> {
    let mut edges: Vec<(String, String)> = Vec::new();
    for d in syms.types.values() {
        let made = made_key(&d.name);
        let unnamed = |m: &&super::symbols::FnSig| UNNAMED.contains(&m.name.as_str());
        for m in d.methods.iter().filter(unnamed) {
            edges.push((made.clone(), format!("{}#{}", d.name, m.name)));
        }
        for i in &d.implements {
            let Ty::Named(i, _) = i else { continue };
            let Some(def) = syms.types.get(i) else {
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
        let mut stack: Vec<&Ty> = held(d).collect();
        while let Some(t) = stack.pop() {
            if let Ty::Named(n, _) = t {
                edges.push((made.clone(), made_key(n)));
            }
            stack.extend(t.parts());
        }
        if std_ns::is_std(d.span) {
            for f in asking {
                for (key, _) in f.tools.iter().chain(&f.handlers) {
                    edges.push((key.clone(), made.clone()));
                }
            }
        }
    }
    edges.retain(|(from, to)| from != to);
    // By name, so that of two ways to the same value the same one is always told.
    edges.sort_unstable();
    edges.dedup();
    edges
}

/// The types of what a value of `d` holds: its fields, and its cases'.
pub(super) fn held(d: &TypeDef) -> impl Iterator<Item = &Ty> {
    let cases = d.cases.iter().flat_map(|k| k.fields.iter().flatten());
    let fields = d.fields.iter().map(|f| &f.ty);
    fields.chain(cases.map(|f| &f.ty))
}

/// The errors for `asked`'s tools and handlers that keep state, by what `files` say between
/// them (`asked` is one of them). `line` says where a place is: `line 4`, and of which file
/// if that isn't the one asked about. `clean` says the
/// files have no other error, so that every call in them is of something with a body.
pub(crate) fn report(
    files: &[&Kept],
    asked: &Kept,
    syms: &Symbols,
    line: &dyn Fn(Span) -> String,
    clean: bool,
) -> Vec<Diagnostic> {
    if !asked.asks() && !cfg!(debug_assertions) {
        return Vec::new();
    }
    let made = match asked.asks() {
        true => made_edges(syms, &[asked]),
        false => Vec::new(),
    };
    let mut joined = Joined::new(files, &made);
    debug_assert!(
        !clean || joined.lost.is_empty(),
        "code is called that the rule on state (C0295) doesn't follow: {:?}",
        joined.lost
    );
    // It shouldn't happen. If it does, what isn't followed may keep state.
    let lost: Vec<(&str, Touch)> = joined
        .lost
        .iter()
        .map(|(key, at, name)| {
            let touch = Touch {
                span: *at,
                name: name.to_string(),
                unseen: true,
                given: false,
                unless: None,
            };
            (*key, touch)
        })
        .collect();
    for (key, touch) in &lost {
        joined.touches.insert(key, touch);
    }
    let steps = joined.steps_to_state();
    let tools = asked.tools.iter().map(|t| (t, true));
    let mut found = Vec::new();
    for ((key, span), tool) in tools.chain(asked.handlers.iter().map(|h| (h, false))) {
        if let Some((path, touch)) = joined.keeps_state(&steps, key) {
            found.push(state_error(line, key, *span, tool, &path, touch));
        }
        if found.len() > super::MAX_ERRORS {
            break;
        }
    }
    found
}

fn state_error(
    line: &dyn Fn(Span) -> String,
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
        .filter(|k| !k.ends_with("#<made>") && !k.starts_with('@'))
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
            "make it inside the handler, or a constant the handler only reads (a number, a string, a record of them, or a list or map of them written there that the file only indexes, loops over or asks, as in `users.Get(0)`)",
        )
    };
    let line = line(touch.span);
    let note = if touch.given {
        format!("a function another one made may have captured a list or a `var` that one request changes and the next reads; write the handler as a lambda or a function of its own, which is followed, and make what it needs inside it: `request => {value}(request)` makes it for each request")
    } else if touch.unseen {
        format!("`{value}`, at {line}, is or holds a function or a value whose own type isn't known here, so it may have captured a list or a `var` that one call changes and the next reads; say what it is where it is declared (a lambda, a function's name, or a value by its own type, `let store = Fixed(2);` and not `let store: Store = ...`), or {instead}")
    } else {
        format!("`{value}` is touched at {line}; {instead}, or keep it in the host's store (`Kv`, after v0.1), keyed by whom it is for")
    };
    Diagnostic::error("C0295", message, span)
        .with_label(label)
        .with_note(note)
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
