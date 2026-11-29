//! Name resolution and type checking (Phase 1, milestone 2).
//!
//! The checker is strict about code the program declares and lenient about the standard
//! library, which has no signatures yet: anything from it has type `Unknown`, which is
//! compatible with everything. See `ty.rs`.

pub mod exhaust;
pub mod symbols;
pub mod ty;

use crate::diag::{Diagnostic, Edit, Span};
use crate::syntax::ast::*;
use exhaust::{Ctor, Ctors, Pat};
use std::collections::HashMap;
use symbols::{suggest, DefKind, FnSig, ParamSig, Resolver, Symbols, TypeDef};
use ty::{Ty, PRIMITIVE_NAMES, STD_TYPES, STD_VALUES};

/// Checks a parsed file and returns its diagnostics.
pub fn check_file(file: &File, src: &str) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    let syms = symbols::collect(file, &mut diags);
    let mut type_names = HashMap::new();
    for (name, def) in &syms.types {
        type_names.insert(name.clone(), (def.kind, def.generics.len()));
    }
    let mut c = Checker {
        src,
        syms,
        type_names,
        diags,
        scopes: Vec::new(),
        globals: HashMap::new(),
        ctx: FnCtx::default(),
        is_bindings: Vec::new(),
    };
    c.file(file);
    let mut diags = c.diags;
    diags.sort_by_key(|d| d.span.start);
    diags
}

#[derive(Clone, Debug)]
struct Local {
    ty: Ty,
    mutable: bool,
    /// The `let` keyword, so "can't assign" can offer to change it to `var`.
    let_kw: Option<Span>,
}

#[derive(Clone, Default)]
struct FnCtx {
    /// `None` at the top level and in tests, where `return` has nothing to check against.
    ret: Option<Ty>,
    self_def: Option<String>,
    self_ty: Option<Ty>,
    generics: Vec<String>,
    in_ctor: bool,
}

struct Checker<'a> {
    src: &'a str,
    syms: Symbols,
    type_names: HashMap<String, (DefKind, usize)>,
    diags: Vec<Diagnostic>,
    scopes: Vec<HashMap<String, Local>>,
    /// Top-level `let` bindings of an entry file, visible to functions and tests.
    globals: HashMap<String, Local>,
    ctx: FnCtx,
    /// Names bound by `is` patterns in the condition being checked.
    is_bindings: Vec<(String, Local)>,
}

impl Checker<'_> {
    // ------------------------------------------------------------------ helpers

    fn err(&mut self, d: Diagnostic) {
        self.diags.push(d);
    }

    fn resolve(&mut self, t: &Type) -> Ty {
        let r = Resolver {
            type_names: &self.type_names,
        };
        let generics = self.ctx.generics.clone();
        r.resolve(t, &generics, &mut self.diags)
    }

    fn def(&self, name: &str) -> Option<&TypeDef> {
        self.syms.types.get(name)
    }

    fn push(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop(&mut self) {
        self.scopes.pop();
    }

    fn bind(&mut self, name: &str, local: Local) {
        if name == "_" {
            return;
        }
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), local);
        }
    }

    fn lookup_local(&self, name: &str) -> Option<&Local> {
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.get(name))
            .or_else(|| self.globals.get(name))
    }

    fn with_ctx<T>(&mut self, ctx: FnCtx, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved_ctx = std::mem::replace(&mut self.ctx, ctx);
        let saved_scopes = std::mem::take(&mut self.scopes);
        let out = f(self);
        self.ctx = saved_ctx;
        self.scopes = saved_scopes;
        out
    }

    /// Generic substitution for a value of a declared generic type.
    fn type_subst(&self, name: &str, args: &[Ty]) -> Vec<(String, Ty)> {
        match self.def(name) {
            Some(def) => def
                .generics
                .iter()
                .cloned()
                .zip(args.iter().cloned().chain(std::iter::repeat(Ty::Unknown)))
                .collect(),
            None => Vec::new(),
        }
    }

    /// Can a value of type `found` be used where `expected` is wanted?
    fn assignable(&self, found: &Ty, expected: &Ty) -> bool {
        if found.is_vague() || expected.is_vague() || *found == Ty::Never {
            return true;
        }
        match (found, expected) {
            (Ty::TypeName(_), _) => false,
            (Ty::Option(a), Ty::Option(b))
            | (Ty::List(a), Ty::List(b))
            | (Ty::Set(a), Ty::Set(b))
            | (Ty::Task(a), Ty::Task(b)) => self.assignable(a, b),
            (Ty::Result(a, e), Ty::Result(b, f)) | (Ty::Map(a, e), Ty::Map(b, f)) => {
                self.assignable(a, b) && self.assignable(e, f)
            }
            (Ty::Tuple(a), Ty::Tuple(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| self.assignable(x, y))
            }
            (Ty::Func(pa, ra), Ty::Func(pb, rb)) => pa.len() == pb.len() && self.assignable(ra, rb),
            (Ty::Named(n, a), Ty::Named(m, b)) => {
                if n == m {
                    return a.iter().zip(b).all(|(x, y)| self.assignable(x, y));
                }
                // A type is assignable to an interface it implements.
                self.implements(n, m)
            }
            _ => found == expected,
        }
    }

    fn implements(&self, ty_name: &str, iface: &str) -> bool {
        self.def(ty_name).is_some_and(|d| {
            d.implements
                .iter()
                .any(|t| matches!(t, Ty::Named(n, _) | Ty::Opaque(n, _) if n == iface))
        })
    }

    /// Reports `found` where `expected` was wanted, with a fix when an obvious one exists.
    fn mismatch(&mut self, span: Span, found: &Ty, expected: &Ty) {
        let mut d = Diagnostic::error(
            "C0204",
            format!("expected `{expected}`, found `{found}`"),
            span,
        )
        .with_label(format!("this is `{found}`"));
        match (found, expected) {
            (Ty::Task(inner), _) if self.assignable(inner, expected) => {
                d.code = "C0217";
                d.message = format!("this is an async call; `await` it to get the `{inner}`");
                d = d.with_fix(
                    "add `await`",
                    vec![Edit {
                        span: Span::at(span.start),
                        replacement: "await ".into(),
                    }],
                );
            }
            (_, Ty::Option(inner)) if self.assignable(found, inner) => {
                d = d.with_fix(
                    "wrap it in `Some(...)`",
                    vec![
                        Edit {
                            span: Span::at(span.start),
                            replacement: "Some(".into(),
                        },
                        Edit {
                            span: Span::at(span.end),
                            replacement: ")".into(),
                        },
                    ],
                );
            }
            _ => {}
        }
        self.err(d);
    }

    fn expect_ty(&mut self, span: Span, found: &Ty, expected: &Ty) {
        if !self.assignable(found, expected) {
            self.mismatch(span, found, expected);
        }
    }

    /// Infers generic parameters by matching a parameter type against an argument type.
    fn unify(&self, param: &Ty, arg: &Ty, subst: &mut Vec<(String, Ty)>) {
        match (param, arg) {
            (Ty::Param(n), a) if !a.is_vague() => {
                if !subst.iter().any(|(m, _)| m == n) {
                    subst.push((n.clone(), a.clone()));
                }
            }
            (Ty::Option(p), Ty::Option(a))
            | (Ty::List(p), Ty::List(a))
            | (Ty::Set(p), Ty::Set(a))
            | (Ty::Task(p), Ty::Task(a)) => self.unify(p, a, subst),
            (Ty::Result(p, q), Ty::Result(a, b)) | (Ty::Map(p, q), Ty::Map(a, b)) => {
                self.unify(p, a, subst);
                self.unify(q, b, subst);
            }
            (Ty::Tuple(ps), Ty::Tuple(as_)) => {
                for (p, a) in ps.iter().zip(as_) {
                    self.unify(p, a, subst);
                }
            }
            (Ty::Named(n, ps), Ty::Named(m, as_)) if n == m => {
                for (p, a) in ps.iter().zip(as_) {
                    self.unify(p, a, subst);
                }
            }
            _ => {}
        }
    }

    fn contains_param(t: &Ty) -> bool {
        match t {
            Ty::Param(_) => true,
            Ty::Option(a) | Ty::List(a) | Ty::Set(a) | Ty::Task(a) => Self::contains_param(a),
            Ty::Result(a, b) | Ty::Map(a, b) => Self::contains_param(a) || Self::contains_param(b),
            Ty::Tuple(ts) | Ty::Named(_, ts) | Ty::Opaque(_, ts) => {
                ts.iter().any(Self::contains_param)
            }
            Ty::Func(ps, r) => ps.iter().any(Self::contains_param) || Self::contains_param(r),
            _ => false,
        }
    }

    // ------------------------------------------------------------------ file and items

    fn file(&mut self, file: &File) {
        // Top-level statements first: they define the globals that functions and tests see.
        self.scopes.push(HashMap::new());
        for decl in &file.decls {
            if let TopDecl::Stmt(s) = decl {
                self.stmt(s);
            }
        }
        self.globals = self.scopes.pop().unwrap_or_default();

        for decl in &file.decls {
            if let TopDecl::Item(item) = decl {
                self.item(item, None);
            }
        }
    }

    /// Checks an item's bodies. `owner` is the type whose body it's in.
    fn item(&mut self, item: &Item, owner: Option<&str>) {
        match &item.kind {
            ItemKind::Function(f) => {
                let sig = match owner {
                    Some(o) => self
                        .def(o)
                        .and_then(|d| d.methods.iter().find(|m| m.name == f.name.name).cloned()),
                    None => self.syms.funcs.get(&f.name.name).cloned(),
                };
                if let Some(sig) = sig {
                    self.function(f, &sig, owner, item.is_static);
                }
            }
            ItemKind::Record(r) => {
                for m in &r.members {
                    self.item(m, Some(&r.name.name));
                }
            }
            ItemKind::Class(c) => {
                for m in &c.members {
                    self.item(m, Some(&c.name.name));
                }
            }
            ItemKind::Enum(e) => {
                for m in &e.members {
                    self.item(m, Some(&e.name.name));
                }
            }
            ItemKind::Interface(i) => {
                for m in &i.members {
                    self.item(m, Some(&i.name.name));
                }
            }
            ItemKind::Extend(x) => {
                let target = match &x.target.kind {
                    TypeKind::Named { path, .. } => path.to_string(),
                    _ => return,
                };
                if self.def(&target).is_none() {
                    return;
                }
                for m in &x.members {
                    self.item(m, Some(&target));
                }
            }
            ItemKind::Property(p) => {
                let Some(owner) = owner else { return };
                let ctx = self.member_ctx(owner, false, None);
                let ty = self.with_ctx(ctx, |c| c.resolve(&p.ty));
                let ctx = self.member_ctx(owner, false, Some(ty.clone()));
                self.with_ctx(ctx, |c| {
                    let found = c.expr(&p.body, Some(&ty));
                    c.expect_ty(p.body.span, &found, &ty);
                });
            }
            ItemKind::Field(fd) => {
                let (Some(owner), Some(init)) = (owner, &fd.init) else {
                    return;
                };
                let ctx = self.member_ctx(owner, false, None);
                self.with_ctx(ctx, |c| {
                    let ty = c.resolve(&fd.ty);
                    let found = c.expr(init, Some(&ty));
                    c.expect_ty(init.span, &found, &ty);
                });
            }
            ItemKind::Constructor(ctor) => {
                let Some(owner) = owner else { return };
                let mut ctx = self.member_ctx(owner, false, Some(Ty::Void));
                ctx.in_ctor = true;
                let params: Vec<ParamSig> = self
                    .def(owner)
                    .and_then(|d| d.ctor.clone())
                    .unwrap_or_default();
                self.with_ctx(ctx, |c| {
                    c.push();
                    for p in &params {
                        c.bind(
                            &p.name,
                            Local {
                                ty: p.ty.clone(),
                                mutable: false,
                                let_kw: None,
                            },
                        );
                    }
                    c.block(&ctor.body, None);
                    c.pop();
                });
            }
            ItemKind::Test(t) => {
                self.with_ctx(FnCtx::default(), |c| {
                    c.block(&t.body, None);
                });
            }
            ItemKind::Eval(e) => {
                self.with_ctx(FnCtx::default(), |c| {
                    let src_ty = c.expr(&e.source, None);
                    let elem = c.elem_ty(&src_ty);
                    c.push();
                    c.pattern(&e.pat, &elem);
                    c.block(&e.body, None);
                    c.pop();
                });
            }
            ItemKind::Extern(_) => {}
        }
    }

    fn member_ctx(&self, owner: &str, is_static: bool, ret: Option<Ty>) -> FnCtx {
        let def = self.def(owner);
        FnCtx {
            ret,
            self_def: if is_static {
                None
            } else {
                Some(owner.to_string())
            },
            self_ty: if is_static {
                None
            } else {
                def.map(TypeDef::self_ty)
            },
            generics: def.map(|d| d.generics.clone()).unwrap_or_default(),
            in_ctor: false,
        }
    }

    fn function(&mut self, f: &FnDecl, sig: &FnSig, owner: Option<&str>, is_static: bool) {
        let Some(body) = &f.body else { return };
        let mut ctx = match owner {
            Some(o) => self.member_ctx(o, is_static, Some(sig.ret.clone())),
            None => FnCtx {
                ret: Some(sig.ret.clone()),
                ..FnCtx::default()
            },
        };
        ctx.generics.extend(sig.generics.iter().cloned());
        self.with_ctx(ctx, |c| {
            c.push();
            for p in &sig.params {
                c.bind(
                    &p.name,
                    Local {
                        ty: p.ty.clone(),
                        mutable: false,
                        let_kw: None,
                    },
                );
            }
            for (p, ast_p) in sig.params.iter().zip(&f.params) {
                if let Some(d) = &ast_p.default {
                    let found = c.expr(d, Some(&p.ty));
                    c.expect_ty(d.span, &found, &p.ty);
                }
            }
            match body {
                FnBody::Expr(e) => {
                    let found = c.expr(e, Some(&sig.ret));
                    if sig.ret != Ty::Void {
                        c.expect_ty(e.span, &found, &sig.ret);
                    }
                }
                FnBody::Block(b) => {
                    let expected = if sig.ret == Ty::Void {
                        None
                    } else {
                        Some(&sig.ret)
                    };
                    let found = c.block(b, expected);
                    if let (Some(tail), Some(exp)) = (&b.tail, expected) {
                        c.expect_ty(tail.span, &found, exp);
                    }
                }
            }
            c.pop();
        });
    }

    // ------------------------------------------------------------------ statements

    fn block(&mut self, b: &Block, expected: Option<&Ty>) -> Ty {
        self.push();
        for s in &b.stmts {
            self.stmt(s);
        }
        let ty = match &b.tail {
            Some(t) => self.expr(t, expected),
            None => Ty::Void,
        };
        self.pop();
        ty
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let {
                mutable,
                pat,
                ty,
                init,
            } => {
                let declared = ty.as_ref().map(|t| self.resolve(t));
                let found = match init {
                    Some(e) => {
                        self.statement_only(e);
                        let found = self.expr(e, declared.as_ref());
                        if let Some(d) = &declared {
                            self.expect_ty(e.span, &found, d);
                        }
                        found
                    }
                    None => Ty::Unknown,
                };
                let ty = declared.unwrap_or(found);
                let let_kw =
                    (!mutable).then(|| Span::new(s.span.start as usize, s.span.start as usize + 3));
                match &pat.kind {
                    PatternKind::Name(id) => self.bind(
                        &id.name,
                        Local {
                            ty,
                            mutable: *mutable,
                            let_kw,
                        },
                    ),
                    _ => {
                        self.pattern(pat, &ty);
                    }
                }
            }
            StmtKind::Expr { expr, .. } => {
                self.expr(expr, None);
            }
            StmtKind::Item(item) => {
                if let ItemKind::Function(f) = &item.kind {
                    let mut d = Vec::new();
                    let sig = {
                        let r = Resolver {
                            type_names: &self.type_names,
                        };
                        symbols::fn_sig(&r, f, false, &self.ctx.generics, &mut d)
                    };
                    self.diags.extend(d);
                    self.bind(
                        &sig.name,
                        Local {
                            ty: sig.func_ty(),
                            mutable: false,
                            let_kw: None,
                        },
                    );
                    let ctx = FnCtx {
                        ret: Some(sig.ret.clone()),
                        generics: self.ctx.generics.clone(),
                        ..FnCtx::default()
                    };
                    let outer = std::mem::take(&mut self.scopes);
                    // Local functions see the enclosing scopes.
                    self.scopes = outer.clone();
                    let saved = std::mem::replace(&mut self.ctx, ctx);
                    if let Some(FnBody::Block(b)) = &f.body {
                        self.push();
                        for p in &sig.params {
                            self.bind(
                                &p.name,
                                Local {
                                    ty: p.ty.clone(),
                                    mutable: false,
                                    let_kw: None,
                                },
                            );
                        }
                        self.block(b, Some(&sig.ret));
                        self.pop();
                    } else if let Some(FnBody::Expr(e)) = &f.body {
                        self.push();
                        for p in &sig.params {
                            self.bind(
                                &p.name,
                                Local {
                                    ty: p.ty.clone(),
                                    mutable: false,
                                    let_kw: None,
                                },
                            );
                        }
                        let found = self.expr(e, Some(&sig.ret));
                        self.expect_ty(e.span, &found, &sig.ret);
                        self.pop();
                    }
                    self.ctx = saved;
                    self.scopes = outer;
                    self.bind(
                        &sig.name,
                        Local {
                            ty: sig.func_ty(),
                            mutable: false,
                            let_kw: None,
                        },
                    );
                }
            }
        }
    }

    /// Assignments and `++`/`--` are statements (spec chapter 1); reject them as values.
    fn statement_only(&mut self, e: &Expr) {
        if matches!(e.kind, ExprKind::Assign { .. } | ExprKind::IncDec { .. }) {
            self.err(
                Diagnostic::error(
                    "C0212",
                    "an assignment or `++`/`--` can't be used as a value",
                    e.span,
                )
                .with_label("make this its own statement"),
            );
        }
    }

    // ------------------------------------------------------------------ expressions

    fn expr(&mut self, e: &Expr, expected: Option<&Ty>) -> Ty {
        match &e.kind {
            ExprKind::Lit(lit) => self.lit(lit, expected),
            ExprKind::Name(id) => self.name(id, expected),
            ExprKind::This => match &self.ctx.self_ty {
                Some(t) => t.clone(),
                None => {
                    self.err(
                        Diagnostic::error(
                            "C0221",
                            "`this` only exists inside a type's methods",
                            e.span,
                        )
                        .with_label("not inside a method"),
                    );
                    Ty::Unknown
                }
            },
            ExprKind::Field { base, name } => {
                let bt = self.expr(base, None);
                self.member(&bt, name, false)
            }
            ExprKind::OptField { base, name } => {
                let bt = self.expr(base, None);
                match bt {
                    Ty::Option(inner) => match self.member(&inner, name, false) {
                        t @ Ty::Option(_) => t,
                        t => Ty::Option(Box::new(t)),
                    },
                    t if t.is_vague() => Ty::Unknown,
                    t => {
                        self.err(
                            Diagnostic::error(
                                "C0222",
                                format!("`?.` needs an optional value, but this is `{t}`"),
                                name.span,
                            )
                            .with_fix(
                                "use `.`",
                                vec![Edit {
                                    span: Span::new(
                                        name.span.start as usize - 2,
                                        name.span.start as usize,
                                    ),
                                    replacement: ".".into(),
                                }],
                            ),
                        );
                        self.member(&t, name, false)
                    }
                }
            }
            ExprKind::Generic { base, args } => {
                for a in args {
                    self.resolve(a);
                }
                self.expr(base, expected);
                Ty::Unknown
            }
            ExprKind::Call { callee, args } => self.call(callee, args, expected, e.span),
            ExprKind::Index { base, index } => {
                let bt = self.expr(base, None);
                match bt {
                    Ty::List(t) => {
                        let it = self.expr(index, Some(&Ty::Int));
                        if !matches!(index.kind, ExprKind::Range { .. }) {
                            self.expect_ty(index.span, &it, &Ty::Int);
                        }
                        if matches!(index.kind, ExprKind::Range { .. }) {
                            Ty::List(t)
                        } else {
                            *t
                        }
                    }
                    Ty::Map(k, v) => {
                        let it = self.expr(index, Some(&k));
                        self.expect_ty(index.span, &it, &k);
                        *v
                    }
                    _ => {
                        self.expr(index, None);
                        Ty::Unknown
                    }
                }
            }
            ExprKind::Unary { op, expr } => {
                self.statement_only(expr);
                match op {
                    UnOp::Neg => {
                        let t = self.expr(expr, expected.filter(|t| t.is_numeric()));
                        if !t.is_numeric() && !t.is_vague() {
                            self.err(Diagnostic::error(
                                "C0204",
                                format!("`-` needs a number, found `{t}`"),
                                expr.span,
                            ));
                        }
                        t
                    }
                    UnOp::Not => {
                        let t = self.expr(expr, Some(&Ty::Bool));
                        self.expect_ty(expr.span, &t, &Ty::Bool);
                        Ty::Bool
                    }
                }
            }
            ExprKind::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, expected),
            ExprKind::Assign { op, target, value } => {
                let tt = self.assign_target(target);
                self.statement_only(value);
                let vt = self.expr(value, Some(&tt));
                match op {
                    AssignOp::Set => self.expect_ty(value.span, &vt, &tt),
                    AssignOp::Add if tt == Ty::Str => {}
                    _ => {
                        if !tt.is_vague() && !tt.is_numeric() {
                            self.err(Diagnostic::error(
                                "C0204",
                                format!(
                                    "this needs a number, but `{}` is `{tt}`",
                                    self.src_of(target.span)
                                ),
                                target.span,
                            ));
                        }
                        self.expect_ty(value.span, &vt, &tt);
                    }
                }
                Ty::Void
            }
            ExprKind::IncDec { target, .. } => {
                let tt = self.assign_target(target);
                if !tt.is_vague() && !tt.is_integer() {
                    self.err(Diagnostic::error(
                        "C0204",
                        format!("`++` and `--` need an integer, found `{tt}`"),
                        target.span,
                    ));
                }
                Ty::Void
            }
            ExprKind::Try(inner) => {
                let t = self.expr(inner, None);
                match t {
                    Ty::Option(v) => {
                        self.check_try_context(e.span, true);
                        *v
                    }
                    Ty::Result(v, _) => {
                        self.check_try_context(e.span, false);
                        *v
                    }
                    t if t.is_vague() => Ty::Unknown,
                    t => {
                        self.err(
                            Diagnostic::error(
                                "C0214",
                                format!("`?` needs an Option or a Result, found `{t}`"),
                                e.span,
                            )
                            .with_label("nothing to return early"),
                        );
                        t
                    }
                }
            }
            ExprKind::Await(inner) => {
                let t = self.expr(inner, None);
                self.await_ty(t, inner.span)
            }
            ExprKind::If {
                cond,
                then,
                otherwise,
            } => {
                let bindings = self.condition(cond);
                self.push();
                for (n, l) in bindings {
                    self.bind(&n, l);
                }
                let tt = self.expr(then, expected);
                self.pop();
                match otherwise {
                    Some(o) => {
                        let ot = self.expr(o, expected);
                        if let Some(exp) = expected {
                            return exp.clone();
                        }
                        if tt == Ty::Never {
                            ot
                        } else if ot == Ty::Never || self.assignable(&ot, &tt) {
                            tt
                        } else {
                            Ty::Unknown
                        }
                    }
                    None => Ty::Void,
                }
            }
            ExprKind::Match { scrutinee, arms } => self.match_expr(e, scrutinee, arms, expected),
            ExprKind::Block(b) => self.block(b, expected),
            ExprKind::While { cond, body } => {
                let bindings = self.condition(cond);
                self.push();
                for (n, l) in bindings {
                    self.bind(&n, l);
                }
                self.expr(body, None);
                self.pop();
                // `while (true)` with no `break` never finishes, like Rust's `loop`.
                if matches!(cond.kind, ExprKind::Lit(Lit::Bool(true))) && !breaks_out(body) {
                    Ty::Never
                } else {
                    Ty::Void
                }
            }
            ExprKind::For {
                init,
                cond,
                step,
                body,
            } => {
                self.push();
                if let Some(s) = init {
                    self.stmt(s);
                }
                if let Some(c) = cond {
                    let t = self.expr(c, Some(&Ty::Bool));
                    self.expect_ty(c.span, &t, &Ty::Bool);
                }
                if let Some(s) = step {
                    self.expr(s, None);
                }
                self.expr(body, None);
                self.pop();
                Ty::Void
            }
            ExprKind::Foreach {
                pat,
                iter,
                body,
                is_await,
            } => {
                let it = self.expr(iter, None);
                let elem = if *is_await {
                    Ty::Unknown
                } else {
                    self.elem_ty(&it)
                };
                if !*is_await && !it.is_vague() && elem == Ty::Unknown && !matches!(it, Ty::Unknown)
                {
                    // A known type that isn't a collection.
                    if matches!(
                        it,
                        Ty::Bool | Ty::Int | Ty::Long | Ty::Double | Ty::Float | Ty::Byte
                    ) {
                        self.err(Diagnostic::error(
                            "C0223",
                            format!("`foreach` needs a collection, found `{it}`"),
                            iter.span,
                        ));
                    }
                }
                self.push();
                self.pattern(pat, &elem);
                self.expr(body, None);
                self.pop();
                Ty::Void
            }
            ExprKind::Return(value) => {
                let ret = self.ctx.ret.clone();
                match (value, ret) {
                    (Some(v), Some(r)) => {
                        self.statement_only(v);
                        let t = self.expr(v, Some(&r));
                        if r == Ty::Void {
                            if !t.is_vague() && t != Ty::Void {
                                self.err(Diagnostic::error(
                                    "C0213",
                                    "this function returns `void`, so `return` takes no value",
                                    v.span,
                                ));
                            }
                        } else {
                            self.expect_ty(v.span, &t, &r);
                        }
                    }
                    (Some(v), None) => {
                        self.expr(v, None);
                    }
                    (None, Some(r)) if r != Ty::Void && !r.is_vague() => {
                        self.err(
                            Diagnostic::error(
                                "C0213",
                                format!("this function returns `{r}`, so `return` needs a value"),
                                e.span,
                            )
                            .with_label("missing value"),
                        );
                    }
                    _ => {}
                }
                Ty::Never
            }
            ExprKind::Break | ExprKind::Continue => Ty::Never,
            ExprKind::Lambda { params, body } => self.lambda(params, body, expected),
            ExprKind::List(items) => {
                let elem_expected = match expected {
                    Some(Ty::List(t)) => Some((**t).clone()),
                    _ => None,
                };
                let mut elem = elem_expected.clone();
                for item in items {
                    self.statement_only(item);
                    let t = self.expr(item, elem.as_ref());
                    match &elem {
                        Some(et) => self.expect_ty(item.span, &t, et),
                        None => elem = Some(t),
                    }
                }
                Ty::List(Box::new(elem.unwrap_or(Ty::Unknown)))
            }
            ExprKind::Map(entries) => {
                let (mut kt, mut vt) = match expected {
                    Some(Ty::Map(k, v)) => (Some((**k).clone()), Some((**v).clone())),
                    _ => (None, None),
                };
                for (k, v) in entries {
                    let a = self.expr(k, kt.as_ref());
                    match &kt {
                        Some(t) => self.expect_ty(k.span, &a, t),
                        None => kt = Some(a),
                    }
                    let b = self.expr(v, vt.as_ref());
                    match &vt {
                        Some(t) => self.expect_ty(v.span, &b, t),
                        None => vt = Some(b),
                    }
                }
                Ty::Map(
                    Box::new(kt.unwrap_or(Ty::Unknown)),
                    Box::new(vt.unwrap_or(Ty::Unknown)),
                )
            }
            ExprKind::Tuple(items) => {
                let exp: Option<Vec<Ty>> = match expected {
                    Some(Ty::Tuple(ts)) if ts.len() == items.len() => Some(ts.clone()),
                    _ => None,
                };
                Ty::Tuple(
                    items
                        .iter()
                        .enumerate()
                        .map(|(i, it)| {
                            let want = exp.as_ref().map(|ts| ts[i].clone());
                            self.expr(it, want.as_ref())
                        })
                        .collect(),
                )
            }
            ExprKind::Range { start, end, .. } => {
                let mut elem = Ty::Int;
                if let Some(s) = start {
                    let t = self.expr(s, Some(&Ty::Int));
                    if t.is_integer() {
                        elem = t;
                    } else if !t.is_vague() {
                        self.err(Diagnostic::error(
                            "C0204",
                            format!("a range needs integers, found `{t}`"),
                            s.span,
                        ));
                    }
                }
                if let Some(en) = end {
                    let t = self.expr(en, Some(&elem));
                    if !t.is_vague() && !t.is_integer() {
                        self.err(Diagnostic::error(
                            "C0204",
                            format!("a range needs integers, found `{t}`"),
                            en.span,
                        ));
                    }
                }
                Ty::Opaque("Range".into(), vec![elem])
            }
            ExprKind::Is { expr, pat } => {
                let t = self.expr(expr, None);
                let mark = self.scopes.len();
                self.push();
                self.pattern(pat, &t);
                let scope = self.scopes.pop().unwrap_or_default();
                debug_assert_eq!(self.scopes.len(), mark);
                self.is_bindings.extend(scope);
                Ty::Bool
            }
            ExprKind::With { base, fields } => {
                let bt = self.expr(base, None);
                for (name, value) in fields {
                    let ft = self.member(&bt, name, false);
                    if let Ty::Named(n, _) = &bt {
                        if self.def(n).is_some_and(|d| d.kind != DefKind::Record) {
                            self.err(Diagnostic::error(
                                "C0224",
                                "`with` only works on records",
                                base.span,
                            ));
                        }
                    }
                    let vt = self.expr(value, Some(&ft));
                    self.expect_ty(value.span, &vt, &ft);
                }
                bt
            }
            ExprKind::Error => Ty::Unknown,
        }
    }

    fn src_of(&self, span: Span) -> &str {
        self.src
            .get(span.start as usize..span.end as usize)
            .unwrap_or("")
    }

    fn lit(&mut self, lit: &Lit, expected: Option<&Ty>) -> Ty {
        match lit {
            // Literals take the expected numeric type: `Money(1999)` for a `long`.
            Lit::Int {
                suffix: Some('L'), ..
            } => Ty::Long,
            Lit::Int { .. } => match expected {
                Some(t) if t.is_numeric() => t.clone(),
                _ => Ty::Int,
            },
            Lit::Float {
                suffix: Some('f'), ..
            } => Ty::Float,
            Lit::Float { .. } => match expected {
                Some(Ty::Float) => Ty::Float,
                _ => Ty::Double,
            },
            Lit::Bool(_) => Ty::Bool,
            Lit::Unit => Ty::Void,
            Lit::Str(segments) => {
                for s in segments {
                    if let StrSegment::Expr { expr, .. } = s {
                        self.expr(expr, None);
                    }
                }
                Ty::Str
            }
        }
    }

    fn name(&mut self, id: &Ident, expected: Option<&Ty>) -> Ty {
        if let Some(l) = self.lookup_local(&id.name) {
            return l.ty.clone();
        }
        if let Some(t) = self.self_member(&id.name) {
            return t;
        }
        if let Some(f) = self.syms.funcs.get(&id.name) {
            return f.func_ty();
        }
        if self.syms.types.contains_key(&id.name) {
            return Ty::TypeName(id.name.clone());
        }
        match id.name.as_str() {
            "None" => {
                return match expected {
                    Some(t @ Ty::Option(_)) => t.clone(),
                    _ => Ty::Option(Box::new(Ty::Unknown)),
                }
            }
            "Some" | "Ok" | "Err" => return Ty::Unknown,
            _ => {}
        }
        if STD_VALUES.contains(&id.name.as_str())
            || PRIMITIVE_NAMES.contains(&id.name.as_str())
            || STD_TYPES.contains(&id.name.as_str())
            || ["List", "Map", "Set", "Option", "Result"].contains(&id.name.as_str())
        {
            return Ty::Unknown;
        }
        let mut candidates: Vec<String> = Vec::new();
        for s in &self.scopes {
            candidates.extend(s.keys().cloned());
        }
        candidates.extend(self.globals.keys().cloned());
        candidates.extend(self.syms.funcs.keys().cloned());
        candidates.extend(self.syms.types.keys().cloned());
        if let Some(def) = self.ctx.self_def.as_ref().and_then(|n| self.def(n)) {
            candidates.extend(def.fields.iter().map(|f| f.name.clone()));
            candidates.extend(def.methods.iter().map(|f| f.name.clone()));
        }
        candidates.extend(STD_VALUES.iter().map(|s| s.to_string()));
        let mut d = Diagnostic::error("C0202", format!("unknown name `{}`", id.name), id.span)
            .with_label("not declared in this scope");
        if let Some(s) = suggest(&id.name, candidates.iter().map(String::as_str)) {
            d = d.with_fix(
                format!("change it to `{s}`"),
                vec![Edit {
                    span: id.span,
                    replacement: s,
                }],
            );
        }
        self.err(d);
        Ty::Unknown
    }

    /// An unqualified name inside a method that refers to the type's own member.
    fn self_member(&self, name: &str) -> Option<Ty> {
        let def = self.def(self.ctx.self_def.as_ref()?)?;
        if let Some(f) = def.fields.iter().find(|f| f.name == name) {
            return Some(f.ty.clone());
        }
        if let Some((_, t)) = def.properties.iter().find(|(n, _)| n == name) {
            return Some(t.clone());
        }
        if let Some(m) = self.method_of(&def.name, name) {
            return Some(m.func_ty());
        }
        None
    }

    /// A method of a type, including default methods of user interfaces it implements.
    fn method_of(&self, ty_name: &str, name: &str) -> Option<FnSig> {
        let def = self.def(ty_name)?;
        if let Some(m) = def.methods.iter().find(|m| m.name == name) {
            return Some(m.clone());
        }
        for iface in &def.implements {
            if let Ty::Named(n, _) = iface {
                if n != ty_name {
                    if let Some(m) = self
                        .def(n)
                        .and_then(|d| d.methods.iter().find(|m| m.name == name))
                    {
                        return Some(m.clone());
                    }
                }
            }
        }
        None
    }

    /// The type of `base.name` (not called).
    fn member(&mut self, base: &Ty, name: &Ident, _called: bool) -> Ty {
        match base {
            Ty::TypeName(tn) => {
                let Some(def) = self.def(tn).cloned() else {
                    return Ty::Unknown;
                };
                if let Some(case) = def.case(&name.name) {
                    let self_ty = Ty::Named(
                        def.name.clone(),
                        def.generics.iter().map(|_| Ty::Unknown).collect(),
                    );
                    return match &case.fields {
                        None => self_ty,
                        Some(fs) => Ty::Func(
                            fs.iter().map(|f| f.ty.erase_params()).collect(),
                            Box::new(self_ty),
                        ),
                    };
                }
                if let Some(m) = def.methods.iter().find(|m| m.name == name.name) {
                    if !m.is_static {
                        self.err(
                            Diagnostic::error(
                                "C0225",
                                format!(
                                    "`{}.{}` isn't static; call it on a value",
                                    def.name, m.name
                                ),
                                name.span,
                            )
                            .with_label("needs an instance"),
                        );
                    }
                    return m.func_ty();
                }
                let mut candidates: Vec<&str> = def.cases.iter().map(|c| c.name.as_str()).collect();
                candidates.extend(
                    def.methods
                        .iter()
                        .filter(|m| m.is_static)
                        .map(|m| m.name.as_str()),
                );
                let what = if def.kind == DefKind::Enum {
                    "case or static method"
                } else {
                    "static method"
                };
                let mut d = Diagnostic::error(
                    "C0203",
                    format!("`{}` has no {what} `{}`", def.name, name.name),
                    name.span,
                );
                if let Some(s) = suggest(&name.name, candidates) {
                    d = d.with_fix(
                        format!("change it to `{s}`"),
                        vec![Edit {
                            span: name.span,
                            replacement: s,
                        }],
                    );
                }
                self.err(d);
                Ty::Unknown
            }
            Ty::Named(tn, args) => {
                let Some(def) = self.def(tn).cloned() else {
                    return Ty::Unknown;
                };
                let subst = self.type_subst(tn, args);
                if let Some(f) = def.fields.iter().find(|f| f.name == name.name) {
                    return f.ty.subst(&subst);
                }
                if let Some((_, t)) = def.properties.iter().find(|(n, _)| *n == name.name) {
                    return t.subst(&subst);
                }
                if let Some(m) = self.method_of(tn, &name.name) {
                    return m.func_ty().subst(&subst);
                }
                // Members every value has, and members that may come from standard interfaces.
                if ["ToString", "Equals", "GetHashCode"].contains(&name.name.as_str())
                    || def.implements.iter().any(|t| matches!(t, Ty::Opaque(..)))
                {
                    return Ty::Unknown;
                }
                let mut candidates: Vec<&str> =
                    def.fields.iter().map(|f| f.name.as_str()).collect();
                candidates.extend(def.properties.iter().map(|(n, _)| n.as_str()));
                candidates.extend(def.methods.iter().map(|m| m.name.as_str()));
                let mut d = Diagnostic::error(
                    "C0203",
                    format!("`{tn}` has no member `{}`", name.name),
                    name.span,
                )
                .with_label("not declared on this type");
                if let Some(s) = suggest(&name.name, candidates) {
                    d = d.with_fix(
                        format!("change it to `{s}`"),
                        vec![Edit {
                            span: name.span,
                            replacement: s,
                        }],
                    );
                }
                self.err(d);
                Ty::Unknown
            }
            _ => Ty::Unknown,
        }
    }

    fn binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr, expected: Option<&Ty>) -> Ty {
        self.statement_only(lhs);
        self.statement_only(rhs);
        match op {
            BinOp::And | BinOp::Or => {
                let mark = self.is_bindings.len();
                let l = self.expr(lhs, Some(&Ty::Bool));
                self.expect_ty(lhs.span, &l, &Ty::Bool);
                // `a is Some(x) && x > 0`: names bound on the left are visible on the right.
                self.push();
                if op == BinOp::And {
                    let bound: Vec<_> = self.is_bindings[mark..].to_vec();
                    for (n, local) in bound {
                        self.bind(&n, local);
                    }
                }
                let r = self.expr(rhs, Some(&Ty::Bool));
                self.pop();
                self.expect_ty(rhs.span, &r, &Ty::Bool);
                if op == BinOp::Or {
                    self.is_bindings.truncate(mark);
                }
                Ty::Bool
            }
            BinOp::Coalesce => {
                let l = self.expr(lhs, None);
                match l {
                    Ty::Option(inner) => {
                        let r = self.expr(rhs, Some(&inner));
                        self.expect_ty(rhs.span, &r, &inner);
                        *inner
                    }
                    t if t.is_vague() => self.expr(rhs, expected),
                    t => {
                        self.err(
                            Diagnostic::error(
                                "C0222",
                                format!(
                                    "`??` needs an optional value on the left, but this is `{t}`"
                                ),
                                lhs.span,
                            )
                            .with_label("never `None`"),
                        );
                        self.expr(rhs, Some(&t));
                        t
                    }
                }
            }
            BinOp::Eq | BinOp::Ne => {
                let l = self.expr(lhs, None);
                let r = self.expr(rhs, Some(&l));
                if !self.assignable(&r, &l) && !self.assignable(&l, &r) {
                    self.err(
                        Diagnostic::error(
                            "C0204",
                            format!("can't compare `{l}` with `{r}`"),
                            lhs.span.to(rhs.span),
                        )
                        .with_label("different types"),
                    );
                }
                Ty::Bool
            }
            BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => {
                let l = self.expr(lhs, None);
                let r = self.expr(rhs, Some(&l));
                let ok = |t: &Ty| t.is_numeric() || t.is_vague() || *t == Ty::Str;
                if !ok(&l) || !ok(&r) || (!self.assignable(&r, &l) && !self.assignable(&l, &r)) {
                    self.err(
                        Diagnostic::error(
                            "C0204",
                            format!("can't order `{l}` and `{r}`"),
                            lhs.span.to(rhs.span),
                        )
                        .with_label("needs two numbers or two strings"),
                    );
                }
                Ty::Bool
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                let hint = expected.filter(|t| t.is_numeric());
                let l = self.expr(lhs, hint);
                let r = self.expr(rhs, if l.is_numeric() { Some(&l) } else { hint });
                // A literal on the left adopts the right side's type: `1 + x` where x is long.
                let l = if matches!(lhs.kind, ExprKind::Lit(Lit::Int { suffix: None, .. }))
                    && r.is_numeric()
                {
                    r.clone()
                } else {
                    l
                };
                if op == BinOp::Add && (l == Ty::Str || r == Ty::Str) {
                    return Ty::Str;
                }
                if l.is_vague() || r.is_vague() {
                    return if l.is_vague() { r } else { l };
                }
                if l.is_numeric() && l == r {
                    return l;
                }
                let sym = match op {
                    BinOp::Add => "+",
                    BinOp::Sub => "-",
                    BinOp::Mul => "*",
                    BinOp::Div => "/",
                    _ => "%",
                };
                let mut d = Diagnostic::error(
                    "C0204",
                    format!("can't apply `{sym}` to `{l}` and `{r}`"),
                    lhs.span.to(rhs.span),
                );
                if l.is_numeric() && r.is_numeric() {
                    d = d.with_note(format!(
                        "Cairn never converts numbers implicitly; convert one side, as in `{l}(x)`"
                    ));
                }
                self.err(d);
                Ty::Unknown
            }
        }
    }

    /// Checks an assignment target and returns its type.
    fn assign_target(&mut self, target: &Expr) -> Ty {
        match &target.kind {
            ExprKind::Name(id) => {
                if let Some(local) = self.lookup_local(&id.name).cloned() {
                    if !local.mutable {
                        let mut d = Diagnostic::error(
                            "C0210",
                            format!("can't assign to `{}`: it was declared with `let`", id.name),
                            id.span,
                        )
                        .with_label("immutable");
                        if let Some(kw) = local.let_kw {
                            d = d.with_fix(
                                "declare it with `var` instead",
                                vec![Edit {
                                    span: kw,
                                    replacement: "var".into(),
                                }],
                            );
                        } else {
                            d = d.with_note("parameters can't be reassigned; copy it into a `var`");
                        }
                        self.err(d);
                    }
                    return local.ty;
                }
                if let Some(def) = self
                    .ctx
                    .self_def
                    .as_ref()
                    .and_then(|n| self.def(n))
                    .cloned()
                {
                    if let Some(f) = def.fields.iter().find(|f| f.name == id.name) {
                        self.field_assign(&def, f.mutable, &id.name, id.span);
                        return f.ty.clone();
                    }
                }
                self.expr(target, None)
            }
            ExprKind::Field { base, name } => {
                let bt = self.expr(base, None);
                if let Ty::Named(n, _) = &bt {
                    if let Some(def) = self.def(n).cloned() {
                        if let Some(f) = def.fields.iter().find(|f| f.name == name.name) {
                            self.field_assign(&def, f.mutable, &name.name, name.span);
                        }
                    }
                }
                self.member(&bt, name, false)
            }
            _ => self.expr(target, None),
        }
    }

    fn field_assign(&mut self, def: &TypeDef, mutable: bool, field: &str, span: Span) {
        if def.kind == DefKind::Record {
            self.err(
                Diagnostic::error(
                    "C0219",
                    format!("can't assign to `{field}`: records are immutable"),
                    span,
                )
                .with_note(format!(
                    "make a changed copy with `with`, as in `x with {{ {field} = ... }}`"
                )),
            );
        } else if !mutable && !self.ctx.in_ctor {
            self.err(Diagnostic::error(
                "C0219",
                format!("can't assign to `{field}`"),
                span,
            ));
        }
    }

    fn check_try_context(&mut self, span: Span, is_option: bool) {
        let Some(ret) = &self.ctx.ret else { return };
        let ok = match ret {
            Ty::Option(_) => is_option,
            Ty::Result(..) => !is_option,
            t => t.is_vague(),
        };
        if !ok {
            let what = if is_option { "an Option" } else { "a Result" };
            self.err(
                Diagnostic::error(
                    "C0214",
                    format!(
                        "`?` on {what} needs the function to return {what}, but it returns `{ret}`"
                    ),
                    span,
                )
                .with_label("can't return early from here"),
            );
        }
    }

    fn await_ty(&mut self, t: Ty, span: Span) -> Ty {
        match t {
            Ty::Task(inner) => *inner,
            Ty::Tuple(ts) => Ty::Tuple(ts.into_iter().map(|t| self.await_ty(t, span)).collect()),
            t if t.is_vague() => Ty::Unknown,
            t => {
                self.err(
                    Diagnostic::error(
                        "C0216",
                        format!("`await` needs an async call, but this is `{t}`"),
                        span,
                    )
                    .with_label("not async"),
                );
                t
            }
        }
    }

    /// A condition: must be `bool`; returns the names its `is` patterns bind.
    fn condition(&mut self, cond: &Expr) -> Vec<(String, Local)> {
        let mark = self.is_bindings.len();
        self.statement_only(cond);
        let t = self.expr(cond, Some(&Ty::Bool));
        self.expect_ty(cond.span, &t, &Ty::Bool);
        self.is_bindings.split_off(mark)
    }

    fn elem_ty(&self, t: &Ty) -> Ty {
        match t {
            Ty::List(e) | Ty::Set(e) => (**e).clone(),
            Ty::Map(k, v) => Ty::Tuple(vec![(**k).clone(), (**v).clone()]),
            Ty::Opaque(n, args) if n == "Range" => args.first().cloned().unwrap_or(Ty::Int),
            Ty::Str => Ty::Str,
            _ => Ty::Unknown,
        }
    }

    fn lambda(&mut self, params: &[Param], body: &Expr, expected: Option<&Ty>) -> Ty {
        let (exp_params, exp_ret) = match expected {
            Some(Ty::Func(ps, r)) => (ps.clone(), Some((**r).clone())),
            _ => (Vec::new(), None),
        };
        let mut ptys = Vec::new();
        self.push();
        for (i, p) in params.iter().enumerate() {
            let t = match &p.ty {
                Some(t) => self.resolve(t),
                None => exp_params.get(i).cloned().unwrap_or(Ty::Unknown),
            };
            self.bind(
                &p.name.name,
                Local {
                    ty: t.clone(),
                    mutable: false,
                    let_kw: None,
                },
            );
            ptys.push(t);
        }
        let saved = std::mem::replace(&mut self.ctx.ret, exp_ret.clone());
        let rt = self.expr(body, exp_ret.as_ref());
        self.ctx.ret = saved;
        self.pop();
        Ty::Func(ptys, Box::new(rt))
    }

    // ------------------------------------------------------------------ calls

    fn call(&mut self, callee: &Expr, args: &[Arg], expected: Option<&Ty>, span: Span) -> Ty {
        match &callee.kind {
            ExprKind::Name(id) => {
                let is_local = self.lookup_local(&id.name).is_some();
                if !is_local {
                    if let Some(t) = self.builtin_ctor(&id.name, args, expected) {
                        return t;
                    }
                    if self.self_member(&id.name).is_some() {
                        if let Some(sig) =
                            self.method_of(self.ctx.self_def.clone().unwrap().as_str(), &id.name)
                        {
                            let subst = match &self.ctx.self_ty {
                                Some(Ty::Named(n, a)) => self.type_subst(n, a),
                                _ => Vec::new(),
                            };
                            return self.call_sig(&sig, &subst, args, &id.name, span);
                        }
                    }
                    if let Some(sig) = self.syms.funcs.get(&id.name).cloned() {
                        return self.call_sig(&sig, &[], args, &id.name, span);
                    }
                    if self.syms.types.contains_key(&id.name) {
                        return self.construct(&id.name, None, args, expected, span, id.span);
                    }
                    if id.name == "panic" {
                        self.args_unknown(args);
                        return Ty::Never;
                    }
                }
                let ft = self.expr(callee, None);
                self.call_value(ft, args, &id.name, span)
            }
            ExprKind::Generic { base, args: targs } => {
                let tys: Vec<Ty> = targs.iter().map(|t| self.resolve(t)).collect();
                if let ExprKind::Name(id) = &base.kind {
                    if self.lookup_local(&id.name).is_none() {
                        if self.syms.types.contains_key(&id.name) {
                            return self.construct(
                                &id.name,
                                Some(tys),
                                args,
                                expected,
                                span,
                                id.span,
                            );
                        }
                        let arg = |i: usize| Box::new(tys.get(i).cloned().unwrap_or(Ty::Unknown));
                        match id.name.as_str() {
                            "List" => {
                                self.args_unknown(args);
                                return Ty::List(arg(0));
                            }
                            "Set" => {
                                self.args_unknown(args);
                                return Ty::Set(arg(0));
                            }
                            "Map" => {
                                self.args_unknown(args);
                                return Ty::Map(arg(0), arg(1));
                            }
                            _ => {}
                        }
                    }
                }
                self.expr(base, None);
                self.args_unknown(args);
                Ty::Unknown
            }
            ExprKind::Field { base, name } => {
                let bt = self.expr(base, None);
                match &bt {
                    Ty::TypeName(tn) => {
                        let tn = tn.clone();
                        if let Some(def) = self.def(&tn).cloned() {
                            if let Some(case) = def.case(&name.name) {
                                return match &case.fields {
                                    Some(fields) => {
                                        let mut subst = Vec::new();
                                        if let Some(Ty::Named(n, a)) = expected {
                                            if *n == tn {
                                                subst = self.type_subst(n, a);
                                            }
                                        }
                                        let label = format!("{tn}.{}", case.name);
                                        let inferred = self.check_args(
                                            fields,
                                            &subst,
                                            args,
                                            &label,
                                            span,
                                            &def.generics,
                                        );
                                        Ty::Named(
                                            tn.clone(),
                                            def.generics
                                                .iter()
                                                .map(|g| {
                                                    inferred
                                                        .iter()
                                                        .find(|(n, _)| n == g)
                                                        .map(|(_, t)| t.clone())
                                                        .unwrap_or(Ty::Unknown)
                                                })
                                                .collect(),
                                        )
                                    }
                                    None => {
                                        self.err(
                                            Diagnostic::error(
                                                "C0207",
                                                format!(
                                                    "`{tn}.{}` has no data, so it can't be called",
                                                    case.name
                                                ),
                                                span,
                                            )
                                            .with_fix(
                                                "remove the parentheses",
                                                vec![Edit {
                                                    span: Span::new(
                                                        name.span.end as usize,
                                                        span.end as usize,
                                                    ),
                                                    replacement: String::new(),
                                                }],
                                            ),
                                        );
                                        Ty::Named(tn, Vec::new())
                                    }
                                };
                            }
                        }
                        let mt = self.member(&bt, name, true);
                        self.call_value_with_sig(&tn, &name.name, mt, args, span)
                    }
                    Ty::Named(tn, targs) => {
                        let tn = tn.clone();
                        let subst = self.type_subst(&tn, targs);
                        if let Some(sig) = self.method_of(&tn, &name.name) {
                            if sig.is_static {
                                self.err(Diagnostic::error(
                                    "C0225",
                                    format!(
                                        "`{tn}.{}` is static; call it on the type: `{tn}.{}(...)`",
                                        sig.name, sig.name
                                    ),
                                    name.span,
                                ));
                            }
                            return self.call_sig(
                                &sig,
                                &subst,
                                args,
                                &format!("{tn}.{}", sig.name),
                                span,
                            );
                        }
                        let mt = self.member(&bt, name, true);
                        self.call_value(mt, args, &name.name, span)
                    }
                    Ty::Option(inner) if name.name == "Unwrap" => {
                        self.args_unknown(args);
                        (**inner).clone()
                    }
                    Ty::Result(inner, _) if name.name == "Unwrap" => {
                        self.args_unknown(args);
                        (**inner).clone()
                    }
                    _ => {
                        self.args_unknown(args);
                        Ty::Unknown
                    }
                }
            }
            _ => {
                let ft = self.expr(callee, None);
                self.call_value(ft, args, "this", span)
            }
        }
    }

    fn call_value_with_sig(
        &mut self,
        tn: &str,
        name: &str,
        ft: Ty,
        args: &[Arg],
        span: Span,
    ) -> Ty {
        if let Some(sig) = self
            .def(tn)
            .and_then(|d| d.methods.iter().find(|m| m.name == name))
            .cloned()
        {
            return self.call_sig(&sig, &[], args, &format!("{tn}.{name}"), span);
        }
        self.call_value(ft, args, name, span)
    }

    /// `Some(x)`, `Ok(x)`, `Err(e)`.
    fn builtin_ctor(&mut self, name: &str, args: &[Arg], expected: Option<&Ty>) -> Option<Ty> {
        let one = |c: &mut Self, want: Option<Ty>| -> Ty {
            if args.len() != 1 {
                let span = args.first().map(|a| a.value.span).unwrap_or_default();
                c.err(Diagnostic::error(
                    "C0205",
                    format!("`{name}` takes 1 argument, found {}", args.len()),
                    span,
                ));
                c.args_unknown(args);
                return want.unwrap_or(Ty::Unknown);
            }
            let a = &args[0].value;
            let t = c.expr(a, want.as_ref());
            if let Some(w) = &want {
                c.expect_ty(a.span, &t, w);
                if t.is_vague() {
                    return w.clone();
                }
            }
            t
        };
        match name {
            "Some" => {
                let want = match expected {
                    Some(Ty::Option(t)) => Some((**t).clone()),
                    _ => None,
                };
                Some(Ty::Option(Box::new(one(self, want))))
            }
            "Ok" | "Err" => {
                let (ok, err) = match expected {
                    Some(Ty::Result(t, e)) => ((**t).clone(), (**e).clone()),
                    _ => (Ty::Unknown, Ty::Unknown),
                };
                if name == "Ok" {
                    let t = one(self, Some(ok).filter(|t| *t != Ty::Unknown));
                    Some(Ty::Result(Box::new(t), Box::new(err)))
                } else {
                    let e = one(self, Some(err).filter(|t| *t != Ty::Unknown));
                    Some(Ty::Result(Box::new(ok), Box::new(e)))
                }
            }
            _ => None,
        }
    }

    /// Calling a record or class: `Point(1, 2)`, `Stack<string>()`.
    fn construct(
        &mut self,
        tn: &str,
        targs: Option<Vec<Ty>>,
        args: &[Arg],
        expected: Option<&Ty>,
        span: Span,
        name_span: Span,
    ) -> Ty {
        let Some(def) = self.def(tn).cloned() else {
            return Ty::Unknown;
        };
        match def.kind {
            DefKind::Enum => {
                let first = def
                    .cases
                    .first()
                    .map(|c| c.name.clone())
                    .unwrap_or_default();
                self.err(
                    Diagnostic::error(
                        "C0207",
                        format!(
                            "`{tn}` is an enum; construct one of its cases, as in `{tn}.{first}`"
                        ),
                        name_span,
                    )
                    .with_label("not a constructor"),
                );
                self.args_unknown(args);
                return Ty::Named(tn.into(), Vec::new());
            }
            DefKind::Interface => {
                self.err(Diagnostic::error(
                    "C0207",
                    format!("`{tn}` is an interface; it can't be constructed"),
                    name_span,
                ));
                self.args_unknown(args);
                return Ty::Unknown;
            }
            _ => {}
        }
        let mut subst: Vec<(String, Ty)> = match &targs {
            Some(ts) => def
                .generics
                .iter()
                .cloned()
                .zip(ts.iter().cloned())
                .collect(),
            None => match expected {
                Some(Ty::Named(n, a)) if n == tn => self.type_subst(n, a),
                _ => Vec::new(),
            },
        };
        let params = def.ctor.clone().unwrap_or_default();
        let inferred = self.check_args(&params, &subst, args, tn, span, &def.generics);
        for (n, t) in inferred {
            if !subst.iter().any(|(m, _)| *m == n) {
                subst.push((n, t));
            }
        }
        Ty::Named(
            tn.into(),
            def.generics
                .iter()
                .map(|g| {
                    subst
                        .iter()
                        .find(|(n, _)| n == g)
                        .map(|(_, t)| t.clone())
                        .unwrap_or(Ty::Unknown)
                })
                .collect(),
        )
    }

    fn call_sig(
        &mut self,
        sig: &FnSig,
        outer: &[(String, Ty)],
        args: &[Arg],
        label: &str,
        span: Span,
    ) -> Ty {
        let params: Vec<ParamSig> = sig
            .params
            .iter()
            .map(|p| ParamSig {
                name: p.name.clone(),
                ty: p.ty.subst(outer),
                has_default: p.has_default,
            })
            .collect();
        let mut subst = outer.to_vec();
        let inferred = self.check_args(&params, &subst, args, label, span, &sig.generics);
        subst.extend(inferred);
        sig.call_ret()
            .subst(&subst)
            .erase_params_unless(&self.ctx.generics)
    }

    fn call_value(&mut self, ft: Ty, args: &[Arg], label: &str, span: Span) -> Ty {
        match ft {
            Ty::Func(ps, ret) => {
                let params: Vec<ParamSig> = ps
                    .iter()
                    .enumerate()
                    .map(|(i, t)| ParamSig {
                        name: format!("#{i}"),
                        ty: t.clone(),
                        has_default: false,
                    })
                    .collect();
                self.check_args(&params, &[], args, label, span, &[]);
                *ret
            }
            t if t.is_vague() => {
                self.args_unknown(args);
                Ty::Unknown
            }
            Ty::TypeName(n) => {
                self.args_unknown(args);
                Ty::Named(n, Vec::new())
            }
            t => {
                self.err(
                    Diagnostic::error(
                        "C0207",
                        format!("`{label}` is `{t}`, which can't be called"),
                        span,
                    )
                    .with_label("not a function"),
                );
                self.args_unknown(args);
                Ty::Unknown
            }
        }
    }

    fn args_unknown(&mut self, args: &[Arg]) {
        for a in args {
            self.statement_only(&a.value);
            self.expr(&a.value, None);
        }
    }

    /// Matches arguments to parameters and checks their types. Returns inferred generics.
    fn check_args(
        &mut self,
        params: &[ParamSig],
        outer: &[(String, Ty)],
        args: &[Arg],
        label: &str,
        span: Span,
        generics: &[String],
    ) -> Vec<(String, Ty)> {
        let mut subst: Vec<(String, Ty)> = outer.to_vec();
        let mut filled = vec![false; params.len()];
        let mut positional = 0usize;
        let required = params.iter().filter(|p| !p.has_default).count();
        let mut too_many = false;
        for a in args {
            self.statement_only(&a.value);
            let idx = match &a.name {
                Some(n) => match params.iter().position(|p| p.name == n.name) {
                    Some(i) => Some(i),
                    None => {
                        let names: Vec<&str> = params.iter().map(|p| p.name.as_str()).collect();
                        let mut d = Diagnostic::error(
                            "C0206",
                            format!("`{label}` has no parameter named `{}`", n.name),
                            n.span,
                        );
                        if let Some(s) = suggest(&n.name, names) {
                            d = d.with_fix(
                                format!("change it to `{s}`"),
                                vec![Edit {
                                    span: n.span,
                                    replacement: s,
                                }],
                            );
                        }
                        self.err(d);
                        None
                    }
                },
                None => {
                    let i = positional;
                    positional += 1;
                    if i < params.len() {
                        Some(i)
                    } else {
                        too_many = true;
                        None
                    }
                }
            };
            match idx {
                Some(i) => {
                    if filled[i] {
                        self.err(Diagnostic::error(
                            "C0206",
                            format!("`{}` is given twice", params[i].name),
                            a.value.span,
                        ));
                    }
                    filled[i] = true;
                    let pty = params[i].ty.subst(&subst);
                    let want = if Self::contains_param(&pty)
                        && pty.subst(&subst) == pty
                        && !generics.is_empty()
                    {
                        None
                    } else {
                        Some(pty.clone())
                    };
                    let at = self.expr(&a.value, want.as_ref().or(Some(&pty)));
                    if Self::contains_param(&pty) {
                        let mut found = Vec::new();
                        self.unify(&pty, &at, &mut found);
                        for (n, t) in found {
                            if generics.contains(&n) && !subst.iter().any(|(m, _)| *m == n) {
                                subst.push((n, t));
                            }
                        }
                    }
                    let pty = pty.subst(&subst);
                    self.expect_ty(a.value.span, &at, &pty);
                }
                None => {
                    self.expr(&a.value, None);
                }
            }
        }
        let given = args.len();
        if too_many || filled.iter().zip(params).any(|(f, p)| !f && !p.has_default) {
            let expected = if required == params.len() {
                format!("{}", params.len())
            } else {
                format!("{required} to {}", params.len())
            };
            let word = if params.len() == 1 && required == 1 {
                "argument"
            } else {
                "arguments"
            };
            let missing: Vec<&str> = filled
                .iter()
                .zip(params)
                .filter(|(f, p)| !**f && !p.has_default)
                .map(|(_, p)| p.name.as_str())
                .filter(|n| !n.starts_with('#'))
                .collect();
            let mut d = Diagnostic::error(
                "C0205",
                format!("`{label}` takes {expected} {word}, found {given}"),
                span,
            );
            if !missing.is_empty() {
                d = d.with_label(format!("missing {}", missing.join(", ")));
            }
            self.err(d);
        }
        subst
    }

    // ------------------------------------------------------------------ match and patterns

    fn match_expr(
        &mut self,
        e: &Expr,
        scrutinee: &Expr,
        arms: &[MatchArm],
        expected: Option<&Ty>,
    ) -> Ty {
        let mut st = self.expr(scrutinee, None);
        if st.is_vague() {
            st = self.infer_from_patterns(arms).unwrap_or(st);
        }
        let mut rows = Vec::new();
        let mut result: Option<Ty> = expected.cloned();
        for arm in arms {
            self.push();
            let p = self.pattern(&arm.pat, &st);
            if let Some(g) = &arm.guard {
                let bindings = self.condition(g);
                for (n, l) in bindings {
                    self.bind(&n, l);
                }
            } else {
                rows.push(p);
            }
            let want = result.clone();
            let t = self.expr(&arm.body, want.as_ref());
            if let (Some(exp), true) = (
                expected,
                !arm.body.kind.is_block_like() || matches!(arm.body.kind, ExprKind::Block(_)),
            ) {
                if !matches!(arm.body.kind, ExprKind::Block(ref b) if b.tail.is_none()) {
                    self.expect_ty(arm.body.span, &t, exp);
                }
            }
            if result.is_none() && t != Ty::Never {
                result = Some(t);
            }
            self.pop();
        }
        self.exhaustiveness(e, arms, &rows, &st);
        result.unwrap_or(Ty::Never)
    }

    /// A scrutinee of unknown type matched with `Some`/`None`, `Ok`/`Err` or `Enum.Case`.
    fn infer_from_patterns(&self, arms: &[MatchArm]) -> Option<Ty> {
        for arm in arms {
            match &arm.pat.kind {
                PatternKind::Case { path, .. } => {
                    let first = &path.segments[0].name;
                    match first.as_str() {
                        "Some" | "None" if path.segments.len() == 1 => {
                            return Some(Ty::Option(Box::new(Ty::Unknown)))
                        }
                        "Ok" | "Err" if path.segments.len() == 1 => {
                            return Some(Ty::Result(Box::new(Ty::Unknown), Box::new(Ty::Unknown)))
                        }
                        _ => {
                            if path.segments.len() == 2
                                && self.def(first).is_some_and(|d| d.kind == DefKind::Enum)
                            {
                                return Some(Ty::Named(first.clone(), Vec::new()));
                            }
                        }
                    }
                }
                PatternKind::Name(id) if id.name == "None" => {
                    return Some(Ty::Option(Box::new(Ty::Unknown)))
                }
                _ => {}
            }
        }
        None
    }

    fn exhaustiveness(&mut self, e: &Expr, arms: &[MatchArm], rows: &[Pat], st: &Ty) {
        let missing = exhaust::missing_patterns(rows, st, self, 12);
        if missing.is_empty() {
            return;
        }
        let rendered: Vec<String> = missing.iter().map(|p| exhaust::render(p, true)).collect();
        let quoted: Vec<String> = rendered.iter().map(|r| format!("`{r}`")).collect();
        let message = if rendered.len() == 1 {
            format!("`match` doesn't handle {}", quoted[0])
        } else {
            format!(
                "`match` doesn't handle {} cases: {}",
                rendered.len(),
                quoted.join(", ")
            )
        };
        let keyword = Span::new(e.span.start as usize, e.span.start as usize + 5);
        let mut d = Diagnostic::error("C0209", message, keyword)
            .with_label("missing cases")
            .with_note("add the missing cases, or `_ => ...` to handle everything else");
        if let Some(edits) = self.missing_arms_fix(e.span, arms, &rendered) {
            let what = if rendered.len() == 1 {
                "add the missing case"
            } else {
                "add the missing cases"
            };
            d = d.with_fix(what, edits);
        }
        self.err(d);
    }

    /// Edits that insert `Case => panic("not handled yet"),` arms before the closing brace.
    fn missing_arms_fix(
        &self,
        span: Span,
        arms: &[MatchArm],
        cases: &[String],
    ) -> Option<Vec<Edit>> {
        let src = self.src.as_bytes();
        let close = span.end as usize - 1;
        if src.get(close) != Some(&b'}') {
            return None;
        }
        let line_start = self.src[..close].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let own_line = self.src[line_start..close].trim().is_empty();
        let mut edits = Vec::new();
        let last_end = arms.last().map(|a| a.span.end as usize);
        let needs_comma = match (arms.last(), last_end) {
            (Some(a), Some(end)) => {
                !self.src[end..close].contains(',') && !a.body.kind.is_block_like()
            }
            _ => false,
        };
        if needs_comma {
            edits.push(Edit {
                span: Span::at(last_end.unwrap() as u32),
                replacement: ",".into(),
            });
        }
        if own_line {
            let indent = match arms.first() {
                Some(a) => {
                    let s = a.span.start as usize;
                    let ls = self.src[..s].rfind('\n').map(|i| i + 1).unwrap_or(0);
                    self.src[ls..s].to_string()
                }
                None => format!("{}    ", &self.src[line_start..close]),
            };
            let text: String = cases
                .iter()
                .map(|c| format!("{indent}{c} => panic(\"not handled yet\"),\n"))
                .collect();
            edits.push(Edit {
                span: Span::at(line_start as u32),
                replacement: text,
            });
        } else {
            // `match x { A => 1, }` becomes `match x { A => 1, B => panic(...), }`
            let text: String = cases
                .iter()
                .map(|c| format!("{c} => panic(\"not handled yet\"), "))
                .collect();
            let lead = if self.src[..close].ends_with(' ') {
                ""
            } else {
                " "
            };
            edits.push(Edit {
                span: Span::at(close as u32),
                replacement: format!("{lead}{text}"),
            });
        }
        Some(edits)
    }

    /// Checks a pattern against a type, binds its names, and reduces it for exhaustiveness.
    fn pattern(&mut self, p: &Pattern, ty: &Ty) -> Pat {
        match &p.kind {
            PatternKind::Wild => Pat::Wild,
            PatternKind::Lit(lit) => {
                let lt = match lit {
                    Lit::Bool(_) => Ty::Bool,
                    Lit::Str(_) => Ty::Str,
                    Lit::Int { .. } if ty.is_numeric() => ty.clone(),
                    Lit::Int {
                        suffix: Some('L'), ..
                    } => Ty::Long,
                    Lit::Int { .. } => Ty::Int,
                    Lit::Float { .. } if *ty == Ty::Float => Ty::Float,
                    Lit::Float { .. } => Ty::Double,
                    Lit::Unit => Ty::Void,
                };
                if !self.assignable(&lt, ty) {
                    self.err(
                        Diagnostic::error(
                            "C0204",
                            format!("this pattern is `{lt}`, but the value is `{ty}`"),
                            p.span,
                        )
                        .with_label("can never match"),
                    );
                }
                match lit {
                    Lit::Bool(b) => Pat::Ctor(bool_ctor(*b), Vec::new()),
                    Lit::Unit => Pat::Wild,
                    _ => Pat::Partial,
                }
            }
            PatternKind::Name(id) => {
                if let Some(c) = self.unit_case(&id.name, ty) {
                    return c;
                }
                if let Some(arity) = self.case_with_data(&id.name, ty) {
                    let holes = vec!["_"; arity].join(", ");
                    self.err(
                        Diagnostic::error(
                            "C0205",
                            format!(
                                "`{}` carries data; match it as `{}({holes})`",
                                id.name, id.name
                            ),
                            id.span,
                        )
                        .with_fix(
                            "add the fields",
                            vec![Edit {
                                span: Span::at(id.span.end),
                                replacement: format!("({holes})"),
                            }],
                        ),
                    );
                    return Pat::Wild;
                }
                self.bind(
                    &id.name,
                    Local {
                        ty: ty.clone(),
                        mutable: false,
                        let_kw: None,
                    },
                );
                Pat::Wild
            }
            PatternKind::Tuple(ps) => {
                let tys: Vec<Ty> = match ty {
                    Ty::Tuple(ts) if ts.len() == ps.len() => ts.clone(),
                    t if t.is_vague() => vec![Ty::Unknown; ps.len()],
                    t => {
                        self.err(Diagnostic::error(
                            "C0204",
                            format!("a tuple pattern can't match `{t}`"),
                            p.span,
                        ));
                        vec![Ty::Unknown; ps.len()]
                    }
                };
                let args: Vec<Pat> = ps
                    .iter()
                    .zip(&tys)
                    .map(|(p, t)| self.pattern(p, t))
                    .collect();
                Pat::Ctor(tuple_ctor(ps.len()), args)
            }
            PatternKind::Case { path, args } => self.case_pattern(p, path, args.as_deref(), ty),
        }
    }

    fn unit_case(&self, name: &str, ty: &Ty) -> Option<Pat> {
        match ty {
            Ty::Option(_) if name == "None" => Some(Pat::Ctor(option_ctors().1, Vec::new())),
            t if t.is_vague() && name == "None" => Some(Pat::Ctor(option_ctors().1, Vec::new())),
            Ty::Named(n, _) => {
                let def = self.def(n)?;
                let case = def.case(name)?;
                case.fields
                    .is_none()
                    .then(|| Pat::Ctor(case_ctor(def, &case.name, 0), Vec::new()))
            }
            _ => None,
        }
    }

    fn case_with_data(&self, name: &str, ty: &Ty) -> Option<usize> {
        match ty {
            Ty::Option(_) if name == "Some" => Some(1),
            Ty::Result(..) if name == "Ok" || name == "Err" => Some(1),
            Ty::Named(n, _) => self.def(n)?.case(name)?.fields.as_ref().map(Vec::len),
            _ => None,
        }
    }

    fn case_pattern(&mut self, p: &Pattern, path: &Path, args: Option<&[Pattern]>, ty: &Ty) -> Pat {
        let segs: Vec<&str> = path.segments.iter().map(|s| s.name.as_str()).collect();
        // Which constructor, and the types of its fields.
        let (ctor, field_tys): (Ctor, Vec<Ty>) = match (segs.as_slice(), ty) {
            (["Some"], Ty::Option(t)) => (option_ctors().0, vec![(**t).clone()]),
            (["None"], Ty::Option(_)) => (option_ctors().1, vec![]),
            (["Ok"], Ty::Result(t, _)) => (result_ctors().0, vec![(**t).clone()]),
            (["Err"], Ty::Result(_, e)) => (result_ctors().1, vec![(**e).clone()]),
            (["Some"], t) if t.is_vague() => (option_ctors().0, vec![Ty::Unknown]),
            (["None"], t) if t.is_vague() => (option_ctors().1, vec![]),
            (["Ok"], t) if t.is_vague() => (result_ctors().0, vec![Ty::Unknown]),
            (["Err"], t) if t.is_vague() => (result_ctors().1, vec![Ty::Unknown]),
            ([case], Ty::Named(n, targs)) => match self.def(n).cloned() {
                Some(def) if def.kind == DefKind::Enum => match def.case(case) {
                    Some(c) => {
                        let subst = self.type_subst(n, targs);
                        let fields = c.fields.clone().unwrap_or_default();
                        (
                            case_ctor(&def, case, fields.len()),
                            fields.iter().map(|f| f.ty.subst(&subst)).collect(),
                        )
                    }
                    None => return self.unknown_case(&def, case, path.span, args),
                },
                Some(def) if def.kind == DefKind::Record && def.name == *case => {
                    let subst = self.type_subst(n, targs);
                    let fields = def.ctor.clone().unwrap_or_default();
                    (
                        record_ctor(&def.name, fields.len()),
                        fields.iter().map(|f| f.ty.subst(&subst)).collect(),
                    )
                }
                _ => return self.pattern_mismatch(p, ty, args),
            },
            ([enum_name, case], _) => match self.def(enum_name).cloned() {
                Some(def) if def.kind == DefKind::Enum => {
                    if let Ty::Named(n, _) = ty {
                        if n != enum_name {
                            return self.pattern_mismatch(p, ty, args);
                        }
                    } else if !ty.is_vague() {
                        return self.pattern_mismatch(p, ty, args);
                    }
                    match def.case(case) {
                        Some(c) => {
                            let subst = match ty {
                                Ty::Named(n, targs) => self.type_subst(n, targs),
                                _ => Vec::new(),
                            };
                            let fields = c.fields.clone().unwrap_or_default();
                            if c.fields.is_none() && args.is_some() {
                                self.err(Diagnostic::error(
                                    "C0205",
                                    format!("`{enum_name}.{case}` has no data"),
                                    p.span,
                                ));
                            }
                            (
                                case_ctor(&def, case, fields.len()),
                                fields.iter().map(|f| f.ty.subst(&subst)).collect(),
                            )
                        }
                        None => return self.unknown_case(&def, case, path.segments[1].span, args),
                    }
                }
                Some(_) => return self.pattern_mismatch(p, ty, args),
                None => {
                    // A standard-library enum such as `ModelError.Refused(...)`: check what we can.
                    if !STD_TYPES.contains(enum_name) {
                        let r = Resolver {
                            type_names: &self.type_names,
                        };
                        let fake = Type {
                            kind: TypeKind::Named {
                                path: Path {
                                    segments: vec![path.segments[0].clone()],
                                    span: path.segments[0].span,
                                },
                                args: vec![],
                                uses: vec![],
                            },
                            span: path.segments[0].span,
                        };
                        r.resolve(&fake, &[], &mut self.diags);
                    }
                    for a in args.unwrap_or_default() {
                        self.pattern(a, &Ty::Unknown);
                    }
                    return Pat::Partial;
                }
            },
            ([single], t) if t.is_vague() => {
                // Unknown scrutinee and a bare case name: find a unique enum with that case.
                let owners: Vec<TypeDef> = self
                    .syms
                    .types
                    .values()
                    .filter(|d| d.case(single).is_some())
                    .cloned()
                    .collect();
                if let [def] = owners.as_slice() {
                    let fields = def
                        .case(single)
                        .and_then(|c| c.fields.clone())
                        .unwrap_or_default();
                    (
                        case_ctor(def, single, fields.len()),
                        fields.iter().map(|f| f.ty.erase_params()).collect(),
                    )
                } else {
                    for a in args.unwrap_or_default() {
                        self.pattern(a, &Ty::Unknown);
                    }
                    return Pat::Partial;
                }
            }
            _ => return self.pattern_mismatch(p, ty, args),
        };
        let args = args.unwrap_or_default();
        if args.len() != field_tys.len() && !(args.is_empty() && field_tys.is_empty()) {
            let name = path.to_string();
            self.err(Diagnostic::error(
                "C0205",
                format!(
                    "`{name}` has {} field{}, but the pattern has {}",
                    field_tys.len(),
                    if field_tys.len() == 1 { "" } else { "s" },
                    args.len()
                ),
                p.span,
            ));
        }
        let sub: Vec<Pat> = field_tys
            .iter()
            .enumerate()
            .map(|(i, t)| match args.get(i) {
                Some(a) => self.pattern(a, t),
                None => Pat::Wild,
            })
            .collect();
        for a in args.iter().skip(field_tys.len()) {
            self.pattern(a, &Ty::Unknown);
        }
        Pat::Ctor(ctor, sub)
    }

    fn unknown_case(
        &mut self,
        def: &TypeDef,
        case: &str,
        span: Span,
        args: Option<&[Pattern]>,
    ) -> Pat {
        let mut d = Diagnostic::error(
            "C0203",
            format!("`{}` has no case `{case}`", def.name),
            span,
        )
        .with_label("not a case");
        if let Some(s) = suggest(case, def.cases.iter().map(|c| c.name.as_str())) {
            d = d.with_fix(
                format!("change it to `{s}`"),
                vec![Edit {
                    span,
                    replacement: s,
                }],
            );
        }
        self.err(d);
        for a in args.unwrap_or_default() {
            self.pattern(a, &Ty::Unknown);
        }
        Pat::Partial
    }

    fn pattern_mismatch(&mut self, p: &Pattern, ty: &Ty, args: Option<&[Pattern]>) -> Pat {
        self.err(
            Diagnostic::error(
                "C0204",
                format!("this pattern can't match a value of type `{ty}`"),
                p.span,
            )
            .with_label("wrong kind of pattern"),
        );
        for a in args.unwrap_or_default() {
            self.pattern(a, &Ty::Unknown);
        }
        Pat::Partial
    }
}

impl Ctors for Checker<'_> {
    fn ctors(&self, ty: &Ty) -> Option<Vec<(Ctor, Vec<Ty>)>> {
        match ty {
            Ty::Bool => Some(vec![(bool_ctor(true), vec![]), (bool_ctor(false), vec![])]),
            Ty::Option(t) => {
                let (some, none) = option_ctors();
                Some(vec![(some, vec![(**t).clone()]), (none, vec![])])
            }
            Ty::Result(t, e) => {
                let (ok, err) = result_ctors();
                Some(vec![(ok, vec![(**t).clone()]), (err, vec![(**e).clone()])])
            }
            Ty::Tuple(ts) => Some(vec![(tuple_ctor(ts.len()), ts.clone())]),
            Ty::Named(n, args) => {
                let def = self.def(n)?;
                let subst = self.type_subst(n, args);
                match def.kind {
                    DefKind::Enum => Some(
                        def.cases
                            .iter()
                            .map(|c| {
                                let fields = c.fields.clone().unwrap_or_default();
                                (
                                    case_ctor(def, &c.name, fields.len()),
                                    fields.iter().map(|f| f.ty.subst(&subst)).collect(),
                                )
                            })
                            .collect(),
                    ),
                    DefKind::Record => {
                        let fields = def.ctor.clone().unwrap_or_default();
                        Some(vec![(
                            record_ctor(&def.name, fields.len()),
                            fields.iter().map(|f| f.ty.subst(&subst)).collect(),
                        )])
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

trait EraseUnless {
    fn erase_params_unless(&self, keep: &[String]) -> Ty;
}

impl EraseUnless for Ty {
    /// Generic parameters of the function being checked stay; any others become `Unknown`.
    fn erase_params_unless(&self, keep: &[String]) -> Ty {
        let subst: Vec<(String, Ty)> = Vec::new();
        let t = self.subst(&subst);
        if keep.is_empty() {
            return t.erase_params();
        }
        fn go(t: &Ty, keep: &[String]) -> Ty {
            match t {
                Ty::Param(n) if keep.contains(n) => t.clone(),
                Ty::Param(_) => Ty::Unknown,
                Ty::Option(a) => Ty::Option(Box::new(go(a, keep))),
                Ty::List(a) => Ty::List(Box::new(go(a, keep))),
                Ty::Set(a) => Ty::Set(Box::new(go(a, keep))),
                Ty::Task(a) => Ty::Task(Box::new(go(a, keep))),
                Ty::Result(a, b) => Ty::Result(Box::new(go(a, keep)), Box::new(go(b, keep))),
                Ty::Map(a, b) => Ty::Map(Box::new(go(a, keep)), Box::new(go(b, keep))),
                Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(|t| go(t, keep)).collect()),
                Ty::Named(n, ts) => Ty::Named(n.clone(), ts.iter().map(|t| go(t, keep)).collect()),
                other => other.clone(),
            }
        }
        go(&t, keep)
    }
}

/// Does this loop body contain a `break` for this loop (not for a nested loop or lambda)?
fn breaks_out(e: &Expr) -> bool {
    fn stmt(s: &Stmt) -> bool {
        match &s.kind {
            StmtKind::Let { init, .. } => init.as_ref().is_some_and(breaks_out),
            StmtKind::Expr { expr, .. } => breaks_out(expr),
            StmtKind::Item(_) => false,
        }
    }
    match &e.kind {
        ExprKind::Break => true,
        ExprKind::While { .. }
        | ExprKind::For { .. }
        | ExprKind::Foreach { .. }
        | ExprKind::Lambda { .. } => false,
        ExprKind::Block(b) => b.stmts.iter().any(stmt) || b.tail.as_deref().is_some_and(breaks_out),
        ExprKind::If {
            cond,
            then,
            otherwise,
        } => breaks_out(cond) || breaks_out(then) || otherwise.as_deref().is_some_and(breaks_out),
        ExprKind::Match { scrutinee, arms } => {
            breaks_out(scrutinee) || arms.iter().any(|a| breaks_out(&a.body))
        }
        _ => false,
    }
}

fn bool_ctor(b: bool) -> Ctor {
    Ctor {
        name: b.to_string(),
        qualifier: None,
        arity: 0,
        unit: true,
    }
}

fn option_ctors() -> (Ctor, Ctor) {
    (
        Ctor {
            name: "Some".into(),
            qualifier: None,
            arity: 1,
            unit: false,
        },
        Ctor {
            name: "None".into(),
            qualifier: None,
            arity: 0,
            unit: true,
        },
    )
}

fn result_ctors() -> (Ctor, Ctor) {
    (
        Ctor {
            name: "Ok".into(),
            qualifier: None,
            arity: 1,
            unit: false,
        },
        Ctor {
            name: "Err".into(),
            qualifier: None,
            arity: 1,
            unit: false,
        },
    )
}

fn tuple_ctor(n: usize) -> Ctor {
    Ctor {
        name: "()".into(),
        qualifier: None,
        arity: n,
        unit: false,
    }
}

fn record_ctor(name: &str, n: usize) -> Ctor {
    Ctor {
        name: name.into(),
        qualifier: None,
        arity: n,
        unit: false,
    }
}

fn case_ctor(def: &TypeDef, case: &str, arity: usize) -> Ctor {
    let unit = def.case(case).is_some_and(|c| c.fields.is_none());
    Ctor {
        name: case.into(),
        qualifier: Some(def.name.clone()),
        arity,
        unit,
    }
}
