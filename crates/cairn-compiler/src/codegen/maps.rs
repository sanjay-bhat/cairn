//! `Map<K, V>` and `Set<T>` on Wasm GC (decision 0020).
//!
//! Both are one hash table that remembers insertion order: an array of entries in the
//! order they were added, and an index (an array of `int`s, a power of two long) that
//! finds an entry from its key's hash. A slot of the index holds an entry's position plus
//! one, or zero when it's empty; a taken slot sends the search on to the next one. Removing
//! an entry marks it dead, and the dead ones are dropped the next time the table grows.
//! A `Set<T>` is a map whose entries have no value.
//!
//! Keys are compared with `==` and hashed to match it, so a key is a value compared by
//! value: a number, a string, a tuple, a record or an enum.

use super::lists::ListFn;
use super::objects::{ref_to, GcDef, GcKey, Member};
use super::runtime::Import;
use super::{Body, FnGen, Gen, Label, Var, R};
use crate::check::symbols::DefKind;
use crate::check::ty::Ty;
use crate::diag::Span;
use crate::syntax::ast::*;
use std::collections::HashMap;
use wasm_encoder::{BlockType, FieldType, HeapType, Instruction as I, StorageType, ValType};

const SPAN: Span = Span { start: 0, end: 0 };

/// A function of a map or set type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum MapFn {
    /// `(map, key, hash) -> int`: the entry's position, or -1.
    Find,
    /// `(map, key, value?) -> bool`: adds or replaces; true if the key is new.
    Put,
    Grow,
    Remove,
    /// `(map, key) -> V?`
    Get,
    /// `(map, key) -> V`: panics if the key is missing.
    At,
    Has,
    Keys,
    Values,
}

/// The Wasm types of one map or set type.
#[derive(Clone, Copy)]
pub(super) struct MapTy {
    map: u32,
    entry: u32,
    entries: u32,
    index: u32,
    value: Option<ValType>,
}

// Fields of the map, and of an entry.
const ENTRIES: u32 = 0;
const INDEX: u32 = 1;
const USED: u32 = 2;
const LIVE: u32 = 3;
const HASH: u32 = 0;
const KEY: u32 = 1;
const ALIVE: u32 = 2;
const VALUE: u32 = 3;

fn field(vt: ValType, mutable: bool) -> FieldType {
    FieldType {
        element_type: StorageType::Val(vt),
        mutable,
    }
}

/// The key and value types of a map, or the element type of a set with `void`.
pub(super) fn key_value(t: &Ty) -> Option<(Ty, Ty)> {
    match t {
        Ty::Map(k, v) => Some(((**k).clone(), (**v).clone())),
        Ty::Set(k) => Some(((**k).clone(), Ty::Void)),
        _ => None,
    }
}

impl Gen<'_> {
    /// An array of `int`s: a map's index.
    fn int_array(&mut self) -> u32 {
        if let Some(Ok(i)) = self.gc_ids.get(&GcKey::IntArray) {
            return *i;
        }
        let idx = self.gc.len() as u32;
        self.gc.push(GcDef {
            fields: vec![field(ValType::I32, true)],
            is_final: true,
            supertype: None,
            func: None,
            array: true,
        });
        self.gc_ids.insert(GcKey::IntArray, Ok(idx));
        idx
    }

    /// Whether `==` on `t` compares by value all the way down, so it can be hashed.
    fn hashable(&self, t: &Ty, depth: usize) -> bool {
        if depth > 8 {
            return true;
        }
        match t {
            Ty::Bool | Ty::Byte | Ty::Int | Ty::Long | Ty::Float | Ty::Double | Ty::Str => true,
            Ty::Tuple(ts) => ts.iter().all(|t| self.hashable(t, depth + 1)),
            Ty::Named(..) | Ty::Option(_) | Ty::Result(..) => match self.def_of(t) {
                Some(def) if matches!(def.kind, DefKind::Record | DefKind::Enum) => {
                    let fields = def.fields.iter().map(|f| &f.ty);
                    let in_cases = def
                        .cases
                        .iter()
                        .flat_map(|c| c.fields.iter().flatten().map(|f| &f.ty));
                    fields
                        .chain(in_cases)
                        .all(|ft| self.hashable(ft, depth + 1))
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// The struct type of a `Map<K, V>` or a `Set<T>`. The entry type and the array of
    /// entries are the next two indices.
    pub(super) fn map_type(&mut self, t: &Ty) -> Result<u32, Ty> {
        let Some((k, v)) = key_value(t) else {
            return Err(t.clone());
        };
        let key = GcKey::MapOf(k.clone(), v.clone());
        if let Some(found) = self.gc_ids.get(&key) {
            return found.clone();
        }
        if !self.hashable(&k, 0) {
            self.gc_ids.insert(key, Err(t.clone()));
            return Err(t.clone());
        }
        let index = self.int_array();
        let map = self.gc.len() as u32;
        for array in [false, false, true] {
            self.gc.push(GcDef {
                fields: Vec::new(),
                is_final: true,
                supertype: None,
                func: None,
                array,
            });
        }
        self.gc_ids.insert(key.clone(), Ok(map));
        let parts: Result<(ValType, Option<ValType>), Ty> = (|| {
            let kvt = self.valtype_of(&k)?.ok_or(Ty::Void)?;
            let vvt = self.valtype_of(&v)?;
            Ok((kvt, vvt))
        })();
        let (kvt, vvt) = match parts {
            Ok(p) => p,
            Err(inner) => {
                self.gc_ids.insert(key, Err(inner.clone()));
                return Err(inner);
            }
        };
        let mut entry = vec![
            field(ValType::I32, false),
            field(kvt, false),
            field(ValType::I32, true),
        ];
        entry.extend(vvt.map(|vt| field(vt, true)));
        self.gc[map as usize].fields = vec![
            field(ref_to(map + 2), true),
            field(ref_to(index), true),
            field(ValType::I32, true),
            field(ValType::I32, true),
        ];
        self.gc[map as usize + 1].fields = entry;
        self.gc[map as usize + 2].fields = vec![field(ref_to(map + 1), true)];
        Ok(map)
    }

    pub(super) fn map_ty(&mut self, t: &Ty) -> Option<(MapTy, Ty, Ty)> {
        let (k, v) = key_value(t)?;
        let map = self.map_type(t).ok()?;
        let value = self.valtype_of(&v).ok()?;
        let index = self.int_array();
        Some((
            MapTy {
                map,
                entry: map + 1,
                entries: map + 2,
                index,
                value,
            },
            k,
            v,
        ))
    }

    /// `(value) -> int`: a hash that's equal for values that are `==`.
    pub(super) fn hash_body(&mut self, t: &Ty) -> Option<Body> {
        let vt = self.valtype_of(t).ok()??;
        let mut g = FnGen::new(self, Ty::Int, false);
        g.nparams = 1;
        match t {
            Ty::Bool | Ty::Byte | Ty::Int => {
                g.emit(I::LocalGet(0));
                g.mix();
            }
            Ty::Long => {
                g.emit(I::LocalGet(0));
                g.fold_long();
            }
            // Adding zero makes -0.0 hash like 0.0, which it's equal to.
            Ty::Float => {
                g.emit(I::LocalGet(0));
                g.emit(I::F32Const(0.0f32.into()));
                g.emit(I::F32Add);
                g.emit(I::I32ReinterpretF32);
                g.mix();
            }
            Ty::Double => {
                g.emit(I::LocalGet(0));
                g.emit(I::F64Const(0.0f64.into()));
                g.emit(I::F64Add);
                g.emit(I::I64ReinterpretF64);
                g.fold_long();
            }
            Ty::Str => {
                g.emit(I::LocalGet(0));
                g.import(Import::StrHash);
            }
            Ty::Tuple(ts) => {
                let s = g.m.struct_index(t);
                g.emit(I::I32Const(17));
                for (i, ft) in ts.iter().enumerate() {
                    g.hash_field(0, s, i as u32, ft);
                }
            }
            Ty::Named(..) | Ty::Option(_) | Ty::Result(..) => {
                let def = g.m.def_of(t)?;
                match def.kind {
                    DefKind::Record => {
                        let s = g.m.struct_index(t);
                        g.emit(I::I32Const(17));
                        for (i, f) in def.fields.iter().enumerate() {
                            g.hash_field(0, s, i as u32, &f.ty);
                        }
                    }
                    DefKind::Enum => {
                        let base = g.m.struct_index(t);
                        let (tag, h) = (g.new_local(ValType::I32), g.new_local(ValType::I32));
                        g.emit(I::LocalGet(0));
                        g.emit(I::StructGet {
                            struct_type_index: base,
                            field_index: 0,
                        });
                        g.emit(I::LocalTee(tag));
                        g.emit(I::I32Const(19));
                        g.emit(I::I32Add);
                        g.emit(I::LocalSet(h));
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
                            let obj = g.new_local(ref_to(cs));
                            g.emit(I::LocalGet(0));
                            g.emit(I::RefCastNullable(HeapType::Concrete(cs)));
                            g.emit(I::LocalSet(obj));
                            g.emit(I::LocalGet(h));
                            for (i, f) in fields.iter().enumerate() {
                                g.hash_field(obj, cs, i as u32 + 1, &f.ty);
                            }
                            g.emit(I::LocalSet(h));
                            g.emit(I::End);
                        }
                        g.emit(I::LocalGet(h));
                    }
                    _ => return None,
                }
            }
            _ => return None,
        }
        g.emit(I::End);
        Some(g.finish((vec![vt], vec![ValType::I32]), format!("cairn.hash.{t}")))
    }

    pub(super) fn map_fn_body(&mut self, t: &Ty, f: MapFn) -> Option<Body> {
        let (mt, k, v) = self.map_ty(t)?;
        let kvt = self.valtype_of(&k).ok()??;
        let mv = ref_to(mt.map);
        let i32 = ValType::I32;
        let name = format!("cairn.map.{f:?}.{t}");
        let with_value = |mut sig: Vec<ValType>| {
            sig.extend(mt.value);
            sig
        };
        match f {
            MapFn::Find => {
                let mut g = FnGen::new(self, Ty::Int, false);
                g.nparams = 3;
                let [mask, pos, slot] = [(); 3].map(|()| g.new_local(i32));
                let e = g.new_local(ref_to(mt.entry));
                g.mget(mt, 0, INDEX);
                g.emit(I::ArrayLen);
                g.emit(I::I32Const(1));
                g.emit(I::I32Sub);
                g.emit(I::LocalTee(mask));
                g.emit(I::LocalGet(2));
                g.emit(I::I32And);
                g.emit(I::LocalSet(pos));
                g.emit(I::Loop(BlockType::Empty));
                g.mget(mt, 0, INDEX);
                g.emit(I::LocalGet(pos));
                g.emit(I::ArrayGet(mt.index));
                g.emit(I::LocalTee(slot));
                g.emit(I::I32Eqz);
                g.emit(I::If(BlockType::Empty));
                g.emit(I::I32Const(-1));
                g.emit(I::Return);
                g.emit(I::End);
                g.mget(mt, 0, ENTRIES);
                g.emit(I::LocalGet(slot));
                g.emit(I::I32Const(1));
                g.emit(I::I32Sub);
                g.emit(I::ArrayGet(mt.entries));
                g.emit(I::LocalSet(e));
                g.eget(mt, e, ALIVE);
                g.emit(I::If(BlockType::Empty));
                g.eget(mt, e, HASH);
                g.emit(I::LocalGet(2));
                g.emit(I::I32Eq);
                g.emit(I::If(BlockType::Empty));
                g.eget(mt, e, KEY);
                g.emit(I::LocalGet(1));
                g.equal(&k, SPAN).ok()?;
                g.emit(I::If(BlockType::Empty));
                g.emit(I::LocalGet(slot));
                g.emit(I::I32Const(1));
                g.emit(I::I32Sub);
                g.emit(I::Return);
                g.emit(I::End);
                g.emit(I::End);
                g.emit(I::End);
                g.emit(I::LocalGet(pos));
                g.emit(I::I32Const(1));
                g.emit(I::I32Add);
                g.emit(I::LocalGet(mask));
                g.emit(I::I32And);
                g.emit(I::LocalSet(pos));
                g.emit(I::Br(0));
                g.emit(I::End);
                g.emit(I::Unreachable);
                g.emit(I::End);
                Some(g.finish((vec![mv, kvt, i32], vec![i32]), name))
            }
            MapFn::Put => {
                let mut g = FnGen::new(self, Ty::Bool, false);
                g.nparams = 2 + mt.value.is_some() as u32;
                let [h, i, pos] = [(); 3].map(|()| g.new_local(i32));
                g.emit(I::LocalGet(1));
                g.hash(&k);
                g.emit(I::LocalSet(h));
                g.emit(I::LocalGet(0));
                g.emit(I::LocalGet(1));
                g.emit(I::LocalGet(h));
                g.map_fn(t, MapFn::Find);
                g.emit(I::LocalTee(i));
                g.emit(I::I32Const(0));
                g.emit(I::I32GeS);
                g.emit(I::If(BlockType::Empty));
                if mt.value.is_some() {
                    g.mget(mt, 0, ENTRIES);
                    g.emit(I::LocalGet(i));
                    g.emit(I::ArrayGet(mt.entries));
                    g.emit(I::LocalGet(2));
                    g.emit(I::StructSet {
                        struct_type_index: mt.entry,
                        field_index: VALUE,
                    });
                }
                g.emit(I::I32Const(0));
                g.emit(I::Return);
                g.emit(I::End);
                g.mget(mt, 0, USED);
                g.mget(mt, 0, ENTRIES);
                g.emit(I::ArrayLen);
                g.emit(I::I32Eq);
                g.emit(I::If(BlockType::Empty));
                g.emit(I::LocalGet(0));
                g.map_fn(t, MapFn::Grow);
                g.emit(I::End);
                g.mget(mt, 0, ENTRIES);
                g.mget(mt, 0, USED);
                g.emit(I::LocalGet(h));
                g.emit(I::LocalGet(1));
                g.emit(I::I32Const(1));
                if mt.value.is_some() {
                    g.emit(I::LocalGet(2));
                }
                g.emit(I::StructNew(mt.entry));
                g.emit(I::ArraySet(mt.entries));
                g.emit(I::LocalGet(h));
                g.emit(I::LocalSet(pos));
                g.place(mt, 0, pos, |g| {
                    g.mget(mt, 0, USED);
                    g.emit(I::I32Const(1));
                    g.emit(I::I32Add);
                });
                g.mbump(mt, 0, USED, 1);
                g.mbump(mt, 0, LIVE, 1);
                g.emit(I::I32Const(1));
                g.emit(I::End);
                Some(g.finish((with_value(vec![mv, kvt]), vec![i32]), name))
            }
            MapFn::Grow => {
                let mut g = FnGen::new(self, Ty::Void, false);
                g.nparams = 1;
                let [cap, i, j, pos] = [(); 4].map(|()| g.new_local(i32));
                let old = g.new_local(ref_to(mt.entries));
                let e = g.new_local(ref_to(mt.entry));
                // Room for twice the live entries, so at least half is free afterwards.
                g.emit(I::I32Const(4));
                g.emit(I::LocalSet(cap));
                g.emit(I::Block(BlockType::Empty));
                g.emit(I::Loop(BlockType::Empty));
                g.emit(I::LocalGet(cap));
                g.mget(mt, 0, LIVE);
                g.emit(I::I32Const(1));
                g.emit(I::I32Shl);
                g.emit(I::I32GeS);
                g.emit(I::BrIf(1));
                g.emit(I::LocalGet(cap));
                g.emit(I::I32Const(1));
                g.emit(I::I32Shl);
                g.emit(I::LocalSet(cap));
                g.emit(I::Br(0));
                g.emit(I::End);
                g.emit(I::End);
                g.mget(mt, 0, ENTRIES);
                g.emit(I::LocalSet(old));
                g.emit(I::LocalGet(0));
                g.emit(I::LocalGet(cap));
                g.emit(I::ArrayNewDefault(mt.entries));
                g.emit(I::StructSet {
                    struct_type_index: mt.map,
                    field_index: ENTRIES,
                });
                g.emit(I::LocalGet(0));
                g.emit(I::LocalGet(cap));
                g.emit(I::I32Const(1));
                g.emit(I::I32Shl);
                g.emit(I::ArrayNewDefault(mt.index));
                g.emit(I::StructSet {
                    struct_type_index: mt.map,
                    field_index: INDEX,
                });
                // Move the live entries across, in order.
                g.emit(I::Block(BlockType::Empty));
                g.emit(I::Loop(BlockType::Empty));
                g.emit(I::LocalGet(i));
                g.mget(mt, 0, USED);
                g.emit(I::I32GeS);
                g.emit(I::BrIf(1));
                g.emit(I::LocalGet(old));
                g.emit(I::LocalGet(i));
                g.emit(I::ArrayGet(mt.entries));
                g.emit(I::LocalSet(e));
                g.eget(mt, e, ALIVE);
                g.emit(I::If(BlockType::Empty));
                g.mget(mt, 0, ENTRIES);
                g.emit(I::LocalGet(j));
                g.emit(I::LocalGet(e));
                g.emit(I::ArraySet(mt.entries));
                g.eget(mt, e, HASH);
                g.emit(I::LocalSet(pos));
                g.place(mt, 0, pos, |g| {
                    g.emit(I::LocalGet(j));
                    g.emit(I::I32Const(1));
                    g.emit(I::I32Add);
                });
                g.step(j, 1);
                g.emit(I::End);
                g.step(i, 1);
                g.emit(I::Br(0));
                g.emit(I::End);
                g.emit(I::End);
                g.emit(I::LocalGet(0));
                g.emit(I::LocalGet(j));
                g.emit(I::StructSet {
                    struct_type_index: mt.map,
                    field_index: USED,
                });
                g.emit(I::End);
                Some(g.finish((vec![mv], vec![]), name))
            }
            MapFn::Remove | MapFn::Has | MapFn::Get | MapFn::At => {
                let opt = Ty::Option(Box::new(v.clone()));
                let (ret, results) = match f {
                    MapFn::Get => (opt.clone(), vec![self.valtype_of(&opt).ok()??]),
                    MapFn::At => (v.clone(), vec![mt.value?]),
                    _ => (Ty::Bool, vec![i32]),
                };
                let mut g = FnGen::new(self, ret, false);
                g.nparams = 2;
                let i = g.new_local(i32);
                g.emit(I::LocalGet(0));
                g.emit(I::LocalGet(1));
                g.emit(I::LocalGet(1));
                g.hash(&k);
                g.map_fn(t, MapFn::Find);
                g.emit(I::LocalTee(i));
                g.emit(I::I32Const(0));
                g.emit(I::I32LtS);
                g.emit(I::If(BlockType::Empty));
                match f {
                    MapFn::Get => g.none(&opt),
                    MapFn::At => {
                        g.string_const("key not found: ");
                        g.emit(I::LocalGet(1));
                        g.stringify_inside(&k).ok()?;
                        g.import(Import::Concat);
                        g.import(Import::Panic);
                        g.emit(I::Unreachable);
                    }
                    _ => g.emit(I::I32Const(0)),
                }
                if f != MapFn::At {
                    g.emit(I::Return);
                }
                g.emit(I::End);
                let entry = |g: &mut FnGen| {
                    g.mget(mt, 0, ENTRIES);
                    g.emit(I::LocalGet(i));
                    g.emit(I::ArrayGet(mt.entries));
                };
                match f {
                    MapFn::Remove => {
                        entry(&mut g);
                        g.emit(I::I32Const(0));
                        g.emit(I::StructSet {
                            struct_type_index: mt.entry,
                            field_index: ALIVE,
                        });
                        g.mbump(mt, 0, LIVE, -1);
                        g.emit(I::I32Const(1));
                    }
                    MapFn::Has => g.emit(I::I32Const(1)),
                    _ => {
                        entry(&mut g);
                        g.emit(I::StructGet {
                            struct_type_index: mt.entry,
                            field_index: VALUE,
                        });
                        if f == MapFn::Get {
                            g.some(&opt, SPAN).ok()?;
                        }
                    }
                }
                g.emit(I::End);
                Some(g.finish((vec![mv, kvt], results), name))
            }
            MapFn::Keys | MapFn::Values => {
                let (et, field) = match f {
                    MapFn::Keys => (k.clone(), KEY),
                    _ => (v.clone(), VALUE),
                };
                let out_ty = Ty::List(Box::new(et));
                let (lt, _) = self.list_ty(&out_ty)?;
                let mut g = FnGen::new(self, out_ty.clone(), false);
                g.nparams = 1;
                let out = g.new_local(ref_to(lt.list));
                g.emit(I::ArrayNewFixed {
                    array_type_index: lt.array,
                    array_size: 0,
                });
                g.emit(I::I32Const(0));
                g.emit(I::StructNew(lt.list));
                g.emit(I::LocalSet(out));
                g.each_entry(mt, 0, |g, e| {
                    g.emit(I::LocalGet(out));
                    g.eget(mt, e, field);
                    g.list_fn(&out_ty, ListFn::Add);
                    Ok(())
                })
                .ok()?;
                g.emit(I::LocalGet(out));
                g.emit(I::End);
                Some(g.finish((vec![mv], vec![ref_to(lt.list)]), name))
            }
        }
    }

    /// `(a, b) -> bool`: the same keys, each with an equal value. Order doesn't count.
    pub(super) fn map_eq_body(&mut self, t: &Ty) -> Option<Body> {
        let (mt, _, v) = self.map_ty(t)?;
        let mv = ref_to(mt.map);
        let mut g = FnGen::new(self, Ty::Bool, false);
        g.nparams = 2;
        let i = g.new_local(ValType::I32);
        g.mget(mt, 0, LIVE);
        g.mget(mt, 1, LIVE);
        g.emit(I::I32Ne);
        g.return_false_if();
        g.each_entry(mt, 0, |g, e| {
            g.emit(I::LocalGet(1));
            g.eget(mt, e, KEY);
            g.eget(mt, e, HASH);
            g.map_fn(t, MapFn::Find);
            g.emit(I::LocalTee(i));
            g.emit(I::I32Const(0));
            g.emit(I::I32LtS);
            g.return_false_if();
            if mt.value.is_some() {
                g.eget(mt, e, VALUE);
                g.mget(mt, 1, ENTRIES);
                g.emit(I::LocalGet(i));
                g.emit(I::ArrayGet(mt.entries));
                g.emit(I::StructGet {
                    struct_type_index: mt.entry,
                    field_index: VALUE,
                });
                g.equal(&v, SPAN)?;
                g.emit(I::I32Eqz);
                g.return_false_if();
            }
            Ok(())
        })
        .ok()?;
        g.emit(I::I32Const(1));
        g.emit(I::End);
        Some(g.finish((vec![mv, mv], vec![ValType::I32]), format!("cairn.eq.{t}")))
    }

    /// `(map) -> string`: `["a": 1, "b": 2]`, `[:]`, or `Set[1, 2]`.
    pub(super) fn map_str_body(&mut self, t: &Ty) -> Option<Body> {
        let (mt, k, v) = self.map_ty(t)?;
        let is_map = mt.value.is_some();
        let mut g = FnGen::new(self, Ty::Str, false);
        g.nparams = 1;
        let acc = g.new_local(ValType::EXTERNREF);
        let n = g.new_local(ValType::I32);
        g.string_const(if is_map { "[" } else { "Set[" });
        g.emit(I::LocalSet(acc));
        g.each_entry(mt, 0, |g, e| {
            g.emit(I::LocalGet(acc));
            g.emit(I::LocalGet(n));
            g.emit(I::If(BlockType::Result(ValType::EXTERNREF)));
            g.string_const(", ");
            g.emit(I::Else);
            g.string_const("");
            g.emit(I::End);
            g.import(Import::Concat);
            g.eget(mt, e, KEY);
            g.stringify_inside(&k)?;
            g.import(Import::Concat);
            if is_map {
                g.append(": ");
                g.eget(mt, e, VALUE);
                g.stringify_inside(&v)?;
                g.import(Import::Concat);
            }
            g.emit(I::LocalSet(acc));
            g.step(n, 1);
            Ok(())
        })
        .ok()?;
        g.emit(I::LocalGet(acc));
        if is_map {
            // An empty map is `[:]`.
            g.emit(I::LocalGet(n));
            g.emit(I::If(BlockType::Result(ValType::EXTERNREF)));
            g.string_const("");
            g.emit(I::Else);
            g.string_const(":");
            g.emit(I::End);
            g.import(Import::Concat);
        }
        g.append("]");
        g.emit(I::End);
        Some(g.finish(
            (vec![ref_to(mt.map)], vec![ValType::EXTERNREF]),
            format!("cairn.str.{t}"),
        ))
    }
}

impl FnGen<'_, '_> {
    /// Spreads the bits of the `int` on the stack.
    fn mix(&mut self) {
        let x = self.new_local(ValType::I32);
        self.emit(I::I32Const(0x9E37_79B1_u32 as i32));
        self.emit(I::I32Mul);
        self.emit(I::LocalTee(x));
        self.emit(I::LocalGet(x));
        self.emit(I::I32Const(15));
        self.emit(I::I32ShrU);
        self.emit(I::I32Xor);
    }

    /// Hashes the `long` on the stack.
    fn fold_long(&mut self) {
        let x = self.new_local(ValType::I64);
        self.emit(I::LocalTee(x));
        self.emit(I::LocalGet(x));
        self.emit(I::I64Const(32));
        self.emit(I::I64ShrU);
        self.emit(I::I64Xor);
        self.emit(I::I32WrapI64);
        self.mix();
    }

    /// With a hash on the stack: mixes in field `i` of the struct in local `obj`.
    fn hash_field(&mut self, obj: u32, s: u32, i: u32, ft: &Ty) {
        self.emit(I::I32Const(31));
        self.emit(I::I32Mul);
        self.emit(I::LocalGet(obj));
        self.emit(I::StructGet {
            struct_type_index: s,
            field_index: i,
        });
        self.hash(ft);
        self.emit(I::I32Add);
    }

    /// Replaces the value on the stack with its hash.
    fn hash(&mut self, t: &Ty) {
        let key = self.m.member_key(Member::Hash(t.clone()));
        self.call(key);
    }

    pub(super) fn map_fn(&mut self, t: &Ty, f: MapFn) {
        let key = self.m.member_key(Member::Map(t.clone(), f));
        self.call(key);
    }

    /// Leaves field `f` of the map in local `m`.
    fn mget(&mut self, mt: MapTy, m: u32, f: u32) {
        self.emit(I::LocalGet(m));
        self.emit(I::StructGet {
            struct_type_index: mt.map,
            field_index: f,
        });
    }

    /// Leaves field `f` of the entry in local `e`.
    fn eget(&mut self, mt: MapTy, e: u32, f: u32) {
        self.emit(I::LocalGet(e));
        self.emit(I::StructGet {
            struct_type_index: mt.entry,
            field_index: f,
        });
    }

    fn mbump(&mut self, mt: MapTy, m: u32, f: u32, by: i32) {
        self.emit(I::LocalGet(m));
        self.mget(mt, m, f);
        self.emit(I::I32Const(by));
        self.emit(I::I32Add);
        self.emit(I::StructSet {
            struct_type_index: mt.map,
            field_index: f,
        });
    }

    /// Writes `value` into the first free slot of the index of the map in local `m`,
    /// starting from the hash in local `pos`.
    fn place(&mut self, mt: MapTy, m: u32, pos: u32, value: impl FnOnce(&mut Self)) {
        let mask = self.new_local(ValType::I32);
        self.mget(mt, m, INDEX);
        self.emit(I::ArrayLen);
        self.emit(I::I32Const(1));
        self.emit(I::I32Sub);
        self.emit(I::LocalTee(mask));
        self.emit(I::LocalGet(pos));
        self.emit(I::I32And);
        self.emit(I::LocalSet(pos));
        self.emit(I::Block(BlockType::Empty));
        self.emit(I::Loop(BlockType::Empty));
        self.mget(mt, m, INDEX);
        self.emit(I::LocalGet(pos));
        self.emit(I::ArrayGet(mt.index));
        self.emit(I::I32Eqz);
        self.emit(I::BrIf(1));
        self.emit(I::LocalGet(pos));
        self.emit(I::I32Const(1));
        self.emit(I::I32Add);
        self.emit(I::LocalGet(mask));
        self.emit(I::I32And);
        self.emit(I::LocalSet(pos));
        self.emit(I::Br(0));
        self.emit(I::End);
        self.emit(I::End);
        self.mget(mt, m, INDEX);
        self.emit(I::LocalGet(pos));
        value(self);
        self.emit(I::ArraySet(mt.index));
    }

    /// Runs `body` for each live entry of the map in local `m`, in insertion order, with
    /// the entry in a local. It walks the entries as they were when it started, so the
    /// body can add to the map or remove from it.
    fn each_entry(&mut self, mt: MapTy, m: u32, body: impl FnOnce(&mut Self, u32) -> R) -> R {
        let (i, n) = (self.new_local(ValType::I32), self.new_local(ValType::I32));
        let entries = self.new_local(ref_to(mt.entries));
        let e = self.new_local(ref_to(mt.entry));
        self.mget(mt, m, ENTRIES);
        self.emit(I::LocalSet(entries));
        self.mget(mt, m, USED);
        self.emit(I::LocalSet(n));
        self.emit(I::I32Const(0));
        self.emit(I::LocalSet(i));
        self.emit(I::Block(BlockType::Empty));
        self.emit(I::Loop(BlockType::Empty));
        self.emit(I::LocalGet(i));
        self.emit(I::LocalGet(n));
        self.emit(I::I32GeS);
        self.emit(I::BrIf(1));
        self.emit(I::LocalGet(entries));
        self.emit(I::LocalGet(i));
        self.emit(I::ArrayGet(mt.entries));
        self.emit(I::LocalSet(e));
        self.step(i, 1);
        self.eget(mt, e, ALIVE);
        self.emit(I::If(BlockType::Empty));
        body(self, e)?;
        self.emit(I::End);
        self.emit(I::Br(0));
        self.emit(I::End);
        self.emit(I::End);
        Ok(())
    }

    fn map_parts(&mut self, t: &Ty, span: Span) -> R<(MapTy, Ty, Ty)> {
        self.valtype(t, span)?;
        self.m.map_ty(t).ok_or(())
    }

    /// Leaves a new, empty map or set of type `t`.
    pub(super) fn new_map(&mut self, t: &Ty, span: Span) -> R<Ty> {
        let (mt, ..) = self.map_parts(t, span)?;
        self.emit(I::I32Const(4));
        self.emit(I::ArrayNewDefault(mt.entries));
        self.emit(I::I32Const(8));
        self.emit(I::ArrayNewDefault(mt.index));
        self.emit(I::I32Const(0));
        self.emit(I::I32Const(0));
        self.emit(I::StructNew(mt.map));
        Ok(t.clone())
    }

    /// `["a": 1, "b": 2]` and `[:]`.
    pub(super) fn map_lit(&mut self, entries: &[(Expr, Expr)], t: &Ty, span: Span) -> R<Ty> {
        if !matches!(t, Ty::Map(..)) || !super::objects::is_concrete(t) {
            return self.unsupported("a map whose key and value types aren't known", 2, span);
        }
        let (mt, k, v) = self.map_parts(t, span)?;
        self.new_map(t, span)?;
        let m = self.new_local(ref_to(mt.map));
        self.emit(I::LocalSet(m));
        for (key, value) in entries {
            self.emit(I::LocalGet(m));
            if self.expr_as(key, &k)? == Ty::Never || self.expr_as(value, &v)? == Ty::Never {
                return Ok(Ty::Never);
            }
            self.map_fn(t, MapFn::Put);
            self.emit(I::Drop);
        }
        self.emit(I::LocalGet(m));
        Ok(t.clone())
    }

    /// `map.Count`, `map.IsEmpty`, `map.Keys`, `map.Values`, and the first two on a set.
    pub(super) fn map_property(&mut self, base: &Expr, bt: &Ty, name: &Ident) -> R<Ty> {
        let (mt, k, v) = self.map_parts(bt, base.span)?;
        let is_map = mt.value.is_some();
        let list = |t: Ty| Ty::List(Box::new(t));
        let (f, ret) = match name.name.as_str() {
            "Count" => (None, Ty::Int),
            "IsEmpty" => (None, Ty::Bool),
            "Keys" if is_map => (Some(MapFn::Keys), list(k)),
            "Values" if is_map => (Some(MapFn::Values), list(v)),
            other => return self.unsupported(&format!("`.{other}` here"), 2, name.span),
        };
        self.valtype(&ret, name.span)?;
        if self.expr_as(base, bt)? == Ty::Never {
            return Ok(Ty::Never);
        }
        match f {
            Some(f) => self.map_fn(bt, f),
            None => {
                self.emit(I::StructGet {
                    struct_type_index: mt.map,
                    field_index: LIVE,
                });
                if ret == Ty::Bool {
                    self.emit(I::I32Eqz);
                }
            }
        }
        Ok(ret)
    }

    /// A method of a map or a set.
    pub(super) fn map_call(
        &mut self,
        base: &Expr,
        bt: &Ty,
        name: &Ident,
        args: &[Arg],
        span: Span,
    ) -> R<Ty> {
        let (mt, k, v) = self.map_parts(bt, base.span)?;
        let is_map = mt.value.is_some();
        let (f, ret) = match (name.name.as_str(), is_map) {
            ("Get", true) => (MapFn::Get, Ty::Option(Box::new(v))),
            ("ContainsKey", true) | ("Contains", false) => (MapFn::Has, Ty::Bool),
            ("Remove", _) => (MapFn::Remove, Ty::Bool),
            ("Add", false) => (MapFn::Put, Ty::Bool),
            ("ToList", false) => (MapFn::Keys, Ty::List(Box::new(k.clone()))),
            ("Clear", _) if args.is_empty() => {
                // A cleared map is a new one's insides.
                if self.expr_as(base, bt)? == Ty::Never {
                    return Ok(Ty::Never);
                }
                let m = self.new_local(ref_to(mt.map));
                self.emit(I::LocalSet(m));
                // A loop that's part-way through this map sees its entries as removed.
                self.each_entry(mt, m, |g, e| {
                    g.emit(I::LocalGet(e));
                    g.emit(I::I32Const(0));
                    g.emit(I::StructSet {
                        struct_type_index: mt.entry,
                        field_index: ALIVE,
                    });
                    Ok(())
                })?;
                for (field, make) in [(ENTRIES, mt.entries), (INDEX, mt.index)] {
                    self.emit(I::LocalGet(m));
                    self.emit(I::I32Const(if field == ENTRIES { 4 } else { 8 }));
                    self.emit(I::ArrayNewDefault(make));
                    self.emit(I::StructSet {
                        struct_type_index: mt.map,
                        field_index: field,
                    });
                }
                for field in [USED, LIVE] {
                    self.emit(I::LocalGet(m));
                    self.emit(I::I32Const(0));
                    self.emit(I::StructSet {
                        struct_type_index: mt.map,
                        field_index: field,
                    });
                }
                return Ok(Ty::Void);
            }
            (other, _) => return self.unsupported(&format!("`.{other}` here"), 2, name.span),
        };
        let wants_key = f != MapFn::Keys;
        if args.len() != wants_key as usize {
            return Err(());
        }
        self.valtype(&ret, span)?;
        if self.expr_as(base, bt)? == Ty::Never {
            return Ok(Ty::Never);
        }
        if wants_key && self.expr_as(&args[0].value, &k)? == Ty::Never {
            return Ok(Ty::Never);
        }
        self.map_fn(bt, f);
        Ok(ret)
    }

    /// `map[key]`: the value, or a panic if the key is missing.
    pub(super) fn map_index(&mut self, base: &Expr, key: &Expr, bt: &Ty) -> R<Ty> {
        let (_, k, v) = self.map_parts(bt, base.span)?;
        if self.expr_as(base, bt)? == Ty::Never || self.expr_as(key, &k)? == Ty::Never {
            return Ok(Ty::Never);
        }
        self.map_fn(bt, MapFn::At);
        Ok(v)
    }

    /// `map[key]` as the target of an assignment.
    pub(super) fn map_target(&mut self, base: &Expr, key: &Expr, bt: &Ty) -> R<(Var, Ty)> {
        let (mt, k, v) = self.map_parts(bt, base.span)?;
        let kvt = self.vt(&k).ok_or(())?;
        self.expr_as(base, bt)?;
        let map = self.new_local(ref_to(mt.map));
        self.emit(I::LocalSet(map));
        self.expr_as(key, &k)?;
        let key = self.new_local(kvt);
        self.emit(I::LocalSet(key));
        Ok((
            Var::Entry {
                map,
                key,
                map_ty: bt.clone(),
                ty: v.clone(),
            },
            v,
        ))
    }

    pub(super) fn entry_get(&mut self, map: u32, key: u32, map_ty: &Ty) {
        self.emit(I::LocalGet(map));
        self.emit(I::LocalGet(key));
        self.map_fn(map_ty, MapFn::At);
    }

    /// Stores the value on the stack under the key.
    pub(super) fn entry_set(&mut self, map: u32, key: u32, map_ty: &Ty, ty: &Ty) {
        let Some(vt) = self.vt(ty) else { return };
        let tmp = self.new_local(vt);
        self.emit(I::LocalSet(tmp));
        self.emit(I::LocalGet(map));
        self.emit(I::LocalGet(key));
        self.emit(I::LocalGet(tmp));
        self.map_fn(map_ty, MapFn::Put);
        self.emit(I::Drop);
    }

    /// `list.ToSet()`.
    pub(super) fn list_to_set(&mut self, base: &Expr, bt: &Ty, span: Span) -> R<Ty> {
        let Ty::List(e) = bt else { return Err(()) };
        let set_ty = Ty::Set(e.clone());
        let (mt, ..) = self.map_parts(&set_ty, span)?;
        let (lt, _) = self.m.list_ty(bt).ok_or(())?;
        if self.expr_as(base, bt)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let l = self.new_local(ref_to(lt.list));
        self.emit(I::LocalSet(l));
        self.new_map(&set_ty, span)?;
        let set = self.new_local(ref_to(mt.map));
        self.emit(I::LocalSet(set));
        let i = self.new_local(ValType::I32);
        self.each(lt, l, i, |g| {
            g.emit(I::LocalGet(set));
            g.arr(lt, l);
            g.emit(I::LocalGet(i));
            g.emit(I::ArrayGet(lt.array));
            g.map_fn(&set_ty, MapFn::Put);
            g.emit(I::Drop);
            Ok(())
        })?;
        self.emit(I::LocalGet(set));
        Ok(set_ty)
    }

    /// `foreach ((k, v) in map)` and `foreach (x in set)`, in insertion order.
    pub(super) fn foreach_map(&mut self, pat: &Pattern, iter: &Expr, body: &Expr) -> R {
        let t = self.ty(iter);
        let (mt, k, v) = self.map_parts(&t, iter.span)?;
        let elem = if mt.value.is_some() {
            Ty::Tuple(vec![k.clone(), v.clone()])
        } else {
            k.clone()
        };
        let Some(evt) = self.valtype(&elem, iter.span)? else {
            return Err(());
        };
        if self.expr_as(iter, &t)? == Ty::Never {
            return Ok(());
        }
        let (i, n) = (self.new_local(ValType::I32), self.new_local(ValType::I32));
        let entries = self.new_local(ref_to(mt.entries));
        let e = self.new_local(ref_to(mt.entry));
        let m = self.new_local(ref_to(mt.map));
        self.emit(I::LocalSet(m));
        self.mget(mt, m, ENTRIES);
        self.emit(I::LocalSet(entries));
        self.mget(mt, m, USED);
        self.emit(I::LocalSet(n));
        self.emit(I::I32Const(0));
        self.emit(I::LocalSet(i));
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Break);
        self.emit(I::Loop(BlockType::Empty));
        self.labels.push(Label::Plain);
        self.emit(I::LocalGet(i));
        self.emit(I::LocalGet(n));
        self.emit(I::I32GeS);
        self.emit(I::BrIf(1));
        self.emit(I::LocalGet(entries));
        self.emit(I::LocalGet(i));
        self.emit(I::ArrayGet(mt.entries));
        self.emit(I::LocalSet(e));
        self.step(i, 1);
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Continue);
        // An entry removed since the loop started is skipped.
        self.eget(mt, e, ALIVE);
        self.emit(I::I32Eqz);
        self.emit(I::BrIf(0));
        self.scopes.push(HashMap::new());
        let x = self.new_local(evt);
        self.eget(mt, e, KEY);
        if mt.value.is_some() {
            self.eget(mt, e, VALUE);
            let tuple = self.m.struct_index(&elem);
            self.emit(I::StructNew(tuple));
        }
        self.emit(I::LocalSet(x));
        let mut binds = Vec::new();
        let r = self.pattern(pat, x, &elem, None, &mut binds).and_then(|_| {
            self.bind_all(binds);
            self.expr_as(body, &Ty::Void)
        });
        self.scopes.pop();
        r?;
        self.labels.pop();
        self.emit(I::End);
        self.emit(I::Br(0));
        self.labels.pop();
        self.emit(I::End);
        self.labels.pop();
        self.emit(I::End);
        Ok(())
    }
}
