//! What code can reach, read from it without running it (decision 0045, item 8): the
//! chains of calls behind each capability a declaration names in its `uses`, and the places
//! that can stop the program. `cairn why`, `cairn check --emit reach` and the npm package's
//! bundler plugin, which names the chains behind a capability its build doesn't grant
//! (decision 0049), all read it from here.
//!
//! A capability is needed where a function, a method or the entry file declares it with
//! `uses`. `cairn check` holds every call to those clauses (decisions 0048 and 0061), so in a
//! project with no errors what the code says is what it can reach.

use crate::db::{Database, Place};
use crate::diag::{SourceFile, Span};
use crate::ide::Symbol;
use crate::json::{obj, Value};
use crate::syntax::ast::{Expr, ExprKind, File, FnBody, Item, ItemKind, TopDecl};
use crate::syntax::walk;
use std::collections::HashMap;

/// The most places one answer lists: past it, the rest are counted.
const MOST: usize = 200;

/// Who holds a place: the function, method or test it is written in, or the program's
/// own statements.
#[derive(Clone, Debug, PartialEq)]
pub struct Holder {
    /// `Load`, `Catalog.Find`, `test "loads"`, or `the program`.
    pub name: String,
    /// "function", "method", "test", "program" or what else declares it.
    pub kind: &'static str,
    pub path: String,
    /// Where its name is written: callers are found from here. `None` for the program
    /// and a test, which nothing calls.
    pub name_span: Option<Span>,
    pub line: usize,
}

pub struct Reader<'a> {
    db: &'a Database,
    sources: HashMap<String, SourceFile>,
    symbols: HashMap<String, Vec<Symbol>>,
}

impl<'a> Reader<'a> {
    pub fn new(db: &'a Database) -> Self {
        Reader {
            db,
            sources: HashMap::new(),
            symbols: HashMap::new(),
        }
    }

    pub fn line(&mut self, path: &str, at: u32) -> usize {
        let db = self.db;
        self.sources
            .entry(path.to_string())
            .or_insert_with(|| SourceFile::new(path.to_string(), db.text(path).to_string()))
            .line_col(at)
            .0
    }

    pub fn code(&mut self, path: &str, at: u32) -> String {
        let line = self.line(path, at);
        self.sources[path].line_text(line).trim().to_string()
    }

    /// What holds `span` in `path`.
    fn holder(&mut self, path: &str, span: Span) -> Holder {
        let db = self.db;
        let symbols = self
            .symbols
            .entry(path.to_string())
            .or_insert_with(|| db.view(path).ide().symbols());
        let inside = |s: &Symbol| s.span.start <= span.start && span.end <= s.span.end;
        let mut found: Option<(String, &'static str, Span)> = None;
        if let Some(top) = symbols.iter().find(|s| inside(s) && s.kind != "variable") {
            found = Some((top.name.clone(), top.kind, top.name_span));
            if let Some(member) = top.children.iter().find(|c| inside(c)) {
                found = Some((
                    format!("{}.{}", top.name, member.name),
                    member.kind,
                    member.name_span,
                ));
            }
        }
        match found {
            Some((name, "test", _)) => Holder {
                line: self.line(path, span.start),
                name: format!("test \"{name}\""),
                kind: "test",
                path: path.to_string(),
                name_span: None,
            },
            Some((name, kind, at)) => Holder {
                line: self.line(path, at.start),
                name,
                kind,
                path: path.to_string(),
                name_span: Some(at),
            },
            None => Holder {
                line: self.line(path, span.start),
                name: "the program".into(),
                kind: "program",
                path: path.to_string(),
                name_span: None,
            },
        }
    }

    /// Every place that mentions the declaration named at `at` in `path`.
    fn uses(&self, path: &str, at: u32) -> Vec<Place> {
        if self.db.in_project(path) {
            self.db.references(path, at, false)
        } else {
            self.db
                .view(path)
                .ide()
                .references(at, false)
                .into_iter()
                .map(|span| Place {
                    path: path.to_string(),
                    span,
                })
                .collect()
        }
    }
}

/// A declaration that names a capability in its `uses`.
pub struct Need {
    pub capability: String,
    pub holder: Holder,
    /// The JavaScript module an `extern` binds, if it binds one: code that can do whatever
    /// the host can, whatever the `uses` says (decision 0068, item 10).
    pub module: Option<String>,
}

impl Need {
    /// The declaration's line in `cairn why`: what it is, where, and what it uses.
    pub fn line(&self) -> String {
        let binds = self.module.as_ref().map_or(String::new(), |m| {
            format!(", and binds the JavaScript module `{m}`, which can do whatever the host can")
        });
        format!(
            "{} ({}:{}) uses {}{binds}",
            self.holder.name, self.holder.path, self.holder.line, self.capability
        )
    }
}

fn needs_of(path: &str, file: &File, r: &mut Reader) -> Vec<Need> {
    let mut out = Vec::new();
    let item =
        |it: &Item, owner: Option<(&str, Option<&String>)>, out: &mut Vec<Need>, r: &mut Reader| {
            let (f, module) = match &it.kind {
                ItemKind::Function(f) => (f, None),
                // An `extern`'s module, or its `extern class`'s.
                ItemKind::Extern(f) => {
                    let own = crate::check::externs::read(&it.attrs, f, &mut Vec::new())
                        .and_then(|e| e.module);
                    (f, own.or_else(|| owner.and_then(|(_, m)| m.cloned())))
                }
                _ => return,
            };
            let owner = owner.map(|(o, _)| o);
            for u in &f.uses {
                let name = match owner {
                    Some(o) => format!("{o}.{}", f.name.name),
                    None => f.name.name.clone(),
                };
                out.push(Need {
                    capability: u.name.clone(),
                    module: module.clone(),
                    holder: Holder {
                        line: r.line(path, f.name.span.start),
                        name,
                        kind: if owner.is_some() {
                            "method"
                        } else {
                            "function"
                        },
                        path: path.to_string(),
                        name_span: Some(f.name.span),
                    },
                });
            }
        };
    for d in &file.decls {
        match d {
            TopDecl::Uses(caps, span) => {
                for c in caps {
                    out.push(Need {
                        capability: c.name.clone(),
                        module: None,
                        holder: Holder {
                            line: r.line(path, span.start),
                            name: "the program".into(),
                            kind: "program",
                            path: path.to_string(),
                            name_span: None,
                        },
                    });
                }
            }
            TopDecl::Item(it) => {
                item(it, None, &mut out, r);
                let (name, members) = match &it.kind {
                    ItemKind::Record(d) => (d.name.name.clone(), &d.members),
                    ItemKind::Class(d) => (d.name.name.clone(), &d.members),
                    ItemKind::Enum(d) => (d.name.name.clone(), &d.members),
                    ItemKind::Interface(d) => (d.name.name.clone(), &d.members),
                    ItemKind::Extend(d) => {
                        (crate::syntax::outline::type_str(&d.target), &d.members)
                    }
                    _ => continue,
                };
                // An `extern class`'s members bind the module its own `[Js(...)]` names.
                let host = match &it.kind {
                    ItemKind::Class(_) => {
                        crate::check::externs::read_host(&it.attrs, &mut Vec::new()).module
                    }
                    _ => None,
                };
                for m in members {
                    item(m, Some((&name, host.as_ref())), &mut out, r);
                }
            }
            _ => {}
        }
    }
    out
}

/// A holder and the chains of calls that reach it, each ending where nothing calls on.
pub struct Chain {
    pub holder: Holder,
    pub from: Vec<Chain>,
}

/// The chains that reach `h`, never going round a loop. `budget` counts the places listed,
/// so one answer stays readable however tangled the calls.
fn chains(
    h: &Holder,
    r: &mut Reader,
    seen: &mut Vec<(String, u32)>,
    budget: &mut usize,
) -> Vec<Chain> {
    let Some(at) = h.name_span else {
        return Vec::new();
    };
    let key = (h.path.clone(), at.start);
    if seen.contains(&key) {
        return Vec::new();
    }
    seen.push(key);
    let mut callers: Vec<Holder> = Vec::new();
    for p in r.uses(&h.path, at.start) {
        let c = r.holder(&p.path, p.span);
        // A place that is the holder's own name declares it (a method implementing an
        // interface's, say): it calls nothing.
        let declares = c.path == p.path && c.name_span == Some(p.span);
        if !declares && !callers.contains(&c) && !(c.path == h.path && c.name_span == h.name_span) {
            callers.push(c);
        }
    }
    let mut out = Vec::new();
    for c in callers {
        if *budget == 0 {
            out.push(Chain {
                holder: Holder {
                    name: "more not shown".into(),
                    kind: "more",
                    name_span: None,
                    ..c
                },
                from: Vec::new(),
            });
            break;
        }
        *budget -= 1;
        // Back round a loop of calls: said so, and not taken for where a chain starts.
        let looped = c
            .name_span
            .is_some_and(|s| seen.contains(&(c.path.clone(), s.start)));
        if looped {
            out.push(Chain {
                holder: Holder { kind: "loop", ..c },
                from: Vec::new(),
            });
            continue;
        }
        let from = chains(&c, r, seen, budget);
        out.push(Chain { holder: c, from });
    }
    seen.pop();
    out
}

pub fn chain_json(c: &Chain) -> Value {
    obj([
        ("name", c.holder.name.as_str().into()),
        ("kind", c.holder.kind.into()),
        ("file", c.holder.path.as_str().into()),
        ("line", c.holder.line.into()),
        (
            "reachedFrom",
            c.from.iter().map(chain_json).collect::<Vec<_>>().into(),
        ),
    ])
}

pub fn chain_text(c: &Chain, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    let line = match c.holder.kind {
        "more" => format!("{pad}← … more not shown\n"),
        "loop" => format!(
            "{pad}← {} ({}:{}), back round a loop of calls\n",
            c.holder.name, c.holder.path, c.holder.line
        ),
        _ => format!(
            "{pad}← {} ({}:{})\n",
            c.holder.name, c.holder.path, c.holder.line
        ),
    };
    out.push_str(&line);
    for f in &c.from {
        chain_text(f, depth + 1, out);
    }
}

/// Where the chains end: the program, the tests, and what nothing in the project calls.
pub fn roots(c: &Chain, out: &mut Vec<String>) {
    // A loop and a cut-off list end a chain without starting one.
    if c.from.is_empty() && !matches!(c.holder.kind, "loop" | "more") {
        let r = match c.holder.kind {
            "program" | "test" => c.holder.name.clone(),
            _ => format!("{} (nothing here calls it)", c.holder.name),
        };
        if !out.contains(&r) {
            out.push(r);
        }
    }
    for f in &c.from {
        roots(f, out);
    }
}

/// Each capability the code declares, with what declares it and the chains that reach it.
pub fn capabilities(
    db: &Database,
    files: &[String],
    only: Option<&str>,
) -> Vec<(Need, Vec<Chain>)> {
    let mut r = Reader::new(db);
    let mut out = Vec::new();
    let mut budget = MOST;
    for path in files {
        let text = db.text(path);
        if !text.contains("uses") {
            continue;
        }
        let file = crate::syntax::parse_file(&text).0;
        for need in needs_of(path, &file, &mut r) {
            if only.is_some_and(|c| c != need.capability) {
                continue;
            }
            let mut seen = Vec::new();
            let from = chains(&need.holder, &mut r, &mut seen, &mut budget);
            out.push((need, from));
        }
    }
    out
}

/// A place that can stop the program, of the three kinds the pull-request summary counts:
/// `Unwrap()`, `[]` and `panic`.
pub fn sites_in(e: &Expr, path: &str, r: &mut Reader, out: &mut Vec<Value>) {
    let kind = match &e.kind {
        ExprKind::Index { .. } => Some("[]"),
        ExprKind::Call { callee, .. } => match &callee.kind {
            ExprKind::Field { name, .. } if name.name == "Unwrap" => Some("Unwrap"),
            ExprKind::Name(n) if n.name == "panic" => Some("panic"),
            _ => None,
        },
        _ => None,
    };
    if let Some(kind) = kind {
        out.push(obj([
            ("kind", kind.into()),
            ("file", path.into()),
            ("line", r.line(path, e.span.start).into()),
            ("code", r.code(path, e.span.start).into()),
        ]));
    }
    walk::children(e, &mut |c| sites_in(c, path, r, out));
}

pub fn item_sites(it: &Item, path: &str, r: &mut Reader, out: &mut Vec<Value>) {
    let expr = |e: &Expr, r: &mut Reader, out: &mut Vec<Value>| sites_in(e, path, r, out);
    match &it.kind {
        ItemKind::Function(f) => match &f.body {
            Some(FnBody::Expr(e)) => expr(e, r, out),
            Some(FnBody::Block(b)) => walk::block_children(b, &mut |e| sites_in(e, path, r, out)),
            None => {}
        },
        // A test that stops on a wrong value is doing its job.
        ItemKind::Test(_) => {}
        ItemKind::Constructor(c) => {
            walk::block_children(&c.body, &mut |e| sites_in(e, path, r, out))
        }
        ItemKind::Property(p) => expr(&p.body, r, out),
        ItemKind::Field(f) => {
            if let Some(e) = &f.init {
                expr(e, r, out);
            }
        }
        ItemKind::Record(d) => d.members.iter().for_each(|m| item_sites(m, path, r, out)),
        ItemKind::Class(d) => d.members.iter().for_each(|m| item_sites(m, path, r, out)),
        ItemKind::Enum(d) => d.members.iter().for_each(|m| item_sites(m, path, r, out)),
        ItemKind::Extend(d) => d.members.iter().for_each(|m| item_sites(m, path, r, out)),
        _ => {}
    }
}

/// Why a build that grants only `granted` can't take a program whose module declares it
/// uses `uses` (decision 0049): `None` if everything is granted, or the message, naming
/// each capability left out, every declaration of it in `files`, and the chains of calls
/// that reach each one, as `cairn why` prints them. `how` is the help line: where to grant.
pub fn refused(
    db: &Database,
    files: &[String],
    uses: &[String],
    granted: &[String],
    how: &dyn Fn(&[String]) -> String,
) -> Option<String> {
    let missing: Vec<String> = uses
        .iter()
        .filter(|c| !granted.iter().any(|g| crate::testing::covers(g, c)))
        .cloned()
        .collect();
    if missing.is_empty() {
        return None;
    }
    let quoted: Vec<String> = missing.iter().map(|c| format!("`{c}`")).collect();
    let listed = match quoted.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    };
    let mut out = format!("this program uses {listed}, which the build doesn't grant\n");
    for capability in &missing {
        for (need, from) in capabilities(db, files, Some(capability)) {
            out.push_str(&format!("\n{}\n", need.line()));
            if from.is_empty() && need.holder.kind != "program" {
                out.push_str("  (nothing here calls it)\n");
            }
            for c in &from {
                chain_text(c, 1, &mut out);
            }
        }
    }
    out.push_str(&format!("\nhelp: {}\n", how(&missing)));
    Some(out)
}
