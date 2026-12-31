//! The query database (Phase 1, milestone 4): the one way the CLI, and later the editor
//! and the playground, ask the compiler about files. See decision 0014.
//!
//! Inputs are file texts, set with [`Database::set_file`]. Everything else is a query
//! (`parse`, `analysis`, `diagnostics`, `outline`, `build`) computed the first time it's
//! asked for and kept until the text it came from changes.
//!
//! Results are stored by the file's **content**, not its path: two files with the same text
//! share them, and a file edited and then changed back (an editor's undo) gets its old
//! results back without recomputing. A program of one file depends on nothing but its own
//! text, so its text is the whole key.
//!
//! A project of several files (decision 0039, `set_project`) is kept in `ProjectState`:
//! each file's parse and its interface (`outline::interface`), the project's names, its
//! declarations collected once after each edit (`check::Collected`), and its constants
//! worked out once after each edit. A file's check is kept until its own text or the digest
//! of every file's interface changes, so an edit inside a function body checks no other
//! file again.

use crate::check::{analyze, analyze_in, Analysis, Within};
use crate::codegen;
use crate::diag::{file_base, Diagnostic};
use crate::project::{rename, Layout, Names, Role};
use crate::syntax::{
    ast::File, ast::ItemKind, ast::TopDecl, outline::interface, outline::outline,
    outline::top_level_names, parse_file, parse_file_at,
};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// How many texts that no file currently has are kept, newest first, so undoing an edit is
/// free. Older ones are dropped.
const RECENT: usize = 16;

/// A parsed file and its syntax errors.
pub struct Parsed {
    pub file: File,
    pub diags: Vec<Diagnostic>,
}

/// The result of building a file: the WebAssembly module, or every diagnostic if anything
/// stopped it (errors from parsing or checking, or C03xx errors from code generation).
pub type Build = Result<Arc<[u8]>, Arc<[Diagnostic]>>;

/// Everything computed from one text. Each field is filled the first time it's asked for.
#[derive(Default)]
struct Results {
    parsed: OnceLock<Arc<Parsed>>,
    analysis: OnceLock<Arc<Analysis>>,
    diagnostics: OnceLock<Arc<[Diagnostic]>>,
    outline: OnceLock<Arc<str>>,
    build: OnceLock<Build>,
}

/// How many times each query has actually run, as opposed to being answered from what was
/// already computed. Tests use it to prove results are reused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub parses: usize,
    pub checks: usize,
    pub builds: usize,
    /// How often a project's declarations were collected: once after an edit, however
    /// many files are checked.
    pub collections: usize,
}

#[derive(Default)]
struct Counters {
    parses: AtomicUsize,
    checks: AtomicUsize,
    builds: AtomicUsize,
    collections: AtomicUsize,
}

/// One file of the project, as the database last read it.
struct Seen {
    text: Arc<str>,
    /// Parsed with the file's own range of offsets (`diag::file_base`).
    parsed: Arc<Parsed>,
    /// The same, its declarations under their full names (`project::rename`).
    renamed: Arc<File>,
    /// What other files can use of it (`outline::interface`).
    interface: String,
    /// The check of this text, with the project digest it was made under.
    analysis: Option<(u64, Arc<Analysis>)>,
}

/// What the database remembers of a project (decision 0039). A file is checked against
/// the *interfaces* of the others: `digest` is all of them, hashed, and a file's check is
/// kept until its own text or the digest changes. So editing a function's body, which
/// changes no interface, checks no other file again.
#[derive(Default)]
struct ProjectState {
    seen: Vec<Option<Seen>>,
    digest: u64,
    names: Arc<Names>,
    /// Every file's declarations, renamed, in one list: what the checker collects from.
    decls: Arc<File>,
    /// Counts the edits seen. What is worked out from all the files is kept by it.
    generation: u64,
    /// The project's constants worked out, and the edit count they were worked out at.
    consts: Option<(u64, Arc<crate::check::consts::Consts>)>,
    /// The project's declarations collected, and the edit count they were collected at.
    collected: Option<(u64, Arc<crate::check::Collected>)>,
    /// The same as each kind of file sees it, where there are packages (decision 0145).
    sights: HashMap<crate::project::Sight, (u64, Arc<crate::check::Collected>)>,
    /// Each file as the editor queries read it, and the edit count it was made at: a
    /// question about a name asks every file that writes it, and making a view copies
    /// the project's declarations.
    views: HashMap<usize, (u64, FileView)>,
}

/// What stops a project being built: each file's messages, by its path.
pub type ProjectErrors = Vec<(String, Vec<Diagnostic>)>;

/// The compiler's memory of a set of files.
#[derive(Default)]
pub struct Database {
    /// The project the files belong to, if they are one (`set_project`).
    layout: Option<Layout>,
    project: Mutex<ProjectState>,
    /// Each file's current text, by path.
    files: HashMap<String, Arc<str>>,
    /// Results by text. Holds every current text, plus up to `RECENT` others.
    results: HashMap<Arc<str>, Arc<Results>>,
    /// Texts no file has any more, most recent last.
    recent: VecDeque<Arc<str>>,
    counters: Counters,
    /// The most linear memory a project's module may have (`limit_memory`).
    memory_pages: Option<u32>,
}

/// The most diagnostics one file reports.
pub const MAX_DIAGNOSTICS: usize = 200;

impl Database {
    pub fn new() -> Database {
        Database::default()
    }

    /// Sets a file's text, adding the file if it's new. Returns whether anything changed:
    /// setting the text a file already has keeps every result.
    pub fn set_file(&mut self, path: &str, text: impl Into<String>) -> bool {
        let text = text.into();
        if self.files.get(path).is_some_and(|t| **t == *text) {
            return false;
        }
        // Reuse the stored text if another file, or a recent version, has the same one.
        let text: Arc<str> = match self.results.get_key_value(text.as_str()) {
            Some((t, _)) => t.clone(),
            None => Arc::from(text),
        };
        // Texts are stored once, so comparing pointers is comparing texts.
        self.recent.retain(|t| !Arc::ptr_eq(t, &text));
        self.results.entry(text.clone()).or_default();
        if let Some(old) = self.files.insert(path.to_string(), text) {
            self.retire(old);
        }
        true
    }

    /// Forgets a file. Its results stay for a while in case it comes back.
    pub fn remove_file(&mut self, path: &str) {
        if let Some(old) = self.files.remove(path) {
            self.retire(old);
        }
    }

    /// Says the files at the layout's paths are one project: from now on each is checked
    /// with the others in view. Their texts are set with `set_file`, before or after.
    pub fn set_project(&mut self, layout: Layout) {
        assert!(
            layout.members.len() <= crate::diag::MAX_USER_FILES,
            "a project can have at most {} files",
            crate::diag::MAX_USER_FILES
        );
        if self.layout.as_ref() != Some(&layout) {
            self.layout = Some(layout);
            *self.project.lock().unwrap() = ProjectState::default();
        }
    }

    /// The project the files belong to, if `set_project` named one.
    pub fn layout(&self) -> Option<&Layout> {
        self.layout.as_ref()
    }

    /// The number of the project's file at `path`, if it is one.
    fn member(&self, path: &str) -> Option<usize> {
        self.layout.as_ref()?.index(path)
    }

    /// Brings what is remembered of the project up to date with the files' texts.
    fn refresh(&self, st: &mut ProjectState) {
        let layout = self.layout.as_ref().expect("a project");
        st.seen.resize_with(layout.members.len(), || None);
        let mut changed = false;
        let mut interfaces_changed = false;
        for (i, member) in layout.members.iter().enumerate() {
            let text = self.text(&member.path);
            if st.seen[i]
                .as_ref()
                .is_some_and(|s| Arc::ptr_eq(&s.text, &text))
            {
                continue;
            }
            changed = true;
            self.counters.parses.fetch_add(1, Ordering::Relaxed);
            let (file, diags) = parse_file_at(&text, file_base(i));
            let mut renamed = file.clone();
            rename(&mut renamed, member);
            let offers = interface(&file, member.role);
            if st.seen[i].as_ref().map(|s| s.interface.as_str()) != Some(offers.as_str()) {
                interfaces_changed = true;
            }
            st.seen[i] = Some(Seen {
                text,
                parsed: Arc::new(Parsed { file, diags }),
                renamed: Arc::new(renamed),
                interface: offers,
                analysis: None,
            });
        }
        if !changed {
            return;
        }
        let seen: Vec<&Seen> = st.seen.iter().flatten().collect();
        // The declarations are put together again after any edit, so that the file being
        // checked is collected from as it now stands. The digest moves only when an
        // interface does.
        let files: Vec<&File> = seen.iter().map(|s| &s.parsed.file).collect();
        st.names = Arc::new(Names::new(layout, &files));
        // A source file's constants are declarations too. The `let`s of the entry file and
        // of a test file are their own globals.
        let mut decls: Vec<TopDecl> = st
            .seen
            .iter()
            .zip(&layout.members)
            .filter_map(|(s, member)| Some((s.as_ref()?, member)))
            .flat_map(|(s, member)| {
                s.renamed.decls.iter().filter(move |d| match d {
                    TopDecl::Item(_) => true,
                    TopDecl::Stmt(stmt) => {
                        member.role == Role::Source && crate::project::constant_name(stmt).is_some()
                    }
                    // A declared capability is the project's, as a type is (decision 0093).
                    TopDecl::Capability(_) => true,
                    TopDecl::Using(..) | TopDecl::Uses(..) => false,
                })
            })
            .cloned()
            .collect();
        // The standard library's namespaces any file opens (decision 0077), under their own
        // names: each file sees those it opens itself (`Checker::def`).
        for ns in crate::check::std_ns::opened(files.iter().copied()) {
            decls.extend(crate::check::std_ns::parsed(ns).decls.iter().cloned());
        }
        decls.extend(crate::check::tool::records(
            st.seen.iter().flatten().flat_map(|s| &s.renamed.decls),
        ));
        st.decls = Arc::new(File { decls });
        st.generation += 1;
        if interfaces_changed {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            layout.hash(&mut h);
            for s in &seen {
                s.interface.hash(&mut h);
            }
            st.digest = h.finish();
        }
    }

    /// The project's constants worked out, and what is wrong with their values (decision
    /// 0039). One step for the whole project, made again after any edit: it reads every
    /// constant's value, which no interface holds.
    fn consts(&self, st: &mut ProjectState) -> Arc<crate::check::consts::Consts> {
        self.refresh(st);
        if let Some((at, kept)) = &st.consts {
            if *at == st.generation {
                return kept.clone();
            }
        }
        // The files that declare constants: the types of their values' parts are needed.
        let mut files: Vec<usize> = st
            .decls
            .decls
            .iter()
            .filter_map(|d| match d {
                TopDecl::Stmt(s) => Some(s.span.file()),
                _ => None,
            })
            .collect();
        files.sort_unstable();
        files.dedup();
        let worked = if files.is_empty() {
            Default::default()
        } else {
            let analyses: HashMap<usize, Arc<Analysis>> = files
                .into_iter()
                .map(|i| (i, self.member_analysis(st, i)))
                .collect();
            // The declarations as they now stand (see `build_project`).
            let collected = self.collected(st);
            crate::check::consts::evaluate(&st.decls, &st.names, &collected.syms, &|span| {
                analyses
                    .get(&span.file())
                    .map_or(crate::check::ty::Ty::Unknown, |a| a.types.at(span))
            })
        };
        let worked = Arc::new(worked);
        st.consts = Some((st.generation, worked.clone()));
        worked
    }

    /// The project's declarations as they now stand, collected once after each edit.
    fn collected(&self, st: &mut ProjectState) -> Arc<crate::check::Collected> {
        self.refresh(st);
        if let Some((at, kept)) = &st.collected {
            if *at == st.generation {
                return kept.clone();
            }
        }
        self.counters.collections.fetch_add(1, Ordering::Relaxed);
        let collected = Arc::new(crate::check::Collected::new(&st.decls, &st.names));
        st.collected = Some((st.generation, collected.clone()));
        collected
    }

    /// The project's declarations as its file number `i` sees them (decision 0145): the same as
    /// any other's, unless there are packages.
    fn collected_for(&self, st: &mut ProjectState, i: usize) -> Arc<crate::check::Collected> {
        let whole = self.collected(st);
        let at = crate::diag::Span::at(file_base(i));
        let Some(sight) = st.names.sight(at).filter(|_| st.names.has_packages()) else {
            return whole;
        };
        if let Some((at, kept)) = st.sights.get(sight) {
            if *at == st.generation {
                return kept.clone();
            }
        }
        let sight = sight.clone();
        let seen = Arc::new(whole.seen_from(&sight, &st.names));
        // Those of an edit ago are of no use any more.
        let now = st.generation;
        st.sights.retain(|_, (at, _)| *at == now);
        st.sights.insert(sight, (now, seen.clone()));
        seen
    }

    /// The check of the project's file number `i`.
    fn member_analysis(&self, st: &mut ProjectState, i: usize) -> Arc<Analysis> {
        self.refresh(st);
        let digest = st.digest;
        let seen = st.seen[i].as_ref().expect("refreshed");
        if let Some((under, analysis)) = &seen.analysis {
            if *under == digest {
                return analysis.clone();
            }
        }
        self.counters.checks.fetch_add(1, Ordering::Relaxed);
        let collected = self.collected_for(st, i);
        let seen = st.seen[i].as_ref().expect("refreshed");
        let layout = self.layout.as_ref().expect("a project");
        let within = Within {
            decls: &st.decls,
            collected: &collected,
            names: &st.names,
            role: layout.members[i].role,
            models: layout.models.as_deref(),
            database: layout.database.as_ref(),
        };
        let analysis = Arc::new(analyze_in(
            &seen.renamed,
            &seen.text,
            file_base(i),
            Some(&within),
        ));
        st.seen[i].as_mut().expect("refreshed").analysis = Some((digest, analysis.clone()));
        analysis
    }

    /// The tools and handlers in file `i` that keep state (C0295) by way of another file's
    /// code, which its own check can't see: `asked` is that check.
    fn kept_between(&self, st: &mut ProjectState, i: usize, asked: &Analysis) -> Vec<Diagnostic> {
        if !asked.state.asks() {
            return Vec::new();
        }
        let members = &self.layout.as_ref().expect("a project").members;
        // A test file's code is there only when its own tests run.
        let files: Vec<Arc<Analysis>> = (0..members.len())
            .filter(|&j| j == i || members[j].role != Role::Test)
            .map(|j| self.member_analysis(st, j))
            .collect();
        let graphs: Vec<&crate::check::state_report::Kept> =
            files.iter().map(|a| &a.state).collect();
        let collected = self.collected(st);
        let line = |at: crate::diag::Span| {
            let seen = st.seen.get(at.file()).and_then(Option::as_ref);
            let text = seen.map_or("", |s| &*s.text);
            let to = (at.local().start as usize).min(text.len());
            let line = text.as_bytes()[..to]
                .iter()
                .filter(|&&b| b == b'\n')
                .count()
                + 1;
            match members.get(at.file()).filter(|_| at.file() != i) {
                Some(m) => format!("line {line} of {}", m.path),
                None => format!("line {line}"),
            }
        };
        let clean = files
            .iter()
            .all(|a| !a.diags.iter().any(Diagnostic::is_error));
        let mut found = crate::check::state_report::report(
            &graphs,
            &asked.state,
            &collected.syms,
            &line,
            clean,
        );
        found.retain(|d| {
            let mut said = asked.diags.iter();
            !said.any(|s| s.code == d.code && s.span == d.span)
        });
        found
    }

    /// The file, or the whole project, built and held against what the rule on state says of
    /// it (`unfollowed.rs`), for the tests. One that keeps state (C0295) is built all the
    /// same. `None` if it has another error.
    #[doc(hidden)]
    pub fn unfollowed(&self, path: &str) -> Option<crate::unfollowed::Compared> {
        use crate::unfollowed::{compare, Part};
        let stops = |d: &&Diagnostic| d.is_error() && d.code != "C0295";
        if self.member(path).is_none() {
            let (text, r) = self.text_and_results(path);
            if self.diagnostics_of(&text, &r).iter().any(|d| stops(&d)) {
                return None;
            }
            let analysis = self.analysis_of(&text, &r);
            let source = crate::diag::SourceFile::new(path, &*text);
            let file = &self.parse_of(&text, &r).file;
            let wasm = codegen::compile_from(file, &analysis, &source).ok()?;
            let part = Part {
                path,
                text: &text,
                kept: &analysis.state,
            };
            return Some(compare(&wasm, &[part], &analysis.syms));
        }
        let (wasm, _) = self.build_project_but(false, false, &["C0295"]).ok()?;
        let members = &self.layout.as_ref()?.members;
        let mut st = self.project.lock().unwrap();
        let program = (0..members.len()).filter(|&i| members[i].role != Role::Test);
        let files: Vec<(usize, Arc<Analysis>)> = program
            .map(|i| (i, self.member_analysis(&mut st, i)))
            .collect();
        let collected = self.collected(&mut st);
        let parts: Vec<Part> = files
            .iter()
            .map(|(i, a)| Part {
                path: &members[*i].path,
                text: st.seen[*i].as_ref().map_or("", |s| &*s.text),
                kept: &a.state,
            })
            .collect();
        Some(compare(&wasm, &parts, &collected.syms))
    }

    /// A diagnostic as it is handed out: its places are places in its file's own text.
    fn local(mut d: Diagnostic) -> Diagnostic {
        crate::check::as_written(&mut d);
        d.span = d.span.local();
        for fix in &mut d.fixes {
            for edit in &mut fix.edits {
                edit.span = edit.span.local();
            }
        }
        d
    }

    /// The whole project as one module: every source file's code, with the entry file's
    /// statements its entry. With `tests`, the module `cairn test` runs, which has the
    /// files under `tests/` too. If any file has an error, or the code generator refuses
    /// something, what comes back is each file's messages by its path.
    pub fn build_project(&self, tests: bool) -> Result<codegen::TestBuild, ProjectErrors> {
        self.build_project_with(tests, false)
    }

    /// The most linear memory a module built from here on may have, in pages of 64 KB: what
    /// its buffers may hold between them. A code-mode host sets it from its budget, as
    /// JavaScript's own limits on a worker don't count it.
    pub fn limit_memory(&mut self, pages: u32) {
        self.memory_pages = Some(pages);
    }

    /// The project's module, counting its steps (decision 0093).
    pub fn build_project_counting(&self) -> Result<Vec<u8>, ProjectErrors> {
        self.build_project_with(false, true).map(|(wasm, _)| wasm)
    }

    fn build_project_with(
        &self,
        tests: bool,
        steps: bool,
    ) -> Result<codegen::TestBuild, ProjectErrors> {
        self.build_project_but(tests, steps, &[])
    }

    /// The same, built whatever errors of the codes in `but` it has.
    fn build_project_but(
        &self,
        tests: bool,
        steps: bool,
        but: &[&str],
    ) -> Result<codegen::TestBuild, ProjectErrors> {
        let layout = self.layout.as_ref().expect("a project");
        let mut st = self.project.lock().unwrap();
        self.refresh(&mut st);
        let built: Vec<usize> = (0..layout.members.len())
            .filter(|&i| tests || layout.members[i].role != Role::Test)
            .collect();
        let mut errors: ProjectErrors = Vec::new();
        let mut analyses = Vec::new();
        let consts = self.consts(&mut st);
        for &i in &built {
            let analysis = self.member_analysis(&mut st, i);
            let kept = self.kept_between(&mut st, i, &analysis);
            let seen = st.seen[i].as_ref().expect("refreshed");
            let mut diags = seen.parsed.diags.clone();
            crate::check::habits::settle(&mut diags, &analysis.doubts);
            diags.extend(analysis.diags.iter().cloned());
            diags.extend(kept);
            diags.extend(consts.diags.iter().filter(|d| d.span.file() == i).cloned());
            // A module runs by being handed over, so a build that a check would refuse for a
            // package's JavaScript is the package's JavaScript run (decision 0146).
            if layout.members[i].package != 0 {
                let path = &layout.members[i].path;
                diags.extend(self.unlisted_modules(path, &seen.parsed.file));
            }
            let stops = |d: &Diagnostic| d.is_error() && !but.contains(&d.code);
            if diags.iter().any(stops) {
                let local = diags.into_iter().map(Self::local).collect();
                errors.push((layout.members[i].path.clone(), listed(local).to_vec()));
            }
            analyses.push(analysis);
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        self.counters.builds.fetch_add(1, Ordering::Relaxed);
        // Declarations from every file; statements only from the entry file and, for the
        // tests, from the test files (their top-level `let`s).
        let mut decls = Vec::new();
        let mut types = crate::check::Types::default();
        for (&i, analysis) in built.iter().zip(&analyses) {
            let seen = st.seen[i].as_ref().expect("refreshed");
            let runs = layout.members[i].role != Role::Source;
            decls.extend(
                seen.renamed
                    .decls
                    .iter()
                    .filter(|d| runs || matches!(d, TopDecl::Item(_)))
                    .cloned(),
            );
            types.absorb(&analysis.types);
        }
        if analyses.is_empty() {
            return Err(Vec::new());
        }
        // The standard library's namespaces the project opens are compiled with it, their
        // bodies' types from their own check (decision 0077).
        let opened = crate::check::std_ns::opened(st.seen.iter().flatten().map(|s| &s.parsed.file));
        for ns in &opened {
            decls.extend(crate::check::std_ns::parsed(ns).decls.iter().cloned());
            types.absorb(&crate::check::std_ns::analysis(ns).types);
        }
        // The declarations as they now stand. A file's kept check has them as they were
        // when it was made, and what another file keeps `private` may have changed since
        // without that file being checked again.
        let collected = self.collected(&mut st);
        let syms = &collected.syms;
        let tools = crate::check::tool::records(decls.iter());
        decls.extend(tools);
        let file = File { decls };
        // Each file's text, for the module's table of lines.
        let sources: Vec<crate::diag::SourceFile> = layout
            .members
            .iter()
            .zip(&st.seen)
            .map(|(member, seen)| {
                let text = seen.as_ref().map_or("", |s| &*s.text);
                crate::diag::SourceFile::new(member.path.clone(), text)
            })
            .collect();
        let whole = codegen::Whole {
            file: &file,
            types: &types,
            syms,
            kept: analyses.iter().map(|a| &a.state).collect(),
            names: &st.names,
            entry: layout.members.iter().position(|m| m.role == Role::Entry),
            root: &layout.root,
            consts: &consts.values,
            sources: &sources,
            package: layout.package.as_ref(),
            log: &layout.log,
            database: layout.database.as_ref(),
            steps,
            memory_pages: self.memory_pages,
        };
        codegen::compile_project(&whole, tests).map_err(|diags| {
            // What the code generator says, sorted to the files it is about.
            let mut by_file: Vec<(String, Vec<Diagnostic>)> = Vec::new();
            for d in diags {
                // The compiler's own fault is about no file.
                let path = match d.code {
                    "C0399" => String::new(),
                    _ => layout
                        .members
                        .get(d.span.file())
                        .map_or_else(String::new, |m| m.path.clone()),
                };
                let d = Self::local(d);
                match by_file.iter_mut().find(|(p, _)| *p == path) {
                    Some((_, list)) => list.push(d),
                    None => by_file.push((path, vec![d])),
                }
            }
            by_file
        })
    }

    /// The files the database knows, in no particular order.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// A file's current text.
    pub fn text(&self, path: &str) -> Arc<str> {
        self.text_and_results(path).0
    }

    /// The syntax tree and syntax errors. A project's file is parsed with its own range of
    /// offsets, so its spans aren't those of its text: `Span::local` gives those.
    pub fn parse(&self, path: &str) -> Arc<Parsed> {
        if let Some(i) = self.member(path) {
            let mut st = self.project.lock().unwrap();
            self.refresh(&mut st);
            return st.seen[i].as_ref().expect("refreshed").parsed.clone();
        }
        let (text, r) = self.text_and_results(path);
        self.parse_of(&text, &r)
    }

    /// What the checker learned: type errors, declarations and every expression's type.
    pub fn analysis(&self, path: &str) -> Arc<Analysis> {
        if let Some(i) = self.member(path) {
            let mut st = self.project.lock().unwrap();
            return self.member_analysis(&mut st, i);
        }
        let (text, r) = self.text_and_results(path);
        self.analysis_of(&text, &r)
    }

    /// Syntax and type diagnostics together, in source order. `cairn check` reports these and
    /// what [`Database::unbuildable`] adds.
    pub fn diagnostics(&self, path: &str) -> Arc<[Diagnostic]> {
        if let Some(i) = self.member(path) {
            let mut st = self.project.lock().unwrap();
            let analysis = self.member_analysis(&mut st, i);
            let kept = self.kept_between(&mut st, i, &analysis);
            let consts = self.consts(&mut st);
            let parsed = st.seen[i].as_ref().expect("refreshed").parsed.clone();
            let mut diags = parsed.diags.clone();
            crate::check::habits::settle(&mut diags, &analysis.doubts);
            diags.extend(analysis.diags.iter().cloned());
            diags.extend(kept);
            diags.extend(self.unlisted_modules(path, &parsed.file));
            diags.extend(consts.diags.iter().filter(|d| d.span.file() == i).cloned());
            drop(st);
            // Outside the compiler a place is a place in the file's own text.
            let mut diags: Vec<Diagnostic> = diags.into_iter().map(Self::local).collect();
            diags.extend(self.project_deprecations(path));
            return listed(diags);
        }
        let (text, r) = self.text_and_results(path);
        self.diagnostics_of(&text, &r)
    }

    /// What `cairn build` and `cairn test` would refuse in files that have no errors
    /// (decision 0106), by path: "no errors" means that it builds, so whoever says it asks
    /// here first. Only the files in `paths` are answered for, and one with an error isn't
    /// built, nor is a project that has one anywhere.
    pub fn unbuildable(&self, paths: &[String]) -> BTreeMap<String, Vec<Diagnostic>> {
        let mut out: BTreeMap<String, Vec<Diagnostic>> = BTreeMap::new();
        let mut add = |path: &str, diags: &[Diagnostic]| {
            let list = out.entry(path.to_string()).or_default();
            for d in diags.iter().filter(|d| d.is_error()) {
                if !list.iter().any(|l| l.code == d.code && l.span == d.span) {
                    list.push(d.clone());
                }
            }
        };
        let clean = |path: &str| !self.diagnostics(path).iter().any(Diagnostic::is_error);
        let mut project = false;
        for path in paths.iter().filter(|p| clean(p)) {
            if self.member(path).is_some() {
                project = true;
                continue;
            }
            if let Err(diags) = self.build(path) {
                add(path, &diags);
            }
            let (text, r) = self.text_and_results(path);
            if has_tests(&self.parse_of(&text, &r).file) {
                if let Err(diags) = self.build_tests(path) {
                    add(path, &diags);
                }
            }
        }
        let every: Vec<String> = match &self.layout {
            Some(l) if project => l.members.iter().map(|m| m.path.clone()).collect(),
            _ => Vec::new(),
        };
        if project {
            // The program is built without the test files, so an error in one of those is
            // no reason not to: only what goes into a build has to be clean.
            let tested = every.iter().any(|p| has_tests(&self.parse(p).file));
            let program: Vec<&String> = self
                .layout
                .iter()
                .flat_map(|l| l.members.iter())
                .filter(|m| m.role != Role::Test)
                .map(|m| &m.path)
                .collect();
            for tests in [false, true] {
                let ready = match tests {
                    true => tested && every.iter().all(|p| clean(p)),
                    false => program.iter().all(|p| clean(p)),
                };
                if !ready {
                    continue;
                }
                for (path, diags) in self.build_project(tests).err().unwrap_or_default() {
                    // The compiler's own fault is about no file, and is said all the same.
                    let path = if path.is_empty() { &paths[0] } else { &path };
                    if paths.contains(path) {
                        add(path, &diags);
                    }
                }
            }
        }
        out.retain(|_, list| !list.is_empty());
        for list in out.values_mut() {
            list.sort_by_key(|d| d.span.start);
        }
        out
    }

    /// What stops a build in the files of the project's packages, by path. A package's
    /// warnings are for whoever keeps it.
    pub fn broken_packages(&self) -> Vec<(String, Vec<Diagnostic>)> {
        let theirs = self.layout.iter().flat_map(|l| &l.members);
        let theirs = theirs.filter(|m| m.package != 0).map(|m| m.path.clone());
        let theirs: Vec<String> = theirs.collect();
        if theirs.is_empty() {
            return Vec::new();
        }
        let mut refused = self.unbuildable(&theirs);
        let broken = theirs.into_iter().map(|path| {
            let mut diags = self.diagnostics(&path).to_vec();
            diags.retain(Diagnostic::is_error);
            diags.extend(refused.remove(&path).into_iter().flatten());
            (path, diags)
        });
        broken.filter(|(_, diags)| !diags.is_empty()).collect()
    }

    /// The file's declarations as text (`cairn check --emit outline`).
    pub fn outline(&self, path: &str) -> Arc<str> {
        let (text, r) = self.text_and_results(path);
        r.outline
            .get_or_init(|| Arc::from(outline(&self.parse_of(&text, &r).file)))
            .clone()
    }

    /// The names the file declares at its top level (`cairn check --emit names`).
    pub fn top_level_names(&self, path: &str) -> Vec<(&'static str, String)> {
        let (text, r) = self.text_and_results(path);
        top_level_names(&self.parse_of(&text, &r).file)
    }

    /// The WebAssembly module, built only when the file has no errors.
    pub fn build(&self, path: &str) -> Build {
        let (text, r) = self.text_and_results(path);
        r.build
            .get_or_init(|| {
                let diags = self.diagnostics_of(&text, &r);
                if diags.iter().any(Diagnostic::is_error) {
                    return Err(diags);
                }
                self.counters.builds.fetch_add(1, Ordering::Relaxed);
                let parsed = self.parse_of(&text, &r);
                let analysis = self.analysis_of(&text, &r);
                let source = crate::diag::SourceFile::new(path, &*text);
                codegen::compile_from(&parsed.file, &analysis, &source)
                    .map(Arc::from)
                    .map_err(Arc::from)
            })
            .clone()
    }

    /// The module for a file that counts its steps (decision 0093). Not cached: a host
    /// that runs code mode builds each program once.
    pub fn build_counting(&self, path: &str) -> Build {
        let (text, r) = self.text_and_results(path);
        let diags = self.diagnostics_of(&text, &r);
        if diags.iter().any(Diagnostic::is_error) {
            return Err(diags);
        }
        let parsed = self.parse_of(&text, &r);
        let analysis = self.analysis_of(&text, &r);
        let source = crate::diag::SourceFile::new(path, &*text);
        codegen::compile_counting(&parsed.file, &analysis, &source)
            .map(Arc::from)
            .map_err(Arc::from)
    }

    /// The module `cairn test` runs, and the tests in it. Not cached: it's built once.
    pub fn build_tests(&self, path: &str) -> Result<codegen::TestBuild, Arc<[Diagnostic]>> {
        let (text, r) = self.text_and_results(path);
        let diags = self.diagnostics_of(&text, &r);
        if diags.iter().any(Diagnostic::is_error) {
            return Err(diags);
        }
        let parsed = self.parse_of(&text, &r);
        let analysis = self.analysis_of(&text, &r);
        let source = crate::diag::SourceFile::new(path, &*text);
        codegen::compile_tests(&parsed.file, &analysis, Some(&source)).map_err(Arc::from)
    }

    /// How many times each query has run since the database was made.
    pub fn stats(&self) -> Stats {
        Stats {
            parses: self.counters.parses.load(Ordering::Relaxed),
            checks: self.counters.checks.load(Ordering::Relaxed),
            builds: self.counters.builds.load(Ordering::Relaxed),
            collections: self.counters.collections.load(Ordering::Relaxed),
        }
    }

    fn text_and_results(&self, path: &str) -> (Arc<str>, Arc<Results>) {
        let text = self
            .files
            .get(path)
            .unwrap_or_else(|| panic!("`{path}` isn't in the database; call `set_file` first"));
        (text.clone(), self.results[text].clone())
    }

    fn parse_of(&self, text: &str, r: &Results) -> Arc<Parsed> {
        r.parsed
            .get_or_init(|| {
                self.counters.parses.fetch_add(1, Ordering::Relaxed);
                let (file, diags) = parse_file(text);
                Arc::new(Parsed { file, diags })
            })
            .clone()
    }

    fn analysis_of(&self, text: &str, r: &Results) -> Arc<Analysis> {
        r.analysis
            .get_or_init(|| {
                let parsed = self.parse_of(text, r);
                self.counters.checks.fetch_add(1, Ordering::Relaxed);
                Arc::new(analyze(&parsed.file, text))
            })
            .clone()
    }

    fn diagnostics_of(&self, text: &str, r: &Results) -> Arc<[Diagnostic]> {
        r.diagnostics
            .get_or_init(|| {
                let mut diags = self.parse_of(text, r).diags.clone();
                let analysis = self.analysis_of(text, r);
                crate::check::habits::settle(&mut diags, &analysis.doubts);
                diags.extend(analysis.diags.iter().cloned());
                if may_mark(text) {
                    let parsed = self.parse_of(text, r);
                    let analysis = self.analysis_of(text, r);
                    let ide = crate::ide::Ide::new(text, &parsed.file, &analysis);
                    let (marked, problems) = crate::deprecated::marked(&parsed.file, text, &[]);
                    diags.extend(problems);
                    let inside: Vec<crate::diag::Span> = marked.iter().map(|m| m.span).collect();
                    let symbols = ide.symbols();
                    for m in &marked {
                        // A parameter's uses are the arguments passed to it (decision 0072).
                        let uses = match &m.param {
                            Some((k, name)) => crate::deprecated::param_uses(
                                &parsed.file,
                                &ide.references(m.owner_span.start, false),
                                *k,
                                name,
                            ),
                            None => ide.references(m.name_span.start, false),
                        };
                        // The replacement is declared here; anything else by its name shadows it.
                        let shadowed = m.replacement.as_ref().is_some_and(|r| {
                            declared_named(&symbols, &analysis.locals.defs, r) > 1
                        });
                        diags.extend(crate::deprecated::warnings(m, &uses, &inside, shadowed));
                    }
                }
                listed(diags)
            })
            .clone()
    }

    /// Decision 0055 in a project: what is wrong with how `path` marks a declaration
    /// `[Deprecated]`, and each of its uses of one marked anywhere in the project. Found as
    /// `references` finds them, so it runs after the checks, with places local to `path`.
    /// C0276 for each `extern` in `file` that names a JavaScript module the project's
    /// `cairn.toml` doesn't list (decision 0063): a new JavaScript dependency is a line in a
    /// reviewed file before it is a call.
    ///
    /// In a package's file, what its own `cairn.toml` lists, and the program's line for the
    /// package has to allow the module too (decision 0146).
    fn unlisted_modules(&self, path: &str, file: &crate::syntax::ast::File) -> Vec<Diagnostic> {
        use crate::syntax::ast::{ItemKind, TopDecl};
        let Some(layout) = self.layout.as_ref() else {
            return Vec::new();
        };
        let member = layout.members.iter().find(|m| m.path == path);
        let package = member.map_or(0, |m| m.package);
        if let Some(of) = package.checked_sub(1).and_then(|k| layout.packages.get(k)) {
            return packages_modules(layout, package, of, file);
        }
        let Some(listed) = layout.modules.as_ref() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for d in &file.decls {
            let TopDecl::Item(item) = d else { continue };
            // A binding's module, or the module an `extern class` takes its constructor
            // from (decision 0085), which its members are found through.
            let (name, m) = match &item.kind {
                ItemKind::Extern(f) => {
                    let Some(x) = crate::check::externs::read(&item.attrs, f, &mut Vec::new())
                    else {
                        continue;
                    };
                    (&f.name, x.module)
                }
                ItemKind::Class(c) if c.is_extern => (
                    &c.name,
                    crate::check::externs::read_host(&item.attrs, &mut Vec::new()).module,
                ),
                _ => continue,
            };
            let Some(m) = m else { continue };
            // A server's tools, which a code-mode runner hands over (decision 0093): no file
            // or package is behind them, so there is nothing to list.
            if listed.iter().any(|(n, _)| *n == m) || crate::tools::is_tools_module(&m) {
                continue;
            }
            let at = item
                .attrs
                .iter()
                .find(|a| a.path.to_string() == "Js")
                .map_or(name.span, |a| a.span);
            out.push(
                Diagnostic::error(
                    "C0276",
                    format!("`{}` binds the JavaScript module `{m}`, which `cairn.toml` doesn't list", name.name.rsplit('.').next().unwrap_or(&name.name)),
                    at,
                )
                .with_label("not in `[modules]`")
                .with_note(match m.starts_with("node:") {
                    true => crate::manifest::hand_over(&m, true, ""),
                    false => format!(
                        "a project's JavaScript comes only from what its manifest lists, under `[modules]` in `cairn.toml`: `\"{m}\" = \"./path/to/{m}.mjs\"` for a file in the project, or `\"{m}\" = {{ npm = \"{m}\", version = \"...\", integrity = \"sha512-...\" }}` for a package, as `package-lock.json` has them"
                    ),
                }),
            );
        }
        out
    }

    fn project_deprecations(&self, path: &str) -> Vec<Diagnostic> {
        let Some(layout) = self.layout() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut inside: Vec<crate::diag::Span> = Vec::new();
        // Each marked declaration: its file, itself, and the file its replacement is in.
        let mut marked_in: Vec<(String, crate::deprecated::Marked, Option<String>)> = Vec::new();
        for m in &layout.members {
            let text = self.text(&m.path);
            if !may_mark(&text) {
                continue;
            }
            let file = crate::syntax::parse_file(&text).0;
            // What `use:` may name: the namespace's other files.
            let beside_paths: Vec<&str> = layout
                .members
                .iter()
                .filter(|o| {
                    o.path != m.path
                        && o.namespace == m.namespace
                        && o.role != crate::project::Role::Test
                })
                .map(|o| o.path.as_str())
                .collect();
            let beside: Vec<crate::syntax::ast::File> = beside_paths
                .iter()
                .map(|p| crate::syntax::parse_file(&self.text(p)).0)
                .collect();
            let beside: Vec<&crate::syntax::ast::File> = beside.iter().collect();
            let (marked, problems) = crate::deprecated::marked(&file, &text, &beside);
            if m.path == path {
                out.extend(problems);
                inside.extend(marked.iter().map(|d| d.span));
            }
            marked_in.extend(marked.into_iter().map(|d| {
                let there = d.replacement_in.map(|k| match k {
                    0 => m.path.clone(),
                    k => beside_paths[k - 1].to_string(),
                });
                (m.path.clone(), d, there)
            }));
        }
        if marked_in.is_empty() {
            return out;
        }
        let view = self.view(path);
        let symbols = view.ide().symbols();
        // The file being checked, for the calls that pass a marked parameter.
        let here = crate::syntax::parse_file(&self.text(path)).0;
        for (declared, m, there) in &marked_in {
            let refs = |at: u32| -> Vec<crate::diag::Span> {
                self.references(declared, at, false)
                    .into_iter()
                    .filter(|p| p.path == path)
                    .map(|p| p.span)
                    .collect()
            };
            let uses = match &m.param {
                Some((k, name)) => {
                    crate::deprecated::param_uses(&here, &refs(m.owner_span.start), *k, name)
                }
                None => refs(m.name_span.start),
            };
            // The use's file may declare something else by the replacement's name.
            let shadowed = m.replacement.as_ref().is_some_and(|r| {
                let expected = usize::from(there.as_deref() == Some(path));
                declared_named(&symbols, &view.analysis.locals.defs, r) > expected
            });
            out.extend(crate::deprecated::warnings(m, &uses, &inside, shadowed));
        }
        out
    }

    /// A text a file no longer has: keep its results among the recent ones, unless another
    /// file still has it.
    fn retire(&mut self, text: Arc<str>) {
        if self.files.values().any(|t| Arc::ptr_eq(t, &text)) {
            return;
        }
        self.recent.retain(|t| !Arc::ptr_eq(t, &text));
        self.recent.push_back(text);
        while self.recent.len() > RECENT {
            if let Some(old) = self.recent.pop_front() {
                self.results.remove(&old);
            }
        }
    }
}

/// A file's messages as they are reported: in source order, and no more than
/// `MAX_DIAGNOSTICS` of them.
/// How many declarations a file makes by `name`: functions, types and their members at any
/// depth, and locals, parameters and bindings.
fn declared_named(
    symbols: &[crate::ide::Symbol],
    locals: &[crate::check::LocalDef],
    name: &str,
) -> usize {
    fn count(symbols: &[crate::ide::Symbol], name: &str) -> usize {
        symbols
            .iter()
            .map(|s| usize::from(s.name == name && s.kind != "variable") + count(&s.children, name))
            .sum()
    }
    count(symbols, name) + locals.iter().filter(|d| d.name == name).count()
}

fn has_tests(file: &File) -> bool {
    file.decls
        .iter()
        .any(|d| matches!(d, TopDecl::Item(i) if matches!(i.kind, ItemKind::Test(_) | ItemKind::Eval(_))))
}

/// Whether a file's text may mark a declaration `[Deprecated]`, or write C#'s `[Obsolete]`:
/// a file that can't is spared the work.
fn may_mark(text: &str) -> bool {
    text.contains("eprecated") || text.contains("Obsolete")
}

fn listed(mut diags: Vec<Diagnostic>) -> Arc<[Diagnostic]> {
    // Stable, so a syntax error stays before a type error at the same place.
    diags.sort_by_key(|d| d.span.start);
    // Past this many, the rest say nothing new, and each one costs the reader
    // (and whatever prints it) as much as the first.
    if diags.len() > MAX_DIAGNOSTICS {
        let rest = diags.split_off(MAX_DIAGNOSTICS);
        let errors = rest.iter().filter(|d| d.is_error()).count();
        let warnings = rest.len() - errors;
        let count = |n: usize, what: &str| match n {
            1 => format!("1 more {what}"),
            n => format!("{n} more {what}s"),
        };
        let message = match (errors, warnings) {
            (e, 0) => count(e, "error"),
            (0, w) => count(w, "warning"),
            (e, w) => format!("{} and {}", count(e, "error"), count(w, "warning")),
        };
        let message = format!("{message} in this file not shown");
        let last = if errors > 0 {
            Diagnostic::error("C0120", message, rest[0].span)
        } else {
            Diagnostic::warning("C0120", message, rest[0].span)
        };
        diags.push(last.with_label("the next one is here").with_note(format!(
            "only the first {MAX_DIAGNOSTICS} are listed; fix some and check again"
        )));
    }
    Arc::from(diags)
}

// ------------------------------------------------------- the tools, across a project

/// A place in one of the database's files: its path, and a span of its own text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub path: String,
    pub span: crate::diag::Span,
}

/// A file as the editor queries read it (`ide.rs`): its text, its tree, and its check with
/// names as the file writes them and places in its own text. For a project's file that
/// is `check::view`'s local view; for a program of one file it is the check itself.
#[derive(Clone)]
pub struct FileView {
    pub text: Arc<str>,
    pub file: Arc<File>,
    pub analysis: Arc<Analysis>,
}

impl FileView {
    pub fn ide(&self) -> crate::ide::Ide<'_> {
        crate::ide::Ide::new(&self.text, &self.file, &self.analysis)
    }
}

use crate::ide::Target;

/// The edits to one file: its path, and each span of its text with what replaces it.
pub type FileEdits = (String, Vec<(crate::diag::Span, String)>);

impl Database {
    /// Is `path` a file of the database's project?
    pub fn in_project(&self, path: &str) -> bool {
        self.member(path).is_some()
    }

    /// The paths of the project's files, in the layout's order.
    pub fn project_paths(&self) -> Vec<String> {
        self.layout
            .iter()
            .flat_map(|l| l.members.iter().map(|m| m.path.clone()))
            .collect()
    }

    /// The file as the editor queries read it.
    pub fn view(&self, path: &str) -> FileView {
        let Some(i) = self.member(path) else {
            let parsed = self.parse(path);
            return FileView {
                text: self.text(path),
                file: Arc::new(parsed.file.clone()),
                analysis: self.analysis(path),
            };
        };
        let mut st = self.project.lock().unwrap();
        let analysis = self.member_analysis(&mut st, i);
        if let Some((at, kept)) = st.views.get(&i) {
            if *at == st.generation {
                return kept.clone();
            }
        }
        let short = st.names.short_names(i);
        let local = crate::check::view::Local {
            file: i,
            short: &short,
        };
        let text = st.seen[i].as_ref().expect("refreshed").text.clone();
        // Parsed again from the start of its own text: the tree the checker used has
        // full names and the project's offsets.
        let file = crate::syntax::parse_file(&text).0;
        let view = FileView {
            analysis: Arc::new(local.analysis(&analysis)),
            file: Arc::new(file),
            text,
        };
        let generation = st.generation;
        st.views.insert(i, (generation, view.clone()));
        view
    }

    /// `target`, named as file `i` writes it, with every name in full. `None` for a
    /// local, which is its file's own.
    fn full_target(&self, i: usize, target: &Target) -> Option<Target> {
        let st = self.project.lock().unwrap();
        let at = crate::diag::Span::at(file_base(i));
        let full = |n: &String| st.names.full(n, at).to_string();
        Some(match target {
            Target::Local(_) => return None,
            Target::Func(n) => Target::Func(full(n)),
            Target::Type(n) => Target::Type(full(n)),
            Target::Member(o, m) => Target::Member(full(o), m.clone()),
            Target::Case(o, c) => Target::Case(full(o), c.clone()),
        })
    }

    /// A target with every name in full, as file `j` writes it.
    fn local_target(&self, j: usize, target: &Target) -> Target {
        let short = self.project.lock().unwrap().names.short_names(j);
        let name = |n: &String| short.get(n).cloned().unwrap_or_else(|| n.clone());
        match target {
            Target::Local(s) => Target::Local(*s),
            Target::Func(n) => Target::Func(name(n)),
            Target::Type(n) => Target::Type(name(n)),
            Target::Member(o, m) => Target::Member(name(o), m.clone()),
            Target::Case(o, c) => Target::Case(name(o), c.clone()),
        }
    }

    /// Every place the project writes a name that means what the name at `offset` of
    /// `path` means, and the place it is declared. For a file that is no project's, or a
    /// local, that is the file's own answer.
    fn everywhere(&self, path: &str, offset: u32) -> Option<(Target, Vec<Place>, Option<Place>)> {
        let view = self.view(path);
        let ide = view.ide();
        let target = ide.target_at(offset)?;
        let own = |spans: Vec<crate::diag::Span>| -> Vec<Place> {
            spans
                .into_iter()
                .map(|span| Place {
                    path: path.to_string(),
                    span,
                })
                .collect()
        };
        let full = self.member(path).and_then(|i| self.full_target(i, &target));
        let Some(full) = full else {
            let declared = ide.declaration_of(&target).map(|span| Place {
                path: path.to_string(),
                span,
            });
            return Some((target.clone(), own(ide.uses_of(&target)), declared));
        };
        // The word to look for before a file is read as a tree.
        let word = match &full {
            Target::Func(n) | Target::Type(n) => crate::project::short(n).to_string(),
            Target::Member(_, m) | Target::Case(_, m) => m.clone(),
            Target::Local(_) => String::new(),
        };
        let mut places = Vec::new();
        let mut declared = None;
        for (j, other) in self.project_paths().iter().enumerate() {
            if !self.text(other).contains(word.as_str()) {
                continue;
            }
            let v = self.view(other);
            let ide = v.ide();
            let local = self.local_target(j, &full);
            if declared.is_none() {
                declared = ide.declaration_of(&local).map(|span| Place {
                    path: other.clone(),
                    span,
                });
            }
            places.extend(ide.uses_of(&local).into_iter().map(|span| Place {
                path: other.clone(),
                span,
            }));
        }
        Some((target, places, declared))
    }

    /// What hovering at `offset` of `path` shows. A name declared in another file of the
    /// project shows that declaration and its doc comment. A declaration that rests on
    /// unfinished code says so (decision 0074, J-3).
    pub fn hover(&self, path: &str, offset: u32) -> Option<crate::ide::Hover> {
        let mut hover = self.hover_of(path, offset)?;
        let holes = self.unfinished_at(path, offset);
        if !holes.is_empty() {
            let note = format!("Unfinished: rests on `todo()` in {}.", holes.join(", "));
            hover.doc = Some(match hover.doc.take() {
                Some(doc) => format!("{doc}\n\n{note}"),
                None => note,
            });
        }
        Some(hover)
    }

    /// The files a question about `path` covers, and which of them are tests: its project's,
    /// or the file alone.
    pub fn covered(&self, path: &str) -> (Vec<String>, Vec<String>) {
        match self.layout().filter(|_| self.in_project(path)) {
            Some(layout) => (
                layout.members.iter().map(|m| m.path.clone()).collect(),
                layout
                    .members
                    .iter()
                    .filter(|m| m.role == Role::Test)
                    .map(|m| m.path.clone())
                    .collect(),
            ),
            None => (vec![path.to_string()], Vec::new()),
        }
    }

    /// The holes the declaration of the name at `offset` rests on, itself or through what it
    /// calls, each as `Price (shop.crn:6)`. Nothing, at no cost, where nothing is unfinished.
    pub fn unfinished_at(&self, path: &str, offset: u32) -> Vec<String> {
        let (files, tests) = self.covered(path);
        let resting = crate::reach::unfinished(self, &files, &tests);
        if resting.is_empty() {
            return Vec::new();
        }
        let declared = if self.in_project(path) {
            self.definition(path, offset)
                .map(|p| (p.path, p.span.start))
        } else {
            self.view(path)
                .ide()
                .definition(offset)
                .map(|s| (path.to_string(), s.start))
        };
        declared
            .and_then(|key| resting.get(&key).map(|(_, places)| places.clone()))
            .unwrap_or_default()
    }

    /// `hover` without the note on unfinished code: for a caller that asks about many names
    /// at once, since the note is worked out from the whole project each time.
    pub fn hover_of(&self, path: &str, offset: u32) -> Option<crate::ide::Hover> {
        let view = self.view(path);
        let ide = view.ide();
        let elsewhere = ide
            .target_at(offset)
            .filter(|t| !matches!(t, Target::Local(_)) && ide.declaration_of(t).is_none());
        if let Some(target) = elsewhere {
            let declared = self.everywhere(path, offset).and_then(|e| e.2);
            if let Some(decl) = declared {
                let there = self.view(&decl.path);
                let its = there.ide();
                let described = its
                    .target_at(decl.span.start)
                    .and_then(|t| its.describe_target(&t));
                let span = ide
                    .uses_of(&target)
                    .into_iter()
                    .find(|s| s.start <= offset && offset <= s.end);
                if let (Some((code, doc)), Some(span)) = (described, span) {
                    return Some(crate::ide::Hover { span, code, doc });
                }
            }
        }
        ide.hover(offset)
    }

    /// Where the name at `offset` of `path` is declared, in whichever file.
    pub fn definition(&self, path: &str, offset: u32) -> Option<Place> {
        self.everywhere(path, offset)?.2
    }

    /// Everywhere the name at `offset` of `path` is written, in every file of the
    /// project. The declaration is among them only if `with_declaration`.
    pub fn references(&self, path: &str, offset: u32, with_declaration: bool) -> Vec<Place> {
        let Some((_, mut places, declared)) = self.everywhere(path, offset) else {
            return Vec::new();
        };
        if !with_declaration {
            places.retain(|p| Some(p) != declared.as_ref());
        }
        places
    }

    /// The edits, file by file, that rename the name at `offset` of `path` everywhere in
    /// the project, or why it can't be done. A rename is handed back only if the
    /// renamed project has no error the project didn't have, and the new name is found
    /// in exactly the places the old one was.
    pub fn rename(
        &self,
        path: &str,
        offset: u32,
        new_name: &str,
    ) -> Result<Vec<FileEdits>, String> {
        let Some(layout) = self.layout.as_ref().filter(|_| self.in_project(path)) else {
            let view = self.view(path);
            let edits = view.ide().rename(offset, new_name)?;
            return Ok(match edits.is_empty() {
                true => Vec::new(),
                false => vec![(path.to_string(), edits)],
            });
        };
        let view = self.view(path);
        let (target, old) = view.ide().rename_rules(offset, new_name)?;
        // A name this file can only write in full is renamed by its last part.
        let old = match target {
            Target::Local(_) => old,
            _ => crate::project::short(&old).to_string(),
        };
        if old == new_name {
            return Ok(Vec::new());
        }
        let (_, places, declared) = self
            .everywhere(path, offset)
            .ok_or("there is nothing here that can be renamed")?;
        let Some(declared) = declared else {
            return Err("this is declared outside the project, so it can't be renamed".into());
        };
        // The edits by file, in order. Each has to replace the old name and nothing
        // else: a name written in full (`Acme.Orders.Find`) isn't one this can rewrite.
        let mut by_file: Vec<FileEdits> = Vec::new();
        for p in places {
            let text = self.text(&p.path);
            if text.get(p.span.start as usize..p.span.end as usize) != Some(old.as_str()) {
                return Err(format!(
                    "`{old}` is written in a way a rename can't follow in {}: rename it there by hand first",
                    p.path
                ));
            }
            if layout.is_a_packages(&p.path) {
                return Err(format!(
                    "`{old}` is in a package this project uses too, in {}, and a rename changes only the project's own files",
                    p.path
                ));
            }
            match by_file.iter_mut().find(|(f, _)| *f == p.path) {
                Some((_, edits)) => edits.push((p.span, new_name.to_string())),
                None => by_file.push((p.path, vec![(p.span, new_name.to_string())])),
            }
        }
        for (_, edits) in &mut by_file {
            edits.sort_by_key(|(s, _)| s.start);
            edits.dedup();
        }
        // Do it, on a copy of the project, and look.
        let errors =
            |db: &Database, f: &str| db.diagnostics(f).iter().filter(|d| d.is_error()).count();
        let mut after = Database::new();
        after.set_project(layout.clone());
        // Where each renamed name will be, in the renamed text of its file.
        let mut moved: Vec<(String, u32)> = Vec::new();
        let mut declared_at: Option<(String, u32)> = None;
        for member in &layout.members {
            let text = self.text(&member.path);
            if crate::syntax::parse_file(&text)
                .1
                .iter()
                .any(|d| d.is_error())
            {
                return Err(format!(
                    "fix the syntax errors in {} first: a rename could miss names in code that doesn't parse",
                    member.path
                ));
            }
            let mut renamed = String::with_capacity(text.len());
            let mut last = 0;
            for (span, new) in by_file
                .iter()
                .filter(|(f, _)| *f == member.path)
                .flat_map(|(_, e)| e)
            {
                renamed.push_str(&text[last..span.start as usize]);
                moved.push((member.path.clone(), renamed.len() as u32));
                if member.path == declared.path && *span == declared.span {
                    declared_at = moved.last().cloned();
                }
                renamed.push_str(new);
                last = span.end as usize;
            }
            renamed.push_str(&text[last..]);
            after.set_file(&member.path, renamed);
        }
        for member in &layout.members {
            if errors(&after, &member.path) > errors(self, &member.path) {
                let why = after
                    .diagnostics(&member.path)
                    .iter()
                    .find(|d| d.is_error())
                    .map(|d| d.message.clone())
                    .unwrap_or_default();
                return Err(format!(
                    "renaming it to `{new_name}` would break {}: {why}",
                    member.path
                ));
            }
        }
        // Asked from the declaration, the renamed project has to find the new name in
        // exactly the places that were edited: one more, one fewer or one elsewhere means
        // some name now means something else (a local of that name was in the way).
        let mut found: Vec<(String, u32)> = declared_at
            .map(|(f, at)| after.references(&f, at, true))
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.path, p.span.start))
            .collect();
        found.sort();
        moved.sort();
        if found != moved {
            return Err(format!(
                "renaming it to `{new_name}` would change what some name means: `{new_name}` is already something else here"
            ));
        }
        Ok(by_file)
    }
}

/// The bindings in `file`, one of the package `of`'s, that name JavaScript which the program
/// doesn't allow it (decision 0146). One of the host's globals declares `Ffi` (C0273), which
/// whoever calls it is told of.
fn packages_modules(
    layout: &crate::project::Layout,
    package: usize,
    of: &crate::project::Package,
    file: &crate::syntax::ast::File,
) -> Vec<Diagnostic> {
    use crate::check::externs;
    use crate::syntax::ast::{ItemKind, TopDecl};
    let line = of.line_of(0);
    let mut out = Vec::new();
    for d in &file.decls {
        let TopDecl::Item(item) = d else { continue };
        let (name, module) = match &item.kind {
            ItemKind::Extern(f) => match externs::read(&item.attrs, f, &mut Vec::new()) {
                Some(x) => (&f.name, x.module),
                None => continue,
            },
            ItemKind::Class(c) if c.is_extern => {
                let x = externs::read_host(&item.attrs, &mut Vec::new());
                (&c.name, x.module)
            }
            _ => continue,
        };
        let Some(m) = module else { continue };
        let short = crate::project::short(&name.name);
        let at = item.attrs.iter().find(|a| a.path.to_string() == "Js");
        let at = at.map_or(name.span, |a| a.span);
        let Some((_, from)) = of.modules.iter().find(|(n, _)| *n == m) else {
            out.push(
                Diagnostic::error("C0276", format!("`{short}` binds the JavaScript module `{m}`, which the `cairn.toml` of the package `{}` doesn't list", of.name), at)
                    .with_label("not in its `[modules]`"),
            );
            continue;
        };
        let from = from.specifier();
        if line.is_some_and(|l| l.modules.iter().any(|m| m == from)) {
            if layout.module_in(package, &m).is_none() {
                out.push(
                    Diagnostic::error("C0276", format!("`{short}` binds the npm package `{from}`, which the program's `cairn.toml` doesn't list"), at)
                        .with_label("not in the program's `[modules]`")
                        .with_note(format!("npm installs one `{from}` for the whole program, so the program says which: `\"{from}\" = {{ npm = \"{from}\", version = \"...\", integrity = \"sha512-...\" }}` under `[modules]`, as its `package-lock.json` has them")),
                );
            }
            continue;
        }
        let place = match line {
            Some(l) => format!("to its line in {}", l.shown),
            None => "to a line for it in the program's own `cairn.toml`".to_string(),
        };
        out.push(
            Diagnostic::error("C0329", format!("`{short}` binds the JavaScript in `{from}`, and nothing allows the package `{}` that", of.name), at)
                .with_label("JavaScript that isn't allowed")
                .with_note(format!("JavaScript can do whatever it likes, so the program allows a package's by its name. If you trust this, add `modules = [\"{from}\"]` {place}")),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = "int Twice(int x) => x * 2;\nConsole.Print(Twice(21));\n";
    const BAD: &str = "let x: int = \"a\";\n";

    #[test]
    fn asking_twice_runs_each_query_once() {
        let mut db = Database::new();
        db.set_file("a.crn", OK);
        assert!(db.diagnostics("a.crn").is_empty());
        assert!(db.build("a.crn").is_ok());
        db.diagnostics("a.crn");
        assert!(db.build("a.crn").is_ok());
        db.outline("a.crn");
        assert_eq!(
            db.stats(),
            Stats {
                parses: 1,
                checks: 1,
                builds: 1,
                collections: 0
            }
        );
    }

    #[test]
    fn setting_the_same_text_keeps_results() {
        let mut db = Database::new();
        assert!(db.set_file("a.crn", OK));
        db.diagnostics("a.crn");
        assert!(!db.set_file("a.crn", OK));
        db.diagnostics("a.crn");
        assert_eq!(db.stats().checks, 1);
    }

    #[test]
    fn a_change_recomputes_and_undo_reuses() {
        let mut db = Database::new();
        db.set_file("a.crn", OK);
        assert!(db.diagnostics("a.crn").is_empty());
        assert!(db.set_file("a.crn", BAD));
        assert_eq!(db.diagnostics("a.crn")[0].code, "C0204");
        assert!(db.build("a.crn").is_err());
        db.set_file("a.crn", OK);
        assert!(db.diagnostics("a.crn").is_empty());
        let s = db.stats();
        assert_eq!((s.parses, s.checks), (2, 2), "{s:?}");
        // The failed build never ran code generation.
        assert_eq!(s.builds, 0);
    }

    #[test]
    fn files_with_the_same_text_share_results() {
        let mut db = Database::new();
        db.set_file("a.crn", OK);
        db.set_file("dir/b.crn", OK);
        db.diagnostics("a.crn");
        db.diagnostics("dir/b.crn");
        assert_eq!(db.stats().checks, 1);
        // Changing one leaves the other's results alone.
        db.set_file("a.crn", BAD);
        db.diagnostics("dir/b.crn");
        assert_eq!(db.stats().checks, 1);
    }

    #[test]
    fn old_texts_are_dropped_after_a_while() {
        let mut db = Database::new();
        for i in 0..(RECENT + 5) {
            db.set_file("a.crn", format!("let x = {i};\n"));
            db.diagnostics("a.crn");
        }
        assert_eq!(db.results.len(), RECENT + 1);
        // The oldest is gone, so going back to it checks again.
        let before = db.stats().checks;
        db.set_file("a.crn", "let x = 0;\n");
        db.diagnostics("a.crn");
        assert_eq!(db.stats().checks, before + 1);
        // A recent one is still there.
        db.set_file("a.crn", format!("let x = {};\n", RECENT + 3));
        db.diagnostics("a.crn");
        assert_eq!(db.stats().checks, before + 1);
    }

    #[test]
    fn removing_a_file_keeps_its_results_for_a_while() {
        let mut db = Database::new();
        db.set_file("a.crn", OK);
        db.diagnostics("a.crn");
        db.remove_file("a.crn");
        assert_eq!(db.paths().count(), 0);
        db.set_file("b.crn", OK);
        db.diagnostics("b.crn");
        assert_eq!(db.stats().checks, 1);
    }

    #[test]
    fn code_generation_errors_come_back_from_build() {
        let mut db = Database::new();
        // The standard library's `Duration` is checked now and compiled in a later phase.
        db.set_file("a.crn", "let xs = Schema.Of(4);\nConsole.Print(1);\n");
        assert!(db.diagnostics("a.crn").iter().all(|d| !d.is_error()));
        let errs = db.build("a.crn").unwrap_err();
        assert_eq!(errs[0].code, "C0301");
        db.build("a.crn").unwrap_err();
        assert_eq!(db.stats().builds, 1);
    }

    use crate::project::{Member, Role};

    #[test]
    fn an_error_in_a_test_doesnt_hide_what_the_program_cant_build() {
        let db = project(&[
            (
                "src/main.crn",
                "P",
                Role::Entry,
                "let xs = Schema.Of(4);\nConsole.Print(1);\n",
            ),
            ("tests/a.crn", "P", Role::Test, "let n: int = \"no\";\n"),
        ]);
        let main = "src/main.crn".to_string();
        assert!(db.diagnostics(&main).iter().all(|d| !d.is_error()));
        let found = db.unbuildable(&[main.clone(), "tests/a.crn".into()]);
        assert_eq!(found.keys().collect::<Vec<_>>(), [&main]);
        assert_eq!(found[&main][0].code, "C0301");
    }

    /// A project of the files given as (path, namespace, role, text).
    fn project(files: &[(&str, &str, Role, &str)]) -> Database {
        let mut db = Database::new();
        db.set_project(Layout {
            modules: None,
            models: None,
            database: None,
            package: None,
            log: Default::default(),
            root: files[0].1.split('.').next().unwrap_or("").to_string(),
            members: files
                .iter()
                .map(|(path, namespace, role, _)| Member {
                    path: path.to_string(),
                    namespace: namespace.to_string(),
                    role: *role,
                    package: 0,
                })
                .collect(),
            packages: Vec::new(),
        });
        for (path, _, _, text) in files {
            db.set_file(path, *text);
        }
        db
    }

    /// What `cairn check` would say of a file: each message's code, line and text.
    fn said(db: &Database, path: &str) -> Vec<String> {
        let source = crate::diag::SourceFile::new(path, &*db.text(path));
        db.diagnostics(path)
            .iter()
            .map(|d| {
                format!(
                    "{} {}:{} {}",
                    d.code,
                    source.line_col(d.span.start).0,
                    source.line_col(d.span.start).1,
                    d.message
                )
            })
            .collect()
    }

    const MONEY: &str = "record Money(int Cents) {\n    public Money Plus(Money other) => Money(Cents + other.Cents);\n}\n";
    const LOOKUP: &str = "using Acme;\n\nrecord Order(string Id, Money Total);\n\nOrder? Find(string id) {\n    if (id == \"\") {\n        return None;\n    }\n    return Some(Order(id, Money(500)));\n}\n";
    const TOTAL: &str = "using Acme;\n\nMoney Sum(List<Order> orders) {\n    var sum = Money(0);\n    foreach (o in orders) {\n        sum = sum.Plus(o.Total);\n    }\n    return sum;\n}\n";
    const MAIN: &str = "using Acme.Orders;\n\nlet order = Find(\"A-17\") ?? Order(\"none\", Money(0));\nConsole.Print(Sum([order]).Cents);\n";

    fn acme() -> Database {
        project(&[
            ("src/main.crn", "Acme", Role::Entry, MAIN),
            ("src/money.crn", "Acme", Role::Source, MONEY),
            ("src/orders/lookup.crn", "Acme.Orders", Role::Source, LOOKUP),
            ("src/orders/total.crn", "Acme.Orders", Role::Source, TOTAL),
        ])
    }

    #[test]
    fn the_files_of_a_project_see_each_other() {
        let db = acme();
        for path in [
            "src/main.crn",
            "src/money.crn",
            "src/orders/lookup.crn",
            "src/orders/total.crn",
        ] {
            assert_eq!(said(&db, path), Vec::<String>::new(), "{path}");
        }
    }

    #[test]
    fn a_name_needs_its_namespace_opened() {
        // Without `using Acme;`, a file in `Acme.Orders` doesn't see its parent's `Money`.
        let mut db = acme();
        db.set_file("src/orders/total.crn", TOTAL.replace("using Acme;\n", ""));
        let errors = said(&db, "src/orders/total.crn");
        assert!(
            errors
                .iter()
                .any(|e| e.starts_with("C0201 2:1 unknown type `Money`")),
            "{errors:?}"
        );
        // Its full name always works.
        db.set_file(
            "src/orders/total.crn",
            TOTAL
                .replace("using Acme;\n", "")
                .replace("Money Sum", "Acme.Money Sum")
                .replace("= Money(0)", "= Find(\"x\").Unwrap().Total"),
        );
        assert_eq!(said(&db, "src/orders/total.crn"), Vec::<String>::new());
        // A place is a place in the file's own text, whichever file of the project it is.
        db.set_file(
            "src/orders/total.crn",
            TOTAL.replace("return sum;", "return 1;"),
        );
        assert_eq!(
            said(&db, "src/orders/total.crn"),
            ["C0204 8:12 expected `Money`, found `int`"]
        );
    }

    #[test]
    fn two_namespaces_can_each_have_the_name() {
        let db = project(&[
            (
                "src/main.crn",
                "Acme",
                Role::Entry,
                "using Acme.Orders;\nusing Acme.Billing;\n\nlet a: Acme.Orders.Line = Acme.Orders.Line(1);\nlet b: Line = a;\nConsole.Print(Count());\n",
            ),
            (
                "src/orders/line.crn",
                "Acme.Orders",
                Role::Source,
                "record Line(int Quantity);\n",
            ),
            (
                "src/billing/line.crn",
                "Acme.Billing",
                Role::Source,
                "record Line(string Text);\nint Count() => 2;\n",
            ),
        ]);
        // Each file sees its own `Line`, and they are two types.
        assert_eq!(said(&db, "src/orders/line.crn"), Vec::<String>::new());
        assert_eq!(said(&db, "src/billing/line.crn"), Vec::<String>::new());
        // A file that opens both has to say which, and is offered each.
        let errors = said(&db, "src/main.crn");
        assert_eq!(
            errors,
            ["C0239 5:8 `Line` could be `Acme.Billing.Line` or `Acme.Orders.Line`"]
        );
        let fixes: Vec<String> = db.diagnostics("src/main.crn")[0]
            .fixes
            .iter()
            .map(|f| f.edits[0].replacement.clone())
            .collect();
        assert_eq!(fixes, ["Acme.Billing.Line", "Acme.Orders.Line"]);
    }

    #[test]
    fn a_using_names_a_namespace_the_project_has() {
        let db = project(&[
            (
                "src/main.crn",
                "Acme",
                Role::Entry,
                "using Acme.Ordrs;\nusing Std.Json;\nConsole.Print(1);\n",
            ),
            (
                "src/orders/a.crn",
                "Acme.Orders",
                Role::Source,
                "int One() => 1;\n",
            ),
        ]);
        assert_eq!(
            said(&db, "src/main.crn"),
            ["C0240 1:1 this project has no namespace `Acme.Ordrs`"]
        );
    }

    #[test]
    fn nothing_sees_the_entry_file_or_a_test_file() {
        let db = project(&[
            (
                "src/main.crn",
                "Acme",
                Role::Entry,
                "int Helper() => 1;\nConsole.Print(Helper() + Shared());\n",
            ),
            (
                "src/shared.crn",
                "Acme",
                Role::Source,
                "int Shared() => 2;\nint Uses() => Helper();\n",
            ),
            (
                "tests/shared.crn",
                "Acme",
                Role::Test,
                "int Fixture() => Shared();\ntest \"shared\" {\n    Assert.Equal(2, Fixture());\n}\n",
            ),
        ]);
        assert_eq!(said(&db, "src/main.crn"), Vec::<String>::new());
        assert_eq!(said(&db, "tests/shared.crn"), Vec::<String>::new());
        assert_eq!(
            said(&db, "src/shared.crn"),
            ["C0245 2:15 `Helper` is declared in src/main.crn, the entry file, and no other file sees the entry file"]
        );
    }

    #[test]
    fn private_is_kept_to_its_file_and_changing_it_checks_no_other_file() {
        let files = [
            (
                "src/a.crn",
                "Acme",
                Role::Source,
                "private int Twice(int n) => n * 2;\nint Find() => Twice(4);\nclass Tally {\n    private int total = 0;\n    int Get() => total;\n}\n",
            ),
            (
                "src/b.crn",
                "Acme",
                Role::Source,
                "private int Twice(int n) => n + n;\nint Second(Tally t) => Twice(1) + Find() + t.Get();\n",
            ),
            (
                "src/c.crn",
                "Acme",
                Role::Source,
                "int Third(Tally t) => t.total;\n",
            ),
        ];
        let mut db = project(&files);
        assert_eq!(said(&db, "src/a.crn"), Vec::<String>::new());
        assert_eq!(said(&db, "src/b.crn"), Vec::<String>::new());
        assert_eq!(
            said(&db, "src/c.crn"),
            ["C0246 1:25 `Tally.total` is private to src/a.crn"]
        );
        // A private declaration's signature is no part of what its file offers: changing
        // it checks that file again and no other.
        let before = db.stats().checks;
        db.set_file(
            "src/a.crn",
            "private long Twice(long n) => n * 2L;\nint Find() => 8;\nclass Tally {\n    private long total = 0L;\n    int Get() => 0;\n}\n",
        );
        for (path, ..) in &files {
            db.diagnostics(path);
        }
        assert_eq!(db.stats().checks, before + 1);
    }

    #[test]
    fn a_constants_value_is_no_part_of_what_its_file_offers() {
        let files = [
            (
                "src/a.crn",
                "Acme",
                Role::Source,
                "let Max = 3;\nlet Twice: int = Max * 2;\n",
            ),
            (
                "src/b.crn",
                "Acme",
                Role::Source,
                "int Use() => Twice + Max;\n",
            ),
        ];
        let mut db = project(&files);
        for (path, ..) in &files {
            assert_eq!(said(&db, path), Vec::<String>::new(), "{path}");
        }
        // Another value, of the same type: the file is checked again, and no other.
        let before = db.stats().checks;
        db.set_file("src/a.crn", "let Max = 4;\nlet Twice: int = Max * 2 + 1;\n");
        for (path, ..) in &files {
            assert_eq!(said(&db, path), Vec::<String>::new(), "{path}");
        }
        assert_eq!(db.stats().checks, before + 1);
        // Another type is another interface: the file that uses it is checked again.
        db.set_file("src/a.crn", "let Max = 4L;\nlet Twice: int = 9;\n");
        assert_eq!(said(&db, "src/a.crn"), Vec::<String>::new());
        assert_eq!(
            said(&db, "src/b.crn"),
            ["C0204 1:14 can't apply `+` to `int` and `long`"]
        );
    }

    #[test]
    fn a_constant_is_worked_out_from_the_others_as_they_now_are() {
        // What is wrong with a value is said in the file that declares the constant, and
        // it follows the other files' values without that file being checked again.
        let files = [
            (
                "src/a.crn",
                "Acme",
                Role::Source,
                "let Big: int = Half * 2;\nlet Round: int = Acme.Lap + 1;\npublic int Uses() => Big + Round;\n",
            ),
            (
                "src/b.crn",
                "Acme",
                Role::Source,
                "let Half = 2000000000;\nlet Lap: int = Round - 1;\n",
            ),
        ];
        let mut db = project(&files);
        assert_eq!(
            said(&db, "src/a.crn"),
            [
                "C0244 1:16 the constant `Big` doesn't fit in `int`",
                "C0243 2:5 the constant `Round` depends on itself",
            ]
        );
        assert_eq!(
            said(&db, "src/b.crn"),
            ["C0243 2:5 the constant `Lap` depends on itself"]
        );
        assert!(db.build_project(false).is_err());
        let before = db.stats().checks;
        db.set_file("src/b.crn", "let Half = 20;\nlet Lap = 7;\n");
        for (path, ..) in &files {
            assert_eq!(said(&db, path), Vec::<String>::new(), "{path}");
        }
        assert_eq!(db.stats().checks, before + 1);
        // A build writes the values in: another value, another module.
        let first = db.build_project(false).expect("builds").0;
        db.set_file("src/b.crn", "let Half = 21;\nlet Lap = 7;\n");
        let second = db.build_project(false).expect("builds").0;
        db.set_file("src/b.crn", "let Half = 20;\nlet Lap = 7;\n");
        let third = db.build_project(false).expect("builds").0;
        assert_ne!(first, second);
        assert_eq!(first, third);
    }

    #[test]
    fn only_a_source_files_lets_are_constants() {
        // The entry file's `let`s and a test file's are their own globals: they may be
        // computed, and nothing else sees them.
        let db = project(&[
            (
                "src/main.crn",
                "Acme",
                Role::Entry,
                "let started = Count() + Max;\nvar seen = 0;\nseen += started;\n",
            ),
            (
                "src/a.crn",
                "Acme",
                Role::Source,
                "let Max = 3;\nint Count() => Max;\nint Peek() => started;\n",
            ),
            (
                "tests/a.crn",
                "Acme",
                Role::Test,
                "let made = Count();\nvar tries = 0;\ntest \"t\" { Assert.Equal(made + tries, Max); }\n",
            ),
        ]);
        assert_eq!(said(&db, "src/main.crn"), Vec::<String>::new());
        assert_eq!(said(&db, "tests/a.crn"), Vec::<String>::new());
        assert_eq!(
            said(&db, "src/a.crn"),
            ["C0245 3:15 `started` is declared in src/main.crn, the entry file, and no other file sees the entry file"]
        );
    }

    #[test]
    fn a_signature_names_only_types_as_visible_as_itself() {
        let files = [
            (
                "src/a.crn",
                "Acme",
                Role::Source,
                "public record Order(int Cents);\n",
            ),
            (
                "src/b.crn",
                "Acme",
                Role::Source,
                "public Order Find() => Order(1);\nOrder Again() => Find();\n",
            ),
        ];
        let mut db = project(&files);
        assert_eq!(said(&db, "src/b.crn"), Vec::<String>::new());
        // How far a type is seen is part of what its file offers: the file that uses it
        // is checked again, and told.
        db.set_file("src/a.crn", "record Order(int Cents);\n");
        assert_eq!(
            said(&db, "src/b.crn"),
            ["C0247 1:8 `Find` names `Order`, which fewer can see"]
        );
        db.set_file("src/a.crn", "private record Order(int Cents);\n");
        assert_eq!(
            said(&db, "src/b.crn")[..2],
            [
                "C0246 1:8 `Order` is private to src/a.crn",
                "C0246 1:24 `Order` is private to src/a.crn",
            ]
        );
    }

    #[test]
    fn a_function_and_a_type_of_one_namespace_cannot_share_a_name() {
        let db = project(&[
            ("src/a.crn", "Acme", Role::Source, "record Find(int X);\n"),
            ("src/b.crn", "Acme", Role::Source, "int Find() => 1;\n"),
        ]);
        assert_eq!(said(&db, "src/a.crn"), Vec::<String>::new());
        assert_eq!(
            said(&db, "src/b.crn"),
            ["C0211 1:5 `Find` is declared twice"]
        );
    }

    #[test]
    fn a_projects_module_says_which_file_and_line_each_place_is_in() {
        let db = project(&[
            (
                "src/main.crn",
                "Acme",
                Role::Entry,
                "using Acme.Orders;\nConsole.Print(Total());\n",
            ),
            (
                "src/orders/total.crn",
                "Acme.Orders",
                Role::Source,
                "int Total() {\n    return 1;\n}\n",
            ),
        ]);
        let (wasm, _) = db.build_project(false).expect("builds");
        let lines = codegen::lines::read(&wasm).expect("a table of lines");
        let mut files = lines.files.clone();
        files.sort();
        assert_eq!(files, ["src/main.crn", "src/orders/total.crn"]);
        let total = lines
            .files
            .iter()
            .position(|f| f == "src/orders/total.crn")
            .unwrap() as u32;
        assert!(
            lines.entries.iter().any(|e| e.1 == total && e.2 == 2),
            "{lines:?}"
        );
    }

    #[test]
    fn a_name_in_a_namespace_not_opened_comes_with_its_using() {
        let db = project(&[
            (
                "src/a.crn",
                "Acme",
                Role::Source,
                "record Money(long Cents);\n",
            ),
            (
                "src/billing/b.crn",
                "Acme.Billing",
                Role::Source,
                "record Fee(int X);\n",
            ),
            (
                "src/orders/c.crn",
                "Acme.Orders",
                Role::Source,
                "using Acme.Billing;\n\nMoney Price(Fee f) => Money(0L);\n",
            ),
        ]);
        let diags = db.diagnostics("src/orders/c.crn");
        assert_eq!(diags.len(), 2, "{diags:?}");
        for d in diags.iter() {
            let fix = &d.fixes[0];
            assert_eq!(fix.message, "add `using Acme;`");
            // After the file's last `using`, at its place in the file's own text.
            assert_eq!(fix.edits[0].span.start, 19);
            assert_eq!(fix.edits[0].replacement, "\nusing Acme;");
        }
    }

    /// A project that uses most of what one file can offer another.
    const SAMPLE: [(&str, &str, Role, &str); 5] = [
        (
            "src/main.crn",
            "Acme",
            Role::Entry,
            "using Acme.Shapes;\n\nlet unit = Sq(1.0);\nvar seen = 0;\n\nint Count() => seen;\n\nConsole.Print(Describe(unit));\nConsole.Print(Box<int>(Limit).Get());\nConsole.Print(Pair<int, string>(1, \"a\").First);\n",
        ),
        (
            "src/limits.crn",
            "Acme",
            Role::Source,
            "public let Limit: int = Base * 2;\nlet Base = 21;\nprivate let Hidden = 3;\n\npublic record Box<T>(T Value) {\n    public T Get() => Value;\n}\n\nrecord Pair<A, B>(A First, B Second);\n\nprivate int Twice(int n) => n * Hidden;\n\ncapability Tracker.Search : Tool;\ncapability Tracker.Label : Tool;\n",
        ),
        (
            "src/shapes/shape.crn",
            "Acme.Shapes",
            Role::Source,
            "using Acme;\n\npublic interface Shape {\n    double Area();\n    string Name(string how = \"a very big\") => how;\n}\n\npublic enum Kind { Round(double R), Flat }\n\npublic opaque record Tag(string Text) {\n    public static Tag Of(string t) => Tag(t);\n    public string Label => Text;\n}\n\npublic class Counter {\n    private int n = 0;\n    public int Next() {\n        n += 1;\n        return n;\n    }\n}\n",
        ),
        (
            "src/shapes/sq.crn",
            "Acme.Shapes",
            Role::Source,
            "using Acme;\n\npublic record Sq(double Side) : Shape {\n    public double Area() => Side * Side;\n    public string Name(string how = \"a very big\") => how;\n}\n\nextend Sq {\n    public double Twice() => Area() * 2.0;\n}\n\npublic string Describe(Shape s, int times = 1) => $\"{s.Name()} {s.Area()} {times}\";\n\nint Size(Kind k) => match (k) {\n    Kind.Round(r) => int(r),\n    Kind.Flat => 0,\n};\n\nint Boxed() => Box<int>(Limit).Get() + Pair<int, int>(1, 2).Second;\n\nstring Label(Tag t) => Tag.Of(\"x\").Label + t.Label;\n\ninterface Finder {\n    int Find() uses Tracker.Search;\n}\n\nint Look(Finder f) uses Tracker.Search => f.Find();\n\nint Both(Finder f) uses Tracker => Look(f);\n\nint All(Finder f) uses Tool => Both(f);\n",
        ),
        (
            "tests/shapes/sq.crn",
            "Acme.Shapes",
            Role::Test,
            "using Acme;\n\nlet c = Counter();\n\ntest \"area\" {\n    Assert.Equal(Sq(2.0).Area(), 4.0);\n    Assert.Equal(c.Next(), 1);\n}\n",
        ),
    ];

    /// Every edit that deletes one line, or one word, of one file of `SAMPLE`: what a kept
    /// check says of every file has to be what a fresh check says. A part of a declaration
    /// that another file's check reads and the interface leaves out fails here.
    #[test]
    fn a_kept_check_says_what_a_fresh_one_would_after_any_small_edit() {
        let mut kept = project(&SAMPLE);
        for (path, ..) in &SAMPLE {
            assert_eq!(said(&kept, path), Vec::<String>::new(), "{path}");
        }
        let mut tried = 0;
        for (i, (path, _, _, text)) in SAMPLE.iter().enumerate() {
            let lines: Vec<&str> = text.lines().collect();
            let mut edits: Vec<String> = Vec::new();
            for n in 0..lines.len() {
                let mut l = lines.clone();
                l.remove(n);
                edits.push(l.join("\n") + "\n");
                let words: Vec<&str> = lines[n].split(' ').collect();
                for w in 0..words.len() {
                    if words[w].trim().is_empty() {
                        continue;
                    }
                    let mut ws = words.clone();
                    ws.remove(w);
                    let mut all: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
                    all[n] = ws.join(" ");
                    edits.push(all.join("\n") + "\n");
                }
            }
            for edited in edits {
                kept.set_file(path, edited.as_str());
                let mut files = SAMPLE;
                files[i].3 = edited.as_str();
                let fresh = project(&files);
                for (other, ..) in &SAMPLE {
                    assert_eq!(
                        said(&kept, other),
                        said(&fresh, other),
                        "{other}, after this edit to {path}:\n{edited}"
                    );
                }
                tried += 1;
                kept.set_file(path, *text);
                // The kept checks of the original are checked again, or kept, now.
                for (other, ..) in &SAMPLE {
                    assert_eq!(said(&kept, other), Vec::<String>::new(), "{other}");
                }
            }
        }
        assert!(tried > 200, "{tried}");
    }

    #[test]
    fn a_global_added_to_the_entry_file_is_out_of_reach_at_once() {
        let mut db = project(&[
            ("src/main.crn", "Acme", Role::Entry, "Console.Print(1);\n"),
            (
                "src/a.crn",
                "Acme",
                Role::Source,
                "int Peek() => started;\n",
            ),
        ]);
        assert_eq!(
            said(&db, "src/a.crn"),
            ["C0202 1:15 unknown name `started`"]
        );
        db.set_file(
            "src/main.crn",
            "let started = 1;\nConsole.Print(started);\n",
        );
        assert_eq!(
            said(&db, "src/a.crn"),
            ["C0245 1:15 `started` is declared in src/main.crn, the entry file, and no other file sees the entry file"]
        );
    }

    #[test]
    fn a_projects_declarations_are_collected_once_an_edit() {
        let mut files: Vec<(String, String)> = (0..40)
            .map(|i| (format!("src/f{i}.crn"), format!("int F{i}() => {i};\n")))
            .collect();
        files.push(("src/main.crn".into(), "Console.Print(F0());\n".into()));
        let layout: Vec<(&str, &str, Role, &str)> = files
            .iter()
            .map(|(p, t)| {
                let role = if p == "src/main.crn" {
                    Role::Entry
                } else {
                    Role::Source
                };
                (p.as_str(), "Acme", role, t.as_str())
            })
            .collect();
        let mut db = project(&layout);
        for (path, _) in &files {
            assert_eq!(said(&db, path), Vec::<String>::new(), "{path}");
        }
        assert!(db.build_project(false).is_ok());
        assert_eq!(db.stats().collections, 1);
        // A signature changes: every file is checked again, from one collection.
        db.set_file("src/f3.crn", "long F3() => 3L;\n");
        for (path, _) in &files {
            said(&db, path);
        }
        assert_eq!(db.stats().collections, 2);
        assert_eq!(db.stats().checks, 2 * files.len());
    }

    /// Three files in two namespaces that all use `Find`, `Order` and `Order.Id`.
    fn three() -> Database {
        project(&[
            (
                "src/main.crn",
                "Acme",
                Role::Entry,
                "using Acme.Orders;\n\nlet o: Order = Find(\"a\");\nConsole.Print(o.Id);\n",
            ),
            (
                "src/orders/find.crn",
                "Acme.Orders",
                Role::Source,
                "public record Order(string Id);\n\n/// Looks one up.\npublic Order Find(string id) => Order(id);\n",
            ),
            (
                "src/orders/more.crn",
                "Acme.Orders",
                Role::Source,
                "public string Label(Order o) => Find(o.Id).Id;\n\nint Other() => 1;\n",
            ),
        ])
    }

    fn at(db: &Database, path: &str, word: &str) -> u32 {
        db.text(path)
            .find(word)
            .unwrap_or_else(|| panic!("{word} in {path}")) as u32
    }

    #[test]
    fn a_name_is_found_in_every_file_of_the_project() {
        let db = three();
        let from = at(&db, "src/main.crn", "Find");
        assert_eq!(
            db.definition("src/main.crn", from),
            Some(Place {
                path: "src/orders/find.crn".into(),
                span: crate::diag::Span::new(64, 68)
            })
        );
        let places = |p: Vec<Place>| -> Vec<String> {
            p.into_iter()
                .map(|p| format!("{}:{}", p.path, p.span.start))
                .collect()
        };
        assert_eq!(
            places(db.references("src/main.crn", from, true)),
            [
                "src/main.crn:35",
                "src/orders/find.crn:64",
                "src/orders/more.crn:32"
            ]
        );
        assert_eq!(db.references("src/main.crn", from, false).len(), 2);
        // A field, from a use in another namespace.
        let id = at(&db, "src/main.crn", "Id");
        assert_eq!(
            places(db.references("src/main.crn", id, true)),
            [
                "src/main.crn:62",
                "src/orders/find.crn:27",
                "src/orders/more.crn:39",
                "src/orders/more.crn:43"
            ]
        );
    }

    #[test]
    fn a_rename_changes_every_file_or_refuses() {
        let db = three();
        let from = at(&db, "src/orders/more.crn", "Find");
        let edits = db.rename("src/orders/more.crn", from, "Lookup").unwrap();
        let files: Vec<&str> = edits.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(
            files,
            ["src/main.crn", "src/orders/find.crn", "src/orders/more.crn"]
        );
        // Applied, the project still checks, and the new name is the old one's.
        let mut after = three();
        for (file, changes) in &edits {
            let mut text = db.text(file).to_string();
            for (span, new) in changes.iter().rev() {
                text.replace_range(span.start as usize..span.end as usize, new);
            }
            after.set_file(file, text);
        }
        for f in files {
            assert_eq!(said(&after, f), Vec::<String>::new(), "{f}");
        }
        assert!(after.text("src/main.crn").contains("Lookup(\"a\")"));
        // A type, with its uses in annotations.
        let order = at(&db, "src/main.crn", "Order =");
        let edits = db.rename("src/main.crn", order, "Purchase").unwrap();
        assert_eq!(edits.iter().map(|(_, e)| e.len()).sum::<usize>(), 5);
        // A name that is taken: refused, and nothing handed back.
        let why = db.rename("src/orders/more.crn", from, "Other").unwrap_err();
        assert!(
            why.contains("would break") || why.contains("already"),
            "{why}"
        );
        let why = db.rename("src/orders/more.crn", from, "match").unwrap_err();
        assert!(why.contains("a word the language uses"), "{why}");
        // A local is its file's own.
        let o = at(&db, "src/main.crn", "o:");
        let edits = db.rename("src/main.crn", o, "order").unwrap();
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].1.len(), 2);
    }

    #[test]
    fn a_rename_that_would_change_what_runs_is_refused() {
        // Renaming `Tag` to `f` gains no error, and the local `f` has as many uses as
        // there are edits: only comparing the places themselves tells them apart.
        let db = project(&[
            (
                "src/main.crn",
                "Acme",
                Role::Entry,
                "using Acme.Orders;\nlet f = (string s) => s + \"#\";\nConsole.Print(Tag(\"m\") + f(\"x\") + UseB());\n",
            ),
            ("src/orders/a.crn", "Acme.Orders", Role::Source, "public string Tag(string s) => s + \"!\";\n"),
            ("src/orders/b.crn", "Acme.Orders", Role::Source, "public string UseB() => Tag(\"b\");\n"),
        ]);
        let from = at(&db, "src/orders/a.crn", "Tag");
        let why = db.rename("src/orders/a.crn", from, "f").unwrap_err();
        assert!(why.contains("already something else"), "{why}");
        assert_eq!(
            db.rename("src/orders/a.crn", from, "Label").unwrap().len(),
            3
        );
    }

    #[test]
    fn a_name_written_in_full_is_found_and_renamed() {
        let db = project(&[
            (
                "src/orders/a.crn",
                "Acme.Orders",
                Role::Source,
                "public record Order(int Id);\npublic int Tag(int n) => n;\n",
            ),
            (
                "src/bill/c.crn",
                "Acme.Bill",
                Role::Source,
                "int Use() => Acme.Orders.Tag(1) + Acme.Orders.Order(2).Id;\n",
            ),
        ]);
        let tag = at(&db, "src/orders/a.crn", "Tag");
        assert_eq!(db.references("src/orders/a.crn", tag, true).len(), 2);
        let there = at(&db, "src/bill/c.crn", "Tag");
        assert_eq!(
            db.definition("src/bill/c.crn", there).map(|p| p.path),
            Some("src/orders/a.crn".to_string())
        );
        let edits = db.rename("src/bill/c.crn", there, "Mark").unwrap();
        assert_eq!(edits.len(), 2);
        let order = at(&db, "src/orders/a.crn", "Order");
        assert_eq!(db.references("src/orders/a.crn", order, true).len(), 2);
    }

    #[test]
    fn a_build_uses_private_declarations_as_they_now_are() {
        // `b.crn` is checked first and kept. `a.crn` then changes what it keeps private,
        // which checks `b.crn` again for nothing: the build must not use what `b.crn`'s
        // check remembers of `a.crn`.
        let mut db = project(&[
            (
                "src/b.crn",
                "Acme",
                Role::Source,
                "int Second() => Find() + 1;\n",
            ),
            (
                "src/a.crn",
                "Acme",
                Role::Source,
                "private int Twice(int n) => n * 2;\npublic int Find() => Twice(4);\n",
            ),
        ]);
        assert!(db.build_project(false).is_ok());
        db.set_file(
            "src/a.crn",
            "private int Twice(int n, int m) => n * m;\npublic int Find() => Twice(4, 2);\n",
        );
        let built = db.build_project(false);
        assert!(built.is_ok(), "{:?}", built.err());
    }

    #[test]
    fn a_name_declared_in_two_files_of_a_namespace_is_declared_twice() {
        let db = project(&[
            ("src/a.crn", "Acme", Role::Source, "int Same() => 1;\n"),
            ("src/b.crn", "Acme", Role::Source, "int Same() => 2;\n"),
        ]);
        assert_eq!(said(&db, "src/a.crn"), Vec::<String>::new());
        let errors = said(&db, "src/b.crn");
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].starts_with("C0211 1:5 "), "{errors:?}");
    }

    /// Milestone 1's test: editing a function's body checks no other file again.
    #[test]
    fn editing_a_body_checks_no_other_file_again() {
        let mut db = acme();
        let paths = [
            "src/main.crn",
            "src/money.crn",
            "src/orders/lookup.crn",
            "src/orders/total.crn",
        ];
        for path in paths {
            db.diagnostics(path);
        }
        assert_eq!(db.stats().checks, 4);
        // A body changes: only that file is checked again.
        db.set_file(
            "src/orders/lookup.crn",
            LOOKUP.replace("Money(500)", "Money(900)"),
        );
        for path in paths {
            assert_eq!(said(&db, path), Vec::<String>::new(), "{path}");
        }
        assert_eq!(db.stats().checks, 5);
        // So does a comment, and a new test.
        db.set_file(
            "src/money.crn",
            format!("// what things cost\n{MONEY}test \"plus\" {{\n    Assert.Equal(Money(3), Money(1).Plus(Money(2)));\n}}\n"),
        );
        for path in paths {
            db.diagnostics(path);
        }
        assert_eq!(db.stats().checks, 6);
        // A signature changes: every file is checked against the new one, and the files
        // that used the old one say so.
        db.set_file(
            "src/orders/lookup.crn",
            LOOKUP
                .replace("Order? Find(string id)", "Order? Find(int id)")
                .replace("id == \"\"", "id == 0")
                .replace("Order(id,", "Order(\"x\","),
        );
        for path in paths {
            db.diagnostics(path);
        }
        assert_eq!(db.stats().checks, 10);
        assert_eq!(
            said(&db, "src/main.crn"),
            ["C0204 3:18 expected `int`, found `string`"]
        );
        // Asking again runs nothing.
        for path in paths {
            db.diagnostics(path);
        }
        assert_eq!(db.stats().checks, 10);
    }

    #[test]
    #[should_panic(expected = "isn't in the database")]
    fn asking_about_an_unknown_file_is_a_bug() {
        Database::new().diagnostics("nope.crn");
    }
}
