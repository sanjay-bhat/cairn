//! `string` methods and number formats. A string is the host's own string (decision 0003),
//! so each method is a call to one of the loader's functions; `Split` loops in Wasm to
//! build its list. The members compiled here are the ones `check/stdlib.rs` lists.

use super::lists::ListFn;
use super::objects::{ref_to, Member};
use super::runtime::Import;
use super::{Body, FnGen, Gen, Label, R};
use crate::check::ty::Ty;
use crate::diag::Span;
use crate::syntax::ast::*;
use std::collections::HashMap;
use wasm_encoder::{BlockType, Instruction as I, ValType};

impl Gen<'_> {
    /// `(s, separator) -> List<string>`.
    pub(super) fn split_body(&mut self) -> Option<Body> {
        let list = Ty::List(Box::new(Ty::Str));
        let lv = self.valtype_of(&list).ok()??;
        let array = self.array_type(&Ty::Str).ok()?;
        let list_idx = self.list_type(&Ty::Str).ok()?;
        let s = ValType::EXTERNREF;
        let mut g = FnGen::new(self, list.clone(), false);
        g.nparams = 2;
        let out = g.new_local(ref_to(list_idx));
        let (from, next) = (g.new_local(ValType::I32), g.new_local(ValType::I32));
        g.emit(I::ArrayNewFixed {
            array_type_index: array,
            array_size: 0,
        });
        g.emit(I::I32Const(0));
        g.emit(I::StructNew(list_idx));
        g.emit(I::LocalSet(out));
        // `"".Split("")` has no units to split between: no pieces, as `foreach` visits none.
        g.emit(I::LocalGet(0));
        g.import(Import::Length);
        g.emit(I::LocalGet(1));
        g.import(Import::Length);
        g.emit(I::I32Or);
        g.emit(I::I32Eqz);
        g.emit(I::If(BlockType::Empty));
        g.emit(I::LocalGet(out));
        g.emit(I::Return);
        g.emit(I::End);
        g.emit(I::Block(BlockType::Empty));
        g.emit(I::Loop(BlockType::Empty));
        g.emit(I::LocalGet(0));
        g.emit(I::LocalGet(1));
        g.emit(I::LocalGet(from));
        g.import(Import::StrSplitNext);
        g.emit(I::LocalTee(next));
        g.emit(I::I32Const(0));
        g.emit(I::I32LtS);
        g.emit(I::BrIf(1));
        // The piece before the separator, then carry on after it.
        g.emit(I::LocalGet(out));
        g.emit(I::LocalGet(0));
        g.emit(I::LocalGet(from));
        g.emit(I::LocalGet(next));
        g.import(Import::StrSlice);
        g.list_fn(&list, ListFn::Add);
        g.emit(I::LocalGet(next));
        g.emit(I::LocalGet(1));
        g.import(Import::Length);
        g.emit(I::I32Add);
        g.emit(I::LocalSet(from));
        g.emit(I::Br(0));
        g.emit(I::End);
        g.emit(I::End);
        // What's left after the last separator.
        g.emit(I::LocalGet(out));
        g.emit(I::LocalGet(0));
        g.emit(I::LocalGet(from));
        g.emit(I::LocalGet(0));
        g.import(Import::Length);
        g.import(Import::StrSlice);
        g.list_fn(&list, ListFn::Add);
        g.emit(I::LocalGet(out));
        g.emit(I::End);
        Some(g.finish((vec![s, s], vec![lv]), "cairn.string.Split".into()))
    }

    /// `(s) -> List<string>`: its whole characters, a surrogate pair as one (decision 0042).
    pub(super) fn runes_body(&mut self) -> Option<Body> {
        let list = Ty::List(Box::new(Ty::Str));
        let lv = self.valtype_of(&list).ok()??;
        let array = self.array_type(&Ty::Str).ok()?;
        let list_idx = self.list_type(&Ty::Str).ok()?;
        let mut g = FnGen::new(self, list.clone(), false);
        g.nparams = 1;
        let out = g.new_local(ref_to(list_idx));
        let (from, next) = (g.new_local(ValType::I32), g.new_local(ValType::I32));
        g.emit(I::ArrayNewFixed {
            array_type_index: array,
            array_size: 0,
        });
        g.emit(I::I32Const(0));
        g.emit(I::StructNew(list_idx));
        g.emit(I::LocalSet(out));
        g.emit(I::Block(BlockType::Empty));
        g.emit(I::Loop(BlockType::Empty));
        g.emit(I::LocalGet(0));
        g.emit(I::LocalGet(from));
        g.import(Import::StrRuneNext);
        g.emit(I::LocalTee(next));
        g.emit(I::I32Const(0));
        g.emit(I::I32LtS);
        g.emit(I::BrIf(1));
        g.emit(I::LocalGet(out));
        g.emit(I::LocalGet(0));
        g.emit(I::LocalGet(from));
        g.emit(I::LocalGet(next));
        g.import(Import::Substring);
        g.list_fn(&list, ListFn::Add);
        g.emit(I::LocalGet(next));
        g.emit(I::LocalSet(from));
        g.emit(I::Br(0));
        g.emit(I::End);
        g.emit(I::End);
        g.emit(I::LocalGet(out));
        g.emit(I::End);
        Some(g.finish(
            (vec![ValType::EXTERNREF], vec![lv]),
            "cairn.string.Runes".into(),
        ))
    }
}

impl FnGen<'_, '_> {
    /// Evaluates the string `base` and the index into two locals, `(s, i)`, leaving
    /// nothing on the stack. `None` when either never finishes.
    fn string_and_index(&mut self, base: &Expr, index: &Expr) -> R<Option<(u32, u32)>> {
        if self.expr_as(base, &Ty::Str)? == Ty::Never {
            return Ok(None);
        }
        let s = self.new_local(ValType::EXTERNREF);
        self.emit(I::LocalSet(s));
        if self.expr_as(index, &Ty::Int)? == Ty::Never {
            return Ok(None);
        }
        let i = self.new_local(ValType::I32);
        self.emit(I::LocalSet(i));
        Ok(Some((s, i)))
    }

    /// Leaves whether `i` is in range for `s` (unsigned, so a negative one isn't).
    fn in_range(&mut self, s: u32, i: u32) {
        self.emit(I::LocalGet(i));
        self.emit(I::LocalGet(s));
        self.import(Import::Length);
        self.emit(I::I32LtU);
    }

    /// Panics unless `i` is in range for `s`: a promise of position (decision 0041).
    fn string_index_check(&mut self, s: u32, i: u32) {
        self.in_range(s, i);
        self.emit(I::I32Eqz);
        self.emit(I::If(BlockType::Empty));
        self.emit(I::LocalGet(i));
        self.emit(I::LocalGet(s));
        self.import(Import::Length);
        self.import(Import::StrIndexPanic);
        self.emit(I::Unreachable);
        self.emit(I::End);
    }

    /// `text[i]`, a string of one UTF-16 unit, and `text[a..b]`, its slice (decision 0042).
    pub(super) fn string_index(&mut self, base: &Expr, index: &Expr) -> R<Ty> {
        if matches!(index.kind, ExprKind::Range { .. }) {
            if self.expr_as(base, &Ty::Str)? == Ty::Never {
                return Ok(Ty::Never);
            }
            let v = self.new_local(ValType::EXTERNREF);
            self.emit(I::LocalTee(v));
            let whole = |g: &mut Self| {
                g.emit(I::LocalGet(v));
                g.import(Import::Length);
            };
            if !self.slice_bounds(index, whole)? {
                return Ok(Ty::Never);
            }
            self.import(Import::StrSlice);
            return Ok(Ty::Str);
        }
        let Some((s, i)) = self.string_and_index(base, index)? else {
            return Ok(Ty::Never);
        };
        self.string_index_check(s, i);
        self.unit_at(s, i);
        Ok(Ty::Str)
    }

    /// Leaves `s[i]` as a string, for an `i` already checked.
    fn unit_at(&mut self, s: u32, i: u32) {
        self.emit(I::LocalGet(s));
        self.emit(I::LocalGet(i));
        self.emit(I::LocalGet(i));
        self.emit(I::I32Const(1));
        self.emit(I::I32Add);
        self.import(Import::Substring);
    }

    /// The UTF-16 unit of `text[i]` as a number, when `e` is a one-unit index of a string:
    /// what `text[i] == "("` compares, with no string made for it (decision 0042).
    pub(super) fn string_unit_index(&mut self, e: &Expr) -> R<Option<Ty>> {
        let ExprKind::Index { base, index } = &e.kind else {
            return Ok(None);
        };
        if self.ty(base) != Ty::Str || matches!(index.kind, ExprKind::Range { .. }) {
            return Ok(None);
        }
        let Some((s, i)) = self.string_and_index(base, index)? else {
            return Ok(Some(Ty::Never));
        };
        self.string_index_check(s, i);
        self.emit(I::LocalGet(s));
        self.emit(I::LocalGet(i));
        self.import(Import::CharCodeAt);
        Ok(Some(Ty::Int))
    }

    /// `text.Get(i)`, a `string?`, and `text.CodeAt(i)`, an `int` (decisions 0041, 0042).
    fn string_at(&mut self, base: &Expr, index: &Expr, question: bool, span: Span) -> R<Ty> {
        let opt = Ty::Option(Box::new(Ty::Str));
        let ovt = if question {
            let Some(v) = self.valtype(&opt, span)? else {
                return Err(());
            };
            Some(v)
        } else {
            None
        };
        let Some((s, i)) = self.string_and_index(base, index)? else {
            return Ok(Ty::Never);
        };
        let Some(ovt) = ovt else {
            self.string_index_check(s, i);
            self.emit(I::LocalGet(s));
            self.emit(I::LocalGet(i));
            self.import(Import::CharCodeAt);
            return Ok(Ty::Int);
        };
        self.in_range(s, i);
        self.emit(I::If(BlockType::Result(ovt)));
        self.unit_at(s, i);
        self.some(&opt, span)?;
        self.emit(I::Else);
        self.none(&opt);
        self.emit(I::End);
        Ok(opt)
    }

    /// `string.FromCode(n)`: the one-unit string, or `None` past 65,535 (decision 0042).
    pub(super) fn string_from_code(&mut self, args: &[Arg], span: Span) -> R<Ty> {
        let opt = Ty::Option(Box::new(Ty::Str));
        let Some(ovt) = self.valtype(&opt, span)? else {
            return Err(());
        };
        if args.len() != 1 {
            return Err(());
        }
        if self.expr_as(&args[0].value, &Ty::Int)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let n = self.new_local(ValType::I32);
        self.emit(I::LocalTee(n));
        self.emit(I::I32Const(0x10000));
        self.emit(I::I32LtU);
        self.emit(I::If(BlockType::Result(ovt)));
        self.emit(I::LocalGet(n));
        self.import(Import::FromCharCode);
        self.some(&opt, span)?;
        self.emit(I::Else);
        self.none(&opt);
        self.emit(I::End);
        Ok(opt)
    }

    /// `foreach (c in text)`: each UTF-16 unit as a string, with no list made first.
    pub(super) fn foreach_string(&mut self, pat: &Pattern, iter: &Expr, body: &Expr) -> R {
        if self.expr_as(iter, &Ty::Str)? == Ty::Never {
            return Ok(());
        }
        let s = self.new_local(ValType::EXTERNREF);
        self.emit(I::LocalSet(s));
        let i = self.new_local(ValType::I32);
        self.emit(I::I32Const(0));
        self.emit(I::LocalSet(i));
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Break);
        self.emit(I::Loop(BlockType::Empty));
        self.labels.push(Label::Plain);
        // A string doesn't change, but the length is read each time all the same: it's one
        // call the engine makes free.
        self.emit(I::LocalGet(i));
        self.emit(I::LocalGet(s));
        self.import(Import::Length);
        self.emit(I::I32GeU);
        self.emit(I::BrIf(1));
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Continue);
        self.scopes.push(HashMap::new());
        let x = self.new_local(ValType::EXTERNREF);
        self.unit_at(s, i);
        self.emit(I::LocalSet(x));
        let mut binds = Vec::new();
        let r = self
            .pattern(pat, x, &Ty::Str, None, &mut binds)
            .and_then(|_| {
                self.bind_all(binds);
                self.expr_as(body, &Ty::Void)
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

    /// `s.Length` and `s.IsEmpty`.
    pub(super) fn string_property(&mut self, base: &Expr, name: &Ident) -> R<Ty> {
        let is_empty = match name.name.as_str() {
            "Length" => false,
            "IsEmpty" => true,
            other => return self.unsupported(&format!("`string.{other}`"), 2, name.span),
        };
        if self.expr_as(base, &Ty::Str)? == Ty::Never {
            return Ok(Ty::Never);
        }
        self.import(Import::Length);
        if is_empty {
            self.emit(I::I32Eqz);
            return Ok(Ty::Bool);
        }
        Ok(Ty::Int)
    }

    /// A method of a string: `s.ToUpper()`.
    pub(super) fn string_call(
        &mut self,
        base: &Expr,
        name: &Ident,
        args: &[Arg],
        span: Span,
    ) -> R<Ty> {
        let s = || Ty::Str;
        let (import, params, ret): (Option<Import>, Vec<Ty>, Ty) = match name.name.as_str() {
            "Contains" => (Some(Import::StrContains), vec![s()], Ty::Bool),
            "StartsWith" => (Some(Import::StrStartsWith), vec![s()], Ty::Bool),
            "EndsWith" => (Some(Import::StrEndsWith), vec![s()], Ty::Bool),
            "IndexOf" => (
                Some(Import::StrIndexOf),
                vec![s()],
                Ty::Option(Box::new(Ty::Int)),
            ),
            "ToUpper" => (Some(Import::StrUpper), vec![], s()),
            "ToLower" => (Some(Import::StrLower), vec![], s()),
            "Trim" => (Some(Import::StrTrim), vec![], s()),
            "TrimStart" => (Some(Import::StrTrimStart), vec![], s()),
            "TrimEnd" => (Some(Import::StrTrimEnd), vec![], s()),
            "Replace" => (Some(Import::StrReplace), vec![s(), s()], s()),
            "Repeat" => (Some(Import::StrRepeat), vec![Ty::Int], s()),
            "PadLeft" => (Some(Import::StrPadLeft), vec![Ty::Int], s()),
            "PadRight" => (Some(Import::StrPadRight), vec![Ty::Int], s()),
            "Split" => (None, vec![s()], Ty::List(Box::new(s()))),
            "Runes" => (None, vec![], Ty::List(Box::new(s()))),
            "Get" | "CodeAt" if args.len() == 1 => {
                return self.string_at(base, &args[0].value, name.name == "Get", span);
            }
            "Slice" if args.len() == 1 => {
                if self.expr_as(base, &Ty::Str)? == Ty::Never {
                    return Ok(Ty::Never);
                }
                let v = self.new_local(ValType::EXTERNREF);
                self.emit(I::LocalTee(v));
                let whole = |g: &mut Self| {
                    g.emit(I::LocalGet(v));
                    g.import(Import::Length);
                };
                if !self.slice_bounds(&args[0].value, whole)? {
                    return Ok(Ty::Never);
                }
                self.import(Import::StrSlice);
                return Ok(Ty::Str);
            }
            other => return self.unsupported(&format!("`string.{other}`"), 2, name.span),
        };
        if args.len() != params.len() {
            return Err(());
        }
        self.valtype(&ret, span)?;
        if self.expr_as(base, &Ty::Str)? == Ty::Never {
            return Ok(Ty::Never);
        }
        for (a, p) in args.iter().zip(&params) {
            if self.expr_as(&a.value, p)? == Ty::Never {
                return Ok(Ty::Never);
            }
        }
        match import {
            Some(i) => self.import(i),
            None => {
                let member = if name.name == "Runes" {
                    Member::Runes
                } else {
                    Member::Split
                };
                let key = self.m.member_key(member);
                self.call(key);
            }
        }
        if name.name == "IndexOf" {
            self.index_option(span)?;
        }
        Ok(ret)
    }

    /// With the two texts on the stack: stops the program, saying which `Assert` failed.
    fn assert_fail(&mut self, kind: i32, span: Span) {
        let (l, r) = (
            self.new_local(ValType::EXTERNREF),
            self.new_local(ValType::EXTERNREF),
        );
        self.emit(I::LocalSet(r));
        self.emit(I::LocalSet(l));
        self.emit(I::I32Const(kind));
        self.emit(I::LocalGet(l));
        self.emit(I::LocalGet(r));
        self.emit(I::I32Const(span.start as i32));
        self.import(Import::AssertFail);
        self.emit(I::Unreachable);
    }

    /// The text of `e` as written, when the source is at hand.
    fn source_of(&self, e: &Expr) -> Option<String> {
        let source = match self.m.sources {
            [] => return None,
            [one] => one,
            all => all.get(e.span.file())?,
        };
        let local = if self.m.sources.len() == 1 {
            e.span
        } else {
            e.span.local()
        };
        let text = source.text.get(local.start as usize..local.end as usize)?;
        Some(text.split_whitespace().collect::<Vec<_>>().join(" "))
    }

    /// `Assert.True(a <= b)`: when it fails, says what each side was, in the words the test
    /// wrote it in: `cart.Total() = 120`, `limit = 100` (decision 0052, from Kotlin's power
    /// asserts). Each side is worked out once, in order. A side that is a literal says
    /// nothing a reader can't see, and is left out. `None` when `cond` isn't a comparison
    /// of two values that print, or the source isn't at hand: the plain assert then.
    fn power_assert(&mut self, cond: &Expr, want: bool, span: Span) -> R<Option<Ty>> {
        use crate::syntax::ast::BinOp;
        let ExprKind::Binary { op, lhs, rhs } = &cond.kind else {
            return Ok(None);
        };
        if !matches!(
            op,
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge
        ) {
            return Ok(None);
        }
        let mut t = self.ty(lhs);
        if !super::objects::is_concrete(&t) || t == Ty::Never {
            t = self.ty(rhs);
        }
        let shown: Vec<(&Expr, String)> = [lhs, rhs]
            .into_iter()
            .filter(|e| !matches!(e.kind, ExprKind::Lit(_)))
            .filter_map(|e| self.source_of(e).map(|w| (&**e, w)))
            .collect();
        let printable = super::objects::is_concrete(&t)
            && t != Ty::Never
            && t != Ty::Void
            && self.ty(lhs) == self.ty(rhs);
        if shown.is_empty() || !printable {
            return Ok(None);
        }
        let Some(vt) = self.valtype(&t, cond.span)? else {
            return Ok(None);
        };
        let (x, y) = (self.new_local(vt), self.new_local(vt));
        if self.expr_as(lhs, &t)? == Ty::Never {
            return Ok(Some(Ty::Never));
        }
        self.emit(I::LocalSet(x));
        if self.expr_as(rhs, &t)? == Ty::Never {
            return Ok(Some(Ty::Never));
        }
        self.emit(I::LocalSet(y));
        let absent = |e: &Expr| crate::check::is_none(e) && matches!(t, Ty::Option(_));
        match (absent(lhs), absent(rhs), op) {
            (left, right, crate::syntax::ast::BinOp::Eq | crate::syntax::ast::BinOp::Ne)
                if left || right =>
            {
                self.emit(I::LocalGet(if right { x } else { y }));
                self.is_absent(*op, &t);
            }
            _ => {
                self.emit(I::LocalGet(x));
                self.emit(I::LocalGet(y));
                self.compare(*op, &t, cond.span)?;
            }
        }
        if want {
            self.emit(I::I32Eqz);
        }
        self.emit(I::If(BlockType::Empty));
        // "lhs = value\nrhs = value": the loader puts each on a line of the message.
        let mut first = true;
        for (e, words) in &shown {
            let local = if std::ptr::eq(*e, &**lhs) { x } else { y };
            self.string_const(&format!("{}{words} = ", if first { "" } else { "\n" }));
            self.emit(I::LocalGet(local));
            self.stringify_inside(&t)?;
            self.import(Import::Concat);
            if !first {
                self.import(Import::Concat);
            }
            first = false;
        }
        self.string_const("");
        self.assert_fail(if want { 2 } else { 3 }, span);
        self.emit(I::End);
        Ok(Some(Ty::Void))
    }

    /// `Assert.Equal(a, b)` and the rest (decision 0024). A failure is a panic that says
    /// what the two values were.
    pub(super) fn assert_call(&mut self, name: &Ident, args: &[Arg], span: Span) -> R<Ty> {
        use crate::syntax::ast::BinOp;
        let arg = |i: usize| args.get(i).map(|a| &a.value).ok_or(());
        match name.name.as_str() {
            "Equal" | "NotEqual" => {
                let (a, b) = (arg(0)?, arg(1)?);
                // Both sides have one type; whichever says it fully decides.
                let mut t = self.ty(a);
                if !super::objects::is_concrete(&t) || t == Ty::Never {
                    t = self.ty(b);
                }
                let Some(vt) = self.valtype(&t, a.span)? else {
                    return self.unsupported("comparing `void` values", 2, span);
                };
                let (x, y) = (self.new_local(vt), self.new_local(vt));
                if self.expr_as(a, &t)? == Ty::Never {
                    return Ok(Ty::Never);
                }
                self.emit(I::LocalSet(x));
                if self.expr_as(b, &t)? == Ty::Never {
                    return Ok(Ty::Never);
                }
                self.emit(I::LocalSet(y));
                self.emit(I::LocalGet(x));
                self.emit(I::LocalGet(y));
                self.compare(BinOp::Eq, &t, span)?;
                let equal = name.name == "Equal";
                if equal {
                    self.emit(I::I32Eqz);
                }
                self.emit(I::If(BlockType::Empty));
                for v in [x, y] {
                    self.emit(I::LocalGet(v));
                    self.stringify_inside(&t)?;
                }
                self.assert_fail(if equal { 0 } else { 1 }, span);
                self.emit(I::End);
            }
            "True" | "False" => {
                // A comparison shows each side's value when it fails (power asserts).
                if let Some(t) = self.power_assert(arg(0)?, name.name == "True", span)? {
                    return Ok(t);
                }
                if self.expr_as(arg(0)?, &Ty::Bool)? == Ty::Never {
                    return Ok(Ty::Never);
                }
                let want = name.name == "True";
                if want {
                    self.emit(I::I32Eqz);
                }
                self.emit(I::If(BlockType::Empty));
                self.string_const("");
                self.string_const("");
                self.assert_fail(if want { 2 } else { 3 }, span);
                self.emit(I::End);
            }
            "Near" => {
                let locals = [(); 3].map(|()| self.new_local(ValType::F64));
                for (i, l) in locals.iter().enumerate() {
                    if self.expr_as(arg(i)?, &Ty::Double)? == Ty::Never {
                        return Ok(Ty::Never);
                    }
                    self.emit(I::LocalSet(*l));
                }
                let [x, y, tolerance] = locals;
                // Not "difference > tolerance": that would let a NaN through. Equal values
                // are near whatever the tolerance: infinity minus infinity isn't a number.
                self.emit(I::LocalGet(x));
                self.emit(I::LocalGet(y));
                self.emit(I::F64Sub);
                self.emit(I::F64Abs);
                self.emit(I::LocalGet(tolerance));
                self.emit(I::F64Le);
                self.emit(I::LocalGet(x));
                self.emit(I::LocalGet(y));
                self.emit(I::F64Eq);
                self.emit(I::I32Or);
                self.emit(I::I32Eqz);
                self.emit(I::If(BlockType::Empty));
                for v in [x, y] {
                    self.emit(I::LocalGet(v));
                    self.stringify(&Ty::Double, span)?;
                }
                self.assert_fail(4, span);
                self.emit(I::End);
            }
            "Fail" => {
                if self.expr_as(arg(0)?, &Ty::Str)? == Ty::Never {
                    return Ok(Ty::Never);
                }
                self.string_const("");
                self.assert_fail(5, span);
                return Ok(Ty::Never);
            }
            other => return self.unsupported(&format!("`Assert.{other}`"), 2, name.span),
        }
        Ok(Ty::Void)
    }

    /// `int.Parse(text)`, `long.Parse(text)`, `double.Parse(text)`: an Option.
    pub(super) fn parse_call(&mut self, of: &str, args: &[Arg], span: Span) -> R<Ty> {
        let (t, kind) = match of {
            "int" => (Ty::Int, 0),
            "long" => (Ty::Long, 1),
            _ => (Ty::Double, 2),
        };
        let opt = Ty::Option(Box::new(t.clone()));
        let Some(ovt) = self.valtype(&opt, span)? else {
            return Err(());
        };
        if args.len() != 1 {
            return Err(());
        }
        if self.expr_as(&args[0].value, &Ty::Str)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let text = self.new_local(ValType::EXTERNREF);
        self.emit(I::LocalTee(text));
        self.emit(I::I32Const(kind));
        self.import(Import::ParseOk);
        self.emit(I::If(BlockType::Result(ovt)));
        self.emit(I::LocalGet(text));
        match t {
            Ty::Double => self.import(Import::ParseDouble),
            Ty::Long => self.import(Import::ParseLong),
            _ => {
                self.import(Import::ParseLong);
                self.emit(I::I32WrapI64);
            }
        }
        self.some(&opt, span)?;
        self.emit(I::Else);
        self.none(&opt);
        self.emit(I::End);
        Ok(opt)
    }

    /// `Math.PI` and `Math.E`.
    pub(super) fn math_const(&mut self, name: &Ident) -> R<Ty> {
        let v = match name.name.as_str() {
            "PI" => std::f64::consts::PI,
            "E" => std::f64::consts::E,
            other => return self.unsupported(&format!("`Math.{other}`"), 2, name.span),
        };
        self.emit(I::F64Const(v.into()));
        Ok(Ty::Double)
    }

    /// `Math.Sqrt(x)` and the rest: `t` is the type the checker gave the call.
    pub(super) fn math_call(&mut self, name: &Ident, args: &[Arg], t: &Ty, span: Span) -> R<Ty> {
        use crate::syntax::ast::BinOp;
        let on_double = matches!(
            name.name.as_str(),
            "Sqrt" | "Floor" | "Ceil" | "Round" | "Pow" | "Log" | "Exp"
        );
        let t = if on_double { Ty::Double } else { t.clone() };
        let Some(vt) = self.valtype(&t, span)? else {
            return Err(());
        };
        if !t.is_numeric() {
            return self.unsupported(&format!("`Math.{}` on `{t}`", name.name), 2, span);
        }
        for a in args {
            if self.expr_as(&a.value, &t)? == Ty::Never {
                return Ok(Ty::Never);
            }
        }
        match (name.name.as_str(), &t) {
            ("Sqrt", _) => self.emit(I::F64Sqrt),
            ("Floor", _) => self.emit(I::F64Floor),
            ("Ceil", _) => self.emit(I::F64Ceil),
            // To the nearest whole number, and a half goes to the even one, as in C#.
            ("Round", _) => self.emit(I::F64Nearest),
            ("Pow", _) => self.import(Import::Pow),
            // The natural logarithm and its inverse, by the host's own functions.
            ("Log", _) => self.import(Import::Log),
            ("Exp", _) => self.import(Import::Exp),
            ("Abs", Ty::Double) => self.emit(I::F64Abs),
            ("Abs", Ty::Float) => self.emit(I::F32Abs),
            ("Min", Ty::Double) => self.emit(I::F64Min),
            ("Max", Ty::Double) => self.emit(I::F64Max),
            ("Min", Ty::Float) => self.emit(I::F32Min),
            ("Max", Ty::Float) => self.emit(I::F32Max),
            ("Abs", _) => {
                // `0 - x` for a negative one, which panics for the one value with no
                // positive twin (`int`'s minimum), like any other overflow.
                let x = self.new_local(vt);
                self.emit(I::LocalSet(x));
                self.emit(I::LocalGet(x));
                self.zero(&t);
                self.compare(BinOp::Lt, &t, span)?;
                self.emit(I::If(wasm_encoder::BlockType::Result(vt)));
                self.zero(&t);
                self.emit(I::LocalGet(x));
                self.arith(BinOp::Sub, &t, span)?;
                self.emit(I::Else);
                self.emit(I::LocalGet(x));
                self.emit(I::End);
            }
            ("Min" | "Max", _) => {
                let (a, b) = (self.new_local(vt), self.new_local(vt));
                self.emit(I::LocalSet(b));
                self.emit(I::LocalSet(a));
                self.emit(I::LocalGet(a));
                self.emit(I::LocalGet(b));
                self.emit(I::LocalGet(a));
                self.emit(I::LocalGet(b));
                let op = if name.name == "Min" {
                    BinOp::Lt
                } else {
                    BinOp::Gt
                };
                self.compare(op, &t, span)?;
                self.emit(I::Select);
            }
            (other, _) => return self.unsupported(&format!("`Math.{other}`"), 2, name.span),
        }
        Ok(t)
    }

    /// `{x:F2}`: turns the number on the stack into text as the format says. The checker
    /// has made sure the format fits the type.
    pub(super) fn format(&mut self, t: &Ty, spec: &str, span: Span) -> R {
        let whole = spec.starts_with(['D', 'X', 'x']);
        match (t, whole) {
            // Hex shows 32 bits for an `int`, so it stays an `int` on the way out.
            (Ty::Int | Ty::Byte, true) if !spec.starts_with('D') => {
                self.emit(I::F64ConvertI32S);
                self.string_const(spec);
                self.import(Import::FormatDouble);
                return Ok(());
            }
            (Ty::Int | Ty::Byte, true) => self.emit(I::I64ExtendI32S),
            (Ty::Long, true) => {}
            (Ty::Int | Ty::Byte, false) => self.emit(I::F64ConvertI32S),
            // A `long` keeps every digit: a `double` holds only about 16 of them.
            (Ty::Long, false) => {
                self.string_const(spec);
                self.import(Import::FormatLong);
                return Ok(());
            }
            (Ty::Float, false) => self.emit(I::F64PromoteF32),
            (Ty::Double, false) => {}
            _ => return self.unsupported(&format!("the format `{spec}` on `{t}`"), 2, span),
        }
        self.string_const(spec);
        self.import(if whole {
            Import::FormatLong
        } else {
            Import::FormatDouble
        });
        Ok(())
    }
}
