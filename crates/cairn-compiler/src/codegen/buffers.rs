//! `Buffer<T>` and `Bytes` in linear memory (decisions 0003 and 0022).
//!
//! A buffer is a GC struct holding where its numbers start in the module's linear memory,
//! how many there are, and which kind they are. The numbers themselves are outside the
//! collector's reach, so JavaScript can look at them as a typed array without a copy.
//!
//! Memory comes from a small allocator kept in that same memory: blocks are powers of two
//! (16 bytes and up), each size has a list of freed blocks, and a block that no list has
//! is cut from the end, growing the memory when needed. The first 128 bytes hold the 32
//! list heads and the word after them the end of the used part.
//!
//! A buffer's block goes back to its list when the buffer is freed: by `Free()`, or by
//! the host when the collector drops the struct (the loader registers each one with a
//! `FinalizationRegistry`). A freed buffer has no memory and no length, so every use of
//! it afterwards fails the bounds check and panics.

use super::lists::ListTy;
use super::objects::{ref_to, GcDef, GcKey, Member};
use super::runtime::Import;
use super::{Body, FnGen, FuncKey, Gen, Label, Var, R};
use crate::check::ty::Ty;
use crate::diag::Span;
use crate::syntax::ast::*;
use std::collections::HashMap;
use wasm_encoder::{BlockType, FieldType, Instruction as I, MemArg, StorageType, ValType};

const SPAN: Span = Span { start: 0, end: 0 };

/// A function of the buffer runtime. The ones that depend on the element type are made
/// once per type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum BufFn {
    /// `(bytes) -> address`: a zeroed block.
    Alloc,
    /// `(address, bytes)`: gives a block back.
    Release,
    /// `(size) -> address`: more memory at the end.
    Extend,
    /// `(length) -> buffer`
    New,
    Free,
    /// `(index, length, address)`: panics, saying whether the buffer was freed.
    IndexPanic,
    SlicePanic,
    Fill,
    Slice,
    CopyFrom,
    ToList,
    FromList,
    /// `(string) -> Bytes`: its UTF-8.
    FromText,
    /// `(Bytes) -> string?`: `None` if the bytes aren't UTF-8.
    ToText,
    /// `(Bytes) -> string`: what isn't UTF-8 read as U+FFFD (`Host.TextLossy`).
    ToTextLossy,
    // For the host: where a buffer is, how long, and of what.
    Ptr,
    Len,
    Kind,
}

// The buffer struct's fields.
const PTR: u32 = 0;
const LEN: u32 = 1;
const KIND: u32 = 2;

/// Where the allocator keeps the end of the used memory, the list of large freed blocks,
/// and where blocks start.
const TOP: i32 = 128;
const LARGE: i32 = 132;
const HEAP: i32 = 256;
/// Blocks up to this size are powers of two; larger ones are whole pages.
const SMALL_MAX: i32 = 1 << 16;
/// The largest buffer, in bytes: what a 32-bit memory can hold, less a little room.
const MAX_BYTES: u32 = 0xFFE0_0000;

/// A word at an offset from the address on the stack.
fn at(offset: u64) -> MemArg {
    MemArg { offset, ..word() }
}

fn word() -> MemArg {
    MemArg {
        offset: 0,
        align: 2,
        target: wasm_encoder::MemArgTarget::Memory(0),
        ordering: None,
    }
}

/// How a buffer's element type is stored: its number for the host, log2 of its size, and
/// its Wasm type.
fn kind(t: &Ty) -> Option<(i32, u32, ValType)> {
    Some(match t {
        Ty::Byte => (0, 0, ValType::I32),
        Ty::Int => (1, 2, ValType::I32),
        Ty::Long => (2, 3, ValType::I64),
        Ty::Float => (3, 2, ValType::F32),
        Ty::Double => (4, 3, ValType::F64),
        _ => return None,
    })
}

fn buffer_fields() -> Vec<FieldType> {
    let field = |mutable| FieldType {
        element_type: StorageType::Val(ValType::I32),
        mutable,
    };
    vec![field(true), field(true), field(false)]
}

fn elem_of(t: &Ty) -> Option<Ty> {
    match t {
        Ty::Buffer(e) => Some((**e).clone()),
        _ => None,
    }
}

impl Gen<'_> {
    /// The struct every buffer type starts from: an address, a length and a kind. Asking
    /// for it gives the module a memory and the functions the host needs.
    fn buffer_base(&mut self) -> u32 {
        if let Some(Ok(i)) = self.gc_ids.get(&GcKey::Buffer) {
            return *i;
        }
        let idx = self.gc.len() as u32;
        self.gc.push(GcDef {
            fields: buffer_fields(),
            is_final: false,
            supertype: None,
            func: None,
            array: false,
        });
        self.gc_ids.insert(GcKey::Buffer, Ok(idx));
        self.uses_memory = true;
        let bytes = Ty::Buffer(Box::new(Ty::Byte));
        for (name, f, t) in [
            ("cairn.buffer_ptr", BufFn::Ptr, Ty::Void),
            ("cairn.buffer_len", BufFn::Len, Ty::Void),
            ("cairn.buffer_kind", BufFn::Kind, Ty::Void),
            ("cairn.release", BufFn::Release, Ty::Void),
            ("cairn.bytes_new", BufFn::New, bytes),
        ] {
            let key = self.member_key(Member::Buf(f, t));
            self.func(key);
            self.host_exports.push((name.to_string(), key));
        }
        idx
    }

    /// The struct type of a `Buffer<T>`. Each element type has its own, a subtype of the
    /// common one with nothing added, so that the engine itself refuses a `Bytes` where a
    /// `Buffer<double>` is wanted, including when the host passes one in.
    pub(super) fn buffer_type(&mut self, elem: &Ty) -> Result<u32, Ty> {
        if kind(elem).is_none() {
            return Err(Ty::Buffer(Box::new(elem.clone())));
        }
        let key = GcKey::BufferOf(elem.clone());
        if let Some(Ok(i)) = self.gc_ids.get(&key) {
            return Ok(*i);
        }
        let base = self.buffer_base();
        let idx = self.gc.len() as u32;
        self.gc.push(GcDef {
            fields: buffer_fields(),
            is_final: true,
            supertype: Some(base),
            func: None,
            array: false,
        });
        self.gc_ids.insert(key, Ok(idx));
        Ok(idx)
    }

    pub(super) fn buf_fn_body(&mut self, f: BufFn, t: &Ty) -> Option<Body> {
        let i32 = ValType::I32;
        let elem = elem_of(t);
        // A function for one element type works on that type's struct; one for every
        // buffer, on the struct they all start from.
        let b = match &elem {
            Some(e) => self.buffer_type(e).ok()?,
            None => self.buffer_base(),
        };
        let bv = ref_to(b);
        let name = match &elem {
            Some(_) => format!("cairn.buffer.{f:?}.{t}"),
            None => format!("cairn.buffer.{f:?}"),
        };
        let mut g = FnGen::new(self, Ty::Void, false);
        let sig: (Vec<ValType>, Vec<ValType>) = match f {
            BufFn::Alloc => {
                g.nparams = 1;
                let [c, size, ptr, link, cur, block] = [(); 6].map(|()| g.new_local(i32));
                g.emit(I::LocalGet(0));
                g.emit(I::I32Const(MAX_BYTES as i32));
                g.emit(I::I32GtU);
                g.panic_if("a buffer can't be larger than 4 GB");
                g.emit(I::LocalGet(0));
                g.emit(I::I32Const(SMALL_MAX));
                g.emit(I::I32LeU);
                g.emit(I::If(BlockType::Empty));
                // A small block: a power of two, from the list for its size if it has one.
                g.class_of(0, c);
                g.emit(I::I32Const(1));
                g.emit(I::LocalGet(c));
                g.emit(I::I32Shl);
                g.emit(I::LocalSet(size));
                g.head(c);
                g.emit(I::I32Load(word()));
                g.emit(I::LocalTee(ptr));
                g.emit(I::If(BlockType::Empty));
                // Its first word is the next block in the list.
                g.head(c);
                g.emit(I::LocalGet(ptr));
                g.emit(I::I32Load(word()));
                g.emit(I::I32Store(word()));
                g.emit(I::End);
                g.emit(I::Else);
                // A large block: whole pages, from the first freed block that's big enough.
                // What's left of that block stays in the list.
                g.page_round(0, size);
                g.emit(I::I32Const(LARGE));
                g.emit(I::LocalSet(link));
                g.emit(I::Block(BlockType::Empty));
                g.emit(I::Loop(BlockType::Empty));
                g.emit(I::LocalGet(link));
                g.emit(I::I32Load(word()));
                g.emit(I::LocalTee(cur));
                g.emit(I::I32Eqz);
                g.emit(I::BrIf(1));
                g.emit(I::LocalGet(cur));
                g.emit(I::I32Load(at(4)));
                g.emit(I::LocalTee(block));
                g.emit(I::LocalGet(size));
                g.emit(I::I32GeU);
                g.emit(I::If(BlockType::Empty));
                g.emit(I::LocalGet(block));
                g.emit(I::LocalGet(size));
                g.emit(I::I32Eq);
                g.emit(I::If(BlockType::Empty));
                g.emit(I::LocalGet(link));
                g.emit(I::LocalGet(cur));
                g.emit(I::I32Load(word()));
                g.emit(I::I32Store(word()));
                g.emit(I::Else);
                // The rest of the block: its link, its size, and the list points at it.
                g.emit(I::LocalGet(cur));
                g.emit(I::LocalGet(size));
                g.emit(I::I32Add);
                g.emit(I::LocalGet(cur));
                g.emit(I::I32Load(word()));
                g.emit(I::I32Store(word()));
                g.emit(I::LocalGet(cur));
                g.emit(I::LocalGet(size));
                g.emit(I::I32Add);
                g.emit(I::LocalGet(block));
                g.emit(I::LocalGet(size));
                g.emit(I::I32Sub);
                g.emit(I::I32Store(at(4)));
                g.emit(I::LocalGet(link));
                g.emit(I::LocalGet(cur));
                g.emit(I::LocalGet(size));
                g.emit(I::I32Add);
                g.emit(I::I32Store(word()));
                g.emit(I::End);
                g.emit(I::LocalGet(cur));
                g.emit(I::LocalSet(ptr));
                g.emit(I::Br(2));
                g.emit(I::End);
                g.emit(I::LocalGet(cur));
                g.emit(I::LocalSet(link));
                g.emit(I::Br(0));
                g.emit(I::End);
                g.emit(I::End);
                g.emit(I::End);
                // Nothing freed fits: cut the block from the end of the memory.
                g.emit(I::LocalGet(ptr));
                g.emit(I::I32Eqz);
                g.emit(I::If(BlockType::Empty));
                g.emit(I::LocalGet(size));
                g.buf_fn(BufFn::Extend, &Ty::Void);
                g.emit(I::LocalSet(ptr));
                g.emit(I::End);
                g.emit(I::LocalGet(ptr));
                g.emit(I::I32Const(0));
                g.emit(I::LocalGet(size));
                g.emit(I::MemoryFill(0));
                g.emit(I::LocalGet(ptr));
                (vec![i32], vec![i32])
            }
            BufFn::Extend => {
                // `(size) -> address`: a block at the end of the used memory, growing the
                // memory if it has to.
                g.nparams = 1;
                let top = g.new_local(i32);
                let (need, have) = (g.new_local(ValType::I64), g.new_local(ValType::I64));
                g.emit(I::I32Const(TOP));
                g.emit(I::I32Load(word()));
                g.emit(I::LocalTee(top));
                g.emit(I::I32Eqz);
                g.emit(I::If(BlockType::Empty));
                g.emit(I::I32Const(HEAP));
                g.emit(I::LocalSet(top));
                g.emit(I::End);
                g.emit(I::LocalGet(top));
                g.emit(I::I64ExtendI32U);
                g.emit(I::LocalGet(0));
                g.emit(I::I64ExtendI32U);
                g.emit(I::I64Add);
                g.emit(I::LocalSet(need));
                g.emit(I::MemorySize(0));
                g.emit(I::I64ExtendI32U);
                g.emit(I::I64Const(16));
                g.emit(I::I64Shl);
                g.emit(I::LocalSet(have));
                // Wasm memory stops at 4 GB; stay a page short so addresses fit 32 bits.
                g.emit(I::LocalGet(need));
                g.emit(I::I64Const(0xFFFF_0000));
                g.emit(I::I64GtU);
                g.panic_if("out of memory for buffers");
                g.emit(I::LocalGet(need));
                g.emit(I::LocalGet(have));
                g.emit(I::I64GtU);
                g.emit(I::If(BlockType::Empty));
                g.emit(I::LocalGet(need));
                g.emit(I::LocalGet(have));
                g.emit(I::I64Sub);
                g.emit(I::I64Const(65535));
                g.emit(I::I64Add);
                g.emit(I::I64Const(16));
                g.emit(I::I64ShrU);
                g.emit(I::I32WrapI64);
                g.emit(I::MemoryGrow(0));
                g.emit(I::I32Const(-1));
                g.emit(I::I32Eq);
                g.panic_if("out of memory for buffers");
                g.emit(I::End);
                g.emit(I::I32Const(TOP));
                g.emit(I::LocalGet(need));
                g.emit(I::I32WrapI64);
                g.emit(I::I32Store(word()));
                g.emit(I::LocalGet(top));
                (vec![i32], vec![i32])
            }
            BufFn::Release => {
                g.nparams = 2;
                let [c, size, link, cur, next] = [(); 5].map(|()| g.new_local(i32));
                g.emit(I::LocalGet(1));
                g.emit(I::I32Const(SMALL_MAX));
                g.emit(I::I32LeU);
                g.emit(I::If(BlockType::Empty));
                g.class_of(1, c);
                g.emit(I::LocalGet(0));
                g.head(c);
                g.emit(I::I32Load(word()));
                g.emit(I::I32Store(word()));
                g.head(c);
                g.emit(I::LocalGet(0));
                g.emit(I::I32Store(word()));
                g.emit(I::Else);
                // The large list is in address order, so a freed block can join the ones
                // on either side of it and big blocks come back together.
                g.page_round(1, size);
                g.emit(I::I32Const(LARGE));
                g.emit(I::LocalSet(link));
                g.emit(I::Block(BlockType::Empty));
                g.emit(I::Loop(BlockType::Empty));
                g.emit(I::LocalGet(link));
                g.emit(I::I32Load(word()));
                g.emit(I::LocalTee(cur));
                g.emit(I::I32Eqz);
                g.emit(I::BrIf(1));
                g.emit(I::LocalGet(cur));
                g.emit(I::LocalGet(0));
                g.emit(I::I32GeU);
                g.emit(I::BrIf(1));
                g.emit(I::LocalGet(cur));
                g.emit(I::LocalSet(link));
                g.emit(I::Br(0));
                g.emit(I::End);
                g.emit(I::End);
                // Join the block after it, if they touch.
                g.emit(I::LocalGet(cur));
                g.emit(I::LocalSet(next));
                g.emit(I::LocalGet(cur));
                g.emit(I::If(BlockType::Empty));
                g.emit(I::LocalGet(0));
                g.emit(I::LocalGet(size));
                g.emit(I::I32Add);
                g.emit(I::LocalGet(cur));
                g.emit(I::I32Eq);
                g.emit(I::If(BlockType::Empty));
                g.emit(I::LocalGet(size));
                g.emit(I::LocalGet(cur));
                g.emit(I::I32Load(at(4)));
                g.emit(I::I32Add);
                g.emit(I::LocalSet(size));
                g.emit(I::LocalGet(cur));
                g.emit(I::I32Load(word()));
                g.emit(I::LocalSet(next));
                g.emit(I::End);
                g.emit(I::End);
                // Join the block before it, if there is one and they touch; else link in.
                g.emit(I::LocalGet(link));
                g.emit(I::I32Const(LARGE));
                g.emit(I::I32Ne);
                g.emit(I::If(BlockType::Result(i32)));
                g.emit(I::LocalGet(link));
                g.emit(I::LocalGet(link));
                g.emit(I::I32Load(at(4)));
                g.emit(I::I32Add);
                g.emit(I::LocalGet(0));
                g.emit(I::I32Eq);
                g.emit(I::Else);
                g.emit(I::I32Const(0));
                g.emit(I::End);
                g.emit(I::If(BlockType::Empty));
                g.emit(I::LocalGet(link));
                g.emit(I::LocalGet(link));
                g.emit(I::I32Load(at(4)));
                g.emit(I::LocalGet(size));
                g.emit(I::I32Add);
                g.emit(I::I32Store(at(4)));
                g.emit(I::LocalGet(link));
                g.emit(I::LocalGet(next));
                g.emit(I::I32Store(word()));
                g.emit(I::Else);
                g.emit(I::LocalGet(0));
                g.emit(I::LocalGet(next));
                g.emit(I::I32Store(word()));
                g.emit(I::LocalGet(0));
                g.emit(I::LocalGet(size));
                g.emit(I::I32Store(at(4)));
                g.emit(I::LocalGet(link));
                g.emit(I::LocalGet(0));
                g.emit(I::I32Store(word()));
                g.emit(I::End);
                g.emit(I::End);
                (vec![i32, i32], vec![])
            }
            BufFn::New => {
                let (k, shift, _) = kind(&elem?)?;
                g.nparams = 1;
                let (ptr, bytes) = (g.new_local(i32), g.new_local(i32));
                let s = g.new_local(bv);
                // A negative length is none: an empty buffer (decision 0041).
                g.emit(I::LocalGet(0));
                g.emit(I::I32Const(0));
                g.emit(I::LocalGet(0));
                g.emit(I::I32Const(0));
                g.emit(I::I32GtS);
                g.emit(I::Select);
                g.emit(I::LocalSet(0));
                g.emit(I::LocalGet(0));
                g.emit(I::I32Const((MAX_BYTES >> shift) as i32));
                g.emit(I::I32GtU);
                g.panic_if("a buffer can't be larger than 4 GB");
                g.emit(I::LocalGet(0));
                g.emit(I::I32Const(shift as i32));
                g.emit(I::I32Shl);
                g.emit(I::LocalTee(bytes));
                g.buf_fn(BufFn::Alloc, &Ty::Void);
                g.emit(I::LocalTee(ptr));
                g.emit(I::LocalGet(0));
                g.emit(I::I32Const(k));
                g.emit(I::StructNew(b));
                g.emit(I::LocalTee(s));
                // The host gives the block back when the collector drops the struct.
                g.emit(I::LocalGet(ptr));
                g.emit(I::LocalGet(bytes));
                g.import(Import::Track);
                g.emit(I::LocalGet(s));
                (vec![i32], vec![bv])
            }
            BufFn::Free => {
                g.nparams = 1;
                let shift = g.new_local(i32);
                g.field(b, 0, PTR);
                g.emit(I::If(BlockType::Empty));
                g.emit(I::LocalGet(0));
                g.import(Import::Untrack);
                // The size of an element, from its kind: 1, 4, 8, 4, 8 bytes.
                g.emit(I::I32Const(0x32320));
                g.field(b, 0, KIND);
                g.emit(I::I32Const(2));
                g.emit(I::I32Shl);
                g.emit(I::I32ShrU);
                g.emit(I::I32Const(15));
                g.emit(I::I32And);
                g.emit(I::LocalSet(shift));
                g.field(b, 0, PTR);
                g.field(b, 0, LEN);
                g.emit(I::LocalGet(shift));
                g.emit(I::I32Shl);
                g.buf_fn(BufFn::Release, &Ty::Void);
                for field in [PTR, LEN] {
                    g.emit(I::LocalGet(0));
                    g.emit(I::I32Const(0));
                    g.emit(I::StructSet {
                        struct_type_index: b,
                        field_index: field,
                    });
                }
                g.emit(I::End);
                (vec![bv], vec![])
            }
            BufFn::IndexPanic | BufFn::SlicePanic => {
                let slice = f == BufFn::SlicePanic;
                g.nparams = if slice { 4 } else { 3 };
                let (len, ptr) = (g.nparams - 2, g.nparams - 1);
                g.emit(I::LocalGet(ptr));
                g.emit(I::I32Eqz);
                g.panic_if("this buffer was freed");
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
                g.append(" is out of range for a buffer of ");
                g.emit(I::LocalGet(len));
                g.import(Import::IntToString);
                g.import(Import::Concat);
                g.import(Import::Panic);
                g.emit(I::Unreachable);
                (vec![i32; g.nparams as usize], vec![])
            }
            BufFn::Fill => {
                let e = elem?;
                let (_, _, evt) = kind(&e)?;
                g.nparams = 2;
                let i = g.new_local(i32);
                g.buf_each(b, 0, i, |g| {
                    g.address(b, 0, i, &e);
                    g.emit(I::LocalGet(1));
                    g.store(&e);
                    Ok(())
                })
                .ok()?;
                (vec![bv, evt], vec![])
            }
            BufFn::Slice => {
                let e = elem?;
                let (_, shift, _) = kind(&e)?;
                g.nparams = 3;
                let out = g.new_local(bv);
                g.emit(I::LocalGet(1));
                g.emit(I::I32Const(0));
                g.emit(I::I32LtS);
                g.emit(I::LocalGet(1));
                g.emit(I::LocalGet(2));
                g.emit(I::I32GtS);
                g.emit(I::I32Or);
                g.emit(I::LocalGet(2));
                g.field(b, 0, LEN);
                g.emit(I::I32GtS);
                g.emit(I::I32Or);
                g.emit(I::If(BlockType::Empty));
                g.emit(I::LocalGet(1));
                g.emit(I::LocalGet(2));
                g.field(b, 0, LEN);
                g.field(b, 0, PTR);
                g.buf_fn(BufFn::SlicePanic, &Ty::Void);
                g.emit(I::Unreachable);
                g.emit(I::End);
                g.emit(I::LocalGet(2));
                g.emit(I::LocalGet(1));
                g.emit(I::I32Sub);
                g.buf_fn(BufFn::New, t);
                g.emit(I::LocalSet(out));
                g.field(b, out, PTR);
                g.field(b, 0, PTR);
                g.emit(I::LocalGet(1));
                g.emit(I::I32Const(shift as i32));
                g.emit(I::I32Shl);
                g.emit(I::I32Add);
                g.emit(I::LocalGet(2));
                g.emit(I::LocalGet(1));
                g.emit(I::I32Sub);
                g.emit(I::I32Const(shift as i32));
                g.emit(I::I32Shl);
                g.emit(I::MemoryCopy {
                    src_mem: 0,
                    dst_mem: 0,
                });
                g.emit(I::LocalGet(out));
                (vec![bv, i32, i32], vec![bv])
            }
            // Copies what fits, and says how many that was: an argument with a harmless
            // answer gets it (decision 0041).
            BufFn::CopyFrom => {
                let (_, shift, _) = kind(&elem?)?;
                g.nparams = 2;
                let n = g.new_local(i32);
                g.field(b, 1, LEN);
                g.field(b, 0, LEN);
                g.field(b, 1, LEN);
                g.field(b, 0, LEN);
                g.emit(I::I32LtU);
                g.emit(I::Select);
                g.emit(I::LocalSet(n));
                g.field(b, 0, PTR);
                g.field(b, 1, PTR);
                g.emit(I::LocalGet(n));
                g.emit(I::I32Const(shift as i32));
                g.emit(I::I32Shl);
                g.emit(I::MemoryCopy {
                    src_mem: 0,
                    dst_mem: 0,
                });
                g.emit(I::LocalGet(n));
                (vec![bv, bv], vec![i32])
            }
            BufFn::ToList => {
                let e = elem?;
                let list_ty = Ty::List(Box::new(e.clone()));
                let (lt, _): (ListTy, Ty) = g.m.list_ty(&list_ty)?;
                g.nparams = 1;
                let i = g.new_local(i32);
                let arr = g.new_local(ref_to(lt.array));
                g.field(b, 0, LEN);
                g.emit(I::ArrayNewDefault(lt.array));
                g.emit(I::LocalSet(arr));
                g.buf_each(b, 0, i, |g| {
                    g.emit(I::LocalGet(arr));
                    g.emit(I::LocalGet(i));
                    g.address(b, 0, i, &e);
                    g.load(&e);
                    g.emit(I::ArraySet(lt.array));
                    Ok(())
                })
                .ok()?;
                g.emit(I::LocalGet(arr));
                g.field(b, 0, LEN);
                g.emit(I::StructNew(lt.list));
                (vec![bv], vec![ref_to(lt.list)])
            }
            BufFn::FromList => {
                let e = elem?;
                let list_ty = Ty::List(Box::new(e.clone()));
                let (lt, _): (ListTy, Ty) = g.m.list_ty(&list_ty)?;
                g.nparams = 1;
                let i = g.new_local(i32);
                let out = g.new_local(bv);
                g.count(lt, 0);
                g.buf_fn(BufFn::New, t);
                g.emit(I::LocalSet(out));
                g.buf_each(b, out, i, |g| {
                    g.address(b, out, i, &e);
                    g.arr(lt, 0);
                    g.emit(I::LocalGet(i));
                    g.emit(I::ArrayGet(lt.array));
                    g.store(&e);
                    Ok(())
                })
                .ok()?;
                g.emit(I::LocalGet(out));
                (vec![ref_to(lt.list)], vec![bv])
            }
            BufFn::FromText => {
                g.nparams = 1;
                let out = g.new_local(bv);
                g.emit(I::LocalGet(0));
                g.import(Import::Utf8Length);
                g.buf_fn(BufFn::New, t);
                g.emit(I::LocalSet(out));
                g.emit(I::LocalGet(0));
                g.field(b, out, PTR);
                g.import(Import::Utf8Write);
                g.emit(I::LocalGet(out));
                (vec![ValType::EXTERNREF], vec![bv])
            }
            BufFn::ToText => {
                let opt = Ty::Option(Box::new(Ty::Str));
                let ovt = g.m.valtype_of(&opt).ok()??;
                g.nparams = 1;
                let s = g.new_local(ValType::EXTERNREF);
                g.field(b, 0, PTR);
                g.field(b, 0, LEN);
                g.import(Import::Utf8Read);
                g.emit(I::LocalTee(s));
                g.emit(I::RefIsNull);
                g.emit(I::If(BlockType::Result(ovt)));
                g.none(&opt);
                g.emit(I::Else);
                g.emit(I::LocalGet(s));
                g.some(&opt, SPAN).ok()?;
                g.emit(I::End);
                (vec![bv], vec![ovt])
            }
            BufFn::ToTextLossy => {
                g.nparams = 1;
                g.field(b, 0, PTR);
                g.field(b, 0, LEN);
                g.import(Import::HostTextLossy);
                let s = g.m.valtype_of(&Ty::Str).ok()??;
                (vec![bv], vec![s])
            }
            BufFn::Ptr | BufFn::Len | BufFn::Kind => {
                g.nparams = 1;
                g.field(
                    b,
                    0,
                    match f {
                        BufFn::Ptr => PTR,
                        BufFn::Len => LEN,
                        _ => KIND,
                    },
                );
                (vec![bv], vec![i32])
            }
        };
        g.emit(I::End);
        Some(g.finish(sig, name))
    }

    /// `(a, b) -> bool`: the same length and the same numbers.
    pub(super) fn buffer_eq_body(&mut self, t: &Ty) -> Option<Body> {
        let e = elem_of(t)?;
        let b = self.buffer_type(&e).ok()?;
        let mut g = FnGen::new(self, Ty::Bool, false);
        g.nparams = 2;
        let i = g.new_local(ValType::I32);
        g.field(b, 0, LEN);
        g.field(b, 1, LEN);
        g.emit(I::I32Ne);
        g.return_false_if();
        g.buf_each(b, 0, i, |g| {
            for buf in [0, 1] {
                g.address(b, buf, i, &e);
                g.load(&e);
            }
            g.equal(&e, SPAN)?;
            g.emit(I::I32Eqz);
            g.return_false_if();
            Ok(())
        })
        .ok()?;
        g.emit(I::I32Const(1));
        g.emit(I::End);
        Some(g.finish(
            (vec![ref_to(b), ref_to(b)], vec![ValType::I32]),
            format!("cairn.eq.{t}"),
        ))
    }

    /// `(buffer) -> string`: `Bytes[1, 2, 3]` or `Buffer[1.5, 2]`.
    pub(super) fn buffer_str_body(&mut self, t: &Ty) -> Option<Body> {
        let e = elem_of(t)?;
        let b = self.buffer_type(&e).ok()?;
        let mut g = FnGen::new(self, Ty::Str, false);
        g.nparams = 1;
        let i = g.new_local(ValType::I32);
        let acc = g.new_local(ValType::EXTERNREF);
        g.string_const(if e == Ty::Byte { "Bytes[" } else { "Buffer[" });
        g.emit(I::LocalSet(acc));
        g.buf_each(b, 0, i, |g| {
            g.emit(I::LocalGet(acc));
            g.emit(I::LocalGet(i));
            g.emit(I::If(BlockType::Result(ValType::EXTERNREF)));
            g.string_const(", ");
            g.emit(I::Else);
            g.string_const("");
            g.emit(I::End);
            g.import(Import::Concat);
            g.address(b, 0, i, &e);
            g.load(&e);
            g.stringify(&e, SPAN)?;
            g.import(Import::Concat);
            g.emit(I::LocalSet(acc));
            Ok(())
        })
        .ok()?;
        g.emit(I::LocalGet(acc));
        g.append("]");
        g.emit(I::End);
        Some(g.finish(
            (vec![ref_to(b)], vec![ValType::EXTERNREF]),
            format!("cairn.str.{t}"),
        ))
    }
}

impl FnGen<'_, '_> {
    pub(super) fn buf_fn(&mut self, f: BufFn, t: &Ty) {
        let key = self.m.member_key(Member::Buf(f, t.clone()));
        self.call(key);
    }

    /// With a `bool` on the stack: panics with `message` if it's true.
    fn panic_if(&mut self, message: &str) {
        self.emit(I::If(BlockType::Empty));
        self.string_const(message);
        self.import(Import::Panic);
        self.emit(I::Unreachable);
        self.emit(I::End);
    }

    /// Which list a block of the size in local `bytes` belongs to, into local `c`: the
    /// power of two that holds it, 16 bytes at least.
    fn class_of(&mut self, bytes: u32, c: u32) {
        self.emit(I::I32Const(32));
        self.emit(I::LocalGet(bytes));
        self.emit(I::I32Const(16));
        self.emit(I::LocalGet(bytes));
        self.emit(I::I32Const(16));
        self.emit(I::I32GtU);
        self.emit(I::Select);
        self.emit(I::I32Const(1));
        self.emit(I::I32Sub);
        self.emit(I::I32Clz);
        self.emit(I::I32Sub);
        self.emit(I::LocalSet(c));
    }

    /// The size in local `bytes` rounded up to whole pages, into local `size`.
    fn page_round(&mut self, bytes: u32, size: u32) {
        self.emit(I::LocalGet(bytes));
        self.emit(I::I32Const(65535));
        self.emit(I::I32Add);
        self.emit(I::I32Const(-65536));
        self.emit(I::I32And);
        self.emit(I::LocalSet(size));
    }

    /// Leaves the address of the list head for the class in local `c`.
    fn head(&mut self, c: u32) {
        self.emit(I::LocalGet(c));
        self.emit(I::I32Const(2));
        self.emit(I::I32Shl);
    }

    /// Leaves field `f` of the buffer in local `buf`.
    fn field(&mut self, b: u32, buf: u32, f: u32) {
        self.emit(I::LocalGet(buf));
        self.emit(I::StructGet {
            struct_type_index: b,
            field_index: f,
        });
    }

    /// Leaves the address of element `i` (a local) of the buffer in local `buf`.
    fn address(&mut self, b: u32, buf: u32, i: u32, e: &Ty) {
        let shift = kind(e).map_or(0, |k| k.1);
        self.field(b, buf, PTR);
        self.emit(I::LocalGet(i));
        if shift > 0 {
            self.emit(I::I32Const(shift as i32));
            self.emit(I::I32Shl);
        }
        self.emit(I::I32Add);
    }

    fn mem(e: &Ty) -> MemArg {
        MemArg {
            offset: 0,
            align: kind(e).map_or(0, |k| k.1),
            target: wasm_encoder::MemArgTarget::Memory(0),
            ordering: None,
        }
    }

    /// Replaces the address on the stack with the number there.
    fn load(&mut self, e: &Ty) {
        let m = Self::mem(e);
        self.emit(match e {
            Ty::Byte => I::I32Load8U(m),
            Ty::Long => I::I64Load(m),
            Ty::Float => I::F32Load(m),
            Ty::Double => I::F64Load(m),
            _ => I::I32Load(m),
        });
    }

    /// Stores the number on the stack at the address under it.
    fn store(&mut self, e: &Ty) {
        let m = Self::mem(e);
        self.emit(match e {
            Ty::Byte => I::I32Store8(m),
            Ty::Long => I::I64Store(m),
            Ty::Float => I::F32Store(m),
            Ty::Double => I::F64Store(m),
            _ => I::I32Store(m),
        });
    }

    /// Runs `body` with local `i` going over the buffer in local `buf`.
    fn buf_each(&mut self, b: u32, buf: u32, i: u32, body: impl FnOnce(&mut Self) -> R) -> R {
        self.emit(I::I32Const(0));
        self.emit(I::LocalSet(i));
        self.emit(I::Block(BlockType::Empty));
        self.emit(I::Loop(BlockType::Empty));
        self.emit(I::LocalGet(i));
        self.field(b, buf, LEN);
        self.emit(I::I32GeU);
        self.emit(I::BrIf(1));
        body(self)?;
        self.step(i, 1);
        self.emit(I::Br(0));
        self.emit(I::End);
        self.emit(I::End);
        Ok(())
    }

    fn buffer_parts(&mut self, t: &Ty, span: Span) -> R<(u32, Ty)> {
        self.valtype(t, span)?;
        let e = elem_of(t).ok_or(())?;
        let b = self.m.buffer_type(&e).map_err(|_| ())?;
        Ok((b, e))
    }

    /// `Bytes(n)` and `Buffer<T>(n)`: `n` zeros.
    pub(super) fn new_buffer(&mut self, t: &Ty, length: &Expr, span: Span) -> R<Ty> {
        self.buffer_parts(t, span)?;
        if self.expr_as(length, &Ty::Int)? == Ty::Never {
            return Ok(Ty::Never);
        }
        self.buf_fn(BufFn::New, t);
        Ok(t.clone())
    }

    /// `buffer.Count` and `buffer.IsEmpty`.
    /// A local for a buffer made in the middle of an expression (`text.ToBytes()[0]`,
    /// `bytes[2..6].ToText()`), which nothing else can reach, so it is freed as soon as it
    /// has been read. Left to the collector it holds its block of the module's memory until
    /// the collector next runs, and the memory grows meanwhile and never shrinks.
    /// A panic on the way leaves it to the collector, as it does a `let`'s.
    fn temporary(&mut self, base: &Expr, b: u32) -> Option<u32> {
        self.makes_buffer(base).then(|| self.new_local(ref_to(b)))
    }

    /// The buffer is on the stack: keeps it for `done_with`.
    fn keep(&mut self, temp: Option<u32>) {
        if let Some(local) = temp {
            self.emit(I::LocalTee(local));
        }
    }

    fn done_with(&mut self, temp: Option<u32>) {
        if let Some(local) = temp {
            self.emit(I::LocalGet(local));
            self.buf_fn(BufFn::Free, &Ty::Void);
        }
    }

    pub(super) fn buffer_property(&mut self, base: &Expr, bt: &Ty, name: &Ident) -> R<Ty> {
        let (b, _) = self.buffer_parts(bt, base.span)?;
        let is_empty = match name.name.as_str() {
            "Count" => false,
            "IsEmpty" => true,
            other => return self.unsupported(&format!("`Buffer.{other}`"), 2, name.span),
        };
        // `text.ToBytes().Count` is how long the text is in UTF-8, which the host says
        // with no buffer made. The buffer would be one nothing else can reach, with no
        // block to end at, so it was left to the collector, which is slow to give its
        // memory back: a quarter of a large request's time in decision 0064's benchmark.
        if let ExprKind::Call { callee, args } = &base.kind {
            if let ExprKind::Field {
                base: text,
                name: method,
            } = &callee.kind
            {
                if method.name == "ToBytes" && args.is_empty() && self.ty(text) == Ty::Str {
                    if self.expr_as(text, &Ty::Str)? == Ty::Never {
                        return Ok(Ty::Never);
                    }
                    self.import(Import::Utf8Count);
                    if is_empty {
                        self.emit(I::I32Eqz);
                        return Ok(Ty::Bool);
                    }
                    return Ok(Ty::Int);
                }
            }
        }
        let temp = self.temporary(base, b);
        if self.expr_as(base, bt)? == Ty::Never {
            return Ok(Ty::Never);
        }
        self.keep(temp);
        self.emit(I::StructGet {
            struct_type_index: b,
            field_index: LEN,
        });
        self.done_with(temp);
        if is_empty {
            self.emit(I::I32Eqz);
            return Ok(Ty::Bool);
        }
        Ok(Ty::Int)
    }

    /// A method of a buffer.
    pub(super) fn buffer_call(
        &mut self,
        base: &Expr,
        bt: &Ty,
        name: &Ident,
        args: &[Arg],
        span: Span,
    ) -> R<Ty> {
        let (b, e) = self.buffer_parts(bt, base.span)?;
        let (f, params, ret): (BufFn, Vec<Ty>, Ty) = match name.name.as_str() {
            "Fill" => (BufFn::Fill, vec![e.clone()], Ty::Void),
            "CopyFrom" => (BufFn::CopyFrom, vec![bt.clone()], Ty::Int),
            "Get" if args.len() == 1 => return self.buffer_get_opt(base, &args[0].value, span),
            "ToList" => (BufFn::ToList, vec![], Ty::List(Box::new(e.clone()))),
            "Free" => (BufFn::Free, vec![], Ty::Void),
            "ToText" if e == Ty::Byte => (BufFn::ToText, vec![], Ty::Option(Box::new(Ty::Str))),
            "Slice" if args.len() == 1 => return self.buffer_slice(base, bt, &args[0].value),
            other => return self.unsupported(&format!("`Buffer.{other}`"), 2, name.span),
        };
        if args.len() != params.len() {
            return Err(());
        }
        self.valtype(&ret, span)?;
        // What these hand back is a copy, so a buffer made only to be read by one is done
        // with after the call.
        let temp = match f {
            BufFn::ToList | BufFn::ToText => self.temporary(base, b),
            _ => None,
        };
        if self.expr_as(base, bt)? == Ty::Never {
            return Ok(Ty::Never);
        }
        self.keep(temp);
        let mut from = None;
        for (a, p) in args.iter().zip(&params) {
            if self.expr_as(&a.value, p)? == Ty::Never {
                return Ok(Ty::Never);
            }
            // `into.CopyFrom(text.ToBytes())`.
            if matches!(f, BufFn::CopyFrom) {
                from = self.temporary(&a.value, b);
                self.keep(from);
            }
        }
        // `Free` is the same code for every element type.
        let key_ty = match f {
            BufFn::Free => Ty::Void,
            _ => bt.clone(),
        };
        self.buf_fn(f, &key_ty);
        self.done_with(temp);
        self.done_with(from);
        Ok(ret)
    }

    pub(super) fn buffer_slice(&mut self, base: &Expr, bt: &Ty, range: &Expr) -> R<Ty> {
        let (b, _) = self.buffer_parts(bt, base.span)?;
        if self.expr_as(base, bt)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let buf = self.new_local(ref_to(b));
        self.emit(I::LocalTee(buf));
        if !self.slice_bounds(range, |g| g.field(b, buf, LEN))? {
            return Ok(Ty::Never);
        }
        self.buf_fn(BufFn::Slice, bt);
        // A slice is a copy, so a buffer made only to be cut from is done with.
        if self.makes_buffer(base) {
            self.done_with(Some(buf));
        }
        Ok(bt.clone())
    }

    /// Panics unless the index in local `i` is inside the buffer in local `buf`.
    fn buffer_check(&mut self, b: u32, buf: u32, i: u32) {
        self.emit(I::LocalGet(i));
        self.field(b, buf, LEN);
        self.emit(I::I32GeU);
        self.emit(I::If(BlockType::Empty));
        self.emit(I::LocalGet(i));
        self.field(b, buf, LEN);
        self.field(b, buf, PTR);
        self.buf_fn(BufFn::IndexPanic, &Ty::Void);
        self.emit(I::Unreachable);
        self.emit(I::End);
    }

    /// Evaluates the buffer and the index into locals.
    fn buffer_place(&mut self, base: &Expr, index: &Expr) -> R<(u32, Ty, u32, u32)> {
        let bt = self.ty(base);
        let (b, e) = self.buffer_parts(&bt, base.span)?;
        self.expr_as(base, &bt)?;
        let buf = self.new_local(ref_to(b));
        self.emit(I::LocalSet(buf));
        self.expr_as(index, &Ty::Int)?;
        let i = self.new_local(ValType::I32);
        self.emit(I::LocalSet(i));
        Ok((b, e, buf, i))
    }

    /// `buffer[i]` and `buffer[a..b]`.
    pub(super) fn buffer_index(&mut self, base: &Expr, index: &Expr) -> R<Ty> {
        if matches!(index.kind, ExprKind::Range { .. }) {
            let bt = self.ty(base);
            return self.buffer_slice(base, &bt, index);
        }
        let (b, e, buf, i) = self.buffer_place(base, index)?;
        self.buffer_get(b, buf, i, &e);
        if self.makes_buffer(base) {
            self.done_with(Some(buf));
        }
        Ok(e)
    }

    /// `buffer[i]` as the target of an assignment.
    pub(super) fn buffer_target(&mut self, base: &Expr, index: &Expr) -> R<(Var, Ty)> {
        let (b, e, buf, i) = self.buffer_place(base, index)?;
        Ok((
            Var::BufElem {
                buf,
                index: i,
                b,
                ty: e.clone(),
            },
            e,
        ))
    }

    /// `buffer.Get(i)`: the element, or `None` out of range (decision 0041).
    fn buffer_get_opt(&mut self, base: &Expr, index: &Expr, span: Span) -> R<Ty> {
        let bt = self.ty(base);
        let (_, e) = self.buffer_parts(&bt, base.span)?;
        let opt = Ty::Option(Box::new(e.clone()));
        let Some(ovt) = self.valtype(&opt, span)? else {
            return Err(());
        };
        let (b, e, buf, i) = self.buffer_place(base, index)?;
        self.emit(I::LocalGet(i));
        self.field(b, buf, LEN);
        self.emit(I::I32LtU);
        self.emit(I::If(BlockType::Result(ovt)));
        self.address(b, buf, i, &e);
        self.load(&e);
        self.some(&opt, span)?;
        self.emit(I::Else);
        self.none(&opt);
        self.emit(I::End);
        if self.makes_buffer(base) {
            self.done_with(Some(buf));
        }
        Ok(opt)
    }

    pub(super) fn buffer_get(&mut self, b: u32, buf: u32, i: u32, e: &Ty) {
        self.buffer_check(b, buf, i);
        self.address(b, buf, i, e);
        self.load(e);
    }

    /// Stores the number on the stack.
    pub(super) fn buffer_set(&mut self, b: u32, buf: u32, i: u32, e: &Ty) {
        let Some((_, _, vt)) = kind(e) else { return };
        let tmp = self.new_local(vt);
        self.emit(I::LocalSet(tmp));
        self.buffer_check(b, buf, i);
        self.address(b, buf, i, e);
        self.emit(I::LocalGet(tmp));
        self.store(e);
    }

    /// `list.ToBuffer()` and `text.ToBytes()`: the value is on the stack.
    pub(super) fn make_buffer(&mut self, f: BufFn, elem: &Ty, span: Span) -> R<Ty> {
        let t = Ty::Buffer(Box::new(elem.clone()));
        self.buffer_parts(&t, span)?;
        self.buf_fn(f, &t);
        Ok(t)
    }

    /// `foreach (x in buffer)`.
    pub(super) fn foreach_buffer(&mut self, pat: &Pattern, iter: &Expr, body: &Expr) -> R {
        let t = self.ty(iter);
        let (b, e) = self.buffer_parts(&t, iter.span)?;
        let Some((_, _, evt)) = kind(&e) else {
            return Err(());
        };
        if self.expr_as(iter, &t)? == Ty::Never {
            return Ok(());
        }
        let buf = self.new_local(ref_to(b));
        self.emit(I::LocalSet(buf));
        // `foreach (b in text.ToBytes())`: the loop is all that reads it, so it is freed
        // when the loop ends, and by a `return` or an outer loop's `break` on its way out.
        let temp = self.makes_buffer(iter);
        if temp {
            self.scoped
                .push((buf, self.scopes.len(), self.labels.len()));
        }
        let i = self.new_local(ValType::I32);
        self.emit(I::I32Const(0));
        self.emit(I::LocalSet(i));
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Break);
        self.emit(I::Loop(BlockType::Empty));
        self.labels.push(Label::Plain);
        self.emit(I::LocalGet(i));
        self.field(b, buf, LEN);
        self.emit(I::I32GeU);
        self.emit(I::BrIf(1));
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Continue);
        self.scopes.push(HashMap::new());
        let x = self.new_local(evt);
        self.address(b, buf, i, &e);
        self.load(&e);
        self.emit(I::LocalSet(x));
        let mut binds = Vec::new();
        let r = self.pattern(pat, x, &e, None, &mut binds).and_then(|_| {
            self.bind_all(binds);
            self.expr_as(body, &Ty::Void)
        });
        self.scopes.pop();
        self.scoped.retain(|s| s.0 != buf);
        r?;
        self.labels.pop();
        self.emit(I::End);
        self.step(i, 1);
        self.emit(I::Br(0));
        self.labels.pop();
        self.emit(I::End);
        self.labels.pop();
        self.emit(I::End);
        if temp {
            self.done_with(Some(buf));
        }
        Ok(())
    }
}

/// The key of the `(FuncKey, name)` the host can call.
pub(super) type HostExport = (String, FuncKey);
