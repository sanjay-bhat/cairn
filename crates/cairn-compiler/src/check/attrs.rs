//! Attributes the language knows (decision 0066). One it doesn't is an error, C0292, with
//! the nearest names as fixes: a misspelt `[MaxLenght(3)]` would otherwise leave a schema
//! with no limit, and nothing would say so. A new attribute is added to `KNOWN`.

use crate::diag::{Diagnostic, Edit};
use std::collections::HashMap;

use crate::syntax::ast::{Attribute, File, Item, ItemKind, TopDecl};

use super::symbols::suggest;

/// Every attribute Cairn has, with where it is described.
pub const KNOWN: &[&str] = &[
    // Tests and evals (chapters 3 and 5).
    "Allow",
    "Pass",
    "Replay",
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

fn item_attrs(item: &Item, out: &mut Vec<Diagnostic>) {
    check(&item.attrs, out);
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
    let (params, members): (Vec<&[crate::syntax::ast::Attribute]>, &[Item]) = match &item.kind {
        ItemKind::Function(f) | ItemKind::Extern(f) => {
            (f.params.iter().map(|p| &p.attrs[..]).collect(), &[])
        }
        ItemKind::Record(r) => (r.params.iter().map(|p| &p.attrs[..]).collect(), &r.members),
        ItemKind::Class(c) => (Vec::new(), &c.members),
        ItemKind::Enum(e) => (
            e.cases
                .iter()
                .flat_map(|c| {
                    std::iter::once(&c.attrs[..])
                        .chain(c.params.iter().flatten().map(|p| &p.attrs[..]))
                })
                .collect(),
            &e.members,
        ),
        ItemKind::Interface(i) => (Vec::new(), &i.members),
        ItemKind::Extend(x) => (Vec::new(), &x.members),
        _ => (Vec::new(), &[]),
    };
    for attrs in params {
        check(attrs, out);
    }
    for m in members {
        item_attrs(m, out);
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
        .with_note(format!("the attributes are {}", KNOWN.join(", ")));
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
            .and_then(|arg| match &arg.value.kind {
                crate::syntax::ast::ExprKind::Lit(crate::syntax::ast::Lit::Str(parts)) => {
                    let mut text = String::new();
                    for p in parts {
                        match p {
                            crate::syntax::ast::StrSegment::Text(t) => text.push_str(t),
                            _ => return None,
                        }
                    }
                    Some(text)
                }
                _ => None,
            })
            .unwrap_or_else(|| format!("`{}` is marked `[MustUse]`", name.name));
        out.insert(name.name.clone(), why);
    }
    out
}
