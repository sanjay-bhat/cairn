//! Types as the checker sees them.
//!
//! `Unknown` is deliberate: the standard library has no signatures yet (Phase 2 onwards),
//! so anything that comes from it is `Unknown`, and `Unknown` is compatible with everything.
//! That keeps the checker strict about user code and silent about what it can't know yet.

use std::fmt;

/// The capabilities of the language (chapter 3). One with a dot is a narrower one of the
/// name before the dot. A project declares more, each a narrower one of one of these
/// (`Declared`, decision 0093).
pub const CAPABILITIES: &[&str] = &[
    "Net",
    "Serve",
    "Llm",
    "Agent",
    "Fs",
    "Fs.Read",
    "Fs.Write",
    "Env",
    "Clock",
    "Random",
    "Dom",
    "Spawn",
    "Ffi",
    "Db",
    "Db.Read",
    "EveryOwner",
    "Tool",
    "Reveal",
    "Stdin",
];

/// Capabilities that there were, each with what a program writes instead and why (decision
/// 0141).
pub const GONE: &[(&str, &str, &str)] = &[(
    "Db.Write",
    "Db",
    "`Db` reads and writes, and `Db.Read` only reads. Nothing can be held to writing alone: how many rows an `update` changed says what was there",
)];

/// What is written instead of a capability that is gone. It has had its error, and stands for
/// this in the rest of the check, so that nothing more is said of it.
pub fn instead_of(name: &str) -> Option<String> {
    let found = GONE.iter().find(|(gone, ..)| *gone == name)?;
    Some(found.1.to_string())
}

/// Capabilities that came after v0.1.0, each with the namespace that came with it, if one
/// did. A project may have had a group of that name, `Agent.Mine`, and its own names win over
/// new ones (`docs/promises.md`): it keeps the group where it doesn't open that namespace.
pub const NEWER: &[(&str, Option<&str>)] = &[
    ("Agent", Some("Std.Agents")),
    ("EveryOwner", None),
    ("Stdin", None),
];

/// The capabilities a project declares (decision 0093), `capability Tracker.Search : Tool;`:
/// each name, and the capability of the language it is a narrower one of. A name before a
/// dot of one, `Tracker`, is a group: it needs no declaration, and its parent is its members',
/// which `collect` holds to be one.
///
/// Second, whose each is, in the same order: none where nobody asks (`Declared::default`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Declared(pub Vec<(String, String)>, pub Vec<Whose>);

/// The package that declares a capability (decision 0146).
#[derive(Clone, Debug, PartialEq)]
pub struct Whose {
    /// The numbers of its files.
    pub files: std::ops::Range<usize>,
    /// Written `public`: another package may name it.
    pub public: bool,
}

impl Declared {
    /// Is `name` a capability: the language's, declared, or a group of declared ones?
    pub fn knows(&self, name: &str) -> bool {
        CAPABILITIES.contains(&name) || self.parent(name).is_some()
    }

    /// What `name` is a narrower one of, if it is declared or a group of declared ones.
    pub fn parent(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(n, _)| {
                n == name
                    || n.strip_prefix(name)
                        .is_some_and(|rest| rest.starts_with('.'))
            })
            .map(|(_, p)| p.as_str())
    }

    /// Does holding `have` allow what needs `need`? The dot rule (`covers`), or `have`
    /// covering what `need` is a narrower one of: `Tool` covers `Tracker.Search`.
    pub fn covers(&self, have: &str, need: &str) -> bool {
        covers(have, need) || self.parent(need).is_some_and(|p| covers(have, p))
    }

    /// Whether `have`, declared in the package that the file number `file` is of, stands there
    /// for `need` (decision 0146): `Stripe.Refund : Net` for `Net`, in the package `stripe`.
    /// Only for the language's own, so one narrower capability never stands for another.
    pub fn stands(&self, have: &str, need: &str, file: usize) -> bool {
        let at = self.0.iter().position(|(n, _)| n == have);
        at.is_some_and(|i| {
            let parent = &self.0[i].1;
            (self.1.get(i)).is_some_and(|w| w.files.contains(&file))
                && super::allowed::stands_for(parent)
                && covers(parent, need)
        })
    }

    /// Whether whoever declares `have` may come to what needs `need`, by way of the package
    /// that has `have` and for which it stands: what a whole program is held to.
    pub fn comes_to(&self, have: &str, need: &str) -> bool {
        self.covers(have, need)
            || (self
                .0
                .iter()
                .zip(&self.1)
                .filter(|((n, _), _)| covers(have, n)))
            .any(|((n, _), w)| self.stands(n, need, w.files.start))
    }

    /// Whether `name` is declared by a package that keeps it to itself, and the file number
    /// `file` is another's.
    pub fn kept_from(&self, name: &str, file: usize) -> bool {
        let at = self.0.iter().position(|(n, _)| n == name);
        at.and_then(|i| self.1.get(i))
            .is_some_and(|w| !w.public && !w.files.contains(&file))
    }

    /// The declared capabilities in `names`, with their parents, one line each as a built
    /// module carries them (`cairn.parents`): `Tracker.Search Tool`.
    pub fn lines_for<'a>(&self, names: impl IntoIterator<Item = &'a String>) -> Vec<String> {
        names
            .into_iter()
            .filter_map(|n| self.parent(n).map(|p| format!("{n} {p}")))
            .collect()
    }

    /// The same for a whole module, which declares `uses`: those, and each one the project
    /// declares, so that a grant of one the program doesn't use is told from a misspelt one
    /// (decision 0143).
    pub fn lines_with(&self, uses: &[String]) -> Vec<String> {
        let mut lines = self.lines_for(uses);
        for line in self.lines_for(self.0.iter().map(|(n, _)| n)) {
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
        lines
    }
}

/// Does holding `have` allow what needs `need`? The same capability, or a wider one: `Db`
/// covers `Db.Read` (chapter 3).
pub fn covers(have: &str, need: &str) -> bool {
    have == need
        || need
            .strip_prefix(have)
            .is_some_and(|rest| rest.starts_with('.'))
}

/// What a function type says of capabilities (chapter 3, decision 0048): what a call of
/// such a function needs of whoever calls it.
///
/// **Two function types that differ only in this are equal as `Ty`s, and hash alike.** A
/// capability changes nothing a program is built from, so the code generator, which keys
/// closures and copies of generic code by type, must see one type. The `uses` rule compares
/// them itself, with `same` and `within`; nothing else may tell them apart.
#[derive(Clone, Debug, Default)]
pub struct Caps {
    /// Sorted, none twice.
    pub names: Vec<String>,
    /// A borrowed function: a parameter whose function type has no `uses` clause. It may
    /// use anything besides `names`, and whoever passed it in has answered for that.
    pub open: bool,
}

impl PartialEq for Caps {
    fn eq(&self, _: &Caps) -> bool {
        true
    }
}

impl Eq for Caps {}

impl std::hash::Hash for Caps {
    fn hash<H: std::hash::Hasher>(&self, _: &mut H) {}
}

impl Caps {
    pub fn of(names: impl IntoIterator<Item = String>) -> Caps {
        let mut names: Vec<String> = names.into_iter().collect();
        names.sort();
        names.dedup();
        Caps { names, open: false }
    }

    /// A borrowed function's: anything, paid for by whoever passed it in.
    pub fn borrowed() -> Caps {
        Caps {
            names: Vec::new(),
            open: true,
        }
    }

    /// Exactly the same claim: what type arguments must agree in.
    pub fn same(&self, other: &Caps) -> bool {
        self.open == other.open && self.names == other.names
    }

    /// May a function with these be used where one with `allowed` is wanted? Fewer fit
    /// where more are allowed; anything fits a borrowed parameter; a borrowed function
    /// fits nothing else. `declared` is what the project declares (decision 0093).
    pub fn within(&self, allowed: &Caps, declared: &Declared) -> bool {
        allowed.open
            || (!self.open
                && self
                    .names
                    .iter()
                    .all(|n| allowed.names.iter().any(|a| declared.covers(a, n))))
    }

    /// Both together: what a value that may be either function needs.
    pub fn with(&self, other: &Caps) -> Caps {
        let mut all = Caps::of(self.names.iter().chain(&other.names).cloned());
        all.open = self.open || other.open;
        all
    }

    /// `Net, Llm` as a message says it.
    pub fn list(&self) -> String {
        self.names.join(", ")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Bool,
    Byte,
    Int,
    Long,
    Float,
    Double,
    Str,
    /// `void`; its only value is `()`.
    Void,
    /// The type of `return`, `break`, `continue` and `panic(...)`: never produces a value.
    Never,
    Option(Box<Ty>),
    Result(Box<Ty>, Box<Ty>),
    List(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
    Set(Box<Ty>),
    /// A double-ended queue.
    Deque(Box<Ty>),
    /// Numbers in linear memory (decision 0003). `Bytes` is `Buffer<byte>`.
    Buffer(Box<Ty>),
    Tuple(Vec<Ty>),
    /// What an `async` function returns before it's awaited.
    Task(Box<Ty>),
    /// What an `async Stream<T>` function returns: items pulled one at a time with
    /// `await foreach` (decisions 0047 and 0060).
    Stream(Box<Ty>),
    /// A function: its parameters, what it gives, and what calling it needs.
    Func(Vec<Ty>, Box<Ty>, Caps),
    /// A record, class, enum or interface declared in the program.
    Named(String, Vec<Ty>),
    /// A generic parameter such as `T`.
    Param(String),
    /// A standard-library type with no signatures yet, such as `ModelError` or `Deque`.
    Opaque(String, Vec<Ty>),
    /// A type used as a value: `Shape` in `Shape.Circle(1.0)`, `Point` in `Point(1, 2)`.
    TypeName(String),
    Unknown,
}

impl Ty {
    pub fn is_numeric(&self) -> bool {
        matches!(self, Ty::Byte | Ty::Int | Ty::Long | Ty::Float | Ty::Double)
    }

    pub fn is_integer(&self) -> bool {
        matches!(self, Ty::Byte | Ty::Int | Ty::Long)
    }

    /// Types the checker can't say anything about. Generic parameters are not vague:
    /// inside a generic function, `T` is only compatible with `T`.
    pub fn is_vague(&self) -> bool {
        matches!(self, Ty::Unknown | Ty::Opaque(..))
    }

    /// Replaces generic parameters using `subst`.
    pub fn subst(&self, subst: &[(String, Ty)]) -> Ty {
        let s = |t: &Ty| Box::new(t.subst(subst));
        match self {
            Ty::Param(name) => subst
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, t)| t.clone())
                .unwrap_or_else(|| self.clone()),
            Ty::Option(t) => Ty::Option(s(t)),
            Ty::Result(t, e) => Ty::Result(s(t), s(e)),
            Ty::List(t) => Ty::List(s(t)),
            Ty::Map(k, v) => Ty::Map(s(k), s(v)),
            Ty::Set(t) => Ty::Set(s(t)),
            Ty::Deque(t) => Ty::Deque(s(t)),
            Ty::Buffer(t) => Ty::Buffer(s(t)),
            Ty::Task(t) => Ty::Task(s(t)),
            Ty::Stream(t) => Ty::Stream(s(t)),
            Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| t.subst(subst)).collect()),
            Ty::Func(ps, r, c) => {
                Ty::Func(ps.iter().map(|t| t.subst(subst)).collect(), s(r), c.clone())
            }
            Ty::Named(n, args) => {
                Ty::Named(n.clone(), args.iter().map(|t| t.subst(subst)).collect())
            }
            Ty::Opaque(n, args) => {
                Ty::Opaque(n.clone(), args.iter().map(|t| t.subst(subst)).collect())
            }
            other => other.clone(),
        }
    }

    /// Generic parameters still left after substitution become `Unknown`.
    pub fn erase_params(&self) -> Ty {
        match self {
            Ty::Param(_) => Ty::Unknown,
            Ty::Option(t) => Ty::Option(Box::new(t.erase_params())),
            Ty::Result(t, e) => Ty::Result(Box::new(t.erase_params()), Box::new(e.erase_params())),
            Ty::List(t) => Ty::List(Box::new(t.erase_params())),
            Ty::Map(k, v) => Ty::Map(Box::new(k.erase_params()), Box::new(v.erase_params())),
            Ty::Set(t) => Ty::Set(Box::new(t.erase_params())),
            Ty::Deque(t) => Ty::Deque(Box::new(t.erase_params())),
            Ty::Buffer(t) => Ty::Buffer(Box::new(t.erase_params())),
            Ty::Task(t) => Ty::Task(Box::new(t.erase_params())),
            Ty::Stream(t) => Ty::Stream(Box::new(t.erase_params())),
            Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(Ty::erase_params).collect()),
            Ty::Func(ps, r, c) => Ty::Func(
                ps.iter().map(Ty::erase_params).collect(),
                Box::new(r.erase_params()),
                c.clone(),
            ),
            Ty::Named(n, args) => Ty::Named(n.clone(), args.iter().map(Ty::erase_params).collect()),
            other => other.clone(),
        }
    }

    /// What `Task.All` gives over tasks that produce this (decision 0059): the list of what
    /// they produced, or for `Result`s the list of what each was `Ok` with, or the first
    /// `Err`. Tasks that produce nothing give nothing.
    pub fn all_of(&self) -> Ty {
        match self {
            Ty::Result(ok, err) => Ty::Result(Box::new(Ty::List(ok.clone())), err.clone()),
            Ty::Void => Ty::Void,
            t => Ty::List(Box::new(t.clone())),
        }
    }

    /// The types directly inside this one: `int` in `List<int>`, both halves of a `Result`.
    pub fn parts(&self) -> Vec<&Ty> {
        match self {
            Ty::Option(t)
            | Ty::List(t)
            | Ty::Set(t)
            | Ty::Deque(t)
            | Ty::Buffer(t)
            | Ty::Task(t)
            | Ty::Stream(t) => vec![t],
            Ty::Result(a, b) | Ty::Map(a, b) => vec![a, b],
            Ty::Tuple(ts) | Ty::Named(_, ts) | Ty::Opaque(_, ts) => ts.iter().collect(),
            Ty::Func(ps, r, _) => ps.iter().chain([&**r]).collect(),
            _ => Vec::new(),
        }
    }

    /// Does writing this type out take more than `limit` parts? It stops counting there, so
    /// asking is cheap for the small types nearly every expression has.
    pub fn larger_than(&self, limit: usize) -> bool {
        self.parts_up_to(limit) > limit
    }

    /// How many parts writing this type out takes, counted no further than `limit + 1`.
    pub fn parts_up_to(&self, limit: usize) -> usize {
        let mut n = 0;
        let mut stack = vec![self];
        while let Some(t) = stack.pop() {
            n += 1;
            if n > limit {
                break;
            }
            stack.extend(t.parts());
        }
        n
    }

    /// Is this `never`, or a type no value of which can be made because a part of it is
    /// (`(int, never)`)? What a function gives back isn't a part in this sense.
    pub fn has_never(&self) -> bool {
        match self {
            Ty::Never => true,
            Ty::Func(..) => false,
            _ => self.parts().into_iter().any(Ty::has_never),
        }
    }

    /// Does the type parameter `p` appear anywhere in this type?
    pub fn names_param(&self, p: &str) -> bool {
        matches!(self, Ty::Param(n) if n == p) || self.parts().into_iter().any(|t| t.names_param(p))
    }

    /// Does a type parameter (`T`) appear anywhere in this type?
    pub fn has_param(&self) -> bool {
        matches!(self, Ty::Param(_)) || self.parts().into_iter().any(Ty::has_param)
    }

    /// Does `_` appear anywhere in this type's name?
    pub fn has_unknown(&self) -> bool {
        *self == Ty::Unknown || self.parts().into_iter().any(Ty::has_unknown)
    }

    /// Fills the `Unknown` parts of this type with the matching parts of `from`, where the
    /// two have the same shape: `(_, string)` filled from `(int, int)` is `(int, string)`.
    /// `Unknown` is compatible with everything, so the filled type is one the checker accepts.
    pub fn fill_unknown(&self, from: &Ty) -> Ty {
        let f = |a: &Ty, b: &Ty| Box::new(a.fill_unknown(b));
        let all = |a: &[Ty], b: &[Ty]| a.iter().zip(b).map(|(x, y)| x.fill_unknown(y)).collect();
        match (self, from) {
            // A part that never finishes (`Just(panic("x"))`) says nothing about the type:
            // what is open stays open, and is said as such where the value is made (C0234).
            (Ty::Unknown, Ty::Never) => Ty::Unknown,
            (Ty::Unknown, _) => from.clone(),
            (Ty::Option(a), Ty::Option(b)) => Ty::Option(f(a, b)),
            (Ty::List(a), Ty::List(b)) => Ty::List(f(a, b)),
            (Ty::Set(a), Ty::Set(b)) => Ty::Set(f(a, b)),
            (Ty::Deque(a), Ty::Deque(b)) => Ty::Deque(f(a, b)),
            (Ty::Buffer(a), Ty::Buffer(b)) => Ty::Buffer(f(a, b)),
            (Ty::Task(a), Ty::Task(b)) => Ty::Task(f(a, b)),
            (Ty::Stream(a), Ty::Stream(b)) => Ty::Stream(f(a, b)),
            (Ty::Result(a, e), Ty::Result(b, g)) => Ty::Result(f(a, b), f(e, g)),
            (Ty::Map(a, e), Ty::Map(b, g)) => Ty::Map(f(a, b), f(e, g)),
            (Ty::Tuple(a), Ty::Tuple(b)) if a.len() == b.len() => Ty::Tuple(all(a, b)),
            (Ty::Named(n, a), Ty::Named(m, b)) if n == m && a.len() == b.len() => {
                Ty::Named(n.clone(), all(a, b))
            }
            (Ty::Func(pa, ra, c), Ty::Func(pb, rb, _)) if pa.len() == pb.len() => {
                Ty::Func(all(pa, pb), f(ra, rb), c.clone())
            }
            _ => self.clone(),
        }
    }

    /// How a message names a value of this type: the type in backticks when all of it is
    /// known, else only its outer shape ("a tuple of 3 values"), never a `_`.
    pub fn describe(&self) -> String {
        if !self.has_unknown() {
            return format!("`{self}`");
        }
        match self {
            Ty::Option(_) => "an optional value".into(),
            Ty::Result(..) => "a `Result`".into(),
            Ty::List(_) => "a list".into(),
            Ty::Map(..) => "a map".into(),
            Ty::Set(_) => "a set".into(),
            Ty::Deque(_) => "a deque".into(),
            Ty::Buffer(_) => "a buffer".into(),
            Ty::Tuple(ts) => format!("a tuple of {} values", ts.len()),
            Ty::Task(_) => "an async value".into(),
            Ty::Stream(_) => "a stream".into(),
            Ty::Func(..) => "a function".into(),
            Ty::Named(n, _) | Ty::Opaque(n, _) => format!("a `{n}`"),
            _ => "a value of another type".into(),
        }
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let list = |ts: &[Ty]| {
            ts.iter()
                .map(|t| t.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self {
            Ty::Bool => f.write_str("bool"),
            Ty::Byte => f.write_str("byte"),
            Ty::Int => f.write_str("int"),
            Ty::Long => f.write_str("long"),
            Ty::Float => f.write_str("float"),
            Ty::Double => f.write_str("double"),
            Ty::Str => f.write_str("string"),
            Ty::Void => f.write_str("void"),
            Ty::Never => f.write_str("never"),
            Ty::Option(t) => write!(f, "{t}?"),
            Ty::Result(t, e) => write!(f, "Result<{t}, {e}>"),
            Ty::List(t) => write!(f, "List<{t}>"),
            Ty::Map(k, v) => write!(f, "Map<{k}, {v}>"),
            Ty::Set(t) => write!(f, "Set<{t}>"),
            Ty::Deque(t) => write!(f, "Deque<{t}>"),
            Ty::Buffer(t) if **t == Ty::Byte => write!(f, "Bytes"),
            Ty::Buffer(t) => write!(f, "Buffer<{t}>"),
            Ty::Tuple(ts) => write!(f, "({})", list(ts)),
            Ty::Task(t) => write!(f, "Task<{t}>"),
            Ty::Stream(t) => write!(f, "Stream<{t}>"),
            Ty::Func(ps, r, c) => {
                write!(
                    f,
                    "Func<{}{}{r}>",
                    list(ps),
                    if ps.is_empty() { "" } else { ", " }
                )?;
                if c.names.is_empty() {
                    Ok(())
                } else {
                    write!(f, " uses {}", c.list())
                }
            }
            // A type of a project is known by its full name, `Acme.Orders.Order`, and is
            // shown as it is written, `Order`. Two types are the same when their full
            // names are: compare the types, never what they print as.
            Ty::Named(n, args) | Ty::Opaque(n, args) => {
                let n = crate::project::short(n);
                if args.is_empty() {
                    f.write_str(n)
                } else {
                    write!(f, "{n}<{}>", list(args))
                }
            }
            Ty::Param(n) => f.write_str(n),
            Ty::TypeName(n) => write!(f, "the type `{}`", crate::project::short(n)),
            Ty::Unknown => f.write_str("_"),
        }
    }
}

/// Standard-library types: known names without signatures yet. Using one is never an error.
pub const STD_TYPES: &[&str] = &[
    "Buffer",
    "Bytes",
    "Comparable",
    "Deque",
    "Equatable",
    "From",
    "Hashable",
];

/// Standard-library values: namespaces and functions with no signatures yet.
pub const STD_VALUES: &[&str] = &[
    "Assert", "Console", "Log", "Math", "Schema", "Std", "Task", "panic",
];

/// Built-in type names that can also be used as values, as in `double.Parse(text)`.
pub const PRIMITIVE_NAMES: &[&str] = &[
    "bool", "byte", "int", "long", "float", "double", "string", "void",
];
