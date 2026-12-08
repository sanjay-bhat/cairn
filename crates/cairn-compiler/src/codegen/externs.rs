//! What an `extern`'s values travel as (decision 0069). A compound value crosses between
//! the module and the loader in a plain form: a list or a tuple as an array of its items, a
//! record as an array of its fields in order, an enum with no data as its case's number,
//! `None` as `undefined`, and a `Result` as `[tag, value]`. The functions here take a value
//! apart into that form and build one back; the loader turns the form into the shapes
//! chapter 7 promises, and back, checking every value once as it comes in (decision 0068).
//! The descriptors in the `cairn.externs` section tell it which is which.

use super::objects::Member;
use super::runtime::Import;
use super::{Body, FnGen, Gen};
use crate::check::symbols::DefKind;
use crate::check::ty::Ty;
use crate::diag::Span;
use std::collections::BTreeMap;
use wasm_encoder::{BlockType, Instruction as I, ValType};

/// A string as JSON writes it.
pub(super) fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Gen<'_> {
    /// How a value of `t` crosses, for the loader: `"int"`, `{"list":...}`, `{"rec":"Order"}`
    /// with the record's fields in `types`. `Err` names the part that can't cross in this
    /// cut (maps, enums with data, functions, `Bytes`, classes).
    pub(super) fn js_desc(
        &mut self,
        t: &Ty,
        types: &mut BTreeMap<String, String>,
    ) -> Result<String, Ty> {
        Ok(match t {
            Ty::Int => "\"int\"".into(),
            Ty::Byte => "\"byte\"".into(),
            Ty::Long => "\"long\"".into(),
            Ty::Float => "\"float\"".into(),
            Ty::Double => "\"double\"".into(),
            Ty::Bool => "\"bool\"".into(),
            Ty::Str => "\"string\"".into(),
            Ty::Void => "\"void\"".into(),
            // `undefined` is `None`, so an option inside an option can't be told apart.
            Ty::Option(x) if matches!(**x, Ty::Option(_)) => return Err(t.clone()),
            Ty::Option(x) => format!("{{\"opt\":{}}}", self.js_desc(x, types)?),
            Ty::List(x) => format!("{{\"list\":{}}}", self.js_desc(x, types)?),
            Ty::Tuple(xs) => {
                let parts: Result<Vec<String>, Ty> =
                    xs.iter().map(|x| self.js_desc(x, types)).collect();
                format!("{{\"tuple\":[{}]}}", parts?.join(","))
            }
            Ty::Result(a, b) => format!(
                "{{\"res\":[{},{}]}}",
                self.js_desc(a, types)?,
                self.js_desc(b, types)?
            ),
            Ty::Named(n, args) if args.is_empty() => {
                let Some(def) = self.def_of(t) else {
                    return Err(t.clone());
                };
                let key = json_str(n);
                match def.kind {
                    DefKind::Record => {
                        if !types.contains_key(n) {
                            // Taken before its fields, so a field can be the record itself.
                            types.insert(n.clone(), String::new());
                            let mut fields = Vec::new();
                            for f in &def.fields {
                                fields.push(format!(
                                    "[{},{}]",
                                    json_str(&f.name),
                                    self.js_desc(&f.ty, types)?
                                ));
                            }
                            types.insert(
                                n.clone(),
                                format!("{{\"fields\":[{}]}}", fields.join(",")),
                            );
                        }
                        format!("{{\"rec\":{key}}}")
                    }
                    DefKind::Enum if def.cases.iter().all(|c| c.fields.is_none()) => {
                        let cases: Vec<String> =
                            def.cases.iter().map(|c| json_str(&c.name)).collect();
                        types.insert(n.clone(), format!("{{\"cases\":[{}]}}", cases.join(",")));
                        format!("{{\"enum\":{key}}}")
                    }
                    _ => return Err(t.clone()),
                }
            }
            _ => return Err(t.clone()),
        })
    }

    /// `(value) -> externref`: a compound value in the plain form.
    pub(super) fn plain_out_body(&mut self, t: &Ty) -> Option<Body> {
        let mut g = FnGen::new(self, Ty::Void, false);
        let vt = g.vt(t)?;
        g.nparams = 1;
        let span = Span::new(0, 0);
        match t {
            Ty::Option(x) => {
                g.has_value(t, 0);
                g.emit(I::If(BlockType::Result(ValType::EXTERNREF)));
                g.held(t, 0, 0, span).ok()?;
                g.plain_out(x);
                g.emit(I::Else);
                g.import(Import::JsUndefined);
                g.emit(I::End);
            }
            Ty::Result(a, b) => {
                let base = g.m.struct_index(t);
                let arr = g.new_local(ValType::EXTERNREF);
                g.import(Import::JsArray);
                g.emit(I::LocalSet(arr));
                g.emit(I::LocalGet(arr));
                g.emit(I::LocalGet(0));
                g.emit(I::StructGet {
                    struct_type_index: base,
                    field_index: 0,
                });
                g.import(Import::JsFromI32);
                g.import(Import::JsPush);
                g.emit(I::LocalGet(arr));
                g.has_value(t, 0);
                g.emit(I::If(BlockType::Result(ValType::EXTERNREF)));
                for (k, held) in [(0, a), (1, b)] {
                    if k == 1 {
                        g.emit(I::Else);
                    }
                    if **held == Ty::Void {
                        g.import(Import::JsUndefined);
                    } else {
                        g.held(t, 0, k, span).ok()?;
                        g.plain_out(held);
                    }
                }
                g.emit(I::End);
                g.import(Import::JsPush);
                g.emit(I::LocalGet(arr));
            }
            Ty::List(x) => {
                let (lt, _) = g.m.list_ty(t)?;
                let arr = g.new_local(ValType::EXTERNREF);
                let i = g.new_local(ValType::I32);
                g.import(Import::JsArray);
                g.emit(I::LocalSet(arr));
                g.emit(I::Block(BlockType::Empty));
                g.emit(I::Loop(BlockType::Empty));
                g.emit(I::LocalGet(i));
                g.emit(I::LocalGet(0));
                g.emit(I::StructGet {
                    struct_type_index: lt.list,
                    field_index: 1,
                });
                g.emit(I::I32GeS);
                g.emit(I::BrIf(1));
                g.emit(I::LocalGet(arr));
                g.emit(I::LocalGet(0));
                g.emit(I::StructGet {
                    struct_type_index: lt.list,
                    field_index: 0,
                });
                g.emit(I::LocalGet(i));
                g.emit(I::ArrayGet(lt.array));
                g.plain_out(x);
                g.import(Import::JsPush);
                g.emit(I::LocalGet(i));
                g.emit(I::I32Const(1));
                g.emit(I::I32Add);
                g.emit(I::LocalSet(i));
                g.emit(I::Br(0));
                g.emit(I::End);
                g.emit(I::End);
                g.emit(I::LocalGet(arr));
            }
            Ty::Tuple(_) | Ty::Named(..) => {
                let def = g.m.def_of(t);
                let enumeration = def.as_ref().is_some_and(|d| d.kind == DefKind::Enum);
                let s = g.m.struct_index(t);
                if enumeration {
                    g.emit(I::LocalGet(0));
                    g.emit(I::StructGet {
                        struct_type_index: s,
                        field_index: 0,
                    });
                    g.import(Import::JsFromI32);
                } else {
                    let fields: Vec<Ty> = match t {
                        Ty::Tuple(ts) => ts.clone(),
                        _ => def?.fields.iter().map(|f| f.ty.clone()).collect(),
                    };
                    let arr = g.new_local(ValType::EXTERNREF);
                    g.import(Import::JsArray);
                    g.emit(I::LocalSet(arr));
                    for (k, ft) in fields.iter().enumerate() {
                        g.emit(I::LocalGet(arr));
                        g.emit(I::LocalGet(0));
                        g.emit(I::StructGet {
                            struct_type_index: s,
                            field_index: k as u32,
                        });
                        g.plain_out(ft);
                        g.import(Import::JsPush);
                    }
                    g.emit(I::LocalGet(arr));
                }
            }
            _ => return None,
        }
        g.code.push(I::End);
        Some(g.finish((vec![vt], vec![ValType::EXTERNREF]), format!("to_js {t}")))
    }

    /// `(externref) -> value`: a compound value built from the plain form, which the loader
    /// has checked, so every part is what the type says.
    pub(super) fn plain_in_body(&mut self, t: &Ty) -> Option<Body> {
        let mut g = FnGen::new(self, Ty::Void, false);
        let vt = g.vt(t)?;
        g.nparams = 1;
        let span = Span::new(0, 0);
        match t {
            Ty::Option(x) => {
                g.emit(I::LocalGet(0));
                g.import(Import::JsIsUndefined);
                g.emit(I::If(BlockType::Result(vt)));
                g.none(t);
                g.emit(I::Else);
                g.emit(I::LocalGet(0));
                g.plain_in(x);
                g.some(t, span).ok()?;
                g.emit(I::End);
            }
            Ty::Result(a, b) => {
                g.emit(I::LocalGet(0));
                g.emit(I::I32Const(0));
                g.import(Import::JsAt);
                g.import(Import::JsToI32);
                g.emit(I::I32Eqz);
                g.emit(I::If(BlockType::Result(vt)));
                for (k, held) in [(0usize, a), (1, b)] {
                    if k == 1 {
                        g.emit(I::Else);
                    }
                    if **held == Ty::Void {
                        let cs = g.case_struct(t, k, span).ok()?;
                        g.emit(I::I32Const(k as i32));
                        g.emit(I::StructNew(cs));
                    } else {
                        g.emit(I::LocalGet(0));
                        g.emit(I::I32Const(1));
                        g.import(Import::JsAt);
                        g.plain_in(held);
                        g.wrap_case(t, k, held, span).ok()?;
                    }
                }
                g.emit(I::End);
            }
            Ty::List(x) => {
                let (lt, _) = g.m.list_ty(t)?;
                let n = g.new_local(ValType::I32);
                let i = g.new_local(ValType::I32);
                let a = g.new_local(super::objects::ref_to(lt.array));
                g.emit(I::LocalGet(0));
                g.import(Import::JsLen);
                g.emit(I::LocalTee(n));
                g.emit(I::ArrayNewDefault(lt.array));
                g.emit(I::LocalSet(a));
                g.emit(I::Block(BlockType::Empty));
                g.emit(I::Loop(BlockType::Empty));
                g.emit(I::LocalGet(i));
                g.emit(I::LocalGet(n));
                g.emit(I::I32GeS);
                g.emit(I::BrIf(1));
                g.emit(I::LocalGet(a));
                g.emit(I::LocalGet(i));
                g.emit(I::LocalGet(0));
                g.emit(I::LocalGet(i));
                g.import(Import::JsAt);
                g.plain_in(x);
                g.emit(I::ArraySet(lt.array));
                g.emit(I::LocalGet(i));
                g.emit(I::I32Const(1));
                g.emit(I::I32Add);
                g.emit(I::LocalSet(i));
                g.emit(I::Br(0));
                g.emit(I::End);
                g.emit(I::End);
                g.emit(I::LocalGet(a));
                g.emit(I::LocalGet(n));
                g.emit(I::StructNew(lt.list));
            }
            Ty::Tuple(_) | Ty::Named(..) => {
                let def = g.m.def_of(t);
                let enumeration = def.as_ref().is_some_and(|d| d.kind == DefKind::Enum);
                let s = g.m.struct_index(t);
                if enumeration {
                    g.emit(I::LocalGet(0));
                    g.import(Import::JsToI32);
                    g.emit(I::StructNew(s));
                } else {
                    let fields: Vec<Ty> = match t {
                        Ty::Tuple(ts) => ts.clone(),
                        _ => def?.fields.iter().map(|f| f.ty.clone()).collect(),
                    };
                    for (k, ft) in fields.iter().enumerate() {
                        g.emit(I::LocalGet(0));
                        g.emit(I::I32Const(k as i32));
                        g.import(Import::JsAt);
                        g.plain_in(ft);
                    }
                    g.emit(I::StructNew(s));
                }
            }
            _ => return None,
        }
        g.code.push(I::End);
        Some(g.finish((vec![ValType::EXTERNREF], vec![vt]), format!("from_js {t}")))
    }
}

impl FnGen<'_, '_> {
    /// With a value of `t` on the stack: leaves it in the plain form, as an `externref`.
    pub(super) fn plain_out(&mut self, t: &Ty) {
        match t {
            Ty::Int | Ty::Byte => self.import(Import::JsFromI32),
            Ty::Long => self.import(Import::JsFromI64),
            Ty::Float => {
                self.emit(I::F64PromoteF32);
                self.import(Import::JsFromF64);
            }
            Ty::Double => self.import(Import::JsFromF64),
            Ty::Bool => self.import(Import::JsFromBool),
            Ty::Str => {}
            _ => {
                let key = self.m.member_key(Member::ToJs(t.clone()));
                self.call(key);
            }
        }
    }

    /// With a plain form on the stack, checked by the loader: leaves the value of `t`.
    pub(super) fn plain_in(&mut self, t: &Ty) {
        match t {
            Ty::Int | Ty::Byte => self.import(Import::JsToI32),
            Ty::Long => self.import(Import::JsToI64),
            Ty::Float => {
                self.import(Import::JsToF64);
                self.emit(I::F32DemoteF64);
            }
            Ty::Double => self.import(Import::JsToF64),
            Ty::Bool => self.import(Import::JsToBool),
            Ty::Str => {}
            _ => {
                let key = self.m.member_key(Member::FromJs(t.clone()));
                self.call(key);
            }
        }
    }
}
