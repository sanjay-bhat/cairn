//! Code generation: WebAssembly output (Phase 1, milestone 3).
//!
//! Milestone 3 compiles the scalar core of the language: `bool`, `byte`, `int`, `long`,
//! `float`, `double`, functions, locals, `if`, `match` on numbers, `while`, `for`, `foreach`
//! over a range, and enough of `string` to print results. Anything else is reported as
//! C0301 with the phase that brings it. Decision 0013 explains the choices.
//!
//! The generator works straight from the syntax tree and the checker's types (`Analysis`):
//! there's no intermediate representation yet. Function and global indices are virtual while
//! bodies are generated, because imports must come first in Wasm's index spaces and we only
//! know which imports a program needs once its code is generated. `finish` renumbers them.

mod runtime;

use crate::check::ty::{Ty, PRIMITIVE_NAMES};
use crate::check::{Analysis, Types};
use crate::diag::{Diagnostic, Span};
use crate::syntax::ast::*;
use crate::syntax::outline::type_str;
use runtime::{Helper, Import};
use std::collections::HashMap;
use wasm_encoder::{
    BlockType, CodeSection, ConstExpr, EntityType, ExportKind, ExportSection, Function,
    FunctionSection, GlobalSection, GlobalType, HeapType, ImportSection, Instruction, Module,
    NameMap, NameSection, RefType, TypeSection, ValType,
};

pub use runtime::loader_js;

/// The WebAssembly module for a program, or the reasons it can't be built yet.
pub fn compile(file: &File, analysis: &Analysis) -> Result<Vec<u8>, Vec<Diagnostic>> {
    crate::with_big_stack(|| {
        let mut m = Gen::new(file, &analysis.types);
        m.program();
        if !m.diags.is_empty() {
            let mut diags = m.diags;
            diags.sort_by_key(|d| d.span.start);
            return Err(diags);
        }
        if let Some(k) = m
            .func_keys
            .iter()
            .find(|k| !matches!(k, FuncKey::Import(_)) && !m.bodies.contains_key(k))
        {
            return Err(vec![internal_error(&format!(
                "no code was generated for {k:?}"
            ))]);
        }
        let bytes = m.finish();
        if let Err(e) = validate(&bytes) {
            return Err(vec![internal_error(&format!(
                "the generated WebAssembly is invalid: {e}"
            ))]);
        }
        Ok(bytes)
    })
}

fn internal_error(detail: &str) -> Diagnostic {
    Diagnostic::error(
        "C0399",
        format!("internal compiler error: {detail}"),
        Span::new(0, 0),
    )
    .with_note("this is a bug in Cairn; please report it with the program that caused it")
}

/// Checks a module with the same rules as the engines that will run it.
pub fn validate(bytes: &[u8]) -> Result<(), String> {
    wasmparser::Validator::new()
        .validate_all(bytes)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Lowercase name of the exported entry point that runs the top-level statements or `Main`.
pub const ENTRY: &str = "main";

/// Whether a module built by `compile` has something to run: top-level statements or `Main`.
pub fn has_entry(wasm: &[u8]) -> bool {
    wasmparser::Parser::new(0).parse_all(wasm).any(|p| match p {
        Ok(wasmparser::Payload::ExportSection(s)) => {
            s.into_iter().any(|e| e.is_ok_and(|e| e.name == ENTRY))
        }
        _ => false,
    })
}

// ---------------------------------------------------------------------------- index spaces

/// A function before it has its final index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum FuncKey {
    Import(Import),
    Helper(Helper),
    /// A top-level function, by its position in `Gen::fns`.
    User(usize),
    /// The top-level statements.
    Main,
}

/// A global before it has its final index.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum GlobalKey {
    /// A string constant, imported from the `'` module (JS String Builtins' constants).
    Str(String),
    /// A top-level `let` or `var`, by its position in `Gen::globals`.
    User(usize),
}

/// A function type: parameters and results.
type Sig = (Vec<ValType>, Vec<ValType>);

struct UserFn<'a> {
    decl: &'a FnDecl,
    public: bool,
    params: Vec<Ty>,
    ret: Ty,
    span: Span,
}

struct UserGlobal {
    name: String,
    ty: Ty,
}

/// Generated code for one function.
struct Body {
    sig: Sig,
    locals: Vec<ValType>,
    code: Vec<Instruction<'static>>,
    name: String,
}

struct Gen<'a> {
    file: &'a File,
    types: &'a Types,
    diags: Vec<Diagnostic>,
    fns: Vec<UserFn<'a>>,
    fn_names: HashMap<String, usize>,
    globals: Vec<UserGlobal>,
    global_names: HashMap<String, usize>,
    func_keys: Vec<FuncKey>,
    func_ids: HashMap<FuncKey, u32>,
    global_keys: Vec<GlobalKey>,
    global_ids: HashMap<GlobalKey, u32>,
    bodies: HashMap<FuncKey, Body>,
    /// Top-level bindings in the order the top-level statements declare them.
    next_global: usize,
    /// The function the entry export points at: `Main` for top-level statements, or the
    /// user's `Main` function.
    entry: Option<FuncKey>,
}

impl<'a> Gen<'a> {
    fn new(file: &'a File, types: &'a Types) -> Gen<'a> {
        Gen {
            file,
            types,
            diags: Vec::new(),
            fns: Vec::new(),
            fn_names: HashMap::new(),
            globals: Vec::new(),
            global_names: HashMap::new(),
            func_keys: Vec::new(),
            func_ids: HashMap::new(),
            global_keys: Vec::new(),
            global_ids: HashMap::new(),
            bodies: HashMap::new(),
            next_global: 0,
            entry: None,
        }
    }

    fn func(&mut self, key: FuncKey) -> u32 {
        if let Some(&id) = self.func_ids.get(&key) {
            return id;
        }
        let id = self.func_keys.len() as u32;
        self.func_keys.push(key);
        self.func_ids.insert(key, id);
        id
    }

    fn global(&mut self, key: GlobalKey) -> u32 {
        if let Some(&id) = self.global_ids.get(&key) {
            return id;
        }
        let id = self.global_keys.len() as u32;
        self.global_keys.push(key.clone());
        self.global_ids.insert(key, id);
        id
    }

    fn unsupported(&mut self, what: &str, phase: u8, span: Span) {
        // One error per piece of code: a second one inside or around the first is the same
        // problem seen again.
        if self.diags.iter().any(|d| {
            d.span.start < span.end.max(span.start + 1)
                && span.start < d.span.end.max(d.span.start + 1)
        }) {
            return;
        }
        self.diags.push(
            Diagnostic::error(
                "C0301",
                format!("{what} can't be compiled to WebAssembly yet"),
                span,
            )
            .with_label("not supported by `cairn build` yet")
            .with_note(format!(
                "Phase {phase} of the roadmap adds this; `cairn check` already checks it"
            )),
        );
    }

    // ------------------------------------------------------------------------ the program

    fn program(&mut self) {
        let file = self.file;
        // Pass 1: functions and top-level bindings, so code can refer to ones declared later.
        for d in &file.decls {
            match d {
                TopDecl::Item(item) => self.declare_item(item),
                TopDecl::Stmt(Stmt {
                    kind: StmtKind::Let { pat, ty, init, .. },
                    ..
                }) => self.declare_global(pat, ty.as_ref(), init.as_ref()),
                _ => {}
            }
        }
        // Pass 2: function bodies.
        for i in 0..self.fns.len() {
            let f = &self.fns[i];
            if f.decl.is_async || !f.decl.generics.is_empty() || f.decl.body.is_none() {
                continue; // reported where they're called
            }
            let key = FuncKey::User(i);
            self.func(key);
            self.user_body(i);
        }
        let stmts: Vec<&Stmt> = file
            .decls
            .iter()
            .filter_map(|d| match d {
                TopDecl::Stmt(s) => Some(s),
                _ => None,
            })
            .collect();
        if !stmts.is_empty() {
            self.func(FuncKey::Main);
            self.main_body(&stmts);
            self.entry = Some(FuncKey::Main);
        } else if let Some(&i) = self.fn_names.get("Main") {
            let f = &self.fns[i];
            let ok_ret = matches!(f.ret, Ty::Void | Ty::Int);
            let problem = if f.decl.is_async {
                Some("`Main` can't be `async` yet (Phase 4 brings `async`)")
            } else if !f.decl.generics.is_empty() {
                Some("`Main` can't be generic")
            } else if !f.params.is_empty() {
                Some("`Main` takes no parameters")
            } else if !ok_ret {
                Some("`Main` must return `void` or `int`")
            } else {
                None
            };
            match problem {
                Some(message) => {
                    let span = f.span;
                    self.diags.push(
                        Diagnostic::error("C0302", message, span)
                            .with_label("the program's entry point")
                            .with_note("write `void Main()`, or `int Main()` to set the exit code"),
                    );
                }
                None if self.bodies.contains_key(&FuncKey::User(i)) => {
                    self.entry = Some(FuncKey::User(i));
                }
                None => {}
            }
        }
        // Helpers can call imports and other helpers; generate until nothing new appears.
        let mut done = 0;
        while done < self.func_keys.len() {
            let key = self.func_keys[done];
            done += 1;
            if let FuncKey::Helper(h) = key {
                if !self.bodies.contains_key(&key) {
                    let body = runtime::helper_body(h, &mut |k| self.func(FuncKey::Import(k)));
                    self.bodies.insert(key, body);
                }
            }
        }
    }

    fn declare_item(&mut self, item: &'a Item) {
        let ItemKind::Function(decl) = &item.kind else {
            return; // types, tests and evals aren't code yet; using them is reported
        };
        let mut params = Vec::new();
        for p in &decl.params {
            params.push(match &p.ty {
                Some(t) => scalar_type(t).unwrap_or(Ty::Unknown),
                None => Ty::Unknown,
            });
        }
        let ret = scalar_type(&decl.ret).unwrap_or(Ty::Unknown);
        if self.fn_names.contains_key(&decl.name.name) {
            return; // the checker reported C0211
        }
        self.fn_names.insert(decl.name.name.clone(), self.fns.len());
        self.fns.push(UserFn {
            decl,
            public: item.public,
            params,
            ret,
            span: decl.name.span,
        });
    }

    /// Makes the globals for a top-level `let`: one per name, as `global_count` says.
    fn declare_global(&mut self, pat: &Pattern, ty: Option<&Type>, init: Option<&Expr>) {
        match &pat.kind {
            PatternKind::Name(id) => {
                let t = match (ty, init) {
                    (Some(t), _) => scalar_type(t).unwrap_or(Ty::Unknown),
                    (None, Some(e)) => self.types.of(e),
                    (None, None) => Ty::Unknown,
                };
                self.add_global(&id.name, t);
            }
            PatternKind::Tuple(pats) => {
                let elems = match init {
                    Some(Expr {
                        kind: ExprKind::Tuple(es),
                        ..
                    }) if es.len() == pats.len() => es.iter().map(|e| self.types.of(e)).collect(),
                    _ => vec![Ty::Unknown; pats.len()],
                };
                for (p, t) in pats.iter().zip(elems) {
                    if let PatternKind::Name(id) = &p.kind {
                        self.add_global(&id.name, t);
                    }
                }
            }
            _ => {}
        }
    }

    fn add_global(&mut self, name: &str, ty: Ty) {
        let idx = self.globals.len();
        self.globals.push(UserGlobal {
            name: name.to_string(),
            ty,
        });
        self.global_names.insert(name.to_string(), idx);
    }

    fn user_body(&mut self, i: usize) {
        let f = &self.fns[i];
        let decl = f.decl;
        let ret = f.ret.clone();
        let params = f.params.clone();
        let name = decl.name.name.clone();
        let mut g = FnGen::new(self, ret.clone(), false);
        let mut param_types = Vec::new();
        // A parameter or result that isn't a scalar: say which type, not what it became.
        let later = decl
            .params
            .iter()
            .filter_map(|p| p.ty.as_ref())
            .chain(std::iter::once(&decl.ret))
            .find(|t| scalar_type(t).is_none());
        if let Some(t) = later {
            // Every written type that isn't a scalar is compiled in Phase 2. (An `async`
            // function writes its result type, `int`, so it reaches the Phase 4 path below.)
            let what = format!("parameters and results of type `{}`", type_str(t));
            g.m.unsupported(&what, 2, t.span);
            return;
        }
        for (p, t) in decl.params.iter().zip(&params) {
            match g.valtype(t, p.ty.as_ref().map_or(p.span, |t| t.span)) {
                Ok(Some(vt)) => {
                    param_types.push(vt);
                    let idx = g.nparams;
                    g.nparams += 1;
                    g.bind(&p.name.name, idx, t.clone());
                }
                Ok(None) => {
                    g.m.unsupported("a `void` parameter", 2, p.span);
                    return;
                }
                // One error per signature is enough.
                Err(()) => return,
            }
        }
        let results = match g.valtype(&ret, decl.ret.span) {
            Ok(vt) => vt.into_iter().collect(),
            Err(()) => return,
        };
        let result = match decl.body.as_ref().expect("checked above") {
            FnBody::Expr(e) => g.expr_as(e, &ret).map(|_| ()),
            FnBody::Block(b) => g.block(b, &ret),
        };
        if result.is_ok() {
            g.code.push(Instruction::End);
            let body = g.finish((param_types, results), name);
            self.bodies.insert(FuncKey::User(i), body);
        }
    }

    fn main_body(&mut self, stmts: &[&Stmt]) {
        let mut g = FnGen::new(self, Ty::Void, true);
        for s in stmts {
            match g.stmt(s) {
                Ok(true) => {}
                // Dead code after a `return` or `panic`, or an error already reported.
                Ok(false) => break,
                Err(()) => {}
            }
        }
        if g.m.diags.is_empty() {
            g.code.push(Instruction::End);
            let body = g.finish((Vec::new(), Vec::new()), "main".into());
            self.bodies.insert(FuncKey::Main, body);
        }
    }

    // ------------------------------------------------------------------------ the module

    fn finish(mut self) -> Vec<u8> {
        // String globals start as the "" constant, so an early read isn't null.
        let has_string_global = self
            .global_keys
            .iter()
            .any(|k| matches!(k, GlobalKey::User(i) if self.globals[*i].ty == Ty::Str));
        if has_string_global {
            self.global(GlobalKey::Str(String::new()));
        }
        // Final function indices: imports first, then everything defined, in key order.
        let mut final_func = vec![0u32; self.func_keys.len()];
        let mut next = 0;
        for (v, k) in self.func_keys.iter().enumerate() {
            if matches!(k, FuncKey::Import(_)) {
                final_func[v] = next;
                next += 1;
            }
        }
        for (v, k) in self.func_keys.iter().enumerate() {
            if !matches!(k, FuncKey::Import(_)) {
                final_func[v] = next;
                next += 1;
            }
        }
        let mut final_global = vec![0u32; self.global_keys.len()];
        let mut next = 0;
        for (v, k) in self.global_keys.iter().enumerate() {
            if matches!(k, GlobalKey::Str(_)) {
                final_global[v] = next;
                next += 1;
            }
        }
        for (v, k) in self.global_keys.iter().enumerate() {
            if matches!(k, GlobalKey::User(_)) {
                final_global[v] = next;
                next += 1;
            }
        }

        let mut sigs: Vec<Sig> = Vec::new();
        let sig_index = |s: &Sig, sigs: &mut Vec<Sig>| -> u32 {
            match sigs.iter().position(|x| x == s) {
                Some(i) => i as u32,
                None => {
                    sigs.push(s.clone());
                    (sigs.len() - 1) as u32
                }
            }
        };

        let mut imports = ImportSection::new();
        let mut func_names = NameMap::new();
        for (v, k) in self.func_keys.iter().enumerate() {
            if let FuncKey::Import(imp) = k {
                let (module, field) = imp.name();
                let t = sig_index(&imp.sig(), &mut sigs);
                imports.import(module, field, EntityType::Function(t));
                func_names.append(final_func[v], &format!("{module}.{field}"));
            }
        }
        for k in &self.global_keys {
            if let GlobalKey::Str(s) = k {
                imports.import(
                    "'",
                    s,
                    EntityType::Global(GlobalType {
                        val_type: ValType::Ref(RefType {
                            nullable: false,
                            heap_type: HeapType::EXTERN,
                        }),
                        mutable: false,
                        shared: false,
                    }),
                );
            }
        }

        let mut functions = FunctionSection::new();
        let mut code = CodeSection::new();
        let remap = |ins: &Instruction<'static>| -> Instruction<'static> {
            match ins {
                Instruction::Call(v) => Instruction::Call(final_func[*v as usize]),
                Instruction::GlobalGet(v) => Instruction::GlobalGet(final_global[*v as usize]),
                Instruction::GlobalSet(v) => Instruction::GlobalSet(final_global[*v as usize]),
                other => other.clone(),
            }
        };
        let mut order: Vec<(u32, FuncKey)> = self
            .func_keys
            .iter()
            .enumerate()
            .filter(|(_, k)| !matches!(k, FuncKey::Import(_)))
            .map(|(v, k)| (final_func[v], *k))
            .collect();
        order.sort_by_key(|(i, _)| *i);
        for (index, key) in &order {
            let body = &self.bodies[key];
            functions.function(sig_index(&body.sig, &mut sigs));
            let mut f = Function::new_with_locals_types(body.locals.iter().copied());
            for ins in &body.code {
                f.instruction(&remap(ins));
            }
            code.function(&f);
            func_names.append(*index, &body.name);
        }

        let empty_string = self
            .global_ids
            .get(&GlobalKey::Str(String::new()))
            .map(|&v| final_global[v as usize]);
        let mut globals = GlobalSection::new();
        let mut global_names = NameMap::new();
        for (v, k) in self.global_keys.iter().enumerate() {
            if let GlobalKey::User(i) = k {
                let g = &self.globals[*i];
                let vt = scalar_valtype(&g.ty)
                    .ok()
                    .flatten()
                    .expect("only globals with a value are used");
                let init = match vt {
                    ValType::I32 => ConstExpr::i32_const(0),
                    ValType::I64 => ConstExpr::i64_const(0),
                    ValType::F32 => ConstExpr::f32_const(0.0.into()),
                    ValType::F64 => ConstExpr::f64_const(0.0.into()),
                    // A string read before the top-level code sets it is "", not null.
                    _ => ConstExpr::global_get(empty_string.expect("interned for strings")),
                };
                globals.global(
                    GlobalType {
                        val_type: vt,
                        mutable: true,
                        shared: false,
                    },
                    &init,
                );
                global_names.append(final_global[v], &g.name);
            }
        }

        let mut exports = ExportSection::new();
        if let Some(entry) = self.entry {
            exports.export(
                ENTRY,
                ExportKind::Func,
                final_func[self.func_ids[&entry] as usize],
            );
        }
        for (i, f) in self.fns.iter().enumerate() {
            let key = FuncKey::User(i);
            let name = &f.decl.name.name;
            if f.public && name != ENTRY {
                if let Some(&v) = self.func_ids.get(&key) {
                    if self.bodies.contains_key(&key) {
                        exports.export(name, ExportKind::Func, final_func[v as usize]);
                    }
                }
            }
        }

        let mut types = TypeSection::new();
        for (params, results) in &sigs {
            types
                .ty()
                .function(params.iter().copied(), results.iter().copied());
        }

        let mut names = NameSection::new();
        names.functions(&func_names);
        names.globals(&global_names);

        let mut module = Module::new();
        module.section(&types);
        module.section(&imports);
        module.section(&functions);
        module.section(&globals);
        module.section(&exports);
        module.section(&code);
        module.section(&names);
        module.finish()
    }
}

/// `int`, `string`, and the other types milestone 3 can compile, from type syntax.
fn scalar_type(t: &Type) -> Option<Ty> {
    let TypeKind::Named { path, args, .. } = &t.kind else {
        return None;
    };
    if !args.is_empty() || path.segments.len() != 1 {
        return None;
    }
    Some(match path.segments[0].name.as_str() {
        "bool" => Ty::Bool,
        "byte" => Ty::Byte,
        "int" => Ty::Int,
        "long" => Ty::Long,
        "float" => Ty::Float,
        "double" => Ty::Double,
        "string" => Ty::Str,
        "void" => Ty::Void,
        _ => return None,
    })
}

/// The Wasm type of a value, `None` for `void` and `never`, and `Err` for types that need
/// later phases.
fn scalar_valtype(t: &Ty) -> Result<Option<ValType>, ()> {
    Ok(Some(match t {
        Ty::Bool | Ty::Byte | Ty::Int => ValType::I32,
        Ty::Long => ValType::I64,
        Ty::Float => ValType::F32,
        Ty::Double => ValType::F64,
        Ty::Str => ValType::EXTERNREF,
        Ty::Void | Ty::Never => return Ok(None),
        _ => return Err(()),
    }))
}

/// Which feature a type belongs to, and the phase that compiles it.
fn type_feature(t: &Ty) -> (String, u8) {
    let (what, phase) = match t {
        Ty::Option(_) => ("optional values", 2),
        Ty::Result(..) => ("`Result` values", 2),
        Ty::List(_) => ("lists", 2),
        Ty::Map(..) => ("maps", 2),
        Ty::Set(_) => ("sets", 2),
        Ty::Tuple(_) => ("tuples stored as values", 2),
        Ty::Task(_) => ("async code", 4),
        Ty::Func(..) => ("functions used as values", 2),
        Ty::Named(..) => ("records, classes and enums", 2),
        Ty::Param(_) => ("generic code", 2),
        Ty::Opaque(..) => ("this standard-library type", 2),
        Ty::Unknown | Ty::TypeName(_) => return ("code that uses the standard library".into(), 2),
        _ => ("this", 2),
    };
    (format!("{what} (here `{t}`)"), phase)
}

// ---------------------------------------------------------------------------- functions

#[derive(Clone, Copy, PartialEq)]
enum Label {
    /// A block or `if` that isn't a branch target for the user.
    Plain,
    /// `break` jumps here.
    Break,
    /// `continue` jumps here.
    Continue,
}

#[derive(Clone)]
enum Var {
    Local(u32, Ty),
    Global(usize),
    /// A binding whose value couldn't be compiled; that's reported, so uses are silent.
    Failed,
    /// A local whose type is `void`.
    Void,
}

/// Generates one function's body.
struct FnGen<'g, 'a> {
    m: &'g mut Gen<'a>,
    ret: Ty,
    /// True for the top-level statements, whose top-level `let`s are globals.
    is_main: bool,
    nparams: u32,
    locals: Vec<ValType>,
    scopes: Vec<HashMap<String, Var>>,
    labels: Vec<Label>,
    code: Vec<Instruction<'static>>,
}

type R<T = ()> = Result<T, ()>;

impl<'g, 'a> FnGen<'g, 'a> {
    fn new(m: &'g mut Gen<'a>, ret: Ty, is_main: bool) -> FnGen<'g, 'a> {
        FnGen {
            m,
            ret,
            is_main,
            nparams: 0,
            locals: Vec::new(),
            scopes: vec![HashMap::new()],
            labels: Vec::new(),
            code: Vec::new(),
        }
    }

    fn finish(self, sig: Sig, name: String) -> Body {
        Body {
            sig,
            locals: self.locals,
            code: self.code,
            name,
        }
    }

    fn emit(&mut self, ins: Instruction<'static>) {
        self.code.push(ins);
    }

    fn ty(&self, e: &Expr) -> Ty {
        self.m.types.of(e)
    }

    fn valtype(&mut self, t: &Ty, span: Span) -> R<Option<ValType>> {
        scalar_valtype(t).map_err(|()| {
            let (what, phase) = type_feature(t);
            self.m.unsupported(&what, phase, span);
        })
    }

    fn unsupported<T>(&mut self, what: &str, phase: u8, span: Span) -> R<T> {
        self.m.unsupported(what, phase, span);
        Err(())
    }

    fn new_local(&mut self, vt: ValType) -> u32 {
        self.locals.push(vt);
        self.nparams + self.locals.len() as u32 - 1
    }

    /// The global for the next top-level binding, which is now in scope under `name`.
    fn top_global(&mut self, name: &str) -> usize {
        let gi = self.m.next_global;
        self.m.next_global += 1;
        self.scopes[0].insert(name.to_string(), Var::Global(gi));
        gi
    }

    /// A local of type `void`: it has no Wasm local, and reading it produces nothing.
    fn bind_void(&mut self, name: &str) {
        self.scopes
            .last_mut()
            .expect("a scope")
            .insert(name.to_string(), Var::Void);
    }

    fn bind(&mut self, name: &str, idx: u32, ty: Ty) {
        self.scopes
            .last_mut()
            .expect("a scope")
            .insert(name.to_string(), Var::Local(idx, ty));
    }

    fn lookup(&self, name: &str) -> Option<Var> {
        for s in self.scopes.iter().rev() {
            if let Some(v) = s.get(name) {
                return Some(v.clone());
            }
        }
        if self.is_main {
            return None; // top-level bindings are in scope 0 once declared
        }
        self.m.global_names.get(name).map(|&i| Var::Global(i))
    }

    fn call(&mut self, key: FuncKey) {
        let id = self.m.func(key);
        self.emit(Instruction::Call(id));
    }

    fn helper(&mut self, h: Helper) {
        self.call(FuncKey::Helper(h));
    }

    fn import(&mut self, i: Import) {
        self.call(FuncKey::Import(i));
    }

    fn string_const(&mut self, s: &str) {
        let id = self.m.global(GlobalKey::Str(s.to_string()));
        self.emit(Instruction::GlobalGet(id));
    }

    /// Branch depth from here to the innermost label of `kind`.
    fn depth_of(&self, kind: Label) -> Option<u32> {
        let i = self.labels.iter().rposition(|l| *l == kind)?;
        Some((self.labels.len() - 1 - i) as u32)
    }

    fn block_type(&mut self, t: &Ty, span: Span) -> R<BlockType> {
        Ok(match self.valtype(t, span)? {
            Some(vt) => BlockType::Result(vt),
            None => BlockType::Empty,
        })
    }

    // ------------------------------------------------------------------------ statements

    /// Generates a statement. `Ok(false)` means control never gets past it.
    fn stmt(&mut self, s: &Stmt) -> R<bool> {
        match &s.kind {
            StmtKind::Expr { expr, .. } => {
                let t = self.expr_as(expr, &Ty::Void)?;
                Ok(t != Ty::Never)
            }
            StmtKind::Let { pat, ty, init, .. } => self.let_stmt(pat, ty.as_ref(), init.as_ref()),
            StmtKind::Item(item) => {
                let what = match item.kind {
                    ItemKind::Function(_) => "a function declared inside a block",
                    _ => "a declaration inside a block",
                };
                self.unsupported(what, 2, item.span)
            }
        }
    }

    fn let_stmt(&mut self, pat: &Pattern, ty: Option<&Type>, init: Option<&Expr>) -> R<bool> {
        let top = self.is_main && self.scopes.len() == 1 && self.labels.is_empty();
        let before = self.code.len();
        let first_global = self.m.next_global;
        let r = self.let_inner(pat, ty, init, top);
        if top {
            // Top-level bindings take the globals `declare_global` made for them, in order,
            // even when this one failed, so the ones after it get their own.
            self.m.next_global = first_global + global_count(pat);
        }
        if r.is_err() {
            // Later uses of these names would only repeat the error.
            self.code.truncate(before);
            let mut names = Vec::new();
            pattern_names(pat, &mut names);
            for n in names {
                self.scopes
                    .last_mut()
                    .expect("a scope")
                    .insert(n, Var::Failed);
            }
        }
        r
    }

    fn let_inner(
        &mut self,
        pat: &Pattern,
        ty: Option<&Type>,
        init: Option<&Expr>,
        top: bool,
    ) -> R<bool> {
        match &pat.kind {
            PatternKind::Name(id) => {
                let t = match (ty, init) {
                    (Some(t), _) => match scalar_type(t) {
                        Some(t) => t,
                        None => {
                            let (what, phase) = match init {
                                Some(e) => type_feature(&self.ty(e)),
                                None => ("this type".to_string(), 2),
                            };
                            return self.unsupported(&what, phase, t.span);
                        }
                    },
                    (None, Some(e)) => self.ty(e),
                    (None, None) => {
                        return self.unsupported("a `let` without a value", 2, pat.span)
                    }
                };
                let Some(vt) = self.valtype(&t, pat.span)? else {
                    // `let x = G();` with a `void` G: run it; `x` is `()` and needs no storage.
                    if let Some(e) = init {
                        if self.expr_as(e, &Ty::Void)? == Ty::Never {
                            return Ok(false);
                        }
                    }
                    if top {
                        self.top_global(&id.name);
                    } else {
                        self.bind_void(&id.name);
                    }
                    return Ok(true);
                };
                if let Some(e) = init {
                    let it = self.expr_as(e, &t)?;
                    if it == Ty::Never {
                        return Ok(false);
                    }
                }
                if top {
                    let gi = self.top_global(&id.name);
                    let id_v = self.m.global(GlobalKey::User(gi));
                    if init.is_some() {
                        self.emit(Instruction::GlobalSet(id_v));
                    }
                } else {
                    let idx = self.new_local(vt);
                    if init.is_some() {
                        self.emit(Instruction::LocalSet(idx));
                    }
                    self.bind(&id.name, idx, t);
                }
                Ok(true)
            }
            PatternKind::Wild => match init {
                Some(e) => Ok(self.expr_as(e, &Ty::Void)? != Ty::Never),
                None => Ok(true),
            },
            PatternKind::Tuple(pats) => {
                let Some(Expr {
                    kind: ExprKind::Tuple(elems),
                    ..
                }) = init
                else {
                    let span = init.map_or(pat.span, |e| e.span);
                    return self.unsupported(
                        "destructuring a tuple that isn't written out as `(a, b)`",
                        2,
                        span,
                    );
                };
                // Evaluate every element first, so `let (a, b) = (b, a)` swaps.
                let mut temps = Vec::new();
                for e in elems {
                    let t = self.ty(e);
                    let Some(vt) = self.valtype(&t, e.span)? else {
                        self.expr_as(e, &Ty::Void)?;
                        temps.push(None);
                        continue;
                    };
                    self.expr_as(e, &t)?;
                    let tmp = self.new_local(vt);
                    self.emit(Instruction::LocalSet(tmp));
                    temps.push(Some((tmp, t)));
                }
                for (p, temp) in pats.iter().zip(temps) {
                    match (&p.kind, temp) {
                        (PatternKind::Name(id), Some((tmp, t))) => {
                            if top {
                                let gi = self.top_global(&id.name);
                                let gv = self.m.global(GlobalKey::User(gi));
                                self.emit(Instruction::LocalGet(tmp));
                                self.emit(Instruction::GlobalSet(gv));
                            } else {
                                self.bind(&id.name, tmp, t);
                            }
                        }
                        (PatternKind::Name(id), None) => {
                            if top {
                                self.top_global(&id.name);
                            } else {
                                self.bind_void(&id.name);
                            }
                        }
                        (PatternKind::Wild, _) => {}
                        _ => {
                            return self.unsupported("nested patterns in a `let`", 2, p.span);
                        }
                    }
                }
                Ok(true)
            }
            _ => self.unsupported("this pattern in a `let`", 2, pat.span),
        }
    }

    // ------------------------------------------------------------------------ expressions

    /// Generates `e` and leaves a value of type `want` on the stack (nothing for `void`).
    /// Returns the type `e` produced.
    fn expr_as(&mut self, e: &Expr, want: &Ty) -> R<Ty> {
        // A number literal the checker typed differently from what's needed here.
        if want.is_numeric() && literal_number(e) && self.ty(e) != *want {
            self.number_as(e, want)?;
            return Ok(want.clone());
        }
        let t = self.expr_with(e, Some(want))?;
        let have = scalar_valtype(&t).ok().flatten();
        let need = self.valtype(want, e.span)?;
        match (have, need) {
            (Some(_), None) => self.emit(Instruction::Drop),
            // `e` never finishes (it returned or panicked), or the checker proved this point
            // unreachable (a function body whose every path returns).
            (None, Some(_)) => self.emit(Instruction::Unreachable),
            _ => {}
        }
        Ok(t)
    }

    /// Generates `e`, leaving its value on the stack, and returns its type.
    fn expr(&mut self, e: &Expr) -> R<Ty> {
        self.expr_with(e, None)
    }

    fn expr_with(&mut self, e: &Expr, want: Option<&Ty>) -> R<Ty> {
        let t = self.expr_inner(e, want)?;
        if t == Ty::Never {
            self.emit(Instruction::Unreachable);
        }
        Ok(t)
    }

    /// A number literal, possibly negated, as a value of type `t`.
    fn number_as(&mut self, e: &Expr, t: &Ty) -> R {
        match &e.kind {
            ExprKind::Lit(lit) => self.lit(lit, t, e.span, false),
            ExprKind::Unary { expr, .. } => match &expr.kind {
                ExprKind::Lit(lit) => self.lit(lit, t, e.span, true),
                _ => Err(()),
            },
            _ => Err(()),
        }
    }

    fn expr_inner(&mut self, e: &Expr, want: Option<&Ty>) -> R<Ty> {
        let mut t = self.ty(e);
        // An `if`, `match` or block whose value is thrown away is generated without one, so
        // `match x { 0 => Console.Print("zero"), ... }` works as a statement.
        let discarded = want == Some(&Ty::Void) && t != Ty::Never;
        if discarded
            && matches!(
                e.kind,
                ExprKind::If { .. } | ExprKind::Match { .. } | ExprKind::Block(_)
            )
        {
            t = Ty::Void;
        }
        match &e.kind {
            ExprKind::Lit(lit) => {
                self.lit(lit, &t, e.span, false)?;
                Ok(t)
            }
            ExprKind::Name(id) => self.name(id, e.span),
            ExprKind::Unary { op, expr } => self.unary(*op, expr, &t, e.span),
            ExprKind::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, &t, e.span),
            ExprKind::Assign { op, target, value } => {
                self.assign(*op, target, value)?;
                Ok(Ty::Void)
            }
            ExprKind::IncDec { target, inc } => {
                let op = if *inc { BinOp::Add } else { BinOp::Sub };
                let (var, vt) = self.target(target)?;
                self.get(&var);
                self.one(&vt, target.span)?;
                self.arith(op, &vt, target.span)?;
                self.set(&var);
                Ok(Ty::Void)
            }
            ExprKind::If {
                cond,
                then,
                otherwise,
            } => {
                self.expr_as(cond, &Ty::Bool)?;
                let bt = self.block_type(&t, e.span)?;
                self.emit(Instruction::If(bt));
                self.labels.push(Label::Plain);
                self.expr_as(then, &t)?;
                if let Some(o) = otherwise {
                    self.emit(Instruction::Else);
                    self.expr_as(o, &t)?;
                }
                self.labels.pop();
                self.emit(Instruction::End);
                Ok(t)
            }
            ExprKind::Block(b) => {
                self.block(b, &t)?;
                Ok(t)
            }
            ExprKind::Match { scrutinee, arms } => self.match_expr(scrutinee, arms, &t, e.span),
            ExprKind::While { cond, body } => {
                self.loop_(Some(cond), None, body)?;
                Ok(Ty::Void)
            }
            ExprKind::For {
                init,
                cond,
                step,
                body,
            } => {
                self.scopes.push(HashMap::new());
                let r = (|| {
                    if let Some(s) = init {
                        self.stmt(s)?;
                    }
                    self.loop_(cond.as_deref(), step.as_deref(), body)
                })();
                self.scopes.pop();
                r?;
                Ok(Ty::Void)
            }
            ExprKind::Foreach {
                is_await,
                pat,
                iter,
                body,
            } => {
                if *is_await {
                    return self.unsupported("`await foreach`", 4, e.span);
                }
                self.foreach(pat, iter, body)?;
                Ok(Ty::Void)
            }
            ExprKind::Return(value) => {
                let ret = self.ret.clone();
                if let Some(v) = value {
                    self.expr_as(v, &ret)?;
                }
                self.emit(Instruction::Return);
                Ok(Ty::Never)
            }
            ExprKind::Break | ExprKind::Continue => {
                let kind = if matches!(e.kind, ExprKind::Break) {
                    Label::Break
                } else {
                    Label::Continue
                };
                let depth = self
                    .depth_of(kind)
                    .expect("the checker allows it only in loops");
                self.emit(Instruction::Br(depth));
                Ok(Ty::Never)
            }
            ExprKind::Call { callee, args } => self.call_expr(callee, args, e.span),
            ExprKind::Field { base, name } => {
                if name.name == "Length" && self.ty(base) == Ty::Str {
                    self.expr_as(base, &Ty::Str)?;
                    self.import(Import::Length);
                    return Ok(Ty::Int);
                }
                // A base that can't be compiled is the real problem; report that one.
                if !self.ty(base).is_vague() && !matches!(self.ty(base), Ty::TypeName(_)) {
                    self.expr(base)?;
                }
                let what = match self.ty(base) {
                    Ty::Str => "this string member".to_string(),
                    Ty::TypeName(_) | Ty::Unknown | Ty::Opaque(..) => match &base.kind {
                        ExprKind::Name(b) => format!("`{}.{}`", b.name, name.name),
                        _ => format!("`.{}`", name.name),
                    },
                    other => type_feature(&other).0,
                };
                self.unsupported(&what, 2, e.span)
            }
            ExprKind::Tuple(_) => self.unsupported("tuples stored as values", 2, e.span),
            ExprKind::This => self.unsupported("methods", 2, e.span),
            ExprKind::OptField { .. } => self.unsupported("`?.`", 2, e.span),
            ExprKind::Generic { .. } => self.unsupported("generic code", 2, e.span),
            ExprKind::Index { .. } => self.unsupported("indexing", 2, e.span),
            ExprKind::Try(_) => self.unsupported("`?`", 2, e.span),
            ExprKind::Await(_) => self.unsupported("`await`", 4, e.span),
            ExprKind::Lambda { .. } => self.unsupported("lambdas", 2, e.span),
            ExprKind::List(_) => self.unsupported("lists", 2, e.span),
            ExprKind::Map(_) => self.unsupported("maps", 2, e.span),
            ExprKind::Range { .. } => self.unsupported("a range outside a `foreach`", 2, e.span),
            ExprKind::Is { .. } => self.unsupported("`is` patterns", 2, e.span),
            ExprKind::With { .. } => self.unsupported("`with`", 2, e.span),
            ExprKind::Error => Err(()),
        }
    }

    fn block(&mut self, b: &Block, t: &Ty) -> R {
        self.scopes.push(HashMap::new());
        let r = self.block_inner(b, t);
        self.scopes.pop();
        r
    }

    fn block_inner(&mut self, b: &Block, t: &Ty) -> R {
        for s in &b.stmts {
            if !self.stmt(s)? {
                // Everything after this is dead; the stack is polymorphic here.
                return Ok(());
            }
        }
        match &b.tail {
            Some(tail) => {
                self.expr_as(tail, t)?;
            }
            None => {
                if self.valtype(t, b.span)?.is_some() {
                    self.emit(Instruction::Unreachable);
                }
            }
        }
        Ok(())
    }

    fn name(&mut self, id: &Ident, span: Span) -> R<Ty> {
        match self.lookup(&id.name) {
            Some(Var::Failed) => Err(()),
            Some(var) => {
                let t = self.var_ty(&var);
                if self.valtype(&t, span)?.is_some() {
                    self.get(&var);
                }
                Ok(t)
            }
            None if self.m.fn_names.contains_key(&id.name) => {
                self.unsupported("functions used as values", 2, span)
            }
            None => {
                let what = match id.name.as_str() {
                    "None" => "optional values".to_string(),
                    _ => format!("`{}`", id.name),
                };
                self.unsupported(&what, 2, span)
            }
        }
    }

    fn var_ty(&self, var: &Var) -> Ty {
        match var {
            Var::Local(_, t) => t.clone(),
            Var::Global(i) => self.m.globals[*i].ty.clone(),
            Var::Failed => Ty::Unknown,
            Var::Void => Ty::Void,
        }
    }

    fn get(&mut self, var: &Var) {
        match var {
            Var::Local(i, _) => self.emit(Instruction::LocalGet(*i)),
            Var::Global(i) => {
                let g = self.m.global(GlobalKey::User(*i));
                self.emit(Instruction::GlobalGet(g));
            }
            Var::Failed | Var::Void => {}
        }
    }

    fn set(&mut self, var: &Var) {
        match var {
            Var::Local(i, _) => self.emit(Instruction::LocalSet(*i)),
            Var::Global(i) => {
                let g = self.m.global(GlobalKey::User(*i));
                self.emit(Instruction::GlobalSet(g));
            }
            Var::Failed | Var::Void => {}
        }
    }

    /// The variable an assignment or `++` writes to.
    fn target(&mut self, target: &Expr) -> R<(Var, Ty)> {
        match &target.kind {
            ExprKind::Name(id) => match self.lookup(&id.name) {
                Some(Var::Failed) => Err(()),
                Some(var) => {
                    let t = self.var_ty(&var);
                    self.valtype(&t, target.span)?;
                    Ok((var, t))
                }
                None => self.unsupported(&format!("assigning to `{}`", id.name), 2, target.span),
            },
            ExprKind::Field { .. } => self.unsupported("assigning to a field", 2, target.span),
            ExprKind::Index { .. } => self.unsupported("assigning to an element", 2, target.span),
            _ => self.unsupported("this assignment", 2, target.span),
        }
    }

    fn assign(&mut self, op: AssignOp, target: &Expr, value: &Expr) -> R {
        if let (AssignOp::Set, ExprKind::Tuple(targets)) = (op, &target.kind) {
            return self.assign_tuple(targets, value);
        }
        let (var, t) = self.target(target)?;
        if scalar_valtype(&t).ok().flatten().is_none() {
            // A `void` variable has no storage; just run the value.
            self.expr_as(value, &Ty::Void)?;
            return Ok(());
        }
        if (op, &t) == (AssignOp::Add, &Ty::Str) {
            self.get(&var);
            let vt = self.expr(value)?;
            if vt == Ty::Never {
                return Ok(());
            }
            self.stringify(&vt, value.span)?;
            self.import(Import::Concat);
            self.set(&var);
            return Ok(());
        }
        let bin = match op {
            AssignOp::Set => None,
            AssignOp::Add => Some(BinOp::Add),
            AssignOp::Sub => Some(BinOp::Sub),
            AssignOp::Mul => Some(BinOp::Mul),
            AssignOp::Div => Some(BinOp::Div),
            AssignOp::Rem => Some(BinOp::Rem),
        };
        if let Some(op) = bin {
            self.get(&var);
            let vt = self.expr_as(value, &t)?;
            if vt == Ty::Never {
                return Ok(());
            }
            self.arith(op, &t, value.span)?;
        } else if self.expr_as(value, &t)? == Ty::Never {
            return Ok(());
        }
        self.set(&var);
        Ok(())
    }

    /// `(a, b) = (b, a + b)`: every value is computed before any variable changes.
    fn assign_tuple(&mut self, targets: &[Expr], value: &Expr) -> R {
        let ExprKind::Tuple(values) = &value.kind else {
            return self.unsupported(
                "assigning a tuple that isn't written out as `(a, b)`",
                2,
                value.span,
            );
        };
        let mut vars = Vec::new();
        for t in targets {
            vars.push(self.target(t)?);
        }
        let mut temps = Vec::new();
        for (v, (_, t)) in values.iter().zip(&vars) {
            if self.expr_as(v, t)? == Ty::Never {
                return Ok(());
            }
            match scalar_valtype(t).ok().flatten() {
                Some(vt) => {
                    let tmp = self.new_local(vt);
                    self.emit(Instruction::LocalSet(tmp));
                    temps.push(Some(tmp));
                }
                None => temps.push(None),
            }
        }
        for ((var, _), tmp) in vars.iter().zip(temps) {
            if let Some(tmp) = tmp {
                self.emit(Instruction::LocalGet(tmp));
                self.set(var);
            }
        }
        Ok(())
    }

    fn one(&mut self, t: &Ty, span: Span) -> R {
        match t {
            Ty::Int | Ty::Byte => self.emit(Instruction::I32Const(1)),
            Ty::Long => self.emit(Instruction::I64Const(1)),
            Ty::Float => self.emit(Instruction::F32Const(1.0f32.into())),
            Ty::Double => self.emit(Instruction::F64Const(1.0f64.into())),
            _ => return self.unsupported(&format!("`++` on `{t}`"), 2, span),
        }
        Ok(())
    }

    // ------------------------------------------------------------------------ literals

    fn lit(&mut self, lit: &Lit, t: &Ty, span: Span, negated: bool) -> R {
        match lit {
            Lit::Int { text, .. } => {
                let mut v = parse_int(text).ok_or(())?;
                if negated {
                    v = -v;
                }
                match t {
                    Ty::Int | Ty::Byte => self.emit(Instruction::I32Const(v as i32)),
                    Ty::Long => self.emit(Instruction::I64Const(v as i64)),
                    Ty::Float => self.emit(Instruction::F32Const((v as f32).into())),
                    Ty::Double => self.emit(Instruction::F64Const((v as f64).into())),
                    _ => return self.unsupported(&format!("a `{t}` literal"), 2, span),
                }
            }
            Lit::Float { text, .. } => {
                let text = if negated {
                    format!("-{text}")
                } else {
                    text.clone()
                };
                match t {
                    Ty::Float => {
                        let v: f32 = text.parse().map_err(|_| ())?;
                        self.emit(Instruction::F32Const(v.into()));
                    }
                    _ => {
                        let v: f64 = text.parse().map_err(|_| ())?;
                        self.emit(Instruction::F64Const(v.into()));
                    }
                }
            }
            Lit::Bool(b) => self.emit(Instruction::I32Const(*b as i32)),
            Lit::Unit => {}
            Lit::Str(segments) => self.string(segments)?,
        }
        Ok(())
    }

    fn string(&mut self, segments: &[StrSegment]) -> R {
        let mut first = true;
        for seg in segments {
            match seg {
                StrSegment::Text(s) => self.string_const(s),
                StrSegment::Expr { expr, format } => {
                    if format.is_some() {
                        return self.unsupported("format specifiers such as `:F2`", 2, expr.span);
                    }
                    let t = self.expr(expr)?;
                    if t == Ty::Never {
                        return Ok(());
                    }
                    self.stringify(&t, expr.span)?;
                }
            }
            if !first {
                self.import(Import::Concat);
            }
            first = false;
        }
        if first {
            self.string_const("");
        }
        Ok(())
    }

    /// Turns the value on the stack into a string.
    fn stringify(&mut self, t: &Ty, span: Span) -> R {
        match t {
            Ty::Str => {}
            Ty::Int | Ty::Byte => self.import(Import::IntToString),
            Ty::Long => self.import(Import::LongToString),
            Ty::Float => self.import(Import::FloatToString),
            Ty::Double => self.import(Import::DoubleToString),
            Ty::Bool => {
                let tmp = self.new_local(ValType::I32);
                self.emit(Instruction::LocalSet(tmp));
                self.string_const("true");
                self.string_const("false");
                self.emit(Instruction::LocalGet(tmp));
                self.emit(Instruction::TypedSelect(ValType::EXTERNREF));
            }
            Ty::Void => {
                self.string_const("()");
            }
            other => {
                let (what, phase) = type_feature(other);
                return self.unsupported(&format!("converting {what} to a string"), phase, span);
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------------ operators

    fn unary(&mut self, op: UnOp, operand: &Expr, t: &Ty, span: Span) -> R<Ty> {
        match op {
            UnOp::Not => {
                self.expr_as(operand, &Ty::Bool)?;
                self.emit(Instruction::I32Eqz);
                Ok(Ty::Bool)
            }
            UnOp::Neg => {
                // `-2147483648` is a literal, not a negation that overflows.
                if let ExprKind::Lit(lit @ (Lit::Int { .. } | Lit::Float { .. })) = &operand.kind {
                    self.lit(lit, t, operand.span, true)?;
                    return Ok(t.clone());
                }
                match t {
                    Ty::Float => {
                        self.expr_as(operand, t)?;
                        self.emit(Instruction::F32Neg);
                    }
                    Ty::Double => {
                        self.expr_as(operand, t)?;
                        self.emit(Instruction::F64Neg);
                    }
                    Ty::Int | Ty::Byte | Ty::Long => {
                        self.zero(t);
                        self.expr_as(operand, t)?;
                        self.arith(BinOp::Sub, t, span)?;
                    }
                    _ => return self.unsupported(&format!("`-` on `{t}`"), 2, span),
                }
                Ok(t.clone())
            }
        }
    }

    fn zero(&mut self, t: &Ty) {
        match t {
            Ty::Long => self.emit(Instruction::I64Const(0)),
            Ty::Float => self.emit(Instruction::F32Const(0.0f32.into())),
            Ty::Double => self.emit(Instruction::F64Const(0.0f64.into())),
            _ => self.emit(Instruction::I32Const(0)),
        }
    }

    fn binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr, t: &Ty, span: Span) -> R<Ty> {
        match op {
            BinOp::And | BinOp::Or => {
                self.expr_as(lhs, &Ty::Bool)?;
                self.emit(Instruction::If(BlockType::Result(ValType::I32)));
                self.labels.push(Label::Plain);
                if op == BinOp::And {
                    self.expr_as(rhs, &Ty::Bool)?;
                    self.emit(Instruction::Else);
                    self.emit(Instruction::I32Const(0));
                } else {
                    self.emit(Instruction::I32Const(1));
                    self.emit(Instruction::Else);
                    self.expr_as(rhs, &Ty::Bool)?;
                }
                self.labels.pop();
                self.emit(Instruction::End);
                return Ok(Ty::Bool);
            }
            BinOp::Coalesce => return self.unsupported("`??`", 2, span),
            // `"n=" + 5`: the checker allows a string on either side, as C# does, and the
            // other side becomes a string.
            BinOp::Add if *t == Ty::Str => {
                for side in [lhs, rhs] {
                    let st = self.expr(side)?;
                    if st == Ty::Never {
                        return Ok(Ty::Never);
                    }
                    self.stringify(&st, side.span)?;
                }
                self.import(Import::Concat);
                return Ok(Ty::Str);
            }
            _ => {}
        }
        // Both operands have the same type; a literal on either side took the other's.
        let mut operand = self.ty(lhs);
        if operand == Ty::Never {
            operand = self.ty(rhs);
        }
        self.valtype(&operand, lhs.span)?;
        self.expr_as(lhs, &operand)?;
        self.expr_as(rhs, &operand)?;
        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                self.arith(op, &operand, span)?;
                Ok(t.clone())
            }
            _ => {
                self.compare(op, &operand, span)?;
                Ok(Ty::Bool)
            }
        }
    }

    /// Arithmetic on two values of type `t` already on the stack. Integer overflow traps.
    fn arith(&mut self, op: BinOp, t: &Ty, span: Span) -> R {
        use Instruction as I;
        match (t, op) {
            (Ty::Str, BinOp::Add) => self.import(Import::Concat),
            (Ty::Int, BinOp::Add) => self.helper(Helper::AddInt),
            (Ty::Int, BinOp::Sub) => self.helper(Helper::SubInt),
            (Ty::Int, BinOp::Mul) => self.helper(Helper::MulInt),
            (Ty::Int, BinOp::Div) => self.emit(I::I32DivS),
            (Ty::Int, BinOp::Rem) => self.emit(I::I32RemS),
            (Ty::Byte, BinOp::Add) => self.helper(Helper::AddByte),
            (Ty::Byte, BinOp::Sub) => self.helper(Helper::SubByte),
            (Ty::Byte, BinOp::Mul) => self.helper(Helper::MulByte),
            (Ty::Byte, BinOp::Div) => self.emit(I::I32DivU),
            (Ty::Byte, BinOp::Rem) => self.emit(I::I32RemU),
            (Ty::Long, BinOp::Add) => self.helper(Helper::AddLong),
            (Ty::Long, BinOp::Sub) => self.helper(Helper::SubLong),
            (Ty::Long, BinOp::Mul) => self.helper(Helper::MulLong),
            (Ty::Long, BinOp::Div) => self.emit(I::I64DivS),
            (Ty::Long, BinOp::Rem) => self.emit(I::I64RemS),
            (Ty::Float, BinOp::Add) => self.emit(I::F32Add),
            (Ty::Float, BinOp::Sub) => self.emit(I::F32Sub),
            (Ty::Float, BinOp::Mul) => self.emit(I::F32Mul),
            (Ty::Float, BinOp::Div) => self.emit(I::F32Div),
            (Ty::Float, BinOp::Rem) => self.helper(Helper::RemFloat),
            (Ty::Double, BinOp::Add) => self.emit(I::F64Add),
            (Ty::Double, BinOp::Sub) => self.emit(I::F64Sub),
            (Ty::Double, BinOp::Mul) => self.emit(I::F64Mul),
            (Ty::Double, BinOp::Div) => self.emit(I::F64Div),
            (Ty::Double, BinOp::Rem) => self.import(Import::Fmod),
            _ => return self.unsupported(&format!("this operator on `{t}`"), 2, span),
        }
        Ok(())
    }

    fn compare(&mut self, op: BinOp, t: &Ty, span: Span) -> R {
        use Instruction as I;
        let ins = match t {
            Ty::Bool | Ty::Byte | Ty::Int => match op {
                BinOp::Eq => I::I32Eq,
                BinOp::Ne => I::I32Ne,
                BinOp::Lt => I::I32LtS,
                BinOp::Gt => I::I32GtS,
                BinOp::Le => I::I32LeS,
                _ => I::I32GeS,
            },
            Ty::Long => match op {
                BinOp::Eq => I::I64Eq,
                BinOp::Ne => I::I64Ne,
                BinOp::Lt => I::I64LtS,
                BinOp::Gt => I::I64GtS,
                BinOp::Le => I::I64LeS,
                _ => I::I64GeS,
            },
            Ty::Float => match op {
                BinOp::Eq => I::F32Eq,
                BinOp::Ne => I::F32Ne,
                BinOp::Lt => I::F32Lt,
                BinOp::Gt => I::F32Gt,
                BinOp::Le => I::F32Le,
                _ => I::F32Ge,
            },
            Ty::Double => match op {
                BinOp::Eq => I::F64Eq,
                BinOp::Ne => I::F64Ne,
                BinOp::Lt => I::F64Lt,
                BinOp::Gt => I::F64Gt,
                BinOp::Le => I::F64Le,
                _ => I::F64Ge,
            },
            Ty::Str => {
                match op {
                    BinOp::Eq => self.import(Import::Equals),
                    BinOp::Ne => {
                        self.import(Import::Equals);
                        self.emit(I::I32Eqz);
                    }
                    _ => {
                        self.import(Import::Compare);
                        self.emit(I::I32Const(0));
                        self.emit(match op {
                            BinOp::Lt => I::I32LtS,
                            BinOp::Gt => I::I32GtS,
                            BinOp::Le => I::I32LeS,
                            _ => I::I32GeS,
                        });
                    }
                }
                return Ok(());
            }
            _ => return self.unsupported(&format!("comparing `{t}` values"), 2, span),
        };
        self.emit(ins);
        Ok(())
    }

    // ------------------------------------------------------------------------ control flow

    /// `while`, and `for` after its initialiser. `step` runs after the body and on `continue`.
    fn loop_(&mut self, cond: Option<&Expr>, step: Option<&Expr>, body: &Expr) -> R {
        use Instruction as I;
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Break);
        self.emit(I::Loop(BlockType::Empty));
        self.labels.push(Label::Plain);
        if let Some(c) = cond {
            self.expr_as(c, &Ty::Bool)?;
            self.emit(I::I32Eqz);
            self.emit(I::BrIf(1));
        }
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Continue);
        self.expr_as(body, &Ty::Void)?;
        self.labels.pop();
        self.emit(I::End);
        if let Some(s) = step {
            self.expr_as(s, &Ty::Void)?;
        }
        self.emit(I::Br(0));
        self.labels.pop();
        self.emit(I::End);
        self.labels.pop();
        self.emit(I::End);
        Ok(())
    }

    fn foreach(&mut self, pat: &Pattern, iter: &Expr, body: &Expr) -> R {
        use Instruction as I;
        let ExprKind::Range {
            start: Some(start),
            end: Some(end),
            inclusive,
        } = &iter.kind
        else {
            let what = match self.ty(iter) {
                Ty::Opaque(n, _) if n == "Range" => "a `foreach` over an open-ended range".into(),
                t => format!("a `foreach` over {}", type_feature(&t).0),
            };
            return self.unsupported(&what, 2, iter.span);
        };
        let name = match &pat.kind {
            PatternKind::Name(id) => Some(id.name.clone()),
            PatternKind::Wild => None,
            _ => return self.unsupported("this pattern in a `foreach`", 2, pat.span),
        };
        let elem = match self.ty(iter) {
            Ty::Opaque(_, args) => args.first().cloned().unwrap_or(Ty::Int),
            _ => Ty::Int,
        };
        let Some(vt) = self.valtype(&elem, iter.span)? else {
            return Err(());
        };
        let (lt, le, eq, add) = match vt {
            ValType::I64 => (I::I64LtS, I::I64LeS, I::I64Eq, I::I64Add),
            _ => (I::I32LtS, I::I32LeS, I::I32Eq, I::I32Add),
        };
        if self.expr_as(start, &elem)? == Ty::Never {
            return Ok(());
        }
        let i = self.new_local(vt);
        self.emit(I::LocalSet(i));
        if self.expr_as(end, &elem)? == Ty::Never {
            return Ok(());
        }
        let hi = self.new_local(vt);
        self.emit(I::LocalSet(hi));

        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Break);
        self.emit(I::Loop(BlockType::Empty));
        self.labels.push(Label::Plain);
        // Stop when i is past the end. For `a..=b`, stop after the body when i == b, so a range
        // that ends at the type's maximum doesn't overflow.
        self.emit(I::LocalGet(i));
        self.emit(I::LocalGet(hi));
        self.emit(if *inclusive { le } else { lt });
        self.emit(I::I32Eqz);
        self.emit(I::BrIf(1));
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Continue);
        self.scopes.push(HashMap::new());
        if let Some(n) = &name {
            let var = self.new_local(vt);
            self.emit(I::LocalGet(i));
            self.emit(I::LocalSet(var));
            self.bind(n, var, elem.clone());
        }
        let r = self.expr_as(body, &Ty::Void);
        self.scopes.pop();
        r?;
        self.labels.pop();
        self.emit(I::End);
        if *inclusive {
            self.emit(I::LocalGet(i));
            self.emit(I::LocalGet(hi));
            self.emit(eq);
            self.emit(I::BrIf(1));
        }
        self.emit(I::LocalGet(i));
        if vt == ValType::I64 {
            self.emit(I::I64Const(1));
        } else {
            self.emit(I::I32Const(1));
        }
        self.emit(add);
        self.emit(I::LocalSet(i));
        self.emit(I::Br(0));
        self.labels.pop();
        self.emit(I::End);
        self.labels.pop();
        self.emit(I::End);
        Ok(())
    }

    /// `match` on numbers, booleans and strings, or on a tuple of them written out as
    /// `(a, b)`. Each arm becomes a test and a branch out of one block.
    fn match_expr(&mut self, scrutinee: &Expr, arms: &[MatchArm], t: &Ty, span: Span) -> R<Ty> {
        use Instruction as I;
        // The values being matched, each in a local.
        let parts: Vec<&Expr> = match &scrutinee.kind {
            ExprKind::Tuple(es) => es.iter().collect(),
            _ => vec![scrutinee],
        };
        let tuple = matches!(scrutinee.kind, ExprKind::Tuple(_));
        let mut cols = Vec::new();
        for p in &parts {
            let pt = self.ty(p);
            let Some(vt) = self.valtype(&pt, p.span)? else {
                return self.unsupported("matching on a `void` value", 2, p.span);
            };
            if self.expr_as(p, &pt)? == Ty::Never {
                return Ok(Ty::Never);
            }
            let tmp = self.new_local(vt);
            self.emit(I::LocalSet(tmp));
            cols.push((tmp, pt));
        }

        let bt = self.block_type(t, span)?;
        self.emit(I::Block(bt));
        self.labels.push(Label::Plain);
        let done = self.labels.len() - 1;
        for arm in arms {
            // Split the arm's pattern into one pattern per column.
            let pats: Vec<&Pattern> = match (&arm.pat.kind, tuple) {
                (PatternKind::Tuple(ps), true) if ps.len() == cols.len() => ps.iter().collect(),
                (PatternKind::Wild, true) => vec![&arm.pat; cols.len()],
                (_, false) => vec![&arm.pat],
                _ => return self.unsupported("this pattern", 2, arm.pat.span),
            };
            let mut tests = 0;
            let mut binds = Vec::new();
            for (p, (col, ct)) in pats.iter().zip(&cols) {
                match &p.kind {
                    PatternKind::Wild => {}
                    PatternKind::Name(id) if !is_case_name(&id.name) => {
                        binds.push((id.name.clone(), *col, ct.clone()))
                    }
                    PatternKind::Lit(lit) => {
                        self.emit(I::LocalGet(*col));
                        self.lit_pattern(lit, ct, p.span)?;
                        if tests > 0 {
                            self.emit(I::I32And);
                        }
                        tests += 1;
                    }
                    _ => {
                        let (what, phase) = type_feature(ct);
                        let what = if ct.is_vague() || matches!(ct, Ty::Named(..) | Ty::Option(_)) {
                            what
                        } else {
                            "this pattern".into()
                        };
                        return self.unsupported(&what, phase, p.span);
                    }
                }
            }
            let guarded = tests > 0 || arm.guard.is_some();
            if tests > 0 {
                self.emit(I::If(BlockType::Empty));
                self.labels.push(Label::Plain);
            }
            self.scopes.push(HashMap::new());
            for (name, col, ct) in binds {
                self.bind(&name, col, ct);
            }
            let r = (|| {
                if let Some(g) = &arm.guard {
                    self.expr_as(g, &Ty::Bool)?;
                    self.emit(I::If(BlockType::Empty));
                    self.labels.push(Label::Plain);
                }
                let bt = self.expr_as(&arm.body, t)?;
                if bt != Ty::Never {
                    let depth = (self.labels.len() - 1 - done) as u32;
                    self.emit(I::Br(depth));
                }
                if arm.guard.is_some() {
                    self.labels.pop();
                    self.emit(I::End);
                }
                Ok(())
            })();
            self.scopes.pop();
            r?;
            if tests > 0 {
                self.labels.pop();
                self.emit(I::End);
            }
            if !guarded {
                break; // later arms can't be reached
            }
        }
        // The checker proved the arms cover every value.
        self.emit(I::Unreachable);
        self.labels.pop();
        self.emit(I::End);
        Ok(t.clone())
    }

    /// Compares the value on the stack with a literal pattern, leaving a `bool`.
    fn lit_pattern(&mut self, lit: &Lit, t: &Ty, span: Span) -> R {
        use Instruction as I;
        match t {
            Ty::Str => {
                self.lit(lit, t, span, false)?;
                self.import(Import::Equals);
            }
            _ => {
                self.lit(lit, t, span, false)?;
                self.emit(match t {
                    Ty::Long => I::I64Eq,
                    Ty::Float => I::F32Eq,
                    Ty::Double => I::F64Eq,
                    _ => I::I32Eq,
                });
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------------ calls

    fn call_expr(&mut self, callee: &Expr, args: &[Arg], span: Span) -> R<Ty> {
        match &callee.kind {
            ExprKind::Name(id) if self.lookup(&id.name).is_none() => {
                if let Some(&i) = self.m.fn_names.get(&id.name) {
                    return self.user_call(i, args, span);
                }
                if id.name == "panic" {
                    match args.first() {
                        Some(a) => {
                            self.expr_as(&a.value, &Ty::Str)?;
                        }
                        None => self.string_const("panic"),
                    }
                    self.import(Import::Panic);
                    return Ok(Ty::Never);
                }
                if PRIMITIVE_NAMES.contains(&id.name.as_str()) && args.len() == 1 {
                    return self.convert(&id.name, &args[0].value, span);
                }
                self.unsupported(&format!("`{}`", id.name), 2, callee.span)
            }
            ExprKind::Field { base, name } => {
                if let ExprKind::Name(b) = &base.kind {
                    if b.name == "Console"
                        && self.lookup("Console").is_none()
                        && matches!(name.name.as_str(), "Print" | "Write")
                        && args.len() <= 1
                    {
                        match args.first() {
                            Some(a) => {
                                let at = self.expr(&a.value)?;
                                if at == Ty::Never {
                                    return Ok(Ty::Never);
                                }
                                self.stringify(&at, a.value.span)?;
                            }
                            None => self.string_const(""),
                        }
                        self.import(if name.name == "Print" {
                            Import::Print
                        } else {
                            Import::Write
                        });
                        return Ok(Ty::Void);
                    }
                }
                let bt = self.ty(base);
                if name.name == "ToString" && args.is_empty() && scalar_valtype(&bt).is_ok() {
                    let at = self.expr(base)?;
                    if at == Ty::Never {
                        return Ok(Ty::Never);
                    }
                    self.stringify(&at, base.span)?;
                    return Ok(Ty::Str);
                }
                if !bt.is_vague() && !matches!(bt, Ty::TypeName(_)) {
                    self.expr(base)?;
                }
                let what = match (&base.kind, &bt) {
                    (ExprKind::Name(b), Ty::Unknown | Ty::Opaque(..) | Ty::TypeName(_)) => {
                        format!("`{}.{}`", b.name, name.name)
                    }
                    (_, t) if scalar_valtype(t).is_ok() => format!("`.{}()`", name.name),
                    (_, t) => format!("methods on {}", type_feature(t).0),
                };
                self.unsupported(&what, 2, callee.span)
            }
            ExprKind::Name(id) => match self.lookup(&id.name) {
                Some(Var::Failed) => Err(()),
                _ => self.unsupported("calling a function stored in a variable", 2, callee.span),
            },
            _ => self.unsupported("this call", 2, callee.span),
        }
    }

    fn user_call(&mut self, i: usize, args: &[Arg], span: Span) -> R<Ty> {
        let f = &self.m.fns[i];
        let decl = f.decl;
        if decl.is_async {
            return self.unsupported("async functions", 4, span);
        }
        if !decl.generics.is_empty() {
            return self.unsupported("generic functions", 2, span);
        }
        if decl.body.is_none() {
            return self.unsupported("`extern` functions", 4, span);
        }
        let params = f.params.clone();
        let ret = f.ret.clone();
        // Match arguments to parameters: positional first, then by name, then defaults.
        let mut slots: Vec<Option<&Expr>> = vec![None; decl.params.len()];
        let mut in_order = true;
        for (k, a) in args.iter().enumerate() {
            let pos = match &a.name {
                Some(n) => decl.params.iter().position(|p| p.name.name == n.name),
                None => Some(k),
            };
            let Some(pos) = pos else { return Err(()) };
            if pos != k {
                in_order = false;
            }
            slots[pos] = Some(&a.value);
        }
        if in_order {
            for (k, p) in decl.params.iter().enumerate() {
                match slots[k] {
                    Some(e) => {
                        if self.expr_as(e, &params[k])? == Ty::Never {
                            return Ok(Ty::Never);
                        }
                    }
                    None => self.default_arg(p, &params[k])?,
                }
            }
        } else {
            // Named arguments out of order: evaluate in source order, then pass in order.
            let mut temps: Vec<Option<u32>> = vec![None; decl.params.len()];
            for a in args {
                let pos = match &a.name {
                    Some(n) => decl.params.iter().position(|p| p.name.name == n.name),
                    None => slots
                        .iter()
                        .position(|s| s.is_some_and(|e| std::ptr::eq(e, &a.value))),
                }
                .ok_or(())?;
                let Some(vt) = self.valtype(&params[pos], a.value.span)? else {
                    return Err(());
                };
                if self.expr_as(&a.value, &params[pos])? == Ty::Never {
                    return Ok(Ty::Never);
                }
                let tmp = self.new_local(vt);
                self.emit(Instruction::LocalSet(tmp));
                temps[pos] = Some(tmp);
            }
            for (k, p) in decl.params.iter().enumerate() {
                match temps[k] {
                    Some(tmp) => self.emit(Instruction::LocalGet(tmp)),
                    None => self.default_arg(p, &params[k])?,
                }
            }
        }
        self.call(FuncKey::User(i));
        Ok(ret)
    }

    /// A parameter's default value. Only literals for now: anything else would need the
    /// callee's scope.
    fn default_arg(&mut self, p: &Param, t: &Ty) -> R {
        let Some(d) = &p.default else {
            return Err(()); // the checker reported the missing argument
        };
        match &d.kind {
            ExprKind::Lit(lit @ Lit::Str(segs))
                if segs.iter().all(|s| matches!(s, StrSegment::Text(_))) =>
            {
                self.lit(lit, t, d.span, false)
            }
            ExprKind::Lit(lit) if !matches!(lit, Lit::Str(_)) => self.lit(lit, t, d.span, false),
            ExprKind::Unary {
                op: UnOp::Neg,
                expr,
            } => match &expr.kind {
                ExprKind::Lit(lit @ (Lit::Int { .. } | Lit::Float { .. })) => {
                    self.lit(lit, t, d.span, true)
                }
                _ => self.unsupported("a default value that isn't a literal", 2, d.span),
            },
            _ => self.unsupported("a default value that isn't a literal", 2, d.span),
        }
    }

    /// `int(x)`, `long(x)`, `double(x)` and friends. Narrowing traps when the value
    /// doesn't fit.
    fn convert(&mut self, to: &str, arg: &Expr, span: Span) -> R<Ty> {
        use Instruction as I;
        let target = match to {
            "byte" => Ty::Byte,
            "int" => Ty::Int,
            "long" => Ty::Long,
            "float" => Ty::Float,
            "double" => Ty::Double,
            _ => return self.unsupported(&format!("`{to}(...)`"), 2, span),
        };
        let from = self.ty(arg);
        if self.expr_as(arg, &from)? == Ty::Never {
            return Ok(Ty::Never);
        }
        if from == target {
            return Ok(target);
        }
        match (&from, &target) {
            (Ty::Byte, Ty::Int) => {}
            (Ty::Byte, Ty::Long) => self.emit(I::I64ExtendI32U),
            (Ty::Byte, Ty::Float) => self.emit(I::F32ConvertI32U),
            (Ty::Byte, Ty::Double) => self.emit(I::F64ConvertI32U),
            (Ty::Int, Ty::Byte) => self.helper(Helper::IntToByte),
            (Ty::Int, Ty::Long) => self.emit(I::I64ExtendI32S),
            (Ty::Int, Ty::Float) => self.emit(I::F32ConvertI32S),
            (Ty::Int, Ty::Double) => self.emit(I::F64ConvertI32S),
            (Ty::Long, Ty::Byte) => self.helper(Helper::LongToByte),
            (Ty::Long, Ty::Int) => self.helper(Helper::LongToInt),
            (Ty::Long, Ty::Float) => self.emit(I::F32ConvertI64S),
            (Ty::Long, Ty::Double) => self.emit(I::F64ConvertI64S),
            (Ty::Float, Ty::Double) => self.emit(I::F64PromoteF32),
            (Ty::Double, Ty::Float) => self.emit(I::F32DemoteF64),
            (Ty::Float, Ty::Int) => self.emit(I::I32TruncF32S),
            (Ty::Float, Ty::Long) => self.emit(I::I64TruncF32S),
            (Ty::Float, Ty::Byte) => {
                self.emit(I::I32TruncF32S);
                self.helper(Helper::IntToByte);
            }
            (Ty::Double, Ty::Int) => self.emit(I::I32TruncF64S),
            (Ty::Double, Ty::Long) => self.emit(I::I64TruncF64S),
            (Ty::Double, Ty::Byte) => {
                self.emit(I::I32TruncF64S);
                self.helper(Helper::IntToByte);
            }
            _ => return self.unsupported(&format!("converting `{from}` to `{target}`"), 2, span),
        }
        Ok(target)
    }
}

/// How many globals a top-level `let` with this pattern has: one for a name, and one for
/// each name directly inside a tuple. It must agree with `Gen::declare_global`.
fn global_count(p: &Pattern) -> usize {
    match &p.kind {
        PatternKind::Name(_) => 1,
        PatternKind::Tuple(ps) => ps
            .iter()
            .filter(|p| matches!(p.kind, PatternKind::Name(_)))
            .count(),
        _ => 0,
    }
}

/// The names a pattern binds.
fn pattern_names(p: &Pattern, out: &mut Vec<String>) {
    match &p.kind {
        PatternKind::Name(id) if !is_case_name(&id.name) => out.push(id.name.clone()),
        PatternKind::Tuple(ps) => ps.iter().for_each(|p| pattern_names(p, out)),
        PatternKind::Case { args: Some(ps), .. } => ps.iter().for_each(|p| pattern_names(p, out)),
        _ => {}
    }
}

/// `None` and other names that are enum cases rather than bindings in a pattern.
fn is_case_name(name: &str) -> bool {
    name == "None"
}

/// A number literal, possibly negated or in braces.
fn literal_number(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Lit(Lit::Int { .. } | Lit::Float { .. }) => true,
        ExprKind::Unary {
            op: UnOp::Neg,
            expr,
        } => literal_number(expr),
        _ => false,
    }
}

/// The value of an integer literal's text (`_` already removed by the lexer).
fn parse_int(text: &str) -> Option<i128> {
    let (neg, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let v = if let Some(hex) = digits.strip_prefix("0x") {
        i128::from_str_radix(hex, 16).ok()?
    } else if let Some(bin) = digits.strip_prefix("0b") {
        i128::from_str_radix(bin, 2).ok()?
    } else {
        digits.parse().ok()?
    };
    Some(if neg { -v } else { v })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int_literals() {
        assert_eq!(parse_int("42"), Some(42));
        assert_eq!(parse_int("0xff"), Some(255));
        assert_eq!(parse_int("0b101"), Some(5));
        assert_eq!(parse_int("-7"), Some(-7));
        assert_eq!(parse_int("9223372036854775808"), Some(1 << 63));
    }
}
