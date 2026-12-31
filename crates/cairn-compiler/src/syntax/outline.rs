//! A one-line-per-declaration summary of a parsed file: `cairn check --emit outline`.
//! Useful for seeing at a glance how the parser read a program.

/// The word before a capability that other packages may name.
fn offered(c: &CapabilityDecl) -> &'static str {
    match c.public {
        true => "public ",
        false => "",
    }
}

use super::ast::*;
use crate::check::defaults::WhenLeftOut;

pub fn outline(file: &File) -> String {
    let mut out = String::new();
    for decl in &file.decls {
        match decl {
            TopDecl::Using(path, _) => line(&mut out, 0, &format!("using {}", path)),
            TopDecl::Uses(caps, _) => line(&mut out, 0, &format!("uses {}", names(caps))),
            TopDecl::Capability(c) => line(
                &mut out,
                0,
                &format!(
                    "{}capability {} : {}",
                    offered(c),
                    c.name.name,
                    c.parent.name
                ),
            ),
            TopDecl::Item(item) => item_outline(&mut out, 0, item),
            TopDecl::Stmt(stmt) => line(&mut out, 0, &format!("statement: {}", stmt_summary(stmt))),
        }
    }
    out
}

/// What other files of a project can use of this one (decisions 0039 and 0040): its `using`
/// lines, which say what its signatures' names mean, and every declaration's signature,
/// with no bodies, tests or statements. Two versions of a file with the same interface
/// check every other file the same way, so the database compares these.
///
/// What the file is to its project says what its top-level `let`s are. A source file's are
/// constants: each is listed with its type, written or its one literal's. Its value isn't:
/// no other file's check depends on it, and the project's constants are worked out after
/// every edit. The entry file's are globals, which no other file can use; their names are
/// listed, so that reaching for one is answered with why not. A test file's are its own.
///
/// Anything another file's check reads has to be here, or that file's kept check goes
/// stale: the database's tests make every one-line and one-word edit to a sample project
/// and compare the kept checks with fresh ones.
pub fn interface(file: &File, role: crate::project::Role) -> String {
    use crate::project::Role;
    let constants = role == Role::Source;
    let mut out = String::new();
    for decl in &file.decls {
        match decl {
            TopDecl::Using(path, _) => line(&mut out, 0, &format!("using {path}")),
            // What `uses` clauses in every file may name, and what covers it (decision 0093).
            TopDecl::Capability(c) => line(
                &mut out,
                0,
                &format!(
                    "{}capability {} : {};",
                    offered(c),
                    c.name.name,
                    c.parent.name
                ),
            ),
            TopDecl::Item(item) => {
                if matches!(item.kind, ItemKind::Test(_) | ItemKind::Eval(_)) {
                    continue;
                }
                // Of something `private`, another file is told only that it is there
                // (so that reaching for it can be answered with why not). Its signature
                // can change without any other file being checked again.
                let name = match &item.kind {
                    ItemKind::Function(f) | ItemKind::Extern(f) => Some(&f.name),
                    ItemKind::Record(r) => Some(&r.name),
                    ItemKind::Class(c) => Some(&c.name),
                    ItemKind::Enum(e) => Some(&e.name),
                    ItemKind::Interface(i) => Some(&i.name),
                    _ => None,
                };
                if let (true, Some(name)) = (item.private, name) {
                    line(&mut out, 0, &format!("private {}", name.name));
                    continue;
                }
                let (offered, kept) = without_private(item);
                item_outline(&mut out, 0, &offered);
                for name in kept {
                    line(&mut out, 1, &format!("private {name}"));
                }
                defaults(&mut out, &offered);
                shape(&mut out, &offered);
            }
            TopDecl::Stmt(Stmt {
                kind: StmtKind::Let { pat, .. },
                ..
            }) if role == Role::Entry => {
                let mut bound_names = Vec::new();
                bound(pat, &mut bound_names);
                for (_, name) in bound_names {
                    line(&mut out, 0, &format!("global {name}"));
                }
            }
            TopDecl::Stmt(stmt) if constants => {
                let Some((name, private)) = crate::project::constant_name(stmt) else {
                    continue;
                };
                let StmtKind::Let {
                    public, ty, init, ..
                } = &stmt.kind
                else {
                    continue;
                };
                if private {
                    line(&mut out, 0, &format!("private {}", name.name));
                    continue;
                }
                let of = match (ty, init.as_ref().and_then(crate::project::literal_kind)) {
                    (Some(t), _) => type_str(t),
                    (None, Some(kind)) => kind.to_string(),
                    (None, None) => "?".to_string(),
                };
                let public = if *public { "public " } else { "" };
                line(&mut out, 0, &format!("{public}let {}: {of}", name.name));
            }
            TopDecl::Uses(..) | TopDecl::Stmt(_) => {}
        }
    }
    out
}

/// A type or an `extend` block without its `private` members, and their names.
fn without_private(item: &Item) -> (Item, Vec<String>) {
    let mut item = item.clone();
    let mut kept = Vec::new();
    let members = match &mut item.kind {
        ItemKind::Record(r) => &mut r.members,
        ItemKind::Class(c) => &mut c.members,
        ItemKind::Enum(e) => &mut e.members,
        ItemKind::Interface(i) => &mut i.members,
        ItemKind::Extend(x) => &mut x.members,
        _ => return (item, kept),
    };
    members.retain(|m| {
        if !m.private {
            return true;
        }
        kept.push(match &m.kind {
            ItemKind::Function(f) => f.name.name.clone(),
            ItemKind::Field(f) => f.name.name.clone(),
            ItemKind::Property(p) => p.name.name.clone(),
            ItemKind::Constructor(_) => "()".to_string(),
            _ => String::new(),
        });
        false
    });
    (item, kept)
}

/// What the outline's lines leave out of a type that another file's check reads: its type
/// parameters, in order, and which of an interface's methods have a default body (a type
/// that implements the interface needn't write those).
fn shape(out: &mut String, item: &Item) {
    let (name, generics) = match &item.kind {
        ItemKind::Record(r) => (&r.name, &r.generics),
        ItemKind::Class(c) => (&c.name, &c.generics),
        ItemKind::Enum(e) => (&e.name, &e.generics),
        ItemKind::Interface(i) => (&i.name, &i.generics),
        _ => return,
    };
    if !generics.is_empty() {
        let g: Vec<&str> = generics.iter().map(|g| g.name.name.as_str()).collect();
        line(out, 1, &format!("generics {}<{}>", name.name, g.join(", ")));
    }
    if let ItemKind::Interface(i) = &item.kind {
        for m in &i.members {
            if let ItemKind::Function(f) = &m.kind {
                if f.body.is_some() {
                    line(out, 1, &format!("default {}", f.name.name));
                }
            }
        }
    }
}

/// Which parameters have a default value, which a caller may leave out: the outline's
/// signatures don't say.
fn defaults(out: &mut String, item: &Item) {
    let mut mark = |name: &str, params: &[Param]| {
        if params.iter().any(|p| p.default.is_some()) {
            // And what each is: a method's has to be its interface's (decision 0141).
            let each: Vec<String> = (params.iter())
                .map(|p| (p.default.as_ref()).map_or("-".to_string(), |d| WhenLeftOut::of(d).key))
                .collect();
            line(out, 1, &format!("defaults {name} {}", each.join(", ")));
        }
    };
    let members: &[Item] = match &item.kind {
        ItemKind::Function(f) | ItemKind::Extern(f) => {
            mark(&f.name.name, &f.params);
            &[]
        }
        ItemKind::Constructor(c) => {
            mark(&c.name.name, &c.params);
            &[]
        }
        ItemKind::Record(r) => {
            mark(&r.name.name, &r.params);
            &r.members
        }
        ItemKind::Class(c) => &c.members,
        ItemKind::Enum(e) => &e.members,
        ItemKind::Interface(i) => &i.members,
        ItemKind::Extend(x) => &x.members,
        _ => &[],
    };
    for m in members {
        defaults(out, m);
    }
}

/// The names a file declares at its top level, each with what it is (`cairn check --emit
/// names`, one `kind name` a line): `fn`, `record`, `class`, `enum`, `interface`, `extend`
/// for a type it extends, and `let` for every name a top-level `let` or `var` binds, through
/// any pattern. An enum's cases and a constructor in a pattern aren't declarations. Read from
/// the syntax tree, so modifiers, attributes and the shape of a return type can't hide one:
/// a judge of someone else's code asks this before trusting what its tests' names mean, and
/// that a type the task defines is still that kind of type.
pub fn top_level_names(file: &File) -> Vec<(&'static str, String)> {
    let mut names = Vec::new();
    for decl in &file.decls {
        match decl {
            TopDecl::Item(item) => match &item.kind {
                ItemKind::Function(f) | ItemKind::Extern(f) => {
                    names.push(("fn", f.name.name.clone()))
                }
                ItemKind::Record(r) => names.push(("record", r.name.name.clone())),
                ItemKind::Class(c) => names.push(("class", c.name.name.clone())),
                ItemKind::Enum(e) => names.push(("enum", e.name.name.clone())),
                ItemKind::Interface(i) => names.push(("interface", i.name.name.clone())),
                ItemKind::Extend(x) => {
                    if let TypeKind::Named { path, .. } = &x.target.kind {
                        names.push(("extend", path.to_string()));
                    }
                }
                _ => {}
            },
            TopDecl::Stmt(stmt) => {
                if let StmtKind::Let { pat, .. } = &stmt.kind {
                    bound(pat, &mut names);
                }
            }
            TopDecl::Using(..) | TopDecl::Uses(..) | TopDecl::Capability(_) => {}
        }
    }
    names
}

/// The names a pattern binds.
fn bound(pat: &Pattern, names: &mut Vec<(&'static str, String)>) {
    match &pat.kind {
        PatternKind::Name(id) => names.push(("let", id.name.clone())),
        PatternKind::Case {
            args: Some(args), ..
        }
        | PatternKind::Tuple(args)
        | PatternKind::List { items: args, .. } => {
            for a in args {
                bound(a, names);
            }
        }
        PatternKind::Case { args: None, .. } | PatternKind::Wild | PatternKind::Lit(_) => {}
    }
}

fn line(out: &mut String, depth: usize, text: &str) {
    out.push_str(&"  ".repeat(depth));
    out.push_str(text);
    out.push('\n');
}

fn names(ids: &[Ident]) -> String {
    ids.iter()
        .map(|i| i.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn type_str(t: &Type) -> String {
    match &t.kind {
        TypeKind::Named { path, args, uses } => {
            let mut s = path.to_string();
            if !args.is_empty() {
                s.push('<');
                s.push_str(&args.iter().map(type_str).collect::<Vec<_>>().join(", "));
                s.push('>');
            }
            if !uses.is_empty() {
                s.push_str(" uses ");
                s.push_str(&names(uses));
            }
            s
        }
        TypeKind::Tuple(ts) => format!(
            "({})",
            ts.iter().map(type_str).collect::<Vec<_>>().join(", ")
        ),
        TypeKind::Optional(inner) => format!("{}?", type_str(inner)),
        TypeKind::Unknown => "_".to_string(),
    }
}

fn params_str(ps: &[Param]) -> String {
    ps.iter()
        .map(|p| match &p.ty {
            Some(t) => format!("{} {}", type_str(t), p.name.name),
            None => p.name.name.clone(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// An attribute as written, its arguments shown where they are literals: an interface
/// carries `[Deprecated("why", use: "New")]` whole, so a reader sees it and a change to it
/// reaches the files that use the declaration.
fn attribute(a: &Attribute) -> String {
    if a.args.is_empty() {
        return format!("[{}]", a.path);
    }
    let args: Vec<String> = a
        .args
        .iter()
        .map(|arg| {
            let value = match &arg.value.kind {
                ExprKind::Lit(Lit::Str(parts)) => {
                    let text: Option<String> = parts
                        .iter()
                        .map(|p| match p {
                            StrSegment::Text(t) => Some(t.clone()),
                            _ => None,
                        })
                        .collect();
                    text.map_or("...".into(), |t| format!("{t:?}"))
                }
                ExprKind::Lit(Lit::Int { text, .. } | Lit::Float { text, .. }) => text.clone(),
                ExprKind::Lit(Lit::Bool(b)) => b.to_string(),
                _ => "...".into(),
            };
            match &arg.name {
                Some(n) => format!("{}: {value}", n.name),
                None => value,
            }
        })
        .collect();
    format!("[{}({})]", a.path, args.join(", "))
}

fn prefix(item: &Item) -> String {
    let mut s = String::new();
    for a in &item.attrs {
        s.push_str(&attribute(a));
        s.push(' ');
    }
    if item.public {
        s.push_str("public ");
    }
    if item.private {
        s.push_str("private ");
    }
    if item.is_static {
        s.push_str("static ");
    }
    if item.opaque {
        s.push_str("opaque ");
    }
    s
}

fn fn_sig(f: &FnDecl) -> String {
    let mut s = String::from(if f.is_async { "async fn " } else { "fn " });
    s.push_str(&format!("{} {}", type_str(&f.ret), f.name.name));
    if !f.generics.is_empty() {
        let g: Vec<_> = f.generics.iter().map(|g| g.name.name.as_str()).collect();
        s.push_str(&format!("<{}>", g.join(", ")));
    }
    s.push_str(&format!("({})", params_str(&f.params)));
    if !f.uses.is_empty() {
        s.push_str(&format!(" uses {}", names(&f.uses)));
    }
    for w in &f.where_clauses {
        let b: Vec<_> = w.bounds.iter().map(type_str).collect();
        s.push_str(&format!(" where {} : {}", w.param.name, b.join(", ")));
    }
    s
}

fn item_outline(out: &mut String, depth: usize, item: &Item) {
    let p = prefix(item);
    let implements = |ts: &[Type]| {
        if ts.is_empty() {
            String::new()
        } else {
            format!(
                " : {}",
                ts.iter().map(type_str).collect::<Vec<_>>().join(", ")
            )
        }
    };
    match &item.kind {
        ItemKind::Function(f) => line(out, depth, &format!("{p}{}", fn_sig(f))),
        ItemKind::Extern(f) => line(out, depth, &format!("{p}extern {}", fn_sig(f))),
        ItemKind::Record(r) => {
            line(
                out,
                depth,
                &format!(
                    "{p}record {}({}){}",
                    r.name.name,
                    params_str(&r.params),
                    implements(&r.implements)
                ),
            );
            for m in &r.members {
                item_outline(out, depth + 1, m);
            }
        }
        ItemKind::Class(c) => {
            line(
                out,
                depth,
                &format!(
                    "{p}{}class {}{}",
                    if c.is_extern { "extern " } else { "" },
                    c.name.name,
                    implements(&c.implements)
                ),
            );
            for m in &c.members {
                item_outline(out, depth + 1, m);
            }
        }
        ItemKind::Enum(e) => {
            let cases: Vec<_> = e
                .cases
                .iter()
                .map(|c| match &c.params {
                    Some(ps) => format!("{}({})", c.name.name, params_str(ps)),
                    None => c.name.name.clone(),
                })
                .collect();
            line(
                out,
                depth,
                &format!(
                    "{p}enum {}{} {{ {} }}",
                    e.name.name,
                    implements(&e.implements),
                    cases.join(", ")
                ),
            );
            for m in &e.members {
                item_outline(out, depth + 1, m);
            }
        }
        ItemKind::Interface(i) => {
            line(out, depth, &format!("{p}interface {}", i.name.name));
            for m in &i.members {
                item_outline(out, depth + 1, m);
            }
        }
        ItemKind::Extend(x) => {
            line(
                out,
                depth,
                &format!(
                    "{p}extend {}{}",
                    type_str(&x.target),
                    implements(&x.implements)
                ),
            );
            for m in &x.members {
                item_outline(out, depth + 1, m);
            }
        }
        ItemKind::Test(t) => {
            let n = t.body.stmts.len() + usize::from(t.body.tail.is_some());
            let word = if n == 1 { "statement" } else { "statements" };
            line(out, depth, &format!("{p}test \"{}\" ({n} {word})", t.name))
        }
        ItemKind::Eval(e) => line(out, depth, &format!("{p}eval \"{}\"", e.name)),
        ItemKind::Field(f) => line(
            out,
            depth,
            &format!("{p}field {} {}", type_str(&f.ty), f.name.name),
        ),
        ItemKind::Property(pr) => line(
            out,
            depth,
            &format!("{p}property {} {}", type_str(&pr.ty), pr.name.name),
        ),
        ItemKind::Constructor(c) => line(
            out,
            depth,
            &format!("{p}constructor {}({})", c.name.name, params_str(&c.params)),
        ),
    }
}

fn stmt_summary(stmt: &Stmt) -> String {
    match &stmt.kind {
        StmtKind::Let { mutable, pat, .. } => {
            format!(
                "{} {}",
                if *mutable { "var" } else { "let" },
                pattern_str(pat)
            )
        }
        StmtKind::Expr { expr, .. } => expr_kind_name(&expr.kind).to_string(),
        StmtKind::Item(_) => "local declaration".into(),
    }
}

fn pattern_str(p: &Pattern) -> String {
    match &p.kind {
        PatternKind::Wild => "_".into(),
        PatternKind::Lit(_) => "literal".into(),
        PatternKind::Name(n) => n.name.clone(),
        PatternKind::Case { path, args } => match args {
            Some(a) => format!(
                "{}({})",
                path,
                a.iter().map(pattern_str).collect::<Vec<_>>().join(", ")
            ),
            None => path.to_string(),
        },
        PatternKind::Tuple(ps) => format!(
            "({})",
            ps.iter().map(pattern_str).collect::<Vec<_>>().join(", ")
        ),
        PatternKind::List { items, rest } => list_pattern_str(items, *rest, pattern_str),
    }
}

/// A list pattern written out, with `..` where it stands: `[first, .., last]`.
pub fn list_pattern_str(
    items: &[Pattern],
    rest: Option<usize>,
    each: impl Fn(&Pattern) -> String,
) -> String {
    let mut parts: Vec<String> = items.iter().map(each).collect();
    if let Some(at) = rest {
        parts.insert(at.min(parts.len()), "..".into());
    }
    format!("[{}]", parts.join(", "))
}

fn expr_kind_name(k: &ExprKind) -> &'static str {
    match k {
        ExprKind::Call { .. } => "call",
        ExprKind::Match { .. } => "match",
        ExprKind::If { .. } => "if",
        ExprKind::Foreach { .. } => "foreach",
        ExprKind::While { .. } => "while",
        ExprKind::For { .. } => "for",
        ExprKind::Assign { .. } => "assignment",
        ExprKind::Block(_) => "block",
        _ => "expression",
    }
}

/// What other files can use of this one, written as Cairn declarations without bodies
/// (decision 0040; `cairn check --emit interface`): every declaration that isn't
/// `private`, with the first paragraph of its doc comment. Of an opaque type, its name
/// and its methods and properties, and nothing it is made of. With `public_only`, only
/// what other packages see. It is made from the same tree the database's `interface`
/// is, so it can't say something the compiler doesn't believe.
pub fn declarations(file: &File, public_only: bool) -> String {
    let mut out = String::new();
    let shown = |public: bool, private: bool| !private && (public || !public_only);
    for decl in &file.decls {
        match decl {
            TopDecl::Item(item) => {
                // An `extend` block carries no word of its own: it is shown for what
                // is in it, and for what it makes its type implement.
                let extend = matches!(item.kind, ItemKind::Extend(_)) && !item.private;
                if !extend && !shown(item.public, item.private) {
                    continue;
                }
                let before = out.len();
                declaration(&mut out, 0, item, public_only, false);
                if out.len() > before {
                    out.push('\n');
                }
            }
            TopDecl::Stmt(stmt) => {
                let Some((name, private)) = crate::project::constant_name(stmt) else {
                    continue;
                };
                let StmtKind::Let {
                    public, ty, init, ..
                } = &stmt.kind
                else {
                    continue;
                };
                if !shown(*public, private) {
                    continue;
                }
                let of = match (ty, init.as_ref().and_then(crate::project::literal_kind)) {
                    (Some(t), _) => type_str(t),
                    (None, Some(kind)) => kind.to_string(),
                    (None, None) => continue,
                };
                let public = if *public { "public " } else { "" };
                dline(&mut out, 0, &format!("{public}let {}: {of};", name.name));
                out.push('\n');
            }
            // What a namespace offers its project: the tools a program may name (decision 0093).
            TopDecl::Capability(c) => {
                dline(
                    &mut out,
                    0,
                    &format!(
                        "{}capability {} : {};",
                        offered(c),
                        c.name.name,
                        c.parent.name
                    ),
                );
                out.push('\n');
            }
            TopDecl::Using(..) | TopDecl::Uses(..) => {}
        }
    }
    out.truncate(out.trim_end().len());
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// The first paragraph of a doc comment, as `///` lines.
fn doc_lines(out: &mut String, depth: usize, doc: &Option<String>) {
    let Some(doc) = doc else { return };
    for l in doc.lines().map(str::trim).take_while(|l| !l.is_empty()) {
        dline(out, depth, &format!("/// {l}"));
    }
}

fn generics_str(gs: &[GenericParam]) -> String {
    if gs.is_empty() {
        return String::new();
    }
    let g: Vec<&str> = gs.iter().map(|g| g.name.name.as_str()).collect();
    format!("<{}>", g.join(", "))
}

/// Parameters as a caller reads them: one with a default value says it has one, since
/// the argument can be left out. (The value isn't printed: it is a body of a kind.)
fn written_params(ps: &[Param]) -> String {
    ps.iter()
        .map(|p| {
            let default = if p.default.is_some() { " = ..." } else { "" };
            match &p.ty {
                Some(t) => format!("{} {}{default}", type_str(t), p.name.name),
                None => format!("{}{default}", p.name.name),
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// A function's signature as it is written: `async Order Find(string id) uses Net`.
fn written_sig(f: &FnDecl) -> String {
    let mut s = String::new();
    if f.is_async {
        s.push_str("async ");
    }
    s.push_str(&format!(
        "{} {}{}({})",
        type_str(&f.ret),
        f.name.name,
        generics_str(&f.generics),
        written_params(&f.params)
    ));
    if !f.uses.is_empty() {
        s.push_str(&format!(" uses {}", names(&f.uses)));
    }
    for w in &f.where_clauses {
        let b: Vec<_> = w.bounds.iter().map(type_str).collect();
        s.push_str(&format!(" where {} : {}", w.param.name, b.join(", ")));
    }
    s
}

/// One declaration without its body. `hidden`: inside an opaque type, whose fields and
/// constructor aren't shown.
fn declaration(out: &mut String, depth: usize, item: &Item, public_only: bool, hidden: bool) {
    let p = prefix(item);
    let implements = |ts: &[Type]| match ts.is_empty() {
        true => String::new(),
        false => format!(
            " : {}",
            ts.iter().map(type_str).collect::<Vec<_>>().join(", ")
        ),
    };
    let members = |out: &mut String, head: String, members: &[Item], opaque: bool| {
        let mut inner = String::new();
        for m in members {
            let seen = !m.private && (m.public || !public_only);
            if seen {
                declaration(&mut inner, depth + 1, m, public_only, opaque);
            }
        }
        if inner.is_empty() {
            dline(out, depth, &format!("{head};"));
        } else {
            dline(out, depth, &format!("{head} {{"));
            out.push_str(&inner);
            dline(out, depth, "}");
        }
    };
    match &item.kind {
        ItemKind::Function(f) => {
            doc_lines(out, depth, &item.doc);
            dline(out, depth, &format!("{p}{};", written_sig(f)));
        }
        ItemKind::Extern(f) => {
            doc_lines(out, depth, &item.doc);
            // Written as the language writes it: `async extern`, never `extern async`.
            let sig = written_sig(f);
            let line = match sig.strip_prefix("async ") {
                Some(rest) => format!("{p}async extern {rest};"),
                None => format!("{p}extern {sig};"),
            };
            dline(out, depth, &line);
        }
        ItemKind::Record(r) => {
            doc_lines(out, depth, &item.doc);
            let made_of = match item.opaque {
                true => String::new(),
                false => format!("({})", written_params(&r.params)),
            };
            let head = format!(
                "{p}record {}{}{made_of}{}",
                r.name.name,
                generics_str(&r.generics),
                implements(&r.implements)
            );
            members(out, head, &r.members, item.opaque);
        }
        ItemKind::Class(c) => {
            doc_lines(out, depth, &item.doc);
            let head = format!(
                "{p}{}class {}{}{}",
                if c.is_extern { "extern " } else { "" },
                c.name.name,
                generics_str(&c.generics),
                implements(&c.implements)
            );
            members(out, head, &c.members, item.opaque);
        }
        ItemKind::Enum(e) => {
            doc_lines(out, depth, &item.doc);
            let head = format!(
                "{p}enum {}{}{}",
                e.name.name,
                generics_str(&e.generics),
                implements(&e.implements)
            );
            if item.opaque {
                members(out, head, &e.members, true);
                return;
            }
            let cases: Vec<String> = e
                .cases
                .iter()
                .map(|c| match &c.params {
                    Some(ps) => format!("{}({})", c.name.name, written_params(ps)),
                    None => c.name.name.clone(),
                })
                .collect();
            let mut inner = String::new();
            for m in &e.members {
                if !m.private && (m.public || !public_only) {
                    declaration(&mut inner, depth + 1, m, public_only, false);
                }
            }
            if inner.is_empty() {
                dline(out, depth, &format!("{head} {{ {} }}", cases.join(", ")));
            } else {
                dline(out, depth, &format!("{head} {{"));
                dline(out, depth + 1, &format!("{};", cases.join(", ")));
                out.push_str(&inner);
                dline(out, depth, "}");
            }
        }
        ItemKind::Interface(i) => {
            doc_lines(out, depth, &item.doc);
            let head = format!("{p}interface {}{}", i.name.name, generics_str(&i.generics));
            let mut inner = String::new();
            // What an interface asks for is the interface: all of it is shown, but a
            // default's `private` helper.
            for m in i.members.iter().filter(|m| !m.private) {
                declaration(&mut inner, depth + 1, m, false, false);
            }
            dline(out, depth, &format!("{head} {{"));
            out.push_str(&inner);
            dline(out, depth, "}");
        }
        ItemKind::Extend(x) => {
            let head = format!(
                "{p}extend {}{}",
                type_str(&x.target),
                implements(&x.implements)
            );
            let mut inner = String::new();
            for m in &x.members {
                if !m.private && (m.public || !public_only) {
                    declaration(&mut inner, depth + 1, m, public_only, false);
                }
            }
            if !inner.is_empty() || !x.implements.is_empty() {
                dline(out, depth, &format!("{head} {{"));
                out.push_str(&inner);
                dline(out, depth, "}");
            }
        }
        ItemKind::Field(f) => {
            if !hidden {
                doc_lines(out, depth, &item.doc);
                dline(
                    out,
                    depth,
                    &format!("{p}{} {};", type_str(&f.ty), f.name.name),
                );
            }
        }
        ItemKind::Property(pr) => {
            doc_lines(out, depth, &item.doc);
            dline(
                out,
                depth,
                &format!("{p}{} {} => ...;", type_str(&pr.ty), pr.name.name),
            );
        }
        ItemKind::Constructor(c) => {
            if !hidden {
                doc_lines(out, depth, &item.doc);
                dline(
                    out,
                    depth,
                    &format!("{p}{}({});", c.name.name, written_params(&c.params)),
                );
            }
        }
        ItemKind::Test(_) | ItemKind::Eval(_) => {}
    }
}

/// A line of a printed declaration, indented as Cairn is written.
fn dline(out: &mut String, depth: usize, text: &str) {
    out.push_str(&"    ".repeat(depth));
    out.push_str(text);
    out.push('\n');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::parse_file;

    #[test]
    fn the_printed_interface_shows_what_a_caller_needs_and_nothing_private() {
        let src = "/// Greets.\n///\n/// A second paragraph.\npublic string Greet(string name, int times = 2) => name;\nprivate int Helper() => 1;\nint Package() => 2;\npublic interface Named {\n    string Name();\n    private int Inner() => 1;\n}\npublic record Sq(double Side);\nextend Sq : Named {\n    public string Name() => \"sq\";\n    private int Own() => 1;\n}\npublic opaque record Email(string Value) {\n    public string Text => Value;\n    Email(int n) { }\n}\ntest \"t\" { }\n";
        let (file, diags) = parse_file(src);
        assert!(diags.is_empty(), "{diags:?}");
        let all = declarations(&file, false);
        // A default says it is one; only the first paragraph of a doc comment.
        assert!(
            all.contains("/// Greets.\npublic string Greet(string name, int times = ...);"),
            "{all}"
        );
        assert!(!all.contains("second paragraph"), "{all}");
        for hidden in ["Helper", "Inner", "Own", "Value", "test", "Email("] {
            assert!(!all.contains(hidden), "{hidden} in:\n{all}");
        }
        assert!(all.contains("int Package();"), "{all}");
        assert!(
            all.contains("public opaque record Email {\n    public string Text => ...;\n}"),
            "{all}"
        );
        // To other packages: what is `public`, and what a type now implements.
        let public = declarations(&file, true);
        assert!(!public.contains("Package"), "{public}");
        assert!(
            public.contains("extend Sq : Named {\n    public string Name();\n}"),
            "{public}"
        );
    }
}
