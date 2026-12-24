//! The namespaces of the standard library written in Cairn (decisions 0048 and 0077):
//! `Std.Time` and `Std.Random`, each a file of Cairn source carried in the compiler.
//!
//! A namespace's file has a file number of its own, past any project's (`FIRST_FILE`), so
//! its spans never meet a program's. Its bodies are checked once, by this module's tests,
//! never with each program: a program that says `using Std.Time;` has the namespace's
//! declarations collected with its own (`joined`), and the code generator compiles them with
//! it, taking their types from the namespace's own check (`analysis`). In it, and only in
//! it, `Host.X(...)` calls one of the loader's own functions (`check::host_call`).
//!
//! A program that declares a type of the same name as one of a namespace's has its own, and
//! not that namespace.

use std::sync::OnceLock;

use crate::check::ty::Ty;
use crate::diag::{file_base, Span, MAX_USER_FILES};
use crate::syntax::ast::{File, ItemKind, TopDecl};

pub struct Namespace {
    /// As a `using` names it: `Std.Time`.
    pub path: &'static str,
    /// The file number its spans are in.
    pub file: usize,
    pub src: &'static str,
    /// The types it declares, which a program sees when it opens it.
    pub names: &'static [&'static str],
    /// Whether every program opens it without a `using`: the types the language declares
    /// in Cairn (`ToolError`, decision 0093).
    pub always: bool,
}

/// The first file number a namespace has: every project's files come before it.
pub const FIRST_FILE: usize = MAX_USER_FILES;

/// How many there are. The compiler's own tests have one more, which gives them a schema
/// and reads an answer as `Std.Ai` does.
const COUNT: usize = if cfg!(test) { 13 } else { 12 };

pub static NAMESPACES: [Namespace; COUNT] = [
    Namespace {
        path: "Std.Time",
        file: FIRST_FILE,
        src: include_str!("../std/time.crn"),
        names: &["Duration", "Instant", "Stopwatch", "TimedOut", "Time"],
        always: false,
    },
    Namespace {
        path: "Std.Random",
        file: FIRST_FILE + 1,
        src: include_str!("../std/random.crn"),
        names: &["Random"],
        always: false,
    },
    Namespace {
        path: "Std.Json",
        file: FIRST_FILE + 2,
        src: include_str!("../std/json.crn"),
        names: &["Json", "JsonError"],
        always: false,
    },
    Namespace {
        path: "Std.Http",
        file: FIRST_FILE + 3,
        src: include_str!("../std/http.crn"),
        names: &[
            "Http",
            "HttpResponse",
            "HttpError",
            "Request",
            "Response",
            "Body",
            "ServerEvent",
            "HttpStream",
            "Auth",
        ],
        always: false,
    },
    Namespace {
        path: "Std.Crypto",
        file: FIRST_FILE + 4,
        src: include_str!("../std/crypto.crn"),
        names: &["Crypto", "CryptoError", "PublicKey", "P256PublicKey"],
        always: false,
    },
    Namespace {
        path: "Std.Dom",
        file: FIRST_FILE + 5,
        src: include_str!("../std/dom.crn"),
        names: &["Dom", "Element", "Click", "Submit", "KeyPress"],
        always: false,
    },
    // The types the language declares in Cairn, which every program sees.
    Namespace {
        path: "Std",
        file: FIRST_FILE + 6,
        src: include_str!("../std/tool_error.crn"),
        names: &["ToolError"],
        always: true,
    },
    Namespace {
        path: "Std.Tools",
        file: FIRST_FILE + 7,
        src: include_str!("../std/tools.crn"),
        names: &["BudgetSpent", "Tools"],
        always: false,
    },
    // `Secret<T>` (decision 0100), which every program sees too.
    Namespace {
        path: "Std.Secret",
        file: FIRST_FILE + 8,
        src: include_str!("../std/secret.crn"),
        names: &["Secret"],
        always: true,
    },
    // The settings and secrets a host names (decision 0100).
    Namespace {
        path: "Std.Env",
        file: FIRST_FILE + 9,
        src: include_str!("../std/env.crn"),
        names: &["Env", "EnvError"],
        always: false,
    },
    // Questions to a language model (decision 0114).
    Namespace {
        path: "Std.Ai",
        file: FIRST_FILE + 10,
        src: include_str!("../std/ai.crn"),
        names: &["Llm", "LlmAnswered", "LlmFailure", "ModelError"],
        always: false,
    },
    // The project's database (decision 0113).
    Namespace {
        path: "Std.Db",
        file: FIRST_FILE + 11,
        src: include_str!("../std/db.crn"),
        names: &["Db", "DbError", "Sql"],
        always: false,
    },
    #[cfg(test)]
    Namespace {
        path: "Std.SchemaTest",
        file: FIRST_FILE + 12,
        src: crate::schema::tests::LIBRARY,
        names: &["Answered", "SchemaTest"],
        always: false,
    },
];

/// The methods of the standard namespaces whose type parameter is a value that is written
/// as JSON or read from it (decision 0078), by the type they belong to and their name: a
/// call of one is held to a type JSON can carry (`Checker::carried_as_json`).
pub const CARRIES_JSON: &[(&str, &str)] = &[
    ("Std.Json", "Write"),
    ("Std.Json", "Read"),
    // `Body.Json(value)` and `response.Json<T>()`.
    ("Std.Http", "Json"),
    // A generated tool's arguments and answer (decision 0093).
    ("Std.Tools", "Add"),
    ("Std.Tools", "AddSome"),
    ("Std.Tools", "Read"),
];

/// Whether the method declared at `at` and called `name` is one of `CARRIES_JSON`.
pub fn carries_json(at: Span, name: &str) -> bool {
    of_span(at).is_some_and(|ns| {
        CARRIES_JSON
            .iter()
            .any(|(p, n)| *p == ns.path && *n == name)
    })
}

/// The methods whose type parameter is what a model is asked for (decision 0114): a call of
/// one is held to a type that has a schema (`schema::of`), which is always one JSON carries.
pub const ASKS_FOR: &[(&str, &str)] = &[
    ("Std.Ai", "Ask"),
    #[cfg(test)]
    ("Std.SchemaTest", "Of"),
    #[cfg(test)]
    ("Std.SchemaTest", "Read"),
];

/// Whether the method declared at `at` and called `name` is one of `ASKS_FOR`.
pub fn asks_for(at: Span, name: &str) -> bool {
    of_span(at).is_some_and(|ns| ASKS_FOR.contains(&(ns.path, name)))
}

/// The library's types that may gain members in a `0.1.x` (decision 0114), so a program may
/// not add its own to them: `extend` on one is C0307. A type of the program's own that has
/// one of these names is its own to extend.
pub const MAY_GROW: &[&str] = &["Llm", "ModelError", "Db", "DbError", "Sql"];

/// Whether the type `name`, declared at `at`, is one of `MAY_GROW`.
pub fn may_grow(at: Span, name: &str) -> bool {
    is_std(at) && MAY_GROW.contains(&name)
}

/// The methods whose `model` is a name the host gives one (decision 0114): in a project, one
/// written at the call has to be in its `cairn.toml` (C0308).
pub const NAMES_A_MODEL: &[(&str, &str)] = &[("Std.Ai", "Ask"), ("Std.Ai", "Text")];

/// Whether the method declared at `at` and called `name` is one of `NAMES_A_MODEL`.
pub fn names_a_model(at: Span, name: &str) -> bool {
    of_span(at).is_some_and(|ns| NAMES_A_MODEL.contains(&(ns.path, name)))
}

/// The method of `Db`'s that takes SQL, if the one declared at `at` and called `name` does.
pub fn takes_sql(at: Span, name: &str) -> Option<super::db::Method> {
    use super::db::Method;
    of_span(at).filter(|ns| ns.path == "Std.Db")?;
    Some(match name {
        "Query" => Method::Query,
        "First" => Method::First,
        "Execute" => Method::Execute,
        _ => return None,
    })
}

/// Whether the method declared at `at` and called `name` is `Db.Open`.
pub fn opens_database(at: Span, name: &str) -> bool {
    name == "Open" && of_span(at).is_some_and(|ns| ns.path == "Std.Db")
}

/// Those of `Host`'s functions that take a type and nothing that has it, so that it has to
/// be written: `Host.JsonSchema<T>()`.
pub const OF_A_TYPE: &[&str] = &["JsonSchema", "JsonWrapped"];

/// `Host.NowNanos()` and the rest: the loader's own functions, which only a namespace's file
/// may call. Each is checked as a function of this signature: its parameters, what it
/// returns, the capability it uses, and whether it is `async`.
pub fn host(name: &str) -> Option<(Vec<Ty>, Ty, &'static str, bool)> {
    Some(match name {
        // The wall clock and the clock that never goes backwards, in nanoseconds.
        "NowNanos" | "MonotonicNanos" => (vec![], Ty::Long, "Clock", false),
        // Waits that many nanoseconds, or until its task is cancelled.
        "Sleep" => (vec![Ty::Long], Ty::Void, "Clock", true),
        // Whether the task finished within that many nanoseconds; if not, it is cancelled.
        "Finishes" => (
            vec![Ty::Task(Box::new(Ty::Param("T".into()))), Ty::Long],
            Ty::Bool,
            "Clock",
            true,
        ),
        // From the first up to but not including the second, each as likely.
        "RandomInt" => (vec![Ty::Int, Ty::Int], Ty::Int, "Random", false),
        "RandomDouble" => (vec![], Ty::Double, "Random", false),
        // A value of any type JSON can carry, as JSON text; and a text read as a `T`,
        // exactly or as a client reads (decision 0078). They use nothing.
        "JsonWrite" => (vec![Ty::Param("T".into())], Ty::Str, "", false),
        // The same for a tool's argument, where a number JSON hasn't got is written as no
        // JSON at all, so the call is refused, not made with `null` (decision 0112).
        "JsonArgument" => (vec![Ty::Param("T".into())], Ty::Str, "", false),
        "JsonRead" => (
            vec![Ty::Str, Ty::Bool],
            Ty::Result(
                Box::new(Ty::Param("T".into())),
                Box::new(Ty::Named("JsonError".into(), Vec::new())),
            ),
            "",
            false,
        ),
        // A database's rows as the records they fill: JSON, but for an `Instant`, which is a
        // whole number of nanoseconds (decision 0113).
        "DbRead" => (
            vec![Ty::Str],
            Ty::Result(
                Box::new(Ty::Param("T".into())),
                Box::new(Ty::Named("JsonError".into(), Vec::new())),
            ),
            "",
            false,
        ),
        // The schema a model is asked to answer in for a `T`, as a constant; and whether it
        // asks for `{"value": ...}`, since `T` isn't a record (decision 0114). Neither calls
        // the loader: the compiler puts the answer in the code.
        "JsonSchema" => (vec![], Ty::Str, "", false),
        "JsonWrapped" => (vec![], Ty::Bool, "", false),
        // Bytes as text, what isn't UTF-8 read as U+FFFD (decision 0082). It uses nothing.
        "TextLossy" => (vec![Ty::Buffer(Box::new(Ty::Byte))], Ty::Str, "", false),
        // A buffer the library keeps inside a value of its own, a response's bytes: the
        // same buffer, no longer counted against a test, which can't free what it can't
        // reach. The collector releases it, as it does any buffer left to it.
        "Kept" => (
            vec![Ty::Buffer(Box::new(Ty::Byte))],
            Ty::Buffer(Box::new(Ty::Byte)),
            "",
            false,
        ),
        _ => return None,
    })
}

/// The members of `Host`, for "did you mean".
pub const HOST: &[&str] = &[
    "NowNanos",
    "MonotonicNanos",
    "Sleep",
    "Finishes",
    "RandomInt",
    "RandomDouble",
    "JsonWrite",
    "JsonArgument",
    "JsonRead",
    "DbRead",
    "JsonSchema",
    "JsonWrapped",
    "TextLossy",
    "Kept",
];

/// Whether `span` is in one of the namespaces' files.
pub fn is_std(span: Span) -> bool {
    (FIRST_FILE..FIRST_FILE + NAMESPACES.len()).contains(&span.file())
}

/// The namespace whose file `span` is in.
pub fn of_span(span: Span) -> Option<&'static Namespace> {
    NAMESPACES.iter().find(|ns| ns.file == span.file())
}

/// The namespace that declares the type `name`, for an error that says which `using` to add.
pub fn declaring(name: &str) -> Option<&'static Namespace> {
    NAMESPACES.iter().find(|ns| ns.names.contains(&name))
}

/// A namespace's declarations, parsed once.
pub fn parsed(ns: &Namespace) -> &'static File {
    static FILES: [OnceLock<File>; NAMESPACES.len()] =
        [const { OnceLock::new() }; NAMESPACES.len()];
    FILES[ns.file - FIRST_FILE].get_or_init(|| {
        let (file, diags) = crate::syntax::parse_file_at(ns.src, file_base(ns.file));
        debug_assert!(diags.is_empty(), "{}: {diags:?}", ns.path);
        file
    })
}

/// A namespace's own check, made once: what its declarations are, and the types of its
/// bodies, which the code generator takes when it compiles them with a program.
pub fn analysis(ns: &Namespace) -> &'static crate::check::Analysis {
    static MADE: [OnceLock<crate::check::Analysis>; NAMESPACES.len()] =
        [const { OnceLock::new() }; NAMESPACES.len()];
    MADE[ns.file - FIRST_FILE]
        .get_or_init(|| crate::check::analyze_in(parsed(ns), ns.src, file_base(ns.file), None))
}

/// The namespaces `files` open with `using`, in the order of `NAMESPACES`, less any whose
/// types the program declares itself: the ones whose types a file may name.
pub fn opened_directly<'a>(files: impl IntoIterator<Item = &'a File>) -> Vec<&'static Namespace> {
    let mut paths = Vec::new();
    let mut declared = Vec::new();
    for file in files {
        for d in &file.decls {
            match d {
                TopDecl::Using(path, _) => paths.push(path.to_string()),
                TopDecl::Item(item) => {
                    if let Some(name) = type_name(&item.kind) {
                        // A project's are under their full names.
                        declared.push(crate::project::short(name).to_string());
                    }
                }
                _ => {}
            }
        }
    }
    NAMESPACES
        .iter()
        .filter(|ns| ns.always || paths.iter().any(|p| p == ns.path))
        .filter(|ns| !ns.names.iter().any(|n| declared.iter().any(|d| d == n)))
        .collect()
}

/// Those, and the namespaces they are built on in turn (`Std.Http` opens `Std.Json` and
/// `Std.Time`), in the order of `NAMESPACES`: the ones whose code joins the program.
pub fn opened<'a>(files: impl IntoIterator<Item = &'a File>) -> Vec<&'static Namespace> {
    let files: Vec<&File> = files.into_iter().collect();
    // A namespace's own file, being checked: it never joins itself, though another that
    // every program opens is built beside it (`ToolError` and `Secret`).
    let own: Vec<usize> = files
        .iter()
        .flat_map(|f| &f.decls)
        .filter_map(|d| match d {
            TopDecl::Item(item) => type_ident(&item.kind).map(|(_, at)| at.file()),
            _ => None,
        })
        .collect();
    let mut all = opened_directly(files);
    let mut at = 0;
    while at < all.len() {
        for ns in opened_directly(std::iter::once(parsed(all[at]))) {
            // One every program opens comes along only where it is named: a program with a
            // `ToolError` of its own hasn't opened the language's, and `Secret`, which
            // doesn't mention it, mustn't bring it back.
            let wanted = !ns.always || mentions(all[at].src, ns.names);
            if wanted && !all.iter().any(|x| x.file == ns.file) && !own.contains(&ns.file) {
                all.push(ns);
            }
        }
        at += 1;
    }
    all.sort_by_key(|ns| ns.file);
    all
}

/// Whether a namespace's code, its comments aside, says one of `names`.
fn mentions(src: &str, names: &[&str]) -> bool {
    src.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .flat_map(|l| l.split(|c: char| !c.is_alphanumeric() && c != '_'))
        .any(|word| names.contains(&word))
}

/// A type the program declares that has the name of a type of a namespace it opens only
/// through another (`Json`, in a program that opens `Std.Http`): the two can't both be in
/// one program, and this one's has to give way. Where it is declared, its name, and the
/// namespace that needs the other.
pub fn clashes<'a>(
    files: impl IntoIterator<Item = &'a File> + Clone,
) -> Vec<(Span, String, &'static str)> {
    let direct = opened_directly(files.clone());
    let behind: Vec<&Namespace> = opened(files.clone())
        .into_iter()
        .filter(|ns| !direct.iter().any(|d| d.file == ns.file))
        .collect();
    let mut out = Vec::new();
    for file in files {
        for d in &file.decls {
            let TopDecl::Item(item) = d else { continue };
            let Some((name, at)) = type_ident(&item.kind) else {
                continue;
            };
            let short = crate::project::short(name);
            if let Some(ns) = behind.iter().find(|ns| ns.names.contains(&short)) {
                out.push((at, short.to_string(), ns.path));
            }
        }
    }
    out
}

fn type_ident(kind: &ItemKind) -> Option<(&str, Span)> {
    match kind {
        ItemKind::Record(r) => Some((&r.name.name, r.name.span)),
        ItemKind::Class(c) => Some((&c.name.name, c.name.span)),
        ItemKind::Enum(e) => Some((&e.name.name, e.name.span)),
        ItemKind::Interface(i) => Some((&i.name.name, i.name.span)),
        _ => None,
    }
}

fn type_name(kind: &ItemKind) -> Option<&str> {
    match kind {
        ItemKind::Record(r) => Some(&r.name.name),
        ItemKind::Class(c) => Some(&c.name.name),
        ItemKind::Enum(e) => Some(&e.name.name),
        ItemKind::Interface(i) => Some(&i.name.name),
        _ => None,
    }
}

/// `file`'s declarations, with those of the namespaces in `used` in front.
pub fn joined(file: &File, used: &[&Namespace]) -> File {
    let mut decls: Vec<TopDecl> = used
        .iter()
        .flat_map(|ns| parsed(ns).decls.iter().cloned())
        .collect();
    decls.extend(file.decls.iter().cloned());
    File { decls }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each namespace checks with nothing to say: its bodies are never checked with a
    /// program, so this is where a mistake in one is found.
    #[test]
    fn every_namespace_checks_clean() {
        for ns in &NAMESPACES {
            let a = analysis(ns);
            let said: Vec<String> = a
                .diags
                .iter()
                .map(|d| format!("{} {}", d.code, d.message))
                .collect();
            assert!(said.is_empty(), "{}:\n{}", ns.path, said.join("\n"));
        }
    }

    /// Each namespace's file number is its own, and none is the last, which means "no file"
    /// (`codegen::generate`): with eight reserved, the eighth namespace had it.
    #[test]
    fn no_namespace_has_the_number_that_means_no_file() {
        for (i, ns) in NAMESPACES.iter().enumerate() {
            assert_eq!(ns.file, FIRST_FILE + i, "{}", ns.path);
            assert!(ns.file < crate::diag::MAX_PROJECT_FILES - 1, "{}", ns.path);
        }
    }

    /// The types each namespace lists are the ones its file declares, so a program that
    /// opens it sees exactly those, and "add `using`" names the right one.
    #[test]
    fn each_namespace_lists_the_types_it_declares() {
        for ns in &NAMESPACES {
            let mut declared: Vec<&str> = parsed(ns)
                .decls
                .iter()
                .filter_map(|d| match d {
                    TopDecl::Item(item) => type_name(&item.kind),
                    _ => None,
                })
                .collect();
            declared.sort();
            let mut listed = ns.names.to_vec();
            listed.sort();
            assert_eq!(declared, listed, "{}", ns.path);
        }
    }
}
