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
use wasm_encoder::{
    BlockType, FieldType, HeapType, Instruction as I, RefType, StorageType, ValType,
};

/// Any value of the program's own, as the host carries it.
pub(super) const ANYREF: ValType = ValType::Ref(RefType::ANYREF);

/// The export the host starts every task through.
const RUN: &str = "cairn.task.run";

/// The section that lists what a module needs of its host, a name to a line (decision
/// 0046), and the name of the one feature there is so far: pausing while a promise settles.
pub(super) const NEEDS: &str = "cairn.needs";
pub(super) const WAITING: &str = "jspi";

/// The task globals' names, as exported: the task, its innermost owner, whether it is
/// unwinding, and how many tasks it has started since it last paused (`GlobalKey::Task`).
pub(super) const GLOBALS: [&str; 4] = [
    "cairn.task",
    "cairn.task.owner",
    "cairn.task.unwinding",
    "cairn.task.started",
];
const TASK: u8 = 0;
const OWNER: u8 = 1;
const UNWINDING: u8 = 2;
const STARTED: u8 = 3;
/// How many tasks a stack starts before it pauses for a moment: JSPI holds some of the
/// engine's stack for each until then, and Node overflowed at about 1,300 (review of M5).
const CROWDED: i32 = 256;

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
        g.nparams = 2;
        // This stack is task `id`'s, with no owner yet, not unwinding, and has started none.
        for (k, from) in [
            (TASK, Some(1)),
            (OWNER, None),
            (UNWINDING, None),
            (STARTED, None),
        ] {
            match from {
                Some(l) => g.emit(I::LocalGet(l)),
                None => g.emit(I::I32Const(0)),
            }
            let gi = g.m.global(super::GlobalKey::Task(k));
            g.emit(I::GlobalSet(gi));
        }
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
        g.emit(I::LocalGet(1));
        g.import(Import::TaskDone);
        g.emit(I::End);
        Some(g.finish((vec![ANYREF, ValType::I32], vec![ANYREF]), RUN.into()))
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

impl Gen<'_> {
    /// `Task.All` over tasks that produce `t` (decision 0059): waits for each as it
    /// finishes, keeping what it produced in its place in the list. For `Result`s, the
    /// first `Err` cancels the rest and is the answer. With `f`, the function's type: it is
    /// called on each input, at most `max` at a time, the next as one finishes.
    ///
    /// `each`: what every task produced is kept as it is, a `Result` like anything else.
    /// Generic code asks for that, whose signature says `List<T>` whatever `T` turns out to be.
    pub(super) fn task_all_body(&mut self, t: &Ty, f: Option<&Ty>, each: bool) -> Option<Body> {
        let r = if each {
            Ty::List(Box::new(t.clone()))
        } else {
            t.all_of()
        };
        let inputs = match f {
            Some(Ty::Func(ps, _, _)) => Ty::List(Box::new(ps.first()?.clone())),
            Some(_) => return None,
            None => Ty::List(Box::new(Ty::Task(Box::new(t.clone())))),
        };
        let span = Span::at(0);
        let mut g = FnGen::new(self, r.clone(), false);
        let mut params = vec![g.valtype(&inputs, span).ok()??];
        if let Some(fty) = f {
            params.push(g.valtype(fty, span).ok()??);
            params.push(ValType::I32);
        }
        g.nparams = params.len() as u32;
        let results: Vec<ValType> = g.valtype(&r, span).ok()?.into_iter().collect();
        g.open_owner(false);
        let (lin, _) = g.m.list_ty(&inputs)?;
        let group = g.new_local(ValType::EXTERNREF);
        g.import(Import::GroupOpen);
        g.emit(I::LocalSet(group));
        let n = g.new_local(ValType::I32);
        g.count(lin, 0);
        g.emit(I::LocalSet(n));
        // Where what each produced goes, unless they produce nothing.
        let produced = match t {
            Ty::Result(ok, _) if !each => Some((**ok).clone()),
            Ty::Void => None,
            t => Some(t.clone()),
        };
        let out = match &produced {
            Some(p) => {
                let (lout, _) = g.m.list_ty(&Ty::List(Box::new(p.clone())))?;
                let a = g.new_local(ref_to(lout.array));
                g.emit(I::LocalGet(n));
                g.emit(I::ArrayNewDefault(lout.array));
                g.emit(I::LocalSet(a));
                Some((lout, a))
            }
            None => None,
        };
        let i = g.new_local(ValType::I32);
        let closure = match f {
            Some(fty) => Some(g.m.closure_type(fty).ok()?),
            None => None,
        };
        // Starts the task for input `i` and adds it to the group: the input's own task, or
        // the function called on it.
        let add_next = |g: &mut FnGen| {
            g.emit(I::LocalGet(group));
            if closure.is_some() {
                g.emit(I::LocalGet(1));
            }
            g.arr(lin, 0);
            g.emit(I::LocalGet(i));
            g.emit(I::ArrayGet(lin.array));
            if let Some(base) = closure {
                g.call_local(base, 1);
            }
            g.import(Import::GroupAdd);
            g.emit(I::LocalGet(i));
            g.emit(I::I32Const(1));
            g.emit(I::I32Add);
            g.emit(I::LocalSet(i));
        };
        if closure.is_some() {
            // `max:` below 1 would start nothing; it has the harmless answer 1 (decision
            // 0041: a bad argument with a harmless answer gets it).
            g.emit(I::I32Const(1));
            g.emit(I::LocalGet(2));
            g.emit(I::LocalGet(2));
            g.emit(I::I32Const(1));
            g.emit(I::I32LtS);
            g.emit(I::Select);
            g.emit(I::LocalSet(2));
        }
        // The first ones: all of them, or as many as `max:` allows.
        g.emit(I::Block(BlockType::Empty));
        g.emit(I::Loop(BlockType::Empty));
        g.emit(I::LocalGet(i));
        g.emit(I::LocalGet(n));
        g.emit(I::I32GeS);
        if closure.is_some() {
            g.emit(I::LocalGet(i));
            g.emit(I::LocalGet(2));
            g.emit(I::I32GeS);
            g.emit(I::I32Or);
        }
        g.emit(I::BrIf(1));
        add_next(&mut g);
        g.emit(I::Br(0));
        g.emit(I::End);
        g.emit(I::End);

        // Each as it finishes.
        let k = g.new_local(ValType::I32);
        g.emit(I::Block(BlockType::Empty));
        g.emit(I::Loop(BlockType::Empty));
        g.emit(I::LocalGet(group));
        let task = g.task_global(TASK);
        g.emit(I::GlobalGet(task));
        g.pause(Import::GroupNext);
        g.emit(I::LocalSet(k));
        g.cancelled_check();
        g.emit(I::LocalGet(k));
        g.emit(I::I32Const(0));
        g.emit(I::I32LtS);
        g.emit(I::BrIf(1));
        g.emit(I::LocalGet(group));
        g.emit(I::LocalGet(k));
        g.import(Import::GroupValue);
        match (&produced, &out) {
            (Some(p), Some((lout, a))) => {
                let boxed = g.m.box_type(t).ok()?;
                g.emit(I::RefCastNullable(HeapType::Concrete(boxed)));
                g.emit(I::StructGet {
                    struct_type_index: boxed,
                    field_index: 0,
                });
                let vt = g.vt(t)?;
                let v = g.new_local(vt);
                g.emit(I::LocalSet(v));
                if !each && matches!(t, Ty::Result(..)) {
                    // An `Err`: the rest are cancelled, and it is the answer.
                    g.has_value(t, v);
                    g.emit(I::I32Eqz);
                    g.emit(I::If(BlockType::Empty));
                    g.emit(I::LocalGet(group));
                    g.emit(I::GlobalGet(task));
                    g.pause(Import::GroupCancel);
                    let e = g.held(t, v, 1, span).ok()?;
                    g.wrap_case(&r, 1, &e, span).ok()?;
                    g.close_owner();
                    g.emit(I::Return);
                    g.emit(I::End);
                    g.emit(I::LocalGet(*a));
                    g.emit(I::LocalGet(k));
                    g.held(t, v, 0, span).ok()?;
                } else {
                    g.emit(I::LocalGet(*a));
                    g.emit(I::LocalGet(k));
                    g.emit(I::LocalGet(v));
                }
                g.emit(I::ArraySet(lout.array));
                let _ = p;
            }
            _ => g.emit(I::Drop),
        }
        // With `max:`, the next input takes the place of the one that finished.
        if closure.is_some() {
            g.emit(I::LocalGet(i));
            g.emit(I::LocalGet(n));
            g.emit(I::I32LtS);
            g.emit(I::If(BlockType::Empty));
            add_next(&mut g);
            g.emit(I::End);
        }
        g.emit(I::Br(0));
        g.emit(I::End);
        g.emit(I::End);

        if let (Some(p), Some((lout, a))) = (&produced, &out) {
            g.emit(I::LocalGet(*a));
            g.emit(I::LocalGet(n));
            g.emit(I::StructNew(lout.list));
            if !each && matches!(t, Ty::Result(..)) {
                g.wrap_case(&r, 0, &Ty::List(Box::new(p.clone())), span)
                    .ok()?;
            }
        }
        g.close_owner();
        g.emit(I::End);
        Some(g.finish((params, results), "Task.All".into()))
    }

    /// `Task.Race` over tasks that produce `t`: what the first to finish produced; the
    /// others are cancelled, and it waits for them to stop.
    pub(super) fn task_race_body(&mut self, t: &Ty) -> Option<Body> {
        let span = Span::at(0);
        let tasks = Ty::List(Box::new(Ty::Task(Box::new(t.clone()))));
        let mut g = FnGen::new(self, t.clone(), false);
        let params = vec![g.valtype(&tasks, span).ok()??];
        g.nparams = 1;
        let results: Vec<ValType> = g.valtype(t, span).ok()?.into_iter().collect();
        let (lin, _) = g.m.list_ty(&tasks)?;
        let group = g.new_local(ValType::EXTERNREF);
        g.import(Import::GroupOpen);
        g.emit(I::LocalSet(group));
        let i = g.new_local(ValType::I32);
        g.emit(I::Block(BlockType::Empty));
        g.emit(I::Loop(BlockType::Empty));
        g.emit(I::LocalGet(i));
        g.count(lin, 0);
        g.emit(I::I32GeS);
        g.emit(I::BrIf(1));
        g.emit(I::LocalGet(group));
        g.arr(lin, 0);
        g.emit(I::LocalGet(i));
        g.emit(I::ArrayGet(lin.array));
        g.import(Import::GroupAdd);
        g.emit(I::LocalGet(i));
        g.emit(I::I32Const(1));
        g.emit(I::I32Add);
        g.emit(I::LocalSet(i));
        g.emit(I::Br(0));
        g.emit(I::End);
        g.emit(I::End);
        let task = g.task_global(TASK);
        g.emit(I::LocalGet(group));
        g.emit(I::GlobalGet(task));
        g.pause(Import::GroupNext);
        g.emit(I::LocalSet(i));
        g.cancelled_check();
        g.emit(I::LocalGet(i));
        g.emit(I::I32Const(0));
        g.emit(I::I32LtS);
        g.emit(I::If(BlockType::Empty));
        g.string_const("`Task.Race` of no tasks: nothing can finish first");
        g.import(Import::Panic);
        g.emit(I::Unreachable);
        g.emit(I::End);
        let first = g.new_local(ANYREF);
        g.emit(I::LocalGet(group));
        g.emit(I::LocalGet(i));
        g.import(Import::GroupValue);
        g.emit(I::LocalSet(first));
        g.emit(I::LocalGet(group));
        g.emit(I::GlobalGet(task));
        g.pause(Import::GroupCancel);
        if g.vt(t).is_some() {
            let boxed = g.m.box_type(t).ok()?;
            g.emit(I::LocalGet(first));
            g.emit(I::RefCastNullable(HeapType::Concrete(boxed)));
            g.emit(I::StructGet {
                struct_type_index: boxed,
                field_index: 0,
            });
        }
        g.emit(I::End);
        Some(g.finish((params, results), "Task.Race".into()))
    }
}

impl Gen<'_> {
    /// A stream's `Where`, `Select` or `Take` (`Member::StreamOp`): pulls each item from
    /// the stream it is given, in its first parameter, and yields what it keeps. It closes
    /// that stream on its way out, however it leaves.
    pub(super) fn stream_op_body(&mut self, op: u8, t: &Ty, with: &Ty) -> Option<Body> {
        let span = Span::at(0);
        let mut g = FnGen::new(self, Ty::Void, false);
        let wvt = g.valtype(with, span).ok()??;
        g.nparams = 2;
        g.open_owner(false);
        g.streams.insert(0);
        g.scoped.push((0, g.scopes.len(), g.labels.len()));
        let boxed = g.m.box_type(t).ok()?;
        let tvt = g.vt(t)?;
        let closure = match with {
            Ty::Func(..) => Some(g.m.closure_type(with).ok()?),
            _ => None,
        };
        let task = g.task_global(TASK);
        let got = g.new_local(ANYREF);
        let count = g.new_local(ValType::I32);
        g.emit(I::Block(BlockType::Empty));
        g.emit(I::Loop(BlockType::Empty));
        if op == 2 {
            // `Take(n)`: no more once `n` are given.
            g.emit(I::LocalGet(count));
            g.emit(I::LocalGet(1));
            g.emit(I::I32GeS);
            g.emit(I::BrIf(1));
        }
        g.emit(I::LocalGet(0));
        g.emit(I::GlobalGet(task));
        g.pause(Import::StreamNext);
        g.emit(I::LocalSet(got));
        g.cancelled_check();
        g.emit(I::LocalGet(got));
        g.emit(I::RefIsNull);
        g.emit(I::BrIf(1));
        // The item itself, out of its box.
        let unbox = |g: &mut FnGen| {
            g.emit(I::LocalGet(got));
            g.emit(I::RefCastNullable(HeapType::Concrete(boxed)));
            g.emit(I::StructGet {
                struct_type_index: boxed,
                field_index: 0,
            });
        };
        let give = |g: &mut FnGen| {
            g.emit(I::GlobalGet(task));
            g.pause(Import::StreamYield);
            g.cancelled_check();
        };
        match (op, closure, with) {
            (0, Some(base), _) => {
                g.emit(I::LocalGet(1));
                unbox(&mut g);
                g.call_local(base, 1);
                g.emit(I::If(BlockType::Empty));
                g.emit(I::LocalGet(got));
                give(&mut g);
                g.emit(I::End);
            }
            (1 | 3, Some(base), Ty::Func(_, r, _)) => {
                g.emit(I::LocalGet(1));
                unbox(&mut g);
                g.call_local(base, 1);
                match &**r {
                    // A function that starts a task: each is awaited as its item is pulled.
                    Ty::Task(_) if op == 1 => {
                        g.emit(I::GlobalGet(task));
                        g.pause(Import::TaskAwait);
                        g.cancelled_check();
                    }
                    u => {
                        let ub = g.m.box_type(u).ok()?;
                        g.emit(I::StructNew(ub));
                    }
                }
                give(&mut g);
            }
            (2, None, _) => {
                g.emit(I::LocalGet(got));
                give(&mut g);
                g.emit(I::LocalGet(count));
                g.emit(I::I32Const(1));
                g.emit(I::I32Add);
                g.emit(I::LocalSet(count));
            }
            _ => return None,
        }
        g.emit(I::Br(0));
        g.emit(I::End);
        g.emit(I::End);
        let _ = tvt;
        g.close_stream(0);
        g.scoped.clear();
        g.close_owner();
        g.emit(I::End);
        let name = match op {
            0 => "Stream.Where",
            2 => "Stream.Take",
            _ => "Stream.Select",
        };
        Some(g.finish((vec![ValType::EXTERNREF, wvt], Vec::new()), name.into()))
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
        // Its owner: this call's, made now if this is the first task it starts.
        let owner = self.task_global(OWNER);
        self.emit(I::GlobalGet(owner));
        self.emit(I::I32Eqz);
        self.emit(I::If(BlockType::Empty));
        self.import(Import::OwnerOpen);
        self.emit(I::GlobalSet(owner));
        self.emit(I::End);
        self.emit(I::GlobalGet(owner));
        self.pause(Import::TaskStart);
        // Every task started before this stack next pauses holds on to some of the engine's
        // stack, so a stack that has started many pauses for a moment (review of M5).
        let started = self.task_global(STARTED);
        self.emit(I::GlobalGet(started));
        self.emit(I::I32Const(CROWDED));
        self.emit(I::I32GeS);
        self.emit(I::If(BlockType::Empty));
        let task = self.task_global(TASK);
        self.emit(I::GlobalGet(task));
        self.pause(Import::TaskBreathe);
        self.emit(I::End);
        Ok(Ty::Task(Box::new(ret.clone())))
    }

    /// `Task.All(...)` and `Task.Race(...)` (decision 0059): a call to the helper for the
    /// type, which is a plain call when awaited where it is made, as an `async` function's
    /// is, and otherwise starts it as a task.
    pub(super) fn task_call(&mut self, name: &Ident, args: &[Arg], span: Span) -> R<Ty> {
        let Ty::Task(r) = self.ty_at(span) else {
            return Err(());
        };
        let direct = self.awaited_here(span);
        let given: Vec<&Arg> = args.iter().filter(|a| a.name.is_none()).collect();
        let max = args.iter().find(|a| a.name.is_some());
        let first = given.first().ok_or(())?;
        let lt = self.ty(&first.value);
        // The checker says what comes back. In a generic function it knew no more of what the
        // tasks produce than `T`, and promised a list of those. Two things it says nothing of:
        // tasks that produce nothing have no list to keep it in, and where nobody reads the
        // list the first `Err` still ends the batch, as it did in every `0.1.x` before this
        // was told apart (`docs/promises.md`).
        let unread = self.unread.take() == Some((span.start, span.end));
        let each = |t: &Ty| !unread && *t != Ty::Void && matches!(&*r, Ty::List(e) if **e == *t);
        let mut stack = vec![self.valtype(&lt, span)?.ok_or(())?];
        let member = if given.len() == 1 {
            let Ty::List(inner) = &lt else {
                return Err(());
            };
            let Ty::Task(t) = &**inner else {
                return Err(());
            };
            if self.expr_as(&first.value, &lt)? == Ty::Never {
                return Ok(Ty::Never);
            }
            match name.name.as_str() {
                "Race" => Member::TaskRace((**t).clone()),
                _ => Member::TaskAll((**t).clone(), None, each(t)),
            }
        } else {
            let f = given.get(1).ok_or(())?;
            // A function that gives a `T` stands for one that gives a `Task<T>` (decision
            // 0078): `expr_as`, below, makes it one.
            let fty = match self.ty(&f.value) {
                Ty::Func(ps, r, caps) if !matches!(&*r, Ty::Task(_)) => {
                    Ty::Func(ps, Box::new(Ty::Task(r)), caps)
                }
                other => other,
            };
            let Ty::Func(_, fr, _) = &fty else {
                return Err(());
            };
            let Ty::Task(t) = &**fr else {
                return Err(());
            };
            let t = (**t).clone();
            stack.push(self.valtype(&fty, f.value.span)?.ok_or(())?);
            stack.push(ValType::I32);
            if self.expr_as(&first.value, &lt)? == Ty::Never
                || self.expr_as(&f.value, &fty)? == Ty::Never
            {
                return Ok(Ty::Never);
            }
            match max {
                Some(m) => {
                    if self.expr_as(&m.value, &Ty::Int)? == Ty::Never {
                        return Ok(Ty::Never);
                    }
                }
                // No limit: every input starts at once.
                None => self.emit(I::I32Const(i32::MAX)),
            }
            let each = each(&t);
            Member::TaskAll(t, Some(fty.clone()), each)
        };
        let key = self.m.member_key(member);
        self.m.func(key);
        if direct {
            self.call(key);
            self.unwind_check();
            return Ok((*r).clone());
        }
        self.start_task(key, &stack, &r, span)
    }

    /// With a producer's arguments on the stack (`stack`: their Wasm types): makes the
    /// stream whose producer runs `body` on them, and runs nothing yet (decision 0060). Its
    /// owner is the owner of the code making it, made now if this is the first.
    pub(super) fn make_stream(
        &mut self,
        body: FuncKey,
        stack: &[ValType],
        item: &Ty,
        span: Span,
    ) -> R<Ty> {
        let _ = span;
        let (env, code) = self.m.task_start(body, stack, None);
        let held: Vec<u32> = stack.iter().map(|vt| self.new_local(*vt)).collect();
        for l in held.iter().rev() {
            self.emit(I::LocalSet(*l));
        }
        self.emit(I::RefFunc(code));
        for l in &held {
            self.emit(I::LocalGet(*l));
        }
        self.emit(I::StructNew(env));
        let run = self.m.member_key(Member::TaskRun);
        self.m.func(run);
        if !self.m.host_exports.iter().any(|(_, k)| *k == run) {
            self.m.host_exports.push((RUN.to_string(), run));
        }
        let owner = self.task_global(OWNER);
        self.emit(I::GlobalGet(owner));
        self.emit(I::I32Eqz);
        self.emit(I::If(BlockType::Empty));
        self.import(Import::OwnerOpen);
        self.emit(I::GlobalSet(owner));
        self.emit(I::End);
        self.emit(I::GlobalGet(owner));
        self.import(Import::StreamMake);
        Ok(Ty::Stream(Box::new(item.clone())))
    }

    /// `yield value;` in an `async Stream<T>` function (decision 0060): hands the item to
    /// the code that asked for it and pauses until the next is asked for.
    pub(super) fn yield_expr(&mut self, value: &Expr, span: Span) -> R<Ty> {
        let Some(item) = self.yields.clone() else {
            return Err(());
        };
        if self.expr_as(value, &item)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let boxed = self.m.box_type(&item).map_err(|_| ())?;
        let _ = span;
        self.emit(I::StructNew(boxed));
        let task = self.task_global(TASK);
        self.emit(I::GlobalGet(task));
        self.pause(Import::StreamYield);
        self.cancelled_check();
        Ok(Ty::Void)
    }

    /// `s.Where(f)`, `s.Select(f)`, `s.Take(n)` on a stream (decision 0060): a new stream,
    /// made now and run only when pulled, whose producer pulls from `s`.
    pub(super) fn stream_call(
        &mut self,
        base: &Expr,
        bt: &Ty,
        name: &Ident,
        args: &[Arg],
        span: Span,
    ) -> R<Ty> {
        let Ty::Stream(t) = bt else {
            return Err(());
        };
        let Ty::Stream(out) = self.ty_at(span) else {
            return Err(());
        };
        let (op, with) = match (name.name.as_str(), args) {
            ("Where", [f]) => (0, self.ty(&f.value)),
            ("Select", [f]) => {
                let f = self.ty(&f.value);
                // A stream of the tasks themselves, where that is what the checker says comes
                // back: in a generic function, which knows no more of what `f` gives than `U`.
                let as_is = matches!(&f, Ty::Func(_, r, _) if **r == *out);
                (if as_is { 3 } else { 1 }, f)
            }
            ("Take", [_]) => (2, Ty::Int),
            (other, _) => return self.unsupported(&format!("`Stream.{other}`"), 4, name.span),
        };
        let wvt = self.valtype(&with, span)?.ok_or(())?;
        if self.expr_as(base, bt)? == Ty::Never || self.expr_as(&args[0].value, &with)? == Ty::Never
        {
            return Ok(Ty::Never);
        }
        if op == 2 {
            // Below 0 is 0 (decision 0041: a harmless answer).
            let n = self.new_local(ValType::I32);
            self.emit(I::LocalTee(n));
            self.emit(I::I32Const(0));
            self.emit(I::LocalGet(n));
            self.emit(I::I32Const(0));
            self.emit(I::I32GtS);
            self.emit(I::Select);
        }
        let key = self.m.member_key(Member::StreamOp(op, (**t).clone(), with));
        self.m.func(key);
        self.make_stream(key, &[ValType::EXTERNREF, wvt], &out, span)
    }

    /// Closes the stream in local `s`, on a way out of the `await foreach` pulling from it:
    /// a producer still running is cancelled, and this waits for it to stop.
    pub(super) fn close_stream(&mut self, s: u32) {
        self.emit(I::LocalGet(s));
        let task = self.task_global(TASK);
        self.emit(I::GlobalGet(task));
        self.pause(Import::StreamClose);
    }

    /// `await foreach (pat in iter) body` over a stream (decision 0060): asks for each item
    /// in turn, pausing until it arrives. Any way out of the loop but its end closes the
    /// stream.
    pub(super) fn await_foreach(&mut self, pat: &Pattern, iter: &Expr, body: &Expr) -> R {
        let t = self.ty(iter);
        let Ty::Stream(item) = &t else {
            // Not checked as a stream, so it comes from what can't be built: that says so.
            self.expr(iter)?;
            let (what, phase) = super::type_feature(&t);
            return self.unsupported(&what, phase, iter.span);
        };
        let item = (**item).clone();
        let (Ok(boxed), Some(ivt)) = (self.m.box_type(&item), self.vt(&item)) else {
            // What makes the stream says why, if it can't be built either (`Llm.Stream`).
            self.expr(iter)?;
            let (what, phase) = super::type_feature(&item);
            return self.unsupported(&what, phase, iter.span);
        };
        if self.expr_as(iter, &t)? == Ty::Never {
            return Ok(());
        }
        let s = self.new_local(ValType::EXTERNREF);
        self.emit(I::LocalSet(s));
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(super::Label::Break);
        // `break`, `return`, `?` and unwinding close it; `continue` doesn't.
        self.streams.insert(s);
        self.scoped.push((s, self.scopes.len(), self.labels.len()));
        self.emit(I::Loop(BlockType::Empty));
        self.labels.push(super::Label::Plain);
        let task = self.task_global(TASK);
        let got = self.new_local(ANYREF);
        self.emit(I::LocalGet(s));
        self.emit(I::GlobalGet(task));
        self.pause(Import::StreamNext);
        self.emit(I::LocalSet(got));
        self.cancelled_check();
        // No item: the stream has ended.
        self.emit(I::LocalGet(got));
        self.emit(I::RefIsNull);
        self.emit(I::BrIf(1));
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(super::Label::Continue);
        self.scopes.push(std::collections::HashMap::new());
        let x = self.new_local(ivt);
        self.emit(I::LocalGet(got));
        self.emit(I::RefCastNullable(HeapType::Concrete(boxed)));
        self.emit(I::StructGet {
            struct_type_index: boxed,
            field_index: 0,
        });
        self.emit(I::LocalSet(x));
        let mut binds = Vec::new();
        let r = self.pattern(pat, x, &item, None, &mut binds).and_then(|_| {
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
        // Run to its end: nothing to close.
        self.scoped.retain(|e| e.0 != s);
        self.labels.pop();
        self.emit(I::End);
        Ok(())
    }

    /// `await inner`.
    pub(super) fn await_expr(&mut self, inner: &Expr, span: Span) -> R<Ty> {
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
    pub(super) fn await_value(&mut self, t: &Ty, span: Span) -> R<Ty> {
        match t {
            Ty::Task(inner) => {
                let task = self.task_global(TASK);
                self.emit(I::GlobalGet(task));
                self.pause(Import::TaskAwait);
                self.cancelled_check();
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

    /// Readies a function whose maker has key `maker` and which produces `item`, if it is
    /// an `async Stream<T>`: its body (`body`), which yields, or else its maker, which
    /// makes the stream and runs nothing.
    pub(super) fn producer_of(&mut self, maker: FuncKey, item: Option<Ty>, body: bool) {
        let Some(item) = item else {
            return;
        };
        if body {
            self.yields = Some(item);
            return;
        }
        let of = match maker {
            FuncKey::User(i) => Member::Fn(i, Vec::new()),
            FuncKey::Member(id) => self.m.members[id as usize].clone(),
            _ => return,
        };
        let key = self.m.member_key(Member::ProducerBody(Box::new(of)));
        self.m.func(key);
        self.producer = Some((key, item));
    }

    fn task_global(&mut self, k: u8) -> u32 {
        self.m.global(super::GlobalKey::Task(k))
    }

    /// Calls `import`, which may pause this stack: the task globals are saved around it,
    /// since other stacks run while this one waits.
    pub(super) fn pause(&mut self, import: Import) {
        self.pause_on(Some(import), None);
    }

    /// The same, around a call to an `async extern`'s import.
    pub(super) fn pause_call(&mut self, key: FuncKey) {
        self.pause_on(None, Some(key));
    }

    /// The task this code runs in, for a host function that pauses it.
    pub(super) fn task_id(&mut self) {
        let task = self.task_global(TASK);
        self.emit(I::GlobalGet(task));
    }

    fn pause_on(&mut self, import: Option<Import>, key: Option<FuncKey>) {
        let saved = match self.saved {
            Some(l) => l,
            None => {
                let l = self.new_local(ValType::I32);
                for _ in 1..GLOBALS.len() {
                    self.new_local(ValType::I32);
                }
                self.saved = Some(l);
                l
            }
        };
        for k in 0..GLOBALS.len() as u8 {
            let g = self.task_global(k);
            self.emit(I::GlobalGet(g));
            self.emit(I::LocalSet(saved + k as u32));
        }
        match (import, key) {
            (Some(i), _) => self.import(i),
            (None, Some(k)) => self.call(k),
            (None, None) => {}
        }
        for k in 0..STARTED {
            let g = self.task_global(k);
            self.emit(I::LocalGet(saved + k as u32));
            self.emit(I::GlobalSet(g));
        }
        // Starting a task adds one to what this stack has started; any other pause was one,
        // and it starts counting again.
        let g = self.task_global(STARTED);
        if import == Some(Import::TaskStart) {
            self.emit(I::LocalGet(saved + STARTED as u32));
            self.emit(I::I32Const(1));
            self.emit(I::I32Add);
        } else {
            self.emit(I::I32Const(0));
        }
        self.emit(I::GlobalSet(g));
    }

    /// Starts an owner's frame: an `async` body, the program's statements or a test. Its
    /// owner is made only when it starts a task (decision 0059). `hands`: what it still
    /// has running when it finishes goes to its caller's owner, for a function whose
    /// result type holds a task.
    pub(super) fn open_owner(&mut self, hands: bool) {
        let outer = self.new_local(ValType::I32);
        let owner = self.task_global(OWNER);
        self.emit(I::GlobalGet(owner));
        self.emit(I::LocalSet(outer));
        self.emit(I::I32Const(0));
        self.emit(I::GlobalSet(owner));
        self.owner_frame = Some((outer, hands));
    }

    /// Ends an owner's frame, on any way out of it: cancels what its owner still has
    /// running and waits for it to stop (or hands it on), and puts back its caller's.
    pub(super) fn close_owner(&mut self) {
        // `Log.With`'s attributes are the function's, whatever way it leaves (decision 0087).
        self.close_with();
        let Some((outer, hands)) = self.owner_frame else {
            return;
        };
        let owner = self.task_global(OWNER);
        self.emit(I::GlobalGet(owner));
        self.emit(I::If(BlockType::Empty));
        if hands {
            self.emit(I::LocalGet(outer));
            self.emit(I::I32Eqz);
            self.emit(I::If(BlockType::Empty));
            self.import(Import::OwnerOpen);
            self.emit(I::LocalSet(outer));
            self.emit(I::End);
            self.emit(I::GlobalGet(owner));
            self.emit(I::LocalGet(outer));
            self.import(Import::OwnerHand);
        } else {
            self.emit(I::GlobalGet(owner));
            let task = self.task_global(TASK);
            self.emit(I::GlobalGet(task));
            self.pause(Import::OwnerClose);
        }
        self.emit(I::End);
        self.emit(I::LocalGet(outer));
        self.emit(I::GlobalSet(owner));
    }

    /// `await Host.Sleep(nanos)` in a standard namespace (decision 0077): a pause the loader
    /// ends after that long, or when the task is cancelled, which then unwinds.
    pub(super) fn host_sleep(&mut self, nanos: &Expr) -> R<Ty> {
        let task = self.task_global(TASK);
        self.emit(I::GlobalGet(task));
        if self.expr_as(nanos, &Ty::Long)? == Ty::Never {
            return Ok(Ty::Never);
        }
        self.pause(Import::HostSleep);
        self.cancelled_check();
        Ok(Ty::Void)
    }

    /// `await Host.Finishes(task, nanos)` in `Std.Time` (decision 0077): a pause that ends
    /// when the task does, giving true, or after that long, giving false with the task
    /// cancelled.
    pub(super) fn host_finishes(&mut self, task: &Expr, nanos: &Expr) -> R<Ty> {
        let me = self.task_global(TASK);
        self.emit(I::GlobalGet(me));
        let t = self.ty(task);
        if self.expr_as(task, &t)? == Ty::Never {
            return Ok(Ty::Never);
        }
        if self.expr_as(nanos, &Ty::Long)? == Ty::Never {
            return Ok(Ty::Never);
        }
        self.pause(Import::HostFinishes);
        self.cancelled_check();
        Ok(Ty::Bool)
    }

    /// After a pause: if the task is being cancelled, or what it waited for was, it
    /// unwinds.
    pub(super) fn cancelled_check(&mut self) {
        let task = self.task_global(TASK);
        self.emit(I::GlobalGet(task));
        self.import(Import::TaskState);
        self.emit(I::If(BlockType::Empty));
        self.emit(I::I32Const(1));
        let unwinding = self.task_global(UNWINDING);
        self.emit(I::GlobalSet(unwinding));
        self.leave_unread();
        self.emit(I::End);
    }

    /// After a plain call to an `async` function: if the task is unwinding, so does this.
    pub(super) fn unwind_check(&mut self) {
        let unwinding = self.task_global(UNWINDING);
        self.emit(I::GlobalGet(unwinding));
        self.emit(I::If(BlockType::Empty));
        self.leave_unread();
        self.emit(I::End);
    }

    /// Leaves the function as `return` does, with a value nothing will read (decision
    /// 0059): each `using` buffer is released and the owner closed on the way.
    fn leave_unread(&mut self) {
        let ret = self.ret.clone();
        if let Ok(Some(vt)) = self.m.valtype_of(&ret) {
            self.emit(default_of(vt));
        }
        self.free_scoped(0);
        self.close_owner();
        self.emit(I::Return);
    }
}

/// A value of the Wasm type `vt`: zero, or null.
fn default_of(vt: ValType) -> I<'static> {
    match vt {
        ValType::I32 => I::I32Const(0),
        ValType::I64 => I::I64Const(0),
        ValType::F32 => I::F32Const(0.0.into()),
        ValType::F64 => I::F64Const(0.0.into()),
        ValType::V128 => I::V128Const(0),
        ValType::Ref(r) => I::RefNull(r.heap_type),
    }
}

impl Gen<'_> {
    /// Whether a value of type `t` can hold a task or a stream, anywhere in it: in its type
    /// arguments, or in a field of a record, a class or an enum's case. An `async` function
    /// giving one hands what it still has running to its caller's owner (decision 0047).
    pub(super) fn holds_work(&self, t: &Ty) -> bool {
        self.holds_work_in(t, &mut Vec::new())
    }

    fn holds_work_in(&self, t: &Ty, seen: &mut Vec<Ty>) -> bool {
        if matches!(t, Ty::Task(_) | Ty::Stream(_)) {
            return true;
        }
        if t.parts().into_iter().any(|p| self.holds_work_in(p, seen)) {
            return true;
        }
        if !matches!(t, Ty::Named(..)) || seen.contains(t) {
            return false;
        }
        seen.push(t.clone());
        let Some(def) = self.def_of(t) else {
            return false;
        };
        let args = match t {
            Ty::Named(_, args) => args.clone(),
            _ => Vec::new(),
        };
        let subst: Vec<(String, Ty)> = def.generics.iter().cloned().zip(args).collect();
        let fields: Vec<Ty> = def
            .fields
            .iter()
            .map(|f| f.ty.subst(&subst))
            .chain(
                def.cases
                    .iter()
                    .flat_map(|c| c.fields.iter().flatten().map(|f| f.ty.subst(&subst))),
            )
            .collect();
        fields.iter().any(|f| self.holds_work_in(f, seen))
    }
}

impl Gen<'_> {
    /// The producer of a stream from the host (decision 0085), given the handle `open`
    /// made: waits for each item (`next`, a pause the loader ends when the iterator gives
    /// one, finishes, or the task is cancelled, when it tells the iterator it's done), takes
    /// it with a result's checks (`take`), and yields it. Left at a `yield`, it tells the
    /// iterator itself (`close`).
    pub(super) fn host_stream_body(&mut self, key: &str, item: &Ty) -> Option<Body> {
        let at = |m: &Gen, name: String| {
            m.externs
                .iter()
                .position(|x| x.name == name)
                .map(|k| FuncKey::Extern(k as u32))
        };
        let open = at(self, key.to_string())?;
        let FuncKey::Extern(opens) = open else {
            return None;
        };
        let params = self.externs[opens as usize].sig.0.clone();
        let next = at(self, format!("{key}#next"))?;
        let take = at(self, format!("{key}#take"))?;
        let close = at(self, format!("{key}#close"))?;
        let mut g = FnGen::new(self, Ty::Void, false);
        g.nparams = params.len() as u32;
        g.open_owner(false);
        let boxed = g.m.box_type(item).ok()?;
        let raw = super::crosses_as_itself(item) || g.m.is_host(item);
        let task = g.task_global(TASK);
        // The call itself, made when the stream is first asked for an item: a stream that
        // is made and never read runs nothing of the JavaScript (chapter 4).
        let h = g.new_local(ValType::EXTERNREF);
        for k in 0..params.len() {
            g.emit(I::LocalGet(k as u32));
        }
        g.call(open);
        g.emit(I::LocalSet(h));
        g.emit(I::Block(BlockType::Empty));
        g.emit(I::Loop(BlockType::Empty));
        g.task_id();
        g.emit(I::LocalGet(h));
        g.pause_call(next);
        let ready = g.new_local(ValType::I32);
        g.emit(I::LocalSet(ready));
        g.cancelled_check();
        g.emit(I::LocalGet(ready));
        g.emit(I::I32Eqz);
        g.emit(I::BrIf(1));
        g.emit(I::LocalGet(h));
        g.call(take);
        if !raw {
            g.plain_in(item);
        }
        g.emit(I::StructNew(boxed));
        g.emit(I::GlobalGet(task));
        g.pause(Import::StreamYield);
        g.emit(I::GlobalGet(task));
        g.import(Import::TaskState);
        g.emit(I::If(BlockType::Empty));
        g.emit(I::LocalGet(h));
        g.call(close);
        g.emit(I::End);
        g.cancelled_check();
        g.emit(I::Br(0));
        g.emit(I::End);
        g.emit(I::End);
        g.close_owner();
        g.emit(I::End);
        Some(g.finish((params, Vec::new()), format!("{key}.stream")))
    }
}
