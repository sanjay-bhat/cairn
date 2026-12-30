//! Signatures of the standard library's built-in types: `List<T>`, `Map<K, V>`, `Set<T>`,
//! `Deque<T>` and `string`.
//!
//! The checker uses these to type member access and calls, and code generation compiles
//! exactly these members (`codegen/lists.rs`, `codegen/strings.rs`). Keep the three in step.

use super::ty::Ty;

/// A member, and what it takes. What a list keeps, it keeps as any place does: a function a
/// program was only lent can't go in one (C0264).
fn func(params: Vec<Ty>, ret: Ty) -> Ty {
    Ty::Func(params, Box::new(ret), super::ty::Caps::default())
}

/// A function a member is given to call and never keeps: borrowed (decision 0048). It is
/// written so where a member takes one, and not worked out from a type being a function's:
/// `Add` of a `List<Func<int>>` takes a function too, and keeps it.
fn lent(params: Vec<Ty>, ret: Ty) -> Ty {
    let borrowed = |t: Ty| match t {
        Ty::Func(ps, r, _) => Ty::Func(ps, r, super::ty::Caps::borrowed()),
        other => other,
    };
    Ty::Func(
        params.into_iter().map(borrowed).collect(),
        Box::new(ret),
        super::ty::Caps::borrowed(),
    )
}

// The `$` keeps these apart from a `U` or `K` of the program's own.
fn u() -> Ty {
    Ty::Param("$U".into())
}

fn k() -> Ty {
    Ty::Param("$K".into())
}

fn f() -> Ty {
    Ty::Param("$F".into())
}

/// The generic parameters of a method of `t`: `Select<U>`, `SortBy<K>`, `Option.Map<U>`.
pub fn generics(t: &Ty, name: &str) -> &'static [&'static str] {
    match (t, name) {
        (Ty::List(_), "Select" | "Fold" | "Zip" | "SelectMany") => &["$U"],
        (Ty::Stream(_), "Select") => &["$U"],
        (Ty::List(_), "MinBy" | "MaxBy" | "SortBy" | "GroupBy" | "CountBy") => &["$K"],
        (Ty::Option(_) | Ty::Result(..), "Map" | "AndThen") => &["$U"],
        (Ty::Result(..), "OrElse" | "MapErr") => &["$F"],
        _ => &[],
    }
}

/// `Map`, `AndThen` and `OrElse` of an `Option` or a `Result` (decision 0041's list), and a
/// `Result`'s `MapErr` (decision 0066), with the value's types filled in.
pub fn option_method(t: &Ty, name: &str) -> Option<Ty> {
    match t {
        Ty::Option(v) => {
            let v = || (**v).clone();
            Some(match name {
                "Map" => func(vec![lent(vec![v()], u())], opt(u())),
                "AndThen" => func(vec![lent(vec![v()], opt(u()))], opt(u())),
                "OrElse" => func(vec![lent(vec![], opt(v()))], opt(v())),
                _ => return None,
            })
        }
        Ty::Result(v, e) => {
            let (v, e) = (|| (**v).clone(), || (**e).clone());
            let res = |a: Ty, b: Ty| Ty::Result(Box::new(a), Box::new(b));
            Some(match name {
                "Map" => func(vec![lent(vec![v()], u())], res(u(), e())),
                "AndThen" => func(vec![lent(vec![v()], res(u(), e()))], res(u(), e())),
                "OrElse" => func(vec![lent(vec![e()], res(v(), f()))], res(v(), f())),
                "MapErr" => func(vec![lent(vec![e()], f())], res(v(), f())),
                _ => return None,
            })
        }
        _ => None,
    }
}

/// List methods that order values: the elements, or the keys a function gives.
pub fn needs_order(name: &str) -> bool {
    matches!(name, "Min" | "Max" | "Sort" | "MinBy" | "MaxBy" | "SortBy")
}

fn opt(t: Ty) -> Ty {
    Ty::Option(Box::new(t))
}

fn list(t: Ty) -> Ty {
    Ty::List(Box::new(t))
}

/// The members of `Assert`.
pub const ASSERT: &[&str] = &["Equal", "NotEqual", "True", "False", "Near", "Fail"];

/// The members of `Math`.
pub const MATH: &[&str] = &[
    "PI", "E", "Sqrt", "Floor", "Ceil", "Round", "Pow", "Log", "Exp", "Abs", "Min", "Max",
];

/// `a..b` over `int`: what `Slice` takes.
pub fn range() -> Ty {
    Ty::Opaque("Range".into(), vec![Ty::Int])
}

/// The members of a `List<T>`, with `T` already filled in.
fn list_members(e: &Ty) -> Vec<(&'static str, Ty)> {
    let e = || e.clone();
    let mut members = vec![
        ("Count", Ty::Int),
        ("IsEmpty", Ty::Bool),
        ("Add", func(vec![e()], Ty::Void)),
        ("InsertAt", func(vec![Ty::Int, e()], Ty::Void)),
        ("Get", func(vec![Ty::Int], opt(e()))),
        ("RemoveAt", func(vec![Ty::Int], e())),
        ("RemoveLast", func(vec![], opt(e()))),
        ("Clear", func(vec![], Ty::Void)),
        ("First", func(vec![], opt(e()))),
        ("Last", func(vec![], opt(e()))),
        ("Contains", func(vec![e()], Ty::Bool)),
        ("IndexOf", func(vec![e()], opt(Ty::Int))),
        ("Slice", func(vec![range()], list(e()))),
        ("Reverse", func(vec![], Ty::Void)),
        ("Indexed", func(vec![], list(Ty::Tuple(vec![Ty::Int, e()])))),
        ("ToSet", func(vec![], Ty::Set(Box::new(e())))),
        // Methods that take a function. `U` and `K` are worked out at each call.
        ("Where", func(vec![lent(vec![e()], Ty::Bool)], list(e()))),
        ("Select", func(vec![lent(vec![e()], u())], list(u()))),
        ("Any", func(vec![lent(vec![e()], Ty::Bool)], Ty::Bool)),
        ("All", func(vec![lent(vec![e()], Ty::Bool)], Ty::Bool)),
        ("Find", func(vec![lent(vec![e()], Ty::Bool)], opt(e()))),
        (
            "FindIndex",
            func(vec![lent(vec![e()], Ty::Bool)], opt(Ty::Int)),
        ),
        ("CountWhere", func(vec![lent(vec![e()], Ty::Bool)], Ty::Int)),
        ("ForEach", func(vec![lent(vec![e()], Ty::Void)], Ty::Void)),
        ("Fold", func(vec![u(), lent(vec![u(), e()], u())], u())),
        // The members models expect (decision 0041's list).
        (
            "GroupBy",
            func(
                vec![lent(vec![e()], k())],
                Ty::Map(Box::new(k()), Box::new(list(e()))),
            ),
        ),
        (
            "CountBy",
            func(
                vec![lent(vec![e()], k())],
                Ty::Map(Box::new(k()), Box::new(Ty::Int)),
            ),
        ),
        (
            "Zip",
            func(vec![list(u())], list(Ty::Tuple(vec![e(), u()]))),
        ),
        (
            "SelectMany",
            func(vec![lent(vec![e()], list(u()))], list(u())),
        ),
        ("Distinct", func(vec![], list(e()))),
        ("Chunk", func(vec![Ty::Int], list(list(e())))),
        (
            "Partition",
            func(
                vec![lent(vec![e()], Ty::Bool)],
                Ty::Tuple(vec![list(e()), list(e())]),
            ),
        ),
        ("MinBy", func(vec![lent(vec![e()], k())], opt(e()))),
        ("MaxBy", func(vec![lent(vec![e()], k())], opt(e()))),
        ("SortBy", func(vec![lent(vec![e()], k())], Ty::Void)),
        // These need elements that can be ordered; the checker says so at the call.
        ("Min", func(vec![], opt(e()))),
        ("Max", func(vec![], opt(e()))),
        ("Sort", func(vec![], Ty::Void)),
    ];
    if buffer_element(&e()) || matches!(e(), Ty::Param(_)) {
        members.push(("ToBuffer", func(vec![], Ty::Buffer(Box::new(e())))));
    }
    if e().is_numeric() {
        members.push(("Sum", func(vec![], e())));
    }
    if e() == Ty::Str {
        members.push(("Join", func(vec![Ty::Str], Ty::Str)));
    }
    members
}

fn string_members() -> Vec<(&'static str, Ty)> {
    let s = || Ty::Str;
    vec![
        ("Length", Ty::Int),
        ("IsEmpty", Ty::Bool),
        ("Contains", func(vec![s()], Ty::Bool)),
        ("StartsWith", func(vec![s()], Ty::Bool)),
        ("EndsWith", func(vec![s()], Ty::Bool)),
        ("IndexOf", func(vec![s()], opt(Ty::Int))),
        ("Slice", func(vec![range()], s())),
        ("ToUpper", func(vec![], s())),
        ("ToLower", func(vec![], s())),
        ("Trim", func(vec![], s())),
        ("TrimStart", func(vec![], s())),
        ("TrimEnd", func(vec![], s())),
        ("Replace", func(vec![s(), s()], s())),
        ("Repeat", func(vec![Ty::Int], s())),
        ("PadLeft", func(vec![Ty::Int], s())),
        ("PadRight", func(vec![Ty::Int], s())),
        ("Split", func(vec![s()], list(s()))),
        ("Get", func(vec![Ty::Int], opt(s()))),
        ("CodeAt", func(vec![Ty::Int], Ty::Int)),
        ("Runes", func(vec![], list(s()))),
        ("ToBytes", func(vec![], Ty::Buffer(Box::new(Ty::Byte)))),
    ]
}

fn map_members(k: &Ty, v: &Ty) -> Vec<(&'static str, Ty)> {
    let (k, v) = (|| k.clone(), || v.clone());
    vec![
        ("Count", Ty::Int),
        ("IsEmpty", Ty::Bool),
        ("Keys", list(k())),
        ("Values", list(v())),
        ("Get", func(vec![k()], opt(v()))),
        ("ContainsKey", func(vec![k()], Ty::Bool)),
        ("Remove", func(vec![k()], Ty::Bool)),
        ("Clear", func(vec![], Ty::Void)),
    ]
}

fn set_members(e: &Ty) -> Vec<(&'static str, Ty)> {
    let e = || e.clone();
    vec![
        ("Count", Ty::Int),
        ("IsEmpty", Ty::Bool),
        ("Add", func(vec![e()], Ty::Bool)),
        ("Remove", func(vec![e()], Ty::Bool)),
        ("Contains", func(vec![e()], Ty::Bool)),
        ("Clear", func(vec![], Ty::Void)),
        ("ToList", func(vec![], list(e()))),
    ]
}

fn deque_members(e: &Ty) -> Vec<(&'static str, Ty)> {
    let e = || e.clone();
    vec![
        ("Count", Ty::Int),
        ("IsEmpty", Ty::Bool),
        ("PushBack", func(vec![e()], Ty::Void)),
        ("PushFront", func(vec![e()], Ty::Void)),
        ("PopFront", func(vec![], opt(e()))),
        ("PopBack", func(vec![], opt(e()))),
        ("PeekFront", func(vec![], opt(e()))),
        ("PeekBack", func(vec![], opt(e()))),
        ("Clear", func(vec![], Ty::Void)),
        ("ToList", func(vec![], list(e()))),
    ]
}

/// A `Buffer<T>`; `Bytes` is the `byte` one, and has `ToText` as well.
fn buffer_members(e: &Ty) -> Vec<(&'static str, Ty)> {
    let buf = || Ty::Buffer(Box::new(e.clone()));
    let mut members = vec![
        ("Count", Ty::Int),
        ("IsEmpty", Ty::Bool),
        ("Fill", func(vec![e.clone()], Ty::Void)),
        ("Slice", func(vec![range()], buf())),
        ("CopyFrom", func(vec![buf()], Ty::Int)),
        ("Get", func(vec![Ty::Int], opt(e.clone()))),
        ("ToList", func(vec![], list(e.clone()))),
        ("Free", func(vec![], Ty::Void)),
    ];
    if *e == Ty::Byte {
        members.push(("ToText", func(vec![], opt(Ty::Str))));
    }
    members
}

/// The number types a `Buffer` can hold.
pub fn buffer_element(t: &Ty) -> bool {
    matches!(t, Ty::Byte | Ty::Int | Ty::Long | Ty::Float | Ty::Double)
}

/// The built-in members of `t`, or `None` if `t` isn't a type with signatures yet.
pub fn members(t: &Ty) -> Option<Vec<(&'static str, Ty)>> {
    match t {
        Ty::List(e) => Some(list_members(e)),
        Ty::Map(k, v) => Some(map_members(k, v)),
        Ty::Set(e) => Some(set_members(e)),
        Ty::Deque(e) => Some(deque_members(e)),
        Ty::Buffer(e) => Some(buffer_members(e)),
        Ty::Str => Some(string_members()),
        Ty::Stream(e) => Some(stream_members(e)),
        _ => None,
    }
}

/// The members of a `Stream<T>` (decision 0060): each gives a new stream that pulls from
/// this one. `Select` with a function that gives a task is a stream of what it produces;
/// the checker unwraps that.
fn stream_members(e: &Ty) -> Vec<(&'static str, Ty)> {
    let stream = |t: Ty| Ty::Stream(Box::new(t));
    vec![
        (
            "Where",
            func(vec![lent(vec![e.clone()], Ty::Bool)], stream(e.clone())),
        ),
        (
            "Select",
            func(vec![lent(vec![e.clone()], u())], stream(u())),
        ),
        ("Take", func(vec![Ty::Int], stream(e.clone()))),
    ]
}

/// The type of member `name` of a built-in type: a property's type, or a method's function
/// type.
pub fn member(t: &Ty, name: &str) -> Option<Ty> {
    members(t)?
        .into_iter()
        .find(|(n, _)| *n == name)
        .map(|(_, t)| t)
}

/// What every value has, and the language calls by itself: no `extend` block replaces one.
pub const EVERY: &[&str] = &["ToString", "CompareTo"];

/// Whether a type the language has already has a member `name`: its own, an `Option`'s
/// or a `Result`'s, or one of those every value has. One of the program's by that name is
/// used in its place, in the program's code and not the library's.
pub fn has_member(t: &Ty, name: &str) -> bool {
    EVERY.contains(&name)
        || member(t, name).is_some()
        || match t {
            Ty::Option(_) | Ty::Result(..) => name == "Unwrap" || option_method(t, name).is_some(),
            Ty::Task(_) => name == "WithTimeout",
            Ty::Int | Ty::Long | Ty::Double => name == "Parse",
            Ty::Str => name == "FromCode",
            _ => false,
        }
}

/// Whether `spec` (the `F2` in `{x:F2}`) can format a value of type `t`. `Err` says why not.
pub fn check_format(spec: &str, t: &Ty) -> Result<(), String> {
    let mut chars = spec.chars();
    let letter = chars.next().unwrap_or(' ');
    let digits = chars.as_str();
    let known = matches!(letter, 'F' | 'N' | 'D' | 'X' | 'x');
    if !known || !digits.chars().all(|c| c.is_ascii_digit()) || digits.len() > 2 {
        return Err(format!(
            "`{spec}` isn't a format: use `F2` or `N2` (decimals), `D3` (digits) or `X` (hex)"
        ));
    }
    if !t.is_numeric() {
        return Err(format!("a format applies to numbers, and this is `{t}`"));
    }
    if matches!(letter, 'D' | 'X' | 'x') && !t.is_integer() {
        return Err(format!("`{spec}` formats whole numbers, and this is `{t}`"));
    }
    Ok(())
}

/// Which of decision 0041's kinds a panic is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanicKind {
    /// `x[i]`, `x[a..b]`, a name ending in `At`, `Slice`.
    Position,
    /// Whole-number arithmetic, conversions, `Sum`, `Math.Abs`.
    Arithmetic,
    /// `Unwrap()`.
    Unwrap,
    /// `Assert`, `panic`, `todo`.
    SayingSo,
    /// A top-level `let` read by a function that was called before it (decision 0141).
    Order,
    /// Out of stack or memory, or a string or buffer too large to make.
    RunningOut,
    /// No promise at all: a trap the compiled code should never reach is the compiler's bug,
    /// as C0399 is when compiling.
    CompilerBug,
}

/// One panic the generated code or the loader can raise: its kind, how its message begins,
/// and what a program writes to reach it.
pub struct Panic {
    pub kind: PanicKind,
    pub message: &'static str,
    pub reached_by: &'static [&'static str],
}

/// Every panic the compiled code and the loader can raise (decision 0041). Nothing else in
/// the standard library panics: `tests/stdlib.rs` reads the code generator and the loader
/// and fails on a panic this doesn't list, and calls every member at its edges.
pub const PANICS: &[Panic] = &[
    Panic {
        kind: PanicKind::Position,
        message: "index ",
        reached_by: &["[i]", "RemoveAt", "InsertAt", "CodeAt"],
    },
    Panic {
        kind: PanicKind::Position,
        message: "slice ",
        reached_by: &["[a..b]", "Slice"],
    },
    Panic {
        kind: PanicKind::Position,
        message: "key not found: ",
        reached_by: &["[k]"],
    },
    Panic {
        kind: PanicKind::Position,
        message: "`Task.Race` of no tasks",
        reached_by: &["Task.Race"],
    },
    Panic {
        kind: PanicKind::Position,
        message: "this buffer was freed",
        reached_by: &["[i]", "[a..b]", "Slice"],
    },
    Panic {
        kind: PanicKind::Arithmetic,
        message: "integer overflow",
        reached_by: &["+", "-", "*", "/", "Sum", "Math.Abs", "int(x)"],
    },
    Panic {
        kind: PanicKind::Arithmetic,
        message: "number out of range for the conversion",
        reached_by: &["int(x)"],
    },
    Panic {
        kind: PanicKind::Arithmetic,
        message: "division by zero",
        reached_by: &["/", "%"],
    },
    Panic {
        kind: PanicKind::Arithmetic,
        message: "JSON has no number for ",
        reached_by: &["Json.Write"],
    },
    Panic {
        kind: PanicKind::Unwrap,
        message: "`Unwrap()` on",
        reached_by: &["Unwrap"],
    },
    Panic {
        kind: PanicKind::SayingSo,
        message: "Assert.",
        reached_by: &["Assert"],
    },
    Panic {
        kind: PanicKind::SayingSo,
        message: "panic",
        reached_by: &["panic"],
    },
    Panic {
        kind: PanicKind::SayingSo,
        message: "not written yet",
        reached_by: &["todo"],
    },
    Panic {
        kind: PanicKind::RunningOut,
        message: "the string would be too long",
        reached_by: &["+", "Repeat", "PadLeft", "PadRight", "Replace", "Join"],
    },
    Panic {
        kind: PanicKind::RunningOut,
        message: "a buffer can't be larger than 4 GB",
        reached_by: &["Bytes(n)", "ToBytes", "ToBuffer"],
    },
    Panic {
        kind: PanicKind::RunningOut,
        message: "out of memory for buffers",
        reached_by: &["Bytes(n)", "ToBytes", "ToBuffer", "Slice"],
    },
    Panic {
        kind: PanicKind::RunningOut,
        message: "stack overflow",
        reached_by: &["a call"],
    },
    Panic {
        kind: PanicKind::Order,
        message: "read before it was given its value: ",
        reached_by: &["a top-level name"],
    },
    Panic {
        kind: PanicKind::CompilerBug,
        message: "a bug in the compiler: ",
        reached_by: &[],
    },
];
