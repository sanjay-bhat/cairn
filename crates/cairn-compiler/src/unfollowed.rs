//! Holds the rule on state (C0295, `check/state.rs`) against the program that was built.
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

use crate::check::state_report::{made_edges, Joined, Kept};
use crate::check::symbols::Symbols;
use crate::codegen::lines;
use crate::diag::{file_base, Span};
use std::collections::{HashMap, HashSet};
use wasmparser::{Name, NameSectionReader, Operator, Parser, Payload, TypeRef};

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
    let (functions, globals) = read(wasm, parts);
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
    out.missed.sort();
    out.missed.dedup();
    out.writes.sort();
    out.writes.dedup();
    out
}

/// The module's functions by number, and the names of the program's top-level values.
fn read(wasm: &[u8], parts: &[Part]) -> (HashMap<u32, Built>, HashMap<u32, String>) {
    let places = Places::new(wasm, parts);
    let mut functions = HashMap::new();
    let mut globals = HashMap::new();
    let (mut imported, mut next) = (0, 0);
    for payload in Parser::new(0).parse_all(wasm) {
        match payload.expect("the module was validated") {
            Payload::ImportSection(imports) => {
                for i in imports.into_imports() {
                    if let TypeRef::Func(_) = i.expect("an import").ty {
                        imported += 1;
                    }
                }
            }
            Payload::CodeSectionEntry(body) => {
                let range = body.range();
                let mut f = Built {
                    key: places.key_in(range.start as u32, range.end as u32),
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
                functions.insert(imported + next, f);
                next += 1;
            }
            Payload::CustomSection(s) if s.name() == "name" => {
                let reader = wasmparser::BinaryReader::new(s.data(), s.data_offset());
                for sub in NameSectionReader::new(reader) {
                    if let Ok(Name::Global(names)) = sub {
                        // The program's, not the code generator's own.
                        let named = names.into_iter().flatten();
                        for n in named.filter(|n| !n.name.starts_with("cairn.")) {
                            globals.insert(n.index, n.name.to_string());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    (functions, globals)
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
    /// and others aren't. The program's own statements are in no piece, so they aren't what
    /// a handler written after another of them is.
    fn key_in(&self, from: u32, to: u32) -> Option<String> {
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
            .filter(|(s, _)| has(s, first) && places.iter().all(|at| has(s, *at)))
            .min_by_key(|(s, _)| s.end - s.start)
            .map(|(_, key)| key.to_string())
    }
}
