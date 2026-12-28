//! Attributes the language knows (decision 0066). One it doesn't is an error, C0292, with
//! the nearest names as fixes: a misspelt `[MaxLenght(3)]` would otherwise leave a schema
//! with no limit, and nothing would say so. A new attribute is added to `KNOWN`.

use crate::diag::{Diagnostic, Edit, Span};
use std::collections::HashMap;

use crate::syntax::ast::{
    Attribute, Expr, ExprKind, File, Item, ItemKind, Lit, StrSegment, TopDecl,
};

use super::symbols::suggest;

/// Every attribute Cairn has, with where it is described.
pub const KNOWN: &[&str] = &[
    // Tests and evals (chapters 3 and 5).
    "Allow",
    "Pass",
    "Replay",
    "Runs",
    "Hostile",
    // Tools and schemas (chapter 5).
    "Tool",
    "Range",
    "MaxLength",
    "Pattern",
    "Example",
    // Durable runs (chapter 3).
    "Durable",
    // Bindings (chapter 7).
    "Js",
    // A field's name in JSON (decision 0078).
    "Name",
    // Declarations on their way out (decision 0055), and a result that must be used
    // (decision 0066).
    "Deprecated",
    "MustUse",
];

/// Those of them that nothing acts on yet. The build refuses them (C0301), as a limit that
/// isn't held is worse than none: `[Range(1, 5)]` let 99 through and said nothing
/// (decision 0109). One leaves this list when it works.
const WAITING: &[&str] = &["Range", "MaxLength", "Pattern", "Example", "Durable"];

/// The attributes in `decls` that nothing acts on yet, with where each is. Those on a test
/// or an evaluation count only when `tests` are built.
pub fn waiting<'a>(decls: impl Iterator<Item = &'a TopDecl>, tests: bool) -> Vec<(String, Span)> {
    let mut out = Vec::new();
    for d in decls {
        let TopDecl::Item(item) = d else { continue };
        if !tests && matches!(item.kind, ItemKind::Test(_) | ItemKind::Eval(_)) {
            continue;
        }
        each(item, &mut |attrs| {
            for a in attrs {
                let written = a.path.to_string();
                if WAITING.contains(&written.as_str()) {
                    out.push((written, a.span));
                }
            }
        });
    }
    out
}

/// What C0255 says instead: C#'s word for `[Deprecated]`, and a lowercase one.
const ELSEWHERE: &[&str] = &["Obsolete", "deprecated"];

/// C0292 for each attribute in `file` that isn't one of `KNOWN`.
pub fn unknown(file: &File) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for d in &file.decls {
        if let TopDecl::Item(item) = d {
            item_attrs(item, &mut out);
        }
    }
    out
}

/// `[Name("...")]` is a field's name in JSON (decision 0078): on anything else it names
/// nothing, and says so (C0298).
fn not_a_field(attrs: &[Attribute], out: &mut Vec<Diagnostic>) {
    for a in attrs.iter().filter(|a| a.path.to_string() == "Name") {
        out.push(
            Diagnostic::error(
                "C0298",
                "`[Name]` goes on a record's field, or a field of an enum's case",
                a.span,
            )
            .with_label("names nothing here")
            .with_note("it gives the field another name in JSON: `record Repo([Name(\"full_name\")] string FullName)`"),
        );
    }
}

/// A string written out, with nothing in braces.
fn written(e: &Expr) -> Option<String> {
    let ExprKind::Lit(Lit::Str(parts)) = &e.kind else {
        return None;
    };
    parts
        .iter()
        .map(|p| match p {
            StrSegment::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect()
}

/// Why `file` can't be a recording's, or `None` when it can. It is a place in the project,
/// written the same on every system. Only `.jsonl`: `cairn test --record` writes the file a
/// test names, and must never be the way to write over anything else.
fn not_a_recording(file: &str) -> Option<&'static str> {
    if !file.ends_with(".jsonl") || file.rsplit('/').next() == Some(".jsonl") {
        return Some("a recording's name ends in `.jsonl`");
    }
    let strange = |c: char| c.is_control() || "\\:*?\"<>|".contains(c);
    if file.len() > 200 || file.contains(strange) {
        return Some("a recording's name has none of `\\ : * ? \" < > |`, and `/` between folders");
    }
    if file.split('/').any(|p| matches!(p, "" | "." | "..")) {
        return Some("a recording is inside the project, by its path from the project's folder");
    }
    None
}

/// The recording a test names with `[Replay("recordings/route.jsonl")]` (decision 0115), as
/// the check let it through.
pub fn replay(attrs: &[Attribute]) -> Option<String> {
    let a = attrs.iter().find(|a| a.path.to_string() == "Replay")?;
    a.args.first().and_then(|arg| written(&arg.value))
}

/// C0320: `[Replay]` that names no file a recording can be, or on something that isn't run
/// as a test is.
fn replays(item: &Item, out: &mut Vec<Diagnostic>) {
    let tested = matches!(item.kind, ItemKind::Test(_) | ItemKind::Eval(_));
    let mut seen = false;
    each(item, &mut |attrs| {
        for a in attrs.iter().filter(|a| a.path.to_string() == "Replay") {
            let mut wrong = |what: &str, at, label: &str| {
                out.push(
                    Diagnostic::error("C0320", what.to_string(), at)
                        .with_label(label)
                        .with_note("it names the file a test's model answers from: `[Replay(\"recordings/route.jsonl\")]`"),
                );
            };
            if !tested {
                wrong(
                    "`[Replay]` goes on a `test` or an `eval`",
                    a.span,
                    "asks no model by itself",
                );
                continue;
            }
            if std::mem::replace(&mut seen, true) {
                wrong("a test has one recording", a.span, "a second one");
                continue;
            }
            let [arg] = &a.args[..] else {
                wrong(
                    "`[Replay]` takes one file, in quotes",
                    a.span,
                    "which file?",
                );
                continue;
            };
            match written(&arg.value).filter(|_| arg.name.is_none()) {
                None => wrong(
                    "`[Replay]` takes one file, in quotes",
                    arg.value.span,
                    "not a file's name",
                ),
                Some(file) => {
                    if let Some(why) = not_a_recording(&file) {
                        wrong(why, arg.value.span, "not a recording's name");
                    }
                }
            }
        }
    });
}

/// The most `[Runs]` may ask for: past that, a mistyped number is a bill.
const RUNS: u32 = 20;

/// The least an average may be, in `[Pass(min: 0.9)]`.
fn least(a: &Attribute) -> Option<f64> {
    let [arg] = &a.args[..] else { return None };
    let (ExprKind::Lit(Lit::Float { text, .. }) | ExprKind::Lit(Lit::Int { text, .. })) =
        &arg.value.kind
    else {
        return None;
    };
    let min: f64 = text.parse().ok()?;
    (arg.name.as_ref().is_some_and(|n| n.name == "min") && (0.0..=1.0).contains(&min))
        .then_some(min)
}

/// How often each row is asked, in `[Runs(5)]`.
fn times(a: &Attribute) -> Option<u32> {
    let [arg] = &a.args[..] else { return None };
    let ExprKind::Lit(Lit::Int { text, .. }) = &arg.value.kind else {
        return None;
    };
    let n: u32 = text.parse().ok()?;
    (arg.name.is_none() && (1..=RUNS).contains(&n)).then_some(n)
}

/// What an `eval`'s attributes ask for, as the check let them through.
pub fn eval(attrs: &[Attribute]) -> crate::codegen::EvalInfo {
    let of = |name: &str| attrs.iter().find(|a| a.path.to_string() == name);
    crate::codegen::EvalInfo {
        min: of("Pass").and_then(least),
        runs: of("Runs").and_then(times).unwrap_or(1),
    }
}

/// C0321: `[Pass]` or `[Runs]` written wrong, twice, or on something that isn't an `eval`.
fn evals(item: &Item, out: &mut Vec<Diagnostic>) {
    let is_eval = matches!(item.kind, ItemKind::Eval(_));
    let how = [
        ("Pass", "it says the least an eval's average may be, from 0 to 1: `[Pass(min: 0.9)]`"),
        ("Runs", "it says how often each row is asked, from 1 to 20, since a model doesn't always say the same: `[Runs(5)]`"),
    ];
    each(item, &mut |attrs| {
        for (name, note) in how {
            let all = attrs.iter().filter(|a| a.path.to_string() == name);
            for (i, a) in all.enumerate() {
                let good = match name {
                    "Pass" => least(a).is_some(),
                    _ => times(a).is_some(),
                };
                let (what, label) = match (is_eval, i) {
                    (false, _) => (format!("`[{name}]` goes on an `eval`"), "not on one"),
                    (true, 1..) => (format!("an eval has one `[{name}]`"), "a second one"),
                    (true, _) if good => continue,
                    (true, _) => (format!("`[{name}]` is written wrong"), "not this"),
                };
                out.push(
                    Diagnostic::error("C0321", what, a.span)
                        .with_label(label)
                        .with_note(note),
                );
            }
        }
    });
}

/// How often `[Hostile]` runs a test if it doesn't say, and the most it may.
const HOSTILE: u32 = 200;
const HOSTILE_MOST: u32 = 100_000;

/// How often a test runs with a model that was taken over, in `[Hostile(runs: 500)]`.
fn hostile_runs(a: &Attribute) -> Option<u32> {
    let [arg] = &a.args[..] else {
        return a.args.is_empty().then_some(HOSTILE);
    };
    let ExprKind::Lit(Lit::Int { text, .. }) = &arg.value.kind else {
        return None;
    };
    let n: u32 = text.replace('_', "").parse().ok()?;
    (arg.name.as_ref().is_some_and(|n| n.name == "runs") && (1..=HOSTILE_MOST).contains(&n))
        .then_some(n)
}

/// The same of a test's attributes, as the check let them through.
pub fn hostile(attrs: &[Attribute]) -> Option<u32> {
    attrs
        .iter()
        .find(|a| a.path.to_string() == "Hostile")
        .and_then(hostile_runs)
}

/// C0321: `[Hostile]` written wrong, twice, beside `[Replay]`, or on something that isn't a
/// `test`.
fn hostiles(item: &Item, out: &mut Vec<Diagnostic>) {
    let is_test = matches!(item.kind, ItemKind::Test(_));
    each(item, &mut |attrs| {
        let replayed = attrs.iter().any(|a| a.path.to_string() == "Replay");
        let all = attrs.iter().filter(|a| a.path.to_string() == "Hostile");
        for (i, a) in all.enumerate() {
            let (what, label) = if !is_test {
                ("`[Hostile]` goes on a `test`", "not on one")
            } else if i > 0 {
                ("a test has one `[Hostile]`", "a second one")
            } else if replayed {
                (
                    "a test is answered from a recording or by a model that was taken over, not both",
                    "and `[Replay]` too",
                )
            } else if hostile_runs(a).is_none() {
                ("`[Hostile]` is written wrong", "not this")
            } else {
                continue;
            };
            out.push(
                Diagnostic::error("C0321", what, a.span)
                    .with_label(label)
                    .with_note("it runs the test with a stand-in for a model somebody has taken over, which calls its tools with anything: `[Hostile]`, or `[Hostile(runs: 500)]`, up to 100,000"),
            );
        }
    });
}

fn item_attrs(item: &Item, out: &mut Vec<Diagnostic>) {
    each(item, &mut |attrs| check(attrs, out));
    replays(item, out);
    evals(item, out);
    hostiles(item, out);
    names(item, out);
}

/// `[Name]` where it names nothing, in `item` and its members.
fn names(item: &Item, out: &mut Vec<Diagnostic>) {
    not_a_field(&item.attrs, out);
    if let ItemKind::Function(f) | ItemKind::Extern(f) = &item.kind {
        for p in &f.params {
            not_a_field(&p.attrs, out);
        }
    }
    if let ItemKind::Enum(e) = &item.kind {
        for c in &e.cases {
            not_a_field(&c.attrs, out);
        }
    }
    for m in members(item) {
        names(m, out);
    }
}

fn members(item: &Item) -> &[Item] {
    match &item.kind {
        ItemKind::Record(r) => &r.members,
        ItemKind::Class(c) => &c.members,
        ItemKind::Enum(e) => &e.members,
        ItemKind::Interface(i) => &i.members,
        ItemKind::Extend(x) => &x.members,
        _ => &[],
    }
}

/// Each list of attributes in `item`: its own, its parameters', fields' and cases', and its
/// members'.
fn each<'a>(item: &'a Item, f: &mut impl FnMut(&'a [Attribute])) {
    f(&item.attrs);
    match &item.kind {
        ItemKind::Function(x) | ItemKind::Extern(x) => x.params.iter().for_each(|p| f(&p.attrs)),
        ItemKind::Record(r) => r.params.iter().for_each(|p| f(&p.attrs)),
        ItemKind::Enum(e) => {
            for c in &e.cases {
                f(&c.attrs);
                c.params.iter().flatten().for_each(|p| f(&p.attrs));
            }
        }
        _ => {}
    }
    for m in members(item) {
        each(m, f);
    }
}

fn check(attrs: &[Attribute], out: &mut Vec<Diagnostic>) {
    for a in attrs {
        let written = a.path.to_string();
        if KNOWN.contains(&written.as_str()) || ELSEWHERE.contains(&written.as_str()) {
            continue;
        }
        let mut d = Diagnostic::error(
            "C0292",
            format!("Cairn has no attribute `[{written}]`"),
            a.path.span,
        )
        .with_label("not an attribute")
        .with_note(format!(
            "the attributes are {}; {} are planned, and can't be built yet",
            KNOWN
                .iter()
                .filter(|k| !WAITING.contains(k))
                .copied()
                .collect::<Vec<_>>()
                .join(", "),
            WAITING.join(", ")
        ));
        if let Some(near) = suggest(&written, KNOWN.iter().copied()) {
            d = d.with_fix(
                format!("write `{near}`"),
                vec![Edit {
                    span: a.path.span,
                    replacement: near,
                }],
            );
        }
        out.push(d);
    }
}

/// The types and functions of `file` marked `[MustUse]`, by name (in a project, the full
/// name), with the reason it gives or a plain one (decision 0066).
pub fn must_use(file: &File) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for d in &file.decls {
        let TopDecl::Item(item) = d else { continue };
        let Some(a) = item.attrs.iter().find(|a| a.path.to_string() == "MustUse") else {
            continue;
        };
        let name = match &item.kind {
            ItemKind::Function(f) => &f.name,
            ItemKind::Record(r) => &r.name,
            ItemKind::Class(c) => &c.name,
            ItemKind::Enum(e) => &e.name,
            _ => continue,
        };
        let why = a
            .args
            .first()
            .and_then(|arg| written(&arg.value))
            .unwrap_or_else(|| format!("`{}` is marked `[MustUse]`", name.name));
        out.insert(name.name.clone(), why);
    }
    out
}
