//! The compiler fuzzer (Phase 3, milestone 8; decision 0034).
//!
//! Every program in the repository is changed a little, at random, thousands of times:
//! names and operators swapped, lines dropped or doubled, a `todo()` put where a value
//! was, a function spliced in from another file. Most of what comes out is wrong, and
//! that is the point: each one is put to the compiler, which has promises to keep whatever
//! it is given.
//!
//! 1. It doesn't crash, and never reports an internal error (C0399).
//! 2. A program with no errors builds. The one exception is code that waits for a later
//!    phase, which says so (C0301); in a changed copy of a program that built, nothing
//!    waits for a later phase, so there any C0301 is a break of the promise.
//! 3. What it builds is valid WebAssembly, and its lines table reads back.
//! 4. Formatting a program a second time changes nothing, and formatting never changes
//!    what the checker says about it.
//! 5. The editor's questions (outline, hover, definition, references, completion) can be
//!    asked anywhere without a crash.
//! 6. What it builds does nothing the checker doesn't know of: every call is one the rule
//!    on state follows, and nothing is reached that a function doesn't declare (chapter 3).
//!
//! A program that breaks one is cut down to the lines that matter and printed with the
//! seed that made it, so it can be made again:
//!
//! ```text
//! CAIRN_FUZZ_SEED=7 CAIRN_FUZZ_COUNT=20000 cargo test --profile fuzz --test fuzz -- --nocapture
//! ```
//!
//! With no settings it runs a fixed, small set, so `cargo test` is the same every time.
//! CI also runs it with a seed of its own each time, to keep looking.

use cairn_compiler::codegen;
use cairn_compiler::db::Database;
use cairn_compiler::diag::Diagnostic;
use cairn_compiler::ide::Ide;
use cairn_compiler::syntax::format::format;
use cairn_compiler::syntax::lexer::{lex, TokenKind};
use cairn_compiler::syntax::parse_file;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Breaks of the promises that are known and written down, so the fuzzer can go on finding
/// new ones: a part of the message that tells it apart, and where it is recorded. Empty is
/// the aim. An entry here is a bug waiting, not an excuse.
const KNOWN: &[(&str, &str)] = &[
    // What milestone 6's `extern` crosses next (decision 0069): the first cut crosses
    // numbers, `bool`, `string` and `void`, and binds no `async` function or member.
    (
        "an `extern` whose types aren't yet ones that cross",
        "maps, enums with data, `Bytes` and functions crossing to JavaScript",
    ),
    (
        "an `extern` that binds a member",
        "`method:`, `get:` and `set:` on an `extern class`",
    ),
    // Valid Cairn that this phase doesn't compile yet. Each already says so plainly
    // (C0301); they are listed in docs/phase-3.md, "Known gaps after M8".
    (
        "a function declared inside a block",
        "nested functions aren't compiled yet",
    ),
    (
        "a declaration inside a block",
        "types declared inside a function aren't compiled yet",
    ),
    (
        "a `foreach` over an open-ended range",
        "`foreach (i in 0..)` isn't compiled yet",
    ),
    (
        "a method used as a value",
        "`Compose(f, Double)` with `Double` a method isn't compiled yet",
    ),
    (
        "assigning a tuple that isn't written out",
        "`(a, b) = pair;` isn't compiled yet",
    ),
    (
        "fields declared inside a record",
        "a record's own fields, beside its parameters, aren't compiled yet",
    ),
    (
        "a default value that isn't a literal",
        "only literal default values are compiled",
    ),
    (
        "a `let` without a value",
        "`let total: int;`, given its value later, isn't compiled yet",
    ),
    (
        "a generic call whose type arguments can't be worked out",
        "needs the type arguments written",
    ),
    (
        "calling this method through an interface value",
        "static and generic interface methods aren't compiled yet",
    ),
    (
        "a generic call that needs ever larger types",
        "polymorphic recursion isn't compiled",
    ),
    (
        "`?` that converts the error to another type",
        "`?` across error types waits for `From`",
    ),
    (
        "a generic function used as a value",
        "a generic function has no one type to be a value of",
    ),
    // A piece moved from a program that declared the type itself lands where the name
    // means the standard library's, which a later phase brings.
    (
        "this standard-library type",
        "a later phase's type, reached by moving code between programs",
    ),
];

/// Names from the standard library's later phases: modules and types with no signatures
/// yet (`check/ty.rs`, `STD_VALUES` and `STD_TYPES`).
const LATER: &[&str] = &[
    "Dataset", "Schema", "Score", "Std", "Task", "Display", "From", "Iterable", "JsValue",
    "Stream", "async", "await",
];

// ------------------------------------------------------------------------------ chance

/// Xorshift: small, fast, and the same on every machine for the same seed.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        // Spread the seed's bits, so seeds 1 and 2 don't start alike.
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03);
        for _ in 0..4 {
            r.next();
        }
        r
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0.max(1);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// A number from 0 up to, not including, `n` (0 when `n` is 0).
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        if items.is_empty() {
            None
        } else {
            Some(&items[self.below(items.len())])
        }
    }
}

// ------------------------------------------------------------------------------- seeds

struct Seed {
    name: String,
    text: String,
    /// The program as written checks and builds: a changed copy of it has no business
    /// waiting for a later phase.
    builds: bool,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|x| x == "crn") {
            out.push(path);
        }
    }
}

fn seeds() -> Vec<Seed> {
    let mut paths = Vec::new();
    for dir in [
        "examples",
        "tests/corpus/run",
        "tests/corpus/valid",
        "tests/corpus/errors",
        "bench",
        "site",
    ] {
        collect(&root().join(dir), &mut paths);
    }
    paths
        .into_iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(&path).ok()?;
            // The largest programs make the slowest and least telling copies.
            if text.len() > 12_000 {
                return None;
            }
            let name = path
                .strip_prefix(root())
                .unwrap_or(&path)
                .to_string_lossy()
                .into_owned();
            let mut db = Database::new();
            db.set_file("f.crn", text.as_str());
            let builds = db.build("f.crn").is_ok();
            Some(Seed { name, text, builds })
        })
        .collect()
}

// ---------------------------------------------------------------------------- changing

const OPERATORS: &[&str] = &[
    "+", "-", "*", "/", "%", "==", "!=", "<", ">", "<=", ">=", "&&", "||", "??",
];
const TYPES: &[&str] = &["int", "long", "double", "float", "bool", "string", "byte"];
const VALUES: &[&str] = &[
    "todo()",
    "todo(\"x\")",
    "panic(\"x\")",
    "0",
    "1",
    "-1",
    "2147483647",
    "0L",
    "1.5",
    "true",
    "false",
    "\"\"",
    "\"s\"",
    "None",
    "[]",
    "[:]",
    "()",
];

/// The kinds of token a change may trade for one another.
#[derive(Clone, Copy, PartialEq)]
enum Class {
    Name,
    Literal,
    Operator,
    Type,
    Other,
}

/// The tokens of `text` that can be changed: where each is, and what kind.
fn tokens(text: &str) -> Vec<(usize, usize, Class)> {
    let (tokens, _) = lex(text);
    tokens
        .iter()
        .filter(|t| t.span.end as usize <= text.len() && t.span.start < t.span.end)
        .map(|t| {
            let (start, end) = (t.span.start as usize, t.span.end as usize);
            let word = &text[start..end];
            let class = match &t.kind {
                _ if TYPES.contains(&word) => Class::Type,
                _ if OPERATORS.contains(&word) => Class::Operator,
                TokenKind::Ident(_) => Class::Name,
                TokenKind::Int { .. } | TokenKind::Float { .. } | TokenKind::Str { .. } => {
                    Class::Literal
                }
                _ => Class::Other,
            };
            (start, end, class)
        })
        .collect()
}

fn replace(text: &str, start: usize, end: usize, with: &str) -> String {
    format!("{}{}{}", &text[..start], with, &text[end..])
}

/// One of `text`'s top-level pieces: a run of lines from one that starts at the margin to
/// the next blank line. Roughly a declaration.
fn piece(rng: &mut Rng, text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let starts: Vec<usize> = (0..lines.len())
        .filter(|&i| {
            let l = lines[i];
            !l.is_empty() && !l.starts_with(' ') && !l.starts_with("//") && !l.starts_with('}')
        })
        .collect();
    let &start = rng.pick(&starts)?;
    let end = (start..lines.len())
        .find(|&i| lines[i].is_empty())
        .unwrap_or(lines.len());
    Some(lines[start..end].join("\n"))
}

/// `text` with one small change. `None` when the change picked has nothing to work on.
fn change(rng: &mut Rng, text: &str, others: &[&Seed]) -> Option<String> {
    let toks = tokens(text);
    let of = |class: Class| -> Vec<(usize, usize)> {
        toks.iter()
            .filter(|t| t.2 == class)
            .map(|t| (t.0, t.1))
            .collect()
    };
    let lines: Vec<&str> = text.lines().collect();
    match rng.below(14) {
        // A name, a literal or a type traded for another one from the same file.
        0..=2 => {
            let class = *rng.pick(&[Class::Name, Class::Name, Class::Literal, Class::Type])?;
            let all = of(class);
            let &(start, end) = rng.pick(&all)?;
            let &(from, to) = rng.pick(&all)?;
            Some(replace(text, start, end, &text[from..to]))
        }
        // A value that fits anywhere, or nowhere, where a name or a literal was.
        3 | 4 => {
            let mut all = of(Class::Name);
            all.extend(of(Class::Literal));
            let &(start, end) = rng.pick(&all)?;
            Some(replace(text, start, end, rng.pick(VALUES)?))
        }
        5 => {
            let &(start, end) = rng.pick(&of(Class::Operator))?;
            Some(replace(text, start, end, rng.pick(OPERATORS)?))
        }
        6 => {
            let &(start, end) = rng.pick(&of(Class::Type))?;
            Some(replace(text, start, end, rng.pick(TYPES)?))
        }
        // A name wrapped in something.
        7 => {
            let &(start, end) = rng.pick(&of(Class::Name))?;
            let name = &text[start..end];
            let wrapped = match rng.below(8) {
                0 => format!("Some({name})"),
                1 => format!("[{name}]"),
                2 => format!("({name}, {name})"),
                3 => format!("{name}?"),
                4 => format!("-{name}"),
                5 => format!("!{name}"),
                6 => format!("{name}.Count"),
                _ => format!("({name} ?? {name})"),
            };
            Some(replace(text, start, end, &wrapped))
        }
        // A line dropped, doubled, or moved past the next.
        8 => {
            let i = rng.below(lines.len());
            let mut l = lines.clone();
            (!l.is_empty()).then(|| {
                l.remove(i);
                l.join("\n") + "\n"
            })
        }
        9 => {
            let i = rng.below(lines.len());
            let mut l = lines.clone();
            (!l.is_empty()).then(|| {
                l.insert(i, lines[i]);
                l.join("\n") + "\n"
            })
        }
        10 => {
            let mut l = lines.clone();
            (l.len() > 1).then(|| {
                let i = rng.below(l.len() - 1);
                l.swap(i, i + 1);
                l.join("\n") + "\n"
            })
        }
        // A token gone.
        11 => {
            let &(start, end, _) = rng.pick(&toks)?;
            Some(replace(text, start, end, ""))
        }
        // A declaration from another program, added at the end.
        12 => {
            let other = rng.pick(others)?;
            Some(format!(
                "{}\n\n{}\n",
                text.trim_end(),
                piece(rng, &other.text)?
            ))
        }
        // A statement from this program, put somewhere else in it.
        _ => {
            let from = rng.below(lines.len());
            let to = rng.below(lines.len());
            let mut l = lines.clone();
            (!l.is_empty()).then(|| {
                l.insert(to, lines[from]);
                l.join("\n") + "\n"
            })
        }
    }
}

// ----------------------------------------------------------------------------- judging

/// A promise broken: which one, and what the compiler said.
#[derive(Clone, Debug)]
struct Broken {
    promise: &'static str,
    said: String,
}

impl Broken {
    /// Is this a gap that is written down in `KNOWN`? Only a refusal to build can be,
    /// and only by how its message begins.
    fn known(&self) -> bool {
        self.promise == "a program with no errors builds"
            && KNOWN.iter().any(|(part, _)| {
                self.said
                    .strip_prefix("[C0301] ")
                    .is_some_and(|m| m.starts_with(part))
            })
    }

    /// What makes two breaks the same bug: the promise, and the message with its names
    /// and numbers taken out.
    fn signature(&self) -> String {
        let mut out = String::new();
        let first = self.said.lines().next().unwrap_or("");
        for (i, piece) in first.split('`').enumerate() {
            if i > 0 {
                out.push('`');
            }
            // Between backticks: a name the program chose says nothing of the bug, but
            // syntax does (`.Count()`, `foreach`, `?`), so two gaps aren't taken for one.
            let name = i % 2 == 1 && piece.chars().all(|c| c.is_alphanumeric() || c == '_');
            let keyword = [
                "foreach", "for", "while", "if", "match", "let", "var", "pub", "public", "async",
                "await", "static", "void", "int", "long", "double", "bool", "string", "test",
                "return", "break", "continue", "todo", "panic", "this", "extend", "uses",
            ]
            .contains(&piece);
            if !name || keyword {
                out.extend(piece.chars().filter(|c| !c.is_ascii_digit()));
            }
        }
        format!("{}: {out}", self.promise)
    }
}

fn codes(diags: &[Diagnostic]) -> Vec<&'static str> {
    let mut codes: Vec<&'static str> = diags.iter().map(|d| d.code).collect();
    codes.sort_unstable();
    codes
}

/// Puts `text` to the compiler. `strict`: this is a changed copy of a program that built,
/// so nothing in it waits for a later phase.
fn judge(text: &str, strict: bool, rng_seed: u64) -> Option<Broken> {
    let caught = std::panic::catch_unwind(|| inspect(text, strict, rng_seed));
    match caught {
        Ok(found) => found,
        Err(payload) => {
            let said = payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "a panic with no message".to_string());
            Some(Broken {
                promise: "the compiler doesn't crash",
                said,
            })
        }
    }
}

fn inspect(text: &str, strict: bool, rng_seed: u64) -> Option<Broken> {
    let broken = |promise: &'static str, said: String| Some(Broken { promise, said });
    let (file, syntax) = parse_file(text);
    let mut db = Database::new();
    db.set_file("f.crn", text);
    let diags = db.diagnostics("f.crn");
    if let Some(d) = diags.iter().find(|d| d.code == "C0399") {
        return broken("no internal errors", d.message.clone());
    }

    // A program that names something a later phase brings may wait for that phase in any
    // way: what such a name gives back has no type yet, and nothing after it is checked.
    // (A name in a comment, or a member of that name, `x.Schema`, isn't one of them.)
    let code: String = text
        .lines()
        .map(|l| l.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    let waits = LATER.iter().any(|name| {
        code.match_indices(name).any(|(i, _)| {
            let before = code[..i].chars().next_back();
            let after = code[i + name.len()..].chars().next();
            !before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.')
                && !after.is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
    });
    let strict = strict && !waits;
    // The rule on state answers for everything the built program does (`tests/state/`), and
    // so does what each function declares (chapter 3).
    if let Some(built) = db.unfollowed("f.crn") {
        if let Some(missed) = built.missed.into_iter().next() {
            return broken("the rule on state follows every call", missed);
        }
        if let Some(reach) = built.undeclared.into_iter().next() {
            return broken("a program reaches only what it declares", reach);
        }
    }
    if !diags.iter().any(Diagnostic::is_error) {
        match db.build("f.crn") {
            Ok(wasm) => {
                if let Err(e) = codegen::validate(&wasm) {
                    return broken("what builds is valid WebAssembly", e);
                }
                let lines = codegen::lines::read(&wasm);
                let ordered = lines
                    .as_ref()
                    .is_some_and(|l| l.entries.windows(2).all(|w| w[0].0 < w[1].0));
                if !ordered {
                    return broken("the lines table reads back", format!("{lines:?}"));
                }
                if lines.is_some_and(|l| l.entries.iter().any(|e| e.0 as usize >= wasm.len())) {
                    return broken(
                        "the lines table reads back",
                        "an offset past the module's end".into(),
                    );
                }
            }
            Err(errors) => {
                for d in errors.iter().filter(|d| d.is_error()) {
                    // A gap no later phase brings: what this phase, or an earlier one,
                    // should compile.
                    let now = d.code == "C0301" && !cairn_compiler::codegen::later_phase_gap(d);
                    if d.code == "C0399" {
                        return broken("no internal errors", d.message.clone());
                    }
                    // The other C03xx codes are the build's own rules about a whole
                    // program (a `Main` with parameters): refusals, not breaks.
                    let refusal = d.code.starts_with("C03") && d.code != "C0301";
                    if !refusal && (strict || (now && !waits)) {
                        return broken(
                            "a program with no errors builds",
                            format!("[{}] {}", d.code, d.message),
                        );
                    }
                }
            }
        }
    }

    if syntax.is_empty() {
        match format(text) {
            Ok(once) => {
                match format(&once) {
                    Ok(twice) if twice == once => {}
                    Ok(_) => {
                        return broken(
                            "formatting twice changes nothing",
                            "the second pass changed the text".into(),
                        )
                    }
                    Err(e) => {
                        return broken(
                            "formatting twice changes nothing",
                            format!("the formatted text doesn't format: {}", e[0].message),
                        )
                    }
                }
                let mut after = Database::new();
                after.set_file("f.crn", once.as_str());
                let (before, now) = (codes(&diags), codes(&after.diagnostics("f.crn")));
                if before != now {
                    return broken(
                        "formatting doesn't change what the checker says",
                        format!("{before:?} became {now:?}"),
                    );
                }
            }
            // A program the parser took and the formatter won't.
            Err(e) => return broken("what parses can be formatted", e[0].message.clone()),
        }
    }

    // The editor's questions, at a few places.
    let analysis = db.analysis("f.crn");
    let ide = Ide::new(text, &file, &analysis);
    let _ = ide.symbols();
    let mut rng = Rng::new(rng_seed);
    for _ in 0..4 {
        let mut at = rng.below(text.len() + 1);
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        let at = at as u32;
        let _ = ide.hover(at);
        let _ = ide.definition(at);
        let _ = ide.references(at, true);
        let _ = ide.completions(at);
    }
    None
}

/// The same break in fewer lines: lines are dropped one at a time for as long as the
/// program still breaks the same promise the same way.
fn cut_down(text: &str, strict: bool, wanted: &str, until: Instant) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut changed = true;
    while changed && Instant::now() < until {
        changed = false;
        let mut i = 0;
        while i < lines.len() && Instant::now() < until {
            let mut without = lines.clone();
            without.remove(i);
            let candidate = without.join("\n") + "\n";
            if judge(&candidate, strict, 1).is_some_and(|b| b.signature() == wanted) {
                lines = without;
                changed = true;
            } else {
                i += 1;
            }
        }
    }
    lines.join("\n") + "\n"
}

fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

#[test]
fn changed_programs_keep_the_compilers_promises() {
    let seed = setting("CAIRN_FUZZ_SEED", 1);
    let count = setting("CAIRN_FUZZ_COUNT", 1200);
    // The sixth promise is checked with what the compiler keeps in debug builds only.
    if !cfg!(debug_assertions) {
        panic!("this build can't check every promise: use `--profile fuzz`, not `--release`");
    }
    // The compiler's own panics are caught and reported below: their default printing
    // would only bury the report.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));

    let seeds = seeds();
    assert!(
        seeds.len() > 100,
        "the corpus wasn't found: {} programs",
        seeds.len()
    );
    let building: Vec<&Seed> = seeds.iter().filter(|s| s.builds).collect();
    let all: Vec<&Seed> = seeds.iter().collect();
    let mut rng = Rng::new(seed);
    let mut found: Vec<(String, Broken, String, String)> = Vec::new();
    let (mut tried, mut clean) = (0u64, 0u64);
    let started = Instant::now();

    for round in 0..count {
        let from = &seeds[rng.below(seeds.len())];
        // A program that built is only given pieces of others that built.
        let others = if from.builds { &building } else { &all };
        let mut text = from.text.clone();
        for _ in 0..1 + rng.below(3) {
            if let Some(changed) = change(&mut rng, &text, others) {
                text = changed;
            }
        }
        if text == from.text {
            continue;
        }
        tried += 1;
        match judge(&text, from.builds, seed ^ round) {
            None => clean += 1,
            Some(broken) => {
                let signature = broken.signature();
                // What the program did before it was changed isn't the change's doing
                // (the corpus keeps programs that wait for a later phase on purpose).
                if judge(&from.text, from.builds, 1).is_some_and(|b| b.signature() == signature) {
                    continue;
                }
                if broken.known() {
                    continue;
                }
                if found.iter().any(|f| f.0 == signature) {
                    continue;
                }
                let small = cut_down(
                    &text,
                    from.builds,
                    &signature,
                    Instant::now() + Duration::from_secs(20),
                );
                found.push((signature, broken, from.name.clone(), small));
                if found.len() >= 12 {
                    break;
                }
            }
        }
    }

    std::panic::set_hook(hook);
    println!(
        "fuzz: seed {seed}, {tried} changed programs from {} in {:.1}s, {clean} kept every promise, {} kinds of break",
        seeds.len(),
        started.elapsed().as_secs_f64(),
        found.len()
    );
    if found.is_empty() {
        return;
    }
    let mut report = format!(
        "\n{} kinds of broken promise (seed {seed}, count {count}). To make them again:\n  CAIRN_FUZZ_SEED={seed} CAIRN_FUZZ_COUNT={count} cargo test --profile fuzz -p cairn-compiler --test fuzz -- --nocapture\n",
        found.len()
    );
    for (i, (_, broken, from, small)) in found.iter().enumerate() {
        report.push_str(&format!(
            "\n--- {} of {}: {}\n    the compiler said: {}\n    from a changed copy of {from}; cut down to:\n\n{small}\n",
            i + 1,
            found.len(),
            broken.promise,
            broken.said.lines().next().unwrap_or("")
        ));
    }
    panic!("{report}");
}

#[test]
fn the_same_seed_makes_the_same_programs() {
    let seeds = seeds();
    let all: Vec<&Seed> = seeds.iter().collect();
    let make = |seed: u64| {
        let mut rng = Rng::new(seed);
        (0..40)
            .filter_map(|_| {
                let from = &seeds[rng.below(seeds.len())];
                change(&mut rng, &from.text, &all)
            })
            .collect::<Vec<String>>()
    };
    assert_eq!(make(5), make(5));
    assert_ne!(make(5), make(6));
    // Every kind of change does change something, on a program with everything in it.
    let rich = seeds
        .iter()
        .filter(|s| s.builds)
        .max_by_key(|s| s.text.len())
        .expect("a program that builds");
    let mut rng = Rng::new(3);
    let changed = (0..300)
        .filter_map(|_| change(&mut rng, &rich.text, &all))
        .filter(|t| *t != rich.text)
        .count();
    assert!(
        changed > 250,
        "{changed} of 300 changes changed the program"
    );
}

#[test]
fn a_break_is_noticed_and_cut_down() {
    // Two breaks are one bug when they differ only in names and numbers.
    let a = Broken {
        promise: "no internal errors",
        said: "internal compiler error: no code for `Foo` at 12".into(),
    };
    let b = Broken {
        promise: "no internal errors",
        said: "internal compiler error: no code for `Bar` at 97".into(),
    };
    let c = Broken {
        promise: "no internal errors",
        said: "internal compiler error: something else".into(),
    };
    assert_eq!(a.signature(), b.signature());
    assert_ne!(a.signature(), c.signature());
    // A program that keeps every promise is passed.
    assert!(judge(
        "int F(int a) => a + 1;\nConsole.Print($\"{F(1)}\");\n",
        true,
        1
    )
    .is_none());
    // A program that names something from a later phase may wait for that phase.
    let waiting = seeds()
        .into_iter()
        .find(|s| !s.builds && s.text.contains("Llm."))
        .expect("a program that waits for a later phase");
    assert!(judge(&waiting.text, false, 1).is_none());
    assert!(judge(&waiting.text, true, 1).is_none());
    // One that names nothing of the kind, checks, and doesn't build is a break. (This
    // one is a gap that is written down: `KNOWN` is applied after the judging.)
    let nested =
        "void Main() {\n    int Twice(int n) => n * 2;\n    Console.Print($\"{Twice(2)}\");\n}\n";
    let broken = judge(nested, true, 1).expect("a break");
    assert_eq!(broken.promise, "a program with no errors builds");
    assert!(broken.known(), "{}", broken.said);
    // A name from a later phase in a comment, or as a member, doesn't make a program wait.
    let named = format!("// Like Llm.Ask, later.\n{nested}");
    assert!(judge(&named, true, 1).is_some());
    // Two gaps that differ in their syntax are two kinds of break.
    let one = Broken {
        promise: "p",
        said: "`.Count()` on `total` at 12".into(),
    };
    let two = Broken {
        promise: "p",
        said: "`.First()` on `sum` at 7".into(),
    };
    let three = Broken {
        promise: "p",
        said: "`.Count()` on `Other` at 3".into(),
    };
    assert_ne!(one.signature(), two.signature());
    assert_eq!(one.signature(), three.signature());
}
