//! `[Deprecated]` (decision 0055): a declaration on its way out. Every use of it is warning
//! C0253, with a fix when `use:` names what replaces it; an attribute that can't be read is
//! C0254, and C#'s `[Obsolete]` (or `[deprecated]`) is C0255, fixed to `[Deprecated]`.
//!
//! The uses are found as an editor finds references, so this runs on a file's own text
//! (places local to it), after its check, in `db.rs`.

use crate::diag::{Diagnostic, Edit, Span};
use crate::syntax::ast::{Attribute, ExprKind, File, Item, ItemKind, Lit, StrSegment, TopDecl};
use crate::syntax::outline::type_str;

/// A declaration marked `[Deprecated]`.
#[derive(Clone, Debug)]
pub struct Marked {
    pub name: String,
    /// Where its name is written, in its own file.
    pub name_span: Span,
    /// The whole declaration, with the doc comment above it.
    pub span: Span,
    pub message: Option<String>,
    /// What `use:` names, if it names a declaration beside this one.
    pub replacement: Option<String>,
    /// Whether switching a use to the replacement can't change what the code means: it
    /// takes the same parameters (types and names, none with a default), returns the same
    /// type, uses the same capabilities, and is no less visible. Each use also has to be in
    /// a file that declares nothing else by the replacement's name (`warnings`).
    pub certain: bool,
    /// Which of the files `marked` was given declares the replacement: 0 is the file
    /// itself, 1 and on the files beside it.
    pub replacement_in: Option<usize>,
}

/// What a declaration is, as far as replacing it goes.
#[derive(Clone, Debug, PartialEq)]
struct Shape {
    /// "function", "type", "field" or "property".
    kind: &'static str,
    /// The types it takes and returns, written out: equal shapes can stand in for each other.
    signature: String,
    public: bool,
    private: bool,
}

fn shape(item: &Item) -> Option<(String, Span, Shape)> {
    let (name, kind, signature) = match &item.kind {
        ItemKind::Function(f) => {
            // Names count, since a call can name its arguments; a default makes the shape
            // unique, since two defaults can differ.
            let params: Vec<String> = f
                .params
                .iter()
                .map(|p| {
                    let ty = p.ty.as_ref().map_or("_".into(), type_str);
                    match &p.default {
                        Some(_) => format!("{ty} {} = default@{}", p.name.name, p.name.span.start),
                        None => format!("{ty} {}", p.name.name),
                    }
                })
                .collect();
            let uses: Vec<&str> = f.uses.iter().map(|u| u.name.as_str()).collect();
            let signature = format!(
                "{}{} <{}>({}) uses {}",
                if f.is_async { "async " } else { "" },
                type_str(&f.ret),
                f.generics.len(),
                params.join(", "),
                uses.join(", ")
            );
            (&f.name, "function", signature)
        }
        ItemKind::Record(r) => (&r.name, "type", String::new()),
        ItemKind::Class(c) => (&c.name, "type", String::new()),
        ItemKind::Enum(e) => (&e.name, "type", String::new()),
        ItemKind::Interface(i) => (&i.name, "type", String::new()),
        ItemKind::Field(f) => (&f.name, "field", type_str(&f.ty)),
        ItemKind::Property(p) => (&p.name, "property", type_str(&p.ty)),
        _ => return None,
    };
    Some((
        name.name.clone(),
        name.span,
        Shape {
            kind,
            signature,
            public: item.public,
            private: item.private,
        },
    ))
}

fn members(item: &Item) -> &[Item] {
    match &item.kind {
        ItemKind::Record(d) => &d.members,
        ItemKind::Class(d) => &d.members,
        ItemKind::Enum(d) => &d.members,
        ItemKind::Interface(d) => &d.members,
        ItemKind::Extend(d) => &d.members,
        _ => &[],
    }
}

/// A string written as a literal, with nothing interpolated.
fn literal(e: &crate::syntax::ast::Expr) -> Option<String> {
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

/// The start of the doc comment above `span`, if it has one: a `///` line right above it,
/// and the ones above that.
fn with_doc(src: &str, span: Span) -> Span {
    let mut start = span.start as usize;
    let before = &src[..start.min(src.len())];
    let mut lines: Vec<&str> = before.split('\n').collect();
    // The text on the declaration's own line before it (indentation) isn't a line above.
    let own = lines.pop().unwrap_or("").len();
    start -= own;
    while let Some(line) = lines.pop() {
        if !line.trim_start().starts_with("///") {
            break;
        }
        start -= line.len() + 1;
    }
    Span {
        start: start as u32,
        end: span.end,
    }
}

/// Reads one `[Deprecated(...)]`: its message and its `use:`, or why it can't be read.
/// What a `[Deprecated]` says: its message, and the name `use:` gives with where it is.
type Read = (Option<String>, Option<(String, Span)>);

fn read(a: &Attribute) -> Result<Read, Box<Diagnostic>> {
    let mut message = None;
    let mut replacement = None;
    for (i, arg) in a.args.iter().enumerate() {
        let bad = |why: &str| {
            Box::new(Diagnostic::error("C0254", format!("this `[Deprecated]` can't be read: {why}"), arg.value.span)
                .with_label("not a string, or not one it takes")
                .with_note("write `[Deprecated]`, `[Deprecated(\"why, and what to use instead\")]`, or add `use: \"NewName\"` to name what replaces it"))
        };
        match &arg.name {
            None if i == 0 => {
                message = Some(literal(&arg.value).ok_or_else(|| {
                    bad("its message has to be a string written out, with nothing in braces")
                })?);
            }
            None => return Err(bad("it takes one message, then `use:`")),
            Some(n) if n.name == "use" && replacement.is_none() => {
                let name = literal(&arg.value)
                    .ok_or_else(|| bad("`use:` takes a name, written as a string"))?;
                replacement = Some((name, arg.value.span));
            }
            Some(n) => return Err(bad(&format!("it has no `{}:`; only `use:`", n.name))),
        }
    }
    Ok((message, replacement))
}

/// The declarations of `file` (parsed from its own text, `src`) marked `[Deprecated]`, and
/// what is wrong with how any attribute of that kind is written. `beside` is the other
/// files of the same namespace, where `use:` may also find what it names.
pub fn marked(file: &File, src: &str, beside: &[&File]) -> (Vec<Marked>, Vec<Diagnostic>) {
    let mut found = Vec::new();
    let mut diags = Vec::new();
    // Top-level declarations, here and beside: what `use:` on one of them may name.
    let mut top: Vec<(String, Shape, usize)> = Vec::new();
    for (k, f) in std::iter::once(file)
        .chain(beside.iter().copied())
        .enumerate()
    {
        for d in &f.decls {
            if let TopDecl::Item(item) = d {
                if let Some((name, _, s)) = shape(item) {
                    top.push((name, s, k));
                }
            }
        }
    }
    let mut look = |item: &Item, siblings: &[(String, Shape, usize)], member: bool| {
        for a in &item.attrs {
            let written = a.path.to_string();
            if written == "Obsolete" || written == "deprecated" {
                let at = a.path.span;
                diags.push(
                    Diagnostic::error(
                        "C0255",
                        format!("Cairn has no `[{written}]`: it is `[Deprecated]`"),
                        at,
                    )
                    .with_label("C#'s word")
                    .with_certain_fix(
                        "write `Deprecated`",
                        vec![Edit {
                            span: at,
                            replacement: "Deprecated".into(),
                        }],
                    ),
                );
            }
        }
        let Some(a) = item
            .attrs
            .iter()
            .find(|a| a.path.to_string() == "Deprecated")
        else {
            return;
        };
        let Some((name, name_span, mine)) = shape(item) else {
            diags.push(
                Diagnostic::error(
                    "C0254",
                    "`[Deprecated]` goes on a function, a method, a type, a field or a property",
                    a.span,
                )
                .with_label("can't be marked"),
            );
            return;
        };
        let (message, wanted) = match read(a) {
            Ok(read) => read,
            Err(d) => {
                diags.push(*d);
                return;
            }
        };
        let mut replacement = None;
        let mut replacement_in = None;
        let mut certain = false;
        if let Some((wanted, at)) = wanted {
            match siblings.iter().find(|(n, _, _)| *n == wanted) {
                None => {
                    diags.push(
                        Diagnostic::error(
                            "C0254",
                            format!("`use:` names `{wanted}`, and nothing beside `{name}` is called that"),
                            at,
                        )
                        .with_label("not found beside it")
                        .with_note(if member {
                            format!("it has to be a member of the same type as `{name}`")
                        } else {
                            "it has to be declared in the same namespace, so that a use of the old name can be switched to it as written".to_string()
                        }),
                    );
                    return;
                }
                Some(_) if wanted == name => {
                    diags.push(
                        Diagnostic::error("C0254", format!("`use:` names `{name}` itself"), at)
                            .with_label("the same declaration"),
                    );
                    return;
                }
                Some((_, theirs, k)) => {
                    certain = theirs.kind == mine.kind
                        && mine.kind != "type"
                        && theirs.signature == mine.signature
                        && !theirs.signature.contains("= default@")
                        && (theirs.public || !mine.public)
                        && (!theirs.private || mine.private);
                    replacement = Some(wanted);
                    replacement_in = Some(*k);
                }
            }
        }
        found.push(Marked {
            name,
            name_span,
            span: with_doc(src, item.span),
            message,
            replacement,
            certain,
            replacement_in,
        });
    };
    let mut on_params = Vec::new();
    for d in &file.decls {
        let TopDecl::Item(item) = d else { continue };
        look(item, &top, false);
        let siblings: Vec<(String, Shape, usize)> = members(item)
            .iter()
            .filter_map(|m| shape(m).map(|(n, _, s)| (n, s, 0)))
            .collect();
        for m in members(item) {
            look(m, &siblings, true);
        }
        // A record's positional field can't be marked yet (decision 0055's Open).
        if let ItemKind::Record(r) = &item.kind {
            for p in &r.params {
                if let Some(a) = p.attrs.iter().find(|a| a.path.to_string() == "Deprecated") {
                    on_params.push(
                        Diagnostic::error(
                            "C0254",
                            "`[Deprecated]` can't mark a record's positional field yet",
                            a.span,
                        )
                        .with_label("not on a field written in the record's parentheses")
                        .with_note("mark the record itself, or declare the field in its body"),
                    );
                }
            }
        }
        // A parameter can't be marked: a caller can't stop passing it.
        if let ItemKind::Function(f) = &item.kind {
            for p in &f.params {
                if let Some(a) = p.attrs.iter().find(|a| a.path.to_string() == "Deprecated") {
                    on_params.push(Diagnostic::error(
                        "C0254",
                        "`[Deprecated]` goes on a function, a method, a type, a field or a property, not a parameter",
                        a.span,
                    ).with_label("a caller can't stop passing it"));
                }
            }
        }
    }
    diags.extend(on_params);
    (found, diags)
}

/// Warning C0253 at each of `uses` (places in the file being checked) of `m`, leaving out
/// uses inside a marked declaration of this file (`inside`):
/// code on its way out may use what is on its way out with it.
pub fn warnings(m: &Marked, uses: &[Span], inside: &[Span], shadowed: bool) -> Vec<Diagnostic> {
    // A file that declares something else by the replacement's name could take the
    // switched call for itself: then switching is a guess.
    let certain = m.certain && !shadowed;
    uses.iter()
        .filter(|u| !inside.iter().any(|s| s.start <= u.start && u.end <= s.end))
        .map(|&u| {
            let message = match &m.message {
                Some(why) if !why.trim().is_empty() => format!("`{}` is deprecated: {}", m.name, why.trim()),
                _ => format!("`{}` is deprecated", m.name),
            };
            let d = Diagnostic::warning("C0253", message, u).with_label("deprecated");
            match &m.replacement {
                Some(r) => {
                    let edits = vec![Edit { span: u, replacement: r.clone() }];
                    let what = format!("use `{r}`");
                    if certain {
                        d.with_certain_fix(what, edits)
                    } else if shadowed && m.certain {
                        d.with_fix(what, edits).with_note(format!(
                            "this file declares something else called `{r}`, which the switched call could mean: check it after switching"
                        ))
                    } else {
                        d.with_fix(what, edits).with_note(format!(
                            "`{r}` doesn't take the same parameters as `{}`, return the same type and use the same capabilities, or is less visible: check the call after switching",
                            m.name
                        ))
                    }
                }
                None => d,
            }
        })
        .collect()
}
