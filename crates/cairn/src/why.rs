//! `cairn why <Capability>`: the chains of calls behind a capability, and `cairn check
//! --emit reach`: what a project can reach, which the GitHub Action compares between a pull
//! request and its base (decision 0045, item 8). All of it is read from the code, without
//! running anything.
//!
//! A capability is needed where a function, a method or the entry file declares it with
//! `uses`. `cairn check` holds every call to those clauses (decisions 0048 and 0061), so in a
//! project with no errors what the code says is what it can reach.

use crate::json::{obj, Value};
use crate::{CheckOptions, Outcome};
use cairn_compiler::db::{Database, Place};
use cairn_compiler::diag::{SourceFile, Span};
use cairn_compiler::ide::Symbol;
use cairn_compiler::syntax::ast::{Expr, ExprKind, File, FnBody, Item, ItemKind, TopDecl};
use cairn_compiler::syntax::walk;
use std::collections::HashMap;

/// The most places one answer lists: past it, the rest are counted.
const MOST: usize = 200;

/// The files of what was named, read into a database: a project whole, or one file.
struct Loaded {
    db: Database,
    files: Vec<String>,
    /// For each file, whether it is a project's test file.
    tests: Vec<String>,
}

fn load(paths: &[String]) -> Result<Loaded, String> {
    let mut o = CheckOptions {
        files: paths.to_vec(),
        ..CheckOptions::default()
    };
    o.find_project()?;
    if o.files.is_empty() {
        return Err(
            "name a `.crn` file or a project's folder (there is no `cairn.toml` here)".into(),
        );
    }
    let mut db = Database::new();
    let mut files = o.files.clone();
    files.extend(o.also.iter().cloned());
    let mut tests = Vec::new();
    if let Some(layout) = &o.layout {
        // The whole project, whichever of its files was named.
        files = layout.members.iter().map(|m| m.path.clone()).collect();
        tests = layout
            .members
            .iter()
            .filter(|m| m.role == cairn_compiler::project::Role::Test)
            .map(|m| m.path.clone())
            .collect();
        db.set_project(layout.clone());
    }
    for f in &files {
        let text = std::fs::read_to_string(f).map_err(|e| format!("can't read {f}: {e}"))?;
        db.set_file(f, text);
    }
    Ok(Loaded { db, files, tests })
}

/// Who holds a place: the function, method or test it is written in, or the program's
/// own statements.
#[derive(Clone, Debug, PartialEq)]
struct Holder {
    /// `Load`, `Catalog.Find`, `test "loads"`, or `the program`.
    name: String,
    /// "function", "method", "test", "program" or what else declares it.
    kind: &'static str,
    path: String,
    /// Where its name is written: callers are found from here. `None` for the program
    /// and a test, which nothing calls.
    name_span: Option<Span>,
    line: usize,
}

struct Reader<'a> {
    db: &'a Database,
    sources: HashMap<String, SourceFile>,
    symbols: HashMap<String, Vec<Symbol>>,
}

impl<'a> Reader<'a> {
    fn new(db: &'a Database) -> Self {
        Reader {
            db,
            sources: HashMap::new(),
            symbols: HashMap::new(),
        }
    }

    fn line(&mut self, path: &str, at: u32) -> usize {
        let db = self.db;
        self.sources
            .entry(path.to_string())
            .or_insert_with(|| SourceFile::new(path.to_string(), db.text(path).to_string()))
            .line_col(at)
            .0
    }

    fn code(&mut self, path: &str, at: u32) -> String {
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
struct Need {
    capability: String,
    holder: Holder,
}

fn needs_of(path: &str, file: &File, r: &mut Reader) -> Vec<Need> {
    let mut out = Vec::new();
    let item = |it: &Item, owner: Option<&str>, out: &mut Vec<Need>, r: &mut Reader| {
        let f = match &it.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => f,
            _ => return,
        };
        for u in &f.uses {
            let name = match owner {
                Some(o) => format!("{o}.{}", f.name.name),
                None => f.name.name.clone(),
            };
            out.push(Need {
                capability: u.name.clone(),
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
                    ItemKind::Extend(d) => (
                        cairn_compiler::syntax::outline::type_str(&d.target),
                        &d.members,
                    ),
                    _ => continue,
                };
                for m in members {
                    item(m, Some(&name), &mut out, r);
                }
            }
            _ => {}
        }
    }
    out
}

/// A holder and the chains of calls that reach it, each ending where nothing calls on.
struct Chain {
    holder: Holder,
    from: Vec<Chain>,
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

fn chain_json(c: &Chain) -> Value {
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

fn chain_text(c: &Chain, depth: usize, out: &mut String) {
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
fn roots(c: &Chain, out: &mut Vec<String>) {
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
fn capabilities(l: &Loaded, only: Option<&str>) -> Vec<(Need, Vec<Chain>)> {
    let mut r = Reader::new(&l.db);
    let mut out = Vec::new();
    let mut budget = MOST;
    for path in &l.files {
        let text = l.db.text(path);
        if !text.contains("uses") {
            continue;
        }
        let file = cairn_compiler::syntax::parse_file(&text).0;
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

/// `cairn why <Capability> [path...] [--format json]`.
pub fn why_command(args: &[String]) -> Outcome {
    let mut json = false;
    let mut capability = None;
    let mut paths = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--format" => match it.next().map(String::as_str) {
                Some("json") => json = true,
                Some("text") => json = false,
                other => {
                    return Outcome::fail(format!(
                        "error: `--format` takes `text` or `json`, not `{}`\n",
                        other.unwrap_or("")
                    ))
                }
            },
            flag if flag.starts_with('-') => {
                return Outcome::fail(format!("error: unknown option `{flag}`\n"))
            }
            name if capability.is_none() => capability = Some(name.to_string()),
            path => paths.push(path.to_string()),
        }
    }
    let Some(capability) = capability else {
        return Outcome::fail(
            "error: name a capability: `cairn why Net`, `cairn why Llm src/`\n".into(),
        );
    };
    let loaded = match load(&paths) {
        Ok(l) => l,
        Err(why) => return Outcome::fail(format!("error: {why}\n")),
    };
    let found = capabilities(&loaded, Some(&capability));
    if json {
        let needs: Vec<Value> = found
            .iter()
            .map(|(n, from)| {
                obj([
                    ("name", n.holder.name.as_str().into()),
                    ("kind", n.holder.kind.into()),
                    ("file", n.holder.path.as_str().into()),
                    ("line", n.holder.line.into()),
                    (
                        "reachedFrom",
                        from.iter().map(chain_json).collect::<Vec<_>>().into(),
                    ),
                ])
            })
            .collect();
        let v = obj([
            ("capability", capability.as_str().into()),
            ("needs", needs.into()),
        ]);
        return Outcome::ok(v.to_json() + "\n");
    }
    if found.is_empty() {
        // `cairn why net`: capabilities are written as types are, `Net`.
        let all = capabilities(&loaded, None);
        let near = all
            .iter()
            .map(|(n, _)| n.capability.as_str())
            .find(|c| c.eq_ignore_ascii_case(&capability));
        let hint = near.map_or(String::new(), |c| format!(" Did you mean `{c}`?"));
        return Outcome::ok(format!(
            "Nothing here declares `uses {capability}`, so nothing needs it.{hint}\n"
        ));
    }
    let mut out = String::new();
    let n = found.len();
    out.push_str(&format!(
        "{capability} is declared by {n} {}:\n",
        if n == 1 {
            "declaration"
        } else {
            "declarations"
        }
    ));
    for (need, from) in &found {
        out.push_str(&format!(
            "\n{} ({}:{}) uses {capability}\n",
            need.holder.name, need.holder.path, need.holder.line
        ));
        if from.is_empty() && need.holder.kind != "program" {
            out.push_str("  (nothing here calls it)\n");
        }
        for c in from {
            chain_text(c, 1, &mut out);
        }
    }
    Outcome::ok(out)
}

/// A place that can stop the program, of the three kinds the pull-request summary counts:
/// `Unwrap()`, `[]` and `panic`.
fn sites_in(e: &Expr, path: &str, r: &mut Reader, out: &mut Vec<Value>) {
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

fn item_sites(it: &Item, path: &str, r: &mut Reader, out: &mut Vec<Value>) {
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

/// `cairn check --emit reach`: what the code can reach, as JSON. The GitHub Action
/// compares a pull request's with its base's.
pub fn emit_reach(paths: &[String]) -> Outcome {
    let loaded = match load(paths) {
        Ok(l) => l,
        Err(why) => return Outcome::fail(format!("error: {why}\n")),
    };
    let mut caps: Vec<(String, Value)> = Vec::new();
    for (need, from) in capabilities(&loaded, None) {
        let mut ends = Vec::new();
        for c in &from {
            roots(c, &mut ends);
        }
        let entry = obj([
            ("name", need.holder.name.as_str().into()),
            ("file", need.holder.path.as_str().into()),
            ("line", need.holder.line.into()),
            (
                "reachedFrom",
                ends.into_iter().map(Value::from).collect::<Vec<_>>().into(),
            ),
        ]);
        match caps.iter_mut().find(|(c, _)| *c == need.capability) {
            Some((_, Value::Arr(list))) => list.push(entry),
            _ => caps.push((need.capability.clone(), Value::Arr(vec![entry]))),
        }
    }
    let mut r = Reader::new(&loaded.db);
    let mut sites = Vec::new();
    let mut holes = Vec::new();
    for path in &loaded.files {
        let in_test = loaded.tests.contains(path);
        let file = cairn_compiler::syntax::parse_file(&loaded.db.text(path)).0;
        let mut here = Vec::new();
        for d in &file.decls {
            match d {
                TopDecl::Item(it) => item_sites(it, path, &mut r, &mut here),
                TopDecl::Stmt(s) => {
                    walk::stmt_children(s, &mut |e| sites_in(e, path, &mut r, &mut here))
                }
                _ => {}
            }
        }
        // A test that stops on a wrong value is doing its job: tests' sites aren't counted.
        if !in_test {
            sites.extend(here);
        }
        for d in loaded.db.diagnostics(path).iter() {
            if d.code == "C0231" {
                holes.push(obj([
                    ("file", path.as_str().into()),
                    ("line", r.line(path, d.span.start).into()),
                    ("code", r.code(path, d.span.start).into()),
                ]));
            }
        }
    }
    let interface = match crate::project::root_above(std::path::Path::new(
        paths.first().map_or(".", String::as_str),
    )) {
        Some(root) => crate::project::load(&root)
            .and_then(|found| {
                crate::project::interface_text(&found, &[], false, &|p| {
                    std::fs::read_to_string(p).ok()
                })
            })
            .unwrap_or_default(),
        None => String::new(),
    };
    let v = obj([
        ("capabilities", Value::Obj(caps)),
        ("sites", sites.into()),
        ("holes", holes.into()),
        ("interface", interface.into()),
    ]);
    Outcome::ok(v.to_json() + "\n")
}
