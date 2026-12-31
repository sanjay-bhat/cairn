//! Holds the rule on state (C0295, `check/state.rs`), and what each function declares in
//! `uses` (chapter 3), against the program that was built.
//!
//! The checker works out what a function can come to from what it sees written, and has to
//! know of every way one piece of code can run another. The code generator has the same
//! question and can't be wrong about it: what a function can run is in its instructions. So
//! a test builds a program and asks whether everything each function comes to there is
//! something the checker says it comes to. A new way of calling that the checker isn't told
//! of shows up here, in the first program that uses it.
//!
//! What is called through a value (`call_ref`) isn't in the caller's instructions, but where
//! the value was made, the function is named (`ref.func`), and the checker answers for it
//! there. Nothing outside the tests uses this.
//!
//! What a function reaches of the host is in the instructions too, as the imports it comes
//! to. A `?` in a lambda once called a `From` that read the clock, and nobody was told
//! (v0.0.58 to v0.1.6): this finds a way like it.

use crate::check::state_report::{made_edges, Joined, Kept};
use crate::check::std_ns;
use crate::check::symbols::Symbols;
use crate::check::ty::Ty;
use crate::codegen::{self, lines};
use crate::diag::{file_base, Span};
use std::collections::{HashMap, HashSet};
use wasmparser::{ExternalKind, Name, NameSectionReader, Operator, Parser, Payload, TypeRef};

/// A file of the program: its name as the module's lines have it, its text, and what its
/// check kept.
pub(crate) struct Part<'a> {
    pub path: &'a str,
    pub text: &'a str,
    pub kept: &'a Kept,
}

/// What comparing the two found.
#[derive(Debug, Default)]
pub struct Compared {
    /// How many functions, methods and handlers were compared.
    pub roots: usize,
    /// How many of the calls between them were.
    pub calls: usize,
    /// What the built program does that the checker doesn't say: a hole in the rule.
    pub missed: Vec<String>,
    /// What the built program can reach that its code doesn't declare: a hole in `uses`.
    pub undeclared: Vec<String>,
    /// The top-level values each handler and tool comes to a write of, in the built program:
    /// what shows that a test's program does what it is there to show.
    pub writes: Vec<String>,
}

/// One function of the module.
#[derive(Default)]
struct Built {
    calls: Vec<u32>,
    writes: Vec<u32>,
    /// The key of the code it was made from. The language's own helpers have none.
    key: Option<String>,
}

pub(crate) fn compare(wasm: &[u8], parts: &[Part], syms: &Symbols) -> Compared {
    let Module {
        functions,
        globals,
        imports,
        entries,
    } = read(wasm, parts);
    let kept: Vec<&Kept> = parts.iter().map(|p| p.kept).collect();
    let made = made_edges(syms, &kept);
    let joined = Joined::new(&kept, &made);
    let mut by_key: HashMap<&str, Vec<u32>> = HashMap::new();
    for (i, f) in &functions {
        if let Some(key) = &f.key {
            by_key.entry(key).or_default().push(*i);
        }
    }
    let mut out = Compared::default();
    let mut asked: HashSet<&str> = HashSet::new();
    for (_, key, open) in kept.iter().flat_map(|k| &k.places) {
        // What an open one runs is up to the types it is used with, so its callers answer.
        let Some(starts) = by_key.get(key.as_str()).filter(|_| !open) else {
            continue;
        };
        if !asked.insert(key) {
            continue;
        }
        out.roots += 1;
        let says = joined.reached(key);
        let asks = kept.iter().any(|k| k.asks_about(key));
        let mut seen: HashSet<u32> = starts.iter().copied().collect();
        let mut stack = starts.clone();
        let mut told: HashSet<&str> = HashSet::new();
        while let Some(at) = stack.pop() {
            let Some(f) = functions.get(&at) else {
                continue;
            };
            if let Some(to) = f.key.as_deref().filter(|k| told.insert(k)) {
                out.calls += 1;
                // A handler inside a function counts as it, under a key only it has.
                if !says.contains(to) && !to.starts_with("<handler ") {
                    out.missed.push(format!("`{key}` comes to `{to}`"));
                }
            }
            for name in f.writes.iter().filter_map(|g| globals.get(g)) {
                if asks {
                    out.writes.push(format!("{key} {name}"));
                }
                if !joined.keeps(key) {
                    out.missed.push(format!("`{key}` writes `{name}`"));
                }
            }
            stack.extend(f.calls.iter().filter(|c| seen.insert(**c)));
        }
    }
    // What has no `uses` of its own, a handler or a field's first value, is in a function that
    // has, and answers there. The program's statements answer with what the module declares.
    let mut declared: Vec<(&str, Vec<String>, Vec<u32>)> =
        vec![("the program", codegen::declared_uses(wasm), entries)];
    for (key, uses) in kept.iter().flat_map(|k| &k.declares) {
        let open = |k: &&Kept| k.places.iter().any(|(_, of, open)| of == key && *open);
        if let Some(starts) = by_key.get(key.as_str()).filter(|_| !kept.iter().any(open)) {
            declared.push((key, uses.clone(), starts.clone()));
        }
    }
    let named = named_in_types(syms);
    for (what, uses, mut stack) in declared {
        let mut seen: HashSet<u32> = stack.iter().copied().collect();
        while let Some(at) = stack.pop() {
            if let Some(f) = functions.get(&at) {
                stack.extend(f.calls.iter().filter(|c| seen.insert(**c)));
            }
            for need in imports.get(&at).map_or(Vec::new(), |i| needs(i, syms)) {
                let mut allowed = uses.iter().map(String::as_str).chain(named.iter().copied());
                if !allowed.any(|u| syms.capabilities.comes_to(u, &need)) {
                    let to = &imports[&at];
                    out.undeclared.push(format!(
                        "{what} reaches `{to}` and doesn't declare `{need}`"
                    ));
                }
            }
        }
    }
    out.missed.sort();
    out.missed.dedup();
    out.undeclared.sort();
    out.undeclared.dedup();
    out.writes.sort();
    out.writes.dedup();
    out
}

/// The capabilities named in the program's own types, in `Func<Instant> uses Clock`. Who makes
/// such a function and hands it on doesn't use it, and its instructions don't tell the two
/// apart, so what a type says somewhere is held against nobody. (A secret's own type says
/// `Reveal`, so nothing here asks about that.)
fn named_in_types(syms: &Symbols) -> HashSet<&str> {
    let defs = || syms.types.values().map(|d| &**d);
    let methods = defs().flat_map(|d| &d.methods);
    let held = defs().flat_map(|d| d.fields.iter().map(|f| &f.ty));
    let sigs = syms.funcs.values().chain(methods);
    let made = sigs.flat_map(|s| s.params.iter().map(|p| &p.ty).chain([&s.ret]));
    let mut stack: Vec<&Ty> = held.chain(made).collect();
    let mut out = HashSet::new();
    while let Some(t) = stack.pop() {
        if let Ty::Func(_, _, caps) = t {
            out.extend(caps.names.iter().map(String::as_str));
        }
        stack.extend(t.parts());
    }
    out
}

/// What calling the import `name` takes: what the loader's own function uses, or what the
/// `extern` it is of declares.
fn needs(name: &str, syms: &Symbols) -> Vec<String> {
    // `host_now_nanos` is `Host.NowNanos`, which only the standard library's code can call.
    if let Some(host) = name.strip_prefix("host_") {
        let first = |w: &str| w[..1].to_uppercase() + &w[1..];
        let host: String = host.split('_').map(first).collect();
        let uses = std_ns::host(&host).map_or("", |h| h.2);
        return Vec::from_iter((!uses.is_empty()).then(|| uses.to_string()));
    }
    // A stream's four are `Name#open` and so on.
    let name = name.split('#').next().unwrap_or(name);
    if let Some(sig) = syms.funcs.get(name) {
        return sig.uses.clone();
    }
    let member = name.rsplit_once('.').and_then(|(owner, member)| {
        let methods = &syms.types.get(owner)?.methods;
        methods.iter().find(|m| m.name == member)
    });
    member.map(|m| m.uses.clone()).unwrap_or_default()
}

#[derive(Default)]
struct Module {
    /// Its functions, by number.
    functions: HashMap<u32, Built>,
    /// The names of the program's top-level values.
    globals: HashMap<u32, String>,
    /// The names of the functions it takes from its host.
    imports: HashMap<u32, String>,
    /// The functions its host can call.
    entries: Vec<u32>,
}

fn read(wasm: &[u8], parts: &[Part]) -> Module {
    let places = Places::new(wasm, parts);
    let mut out = Module::default();
    let (mut imported, mut next) = (0, 0);
    for payload in Parser::new(0).parse_all(wasm) {
        match payload.expect("the module was validated") {
            Payload::ImportSection(imports) => {
                for i in imports.into_imports() {
                    let i = i.expect("an import");
                    if let TypeRef::Func(_) = i.ty {
                        out.imports.insert(imported, i.name.to_string());
                        imported += 1;
                    }
                }
            }
            Payload::ExportSection(exports) => {
                let exports = exports.into_iter().map(|e| e.expect("an export"));
                let functions = exports.filter(|e| e.kind == ExternalKind::Func);
                out.entries.extend(functions.map(|e| e.index));
            }
            Payload::StartSection { func, .. } => out.entries.push(func),
            Payload::CodeSectionEntry(body) => {
                let range = body.range();
                let own = out.entries.contains(&(imported + next));
                let mut f = Built {
                    key: places.key_in(range.start as u32, range.end as u32, own),
                    ..Built::default()
                };
                for op in body.get_operators_reader().expect("a body") {
                    match op.expect("an instruction") {
                        Operator::Call { function_index: i }
                        | Operator::ReturnCall { function_index: i }
                        | Operator::RefFunc { function_index: i } => f.calls.push(i),
                        Operator::GlobalSet { global_index: i } => f.writes.push(i),
                        _ => {}
                    }
                }
                out.functions.insert(imported + next, f);
                next += 1;
            }
            Payload::CustomSection(s) if s.name() == "name" => {
                let reader = wasmparser::BinaryReader::new(s.data(), s.data_offset());
                for sub in NameSectionReader::new(reader) {
                    if let Ok(Name::Global(names)) = sub {
                        // The program's, not the code generator's own.
                        let named = names.into_iter().flatten();
                        for n in named.filter(|n| !n.name.starts_with("cairn.")) {
                            out.globals.insert(n.index, n.name.to_string());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Which code each part of the module came from.
struct Places<'a> {
    /// The places the module's lines name, by offset, as places in the program. `None` for
    /// code from no file of it: the standard library's.
    lines: Vec<(u32, Option<u32>)>,
    kept: Vec<(Span, &'a str)>,
}

impl<'a> Places<'a> {
    fn new(wasm: &[u8], parts: &'a [Part]) -> Places<'a> {
        let read = lines::read(wasm).expect("a module built with its lines");
        // Where each line of each file starts.
        let starts: HashMap<&str, (u32, &str, Vec<usize>)> = parts
            .iter()
            .map(|p| {
                let breaks = p.text.match_indices('\n').map(|(at, _)| at + 1);
                let base = file_base(p.kept.number());
                (
                    p.path,
                    (base, p.text, [0].into_iter().chain(breaks).collect()),
                )
            })
            .collect();
        let lines = read.entries.iter().map(|&(offset, file, line, col)| {
            let place = || {
                let (base, text, starts) = starts.get(read.files[file as usize].as_str())?;
                let start = *starts.get((line as usize).checked_sub(1)?)?;
                let mut chars = text[start..].char_indices();
                let into = chars
                    .nth((col as usize).saturating_sub(1))
                    .map_or(0, |(at, _)| at);
                Some(base + (start + into) as u32)
            };
            (offset, place())
        });
        let kept = parts.iter().flat_map(|p| &p.kept.places);
        Places {
            lines: lines.collect(),
            kept: kept.map(|(at, key, _)| (*at, key.as_str())).collect(),
        }
    }

    /// The key of the code that the function at these offsets was made from: the smallest
    /// piece that has the first place it names, and every other that is in some piece. A
    /// function may begin by making a handler, and its first place is then in the handler
    /// and others aren't. The program's own statements are in no piece, and may begin with a
    /// handler too: what the host calls by name (`entry`) is never one.
    fn key_in(&self, from: u32, to: u32, entry: bool) -> Option<String> {
        let own = &self.lines[self.lines.partition_point(|l| l.0 < from)..];
        let own = &own[..own.partition_point(|l| l.0 < to)];
        let first = own.first()?.1?;
        let has = |s: &Span, at: u32| s.start <= at && at < s.end;
        let placed = |at: &u32| self.kept.iter().any(|(s, _)| has(s, *at));
        let mut places: Vec<u32> = own.iter().filter_map(|l| l.1).collect();
        places.dedup();
        places.retain(placed);
        self.kept
            .iter()
            .filter(|(_, key)| !(entry && key.starts_with("<handler ")))
            .filter(|(s, _)| has(s, first) && places.iter().all(|at| has(s, *at)))
            .min_by_key(|(s, _)| s.end - s.start)
            .map(|(_, key)| key.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::SourceFile;

    /// What `text`, built, reaches and doesn't declare, once `forget` has taken what it says
    /// it uses from it.
    fn undeclared(text: &str, forget: bool) -> Vec<String> {
        let file = crate::syntax::parse_file(text).0;
        let mut analysis = crate::check::analyze(&file, text);
        assert!(analysis.diags.is_empty(), "{:?}", analysis.diags);
        let source = SourceFile::new("f.crn", text);
        let wasm = codegen::compile_from(&file, &analysis, &source).expect("it builds");
        if forget {
            let declares = analysis.state.declares.values_mut();
            declares.for_each(Vec::clear);
        }
        let part = Part {
            path: "f.crn",
            text,
            kept: &analysis.state,
        };
        compare(&wasm, &[part], &analysis.syms).undeclared
    }

    /// One that stands for `Clock` where it is declared (decision 0146), and for nothing else.
    #[test]
    fn a_capability_of_the_files_own_stands_for_its_parent() {
        let own = "using Std.Time;\ncapability Old.Watch : Clock;\nInstant Read() uses Old.Watch => Time.Now();\nvoid Main() uses Old.Watch { Console.Print(Read() > Read()); }\n";
        assert_eq!(undeclared(own, false), Vec::<String>::new());
        assert_eq!(
            undeclared(own, true).len(),
            2,
            "{:?}",
            undeclared(own, true)
        );
        let other = own.replace("Watch : Clock", "Watch : Random");
        let file = crate::syntax::parse_file(&other).0;
        let said = crate::check::analyze(&file, &other).diags;
        assert!(said.iter().any(|d| d.code == "C0261"), "{said:?}");
    }

    const CLOCK: &str = r#"
        using Std.Time;
        [Js("dice", module: "./dice.mjs")]
        extern double Dice() uses Random;
        Instant Read() uses Clock => Time.Now();
        bool Two() uses Clock, Random {
            let f = () => Read();
            return f() < Read() && Dice() > 0.5;
        }
        void Main() uses Clock, Random { Console.Print(Two()); }
    "#;

    #[test]
    fn a_function_that_declares_what_it_reaches_is_passed() {
        assert_eq!(undeclared(CLOCK, false), Vec::<String>::new());
    }

    #[test]
    fn one_that_says_nothing_is_found() {
        let told = [
            "Main reaches `Dice` and doesn't declare `Random`",
            "Main reaches `host_now_nanos` and doesn't declare `Clock`",
            "Read reaches `host_now_nanos` and doesn't declare `Clock`",
            "Two reaches `Dice` and doesn't declare `Random`",
            "Two reaches `host_now_nanos` and doesn't declare `Clock`",
        ];
        assert_eq!(undeclared(CLOCK, true), told);
    }

    #[test]
    fn a_function_that_is_made_and_handed_on_is_its_callers() {
        let text = r#"
            using Std.Time;
            Func<Instant> uses Clock Later() => () => Time.Now();
            record Held(Func<Instant> uses Clock Read);
            Held Hold() => Held(() => Time.Now());
            void Main() uses Clock { Console.Print(Later()() < Hold().Read()); }
        "#;
        assert_eq!(undeclared(text, false), Vec::<String>::new());
    }
}
