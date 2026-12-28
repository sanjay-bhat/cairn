//! `List<T>` on Wasm GC: a struct holding a GC array and a count (spec chapter 7).
//!
//! The array is the list's capacity; the count says how much of it is in use. `Add` doubles
//! the array when it's full. Small operations (`Count`, `list[i]`) are generated inline;
//! the rest are one function per element type, made the first time a program uses it.
//! The members compiled here are the ones `check/stdlib.rs` lists.

use super::objects::{ref_to, GcDef, GcKey, Member};
use super::runtime::Import;
use super::{Body, FnGen, Gen, Label, Var, R};
use crate::check::ty::Ty;
use crate::diag::Span;
use crate::syntax::ast::*;
use std::collections::HashMap;
use wasm_encoder::{BlockType, FieldType, Instruction as I, StorageType, ValType};

/// A function of a list type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum ListFn {
    Add,
    Insert,
    RemoveAt,
    RemoveLast,
    First,
    Last,
    /// `(list, x) -> int`: where `x` is, or -1.
    Find,
    Slice,
    Reverse,
    Indexed,
    Join,
    /// `(index, count)`: panics with "index 5 is out of range for a list of 3".
    IndexPanic,
    /// `(start, end, count)`: the same for a slice.
    SlicePanic,
}

/// The Wasm types of one list type.
#[derive(Clone, Copy)]
pub(super) struct ListTy {
    /// The struct: the array, then the count.
    pub(super) list: u32,
    pub(super) array: u32,
    pub(super) elem: ValType,
}

const COUNT: u32 = 1;

impl Gen<'_> {
    /// The array type holding a list's elements.
    pub(super) fn array_type(&mut self, elem: &Ty) -> Result<u32, Ty> {
        let key = GcKey::Array(elem.clone());
        if let Some(r) = self.gc_ids.get(&key) {
            return r.clone();
        }
        let idx = self.gc.len() as u32;
        self.gc.push(GcDef {
            fields: Vec::new(),
            is_final: true,
            supertype: None,
            func: None,
            array: true,
        });
        self.gc_ids.insert(key.clone(), Ok(idx));
        let vt = match self.valtype_of(elem) {
            Ok(Some(vt)) => vt,
            Ok(None) => {
                self.gc_ids.insert(key, Err(Ty::Void));
                return Err(Ty::Void);
            }
            Err(inner) => {
                self.gc_ids.insert(key, Err(inner.clone()));
                return Err(inner);
            }
        };
        self.gc[idx as usize].fields = vec![FieldType {
            element_type: StorageType::Val(vt),
            mutable: true,
        }];
        Ok(idx)
    }

    /// The struct type of a `List<T>`.
    pub(super) fn list_type(&mut self, elem: &Ty) -> Result<u32, Ty> {
        let key = GcKey::List(elem.clone());
        if let Some(r) = self.gc_ids.get(&key) {
            return r.clone();
        }
        let array = match self.array_type(elem) {
            Ok(a) => a,
            Err(inner) => {
                self.gc_ids.insert(key, Err(inner.clone()));
                return Err(inner);
            }
        };
        let idx = self.gc.len() as u32;
        let field = |vt| FieldType {
            element_type: StorageType::Val(vt),
            mutable: true,
        };
        self.gc.push(GcDef {
            fields: vec![field(ref_to(array)), field(ValType::I32)],
            is_final: true,
            supertype: None,
            func: None,
            array: false,
        });
        self.gc_ids.insert(key, Ok(idx));
        Ok(idx)
    }

    pub(super) fn list_ty(&mut self, t: &Ty) -> Option<(ListTy, Ty)> {
        let Ty::List(e) = t else { return None };
        let list = self.list_type(e).ok()?;
        let array = self.array_type(e).ok()?;
        let elem = self.valtype_of(e).ok()??;
        Some((ListTy { list, array, elem }, (**e).clone()))
    }

    /// The body of one list function for the list type `t`.
    pub(super) fn list_fn_body(&mut self, t: &Ty, f: ListFn) -> Option<Body> {
        let i32 = ValType::I32;
        if matches!(f, ListFn::IndexPanic | ListFn::SlicePanic) {
            let mut g = FnGen::new(self, Ty::Void, false);
            let slice = f == ListFn::SlicePanic;
            g.nparams = if slice { 3 } else { 2 };
            g.string_const(if slice { "slice " } else { "index " });
            g.emit(I::LocalGet(0));
            g.import(Import::IntToString);
            g.import(Import::Concat);
            if slice {
                g.append("..");
                g.emit(I::LocalGet(1));
                g.import(Import::IntToString);
                g.import(Import::Concat);
            }
            g.append(" is out of range for a list of ");
            g.emit(I::LocalGet(g.nparams - 1));
            g.import(Import::IntToString);
            g.import(Import::Concat);
            g.import(Import::Panic);
            g.emit(I::Unreachable);
            let params = vec![i32; g.nparams as usize];
            let name = if slice {
                "cairn.list.slice_panic"
            } else {
                "cairn.list.index_panic"
            };
            g.emit(I::End);
            return Some(g.finish((params, vec![]), name.into()));
        }
        let (lt, e) = self.list_ty(t)?;
        let lv = ref_to(lt.list);
        let opt = Ty::Option(Box::new(e.clone()));
        let name = format!("cairn.list.{f:?}.{t}");
        let span = Span::new(0, 0);
        match f {
            ListFn::Add => {
                let mut g = FnGen::new(self, Ty::Void, false);
                g.nparams = 2;
                let cap = g.new_local(i32);
                let na = g.new_local(ref_to(lt.array));
                g.count(lt, 0);
                g.arr(lt, 0);
                g.emit(I::ArrayLen);
                g.emit(I::I32Eq);
                g.emit(I::If(BlockType::Empty));
                // Full: move to an array twice the size (at least 4).
                g.count(lt, 0);
                g.emit(I::I32Const(2));
                g.emit(I::I32Mul);
                g.emit(I::LocalTee(cap));
                g.emit(I::I32Const(4));
                g.emit(I::LocalGet(cap));
                g.emit(I::I32Const(4));
                g.emit(I::I32GtS);
                g.emit(I::Select);
                g.emit(I::ArrayNewDefault(lt.array));
                g.emit(I::LocalSet(na));
                g.emit(I::LocalGet(na));
                g.emit(I::I32Const(0));
                g.arr(lt, 0);
                g.emit(I::I32Const(0));
                g.count(lt, 0);
                g.copy(lt);
                g.emit(I::LocalGet(0));
                g.emit(I::LocalGet(na));
                g.emit(I::StructSet {
                    struct_type_index: lt.list,
                    field_index: 0,
                });
                g.emit(I::End);
                g.arr(lt, 0);
                g.count(lt, 0);
                g.emit(I::LocalGet(1));
                g.emit(I::ArraySet(lt.array));
                g.add_count(lt, 0, 1);
                g.emit(I::End);
                Some(g.finish((vec![lv, lt.elem], vec![]), name))
            }
            ListFn::Insert => {
                let mut g = FnGen::new(self, Ty::Void, false);
                g.nparams = 3;
                // Inserting at the count is the same as `Add`.
                g.emit(I::LocalGet(1));
                g.count(lt, 0);
                g.emit(I::I32GtU);
                g.index_panic_if(lt, 0, 1);
                g.emit(I::LocalGet(0));
                g.emit(I::LocalGet(2));
                g.list_fn(t, ListFn::Add);
                g.arr(lt, 0);
                g.emit(I::LocalGet(1));
                g.emit(I::I32Const(1));
                g.emit(I::I32Add);
                g.arr(lt, 0);
                g.emit(I::LocalGet(1));
                g.count(lt, 0);
                g.emit(I::I32Const(1));
                g.emit(I::I32Sub);
                g.emit(I::LocalGet(1));
                g.emit(I::I32Sub);
                g.copy(lt);
                g.arr(lt, 0);
                g.emit(I::LocalGet(1));
                g.emit(I::LocalGet(2));
                g.emit(I::ArraySet(lt.array));
                g.emit(I::End);
                Some(g.finish((vec![lv, i32, lt.elem], vec![]), name))
            }
            ListFn::RemoveAt => {
                let mut g = FnGen::new(self, e.clone(), false);
                g.nparams = 2;
                let v = g.new_local(lt.elem);
                g.emit(I::LocalGet(1));
                g.count(lt, 0);
                g.emit(I::I32GeU);
                g.index_panic_if(lt, 0, 1);
                g.arr(lt, 0);
                g.emit(I::LocalGet(1));
                g.emit(I::ArrayGet(lt.array));
                g.emit(I::LocalSet(v));
                g.arr(lt, 0);
                g.emit(I::LocalGet(1));
                g.arr(lt, 0);
                g.emit(I::LocalGet(1));
                g.emit(I::I32Const(1));
                g.emit(I::I32Add);
                g.count(lt, 0);
                g.emit(I::LocalGet(1));
                g.emit(I::I32Sub);
                g.emit(I::I32Const(1));
                g.emit(I::I32Sub);
                g.copy(lt);
                g.add_count(lt, 0, -1);
                g.forget_last(lt, 0);
                g.emit(I::LocalGet(v));
                g.emit(I::End);
                Some(g.finish((vec![lv, i32], vec![lt.elem]), name))
            }
            ListFn::RemoveLast | ListFn::First | ListFn::Last => {
                let ovt = self.valtype_of(&opt).ok()??;
                let mut g = FnGen::new(self, opt.clone(), false);
                g.nparams = 1;
                let v = g.new_local(lt.elem);
                g.count(lt, 0);
                g.emit(I::I32Eqz);
                g.emit(I::If(BlockType::Empty));
                g.none(&opt);
                g.emit(I::Return);
                g.emit(I::End);
                if f == ListFn::RemoveLast {
                    g.add_count(lt, 0, -1);
                }
                g.arr(lt, 0);
                match f {
                    ListFn::First => g.emit(I::I32Const(0)),
                    ListFn::RemoveLast => g.count(lt, 0),
                    _ => {
                        g.count(lt, 0);
                        g.emit(I::I32Const(1));
                        g.emit(I::I32Sub);
                    }
                }
                g.emit(I::ArrayGet(lt.array));
                g.emit(I::LocalSet(v));
                if f == ListFn::RemoveLast {
                    g.forget_last(lt, 0);
                }
                g.emit(I::LocalGet(v));
                g.some(&opt, span).ok()?;
                g.emit(I::End);
                Some(g.finish((vec![lv], vec![ovt]), name))
            }
            ListFn::Find => {
                let mut g = FnGen::new(self, Ty::Int, false);
                g.nparams = 2;
                let i = g.new_local(i32);
                g.each(lt, 0, i, |g| {
                    g.arr(lt, 0);
                    g.emit(I::LocalGet(i));
                    g.emit(I::ArrayGet(lt.array));
                    g.emit(I::LocalGet(1));
                    g.equal(&e, span)?;
                    g.emit(I::If(BlockType::Empty));
                    g.emit(I::LocalGet(i));
                    g.emit(I::Return);
                    g.emit(I::End);
                    Ok(())
                })
                .ok()?;
                g.emit(I::I32Const(-1));
                g.emit(I::End);
                Some(g.finish((vec![lv, lt.elem], vec![i32]), name))
            }
            ListFn::Slice => {
                let mut g = FnGen::new(self, t.clone(), false);
                g.nparams = 3;
                let na = g.new_local(ref_to(lt.array));
                g.emit(I::LocalGet(1));
                g.emit(I::I32Const(0));
                g.emit(I::I32LtS);
                g.emit(I::LocalGet(1));
                g.emit(I::LocalGet(2));
                g.emit(I::I32GtS);
                g.emit(I::I32Or);
                g.emit(I::LocalGet(2));
                g.count(lt, 0);
                g.emit(I::I32GtS);
                g.emit(I::I32Or);
                g.emit(I::If(BlockType::Empty));
                g.emit(I::LocalGet(1));
                g.emit(I::LocalGet(2));
                g.count(lt, 0);
                g.list_fn(t, ListFn::SlicePanic);
                g.emit(I::Unreachable);
                g.emit(I::End);
                let len = |g: &mut FnGen| {
                    g.emit(I::LocalGet(2));
                    g.emit(I::LocalGet(1));
                    g.emit(I::I32Sub);
                };
                len(&mut g);
                g.emit(I::ArrayNewDefault(lt.array));
                g.emit(I::LocalSet(na));
                g.emit(I::LocalGet(na));
                g.emit(I::I32Const(0));
                g.arr(lt, 0);
                g.emit(I::LocalGet(1));
                len(&mut g);
                g.copy(lt);
                g.emit(I::LocalGet(na));
                len(&mut g);
                g.emit(I::StructNew(lt.list));
                g.emit(I::End);
                Some(g.finish((vec![lv, i32, i32], vec![lv]), name))
            }
            ListFn::Reverse => {
                let mut g = FnGen::new(self, Ty::Void, false);
                g.nparams = 1;
                let (i, j) = (g.new_local(i32), g.new_local(i32));
                let tmp = g.new_local(lt.elem);
                g.count(lt, 0);
                g.emit(I::I32Const(1));
                g.emit(I::I32Sub);
                g.emit(I::LocalSet(j));
                g.emit(I::Block(BlockType::Empty));
                g.emit(I::Loop(BlockType::Empty));
                g.emit(I::LocalGet(i));
                g.emit(I::LocalGet(j));
                g.emit(I::I32GeS);
                g.emit(I::BrIf(1));
                g.arr(lt, 0);
                g.emit(I::LocalGet(i));
                g.emit(I::ArrayGet(lt.array));
                g.emit(I::LocalSet(tmp));
                g.arr(lt, 0);
                g.emit(I::LocalGet(i));
                g.arr(lt, 0);
                g.emit(I::LocalGet(j));
                g.emit(I::ArrayGet(lt.array));
                g.emit(I::ArraySet(lt.array));
                g.arr(lt, 0);
                g.emit(I::LocalGet(j));
                g.emit(I::LocalGet(tmp));
                g.emit(I::ArraySet(lt.array));
                g.step(i, 1);
                g.step(j, -1);
                g.emit(I::Br(0));
                g.emit(I::End);
                g.emit(I::End);
                g.emit(I::End);
                Some(g.finish((vec![lv], vec![]), name))
            }
            ListFn::Indexed => {
                let pair = Ty::Tuple(vec![Ty::Int, e.clone()]);
                let pairs = Ty::List(Box::new(pair.clone()));
                let (pt, _) = self.list_ty(&pairs)?;
                let tuple = self.struct_index(&pair);
                let mut g = FnGen::new(self, pairs, false);
                g.nparams = 1;
                let i = g.new_local(i32);
                let na = g.new_local(ref_to(pt.array));
                g.count(lt, 0);
                g.emit(I::ArrayNewDefault(pt.array));
                g.emit(I::LocalSet(na));
                g.each(lt, 0, i, |g| {
                    g.emit(I::LocalGet(na));
                    g.emit(I::LocalGet(i));
                    g.emit(I::LocalGet(i));
                    g.arr(lt, 0);
                    g.emit(I::LocalGet(i));
                    g.emit(I::ArrayGet(lt.array));
                    g.emit(I::StructNew(tuple));
                    g.emit(I::ArraySet(pt.array));
                    Ok(())
                })
                .ok()?;
                g.emit(I::LocalGet(na));
                g.count(lt, 0);
                g.emit(I::StructNew(pt.list));
                g.emit(I::End);
                Some(g.finish((vec![lv], vec![ref_to(pt.list)]), name))
            }
            ListFn::Join => {
                let mut g = FnGen::new(self, Ty::Str, false);
                g.nparams = 2;
                let i = g.new_local(i32);
                let acc = g.new_local(ValType::EXTERNREF);
                g.string_const("");
                g.emit(I::LocalSet(acc));
                g.each(lt, 0, i, |g| {
                    g.emit(I::LocalGet(acc));
                    g.emit(I::LocalGet(i));
                    g.emit(I::If(BlockType::Result(ValType::EXTERNREF)));
                    g.emit(I::LocalGet(1));
                    g.emit(I::Else);
                    g.string_const("");
                    g.emit(I::End);
                    g.import(Import::Concat);
                    g.arr(lt, 0);
                    g.emit(I::LocalGet(i));
                    g.emit(I::ArrayGet(lt.array));
                    g.import(Import::Concat);
                    g.emit(I::LocalSet(acc));
                    Ok(())
                })
                .ok()?;
                g.emit(I::LocalGet(acc));
                g.emit(I::End);
                Some(g.finish(
                    (vec![lv, ValType::EXTERNREF], vec![ValType::EXTERNREF]),
                    name,
                ))
            }
            ListFn::IndexPanic | ListFn::SlicePanic => None,
        }
    }

    /// `(a, b) -> bool`: the same length and equal elements, in order.
    pub(super) fn list_eq_body(&mut self, t: &Ty) -> Option<Body> {
        let (lt, e) = self.list_ty(t)?;
        let lv = ref_to(lt.list);
        let mut g = FnGen::new(self, Ty::Bool, false);
        g.nparams = 2;
        let i = g.new_local(ValType::I32);
        g.count(lt, 0);
        g.count(lt, 1);
        g.emit(I::I32Ne);
        g.return_false_if();
        g.each(lt, 0, i, |g| {
            for l in [0, 1] {
                g.arr(lt, l);
                g.emit(I::LocalGet(i));
                g.emit(I::ArrayGet(lt.array));
            }
            g.equal(&e, Span::new(0, 0))?;
            g.emit(I::I32Eqz);
            g.return_false_if();
            Ok(())
        })
        .ok()?;
        g.emit(I::I32Const(1));
        g.emit(I::End);
        Some(g.finish((vec![lv, lv], vec![ValType::I32]), format!("cairn.eq.{t}")))
    }

    /// `(list) -> string`: `[1, 2, 3]`, as the code that makes it (decision 0015).
    pub(super) fn list_str_body(&mut self, t: &Ty) -> Option<Body> {
        let (lt, e) = self.list_ty(t)?;
        let mut g = FnGen::new(self, Ty::Str, false);
        g.nparams = 1;
        let i = g.new_local(ValType::I32);
        let acc = g.new_local(ValType::EXTERNREF);
        g.string_const("[");
        g.emit(I::LocalSet(acc));
        g.each(lt, 0, i, |g| {
            g.emit(I::LocalGet(acc));
            g.emit(I::LocalGet(i));
            g.emit(I::If(BlockType::Result(ValType::EXTERNREF)));
            g.string_const(", ");
            g.emit(I::Else);
            g.string_const("");
            g.emit(I::End);
            g.import(Import::Concat);
            g.arr(lt, 0);
            g.emit(I::LocalGet(i));
            g.emit(I::ArrayGet(lt.array));
            g.stringify_inside(&e)?;
            g.import(Import::Concat);
            g.emit(I::LocalSet(acc));
            Ok(())
        })
        .ok()?;
        g.emit(I::LocalGet(acc));
        g.append("]");
        g.emit(I::End);
        Some(g.finish(
            (vec![ref_to(lt.list)], vec![ValType::EXTERNREF]),
            format!("cairn.str.{t}"),
        ))
    }
}

impl FnGen<'_, '_> {
    /// The Wasm types of the list type `t`, reporting what can't be compiled.
    pub(super) fn list_parts(&mut self, t: &Ty, span: Span) -> R<(ListTy, Ty)> {
        self.valtype(t, span)?;
        self.m.list_ty(t).ok_or(())
    }

    /// Leaves the count of the list in local `l`.
    pub(super) fn count(&mut self, lt: ListTy, l: u32) {
        self.emit(I::LocalGet(l));
        self.emit(I::StructGet {
            struct_type_index: lt.list,
            field_index: COUNT,
        });
    }

    /// Leaves the array of the list in local `l`.
    pub(super) fn arr(&mut self, lt: ListTy, l: u32) {
        self.emit(I::LocalGet(l));
        self.emit(I::StructGet {
            struct_type_index: lt.list,
            field_index: 0,
        });
    }

    fn copy(&mut self, lt: ListTy) {
        self.emit(I::ArrayCopy {
            array_type_index_dst: lt.array,
            array_type_index_src: lt.array,
        });
    }

    fn add_count(&mut self, lt: ListTy, l: u32, by: i32) {
        self.emit(I::LocalGet(l));
        self.count(lt, l);
        self.emit(I::I32Const(by));
        self.emit(I::I32Add);
        self.emit(I::StructSet {
            struct_type_index: lt.list,
            field_index: COUNT,
        });
    }

    pub(super) fn step(&mut self, i: u32, by: i32) {
        self.emit(I::LocalGet(i));
        self.emit(I::I32Const(by));
        self.emit(I::I32Add);
        self.emit(I::LocalSet(i));
    }

    /// Clears the slot just past the count, so a removed object can be collected.
    fn forget_last(&mut self, lt: ListTy, l: u32) {
        let ValType::Ref(r) = lt.elem else { return };
        self.arr(lt, l);
        self.count(lt, l);
        self.emit(I::RefNull(r.heap_type));
        self.emit(I::ArraySet(lt.array));
    }

    /// Runs `body` with local `i` going from 0 to the count of the list in local `l`.
    pub(super) fn each(
        &mut self,
        lt: ListTy,
        l: u32,
        i: u32,
        body: impl FnOnce(&mut Self) -> R,
    ) -> R {
        self.emit(I::I32Const(0));
        self.emit(I::LocalSet(i));
        self.emit(I::Block(BlockType::Empty));
        self.emit(I::Loop(BlockType::Empty));
        self.emit(I::LocalGet(i));
        self.count(lt, l);
        self.emit(I::I32GeS);
        self.emit(I::BrIf(1));
        body(self)?;
        self.step(i, 1);
        self.emit(I::Br(0));
        self.emit(I::End);
        self.emit(I::End);
        Ok(())
    }

    pub(super) fn list_fn(&mut self, t: &Ty, f: ListFn) {
        // The panics don't depend on the element type: one copy serves every list.
        let t = match f {
            ListFn::IndexPanic | ListFn::SlicePanic => Ty::Void,
            _ => t.clone(),
        };
        let key = self.m.member_key(Member::List(t, f));
        self.call(key);
    }

    /// With a `bool` on the stack: panics if it's true, naming the index in local `i`.
    fn index_panic_if(&mut self, lt: ListTy, l: u32, i: u32) {
        self.emit(I::If(BlockType::Empty));
        self.emit(I::LocalGet(i));
        self.count(lt, l);
        self.list_fn(&Ty::Void, ListFn::IndexPanic);
        self.emit(I::Unreachable);
        self.emit(I::End);
    }

    /// Wraps the value on the stack in `Some`, of the `Option` type `opt`.
    pub(super) fn some(&mut self, opt: &Ty, span: Span) -> R {
        let Ty::Option(inner) = opt else {
            return Err(());
        };
        let cs = self.case_struct(opt, 0, span)?;
        let vt = self.vt(inner).ok_or(())?;
        let tmp = self.new_local(vt);
        self.emit(I::LocalSet(tmp));
        self.emit(I::I32Const(0));
        self.emit(I::LocalGet(tmp));
        self.emit(I::StructNew(cs));
        Ok(())
    }

    /// Leaves `None`, of the `Option` type `opt`.
    pub(super) fn none(&mut self, opt: &Ty) {
        let base = self.m.struct_index(opt);
        self.emit(I::I32Const(1));
        self.emit(I::StructNew(base));
    }

    /// Turns the index on the stack into an `int?`: `None` if it's negative.
    pub(super) fn index_option(&mut self, span: Span) -> R<Ty> {
        let opt = Ty::Option(Box::new(Ty::Int));
        let Some(ovt) = self.valtype(&opt, span)? else {
            return Err(());
        };
        let i = self.new_local(ValType::I32);
        self.emit(I::LocalTee(i));
        self.emit(I::I32Const(0));
        self.emit(I::I32LtS);
        self.emit(I::If(BlockType::Result(ovt)));
        self.none(&opt);
        self.emit(I::Else);
        self.emit(I::LocalGet(i));
        self.some(&opt, span)?;
        self.emit(I::End);
        Ok(opt)
    }

    /// `[a, b, c]`.
    pub(super) fn list_lit(&mut self, items: &[Expr], t: &Ty, span: Span) -> R<Ty> {
        if !matches!(t, Ty::List(_)) || !super::objects::is_concrete(t) {
            return self.unsupported("a list whose element type isn't known", 2, span);
        }
        let (lt, e) = self.list_parts(t, span)?;
        for item in items {
            if self.expr_as(item, &e)? == Ty::Never {
                return Ok(Ty::Never);
            }
        }
        self.emit(I::ArrayNewFixed {
            array_type_index: lt.array,
            array_size: items.len() as u32,
        });
        self.emit(I::I32Const(items.len() as i32));
        self.emit(I::StructNew(lt.list));
        Ok(t.clone())
    }

    /// `list.Count` and `list.IsEmpty`.
    pub(super) fn list_property(&mut self, base: &Expr, bt: &Ty, name: &Ident) -> R<Ty> {
        let (lt, _) = self.list_parts(bt, base.span)?;
        let is_empty = match name.name.as_str() {
            "Count" => false,
            "IsEmpty" => true,
            other => return self.unsupported(&format!("`List.{other}`"), 2, name.span),
        };
        if self.expr_as(base, bt)? == Ty::Never {
            return Ok(Ty::Never);
        }
        self.emit(I::StructGet {
            struct_type_index: lt.list,
            field_index: COUNT,
        });
        if is_empty {
            self.emit(I::I32Eqz);
            return Ok(Ty::Bool);
        }
        Ok(Ty::Int)
    }

    /// The start and end of the range `a..b` an argument is written as, with `len` for a
    /// missing end. Returns false if the code can't go on.
    pub(super) fn slice_bounds(&mut self, range: &Expr, len: impl FnOnce(&mut Self)) -> R<bool> {
        let ExprKind::Range {
            start,
            end,
            inclusive,
        } = &range.kind
        else {
            return self.unsupported("a slice whose range isn't written as `a..b`", 2, range.span);
        };
        match start {
            Some(s) => {
                if self.expr_as(s, &Ty::Int)? == Ty::Never {
                    return Ok(false);
                }
            }
            None => self.emit(I::I32Const(0)),
        }
        match end {
            Some(e) => {
                if self.expr_as(e, &Ty::Int)? == Ty::Never {
                    return Ok(false);
                }
                if *inclusive {
                    self.emit(I::I32Const(1));
                    self.emit(I::I32Add);
                }
            }
            None => len(self),
        }
        Ok(true)
    }

    /// Evaluates the list `base` and the index, checks the index, and leaves the list's
    /// array in one local and the index in another.
    fn element(&mut self, base: &Expr, index: &Expr) -> R<Option<(ListTy, Ty, u32, u32)>> {
        let bt = self.ty(base);
        let (lt, e) = self.list_parts(&bt, base.span)?;
        if self.expr_as(base, &bt)? == Ty::Never {
            return Ok(None);
        }
        let l = self.new_local(ref_to(lt.list));
        self.emit(I::LocalSet(l));
        if self.expr_as(index, &Ty::Int)? == Ty::Never {
            return Ok(None);
        }
        let i = self.new_local(ValType::I32);
        self.emit(I::LocalTee(i));
        self.count(lt, l);
        // Unsigned, so a negative index is out of range too.
        self.emit(I::I32GeU);
        self.index_panic_if(lt, l, i);
        let a = self.new_local(ref_to(lt.array));
        self.arr(lt, l);
        self.emit(I::LocalSet(a));
        Ok(Some((lt, e, a, i)))
    }

    /// `list.Get(i)`: the element, or `None` out of range (decision 0041).
    fn list_get(&mut self, base: &Expr, bt: &Ty, index: &Expr, span: Span) -> R<Ty> {
        let (lt, e) = self.list_parts(bt, base.span)?;
        let opt = Ty::Option(Box::new(e));
        let Some(ovt) = self.valtype(&opt, span)? else {
            return Err(());
        };
        if self.expr_as(base, bt)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let l = self.new_local(ref_to(lt.list));
        self.emit(I::LocalSet(l));
        if self.expr_as(index, &Ty::Int)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let i = self.new_local(ValType::I32);
        self.emit(I::LocalTee(i));
        self.count(lt, l);
        self.emit(I::I32LtU);
        self.emit(I::If(BlockType::Result(ovt)));
        self.arr(lt, l);
        self.emit(I::LocalGet(i));
        self.emit(I::ArrayGet(lt.array));
        self.some(&opt, span)?;
        self.emit(I::Else);
        self.none(&opt);
        self.emit(I::End);
        Ok(opt)
    }

    /// `list[i]` and `list[a..b]`.
    pub(super) fn index(&mut self, base: &Expr, index: &Expr, span: Span) -> R<Ty> {
        let bt = self.ty(base);
        if bt == Ty::Str {
            return self.string_index(base, index);
        }
        if !matches!(bt, Ty::List(_)) {
            let (what, phase) = match bt {
                Ty::Map(..) => ("maps", 2),
                _ => ("indexing this", 2),
            };
            return self.unsupported(what, phase, span);
        }
        if matches!(index.kind, ExprKind::Range { .. }) {
            return self.list_slice(base, &bt, index);
        }
        let Some((lt, e, a, i)) = self.element(base, index)? else {
            return Ok(Ty::Never);
        };
        self.emit(I::LocalGet(a));
        self.emit(I::LocalGet(i));
        self.emit(I::ArrayGet(lt.array));
        Ok(e)
    }

    /// `list[i]` as the target of an assignment. The index is checked when the element is
    /// read and again when it's written, since the value assigned may have changed the list
    /// (`xs[0] = Grow(xs)`).
    pub(super) fn index_target(&mut self, base: &Expr, index: &Expr, span: Span) -> R<(Var, Ty)> {
        let bt = self.ty(base);
        if !matches!(bt, Ty::List(_)) {
            // What is indexed may have its own reason (`text[0][1] = x`): say that one.
            let before = self.code.len();
            self.expr(base)?;
            self.cut_back(before);
            return self.unsupported("assigning to an element of this", 2, span);
        }
        let (lt, e) = self.list_parts(&bt, base.span)?;
        // If either part never finishes (`xs[return 1] = 2`), what follows is dead code.
        self.expr_as(base, &bt)?;
        let list = self.new_local(ref_to(lt.list));
        self.emit(I::LocalSet(list));
        self.expr_as(index, &Ty::Int)?;
        let i = self.new_local(ValType::I32);
        self.emit(I::LocalSet(i));
        Ok((
            Var::Elem {
                list,
                index: i,
                lt,
                ty: e.clone(),
            },
            e,
        ))
    }

    /// Panics unless the index in local `i` is inside the list in local `l`.
    fn check_index(&mut self, lt: ListTy, l: u32, i: u32) {
        self.emit(I::LocalGet(i));
        self.count(lt, l);
        // Unsigned, so a negative index is out of range too.
        self.emit(I::I32GeU);
        self.index_panic_if(lt, l, i);
    }

    pub(super) fn elem_get(&mut self, lt: ListTy, l: u32, i: u32) {
        self.check_index(lt, l, i);
        self.arr(lt, l);
        self.emit(I::LocalGet(i));
        self.emit(I::ArrayGet(lt.array));
    }

    /// Stores the value on the stack.
    pub(super) fn elem_set(&mut self, lt: ListTy, l: u32, i: u32) {
        let tmp = self.new_local(lt.elem);
        self.emit(I::LocalSet(tmp));
        self.check_index(lt, l, i);
        self.arr(lt, l);
        self.emit(I::LocalGet(i));
        self.emit(I::LocalGet(tmp));
        self.emit(I::ArraySet(lt.array));
    }

    fn list_slice(&mut self, base: &Expr, bt: &Ty, range: &Expr) -> R<Ty> {
        let (lt, _) = self.list_parts(bt, base.span)?;
        if self.expr_as(base, bt)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let l = self.new_local(ref_to(lt.list));
        self.emit(I::LocalTee(l));
        if !self.slice_bounds(range, |g| g.count(lt, l))? {
            return Ok(Ty::Never);
        }
        self.list_fn(bt, ListFn::Slice);
        Ok(bt.clone())
    }

    /// A method of a list: `xs.Add(1)`.
    pub(super) fn list_call(
        &mut self,
        base: &Expr,
        bt: &Ty,
        name: &Ident,
        args: &[Arg],
        span: Span,
    ) -> R<Ty> {
        if let Some(t) = self.list_hof(base, bt, name, args, span)? {
            return Ok(t);
        }
        let (lt, e) = self.list_parts(bt, base.span)?;
        let opt = Ty::Option(Box::new(e.clone()));
        let (f, params, ret): (ListFn, Vec<Ty>, Ty) = match name.name.as_str() {
            "Add" => (ListFn::Add, vec![e.clone()], Ty::Void),
            "InsertAt" => (ListFn::Insert, vec![Ty::Int, e.clone()], Ty::Void),
            "Get" if args.len() == 1 => return self.list_get(base, bt, &args[0].value, span),
            "RemoveAt" => (ListFn::RemoveAt, vec![Ty::Int], e.clone()),
            "RemoveLast" => (ListFn::RemoveLast, vec![], opt),
            "First" => (ListFn::First, vec![], opt),
            "Last" => (ListFn::Last, vec![], opt),
            "Contains" => (ListFn::Find, vec![e.clone()], Ty::Bool),
            "IndexOf" => (ListFn::Find, vec![e.clone()], Ty::Option(Box::new(Ty::Int))),
            "Reverse" => (ListFn::Reverse, vec![], Ty::Void),
            "Indexed" => (
                ListFn::Indexed,
                vec![],
                Ty::List(Box::new(Ty::Tuple(vec![Ty::Int, e.clone()]))),
            ),
            "Join" if e == Ty::Str => (ListFn::Join, vec![Ty::Str], Ty::Str),
            "Slice" if args.len() == 1 => return self.list_slice(base, bt, &args[0].value),
            "Clear" if args.is_empty() => {
                if self.expr_as(base, bt)? == Ty::Never {
                    return Ok(Ty::Never);
                }
                let l = self.new_local(ref_to(lt.list));
                self.emit(I::LocalTee(l));
                self.emit(I::ArrayNewFixed {
                    array_type_index: lt.array,
                    array_size: 0,
                });
                self.emit(I::StructSet {
                    struct_type_index: lt.list,
                    field_index: 0,
                });
                self.emit(I::LocalGet(l));
                self.emit(I::I32Const(0));
                self.emit(I::StructSet {
                    struct_type_index: lt.list,
                    field_index: COUNT,
                });
                return Ok(Ty::Void);
            }
            other => return self.unsupported(&format!("`List.{other}`"), 2, name.span),
        };
        if args.len() != params.len() {
            return Err(());
        }
        // The types a function's result needs have to exist before it's called.
        self.valtype(&ret, span)?;
        if self.expr_as(base, bt)? == Ty::Never {
            return Ok(Ty::Never);
        }
        for (a, p) in args.iter().zip(&params) {
            if self.expr_as(&a.value, p)? == Ty::Never {
                return Ok(Ty::Never);
            }
        }
        self.list_fn(bt, f);
        match name.name.as_str() {
            "Contains" => {
                self.emit(I::I32Const(0));
                self.emit(I::I32GeS);
            }
            "IndexOf" => {
                self.index_option(span)?;
            }
            _ => {}
        }
        Ok(ret)
    }

    /// `foreach (let x in list)`. The count is read each time round, so a list that grows
    /// in the loop is followed to its new end.
    pub(super) fn foreach_list(&mut self, pat: &Pattern, iter: &Expr, body: &Expr) -> R {
        let t = self.ty(iter);
        let (lt, e) = self.list_parts(&t, iter.span)?;
        if self.expr_as(iter, &t)? == Ty::Never {
            return Ok(());
        }
        self.each_of_list(lt, &e, pat, &mut |g| g.expr_as(body, &Ty::Void).map(|_| ()))
    }

    /// Takes the list on the stack, whose parts are `lt` and whose items are `e`s, and runs
    /// `body` for each, bound to `pat`.
    pub(super) fn each_of_list(
        &mut self,
        lt: ListTy,
        e: &Ty,
        pat: &Pattern,
        body: &mut dyn FnMut(&mut Self) -> R,
    ) -> R {
        let l = self.new_local(ref_to(lt.list));
        self.emit(I::LocalSet(l));
        let i = self.new_local(ValType::I32);
        self.emit(I::I32Const(0));
        self.emit(I::LocalSet(i));
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Break);
        self.emit(I::Loop(BlockType::Empty));
        self.labels.push(Label::Plain);
        self.emit(I::LocalGet(i));
        self.count(lt, l);
        self.emit(I::I32GeS);
        self.emit(I::BrIf(1));
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Continue);
        self.scopes.push(HashMap::new());
        let x = self.new_local(lt.elem);
        self.arr(lt, l);
        self.emit(I::LocalGet(i));
        self.emit(I::ArrayGet(lt.array));
        self.emit(I::LocalSet(x));
        let mut binds = Vec::new();
        let r = self.pattern(pat, x, e, None, &mut binds).and_then(|_| {
            self.bind_all(binds);
            body(self)
        });
        self.scopes.pop();
        r?;
        self.labels.pop();
        self.emit(I::End);
        self.step(i, 1);
        self.emit(I::Br(0));
        self.labels.pop();
        self.emit(I::End);
        self.labels.pop();
        self.emit(I::End);
        Ok(())
    }
}
