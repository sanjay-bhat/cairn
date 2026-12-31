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
use crate::syntax::ast::{Expr, ExprKind, File, FnBody, Ident, Item, ItemKind, TopDecl};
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
    /// "function", "method", "test", "eval", "program" or what else declares it.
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
    /// Who calls each `From` by a `?`, by its file and where its name is written.
    conversions: Option<HashMap<(String, u32), Vec<Holder>>>,
}

impl<'a> Reader<'a> {
    /// Whether the member called at `name` is the `Unwrap` that stops the program, and not one
    /// of the program's own.
    fn unwraps(&self, path: &str, name: &Ident) -> bool {
        name.name == "Unwrap" && !self.db.analysis(path).types.is_own(name.span)
    }

    pub fn new(db: &'a Database) -> Self {
        Reader {
            db,
            sources: HashMap::new(),
            symbols: HashMap::new(),
            conversions: None,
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
            // A field's initialiser runs when its class is made, so it is held by the class:
            // what reaches it is whoever names the class, not whoever reads the field.
            if let Some(member) = top.children.iter().find(|c| inside(c) && c.kind != "field") {
                found = Some((
                    format!("{}.{}", top.name, member.name),
                    member.kind,
                    member.name_span,
                ));
            }
        }
        match found {
            Some((name, kind @ ("test" | "eval"), _)) => Holder {
                line: self.line(path, span.start),
                name: format!("{kind} \"{name}\""),
                kind,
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

    /// Who calls the `From` named at `at` in `path` by a `?`, in the files a question about
    /// `path` covers.
    fn converted(&mut self, path: &str, at: u32) -> Vec<Holder> {
        if self.conversions.is_none() {
            let (files, _) = self.db.covered(path);
            let mut by: HashMap<(String, u32), Vec<Holder>> = HashMap::new();
            for file in &files {
                for (mark, from) in &self.db.analysis(file).conversions {
                    // The standard library's are past every file of the project.
                    let Some(there) = files.get(from.file()) else {
                        continue;
                    };
                    let Some(name) = self.holder(there, from.local()).name_span else {
                        continue;
                    };
                    let who = self.holder(file, mark.local());
                    by.entry((there.clone(), name.start)).or_default().push(who);
                }
            }
            self.conversions = Some(by);
        }
        let by = self.conversions.as_ref();
        by.and_then(|by| by.get(&(path.to_string(), at)).cloned())
            .unwrap_or_default()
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
    /// The capability that was asked about, where `capability` is a narrower one.
    pub narrower: Option<String>,
}

impl Need {
    /// The declaration's line in `cairn why`: what it is, where, and what it uses.
    pub fn line(&self) -> String {
        let binds = self.module.as_ref().map_or(String::new(), |m| {
            format!(", and binds the JavaScript module `{m}`, which can do whatever the host can")
        });
        let than = (self.narrower.as_ref()).map_or(String::new(), |n| format!(", a narrower {n}"));
        format!(
            "{} ({}:{}) uses {}{than}{binds}",
            self.holder.name, self.holder.path, self.holder.line, self.capability
        )
    }
}

/// What a module that the file at `path` binds is called to whoever hands it over: a package's
/// own `shapes` is `package:charts/shapes` (decision 0146).
fn handed_as(db: &Database, path: &str, module: String) -> String {
    let Some(layout) = db.layout() else {
        return module;
    };
    let package = (layout.index(path)).map_or(0, |i| layout.members[i].package);
    layout.module_of(package, &module)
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
                    narrower: None,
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
                        narrower: None,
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
                let Some((name, members)) = members_of(it) else {
                    continue;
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

/// The name of a type, or of what an `extend` is for, and its members.
fn members_of(it: &Item) -> Option<(String, &[Item])> {
    Some(match &it.kind {
        ItemKind::Record(d) => (d.name.name.clone(), &d.members),
        ItemKind::Class(d) => (d.name.name.clone(), &d.members),
        ItemKind::Enum(d) => (d.name.name.clone(), &d.members),
        ItemKind::Interface(d) => (d.name.name.clone(), &d.members),
        ItemKind::Extend(d) => (crate::syntax::outline::type_str(&d.target), &d.members),
        _ => return None,
    })
}

/// The capabilities a file declares, each with what it is narrower than.
pub fn declared_in(file: &File) -> Vec<(String, String)> {
    let all = file.decls.iter();
    all.filter_map(|d| match d {
        TopDecl::Capability(c) => Some((c.name.name.clone(), c.parent.name.clone())),
        _ => None,
    })
    .collect()
}

/// The capabilities that some files declare. A function may say one of them in place of the
/// one it is narrower than (decision 0146), so whoever asks about `Net` is to hear of both.
pub struct Declared(Vec<(String, String)>);

impl Declared {
    pub fn of(db: &Database, files: &[String]) -> Self {
        let mut all = Vec::new();
        for path in files {
            let text = db.text(path);
            if text.contains("capability") {
                all.extend(declared_in(&crate::syntax::parse_file(&text).0));
            }
        }
        Declared(all)
    }

    /// What `capability` was declared narrower than.
    pub fn parent(&self, capability: &str) -> Option<&str> {
        let found = self.0.iter().find(|(name, _)| name == capability);
        found.map(|(_, parent)| parent.as_str())
    }

    /// Whether whoever has `capability` can do some of what `wide` is: it is that one, one of
    /// its own (`Fs.Read` of `Fs`), or one declared narrower than either.
    fn is_some_of(&self, capability: &str, wide: &str) -> bool {
        let mut at = capability;
        // A capability declared narrower than itself, by way of others, is an error of its
        // own, and this is asked of code with errors too.
        for _ in 0..=self.0.len() {
            let below = at.strip_prefix(wide);
            if below.is_some_and(|rest| rest.is_empty() || rest.starts_with('.')) {
                return true;
            }
            match self.parent(at) {
                Some(parent) => at = parent,
                None => return false,
            }
        }
        false
    }
}

/// Each capability that a function, a method, an interface or an `extern` of a file says it
/// uses, with that one's name (`Orders.Find` for a method).
pub fn uses_in(file: &File) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut of = |it: &Item, owner: Option<&str>| {
        if let ItemKind::Function(f) | ItemKind::Extern(f) = &it.kind {
            let name = owner.map_or(f.name.name.clone(), |o| format!("{o}.{}", f.name.name));
            // `uses Nothing` says that there is none.
            let some = f.uses.iter().filter(|u| u.name != "Nothing");
            out.extend(some.map(|u| (u.name.clone(), name.clone())));
        }
    };
    for d in &file.decls {
        let TopDecl::Item(it) = d else { continue };
        of(it, None);
        if let Some((name, members)) = members_of(it) {
            members.iter().for_each(|m| of(m, Some(&name)));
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
    let mut out = Vec::new();
    for c in callers(h, r) {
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
            "calledBy",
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
            "program" | "test" | "eval" => c.holder.name.clone(),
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

/// Each capability the code declares, with what declares it and the chains that reach it. Of
/// `only`, those that declare it or a narrower one.
pub fn capabilities(
    db: &Database,
    files: &[String],
    only: Option<&str>,
) -> Vec<(Need, Vec<Chain>)> {
    let mut r = Reader::new(db);
    let mut out = Vec::new();
    let mut budget = MOST;
    let declared = only.map(|_| Declared::of(db, files));
    for path in files {
        let text = db.text(path);
        if !text.contains("uses") {
            continue;
        }
        let file = crate::syntax::parse_file(&text).0;
        for mut need in needs_of(path, &file, &mut r) {
            need.module = need.module.map(|m| handed_as(db, path, m));
            if let (Some(wide), Some(declared)) = (only, &declared) {
                if !declared.is_some_of(&need.capability, wide) {
                    continue;
                }
                need.narrower = (need.capability != wide).then(|| wide.to_string());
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
            ExprKind::Field { name, .. } if r.unwraps(path, name) => Some("Unwrap"),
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
        ItemKind::Test(_) | ItemKind::Eval(_) => {}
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
    parents: &crate::check::ty::Declared,
    granted: &[String],
    how: &dyn Fn(&[String]) -> String,
) -> Option<String> {
    let missing: Vec<String> = uses
        .iter()
        .filter(|c| !crate::testing::granted_with(parents, granted, c))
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

/// `Http`'s functions that send a request out.
const OUT: &[&str] = &["Get", "Post", "Put", "Patch", "Delete", "Send", "Stream"];

/// An expression and everything inside it, each handed to `f`.
fn deep<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr)) {
    f(e);
    walk::children(e, &mut |c| deep(c, f));
}

/// The expressions of an item's code, each with everything inside it.
pub(crate) fn item_exprs<'a>(it: &'a Item, f: &mut dyn FnMut(&'a Expr)) {
    match &it.kind {
        ItemKind::Function(fd) => match &fd.body {
            Some(FnBody::Expr(e)) => deep(e, f),
            Some(FnBody::Block(b)) => walk::block_children(b, &mut |e| deep(e, f)),
            None => {}
        },
        ItemKind::Constructor(c) => walk::block_children(&c.body, &mut |e| deep(e, f)),
        ItemKind::Property(p) => deep(&p.body, f),
        ItemKind::Field(fd) => {
            if let Some(e) = &fd.init {
                deep(e, f);
            }
        }
        ItemKind::Record(d) => d.members.iter().for_each(|m| item_exprs(m, f)),
        ItemKind::Class(d) => d.members.iter().for_each(|m| item_exprs(m, f)),
        ItemKind::Enum(d) => d.members.iter().for_each(|m| item_exprs(m, f)),
        ItemKind::Extend(d) => d.members.iter().for_each(|m| item_exprs(m, f)),
        _ => {}
    }
}

/// `Http.Get`: the member's name, when `callee` is `Http.<name>`.
fn http_member(callee: &Expr) -> Option<&str> {
    // `Http.Get`, and the same written with its namespace: `Std.Http.Http.Get`.
    let ExprKind::Field { base, name } = &callee.kind else {
        return None;
    };
    // Only the namespace's own two spellings: a field called `Http` on a value of the
    // program's own (`client.Http.Get`) is no request out (the second review).
    let namespace = match &base.kind {
        ExprKind::Name(b) => b.name == "Http",
        ExprKind::Field {
            base: std_http,
            name: b,
        } => {
            b.name == "Http"
                && matches!(&std_http.kind, ExprKind::Field { base: s, name: h }
                    if h.name == "Http" && matches!(&s.kind, ExprKind::Name(n) if n.name == "Std"))
        }
        _ => false,
    };
    namespace.then_some(name.name.as_str())
}

/// Every `extern` a file declares, a class's and an `extend` block's members among them,
/// each with the name a holder of it has (`Pic.Rotate`) and the module it binds.
/// One binding: the name a holder of it has, its declaration, the module it binds, and the
/// name its JavaScript has there (`[Js("rotate")]`), which a pull request can change.
type Binding<'f> = (
    String,
    &'f crate::syntax::ast::FnDecl,
    Option<String>,
    String,
);

fn externs_in(file: &File) -> Vec<Binding<'_>> {
    let mut out = Vec::new();
    for d in &file.decls {
        let TopDecl::Item(it) = d else { continue };
        if let ItemKind::Extern(f) = &it.kind {
            let bind = crate::check::externs::read(&it.attrs, f, &mut Vec::new());
            let js = bind.as_ref().map_or(String::new(), |b| b.js.clone());
            out.push((f.name.name.clone(), f, bind.and_then(|e| e.module), js));
        }
        let (owner, members) = match &it.kind {
            ItemKind::Record(d) => (d.name.name.clone(), &d.members),
            ItemKind::Class(d) => (d.name.name.clone(), &d.members),
            ItemKind::Enum(d) => (d.name.name.clone(), &d.members),
            ItemKind::Interface(d) => (d.name.name.clone(), &d.members),
            ItemKind::Extend(d) => (crate::syntax::outline::type_str(&d.target), &d.members),
            _ => continue,
        };
        let host = match &it.kind {
            ItemKind::Class(_) => {
                crate::check::externs::read_host(&it.attrs, &mut Vec::new()).module
            }
            _ => None,
        };
        for m in members {
            if let ItemKind::Extern(f) = &m.kind {
                let bind = crate::check::externs::read(&m.attrs, f, &mut Vec::new());
                let js = bind.as_ref().map_or(String::new(), |b| b.js.clone());
                out.push((
                    format!("{owner}.{}", f.name.name),
                    f,
                    bind.and_then(|e| e.module).or_else(|| host.clone()),
                    js,
                ));
            }
        }
    }
    out
}

/// Where a declaration is: its file, and where its name is written.
type Key = (String, u32);

fn key_of(h: &Holder) -> Option<Key> {
    h.name_span.map(|s| (h.path.clone(), s.start))
}

/// What crosses the program's edge, in and out, each with the chains of calls that reach it
/// (decision 0087, `cairn check --emit wire`): requests out, with what their bodies are
/// written from and their responses read as in the function that makes them; what a server
/// takes and answers, read from its handler and from what the handler calls; and every
/// `extern`, a class's members among them. Tests aren't the program, and aren't read.
///
/// What a call is, is taken from what it resolves to, not from how it is spelled: a
/// handler is found by its declaration (two handlers of one name in two namespaces are
/// two), and a type is the checker's (milestone 7's review found each read from the text).
pub fn wire(db: &Database, files: &[String], tests: &[String]) -> Value {
    let mut r = Reader::new(db);
    let mut budget = MOST;
    // Each type read from a body (`x.Json<T>()`) or written into one (`Body.Json(value)`,
    // `Response.Json(value)`), as a place code rests on: its kind, and the type as its code.
    let mut shapes: Vec<Rest> = Vec::new();
    // (call, text of what it is sent to, where, its holder)
    let mut outs: Vec<(String, String, String, usize, Holder)> = Vec::new();
    // (the handler as written, its declaration if it names one, where, the holder of the call)
    let mut serves: Vec<(String, Option<Key>, String, usize, Holder)> = Vec::new();
    let mut externs: Vec<Value> = Vec::new();
    for path in files.iter().filter(|p| !tests.contains(p)) {
        let text = db.text(path).to_string();
        let file = crate::syntax::parse_file(&text).0;
        let view = db.view(path);
        let slice = |s: Span| {
            text.get(s.start as usize..s.end as usize)
                .unwrap_or("")
                .to_string()
        };
        for (name, f, module, js) in externs_in(&file) {
            let holder = Holder {
                line: r.line(path, f.name.span.start),
                name: name.clone(),
                kind: "function",
                path: path.clone(),
                name_span: Some(f.name.span),
            };
            let mut seen = Vec::new();
            let from = chains(&holder, &mut r, &mut seen, &mut budget);
            let mut ends = Vec::new();
            for c in &from {
                roots(c, &mut ends);
            }
            let params: Vec<Value> = f
                .params
                .iter()
                .map(|p| {
                    p.ty.as_ref()
                        .map_or("?".to_string(), crate::syntax::outline::type_str)
                        .into()
                })
                .collect();
            externs.push(obj([
                ("name", name.as_str().into()),
                (
                    "module",
                    module.map_or(Value::Null, |m| handed_as(db, path, m).into()),
                ),
                ("js", js.as_str().into()),
                ("async", f.is_async.into()),
                ("params", params.into()),
                ("returns", crate::syntax::outline::type_str(&f.ret).into()),
                ("file", path.as_str().into()),
                ("line", holder.line.into()),
                (
                    "reachedFrom",
                    ends.into_iter().map(Value::from).collect::<Vec<_>>().into(),
                ),
            ]));
        }
        let mut found: Vec<&Expr> = Vec::new();
        for d in &file.decls {
            match d {
                TopDecl::Item(it) => item_exprs(it, &mut |e| found.push(e)),
                TopDecl::Stmt(s) => {
                    walk::stmt_children(s, &mut |e| deep(e, &mut |x| found.push(x)))
                }
                _ => {}
            }
        }
        for e in found {
            let ExprKind::Call { callee, args } = &e.kind else {
                continue;
            };
            let first = args.iter().find(|a| a.name.is_none()).map(|a| &a.value);
            let named = |n: &str| {
                args.iter()
                    .find(|a| a.name.as_ref().is_some_and(|x| x.name == n))
                    .map(|a| &a.value)
            };
            let line = r.line(path, e.span.start);
            match &callee.kind {
                // `response.Json<T>()`, `request.Json<T>()`: a type read from a body.
                ExprKind::Generic { base, args: targs } => {
                    let ExprKind::Field { base: of, name } = &base.kind else {
                        continue;
                    };
                    let reader = matches!(&of.kind, ExprKind::Name(n) if n.name == "Json");
                    if name.name == "Json" && !reader && targs.len() == 1 {
                        shapes.push(Rest {
                            kind: "reads",
                            holder: r.holder(path, e.span),
                            line,
                            code: crate::syntax::outline::type_str(&targs[0]),
                        });
                    }
                }
                // `Body.Json(value)`, `Response.Json(value)`: a type written into one, as
                // the checker has it.
                ExprKind::Field { base, name }
                    if name.name == "Json"
                        && matches!(&base.kind, ExprKind::Name(b) if b.name == "Body" || b.name == "Response") =>
                {
                    let Some(v) = first else { continue };
                    let ty = view.analysis.types.at(v.span);
                    let code = if ty == crate::check::ty::Ty::Unknown {
                        "?".to_string()
                    } else {
                        crate::check::std_ns::said_in_full(&ty.to_string())
                    };
                    shapes.push(Rest {
                        kind: "writes",
                        holder: r.holder(path, e.span),
                        line,
                        code,
                    });
                }
                _ => match http_member(callee) {
                    Some("Serve") => {
                        let handler = first.or(named("handler"));
                        // Its declaration, when it is a name: found as a caller's is.
                        let at = handler.and_then(|h| match &h.kind {
                            ExprKind::Name(n) => Some(n.span.start),
                            ExprKind::Field { name, .. } => Some(name.span.start),
                            _ => None,
                        });
                        let declared = at.and_then(|at| {
                            if db.in_project(path) {
                                db.definition(path, at).map(|p| (p.path, p.span.start))
                            } else {
                                view.ide().definition(at).map(|s| (path.clone(), s.start))
                            }
                        });
                        serves.push((
                            handler.map_or(String::new(), |v| slice(v.span)),
                            declared,
                            path.clone(),
                            line,
                            r.holder(path, e.span),
                        ));
                    }
                    Some(m) if OUT.contains(&m) => {
                        // The address by its name, or else the first thing given.
                        let to = named("url")
                            .or(first)
                            .map_or(String::new(), |v| slice(v.span));
                        outs.push((
                            format!("Http.{m}"),
                            to,
                            path.clone(),
                            line,
                            r.holder(path, e.span),
                        ));
                    }
                    _ => {}
                },
            }
        }
    }
    // Which declarations each read and write is reached from: its own, and its callers'.
    let reaches = resting(db, &shapes);
    let types = |kind: &str, of: &mut dyn Iterator<Item = usize>| -> Value {
        let mut out: Vec<String> = Vec::new();
        for i in of {
            if shapes[i].kind == kind && !out.contains(&shapes[i].code) {
                out.push(shapes[i].code.clone());
            }
        }
        out.sort();
        out.iter()
            .map(|s| Value::from(s.as_str()))
            .collect::<Vec<_>>()
            .into()
    };
    let mut reached = |h: &Holder, r: &mut Reader| -> Value {
        if h.name_span.is_none() {
            return vec![Value::from(h.name.as_str())].into();
        }
        let mut seen = Vec::new();
        let from = chains(h, r, &mut seen, &mut budget);
        let mut ends = Vec::new();
        for c in &from {
            roots(c, &mut ends);
        }
        ends.into_iter().map(Value::from).collect::<Vec<_>>().into()
    };
    // What one holder itself reads and writes: a request's are those of the function that
    // makes it.
    let own = |h: &Holder| -> Vec<usize> {
        (0..shapes.len())
            .filter(|&i| shapes[i].holder == *h)
            .collect()
    };
    let mut out = Vec::new();
    for (call, to, path, line, h) in &outs {
        let mine = own(h);
        out.push(obj([
            ("call", call.as_str().into()),
            ("to", to.as_str().into()),
            ("file", path.as_str().into()),
            ("line", (*line).into()),
            ("in", h.name.as_str().into()),
            ("reads", types("reads", &mut mine.iter().copied())),
            ("writes", types("writes", &mut mine.iter().copied())),
            ("reachedFrom", reached(h, &mut r)),
        ]));
    }
    let mut served = Vec::new();
    for (handler, declared, path, line, h) in &serves {
        // A handler that is a declaration: what it and everything it calls reads and
        // writes. One written in place (a lambda): what the function it is written in does.
        // A name that is a function's or a method's, by whether a holder's name is written
        // where it is declared; one that is a local or a parameter isn't, and holds a
        // handler made elsewhere, so it is read as one written in place.
        let a_function = declared.as_ref().is_some_and(|(p, at)| {
            let h = r.holder(p, Span::new(*at as usize, *at as usize + 1));
            h.name_span.is_some_and(|s| s.start == *at)
        });
        let enclosing = || match key_of(h).and_then(|k| reaches.get(&k)) {
            Some((_, on)) => on.clone(),
            None => own(h),
        };
        let its: Vec<usize> = match (a_function, declared.as_ref().and_then(|k| reaches.get(k))) {
            (true, Some((_, on))) => on.clone(),
            (true, None) => Vec::new(),
            (false, _) => enclosing(),
        };
        // A handler that came in as a parameter: what it reads and writes is the caller's,
        // and isn't known here; said as `?`, never as nothing.
        let unknown = !a_function && declared.is_some() && its.is_empty();
        let shown = |kind: &str| -> Value {
            if unknown {
                vec![Value::from("?")].into()
            } else {
                types(kind, &mut its.iter().copied())
            }
        };
        served.push(obj([
            ("handler", handler.as_str().into()),
            ("file", path.as_str().into()),
            ("line", (*line).into()),
            ("reads", shown("reads")),
            ("writes", shown("writes")),
            ("reachedFrom", reached(h, &mut r)),
        ]));
    }
    obj([
        ("out", out.into()),
        ("serves", served.into()),
        ("externs", externs.into()),
    ])
}

/// What code can rest on besides a capability (decision 0074, J-3): unfinished code, the two
/// ways a program stops itself, and a binding to JavaScript. `cairn why` answers for each as
/// it does for a capability.
pub const RESTS: &[&str] = &["todo", "panic", "Unwrap", "extern"];

/// One place code can rest on: its kind, who holds it, and its line of code.
pub struct Rest {
    pub kind: &'static str,
    pub holder: Holder,
    pub line: usize,
    pub code: String,
}

/// Every `todo()`, `panic(...)`, `.Unwrap()` and `extern` in `files`, the tests' apart: a test
/// that stops on a wrong value is doing its job.
pub fn rests(db: &Database, files: &[String], tests: &[String]) -> Vec<Rest> {
    let mut r = Reader::new(db);
    let mut out = Vec::new();
    for path in files.iter().filter(|p| !tests.contains(p)) {
        let text = db.text(path).to_string();
        if !["todo", "panic", "Unwrap", "extern"]
            .iter()
            .any(|w| text.contains(w))
        {
            continue;
        }
        let file = crate::syntax::parse_file(&text).0;
        // Every binding, a class's and an `extend` block's members among them.
        for (name, f, _, _) in externs_in(&file) {
            let line = r.line(path, f.name.span.start);
            out.push(Rest {
                kind: "extern",
                code: r.code(path, f.name.span.start),
                line,
                holder: Holder {
                    line,
                    name,
                    kind: "function",
                    path: path.clone(),
                    name_span: Some(f.name.span),
                },
            });
        }
        let mut found: Vec<&Expr> = Vec::new();
        for d in &file.decls {
            match d {
                TopDecl::Item(it) => item_exprs(it, &mut |e| found.push(e)),
                TopDecl::Stmt(s) => {
                    walk::stmt_children(s, &mut |e| deep(e, &mut |x| found.push(x)))
                }
                _ => {}
            }
        }
        for e in found {
            let ExprKind::Call { callee, .. } = &e.kind else {
                continue;
            };
            let kind = match &callee.kind {
                ExprKind::Name(n) if n.name == "todo" => "todo",
                ExprKind::Name(n) if n.name == "panic" => "panic",
                ExprKind::Field { name, .. } if r.unwraps(path, name) => "Unwrap",
                _ => continue,
            };
            out.push(Rest {
                kind,
                holder: r.holder(path, e.span),
                line: r.line(path, e.span.start),
                code: r.code(path, e.span.start),
            });
        }
    }
    out
}

/// The chains of calls that reach a place code rests on, as `capabilities` gives them for a
/// declaration that names a capability.
pub fn rest_chains(db: &Database, rest: &Rest, budget: &mut usize) -> Vec<Chain> {
    let mut r = Reader::new(db);
    chains(&rest.holder, &mut r, &mut Vec::new(), budget)
}

/// The most holders one ledger walks up through: past it a tangle of calls is left unread,
/// and its declarations simply aren't marked.
const LEDGER_MOST: usize = 4000;

/// Who calls `h` directly, each once.
fn callers(h: &Holder, r: &mut Reader) -> Vec<Holder> {
    let Some(at) = h.name_span else {
        return Vec::new();
    };
    let mut out: Vec<Holder> = Vec::new();
    for p in r.uses(&h.path, at.start) {
        let c = r.holder(&p.path, p.span);
        // A place that is the holder's own name declares it (a method implementing an
        // interface's, say): it calls nothing.
        let declares = c.path == p.path && c.name_span == Some(p.span);
        if !declares && !out.contains(&c) && !(c.path == h.path && c.name_span == h.name_span) {
            out.push(c);
        }
    }
    for c in r.converted(&h.path, at.start) {
        if !out.contains(&c) && !(c.path == h.path && c.name_span == h.name_span) {
            out.push(c);
        }
    }
    out
}

/// A declaration's name, and the places among some `rests` it rests on, as numbers into them.
type Resting = HashMap<(String, u32), (String, Vec<usize>)>;

/// For each declaration, by its file and where its name is written: the places among `rests`
/// it rests on, itself or through what it calls.
fn resting(db: &Database, rests: &[Rest]) -> Resting {
    let mut r = Reader::new(db);
    let mut direct: HashMap<(String, u32), Vec<Holder>> = HashMap::new();
    let mut out: Resting = HashMap::new();
    let mut walked = 0;
    for (i, rest) in rests.iter().enumerate() {
        let mut seen: Vec<(String, u32)> = Vec::new();
        let mut queue = vec![rest.holder.clone()];
        while let Some(h) = queue.pop() {
            let Some(at) = h.name_span else { continue };
            let key = (h.path.clone(), at.start);
            if seen.contains(&key) || walked >= LEDGER_MOST {
                continue;
            }
            seen.push(key.clone());
            walked += 1;
            out.entry(key.clone())
                .or_insert_with(|| (h.name.clone(), Vec::new()))
                .1
                .push(i);
            let above = direct
                .entry(key)
                .or_insert_with(|| callers(&h, &mut r))
                .clone();
            queue.extend(above);
        }
    }
    out
}

/// What a file offers, `public` or a `[Tool]`: its name as a holder is named, where that is
/// written, and whether it is a tool.
fn offered_in(file: &File) -> Vec<(String, Span, bool)> {
    let mut shown: Vec<(String, Span, bool)> = Vec::new();
    let tool = |it: &Item| it.attrs.iter().any(|a| a.path.to_string() == "Tool");
    for d in &file.decls {
        let TopDecl::Item(it) = d else { continue };
        match &it.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) if it.public || tool(it) => {
                shown.push((f.name.name.clone(), f.name.span, tool(it)));
            }
            _ => {}
        }
        let (owner, members) = match &it.kind {
            ItemKind::Record(d) => (d.name.name.clone(), &d.members),
            ItemKind::Class(d) => (d.name.name.clone(), &d.members),
            ItemKind::Enum(d) => (d.name.name.clone(), &d.members),
            ItemKind::Extend(d) => (crate::syntax::outline::type_str(&d.target), &d.members),
            _ => continue,
        };
        // A member by its own `public`: a method, a binding or a property, of a type or
        // of an `extend` block, which is never `public` itself.
        for m in members.iter().filter(|m| m.public || tool(m)) {
            let named = match &m.kind {
                ItemKind::Function(f) | ItemKind::Extern(f) => &f.name,
                ItemKind::Property(p) => &p.name,
                _ => continue,
            };
            shown.push((format!("{owner}.{}", named.name), named.span, tool(m)));
        }
    }
    shown
}

/// Whether what calls something runs when the program does (`Calls`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runs {
    /// The program's own statements lead to it, or something that others may call does.
    Yes,
    /// Only a test or an eval leads to it.
    Tested,
    /// Nothing here starts what calls it.
    No,
}

/// What calls something that a flaw is known in, and whether that runs (decision 0151).
pub struct Calls {
    pub by: Vec<Holder>,
    pub runs: Runs,
}

/// What calls JavaScript's `module`, as the build calls it, or the package of Cairn's called
/// that: whoever calls a binding to the one, or uses anything of the other's, itself apart.
/// `None` for a package the project hasn't.
pub fn calls_to(db: &Database, files: &[String], what: &str, package: bool) -> Option<Calls> {
    let mut r = Reader::new(db);
    let layout = db.layout();
    let own = |path: &str| {
        let i = layout.as_ref().and_then(|l| l.index(path));
        i.map_or(0, |i| layout.as_ref().map_or(0, |l| l.members[i].package))
    };
    let number = match (package, &layout) {
        (true, Some(l)) => Some(l.packages.iter().position(|p| p.name == what)? + 1),
        (true, None) => return None,
        _ => None,
    };
    // What there is to call, by its name.
    let mut named: Vec<(String, Span)> = Vec::new();
    for path in files {
        if let Some(number) = number {
            if own(path) != number {
                continue;
            }
            for s in db.view(path).ide().symbols() {
                named.extend(s.children.iter().map(|c| (path.clone(), c.name_span)));
                named.push((path.clone(), s.name_span));
            }
            continue;
        }
        let file = crate::syntax::parse_file(&db.text(path)).0;
        for (_, f, module, _) in externs_in(&file) {
            if module.is_some_and(|m| handed_as(db, path, m) == what) {
                named.push((path.clone(), f.name.span));
            }
        }
    }
    let mut by: Vec<Holder> = Vec::new();
    for (path, at) in named {
        let it = Holder {
            name: String::new(),
            kind: "function",
            line: 0,
            path,
            name_span: Some(at),
        };
        for c in callers(&it, &mut r) {
            if number != Some(own(&c.path)) && !by.contains(&c) {
                by.push(c);
            }
        }
    }
    // Up from each of them, to something that runs.
    let mut runs = Runs::No;
    let mut offers: HashMap<String, Vec<u32>> = HashMap::new();
    let mut seen: Vec<Key> = Vec::new();
    let mut queue = by.clone();
    while let Some(h) = queue.pop() {
        if matches!(h.kind, "test" | "eval") {
            runs = if runs == Runs::No { Runs::Tested } else { runs };
        }
        let Some(key) = key_of(&h) else {
            if h.kind == "program" {
                runs = Runs::Yes;
                break;
            }
            continue;
        };
        if seen.contains(&key) {
            continue;
        }
        // A package's own offers are to the program, which is asked in its turn.
        let offered = own(&h.path) == 0
            && offers
                .entry(h.path.clone())
                .or_insert_with(|| {
                    let file = crate::syntax::parse_file(&db.text(&h.path)).0;
                    offered_in(&file).iter().map(|o| o.1.start).collect()
                })
                .contains(&key.1);
        // Past what one answer reads, it is taken to run.
        if offered || h.name == "Main" || seen.len() >= LEDGER_MOST {
            runs = Runs::Yes;
            break;
        }
        seen.push(key);
        queue.extend(callers(&h, &mut r));
    }
    Some(Calls { by, runs })
}

/// The ledger (decision 0074, J-3): each `public` or `[Tool]` declaration with what it rests
/// on, itself or through what it calls. A declaration that rests on nothing is left out.
pub fn ledger(db: &Database, files: &[String], tests: &[String]) -> Vec<Value> {
    let all = rests(db, files, tests);
    if all.is_empty() {
        return Vec::new();
    }
    let by = resting(db, &all);
    let mut r = Reader::new(db);
    let mut out = Vec::new();
    for path in files.iter().filter(|p| !tests.contains(p)) {
        let file = crate::syntax::parse_file(&db.text(path)).0;
        let shown = offered_in(&file);
        for (name, at, is_tool) in shown {
            let Some((_, on)) = by.get(&(path.clone(), at.start)) else {
                continue;
            };
            let places: Vec<Value> = on
                .iter()
                .take(MOST)
                .map(|&i| {
                    let rest = &all[i];
                    obj([
                        ("kind", rest.kind.into()),
                        ("in", rest.holder.name.as_str().into()),
                        ("file", rest.holder.path.as_str().into()),
                        ("line", rest.line.into()),
                    ])
                })
                .collect();
            out.push(obj([
                ("name", name.as_str().into()),
                ("tool", is_tool.into()),
                ("file", path.as_str().into()),
                ("line", r.line(path, at.start).into()),
                ("restsOn", places.into()),
            ]));
        }
    }
    out
}

/// Which declarations rest on a hole (`todo()`), by their file and where their name is
/// written, each with its name and the holes it reaches as `Price (shop.crn:6)`: what hover
/// and the `interface` tool mark. Empty, and cheap, where nothing is unfinished.
pub fn unfinished(
    db: &Database,
    files: &[String],
    tests: &[String],
) -> HashMap<(String, u32), (String, Vec<String>)> {
    if !files.iter().any(|p| db.text(p).contains("todo")) {
        return HashMap::new();
    }
    let holes: Vec<Rest> = rests(db, files, tests)
        .into_iter()
        .filter(|r| r.kind == "todo")
        .collect();
    resting(db, &holes)
        .into_iter()
        .map(|(key, (name, on))| {
            let mut places: Vec<String> = on
                .iter()
                .map(|&i| {
                    let h = &holes[i];
                    format!("{} ({}:{})", h.holder.name, h.holder.path, h.line)
                })
                .collect();
            places.dedup();
            (key, (name, places))
        })
        .collect()
}
