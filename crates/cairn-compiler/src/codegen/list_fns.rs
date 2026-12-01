//! List methods that take a function, or that order the elements: `Where`, `Select`,
//! `Any`, `Fold`, `Sort` and the rest (decision 0019). Each is a Wasm function made for one
//! element type (and one result or key type) the first time a program uses it.

use super::lists::{ListFn, ListTy};
use super::objects::{ref_to, Member};
use super::runtime::Import;
use super::{Body, FnGen, Gen, R};
use crate::check::ty::Ty;
use crate::diag::Span;
use crate::syntax::ast::*;
use wasm_encoder::{BlockType, Instruction as I, ValType};

const SPAN: Span = Span { start: 0, end: 0 };

fn func(params: Vec<Ty>, ret: Ty) -> Ty {
    Ty::Func(params, Box::new(ret))
}

fn opt(t: &Ty) -> Ty {
    Ty::Option(Box::new(t.clone()))
}

fn list(t: &Ty) -> Ty {
    Ty::List(Box::new(t.clone()))
}

/// The parameters after the list, and the result, of the method `name` on a list of `e`.
/// `x` is the method's own type: `U` of `Select` and `Fold`, `K` of `SortBy`.
fn signature(name: &str, e: &Ty, x: &Ty) -> Option<(Vec<Ty>, Ty)> {
    let test = || func(vec![e.clone()], Ty::Bool);
    let key = || func(vec![e.clone()], x.clone());
    Some(match name {
        "Where" => (vec![test()], list(e)),
        "Select" => (vec![key()], list(x)),
        "Any" | "All" => (vec![test()], Ty::Bool),
        "Find" => (vec![test()], opt(e)),
        // The index, or -1: the call wraps it in an Option.
        "FindIndex" | "CountWhere" => (vec![test()], Ty::Int),
        "ForEach" => (vec![func(vec![e.clone()], Ty::Void)], Ty::Void),
        "Fold" => (
            vec![x.clone(), func(vec![x.clone(), e.clone()], x.clone())],
            x.clone(),
        ),
        "MinBy" | "MaxBy" => (vec![key()], opt(e)),
        "SortBy" => (vec![key()], Ty::Void),
        "Min" | "Max" => (vec![], opt(e)),
        "Sort" => (vec![], Ty::Void),
        "Sum" => (vec![], e.clone()),
        _ => return None,
    })
}

impl Gen<'_> {
    pub(super) fn list_hof_body(&mut self, t: &Ty, name: &str, x: &Ty) -> Option<Body> {
        let Ty::List(e) = t else { return None };
        let e = (**e).clone();
        let (params, ret) = signature(name, &e, x)?;
        let lt = self.list_ty(t)?.0;
        let mut sig = vec![ref_to(lt.list)];
        for p in &params {
            sig.push(self.valtype_of(p).ok()??);
        }
        let results: Vec<ValType> = self.valtype_of(&ret).ok()?.into_iter().collect();
        // The function argument, where there is one: its local and its type.
        let f = params.len() as u32;
        let fty = params.last().cloned();
        let base = match &fty {
            Some(ft @ Ty::Func(..)) => self.closure_type(ft).ok()?,
            _ => 0,
        };
        let mut g = FnGen::new(self, ret.clone(), false);
        g.nparams = sig.len() as u32;
        let i = g.new_local(ValType::I32);
        let x_local = g.new_local(lt.elem);
        // Leaves `f(element i)`.
        let call = move |g: &mut FnGen| {
            g.emit(I::LocalGet(f));
            g.emit(I::LocalGet(x_local));
            g.call_local(base, f);
        };
        // Loads element `i` into `x_local`.
        let load = move |g: &mut FnGen| {
            g.arr(lt, 0);
            g.emit(I::LocalGet(i));
            g.emit(I::ArrayGet(lt.array));
            g.emit(I::LocalSet(x_local));
        };
        match name {
            "Where" | "Select" => {
                let out_ty = if name == "Where" { t.clone() } else { list(x) };
                let (ot, _) = g.m.list_ty(&out_ty)?;
                let out = g.new_local(ref_to(ot.list));
                g.emit(I::ArrayNewFixed {
                    array_type_index: ot.array,
                    array_size: 0,
                });
                g.emit(I::I32Const(0));
                g.emit(I::StructNew(ot.list));
                g.emit(I::LocalSet(out));
                g.each(lt, 0, i, |g| {
                    load(g);
                    if name == "Where" {
                        call(g);
                        g.emit(I::If(BlockType::Empty));
                        g.emit(I::LocalGet(out));
                        g.emit(I::LocalGet(x_local));
                        g.list_fn(&out_ty, ListFn::Add);
                        g.emit(I::End);
                    } else {
                        g.emit(I::LocalGet(out));
                        call(g);
                        g.list_fn(&out_ty, ListFn::Add);
                    }
                    Ok(())
                })
                .ok()?;
                g.emit(I::LocalGet(out));
            }
            "Any" | "All" => {
                let any = name == "Any";
                g.each(lt, 0, i, |g| {
                    load(g);
                    call(g);
                    if !any {
                        g.emit(I::I32Eqz);
                    }
                    g.emit(I::If(BlockType::Empty));
                    g.emit(I::I32Const(any as i32));
                    g.emit(I::Return);
                    g.emit(I::End);
                    Ok(())
                })
                .ok()?;
                g.emit(I::I32Const(!any as i32));
            }
            "Find" | "FindIndex" => {
                g.each(lt, 0, i, |g| {
                    load(g);
                    call(g);
                    g.emit(I::If(BlockType::Empty));
                    if name == "Find" {
                        g.emit(I::LocalGet(x_local));
                        g.some(&ret, SPAN)?;
                    } else {
                        g.emit(I::LocalGet(i));
                    }
                    g.emit(I::Return);
                    g.emit(I::End);
                    Ok(())
                })
                .ok()?;
                if name == "Find" {
                    g.none(&ret);
                } else {
                    g.emit(I::I32Const(-1));
                }
            }
            "CountWhere" => {
                let n = g.new_local(ValType::I32);
                g.each(lt, 0, i, |g| {
                    load(g);
                    call(g);
                    g.emit(I::LocalGet(n));
                    g.emit(I::I32Add);
                    g.emit(I::LocalSet(n));
                    Ok(())
                })
                .ok()?;
                g.emit(I::LocalGet(n));
            }
            "ForEach" => {
                g.each(lt, 0, i, |g| {
                    load(g);
                    call(g);
                    Ok(())
                })
                .ok()?;
            }
            "Fold" => {
                // Local 1 is the value so far.
                g.each(lt, 0, i, |g| {
                    load(g);
                    g.emit(I::LocalGet(f));
                    g.emit(I::LocalGet(1));
                    g.emit(I::LocalGet(x_local));
                    g.call_local(base, f);
                    g.emit(I::LocalSet(1));
                    Ok(())
                })
                .ok()?;
                g.emit(I::LocalGet(1));
            }
            "Sum" => {
                let acc = g.new_local(lt.elem);
                g.each(lt, 0, i, |g| {
                    load(g);
                    g.emit(I::LocalGet(acc));
                    g.emit(I::LocalGet(x_local));
                    g.arith(BinOp::Add, &e, SPAN)?;
                    g.emit(I::LocalSet(acc));
                    Ok(())
                })
                .ok()?;
                g.emit(I::LocalGet(acc));
            }
            "Min" | "Max" | "MinBy" | "MaxBy" => {
                let by = name.ends_with("By");
                let kt = if by { x.clone() } else { e.clone() };
                let kvt = g.vt(&kt)?;
                let best = g.new_local(lt.elem);
                let (best_key, key) = (g.new_local(kvt), g.new_local(kvt));
                g.count(lt, 0);
                g.emit(I::I32Eqz);
                g.emit(I::If(BlockType::Empty));
                g.none(&ret);
                g.emit(I::Return);
                g.emit(I::End);
                g.each(lt, 0, i, |g| {
                    load(g);
                    if by {
                        call(g);
                    } else {
                        g.emit(I::LocalGet(x_local));
                    }
                    g.emit(I::LocalSet(key));
                    // The first element, or one that comes before (after, for `Max`) the best.
                    g.emit(I::LocalGet(i));
                    g.emit(I::I32Eqz);
                    g.emit(I::If(BlockType::Result(ValType::I32)));
                    g.emit(I::I32Const(1));
                    g.emit(I::Else);
                    g.emit(I::LocalGet(key));
                    g.emit(I::LocalGet(best_key));
                    g.order(&kt)?;
                    g.emit(I::I32Const(0));
                    g.emit(if name.starts_with("Min") {
                        I::I32LtS
                    } else {
                        I::I32GtS
                    });
                    g.emit(I::End);
                    g.emit(I::If(BlockType::Empty));
                    g.emit(I::LocalGet(x_local));
                    g.emit(I::LocalSet(best));
                    g.emit(I::LocalGet(key));
                    g.emit(I::LocalSet(best_key));
                    g.emit(I::End);
                    Ok(())
                })
                .ok()?;
                g.emit(I::LocalGet(best));
                g.some(&ret, SPAN).ok()?;
            }
            "Sort" | "SortBy" => {
                let by = name == "SortBy";
                let kt = if by { x.clone() } else { e.clone() };
                g.sort(lt, &kt, by.then_some((base, f))).ok()?;
            }
            _ => return None,
        }
        g.emit(I::End);
        Some(g.finish((sig, results), format!("cairn.list.{name}.{t}")))
    }
}

impl FnGen<'_, '_> {
    /// With two values of type `t` on the stack: leaves a negative number, zero or a
    /// positive one, as `a.CompareTo(b)` does.
    fn order(&mut self, t: &Ty) -> R {
        match t {
            Ty::Str => self.import(Import::Compare),
            Ty::Named(..) => {
                let key =
                    self.m
                        .member_key(Member::Method(t.clone(), "CompareTo".into(), Vec::new()));
                self.call(key);
            }
            _ => {
                let vt = self.vt(t).ok_or(())?;
                let (a, b) = (self.new_local(vt), self.new_local(vt));
                self.emit(I::LocalSet(b));
                self.emit(I::LocalSet(a));
                for op in [BinOp::Gt, BinOp::Lt] {
                    self.emit(I::LocalGet(a));
                    self.emit(I::LocalGet(b));
                    self.compare(op, t, SPAN)?;
                }
                self.emit(I::I32Sub);
                // NaN isn't less or greater than anything, which would leave a sort in a
                // muddle: it counts as the largest value, and equal to itself.
                if matches!(t, Ty::Float | Ty::Double) {
                    for (x, op) in [(a, I::I32Add), (b, I::I32Sub)] {
                        self.emit(I::LocalGet(x));
                        self.emit(I::LocalGet(x));
                        self.compare(BinOp::Ne, t, SPAN)?;
                        self.emit(op);
                    }
                }
            }
        }
        Ok(())
    }

    /// `while (cond) { body }`, for generated code.
    fn loop_while(&mut self, cond: impl FnOnce(&mut Self), body: impl FnOnce(&mut Self) -> R) -> R {
        self.emit(I::Block(BlockType::Empty));
        self.emit(I::Loop(BlockType::Empty));
        cond(self);
        self.emit(I::I32Eqz);
        self.emit(I::BrIf(1));
        body(self)?;
        self.emit(I::Br(0));
        self.emit(I::End);
        self.emit(I::End);
        Ok(())
    }

    /// Sorts the list in local 0 in place with a merge sort, which keeps equal elements in
    /// their order. `by` is a function (its struct type and local) that gives each
    /// element's key: it's called once per element, and the keys move with the elements.
    /// Without it the elements themselves are compared.
    fn sort(&mut self, lt: ListTy, kt: &Ty, by: Option<(u32, u32)>) -> R {
        let i32 = ValType::I32;
        let arr = ref_to(lt.array);
        let (src, dst, tmp) = (
            self.new_local(arr),
            self.new_local(arr),
            self.new_local(arr),
        );
        let [n, width, lo, mid, hi, a, b, k] = [(); 8].map(|()| self.new_local(i32));
        // The keys, in arrays that are merged alongside the elements.
        let keys = match by {
            Some(_) => {
                let ka = self.m.array_type(kt).map_err(|_| ())?;
                let kv = ref_to(ka);
                Some((
                    ka,
                    self.new_local(kv),
                    self.new_local(kv),
                    self.new_local(kv),
                ))
            }
            None => None,
        };
        self.count(lt, 0);
        self.emit(I::LocalSet(n));
        self.arr(lt, 0);
        self.emit(I::LocalSet(src));
        self.emit(I::LocalGet(n));
        self.emit(I::ArrayNewDefault(lt.array));
        self.emit(I::LocalSet(dst));
        if let (Some((ka, ksrc, kdst, _)), Some((base, f))) = (keys, by) {
            self.emit(I::LocalGet(n));
            self.emit(I::ArrayNewDefault(ka));
            self.emit(I::LocalSet(ksrc));
            self.emit(I::LocalGet(n));
            self.emit(I::ArrayNewDefault(ka));
            self.emit(I::LocalSet(kdst));
            self.emit(I::I32Const(0));
            self.emit(I::LocalSet(k));
            self.loop_while(
                |g| {
                    g.emit(I::LocalGet(k));
                    g.emit(I::LocalGet(n));
                    g.emit(I::I32LtS);
                },
                |g| {
                    g.emit(I::LocalGet(ksrc));
                    g.emit(I::LocalGet(k));
                    g.emit(I::LocalGet(f));
                    g.emit(I::LocalGet(src));
                    g.emit(I::LocalGet(k));
                    g.emit(I::ArrayGet(lt.array));
                    g.call_local(base, f);
                    g.emit(I::ArraySet(ka));
                    g.step(k, 1);
                    Ok(())
                },
            )?;
            self.changed_panic(lt, n);
        }
        // Leaves what element `index` is ordered by.
        let key = |g: &mut Self, index: u32| match keys {
            Some((ka, ksrc, ..)) => {
                g.emit(I::LocalGet(ksrc));
                g.emit(I::LocalGet(index));
                g.emit(I::ArrayGet(ka));
            }
            None => {
                g.emit(I::LocalGet(src));
                g.emit(I::LocalGet(index));
                g.emit(I::ArrayGet(lt.array));
            }
        };
        // min(x + width, n), or with twice the width, into `into`.
        let capped = |g: &mut Self, x: u32, twice: bool, into: u32| {
            g.emit(I::LocalGet(x));
            g.emit(I::LocalGet(width));
            if twice {
                g.emit(I::I32Const(1));
                g.emit(I::I32Shl);
            }
            g.emit(I::I32Add);
            g.emit(I::LocalTee(into));
            g.emit(I::LocalGet(n));
            g.emit(I::LocalGet(into));
            g.emit(I::LocalGet(n));
            g.emit(I::I32LtS);
            g.emit(I::Select);
            g.emit(I::LocalSet(into));
        };
        self.emit(I::I32Const(1));
        self.emit(I::LocalSet(width));
        self.loop_while(
            |g| {
                g.emit(I::LocalGet(width));
                g.emit(I::LocalGet(n));
                g.emit(I::I32LtS);
            },
            |g| {
                g.emit(I::I32Const(0));
                g.emit(I::LocalSet(lo));
                g.loop_while(
                    |g| {
                        g.emit(I::LocalGet(lo));
                        g.emit(I::LocalGet(n));
                        g.emit(I::I32LtS);
                    },
                    |g| {
                        capped(g, lo, false, mid);
                        capped(g, lo, true, hi);
                        for (from, to) in [(lo, a), (mid, b), (lo, k)] {
                            g.emit(I::LocalGet(from));
                            g.emit(I::LocalSet(to));
                        }
                        g.loop_while(
                            |g| {
                                g.emit(I::LocalGet(k));
                                g.emit(I::LocalGet(hi));
                                g.emit(I::I32LtS);
                            },
                            |g| {
                                // Take from the left run unless the right one's element
                                // comes strictly first.
                                g.emit(I::LocalGet(a));
                                g.emit(I::LocalGet(mid));
                                g.emit(I::I32LtS);
                                g.emit(I::If(BlockType::Result(ValType::I32)));
                                g.emit(I::LocalGet(b));
                                g.emit(I::LocalGet(hi));
                                g.emit(I::I32GeS);
                                g.emit(I::If(BlockType::Result(ValType::I32)));
                                g.emit(I::I32Const(1));
                                g.emit(I::Else);
                                key(g, b);
                                key(g, a);
                                g.order(kt)?;
                                g.emit(I::I32Const(0));
                                g.emit(I::I32GeS);
                                g.emit(I::End);
                                g.emit(I::Else);
                                g.emit(I::I32Const(0));
                                g.emit(I::End);
                                g.emit(I::If(BlockType::Empty));
                                for (take, other) in [(a, false), (b, true)] {
                                    if other {
                                        g.emit(I::Else);
                                    }
                                    g.emit(I::LocalGet(dst));
                                    g.emit(I::LocalGet(k));
                                    g.emit(I::LocalGet(src));
                                    g.emit(I::LocalGet(take));
                                    g.emit(I::ArrayGet(lt.array));
                                    g.emit(I::ArraySet(lt.array));
                                    if let Some((ka, ksrc, kdst, _)) = keys {
                                        g.emit(I::LocalGet(kdst));
                                        g.emit(I::LocalGet(k));
                                        g.emit(I::LocalGet(ksrc));
                                        g.emit(I::LocalGet(take));
                                        g.emit(I::ArrayGet(ka));
                                        g.emit(I::ArraySet(ka));
                                    }
                                    g.step(take, 1);
                                }
                                g.emit(I::End);
                                g.step(k, 1);
                                Ok(())
                            },
                        )?;
                        g.emit(I::LocalGet(hi));
                        g.emit(I::LocalSet(lo));
                        Ok(())
                    },
                )?;
                for (from, to) in [(src, tmp), (dst, src), (tmp, dst)] {
                    g.emit(I::LocalGet(from));
                    g.emit(I::LocalSet(to));
                }
                if let Some((_, ksrc, kdst, ktmp)) = keys {
                    for (from, to) in [(ksrc, ktmp), (kdst, ksrc), (ktmp, kdst)] {
                        g.emit(I::LocalGet(from));
                        g.emit(I::LocalSet(to));
                    }
                }
                g.emit(I::LocalGet(width));
                g.emit(I::I32Const(1));
                g.emit(I::I32Shl);
                g.emit(I::LocalSet(width));
                Ok(())
            },
        )?;
        // A `CompareTo` could have changed the list too.
        self.changed_panic(lt, n);
        // The sorted elements are in `src`, which may be the new array.
        self.emit(I::LocalGet(0));
        self.emit(I::LocalGet(src));
        self.emit(I::StructSet {
            struct_type_index: lt.list,
            field_index: 0,
        });
        Ok(())
    }

    /// Panics if the list in local 0 no longer has the `n` elements the sort started with.
    fn changed_panic(&mut self, lt: ListTy, n: u32) {
        self.count(lt, 0);
        self.emit(I::LocalGet(n));
        self.emit(I::I32Ne);
        self.emit(I::If(BlockType::Empty));
        self.string_const("the list changed while it was being sorted");
        self.import(Import::Panic);
        self.emit(I::Unreachable);
        self.emit(I::End);
    }

    /// `xs.Where(f)` and the other list methods that take a function or order the elements.
    /// Returns `None` if `name` isn't one of them.
    pub(super) fn list_hof(
        &mut self,
        base: &Expr,
        bt: &Ty,
        name: &Ident,
        args: &[Arg],
        span: Span,
    ) -> R<Option<Ty>> {
        let Ty::List(e) = bt else { return Ok(None) };
        // `U` of `Select` and `Fold` is in the call's type; `K` is what the function gives.
        let x = match name.name.as_str() {
            "Select" => match self.ty_at(span) {
                Ty::List(u) => *u,
                _ => Ty::Unknown,
            },
            "Fold" => self.ty_at(span),
            "MinBy" | "MaxBy" | "SortBy" => match args.first().map(|a| self.ty(&a.value)) {
                Some(Ty::Func(_, k)) => *k,
                _ => Ty::Unknown,
            },
            _ => Ty::Void,
        };
        let Some((params, ret)) = signature(&name.name, e, &x) else {
            return Ok(None);
        };
        if args.len() != params.len() {
            return Err(());
        }
        if !super::objects::is_concrete(&x) {
            return self
                .unsupported(
                    &format!(
                        "`{}` when the type its function gives isn't known",
                        name.name
                    ),
                    2,
                    span,
                )
                .map(Some);
        }
        self.valtype(bt, base.span)?;
        self.valtype(&ret, span)?;
        if self.expr_as(base, bt)? == Ty::Never {
            return Ok(Some(Ty::Never));
        }
        for (a, p) in args.iter().zip(&params) {
            self.valtype(p, a.value.span)?;
            if self.expr_as(&a.value, p)? == Ty::Never {
                return Ok(Some(Ty::Never));
            }
        }
        let key = self
            .m
            .member_key(Member::ListHof(bt.clone(), name.name.clone(), x));
        self.call(key);
        Ok(Some(match name.name.as_str() {
            "FindIndex" => self.index_option(span)?,
            _ => ret,
        }))
    }
}
