//! `Deque<T>`: a queue with two ends, as a ring in a GC array (decision 0020). The struct
//! holds the array, where the front is, and the count; pushing at either end is one write,
//! and the array doubles when it's full.

use super::lists::ListTy;
use super::objects::{ref_to, GcDef, GcKey, Member};
use super::runtime::Import;
use super::{Body, FnGen, Gen, Label, R};
use crate::check::ty::Ty;
use crate::diag::Span;
use crate::syntax::ast::*;
use std::collections::HashMap;
use wasm_encoder::{BlockType, FieldType, Instruction as I, StorageType, ValType};

const SPAN: Span = Span { start: 0, end: 0 };

/// A function of a deque type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum DequeFn {
    Grow,
    PushBack,
    PushFront,
    PopFront,
    PopBack,
    PeekFront,
    PeekBack,
    ToList,
}

#[derive(Clone, Copy)]
pub(super) struct DequeTy {
    deque: u32,
    array: u32,
    elem: ValType,
}

const ARR: u32 = 0;
const HEAD: u32 = 1;
const COUNT: u32 = 2;

impl Gen<'_> {
    pub(super) fn deque_type(&mut self, e: &Ty) -> Result<u32, Ty> {
        let key = GcKey::DequeOf(e.clone());
        if let Some(found) = self.gc_ids.get(&key) {
            return found.clone();
        }
        let array = match self.array_type(e) {
            Ok(a) => a,
            Err(inner) => {
                self.gc_ids.insert(key, Err(inner.clone()));
                return Err(inner);
            }
        };
        let field = |vt| FieldType {
            element_type: StorageType::Val(vt),
            mutable: true,
        };
        let idx = self.gc.len() as u32;
        self.gc.push(GcDef {
            fields: vec![
                field(ref_to(array)),
                field(ValType::I32),
                field(ValType::I32),
            ],
            is_final: true,
            supertype: None,
            func: None,
            array: false,
        });
        self.gc_ids.insert(key, Ok(idx));
        Ok(idx)
    }

    fn deque_ty(&mut self, t: &Ty) -> Option<(DequeTy, Ty)> {
        let Ty::Deque(e) = t else { return None };
        let deque = self.deque_type(e).ok()?;
        let array = self.array_type(e).ok()?;
        let elem = self.valtype_of(e).ok()??;
        Some((DequeTy { deque, array, elem }, (**e).clone()))
    }

    pub(super) fn deque_fn_body(&mut self, t: &Ty, f: DequeFn) -> Option<Body> {
        let (dt, e) = self.deque_ty(t)?;
        let dv = ref_to(dt.deque);
        let i32 = ValType::I32;
        let opt = Ty::Option(Box::new(e.clone()));
        let name = format!("cairn.deque.{f:?}.{t}");
        match f {
            DequeFn::Grow => {
                let mut g = FnGen::new(self, Ty::Void, false);
                g.nparams = 1;
                let [cap, i] = [(); 2].map(|()| g.new_local(i32));
                let na = g.new_local(ref_to(dt.array));
                g.dfield(dt, 0, ARR);
                g.emit(I::ArrayLen);
                g.emit(I::I32Const(1));
                g.emit(I::I32Shl);
                g.emit(I::LocalTee(cap));
                g.emit(I::I32Const(4));
                g.emit(I::LocalGet(cap));
                g.emit(I::I32Const(4));
                g.emit(I::I32GtS);
                g.emit(I::Select);
                g.emit(I::ArrayNewDefault(dt.array));
                g.emit(I::LocalSet(na));
                g.emit(I::Block(BlockType::Empty));
                g.emit(I::Loop(BlockType::Empty));
                g.emit(I::LocalGet(i));
                g.dfield(dt, 0, COUNT);
                g.emit(I::I32GeS);
                g.emit(I::BrIf(1));
                g.emit(I::LocalGet(na));
                g.emit(I::LocalGet(i));
                g.dat(dt, 0, |g| g.emit(I::LocalGet(i)));
                g.emit(I::ArraySet(dt.array));
                g.emit(I::LocalGet(i));
                g.emit(I::I32Const(1));
                g.emit(I::I32Add);
                g.emit(I::LocalSet(i));
                g.emit(I::Br(0));
                g.emit(I::End);
                g.emit(I::End);
                g.dset(dt, 0, ARR, |g| g.emit(I::LocalGet(na)));
                g.dset(dt, 0, HEAD, |g| g.emit(I::I32Const(0)));
                g.emit(I::End);
                Some(g.finish((vec![dv], vec![]), name))
            }
            DequeFn::PushBack | DequeFn::PushFront => {
                let mut g = FnGen::new(self, Ty::Void, false);
                g.nparams = 2;
                g.dfield(dt, 0, COUNT);
                g.dfield(dt, 0, ARR);
                g.emit(I::ArrayLen);
                g.emit(I::I32Eq);
                g.emit(I::If(BlockType::Empty));
                g.emit(I::LocalGet(0));
                g.deque_fn(t, DequeFn::Grow);
                g.emit(I::End);
                if f == DequeFn::PushFront {
                    // One step back, going round the end.
                    g.dset(dt, 0, HEAD, |g| {
                        g.dslot(dt, 0, |g| {
                            g.dfield(dt, 0, ARR);
                            g.emit(I::ArrayLen);
                            g.emit(I::I32Const(1));
                            g.emit(I::I32Sub);
                        })
                    });
                }
                g.dfield(dt, 0, ARR);
                if f == DequeFn::PushFront {
                    g.dfield(dt, 0, HEAD);
                } else {
                    g.dslot(dt, 0, |g| g.dfield(dt, 0, COUNT));
                }
                g.emit(I::LocalGet(1));
                g.emit(I::ArraySet(dt.array));
                g.dbump(dt, 0, 1);
                g.emit(I::End);
                Some(g.finish((vec![dv, dt.elem], vec![]), name))
            }
            DequeFn::PopFront | DequeFn::PopBack | DequeFn::PeekFront | DequeFn::PeekBack => {
                let ovt = self.valtype_of(&opt).ok()??;
                let mut g = FnGen::new(self, opt.clone(), false);
                g.nparams = 1;
                let v = g.new_local(dt.elem);
                let at = g.new_local(i32);
                g.dfield(dt, 0, COUNT);
                g.emit(I::I32Eqz);
                g.emit(I::If(BlockType::Empty));
                g.none(&opt);
                g.emit(I::Return);
                g.emit(I::End);
                let front = matches!(f, DequeFn::PopFront | DequeFn::PeekFront);
                let pop = matches!(f, DequeFn::PopFront | DequeFn::PopBack);
                if front {
                    g.dfield(dt, 0, HEAD);
                } else {
                    g.dslot(dt, 0, |g| {
                        g.dfield(dt, 0, COUNT);
                        g.emit(I::I32Const(1));
                        g.emit(I::I32Sub);
                    });
                }
                g.emit(I::LocalSet(at));
                g.dfield(dt, 0, ARR);
                g.emit(I::LocalGet(at));
                g.emit(I::ArrayGet(dt.array));
                g.emit(I::LocalSet(v));
                if pop {
                    // Let go of the slot, so what it held can be collected.
                    if let ValType::Ref(r) = dt.elem {
                        g.dfield(dt, 0, ARR);
                        g.emit(I::LocalGet(at));
                        g.emit(I::RefNull(r.heap_type));
                        g.emit(I::ArraySet(dt.array));
                    }
                    if front {
                        g.dset(dt, 0, HEAD, |g| g.dslot(dt, 0, |g| g.emit(I::I32Const(1))));
                    }
                    g.dbump(dt, 0, -1);
                }
                g.emit(I::LocalGet(v));
                g.some(&opt, SPAN).ok()?;
                g.emit(I::End);
                Some(g.finish((vec![dv], vec![ovt]), name))
            }
            DequeFn::ToList => {
                let list_ty = Ty::List(Box::new(e.clone()));
                let (lt, _): (ListTy, Ty) = self.list_ty(&list_ty)?;
                let mut g = FnGen::new(self, list_ty, false);
                g.nparams = 1;
                let i = g.new_local(i32);
                let na = g.new_local(ref_to(dt.array));
                g.dfield(dt, 0, COUNT);
                g.emit(I::ArrayNewDefault(dt.array));
                g.emit(I::LocalSet(na));
                g.emit(I::Block(BlockType::Empty));
                g.emit(I::Loop(BlockType::Empty));
                g.emit(I::LocalGet(i));
                g.dfield(dt, 0, COUNT);
                g.emit(I::I32GeS);
                g.emit(I::BrIf(1));
                g.emit(I::LocalGet(na));
                g.emit(I::LocalGet(i));
                g.dat(dt, 0, |g| g.emit(I::LocalGet(i)));
                g.emit(I::ArraySet(dt.array));
                g.emit(I::LocalGet(i));
                g.emit(I::I32Const(1));
                g.emit(I::I32Add);
                g.emit(I::LocalSet(i));
                g.emit(I::Br(0));
                g.emit(I::End);
                g.emit(I::End);
                g.emit(I::LocalGet(na));
                g.dfield(dt, 0, COUNT);
                g.emit(I::StructNew(lt.list));
                g.emit(I::End);
                Some(g.finish((vec![dv], vec![ref_to(lt.list)]), name))
            }
        }
    }

    /// `(deque) -> string`: `Deque[1, 2, 3]`, front first.
    pub(super) fn deque_str_body(&mut self, t: &Ty) -> Option<Body> {
        let (dt, e) = self.deque_ty(t)?;
        let mut g = FnGen::new(self, Ty::Str, false);
        g.nparams = 1;
        let i = g.new_local(ValType::I32);
        let acc = g.new_local(ValType::EXTERNREF);
        g.string_const("Deque[");
        g.emit(I::LocalSet(acc));
        g.emit(I::Block(BlockType::Empty));
        g.emit(I::Loop(BlockType::Empty));
        g.emit(I::LocalGet(i));
        g.dfield(dt, 0, COUNT);
        g.emit(I::I32GeS);
        g.emit(I::BrIf(1));
        g.emit(I::LocalGet(acc));
        g.emit(I::LocalGet(i));
        g.emit(I::If(BlockType::Result(ValType::EXTERNREF)));
        g.string_const(", ");
        g.emit(I::Else);
        g.string_const("");
        g.emit(I::End);
        g.import(Import::Concat);
        g.dat(dt, 0, |g| g.emit(I::LocalGet(i)));
        g.stringify_inside(&e).ok()?;
        g.import(Import::Concat);
        g.emit(I::LocalSet(acc));
        g.emit(I::LocalGet(i));
        g.emit(I::I32Const(1));
        g.emit(I::I32Add);
        g.emit(I::LocalSet(i));
        g.emit(I::Br(0));
        g.emit(I::End);
        g.emit(I::End);
        g.emit(I::LocalGet(acc));
        g.append("]");
        g.emit(I::End);
        Some(g.finish(
            (vec![ref_to(dt.deque)], vec![ValType::EXTERNREF]),
            format!("cairn.str.{t}"),
        ))
    }
}

impl FnGen<'_, '_> {
    fn deque_fn(&mut self, t: &Ty, f: DequeFn) {
        let key = self.m.member_key(Member::Deque(t.clone(), f));
        self.call(key);
    }

    fn dfield(&mut self, dt: DequeTy, d: u32, f: u32) {
        self.emit(I::LocalGet(d));
        self.emit(I::StructGet {
            struct_type_index: dt.deque,
            field_index: f,
        });
    }

    fn dset(&mut self, dt: DequeTy, d: u32, f: u32, value: impl FnOnce(&mut Self)) {
        self.emit(I::LocalGet(d));
        value(self);
        self.emit(I::StructSet {
            struct_type_index: dt.deque,
            field_index: f,
        });
    }

    fn dbump(&mut self, dt: DequeTy, d: u32, by: i32) {
        self.dset(dt, d, COUNT, |g| {
            g.dfield(dt, d, COUNT);
            g.emit(I::I32Const(by));
            g.emit(I::I32Add);
        });
    }

    /// Leaves where the element `offset` places after the front is in the array.
    fn dslot(&mut self, dt: DequeTy, d: u32, offset: impl FnOnce(&mut Self)) {
        self.dfield(dt, d, HEAD);
        offset(self);
        self.emit(I::I32Add);
        self.dfield(dt, d, ARR);
        self.emit(I::ArrayLen);
        self.emit(I::I32RemU);
    }

    /// Leaves the element `offset` places after the front.
    fn dat(&mut self, dt: DequeTy, d: u32, offset: impl FnOnce(&mut Self)) {
        self.dfield(dt, d, ARR);
        self.dslot(dt, d, offset);
        self.emit(I::ArrayGet(dt.array));
    }

    fn deque_parts(&mut self, t: &Ty, span: Span) -> R<(DequeTy, Ty)> {
        self.valtype(t, span)?;
        self.m.deque_ty(t).ok_or(())
    }

    /// Leaves a new, empty deque.
    pub(super) fn new_deque(&mut self, t: &Ty, span: Span) -> R<Ty> {
        let (dt, _) = self.deque_parts(t, span)?;
        self.emit(I::ArrayNewFixed {
            array_type_index: dt.array,
            array_size: 0,
        });
        self.emit(I::I32Const(0));
        self.emit(I::I32Const(0));
        self.emit(I::StructNew(dt.deque));
        Ok(t.clone())
    }

    /// `deque.Count` and `deque.IsEmpty`.
    pub(super) fn deque_property(&mut self, base: &Expr, bt: &Ty, name: &Ident) -> R<Ty> {
        let (dt, _) = self.deque_parts(bt, base.span)?;
        let is_empty = match name.name.as_str() {
            "Count" => false,
            "IsEmpty" => true,
            other => return self.unsupported(&format!("`Deque.{other}`"), 2, name.span),
        };
        if self.expr_as(base, bt)? == Ty::Never {
            return Ok(Ty::Never);
        }
        self.emit(I::StructGet {
            struct_type_index: dt.deque,
            field_index: COUNT,
        });
        if is_empty {
            self.emit(I::I32Eqz);
            return Ok(Ty::Bool);
        }
        Ok(Ty::Int)
    }

    /// A method of a deque.
    pub(super) fn deque_call(
        &mut self,
        base: &Expr,
        bt: &Ty,
        name: &Ident,
        args: &[Arg],
        span: Span,
    ) -> R<Ty> {
        let (dt, e) = self.deque_parts(bt, base.span)?;
        let opt = Ty::Option(Box::new(e.clone()));
        let (f, takes, ret) = match name.name.as_str() {
            "PushBack" => (DequeFn::PushBack, true, Ty::Void),
            "PushFront" => (DequeFn::PushFront, true, Ty::Void),
            "PopFront" => (DequeFn::PopFront, false, opt),
            "PopBack" => (DequeFn::PopBack, false, opt),
            "PeekFront" => (DequeFn::PeekFront, false, opt),
            "PeekBack" => (DequeFn::PeekBack, false, opt),
            "ToList" => (DequeFn::ToList, false, Ty::List(Box::new(e.clone()))),
            "Clear" if args.is_empty() => {
                if self.expr_as(base, bt)? == Ty::Never {
                    return Ok(Ty::Never);
                }
                let d = self.new_local(ref_to(dt.deque));
                self.emit(I::LocalSet(d));
                self.dset(dt, d, ARR, |g| {
                    g.emit(I::ArrayNewFixed {
                        array_type_index: dt.array,
                        array_size: 0,
                    })
                });
                self.dset(dt, d, HEAD, |g| g.emit(I::I32Const(0)));
                self.dset(dt, d, COUNT, |g| g.emit(I::I32Const(0)));
                return Ok(Ty::Void);
            }
            other => return self.unsupported(&format!("`Deque.{other}`"), 2, name.span),
        };
        if args.len() != takes as usize {
            return Err(());
        }
        self.valtype(&ret, span)?;
        if self.expr_as(base, bt)? == Ty::Never {
            return Ok(Ty::Never);
        }
        if takes && self.expr_as(&args[0].value, &e)? == Ty::Never {
            return Ok(Ty::Never);
        }
        self.deque_fn(bt, f);
        Ok(ret)
    }

    /// `foreach (x in deque)`, front to back.
    pub(super) fn foreach_deque(&mut self, pat: &Pattern, iter: &Expr, body: &Expr) -> R {
        let t = self.ty(iter);
        let (dt, e) = self.deque_parts(&t, iter.span)?;
        if self.expr_as(iter, &t)? == Ty::Never {
            return Ok(());
        }
        let d = self.new_local(ref_to(dt.deque));
        self.emit(I::LocalSet(d));
        let i = self.new_local(ValType::I32);
        self.emit(I::I32Const(0));
        self.emit(I::LocalSet(i));
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Break);
        self.emit(I::Loop(BlockType::Empty));
        self.labels.push(Label::Plain);
        self.emit(I::LocalGet(i));
        self.dfield(dt, d, COUNT);
        self.emit(I::I32GeS);
        self.emit(I::BrIf(1));
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Continue);
        self.scopes.push(HashMap::new());
        let x = self.new_local(dt.elem);
        self.dat(dt, d, |g| g.emit(I::LocalGet(i)));
        self.emit(I::LocalSet(x));
        let mut binds = Vec::new();
        let r = self.pattern(pat, x, &e, None, &mut binds).and_then(|_| {
            self.bind_all(binds);
            self.expr_as(body, &Ty::Void)
        });
        self.scopes.pop();
        r?;
        self.labels.pop();
        self.emit(I::End);
        self.emit(I::LocalGet(i));
        self.emit(I::I32Const(1));
        self.emit(I::I32Add);
        self.emit(I::LocalSet(i));
        self.emit(I::Br(0));
        self.labels.pop();
        self.emit(I::End);
        self.labels.pop();
        self.emit(I::End);
        Ok(())
    }
}
