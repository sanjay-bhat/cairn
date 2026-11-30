//! Records, classes, enums and tuples as Wasm GC structs (Phase 2, milestone 1).
//!
//! How values are laid out (spec chapter 7):
//!
//! - A **record** or **class** is a struct with a field per declared field, in order. Record
//!   fields can't change; class fields can.
//! - An **enum** is a base struct holding a tag, the case's position. A case with data is a
//!   final subtype that adds the case's fields after the tag; a case without data is just the
//!   base struct. `match` reads the tag, then casts to the case.
//! - A **tuple** is a struct with a field per element, one struct type per list of types.
//!
//! All struct types go in one recursive group at the start of the type section, so a type's
//! index is final as soon as it's made and types can refer to each other (a linked list's
//! tail). Values are nullable references, so locals and globals can start empty; Cairn code
//! never sees a null.
//!
//! Each type's methods, properties and constructor become functions (`Member`), as do the
//! equality and printing functions decisions 0015 asks for, which are made only for types a
//! program compares or prints.

use super::runtime::Import;
use super::{scalar_valtype, type_feature, Body, FnGen, FuncKey, Gen, Label, R};
use crate::check::symbols::{DefKind, FnSig, Resolver, Symbols};
use crate::check::ty::Ty;
use crate::diag::Span;
use crate::syntax::ast::*;
use std::collections::HashMap;
use wasm_encoder::{
    BlockType, FieldType, HeapType, Instruction as I, RefType, StorageType, ValType,
};

/// A struct type before it has an index.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum GcKey {
    /// A record or class.
    Struct(Ty),
    /// An enum: the tag every case starts with. A case without data has this type.
    Base(Ty),
    /// An enum case with data, by its position.
    Case(Ty, usize),
    Tuple(Vec<Ty>),
}

/// A struct type for the type section.
pub(super) struct GcDef {
    pub(super) fields: Vec<FieldType>,
    pub(super) is_final: bool,
    pub(super) supertype: Option<u32>,
}

/// A function that belongs to a type. Interned so `FuncKey` stays `Copy`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Member {
    /// A method, static or not, by name.
    Method(Ty, String),
    /// A property's body.
    Prop(Ty, String),
    /// A record's or class's constructor.
    Ctor(Ty),
    /// `==` for a record, enum or tuple.
    Eq(Ty),
    /// A value's text (decision 0015).
    Str(Ty),
}

/// The syntax of a record, class or enum, with the members of its `extend` blocks.
pub(super) struct TypeAst<'a> {
    pub(super) record_params: Option<&'a [Param]>,
    pub(super) cases: &'a [EnumCase],
    pub(super) members: Vec<&'a Item>,
}

const TAG: FieldType = FieldType {
    element_type: StorageType::Val(ValType::I32),
    mutable: false,
};

fn ref_to(idx: u32) -> ValType {
    ValType::Ref(RefType {
        nullable: true,
        heap_type: HeapType::Concrete(idx),
    })
}

// -------------------------------------------------------------------------------- the module

impl<'a> Gen<'a> {
    pub(super) fn declare_type(&mut self, item: &'a Item) {
        let (name, ast) = match &item.kind {
            ItemKind::Record(r) => (
                &r.name.name,
                TypeAst {
                    record_params: Some(&r.params),
                    cases: &[],
                    members: r.members.iter().collect(),
                },
            ),
            ItemKind::Class(c) => (
                &c.name.name,
                TypeAst {
                    record_params: None,
                    cases: &[],
                    members: c.members.iter().collect(),
                },
            ),
            ItemKind::Enum(e) => (
                &e.name.name,
                TypeAst {
                    record_params: None,
                    cases: &e.cases,
                    members: e.members.iter().collect(),
                },
            ),
            _ => return,
        };
        if self.type_asts.contains_key(name) {
            return; // the checker reported C0211
        }
        self.type_order.push(name.clone());
        self.type_asts.insert(name.clone(), ast);
    }

    pub(super) fn declare_extend(&mut self, item: &'a Item) {
        let ItemKind::Extend(x) = &item.kind else {
            return;
        };
        let TypeKind::Named { path, .. } = &x.target.kind else {
            return;
        };
        if let Some(ast) = self.type_asts.get_mut(&path.to_string()) {
            ast.members.extend(x.members.iter());
        }
    }

    /// Queues every constructor, method and property of the types that aren't generic.
    pub(super) fn declare_members(&mut self) {
        let syms: &'a Symbols = self.syms;
        for name in self.type_order.clone() {
            let Some(def) = syms.types.get(&name) else {
                continue;
            };
            if !def.generics.is_empty() {
                continue; // compiled per type, in milestone 2
            }
            let ty = Ty::Named(name.clone(), Vec::new());
            if matches!(def.kind, DefKind::Record | DefKind::Class) {
                let key = self.member_key(Member::Ctor(ty.clone()));
                self.func(key);
            }
            for m in self.type_asts[&name].members.clone() {
                let member = match &m.kind {
                    ItemKind::Function(f)
                        if f.generics.is_empty() && !f.is_async && f.body.is_some() =>
                    {
                        Member::Method(ty.clone(), f.name.name.clone())
                    }
                    ItemKind::Property(p) => Member::Prop(ty.clone(), p.name.name.clone()),
                    _ => continue,
                };
                let key = self.member_key(member);
                self.func(key);
            }
        }
    }

    /// The names a top-level `let` binds, in the order its pattern binds them, with their
    /// types: each is a global.
    pub(super) fn top_bindings(&self, p: &Pattern, t: &Ty) -> Vec<(String, Ty)> {
        let mut out = Vec::new();
        match &p.kind {
            // A lone name is always a binding, whatever its type.
            PatternKind::Name(id) => out.push((id.name.clone(), t.clone())),
            _ => self.pattern_bindings(p, t, &mut out),
        }
        out
    }

    fn pattern_bindings(&self, p: &Pattern, t: &Ty, out: &mut Vec<(String, Ty)>) {
        let sub = |ps: &[Pattern], tys: Vec<Ty>, out: &mut Vec<(String, Ty)>| {
            for (i, p) in ps.iter().enumerate() {
                let t = tys.get(i).cloned().unwrap_or(Ty::Unknown);
                self.pattern_bindings(p, &t, out);
            }
        };
        match &p.kind {
            PatternKind::Name(id) => {
                let unit = self.def_of(t).is_some_and(|d| {
                    d.kind == DefKind::Enum
                        && d.cases
                            .iter()
                            .any(|c| c.name == id.name && c.fields.is_none())
                });
                if !unit {
                    out.push((id.name.clone(), t.clone()));
                }
            }
            PatternKind::Tuple(ps) => {
                let tys = match t {
                    Ty::Tuple(ts) => ts.clone(),
                    _ => Vec::new(),
                };
                sub(ps, tys, out);
            }
            PatternKind::Case { path, args } => {
                let case = &path.segments.last().expect("a path has a segment").name;
                let tys = match self.def_of(t) {
                    Some(d) if d.kind == DefKind::Enum => d
                        .cases
                        .iter()
                        .find(|c| c.name == *case)
                        .and_then(|c| c.fields.as_ref())
                        .map(|fs| fs.iter().map(|f| f.ty.clone()).collect())
                        .unwrap_or_default(),
                    Some(d) => d.fields.iter().map(|f| f.ty.clone()).collect(),
                    None => Vec::new(),
                };
                sub(args.as_deref().unwrap_or_default(), tys, out);
            }
            PatternKind::Wild | PatternKind::Lit(_) => {}
        }
    }

    /// A written type, such as the `Point` in `let p: Point = ...`.
    pub(super) fn resolve(&self, t: &Type) -> Ty {
        Resolver {
            type_names: &self.type_names,
        }
        .resolve(t, &[], &mut Vec::new())
    }

    pub(super) fn member_key(&mut self, m: Member) -> FuncKey {
        if let Some(&id) = self.member_ids.get(&m) {
            return FuncKey::Member(id);
        }
        let id = self.members.len() as u32;
        self.members.push(m.clone());
        self.member_ids.insert(m, id);
        FuncKey::Member(id)
    }

    // ---------------------------------------------------------------------------- types

    /// The Wasm type of a value: `None` for `void` and `never`, or the type (perhaps inside
    /// this one, such as a record's field) that can't be compiled yet.
    pub(super) fn valtype_of(&mut self, t: &Ty) -> Result<Option<ValType>, Ty> {
        if let Ok(v) = scalar_valtype(t) {
            return Ok(v);
        }
        Ok(Some(ref_to(self.gc_type(t)?)))
    }

    /// The struct type of a record, class, enum (its base) or tuple.
    fn gc_type(&mut self, t: &Ty) -> Result<u32, Ty> {
        let syms: &'a Symbols = self.syms;
        match t {
            Ty::Named(n, args) if args.is_empty() => match syms.types.get(n) {
                Some(def) if matches!(def.kind, DefKind::Record | DefKind::Class) => {
                    let fields = def.fields.iter().map(|f| f.ty.clone()).collect();
                    let mutable = def.kind == DefKind::Class;
                    self.gc_define(
                        GcKey::Struct(t.clone()),
                        None,
                        true,
                        Vec::new(),
                        fields,
                        mutable,
                    )
                }
                Some(def) if def.kind == DefKind::Enum => self.gc_define(
                    GcKey::Base(t.clone()),
                    None,
                    false,
                    vec![TAG],
                    Vec::new(),
                    false,
                ),
                _ => Err(t.clone()),
            },
            Ty::Tuple(ts) => self.gc_define(
                GcKey::Tuple(ts.clone()),
                None,
                true,
                Vec::new(),
                ts.clone(),
                false,
            ),
            _ => Err(t.clone()),
        }
    }

    /// The struct type of an enum case with data.
    pub(super) fn case_type(&mut self, t: &Ty, k: usize) -> Result<u32, Ty> {
        let base = self.gc_type(t)?;
        let Ty::Named(n, _) = t else {
            return Err(t.clone());
        };
        let syms: &'a Symbols = self.syms;
        let fields = syms.types[n].cases[k]
            .fields
            .as_ref()
            .map(|fs| fs.iter().map(|f| f.ty.clone()).collect())
            .unwrap_or_default();
        self.gc_define(
            GcKey::Case(t.clone(), k),
            Some(base),
            true,
            vec![TAG],
            fields,
            false,
        )
    }

    /// Makes a struct type, or finds the one already made. Its index is taken before its
    /// fields are worked out, so a field can refer to the type itself.
    fn gc_define(
        &mut self,
        key: GcKey,
        supertype: Option<u32>,
        is_final: bool,
        prefix: Vec<FieldType>,
        field_tys: Vec<Ty>,
        mutable: bool,
    ) -> Result<u32, Ty> {
        if let Some(r) = self.gc_ids.get(&key) {
            return r.clone();
        }
        let idx = self.gc.len() as u32;
        self.gc.push(GcDef {
            fields: prefix.clone(),
            is_final,
            supertype,
        });
        self.gc_ids.insert(key.clone(), Ok(idx));
        let mut fields = prefix;
        for (i, ft) in field_tys.iter().enumerate() {
            let vt = match self.valtype_of(ft) {
                Ok(Some(vt)) => Ok(vt),
                Ok(None) => Err(Ty::Void),
                Err(inner) => Err(inner),
            };
            match vt {
                Ok(vt) => fields.push(FieldType {
                    element_type: StorageType::Val(vt),
                    mutable,
                }),
                Err(inner) => {
                    self.blame_field(&key, i, ft);
                    self.gc_ids.insert(key, Err(inner.clone()));
                    return Err(inner);
                }
            }
        }
        self.gc[idx as usize].fields = fields;
        Ok(idx)
    }

    /// Remembers that field `i` of a record, class or tuple is why it can't be compiled.
    fn blame_field(&mut self, key: &GcKey, i: usize, field_ty: &Ty) {
        let syms: &'a Symbols = self.syms;
        let span = self.blame.get(field_ty).copied().or_else(|| match key {
            GcKey::Case(Ty::Named(n, _), k) => {
                let case = &syms.types.get(n)?.cases.get(*k)?.name;
                let param = self
                    .case_params(&Ty::Named(n.clone(), Vec::new()), case)
                    .get(i)?;
                param.ty.as_ref().map(|t| t.span)
            }
            GcKey::Struct(Ty::Named(n, _)) => {
                let ast = self.type_asts.get(n)?;
                let ty = match ast.record_params {
                    Some(ps) => ps.get(i)?.ty.as_ref(),
                    None => ast
                        .members
                        .iter()
                        .filter_map(|m| match &m.kind {
                            ItemKind::Field(fd) => Some(&fd.ty),
                            _ => None,
                        })
                        .nth(i),
                };
                ty.map(|t| t.span)
            }
            _ => None,
        });
        let Some(span) = span else { return };
        match key {
            GcKey::Struct(t) => {
                self.blame.entry(t.clone()).or_insert(span);
            }
            GcKey::Tuple(ts) => {
                self.blame.entry(Ty::Tuple(ts.clone())).or_insert(span);
            }
            GcKey::Case(t, k) => {
                self.case_blame.entry((t.clone(), *k)).or_insert(span);
            }
            GcKey::Base(_) => {}
        }
    }

    /// The struct index of a type whose `valtype_of` already succeeded.
    pub(super) fn struct_index(&mut self, t: &Ty) -> u32 {
        self.gc_type(t).unwrap_or(0)
    }

    fn def_of(&self, t: &Ty) -> Option<&'a crate::check::symbols::TypeDef> {
        let syms: &'a Symbols = self.syms;
        match t {
            Ty::Named(n, _) => syms.types.get(n),
            _ => None,
        }
    }

    /// A record's or class's field: its position in the struct and its type.
    pub(super) fn field_of(&self, t: &Ty, name: &str) -> Option<(u32, Ty)> {
        let def = self.def_of(t)?;
        if !matches!(def.kind, DefKind::Record | DefKind::Class) {
            return None;
        }
        let i = def.fields.iter().position(|f| f.name == name)?;
        Some((i as u32, def.fields[i].ty.clone()))
    }

    pub(super) fn property_of(&self, t: &Ty, name: &str) -> Option<Ty> {
        let def = self.def_of(t)?;
        def.properties
            .iter()
            .find(|(p, _)| p == name)
            .map(|(_, t)| t.clone())
    }

    /// A method the type declares itself, or in an `extend` block.
    pub(super) fn method_sig(&self, t: &Ty, name: &str) -> Option<FnSig> {
        self.def_of(t)?
            .methods
            .iter()
            .find(|m| m.name == name)
            .cloned()
    }

    fn method_decl(&self, t: &Ty, name: &str) -> Option<(&'a Item, &'a FnDecl)> {
        let Ty::Named(n, _) = t else {
            return None;
        };
        self.type_asts.get(n)?.members.iter().find_map(|it| {
            let it: &'a Item = it;
            match &it.kind {
                ItemKind::Function(f) if f.name.name == name => Some((it, f)),
                _ => None,
            }
        })
    }

    /// Whether `name` comes from a default body in one of the type's interfaces.
    pub(super) fn interface_method(&self, t: &Ty, name: &str) -> bool {
        let Some(def) = self.def_of(t) else {
            return false;
        };
        def.implements.iter().any(|i| {
            self.def_of(i)
                .is_some_and(|d| d.methods.iter().any(|m| m.name == name))
        })
    }

    /// Whether the type chooses its own text with `public string ToString()`.
    pub(super) fn own_to_string(&self, t: &Ty) -> bool {
        self.method_sig(t, "ToString").is_some_and(|m| {
            !m.is_static && m.params.is_empty() && m.ret == Ty::Str && m.generics.is_empty()
        }) && self
            .method_decl(t, "ToString")
            .is_some_and(|(item, f)| item.public && f.body.is_some() && !f.is_async)
    }

    /// The written parameters of a record's or class's constructor, for defaults and names.
    fn ctor_params(&self, t: &Ty) -> &'a [Param] {
        let Ty::Named(n, _) = t else { return &[] };
        let Some(ast) = self.type_asts.get(n) else {
            return &[];
        };
        if let Some(ps) = ast.record_params {
            return ps;
        }
        ast.members
            .iter()
            .find_map(|it| {
                let it: &'a Item = it;
                match &it.kind {
                    ItemKind::Constructor(c) => Some(&c.params[..]),
                    _ => None,
                }
            })
            .unwrap_or(&[])
    }

    fn case_params(&self, t: &Ty, case: &str) -> &'a [Param] {
        let Ty::Named(n, _) = t else { return &[] };
        let Some(ast) = self.type_asts.get(n) else {
            return &[];
        };
        let cases: &'a [EnumCase] = ast.cases;
        cases
            .iter()
            .find(|c| c.name.name == case)
            .and_then(|c| c.params.as_deref())
            .unwrap_or(&[])
    }

    // ---------------------------------------------------------------------------- members

    pub(super) fn member_body(&mut self, id: u32) {
        let body = match self.members[id as usize].clone() {
            Member::Method(t, name) => self.method_body(&t, &name),
            Member::Prop(t, name) => self.prop_body(&t, &name),
            Member::Ctor(t) => self.ctor_body(&t),
            Member::Eq(t) => self.eq_body(&t),
            Member::Str(t) => self.str_body(&t),
        };
        if let Some(b) = body {
            self.bodies.insert(FuncKey::Member(id), b);
        }
    }

    fn method_body(&mut self, t: &Ty, name: &str) -> Option<Body> {
        let (item, decl) = self.method_decl(t, name)?;
        let sig = self.method_sig(t, name)?;
        let params: Vec<Ty> = sig.params.iter().map(|p| p.ty.clone()).collect();
        let mut g = FnGen::new(self, sig.ret.clone(), false);
        g.owner = Some(t.clone());
        let mut first = Vec::new();
        if !item.is_static {
            first.push(g.param_vt(t, decl.name.span).ok()?);
            g.this = Some(0);
        }
        let s = g.function(decl, &params, &sig.ret, first).ok()?;
        Some(g.finish(s, format!("{t}.{name}")))
    }

    fn prop_body(&mut self, t: &Ty, name: &str) -> Option<Body> {
        let ty = self.property_of(t, name)?;
        let Ty::Named(n, _) = t else { return None };
        let (item, decl) = self.type_asts.get(n)?.members.iter().find_map(|it| {
            let it: &'a Item = it;
            match &it.kind {
                ItemKind::Property(p) if p.name.name == name => Some((it, p)),
                _ => None,
            }
        })?;
        let mut g = FnGen::new(self, ty.clone(), false);
        if item.is_static {
            g.m.unsupported("static properties", 2, decl.name.span);
            return None;
        }
        g.owner = Some(t.clone());
        let this = g.param_vt(t, decl.name.span).ok()?;
        g.this = Some(0);
        g.nparams = 1;
        let results = g.valtype(&ty, decl.ty.span).ok()?.into_iter().collect();
        g.expr_as(&decl.body, &ty).ok()?;
        g.emit(I::End);
        Some(g.finish((vec![this], results), format!("{t}.{name}")))
    }

    fn ctor_body(&mut self, t: &Ty) -> Option<Body> {
        let def = self.def_of(t)?;
        let params: Vec<Ty> = def.ctor.iter().flatten().map(|p| p.ty.clone()).collect();
        let written = self.ctor_params(t);
        let members = match t {
            Ty::Named(n, _) => self.type_asts.get(n)?.members.clone(),
            _ => return None,
        };
        let mut g = FnGen::new(self, Ty::Void, false);
        g.owner = Some(t.clone());
        let vt = g.param_vt(t, def.span).ok()?;
        let s = g.m.struct_index(t);
        let mut param_types = Vec::new();
        for (p, pt) in written.iter().zip(&params) {
            let span = p.ty.as_ref().map_or(p.span, |t| t.span);
            param_types.push(g.param_vt(pt, span).ok()?);
        }
        g.nparams = param_types.len() as u32;
        if def.kind == DefKind::Record {
            if def.fields.len() != params.len() {
                g.m.unsupported("fields declared inside a record", 2, def.span);
                return None;
            }
            for i in 0..params.len() {
                g.emit(I::LocalGet(i as u32));
            }
            g.emit(I::StructNew(s));
        } else {
            // A class: every field starts at its default, then field initialisers run in
            // order, then the constructor's body.
            let this = g.new_local(vt);
            g.this = Some(this);
            g.returns_this = true;
            g.emit(I::StructNewDefault(s));
            g.emit(I::LocalSet(this));
            for m in &members {
                let ItemKind::Field(fd) = &m.kind else {
                    continue;
                };
                let Some(init) = &fd.init else { continue };
                let (field, fty) = g.m.field_of(t, &fd.name.name)?;
                g.emit(I::LocalGet(this));
                g.expr_as(init, &fty).ok()?;
                g.emit(I::StructSet {
                    struct_type_index: s,
                    field_index: field,
                });
            }
            let ctor = members.iter().find_map(|m| match &m.kind {
                ItemKind::Constructor(c) => Some(c),
                _ => None,
            });
            if let Some(ctor) = ctor {
                for (i, (p, pt)) in ctor.params.iter().zip(&params).enumerate() {
                    g.bind(&p.name.name, i as u32, pt.clone());
                }
                g.block(&ctor.body, &Ty::Void).ok()?;
            }
            g.emit(I::LocalGet(this));
        }
        g.emit(I::End);
        Some(g.finish((param_types, vec![vt]), format!("{t}")))
    }

    /// `(a, b) -> bool`: equal by value (decision 0015).
    fn eq_body(&mut self, t: &Ty) -> Option<Body> {
        let mut g = FnGen::new(self, Ty::Bool, false);
        let vt = g.vt(t)?;
        g.nparams = 2;
        let span = Span::new(0, 0);
        match t {
            Ty::Tuple(ts) => {
                let s = g.m.struct_index(t);
                for (i, ft) in ts.iter().enumerate() {
                    g.fields_equal(0, 1, s, i as u32, ft).ok()?;
                }
                g.emit(I::I32Const(1));
            }
            Ty::Named(..) => {
                let def = g.m.def_of(t)?;
                match def.kind {
                    DefKind::Class => {
                        g.emit(I::LocalGet(0));
                        g.emit(I::LocalGet(1));
                        g.emit(I::RefEq);
                    }
                    DefKind::Record => {
                        let s = g.m.struct_index(t);
                        for (i, f) in def.fields.iter().enumerate() {
                            g.fields_equal(0, 1, s, i as u32, &f.ty).ok()?;
                        }
                        g.emit(I::I32Const(1));
                    }
                    DefKind::Enum => {
                        let base = g.m.struct_index(t);
                        let tag = g.new_local(ValType::I32);
                        g.emit(I::LocalGet(0));
                        g.emit(I::StructGet {
                            struct_type_index: base,
                            field_index: 0,
                        });
                        g.emit(I::LocalTee(tag));
                        g.emit(I::LocalGet(1));
                        g.emit(I::StructGet {
                            struct_type_index: base,
                            field_index: 0,
                        });
                        g.emit(I::I32Ne);
                        g.return_false_if();
                        for (k, case) in def.cases.iter().enumerate() {
                            let Some(fields) = &case.fields else { continue };
                            if fields.is_empty() {
                                continue;
                            }
                            let cs = g.case_struct(t, k, def.span).ok()?;
                            g.emit(I::LocalGet(tag));
                            g.emit(I::I32Const(k as i32));
                            g.emit(I::I32Eq);
                            g.emit(I::If(BlockType::Empty));
                            let a = g.cast_local(0, cs);
                            let b = g.cast_local(1, cs);
                            for (i, f) in fields.iter().enumerate() {
                                g.fields_equal(a, b, cs, i as u32 + 1, &f.ty).ok()?;
                            }
                            g.emit(I::End);
                        }
                        g.emit(I::I32Const(1));
                    }
                    DefKind::Interface => {
                        g.m.unsupported("interface values", 2, span);
                        return None;
                    }
                }
            }
            _ => return None,
        }
        g.emit(I::End);
        Some(g.finish((vec![vt, vt], vec![ValType::I32]), format!("cairn.eq.{t}")))
    }

    /// `(value) -> string`: the code that would make the value (decision 0015).
    fn str_body(&mut self, t: &Ty) -> Option<Body> {
        let mut g = FnGen::new(self, Ty::Str, false);
        let vt = g.vt(t)?;
        g.nparams = 1;
        match t {
            Ty::Tuple(ts) => {
                let s = g.m.struct_index(t);
                g.string_const("(");
                let fields: Vec<(Option<&str>, Ty)> =
                    ts.iter().map(|t| (None, t.clone())).collect();
                g.fields_text(0, s, 0, &fields).ok()?;
                g.append(")");
            }
            Ty::Named(n, _) => {
                let def = g.m.def_of(t)?;
                match def.kind {
                    DefKind::Class | DefKind::Interface => g.string_const(n),
                    DefKind::Record => {
                        let s = g.m.struct_index(t);
                        g.string_const(&format!("{n}("));
                        let fields: Vec<(Option<&str>, Ty)> = def
                            .fields
                            .iter()
                            .map(|f| (Some(f.name.as_str()), f.ty.clone()))
                            .collect();
                        g.fields_text(0, s, 0, &fields).ok()?;
                        g.append(")");
                    }
                    DefKind::Enum => {
                        let base = g.m.struct_index(t);
                        let tag = g.new_local(ValType::I32);
                        g.emit(I::LocalGet(0));
                        g.emit(I::StructGet {
                            struct_type_index: base,
                            field_index: 0,
                        });
                        g.emit(I::LocalSet(tag));
                        g.emit(I::Block(BlockType::Result(ValType::EXTERNREF)));
                        for (k, case) in def.cases.iter().enumerate() {
                            g.emit(I::LocalGet(tag));
                            g.emit(I::I32Const(k as i32));
                            g.emit(I::I32Eq);
                            g.emit(I::If(BlockType::Empty));
                            match &case.fields {
                                None => g.string_const(&case.name),
                                Some(fields) => {
                                    let cs = g.case_struct(t, k, def.span).ok()?;
                                    let c = g.cast_local(0, cs);
                                    g.string_const(&format!("{}(", case.name));
                                    let fields: Vec<(Option<&str>, Ty)> = fields
                                        .iter()
                                        .map(|f| (Some(f.name.as_str()), f.ty.clone()))
                                        .collect();
                                    g.fields_text(c, cs, 1, &fields).ok()?;
                                    g.append(")");
                                }
                            }
                            g.emit(I::Br(1));
                            g.emit(I::End);
                        }
                        g.emit(I::Unreachable);
                        g.emit(I::End);
                    }
                }
            }
            _ => return None,
        }
        g.emit(I::End);
        Some(g.finish(
            (vec![vt], vec![ValType::EXTERNREF]),
            format!("cairn.str.{t}"),
        ))
    }
}

// ------------------------------------------------------------------------------ expressions

impl FnGen<'_, '_> {
    /// The Wasm type of a parameter; `void` parameters are reported.
    pub(super) fn param_vt(&mut self, t: &Ty, span: Span) -> R<ValType> {
        match self.valtype(t, span)? {
            Some(vt) => Ok(vt),
            None => self.unsupported("a `void` parameter", 2, span),
        }
    }

    /// The struct type of case `k` of enum `t`, or an error at the field that stops it.
    fn case_struct(&mut self, t: &Ty, k: usize, span: Span) -> R<u32> {
        match self.m.case_type(t, k) {
            Ok(cs) => Ok(cs),
            Err(inner) => {
                let (what, phase) = type_feature(&inner);
                let span = self
                    .m
                    .case_blame
                    .get(&(t.clone(), k))
                    .copied()
                    .unwrap_or(span);
                self.unsupported(&what, phase, span)
            }
        }
    }

    /// A property of the type whose method this is, used by its name alone.
    pub(super) fn own_property(&self, name: &str) -> Option<(Ty, Ty)> {
        self.this?;
        let owner = self.owner.as_ref()?;
        self.m.property_of(owner, name).map(|t| (owner.clone(), t))
    }

    pub(super) fn field_get(&mut self, owner: &Ty, field: u32) {
        let s = self.m.struct_index(owner);
        self.emit(I::StructGet {
            struct_type_index: s,
            field_index: field,
        });
    }

    fn depth(&self, label: usize) -> u32 {
        (self.labels.len() - 1 - label) as u32
    }

    /// `base.name` when it's a field, a property or a case without data. `None` when it's
    /// none of those.
    pub(super) fn member_value(&mut self, base: &Expr, name: &Ident, span: Span) -> R<Option<Ty>> {
        let bt = self.ty(base);
        if let Ty::TypeName(tn) = &bt {
            let Some(def) = self.m.syms.types.get(tn) else {
                return Ok(None);
            };
            let Some(k) = def.cases.iter().position(|c| c.name == name.name) else {
                return Ok(None);
            };
            if !def.generics.is_empty() {
                return self.unsupported("generic types", 2, span);
            }
            if def.cases[k].fields.is_some() {
                return self.unsupported("functions used as values", 2, span);
            }
            let owner = Ty::Named(tn.clone(), Vec::new());
            return self.case_value(&owner, k, None, span).map(Some);
        }
        if let Some((field, ty)) = self.m.field_of(&bt, &name.name) {
            if self.expr_as(base, &bt)? == Ty::Never {
                return Ok(Some(Ty::Never));
            }
            self.field_get(&bt, field);
            return Ok(Some(ty));
        }
        if let Some(ty) = self.m.property_of(&bt, &name.name) {
            if self.expr_as(base, &bt)? == Ty::Never {
                return Ok(Some(Ty::Never));
            }
            let key = self.m.member_key(Member::Prop(bt, name.name.clone()));
            self.call(key);
            return Ok(Some(ty));
        }
        Ok(None)
    }

    /// Calls a method of `owner`. For an instance method, the object is already on the stack.
    pub(super) fn method_call(
        &mut self,
        owner: &Ty,
        name: &str,
        args: &[Arg],
        span: Span,
    ) -> R<Ty> {
        let Some(sig) = self.m.method_sig(owner, name) else {
            return Err(());
        };
        let Some((_, decl)) = self.m.method_decl(owner, name) else {
            return self.unsupported("methods from an interface's default bodies", 2, span);
        };
        if !sig.generics.is_empty() {
            return self.unsupported("generic methods", 2, span);
        }
        if decl.is_async {
            return self.unsupported("async methods", 4, span);
        }
        if decl.body.is_none() {
            return self.unsupported("methods without a body", 2, span);
        }
        self.valtype(owner, span)?;
        let params: Vec<Ty> = sig.params.iter().map(|p| p.ty.clone()).collect();
        if !self.call_args(&decl.params, &params, args)? {
            return Ok(Ty::Never);
        }
        let key = self
            .m
            .member_key(Member::Method(owner.clone(), name.to_string()));
        self.call(key);
        Ok(sig.ret.clone())
    }

    /// `Point(1, 2)`, `Counter()`.
    pub(super) fn construct(&mut self, t: &Ty, args: &[Arg], span: Span) -> R<Ty> {
        self.valtype(t, span)?;
        let Some(def) = self.m.def_of(t) else {
            return Err(());
        };
        let params: Vec<Ty> = def.ctor.iter().flatten().map(|p| p.ty.clone()).collect();
        let written = self.m.ctor_params(t);
        if !self.call_args(written, &params, args)? {
            return Ok(Ty::Never);
        }
        let key = self.m.member_key(Member::Ctor(t.clone()));
        self.call(key);
        Ok(t.clone())
    }

    /// `Shape.Circle(1.0)` (with `args`) or `Shape.Empty`.
    pub(super) fn case_value(
        &mut self,
        t: &Ty,
        k: usize,
        args: Option<&[Arg]>,
        span: Span,
    ) -> R<Ty> {
        self.valtype(t, span)?;
        let Some(def) = self.m.def_of(t) else {
            return Err(());
        };
        let case = &def.cases[k];
        match &case.fields {
            None => {
                let base = self.m.struct_index(t);
                self.emit(I::I32Const(k as i32));
                self.emit(I::StructNew(base));
            }
            Some(fields) => {
                let cs = self.case_struct(t, k, span)?;
                let params: Vec<Ty> = fields.iter().map(|f| f.ty.clone()).collect();
                let written = self.m.case_params(t, &case.name);
                self.emit(I::I32Const(k as i32));
                if !self.call_args(written, &params, args.unwrap_or_default())? {
                    return Ok(Ty::Never);
                }
                self.emit(I::StructNew(cs));
            }
        }
        Ok(t.clone())
    }

    /// `(a, b)` as a value.
    pub(super) fn tuple(&mut self, items: &[Expr], t: &Ty, span: Span) -> R<Ty> {
        let Ty::Tuple(ts) = t else {
            return self.unsupported("this tuple", 2, span);
        };
        self.valtype(t, span)?;
        let s = self.m.struct_index(t);
        for (e, et) in items.iter().zip(ts) {
            if self.expr_as(e, et)? == Ty::Never {
                return Ok(Ty::Never);
            }
        }
        self.emit(I::StructNew(s));
        Ok(t.clone())
    }

    /// `p with { X = 5 }`: a copy with some fields changed. The new values are computed in
    /// the order they're written.
    pub(super) fn with(&mut self, base: &Expr, fields: &[(Ident, Expr)], span: Span) -> R<Ty> {
        let t = self.ty(base);
        let Some(vt) = self.valtype(&t, base.span)? else {
            return Err(());
        };
        let Some(def) = self.m.def_of(&t).filter(|d| d.kind == DefKind::Record) else {
            return self.unsupported("`with` on this type", 2, span);
        };
        if self.expr_as(base, &t)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let b = self.new_local(vt);
        self.emit(I::LocalSet(b));
        let s = self.m.struct_index(&t);
        let mut changed: HashMap<u32, u32> = HashMap::new();
        for (name, value) in fields {
            let Some((field, fty)) = self.m.field_of(&t, &name.name) else {
                return Err(());
            };
            let Some(fvt) = self.valtype(&fty, value.span)? else {
                return Err(());
            };
            if self.expr_as(value, &fty)? == Ty::Never {
                return Ok(Ty::Never);
            }
            let tmp = self.new_local(fvt);
            self.emit(I::LocalSet(tmp));
            changed.insert(field, tmp);
        }
        for i in 0..def.fields.len() as u32 {
            match changed.get(&i) {
                Some(&tmp) => self.emit(I::LocalGet(tmp)),
                None => {
                    self.emit(I::LocalGet(b));
                    self.emit(I::StructGet {
                        struct_type_index: s,
                        field_index: i,
                    });
                }
            }
        }
        self.emit(I::StructNew(s));
        Ok(t)
    }

    /// `==` on two values of type `t` on the stack, leaving a `bool`.
    pub(super) fn equal(&mut self, t: &Ty, span: Span) -> R {
        match t {
            Ty::Bool | Ty::Byte | Ty::Int => self.emit(I::I32Eq),
            Ty::Long => self.emit(I::I64Eq),
            Ty::Float => self.emit(I::F32Eq),
            Ty::Double => self.emit(I::F64Eq),
            Ty::Str => self.import(Import::Equals),
            Ty::Named(..) if self.m.def_of(t).is_some_and(|d| d.kind == DefKind::Class) => {
                self.emit(I::RefEq)
            }
            Ty::Named(..) | Ty::Tuple(_) => {
                self.valtype(t, span)?;
                let key = self.m.member_key(Member::Eq(t.clone()));
                self.call(key);
            }
            _ => return self.unsupported(&format!("comparing `{t}` values"), 2, span),
        }
        Ok(())
    }

    /// In an equality function: return `false` if field `field` of the structs in locals `a`
    /// and `b` differs.
    fn fields_equal(&mut self, a: u32, b: u32, s: u32, field: u32, ft: &Ty) -> R {
        for obj in [a, b] {
            self.emit(I::LocalGet(obj));
            self.emit(I::StructGet {
                struct_type_index: s,
                field_index: field,
            });
        }
        self.equal(ft, Span::new(0, 0))?;
        self.emit(I::I32Eqz);
        self.return_false_if();
        Ok(())
    }

    fn return_false_if(&mut self) {
        self.emit(I::If(BlockType::Empty));
        self.emit(I::I32Const(0));
        self.emit(I::Return);
        self.emit(I::End);
    }

    /// Casts the object in local `from` to struct type `s`, into a new local.
    fn cast_local(&mut self, from: u32, s: u32) -> u32 {
        self.emit(I::LocalGet(from));
        self.emit(I::RefCastNullable(HeapType::Concrete(s)));
        let l = self.new_local(ref_to(s));
        self.emit(I::LocalSet(l));
        l
    }

    /// Adds `text` to the string on the stack.
    fn append(&mut self, text: &str) {
        self.string_const(text);
        self.import(Import::Concat);
    }

    /// Adds `X: 1, Y: 2` (or `1, 2` without names) to the string on the stack, for the
    /// fields of the struct in local `obj` from position `first` on.
    fn fields_text(&mut self, obj: u32, s: u32, first: u32, fields: &[(Option<&str>, Ty)]) -> R {
        for (i, (name, ft)) in fields.iter().enumerate() {
            let sep = if i > 0 { ", " } else { "" };
            match name {
                Some(n) => self.append(&format!("{sep}{n}: ")),
                None if i > 0 => self.append(sep),
                None => {}
            }
            self.emit(I::LocalGet(obj));
            self.emit(I::StructGet {
                struct_type_index: s,
                field_index: first + i as u32,
            });
            self.stringify_inside(ft)?;
            self.import(Import::Concat);
        }
        Ok(())
    }

    /// The text of a value inside another one: strings are quoted.
    fn stringify_inside(&mut self, t: &Ty) -> R {
        match t {
            Ty::Str => {
                self.import(Import::Quote);
                Ok(())
            }
            _ => self.stringify(t, Span::new(0, 0)),
        }
    }

    // ---------------------------------------------------------------------------- patterns

    /// `x is Circle(r)`. The names it binds go to `is_binds`, which decides where they're in
    /// scope.
    pub(super) fn is_expr(&mut self, expr: &Expr, pat: &Pattern) -> R<Ty> {
        let t = self.ty(expr);
        let Some(vt) = self.valtype(&t, expr.span)? else {
            return self.unsupported("matching on a `void` value", 2, expr.span);
        };
        if self.expr_as(expr, &t)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let v = self.new_local(vt);
        self.emit(I::LocalSet(v));
        self.emit(I::Block(BlockType::Result(ValType::I32)));
        self.labels.push(Label::Plain);
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Plain);
        let fail = self.labels.len() - 1;
        let mut binds = Vec::new();
        self.pattern(pat, v, &t, Some(fail), &mut binds)?;
        self.emit(I::I32Const(1));
        self.emit(I::Br(1));
        self.labels.pop();
        self.emit(I::End);
        self.emit(I::I32Const(0));
        self.labels.pop();
        self.emit(I::End);
        self.is_binds.extend(binds);
        Ok(Ty::Bool)
    }

    /// `let (a, b) = pair;`, `let Point(x, y) = p;`: a pattern that can't fail.
    pub(super) fn let_pattern(&mut self, pat: &Pattern, init: Option<&Expr>, top: bool) -> R<bool> {
        let Some(e) = init else {
            return self.unsupported("a `let` without a value", 2, pat.span);
        };
        let t = self.ty(e);
        let Some(vt) = self.valtype(&t, e.span)? else {
            return self.unsupported("destructuring a `void` value", 2, e.span);
        };
        if self.expr_as(e, &t)? == Ty::Never {
            return Ok(false);
        }
        let v = self.new_local(vt);
        self.emit(I::LocalSet(v));
        let mut binds = Vec::new();
        self.pattern(pat, v, &t, None, &mut binds)?;
        for (name, l, bt) in binds {
            if top {
                let gi = self.top_global(&name);
                let gv = self.m.global(super::GlobalKey::User(gi));
                self.emit(I::LocalGet(l));
                self.emit(I::GlobalSet(gv));
            } else {
                self.bind(&name, l, bt);
            }
        }
        Ok(true)
    }

    /// `match`: each arm is a block that its pattern's tests and its guard leave early when
    /// they fail, falling through to the next arm.
    pub(super) fn match_expr(
        &mut self,
        scrutinee: &Expr,
        arms: &[MatchArm],
        t: &Ty,
        span: Span,
    ) -> R<Ty> {
        // `match (a, b)` matches each part on its own, without making a tuple.
        let parts: Vec<&Expr> = match &scrutinee.kind {
            ExprKind::Tuple(es) => es.iter().collect(),
            _ => vec![scrutinee],
        };
        let tuple = matches!(scrutinee.kind, ExprKind::Tuple(_));
        let mut cols = Vec::new();
        for p in &parts {
            let pt = self.ty(p);
            let Some(vt) = self.valtype(&pt, p.span)? else {
                return self.unsupported("matching on a `void` value", 2, p.span);
            };
            if self.expr_as(p, &pt)? == Ty::Never {
                return Ok(Ty::Never);
            }
            let tmp = self.new_local(vt);
            self.emit(I::LocalSet(tmp));
            cols.push((tmp, pt));
        }

        let bt = self.block_type(t, span)?;
        self.emit(I::Block(bt));
        self.labels.push(Label::Plain);
        let done = self.labels.len() - 1;
        for arm in arms {
            // `pair => ...` after `match (a, b)` binds the whole tuple, so it's made here.
            let mut whole = None;
            let pats: Vec<&Pattern> = match (&arm.pat.kind, tuple) {
                (PatternKind::Tuple(ps), true) if ps.len() == cols.len() => ps.iter().collect(),
                (PatternKind::Wild, true) => Vec::new(),
                (PatternKind::Name(id), true) => {
                    whole = Some(id.name.clone());
                    Vec::new()
                }
                (_, false) => vec![&arm.pat],
                _ => return self.unsupported("this pattern", 2, arm.pat.span),
            };
            self.emit(I::Block(BlockType::Empty));
            self.labels.push(Label::Plain);
            let next = self.labels.len() - 1;
            self.scopes.push(HashMap::new());
            let r = (|| -> R<bool> {
                let mut binds = Vec::new();
                let mut tests = 0;
                for (p, (col, ct)) in pats.iter().zip(&cols) {
                    tests += self.pattern(p, *col, ct, Some(next), &mut binds)?;
                }
                self.bind_all(binds);
                if let Some(name) = &whole {
                    let tt = Ty::Tuple(cols.iter().map(|(_, t)| t.clone()).collect());
                    let Some(vt) = self.valtype(&tt, arm.pat.span)? else {
                        return Err(());
                    };
                    let s = self.m.struct_index(&tt);
                    for (col, _) in &cols {
                        self.emit(I::LocalGet(*col));
                    }
                    self.emit(I::StructNew(s));
                    let l = self.new_local(vt);
                    self.emit(I::LocalSet(l));
                    self.bind(name, l, tt);
                }
                if let Some(g) = &arm.guard {
                    let mark = self.is_binds.len();
                    self.expr_as(g, &Ty::Bool)?;
                    let bound = self.is_binds.split_off(mark);
                    self.bind_all(bound);
                    self.emit(I::I32Eqz);
                    let d = self.depth(next);
                    self.emit(I::BrIf(d));
                }
                if self.expr_as(&arm.body, t)? != Ty::Never {
                    let d = self.depth(done);
                    self.emit(I::Br(d));
                }
                Ok(tests > 0 || arm.guard.is_some())
            })();
            self.scopes.pop();
            let can_fail = r?;
            self.labels.pop();
            self.emit(I::End);
            if !can_fail {
                break; // later arms can't be reached
            }
        }
        // The checker proved the arms cover every value.
        self.emit(I::Unreachable);
        self.labels.pop();
        self.emit(I::End);
        Ok(t.clone())
    }

    /// Tests the value in local `v` against `p`, branching to the label `fail` (an index into
    /// `labels`) when it doesn't match, and collects the names it binds. Returns how many
    /// tests it made; with no `fail` label the pattern must not need any.
    pub(super) fn pattern(
        &mut self,
        p: &Pattern,
        v: u32,
        t: &Ty,
        fail: Option<usize>,
        binds: &mut Vec<(String, u32, Ty)>,
    ) -> R<usize> {
        match &p.kind {
            PatternKind::Wild => Ok(0),
            PatternKind::Name(id) => {
                if let Some(k) = self.unit_case(t, &id.name) {
                    return self.tag_test(v, t, k, fail, p.span);
                }
                binds.push((id.name.clone(), v, t.clone()));
                Ok(0)
            }
            PatternKind::Lit(lit) => {
                let Some(fail) = fail else {
                    return self.unsupported("a pattern that can fail here", 2, p.span);
                };
                self.emit(I::LocalGet(v));
                self.lit_pattern(lit, t, p.span)?;
                self.emit(I::I32Eqz);
                let d = self.depth(fail);
                self.emit(I::BrIf(d));
                Ok(1)
            }
            PatternKind::Tuple(ps) => {
                let Ty::Tuple(ts) = t else {
                    return self.unsupported("this pattern", 2, p.span);
                };
                let s = self.m.struct_index(t);
                self.sub_patterns(ps, ts, v, s, 0, fail, binds)
            }
            PatternKind::Case { path, args } => {
                let case = &path.segments.last().expect("a path has a segment").name;
                let Some(def) = self.m.def_of(t) else {
                    let (what, phase) = type_feature(t);
                    return self.unsupported(&what, phase, p.span);
                };
                let args = args.as_deref().unwrap_or_default();
                match def.kind {
                    DefKind::Enum => {
                        let Some(k) = def.cases.iter().position(|c| c.name == *case) else {
                            return Err(());
                        };
                        let mut tests = self.tag_test(v, t, k, fail, p.span)?;
                        let fields: Vec<Ty> = def.cases[k]
                            .fields
                            .iter()
                            .flatten()
                            .map(|f| f.ty.clone())
                            .collect();
                        if args.iter().any(|a| !matches!(a.kind, PatternKind::Wild)) {
                            let cs = self.case_struct(t, k, p.span)?;
                            let c = self.cast_local(v, cs);
                            tests += self.sub_patterns(args, &fields, c, cs, 1, fail, binds)?;
                        }
                        Ok(tests)
                    }
                    DefKind::Record => {
                        let fields: Vec<Ty> = def.fields.iter().map(|f| f.ty.clone()).collect();
                        let s = self.m.struct_index(t);
                        self.sub_patterns(args, &fields, v, s, 0, fail, binds)
                    }
                    _ => self.unsupported("this pattern", 2, p.span),
                }
            }
        }
    }

    /// The patterns for the fields of the struct in local `obj`, from field `first` on.
    #[allow(clippy::too_many_arguments)]
    fn sub_patterns(
        &mut self,
        ps: &[Pattern],
        tys: &[Ty],
        obj: u32,
        s: u32,
        first: u32,
        fail: Option<usize>,
        binds: &mut Vec<(String, u32, Ty)>,
    ) -> R<usize> {
        let mut tests = 0;
        for (i, (p, ft)) in ps.iter().zip(tys).enumerate() {
            if matches!(p.kind, PatternKind::Wild) {
                continue;
            }
            let Some(vt) = self.valtype(ft, p.span)? else {
                return self.unsupported("matching on a `void` value", 2, p.span);
            };
            self.emit(I::LocalGet(obj));
            self.emit(I::StructGet {
                struct_type_index: s,
                field_index: first + i as u32,
            });
            let l = self.new_local(vt);
            self.emit(I::LocalSet(l));
            tests += self.pattern(p, l, ft, fail, binds)?;
        }
        Ok(tests)
    }

    /// The position of `name` if it's a case without data of the enum `t`.
    pub(super) fn unit_case(&self, t: &Ty, name: &str) -> Option<usize> {
        let def = self.m.def_of(t).filter(|d| d.kind == DefKind::Enum)?;
        def.cases
            .iter()
            .position(|c| c.name == name && c.fields.is_none())
    }

    /// Branches to `fail` unless the enum value in local `v` is case `k`. An enum with one
    /// case needs no test.
    fn tag_test(&mut self, v: u32, t: &Ty, k: usize, fail: Option<usize>, span: Span) -> R<usize> {
        if self.m.def_of(t).is_some_and(|d| d.cases.len() == 1) {
            return Ok(0);
        }
        let Some(fail) = fail else {
            return self.unsupported("a pattern that can fail here", 2, span);
        };
        let base = self.m.struct_index(t);
        self.emit(I::LocalGet(v));
        self.emit(I::StructGet {
            struct_type_index: base,
            field_index: 0,
        });
        self.emit(I::I32Const(k as i32));
        self.emit(I::I32Ne);
        let d = self.depth(fail);
        self.emit(I::BrIf(d));
        Ok(1)
    }
}
