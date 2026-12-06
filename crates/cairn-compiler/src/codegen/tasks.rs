//! Tasks and `await` (decision 0047).
//!
//! An `async` function is an ordinary function, and `await F(x)`, a call awaited where it
//! is made, an ordinary call. A call that isn't awaited there starts a task: its arguments
//! go into a struct that begins with the code to run them (a "start"), and the host runs
//! that on a stack of its own (`WebAssembly.promising` on the `cairn.task.run` export) and
//! hands back a promise, which is the `Task<T>`. `await` on a task pauses this stack until
//! the promise settles (the `task_await` import, which the loader wraps in
//! `WebAssembly.Suspending`).
//!
//! What a task produces crosses the host in a box (a one-field struct), so one import and
//! one export serve every type. A module that uses either import can wait, and says so in
//! its `cairn.needs` section: the loader refuses it at start on a host that can't.

use super::objects::{ref_to, GcDef, GcKey, Member};
use super::runtime::Import;
use super::{Body, FnGen, FuncKey, Gen, R};
use crate::check::ty::Ty;
use crate::diag::Span;
use crate::syntax::ast::*;
use wasm_encoder::{FieldType, HeapType, Instruction as I, RefType, StorageType, ValType};

/// Any value of the program's own, as the host carries it.
pub(super) const ANYREF: ValType = ValType::Ref(RefType::ANYREF);

/// The export the host starts every task through.
const RUN: &str = "cairn.task.run";

/// The section that lists what a module needs of its host, a name to a line (decision
/// 0046), and the name of the one feature there is so far: pausing while a promise settles.
pub(super) const NEEDS: &str = "cairn.needs";
pub(super) const WAITING: &str = "jspi";

fn field(vt: ValType) -> FieldType {
    FieldType {
        element_type: StorageType::Val(vt),
        mutable: false,
    }
}

impl Gen<'_> {
    /// What every start begins with: the code that runs it. That code's own type is the
    /// next index: it takes the start and gives back what the task produced, in a box.
    fn task_base(&mut self) -> u32 {
        if let Some(Ok(found)) = self.gc_ids.get(&GcKey::TaskBase) {
            return *found;
        }
        let base = self.gc.len() as u32;
        let code = ValType::Ref(RefType {
            nullable: true,
            heap_type: HeapType::Concrete(base + 1),
        });
        self.gc.push(GcDef {
            fields: vec![field(code)],
            is_final: false,
            supertype: None,
            func: None,
            array: false,
        });
        self.gc.push(GcDef {
            fields: Vec::new(),
            is_final: true,
            supertype: None,
            func: Some((vec![ref_to(base)], vec![ANYREF])),
            array: false,
        });
        self.gc_ids.insert(GcKey::TaskBase, Ok(base));
        base
    }

    /// `cairn.task.run`: runs the start it is handed. The host calls it through
    /// `WebAssembly.promising`, so everything under it is on a stack that can pause.
    pub(super) fn task_run_body(&mut self) -> Option<Body> {
        let base = self.task_base();
        let mut g = FnGen::new(self, Ty::Void, false);
        g.nparams = 1;
        let start = g.new_local(ref_to(base));
        g.emit(I::LocalGet(0));
        g.emit(I::RefCastNullable(HeapType::Concrete(base)));
        g.emit(I::LocalTee(start));
        g.emit(I::LocalGet(start));
        g.emit(I::StructGet {
            struct_type_index: base,
            field_index: 0,
        });
        g.emit(I::CallRef(base + 1));
        g.import(Import::TaskDone);
        g.emit(I::End);
        Some(g.finish((vec![ANYREF], vec![ANYREF]), RUN.into()))
    }

    /// The struct a call to `callee` is started from, holding what was on the stack for
    /// it (`stack`), and the function that unpacks one and makes the call. `boxed` is the
    /// box its result goes back in, or `None` for a task that produces nothing.
    fn task_start(&mut self, callee: FuncKey, stack: &[ValType], boxed: Option<u32>) -> (u32, u32) {
        let base = self.task_base();
        let key = self.member_key(Member::TaskStart(callee));
        let code = self.func(key);
        if let Some(Ok(env)) = self.gc_ids.get(&GcKey::TaskStart(callee)) {
            return (*env, code);
        }
        let env = self.gc.len() as u32;
        let mut fields = self.gc[base as usize].fields.clone();
        fields.extend(stack.iter().map(|vt| field(*vt)));
        self.gc.push(GcDef {
            fields,
            is_final: true,
            supertype: Some(base),
            func: None,
            array: false,
        });
        self.gc_ids.insert(GcKey::TaskStart(callee), Ok(env));

        let mut g = FnGen::new(self, Ty::Void, false);
        g.nparams = 1;
        let me = g.new_local(ref_to(env));
        g.emit(I::LocalGet(0));
        g.emit(I::RefCastNullable(HeapType::Concrete(env)));
        g.emit(I::LocalSet(me));
        for k in 0..stack.len() {
            g.emit(I::LocalGet(me));
            g.emit(I::StructGet {
                struct_type_index: env,
                field_index: 1 + k as u32,
            });
        }
        g.call(callee);
        match boxed {
            Some(b) => g.emit(I::StructNew(b)),
            None => g.emit(I::RefNull(HeapType::ANY)),
        }
        g.emit(I::End);
        let mut body = g.finish(
            (vec![ref_to(base)], vec![ANYREF]),
            "cairn.task.start".into(),
        );
        body.type_index = Some(base + 1);
        self.bodies.insert(key, body);
        (env, code)
    }
}

impl FnGen<'_, '_> {
    /// Whether the call at `call` is the one an `await` is waiting on directly: then it is
    /// a plain call. Asked once, before the call's arguments are generated.
    pub(super) fn awaited_here(&mut self, call: Span) -> bool {
        let here = self.direct == Some((call.start, call.end));
        if here {
            self.direct = None;
        }
        here
    }

    /// With a call's arguments on the stack (`stack`: their Wasm types, in order, an
    /// object first for a method) and `callee` the `async` function they are for: starts it
    /// as a task in place of calling it. Leaves the task, a promise of a `ret`.
    pub(super) fn start_task(
        &mut self,
        callee: FuncKey,
        stack: &[ValType],
        ret: &Ty,
        span: Span,
    ) -> R<Ty> {
        let boxed = match self.valtype(ret, span)? {
            Some(_) => Some(self.m.box_type(ret).map_err(|_| ())?),
            None => None,
        };
        let (env, code) = self.m.task_start(callee, stack, boxed);
        let held: Vec<u32> = stack.iter().map(|vt| self.new_local(*vt)).collect();
        for l in held.iter().rev() {
            self.emit(I::LocalSet(*l));
        }
        self.emit(I::RefFunc(code));
        for l in &held {
            self.emit(I::LocalGet(*l));
        }
        self.emit(I::StructNew(env));
        // The host needs the export that runs a start.
        let run = self.m.member_key(Member::TaskRun);
        self.m.func(run);
        if !self.m.host_exports.iter().any(|(_, k)| *k == run) {
            self.m.host_exports.push((RUN.to_string(), run));
        }
        self.import(Import::TaskStart);
        Ok(Ty::Task(Box::new(ret.clone())))
    }

    /// `await inner`.
    pub(super) fn await_expr(&mut self, inner: &Expr, span: Span) -> R<Ty> {
        if self.in_lambda {
            return self.unsupported("`await` inside a lambda", 4, span);
        }
        // A call awaited where it is made is a plain call on this stack: the call says so
        // by taking `direct`. Anything else gives a task, which is waited for.
        let mine = (inner.span.start, inner.span.end);
        let is_call = matches!(inner.kind, ExprKind::Call { .. });
        let outer = if is_call {
            self.direct.replace(mine)
        } else {
            self.direct.take()
        };
        let made = self.expr(inner);
        let plain = is_call && self.direct != Some(mine);
        self.direct = outer;
        let t = made?;
        if plain || t == Ty::Never {
            return Ok(t);
        }
        self.await_value(&t, span)
    }

    /// With a task on the stack, or a tuple of them (`t`): waits, and leaves what they
    /// produced. A tuple's tasks are all running already; they are waited for in order.
    fn await_value(&mut self, t: &Ty, span: Span) -> R<Ty> {
        match t {
            Ty::Task(inner) => {
                self.import(Import::TaskAwait);
                match self.valtype(inner, span)? {
                    Some(_) => {
                        let boxed = self.m.box_type(inner).map_err(|_| ())?;
                        self.emit(I::RefCastNullable(HeapType::Concrete(boxed)));
                        self.emit(I::StructGet {
                            struct_type_index: boxed,
                            field_index: 0,
                        });
                    }
                    None => self.emit(I::Drop),
                }
                Ok((**inner).clone())
            }
            Ty::Tuple(ts) => {
                self.valtype(t, span)?;
                let from = self.m.struct_index(t);
                let tasks = self.new_local(ref_to(from));
                self.emit(I::LocalSet(tasks));
                let mut produced = Vec::new();
                for (k, part) in ts.iter().enumerate() {
                    self.emit(I::LocalGet(tasks));
                    self.emit(I::StructGet {
                        struct_type_index: from,
                        field_index: k as u32,
                    });
                    produced.push(self.await_value(part, span)?);
                }
                // Tasks that produce nothing: waited for, and there is nothing to keep.
                if produced.iter().all(|p| *p == Ty::Void) {
                    return Ok(Ty::Void);
                }
                let out = Ty::Tuple(produced);
                self.valtype(&out, span)?;
                let to = self.m.struct_index(&out);
                self.emit(I::StructNew(to));
                Ok(out)
            }
            // The checker refused anything else (C0216).
            _ => Err(()),
        }
    }
}
