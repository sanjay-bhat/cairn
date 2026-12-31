//! A project file's check as a program of one file would have it (decision 0040's tools).
//!
//! Inside a project every declaration has a full name and every span is in its file's own
//! range of offsets (`project.rs`). The editor queries (`ide.rs`) were written for one
//! file: names as written, offsets into the text. `local` gives them that: the same
//! check with each full name replaced by the name this file writes for it, and this
//! file's spans moved back to its text. A project layer (`db.rs`) then joins the answers
//! of several files by turning each file's names back into full ones.

use super::defaults::WhenLeftOut;
use super::symbols::{CaseSig, FieldSig, FnSig, ParamSig, Symbols, TypeDef};
use super::ty::Ty;
use super::{Analysis, LocalDef, Locals, Named, Types};
use crate::diag::Span;
use std::collections::HashMap;
use std::sync::Arc;

/// The names of one file: a full name, and what the file writes for it.
pub struct Local<'a> {
    pub file: usize,
    pub short: &'a HashMap<String, String>,
}

impl Local<'_> {
    pub fn name(&self, full: &str) -> String {
        self.short
            .get(full)
            .cloned()
            .unwrap_or_else(|| full.to_string())
    }

    /// A span of this file, in its own text. Another file's is left where it is: it is
    /// past the end of any text, so it can't be taken for a place in this one.
    fn span(&self, s: Span) -> Span {
        if s.file() == self.file {
            s.local()
        } else {
            s
        }
    }

    fn ty(&self, t: &Ty) -> Ty {
        let b = |t: &Ty| Box::new(self.ty(t));
        let all = |ts: &[Ty]| ts.iter().map(|t| self.ty(t)).collect::<Vec<_>>();
        match t {
            Ty::Option(a) => Ty::Option(b(a)),
            Ty::Result(a, e) => Ty::Result(b(a), b(e)),
            Ty::List(a) => Ty::List(b(a)),
            Ty::Map(k, v) => Ty::Map(b(k), b(v)),
            Ty::Set(a) => Ty::Set(b(a)),
            Ty::Deque(a) => Ty::Deque(b(a)),
            Ty::Buffer(a) => Ty::Buffer(b(a)),
            Ty::Tuple(ts) => Ty::Tuple(all(ts)),
            Ty::Task(a) => Ty::Task(b(a)),
            Ty::Func(ps, r, c) => Ty::Func(all(ps), b(r), c.clone()),
            Ty::Named(n, args) => Ty::Named(self.name(n), all(args)),
            Ty::Opaque(n, args) => Ty::Opaque(n.clone(), all(args)),
            Ty::TypeName(n) => Ty::TypeName(self.name(n)),
            other => other.clone(),
        }
    }

    fn param(&self, p: &ParamSig) -> ParamSig {
        ParamSig {
            name: p.name.clone(),
            ty: self.ty(&p.ty),
            default: p.default.as_ref().map(|d| WhenLeftOut {
                span: self.span(d.span),
                ..d.clone()
            }),
            span: self.span(p.span),
        }
    }

    /// `top`: a top-level function, whose name is a full one.
    fn sig(&self, f: &FnSig, top: bool) -> FnSig {
        FnSig {
            name: if top {
                self.name(&f.name)
            } else {
                f.name.clone()
            },
            generics: f.generics.clone(),
            params: f.params.iter().map(|p| self.param(p)).collect(),
            ret: self.ty(&f.ret),
            is_async: f.is_async,
            is_static: f.is_static,
            has_body: f.has_body,
            bounds: f
                .bounds
                .iter()
                .map(|(g, ts)| (g.clone(), ts.iter().map(|t| self.ty(t)).collect()))
                .collect(),
            uses: f.uses.clone(),
            span: self.span(f.span),
        }
    }

    fn def(&self, d: &TypeDef) -> TypeDef {
        TypeDef {
            name: self.name(&d.name),
            kind: d.kind,
            generics: d.generics.clone(),
            fields: d
                .fields
                .iter()
                .map(|f| FieldSig {
                    name: f.name.clone(),
                    ty: self.ty(&f.ty),
                    mutable: f.mutable,
                    span: self.span(f.span),
                })
                .collect(),
            cases: d
                .cases
                .iter()
                .map(|c| CaseSig {
                    name: c.name.clone(),
                    span: self.span(c.span),
                    fields: c
                        .fields
                        .as_ref()
                        .map(|fs| fs.iter().map(|p| self.param(p)).collect()),
                })
                .collect(),
            methods: d.methods.iter().map(|m| self.sig(m, false)).collect(),
            properties: d
                .properties
                .iter()
                .map(|(n, t)| (n.clone(), self.ty(t)))
                .collect(),
            ctor: d
                .ctor
                .as_ref()
                .map(|ps| ps.iter().map(|p| self.param(p)).collect()),
            implements: d.implements.iter().map(|t| self.ty(t)).collect(),
            span: self.span(d.span),
            private_members: d
                .private_members
                .iter()
                .map(|(n, s)| (n.clone(), self.span(*s)))
                .collect(),
            opaque: d.opaque,
            places: Default::default(),
            own: d.own.clone(),
            apart: super::packages::Apart {
                elsewhere: d.apart.elsewhere.clone(),
                unclear: d.apart.unclear.clone(),
                unopened: d.apart.unopened.iter().map(|n| self.name(n)).collect(),
                ..Default::default()
            },
        }
    }

    /// `analysis`, the check of this file inside its project, as the check of a program
    /// of one file. Its messages aren't carried: the database hands those out.
    pub fn analysis(&self, analysis: &Analysis) -> Analysis {
        let key = |k: &(u32, u32)| {
            let s = self.span(Span {
                start: k.0,
                end: k.1,
            });
            (s.start, s.end)
        };
        let syms = &analysis.syms;
        let std_ext: Vec<(Ty, TypeDef)> = syms
            .std_ext
            .iter()
            .map(|(t, d)| {
                let mut def = self.def(d);
                def.name = d.name.clone();
                (self.ty(t), def)
            })
            .collect();
        let local = Symbols {
            capabilities: syms.capabilities.clone(),
            allowances: syms.allowances.clone(),
            types: syms
                .types
                .values()
                .map(|d| (self.name(&d.name), self.def(d).into()))
                .collect(),
            funcs: syms
                .funcs
                .values()
                .map(|f| (self.name(&f.name), self.sig(f, true)))
                .collect(),
            externs: syms
                .externs
                .iter()
                .map(|(n, x)| (self.name(n), x.clone()))
                .collect(),
            hosts: syms
                .hosts
                .iter()
                .map(|(n, h)| (self.name(n), h.clone()))
                .collect(),
            consts: syms
                .consts
                .values()
                .map(|c| {
                    let mut c = c.clone();
                    c.name = self.name(&c.name);
                    c.ty = self.ty(&c.ty);
                    c.span = self.span(c.span);
                    (c.name.clone(), c)
                })
                .collect(),
            std_ext_of: index_by(&std_ext, |t| t.clone()),
            std_ext_named: index_by(&std_ext, |t| t.to_string()),
            std_ext,
            std_ext_at: syms
                .std_ext_at
                .iter()
                .map(|(s, i)| (self.span(*s), *i))
                .collect(),
            wire: syms
                .wire
                .iter()
                .map(|(k, v)| {
                    // `Type.Field` or `Type.Case.Field`: the type as this file names it.
                    let (owner, rest) = k.split_at(k.find('.').unwrap_or(k.len()));
                    // The longest type the key starts with, looked up at each of its dots.
                    let full = k
                        .rmatch_indices('.')
                        .map(|(at, _)| &k[..at])
                        .find(|t| syms.types.contains_key(*t));
                    match full {
                        Some(t) => (format!("{}{}", self.name(t), &k[t.len()..]), v.clone()),
                        None => (format!("{owner}{rest}"), v.clone()),
                    }
                })
                .collect(),
        };
        let t = &analysis.types;
        let types = Types(
            t.0.iter().map(|(k, v)| (key(k), self.ty(v))).collect(),
            t.1.iter()
                .map(|(k, v)| (key(k), v.iter().map(|t| self.ty(t)).collect()))
                .collect(),
            t.2.iter().map(key).collect(),
            t.3.iter().map(|(k, v)| (key(k), self.ty(v))).collect(),
            t.4.iter().map(key).collect(),
            t.5.iter().map(|(k, s)| (key(k), s.clone())).collect(),
            t.6,
            t.7.iter().map(key).collect(),
        );
        let l = &analysis.locals;
        let locals = Locals {
            defs: l
                .defs
                .iter()
                .map(|d| LocalDef {
                    name: d.name.clone(),
                    span: self.span(d.span),
                    ty: self.ty(&d.ty),
                    kind: d.kind,
                    visible_to: d.visible_to - crate::diag::file_base(self.file),
                })
                .collect(),
            uses: l
                .uses
                .iter()
                .map(|(a, b)| (self.span(*a), self.span(*b)))
                .collect(),
            names: l
                .names
                .iter()
                .map(|(at, n)| {
                    let n = match n {
                        Named::Func(f) => Named::Func(self.name(f)),
                        Named::Type(t) => Named::Type(self.name(t)),
                        Named::Member(o, m) => Named::Member(self.name(o), m.clone()),
                        Named::Case(o, c) => Named::Case(self.name(o), c.clone()),
                    };
                    (self.span(*at), n)
                })
                .collect(),
        };
        Analysis {
            diags: Vec::new(),
            syms: Arc::new(local),
            types,
            locals,
            doubts: Vec::new(),
            state: Default::default(),
            conversions: Vec::new(),
        }
    }
}

/// Where each entry is, by a key of its type: the first of two with the same one.
fn index_by<K: std::hash::Hash + Eq>(
    entries: &[(Ty, TypeDef)],
    key: impl Fn(&Ty) -> K,
) -> std::collections::HashMap<K, usize> {
    let mut at = std::collections::HashMap::new();
    for (i, (t, _)) in entries.iter().enumerate() {
        at.entry(key(t)).or_insert(i);
    }
    at
}
