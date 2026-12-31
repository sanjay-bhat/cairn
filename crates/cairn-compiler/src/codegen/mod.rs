//! Code generation: WebAssembly output.
//!
//! Phase 1 compiles the scalar core of the language: `bool`, `byte`, `int`, `long`,
//! `float`, `double`, functions, locals, `if`, `match` on numbers, `while`, `for`, `foreach`
//! over a range, and enough of `string` to print results. Phase 2 adds data on the Wasm GC
//! heap: records, classes, enums and tuples (`objects.rs`). Anything else is reported as
//! C0301 with the phase that brings it. Decision 0013 explains the choices.
//!
//! The generator works straight from the syntax tree and the checker's types (`Analysis`):
//! there's no intermediate representation yet. Function and global indices are virtual while
//! bodies are generated, because imports must come first in Wasm's index spaces and we only
//! know which imports a program needs once its code is generated. `finish` renumbers them.

mod buffers;
mod closures;
mod db;
mod deques;
mod externs;
pub mod limits;
pub mod lines;
mod list_fns;
mod lists;
mod logs;
mod maps;
mod objects;
mod runtime;
mod strings;
mod tasks;

use crate::check::consts::Value;
use crate::check::symbols::{DefKind, Symbols};
use crate::check::ty::{Ty, PRIMITIVE_NAMES};
use crate::check::{Analysis, Types};
use crate::diag::{Diagnostic, SourceFile, Span};
use crate::syntax::ast::*;
use crate::syntax::walk::operands;
use objects::{GcDef, GcKey, Member, TypeAst};
use runtime::{Helper, Import};
use std::collections::HashMap;
use std::rc::Rc;
use wasm_encoder::{
    BlockType, CodeSection, CompositeInnerType, CompositeType, ConstExpr, ElementSection, Elements,
    EntityType, ExportKind, ExportSection, FuncType, Function, FunctionSection, GlobalSection,
    GlobalType, HeapType, ImportSection, Instruction, Module, NameMap, NameSection, RefType,
    StructType, SubType, TypeSection, ValType,
};

pub use runtime::{db_command, loader_js, loader_js_for};

/// A `test` block in a module built by `compile_tests`.
#[derive(Clone, Debug, PartialEq)]
pub struct TestInfo {
    pub name: String,
    /// The function to call to run it.
    pub export: String,
    /// Where the block starts in the source.
    pub offset: u32,
    /// The function to call first, on the fresh copy of the program the test gets: it
    /// makes the top-level `let`s the test can see. `None` if there are none to make.
    pub setup: Option<String>,
    /// The capabilities its `[Allow(...)]` asks for. Whoever runs it grants them, or
    /// doesn't run it (decision 0063).
    pub allows: Vec<String>,
    /// The file its `[Replay(...)]` names, where a model's answers come from (decision 0115).
    pub replay: Option<String>,
    /// What it asks for, where it is an `eval` and not a `test` (decision 0134).
    pub eval: Option<EvalInfo>,
    /// `[Hostile(runs: 500)]`: how often it runs with a model that was taken over.
    pub hostile: Option<u32>,
}

/// What an `eval` says of itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EvalInfo {
    /// `[Pass(min: 0.9)]`: the least its average may be.
    pub min: Option<f64>,
    /// `[Runs(5)]`: how often each row is asked.
    pub runs: u32,
}

/// A `test` or an `eval`, as it is compiled.
#[derive(Clone, Copy)]
enum Tried<'a> {
    Test(&'a TestDecl),
    Eval(&'a EvalDecl),
}

/// A module built for `cairn test`, and the tests in it.
pub type TestBuild = (Vec<u8>, Vec<TestInfo>);

/// The WebAssembly module for a program, or the reasons it can't be built yet.
///
/// With `source`, the module also says which line each instruction came from (the
/// `cairn.lines` section), so a panic's stack can name lines.
pub fn compile_from(
    file: &File,
    analysis: &Analysis,
    source: &SourceFile,
) -> Result<Vec<u8>, Vec<Diagnostic>> {
    compile_with(file, analysis, false, Some(source)).map(|(bytes, _)| bytes)
}

/// The same, without the lines.
pub fn compile(file: &File, analysis: &Analysis) -> Result<Vec<u8>, Vec<Diagnostic>> {
    compile_with(file, analysis, false, None).map(|(wasm, _)| wasm)
}

/// The module for a program that counts its steps (decision 0093), with its lines: one at
/// each entry to a function or lambda it wrote, and one at each turn of a loop it wrote.
/// It exports `cairn.steps`, the steps left, which its host sets.
pub fn compile_counting(
    file: &File,
    analysis: &Analysis,
    source: &SourceFile,
) -> Result<Vec<u8>, Vec<Diagnostic>> {
    compile_options(file, analysis, false, Some(source), true).map(|(bytes, _)| bytes)
}

/// The module `cairn test` runs: the program's top-level `let`s are its entry (other
/// statements and `Main` are left out), and each `test` block is an exported function.
pub fn compile_tests(
    file: &File,
    analysis: &Analysis,
    source: Option<&SourceFile>,
) -> Result<TestBuild, Vec<Diagnostic>> {
    compile_with(file, analysis, true, source)
}

/// A project to build (decision 0039).
pub struct Whole<'a> {
    /// Every file's declarations under their full names, and the entry file's statements.
    pub file: &'a File,
    /// The types the checker gave every file's expressions, together.
    pub types: &'a Types,
    pub syms: &'a Symbols,
    /// What each file's functions touch and call.
    pub(crate) kept: Vec<&'a crate::check::state_report::Kept>,
    pub names: &'a crate::project::Names,
    /// The number of the entry file, if the project has one.
    pub entry: Option<usize>,
    /// The project's root namespace.
    pub root: &'a str,
    /// The project's constants, worked out (`check::consts`), by full name.
    pub consts: &'a HashMap<String, Value>,
    /// Each file's text and name, by its number, for the module's table of lines. Empty
    /// for a module without one.
    pub sources: &'a [SourceFile],
    /// The package's name and version, for its log records.
    pub package: Option<&'a (String, String)>,
    /// `[log]`'s settings, and whether this is a release build (decision 0087).
    pub log: &'a crate::project::LogSettings,
    /// The project's database, whose migrations the module names (decision 0113).
    pub database: Option<&'a crate::migrations::Database>,
    /// Whether the module counts its steps (decision 0093).
    pub steps: bool,
    /// The most linear memory it may have, in pages, when its host set one.
    pub memory_pages: Option<u32>,
}

/// The module for a whole project: every file's code in one, the entry file's statements
/// its entry. With `tests`, the module `cairn test` runs.
///
pub fn compile_project(whole: &Whole, tests: bool) -> Result<TestBuild, Vec<Diagnostic>> {
    crate::with_big_stack(|| {
        let mut m = Gen::new(whole.file, whole.types, whole.syms);
        m.test_mode = tests;
        m.steps = whole.steps;
        m.memory_pages = whole.memory_pages;
        m.names = Some(whole.names);
        m.kept = whole.kept.clone();
        m.consts = Some(whole.consts);
        m.sources = whole.sources;
        m.root = whole.root.to_string();
        m.package = whole.package.cloned();
        m.database = whole.database;
        m.log_crumbs = whole.log.crumbs;
        if whole.log.building_release {
            m.log_release = whole.log.release.clone();
        }
        // With no entry file, no file's spans are the entry's.
        m.entry_at = Span::at(crate::diag::file_base(
            whole.entry.unwrap_or(crate::diag::MAX_PROJECT_FILES - 1),
        ));
        finish_program(m)
    })
}

fn compile_with(
    file: &File,
    analysis: &Analysis,
    tests: bool,
    source: Option<&SourceFile>,
) -> Result<TestBuild, Vec<Diagnostic>> {
    compile_options(file, analysis, tests, source, false)
}

fn compile_options(
    file: &File,
    analysis: &Analysis,
    tests: bool,
    source: Option<&SourceFile>,
    steps: bool,
) -> Result<TestBuild, Vec<Diagnostic>> {
    crate::with_big_stack(|| {
        // The standard library's namespaces the program opens are compiled with it: their
        // declarations joined to its, and their bodies' types from their own check.
        let opened = crate::check::std_ns::opened(std::iter::once(file));
        let joined;
        let mut types;
        let (file, types) = if opened.is_empty() {
            (file, &analysis.types)
        } else {
            joined = crate::check::std_ns::joined(file, &opened);
            types = crate::check::Types::default();
            types.absorb(&analysis.types);
            for ns in &opened {
                types.absorb(&crate::check::std_ns::analysis(ns).types);
            }
            (&joined, &types)
        };
        let mut m = Gen::new(file, types, &analysis.syms);
        m.test_mode = tests;
        m.steps = steps;
        m.sources = source.map(std::slice::from_ref).unwrap_or(&[]);
        m.kept = vec![&analysis.state];
        finish_program(m)
    })
}

/// The module of a program with all of each standard library file it opens, called or not.
#[cfg(test)]
pub(crate) fn compile_whole_library(
    file: &File,
    analysis: &Analysis,
) -> Result<Vec<u8>, Vec<Diagnostic>> {
    crate::with_big_stack(|| {
        let opened = crate::check::std_ns::opened(std::iter::once(file));
        let joined = crate::check::std_ns::joined(file, &opened);
        let mut types = crate::check::Types::default();
        types.absorb(&analysis.types);
        for ns in &opened {
            types.absorb(&crate::check::std_ns::analysis(ns).types);
        }
        let mut m = Gen::new(&joined, &types, &analysis.syms);
        m.whole_library = true;
        m.kept = vec![&analysis.state];
        finish_program(m).map(|(bytes, _)| bytes)
    })
}

/// Generates the program and checks what came out.
fn finish_program(mut m: Gen) -> Result<TestBuild, Vec<Diagnostic>> {
    {
        m.program();
        if m.diags.is_empty() {
            m.made_too_wide();
            m.hold_packages();
        }
        if !m.diags.is_empty() {
            let mut diags = m.diags;
            diags.sort_by_key(|d| d.span.start);
            return Err(diags);
        }
        if let Some(k) = m
            .func_keys
            .iter()
            .find(|k| !k.is_import() && !m.bodies.contains_key(k))
        {
            return Err(vec![internal_error(&format!(
                "no code was generated for {k:?}"
            ))]);
        }
        let tests = m.tests.clone();
        let bytes = m.finish();
        if let Err(e) = validate(&bytes) {
            return Err(vec![internal_error(&format!(
                "the generated WebAssembly is invalid: {e}"
            ))]);
        }
        Ok((bytes, tests))
    }
}

fn internal_error(detail: &str) -> Diagnostic {
    Diagnostic::error(
        "C0399",
        format!("internal compiler error: {detail}"),
        Span::new(0, 0),
    )
    .with_note("this is a bug in Cairn; please report it with the program that caused it")
}

/// Checks a module with the same rules as the engines that will run it.
pub fn validate(bytes: &[u8]) -> Result<(), String> {
    wasmparser::Validator::new()
        .validate_all(bytes)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Lowercase name of the exported entry point that runs the top-level statements or `Main`.
pub const ENTRY: &str = "main";

/// The global a module built to count steps exports (decision 0093): the steps left, which
/// its host sets before calling in. When it is zero, the next step stops the program.
pub const STEPS: &str = "cairn.steps";

/// The global that says how many of the top-level `let`s have been given their values, in
/// order: a `public` function that needs one isn't let in before (decision 0119).
pub const SET: &str = "cairn.set";

/// Whether a module built by `compile` has something to run: top-level statements or `Main`.
pub fn has_entry(wasm: &[u8]) -> bool {
    wasmparser::Parser::new(0).parse_all(wasm).any(|p| match p {
        Ok(wasmparser::Payload::ExportSection(s)) => {
            s.into_iter().any(|e| e.is_ok_and(|e| e.name == ENTRY))
        }
        _ => false,
    })
}

/// The `public` functions of a program with nothing to run that JavaScript isn't offered,
/// each with why, from the last line of its `cairn.exports` section.
pub fn left_out(wasm: &[u8]) -> Vec<(String, String)> {
    let Some(last) = exports_lines(wasm)
        .last()
        .and_then(|l| crate::json::parse(l).ok())
    else {
        return Vec::new();
    };
    last.get("left")
        .as_array()
        .iter()
        .filter_map(|pair| match pair.as_array() {
            [n, why] => Some((n.as_str()?.to_string(), why.as_str()?.to_string())),
            _ => None,
        })
        .collect()
}

/// Whether JavaScript can import anything of a program.
pub fn for_import_any(wasm: &[u8]) -> bool {
    exports_lines(wasm).len() > 1
}

/// What `cairn build` says of a program with nothing to run: what it is for, and which of
/// its `public` functions JavaScript can't have.
pub fn for_import(wasm: &[u8]) -> String {
    /// How many functions are named before the rest are counted.
    const NAMED: usize = 5;
    let left = left_out(wasm);
    let offered = exports_lines(wasm).len() > 1;
    let mut named: Vec<String> = left
        .iter()
        .take(NAMED)
        .map(|(n, why)| format!("`{n}` ({why})"))
        .collect();
    if left.len() > NAMED {
        named.push(format!("{} more", left.len() - NAMED));
    }
    let rest = match (offered, named.is_empty()) {
        (true, true) => "JavaScript can import its `public` functions.".to_string(),
        (true, false) => format!(
            "JavaScript can import its `public` functions, except {}.",
            named.join(", ")
        ),
        (false, false) => format!(
            "JavaScript can't import what it makes `public`: {}.",
            named.join(", ")
        ),
        (false, true) => "and it has no `public` function for JavaScript to import.".to_string(),
    };
    let join = if rest.starts_with("and ") { "," } else { ";" };
    format!("It has no top-level statements or `Main`, so there's nothing to run{join} {rest}")
}

/// What a module built by `compile` needs of its host (decision 0046), as its
/// `cairn.needs` section lists it. The loader reads the same section before it starts the
/// program.
pub fn needs(wasm: &[u8]) -> Vec<String> {
    section_lines(wasm, tasks::NEEDS)
}

/// The `cairn.needs` section for `names`, to put at the end of a module that lost its own
/// (an optimiser may drop a section it doesn't know).
pub fn needs_section(names: &[String]) -> Vec<u8> {
    lines_of(tasks::NEEDS, names)
}

/// A custom section that is a list of names, one to a line.
fn lines_of(section: &str, names: &[String]) -> Vec<u8> {
    use wasm_encoder::Section;
    let text: String = names.iter().map(|n| format!("{n}\n")).collect();
    let mut out = Vec::new();
    wasm_encoder::CustomSection {
        name: section.into(),
        data: text.into_bytes().into(),
    }
    .append_to(&mut out);
    out
}

/// The section that lists the capabilities a program declares (chapter 3), which its host
/// grants or refuses before any of it runs (decision 0063).
pub const USES: &str = "cairn.uses";

/// The capabilities a module built by `compile` declares, as its `cairn.uses` section
/// lists them.
pub fn declared_uses(wasm: &[u8]) -> Vec<String> {
    section_lines(wasm, USES)
}

/// The section that says, for each capability the program declares that its project
/// declared (decision 0093), the capability of the language it is a narrower one of, one
/// to a line: `Tracker.Search Tool`. So a host that grants `Tool` covers it.
pub const PARENTS: &str = "cairn.parents";

/// The `cairn.parents` section's lines.
pub fn parents_lines(wasm: &[u8]) -> Vec<String> {
    section_lines(wasm, PARENTS)
}

/// What each capability a module declares is a narrower one of, from its `cairn.parents`.
pub fn declared_parents(wasm: &[u8]) -> crate::check::ty::Declared {
    crate::check::ty::Declared(
        parents_lines(wasm)
            .iter()
            .filter_map(|l| l.split_once(' '))
            .map(|(n, p)| (n.to_string(), p.to_string()))
            .collect(),
        Vec::new(),
    )
}

/// The `cairn.parents` section, for a module that lost its own.
pub fn parents_section(lines: &[String]) -> Vec<u8> {
    lines_of(PARENTS, lines)
}

/// The `cairn.externs` section's lines, and the section again for a module that lost it.
/// The lines of a module's `cairn.exports` section.
pub fn exports_lines(wasm: &[u8]) -> Vec<String> {
    section_lines(wasm, EXPORTS)
}

pub fn externs_lines(wasm: &[u8]) -> Vec<String> {
    section_lines(wasm, EXTERNS)
}

pub fn externs_section(lines: &[String]) -> Vec<u8> {
    lines_of(EXTERNS, lines)
}

/// The `cairn.logs` section's lines (decision 0073), and the section again for a module
/// that lost it to `wasm-opt`.
pub fn logs_lines(wasm: &[u8]) -> Vec<String> {
    section_lines(wasm, logs::LOGS)
}

pub fn logs_section(lines: &[String]) -> Vec<u8> {
    lines_of(logs::LOGS, lines)
}

/// The name of the section that says how each type read or written as JSON is laid out
/// (decision 0078), its lines, and the section again for a module that lost it.
pub const JSON: &str = "cairn.json";

pub fn json_lines(wasm: &[u8]) -> Vec<String> {
    section_lines(wasm, JSON)
}

pub fn json_section(lines: &[String]) -> Vec<u8> {
    lines_of(JSON, lines)
}

/// The statements a module asks its database, and the migrations they were checked against
/// (decision 0113).
pub fn db_lines(wasm: &[u8]) -> Vec<String> {
    section_lines(wasm, db::DB)
}

pub fn db_section(lines: &[String]) -> Vec<u8> {
    lines_of(db::DB, lines)
}

/// The JavaScript modules a module's `extern`s bind, each once, in order: what its host has
/// to hand it (decision 0063).
pub fn extern_modules(wasm: &[u8]) -> Vec<String> {
    // The loader's own (`cairn:http`) are its to supply, not the host's.
    let mut out = extern_modules_all(wasm);
    out.retain(|m| !m.starts_with("cairn:"));
    out
}

/// Whether a built module uses files (decision 0132), so that whoever starts it says where
/// its paths start from, and what it may never write to.
pub fn uses_files(wasm: &[u8]) -> bool {
    extern_modules_all(wasm).iter().any(|m| m == "cairn:files")
}

pub(crate) fn extern_modules_all(wasm: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // Every module a line names: a binding's own, a member's class's (`classModule`), and on
    // the last line each `extern class`'s. (A quote inside a name is written `\"`, so the
    // text looked for is never part of one.)
    let lines = externs_lines(wasm);
    let found = lines.iter().flat_map(|line| {
        ["\"module\":\"", "\"classModule\":\""]
            .into_iter()
            .flat_map(move |key| {
                line.match_indices(key)
                    .map(move |(at, _)| &line[at + key.len()..])
            })
    });
    for rest in found {
        // A JSON string, as `externs::json_str` wrote it.
        let mut name = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).collect();
                        name.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
                    }
                    Some(c) => name.push(c),
                    None => break,
                },
                c => name.push(c),
            }
        }
        if !name.is_empty() && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// The `cairn.uses` section for `names`, for a module that lost its own.
pub fn uses_section(names: &[String]) -> Vec<u8> {
    lines_of(USES, names)
}

fn section_lines(wasm: &[u8], section: &str) -> Vec<String> {
    wasmparser::Parser::new(0)
        .parse_all(wasm)
        .filter_map(|p| match p {
            Ok(wasmparser::Payload::CustomSection(s)) if s.name() == section => {
                Some(String::from_utf8_lossy(s.data()).into_owned())
            }
            _ => None,
        })
        .flat_map(|text| {
            text.lines()
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Whether a module built by `compile` can wait (decision 0047): it starts a task or
/// awaits one, so it runs only on a host that can pause WebAssembly for a promise.
pub fn waits(wasm: &[u8]) -> bool {
    needs(wasm).iter().any(|n| n == tasks::WAITING)
}

// ---------------------------------------------------------------------------- index spaces

impl FuncKey {
    /// Imported from the host: numbered before every function the module defines.
    fn is_import(&self) -> bool {
        matches!(self, FuncKey::Import(_) | FuncKey::Extern(_))
    }
}

/// An `extern`'s import: what the loader binds it to and holds it to (decision 0069).
#[derive(Clone)]
struct ExternImport {
    /// The function's full name: the import's own name, and what a panic says.
    name: String,
    binds: crate::check::externs::Extern,
    /// For a member of an `extern class`, the constructor its class names (decision 0085).
    host: Option<crate::check::externs::Host>,
    /// How each parameter crosses, and the result, as JSON descriptors (`externs.rs`).
    params: Vec<String>,
    ret: String,
    sig: Sig,
    /// An `async extern`: its import takes the task that waits first, and the loader pauses
    /// that task until the promise settles or the task is cancelled (decision 0078).
    is_async: bool,
    /// One of the four imports a stream from the host is made of (decision 0085): `"open"`
    /// calls the JavaScript function and keeps what it gives, `"next"` waits for an item,
    /// `"take"` hands it over with a result's checks, `"close"` tells the iterator it's done.
    stream: Option<&'static str>,
    /// The limit it is held to, for code of a package (`limits.rs`).
    limit: Option<usize>,
}

/// One of a host stream's imports: its name, parameters' and result's descriptors, its
/// signature, whether it pauses, and which it is (decision 0085).
type StreamPart = (String, Vec<String>, String, Sig, bool, &'static str);

/// The `cairn.externs` section: a line of JSON for each `extern` (`name`, `module`, `js`,
/// `params` and `ret`, each type as a descriptor), and a last line with `types`, the records
/// and enums the descriptors name. Read by the loader (decision 0069).
pub const EXTERNS: &str = "cairn.externs";

/// The `cairn.exports` section: a line of JSON for each `public` function the host is
/// offered checked (`name`, as the host sees it; `export`, the adapter that takes and
/// gives the plain form; `params` and `names`; `ret`; `async`), and a last line with
/// `types`, as `cairn.externs` has (decisions 0049 and 0086). `reads` names the last top-level
/// value the function needs, and which `let` gives it (decision 0119). In a program with nothing to
/// run, which is there for JavaScript to import, the last line also has `left`: each
/// `public` function it isn't offered, and why.
pub const EXPORTS: &str = "cairn.exports";

/// Whether a value of `t` crosses as itself, a number, a `bool` or a string, or in the
/// plain form of `externs.rs`, as an `externref`.
/// The language's `JsError`, parsed once from its source.
fn js_error_file() -> &'static crate::syntax::ast::File {
    static FILE: std::sync::OnceLock<crate::syntax::ast::File> = std::sync::OnceLock::new();
    FILE.get_or_init(|| crate::syntax::parse_file(crate::check::symbols::JS_ERROR_SOURCE).0)
}

/// The language's `Patch<T>`, the same way.
fn patch_file() -> &'static crate::syntax::ast::File {
    static FILE: std::sync::OnceLock<crate::syntax::ast::File> = std::sync::OnceLock::new();
    FILE.get_or_init(|| crate::syntax::parse_file(crate::check::symbols::PATCH_SOURCE).0)
}

fn crosses_as_itself(t: &Ty) -> bool {
    matches!(
        t,
        Ty::Int | Ty::Byte | Ty::Long | Ty::Float | Ty::Double | Ty::Bool | Ty::Str | Ty::Void
    )
}

/// A function before it has its final index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum FuncKey {
    Import(Import),
    /// An `extern`'s JavaScript function, by its position in `Gen::externs` (decision 0069).
    Extern(u32),
    Helper(Helper),
    /// A top-level function, by its position in `Gen::fns`.
    User(usize),
    /// The top-level statements.
    Main,
    /// In a project built for its tests: the top-level `let`s of one file, by the file's
    /// number. A test starts from its own file's, and no other's (decision 0039).
    Setup(u32),
    /// A method, property, constructor, or generated equality or printing function, by its
    /// position in `Gen::members`.
    Member(u32),
    /// The copy of one of the library's functions, by its number, that code under a limit
    /// calls, by the limit's (`limits.rs`).
    Copy(u32, u32),
}

/// A global before it has its final index.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum GlobalKey {
    /// A string constant, imported from the `'` module (JS String Builtins' constants).
    Str(String),
    /// A top-level `let` or `var`, by its position in `Gen::globals`.
    User(usize),
    /// The seed maps and sets hash with (decision 0046): its two halves (0 and 1, each a
    /// `long`), and whether it has been drawn yet (2, an `int`).
    Seed(u8),
    /// What the code running now belongs to (decision 0059), each an `int`: the task (0),
    /// its innermost owner, 0 for none yet (1), and whether it is unwinding (2). Saved
    /// before every pause and put back after it, since other stacks run in between.
    Task(u8),
    /// The steps left (decision 0093), a `long` the host sets before it calls in, exported
    /// as `cairn.steps`: only in a module built to count them.
    Steps,
    /// How many top-level `let`s have their values, an `int`, exported as `cairn.set`: only
    /// in a program that has some and offers functions to its host.
    Set,
}

/// A function type: parameters and results.
type Sig = (Vec<ValType>, Vec<ValType>);

struct UserFn<'a> {
    decl: &'a FnDecl,
    public: bool,
    params: Vec<Ty>,
    ret: Ty,
    span: Span,
}

struct UserGlobal {
    name: String,
    ty: Ty,
    /// Which of the top-level `let`s gives it its value, counted from 1.
    nth: u32,
}

/// Generated code for one function.
/// No place in the source: the language's own helpers, and code that belongs to no line.
const NO_PLACE: u32 = u32::MAX;

/// The most variables, its parameters among them, that an engine lets one function have.
const MAX_LOCALS: u32 = 50_000;

/// The most parameters an engine lets a function have, a method's `this` among them, and
/// the most fields it lets a struct have.
const MAX_PARAMS: usize = 1_000;
const MAX_FIELDS: usize = 10_000;
const TOO_MANY_PARAMS: &str =
    "a function with this many parameters (1,000 is the most WebAssembly allows, and `this` is one of a method's)";
const TOO_MANY_IN_RECORD: &str =
    "a record with this many fields (its constructor takes each as a parameter, and 1,000 is the most WebAssembly allows)";
const TOO_MANY_FIELDS: &str =
    "a type with this many fields (10,000 is the most WebAssembly allows, and some are the compiler's own)";

/// The phase being built (README.md's roadmap marks it "← now"; a test keeps the two the
/// same). A C0301 gap from an earlier phase names no phase to bring it.
const CURRENT_PHASE: u8 = 8;

/// The notes a C0301 gap carries, besides "Phase N of the roadmap adds this".
const LATER_PHASE: &str = "a later phase of the roadmap adds this";
const NO_PHASE: &str = "no phase of the roadmap has taken this on yet";
pub(crate) const AFTER_V0_1_NOTE: &str = "this is planned, and no release is named for it yet";

/// The phase to give `unsupported` for a gap that decision 0104 moved to after v0.1: work
/// that is wanted and has no phase yet.
const AFTER_V0_1: u8 = u8::MAX;

/// Whether `d` is a C0301 gap that the phase being built, or a later one, brings: something
/// on a phase's list that isn't here yet. `cairn test` skips a file whose only errors are
/// such gaps (its tests can't run yet, which isn't failing) and fails one with any other
/// gap; the fuzzer reports only the other kind. Both ask here, so they can't drift from the
/// notes `unsupported` writes.
///
/// The phase being built counts: on its first day none of its work is done, and a gap that
/// names it is still a promise, kept when the milestone that builds it removes the gap.
pub fn later_phase_gap(d: &Diagnostic) -> bool {
    d.code == "C0301"
        && d.notes.iter().any(|n| {
            n.starts_with(LATER_PHASE)
                || n.starts_with(AFTER_V0_1_NOTE)
                || n.strip_prefix("Phase ")
                    .and_then(|rest| rest.split_once(" of the roadmap adds this"))
                    .and_then(|(p, _)| p.parse::<u8>().ok())
                    .is_some_and(|p| p >= CURRENT_PHASE)
        })
}

#[derive(Clone)]
struct Body {
    sig: Sig,
    locals: Vec<ValType>,
    code: Vec<Instruction<'static>>,
    /// Where in the source the instructions came from: (index into `code`, source offset),
    /// one entry wherever the place changes. Empty for the language's own helpers.
    marks: Vec<(u32, u32)>,
    name: String,
    /// A function type in the struct types' group that this function must have exactly,
    /// because it's stored in a vtable (`objects.rs`). Otherwise its type comes from `sig`.
    type_index: Option<u32>,
}

impl Body {
    /// Puts code in before the instructions at the places given, in order. What is put in
    /// belongs to the line of the instruction it is before.
    fn insert(&mut self, added: Vec<(usize, Vec<Instruction<'static>>)>) {
        let mut marks = std::mem::take(&mut self.marks).into_iter().peekable();
        let mut added = added.into_iter().peekable();
        let old = std::mem::take(&mut self.code);
        self.code.reserve(old.len());
        for (i, ins) in old.into_iter().enumerate() {
            while let Some((_, at)) = marks.next_if(|m| m.0 as usize == i) {
                self.marks.push((self.code.len() as u32, at));
            }
            while let Some((_, more)) = added.next_if(|a| a.0 == i) {
                self.code.extend(more);
            }
            self.code.push(ins);
        }
    }
}

struct Gen<'a> {
    file: &'a File,
    /// The program's text, when the module is to say which line its instructions came from.
    sources: &'a [SourceFile],
    types: &'a Types,
    syms: &'a Symbols,
    /// For resolving written types (`let p: Point = ...`).
    type_names: HashMap<String, (DefKind, usize)>,
    /// What the names written in each file of a project mean (decision 0039).
    names: Option<&'a crate::project::Names>,
    /// A project's constants, worked out: their values are written where they are used.
    consts: Option<&'a HashMap<String, Value>>,
    /// A place in the project's entry file: its globals are its own, and its `Main` is
    /// the program's.
    entry_at: Span,
    /// The project's root namespace, which the names of exports leave out.
    root: String,
    /// The syntax of each record, class and enum, with its `extend` blocks, and the order
    /// they're declared in.
    type_asts: HashMap<String, TypeAst<'a>>,
    /// The program uses the language's own `Patch<T>`, not one it declares.
    builtin_patch: bool,
    type_order: Vec<String>,
    /// What `extend` blocks add to types the program didn't declare (`extend int`): the
    /// type, and the members as written.
    ext_asts: Vec<(Ty, objects::Members<'a>)>,
    ext_ids: HashMap<Ty, usize>,
    members: Vec<Member>,
    /// The instructions its generic copies come to (`MAX_COPIED`).
    copied: usize,
    member_ids: HashMap<Member, u32>,
    /// Struct types, in the order of their (final) type indices.
    gc: Vec<GcDef>,
    /// Each struct type's index, or the type that stops it being compiled.
    gc_ids: HashMap<GcKey, Result<u32, Ty>>,
    /// For a record, class or tuple that can't be compiled, the declaration of the field
    /// that stops it. Errors point there, so they're reported once.
    blame: HashMap<Ty, Span>,
    /// The same for enum cases with data, by enum and case position.
    case_blame: HashMap<(Ty, usize), Span>,
    /// Each type's declaration with its type arguments filled in (`Gen::def_of`).
    defs: std::cell::RefCell<HashMap<Ty, std::rc::Rc<crate::check::symbols::TypeDef>>>,
    /// The types of each interface used as a value.
    ifaces: HashMap<Ty, Rc<objects::Iface>>,
    diags: Vec<Diagnostic>,
    fns: Vec<UserFn<'a>>,
    fn_names: HashMap<String, usize>,
    /// The `extern`s called, each one import (decision 0069).
    externs: Vec<ExternImport>,
    /// The lines of the `cairn.limits` section.
    limited: Vec<String>,
    /// The records and enums the externs' descriptors name, each as JSON.
    js_types: std::collections::BTreeMap<String, String>,
    /// Each `Log` call (`logs.rs`, decision 0073), and the records and enums their values name.
    logs: Vec<logs::LogEvent>,
    log_types: std::collections::BTreeMap<String, String>,
    package: Option<(String, String)>,
    /// The project's database, the statements asked of it as `cairn.db` lists them, and
    /// whether a descriptor is being made for its values (`db.rs`, decision 0113).
    database: Option<&'a crate::migrations::Database>,
    statements: Vec<String>,
    storing: bool,
    /// A release build's `[log] release`: the level below which `Log` calls are left out;
    /// and `[log] crumbs`, the crash trail's length (decision 0087).
    log_release: Option<String>,
    log_crumbs: Option<u32>,
    /// The types read and written as JSON (decision 0078): each one's descriptor, and the
    /// records and enums they name.
    json_descs: Vec<String>,
    json_types: std::collections::BTreeMap<String, String>,
    /// What the program's doc comments say of its types, read when a schema first needs it.
    docs: Option<crate::schema::Docs>,
    /// What each file's functions touch and call, and what each tool counts as by it
    /// (decision 0125), worked out when a tool is first made a value.
    kept: Vec<&'a crate::check::state_report::Kept>,
    tools: Option<HashMap<String, crate::check::tool::Said>>,
    globals: Vec<UserGlobal>,
    /// Which each top-level `let` is, from 1 in the order they run, by where it is written.
    lets: HashMap<u32, u32>,
    /// Where, in the code of each function that runs top-level statements, each `let` has
    /// given its names their values: how much code there was, and which `let`.
    given: HashMap<FuncKey, Vec<(usize, u32)>>,
    /// By the file that declares it (0 in a program of one file) and its name.
    global_names: HashMap<(u32, String), usize>,
    func_keys: Vec<FuncKey>,
    func_ids: HashMap<FuncKey, u32>,
    global_keys: Vec<GlobalKey>,
    global_ids: HashMap<GlobalKey, u32>,
    bodies: HashMap<FuncKey, Body>,
    /// Top-level bindings in the order the top-level statements declare them.
    next_global: usize,
    /// How many lambdas have been compiled.
    lambdas: u32,
    /// The program uses buffers, so the module has a linear memory.
    uses_memory: bool,
    /// The most linear memory it may have, in pages, when its host set one.
    memory_pages: Option<u32>,
    /// Functions the loader calls by name, such as the one that releases a buffer.
    host_exports: Vec<buffers::HostExport>,
    /// A line of the `cairn.exports` section for each `public` function offered to the
    /// host checked (decisions 0049 and 0086).
    offered: Vec<String>,
    /// What each of them calls, in the same order.
    offered_keys: Vec<FuncKey>,
    /// Each `public` function that isn't offered, and why.
    left: Vec<(String, String)>,
    /// Building for `cairn test`: `test` blocks are compiled, and only the top-level
    /// `let`s run first.
    test_mode: bool,
    /// Whether to count the program's steps (decision 0093): one at each entry to a
    /// function or lambda the program wrote, and one at each turn of a loop it wrote.
    steps: bool,
    /// Whether the standard library's functions are compiled though nothing calls them, as
    /// the program's own are: only its own tests want them all.
    whole_library: bool,
    tests: Vec<TestInfo>,
    test_decls: Vec<Tried<'a>>,
    /// The function the entry export points at: `Main` for top-level statements, or the
    /// user's `Main` function.
    entry: Option<FuncKey>,
}

impl<'a> Gen<'a> {
    /// What each tool of the program counts as when an agent decides whether to ask.
    fn tools_count_as(&mut self) -> &HashMap<String, crate::check::tool::Said> {
        let (kept, syms, file) = (&self.kept, self.syms, self.file);
        self.tools
            .get_or_insert_with(|| crate::check::state_report::tools_count_as(kept, syms, file))
    }

    /// The full name of what `name`, written at `at`, means: itself in a program of one
    /// file (decision 0039).
    fn full(&self, name: &str, at: Span) -> String {
        match self.names {
            Some(names) => names.full(name, at).to_string(),
            None => name.to_string(),
        }
    }

    /// The capabilities the program declares (chapter 3), for its host to grant: the entry
    /// file's `uses` line, `Main`'s clause, and the clause of each function the host can
    /// call. A module built for `cairn test` lists what its tests allow themselves: a test
    /// is given nothing else, whatever the file's own line says.
    fn declared_uses(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let entry = self.file_of(self.entry_at.start);
        if self.test_mode {
            out.extend(self.tests.iter().flat_map(|t| t.allows.iter().cloned()));
        } else {
            for d in &self.file.decls {
                if let TopDecl::Uses(caps, span) = d {
                    if self.file_of(span.start) == entry {
                        out.extend(caps.iter().map(|c| c.name.clone()));
                    }
                }
            }
            let main = self.main_fn();
            for (i, f) in self.fns.iter().enumerate() {
                let full = &f.decl.name.name;
                let here = self.file_of(f.decl.name.span.start) == entry;
                let test_file = self.names.is_some() && full.contains(".<") && !here;
                if main == Some(i) || (f.public && !test_file) {
                    out.extend(f.decl.uses.iter().map(|c| c.name.clone()));
                }
            }
        }
        out.sort();
        out.dedup();
        // One that a wider one covers says nothing more: `Db` and `Db.Read`, and `Tool` and
        // a capability the project declares under it.
        let wider = out.clone();
        let declared = &self.syms.capabilities;
        out.retain(|c| {
            !wider.iter().any(|w| {
                (c.len() > w.len() && c.starts_with(w.as_str()) && c.as_bytes()[w.len()] == b'.')
                    || (w != c && declared.parent(c).is_some_and(|p| p == w))
            })
        });
        out
    }

    /// The program's `Main`: the entry file's, in a project.
    fn main_fn(&self) -> Option<usize> {
        let i = *self
            .fn_names
            .get(self.full("Main", self.entry_at).as_str())?;
        // Only the entry file runs code: a `Main` its namespace has from another file is
        // a function like any other.
        let at = self.fns[i].decl.name.span.start;
        (self.file_of(at) == self.file_of(self.entry_at.start)).then_some(i)
    }

    /// Offers each `public` function to the host checked (decisions 0049 and 0086): an
    /// adapter that takes and gives the plain form, `cairn.export.<name>`, and its line in
    /// `cairn.exports`. A function whose types can't cross (a function, a task or a stream
    /// among them) isn't offered; Cairn code still calls it.
    fn offer_functions(&mut self) {
        let entry = self.file_of(self.entry_at.start);
        let main = self.main_fn();
        for i in 0..self.fns.len() {
            let f = &self.fns[i];
            let full = f.decl.name.name.clone();
            let name = self.export_name(&full);
            let here = self.file_of(f.decl.name.span.start) == entry;
            let test_file = self.names.is_some() && full.contains(".<") && !here;
            if !f.public || test_file || main == Some(i) || name == ENTRY || f.decl.body.is_none() {
                continue;
            }
            if !f.decl.generics.is_empty() {
                self.left.push((name, "it is generic".into()));
                continue;
            }
            if matches!(f.ret, Ty::Stream(_)) {
                let why = format!("a `{}` doesn't cross", f.ret);
                self.left.push((name, why));
                continue;
            }
            let (params, ret, is_async) = (f.params.clone(), f.ret.clone(), f.decl.is_async);
            let names: Vec<String> = f.decl.params.iter().map(|p| p.name.name.clone()).collect();
            let mut types = std::mem::take(&mut self.js_types);
            let descs: Result<Vec<String>, Ty> =
                params.iter().map(|t| self.js_desc(t, &mut types)).collect();
            let ret_desc = self.js_desc(&ret, &mut types);
            // What a failed attempt described stays: a type described is harmless.
            self.js_types = types;
            let (descs, ret_desc) = match descs.and_then(|d| Ok((d, ret_desc?))) {
                Ok(both) => both,
                Err(part) => {
                    self.left.push((name, format!("a `{part}` doesn't cross")));
                    continue;
                }
            };
            let key = self.member_key(objects::Member::Exported(i));
            self.func(key);
            let export = format!("cairn.export.{name}");
            self.host_exports.push((export.clone(), key));
            let quoted: Vec<String> = names.iter().map(|n| externs::json_str(n)).collect();
            self.offered_keys.push(key);
            self.offered.push(format!(
                "{{\"name\":{},\"export\":{},\"params\":[{}],\"names\":[{}],\"ret\":{ret_desc},\"async\":{is_async}}}",
                externs::json_str(&name),
                externs::json_str(&export),
                descs.join(","),
                quoted.join(",")
            ));
        }
    }

    /// The name a `public` function is exported under: its own in a program of one file
    /// and in a project's root namespace, and its path below the root otherwise, so that
    /// `Acme.Orders.Find` is `Orders.Find`.
    fn export_name(&self, full: &str) -> String {
        if self.names.is_none() {
            return full.to_string();
        }
        match full.strip_prefix(&format!("{}.", self.root)) {
            // A guest's name has its file in it; only its own name is exported.
            Some(rest) if !rest.contains('<') => rest.to_string(),
            _ => crate::project::short(full).to_string(),
        }
    }

    fn new(file: &'a File, types: &'a Types, syms: &'a Symbols) -> Gen<'a> {
        let type_names = syms
            .types
            .iter()
            .map(|(n, d)| (n.clone(), (d.kind, d.generics.len())))
            .collect();
        Gen {
            file,
            sources: &[],
            types,
            syms,
            names: None,
            consts: None,
            entry_at: Span::at(0),
            root: String::new(),
            type_names,
            type_asts: HashMap::new(),
            builtin_patch: false,
            ext_asts: Vec::new(),
            ext_ids: HashMap::new(),
            type_order: Vec::new(),
            members: Vec::new(),
            member_ids: HashMap::new(),
            gc: Vec::new(),
            gc_ids: HashMap::new(),
            blame: HashMap::new(),
            case_blame: HashMap::new(),
            defs: Default::default(),
            ifaces: HashMap::new(),
            diags: Vec::new(),
            copied: 0,
            fns: Vec::new(),
            fn_names: HashMap::new(),
            externs: Vec::new(),
            limited: Vec::new(),
            js_types: std::collections::BTreeMap::new(),
            logs: Vec::new(),
            log_types: std::collections::BTreeMap::new(),
            package: None,
            database: None,
            statements: Vec::new(),
            storing: false,
            log_release: None,
            log_crumbs: None,
            json_descs: Vec::new(),
            json_types: std::collections::BTreeMap::new(),
            docs: None,
            kept: Vec::new(),
            tools: None,
            globals: Vec::new(),
            lets: HashMap::new(),
            given: HashMap::new(),
            global_names: HashMap::new(),
            func_keys: Vec::new(),
            func_ids: HashMap::new(),
            global_keys: Vec::new(),
            global_ids: HashMap::new(),
            bodies: HashMap::new(),
            next_global: 0,
            lambdas: 0,
            uses_memory: false,
            memory_pages: None,
            host_exports: Vec::new(),
            offered: Vec::new(),
            offered_keys: Vec::new(),
            left: Vec::new(),
            test_mode: false,
            steps: false,
            whole_library: false,
            tests: Vec::new(),
            test_decls: Vec::new(),
            entry: None,
        }
    }

    fn func(&mut self, key: FuncKey) -> u32 {
        if let Some(&id) = self.func_ids.get(&key) {
            return id;
        }
        let id = self.func_keys.len() as u32;
        self.func_keys.push(key);
        self.func_ids.insert(key, id);
        id
    }

    fn global(&mut self, key: GlobalKey) -> u32 {
        if let Some(&id) = self.global_ids.get(&key) {
            return id;
        }
        let id = self.global_keys.len() as u32;
        self.global_keys.push(key.clone());
        self.global_ids.insert(key, id);
        id
    }

    fn unsupported(&mut self, what: &str, phase: u8, span: Span) {
        // One error per piece of code: a second one inside or around the first is the same
        // problem seen again.
        if self.diags.iter().any(|d| {
            d.span.start < span.end.max(span.start + 1)
                && span.start < d.span.end.max(d.span.start + 1)
        }) {
            return;
        }
        self.diags.push(
            Diagnostic::error(
                "C0301",
                format!("{what} can't be compiled to WebAssembly yet"),
                span,
            )
            .with_label("not supported by `cairn build` yet")
            // Phase 0 stands for parts of the standard library that arrive with several
            // later phases (the network, tests, the AI library). A gap left by a phase that
            // is finished promises nothing: no phase has it on its list.
            .with_note(match phase {
                0 => LATER_PHASE.to_string(),
                AFTER_V0_1 => AFTER_V0_1_NOTE.to_string(),
                p if p < CURRENT_PHASE => NO_PHASE.to_string(),
                _ => format!("Phase {phase} of the roadmap adds this"),
            }),
        );
    }

    // ------------------------------------------------------------------------ the program

    /// Reports each declaration with more parameters or fields than an engine takes: once,
    /// where it is declared, and before anything is made of it.
    fn declared_too_wide(&mut self) {
        let syms: &'a Symbols = self.syms;
        let mut wide: Vec<(Span, &str)> = Vec::new();
        let mut params = |f: &crate::check::symbols::FnSig, this: usize| {
            if f.params.len() + this > MAX_PARAMS {
                wide.push((f.span, TOO_MANY_PARAMS));
            }
        };
        for f in syms.funcs.values() {
            params(f, 0);
        }
        for d in syms
            .types
            .values()
            .map(|d| &**d)
            .chain(syms.std_ext.iter().map(|(_, d)| d))
        {
            for m in &d.methods {
                params(m, usize::from(!m.is_static));
            }
        }
        for d in syms.types.values() {
            if d.fields.len() > MAX_FIELDS {
                wide.push((d.span, TOO_MANY_FIELDS));
            }
            for c in &d.cases {
                if c.fields.as_ref().is_some_and(|f| f.len() >= MAX_FIELDS) {
                    wide.push((c.span, TOO_MANY_FIELDS));
                }
            }
            // Its constructor is a function, with no `this`: it makes one.
            if d.ctor.as_ref().is_some_and(|ps| ps.len() > MAX_PARAMS) {
                wide.push(match d.kind {
                    DefKind::Record => (d.span, TOO_MANY_IN_RECORD),
                    _ => (d.span, TOO_MANY_PARAMS),
                });
            }
        }
        wide.sort_by_key(|(span, _)| span.start);
        for (span, what) in wide {
            self.unsupported(what, 2, span);
        }
    }

    /// The same for what no declaration shows: what a lambda holds, a tuple, a function's
    /// type, a parameter of the compiler's own. Looked at once everything is made, so that
    /// no program is refused as an error of the compiler's.
    fn made_too_wide(&mut self) {
        let wide = |s: &Sig| s.0.len() > MAX_PARAMS;
        let params = self.gc.iter().filter_map(|d| d.func.as_ref()).any(wide)
            || self.bodies.values().any(|b| wide(&b.sig));
        let at = self.entry_at;
        if params {
            self.unsupported(TOO_MANY_PARAMS, 2, at);
        } else if self.gc.iter().any(|d| d.fields.len() > MAX_FIELDS) {
            self.unsupported(TOO_MANY_FIELDS, 2, at);
        }
    }

    fn program(&mut self) {
        self.declared_too_wide();
        if !self.diags.is_empty() {
            return;
        }
        let file = self.file;
        // Pass 1: functions, types and top-level bindings, so code can refer to ones declared
        // later.
        for d in &file.decls {
            if let TopDecl::Item(item) = d {
                self.declare_type(item);
            }
        }
        // `Patch<T>`, which the language declares unless the program has its own
        // (decision 0072): built from its source, as a program's own enum is.
        if !self.type_asts.contains_key(crate::check::symbols::PATCH) {
            if let Some(TopDecl::Item(item)) = patch_file().decls.first() {
                self.declare_type(item);
                self.builtin_patch = true;
            }
        }
        self.declare_js_error();
        for d in &file.decls {
            if let TopDecl::Item(item) = d {
                self.declare_extend(item);
            }
        }
        // What the program is handed, before anything of its own.
        let main = self.syms.funcs.get(&self.full("Main", self.entry_at));
        let handed = main.is_some_and(|m| !m.params.is_empty()) || self.types.reads_args();
        let args = crate::check::std_ns::args_statement().filter(|_| handed);
        if let Some(Stmt {
            kind: StmtKind::Let { pat, init, .. },
            ..
        }) = args
        {
            self.declare_global(pat, None, init.as_ref());
        }
        for d in &file.decls {
            match d {
                TopDecl::Item(item) => self.declare_item(item),
                TopDecl::Stmt(Stmt {
                    kind: StmtKind::Let { pat, ty, init, .. },
                    ..
                }) => self.declare_global(pat, ty.as_ref(), init.as_ref()),
                _ => {}
            }
        }
        // Pass 2: function bodies.
        for i in 0..self.fns.len() {
            let f = &self.fns[i];
            let bound = self.syms.externs.contains_key(&f.decl.name.name);
            if !f.decl.generics.is_empty() || (f.decl.body.is_none() && !bound) {
                continue; // reported where they're called
            }
            if !self.seeds(f.decl.name.span) {
                continue;
            }
            let key = FuncKey::User(i);
            self.func(key);
            self.user_body(i);
        }
        // Every method, property and constructor of a type that isn't generic, like every
        // top-level function: their errors are reported even if nothing calls them.
        self.declare_members();
        let own = file.decls.iter().filter_map(|d| match d {
            // A test starts from the program's globals, not from what the program does.
            TopDecl::Stmt(s) if !self.test_mode || matches!(s.kind, StmtKind::Let { .. }) => {
                Some(s)
            }
            _ => None,
        });
        let stmts: Vec<&Stmt> = args.into_iter().chain(own).collect();
        if self.test_mode {
            for d in &file.decls {
                let TopDecl::Item(item) = d else { continue };
                let (tried, name) = match &item.kind {
                    ItemKind::Test(t) => (Tried::Test(t), &t.name),
                    ItemKind::Eval(e) => (Tried::Eval(e), &e.name),
                    _ => continue,
                };
                let i = self.test_decls.len() as u32;
                self.test_decls.push(tried);
                let export = format!("cairn.test.{i}");
                let key = self.member_key(Member::Test(i));
                self.func(key);
                self.host_exports.push((export.clone(), key));
                self.tests.push(TestInfo {
                    name: name.clone(),
                    export,
                    offset: item.span.start,
                    setup: None,
                    allows: crate::check::uses::allows(&item.attrs, &self.syms.capabilities),
                    replay: crate::check::attrs::replay(&item.attrs).or_else(|| {
                        matches!(tried, Tried::Eval(_)).then(|| crate::evals::recording(name))
                    }),
                    hostile: crate::check::attrs::hostile(&item.attrs),
                    eval: matches!(tried, Tried::Eval(_))
                        .then(|| crate::check::attrs::eval(&item.attrs)),
                });
            }
            if self.names.is_some() {
                // A project: each file's `let`s are made for that file's tests alone. One
                // test file's `let` that panics fails its own tests, not everyone's.
                let mut files: Vec<u32> = Vec::new();
                for s in &stmts {
                    let file = self.home_of(s.span.start);
                    if !files.contains(&file) {
                        files.push(file);
                    }
                }
                for &file in &files {
                    let own: Vec<&Stmt> = stmts
                        .iter()
                        .copied()
                        .filter(|s| self.home_of(s.span.start) == file)
                        .collect();
                    let key = FuncKey::Setup(file);
                    self.func(key);
                    self.main_body(&own, None, key);
                    self.host_exports.push((format!("cairn.setup.{file}"), key));
                }
                for i in 0..self.tests.len() {
                    let file = self.file_of(self.tests[i].offset);
                    if files.contains(&file) {
                        self.tests[i].setup = Some(format!("cairn.setup.{file}"));
                    }
                }
            } else {
                self.func(FuncKey::Main);
                self.main_body(&stmts, None, FuncKey::Main);
                self.entry = Some(FuncKey::Main);
                for t in &mut self.tests {
                    t.setup = Some(ENTRY.to_string());
                }
            }
        } else if !stmts.is_empty() {
            // Top-level `let`s beside a `Main` are the program's globals: they're set, then
            // `Main` runs. With other statements, those are the program (the checker warns
            // that `Main` isn't called).
            let only_lets = stmts.iter().all(|s| matches!(s.kind, StmtKind::Let { .. }));
            // A statement that mentions `Main` calls it itself.
            let mut mentioned = std::collections::HashSet::new();
            for st in &stmts {
                match &st.kind {
                    StmtKind::Let { init: Some(e), .. } | StmtKind::Expr { expr: e, .. } => {
                        crate::syntax::walk::names(e, &mut mentioned)
                    }
                    _ => {}
                }
            }
            let main = self.main_fn();
            let then_main = match main {
                Some(i) if only_lets && !mentioned.contains("Main") => {
                    if let Some(message) = self.main_problem(i) {
                        let span = self.fns[i].span;
                        self.diags.push(
                            Diagnostic::error("C0302", message, span)
                                .with_label("the program's entry point")
                                .with_note(
                                    "write `void Main()`, or `int Main()` to set the exit code; either may take `List<string> args`",
                                ),
                        );
                        None
                    } else {
                        Some(i).filter(|i| self.bodies.contains_key(&FuncKey::User(*i)))
                    }
                }
                _ => None,
            };
            self.func(FuncKey::Main);
            self.main_body(&stmts, then_main, FuncKey::Main);
            self.entry = Some(FuncKey::Main);
        } else if let Some(i) = self.main_fn() {
            match self.main_problem(i) {
                Some(message) => {
                    let span = self.fns[i].span;
                    self.diags.push(
                        Diagnostic::error("C0302", message, span)
                            .with_label("the program's entry point")
                            .with_note("write `void Main()`, or `int Main()` to set the exit code; either may take `List<string> args`"),
                    );
                }
                None if self.bodies.contains_key(&FuncKey::User(i)) => {
                    self.entry = Some(FuncKey::User(i));
                }
                None => {}
            }
        }
        for (name, at) in crate::check::attrs::waiting(self.file.decls.iter(), self.test_mode) {
            self.unsupported(&format!("the attribute `[{name}]`"), AFTER_V0_1, at);
        }
        // The program's `public` functions, offered to the host checked.
        if !self.test_mode {
            self.offer_functions();
        }
        // Members and helpers can call other members and helpers; generate until nothing new
        // appears.
        let mut done = 0;
        while done < self.func_keys.len() {
            let key = self.func_keys[done];
            done += 1;
            if self.bodies.contains_key(&key) {
                continue;
            }
            match key {
                FuncKey::Helper(h) => {
                    let body = runtime::helper_body(h, &mut |k| self.func(FuncKey::Import(k)));
                    self.bodies.insert(key, body);
                }
                FuncKey::Member(id) => self.member_body(id),
                // One of the standard library's, which something called.
                FuncKey::User(i) => self.user_body(i),
                _ => {}
            }
        }
        self.say_what_is_read();
        self.guard_early_reads();
    }

    /// A top-level `let` read by a function that ran before it gave a zero, an empty string or
    /// a trap. Where that can happen, the read asks first, and panics with the name (decision
    /// 0141): the checker refuses the reads it is certain of (C0236), and this is for a
    /// function that a statement handed on, whose caller calls it when it likes.
    ///
    /// A function runs no earlier than the first place, in the statements' order, that calls
    /// it, makes a value of it, or runs something that does. Only a read of a `let` after that
    /// place is asked about, so a program that declares before it calls pays nothing.
    fn guard_early_reads(&mut self) {
        // From here to there: a call, or a function made a value of.
        let to = |ins: &Instruction| match ins {
            Instruction::Call(id) | Instruction::ReturnCall(id) | Instruction::RefFunc(id) => {
                Some(*id)
            }
            _ => None,
        };
        // How many `let`s had run when each function could first be called. A project built for
        // its tests has the statements of each file, which number their `let`s one after
        // another and see only their own.
        let mut first: HashMap<FuncKey, u32> = HashMap::new();
        let mut starts: Vec<(FuncKey, u32)> = Vec::new();
        for (key, given) in &self.given {
            let before = given.first().map_or(0, |g| g.1 - 1);
            let mut given = given.iter().peekable();
            let mut run = before;
            for (i, ins) in self.bodies[key].code.iter().enumerate() {
                while let Some(g) = given.next_if(|g| g.0 <= i) {
                    run = g.1;
                }
                starts.extend(to(ins).map(|id| (self.func_keys[id as usize], run)));
            }
        }
        // The earliest first, so that each function is gone through once.
        starts.sort_by_key(|s| std::cmp::Reverse(s.1));
        while let Some((key, run)) = starts.pop() {
            if first.contains_key(&key) || self.given.contains_key(&key) {
                continue;
            }
            first.insert(key, run);
            let Some(body) = self.bodies.get(&key) else {
                continue;
            };
            let callees = body.code.iter().filter_map(to);
            starts.extend(callees.map(|id| (self.func_keys[id as usize], run)));
        }
        let early = |ins: &Instruction, run: u32| match ins {
            Instruction::GlobalGet(id) => match &self.global_keys[*id as usize] {
                GlobalKey::User(i) => Some(*i).filter(|i| self.globals[*i].nth > run),
                _ => None,
            },
            _ => None,
        };
        let mut asked: Vec<(FuncKey, Vec<(usize, usize)>)> = Vec::new();
        for (key, run) in &first {
            let Some(body) = self.bodies.get(key) else {
                continue;
            };
            let code = body.code.iter().enumerate();
            let reads: Vec<_> = code
                .filter_map(|(at, i)| Some((at, early(i, *run)?)))
                .collect();
            if !reads.is_empty() {
                asked.push((*key, reads));
            }
        }
        // The host asks too, before it lets anybody call a `public` function (decision 0119).
        let offers = !self.test_mode && self.fns.iter().any(|f| f.public);
        if (asked.is_empty() && !offers) || self.lets.is_empty() {
            return;
        }
        asked.sort_by_key(|(key, _)| self.func_ids[key]);
        let set = self.global(GlobalKey::Set);
        for (key, given) in std::mem::take(&mut self.given) {
            // Each test begins with the statements run again, in a module that may have run
            // them for another.
            let again = self
                .test_mode
                .then(|| (0, given.first().map_or(0, |g| g.1 - 1)));
            let added = again.into_iter().chain(given).map(|(at, nth)| {
                (
                    at,
                    vec![
                        Instruction::I32Const(nth as i32),
                        Instruction::GlobalSet(set),
                    ],
                )
            });
            let added = added.collect();
            if let Some(body) = self.bodies.get_mut(&key) {
                body.insert(added);
            }
        }
        let panic = self.func(FuncKey::Import(Import::Panic));
        for (key, reads) in asked {
            let mut added = Vec::new();
            for (at, i) in reads {
                let (name, nth) = (&self.globals[i].name, self.globals[i].nth);
                let message = format!("read before it was given its value: `{name}`");
                let message = self.global(GlobalKey::Str(message));
                added.push((
                    at,
                    vec![
                        Instruction::GlobalGet(set),
                        Instruction::I32Const(nth as i32),
                        Instruction::I32LtS,
                        Instruction::If(BlockType::Empty),
                        Instruction::GlobalGet(message),
                        Instruction::Call(panic),
                        Instruction::Unreachable,
                        Instruction::End,
                    ],
                ));
            }
            if let Some(body) = self.bodies.get_mut(&key) {
                body.insert(added);
            }
        }
    }

    /// Whether what is declared at `span` is compiled though nothing calls it, so that its
    /// errors are reported: what the program wrote. The standard library's functions have no
    /// errors (`std_ns`'s tests compile them all), and one nothing calls would only be carried.
    fn seeds(&self, span: Span) -> bool {
        self.whole_library || !crate::check::std_ns::is_std(span)
    }

    /// Adds to each offered function's line the last of the top-level values it needs, itself
    /// or through anything it calls or makes (`"reads":["Rate",1]`, with which `let` gives it
    /// its value). A host can call a function before the program's statements have run, and a
    /// number not set yet would be read as 0 (decision 0119). Each function is gone through
    /// once, however many are offered.
    fn say_what_is_read(&mut self) {
        if self.offered.is_empty() || self.globals.is_empty() {
            return;
        }
        // Who calls or makes each function, who reads each value, and who calls a function
        // held as a value or a method through an interface.
        let mut callers: HashMap<FuncKey, Vec<FuncKey>> = HashMap::new();
        let mut readers: HashMap<usize, Vec<FuncKey>> = HashMap::new();
        let mut callees: HashMap<FuncKey, Vec<(FuncKey, bool)>> = HashMap::new();
        let mut call_values = Vec::new();
        for (key, body) in &self.bodies {
            for ins in &body.code {
                match ins {
                    Instruction::Call(id)
                    | Instruction::ReturnCall(id)
                    | Instruction::RefFunc(id) => {
                        let to = self.func_keys[*id as usize];
                        callers.entry(to).or_default().push(*key);
                        let made = matches!(ins, Instruction::RefFunc(_));
                        callees.entry(*key).or_default().push((to, made));
                    }
                    Instruction::CallRef(_) | Instruction::ReturnCallRef(_) => {
                        call_values.push(*key);
                    }
                    Instruction::GlobalGet(id) => {
                        if let GlobalKey::User(i) = &self.global_keys[*id as usize] {
                            readers.entry(*i).or_default().push(*key);
                        }
                    }
                    _ => {}
                }
            }
        }
        // The last value each function needs: from the last `let` back, everything that
        // leads to a function that reads it and isn't known to need a later one.
        let mut values: Vec<usize> = readers.keys().copied().collect();
        values.sort_by_key(|i| (std::cmp::Reverse(self.globals[*i].nth), *i));
        let mut needs: HashMap<FuncKey, usize> = HashMap::new();
        for i in values {
            let mut next = readers.remove(&i).unwrap_or_default();
            while let Some(key) = next.pop() {
                if let std::collections::hash_map::Entry::Vacant(e) = needs.entry(key) {
                    e.insert(i);
                    next.extend(callers.get(&key).into_iter().flatten());
                }
            }
        }
        // What the program's own statements make, and may keep (a lambda, an object behind an
        // interface), can be called by a function that reads where it is kept: such a one
        // needs what they need.
        let mut kept: Option<usize> = None;
        let mut seen = std::collections::HashSet::from([FuncKey::Main]);
        let mut next = vec![FuncKey::Main];
        while let Some(key) = next.pop() {
            for (to, made) in callees.get(&key).into_iter().flatten() {
                if let Some(&i) = needs.get(to).filter(|_| *made) {
                    let order = |i: usize| (self.globals[i].nth, std::cmp::Reverse(i));
                    if kept.is_none_or(|k| order(i) > order(k)) {
                        kept = Some(i);
                    }
                }
                if seen.insert(*to) {
                    next.push(*to);
                }
            }
        }
        let mut calling = std::collections::HashSet::new();
        while let Some(key) = call_values.pop() {
            if calling.insert(key) {
                call_values.extend(callers.get(&key).into_iter().flatten());
            }
        }
        for (line, key) in self.offered.iter_mut().zip(&self.offered_keys) {
            let Some(&own) = needs.get(key) else {
                continue;
            };
            let last = match kept {
                Some(k) if calling.contains(key) && self.globals[k].nth > self.globals[own].nth => {
                    k
                }
                _ => own,
            };
            let name = externs::json_str(crate::project::short(&self.globals[last].name));
            line.truncate(line.len() - 1);
            line.push_str(&format!(",\"reads\":[{name},{}]}}", self.globals[last].nth));
        }
    }

    fn declare_item(&mut self, item: &'a Item) {
        let (ItemKind::Function(decl) | ItemKind::Extern(decl)) = &item.kind else {
            return; // tests and evals aren't code yet; types are declared by `declare_type`
        };
        if self.fn_names.contains_key(&decl.name.name) {
            return; // the checker reported C0211
        }
        let Some(sig) = self.syms.funcs.get(&decl.name.name) else {
            return;
        };
        let params = sig.params.iter().map(|p| p.ty.clone()).collect();
        let ret = sig.ret.clone();
        self.fn_names.insert(decl.name.name.clone(), self.fns.len());
        self.fns.push(UserFn {
            decl,
            public: item.public,
            params,
            ret,
            span: decl.name.span,
        });
    }

    /// Makes the globals for a top-level `let`: one per name it binds, in order.
    fn declare_global(&mut self, pat: &Pattern, ty: Option<&Type>, init: Option<&Expr>) {
        let t = self.let_type(ty, init);
        self.lets.insert(pat.span.start, self.lets.len() as u32 + 1);
        let file = self.home_of(pat.span.start);
        // Handed to `Main` alone, `args` is no name of the program's.
        let unnamed = crate::check::std_ns::is_std(pat.span) && !self.types.reads_args();
        for (name, t) in self.top_bindings(pat, &t) {
            let name = if unnamed { HANDED } else { name.as_str() };
            self.add_global(file, name, t);
        }
    }

    /// The type of the value a `let` binds.
    fn let_type(&self, ty: Option<&Type>, init: Option<&Expr>) -> Ty {
        match (ty, init) {
            (Some(t), _) => self.resolve(t, &[]),
            (None, Some(e)) => self.types.of(e),
            (None, None) => Ty::Unknown,
        }
    }

    fn add_global(&mut self, file: u32, name: &str, ty: Ty) {
        let idx = self.globals.len();
        self.globals.push(UserGlobal {
            name: name.to_string(),
            ty,
            nth: self.lets.len() as u32,
        });
        self.global_names.insert((file, name.to_string()), idx);
    }

    /// The number of the project's file a place is in; 0 in a program of one file.
    fn file_of(&self, at: u32) -> u32 {
        match self.names {
            Some(_) => Span::at(at).file() as u32,
            None => 0,
        }
    }

    /// The file a top-level statement at `at` is one of: the entry file's `let args = ...;` is
    /// written in the standard library (`std_ns::args_statement`).
    fn home_of(&self, at: u32) -> u32 {
        match crate::check::std_ns::is_std(Span::at(at)) {
            true => self.file_of(self.entry_at.start),
            false => self.file_of(at),
        }
    }

    fn user_body(&mut self, i: usize) {
        let f = &self.fns[i];
        let decl = f.decl;
        let ret = f.ret.clone();
        let params = f.params.clone();
        // A stack names a function as it was written, as a message does: the place
        // beside it says which file.
        let name = crate::project::short(&decl.name.name).to_string();
        let mut g = FnGen::new(self, ret.clone(), false);
        // An `async Stream<T>` function: this is its maker, and its body comes apart.
        g.producer_of(FuncKey::User(i), objects::producer_item(decl, &ret), false);
        if let Ok(sig) = g.function(decl, &params, &ret, Vec::new()) {
            let body = g.finish(sig, name);
            self.bodies.insert(FuncKey::User(i), body);
        }
    }

    /// The body of `test` block `i`.
    fn test_body(&mut self, i: u32) -> Option<Body> {
        let t = *self.test_decls.get(i as usize)?;
        let mut g = FnGen::new(self, Ty::Void, false);
        g.open_owner(false);
        let name = match t {
            Tried::Test(t) => {
                g.block(&t.body, &Ty::Void).ok()?;
                format!("test {:?}", t.name)
            }
            Tried::Eval(e) => {
                g.eval_rows(e).ok()?;
                format!("eval {:?}", e.name)
            }
        };
        g.close_owner();
        g.code.push(Instruction::End);
        Some(g.finish((Vec::new(), Vec::new()), name))
    }

    /// Why function `i` can't be the entry point, if it can't.
    fn main_problem(&self, i: usize) -> Option<&'static str> {
        let f = &self.fns[i];
        if !f.decl.generics.is_empty() {
            Some("`Main` can't be generic")
        } else if !self.takes_args(i) {
            Some("`Main` takes nothing, or what the program was handed: a `List<string>`")
        } else if !matches!(f.ret, Ty::Void | Ty::Int) {
            Some("`Main` must return `void` or `int`")
        } else {
            None
        }
    }

    /// Whether the function `i` takes nothing, or one `List<string>`: what a `Main` may take
    /// (decision 0132).
    fn takes_args(&self, i: usize) -> bool {
        match self.fns[i].params.as_slice() {
            [] => true,
            [Ty::List(of)] => **of == Ty::Str,
            _ => false,
        }
    }

    /// The body of the function `key` that runs top-level statements: the program's
    /// `main`, or one file's `let`s in a project built for its tests.
    fn main_body(&mut self, stmts: &[&Stmt], then_main: Option<usize>, key: FuncKey) {
        // Before an `int Main`, `main` gives what it gives, so leaving early (a task that
        // unwinds, decision 0059) gives an `int` too.
        let ret = match then_main {
            Some(i) if self.fns[i].ret == Ty::Int => Ty::Int,
            _ => Ty::Void,
        };
        let mut g = FnGen::new(self, ret, true);
        // The program's statements own what they start, as an `async` call does.
        g.open_owner(false);
        // Entering the program is its first step (decision 0093).
        g.count_step();
        let mut given = Vec::new();
        for s in stmts {
            match g.stmt(s) {
                Ok(true) => {
                    let StmtKind::Let { pat, .. } = &s.kind else {
                        continue;
                    };
                    if let Some(&nth) = g.m.lets.get(&pat.span.start) {
                        given.push((g.code.len(), nth));
                    }
                }
                // Dead code after a `return` or `panic`, or an error already reported.
                Ok(false) => break,
                // The error may have left blocks open; the next statement is top-level.
                Err(()) => {
                    g.gave_up_silently(s.span);
                    g.labels.clear();
                    g.scopes.truncate(1);
                    g.is_binds.clear();
                }
            }
        }
        let mut results = Vec::new();
        if let Some(i) = then_main {
            if g.m.takes_args(i) && !g.m.fns[i].params.is_empty() {
                let name = if g.m.types.reads_args() {
                    "args"
                } else {
                    HANDED
                };
                if let Some(args) = g.global(name) {
                    g.get(&args);
                }
            }
            g.call(FuncKey::User(i));
            if g.m.fns[i].ret == Ty::Int {
                results.push(ValType::I32);
            }
        }
        if g.m.diags.is_empty() {
            g.close_owner();
            g.code.push(Instruction::End);
            let body = g.finish((Vec::new(), results), "main".into());
            self.bodies.insert(key, body);
            self.given.insert(key, given);
        }
    }

    // ------------------------------------------------------------------------ the module

    fn finish(mut self) -> Vec<u8> {
        // The type of every global the code uses, before anything borrows `self`. One that
        // nothing reached (declared after a `todo()` that stops the program) is left out
        // of the module, and asking for its type now would ask for functions too late to
        // be written.
        let global_types: Vec<Option<ValType>> = (0..self.globals.len())
            .map(|i| {
                if !self.global_keys.contains(&GlobalKey::User(i)) {
                    return None;
                }
                let ty = self.globals[i].ty.clone();
                self.valtype_of(&ty).ok().flatten()
            })
            .collect();
        // String globals start as the "" constant, so an early read isn't null.
        let has_string_global = self
            .global_keys
            .iter()
            .any(|k| matches!(k, GlobalKey::User(i) if self.globals[*i].ty == Ty::Str));
        if has_string_global {
            self.global(GlobalKey::Str(String::new()));
        }
        // Final function indices: imports first, then everything defined, in key order.
        let mut final_func = vec![0u32; self.func_keys.len()];
        let mut next = 0;
        for (v, k) in self.func_keys.iter().enumerate() {
            if k.is_import() {
                final_func[v] = next;
                next += 1;
            }
        }
        for (v, k) in self.func_keys.iter().enumerate() {
            if !k.is_import() {
                final_func[v] = next;
                next += 1;
            }
        }
        let mut final_global = vec![0u32; self.global_keys.len()];
        let mut next = 0;
        for (v, k) in self.global_keys.iter().enumerate() {
            if matches!(k, GlobalKey::Str(_)) {
                final_global[v] = next;
                next += 1;
            }
        }
        for (v, k) in self.global_keys.iter().enumerate() {
            if matches!(k, GlobalKey::User(_)) {
                final_global[v] = next;
                next += 1;
            }
        }
        for (v, k) in self.global_keys.iter().enumerate() {
            if matches!(k, GlobalKey::Seed(_)) {
                final_global[v] = next;
                next += 1;
            }
        }
        for (v, k) in self.global_keys.iter().enumerate() {
            if matches!(k, GlobalKey::Task(_)) {
                final_global[v] = next;
                next += 1;
            }
        }
        for wanted in [GlobalKey::Steps, GlobalKey::Set] {
            if let Some(&v) = self.global_ids.get(&wanted) {
                final_global[v as usize] = next;
                next += 1;
            }
        }

        // Struct types come first in the type section (see `objects.rs`), then signatures.
        let gc_count = self.gc.len() as u32;
        let mut sigs: Vec<Sig> = Vec::new();
        let mut sig_ids: HashMap<Sig, u32> = HashMap::new();
        let mut sig_index = |s: &Sig, sigs: &mut Vec<Sig>| -> u32 {
            if let Some(i) = sig_ids.get(s) {
                return gc_count + i;
            }
            let i = sigs.len() as u32;
            sigs.push(s.clone());
            sig_ids.insert(s.clone(), i);
            gc_count + i
        };

        let mut imports = ImportSection::new();
        let mut func_names = NameMap::new();
        for (v, k) in self.func_keys.iter().enumerate() {
            if let FuncKey::Import(imp) = k {
                let (module, field) = imp.name();
                let t = sig_index(&imp.sig(), &mut sigs);
                imports.import(module, field, EntityType::Function(t));
                func_names.append(final_func[v], &format!("{module}.{field}"));
            }
            // An `extern`'s module is a namespace of its own, which the loader fills only
            // when its host hands that module over (decision 0068).
            if let FuncKey::Extern(x) = k {
                let x = &self.externs[*x as usize];
                let module = format!("js:{}", x.binds.module.as_deref().unwrap_or(""));
                let t = sig_index(&x.sig, &mut sigs);
                imports.import(&module, &x.name, EntityType::Function(t));
                func_names.append(final_func[v], &x.name);
            }
        }
        for k in &self.global_keys {
            if let GlobalKey::Str(s) = k {
                imports.import(
                    "'",
                    s,
                    EntityType::Global(GlobalType {
                        val_type: ValType::Ref(RefType {
                            nullable: false,
                            heap_type: HeapType::EXTERN,
                        }),
                        mutable: false,
                        shared: false,
                    }),
                );
            }
        }

        let mut functions = FunctionSection::new();
        let mut code = CodeSection::new();
        // (which function in the code section, bytes into it, source offset).
        let mut places: Vec<(u32, u32, u32)> = Vec::new();
        // Functions whose reference is taken (for vtables) must be declared as such.
        let mut referenced: Vec<u32> = Vec::new();
        let remap = |ins: &Instruction<'static>| -> Instruction<'static> {
            match ins {
                Instruction::Call(v) => Instruction::Call(final_func[*v as usize]),
                Instruction::RefFunc(v) => Instruction::RefFunc(final_func[*v as usize]),
                Instruction::GlobalGet(v) => Instruction::GlobalGet(final_global[*v as usize]),
                Instruction::GlobalSet(v) => Instruction::GlobalSet(final_global[*v as usize]),
                other => other.clone(),
            }
        };
        let mut order: Vec<(u32, FuncKey)> = self
            .func_keys
            .iter()
            .enumerate()
            .filter(|(_, k)| !k.is_import())
            .map(|(v, k)| (final_func[v], *k))
            .collect();
        order.sort_by_key(|(i, _)| *i);
        for (index, key) in &order {
            let body = &self.bodies[key];
            functions.function(match body.type_index {
                Some(t) => t,
                None => sig_index(&body.sig, &mut sigs),
            });
            let mut f = Function::new_with_locals_types(body.locals.iter().copied());
            let mut marks = body.marks.iter().peekable();
            for (i, ins) in body.code.iter().enumerate() {
                if let Instruction::RefFunc(v) = ins {
                    referenced.push(final_func[*v as usize]);
                }
                // How far into the function's bytes each noted place starts.
                while let Some(m) = marks.next_if(|m| m.0 as usize == i) {
                    places.push((code.len(), f.byte_len() as u32, m.1));
                }
                f.instruction(&remap(ins));
            }
            code.function(&f);
            func_names.append(*index, &body.name);
        }

        let empty_string = self
            .global_ids
            .get(&GlobalKey::Str(String::new()))
            .map(|&v| final_global[v as usize]);
        let mut globals = GlobalSection::new();
        let mut global_names = NameMap::new();
        for (v, k) in self.global_keys.iter().enumerate() {
            if let GlobalKey::User(i) = k {
                let g = &self.globals[*i];
                let vt = global_types[*i].expect("only globals with a value are used");
                let init = match vt {
                    ValType::I32 => ConstExpr::i32_const(0),
                    ValType::I64 => ConstExpr::i64_const(0),
                    ValType::F32 => ConstExpr::f32_const(0.0.into()),
                    ValType::F64 => ConstExpr::f64_const(0.0.into()),
                    // An object starts as null; the top-level code sets it before it's read.
                    ValType::Ref(RefType {
                        heap_type: h @ HeapType::Concrete(_),
                        ..
                    }) => ConstExpr::ref_null(h),
                    // A task has no value until the top-level code starts it, nor a host
                    // object until a binding gives one (decision 0085).
                    _ if matches!(g.ty, Ty::Task(_) | Ty::Stream(_)) || self.is_host(&g.ty) => {
                        ConstExpr::ref_null(HeapType::EXTERN)
                    }
                    // A string read before the top-level code sets it is "", not null.
                    _ => ConstExpr::global_get(empty_string.expect("interned for strings")),
                };
                globals.global(
                    GlobalType {
                        val_type: vt,
                        mutable: true,
                        shared: false,
                    },
                    &init,
                );
                global_names.append(final_global[v], &g.name);
            }
        }
        // After them, in the same order as their numbers: the hash seed, zero until drawn.
        for (v, k) in self.global_keys.iter().enumerate() {
            if let GlobalKey::Seed(part) = k {
                let (val_type, init) = match part {
                    2 => (ValType::I32, ConstExpr::i32_const(0)),
                    _ => (ValType::I64, ConstExpr::i64_const(0)),
                };
                globals.global(
                    GlobalType {
                        val_type,
                        mutable: true,
                        shared: false,
                    },
                    &init,
                );
                global_names.append(final_global[v], &format!("cairn.seed.{part}"));
            }
        }
        // Then what the running code belongs to: all zero, the loader's to set on entry.
        let mut task_globals = Vec::new();
        for (v, k) in self.global_keys.iter().enumerate() {
            if let GlobalKey::Task(part) = k {
                globals.global(
                    GlobalType {
                        val_type: ValType::I32,
                        mutable: true,
                        shared: false,
                    },
                    &ConstExpr::i32_const(0),
                );
                let name = tasks::GLOBALS[*part as usize];
                global_names.append(final_global[v], name);
                task_globals.push((name, final_global[v]));
            }
        }

        // Then the steps left: as many as a `long` holds until the host says otherwise.
        let mut steps_global = None;
        for (v, k) in self.global_keys.iter().enumerate() {
            if matches!(k, GlobalKey::Steps) {
                globals.global(
                    GlobalType {
                        val_type: ValType::I64,
                        mutable: true,
                        shared: false,
                    },
                    &ConstExpr::i64_const(i64::MAX),
                );
                global_names.append(final_global[v], STEPS);
                steps_global = Some(final_global[v]);
            }
        }
        // And how many of the top-level `let`s have their values: none yet.
        let set_global = self.global_ids.get(&GlobalKey::Set).map(|&v| {
            globals.global(
                GlobalType {
                    val_type: ValType::I32,
                    mutable: true,
                    shared: false,
                },
                &ConstExpr::i32_const(0),
            );
            global_names.append(final_global[v as usize], SET);
            final_global[v as usize]
        });

        let mut exports = ExportSection::new();
        if let Some(g) = steps_global {
            exports.export(STEPS, ExportKind::Global, g);
        }
        if let Some(g) = set_global {
            exports.export(SET, ExportKind::Global, g);
        }
        if let Some(entry) = self.entry {
            exports.export(
                ENTRY,
                ExportKind::Func,
                final_func[self.func_ids[&entry] as usize],
            );
        }
        for (i, f) in self.fns.iter().enumerate() {
            let key = FuncKey::User(i);
            let full = &f.decl.name.name;
            let name = self.export_name(full);
            // A test file's functions are no part of what a program offers its host: in a
            // project, a guest that isn't the entry file is a test file.
            let test_file = self.names.is_some()
                && full.contains(".<")
                && self.file_of(f.decl.name.span.start) != self.file_of(self.entry_at.start);
            // An `async` function isn't offered to the host until it can be handed a
            // promise for it (milestone 6).
            // Nor is one that takes a host object (decision 0085): an export is called with
            // what the host passes and nothing checks it on the way in, where a binding's
            // result is checked, so `null` or any object stood where a `Picture` was promised
            // (found by the review of 15 December 2026). A `JsValue` is any value already.
            let takes_host = f.params.iter().any(|p| {
                self.is_host(p)
                    && !matches!(p, Ty::Named(n, _) if n == crate::check::symbols::JS_VALUE)
            });
            let exported =
                f.public && name != ENTRY && !test_file && !f.decl.is_async && !takes_host;
            if exported {
                if let Some(&v) = self.func_ids.get(&key) {
                    if self.bodies.contains_key(&key) {
                        exports.export(&name, ExportKind::Func, final_func[v as usize]);
                    }
                }
            }
        }

        for (name, g) in task_globals {
            exports.export(name, ExportKind::Global, g);
        }
        for (name, key) in &self.host_exports {
            if let (Some(&v), true) = (self.func_ids.get(key), self.bodies.contains_key(key)) {
                exports.export(name, ExportKind::Func, final_func[v as usize]);
            }
        }
        let mut memories = wasm_encoder::MemorySection::new();
        if self.uses_memory {
            // One page to start with; the allocator grows it. The maximum is all a 32-bit
            // memory can have, or what its host allows: declaring it lets the host see the
            // memory as a buffer that grows in place.
            memories.memory(wasm_encoder::MemoryType {
                minimum: 1,
                maximum: Some(
                    self.memory_pages
                        .map_or(65536, |p| u64::from(p.clamp(1, 65536))),
                ),
                memory64: false,
                shared: false,
                page_size_log2: None,
            });
            exports.export("memory", ExportKind::Memory, 0);
        }

        let mut types = TypeSection::new();
        if !self.gc.is_empty() {
            types.ty().rec(self.gc.iter().map(|d| SubType {
                is_final: d.is_final,
                supertype_idxs: d.supertype.into_iter().collect(),
                composite_type: CompositeType {
                    inner: match &d.func {
                        Some((params, results)) => CompositeInnerType::Func(FuncType::new(
                            params.iter().copied(),
                            results.iter().copied(),
                        )),
                        None if d.array && !d.fields.is_empty() => {
                            CompositeInnerType::Array(wasm_encoder::ArrayType(d.fields[0]))
                        }
                        None => CompositeInnerType::Struct(StructType {
                            fields: d.fields.clone().into_boxed_slice(),
                        }),
                    },
                    shared: false,
                    descriptor: None,
                    describes: None,
                },
            }));
        }
        for (params, results) in &sigs {
            types
                .ty()
                .function(params.iter().copied(), results.iter().copied());
        }

        let mut names = NameSection::new();
        names.functions(&func_names);
        names.globals(&global_names);

        let mut module = Module::new();
        module.section(&types);
        module.section(&imports);
        module.section(&functions);
        if self.uses_memory {
            module.section(&memories);
        }
        module.section(&globals);
        module.section(&exports);
        if !referenced.is_empty() {
            referenced.sort_unstable();
            referenced.dedup();
            let mut elements = ElementSection::new();
            elements.declared(Elements::Functions(referenced.into()));
            module.section(&elements);
        }
        module.section(&code);
        module.section(&names);
        // What the program needs of its host, for the loader to check once before it starts
        // anything (decision 0046): a program that can wait says so (decision 0047).
        let mut needs = Vec::new();
        // What can make a program pause: starting or awaiting a task, pulling an item, and
        // waiting on a group (milestone 5's review: `Task.All` of an empty list pauses too),
        // and sleeping (decision 0077). A producer's own `yield` runs only once something
        // pulls, and a group's cancelling or a stream's closing only after one of these.
        if [
            runtime::Import::TaskStart,
            runtime::Import::TaskAwait,
            runtime::Import::StreamNext,
            runtime::Import::GroupNext,
            runtime::Import::HostSleep,
            runtime::Import::HostFinishes,
        ]
        .iter()
        .any(|i| self.func_ids.contains_key(&FuncKey::Import(*i)))
            || self.externs.iter().any(|x| x.is_async)
        {
            needs.push(tasks::WAITING.to_string());
        }
        let uses = self.declared_uses();
        let mut bytes = module.finish();
        if !needs.is_empty() {
            bytes.extend(needs_section(&needs));
        }
        if !uses.is_empty() {
            bytes.extend(uses_section(&uses));
        }
        let parents = self.syms.capabilities.lines_with(&uses);
        if !parents.is_empty() {
            bytes.extend(parents_section(&parents));
        }
        if !self.externs.is_empty() {
            let mut lines: Vec<String> = self
                .externs
                .iter()
                .map(|x| {
                    // `async`: the loader waits for a promise; `signal`: and hands the
                    // function a signal that its task was cancelled.
                    let waits = match (x.is_async, x.binds.signal) {
                        (true, true) => ",\"async\":true,\"signal\":true",
                        (true, false) => ",\"async\":true",
                        _ => "",
                    };
                    // A member of an `extern class`: what kind, and the constructor its class
                    // names, which `new` and a static member call (decision 0085).
                    let member = match (x.binds.member, &x.host) {
                        (Some(m), Some(h)) => format!(
                            ",\"member\":{},\"class\":{},\"classModule\":{}",
                            externs::json_str(m),
                            externs::json_str(h.js.as_deref().unwrap_or("")),
                            externs::json_str(h.module.as_deref().unwrap_or(""))
                        ),
                        _ => String::new(),
                    };
                    // A stream's `open` is handed the signal, when asked for, at the call.
                    let stream = x.stream.map_or(String::new(), |s| {
                        let signal = if s == "open" && x.binds.signal { ",\"signal\":true" } else { "" };
                        format!(",\"stream\":{}{signal}", externs::json_str(s))
                    });
                    let limit = x.limit.map_or(String::new(), |l| format!(",\"limit\":{l}"));
                    format!(
                        "{{\"name\":{},\"module\":{},\"js\":{},\"params\":[{}],\"ret\":{}{waits}{member}{stream}{limit}}}",
                        externs::json_str(&x.name),
                        externs::json_str(x.binds.module.as_deref().unwrap_or("")),
                        externs::json_str(&x.binds.js),
                        x.params.join(","),
                        x.ret
                    )
                })
                .collect();
            let types: Vec<String> = self
                .js_types
                .iter()
                .map(|(n, d)| format!("{}:{d}", externs::json_str(n)))
                .collect();
            lines.push(format!("{{\"types\":{{{}}}}}", types.join(",")));
            bytes.extend(lines_of(EXTERNS, &lines));
        }
        if !self.limited.is_empty() {
            bytes.extend(lines_of(limits::LIMITS, &self.limited));
        }
        // What each offered function takes and gives, for the loader to check and copy, and
        // the table of the types they name.
        let left: &[(String, String)] = match self.entry {
            None => &self.left,
            Some(_) => &[],
        };
        if !self.offered.is_empty() || !left.is_empty() {
            let mut lines = self.offered.clone();
            let types: Vec<String> = self
                .js_types
                .iter()
                .map(|(n, d)| format!("{}:{d}", externs::json_str(n)))
                .collect();
            let left = match left {
                [] => String::new(),
                l => {
                    let l: Vec<String> = l
                        .iter()
                        .map(|(n, why)| {
                            format!("[{},{}]", externs::json_str(n), externs::json_str(why))
                        })
                        .collect();
                    format!(",\"left\":[{}]", l.join(","))
                }
            };
            lines.push(format!("{{\"types\":{{{}}}{left}}}", types.join(",")));
            bytes.extend(lines_of(EXPORTS, &lines));
        }
        let log_lines = self.logs_lines();
        if !log_lines.is_empty() {
            bytes.extend(lines_of(logs::LOGS, &log_lines));
        }
        let json_lines = self.json_lines();
        if !json_lines.is_empty() {
            bytes.extend(lines_of(JSON, &json_lines));
        }
        let db_lines = self.db_lines();
        if !db_lines.is_empty() {
            bytes.extend(lines_of(db::DB, &db_lines));
        }
        if !self.sources.is_empty() {
            bytes.extend(lines_section(
                &bytes,
                &places,
                self.sources,
                self.names.is_some(),
            ));
        }
        bytes
    }
}

/// The `cairn.lines` section for `module` (see `lines.rs`): each noted place, as the
/// offset in the module an engine would print for it, with its file, line and column.
/// `sources` is the program's one file, or a project's files by their numbers.
fn lines_section(
    module: &[u8],
    places: &[(u32, u32, u32)],
    sources: &[SourceFile],
    project: bool,
) -> Vec<u8> {
    // Where each function's bytes start in the module.
    let starts: Vec<u32> = wasmparser::Parser::new(0)
        .parse_all(module)
        .filter_map(|p| match p {
            Ok(wasmparser::Payload::CodeSectionEntry(body)) => Some(body.range().start as u32),
            _ => None,
        })
        .collect();
    let one = !project;
    // A program of one file is named as the file is; a project's files by their paths,
    // since two folders may each have a `total.crn`, even when it has only one.
    let name = |source: &SourceFile| match one {
        true => std::path::Path::new(&source.name)
            .file_name()
            .map_or(source.name.clone(), |n| n.to_string_lossy().into_owned()),
        false => source.name.clone(),
    };
    // The files the code came from, numbered in the order they are first met.
    let mut files: Vec<String> = Vec::new();
    let mut numbers: HashMap<usize, u32> = HashMap::new();
    let mut entries = Vec::new();
    for &(function, within, offset) in places {
        let Some(start) = starts.get(function as usize) else {
            continue;
        };
        let (file, local) = match one {
            // A standard namespace's code, compiled with a program of one file, is from no
            // file of it.
            true if crate::check::std_ns::is_std(Span::at(offset)) => (usize::MAX, 0),
            true => (0, offset),
            false => {
                let file = Span::at(offset).file();
                (file, offset - crate::diag::file_base(file))
            }
        };
        // Code from no file of the project: no line.
        let Some(source) = sources.get(file) else {
            entries.push((start + within, 0, 0, 0));
            continue;
        };
        let number = *numbers.entry(file).or_insert_with(|| {
            files.push(name(source));
            files.len() as u32 - 1
        });
        let (line, column) = source.line_col(local.min(source.text.len() as u32));
        entries.push((start + within, number, line as u32, column as u32));
    }
    if files.is_empty() {
        files.push(name(&sources[0]));
    }
    lines::section(&lines::Lines { files, entries })
}

/// The Wasm type of a value, `None` for `void` and `never`, and `Err` for types that need
/// later phases.
fn scalar_valtype(t: &Ty) -> Result<Option<ValType>, ()> {
    Ok(Some(match t {
        Ty::Bool | Ty::Byte | Ty::Int => ValType::I32,
        Ty::Long => ValType::I64,
        Ty::Float => ValType::F32,
        Ty::Double => ValType::F64,
        // A task is the host's promise (decision 0047).
        Ty::Str | Ty::Task(_) | Ty::Stream(_) => ValType::EXTERNREF,
        Ty::Void | Ty::Never => return Ok(None),
        _ => return Err(()),
    }))
}

/// Which feature a type belongs to, and the phase that compiles it.
fn type_feature(t: &Ty) -> (String, u8) {
    if objects::ever_larger(t) {
        return ("a type that holds ever larger copies of itself".into(), 2);
    }
    // Generic code made for a type that can't be a key: the checker saw only `K`.
    if let Ty::Map(k, _) | Ty::Set(k) = t {
        if matches!(
            **k,
            Ty::List(_) | Ty::Map(..) | Ty::Set(_) | Ty::Deque(_) | Ty::Func(..)
        ) || matches!(**k, Ty::Named(..))
        {
            let what = format!(
                "`{t}`: `{k}` can't be a key, because keys are compared by value (decision 0020)"
            );
            return (what, 2);
        }
    }
    // `if (c) None else Some(1)`: the checker reads left to right and never learnt the type.
    if matches!(t, Ty::List(_) | Ty::Option(_) | Ty::Result(..)) && t.has_unknown() {
        let what = format!(
            "a value whose full type isn't known (`{t}`; say the type where it's declared, as in `let xs: List<int> = ...`)"
        );
        return (what, 2);
    }
    let (what, phase) = match t {
        Ty::Option(_) => ("optional values", 2),
        Ty::Result(..) => ("`Result` values", 2),
        Ty::List(_) => ("lists", 2),
        Ty::Map(..) => ("maps", 2),
        Ty::Set(_) => ("sets", 2),
        Ty::Tuple(_) => ("tuples stored as values", 2),
        Ty::Task(_) => ("async code", 5),
        Ty::Func(..) => ("functions used as values", 2),
        Ty::Named(_, args) if !args.is_empty() => {
            ("a generic type whose type arguments aren't all known", 2)
        }
        Ty::Named(..) => ("this type", 2),
        Ty::Void => return ("a `void` value stored in a tuple or a field".into(), 2),
        Ty::Param(_) => ("generic code", 2),
        Ty::Opaque(..) => ("this standard-library type", 0),
        Ty::Unknown | Ty::TypeName(_) => return ("code that uses the standard library".into(), 0),
        _ => ("this", 2),
    };
    (format!("{what} (here `{t}`)"), phase)
}

// ---------------------------------------------------------------------------- functions

#[derive(Clone, Copy, PartialEq)]
enum Label {
    /// A block or `if` that isn't a branch target for the user.
    Plain,
    /// `break` jumps here.
    Break,
    /// `continue` jumps here.
    Continue,
}

#[derive(Clone)]
enum Var {
    Local(u32, Ty),
    Global(usize),
    /// A binding whose value couldn't be compiled; that's reported, so uses are silent.
    Failed,
    /// A local whose type is `void`.
    Void,
    /// A field of the record or class in local `obj`, by its position in the struct.
    Field {
        obj: u32,
        owner: Ty,
        field: u32,
        ty: Ty,
    },
    /// A `var` that a lambda captures: the box it lives in is in local `local`.
    Boxed {
        local: u32,
        idx: u32,
        ty: Ty,
    },
    /// An element of the buffer in local `buf`, at the index in local `index`.
    BufElem {
        buf: u32,
        index: u32,
        b: u32,
        ty: Ty,
    },
    /// The value under a key of a map: the map and the key are in locals.
    Entry {
        map: u32,
        key: u32,
        map_ty: Ty,
        ty: Ty,
    },
    /// An element of the list in local `list`, at the index in local `index`.
    Elem {
        list: u32,
        index: u32,
        lt: lists::ListTy,
        ty: Ty,
    },
}

/// Generates one function's body.
struct FnGen<'g, 'a> {
    m: &'g mut Gen<'a>,
    /// The place in the source the code being generated comes from, and where that
    /// changed so far (`Body::marks`). A panic's stack is given its lines from these.
    at: u32,
    marks: Vec<(u32, u32)>,
    ret: Ty,
    /// The bodies of the loops the program wrote in this function, as spans: entering one
    /// is a turn, which counts a step when the module counts them (decision 0093).
    turns: std::collections::HashSet<(u32, u32)>,
    /// True for the top-level statements, whose top-level `let`s are globals.
    is_main: bool,
    nparams: u32,
    locals: Vec<ValType>,
    scopes: Vec<HashMap<String, Var>>,
    labels: Vec<Label>,
    code: Vec<Instruction<'static>>,
    /// In a method or constructor: the type it belongs to.
    owner: Option<Ty>,
    /// The local holding `this`, outside static methods.
    this: Option<u32>,
    /// In an interface's default body: that interface. Its other defaults come first when
    /// the type gets a member of the same name from two interfaces.
    home: Option<Ty>,
    /// A class constructor: `return` returns the new object.
    returns_this: bool,
    /// In generic code: what each generic parameter stands for in this copy.
    subst: Vec<(String, Ty)>,
    /// And what each has to be (`where T : IShow`).
    bounds: Vec<(String, Vec<Ty>)>,
    /// Values are going to or from the project's database (`db.rs`).
    stored: bool,
    /// Expressions whose type arguments came from where they're used (see `expr_inner`).
    refined: HashMap<(u32, u32), Ty>,
    /// How many hidden locals `?.` has made, for their names.
    hidden: u32,
    /// Names bound by `is` in the condition being generated. As in the checker, they're in
    /// scope on the right of `&&`, in an `if`'s `then`, a loop's body and a `match` arm
    /// after its guard, and nowhere else.
    is_binds: Vec<(String, u32, Ty)>,
    /// For each block being generated: the names that lambdas inside it mention.
    captured: Vec<std::collections::HashSet<String>>,
    /// The `let` being generated says `var`.
    let_mutable: bool,
    /// For each block being generated: its `let`s (by where the name is written) whose
    /// value never leaves the block.
    local_lets: Vec<std::collections::HashSet<(u32, u32)>>,
    /// Buffers to free when their block ends, by any way out of it: the local holding
    /// each, and how many scopes and labels were open where it was declared.
    scoped: Vec<(u32, usize, usize)>,
    /// The call an `await` is waiting on directly, by its span: a plain call, not a task
    /// (`tasks.rs`).
    direct: Option<(u32, u32)>,
    /// Three `int` locals the task globals are saved in across a pause (`tasks.rs`), made
    /// at the first pause.
    saved: Option<u32>,
    /// For an `async` body, the program's statements or a test: the local holding the
    /// owner of the code that called it, and whether what it still has running goes to
    /// that owner when it finishes, in place of being cancelled (decision 0047).
    owner_frame: Option<(u32, bool)>,
    /// A local holding one more than how many `Log.With` attributes the task had when this
    /// function's first `Log.With` ran, or 0 before it has (decision 0087).
    with_mark: Option<u32>,
    /// Building an `async Stream<T>` function's maker, not its body: the body's key, and
    /// `T` (decision 0060).
    producer: Option<(FuncKey, Ty)>,
    /// Building a producer's body: what `yield` gives.
    yields: Option<Ty>,
    /// The locals in `scoped` that hold a stream an `await foreach` is pulling from: they
    /// are closed, not freed, on the way out.
    streams: std::collections::HashSet<u32>,
}

type R<T = ()> = Result<T, ()>;

impl<'g, 'a> FnGen<'g, 'a> {
    fn new(m: &'g mut Gen<'a>, ret: Ty, is_main: bool) -> FnGen<'g, 'a> {
        FnGen {
            m,
            ret,
            turns: Default::default(),
            is_main,
            nparams: 0,
            at: NO_PLACE,
            marks: Vec::new(),
            locals: Vec::new(),
            scopes: vec![HashMap::new()],
            labels: Vec::new(),
            code: Vec::new(),
            owner: None,
            this: None,
            home: None,
            returns_this: false,
            subst: Vec::new(),
            bounds: Vec::new(),
            stored: false,
            refined: HashMap::new(),
            hidden: 0,
            is_binds: Vec::new(),
            captured: Vec::new(),
            let_mutable: false,
            local_lets: Vec::new(),
            scoped: Vec::new(),
            direct: None,
            saved: None,
            owner_frame: None,
            with_mark: None,
            producer: None,
            yields: None,
            streams: std::collections::HashSet::new(),
        }
    }

    fn finish(self, sig: Sig, name: String) -> Body {
        Body {
            sig,
            locals: self.locals,
            code: self.code,
            marks: self.marks,
            name: crate::project::written(&name).into_owned(),
            type_index: None,
        }
    }

    /// Binds a function's parameters after `first` (the Wasm types of any parameters
    /// before them, such as `this`) and generates its body. Returns its signature.
    /// One step (decision 0093): with none left the program stops, at this line; otherwise
    /// one fewer. Nothing in a module that doesn't count them.
    pub(super) fn count_step(&mut self) {
        if !self.m.steps {
            return;
        }
        use Instruction as I;
        let g = self.m.global(GlobalKey::Steps);
        self.emit(I::GlobalGet(g));
        self.emit(I::I64Eqz);
        self.emit(I::If(BlockType::Empty));
        self.import(Import::StepsSpent);
        self.emit(I::Unreachable);
        self.emit(I::End);
        self.emit(I::GlobalGet(g));
        self.emit(I::I64Const(1));
        self.emit(I::I64Sub);
        self.emit(I::GlobalSet(g));
    }

    /// Marks `body` as a loop's, the program's own, so entering it counts a turn.
    fn turn(&mut self, body: &Expr) {
        if self.m.steps && !crate::check::std_ns::is_std(body.span) {
            self.turns.insert((body.span.start, body.span.end));
        }
    }

    fn function(&mut self, decl: &FnDecl, params: &[Ty], ret: &Ty, first: Vec<ValType>) -> R<Sig> {
        let mut param_types = first;
        self.nparams = param_types.len() as u32;
        for (p, t) in decl.params.iter().zip(params) {
            let span = p.ty.as_ref().map_or(p.span, |t| t.span);
            match self.valtype(t, span)? {
                Some(vt) => {
                    param_types.push(vt);
                    let idx = self.nparams;
                    self.nparams += 1;
                    self.bind(&p.name.name, idx, t.clone());
                }
                None => return self.unsupported("a `void` parameter", 2, p.span),
            }
        }
        let results: Vec<ValType> = self.valtype(ret, decl.ret.span)?.into_iter().collect();
        let Some(body) = decl.body.as_ref() else {
            // An `extern`: its body hands the arguments to its JavaScript function, which the
            // loader holds to this signature (decision 0069).
            return self.extern_body(decl, params, ret, param_types, results);
        };
        // An `async Stream<T>` function's maker: the arguments become the stream.
        if let Some((key, item)) = self.producer.clone() {
            let stack = param_types.clone();
            for k in 0..stack.len() {
                self.emit(Instruction::LocalGet(k as u32));
            }
            self.make_stream(key, &stack, &item, decl.name.span)?;
            self.code.push(Instruction::End);
            return Ok((param_types, vec![ValType::EXTERNREF]));
        }
        // An entry to a function the program wrote, not the standard library's (decision 0093).
        if !crate::check::std_ns::is_std(decl.name.span) {
            self.count_step();
        }
        if decl.is_async {
            // A producer hands on what its items hold; any other function, what it returns.
            let gives = self.yields.clone().unwrap_or_else(|| ret.clone());
            let hands = self.m.holds_work(&gives);
            self.open_owner(hands);
        }
        match body {
            FnBody::Expr(e) => {
                self.expr_as(e, ret)?;
            }
            FnBody::Block(b) => self.block(b, ret)?,
        }
        self.close_owner();
        self.code.push(Instruction::End);
        Ok((param_types, results))
    }

    /// An `extern`'s body: its arguments, as they are, to its import.
    fn extern_body(
        &mut self,
        decl: &FnDecl,
        params: &[Ty],
        ret: &Ty,
        param_types: Vec<ValType>,
        results: Vec<ValType>,
    ) -> R<Sig> {
        // A member of an `extern class` is found by `Class.Member`, and an instance's takes
        // the object first (decision 0085).
        let owner = self.owner.clone().filter(|o| self.m.is_host(o));
        let key = match &owner {
            Some(Ty::Named(n, _)) => format!("{n}.{}", decl.name.name),
            _ => decl.name.name.clone(),
        };
        let Some(binds) = self.m.syms.externs.get(&key).cloned() else {
            return Err(());
        };
        let host = match &owner {
            Some(Ty::Named(n, _)) => self.m.syms.hosts.get(n).cloned(),
            _ => None,
        };
        let receiver = owner.clone().filter(|_| self.this.is_some());
        let declared = params;
        let with_receiver: Vec<Ty> = receiver
            .iter()
            .cloned()
            .chain(declared.iter().cloned())
            .collect();
        let params: &[Ty] = &with_receiver;
        // How each value crosses (`externs.rs`): a number, a `bool` or a string as itself,
        // anything else in the plain form the loader checks and turns into its shape.
        let mut types = std::mem::take(&mut self.m.js_types);
        // A member's class is described whatever its member takes, so that the loader has
        // the constructor it names (decision 0085).
        if let Some(o) = &owner {
            let _ = self.m.js_desc(o, &mut types);
        }
        let mut descs = Vec::new();
        let mut failed = None;
        for (i, t) in params.iter().enumerate() {
            // A function lent to JavaScript for the length of the call (decision 0085): the
            // way into it, and how its arguments and its result cross.
            if let Ty::Func(ps, r, caps) = t {
                let at = i
                    .checked_sub(receiver.is_some() as usize)
                    .and_then(|k| decl.params.get(k))
                    .map_or(decl.name.span, |p| p.ty.as_ref().map_or(p.span, |t| t.span));
                if !caps.open {
                    self.m.js_types = types;
                    return self.unsupported(
                        "a function JavaScript keeps (its type says what it uses)",
                        AFTER_V0_1,
                        at,
                    );
                }
                if matches!(&**r, Ty::Task(_)) {
                    self.m.js_types = types;
                    return self.unsupported(
                        "a waiting function lent to JavaScript",
                        AFTER_V0_1,
                        at,
                    );
                }
                let mut each = Vec::new();
                for p in ps.iter().chain(std::iter::once(&**r)) {
                    match self.m.js_desc(p, &mut types) {
                        Ok(d) => each.push(d),
                        Err(part) => {
                            failed = Some((part, at));
                            break;
                        }
                    }
                }
                if failed.is_some() {
                    break;
                }
                let ret_d = each.pop().unwrap_or_default();
                let name = self.m.lent_export(t);
                descs.push(format!(
                    "{{\"fn\":{},\"params\":[{}],\"ret\":{ret_d}}}",
                    externs::json_str(&name),
                    each.join(",")
                ));
                continue;
            }
            match self.m.js_desc(t, &mut types) {
                Ok(d) => descs.push(d),
                Err(part) => {
                    let at = i
                        .checked_sub(receiver.is_some() as usize)
                        .and_then(|k| decl.params.get(k));
                    failed = Some((
                        part,
                        at.map_or(decl.name.span, |p| p.ty.as_ref().map_or(p.span, |t| t.span)),
                    ));
                    break;
                }
            }
        }
        // A stream from the host (decision 0085): each item is what the result would be.
        let ret = match ret {
            Ty::Stream(item) if decl.is_async => {
                self.m.js_types = types;
                if let Some((part, span)) = failed {
                    return self.unsupported(&format!("an `extern` whose types aren't yet ones that cross to JavaScript (here `{part}`)"), AFTER_V0_1, span);
                }
                return self.host_stream(decl, &key, binds, params, descs, item, &param_types);
            }
            r => r,
        };
        // `Result<T, JsError>`: what JavaScript throws, or a value of the wrong shape, is
        // its `Err` (chapter 7).
        let js_result = match ret {
            Ty::Result(ok, err) if matches!(&**err, Ty::Named(n, a) if n == crate::check::symbols::JS_ERROR && a.is_empty()) => {
                Some((**ok).clone())
            }
            _ => None,
        };
        let ret_desc = match &js_result {
            Some(ok) => self
                .m
                .js_desc(ok, &mut types)
                .map(|d| format!("{{\"jsres\":{d}}}")),
            None => self.m.js_desc(ret, &mut types),
        };
        self.m.js_types = types;
        if let Some((part, span)) = failed {
            return self.unsupported(&format!("an `extern` whose types aren't yet ones that cross to JavaScript (here `{part}`)"), AFTER_V0_1, span);
        }
        let ret_desc = match ret_desc {
            Ok(d) => d,
            Err(part) => return self.unsupported(&format!("an `extern` whose types aren't yet ones that cross to JavaScript (here `{part}`)"), AFTER_V0_1, decl.ret.span),
        };
        // An `async extern`'s import is told which task waits, before its arguments.
        let import_params: Vec<ValType> = decl
            .is_async
            .then_some(ValType::I32)
            .into_iter()
            .chain(params.iter().zip(&param_types).map(|(t, vt)| {
                if crosses_as_itself(t) || self.m.is_host(t) {
                    *vt
                } else {
                    ValType::EXTERNREF
                }
            }))
            .collect();
        let import_results: Vec<ValType> = if crosses_as_itself(ret) || self.m.is_host(ret) {
            results.clone()
        } else {
            vec![ValType::EXTERNREF]
        };
        let sig: Sig = (param_types.clone(), results);
        let k = match self.m.externs.iter().position(|x| x.name == key) {
            Some(k) => k,
            None => {
                self.m.externs.push(ExternImport {
                    name: key.clone(),
                    binds,
                    host,
                    params: descs,
                    ret: ret_desc,
                    sig: (import_params, import_results),
                    is_async: decl.is_async,
                    stream: None,
                    limit: None,
                });
                self.m.externs.len() - 1
            }
        };
        if decl.is_async {
            self.task_id();
        }
        for (i, t) in params.iter().enumerate() {
            self.emit(Instruction::LocalGet(i as u32));
            if matches!(t, Ty::Func(..)) {
                self.lend();
            } else if !crosses_as_itself(t) && !self.m.is_host(t) {
                self.plain_out(t);
            }
        }
        if decl.is_async {
            // A pause, which ends when the promise settles or the task is cancelled; a
            // cancelled task unwinds here, what the import gave unread.
            self.pause_call(FuncKey::Extern(k as u32));
            self.cancelled_check();
        } else {
            self.call(FuncKey::Extern(k as u32));
        }
        if !crosses_as_itself(ret) && !self.m.is_host(ret) {
            self.plain_in(ret);
        }
        self.code.push(Instruction::End);
        Ok(sig)
    }

    /// The maker of a stream from the host (decision 0085): calls the JavaScript function
    /// through the `open` import, which keeps the iterable it gives, and makes a stream
    /// whose producer (`Member::HostStream`) pulls each item through `next` and `take`.
    #[allow(clippy::too_many_arguments)]
    fn host_stream(
        &mut self,
        decl: &FnDecl,
        key: &str,
        binds: crate::check::externs::Extern,
        params: &[Ty],
        descs: Vec<String>,
        item: &Ty,
        param_types: &[ValType],
    ) -> R<Sig> {
        let span = decl.ret.span;
        let item_vt = self.valtype(item, span)?;
        let mut types = std::mem::take(&mut self.m.js_types);
        let js_result = matches!(item, Ty::Result(_, err) if matches!(&**err, Ty::Named(n, a) if n == crate::check::symbols::JS_ERROR && a.is_empty()));
        let desc = match item {
            Ty::Result(ok, _) if js_result => self
                .m
                .js_desc(ok, &mut types)
                .map(|d| format!("{{\"jsres\":{d}}}")),
            t => self.m.js_desc(t, &mut types),
        };
        self.m.js_types = types;
        let desc = match desc {
            Ok(d) => d,
            Err(part) => return self.unsupported(&format!("an `extern` whose types aren't yet ones that cross to JavaScript (here `{part}`)"), AFTER_V0_1, span),
        };
        let raw = crosses_as_itself(item) || self.m.is_host(item);
        let import_params: Vec<ValType> = params
            .iter()
            .zip(param_types)
            .map(|(t, vt)| {
                if crosses_as_itself(t) || self.m.is_host(t) {
                    *vt
                } else {
                    ValType::EXTERNREF
                }
            })
            .collect();
        let any = "\"any\"".to_string();
        let handed = import_params.clone();
        let parts: [StreamPart; 4] = [
            (
                key.to_string(),
                descs,
                any.clone(),
                (import_params, vec![ValType::EXTERNREF]),
                false,
                "open",
            ),
            (
                format!("{key}#next"),
                vec![any.clone()],
                "\"bool\"".into(),
                (vec![ValType::I32, ValType::EXTERNREF], vec![ValType::I32]),
                true,
                "next",
            ),
            (
                format!("{key}#take"),
                vec![any.clone()],
                desc,
                (
                    vec![ValType::EXTERNREF],
                    if raw {
                        item_vt.into_iter().collect()
                    } else {
                        vec![ValType::EXTERNREF]
                    },
                ),
                false,
                "take",
            ),
            (
                format!("{key}#close"),
                vec![any],
                "\"void\"".into(),
                (vec![ValType::EXTERNREF], Vec::new()),
                false,
                "close",
            ),
        ];
        for (name, ps, r, sig, is_async, kind) in parts {
            if !self.m.externs.iter().any(|x| x.name == name) {
                self.m.externs.push(ExternImport {
                    name: name.clone(),
                    binds: binds.clone(),
                    host: None,
                    params: ps,
                    ret: r,
                    sig,
                    is_async,
                    stream: Some(kind),
                    limit: None,
                });
            }
        }
        for (i, t) in params.iter().enumerate() {
            self.emit(Instruction::LocalGet(i as u32));
            if matches!(t, Ty::Func(..)) {
                return self.unsupported(
                    "a function lent to a stream from the host",
                    AFTER_V0_1,
                    span,
                );
            }
            if !crosses_as_itself(t) && !self.m.is_host(t) {
                self.plain_out(t);
            }
        }
        // Nothing of the JavaScript runs yet: a stream that is made and never read calls
        // nothing and has nothing to be told (chapter 4). Its producer's first step is the
        // call, with the arguments as they were handed over here.
        let body = self
            .m
            .member_key(objects::Member::HostStream(key.to_string(), item.clone()));
        self.m.func(body);
        self.make_stream(body, &handed, item, span)?;
        self.code.push(Instruction::End);
        Ok((param_types.to_vec(), vec![ValType::EXTERNREF]))
    }

    /// `value.As<T>()` (decision 0085): a binding of the loader's own that hands the value
    /// back, so that it is checked as any binding's `Result<T, JsError>` is.
    fn js_as(&mut self, value: &Expr, made: &Ty, span: Span) -> R<Ty> {
        let Ty::Result(ok, _) = made else {
            return Err(());
        };
        self.valtype(made, span)?;
        let mut types = std::mem::take(&mut self.m.js_types);
        let desc = self.m.js_desc(ok, &mut types);
        self.m.js_types = types;
        let desc = match desc {
            Ok(d) => d,
            Err(part) => {
                return self.unsupported(
                    &format!("`As<{ok}>()`, where `{part}` doesn't yet cross from JavaScript"),
                    AFTER_V0_1,
                    span,
                )
            }
        };
        // One import for each type it is turned into. Two types may print alike, a `Cfg`
        // in each of two files: the descriptor says which, and the second has a name of
        // its own (what follows `#` is no part of what a message shows).
        let ret = format!("{{\"jsres\":{desc}}}");
        let shown = format!("JsValue.As<{ok}>");
        let k = match self
            .m
            .externs
            .iter()
            .position(|x| x.binds.member == Some("as") && x.ret == ret)
        {
            Some(k) => k,
            None => {
                let taken = self
                    .m
                    .externs
                    .iter()
                    .filter(|x| x.name.split('#').next() == Some(shown.as_str()))
                    .count();
                let key = if taken == 0 {
                    shown
                } else {
                    format!("{shown}#{taken}")
                };
                self.m.externs.push(ExternImport {
                    name: key,
                    binds: crate::check::externs::Extern {
                        js: "As".into(),
                        module: None,
                        signal: false,
                        member: Some("as"),
                    },
                    host: Some(Default::default()),
                    params: vec!["\"any\"".into()],
                    ret,
                    sig: (vec![ValType::EXTERNREF], vec![ValType::EXTERNREF]),
                    is_async: false,
                    stream: None,
                    limit: None,
                });
                self.m.externs.len() - 1
            }
        };
        if self.expr(value)? == Ty::Never {
            return Ok(Ty::Never);
        }
        self.call(FuncKey::Extern(k as u32));
        self.plain_in(made);
        Ok(made.clone())
    }

    /// A statement that couldn't be compiled has said why, always: one that gave up and
    /// said nothing would be left out of the program without a word, so that is the
    /// compiler's own fault, and reported as one. (Found when `Task.All` was given a plain
    /// function, decision 0078, and its statement vanished.)
    fn gave_up_silently(&mut self, span: Span) {
        if self.m.diags.is_empty() {
            let mut d = internal_error("a statement couldn't be compiled, and nothing said why");
            d.span = span;
            self.m.diags.push(d);
        }
    }

    fn emit(&mut self, ins: Instruction<'static>) {
        if self.at != NO_PLACE && self.marks.last().is_none_or(|m| m.1 != self.at) {
            self.marks.push((self.code.len() as u32, self.at));
        }
        self.code.push(ins);
    }

    /// Takes back the instructions from `len` on, and what was noted of where they came from.
    fn cut_back(&mut self, len: usize) {
        self.code.truncate(len);
        self.marks.retain(|m| (m.0 as usize) < len);
    }

    /// The checked type of `e`, with this copy's types in place of generic parameters.
    fn ty(&self, e: &Expr) -> Ty {
        // In an interface's default body, `this` is the type the body is compiled for.
        if let (ExprKind::This, Some(owner)) = (&e.kind, &self.owner) {
            return owner.clone();
        }
        self.ty_at(e.span)
    }

    /// The type of the expression at `span`, for this copy of the code.
    fn ty_at(&self, span: Span) -> Ty {
        match self.refined.get(&(span.start, span.end)) {
            Some(t) => t.clone(),
            None => self.concrete(self.m.types.at(span)),
        }
    }

    fn concrete(&self, t: Ty) -> Ty {
        if self.subst.is_empty() {
            t
        } else {
            t.subst(&self.subst)
        }
    }

    /// A written type, such as the `T` in `let best: T = ...`.
    fn written(&self, t: &Type) -> Ty {
        let names: Vec<String> = self.subst.iter().map(|(n, _)| n.clone()).collect();
        self.concrete(self.m.resolve(t, &names))
    }

    fn valtype(&mut self, t: &Ty, span: Span) -> R<Option<ValType>> {
        self.m.valtype_of(t).map_err(|inner| {
            let (what, phase) = type_feature(&inner);
            let span = self.m.blame.get(t).copied().unwrap_or(span);
            self.m.unsupported(&what, phase, span);
        })
    }

    /// The Wasm type of a value whose type was already checked, or `None`.
    fn vt(&mut self, t: &Ty) -> Option<ValType> {
        self.m.valtype_of(t).ok().flatten()
    }

    fn unsupported<T>(&mut self, what: &str, phase: u8, span: Span) -> R<T> {
        self.m.unsupported(what, phase, span);
        Err(())
    }

    fn new_local(&mut self, vt: ValType) -> u32 {
        self.locals.push(vt);
        let all = self.nparams + self.locals.len() as u32;
        if all == MAX_LOCALS + 1 {
            let at = match self.at {
                NO_PLACE => self.m.entry_at.start,
                at => at,
            };
            self.m.unsupported(
                "a function with this many variables (50,000 is the most WebAssembly allows, and some are the compiler's own)",
                2,
                Span { start: at, end: at },
            );
        }
        all - 1
    }

    /// The global for the next top-level binding, which is now in scope under `name`.
    fn top_global(&mut self, name: &str) -> usize {
        let gi = self.m.next_global;
        self.m.next_global += 1;
        self.scopes[0].insert(name.to_string(), Var::Global(gi));
        gi
    }

    /// A local of type `void`: it has no Wasm local, and reading it produces nothing.
    fn bind_void(&mut self, name: &str) {
        self.scopes
            .last_mut()
            .expect("a scope")
            .insert(name.to_string(), Var::Void);
    }

    fn bind_all(&mut self, binds: Vec<(String, u32, Ty)>) {
        for (name, idx, ty) in binds {
            self.bind(&name, idx, ty);
        }
    }

    fn bind(&mut self, name: &str, idx: u32, ty: Ty) {
        self.scopes
            .last_mut()
            .expect("a scope")
            .insert(name.to_string(), Var::Local(idx, ty));
    }

    /// In an interface's default body, is `name` something the interface doesn't have?
    /// Then it isn't a member at all, whatever the type the body is being built for has
    /// by that name: the body was written, and checked, without knowing that type.
    fn not_the_interfaces(&self, name: &str) -> bool {
        // In an `extend` of a type the program didn't declare, a bare name is never a
        // member either: the checker reaches those through `this` (decision 0062).
        if self
            .owner
            .as_ref()
            .is_some_and(|o| self.m.syms.ext(o).is_some())
        {
            return true;
        }
        self.home.as_ref().is_some_and(|home| {
            let name = &*self.m.member_name(home, name, Span::at(self.at));
            self.m.property_of(home, name).is_none() && self.m.method_sig(home, name).is_none()
        })
    }

    fn lookup(&self, name: &str) -> Option<Var> {
        for s in self.scopes.iter().rev() {
            if let Some(v) = s.get(name) {
                return Some(v.clone());
            }
        }
        if self.is_main {
            return None; // top-level bindings are in scope 0 once declared
        }
        // Inside a method, the type's own members come before top-level bindings. Fields are
        // variables; properties and methods are handled by the caller.
        if self.not_the_interfaces(name) {
            return self.global(name);
        }
        if let (Some(obj), Some(owner)) = (self.this, &self.owner) {
            let (goes, hidden) = self.goes(None, owner, name, Span::at(self.at));
            if let Some((field, ty)) = self.m.field_of(owner, name).filter(|_| !hidden) {
                return Some(Var::Field {
                    obj,
                    owner: owner.clone(),
                    field,
                    ty,
                });
            }
            if self.m.property_of(owner, &goes).is_some()
                || self.m.method_sig(owner, &goes).is_some()
            {
                return None;
            }
        }
        self.global(name)
    }

    /// The full name of what `name` means where the code being generated was written.
    fn full(&self, name: &str) -> String {
        self.m.full(name, Span::at(self.at))
    }

    /// The program's function `name`, as written here. The standard library's code has only its
    /// own: a program may call a function what the library calls a type (`Duration`), and a
    /// call the library made would then be one nothing declares.
    fn fn_index(&self, name: &str) -> Option<usize> {
        let i = *self.m.fn_names.get(self.full(name).as_str())?;
        let theirs = crate::check::std_ns::is_std(Span::at(self.at));
        (!theirs || crate::check::std_ns::is_std(self.m.fns[i].decl.name.span)).then_some(i)
    }

    /// Does the program have a type `name`, as written here?
    fn has_type(&self, name: &str) -> bool {
        self.m.type_names.contains_key(self.full(name).as_str())
    }

    /// A top-level `let` of the file this code is written in. The entry file's globals and
    /// a test file's are their own: code in another file of the project doesn't see them,
    /// whatever it calls its own names.
    fn global(&self, name: &str) -> Option<Var> {
        // Code with no place of its own is the program's start.
        let at = match self.at {
            NO_PLACE => self.m.entry_at.start,
            at => at,
        };
        let key = (self.m.file_of(at), name.to_string());
        self.m.global_names.get(&key).map(|&i| Var::Global(i))
    }

    /// `Std.Ai.LlmUsed`, a type of the library's written in full: what it goes by here, as the
    /// checker's `std_in_full` has it. Where `Std` is something of the program's own, a type, a
    /// member or a local, the checker read `Std.Ai` as a part of that and gave it a type, which
    /// a namespace never has.
    fn std_in_full(&self, e: &Expr) -> Option<String> {
        let ExprKind::Field { base, name } = &e.kind else {
            return None;
        };
        let outer = base;
        let ExprKind::Field { base, name: ns } = &base.kind else {
            return None;
        };
        let std = matches!(&base.kind, ExprKind::Name(id) if id.name == "Std")
            && self.m.types.at(outer.span) == Ty::Unknown;
        let known = |name: &str| self.m.syms.types.contains_key(name);
        std.then(|| crate::check::std_ns::in_full(&format!("Std.{}", ns.name), &name.name, known))?
            .filter(|name| known(name))
    }

    /// A declaration of the project written in full, `Acme.Orders.Find`: its full name, if
    /// `e` is such a chain of names and no local has the first of them.
    fn written_in_full(&self, e: &Expr) -> Option<String> {
        self.m.names?;
        let mut parts = Vec::new();
        let mut at = e;
        loop {
            match &at.kind {
                ExprKind::Field { base, name } => {
                    parts.push(name.name.as_str());
                    at = base;
                }
                ExprKind::Name(id) => {
                    if self.lookup(&id.name).is_some() || self.fn_index(&id.name).is_some() {
                        return None;
                    }
                    parts.push(id.name.as_str());
                    break;
                }
                _ => return None,
            }
        }
        parts.reverse();
        let full = self.full(&parts.join("."));
        (self.m.fn_names.contains_key(&full)
            || self.m.syms.types.contains_key(&full)
            || self.m.syms.consts.contains_key(&full))
        .then_some(full)
    }

    /// A constant of the project, by the name this code calls it or in full: its value is
    /// written here, as if it were the literal.
    fn constant(&mut self, name: &str, span: Span) -> Option<R<Ty>> {
        let full = self.full(name);
        self.constant_full(&full, span)
    }

    /// The constant whose full name is `full`, written here as its value.
    fn constant_full(&mut self, full: &str, span: Span) -> Option<R<Ty>> {
        self.m.syms.consts.get(full)?;
        // The project's step works every constant out before anything is built, so one
        // with no value here is the compiler's own mistake: no code, and it says so.
        let _ = span;
        let Some(value) = self.m.consts.and_then(|c| c.get(full)) else {
            return Some(Err(()));
        };
        Some(Ok(match value {
            Value::Int(n) => {
                self.emit(Instruction::I32Const(*n));
                Ty::Int
            }
            Value::Byte(n) => {
                self.emit(Instruction::I32Const(i32::from(*n)));
                Ty::Byte
            }
            Value::Long(n) => {
                self.emit(Instruction::I64Const(*n));
                Ty::Long
            }
            Value::Float(x) => {
                self.emit(Instruction::F32Const((*x).into()));
                Ty::Float
            }
            Value::Double(x) => {
                self.emit(Instruction::F64Const((*x).into()));
                Ty::Double
            }
            Value::Bool(b) => {
                self.emit(Instruction::I32Const(i32::from(*b)));
                Ty::Bool
            }
            Value::Str(s) => {
                self.string_const(s);
                Ty::Str
            }
        }))
    }

    /// A standard-library name such as `Assert`, unless the program has its own.
    fn is_std(&self, base: &Expr, name: &str) -> bool {
        matches!(&base.kind, ExprKind::Name(id)
            if id.name == name
                // (A top-level `let` of the same name doesn't hide it, as in the checker.)
                && matches!(self.lookup(name), None | Some(Var::Global(_)))
                && !self.has_type(name))
    }

    /// `Math`, unless the program has something of its own by that name.
    fn is_math(&self, base: &Expr) -> bool {
        matches!(&base.kind, ExprKind::Name(id)
            if id.name == "Math"
                && matches!(self.lookup("Math"), None | Some(Var::Global(_)))
                && !self.has_type("Math"))
    }

    fn call(&mut self, key: FuncKey) {
        let id = self.m.func(key);
        self.emit(Instruction::Call(id));
    }

    fn helper(&mut self, h: Helper) {
        self.call(FuncKey::Helper(h));
    }

    fn import(&mut self, i: Import) {
        self.call(FuncKey::Import(i));
    }

    /// A string constant. It is imported by its own text, and a name in a module has at most
    /// 100,000 bytes: a longer one, a schema with long comments, is joined from pieces.
    fn string_const(&mut self, s: &str) {
        const MOST: usize = 100_000;
        let mut rest = s;
        loop {
            let mut end = rest.len().min(MOST);
            while !rest.is_char_boundary(end) {
                end -= 1;
            }
            let id = self.m.global(GlobalKey::Str(rest[..end].to_string()));
            self.emit(Instruction::GlobalGet(id));
            if rest.len() < s.len() {
                self.import(Import::Concat);
            }
            rest = &rest[end..];
            if rest.is_empty() {
                return;
            }
        }
    }

    /// Branch depth from here to the innermost label of `kind`.
    /// Whether `e` makes a buffer of its own, which nothing else can be holding: `Bytes(n)`,
    /// `Buffer<T>(n)`, a string's `ToBytes()`, a list's `ToBuffer()`, or a slice of a
    /// buffer. A user's method of the same name isn't one of these: it may hand back a
    /// buffer it keeps.
    pub(super) fn makes_buffer(&self, e: &Expr) -> bool {
        self.makes_buffer_inner(e)
    }

    /// Whether a bare `name` called here is the language's own (`Bytes`, `Buffer`): the
    /// program has no local, function, type, or method of the type it is written in, by
    /// that name. The call and `makes_buffer` both ask this, so that a buffer a program's
    /// own `Bytes` gave is never freed as a temporary of the language's.
    ///
    /// `typed` says that the call has type arguments (`Buffer<int>(n)`).
    pub(super) fn language_s_own(&self, name: &str, typed: bool) -> bool {
        let method = match (&self.owner, self.not_the_interfaces(name)) {
            (Some(owner), false) => {
                let (goes, _) = self.goes(None, owner, name, Span::at(self.at));
                (self.m.method_sig(owner, &goes))
                    .is_some_and(|sig| !typed || !sig.generics.is_empty())
            }
            _ => false,
        };
        self.called(name, typed).is_none()
            && self.fn_index(name).is_none()
            && !self.has_type(name)
            && !method
    }

    /// The variable a call by the bare `name` calls, if it calls one. With type arguments,
    /// `typed`, a field of the type the code is in is passed over, as the checker does: what
    /// takes them is a generic method, a function or a type.
    fn called(&self, name: &str, typed: bool) -> Option<Var> {
        self.lookup(name)
            .filter(|v| !(typed && matches!(v, Var::Field { .. })))
    }

    fn makes_buffer_inner(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Call { callee, args } => match &callee.kind {
                ExprKind::Name(id) => {
                    id.name == "Bytes" && args.len() == 1 && self.language_s_own("Bytes", false)
                }
                ExprKind::Generic { base, .. } => {
                    matches!(&base.kind, ExprKind::Name(id) if id.name == "Buffer" && self.language_s_own("Buffer", true))
                }
                ExprKind::Field { base, name } => {
                    let of = self.ty(base);
                    matches!(
                        (&of, name.name.as_str()),
                        (Ty::Str, "ToBytes") | (Ty::List(_), "ToBuffer") | (Ty::Buffer(_), "Slice")
                    ) && !self.added(&of, name)
                }
                _ => false,
            },
            ExprKind::Index { base, index } => {
                matches!(index.kind, ExprKind::Range { .. })
                    && matches!(self.ty(base), Ty::Buffer(_))
            }
            _ => false,
        }
    }

    /// Frees the buffer in a local.
    fn free_local(&mut self, local: u32) {
        if self.streams.contains(&local) {
            self.close_stream(local);
            return;
        }
        self.emit(Instruction::LocalGet(local));
        self.buf_fn(buffers::BufFn::Free, &Ty::Void);
    }

    /// Frees the scoped buffers declared with at least `labels` labels open: all of them
    /// for a `return`, the ones inside a loop's body for a `break` or `continue`.
    fn free_scoped(&mut self, labels: usize) {
        let locals: Vec<u32> = self
            .scoped
            .iter()
            .filter(|s| s.2 >= labels)
            .map(|s| s.0)
            .collect();
        for local in locals {
            self.free_local(local);
        }
    }

    fn depth_of(&self, kind: Label) -> Option<u32> {
        let i = self.labels.iter().rposition(|l| *l == kind)?;
        Some((self.labels.len() - 1 - i) as u32)
    }

    fn block_type(&mut self, t: &Ty, span: Span) -> R<BlockType> {
        Ok(match self.valtype(t, span)? {
            Some(vt) => BlockType::Result(vt),
            None => BlockType::Empty,
        })
    }

    // ------------------------------------------------------------------------ statements

    /// Generates a statement. `Ok(false)` means control never gets past it.
    fn stmt(&mut self, s: &Stmt) -> R<bool> {
        let outer = std::mem::replace(&mut self.at, s.span.start);
        let done = self.stmt_inner(s);
        self.at = outer;
        done
    }

    fn stmt_inner(&mut self, s: &Stmt) -> R<bool> {
        match &s.kind {
            StmtKind::Expr { expr, .. } => {
                let t = self.expr_as(expr, &Ty::Void)?;
                // The checker's answer ends the block, whatever was generated: `while
                // (true) { }`, an `if` whose branches both end.
                if t != Ty::Never && self.ends(expr) {
                    self.emit(Instruction::Unreachable);
                    return Ok(false);
                }
                Ok(t != Ty::Never)
            }
            StmtKind::Let {
                pat,
                ty,
                init,
                mutable,
                otherwise: Some(b),
                ..
            } => {
                let saved = std::mem::replace(&mut self.let_mutable, *mutable);
                let top = self.is_main && self.scopes.len() == 1 && self.labels.is_empty();
                let r = self.let_else(pat, ty.as_ref(), init.as_ref(), b, top);
                self.let_mutable = saved;
                r
            }
            StmtKind::Let {
                pat,
                ty,
                init,
                mutable,
                scoped,
                ..
            } => {
                let saved = std::mem::replace(&mut self.let_mutable, *mutable);
                let r = self.let_stmt(pat, ty.as_ref(), init.as_ref());
                self.let_mutable = saved;
                if let (Ok(true), PatternKind::Name(id)) = (&r, &pat.kind) {
                    // `using`, or a buffer made right here that the compiler can see never
                    // leaves the block.
                    let local = !*mutable
                        && self
                            .local_lets
                            .last()
                            .is_some_and(|lets| lets.contains(&(id.span.start, id.span.end)))
                        && init.as_ref().is_some_and(|e| self.makes_buffer(e));
                    if *scoped || local {
                        match self.lookup(&id.name) {
                            Some(Var::Local(l, Ty::Buffer(_))) => {
                                self.scoped.push((l, self.scopes.len(), self.labels.len()));
                            }
                            _ if *scoped => {
                                return self.unsupported("`using` here", 2, s.span);
                            }
                            _ => {}
                        }
                    }
                }
                r
            }
            StmtKind::Item(item) => {
                let what = match item.kind {
                    ItemKind::Function(_) => "a function declared inside a block",
                    _ => "a declaration inside a block",
                };
                self.unsupported(what, 2, item.span)
            }
        }
    }

    fn let_stmt(&mut self, pat: &Pattern, ty: Option<&Type>, init: Option<&Expr>) -> R<bool> {
        let top = self.is_main && self.scopes.len() == 1 && self.labels.is_empty();
        // `let path = todo();`: the value never arrives, so there is nothing to bind and
        // nothing after it in the block runs.
        // (At the top level too: what reads the name there never runs either.)
        let _ = top;
        if let (None, Some(e)) = (ty, init) {
            if self.ends(e) {
                self.expr(e)?;
                self.emit(Instruction::Unreachable);
                return Ok(false);
            }
        }
        let before = self.code.len();
        let first_global = self.m.next_global;
        let r = self.let_inner(pat, ty, init, top);
        if top {
            // Top-level bindings take the globals `declare_global` made for them, in order,
            // even when this one failed, so the ones after it get their own.
            let t = self.m.let_type(ty, init);
            self.m.next_global = first_global + self.m.top_bindings(pat, &t).len();
        }
        if r.is_err() {
            self.gave_up_silently(pat.span);
            // Later uses of these names would only repeat the error.
            self.cut_back(before);
            let mut names = Vec::new();
            pattern_names(pat, &mut names);
            for n in names {
                self.scopes
                    .last_mut()
                    .expect("a scope")
                    .insert(n, Var::Failed);
            }
        }
        r
    }

    fn let_inner(
        &mut self,
        pat: &Pattern,
        ty: Option<&Type>,
        init: Option<&Expr>,
        top: bool,
    ) -> R<bool> {
        match &pat.kind {
            PatternKind::Name(id) => {
                let t = match (ty, init) {
                    (Some(t), _) => self.written(t),
                    (None, Some(e)) => self.ty(e),
                    (None, None) => {
                        return self.unsupported("a `let` without a value", 2, pat.span)
                    }
                };
                let span = ty.map_or(pat.span, |t| t.span);
                // A value whose type can't be compiled: what makes it usually says why
                // better than its type does.
                if let (Err(_), Some(e)) = (self.m.valtype_of(&t), init) {
                    if !self.ty(e).is_vague() || !matches!(e.kind, ExprKind::Name(_)) {
                        let before = self.code.len();
                        self.expr(e)?;
                        self.cut_back(before);
                    }
                }
                let Some(vt) = self.valtype(&t, span)? else {
                    // `let x = G();` with a `void` G: run it; `x` is `()` and needs no storage.
                    if let Some(e) = init {
                        if self.expr_as(e, &Ty::Void)? == Ty::Never {
                            return Ok(false);
                        }
                    }
                    if top {
                        self.top_global(&id.name);
                    } else {
                        self.bind_void(&id.name);
                    }
                    return Ok(true);
                };
                if let Some(e) = init {
                    let it = self.expr_as(e, &t)?;
                    if it == Ty::Never {
                        return Ok(false);
                    }
                }
                if top {
                    let gi = self.top_global(&id.name);
                    let id_v = self.m.global(GlobalKey::User(gi));
                    if init.is_some() {
                        self.emit(Instruction::GlobalSet(id_v));
                    }
                } else {
                    let idx = self.new_local(vt);
                    if init.is_some() {
                        self.emit(Instruction::LocalSet(idx));
                    }
                    self.declare(&id.name, idx, t, span)?;
                }
                Ok(true)
            }
            // (`let () = F();` holds nothing either.)
            PatternKind::Wild | PatternKind::Lit(Lit::Unit) => match init {
                Some(e) => Ok(self.expr_as(e, &Ty::Void)? != Ty::Never),
                None => Ok(true),
            },
            PatternKind::Tuple(pats) => {
                let Some(Expr {
                    kind: ExprKind::Tuple(elems),
                    ..
                }) = init
                else {
                    return self.let_pattern(pat, ty, init, top);
                };
                if ty.is_some() {
                    return self.let_pattern(pat, ty, init, top);
                }
                // Only plain names here; anything else, including a case name such as
                // `Empty`, goes through the pattern compiler.
                let plain = pats.iter().zip(elems).all(|(p, e)| match &p.kind {
                    PatternKind::Wild => true,
                    PatternKind::Name(id) => self.unit_case(&self.ty(e), &id.name).is_none(),
                    _ => false,
                });
                if !plain {
                    return self.let_pattern(pat, ty, init, top);
                }
                // Evaluate every element first, so `let (a, b) = (b, a)` swaps.
                let mut temps = Vec::new();
                for e in elems {
                    let t = self.ty(e);
                    let Some(vt) = self.valtype(&t, e.span)? else {
                        self.expr_as(e, &Ty::Void)?;
                        temps.push(None);
                        continue;
                    };
                    self.expr_as(e, &t)?;
                    let tmp = self.new_local(vt);
                    self.emit(Instruction::LocalSet(tmp));
                    temps.push(Some((tmp, t)));
                }
                for (p, temp) in pats.iter().zip(temps) {
                    match (&p.kind, temp) {
                        (PatternKind::Name(id), Some((tmp, t))) => {
                            if top {
                                let gi = self.top_global(&id.name);
                                let gv = self.m.global(GlobalKey::User(gi));
                                self.emit(Instruction::LocalGet(tmp));
                                self.emit(Instruction::GlobalSet(gv));
                            } else {
                                self.declare(&id.name, tmp, t, p.span)?;
                            }
                        }
                        (PatternKind::Name(id), None) => {
                            if top {
                                self.top_global(&id.name);
                            } else {
                                self.bind_void(&id.name);
                            }
                        }
                        (PatternKind::Wild, _) => {}
                        _ => {
                            return self.unsupported("nested patterns in a `let`", 2, p.span);
                        }
                    }
                }
                Ok(true)
            }
            PatternKind::Case { .. } => self.let_pattern(pat, ty, init, top),
            _ => self.unsupported("this pattern in a `let`", 2, pat.span),
        }
    }

    // ------------------------------------------------------------------------ expressions

    /// Generates `e` and leaves a value of type `want` on the stack (nothing for `void`).
    /// Returns the type `e` produced.
    fn expr_as(&mut self, e: &Expr, want: &Ty) -> R<Ty> {
        // A turn of a loop the program wrote: its body (decision 0093).
        if self.m.steps && self.turns.contains(&(e.span.start, e.span.end)) {
            self.count_step();
        }
        // A number literal the checker typed differently from what's needed here.
        if want.is_numeric() && literal_number(e) && self.ty(e) != *want {
            self.number_as(e, want)?;
            return Ok(want.clone());
        }
        // `(Version(2, 0), Money(5))` where a `(Display, Display)` is wanted: each part is
        // made as the type wanted there.
        if let (ExprKind::Tuple(items), Ty::Tuple(ws)) = (&e.kind, want) {
            if items.len() == ws.len() && self.ty(e) != *want {
                return self.tuple(items, want, e.span);
            }
        }
        let t = self.expr_with(e, Some(want))?;
        // A function that gives a `T` where one that gives a `Task<T>` is wanted (decision
        // 0078): wrapped as one whose task has finished by the time it is given.
        if let (Ty::Func(_, r, _), Ty::Func(_, wr, _)) = (&t, want) {
            if matches!(&**wr, Ty::Task(_)) && !matches!(&**r, Ty::Task(_)) {
                self.as_task_fn(&t, want, e.span)?;
                return Ok(want.clone());
            }
        }
        let have = self.vt(&t);
        let need = self.valtype(want, e.span)?;
        match (have, need) {
            // An object where an interface value is wanted: pair it with its vtable.
            (Some(h), Some(n)) if h != n && self.m.is_interface(want) => {
                self.as_interface(&t, want, e.span)?;
                return Ok(want.clone());
            }
            (Some(h), Some(n)) if h != n => {
                return self.unsupported(&format!("using a `{t}` as a `{want}` here"), 2, e.span);
            }
            (Some(_), None) => self.emit(Instruction::Drop),
            // `e` never finishes (it returned or panicked), or the checker proved this point
            // unreachable (a function body whose every path returns).
            (None, Some(_)) => self.emit(Instruction::Unreachable),
            _ => {}
        }
        Ok(t)
    }

    /// Generates `e`, leaving its value on the stack, and returns its type.
    fn expr(&mut self, e: &Expr) -> R<Ty> {
        self.expr_with(e, None)
    }

    fn expr_with(&mut self, e: &Expr, want: Option<&Ty>) -> R<Ty> {
        // What `e` turns into comes from `e`; when it's done, the code is its parent's again.
        let outer = std::mem::replace(&mut self.at, e.span.start);
        let made = self.expr_inner(e, want);
        self.at = outer;
        let t = made?;
        if t == Ty::Never {
            self.emit(Instruction::Unreachable);
        }
        Ok(t)
    }

    /// A number literal, possibly negated, as a value of type `t`.
    fn number_as(&mut self, e: &Expr, t: &Ty) -> R {
        match &e.kind {
            ExprKind::Lit(lit) => self.lit(lit, t, e.span, false),
            ExprKind::Unary { expr, .. } => match &expr.kind {
                ExprKind::Lit(lit) => self.lit(lit, t, e.span, true),
                _ => Err(()),
            },
            _ => Err(()),
        }
    }

    /// Does working out `e` never finish? The checker decided for the code as written
    /// (`Types::diverges`). The one thing it can't see is generic code made for a type
    /// parameter that is `never` (`Try<never>` calling its `Func<T>`): there the type
    /// this copy gives `e` says so.
    fn ends(&mut self, e: &Expr) -> bool {
        self.m.types.diverges(e.span) || self.ty(e) == Ty::Never
    }

    fn bare_never(&mut self, e: &Expr) -> bool {
        self.ends(e) && !self.cut_short(e)
    }

    /// Is `e` cut short: does a part of it that always runs never finish? Then nothing
    /// of `e` itself is ever done, whatever its type would have been.
    fn cut_short(&mut self, e: &Expr) -> bool {
        operands(e).iter().any(|op| self.ends(op))
    }

    /// An expression with an operand that never finishes and has no type of its own:
    /// what comes before it runs, for what it does, and then the hole stops the program.
    /// Apart from `expr_inner`, whose size on the stack limits how deep code can nest.
    #[inline(never)]
    fn cut(&mut self, e: &Expr) -> R<Ty> {
        for op in operands(e) {
            let ends = self.bare_never(op) || self.cut_short(op);
            let t = self.ty(op);
            // A name that isn't a value (a type, a module) has nothing to run.
            if !ends && self.vt(&t).is_none() {
                continue;
            }
            self.expr(op)?;
            if ends {
                // Whatever it left behind, nothing after this runs.
                self.emit(Instruction::Unreachable);
                return Ok(Ty::Never);
            }
            let made = self.ty(op);
            if self.vt(&made).is_some() {
                self.emit(Instruction::Drop);
            }
        }
        Ok(Ty::Never)
    }

    fn expr_inner(&mut self, e: &Expr, want: Option<&Ty>) -> R<Ty> {
        if self.cut_short(e) {
            return self.cut(e);
        }
        if self.m.types.diverges(e.span) {
            match &e.kind {
                // A name whose value never arrived: nothing that reads it runs.
                ExprKind::Name(_) => {
                    self.emit(Instruction::Unreachable);
                    return Ok(Ty::Never);
                }
                // `a++`, `a += 1` on one.
                ExprKind::IncDec { target, .. } | ExprKind::Assign { target, .. }
                    if matches!(target.kind, ExprKind::Name(_))
                        && self.m.types.diverges(target.span) =>
                {
                    self.emit(Instruction::Unreachable);
                    return Ok(Ty::Never);
                }
                // Calling one: `let f = todo(); f(1)`.
                ExprKind::Call { callee, .. }
                    if self
                        .m
                        .types
                        .diverges(crate::check::called_name(callee).span) =>
                {
                    self.emit(Instruction::Unreachable);
                    return Ok(Ty::Never);
                }
                // `for (var i = todo(); ...)`: the loop never starts.
                ExprKind::For {
                    init: Some(first), ..
                } => {
                    if let StmtKind::Let { init: Some(v), .. } | StmtKind::Expr { expr: v, .. } =
                        &first.kind
                    {
                        if self.m.types.diverges(v.span) {
                            self.expr(v)?;
                            self.emit(Instruction::Unreachable);
                            return Ok(Ty::Never);
                        }
                    }
                }
                _ => {}
            }
        }
        let mut t = self.ty(e);
        // `Chain.End` passed where a `Chain<int>` is wanted: the checker typed it before it
        // knew `T`, so take the type arguments from what's wanted here.
        if let Some(w) = want {
            let same_kind = match (&t, w) {
                (Ty::Named(n, _), Ty::Named(m, _)) => n == m,
                (Ty::Option(_), Ty::Option(_))
                | (Ty::Result(..), Ty::Result(..))
                | (Ty::List(_), Ty::List(_))
                | (Ty::Map(..), Ty::Map(..))
                | (Ty::Set(_), Ty::Set(_))
                | (Ty::Deque(_), Ty::Deque(_))
                | (Ty::Buffer(_), Ty::Buffer(_))
                | (Ty::Func(..), Ty::Func(..)) => true,
                _ => false,
            };
            if same_kind && !objects::is_concrete(&t) && objects::is_concrete(w) {
                t = w.clone();
                self.refined.insert((e.span.start, e.span.end), t.clone());
            }
        }
        // An `if`, `match` or block whose value is thrown away is generated without one, so
        // `match x { 0 => Console.Print("zero"), ... }` works as a statement.
        let discarded = want == Some(&Ty::Void) && t != Ty::Never;
        if discarded
            && matches!(
                e.kind,
                ExprKind::If { .. } | ExprKind::Match { .. } | ExprKind::Block(_)
            )
        {
            t = Ty::Void;
        }
        match &e.kind {
            ExprKind::Lit(lit) => {
                if self.m.types.statement(e.span).is_some() {
                    let Lit::Str(parts) = lit else { return Err(()) };
                    return self.sql(parts, e.span);
                }
                self.lit(lit, &t, e.span, false)?;
                Ok(t)
            }
            // `None`, of the `Option` type wanted here.
            ExprKind::Name(id) if id.name == "None" && self.lookup("None").is_none() => {
                if !matches!(t, Ty::Option(_)) {
                    return self.unsupported("a `None` whose type isn't known", 2, e.span);
                }
                self.case_value(&t, 1, None, e.span)
            }
            ExprKind::Name(id) => self.name(id, e.span),
            ExprKind::Unary { op, expr } => self.unary(*op, expr, &t, e.span),
            ExprKind::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, &t, e.span),
            ExprKind::Assign { op, target, value } => {
                self.assign(*op, target, value)?;
                Ok(Ty::Void)
            }
            ExprKind::IncDec { target, inc } => {
                let op = if *inc { BinOp::Add } else { BinOp::Sub };
                let (var, vt) = self.target(target)?;
                self.get(&var);
                self.one(&vt, target.span)?;
                self.arith(op, &vt, target.span)?;
                self.set(&var);
                Ok(Ty::Void)
            }
            ExprKind::If {
                cond,
                then,
                otherwise,
            } => {
                // Names bound by `is` in the condition are in scope in `then`.
                let mark = self.is_binds.len();
                self.expr_as(cond, &Ty::Bool)?;
                let bound = self.is_binds.split_off(mark);
                self.scopes.push(HashMap::new());
                let r = (|| {
                    self.bind_all(bound);
                    let bt = self.block_type(&t, e.span)?;
                    self.emit(Instruction::If(bt));
                    self.labels.push(Label::Plain);
                    self.expr_as(then, &t)
                })();
                self.scopes.pop();
                r?;
                if let Some(o) = otherwise {
                    self.emit(Instruction::Else);
                    self.expr_as(o, &t)?;
                }
                self.labels.pop();
                self.emit(Instruction::End);
                Ok(t)
            }
            ExprKind::Block(b) => {
                self.block(b, &t)?;
                Ok(t)
            }
            ExprKind::Match { scrutinee, arms } => self.match_expr(scrutinee, arms, &t, e.span),
            ExprKind::While { cond, body } => {
                self.turn(body);
                self.scopes.push(HashMap::new());
                let r = self.loop_(Some(cond), None, body, &[]);
                self.scopes.pop();
                r?;
                Ok(Ty::Void)
            }
            ExprKind::For {
                init,
                cond,
                step,
                body,
            } => {
                self.turn(body);
                // Each turn of the loop has its own `var` (decision 0068): a lambda made in
                // one turn keeps that turn's value. Captured, it lives in a box, and a new
                // box holding the same value is made before each step.
                let mut inside = std::collections::HashSet::new();
                crate::syntax::walk::lambda_names(e, &mut inside);
                self.captured.push(inside);
                self.scopes.push(HashMap::new());
                let r = (|| {
                    if let Some(s) = init {
                        self.stmt(s)?;
                    }
                    let fresh: Vec<(u32, u32)> = self
                        .scopes
                        .last()
                        .map(|s| {
                            s.values()
                                .filter_map(|v| match v {
                                    Var::Boxed { local, idx, .. } => Some((*local, *idx)),
                                    _ => None,
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    self.loop_(cond.as_deref(), step.as_deref(), body, &fresh)
                })();
                self.scopes.pop();
                self.captured.pop();
                r?;
                Ok(Ty::Void)
            }
            ExprKind::Foreach {
                is_await,
                pat,
                iter,
                body,
            } => {
                self.turn(body);
                if *is_await {
                    self.await_foreach(pat, iter, body)?;
                    return Ok(Ty::Void);
                }
                self.foreach(pat, iter, body)?;
                Ok(Ty::Void)
            }
            ExprKind::Return(value) => {
                let ret = self.ret.clone();
                if let Some(v) = value {
                    self.expr_as(v, &ret)?;
                }
                if let (true, Some(this)) = (self.returns_this, self.this) {
                    self.emit(Instruction::LocalGet(this));
                }
                self.free_scoped(0);
                self.close_owner();
                self.emit(Instruction::Return);
                Ok(Ty::Never)
            }
            ExprKind::Break | ExprKind::Continue => {
                let kind = if matches!(e.kind, ExprKind::Break) {
                    Label::Break
                } else {
                    Label::Continue
                };
                let depth = self
                    .depth_of(kind)
                    .expect("the checker allows it only in loops");
                // Buffers declared inside the loop's body go with this turn of it.
                self.free_scoped(self.labels.len() - depth as usize);
                self.emit(Instruction::Br(depth));
                Ok(Ty::Never)
            }
            ExprKind::Call { callee, args } => self.call_expr(callee, args, e.span),
            ExprKind::Field { base, name } => {
                if let Some(full) = self.written_in_full(e) {
                    if let Some(&i) = self.m.fn_names.get(&full) {
                        return self.named_fn(i, e.span);
                    }
                    if let Some(written) = self.constant(&full, e.span) {
                        return written;
                    }
                }
                match self.ty(base) {
                    bt if self.added(&bt, name) => {}
                    bt @ Ty::List(_) => return self.list_property(base, &bt, name),
                    bt @ (Ty::Map(..) | Ty::Set(_)) => return self.map_property(base, &bt, name),
                    bt @ Ty::Deque(_) => return self.deque_property(base, &bt, name),
                    bt @ Ty::Buffer(_) => return self.buffer_property(base, &bt, name),
                    _ => {}
                }
                if self.ty(base) == Ty::Str && !self.added(&Ty::Str, name) {
                    return self.string_property(base, name);
                }
                if matches!(base.kind, ExprKind::Generic { .. }) {
                    return self.unsupported("members of a generic type used this way", 2, e.span);
                }
                if let Some(t) = self.member_value(base, name, e.span)? {
                    return Ok(t);
                }
                if self.is_math(base) {
                    return self.math_const(name);
                }
                // A base that can't be compiled is the real problem; report that one.
                if !self.ty(base).is_vague() && !matches!(self.ty(base), Ty::TypeName(_)) {
                    self.expr(base)?;
                }
                let what = match self.ty(base) {
                    Ty::Str => "this string member".to_string(),
                    Ty::TypeName(_) | Ty::Unknown | Ty::Opaque(..) => match &base.kind {
                        ExprKind::Name(b) => format!("`{}.{}`", b.name, name.name),
                        _ => format!("`.{}`", name.name),
                    },
                    other => type_feature(&other).0,
                };
                self.unsupported(&what, 0, e.span)
            }
            ExprKind::Tuple(items) => self.tuple(items, &t, e.span),
            ExprKind::This => match (self.this, self.owner.clone()) {
                (Some(this), Some(owner)) => {
                    self.emit(Instruction::LocalGet(this));
                    Ok(owner)
                }
                _ => self.unsupported("`this` here", 2, e.span),
            },
            ExprKind::OptField { base, name, .. } => self.opt_member(base, name, None, e.span),
            ExprKind::Generic { .. } => self.unsupported("generic code", 2, e.span),
            ExprKind::Index { base, index } if matches!(self.ty(base), Ty::Map(..)) => {
                let bt = self.ty(base);
                self.map_index(base, index, &bt)
            }
            ExprKind::Index { base, index } if matches!(self.ty(base), Ty::Buffer(_)) => {
                self.buffer_index(base, index)
            }
            ExprKind::Index { base, index } => self.index(base, index, e.span),
            ExprKind::Try(inner) => self.try_(inner, e.span),
            ExprKind::Await(inner) => self.await_expr(inner, e.span),
            ExprKind::Yield(value) => self.yield_expr(value, e.span),
            ExprKind::Lambda { params, body } => self.lambda(params, body, &t, e.span),
            ExprKind::List(items) => self.list_lit(items, &t, e.span),
            ExprKind::Map(entries) => self.map_lit(entries, &t, e.span),
            ExprKind::Range { .. } => self.unsupported("a range outside a `foreach`", 2, e.span),
            ExprKind::Is { expr, pat } => self.is_expr(expr, pat),
            ExprKind::With { base, fields } => self.with(base, fields, e.span),
            ExprKind::Error => Err(()),
        }
    }

    fn block(&mut self, b: &Block, t: &Ty) -> R {
        // A `var` declared here that a lambda in this block mentions lives in a box.
        let mut inside = std::collections::HashSet::new();
        crate::syntax::walk::block_children(b, &mut |c| {
            crate::syntax::walk::lambda_names(c, &mut inside)
        });
        self.captured.push(inside);
        self.local_lets.push(crate::syntax::walk::local_lets(b));
        self.scopes.push(HashMap::new());
        let r = self.block_inner(b, t);
        // The block's own buffers are freed here; `return`, `break` and `continue` free
        // them on their way out.
        let depth = self.scopes.len();
        let mine: Vec<u32> = self
            .scoped
            .iter()
            .filter(|s| s.1 == depth)
            .map(|s| s.0)
            .collect();
        self.scoped.retain(|s| s.1 != depth);
        if r.is_ok() {
            for local in mine {
                self.free_local(local);
            }
        }
        self.scopes.pop();
        self.local_lets.pop();
        self.captured.pop();
        r
    }

    fn block_inner(&mut self, b: &Block, t: &Ty) -> R {
        for s in &b.stmts {
            if !self.stmt(s)? {
                // Everything after this is dead; the stack is polymorphic here.
                return Ok(());
            }
        }
        match &b.tail {
            Some(tail) => {
                self.expr_as(tail, t)?;
            }
            None => {
                if self.valtype(t, b.span)?.is_some() {
                    self.emit(Instruction::Unreachable);
                }
            }
        }
        Ok(())
    }

    fn name(&mut self, id: &Ident, span: Span) -> R<Ty> {
        match self.lookup(&id.name) {
            Some(Var::Failed) => Err(()),
            Some(var) => {
                let t = self.var_ty(&var);
                if self.valtype(&t, span)?.is_some() {
                    self.get(&var);
                }
                Ok(t)
            }
            None if self.own_property(&id.name).is_some() => {
                let (owner, name, ty) = self.own_property(&id.name).expect("checked");
                let this = self.this.expect("only methods have properties in scope");
                self.emit(Instruction::LocalGet(this));
                let key = match self.home.clone() {
                    Some(home) if self.m.inherits_property(&owner, &home, &name) => {
                        Member::PropFrom(owner, home, name)
                    }
                    _ => Member::Prop(owner, name),
                };
                let key = self.m.member_key(key);
                self.call(key);
                Ok(ty)
            }
            None if self.fn_index(&id.name).is_some() => {
                let i = self.fn_index(&id.name).expect("just looked up");
                self.named_fn(i, span)
            }
            None => {
                if let Some(written) = self.constant(&id.name, span) {
                    return written;
                }
                let method = self.owner.clone().is_some_and(|o| {
                    let (goes, _) = self.goes(None, &o, &id.name, span);
                    self.m.method_sig(&o, &goes).is_some()
                });
                let what = match id.name.as_str() {
                    "None" => "optional values".to_string(),
                    _ if method => "a method used as a value".to_string(),
                    _ => format!("`{}`", id.name),
                };
                self.unsupported(&what, 2, span)
            }
        }
    }

    fn var_ty(&self, var: &Var) -> Ty {
        match var {
            Var::Local(_, t) => t.clone(),
            Var::Global(i) => self.m.globals[*i].ty.clone(),
            Var::Failed => Ty::Unknown,
            Var::Void => Ty::Void,
            Var::Field { ty, .. }
            | Var::Elem { ty, .. }
            | Var::Boxed { ty, .. }
            | Var::BufElem { ty, .. }
            | Var::Entry { ty, .. } => ty.clone(),
        }
    }

    fn get(&mut self, var: &Var) {
        match var {
            Var::Local(i, _) => self.emit(Instruction::LocalGet(*i)),
            Var::Global(i) => {
                let g = self.m.global(GlobalKey::User(*i));
                self.emit(Instruction::GlobalGet(g));
            }
            Var::Field {
                obj, owner, field, ..
            } => {
                self.emit(Instruction::LocalGet(*obj));
                self.field_get(owner, *field);
            }
            Var::Elem {
                list, index, lt, ..
            } => self.elem_get(*lt, *list, *index),
            Var::Entry {
                map, key, map_ty, ..
            } => self.entry_get(*map, *key, map_ty),
            Var::BufElem { buf, index, b, ty } => self.buffer_get(*b, *buf, *index, ty),
            Var::Boxed { local, idx, .. } => {
                self.emit(Instruction::LocalGet(*local));
                self.emit(Instruction::StructGet {
                    struct_type_index: *idx,
                    field_index: 0,
                });
            }
            Var::Failed | Var::Void => {}
        }
    }

    fn set(&mut self, var: &Var) {
        match var {
            Var::Local(i, _) => self.emit(Instruction::LocalSet(*i)),
            Var::Global(i) => {
                let g = self.m.global(GlobalKey::User(*i));
                self.emit(Instruction::GlobalSet(g));
            }
            Var::Field {
                obj,
                owner,
                field,
                ty,
            } => {
                // `struct.set` takes the object below the value.
                let Some(vt) = self.vt(ty) else { return };
                let tmp = self.new_local(vt);
                self.emit(Instruction::LocalSet(tmp));
                self.emit(Instruction::LocalGet(*obj));
                self.emit(Instruction::LocalGet(tmp));
                let s = self.m.struct_index(owner);
                self.emit(Instruction::StructSet {
                    struct_type_index: s,
                    field_index: *field,
                });
            }
            Var::Elem {
                list, index, lt, ..
            } => self.elem_set(*lt, *list, *index),
            Var::Entry {
                map,
                key,
                map_ty,
                ty,
            } => self.entry_set(*map, *key, map_ty, ty),
            Var::BufElem { buf, index, b, ty } => self.buffer_set(*b, *buf, *index, ty),
            Var::Boxed { local, idx, ty } => {
                let Some(vt) = self.vt(ty) else { return };
                let tmp = self.new_local(vt);
                self.emit(Instruction::LocalSet(tmp));
                self.emit(Instruction::LocalGet(*local));
                self.emit(Instruction::LocalGet(tmp));
                self.emit(Instruction::StructSet {
                    struct_type_index: *idx,
                    field_index: 0,
                });
            }
            Var::Failed | Var::Void => {}
        }
    }

    /// The variable an assignment or `++` writes to.
    fn target(&mut self, target: &Expr) -> R<(Var, Ty)> {
        match &target.kind {
            ExprKind::Name(id) => match self.lookup(&id.name) {
                Some(Var::Failed) => Err(()),
                Some(var) => {
                    let t = self.var_ty(&var);
                    self.valtype(&t, target.span)?;
                    Ok((var, t))
                }
                None => self.unsupported(&format!("assigning to `{}`", id.name), 2, target.span),
            },
            ExprKind::Field { base, name } => {
                let bt = self.ty(base);
                let Some((field, ty)) = self.m.field_of(&bt, &name.name) else {
                    return self.unsupported("assigning to this", 2, target.span);
                };
                let Some(vt) = self.valtype(&bt, base.span)? else {
                    return Err(());
                };
                self.expr_as(base, &bt)?;
                let obj = self.new_local(vt);
                self.emit(Instruction::LocalSet(obj));
                self.valtype(&ty, target.span)?;
                Ok((
                    Var::Field {
                        obj,
                        owner: bt,
                        field,
                        ty: ty.clone(),
                    },
                    ty,
                ))
            }
            ExprKind::Index { base, index } if matches!(self.ty(base), Ty::Map(..)) => {
                let bt = self.ty(base);
                self.map_target(base, index, &bt)
            }
            ExprKind::Index { base, index } if matches!(self.ty(base), Ty::Buffer(_)) => {
                self.buffer_target(base, index)
            }
            ExprKind::Index { base, index } => self.index_target(base, index, target.span),
            _ => self.unsupported("this assignment", 2, target.span),
        }
    }

    fn assign(&mut self, op: AssignOp, target: &Expr, value: &Expr) -> R {
        if let (AssignOp::Set, ExprKind::Tuple(targets)) = (op, &target.kind) {
            return self.assign_tuple(targets, value);
        }
        let (var, t) = self.target(target)?;
        if self.vt(&t).is_none() {
            // A `void` variable has no storage; just run the value.
            self.expr_as(value, &Ty::Void)?;
            return Ok(());
        }
        if (op, &t) == (AssignOp::Add, &Ty::Str) {
            self.get(&var);
            let vt = self.expr(value)?;
            if vt == Ty::Never {
                return Ok(());
            }
            self.stringify(&vt, value.span)?;
            self.import(Import::Concat);
            self.set(&var);
            return Ok(());
        }
        let bin = match op {
            AssignOp::Set => None,
            AssignOp::Add => Some(BinOp::Add),
            AssignOp::Sub => Some(BinOp::Sub),
            AssignOp::Mul => Some(BinOp::Mul),
            AssignOp::Div => Some(BinOp::Div),
            AssignOp::Rem => Some(BinOp::Rem),
        };
        if let Some(op) = bin {
            self.get(&var);
            let vt = self.expr_as(value, &t)?;
            if vt == Ty::Never {
                return Ok(());
            }
            self.arith(op, &t, value.span)?;
        } else if self.expr_as(value, &t)? == Ty::Never {
            return Ok(());
        }
        self.set(&var);
        Ok(())
    }

    /// `(a, b) = (b, a + b)`: every value is computed before any variable changes.
    fn assign_tuple(&mut self, targets: &[Expr], value: &Expr) -> R {
        // `(a, b) = todo();`: nothing is assigned, the hole stops the program first.
        let hole = matches!(&value.kind, ExprKind::Call { callee, .. }
            if matches!(&callee.kind, ExprKind::Name(id)
                if ["todo", "panic"].contains(&id.name.as_str())
                    && self.lookup(&id.name).is_none()
                    && self.fn_index(&id.name).is_none()));
        if hole || self.bare_never(value) || self.cut_short(value) {
            let made = self.expr(value)?;
            if self.vt(&made).is_some() {
                self.emit(Instruction::Drop);
            }
            return Ok(());
        }
        let ExprKind::Tuple(values) = &value.kind else {
            return self.unsupported(
                "assigning a tuple that isn't written out as `(a, b)`",
                2,
                value.span,
            );
        };
        let mut vars = Vec::new();
        for t in targets {
            vars.push(self.target(t)?);
        }
        let mut temps = Vec::new();
        for (v, (_, t)) in values.iter().zip(&vars) {
            if self.expr_as(v, t)? == Ty::Never {
                return Ok(());
            }
            match self.vt(t) {
                Some(vt) => {
                    let tmp = self.new_local(vt);
                    self.emit(Instruction::LocalSet(tmp));
                    temps.push(Some(tmp));
                }
                None => temps.push(None),
            }
        }
        for ((var, _), tmp) in vars.iter().zip(temps) {
            if let Some(tmp) = tmp {
                self.emit(Instruction::LocalGet(tmp));
                self.set(var);
            }
        }
        Ok(())
    }

    fn one(&mut self, t: &Ty, span: Span) -> R {
        match t {
            Ty::Int | Ty::Byte => self.emit(Instruction::I32Const(1)),
            Ty::Long => self.emit(Instruction::I64Const(1)),
            Ty::Float => self.emit(Instruction::F32Const(1.0f32.into())),
            Ty::Double => self.emit(Instruction::F64Const(1.0f64.into())),
            _ => return self.unsupported(&format!("`++` on `{t}`"), 2, span),
        }
        Ok(())
    }

    // ------------------------------------------------------------------------ literals

    fn lit(&mut self, lit: &Lit, t: &Ty, span: Span, negated: bool) -> R {
        match lit {
            Lit::Int { text, .. } => {
                let mut v = parse_int(text).ok_or(())?;
                if negated {
                    v = -v;
                }
                match t {
                    Ty::Int | Ty::Byte => self.emit(Instruction::I32Const(v as i32)),
                    Ty::Long => self.emit(Instruction::I64Const(v as i64)),
                    Ty::Float => self.emit(Instruction::F32Const((v as f32).into())),
                    Ty::Double => self.emit(Instruction::F64Const((v as f64).into())),
                    _ => return self.unsupported(&format!("a `{t}` literal"), 2, span),
                }
            }
            Lit::Float { text, .. } => {
                let text = if negated {
                    format!("-{text}")
                } else {
                    text.clone()
                };
                match t {
                    Ty::Float => {
                        let v: f32 = text.parse().map_err(|_| ())?;
                        self.emit(Instruction::F32Const(v.into()));
                    }
                    _ => {
                        let v: f64 = text.parse().map_err(|_| ())?;
                        self.emit(Instruction::F64Const(v.into()));
                    }
                }
            }
            Lit::Bool(b) => self.emit(Instruction::I32Const(*b as i32)),
            Lit::Unit => {}
            Lit::Str(segments) => self.string(segments)?,
        }
        Ok(())
    }

    fn string(&mut self, segments: &[StrSegment]) -> R {
        let mut first = true;
        for seg in segments {
            match seg {
                StrSegment::Text(s) => self.string_const(s),
                StrSegment::Half(u) => {
                    self.emit(Instruction::I32Const(i32::from(*u)));
                    self.import(Import::FromCharCode);
                }
                StrSegment::Expr { expr, format } => {
                    let t = self.expr(expr)?;
                    if t == Ty::Never {
                        return Ok(());
                    }
                    match format {
                        Some(spec) => self.format(&t, spec, expr.span)?,
                        None => self.stringify(&t, expr.span)?,
                    }
                }
            }
            if !first {
                self.import(Import::Concat);
            }
            first = false;
        }
        if first {
            self.string_const("");
        }
        Ok(())
    }

    /// Turns the value on the stack into a string.
    fn stringify(&mut self, t: &Ty, span: Span) -> R {
        match t {
            Ty::Str => {}
            Ty::Int | Ty::Byte => self.import(Import::IntToString),
            Ty::Long => self.import(Import::LongToString),
            Ty::Float => self.import(Import::FloatToString),
            Ty::Double => self.import(Import::DoubleToString),
            Ty::Bool => {
                let tmp = self.new_local(ValType::I32);
                self.emit(Instruction::LocalSet(tmp));
                self.string_const("true");
                self.string_const("false");
                self.emit(Instruction::LocalGet(tmp));
                self.emit(Instruction::TypedSelect(ValType::EXTERNREF));
            }
            Ty::Void => {
                self.string_const("()");
            }
            Ty::Named(..) if self.m.is_interface(t) => {
                self.valtype(t, span)?;
                self.interface_text(t)?;
            }
            Ty::Named(..)
            | Ty::Tuple(_)
            | Ty::Option(_)
            | Ty::Result(..)
            | Ty::List(_)
            | Ty::Map(..)
            | Ty::Set(_)
            | Ty::Deque(_)
            | Ty::Buffer(_)
                if self.valtype(t, span).is_ok() =>
            {
                let key = match self.m.own_to_string(t) {
                    true => Member::Method(t.clone(), "ToString".into(), Vec::new()),
                    false => Member::Str(t.clone()),
                };
                let key = self.m.member_key(key);
                self.call(key);
            }
            Ty::Named(..)
            | Ty::Tuple(_)
            | Ty::Option(_)
            | Ty::Result(..)
            | Ty::List(_)
            | Ty::Map(..)
            | Ty::Set(_)
            | Ty::Deque(_)
            | Ty::Buffer(_) => return Err(()),
            // The checker refuses to print one it can see (C0204). In generic code, and behind
            // an interface, it can't.
            Ty::Func(..) | Ty::Task(_) | Ty::Stream(_) => {
                self.emit(Instruction::Drop);
                self.string_const(match t {
                    Ty::Task(_) => "a task",
                    Ty::Stream(_) => "a stream",
                    _ => "a function",
                });
            }
            other => {
                let (what, phase) = type_feature(other);
                return self.unsupported(&format!("converting {what} to a string"), phase, span);
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------------ operators

    fn unary(&mut self, op: UnOp, operand: &Expr, t: &Ty, span: Span) -> R<Ty> {
        match op {
            UnOp::Not => {
                // Names bound under `!` are bound when it does NOT match: drop them.
                let mark = self.is_binds.len();
                self.expr_as(operand, &Ty::Bool)?;
                self.is_binds.truncate(mark);
                self.emit(Instruction::I32Eqz);
                Ok(Ty::Bool)
            }
            UnOp::Neg => {
                // `-2147483648` is a literal, not a negation that overflows.
                if let ExprKind::Lit(lit @ (Lit::Int { .. } | Lit::Float { .. })) = &operand.kind {
                    self.lit(lit, t, operand.span, true)?;
                    return Ok(t.clone());
                }
                match t {
                    Ty::Float => {
                        self.expr_as(operand, t)?;
                        self.emit(Instruction::F32Neg);
                    }
                    Ty::Double => {
                        self.expr_as(operand, t)?;
                        self.emit(Instruction::F64Neg);
                    }
                    Ty::Int | Ty::Byte | Ty::Long => {
                        self.zero(t);
                        self.expr_as(operand, t)?;
                        self.arith(BinOp::Sub, t, span)?;
                    }
                    _ => return self.unsupported(&format!("`-` on `{t}`"), 2, span),
                }
                Ok(t.clone())
            }
        }
    }

    fn zero(&mut self, t: &Ty) {
        match t {
            Ty::Long => self.emit(Instruction::I64Const(0)),
            Ty::Float => self.emit(Instruction::F32Const(0.0f32.into())),
            Ty::Double => self.emit(Instruction::F64Const(0.0f64.into())),
            _ => self.emit(Instruction::I32Const(0)),
        }
    }

    fn binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr, t: &Ty, span: Span) -> R<Ty> {
        match op {
            BinOp::And | BinOp::Or => {
                let mark = self.is_binds.len();
                self.expr_as(lhs, &Ty::Bool)?;
                self.emit(Instruction::If(BlockType::Result(ValType::I32)));
                self.labels.push(Label::Plain);
                if op == BinOp::And {
                    // `a is Some(x) && x > 0`: names bound on the left are in scope on the
                    // right, and after the `&&` wherever the whole condition's are.
                    self.scopes.push(HashMap::new());
                    let left = self.is_binds[mark..].to_vec();
                    self.bind_all(left);
                    let r = self.expr_as(rhs, &Ty::Bool);
                    self.scopes.pop();
                    r?;
                    self.emit(Instruction::Else);
                    self.emit(Instruction::I32Const(0));
                } else {
                    self.emit(Instruction::I32Const(1));
                    self.emit(Instruction::Else);
                    self.expr_as(rhs, &Ty::Bool)?;
                    // Either side may have failed, so neither side's names are bound.
                    self.is_binds.truncate(mark);
                }
                self.labels.pop();
                self.emit(Instruction::End);
                return Ok(Ty::Bool);
            }
            BinOp::Coalesce => return self.coalesce(lhs, rhs, span),
            // `text[i] == "("`: two numbers, and no string made (decision 0042).
            BinOp::Eq | BinOp::Ne => {
                let (index, lit) = match (one_unit(lhs), one_unit(rhs)) {
                    (None, Some(u)) => (lhs, u),
                    (Some(u), None) => (rhs, u),
                    _ => (lhs, u32::MAX),
                };
                if lit != u32::MAX {
                    match self.string_unit_index(index)? {
                        Some(Ty::Never) => return Ok(Ty::Never),
                        Some(_) => {
                            self.emit(Instruction::I32Const(lit as i32));
                            self.emit(if op == BinOp::Eq {
                                Instruction::I32Eq
                            } else {
                                Instruction::I32Ne
                            });
                            return Ok(Ty::Bool);
                        }
                        None => {}
                    }
                }
            }
            // `"n=" + 5`: the checker allows a string on either side, as C# does, and the
            // other side becomes a string.
            BinOp::Add if *t == Ty::Str => {
                for side in [lhs, rhs] {
                    let st = self.expr(side)?;
                    if st == Ty::Never {
                        return Ok(Ty::Never);
                    }
                    self.stringify(&st, side.span)?;
                }
                self.import(Import::Concat);
                return Ok(Ty::Str);
            }
            _ => {}
        }
        // Both operands have the same type; a literal on either side took the other's.
        let mut operand = self.ty(lhs);
        // `[] == xs`, `None == x`: the left side alone doesn't say its type; the right does.
        if operand == Ty::Never
            || (!objects::is_concrete(&operand) && objects::is_concrete(&self.ty(rhs)))
        {
            operand = self.ty(rhs);
        }
        self.valtype(&operand, lhs.span)?;
        // `found == None` asks only which case it is, whatever it would hold.
        if let (BinOp::Eq | BinOp::Ne, Ty::Option(_)) = (op, &operand) {
            let asked = match (crate::check::is_none(lhs), crate::check::is_none(rhs)) {
                (_, true) => Some(lhs),
                (true, _) => Some(rhs),
                _ => None,
            };
            if let Some(asked) = asked {
                self.expr_as(asked, &operand)?;
                self.is_absent(op, &operand);
                return Ok(Ty::Bool);
            }
        }
        self.expr_as(lhs, &operand)?;
        self.expr_as(rhs, &operand)?;
        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                self.arith(op, &operand, span)?;
                Ok(t.clone())
            }
            _ => {
                self.compare(op, &operand, span)?;
                Ok(Ty::Bool)
            }
        }
    }

    /// Arithmetic on two values of type `t` already on the stack. Integer overflow traps.
    fn arith(&mut self, op: BinOp, t: &Ty, span: Span) -> R {
        use Instruction as I;
        match (t, op) {
            (Ty::Str, BinOp::Add) => self.import(Import::Concat),
            (Ty::Int, BinOp::Add) => self.helper(Helper::AddInt),
            (Ty::Int, BinOp::Sub) => self.helper(Helper::SubInt),
            (Ty::Int, BinOp::Mul) => self.helper(Helper::MulInt),
            (Ty::Int, BinOp::Div) => self.emit(I::I32DivS),
            (Ty::Int, BinOp::Rem) => self.emit(I::I32RemS),
            (Ty::Byte, BinOp::Add) => self.helper(Helper::AddByte),
            (Ty::Byte, BinOp::Sub) => self.helper(Helper::SubByte),
            (Ty::Byte, BinOp::Mul) => self.helper(Helper::MulByte),
            (Ty::Byte, BinOp::Div) => self.emit(I::I32DivU),
            (Ty::Byte, BinOp::Rem) => self.emit(I::I32RemU),
            (Ty::Long, BinOp::Add) => self.helper(Helper::AddLong),
            (Ty::Long, BinOp::Sub) => self.helper(Helper::SubLong),
            (Ty::Long, BinOp::Mul) => self.helper(Helper::MulLong),
            (Ty::Long, BinOp::Div) => self.emit(I::I64DivS),
            (Ty::Long, BinOp::Rem) => self.emit(I::I64RemS),
            (Ty::Float, BinOp::Add) => self.emit(I::F32Add),
            (Ty::Float, BinOp::Sub) => self.emit(I::F32Sub),
            (Ty::Float, BinOp::Mul) => self.emit(I::F32Mul),
            (Ty::Float, BinOp::Div) => self.emit(I::F32Div),
            (Ty::Float, BinOp::Rem) => self.helper(Helper::RemFloat),
            (Ty::Double, BinOp::Add) => self.emit(I::F64Add),
            (Ty::Double, BinOp::Sub) => self.emit(I::F64Sub),
            (Ty::Double, BinOp::Mul) => self.emit(I::F64Mul),
            (Ty::Double, BinOp::Div) => self.emit(I::F64Div),
            (Ty::Double, BinOp::Rem) => self.import(Import::Fmod),
            _ => return self.unsupported(&format!("this operator on `{t}`"), 2, span),
        }
        Ok(())
    }

    fn compare(&mut self, op: BinOp, t: &Ty, span: Span) -> R {
        use Instruction as I;
        // `<` between tuples, records and enums that sort (decision 0050): their order,
        // against zero.
        if matches!(op, BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge)
            && matches!(
                t,
                Ty::Named(..) | Ty::Tuple(_) | Ty::Option(_) | Ty::Result(..)
            )
        {
            self.order(t)?;
            self.emit(I::I32Const(0));
            self.emit(match op {
                BinOp::Lt => I::I32LtS,
                BinOp::Gt => I::I32GtS,
                BinOp::Le => I::I32LeS,
                _ => I::I32GeS,
            });
            return Ok(());
        }
        if matches!(
            t,
            Ty::Named(..)
                | Ty::Tuple(_)
                | Ty::Option(_)
                | Ty::Result(..)
                | Ty::List(_)
                | Ty::Map(..)
                | Ty::Set(_)
                | Ty::Deque(_)
                | Ty::Buffer(_)
        ) && matches!(op, BinOp::Eq | BinOp::Ne)
        {
            self.equal(t, span)?;
            if op == BinOp::Ne {
                self.emit(I::I32Eqz);
            }
            return Ok(());
        }
        let ins = match t {
            Ty::Bool | Ty::Byte | Ty::Int => match op {
                BinOp::Eq => I::I32Eq,
                BinOp::Ne => I::I32Ne,
                BinOp::Lt => I::I32LtS,
                BinOp::Gt => I::I32GtS,
                BinOp::Le => I::I32LeS,
                _ => I::I32GeS,
            },
            Ty::Long => match op {
                BinOp::Eq => I::I64Eq,
                BinOp::Ne => I::I64Ne,
                BinOp::Lt => I::I64LtS,
                BinOp::Gt => I::I64GtS,
                BinOp::Le => I::I64LeS,
                _ => I::I64GeS,
            },
            Ty::Float => match op {
                BinOp::Eq => I::F32Eq,
                BinOp::Ne => I::F32Ne,
                BinOp::Lt => I::F32Lt,
                BinOp::Gt => I::F32Gt,
                BinOp::Le => I::F32Le,
                _ => I::F32Ge,
            },
            Ty::Double => match op {
                BinOp::Eq => I::F64Eq,
                BinOp::Ne => I::F64Ne,
                BinOp::Lt => I::F64Lt,
                BinOp::Gt => I::F64Gt,
                BinOp::Le => I::F64Le,
                _ => I::F64Ge,
            },
            Ty::Str => {
                match op {
                    BinOp::Eq => self.import(Import::Equals),
                    BinOp::Ne => {
                        self.import(Import::Equals);
                        self.emit(I::I32Eqz);
                    }
                    _ => {
                        self.import(Import::Compare);
                        self.emit(I::I32Const(0));
                        self.emit(match op {
                            BinOp::Lt => I::I32LtS,
                            BinOp::Gt => I::I32GtS,
                            BinOp::Le => I::I32LeS,
                            _ => I::I32GeS,
                        });
                    }
                }
                return Ok(());
            }
            _ => return self.unsupported(&format!("comparing `{t}` values"), 2, span),
        };
        self.emit(ins);
        Ok(())
    }

    // ------------------------------------------------------------------------ control flow

    /// `while`, and `for` after its initialiser. `step` runs after the body and on `continue`.
    /// `fresh`: the boxes of a `for` loop's captured variables, each replaced by a new box
    /// holding the same value before the step, so every turn has its own.
    fn loop_(
        &mut self,
        cond: Option<&Expr>,
        step: Option<&Expr>,
        body: &Expr,
        fresh: &[(u32, u32)],
    ) -> R {
        use Instruction as I;
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Break);
        self.emit(I::Loop(BlockType::Empty));
        self.labels.push(Label::Plain);
        let mut bound = Vec::new();
        if let Some(c) = cond {
            let mark = self.is_binds.len();
            self.expr_as(c, &Ty::Bool)?;
            bound = self.is_binds.split_off(mark);
            self.emit(I::I32Eqz);
            self.emit(I::BrIf(1));
        }
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Continue);
        // Names bound by `is` in the condition are in scope in the body.
        self.scopes.push(HashMap::new());
        self.bind_all(bound);
        let r = self.expr_as(body, &Ty::Void);
        self.scopes.pop();
        r?;
        self.labels.pop();
        self.emit(I::End);
        for &(local, idx) in fresh {
            self.emit(I::LocalGet(local));
            self.emit(I::StructGet {
                struct_type_index: idx,
                field_index: 0,
            });
            self.emit(I::StructNew(idx));
            self.emit(I::LocalSet(local));
        }
        if let Some(s) = step {
            self.expr_as(s, &Ty::Void)?;
        }
        self.emit(I::Br(0));
        self.labels.pop();
        self.emit(I::End);
        self.labels.pop();
        self.emit(I::End);
        Ok(())
    }

    fn foreach(&mut self, pat: &Pattern, iter: &Expr, body: &Expr) -> R {
        use Instruction as I;
        match self.ty(iter) {
            Ty::List(_) => return self.foreach_list(pat, iter, body),
            Ty::Map(..) | Ty::Set(_) => return self.foreach_map(pat, iter, body),
            Ty::Deque(_) => return self.foreach_deque(pat, iter, body),
            Ty::Buffer(_) => return self.foreach_buffer(pat, iter, body),
            Ty::Str => return self.foreach_string(pat, iter, body),
            _ => {}
        }
        let ExprKind::Range {
            start: Some(start),
            end: Some(end),
            inclusive,
        } = &iter.kind
        else {
            let (what, phase) = match self.ty(iter) {
                Ty::Opaque(n, _) if n == "Range" => {
                    ("a `foreach` over an open-ended range".to_string(), 2)
                }
                t => (format!("a `foreach` over {}", type_feature(&t).0), 2),
            };
            return self.unsupported(&what, phase, iter.span);
        };
        let name = match &pat.kind {
            PatternKind::Name(id) => Some(id.name.clone()),
            PatternKind::Wild => None,
            _ => return self.unsupported("this pattern in a `foreach`", 2, pat.span),
        };
        let elem = match self.ty(iter) {
            Ty::Opaque(_, args) => args.first().cloned().unwrap_or(Ty::Int),
            _ => Ty::Int,
        };
        let Some(vt) = self.valtype(&elem, iter.span)? else {
            return Err(());
        };
        let (lt, le, eq, add) = match vt {
            ValType::I64 => (I::I64LtS, I::I64LeS, I::I64Eq, I::I64Add),
            _ => (I::I32LtS, I::I32LeS, I::I32Eq, I::I32Add),
        };
        if self.expr_as(start, &elem)? == Ty::Never {
            return Ok(());
        }
        let i = self.new_local(vt);
        self.emit(I::LocalSet(i));
        if self.expr_as(end, &elem)? == Ty::Never {
            return Ok(());
        }
        let hi = self.new_local(vt);
        self.emit(I::LocalSet(hi));

        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Break);
        self.emit(I::Loop(BlockType::Empty));
        self.labels.push(Label::Plain);
        // Stop when i is past the end. For `a..=b`, stop after the body when i == b, so a range
        // that ends at the type's maximum doesn't overflow.
        self.emit(I::LocalGet(i));
        self.emit(I::LocalGet(hi));
        self.emit(if *inclusive { le } else { lt });
        self.emit(I::I32Eqz);
        self.emit(I::BrIf(1));
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Continue);
        self.scopes.push(HashMap::new());
        if let Some(n) = &name {
            let var = self.new_local(vt);
            self.emit(I::LocalGet(i));
            self.emit(I::LocalSet(var));
            self.bind(n, var, elem.clone());
        }
        let r = self.expr_as(body, &Ty::Void);
        self.scopes.pop();
        r?;
        self.labels.pop();
        self.emit(I::End);
        if *inclusive {
            self.emit(I::LocalGet(i));
            self.emit(I::LocalGet(hi));
            self.emit(eq);
            self.emit(I::BrIf(1));
        }
        self.emit(I::LocalGet(i));
        if vt == ValType::I64 {
            self.emit(I::I64Const(1));
        } else {
            self.emit(I::I32Const(1));
        }
        self.emit(add);
        self.emit(I::LocalSet(i));
        self.emit(I::Br(0));
        self.labels.pop();
        self.emit(I::End);
        self.labels.pop();
        self.emit(I::End);
        Ok(())
    }

    /// Compares the value on the stack with a literal pattern, leaving a `bool`.
    fn lit_pattern(&mut self, lit: &Lit, t: &Ty, span: Span) -> R {
        use Instruction as I;
        match t {
            Ty::Str => {
                self.lit(lit, t, span, false)?;
                self.import(Import::Equals);
            }
            _ => {
                self.lit(lit, t, span, false)?;
                self.emit(match t {
                    Ty::Long => I::I64Eq,
                    Ty::Float => I::F32Eq,
                    Ty::Double => I::F64Eq,
                    _ => I::I32Eq,
                });
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------------ calls

    /// `Host.NowNanos()` and the rest (`check::std_ns::host`): one of the loader's own
    /// functions, called from a standard namespace's code (decision 0077).
    fn host_call(&mut self, name: &str, args: &[Arg], span: Span) -> R<Ty> {
        let Some((params, ret, _, _)) = crate::check::std_ns::host(name) else {
            return self.unsupported(&format!("`Host.{name}`"), 0, span);
        };
        if name == "Sleep" || name == "Finishes" {
            if !self.awaited_here(span) {
                let what = format!("a `Host.{name}` not awaited where it is called");
                return self.unsupported(&what, 0, span);
            }
            return match name {
                "Sleep" => self.host_sleep(&args[0].value),
                _ => self.host_finishes(&args[0].value, &args[1].value),
            };
        }
        // A value as JSON text, and a text read as a `T` (decision 0078): the value crosses
        // in the plain form, with the number of its type's descriptor.
        if matches!(name, "JsonWrite" | "JsonArgument" | "JsonRead" | "DbRead") {
            return self.host_json(name, args, &ret, span);
        }
        if crate::check::std_ns::OF_A_TYPE.contains(&name) {
            return self.host_schema(name == "JsonWrapped", span);
        }
        // A buffer the library keeps: the loader forgets it for a test's count, and it is
        // handed back as it was.
        if name == "Kept" {
            let bytes = Ty::Buffer(Box::new(Ty::Byte));
            if self.expr_as(&args[0].value, &bytes)? == Ty::Never {
                return Ok(Ty::Never);
            }
            let vt = self.valtype(&bytes, span)?.ok_or(())?;
            let held = self.new_local(vt);
            self.emit(Instruction::LocalTee(held));
            self.import(Import::Kept);
            self.emit(Instruction::LocalGet(held));
            return Ok(bytes);
        }
        // Bytes as text, forgiving (decision 0082): the buffer's place and length go over.
        if name == "TextLossy" {
            let bytes = Ty::Buffer(Box::new(Ty::Byte));
            if self.expr_as(&args[0].value, &bytes)? == Ty::Never {
                return Ok(Ty::Never);
            }
            self.buf_fn(buffers::BufFn::ToTextLossy, &bytes);
            return Ok(Ty::Str);
        }
        for (a, t) in args.iter().zip(&params) {
            if self.expr_as(&a.value, t)? == Ty::Never {
                return Ok(Ty::Never);
            }
        }
        self.import(match name {
            "NowNanos" => Import::HostNowNanos,
            "MonotonicNanos" => Import::HostMonotonicNanos,
            "RandomInt" => Import::HostRandomInt,
            _ => Import::HostRandomDouble,
        });
        Ok(ret)
    }

    /// An `eval`'s body, for the rows its dataset says are this copy's (decision 0134): the
    /// one it was made for, or none, where it was only asked which rows there are.
    fn eval_rows(&mut self, e: &EvalDecl) -> R {
        let from = self.ty(&e.source);
        let Some(row) = crate::check::evals::rows_of(&from).cloned() else {
            return self.unsupported("an eval over this", 0, e.source.span);
        };
        if self.expr_as(&e.source, &from)? == Ty::Never {
            return Ok(());
        }
        let turns = self.m.library_s(&from, "Turns");
        let key = self.m.member_key(Member::Method(from, turns, Vec::new()));
        self.call(key);
        let (lt, row) = self.list_parts(&Ty::List(Box::new(row)), e.source.span)?;
        self.each_of_list(lt, &row, &e.pat, &mut |g| {
            g.block(&e.body, &Ty::Void).map(|_| ())
        })
    }

    /// `Host.JsonSchema<T>()` and `Host.JsonWrapped<T>()` (decision 0114): what the compiler
    /// knows of `T`, which this copy of the code is made for, put in the code as it is.
    fn host_schema(&mut self, wrapped: bool, span: Span) -> R<Ty> {
        let given = self.m.types.call_args(span).cloned().unwrap_or_default();
        let t = self.concrete(given.first().cloned().ok_or(())?);
        if wrapped {
            let wraps = crate::schema::wrapped(&t, self.m.syms);
            self.emit(Instruction::I32Const(i32::from(wraps)));
            return Ok(Ty::Bool);
        }
        let file = self.m.file;
        let docs = self
            .m
            .docs
            .get_or_insert_with(|| crate::schema::Docs::of(file));
        match crate::schema::of(&t, self.m.syms, docs) {
            Ok(text) => self.string_const(&text),
            Err(no) => {
                // The checker refuses this first (C0306): a program that gets here is a bug.
                let what = format!("a schema for a `{t}` ({})", no.what);
                return self.unsupported(&what, 4, span);
            }
        }
        Ok(Ty::Str)
    }

    fn host_json(&mut self, name: &str, args: &[Arg], ret: &Ty, span: Span) -> R<Ty> {
        let stored = name == "DbRead";
        let read = name == "JsonRead" || stored;
        // What `T` is here: written (`JsonRead<T>`), or the argument's own type.
        let t = match read {
            true => {
                let given = self.m.types.call_args(span).cloned().unwrap_or_default();
                self.concrete(given.first().cloned().ok_or(())?)
            }
            false => self.ty(&args[0].value),
        };
        let desc = match stored {
            true => self.m.stored_desc(&t),
            false => self.m.json_desc(&t),
        };
        let k = match desc {
            Ok(k) => k,
            Err(part) => {
                // The checker refuses this first (C0299): a program that gets here is a bug.
                let what = format!("JSON for a `{part}`");
                return self.unsupported(&what, 4, span);
            }
        };
        if !read {
            if self.expr_as(&args[0].value, &t)? == Ty::Never {
                return Ok(Ty::Never);
            }
            self.valtype(&t, span)?;
            self.plain_out(&t);
            self.emit(Instruction::I32Const(k as i32));
            // A tool's argument is refused by who reads it, so that the call is what fails
            // (decision 0112).
            let checked = name == "JsonWrite" && self.m.holds_double(k);
            self.import(if checked {
                Import::JsonFinite
            } else {
                Import::JsonWrite
            });
            return Ok(Ty::Str);
        }
        for (a, want) in args.iter().zip([Ty::Str, Ty::Bool]) {
            if self.expr_as(&a.value, &want)? == Ty::Never {
                return Ok(Ty::Never);
            }
        }
        // The host writes a row's fields by their exact names.
        if stored {
            self.emit(Instruction::I32Const(1));
        }
        // The descriptor's number goes between the text and `strict`.
        let strict = self.new_local(ValType::I32);
        self.emit(Instruction::LocalSet(strict));
        self.emit(Instruction::I32Const(k as i32));
        self.emit(Instruction::LocalGet(strict));
        self.import(Import::JsonRead);
        let made = self.concrete(ret.clone().subst(&[("T".to_string(), t)]));
        self.valtype(&made, span)?;
        match stored {
            true => self.as_stored(|g| g.plain_in(&made)),
            false => self.plain_in(&made),
        }
        Ok(made)
    }

    fn call_expr(&mut self, callee: &Expr, args: &[Arg], span: Span) -> R<Ty> {
        // `value.As<T>()` on a `JsValue` (decision 0085).
        if let ExprKind::Generic { base, .. } = &callee.kind {
            if let ExprKind::Field { base: value, name } = &base.kind {
                let on = self.ty(value);
                if name.name == "As"
                    && matches!(&on, Ty::Named(n, _) if n == crate::check::symbols::JS_VALUE)
                    && self.m.is_host(&on)
                {
                    let made = self.ty_at(span);
                    return self.js_as(value, &made, span);
                }
            }
        }
        // `Id<int>(1)` and `Box<int>(1)`: the checker recorded the types with the call.
        let typed = matches!(&callee.kind, ExprKind::Generic { base, .. }
            if matches!(base.kind, ExprKind::Name(_)));
        let callee = match &callee.kind {
            ExprKind::Generic { base, .. }
                if matches!(base.kind, ExprKind::Name(_) | ExprKind::Field { .. }) =>
            {
                base
            }
            _ => callee,
        };
        // What the call makes, which says which copy of a generic type is meant.
        let here = self.ty_at(span);
        // `Bytes(1024)`, `Buffer<double>(n)`: that many zeros.
        if let (ExprKind::Name(id), [length], Ty::Buffer(_)) = (&callee.kind, args, &here) {
            // The language's own, unless the program has declared the name: a function
            // called `Bytes` that gave a buffer was passed over for this, without a word.
            // (`makes_buffer` asks the same, and the two change together.)
            if ["Bytes", "Buffer"].contains(&id.name.as_str())
                && self.language_s_own(&id.name, typed)
            {
                return self.new_buffer(&here, &length.value, span);
            }
        }
        // `Set<int>()`, `Deque<Job>()`, `Map<string, int>()`, `List<int>()`: an empty one.
        if let (ExprKind::Name(id), true) = (&callee.kind, args.is_empty()) {
            if self.called(&id.name, typed).is_none() {
                match (id.name.as_str(), &here) {
                    ("Map", Ty::Map(..)) | ("Set", Ty::Set(_)) => return self.new_map(&here, span),
                    ("Deque", Ty::Deque(_)) => return self.new_deque(&here, span),
                    ("List", Ty::List(_)) => return self.list_lit(&[], &here, span),
                    _ => {}
                }
            }
        }
        match &callee.kind {
            ExprKind::Name(id) if self.called(&id.name, typed).is_none() => {
                // `Some(x)`, `Ok(x)` and `Err(e)` are the language's own cases before anything
                // a type declares, as the checker has it (`builtin_ctor`): a method named
                // `Err` is reached as `this.Err(...)`.
                if matches!(id.name.as_str(), "Some" | "Ok" | "Err") {
                    let case = match (id.name.as_str(), &here) {
                        ("Some", Ty::Option(_)) | ("Ok", Ty::Result(..)) => Some(0),
                        ("Err", Ty::Result(..)) => Some(1),
                        _ => None,
                    };
                    if let Some(k) = case {
                        return self.case_value(&here, k, Some(args), span);
                    }
                    let what = format!("a `{}` whose type isn't known", id.name);
                    return self.unsupported(&what, 2, callee.span);
                }
                // Inside a method, the type's own methods come next, as in the checker.
                let mine = !self.not_the_interfaces(&id.name);
                if let (Some(this), Some(owner), true) = (self.this, self.owner.clone(), mine) {
                    let (name, _) = self.goes(None, &owner, &id.name, id.span);
                    let sig = self.m.method_sig(&owner, &name);
                    if let Some(sig) = sig.filter(|s| !typed || !s.generics.is_empty()) {
                        if !sig.is_static {
                            self.emit(Instruction::LocalGet(this));
                        }
                        return self.method_call(&owner, &name, args, callee.span, span);
                    }
                }
                if let Some(i) = self.fn_index(&id.name) {
                    return self.user_call(i, args, span);
                }
                let full = self.full(&id.name);
                if let Some(def) = self.m.syms.types.get(&full) {
                    if matches!(def.kind, DefKind::Record | DefKind::Class) {
                        let ty = match &here {
                            Ty::Named(n, _) if *n == full => here.clone(),
                            _ => Ty::Named(full, Vec::new()),
                        };
                        return self.construct(&ty, args, callee.span);
                    }
                }
                if id.name == "panic" {
                    match args.first() {
                        Some(a) => {
                            self.expr_as(&a.value, &Ty::Str)?;
                        }
                        None => self.string_const("panic"),
                    }
                    self.import(Import::Panic);
                    return Ok(Ty::Never);
                }
                // `todo()`: a hole, which stops the program when it's reached.
                if id.name == "todo" {
                    match args.first() {
                        Some(a) => {
                            self.string_const("not written yet: ");
                            self.expr_as(&a.value, &Ty::Str)?;
                            self.import(Import::Concat);
                        }
                        None => self.string_const("not written yet"),
                    }
                    self.import(Import::Panic);
                    // Where the checker knew the type wanted, the hole is a value of it:
                    // nothing after a panic runs, so anything may follow as if it were.
                    let t = self.ty_at(span);
                    if self.vt(&t).is_some() {
                        self.emit(Instruction::Unreachable);
                        return Ok(t);
                    }
                    return Ok(Ty::Never);
                }
                if PRIMITIVE_NAMES.contains(&id.name.as_str()) && args.len() == 1 {
                    return self.convert(&id.name, &args[0].value, span);
                }
                // What is left is the standard library's (`Agent(...)`), which a later
                // phase compiles; anything else is a gap in this one.
                let phase = match self.ty_at(span) {
                    Ty::Opaque(..) | Ty::Unknown => 0,
                    _ => 2,
                };
                self.unsupported(&format!("`{}`", id.name), phase, callee.span)
            }
            ExprKind::Field { base, name } => {
                let own = self.written_in_full(callee);
                // The library in full is a type of its, and never a function of the program's
                // that has the same name.
                if let Some(&i) = own.as_ref().and_then(|full| self.m.fn_names.get(full)) {
                    return self.user_call(i, args, span);
                }
                if let Some(full) = own.or_else(|| self.std_in_full(callee)) {
                    if let Some(def) = self.m.syms.types.get(&full) {
                        if matches!(def.kind, DefKind::Record | DefKind::Class) {
                            let ty = match &here {
                                Ty::Named(n, _) if *n == full => here.clone(),
                                _ => Ty::Named(full, Vec::new()),
                            };
                            return self.construct(&ty, args, callee.span);
                        }
                    }
                }
                if let ExprKind::Name(b) = &base.kind {
                    if b.name == "Host" && crate::check::std_ns::is_std(callee.span) {
                        return self.host_call(&name.name, args, span);
                    }
                    if b.name == "Log"
                        && self.lookup("Log").is_none()
                        && !self.has_type("Log")
                        && crate::check::log::LEVELS.contains(&name.name.as_str())
                    {
                        return self.log_call(&name.name, args, span);
                    }
                    if b.name == "Log"
                        && self.lookup("Log").is_none()
                        && !self.has_type("Log")
                        && name.name == "With"
                    {
                        return self.log_with(args, span);
                    }
                    if b.name == "Console"
                        && self.lookup("Console").is_none()
                        && matches!(name.name.as_str(), "ReadLine" | "ReadAll")
                    {
                        let input = Ty::Named(crate::check::std_ns::INPUT.into(), Vec::new());
                        let name = self.m.library_s(&input, &name.name);
                        return self.method_call(&input, &name, args, callee.span, span);
                    }
                    if b.name == "Console"
                        && self.lookup("Console").is_none()
                        && matches!(name.name.as_str(), "Print" | "Write")
                        && args.len() <= 1
                    {
                        match args.first() {
                            Some(a) => {
                                let at = self.expr(&a.value)?;
                                if at == Ty::Never {
                                    return Ok(Ty::Never);
                                }
                                self.stringify(&at, a.value.span)?;
                            }
                            None => self.string_const(""),
                        }
                        self.import(if name.name == "Print" {
                            Import::Print
                        } else {
                            Import::Write
                        });
                        return Ok(Ty::Void);
                    }
                }
                if matches!(base.kind, ExprKind::Generic { .. }) {
                    return self.unsupported("static methods of a generic type", 2, callee.span);
                }
                let bt = self.ty(base);
                // `3.Twice()`: a method an `extend` block added to the value's type.
                let added = self.added(&bt, name);
                // What it goes by, where the library's own code says it.
                let known = match &bt {
                    Ty::TypeName(tn) => Ty::Named(tn.clone(), Vec::new()),
                    t => t.clone(),
                };
                let written = &name.name;
                let (goes, hidden) = self.goes(Some(base), &known, written, name.span);
                let name = &Ident {
                    name: goes,
                    span: name.span,
                };
                // `await task.WithTimeout(limit)` (decision 0077): `Std.Time`'s
                // `Time.Bound(task, limit)`, as the checker has it.
                if matches!(bt, Ty::Task(_)) && name.name == "WithTimeout" && !added {
                    let mut all = vec![Arg {
                        name: None,
                        value: (**base).clone(),
                    }];
                    all.extend(args.iter().cloned());
                    let time = Ty::Named("Time".into(), Vec::new());
                    let bound = self.m.library_s(&time, "Bound");
                    return self.method_call(&time, &bound, &all, callee.span, span);
                }
                // `Shape.Circle(1.0)` and `Counter.Create()`.
                if let Ty::TypeName(tn) = &bt {
                    if let Some(def) = self.m.syms.types.get(tn) {
                        let generic = !def.generics.is_empty();
                        if let Some(k) = def.case_at(&name.name).filter(|_| !hidden) {
                            let owner = match &here {
                                Ty::Named(n, _) if n == tn => here.clone(),
                                _ => Ty::Named(tn.clone(), Vec::new()),
                            };
                            return self.case_value(&owner, k, Some(args), span);
                        }
                        let owner = Ty::Named(tn.clone(), Vec::new());
                        if self.m.method_sig(&owner, &name.name).is_some() {
                            // `Secret.Of(token)`, of the library's own: a method of the
                            // type it gives, which says what the type's parameter is.
                            let given = self.ty_at(span);
                            if generic
                                && crate::check::std_ns::is_std(def.span)
                                && matches!(&given, Ty::Named(n, _) if n == tn)
                            {
                                return self.method_call(
                                    &given,
                                    &name.name,
                                    args,
                                    callee.span,
                                    span,
                                );
                            }
                            if generic {
                                return self.unsupported(
                                    "static methods of a generic type",
                                    2,
                                    callee.span,
                                );
                            }
                            return self.method_call(&owner, &name.name, args, callee.span, span);
                        }
                    }
                }
                if added && self.m.method_sig(&bt, &name.name).is_some() {
                    if self.expr_as(base, &bt)? == Ty::Never {
                        return Ok(Ty::Never);
                    }
                    return self.method_call(&bt, &name.name, args, callee.span, span);
                }
                if name.name != "ToString" {
                    match &bt {
                        Ty::List(_) if name.name == "ToSet" && args.is_empty() => {
                            return self.list_to_set(base, &bt, span)
                        }
                        Ty::List(e) if name.name == "ToBuffer" && args.is_empty() => {
                            self.valtype(&bt, base.span)?;
                            if self.expr_as(base, &bt)? == Ty::Never {
                                return Ok(Ty::Never);
                            }
                            return self.make_buffer(buffers::BufFn::FromList, e, span);
                        }
                        Ty::List(_) => return self.list_call(base, &bt, name, args, span),
                        Ty::Map(..) | Ty::Set(_) => {
                            return self.map_call(base, &bt, name, args, span)
                        }
                        Ty::Deque(_) => return self.deque_call(base, &bt, name, args, span),
                        Ty::Stream(_) => return self.stream_call(base, &bt, name, args, span),
                        Ty::Buffer(_) => return self.buffer_call(base, &bt, name, args, span),
                        Ty::Str if name.name == "ToBytes" && args.is_empty() => {
                            if self.expr_as(base, &Ty::Str)? == Ty::Never {
                                return Ok(Ty::Never);
                            }
                            return self.make_buffer(buffers::BufFn::FromText, &Ty::Byte, span);
                        }
                        _ => {}
                    }
                }
                if bt == Ty::Str && !["ToString", "CompareTo"].contains(&name.name.as_str()) {
                    return self.string_call(base, name, args, span);
                }
                if name.name == "Unwrap"
                    && args.is_empty()
                    && matches!(bt, Ty::Option(_) | Ty::Result(..))
                {
                    return self.unwrap(base, &bt, span);
                }
                if ["Map", "AndThen", "OrElse", "MapErr"].contains(&name.name.as_str())
                    && matches!(bt, Ty::Option(_) | Ty::Result(..))
                {
                    return self.option_method(base, &bt, &name.name, args, span);
                }
                // `x.ToString()` where `x` is of a generic parameter's type is its text, as printing
                // gives it. A `ToString` of the type's own that isn't one is another method.
                let any = name.name == "ToString"
                    && args.is_empty()
                    && matches!(self.m.types.at(base.span), Ty::Param(_))
                    && !self.m.says_its_text(&bt);
                let own_method = !any && self.m.method_sig(&bt, &name.name).is_some();
                // Numbers and strings are `Comparable`: negative, zero or positive. So are
                // tuples, records and enums made of them (decision 0050).
                let structural = matches!(
                    bt,
                    Ty::Bool | Ty::Tuple(_) | Ty::Option(_) | Ty::Result(..) | Ty::Named(..)
                );
                if name.name == "CompareTo"
                    && args.len() == 1
                    && (bt.is_numeric() || bt == Ty::Str || (structural && !own_method))
                {
                    return self.compare_to(base, &args[0].value, &bt);
                }
                if name.name == "ToString" && args.is_empty() && !own_method {
                    let printable = scalar_valtype(&bt).is_ok()
                        || matches!(
                            bt,
                            Ty::Named(..)
                                | Ty::Tuple(_)
                                | Ty::Option(_)
                                | Ty::Result(..)
                                | Ty::List(_)
                        );
                    if printable {
                        let at = self.expr(base)?;
                        if at == Ty::Never {
                            return Ok(Ty::Never);
                        }
                        self.stringify(&at, base.span)?;
                        return Ok(Ty::Str);
                    }
                }
                if own_method {
                    if self.expr_as(base, &bt)? == Ty::Never {
                        return Ok(Ty::Never);
                    }
                    return self.method_call(&bt, &name.name, args, callee.span, span);
                }
                // A field that holds a function: `handler.OnDone(result)`.
                let field = self.m.field_of(&bt, &name.name).filter(|_| !hidden);
                if let Some((field, ft @ Ty::Func(..))) = field {
                    self.valtype(&ft, callee.span)?;
                    if self.expr_as(base, &bt)? == Ty::Never {
                        return Ok(Ty::Never);
                    }
                    self.field_get(&bt, field);
                    return self.call_value(&ft, args, span);
                }
                if self.is_math(base) {
                    return self.math_call(name, args, &here, span);
                }
                if self.is_std(base, "Assert") {
                    return self.assert_call(name, args, span);
                }
                if self.is_std(base, "Task") {
                    return self.task_call(name, args, span);
                }
                // `int.Zero()`: a static method an `extend` block added to the type.
                if let ExprKind::Name(b) = &base.kind {
                    let added = match self.lookup(&b.name) {
                        None => self.m.syms.ext_named(&b.name),
                        Some(_) => None,
                    };
                    if let Some((t, def)) = added {
                        let t = t.clone();
                        let goes = self.m.member_name(&t, written, name.span).into_owned();
                        if def.methods.iter().any(|m| m.name == goes && m.is_static) {
                            return self.method_call(&t, &goes, args, callee.span, span);
                        }
                    }
                }
                if let (ExprKind::Name(b), "Parse") = (&base.kind, name.name.as_str()) {
                    if ["int", "long", "double"].contains(&b.name.as_str()) {
                        return self.parse_call(&b.name, args, span);
                    }
                }
                if let (ExprKind::Name(b), "FromCode") = (&base.kind, name.name.as_str()) {
                    if b.name == "string" && self.lookup("string").is_none() {
                        return self.string_from_code(args, span);
                    }
                }
                if !bt.is_vague() && !matches!(bt, Ty::TypeName(_)) {
                    self.expr(base)?;
                }
                let what = match (&base.kind, &bt) {
                    (ExprKind::Name(b), Ty::Unknown | Ty::Opaque(..) | Ty::TypeName(_)) => {
                        format!("`{}.{}`", b.name, name.name)
                    }
                    (_, t) if scalar_valtype(t).is_ok() => format!("`.{}()`", name.name),
                    (_, Ty::Named(..)) => format!("calling the field `{}`", name.name),
                    (_, t) => format!("methods on {}", type_feature(t).0),
                };
                self.unsupported(&what, 0, callee.span)
            }
            ExprKind::OptField { base, name, .. } => {
                self.opt_member(base, name, Some((args, span)), callee.span)
            }
            ExprKind::Name(id) => match self.lookup(&id.name) {
                Some(Var::Failed) => Err(()),
                Some(v) if matches!(self.var_ty(&v), Ty::Func(..)) => {
                    let ft = self.var_ty(&v);
                    self.valtype(&ft, callee.span)?;
                    self.get(&v);
                    self.call_value(&ft, args, span)
                }
                // C#'s "Color Color" rule, as the checker has it: a field named after its own
                // type (`record Line(Product Product, int Qty)`) holds no function, so a call
                // by its name builds the type.
                _ => {
                    let full = self.full(&id.name);
                    if let Some(def) = self.m.syms.types.get(&full) {
                        if matches!(def.kind, DefKind::Record | DefKind::Class) {
                            let ty = match &here {
                                Ty::Named(n, _) if *n == full => here.clone(),
                                _ => Ty::Named(full, Vec::new()),
                            };
                            return self.construct(&ty, args, callee.span);
                        }
                    }
                    self.unsupported("calling this", 2, callee.span)
                }
            },
            // Anything else that gives a function: `Make()(1)`, `(f)(1)`, `handlers[0](x)`.
            _ if matches!(self.ty(callee), Ty::Func(..)) => {
                let ft = self.expr(callee)?;
                if ft == Ty::Never {
                    return Ok(Ty::Never);
                }
                self.call_value(&ft, args, span)
            }
            _ => self.unsupported("this call", 2, callee.span),
        }
    }

    fn user_call(&mut self, i: usize, args: &[Arg], span: Span) -> R<Ty> {
        let f = &self.m.fns[i];
        let decl = f.decl;
        let params = f.params.clone();
        let ret = f.ret.clone();
        // An `async` function awaited where it is called is a plain call; otherwise the
        // call starts a task (decision 0047). An `async Stream<T>` one makes its stream.
        let waits = objects::waits(decl, &ret);
        let task = waits && !self.awaited_here(span);
        if decl.generics.is_empty() {
            if !self.call_args(&decl.params, &params, args)? {
                return Ok(Ty::Never);
            }
            if task {
                let stack: Vec<ValType> = params.iter().filter_map(|p| self.vt(p)).collect();
                return self.start_task(FuncKey::User(i), &stack, &ret, span);
            }
            self.call(FuncKey::User(i));
            if waits {
                self.unwind_check();
            }
            return Ok(ret);
        }
        // A generic function: call the copy for these types, making it if it's new.
        let names: Vec<String> = decl.generics.iter().map(|g| g.name.name.clone()).collect();
        let targs = self.type_args(&names, span, span)?;
        let subst: Vec<(String, Ty)> = names.into_iter().zip(targs.clone()).collect();
        let params: Vec<Ty> = params.iter().map(|p| p.subst(&subst)).collect();
        if !self.call_args(&decl.params, &params, args)? {
            return Ok(Ty::Never);
        }
        let key = self.m.member_key(Member::Fn(i, targs));
        let ret = ret.subst(&subst);
        if task {
            let stack: Vec<ValType> = params.iter().filter_map(|p| self.vt(p)).collect();
            return self.start_task(key, &stack, &ret, span);
        }
        self.call(key);
        if waits {
            self.unwind_check();
        }
        Ok(ret)
    }

    /// `a.CompareTo(b)` on any type that sorts: negative, zero or positive.
    fn compare_to(&mut self, a: &Expr, b: &Expr, t: &Ty) -> R<Ty> {
        if self.valtype(t, a.span)?.is_none() {
            return Err(());
        }
        for e in [a, b] {
            if self.expr_as(e, t)? == Ty::Never {
                return Ok(Ty::Never);
            }
        }
        // The same order as a sort's, NaN included (decision 0050).
        self.order(t)?;
        Ok(Ty::Int)
    }

    /// Leaves a call's arguments on the stack in parameter order: those without a name fill
    /// the parameters from the first, wherever they're written, as `check_args` counts them;
    /// then by name, then defaults. They're evaluated in the order they're written.
    /// `Ok(false)` means one of them never finishes.
    fn call_args(&mut self, decl_params: &[Param], params: &[Ty], args: &[Arg]) -> R<bool> {
        // Built-in cases (`Some(x)`) have no written parameters: only positions.
        let mut slots: Vec<Option<&Expr>> = vec![None; params.len()];
        let mut in_order = true;
        let mut unnamed = 0..;
        for (k, a) in args.iter().enumerate() {
            let pos = match &a.name {
                Some(n) => decl_params.iter().position(|p| p.name.name == n.name),
                None => unnamed.next(),
            };
            let Some(pos) = pos.filter(|&p| p < slots.len()) else {
                return Err(());
            };
            if pos != k {
                in_order = false;
            }
            slots[pos] = Some(&a.value);
        }
        if in_order {
            for k in 0..params.len() {
                match (slots[k], decl_params.get(k)) {
                    (Some(e), _) => {
                        if self.expr_as(e, &params[k])? == Ty::Never {
                            return Ok(false);
                        }
                    }
                    (None, Some(p)) => self.default_arg(p, &params[k])?,
                    (None, None) => return Err(()),
                }
            }
        } else {
            // Named arguments out of order: evaluate in source order, then pass in order.
            let mut temps: Vec<Option<u32>> = vec![None; decl_params.len()];
            for a in args {
                let pos = match &a.name {
                    Some(n) => decl_params.iter().position(|p| p.name.name == n.name),
                    None => slots
                        .iter()
                        .position(|s| s.is_some_and(|e| std::ptr::eq(e, &a.value))),
                }
                .ok_or(())?;
                let Some(vt) = self.valtype(&params[pos], a.value.span)? else {
                    return Err(());
                };
                if self.expr_as(&a.value, &params[pos])? == Ty::Never {
                    return Ok(false);
                }
                let tmp = self.new_local(vt);
                self.emit(Instruction::LocalSet(tmp));
                temps[pos] = Some(tmp);
            }
            for (k, p) in decl_params.iter().enumerate() {
                match temps[k] {
                    Some(tmp) => self.emit(Instruction::LocalGet(tmp)),
                    None => self.default_arg(p, &params[k])?,
                }
            }
        }
        Ok(true)
    }

    /// A parameter's default value. Only literals for now: anything else would need the
    /// callee's scope. The standard library's own parameters may also take a value made of
    /// nothing but its types (`[:]`, `Duration.Seconds(30L)`, `Body.Empty()`; decision
    /// 0078), which is worked out here with none of the caller's names in sight.
    fn default_arg(&mut self, p: &Param, t: &Ty) -> R {
        let Some(d) = &p.default else {
            return Err(()); // the checker reported the missing argument
        };
        if crate::check::std_ns::is_std(d.span) && !matches!(d.kind, ExprKind::Lit(_)) {
            let scopes = std::mem::replace(&mut self.scopes, vec![HashMap::new()]);
            let this = self.this.take();
            let owner = self.owner.take();
            let made = self.expr_as(d, t);
            self.scopes = scopes;
            self.this = this;
            self.owner = owner;
            return made.map(|_| ());
        }
        match &d.kind {
            ExprKind::Lit(lit @ Lit::Str(segs))
                if segs
                    .iter()
                    .all(|s| matches!(s, StrSegment::Text(_) | StrSegment::Half(_))) =>
            {
                self.lit(lit, t, d.span, false)
            }
            ExprKind::Lit(lit) if !matches!(lit, Lit::Str(_)) => self.lit(lit, t, d.span, false),
            // `long? perPage = None`, as a generated tool's optional parameter is (decision
            // 0093): `None` needs none of the callee's names, nor the caller's.
            ExprKind::Name(id) if id.name == "None" && matches!(t, Ty::Option(_)) => {
                // Of the type wanted here: what was recorded for it is the callee's `T?`, and
                // the caller may have a `T` of its own.
                self.case_value(t, 1, None, d.span).map(|_| ())
            }
            ExprKind::Unary {
                op: UnOp::Neg,
                expr,
            } => match &expr.kind {
                ExprKind::Lit(lit @ (Lit::Int { .. } | Lit::Float { .. })) => {
                    self.lit(lit, t, d.span, true)
                }
                _ => self.unsupported("a default value that isn't a literal", 2, d.span),
            },
            // One constant, as its file names it: its value is known here, whatever the
            // caller's own names are.
            ExprKind::Name(_) | ExprKind::Field { .. } if self.m.names.is_some() => {
                let full = dotted(d).map(|w| self.m.full(&w, d.span));
                match full.and_then(|f| self.constant_full(&f, d.span)) {
                    Some(written) => written.map(|_| ()),
                    None => self.unsupported("a default value that isn't a literal", 2, d.span),
                }
            }
            _ => self.unsupported("a default value that isn't a literal", 2, d.span),
        }
    }

    /// `int(x)`, `long(x)`, `double(x)` and friends. Narrowing traps when the value
    /// doesn't fit.
    fn convert(&mut self, to: &str, arg: &Expr, span: Span) -> R<Ty> {
        use Instruction as I;
        let target = match to {
            "byte" => Ty::Byte,
            "int" => Ty::Int,
            "long" => Ty::Long,
            "float" => Ty::Float,
            "double" => Ty::Double,
            _ => return self.unsupported(&format!("`{to}(...)`"), 2, span),
        };
        let from = self.ty(arg);
        if self.expr_as(arg, &from)? == Ty::Never {
            return Ok(Ty::Never);
        }
        if from == target {
            return Ok(target);
        }
        match (&from, &target) {
            (Ty::Byte, Ty::Int) => {}
            (Ty::Byte, Ty::Long) => self.emit(I::I64ExtendI32U),
            (Ty::Byte, Ty::Float) => self.emit(I::F32ConvertI32U),
            (Ty::Byte, Ty::Double) => self.emit(I::F64ConvertI32U),
            (Ty::Int, Ty::Byte) => self.helper(Helper::IntToByte),
            (Ty::Int, Ty::Long) => self.emit(I::I64ExtendI32S),
            (Ty::Int, Ty::Float) => self.emit(I::F32ConvertI32S),
            (Ty::Int, Ty::Double) => self.emit(I::F64ConvertI32S),
            (Ty::Long, Ty::Byte) => self.helper(Helper::LongToByte),
            (Ty::Long, Ty::Int) => self.helper(Helper::LongToInt),
            (Ty::Long, Ty::Float) => self.emit(I::F32ConvertI64S),
            (Ty::Long, Ty::Double) => self.emit(I::F64ConvertI64S),
            (Ty::Float, Ty::Double) => self.emit(I::F64PromoteF32),
            (Ty::Double, Ty::Float) => self.emit(I::F32DemoteF64),
            (Ty::Float, Ty::Int) => self.emit(I::I32TruncF32S),
            (Ty::Float, Ty::Long) => self.emit(I::I64TruncF32S),
            (Ty::Float, Ty::Byte) => {
                self.emit(I::I32TruncF32S);
                self.helper(Helper::IntToByte);
            }
            (Ty::Double, Ty::Int) => self.emit(I::I32TruncF64S),
            (Ty::Double, Ty::Long) => self.emit(I::I64TruncF64S),
            (Ty::Double, Ty::Byte) => {
                self.emit(I::I32TruncF64S);
                self.helper(Helper::IntToByte);
            }
            _ => return self.unsupported(&format!("converting `{from}` to `{target}`"), 2, span),
        }
        Ok(target)
    }
}

/// `e` as a dotted name, if it is a chain of names: `Max`, `Acme.Limits.Max`.
fn dotted(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Name(id) => Some(id.name.clone()),
        ExprKind::Field { base, name } => Some(format!("{}.{}", dotted(base)?, name.name)),
        _ => None,
    }
}

/// What the global that holds the program's arguments is called where only `Main` is given
/// them: a name no program can write.
const HANDED: &str = "the program's args";

/// The names a pattern binds.
fn pattern_names(p: &Pattern, out: &mut Vec<String>) {
    match &p.kind {
        PatternKind::Name(id) if !is_case_name(&id.name) => out.push(id.name.clone()),
        PatternKind::Tuple(ps) | PatternKind::List { items: ps, .. } => {
            ps.iter().for_each(|p| pattern_names(p, out))
        }
        PatternKind::Case { args: Some(ps), .. } => ps.iter().for_each(|p| pattern_names(p, out)),
        _ => {}
    }
}

/// `None` and other names that are enum cases rather than bindings in a pattern.
fn is_case_name(name: &str) -> bool {
    name == "None"
}

/// A number literal, possibly negated or in braces.
fn literal_number(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Lit(Lit::Int { .. } | Lit::Float { .. }) => true,
        ExprKind::Unary {
            op: UnOp::Neg,
            expr,
        } => literal_number(expr),
        _ => false,
    }
}

/// The value of an integer literal's text (`_` already removed by the lexer).
pub(crate) fn parse_int(text: &str) -> Option<i128> {
    let (neg, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let v = if let Some(hex) = digits.strip_prefix("0x") {
        i128::from_str_radix(hex, 16).ok()?
    } else if let Some(bin) = digits.strip_prefix("0b") {
        i128::from_str_radix(bin, 2).ok()?
    } else {
        digits.parse().ok()?
    };
    Some(if neg { -v } else { v })
}

/// The one UTF-16 unit a string literal holds, if it is a literal of exactly one.
fn one_unit(e: &Expr) -> Option<u32> {
    let ExprKind::Lit(Lit::Str(segments)) = &e.kind else {
        return None;
    };
    match segments.as_slice() {
        [StrSegment::Text(t)] => {
            let mut units = t.encode_utf16();
            let first = units.next()?;
            units.next().is_none().then_some(u32::from(first))
        }
        [StrSegment::Half(u)] => Some(u32::from(*u)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// C0301's notes promise phases, so the phase they count from has to be the real one.
    #[test]
    fn current_phase_is_the_readmes() {
        let readme = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md"));
        let row = readme
            .lines()
            .find(|l| l.contains("← now"))
            .expect("README.md marks no phase \"← now\"");
        let phase: u8 = row
            .split('|')
            .nth(1)
            .unwrap()
            .trim()
            .trim_matches('*')
            .parse()
            .unwrap();
        assert_eq!(
            CURRENT_PHASE, phase,
            "update CURRENT_PHASE in codegen/mod.rs to the phase README.md marks \"← now\""
        );
    }

    #[test]
    fn int_literals() {
        assert_eq!(parse_int("42"), Some(42));
        assert_eq!(parse_int("0xff"), Some(255));
        assert_eq!(parse_int("0b101"), Some(5));
        assert_eq!(parse_int("-7"), Some(-7));
        assert_eq!(parse_int("9223372036854775808"), Some(1 << 63));
    }
}
