//! Lambdas and functions used as values (decision 0019).
//!
//! A function value is a GC struct whose first field is a function reference; a lambda's
//! struct is a subtype that adds what the lambda captured (spec chapter 7). Calling one
//! passes the struct itself as the first argument, and the lambda's code casts it back to
//! read its captures.
//!
//! A captured `let`, parameter or loop variable is copied into the struct: it can't change.
//! A `var` that a lambda mentions lives in a box (a one-field struct) from the moment it's
//! declared, and both the function and the lambda go through the box, so each sees the
//! other's assignments.

use super::objects::{is_concrete, ref_to, GcDef, GcKey, Member};
use super::{Body, FnGen, FuncKey, Gen, Var, R};
use crate::check::tool;
use crate::check::ty::Ty;
use crate::diag::Span;
use crate::syntax::ast::*;
use crate::syntax::walk;
use std::collections::{HashMap, HashSet};
use wasm_encoder::{FieldType, HeapType, Instruction as I, RefType, StorageType, ValType};

fn field(vt: ValType, mutable: bool) -> FieldType {
    FieldType {
        element_type: StorageType::Val(vt),
        mutable,
    }
}

impl Gen<'_> {
    /// The struct every value of the function type `fty` starts with, and the Wasm type of
    /// the function it points at (always the next index).
    ///
    /// A function that gives a `Task<T>` has a second way in, in the struct's second field
    /// and of the type at the index after that: the same parameters, giving the `T`. It runs
    /// the function on the caller's stack, and is what `await f(x)` calls (decision 0047: a
    /// call awaited where it is made is a plain call). The first starts a task, which costs
    /// a stack of its own, and the engine leaves some of each stack in its old generation
    /// until a full collection: a server called its handler that way for every request.
    pub(super) fn closure_type(&mut self, fty: &Ty) -> Result<u32, Ty> {
        let Ty::Func(ps, r, _) = fty else {
            return Err(fty.clone());
        };
        let key = GcKey::Closure(fty.clone());
        if let Some(found) = self.gc_ids.get(&key) {
            return found.clone();
        }
        let base = self.gc.len() as u32;
        let produces = match &**r {
            Ty::Task(inner) => Some((**inner).clone()),
            _ => None,
        };
        let code = Some((Vec::new(), Vec::new()));
        let defs = match produces {
            Some(_) => vec![None, code.clone(), code],
            None => vec![None, code],
        };
        for func in defs {
            self.gc.push(GcDef {
                fields: Vec::new(),
                is_final: func.is_some(),
                supertype: None,
                func,
                array: false,
            });
        }
        self.gc_ids.insert(key.clone(), Ok(base));
        let mut params = vec![ref_to(base)];
        let mut results = Vec::new();
        let mut problem = None;
        for p in ps {
            match self.valtype_of(p) {
                Ok(Some(vt)) => params.push(vt),
                Ok(None) => problem = Some(Ty::Void),
                Err(inner) => problem = Some(inner),
            }
        }
        match self.valtype_of(r) {
            Ok(vt) => results.extend(vt),
            Err(inner) => problem = Some(inner),
        }
        let mut plain = Vec::new();
        if let Some(p) = &produces {
            match self.valtype_of(p) {
                Ok(vt) => plain.extend(vt),
                Err(inner) => problem = Some(inner),
            }
        }
        if let Some(inner) = problem {
            self.gc_ids.insert(key, Err(inner.clone()));
            return Err(inner);
        }
        let sig = ValType::Ref(RefType {
            nullable: true,
            heap_type: HeapType::Concrete(base + 1),
        });
        self.gc[base as usize].fields = vec![field(sig, false)];
        if produces.is_some() {
            let sig = ValType::Ref(RefType {
                nullable: true,
                heap_type: HeapType::Concrete(base + 2),
            });
            self.gc[base as usize].fields.push(field(sig, false));
            self.gc[base as usize + 2].func = Some((params.clone(), plain));
        }
        self.gc[base as usize + 1].func = Some((params, results));
        Ok(base)
    }

    /// Whether the function values of the type whose struct is `base` have the second way
    /// in: those that give a task do.
    pub(super) fn has_plain(&self, base: u32) -> bool {
        self.gc[base as usize].fields.len() == 2
    }

    /// The box a captured `var` of type `t` lives in.
    pub(super) fn box_type(&mut self, t: &Ty) -> Result<u32, Ty> {
        let key = GcKey::BoxOf(t.clone());
        if let Some(found) = self.gc_ids.get(&key) {
            return found.clone();
        }
        let vt = match self.valtype_of(t) {
            Ok(Some(vt)) => vt,
            Ok(None) => return Err(Ty::Void),
            Err(inner) => return Err(inner),
        };
        let idx = self.gc.len() as u32;
        self.gc.push(GcDef {
            fields: vec![field(vt, true)],
            is_final: true,
            supertype: None,
            func: None,
            array: false,
        });
        self.gc_ids.insert(key, Ok(idx));
        Ok(idx)
    }

    /// The wrapper that lets the top-level function `i` be called as a function value:
    /// it drops the struct argument and calls the function.
    /// An `async` function's wrapper starts it as a task, and gives the task.
    pub(super) fn fn_value_body(&mut self, i: usize) -> Option<super::Body> {
        let f = &self.fns[i];
        let (ret, span) = (f.ret.clone(), f.decl.name.span);
        let is_async = super::objects::waits(f.decl, &ret);
        let fty = fn_value_type(f.params.clone(), &ret, is_async);
        let name = format!("cairn.value.{}", f.decl.name.name);
        let base = self.closure_type(&fty).ok()?;
        let (params, results) = self.gc[base as usize + 1].func.clone()?;
        let mut g = FnGen::new(self, Ty::Void, false);
        g.nparams = params.len() as u32;
        for p in 1..params.len() {
            g.emit(I::LocalGet(p as u32));
        }
        if is_async {
            g.start_task(FuncKey::User(i), &params[1..], &ret, span)
                .ok()?;
        } else {
            g.call(FuncKey::User(i));
        }
        g.emit(I::End);
        let mut body = g.finish((params, results), name);
        body.type_index = Some(base + 1);
        Some(body)
    }

    /// The plain way into the `async` top-level function `i` as a function value: it drops
    /// the struct argument and calls the function, on the caller's stack.
    pub(super) fn fn_value_plain_body(&mut self, i: usize) -> Option<super::Body> {
        let f = &self.fns[i];
        let ret = f.ret.clone();
        let fty = fn_value_type(f.params.clone(), &ret, true);
        let name = format!("cairn.value.plain.{}", f.decl.name.name);
        let base = self.closure_type(&fty).ok()?;
        let (params, results) = self.gc[base as usize + 2].func.clone()?;
        let mut g = FnGen::new(self, ret, false);
        g.nparams = params.len() as u32;
        for p in 1..params.len() {
            g.emit(I::LocalGet(p as u32));
        }
        g.call(FuncKey::User(i));
        g.emit(I::End);
        let mut body = g.finish((params, results), name);
        body.type_index = Some(base + 2);
        Some(body)
    }
}

/// The type of a top-level function used as a value: one that gives a task, if it's `async`.
fn fn_value_type(params: Vec<Ty>, ret: &Ty, is_async: bool) -> Ty {
    let ret = if is_async {
        Ty::Task(Box::new(ret.clone()))
    } else {
        ret.clone()
    };
    Ty::Func(params, Box::new(ret), Default::default())
}

/// What a lambda takes from the code around it.
enum Capture {
    /// A value that can't change: copied.
    Value(String, u32, Ty, ValType),
    /// A `var`: the box it lives in.
    Boxed(String, u32, u32, Ty),
    This(u32, ValType),
}

impl FnGen<'_, '_> {
    /// Whether the `var` called `name`, declared in the block being generated, is used by a
    /// lambda and so has to live in a box.
    pub(super) fn is_captured(&self, name: &str) -> bool {
        self.captured.last().is_some_and(|s| s.contains(name))
    }

    /// Declares a local: the value is in local `l`. A captured `var` moves to a box.
    pub(super) fn declare(&mut self, name: &str, l: u32, t: Ty, span: Span) -> R {
        if !(self.let_mutable && self.is_captured(name)) {
            self.bind(name, l, t);
            return Ok(());
        }
        self.valtype(&t, span)?;
        let idx = self.m.box_type(&t).map_err(|_| ())?;
        let b = self.new_local(ref_to(idx));
        self.emit(I::LocalGet(l));
        self.emit(I::StructNew(idx));
        self.emit(I::LocalSet(b));
        self.scopes.last_mut().expect("a scope").insert(
            name.to_string(),
            Var::Boxed {
                local: b,
                idx,
                ty: t,
            },
        );
        Ok(())
    }

    /// `(int x) => x + n`: the lambda's code as its own function, and here a struct holding
    /// a reference to it and what it captured.
    pub(super) fn lambda(&mut self, params: &[Param], body: &Expr, t: &Ty, span: Span) -> R<Ty> {
        let Ty::Func(ptys, ret, _) = t else {
            return self.unsupported("a lambda whose type isn't known", 2, span);
        };
        if !ptys.iter().all(is_concrete) || ptys.len() != params.len() {
            return self.unsupported(
                "a lambda whose parameter types aren't known (write them: `(int x) => ...`)",
                2,
                span,
            );
        }
        if !is_concrete(ret) {
            return self.unsupported("a lambda whose result type isn't known", 2, body.span);
        }
        self.valtype(t, span)?;
        let base = self.m.closure_type(t).map_err(|_| ())?;
        let Some((sig_params, sig_results)) = self.m.gc[base as usize + 1].func.clone() else {
            return Err(());
        };

        // What it captures: every name it mentions that's a local here.
        let mut mentioned = HashSet::new();
        walk::names(body, &mut mentioned);
        for p in params {
            mentioned.remove(&p.name.name);
        }
        let mut mentioned: Vec<String> = mentioned.into_iter().collect();
        mentioned.sort();
        let mut captures = Vec::new();
        let (mut voids, mut failed) = (Vec::new(), Vec::new());
        if let (Some(this), Some(owner)) = (self.this, self.owner.clone()) {
            if let Some(vt) = self.vt(&owner) {
                captures.push(Capture::This(this, vt));
            }
        }
        for name in mentioned {
            match self.lookup(&name) {
                Some(Var::Local(l, ty)) => {
                    let vt = self.vt(&ty).ok_or(())?;
                    captures.push(Capture::Value(name, l, ty, vt));
                }
                Some(Var::Boxed { local, idx, ty }) => {
                    captures.push(Capture::Boxed(name, local, idx, ty))
                }
                Some(Var::Void) => voids.push(name),
                Some(Var::Failed) => failed.push(name),
                _ => {}
            }
        }
        let mut fields = self.m.gc[base as usize].fields.clone();
        let fixed = fields.len() as u32;
        let has_plain = self.m.has_plain(base);
        for c in &captures {
            fields.push(field(
                match c {
                    Capture::Value(.., vt) | Capture::This(_, vt) => *vt,
                    Capture::Boxed(_, _, idx, _) => ref_to(*idx),
                },
                false,
            ));
        }
        let env = self.m.gc.len() as u32;
        self.m.gc.push(GcDef {
            fields,
            is_final: true,
            supertype: Some(base),
            func: None,
            array: false,
        });

        let id = self.m.lambdas;
        self.m.lambdas += 1;
        let key = self.m.member_key(Member::Lambda(id));
        let func = self.m.func(key);

        // A lambda that awaits is async (decision 0047): its body is a function of its own,
        // and the closure's code starts that as a task. `body_key` is where the body goes.
        // So is one that waits for nothing where a function that gives a task is wanted
        // (decision 0078): its task is finished by the time it is given.
        let produced = match &**ret {
            Ty::Task(inner) if walk::awaits(body) || self.m.types.plain_as_task(body.span) => {
                Some((**inner).clone())
            }
            _ => None,
        };
        let (body_key, body_ret, body_results) = match &produced {
            Some(p) => {
                let id = self.m.lambdas;
                self.m.lambdas += 1;
                let k = self.m.member_key(Member::Lambda(id));
                self.m.func(k);
                let results: Vec<ValType> = self.valtype(p, span)?.into_iter().collect();
                (k, p.clone(), results)
            }
            None => (key, (**ret).clone(), sig_results.clone()),
        };

        // The lambda's own code.
        let generated = {
            let mut g = FnGen::new(&mut *self.m, body_ret.clone(), false);
            g.subst = self.subst.clone();
            g.bounds = self.bounds.clone();
            g.refined = self.refined.clone();
            g.owner = self.owner.clone();
            g.home = self.home.clone();
            g.hidden = self.hidden;
            g.nparams = sig_params.len() as u32;
            for (i, (p, pt)) in params.iter().zip(ptys).enumerate() {
                g.bind(&p.name.name, 1 + i as u32, pt.clone());
            }
            let me = g.new_local(ref_to(env));
            g.emit(I::LocalGet(0));
            g.emit(I::RefCastNullable(HeapType::Concrete(env)));
            g.emit(I::LocalSet(me));
            for (k, c) in captures.iter().enumerate() {
                let vt = match c {
                    Capture::Value(.., vt) | Capture::This(_, vt) => *vt,
                    Capture::Boxed(_, _, idx, _) => ref_to(*idx),
                };
                let l = g.new_local(vt);
                g.emit(I::LocalGet(me));
                g.emit(I::StructGet {
                    struct_type_index: env,
                    field_index: fixed + k as u32,
                });
                g.emit(I::LocalSet(l));
                match c {
                    Capture::Value(name, _, ty, _) => g.bind(name, l, ty.clone()),
                    Capture::Boxed(name, _, idx, ty) => {
                        g.scopes[0].insert(
                            name.clone(),
                            Var::Boxed {
                                local: l,
                                idx: *idx,
                                ty: ty.clone(),
                            },
                        );
                    }
                    Capture::This(..) => g.this = Some(l),
                }
            }
            for name in &voids {
                g.bind_void(name);
            }
            for name in &failed {
                g.scopes[0].insert(name.clone(), Var::Failed);
            }
            if produced.is_some() {
                let hands = g.m.holds_work(&body_ret);
                g.open_owner(hands);
            }
            // An entry to a lambda the program wrote (decision 0093).
            if !crate::check::std_ns::is_std(body.span) {
                g.count_step();
            }
            let r = match &body.kind {
                ExprKind::Block(b) => {
                    let mut inside = HashSet::new();
                    walk::block_children(b, &mut |c| walk::lambda_names(c, &mut inside));
                    g.captured.push(inside);
                    g.block(b, &body_ret)
                }
                _ => g.expr_as(body, &body_ret).map(|_| ()),
            };
            g.close_owner();
            g.emit(I::End);
            let hidden = g.hidden;
            r.map(|()| {
                let mut b = g.finish((sig_params.clone(), body_results), "lambda".into());
                // An async lambda's body is its plain way in.
                b.type_index = Some(match produced {
                    Some(_) => base + 2,
                    None => base + 1,
                });
                (b, hidden)
            })
        };
        let (lambda_body, hidden) = generated?;
        self.hidden = hidden;
        self.m.bodies.insert(body_key, lambda_body);

        // An async lambda's closure code: the struct and the arguments, started as a task.
        if let Some(p) = &produced {
            let mut g = FnGen::new(&mut *self.m, Ty::Void, false);
            g.nparams = sig_params.len() as u32;
            for k in 0..sig_params.len() {
                g.emit(I::LocalGet(k as u32));
            }
            g.start_task(body_key, &sig_params, p, span)?;
            g.emit(I::End);
            let mut b = g.finish((sig_params.clone(), sig_results), "lambda.start".into());
            b.type_index = Some(base + 1);
            self.m.bodies.insert(key, b);
        }
        // The plain way in: an async lambda's body; for a lambda that gives a task it
        // didn't wait for (`x => Fetch(x)`), its code and then a wait for the task.
        let plain = match (&produced, &**ret) {
            (Some(_), _) => Some(self.m.func(body_key)),
            (None, Ty::Task(inner)) if has_plain => {
                Some(self.waits_for(base, key, &sig_params, inner, span)?)
            }
            _ => None,
        };

        // The value: the function and what it captured.
        self.emit(I::RefFunc(func));
        if let Some(plain) = plain {
            self.emit(I::RefFunc(plain));
        }
        for c in &captures {
            match c {
                Capture::Value(_, l, ..) | Capture::Boxed(_, l, ..) | Capture::This(l, _) => {
                    self.emit(I::LocalGet(*l))
                }
            }
        }
        self.emit(I::StructNew(env));
        Ok(t.clone())
    }

    /// A top-level function's name used as a value: `xs.Select(Double)`.
    pub(super) fn fn_value(&mut self, i: usize, span: Span) -> R<Ty> {
        let f = &self.m.fns[i];
        if !f.decl.generics.is_empty() {
            return self.unsupported("a generic function used as a value", 2, span);
        }
        let waits = super::objects::waits(f.decl, &f.ret);
        let ret = f.ret.clone();
        let fty = fn_value_type(f.params.clone(), &ret, waits);
        self.valtype(&fty, span)?;
        let base = self.m.closure_type(&fty).map_err(|_| ())?;
        let key = self.m.member_key(Member::FnValue(i));
        let func = self.m.func(key);
        // The plain way in, for a function that gives a task: an `async` function is
        // called; one that isn't `async` and gives a task it made (`Task<int> Make(int n)
        // => Slow(n)`) is called and its task waited for, as a lambda of that kind is.
        let plain = match &ret {
            _ if !self.m.has_plain(base) => None,
            _ if waits => {
                let key = self.m.member_key(Member::FnValuePlain(i));
                Some(self.m.func(key))
            }
            Ty::Task(inner) => {
                let Some((params, _)) = self.m.gc[base as usize + 1].func.clone() else {
                    return Err(());
                };
                Some(self.waits_for(base, key, &params, inner, span)?)
            }
            _ => return Err(()),
        };
        self.emit(I::RefFunc(func));
        if let Some(plain) = plain {
            self.emit(I::RefFunc(plain));
        }
        self.emit(I::StructNew(base));
        Ok(fty)
    }

    /// A top-level function's name where it isn't called: a function value, or the tool it
    /// is where the checker found a `Tool` wanted (decision 0125).
    pub(super) fn named_fn(&mut self, i: usize, span: Span) -> R<Ty> {
        match self.m.types.at(span) {
            Ty::Named(n, _) if n == tool::TOOL => self.tool_value(i, &[], span),
            _ => self.fn_value(i, span),
        }
    }

    /// The function `e` names, by its short name or in full.
    pub(super) fn function_of(&self, e: &Expr) -> Option<usize> {
        match &e.kind {
            ExprKind::Name(id) if self.lookup(&id.name).is_none() => self.fn_index(&id.name),
            ExprKind::Field { .. } => {
                let full = self.written_in_full(e)?;
                self.m.fn_names.get(full.as_str()).copied()
            }
            _ => None,
        }
    }

    /// The `[Tool]` function `i` as a `Tool` (decision 0125): what `Std.Agents`' `Tool.Made`
    /// makes of its name, its comment, the schema of its arguments, and a function from the
    /// record of those to what it gives, which is written here. `ours` are the parameters the
    /// program gives (decision 0128): the function keeps them, as a lambda keeps what it
    /// mentions, and the record hasn't got them.
    pub(super) fn tool_value(&mut self, i: usize, ours: &[(Ident, Expr)], span: Span) -> R<Ty> {
        let f = &self.m.fns[i];
        let (decl, params, ret) = (f.decl, f.params.clone(), f.ret.clone());
        let name = decl.name.name.clone();
        let given = Ty::Named(tool::arguments(&name), Vec::new());
        // Worked out first, in the order they are written.
        let mut kept: HashMap<&str, (u32, ValType)> = HashMap::new();
        for (field, value) in ours {
            let at = decl.params.iter().position(|p| p.name.name == field.name);
            let ty = params.get(at.ok_or(())?).ok_or(())?;
            let vt = self.valtype(ty, value.span)?.ok_or(())?;
            if self.expr_as(value, ty)? == Ty::Never {
                return Ok(Ty::Never);
            }
            let local = self.new_local(vt);
            self.emit(I::LocalSet(local));
            kept.insert(&field.name, (local, vt));
        }
        let file = self.m.file;
        let said = *self.m.tools_count_as().get(&name).ok_or(())?;
        // What this one is given may be somebody else's words, whatever the tool does.
        let brings = |(at, _): &(Ident, Expr)| {
            let mut kept = self.m.kept.iter();
            kept.any(|k| k.brings_text(at.span.start))
        };
        let outside = said.outside || !said.settled && ours.first().is_some_and(brings);
        let docs = self
            .m
            .docs
            .get_or_insert_with(|| crate::schema::Docs::of(file));
        let about = docs.get(&name).unwrap_or_default().to_string();
        let Ok(schema) = crate::schema::of(&given, self.m.syms, docs) else {
            // The checker refuses this first (C0316): a program that gets here is a bug.
            return self.unsupported("a tool with no schema", 4, span);
        };
        self.string_const(crate::project::short(&name));
        self.string_const(&about);
        self.string_const(&schema);
        self.emit(I::I32Const(i32::from(said.changes)));
        self.emit(I::I32Const(i32::from(outside)));

        let fty = Ty::Func(
            vec![given.clone()],
            Box::new(Ty::Task(Box::new(ret.clone()))),
            Default::default(),
        );
        self.valtype(&fty, span)?;
        let base = self.m.closure_type(&fty).map_err(|_| ())?;
        let Some((sig_params, sig_results)) = self.m.gc[base as usize + 1].func.clone() else {
            return Err(());
        };
        // The function's own type, with what the program gave after its two ways in.
        let mut env = base;
        let mut fields = self.m.gc[base as usize].fields.clone();
        let fixed = fields.len() as u32;
        let mut order: Vec<(&str, (u32, ValType))> = Vec::new();
        for p in &decl.params {
            if let Some((name, at)) = kept.get_key_value(p.name.name.as_str()) {
                order.push((name, *at));
                fields.push(field(at.1, false));
            }
        }
        if !order.is_empty() {
            env = self.m.gc.len() as u32;
            self.m.gc.push(GcDef {
                fields,
                is_final: true,
                supertype: Some(base),
                func: None,
                array: false,
            });
        }
        let ways = [0, 1].map(|_| {
            let id = self.m.lambdas;
            self.m.lambdas += 1;
            let key = self.m.member_key(Member::Lambda(id));
            (key, self.m.func(key))
        });
        let [(start, _), (plain, _)] = ways;
        // The plain way in: the function, called with the record's fields.
        {
            let results = self.valtype(&ret, span)?.into_iter().collect();
            let mut g = FnGen::new(&mut *self.m, ret.clone(), false);
            g.nparams = sig_params.len() as u32;
            for p in &decl.params {
                let name = p.name.name.as_str();
                if let Some(k) = order.iter().position(|(n, _)| *n == name) {
                    g.emit(I::LocalGet(0));
                    g.emit(I::RefCastNonNull(HeapType::Concrete(env)));
                    g.emit(I::StructGet {
                        struct_type_index: env,
                        field_index: fixed + k as u32,
                    });
                    continue;
                }
                // Which place it has among those a model is asked for.
                let Some((at, _)) = g.m.field_of(&given, name) else {
                    return Err(());
                };
                g.emit(I::LocalGet(1));
                g.field_get(&given, at);
            }
            g.call(FuncKey::User(i));
            g.emit(I::End);
            let mut b = g.finish((sig_params.clone(), results), format!("cairn.tool.{name}"));
            b.type_index = Some(base + 2);
            self.m.bodies.insert(plain, b);
        }
        // The other starts that as a task.
        {
            let mut g = FnGen::new(&mut *self.m, Ty::Void, false);
            g.nparams = sig_params.len() as u32;
            for k in 0..sig_params.len() {
                g.emit(I::LocalGet(k as u32));
            }
            g.start_task(plain, &sig_params, &ret, span)?;
            g.emit(I::End);
            let mut b = g.finish((sig_params, sig_results), "lambda.start".into());
            b.type_index = Some(base + 1);
            self.m.bodies.insert(start, b);
        }
        for (_, func) in ways {
            self.emit(I::RefFunc(func));
        }
        for (_, (local, _)) in &order {
            self.emit(I::LocalGet(*local));
        }
        self.emit(I::StructNew(env));

        let owner = Ty::Named(tool::TOOL.into(), Vec::new());
        let (made, targs) = match ret {
            Ty::Result(r, e) => ("MadeOfResult", vec![given, *r, *e]),
            r => ("Made", vec![given, r]),
        };
        let made = self.m.library_s(&owner, made);
        let key = self
            .m
            .member_key(Member::Method(owner.clone(), made, targs));
        self.call(key);
        Ok(owner)
    }

    /// The plain way into a function value whose code, `code`, gives a task it didn't wait
    /// for: a function that calls the code and waits for the task. Gives its index.
    fn waits_for(
        &mut self,
        base: u32,
        code: FuncKey,
        params: &[ValType],
        inner: &Ty,
        span: Span,
    ) -> R<u32> {
        let id = self.m.lambdas;
        self.m.lambdas += 1;
        let key = self.m.member_key(Member::Lambda(id));
        let func = self.m.func(key);
        let results: Vec<ValType> = self.valtype(inner, span)?.into_iter().collect();
        let mut g = FnGen::new(&mut *self.m, inner.clone(), false);
        g.nparams = params.len() as u32;
        for k in 0..params.len() {
            g.emit(I::LocalGet(k as u32));
        }
        g.call(code);
        g.await_value(&Ty::Task(Box::new(inner.clone())), span)?;
        g.emit(I::End);
        let mut b = g.finish((params.to_vec(), results), "lambda.plain".into());
        b.type_index = Some(base + 2);
        self.m.bodies.insert(key, b);
        Ok(func)
    }

    /// Calls the function value on the stack, of type `fty`, with `args`.
    pub(super) fn call_value(&mut self, fty: &Ty, args: &[Arg], span: Span) -> R<Ty> {
        let Ty::Func(ptys, ret, _) = fty else {
            return self.unsupported("calling this", 2, span);
        };
        self.valtype(fty, span)?;
        let base = self.m.closure_type(fty).map_err(|_| ())?;
        if args.len() != ptys.len() {
            return Err(());
        }
        // Awaited where it is called, a function that gives a task is called the plain way,
        // on this stack, as a named `async` function is (decision 0047).
        let plain = match &**ret {
            Ty::Task(inner) if self.m.has_plain(base) && self.awaited_here(span) => {
                Some((**inner).clone())
            }
            _ => None,
        };
        let f = self.new_local(ref_to(base));
        self.emit(I::LocalTee(f));
        for (a, p) in args.iter().zip(ptys) {
            if self.expr_as(&a.value, p)? == Ty::Never {
                return Ok(Ty::Never);
            }
        }
        if let Some(inner) = plain {
            self.emit(I::LocalGet(f));
            self.emit(I::StructGet {
                struct_type_index: base,
                field_index: 1,
            });
            self.emit(I::CallRef(base + 2));
            self.unwind_check();
            return Ok(inner);
        }
        self.call_local(base, f);
        Ok((**ret).clone())
    }

    /// With a function value of type `from`, which gives a `T`, on the stack: one of type
    /// `to`, which gives a `Task<T>` (decision 0078). The new value holds the old, and its
    /// code starts a task that calls it, as an async lambda's code starts its body.
    pub(super) fn as_task_fn(&mut self, from: &Ty, to: &Ty, span: Span) -> R {
        let Ty::Func(_, r, _) = from else {
            return Err(());
        };
        self.valtype(from, span)?;
        self.valtype(to, span)?;
        let inner_base = self.m.closure_type(from).map_err(|_| ())?;
        let base = self.m.closure_type(to).map_err(|_| ())?;
        let Some((sig_params, sig_results)) = self.m.gc[base as usize + 1].func.clone() else {
            return Err(());
        };
        let body_results: Vec<ValType> = self.valtype(r, span)?.into_iter().collect();
        let env = self.m.gc.len() as u32;
        let mut fields = self.m.gc[base as usize].fields.clone();
        let held_at = fields.len() as u32;
        fields.push(field(ref_to(inner_base), false));
        self.m.gc.push(GcDef {
            fields,
            is_final: true,
            supertype: Some(base),
            func: None,
            array: false,
        });
        let key_of = |m: &mut Gen| {
            let id = m.lambdas;
            m.lambdas += 1;
            let k = m.member_key(Member::Lambda(id));
            (k, m.func(k))
        };
        let (key, func) = key_of(self.m);
        let (body_key, body_func) = key_of(self.m);
        // The task's code: the function held, called with the arguments given.
        {
            let mut g = FnGen::new(&mut *self.m, (**r).clone(), false);
            g.nparams = sig_params.len() as u32;
            let hands = g.m.holds_work(r);
            g.open_owner(hands);
            let f = g.new_local(ref_to(inner_base));
            g.emit(I::LocalGet(0));
            g.emit(I::RefCastNullable(HeapType::Concrete(env)));
            g.emit(I::StructGet {
                struct_type_index: env,
                field_index: held_at,
            });
            g.emit(I::LocalTee(f));
            for k in 1..sig_params.len() {
                g.emit(I::LocalGet(k as u32));
            }
            g.call_local(inner_base, f);
            g.close_owner();
            g.emit(I::End);
            // The plain way in: no task, the function held called on the caller's stack.
            let mut b = g.finish((sig_params.clone(), body_results), "lambda".into());
            b.type_index = Some(base + 2);
            self.m.bodies.insert(body_key, b);
        }
        // The value's own code: itself and the arguments, started as a task.
        {
            let mut g = FnGen::new(&mut *self.m, Ty::Void, false);
            g.nparams = sig_params.len() as u32;
            for k in 0..sig_params.len() {
                g.emit(I::LocalGet(k as u32));
            }
            g.start_task(body_key, &sig_params, r, span)?;
            g.emit(I::End);
            let mut b = g.finish((sig_params, sig_results), "lambda.start".into());
            b.type_index = Some(base + 1);
            self.m.bodies.insert(key, b);
        }
        let held = self.new_local(ref_to(inner_base));
        self.emit(I::LocalSet(held));
        self.emit(I::RefFunc(func));
        self.emit(I::RefFunc(body_func));
        self.emit(I::LocalGet(held));
        self.emit(I::StructNew(env));
        Ok(())
    }

    /// With the function value in local `f` and then its arguments on the stack: calls it.
    /// With a function value on the stack: the same, as JavaScript holds it.
    pub(super) fn lend(&mut self) {
        self.emit(I::ExternConvertAny);
    }

    pub(super) fn call_local(&mut self, base: u32, f: u32) {
        self.emit(I::LocalGet(f));
        self.emit(I::StructGet {
            struct_type_index: base,
            field_index: 0,
        });
        self.emit(I::CallRef(base + 1));
    }
}

impl Gen<'_> {
    /// The export by which JavaScript calls a function value of type `fty` that was lent to
    /// it (decision 0085), made the first time it is asked for.
    pub(super) fn lent_export(&mut self, fty: &Ty) -> String {
        let key = self.member_key(Member::Lent(fty.clone()));
        let FuncKey::Member(id) = key else {
            unreachable!("a member's key is a member");
        };
        let name = format!("cairn.fn.{id}");
        if !self.host_exports.iter().any(|(n, _)| *n == name) {
            self.func(key);
            self.host_exports.push((name.clone(), key));
        }
        name
    }

    /// `(value, arguments) -> result`, each argument and the result as they cross to
    /// JavaScript: a number, a `bool`, a string or a host object as itself, anything else
    /// in the plain form the loader has already checked.
    pub(super) fn lent_body(&mut self, fty: &Ty) -> Option<Body> {
        let Ty::Func(ptys, ret, _) = fty else {
            return None;
        };
        let base = self.closure_type(fty).ok()?;
        let mut g = FnGen::new(self, (**ret).clone(), false);
        let raw = |g: &mut FnGen, t: &Ty| super::crosses_as_itself(t) || g.m.is_host(t);
        let mut params = vec![ValType::EXTERNREF];
        for p in ptys.iter() {
            params.push(if raw(&mut g, p) {
                g.valtype(p, Span::new(0, 0)).ok()??
            } else {
                ValType::EXTERNREF
            });
        }
        let results: Vec<ValType> = match &**ret {
            Ty::Void => Vec::new(),
            r if raw(&mut g, r) => g.valtype(r, Span::new(0, 0)).ok()?.into_iter().collect(),
            _ => vec![ValType::EXTERNREF],
        };
        g.nparams = params.len() as u32;
        let f = g.new_local(ref_to(base));
        g.emit(I::LocalGet(0));
        g.emit(I::AnyConvertExtern);
        g.emit(I::RefCastNonNull(HeapType::Concrete(base)));
        g.emit(I::LocalTee(f));
        for (i, p) in ptys.iter().enumerate() {
            g.emit(I::LocalGet(i as u32 + 1));
            if !raw(&mut g, p) {
                g.plain_in(p);
            }
        }
        g.call_local(base, f);
        if !matches!(&**ret, Ty::Void) && !raw(&mut g, ret) {
            g.plain_out(ret);
        }
        g.emit(I::End);
        Some(g.finish((params, results), "lent".into()))
    }
}

impl Gen<'_> {
    /// The adapter for the program's `public` function `i` (decisions 0049 and 0086): each
    /// argument as it crosses (a number, a `bool`, a string or a host object as itself,
    /// anything else in the plain form the loader has checked) made a Cairn value, the
    /// function called, and its result given back in the same form.
    pub(super) fn exported_body(&mut self, i: usize) -> Option<Body> {
        let params = self.fns[i].params.clone();
        let ret = self.fns[i].ret.clone();
        let mut g = FnGen::new(self, ret.clone(), false);
        let raw = |g: &mut FnGen, t: &Ty| super::crosses_as_itself(t) || g.m.is_host(t);
        let mut types = Vec::new();
        for p in &params {
            types.push(if raw(&mut g, p) {
                g.valtype(p, Span::new(0, 0)).ok()??
            } else {
                ValType::EXTERNREF
            });
        }
        let results: Vec<ValType> = match &ret {
            Ty::Void => Vec::new(),
            r if raw(&mut g, r) => g.valtype(r, Span::new(0, 0)).ok()?.into_iter().collect(),
            _ => vec![ValType::EXTERNREF],
        };
        g.nparams = types.len() as u32;
        for (k, p) in params.iter().enumerate() {
            g.emit(I::LocalGet(k as u32));
            if !raw(&mut g, p) {
                g.plain_in(p);
            }
        }
        g.call(FuncKey::User(i));
        if ret != Ty::Void && !raw(&mut g, &ret) {
            g.plain_out(&ret);
        }
        g.emit(I::End);
        Some(g.finish((types, results), "exported".into()))
    }
}
