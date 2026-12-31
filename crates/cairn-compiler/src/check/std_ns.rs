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
//! not that namespace. One the namespace was given in a later release (`ADDED`) only gives
//! way: a program that was there first goes on opening the namespace (`docs/promises.md`).

use std::borrow::Cow;
use std::sync::{Mutex, OnceLock};

use crate::check::symbols::{suggest, TypeDef};
use crate::check::ty::Ty;
use crate::diag::{file_base, Diagnostic, Edit, Span, MAX_USER_FILES};
use crate::syntax::ast::{File, FnBody, ItemKind, TopDecl};

pub struct Namespace {
    /// As a `using` names it: `Std.Time`.
    pub path: &'static str,
    /// The file number its spans are in.
    pub file: usize,
    pub src: &'static str,
    /// Its `public` types, which a program sees when it opens it. Its others are under
    /// names no program can write (`parsed`), so a program's own can have theirs.
    pub names: &'static [&'static str],
    /// Whether every program opens it without a `using`: the types the language declares
    /// in Cairn (`ToolError`, decision 0093).
    pub always: bool,
}

/// The types a release gave a namespace that an earlier one, from v0.1.0 on, had without them.
/// "Your own names win over new ones": where a program declares one of these itself, the
/// library's is read under a name nobody can write (`gives_way`), as those that aren't
/// `public` are, and the program can still say it in full. No other namespace's code may name
/// one, since it would find the program's.
const ADDED: &[(&str, &str)] = &[
    ("Std.Ai", "LlmUsed"),
    ("Std.Agents", "ChatPart"),
    ("Std.Crypto", "HmacKey"),
    ("Std.Crypto", "AeadKey"),
    ("Std.Crypto", "SigningKey"),
];

/// Namespaces that are designed, or asked for by the roadmap, and aren't there yet: what
/// each will be for, and what a program does until then.
const PLANNED: &[(&str, &str, &str)] = &[(
    "Std.Kv",
    "a store the host keeps",
    "JavaScript keeps it and passes in what is needed",
)];

/// What other languages, or a guess, call one of those.
const PLANNED_WORDS: &[(&str, &str)] = &[("Cache", "Std.Kv")];

/// What needs no `using`, by the name someone might look for it under.
const ALWAYS_THERE: &[&str] = &[
    "Collections",
    "Console",
    "Text",
    "String",
    "List",
    "Map",
    "Set",
    "Deque",
    "Option",
    "Result",
    "Math",
    "Log",
    "Logging",
    "Assert",
    "Testing",
    "Test",
    "Linq",
    "Task",
    "Tasks",
    "Async",
    "Buffer",
    "Bytes",
];

/// The other languages' words for a namespace that is here.
const HERE_AS: &[(&str, &str)] = &[
    ("Net", "Std.Http"),
    ("Web", "Std.Http"),
    ("Fetch", "Std.Http"),
    ("Clock", "Std.Time"),
    ("Date", "Std.Time"),
    ("DateTime", "Std.Time"),
    ("Rand", "Std.Random"),
    ("Hash", "Std.Crypto"),
    ("Security", "Std.Crypto"),
    ("Hmac", "Std.Crypto"),
    ("Cryptography", "Std.Crypto"),
    ("Hex", "Std.Encoding"),
    ("Base64", "Std.Encoding"),
    ("Convert", "Std.Encoding"),
    ("Html", "Std.Dom"),
    ("Io", "Std.Fs"),
    ("File", "Std.Fs"),
    ("Files", "Std.Fs"),
    ("FileSystem", "Std.Fs"),
    ("Path", "Std.Fs"),
    ("Environment", "Std.Env"),
    ("Process", "Std.Env"),
    ("Serialization", "Std.Json"),
    ("Sql", "Std.Db"),
    ("Sqlite", "Std.Db"),
    ("Database", "Std.Db"),
    ("Data", "Std.Db"),
    ("Llm", "Std.Ai"),
    ("Models", "Std.Ai"),
    ("Agent", "Std.Agents"),
    ("Chat", "Std.Agents"),
    ("Tool", "Std.Agents"),
];

/// Whether `path` is one of the standard library's, there or not.
pub fn is_std_path(path: &str) -> bool {
    path == "Std" || path.starts_with("Std.")
}

/// What is wrong with `using path;`, at `at`, where `path` is under `Std`: `None` if it is
/// one of the standard library's namespaces.
pub fn wrong_using(path: &str, at: Span) -> Option<Diagnostic> {
    if path != "Std" && NAMESPACES.iter().any(|ns| ns.path == path) {
        return None;
    }
    let short = path.strip_prefix("Std.").unwrap_or("");
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let word = |table: &[(&str, &'static str)]| {
        table.iter().find(|(w, _)| same(w, short)).map(|(_, p)| *p)
    };
    let planned = PLANNED
        .iter()
        .find(|(p, ..)| same(p, path) || word(PLANNED_WORDS) == Some(*p));
    if let Some((planned, what, until)) = planned {
        // C0301 with this note, as for anything else that is planned: `cairn test` skips
        // the file and doesn't fail it.
        return Some(
            Diagnostic::error("C0301", format!("`{planned}` isn't there yet"), at)
                .with_label(format!("it will be for {what}"))
                .with_note(crate::codegen::AFTER_V0_1_NOTE)
                .with_note(format!("until then, {until}")),
        );
    }
    let d = Diagnostic::error(
        "C0240",
        format!("the standard library has no namespace `{path}`"),
        at,
    );
    if ALWAYS_THERE.iter().any(|w| same(w, short)) {
        return Some(
            d.with_label("what this would open needs no `using`")
                .with_note("lists, maps, sets, strings, `Option`, `Result`, `Task`, `Console`, `Math`, `Log` and `Assert` are always there")
                .with_certain_fix(
                    "remove the line",
                    vec![Edit {
                        span: at,
                        replacement: String::new(),
                    }],
                ),
        );
    }
    let there: Vec<&'static str> = NAMESPACES
        .iter()
        .filter(|ns| !ns.always)
        .map(|ns| ns.path)
        .collect();
    let near = word(HERE_AS).map(str::to_string).or_else(|| {
        // The part after `Std.` alone: `Std.` would make any two names look near.
        let parts = there.iter().filter_map(|p| p.strip_prefix("Std."));
        suggest(short, parts).map(|n| format!("Std.{n}"))
    });
    let d = d.with_label("not one of them");
    Some(match near {
        Some(n) => d.with_fix(
            format!("change it to `{n}`"),
            vec![Edit {
                span: at,
                replacement: format!("using {n};"),
            }],
        ),
        None => d.with_note(format!("it has {}", quoted(&there))),
    })
}

fn quoted(names: &[&str]) -> String {
    let q: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    match q.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => q.join(""),
    }
}

/// The first file number a namespace has: every project's files come before it.
pub const FIRST_FILE: usize = MAX_USER_FILES;

/// How many there are. The compiler's own tests have one more, which gives them a schema
/// and reads an answer as `Std.Ai` does.
const COUNT: usize = if cfg!(test) { 19 } else { 18 };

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
        names: &[
            "AeadKey",
            "Crypto",
            "CryptoError",
            "Ed25519PublicKey",
            "HmacKey",
            "P256PublicKey",
            "SigningKey",
        ],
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
        names: &["Tools"],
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
        names: &["Llm", "LlmUsed", "ModelError"],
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
    // A model that calls the program's own functions (decision 0125).
    Namespace {
        path: "Std.Agents",
        file: FIRST_FILE + 12,
        src: include_str!("../std/agents.crn"),
        names: &[
            "Agent",
            "AgentError",
            "Chat",
            "ChatPart",
            "Tool",
            "ToolCall",
        ],
        always: false,
    },
    // Those functions, for other people's agents (decision 0127).
    Namespace {
        path: "Std.Mcp",
        file: FIRST_FILE + 13,
        src: include_str!("../std/mcp.crn"),
        names: &["Mcp"],
        always: false,
    },
    // Files, in the folders a run was granted (decision 0132).
    Namespace {
        path: "Std.Fs",
        file: FIRST_FILE + 14,
        src: include_str!("../std/fs.crn"),
        names: &["Fs", "FsError", "FileInfo", "FolderEntry", "Folder"],
        always: false,
    },
    // `args`, `Console.ReadLine()` and `Console.ReadAll()` (decision 0132), which no program
    // names as anything of this file's.
    Namespace {
        path: "Std.Input",
        file: FIRST_FILE + 15,
        src: include_str!("../std/console.crn"),
        names: &[],
        always: true,
    },
    // What an `eval` is written with (decision 0134), which one opens by itself.
    Namespace {
        path: EVALS,
        file: FIRST_FILE + 16,
        src: include_str!("../std/evals.crn"),
        names: &["Dataset", "Score"],
        always: false,
    },
    // Hex and base64 (decision 0150).
    Namespace {
        path: "Std.Encoding",
        file: FIRST_FILE + 17,
        src: include_str!("../std/encoding.crn"),
        names: &["Base64", "Hex"],
        always: false,
    },
    #[cfg(test)]
    Namespace {
        path: "Std.SchemaTest",
        file: FIRST_FILE + 18,
        src: crate::schema::tests::LIBRARY,
        names: &["SchemaTest"],
        always: false,
    },
];

/// The namespace an `eval` opens (decision 0134).
pub const EVALS: &str = "Std.Evals";

/// The type that has what is behind `args`, `Console.ReadLine()` and `Console.ReadAll()`, under
/// the name it is read by (`parsed`), which no program can write.
pub const INPUT: &str = "the library's Input";

/// `let args = ...;`, the statement the entry file has before its own when it reads `args`
/// (decision 0132): the first of `Input.Args`'s, whose type its own check found.
pub fn args_statement() -> Option<&'static crate::syntax::ast::Stmt> {
    let ns = NAMESPACES.iter().find(|ns| ns.path == "Std.Input")?;
    parsed(ns).decls.iter().find_map(|d| {
        let TopDecl::Item(item) = d else { return None };
        let ItemKind::Class(c) = &item.kind else {
            return None;
        };
        c.members.iter().find_map(|m| match &m.kind {
            ItemKind::Function(f) if f.name.name == "Args" => match f.body.as_ref()? {
                FnBody::Block(b) => b.stmts.first(),
                _ => None,
            },
            _ => None,
        })
    })
}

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
    // A dataset's row (decision 0134).
    ("Std.Evals", "Jsonl"),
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
    ("Std.Agents", "Run"),
    ("Std.Agents", "Ask"),
    #[cfg(test)]
    ("Std.SchemaTest", "Of"),
    #[cfg(test)]
    ("Std.SchemaTest", "Read"),
];

/// Whether the method declared at `at` and called `name` is one of `ASKS_FOR`.
pub fn asks_for(at: Span, name: &str) -> bool {
    of_span(at).is_some_and(|ns| ASKS_FOR.contains(&(ns.path, name)))
}

/// What `0.2` calls by another name (decision 0141): a type's case or member, or with no type
/// before it, a type. One with no single new name says what it became.
const RENAMED: &[(&str, &str, &str, &str)] = &[
    ("ModelError", "Spent", "BudgetExceeded", ""),
    ("ToolError", "Malformed", "Mismatch", ""),
    ("HttpError", "Decode", "Mismatch", ""),
    ("HttpResponse", "Status", "StatusCode", ""),
    ("HttpStream", "Status", "StatusCode", ""),
    (
        "DbError",
        "TooLarge",
        "",
        "`TooManyRows`, `TooManyBytes` or `TooMuchMemory`, each with its limit",
    ),
    (
        "",
        "PublicKey",
        "Ed25519PublicKey",
        "`Ed25519PublicKey.ImportRaw(bytes)` makes one, and gives a `Result`: it checks the length",
    ),
];

/// The error of an old name of the library's: `old`, written at `at`, of the type `of`, which
/// is declared at the place beside it.
pub fn renamed(of: Option<(&str, Span)>, old: &str, at: Span) -> Option<Diagnostic> {
    let ty = match of {
        Some((ty, declared)) if is_std(declared) => ty,
        Some(_) => return None,
        None => "",
    };
    let (.., new, note) = RENAMED.iter().find(|r| (r.0, r.1) == (ty, old))?;
    let (code, what) = match ty {
        "" => ("C0201", format!("`{old}`")),
        _ => ("C0203", format!("`{ty}.{old}`")),
    };
    if new.is_empty() {
        return Some(
            Diagnostic::error(code, format!("there is no {what} since `0.2`"), at)
                .with_label(format!("it is {note}")),
        );
    }
    let d = Diagnostic::error(
        code,
        format!("there is no {what} since `0.2`: write `{new}`"),
        at,
    )
    .with_label("its name in a `0.1`")
    .with_certain_fix(
        format!("change it to `{new}`"),
        vec![Edit {
            span: at,
            replacement: new.to_string(),
        }],
    );
    Some(match *note {
        "" => d,
        note => d.with_note(note),
    })
}

/// The methods, and the class whose constructor, whose `model` is a name the host gives one
/// (decision 0114): in a project, one written at the call has to be in its `cairn.toml`
/// (C0308).
pub const NAMES_A_MODEL: &[(&str, &str)] = &[
    ("Std.Ai", "Ask"),
    ("Std.Ai", "Text"),
    ("Std.Ai", "Stream"),
    ("Std.Agents", "Run"),
    ("Std.Agents", "Chat"),
    ("Std.Evals", "Judge"),
];

/// Whether what is declared at `at` and called `name` is one of `NAMES_A_MODEL`.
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

/// Whether the types of the namespace `path` are among `file`'s, which the library's are
/// joined to where a program opens them.
pub fn brings(file: &File, path: &str) -> bool {
    file.decls.iter().any(|d| match d {
        TopDecl::Item(item) => type_ident(&item.kind)
            .is_some_and(|(_, at)| of_span(at).is_some_and(|ns| ns.path == path)),
        _ => false,
    })
}

/// The namespace that declares the type `name`, for an error that says which `using` to add.
pub fn declaring(name: &str) -> Option<&'static Namespace> {
    NAMESPACES.iter().find(|ns| ns.names.contains(&name))
}

/// How the name of a type or function of the library's begins where no program can say it.
pub const UNSAID: &str = "the library's ";

pub fn unsaid(name: &str) -> String {
    format!("{UNSAID}{name}")
}

/// What the member `name` of `def` goes by for code written at `at`: the library's own code
/// means the library's member, whatever a program added by that name (`TypeDef::own`).
pub fn theirs<'a>(def: &TypeDef, name: &'a str, at: Span) -> Cow<'a, str> {
    match is_std(at) && def.own.contains(name) {
        true if def.method(&unsaid(name)).is_some() || def.property(&unsaid(name)).is_some() => {
            Cow::Owned(unsaid(name))
        }
        _ => Cow::Borrowed(name),
    }
}

/// A type as a program would write it: one of the library's that gave way to the program's own
/// is written in full, `Std.Ai.LlmUsed`.
pub fn said_in_full(ty: &str) -> String {
    ADDED.iter().fold(ty.to_string(), |said, (path, name)| {
        said.replace(&unsaid(name), &format!("{path}.{name}"))
    })
}

/// What the type written in full as `path.name` is called here: its name, or, where the
/// program has a type of its own by that name and the library's gave way, what it goes by.
/// `None` for one the namespace doesn't have (decision 0081).
pub fn in_full(path: &str, name: &str, known: impl Fn(&str) -> bool) -> Option<String> {
    let ns = NAMESPACES.iter().find(|ns| ns.path == path)?;
    ns.names.contains(&name).then(|| {
        let gave_way = unsaid(name);
        if ADDED.contains(&(path, name)) && known(&gave_way) {
            gave_way
        } else {
            name.to_string()
        }
    })
}

/// A namespace some of whose types gave way to a program's own, with what is made of it once.
struct Apart {
    ns: Namespace,
    parsed: OnceLock<File>,
    analysis: OnceLock<crate::check::Analysis>,
}

fn apart(is: impl Fn(&Namespace) -> bool, make: impl FnOnce() -> Namespace) -> &'static Apart {
    static ALL: Mutex<Vec<&'static Apart>> = Mutex::new(Vec::new());
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(it) = all.iter().find(|a| is(&a.ns)) {
        return it;
    }
    let it: &'static Apart = Box::leak(Box::new(Apart {
        ns: make(),
        parsed: OnceLock::new(),
        analysis: OnceLock::new(),
    }));
    all.push(it);
    it
}

/// `ns` as a program sees it that declares these types: without those of its own that came
/// later and have the name of one.
fn gives_way(ns: &'static Namespace, declared: &[String]) -> &'static Namespace {
    let goes = |name: &str| ADDED.contains(&(ns.path, name)) && declared.iter().any(|d| d == name);
    if !ns.names.iter().any(|n| goes(n)) {
        return ns;
    }
    let names: Vec<&'static str> = ns.names.iter().copied().filter(|n| !goes(n)).collect();
    let is = |a: &Namespace| a.file == ns.file && a.names == names;
    &apart(is, || Namespace {
        names: names.clone().leak(),
        ..*ns
    })
    .ns
}

/// The one `ns` is, if some of its types gave way.
fn is_apart(ns: &Namespace) -> Option<&'static Apart> {
    let whole = &NAMESPACES[ns.file - FIRST_FILE];
    (ns.names.len() != whole.names.len()).then(|| {
        let is = |a: &Namespace| a.file == ns.file && a.names == ns.names;
        apart(is, || Namespace { ..*ns })
    })
}

/// A namespace's declarations, parsed once.
pub fn parsed(ns: &Namespace) -> &'static File {
    static FILES: [OnceLock<File>; NAMESPACES.len()] =
        [const { OnceLock::new() }; NAMESPACES.len()];
    let kept = match is_apart(ns) {
        Some(it) => &it.parsed,
        None => &FILES[ns.file - FIRST_FILE],
    };
    kept.get_or_init(|| {
        let base = file_base(ns.file);
        let (file, _) = crate::syntax::parse_file_at(ns.src, base);
        let own: Vec<&str> = types(&file)
            .filter(|(name, _)| !ns.names.contains(name))
            .chain(functions(&file).filter(|(_, public)| !public))
            .map(|(name, _)| name)
            .collect();
        let (file, diags) = crate::syntax::parse_file_with(ns.src, base, &|name| {
            own.contains(&name).then(|| unsaid(name))
        });
        debug_assert!(diags.is_empty(), "{}: {diags:?}", ns.path);
        file
    })
}

/// The types `file` declares, and whether each is `public`.
fn types(file: &File) -> impl Iterator<Item = (&str, bool)> {
    file.decls.iter().filter_map(|d| match d {
        TopDecl::Item(item) => Some((type_name(&item.kind)?, item.public)),
        _ => None,
    })
}

/// The same of its functions, those bound to the loader's JavaScript included.
fn functions(file: &File) -> impl Iterator<Item = (&str, bool)> {
    file.decls.iter().filter_map(|d| match d {
        TopDecl::Item(item) => match &item.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => {
                Some((f.name.name.as_str(), item.public))
            }
            _ => None,
        },
        _ => None,
    })
}

/// The program's own type that keeps it from having `ns`, by its short name: one with the
/// name of a type there (`opened_directly`). `declared` is every type the check knows of.
pub fn kept_out_by<'a>(
    ns: &Namespace,
    declared: impl Iterator<Item = &'a String>,
) -> Option<&'a str> {
    let mut own: Vec<&str> = declared.map(|n| crate::project::short(n)).collect();
    own.sort_unstable();
    own.into_iter()
        .find(|name| ns.names.contains(name) && !ADDED.contains(&(ns.path, *name)))
}

/// What to say of `name`, a type of `ns`, in a program that doesn't have `ns`: the line
/// that opens it, or, where one of the program's own types keeps it out, which.
pub fn not_opened<'a>(
    d: Diagnostic,
    ns: &Namespace,
    name: &str,
    file: Span,
    declared: impl Iterator<Item = &'a String> + Clone,
) -> Diagnostic {
    let gave_way = ADDED.contains(&(ns.path, name))
        && declared.clone().any(|n| crate::project::short(n) == name);
    // Where another file has it open, its types are among those declared, and nothing keeps
    // it out: the `Agent` there is the library's own. A project's have their namespace on.
    let open_elsewhere = declared.clone().any(|n| n == name);
    let kept_out = kept_out_by(ns, declared).filter(|_| !open_elsewhere);
    // A file with an eval has these already, and opening them does nothing for one without.
    if ns.path == EVALS {
        if let Some(own) = kept_out {
            return d
                .with_label(format!("`{name}` is what an `eval` is written with"))
                .with_note(format!("so is `{own}`, and a program that declares one of its own can't have an eval: call yours something else"));
        }
        return d
            .with_label(format!("`{name}` is for an `eval`, and this isn't in one"))
            .with_note("`cairn eval` reads the dataset and adds up the scores, and a program or a test has neither: a function gives its answer, and the eval that calls it scores it");
    }
    let d = d.with_label(format!("`{name}` is in `{}`", ns.path));
    if gave_way {
        return d.with_note(format!(
            "a file of this program declares a `{name}` of its own, so the library's is only written in full: `{}.{name}`",
            ns.path
        ));
    }
    match kept_out {
        Some(own) => d.with_note(format!(
            "`{}` has a type `{own}` too, and a program that declares one of its own can't open it: call yours something else",
            ns.path
        )),
        None => d.with_certain_fix(
            format!("add `using {};` at the top of the file", ns.path),
            vec![Edit {
                span: file,
                replacement: format!("using {};\n", ns.path),
            }],
        ),
    }
}

/// A namespace's own check, made once: what its declarations are, and the types of its
/// bodies, which the code generator takes when it compiles them with a program.
pub fn analysis(ns: &Namespace) -> &'static crate::check::Analysis {
    static MADE: [OnceLock<crate::check::Analysis>; NAMESPACES.len()] =
        [const { OnceLock::new() }; NAMESPACES.len()];
    let kept = match is_apart(ns) {
        Some(it) => &it.analysis,
        None => &MADE[ns.file - FIRST_FILE],
    };
    kept.get_or_init(|| crate::check::analyze_in(parsed(ns), ns.src, file_base(ns.file), None))
}

/// The namespaces `files` open with `using`, in the order of `NAMESPACES`, less any whose
/// types the program declares itself: the ones whose types a file may name.
pub fn opened_directly<'a>(files: impl IntoIterator<Item = &'a File>) -> Vec<&'static Namespace> {
    let files: Vec<&File> = files.into_iter().collect();
    let mut paths = Vec::new();
    for d in files.iter().flat_map(|f| &f.decls) {
        match d {
            TopDecl::Using(path, _) => paths.push(path.to_string()),
            TopDecl::Item(item) if matches!(item.kind, ItemKind::Eval(_)) => {
                paths.push(EVALS.to_string());
            }
            _ => {}
        }
    }
    let declared = declared(&files);
    NAMESPACES
        .iter()
        .filter(|ns| ns.always || paths.iter().any(|p| p == ns.path))
        .map(|ns| gives_way(ns, &declared))
        .filter(|ns| !ns.names.iter().any(|n| declared.iter().any(|d| d == n)))
        .collect()
}

/// The short names of the types these files declare: a project's are under their full names.
fn declared(files: &[&File]) -> Vec<String> {
    files
        .iter()
        .flat_map(|f| types(f))
        .map(|(name, _)| crate::project::short(name).to_string())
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
    let declared = declared(&files);
    let mut all = opened_directly(files);
    let mut at = 0;
    while at < all.len() {
        for ns in opened_directly(std::iter::once(parsed(all[at]))) {
            // One every program opens comes along only where it is named: a program with a
            // `ToolError` of its own hasn't opened the language's, and `Secret`, which
            // doesn't mention it, mustn't bring it back.
            let wanted = !ns.always || mentions(all[at].src, ns.names);
            if wanted && !all.iter().any(|x| x.file == ns.file) && !own.contains(&ns.file) {
                all.push(gives_way(&NAMESPACES[ns.file - FIRST_FILE], &declared));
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
    type_ident(kind).map(|(name, _)| name)
}

/// `file`'s declarations, with those of the namespaces in `used` in front.
pub fn joined(file: &File, used: &[&Namespace]) -> File {
    let mut decls: Vec<TopDecl> = used
        .iter()
        .flat_map(|ns| parsed(ns).decls.iter().cloned())
        .collect();
    decls.extend(file.decls.iter().cloned());
    decls.extend(super::tool::records(file.decls.iter()));
    File { decls }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::ast::TypeKind;

    /// The records a program can read the fields of, with the fields they had when `0.2` came
    /// out. **Never change a line of it**: a field that is added goes last and is optional,
    /// `int? Extra = None`, so that what makes one still builds and JSON written before still
    /// reads (decision 0141). A new record gets a line of its own.
    const RECORDS: &[(&str, &[&str])] = &[
        ("Click", &["X", "Y", "Shift", "Ctrl", "Alt", "Meta"]),
        ("FileInfo", &["Size", "Changed", "IsFolder"]),
        ("FolderEntry", &["Name", "IsFolder"]),
        ("JsonError", &["Path", "Wanted", "Found"]),
        ("KeyPress", &["Key", "Shift", "Ctrl", "Alt", "Meta"]),
        ("LlmUsed", &["Calls", "Tokens", "Dollars"]),
        ("ServerEvent", &["Data", "Event", "Id"]),
        ("Submit", &["Names", "Values"]),
        ("TimedOut", &["After"]),
        ("ToolCall", &["Tool", "Arguments"]),
    ];

    #[test]
    fn a_record_of_the_librarys_grows_at_its_end() {
        let mut found = Vec::new();
        for ns in &NAMESPACES {
            for decl in &parsed(ns).decls {
                let TopDecl::Item(item) = decl else { continue };
                let ItemKind::Record(r) = &item.kind else {
                    continue;
                };
                if !item.public || item.opaque {
                    continue;
                }
                let name = r.name.name.as_str();
                found.push(name.to_string());
                let Some((_, had)) = RECORDS.iter().find(|(n, _)| *n == name) else {
                    panic!("`{name}` is new: give it a line in RECORDS, with its fields");
                };
                let now: Vec<&str> = r.params.iter().map(|p| p.name.name.as_str()).collect();
                assert_eq!(&now[..had.len()], *had, "the fields `{name}` came with");
                for added in &r.params[had.len()..] {
                    let field = &added.name.name;
                    let optional = (added.ty.as_ref())
                        .is_some_and(|t| matches!(t.kind, TypeKind::Optional(_)));
                    assert!(
                        optional && added.default.is_some(),
                        "`{name}.{field}` has to be optional, with `= None`"
                    );
                }
            }
        }
        found.sort();
        let listed: Vec<&str> = RECORDS.iter().map(|(n, _)| *n).collect();
        assert_eq!(found, listed, "a record that went away");
        // The language's own.
        let error = super::super::symbols::js_error_def();
        let ctor = error.ctor.unwrap();
        assert_eq!(ctor[0].name, "Name");
        assert_eq!(ctor[1].name, "Message");
        assert!(ctor[2..].iter().all(|p| p.default.is_some()));
    }

    /// A `using` under `Std` opens a namespace that is there, or says which kind of missing
    /// it is.
    #[test]
    fn a_using_of_the_standard_library_is_checked() {
        let said = |path: &str| wrong_using(path, Span::at(0));
        for ns in NAMESPACES.iter().filter(|ns| ns.path != "Std") {
            assert_eq!(said(ns.path), None);
        }
        let fix = |path: &str| {
            let d = said(path).unwrap();
            (
                d.code,
                d.fixes.first().map(|f| (f.message.clone(), f.certain)),
            )
        };
        assert_eq!(
            fix("Std.Jsn"),
            ("C0240", Some(("change it to `Std.Json`".into(), false)))
        );
        assert_eq!(
            fix("Std.DateTime"),
            ("C0240", Some(("change it to `Std.Time`".into(), false)))
        );
        assert_eq!(
            fix("Std.Collections"),
            ("C0240", Some(("remove the line".into(), true)))
        );
        assert_eq!(
            fix("Std.Sqlite"),
            ("C0240", Some(("change it to `Std.Db`".into(), false)))
        );
        assert_eq!(fix("Std.Banana"), ("C0240", None));
        assert_eq!(fix("Std"), ("C0240", None));
        for path in ["Std.Kv", "Std.Cache"] {
            let d = said(path).unwrap();
            assert!(crate::codegen::later_phase_gap(&d), "{path}: {d:?}");
            assert!(d.fixes.is_empty(), "{path}");
        }
        assert_eq!(
            said("Std.Cache").unwrap().message,
            "`Std.Kv` isn't there yet"
        );
        assert_eq!(
            fix("Std.IO"),
            ("C0240", Some(("change it to `Std.Fs`".into(), false)))
        );
        // One that has been built comes off the list of those that aren't there.
        for (path, ..) in PLANNED {
            assert!(NAMESPACES.iter().all(|ns| ns.path != *path), "{path}");
        }
    }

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
    /// A program carries only what it calls of the library, so nothing else would say that a
    /// function here can't be compiled.
    #[test]
    fn every_function_of_every_namespace_compiles() {
        for ns in &NAMESPACES {
            let text = format!("using {};\n", ns.path);
            let (file, _) = crate::syntax::parse_file(&text);
            let a = crate::check::analyze(&file, &text);
            let made = crate::codegen::compile_whole_library(&file, &a);
            let said = made
                .as_ref()
                .err()
                .into_iter()
                .flatten()
                .map(|d| &d.message);
            assert!(made.is_ok(), "{}: {:?}", ns.path, said.collect::<Vec<_>>());
        }
    }

    #[test]
    fn no_namespace_has_the_number_that_means_no_file() {
        for (i, ns) in NAMESPACES.iter().enumerate() {
            assert_eq!(ns.file, FIRST_FILE + i, "{}", ns.path);
            assert!(ns.file < crate::diag::MAX_PROJECT_FILES - 1, "{}", ns.path);
        }
    }

    /// A type a later release added gives way to a program's own of the name, so no other
    /// namespace may mean it by that name: it would mean the program's.
    #[test]
    fn no_other_namespace_names_a_type_that_gives_way() {
        for (path, name) in ADDED {
            let its = NAMESPACES.iter().find(|ns| ns.path == *path);
            assert!(its.is_some_and(|ns| ns.names.contains(name)));
            for ns in NAMESPACES.iter().filter(|ns| ns.path != *path) {
                let code = ns.src.lines().map(|l| l.split("//").next().unwrap_or(""));
                let mut words = code.flat_map(|l| l.split(|c: char| !c.is_alphanumeric()));
                assert!(!words.any(|w| w == *name), "{} names `{name}`", ns.path);
            }
        }
    }

    /// The types each namespace lists are its file's `public` ones, so a program that opens
    /// it sees exactly those, and "add `using`" names the right one. The others, and the
    /// library's own functions, can't be written: a program may have an `AgentStep` of its
    /// own, and can't make the library's.
    #[test]
    fn each_namespace_lists_the_types_it_declares() {
        for ns in &NAMESPACES {
            let hidden = |name: &str| name.starts_with("the library's ");
            let mut all = types(parsed(ns)).chain(functions(parsed(ns)));
            assert!(all.all(|(name, public)| public != hidden(name)));
            let mut declared: Vec<&str> = types(parsed(ns))
                .filter(|(_, public)| *public)
                .map(|(name, _)| name)
                .collect();
            declared.sort();
            let mut listed = ns.names.to_vec();
            listed.sort();
            assert_eq!(declared, listed, "{}", ns.path);
        }
    }
}
