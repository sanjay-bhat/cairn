//! What an editor asks about a file (Phase 3, milestone 4): what's under the cursor, where
//! it's declared, where else it's used, what could be typed next, and the file's outline.
//!
//! Everything here is answered from what the compiler already computed (the syntax tree
//! and the checker's `Analysis`), in byte offsets into the source. The language server
//! (`cairn lsp`) is one caller; it turns offsets into an editor's lines and columns.

use crate::check::stdlib;
use crate::check::symbols::DefKind;
use crate::check::ty::Ty;
use crate::check::{Analysis, Named};
use crate::diag::Span;
use crate::syntax::ast::*;
use crate::syntax::lexer::{lex, Kw, Token, TokenKind, P};
use crate::syntax::outline::type_str;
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

/// Methods the language itself looks for by name (to print, compare and hash a value):
/// renaming one would change what the program does, not just what it's called.
const KNOWN_METHODS: &[&str] = &["ToString", "Equals", "GetHashCode", "CompareTo"];

/// Names the language and its standard library provide, offered where a name can start.
const STD_NAMES: &[(&str, &str)] = &[
    ("Console", "module"),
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
            .filter(|d| {
                d.methods.iter().any(|m| m.name == name)
                    || d.properties.iter().any(|(p, _)| p == name)
            })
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
                if let TypeKind::Named { path, .. } = &x.target.kind {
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
        let mut seen: HashSet<(u32, u32)> = HashSet::new();
        let mut out: Vec<(Span, Target)> = Vec::new();
        let mut add = |span: Span, target: Target, out: &mut Vec<(Span, Target)>| {
            if !span.is_empty() && seen.insert((span.start, span.end)) {
                out.push((span, target));
            }
        };
        // Locals first: the checker knows exactly which declaration each use means.
        for d in &self.analysis.locals.defs {
            add(d.span, Target::Local(d.span), &mut out);
        }
        for (at, def) in &self.analysis.locals.uses {
            add(*at, Target::Local(*def), &mut out);
        }
        for (at, named) in &self.analysis.locals.names {
            let target = match named {
                Named::Func(n) => Target::Func(n.clone()),
                Named::Type(n) => Target::Type(n.clone()),
                Named::Member(o, n) => Target::Member(o.clone(), n.clone()),
            };
            add(*at, target, &mut out);
        }
        for d in &self.decls {
            add(d.name, d.target.clone(), &mut out);
        }
        // Members and cases written after a dot, or in a pattern: found in the tree.
        let mut found = Found {
            analysis: self.analysis,
            uses: Vec::new(),
            std_members: Vec::new(),
        };
        for d in &self.file.decls {
            match d {
                TopDecl::Item(item) => found.item(item),
                TopDecl::Stmt(s) => found.stmt(s),
                TopDecl::Using(..) | TopDecl::Uses(..) => {}
            }
        }
        for (span, target) in found.uses {
            add(span, target, &mut out);
        }
        self.std_members = found.std_members;
        // A method that implements an interface's is the same name as the interface's:
        // they're found, and renamed, together.
        let analysis = self.analysis;
        let through_interface = |target: Target| match &target {
            Target::Member(owner, name) => match interface_with(analysis, owner, name) {
                Some(interface) => Target::Member(interface, name.clone()),
                None => target,
            },
            _ => target,
        };
        let out: Vec<(Span, Target)> = out
            .into_iter()
            .map(|(span, target)| (span, through_interface(target)))
            .collect();
        let mut out = out;
        for d in &mut self.decls {
            d.target = through_interface(d.target.clone());
        }
        // Types named in annotations (`List<Cell>`, `Cell c`): any name that is a type of
        // this file and isn't something else already. Not after a dot: that's a member.
        let types = &self.analysis.syms.types;
        for (i, t) in self.tokens.iter().enumerate() {
            let TokenKind::Ident(name) = &t.kind else {
                continue;
            };
            let after_dot = i > 0
                && matches!(
                    self.tokens[i - 1].kind,
                    TokenKind::Punct(P::Dot | P::QuestionDot)
                );
            if !after_dot && types.contains_key(name) {
                add(t.span, Target::Type(name.clone()), &mut out);
            }
        }
        self.uses = out;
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
        if matches!(ty, Ty::Unknown | Ty::Never) {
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
            .collect();
        out.sort_by_key(|s| s.start);
        out
    }

    /// The name at `offset` if it can be renamed: one declared in this file.
    pub fn can_rename(&self, offset: u32) -> Option<Span> {
        let (span, target) = self.at(offset)?;
        let declared = match target {
            Target::Local(_) => true,
            Target::Member(_, name) if KNOWN_METHODS.contains(&name.as_str()) => false,
            other => self.decl(other).is_some(),
        };
        declared.then_some(*span)
    }

    /// The edits that rename the name at `offset` everywhere, or why it can't be done.
    pub fn rename(&self, offset: u32, new_name: &str) -> Result<Vec<(Span, String)>, String> {
        if self.can_rename(offset).is_none() {
            return Err("there is nothing here that can be renamed".to_string());
        }
        let (tokens, diags) = lex(new_name);
        let is_name = diags.is_empty()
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
        Ok(self
            .references(offset, true)
            .into_iter()
            .map(|s| (s, new_name.to_string()))
            .collect())
    }

    /// The members a value of type `ty` has: (name, kind, detail).
    fn members_of(&self, ty: &Ty) -> Vec<Completion> {
        let mut out = Vec::new();
        let item = |label: &str, kind: &'static str, detail: String| Completion {
            label: label.to_string(),
            kind,
            detail,
        };
        match ty {
            Ty::Option(inner) => {
                // What `?.` reaches, and what an Option has itself.
                out.push(item("Unwrap", "method", format!("{inner} Unwrap()")));
            }
            Ty::TypeName(name) => {
                if let Some(def) = self.analysis.syms.types.get(name) {
                    for c in &def.cases {
                        let code = self
                            .decl(&Target::Case(name.clone(), c.name.clone()))
                            .map(|d| d.code.clone())
                            .unwrap_or_default();
                        out.push(item(&c.name, "case", code));
                    }
                    for m in def.methods.iter().filter(|m| m.is_static) {
                        out.push(item(&m.name, "method", m.func_ty().to_string()));
                    }
                }
            }
            Ty::Named(name, _) => {
                if let Some(def) = self.analysis.syms.types.get(name) {
                    for f in &def.fields {
                        out.push(item(&f.name, "field", f.ty.to_string()));
                    }
                    for (p, t) in &def.properties {
                        out.push(item(p, "field", t.to_string()));
                    }
                    for m in def.methods.iter().filter(|m| !m.is_static) {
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

    /// The type whose body `offset` is inside, if any.
    fn type_around(&self, offset: u32) -> Option<&str> {
        self.file.decls.iter().find_map(|d| match d {
            TopDecl::Item(item) if item.span.start <= offset && offset <= item.span.end => {
                match &item.kind {
                    ItemKind::Record(r) => Some(r.name.name.as_str()),
                    ItemKind::Class(c) => Some(c.name.name.as_str()),
                    ItemKind::Enum(e) => Some(e.name.name.as_str()),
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
        let at = (offset as usize).min(bytes.len());
        // Back over the part of a name already typed.
        let mut start = at;
        while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
            start -= 1;
        }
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
            let mut ty = self
                .analysis
                .types
                .ending_at(dot as u32)
                .map(|(_, t)| t)
                .filter(|t| !matches!(t, Ty::Unknown));
            if ty.is_none() {
                // Mid-edit the line may not parse: fall back on the name before the dot.
                let mut from = dot;
                while from > 0
                    && (bytes[from - 1].is_ascii_alphanumeric() || bytes[from - 1] == b'_')
                {
                    from -= 1;
                }
                let name = &self.src[from..dot];
                ty = self
                    .locals_at(from as u32)
                    .into_iter()
                    .rev()
                    .find(|d| d.name == name)
                    .map(|d| d.ty.clone())
                    .or_else(|| {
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
                TopDecl::Using(..) | TopDecl::Uses(..) => {}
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

/// Walks the tree for the names the checker doesn't record one by one: members after a
/// dot, fields in `with`, and cases in patterns.
struct Found<'a> {
    analysis: &'a Analysis,
    uses: Vec<(Span, Target)>,
    std_members: Vec<(Span, String)>,
}

impl Found<'_> {
    fn item(&mut self, item: &Item) {
        let params = |me: &mut Self, ps: &[Param]| {
            for p in ps {
                if let Some(d) = &p.default {
                    me.expr(d);
                }
            }
        };
        match &item.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => {
                params(self, &f.params);
                match &f.body {
                    Some(FnBody::Expr(e)) => self.expr(e),
                    Some(FnBody::Block(b)) => self.block(b),
                    None => {}
                }
            }
            ItemKind::Record(r) => {
                params(self, &r.params);
                r.members.iter().for_each(|m| self.item(m));
            }
            ItemKind::Class(c) => c.members.iter().for_each(|m| self.item(m)),
            ItemKind::Enum(e) => e.members.iter().for_each(|m| self.item(m)),
            ItemKind::Interface(i) => i.members.iter().for_each(|m| self.item(m)),
            ItemKind::Extend(x) => x.members.iter().for_each(|m| self.item(m)),
            ItemKind::Test(t) => self.block(&t.body),
            ItemKind::Eval(e) => {
                self.pattern(&e.pat);
                self.expr(&e.source);
                self.block(&e.body);
            }
            ItemKind::Field(f) => {
                if let Some(e) = &f.init {
                    self.expr(e);
                }
            }
            ItemKind::Property(p) => self.expr(&p.body),
            ItemKind::Constructor(c) => {
                params(self, &c.params);
                self.block(&c.body);
            }
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let { pat, init, .. } => {
                self.pattern(pat);
                if let Some(e) = init {
                    self.expr(e);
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

    /// The enum a case named `name` belongs to, when the name alone says: exactly one
    /// enum of the file has it.
    fn enum_of(&self, name: &str) -> Option<String> {
        let mut owners = self
            .analysis
            .syms
            .types
            .values()
            .filter(|d| d.kind == DefKind::Enum && d.case(name).is_some());
        let first = owners.next()?;
        owners.next().is_none().then(|| first.name.clone())
    }

    fn pattern(&mut self, p: &Pattern) {
        match &p.kind {
            PatternKind::Name(id) => {
                // A lone name is a binding unless it's a case; bindings are locals, which
                // the checker recorded, and those come first when the lists are joined.
                if let Some(owner) = self.enum_of(&id.name) {
                    self.uses
                        .push((id.span, Target::Case(owner, id.name.clone())));
                }
            }
            PatternKind::Case { path, args } => {
                if let Some(last) = path.segments.last() {
                    let owner = match path.segments.len() {
                        1 => self.enum_of(&last.name),
                        n => Some(path.segments[n - 2].name.clone()),
                    };
                    if let Some(owner) = owner {
                        if self
                            .analysis
                            .syms
                            .types
                            .get(&owner)
                            .is_some_and(|d| d.case(&last.name).is_some())
                        {
                            self.uses
                                .push((last.span, Target::Case(owner, last.name.clone())));
                        }
                    }
                }
                for a in args.iter().flatten() {
                    self.pattern(a);
                }
            }
            PatternKind::Tuple(ps) => ps.iter().for_each(|p| self.pattern(p)),
            PatternKind::Wild | PatternKind::Lit(_) => {}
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
        let types = &self.analysis.syms.types;
        match &ty {
            Ty::TypeName(owner) => {
                if let Some(def) = types.get(owner) {
                    if def.case(&name.name).is_some() {
                        self.uses
                            .push((name.span, Target::Case(owner.clone(), name.name.clone())));
                    } else if def.methods.iter().any(|m| m.name == name.name) {
                        self.uses
                            .push((name.span, Target::Member(owner.clone(), name.name.clone())));
                    }
                }
            }
            Ty::Named(owner, _) => {
                if let Some(def) = types.get(owner) {
                    // Its own, or one an interface it implements gives it.
                    let has = def.fields.iter().any(|f| f.name == name.name)
                        || def.properties.iter().any(|(p, _)| *p == name.name)
                        || def.methods.iter().any(|m| m.name == name.name)
                        || interface_with(self.analysis, owner, &name.name).is_some();
                    if has {
                        self.uses
                            .push((name.span, Target::Member(owner.clone(), name.name.clone())));
                    }
                }
            }
            // A value of a generic type: its methods come from the interfaces it's
            // bound by. The one interface of the file with a method of this name is it.
            Ty::Param(_) => {
                let mut owners = types.values().filter(|d| {
                    d.kind == DefKind::Interface
                        && (d.methods.iter().any(|m| m.name == name.name)
                            || d.properties.iter().any(|(p, _)| *p == name.name))
                });
                if let (Some(owner), None) = (owners.next(), owners.next()) {
                    self.uses.push((
                        name.span,
                        Target::Member(owner.name.clone(), name.name.clone()),
                    ));
                }
            }
            other => {
                if let Some(t) = stdlib::member(other, &name.name) {
                    self.std_members
                        .push((name.span, format!("{other}.{}: {t}", name.name)));
                }
            }
        }
    }

    /// `Person(Name: "Ada")`, `Scale(by: 2)`: an argument's name is the name of the field
    /// or parameter it fills.
    fn named_args(&mut self, callee: &Expr, args: &[Arg]) {
        let syms = &self.analysis.syms;
        let callee = match &callee.kind {
            ExprKind::Generic { base, .. } => base,
            _ => callee,
        };
        // The parameters being filled, and the record whose fields they are, if they are.
        let (params, record): (Vec<_>, Option<&str>) = match &callee.kind {
            ExprKind::Name(id) => {
                let shadowed = self.analysis.locals.defs.iter().any(|d| d.name == id.name);
                if let Some(def) = syms.types.get(&id.name) {
                    // A record's parameters are its fields; a class's constructor has
                    // parameters of its own.
                    match &def.ctor {
                        Some(ctor) if def.kind != DefKind::Record => (ctor.clone(), None),
                        _ => (Vec::new(), Some(def.name.as_str())),
                    }
                } else if let (Some(f), false) = (syms.funcs.get(&id.name), shadowed) {
                    (f.params.clone(), None)
                } else {
                    return;
                }
            }
            ExprKind::Field { base, name } => {
                let owner = match self.analysis.types.of(base) {
                    Ty::Named(owner, _) | Ty::TypeName(owner) => owner,
                    _ => return,
                };
                match syms
                    .types
                    .get(&owner)
                    .and_then(|d| d.methods.iter().find(|m| m.name == name.name))
                {
                    Some(m) => (m.params.clone(), None),
                    None => return,
                }
            }
            _ => return,
        };
        for arg in args {
            let Some(name) = &arg.name else { continue };
            if let Some(owner) = record {
                self.uses.push((
                    name.span,
                    Target::Member(owner.to_string(), name.name.clone()),
                ));
            } else if let Some(p) = params.iter().find(|p| p.name == name.name) {
                if !p.span.is_empty() {
                    self.uses.push((name.span, Target::Local(p.span)));
                }
            }
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Block(b) => {
                // Statements carry patterns and declarations the generic walk skips.
                self.block(b);
                return;
            }
            // The checker records what each bare name means as it resolves it. This is
            // the net under it: a name it resolved on a path that didn't say so is still
            // found, when no local anywhere in the file could be what it means.
            ExprKind::Name(id) => {
                let syms = &self.analysis.syms;
                let shadowed = self.analysis.locals.defs.iter().any(|d| d.name == id.name);
                if !shadowed && syms.funcs.contains_key(&id.name) {
                    self.uses.push((id.span, Target::Func(id.name.clone())));
                } else if !shadowed && syms.types.contains_key(&id.name) {
                    self.uses.push((id.span, Target::Type(id.name.clone())));
                }
            }
            ExprKind::Call { callee, args } if args.iter().any(|a| a.name.is_some()) => {
                self.named_args(callee, args);
            }
            ExprKind::Field { base, name } => self.member(base, name, false),
            ExprKind::OptField { base, name, .. } => self.member(base, name, true),
            ExprKind::With { base, fields } => {
                if let Ty::Named(owner, _) = self.analysis.types.of(base) {
                    for (name, _) in fields {
                        self.uses
                            .push((name.span, Target::Member(owner.clone(), name.name.clone())));
                    }
                }
            }
            ExprKind::Match { arms, .. } => {
                for arm in arms {
                    self.pattern(&arm.pat);
                }
            }
            ExprKind::Is { pat, .. } => self.pattern(pat),
            ExprKind::Foreach { pat, .. } => self.pattern(pat),
            ExprKind::For {
                init: Some(init), ..
            } => {
                if let StmtKind::Let { pat, .. } = &init.kind {
                    self.pattern(pat);
                }
            }
            _ => {}
        }
        walk::children(e, &mut |child| self.expr(child));
    }
}
