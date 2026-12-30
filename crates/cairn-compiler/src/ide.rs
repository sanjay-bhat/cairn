//! What an editor asks about a file (Phase 3, milestone 4): what's under the cursor, where
//! it's declared, where else it's used, what could be typed next, and the file's outline.
//!
//! Everything here is answered from what the compiler already computed (the syntax tree
//! and the checker's `Analysis`), in byte offsets into the source. The language server
//! (`cairn lsp`) is one caller; it turns offsets into an editor's lines and columns.

use crate::check::stdlib;
use crate::check::ty::Ty;
use crate::check::{analyze, Analysis, Named};
use crate::diag::Span;
use crate::syntax::ast::*;
use crate::syntax::lexer::{lex, Kw, Token, TokenKind, P};
use crate::syntax::outline::type_str;
use crate::syntax::parse_file;
use crate::syntax::walk;
use std::collections::{HashMap, HashSet};

/// What a name in the source means.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// A local: where it's declared.
    Local(Span),
    Func(String),
    Type(String),
    /// A field, property or method: (the type, the member).
    Member(String, String),
    /// An enum case: (the enum, the case).
    Case(String, String),
}

/// A declaration that has a name other code can use.
#[derive(Clone, Debug)]
struct Decl {
    target: Target,
    /// Where the name is written.
    name: Span,
    /// The declaration as one line of Cairn.
    code: String,
    doc: Option<String>,
}

/// What hovering shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Hover {
    /// What the answer is about.
    pub span: Span,
    /// A line of Cairn: a declaration, or a type.
    pub code: String,
    /// The `///` comment above the declaration.
    pub doc: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Completion {
    pub label: String,
    /// "variable", "function", "type", "field", "method", "case", "keyword" or "module".
    pub kind: &'static str,
    /// The type or signature, to show beside the label.
    pub detail: String,
}

/// An entry in the file's outline.
#[derive(Clone, Debug, PartialEq)]
pub struct Symbol {
    pub name: String,
    /// "function", "record", "class", "enum", "interface", "extension", "test", "eval",
    /// "field", "property", "method", "constructor", "case" or "variable".
    pub kind: &'static str,
    pub detail: String,
    /// The whole declaration.
    pub span: Span,
    /// The name inside it.
    pub name_span: Span,
    pub children: Vec<Symbol>,
}

/// Methods the language itself looks for by name (to print a value and put it in order, and
/// `From`, which `?` calls to turn one error into another): renaming one would change what
/// the program does, not just what it's called.
const KNOWN_METHODS: &[&str] = &["ToString", "CompareTo", "From"];

/// Names the language and its standard library provide, offered where a name can start.
const STD_NAMES: &[(&str, &str)] = &[
    ("Console", "module"),
    ("Log", "module"),
    ("Math", "module"),
    ("Assert", "module"),
    ("List", "type"),
    ("Map", "type"),
    ("Set", "type"),
    ("Deque", "type"),
    ("Bytes", "type"),
    ("Buffer", "type"),
    ("Some", "case"),
    ("None", "case"),
    ("Ok", "case"),
    ("Err", "case"),
    ("int", "type"),
    ("long", "type"),
    ("double", "type"),
    ("float", "type"),
    ("byte", "type"),
    ("bool", "type"),
    ("string", "type"),
    ("void", "type"),
    ("panic", "function"),
    ("todo", "function"),
];

fn params_code(ps: &[Param]) -> String {
    ps.iter()
        .map(|p| match &p.ty {
            Some(t) => format!("{} {}", type_str(t), p.name.name),
            None => p.name.name.clone(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn generics_code(gs: &[GenericParam]) -> String {
    if gs.is_empty() {
        return String::new();
    }
    let names: Vec<_> = gs.iter().map(|g| g.name.name.as_str()).collect();
    format!("<{}>", names.join(", "))
}

/// A function's heading as it's written: `int? Find<T>(List<T> xs, T x) uses Net`.
fn fn_code(f: &FnDecl, owner: Option<&str>) -> String {
    let mut s = String::new();
    if f.is_async {
        s.push_str("async ");
    }
    s.push_str(&type_str(&f.ret));
    s.push(' ');
    if let Some(o) = owner {
        s.push_str(o);
        s.push('.');
    }
    s.push_str(&f.name.name);
    s.push_str(&generics_code(&f.generics));
    s.push_str(&format!("({})", params_code(&f.params)));
    if !f.uses.is_empty() {
        let names: Vec<_> = f.uses.iter().map(|u| u.name.as_str()).collect();
        s.push_str(&format!(" uses {}", names.join(", ")));
    }
    s
}

/// The interface, among those `owner` implements, that declares a member called `name`:
/// a method or a property, with or without a body of its own.
fn interface_with(analysis: &Analysis, owner: &str, name: &str) -> Option<String> {
    let types = &analysis.syms.types;
    types.get(owner)?.implements.iter().find_map(|i| match i {
        Ty::Named(interface, _) => types
            .get(interface)
            .filter(|d| d.method(name).is_some() || d.property(name).is_some())
            .map(|_| interface.clone()),
        _ => None,
    })
}

/// The answers for one file. Made once per question; making it reads the whole tree.
pub struct Ide<'a> {
    src: &'a str,
    file: &'a File,
    analysis: &'a Analysis,
    tokens: Vec<Token>,
    decls: Vec<Decl>,
    /// Every place a name is written that means something declared in this file.
    uses: Vec<(Span, Target)>,
    /// Members of standard types (`xs.Count`): where, and what to show.
    std_members: Vec<(Span, String)>,
}

impl<'a> Ide<'a> {
    pub fn new(src: &'a str, file: &'a File, analysis: &'a Analysis) -> Ide<'a> {
        // The tree can be thousands of levels deep, and reading it goes as deep: done on
        // the compiler's large stack, like parsing and checking.
        crate::with_big_stack(|| Ide::build(src, file, analysis))
    }

    fn build(src: &'a str, file: &'a File, analysis: &'a Analysis) -> Ide<'a> {
        let mut ide = Ide {
            src,
            file,
            analysis,
            tokens: lex(src).0,
            decls: Vec::new(),
            uses: Vec::new(),
            std_members: Vec::new(),
        };
        for d in &file.decls {
            if let TopDecl::Item(item) = d {
                ide.declare(item, None);
            }
        }
        ide.collect_uses();
        ide
    }

    // ---------------------------------------------------------------- declarations

    /// The name members go by when the `extend` block whose type is written at `target`
    /// adds to a type the program didn't declare (decision 0062).
    fn ext_owner(&self, target: Span) -> Option<String> {
        let syms = &self.analysis.syms;
        let i = syms.std_ext_at.get(&target)?;
        Some(syms.std_ext[*i].1.name.clone())
    }

    fn add_decl(&mut self, target: Target, name: Span, code: String, doc: &Option<String>) {
        self.decls.push(Decl {
            target,
            name,
            code,
            doc: doc.clone().filter(|d| !d.trim().is_empty()),
        });
    }

    fn declare(&mut self, item: &Item, owner: Option<&str>) {
        match &item.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => {
                let target = match owner {
                    Some(o) => Target::Member(o.to_string(), f.name.name.clone()),
                    None => Target::Func(f.name.name.clone()),
                };
                self.add_decl(target, f.name.span, fn_code(f, owner), &item.doc);
            }
            ItemKind::Record(r) => {
                let code = format!(
                    "record {}{}({})",
                    r.name.name,
                    generics_code(&r.generics),
                    params_code(&r.params)
                );
                self.add_decl(
                    Target::Type(r.name.name.clone()),
                    r.name.span,
                    code,
                    &item.doc,
                );
                for p in &r.params {
                    let code = format!(
                        "{} {}.{}",
                        p.ty.as_ref().map(type_str).unwrap_or_default(),
                        r.name.name,
                        p.name.name
                    );
                    self.add_decl(
                        Target::Member(r.name.name.clone(), p.name.name.clone()),
                        p.name.span,
                        code,
                        &p.doc,
                    );
                }
                self.declare_members(&r.members, &r.name.name);
            }
            ItemKind::Class(c) => {
                let code = format!("class {}{}", c.name.name, generics_code(&c.generics));
                self.add_decl(
                    Target::Type(c.name.name.clone()),
                    c.name.span,
                    code,
                    &item.doc,
                );
                self.declare_members(&c.members, &c.name.name);
            }
            ItemKind::Enum(e) => {
                let code = format!("enum {}{}", e.name.name, generics_code(&e.generics));
                self.add_decl(
                    Target::Type(e.name.name.clone()),
                    e.name.span,
                    code,
                    &item.doc,
                );
                for c in &e.cases {
                    let data = match &c.params {
                        Some(ps) => format!("({})", params_code(ps)),
                        None => String::new(),
                    };
                    self.add_decl(
                        Target::Case(e.name.name.clone(), c.name.name.clone()),
                        c.name.span,
                        format!("{}.{}{data}", e.name.name, c.name.name),
                        &c.doc,
                    );
                }
                self.declare_members(&e.members, &e.name.name);
            }
            ItemKind::Interface(i) => {
                let code = format!("interface {}{}", i.name.name, generics_code(&i.generics));
                self.add_decl(
                    Target::Type(i.name.name.clone()),
                    i.name.span,
                    code,
                    &item.doc,
                );
                self.declare_members(&i.members, &i.name.name);
            }
            ItemKind::Extend(x) => {
                // A type the program didn't declare (`extend int`, `extend List<int>`):
                // its added members go by the type as the checker writes it.
                if let Some(owner) = self.ext_owner(x.target.span) {
                    self.declare_members(&x.members, &owner);
                } else if let TypeKind::Named { path, .. } = &x.target.kind {
                    if let Some(last) = path.segments.last() {
                        let owner = last.name.clone();
                        self.declare_members(&x.members, &owner);
                    }
                }
            }
            ItemKind::Field(f) => {
                if let Some(o) = owner {
                    self.add_decl(
                        Target::Member(o.to_string(), f.name.name.clone()),
                        f.name.span,
                        format!("{} {o}.{}", type_str(&f.ty), f.name.name),
                        &item.doc,
                    );
                }
            }
            ItemKind::Property(p) => {
                if let Some(o) = owner {
                    self.add_decl(
                        Target::Member(o.to_string(), p.name.name.clone()),
                        p.name.span,
                        format!("{} {o}.{}", type_str(&p.ty), p.name.name),
                        &item.doc,
                    );
                }
            }
            ItemKind::Test(_) | ItemKind::Eval(_) | ItemKind::Constructor(_) => {}
        }
    }

    fn declare_members(&mut self, members: &[Item], owner: &str) {
        for m in members {
            self.declare(m, Some(owner));
        }
    }

    fn decl(&self, target: &Target) -> Option<&Decl> {
        self.decls.iter().find(|d| &d.target == target)
    }

    // ------------------------------------------------------------------------ uses

    fn collect_uses(&mut self) {
        let analysis = self.analysis;
        // Members and labels written in the tree, and the places a type's name can't be.
        let mut found = Found {
            analysis,
            local_names: analysis
                .locals
                .defs
                .iter()
                .map(|d| d.name.as_str())
                .collect(),
            uses: Vec::new(),
            std_members: Vec::new(),
            not_types: HashSet::new(),
            generic_scopes: Vec::new(),
        };
        for d in &self.file.decls {
            match d {
                TopDecl::Item(item) => found.item(item),
                TopDecl::Stmt(s) => found.stmt(s),
                TopDecl::Using(..) | TopDecl::Uses(..) | TopDecl::Capability(_) => {}
            }
        }

        let mut seen: HashSet<(u32, u32)> = HashSet::new();
        let mut out: Vec<(Span, Target)> = Vec::new();
        let mut add = |span: Span, target: Target, out: &mut Vec<(Span, Target)>| {
            if !span.is_empty() && seen.insert((span.start, span.end)) {
                out.push((span, target));
            }
        };
        // A declaration that isn't a local has a target of its own: a record's field is
        // also what its constructor's parameter is.
        let by_span: HashMap<(u32, u32), Target> = self
            .decls
            .iter()
            .map(|d| ((d.name.start, d.name.end), d.target.clone()))
            .collect();
        let declared_at = |def: Span| {
            by_span
                .get(&(def.start, def.end))
                .cloned()
                .unwrap_or(Target::Local(def))
        };
        // First what the checker recorded as it resolved each name: it knows exactly.
        for d in &analysis.locals.defs {
            add(d.span, declared_at(d.span), &mut out);
        }
        for (at, def) in &analysis.locals.uses {
            add(*at, declared_at(*def), &mut out);
            // A parameter with no body to be a local in (an interface's, an enum case's)
            // is still declared where it's written.
            add(*def, declared_at(*def), &mut out);
        }
        for (at, named) in &analysis.locals.names {
            let target = match named {
                Named::Func(n) => Target::Func(n.clone()),
                Named::Type(n) => Target::Type(n.clone()),
                Named::Member(o, n) => Target::Member(o.clone(), n.clone()),
                Named::Case(o, n) => Target::Case(o.clone(), n.clone()),
            };
            add(*at, target, &mut out);
        }
        for d in &self.decls {
            add(d.name, d.target.clone(), &mut out);
        }
        for (span, target) in std::mem::take(&mut found.uses) {
            add(span, target, &mut out);
        }
        self.std_members = std::mem::take(&mut found.std_members);
        // Types named in annotations (`List<Cell>`, `Cell c`): a name that is a type of
        // this file, isn't something else already, isn't after a dot (a member), isn't
        // where a parameter, field or label is being named, and isn't inside something
        // generic over a parameter of that name. Nor is it a part of a namespace's, in the
        // line that opens it: a type may be called `Std`.
        let types = &analysis.syms.types;
        let opens: Vec<Span> = self
            .file
            .decls
            .iter()
            .filter_map(|d| match d {
                TopDecl::Using(_, at) => Some(*at),
                _ => None,
            })
            .collect();
        for (i, t) in self.tokens.iter().enumerate() {
            let TokenKind::Ident(name) = &t.kind else {
                continue;
            };
            if !types.contains_key(name) || found.not_types.contains(&(t.span.start, t.span.end)) {
                continue;
            }
            let after_dot = i > 0
                && matches!(
                    self.tokens[i - 1].kind,
                    TokenKind::Punct(P::Dot | P::QuestionDot)
                );
            let generic = found.generic_scopes.iter().any(|(scope, g)| {
                g == name && scope.start <= t.span.start && t.span.end <= scope.end
            });
            let opened = opens
                .iter()
                .any(|at| at.start <= t.span.start && t.span.end <= at.end);
            if !after_dot && !generic && !opened {
                add(t.span, Target::Type(name.clone()), &mut out);
            }
        }

        // A member that implements an interface's is the same name as the interface's,
        // and so is every other member that implements it: they're found, and renamed,
        // together. Each group goes by whichever of its declarations comes first.
        let position: HashMap<&Target, u32> = self
            .decls
            .iter()
            .map(|d| (&d.target, d.name.start))
            .collect();
        let mut group: HashMap<Target, Target> = HashMap::new();
        fn root(group: &HashMap<Target, Target>, t: &Target) -> Target {
            let mut at = t.clone();
            while let Some(next) = group.get(&at) {
                if *next == at {
                    break;
                }
                at = next.clone();
            }
            at
        }
        for def in types.values() {
            for i in &def.implements {
                let Ty::Named(interface, _) = i else { continue };
                let Some(idef) = types.get(interface) else {
                    continue;
                };
                let names = idef
                    .methods
                    .iter()
                    .map(|m| &m.name)
                    .chain(idef.properties.iter().map(|(p, _)| p));
                for name in names {
                    let a = root(&group, &Target::Member(def.name.clone(), name.clone()));
                    let b = root(&group, &Target::Member(interface.clone(), name.clone()));
                    if a == b {
                        continue;
                    }
                    let rank = |t: &Target| position.get(t).copied().unwrap_or(u32::MAX);
                    let (first, second) = if rank(&a) <= rank(&b) { (a, b) } else { (b, a) };
                    group.insert(second, first);
                }
            }
        }
        let mut grouped: Vec<(Span, Target)> = out
            .into_iter()
            .map(|(span, target)| (span, root(&group, &target)))
            .collect();
        drop(position);
        for d in &mut self.decls {
            d.target = root(&group, &d.target);
        }
        // Only places in this file: a name of the standard library's own code (the
        // `strict` of `Json.Read`) is declared where no editor can go (decision 0077).
        grouped.retain(|(s, _)| !crate::check::std_ns::is_std(*s));
        self.uses = grouped;
    }

    /// The name at `offset` that means something declared in this file.
    fn at(&self, offset: u32) -> Option<&(Span, Target)> {
        self.uses
            .iter()
            .find(|(s, _)| s.start <= offset && offset <= s.end)
    }

    // ---------------------------------------------------------------------- answers

    fn describe(&self, target: &Target) -> Option<(String, Option<String>)> {
        if let Target::Local(def) = target {
            let d = self.analysis.locals.defs.iter().find(|d| d.span == *def)?;
            let code = match d.kind {
                "let" | "var" => format!("{} {}: {}", d.kind, d.name, d.ty),
                "parameter" => format!("{} {}", d.ty, d.name),
                _ => format!("{}: {}", d.name, d.ty),
            };
            let what = match d.kind {
                "parameter" => Some("A parameter.".to_string()),
                "binding" => Some("Bound by a pattern.".to_string()),
                "function" => Some("A function declared inside this one.".to_string()),
                _ => None,
            };
            return Some((code, what));
        }
        let d = self.decl(target)?;
        Some((d.code.clone(), d.doc.clone()))
    }

    /// What to show for the place at `offset`: the declaration of the name there, or the
    /// type of the expression there.
    pub fn hover(&self, offset: u32) -> Option<Hover> {
        if let Some((span, target)) = self.at(offset) {
            if let Some((code, doc)) = self.describe(target) {
                return Some(Hover {
                    span: *span,
                    code,
                    doc,
                });
            }
        }
        if let Some((span, code)) = self
            .std_members
            .iter()
            .find(|(s, _)| s.start <= offset && offset <= s.end)
        {
            return Some(Hover {
                span: *span,
                code: code.clone(),
                doc: None,
            });
        }
        let (span, ty) = self.analysis.types.smallest_at(offset)?;
        // "void" for the whole of a statement says nothing worth a pop-up.
        if matches!(ty, Ty::Unknown | Ty::Never | Ty::Void) {
            return None;
        }
        Some(Hover {
            span,
            code: ty.to_string(),
            doc: None,
        })
    }

    /// Where the name at `offset` is declared.
    pub fn definition(&self, offset: u32) -> Option<Span> {
        match &self.at(offset)?.1 {
            // A name of the standard library's own code (the `strict:` of `Json.Read`) is
            // declared in no file an editor can open (decision 0077).
            Target::Local(def) if crate::check::std_ns::is_std(*def) => None,
            Target::Local(def) => Some(*def),
            other => self.decl(other).map(|d| d.name),
        }
    }

    /// Everywhere the name at `offset` is written, in the order of the file. The
    /// declaration is among them only if `with_declaration`.
    pub fn references(&self, offset: u32, with_declaration: bool) -> Vec<Span> {
        let Some((_, target)) = self.at(offset) else {
            return Vec::new();
        };
        let declared = match target {
            Target::Local(def) => Some(*def),
            other => self.decl(other).map(|d| d.name),
        };
        let mut out: Vec<Span> = self
            .uses
            .iter()
            .filter(|(s, t)| t == target && (with_declaration || Some(*s) != declared))
            .map(|(s, _)| *s)
            // Only places in this file: not the standard library's own declaration.
            .filter(|s| !crate::check::std_ns::is_std(*s))
            .collect();
        out.sort_by_key(|s| s.start);
        out
    }

    /// The name at `offset` if it can be renamed: one declared in this file, and not one
    /// the language itself looks for.
    pub fn can_rename(&self, offset: u32) -> Option<Span> {
        let (span, target) = self.at(offset)?;
        let declared = match target {
            // A parameter of the standard library's can't be renamed from here.
            Target::Local(def) => !crate::check::std_ns::is_std(*def),
            Target::Member(_, name) if KNOWN_METHODS.contains(&name.as_str()) => false,
            // The function a program starts at.
            Target::Func(name) if name == "Main" => false,
            other => self.decl(other).is_some(),
        };
        declared.then_some(*span)
    }

    /// Where `name` is written in the examples of doc comments (the code between ``` lines
    /// of `///` comments), which `cairn test` runs: a function or a type renamed in the
    /// code has to be renamed there too.
    fn in_doc_examples(&self, name: &str) -> Vec<Span> {
        let mut out = Vec::new();
        let mut fenced = false;
        let mut at = 0;
        for line in self.src.split_inclusive('\n') {
            let start = at;
            at += line.len();
            let trimmed = line.trim_start();
            let Some(text) = trimmed.strip_prefix("///") else {
                fenced = false;
                continue;
            };
            if text.trim_start().starts_with("```") {
                fenced = !fenced;
                continue;
            }
            if !fenced {
                continue;
            }
            let base = start + (line.len() - trimmed.len()) + 3;
            let is_word = |c: char| c.is_alphanumeric() || c == '_';
            for (i, _) in text.match_indices(name) {
                let before = text[..i].chars().next_back().is_some_and(is_word);
                let after = text[i + name.len()..].chars().next().is_some_and(is_word);
                // Not part of a longer name, and not a member of something else.
                let member = text[..i].trim_end().ends_with('.');
                if !before && !after && !member {
                    out.push(Span::new(base + i, base + i + name.len()));
                }
            }
        }
        out
    }

    /// The edits that rename the name at `offset` everywhere, or why it can't be done.
    ///
    /// A rename is only handed back if the renamed program means what it did: the result
    /// is checked, and every name in it has to be the same thing it was before.
    pub fn rename(&self, offset: u32, new_name: &str) -> Result<Vec<(Span, String)>, String> {
        if self.can_rename(offset).is_none() {
            return Err("there is nothing here that can be renamed".to_string());
        }
        self.rename_in_file(offset, new_name)
    }

    /// What the name at `offset` means, if it means something this file's check knows.
    pub fn target_at(&self, offset: u32) -> Option<Target> {
        self.at(offset).map(|(_, t)| t.clone())
    }

    /// Where this file declares `target`, if it does.
    pub fn declaration_of(&self, target: &Target) -> Option<Span> {
        match target {
            Target::Local(def) => Some(*def),
            other => self.decl(other).map(|d| d.name),
        }
    }

    /// Everywhere this file writes a name that means `target`, its declaration included,
    /// and in the examples of doc comments for a function or a type.
    pub fn uses_of(&self, target: &Target) -> Vec<Span> {
        let mut out: Vec<Span> = self
            .uses
            .iter()
            .filter(|(_, t)| t == target)
            .map(|(s, _)| *s)
            .collect();
        if let Target::Func(n) | Target::Type(n) = target {
            out.extend(self.in_doc_examples(n));
        }
        out.sort_by_key(|s| s.start);
        out.dedup();
        out
    }

    /// What `target` is, as a line of Cairn, and its doc comment, if this file declares it.
    pub fn describe_target(&self, target: &Target) -> Option<(String, Option<String>)> {
        self.describe(target)
    }

    /// Whether `new_name` can be given to the name at `offset`, before anything is
    /// renamed: the rules that don't depend on where else the name is written. Gives
    /// what is renamed and its present name.
    pub fn rename_rules(&self, offset: u32, new_name: &str) -> Result<(Target, String), String> {
        let (_, target) = self
            .at(offset)
            .ok_or("there is nothing here that can be renamed")?;
        match target {
            Target::Member(_, name) if KNOWN_METHODS.contains(&name.as_str()) => {
                return Err("there is nothing here that can be renamed".to_string())
            }
            Target::Func(name) if name == "Main" => {
                return Err("there is nothing here that can be renamed".to_string())
            }
            _ => {}
        }
        let (tokens, diags) = lex(new_name);
        let is_name = diags.is_empty()
            && new_name != "_"
            && matches!(
                tokens.as_slice(),
                [Token { kind: TokenKind::Ident(n), .. }, Token { kind: TokenKind::Eof, .. }] if n == new_name
            );
        if !is_name {
            let why = if Kw::ALL.iter().any(|(k, _)| *k == new_name) {
                "is a word the language uses"
            } else {
                "isn't a name"
            };
            return Err(format!("`{new_name}` {why}"));
        }
        if matches!(target, Target::Member(..)) && KNOWN_METHODS.contains(&new_name) {
            return Err(format!(
                "`{new_name}` is a name the language looks for on every type"
            ));
        }
        if matches!(target, Target::Func(_)) && new_name == "Main" {
            return Err("`Main` is where a program starts".to_string());
        }
        let old = match target {
            Target::Local(def) => self.src[def.start as usize..def.end as usize].to_string(),
            Target::Func(n) | Target::Type(n) | Target::Member(_, n) | Target::Case(_, n) => {
                n.clone()
            }
        };
        Ok((target.clone(), old))
    }

    fn rename_in_file(&self, offset: u32, new_name: &str) -> Result<Vec<(Span, String)>, String> {
        let (tokens, diags) = lex(new_name);
        let is_name = diags.is_empty()
            && new_name != "_"
            && matches!(
                tokens.as_slice(),
                [Token { kind: TokenKind::Ident(n), .. }, Token { kind: TokenKind::Eof, .. }] if n == new_name
            );
        if !is_name {
            let why = if Kw::ALL.iter().any(|(k, _)| *k == new_name) {
                "is a word the language uses"
            } else {
                "isn't a name"
            };
            return Err(format!("`{new_name}` {why}"));
        }
        let (_, target) = self.at(offset).expect("checked above");
        let old_name = match target {
            Target::Local(def) => self.src[def.start as usize..def.end as usize].to_string(),
            Target::Func(n) | Target::Type(n) | Target::Member(_, n) | Target::Case(_, n) => {
                n.clone()
            }
        };
        if new_name == old_name {
            return Ok(Vec::new());
        }
        // Names the language finds by what they're called: giving one to something else
        // would change what the program does.
        if matches!(target, Target::Member(..)) && KNOWN_METHODS.contains(&new_name) {
            return Err(format!(
                "`{new_name}` is a name the language looks for on every type"
            ));
        }
        if matches!(target, Target::Func(_)) && new_name == "Main" {
            return Err("`Main` is where a program starts".to_string());
        }
        // In a file that doesn't parse, part of the code isn't in the tree, and a use in
        // it would be missed.
        if parse_file(self.src).1.iter().any(|d| d.is_error()) {
            return Err("fix the syntax errors first: a rename could miss names in the code that doesn't parse".to_string());
        }
        let mut spans = self.references(offset, true);
        // A parameter of an interface's method is the same parameter in every method that
        // implements it, here: they keep one name (decision 0067), so they are renamed
        // together, with every use of each.
        if let Target::Local(def) = target {
            for other in self.param_family(*def) {
                // Its declaration, which a method with no body doesn't record as a local.
                spans.push(other);
                spans.extend(
                    self.uses
                        .iter()
                        .filter(|(_, t)| *t == Target::Local(other))
                        .map(|(s, _)| *s),
                );
            }
        }
        if matches!(target, Target::Func(_) | Target::Type(_)) {
            spans.extend(self.in_doc_examples(&old_name));
        }
        spans.sort_by_key(|s| s.start);
        spans.dedup();
        self.same_meaning_after(&spans, target, new_name)?;
        Ok(spans
            .into_iter()
            .map(|s| (s, new_name.to_string()))
            .collect())
    }

    /// The parameters that must share the name of the parameter declared at `def`: if it
    /// is a parameter of an interface's method, the same parameter of each method in this
    /// file that implements it; if of an implementation, the interface's and the other
    /// implementations'. A method that answers to two interfaces joins theirs. Empty when it
    /// is neither.
    fn param_family(&self, def: Span) -> Vec<Span> {
        struct Method {
            owner: String,
            is_interface: bool,
            name: String,
            params: Vec<Span>,
        }
        let (file, _) = parse_file(self.src);
        let mut methods: Vec<Method> = Vec::new();
        // What each type says it implements, in its declaration and in any `extend` block.
        let mut implements: HashMap<String, Vec<String>> = HashMap::new();
        let base = |t: &crate::syntax::ast::Type| match &t.kind {
            crate::syntax::ast::TypeKind::Named { path, .. } => path.to_string(),
            _ => String::new(),
        };
        for d in &file.decls {
            let crate::syntax::ast::TopDecl::Item(item) = d else {
                continue;
            };
            use crate::syntax::ast::ItemKind as K;
            let (owner, interfaces, is_interface, members) = match &item.kind {
                K::Record(r) => (
                    r.name.name.clone(),
                    r.implements.iter().map(base).collect(),
                    false,
                    &r.members,
                ),
                K::Class(c) => (
                    c.name.name.clone(),
                    c.implements.iter().map(base).collect(),
                    false,
                    &c.members,
                ),
                K::Enum(e) => (
                    e.name.name.clone(),
                    e.implements.iter().map(base).collect(),
                    false,
                    &e.members,
                ),
                K::Extend(x) => (
                    base(&x.target),
                    x.implements.iter().map(base).collect(),
                    false,
                    &x.members,
                ),
                K::Interface(i) => (i.name.name.clone(), Vec::new(), true, &i.members),
                _ => continue,
            };
            let interfaces: Vec<String> = interfaces;
            implements
                .entry(owner.clone())
                .or_default()
                .extend(interfaces);
            for m in members {
                if let K::Function(f) = &m.kind {
                    methods.push(Method {
                        owner: owner.clone(),
                        is_interface,
                        name: f.name.name.clone(),
                        params: f.params.iter().map(|p| p.name.span).collect(),
                    });
                }
            }
        }
        let Some((this, at)) = methods
            .iter()
            .find_map(|m| m.params.iter().position(|p| *p == def).map(|i| (m, i)))
        else {
            return Vec::new();
        };
        let alike: Vec<&Method> = methods
            .iter()
            .filter(|m| m.name == this.name && m.params.len() == this.params.len())
            .collect();
        // From an interface to the types that implement it, and from those to their others.
        let mut joined: HashSet<&str> = HashSet::from([this.owner.as_str()]);
        loop {
            let before = joined.len();
            for m in alike.iter().filter(|m| !m.is_interface) {
                let theirs = (alike.iter())
                    .filter(|i| i.is_interface && implements[&m.owner].contains(&i.owner));
                let group: Vec<&str> = theirs
                    .map(|i| i.owner.as_str())
                    .chain([m.owner.as_str()])
                    .collect();
                if group.len() > 1 && group.iter().any(|o| joined.contains(o)) {
                    joined.extend(group);
                }
            }
            if joined.len() == before {
                break;
            }
        }
        alike
            .iter()
            .filter(|m| joined.contains(m.owner.as_str()))
            .map(|m| m.params[at])
            .filter(|p| *p != def)
            .collect()
    }

    /// What `t` is, whatever it goes by here, and whether its type is this file's own. A type
    /// of the library's that gave way to the file's own of that name (`std_ns::ADDED`) has its
    /// name back once the file's is called something else, and is the same type. So has a
    /// member of the library's that gave way to the file's (`TypeDef::own`), and the file's own
    /// by that name is another one.
    fn whose(&self, t: Target) -> (Target, bool) {
        let own = |n: &String| self.decl(&Target::Type(n.clone())).is_some();
        let said_here = |t: &Target| self.decl(t).is_some();
        let plain = |n: String| match n.strip_prefix(crate::check::std_ns::UNSAID) {
            Some(name) => name.to_string(),
            None => n,
        };
        match t {
            Target::Type(n) => (Target::Type(plain(n.clone())), own(&n)),
            Target::Member(o, n) => {
                let here = own(&o) || said_here(&Target::Member(o.clone(), n.clone()));
                (Target::Member(plain(o), plain(n)), here)
            }
            Target::Case(o, n) => (Target::Case(plain(o.clone()), n), own(&o)),
            other => (other, false),
        }
    }

    /// Checks a rename by doing it: the renamed text is checked, and has to have no new
    /// errors and exactly the names the old text had, each meaning what it meant.
    fn same_meaning_after(
        &self,
        spans: &[Span],
        target: &Target,
        new_name: &str,
    ) -> Result<(), String> {
        let mut renamed = String::with_capacity(self.src.len());
        let mut last = 0;
        for s in spans {
            renamed.push_str(&self.src[last..s.start as usize]);
            renamed.push_str(new_name);
            last = s.end as usize;
        }
        renamed.push_str(&self.src[last..]);
        // Where a place in the old text is in the new one.
        let moved = |at: u32, is_end: bool| -> u32 {
            let mut shift: i64 = 0;
            for s in spans {
                if s.end <= at && !(s.end == at && s.start == at) {
                    if s.start < at || is_end {
                        shift += new_name.len() as i64 - s.len() as i64;
                    }
                } else if s.start < at {
                    // Inside a renamed name: its end.
                    return (s.start as i64 + shift + new_name.len() as i64) as u32;
                }
            }
            (at as i64 + shift) as u32
        };
        let span_moved =
            |s: Span| Span::new(moved(s.start, false) as usize, moved(s.end, true) as usize);
        let name_moved = |n: &String, is_this: bool| {
            if is_this {
                new_name.to_string()
            } else {
                n.clone()
            }
        };
        // A target of the old text, as the new text would say it.
        let target_moved = |t: &Target| -> Target {
            let this = t == target;
            // A renamed type is also the owner of its members and cases.
            let owner = |o: &String| match target {
                Target::Type(old) if old == o => new_name.to_string(),
                _ => o.clone(),
            };
            match t {
                // A name of the standard library's own code (`strict:` of `Json.Read`) is
                // where it was: no edit to this file moves it (decision 0077).
                Target::Local(def) if crate::check::std_ns::is_std(*def) => t.clone(),
                Target::Local(def) => Target::Local(span_moved(*def)),
                Target::Func(n) => Target::Func(name_moved(n, this)),
                Target::Type(n) => Target::Type(name_moved(n, this)),
                Target::Member(o, n) => Target::Member(owner(o), name_moved(n, this)),
                Target::Case(o, n) => Target::Case(owner(o), name_moved(n, this)),
            }
        };
        let (file, syntax) = parse_file(&renamed);
        let analysis = analyze(&file, &renamed);
        let errors =
            |diags: &[crate::diag::Diagnostic]| diags.iter().filter(|d| d.is_error()).count();
        let before = errors(&self.analysis.diags);
        if errors(&syntax) > 0 || errors(&analysis.diags) > before {
            let first = syntax
                .iter()
                .chain(&analysis.diags)
                .find(|d| d.is_error())
                .map(|d| d.message.clone())
                .unwrap_or_default();
            return Err(format!(
                "renaming it to `{new_name}` would break the program: {first}"
            ));
        }
        let after = Ide::new(&renamed, &file, &analysis);
        let sorted = |mut all: Vec<(u32, u32, Target, bool)>| {
            all.sort_by_key(|u| (u.0, u.1));
            all
        };
        let expected = self.uses.iter().map(|(s, t)| {
            let (s, (now, _)) = (span_moved(*s), after.whose(target_moved(t)));
            (s.start, s.end, now, self.whose(t.clone()).1)
        });
        let found = after.uses.iter().map(|(s, t)| {
            let (now, own) = after.whose(t.clone());
            (s.start, s.end, now, own)
        });
        if sorted(expected.collect()) != sorted(found.collect()) {
            return Err(format!(
                "renaming it to `{new_name}` would change what another name means: `{new_name}` is already something else here"
            ));
        }
        Ok(())
    }

    /// The members a value of type `ty` has: (name, kind, detail).
    fn members_of(&self, ty: &Ty) -> Vec<Completion> {
        let mut out = Vec::new();
        let item = |label: &str, kind: &'static str, detail: String| Completion {
            label: label.to_string(),
            kind,
            detail,
        };
        // One of the library's that gave way to the program's, by a name nobody can write.
        let theirs = |name: &str| name.starts_with(crate::check::std_ns::UNSAID);
        // What the program's `extend` blocks gave a type of the language's.
        if let Some(def) = self.analysis.syms.ext(ty) {
            for (p, t) in &def.properties {
                out.push(item(p, "field", t.to_string()));
            }
            for m in def.methods.iter().filter(|m| !m.is_static) {
                out.push(item(&m.name, "method", m.func_ty().to_string()));
            }
        }
        match ty {
            Ty::Option(_) if out.iter().any(|c| c.label == "Unwrap") => {}
            Ty::Option(inner) => {
                // What `?.` reaches, and what an Option has itself.
                out.push(item("Unwrap", "method", format!("{inner} Unwrap()")));
            }
            Ty::TypeName(name) => {
                if let Some(def) = self.analysis.syms.types.get(name) {
                    for c in def.cases.iter().filter(|c| !def.own.contains(&c.name)) {
                        let code = self
                            .decl(&Target::Case(name.clone(), c.name.clone()))
                            .map(|d| d.code.clone())
                            .unwrap_or_default();
                        out.push(item(&c.name, "case", code));
                    }
                    let statics = def.methods.iter().filter(|m| m.is_static);
                    for m in statics.filter(|m| !theirs(&m.name)) {
                        out.push(item(&m.name, "method", m.func_ty().to_string()));
                    }
                }
            }
            Ty::Named(name, _) => {
                if let Some(def) = self.analysis.syms.types.get(name) {
                    for f in def.fields.iter().filter(|f| !def.own.contains(&f.name)) {
                        out.push(item(&f.name, "field", f.ty.to_string()));
                    }
                    for (p, t) in def.properties.iter().filter(|(p, _)| !theirs(p)) {
                        out.push(item(p, "field", t.to_string()));
                    }
                    let methods = def.methods.iter().filter(|m| !m.is_static);
                    for m in methods.filter(|m| !theirs(&m.name)) {
                        let code = self
                            .decl(&Target::Member(name.clone(), m.name.clone()))
                            .map(|d| d.code.clone())
                            .unwrap_or_else(|| m.func_ty().to_string());
                        out.push(item(&m.name, "method", code));
                    }
                }
            }
            other => {
                for (name, t) in stdlib::members(other).unwrap_or_default() {
                    if out.iter().any(|c| c.label == name) {
                        continue;
                    }
                    let kind = if matches!(t, Ty::Func(..)) {
                        "method"
                    } else {
                        "field"
                    };
                    out.push(item(name, kind, t.to_string()));
                }
            }
        }
        out
    }

    /// The locals that can be used at `offset`, innermost declaration of each name.
    fn locals_at(&self, offset: u32) -> Vec<&crate::check::LocalDef> {
        let mut by_name: HashMap<&str, &crate::check::LocalDef> = HashMap::new();
        for d in &self.analysis.locals.defs {
            if d.span.end <= offset && offset <= d.visible_to {
                // Later declarations are deeper or newer: they win.
                let newer = by_name
                    .get(d.name.as_str())
                    .is_none_or(|old| old.span.start < d.span.start);
                if newer {
                    by_name.insert(&d.name, d);
                }
            }
        }
        let mut out: Vec<_> = by_name.into_values().collect();
        out.sort_by_key(|d| d.span.start);
        out
    }

    /// Whether `at` is inside a comment, or inside the text of a string (not inside the
    /// `{...}` of one, which is code).
    fn in_comment_or_text(&self, at: usize) -> bool {
        let at32 = at as u32;
        if let Some(t) = self
            .tokens
            .iter()
            .find(|t| t.span.start < at32 && at32 < t.span.end)
        {
            return match &t.kind {
                TokenKind::Str { parts, .. } => !parts.iter().any(|p| match p {
                    crate::syntax::lexer::StrPart::Expr { span, .. } => {
                        span.start <= at32 && at32 <= span.end
                    }
                    _ => false,
                }),
                _ => false,
            };
        }
        // Between tokens: what's been written since the last one ended.
        let from = self
            .tokens
            .iter()
            .filter(|t| t.span.end <= at32 && !matches!(t.kind, TokenKind::Eof))
            .map(|t| t.span.end as usize)
            .max()
            .unwrap_or(0);
        let gap = &self.src[from.min(at)..at];
        let line_comment = gap.rfind("//").is_some_and(|i| !gap[i..].contains('\n'));
        let block_comment = gap.rfind("/*").is_some_and(|i| !gap[i..].contains("*/"));
        line_comment || block_comment
    }

    /// The type whose body `offset` is inside, if any.
    fn type_around(&self, offset: u32) -> Option<&str> {
        self.file.decls.iter().find_map(|d| match d {
            TopDecl::Item(item) if item.span.start <= offset && offset <= item.span.end => {
                match &item.kind {
                    ItemKind::Record(r) => Some(r.name.name.as_str()),
                    ItemKind::Class(c) => Some(c.name.name.as_str()),
                    ItemKind::Enum(e) => Some(e.name.name.as_str()),
                    // Members added to a type from outside it see the type's own.
                    // (Not for a type the program didn't declare: there a bare name is
                    // never a member, decision 0062.)
                    ItemKind::Extend(x) => match &x.target.kind {
                        TypeKind::Named { path, .. } if self.ext_owner(x.target.span).is_none() => {
                            path.segments.last().map(|s| s.name.as_str())
                        }
                        _ => None,
                    },
                    _ => None,
                }
            }
            _ => None,
        })
    }

    /// What could be typed at `offset`. After a dot: the members of what's before it.
    /// Otherwise: what's in scope, the file's functions and types, and the language's
    /// own words. The editor narrows the list as the name is typed.
    pub fn completions(&self, offset: u32) -> Vec<Completion> {
        let bytes = self.src.as_bytes();
        let mut at = (offset as usize).min(bytes.len());
        while !self.src.is_char_boundary(at) {
            at -= 1;
        }
        // Nothing is offered in a comment, or in the text of a string.
        if self.in_comment_or_text(at) {
            return Vec::new();
        }
        // Back over the part of a name already typed.
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let back = |from: usize| {
            from - self.src[..from]
                .chars()
                .rev()
                .take_while(|c| word(*c))
                .map(char::len_utf8)
                .sum::<usize>()
        };
        let start = back(at);
        let after_dot = start > 0 && bytes[start - 1] == b'.';
        // `0..` is a range, not a member.
        if after_dot && start > 1 && bytes[start - 2] == b'.' {
            return Vec::new();
        }
        if after_dot {
            let mut dot = start - 1;
            let optional = dot > 0 && bytes[dot - 1] == b'?';
            if optional {
                dot -= 1;
            }
            let name = &self.src[back(dot)..dot];
            let local = |name: &str| {
                self.locals_at(dot as u32)
                    .into_iter()
                    .rev()
                    .find(|d| d.name == name)
            };
            // The standard library's modules, unless the file has its own thing so named.
            let own = local(name).is_some() || self.analysis.syms.types.contains_key(name);
            let module: &[&str] = match name {
                _ if own => &[],
                "Console" => &["Print", "Write", "ReadLine", "ReadAll"],
                "Log" => crate::check::log::LEVELS,
                "Math" => stdlib::MATH,
                "Assert" => stdlib::ASSERT,
                _ => &[],
            };
            if !module.is_empty() {
                return module
                    .iter()
                    .map(|m| Completion {
                        label: m.to_string(),
                        kind: if matches!(*m, "PI" | "E") {
                            "field"
                        } else {
                            "function"
                        },
                        detail: format!("{name}.{m}"),
                    })
                    .collect();
            }
            let known = |t: &Ty| !matches!(t, Ty::Unknown);
            let mut ty = self
                .analysis
                .types
                .ending_at(dot as u32)
                .map(|(_, t)| t)
                .filter(known);
            if ty.is_none() && start == at {
                // A line that ends at its dot doesn't parse, so what's before the dot
                // was never checked. With a name put where the cursor is, it does: the
                // same file, checked once more, says what the dot follows.
                // A second try ends the statement too: mid-edit its `;` often isn't
                // written yet.
                for hole in ["cairnHole", "cairnHole;"] {
                    let patched = format!("{}{hole}{}", &self.src[..at], &self.src[at..]);
                    let (file, _) = parse_file(&patched);
                    let analysis = analyze(&file, &patched);
                    let found = analysis
                        .types
                        .ending_at(dot as u32)
                        .map(|(_, t)| t)
                        .filter(known);
                    if let Some(mut found) = found {
                        if optional {
                            if let Ty::Option(inner) = found {
                                found = *inner;
                            }
                        }
                        // The members come from the patched file too: in the broken
                        // one, the type they belong to may not have parsed at all.
                        return Ide::new(&patched, &file, &analysis).members_of(&found);
                    }
                }
            }
            if ty.is_none() {
                // Still nothing: the name before the dot, if it's a local or a type.
                ty = local(name).map(|d| d.ty.clone()).or_else(|| {
                    self.analysis
                        .syms
                        .types
                        .contains_key(name)
                        .then(|| Ty::TypeName(name.to_string()))
                });
            }
            let Some(mut ty) = ty else {
                return Vec::new();
            };
            if optional {
                if let Ty::Option(inner) = ty {
                    ty = *inner;
                }
            }
            return self.members_of(&ty);
        }
        let mut out = Vec::new();
        let mut taken: HashSet<String> = HashSet::new();
        let mut push =
            |label: &str, kind: &'static str, detail: String, out: &mut Vec<Completion>| {
                if taken.insert(label.to_string()) {
                    out.push(Completion {
                        label: label.to_string(),
                        kind,
                        detail,
                    });
                }
            };
        let at = at;
        for d in self.locals_at(start as u32).into_iter().rev() {
            let kind = if d.kind == "function" {
                "function"
            } else {
                "variable"
            };
            push(&d.name, kind, d.ty.to_string(), &mut out);
        }
        if let Some(owner) = self.type_around(at as u32) {
            let own = self.members_of(&Ty::Named(owner.to_string(), Vec::new()));
            for c in own {
                push(&c.label, c.kind, c.detail, &mut out);
            }
        }
        for d in &self.decls {
            match &d.target {
                Target::Func(n) => push(n, "function", d.code.clone(), &mut out),
                Target::Type(n) => push(n, "type", d.code.clone(), &mut out),
                _ => {}
            }
        }
        for (name, kind) in STD_NAMES {
            push(name, kind, String::new(), &mut out);
        }
        for (word, _) in Kw::ALL {
            push(word, "keyword", String::new(), &mut out);
        }
        out
    }

    /// The file's outline: its declarations, each with what it contains.
    pub fn symbols(&self) -> Vec<Symbol> {
        let mut out = Vec::new();
        for d in &self.file.decls {
            match d {
                TopDecl::Item(item) => out.extend(symbol(item)),
                TopDecl::Stmt(s) => {
                    if let StmtKind::Let { pat, mutable, .. } = &s.kind {
                        if let PatternKind::Name(id) = &pat.kind {
                            out.push(Symbol {
                                name: id.name.clone(),
                                kind: "variable",
                                detail: if *mutable { "var" } else { "let" }.to_string(),
                                span: s.span,
                                name_span: id.span,
                                children: Vec::new(),
                            });
                        }
                    }
                }
                TopDecl::Using(..) | TopDecl::Uses(..) | TopDecl::Capability(_) => {}
            }
        }
        out
    }
}

fn symbol(item: &Item) -> Option<Symbol> {
    let children = |members: &[Item]| members.iter().filter_map(symbol).collect::<Vec<_>>();
    let make = |name: &Ident, kind: &'static str, detail: String, children: Vec<Symbol>| Symbol {
        name: name.name.clone(),
        kind,
        detail,
        span: item.span,
        name_span: name.span,
        children,
    };
    // A test's name is a string, not an identifier: the outline shows it at the start.
    let unnamed = |name: &str, kind: &'static str| Symbol {
        name: name.to_string(),
        kind,
        detail: String::new(),
        span: item.span,
        name_span: Span::new(item.span.start as usize, item.span.start as usize),
        children: Vec::new(),
    };
    Some(match &item.kind {
        ItemKind::Function(f) | ItemKind::Extern(f) => {
            make(&f.name, "function", fn_code(f, None), Vec::new())
        }
        ItemKind::Record(r) => {
            let mut kids: Vec<Symbol> = r
                .params
                .iter()
                .map(|p| Symbol {
                    name: p.name.name.clone(),
                    kind: "field",
                    detail: p.ty.as_ref().map(type_str).unwrap_or_default(),
                    span: p.span,
                    name_span: p.name.span,
                    children: Vec::new(),
                })
                .collect();
            kids.extend(children(&r.members));
            make(
                &r.name,
                "record",
                format!("({})", params_code(&r.params)),
                kids,
            )
        }
        ItemKind::Class(c) => make(&c.name, "class", String::new(), children(&c.members)),
        ItemKind::Enum(e) => {
            let mut kids: Vec<Symbol> = e
                .cases
                .iter()
                .map(|c| Symbol {
                    name: c.name.name.clone(),
                    kind: "case",
                    detail: c
                        .params
                        .as_ref()
                        .map(|ps| format!("({})", params_code(ps)))
                        .unwrap_or_default(),
                    span: c.span,
                    name_span: c.name.span,
                    children: Vec::new(),
                })
                .collect();
            kids.extend(children(&e.members));
            make(&e.name, "enum", String::new(), kids)
        }
        ItemKind::Interface(i) => make(&i.name, "interface", String::new(), children(&i.members)),
        ItemKind::Extend(x) => {
            let mut s = unnamed(&format!("extend {}", type_str(&x.target)), "extension");
            s.children = children(&x.members);
            s
        }
        // An outline entry has to be called something.
        ItemKind::Test(t) if t.name.trim().is_empty() => unnamed("(unnamed test)", "test"),
        ItemKind::Eval(e) if e.name.trim().is_empty() => unnamed("(unnamed eval)", "eval"),
        ItemKind::Test(t) => unnamed(&t.name, "test"),
        ItemKind::Eval(e) => unnamed(&e.name, "eval"),
        ItemKind::Field(f) => make(&f.name, "field", type_str(&f.ty), Vec::new()),
        ItemKind::Property(p) => make(&p.name, "property", type_str(&p.ty), Vec::new()),
        ItemKind::Constructor(c) => make(
            &c.name,
            "constructor",
            format!("({})", params_code(&c.params)),
            Vec::new(),
        ),
    })
}

/// Walks the tree for what the checker doesn't record one by one: members after a dot
/// and fields in `with`. It also notes where a name is being given to something (a
/// parameter, a label), which is never a use of a type that happens to share the name.
struct Found<'a> {
    analysis: &'a Analysis,
    /// Every name some local of the file has.
    local_names: HashSet<&'a str>,
    uses: Vec<(Span, Target)>,
    std_members: Vec<(Span, String)>,
    not_types: HashSet<(u32, u32)>,
    /// A declaration generic over a parameter: inside it, that name is the parameter.
    generic_scopes: Vec<(Span, String)>,
}

impl Found<'_> {
    /// A name being given to something here: not a use of anything.
    fn naming(&mut self, id: &Ident) {
        self.not_types.insert((id.span.start, id.span.end));
    }

    fn params(&mut self, ps: &[Param]) {
        for p in ps {
            self.naming(&p.name);
            if let Some(d) = &p.default {
                self.expr(d);
            }
        }
    }

    fn generics(&mut self, gs: &[GenericParam], scope: Span) {
        for g in gs {
            self.naming(&g.name);
            self.generic_scopes.push((scope, g.name.name.clone()));
        }
    }

    fn item(&mut self, item: &Item) {
        match &item.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => {
                self.naming(&f.name);
                self.generics(&f.generics, item.span);
                self.params(&f.params);
                match &f.body {
                    Some(FnBody::Expr(e)) => self.expr(e),
                    Some(FnBody::Block(b)) => self.block(b),
                    None => {}
                }
            }
            ItemKind::Record(r) => {
                self.generics(&r.generics, item.span);
                self.params(&r.params);
                r.members.iter().for_each(|m| self.item(m));
            }
            ItemKind::Class(c) => {
                self.generics(&c.generics, item.span);
                c.members.iter().for_each(|m| self.item(m));
            }
            ItemKind::Enum(e) => {
                self.generics(&e.generics, item.span);
                for c in &e.cases {
                    self.naming(&c.name);
                    if let Some(ps) = &c.params {
                        self.params(ps);
                    }
                }
                e.members.iter().for_each(|m| self.item(m));
            }
            ItemKind::Interface(i) => {
                self.generics(&i.generics, item.span);
                i.members.iter().for_each(|m| self.item(m));
            }
            ItemKind::Extend(x) => x.members.iter().for_each(|m| self.item(m)),
            ItemKind::Test(t) => self.block(&t.body),
            ItemKind::Eval(e) => {
                self.expr(&e.source);
                self.block(&e.body);
            }
            ItemKind::Field(f) => {
                self.naming(&f.name);
                if let Some(e) = &f.init {
                    self.expr(e);
                }
            }
            ItemKind::Property(p) => {
                self.naming(&p.name);
                self.expr(&p.body);
            }
            ItemKind::Constructor(c) => {
                self.params(&c.params);
                self.block(&c.body);
            }
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let {
                init, otherwise, ..
            } => {
                if let Some(e) = init {
                    self.expr(e);
                }
                if let Some(b) = otherwise {
                    self.block(b);
                }
            }
            StmtKind::Expr { expr, .. } => self.expr(expr),
            StmtKind::Item(item) => self.item(item),
        }
    }

    fn block(&mut self, b: &Block) {
        for s in &b.stmts {
            self.stmt(s);
        }
        if let Some(t) = &b.tail {
            self.expr(t);
        }
    }

    /// `base.name`: which declaration `name` is, from the type of `base`.
    fn member(&mut self, base: &Expr, name: &Ident, optional: bool) {
        let mut ty = self.analysis.types.of(base);
        if optional {
            if let Ty::Option(inner) = ty {
                ty = *inner;
            }
        }
        // What an `extend` block added to a type the program didn't declare: to a value
        // of the type, or (a static method) to the type's name before the dot.
        let syms = &self.analysis.syms;
        let added = match &base.kind {
            ExprKind::Name(id) if ty.is_vague() => syms
                .ext_named(&id.name)
                .map(|(_, d)| d)
                .filter(|d| d.methods.iter().any(|m| m.name == name.name && m.is_static)),
            _ => syms
                .ext(&ty)
                .filter(|d| d.method(&name.name).is_some() || d.property(&name.name).is_some()),
        };
        if let Some(def) = added {
            self.uses.push((
                name.span,
                Target::Member(def.name.clone(), name.name.clone()),
            ));
            return;
        }
        let types = &self.analysis.syms.types;
        match &ty {
            Ty::TypeName(owner) => {
                if let Some(def) = types.get(owner) {
                    if def.seen_case(&name.name).is_some() {
                        self.uses
                            .push((name.span, Target::Case(owner.clone(), name.name.clone())));
                    } else if def.method(&name.name).is_some() {
                        self.uses
                            .push((name.span, Target::Member(owner.clone(), name.name.clone())));
                    }
                }
            }
            Ty::Named(owner, _) => {
                if let Some(def) = types.get(owner) {
                    // Its own, or one an interface it implements gives it.
                    let has = def.field(&name.name).is_some()
                        || def.property(&name.name).is_some()
                        || def.method(&name.name).is_some()
                        || interface_with(self.analysis, owner, &name.name).is_some();
                    if has {
                        self.uses
                            .push((name.span, Target::Member(owner.clone(), name.name.clone())));
                    }
                }
            }
            // A value of a generic type: the checker recorded which interface's member
            // it is, from the parameter's bounds.
            Ty::Param(_) => {}
            other => {
                if let Some(t) = stdlib::member(other, &name.name) {
                    // `$U` is how the library writes "whatever the lambda gives back".
                    let shown = format!("{other}.{}: {t}", name.name).replace('$', "");
                    self.std_members.push((name.span, shown));
                }
            }
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Block(b) => {
                // Statements carry declarations the generic walk skips.
                self.block(b);
                return;
            }
            // The checker records what each bare name means as it resolves it. This is
            // the net under it: a name it resolved on a path that didn't say so is still
            // found, when no local anywhere in the file could be what it means.
            ExprKind::Name(id) => {
                let syms = &self.analysis.syms;
                let shadowed = self.local_names.contains(id.name.as_str());
                if !shadowed && syms.funcs.contains_key(&id.name) {
                    self.uses.push((id.span, Target::Func(id.name.clone())));
                } else if !shadowed && syms.types.contains_key(&id.name) {
                    self.uses.push((id.span, Target::Type(id.name.clone())));
                }
            }
            ExprKind::Call { args, .. } => {
                // A label names a parameter; the checker recorded which.
                for id in args.iter().filter_map(|a| a.name.as_ref()) {
                    self.naming(id);
                }
            }
            ExprKind::Lambda { params, .. } => self.params(params),
            ExprKind::Field { base, name } => self.member(base, name, false),
            ExprKind::OptField { base, name, .. } => self.member(base, name, true),
            ExprKind::With { base, fields } => {
                let owner = match self.analysis.types.of(base) {
                    Ty::Named(owner, _) => Some(owner),
                    _ => None,
                };
                // Where the program took the name of a field of the library's for a member of its
                // own, this is still the library's (`whose`).
                let taken = |o: &String, name: &Ident| {
                    (self.analysis.syms.types.get(o)).is_some_and(|d| d.own.contains(&name.name))
                };
                for (name, _) in fields {
                    self.naming(name);
                    if let Some(owner) = &owner {
                        let field = match taken(owner, name) {
                            true => crate::check::std_ns::unsaid(&name.name),
                            false => name.name.clone(),
                        };
                        self.uses
                            .push((name.span, Target::Member(owner.clone(), field)));
                    }
                }
            }
            _ => {}
        }
        walk::children(e, &mut |child| self.expr(child));
    }
}
