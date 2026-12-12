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
}

/// The first file number a namespace has: every project's files come before it.
pub const FIRST_FILE: usize = MAX_USER_FILES;

pub static NAMESPACES: [Namespace; 3] = [
    Namespace {
        path: "Std.Time",
        file: FIRST_FILE,
        src: include_str!("../std/time.crn"),
        names: &["Duration", "Instant", "Stopwatch", "TimedOut", "Time"],
    },
    Namespace {
        path: "Std.Random",
        file: FIRST_FILE + 1,
        src: include_str!("../std/random.crn"),
        names: &["Random"],
    },
    Namespace {
        path: "Std.Json",
        file: FIRST_FILE + 2,
        src: include_str!("../std/json.crn"),
        names: &["Json", "JsonError"],
    },
];

/// The methods of the standard namespaces whose type parameter is a value that is written
/// as JSON or read from it (decision 0078), by the type they belong to and their name: a
/// call of one is held to a type JSON can carry (`Checker::carried_as_json`).
pub const CARRIES_JSON: &[(&str, &str)] = &[("Std.Json", "Write"), ("Std.Json", "Read")];

/// Whether the method declared at `at` and called `name` is one of `CARRIES_JSON`.
pub fn carries_json(at: Span, name: &str) -> bool {
    of_span(at).is_some_and(|ns| {
        CARRIES_JSON
            .iter()
            .any(|(p, n)| *p == ns.path && *n == name)
    })
}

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
        "JsonRead" => (
            vec![Ty::Str, Ty::Bool],
            Ty::Result(
                Box::new(Ty::Param("T".into())),
                Box::new(Ty::Named("JsonError".into(), Vec::new())),
            ),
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
    "JsonRead",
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
    static FILES: [OnceLock<File>; 3] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    FILES[ns.file - FIRST_FILE].get_or_init(|| {
        let (file, diags) = crate::syntax::parse_file_at(ns.src, file_base(ns.file));
        debug_assert!(diags.is_empty(), "{}: {diags:?}", ns.path);
        file
    })
}

/// A namespace's own check: what its declarations are, and the types of its bodies, which the
/// code generator takes when it compiles them with a program.
pub fn analysis(ns: &Namespace) -> crate::check::Analysis {
    crate::check::analyze_in(parsed(ns), ns.src, file_base(ns.file), None)
}

/// The namespaces `files` open with `using`, in the order of `NAMESPACES`, less any whose
/// types the program declares itself.
pub fn opened<'a>(files: impl IntoIterator<Item = &'a File> + Clone) -> Vec<&'static Namespace> {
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
        .filter(|ns| paths.iter().any(|p| p == ns.path))
        .filter(|ns| !ns.names.iter().any(|n| declared.iter().any(|d| d == n)))
        .collect()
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
