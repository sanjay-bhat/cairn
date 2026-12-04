//! The query database (Phase 1, milestone 4): the one way the CLI, and later the editor
//! and the playground, ask the compiler about files. See decision 0014.
//!
//! Inputs are file texts, set with [`Database::set_file`]. Everything else is a query
//! (`parse`, `analysis`, `diagnostics`, `outline`, `build`) computed the first time it's
//! asked for and kept until the text it came from changes.
//!
//! Results are stored by the file's **content**, not its path: two files with the same text
//! share them, and a file edited and then changed back (an editor's undo) gets its old
//! results back without recomputing. A Phase 1 file depends on nothing but its own text, so
//! its text is the whole key. When files start importing each other (Phase 2's modules),
//! a query's key becomes the inputs it read, and a file's interface becomes a query of its
//! own so an edit inside a function body doesn't re-check the files that import it.

use crate::check::{analyze, Analysis};
use crate::codegen;
use crate::diag::Diagnostic;
use crate::syntax::{ast::File, outline::outline, outline::top_level_names, parse_file};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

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
}

#[derive(Default)]
struct Counters {
    parses: AtomicUsize,
    checks: AtomicUsize,
    builds: AtomicUsize,
}

/// The compiler's memory of a set of files.
#[derive(Default)]
pub struct Database {
    /// Each file's current text, by path.
    files: HashMap<String, Arc<str>>,
    /// Results by text. Holds every current text, plus up to `RECENT` others.
    results: HashMap<Arc<str>, Arc<Results>>,
    /// Texts no file has any more, most recent last.
    recent: VecDeque<Arc<str>>,
    counters: Counters,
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

    /// The files the database knows, in no particular order.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// A file's current text.
    pub fn text(&self, path: &str) -> Arc<str> {
        self.text_and_results(path).0
    }

    /// The syntax tree and syntax errors.
    pub fn parse(&self, path: &str) -> Arc<Parsed> {
        let (text, r) = self.text_and_results(path);
        self.parse_of(&text, &r)
    }

    /// What the checker learned: type errors, declarations and every expression's type.
    pub fn analysis(&self, path: &str) -> Arc<Analysis> {
        let (text, r) = self.text_and_results(path);
        self.analysis_of(&text, &r)
    }

    /// Syntax and type diagnostics together, in source order: what `cairn check` reports.
    pub fn diagnostics(&self, path: &str) -> Arc<[Diagnostic]> {
        let (text, r) = self.text_and_results(path);
        self.diagnostics_of(&text, &r)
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
                diags.extend(self.analysis_of(text, r).diags.iter().cloned());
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
            })
            .clone()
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
                builds: 1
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
        db.set_file(
            "a.crn",
            "let xs = Duration.Seconds(4);\nConsole.Print(1);\n",
        );
        assert!(db.diagnostics("a.crn").iter().all(|d| !d.is_error()));
        let errs = db.build("a.crn").unwrap_err();
        assert_eq!(errs[0].code, "C0301");
        db.build("a.crn").unwrap_err();
        assert_eq!(db.stats().builds, 1);
    }

    #[test]
    #[should_panic(expected = "isn't in the database")]
    fn asking_about_an_unknown_file_is_a_bug() {
        Database::new().diagnostics("nope.crn");
    }
}
