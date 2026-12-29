//! What an `extern`'s values travel as (decision 0069). A compound value crosses between
//! the module and the loader in a plain form: a list or a tuple as an array of its items, a
//! record as an array of its fields in order, an enum with no data as its case's number,
//! `None` as `undefined`, and a `Result` as `[tag, value]`. The functions here take a value
//! apart into that form and build one back; the loader turns the form into the shapes
//! chapter 7 promises, and back, checking every value once as it comes in (decision 0068).
//! The descriptors in the `cairn.externs` section tell it which is which.

use super::maps::MapFn;
use super::objects::Member;
use super::runtime::Import;
use super::{Body, FnGen, Gen};
use crate::check::symbols::DefKind;
use crate::check::ty::Ty;
use crate::diag::Span;
use std::collections::{BTreeMap, HashSet};
use wasm_encoder::{BlockType, HeapType, Instruction as I, ValType};

/// A map's key and value types, or a set's key type and no value.
fn map_parts_of(t: &Ty) -> (Ty, Option<Ty>) {
    match t {
        Ty::Map(k, v) => ((**k).clone(), Some((**v).clone())),
        Ty::Set(k) => ((**k).clone(), None),
        _ => (Ty::Void, None),
    }
}

/// A type's key in the table of descriptions: its full name, and its arguments' in full.
fn full_key(t: &Ty) -> String {
    match t {
        Ty::Named(n, args) if args.is_empty() => n.clone(),
        Ty::Named(n, args) => {
            let args: Vec<String> = args.iter().map(full_key).collect();
            format!("{n}<{}>", args.join(", "))
        }
        _ => format!("{t:?}"),
    }
}

/// A type as a message about a value names it: without its namespace, `Box<Item>`.
fn short(t: &Ty) -> String {
    match t {
        Ty::Named(n, args) => {
            let base = n.rsplit('.').next().unwrap_or(n);
            if args.is_empty() {
                base.to_string()
            } else {
                let args: Vec<String> = args.iter().map(short).collect();
                format!("{base}<{}>", args.join(", "))
            }
        }
        _ => t.to_string(),
    }
}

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
            // To and from a database, its nanoseconds (`db.rs`).
            Ty::Named(..) if self.storing && self.is_instant(t) => "\"long\"".into(),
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
            // A copy each way (decision 0068): the module's memory is never shared with
            // what a binding calls.
            Ty::Buffer(x) if **x == Ty::Byte => "\"bytes\"".into(),
            // A JavaScript `Map` or `Set` where JavaScript compares the key as Cairn does,
            // and otherwise an array of pairs or of items (chapter 7).
            Ty::Map(k, v) => format!(
                "{{\"map\":[{},{}],\"keyed\":{}}}",
                self.js_desc(k, types)?,
                self.js_desc(v, types)?,
                self.keyed(k)
            ),
            Ty::Set(k) => format!(
                "{{\"set\":{},\"keyed\":{}}}",
                self.js_desc(k, types)?,
                self.keyed(k)
            ),
            // A property left out is `Keep`, `null` is `Clear`, a value is `Set` (decision 0072).
            Ty::Named(n, args)
                if n == crate::check::symbols::PATCH && self.builtin_patch && args.len() == 1 =>
            {
                format!("{{\"patch\":{}}}", self.js_desc(&args[0], types)?)
            }
            // A `JsValue` is any value at all, unchecked (decision 0085).
            Ty::Named(n, a)
                if n == crate::check::symbols::JS_VALUE && a.is_empty() && self.is_host(t) =>
            {
                "\"any\"".into()
            }
            // A host object crosses as itself, checked to be an object, and an instance of the
            // constructor its class names where it names one (decision 0085).
            Ty::Named(n, _) if self.is_host(t) => {
                if !types.contains_key(n) {
                    let host = self.syms.hosts.get(n).cloned().unwrap_or_default();
                    let ctor = match (&host.js, &host.module) {
                        (Some(js), m) => format!(
                            ",\"js\":{},\"module\":{}",
                            json_str(js),
                            json_str(m.as_deref().unwrap_or(""))
                        ),
                        _ => String::new(),
                    };
                    types.insert(
                        n.clone(),
                        format!("{{\"name\":{}{ctor}}}", json_str(&short(t))),
                    );
                }
                format!("{{\"host\":{}}}", json_str(n))
            }
            // An opaque type, a class or an interface's value crosses as a handle: the
            // object itself, which JavaScript can hold and hand back and never read or make
            // (decisions 0040 and 0049). The loader remembers each it hands out.
            Ty::Named(..) if self.is_handle(t) => {
                format!("{{\"handle\":{}}}", json_str(&full_key(t)))
            }
            Ty::Named(..) => {
                let Some(def) = self.def_of(t) else {
                    return Err(t.clone());
                };
                // A generic type is described once for each set of arguments: `Box<int>`.
                // By its full name: a type prints without its namespace, and two files of a
                // project may each have a `Cfg`, which shared one description, so a value
                // of one was checked as the other (found by the review of 15 December 2026).
                let name = full_key(t);
                let key = json_str(&name);
                let shown = json_str(&short(t));
                match def.kind {
                    DefKind::Record => {
                        if !types.contains_key(&name) {
                            // Taken before its fields, so a field can be the record itself.
                            // If a field can't cross, neither can the record: everything
                            // this attempt described goes, the empty place first, or the
                            // next mention would find it there and take the record as
                            // described (milestone 7's review: a table that wasn't JSON).
                            let before: Vec<String> = types.keys().cloned().collect();
                            types.insert(name.clone(), String::new());
                            let fields = match self.js_fields(
                                &def.name,
                                def.fields.iter().map(|f| (&f.name, &f.ty)),
                                types,
                            ) {
                                Ok(f) => f,
                                Err(e) => {
                                    types.retain(|k, _| before.contains(k));
                                    return Err(e);
                                }
                            };
                            types.insert(
                                name.clone(),
                                format!("{{\"name\":{shown},\"fields\":[{fields}]}}"),
                            );
                        }
                        format!("{{\"rec\":{key}}}")
                    }
                    DefKind::Enum => {
                        // A case's field named `kind` would be written over the case's
                        // own name, which crosses as `kind`: such an enum doesn't cross
                        // (C0274 says so of a binding; a `public` function that would
                        // carry one isn't offered, decision 0086).
                        let hides_its_case = def.cases.iter().any(|c| {
                            c.fields
                                .as_ref()
                                .is_some_and(|fs| fs.iter().any(|f| f.name == "kind"))
                        });
                        if hides_its_case {
                            return Err(t.clone());
                        }
                        if !types.contains_key(&name) {
                            let before: Vec<String> = types.keys().cloned().collect();
                            types.insert(name.clone(), String::new());
                            let cases: Vec<String> =
                                def.cases.iter().map(|c| json_str(&c.name)).collect();
                            // An enum with data names each case's fields; one without has
                            // no `data`, and travels as its case's number.
                            let data = if def.cases.iter().all(|c| c.fields.is_none()) {
                                String::new()
                            } else {
                                let mut each = Vec::new();
                                for c in &def.cases {
                                    each.push(match &c.fields {
                                        None => "null".to_string(),
                                        Some(fs) => {
                                            let fields = self.js_fields(
                                                &format!("{}.{}", def.name, c.name),
                                                fs.iter().map(|f| (&f.name, &f.ty)),
                                                types,
                                            );
                                            match fields {
                                                Ok(f) => format!("[{f}]"),
                                                Err(e) => {
                                                    types.retain(|k, _| before.contains(k));
                                                    return Err(e);
                                                }
                                            }
                                        }
                                    });
                                }
                                format!(",\"data\":[{}]", each.join(","))
                            };
                            types.insert(
                                name.clone(),
                                format!(
                                    "{{\"name\":{shown},\"cases\":[{}]{data}}}",
                                    cases.join(",")
                                ),
                            );
                        }
                        format!("{{\"enum\":{key}}}")
                    }
                    _ => return Err(t.clone()),
                }
            }
            _ => return Err(t.clone()),
        })
    }

    /// Fields as the descriptors list them: `["Cents","int","cents"],...`, the last the
    /// field's name in JSON (decision 0078): its `[Name]`, or its own in camelCase. `owner`
    /// is the type, or `Type.Case`.
    fn js_fields<'f>(
        &mut self,
        owner: &str,
        fields: impl Iterator<Item = (&'f String, &'f Ty)>,
        types: &mut BTreeMap<String, String>,
    ) -> Result<String, Ty> {
        let mut out = Vec::new();
        for (name, ty) in fields {
            let wire = self.syms.wire_name(owner, name);
            out.push(format!(
                "[{},{},{}]",
                json_str(name),
                self.js_desc(ty, types)?,
                json_str(&wire)
            ));
        }
        Ok(out.join(","))
    }

    /// The number of `t`'s descriptor in the module's `cairn.json` section, for reading
    /// and writing a value of it as JSON (decision 0078). `Err` names the part JSON can't
    /// carry.
    pub(super) fn json_desc(&mut self, t: &Ty) -> Result<u32, Ty> {
        // The checker has refused what JSON can't carry (`Checker::carried_as_json`); this
        // is for a type it couldn't see, in generic code.
        if matches!(t, Ty::Buffer(_)) {
            return Err(t.clone());
        }
        let mut types = std::mem::take(&mut self.json_types);
        let d = self.js_desc(t, &mut types);
        self.json_types = types;
        let d = d?;
        Ok(match self.json_descs.iter().position(|x| *x == d) {
            Some(k) => k as u32,
            None => {
                self.json_descs.push(d);
                self.json_descs.len() as u32 - 1
            }
        })
    }

    /// Whether what descriptor `k` describes may hold a `double` or a `float`, which can be a
    /// number that JSON hasn't got. A field of that name counts too, which costs a check.
    pub(super) fn holds_double(&self, k: u32) -> bool {
        let mut seen = HashSet::new();
        let mut todo = vec![self.json_descs[k as usize].as_str()];
        while let Some(d) = todo.pop() {
            if d.contains("\"double\"") || d.contains("\"float\"") {
                return true;
            }
            for (name, inner) in &self.json_types {
                if d.contains(&json_str(name)) && seen.insert(name) {
                    todo.push(inner);
                }
            }
        }
        false
    }

    /// The `cairn.json` section's lines: a descriptor each, then the types they name.
    pub(super) fn json_lines(&self) -> Vec<String> {
        if self.json_descs.is_empty() {
            return Vec::new();
        }
        let mut lines = self.json_descs.clone();
        let types: Vec<String> = self
            .json_types
            .iter()
            .map(|(n, d)| format!("{}:{d}", json_str(n)))
            .collect();
        lines.push(format!("{{\"types\":{{{}}}}}", types.join(",")));
        lines
    }

    /// Whether JavaScript's `Map` compares a key of `k` as Cairn's `==` does: a string, a
    /// whole number, a `bool`, or an enum with no data (as its case's name).
    fn keyed(&self, k: &Ty) -> bool {
        match k {
            Ty::Str | Ty::Int | Ty::Byte | Ty::Long | Ty::Bool => true,
            Ty::Named(..) => self.def_of(k).is_some_and(|d| {
                d.kind == DefKind::Enum && d.cases.iter().all(|c| c.fields.is_none())
            }),
            _ => false,
        }
    }

    /// Whether `t` is an enum any of whose cases has data.
    fn data_enum(&self, t: &Ty) -> bool {
        self.def_of(t)
            .is_some_and(|d| d.kind == DefKind::Enum && d.cases.iter().any(|c| c.fields.is_some()))
    }

    /// `(value) -> externref`: a compound value in the plain form.
    pub(super) fn plain_out_body(&mut self, t: &Ty, stored: bool) -> Option<Body> {
        let mut g = FnGen::new(self, Ty::Void, false);
        g.stored = stored;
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
                g.emit(I::I32Const(2));
                g.import(Import::JsArrayOf);
                g.emit(I::LocalSet(arr));
                g.emit(I::LocalGet(arr));
                g.emit(I::I32Const(0));
                g.emit(I::LocalGet(0));
                g.emit(I::StructGet {
                    struct_type_index: base,
                    field_index: 0,
                });
                g.import(Import::JsFromI32);
                g.import(Import::JsSet);
                g.emit(I::LocalGet(arr));
                g.emit(I::I32Const(1));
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
                g.import(Import::JsSet);
                g.emit(I::LocalGet(arr));
            }
            Ty::List(x) => {
                let (lt, _) = g.m.list_ty(t)?;
                let arr = g.new_local(ValType::EXTERNREF);
                let i = g.new_local(ValType::I32);
                g.emit(I::LocalGet(0));
                g.emit(I::StructGet {
                    struct_type_index: lt.list,
                    field_index: 1,
                });
                g.import(Import::JsArrayOf);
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
                g.emit(I::LocalGet(i));
                g.emit(I::LocalGet(0));
                g.emit(I::StructGet {
                    struct_type_index: lt.list,
                    field_index: 0,
                });
                g.emit(I::LocalGet(i));
                g.emit(I::ArrayGet(lt.array));
                g.plain_out(x);
                g.import(Import::JsSet);
                g.emit(I::LocalGet(i));
                g.emit(I::I32Const(1));
                g.emit(I::I32Add);
                g.emit(I::LocalSet(i));
                g.emit(I::Br(0));
                g.emit(I::End);
                g.emit(I::End);
                g.emit(I::LocalGet(arr));
            }
            // A map as `[keys, values]`, a set as its keys: lists, in the order they were
            // added.
            Ty::Map(..) | Ty::Set(_) => {
                let (k, v) = map_parts_of(t);
                let arr = g.new_local(ValType::EXTERNREF);
                if v.is_some() {
                    g.emit(I::I32Const(2));
                    g.import(Import::JsArrayOf);
                    g.emit(I::LocalSet(arr));
                    g.emit(I::LocalGet(arr));
                    g.emit(I::I32Const(0));
                }
                g.emit(I::LocalGet(0));
                g.map_fn(t, MapFn::Keys);
                g.plain_out(&Ty::List(Box::new(k)));
                if let Some(v) = v {
                    g.import(Import::JsSet);
                    g.emit(I::LocalGet(arr));
                    g.emit(I::I32Const(1));
                    g.emit(I::LocalGet(0));
                    g.map_fn(t, MapFn::Values);
                    g.plain_out(&Ty::List(Box::new(v)));
                    g.import(Import::JsSet);
                    g.emit(I::LocalGet(arr));
                }
            }
            // An enum with data as `[case, ...its fields]`.
            _ if g.m.data_enum(t) => {
                let def = g.m.def_of(t)?;
                let base = g.m.struct_index(t);
                let arr = g.new_local(ValType::EXTERNREF);
                let tag = g.new_local(ValType::I32);
                g.emit(I::LocalGet(0));
                g.emit(I::StructGet {
                    struct_type_index: base,
                    field_index: 0,
                });
                g.emit(I::LocalSet(tag));
                // `[case]` for a case with no data; a case with fields makes its own,
                // of its own length, below.
                let start = |g: &mut FnGen, len: usize| {
                    g.emit(I::I32Const(len as i32));
                    g.import(Import::JsArrayOf);
                    g.emit(I::LocalSet(arr));
                    g.emit(I::LocalGet(arr));
                    g.emit(I::I32Const(0));
                    g.emit(I::LocalGet(tag));
                    g.import(Import::JsFromI32);
                    g.import(Import::JsSet);
                };
                start(&mut g, 1);
                for (k, case) in def.cases.iter().enumerate() {
                    let Some(fields) = case.fields.as_ref().filter(|fs| !fs.is_empty()) else {
                        continue;
                    };
                    let cs = g.case_struct(t, k, span).ok()?;
                    g.emit(I::LocalGet(tag));
                    g.emit(I::I32Const(k as i32));
                    g.emit(I::I32Eq);
                    g.emit(I::If(BlockType::Empty));
                    start(&mut g, fields.len() + 1);
                    for (j, f) in fields.iter().enumerate() {
                        g.emit(I::LocalGet(arr));
                        g.emit(I::I32Const(j as i32 + 1));
                        g.emit(I::LocalGet(0));
                        g.emit(I::RefCastNullable(HeapType::Concrete(cs)));
                        g.emit(I::StructGet {
                            struct_type_index: cs,
                            field_index: j as u32 + 1,
                        });
                        g.plain_out(&f.ty);
                        g.import(Import::JsSet);
                    }
                    g.emit(I::End);
                }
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
                    g.emit(I::I32Const(fields.len() as i32));
                    g.import(Import::JsArrayOf);
                    g.emit(I::LocalSet(arr));
                    for (k, ft) in fields.iter().enumerate() {
                        g.emit(I::LocalGet(arr));
                        g.emit(I::I32Const(k as i32));
                        g.emit(I::LocalGet(0));
                        g.emit(I::StructGet {
                            struct_type_index: s,
                            field_index: k as u32,
                        });
                        g.plain_out(ft);
                        g.import(Import::JsSet);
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
    pub(super) fn plain_in_body(&mut self, t: &Ty, stored: bool) -> Option<Body> {
        let mut g = FnGen::new(self, Ty::Void, false);
        g.stored = stored;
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
            // From `[keys, values]` or a set's keys, which the loader has checked, a key
            // given twice included.
            Ty::Map(..) | Ty::Set(_) => {
                let (k, v) = map_parts_of(t);
                let (mt, _, _) = g.map_parts(t, span).ok()?;
                g.new_map(t, span).ok()?;
                let m = g.new_local(super::objects::ref_to(mt.map));
                let keys = g.new_local(ValType::EXTERNREF);
                let vals = g.new_local(ValType::EXTERNREF);
                let n = g.new_local(ValType::I32);
                let i = g.new_local(ValType::I32);
                g.emit(I::LocalSet(m));
                if v.is_some() {
                    for (at, local) in [(0, keys), (1, vals)] {
                        g.emit(I::LocalGet(0));
                        g.emit(I::I32Const(at));
                        g.import(Import::JsAt);
                        g.emit(I::LocalSet(local));
                    }
                } else {
                    g.emit(I::LocalGet(0));
                    g.emit(I::LocalSet(keys));
                }
                g.emit(I::LocalGet(keys));
                g.import(Import::JsLen);
                g.emit(I::LocalSet(n));
                g.emit(I::Block(BlockType::Empty));
                g.emit(I::Loop(BlockType::Empty));
                g.emit(I::LocalGet(i));
                g.emit(I::LocalGet(n));
                g.emit(I::I32GeS);
                g.emit(I::BrIf(1));
                g.emit(I::LocalGet(m));
                g.emit(I::LocalGet(keys));
                g.emit(I::LocalGet(i));
                g.import(Import::JsAt);
                g.plain_in(&k);
                if let Some(v) = &v {
                    g.emit(I::LocalGet(vals));
                    g.emit(I::LocalGet(i));
                    g.import(Import::JsAt);
                    g.plain_in(v);
                }
                g.map_fn(t, MapFn::Put);
                g.emit(I::Drop);
                g.emit(I::LocalGet(i));
                g.emit(I::I32Const(1));
                g.emit(I::I32Add);
                g.emit(I::LocalSet(i));
                g.emit(I::Br(0));
                g.emit(I::End);
                g.emit(I::End);
                g.emit(I::LocalGet(m));
            }
            // From `[case, ...its fields]`.
            _ if g.m.data_enum(t) => {
                let def = g.m.def_of(t)?;
                let base = g.m.struct_index(t);
                let tag = g.new_local(ValType::I32);
                g.emit(I::LocalGet(0));
                g.emit(I::I32Const(0));
                g.import(Import::JsAt);
                g.import(Import::JsToI32);
                g.emit(I::LocalSet(tag));
                g.emit(I::Block(BlockType::Result(vt)));
                for (k, case) in def.cases.iter().enumerate() {
                    g.emit(I::LocalGet(tag));
                    g.emit(I::I32Const(k as i32));
                    g.emit(I::I32Eq);
                    g.emit(I::If(BlockType::Empty));
                    g.emit(I::I32Const(k as i32));
                    match &case.fields {
                        None => g.emit(I::StructNew(base)),
                        Some(fields) => {
                            let cs = g.case_struct(t, k, span).ok()?;
                            for (j, f) in fields.iter().enumerate() {
                                g.emit(I::LocalGet(0));
                                g.emit(I::I32Const(j as i32 + 1));
                                g.import(Import::JsAt);
                                g.plain_in(&f.ty);
                            }
                            g.emit(I::StructNew(cs));
                        }
                    }
                    g.emit(I::Br(1));
                    g.emit(I::End);
                }
                // The loader gives only a case the enum has.
                g.emit(I::Unreachable);
                g.emit(I::End);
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
            // To a database, its nanoseconds (`db.rs`).
            _ if self.stored && self.m.is_instant(t) => {
                let made = self.m.struct_index(t);
                self.emit(I::StructGet {
                    struct_type_index: made,
                    field_index: 0,
                });
                self.import(Import::JsFromI64);
            }
            _ if self.m.is_host(t) => {}
            // A handle: the object itself.
            _ if self.m.is_handle(t) => self.emit(I::ExternConvertAny),
            // The `Bytes` itself, for the loader to copy out of the module's memory.
            Ty::Buffer(x) if **x == Ty::Byte => self.emit(I::ExternConvertAny),
            _ => {
                let key = self
                    .m
                    .member_key(match self.stored && self.m.holds_instant(t) {
                        true => Member::ToStored(t.clone()),
                        false => Member::ToJs(t.clone()),
                    });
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
            _ if self.stored && self.m.is_instant(t) => {
                self.import(Import::JsToI64);
                let made = self.m.struct_index(t);
                self.emit(I::StructNew(made));
            }
            _ if self.m.is_host(t) => {}
            // A handle the loader checked it handed out as this type.
            _ if self.m.is_handle(t) => {
                self.emit(I::AnyConvertExtern);
                if let Ok(Some(ValType::Ref(r))) = self.m.valtype_of(t) {
                    self.emit(if r.nullable {
                        I::RefCastNullable(r.heap_type)
                    } else {
                        I::RefCastNonNull(r.heap_type)
                    });
                }
            }
            // A fresh `Bytes` the loader made and copied into.
            Ty::Buffer(x) if **x == Ty::Byte => {
                self.emit(I::AnyConvertExtern);
                if let Ok(s) = self.m.buffer_type(&Ty::Byte) {
                    self.emit(I::RefCastNullable(HeapType::Concrete(s)));
                }
            }
            _ => {
                let key = self
                    .m
                    .member_key(match self.stored && self.m.holds_instant(t) {
                        true => Member::FromStored(t.clone()),
                        false => Member::FromJs(t.clone()),
                    });
                self.call(key);
            }
        }
    }
}
