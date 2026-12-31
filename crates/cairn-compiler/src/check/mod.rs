//! Name resolution and type checking (Phase 1, milestone 2).
//!
//! The checker is strict about code the program declares and lenient about the standard
//! library, which has no signatures yet: anything from it has type `Unknown`, which is
//! compatible with everything. See `ty.rs`.

pub mod allowed;
pub(crate) mod attrs;
pub mod consts;
pub mod db;
pub mod defaults;
pub mod early;
pub mod evals;
pub mod exhaust;
pub mod externs;
pub mod fields;
pub mod habits;
pub mod log;
mod members;
mod owner;
pub mod packages;
mod settle;
mod state;
pub(crate) mod state_report;
pub mod std_ns;
pub(crate) use settle::called_name;
pub mod stdlib;
pub mod symbols;
pub mod tool;
pub mod ty;
mod unchanged;
pub mod uses;
pub mod view;
pub mod visibility;

use crate::diag::{Diagnostic, Edit, Span};
use crate::project::{Names, Role};
use crate::syntax::ast::*;
use exhaust::{Ctor, Ctors, Pat};
use std::collections::HashMap;
use std::sync::Arc;
use symbols::{suggest, CaseSig, ConstSig, DefKind, FnSig, ParamSig, Resolver, Symbols, TypeDef};
use ty::{Caps, Ty, PRIMITIVE_NAMES, STD_TYPES, STD_VALUES};
use uses::{Under, Why};

/// `List` members that give a new value and change nothing: throwing one away is C0293.
const LIST_PURE: &[&str] = &[
    "Get",
    "First",
    "Last",
    "Contains",
    "IndexOf",
    "Slice",
    "Indexed",
    "ToSet",
    "Where",
    "Select",
    "SelectMany",
    "Any",
    "All",
    "Find",
    "FindIndex",
    "CountWhere",
    "Fold",
    "GroupBy",
    "CountBy",
    "Zip",
    "Distinct",
    "Chunk",
    "Partition",
    "MinBy",
    "MaxBy",
    "Min",
    "Max",
    "Sum",
    "Join",
    "ToBuffer",
];

/// `List` members that change the list: one inside a loop over it is C0294.
const LIST_CHANGES: &[&str] = &[
    "Add",
    "InsertAt",
    "RemoveAt",
    "RemoveLast",
    "Clear",
    "Reverse",
    "Sort",
    "SortBy",
];

/// Checks a parsed file and returns its diagnostics.
pub fn check_file(file: &File, src: &str) -> Vec<Diagnostic> {
    analyze(file, src).diags
}

/// What the checker learned about a file: its diagnostics, its declarations, and the type of
/// every expression it checked. Code generation reads the types.
pub struct Analysis {
    pub diags: Vec<Diagnostic>,
    /// The declarations the file was checked against. In a project, the whole project's,
    /// shared by every file checked after the same edit.
    pub syms: Arc<Symbols>,
    pub types: Types,
    /// The locals of the file and every use of them, for editors (`ide.rs`).
    pub locals: Locals,
    /// Where a fix the parser was certain of turned out to be a guess (`habits::settle`).
    pub doubts: Vec<habits::Doubt>,
    /// What its functions touch and call, for the rule on state (C0295): a project's files'
    /// are joined.
    pub(crate) state: state_report::Kept,
    /// Each `?` that calls a `From`: where it is, and where that is declared. It is a call
    /// with no name of its own, so nothing that follows names finds it.
    pub conversions: Vec<(Span, Span)>,
}

/// A local name: a `let` or `var`, a parameter, a name bound by a pattern, or a function
/// declared inside another.
#[derive(Clone, Debug)]
pub struct LocalDef {
    pub name: String,
    /// Where the name is written in its declaration.
    pub span: Span,
    pub ty: Ty,
    /// "let", "var", "parameter", "binding" or "function".
    pub kind: &'static str,
    /// The name can be used up to here: the end of the block (or body) it's declared in.
    pub visible_to: u32,
}

/// Every local declared in a file, and where each is used.
#[derive(Default)]
pub struct Locals {
    pub defs: Vec<LocalDef>,
    /// (where a name is used, where the local it means is declared).
    pub uses: Vec<(Span, Span)>,
    /// Names written on their own that aren't locals: where, and what they mean.
    pub names: Vec<(Span, Named)>,
}

/// What a bare name that isn't a local turned out to be.
#[derive(Clone, Debug, PartialEq)]
pub enum Named {
    /// A top-level function.
    Func(String),
    /// A type, used as a value: `Point(1, 2)`, `Shape.Circle`.
    Type(String),
    /// A field, property or method of the type the code is in: (the type, the member).
    Member(String, String),
    /// An enum case named in a pattern: (the enum, the case).
    Case(String, String),
}

/// The type of each checked expression, keyed by the expression's span.
#[derive(Default)]
pub struct Types(
    HashMap<(u32, u32), Ty>,
    HashMap<(u32, u32), Vec<Ty>>,
    /// The expressions that never finish (`diverges`).
    std::collections::HashSet<(u32, u32)>,
    /// What the code around an expression wanted it to be, where that was known: what an
    /// editor or an agent asks of a position (decision 0074).
    HashMap<(u32, u32), Ty>,
    /// The bodies of lambdas that wait for nothing and stand where a function that gives a
    /// task is wanted (decision 0078): the code generator runs each as a task.
    std::collections::HashSet<(u32, u32)>,
    /// The SQL written at a call of `Std.Db`'s (decision 0113), as the host is to prepare it.
    HashMap<(u32, u32), Arc<db::Statement>>,
    /// Whether the entry file reads `args`, what the program was handed (decision 0132).
    bool,
    /// The members named here, by where, that an `extend` block of the program's gave a type
    /// the language has, and that type has one of that name itself (decision 0141). The code
    /// generator can't tell by the type: in a generic function's copy for `int`, a list of `T`
    /// is a `List<int>`, and the function meant the language's.
    std::collections::HashSet<(u32, u32)>,
);

impl Types {
    /// Adds the types of another file of the same project. Each file has its own range of
    /// offsets (`diag::file_base`), so nothing here is replaced.
    pub fn absorb(&mut self, other: &Types) {
        self.0.extend(other.0.iter().map(|(k, v)| (*k, v.clone())));
        self.1.extend(other.1.iter().map(|(k, v)| (*k, v.clone())));
        self.2.extend(other.2.iter().copied());
        self.3.extend(other.3.iter().map(|(k, v)| (*k, v.clone())));
        self.4.extend(other.4.iter().copied());
        self.5.extend(other.5.iter().map(|(k, v)| (*k, v.clone())));
        self.6 |= other.6;
        self.7.extend(other.7.iter().copied());
    }

    /// Whether the member named at `span` is the program's, where the type has one of its own
    /// by that name.
    pub fn is_own(&self, span: Span) -> bool {
        self.7.contains(&(span.start, span.end))
    }

    /// Whether the entry file reads `args` and has none of its own.
    pub fn reads_args(&self) -> bool {
        self.6
    }

    /// The statement the string at `span` is, if it is SQL (`db.rs`).
    pub fn statement(&self, span: Span) -> Option<&Arc<db::Statement>> {
        self.5.get(&(span.start, span.end))
    }

    /// Every statement a file asks, with where its string is, in the order they are written.
    pub fn statements(&self) -> Vec<(Span, &Arc<db::Statement>)> {
        let mut all: Vec<_> = self
            .5
            .iter()
            .map(|((start, end), s)| (Span::new(*start as usize, *end as usize), s))
            .collect();
        all.sort_by_key(|(span, _)| span.start);
        all
    }

    /// Whether the lambda whose body is at `body` waits for nothing but stands where a
    /// function that gives a task is wanted (decision 0078).
    pub fn plain_as_task(&self, body: Span) -> bool {
        self.4.contains(&(body.start, body.end))
    }

    /// The type wanted of the smallest expression around `offset` that had one: what fits
    /// there, whatever is written now.
    pub fn expected_at(&self, offset: u32) -> Option<(Span, Ty)> {
        self.3
            .iter()
            .filter(|((start, end), _)| *start <= offset && offset <= *end)
            .min_by_key(|((start, end), _)| (end - start, *start))
            .map(|((start, end), ty)| (Span::new(*start as usize, *end as usize), ty.clone()))
    }

    /// Does working out the expression at `span` never finish? Its type is `never` or
    /// holds one, a part of it that always runs never finishes, or every way through it
    /// ends so. This is the one place that is decided: the builder reads it.
    pub fn diverges(&self, span: Span) -> bool {
        self.2.contains(&(span.start, span.end))
    }

    /// The checked type of the expression at `span`.
    pub fn at(&self, span: Span) -> Ty {
        self.0
            .get(&(span.start, span.end))
            .cloned()
            .unwrap_or(Ty::Unknown)
    }

    /// For a call to a generic function or method at `span`: the type each of its generic
    /// parameters stands for there, in the order they're declared. They may mention the
    /// caller's own generic parameters.
    pub fn call_args(&self, span: Span) -> Option<&Vec<Ty>> {
        self.1.get(&(span.start, span.end))
    }

    /// The smallest checked expression that contains `offset`, and its type.
    pub fn smallest_at(&self, offset: u32) -> Option<(Span, Ty)> {
        self.0
            .iter()
            .filter(|((start, end), _)| *start <= offset && offset <= *end)
            .min_by_key(|((start, end), _)| (end - start, *start))
            .map(|((start, end), ty)| (Span::new(*start as usize, *end as usize), ty.clone()))
    }

    /// The smallest checked expression that ends exactly at `offset`, and its type.
    pub fn ending_at(&self, offset: u32) -> Option<(Span, Ty)> {
        self.0
            .iter()
            .filter(|((_, end), _)| *end == offset)
            .min_by_key(|((start, end), _)| end - start)
            .map(|((start, end), ty)| (Span::new(*start as usize, *end as usize), ty.clone()))
    }

    /// The checked type of `e`, or `Unknown` if the checker never reached it.
    pub fn of(&self, e: &Expr) -> Ty {
        self.0
            .get(&(e.span.start, e.span.end))
            .cloned()
            .unwrap_or(Ty::Unknown)
    }
}

/// What a name inside a type's member resolved to. Recorded for the class-field rule
/// (`fields.rs`), so it sees exactly the scopes the checker used.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Resolved {
    /// A local, parameter, pattern binding, local function or top-level binding.
    Local,
    /// One of the type's own fields.
    Field,
    /// A property or an instance method of the type: using it uses `this`.
    Member,
    /// A static method of the type.
    Static,
}

/// Checks a parsed file and returns everything code generation needs.
pub fn analyze(file: &File, src: &str) -> Analysis {
    analyze_in(file, src, 0, None)
}

/// A project's declarations, collected once after each edit and shared by every file's
/// check: collecting them for each file would cost files × declarations, in time and in
/// memory, since each file's check keeps what it was checked against.
pub struct Collected {
    pub syms: Arc<Symbols>,
    type_names: Arc<HashMap<String, (DefKind, usize)>>,
    /// How far each type is seen (C0247).
    levels: Arc<HashMap<String, visibility::Vis>>,
    /// What collecting them said, about every file.
    diags: Arc<[Diagnostic]>,
}

impl Collected {
    /// `decls` is every file's declarations, renamed.
    pub fn new(decls: &File, names: &Names) -> Collected {
        let mut diags = Vec::new();
        let syms = symbols::collect_in(decls, Some(names), &mut diags);
        Collected {
            type_names: Arc::new(type_names(&syms)),
            syms: Arc::new(syms),
            levels: Arc::new(visibility::levels(decls)),
            diags: diags.into(),
        }
    }

    /// The same, as the files with the sight `s` see it (decision 0145).
    pub fn seen_from(&self, s: &crate::project::Sight, names: &Names) -> Collected {
        Collected {
            syms: Arc::new(self.syms.seen_from(s, names)),
            type_names: self.type_names.clone(),
            levels: self.levels.clone(),
            diags: self.diags.clone(),
        }
    }
}

fn type_names(syms: &Symbols) -> HashMap<String, (DefKind, usize)> {
    syms.types
        .iter()
        .map(|(name, def)| (name.clone(), (def.kind, def.generics.len())))
        .collect()
}

/// A file's place in its project, for checking it (decision 0039).
pub struct Within<'a> {
    /// Every file's declarations, under their full names (`project::rename`).
    pub decls: &'a File,
    /// What those declarations are, collected once for the project.
    pub collected: &'a Collected,
    pub names: &'a Names,
    /// What the file is to the project: only the entry file runs code, a source file's
    /// top-level `let`s are constants, and a test file's are made afresh for each test.
    pub role: Role,
    /// The models the project's `cairn.toml` names (decision 0114), or `None` where nothing
    /// was read from a manifest.
    pub models: Option<&'a [String]>,
    /// The project's database (decision 0113), or `None` where its manifest has none.
    pub database: Option<&'a crate::migrations::Database>,
}

/// Checks one file. `base` is where its spans start. In a project, `file` is the file with
/// its declarations renamed, and `within` holds the rest of the project: the declarations
/// are collected from all of it, and only this file's code is checked. Only what is said
/// about this file is returned.
pub fn analyze_in(file: &File, src: &str, base: u32, within: Option<&Within>) -> Analysis {
    symbols::start_suggestions();
    crate::with_big_stack(|| {
        exhaust::start_file();
        let mut diags = Vec::new();
        let names = within.map(|w| w.names);
        let here = crate::diag::Span::at(base).file();
        let (syms, type_names) = match within {
            // What the declarations of other files get wrong is said when they are checked.
            Some(w) => {
                diags.extend(
                    w.collected
                        .diags
                        .iter()
                        .filter(|d| d.span.file() == here)
                        .cloned(),
                );
                (w.collected.syms.clone(), w.collected.type_names.clone())
            }
            // With the standard library's namespaces it opens (`std_ns`), whose own
            // mistakes, if any, are their tests' to find.
            // (A namespace is checked this way too, with those it is built on.)
            None => {
                let opened: Vec<&std_ns::Namespace> = std_ns::opened(std::iter::once(file))
                    .into_iter()
                    .filter(|ns| ns.file != here)
                    .collect();
                let syms = if opened.is_empty() {
                    symbols::collect(file, &mut diags)
                } else {
                    let mut all = Vec::new();
                    let syms = symbols::collect(&std_ns::joined(file, &opened), &mut all);
                    diags.extend(
                        all.into_iter()
                            .filter(|d| !std_ns::is_std(d.span) || d.span.file() == here),
                    );
                    syms
                };
                for (at, name, needs) in std_ns::clashes(std::iter::once(file)) {
                    diags.push(
                        Diagnostic::error(
                            "C0211",
                            format!("`{name}` is also a type of `{needs}`, which this program opens through another namespace"),
                            at,
                        )
                        .with_label("give this one another name")
                        .with_note("the standard library's namespaces are joined to the program under their own names, so the two can't both be `{name}`".replace("{name}", &name)),
                    );
                }
                let type_names = Arc::new(type_names(&syms));
                (Arc::new(syms), type_names)
            }
        };
        // The namespaces whose types this file may name: those it opens itself, and, for a
        // namespace's own check, itself.
        let opened_std: Vec<usize> = std_ns::opened_directly(std::iter::once(file))
            .iter()
            .map(|ns| ns.file)
            .chain(std_ns::of_span(crate::diag::Span::at(base)).map(|ns| ns.file))
            .collect();
        for d in &file.decls {
            let TopDecl::Using(path, at) = d else {
                continue;
            };
            let path = path.to_string();
            if std_ns::is_std_path(&path) {
                diags.extend(std_ns::wrong_using(&path, *at));
            } else if names.is_none() {
                diags.push(
                    Diagnostic::error("C0240", format!("there is no namespace `{path}` here"), *at)
                        .with_label("this file is on its own")
                        .with_note("a file under a project's `src/` can open the project's other namespaces, and any file the standard library's, as in `using Std.Http;`"),
                );
            }
        }
        if let Some(names) = names {
            for (span, name) in names.unknown_usings(here) {
                if let Some(package) = names.not_needed(name, *span) {
                    let theirs = crate::project::Unseen {
                        why: crate::project::Why::NotNeeded,
                        path: package.to_string(),
                    };
                    diags.push(symbols::out_of_reach(name, theirs, *span));
                    continue;
                }
                let d = Diagnostic::error(
                    "C0240",
                    format!("this project has no namespace `{name}`"),
                    *span,
                )
                .with_label("no folder under `src/` gives this name")
                .with_note("a namespace is its folder's path from `src/`, each part in PascalCase, after the project's root namespace");
                // One that isn't the project's own may be a package's that it hasn't got.
                let ours = names.namespaces(*span);
                let first = |n: &str| n.split('.').next().unwrap_or(n).to_string();
                let foreign = !ours.iter().any(|n| first(n) == first(name));
                let d = match foreign {
                    true => d.with_note("a package's is there when `cairn.toml` has a line for it, which `cairn add` writes"),
                    false => d,
                };
                diags.push(match suggest(name, names.namespaces(*span)) {
                    Some(n) => d.with_fix(
                        format!("change it to `{n}`"),
                        vec![Edit {
                            span: *span,
                            replacement: format!("using {n};"),
                        }],
                    ),
                    None => d,
                });
            }
            if let Some(w) = within {
                diags.extend(visibility::check(file, names, &w.collected.levels));
            }
            for clash in names.clashes(here) {
                diags.push(clash.diagnostic());
            }
            for (at, name) in names.declared_twice(here) {
                diags.push(
                    Diagnostic::error("C0211", format!("`{name}` is declared twice"), *at)
                        .with_label("this file declares it again without `private`")
                        .with_note("in one file, a `private` declaration and one without the word share every use of the name; give one of them another name"),
                );
            }
            if let Some(w) = within.filter(|w| w.role == Role::Entry) {
                diags.extend(exported_twice(file, w.decls, names));
            }
            for h in names.hides(here) {
                diags.push(
                    Diagnostic::warning(
                        "C0250",
                        format!(
                            "this file's own `{}` hides the one in {}",
                            h.name, h.other
                        ),
                        h.at,
                    )
                    .with_label(format!("`{}` in this file means this one", h.name))
                    .with_note("a file's own declaration wins over its namespace's; give one of them another name if this file means to use both"),
                );
            }
        }
        let mut c = Checker {
            src,
            base,
            opened_std,
            names,
            role: within.map_or(Role::Entry, |w| w.role),
            models: within.and_then(|w| w.models),
            database: within.and_then(|w| w.database),
            asks: None,
            no_database_said: false,
            no_owner_said: false,
            owners: None,
            syms,
            type_names,
            diags,
            scopes: Vec::new(),
            holes: Vec::new(),
            assigning: None,
            globals: HashMap::new(),
            state: state::StateGraph::default(),
            args_uses: Vec::new(),
            ctx: FnCtx {
                top_level: true,
                // Only the entry file's statements run, so only they can wait.
                awaits: within.is_none_or(|w| w.role == Role::Entry),
                ..FnCtx::default()
            },
            is_bindings: Vec::new(),
            local_fns: Vec::new(),
            value_ctx: false,
            returns: Vec::new(),
            tries: Vec::new(),
            late: Vec::new(),
            depth: 0,
            type_parts: 0,
            types_to_look_into: MAX_FILE_TYPE_PARTS,
            keys_checked: Default::default(),
            open_keys_checked: Default::default(),
            keyed_types: Default::default(),
            errors: 0,
            idle_types: 0,
            bind_mutable: false,
            types: Types::default(),
            resolved: HashMap::new(),
            locals: Locals::default(),
            block_ends: Vec::new(),
            own_depth: 0,
            stmt_expr: None,
            called: None,
            receiver: members::Receiver::Other,
            doubts: Vec::new(),
            untyped_holes: Default::default(),
            let_names: HashMap::new(),
            wants: HashMap::new(),
            optional_members: Default::default(),
            lending: None,
            lambdas: Vec::new(),
            tests_needed: Vec::new(),
            tests_unsure: false,
            conversions: Vec::new(),
            undeclared: Vec::new(),
            schemas: crate::schema::Docs::default(),
            spare: Vec::new(),
            borrowed_types: HashMap::new(),
            renames: Vec::new(),
            must_use: attrs::must_use(within.map_or(file, |w| w.decls)),
        };
        c.file(file);
        let uses = c
            .locals
            .uses
            .iter()
            .map(|(u, d)| ((u.start, u.end), (d.start, d.end)))
            .collect();
        let mut settle =
            settle::Settle::new(&mut c.types, &c.untyped_holes, uses, &c.let_names, &c.wants);
        settle.run(file);
        // With errors already, a type may be open because of one of them: say only those.
        if !c.diags.iter().any(|d| d.is_error()) {
            settle.open_types(file);
            for (span, t) in std::mem::take(&mut settle.open) {
                c.diags.push(
                    Diagnostic::error(
                        "C0234",
                        format!("can't tell the full type of this value: it's `{t}`"),
                        span,
                    )
                    .with_label("nothing here says the rest")
                    .with_note("give it a type first, as in `let xs: List<int> = [];`"),
                );
            }
        }
        c.late_tries();
        c.main_beside_statements(file);
        c.unread_tasks();
        let early = early::early_reads(file, &c.locals, &c.types, &c.conversions, |n| c.full(n));
        c.diags.extend(early);
        if c.role != Role::Source {
            let here = Span::at(c.base).file();
            let twice = early::twice(file, &c.locals, &c.types, |n| {
                let own = |at: Span| at.file() == here && !std_ns::is_std(at);
                if c.func(n).is_some_and(|f| own(f.span)) {
                    Some("a function")
                } else {
                    c.def(n).is_some_and(|d| own(d.span)).then_some("a type")
                }
            });
            c.diags.extend(twice);
        }
        c.diags.extend(attrs::unknown(file));
        c.diags.extend(tool::misplaced(file));
        c.param_name_fixes();
        if let Some(names) = names {
            for d in &mut c.diags {
                names.roots().for_each(|root| shorten(d, &c.syms, root));
                as_written(d);
            }
        }
        let mut diags = c.diags;
        diags.iter_mut().for_each(Diagnostic::said_in_full);
        diags.sort_by_key(|d| d.span.start);
        Analysis {
            diags,
            syms: c.syms,
            types: c.types,
            locals: c.locals,
            doubts: c.doubts,
            state: c.state.kept,
            conversions: c.conversions,
        }
    })
}

/// A message says a package's declaration by the name a file would write.
pub fn as_written(d: &mut Diagnostic) {
    let texts = [&mut d.message].into_iter().chain(&mut d.label);
    let mut texts: Vec<&mut String> = texts.chain(&mut d.notes).collect();
    for f in &mut d.fixes {
        texts.push(&mut f.message);
        texts.extend(f.edits.iter_mut().map(|e| &mut e.replacement));
    }
    for text in texts {
        if let std::borrow::Cow::Owned(shown) = crate::project::written(text) {
            *text = shown;
        }
    }
}

/// A message about a project says each declaration's short name, as the code calls it:
/// `Stack`, not `Acme.Shapes.Stack`, and never the internal `Acme.<src/a.crn>.Helper`.
/// A name stays full where being full is the point (C0239, C0249), where it names a
/// namespace, and where two declarations of one short name would read alike. Fixes keep
/// what they write.
fn shorten(d: &mut Diagnostic, syms: &Symbols, root: &str) {
    if matches!(d.code, "C0239" | "C0249") {
        return;
    }
    let declared = |name: &str| {
        name.contains(".<")
            || syms.types.contains_key(name)
            || syms.funcs.contains_key(name)
            || syms.consts.contains_key(name)
    };
    // Every full name in the message, label and notes: (whole run, declaration's part).
    let mut texts: Vec<&mut String> = vec![&mut d.message];
    if let Some(l) = &mut d.label {
        texts.push(l);
    }
    texts.extend(d.notes.iter_mut());
    let mut found: Vec<(String, String)> = Vec::new();
    for text in &texts {
        for run in full_name_runs(text, root) {
            // The longest part of it that is a declaration: `Acme.Shapes.Twice.n` is the
            // parameter `n` of `Acme.Shapes.Twice`.
            let parts: Vec<&str> = split_full(&run);
            if let Some(k) = (1..=parts.len())
                .rev()
                .find(|&k| declared(&parts[..k].join(".")))
            {
                found.push((parts[..k].join("."), run));
            }
        }
    }
    // Two declarations of one short name keep their full names.
    let short_of = |full: &str| split_full(full).last().copied().unwrap_or(full).to_string();
    for (full, run) in &found {
        let clash = found
            .iter()
            .any(|(other, _)| other != full && short_of(other) == short_of(full));
        if clash {
            continue;
        }
        let shown = run.replacen(full.as_str(), &short_of(full), 1);
        for text in texts.iter_mut() {
            if text.contains(run.as_str()) {
                **text = text.replace(run.as_str(), &shown);
            }
        }
    }
}

/// A full name's parts: `Acme.<src/a.crn>.Helper` is `Acme`, `<src/a.crn>`, `Helper`.
fn split_full(name: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_path = false;
    for (i, c) in name.char_indices() {
        match c {
            '<' => in_path = true,
            '>' => in_path = false,
            '.' if !in_path => {
                parts.push(&name[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&name[start..]);
    parts
}

/// Each run of a dotted name in `text` that starts with the root namespace: `Acme`, then
/// names or `<path>` parts joined by dots.
fn full_name_runs(text: &str, root: &str) -> Vec<String> {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find(root).map(|i| i + from) {
        from = at + root.len();
        let before = text[..at].chars().next_back();
        if before.is_some_and(|c| ident(c) || c == '.') {
            continue;
        }
        let mut end = at + root.len();
        loop {
            let rest = &text[end..];
            if let Some(path) = rest.strip_prefix(".<") {
                match path.find('>') {
                    Some(close) => end += 2 + close + 1,
                    None => break,
                }
            } else if rest.starts_with('.') && rest[1..].starts_with(ident) {
                end += 1 + rest[1..]
                    .find(|c: char| !ident(c))
                    .unwrap_or(rest.len() - 1);
            } else {
                break;
            }
        }
        if end > at + root.len() {
            out.push(text[at..end].to_string());
        }
        from = end;
    }
    out
}

/// C0239: a member that two packages gave a type, or a package and the type's own, used in a
/// file that sees both (decision 0145).
fn two_mean_it(def: &TypeDef, ty: &str, name: &str, span: Span) -> Option<Diagnostic> {
    let all = def.apart.unclear.get(name)?;
    let list: Vec<String> = all.iter().map(|n| format!("`{n}`")).collect();
    Some(
        Diagnostic::error(
            "C0239",
            format!("`{ty}.{name}` could be that of {}", list.join(" or ")),
            span,
        )
        .with_label("this file opens both")
        .with_note(format!(
            "open only one of them in this file. To use both here, give one another name in a file that opens only it: `extend {ty} {{ public ... {name}Too() => this.{name}(); }}`"
        )),
    )
}

/// C0252: something an opaque type is made of, used outside the file that declares it.
fn opaque_error(owner: &str, message: String, label: &str, span: Span) -> Diagnostic {
    Diagnostic::error("C0252", message, span)
        .with_label(label)
        .with_note(format!(
            "outside its file an opaque type can be passed, stored, compared and printed, and its methods and properties called; a `{owner}` comes from a function or a static method that returns one"
        ))
}

/// C0251 for each `public` function of the entry file `file` that a `public` function of
/// the root namespace shares a name with: the host would get two exports of one name
/// (decision 0039). Generic functions aren't exported, so they can't clash.
fn exported_twice(file: &File, decls: &File, names: &Names) -> Vec<Diagnostic> {
    fn exported(item: &Item) -> Option<&Ident> {
        match &item.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) if item.public && f.generics.is_empty() => {
                Some(&f.name)
            }
            _ => None,
        }
    }
    let mut out = Vec::new();
    for decl in &file.decls {
        let TopDecl::Item(item) = decl else { continue };
        let Some(name) = exported(item) else { continue };
        let short = crate::project::short(&name.name);
        let offered = format!("{}.{short}", names.root());
        let other = decls.decls.iter().find_map(|d| match d {
            TopDecl::Item(i) => exported(i).filter(|n| n.name == offered),
            _ => None,
        });
        if let Some(other) = other {
            out.push(
                Diagnostic::error(
                    "C0251",
                    format!("two `public` functions would be exported as `{short}`"),
                    name.span,
                )
                .with_label(format!("so is the one in {}", names.path(other.span)))
                .with_note("the entry file's `public` functions and the root namespace's are both exported under their own names; rename one, or drop `public` from one"),
            );
        }
    }
    out
}

/// The types one question about a type has looked into, so its walk through their fields ends.
pub(crate) struct Looked {
    seen: std::collections::HashSet<Ty>,
    /// The parts of types this question may still look at, in all.
    left: usize,
}

impl Default for Looked {
    fn default() -> Self {
        Looked::within(MAX_FILE_TYPE_PARTS)
    }
}

impl Looked {
    fn within(left: usize) -> Self {
        Looked {
            seen: std::collections::HashSet::new(),
            left,
        }
    }

    /// Whether `t` has been looked into already, or is past the limits below. Otherwise it is
    /// remembered. Asking costs what reading `t` does, whatever the answer.
    pub(crate) fn stops_at(&mut self, t: &Ty) -> bool {
        let parts = t.parts_up_to(MAX_FIELD_TYPE_PARTS);
        self.left = self.left.saturating_sub(parts);
        if self.left == 0
            || parts > MAX_FIELD_TYPE_PARTS
            || self.seen.len() > MAX_TYPES_LOOKED_INTO
            || self.seen.contains(t)
        {
            return true;
        }
        self.seen.insert(t.clone());
        false
    }
}

/// Expressions nested deeper than this are reported instead of checked.
const MAX_DEPTH: usize = 20_000;
/// The most parts (`int`, `List<..>`, each tuple and each of its items) one expression's type
/// may have. Real programs stay in the tens.
const MAX_TYPE_PARTS: usize = 1_000;
/// The most errors looked for in one file. 200 are shown (`db::MAX_DIAGNOSTICS`), and a file
/// of three hundred thousand took eight seconds to be told so.
const MAX_ERRORS: usize = 2_000;
/// The most parts a generic type may have for its fields to be looked into. `P<T>` with a
/// field of `P<(T, T)>` doubles each time it is met again, and would use all the memory
/// there is (found by the fuzzer, seed 1221).
const MAX_FIELD_TYPE_PARTS: usize = 128;
/// The most types one question about a type looks into.
const MAX_TYPES_LOOKED_INTO: usize = 1_000;
/// A type this small costs nothing however often it is used.
const SMALL_TYPE_PARTS: usize = 32;
/// The most parts all the larger types of a file's expressions may have between them. Each
/// use of a value copies its type: a type just under the limit above, used ten thousand
/// times, is as costly as one far over it.
const MAX_FILE_TYPE_PARTS: usize = 1_000_000;

/// Why naming every case of a library's error isn't enough (decision 0110).
const MAY_GROW: &str = "every case it has today is handled, but a later version may give this type another: say what happens then";

/// How many missing cases a `match` error lists before saying "and more".
const MISSING_LIMIT: usize = 12;

/// How far `assignable_as` looks at what a function type uses.
#[derive(Clone, Copy, PartialEq)]
enum CapsRule {
    /// Not at all: would the value fit if capabilities weren't there?
    Ignored,
    /// One function passed or assigned: it may use fewer than are allowed.
    Outermost,
    /// Inside another type: the two say the same.
    Exact,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum LocalKind {
    /// A `let` binding; the span is the `let` keyword, for the "use `var`" fix.
    Let(Span),
    Var,
    Param,
    /// Bound by a pattern in `match`, `is`, `foreach` or a destructuring `let`.
    Binding,
    /// A local function; the index is into `Checker::local_fns`, for generic calls.
    Fn(usize),
}

#[derive(Clone, Debug)]
struct Local {
    ty: Ty,
    kind: LocalKind,
    /// Where it's declared, for editors: `Checker::declare` fills it in.
    def: Span,
}

impl Local {
    fn mutable(&self) -> bool {
        self.kind == LocalKind::Var
    }
}

/// A `?` in a lambda whose error type what is around it says.
struct LateTry {
    /// The lambda, once it has been checked.
    lambda: Option<Span>,
    span: Span,
    /// What it fails with, or nothing on an `Option`.
    failed: Option<Ty>,
    /// The declarations the lambda is written in, for what they come to.
    holders: Vec<String>,
}

#[derive(Clone, Default)]
struct FnCtx {
    /// `None` at the top level and in tests, where `return` has nothing to check against.
    ret: Option<Ty>,
    self_def: Option<String>,
    self_ty: Option<Ty>,
    generics: Vec<String>,
    in_ctor: bool,
    in_static: bool,
    /// In a lambda with no expected return type: collect `return` types to infer it.
    infer_returns: bool,
    /// The `where` bounds of the generic parameters in scope.
    bounds: Vec<(String, Vec<Ty>)>,
    /// Those of them that are keys already: a type in the signature, or a field of the type
    /// whose method this is, is a `Map<K, int>` or a `Set<K>`, which nothing else can be in.
    keyed: Vec<String>,
    /// Where a bound of each would be written, and what goes before it there.
    wheres: Vec<(String, u32, String)>,
    /// How many loop bodies the code being checked is in, for `break` and `continue`.
    loops: usize,
    /// Checking a loop's condition, step, initialiser or range, where `break` and
    /// `continue` aren't allowed.
    in_header: bool,
    /// The file's top-level statements (not a function, a test or an eval).
    top_level: bool,
    /// The function or method being checked, so a hole in it isn't told to call itself.
    fn_name: Option<String>,
    /// The function or method being checked, as `state.rs` keys it: `Answer`, or
    /// `Cache#Get` for a method. A lambda in it counts as it.
    state_key: Option<String>,
    /// The values being followed that the code is inside (`state.rs`), the handler of an
    /// `Http.Serve(handler)` call among them: the key each is kept under, and how many
    /// scopes there were where it is written. A name from one of those is from outside it,
    /// and outlives each call of it.
    frames: Vec<(String, usize)>,
    /// Inside the check of an `Http.Serve(handler)` call.
    serving: bool,
    /// Checking the members of an `extern class`, the one place an `extern` member is
    /// written (decision 0085).
    in_host_class: bool,
    /// Checking a field's initialiser, where the object isn't built yet.
    in_init: bool,
    /// `await` may be written here: an `async` function, the entry file's statements, a
    /// test, an eval, or a lambda (which is async if it awaits). Decision 0047.
    awaits: bool,
    /// In an `async Stream<T>` function: `T`, what `yield` gives (decision 0060).
    yields: Option<Ty>,
    /// What this code may use, and what it has needed (chapter 3, `uses.rs`).
    uses: Under,
}

struct Checker<'a> {
    /// The file numbers of the standard library's namespaces this file opens (`std_ns`): the
    /// types of any other are no names here.
    opened_std: Vec<usize>,
    src: &'a str,
    /// Where this file's spans start (`diag::file_base`): a span is `base` past its place
    /// in `src`.
    base: u32,
    /// What the names written in this file mean, in a project (decision 0039).
    names: Option<&'a Names>,
    /// What this file is to its project. A program of one file is its own entry file.
    role: Role,
    /// The models the project names, if a manifest was read (`Within::models`).
    models: Option<&'a [String]>,
    /// The project's database (`Within::database`), and what `db.rs` keeps: the call of
    /// `Std.Db`'s whose SQL is about to be checked, and whether this file was told there is
    /// no database.
    database: Option<&'a crate::migrations::Database>,
    asks: Option<db::Asked>,
    no_database_said: bool,
    /// Whether this file was told of an owner's type that isn't there or can't be one.
    no_owner_said: bool,
    /// The types that own rows, once one is asked for (`owner.rs`).
    owners: Option<std::rc::Rc<Vec<owner::Owner>>>,
    syms: Arc<Symbols>,
    type_names: Arc<HashMap<String, (DefKind, usize)>>,
    diags: Vec<Diagnostic>,
    scopes: Vec<HashMap<String, Local>>,
    /// Top-level `let` bindings of an entry file, visible to functions and tests.
    globals: HashMap<String, Local>,
    /// What the entry file's functions touch and call, for the functions that keep state
    /// (`state.rs`, decision 0072).
    state: state::StateGraph,
    /// Where the entry file names `args`, what the program was handed (decision 0132).
    args_uses: Vec<Span>,
    ctx: FnCtx,
    /// Names bound by `is` patterns in the condition being checked.
    is_bindings: Vec<(String, Local)>,
    locals: Locals,
    /// Where each block being checked ends, innermost last.
    block_ends: Vec<u32>,
    /// How many blocks deep the body of the function being checked is, and the expression
    /// statement being checked: a `Log.With` is one of the body's own statements (C0300).
    own_depth: usize,
    stmt_expr: Option<Span>,
    /// The method call whose member is being looked up (`members.rs`).
    called: Option<members::Called>,
    /// What the method about to be called is called on (`members.rs`).
    receiver: members::Receiver,
    /// Fixes of the parser's that a type makes a guess (`habits.rs`).
    doubts: Vec<habits::Doubt>,
    /// Signatures of local functions, so calls to generic ones infer their parameters.
    local_fns: Vec<FnSig>,
    /// Is the expression being checked used as a value (rather than as a statement)?
    value_ctx: bool,
    /// Where each `todo()` of the language's own is, so a `let` can tell it has one.
    holes: Vec<Span>,
    /// The name being assigned to, while its new value is checked: a hole there isn't
    /// offered the name it's about to replace.
    assigning: Option<String>,
    /// `return` types seen in a lambda whose return type is being inferred.
    /// With each, how strongly it decides a numeric type (`literal_rank`).
    returns: Vec<(Ty, Span, u8)>,
    /// Each `?` seen in such a lambda, and what it fails with (nothing, on an `Option`).
    tries: Vec<(Span, Option<Ty>)>,
    /// Those of a lambda that didn't say itself what it fails with: what is around it does,
    /// and is known once the file is checked (`late_tries`).
    late: Vec<LateTry>,
    depth: usize,
    /// The parts of every type larger than `SMALL_TYPE_PARTS` seen so far, added up.
    type_parts: usize,
    /// The parts of types `check_keys` may still look at, and the types it found right.
    types_to_look_into: usize,
    keys_checked: std::collections::HashSet<Ty>,
    /// The same of types with a generic parameter in them, which hold for one body only.
    open_keys_checked: std::collections::HashSet<Ty>,
    /// The generic parameters that each type's own fields use as keys, once it was asked.
    keyed_types: HashMap<String, Vec<String>>,
    /// The errors found so far: past `MAX_ERRORS`, nothing more is looked into.
    errors: usize,
    /// How many of them are about type arguments that do nothing (C0318).
    idle_types: usize,
    /// Pattern bindings are mutable while checking a `var (a, b) = ...` pattern.
    bind_mutable: bool,
    /// The type of each expression checked so far.
    types: Types,
    /// Inside a type's members: what each name resolved to, by the name's span.
    resolved: HashMap<(u32, u32), Resolved>,
    /// Holes nothing gives a type, and for each `let` with a value, the names it
    /// declares: what `settle` needs to say which expressions never finish.
    untyped_holes: std::collections::HashSet<(u32, u32)>,
    let_names: HashMap<(u32, u32), Vec<(u32, u32)>>,
    /// What each argument of a call is wanted as, once the call's type parameters are
    /// settled.
    wants: HashMap<(u32, u32), Ty>,
    /// `x?.m` where `m` itself is optional, by span: its type is `m`'s own, so a `Func<T>?`
    /// there is an optional function, which `x?.m()` can't call.
    optional_members: std::collections::HashSet<(u32, u32)>,
    /// The expression about to be checked that may be a borrowed function: a call's
    /// callee, or an argument to a parameter that borrows (chapter 3).
    lending: Option<(u32, u32)>,
    /// Each lambda and local function being checked: how many scopes were open where it
    /// began, and the first function borrowed from outside it that it mentions.
    lambdas: Vec<(usize, Option<String>)>,
    /// What the file's tests and evals needed: a capability its `uses` line declares for
    /// them isn't unused.
    tests_needed: Vec<String>,
    /// A test or an eval has a hole in it, or calls something nothing is known of: what
    /// the file's tests need isn't all known.
    tests_unsure: bool,
    conversions: Vec<(Span, Span)>,
    /// The schemas made for this file's questions and tools, without what comments say.
    schemas: crate::schema::Docs,
    /// The capabilities that functions, or the file's statements, use and don't declare.
    undeclared: Vec<String>,
    /// Each warning about capabilities declared for nothing: where it is, and which.
    spare: Vec<(Span, Vec<String>)>,
    /// Where each borrowed parameter's type ends, by where its name is declared, for the
    /// fix that writes `uses Nothing` there. A parameter leaves once the fix is offered.
    borrowed_types: HashMap<u32, u32>,
    /// C0291's renames, by the error's place in `diags`: each parameter's declaration
    /// and the interface's name for it. Their fix is made once every use is recorded.
    renames: Vec<(usize, Vec<(Span, String)>)>,
    /// Types and functions marked `[MustUse]`, by full name, and why (decision 0066).
    must_use: HashMap<String, String>,
}

impl Checker<'_> {
    // ------------------------------------------------------------------ helpers

    fn err(&mut self, d: Diagnostic) {
        self.errors += usize::from(d.is_error());
        self.diags.push(d);
    }

    fn resolve(&mut self, t: &Type) -> Ty {
        let r = Resolver {
            type_names: &self.type_names,
            names: self.names,
            declared: &self.syms.capabilities,
        };
        let generics = self.ctx.generics.clone();
        let ty = r.resolve(t, &generics, &mut self.diags);
        self.check_keys(&ty, t.span);
        self.note_written_type(&ty);
        ty
    }

    /// A parameter's type: a function type with no `uses` clause is borrowed (chapter 3).
    fn resolve_param(&mut self, t: &Type) -> Ty {
        let r = Resolver {
            type_names: &self.type_names,
            names: self.names,
            declared: &self.syms.capabilities,
        };
        let generics = self.ctx.generics.clone();
        let ty = r.resolve_param(t, &generics, &mut self.diags);
        self.check_keys(&ty, t.span);
        ty
    }

    /// `using let b = ...;` is for one buffer, by a plain name, inside a function.
    fn check_using(&mut self, pat: &Pattern, ty: &Ty, has_value: bool, span: Span) {
        let problem = if !matches!(pat.kind, PatternKind::Name(_)) {
            Some((
                "`using` declares one name".to_string(),
                "as in `using let pixels = Bytes(1024);`",
            ))
        } else if !has_value {
            Some((
                "`using` needs the buffer it's for".to_string(),
                "as in `using let pixels = Bytes(1024);`",
            ))
        } else if !matches!(ty, Ty::Buffer(_)) && !ty.has_unknown() {
            Some((
                format!("`using` is for a `Bytes` or a `Buffer`, and this is `{ty}`"),
                "the collector releases everything else by itself: write a plain `let`",
            ))
        } else if self.ctx.top_level && self.scopes.len() <= 1 {
            Some((
                "`using` can't be used on a top-level `let`".to_string(),
                "a top-level `let` lasts for the whole program; use it inside a function or a block",
            ))
        } else {
            None
        };
        if let Some((message, note)) = problem {
            self.err(
                Diagnostic::error("C0237", message, span)
                    .with_label("can't be `using`")
                    .with_note(note),
            );
        }
    }

    /// The one argument of `Bytes(n)` and `Buffer<T>(n)`: how many elements.
    fn buffer_length(&mut self, args: &[Arg], what: &str, span: Span) {
        if args.len() != 1 {
            self.err(
                Diagnostic::error(
                    "C0205",
                    format!(
                        "`{what}(...)` takes 1 argument, its length, found {}",
                        args.len()
                    ),
                    span,
                )
                .with_note(format!("as in `{what}(1024)`")),
            );
            self.args_unknown(args);
            return;
        }
        let t = self.value(&args[0].value, Some(&Ty::Int));
        self.expect_ty(args[0].value.span, &t, &Ty::Int);
    }

    /// A standard-library name such as `Assert`, unless the program has its own.
    fn is_std(&self, base: &Expr, name: &str) -> bool {
        matches!(&base.kind, ExprKind::Name(id)
            if id.name == name
                && self.lookup_local(name).is_none()
                && self.self_member(name).is_none()
                && !self.def(name).is_some())
    }

    /// The standard module `base` names (`Console`, `Http`, `Llm`), if it names one and
    /// nothing in the program has taken the name.
    fn std_module(&self, base: &Expr) -> Option<&'static str> {
        let ExprKind::Name(id) = &base.kind else {
            return None;
        };
        let name = STD_VALUES
            .iter()
            .find(|n| **n == id.name && **n != "panic")?;
        self.is_std(base, name).then_some(*name)
    }

    /// The type of what a member is read from or a method called on. A standard module
    /// isn't a value, but it is a fine thing to put before a dot; its members have no
    /// signatures yet (they arrive with later phases), so anything after the dot passes.
    fn receiver(&mut self, base: &Expr) -> Ty {
        if self.std_module(base).is_some() {
            return Ty::Unknown;
        }
        // `None.Name`: nothing says what kind of `None` this is.
        if matches!(&base.kind, ExprKind::Name(id) if id.name == "None")
            && self.lookup_local("None").is_none()
        {
            self.err(
                Diagnostic::error("C0234", "can't tell what type this `None` is", base.span)
                    .with_label("nothing here says")
                    .with_note("a `None` needs a type from where it's used, as in `let name: string? = None;`"),
            );
            return Ty::Unknown;
        }
        // A type before a dot: `double.Parse(text)`, `Schema.Of(5)`.
        if matches!(&base.kind, ExprKind::Name(id) if self.type_word(&id.name)) {
            return Ty::Unknown;
        }
        let t = self.value(base, None);
        self.open_type(base, &t);
        t
    }

    /// `Console?.Print(x)`, `int?.Parse(s)`: `?.` asks whether a value is there, and a
    /// module or a type isn't a value.
    fn optional_on_a_name(&mut self, base: &Expr) {
        let ExprKind::Name(id) = &base.kind else {
            return;
        };
        let what = if self.std_module(base).is_some() {
            "module"
        } else if self.type_word(&id.name) {
            "type"
        } else {
            return;
        };
        self.err(
            Diagnostic::error(
                "C0207",
                format!("`{}` is a {what}, not a value", id.name),
                id.span,
            )
            .with_label("`?.` needs a value that may be `None`")
            .with_note("use `.`"),
        );
    }

    /// `Bytes.Print(x)`, `bool.Parse(s)`: a member asked of one of the types this phase
    /// builds, which have none of their own (`int`, `long` and `double` have `Parse`, dealt
    /// with before this). Says so and returns true. Types that arrive with later phases
    /// (`Schema`, `Dataset`) have members nothing lists yet, and pass.
    fn built_type_member(&mut self, base: &Expr, name: &Ident) -> bool {
        let ExprKind::Name(id) = &base.kind else {
            return false;
        };
        const BUILT: &[&str] = &[
            "List",
            "Map",
            "Set",
            "Deque",
            "Option",
            "Result",
            "Bytes",
            "Buffer",
            "Comparable",
            "Equatable",
            "Hashable",
            "From",
        ];
        let built =
            PRIMITIVE_NAMES.contains(&id.name.as_str()) || BUILT.contains(&id.name.as_str());
        if !built || !self.type_word(&id.name) {
            return false;
        }
        let mut d = Diagnostic::error(
            "C0203",
            format!("`{}` has no member `{}`", id.name, name.name),
            name.span,
        )
        .with_label(format!("`{}` is a type", id.name));
        let added = self.syms.ext_named(&id.name);
        if let Some(d) = added.and_then(|(_, def)| self.unopened(def, name, &d)) {
            self.err(d);
            return true;
        }
        if name.name == "Parse" {
            d = d.with_note("`int`, `long` and `double` have `Parse`");
        }
        if name.name == "FromCode" {
            d = d.with_note("`string` has `FromCode`");
        }
        if let Some(note) = habits::static_note(&id.name, &name.name) {
            d = d.with_note(note);
        }
        self.err(d);
        true
    }

    /// Is `name` one of the language's own type names, with nothing in the program having
    /// taken it: `int`, `List`, `Bytes`?
    fn type_word(&self, name: &str) -> bool {
        (PRIMITIVE_NAMES.contains(&name)
            || STD_TYPES.contains(&name)
            || ["List", "Map", "Set", "Option", "Result"].contains(&name))
            && self.lookup_local(name).is_none()
            && self.self_member(name).is_none()
            && !self.def(name).is_some()
            && !self.func(name).is_some()
    }

    /// A value used where its whole type has to be known (printed, or asked for a member)
    /// while part of it is still open: `[]` holds what? Said once, and not on top of an
    /// error that already explains why the type isn't known.
    fn open_type(&mut self, e: &Expr, t: &Ty) {
        if !t.has_unknown() || t.is_vague() {
            return;
        }
        // A part that comes from a later phase's module (`Llm.Ask(...)`, a `let` that
        // holds one) is unknown for a reason of its own, and what holds it is open only
        // because of that: `(1, Llm.Ask(text))`, `[Schema.Of(5)]`.
        if self.has_untyped_part(e) {
            return;
        }
        let explained = self
            .diags
            .iter()
            .any(|d| d.is_error() && d.span.start >= e.span.start && d.span.end <= e.span.end);
        if explained {
            return;
        }
        self.err(
            Diagnostic::error(
                "C0234",
                format!("can't tell the full type of this value: it's `{t}`"),
                e.span,
            )
            .with_label("nothing here says the rest")
            .with_note("give it a type first, as in `let xs: List<int> = [];`"),
        );
    }

    /// Does `e`, or anything inside it, have a type that isn't known at all? (An empty
    /// list or a `None` is known to be a list or an Option: it is only part open.)
    fn has_untyped_part(&self, e: &Expr) -> bool {
        if self.types.at(e.span).is_vague() {
            return true;
        }
        // A variable's type was settled, or complained about, where it was declared:
        // saying so again at each use would only repeat it.
        if let ExprKind::Name(id) = &e.kind {
            if self
                .lookup_local(&id.name)
                .is_some_and(|l| l.ty.has_unknown())
            {
                return true;
            }
        }
        // The name being called (`Err` in `Err("lost")`) has no type of its own.
        // (A method's name has none either, but what it is called on does.)
        let mut found = false;
        let called = match &e.kind {
            ExprKind::Call { callee, .. } => {
                // `Buffer<int>` in `Buffer<int>(4)` is a name too, with its types written.
                let name = match &callee.kind {
                    ExprKind::Generic { base, .. } => base,
                    _ => callee,
                };
                match &name.kind {
                    ExprKind::Name(_) => Some(callee.span),
                    ExprKind::Field { base, .. } => {
                        let named_type = matches!(self.types.at(base.span), Ty::TypeName(_));
                        found = !named_type && self.has_untyped_part(base);
                        Some(callee.span)
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        crate::syntax::walk::children(e, &mut |c| {
            found |= Some(c.span) != called && self.has_untyped_part(c)
        });
        found
    }

    /// A value that is used up here (printed, looped over, or left as a statement): its
    /// whole type has to be known, and a type's name isn't a value.
    fn whole_value(&mut self, e: &Expr, t: &Ty) {
        if let Ty::TypeName(name) = t {
            self.err(
                Diagnostic::error("C0207", format!("`{name}` is a type, not a value"), e.span)
                    .with_label("a value goes here"),
            );
            return;
        }
        // `Some(Point)`, `[Point]`: a type's name inside what is kept (fuzz seed 46).
        if holds_type_name(t) {
            if let Some((at, name)) = self.type_name_within(e) {
                self.err(
                    Diagnostic::error("C0207", format!("`{name}` is a type, not a value"), at)
                        .with_label("a value goes here"),
                );
                return;
            }
        }
        self.open_type(e, t);
    }

    /// The first part of `e` that is a type's name used as a value: not a call's callee,
    /// and not the base of a member (`Point.Origin`).
    fn type_name_within(&self, e: &Expr) -> Option<(Span, String)> {
        let skip = match &e.kind {
            ExprKind::Call { callee, .. } => Some(callee.span),
            ExprKind::Field { base, .. } => Some(base.span),
            _ => None,
        };
        let mut found = None;
        crate::syntax::walk::children(e, &mut |c| {
            if found.is_some() || Some(c.span) == skip {
                return;
            }
            found = match self.types.at(c.span) {
                Ty::TypeName(name) => Some((c.span, name)),
                _ => self.type_name_within(c),
            };
        });
        found
    }

    /// A function or a task can't be printed: `$"{f}"` meant `$"{f(x)}"`, and `$"{t}"`
    /// meant `$"{await t}"`. `how` is what the code does with the text: print or join.
    fn printable(&mut self, e: &Expr, t: &Ty, how: &str) {
        let (what, fix) = match t {
            Ty::Func(..) => (
                "a function".to_string(),
                format!("call it, and {how} what it gives back"),
            ),
            Ty::Task(_) => (
                "a task".to_string(),
                format!("`await` it, and {how} what it produces"),
            ),
            Ty::Stream(_) => (
                "a stream".to_string(),
                format!("loop over it with `await foreach (item in ...)`, and {how} each item"),
            ),
            Ty::Named(n, _) if n == symbols::JS_VALUE && self.syms.hosts.contains_key(n) => (
                "a `JsValue`".to_string(),
                format!("turn it into a Cairn value with `As<T>()`, and {how} that"),
            ),
            // `[f]`, `Some(task)`, `(1, f)`: what holds one can't be printed either.
            t => match self.holds_unprintable(t, true, &mut Vec::new()) {
                Some(inner) => (
                    format!("`{t}`, which holds {inner},"),
                    format!("{how} what it holds one by one"),
                ),
                None => return,
            },
        };
        let d = Diagnostic::error("C0204", format!("{what} can't be printed"), e.span);
        self.err(match self.meant_to_read(e) {
            Some(how) => d
                .with_label("this makes one, and doesn't read the one before the `.`")
                .with_note(how),
            None => d.with_label(fix),
        });
    }

    /// `length.Hours`, where `Hours` is the static method that makes a `Duration`: how to read
    /// what was meant.
    fn meant_to_read(&self, e: &Expr) -> Option<String> {
        let ExprKind::Field { base, name } = &e.kind else {
            return None;
        };
        let of = self.types.0.get(&(base.span.start, base.span.end))?;
        let Ty::Named(tn, _) = of else { return None };
        self.method_of(tn, &name.name).filter(|m| m.is_static)?;
        self.how_in_std(tn, name)
    }

    /// What the standard library has where another language has `name` on a value, in words.
    fn how_in_std(&self, tn: &str, name: &Ident) -> Option<String> {
        let (to, how) = self.instead_in_std(tn, name)?;
        match to.is_empty() {
            true => how.map(str::to_string),
            false => Some(format!("to read it, `{to}`")),
        }
    }

    /// "a function" or "a task", if one is somewhere inside `t`: in its type arguments, or
    /// in a field of a record or an enum's case, whose text shows its fields. A class
    /// prints as its name, and a type with its own `ToString` chooses its text.
    pub(in crate::check) fn holds_unprintable(
        &self,
        t: &Ty,
        own_text: bool,
        seen: &mut Vec<String>,
    ) -> Option<&'static str> {
        let direct = |p: &Ty| match p {
            Ty::Func(..) => Some("a function"),
            Ty::Task(_) => Some("a task"),
            Ty::Stream(_) => Some("a stream"),
            Ty::Named(n, _) if n == symbols::JS_VALUE && self.syms.hosts.contains_key(n) => {
                Some("a `JsValue`")
            }
            Ty::Deque(_) if !own_text => Some("a deque"),
            Ty::Named(n, _)
                if !own_text && self.def(n).is_some_and(|d| d.kind == DefKind::Interface) =>
            {
                Some("a value of an interface")
            }
            // Printed, a secret is `Secret(***)`; compared, it has no `==`.
            p if !own_text && self.is_secret(p) => Some("a secret"),
            _ => None,
        };
        for p in t.parts() {
            if let Some(found) = direct(p).or_else(|| self.holds_unprintable(p, own_text, seen)) {
                return Some(found);
            }
        }
        let Ty::Named(name, args) = t else {
            return None;
        };
        if seen.contains(name) {
            return None;
        }
        seen.push(name.clone());
        let def = self.def(name)?;
        let has_text = def
            .methods
            .iter()
            .any(|m| m.name == "ToString" && m.params.is_empty() && !m.is_static);
        if !matches!(def.kind, DefKind::Record | DefKind::Enum) || (own_text && has_text) {
            return None;
        }
        let subst: Vec<(String, Ty)> = def
            .generics
            .iter()
            .cloned()
            .zip(args.iter().cloned())
            .collect();
        let fields = def
            .fields
            .iter()
            .map(|f| f.ty.clone())
            .chain(
                def.cases
                    .iter()
                    .flat_map(|c| c.fields.iter().flatten().map(|f| f.ty.clone())),
            )
            .collect::<Vec<_>>();
        fields.iter().find_map(|f| {
            let f = f.subst(&subst);
            direct(&f).or_else(|| self.holds_unprintable(&f, own_text, seen))
        })
    }

    /// Why values of type `t` have no `==`, if they haven't: nothing, a function, a task or
    /// a stream, or something that holds one (a record compares its fields, a list its
    /// items). A class compares by which object it is, so what it holds doesn't matter.
    fn uncomparable(&self, t: &Ty) -> Option<String> {
        if matches!(
            t,
            Ty::Void | Ty::Func(..) | Ty::Task(_) | Ty::Stream(_) | Ty::Deque(_)
        ) {
            return Some(no_equality(t).to_string());
        }
        if let Ty::Named(n, _) = t {
            match self.def(n).map(|d| d.kind) {
                Some(DefKind::Interface) => {
                    return Some(format!(
                        "two `{t}`s may be of different types, so they have no `==`: compare what they say"
                    ));
                }
                // By which object it is, whatever it holds.
                Some(DefKind::Class) if !self.is_js_value(t) => return None,
                _ => {}
            }
        }
        if self.is_js_value(t) {
            return Some(
                "a `JsValue` has no `==`: turn it into a Cairn value with `As<T>()` first".into(),
            );
        }
        if self.is_secret(t) {
            return Some(
                "a secret has no `==`, which would let a program try every value: compare tokens with `Crypto.Equal`".into(),
            );
        }
        self.holds_unprintable(t, false, &mut Vec::new())
            .map(|inner| format!("it holds {inner}, which has no `==`"))
    }

    /// The generic parameter in `t` that keeps values of it from being compared: nothing says
    /// that it is `Equatable` (decision 0141, choice 4).
    fn unequated(&self, t: &Ty) -> Option<String> {
        match t {
            Ty::Param(p) => (!self.has_bound(p, "Equatable")).then(|| p.clone()),
            // By which object it is, whatever it holds.
            Ty::Named(n, _) if self.def(n).is_some_and(|d| d.kind == DefKind::Class) => None,
            t => t.parts().into_iter().find_map(|p| self.unequated(p)),
        }
    }

    /// Whether the code being checked may take `p` for `Equatable` or `Hashable`. A key can be
    /// compared too. A parameter that isn't of this code is answered for where it is.
    fn has_bound(&self, p: &str, iface: &str) -> bool {
        !self.ctx.generics.iter().any(|g| g == p)
            || self.ctx.keyed.iter().any(|k| k == p)
            || self.ctx.bounds.iter().any(|(n, bs)| {
                n == p
                    && bs.iter().any(|b| match b {
                        Ty::Opaque(i, _) => i == iface || i == "Hashable",
                        _ => false,
                    })
            })
    }

    /// Reports that `what` needs the generic parameter `p` to be `bound`, which the code around
    /// it doesn't say, and writes it.
    fn ask_bound(&mut self, p: &str, bound: &str, what: &str, span: Span) {
        let edit = self.ctx.wheres.iter().find(|(n, ..)| n == p);
        let edit = edit.map(|(_, at, before)| Edit {
            span: Span::at(*at),
            replacement: format!("{before}{bound}"),
        });
        // Once for each function: the same words would be written twice.
        let told = |d: &Diagnostic| {
            d.code == "C0229"
                && (d.fixes.iter()).any(|f| edit.is_some() && f.edits.first() == edit.as_ref())
        };
        if self.diags.iter().any(told) {
            return;
        }
        // A type of the program's by that name is what a `where` would ask for.
        let full = (self.names).map_or(bound, |n| n.full(bound, Span::at(self.base)));
        let taken = self.type_names.contains_key(full);
        // An interface it answers to has to say it as well, and may be somebody else's.
        let method = self.ctx.fn_name.clone().unwrap_or_default();
        let answers = (self.ctx.self_def.as_ref())
            .and_then(|n| self.def(n))
            .is_some_and(|d| {
                d.implements.iter().any(|t| match t {
                    Ty::Named(i, _) => self.def(i).is_some_and(|i| i.method(&method).is_some()),
                    _ => false,
                })
            });
        let mut d = Diagnostic::error("C0229", format!("{what} needs `{p}` to be `{bound}`"), span)
            .with_label(format!("`{p}` could be any type"));
        d = match edit {
            _ if taken => d.with_note(format!(
                "a `where` here can't ask for it, since a type of this program is called `{bound}`: give that one another name"
            )),
            Some(edit) if answers => d.with_fix(
                "say so here, and in the interface that this method is for",
                vec![edit],
            ),
            Some(edit) => d.with_certain_fix("say so, and its callers are held to it", vec![edit]),
            None => d.with_note(format!(
                "a method can say so, with `where {p} : {bound}` after its parameters: a property and a constructor can't"
            )),
        };
        self.err(d);
    }

    /// Reports a comparison by `==` of values of `t` that nothing says can be compared.
    /// `what` is what compares them.
    fn ask_equal(&mut self, t: &Ty, what: &str, span: Span) {
        if let Some(p) = self.unequated(t) {
            self.ask_bound(&p, "Equatable", what, span);
        }
    }

    /// The generic parameters of `scope` that `types` use as keys: nothing that can't be one
    /// could be in a value of such a type.
    fn keyed_by(&mut self, scope: &[String], types: &[Ty]) -> Vec<String> {
        let open: Vec<&Ty> = types.iter().filter(|t| t.has_param()).collect();
        if open.is_empty() {
            return Vec::new();
        }
        let mut seen = Looked::within(self.types_to_look_into);
        let mut out = Vec::new();
        for p in scope {
            // `p` as something that is never a key, and all others as something that is.
            let given: Vec<(String, Ty)> = scope
                .iter()
                .map(|q| {
                    let never = Ty::Func(Vec::new(), Box::new(Ty::Void), Caps::default());
                    (q.clone(), if q == p { never } else { Ty::Int })
                })
                .collect();
            if open
                .iter()
                .any(|t| self.impossible(&t.subst(&given), &mut seen).is_some())
            {
                out.push(p.clone());
            }
        }
        self.types_to_look_into = seen.left;
        out
    }

    /// The generic parameters of the type `owner` that its fields use as keys.
    fn keyed_type(&mut self, owner: &str) -> Vec<String> {
        let Some(def) = self.def(owner).cloned() else {
            return Vec::new();
        };
        if def.generics.is_empty() {
            return Vec::new();
        }
        if let Some(known) = self.keyed_types.get(&def.name) {
            return known.clone();
        }
        let found = self.keyed_by(&def.generics, &[def.self_ty()]);
        self.keyed_types.insert(def.name.clone(), found.clone());
        found
    }

    /// Whether `t` is the language's `Secret<T>` (decision 0100), and not a type of the
    /// program's own that has the name.
    fn is_secret(&self, t: &Ty) -> bool {
        matches!(t, Ty::Named(n, _) if n == symbols::SECRET)
            && self
                .def(symbols::SECRET)
                .is_some_and(|d| std_ns::is_std(d.span))
    }

    /// Whether `t` is the language's `JsValue`, and not a type of the program's own that
    /// has the name: the language's is a host object, and a program's is whatever it says.
    fn is_js_value(&self, t: &Ty) -> bool {
        matches!(t, Ty::Named(n, _) if n == symbols::JS_VALUE && self.syms.hosts.contains_key(n))
    }

    /// An `extern` member written anywhere but in an `extern class`'s own body.
    fn extern_misplaced(&mut self, f: &FnDecl) {
        self.err(
            Diagnostic::error("C0277", format!("`{}` is an `extern` member outside an `extern class`", f.name.name), f.name.span)
                .with_label("an `extern` member")
                .with_note(format!("a member binding is written in the body of its `extern class`. To bind more of a class that isn't yours, such as `Std.Dom`'s `Element`, write a function of a module's that takes the object, at the top of the file: `extern {} {}(Element it) uses Ffi;` (decision 0085)", crate::syntax::outline::type_str(&f.ret), f.name.name)),
        );
    }

    /// What every binding's types are held to, a top-level `extern`'s and a member's
    /// alike: no type parameters, since JavaScript is told each type as it is; a function
    /// lent to a binding that doesn't wait can't wait itself; the parameters go out and the
    /// result comes in, an `async extern`'s stream an item at a time (decision 0085).
    fn binding_types(&mut self, f: &FnDecl, sig: &FnSig, shown: &str, member: bool) {
        if let Some(g) = f.generics.first() {
            self.err(
                Diagnostic::error("C0274", format!("`{shown}` has a type parameter, and a binding has none"), g.name.span)
                    .with_label("a type parameter on an `extern`")
                    .with_note("JavaScript is told how each value crosses when the program is built, one way for each binding: write a binding for each type, or take a `JsValue` and turn it into the type with `As<T>()`"),
            );
            return;
        }
        if !f.is_async {
            for (p, ast) in sig.params.iter().zip(&f.params) {
                if let Ty::Func(_, r, _) = &p.ty {
                    if matches!(&**r, Ty::Task(_)) {
                        self.err(
                            Diagnostic::error("C0274", format!("a function lent to `{shown}` can't wait: the binding doesn't"), ast.ty.as_ref().map_or(ast.name.span, |t| t.span))
                                .with_label("a function that gives a task")
                                .with_note("nothing can pause the JavaScript between the program and a function it calls: lend one that doesn't wait, or make the binding an `async extern`"),
                        );
                    }
                }
            }
        }
        let caps = ty::Caps::of(sig.uses.iter().cloned());
        let mut seen = std::collections::HashSet::new();
        for (p, ast) in sig.params.iter().zip(&f.params) {
            if let Some(why) = self.param_crosses(&p.ty, &caps, &mut seen) {
                self.extern_type_error(&why, ast.ty.as_ref().map_or(ast.name.span, |t| t.span));
            }
        }
        // A stream is an `async extern`'s own result and nothing else, and has items.
        let given = match &sig.ret {
            Ty::Stream(item) => {
                let why = if member {
                    Some("a member of an `extern class` doesn't give a stream yet: bind a function of a module that takes the object and gives the stream")
                } else if !f.is_async {
                    Some("a stream comes from an `async extern`, whose JavaScript gives an async iterable: write `async extern`")
                } else if **item == Ty::Void {
                    Some("a stream of `void` has no items to cross")
                } else {
                    None
                };
                if let Some(why) = why {
                    self.err(
                        Diagnostic::error(
                            "C0274",
                            format!("`{shown}` can't give a `{}`", sig.ret),
                            f.ret.span,
                        )
                        .with_label("can't cross to JavaScript")
                        .with_note(why),
                    );
                    return;
                }
                &**item
            }
            r => r,
        };
        if let Some(why) = self.crosses(given, true, &caps, &mut seen) {
            self.extern_type_error(&why, f.ret.span);
        }
    }

    /// A call on a `JsValue` (decision 0085): `value.As<T>()` turns it into a `T` with the
    /// checks a binding's result gets, as a `Result<T, JsError>`, and needs `Ffi`, since
    /// reading a JavaScript value can run JavaScript. Nothing else is called on one.
    fn js_value_call(&mut self, name: &Ident, tys: Option<&[Ty]>, args: &[Arg], span: Span) -> Ty {
        self.args_unknown(args);
        if name.name != "As" {
            self.err(
                Diagnostic::error("C0278", format!("a `JsValue` has no member `{}`", name.name), name.span)
                    .with_label("a `JsValue` is held, passed back and turned into a Cairn type, and that's all")
                    .with_note("bind the property or method with an `extern`, where it is typed and checked, or turn the value into a Cairn type with `As<T>()`"),
            );
            return Ty::Unknown;
        }
        let Some([t]) = tys else {
            self.err(
                Diagnostic::error(
                    "C0278",
                    "`As` says the type it turns a `JsValue` into",
                    name.span,
                )
                .with_label("needs one type argument")
                .with_note("write it after the name: `value.As<int>()`"),
            );
            return Ty::Unknown;
        };
        if let Some(first) = args.first() {
            self.err(
                Diagnostic::error("C0278", "`As<T>()` takes no arguments", first.value.span)
                    .with_label("the value is the one it's called on"),
            );
        }
        let caps = Caps::of(["Ffi".to_string()]);
        if let Some(why) = self.crosses(t, true, &caps, &mut std::collections::HashSet::new()) {
            self.extern_type_error(&why, span);
        }
        if self.is_js_value(t) {
            self.err(
                Diagnostic::error(
                    "C0278",
                    "a `JsValue` is turned into a Cairn type, not into itself",
                    span,
                )
                .with_label("it is already a `JsValue`"),
            );
        }
        self.need(
            &["Ffi".to_string()],
            name.span,
            uses::Why::Calls("JsValue.As"),
        );
        Ty::Result(
            Box::new(t.clone()),
            Box::new(Ty::Named(symbols::JS_ERROR.into(), Vec::new())),
        )
    }

    /// `await task.WithTimeout(limit)` (decision 0077): `Std.Time`'s `Time.Bound(task,
    /// limit)`, which races the task against the clock.
    fn with_timeout(&mut self, base: &Expr, name: &Ident, args: &[Arg], span: Span) -> Ty {
        let bound = self
            .def("Time")
            .filter(|d| std_ns::is_std(d.span))
            .and_then(|d| d.method("Bound").cloned());
        let Some(sig) = bound else {
            self.args_unknown(args);
            self.err(
                Diagnostic::error("C0203", "a task has no member `WithTimeout`", name.span)
                    .with_label("it is in `Std.Time`")
                    .with_certain_fix(
                        "add `using Std.Time;` at the top of the file",
                        vec![Edit {
                            span: Span::at(self.base),
                            replacement: "using Std.Time;\n".into(),
                        }],
                    ),
            );
            return Ty::Unknown;
        };
        let mut all = vec![Arg {
            name: None,
            value: base.clone(),
        }];
        all.extend(args.iter().cloned());
        self.call_sig(&sig, &[], None, &all, "WithTimeout", span)
    }

    /// `Host.NowNanos()` and the rest (`std_ns::host`): a loader's own function, which only
    /// a standard namespace's file calls, checked as a function of its signature.
    fn host_call(&mut self, name: &Ident, args: &[Arg], span: Span) -> Ty {
        self.host_call_of(name, None, args, span)
    }

    /// The same, with the type arguments written: `Host.JsonRead<T>(text, strict)`.
    fn host_call_of(
        &mut self,
        name: &Ident,
        explicit: Option<&[Ty]>,
        args: &[Arg],
        span: Span,
    ) -> Ty {
        let Some((params, ret, uses, is_async)) = std_ns::host(&name.name) else {
            self.args_unknown(args);
            let mut d = Diagnostic::error(
                "C0203",
                format!("`Host` has no member `{}`", name.name),
                name.span,
            );
            if let Some(s) = suggest(&name.name, std_ns::HOST.iter().copied()) {
                d = d.with_fix(
                    format!("change it to `{s}`"),
                    vec![Edit {
                        span: name.span,
                        replacement: s,
                    }],
                );
            }
            self.err(d);
            return Ty::Unknown;
        };
        let generic = params.iter().chain([&ret]).any(Ty::has_param)
            || std_ns::OF_A_TYPE.contains(&name.name.as_str());
        let sig = FnSig {
            name: format!("Host.{}", name.name),
            generics: if generic {
                vec!["T".into()]
            } else {
                Vec::new()
            },
            params: params
                .into_iter()
                .enumerate()
                .map(|(i, ty)| ParamSig {
                    name: format!("#{i}"),
                    ty,
                    default: None,
                    span: Span::new(0, 0),
                })
                .collect(),
            ret,
            is_async,
            is_static: true,
            has_body: true,
            bounds: Vec::new(),
            uses: if uses.is_empty() {
                Vec::new()
            } else {
                vec![uses.to_string()]
            },
            span: name.span,
        };
        // The host's own, which has no body to follow.
        let label = sig.name.clone();
        self.call_followed(&sig, &[], explicit, args, &label, span)
    }

    /// `args` (decision 0132): what the program was handed as it started, as if the entry file
    /// began with `let args: List<string> = ...;`. One that has something of the name keeps it.
    fn hand_args(&mut self, file: &File) {
        let mut bound = std::collections::HashSet::new();
        for d in &file.decls {
            if let TopDecl::Stmt(Stmt {
                kind: StmtKind::Let { pat, .. },
                ..
            }) = d
            {
                early::pattern_names(pat, &mut bound);
            }
        }
        let own = bound.contains(ARGS)
            || self.func(ARGS).is_some()
            || self.def(ARGS).is_some()
            || self.constant(ARGS).is_some();
        if self.role != Role::Entry || own {
            return;
        }
        let def = Span::at(self.base);
        self.bind(
            ARGS,
            Local {
                ty: Ty::List(Box::new(Ty::Str)),
                kind: LocalKind::Let(def),
                def,
            },
        );
        self.state.tables.insert(def.start);
    }

    /// `Console.ReadLine()` and `Console.ReadAll()` (decision 0132), which are the library's.
    fn console_read(&mut self, name: &Ident, args: &[Arg], span: Span) -> Ty {
        let input = self.syms.types.get(std_ns::INPUT);
        let Some(sig) = input.and_then(|d| d.method(&name.name).cloned()) else {
            self.args_unknown(args);
            return Ty::Unknown;
        };
        let label = format!("Console.{}", name.name);
        self.call_sig(&sig, &[], None, args, &label, span)
    }

    /// `Console.Print(x)` and `Console.Write(x)`: one value to show, or none.
    fn console_call(&mut self, name: &Ident, args: &[Arg], span: Span) -> Ty {
        if CONSOLE_READS.contains(&name.name.as_str()) {
            return self.console_read(name, args, span);
        }
        for a in args {
            let t = self.value(&a.value, None);
            self.printable(&a.value, &t, "print");
            self.whole_value(&a.value, &t);
        }
        if !CONSOLE.contains(&name.name.as_str()) {
            return self.console_unknown(name, args.len() < 2);
        }
        if args.len() > 1 {
            self.err(
                Diagnostic::error(
                    "C0205",
                    format!(
                        "`Console.{}` takes one value, but this passes {}",
                        name.name,
                        count(args.len(), "argument")
                    ),
                    span,
                )
                .with_label("put them in one string")
                .with_note(format!("as in `Console.{}($\"{{a}} {{b}}\")`", name.name)),
            );
        }
        Ty::Void
    }

    /// `Console.Print` with no call: not a value.
    fn console_member(&mut self, name: &Ident, span: Span) -> Ty {
        if !CONSOLE.contains(&name.name.as_str()) {
            return self.console_unknown(name, true);
        }
        self.err(
            Diagnostic::error(
                "C0207",
                format!("`Console.{}` has to be called", name.name),
                span,
            )
            .with_label("not a value"),
        );
        Ty::Unknown
    }

    /// `one` is whether it is given one thing to show, or none: `Print` takes no more.
    fn console_unknown(&mut self, name: &Ident, one: bool) -> Ty {
        let d = Diagnostic::error(
            "C0203",
            format!("`Console` has no member `{}`", name.name),
            name.span,
        )
        .with_label("it has `Print`, `Write`, `ReadLine` and `ReadAll`");
        let d = self.instead_of_console(name, one, d);
        self.err(d);
        Ty::Unknown
    }

    /// A member read from, or a method called on, a type that has none.
    fn no_members(&mut self, base: &Ty, name: &Ident) {
        let what = match base {
            Ty::Bool => "a `bool` has no members",
            Ty::Func(..) => "a function has no members: call it",
            Ty::Tuple(_) => "a tuple has no members: take it apart with `let (a, b) = ...`",
            Ty::Void => "there is no value here",
            Ty::Task(_) => "a task has no members: `await` it for what it gives",
            Ty::Stream(_) => {
                "a stream has `Where`, `Select` and `Take`, and is read with `await foreach`"
            }
            Ty::Opaque(..) => {
                "a range is what a `foreach` goes over or a slice takes, and has no members"
            }
            _ => "a number has only `ToString` and `CompareTo`",
        };
        let d = Diagnostic::error(
            "C0203",
            format!("`{base}` has no member `{}`", name.name),
            name.span,
        )
        .with_label(what);
        let d = match base.is_numeric() {
            true => self.instead(base, name, d),
            false => d,
        };
        self.err(d);
    }

    /// Whether `base` is a type with no members of its own: a number, a `bool`, a
    /// function, a tuple or `void`. Every value can be printed, compared and hashed. (What
    /// an `extend` block added is looked for before this is asked.) A task is work and not
    /// a value, so it has none of those either: its one method, `WithTimeout`, is known
    /// where it is called. A member of a task used to pass unchecked, and the build then
    /// had nothing to say of it (the fuzzer's seed 290).
    fn memberless(&self, base: &Ty, name: &str) -> bool {
        if matches!(base, Ty::Task(_)) {
            return true;
        }
        let bare = base.is_numeric()
            || matches!(base, Ty::Bool | Ty::Func(..) | Ty::Tuple(_) | Ty::Void)
            || matches!(base, Ty::Opaque(n, _) if n == "Range");
        bare && name != "ToString"
    }

    /// A method an `extend` block adds to `base`, a type the program didn't declare:
    /// `extend int { int Twice() => this * 2; }` and `3.Twice()`.
    fn ext_method(&self, base: &Ty, name: &str) -> Option<FnSig> {
        let def = self.syms.ext(base)?;
        def.methods
            .iter()
            .find(|m| m.name == name && !m.is_static)
            .cloned()
    }

    /// The same, for a call or a value of it written at `name`: the code generator is told
    /// that this is the one that was meant.
    fn ext_method_at(&mut self, base: &Ty, name: &Ident) -> Option<FnSig> {
        let sig = self.ext_method(base, &name.name);
        self.note_which(name, sig.is_some());
        sig
    }

    /// Whether the member named at `name` is one an `extend` block of the program's gave a
    /// type the language has. An expression may be checked again, with its type known better.
    fn note_which(&mut self, name: &Ident, own: bool) {
        let at = (name.span.start, name.span.end);
        if own {
            self.types.7.insert(at);
        } else if !self.types.7.is_empty() {
            self.types.7.remove(&at);
        }
    }

    /// A static method an `extend` block adds to the type named before the dot:
    /// `int.Zero()`.
    fn ext_static(&self, base: &Expr, name: &str) -> Option<FnSig> {
        let ExprKind::Name(id) = &base.kind else {
            return None;
        };
        if !self.type_word(&id.name) {
            return None;
        }
        let (_, def) = self.syms.ext_named(&id.name)?;
        def.methods
            .iter()
            .find(|m| m.name == name && m.is_static)
            .cloned()
    }

    /// `Assert.Equal(a, b)` and the rest (decision 0024).
    fn assert_call(&mut self, name: &Ident, args: &[Arg], span: Span) -> Ty {
        let (count, ret) = match name.name.as_str() {
            "Equal" | "NotEqual" => (2, Ty::Void),
            "True" | "False" => (1, Ty::Void),
            "Near" => (3, Ty::Void),
            "Fail" => (1, Ty::Never),
            _ => {
                self.args_unknown(args);
                let mut d = Diagnostic::error(
                    "C0203",
                    format!("`Assert` has no member `{}`", name.name),
                    name.span,
                )
                .with_label("not in the standard library");
                if let Some(s) = suggest(&name.name, stdlib::ASSERT.iter().copied()) {
                    d = d.with_fix(
                        format!("change it to `{s}`"),
                        vec![Edit {
                            span: name.span,
                            replacement: s,
                        }],
                    );
                }
                self.err(d);
                return Ty::Unknown;
            }
        };
        if let Some(named) = args.iter().find_map(|a| a.name.as_ref()) {
            self.err(
                Diagnostic::error(
                    "C0205",
                    format!("`Assert.{}` takes its arguments by position", name.name),
                    named.span,
                )
                .with_label("no argument has this name"),
            );
        }
        if args.len() != count {
            let shape = match name.name.as_str() {
                "Near" => "Assert.Near(value, expected, tolerance)",
                "Equal" => "Assert.Equal(value, expected)",
                "NotEqual" => "Assert.NotEqual(value, other)",
                "Fail" => "Assert.Fail(\"why\")",
                "True" => "Assert.True(condition)",
                _ => "Assert.False(condition)",
            };
            self.err(
                Diagnostic::error(
                    "C0205",
                    format!(
                        "`Assert.{}` takes {count} argument{}, found {}",
                        name.name,
                        if count == 1 { "" } else { "s" },
                        args.len()
                    ),
                    span,
                )
                .with_note(format!("as in `{shape}`")),
            );
            self.args_unknown(args);
            return ret;
        }
        match name.name.as_str() {
            "Equal" | "NotEqual" => {
                let (l, r) = self.operands(&args[0].value, &args[1].value, None);
                let both = args[0].value.span.to(args[1].value.span);
                if !self.assignable(&r, &l) && !self.assignable(&l, &r) {
                    self.err(
                        Diagnostic::error("C0204", format!("can't compare `{l}` with `{r}`"), both)
                            .with_label("different types"),
                    );
                } else if let Some(why) = self.uncomparable(&l) {
                    self.err(
                        Diagnostic::error("C0204", format!("`{l}` values can't be compared"), both)
                            .with_label(why),
                    );
                } else if self.unequated(&l).is_some() {
                    self.ask_equal(&l, &format!("`Assert.{}`", name.name), both);
                } else if l.has_unknown() && r.has_unknown() && !l.is_vague() && !r.is_vague() {
                    // `Assert.Equal(None, None)`, `Assert.Equal([], [])`.
                    self.err(
                        Diagnostic::error(
                            "C0234",
                            format!("can't tell the full type of these values: `{l}`"),
                            both,
                        )
                        .with_label("neither side says what it holds"),
                    );
                }
            }
            "Near" => {
                for a in args {
                    let t = self.value(&a.value, Some(&Ty::Double));
                    self.expect_expr(&a.value, &t, &Ty::Double);
                }
            }
            "Fail" => {
                let t = self.value(&args[0].value, Some(&Ty::Str));
                self.expect_ty(args[0].value.span, &t, &Ty::Str);
            }
            _ => {
                let t = self.value(&args[0].value, Some(&Ty::Bool));
                self.expect_ty(args[0].value.span, &t, &Ty::Bool);
            }
        }
        ret
    }

    /// `Task.All` and `Task.Race` (decisions 0047 and 0059). Each is a task of its own.
    fn task_call(&mut self, name: &Ident, args: &[Arg], span: Span) -> Ty {
        let all = name.name == "All";
        if !all && name.name != "Race" {
            self.args_unknown(args);
            self.err(
                Diagnostic::error(
                    "C0203",
                    format!("`Task` has no member `{}`", name.name),
                    name.span,
                )
                .with_label("not in the standard library")
                .with_note("`Task` has `All` and `Race`"),
            );
            return Ty::Unknown;
        }
        let mut max = None;
        let mut given = Vec::new();
        for a in args {
            match &a.name {
                Some(n) if all && n.name == "max" && max.is_none() => max = Some(&a.value),
                Some(n) if all && n.name == "max" => {
                    self.value(&a.value, None);
                    self.err(
                        Diagnostic::error("C0205", "`max:` is given twice", n.span)
                            .with_label("given already"),
                    );
                }
                Some(n) => {
                    self.value(&a.value, None);
                    self.err(
                        Diagnostic::error(
                            "C0205",
                            format!("`Task.{}` has no parameter `{}`", name.name, n.name),
                            n.span,
                        )
                        .with_note(if all {
                            "`Task.All(tasks)`, or `Task.All(inputs, f, max: n)`"
                        } else {
                            "`Task.Race(tasks)`"
                        }),
                    );
                }
                None => given.push(&a.value),
            }
        }
        let form = match (all, given.len(), max.is_some()) {
            (_, 1, false) => 1,
            (true, 2, _) => 2,
            _ => {
                for e in &given {
                    self.value(e, None);
                }
                if let Some(m) = max {
                    self.value(m, None);
                }
                let wanted = if all {
                    "a list of tasks, or a list of inputs and a function that starts a task for each (with `max:` to limit how many run at once)"
                } else {
                    "a list of tasks"
                };
                self.err(
                    Diagnostic::error(
                        "C0205",
                        format!("`Task.{}` takes {wanted}", name.name),
                        span,
                    )
                    .with_note(if all {
                        "as in `Task.All(tasks)` or `Task.All(names, n => Load(n), max: 5)`"
                    } else {
                        "as in `Task.Race([Ask(a), Ask(b)])`"
                    }),
                );
                return Ty::Unknown;
            }
        };
        let produced = if form == 1 {
            self.tasks_of(given[0], &name.name)
        } else {
            let inputs = self.value(given[0], None);
            let item = match &inputs {
                Ty::List(t) => (**t).clone(),
                t if t.is_vague() || *t == Ty::Never => Ty::Unknown,
                t => {
                    self.err(
                        Diagnostic::error(
                            "C0204",
                            format!("`Task.All` takes a list of inputs, found `{t}`"),
                            given[0].span,
                        )
                        .with_label("not a list"),
                    );
                    Ty::Unknown
                }
            };
            let want = Ty::Func(
                vec![item.clone()],
                Box::new(Ty::Task(Box::new(Ty::Unknown))),
                Caps::borrowed(),
            );
            let f = self.argument(given[1], &want, "Task.All");
            if let Some(m) = max {
                let t = self.value(m, Some(&Ty::Int));
                self.expect_expr(m, &t, &Ty::Int);
            }
            match &f {
                Ty::Func(ps, r, _) if ps.len() == 1 => {
                    self.expect_ty(given[1].span, &item, &ps[0]);
                    match &**r {
                        Ty::Task(t) => (**t).clone(),
                        t if t.is_vague() => Ty::Unknown,
                        t => {
                            self.err(
                                Diagnostic::error(
                                    "C0204",
                                    format!("`Task.All` needs a function that starts a task for each input; this one gives `{t}`"),
                                    given[1].span,
                                )
                                .with_label("doesn't start a task")
                                .with_note("pass an `async` function, or a lambda that calls one or awaits"),
                            );
                            Ty::Unknown
                        }
                    }
                }
                t if t.is_vague() => Ty::Unknown,
                t => {
                    self.err(
                        Diagnostic::error(
                            "C0204",
                            format!("`Task.All` needs a function of one input, found `{t}`"),
                            given[1].span,
                        )
                        .with_note("as in `Task.All(names, n => Load(n))`"),
                    );
                    Ty::Unknown
                }
            }
        };
        if produced.is_vague() {
            return Ty::Task(Box::new(Ty::Unknown));
        }
        if all && matches!(&produced, Ty::Result(ok, _) if **ok == Ty::Void) {
            self.err(
                Diagnostic::error(
                    "C0204",
                    format!("`Task.All` makes a list of what each task's `Ok` holds, and these hold nothing (`{produced}`)"),
                    span,
                )
                .with_note("await each on its own, or give the `Ok` a value"),
            );
            return Ty::Task(Box::new(Ty::Unknown));
        }
        Ty::Task(Box::new(if all { produced.all_of() } else { produced }))
    }

    /// The `T` of the `List<Task<T>>` that `Task.All` or `Task.Race` is given.
    fn tasks_of(&mut self, e: &Expr, which: &str) -> Ty {
        let t = self.value(e, None);
        match &t {
            Ty::List(inner) => {
                match &**inner {
                    Ty::Task(p) => (**p).clone(),
                    i if i.is_vague() || *i == Ty::Never => Ty::Unknown,
                    i => {
                        self.err(
                        Diagnostic::error(
                            "C0204",
                            format!("`Task.{which}` waits for a list of tasks, found a list of `{i}`"),
                            e.span,
                        )
                        .with_label("not tasks")
                        .with_note("a call to an `async` function without `await` starts a task"),
                    );
                        Ty::Unknown
                    }
                }
            }
            t if t.is_vague() || *t == Ty::Never => Ty::Unknown,
            t => {
                self.err(
                    Diagnostic::error(
                        "C0204",
                        format!("`Task.{which}` waits for a list of tasks, found `{t}`"),
                        e.span,
                    )
                    .with_label("not a list of tasks"),
                );
                Ty::Unknown
            }
        }
    }

    /// `Math`, unless the program has something of its own by that name.
    fn is_math(&self, base: &Expr) -> bool {
        matches!(&base.kind, ExprKind::Name(id)
            if id.name == "Math"
                && self.lookup_local("Math").is_none()
                && self.self_member("Math").is_none()
                && !self.def("Math").is_some())
    }

    fn math_unknown(&mut self, name: &Ident) -> Ty {
        let mut d = Diagnostic::error(
            "C0203",
            format!("`Math` has no member `{}`", name.name),
            name.span,
        )
        .with_label("not in the standard library");
        if let Some(s) = suggest(&name.name, stdlib::MATH.iter().copied()) {
            d = d.with_fix(
                format!("change it to `{s}`"),
                vec![Edit {
                    span: name.span,
                    replacement: s,
                }],
            );
        }
        self.err(d);
        Ty::Unknown
    }

    /// `Math.Sqrt(x)` and the rest (decision 0021). `Abs`, `Min` and `Max` work on any
    /// number type and give the same type back; the others are on `double`.
    fn math_call(&mut self, name: &Ident, args: &[Arg], expected: Option<&Ty>, span: Span) -> Ty {
        let (count, same_type) = match name.name.as_str() {
            "Sqrt" | "Floor" | "Ceil" | "Round" | "Log" | "Exp" => (1, false),
            "Pow" => (2, false),
            "Abs" => (1, true),
            "Min" | "Max" => (2, true),
            _ => {
                self.args_unknown(args);
                return self.math_unknown(name);
            }
        };
        if args.len() != count {
            self.err(Diagnostic::error(
                "C0205",
                format!(
                    "`Math.{}` takes {count} argument{}, found {}",
                    name.name,
                    if count == 1 { "" } else { "s" },
                    args.len()
                ),
                span,
            ));
            self.args_unknown(args);
            return if same_type { Ty::Unknown } else { Ty::Double };
        }
        if !same_type {
            for a in args {
                let t = self.value(&a.value, Some(&Ty::Double));
                self.expect_expr(&a.value, &t, &Ty::Double);
            }
            return Ty::Double;
        }
        // The number type comes from what's wanted, else from the arguments.
        let hint = expected.filter(|t| t.is_numeric()).cloned();
        let (first, rest) = if args.len() == 2 {
            let (l, r) = self.operands(&args[0].value, &args[1].value, hint.as_ref());
            (l, Some(r))
        } else {
            (self.value(&args[0].value, hint.as_ref()), None)
        };
        if !first.is_numeric() && !first.is_vague() {
            self.err(
                Diagnostic::error(
                    "C0204",
                    format!("`Math.{}` needs a number, found `{first}`", name.name),
                    args[0].value.span,
                )
                .with_label(format!("this is `{first}`")),
            );
            return Ty::Unknown;
        }
        if let Some(r) = rest {
            self.expect_ty(args[1].value.span, &r, &first);
        }
        first
    }

    /// A `Main` function in a file that also has top-level statements other than `let`s
    /// isn't the entry point: the statements are.
    fn main_beside_statements(&mut self, file: &File) {
        let statement = file.decls.iter().find_map(|d| match d {
            TopDecl::Stmt(s) if !matches!(s.kind, StmtKind::Let { .. }) => Some(s.span),
            _ => None,
        });
        // A statement that mentions `Main` calls it itself.
        let mut mentioned = std::collections::HashSet::new();
        for d in &file.decls {
            if let TopDecl::Stmt(s) = d {
                match &s.kind {
                    StmtKind::Let { init: Some(e), .. } | StmtKind::Expr { expr: e, .. } => {
                        crate::syntax::walk::names(e, &mut mentioned)
                    }
                    _ => {}
                }
            }
        }
        // Only this file's own `Main`: one its namespace has from another file never runs.
        let here = Span::at(self.base).file();
        let main = self
            .func("Main")
            .map(|f| f.span)
            .filter(|s| s.file() == here);
        if let (Some(_), Some(main), false) = (statement, main, mentioned.contains("Main")) {
            self.diags.push(
                Diagnostic::warning(
                    "C0235",
                    "`Main` isn't called: this file's top-level statements are the program",
                    main,
                )
                .with_label("never runs")
                .with_note("call `Main()` yourself after them, or move the statements into it"),
            );
        }
    }

    /// Whether values of `t` can be keys of a `Map` or elements of a `Set`: types compared
    /// by value. Each type is looked into once, in `seen`: a record of sixty fields of its own
    /// type was looked into millions of times, and held the compiler for minutes.
    fn hashable(&self, t: &Ty, seen: &mut Looked) -> bool {
        match t {
            Ty::Tuple(ts) => ts.iter().all(|t| self.hashable(t, seen)),
            Ty::Option(a) => self.hashable(a, seen),
            Ty::Result(a, b) => self.hashable(a, seen) && self.hashable(b, seen),
            Ty::Named(n, args) => match self.def(n) {
                Some(_) if seen.stops_at(t) => true,
                Some(def) if matches!(def.kind, DefKind::Record | DefKind::Enum) => {
                    let subst = self.type_subst(n, args);
                    let fields = def.fields.iter().map(|f| &f.ty);
                    let in_cases = def
                        .cases
                        .iter()
                        .flat_map(|c| c.fields.iter().flatten().map(|f| &f.ty));
                    fields
                        .chain(in_cases)
                        .all(|ft| self.hashable(&ft.subst(&subst), seen))
                }
                Some(_) => false,
                None => true,
            },
            Ty::List(_)
            | Ty::Map(..)
            | Ty::Set(_)
            | Ty::Deque(_)
            | Ty::Buffer(_)
            | Ty::Func(..)
            | Ty::Task(_)
            | Ty::Stream(_) => false,
            Ty::Param(p) => self.has_bound(p, "Hashable"),
            // An interface by itself says nothing of how its values compare.
            Ty::Opaque(n, _) if ["Comparable", "Equatable", "From"].contains(&n.as_str()) => false,
            _ => true,
        }
    }

    /// Whether `k` can be a key, asked on the way through `seen`, which its cost counts in.
    fn keyed(&self, k: &Ty, seen: &mut Looked) -> bool {
        let mut inside = Looked::within(seen.left);
        let can = self.hashable(k, &mut inside);
        seen.left = inside.left;
        can
    }

    /// Reports a `Buffer` of `elem`, which isn't a number.
    fn check_buffer_of(&mut self, elem: &Ty, span: Span) {
        self.check_keys(&Ty::Buffer(Box::new(elem.clone())), span);
    }

    /// Reports a type that no value can have: a `Map` or `Set` whose key can't be hashed,
    /// or a `Buffer` of something that isn't a number, in `t` or in a field of a generic
    /// type in it (`Frame<bool>`, where `Frame<T>` holds a `Buffer<T>`).
    fn check_keys(&mut self, t: &Ty, span: Span) {
        // The same type is asked about wherever it is written, and four records of 313 bytes,
        // each with fields of itself of more, took 23 seconds (the review of the fixes to
        // Phase 5's security audit).
        let open = t.has_param();
        if self.keys_checked.contains(t) || self.open_keys_checked.contains(t) {
            return;
        }
        let mut seen = Looked::within(self.types_to_look_into);
        let found = self.impossible(t, &mut seen);
        self.types_to_look_into = seen.left;
        if found.is_none() && seen.left == 0 {
            if !self.diags.iter().any(|d| d.code == "C0118") {
                self.err(
                    Diagnostic::error(
                        "C0118",
                        "the types of this file hold too many others to check",
                        span,
                    )
                    .with_label(format!(
                        "looking into the fields of the types up to here met more than {MAX_FILE_TYPE_PARTS} parts"
                    ))
                    .with_note("a generic type with fields of itself, each of a larger type, holds types without end"),
                );
            }
            return;
        }
        if found.is_none() {
            if open {
                self.open_keys_checked.insert(t.clone());
            } else {
                self.keys_checked.insert(t.clone());
            }
        }
        if let Some((key, what, label, note)) = found {
            // `Set<K>` in generic code: what is wrong is only that nothing says what `K` is.
            if let Some((key, place)) = key {
                let scope = self.ctx.generics.clone();
                let missing = scope
                    .iter()
                    .find(|p| key.names_param(p) && !self.has_bound(p, "Hashable"));
                let given: Vec<(String, Ty)> = scope.iter().map(|p| (p.clone(), Ty::Int)).collect();
                if let Some(p) = missing {
                    if self.keyed(&key.subst(&given), &mut Looked::default()) {
                        self.ask_bound(p, "Hashable", place, span);
                        return;
                    }
                }
            }
            self.err(
                Diagnostic::error("C0229", what, span)
                    .with_label(label)
                    .with_note(note),
            );
        }
    }

    /// What is wrong with `t`: the key that can't be one and where, the words, their label and
    /// their note. `seen` stops at a type that contains itself. A field's `T` is checked where
    /// the type is given one.
    fn impossible(&self, t: &Ty, seen: &mut Looked) -> Option<Impossible> {
        match t {
            Ty::Buffer(e) => {
                let later = e.has_unknown() || matches!(**e, Ty::Param(_));
                return (!stdlib::buffer_element(e) && !later).then(|| {
                    (
                        None,
                        format!("a `Buffer` holds numbers, not `{e}`"),
                        "needs `byte`, `int`, `long`, `float` or `double`",
                        "use a `List` for anything else, which starts empty and grows: `let names: List<string> = [];`",
                    )
                });
            }
            Ty::Map(k, _) | Ty::Set(k) if !self.keyed(k, seen) => {
                let (what, place) = if matches!(t, Ty::Map(..)) {
                    ("a key of a `Map`", "a key of a `Map`")
                } else {
                    ("in a `Set`", "a `Set`")
                };
                return Some((
                    Some(((**k).clone(), place)),
                    format!("`{k}` can't be {what}"),
                    "needs a type compared by value",
                    KEYS,
                ));
            }
            _ => {}
        }
        if let Some(found) = t.parts().into_iter().find_map(|p| self.impossible(p, seen)) {
            return Some(found);
        }
        let Ty::Named(name, args) = t else {
            return None;
        };
        // A type that isn't generic is checked where it is declared.
        if args.is_empty() || seen.stops_at(t) {
            return None;
        }
        let def = self.def(name)?;
        let subst = self.type_subst(name, args);
        let in_cases = def
            .cases
            .iter()
            .flat_map(|c| c.fields.iter().flatten().map(|f| &f.ty));
        def.fields
            .iter()
            .map(|f| &f.ty)
            .chain(in_cases)
            .find_map(|ft| {
                // One with no `T` in it is checked where it is declared. Never by whether it
                // changed: the code that names the type may call its own parameter `T` too.
                let open = ft.has_param();
                open.then(|| self.impossible(&ft.subst(&subst), seen))?
            })
    }

    /// The types a function's signature is written with, each reported where it is written.
    fn check_signature(&mut self, f: &FnDecl, sig: &FnSig) {
        for (p, written) in sig.params.iter().zip(&f.params) {
            let at = written.ty.as_ref().map_or(written.span, |t| t.span);
            self.check_keys(&p.ty, at);
        }
        self.check_keys(&sig.ret, f.ret.span);
    }

    /// The full name of what `name`, written in this file, means: itself in a program of
    /// one file, and for a name that is already full (decision 0039).
    fn full(&self, name: &str) -> String {
        match self.names {
            Some(names) => names.full(name, Span::at(self.base)).to_string(),
            None => name.to_string(),
        }
    }

    /// A type, by its full name or by the name this file calls it.
    fn def(&self, name: &str) -> Option<&std::sync::Arc<TypeDef>> {
        let def = self.syms.types.get(name).or_else(|| {
            let names = self.names?;
            self.syms.types.get(names.full(name, Span::at(self.base)))
        })?;
        // A standard namespace's type is seen only where its namespace is opened.
        if std_ns::is_std(def.span) && !self.opened_std.contains(&def.span.file()) {
            return None;
        }
        Some(def)
    }

    /// A constant of the project, by its full name or by the name this file calls it.
    fn constant(&self, name: &str) -> Option<&ConstSig> {
        self.syms.consts.get(name).or_else(|| {
            let names = self.names?;
            self.syms.consts.get(names.full(name, Span::at(self.base)))
        })
    }

    /// A top-level statement of a file that isn't the entry file and isn't a test file
    /// (decision 0039). Nothing here runs: a `let` of one name is a constant, which the
    /// compiler works out, and anything else is an error.
    fn outside_entry(&mut self, s: &Stmt) {
        let note = "only `src/main.crn` runs when the program starts; a top-level `let` in any other file is a constant, which the compiler works out";
        let Some((id, _)) = crate::project::constant_name(s) else {
            let d = match &s.kind {
                StmtKind::Let { mutable: true, .. } => Diagnostic::error(
                    "C0241",
                    "a `var` belongs in the entry file or in a function",
                    s.span,
                )
                .with_label("no other file has state of its own"),
                StmtKind::Let { .. } => {
                    Diagnostic::error("C0241", "a constant is a `let` of one name", s.span)
                        .with_label("this one would have to run")
                }
                _ => Diagnostic::error("C0241", "only the entry file runs code", s.span)
                    .with_label("this would never run"),
            };
            self.err(d.with_note(note));
            // Checked all the same, so what it declares isn't an unknown name below.
            self.stmt(s);
            return;
        };
        let StmtKind::Let { ty, init, .. } = &s.kind else {
            return;
        };
        let short = crate::project::short(&id.name).to_string();
        // Declared twice: the first one is the constant, and it was said of the second.
        let Some(sig) = self
            .syms
            .consts
            .get(&id.name)
            .filter(|c| c.span == id.span)
            .cloned()
        else {
            if let Some(e) = init {
                self.value(e, None);
            }
            return;
        };
        let before = self.diags.len();
        // What a constant can be: the values the compiler can write into the program.
        let simple = matches!(
            sig.ty,
            Ty::Int | Ty::Long | Ty::Byte | Ty::Float | Ty::Double | Ty::Bool | Ty::Str
        );
        if let (false, false, Some(written)) = (simple, sig.ty.is_vague(), ty) {
            self.err(
                Diagnostic::error(
                    "C0241",
                    format!(
                        "a constant is a number, a string or a `bool`, not `{}`",
                        sig.ty
                    ),
                    written.span,
                )
                .with_label("made when the program runs")
                .with_note("a value like this is made by a function: `Type Name() => ...;`"),
            );
        }
        let Some(e) = init else {
            self.err(
                Diagnostic::error(
                    "C0241",
                    format!("the constant `{short}` has no value"),
                    s.span,
                )
                .with_label("nothing outside the entry file can give it one later")
                .with_note(note),
            );
            return;
        };
        let expected = (!sig.ty.is_vague()).then_some(&sig.ty);
        let found = self.value(e, expected);
        if let Some(want) = expected {
            self.expect_expr(e, &found, want);
        }
        // With an error in it already, what is wrong with it has been said.
        if self.diags.len() > before {
            return;
        }
        if let Some((at, why)) = self.not_constant(e) {
            self.err(
                Diagnostic::error(
                    "C0241",
                    format!("the compiler can't work out the constant `{short}`"),
                    at,
                )
                .with_label(why)
                .with_note("a constant is a literal, or operators and number conversions on literals and other constants; a value that has to be computed belongs in a function, or in `src/main.crn`"),
            );
        }
    }

    /// The first part of a constant's value that the compiler can't work out, and why.
    /// Read after the value is checked, so each part's type is known.
    fn not_constant(&self, e: &Expr) -> Option<(Span, String)> {
        // `long(Max)`: a conversion between number types is worked out like an operator.
        if let Some((_, converted)) = consts::conversion(e) {
            return self.not_constant(converted);
        }
        // Turned into text when the program runs: the digits of a `double` are the host's.
        let text = |c: &Self, part: &Expr| match c.types.of(part) {
            t @ (Ty::Float | Ty::Double) => Some((
                part.span,
                format!("a `{t}` is turned into text when the program runs"),
            )),
            _ => None,
        };
        match &e.kind {
            ExprKind::Lit(Lit::Str(segments)) => segments.iter().find_map(|s| match s {
                StrSegment::Expr {
                    format: Some(_),
                    expr,
                } => Some((
                    expr.span,
                    "a format is applied when the program runs".to_string(),
                )),
                StrSegment::Expr { expr, .. } => {
                    self.not_constant(expr).or_else(|| text(self, expr))
                }
                StrSegment::Half(_) => Some((
                    e.span,
                    "half a character (`\\u{d800}` to `\\u{dfff}`) is put together when the program runs".to_string(),
                )),
                StrSegment::Text(_) => None,
            }),
            ExprKind::Lit(Lit::Unit) => Some((e.span, "not a number, a string or a `bool`".into())),
            ExprKind::Lit(_) => None,
            ExprKind::Name(id) => {
                let constant =
                    self.lookup_local(&id.name).is_none() && self.constant(&id.name).is_some();
                (!constant).then(|| (e.span, format!("`{}` isn't a constant", id.name)))
            }
            ExprKind::Field { base, name } => {
                let known = (self.is_math(base) && matches!(name.name.as_str(), "PI" | "E"))
                    || self
                        .written_in_full(e)
                        .is_some_and(|full| self.syms.consts.contains_key(&full));
                (!known).then(|| (e.span, "not a constant".to_string()))
            }
            ExprKind::Unary { expr, .. } => self.not_constant(expr),
            ExprKind::Binary { op, lhs, rhs } if *op != BinOp::Coalesce => {
                let joined = *op == BinOp::Add && self.types.of(e) == Ty::Str;
                self.not_constant(lhs)
                    .or_else(|| self.not_constant(rhs))
                    .or_else(|| joined.then(|| text(self, lhs).or_else(|| text(self, rhs)))?)
            }
            ExprKind::Call { .. } => Some((e.span, "a call runs code".to_string())),
            _ => Some((
                e.span,
                "not a literal, an operator or another constant".to_string(),
            )),
        }
    }

    /// A declaration of the project written in full, `Acme.Orders.Find`: its full name, if
    /// `e` is such a chain of names and nothing this file can see has the first of them.
    fn written_in_full(&self, e: &Expr) -> Option<String> {
        let full = self.chain(e)?;
        (self.syms.funcs.contains_key(&full)
            || self.syms.types.contains_key(&full)
            || self.syms.consts.contains_key(&full))
        .then_some(full)
    }

    /// A call of something by its full name, `Acme.Orders.Find(3)`, with type arguments
    /// (`Acme.Orders.Same<int>(3)`) or without. `None` where `callee` is no such name.
    fn call_in_full(
        &mut self,
        callee: &Expr,
        name: &Ident,
        types: Option<&[Ty]>,
        args: &[Arg],
        expected: Option<&Ty>,
        span: Span,
    ) -> Option<Ty> {
        if let Some(full) = self.written_in_full(callee) {
            if let Some(c) = self.syms.consts.get(&full) {
                let t = c.ty.clone();
                return Some(self.call_value(t, args, &name.name, span));
            }
            let named = match self.syms.funcs.contains_key(&full) {
                true => Named::Func(full.clone()),
                false => Named::Type(full.clone()),
            };
            self.locals.names.push((name.span, named));
            return Some(match self.syms.funcs.get(&full).cloned() {
                Some(sig) => self.call_sig(&sig, &[], types, args, &name.name, span),
                None => {
                    let types = types.map(<[Ty]>::to_vec);
                    self.construct(&full, types, args, expected, span, name.span)
                }
            });
        }
        if self.kept_in_full(callee) {
            self.args_unknown(args);
            return Some(Ty::Unknown);
        }
        // `Std.Ai.LlmUsed(1, 2L, None)`: one of the library's made by its full name, which is
        // the only one it has beside a type of the program's own.
        let (ns, full) = self.std_in_full(callee)?;
        self.locals
            .names
            .push((name.span, Named::Type(full.clone())));
        if !self.opened_std.contains(&ns.file) {
            self.needs_using(ns, &full, callee.span);
            self.args_unknown(args);
            return Some(Ty::Unknown);
        }
        let types = types.map(<[Ty]>::to_vec);
        Some(self.construct(&full, types, args, expected, span, name.span))
    }

    /// Reports a declaration written in full that exists and is kept from this file: a
    /// `private` one, or the entry file's. True if it was one.
    fn kept_in_full(&mut self, e: &Expr) -> bool {
        let Some(full) = self.chain(e) else {
            return false;
        };
        let Some(unseen) = self.names.and_then(|n| n.unseen(&full, e.span)) else {
            return false;
        };
        self.err(symbols::out_of_reach(&full, unseen, e.span));
        true
    }

    /// `e` as a dotted name, `Acme.Orders.Find`, if it is a chain of names and nothing
    /// this file can see has the first of them.
    fn chain(&self, e: &Expr) -> Option<String> {
        self.names?;
        let mut parts = Vec::new();
        let mut at = e;
        loop {
            match &at.kind {
                ExprKind::Field { base, name } => {
                    parts.push(name.name.as_str());
                    at = base;
                }
                ExprKind::Name(id) => {
                    let taken = self.lookup_local(&id.name).is_some()
                        || self.self_member(&id.name).is_some()
                        || self.def(&id.name).is_some()
                        || self.func(&id.name).is_some()
                        || self.constant(&id.name).is_some();
                    if taken {
                        return None;
                    }
                    parts.push(id.name.as_str());
                    break;
                }
                _ => return None,
            }
        }
        parts.reverse();
        let written = parts.join(".");
        // A file's own `private` declaration written in full means that one.
        Some(match self.names {
            Some(names) => names.full(&written, e.span).to_string(),
            None => written,
        })
    }

    /// A standard namespace's type named by a file that hasn't opened it: the line to
    /// add is the certain fix (decisions 0077 and 0081).
    fn needs_using(&mut self, ns: &std_ns::Namespace, name: &str, span: Span) {
        let d = Diagnostic::error("C0202", format!("unknown name `{name}`"), span);
        let types = Arc::clone(&self.type_names);
        self.err(std_ns::not_opened(
            d,
            ns,
            name,
            Span::at(self.base),
            types.keys(),
        ));
    }

    /// `Std.Json.Json`, a standard namespace's type written in full: the name it means,
    /// and the namespace, if `e` is such a chain. A namespace's declarations are its own
    /// whether a file opens it or not, so this answers either way and the caller says
    /// what to do about a file that hasn't opened it (decision 0081).
    pub(super) fn std_in_full(&self, e: &Expr) -> Option<(&'static std_ns::Namespace, String)> {
        let (base, name) = match &e.kind {
            ExprKind::Field { base, name } => (base, &name.name),
            _ => return None,
        };
        // Its namespace, `Std.Json`, written as two names and nothing shadowing `Std`.
        let path = match &base.kind {
            ExprKind::Field { base, name } => match &base.kind {
                ExprKind::Name(id) if id.name == "Std" && !self.shadowed("Std") => {
                    format!("Std.{}", name.name)
                }
                _ => return None,
            },
            _ => return None,
        };
        let ns = std_ns::NAMESPACES.iter().find(|ns| ns.path == path)?;
        let known = |name: &str| self.type_names.contains_key(name);
        Some((ns, std_ns::in_full(&path, name, known)?))
    }

    /// Whether this file has a name of its own that hides a standard one.
    fn shadowed(&self, name: &str) -> bool {
        self.lookup_local(name).is_some()
            || self.self_member(name).is_some()
            || self.def(name).is_some()
            || self.func(name).is_some()
            || self.constant(name).is_some()
    }

    /// A member written `private` belongs to the file it is declared in (decision 0039):
    /// reports a use of type `tn`'s member `name` from another file.
    fn reach(&mut self, tn: &str, name: &str, span: Span) {
        let Some(def) = self.def(tn) else { return };
        // An opaque type's fields, cases and constructor, from another file.
        if let Some(path) = self.walled(tn) {
            let inside = name == symbols::PRIVATE_CTOR
                || def.field(name).is_some()
                || def.case(name).is_some();
            if inside {
                let owner = crate::project::short(&def.name).to_string();
                let d = match name {
                    symbols::PRIVATE_CTOR => opaque_error(
                        &owner,
                        format!("`{owner}` is opaque: only {path} can make one"),
                        "its constructor doesn't exist here",
                        span,
                    ),
                    _ if def.case(name).is_some() => opaque_error(
                        &owner,
                        format!("`{owner}` is opaque: its cases can be named only in {path}"),
                        "not a name outside its file",
                        span,
                    ),
                    _ => opaque_error(
                        &owner,
                        format!("`{owner}` is opaque: `{name}` can be used only in {path}"),
                        "its fields don't exist here",
                        span,
                    ),
                };
                let d = self.with_ways(tn, d);
                if !self
                    .diags
                    .iter()
                    .any(|e| e.code == d.code && e.span == span)
                {
                    self.err(d);
                }
                return;
            }
        }
        let Some(def) = self.def(tn) else { return };
        if let Some(d) = two_mean_it(def, crate::project::short(tn), name, span) {
            self.err_once(d);
            return;
        }
        if let Some(&at) = def.private_members.get(name) {
            let owner = crate::project::short(&def.name).to_string();
            let hides = def.own.contains(name);
            self.private_member(at, &owner, name, span, hides);
        }
    }

    /// The error `d`, that `def` has no member `name`, where a package has added one in a
    /// namespace that this file could open: with the `using` that would.
    fn unopened(&self, def: &TypeDef, name: &Ident, d: &Diagnostic) -> Option<Diagnostic> {
        let all: Vec<&String> = def.apart.elsewhere.get(&name.name)?.iter().collect();
        let names = self.names?;
        let otherwise = "the one whose you mean";
        Some(names.open_one_of(d.clone(), &all, &name.name, otherwise, name.span))
    }

    /// The same for what an `extend` block added to `base`, a type the program didn't
    /// declare: `extend int { private int Twice() => this * 2; }`.
    fn reach_added(&mut self, base: &Ty, name: &Ident) {
        let Some(def) = self.syms.ext(base) else {
            return;
        };
        if let Some(d) = two_mean_it(def, &base.to_string(), &name.name, name.span) {
            self.err_once(d);
            return;
        }
        if let Some(&at) = def.private_members.get(&name.name) {
            let hides = def.own.contains(&name.name);
            self.private_member(at, &base.to_string(), &name.name, name.span, hides);
        }
    }

    /// And for a static one, on the type named before the dot: `int.Zero()`.
    fn reach_added_static(&mut self, base: &Expr, name: &Ident) {
        let ExprKind::Name(id) = &base.kind else {
            return;
        };
        let Some((_, def)) = self.syms.ext_named(&id.name) else {
            return;
        };
        if let Some(d) = two_mean_it(def, &id.name, &name.name, name.span) {
            self.err_once(d);
            return;
        }
        if let Some(&at) = def.private_members.get(&name.name) {
            let hides = def.own.contains(&name.name);
            self.private_member(at, &id.name, &name.name, name.span, hides);
        }
    }

    /// Reports a use, from another file, of `owner`'s member `name`, which is `private` and
    /// declared at `at`. `hides` says that the type has one by that name without it.
    fn private_member(&mut self, at: Span, owner: &str, name: &str, span: Span, hides: bool) {
        if at.file() == Span::at(self.base).file()
            || (std_ns::is_std(at) && std_ns::is_std(Span::at(self.base)))
        {
            return;
        }
        let what = match name {
            symbols::PRIVATE_CTOR => format!("{owner}'s constructor"),
            name => format!("{owner}.{name}"),
        };
        // Another package's, which isn't `public`.
        if let Some(names) = self.names.filter(|_| !std_ns::is_std(at)) {
            let theirs = names.package(at);
            if theirs != names.package(Span::at(self.base)) {
                let d = symbols::not_public(&what, names.package_name(theirs), span);
                self.err_once(d);
                return;
            }
        }
        // The standard library's files are files like any other (decision 0077).
        let path = match (std_ns::of_span(at), self.names) {
            (Some(ns), _) => format!("the standard library's `{}`", ns.path),
            (None, Some(names)) => names.path(at).to_string(),
            (None, None) => return,
        };
        let mut d = symbols::private_to(&what, &path, span);
        if hides {
            d = d.with_note(format!(
                "it is used in place of the library's `{name}`, in every file: give it a name of its own there, and this is the library's again"
            ));
        }
        self.err_once(d);
    }

    /// Says `d`, unless one of its code was said of its place: an assignment reads its target
    /// twice.
    fn err_once(&mut self, d: Diagnostic) {
        if !(self.diags.iter()).any(|e| e.code == d.code && e.span == d.span) {
            self.err(d);
        }
    }

    /// If `tn` is an opaque type declared in another file of the project: that file's
    /// path. There, what the type is made of doesn't exist (decision 0040).
    fn walled(&self, tn: &str) -> Option<String> {
        let def = self.def(tn)?;
        if !def.opaque || def.span.file() == Span::at(self.base).file() {
            return None;
        }
        // The standard library's files are one piece of work, and see into each other's
        // types: `Std.Env` makes a `Secret`, and `Std.Http` sends one (decision 0100).
        if std_ns::is_std(def.span) && std_ns::is_std(Span::at(self.base)) {
            return None;
        }
        // One of the standard library's, whose files are files like any other (decision
        // 0077): a program of one file is outside them too.
        if let Some(ns) = std_ns::of_span(def.span) {
            return Some(format!("the standard library's `{}`", ns.path));
        }
        Some(self.names?.path(def.span).to_string())
    }

    /// Adds to an opaque type's error the ways this file has of getting one (decision
    /// 0040): the type's static methods and the functions this file can name that return
    /// it, plain or inside an `Option` or a `Result`.
    fn with_ways(&self, tn: &str, d: Diagnostic) -> Diagnostic {
        let Some(def) = self.def(tn) else {
            return d;
        };
        fn gives(t: &Ty, tn: &str) -> bool {
            match t {
                Ty::Named(n, _) => n == tn,
                Ty::Option(a) | Ty::Task(a) => gives(a, tn),
                Ty::Result(a, _) => gives(a, tn),
                _ => false,
            }
        }
        let here = Span::at(self.base);
        let owner = crate::project::short(&def.name);
        let mut ways: Vec<String> = def
            .methods
            .iter()
            .filter(|m| m.is_static && gives(&m.ret, &def.name))
            .filter(|m| {
                def.private_members
                    .get(&m.name)
                    .is_none_or(|at| at.file() == here.file())
            })
            .map(|m| format!("`{owner}.{}`", m.name))
            .collect();
        let mut funcs: Vec<&str> = match self.names {
            Some(names) => names
                .visible(here)
                .filter(|short| {
                    self.syms
                        .funcs
                        .get(names.full(short, here))
                        .is_some_and(|f| gives(&f.ret, &def.name))
                })
                .collect(),
            None => Vec::new(),
        };
        funcs.sort_unstable();
        ways.extend(funcs.into_iter().map(|f| format!("`{f}`")));
        ways.truncate(6);
        match ways.is_empty() {
            true => d,
            false => d.with_note(format!("here, these return one: {}", ways.join(", "))),
        }
    }

    /// A top-level function, by its full name or by the name this file calls it.
    fn func(&self, name: &str) -> Option<&FnSig> {
        let found = self.syms.funcs.get(name).or_else(|| {
            let names = self.names?;
            self.syms.funcs.get(names.full(name, Span::at(self.base)))
        })?;
        // A standard namespace's own functions, the bindings its types are written over,
        // are its own: a program that opens the namespace gets its types, not these.
        if std_ns::is_std(found.span) && !std_ns::is_std(Span::at(self.base)) {
            return None;
        }
        Some(found)
    }

    fn push(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop(&mut self) {
        self.scopes.pop();
    }

    /// A local declared at `span`, recorded for editors. `visible_to` is where its scope
    /// ends when that's known here (a function's body); otherwise it's the block being
    /// checked, or the whole file at the top level.
    fn declare(
        &mut self,
        name: &str,
        span: Span,
        ty: Ty,
        kind: LocalKind,
        visible_to: Option<u32>,
    ) -> Local {
        // A name for a value that never arrives (`let (a, b) = (panic("x"), 2);`): what
        // reads it never runs, so it is let pass like any value nothing says the type of.
        let ty = if ty == Ty::Never { Ty::Unknown } else { ty };
        if name != "_" && !span.is_empty() {
            self.locals.defs.push(LocalDef {
                name: name.to_string(),
                span,
                ty: ty.clone(),
                kind: match kind {
                    LocalKind::Let(_) => "let",
                    LocalKind::Var => "var",
                    LocalKind::Param => "parameter",
                    LocalKind::Binding => "binding",
                    LocalKind::Fn(_) => "function",
                },
                visible_to: visible_to
                    .or(self.block_ends.last().copied())
                    .unwrap_or(u32::MAX),
            });
        }
        Local {
            ty,
            kind,
            def: span,
        }
    }

    fn bind(&mut self, name: &str, local: Local) {
        if name == "_" {
            return;
        }
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), local);
        }
    }

    /// A local, parameter or top-level `let`. Inside a method, the type's own fields,
    /// properties and methods come before top-level `let`s.
    fn lookup_local(&self, name: &str) -> Option<&Local> {
        if let Some(l) = self.scopes.iter().rev().find_map(|s| s.get(name)) {
            return Some(l);
        }
        if self.ctx.self_def.is_some() && self.self_member(name).is_some() {
            return None;
        }
        self.globals.get(name)
    }

    fn with_ctx<T>(&mut self, ctx: FnCtx, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved_ctx = std::mem::replace(&mut self.ctx, ctx);
        let saved_scopes = std::mem::take(&mut self.scopes);
        let saved_keys = std::mem::take(&mut self.open_keys_checked);
        let out = f(self);
        self.ctx = saved_ctx;
        self.scopes = saved_scopes;
        self.open_keys_checked = saved_keys;
        out
    }

    /// Checks `e` as a value (a `let` initialiser, an argument, an operand...).
    fn value(&mut self, e: &Expr, expected: Option<&Ty>) -> Ty {
        let misplaced = self.statement_only(e);
        let saved = std::mem::replace(&mut self.value_ctx, true);
        let t = self.expr(e, expected);
        self.value_ctx = saved;
        // Its `void` would only add a second error about the same mistake.
        if misplaced {
            Ty::Unknown
        } else {
            t
        }
    }

    /// Generic substitution for a value of a declared generic type.
    fn type_subst(&self, name: &str, args: &[Ty]) -> Vec<(String, Ty)> {
        match self.def(name) {
            Some(def) => def
                .generics
                .iter()
                .cloned()
                .zip(args.iter().cloned().chain(std::iter::repeat(Ty::Unknown)))
                .collect(),
            None => Vec::new(),
        }
    }

    /// Can a value of type `found` be used where `expected` is wanted?
    fn assignable(&self, found: &Ty, expected: &Ty) -> bool {
        self.assignable_as(found, expected, CapsRule::Outermost)
    }

    /// `assignable`, saying how far what a function uses is looked at (chapter 3): one
    /// function passed or assigned may use fewer capabilities than are allowed, and inside
    /// any other type (a type argument, a function's own parameters and result) the two
    /// must say the same.
    fn assignable_as(&self, found: &Ty, expected: &Ty, rule: CapsRule) -> bool {
        let inner = match rule {
            CapsRule::Ignored => CapsRule::Ignored,
            _ => CapsRule::Exact,
        };
        // A range is the one library type whose shape is fully known: it fits where a range
        // is wanted, or something not known yet, and nowhere else (`let s: string = 1..3;`).
        if matches!(found, Ty::Opaque(n, _) if n == "Range")
            && !expected.is_vague()
            && !matches!(expected, Ty::Param(_))
        {
            return false;
        }
        if found.is_vague() || expected.is_vague() || *found == Ty::Never {
            return true;
        }
        match (found, expected) {
            (Ty::TypeName(_), _) => false,
            (Ty::Param(a), Ty::Param(b)) => a == b,
            (Ty::Option(a), Ty::Option(b))
            | (Ty::List(a), Ty::List(b))
            | (Ty::Set(a), Ty::Set(b))
            | (Ty::Deque(a), Ty::Deque(b))
            | (Ty::Buffer(a), Ty::Buffer(b))
            | (Ty::Task(a), Ty::Task(b))
            | (Ty::Stream(a), Ty::Stream(b)) => self.assignable_as(a, b, inner),
            (Ty::Result(a, e), Ty::Result(b, f)) | (Ty::Map(a, e), Ty::Map(b, f)) => {
                self.assignable_as(a, b, inner) && self.assignable_as(e, f, inner)
            }
            (Ty::Tuple(a), Ty::Tuple(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .zip(b)
                        .all(|(x, y)| self.assignable_as(x, y, inner))
            }
            (Ty::Func(pa, ra, ca), Ty::Func(pb, rb, cb)) => {
                pa.len() == pb.len()
                    && pa
                        .iter()
                        .zip(pb)
                        .all(|(x, y)| self.assignable_as(y, x, inner))
                    && self.assignable_as(ra, rb, inner)
                    && match rule {
                        CapsRule::Ignored => true,
                        CapsRule::Outermost => ca.within(cb, &self.syms.capabilities),
                        CapsRule::Exact => ca.same(cb),
                    }
            }
            (Ty::Named(n, a), Ty::Named(m, b)) => {
                if n == m {
                    return a
                        .iter()
                        .zip(b)
                        .all(|(x, y)| self.assignable_as(x, y, inner));
                }
                self.implements_as(found, m, b)
            }
            _ => found == expected,
        }
    }

    /// Does the type `t` implement the interface `iface` with these type arguments?
    /// `ByLength : Scorer<string>` is a `Scorer<string>`, not a `Scorer<int>`.
    fn implements_as(&self, t: &Ty, iface: &str, want: &[Ty]) -> bool {
        let Ty::Named(n, targs) = t else { return false };
        let Some(def) = self.def(n) else { return false };
        let subst = self.type_subst(n, targs);
        def.implements.iter().any(|i| match i {
            Ty::Named(m, have) if m == iface => have.iter().zip(want).all(|(h, w)| {
                let h = h.subst(&subst);
                w.is_vague() || matches!(w, Ty::Param(_)) || h.is_vague() || h == *w
            }),
            Ty::Opaque(m, _) => m == iface,
            _ => false,
        })
    }

    /// Reports `found` where `expected` was wanted, with a fix when an obvious one exists.
    fn mismatch(&mut self, expr: Option<&Expr>, span: Span, found: &Ty, expected: &Ty) {
        // The types agree but for what the function uses: say that, not "expected `Func<int>`,
        // found `Func<int> uses Net`".
        if self.assignable_as(found, expected, CapsRule::Ignored) {
            if let Some(mut d) = self.uses_too_much(found, expected) {
                d.span = span;
                self.err(d);
            }
            return;
        }
        // `_` means nothing to the reader: the unknown parts (from the standard library,
        // which has no signatures yet) take the expected type's parts, which they match.
        let shown = found.fill_unknown(expected).describe();
        let mut d = Diagnostic::error(
            "C0204",
            format!("expected `{expected}`, found {shown}"),
            span,
        )
        .with_label(format!("this is {shown}"));
        match (found, expected) {
            (Ty::Task(inner), _) if self.assignable(inner, expected) => {
                d.code = "C0217";
                d.message = format!("this is an async call; `await` it to get the `{inner}`");
                d = d.with_fix(
                    "add `await`",
                    vec![Edit {
                        span: Span::at(span.start),
                        replacement: "await ".into(),
                    }],
                );
            }
            (_, Ty::Result(ok, error)) if self.wrapped(expr, found, ok, error).is_some() => {
                let cases = self.wrapped(expr, found, ok, error).unwrap_or_default();
                for case in cases {
                    d = d.with_fix(
                        format!("wrap it in `{case}(...)`"),
                        around(span, &format!("{case}("), ")"),
                    );
                }
            }
            (_, Ty::Option(inner)) if self.assignable(found, inner) => {
                d = d.with_certain_fix(
                    "wrap it in `Some(...)`",
                    vec![
                        Edit {
                            span: Span::at(span.start),
                            replacement: "Some(".into(),
                        },
                        Edit {
                            span: Span::at(span.end),
                            replacement: ")".into(),
                        },
                    ],
                );
            }
            // Numbers never convert by themselves. The literal is the exception, which takes
            // the type wanted of it, but not through an option: `50` for a `long?`.
            // A whole division made a `double` afterwards has already lost its fraction.
            (Ty::Int, Ty::Double) if expr.is_some_and(divides) => d = whole_division(d, expr),
            (Ty::Int, Ty::Option(inner))
                if matches!(**inner, Ty::Double) && expr.is_some_and(divides) =>
            {
                d = whole_division(d, None);
            }
            (Ty::Int, Ty::Long | Ty::Double) => {
                d = d.with_fix(
                    format!("make it a `{expected}`"),
                    around(span, &format!("{expected}("), ")"),
                );
            }
            (Ty::Int, Ty::Option(inner)) if matches!(**inner, Ty::Long | Ty::Double) => {
                let literal =
                    expr.is_some_and(|e| matches!(e.kind, ExprKind::Lit(Lit::Int { .. })));
                d = if literal {
                    d.with_certain_fix("wrap it in `Some(...)`", around(span, "Some(", ")"))
                } else {
                    d.with_fix(
                        format!("make it a `{inner}`, in `Some(...)`"),
                        around(span, &format!("Some({inner}("), "))"),
                    )
                };
            }
            _ if self.uncalled(found, expected)
                && expr.is_some_and(|e| {
                    calls_with_parens(e, found)
                        && !self.optional_members.contains(&(e.span.start, e.span.end))
                }) =>
            {
                // `shape.Label` where `shape.Label()` was meant: a method named without its
                // call is the method itself, a value of type `Func<...>`.
                d = d
                    .with_note(
                        "a method named without `()` is the method itself, not what it returns",
                    )
                    .with_fix(
                        "call it: add `()`",
                        vec![Edit {
                            span: Span::at(span.end),
                            replacement: "()".into(),
                        }],
                    );
            }
            _ => {}
        }
        self.err(d);
    }

    /// The cases of a `Result` that hold a value of type `found`: `Ok` for what it gives,
    /// `Err` for its error, and both where they are one type.
    fn wrapped(
        &self,
        expr: Option<&Expr>,
        found: &Ty,
        ok: &Ty,
        error: &Ty,
    ) -> Option<Vec<&'static str>> {
        if found.is_vague() || matches!(found, Ty::Void | Ty::Result(..)) {
            return None;
        }
        // A literal takes the type wanted of it once it is in the brackets.
        let literal = *found == Ty::Int
            && expr.is_some_and(|e| matches!(e.kind, ExprKind::Lit(Lit::Int { .. })));
        let holds = |t: &Ty| {
            !t.is_vague()
                && (self.assignable(found, t) || (literal && matches!(t, Ty::Long | Ty::Double)))
        };
        let cases: Vec<&str> = [("Ok", ok), ("Err", error)]
            .into_iter()
            .filter(|(_, t)| holds(t))
            .map(|(case, _)| case)
            .collect();
        (!cases.is_empty()).then_some(cases)
    }

    /// Whether `found` is a function of no arguments whose result is what was `expected`,
    /// directly or through `?.` (`Func<T>?` where `T?` was wanted).
    fn uncalled(&self, found: &Ty, expected: &Ty) -> bool {
        match (found, expected) {
            (Ty::Func(params, ret, _), _) => {
                params.is_empty() && !ret.is_vague() && self.assignable(ret, expected)
            }
            (Ty::Option(f), Ty::Option(e)) => self.uncalled(f, e),
            _ => false,
        }
    }

    /// `expect_ty` for an expression, so a fix can depend on what the expression is.
    fn expect_expr(&mut self, e: &Expr, found: &Ty, expected: &Ty) {
        if !self.assignable(found, expected) {
            self.mismatch(Some(e), e.span, found, expected);
        }
    }

    fn expect_ty(&mut self, span: Span, found: &Ty, expected: &Ty) {
        if !self.assignable(found, expected) {
            self.mismatch(None, span, found, expected);
        }
    }

    /// Checks the part `e` of a larger value against `expected` and reports a mismatch at
    /// `e` itself, the innermost place that's wrong. After a mismatch, or when `e`'s type is
    /// unknown, the part counts as `expected`, so the larger value isn't reported again for
    /// the same mistake.
    fn part(&mut self, e: &Expr, expected: &Ty) -> Ty {
        let t = self.value(e, Some(expected));
        if t.is_vague() {
            return expected.clone();
        }
        if !self.assignable(&t, expected) {
            self.mismatch(Some(e), e.span, &t, expected);
            return expected.clone();
        }
        // `Some(Pure)` where a `Func<int> uses Net?` is wanted: one function, which may use
        // fewer, so the value made is of the type wanted.
        match (t, expected) {
            (Ty::Func(ps, r, _), Ty::Func(_, _, allowed)) => Ty::Func(ps, r, allowed.clone()),
            (t, _) => t,
        }
    }

    /// Infers generic parameters by matching a parameter type against an argument type.
    fn unify(&self, param: &Ty, arg: &Ty, subst: &mut Vec<(String, Ty)>) {
        match (param, arg) {
            (Ty::Param(n), a) if !a.is_vague() => {
                if !subst.iter().any(|(m, _)| m == n) {
                    subst.push((n.clone(), a.clone()));
                }
            }
            (Ty::Option(p), Ty::Option(a))
            | (Ty::List(p), Ty::List(a))
            | (Ty::Set(p), Ty::Set(a))
            | (Ty::Deque(p), Ty::Deque(a))
            | (Ty::Buffer(p), Ty::Buffer(a))
            | (Ty::Task(p), Ty::Task(a)) => self.unify(p, a, subst),
            (Ty::Result(p, q), Ty::Result(a, b)) | (Ty::Map(p, q), Ty::Map(a, b)) => {
                self.unify(p, a, subst);
                self.unify(q, b, subst);
            }
            (Ty::Tuple(ps), Ty::Tuple(as_)) | (Ty::Named(_, ps), Ty::Named(_, as_)) => {
                for (p, a) in ps.iter().zip(as_) {
                    self.unify(p, a, subst);
                }
            }
            (Ty::Func(ps, pr, _), Ty::Func(as_, ar, _)) => {
                for (p, a) in ps.iter().zip(as_) {
                    self.unify(p, a, subst);
                }
                self.unify(pr, ar, subst);
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ file and items

    fn file(&mut self, file: &File) {
        // What the file's statements may use: the entry file's `uses` line. Another file's
        // are constants, which use nothing, and a test file's are made for each test.
        let line = file.decls.iter().find_map(|d| match d {
            TopDecl::Uses(caps, _) => Some(caps.as_slice()),
            _ => None,
        });
        self.ctx.uses = match self.role {
            Role::Entry => self.under_statements(line),
            Role::Test => self.under_test("a test file's `let`", &[], Span::at(self.base)),
            Role::Source => Under::pure("a constant's value"),
        };
        // Top-level statements first: they define the globals that functions and tests see.
        self.scopes.push(HashMap::new());
        self.hand_args(file);
        for decl in &file.decls {
            if let TopDecl::Stmt(s) = decl {
                match self.role {
                    Role::Entry => {
                        self.stmt(s);
                    }
                    // A test file's `let`s and `var`s are made afresh for each of its
                    // tests; nothing else of it runs.
                    Role::Test => {
                        if !matches!(s.kind, StmtKind::Let { .. }) {
                            self.err(
                                Diagnostic::error("C0241", "only the entry file runs code", s.span)
                                    .with_label("this would never run")
                                    .with_note("a test file's `let`s and `var`s are made afresh for each of its tests; put any other statement inside a `test`"),
                            );
                        }
                        self.stmt(s);
                    }
                    Role::Source => self.outside_entry(s),
                }
            }
        }
        self.globals = self.scopes.pop().unwrap_or_default();

        for decl in &file.decls {
            if let TopDecl::Item(item) = decl {
                self.item(item, None);
            }
        }
        self.report_state(file);
        if self.role == Role::Entry {
            self.unused_line(file);
        }
        self.spare_after_all();
    }

    /// A type of the program's own, or a generic parameter: nothing to loop over, and no
    /// interface makes one so.
    fn never_iterable(&self, t: &Ty) -> bool {
        match t {
            Ty::Param(_) => true,
            Ty::Named(name, _) => self.def(name).is_some(),
            _ => false,
        }
    }

    /// The default values of a record's or an enum case's fields: each is of its field's
    /// type. (It is worked out where the value is made, with nothing else in scope.)
    fn field_defaults(&mut self, owner: &str, written: &[Param], sigs: &[ParamSig]) {
        // A field is a value kept: `void` is none, nor is a list or an option of it. A
        // record with a `void` field used to pass, and the build refused it (the
        // fuzzer's seed 330).
        for (p, sig) in written.iter().zip(sigs) {
            let at = p.ty.as_ref().map_or(p.span, |t| t.span);
            self.check_keys(&sig.ty, at);
            if sig.ty == Ty::Void {
                self.err(
                    Diagnostic::error("C0204", "a field can't be `void`", at)
                        .with_label("there is no value to keep"),
                );
            } else if holds_void(&sig.ty) {
                self.err(
                    Diagnostic::error("C0204", format!("`{}` would hold `void`", sig.ty), at)
                        .with_label("there is no value to keep"),
                );
            }
        }
        if !written.iter().any(|p| p.default.is_some()) {
            return;
        }
        let mut ctx = self.member_ctx(owner, true, None);
        let key = self.member_key(owner, "()");
        for d in written.iter().filter_map(|p| p.default.as_ref()) {
            self.note_place(&key, d.span, self.of_any_type(owner));
        }
        ctx.state_key = Some(key);
        ctx.uses = Under::pure("a field's default value");
        self.with_ctx(ctx, |c| {
            c.push();
            for (p, sig) in written.iter().zip(sigs) {
                if let Some(d) = &p.default {
                    let found = c.value(d, Some(&sig.ty));
                    c.expect_ty(d.span, &found, &sig.ty);
                }
            }
            c.pop();
        });
    }

    /// A `ToString` or a `CompareTo` that doesn't say whether it is for the language. Only a
    /// `public` one is a type's text (decision 0015), so somebody who wrote one to leave a field
    /// out would see it printed; and an order called a `CompareTo` whatever it said. So each is
    /// `public`, or `private` on purpose (decisions 0139 and 0141).
    fn unsaid(&mut self, item: &Item, f: &FnDecl, sig: &FnSig, owner: &str) {
        let plain = f.body.is_some() && !f.is_async && !item.is_static && sig.generics.is_empty();
        if !plain || item.public || item.private {
            return;
        }
        let Some(def) = self.def(owner) else { return };
        let is_text = f.name.name == "ToString" && f.params.is_empty() && sig.ret == Ty::Str;
        let is_order = f.name.name == "CompareTo"
            && sig.ret == Ty::Int
            && def.kind != DefKind::Interface
            && matches!(&sig.params[..], [p] if p.ty == def.self_ty() || def.implements.iter().any(
                |i| matches!(i, Ty::Opaque(n, a) if n == "Comparable" && a.first() == Some(&p.ty)),
            ));
        if !is_text && !is_order {
            return;
        }
        let at = f.ret.span.start;
        let public = vec![Edit {
            span: Span { start: at, end: at },
            replacement: "public ".to_string(),
        }];
        let d = Diagnostic::error(
            "C0322",
            format!("`{}` needs `public`, or `private` on purpose", f.name.name),
            f.name.span,
        );
        let d = if is_text {
            let shows = match def.kind {
                DefKind::Class => "a value of it shows its type's name and no more",
                DefKind::Interface => "a value that has this from here is shown without it",
                _ => "a value of it shows every field",
            };
            d.with_label("printing uses a `public` one alone")
                .with_note(format!("without it, printed or in `$\"...\"`, {shows}"))
                .with_note("`private` says that it isn't meant for printing")
                .with_fix("make it public", public)
        } else {
            d.with_label("`<` and a sort call a `public` one")
                .with_note("`private` says that it isn't meant for them, and then nothing puts the type in order")
                .with_certain_fix("make it public", public)
        };
        self.err(d);
    }

    /// `public bool Equals(P other)` and `public int GetHashCode()`: C# asks a type for them,
    /// and here nothing does, so `==`, a map and a set would go on as if they weren't there
    /// (decision 0141). Where `private` is written it is a function like any other.
    fn never_asked(
        &mut self,
        item: &Item,
        f: &FnDecl,
        sig: &FnSig,
        me: &Ty,
        kind: Option<DefKind>,
    ) {
        let equals = f.name.name == "Equals" && sig.params.len() == 1 && sig.params[0].ty == *me;
        let hash = f.name.name == "GetHashCode" && sig.params.is_empty();
        if !(equals || hash) || item.private || item.is_static || std_ns::is_std(f.name.span) {
            return;
        }
        let short = match me {
            Ty::Named(n, _) => crate::project::short(n).to_string(),
            _ => me.to_string(),
        };
        let how = match kind {
            Some(DefKind::Class) => format!("`==` asks whether two `{short}`s are one and the same object, and a class is no key"),
            Some(DefKind::Interface) => format!("the values of an interface aren't compared, and a type that has this one's `{}` is refused too", f.name.name),
            _ => "`==`, a `Map` and a `Set` go by what a value is made of".to_string(),
        };
        let at = if item.public || kind == Some(DefKind::Interface) {
            None
        } else {
            Some(f.ret.span.start)
        };
        let mut d = Diagnostic::error(
            "C0325",
            format!(
                "{} never ask `{short}` for its own `{}`",
                if equals {
                    "`==`, a map and a set"
                } else {
                    "a map and a set"
                },
                f.name.name
            ),
            f.name.span,
        )
        .with_label(if equals {
            "`==` doesn't call it"
        } else {
            "no map calls it"
        })
        .with_note(how)
        .with_note(if equals {
            "a comparison of your own needs a name that says what it compares, as in `SameAddress`"
        } else {
            "leave it out, or give it a name of its own"
        });
        if let Some(at) = at {
            d = d.with_fix(
                "keep it for this file alone",
                vec![Edit {
                    span: Span { start: at, end: at },
                    replacement: "private ".to_string(),
                }],
            );
        }
        self.err(d);
    }

    /// Checks an item's bodies. `owner` is the type whose body it's in.
    fn item(&mut self, item: &Item, owner: Option<&str>) {
        match &item.kind {
            ItemKind::Function(f) => {
                let sig = match owner {
                    Some(o) => self.def(o).and_then(|d| d.method(&f.name.name).cloned()),
                    None => self.func(&f.name.name).cloned(),
                };
                if let Some(sig) = sig {
                    self.check_signature(f, &sig);
                    if owner.is_none() && item.attrs.iter().any(|a| a.path.to_string() == "Tool") {
                        let key = self.full(&sig.name);
                        self.note_tool(key, f.name.span);
                        self.tool_declared(item, f, &sig);
                    }
                    if let Some(owner) = owner {
                        self.unsaid(item, f, &sig, owner);
                        if let Some((me, kind)) = self.def(owner).map(|d| (d.self_ty(), d.kind)) {
                            self.never_asked(item, f, &sig, &me, Some(kind));
                        }
                    }
                    self.function(f, &sig, owner, item.is_static);
                }
            }
            ItemKind::Record(r) => {
                self.claims(&r.name.name, &r.implements);
                self.missing_of_its_own(&r.name.name, r.name.span);
                let sigs = self.def(&r.name.name).and_then(|d| d.ctor.clone());
                self.field_defaults(&r.name.name, &r.params, &sigs.unwrap_or_default());
                for m in &r.members {
                    self.item(m, Some(&r.name.name));
                }
                fields::check_body_fields(&r.name.name, "a record", &r.members, &mut self.diags);
            }
            ItemKind::Class(c) => {
                self.claims(&c.name.name, &c.implements);
                self.missing_of_its_own(&c.name.name, c.name.span);
                self.host_class_shape(item, c);
                self.ctx.in_host_class = c.is_extern;
                for m in &c.members {
                    self.item(m, Some(&c.name.name));
                }
                self.ctx.in_host_class = false;
                if let Some(def) = self.def(&c.name.name).cloned() {
                    fields::check_class(c, &def, &self.resolved, &mut self.diags);
                }
            }
            ItemKind::Enum(e) => {
                self.claims(&e.name.name, &e.implements);
                self.missing_of_its_own(&e.name.name, e.name.span);
                for case in &e.cases {
                    let sigs = self.def(&e.name.name).and_then(|d| {
                        let found = d.case(&case.name.name)?;
                        found.fields.clone()
                    });
                    let written = case.params.as_deref().unwrap_or_default();
                    self.field_defaults(&e.name.name, written, &sigs.unwrap_or_default());
                }
                for m in &e.members {
                    self.item(m, Some(&e.name.name));
                }
                fields::check_body_fields(&e.name.name, "an enum", &e.members, &mut self.diags);
            }
            ItemKind::Interface(i) => {
                for m in &i.members {
                    self.item(m, Some(&i.name.name));
                }
            }
            ItemKind::Extend(x) => {
                let target = match &x.target.kind {
                    TypeKind::Named { path, .. } => self.full(&path.to_string()),
                    _ => String::new(),
                };
                // `extend Std.Time.Duration` is `extend Duration` (decision 0081).
                let known = |name: &str| self.type_names.contains_key(name);
                let target = match symbols::std_in_full(&target, known) {
                    Some(short) if known(&short) => short,
                    _ => target,
                };
                if let Some(def) = self.def(&target).cloned() {
                    self.claims(&target, &x.implements);
                    // One of the library's is declared where nobody checks what a program
                    // adds to it, and another package's where nobody sees it, so each block
                    // that says it implements something answers for that here. A type of the
                    // program's own answers where it is declared.
                    let theirs = (self.names)
                        .is_some_and(|n| n.package(def.span) != n.package(x.target.span));
                    if !x.implements.is_empty()
                        && (def.is_the_librarys() || theirs)
                        && !std_ns::is_std(x.target.span)
                    {
                        let says: Vec<Ty> = {
                            let r = Resolver {
                                type_names: &self.type_names,
                                names: self.names,
                                declared: &self.syms.capabilities,
                            };
                            r.implements(&x.implements, &def.generics, &mut Vec::new())
                        };
                        self.missing_interface_methods(&target, x.target.span, Some(&says));
                    }
                    for m in &x.members {
                        self.item(m, Some(&target));
                    }
                    return;
                }
                // Extending a built-in or standard-library type: check bodies with `this`
                // as that type. (An unknown target, and anything wrong in a signature,
                // was already reported while collecting declarations.)
                let self_ty = {
                    let r = Resolver {
                        type_names: &self.type_names,
                        names: self.names,
                        declared: &self.syms.capabilities,
                    };
                    r.resolve(&x.target, &[], &mut Vec::new())
                };
                self.no_claims(&self_ty, &x.implements);
                for m in &x.members {
                    if let ItemKind::Extern(f) = &m.kind {
                        self.extern_misplaced(f);
                    }
                    if let ItemKind::Function(f) = &m.kind {
                        let mut d = Vec::new();
                        let sig = {
                            let r = Resolver {
                                type_names: &self.type_names,
                                names: self.names,
                                declared: &self.syms.capabilities,
                            };
                            symbols::fn_sig(&r, f, m.is_static, &[], &mut d)
                        };
                        self.never_asked(m, f, &sig, &self_ty, None);
                        let key = format!("{self_ty}#{}", sig.name);
                        self.note_body(&sig, &key, m.span, !sig.generics.is_empty());
                        let ctx = FnCtx {
                            ret: Some(sig.ret.clone()),
                            self_ty: (!m.is_static).then(|| self_ty.clone()),
                            generics: sig.generics.clone(),
                            bounds: sig.bounds.clone(),
                            keyed: self.keyed_in(&sig.generics, &sig),
                            wheres: wheres(f, &sig.generics),
                            in_static: m.is_static,
                            state_key: Some(key),
                            uses: self.under_method(f, &sig.uses, m.is_static),
                            ..FnCtx::default()
                        };
                        self.check_signature(f, &sig);
                        self.with_ctx(ctx, |c| c.fn_body(f, &sig));
                    }
                    if let ItemKind::Property(p) = &m.kind {
                        let ty = {
                            let r = Resolver {
                                type_names: &self.type_names,
                                names: self.names,
                                declared: &self.syms.capabilities,
                            };
                            r.resolve(&p.ty, &[], &mut Vec::new())
                        };
                        let key = format!("{self_ty}#{}", p.name.name);
                        self.note_place(&key, m.span, false);
                        let ctx = FnCtx {
                            ret: Some(ty.clone()),
                            self_ty: (!m.is_static).then(|| self_ty.clone()),
                            in_static: m.is_static,
                            state_key: Some(key),
                            uses: Under::pure("a property"),
                            ..FnCtx::default()
                        };
                        self.check_keys(&ty, p.ty.span);
                        self.with_ctx(ctx, |c| {
                            let found = c.value(&p.body, Some(&ty));
                            c.expect_ty(p.body.span, &found, &ty);
                        });
                    }
                }
            }
            ItemKind::Property(p) => {
                let Some(owner) = owner else { return };
                let ctx = self.member_ctx(owner, false, None);
                let ty = self.with_ctx(ctx, |c| c.resolve(&p.ty));
                let mut ctx = self.member_ctx(owner, false, Some(ty.clone()));
                let key = self.member_key(owner, &p.name.name);
                self.note_place(&key, item.span, self.of_any_type(owner));
                ctx.state_key = Some(key);
                ctx.uses = Under::pure("a property");
                self.with_ctx(ctx, |c| {
                    let found = c.value(&p.body, Some(&ty));
                    c.expect_ty(p.body.span, &found, &ty);
                });
            }
            ItemKind::Field(fd) => {
                let Some(owner) = owner else { return };
                let Some(init) = &fd.init else {
                    let ctx = self.member_ctx(owner, false, None);
                    self.with_ctx(ctx, |c| {
                        // Anything else wrong with it was reported while collecting.
                        let before = c.diags.len();
                        let ty = c.resolve(&fd.ty);
                        c.diags.truncate(before);
                        c.check_keys(&ty, fd.ty.span);
                    });
                    return;
                };
                let mut ctx = self.member_ctx(owner, false, None);
                ctx.in_init = true;
                let key = self.member_key(owner, "()");
                self.note_place(&key, init.span, self.of_any_type(owner));
                ctx.state_key = Some(key);
                ctx.uses = Under::pure("a field's value");
                self.with_ctx(ctx, |c| {
                    let ty = c.resolve(&fd.ty);
                    let found = c.value(init, Some(&ty));
                    c.expect_ty(init.span, &found, &ty);
                });
            }
            ItemKind::Constructor(ctor) => {
                let Some(owner) = owner else { return };
                if ctor.name.name != owner {
                    self.err(
                        Diagnostic::error(
                            "C0220",
                            format!("a constructor must be named after its type, `{owner}`"),
                            ctor.name.span,
                        )
                        .with_certain_fix(
                            format!("rename it to `{owner}`"),
                            vec![Edit {
                                span: ctor.name.span,
                                replacement: owner.to_string(),
                            }],
                        ),
                    );
                }
                let mut ctx = self.member_ctx(owner, false, Some(Ty::Void));
                ctx.in_ctor = true;
                let key = self.member_key(owner, "()");
                self.note_place(&key, item.span, self.of_any_type(owner));
                ctx.state_key = Some(key);
                ctx.uses = Under::pure("a constructor");
                let params: Vec<ParamSig> = self
                    .def(owner)
                    .and_then(|d| d.ctor.clone())
                    .unwrap_or_default();
                self.with_ctx(ctx, |c| {
                    // Here, where the type's own parameters are known: whoever makes one isn't
                    // held to what these say.
                    for (p, written) in params.iter().zip(&ctor.params) {
                        let at = written.ty.as_ref().map_or(written.span, |t| t.span);
                        c.check_keys(&p.ty, at);
                    }
                    c.push();
                    for p in &params {
                        let local = c.declare(
                            &p.name,
                            p.span,
                            p.ty.clone(),
                            LocalKind::Param,
                            Some(ctor.body.span.end),
                        );
                        c.bind(&p.name, local);
                    }
                    // A default value is of its parameter's type, as in a function.
                    for (p, written) in params.iter().zip(&ctor.params) {
                        if let Some(d) = &written.default {
                            let found = c.value(d, Some(&p.ty));
                            c.expect_ty(d.span, &found, &p.ty);
                        }
                    }
                    // A constructor's body is a body of its own, as a function's is: a
                    // `Log.With` may be one of its statements (C0300).
                    let depth = std::mem::replace(&mut c.own_depth, c.block_ends.len() + 1);
                    c.block(&ctor.body, None);
                    c.own_depth = depth;
                    if let Some(tail) = &ctor.body.tail {
                        c.lost_at_end(tail);
                    }
                    c.pop();
                });
            }
            ItemKind::Test(t) => {
                let ctx = FnCtx {
                    awaits: true,
                    uses: self.under_test("a test", &item.attrs, item.span),
                    ..FnCtx::default()
                };
                let needed = self.with_ctx(ctx, |c| {
                    let depth = std::mem::replace(&mut c.own_depth, c.block_ends.len() + 1);
                    c.block(&t.body, None);
                    c.own_depth = depth;
                    if let Some(tail) = &t.body.tail {
                        c.lost_at_end(tail);
                    }
                    (c.ctx.uses.collected(), c.ctx.uses.unsure)
                });
                self.tests_needed.extend(needed.0);
                self.tests_unsure |= needed.1 || self.hole_within(item.span);
            }
            ItemKind::Eval(e) => {
                let ctx = FnCtx {
                    awaits: true,
                    uses: self.under_test("an eval", &item.attrs, item.span),
                    ..FnCtx::default()
                };
                let needed = self.with_ctx(ctx, |c| {
                    let from = c.value(&e.source, None);
                    let elem = c.eval_row(&from, e.source.span);
                    c.push();
                    c.binding_pattern(&e.pat, &elem, false);
                    let depth = std::mem::replace(&mut c.own_depth, c.block_ends.len() + 1);
                    c.block(&e.body, None);
                    c.own_depth = depth;
                    if let Some(tail) = &e.body.tail {
                        c.lost_at_end(tail);
                    }
                    c.pop();
                    (c.ctx.uses.collected(), c.ctx.uses.unsure)
                });
                self.tests_needed.extend(needed.0);
                self.tests_unsure |= needed.1 || self.hole_within(item.span);
            }
            // A member binding is written in the body of its `extern class`, and nowhere
            // else: not in a record, an enum, an interface, a class of the program's own or
            // an `extend` block, none of which the code generator binds (C0277).
            ItemKind::Extern(f) => match owner {
                Some(o) if self.ctx.in_host_class => self.extern_member(item, f, o),
                Some(_) => self.extern_misplaced(f),
                None => self.extern_decl(item, f),
            },
        }
    }

    /// What a type says it is: an interface of a program's, which `missing_interface_methods`
    /// holds it to, or one of the language's two that something calls, held to here. Anything
    /// else said there changed nothing, and is refused (decision 0141).
    fn claims(&mut self, owner: &str, said: &[Type]) {
        let Some(def) = self.def(owner).cloned() else {
            return;
        };
        for (i, t) in said.iter().enumerate() {
            let r = Resolver {
                type_names: &self.type_names,
                names: self.names,
                declared: &self.syms.capabilities,
            };
            // `: Equatable`: a type is that by what it is made of.
            if let Some((name, _)) = r.by_make(t, &[]) {
                let d = Diagnostic::error(
                    "C0229",
                    format!("a type doesn't say that it is `{name}`"),
                    t.span,
                )
                .with_label("it is, or it isn't, by what it is made of")
                .with_note(match name {
                    "Hashable" => KEYS,
                    _ => "everything can be compared but functions, tasks, streams, deques, secrets, the values of an interface, and what holds one",
                });
                let d = self.unclaimed(d, said, i, format!("remove `{name}`"), true);
                self.err(d);
                continue;
            }
            // `: Display`, which nothing called: what is left without it is the same program,
            // but where a `where` asks for one, which is told that too.
            if let Some((name, instead)) = r.gone(t, &def.generics) {
                let d = Diagnostic::error("C0201", format!("unknown type `{name}`"), t.span)
                    .with_label("left with `0.2`")
                    .with_note(instead);
                let d = self.unclaimed(d, said, i, format!("remove `{name}`"), name != "Display");
                self.err(d);
                continue;
            }
            let mut told = Vec::new();
            let is = r.resolve(t, &def.generics, &mut told);
            if !told.is_empty() {
                continue;
            }
            match is {
                Ty::Opaque(n, args) if n == "Comparable" => {
                    self.claims_order(&def, said, i, args.first());
                }
                Ty::Opaque(n, args) if n == "From" => {
                    if let Some(from) = args.first() {
                        self.claims_from(&def, t.span, from);
                    }
                }
                Ty::Unknown => {}
                Ty::Named(n, _) if self.def(&n).is_none_or(|d| d.kind == DefKind::Interface) => {}
                other => {
                    let d = Diagnostic::error(
                        "C0229",
                        format!("`{other}` isn't an interface, so no type can say that it is one"),
                        t.span,
                    )
                    .with_label("an interface goes here")
                    .with_note("a type takes nothing over from another: keep one in a field, or write what the two share as an `interface`");
                    let d = self.unclaimed(d, said, i, format!("remove `{other}`"), false);
                    self.err(d);
                }
            }
        }
    }

    /// `d`, with the fix that takes the `i`th of the interfaces `said` out: with the comma
    /// beside it, or the colon where there is nothing else.
    fn unclaimed(
        &self,
        d: Diagnostic,
        said: &[Type],
        i: usize,
        title: String,
        certain: bool,
    ) -> Diagnostic {
        let t = &said[i];
        let gone = match (i.checked_sub(1).map(|j| &said[j]), said.get(i + 1)) {
            (Some(before), _) => Some(Span {
                start: before.span.end,
                end: t.span.end,
            }),
            (None, Some(next)) => Some(Span {
                start: t.span.start,
                end: next.span.start,
            }),
            (None, None) => self.with_colon(said),
        };
        let Some(span) = gone else { return d };
        let edits = vec![Edit {
            span,
            replacement: String::new(),
        }];
        if certain {
            d.with_certain_fix(title, edits)
        } else {
            d.with_fix(title, edits)
        }
    }

    /// The place of all of `: A, B`, with what stands between it and the type's name.
    fn with_colon(&self, said: &[Type]) -> Option<Span> {
        let (first, last) = (said.first()?, said.last()?);
        self.src[..(first.span.start - self.base) as usize]
            .trim_end()
            .strip_suffix(':')
            .map(|head| Span {
                start: self.base + head.trim_end().len() as u32,
                end: last.span.end,
            })
    }

    /// `record Version(...) : Comparable<Version>` has the `CompareTo` that an order calls.
    fn claims_order(&mut self, def: &TypeDef, said: &[Type], i: usize, with: Option<&Ty>) {
        let me = def.self_ty();
        let other = with.unwrap_or(&me);
        let short = crate::project::short(&def.name);
        let wants = format!("`public int CompareTo({other} other)`");
        let Some(m) = def.method("CompareTo") else {
            let mut d = Diagnostic::error(
                "C0229",
                format!(
                    "`{short}` implements `{}` but has no `CompareTo` method",
                    self.written(&said[i])
                ),
                said[i].span,
            )
            .with_label(format!("needs {wants}"));
            // One that is in order by its parts is so without saying it, and was.
            if *other == me && !def.opaque && self.can_order(&me) {
                d = d.with_note(format!(
                    "without one, `{short}` goes in order by its parts, first to last, and needn't say so"
                ));
                d = self.unclaimed(d, said, i, "remove it".to_string(), true);
            }
            self.err(d);
            return;
        };
        let fits = !m.is_static
            && !m.is_async
            && m.generics.is_empty()
            && m.ret == Ty::Int
            && m.params.len() == 1
            && (m.params[0].ty == *other || m.params[0].ty.has_unknown());
        if !fits && !m.ret.has_unknown() {
            let d = Diagnostic::error(
                "C0229",
                format!(
                    "`{short}.CompareTo` isn't the one that `{}` asks for",
                    self.written(&said[i])
                ),
                m.span,
            )
            .with_label(format!("needs to be {wants}"));
            self.err(d);
        } else if def.private_members.contains_key("CompareTo") {
            let d = Diagnostic::error(
                "C0229",
                format!(
                    "`{short}.CompareTo` is `private`, and `{}` needs it",
                    self.written(&said[i])
                ),
                m.span,
            )
            .with_label("needs to be `public`");
            self.err(d);
        }
    }

    /// `extend AppError : From<ParseError>` has the `From` that `?` calls.
    fn claims_from(&mut self, def: &TypeDef, at: Span, from: &Ty) {
        let me = def.self_ty();
        let short = crate::project::short(&def.name);
        let wants = format!("`public static {me} From({from} e)`");
        let d = if !def.generics.is_empty() {
            Diagnostic::error(
                "C0229",
                format!("`{short}` can't be `From<{from}>`: it is generic, and `?` turns an error into a type that isn't"),
                at,
            )
            .with_label("nothing would call it")
            .with_note("convert where the error is: `.MapErr(e => ...)?`")
        } else {
            match def.method("From") {
                None => Diagnostic::error(
                    "C0229",
                    format!("`{short}` implements `From<{from}>` but has no `From` method"),
                    at,
                )
                .with_label(format!("needs {wants}")),
                Some(m) if m.params.iter().any(|p| p.ty.has_unknown()) || from.has_unknown() => {
                    return
                }
                Some(m) if self.error_from(from, &me).is_none() => Diagnostic::error(
                    "C0229",
                    format!("`{short}.From` isn't the one that `From<{from}>` asks for"),
                    m.span,
                )
                .with_label(format!("needs to be {wants}, with a body"))
                .with_note("a type has one `From`: another error is turned into it with `.MapErr(e => ...)?`"),
                Some(_) => return,
            }
        };
        self.err(d);
    }

    /// `extend string : INamed`: one of the language's own types says nothing of itself. What
    /// was said there was passed over, so generic code that asks for an `INamed` took none.
    fn no_claims(&mut self, target: &Ty, said: &[Type]) {
        let (Some(first), false) = (said.first(), *target == Ty::Unknown) else {
            return;
        };
        let names: Vec<String> = said
            .iter()
            .map(|t| format!("`{}`", self.written(t)))
            .collect();
        let last = said.last().unwrap_or(first);
        let mut d = Diagnostic::error(
            "C0229",
            format!("`{target}` can't say that it is {}", names.join(" and ")),
            Span {
                start: first.span.start,
                end: last.span.end,
            },
        )
        .with_label("only a type that is declared somewhere can")
        .with_note("the members in this block are its own without it: where a type that is one is wanted, wrap it in a record");
        if let Some(span) = self.with_colon(said) {
            d = d.with_certain_fix(
                "remove it",
                vec![Edit {
                    span,
                    replacement: String::new(),
                }],
            );
        }
        self.err(d);
    }

    /// A type as the program writes it.
    fn written(&self, t: &Type) -> String {
        self.src[(t.span.start - self.base) as usize..(t.span.end - self.base) as usize].to_string()
    }

    /// The same, where the type is declared: for all it implements, but for what another
    /// package's `extend` block says it does, which answers for that itself.
    fn missing_of_its_own(&mut self, ty_name: &str, span: Span) {
        let says = self.def(ty_name).and_then(|def| {
            let by = &def.apart.by;
            let own = def
                .implements
                .iter()
                .filter(|i| by.iter().all(|(b, _)| b != *i));
            (!by.is_empty()).then(|| own.cloned().collect::<Vec<Ty>>())
        });
        self.missing_interface_methods(ty_name, span, says.as_deref());
    }

    /// A type that says it implements an interface must have its methods without defaults.
    /// `says` is what one `extend` block of a type of the library's says it implements, and
    /// only that is answered for; without it, all the type implements is.
    fn missing_interface_methods(&mut self, ty_name: &str, span: Span, says: Option<&[Ty]>) {
        let said = |name: &str| {
            says.is_none_or(|all| {
                all.iter()
                    .any(|t| matches!(t, Ty::Named(n, _) if n == name))
            })
        };
        let Some(def) = self.def(ty_name).cloned() else {
            return;
        };
        // Two interfaces that give a property of the same name different types: the type
        // has to say which it is, with a property or field of its own.
        let mut given: Vec<(String, Ty, String)> = Vec::new();
        for iface in def.seen_interfaces() {
            let Ty::Named(iname, iargs) = iface else {
                continue;
            };
            let Some(idef) = self.def(iname).cloned() else {
                continue;
            };
            if idef.kind != DefKind::Interface {
                continue;
            }
            let subst = self.type_subst(iname, iargs);
            for (pname, pty) in &idef.properties {
                let own = def.property(pname).is_some() || def.field(pname).is_some();
                if own {
                    continue;
                }
                let ty = pty.subst(&subst);
                match given.iter().find(|(n, ..)| n == pname) {
                    Some((_, other, from))
                        if *other != ty && !ty.has_unknown() && (said(iname) || said(from)) =>
                    {
                        self.err(
                            Diagnostic::error(
                                "C0229",
                                format!(
                                    "`{ty_name}.{pname}` is `{other}` in `{from}` and `{ty}` in `{iname}`"
                                ),
                                span,
                            )
                            .with_label("the two interfaces disagree")
                            .with_note(format!(
                                "give `{ty_name}` a `{pname}` of its own, or rename one of them"
                            )),
                        );
                    }
                    Some(_) => {}
                    None => given.push((pname.clone(), ty, iname.clone())),
                }
            }
        }
        let twice = self.given_twice(&def, span, said);
        let unsettled = self.interfaces_at_odds(&def, span, said, &twice);
        for iface in &def.implements {
            let Ty::Named(iname, _) = iface else { continue };
            let Some(idef) = self.def(iname).cloned() else {
                continue;
            };
            if idef.kind != DefKind::Interface || !said(iname) {
                continue;
            }
            let subst = match iface {
                Ty::Named(n, args) => self.type_subst(n, args),
                _ => Vec::new(),
            };
            // The type's own property or field of the same name has to be the same type.
            for (pname, pty) in &idef.properties {
                let want = pty.subst(&subst);
                let own = def
                    .property(pname)
                    .map(|(_, t)| t.clone())
                    .or_else(|| def.field(pname).map(|f| f.ty.clone()));
                if let Some(have) = own {
                    if have != want && !have.has_unknown() && !want.has_unknown() {
                        self.err(
                            Diagnostic::error(
                                "C0229",
                                format!(
                                    "`{ty_name}.{pname}` is `{have}`, but `{iname}` says it's `{want}`"
                                ),
                                span,
                            )
                            .with_label("doesn't match the interface"),
                        );
                    }
                }
            }
            for m in &idef.methods {
                if let Some(x) = def.method(&m.name) {
                    if self.compare_to_interface(ty_name, x, iface, m, &subst) {
                        self.compare_defaults(ty_name, x, iface, m, &unsettled);
                    }
                    continue;
                }
                // A field or property can't stand for a method: `Hello` would mean one
                // thing to the type and another to the interface's own code.
                let what = if def.field(&m.name).is_some() {
                    Some("field")
                } else if def.property(&m.name).is_some() {
                    Some("property")
                } else {
                    None
                };
                if let Some(what) = what {
                    self.err(
                        Diagnostic::error(
                            "C0229",
                            format!(
                                "`{ty_name}.{}` is a {what}, but `{iname}` says it's a method",
                                m.name
                            ),
                            span,
                        )
                        .with_label("doesn't match the interface")
                        .with_note(format!("give the {what} another name")),
                    );
                    continue;
                }
                if !m.has_body {
                    self.err(
                        Diagnostic::error(
                            "C0229",
                            format!(
                                "`{ty_name}` implements `{iname}` but has no `{}` method",
                                m.name
                            ),
                            span,
                        )
                        .with_label(format!("needs `{}`", m.name)),
                    );
                }
            }
        }
    }

    /// Whether two parameters are the same when a call leaves them out. A constant is the one
    /// its own file means by the name; of a name that is no constant, a case or a mistake, only
    /// the end is sure to be written alike in two files.
    fn same_default(&self, a: &defaults::WhenLeftOut, b: &defaults::WhenLeftOut) -> bool {
        match (&a.name, &b.name, self.names) {
            (Some(x), Some(y), Some(names)) => {
                let (full_x, full_y) = (names.full(x, a.span), names.full(y, b.span));
                let known = [full_x, full_y].map(|n| self.syms.consts.contains_key(n));
                let last = |n: &str| n.rsplit('.').next().map(str::to_string);
                full_x == full_y || (known != [true, true] && last(x) == last(y))
            }
            _ => a.key == b.key,
        }
    }

    /// A default as a message says it, a constant with its namespace.
    fn says_default(&self, d: &defaults::WhenLeftOut) -> Option<String> {
        let full = |n: &String| match self.names {
            Some(names) => names.full(n, d.span).to_string(),
            None => n.clone(),
        };
        let text = d.text.clone().or_else(|| d.name.as_ref().map(full))?;
        let mut shown: String = text.chars().take(40).collect();
        if shown.len() < text.len() {
            shown.push_str("...");
        }
        Some(format!("`{shown}`"))
    }

    /// A method or a property that two interfaces of a type each give a body, and the type none
    /// (decision 0142): on the type and in generic code it was the first's, and through each
    /// interface its own. Gives the names it told of.
    fn given_twice(
        &mut self,
        def: &TypeDef,
        span: Span,
        said: impl Fn(&str) -> bool,
    ) -> std::collections::HashSet<String> {
        let mut told = std::collections::HashSet::new();
        // The name, the interface it is from, and the type of a property.
        let mut given: Vec<(String, Ty, Option<Ty>)> = Vec::new();
        for iface in def.seen_interfaces() {
            let Ty::Named(iname, iargs) = iface else {
                continue;
            };
            let Some(idef) = self.def(iname).cloned() else {
                continue;
            };
            if idef.kind != DefKind::Interface || iface.has_unknown() {
                continue;
            }
            let subst = self.type_subst(iname, iargs);
            let methods = (idef.methods.iter())
                // A type isn't given a `static` one.
                .filter(|m| m.has_body && !m.is_static)
                .map(|m| (m.name.clone(), None));
            let properties =
                (idef.properties.iter()).map(|(n, t)| (n.clone(), Some(t.subst(&subst))));
            for (name, ty) in methods.chain(properties) {
                let own = def.method(&name).is_some()
                    || def.property(&name).is_some()
                    || def.field(&name).is_some();
                if own {
                    continue;
                }
                let Some((_, other, before)) = given.iter().find(|(n, ..)| *n == name) else {
                    given.push((name, iface.clone(), ty));
                    continue;
                };
                // Two properties of different types are told of as that.
                let as_types = matches!((before, &ty), (Some(a), Some(b)) if a != b);
                let theirs = |t: &Ty| matches!(t, Ty::Named(n, _) if said(n));
                if other == iface
                    || as_types
                    || !(theirs(other) || theirs(iface))
                    || !told.insert(name.clone())
                {
                    continue;
                }
                let short = crate::project::short(&def.name);
                self.err(
                    Diagnostic::error(
                        "C0229",
                        format!("`{short}` gets `{name}` from both `{other}` and `{iface}`"),
                        span,
                    )
                    .with_label(format!("needs a `{name}` of its own"))
                    .with_note(format!(
                        "one of them would run on `{short}` itself and the other through its interface: write the `{name}` that both then use, or leave out one of the interfaces"
                    )),
                );
            }
        }
        told
    }

    /// Two interfaces of one type that give a parameter of the same method different defaults:
    /// no default of the type's own could be both, and a call through a bound would have to
    /// pick. Gives the parameters it told of, by method and place.
    fn interfaces_at_odds(
        &mut self,
        def: &TypeDef,
        span: Span,
        said: impl Fn(&str) -> bool,
        twice: &std::collections::HashSet<String>,
    ) -> std::collections::HashSet<(String, usize)> {
        let mut told = std::collections::HashSet::new();
        let mut given: Vec<(String, usize, String, defaults::WhenLeftOut)> = Vec::new();
        for iface in def.seen_interfaces() {
            let Ty::Named(iname, _) = iface else { continue };
            let Some(idef) = self.def(iname).cloned() else {
                continue;
            };
            if idef.kind != DefKind::Interface {
                continue;
            }
            for m in (idef.methods.iter()).filter(|m| !twice.contains(&m.name)) {
                for (k, p) in m.params.iter().enumerate() {
                    let Some(d) = &p.default else { continue };
                    let before = (given.iter()).find(|(n, j, ..)| *n == m.name && *j == k);
                    let Some((_, _, other, first)) = before else {
                        given.push((m.name.clone(), k, iname.clone(), d.clone()));
                        continue;
                    };
                    if self.same_default(first, d)
                        || first.of_another_kind(d)
                        || !(said(iname) || said(other))
                        || !told.insert((m.name.clone(), k))
                    {
                        continue;
                    }
                    let short = crate::project::short(&def.name);
                    let title = match (self.says_default(first), self.says_default(d)) {
                        (Some(a), Some(b)) => format!(
                            "`{}` of `{short}.{}` is {a} in `{other}` and {b} in `{iname}` when a call leaves it out",
                            p.name, m.name
                        ),
                        _ => format!(
                            "`{other}` and `{iname}` give `{}` of `{short}.{}` different defaults",
                            p.name, m.name
                        ),
                    };
                    self.err(
                        Diagnostic::error("C0229", title, span)
                            .with_label("the two interfaces disagree")
                            .with_note("the same call would mean one thing through the one and another through the other: give it one default in both, or none in one of them"),
                    );
                }
            }
        }
        told
    }

    /// The defaults of a method are its interface's, where both give one: a call that leaves an
    /// argument out would mean one thing on the type and another through the interface.
    fn compare_defaults(
        &mut self,
        ty_name: &str,
        x: &FnSig,
        iface: &Ty,
        m: &FnSig,
        told: &std::collections::HashSet<(String, usize)>,
    ) {
        for (k, (p, w)) in x.params.iter().zip(&m.params).enumerate() {
            let (Some(mine), Some(theirs)) = (&p.default, &w.default) else {
                continue;
            };
            if self.same_default(mine, theirs)
                || mine.of_another_kind(theirs)
                || told.contains(&(m.name.clone(), k))
            {
                continue;
            }
            let gives = format!("`{ty_name}.{}` gives `{}`", x.name, p.name);
            let title = match (self.says_default(mine), self.says_default(theirs)) {
                (Some(a), Some(b)) => {
                    format!("{gives} the default {a}, and `{iface}` gives it {b}")
                }
                (None, Some(b)) => {
                    format!("{gives} another default than `{iface}`, which gives it {b}")
                }
                _ => format!("{gives} another default than `{iface}` does"),
            };
            let mut d = Diagnostic::error("C0229", title, mine.span)
                .with_label("isn't the interface's")
                .with_note("a call that leaves it out would mean one thing on the type and another through the interface");
            // A name means the same in the file that wrote it, and in any other in full. Of a
            // `private` one the full name is nobody's to write.
            let name = (theirs.name.clone()).and_then(|n| match self.names {
                Some(names) if mine.span.file() != theirs.span.file() => {
                    let full = names.full(&n, theirs.span).to_string();
                    (!full.contains('<')).then_some(full)
                }
                _ => Some(n),
            });
            if let Some(text) = theirs.text.clone().or(name) {
                d = d.with_fix(
                    "give it the interface's",
                    vec![Edit {
                        span: mine.span,
                        replacement: text,
                    }],
                );
            }
            self.err(d);
        }
    }

    /// What the method `x` of `ty_name` asks of a generic parameter that the interface's `m`
    /// doesn't say: whoever calls through the interface was asked only for that.
    fn asks_more(
        &mut self,
        ty_name: &str,
        x: &FnSig,
        m: &FnSig,
        subst: &[(String, Ty)],
    ) -> Option<String> {
        if x.bounds.is_empty() {
            return None;
        }
        // The interface's own names for the method's parameters.
        let mut said = subst.to_vec();
        said.extend(
            (m.generics.iter().cloned()).zip(x.generics.iter().map(|g| Ty::Param(g.clone()))),
        );
        let keyed = self.keyed_type(ty_name);
        x.bounds.iter().find_map(|(p, bounds)| {
            bounds.iter().find_map(|b| {
                let is = |h: &Ty| {
                    let h = h.subst(&said);
                    h == *b
                        || matches!((&h, b), (Ty::Opaque(h, _), Ty::Opaque(b, _)) if h == "Hashable" && b == "Equatable")
                };
                let given = m.bounds.iter().any(|(q, bs)| {
                    let q = said.iter().find(|(n, _)| n == q).map(|(_, t)| t);
                    q == Some(&Ty::Param(p.clone())) && bs.iter().any(is)
                });
                let known = keyed.contains(p)
                    && matches!(b, Ty::Opaque(i, _) if i == "Equatable" || i == "Hashable");
                (!given && !known).then(|| {
                    format!("it needs `{p}` to be `{b}`, which the interface doesn't say")
                })
            })
        })
    }

    /// A method that implements an interface method must have the same shape. Says whether it
    /// has.
    fn compare_to_interface(
        &mut self,
        ty_name: &str,
        x: &FnSig,
        iface: &Ty,
        m: &FnSig,
        subst: &[(String, Ty)],
    ) -> bool {
        let want_ret = m.ret.subst(subst);
        let want_params: Vec<Ty> = m.params.iter().map(|p| p.ty.subst(subst)).collect();
        let same_ty = |c: &Self, a: &Ty, b: &Ty| c.assignable(a, b) && c.assignable(b, a);
        let problem = if x.is_static != m.is_static {
            Some(if m.is_static {
                "it must be `static`".to_string()
            } else {
                "it must not be `static`".to_string()
            })
        } else if x.is_async != m.is_async {
            Some(if m.is_async {
                "it must be `async`".to_string()
            } else {
                "it must not be `async`".to_string()
            })
        } else if x.generics.len() != m.generics.len() {
            Some(format!(
                "it must take {}",
                count(m.generics.len(), "type parameter")
            ))
        } else if x.params.len() != want_params.len() {
            Some(format!(
                "it takes {}, but the interface's takes {}",
                count(x.params.len(), "parameter"),
                want_params.len()
            ))
        } else if let Some((p, w)) = x
            .params
            .iter()
            .zip(&want_params)
            .find(|(p, w)| x.generics.is_empty() && !same_ty(self, &p.ty, w))
        {
            // Spelled so that a borrowed function and one that uses nothing read apart.
            Some(format!(
                "parameter `{}` is `{}`, but the interface says `{}`",
                p.name,
                uses::spelled(&p.ty, true),
                uses::spelled(w, true)
            ))
        } else if x.generics.is_empty() && !self.assignable(&x.ret, &want_ret) {
            Some(format!(
                "it returns `{}`, but the interface says `{want_ret}`",
                x.ret
            ))
        } else {
            self.asks_more(ty_name, x, m, subst)
        };
        let matches = problem.is_none();
        if let Some(why) = problem {
            self.err(
                Diagnostic::error(
                    "C0229",
                    format!("`{ty_name}.{}` doesn't match `{iface}`: {why}", x.name),
                    x.span,
                )
                .with_label("doesn't match the interface"),
            );
        }
        // An implementation may use fewer capabilities than the interface says, never
        // more: whoever calls through the interface was asked only for those.
        let extra: Vec<&str> = x
            .uses
            .iter()
            .filter(|u| !m.uses.iter().any(|a| self.syms.capabilities.covers(a, u)))
            .map(String::as_str)
            .collect();
        // A call may name its arguments, so an implementation names its parameters as the
        // interface does, or one call would mean two things (decision 0067).
        let renamed: Vec<(Span, String)> = x
            .params
            .iter()
            .zip(&m.params)
            .filter(|(p, w)| {
                p.name != w.name
                    && !p.name.is_empty()
                    && !w.name.is_empty()
                    && p.span.end > p.span.start
            })
            .map(|(p, w)| (p.span, w.name.clone()))
            .collect();
        if matches && !renamed.is_empty() {
            let mine: Vec<&str> = x.params.iter().map(|p| p.name.as_str()).collect();
            let theirs: Vec<&str> = m.params.iter().map(|p| p.name.as_str()).collect();
            let at = self.diags.len();
            self.err(
                Diagnostic::error(
                    "C0291",
                    format!(
                        "`{ty_name}.{}` names its parameters `{}`, and `{iface}` names them `{}`",
                        x.name,
                        mine.join(", "),
                        theirs.join(", ")
                    ),
                    renamed[0].0,
                )
                .with_label(format!("`{iface}` calls this `{}`", renamed[0].1))
                .with_note("a call may name its arguments, so with other names the same call would mean one thing through the interface and another on the type: name them as the interface does"),
            );
            self.renames.push((at, renamed));
        }
        if matches && !extra.is_empty() {
            let allowed = if m.uses.is_empty() {
                "nothing".to_string()
            } else {
                m.uses.join(", ")
            };
            self.err(
                Diagnostic::error(
                    "C0265",
                    format!(
                        "`{ty_name}.{}` uses {}, and `{iface}` says it uses {allowed}",
                        x.name,
                        extra.join(", ")
                    ),
                    x.span,
                )
                .with_label("more than the interface allows")
                .with_note("an implementation may use fewer capabilities than its interface declares, never more: add it to the interface's method, or do without it here"),
            );
        }
        // Whoever has a value of the interface calls this without knowing whose it is.
        let package = self.names.map_or(0, |n| n.package(x.span));
        let beyond = self.beyond(package, &x.uses);
        if matches && !beyond.is_empty() {
            let what = format!("`{ty_name}.{}`, which `{iface}` calls, uses", x.name);
            self.not_allowed(package, &beyond, x.span, &what);
        }
        matches
    }

    fn member_ctx(&mut self, owner: &str, is_static: bool, ret: Option<Ty>) -> FnCtx {
        let keyed = self.keyed_type(owner);
        let def = self.def(owner);
        FnCtx {
            keyed,
            ret,
            self_def: if is_static {
                None
            } else {
                Some(owner.to_string())
            },
            self_ty: if is_static {
                None
            } else {
                def.map(|d| d.self_ty())
            },
            generics: def.map(|d| d.generics.clone()).unwrap_or_default(),
            in_static: is_static,
            ..FnCtx::default()
        }
    }

    /// Whether the types that the code of `owner` works on are its users' to say: it is
    /// generic, or an interface.
    fn of_any_type(&self, owner: &str) -> bool {
        self.def(owner)
            .is_none_or(|d| d.kind == DefKind::Interface || !d.generics.is_empty())
    }

    fn function(&mut self, f: &FnDecl, sig: &FnSig, owner: Option<&str>, is_static: bool) {
        let mut ctx = match owner {
            Some(o) => self.member_ctx(o, is_static, Some(sig.ret.clone())),
            None => FnCtx {
                ret: Some(sig.ret.clone()),
                ..FnCtx::default()
            },
        };
        ctx.generics.extend(sig.generics.iter().cloned());
        ctx.bounds.retain(|(n, _)| !sig.generics.contains(n));
        ctx.bounds.extend(sig.bounds.iter().cloned());
        ctx.keyed.retain(|n| !sig.generics.contains(n));
        ctx.keyed.extend(self.keyed_in(&ctx.generics, sig));
        ctx.wheres = wheres(f, &ctx.generics);
        let uses = match owner {
            Some(_) => self.under_method(f, &sig.uses, is_static),
            None => self.under_function(f, &sig.uses),
        };
        let key = match owner {
            Some(o) => self.member_key(o, &sig.name),
            None => self.full(&sig.name),
        };
        let written = match &f.body {
            Some(FnBody::Expr(e)) => e.span,
            Some(FnBody::Block(b)) => b.span,
            None => f.name.span,
        };
        let open = !sig.generics.is_empty() || owner.is_some_and(|o| self.of_any_type(o));
        self.note_body(sig, &key, written, open);
        let ctx = FnCtx {
            fn_name: Some(sig.name.clone()),
            state_key: Some(key),
            uses,
            ..ctx
        };
        self.with_ctx(ctx, |c| {
            c.note_signature(sig);
            c.fn_body(f, sig);
        });
    }

    /// The generic parameters in `scope` that the types of a signature use as keys.
    fn keyed_in(&mut self, scope: &[String], sig: &FnSig) -> Vec<String> {
        let mut types: Vec<Ty> = sig.params.iter().map(|p| p.ty.clone()).collect();
        types.push(sig.ret.clone());
        self.keyed_by(scope, &types)
    }

    /// The types in a function's signature: what it is given, or gives back, may be made
    /// from data where nothing else names its type (`state.rs`).
    fn note_signature(&mut self, sig: &FnSig) {
        for p in &sig.params {
            self.note_written_type(&p.ty);
        }
        self.note_written_type(&sig.ret);
    }

    fn fn_body(&mut self, f: &FnDecl, sig: &FnSig) {
        let Some(body) = &f.body else {
            self.bodyless_defaults(f, sig);
            return;
        };
        self.ctx.awaits = f.is_async;
        // An `async Stream<T>` function yields its items and returns nothing.
        let produced = match &sig.ret {
            Ty::Stream(t) if f.is_async => Some((**t).clone()),
            _ => None,
        };
        let ret = match &produced {
            Some(_) => Ty::Void,
            None => sig.ret.clone(),
        };
        if produced.is_some() {
            self.ctx.ret = Some(Ty::Void);
        }
        self.ctx.yields = produced;
        let sig = &FnSig { ret, ..sig.clone() };
        self.push();
        let body_end = match body {
            FnBody::Expr(e) => e.span.end,
            FnBody::Block(b) => b.span.end,
        };
        for p in &sig.params {
            let local = self.declare(
                &p.name,
                p.span,
                p.ty.clone(),
                LocalKind::Param,
                Some(body_end),
            );
            self.bind(&p.name, local);
        }
        for (p, ast_p) in sig.params.iter().zip(&f.params) {
            if let (Ty::Func(_, _, caps), Some(written)) = (&p.ty, &ast_p.ty) {
                if caps.open {
                    self.borrowed_types.insert(p.span.start, written.span.end);
                }
            }
            if p.ty == Ty::Void {
                self.err(
                    Diagnostic::error("C0204", "a parameter can't be `void`", ast_p.span)
                        .with_label("there is no value to pass"),
                );
            } else if holds_void(&p.ty) {
                self.err(
                    Diagnostic::error("C0204", format!("`{}` would hold `void`", p.ty), ast_p.span)
                        .with_label("there is no value to pass"),
                );
            }
            if let Some(d) = &ast_p.default {
                let found = self.value(d, Some(&p.ty));
                self.expect_expr(d, &found, &p.ty);
            }
        }
        // `(void, void) Main()`: a value that would hold `void` is no value to give back, as it
        // is none to keep in a field (the fuzzer's seed 911).
        if holds_void(&sig.ret) {
            self.err(
                Diagnostic::error(
                    "C0204",
                    format!("`{}` would hold `void`", sig.ret),
                    f.ret.span,
                )
                .with_label("there is no value to give back"),
            );
        }
        let returns_value = sig.ret != Ty::Void && !sig.ret.is_vague();
        match body {
            FnBody::Expr(e) => {
                let found = self.value(e, Some(&sig.ret));
                if sig.ret == Ty::Void && self.ctx.yields.is_none() {
                    self.lost_results(e);
                }
                if sig.ret != Ty::Void {
                    self.expect_expr(e, &found, &sig.ret);
                }
                // `async Stream<int> F() => G();`: a producer gives nothing back, so the
                // value would be lost (milestone 5's review).
                let lost = !found.is_vague() && found != Ty::Void && found != Ty::Never;
                if self.ctx.yields.is_some() && lost {
                    self.err(
                        Diagnostic::error(
                            "C0213",
                            format!("`{}` gives its items with `yield` and returns nothing, but this is `{found}`", f.name.name),
                            e.span,
                        )
                        .with_label("this value would be lost")
                        .with_note(match found {
                            Ty::Stream(_) => "to pass on another stream's items, loop over it in a body: `{ await foreach (item in other) { yield item; } }`",
                            _ => "give each item with `yield`, in a body: `{ yield 1; yield 2; }`",
                        }),
                    );
                }
            }
            FnBody::Block(b) => {
                let expected = if sig.ret == Ty::Void {
                    None
                } else {
                    Some(&sig.ret)
                };
                // An `if` chain with no final `else` at the end can fall through: that's a
                // missing `return` (C0213), not an `if` of the wrong type (C0204).
                let open_if = b.tail.as_deref().is_some_and(if_without_else);
                let depth = std::mem::replace(&mut self.own_depth, self.block_ends.len() + 1);
                let found = self.block(b, if open_if { None } else { expected });
                self.own_depth = depth;
                if let (Ty::Void, Some(tail)) = (&sig.ret, &b.tail) {
                    self.lost_at_end(tail);
                }
                match &b.tail {
                    // Whatever its branches hold, the chain can fall through.
                    Some(_) if open_if && returns_value => self.missing_return(f, sig, b),
                    Some(tail)
                        if returns_value && found == Ty::Void && tail.kind.is_block_like() =>
                    {
                        self.missing_return(f, sig, b);
                    }
                    Some(tail) => {
                        if let Some(exp) = expected {
                            self.expect_expr(tail, &found, exp);
                        }
                    }
                    None if returns_value && found != Ty::Never => self.missing_return(f, sig, b),
                    None => {}
                }
            }
        }
        self.pop();
        self.unused(f, Span::new(f.params_end as usize, body_end as usize));
    }

    /// The defaults of what has no body, a binding or an interface's method: nothing else would
    /// look at them, and a caller that leaves the argument out is given one.
    fn bodyless_defaults(&mut self, f: &FnDecl, sig: &FnSig) {
        self.push();
        for (p, written) in sig.params.iter().zip(&f.params) {
            if let Some(d) = &written.default {
                let found = self.value(d, Some(&p.ty));
                self.expect_expr(d, &found, &p.ty);
            }
        }
        self.pop();
    }

    fn missing_return(&mut self, f: &FnDecl, sig: &FnSig, b: &Block) {
        let end = Span::at(b.span.end.saturating_sub(1));
        self.err(
            Diagnostic::error(
                "C0213",
                format!(
                    "`{}` returns `{}`, but can reach its end without returning a value",
                    f.name.name, sig.ret
                ),
                end,
            )
            .with_label(if succeeds_with_nothing(&sig.ret) {
                "add `return Ok(());` before this"
            } else {
                "add a `return` before this"
            }),
        );
    }

    // ------------------------------------------------------------------ statements

    fn block(&mut self, b: &Block, expected: Option<&Ty>) -> Ty {
        self.using_handed_out(b);
        self.push();
        self.block_ends.push(b.span.end);
        let saved = std::mem::replace(&mut self.value_ctx, false);
        // A block with a statement that never finishes (`return`, `panic`) never finishes,
        // even if (unreachable) code follows it.
        let mut diverges = false;
        for s in &b.stmts {
            diverges |= self.stmt(s) == Ty::Never;
        }
        self.value_ctx = saved;
        let ty = match &b.tail {
            Some(t) => {
                let ty = self.expr(t, expected);
                // A block that ends in a hole of no known type never finishes there: the
                // other branches of an `if` or `match` say what the whole is.
                if diverges || (ty.is_vague() && self.is_hole(t)) {
                    Ty::Never
                } else {
                    ty
                }
            }
            None if diverges => Ty::Never,
            None => Ty::Void,
        };
        self.block_ends.pop();
        self.pop();
        ty
    }

    /// A `using` buffer handed out of its block (C0303): it is freed where the block ends,
    /// so whatever got it gets an empty buffer, which panics when indexed (decision 0023's
    /// open item; research C, M5).
    /// Returned, yielded, assigned, added to a collection, or the block's own value.
    fn using_handed_out(&mut self, b: &Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            let StmtKind::Let {
                scoped: true,
                pat,
                init: Some(_),
                ..
            } = &s.kind
            else {
                continue;
            };
            let PatternKind::Name(id) = &pat.kind else {
                continue;
            };
            let name = &id.name;
            let mut at = None;
            for later in &b.stmts[i + 1..] {
                crate::syntax::walk::stmt_children(later, &mut |e| {
                    if at.is_none() {
                        at = crate::syntax::walk::hands_out(name, e);
                    }
                });
            }
            if let Some(t) = &b.tail {
                if at.is_none() {
                    at = crate::syntax::walk::hands_out(name, t)
                        .or_else(|| crate::syntax::walk::carries(name, t).then_some(t.span));
                }
            }
            let Some(at) = at else { continue };
            // `using` and the space after it, at the start of the statement.
            let using = Span::new(s.span.start as usize, s.span.start as usize + 6);
            self.err(
                Diagnostic::warning(
                    "C0303",
                    format!("`{name}` is freed when its block ends, and this hands it out"),
                    at,
                )
                .with_label(format!("whoever gets `{name}` here gets it freed: empty, and indexing it panics"))
                .with_note("a `using` buffer is freed where its block ends, on every way out: drop `using`, and the collector frees it once nothing holds it")
                .with_fix(
                    format!("drop `using` from `{name}`"),
                    vec![Edit {
                        span: using,
                        replacement: String::new(),
                    }],
                ),
            );
        }
    }

    /// `await` where the code can't wait (C0258): outside an `async` function, the entry
    /// file's statements, a test and an eval (decision 0047).
    fn may_await(&mut self, at: Span) {
        if self.ctx.awaits {
            return;
        }
        let (what, note) = match &self.ctx.fn_name {
            Some(name) if !self.ctx.top_level => (
                format!(
                    "`await` in `{}`, which isn't `async`",
                    crate::project::short(name)
                ),
                "mark the function `async`, and `await` it where it is called",
            ),
            _ if self.ctx.top_level => (
                "`await` in a file whose statements don't run".to_string(),
                "only the entry file's statements run; put this in an `async` function",
            ),
            _ => (
                "`await` outside an `async` function".to_string(),
                "`await` belongs in an `async` function, the entry file's statements, or a test",
            ),
        };
        self.err(
            Diagnostic::error("C0258", what, at)
                .with_label("can't wait here")
                .with_note(note),
        );
    }

    /// A `let` or `var` that holds a task nothing reads (C0259): the task could never be
    /// awaited. Asked once the whole file is checked, when every use is known.
    fn unread_tasks(&mut self) {
        let used: std::collections::HashSet<(u32, u32)> = self
            .locals
            .uses
            .iter()
            .map(|(_, d)| (d.start, d.end))
            .collect();
        let unread: Vec<(String, Span)> = self
            .locals
            .defs
            .iter()
            .filter(|d| matches!(d.kind, "let" | "var") && matches!(d.ty, Ty::Task(_)))
            .filter(|d| !used.contains(&(d.span.start, d.span.end)))
            .map(|d| (d.name.clone(), d.span))
            .collect();
        for (name, span) in unread {
            self.err(
                Diagnostic::error(
                    "C0259",
                    format!("`{name}` holds a task that nothing waits for"),
                    span,
                )
                .with_label("never read")
                .with_note(format!("a task is cancelled when the code that started it finishes: write `await` before the call, or `await {name}` where its result is wanted")),
            );
        }
    }

    /// C0291's fix, once every use of every local is known: each parameter renamed to the
    /// interface's name, where it is declared and wherever it is used. A swap is one fix.
    /// None where a new name is already a name in the method, which the rename would take.
    fn param_name_fixes(&mut self) {
        for (at, renames) in std::mem::take(&mut self.renames) {
            let decls: Vec<Span> = renames.iter().map(|(s, _)| *s).collect();
            let Some(end) = decls
                .iter()
                .filter_map(|s| self.locals.defs.iter().find(|d| d.span == *s))
                .map(|d| d.visible_to)
                .max()
            else {
                continue;
            };
            let start = decls.iter().map(|s| s.start).min().unwrap_or(0);
            let within = |s: Span| s.start >= start && s.end <= end;
            let text = |s: Span| {
                self.src
                    .get((s.start - self.base) as usize..(s.end - self.base) as usize)
                    .unwrap_or("")
            };
            let taken = renames.iter().any(|(_, new)| {
                self.locals
                    .defs
                    .iter()
                    .any(|d| d.name == *new && within(d.span) && !decls.contains(&d.span))
                    || self
                        .locals
                        .names
                        .iter()
                        .any(|(s, _)| within(*s) && text(*s) == new)
            });
            if taken {
                continue;
            }
            let mut edits = Vec::new();
            for (decl, new) in &renames {
                edits.push(Edit {
                    span: *decl,
                    replacement: new.clone(),
                });
                for (u, d) in &self.locals.uses {
                    if d == decl {
                        edits.push(Edit {
                            span: *u,
                            replacement: new.clone(),
                        });
                    }
                }
            }
            if let Some(d) = self.diags.get_mut(at) {
                let old = std::mem::replace(d, Diagnostic::error("C0291", "", Span::default()));
                *d = old.with_certain_fix("name them as the interface does", edits);
            }
        }
    }

    /// `+` between a string and something else (C0290, decision 0067), with interpolation
    /// as the fix where both sides can be written inside one.
    fn joined_non_string(&mut self, lhs: &Expr, l: &Ty, rhs: &Expr, r: &Ty) {
        let other = if *l == Ty::Str { r } else { l };
        let mut d = Diagnostic::error(
            "C0290",
            format!("`+` joins two strings, and this side is `{other}`"),
            if *l == Ty::Str { rhs.span } else { lhs.span },
        )
        .with_label("not a string")
        .with_note("Cairn never turns a value into text by itself: write it with interpolation, as in `$\"n = {n}\"`");
        let piece = |c: &Self, e: &Expr, t: &Ty| -> Option<String> {
            let text = c
                .src
                .get((e.span.start - c.base) as usize..(e.span.end - c.base) as usize)?;
            if *t == Ty::Str
                && text.len() >= 2
                && text.starts_with('"')
                && !text.starts_with("\"\"\"")
                && text.ends_with('"')
            {
                let inner = &text[1..text.len() - 1];
                return (!inner.contains(['{', '}'])).then(|| inner.to_string());
            }
            let plain = !matches!(t, Ty::Func(..)) && !text.contains(['{', '}', '"', '\n']);
            plain.then(|| format!("{{{text}}}"))
        };
        if let (Some(a), Some(b)) = (piece(self, lhs, l), piece(self, rhs, r)) {
            d = d.with_certain_fix(
                "write it with interpolation",
                vec![Edit {
                    span: Span {
                        start: lhs.span.start,
                        end: rhs.span.end,
                    },
                    replacement: format!("$\"{a}{b}\""),
                }],
            );
        }
        self.err(d);
    }

    /// A value thrown away from a member that changes nothing (C0293, decision 0066):
    /// `name.Trim();` reads as if it changed `name`, and strings never change. Also a `with`,
    /// and a value whose type or function is marked `[MustUse]`. `let _ = ...;` drops one
    /// on purpose.
    fn ignored_value(&mut self, expr: &Expr, t: &Ty) {
        if matches!(t, Ty::Void | Ty::Never) || t.is_vague() {
            return;
        }
        // `await Ask();` throws away what `Ask` gives, as `Ask();` does.
        let called = match &expr.kind {
            ExprKind::Await(inner) => inner,
            _ => expr,
        };
        let what = match &called.kind {
            ExprKind::With { .. } => {
                Some("a `with` makes a changed copy and leaves the record as it was".to_string())
            }
            ExprKind::Call { callee, .. } => match &callee.kind {
                ExprKind::Field { base, name } => {
                    let bt = self.types.of(base);
                    let m = name.name.as_str();
                    let pure = match &bt {
                        // One of the program's own says what it does itself.
                        _ if self.types.is_own(name.span) => false,
                        Ty::Str => true,
                        Ty::List(_) => LIST_PURE.contains(&m),
                        Ty::Option(_) | Ty::Result(..) => {
                            matches!(m, "Map" | "AndThen" | "OrElse" | "MapErr")
                        }
                        _ => false,
                    };
                    if pure {
                        Some(match &bt {
                            Ty::Str => {
                                format!("`{m}` gives a new string, and a string never changes")
                            }
                            Ty::List(_) => {
                                format!("`{m}` gives a new value and leaves the list as it was")
                            }
                            _ => format!("`{m}` gives a new value and leaves this one as it was"),
                        })
                    } else {
                        self.must_use_of(t)
                    }
                }
                ExprKind::Name(id) => {
                    let full = self.full(&id.name);
                    match self.must_use.get(&full) {
                        Some(why) => Some(why.clone()),
                        None => self.must_use_of(t),
                    }
                }
                _ => self.must_use_of(t),
            },
            _ => None,
        };
        let Some(why) = what else {
            return;
        };
        self.err(
            Diagnostic::warning("C0293", "this value is thrown away", expr.span)
                .with_label("nothing uses this")
                .with_note(format!(
                    "{why}: keep it with `let`, or write `let _ = ...;` to drop it on purpose"
                )),
        );
    }

    /// `Shape.Dot`: an enum of the program's or the library's, by its name, and a case of it.
    fn is_a_case(&self, e: &Expr, name: &Ident) -> bool {
        let ExprKind::Name(id) = &e.kind else {
            return false;
        };
        self.lookup_local(&id.name).is_none()
            && self.self_member(&id.name).is_none()
            && (self.def(&id.name)).is_some_and(|d| d.cases.iter().any(|c| c.name == name.name))
    }

    /// The errors that say something else is wrong: with `Print<int>(xs.Get<int>(0))`, both of
    /// the two are told at once.
    fn other_errors(&self) -> usize {
        self.errors - self.idle_types
    }

    /// Type arguments where nothing takes any (C0318, decision 0141): from the end of `name`
    /// to the end of `whole`.
    fn types_for_nothing(&mut self, name: &str, at: Span, whole: Span) {
        self.idle_types += 1;
        let given = Span::new(at.end as usize, whole.end as usize);
        let mut d = Diagnostic::error("C0318", format!("`{name}` takes no type arguments"), given)
            .with_label("these do nothing: the values say what the types are");
        // Not what somebody wrote about them, in a comment.
        let from = given.start as usize - self.base as usize;
        let text = &self.src[from..given.end as usize - self.base as usize];
        if !text.contains("/*") && !text.contains("//") {
            let edit = vec![Edit {
                span: given,
                replacement: String::new(),
            }];
            // `Some<long>(1)` without them is an `int?`: what was meant goes on the `let`.
            d = match ["Some", "None", "Ok", "Err"].contains(&name) {
                true => d.with_fix(
                    "leave them out, and where the value's own type isn't the one you want, say it: `let x: long? = Some(1);`",
                    edit,
                ),
                false => d.with_certain_fix("leave them out", edit),
            };
        }
        self.err(d);
    }

    /// `F<int>`, `P<int>.Make()`: a function or a type of the program's, by the wrong number
    /// of types.
    fn takes_types(&mut self, name: &str, takes: usize, given: usize, at: Span) {
        self.err(
            Diagnostic::error(
                "C0205",
                format!(
                    "`{}` takes {}, found {given}",
                    crate::project::short(name),
                    count(takes, "type argument")
                ),
                at,
            )
            .with_label("wrong number of type arguments"),
        );
    }

    /// `p.X<int>`, `None<int>`, `Twice<int>` with no call after it.
    fn types_on_a_value(&mut self, base: &Expr, t: &Ty, given: usize, whole: Span) {
        let (name, at) = match &base.kind {
            ExprKind::Name(id) => (&id.name, id.span),
            ExprKind::Field { name, .. } => (&name.name, name.span),
            _ => return,
        };
        if !matches!(t, Ty::Func(..)) {
            if !t.is_vague() {
                self.types_for_nothing(&name.clone(), at, whole);
            }
            return;
        }
        // A generic function that isn't called: the build says that it can't yet.
        let ExprKind::Name(id) = &base.kind else {
            return;
        };
        if self.lookup_local(&id.name).is_some() {
            return self.types_for_nothing(&id.name, at, whole);
        }
        let own = self.own_method(&id.name).map(|(_, sig)| sig.generics.len());
        let takes = own.or_else(|| self.func(&id.name).map(|s| s.generics.len()));
        if let Some(takes) = takes.filter(|n| *n != given) {
            self.takes_types(&id.name, takes, given, at);
        }
    }

    /// Why a value of `t` must be used: its type is marked `[MustUse]`.
    fn must_use_of(&self, t: &Ty) -> Option<String> {
        let Ty::Named(n, _) = t else { return None };
        self.must_use.get(n).cloned()
    }

    /// A list changed inside a `foreach` over it (C0294, decision 0066). The loop goes on
    /// over what is added (decision 0018), so it can skip items or never end.
    fn list_changed_in_loop(&mut self, iter: &Expr, body: &Expr) {
        let ExprKind::Name(id) = &iter.kind else {
            return;
        };
        let decl_of =
            |c: &Self, s: Span| c.locals.uses.iter().find(|(u, _)| *u == s).map(|(_, d)| *d);
        let looped = decl_of(self, iter.span);
        let mut found: Option<(Span, String)> = None;
        let mut stack: Vec<&Expr> = vec![body];
        while let Some(e) = stack.pop() {
            if let ExprKind::Call { callee, .. } = &e.kind {
                if let ExprKind::Field { base, name } = &callee.kind {
                    if let ExprKind::Name(b) = &base.kind {
                        if b.name == id.name
                            && LIST_CHANGES.contains(&name.name.as_str())
                            && !self.types.is_own(name.span)
                            && decl_of(self, b.span) == looped
                            && found.is_none()
                        {
                            found = Some((e.span, name.name.clone()));
                        }
                    }
                }
            }
            crate::syntax::walk::children(e, &mut |c| stack.push(c));
        }
        let Some((at, m)) = found else { return };
        let name = &id.name;
        self.err(
            Diagnostic::warning(
                "C0294",
                format!("`{name}` is changed inside a loop over it"),
                at,
            )
            .with_label(format!("`{m}` changes `{name}`"))
            .with_note("a `foreach` over a list goes on over what is added and moves past what is removed, so this can skip items or never end: loop over a copy, or collect the changes and make them after the loop"),
        );
    }

    /// An `extern` (decision 0069): its attribute, its `uses` clause, and the types that
    /// cross between Cairn and JavaScript.
    fn extern_decl(&mut self, item: &Item, f: &FnDecl) {
        let found = externs::read(&item.attrs, f, &mut self.diags);
        let Some(sig) = self.func(&f.name.name).cloned() else {
            return;
        };
        self.note_bodyless(&sig);
        self.check_signature(f, &sig);
        let ctx = FnCtx {
            uses: self.under_function(f, &sig.uses),
            ..FnCtx::default()
        };
        self.with_ctx(ctx, |c| c.bodyless_defaults(f, &sig));
        // Each name in its `uses` clause was checked when the declarations were collected
        // (`symbols::declared`), as every function's is: checking them here too said each
        // mistake twice (found by research L, 11 December 2026).
        let name = &f.name;
        // The standard library's own bindings are its code, read in review: one that uses
        // nothing (`Std.Crypto`'s, decision 0085) says so by saying none.
        if f.uses.is_empty() && !std_ns::is_std(name.span) {
            self.err(
                Diagnostic::error(
                    "C0272",
                    format!("`extern {}` doesn't say what it uses", name.name),
                    name.span,
                )
                .with_label("no `uses` clause")
                .with_note("the compiler can't see into JavaScript, so a binding can't claim to use nothing: declare what the JavaScript reaches, or `Ffi`")
                .with_fix("declare `Ffi`", vec![externs::add_ffi(f)]),
            );
        } else if let Some(x) = &found {
            let ffi = sig.uses.iter().any(|u| u == "Ffi");
            if x.module.is_none() && !ffi {
                self.err(
                    Diagnostic::error(
                        "C0273",
                        format!("`extern {}` binds a global of the host, so it uses `Ffi`", name.name),
                        name.span,
                    )
                    .with_label("no `module:`, and no `Ffi`")
                    .with_note("a global can be anything the host has, so nothing narrower can be believed of it: name the module it comes from with `module:`, or declare `Ffi`")
                    .with_fix("declare `Ffi`", vec![externs::add_ffi(f)]),
                );
            }
            if x.member.is_some() && !ffi {
                self.err(
                    Diagnostic::error(
                        "C0273",
                        format!("`extern {}` binds a member of a JavaScript object, so it uses `Ffi`", name.name),
                        name.span,
                    )
                    .with_label("a member binding without `Ffi`")
                    .with_note("from one JavaScript object every other can be reached, so nothing narrower can be believed of it")
                    .with_fix("declare `Ffi`", vec![externs::add_ffi(f)]),
                );
            }
        }
        self.binding_types(f, &sig, &format!("extern {}", name.name), false);
    }

    /// An `extern class` holds `extern` members and nothing else, and has no type
    /// parameters and no interfaces; an `extern` member belongs in one (decision 0085).
    fn host_class_shape(&mut self, item: &Item, c: &ClassDecl) {
        let wrong = |what: String, label: &str, span: Span| {
            Diagnostic::error("C0277", what, span)
                .with_label(label.to_string())
                .with_note("an `extern class` is a handle on a JavaScript object: its members are `extern` bindings to that object's methods and properties, and it holds nothing of its own (decision 0085)")
        };
        if !c.is_extern {
            return;
        }
        // What is wrong with the class's own `[Js(...)]` (the symbols read it without a
        // word, and a class whose attribute was wrong then named no constructor).
        externs::read_host(&item.attrs, &mut self.diags);
        if let Some(g) = c.generics.first() {
            let d = wrong(
                format!("`extern class {}` has no type parameters", c.name.name),
                "a type parameter",
                g.name.span,
            );
            self.err(d);
        }
        if let Some(i) = c.implements.first() {
            let d = wrong(
                format!("`extern class {}` implements no interface", c.name.name),
                "an interface",
                i.span,
            );
            self.err(d);
        }
        for m in &c.members {
            let named = match &m.kind {
                ItemKind::Extern(_) => continue,
                ItemKind::Function(f) => Some((&f.name.name, f.name.span, "a method with a body")),
                ItemKind::Field(f) => Some((&f.name.name, f.name.span, "a field")),
                ItemKind::Property(p) => Some((&p.name.name, p.name.span, "a property")),
                ItemKind::Constructor(k) => Some((&k.name.name, k.name.span, "a constructor")),
                _ => None,
            };
            if let Some((name, span, what)) = named {
                let d = wrong(
                    format!(
                        "`extern class {}` has only `extern` members, and `{name}` is {what}",
                        c.name.name
                    ),
                    what,
                    span,
                );
                self.err(d);
            }
        }
    }

    /// A member of an `extern class` (decision 0085): what any binding is held to, and
    /// what its kind asks of it.
    fn extern_member(&mut self, item: &Item, f: &FnDecl, owner: &str) {
        let x = externs::read_member(&item.attrs, f, item.is_static, &mut self.diags);
        let Some(sig) = self
            .def(owner)
            .and_then(|d| d.method(&f.name.name))
            .cloned()
        else {
            return;
        };
        self.note_bodyless(&sig);
        self.check_signature(f, &sig);
        let ctx = FnCtx {
            uses: self.under_function(f, &sig.uses),
            ..FnCtx::default()
        };
        self.with_ctx(ctx, |c| c.bodyless_defaults(f, &sig));
        let name = &f.name;
        let host = self.syms.hosts.get(owner).cloned().unwrap_or_default();
        let shown = crate::project::short(owner).to_string();
        if f.uses.is_empty() {
            self.err(
                Diagnostic::error("C0272", format!("`{shown}.{}` doesn't say what it uses", name.name), name.span)
                    .with_label("no `uses` clause")
                    .with_note("the compiler can't see into JavaScript, so a binding can't claim to use nothing: declare what the JavaScript reaches, or `Ffi`")
                    .with_fix("declare `Ffi`", vec![externs::add_ffi(f)]),
            );
        } else if !sig.uses.iter().any(|u| u == "Ffi") && !std_ns::is_std(name.span) {
            self.err(
                Diagnostic::error("C0273", format!("`{shown}.{}` binds a member of a JavaScript object, so it uses `Ffi`", name.name), name.span)
                    .with_label("a member binding without `Ffi`")
                    .with_note("from one JavaScript object every other can be reached, so nothing narrower can be believed of it")
                    .with_fix("declare `Ffi`", vec![externs::add_ffi(f)]),
            );
        }
        let kind = x.member.unwrap_or("method");
        let bad = |what: String, label: &str| {
            Diagnostic::error("C0277", what, name.span).with_label(label.to_string())
        };
        if matches!(kind, "new" | "static") && host.js.is_none() {
            let d = bad(format!("`{shown}.{}` calls `{shown}`'s constructor, which its `extern class` doesn't name", name.name), "no constructor to call")
                .with_note(format!("name it on the class: `[Js(\"{shown}\", module: \"...\")] extern class {shown} {{ ... }}`"));
            self.err(d);
        }
        let own = Ty::Named(owner.to_string(), Vec::new());
        if kind == "new" && sig.ret != own {
            let d = bad(
                format!(
                    "`{shown}.{}` makes a new `{shown}`, so it gives one",
                    name.name
                ),
                "`new: true` gives its class",
            );
            self.err(d);
        }
        if kind == "get" && !sig.params.is_empty() {
            let d = bad(
                format!(
                    "`{shown}.{}` reads a property, and takes nothing",
                    name.name
                ),
                "`get: true` takes no argument",
            );
            self.err(d);
        }
        if kind == "set" && (sig.params.len() != 1 || sig.ret != Ty::Void) {
            let d = bad(
                format!(
                    "`{shown}.{}` sets a property: it takes its value and gives nothing",
                    name.name
                ),
                "`set: true` takes one argument",
            );
            self.err(d);
        }
        self.binding_types(f, &sig, &format!("{shown}.{}", name.name), true);
    }

    fn extern_type_error(&mut self, why: &(String, &'static str), span: Span) {
        let (msg, code) = why;
        let d = match *code {
            "C0275" => Diagnostic::error("C0275", msg.clone(), span)
                .with_label("a function from JavaScript")
                .with_note("JavaScript's function can do anything the binding can, so its type says so: write `uses` on it, covering at least the binding's own. It goes right after that function's type, inside another's too: `Func<Func<int> uses Dom, int>`"),
            _ => Diagnostic::error("C0274", msg.clone(), span)
                .with_label("can't cross to JavaScript")
                .with_note("chapter 7's table says how each type crosses"),
        };
        self.err(d);
    }

    /// Why a binding's parameter can't cross, if it can't. A function there is lent to
    /// JavaScript for the call (decision 0085): what JavaScript passes it comes in, and
    /// what it gives goes out, a waiting one's after its task (whether it may wait is
    /// C0274 of its own, for a plain `extern`).
    fn param_crosses(
        &self,
        t: &Ty,
        caps: &ty::Caps,
        seen: &mut std::collections::HashSet<String>,
    ) -> Option<(String, &'static str)> {
        let Ty::Func(ps, r, _) = t else {
            return self.crosses(t, false, caps, seen);
        };
        let r = match &**r {
            Ty::Task(x) => &**x,
            r => r,
        };
        ps.iter()
            .find_map(|p| self.crosses(p, true, caps, seen))
            .or_else(|| self.crosses(r, false, caps, seen))
    }

    /// Why `t` can't cross between Cairn and JavaScript in an `extern`, if it can't, and
    /// the code to say it with. `incoming`: it comes from JavaScript (a result, or what
    /// JavaScript passes to a function Cairn handed it). `caps`: the binding's own.
    fn crosses(
        &self,
        t: &Ty,
        incoming: bool,
        caps: &ty::Caps,
        seen: &mut std::collections::HashSet<String>,
    ) -> Option<(String, &'static str)> {
        match t {
            Ty::Task(_) | Ty::Stream(_) => Some((
                format!("a `{t}` doesn't cross to JavaScript: an `async extern` gives what its promise settles to"),
                "C0274",
            )),
            Ty::Never => Some(("a function that never returns has no value to cross".into(), "C0274")),
            // JavaScript has nothing that is one, and an array read back would be a `List`.
            Ty::Deque(_) => Some((
                "a `Deque` doesn't cross to JavaScript; a `List` does: hand over its items as one".into(),
                "C0274",
            )),
            // JavaScript's `undefined` is `None`, so `Some(None)` would read as `None`.
            Ty::Option(x) if matches!(**x, Ty::Option(_)) => Some((
                format!("`{t}` can't cross to JavaScript: `None` and `Some(None)` would both be `undefined`"),
                "C0274",
            )),
            Ty::Option(x) | Ty::List(x) | Ty::Set(x) | Ty::Buffer(x) => self.crosses(x, incoming, caps, seen),
            Ty::Map(k, v) | Ty::Result(k, v) => self
                .crosses(k, incoming, caps, seen)
                .or_else(|| self.crosses(v, incoming, caps, seen)),
            Ty::Tuple(xs) => xs.iter().find_map(|x| self.crosses(x, incoming, caps, seen)),
            Ty::Func(ps, r, fcaps) => {
                if incoming && (fcaps.open || !caps.within(fcaps, &self.syms.capabilities)) {
                    let need = if caps.names.is_empty() { "`uses`".to_string() } else { format!("`uses {}`", caps.list()) };
                    return Some((
                        format!("a function that comes from JavaScript needs {need} on its type: `{t}` doesn't say what it uses"),
                        "C0275",
                    ));
                }
                ps.iter()
                    .find_map(|p| self.crosses(p, !incoming, caps, seen))
                    .or_else(|| self.crosses(r, incoming, caps, seen))
            }
            // JavaScript shows what it is given, so a secret never leaves by a binding.
            Ty::Named(..) if self.is_secret(t) => Some((
                "a secret doesn't cross to JavaScript, which could read it: `Reveal()` it first, under the capability of that name".into(),
                "C0274",
            )),
            // JavaScript could make one, and SQL is only ever a string written at a call.
            Ty::Named(n, _) if self.is_sql(t) || self.is_database(t) => Some((
                format!("a `{n}` doesn't cross to JavaScript: only `Std.Db` makes one"),
                "C0274",
            )),
            // `Set(None)` would be left out or `null`, which are `Keep` and `Clear`.
            Ty::Named(n, args)
                if n == symbols::PATCH
                    && self.def(n).is_some_and(|d| d.span.is_empty())
                    && matches!(args.first(), Some(Ty::Option(_))) =>
            {
                Some((
                    format!("`{t}` can't cross to JavaScript: `Set(None)` would read as `Keep` or `Clear`"),
                    "C0274",
                ))
            }
            Ty::Named(n, args) => {
                if let Some(why) = args.iter().find_map(|a| self.crosses(a, incoming, caps, seen)) {
                    return Some(why);
                }
                if !seen.insert(n.clone()) {
                    return None;
                }
                let def = self.def(n)?.clone();
                match def.kind {
                    DefKind::Record => {
                        // A field JavaScript would read as the object's prototype
                        // (decision 0068).
                        if let Some(f) = def.field("__proto__") {
                            return Some((
                                format!("`{n}` has a field named `{}`, which JavaScript reads as an object's prototype", f.name),
                                "C0274",
                            ));
                        }
                        def.fields.iter().find_map(|f| self.crosses(&f.ty, incoming, caps, seen))
                    }
                    DefKind::Enum => {
                        for c in &def.cases {
                            let fields = c.fields.clone().unwrap_or_default();
                            if let Some(f) = fields.iter().find(|f| f.name == "kind" || f.name == "__proto__") {
                                return Some((
                                    format!("`{n}.{}` has a field named `{}`, which JavaScript uses for the case's name", c.name, f.name),
                                    "C0274",
                                ));
                            }
                            if let Some(why) = fields.iter().find_map(|f| self.crosses(&f.ty, incoming, caps, seen)) {
                                return Some(why);
                            }
                        }
                        None
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Why a value of `t` can't be written as JSON or read from it (decision 0078), if it
    /// can't: C0299 says so at the call.
    fn carried_as_json(
        &self,
        t: &Ty,
        seen: &mut std::collections::HashSet<String>,
    ) -> Option<String> {
        match t {
            Ty::Param(n) => Some(format!("`{n}` stands for any type here, and which one has to be known where JSON is read or written")),
            Ty::Buffer(_) => Some("a buffer has no JSON form".into()),
            Ty::Deque(_) => Some("a `Deque` has no JSON form; a `List` has".into()),
            Ty::Func(..) => Some("a function has no JSON form".into()),
            Ty::Task(_) | Ty::Stream(_) => Some(format!("a `{t}` is work, not a value")),
            Ty::Option(x) if matches!(**x, Ty::Option(_)) => {
                Some(format!("in a `{t}`, `None` and `Some(None)` would both be a property left out"))
            }
            Ty::Option(x) | Ty::List(x) | Ty::Set(x) => self.carried_as_json(x, seen),
            Ty::Map(k, v) | Ty::Result(k, v) => self
                .carried_as_json(k, seen)
                .or_else(|| self.carried_as_json(v, seen)),
            Ty::Tuple(xs) => xs.iter().find_map(|x| self.carried_as_json(x, seen)),
            Ty::Named(n, args) => {
                if let Some(why) = args.iter().find_map(|a| self.carried_as_json(a, seen)) {
                    return Some(why);
                }
                if n == symbols::PATCH && matches!(args.first(), Some(Ty::Option(_))) {
                    return Some(format!("in a `{t}`, `Set(None)` would read as `Keep` or `Clear`"));
                }
                if !seen.insert(n.clone()) {
                    return None;
                }
                let def = self.def(n)?.clone();
                let shown = crate::project::short(n);
                // `Box<int>`'s fields are of `int`, not of `T`.
                let filled = self.type_subst(n, args);
                // Two fields a client would take for one, or one a case's name would hide.
                let meet = |owner: &str, fields: &[(String, Ty)], case: bool| -> Option<String> {
                    let wires: Vec<(String, String)> = fields
                        .iter()
                        .map(|(f, _)| (f.clone(), symbols::loose(&self.syms.wire_name(owner, f))))
                        .collect();
                    let shown = crate::project::short(owner);
                    if let Some((f, _)) = wires.iter().find(|(_, w)| case && w == "kind") {
                        return Some(format!("`{shown}`'s field `{f}` would be `kind` in JSON, which says the case"));
                    }
                    for (i, (a, wa)) in wires.iter().enumerate() {
                        if let Some((b, _)) = wires[..i].iter().find(|(_, wb)| wb == wa) {
                            return Some(format!("`{shown}`'s fields `{b}` and `{a}` would be one property to a client: give one a `[Name(\"...\")]`"));
                        }
                    }
                    None
                };
                match def.kind {
                    _ if self.is_secret(t) => Some("a secret has no JSON form: send one in a request's `auth:`".into()),
                    _ if def.opaque => Some(format!("`{shown}` is opaque: what it is made of doesn't show outside its file")),
                    DefKind::Record => {
                        let fields: Vec<(String, Ty)> = def
                            .fields
                            .iter()
                            .map(|f| (f.name.clone(), f.ty.subst(&filled)))
                            .collect();
                        meet(&def.name, &fields, false)
                            .or_else(|| fields.iter().find_map(|(_, ty)| self.carried_as_json(ty, seen)))
                    }
                    DefKind::Enum => def.cases.iter().find_map(|c| {
                        let fields: Vec<(String, Ty)> = c
                            .fields
                            .iter()
                            .flatten()
                            .map(|f| (f.name.clone(), f.ty.subst(&filled)))
                            .collect();
                        meet(&format!("{}.{}", def.name, c.name), &fields, true)
                            .or_else(|| fields.iter().find_map(|(_, ty)| self.carried_as_json(ty, seen)))
                    }),
                    DefKind::Class => Some(format!("`{shown}` is a class, and only records and enums are written as JSON")),
                    DefKind::Interface => Some(format!("`{shown}` is an interface, and which type is behind it isn't known")),
                }
            }
            _ => None,
        }
    }

    /// A task started and dropped (C0259): nothing waits for it, and a task doesn't outlive
    /// what started it (decision 0047).
    fn ignored_task(&mut self, expr: &Expr, t: &Ty) {
        if !matches!(t, Ty::Task(_)) {
            return;
        }
        let mut d = Diagnostic::error(
            "C0259",
            "this starts a task that nothing waits for",
            expr.span,
        )
        .with_label("started and dropped")
        .with_note("a task is cancelled when the code that started it finishes: `await` it, or keep it in a `let` and `await` that");
        if self.ctx.awaits {
            d = d.with_fix(
                "add `await`",
                vec![Edit {
                    span: Span::at(expr.span.start),
                    replacement: "await ".into(),
                }],
            );
        }
        self.err(d);
    }

    /// A `Result` used as a statement is thrown away, and with it any error it holds: in a
    /// language with no exceptions, the easiest way to lose a failure (decision 0037). An
    /// `Option` isn't: dropping one, as `list.RemoveLast();` does, is ordinary.
    ///
    /// It is said of each place the value comes from: a statement's branches and its loop's
    /// body (`if (n > 0) Save(n);`), and the end of a `void` function, a test or a `void`
    /// lambda. `whole` stands where nothing reads its value and a `let` could stand: a
    /// statement, or the last line of a block.
    fn lost_at_end(&mut self, whole: &Expr) {
        self.lost_in(whole, true);
    }

    /// The value that a branch of a statement ends in, which nothing reads (C0323, decision
    /// 0141): `if (n < 0) { -1 }` looks as if it gave `-1` back from the function. Not where the
    /// statement ends with `;`, which drops a value wherever it stands. Whether one was found.
    fn dropped_ends(&mut self, statement: &Expr) -> bool {
        let mut ends = Vec::new();
        ends_of(statement, true, false, None, &mut ends);
        // Once for the statement: what puts one end right, a `return` or a `let` before the
        // whole of it, puts them all right. A task has an error of its own (C0259).
        let mut values = ends.into_iter().filter(|e| !e.ended).filter_map(|e| {
            let t = self.types.of(e.expr).clone();
            let nothing = matches!(t, Ty::Void | Ty::Never | Ty::Task(_)) || t.is_vague();
            e.inside.filter(|_| !nothing).map(|inside| (e, inside, t))
        });
        let Some((end, inside, t)) = values.next() else {
            return false;
        };
        let alone = values.next().is_none();
        drop(values);
        let of = match &inside.kind {
            ExprKind::If { .. } => "if",
            ExprKind::Match { .. } => "match",
            ExprKind::Block(_) => "block",
            _ => "loop",
        };
        // `return` where the function gives such a value. Straight in a loop's body, the first
        // time round would be the last.
        let ret = self.ctx.ret.clone();
        let back = of != "loop" && ret.as_ref().is_some_and(|r| self.assignable(&t, r));
        let whole = self.gives_whatever_happens(inside);
        let mut fixes = Vec::new();
        let mut ways = Vec::new();
        if let (Ty::Result(ok, e), Some(Ty::Result(_, wanted))) = (&t, &ret) {
            if e == wanted && !t.has_unknown() {
                ways.push("`?` after it to pass its error on".to_string());
                let and = if **ok == Ty::Void { "?" } else { "?;" };
                if end.braced || **ok == Ty::Void {
                    fixes.push((
                        "pass the error on with `?`",
                        vec![Edit {
                            span: Span::at(end.expr.span.end),
                            replacement: and.into(),
                        }],
                    ));
                }
            }
        }
        if back && whole {
            ways.push(format!("`return` before the `{of}` to give it back"));
            if std::ptr::eq(inside, statement) {
                fixes.push((
                    "give it back with `return`",
                    around(statement.span, "return ", ";"),
                ));
            }
        } else if back {
            ways.push("`return` before it to give it back".into());
            if end.braced {
                fixes.push((
                    "give it back with `return`",
                    around(end.expr.span, "return ", ";"),
                ));
            } else if of == "match" {
                fixes.push((
                    "give it back with `return`",
                    around(end.expr.span, "return ", ""),
                ));
            }
        }
        if whole {
            ways.push(format!("`let name = {of} ...;` to keep it"));
        }
        // After an arm that is no block, a `;` can't stand; after the whole statement one
        // drops whatever its ends come to.
        let here = end.braced && alone;
        ways.push(if here {
            "`;` after it to drop it".into()
        } else {
            format!("`;` after the `{of}` to drop it")
        });
        if here || std::ptr::eq(inside, statement) {
            let at = if here { end.expr.span } else { statement.span };
            fixes.push((
                "drop it with `;`",
                vec![Edit {
                    span: Span::at(at.end),
                    replacement: ";".into(),
                }],
            ));
        }
        let last = ways.pop().unwrap_or_default();
        let how = if ways.is_empty() {
            format!("write {last}")
        } else {
            format!("write {}, or {last}", ways.join(", "))
        };
        let lost = match t {
            Ty::Result(..) => ", and an error in it is lost",
            _ if matches!(of, "if" | "match") => ": the code after it runs next",
            _ => "",
        };
        let mut d = Diagnostic::error("C0323", "this value goes nowhere", end.expr.span)
            .with_label(match of {
                "loop" => format!("nothing reads what a loop's body ends in{lost}"),
                "block" => format!("nothing reads what this block ends in{lost}"),
                _ => format!("nothing reads what this `{of}` gives{lost}"),
            })
            .with_note(how);
        for (what, edits) in fixes {
            d = d.with_fix(what, edits);
        }
        self.err(d);
        true
    }

    /// Whether `e` is an `if` or a `match` that has a value whatever happens, so that a
    /// `return` or a `let` may stand before it: each `if` has its `else`, and each end a value.
    fn gives_whatever_happens(&self, e: &Expr) -> bool {
        let mut ends = Vec::new();
        ends_of(e, true, false, None, &mut ends);
        matches!(e.kind, ExprKind::If { .. } | ExprKind::Match { .. })
            && !may_end_in_nothing(e)
            && ends.iter().all(|e| self.types.of(e.expr) != Ty::Void)
    }

    /// The same of what stands where no `let` could: the body of `void F() => Save(1);`.
    fn lost_results(&mut self, whole: &Expr) {
        self.lost_in(whole, false);
    }

    fn lost_in(&mut self, whole: &Expr, braced: bool) {
        let mut ends = Vec::new();
        ends_of(whole, braced, false, None, &mut ends);
        for end in &ends {
            let t = self.types.of(end.expr).clone();
            self.ignored_task(end.expr, &t);
        }
        // There is no error in an `Ok(...)`, and beside one a `?` would leave it on its own,
        // with nothing to say what its error would be.
        let all = ends.len();
        ends.retain(|e| !is_call_of(e.expr, "Ok"));
        let offer = ends.len() == all;
        for end in ends {
            let (end, braced) = (end.expr, end.braced);
            let mut t = self.types.of(end).clone();
            // `Err("no")` says nothing of what an `Ok` would hold; the whole of it may.
            if t.has_unknown() {
                t = self.types.of(whole).clone();
            }
            self.lost_result(end, &t, braced, offer);
        }
    }

    /// `braced`: whether a `let` may stand where `expr` does. `offer`: whether a `?` there
    /// would do.
    fn lost_result(&mut self, expr: &Expr, t: &Ty, braced: bool, offer: bool) {
        let Ty::Result(_, err) = t else {
            return;
        };
        // A `Result` whose type isn't fully known already has its own error (C0234).
        if t.has_unknown() {
            return;
        }
        let mut d = Diagnostic::warning(
            "C0238",
            format!("this `{t}` is ignored, so an error in it is lost"),
            expr.span,
        )
        .with_label("nothing uses this result")
        .with_note(format!(
            "pass the error on with `?`, deal with it with `match` or `is Err(e)`, or write `{}` to drop it on purpose",
            if braced { "let _ = ...;" } else { "{ let _ = ...; }" }
        ));
        // `?` is the fix only where it compiles as it stands: in a function that returns a
        // `Result` with the same error type.
        if let Some(Ty::Result(_, ret_err)) = &self.ctx.ret {
            if ret_err == err && offer {
                d = d.with_fix(
                    "pass the error on with `?`",
                    vec![Edit {
                        span: Span::at(expr.span.end),
                        replacement: "?".into(),
                    }],
                );
            }
        }
        self.err(d);
    }

    /// Checks a statement; returns the type of an expression statement, so blocks can tell
    /// when they end in `return`.
    fn stmt(&mut self, s: &Stmt) -> Ty {
        self.value_ctx = false;
        match &s.kind {
            StmtKind::Let {
                mutable,
                scoped,
                pat,
                ty,
                init,
                otherwise,
                ..
            } => {
                // `let ... else`: the `else` is checked before the pattern's names exist,
                // and has to leave (decision 0056).
                if let Some(b) = otherwise {
                    // Nothing is wanted of its value: an `if` or `match` whose every branch
                    // leaves is a block that leaves.
                    if self.block(b, None) != Ty::Never {
                        self.err(
                            Diagnostic::error(
                                "C0256",
                                "the `else` of a `let ... else` can finish, and then the names it guards would have no value",
                                b.span,
                            )
                            .with_label("can reach its end")
                            .with_note("end it with `return`, `break`, `continue`, or a call that never returns, such as `panic(...)`"),
                        );
                    }
                }
                let declared = ty.as_ref().map(|t| self.resolve(t));
                if let (Some(d), Some(written)) = (&declared, ty) {
                    if holds_void(d) {
                        self.err(
                            Diagnostic::error(
                                "C0204",
                                format!("`{d}` would hold `void`"),
                                written.span,
                            )
                            .with_label("there is no value to keep"),
                        );
                    }
                }
                // Its value may be followed (`state.rs`).
                if let (PatternKind::Name(id), Some(e), false) = (&pat.kind, init, *mutable) {
                    if self.written_out(e) {
                        self.state.plain.insert(id.span.start);
                    }
                }
                let followed = match (&pat.kind, init) {
                    (PatternKind::Name(id), Some(e)) => self.follow_let(id, e, declared.is_some()),
                    _ => None,
                };
                let found = match init {
                    Some(e) => {
                        let found = self.value(e, declared.as_ref());
                        if let Some(d) = &declared {
                            self.expect_expr(e, &found, d);
                        }
                        found
                    }
                    None => Ty::Unknown,
                };
                if let (None, Some(e)) = (&declared, init) {
                    self.untyped_literal(e, &found);
                }
                if declared.is_none() && init.is_none() {
                    self.err(
                        Diagnostic::error("C0234", "this `let` has no type and no value", s.span)
                            .with_label("nothing says what it holds")
                            .with_note("as in `let total: int;` or `let total = 0;`"),
                    );
                }
                // `let path = todo();`: nothing says what `path` is, so nothing that uses it
                // is checked until the hole is filled or the `let` is given a type.
                // The same goes for a hole that leaves the value's type open from inside
                // it: `let n = todo() + todo();`, `let first = todo()[0];`.
                let untyped_hole =
                    declared.is_none() && self.hole_leaves_open(&found, init.as_ref(), pat, s.span);
                let ty = if untyped_hole {
                    Ty::Unknown
                } else {
                    declared.unwrap_or_else(|| found.clone())
                };
                if let (Some(key), PatternKind::Name(id), Some(e)) = (followed, &pat.kind, init) {
                    self.followed_let(key, id, e, &found, &ty, *mutable);
                }
                if *scoped {
                    self.check_using(pat, &ty, init.is_some(), s.span);
                }
                // `let _ = Load(id);`: a task started and dropped, like the call alone.
                if let (PatternKind::Wild, Some(e)) = (&pat.kind, init) {
                    self.ignored_task(e, &ty);
                }
                // `let x = 5 else { ... };`: a name matches every value.
                if let (Some(b), PatternKind::Name(id)) = (otherwise, &pat.kind) {
                    if !self.is_case_name(&id.name, &ty) {
                        self.dead_else(s, b);
                    }
                }
                match &pat.kind {
                    PatternKind::Name(id) if !self.is_case_name(&id.name, &ty) => {
                        let kind = if *mutable {
                            LocalKind::Var
                        } else {
                            LocalKind::Let(Span::new(
                                s.span.start as usize,
                                s.span.start as usize + 3,
                            ))
                        };
                        let local = self.declare(&id.name, id.span, ty, kind, None);
                        self.bind(&id.name, local);
                    }
                    _ if otherwise.is_some() => {
                        self.guarded_pattern(pat, &ty, *mutable, s, otherwise.as_deref())
                    }
                    _ => self.binding_pattern(pat, &ty, *mutable),
                }
                if let Some(e) = init {
                    // The names as written: a top-level `let` was declared before this,
                    // when the file's names were collected.
                    let mut names = Vec::new();
                    pattern_name_spans(pat, &mut names);
                    self.let_names.insert((e.span.start, e.span.end), names);
                }
                Ty::Void
            }
            StmtKind::Expr { expr, semi } => {
                let outer = self.stmt_expr.replace(expr.span);
                let t = self.expr(expr, None);
                self.stmt_expr = outer;
                // `Err("x");` on its own: a value nothing takes, of a type nothing says.
                self.whole_value(expr, &t);
                if *semi || !self.dropped_ends(expr) {
                    self.lost_at_end(expr);
                }
                self.ignored_value(expr, &t);
                t
            }
            StmtKind::Item(item) => {
                if let ItemKind::Function(f) = &item.kind {
                    let mut d = Vec::new();
                    let sig = {
                        let r = Resolver {
                            type_names: &self.type_names,
                            names: self.names,
                            declared: &self.syms.capabilities,
                        };
                        symbols::fn_sig(&r, f, false, &self.ctx.generics, &mut d)
                    };
                    self.diags.extend(d);
                    self.check_signature(f, &sig);
                    // Bound first so the function can call itself.
                    self.local_fns.push(sig.clone());
                    let kind = LocalKind::Fn(self.local_fns.len() - 1);
                    let local = self.declare(&sig.name, sig.span, sig.func_ty(), kind, None);
                    self.bind(&sig.name, local);
                    let scope: Vec<String> = (self.ctx.generics.iter())
                        .chain(&sig.generics)
                        .cloned()
                        .collect();
                    let ctx = FnCtx {
                        ret: Some(sig.ret.clone()),
                        keyed: {
                            let mut k = self.ctx.keyed.clone();
                            k.retain(|n| !sig.generics.contains(n));
                            k.extend(self.keyed_in(&scope, &sig));
                            k
                        },
                        wheres: {
                            // What it asks of an outer `T`, the outer function has to say.
                            let mut w = self.ctx.wheres.clone();
                            w.retain(|(n, ..)| !sig.generics.contains(n));
                            w.extend(wheres(f, &sig.generics));
                            w
                        },
                        generics: scope,
                        bounds: {
                            // A local function's own `T` hides an outer `T` and its bounds.
                            let mut b = self.ctx.bounds.clone();
                            b.retain(|(n, _)| !sig.generics.contains(n));
                            b.extend(sig.bounds.iter().cloned());
                            b
                        },
                        uses: self.under_function(f, &sig.uses),
                        state_key: self.ctx.state_key.clone(),
                        frames: {
                            let mut f = self.ctx.frames.clone();
                            f.push(self.follow_local_fn(&sig.name, sig.span));
                            f
                        },
                        ..FnCtx::default()
                    };
                    let saved = std::mem::replace(&mut self.ctx, ctx);
                    // A local function sees the names around it, a borrowed function among
                    // them; it has a name, so it could be kept, and may not use one.
                    self.lambdas.push((self.scopes.len(), None));
                    self.fn_body(f, &sig);
                    let unsure = self.ctx.uses.unsure;
                    self.ctx = saved;
                    self.ctx.uses.unsure |= unsure;
                    if let Some((_, Some(borrowed))) = self.lambdas.pop() {
                        self.err(
                            Diagnostic::error(
                                "C0264",
                                format!(
                                    "the local function `{}` uses `{borrowed}`, which is borrowed",
                                    sig.name
                                ),
                                f.name.span,
                            )
                            .with_label("a local function can be kept, and a borrowed function can't")
                            .with_note(format!(
                                "give `{}` a parameter for it and pass `{borrowed}` in, or use a lambda where it is called",
                                sig.name
                            )),
                        );
                    }
                }
                Ty::Void
            }
        }
    }

    /// A pattern in `let`, `foreach` or `eval` must match every value.
    /// The pattern of a `let ... else`: it may fail, since the `else` leaves when it does,
    /// but a pattern that can't fail makes the `else` dead (warning C0257, with a fix that
    /// removes it).
    fn guarded_pattern(
        &mut self,
        pat: &Pattern,
        ty: &Ty,
        mutable: bool,
        s: &Stmt,
        otherwise: Option<&Block>,
    ) {
        let before = self.diags.len();
        let saved = std::mem::replace(&mut self.bind_mutable, mutable);
        let p = self.pattern(pat, ty);
        self.bind_mutable = saved;
        if self.diags.len() > before {
            return;
        }
        let missing = exhaust::missing_patterns(std::slice::from_ref(&p), ty, self, 1);
        if self.matches_too_large(pat.span) || !missing.patterns.is_empty() {
            return;
        }
        if let Some(b) = otherwise {
            self.dead_else(s, b);
        }
    }

    /// Warning C0257: a `let ... else` whose pattern can't fail, with a fix that removes the
    /// `else`, from the end of the value to the end of the block.
    fn dead_else(&mut self, s: &Stmt, b: &Block) {
        let start = match &s.kind {
            StmtKind::Let { init: Some(e), .. } => e.span.end,
            _ => b.span.start,
        };
        let dead = Span {
            start,
            end: b.span.end,
        };
        self.diags.push(
            Diagnostic::warning(
                "C0257",
                "this pattern matches every value, so the `else` never runs",
                b.span,
            )
            .with_label("never runs")
            .with_certain_fix(
                "remove the `else`",
                vec![Edit {
                    span: dead,
                    replacement: String::new(),
                }],
            ),
        );
    }

    fn binding_pattern(&mut self, pat: &Pattern, ty: &Ty, mutable: bool) {
        let before = self.diags.len();
        let saved = std::mem::replace(&mut self.bind_mutable, mutable);
        let p = self.pattern(pat, ty);
        self.bind_mutable = saved;
        if self.diags.len() > before {
            return;
        }
        let missing = exhaust::missing_patterns(std::slice::from_ref(&p), ty, self, 1);
        if self.matches_too_large(pat.span) {
            return;
        }
        if let Some(m) = missing.patterns.first() {
            let only_later =
                exhaust::missing_patterns(std::slice::from_ref(&p), ty, &exhaust::AsToday(self), 1)
                    .patterns
                    .is_empty();
            let mut d = Diagnostic::error(
                    "C0226",
                    format!(
                        "this pattern doesn't match every value: `{}` isn't handled",
                        exhaust::render(m, true)
                    ),
                    pat.span,
                )
                .with_note("for a pattern that can fail, add an `else` that leaves (`let Some(x) = value else { return ...; };`), or use `if (x is Pattern)` or `match`");
            if only_later {
                d = d.with_note(MAY_GROW);
            }
            self.err(d);
        }
    }

    /// Assignments and `++`/`--` are statements (spec chapter 1); reject them as values.
    /// Returns true if it reported one.
    fn statement_only(&mut self, e: &Expr) -> bool {
        let bad = matches!(e.kind, ExprKind::Assign { .. } | ExprKind::IncDec { .. });
        if bad {
            self.err(
                Diagnostic::error(
                    "C0212",
                    "an assignment or `++`/`--` can't be used as a value",
                    e.span,
                )
                .with_label("make this its own statement"),
            );
        }
        bad
    }

    // ------------------------------------------------------------------ expressions

    /// Records what the code around wanted at `span`, when it says. Not inlined: `expr` is
    /// on the stack once for each level of nesting, and its frame stays small.
    #[inline(never)]
    fn note_expected(&mut self, span: Span, expected: Option<&Ty>) {
        if let Some(t) = expected.filter(|t| !t.is_vague() && !t.has_unknown()) {
            self.types.3.insert((span.start, span.end), t.clone());
        }
    }

    fn expr(&mut self, e: &Expr, expected: Option<&Ty>) -> Ty {
        if self.errors > MAX_ERRORS {
            return Ty::Unknown;
        }
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.depth -= 1;
            if !self.diags.iter().any(|d| d.code == "C0118") {
                self.err(Diagnostic::error(
                    "C0118",
                    "this expression is too deeply nested to check",
                    e.span,
                ));
            }
            return Ty::Unknown;
        }
        // Is this the callee or the argument that may be a borrowed function (chapter 3)?
        let lent = self.lending == Some((e.span.start, e.span.end));
        if lent {
            self.lending = None;
        }
        self.note_expected(e.span, expected);
        let mut t = self.expr_inner(e, expected);
        self.depth -= 1;
        self.mention(e, &t, lent);
        if let (Ty::Func(..), Some(wanted)) = (&t, expected) {
            t = self.as_tool(e, t, wanted);
        }
        // A type is copied wherever it is used, and `(a, a)` doubles one: thirty lines of
        // that would be a type of a billion parts. Stop long before it costs anything.
        let parts = t.parts_up_to(MAX_TYPE_PARTS);
        if parts > SMALL_TYPE_PARTS {
            self.type_parts += parts;
        }
        if parts > MAX_TYPE_PARTS || self.type_parts > MAX_FILE_TYPE_PARTS {
            if !self.diags.iter().any(|d| d.code == "C0118") {
                let label = if parts > MAX_TYPE_PARTS {
                    format!("its type has more than {MAX_TYPE_PARTS} parts")
                } else {
                    format!(
                        "its type has {parts} parts, and the large types in this file now come to more than {MAX_FILE_TYPE_PARTS}"
                    )
                };
                self.err(
                    Diagnostic::error(
                        "C0118",
                        "the type of this expression is too large to check",
                        e.span,
                    )
                    .with_label(label)
                    .with_note("give the repeated part a name: a record holds it once"),
                );
            }
            return Ty::Unknown;
        }
        // `Maybe.Nothing` says nothing about `T`: take it from what's expected here, as
        // `None` does.
        if let (Ty::Named(n, args), Some(Ty::Named(m, wanted))) = (&t, expected) {
            if n == m && args.len() == wanted.len() && args.contains(&Ty::Unknown) {
                let filled = args
                    .iter()
                    .zip(wanted)
                    .map(|(a, w)| {
                        if *a == Ty::Unknown {
                            w.clone()
                        } else {
                            a.clone()
                        }
                    })
                    .collect();
                t = Ty::Named(n.clone(), filled);
            }
        }
        self.types.0.insert((e.span.start, e.span.end), t.clone());
        // What this place wants, where the code around it says: `settle` fills a type
        // left part open from it.
        if let Some(w) = expected {
            if !w.has_unknown() && !matches!(w, Ty::Never | Ty::Void) {
                self.wants
                    .entry((e.span.start, e.span.end))
                    .or_insert_with(|| w.clone());
            }
        }
        t
    }

    fn expr_inner(&mut self, e: &Expr, expected: Option<&Ty>) -> Ty {
        match &e.kind {
            ExprKind::Lit(lit) => self.lit(lit, expected, e.span, false),
            ExprKind::Name(id) => self.name(id, expected),
            ExprKind::This => match &self.ctx.self_ty {
                Some(t) => {
                    let t = t.clone();
                    self.touch_this(None, e.span);
                    t
                }
                None => {
                    let message = if self.ctx.in_static {
                        "`this` doesn't exist in a static method"
                    } else {
                        "`this` only exists inside a type's methods"
                    };
                    self.err(
                        Diagnostic::error("C0221", message, e.span).with_label("no `this` here"),
                    );
                    Ty::Unknown
                }
            },
            ExprKind::Field { base, name } => {
                // `Std.Json.Json.Write(x)`: a namespace's type written in full, which the
                // file has to have opened all the same (decision 0081). It used to check
                // as an unknown name and then fail to build.
                if let Some((ns, type_name)) = self.std_in_full(e) {
                    self.locals
                        .names
                        .push((name.span, Named::Type(type_name.clone())));
                    if !self.opened_std.contains(&ns.file) {
                        self.needs_using(ns, &type_name, e.span);
                        return Ty::Unknown;
                    }
                    return Ty::TypeName(type_name);
                }
                // `Std.Json.Nope`, and `Std.Json` by itself where a value goes: a namespace
                // the language has, and nothing of it. Each used to check as an unknown
                // member, without a word, and then fail to build (decision 0081's hole,
                // left open for a name the namespace doesn't have).
                if !self.shadowed("Std") {
                    let std_ns_of = |e: &Expr| match &e.kind {
                        ExprKind::Field { base, name } if matches!(&base.kind, ExprKind::Name(id) if id.name == "Std") =>
                        {
                            let path = format!("Std.{}", name.name);
                            std_ns::NAMESPACES.iter().find(|ns| ns.path == path)
                        }
                        _ => None,
                    };
                    if let Some(ns) = std_ns_of(base) {
                        let mut d = Diagnostic::error(
                            "C0203",
                            format!("`{}` has no `{}`", ns.path, name.name),
                            name.span,
                        )
                        .with_label(format!("not in `{}`", ns.path));
                        if let Some(near) = symbols::suggest(&name.name, ns.names.iter().copied()) {
                            d = d.with_note(format!("did you mean `{near}`?"));
                        } else if let Some(other) = std_ns::declaring(&name.name) {
                            d = d.with_note(format!("`{}` is in `{}`", name.name, other.path));
                        }
                        self.err(d);
                        return Ty::Unknown;
                    }
                    if let Some(ns) = std_ns_of(e) {
                        self.err(
                            Diagnostic::error(
                                "C0207",
                                format!("`{}` is a namespace, not a value", ns.path),
                                e.span,
                            )
                            .with_label("a namespace")
                            .with_note(format!(
                                "open it with `using {};` and name what it holds: {}",
                                ns.path,
                                ns.names
                                    .iter()
                                    .map(|n| format!("`{n}`"))
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )),
                        );
                        return Ty::Unknown;
                    }
                }
                if let Some(full) = self.written_in_full(e) {
                    if let Some(c) = self.syms.consts.get(&full) {
                        return c.ty.clone();
                    }
                    // For editors: the last part of the name is where it is used.
                    let named = match self.syms.funcs.contains_key(&full) {
                        true => Named::Func(full.clone()),
                        false => Named::Type(full.clone()),
                    };
                    self.locals.names.push((name.span, named));
                    return match self.syms.funcs.get(&full).cloned() {
                        Some(f) => self.as_value(&f, name.span),
                        None => {
                            self.note_type(&full);
                            Ty::TypeName(full)
                        }
                    };
                }
                if self.kept_in_full(e) {
                    return Ty::Unknown;
                }
                if self.is_math(base) {
                    return match name.name.as_str() {
                        "PI" | "E" => Ty::Double,
                        _ => self.math_unknown(name),
                    };
                }
                if self.is_std(base, "Assert") {
                    let known = stdlib::ASSERT.contains(&name.name.as_str());
                    self.err(
                        Diagnostic::error(
                            if known { "C0207" } else { "C0203" },
                            if known {
                                format!("`Assert.{}` has to be called", name.name)
                            } else {
                                format!("`Assert` has no member `{}`", name.name)
                            },
                            e.span,
                        )
                        .with_label("not a value"),
                    );
                    return Ty::Unknown;
                }
                if self.is_std(base, "Console") {
                    return self.console_member(name, e.span);
                }
                if self.is_std(base, "Log") {
                    return self.log_member(name, e.span);
                }
                // `Task.All` and `Task.Race` are called; they aren't values (review of M5).
                if self.is_std(base, "Task") {
                    let known = ["All", "Race"].contains(&name.name.as_str());
                    self.err(
                        Diagnostic::error(
                            if known { "C0207" } else { "C0203" },
                            if known {
                                format!("`Task.{}` has to be called", name.name)
                            } else {
                                format!("`Task` has no member `{}`", name.name)
                            },
                            e.span,
                        )
                        .with_label("not a value"),
                    );
                    return Ty::Unknown;
                }
                if let Some(sig) = self.ext_static(base, &name.name) {
                    self.reach_added_static(base, name);
                    return self.as_value(&sig, name.span);
                }
                if self.built_type_member(base, name) {
                    return Ty::Unknown;
                }
                let bt = self.receiver(base);
                // `todo().Name`: a hole with nothing to say its type stops things here.
                if bt.is_vague() && self.holes.contains(&base.span) {
                    return Ty::Never;
                }
                self.member(&bt, name)
            }
            ExprKind::OptField { base, name, op } => {
                self.optional_on_a_name(base);
                let bt = self.receiver(base);
                match bt {
                    Ty::Option(inner) => match self.member(&inner, name) {
                        t @ Ty::Option(_) => {
                            self.optional_members.insert((e.span.start, e.span.end));
                            t
                        }
                        t => Ty::Option(Box::new(t)),
                    },
                    t if t.is_vague() => Ty::Unknown,
                    t => {
                        let t = self.not_optional(t, *op, base.span);
                        self.member(&t, name)
                    }
                }
            }
            ExprKind::Generic { base, args } => {
                for a in args {
                    self.resolve(a);
                }
                // `Box<int>` before a dot is still the type `Box`: `Box<int>.Zero()`.
                let before = self.other_errors();
                match self.value(base, expected) {
                    Ty::TypeName(n) => {
                        let takes = self.def(&n).map(|d| d.generics.len());
                        match takes.filter(|takes| *takes != args.len()) {
                            Some(takes) => {
                                self.takes_types(&n, takes, args.len(), base.span);
                                Ty::Unknown
                            }
                            None => Ty::TypeName(n),
                        }
                    }
                    t => {
                        if self.other_errors() == before {
                            self.types_on_a_value(base, &t, args.len(), e.span);
                        }
                        Ty::Unknown
                    }
                }
            }
            ExprKind::Call { callee, args } => self.call(callee, args, expected, e.span),
            ExprKind::Index { base, index } => {
                let bt = self.value(base, None);
                // `todo()[0]`: nothing says what is indexed, and the hole stops things.
                if bt.is_vague() && self.holes.contains(&base.span) {
                    self.value(index, None);
                    return Ty::Never;
                }
                // `[:][1]`: what is indexed has to say what it holds.
                self.open_type(base, &bt);
                // `Many()[0]`, where `Many` is `async`: a task, not what it gives. It used to
                // pass, and the build then refused it, or said nothing (the fuzzer's seed 510).
                if let Ty::Task(inner) = &bt {
                    self.value(index, None);
                    self.err(
                        Diagnostic::error(
                            "C0204",
                            format!("a task of `{inner}` can't be indexed"),
                            base.span,
                        )
                        .with_label("`await` it for what it gives")
                        .with_certain_fix(
                            "await it",
                            vec![Edit {
                                span: base.span,
                                replacement: format!(
                                    "(await {})",
                                    self.src
                                        .get(
                                            (base.span.start - self.base) as usize
                                                ..(base.span.end - self.base) as usize
                                        )
                                        .unwrap_or("")
                                ),
                            }],
                        ),
                    );
                    return Ty::Unknown;
                }
                let is_range = matches!(index.kind, ExprKind::Range { .. });
                match bt {
                    Ty::Buffer(t) => {
                        if !is_range {
                            let it = self.value(index, Some(&Ty::Int));
                            self.expect_expr(index, &it, &Ty::Int);
                            *t
                        } else {
                            let it = self.value(index, Some(&stdlib::range()));
                            self.expect_int_range(index.span, &it);
                            Ty::Buffer(t)
                        }
                    }
                    Ty::List(t) => {
                        if !is_range {
                            let it = self.value(index, Some(&Ty::Int));
                            self.expect_expr(index, &it, &Ty::Int);
                            *t
                        } else {
                            let it = self.value(index, Some(&stdlib::range()));
                            self.expect_int_range(index.span, &it);
                            Ty::List(t)
                        }
                    }
                    Ty::Map(k, v) => {
                        let it = self.value(index, Some(&k));
                        self.expect_expr(index, &it, &k);
                        *v
                    }
                    // `text[i]` is a string of one UTF-16 unit, and `text[a..b]` is
                    // `text.Slice(a..b)` (decision 0042). Without a type here, nothing done
                    // to either was checked: `text[0].Count`, `bytes[0] = text[0]`, a slice
                    // returned as a `List<string>`.
                    // `panic("x")[i]`: what never arrives is never indexed.
                    Ty::Never => {
                        self.value(index, None);
                        Ty::Never
                    }
                    Ty::Str if !is_range => {
                        let it = self.value(index, Some(&Ty::Int));
                        self.expect_expr(index, &it, &Ty::Int);
                        Ty::Str
                    }
                    Ty::Str => {
                        let it = self.value(index, Some(&stdlib::range()));
                        self.expect_int_range(index.span, &it);
                        Ty::Str
                    }
                    Ty::Set(_) | Ty::Deque(_) => {
                        self.value(index, None);
                        self.err(
                            Diagnostic::error("C0204", format!("`{bt}` can't be indexed"), e.span)
                                .with_label("has no positions to index")
                                .with_note(
                                    "loop over it with `foreach`, or copy it with `ToList()`",
                                ),
                        );
                        Ty::Unknown
                    }
                    t => {
                        self.value(index, None);
                        if t.is_numeric()
                            || matches!(
                                t,
                                Ty::Bool
                                    | Ty::Func(..)
                                    | Ty::Tuple(_)
                                    | Ty::Void
                                    | Ty::TypeName(_)
                                    | Ty::Option(_)
                                    | Ty::Result(..)
                            )
                            || matches!(&t, Ty::Named(n, _) if self.def(n).is_some())
                            || matches!(t, Ty::Param(_))
                        {
                            self.err(
                                Diagnostic::error("C0204", format!("can't index `{t}`"), base.span)
                                    .with_label("not a list, a map, a string or a buffer"),
                            );
                        }
                        Ty::Unknown
                    }
                }
            }
            ExprKind::Unary { op, expr } => match op {
                UnOp::Neg => {
                    // `-2147483648` fits in an int even though `2147483648` doesn't.
                    if let ExprKind::Lit(lit @ Lit::Int { .. }) = &expr.kind {
                        self.statement_only(expr);
                        let t = self.lit(lit, expected.filter(|t| t.is_numeric()), expr.span, true);
                        // The number has this type too: a part with no type recorded
                        // reads as one nothing could type (`Err(-1)`, fuzz seed 31).
                        self.types
                            .0
                            .insert((expr.span.start, expr.span.end), t.clone());
                        return t;
                    }
                    let t = self.value(expr, expected.filter(|t| t.is_numeric()));
                    // `-todo()` with nothing to say what number: the hole stops things.
                    if t.is_vague() && self.holes.contains(&expr.span) {
                        return Ty::Never;
                    }
                    if !t.is_numeric() && !t.is_vague() {
                        self.err(Diagnostic::error(
                            "C0204",
                            format!("`-` needs a number, found `{t}`"),
                            expr.span,
                        ));
                    }
                    t
                }
                UnOp::Not => {
                    // Names bound by `is` under `!` are bound when it does NOT match: drop them.
                    let mark = self.is_bindings.len();
                    let t = self.value(expr, Some(&Ty::Bool));
                    self.is_bindings.truncate(mark);
                    self.expect_expr(expr, &t, &Ty::Bool);
                    Ty::Bool
                }
            },
            ExprKind::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, expected),
            ExprKind::Assign { op, target, value } => {
                if *op == AssignOp::Set && self.assigned_undeclared(target, value) {
                    return Ty::Void;
                }
                let tt = self.assign_target(target);
                let before = match &target.kind {
                    ExprKind::Name(id) => self.assigning.replace(id.name.clone()),
                    _ => self.assigning.take(),
                };
                let vt = self.value(value, Some(&tt));
                self.assigning = before;
                match op {
                    AssignOp::Set => self.expect_expr(value, &vt, &tt),
                    // `s += x` joins anything that can be printed, once its type is whole.
                    AssignOp::Add if tt == Ty::Str => self.whole_value(value, &vt),
                    _ if !tt.is_vague() && !tt.is_numeric() => {
                        let sym = match op {
                            AssignOp::Add => "+=",
                            AssignOp::Sub => "-=",
                            AssignOp::Mul => "*=",
                            AssignOp::Div => "/=",
                            _ => "%=",
                        };
                        self.err(Diagnostic::error(
                            "C0204",
                            format!("`{sym}` needs a number, but this is `{tt}`"),
                            target.span,
                        ));
                    }
                    _ => self.expect_expr(value, &vt, &tt),
                }
                Ty::Void
            }
            ExprKind::IncDec { target, .. } => {
                let tt = self.assign_target(target);
                if !tt.is_vague() && !tt.is_integer() {
                    self.err(Diagnostic::error(
                        "C0204",
                        format!("`++` and `--` need an integer, found `{tt}`"),
                        target.span,
                    ));
                }
                Ty::Void
            }
            ExprKind::Try(inner) => {
                let t = self.value(inner, None);
                // `None?`, `Err([])?`: what comes out has to have a type.
                self.open_type(inner, &t);
                // In the entry file's statements a `?` ends the program and shows what it met
                // (decision 0094), which a function can't be (review of 20 December 2026).
                if self.ctx.ret.is_none()
                    && self.ctx.top_level
                    && !self.ctx.infer_returns
                    && self.role == Role::Entry
                {
                    // Only what it shows: a `Result`'s error, and of a `None` nothing at all
                    // (review of 21 December 2026: `Result<Func<int, int>, string>` was refused).
                    // (Asked of `Option<E>`, since what is asked about is a type's parts.)
                    let shown = match &t {
                        Ty::Result(_, failed) => Some(Ty::Option(failed.clone())),
                        _ => None,
                    };
                    if let Some(inner_what) = shown
                        .and_then(|failed| self.holds_unprintable(&failed, true, &mut Vec::new()))
                    {
                        self.err(
                            Diagnostic::error(
                                "C0214",
                                format!("a `?` here ends the program and shows what it met, and the error of `{t}` holds {inner_what}, which can't be shown"),
                                e.span,
                            )
                            .with_label("its `Err` couldn't be shown")
                            .with_note("use `match` here, or `.MapErr(...)` to an error that can be shown"),
                        );
                    }
                }
                match t {
                    Ty::Option(v) => {
                        self.may_leave(e.span, None);
                        *v
                    }
                    Ty::Result(v, failed) => {
                        self.may_leave(e.span, Some(*failed));
                        *v
                    }
                    t if t.is_vague() => Ty::Unknown,
                    t => {
                        self.err(
                            Diagnostic::error(
                                "C0214",
                                format!("`?` needs an Option or a Result, found `{t}`"),
                                e.span,
                            )
                            .with_label("nothing to return early"),
                        );
                        t
                    }
                }
            }
            ExprKind::Await(inner) => {
                self.may_await(Span::new(e.span.start as usize, e.span.start as usize + 5));
                let t = self.value(inner, None);
                self.await_ty(t, inner.span)
            }
            ExprKind::If {
                cond,
                then,
                otherwise,
            } => {
                let bindings = self.condition(cond);
                self.push();
                for (n, l) in bindings {
                    self.bind(&n, l);
                }
                let Some(o) = otherwise else {
                    // (Its value goes nowhere, and still has to be a whole one.)
                    let tt = self.expr(then, expected);
                    self.open_type(then, &tt);
                    self.pop();
                    return Ty::Void;
                };
                // A literal branch takes the other branch's numeric type: `if (c) a else 0`.
                // A literal names nothing, so it can be checked outside the `then` scope.
                if expected.is_none() && literal_rank(then) > literal_rank(o) {
                    self.pop();
                    let ot = self.expr(o, None);
                    let tt = self.expr(then, ot.is_numeric().then_some(&ot));
                    return self.join(&[(tt, then.span), (ot, o.span)], None);
                }
                let tt = self.expr(then, expected);
                self.pop();
                let hint = match expected {
                    None if literal_rank(o) > 0 && tt.is_numeric() => Some(&tt),
                    _ => expected,
                };
                let ot = self.expr(o, hint);
                self.join(&[(tt, then.span), (ot, o.span)], expected)
            }
            ExprKind::Match { scrutinee, arms } => self.match_expr(e, scrutinee, arms, expected),
            ExprKind::Block(b) => self.block(b, expected),
            ExprKind::While { cond, body } => {
                let bindings = self.header(|c| c.condition(cond));
                self.push();
                for (n, l) in bindings {
                    self.bind(&n, l);
                }
                self.loop_body(body);
                self.pop();
                // `while (true)` with no `break` never finishes, like Rust's `loop`.
                if matches!(cond.kind, ExprKind::Lit(Lit::Bool(true))) && !breaks_out(body) {
                    Ty::Never
                } else {
                    Ty::Void
                }
            }
            ExprKind::For {
                init,
                cond,
                step,
                body,
            } => {
                self.push();
                self.header(|c| {
                    if let Some(s) = init {
                        c.stmt(s);
                    }
                    if let Some(cond) = cond {
                        let t = c.value(cond, Some(&Ty::Bool));
                        c.expect_ty(cond.span, &t, &Ty::Bool);
                    }
                    if let Some(s) = step {
                        c.stmt_expr(s);
                    }
                });
                self.loop_body(body);
                self.pop();
                // `for (;;)` with no `break` never finishes.
                if cond.is_none() && !breaks_out(body) {
                    Ty::Never
                } else {
                    Ty::Void
                }
            }
            ExprKind::Foreach {
                pat,
                iter,
                body,
                is_await,
            } => {
                if *is_await {
                    self.may_await(Span::new(e.span.start as usize, e.span.start as usize + 5));
                }
                let it = self.header(|c| c.value(iter, None));
                self.doubt_loop(e.span, pat.span, iter.span, &it);
                self.whole_value(iter, &it);
                // `await foreach` pulls a stream's items; a plain `foreach` can't (0060).
                let elem = match (*is_await, &it) {
                    (true, Ty::Stream(t)) => (**t).clone(),
                    (true, t) => {
                        if !t.is_vague() && *t != Ty::Never {
                            self.err(
                                Diagnostic::error(
                                    "C0223",
                                    format!("`await foreach` needs a stream, found `{t}`"),
                                    iter.span,
                                )
                                .with_note("a collection that is already here is looped over with `foreach`"),
                            );
                        }
                        Ty::Unknown
                    }
                    (false, Ty::Stream(t)) => {
                        let start = e.span.start;
                        self.err(
                            Diagnostic::error(
                                "C0223",
                                "a stream is looped over with `await foreach`",
                                iter.span,
                            )
                            .with_label("its items arrive over time")
                            .with_certain_fix(
                                "add `await`",
                                vec![Edit {
                                    span: Span::new(start as usize, start as usize),
                                    replacement: "await ".into(),
                                }],
                            ),
                        );
                        (**t).clone()
                    }
                    (false, t) => self.elem_ty(t),
                };
                if !*is_await
                    && !matches!(it, Ty::Stream(_))
                    && (it.is_numeric()
                        || matches!(
                            it,
                            Ty::Bool
                                | Ty::Func(..)
                                | Ty::TypeName(_)
                                | Ty::Tuple(_)
                                | Ty::Option(_)
                                | Ty::Result(..)
                        )
                        || self.never_iterable(&it))
                {
                    self.err(Diagnostic::error(
                        "C0223",
                        format!("`foreach` needs a collection, found `{it}`"),
                        iter.span,
                    ));
                } else if !*is_await && it == Ty::Void {
                    // `foreach (x in xs.Sort())`: the call changes the list and gives
                    // nothing back.
                    let mut d = Diagnostic::error(
                        "C0223",
                        "`foreach` needs a collection, and this gives nothing back",
                        iter.span,
                    )
                    .with_label("this is `void`");
                    // `xs.Sort()`, `xs.SortBy(...)`: a method called on something.
                    let on_value = matches!(
                        &iter.kind,
                        ExprKind::Call { callee, .. } if matches!(callee.kind, ExprKind::Field { .. })
                    );
                    if on_value {
                        d = d.with_note(
                            "a method like `Sort` or `SortBy` changes the list it's called on: call it first, then loop over the list",
                        );
                    }
                    self.err(d);
                }
                self.push();
                self.binding_pattern(pat, &elem, false);
                self.loop_body(body);
                self.pop();
                if !*is_await && matches!(it, Ty::List(_)) {
                    self.list_changed_in_loop(iter, body);
                }
                Ty::Void
            }
            ExprKind::Yield(value) => {
                match self.ctx.yields.clone() {
                    Some(item) => {
                        let t = self.value(value, Some(&item));
                        self.expect_expr(value, &t, &item);
                    }
                    None => {
                        self.value(value, None);
                        let at = Span::new(e.span.start as usize, e.span.start as usize + 5);
                        let note = if self.ctx.fn_name.is_some() && self.ctx.ret.is_some() {
                            "a function gives a stream when it is written `async Stream<T>`; this one isn't"
                        } else {
                            "a stream comes from an `async Stream<T>` function; a lambda that awaits gives a task, and the program's statements give nothing"
                        };
                        self.err(
                            Diagnostic::error(
                                "C0260",
                                "`yield` belongs in an `async Stream<T>` function",
                                at,
                            )
                            .with_label("nothing here makes a stream")
                            .with_note(note),
                        );
                    }
                }
                Ty::Void
            }
            ExprKind::Return(value) => {
                let ret = self.ctx.ret.clone();
                match (value, ret) {
                    (Some(v), Some(r)) => {
                        let t = self.value(v, Some(&r));
                        if r == Ty::Void {
                            if !t.is_vague() && t != Ty::Void && t != Ty::Never {
                                self.err(Diagnostic::error(
                                    "C0213",
                                    "this returns `void`, so `return` takes no value",
                                    v.span,
                                ));
                            }
                        } else {
                            self.expect_expr(v, &t, &r);
                        }
                    }
                    (Some(v), None) => {
                        let t = self.value(v, None);
                        if self.ctx.infer_returns {
                            self.returns.push((t, v.span, literal_rank(v)));
                        } else {
                            self.err(
                                Diagnostic::error(
                                    "C0213",
                                    "`return` can't carry a value here",
                                    v.span,
                                )
                                .with_label("nothing receives this")
                                .with_note(
                                    "top-level code, tests and initialisers return nothing; to set the exit code, return an `int` from `int Main()`",
                                ),
                            );
                        }
                    }
                    (None, Some(r)) if r != Ty::Void && !r.is_vague() => {
                        let mut d = Diagnostic::error(
                            "C0213",
                            format!("this returns `{r}`, so `return` needs a value"),
                            e.span,
                        )
                        .with_label("missing value");
                        if succeeds_with_nothing(&r) {
                            d = d.with_certain_fix(
                                "say that it worked",
                                vec![Edit {
                                    span: e.span,
                                    replacement: "return Ok(())".into(),
                                }],
                            );
                        }
                        self.err(d);
                    }
                    (None, None) if self.ctx.infer_returns => {
                        self.returns.push((Ty::Void, e.span, 0))
                    }
                    _ => {}
                }
                Ty::Never
            }
            ExprKind::Break | ExprKind::Continue => {
                let word = if matches!(e.kind, ExprKind::Break) {
                    "break"
                } else {
                    "continue"
                };
                if self.ctx.in_header {
                    self.err(
                        Diagnostic::error(
                            "C0230",
                            format!("`{word}` in a loop's condition, step or range"),
                            e.span,
                        )
                        .with_label("not allowed here")
                        .with_note("which loop it would leave is unclear, so, as in Rust, only a loop's body can use `break` and `continue`"),
                    );
                } else if self.ctx.loops == 0 {
                    self.err(
                        Diagnostic::error("C0230", format!("`{word}` outside a loop"), e.span)
                            .with_label("no loop to leave here"),
                    );
                }
                Ty::Never
            }
            ExprKind::Lambda { params, body } => {
                let before = self.late.len();
                let t = self.lambda(params, body, expected);
                for l in &mut self.late[before..] {
                    l.lambda.get_or_insert(e.span);
                }
                t
            }
            ExprKind::List(items) => {
                // An element type that isn't known yet (`T` of the function being called)
                // decides nothing: the items do.
                let elem_expected = match expected {
                    Some(Ty::List(t)) if !t.has_unknown() => Some((**t).clone()),
                    _ => None,
                };
                let inferred = elem_expected.is_none();
                let mut elem = elem_expected;
                // Without an expected type, the item that decides the type most strongly goes
                // first, so `[0, a]` and `[1, 2.5]` take `a`'s type and `double`.
                let mut order: Vec<usize> = (0..items.len()).collect();
                if elem.is_none() {
                    if let Some(first) = order
                        .iter()
                        .copied()
                        .min_by_key(|&i| literal_rank(&items[i]))
                    {
                        order.retain(|&i| i != first);
                        order.insert(0, first);
                    }
                }
                for i in order {
                    let item = &items[i];
                    let t = self.value(item, elem.as_ref());
                    // `[()]`, `[Log("x")]`: there is nothing to keep.
                    if t == Ty::Void {
                        self.err(
                            Diagnostic::error("C0204", "a list can't hold `void`", item.span)
                                .with_label("this gives no value"),
                        );
                    }
                    match &elem {
                        // `[() => 1, Now]`: a list of functions nobody gave a type needs
                        // what any of them does, as two branches do.
                        Some(Ty::Func(ps, ret, a))
                            if inferred
                                && matches!(&t, Ty::Func(..))
                                && self.assignable_as(
                                    &t,
                                    elem.as_ref().unwrap(),
                                    CapsRule::Ignored,
                                ) =>
                        {
                            let Ty::Func(_, _, b) = &t else {
                                unreachable!()
                            };
                            let both = Ty::Func(ps.clone(), ret.clone(), a.with(b));
                            elem = Some(both.fill_unknown(&t));
                        }
                        Some(et) => {
                            self.expect_expr(item, &t, et);
                            // `[None, Some(1)]`: a later item fills in what the first left open.
                            if et.has_unknown() && self.assignable(&t, et) {
                                elem = Some(et.fill_unknown(&t));
                            }
                        }
                        // `[panic("x"), 1]`: an item that never arrives says nothing
                        // about what the list holds.
                        None if t == Ty::Never => {}
                        None => elem = Some(t),
                    }
                }
                Ty::List(Box::new(elem.unwrap_or(Ty::Unknown)))
            }
            ExprKind::Map(entries) => {
                let (mut kt, mut vt) = match expected {
                    // A part that isn't known yet (`K` of the function called) decides nothing.
                    Some(Ty::Map(k, v)) => (
                        Some((**k).clone()).filter(|t| !t.has_unknown()),
                        Some((**v).clone()).filter(|t| !t.has_unknown()),
                    ),
                    _ => (None, None),
                };
                for (k, v) in entries {
                    let a = self.value(k, kt.as_ref());
                    let b = self.value(v, vt.as_ref());
                    for (part, t) in [(k, &a), (v, &b)] {
                        if *t == Ty::Void {
                            self.err(
                                Diagnostic::error("C0204", "a map can't hold `void`", part.span)
                                    .with_label("this gives no value"),
                            );
                        }
                    }
                    match &kt {
                        Some(t) => self.expect_expr(k, &a, t),
                        None => kt = Some(a),
                    }
                    match &vt {
                        Some(t) => self.expect_expr(v, &b, t),
                        None => vt = Some(b),
                    }
                }
                let made = Ty::Map(
                    Box::new(kt.unwrap_or(Ty::Unknown)),
                    Box::new(vt.unwrap_or(Ty::Unknown)),
                );
                if expected.is_none() {
                    self.check_keys(&made, e.span);
                }
                made
            }
            ExprKind::Tuple(items) => {
                let exp: Option<Vec<Ty>> = match expected {
                    Some(Ty::Tuple(ts)) if ts.len() == items.len() => Some(ts.clone()),
                    _ => None,
                };
                Ty::Tuple(
                    items
                        .iter()
                        .enumerate()
                        .map(|(i, it)| {
                            let t = match exp.as_ref() {
                                Some(ts) => self.part(it, &ts[i]),
                                None => self.value(it, None),
                            };
                            // `(Light, 1)`: a type's name isn't a value to hold.
                            if matches!(t, Ty::TypeName(_)) {
                                self.whole_value(it, &t);
                            }
                            // `((), 1)`, `(Log("x"), 1)`: as in a list, there is nothing to keep.
                            if t == Ty::Void {
                                self.err(
                                    Diagnostic::error(
                                        "C0204",
                                        "a tuple can't hold `void`",
                                        it.span,
                                    )
                                    .with_label("this gives no value"),
                                );
                            }
                            t
                        })
                        .collect(),
                )
            }
            ExprKind::Range { start, end, .. } => {
                // The end that decides the type goes first, so in `0..n` with a `long` n the
                // literal `0` is a `long` too.
                let mut ends: Vec<&Expr> =
                    [start, end].into_iter().flatten().map(|e| &**e).collect();
                ends.sort_by_key(|e| std::cmp::Reverse(literal_rank(e) == 0));
                let mut elem: Option<Ty> = None;
                for en in ends {
                    let want = elem.clone().unwrap_or(Ty::Int);
                    let t = self.value(en, Some(&want));
                    if t.is_vague() || t == Ty::Never {
                        continue;
                    }
                    if !t.is_integer() {
                        let d = Diagnostic::error(
                            "C0204",
                            format!("a range needs integers, found `{t}`"),
                            en.span,
                        );
                        // `[0, ..xs]`, C#'s spread.
                        self.err(match (start, &t) {
                            (None, Ty::List(_)) => d
                                .with_label("nothing is spread into a list")
                                .with_note("lists are joined with `[[0], xs].SelectMany(x => x)`"),
                            _ => d,
                        });
                    } else if let Some(e0) = &elem {
                        if *e0 != t {
                            self.err(
                                Diagnostic::error(
                                    "C0204",
                                    format!(
                                        "both ends of a range need the same type: `{e0}` and `{t}`"
                                    ),
                                    en.span,
                                )
                                .with_label(format!("this is `{t}`")),
                            );
                        }
                    } else {
                        elem = Some(t);
                    }
                }
                Ty::Opaque("Range".into(), vec![elem.unwrap_or(Ty::Int)])
            }
            ExprKind::Is { expr, pat } => {
                let t = self.value(expr, None);
                if t == Ty::Void {
                    self.err(
                        Diagnostic::error("C0204", "there is no value here to match", expr.span)
                            .with_label("this gives no value"),
                    );
                }
                self.whole_value(expr, &t);
                self.push();
                self.pattern(pat, &t);
                let scope = self.scopes.pop().unwrap_or_default();
                self.is_bindings.extend(scope);
                Ty::Bool
            }
            ExprKind::With { base, fields } => {
                if let Some(tool) = self.tool_with(base, fields) {
                    return tool;
                }
                // Both were worked out, and the last one counted (decision 0143).
                for (i, (name, _)) in fields.iter().enumerate() {
                    if fields[..i].iter().any(|(n, _)| n.name == name.name) {
                        self.err(
                            Diagnostic::error(
                                "C0206",
                                format!("`{}` is given twice", name.name),
                                name.span,
                            )
                            .with_label("this `with` has changed it already")
                            .with_note("until `0.2` the last one was the one that counted"),
                        );
                    }
                }
                let bt = self.value(base, None);
                if let Ty::Named(n, _) = &bt {
                    if self.def(n).is_some_and(|d| d.kind != DefKind::Record) {
                        self.err(Diagnostic::error(
                            "C0224",
                            "`with` only works on records",
                            base.span,
                        ));
                    }
                }
                for (name, value) in fields {
                    let ft = self.copied_field(&bt, name);
                    let vt = self.value(value, Some(&ft));
                    self.expect_expr(value, &vt, &ft);
                }
                bt
            }
            ExprKind::Error => Ty::Unknown,
        }
    }

    /// The type of the field that `with { Name = ... }` changes. It is a field of the record's
    /// even where the program gave the type a member of that name (decision 0141), since only a
    /// field is there to be changed.
    fn copied_field(&mut self, base: &Ty, name: &Ident) -> Ty {
        if let Ty::Named(n, targs) = base {
            if let Some(def) = self.def(n).filter(|d| d.kind == DefKind::Record).cloned() {
                let field = def.field(&name.name);
                if let Some(f) = field.filter(|_| def.own.contains(&name.name)) {
                    if self.walled(n).is_none() {
                        return f.ty.subst(&self.type_subst(n, targs));
                    }
                }
                let other = def.property(&name.name).is_some() || def.method(&name.name).is_some();
                if field.is_none() && other {
                    let owner = crate::project::short(n).to_string();
                    let fields: Vec<String> =
                        def.fields.iter().map(|f| format!("`{}`", f.name)).collect();
                    let mut d = Diagnostic::error(
                        "C0203",
                        format!("`{}` isn't a field of `{owner}`", name.name),
                        name.span,
                    )
                    .with_label("`with` changes fields, and this is worked out from them");
                    if !def.opaque && !fields.is_empty() {
                        d = d.with_note(format!("`{owner}` has {}", fields.join(", ")));
                    }
                    self.err(d);
                    return Ty::Unknown;
                }
            }
        }
        self.member(base, name)
    }

    /// Loop bodies and steps are statements.
    fn stmt_expr(&mut self, e: &Expr) {
        let saved = std::mem::replace(&mut self.value_ctx, false);
        self.expr(e, None);
        self.value_ctx = saved;
    }

    /// The type of `if`/`match` branches together. With an expected type, each branch is
    /// checked against it; used as a value without one, the branches must agree.
    fn join(&mut self, branches: &[(Ty, Span)], expected: Option<&Ty>) -> Ty {
        if let Some(exp) = expected {
            for (t, span) in branches {
                if *t != Ty::Never {
                    self.expect_ty(*span, t, exp);
                }
            }
            return exp.clone();
        }
        let mut result: Option<Ty> = None;
        for (t, span) in branches {
            // A branch that is a hole of no known type decides nothing, like one that
            // never finishes.
            if *t == Ty::Never || (t.is_vague() && self.holes.contains(span)) {
                continue;
            }
            match &result {
                None => result = Some(t.clone()),
                Some(r) => {
                    // Two functions: the value may be either, so it needs what either does.
                    if let (Ty::Func(ps, ret, a), Ty::Func(_, _, b)) = (r, t) {
                        if self.assignable_as(t, r, CapsRule::Ignored) {
                            let both = Ty::Func(ps.clone(), ret.clone(), a.with(b));
                            result = Some(both.fill_unknown(t));
                            continue;
                        }
                    }
                    // What one branch leaves open (`None`, `[]`), another may say.
                    if self.assignable(t, r) {
                        result = Some(r.fill_unknown(t));
                        continue;
                    }
                    if self.assignable(r, t) {
                        result = Some(t.fill_unknown(r));
                        continue;
                    }
                    if self.value_ctx {
                        self.err(
                            Diagnostic::error(
                                "C0204",
                                format!("the branches have different types: `{r}` and `{t}`"),
                                *span,
                            )
                            .with_label(format!("this is `{t}`")),
                        );
                    }
                    return Ty::Unknown;
                }
            }
        }
        result.unwrap_or(Ty::Never)
    }

    fn lit(&mut self, lit: &Lit, expected: Option<&Ty>, span: Span, negated: bool) -> Ty {
        match lit {
            // Literals take the expected numeric type: `Money(1999)` for a `long`.
            Lit::Int { text, suffix } => {
                let ty = match (suffix, expected) {
                    (Some('L'), _) => Ty::Long,
                    (_, Some(t)) if t.is_numeric() => t.clone(),
                    _ => Ty::Int,
                };
                self.check_int_range(text, &ty, span, negated);
                ty
            }
            Lit::Float { text, suffix } => {
                let ty = match (suffix, expected) {
                    (Some('f'), _) | (_, Some(Ty::Float)) => Ty::Float,
                    _ => Ty::Double,
                };
                let infinite = match ty {
                    Ty::Float => text.parse::<f32>().is_ok_and(f32::is_infinite),
                    _ => text.parse::<f64>().is_ok_and(f64::is_infinite),
                };
                if infinite {
                    self.err(Diagnostic::error(
                        "C0227",
                        format!("`{text}` is too large for `{ty}`"),
                        span,
                    ));
                }
                ty
            }
            Lit::Bool(_) => Ty::Bool,
            Lit::Unit => Ty::Void,
            Lit::Str(segments) => {
                for (i, s) in segments.iter().enumerate() {
                    if let StrSegment::Expr { expr, format } = s {
                        let t = self.value(expr, None);
                        if let (Some(StrSegment::Text(before)), None) =
                            (i.checked_sub(1).map(|i| &segments[i]), format)
                        {
                            self.dollar_before(before, expr, &t);
                        }
                        self.printable(expr, &t, "print");
                        self.whole_value(expr, &t);
                        if let (Some(spec), false) = (format, t.is_vague()) {
                            if let Err(why) = stdlib::check_format(spec, &t) {
                                self.err(
                                    Diagnostic::error("C0233", why, expr.span)
                                        .with_label("can't be formatted this way"),
                                );
                            }
                        }
                    }
                }
                Ty::Str
            }
        }
    }

    fn check_int_range(&mut self, text: &str, ty: &Ty, span: Span, negated: bool) {
        let (digits, radix) = if let Some(hex) = text.strip_prefix("0x") {
            (hex, 16)
        } else if let Some(bin) = text.strip_prefix("0b") {
            (bin, 2)
        } else {
            (text, 10)
        };
        // A malformed number already has a syntax error (C0103); don't add another.
        if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
            return;
        }
        // `None` now only when it's too big even for a u128.
        let value = u128::from_str_radix(digits, radix).ok();
        let max: u128 = match (ty, negated) {
            (Ty::Byte, false) => 255,
            (Ty::Byte, true) => 0,
            (Ty::Int, false) => i32::MAX as u128,
            (Ty::Int, true) => i32::MAX as u128 + 1,
            (Ty::Long, false) => i64::MAX as u128,
            (Ty::Long, true) => i64::MAX as u128 + 1,
            _ => return,
        };
        if value.is_none_or(|v| v > max) {
            let shown = if negated {
                format!("-{text}")
            } else {
                text.to_string()
            };
            let mut d =
                Diagnostic::error("C0227", format!("`{shown}` doesn't fit in `{ty}`"), span);
            if *ty == Ty::Int && value.is_some_and(|v| v <= i64::MAX as u128) {
                d = d.with_fix(
                    "make it a `long`",
                    vec![Edit {
                        span: Span::at(span.end),
                        replacement: "L".into(),
                    }],
                );
            }
            self.err(d);
        }
    }

    fn name(&mut self, id: &Ident, expected: Option<&Ty>) -> Ty {
        self.note_name(id);
        if let Some(l) = self.lookup_local(&id.name) {
            let t = l.ty.clone();
            self.resolve_as(id.span, Resolved::Local);
            return t;
        }
        if let Some(t) = self.self_member(&id.name) {
            if let Some(r) = self.self_member_kind(&id.name) {
                self.resolve_as(id.span, r);
            }
            return t;
        }
        if let Some(f) = self.func(&id.name).cloned() {
            return self.as_value(&f, id.span);
        }
        if self.def(&id.name).is_some() {
            return Ty::TypeName(self.full(&id.name));
        }
        if let Some(c) = self.constant(&id.name) {
            return c.ty.clone();
        }
        match id.name.as_str() {
            "None" => {
                return match expected {
                    Some(t @ Ty::Option(_)) => t.clone(),
                    _ => Ty::Option(Box::new(Ty::Unknown)),
                }
            }
            "Some" | "Ok" | "Err" => {
                self.err(
                    Diagnostic::error("C0207", format!("`{}` has to be called", id.name), id.span)
                        .with_label("it wraps a value")
                        .with_note(format!("as in `{}(x)`", id.name)),
                );
                return Ty::Unknown;
            }
            _ => {}
        }
        // `panic` with no call: `panic.Print(x)`, `let p = panic;`.
        if id.name == "panic" {
            self.err(
                Diagnostic::error("C0207", "`panic` has to be called", id.span)
                    .with_label("it stops the program")
                    .with_note("as in `panic(\"why\")`"),
            );
            return Ty::Unknown;
        }
        // A standard module on its own: `let c = Console;`, `-Math`. Before a dot it never
        // gets here (`receiver`).
        if STD_VALUES.contains(&id.name.as_str()) && id.name != "panic" {
            self.err(
                Diagnostic::error(
                    "C0207",
                    format!("`{}` is a module, not a value", id.name),
                    id.span,
                )
                .with_label("use one of its members")
                .with_note(format!("as in `{}.Name(...)`", id.name)),
            );
            return Ty::Unknown;
        }
        // A type on its own: `let t = double;`, `F(Bytes)`. Before a dot or called, it
        // never gets here.
        if self.type_word(&id.name) {
            self.err(
                Diagnostic::error(
                    "C0207",
                    format!("`{}` is a type, not a value", id.name),
                    id.span,
                )
                .with_label("a value goes here"),
            );
            return Ty::Unknown;
        }
        if STD_VALUES.contains(&id.name.as_str())
            || PRIMITIVE_NAMES.contains(&id.name.as_str())
            || STD_TYPES.contains(&id.name.as_str())
            || ["List", "Map", "Set", "Option", "Result"].contains(&id.name.as_str())
        {
            return Ty::Unknown;
        }
        // Two namespaces this file opens both have it: neither is chosen.
        if let Some(all) = self.names.and_then(|n| n.several(&id.name, id.span)) {
            self.err(symbols::two_namespaces(&id.name, all, id.span));
            return Ty::Unknown;
        }
        // It exists, and this file can't have it.
        if let Some(unseen) = self.names.and_then(|n| n.unseen(&id.name, id.span)) {
            self.err(symbols::out_of_reach(&id.name, unseen, id.span));
            return Ty::Unknown;
        }
        // A member of the type an `extend` block adds to, where the program didn't declare
        // that type: reached through `this`.
        let added = self.ctx.self_ty.as_ref().and_then(|t| self.syms.ext(t));
        if added.is_some_and(|d| {
            d.method(&id.name).is_some_and(|m| !m.is_static) || d.property(&id.name).is_some()
        }) {
            self.err(
                Diagnostic::error("C0202", format!("unknown name `{}`", id.name), id.span)
                    .with_label("a member of the type this block extends")
                    .with_certain_fix(
                        "write `this.` before it",
                        vec![Edit {
                            span: Span::at(id.span.start),
                            replacement: "this.".into(),
                        }],
                    ),
            );
            return Ty::Unknown;
        }
        if let Some(t) = self.foreign_name(id, expected) {
            return t;
        }
        if id.name == ARGS && self.role != Role::Entry {
            self.err(
                Diagnostic::error("C0202", "unknown name `args`", id.span)
                    .with_label("not declared in this scope")
                    .with_note("only the entry file has `args`, what the program was handed: pass it to a function here as a `List<string>`"),
            );
            return Ty::Unknown;
        }
        // A type's name takes the new one as it is. One that is called made a value, and what
        // makes one now gives a `Result`, so that isn't a change to make for anybody.
        if let Some(mut now) = std_ns::renamed(None, &id.name, id.span) {
            for fix in &mut now.fixes {
                fix.certain = false;
                fix.message.insert_str(fix.message.len() - 1, ".ImportRaw");
                fix.edits
                    .iter_mut()
                    .for_each(|e| e.replacement += ".ImportRaw");
            }
            self.err(now);
            return Ty::Unknown;
        }
        let near = self.nearest_name(&id.name);
        // `Time.Now()` with no `using Std.Time;`: the one thing missing (decision 0077).
        if let Some(ns) = std_ns::declaring(&id.name) {
            self.needs_using(ns, &id.name, id.span);
            return Ty::Unknown;
        }
        let mut d = Diagnostic::error("C0202", format!("unknown name `{}`", id.name), id.span)
            .with_label("not declared in this scope");
        if let Some(s) = near {
            d = d.with_fix(
                format!("change it to `{s}`"),
                vec![Edit {
                    span: id.span,
                    replacement: s,
                }],
            );
        }
        if let Some(names) = self.names {
            d = names.open_hint(d, &id.name, id.span);
        }
        self.err(d);
        Ty::Unknown
    }

    /// The name in scope closest to `name`, for an error about one that isn't.
    fn nearest_name(&self, name: &str) -> Option<String> {
        if !symbols::suggestions_left() {
            return None;
        }
        let mut candidates: Vec<&str> = Vec::new();
        for s in &self.scopes {
            candidates.extend(s.keys().map(String::as_str));
        }
        candidates.extend(self.globals.keys().map(String::as_str));
        // In a project, the names this file can write; in a program of one file, all of
        // its declarations.
        match self.names {
            Some(names) => candidates.extend(names.visible(Span::at(self.base))),
            None => {
                // The library's own functions are no program's to call.
                let own = self.syms.funcs.iter().filter(|f| !std_ns::is_std(f.1.span));
                candidates.extend(own.map(|f| f.0.as_str()));
                candidates.extend(self.syms.types.keys().map(String::as_str));
            }
        }
        if let Some(def) = self.ctx.self_def.as_ref().and_then(|n| self.def(n)) {
            candidates.extend(def.fields.iter().map(|f| f.name.as_str()));
            let methods = def.methods.iter().map(|f| f.name.as_str());
            candidates.extend(methods.filter(|n| !n.starts_with(std_ns::UNSAID)));
        }
        candidates.extend(STD_VALUES.iter().copied());
        // Sorted, so that of two as close the same one is always given.
        candidates.sort_unstable();
        suggest(name, candidates)
    }

    /// Records, for editors, what a name written on its own means here: a local, a
    /// member of the type the code is in, a top-level function or a type, in the order
    /// the checker itself looks. Every path that resolves a bare name calls this once.
    fn note_name(&mut self, id: &Ident) {
        self.note_name_as(id, true);
    }

    /// The same, where `members` says whether it may be a member of the type the code is in.
    fn note_name_as(&mut self, id: &Ident, members: bool) {
        if let Some(l) = self.lookup_local(&id.name) {
            let def = l.def;
            if !def.is_empty() {
                self.locals.uses.push((id.span, def));
            } else if def == Span::at(self.base) && id.name == ARGS {
                self.types.6 = true;
                self.args_uses.push(id.span);
            }
            self.touch_value(id, false);
            return;
        }
        let named = if members && self.self_member(&id.name).is_some() {
            // In an `extend` block of another file than the member's, say.
            if let Some(owner) = self.ctx.self_def.clone() {
                self.reach(&owner, &id.name, id.span);
            }
            if let Some(owner) = self.ctx.self_def.clone() {
                self.note_member(&owner, &id.name);
            }
            self.touch_this(Some(id), id.span);
            self.ctx
                .self_def
                .clone()
                .map(|owner| Named::Member(owner, id.name.clone()))
        } else if self.func(&id.name).is_some() {
            let full = self.full(&id.name);
            self.note_call(full.clone());
            // What JavaScript gives back is made of the type its `extern` says.
            if self.syms.externs.contains_key(&full) {
                if let Some(ret) = self.func(&id.name).map(|f| f.ret.clone()) {
                    self.note_written_type(&ret);
                }
            }
            Some(Named::Func(full))
        } else if self.def(&id.name).is_some() {
            let full = self.full(&id.name);
            self.note_type(&full);
            Some(Named::Type(full))
        } else {
            None
        };
        if let Some(named) = named {
            self.locals.names.push((id.span, named));
        }
    }

    fn resolve_as(&mut self, span: Span, r: Resolved) {
        if self.ctx.self_def.is_some() {
            self.resolved.insert((span.start, span.end), r);
        }
    }

    /// The method `name` of the type the code is in, and that type.
    fn own_method(&self, name: &str) -> Option<(String, FnSig)> {
        let owner = self.ctx.self_def.clone()?;
        let sig = self.method_of(&owner, name)?;
        Some((owner, sig))
    }

    /// A call of it by its bare name with type arguments: `Same<int>(2)`.
    fn own_call(
        &mut self,
        owner: &str,
        sig: &FnSig,
        tys: Vec<Ty>,
        args: &[Arg],
        id: &Ident,
        span: Span,
    ) -> Ty {
        let subst = match &self.ctx.self_ty {
            Some(Ty::Named(n, targs)) if n == owner => self.type_subst(n, targs),
            _ => Vec::new(),
        };
        self.call_sig(sig, &subst, Some(&tys), args, &id.name, span)
    }

    /// What kind of member of the current type `name` is, if it is one.
    fn self_member_kind(&self, name: &str) -> Option<Resolved> {
        let def = self.def(self.ctx.self_def.as_ref()?)?;
        if def.seen_field(name).is_some() {
            return Some(Resolved::Field);
        }
        if def.property(name).is_some() || self.inherited_property(def, name).is_some() {
            return Some(Resolved::Member);
        }
        let m = self.method_of(&def.name, name)?;
        Some(if m.is_static {
            Resolved::Static
        } else {
            Resolved::Member
        })
    }

    /// Whether `name`, inside a type's member, is a field or property of the type whose type
    /// is the record or class of the same name, with no local or method of that name: C#'s
    /// "Color Color" case, where a call by the name builds the type.
    fn field_named_as_its_type(&self, name: &str) -> bool {
        if self.lookup_local(name).is_some() {
            return false;
        }
        let Some(owner) = self.ctx.self_def.clone() else {
            return false;
        };
        if self.method_of(&owner, name).is_some() {
            return false;
        }
        let Some(Ty::Named(n, _)) = self.self_member(name) else {
            return false;
        };
        let full = self.full(name);
        n == full
            && self
                .def(name)
                .is_some_and(|d| matches!(d.kind, DefKind::Record | DefKind::Class))
    }

    /// An unqualified name inside a method that refers to the type's own member.
    fn self_member(&self, name: &str) -> Option<Ty> {
        let def = self.def(self.ctx.self_def.as_ref()?)?;
        if let Some(f) = def.seen_field(name) {
            return Some(f.ty.clone());
        }
        if let Some((_, t)) = def.property(name) {
            return Some(t.clone());
        }
        if let Some(t) = self.inherited_property(def, name) {
            return Some(t);
        }
        if let Some(m) = self.method_of(&def.name, name) {
            return Some(m.func_ty());
        }
        None
    }

    /// A property that `def` gets from the default body of an interface it implements, in
    /// `def`'s own terms.
    fn inherited_property(&self, def: &TypeDef, name: &str) -> Option<Ty> {
        def.seen_interfaces().find_map(|i| {
            let Ty::Named(iname, iargs) = i else {
                return None;
            };
            let idef = self.def(iname)?;
            let (_, t) = idef.property(name)?;
            Some(t.subst(&self.type_subst(iname, iargs)))
        })
    }

    /// A method of a type, including default methods of user interfaces it implements.
    fn method_of(&self, ty_name: &str, name: &str) -> Option<FnSig> {
        let def = self.def(ty_name)?;
        if let Some(m) = def.method(name) {
            return Some(m.clone());
        }
        for iface in def.seen_interfaces() {
            if let Ty::Named(n, _) = iface {
                if n != ty_name {
                    if let Some(m) = self.def(n).and_then(|d| d.method(name)) {
                        // In terms of the type's own parameters: `Scorer<T>`'s `T` is
                        // whatever the type said it implements `Scorer` for.
                        let Ty::Named(_, iargs) = iface else { continue };
                        let subst = self.type_subst(n, iargs);
                        let mut m = m.clone();
                        m.params.iter_mut().for_each(|p| p.ty = p.ty.subst(&subst));
                        m.ret = m.ret.subst(&subst);
                        return Some(m);
                    }
                }
            }
        }
        None
    }

    /// `a.Equals(b)` and `a.GetHashCode()`, which every value has in C# and none has here
    /// (decision 0141): values are compared by `==`, and a map hashes its keys by itself. Says
    /// so, unless the type has a member of its own by that name, and gives the type it would be
    /// of. `call` is its arguments and its place, where it is called.
    fn nothing_of_the_kind(
        &mut self,
        base: &Ty,
        name: &Ident,
        call: Option<(&[Arg], Span)>,
    ) -> Option<Ty> {
        let equals = match name.name.as_str() {
            "Equals" => true,
            "GetHashCode" => false,
            _ => return None,
        };
        let has = |c: &Self, n: &str| {
            c.def(n).is_some_and(|d| {
                d.method(&name.name).is_some()
                    || d.property(&name.name).is_some()
                    || d.seen_field(&name.name).is_some()
                    || c.inherited_property(d, &name.name).is_some()
            }) || c.method_of(n, &name.name).is_some()
        };
        let own = match base {
            Ty::Named(n, _) => has(self, n),
            Ty::Param(p) => (self.ctx.bounds.iter().filter(|(n, _)| n == p))
                .flat_map(|(_, bs)| bs)
                .any(|b| matches!(b, Ty::Named(n, _) if has(self, n)) || *b == Ty::Unknown),
            // A stream, a task or a type has members of another kind, and its own errors.
            Ty::Unknown | Ty::Never | Ty::TypeName(_) | Ty::Stream(_) | Ty::Task(_) => true,
            Ty::Opaque(n, _) => n != "Range",
            _ => false,
        };
        let added = self.syms.ext(base);
        if own
            || added
                .is_some_and(|d| d.method(&name.name).is_some() || d.property(&name.name).is_some())
        {
            return None;
        }
        let mut d = Diagnostic::error(
            "C0203",
            format!("`{base}` has no member `{}`", name.name),
            name.span,
        );
        d = if equals {
            d.with_label("values are compared with `==`")
        } else {
            d.with_label("nothing asks for a hash")
                .with_note("a `Map` and a `Set` hash a key by what it is made of, and `==` compares two values")
        };
        if let Some((args, span)) = call {
            if let (true, [a]) = (equals, args) {
                if let Some(edit) = self.as_equality(name, a, span) {
                    d = if self.uncomparable(base).is_none() {
                        d.with_certain_fix("compare with `==`", vec![edit])
                    } else {
                        d.with_fix("compare with `==`", vec![edit])
                    };
                }
            }
            self.err(d);
            self.args_unknown(args);
            return Some(if equals { Ty::Bool } else { Ty::Int });
        }
        self.err(d);
        Some(Ty::Unknown)
    }

    /// `a.Equals(b)`, all of it `span`, as `a == b`: in brackets, unless what stands around it
    /// says that it is a whole value.
    fn as_equality(&self, name: &Ident, arg: &Arg, span: Span) -> Option<Edit> {
        let text = |a: u32, b: u32| {
            self.src
                .get((a - self.base) as usize..(b - self.base) as usize)
        };
        let left = text(span.start, name.span.start)?
            .trim_end()
            .strip_suffix('.')?;
        let left = left.trim_end();
        if left.ends_with('?') || arg.name.is_some() {
            return None;
        }
        let right = text(arg.value.span.start, arg.value.span.end)?;
        // What binds looser than `==`, or might, is kept together.
        let whole = matches!(
            arg.value.kind,
            ExprKind::Name(_)
                | ExprKind::Field { .. }
                | ExprKind::Call { .. }
                | ExprKind::Index { .. }
                | ExprKind::Lit(_)
                | ExprKind::Tuple(_)
                | ExprKind::List(_)
        );
        let right = if whole {
            right.to_string()
        } else {
            format!("({right})")
        };
        let before = self.src[..(span.start - self.base) as usize].trim_end();
        let after = self.src[(span.end - self.base) as usize..].trim_start();
        let alone = before.ends_with(['(', ',', ';', '{', '}']) || before.ends_with("=>");
        let alone = alone && after.starts_with([')', ',', ';']);
        Some(Edit {
            span,
            replacement: if alone {
                format!("{left} == {right}")
            } else {
                format!("({left} == {right})")
            },
        })
    }

    /// The type of `base.name` (not called).
    fn member(&mut self, base: &Ty, name: &Ident) -> Ty {
        // A `JsValue` isn't read by property (decision 0085).
        if self.is_js_value(base) {
            self.err(
                Diagnostic::error("C0278", format!("a `JsValue` has no member `{}`", name.name), name.span)
                    .with_label("a `JsValue` is held, passed back and turned into a Cairn type, and that's all")
                    .with_note("bind the property with an `extern`, where it is typed and checked, or turn the value into a Cairn type with `As<T>()`"),
            );
            return Ty::Unknown;
        }
        if let Ty::Named(tn, _) | Ty::TypeName(tn) = base {
            self.reach(tn, &name.name, name.span);
            self.note_member(tn, &name.name);
            // What doesn't exist here has no type here: the library's own may be of a type
            // no program can write.
            let field = (self.def(tn)).is_some_and(|d| d.seen_field(&name.name).is_some());
            if field && self.walled(tn).is_some() {
                return Ty::Unknown;
            }
        }
        if let Some(t) = self.nothing_of_the_kind(base, name, None) {
            return t;
        }
        // What an `extend` block added to a type the program didn't declare.
        if self.syms.ext(base).is_some() {
            self.reach_added(base, name);
            self.note_member(&base.to_string(), &name.name);
        }
        let read = self.syms.ext(base).and_then(|def| def.property(&name.name));
        if let Some((_, t)) = read.cloned() {
            self.note_which(name, true);
            return t;
        }
        if let Some(sig) = self.ext_method_at(base, name) {
            return self.as_value(&sig, name.span);
        }
        match base {
            // `panic("x").Weight`: never reached.
            Ty::Never => Ty::Never,
            Ty::TypeName(tn) => {
                let Some(def) = self.def(tn).cloned() else {
                    return Ty::Unknown;
                };
                if let Some(case) = def.seen_case(&name.name) {
                    let self_ty = Ty::Named(
                        def.name.clone(),
                        def.generics.iter().map(|_| Ty::Unknown).collect(),
                    );
                    let Some(fs) = &case.fields else {
                        return self_ty;
                    };
                    // No function either, as `Some` and a record's name aren't.
                    let made = format!("{}.{}", crate::project::short(&def.name), case.name);
                    let holds: Vec<String> = (fs.iter()).map(|f| symbols::camel(&f.name)).collect();
                    let given = holds.join(", ");
                    let from = match holds.as_slice() {
                        [one] => one.clone(),
                        _ => format!("({given})"),
                    };
                    self.err(
                        Diagnostic::error("C0207", format!("`{made}` has to be called"), name.span)
                            .with_label(format!("it holds {}", count(fs.len(), "value")))
                            .with_note(format!(
                                "as in `{made}({given})`; where a function goes, `{from} => {made}({given})`"
                            )),
                    );
                    return Ty::Unknown;
                }
                if let Some(m) = def.method(&name.name) {
                    if !m.is_static {
                        self.err(
                            Diagnostic::error(
                                "C0225",
                                format!(
                                    "`{}.{}` isn't static; call it on a value",
                                    def.name, m.name
                                ),
                                name.span,
                            )
                            .with_label("needs an instance"),
                        );
                    }
                    return self.as_value(m, name.span);
                }
                let mut candidates: Vec<&str> = def.cases.iter().map(|c| c.name.as_str()).collect();
                candidates.extend(
                    def.methods
                        .iter()
                        .filter(|m| m.is_static && !m.name.starts_with(std_ns::UNSAID))
                        .map(|m| m.name.as_str()),
                );
                let what = if def.kind == DefKind::Enum {
                    "case or static method"
                } else {
                    "static method"
                };
                let mut d = Diagnostic::error(
                    "C0203",
                    format!("`{}` has no {what} `{}`", def.name, name.name),
                    name.span,
                );
                if let Some(d) = self.unopened(&def, name, &d) {
                    self.err(d);
                    return Ty::Unknown;
                }
                if let Some(now) =
                    std_ns::renamed(Some((&def.name, def.span)), &name.name, name.span)
                {
                    self.err(now);
                    return Ty::Unknown;
                }
                let theirs = self.instead_in_std(tn, name);
                if let Some(how) = theirs.as_ref().and_then(|(_, how)| *how) {
                    d = d.with_note(how);
                }
                let to = match theirs {
                    Some((to, _)) => Some(to).filter(|to| !to.is_empty()),
                    None => members::nearest(&name.name, candidates),
                };
                if let Some(s) = to {
                    d = d.with_fix(
                        format!("change it to `{s}`"),
                        vec![Edit {
                            span: name.span,
                            replacement: s,
                        }],
                    );
                }
                self.err(d);
                Ty::Unknown
            }
            Ty::Named(tn, args) => {
                let Some(def) = self.def(tn).cloned() else {
                    return Ty::Unknown;
                };
                let subst = self.type_subst(tn, args);
                if let Some(f) = def.seen_field(&name.name) {
                    return f.ty.subst(&subst);
                }
                if let Some((_, t)) = def.property(&name.name) {
                    return t.subst(&subst);
                }
                if let Some(t) = self.inherited_property(&def, &name.name) {
                    return t.subst(&subst);
                }
                if let Some(m) = self.method_of(tn, &name.name) {
                    return self.as_value(&m, name.span).subst(&subst);
                }
                // Members every value has, and members that may come from standard interfaces.
                if let Some(t) = universal_member(&name.name) {
                    return t;
                }
                let from_interface =
                    |t: &Ty| matches!(t, Ty::Opaque(i, _) if may_have(i, &name.name));
                if def.implements.iter().any(from_interface) {
                    return Ty::Unknown;
                }
                // What this file can use: an opaque type's fields and another file's private
                // members are no names to offer.
                let walled = self.walled(tn).is_some();
                let elsewhere = |n: &str| {
                    def.private_members
                        .get(n)
                        .is_some_and(|at| at.file() != Span::at(self.base).file())
                };
                let fields = def
                    .fields
                    .iter()
                    .filter(|_| !walled)
                    .map(|f| f.name.as_str());
                let methods = def.methods.iter().filter(|m| !m.is_static);
                let candidates: Vec<&str> = fields
                    .chain(def.properties.iter().map(|(n, _)| n.as_str()))
                    .chain(methods.map(|m| m.name.as_str()))
                    .filter(|n| !elsewhere(n) && !n.starts_with(std_ns::UNSAID))
                    .collect();
                let mut d = Diagnostic::error(
                    "C0203",
                    format!("`{tn}` has no member `{}`", name.name),
                    name.span,
                )
                .with_label("not declared on this type");
                if let Some(d) = self.unopened(&def, name, &d) {
                    self.err(d);
                    return Ty::Unknown;
                }
                if let Some(now) = std_ns::renamed(Some((tn, def.span)), &name.name, name.span) {
                    self.err(now);
                    return Ty::Unknown;
                }
                let theirs = self.instead_in_std(tn, name);
                if let Some(how) = theirs.as_ref().and_then(|(_, how)| *how) {
                    d = d.with_note(how);
                }
                let to = match theirs {
                    Some((to, _)) => Some(to).filter(|to| !to.is_empty()),
                    None => members::nearest(&name.name, candidates),
                };
                if let Some(s) = to {
                    d = d.with_fix(
                        format!("change it to `{s}`"),
                        vec![Edit {
                            span: name.span,
                            replacement: s,
                        }],
                    );
                }
                self.err(d);
                Ty::Unknown
            }
            Ty::Param(p) => self.param_member(p, name),
            // An Option or a Result has `Unwrap()` and nothing else: what's inside is reached
            // with `?.`, `??`, `?` or `match`.
            Ty::Option(inner) | Ty::Result(inner, _) => {
                if name.name == "Unwrap" {
                    return Ty::Func(Vec::new(), inner.clone(), Caps::default());
                }
                // Whatever is inside, the Option or Result itself has no other member: an
                // accumulator that `Fold(None, ...)` hasn't learnt the type of yet included.
                if name.name == "ToString" {
                    return Ty::Unknown;
                }
                if let Some(d) = self.instead_of_inside(base, name) {
                    self.err(d);
                    return Ty::Unknown;
                }
                let is_option = matches!(base, Ty::Option(_));
                let (why, how) = if is_option {
                    (
                        "it may be `None`",
                        "use `?.`, or get the value with `??`, `match` or `Unwrap()`",
                    )
                } else {
                    (
                        "it may be an `Err`",
                        "get the value with `?`, `match` or `Unwrap()`",
                    )
                };
                // `_?` says nothing to a reader: before its type is known, say what it is.
                let shown = match (base.has_unknown(), is_option) {
                    (false, _) => format!("`{base}`"),
                    (true, true) => "an optional value".to_string(),
                    (true, false) => "a `Result`".to_string(),
                };
                let mut d = Diagnostic::error(
                    "C0203",
                    format!("{shown} has no member `{}`: {why}", name.name),
                    name.span,
                )
                .with_label(how);
                // `x.Name` → `x?.Name`, when the dot is right before the name.
                let dot = name.span.start as usize;
                let at = dot - self.base as usize;
                if is_option && at > 0 && self.src.as_bytes().get(at - 1) == Some(&b'.') {
                    d = d.with_fix(
                        "use `?.`",
                        vec![Edit {
                            span: Span::new(dot - 1, dot),
                            replacement: "?.".into(),
                        }],
                    );
                }
                self.err(d);
                Ty::Unknown
            }
            // A task's one method is called, never read.
            Ty::Task(_) if name.name == "WithTimeout" => {
                self.err(
                    Diagnostic::error(
                        "C0203",
                        format!("`{base}`'s `WithTimeout` is a method: call it"),
                        name.span,
                    )
                    .with_label("a task has no properties"),
                );
                Ty::Unknown
            }
            // A stream has methods and nothing else: each is called, never read.
            Ty::Stream(_) if stdlib::member(base, &name.name).is_some() => {
                self.err(
                    Diagnostic::error(
                        "C0203",
                        format!("`{base}`'s `{}` is a method: call it", name.name),
                        name.span,
                    )
                    .with_label("a stream has no properties"),
                );
                Ty::Unknown
            }
            Ty::List(_)
            | Ty::Str
            | Ty::Map(..)
            | Ty::Set(_)
            | Ty::Deque(_)
            | Ty::Buffer(_)
            | Ty::Stream(_) => {
                if let Some(t) = stdlib::member(base, &name.name) {
                    self.note_own_member(name);
                    return t;
                }
                // Members every value has. A stream is work and no value (chapter 4): it
                // has its three methods and none of these, which used to pass unchecked
                // and leave the build with nothing to say.
                let every =
                    name.name == "ToString" || (name.name == "CompareTo" && *base == Ty::Str);
                if every && matches!(base, Ty::Stream(_)) {
                    self.no_members(base, name);
                    return Ty::Unknown;
                }
                if every || base.has_unknown() {
                    return Ty::Unknown;
                }
                let d = self.no_such_member(base, name);
                let meant = members::meant(base, name, &d);
                self.err(d);
                // `xs.length` is an `int` whatever it is called, so what is done with it is
                // checked too.
                match meant {
                    Some((_, Ty::Func(..))) | None => Ty::Unknown,
                    Some((_, t)) => t,
                }
            }
            _ => {
                if self.memberless(base, &name.name) {
                    self.no_members(base, name);
                }
                Ty::Unknown
            }
        }
    }

    /// `x.Name` where `x` is of a generic parameter type: only members of its bounds exist.
    fn param_member(&mut self, p: &str, name: &Ident) -> Ty {
        if let Some(t) = universal_member(&name.name) {
            return t;
        }
        let bounds: Vec<Ty> = self
            .ctx
            .bounds
            .iter()
            .filter(|(n, _)| n == p)
            .flat_map(|(_, b)| b.iter().cloned())
            .collect();
        let mut candidates = Vec::new();
        for b in &bounds {
            match b {
                Ty::Named(iface, args) => {
                    let subst = self.type_subst(iface, args);
                    self.note_member(iface, &name.name);
                    if let Some(m) = self.method_of(iface, &name.name) {
                        // Which interface's member this is, for editors: the bound says.
                        self.locals
                            .names
                            .push((name.span, Named::Member(iface.clone(), name.name.clone())));
                        return self.as_value(&m, name.span).subst(&subst);
                    }
                    if let Some(def) = self.def(iface) {
                        if let Some((_, t)) = def.property(&name.name) {
                            let t = t.subst(&subst);
                            self.locals
                                .names
                                .push((name.span, Named::Member(iface.clone(), name.name.clone())));
                            return t;
                        }
                        candidates.extend(def.methods.iter().map(|m| m.name.clone()));
                        candidates.extend(def.properties.iter().map(|(n, _)| n.clone()));
                    }
                }
                // `Comparable<T>` has one member, and it is known.
                Ty::Opaque(iface, args) if iface == "Comparable" && name.name == "CompareTo" => {
                    let other = args.first().cloned().unwrap_or(Ty::Param(p.to_string()));
                    return Ty::Func(vec![other], Box::new(Ty::Int), Caps::default());
                }
                Ty::Opaque(iface, _) if iface == "Comparable" => {
                    candidates.push("CompareTo".to_string());
                }
                Ty::Opaque(iface, _) if !may_have(iface, &name.name) => {}
                // A standard-library interface, whose members aren't listed yet.
                _ => return Ty::Unknown,
            }
        }
        let mut d = Diagnostic::error(
            "C0203",
            format!("`{p}` has no member `{}`", name.name),
            name.span,
        );
        // Type parameters of a type (`class Stack<T>`) can't have bounds yet.
        let of_type = self
            .ctx
            .self_def
            .as_ref()
            .or(match &self.ctx.self_ty {
                Some(Ty::Named(n, _)) => Some(n),
                _ => None,
            })
            .and_then(|n| self.def(n))
            .is_some_and(|d| d.generics.iter().any(|g| g == p));
        d = if bounds.is_empty() && of_type {
            d.with_label(format!("`{p}` could be any type")).with_note(format!(
                "`{p}` belongs to the type, and a type's parameters can't have bounds yet, so it has no members"
            ))
        } else if bounds.is_empty() {
            d.with_label(format!("`{p}` could be any type")).with_note(format!(
                "a generic parameter only has the members of its bounds; add one with `where {p} : SomeInterface`"
            ))
        } else {
            d.with_label("not declared by its bounds")
        };
        if let Some(s) = suggest(
            &name.name,
            candidates.iter().map(String::as_str).collect::<Vec<_>>(),
        ) {
            d = d.with_fix(
                format!("change it to `{s}`"),
                vec![Edit {
                    span: name.span,
                    replacement: s,
                }],
            );
        }
        self.err(d);
        Ty::Unknown
    }

    fn binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr, expected: Option<&Ty>) -> Ty {
        match op {
            BinOp::And | BinOp::Or => {
                let mark = self.is_bindings.len();
                let l = self.value(lhs, Some(&Ty::Bool));
                self.expect_expr(lhs, &l, &Ty::Bool);
                // `a is Some(x) && x > 0`: names bound on the left are visible on the right.
                self.push();
                if op == BinOp::And {
                    let bound: Vec<_> = self.is_bindings[mark..].to_vec();
                    for (n, local) in bound {
                        self.bind(&n, local);
                    }
                }
                let r = self.value(rhs, Some(&Ty::Bool));
                self.pop();
                self.expect_expr(rhs, &r, &Ty::Bool);
                if op == BinOp::Or {
                    self.is_bindings.truncate(mark);
                }
                Ty::Bool
            }
            BinOp::Coalesce => {
                let l = self.value(lhs, None);
                match l {
                    Ty::Option(inner) => {
                        let r = self.value(rhs, Some(&inner));
                        // `None ?? 1` is an `int`: the right says. `None ?? None` is
                        // nothing anyone can name.
                        if inner.has_unknown() && r.has_unknown() {
                            self.open_type(lhs, &Ty::Option(inner.clone()));
                        }
                        self.expect_expr(rhs, &r, &inner);
                        // The right says what a bare `None` on the left couldn't.
                        if inner.has_unknown() {
                            r
                        } else {
                            *inner
                        }
                    }
                    t if t.is_vague() => self.value(rhs, expected),
                    t => {
                        self.err(
                            Diagnostic::error(
                                "C0222",
                                format!(
                                    "`??` needs an optional value on the left, but this is `{t}`"
                                ),
                                lhs.span,
                            )
                            .with_label("never `None`")
                            .with_certain_fix(
                                "remove the `??` part",
                                vec![Edit {
                                    span: Span::at(lhs.span.end).to(rhs.span),
                                    replacement: String::new(),
                                }],
                            ),
                        );
                        self.value(rhs, Some(&t));
                        t
                    }
                }
            }
            BinOp::Eq | BinOp::Ne => {
                let (l, r) = self.operands(lhs, rhs, None);
                let types = matches!(l, Ty::TypeName(_)) || matches!(r, Ty::TypeName(_));
                self.doubt_equality(lhs.span, rhs.span, &l, &r);
                if types {
                    // `R == R`: a type's name on either side.
                    for (side, t) in [(lhs, &l), (rhs, &r)] {
                        if matches!(t, Ty::TypeName(_)) {
                            self.whole_value(side, t);
                        }
                    }
                } else if l.has_unknown() && r.has_unknown() && !r.is_vague() {
                    // `[] == []`, `None != None`: neither side says the rest. (A side
                    // with no type at all has its own story: an error, or a name whose
                    // value never arrived.)
                    self.open_type(lhs, &l);
                }
                // `found == None` asks only whether there is one.
                let absent = [(lhs, &r), (rhs, &l)]
                    .iter()
                    .any(|(e, other)| is_none(e) && matches!(other, Ty::Option(_)));
                if let (false, true) = (absent || types, self.assignable(&r, &l)) {
                    let both = lhs.span.to(rhs.span);
                    if let Some(why) = self.uncomparable(&l) {
                        self.err(
                            Diagnostic::error(
                                "C0204",
                                format!("`{l}` values can't be compared"),
                                both,
                            )
                            .with_label(why),
                        );
                    } else {
                        let sign = if op == BinOp::Eq { "`==`" } else { "`!=`" };
                        self.ask_equal(&l, sign, both);
                    }
                }
                if !types && !self.assignable(&r, &l) && !self.assignable(&l, &r) {
                    let d = Diagnostic::error(
                        "C0204",
                        format!("can't compare `{l}` with `{r}`"),
                        lhs.span.to(rhs.span),
                    )
                    .with_label("different types");
                    self.err(with_conversion(d, lhs, &l, rhs, &r));
                }
                Ty::Bool
            }
            BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => {
                let (l, r) = self.operands(lhs, rhs, None);
                let ok = |t: &Ty| t.is_numeric() || t.is_vague() || *t == Ty::Str;
                let same = self.assignable(&r, &l) || self.assignable(&l, &r);
                // Tuples, records and enums that sort compare with `<` too (decision 0050).
                let ordered = same && !l.is_numeric() && self.can_order(&l) && self.can_order(&r);
                if !ordered && (!ok(&l) || !ok(&r) || !same) {
                    let mut d = Diagnostic::error(
                        "C0204",
                        format!("can't order `{l}` and `{r}`"),
                        lhs.span.to(rhs.span),
                    )
                    .with_label(if l.is_numeric() && r.is_numeric() {
                        "two different number types"
                    } else {
                        "needs two values of one type that sorts"
                    });
                    if same {
                        if let Some(note) = self.order_note(&l) {
                            d = d.with_note(note);
                        }
                    }
                    self.err(with_conversion(d, lhs, &l, rhs, &r));
                }
                Ty::Bool
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                let hint = expected.filter(|t| t.is_numeric()).cloned();
                let (l, r) = self.operands(lhs, rhs, hint.as_ref());
                if op == BinOp::Add && (l == Ty::Str || r == Ty::Str) {
                    // Two strings join. A string and anything else don't (decision 0067):
                    // `"x" + 1 + 2` is `"x12"` and `1 + 2 + "x"` is `"3x"`, so it is
                    // written with interpolation, which says where each value goes.
                    if l != r && !l.is_vague() && !r.is_vague() {
                        self.joined_non_string(lhs, &l, rhs, &r);
                    }
                    self.whole_value(lhs, &l);
                    self.whole_value(rhs, &r);
                    return Ty::Str;
                }
                if l.is_vague() || r.is_vague() {
                    return if l.is_vague() { r } else { l };
                }
                if l.is_numeric() && l == r {
                    return l;
                }
                let sym = match op {
                    BinOp::Add => "+",
                    BinOp::Sub => "-",
                    BinOp::Mul => "*",
                    BinOp::Div => "/",
                    _ => "%",
                };
                let mut d = Diagnostic::error(
                    "C0204",
                    format!("can't apply `{sym}` to `{l}` and `{r}`"),
                    lhs.span.to(rhs.span),
                );
                if l.is_numeric() && r.is_numeric() {
                    d = d.with_label("two different number types");
                }
                self.err(with_conversion(d, lhs, &l, rhs, &r));
                Ty::Unknown
            }
        }
    }

    /// Checks two operands so that a number literal on either side takes the other side's
    /// numeric type: `1 < n`, `2.0 * f`, `(1 + 2) * n` all work for any numeric `n`.
    fn operands(&mut self, lhs: &Expr, rhs: &Expr, hint: Option<&Ty>) -> (Ty, Ty) {
        let (l, r) = self.operands_inner(lhs, rhs, hint);
        // `[] == big`, `Assert.Equal(None, found)`: each side is the other's type.
        for (e, own, other) in [(lhs, &l, &r), (rhs, &r, &l)] {
            if own.has_unknown() && !other.has_unknown() && !matches!(other, Ty::Never | Ty::Void) {
                self.wants.insert((e.span.start, e.span.end), other.clone());
            }
        }
        (l, r)
    }

    fn operands_inner(&mut self, lhs: &Expr, rhs: &Expr, hint: Option<&Ty>) -> (Ty, Ty) {
        // A hole on the left takes its type from the right, as a literal does.
        let hole_first = self.looks_like_hole(lhs) && !self.looks_like_hole(rhs);
        if literal_rank(lhs) > literal_rank(rhs) || hole_first {
            let r = self.value(rhs, hint);
            let want = if r.is_numeric() || decides(&r) {
                Some(r.clone())
            } else {
                hint.cloned()
            };
            let l = self.value(lhs, want.as_ref());
            (l, r)
        } else {
            let l = self.value(lhs, hint);
            let want = if l.is_numeric() || decides(&l) {
                Some(l.clone())
            } else {
                hint.cloned()
            };
            let r = self.value(rhs, want.as_ref());
            (l, r)
        }
    }

    /// Checks an assignment target and returns its type.
    fn assign_target(&mut self, target: &Expr) -> Ty {
        // What is assigned to on the far side of a hole (`todo()[0] = 3`) takes anything.
        match self.assign_place(target) {
            Ty::Never => Ty::Unknown,
            t => t,
        }
    }

    fn assign_place(&mut self, target: &Expr) -> Ty {
        if let ExprKind::Index { index, .. } = &target.kind {
            if matches!(index.kind, ExprKind::Range { .. }) {
                self.err(
                    Diagnostic::error("C0219", "can't assign to a slice", target.span)
                        .with_label("a slice is a copy")
                        .with_note(
                            "assign the elements one at a time, or use `CopyFrom` on a buffer",
                        ),
                );
            }
        }
        match &target.kind {
            ExprKind::Name(id) => {
                self.note_name(id);
                if let Some(local) = self.lookup_local(&id.name).cloned() {
                    self.touch_value(id, true);
                    self.resolve_as(id.span, Resolved::Local);
                    if !local.mutable() {
                        let mut d = Diagnostic::error(
                            "C0210",
                            format!("can't assign to `{}`", id.name),
                            id.span,
                        );
                        d = match local.kind {
                            LocalKind::Let(kw) if kw.is_empty() => d.with_label("what the program was handed").with_note("`args` is declared by no line of the program, so it can't be made a `var`: copy it into one of another name"),
                            LocalKind::Let(kw) => {
                                d.message = format!("can't assign to `{}`: it was declared with `let`", id.name);
                                d.with_label("immutable").with_fix("declare it with `var` instead", vec![Edit { span: kw, replacement: "var".into() }])
                            }
                            LocalKind::Param => d.with_label("a parameter").with_note("parameters can't be reassigned; copy it into a `var`"),
                            LocalKind::Fn(_) => d.with_label("a local function"),
                            _ => d.with_label("bound by a pattern").with_note("pattern bindings can't be reassigned; copy it into a `var`, or destructure with `var (a, b) = ...`"),
                        };
                        self.err(d);
                    }
                    return local.ty;
                }
                if let Some(def) = self
                    .ctx
                    .self_def
                    .as_ref()
                    .and_then(|n| self.def(n))
                    .cloned()
                {
                    if let Some(f) = def.seen_field(&id.name) {
                        self.resolve_as(id.span, Resolved::Field);
                        self.field_assign(&def, f.mutable, &id.name, id.span, true);
                        return f.ty.clone();
                    }
                    if let Some((_, t)) = def.property(&id.name) {
                        self.resolve_as(id.span, Resolved::Member);
                        self.computed_assign(&id.name, id.span);
                        return t.clone();
                    }
                }
                // `Total = 3;` where `Total` is a method or a function.
                let method = self
                    .ctx
                    .self_def
                    .as_ref()
                    .is_some_and(|n| self.method_of(n, &id.name).is_some());
                if method || self.func(&id.name).is_some() {
                    self.err(
                        Diagnostic::error(
                            "C0219",
                            format!("can't assign to `{}`: it's a function", id.name),
                            id.span,
                        )
                        .with_label("not a variable"),
                    );
                    return Ty::Unknown;
                }
                if self.constant(&id.name).is_some() {
                    self.err(
                        Diagnostic::error(
                            "C0219",
                            format!("can't assign to `{}`: it's a constant", id.name),
                            id.span,
                        )
                        .with_label("worked out by the compiler, and never changed"),
                    );
                    return Ty::Unknown;
                }
                // `None = x;`, `Point = x;`: a name, but of nothing that holds a value.
                let before = self.diags.len();
                let t = self.value(target, None);
                if self.diags.len() == before {
                    self.err(
                        Diagnostic::error(
                            "C0219",
                            format!("can't assign to `{}`", id.name),
                            id.span,
                        )
                        .with_label("not a variable"),
                    );
                    return Ty::Unknown;
                }
                t
            }
            ExprKind::Field { base, name } => {
                let bt = self.value(base, None);
                if let Ty::Named(n, _) = &bt {
                    self.reach(n, &name.name, name.span);
                    if let Some(def) = self.def(n).cloned() {
                        if let Some(f) = def.seen_field(&name.name) {
                            let own = matches!(base.kind, ExprKind::This);
                            self.field_assign(&def, f.mutable, &name.name, name.span, own);
                        } else if def.property(&name.name).is_some() {
                            self.computed_assign(&name.name, name.span);
                        }
                    }
                }
                let added = (self.syms.ext(&bt)).is_some_and(|d| d.property(&name.name).is_some());
                if added || stdlib::member(&bt, &name.name).is_some() {
                    self.computed_assign(&name.name, name.span);
                }
                self.member(&bt, name)
            }
            ExprKind::Index { base, .. } => {
                let t = self.value(target, None);
                self.note_part_assigned(base);
                // What can be changed in place: a list, a map, a deque or a buffer.
                let held = self.types.at(base.span);
                let fixed = match &held {
                    Ty::Str => Some("a string doesn't change: build a new one"),
                    Ty::Set(_) => Some("a set has no positions: use `Add` and `Remove`"),
                    _ => None,
                };
                if let Some(why) = fixed {
                    self.err(
                        Diagnostic::error(
                            "C0219",
                            format!("can't assign to part of a `{held}`"),
                            target.span,
                        )
                        .with_label(why),
                    );
                }
                t
            }
            // `(a, b) = (b, a)`: each part is somewhere a value can go.
            ExprKind::Tuple(parts) if !parts.is_empty() => {
                Ty::Tuple(parts.iter().map(|p| self.assign_target(p)).collect())
            }
            // `1 += x`, `F() = 2`: nothing there to hold a value.
            _ => {
                let t = self.value(target, None);
                self.err(
                    Diagnostic::error("C0219", "can't assign to this", target.span)
                        .with_label("not a variable, a field or an element")
                        .with_note(
                            "the left of `=` names where the value goes: `x`, `p.Name` or `xs[0]`",
                        ),
                );
                t
            }
        }
    }

    /// `let xs = [];`, `let o = None;`, `let r = Ok(1);`: nothing says what the list holds,
    /// what the Option would hold, or what the other half of the Result is.
    /// Is there a hole inside `span`?
    fn hole_within(&self, span: Span) -> bool {
        self.holes
            .iter()
            .any(|h| h.start >= span.start && h.end <= span.end)
    }

    /// For a `let` with no type: does a hole leave the type of its value open? If so, and
    /// something else has to know the type, that is an error here.
    ///
    /// Kept out of `stmt` (as `lambda_of_a_hole` is out of `lambda`): those call
    /// themselves once per level of nesting, and what they keep on the stack is what
    /// limits how deep code can nest.
    #[inline(never)]
    fn hole_leaves_open(
        &mut self,
        found: &Ty,
        init: Option<&Expr>,
        pat: &Pattern,
        stmt: Span,
    ) -> bool {
        if !(found.is_vague() || found.has_unknown())
            || !init.is_some_and(|e| self.hole_within(e.span))
        {
            return false;
        }
        // A hole on one path only (`if (c) None else todo()`): the other path runs, and
        // its value needs its whole type like any other.
        if let Some(e) = init {
            // (Unless an error inside it already says why.)
            let explained = self
                .diags
                .iter()
                .any(|d| d.is_error() && d.span.start >= e.span.start && d.span.end <= e.span.end);
            if !self.always_reaches_hole(e) && !explained {
                self.err(
                    Diagnostic::error(
                        "C0234",
                        if found.is_vague() {
                            "can't tell the type of this value".to_string()
                        } else {
                            format!("can't tell the full type of this value: it's `{found}`")
                        },
                        e.span,
                    )
                    .with_label("the `todo()` is on one path only, and the others don't say")
                    .with_note("write the type on the `let`, as in `let x: int? = ...`"),
                );
                return false;
            }
        }
        // Only a plain local can go without a type: code after it in its block never
        // runs. A top-level `let` is read from functions, a loop's variable by the loop's
        // condition, and a pattern needs a shape.
        let global = self.ctx.top_level && self.scopes.len() <= 1;
        let plain = matches!(pat.kind, PatternKind::Name(_));
        if global || self.ctx.in_header || !plain {
            let what = if global {
                "a top-level `let`"
            } else if !plain {
                "a pattern"
            } else {
                "a loop's variable"
            };
            self.err(
                Diagnostic::error(
                    "C0234",
                    format!("{what} needs a type for a `todo()` to stand for"),
                    init.map_or(stmt, |e| e.span),
                )
                .with_label("write the type on the `let`")
                .with_note("as in `let total: int = todo();`"),
            );
        }
        true
    }

    /// Does working out `e` always come to a hole, whichever way it goes?
    fn always_reaches_hole(&self, e: &Expr) -> bool {
        if self.holes.contains(&e.span) {
            return true;
        }
        match &e.kind {
            ExprKind::If {
                cond,
                then,
                otherwise,
            } => {
                self.always_reaches_hole(cond)
                    || (self.always_reaches_hole(then)
                        && otherwise
                            .as_ref()
                            .is_some_and(|o| self.always_reaches_hole(o)))
            }
            ExprKind::While { cond, .. } => self.always_reaches_hole(cond),
            ExprKind::Match { scrutinee, arms } => {
                self.always_reaches_hole(scrutinee)
                    || (!arms.is_empty() && arms.iter().all(|a| self.always_reaches_hole(&a.body)))
            }
            ExprKind::Foreach { iter, .. } => self.always_reaches_hole(iter),
            ExprKind::Lambda { .. } | ExprKind::For { .. } => false,
            ExprKind::Binary {
                op: BinOp::And | BinOp::Or | BinOp::Coalesce,
                lhs,
                ..
            } => self.always_reaches_hole(lhs),
            _ => {
                let mut found = false;
                crate::syntax::walk::children(e, &mut |c| found |= self.always_reaches_hole(c));
                found
            }
        }
    }

    /// `x => todo()`, with nothing else to say what the lambda gives back.
    #[inline(never)]
    fn lambda_of_a_hole(&mut self, body: &Expr) {
        if !self.hole_within(body.span) {
            return;
        }
        self.err(
            Diagnostic::error(
                "C0234",
                "can't tell what this lambda returns: its result is a `todo()`",
                body.span,
            )
            .with_label("say what it returns")
            .with_note("give the lambda a name and a type first, as in `let f: Func<int, string> = x => todo();`"),
        );
    }

    /// Is `e` a `todo()` of the language's own, already checked?
    fn is_hole(&self, e: &Expr) -> bool {
        self.holes.contains(&e.span)
    }

    /// Is `e` written as a `todo(...)` that will be the language's own once checked?
    fn looks_like_hole(&self, e: &Expr) -> bool {
        let ExprKind::Call { callee, .. } = &e.kind else {
            return false;
        };
        matches!(&callee.kind, ExprKind::Name(id) if id.name == "todo")
            && self.lookup_local("todo").is_none()
            && !self.func("todo").is_some()
            && self.ctx.self_def.as_ref().is_none_or(|o| {
                self.method_of(o, "todo").is_none() && self.self_member("todo").is_none()
            })
    }

    fn untyped_literal(&mut self, init: &Expr, found: &Ty) {
        if matches!(found, Ty::TypeName(_)) || holds_type_name(found) {
            self.whole_value(init, found);
            return;
        }
        if let (ExprKind::Lambda { .. }, Ty::Func(ps, ret, _)) = (&init.kind, found) {
            // (`() => y => y * 2`: the lambda it gives back has the same trouble.)
            if ps.iter().any(Ty::has_unknown) || (ret.has_unknown() && !ret.is_vague()) {
                self.err(
                    Diagnostic::error(
                        "C0234",
                        "can't tell this lambda's parameter types",
                        init.span,
                    )
                    .with_label("write them")
                    .with_note("as in `let f = (int x) => x + 1;`"),
                );
            }
            return;
        }
        let literal = match &init.kind {
            ExprKind::List(_) | ExprKind::Map(_) => true,
            ExprKind::Name(id) => id.name == "None",
            ExprKind::Call { callee, .. } => {
                matches!(&callee.kind, ExprKind::Name(id) if ["Some", "Ok", "Err"].contains(&id.name.as_str()))
            }
            _ => false,
        };
        let shape = matches!(
            found,
            Ty::List(_) | Ty::Option(_) | Ty::Result(..) | Ty::Map(..)
        );
        if !found.has_unknown() || self.has_untyped_part(init) {
            return;
        }
        if !literal || !shape {
            // Any other value with part of its type open: `let p = (1, None);`,
            // `let r = if (c) Err([]) else Ok(1);`. A wholly unknown one comes from the
            // standard library's later phases, or from an error already reported.
            if !found.is_vague() {
                self.open_type(init, found);
            }
            return;
        }
        let example = match found {
            Ty::List(_) => "let xs: List<int> = [];",
            Ty::Map(..) => "let m: Map<string, int> = [:];",
            Ty::Option(_) => "let x: int? = None;",
            _ => "let r: Result<int, string> = Ok(1);",
        };
        self.err(
            Diagnostic::error(
                "C0234",
                format!("can't tell the full type of this value: it's `{found}`"),
                init.span,
            )
            .with_label("write the type on the `let`")
            .with_note(format!("as in `{example}`")),
        );
    }

    /// Whether values of `t` have an order: numbers, strings, and types with a `CompareTo`.
    fn can_order(&self, t: &Ty) -> bool {
        self.order_blocker(t, &mut Vec::new()).is_none()
    }

    /// Why values of type `t` can't be put in order, or `None` if they can (decision
    /// 0050): numbers, strings and `bool`; tuples, records and enums whose fields all can,
    /// `Option` and `Result` among them; and any type that declares `CompareTo`.
    fn order_blocker(&self, t: &Ty, seen: &mut Vec<String>) -> Option<String> {
        if t.is_numeric() || matches!(t, Ty::Str | Ty::Bool) || t.has_unknown() {
            return None;
        }
        match t {
            // A generic parameter can, if its bound says so.
            Ty::Param(p) => {
                let bound = self.ctx.bounds.iter().any(|(n, bs)| {
                    n == p
                        && bs.iter().any(
                            |b| matches!(b, Ty::Opaque(i, _) | Ty::Named(i, _) if i == "Comparable"),
                        )
                });
                (!bound).then(|| format!("`{p}` has no `Comparable` bound"))
            }
            Ty::Tuple(parts) => parts.iter().enumerate().find_map(|(i, p)| {
                self.order_blocker(p, seen)
                    .map(|_| format!("its part {} is a `{p}`", i + 1))
            }),
            Ty::Option(inner) => self
                .order_blocker(inner, seen)
                .map(|_| format!("what it may hold is a `{inner}`")),
            Ty::Result(ok, err) => [ok, err].into_iter().find_map(|x| {
                self.order_blocker(x, seen)
                    .map(|_| format!("it may hold a `{x}`"))
            }),
            Ty::Named(n, args) => {
                // A type that declares `CompareTo` is ordered by it, if it is the one a sort
                // can call: `int CompareTo(T other)` on the value, with `T` the type itself.
                match self.own_compare_to(n) {
                    Some(Ok(())) => return None,
                    Some(Err(why)) => return Some(why),
                    None if seen.contains(n) => return None,
                    None => {}
                }
                let def = self.def(n)?;
                let subst: Vec<(String, Ty)> = def
                    .generics
                    .iter()
                    .cloned()
                    .zip(args.iter().cloned())
                    .collect();
                match def.kind {
                    DefKind::Record => {
                        seen.push(n.clone());
                        let why = def.fields.iter().find_map(|f| {
                            let ft = f.ty.subst(&subst);
                            self.order_blocker(&ft, seen)
                                .map(|_| format!("its field `{}` is a `{ft}`", f.name))
                        });
                        seen.pop();
                        why
                    }
                    DefKind::Enum => {
                        seen.push(n.clone());
                        let why = def.cases.iter().find_map(|c| {
                            c.fields.iter().flatten().find_map(|f| {
                                let ft = f.ty.subst(&subst);
                                self.order_blocker(&ft, seen).map(|_| {
                                    format!("its case `{}` holds `{}`, a `{ft}`", c.name, f.name)
                                })
                            })
                        });
                        seen.pop();
                        why
                    }
                    DefKind::Class => Some(format!(
                        "`{}` is a class, which has no order unless it declares `CompareTo`",
                        crate::project::short(n)
                    )),
                    DefKind::Interface => {
                        Some(format!("`{}` is an interface", crate::project::short(n)))
                    }
                }
            }
            Ty::List(_) | Ty::Map(..) | Ty::Set(_) | Ty::Deque(_) | Ty::Buffer(_) => {
                Some(format!("a `{t}` has no order"))
            }
            Ty::Func(..) => Some("a function has no order".into()),
            _ => Some(format!("a `{t}` has no order")),
        }
    }

    /// Whether the type `n` declares a `CompareTo` (`None` if not), and if so whether it is
    /// the one an order needs: `int CompareTo(T other)`, not static, not `async`, with `T`
    /// the type itself. `Err` says what is wrong with it.
    fn own_compare_to(&self, n: &str) -> Option<Result<(), String>> {
        let m = self.method_of(n, "CompareTo")?;
        let def = self.def(n)?;
        let me = def.self_ty();
        let short = crate::project::short(n);
        if def.private_members.contains_key("CompareTo") {
            return Some(Err(
                "its `CompareTo` is `private`, so no order calls it".into()
            ));
        }
        let ok = !m.is_static
            && !m.is_async
            && m.ret == Ty::Int
            && m.params.len() == 1
            && m.params[0].ty == me;
        Some(if ok {
            Ok(())
        } else {
            Err(format!(
                "its `CompareTo` isn't the one an order calls, `public int CompareTo({short} other)`"
            ))
        })
    }

    /// The note that says which part of `t` has no order, for C0229 and C0204.
    fn order_note(&self, t: &Ty) -> Option<String> {
        let why = self.order_blocker(t, &mut Vec::new())?;
        match t {
            // A class's or an interface's reason names it already.
            Ty::Named(..) if why.starts_with('`') => Some(why),
            Ty::Named(..) | Ty::Tuple(_) | Ty::Option(_) | Ty::Result(..) => {
                Some(format!("`{t}` can't be put in order: {why}"))
            }
            // A list's, a map's or a function's: the message says it.
            _ => None,
        }
    }

    /// A slice takes a range over `int`: `xs[1..3]`, `s.Slice(..2)`.
    fn expect_int_range(&mut self, span: Span, found: &Ty) {
        let message = match found {
            Ty::Unknown => return,
            t if *t == stdlib::range() => return,
            Ty::Opaque(n, args) if n == "Range" => match args.first() {
                Some(t) if !t.is_vague() => format!("a slice's range counts in `int`, not `{t}`"),
                _ => return,
            },
            t => format!("a slice takes a range such as `1..3`, found `{t}`"),
        };
        self.err(Diagnostic::error("C0204", message, span).with_label("not a range of `int`"));
    }

    fn computed_assign(&mut self, name: &str, span: Span) {
        self.err(
            Diagnostic::error(
                "C0219",
                format!("can't assign to `{name}`: it's computed, not stored"),
                span,
            )
            .with_label("a property"),
        );
    }

    /// `own`: the field is the object's that the code is in, `N` or `this.N`, and not
    /// another's of its type.
    fn field_assign(&mut self, def: &TypeDef, mutable: bool, field: &str, span: Span, own: bool) {
        self.note_field_assigned(&def.name, own);
        if def.kind == DefKind::Record {
            self.err(
                Diagnostic::error(
                    "C0219",
                    format!("can't assign to `{field}`: records are immutable"),
                    span,
                )
                .with_note(format!(
                    "make a changed copy with `with`, as in `x with {{ {field} = ... }}`"
                )),
            );
        } else if !mutable && !self.ctx.in_ctor {
            self.err(Diagnostic::error(
                "C0219",
                format!("can't assign to `{field}`"),
                span,
            ));
        }
    }

    /// A `?` on something that fails with `failed`, or on an `Option`: may it leave from here,
    /// and as what? In a lambda whose result is still to be worked out, that is asked once it
    /// is (`lambda`).
    fn may_leave(&mut self, span: Span, failed: Option<Ty>) {
        if self.ctx.ret.is_none() && self.ctx.infer_returns {
            self.tries.push((span, failed));
            return;
        }
        let open = match (&self.ctx.ret, &failed) {
            (Some(Ty::Never), _) => true,
            (Some(Ty::Result(_, wanted)), Some(_)) => wanted.has_unknown(),
            (Some(t), _) => t.is_vague(),
            (None, _) => false,
        };
        if open && !self.lambdas.is_empty() {
            self.late.push(LateTry {
                lambda: None,
                span,
                failed,
                holders: self.holders(None),
            });
            return;
        }
        self.check_try_context(span, failed.is_none());
        if let Some(failed) = failed {
            self.try_converts(&failed, span);
        }
    }

    fn check_try_context(&mut self, span: Span, is_option: bool) {
        let Some(ret) = &self.ctx.ret else {
            // The entry file's statements are the program: an `Err` or a `None` there ends
            // it (decision 0094). Another file's top-level code doesn't run as one.
            if self.ctx.top_level && !self.ctx.infer_returns && self.role != Role::Entry {
                self.err(
                    Diagnostic::error(
                        "C0214",
                        "`?` can't be used in this file's top-level code: there's no function to return from",
                        span,
                    )
                    .with_label("needs a function that returns an Option or a Result")
                    .with_note(
                        "only the entry file's statements may end the program with `?`; here, use `match`, `??` or `Unwrap()`, or move the code into a function",
                    ),
                );
            }
            return;
        };
        let ok = match ret {
            Ty::Option(_) => is_option,
            Ty::Result(..) => !is_option,
            t => t.is_vague(),
        };
        if !ok {
            let ret = ret.clone();
            self.wrong_try(span, is_option, &ret, !self.lambdas.is_empty());
        }
    }

    /// A `?` in a function that gives a `ret`, which can't carry what it met.
    fn wrong_try(&mut self, span: Span, is_option: bool, ret: &Ty, in_lambda: bool) {
        let what = if is_option { "an Option" } else { "a Result" };
        let (whose, note) = if !in_lambda {
            ("function", None)
        } else {
            let whole = if is_option { "Some" } else { "Ok" };
            ("lambda", Some(format!("in a lambda, `?` leaves the lambda and not what is around it: give its value as `{whole}(...)`, or deal with the failure here, with `match` or `??`")))
        };
        let mut d = Diagnostic::error(
            "C0214",
            format!("`?` on {what} needs the {whose} to return {what}, but it returns `{ret}`"),
            span,
        )
        .with_label("can't return early from here");
        if let Some(note) = note {
            d = d.with_note(note);
        }
        self.err(d);
    }

    /// Each `?` whose lambda is given its error type by what is around it, now that this is
    /// known. What the lambda uses was settled where it is written, so a conversion that uses
    /// something can't be counted any more, and is refused.
    fn late_tries(&mut self) {
        let late = std::mem::take(&mut self.late);
        // With errors already, a type may be open because of one of them.
        if self.diags.iter().any(|d| d.is_error()) {
            return;
        }
        for LateTry {
            lambda,
            span,
            failed,
            holders,
        } in late
        {
            let Some(Ty::Func(_, ret, _)) = lambda.map(|l| self.types.at(l)) else {
                continue;
            };
            let ret = match *ret {
                Ty::Task(inner) => *inner,
                r => r,
            };
            match (&ret, failed) {
                (Ty::Option(_), None) => {}
                (Ty::Result(_, wanted), Some(failed)) => {
                    let Some(from) = self.converts(&failed, wanted, span) else {
                        continue;
                    };
                    self.note_held(&from, holders);
                    if !from.uses.is_empty() {
                        // What is declared for it isn't too much, once it is written so.
                        self.diags.retain(|d| d.code != "C0266");
                        self.err(
                            Diagnostic::error(
                                "C0214",
                                format!(
                                    "`?` here calls `{wanted}.From`, which uses {}, and nothing in this lambda says it fails with `{wanted}`",
                                    from.uses.join(", ")
                                ),
                                span,
                            )
                            .with_label("what it is turned into is known only from outside the lambda")
                            .with_note(format!(
                                "convert it here, so that the lambda is known to use it: `.MapErr(e => {wanted}.From(e))?`"
                            )),
                        );
                    }
                }
                (t, _) if t.is_vague() => {}
                (Ty::Never, Some(failed)) => self.err(
                    Diagnostic::error(
                        "C0214",
                        "`?` on a Result needs the lambda to return a Result, and nothing here says which",
                        span,
                    )
                    .with_label("can't return early from here")
                    .with_note(format!(
                        "give the lambda's value its whole type first, as in `let r: Result<int, {failed}> = Ok(...); return r;`"
                    )),
                ),
                (t, failed) => self.wrong_try(span, failed.is_none(), t, true),
            }
        }
    }

    /// `x?` where `x` fails with one type and the function with another: the function's
    /// error type has to say how it is made from the other, with a static `From` (chapter
    /// 2). The `?` calls it, so what it uses is asked of the function the `?` is in.
    fn try_converts(&mut self, failed: &Ty, span: Span) {
        let Some(Ty::Result(_, wanted)) = self.ctx.ret.clone() else {
            return;
        };
        if let Some(from) = self.converts(failed, &wanted, span) {
            self.need(&from.uses, span, Why::Calls(&format!("{wanted}.From")));
            self.may_use(&from, span, true);
            self.note_decl(&from);
        }
    }

    /// What turns a `failed` into a `wanted`, where they are two types. An error, where
    /// nothing does.
    fn converts(&mut self, failed: &Ty, wanted: &Ty, span: Span) -> Option<FnSig> {
        if failed == wanted || failed.is_vague() || wanted.is_vague() {
            return None;
        }
        if let Some(from) = self.error_from(failed, wanted) {
            self.conversions.push((span, from.span));
            return Some(from);
        }
        let mut d = Diagnostic::error(
            "C0214",
            format!("`?` can't turn a `{failed}` into the `{wanted}` this function fails with"),
            span,
        )
        .with_label(format!("this fails with `{failed}`"));
        d = match wanted {
            Ty::Named(n, args) if args.is_empty() && self.method_of(n, "From").is_some() => d
                .with_note(format!(
                    "`{wanted}.From` isn't that conversion: one is `public static {wanted} From({failed} e)`, with a body, not `async` and not generic, and a type has one `From`"
                ))
                .with_note("or convert here: `.MapErr(e => ...)?`"),
            Ty::Named(_, args) if args.is_empty() => d.with_note(format!(
                "say how with `extend {wanted} : From<{failed}> {{ public static {wanted} From({failed} e) => ...; }}`, or convert here: `.MapErr(e => ...)?`"
            )),
            _ => d.with_note("convert it here: `.MapErr(e => ...)?`"),
        };
        self.err(d);
        None
    }

    /// The `From` by which `?` turns a `failed` into a `wanted`: a static method of
    /// `wanted`, with a body, that takes exactly a `failed` and gives a `wanted`. The code
    /// generator asks the same question (`Gen::error_from`), and the two answers must agree.
    fn error_from(&self, failed: &Ty, wanted: &Ty) -> Option<FnSig> {
        let Ty::Named(n, args) = wanted else {
            return None;
        };
        if !args.is_empty() {
            return None;
        }
        let from = self.method_of(n, "From")?;
        (from.is_static
            && !from.is_async
            && from.has_body
            && from.generics.is_empty()
            && from.params.len() == 1
            && from.params[0].ty == *failed
            && from.ret == *wanted)
            .then_some(from)
    }

    fn await_ty(&mut self, t: Ty, span: Span) -> Ty {
        match t {
            Ty::Task(inner) => *inner,
            Ty::Tuple(ts) => {
                let parts: Vec<Ty> = ts.into_iter().map(|t| self.await_ty(t, span)).collect();
                // Tasks that all produce nothing: waiting for them gives nothing.
                if parts.iter().all(|p| *p == Ty::Void) {
                    return Ty::Void;
                }
                if parts.contains(&Ty::Void) {
                    self.err(
                        Diagnostic::error(
                            "C0204",
                            "one of these tasks produces nothing, and a tuple can't hold `void`",
                            span,
                        )
                        .with_label("gives a tuple with a `void` in it")
                        .with_note("`await` the task that produces nothing on its own"),
                    );
                    return Ty::Unknown;
                }
                Ty::Tuple(parts)
            }
            t if t.is_vague() => Ty::Unknown,
            t => {
                let mut d = Diagnostic::error(
                    "C0216",
                    format!("`await` needs an async call, but this is `{t}`"),
                    span,
                )
                .with_label("not async");
                if matches!(t, Ty::Stream(_)) {
                    d = d.with_note(
                        "a stream isn't awaited: loop over its items with `await foreach`",
                    );
                }
                self.err(d);
                t
            }
        }
    }

    /// A condition: must be `bool`; returns the names its `is` patterns bind.
    fn condition(&mut self, cond: &Expr) -> Vec<(String, Local)> {
        let mark = self.is_bindings.len();
        let t = self.value(cond, Some(&Ty::Bool));
        self.expect_expr(cond, &t, &Ty::Bool);
        self.is_bindings.split_off(mark)
    }

    fn elem_ty(&self, t: &Ty) -> Ty {
        match t {
            Ty::List(e) | Ty::Set(e) | Ty::Deque(e) | Ty::Buffer(e) => (**e).clone(),
            Ty::Map(k, v) => Ty::Tuple(vec![(**k).clone(), (**v).clone()]),
            Ty::Opaque(n, args) if n == "Range" => args.first().cloned().unwrap_or(Ty::Int),
            Ty::Str => Ty::Str,
            _ => Ty::Unknown,
        }
    }

    fn lambda(&mut self, params: &[Param], body: &Expr, expected: Option<&Ty>) -> Ty {
        let (exp_params, exp_ret) = match expected {
            Some(Ty::Func(ps, r, _)) => (ps.clone(), Some((**r).clone())),
            _ => (Vec::new(), None),
        };
        // What the lambda's body needs is collected, and is the lambda's type's: whoever
        // calls it, or lends it on, answers for it (chapter 3's second rule).
        self.lambdas.push((self.scopes.len(), None));
        let inside = self.ctx.uses.lambda(&self.syms.capabilities);
        let saved_uses = std::mem::replace(&mut self.ctx.uses, inside);
        // A task of something not known yet is wanted (`Task<U>`, as `Task.All` asks).
        let task_of_unknown = matches!(&exp_ret, Some(Ty::Task(t)) if t.has_unknown());
        // A result type that isn't known yet (`U` of `Select<U>`) is for the lambda to say.
        let exp_ret = exp_ret.filter(|r| !r.has_unknown());
        // A lambda whose body awaits is async: it gives a task of what its body produces,
        // so a function that gives `Task<T>` wants a body that produces a `T`.
        let is_async = crate::syntax::walk::awaits(body);
        let mut not_a_task = None;
        // A lambda that waits for nothing, where a function that gives a `Task<T>` is
        // wanted (decision 0078): it may give a `T`, and stands for one that gives a task
        // already finished; or it may give the task itself (`x => Load(x)`). Which, its
        // body says, so its result is worked out and then held to what is wanted.
        let mut plain_for = None;
        let exp_ret = match exp_ret {
            Some(Ty::Task(inner)) if is_async => Some(*inner),
            Some(Ty::Task(inner)) => {
                plain_for = Some(*inner);
                None
            }
            None if task_of_unknown && !is_async => {
                plain_for = Some(Ty::Unknown);
                None
            }
            Some(other) if is_async => {
                self.err(
                    Diagnostic::error(
                        "C0204",
                        format!(
                            "this lambda awaits, so it gives a task, but a function that gives `{other}` is wanted here"
                        ),
                        body.span,
                    )
                    .with_label("a lambda that awaits is async, and gives a `Task`")
                    .with_note("await outside the lambda, or pass it where a function that gives a `Task` is wanted"),
                );
                not_a_task = Some(other.clone());
                Some(other)
            }
            r => r,
        };
        let mut ptys = Vec::new();
        self.push();
        for (i, p) in params.iter().enumerate() {
            let t = match &p.ty {
                Some(t) => self.resolve_param(t),
                None => exp_params.get(i).cloned().unwrap_or(Ty::Unknown),
            };
            if let (Ty::Func(_, _, caps), Some(written)) = (&t, &p.ty) {
                if caps.open {
                    self.borrowed_types
                        .insert(p.name.span.start, written.span.end);
                }
            }
            let local = self.declare(
                &p.name.name,
                p.name.span,
                t.clone(),
                LocalKind::Param,
                Some(body.span.end),
            );
            self.bind(&p.name.name, local);
            ptys.push(t);
        }
        let saved_ret = std::mem::replace(&mut self.ctx.ret, exp_ret.clone());
        let saved_loops = std::mem::replace(&mut self.ctx.loops, 0);
        let saved_header = std::mem::replace(&mut self.ctx.in_header, false);
        let saved_infer = std::mem::replace(&mut self.ctx.infer_returns, exp_ret.is_none());
        // A lambda whose body awaits is async, wherever it is written. It yields nothing.
        // One that has to give something other than a task can't.
        let may_await = is_async || exp_ret.as_ref().is_none_or(Ty::is_vague);
        let saved_awaits = std::mem::replace(&mut self.ctx.awaits, may_await);
        let saved_yields = self.ctx.yields.take();
        let saved_returns = std::mem::take(&mut self.returns);
        let saved_tries = std::mem::take(&mut self.tries);
        // `x => if (c) a else b` is used for its value, unless the lambda gives nothing back.
        let for_value = !matches!(body.kind, ExprKind::Block(_))
            && exp_ret != Some(Ty::Void)
            && plain_for != Some(Ty::Void);
        let saved_value = std::mem::replace(&mut self.value_ctx, for_value);
        // A `void` lambda's value is discarded, so nothing is expected of it.
        let body_expected = exp_ret
            .as_ref()
            .or(plain_for.as_ref())
            .filter(|r| **r != Ty::Void);
        let depth = std::mem::replace(&mut self.own_depth, self.block_ends.len() + 1);
        let body_ty = self.expr(body, body_expected);
        self.own_depth = depth;
        let returned = std::mem::replace(&mut self.returns, saved_returns);
        let tries = std::mem::replace(&mut self.tries, saved_tries);
        self.value_ctx = saved_value;
        self.ctx.loops = saved_loops;
        self.ctx.in_header = saved_header;
        self.ctx.infer_returns = saved_infer;
        self.ctx.awaits = saved_awaits;
        self.ctx.yields = saved_yields;
        self.pop();
        let block = match &body.kind {
            ExprKind::Block(b) => Some(b),
            _ => None,
        };
        // A block that runs off its end gives `void` (with no tail, or a tail like an `if`
        // statement); one ending in a value gives that value.
        let falls_off = body_ty == Ty::Void
            && block.is_some_and(|b| b.tail.as_ref().is_none_or(|t| t.kind.is_block_like()));
        // The lambda's return type: the expected one, else what its `return`s and value say.
        let rt = match exp_ret {
            Some(r) => {
                // A `void` lambda may end in a value it discards, like a `void` function.
                if r != Ty::Void && !falls_off && block.is_none_or(|b| b.tail.is_some()) {
                    let span = block
                        .and_then(|b| b.tail.as_ref())
                        .map_or(body.span, |t| t.span);
                    self.expect_ty(span, &body_ty, &r);
                }
                r
            }
            None => {
                if body_ty.is_vague() && returned.is_empty() {
                    self.lambda_of_a_hole(body);
                }
                let mut candidates = returned;
                if body_ty != Ty::Never && !(falls_off && !candidates.is_empty()) {
                    let tail = block.and_then(|b| b.tail.as_deref()).unwrap_or(body);
                    candidates.push((body_ty.clone(), tail.span, literal_rank(tail)));
                }
                // The return type comes from the return that decides it most strongly, so
                // `return 1;` beside `return a;` (a `long`) makes a `long`.
                let rt = candidates
                    .iter()
                    .filter(|(t, ..)| *t != Ty::Never)
                    .min_by_key(|(.., rank)| *rank)
                    .map_or(Ty::Never, |(t, ..)| t.clone());
                // Every `return` must agree with it; number literals take its type.
                for (t, span, rank) in &candidates {
                    // `return None;` beside `return Some(n);`: the others say the rest.
                    if t.has_unknown() && !rt.has_unknown() {
                        self.wants.insert((span.start, span.end), rt.clone());
                    }
                    let literal_fits = rt.is_numeric()
                        && (*rank == 2 || (*rank == 1 && matches!(rt, Ty::Float | Ty::Double)));
                    if *t != Ty::Never && !literal_fits && !self.assignable(t, &rt) {
                        self.err(
                            Diagnostic::error(
                                "C0204",
                                format!("this lambda returns `{rt}` elsewhere, but `{t}` here"),
                                *span,
                            )
                            .with_label(format!("this is `{t}`")),
                        );
                    }
                }
                rt
            }
        };
        // What a `?` turns its error into, and what that uses, is the lambda's own doing: it is
        // settled before what the lambda uses is.
        self.ctx.ret = Some(rt.clone());
        if rt == Ty::Void {
            let outer = std::mem::replace(&mut self.ctx.awaits, may_await);
            self.lost_results(body);
            self.ctx.awaits = outer;
        }
        for (span, failed) in tries {
            self.may_leave(span, failed);
        }
        self.ctx.ret = saved_ret;
        let own = std::mem::replace(&mut self.ctx.uses, saved_uses);
        self.ctx.uses.unsure |= own.unsure;
        let mut caps = Caps::of(own.collected());
        caps.open = self
            .lambdas
            .pop()
            .is_some_and(|(_, borrowed)| borrowed.is_some());
        // Where a function that may use more is wanted, this is one: `x => x + 1` as a
        // `Func<int, int> uses Net`.
        if let Some(Ty::Func(_, _, allowed)) = expected {
            if !allowed.open && caps.within(allowed, &self.syms.capabilities) {
                caps = allowed.clone();
            }
        }
        if falls_off && rt != Ty::Void && rt != Ty::Never && !rt.is_vague() {
            let end = Span::at(body.span.end.saturating_sub(1));
            self.err(
                Diagnostic::error(
                    "C0213",
                    format!("this lambda returns `{rt}`, but can reach its end without returning a value"),
                    end,
                )
                .with_label("add a `return` before this"),
            );
        }
        if let Some(inner) = plain_for {
            let tail = block
                .and_then(|b| b.tail.as_ref())
                .map_or(body.span, |t| t.span);
            // What kind of task is wanted may be for the lambda to say (`Task<U>`).
            let open = inner.has_unknown();
            return match rt {
                // It gives the task itself.
                Ty::Task(_) if open => Ty::Func(ptys, Box::new(rt), caps),
                Ty::Task(_) => {
                    self.expect_ty(tail, &rt, &Ty::Task(Box::new(inner.clone())));
                    Ty::Func(ptys, Box::new(Ty::Task(Box::new(inner))), caps)
                }
                // Nothing is known of what it gives: nothing is said of it here.
                _ if open && rt.is_vague() => Ty::Func(ptys, Box::new(rt), caps),
                // It gives the value, and stands for a function that gives the task.
                _ => {
                    let gives = if open { rt.clone() } else { inner.clone() };
                    if !open
                        && !rt.is_vague()
                        && rt != Ty::Never
                        && !(falls_off && inner == Ty::Void)
                    {
                        self.expect_ty(tail, &rt, &inner);
                    }
                    self.types.4.insert((body.span.start, body.span.end));
                    Ty::Func(ptys, Box::new(Ty::Task(Box::new(gives))), caps)
                }
            };
        }
        match not_a_task {
            Some(wanted) => Ty::Func(ptys, Box::new(wanted), caps),
            None if is_async => Ty::Func(ptys, Box::new(Ty::Task(Box::new(rt))), caps),
            None => Ty::Func(ptys, Box::new(rt), caps),
        }
    }

    // ------------------------------------------------------------------ calls

    fn call(&mut self, callee: &Expr, args: &[Arg], expected: Option<&Ty>, span: Span) -> Ty {
        let known = self.need_std(callee, span);
        let t = self.call_of(callee, args, expected, span);
        // Nothing is known of what was called, so nothing of what it uses (`agent.Run()`,
        // with `agent` from the standard library): "declared and not used" can't be said.
        if t.is_vague() && !known {
            self.ctx.uses.unsure = true;
        }
        t
    }

    fn call_of(&mut self, callee: &Expr, args: &[Arg], expected: Option<&Ty>, span: Span) -> Ty {
        if let Some(t) = self.foreign_call(callee, args) {
            return t;
        }
        match &callee.kind {
            ExprKind::Name(id) => {
                // `Some(x)`, `Ok(x)` and `Err(e)` are the language's own cases whatever a type
                // declares (`builtin_ctor`, below): a method named `Err` isn't what they mean,
                // so rename and references mustn't count them as its uses.
                let own_case = matches!(id.name.as_str(), "Some" | "Ok" | "Err")
                    && self.lookup_local(&id.name).is_none();
                // C#'s "Color Color" rule: in a type's member, a field or property named
                // after its own type (`record Line(Product Product, int Qty)`) holds no
                // function, so calling the name means the type: `Product("pen", 2)` builds one.
                if !own_case && self.field_named_as_its_type(&id.name) {
                    let full = self.full(&id.name);
                    self.locals.names.push((id.span, Named::Type(full.clone())));
                    return self.construct(&full, None, args, expected, span, id.span);
                }
                if !own_case {
                    self.note_name(id);
                }
                if let Some(LocalKind::Fn(i)) = self.lookup_local(&id.name).map(|l| l.kind) {
                    self.resolve_as(id.span, Resolved::Local);
                    let sig = self.local_fns[i].clone();
                    // `note_name` followed it, as it does a value: what it touches may be
                    // the caller's own.
                    return self.call_followed(&sig, &[], None, args, &id.name, span);
                }
                if self.lookup_local(&id.name).is_none() {
                    if let Some(t) = self.builtin_ctor(&id.name, args, expected, span) {
                        return t;
                    }
                    if let Some(owner) = self.ctx.self_def.clone() {
                        if let Some(r) = self.self_member_kind(&id.name) {
                            self.resolve_as(id.span, r);
                        }
                        if let Some(sig) = self.method_of(&owner, &id.name) {
                            let subst = match &self.ctx.self_ty {
                                Some(Ty::Named(n, a)) => self.type_subst(n, a),
                                _ => Vec::new(),
                            };
                            return self.call_sig(&sig, &subst, None, args, &id.name, span);
                        }
                        // A field or property holding a function: `Op(1)` where `Op` is a field.
                        if let Some(t) = self.self_member(&id.name) {
                            return self.call_value(t, args, &id.name, span);
                        }
                    }
                    if let Some(sig) = self.func(&id.name).cloned() {
                        return self.call_sig(&sig, &[], None, args, &id.name, span);
                    }
                    if self.def(&id.name).is_some() {
                        let full = self.full(&id.name);
                        return self.construct(&full, None, args, expected, span, id.span);
                    }
                    if id.name == "panic" {
                        self.panic_args(args, span);
                        return Ty::Never;
                    }
                    if id.name == "todo" {
                        return self.hole(args, expected, span);
                    }
                    // `Bytes(1024)`: that many zero bytes.
                    if id.name == "Bytes" && !self.def("Bytes").is_some() {
                        self.buffer_length(args, "Bytes", span);
                        return Ty::Buffer(Box::new(Ty::Byte));
                    }
                    if let Some(t) = self.conversion(&id.name, args) {
                        return t;
                    }
                    if PRIMITIVE_NAMES.contains(&id.name.as_str()) {
                        self.args_unknown(args);
                        let (code, message, help) = match id.name.as_str() {
                            "byte" | "int" | "long" | "float" | "double" => (
                                "C0205",
                                format!("`{}(...)` converts one number", id.name),
                                format!("write `{}(x)`", id.name),
                            ),
                            "string" => (
                                "C0207",
                                "`string` is a type, not a conversion".to_string(),
                                "use `x.ToString()` or `$\"{x}\"`".to_string(),
                            ),
                            "bool" => (
                                "C0207",
                                "`bool` is a type, not a conversion".to_string(),
                                "compare instead, for example `x != 0`".to_string(),
                            ),
                            other => (
                                "C0207",
                                format!("`{other}` is a type, not a conversion"),
                                "a type can't be called".to_string(),
                            ),
                        };
                        self.err(Diagnostic::error(code, message, span).with_note(help));
                        return Ty::Unknown;
                    }
                }
                // `Agent(...)`: a standard name that is called, with no signature yet. The
                // modules that are here already (`Console`, `Math`, `Assert`) can't be.
                if let Some(module) = self.std_module(callee) {
                    self.args_unknown(args);
                    // `Task()`: a type, made only by calling an `async` function (fuzz seed
                    // 590: it got as far as the code generator).
                    if module == "Task" {
                        self.err(
                            Diagnostic::error(
                                "C0207",
                                "`Task` is a type, not a function".to_string(),
                                callee.span,
                            )
                            .with_label("can't be called")
                            .with_note(
                                "a task is what an `async` function gives when it's called without `await`",
                            ),
                        );
                        return Ty::Unknown;
                    }
                    if ["Console", "Log", "Math", "Assert", "Std"].contains(&module) {
                        self.err(
                            Diagnostic::error(
                                "C0207",
                                format!("`{module}` is a module, not a function"),
                                callee.span,
                            )
                            .with_label("call one of its members")
                            .with_note(format!("as in `{module}.Name(...)`")),
                        );
                    }
                    return Ty::Unknown;
                }
                // `List()`, `Map()`: an empty one of the type wanted here. With anything in
                // the brackets it's a call of something that isn't a function.
                if self.type_word(&id.name) {
                    self.args_unknown(args);
                    // `List()`: an empty one, of the type wanted here if that is a list.
                    let empty = match (id.name.as_str(), expected) {
                        ("List", Some(t @ Ty::List(_)))
                        | ("Map", Some(t @ Ty::Map(..)))
                        | ("Set", Some(t @ Ty::Set(_)))
                        | ("Deque", Some(t @ Ty::Deque(_))) => Some(t.clone()),
                        _ => None,
                    };
                    if let (Some(t), true) = (&empty, args.is_empty()) {
                        return t.clone();
                    }
                    let collection = ["List", "Map", "Set", "Deque"].contains(&id.name.as_str());
                    if collection && args.is_empty() {
                        self.err(
                            Diagnostic::error(
                                "C0234",
                                format!("can't tell what this `{}` holds", id.name),
                                span,
                            )
                            .with_label("write its type arguments")
                            .with_note(format!("as in `{}<int>()`", id.name)),
                        );
                        return Ty::Unknown;
                    }
                    // The types this phase builds aren't functions. A type a later phase
                    // brings (`ModelError`, `AgentError`) may well be made by calling it.
                    const NOT_CALLED: &[&str] = &[
                        "Option",
                        "Result",
                        "Buffer",
                        "Comparable",
                        "Equatable",
                        "Hashable",
                        "From",
                    ];
                    if collection || NOT_CALLED.contains(&id.name.as_str()) {
                        let mut d = Diagnostic::error(
                            "C0207",
                            format!("`{}` is a type, not a function", id.name),
                            callee.span,
                        )
                        .with_label("can't be called");
                        d = match id.name.as_str() {
                            "List" | "Set" | "Deque" => d.with_note("a list is written `[a, b]`"),
                            "Map" => d.with_note("a map is written `[k: v]`"),
                            "Option" => d.with_note("an Option is made with `Some(x)` or `None`"),
                            "Result" => d.with_note("a Result is made with `Ok(x)` or `Err(e)`"),
                            "Buffer" => d.with_note("a buffer is made with `Buffer<int>(n)`"),
                            _ => d,
                        };
                        self.err(d);
                    }
                    return Ty::Unknown;
                }
                // Calling it is one of the two things a borrowed function is for.
                self.lending = Some((callee.span.start, callee.span.end));
                let ft = self.value(callee, None);
                self.lending = None;
                self.call_value(ft, args, &id.name, span)
            }
            ExprKind::Generic { base, args: targs } => {
                let tys: Vec<Ty> = targs.iter().map(|t| self.resolve(t)).collect();
                // `x?.Json<Seen>()`: read as one call, so it gets one error and not a
                // comparison's (decision 0102). On a `Result`, `(x?).Json<Seen>()` was meant.
                if let ExprKind::OptField {
                    base: inner, op, ..
                } = &base.kind
                {
                    self.optional_on_a_name(inner);
                    match self.receiver(inner) {
                        Ty::Option(_) => self.err(
                            Diagnostic::error(
                                "C0222",
                                "`?.` doesn't take a method that is given a type yet",
                                *op,
                            )
                            .with_label("before a call with `<...>`")
                            .with_note("take the value out first, as in `if (x is Some(v)) { ... }`, and call the method on it"),
                        ),
                        t if t.is_vague() => {}
                        t => {
                            self.not_optional(t, *op, inner.span);
                        }
                    }
                    self.args_unknown(args);
                    return Ty::Unknown;
                }
                if let ExprKind::Name(id) = &base.kind {
                    // Type arguments are for what takes some. A generic method of the type
                    // the code is in comes first, as it does without them, and any other
                    // member of that name is passed over. The code generator has the same
                    // order (`FnGen::called`): where the two differed, a call was checked as
                    // a function's and ran the method's code, whatever that used.
                    let own = self.own_method(&id.name);
                    let own = own.filter(|(_, sig)| !sig.generics.is_empty());
                    self.note_name_as(id, own.is_some());
                    if self.lookup_local(&id.name).is_none() {
                        if let Some((owner, sig)) = own {
                            self.value(base, None);
                            return self.own_call(&owner, &sig, tys, args, id, span);
                        }
                        if self.def(&id.name).is_some() {
                            let full = self.full(&id.name);
                            return self.construct(&full, Some(tys), args, expected, span, id.span);
                        }
                        if let Some(sig) = self.func(&id.name).cloned() {
                            return self.call_sig(&sig, &[], Some(&tys), args, &id.name, span);
                        }
                        let wanted = match id.name.as_str() {
                            "List" | "Set" | "Deque" | "Buffer" => Some(1),
                            "Map" => Some(2),
                            _ => None,
                        };
                        if let Some(n) = wanted.filter(|n| *n != tys.len()) {
                            self.err(
                                Diagnostic::error(
                                    "C0205",
                                    format!(
                                        "`{}` takes {n} type argument{}, found {}",
                                        id.name,
                                        if n == 1 { "" } else { "s" },
                                        tys.len()
                                    ),
                                    callee.span,
                                )
                                .with_label("wrong number of type arguments"),
                            );
                            self.args_unknown(args);
                            return Ty::Unknown;
                        }
                        let arg = |i: usize| Box::new(tys.get(i).cloned().unwrap_or(Ty::Unknown));
                        let made = match id.name.as_str() {
                            "List" => Some(Ty::List(arg(0))),
                            "Set" => Some(Ty::Set(arg(0))),
                            "Deque" => Some(Ty::Deque(arg(0))),
                            "Map" => Some(Ty::Map(arg(0), arg(1))),
                            _ => None,
                        };
                        if let Some(t) = made {
                            self.args_unknown(args);
                            // `List<float>(2)`: an empty one is all there is to ask for.
                            if let Some(first) = args.first() {
                                self.err(
                                    Diagnostic::error(
                                        "C0205",
                                        format!(
                                            "`{t}()` takes no arguments, but this passes {}",
                                            args.len()
                                        ),
                                        first.value.span,
                                    )
                                    .with_label("it makes an empty one")
                                    .with_note(
                                        "add the items afterwards, or write them out: `[1, 2]`",
                                    ),
                                );
                            }
                            self.check_keys(&t, callee.span);
                            return t;
                        }
                        if id.name == "Buffer" {
                            let elem = tys.first().cloned().unwrap_or(Ty::Unknown);
                            self.check_buffer_of(&elem, callee.span);
                            self.buffer_length(args, "Buffer", span);
                            return Ty::Buffer(Box::new(elem));
                        }
                    }
                }
                if let ExprKind::Field { base: inner, name } = &base.kind {
                    let types = Some(tys.as_slice());
                    if let Some(t) = self.call_in_full(base, name, types, args, expected, span) {
                        return t;
                    }
                    if std_ns::is_std(Span::at(self.base))
                        && matches!(&inner.kind, ExprKind::Name(b) if b.name == "Host")
                    {
                        return self.host_call_of(name, Some(&tys), args, span);
                    }
                    // `Console.Print<int>(3)`, `int.Parse<int>("3")`, `Shape.Dot<int>(3)`: of
                    // the language's modules and an enum's cases, none takes any.
                    let of_a_module = ["Console", "Log", "Assert", "Task"]
                        .iter()
                        .any(|m| self.is_std(inner, m))
                        || self.is_math(inner)
                        || matches!((&inner.kind, name.name.as_str()), (ExprKind::Name(id), "Parse")
                            if matches!(id.name.as_str(), "int" | "long" | "double"));
                    if of_a_module || self.is_a_case(inner, name) {
                        let before = self.other_errors();
                        let t = self.call(base, args, expected, span);
                        if self.other_errors() == before {
                            self.types_for_nothing(&name.name, name.span, callee.span);
                        }
                        return t;
                    }
                    // `int.Zero<T>()`, `3.As<T>()`: what an `extend` block added.
                    if let Some(sig) = self.ext_static(inner, &name.name) {
                        self.reach_added_static(inner, name);
                        return self.call_sig(&sig, &[], Some(&tys), args, &name.name, span);
                    }
                    // `Buffer.Count<T>(n)`: a built-in type has no such member.
                    if self.built_type_member(inner, name) {
                        self.args_unknown(args);
                        return Ty::Unknown;
                    }
                    let bt = self.receiver(inner);
                    if self.is_js_value(&bt) {
                        return self.js_value_call(name, Some(&tys), args, span);
                    }
                    if let Some(sig) = self.ext_method_at(&bt, name) {
                        self.reach_added(&bt, name);
                        return self.call_sig(&sig, &[], Some(&tys), args, &name.name, span);
                    }
                    let timed = matches!(bt, Ty::Task(_)) && name.name == "WithTimeout";
                    if !timed && self.memberless(&bt, &name.name) {
                        self.no_members(&bt, name);
                        self.args_unknown(args);
                        return Ty::Unknown;
                    }
                    if let Ty::Named(tn, _) | Ty::TypeName(tn) = &bt {
                        self.reach(tn, &name.name, name.span);
                        self.note_member(tn, &name.name);
                    }
                    if let Ty::Named(tn, targs2) = &bt {
                        if let Some(sig) = self.method_of(tn, &name.name) {
                            let subst = self.type_subst(tn, targs2);
                            return self.call_sig(&sig, &subst, Some(&tys), args, &name.name, span);
                        }
                    }
                    if let Ty::TypeName(tn) = &bt {
                        let found = self.method_of(tn, &name.name).filter(|m| m.is_static);
                        if let Some(sig) = found {
                            return self.call_sig(&sig, &[], Some(&tys), args, &name.name, span);
                        }
                    }
                    // `Stack.Count<int>()`, `stack.Count<int>()`: the program's own type,
                    // and it has no such method.
                    if let Ty::Named(tn, _) | Ty::TypeName(tn) = &bt {
                        if self.def(tn).is_some() {
                            let kind = if matches!(bt, Ty::TypeName(_)) {
                                "static method"
                            } else {
                                "method"
                            };
                            self.err(
                                Diagnostic::error(
                                    "C0203",
                                    format!("`{tn}` has no {kind} `{}`", name.name),
                                    name.span,
                                )
                                .with_label("not found"),
                            );
                        }
                    }
                    // `xs.Count<int>(4)`, `xs.Get<int>("a")`: nothing the language's own types
                    // have takes type arguments. Read as the call without them, which is what
                    // is built, and which says what else is wrong with it (fuzz seed 1730:
                    // the first checked clean, and couldn't be built).
                    let language_s = !bt.is_vague()
                        && !matches!(
                            bt,
                            Ty::Named(..) | Ty::TypeName(_) | Ty::Param(_) | Ty::Never
                        );
                    if language_s {
                        let before = self.other_errors();
                        let t = if timed {
                            self.with_timeout(inner, name, args, span)
                        } else {
                            self.receiver = members::receiver(inner);
                            self.call_member(bt, name, args, expected, span)
                        };
                        if self.other_errors() == before {
                            self.types_for_nothing(&name.name, name.span, callee.span);
                        }
                        return t;
                    }
                    self.args_unknown(args);
                    return Ty::Unknown;
                }
                // A method of the type the code is in that takes no type arguments, and is
                // given some: checked like any call, their number included.
                if let ExprKind::Name(id) = &base.kind {
                    if let (Some((owner, sig)), None) =
                        (self.own_method(&id.name), self.lookup_local(&id.name))
                    {
                        self.value(base, None);
                        return self.own_call(&owner, &sig, tys, args, id, span);
                    }
                }
                // `Some<int>(3)`, `panic<int>("...")`: the language's own, called by name.
                if let ExprKind::Name(id) = &base.kind {
                    if matches!(id.name.as_str(), "Some" | "Ok" | "Err" | "panic" | "todo")
                        && self.lookup_local(&id.name).is_none()
                    {
                        let before = self.other_errors();
                        let t = self.call(base, args, expected, span);
                        if self.other_errors() == before {
                            self.types_for_nothing(&id.name, id.span, callee.span);
                        }
                        return t;
                    }
                }
                // Type arguments on something that takes none: `None<T>(n)`, `x<int>()`.
                let t = self.value(base, None);
                // A generic method of the type the code is in, called by its bare name
                // (`Same<int>(2)`), is a function, and its type arguments are its own.
                if !t.is_vague() && !matches!(t, Ty::Func(..)) {
                    self.err(
                        Diagnostic::error("C0205", "this takes no type arguments", base.span)
                            .with_label("not a generic function or type"),
                    );
                } else if let (Ty::Func(..), ExprKind::Name(id)) = (&t, &base.kind) {
                    // `at<int>(1)` where `at` is a lambda kept in a local: a lambda isn't
                    // generic, and this once checked clean and couldn't be built (fuzz seed 36).
                    if self.lookup_local(&id.name).is_some() {
                        self.err(
                            Diagnostic::error(
                                "C0205",
                                format!("`{}` is a function kept in a value, and takes no type arguments", id.name),
                                base.span,
                            )
                            .with_label("a lambda isn't generic")
                            .with_note("call it without them: its parameters already have their types"),
                        );
                    }
                }
                self.args_unknown(args);
                Ty::Unknown
            }
            ExprKind::Field { base, name } => {
                if let Some(t) = self.call_in_full(callee, name, None, args, expected, span) {
                    return t;
                }
                if self.is_std(base, "Console") {
                    return self.console_call(name, args, span);
                }
                if std_ns::is_std(Span::at(self.base))
                    && matches!(&base.kind, ExprKind::Name(b) if b.name == "Host")
                {
                    return self.host_call(name, args, span);
                }
                if self.is_std(base, "Log") {
                    return self.log_call(name, args, span);
                }
                if self.is_math(base) {
                    return self.math_call(name, args, expected, span);
                }
                if self.is_std(base, "Assert") {
                    return self.assert_call(name, args, span);
                }
                if self.is_std(base, "Task") {
                    return self.task_call(name, args, span);
                }
                if let Some(sig) = self.ext_static(base, &name.name) {
                    self.reach_added_static(base, name);
                    return self.call_sig(&sig, &[], None, args, &name.name, span);
                }
                // `int.Parse(text)`: the number, or `None` if the text isn't one.
                if let (ExprKind::Name(id), "Parse") = (&base.kind, name.name.as_str()) {
                    let number = match id.name.as_str() {
                        "int" => Some(Ty::Int),
                        "long" => Some(Ty::Long),
                        "double" => Some(Ty::Double),
                        _ => None,
                    };
                    if let Some(t) = number {
                        if args.len() != 1 {
                            self.err(Diagnostic::error(
                                "C0205",
                                format!(
                                    "`{}.Parse` takes 1 argument, found {}",
                                    id.name,
                                    args.len()
                                ),
                                span,
                            ));
                            self.args_unknown(args);
                        } else {
                            let at = self.value(&args[0].value, Some(&Ty::Str));
                            self.expect_ty(args[0].value.span, &at, &Ty::Str);
                        }
                        return Ty::Option(Box::new(t));
                    }
                }
                // `string.FromCode(n)`: the one-unit string, or `None` (decision 0042).
                if let (ExprKind::Name(id), "FromCode") = (&base.kind, name.name.as_str()) {
                    if id.name == "string" && self.type_word("string") {
                        if args.len() != 1 || args[0].name.is_some() {
                            self.err(Diagnostic::error(
                                "C0205",
                                format!("`string.FromCode` takes 1 argument, found {}", args.len()),
                                span,
                            ));
                            self.args_unknown(args);
                        } else {
                            let at = self.value(&args[0].value, Some(&Ty::Int));
                            self.expect_ty(args[0].value.span, &at, &Ty::Int);
                        }
                        return Ty::Option(Box::new(Ty::Str));
                    }
                }
                if self.built_type_member(base, name) {
                    self.args_unknown(args);
                    return Ty::Unknown;
                }
                let bt = self.receiver(base);
                if bt.is_vague() && self.holes.contains(&base.span) {
                    self.args_unknown(args);
                    return Ty::Never;
                }
                if matches!(bt, Ty::Task(_))
                    && name.name == "WithTimeout"
                    && self.ext_method(&bt, "WithTimeout").is_none()
                {
                    return self.with_timeout(base, name, args, span);
                }
                self.receiver = members::receiver(base);
                self.call_member(bt, name, args, expected, span)
            }
            // `x?.Method(...)`: call it on the value inside, and wrap the result.
            ExprKind::OptField { base, name, op } => {
                self.optional_on_a_name(base);
                let bt = self.receiver(base);
                match bt {
                    Ty::Option(inner) => match self.call_member(*inner, name, args, None, span) {
                        t @ (Ty::Option(_) | Ty::Void | Ty::Never) => t,
                        t if t.is_vague() => Ty::Unknown,
                        t => Ty::Option(Box::new(t)),
                    },
                    t if t.is_vague() => {
                        self.args_unknown(args);
                        Ty::Unknown
                    }
                    t => {
                        let t = self.not_optional(t, *op, base.span);
                        self.call_member(t, name, args, expected, span)
                    }
                }
            }
            _ => {
                let ft = self.value(callee, None);
                // `todo()(2)`: calling a hole never gets as far as the call.
                if self.holes.contains(&callee.span) || ft == Ty::Never {
                    self.args_unknown(args);
                    return Ty::Never;
                }
                self.call_value(ft, args, "this", span)
            }
        }
    }

    /// `panic` takes one message.
    fn panic_args(&mut self, args: &[Arg], span: Span) {
        match args {
            [arg] if arg.name.is_none() => {
                let t = self.value(&arg.value, Some(&Ty::Str));
                self.expect_expr(&arg.value, &t, &Ty::Str);
            }
            _ => {
                self.args_unknown(args);
                let message = match args {
                    [_] => "`panic`'s message isn't named".to_string(),
                    _ => format!(
                        "`panic` takes one message, but this passes {}",
                        count(args.len(), "argument")
                    ),
                };
                self.err(
                    Diagnostic::error("C0205", message, span)
                        .with_label("expected `panic(\"message\")`"),
                );
            }
        }
    }

    /// `todo()` or `todo("why")`: code not written yet (decisions 0016 and 0031). It
    /// fits anywhere, and the warning says what would fit there: the type, what in scope
    /// has it, and what is one step away.
    ///
    /// Its type is the type wanted where it stands, so everything around it is checked
    /// and compiled as if the value were there. Where nothing says, it is unknown, which
    /// every check lets pass; and as a statement it never finishes, like `panic`.
    fn hole(&mut self, args: &[Arg], expected: Option<&Ty>, span: Span) -> Ty {
        let as_value = self.value_ctx;
        let mut why = None;
        match args {
            [] => {}
            [arg] if arg.name.is_none() => {
                let t = self.value(&arg.value, Some(&Ty::Str));
                self.expect_expr(&arg.value, &t, &Ty::Str);
                if let ExprKind::Lit(Lit::Str(parts)) = &arg.value.kind {
                    if let [StrSegment::Text(text)] = parts.as_slice() {
                        why = Some(text.trim().to_string()).filter(|w| !w.is_empty());
                    }
                }
            }
            _ => {
                self.args_unknown(args);
                let message = match args {
                    [_] => "`todo`'s message isn't named".to_string(),
                    _ => format!(
                        "`todo` takes at most one message, but this passes {}",
                        count(args.len(), "argument")
                    ),
                };
                self.err(
                    Diagnostic::error("C0205", message, span)
                        .with_label("expected `todo()` or `todo(\"why\")`"),
                );
            }
        }
        self.holes.push(span);
        let wanted = expected
            .filter(|t| !t.has_unknown() && !t.is_vague() && **t != Ty::Never)
            .cloned();
        let message = match &why {
            Some(w) => format!("unfinished code: {w}"),
            None => "unfinished code".to_string(),
        };
        let mut d = Diagnostic::warning("C0231", message, span);
        let visible = self.visible_names();
        let mut hole = crate::diag::Hole {
            ty: None,
            in_scope: Vec::new(),
            nearby: Vec::new(),
            functions: Vec::new(),
            locals: visible
                .iter()
                .map(|(n, t)| (n.clone(), t.to_string()))
                .collect(),
            definitions: self.hole_definitions(wanted.as_ref(), &visible),
            within: self.hole_enclosing(),
        };
        match &wanted {
            Some(Ty::Void) => {
                d = d.with_label("needs nothing: a statement goes here");
                hole.ty = Some("void".to_string());
            }
            Some(t) => {
                d = d.with_label(format!("needs {} `{t}`", article(&t.to_string())));
                hole.ty = Some(t.to_string());
                hole.in_scope = visible
                    .iter()
                    .filter(|(_, ty)| self.fits(ty, t))
                    .map(|(n, _)| n.clone())
                    .collect();
                hole.nearby = self.one_step_away(&visible, t);
                hole.functions = self.functions_returning(&visible, t);
                if !hole.in_scope.is_empty() {
                    d = d.with_note(format!(
                        "in scope with that type: {}",
                        some_of(&hole.in_scope)
                    ));
                }
                if !hole.nearby.is_empty() {
                    d = d.with_note(format!("one step away: {}", some_of(&hole.nearby)));
                }
                if !hole.functions.is_empty() {
                    d = d.with_note(format!("returning that type: {}", some_of(&hole.functions)));
                }
                if hole.in_scope.is_empty() && hole.nearby.is_empty() && hole.functions.is_empty() {
                    d = d.with_note("nothing in scope has that type or returns it");
                }
            }
            // A type is written but isn't one the program has: that error says so.
            None if expected.is_some_and(|t| !t.is_vague() && *t != Ty::Never) => {
                d = d.with_label("not written yet");
            }
            None if as_value => {
                d = d
                    .with_label("nothing here says what type it needs")
                    .with_note("where a type is written, as in `let total: int = todo();`, this says what would fit");
            }
            None => {
                d = d.with_label("not written yet");
            }
        }
        d.hole = Some(Box::new(hole));
        self.err(d);
        match wanted {
            // Where a value is wanted, the hole is one, of that type.
            Some(t) if t != Ty::Void => t,
            // Where nothing says the type it is a value that never arrives (decision
            // 0035): every check lets it pass, and nothing that needs it runs.
            None if as_value => {
                self.untyped_holes.insert((span.start, span.end));
                Ty::Unknown
            }
            // A statement, or where nothing is wanted: it never finishes, like `panic`.
            _ => Ty::Never,
        }
    }

    /// Could a value of type `t` stand where a `wanted` is needed?
    fn fits(&self, t: &Ty, wanted: &Ty) -> bool {
        !t.is_vague()
            && !t.has_unknown()
            && *t != Ty::Never
            && *t != Ty::Void
            && self.assignable(t, wanted)
    }

    /// Every name that can be read here, with its type, nearest first: locals and
    /// parameters, then `this` and the fields and properties of the type the code is in,
    /// then top-level `let`s. A name that hides another counts once, as what it is here.
    /// Left out: the name being assigned to, and in a constructor or a field's initialiser
    /// the object itself, which isn't built yet (C0232).
    fn visible_names(&self) -> Vec<(String, Ty)> {
        let mut out: Vec<(String, Ty)> = Vec::new();
        let add = |name: &str, t: &Ty, out: &mut Vec<(String, Ty)>| {
            if name != "_" && !out.iter().any(|(n, _)| n == name) {
                out.push((name.to_string(), t.clone()));
            }
        };
        for (name, l) in self.is_bindings.iter().rev() {
            add(name, &l.ty, &mut out);
        }
        for scope in self.scopes.iter().rev() {
            let mut here: Vec<(&String, &Local)> = scope.iter().collect();
            here.sort_by_key(|(_, l)| std::cmp::Reverse(l.def.start));
            for (name, l) in here {
                add(name, &l.ty, &mut out);
            }
        }
        let building = self.ctx.in_ctor || self.ctx.in_init;
        if !self.ctx.in_static && !building {
            if let Some(def) = self.ctx.self_def.as_ref().and_then(|n| self.def(n)) {
                if let Some(this) = &self.ctx.self_ty {
                    add("this", this, &mut out);
                }
                for f in &def.fields {
                    add(&f.name, &f.ty, &mut out);
                }
                for (name, t) in &def.properties {
                    add(name, t, &mut out);
                }
            }
        }
        let mut globals: Vec<(&String, &Local)> = self.globals.iter().collect();
        globals.sort_by_key(|(_, l)| l.def.start);
        for (name, l) in globals {
            // A member of the type the code is in comes before a top-level `let` of the
            // same name, whether or not it can be read here.
            if self.ctx.self_def.is_some() && self.self_member(name).is_some() {
                continue;
            }
            add(name, &l.ty, &mut out);
        }
        // Dropped only now, so that what the assigned name hides stays hidden. `args` is offered
        // to a program that has used it: every other would be told of it at each hole.
        let handed = |n: &str| {
            n == ARGS && !self.types.6 && self.lookup_local(n).is_some_and(|l| l.def.is_empty())
        };
        out.retain(|(n, _)| self.assigning.as_deref() != Some(n) && !handed(n));
        out
    }

    /// What is one step from a visible name and would fit: the name wrapped (`Some(item)`
    /// where an `Item?` is wanted, `Ok(n)` where a `Result<int, E>` is), or a field or
    /// property of it (`item.Price`).
    fn one_step_away(&self, visible: &[(String, Ty)], wanted: &Ty) -> Vec<String> {
        const MOST: usize = 12;
        let mut out = Vec::new();
        for (name, t) in visible {
            let wrap = match wanted {
                Ty::Option(inner) if self.fits(t, inner) && !self.fits(t, wanted) => "Some",
                Ty::Result(ok, _) if self.fits(t, ok) && !self.fits(t, wanted) => "Ok",
                _ => continue,
            };
            out.push(format!("{wrap}({name})"));
        }
        // The language's own properties: `xs.Count`, `name.Length` (decision 0031's "one
        // step away", which the hole didn't keep until decision 0074).
        for (name, t) in visible {
            for member in ["Count", "Length", "IsEmpty"] {
                let own = self.syms.ext(t).and_then(|d| d.property(member));
                if let Some(mt) = own
                    .map(|(_, t)| t.clone())
                    .or_else(|| stdlib::member(t, member))
                {
                    if !matches!(mt, Ty::Func(..)) && self.fits(&mt, wanted) {
                        out.push(format!("{name}.{member}"));
                    }
                }
            }
        }
        for (name, t) in visible {
            let Ty::Named(n, args) = t else { continue };
            let Some(def) = self.def(n) else { continue };
            // `this.X` is `X`, already listed as a name in scope.
            if def.kind == DefKind::Enum || name == "this" {
                continue;
            }
            let subst = self.type_subst(n, args);
            // Never what this file can't use: an opaque type's fields seen from another
            // file (decision 0040), or a member private to another file.
            let walled = self.walled(n).is_some();
            let here = Span::at(self.base).file();
            let members = def
                .fields
                .iter()
                .filter(|f| !walled && !def.own.contains(&f.name))
                .map(|f| (&f.name, &f.ty))
                .chain(def.properties.iter().map(|(n, t)| (n, t)))
                .filter(|(n, _)| !n.starts_with(std_ns::UNSAID));
            for (member, mt) in members {
                let kept = self.names.is_some()
                    && def
                        .private_members
                        .get(member.as_str())
                        .is_some_and(|at| at.file() != here);
                if !kept && self.fits(&mt.subst(&subst), wanted) {
                    out.push(format!("{name}.{member}"));
                }
            }
        }
        out.truncate(MOST);
        out
    }

    /// What the types a hole involves are made of, one level deep: the type it wants and
    /// the types of what is in scope, as declarations (decision 0074).
    fn hole_definitions(&self, wanted: Option<&Ty>, visible: &[(String, Ty)]) -> Vec<String> {
        const MOST: usize = 8;
        let mut names: Vec<String> = Vec::new();
        let collect = |t: &Ty, names: &mut Vec<String>| {
            let mut stack = vec![t.clone()];
            while let Some(t) = stack.pop() {
                if let Ty::Named(n, _) = &t {
                    if !names.contains(n) {
                        names.push(n.clone());
                    }
                }
                stack.extend(t.parts().into_iter().map(|p| (*p).clone()));
            }
        };
        if let Some(t) = wanted {
            collect(t, &mut names);
        }
        for (_, t) in visible {
            collect(t, &mut names);
        }
        names
            .iter()
            .filter_map(|n| {
                let def = self.def(n)?;
                if self.walled(n).is_some() {
                    return Some(format!("opaque {} {}", kind_word(def.kind), short_type(n)));
                }
                Some(declaration(def))
            })
            .take(MOST)
            .collect()
    }

    /// The function or method a hole is in, as its signature: `int Steps(List<Cell> seen,
    /// Cell start) uses Net`.
    fn hole_enclosing(&self) -> Option<String> {
        let name = self.ctx.fn_name.as_ref()?;
        let sig = match &self.ctx.state_key {
            Some(k) if k.contains('#') => {
                let (owner, m) = k.split_once('#')?;
                self.method_of(owner, m)?.clone()
            }
            _ => self.func(name)?.clone(),
        };
        let params: Vec<String> = sig
            .params
            .iter()
            .map(|p| format!("{} {}", p.ty, p.name))
            .collect();
        let shown = sig.name.rsplit('.').next().unwrap_or(&sig.name);
        let mut out = format!(
            "{}{} {shown}({})",
            if sig.is_async { "async " } else { "" },
            sig.ret,
            params.join(", ")
        );
        if !sig.uses.is_empty() {
            out.push_str(&format!(" uses {}", sig.uses.join(", ")));
        }
        Some(out)
    }

    /// What can be called here by its bare name and returns a `wanted`: locals that hold
    /// a function, the methods of the type the code is in (its interfaces' default ones
    /// included), then top-level functions. Generic ones are left out, since what they
    /// return depends on the call; so is the function the hole is in.
    fn functions_returning(&self, visible: &[(String, Ty)], wanted: &Ty) -> Vec<String> {
        if matches!(wanted, Ty::Void) {
            return Vec::new();
        }
        let list = |ps: &[Ty]| ps.iter().map(Ty::to_string).collect::<Vec<_>>().join(", ");
        let show = |f: &FnSig| {
            let ps: Vec<Ty> = f.params.iter().map(|p| p.ty.clone()).collect();
            format!("{}({})", f.name, list(&ps))
        };
        let fits = |f: &FnSig| f.generics.is_empty() && self.fits(&f.call_ret(), wanted);
        let mut out = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for (name, t) in visible {
            seen.push(name.clone());
            if let Ty::Func(ps, ret, _) = t {
                if self.fits(ret, wanted) {
                    out.push(format!("{name}({})", list(ps)));
                }
            }
        }
        let building = self.ctx.in_ctor || self.ctx.in_init;
        if let Some(def) = self.ctx.self_def.as_ref().and_then(|n| self.def(n)) {
            let mut methods: Vec<FnSig> = def.methods.clone();
            for iface in def.seen_interfaces() {
                let Ty::Named(n, _) = iface else { continue };
                let theirs = self.def(n).map(|d| d.methods.clone()).unwrap_or_default();
                for m in theirs {
                    if m.has_body && !methods.iter().any(|x| x.name == m.name) {
                        methods.extend(self.method_of(&def.name, &m.name));
                    }
                }
            }
            for m in &methods {
                if m.name.starts_with(std_ns::UNSAID)
                    || seen.contains(&m.name)
                    || (!m.is_static && (self.ctx.in_static || building))
                {
                    continue;
                }
                seen.push(m.name.clone());
                if fits(m) && self.ctx.fn_name.as_deref() != Some(&m.name) {
                    out.push(show(m));
                }
            }
        }
        // In a project, only the functions this file can write, by the names it writes.
        let writable: Option<HashMap<&str, &str>> = self.names.map(|n| {
            let here = Span::at(self.base);
            n.visible(here)
                .map(|short| (n.full(short, here), short))
                .collect()
        });
        let mut funcs: Vec<&FnSig> = self.syms.funcs.values().collect();
        funcs.sort_by_key(|f| f.span.start);
        for f in funcs {
            let written = match &writable {
                Some(map) => match map.get(f.name.as_str()) {
                    Some(short) => *short,
                    None => continue,
                },
                None => f.name.as_str(),
            };
            let own = self.ctx.self_def.is_none() && self.ctx.fn_name.as_deref() == Some(&f.name);
            if written != "Main" && !own && !seen.iter().any(|s| s == written) && fits(f) {
                let mut shown = f.clone();
                shown.name = written.to_string();
                out.push(show(&shown));
            }
        }
        out
    }

    /// A loop body: the only place `break` and `continue` can appear.
    fn loop_body(&mut self, body: &Expr) {
        self.ctx.loops += 1;
        let saved = std::mem::replace(&mut self.ctx.in_header, false);
        self.stmt_expr(body);
        self.ctx.in_header = saved;
        self.ctx.loops -= 1;
    }

    /// A loop's condition, step, initialiser or range.
    fn header<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = std::mem::replace(&mut self.ctx.in_header, true);
        let out = f(self);
        self.ctx.in_header = saved;
        out
    }

    /// `int(x)`, `double(x)` and the other numeric conversions (spec chapter 2).
    fn conversion(&mut self, name: &str, args: &[Arg]) -> Option<Ty> {
        let target = match name {
            "byte" => Ty::Byte,
            "int" => Ty::Int,
            "long" => Ty::Long,
            "float" => Ty::Float,
            "double" => Ty::Double,
            _ => return None,
        };
        let [arg] = args else {
            return None;
        };
        if arg.name.is_some() {
            return None;
        }
        // A literal takes the target type: `long(3000000000)` is fine, `byte(300)` isn't.
        // Anything else keeps its own type; that's what's converted.
        let hint = (literal_rank(&arg.value) > 0).then_some(&target);
        let t = self.value(&arg.value, hint);
        if !t.is_numeric() && !t.is_vague() && t != Ty::Never {
            let mut d = Diagnostic::error(
                "C0204",
                format!("`{name}(...)` converts numbers, but this is `{t}`"),
                arg.value.span,
            )
            .with_label(format!("this is `{t}`"));
            if t == Ty::Str && matches!(name, "int" | "long" | "double") {
                d = d.with_note(format!(
                    "to read a number from text, use `{name}.Parse(text)`, which is `None` when the text isn't one"
                ));
            }
            self.err(d);
        }
        Some(target)
    }

    /// `x?.y` on a value that isn't optional. Gives the type to read the member of: for a
    /// `Result`, what an `Ok` holds, since `(x?).y` is what was meant, as Rust writes it.
    fn not_optional(&mut self, t: Ty, op: Span, base: Span) -> Ty {
        if let Ty::Result(ok, _) = &t {
            self.err(
                Diagnostic::error(
                    "C0222",
                    format!("`?.` reads a member of an optional value, but this is `{t}`"),
                    op,
                )
                .with_label("not optional")
                .with_note("to pass the `Err` on and then read the member, give the `?` parentheses of its own")
                .with_fix(
                    "pass the `Err` on first",
                    vec![
                        Edit {
                            span: Span::at(base.start),
                            replacement: "(".into(),
                        },
                        Edit {
                            span: op,
                            replacement: "?).".into(),
                        },
                    ],
                ),
            );
            return (**ok).clone();
        }
        self.err(
            Diagnostic::error(
                "C0222",
                format!("`?.` needs an optional value, but this is `{t}`"),
                op,
            )
            .with_certain_fix(
                "use `.`",
                vec![Edit {
                    span: op,
                    replacement: ".".into(),
                }],
            ),
        );
        t
    }

    /// `let folded: int? = xs.Fold(None, (acc, x) => ...)`: the seed says nothing of `U`,
    /// so what is expected does, before the function is checked; otherwise `acc` would be
    /// checked as an Option of nothing known, and a member of it let through (fuzz seeds 42
    /// and 46). Returns the generic parameters settled, which `params` and `generics` no
    /// longer hold. Its own function, never inlined, so that `method_call`'s frame stays
    /// small: a chain of 9,000 calls goes 9,000 frames deep.
    #[inline(never)]
    fn preset_generics(
        &mut self,
        ret: &Ty,
        expected: Option<&Ty>,
        args: &[Arg],
        params: &mut [ParamSig],
        generics: &mut Vec<String>,
    ) -> Vec<(String, Ty)> {
        let mut preset: Vec<(String, Ty)> = Vec::new();
        let Some(exp) = expected.filter(|e| !e.has_unknown() && !e.is_vague()) else {
            return preset;
        };
        let mut found = Vec::new();
        self.unify(ret, exp, &mut found);
        for (n, t) in found {
            let seeded_vaguely = params
                .iter()
                .zip(args)
                .any(|(p, a)| p.ty == Ty::Param(n.clone()) && vague_literal(&a.value));
            if generics.contains(&n) && !t.has_unknown() && seeded_vaguely {
                generics.retain(|g| *g != n);
                preset.push((n, t));
            }
        }
        for p in params.iter_mut() {
            p.ty = p.ty.subst(&preset);
        }
        preset
    }

    /// `base.name(args)` where `base` has type `bt`.
    fn method_call(
        &mut self,
        bt: Ty,
        name: &Ident,
        args: &[Arg],
        expected: Option<&Ty>,
        span: Span,
    ) -> Ty {
        // `panic("x").Area()`: the call is never reached, so neither is its result.
        if bt == Ty::Never {
            self.args_unknown(args);
            return Ty::Never;
        }
        // `Http.Serve(handler)`: what the handler touches and mentions, a lambda's body
        // included, is kept under a key of the call's own, and a handler that keeps state
        // is refused (`state.rs`, C0295).
        if name.name == "Serve" && !self.ctx.serving {
            let serves = matches!(&bt, Ty::TypeName(tn) if self.def(tn).is_some_and(|d| {
                std_ns::is_std(d.span) && crate::project::short(&d.name) == "Http"
            }));
            if serves {
                let written = args.first().map_or(span, |a| a.value.span);
                let key = self.note_handler(span, written);
                self.ctx.frames.push((key.clone(), self.scopes.len()));
                self.ctx.serving = true;
                let result = self.method_call(bt, name, args, expected, span);
                self.ctx.serving = false;
                self.ctx.frames.pop();
                if let Some(a) = args.first() {
                    self.note_handler_value(&key, &a.value);
                }
                return result;
            }
        }
        if self.is_js_value(&bt) {
            return self.js_value_call(name, None, args, span);
        }
        if let Ty::Named(tn, _) | Ty::TypeName(tn) = &bt {
            self.reach(tn, &name.name, name.span);
            self.note_member(tn, &name.name);
        }
        if let Some(t) = self.nothing_of_the_kind(&bt, name, Some((args, span))) {
            return t;
        }
        let scalar = bt.is_numeric() || matches!(bt, Ty::Bool | Ty::Str);
        if scalar && name.name == "ToString" && args.is_empty() {
            return Ty::Str;
        }
        // Numbers and strings are `Comparable` to their own type, and so are tuples, records
        // and enums made of them (decision 0050).
        if name.name == "CompareTo" {
            let own = matches!(&bt, Ty::Named(n, _) if self.method_of(n, "CompareTo").is_some());
            let structural = matches!(
                bt,
                Ty::Bool | Ty::Tuple(_) | Ty::Option(_) | Ty::Result(..) | Ty::Named(..)
            );
            if bt.is_numeric() || bt == Ty::Str || (structural && !own && self.can_order(&bt)) {
                return self.compare_to(&bt, args, span);
            }
        }
        // What an `extend` block added to a type the program didn't declare.
        if let Some(sig) = self.ext_method_at(&bt, name) {
            self.reach_added(&bt, name);
            self.note_member(&bt.to_string(), &name.name);
            return self.call_sig(&sig, &[], None, args, &name.name, span);
        }
        // `words.ToString(w => w.Length > 3)`: a member every value has, called on a type
        // the language has. `member` gives no type for one there, so its arguments went
        // unchecked, and only the code generator refused the call (the fuzzer's seed 220,
        // 12 December 2026). Here it is held to what it takes.
        let has_own = bt.is_numeric()
            || matches!(
                bt,
                Ty::Bool
                    | Ty::Str
                    | Ty::List(_)
                    | Ty::Map(..)
                    | Ty::Set(_)
                    | Ty::Deque(_)
                    | Ty::Buffer(_)
                    | Ty::Tuple(_)
                    | Ty::Option(_)
                    | Ty::Result(..)
            );
        if has_own && !bt.has_unknown() {
            if let Some(sig) = universal_member(&name.name) {
                return self.call_value(sig, args, &name.name, span);
            }
        }
        match &bt {
            Ty::TypeName(tn) => {
                let tn = tn.clone();
                if let Some(def) = self.def(&tn).cloned() {
                    if let Some(case) = def.seen_case(&name.name) {
                        return match &case.fields {
                            Some(fields) => {
                                let mut subst = Vec::new();
                                if let Some(Ty::Named(n, a)) = expected {
                                    if *n == tn {
                                        subst = known(self.type_subst(n, a));
                                    }
                                }
                                let label = format!("{tn}.{}", case.name);
                                let inferred = self.check_args(
                                    fields,
                                    &subst,
                                    args,
                                    &label,
                                    span,
                                    &def.generics,
                                );
                                let made = Ty::Named(
                                    tn.clone(),
                                    def.generics
                                        .iter()
                                        .map(|g| {
                                            inferred
                                                .iter()
                                                .find(|(n, _)| n == g)
                                                .map(|(_, t)| t.clone())
                                                .unwrap_or(Ty::Unknown)
                                        })
                                        .collect(),
                                );
                                self.check_keys(&made, name.span);
                                made
                            }
                            None => {
                                let passed: Vec<Span> = args.iter().map(|a| a.value.span).collect();
                                let end = self.close_of_call(name.span, &passed);
                                let d = Diagnostic::error(
                                    "C0207",
                                    format!(
                                        "`{tn}.{}` has no data, so it can't be called",
                                        case.name
                                    ),
                                    span,
                                );
                                self.err(match end {
                                    Some(end) => d.with_certain_fix(
                                        "remove the parentheses",
                                        vec![Edit {
                                            span: Span::new(name.span.end as usize, end as usize),
                                            replacement: String::new(),
                                        }],
                                    ),
                                    None => d,
                                });
                                Ty::Named(tn, Vec::new())
                            }
                        };
                    }
                    if let Some(sig) = def.method(&name.name).cloned() {
                        if !sig.is_static {
                            self.err(
                                Diagnostic::error(
                                    "C0225",
                                    format!("`{tn}.{}` isn't static; call it on a value", sig.name),
                                    name.span,
                                )
                                .with_label("needs an instance"),
                            );
                        }
                        let made = self.call_sig(
                            &sig,
                            &[],
                            None,
                            args,
                            &format!("{tn}.{}", sig.name),
                            span,
                        );
                        if std_ns::is_std(def.span) && crate::project::short(&def.name) == "Body" {
                            for a in args {
                                self.secret_in_body(&a.value);
                            }
                        }
                        return made;
                    }
                }
                let mt = self.member(&bt, name);
                self.call_value(mt, args, &name.name, span)
            }
            Ty::Named(tn, targs) => {
                let tn = tn.clone();
                let subst = self.type_subst(&tn, targs);
                if let Some(sig) = self.method_of(&tn, &name.name) {
                    if sig.is_static {
                        // `length.Hours()`, which makes one of that many hours, was meant to
                        // read them.
                        let how = self.how_in_std(&tn, name);
                        self.err(
                            Diagnostic::error(
                                "C0225",
                                format!(
                                    "`{tn}.{}` is static; call it on the type: `{tn}.{}(...)`",
                                    sig.name, sig.name
                                ),
                                name.span,
                            )
                            .with_notes(how.clone()),
                        );
                        if how.is_some() {
                            self.args_unknown(args);
                            return Ty::Unknown;
                        }
                    }
                    return self.call_sig(
                        &sig,
                        &subst,
                        None,
                        args,
                        &format!("{tn}.{}", sig.name),
                        span,
                    );
                }
                // Every value has `ToString()` (decision 0015).
                if name.name == "ToString" && args.is_empty() {
                    return Ty::Str;
                }
                let mt = self.member(&bt, name);
                self.call_value(mt, args, &name.name, span)
            }
            Ty::Tuple(_) if name.name == "ToString" && args.is_empty() => Ty::Str,
            // `()` and a function have what every value has, and its arguments are counted as
            // any other value's are: `().ToString(1)` once passed here and couldn't be built.
            Ty::Void | Ty::Func(..) if universal_member(&name.name).is_some() => {
                let mt = universal_member(&name.name).unwrap_or(Ty::Unknown);
                self.call_value(mt, args, &name.name, span)
            }
            Ty::Param(p) => {
                // Every value has `ToString()`, and a `Comparable<T>` bound gives `CompareTo`.
                if name.name == "ToString" && args.is_empty() {
                    return Ty::Str;
                }
                let comparable = self.ctx.bounds.iter().find_map(|(n, bs)| {
                    bs.iter().filter(|_| n == p).find_map(|b| match b {
                        // `Comparable<int>` compares with an `int`; plain `Comparable`,
                        // with its own type.
                        Ty::Opaque(i, a) if i == "Comparable" => {
                            Some(a.first().cloned().unwrap_or_else(|| bt.clone()))
                        }
                        _ => None,
                    })
                });
                if let (Some(other), "CompareTo") = (comparable, name.name.as_str()) {
                    return self.compare_to(&other, args, span);
                }
                // A method of its bound is called as the interface's own is: its parameters
                // have names there, which every type that implements it keeps.
                let bound = self.ctx.bounds.iter().filter(|(n, _)| n == p);
                let of = bound.flat_map(|(_, bs)| bs).find_map(|b| match b {
                    Ty::Named(i, a) => Some((i.clone(), a.clone(), self.method_of(i, &name.name)?)),
                    _ => None,
                });
                if let Some((iface, targs, sig)) = of {
                    self.note_member(&iface, &name.name);
                    let subst = self.type_subst(&iface, &targs);
                    self.locals
                        .names
                        .push((name.span, Named::Member(iface, name.name.clone())));
                    return self.call_sig(&sig, &subst, None, args, &name.name, span);
                }
                let mt = self.member(&bt, name);
                self.call_value(mt, args, &name.name, span)
            }
            Ty::Option(_) | Ty::Result(..) if stdlib::option_method(&bt, &name.name).is_none() => {
                if name.name == "ToString" && args.is_empty() {
                    return Ty::Str;
                }
                let mt = self.member(&bt, name);
                self.call_value(mt, args, &name.name, span)
            }
            // The standard library's own types (`check/stdlib.rs`), and `Map`, `AndThen` and
            // `OrElse` of an Option or a Result.
            Ty::List(_)
            | Ty::Str
            | Ty::Map(..)
            | Ty::Set(_)
            | Ty::Deque(_)
            | Ty::Buffer(_)
            | Ty::Option(_)
            | Ty::Result(..)
            | Ty::Stream(_) => {
                if name.name == "ToString" && args.is_empty() && !matches!(bt, Ty::Stream(_)) {
                    return Ty::Str;
                }
                if name.name == "Slice" && args.len() == 1 {
                    let at = self.value(&args[0].value, Some(&stdlib::range()));
                    self.expect_int_range(args[0].value.span, &at);
                    return bt;
                }
                // `Contains` and `IndexOf` compare items with `==`, so they ask of the item
                // type what `==` does: a list of `JsValue`s was searched by identity.
                if let (Ty::List(e), "Contains" | "IndexOf") = (&bt, name.name.as_str()) {
                    if let Some(why) = self.uncomparable(e) {
                        self.err(
                            Diagnostic::error("C0204", format!("`{e}` values can't be compared, so a list of them can't be searched"), name.span)
                                .with_label(why),
                        );
                    } else {
                        self.ask_equal(e, &format!("`{}`", name.name), name.span);
                    }
                }
                let method = stdlib::member(&bt, &name.name)
                    .or_else(|| stdlib::option_method(&bt, &name.name));
                if method.is_some() {
                    self.note_own_member(name);
                }
                if let (
                    Ty::List(_) | Ty::Option(_) | Ty::Result(..) | Ty::Stream(_),
                    Some(Ty::Func(ps, ret, _)),
                ) = (&bt, method)
                {
                    let e = match &bt {
                        Ty::List(e) | Ty::Stream(e) => (**e).clone(),
                        _ => Ty::Unknown,
                    };
                    // `Select<U>`, `SortBy<K>`: work the type out from the arguments.
                    let generics: Vec<String> = stdlib::generics(&bt, &name.name)
                        .iter()
                        .map(|g| g.to_string())
                        .collect();
                    let mut params: Vec<ParamSig> = ps
                        .iter()
                        .enumerate()
                        .map(|(i, t)| ParamSig {
                            name: format!("#{i}"),
                            ty: t.clone(),
                            default: None,
                            span: Span::new(0, 0),
                        })
                        .collect();
                    let mut generics = generics;
                    let preset =
                        self.preset_generics(&ret, expected, args, &mut params, &mut generics);
                    let mut inferred =
                        self.check_args(&params, &[], args, &name.name, span, &generics);
                    inferred.extend(preset);
                    if stdlib::needs_order(&name.name) {
                        let ordered = match inferred.first() {
                            Some((_, k)) => k.clone(),
                            None if generics.is_empty() => e.clone(),
                            None => Ty::Unknown,
                        };
                        if !self.can_order(&ordered) {
                            let mut d = Diagnostic::error(
                                "C0229",
                                format!(
                                    "`{}` needs values that can be put in order, and `{ordered}` can't",
                                    name.name
                                ),
                                name.span,
                            )
                            .with_label(
                                "needs numbers, strings, or tuples, records and enums made of them",
                            );
                            if let Some(note) = self.order_note(&ordered) {
                                d = d.with_note(note);
                            }
                            self.err(d);
                        }
                    }
                    // Only the method's own `U` or `K` can be left over: a `T` here belongs to
                    // the function this code is in.
                    let unknown: Vec<(String, Ty)> =
                        generics.iter().map(|g| (g.clone(), Ty::Unknown)).collect();
                    // `$F`, a `Result`'s new error type, may be `void`: `Err(())` is a value.
                    // So is `Ok(())`, which `AndThen`'s function may give: a `Result` that
                    // holds nothing, and not nothing.
                    let may_hold_nothing = |n: &str| {
                        n == "$F" || (name.name == "AndThen" && matches!(bt, Ty::Result(..)))
                    };
                    if let Some((_, t)) = inferred
                        .iter()
                        .find(|(n, t)| (*t == Ty::Void && !may_hold_nothing(n)) || t.has_never())
                    {
                        let why = if *t == Ty::Void {
                            "gives nothing back"
                        } else {
                            "never returns"
                        };
                        self.err(
                            Diagnostic::error(
                                "C0204",
                                format!(
                                    "`{}` needs a function that gives a value, and this one {why}",
                                    name.name
                                ),
                                args.last().map_or(span, |a| a.value.span),
                            )
                            .with_label(why),
                        );
                    }
                    let mut made = ret.subst(&inferred).subst(&unknown);
                    // `let ws: List<List<int>> = xs.Select(x => []);`: what is expected
                    // says what `U` is, and so what each argument is wanted as.
                    if let (true, Some(exp)) = (made.has_unknown(), expected) {
                        if !exp.has_unknown() && self.assignable(&made, exp) {
                            let mut all = inferred.clone();
                            let mut found = Vec::new();
                            self.unify(&ret, exp, &mut found);
                            for (n, t) in found {
                                if generics.contains(&n) && !t.has_unknown() {
                                    all.retain(|(m, _)| *m != n);
                                    all.push((n, t));
                                }
                            }
                            for (p, a) in params.iter().zip(args) {
                                let wanted = p.ty.subst(&all).subst(&unknown);
                                // Checked before `U` was known, so once more now it is:
                                // `let d: double? = xs.Fold(None, (acc, x) => Some(x));`.
                                let found = self.types.at(a.value.span);
                                self.expect_expr(&a.value, &found, &wanted);
                                if !wanted.has_unknown() {
                                    self.wants
                                        .insert((a.value.span.start, a.value.span.end), wanted);
                                }
                            }
                            made = ret.subst(&all).subst(&unknown);
                        }
                    }
                    // A stream's `Select` with a function that starts a task awaits each, so
                    // the stream is of what the tasks produce (decision 0060). `Where` and
                    // `Take` of a stream of tasks wait for none of them.
                    if let (Ty::Stream(_), Ty::Stream(inner)) = (&bt, &made) {
                        if let Ty::Task(produced) = &**inner {
                            if name.name == "Select" {
                                made = Ty::Stream(produced.clone());
                            }
                        }
                    }
                    self.check_keys(&made, name.span);
                    // `Distinct` keeps one of each, so its elements are compared by value.
                    if name.name == "Distinct" {
                        match self.meets(&e, &Ty::Opaque("Hashable".into(), Vec::new())) {
                            Err(Some((p, bound))) => {
                                self.ask_bound(&p, &bound, "`Distinct`", name.span)
                            }
                            _ => self.check_keys(&Ty::Set(Box::new(e.clone())), name.span),
                        }
                    }
                    return made;
                }
                let mt = self.member(&bt, name);
                self.call_value(mt, args, &name.name, span)
            }
            _ => {
                self.args_unknown(args);
                if self.memberless(&bt, &name.name) {
                    self.no_members(&bt, name);
                }
                Ty::Unknown
            }
        }
    }

    /// `a.CompareTo(b)` from the standard `Comparable`: one argument of type `other`.
    fn compare_to(&mut self, other: &Ty, args: &[Arg], span: Span) -> Ty {
        if args.len() != 1 {
            self.err(Diagnostic::error(
                "C0205",
                format!("`CompareTo` takes 1 argument, found {}", args.len()),
                span,
            ));
            self.args_unknown(args);
            return Ty::Int;
        }
        let at = self.value(&args[0].value, Some(other));
        self.expect_ty(args[0].value.span, &at, other);
        Ty::Int
    }

    /// `Some(x)`, `Ok(x)`, `Err(e)`.
    /// `Some(Home())` where a `Place?` is wanted: a value of a type that implements the
    /// interface wanted is that interface's value inside, so the option made is a `Place?`,
    /// which the code generator builds directly (an option of a record can't become an
    /// option of an interface after it is made). Found by research K, 11 December 2026.
    fn as_interface_wanted(&self, t: Ty, want: Option<&Ty>) -> Ty {
        match want {
            Some(w @ Ty::Named(n, _))
                if t != *w
                    && !t.is_vague()
                    && self.def(n).is_some_and(|d| d.kind == DefKind::Interface)
                    && self.assignable(&t, w) =>
            {
                w.clone()
            }
            _ => t,
        }
    }

    /// `at` is the whole call, which is what an empty one is wrong about.
    fn builtin_ctor(
        &mut self,
        name: &str,
        args: &[Arg],
        expected: Option<&Ty>,
        at: Span,
    ) -> Option<Ty> {
        let one = |c: &mut Self, want: Option<Ty>| -> Ty {
            if args.len() != 1 {
                let span = args.first().map_or(at, |a| a.value.span);
                let mut d = Diagnostic::error(
                    "C0205",
                    format!("`{name}` takes 1 argument, found {}", args.len()),
                    span,
                );
                if args.is_empty() && want == Some(Ty::Void) {
                    d = d.with_certain_fix(
                        "write `()`, the only value of type `void`",
                        vec![Edit {
                            span: at,
                            replacement: format!("{name}(())"),
                        }],
                    );
                }
                c.err(d);
                c.args_unknown(args);
                return want.unwrap_or(Ty::Unknown);
            }
            let a = &args[0].value;
            // What it holds has no name to give.
            if let Some(n) = &args[0].name {
                c.err(no_such_parameter(name, n, Some(a)));
            }
            match &want {
                Some(w) => c.part(a, w),
                None => c.value(a, None),
            }
        };
        match name {
            "Some" => {
                let want = match expected {
                    Some(Ty::Option(t)) => Some((**t).clone()),
                    _ => None,
                };
                // `Some(panic("x"))` never gets as far as the `Some`.
                match one(self, want.clone()) {
                    Ty::Never => Some(Ty::Never),
                    t => Some(Ty::Option(Box::new(
                        self.as_interface_wanted(t, want.as_ref()),
                    ))),
                }
            }
            "Ok" | "Err" => {
                let (ok, err) = match expected {
                    Some(Ty::Result(t, e)) => ((**t).clone(), (**e).clone()),
                    _ => (Ty::Unknown, Ty::Unknown),
                };
                if name == "Ok" {
                    match one(self, Some(ok.clone()).filter(|t| *t != Ty::Unknown)) {
                        Ty::Never => Some(Ty::Never),
                        t => {
                            let t = self.as_interface_wanted(t, Some(&ok));
                            Some(Ty::Result(Box::new(t), Box::new(err)))
                        }
                    }
                } else {
                    match one(self, Some(err.clone()).filter(|t| *t != Ty::Unknown)) {
                        Ty::Never => Some(Ty::Never),
                        e => {
                            let e = self.as_interface_wanted(e, Some(&err));
                            Some(Ty::Result(Box::new(ok), Box::new(e)))
                        }
                    }
                }
            }
            _ => None,
        }
    }

    /// Calling a record or class: `Point(1, 2)`, `Stack<string>()`.
    fn construct(
        &mut self,
        tn: &str,
        targs: Option<Vec<Ty>>,
        args: &[Arg],
        expected: Option<&Ty>,
        span: Span,
        name_span: Span,
    ) -> Ty {
        let Some(def) = self.def(tn).cloned() else {
            return Ty::Unknown;
        };
        self.note_construct(&def.name);
        // A host object is made in JavaScript (decision 0085).
        if self.syms.hosts.contains_key(tn) {
            let shown = crate::project::short(tn).to_string();
            self.err(
                Diagnostic::error("C0207", format!("`{shown}` is made in JavaScript, not here"), name_span)
                    .with_label("an `extern class` has no constructor")
                    .with_note(match tn == symbols::JS_VALUE {
                        true => "a `JsValue` comes from a binding that gives one, an `extern` function".to_string(),
                        false => format!("a `{shown}` comes from a binding that gives one, or from a member in its class's body that calls the constructor the class names: `[Js(new: true)] static extern {shown} Make() uses Ffi;`, then `{shown}.Make()`"),
                    }),
            );
            self.args_unknown(args);
            return Ty::Named(tn.into(), Vec::new());
        }
        self.reach(tn, symbols::PRIVATE_CTOR, name_span);
        // An opaque type's constructor doesn't exist outside its file, which `reach` has
        // said: its arguments are checked as values and nothing more, so no message names
        // a field the type keeps to itself (`Body` takes 3 arguments, missing `Raw`).
        if self.walled(tn).is_some() && matches!(def.kind, DefKind::Record | DefKind::Class) {
            self.args_unknown(args);
            return match def.generics.is_empty() {
                true => Ty::Named(tn.into(), Vec::new()),
                false => Ty::Unknown,
            };
        }
        match def.kind {
            DefKind::Enum => {
                let first = def
                    .cases
                    .first()
                    .map(|c| c.name.clone())
                    .unwrap_or_default();
                self.err(
                    Diagnostic::error(
                        "C0207",
                        format!(
                            "`{tn}` is an enum; construct one of its cases, as in `{tn}.{first}`"
                        ),
                        name_span,
                    )
                    .with_label("not a constructor"),
                );
                self.args_unknown(args);
                return Ty::Named(tn.into(), Vec::new());
            }
            DefKind::Interface => {
                self.err(Diagnostic::error(
                    "C0207",
                    format!("`{tn}` is an interface; it can't be constructed"),
                    name_span,
                ));
                self.args_unknown(args);
                return Ty::Unknown;
            }
            _ => {}
        }
        if let Some(ts) = &targs {
            if ts.len() != def.generics.len() {
                self.err(Diagnostic::error(
                    "C0205",
                    format!(
                        "`{tn}` takes {}, found {}",
                        count(def.generics.len(), "type argument"),
                        ts.len()
                    ),
                    name_span,
                ));
            }
        }
        let mut subst: Vec<(String, Ty)> = match &targs {
            Some(ts) => def
                .generics
                .iter()
                .cloned()
                .zip(ts.iter().cloned())
                .collect(),
            None => match expected {
                Some(Ty::Named(n, a)) if n == tn => known(self.type_subst(n, a)),
                _ => Vec::new(),
            },
        };
        let params = def.ctor.clone().unwrap_or_default();
        let inferred = self.check_args(&params, &subst, args, tn, span, &def.generics);
        if std_ns::names_a_model(def.span, &def.name) {
            self.model_named(&params, args, tn, span);
        }
        for (n, t) in inferred {
            if !subst.iter().any(|(m, _)| *m == n) {
                subst.push((n, t));
            }
        }
        self.never_inferred(&subst, &def.generics, tn, span);
        let made = Ty::Named(
            tn.into(),
            def.generics
                .iter()
                .map(|g| {
                    subst
                        .iter()
                        .find(|(n, _)| n == g)
                        .map(|(_, t)| t.clone())
                        .unwrap_or(Ty::Unknown)
                })
                .collect(),
        );
        // `Index<Box>()`, where the type keeps a `Map<K, int>`: said here, not of its field.
        self.check_keys(&made, name_span);
        made
    }

    /// `Llm.Ask<Review>(text, model: "fast")` in a project: the model it names has to be one
    /// `cairn.toml` does (decision 0114), or nobody would know until a customer asked. One
    /// worked out while running is the host's to refuse.
    fn model_named(&mut self, params: &[ParamSig], args: &[Arg], label: &str, span: Span) {
        let Some(models) = self.models else { return };
        let named = args.iter().find(|a| match &a.name {
            Some(n) => n.name == "model",
            None => false,
        });
        let unnamed = || {
            let at = params.iter().position(|p| p.name == "model")?;
            args.iter().filter(|a| a.name.is_none()).nth(at)
        };
        let given = named.or_else(unnamed).map(|a| &a.value);
        let (name, at) = match given.map(|e| (&e.kind, e.span)) {
            None => ("default", span),
            Some((ExprKind::Lit(Lit::Str(parts)), at)) => match &parts[..] {
                [] => ("", at),
                [StrSegment::Text(text)] => (text.as_str(), at),
                _ => return,
            },
            Some(_) => return,
        };
        if models.iter().any(|m| m == name) {
            return;
        }
        let shown: String = name.chars().take(60).collect();
        let list = models.join("`, `");
        let mut d = Diagnostic::error("C0308", format!("this project has no model `{shown}`"), at);
        d = match (given, models.is_empty()) {
            (_, true) => d.with_label("`cairn.toml` names none").with_note(format!(
                "a program asks a model by the name its host gives it: add `[llm.{}]` to `cairn.toml`, with `model = \"anthropic/claude-haiku-5-5\"` and `key = \"ANTHROPIC_API_KEY\"`",
                if crate::services::model_name(name) { name } else { "fast" }
            )),
            (None, _) => d.with_label("asked when no `model:` is given").with_note(format!(
                "`cairn.toml` has `{list}`: say which, as in `{label}(..., model: \"{}\")`, or call one of them `default`",
                models[0]
            )),
            (Some(_), _) => d
                .with_label("not in `cairn.toml`")
                .with_note(format!("it has `{list}`, each a table `[llm.<name>]`")),
        };
        if given.is_some() {
            if let Some(near) = suggest(name, models.iter().map(String::as_str)) {
                d = d.with_fix(
                    format!("change it to `{near}`"),
                    vec![Edit {
                        span: at,
                        replacement: format!("\"{near}\""),
                    }],
                );
            }
        }
        self.err(d);
    }

    /// A call of what `sig` is of. Every call of a declaration comes through here, so what
    /// it can do is followed however it was found (`state.rs`).
    fn call_sig(
        &mut self,
        sig: &FnSig,
        outer: &[(String, Ty)],
        explicit: Option<&[Ty]>,
        args: &[Arg],
        label: &str,
        span: Span,
    ) -> Ty {
        self.note_decl(sig);
        self.may_use(sig, span, true);
        self.note_written(sig, args);
        self.call_followed(sig, outer, explicit, args, label, span)
    }

    fn call_followed(
        &mut self,
        sig: &FnSig,
        outer: &[(String, Ty)],
        explicit: Option<&[Ty]>,
        args: &[Arg],
        label: &str,
        span: Span,
    ) -> Ty {
        let mut subst = outer.to_vec();
        if let Some(ts) = explicit {
            if ts.len() != sig.generics.len() {
                self.err(Diagnostic::error(
                    "C0205",
                    format!(
                        "`{label}` takes {} type argument{}, found {}",
                        sig.generics.len(),
                        if sig.generics.len() == 1 { "" } else { "s" },
                        ts.len()
                    ),
                    span,
                ));
            }
            subst.extend(sig.generics.iter().cloned().zip(ts.iter().cloned()));
        }
        // `db.Query<User>($"select ...")`: its SQL is checked as the argument it is, and says
        // what the call uses (decision 0113). A call without its SQL is a call wrong in
        // another way.
        let asks = match std_ns::takes_sql(sig.span, &sig.name) {
            Some(method) if !std_ns::is_std(Span::at(self.base)) => {
                self.asks = Some(db::Asked {
                    method,
                    row: explicit.and_then(|ts| ts.first()).cloned(),
                    label: format!("Db.{}", sig.name),
                    kind: crate::sql::Kind::Read,
                });
                true
            }
            _ => {
                self.need(&sig.uses, span, Why::Calls(label));
                false
            }
        };
        let inferred = self.check_args(&sig.params, &subst, args, label, span, &sig.generics);
        if asks {
            if let Some(asked) = self.asks.take() {
                self.sql_needs(&asked, span);
            }
        } else if std_ns::opens_database(sig.span, &sig.name)
            && !std_ns::is_std(Span::at(self.base))
        {
            self.needs_database(label, span);
        }
        for (n, t) in inferred {
            if !subst.iter().any(|(m, _)| *m == n) {
                subst.push((n, t));
            }
        }
        // The callee's generic parameters that weren't inferred are unknown to the caller.
        let leftover: Vec<(String, Ty)> = sig
            .generics
            .iter()
            .filter(|g| !subst.iter().any(|(n, _)| n == *g))
            .map(|g| (g.clone(), Ty::Unknown))
            .collect();
        subst.extend(leftover);
        self.never_inferred(&subst, &sig.generics, label, span);
        self.check_bounds(sig, &subst, label, span);
        // `Json.Write(cart)`: what is written or read as JSON has to be a type JSON can
        // carry (decision 0078), said here, where the type is known and the call is.
        if std_ns::carries_json(sig.span, &sig.name) && !std_ns::is_std(Span::at(self.base)) {
            if let Some((_, t)) = subst.first().cloned() {
                let mut seen = std::collections::HashSet::new();
                if let Some(why) = self.carried_as_json(&t, &mut seen) {
                    self.err(
                        Diagnostic::error(
                            "C0299",
                            format!("a `{t}` can't be carried as JSON: {why}"),
                            span,
                        )
                        .with_label("no JSON for this")
                        .with_note("JSON carries numbers, `bool`, `string`, lists, sets, maps, tuples, options, `Result`, records and enums"),
                    );
                }
            }
        }
        // `Llm.Ask<Review>(...)`: the same for what a model is asked for, which has to be a
        // type that has a schema (decision 0114). It has to be written: one worked out later,
        // from where the answer goes, would never be looked at here.
        if std_ns::asks_for(sig.span, &sig.name) && !std_ns::is_std(Span::at(self.base)) {
            let said = match explicit.map(|ts| ts.first()) {
                None => Some((
                    "this doesn't say what the model is asked for".to_string(),
                    "no type here",
                    format!("write the type of the answer, as in `{label}<Review>(...)`"),
                )),
                Some(t) => t.and_then(|t| {
                    let no = crate::schema::of(t, &self.syms, &self.schemas).err()?;
                    let what = format!("a model can't be asked for a `{t}`: {}", no.what);
                    Some((what, "no schema for this", no.instead))
                }),
            };
            if let Some((what, at, note)) = said {
                self.err(
                    Diagnostic::error("C0306", what, span)
                        .with_label(at)
                        .with_note(note),
                );
            }
        }
        let theirs = std_ns::of_span(sig.span).is_some_and(|ns| ns.path == std_ns::EVALS);
        if theirs && !std_ns::is_std(Span::at(self.base)) {
            let first = subst.first().map(|(_, t)| t.clone());
            let written = explicit.and_then(|ts| ts.first());
            self.eval_call(&sig.name, written, first.as_ref(), span);
        }
        if std_ns::names_a_model(sig.span, &sig.name) && !std_ns::is_std(Span::at(self.base)) {
            self.model_named(&sig.params, args, label, span);
        }
        if !sig.generics.is_empty() {
            let args = sig
                .generics
                .iter()
                .map(|g| {
                    subst
                        .iter()
                        .find(|(n, _)| n == g)
                        .map_or(Ty::Unknown, |(_, t)| t.clone())
                })
                .collect();
            self.types.1.insert((span.start, span.end), args);
        }
        if !subst.is_empty() {
            // `Tally<K>` returns a `Map<K, int>`: the `K` this call chose has to be a key, and
            // so has the `K` of the type whose method it is.
            for p in &sig.params {
                self.check_keys(&p.ty.subst(&subst), span);
            }
            self.check_keys(&sig.call_ret().subst(&subst), span);
        }
        sig.call_ret().subst(&subst)
    }

    /// `Try(() => panic("x"))`: the only thing that says what `T` is never gives one. A
    /// copy of the code made for "a value that never arrives" has nothing to keep in its
    /// fields and lists, so the type has to be written (decision 0035).
    fn never_inferred(
        &mut self,
        subst: &[(String, Ty)],
        generics: &[String],
        label: &str,
        span: Span,
    ) {
        let Some((name, _)) = subst
            .iter()
            .find(|(n, t)| generics.contains(n) && t.has_never())
        else {
            return;
        };
        self.err(
            Diagnostic::error(
                "C0234",
                format!(
                    "can't tell what `{name}` is for `{label}`: what is passed never gives a value"
                ),
                span,
            )
            .with_label(format!("`{name}` would be `never`"))
            .with_note(format!("write it, as in `{label}<int>(...)`")),
        );
    }

    /// At a call, each generic argument must meet its parameter's `where` bounds. One that is a
    /// parameter of the calling code has to be said to there, in turn.
    fn check_bounds(&mut self, sig: &FnSig, subst: &[(String, Ty)], label: &str, span: Span) {
        for (p, bounds) in &sig.bounds {
            let arg = match subst.iter().find(|(n, _)| n == p) {
                Some((_, arg)) => arg.clone(),
                // A method that calls another of its own type.
                None if self.ctx.generics.contains(p) => Ty::Param(p.clone()),
                None => continue,
            };
            if arg.is_vague() || arg == Ty::Never {
                continue;
            }
            for b in bounds {
                // `where S : Scorer<T>` with `T` worked out as `int` asks for a `Scorer<int>`.
                let b = &b.subst(subst);
                if let Err(missing) = self.meets(&arg, b) {
                    let what = format!("`{label}`");
                    match missing {
                        // What it is given may be: the code around the call has to say so.
                        Some((q, bound)) => self.ask_bound(&q, &bound, &what, span),
                        None => {
                            let mut d = Diagnostic::error(
                                "C0229",
                                match b {
                                    Ty::Opaque(i, _) if i != "Comparable" => {
                                        format!("`{label}` needs `{p}` to be `{b}`, and `{arg}` isn't")
                                    }
                                    _ => format!(
                                        "`{label}` needs `{p}` to implement `{b}`, but `{arg}` doesn't"
                                    ),
                                },
                                span,
                            )
                            .with_label(format!("`{p}` is `{arg}` here"));
                            match b {
                                Ty::Opaque(i, _) if i == "Equatable" => {
                                    if let Some(why) = self.uncomparable(&arg) {
                                        d = d.with_note(why);
                                    }
                                }
                                Ty::Opaque(i, _) if i == "Hashable" => d = d.with_note(KEYS),
                                _ => {}
                            }
                            self.err(d);
                        }
                    }
                }
            }
        }
    }

    /// Whether `arg` is what the bound `b` asks for. `Err` holds the generic parameter of the
    /// code being checked that nothing says enough of, with the bound to say, or `None` where
    /// `arg` never is.
    fn meets(&self, arg: &Ty, b: &Ty) -> Result<(), Option<(String, String)>> {
        let or = |ok: bool| if ok { Ok(()) } else { Err(None) };
        match (b, arg) {
            (Ty::Opaque(i, _), _) if i == "Equatable" => {
                if self.uncomparable(arg).is_some() {
                    return Err(None);
                }
                match self.unequated(arg) {
                    Some(p) => Err(Some((p, i.clone()))),
                    None => Ok(()),
                }
            }
            (Ty::Opaque(i, _), _) if i == "Hashable" => {
                if *arg != Ty::Void && self.keyed(arg, &mut Looked::default()) {
                    return Ok(());
                }
                let scope = &self.ctx.generics;
                let given: Vec<(String, Ty)> = scope.iter().map(|p| (p.clone(), Ty::Int)).collect();
                let missing = (scope.iter())
                    .find(|p| arg.names_param(p) && !self.has_bound(p, "Hashable"))
                    .filter(|_| self.keyed(&arg.subst(&given), &mut Looked::default()));
                Err(missing.map(|p| (p.clone(), i.clone())))
            }
            // A parameter of the code being checked is only what that says of it. Plain
            // `Comparable` compares with its own type, as `Comparable<T>` says.
            (Ty::Opaque(i, want), Ty::Param(q)) if i == "Comparable" => {
                let own = [arg.clone()];
                let of = |a: &[Ty]| {
                    if a.is_empty() {
                        own.to_vec()
                    } else {
                        a.to_vec()
                    }
                };
                let said = self.ctx.bounds.iter().any(|(n, bs)| {
                    n == q
                        && (bs.iter()).any(
                            |h| matches!(h, Ty::Opaque(m, have) if m == i && of(have) == of(want)),
                        )
                });
                if said {
                    return Ok(());
                }
                Err(Some((
                    q.clone(),
                    Ty::Opaque(i.clone(), of(want)).to_string(),
                )))
            }
            (Ty::Named(iface, want), Ty::Param(q)) => {
                let said = self.ctx.bounds.iter().any(|(n, bs)| {
                    n == q
                        && bs.iter().any(|h| match h {
                            Ty::Named(m, have) if m == iface => have == want,
                            Ty::Named(..) => self.implements_as(h, iface, want),
                            _ => false,
                        })
                });
                if said {
                    return Ok(());
                }
                Err(Some((q.clone(), b.to_string())))
            }
            // A program's own interface: only its own types can implement it.
            (Ty::Named(iface, want), Ty::Named(n, _)) => {
                or(n == iface || self.implements_as(arg, iface, want))
            }
            (Ty::Named(..), _) => Err(None),
            // The standard `Comparable`: numbers, strings, and types that say so. A type that
            // says it is `Comparable<X>` (to another type, too), or one with an order of its own
            // (decision 0050).
            (Ty::Opaque(i, want), Ty::Named(n, targs)) if i == "Comparable" => {
                let own = [arg.clone()];
                let with = |a: &[Ty]| a.first().unwrap_or(&own[0]).clone();
                let other = with(want);
                let says = self.def(n).is_some_and(|d| {
                    let subst = self.type_subst(n, targs);
                    d.implements.iter().any(|h| {
                        matches!(h, Ty::Opaque(m, have) if m == i && with(have).subst(&subst) == other)
                    })
                });
                or(self.def(n).is_none()
                    || says
                    || other.has_unknown()
                    || (other == *arg && self.can_order(arg)))
            }
            (Ty::Opaque(i, want), t) if i == "Comparable" => {
                or(want.first().is_none_or(|w| w == t || w.has_unknown()) && self.can_order(t))
            }
            // A bound that is no interface, which is told where it is written.
            _ => Ok(()),
        }
    }

    fn call_value(&mut self, ft: Ty, args: &[Arg], label: &str, span: Span) -> Ty {
        match ft {
            Ty::Func(ps, ret, caps) => {
                // A borrowed function's own needs were answered for by whoever passed it.
                self.need(&caps.names, span, Why::Calls(label));
                let params: Vec<ParamSig> = ps
                    .iter()
                    .enumerate()
                    .map(|(i, t)| ParamSig {
                        name: format!("#{i}"),
                        ty: t.clone(),
                        default: None,
                        span: Span::new(0, 0),
                    })
                    .collect();
                self.check_args(&params, &[], args, label, span, &[]);
                *ret
            }
            t if t.is_vague() => {
                self.args_unknown(args);
                Ty::Unknown
            }
            Ty::TypeName(n) => {
                self.args_unknown(args);
                Ty::Named(n, Vec::new())
            }
            t => {
                self.err(
                    Diagnostic::error(
                        "C0207",
                        format!("`{label}` is `{t}`, which can't be called"),
                        span,
                    )
                    .with_label("not a function"),
                );
                self.args_unknown(args);
                Ty::Unknown
            }
        }
    }

    /// Checks an argument for a parameter of type `want`. Where the parameter borrows a
    /// function (chapter 3), the argument may be a borrowed function passed on as it is,
    /// and whatever the function given uses, the call needs of the code that makes it.
    fn argument(&mut self, e: &Expr, want: &Ty, callee: &str) -> Ty {
        // The SQL of a call of `Std.Db`'s. Kept for `call_sig`, which asks what it does.
        if self.asks.is_some() && self.is_sql(want) {
            let mut asked = self.asks.take().expect("just looked");
            let sql = self.sql_argument(e, want, &mut asked);
            self.asks = Some(asked);
            return sql;
        }
        let lends = matches!(want, Ty::Func(_, _, c) if c.open);
        if lends {
            self.lending = Some((e.span.start, e.span.end));
        }
        let at = self.value(e, Some(want));
        // A function that gives a `T`, passed where one that gives a `Task<T>` is wanted,
        // stands for one that gives a task already finished (decision 0078). A lambda has
        // said so itself (`lambda`).
        let at = match (at, want) {
            // Only where it would then fit: a function of the wrong shape is reported as
            // the function it is.
            (Ty::Func(ps, r, caps), Ty::Func(wps, wr, _))
                if matches!(&**wr, Ty::Task(inner) if inner.has_unknown() || self.assignable(&r, inner))
                    && !matches!(&*r, Ty::Task(_))
                    && !r.is_vague()
                    && ps.len() == wps.len()
                    && !matches!(e.kind, ExprKind::Lambda { .. }) =>
            {
                Ty::Func(ps, Box::new(Ty::Task(r)), caps)
            }
            (at, _) => at,
        };
        if lends {
            self.lending = None;
            if let Ty::Func(_, _, c) = &at {
                let names = c.names.clone();
                self.need(&names, e.span, Why::Lends(callee));
            }
        }
        at
    }

    /// The arguments of a call that has been reported already: nothing is known of what
    /// is called, so nothing more is said of a borrowed function given to it.
    fn args_unknown(&mut self, args: &[Arg]) {
        for a in args {
            self.lending = Some((a.value.span.start, a.value.span.end));
            self.value(&a.value, None);
            self.lending = None;
        }
    }

    /// Matches arguments to parameters and checks their types. `outer` holds generic
    /// parameters already known; returns what was inferred for `generics`.
    fn check_args(
        &mut self,
        params: &[ParamSig],
        outer: &[(String, Ty)],
        args: &[Arg],
        label: &str,
        span: Span,
        generics: &[String],
    ) -> Vec<(String, Ty)> {
        let mut subst: Vec<(String, Ty)> = outer.to_vec();
        let mut inferred: Vec<(String, Ty)> = Vec::new();
        let mut filled = vec![false; params.len()];
        let mut positional = 0usize;
        let mut too_many = false;
        let mut placed: Vec<(usize, Span)> = Vec::new();
        let erase_unknown = |t: &Ty, subst: &[(String, Ty)]| -> Ty {
            // Generic parameters of the callee that aren't known yet accept anything.
            let pending: Vec<(String, Ty)> = generics
                .iter()
                .filter(|g| !subst.iter().any(|(n, _)| n == *g))
                .map(|g| (g.clone(), Ty::Unknown))
                .collect();
            t.subst(subst).subst(&pending)
        };
        for a in args {
            // An argument's label is a use of the parameter (or record field) it names.
            if let Some(n) = &a.name {
                if let Some(p) = params.iter().find(|p| p.name == n.name) {
                    if !p.span.is_empty() {
                        self.locals.uses.push((n.span, p.span));
                    }
                }
            }
            let idx = match &a.name {
                Some(n) => match params.iter().position(|p| p.name == n.name) {
                    Some(i) => Some(i),
                    None => {
                        let open: Vec<&str> = params
                            .iter()
                            .zip(&filled)
                            .filter(|(p, f)| !**f && !p.name.starts_with('#'))
                            .map(|(p, _)| p.name.as_str())
                            .collect();
                        let nameless = params.iter().all(|p| p.name.starts_with('#'));
                        let one = nameless && args.len() == 1;
                        let mut d = no_such_parameter(label, n, one.then_some(&a.value));
                        if let Some(s) = suggest(&n.name, open) {
                            d = d.with_fix(
                                format!("change it to `{s}`"),
                                vec![Edit {
                                    span: n.span,
                                    replacement: s,
                                }],
                            );
                        }
                        self.err(d);
                        None
                    }
                },
                None => {
                    let i = positional;
                    positional += 1;
                    if i < params.len() {
                        Some(i)
                    } else {
                        too_many = true;
                        None
                    }
                }
            };
            let Some(i) = idx else {
                self.value(&a.value, None);
                continue;
            };
            if filled[i] {
                self.err(Diagnostic::error(
                    "C0206",
                    format!("`{}` is given twice", params[i].name),
                    a.value.span,
                ));
            }
            filled[i] = true;
            placed.push((i, a.value.span));
            let want = erase_unknown(&params[i].ty, &subst);
            // A parameter that borrows: the argument may be a borrowed function passed on
            // as it is, and whatever the function uses, this call needs of its caller.
            let at = self.argument(&a.value, &want, label);
            let mut found = Vec::new();
            self.unify(&params[i].ty.subst(&subst), &at, &mut found);
            for (n, t) in found {
                if generics.contains(&n) && !subst.iter().any(|(m, _)| *m == n) {
                    subst.push((n.clone(), t.clone()));
                    inferred.push((n, t));
                }
            }
            let pty = erase_unknown(&params[i].ty, &subst);
            self.expect_expr(&a.value, &at, &pty);
        }
        // What each argument is wanted as, now every type parameter that can be is
        // settled: an argument checked before that may have been left part open
        // (`Push(Chain.End, 1)`), and `settle` fills it from this.
        for (i, at) in placed {
            let wanted = erase_unknown(&params[i].ty, &subst);
            if !wanted.has_unknown() {
                self.wants.insert((at.start, at.end), wanted);
            }
        }
        let required = params.iter().filter(|p| p.default.is_none()).count();
        // As many as it takes, and one was given a name where they have none: that is told.
        let named = args.iter().any(|a| a.name.is_some());
        let told = named
            && (required..=params.len()).contains(&args.len())
            && params.iter().all(|p| p.name.starts_with('#'));
        let short = filled
            .iter()
            .zip(params)
            .any(|(f, p)| !f && p.default.is_none());
        if !told && (too_many || short) {
            let expected = if required == params.len() {
                format!("{}", params.len())
            } else {
                format!("{required} to {}", params.len())
            };
            let word = if params.len() == 1 && required == 1 {
                "argument"
            } else {
                "arguments"
            };
            let missing: Vec<&str> = filled
                .iter()
                .zip(params)
                .filter(|(f, p)| !**f && p.default.is_none())
                .map(|(_, p)| p.name.as_str())
                .filter(|n| !n.starts_with('#'))
                .collect();
            let unsaid = self.outside_unsaid(label, &missing, params, args, span);
            if let Some(d) = unsaid.filter(|_| !too_many) {
                self.err(d);
                return inferred;
            }
            // Enough arguments, but a named one went somewhere else: say what's missing
            // rather than "takes 2, found 2".
            let message = if !too_many && args.len() >= required && !missing.is_empty() {
                let names: Vec<String> = missing.iter().map(|n| format!("`{n}`")).collect();
                let what = if names.len() == 1 {
                    "argument"
                } else {
                    "arguments"
                };
                format!("`{label}` is missing the {what} {}", names.join(", "))
            } else {
                format!("`{label}` takes {expected} {word}, found {}", args.len())
            };
            let mut d = Diagnostic::error("C0205", message, span);
            if !missing.is_empty() {
                d = d.with_label(format!("missing {}", missing.join(", ")));
            }
            if let Some(note) = self.may_be_left_out(label, &missing, params) {
                d = d.with_note(note);
            }
            self.err(d);
        }
        // `Box(())`: nothing can be kept or handed on where `()` is passed as a value. A
        // function that gives nothing back is another matter (`Run(() => { ... })`): there
        // the generic parameter is only what the function returns.
        if inferred.iter().any(|(_, t)| *t == Ty::Void) {
            if let Some(unit) = args
                .iter()
                .find(|a| self.types.at(a.value.span) == Ty::Void)
            {
                self.err(
                    Diagnostic::error(
                        "C0204",
                        format!("`()` can't be passed to `{label}` as a value"),
                        unit.value.span,
                    )
                    .with_label("this gives no value"),
                );
            } else if let Some(p) = params.iter().find(|p| holds_void(&p.ty.subst(&inferred))) {
                // `Box([], Some(()))`: the `()` inside an argument makes `T` `void`, and a
                // parameter such as `List<T> Items` would then hold it, as a written
                // `List<void>` would (found by the fuzzer, seed 43).
                let at = args
                    .iter()
                    .find(|a| {
                        let t = self.types.at(a.value.span);
                        holds_void(&t)
                    })
                    .map_or(span, |a| a.value.span);
                let whose = if p.name.starts_with('#') {
                    String::new()
                } else {
                    format!(": its `{}` would be `{}`", p.name, p.ty.subst(&inferred))
                };
                self.err(
                    Diagnostic::error(
                        "C0204",
                        format!("`{label}` would hold `void` here{whose}"),
                        at,
                    )
                    .with_label("this holds no value"),
                );
            }
        }
        inferred
    }

    // ------------------------------------------------------------------ match and patterns

    fn match_expr(
        &mut self,
        e: &Expr,
        scrutinee: &Expr,
        arms: &[MatchArm],
        expected: Option<&Ty>,
    ) -> Ty {
        let mut st = self.value(scrutinee, None);
        if st.is_vague() {
            st = self.infer_from_patterns(arms).unwrap_or(st);
        }
        // `match () { ... }`, `match Log("x") { ... }`: there is nothing to look at.
        if st == Ty::Void {
            self.err(
                Diagnostic::error(
                    "C0204",
                    "a `match` needs a value, and this is `void`",
                    scrutinee.span,
                )
                .with_label("gives no value"),
            );
        }
        // `match None { ... }`: what is matched has to say what it holds.
        self.open_type(scrutinee, &st);
        let errors_before = self.diags.len();
        let mut rows: Vec<Pat> = Vec::new();
        let mut matrix = exhaust::Matrix::default();
        let mut branch_tys = Vec::new();
        let mut deferred = Vec::new();
        for arm in arms {
            self.push();
            let p = self.pattern(&arm.pat, &st);
            if !matrix.is_empty() && !matrix.is_useful(&p, &st, self) {
                self.err(
                    Diagnostic::warning(
                        "C0228",
                        "this arm can never match: earlier arms already handle these values",
                        arm.pat.span,
                    )
                    .with_label("unreachable"),
                );
            }
            if let Some(g) = &arm.guard {
                let bindings = self.condition(g);
                for (n, l) in bindings {
                    self.bind(&n, l);
                }
            } else {
                matrix.push(p.clone());
                rows.push(p);
            }
            // Literal bodies wait for the others, to take their numeric type.
            if expected.is_none() && literal_rank(&arm.body) > 0 {
                deferred.push(branch_tys.len());
                branch_tys.push((Ty::Never, arm.body.span));
            } else {
                let t = self.expr(&arm.body, expected);
                branch_tys.push((t, arm.body.span));
            }
            self.pop();
        }
        deferred.sort_by_key(|&i| literal_rank(&arms[i].body));
        let mut hint = branch_tys
            .iter()
            .find(|(t, _)| t.is_numeric())
            .map(|(t, _)| t.clone());
        for i in deferred {
            let t = self.expr(&arms[i].body, hint.as_ref());
            if hint.is_none() && t.is_numeric() {
                hint = Some(t.clone());
            }
            branch_tys[i].0 = t;
        }
        // Errors in the patterns would only produce misleading "missing case" errors.
        let pattern_errors = self.diags[errors_before..]
            .iter()
            .any(|d| d.is_error() && arm_pattern_error(d.code));
        if !pattern_errors {
            self.exhaustiveness(e, arms, &rows, &st);
        }
        self.join(&branch_tys, expected)
    }

    /// A scrutinee of unknown type matched with `Some`/`None`, `Ok`/`Err` or `Enum.Case`.
    fn infer_from_patterns(&self, arms: &[MatchArm]) -> Option<Ty> {
        for arm in arms {
            match &arm.pat.kind {
                PatternKind::Case { path, .. } => {
                    let first = &path.segments[0].name;
                    match first.as_str() {
                        "Some" | "None" if path.segments.len() == 1 => {
                            return Some(Ty::Option(Box::new(Ty::Unknown)))
                        }
                        "Ok" | "Err" if path.segments.len() == 1 => {
                            return Some(Ty::Result(Box::new(Ty::Unknown), Box::new(Ty::Unknown)))
                        }
                        _ => {
                            if path.segments.len() == 2
                                && self.def(first).is_some_and(|d| d.kind == DefKind::Enum)
                            {
                                return Some(Ty::Named(self.full(first), Vec::new()));
                            }
                        }
                    }
                }
                PatternKind::Name(id) if id.name == "None" => {
                    return Some(Ty::Option(Box::new(Ty::Unknown)))
                }
                _ => {}
            }
        }
        None
    }

    /// Has checking this file's patterns taken more work than it is given? Says so once, at
    /// the pattern that went over. From then on no arm is called missing or unreachable.
    fn matches_too_large(&mut self, span: Span) -> bool {
        if !exhaust::spent() {
            return false;
        }
        if !self
            .diags
            .iter()
            .any(|d| d.code == "C0118" && d.message.contains("`match`"))
        {
            self.err(
                Diagnostic::error(
                    "C0118",
                    "this `match` has too many combinations of cases to check",
                    span,
                )
                .with_label("checking that every case is handled took too long")
                .with_note("match on fewer values at once, or handle the rest with `_`"),
            );
        }
        true
    }

    fn exhaustiveness(&mut self, e: &Expr, arms: &[MatchArm], rows: &[Pat], st: &Ty) {
        let missing = exhaust::missing_patterns(rows, st, self, MISSING_LIMIT);
        if self.matches_too_large(e.span) {
            return;
        }
        if missing.patterns.is_empty() {
            return;
        }
        // An opaque type's cases can't be named here, so they aren't offered.
        if let Ty::Named(n, _) = st {
            if self.walled(n).is_some() {
                let owner = crate::project::short(n);
                let keyword = Span::new(e.span.start as usize, e.span.start as usize + 5);
                let mut d = Diagnostic::error(
                    "C0209",
                    format!("`match` on the opaque `{owner}` doesn't handle every value"),
                    keyword,
                )
                .with_label("needs `_ => ...`")
                .with_note("an opaque type's cases can be named only in its own file: ask it with its methods, and end the `match` with `_ => ...`");
                if let Some(edits) = self.missing_arms_fix(e.span, arms, &["_".to_string()]) {
                    d = d.with_fix("add a catch-all `_` case", edits);
                }
                self.err(d);
                return;
            }
        }
        let rendered: Vec<String> = missing
            .patterns
            .iter()
            .map(|p| exhaust::render(p, true))
            .collect();
        let quoted: Vec<String> = rendered.iter().map(|r| format!("`{r}`")).collect();
        let message = match (rendered.len(), missing.more) {
            (1, false) => format!("`match` doesn't handle {}", quoted[0]),
            (n, false) => format!("`match` doesn't handle {n} cases: {}", quoted.join(", ")),
            (_, true) => format!("`match` doesn't handle {} and more", quoted.join(", ")),
        };
        // Every case there is today is handled, and a library's error may gain one.
        let only_later = exhaust::missing_patterns(rows, st, &exhaust::AsToday(self), 1)
            .patterns
            .is_empty();
        let message = if only_later {
            let what = match st {
                Ty::Named(n, _) if n.ends_with("ChatPart") => "a part of an answer".to_string(),
                _ => match self.growing_package(st) {
                    Some(package) => format!("an enum of the package `{package}`"),
                    None => "the library's error".to_string(),
                },
            };
            format!("`match` on {what} needs {} too", quoted.join(", "))
        } else {
            message
        };
        let keyword = Span::new(e.span.start as usize, e.span.start as usize + 5);
        let mut d = Diagnostic::error("C0209", message, keyword);
        d = if only_later {
            d.with_label("needs a catch-all").with_note(MAY_GROW)
        } else {
            d.with_label("missing cases")
                .with_note("add the missing cases, or `_ => ...` to handle everything else")
        };
        // When the list is capped, the fix adds one catch-all arm instead.
        let fix_arms = if missing.more {
            vec!["_".to_string()]
        } else {
            rendered.clone()
        };
        if let Some(edits) = self.missing_arms_fix(e.span, arms, &fix_arms) {
            let what = match (missing.more, fix_arms.len()) {
                (true, _) => "add a catch-all `_` case",
                (false, 1) if only_later => "add the catch-all",
                (false, 1) => "add the missing case",
                _ => "add the missing cases",
            };
            d = d.with_fix(what, edits);
        }
        self.err(d);
    }

    /// The package that has the enum in `ty` that may get another case, unless the library
    /// has one there.
    fn growing_package(&self, ty: &Ty) -> Option<String> {
        use exhaust::Ctors;
        if self.grows(ty) {
            let Ty::Named(n, _) = ty else { return None };
            let at = self.def(n)?.span;
            return (!std_ns::is_std(at)).then(|| {
                let names = self.names.expect("a package's type");
                names.package_name(names.package(at)).to_string()
            });
        }
        match ty {
            Ty::Option(a) => self.growing_package(a),
            Ty::Result(a, b) => (self.growing_package(a)).or_else(|| self.growing_package(b)),
            Ty::Tuple(ts) | Ty::Named(_, ts) => ts.iter().find_map(|t| self.growing_package(t)),
            Ty::List(a) => self.growing_package(a),
            _ => None,
        }
    }

    /// Edits that insert `Case => panic("not handled yet"),` arms before the closing brace.
    fn missing_arms_fix(
        &self,
        span: Span,
        arms: &[MatchArm],
        cases: &[String],
    ) -> Option<Vec<Edit>> {
        // Places in `src` count from 0; spans count from the file's base.
        let src = self.src;
        let base = self.base as usize;
        let close = span.end as usize - 1 - base;
        if src.as_bytes().get(close) != Some(&b'}') {
            return None;
        }
        let nl = if src.contains("\r\n") { "\r\n" } else { "\n" };
        let line_start = src[..close].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let own_line = src[line_start..close].trim().is_empty();
        let mut edits = Vec::new();
        if let Some(last) = arms.last() {
            let end = last.span.end as usize - base;
            let between = strip_comments(&src[end..close]);
            if !between.contains(',') && !last.body.kind.is_block_like() {
                edits.push(Edit {
                    span: Span::at((end + base) as u32),
                    replacement: ",".into(),
                });
            }
        }
        if own_line {
            // Indent like an arm that starts its own line; otherwise one level past the brace.
            let brace_indent = &src[line_start..close];
            let indent = arms
                .iter()
                .rev()
                .find_map(|a| {
                    let s = a.span.start as usize - base;
                    let ls = src[..s].rfind('\n').map(|i| i + 1).unwrap_or(0);
                    let prefix = &src[ls..s];
                    prefix.trim().is_empty().then(|| prefix.to_string())
                })
                .unwrap_or_else(|| format!("{brace_indent}    "));
            let text: String = cases
                .iter()
                .map(|c| format!("{indent}{c} => panic(\"not handled yet\"),{nl}"))
                .collect();
            edits.push(Edit {
                span: Span::at((line_start + base) as u32),
                replacement: text,
            });
        } else {
            let text: String = cases
                .iter()
                .map(|c| format!("{c} => panic(\"not handled yet\"), "))
                .collect();
            let lead = if src[..close].ends_with(' ') { "" } else { " " };
            edits.push(Edit {
                span: Span::at((close + base) as u32),
                replacement: format!("{lead}{text}"),
            });
        }
        Some(edits)
    }

    fn is_case_name(&self, name: &str, ty: &Ty) -> bool {
        self.unit_case(name, ty).is_some() || self.case_with_data(name, ty).is_some()
    }

    /// Checks a pattern against a type, binds its names, and reduces it for exhaustiveness.
    fn pattern(&mut self, p: &Pattern, ty: &Ty) -> Pat {
        match &p.kind {
            PatternKind::Wild => Pat::Wild,
            PatternKind::Lit(lit) => {
                let lt = match lit {
                    Lit::Bool(_) => Ty::Bool,
                    Lit::Str(_) => Ty::Str,
                    Lit::Int { .. } if ty.is_numeric() => ty.clone(),
                    Lit::Int {
                        suffix: Some('L'), ..
                    } => Ty::Long,
                    Lit::Int { .. } => Ty::Int,
                    Lit::Float { .. } if *ty == Ty::Float => Ty::Float,
                    Lit::Float { .. } => Ty::Double,
                    Lit::Unit => Ty::Void,
                };
                if !self.assignable(&lt, ty) {
                    self.err(
                        Diagnostic::error(
                            "C0204",
                            format!("this pattern is `{lt}`, but the value is `{ty}`"),
                            p.span,
                        )
                        .with_label("can never match"),
                    );
                }
                match lit {
                    Lit::Bool(b) => Pat::Ctor(bool_ctor(*b), Vec::new()),
                    Lit::Unit => Pat::Wild,
                    _ => lit_key(lit).map_or(Pat::Partial, Pat::Lit),
                }
            }
            PatternKind::Name(id) => {
                // A bare name that is a case of an opaque enum from another file: not a
                // case test there, and not quietly a new variable either.
                if let Ty::Named(n, _) = ty {
                    let a_case = self.unit_case(&id.name, ty).is_some()
                        || self.case_with_data(&id.name, ty).is_some();
                    if let (true, Some(file)) = (a_case, self.walled(n)) {
                        let owner = crate::project::short(n).to_string();
                        let d = opaque_error(
                            &owner,
                            format!("`{owner}` is opaque: its cases can be named only in {file}"),
                            "not a name outside its file",
                            id.span,
                        );
                        let d = self.with_ways(n, d);
                        self.err(d);
                        return Pat::Lenient;
                    }
                }
                if let Some(c) = self.unit_case(&id.name, ty) {
                    // Which enum's case this is, for editors: decided by the type being
                    // matched, never by the name alone (`None` may be an Option's).
                    if let Ty::Named(n, _) = ty {
                        self.locals
                            .names
                            .push((id.span, Named::Case(n.clone(), id.name.clone())));
                    }
                    return c;
                }
                if let Some(arity) = self.case_with_data(&id.name, ty) {
                    let holes = vec!["_"; arity].join(", ");
                    self.err(
                        Diagnostic::error(
                            "C0205",
                            format!(
                                "`{}` carries data; match it as `{}({holes})`",
                                id.name, id.name
                            ),
                            id.span,
                        )
                        .with_certain_fix(
                            "add the fields",
                            vec![Edit {
                                span: Span::at(id.span.end),
                                replacement: format!("({holes})"),
                            }],
                        ),
                    );
                    return Pat::Wild;
                }
                // `None` is an Option's case, never a new name: `5 is None` was a binding
                // that always matched.
                if id.name == "None" {
                    self.err(
                        Diagnostic::error(
                            "C0204",
                            format!("this pattern can't match a value of type `{ty}`"),
                            id.span,
                        )
                        .with_label("`None` is a case of an Option, and this isn't one")
                        .with_notes(self.cases_of(ty)),
                    );
                    return Pat::Partial;
                }
                // And so are `Some`, `Ok` and `Err`: `result is Some` was a binding that
                // always matched, true for an `Err` (found by the review of 15 December 2026).
                if matches!(id.name.as_str(), "Some" | "Ok" | "Err") && !ty.is_vague() {
                    let cases = self.cases_of(ty);
                    let of = if id.name == "Some" {
                        "an Option"
                    } else {
                        "a Result"
                    };
                    self.err(
                        Diagnostic::error(
                            "C0204",
                            format!("this pattern can't match a value of type `{ty}`"),
                            id.span,
                        )
                        .with_label(format!(
                            "`{}` is a case of {of}, and this isn't one",
                            id.name
                        ))
                        .with_notes(cases),
                    );
                    return Pat::Partial;
                }
                // A capitalised name that isn't a case is almost always a misspelled case.
                if let Ty::Named(n, _) = ty {
                    if let Some(def) = self.def(n).filter(|d| d.kind == DefKind::Enum).cloned() {
                        if id.name.starts_with(|c: char| c.is_uppercase()) {
                            let mut d = Diagnostic::error(
                                "C0203",
                                format!("`{n}` has no case `{}`", id.name),
                                id.span,
                            )
                            .with_note("to bind the value to a name, use a lowercase name");
                            if let Some(s) =
                                suggest(&id.name, def.cases.iter().map(|c| c.name.as_str()))
                            {
                                d = d.with_fix(
                                    format!("change it to `{s}`"),
                                    vec![Edit {
                                        span: id.span,
                                        replacement: s,
                                    }],
                                );
                            }
                            self.err(d);
                            return Pat::Partial;
                        }
                    }
                }
                let kind = if self.bind_mutable {
                    LocalKind::Var
                } else {
                    LocalKind::Binding
                };
                let local = self.declare(&id.name, id.span, ty.clone(), kind, None);
                self.bind(&id.name, local);
                Pat::Wild
            }
            PatternKind::Tuple(ps) => {
                let tys: Vec<Ty> = match ty {
                    Ty::Tuple(ts) if ts.len() == ps.len() => ts.clone(),
                    t if t.is_vague() => vec![Ty::Unknown; ps.len()],
                    t => {
                        self.err(Diagnostic::error(
                            "C0204",
                            format!("a tuple pattern can't match `{t}`"),
                            p.span,
                        ));
                        // Its parts are still checked (and their names bound), but a
                        // pattern of the wrong size takes no part in working out which
                        // cases are covered: that reasoning goes by the value's shape.
                        for part in ps {
                            self.pattern(part, &Ty::Unknown);
                        }
                        return Pat::Partial;
                    }
                };
                let args: Vec<Pat> = ps
                    .iter()
                    .zip(&tys)
                    .map(|(p, t)| self.pattern(p, t))
                    .collect();
                Pat::Ctor(tuple_ctor(ps.len()), args)
            }
            PatternKind::Case { path, args } => self.case_pattern(p, path, args.as_deref(), ty),
            PatternKind::List { items, rest } => {
                let elem = match ty {
                    Ty::List(e) => (**e).clone(),
                    t if t.is_vague() => Ty::Unknown,
                    t => {
                        self.err(
                            Diagnostic::error(
                                "C0204",
                                format!("a list pattern can't match `{t}`"),
                                p.span,
                            )
                            .with_label("not a list"),
                        );
                        for part in items {
                            self.pattern(part, &Ty::Unknown);
                        }
                        return Pat::Partial;
                    }
                };
                let pats: Vec<Pat> = items.iter().map(|q| self.pattern(q, &elem)).collect();
                list_pat(pats, *rest)
            }
        }
    }

    fn unit_case(&self, name: &str, ty: &Ty) -> Option<Pat> {
        match ty {
            Ty::Option(_) if name == "None" => Some(Pat::Ctor(option_ctors().1, Vec::new())),
            t if t.is_vague() && name == "None" => Some(Pat::Ctor(option_ctors().1, Vec::new())),
            Ty::Named(n, _) => {
                let def = self.def(n)?;
                let case = def.case(name)?;
                case.fields
                    .is_none()
                    .then(|| Pat::Ctor(case_ctor(&def.name, case), Vec::new()))
            }
            _ => None,
        }
    }

    fn case_with_data(&self, name: &str, ty: &Ty) -> Option<usize> {
        match ty {
            Ty::Option(_) if name == "Some" => Some(1),
            Ty::Result(..) if name == "Ok" || name == "Err" => Some(1),
            Ty::Named(n, _) => self.def(n)?.case(name)?.fields.as_ref().map(Vec::len),
            _ => None,
        }
    }

    fn case_pattern(&mut self, p: &Pattern, path: &Path, args: Option<&[Pattern]>, ty: &Ty) -> Pat {
        // An opaque type can't be taken apart outside its file.
        if let Ty::Named(n, _) = ty {
            if let Some(file) = self.walled(n) {
                let owner = crate::project::short(n).to_string();
                let d = opaque_error(
                    &owner,
                    format!("`{owner}` is opaque: only {file} can take one apart"),
                    "a pattern would look inside it",
                    p.span,
                );
                let d = self.with_ways(n, d);
                self.err(d);
                for a in args.unwrap_or_default() {
                    self.pattern(a, &Ty::Unknown);
                }
                return Pat::Lenient;
            }
        }
        let in_full;
        let mut segs: Vec<&str> = path.segments.iter().map(|s| s.name.as_str()).collect();
        // `Std.Json.JsonError`, or `Std.Http.HttpError.TimedOut`: a standard namespace's
        // type written in full, which means that type in a file that has opened the
        // namespace (decision 0081). `parts` keeps each remaining name's place.
        let mut parts = &path.segments[..];
        if segs.len() > 2 && segs[0] == "Std" {
            let ns = format!("Std.{}", segs[1]);
            // The namespace has to be the one that declares the type: `Std.Time.Order` was
            // taken for the program's own `Order`.
            let known = |name: &str| self.type_names.contains_key(name);
            if let Some(name) = std_ns::in_full(&ns, segs[2], known) {
                if self.def(&name).is_some() {
                    in_full = name;
                    segs.drain(..2);
                    segs[0] = &in_full;
                    parts = &parts[2..];
                }
            }
        }
        let segs = segs;
        // Which constructor, and the types of its fields.
        let (ctor, field_tys): (Ctor, Vec<Ty>) = match (segs.as_slice(), ty) {
            (["Some"], Ty::Option(t)) => (option_ctors().0, vec![(**t).clone()]),
            (["None"], Ty::Option(_)) => (option_ctors().1, vec![]),
            (["Ok"], Ty::Result(t, _)) => (result_ctors().0, vec![(**t).clone()]),
            (["Err"], Ty::Result(_, e)) => (result_ctors().1, vec![(**e).clone()]),
            (["Some"], t) if t.is_vague() => (option_ctors().0, vec![Ty::Unknown]),
            (["None"], t) if t.is_vague() => (option_ctors().1, vec![]),
            (["Ok"], t) if t.is_vague() => (result_ctors().0, vec![Ty::Unknown]),
            (["Err"], t) if t.is_vague() => (result_ctors().1, vec![Ty::Unknown]),
            // `Point(x, y)`, or in full, `Acme.Shapes.Point(x, y)`: the record itself.
            (_, Ty::Named(n, targs)) if self.is_record(&segs, n) => {
                let def = self.def(n).cloned().expect("just looked");
                let at = parts[segs.len() - 1].span;
                self.locals.names.push((at, Named::Type(def.name.clone())));
                let subst = self.type_subst(n, targs);
                let fields = def.ctor.clone().unwrap_or_default();
                (
                    record_ctor(&def.name, fields.len()),
                    fields.iter().map(|f| f.ty.subst(&subst)).collect(),
                )
            }
            // Only the case is copied: cloning a whole enum per arm made big matches quadratic.
            ([case], Ty::Named(n, targs)) => {
                match self.def(n).map(|d| (d.kind, d.case(case).cloned())) {
                    Some((DefKind::Enum, Some(c))) => {
                        self.locals
                            .names
                            .push((parts[0].span, Named::Case(n.clone(), c.name.clone())));
                        let subst = self.type_subst(n, targs);
                        let fields = c.fields.clone().unwrap_or_default();
                        (
                            case_ctor(n, &c),
                            fields.iter().map(|f| f.ty.subst(&subst)).collect(),
                        )
                    }
                    Some((DefKind::Enum, None)) => {
                        let def = self.def(n).cloned().expect("looked up above");
                        return self.unknown_case(&def, case, path.span, args);
                    }
                    _ => return self.pattern_mismatch(p, ty, args),
                }
            }
            // `Kind.One`, or in full, `Acme.Shapes.Kind.One` (decision 0039).
            ([.., case], _) if segs.len() >= 2 => {
                let enum_name = segs[..segs.len() - 1].join(".");
                let enum_name = enum_name.as_str();
                let (type_at, case_at) = (parts[segs.len() - 2].span, parts[segs.len() - 1].span);
                match self.def(enum_name).cloned() {
                    Some(def) if def.kind == DefKind::Enum => {
                        if let Ty::Named(n, _) = ty {
                            if *n != def.name {
                                return self.pattern_mismatch(p, ty, args);
                            }
                        } else if !ty.is_vague() {
                            return self.pattern_mismatch(p, ty, args);
                        }
                        match def.case(case) {
                            Some(c) => {
                                self.locals
                                    .names
                                    .push((type_at, Named::Type(def.name.clone())));
                                self.locals
                                    .names
                                    .push((case_at, Named::Case(def.name.clone(), c.name.clone())));
                                let subst = match ty {
                                    Ty::Named(n, targs) => self.type_subst(n, targs),
                                    _ => Vec::new(),
                                };
                                let fields = c.fields.clone().unwrap_or_default();
                                if c.fields.is_none() && args.is_some() {
                                    self.err(Diagnostic::error(
                                        "C0205",
                                        format!("`{enum_name}.{case}` has no data"),
                                        p.span,
                                    ));
                                }
                                (
                                    case_ctor(&def.name, c),
                                    fields.iter().map(|f| f.ty.subst(&subst)).collect(),
                                )
                            }
                            None => return self.unknown_case(&def, case, case_at, args),
                        }
                    }
                    Some(_) => return self.pattern_mismatch(p, ty, args),
                    // A type of the project written in full that this file can't have.
                    None if segs.len() > 2
                        && self
                            .names
                            .and_then(|n| n.unseen(enum_name, type_at))
                            .is_some() =>
                    {
                        let unseen = self
                            .names
                            .and_then(|n| n.unseen(enum_name, type_at))
                            .expect("just looked");
                        self.err(symbols::out_of_reach(enum_name, unseen, path.span));
                        for a in args.unwrap_or_default() {
                            self.pattern(a, &Ty::Unknown);
                        }
                        return Pat::Lenient;
                    }
                    None => {
                        // A standard-library enum such as `ModelError.Refused(...)`: check what we can.
                        let said = self.diags.len();
                        if !STD_TYPES.contains(&enum_name) {
                            let r = Resolver {
                                type_names: &self.type_names,
                                names: self.names,
                                declared: &self.syms.capabilities,
                            };
                            // Every name before the case's is the type's: with only the
                            // first resolved, `Kind.One.Two(x)` passed when `Kind` was a
                            // type, and nothing could compile it.
                            let named = &parts[..segs.len() - 1];
                            let span =
                                Span::new(named[0].span.start as usize, type_at.end as usize);
                            let fake = Type {
                                kind: TypeKind::Named {
                                    path: Path {
                                        segments: named.to_vec(),
                                        span,
                                    },
                                    args: vec![],
                                    uses: vec![],
                                },
                                span,
                            };
                            r.resolve(&fake, &[], &mut self.diags);
                        }
                        // A type that is no enum of the program's (`int`, `Func`, one of
                        // the standard library's) can only be the type of what is matched
                        // when that is this very type, or isn't known. `int.One(x)`
                        // against a `Kind` passed, matched by the case's name alone, and
                        // counted as covering every case.
                        let same = match ty {
                            Ty::Named(n, _) => {
                                n == enum_name || crate::project::short(n) == enum_name
                            }
                            t => t.is_vague(),
                        };
                        if !same && self.diags.len() == said {
                            self.err(
                                Diagnostic::error(
                                    "C0204",
                                    format!("this pattern can't match a value of type `{ty}`"),
                                    p.span,
                                )
                                .with_label(format!(
                                    "a case of `{enum_name}`, which isn't the type matched"
                                )),
                            );
                            for a in args.unwrap_or_default() {
                                self.pattern(a, &Ty::Unknown);
                            }
                            return Pat::Partial;
                        }
                        for a in args.unwrap_or_default() {
                            self.pattern(a, &Ty::Unknown);
                        }
                        return Pat::Lenient;
                    }
                }
            }
            ([single], t) if t.is_vague() => {
                // Unknown scrutinee and a bare case name: find a unique enum with that case.
                let owners: Vec<std::sync::Arc<TypeDef>> = self
                    .syms
                    .types
                    .values()
                    .filter(|d| d.case(single).is_some())
                    .cloned()
                    .collect();
                if let [def] = owners.as_slice() {
                    let c = def.case(single).expect("filtered on this case");
                    let fields = c.fields.clone().unwrap_or_default();
                    (
                        case_ctor(&def.name, c),
                        fields.iter().map(|f| f.ty.erase_params()).collect(),
                    )
                } else {
                    for a in args.unwrap_or_default() {
                        self.pattern(a, &Ty::Unknown);
                    }
                    return Pat::Lenient;
                }
            }
            _ => return self.pattern_mismatch(p, ty, args),
        };
        let args = args.unwrap_or_default();
        if self.apart_by_place(p, path, args, ty) {
            // Said already, and how many it has now is no help.
        } else if args.len() != field_tys.len() && !(args.is_empty() && field_tys.is_empty()) {
            let name = path.to_string();
            self.err(Diagnostic::error(
                "C0205",
                format!(
                    "`{name}` has {} field{}, but the pattern has {}",
                    field_tys.len(),
                    if field_tys.len() == 1 { "" } else { "s" },
                    args.len()
                ),
                p.span,
            ));
        }
        let sub: Vec<Pat> = field_tys
            .iter()
            .enumerate()
            .map(|(i, t)| match args.get(i) {
                Some(a) => self.pattern(a, t),
                None => Pat::Wild,
            })
            .collect();
        for a in args.iter().skip(field_tys.len()) {
            self.pattern(a, &Ty::Unknown);
        }
        Pat::Ctor(ctor, sub)
    }

    /// Whether `segs`, as a pattern writes them, are the name of the record `n`.
    /// Refuses a pattern that takes one of the library's records apart by the place of its
    /// fields (C0327, decision 0141): a field more would break it.
    fn apart_by_place(&mut self, p: &Pattern, path: &Path, args: &[Pattern], ty: &Ty) -> bool {
        let Ty::Named(n, _) = ty else { return false };
        let Some(def) = self.def(n).cloned() else {
            return false;
        };
        if def.kind != DefKind::Record
            || !def.is_the_librarys()
            || std_ns::is_std(Span::at(self.base))
        {
            return false;
        }
        let written = path.to_string();
        let mut d = Diagnostic::error(
            "C0327",
            format!("`{written}` is the library's, and its fields are read by name"),
            p.span,
        )
        .with_label("takes it apart by place");
        // A field that is only passed over asks nothing of the value.
        if args.iter().all(|a| matches!(a.kind, PatternKind::Wild)) {
            d = d
                .with_note(
                    "a later version may give it another field, and this would no longer fit",
                )
                .with_certain_fix(
                    "take it whole",
                    vec![Edit {
                        span: p.span,
                        replacement: "_".into(),
                    }],
                );
        } else {
            let fields = def.ctor.clone().unwrap_or_default();
            let read: Vec<String> = args
                .iter()
                .zip(&fields)
                .filter(|(a, _)| !matches!(a.kind, PatternKind::Wild))
                .map(|(a, f)| match &a.kind {
                    PatternKind::Name(id) if id.name == f.name => format!("`it.{}`", f.name),
                    PatternKind::Name(id) => format!("`it.{}` for `{}`", f.name, id.name),
                    _ => format!("`it.{}` where you wrote `{}`", f.name, self.text_of(a.span)),
                })
                .collect();
            d = d.with_note(format!(
                "a later version may give it another field, and this would no longer fit: write a name here, `it` say, and read {}",
                match read.split_last() {
                    Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
                    _ => read.join(""),
                }
            ));
        }
        self.err(d);
        true
    }

    fn is_record(&self, segs: &[&str], n: &str) -> bool {
        let written = segs.join(".");
        self.def(n).is_some_and(|d| d.kind == DefKind::Record)
            && self.def(&written).is_some_and(|d| d.name == n)
    }

    fn unknown_case(
        &mut self,
        def: &TypeDef,
        case: &str,
        span: Span,
        args: Option<&[Pattern]>,
    ) -> Pat {
        let mut d = Diagnostic::error(
            "C0203",
            format!("`{}` has no case `{case}`", def.name),
            span,
        )
        .with_label("not a case");
        if let Some(now) = std_ns::renamed(Some((&def.name, def.span)), case, span) {
            d = now;
        } else if let Some(s) = suggest(case, def.cases.iter().map(|c| c.name.as_str())) {
            d = d.with_fix(
                format!("change it to `{s}`"),
                vec![Edit {
                    span,
                    replacement: s,
                }],
            );
        }
        self.err(d);
        for a in args.unwrap_or_default() {
            self.pattern(a, &Ty::Unknown);
        }
        Pat::Partial
    }

    /// The patterns a value of type `ty` can have, for one that can't match it.
    fn cases_of(&self, ty: &Ty) -> Option<String> {
        Some(match ty {
            Ty::Option(_) => "it is `Some(value)` or `None`".to_string(),
            Ty::Result(..) => "it is `Ok(value)` or `Err(why)`".to_string(),
            Ty::Named(n, _) => {
                let cases = &self.def(n)?.cases;
                let shown = cases.iter().take(6).map(|c| match &c.fields {
                    Some(fs) => {
                        let names: Vec<String> =
                            fs.iter().map(|f| symbols::camel(&f.name)).collect();
                        format!("`{}({})`", c.name, names.join(", "))
                    }
                    None => format!("`{}`", c.name),
                });
                let shown: Vec<String> = shown.collect();
                if shown.is_empty() {
                    return None;
                }
                let more = if cases.len() > shown.len() {
                    ", ..."
                } else {
                    ""
                };
                format!("its cases are {}{more}", shown.join(", "))
            }
            _ => return None,
        })
    }

    fn pattern_mismatch(&mut self, p: &Pattern, ty: &Ty, args: Option<&[Pattern]>) -> Pat {
        self.err(
            Diagnostic::error(
                "C0204",
                format!("this pattern can't match a value of type `{ty}`"),
                p.span,
            )
            .with_label("wrong kind of pattern")
            .with_notes(self.cases_of(ty)),
        );
        for a in args.unwrap_or_default() {
            self.pattern(a, &Ty::Unknown);
        }
        Pat::Partial
    }
}

impl Ctors for Checker<'_> {
    fn ctors(&self, ty: &Ty) -> Option<Vec<(Ctor, Vec<Ty>)>> {
        match ty {
            Ty::Bool => Some(vec![(bool_ctor(true), vec![]), (bool_ctor(false), vec![])]),
            Ty::Option(t) => {
                let (some, none) = option_ctors();
                Some(vec![(some, vec![(**t).clone()]), (none, vec![])])
            }
            Ty::Result(t, e) => {
                let (ok, err) = result_ctors();
                Some(vec![(ok, vec![(**t).clone()]), (err, vec![(**e).clone()])])
            }
            Ty::Tuple(ts) => Some(vec![(tuple_ctor(ts.len()), ts.clone())]),
            // A list is empty, or a first item and the rest: what list patterns need.
            Ty::List(t) => Some(vec![
                (nil_ctor(), vec![]),
                (cons_ctor(), vec![(**t).clone(), Ty::List(t.clone())]),
            ]),
            Ty::Named(n, args) => {
                let def = self.def(n)?;
                let subst = self.type_subst(n, args);
                match def.kind {
                    DefKind::Enum => Some(
                        def.cases
                            .iter()
                            .map(|c| {
                                let fields = c.fields.clone().unwrap_or_default();
                                (
                                    case_ctor(&def.name, c),
                                    fields.iter().map(|f| f.ty.subst(&subst)).collect(),
                                )
                            })
                            .collect(),
                    ),
                    DefKind::Record => {
                        let fields = def.ctor.clone().unwrap_or_default();
                        Some(vec![(
                            record_ctor(&def.name, fields.len()),
                            fields.iter().map(|f| f.ty.subst(&subst)).collect(),
                        )])
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// An enum of the standard library's, seen from outside it: it may gain a case (decisions
    /// 0110 and 0141), as may a package's that says so (0145). `Option`, `Result` and `Patch`
    /// are the language's, and never do.
    fn grows(&self, ty: &Ty) -> bool {
        let here = Span::at(self.base);
        let theirs = |d: &TypeDef| match std_ns::is_std(d.span) {
            true => !std_ns::is_std(here),
            false => {
                let apart = |n: &Names| n.package(d.span) != n.package(here);
                d.apart.grows && self.names.is_some_and(apart)
            }
        };
        matches!(ty, Ty::Named(n, _) if self.def(n).is_some_and(|d| d.kind == DefKind::Enum && theirs(d)))
    }
}

/// `1 parameter`, `2 parameters`.
/// The entries of a substitution taken from an expected type that say something. `Box<_>`
/// expected says nothing about `T`, and mustn't stop it being worked out from the arguments.
fn known(subst: Vec<(String, Ty)>) -> Vec<(String, Ty)> {
    fn has_unknown(t: &Ty) -> bool {
        match t {
            Ty::Unknown => true,
            Ty::Option(a)
            | Ty::List(a)
            | Ty::Set(a)
            | Ty::Deque(a)
            | Ty::Buffer(a)
            | Ty::Task(a) => has_unknown(a),
            Ty::Result(a, b) | Ty::Map(a, b) => has_unknown(a) || has_unknown(b),
            Ty::Tuple(ts) | Ty::Named(_, ts) | Ty::Opaque(_, ts) => ts.iter().any(has_unknown),
            Ty::Func(ps, r, _) => ps.iter().any(has_unknown) || has_unknown(r),
            _ => false,
        }
    }
    subst.into_iter().filter(|(_, t)| !has_unknown(t)).collect()
}

/// `a` or `an`, for the type named next.
pub(crate) fn article(name: &str) -> &'static str {
    match name.chars().next() {
        Some('a' | 'e' | 'i' | 'o' | 'A' | 'E' | 'I' | 'O') => "an",
        _ => "a",
    }
}

/// The first few of `names` in backticks, and how many more there are.
fn some_of(names: &[String]) -> String {
    const SHOWN: usize = 6;
    let mut out = names
        .iter()
        .take(SHOWN)
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(", ");
    if names.len() > SHOWN {
        out.push_str(&format!(" and {} more", names.len() - SHOWN));
    }
    out
}

/// Whether `Ok(())` is how a function that gives this says that it worked.
fn succeeds_with_nothing(ret: &Ty) -> bool {
    matches!(ret, Ty::Result(ok, _) if **ok == Ty::Void)
}

/// An argument given by a name that none of the parameters has. `alone` is its value, where
/// the parameter it is for has no name at all: then the name can only be left out.
fn no_such_parameter(label: &str, name: &Ident, alone: Option<&Expr>) -> Diagnostic {
    let d = Diagnostic::error(
        "C0206",
        format!("`{label}` has no parameter named `{}`", name.name),
        name.span,
    );
    match alone {
        Some(value) => d.with_fix(
            "leave the name out".to_string(),
            vec![Edit {
                span: Span {
                    end: value.span.start,
                    ..name.span
                },
                replacement: String::new(),
            }],
        ),
        None => d,
    }
}

/// The member every value has, as the function it is: `x.ToString`. (Calling it goes another
/// way; this is the member on its own, which is a function and nothing else.)
fn universal_member(name: &str) -> Option<Ty> {
    (name == "ToString").then(|| Ty::Func(Vec::new(), Box::new(Ty::Str), Caps::default()))
}

/// Whether the standard interface `iface` has a member `name`: `Comparable` and `From` have
/// one each, and what `Equatable` and `Hashable` say has none.
fn may_have(iface: &str, name: &str) -> bool {
    match iface {
        "Comparable" => name == "CompareTo",
        "From" => name == "From",
        _ => false,
    }
}

/// What `Console` has.
const CONSOLE: &[&str] = &["Print", "Write", "ReadLine", "ReadAll"];
/// Those that read, whose code is in `std/console.crn` (decision 0132).
const CONSOLE_READS: &[&str] = &["ReadLine", "ReadAll"];
/// What a program was handed as it started (`Checker::hand_args`).
const ARGS: &str = "args";

fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

/// A key for a number or string literal pattern, equal for equal values (`0x10` and `16`).
/// `None` for strings with interpolation.
fn lit_key(lit: &Lit) -> Option<String> {
    match lit {
        Lit::Int { text, .. } => {
            let t = text.replace('_', "");
            let v = if let Some(hex) = t.strip_prefix("0x") {
                u128::from_str_radix(hex, 16).ok()
            } else if let Some(bin) = t.strip_prefix("0b") {
                u128::from_str_radix(bin, 2).ok()
            } else {
                t.parse().ok()
            };
            Some(format!("i{}", v.map_or(t, |v| v.to_string())))
        }
        Lit::Float { text, .. } => Some(format!("f{}", text.replace('_', ""))),
        Lit::Str(segments) => {
            // By its UTF-16 units, so half a character and text can never be taken for each
            // other, and two ways of writing one string are one key.
            let mut units: Vec<u16> = Vec::new();
            for seg in segments {
                match seg {
                    StrSegment::Text(t) => units.extend(t.encode_utf16()),
                    StrSegment::Half(u) => units.push(*u),
                    StrSegment::Expr { .. } => return None,
                }
            }
            let mut out = String::from("s");
            for u in units {
                out.push_str(&format!("{u:04x}"));
            }
            Some(out)
        }
        _ => None,
    }
}

/// Whether one side of `==` says what the other is: `bs == [6]` makes the `6` a `byte`
/// when `bs` is a `List<byte>`.
fn decides(t: &Ty) -> bool {
    matches!(
        t,
        Ty::List(_) | Ty::Option(_) | Ty::Result(..) | Ty::Tuple(_)
    ) && !t.has_unknown()
}

/// Whether adding `()` after `e` calls what it names: a name or a member (`s.Label`, and
/// `x?.Label`, which `x?.Label()` calls). Not a lambda written out, and not a name holding an
/// optional function, which `()` can't call.
fn calls_with_parens(e: &Expr, found: &Ty) -> bool {
    matches!(
        (&e.kind, found),
        (ExprKind::OptField { .. }, _) | (ExprKind::Name(_) | ExprKind::Field { .. }, Ty::Func(..))
    )
}

/// Two different number types side by side (`i < n` with a `long` and an `int`): says that
/// Cairn never converts them by itself, and offers to convert the narrower side to the wider
/// one, as in `long(n)`. Anything else is left as it was.
fn with_conversion(d: Diagnostic, lhs: &Expr, l: &Ty, rhs: &Expr, r: &Ty) -> Diagnostic {
    let rank = |t: &Ty| match t {
        Ty::Byte => 0,
        Ty::Int => 1,
        Ty::Long => 2,
        Ty::Float => 3,
        _ => 4,
    };
    if !l.is_numeric() || !r.is_numeric() || l == r {
        return d;
    }
    let (narrow, wide, from) = if rank(l) < rank(r) {
        (lhs, r, l)
    } else {
        (rhs, l, r)
    };
    d.with_note("Cairn never converts numbers by itself")
        .with_certain_fix(
            format!("convert the `{from}` side: `{wide}(...)`"),
            vec![
                Edit {
                    span: Span::at(narrow.span.start),
                    replacement: format!("{wide}("),
                },
                Edit {
                    span: Span::at(narrow.span.end),
                    replacement: ")".into(),
                },
            ],
        )
}

/// Codes that mean a pattern itself was wrong, after which exhaustiveness would mislead.
fn arm_pattern_error(code: &str) -> bool {
    matches!(code, "C0201" | "C0203" | "C0204" | "C0205")
}

/// How strongly a branch, list item or operand decides a numeric type: 0 for anything that
/// isn't only number literals, 1 for literals with a `1.5` in them, 2 for integer literals.
/// The lowest rank goes first, and the others take its type (`if (c) a else 0`, `2 + 1.5`).
fn literal_rank(e: &Expr) -> u8 {
    if !literal_number(e) {
        0
    } else if has_float_literal(e) {
        1
    } else {
        2
    }
}

fn has_float_literal(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Lit(Lit::Float { .. }) => true,
        ExprKind::Unary { expr, .. } => has_float_literal(expr),
        ExprKind::Binary { lhs, rhs, .. } => has_float_literal(lhs) || has_float_literal(rhs),
        ExprKind::Block(b) => b.tail.as_ref().is_some_and(|t| has_float_literal(t)),
        _ => false,
    }
}

/// Is this expression made only of number literals, like `1`, `-1` or `(1 + 2)`?
/// Looks at most 32 levels deep, so long chains like `a + a + ... + a` stay linear.
fn literal_number(e: &Expr) -> bool {
    fn go(e: &Expr, budget: usize) -> bool {
        if budget == 0 {
            return false;
        }
        match &e.kind {
            ExprKind::Lit(Lit::Int { suffix: None, .. } | Lit::Float { suffix: None, .. }) => true,
            ExprKind::Unary {
                op: UnOp::Neg,
                expr,
            } => go(expr, budget - 1),
            ExprKind::Binary {
                op: BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem,
                lhs,
                rhs,
            } => go(rhs, budget - 1) && go(lhs, budget - 1),
            // `{ 0 }`: a block that is only a literal.
            ExprKind::Block(b) if b.stmts.is_empty() => {
                b.tail.as_ref().is_some_and(|t| go(t, budget - 1))
            }
            _ => false,
        }
    }
    go(e, 32)
}

/// Source text with `//` and `/* */` comments removed (strings are left alone; a comma
/// inside one doesn't matter for where it's used).
fn strip_comments(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("//") {
            rest = r.find('\n').map(|i| &r[i..]).unwrap_or("");
        } else if let Some(r) = rest.strip_prefix("/*") {
            rest = r.find("*/").map(|i| &r[i + 2..]).unwrap_or("");
        } else {
            let c = rest.chars().next().unwrap();
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// What is wrong with a type no value can have (`Checker::impossible`).
type Impossible = (
    Option<(Ty, &'static str)>,
    String,
    &'static str,
    &'static str,
);

/// What can be a key, and what can't.
const KEYS: &str =
    "numbers, strings, tuples, records and enums can; classes, lists and functions can't";

/// Is this the word `None`?
pub(crate) fn is_none(e: &Expr) -> bool {
    matches!(&e.kind, ExprKind::Name(id) if id.name == "None")
}

/// Where `f` would say what it needs of each generic parameter in `scope`, its own or its
/// type's, and what goes before that: at the end of the clause that is there, or as a new one
/// after its parameters, what it `uses` and its other clauses.
fn wheres(f: &FnDecl, scope: &[String]) -> Vec<(String, u32, String)> {
    let end = |w: &crate::syntax::ast::WhereClause| {
        w.bounds.last().map_or(w.param.span.end, |b| b.span.end)
    };
    let after = (f.where_clauses.last().map(end))
        .or_else(|| f.uses.last().map(|u| u.span.end))
        .unwrap_or(f.params_end);
    scope
        .iter()
        .map(
            |p| match f.where_clauses.iter().find(|w| w.param.name == *p) {
                Some(w) => (p.clone(), end(w), ", ".to_string()),
                None => (p.clone(), after, format!(" where {p} : ")),
            },
        )
        .collect()
}

/// Why a value of type `t` has no `==`: there is nothing to compare, or it is a function or
/// a task, which are compared by nothing a program can see.
fn no_equality(t: &Ty) -> &'static str {
    match t {
        Ty::Void => "nothing to compare",
        Ty::Task(_) => "tasks have no `==`; `await` them and compare what they produce",
        Ty::Stream(_) => "streams have no `==`; compare the items they give",
        Ty::Deque(_) => "deques have no `==`; compare their `ToList()`s",
        _ => "functions have no `==`",
    }
}

/// An `if`, or an `else if` chain, with no final `else`.
fn if_without_else(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::If {
            otherwise: None, ..
        } => true,
        ExprKind::If {
            otherwise: Some(o), ..
        } => if_without_else(o),
        _ => false,
    }
}

/// Does this loop body contain a `break` for this loop (not for a nested loop or lambda)?
fn breaks_out(e: &Expr) -> bool {
    fn stmt(s: &Stmt) -> bool {
        match &s.kind {
            StmtKind::Let {
                init, otherwise, ..
            } => {
                init.as_ref().is_some_and(breaks_out)
                    || otherwise.as_ref().is_some_and(|b| {
                        b.stmts.iter().any(stmt) || b.tail.as_deref().is_some_and(breaks_out)
                    })
            }
            StmtKind::Expr { expr, .. } => breaks_out(expr),
            StmtKind::Item(_) => false,
        }
    }
    match &e.kind {
        ExprKind::Break => true,
        // A `break` inside these belongs to them, not to the loop being asked about.
        // (A loop's header can't contain `break` at all: C0230.)
        ExprKind::While { .. }
        | ExprKind::For { .. }
        | ExprKind::Foreach { .. }
        | ExprKind::Lambda { .. } => false,
        ExprKind::Block(b) => b.stmts.iter().any(stmt) || b.tail.as_deref().is_some_and(breaks_out),
        ExprKind::If {
            cond,
            then,
            otherwise,
        } => breaks_out(cond) || breaks_out(then) || otherwise.as_deref().is_some_and(breaks_out),
        ExprKind::Match { scrutinee, arms } => {
            breaks_out(scrutinee)
                || arms
                    .iter()
                    .any(|a| a.guard.as_ref().is_some_and(breaks_out) || breaks_out(&a.body))
        }
        ExprKind::Field { base, .. }
        | ExprKind::OptField { base, .. }
        | ExprKind::Generic { base, .. } => breaks_out(base),
        ExprKind::Call { callee, args } => {
            breaks_out(callee) || args.iter().any(|a| breaks_out(&a.value))
        }
        ExprKind::Index { base, index } => breaks_out(base) || breaks_out(index),
        ExprKind::Unary { expr, .. }
        | ExprKind::Try(expr)
        | ExprKind::Await(expr)
        | ExprKind::Is { expr, .. } => breaks_out(expr),
        ExprKind::IncDec { target, .. } => breaks_out(target),
        ExprKind::Binary { lhs, rhs, .. } => breaks_out(lhs) || breaks_out(rhs),
        ExprKind::Assign { target, value, .. } => breaks_out(target) || breaks_out(value),
        ExprKind::Return(v) => v.as_deref().is_some_and(breaks_out),
        ExprKind::Yield(v) => breaks_out(v),
        ExprKind::List(es) | ExprKind::Tuple(es) => es.iter().any(breaks_out),
        ExprKind::Map(pairs) => pairs.iter().any(|(k, v)| breaks_out(k) || breaks_out(v)),
        ExprKind::Range { start, end, .. } => {
            start.as_deref().is_some_and(breaks_out) || end.as_deref().is_some_and(breaks_out)
        }
        ExprKind::With { base, fields } => {
            breaks_out(base) || fields.iter().any(|(_, v)| breaks_out(v))
        }
        ExprKind::Lit(Lit::Str(segments)) => segments
            .iter()
            .any(|seg| matches!(seg, StrSegment::Expr { expr, .. } if breaks_out(expr))),
        ExprKind::Lit(_)
        | ExprKind::Name(_)
        | ExprKind::This
        | ExprKind::Continue
        | ExprKind::Error => false,
    }
}

fn bool_ctor(b: bool) -> Ctor {
    Ctor {
        name: b.to_string(),
        qualifier: None,
        arity: 0,
        unit: true,
    }
}

fn option_ctors() -> (Ctor, Ctor) {
    (
        Ctor {
            name: "Some".into(),
            qualifier: None,
            arity: 1,
            unit: false,
        },
        Ctor {
            name: "None".into(),
            qualifier: None,
            arity: 0,
            unit: true,
        },
    )
}

fn result_ctors() -> (Ctor, Ctor) {
    (
        Ctor {
            name: "Ok".into(),
            qualifier: None,
            arity: 1,
            unit: false,
        },
        Ctor {
            name: "Err".into(),
            qualifier: None,
            arity: 1,
            unit: false,
        },
    )
}

/// Whether a reduced pattern matches every value: `_` and names, and tuples and records made
/// of such. An enum's case (which carries its enum's name), `Some`, `Ok`, a `bool` or a
/// list's shape can fail.
fn irrefutable(p: &Pat) -> bool {
    match p {
        Pat::Wild => true,
        Pat::Ctor(c, args) => {
            let one_shape = c.name == "()"
                || (c.qualifier.is_none()
                    && !["Some", "None", "Ok", "Err", "true", "false", "[]", "[..]"]
                        .contains(&c.name.as_str()));
            one_shape && args.iter().all(irrefutable)
        }
        _ => false,
    }
}

/// The empty list, for exhaustiveness (decision 0056).
fn nil_ctor() -> Ctor {
    Ctor {
        name: "[]".into(),
        qualifier: None,
        arity: 0,
        unit: true,
    }
}

/// A list's first item and the rest of it, for exhaustiveness.
fn cons_ctor() -> Ctor {
    Ctor {
        name: "[..]".into(),
        qualifier: None,
        arity: 2,
        unit: false,
    }
}

/// A list pattern as exhaustiveness sees it: a chain of first items and rests. `[a, b]` is
/// `a` then `b` then the empty list; `[a, ..]` is `a` then anything. The items after a `..`
/// are counted from the end, which this chain can't follow: when they can't fail, they only
/// ask for that many more items; when they can, the pattern covers nothing for certain.
fn list_pat(items: Vec<Pat>, rest: Option<usize>) -> Pat {
    let (prefix, suffix) = match rest {
        None => (items, Vec::new()),
        Some(at) => {
            let mut prefix = items;
            let suffix = prefix.split_off(at.min(prefix.len()));
            (prefix, suffix)
        }
    };
    let mut tail = match rest {
        None => Pat::Ctor(nil_ctor(), Vec::new()),
        Some(_) if suffix.iter().all(irrefutable) => Pat::Wild,
        Some(_) => return Pat::Partial,
    };
    for _ in &suffix {
        tail = Pat::Ctor(cons_ctor(), vec![Pat::Wild, tail]);
    }
    for p in prefix.into_iter().rev() {
        tail = Pat::Ctor(cons_ctor(), vec![p, tail]);
    }
    tail
}

fn tuple_ctor(n: usize) -> Ctor {
    Ctor {
        name: "()".into(),
        qualifier: None,
        arity: n,
        unit: false,
    }
}

fn record_ctor(name: &str, n: usize) -> Ctor {
    Ctor {
        name: name.into(),
        qualifier: None,
        arity: n,
        unit: false,
    }
}

fn case_ctor(enum_name: &str, case: &CaseSig) -> Ctor {
    Ctor {
        name: case.name.clone(),
        qualifier: Some(enum_name.to_string()),
        arity: case.fields.as_ref().map_or(0, Vec::len),
        unit: case.fields.is_none(),
    }
}

/// A collection, an Option or a tuple with `void` for one of its parts: `Map<void, int>`.
/// (`Result<void, E>` and a function that returns nothing are fine.)
fn holds_void(t: &Ty) -> bool {
    let holder = matches!(
        t,
        Ty::List(_)
            | Ty::Set(_)
            | Ty::Deque(_)
            | Ty::Map(..)
            | Ty::Option(_)
            | Ty::Tuple(_)
            | Ty::Buffer(_)
    );
    let parts = t.parts();
    (holder && parts.iter().any(|p| **p == Ty::Void)) || parts.iter().any(|p| holds_void(p))
}

/// Where each name in a pattern is written. (A name that turns out to be a case, like
/// `None`, is among them: nothing is declared there, so nothing refers to it.)
fn pattern_name_spans(p: &Pattern, out: &mut Vec<(u32, u32)>) {
    match &p.kind {
        PatternKind::Name(id) => out.push((id.span.start, id.span.end)),
        PatternKind::Case {
            args: Some(args), ..
        } => args.iter().for_each(|a| pattern_name_spans(a, out)),
        PatternKind::Tuple(parts) | PatternKind::List { items: parts, .. } => {
            parts.iter().for_each(|a| pattern_name_spans(a, out))
        }
        _ => {}
    }
}

/// `record`, `class`, `enum` or `interface`.
fn kind_word(k: DefKind) -> &'static str {
    match k {
        DefKind::Record => "record",
        DefKind::Class => "class",
        DefKind::Enum => "enum",
        DefKind::Interface => "interface",
    }
}

/// A type's name without its namespace.
fn short_type(n: &str) -> &str {
    n.rsplit('.').next().unwrap_or(n)
}

/// A type as a one-line declaration, for a hole: `record Cell(int Row, int Col)`,
/// `enum Shape { Circle(double Radius), Empty }`.
fn declaration(def: &TypeDef) -> String {
    let name = short_type(&def.name);
    let generics = if def.generics.is_empty() {
        String::new()
    } else {
        format!("<{}>", def.generics.join(", "))
    };
    let fields = |fs: &[(String, &Ty)]| {
        fs.iter()
            .map(|(n, t)| format!("{t} {n}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let of_fields = |fs: &[symbols::FieldSig]| {
        fields(
            &fs.iter()
                .map(|f| (f.name.clone(), &f.ty))
                .collect::<Vec<_>>(),
        )
    };
    let of_params = |ps: &[symbols::ParamSig]| {
        fields(
            &ps.iter()
                .map(|p| (p.name.clone(), &p.ty))
                .collect::<Vec<_>>(),
        )
    };
    match def.kind {
        DefKind::Record => format!("record {name}{generics}({})", of_fields(&def.fields)),
        DefKind::Class => format!("class {name}{generics} {{ {} }}", of_fields(&def.fields)),
        DefKind::Enum => {
            let cases: Vec<String> = def
                .cases
                .iter()
                .map(|c| match &c.fields {
                    Some(fs) => format!("{}({})", c.name, of_params(fs)),
                    None => c.name.clone(),
                })
                .collect();
            format!("enum {name}{generics} {{ {} }}", cases.join(", "))
        }
        DefKind::Interface => {
            let ms: Vec<String> = def
                .methods
                .iter()
                .map(|m| format!("{} {}(...)", m.ret, m.name))
                .collect();
            format!("interface {name}{generics} {{ {} }}", ms.join("; "))
        }
    }
}

/// `None`, `[]` or `[:]`: a value that says nothing of what it holds.
fn vague_literal(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Name(id) => id.name == "None",
        ExprKind::List(items) => items.is_empty(),
        ExprKind::Map(entries) => entries.is_empty(),
        _ => false,
    }
}

/// Whether a type's name is a part of `t`: `Point?`, `List<Point>` where `Point` was
/// written as a value.
fn holds_type_name(t: &Ty) -> bool {
    t.parts()
        .iter()
        .any(|p| matches!(p, Ty::TypeName(_)) || holds_type_name(p))
}

/// Whether a number is worked out with a division.
fn divides(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Binary { op, lhs, rhs } => *op == BinOp::Div || divides(lhs) || divides(rhs),
        ExprKind::Unary { expr, .. } => divides(expr),
        _ => false,
    }
}

/// Says that an `int` division gives an `int`, and converts both sides of it when `expr` is
/// one division and nothing else.
fn whole_division(d: Diagnostic, expr: Option<&Expr>) -> Diagnostic {
    let d = d.with_note(
        "`int / int` is an `int`, its fraction dropped: convert both sides before dividing, `double(a) / double(b)`",
    );
    match expr.map(|e| &e.kind) {
        Some(ExprKind::Binary {
            op: BinOp::Div,
            lhs,
            rhs,
        }) if !divides(lhs) && !divides(rhs) => {
            let mut edits = around(lhs.span, "double(", ")");
            edits.extend(around(rhs.span, "double(", ")"));
            d.with_fix("divide as `double`s", edits)
        }
        _ => d,
    }
}

/// The edits that put `before` and `after` around what is at `span`.
fn around(span: Span, before: &str, after: &str) -> Vec<Edit> {
    vec![
        Edit {
            span: Span::at(span.start),
            replacement: before.into(),
        },
        Edit {
            span: Span::at(span.end),
            replacement: after.into(),
        },
    ]
}

/// Whether `e` calls what is written `name`: `Ok(1)`.
fn is_call_of(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Call { callee, .. }
        if matches!(&callee.kind, ExprKind::Name(id) if id.name == name))
}

/// Whether a way through `e` ends with no value written: an `if` with no `else`, `_ => {}`.
fn may_end_in_nothing(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Block(b) => match b.tail.as_deref() {
            Some(tail) => may_end_in_nothing(tail),
            // One that leaves is as good as a value.
            None => !b.stmts.last().is_some_and(|s| {
                matches!(&s.kind, StmtKind::Expr { expr, .. }
                    if matches!(expr.kind, ExprKind::Return(_) | ExprKind::Break | ExprKind::Continue))
            }),
        },
        ExprKind::If {
            then, otherwise, ..
        } => {
            may_end_in_nothing(then)
                || otherwise.as_deref().is_none_or(may_end_in_nothing)
        }
        ExprKind::Match { arms, .. } => arms.iter().any(|a| may_end_in_nothing(&a.body)),
        ExprKind::While { .. } | ExprKind::For { .. } | ExprKind::Foreach { .. } => true,
        _ => false,
    }
}

/// Where a value that `ends_of` found stands.
struct End<'a> {
    expr: &'a Expr,
    /// The last line of a block, so a `let` or a `;` may stand there.
    braced: bool,
    /// A loop's body that is one statement with a `;` of its own (`foreach (x in xs)
    /// seen.Add(x);`), which drops the value.
    ended: bool,
    /// The `if`, `match` or loop that it is a branch, an arm or the body of, or the block that
    /// it ends where there is none. An `else if` belongs to the first `if`.
    inside: Option<&'a Expr>,
}

/// The expressions whose value `e` comes to, however deep: the ends of a statement's branches,
/// arms and blocks, and of a loop's body, whose value nothing takes.
fn ends_of<'a>(
    e: &'a Expr,
    braced: bool,
    ended: bool,
    inside: Option<&'a Expr>,
    out: &mut Vec<End<'a>>,
) {
    match &e.kind {
        ExprKind::Block(b) => {
            if let Some(tail) = &b.tail {
                ends_of(tail, true, false, inside.or(Some(e)), out);
            }
        }
        ExprKind::If {
            then, otherwise, ..
        } => {
            // An `else if` is no `if` of its own, and is called with the one it belongs to.
            let whole = match inside {
                Some(o) if chained(o, e) => Some(o),
                _ => Some(e),
            };
            ends_of(then, false, ended, whole, out);
            if let Some(otherwise) = otherwise {
                ends_of(otherwise, false, ended, whole, out);
            }
        }
        ExprKind::Match { arms, .. } => {
            for a in arms {
                ends_of(&a.body, false, ended, Some(e), out);
            }
        }
        // The `;` is in the loop's span and not in its body's.
        ExprKind::While { body, .. }
        | ExprKind::For { body, .. }
        | ExprKind::Foreach { body, .. } => {
            ends_of(
                body,
                false,
                ended || body.span.end != e.span.end,
                Some(e),
                out,
            );
        }
        _ => out.push(End {
            expr: e,
            braced,
            ended,
            inside,
        }),
    }
}

/// Whether `e` is an `else if` of the `if` `first`.
fn chained(first: &Expr, e: &Expr) -> bool {
    let mut at = first;
    while let ExprKind::If {
        otherwise: Some(o), ..
    } = &at.kind
    {
        if std::ptr::eq(&**o, e) {
            return true;
        }
        at = o;
    }
    false
}
