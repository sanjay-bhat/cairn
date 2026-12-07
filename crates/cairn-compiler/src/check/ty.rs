//! Types as the checker sees them.
//!
//! `Unknown` is deliberate: the standard library has no signatures yet (Phase 2 onwards),
//! so anything that comes from it is `Unknown`, and `Unknown` is compatible with everything.
//! That keeps the checker strict about user code and silent about what it can't know yet.

use std::fmt;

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
    Func(Vec<Ty>, Box<Ty>),
    /// A record, class, enum or interface declared in the program.
    Named(String, Vec<Ty>),
    /// A generic parameter such as `T`.
    Param(String),
    /// A standard-library type with no signatures yet, such as `HttpError` or `Deque`.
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
            Ty::Func(ps, r) => Ty::Func(ps.iter().map(|t| t.subst(subst)).collect(), s(r)),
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
            Ty::Func(ps, r) => Ty::Func(
                ps.iter().map(Ty::erase_params).collect(),
                Box::new(r.erase_params()),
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
            Ty::Func(ps, r) => ps.iter().chain([&**r]).collect(),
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
            (Ty::Func(pa, ra), Ty::Func(pb, rb)) if pa.len() == pb.len() => {
                Ty::Func(all(pa, pb), f(ra, rb))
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
            Ty::Func(ps, r) => write!(
                f,
                "Func<{}{}{r}>",
                list(ps),
                if ps.is_empty() { "" } else { ", " }
            ),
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
    "AgentError",
    "Buffer",
    "Bytes",
    "Comparable",
    "Deque",
    "Display",
    "Duration",
    "Equatable",
    "From",
    "Hashable",
    "HttpError",
    "HttpResponse",
    "Iterable",
    "JsValue",
    "ModelError",
    "Schema",
];

/// Standard-library values: namespaces and functions with no signatures yet.
pub const STD_VALUES: &[&str] = &[
    "Agent", "Assert", "Chat", "Console", "Dataset", "Duration", "Http", "Llm", "Math", "Schema",
    "Score", "Std", "Task", "panic",
];

/// Built-in type names that can also be used as values, as in `double.Parse(text)`.
pub const PRIMITIVE_NAMES: &[&str] = &[
    "bool", "byte", "int", "long", "float", "double", "string", "void",
];
