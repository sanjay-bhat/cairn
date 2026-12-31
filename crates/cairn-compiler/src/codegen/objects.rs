//! Records, classes, enums, tuples, generics and interface values on Wasm GC (Phase 2,
//! milestones 1 and 2).
//!
//! How values are laid out (spec chapter 7):
//!
//! - A **record** or **class** is a struct with a field per declared field, in order. Record
//!   fields can't change; class fields can.
//! - An **enum** is a base struct holding a tag, the case's position. A case with data is a
//!   final subtype that adds the case's fields after the tag; a case without data is just the
//!   base struct. `match` reads the tag, then casts to the case.
//! - A **tuple** is a struct with a field per element, one struct type per list of types.
//!
//! All struct types go in one recursive group at the start of the type section, so a type's
//! index is final as soon as it's made and types can refer to each other (a linked list's
//! tail). Values are nullable references, so locals and globals can start empty; Cairn code
//! never sees a null.
//!
//! **Generics** (milestone 2) are compiled once per set of concrete types: `Box<int>` and
//! `Box<string>` are two struct types, and each generic function or method is generated for
//! the types it's called with. `Gen::def_of` gives a type's declaration with its type
//! arguments filled in, and `FnGen::subst` says what each generic parameter stands for in
//! the copy being generated.
//!
//! An **interface value** is a struct holding the object (as `eqref`) and a vtable: a struct
//! of function references, one per method, plus one that gives the object's text. Each
//! vtable entry is a small function that casts the object back to its type and calls the
//! method (`Member::Thunk`). The function types of the entries live in the same recursive
//! group as the structs, so the vtable's fields can name them.
//!
//! Each type's methods, properties and constructor become functions (`Member`), as do the
//! equality and printing functions decisions 0015 asks for, which are made only for types a
//! program compares or prints.

use super::runtime::Import;
use super::{scalar_valtype, type_feature, Body, FnGen, FuncKey, Gen, Label, Sig, R};
use crate::check::packages::{Apart, Meant};
use crate::check::symbols::{CaseSig, DefKind, FnSig, ParamSig, Resolver, Symbols, TypeDef};
use crate::check::ty::Ty;
use crate::check::{std_ns, stdlib};
use crate::diag::Span;
use crate::syntax::ast::*;
use std::borrow::Cow;
use std::collections::HashMap;
use std::rc::Rc;
use wasm_encoder::{
    BlockType, FieldType, HeapType, Instruction as I, RefType, StorageType, ValType,
};

/// A struct type before it has an index.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum GcKey {
    /// A record or class.
    Struct(Ty),
    /// An enum: the tag every case starts with. A case without data has this type.
    Base(Ty),
    /// An enum case with data, by its position.
    Case(Ty, usize),
    Tuple(Vec<Ty>),
    /// An interface value: the object and its vtable.
    Iface(Ty),
    /// An interface's vtable: a function reference per method.
    VTable(Ty),
    /// The function type of one vtable entry.
    Sig(Ty, String),
    /// The array holding a list's elements, by element type.
    Array(Ty),
    /// A `List<T>`: its array and its count.
    List(Ty),
    /// A function type: the struct its values start with. The function's own Wasm type is
    /// the next index.
    Closure(Ty),
    /// The box a captured `var` lives in, and what a task produced crosses the host in.
    BoxOf(Ty),
    /// What every task is started from: the code to run. Its function type is the next
    /// index (`codegen/tasks.rs`).
    TaskBase,
    /// What a call to one `async` function is started from: the code, then the arguments.
    TaskStart(super::FuncKey),
    /// A `Map<K, V>`, or a `Set<K>` with `void` as the value. The entry type and the
    /// array of entries are the next two indices.
    MapOf(Ty, Ty),
    /// An array of `int`s.
    IntArray,
    DequeOf(Ty),
    /// What every buffer starts from: where its numbers are in linear memory, how many,
    /// and their kind.
    Buffer,
    /// The buffer type for one element type: a subtype of `Buffer` with nothing added.
    BufferOf(Ty),
}

/// A struct type for the type section.
pub(super) struct GcDef {
    pub(super) fields: Vec<FieldType>,
    pub(super) is_final: bool,
    pub(super) supertype: Option<u32>,
    /// A function type (for vtable entries) instead of a struct.
    pub(super) func: Option<Sig>,
    /// An array type instead of a struct; `fields` holds its one element type.
    pub(super) array: bool,
}

/// A function that belongs to a type. Interned so `FuncKey` stays `Copy`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Member {
    /// A method, static or not, by name, with the types its own generic parameters stand
    /// for. The type is the one it's compiled for, which for an interface's default method
    /// is the type that implements the interface.
    Method(Ty, String, Vec<Ty>),
    /// A generic top-level function (by its position in `Gen::fns`) for one set of types.
    Fn(usize, Vec<Ty>),
    /// A vtable entry: takes the object as `eqref`, casts it to the first type and calls
    /// its method of the second type (an interface). `$str` is the entry that prints it.
    Thunk(Ty, Ty, String),
    /// An interface's method called through a value of it, as a function of its own:
    /// `(value, arguments) -> result`. An `async` method's task is started from this.
    IfaceCall(Ty, String),
    /// `Task.All` over tasks that produce the type: of a list of tasks, or with the type of
    /// the function it calls on each input (decision 0059). And whether what each produced
    /// is kept as it is, a `Result` too.
    TaskAll(Ty, Option<Ty>, bool),
    /// `Task.Race` over tasks that produce the type.
    TaskRace(Ty),
    /// The body of an `async Stream<T>` function or method, given by the key its maker has
    /// (`Fn` or `Method`): what the stream's producer runs (decision 0060).
    ProducerBody(Box<Member>),
    /// A stream's `Where` (0), `Select` (1; 3 where a task it is given isn't waited for) or
    /// `Take` (2), over a stream of the first type,
    /// with what it is given (the function's type, or `int`): a producer that pulls from
    /// the stream it was made from (decision 0060).
    StreamOp(u8, Ty, Ty),
    /// The default body of the second type's (an interface's) method, compiled for the
    /// first type. `Method` finds a default by itself; this says which interface, for a
    /// type with two interfaces that both have a default of that name.
    Default(Ty, Ty, String),
    /// A property's body.
    Prop(Ty, String),
    /// A record's or class's constructor.
    Ctor(Ty),
    /// `==` for a record, enum or tuple.
    Eq(Ty),
    /// The order of a tuple, record or enum (decision 0050): `(a, b) -> int`, negative, zero
    /// or positive.
    Order(Ty),
    /// A value's text (decision 0015).
    Str(Ty),
    /// A compound value taken apart for JavaScript, and one built back (decision 0069).
    ToJs(Ty),
    FromJs(Ty),
    /// The same two for a value a database holds, whose `Instant`s are whole numbers
    /// (`db.rs`).
    ToStored(Ty),
    FromStored(Ty),
    /// The way into a function value of this type that was lent to JavaScript (decision
    /// 0085): `(the value, its arguments in the plain form) -> its result in that form`,
    /// exported as `cairn.fn.N`.
    Lent(Ty),
    /// The producer of a stream from the host, by its binding's name, with the type of its
    /// items (decision 0085).
    HostStream(String, Ty),
    /// The adapter by which the host calls the program's `public` function (by its
    /// position in `Gen::fns`) checked: `(its arguments in the plain form) -> its result in
    /// that form` (decisions 0049 and 0086).
    Exported(usize),
    /// A function of a list type (`codegen/lists.rs`).
    List(Ty, super::lists::ListFn),
    /// `string.Split`.
    Split,
    /// `string.Runes`.
    Runes,
    /// A function of the buffer runtime, for one buffer type or (with `void`) for all.
    Buf(super::buffers::BufFn, Ty),
    /// A `test` block, by its position among the file's tests.
    Test(u32),
    /// A hash of a value that can be a map's key.
    Hash(Ty),
    /// SipHash-1-3 under the program's seed: of an `int` (0), a `long` (1) or a string (2).
    Sip(u8),
    /// A function of a map or set type (`codegen/maps.rs`).
    Map(Ty, super::maps::MapFn),
    /// A function of a deque type (`codegen/deques.rs`).
    Deque(Ty, super::deques::DequeFn),
    /// A list method that takes a function or orders the elements, for one list type and
    /// one result or key type (`codegen/list_fns.rs`).
    ListHof(Ty, String, Ty),
    /// A property's default body from an interface, compiled for a type that implements
    /// it: the type, the interface, the property.
    PropFrom(Ty, Ty, String),
    /// A lambda's code, by the order lambdas were met.
    Lambda(u32),
    /// The wrapper that makes a top-level function a function value.
    FnValue(usize),
    /// An `async` top-level function as a value, called the plain way (`closure_type`).
    FnValuePlain(usize),
    /// `cairn.task.run`, the export the host starts every task through.
    TaskRun,
    /// The code that starts a call to one `async` function as a task.
    TaskStart(super::FuncKey),
}

/// The syntax of a record, class or enum, with the members of its `extend` blocks.
pub(super) struct TypeAst<'a> {
    pub(super) record_params: Option<&'a [Param]>,
    pub(super) cases: &'a [EnumCase],
    pub(super) members: Members<'a>,
}

/// The members written for a type, its `extend` blocks' among them, and where each method
/// and property is: one of thousands is asked for by its name for each of the others.
#[derive(Clone, Default)]
pub(super) struct Members<'a> {
    pub(super) items: Vec<&'a Item>,
    functions: HashMap<Cow<'a, str>, usize>,
    properties: HashMap<Cow<'a, str>, usize>,
    /// What a class's constructor takes, if it has one.
    ctor: Option<&'a [Param]>,
}

impl<'a> Members<'a> {
    /// `of` is the type, where it is one the checker has: what its members go by there.
    fn extend(&mut self, items: &'a [Item], of: Option<&TypeDef>) {
        for it in items {
            let at = self.items.len();
            let name = |id: &'a Ident| called(of, id);
            match &it.kind {
                ItemKind::Function(f) | ItemKind::Extern(f) => {
                    self.functions.entry(name(&f.name)).or_insert(at);
                }
                ItemKind::Property(p) => {
                    self.properties.entry(name(&p.name)).or_insert(at);
                }
                ItemKind::Constructor(c) => {
                    self.ctor.get_or_insert(&c.params);
                }
                _ => {}
            }
            self.items.push(it);
        }
    }

    fn function(&self, name: &str) -> Option<(&'a Item, &'a FnDecl)> {
        let it: &'a Item = self.items[*self.functions.get(name)?];
        match &it.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => Some((it, f)),
            _ => None,
        }
    }

    fn property(&self, name: &str) -> Option<(&'a Item, &'a PropertyDecl)> {
        let it: &'a Item = self.items[*self.properties.get(name)?];
        match &it.kind {
            ItemKind::Property(p) => Some((it, p)),
            _ => None,
        }
    }
}

/// What a member declared as `id` in the type `of` goes by: one of the library's makes way for
/// the program's of the same name (`TypeDef::own`).
fn called<'a>(of: Option<&TypeDef>, id: &'a Ident) -> Cow<'a, str> {
    let Some(def) = of else {
        return Cow::Borrowed(&id.name);
    };
    // What a package added is kept by a name that says whose it is (decision 0145).
    let added = def.apart.added.get(&id.name);
    match added.and_then(|all| all.iter().find(|a| a.span == id.span)) {
        Some(a) => Cow::Owned(a.stored.clone()),
        None => std_ns::theirs(def, &id.name, id.span),
    }
}

/// Between the name of an interface's default and the interface, where a type has two of that
/// name from two packages and this isn't the first's.
const AS: &str = " as ";

const TAG: FieldType = FieldType {
    element_type: StorageType::Val(ValType::I32),
    mutable: false,
};

/// A type with nothing left to fill in: no generic parameters and no unknown parts.
pub(super) fn is_concrete(t: &Ty) -> bool {
    match t {
        Ty::Param(_) | Ty::Unknown | Ty::TypeName(_) => false,
        Ty::Option(a) | Ty::List(a) | Ty::Set(a) | Ty::Deque(a) | Ty::Buffer(a) | Ty::Task(a) => {
            is_concrete(a)
        }
        Ty::Result(a, b) | Ty::Map(a, b) => is_concrete(a) && is_concrete(b),
        Ty::Tuple(ts) | Ty::Named(_, ts) | Ty::Opaque(_, ts) => ts.iter().all(is_concrete),
        Ty::Func(ps, r, _) => ps.iter().all(is_concrete) && is_concrete(r),
        _ => true,
    }
}

/// Types nested deeper than this stop generic code being copied: a function that calls
/// itself with `Box<T>` would otherwise be copied for ever.
const MAX_TYPE_DEPTH: usize = 24;
/// And types of more parts than this: `F<(T, T)>` is one level deeper each time and twice
/// the size, so depth alone lets it reach millions of parts.
const MAX_TYPE_PARTS: usize = 512;
/// And more copies than this in one program. A function that calls itself with two
/// different larger types, `F<(T, int)>` and `F<(int, T)>`, doubles its copies at every
/// level while each type stays small: neither limit above sees it.
const MAX_COPIES: usize = 5_000;
/// And more than this between them, in Wasm instructions: a thousand copies of a function
/// of 15 KB are few enough, and took seconds and most of a gigabyte (the review of 23
/// December 2026).
const MAX_COPIED: usize = 3_000_000;

/// Whether `t` is past what generic code is copied for.
pub(super) fn ever_larger(t: &Ty) -> bool {
    t.larger_than(MAX_TYPE_PARTS) || depth(t) > MAX_TYPE_DEPTH
}

fn depth(t: &Ty) -> usize {
    match t {
        Ty::Option(a) | Ty::List(a) | Ty::Set(a) | Ty::Deque(a) | Ty::Buffer(a) | Ty::Task(a) => {
            1 + depth(a)
        }
        Ty::Result(a, b) | Ty::Map(a, b) => 1 + depth(a).max(depth(b)),
        Ty::Tuple(ts) | Ty::Named(_, ts) | Ty::Opaque(_, ts) => {
            1 + ts.iter().map(depth).max().unwrap_or(0)
        }
        Ty::Func(ps, r, _) => 1 + ps.iter().map(depth).max().unwrap_or(0).max(depth(r)),
        _ => 0,
    }
}

/// An interface's types: its value struct, its vtable struct, and for each method that can
/// be called through a value, its name, vtable field, function type, parameters and result.
#[derive(Clone)]
pub(super) struct Iface {
    pub(super) value: u32,
    pub(super) vtable: u32,
    /// The function type of the entry that gives the object's text.
    pub(super) str_sig: u32,
    pub(super) methods: Vec<IfaceMethod>,
}

#[derive(Clone)]
pub(super) struct IfaceMethod {
    pub(super) name: String,
    pub(super) field: u32,
    pub(super) sig: u32,
    pub(super) params: Vec<Ty>,
    pub(super) ret: Ty,
}

/// The vtable entry every interface has first: the object's text.
pub(super) const STR_ENTRY: &str = "$str";

/// The start of a property's name in a vtable: `$get.Name`.
pub(super) const GETTER: &str = "$get.";

const EQREF: ValType = ValType::Ref(RefType::EQREF);

pub(super) fn ref_to(idx: u32) -> ValType {
    ValType::Ref(RefType {
        nullable: true,
        heap_type: HeapType::Concrete(idx),
    })
}

// -------------------------------------------------------------------------------- the module

impl<'a> Gen<'a> {
    pub(super) fn declare_type(&mut self, item: &'a Item) {
        let syms: &'a Symbols = self.syms;
        let members = |name: &Ident, items: &'a [Item]| {
            let mut out = Members::default();
            out.extend(items, syms.types.get(&name.name).map(|d| &**d));
            out
        };
        let (name, ast) = match &item.kind {
            ItemKind::Record(r) => (
                &r.name.name,
                TypeAst {
                    record_params: Some(&r.params),
                    cases: &[],
                    members: members(&r.name, &r.members),
                },
            ),
            ItemKind::Class(c) => (
                &c.name.name,
                TypeAst {
                    record_params: None,
                    cases: &[],
                    members: members(&c.name, &c.members),
                },
            ),
            ItemKind::Enum(e) => (
                &e.name.name,
                TypeAst {
                    record_params: None,
                    cases: &e.cases,
                    members: members(&e.name, &e.members),
                },
            ),
            // For the default bodies of its methods.
            ItemKind::Interface(i) => (
                &i.name.name,
                TypeAst {
                    record_params: None,
                    cases: &[],
                    members: members(&i.name, &i.members),
                },
            ),
            _ => return,
        };
        if self.type_asts.contains_key(name) {
            return; // the checker reported C0211
        }
        self.type_order.push(name.clone());
        self.type_asts.insert(name.clone(), ast);
    }

    /// `JsError`, which the language declares unless the program has its own: read from its
    /// source, and in no program that doesn't use it, so it isn't in `type_order`.
    pub(super) fn declare_js_error(&mut self) {
        if !self.is_js_error(crate::check::symbols::JS_ERROR) {
            return;
        }
        if let Some(TopDecl::Item(item)) = super::js_error_file().decls.first() {
            self.declare_type(item);
            self.type_order.pop();
        }
    }

    /// Whether `name` is the language's own `JsError`, and no type of the program's.
    fn is_js_error(&self, name: &str) -> bool {
        name == crate::check::symbols::JS_ERROR
            && (self.syms.types.get(name)).is_some_and(|d| d.is_the_languages())
    }

    pub(super) fn declare_extend(&mut self, item: &'a Item) {
        let ItemKind::Extend(x) = &item.kind else {
            return;
        };
        if let TypeKind::Named { path, .. } = &x.target.kind {
            let target = self.full(&path.to_string(), path.span).to_string();
            // `extend Std.Time.Duration` is the type the checker took it for.
            let known = |name: &str| self.syms.types.contains_key(name);
            let target = crate::check::symbols::std_in_full(&target, known)
                .filter(|short| known(short))
                .unwrap_or(target);
            // What a program gives `JsError` is compiled as its own types' members are.
            if self.is_js_error(&target) && !self.type_order.contains(&target) {
                self.type_order.push(target.clone());
            }
            if let Some(ast) = self.type_asts.get_mut(&target) {
                ast.members
                    .extend(&x.members, self.syms.types.get(&target).map(|d| &**d));
                return;
            }
        }
        // A type the program didn't declare: the checker says which.
        let syms: &'a Symbols = self.syms;
        let Some(i) = syms.std_ext_at.get(&x.target.span) else {
            return;
        };
        let (ty, def) = &syms.std_ext[*i];
        let of = Some(def);
        match self.ext_ids.get(ty) {
            Some(&i) => self.ext_asts[i].1.extend(&x.members, of),
            None => {
                self.ext_ids.insert(ty.clone(), self.ext_asts.len());
                let mut members = Members::default();
                members.extend(&x.members, of);
                self.ext_asts.push((ty.clone(), members));
            }
        }
    }

    /// Queues every constructor, method and property of the types that aren't generic.
    pub(super) fn declare_members(&mut self) {
        let syms: &'a Symbols = self.syms;
        for name in self.type_order.clone() {
            let Some(def) = syms.types.get(&name) else {
                continue;
            };
            if !def.generics.is_empty() || def.kind == DefKind::Interface {
                // A generic type is compiled per set of type arguments, and an interface's
                // default bodies per type that uses them: both when something needs them.
                continue;
            }
            let ty = Ty::Named(name.clone(), Vec::new());
            // A host object is made in JavaScript, and its members are compiled when they
            // are called (decision 0085).
            if self.is_host(&ty) {
                continue;
            }
            if !self.seeds(def.span) {
                continue;
            }
            if matches!(def.kind, DefKind::Record | DefKind::Class) {
                let key = self.member_key(Member::Ctor(ty.clone()));
                self.func(key);
            }
            for m in self.type_asts[&name].members.items.clone() {
                let member = match &m.kind {
                    ItemKind::Function(f) if f.generics.is_empty() && f.body.is_some() => {
                        let name = called(Some(def), &f.name).into_owned();
                        Member::Method(ty.clone(), name, Vec::new())
                    }
                    ItemKind::Property(p) => {
                        Member::Prop(ty.clone(), called(Some(def), &p.name).into_owned())
                    }
                    _ => continue,
                };
                let key = self.member_key(member);
                self.func(key);
            }
        }
        // And what `extend` blocks add to types the program didn't declare.
        for (ty, members) in self.ext_asts.clone() {
            let def = syms.ext(&ty);
            for m in members.items {
                let member = match &m.kind {
                    ItemKind::Function(f) if !self.seeds(f.name.span) => continue,
                    ItemKind::Function(f) if f.generics.is_empty() && f.body.is_some() => {
                        Member::Method(ty.clone(), called(def, &f.name).into_owned(), Vec::new())
                    }
                    ItemKind::Property(p) if !self.seeds(p.name.span) => continue,
                    ItemKind::Property(p) if !m.is_static => {
                        Member::Prop(ty.clone(), called(def, &p.name).into_owned())
                    }
                    _ => continue,
                };
                let key = self.member_key(member);
                self.func(key);
            }
        }
    }

    /// The members `extend` blocks add to `t`, a type the program didn't declare.
    fn ext_members(&self, t: &Ty) -> Option<&Members<'a>> {
        self.ext_ids.get(t).map(|&i| &self.ext_asts[i].1)
    }

    /// The names a top-level `let` binds, in the order its pattern binds them, with their
    /// types: each is a global.
    pub(super) fn top_bindings(&self, p: &Pattern, t: &Ty) -> Vec<(String, Ty)> {
        let mut out = Vec::new();
        match &p.kind {
            // A lone name is always a binding, whatever its type.
            PatternKind::Name(id) => out.push((id.name.clone(), t.clone())),
            _ => self.pattern_bindings(p, t, &mut out),
        }
        out
    }

    fn pattern_bindings(&self, p: &Pattern, t: &Ty, out: &mut Vec<(String, Ty)>) {
        let sub = |ps: &[Pattern], tys: Vec<Ty>, out: &mut Vec<(String, Ty)>| {
            for (i, p) in ps.iter().enumerate() {
                let t = tys.get(i).cloned().unwrap_or(Ty::Unknown);
                self.pattern_bindings(p, &t, out);
            }
        };
        match &p.kind {
            PatternKind::Name(id) => {
                let unit = self.def_of(t).is_some_and(|d| {
                    d.kind == DefKind::Enum
                        && d.cases
                            .iter()
                            .any(|c| c.name == id.name && c.fields.is_none())
                });
                if !unit {
                    out.push((id.name.clone(), t.clone()));
                }
            }
            PatternKind::Tuple(ps) => {
                let tys = match t {
                    Ty::Tuple(ts) => ts.clone(),
                    _ => Vec::new(),
                };
                sub(ps, tys, out);
            }
            PatternKind::Case { path, args } => {
                let case = &path.segments.last().expect("a path has a segment").name;
                let tys = match self.def_of(t) {
                    Some(d) if d.kind == DefKind::Enum => d
                        .case(case)
                        .and_then(|c| c.fields.as_ref())
                        .map(|fs| fs.iter().map(|f| f.ty.clone()).collect())
                        .unwrap_or_default(),
                    Some(d) => d.fields.iter().map(|f| f.ty.clone()).collect(),
                    None => Vec::new(),
                };
                sub(args.as_deref().unwrap_or_default(), tys, out);
            }
            PatternKind::List { items, .. } => {
                let e = match t {
                    Ty::List(e) => (**e).clone(),
                    _ => Ty::Unknown,
                };
                sub(items, vec![e; items.len()], out);
            }
            PatternKind::Wild | PatternKind::Lit(_) => {}
        }
    }

    /// A written type, such as the `Point` in `let p: Point = ...`.
    pub(super) fn resolve(&self, t: &Type, generics: &[String]) -> Ty {
        Resolver {
            type_names: &self.type_names,
            names: self.names,
            declared: &crate::check::symbols::NO_DECLARED,
        }
        .resolve(t, generics, &mut Vec::new())
    }

    pub(super) fn member_key(&mut self, m: Member) -> FuncKey {
        if let Some(&id) = self.member_ids.get(&m) {
            return FuncKey::Member(id);
        }
        let id = self.members.len() as u32;
        self.members.push(m.clone());
        self.member_ids.insert(m, id);
        FuncKey::Member(id)
    }

    // ---------------------------------------------------------------------------- types

    /// The Wasm type of a value: `None` for `void` and `never`, or the type (perhaps inside
    /// this one, such as a record's field) that can't be compiled yet.
    pub(super) fn valtype_of(&mut self, t: &Ty) -> Result<Option<ValType>, Ty> {
        if let Ok(v) = scalar_valtype(t) {
            return Ok(v);
        }
        // A host object is the JavaScript object itself (decision 0085).
        if self.is_host(t) {
            return Ok(Some(ValType::EXTERNREF));
        }
        Ok(Some(ref_to(self.gc_type(t)?)))
    }

    /// The struct type of a record, class, enum (its base) or tuple.
    fn gc_type(&mut self, t: &Ty) -> Result<u32, Ty> {
        // `record P<T>(List<P<(T, T)>> Next)`: every type it holds holds a larger one.
        if matches!(t, Ty::Named(..)) && ever_larger(t) {
            return Err(t.clone());
        }
        match t {
            Ty::Named(..) | Ty::Option(_) | Ty::Result(..) if !is_concrete(t) => Err(t.clone()),
            Ty::Named(..) | Ty::Option(_) | Ty::Result(..) => match self.def_of(t) {
                Some(def) if matches!(def.kind, DefKind::Record | DefKind::Class) => {
                    // Asked for at every use of the type: its fields are copied once.
                    let key = GcKey::Struct(t.clone());
                    if let Some(made) = self.gc_ids.get(&key) {
                        return made.clone();
                    }
                    let fields = def.fields.iter().map(|f| f.ty.clone()).collect();
                    let mutable = def.kind == DefKind::Class;
                    self.gc_define(key, None, true, Vec::new(), fields, mutable)
                }
                Some(def) if def.kind == DefKind::Enum => self.gc_define(
                    GcKey::Base(t.clone()),
                    None,
                    false,
                    vec![TAG],
                    Vec::new(),
                    false,
                ),
                Some(def) if def.kind == DefKind::Interface => self.iface_type(t).map(|i| i.value),
                _ => Err(t.clone()),
            },
            Ty::List(e) if is_concrete(t) => self.list_type(e),
            Ty::Func(..) if is_concrete(t) => self.closure_type(t),
            Ty::Map(..) | Ty::Set(_) if is_concrete(t) => self.map_type(t),
            Ty::Deque(e) if is_concrete(t) => self.deque_type(e),
            Ty::Buffer(e) if is_concrete(t) => self.buffer_type(e),
            Ty::Tuple(ts) => self.gc_define(
                GcKey::Tuple(ts.clone()),
                None,
                true,
                Vec::new(),
                ts.clone(),
                false,
            ),
            _ => Err(t.clone()),
        }
    }

    /// The struct type of an enum case with data.
    pub(super) fn case_type(&mut self, t: &Ty, k: usize) -> Result<u32, Ty> {
        let base = self.gc_type(t)?;
        let key = GcKey::Case(t.clone(), k);
        if let Some(made) = self.gc_ids.get(&key) {
            return made.clone();
        }
        let Some(def) = self.def_of(t) else {
            return Err(t.clone());
        };
        let fields = def.cases[k]
            .fields
            .as_ref()
            .map(|fs| fs.iter().map(|f| f.ty.clone()).collect())
            .unwrap_or_default();
        self.gc_define(key, Some(base), true, vec![TAG], fields, false)
    }

    /// Makes a struct type, or finds the one already made. Its index is taken before its
    /// fields are worked out, so a field can refer to the type itself.
    fn gc_define(
        &mut self,
        key: GcKey,
        supertype: Option<u32>,
        is_final: bool,
        prefix: Vec<FieldType>,
        field_tys: Vec<Ty>,
        mutable: bool,
    ) -> Result<u32, Ty> {
        if let Some(r) = self.gc_ids.get(&key) {
            return r.clone();
        }
        let idx = self.gc.len() as u32;
        self.gc.push(GcDef {
            fields: prefix.clone(),
            is_final,
            supertype,
            func: None,
            array: false,
        });
        self.gc_ids.insert(key.clone(), Ok(idx));
        let mut fields = prefix;
        for (i, ft) in field_tys.iter().enumerate() {
            let vt = match self.valtype_of(ft) {
                Ok(Some(vt)) => Ok(vt),
                Ok(None) => Err(Ty::Void),
                Err(inner) => Err(inner),
            };
            match vt {
                Ok(vt) => fields.push(FieldType {
                    element_type: StorageType::Val(vt),
                    mutable,
                }),
                Err(inner) => {
                    self.blame_field(&key, i, ft);
                    self.gc_ids.insert(key, Err(inner.clone()));
                    return Err(inner);
                }
            }
        }
        self.gc[idx as usize].fields = fields;
        Ok(idx)
    }

    /// Remembers that field `i` of a record, class or tuple is why it can't be compiled.
    fn blame_field(&mut self, key: &GcKey, i: usize, field_ty: &Ty) {
        let syms: &'a Symbols = self.syms;
        let span = self.blame.get(field_ty).copied().or_else(|| match key {
            GcKey::Case(Ty::Named(n, _), k) => {
                let case = &syms.types.get(n)?.cases.get(*k)?.name;
                let param = self
                    .case_params(&Ty::Named(n.clone(), Vec::new()), case)
                    .get(i)?;
                param.ty.as_ref().map(|t| t.span)
            }
            GcKey::Struct(Ty::Named(n, _)) => {
                let ast = self.type_asts.get(n)?;
                let ty = match ast.record_params {
                    Some(ps) => ps.get(i)?.ty.as_ref(),
                    None => ast
                        .members
                        .items
                        .iter()
                        .filter_map(|m| match &m.kind {
                            ItemKind::Field(fd) => Some(&fd.ty),
                            _ => None,
                        })
                        .nth(i),
                };
                ty.map(|t| t.span)
            }
            _ => None,
        });
        let Some(span) = span else { return };
        match key {
            GcKey::Struct(t) => {
                self.blame.entry(t.clone()).or_insert(span);
            }
            GcKey::Tuple(ts) => {
                self.blame.entry(Ty::Tuple(ts.clone())).or_insert(span);
            }
            GcKey::Case(t, k) => {
                self.case_blame.entry((t.clone(), *k)).or_insert(span);
            }
            _ => {}
        }
    }

    /// The struct index of a type whose `valtype_of` already succeeded.
    pub(super) fn struct_index(&mut self, t: &Ty) -> u32 {
        self.gc_type(t).unwrap_or(0)
    }

    /// A type's declaration with its generic parameters replaced by the type's arguments, so
    /// `Box<int>`'s field is an `int`. Everything that reads fields, cases, constructors,
    /// properties or method signatures goes through here.
    pub(super) fn def_of(&self, t: &Ty) -> Option<Rc<TypeDef>> {
        if let Some(d) = self.defs.borrow().get(t) {
            return Some(d.clone());
        }
        // `Option` and `Result` are enums the language knows: `Some(value)` and `None`,
        // `Ok(value)` and `Err(error)`. Their cases' data has no name, so it prints as
        // `Some(9)`, and a `void` inside (`Result<void, E>`) takes no room.
        let builtin = |name: &str, cases: Vec<(&str, Option<&Ty>)>| TypeDef {
            name: name.to_string(),
            kind: DefKind::Enum,
            generics: Vec::new(),
            fields: Vec::new(),
            cases: cases
                .into_iter()
                .map(|(case, data)| CaseSig {
                    name: case.to_string(),
                    span: crate::diag::Span::new(0, 0),
                    fields: data.map(|ty| {
                        let held = !matches!(ty, Ty::Void);
                        held.then(|| ParamSig {
                            name: String::new(),
                            ty: ty.clone(),
                            default: None,
                            span: crate::diag::Span::new(0, 0),
                        })
                        .into_iter()
                        .collect()
                    }),
                })
                .collect(),
            methods: Vec::new(),
            properties: Vec::new(),
            ctor: None,
            implements: Vec::new(),
            span: Span::new(0, 0),
            private_members: Default::default(),
            opaque: false,
            places: Default::default(),
            own: Default::default(),
            apart: Default::default(),
        };
        let made = match t {
            Ty::Option(v) => Some(builtin("Option", vec![("Some", Some(v)), ("None", None)])),
            Ty::Result(v, e) => Some(builtin("Result", vec![("Ok", Some(v)), ("Err", Some(e))])),
            _ => None,
        };
        if let Some(d) = made {
            let d = Rc::new(d);
            self.defs.borrow_mut().insert(t.clone(), d.clone());
            return Some(d);
        }
        let Ty::Named(n, args) = t else {
            return None;
        };
        let def = self.syms.types.get(n)?;
        let mut d = TypeDef::clone(def);
        if !def.generics.is_empty() {
            let subst: Vec<(String, Ty)> = def
                .generics
                .iter()
                .cloned()
                .zip(args.iter().cloned().chain(std::iter::repeat(Ty::Unknown)))
                .collect();
            let params = |ps: &mut Vec<crate::check::symbols::ParamSig>| {
                ps.iter_mut().for_each(|p| p.ty = p.ty.subst(&subst));
            };
            d.fields.iter_mut().for_each(|f| f.ty = f.ty.subst(&subst));
            d.cases.iter_mut().for_each(|c| {
                if let Some(fs) = &mut c.fields {
                    params(fs);
                }
            });
            if let Some(ps) = &mut d.ctor {
                params(ps);
            }
            d.properties
                .iter_mut()
                .for_each(|(_, t)| *t = t.subst(&subst));
            d.implements.iter_mut().for_each(|t| *t = t.subst(&subst));
            (d.apart.by.iter_mut()).for_each(|(t, _)| *t = t.subst(&subst));
            for m in &mut d.methods {
                params(&mut m.params);
                m.ret = m.ret.subst(&subst);
            }
        }
        let d = Rc::new(d);
        self.defs.borrow_mut().insert(t.clone(), d.clone());
        Some(d)
    }

    /// What a type's generic parameters stand for: `[("T", int)]` for `Box<int>`.
    pub(super) fn subst_of(&self, t: &Ty) -> Vec<(String, Ty)> {
        match t {
            Ty::Named(n, args) => match self.syms.types.get(n) {
                Some(def) => def
                    .generics
                    .iter()
                    .cloned()
                    .zip(args.iter().cloned())
                    .collect(),
                None => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// Whether `t` is an `extern class`: a handle on a JavaScript object (decision 0085).
    /// Whether a value of `t` crosses to JavaScript as a handle (decisions 0040 and 0049):
    /// an `opaque` type, a class of the program's, or an interface's value.
    pub(super) fn is_handle(&self, t: &Ty) -> bool {
        if self.is_host(t) {
            return false;
        }
        // The standard library's own opaque records (`HttpResponse`) are built by its code
        // from what the loader's own modules give, so they cross as what they are made of.
        self.def_of(t).is_some_and(|d| {
            !crate::check::std_ns::is_std(d.span)
                && (d.opaque || matches!(d.kind, DefKind::Class | DefKind::Interface))
        })
    }

    pub(super) fn is_host(&self, t: &Ty) -> bool {
        matches!(t, Ty::Named(n, args) if args.is_empty() && self.syms.hosts.contains_key(n))
    }

    pub(super) fn is_interface(&self, t: &Ty) -> bool {
        self.def_of(t).is_some_and(|d| d.kind == DefKind::Interface)
    }

    /// What the member `name` of `t` goes by for code written at `at`: the library's own code
    /// means the library's, where the program gave the type one of the same name.
    ///
    /// Where there are packages it is what the file at `at` sees by that name (decision 0145):
    /// `Symbols::seen_from` gave the checker the same.
    pub(super) fn member_name<'n>(&self, t: &Ty, name: &'n str, at: Span) -> Cow<'n, str> {
        let Some(sight) = self.sight(at) else {
            return match self.def_of(t) {
                Some(def) => std_ns::theirs(&def, name, at),
                None => Cow::Borrowed(name),
            };
        };
        if let Some(added) = self.syms.ext(t) {
            return match added.meant(name, sight, Some(t)) {
                Meant::Added(a, _) => Cow::Owned(a.stored.clone()),
                _ => Cow::Borrowed(name),
            };
        }
        let Some(def) = self.def_of(t) else {
            return Cow::Borrowed(name);
        };
        match def.meant(name, sight, None) {
            Meant::Added(a, _) => Cow::Owned(a.stored.clone()),
            Meant::Nothing if def.kind != DefKind::Interface => {
                let shut = |i: &Ty| {
                    let by = def.apart.by.iter().find(|(b, _)| b == i);
                    by.is_some_and(|(_, by)| !self.names.is_some_and(|n| n.opens(sight, *by)))
                };
                let mut seen = def.implements.iter().filter(|i| !shut(i));
                let given = seen.find_map(|i| self.given_by(t, i, name, at));
                given.map_or(Cow::Borrowed(name), Cow::Owned)
            }
            _ => Cow::Borrowed(name),
        }
    }

    /// What the file at `at` sees of what packages add to types, if there are any and the file
    /// isn't the library's.
    fn sight(&self, at: Span) -> Option<&'a crate::project::Sight> {
        let names = self.names.filter(|n| n.has_packages())?;
        names.sight(at).filter(|_| !std_ns::is_std(at))
    }

    /// What `t`'s member `name` goes by, where it is the default in `iface`, one of its
    /// interfaces, that a file at `at` means. The first interface that has one gives a type its
    /// member by the plain name, and another's says whose it is.
    fn given_by(&self, t: &Ty, iface: &Ty, name: &str, at: Span) -> Option<String> {
        let named = self.member_name(iface, name, at).into_owned();
        let has = |i: &Ty| self.function_in(i, &named) || self.property_in(i, &named).is_some();
        if !has(iface) {
            return None;
        }
        let first = self.def_of(t)?.implements.iter().find(|i| has(i)).cloned();
        Some(match first.as_ref() == Some(iface) {
            true => named,
            false => format!("{named}{AS}{iface}"),
        })
    }

    fn function_in(&self, iface: &Ty, name: &str) -> bool {
        (self.own_decl(iface, name)).is_some_and(|(_, f)| f.body.is_some())
    }

    /// What the member `name` of the interface `iface` goes by in `t`, which implements it:
    /// what the package that says so means by that name, or the interface's own default.
    pub(super) fn implementing(&self, t: &Ty, iface: &Ty, name: &str) -> (String, Option<Span>) {
        let as_written = (name.to_string(), None);
        let Some(names) = self.names.filter(|n| n.has_packages()) else {
            return as_written;
        };
        let Some(def) = self.def_of(t).filter(|d| d.kind != DefKind::Interface) else {
            return as_written;
        };
        let by = def.apart.by.iter().find(|(i, _)| i == iface);
        let at = by.map_or(def.span, |(_, at)| *at);
        let Some(sight) = names.sight(at).filter(|_| !std_ns::is_std(at)) else {
            return (self.member_name(t, name, at).into_owned(), Some(at));
        };
        let own = match def.meant(name, sight, None) {
            Meant::Added(a, _) => a.stored.clone(),
            Meant::Own => name.to_string(),
            // The default, by the name the interface's own files say it.
            _ => {
                let theirs = self.def_of(iface).map_or(at, |i| i.span);
                let given = self.given_by(t, iface, name, theirs);
                given.unwrap_or_else(|| name.to_string())
            }
        };
        (own, Some(at))
    }

    /// The interface that a name says its member is from (`given_by`), and its name there.
    fn said_from<'n>(&self, t: &Ty, name: &'n str) -> (&'n str, Option<Ty>) {
        let Some((plain, of)) = name.split_once(AS) else {
            return (name, None);
        };
        let def = self.def_of(t);
        let from = def.and_then(|d| d.implements.iter().find(|i| i.to_string() == of).cloned());
        (plain, from)
    }

    /// The library's member `name` of its own type `t`, for a call the compiler writes itself.
    pub(super) fn library_s(&self, t: &Ty, name: &str) -> String {
        let at = self.def_of(t).map_or(Span::at(0), |d| d.span);
        self.member_name(t, name, at).into_owned()
    }

    /// Whether `name`, written at `at` after a value of `t` or after the type, is the
    /// program's member and not the field or case the library's type has by that name.
    pub(super) fn hidden(&self, t: &Ty, name: &str, at: Span) -> bool {
        let def = self.def_of(t);
        match self.sight(at) {
            None => !std_ns::is_std(at) && def.is_some_and(|d| d.own.contains(name)),
            Some(s) => def.is_some_and(|d| matches!(d.meant(name, s, None), Meant::Added(..))),
        }
    }

    /// A record's or class's field: its position in the struct and its type.
    pub(super) fn field_of(&self, t: &Ty, name: &str) -> Option<(u32, Ty)> {
        let def = self.def_of(t)?;
        if !matches!(def.kind, DefKind::Record | DefKind::Class) {
            return None;
        }
        let i = def.field_at(name)?;
        Some((i as u32, def.fields[i].ty.clone()))
    }

    pub(super) fn property_of(&self, t: &Ty, name: &str) -> Option<Ty> {
        if let (plain, Some(iface)) = self.said_from(t, name) {
            return self.property_of(&iface, plain);
        }
        if let Some(added) = self.syms.ext(t) {
            let (_, t) = added.property(name)?;
            return Some(t.clone());
        }
        let def = self.def_of(t)?;
        let own = def.property(name);
        if let Some((_, t)) = own {
            return Some(t.clone());
        }
        // A default from an interface the type implements.
        def.implements.iter().find_map(|i| {
            let idef = self.def_of(i)?;
            let (_, t) = idef.property(name)?;
            Some(t.clone())
        })
    }

    fn property_in(&self, home: &Ty, name: &str) -> Option<(&'a Item, &'a PropertyDecl)> {
        match home {
            Ty::Named(n, _) => self.type_asts.get(n)?.members.property(name),
            _ => self.ext_members(home)?.property(name),
        }
    }

    /// Whether `t` takes the property `name` from the default in `iface`: it has none of
    /// its own, and `iface` has one.
    pub(super) fn inherits_property(&self, t: &Ty, iface: &Ty, name: &str) -> bool {
        self.property_in(t, name).is_none()
            && self.field_of(t, name).is_none()
            && self.property_in(iface, name).is_some()
    }

    /// The interface whose default gives `t` the property `name`, if `t` doesn't declare
    /// it itself.
    fn property_default_from(&self, t: &Ty, name: &str) -> Option<Ty> {
        if let (_, Some(iface)) = self.said_from(t, name) {
            return Some(iface);
        }
        if self.property_in(t, name).is_some() {
            return None;
        }
        self.def_of(t)?
            .implements
            .iter()
            .find(|i| self.property_in(i, name).is_some())
            .cloned()
    }

    /// The interface whose default body gives `t` the method `name`, if `t` doesn't
    /// declare it itself.
    fn default_from(&self, t: &Ty, name: &str) -> Option<Ty> {
        if let (_, Some(iface)) = self.said_from(t, name) {
            return Some(iface);
        }
        let def = self.def_of(t)?;
        if def.kind == DefKind::Interface || def.method(name).is_some() {
            return None;
        }
        def.implements
            .iter()
            .find(|i| {
                self.def_of(i).is_some_and(|d| {
                    d.kind == DefKind::Interface && d.method(name).is_some_and(|m| m.has_body)
                })
            })
            .cloned()
    }

    /// A method of the type: one it declares (also in an `extend` block), or a default body
    /// from an interface it implements. Parameter and result types are the type's own.
    pub(super) fn method_sig(&self, t: &Ty, name: &str) -> Option<FnSig> {
        if let Some(added) = self.syms.ext(t) {
            return added.method(name).cloned();
        }
        let def = self.def_of(t)?;
        if let Some(m) = def.method(name) {
            return Some(m.clone());
        }
        let iface = self.def_of(&self.default_from(t, name)?)?;
        iface.method(self.said_from(t, name).0).cloned()
    }

    /// The `From` by which `?` turns a `failed` into a `wanted`, as the checker found it
    /// (`Checker::error_from`: the two must agree).
    pub(super) fn error_from(&self, failed: &Ty, wanted: &Ty, at: Span) -> Option<Member> {
        let Ty::Named(_, args) = wanted else {
            return None;
        };
        if !args.is_empty() {
            return None;
        }
        let named = self.member_name(wanted, "From", at);
        let from = self.method_sig(wanted, &named)?;
        let (_, decl) = self.method_decl(wanted, &named)?;
        (from.is_static
            && !from.is_async
            && decl.body.is_some()
            && from.generics.is_empty()
            && from.params.len() == 1
            && from.params[0].ty == *failed
            && from.ret == *wanted)
            .then(|| Member::Method(wanted.clone(), named.into_owned(), Vec::new()))
    }

    /// The method as written in the type's (or interface's) own declaration.
    fn own_decl(&self, t: &Ty, name: &str) -> Option<(&'a Item, &'a FnDecl)> {
        match t {
            Ty::Named(n, _) => self.type_asts.get(n)?.members.function(name),
            _ => self.ext_members(t)?.function(name),
        }
    }

    fn method_decl(&self, t: &Ty, name: &str) -> Option<(&'a Item, &'a FnDecl)> {
        self.own_decl(t, name)
            .or_else(|| self.own_decl(&self.default_from(t, name)?, self.said_from(t, name).0))
    }

    /// The default that an interface of `t` gives parameter `k` of its method `name`: the same
    /// in each that gives one, which the checker holds a type to (C0229).
    fn interface_default(&self, t: &Ty, name: &str, k: usize) -> Option<&'a Expr> {
        let own;
        let name = self.said_from(t, name).0;
        let implements = match self.syms.ext(t) {
            Some(added) => &added.implements,
            None => {
                own = self.def_of(t)?.implements.clone();
                &own
            }
        };
        implements
            .iter()
            .find_map(|i| self.own_decl(i, name)?.1.params.get(k)?.default.as_ref())
    }

    /// Whether the type chooses its own text with `public string ToString()`.
    pub(super) fn own_to_string(&self, t: &Ty) -> bool {
        self.method_sig(t, "ToString").is_some_and(|m| {
            !m.is_static && m.params.is_empty() && m.ret == Ty::Str && m.generics.is_empty()
        }) && self
            .method_decl(t, "ToString")
            .is_some_and(|(item, f)| item.public && f.body.is_some() && !f.is_async)
    }

    /// Whether `x.ToString()` is the type's own in generic code: a `public` one, or one that an
    /// interface of the type's asks for.
    pub(super) fn says_its_text(&self, t: &Ty) -> bool {
        self.own_to_string(t)
            || self.def_of(t).is_some_and(|d| {
                d.implements
                    .iter()
                    .any(|i| matches!(i, Ty::Named(..)) && self.method_sig(i, "ToString").is_some())
            })
    }

    /// The written parameters of a record's or class's constructor, for defaults and names.
    fn ctor_params(&self, t: &Ty) -> &'a [Param] {
        let Ty::Named(n, _) = t else { return &[] };
        let Some(ast) = self.type_asts.get(n) else {
            return &[];
        };
        if let Some(ps) = ast.record_params {
            return ps;
        }
        ast.members.ctor.unwrap_or(&[])
    }

    fn case_params(&self, t: &Ty, case: &str) -> &'a [Param] {
        let Ty::Named(n, _) = t else { return &[] };
        let Some(ast) = self.type_asts.get(n) else {
            return &[];
        };
        let cases: &'a [EnumCase] = ast.cases;
        // The checker's list of them is this one: a case declared twice is never built.
        self.def_of(t)
            .and_then(|d| cases.get(d.case_at(case)?))
            .and_then(|c| c.params.as_deref())
            .unwrap_or(&[])
    }

    // ---------------------------------------------------------------------------- members

    /// Whether a member is one copy of code that is written once: generic code for one set
    /// of types, or an interface's default method for one type.
    fn is_copy(&self, id: u32) -> bool {
        let of = |t: &Ty| matches!(t, Ty::Named(_, args) if !args.is_empty());
        match &self.members[id as usize] {
            Member::Fn(_, targs) => !targs.is_empty(),
            Member::Method(t, name, targs) => {
                !targs.is_empty() || of(t) || self.own_decl(t, name).is_none()
            }
            Member::Prop(t, _) | Member::Ctor(t) => of(t),
            Member::Default(..) => true,
            Member::ProducerBody(_) => true,
            _ => false,
        }
    }

    /// Where a member is written, for an error about it.
    fn written_at(&self, id: u32) -> Span {
        match &self.members[id as usize] {
            Member::Fn(i, _) => self.fns[*i].decl.name.span,
            Member::Method(t, name, _) | Member::Default(_, t, name) => self
                .own_decl(t, name)
                .map(|(_, d)| d.name.span)
                .unwrap_or_default(),
            _ => Span::default(),
        }
    }

    pub(super) fn member_body(&mut self, id: u32) {
        let copy = self.is_copy(id);
        if copy && self.copied > MAX_COPIED {
            let at = self.written_at(id);
            self.unsupported(
                "a program that comes to this much code (generic code is copied for each set of types it is used with, and there are many)",
                2,
                at,
            );
            return;
        }
        let body = match self.members[id as usize].clone() {
            Member::Method(t, name, targs) => self.method_body(&t, &name, &targs, None),
            Member::Default(t, iface, name) => self.method_body(&t, &name, &[], Some(iface)),
            Member::Fn(i, targs) => self.fn_body(i, &targs),
            Member::Thunk(t, iface, name) => self.thunk_body(&t, &iface, &name),
            Member::IfaceCall(iface, name) => self.iface_call_body(&iface, &name),
            Member::TaskAll(t, f, each) => self.task_all_body(&t, f.as_ref(), each),
            Member::TaskRace(t) => self.task_race_body(&t),
            Member::StreamOp(op, t, with) => self.stream_op_body(op, &t, &with),
            Member::ProducerBody(of) => match *of {
                Member::Fn(i, targs) => self.producer_fn_body(i, &targs),
                Member::Method(t, name, targs) => self.producer_method_body(&t, &name, &targs),
                _ => None,
            },
            Member::Prop(t, name) => self.prop_body(&t, &name, None),
            Member::PropFrom(t, iface, name) => self.prop_body(&t, &name, Some(iface)),
            Member::Ctor(t) => self.ctor_body(&t),
            Member::Eq(t) => self.eq_body(&t),
            Member::Order(t) => self.order_body(&t),
            Member::Str(t) => self.str_body(&t),
            Member::ToJs(t) => self.plain_out_body(&t, false),
            Member::FromJs(t) => self.plain_in_body(&t, false),
            Member::ToStored(t) => self.plain_out_body(&t, true),
            Member::FromStored(t) => self.plain_in_body(&t, true),
            Member::Lent(t) => self.lent_body(&t),
            Member::HostStream(key, item) => self.host_stream_body(&key, &item),
            Member::Exported(i) => self.exported_body(i),
            Member::List(t, f) => self.list_fn_body(&t, f),
            Member::Split => self.split_body(),
            Member::Runes => self.runes_body(),
            // Generated where the lambda is written, while its surroundings are known.
            Member::Lambda(_) => None,
            // Generated where a task is first started from it.
            Member::TaskStart(_) => None,
            Member::TaskRun => self.task_run_body(),
            Member::FnValue(i) => self.fn_value_body(i),
            Member::FnValuePlain(i) => self.fn_value_plain_body(i),
            Member::ListHof(t, name, x) => self.list_hof_body(&t, &name, &x),
            Member::Hash(t) => self.hash_body(&t),
            Member::Sip(kind) => self.sip_body(kind),
            Member::Test(i) => self.test_body(i),
            Member::Buf(f, t) => self.buf_fn_body(f, &t),
            Member::Map(t, f) => self.map_fn_body(&t, f),
            Member::Deque(t, f) => self.deque_fn_body(&t, f),
        };
        if let Some(b) = body {
            if copy {
                self.copied += b.code.len();
            }
            self.bodies.insert(FuncKey::Member(id), b);
        }
    }

    fn method_body(&mut self, t: &Ty, name: &str, targs: &[Ty], from: Option<Ty>) -> Option<Body> {
        self.method_body_as(t, name, targs, from, false)
    }

    /// An `async Stream<T>` method's body, which its stream's producer runs (decision 0060).
    fn producer_method_body(&mut self, t: &Ty, name: &str, targs: &[Ty]) -> Option<Body> {
        self.method_body_as(t, name, targs, None, true)
    }

    /// A method's code; for an `async Stream<T>` method, its maker, or with `body` its body.
    fn method_body_as(
        &mut self,
        t: &Ty,
        name: &str,
        targs: &[Ty],
        from: Option<Ty>,
        body: bool,
    ) -> Option<Body> {
        // The interface whose default body this is, if the type doesn't declare the method.
        let from = from.or_else(|| self.default_from(t, name));
        let home = from.as_ref().unwrap_or(t);
        let there = self.said_from(t, name).0;
        let (item, decl) = self.own_decl(home, there)?;
        let sig = match self.syms.ext(home) {
            Some(added) => added.method(there)?.clone(),
            None => self.def_of(home)?.method(there)?.clone(),
        };
        // What every generic parameter in the body stands for: the method's own, the
        // type's, and for a default body the interface's.
        let mut subst: Vec<(String, Ty)> = sig
            .generics
            .iter()
            .cloned()
            .zip(targs.iter().cloned())
            .collect();
        subst.extend(self.subst_of(t));
        if let Some(iface) = &from {
            subst.extend(self.subst_of(iface));
        }
        let params: Vec<Ty> = sig.params.iter().map(|p| p.ty.subst(&subst)).collect();
        let mut ret = sig.ret.subst(&subst);
        let maker = self.member_key(Member::Method(t.clone(), name.to_string(), targs.to_vec()));
        // A producer is one declared `async Stream<T>`; an `async T` given a stream for `T`
        // is a task like any other (milestone 5's review).
        let produces = producer_item(decl, &sig.ret).and_then(|_| producer_item(decl, &ret));
        if body && produces.is_some() {
            ret = Ty::Void;
        }
        let mut g = FnGen::new(self, ret.clone(), false);
        g.producer_of(maker, produces, body);
        g.owner = Some(t.clone());
        g.subst = subst;
        g.bounds = sig.bounds.clone();
        g.home = from.clone();
        let mut first = Vec::new();
        if !item.is_static {
            first.push(g.param_vt(t, decl.name.span).ok()?);
            g.this = Some(0);
        }
        let s = g.function(decl, &params, &ret, first).ok()?;
        Some(g.finish(s, format!("{t}.{}", Apart::shown(there))))
    }

    /// An `async Stream<T>` function's body, which its stream's producer runs.
    fn producer_fn_body(&mut self, i: usize, targs: &[Ty]) -> Option<Body> {
        self.fn_body_as(i, targs, true)
    }

    /// One copy of a generic top-level function, for one set of types.
    fn fn_body(&mut self, i: usize, targs: &[Ty]) -> Option<Body> {
        self.fn_body_as(i, targs, false)
    }

    /// A copy of a function; for an `async Stream<T>` one, its maker, or with `body` its
    /// body.
    pub(super) fn fn_body_as(&mut self, i: usize, targs: &[Ty], body: bool) -> Option<Body> {
        let f = &self.fns[i];
        let decl = f.decl;
        let subst: Vec<(String, Ty)> = decl
            .generics
            .iter()
            .map(|g| g.name.name.clone())
            .zip(targs.iter().cloned())
            .collect();
        let params: Vec<Ty> = f.params.iter().map(|p| p.subst(&subst)).collect();
        let mut ret = f.ret.subst(&subst);
        let list: Vec<String> = targs.iter().map(|t| t.to_string()).collect();
        let name = match targs.is_empty() {
            true => crate::project::short(&decl.name.name).to_string(),
            false => format!(
                "{}<{}>",
                crate::project::short(&decl.name.name),
                list.join(", ")
            ),
        };
        let maker = match targs.is_empty() {
            true => FuncKey::User(i),
            false => self.member_key(Member::Fn(i, targs.to_vec())),
        };
        // A producer is one declared `async Stream<T>`; an `async T` given a stream for `T`
        // is a task like any other (milestone 5's review).
        let declared = self.fns[i].ret.clone();
        let produces = producer_item(decl, &declared).and_then(|_| producer_item(decl, &ret));
        if body && produces.is_some() {
            ret = Ty::Void;
        }
        let mut g = FnGen::new(self, ret.clone(), false);
        g.producer_of(maker, produces, body);
        g.subst = subst;
        let sig = g.m.syms.funcs.get(&decl.name.name);
        g.bounds = sig.map(|s| s.bounds.clone()).unwrap_or_default();
        let s = g.function(decl, &params, &ret, Vec::new()).ok()?;
        Some(g.finish(s, name))
    }

    /// The struct and function types of an interface used as a value (decision 0004): the
    /// value is the object, as `eqref`, and a vtable with a function reference per method.
    pub(super) fn iface_type(&mut self, t: &Ty) -> Result<Rc<Iface>, Ty> {
        if let Some(i) = self.ifaces.get(t) {
            return Ok(i.clone());
        }
        let def = self.def_of(t).ok_or_else(|| t.clone())?;
        let reserve = |m: &mut Self, key: GcKey, func: Option<Sig>| {
            let idx = m.gc.len() as u32;
            m.gc.push(GcDef {
                fields: Vec::new(),
                is_final: true,
                supertype: None,
                func,
                array: false,
            });
            m.gc_ids.insert(key, Ok(idx));
            idx
        };
        let field = |vt: ValType| FieldType {
            element_type: StorageType::Val(vt),
            mutable: false,
        };
        let value = reserve(self, GcKey::Iface(t.clone()), None);
        let vtable = reserve(self, GcKey::VTable(t.clone()), None);
        self.gc[value as usize].fields = vec![field(EQREF), field(ref_to(vtable))];
        let mut info = Iface {
            value,
            vtable,
            str_sig: 0,
            methods: Vec::new(),
        };
        // Known before the methods are worked out, so one can take or return the interface.
        self.ifaces.insert(t.clone(), Rc::new(info.clone()));
        info.str_sig = reserve(
            self,
            GcKey::Sig(t.clone(), STR_ENTRY.into()),
            Some((vec![EQREF], vec![ValType::EXTERNREF])),
        );
        let mut fields = vec![field(ref_to(info.str_sig))];
        for m in &def.methods {
            // An `async` method's entry is a plain call: the task is started around it.
            if m.is_static || !m.generics.is_empty() {
                continue;
            }
            // A method whose types can't be compiled yet is left out; calling it says so.
            let mut params = vec![EQREF];
            let mut ok = true;
            for p in &m.params {
                match self.valtype_of(&p.ty) {
                    Ok(Some(vt)) => params.push(vt),
                    _ => ok = false,
                }
            }
            let Ok(ret) = self.valtype_of(&m.ret) else {
                continue;
            };
            if !ok {
                continue;
            }
            let sig = reserve(
                self,
                GcKey::Sig(t.clone(), m.name.clone()),
                Some((params, ret.into_iter().collect())),
            );
            info.methods.push(IfaceMethod {
                name: m.name.clone(),
                field: fields.len() as u32,
                sig,
                params: m.params.iter().map(|p| p.ty.clone()).collect(),
                ret: m.ret.clone(),
            });
            fields.push(field(ref_to(sig)));
        }
        // A property is a method with no parameters, under a name no method can have.
        for (name, pty) in &def.properties {
            let Ok(ret) = self.valtype_of(pty) else {
                continue;
            };
            let sig = reserve(
                self,
                GcKey::Sig(t.clone(), format!("{GETTER}{name}")),
                Some((vec![EQREF], ret.into_iter().collect())),
            );
            info.methods.push(IfaceMethod {
                name: format!("{GETTER}{name}"),
                field: fields.len() as u32,
                sig,
                params: Vec::new(),
                ret: pty.clone(),
            });
            fields.push(field(ref_to(sig)));
        }
        self.gc[vtable as usize].fields = fields;
        let info = Rc::new(info);
        self.ifaces.insert(t.clone(), info.clone());
        Ok(info)
    }

    /// A vtable entry for `t` as the interface `iface`.
    /// `Member::IfaceCall`: calls the method `name` of the interface value it's given,
    /// through the value's table.
    fn iface_call_body(&mut self, iface: &Ty, name: &str) -> Option<Body> {
        let info = self.iface_type(iface).ok()?;
        let m = info.methods.iter().find(|m| m.name == name)?.clone();
        let mut params = vec![ref_to(info.value)];
        for p in &m.params {
            params.push(self.valtype_of(p).ok()??);
        }
        let results: Vec<ValType> = self.valtype_of(&m.ret).ok()?.into_iter().collect();
        let mut g = FnGen::new(self, m.ret.clone(), false);
        g.nparams = params.len() as u32;
        g.emit(I::LocalGet(0));
        g.emit(I::StructGet {
            struct_type_index: info.value,
            field_index: 0,
        });
        for k in 1..params.len() {
            g.emit(I::LocalGet(k as u32));
        }
        g.emit(I::LocalGet(0));
        g.emit(I::StructGet {
            struct_type_index: info.value,
            field_index: 1,
        });
        g.emit(I::StructGet {
            struct_type_index: info.vtable,
            field_index: m.field,
        });
        g.emit(I::CallRef(m.sig));
        g.emit(I::End);
        Some(g.finish((params, results), format!("cairn.call.{iface}.{name}")))
    }

    fn thunk_body(&mut self, t: &Ty, iface: &Ty, name: &str) -> Option<Body> {
        let info = self.iface_type(iface).ok()?;
        let cs = self.gc_type(t).ok()?;
        let span = Span::new(0, 0);
        if name == STR_ENTRY {
            let mut g = FnGen::new(self, Ty::Str, false);
            g.nparams = 1;
            g.emit(I::LocalGet(0));
            g.emit(I::RefCastNullable(HeapType::Concrete(cs)));
            g.stringify(t, span).ok()?;
            g.emit(I::End);
            let mut body = g.finish(
                (vec![EQREF], vec![ValType::EXTERNREF]),
                format!("cairn.as.{iface}.{t}.str"),
            );
            body.type_index = Some(info.str_sig);
            return Some(body);
        }
        let m = info.methods.iter().find(|m| m.name == name)?.clone();
        let mut g = FnGen::new(self, m.ret.clone(), false);
        g.nparams = 1 + m.params.len() as u32;
        g.emit(I::LocalGet(0));
        g.emit(I::RefCastNullable(HeapType::Concrete(cs)));
        for i in 0..m.params.len() {
            g.emit(I::LocalGet(1 + i as u32));
        }
        // A property: the type's own, or the default the interface gives it.
        if let Some(prop) = name.strip_prefix(GETTER) {
            // The object's own: a stored field, or a property it declares. Otherwise this
            // interface's default (another interface may have one of the same name).
            let (goes, by) = g.m.implementing(t, iface, prop);
            let hidden = match by {
                Some(at) => g.m.hidden(t, prop, at),
                None => g.m.def_of(t).is_some_and(|d| d.own.contains(prop)),
            };
            if let Some((field, _)) = g.m.field_of(t, prop).filter(|_| !hidden) {
                g.field_get(t, field);
            } else {
                let key = match g.m.property_in(t, &goes) {
                    Some(_) => Member::Prop(t.clone(), goes),
                    None => Member::PropFrom(t.clone(), iface.clone(), prop.to_string()),
                };
                let key = g.m.member_key(key);
                g.call(key);
            }
            g.emit(I::End);
            let mut body = g.finish(
                (Vec::new(), Vec::new()),
                format!("cairn.as.{iface}.{t}.{prop}"),
            );
            body.type_index = Some(m.sig);
            return Some(body);
        }
        // The type's own method, or else this interface's default body (another interface
        // of the type may have a default with the same name).
        let (goes, _) = g.m.implementing(t, iface, name);
        let own =
            g.m.def_of(t)?
                .methods
                .iter()
                .find(|x| x.name == goes)
                .cloned();
        let (key, ret) = match own {
            Some(sig) => (Member::Method(t.clone(), goes, Vec::new()), sig.ret),
            None => (
                Member::Default(t.clone(), iface.clone(), name.to_string()),
                m.ret.clone(),
            ),
        };
        let key = g.m.member_key(key);
        g.call(key);
        // `A Make()` implementing `Display Make()`: the result becomes an interface value.
        if ret != m.ret && g.m.is_interface(&m.ret) {
            g.as_interface(&ret, &m.ret, span).ok()?;
        }
        g.emit(I::End);
        let mut body = g.finish(
            (Vec::new(), Vec::new()),
            format!("cairn.as.{iface}.{t}.{name}"),
        );
        body.type_index = Some(m.sig);
        Some(body)
    }

    /// A property's code for the type `t`. `from` is the interface whose default body to
    /// use; without it, the type's own property or else the first default it inherits.
    fn prop_body(&mut self, t: &Ty, name: &str, from: Option<Ty>) -> Option<Body> {
        let from = from.or_else(|| self.property_default_from(t, name));
        let home = from.as_ref().unwrap_or(t);
        let there = self.said_from(t, name).0;
        let (item, decl) = self.property_in(home, there)?;
        let (_, ty) = match self.syms.ext(home) {
            Some(added) => added.property(there)?.clone(),
            None => self.def_of(home)?.property(there)?.clone(),
        };
        // A default body is written in the interface's terms: `T` is what this type gave it.
        let mut subst = self.subst_of(t);
        if let Some(iface) = &from {
            subst.extend(self.subst_of(iface));
        }
        let mut g = FnGen::new(self, ty.clone(), false);
        g.subst = subst;
        g.home = from.clone();
        if item.is_static {
            g.m.unsupported("static properties", 2, decl.name.span);
            return None;
        }
        g.owner = Some(t.clone());
        let this = g.param_vt(t, decl.name.span).ok()?;
        g.this = Some(0);
        g.nparams = 1;
        let results = g.valtype(&ty, decl.ty.span).ok()?.into_iter().collect();
        // A property's getter is a function the program wrote: entering it is a step, or a
        // recursion through getters would cost nothing (review of 20 December 2026).
        if !crate::check::std_ns::is_std(decl.name.span) {
            g.count_step();
        }
        g.expr_as(&decl.body, &ty).ok()?;
        g.emit(I::End);
        let shown = format!("{t}.{}", Apart::shown(there));
        Some(g.finish((vec![this], results), shown))
    }

    fn ctor_body(&mut self, t: &Ty) -> Option<Body> {
        let def = self.def_of(t)?;
        // `JsError(name, message)`: a record the language declares, with no syntax of its
        // own to build from (decision 0069).
        if matches!(t, Ty::Named(n, _) if self.is_js_error(n)) {
            let mut g = FnGen::new(self, Ty::Void, false);
            let vt = g.param_vt(t, def.span).ok()?;
            let s = g.m.struct_index(t);
            g.nparams = 2;
            g.emit(I::LocalGet(0));
            g.emit(I::LocalGet(1));
            g.emit(I::StructNew(s));
            g.code.push(I::End);
            return Some(g.finish(
                (vec![ValType::EXTERNREF, ValType::EXTERNREF], vec![vt]),
                "JsError".into(),
            ));
        }
        let params: Vec<Ty> = def.ctor.iter().flatten().map(|p| p.ty.clone()).collect();
        let written = self.ctor_params(t);
        let members = match t {
            Ty::Named(n, _) => self.type_asts.get(n)?.members.items.clone(),
            _ => return None,
        };
        let subst = self.subst_of(t);
        let mut g = FnGen::new(self, Ty::Void, false);
        g.subst = subst;
        g.owner = Some(t.clone());
        let vt = g.param_vt(t, def.span).ok()?;
        let s = g.m.struct_index(t);
        let mut param_types = Vec::new();
        for (p, pt) in written.iter().zip(&params) {
            let span = p.ty.as_ref().map_or(p.span, |t| t.span);
            param_types.push(g.param_vt(pt, span).ok()?);
        }
        g.nparams = param_types.len() as u32;
        if def.kind == DefKind::Record {
            if def.fields.len() != params.len() {
                g.m.unsupported("fields declared inside a record", 2, def.span);
                return None;
            }
            for i in 0..params.len() {
                g.emit(I::LocalGet(i as u32));
            }
            g.emit(I::StructNew(s));
        } else {
            // A class: every field starts at its default, then field initialisers run in
            // order, then the constructor's body.
            let this = g.new_local(vt);
            g.this = Some(this);
            g.returns_this = true;
            g.emit(I::StructNewDefault(s));
            g.emit(I::LocalSet(this));
            for m in &members {
                let ItemKind::Field(fd) = &m.kind else {
                    continue;
                };
                let Some(init) = &fd.init else { continue };
                let (field, fty) = g.m.field_of(t, &fd.name.name)?;
                g.emit(I::LocalGet(this));
                g.expr_as(init, &fty).ok()?;
                g.emit(I::StructSet {
                    struct_type_index: s,
                    field_index: field,
                });
            }
            let ctor = members.iter().find_map(|m| match &m.kind {
                ItemKind::Constructor(c) => Some(c),
                _ => None,
            });
            if let Some(ctor) = ctor {
                for (i, (p, pt)) in ctor.params.iter().zip(&params).enumerate() {
                    g.bind(&p.name.name, i as u32, pt.clone());
                }
                // A constructor the program wrote is a function too (review of 20 December 2026).
                if !crate::check::std_ns::is_std(ctor.body.span) {
                    g.count_step();
                }
                g.block(&ctor.body, &Ty::Void).ok()?;
                // A constructor's `Log.With` lasts until it returns, as a function's does.
                g.close_with();
            }
            g.emit(I::LocalGet(this));
        }
        g.emit(I::End);
        Some(g.finish((param_types, vec![vt]), format!("{t}")))
    }

    /// `(a, b) -> bool`: equal by value (decision 0015).
    fn eq_body(&mut self, t: &Ty) -> Option<Body> {
        if matches!(t, Ty::List(_)) {
            return self.list_eq_body(t);
        }
        if matches!(t, Ty::Map(..) | Ty::Set(_)) {
            return self.map_eq_body(t);
        }
        if matches!(t, Ty::Buffer(_)) {
            return self.buffer_eq_body(t);
        }
        let mut g = FnGen::new(self, Ty::Bool, false);
        let vt = g.vt(t)?;
        g.nparams = 2;
        let span = Span::new(0, 0);
        match t {
            Ty::Tuple(ts) => {
                let s = g.m.struct_index(t);
                for (i, ft) in ts.iter().enumerate() {
                    g.fields_equal(0, 1, s, i as u32, ft).ok()?;
                }
                g.emit(I::I32Const(1));
            }
            Ty::Named(..) if g.m.is_host(t) => {
                g.emit(I::LocalGet(0));
                g.emit(I::LocalGet(1));
                g.import(Import::JsSame);
            }
            Ty::Named(..) | Ty::Option(_) | Ty::Result(..) => {
                let def = g.m.def_of(t)?;
                match def.kind {
                    DefKind::Class => {
                        g.emit(I::LocalGet(0));
                        g.emit(I::LocalGet(1));
                        g.emit(I::RefEq);
                    }
                    DefKind::Record => {
                        let s = g.m.struct_index(t);
                        for (i, f) in def.fields.iter().enumerate() {
                            g.fields_equal(0, 1, s, i as u32, &f.ty).ok()?;
                        }
                        g.emit(I::I32Const(1));
                    }
                    DefKind::Enum => {
                        let base = g.m.struct_index(t);
                        let tag = g.new_local(ValType::I32);
                        g.emit(I::LocalGet(0));
                        g.emit(I::StructGet {
                            struct_type_index: base,
                            field_index: 0,
                        });
                        g.emit(I::LocalTee(tag));
                        g.emit(I::LocalGet(1));
                        g.emit(I::StructGet {
                            struct_type_index: base,
                            field_index: 0,
                        });
                        g.emit(I::I32Ne);
                        g.return_false_if();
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
                            let a = g.cast_local(0, cs);
                            let b = g.cast_local(1, cs);
                            for (i, f) in fields.iter().enumerate() {
                                g.fields_equal(a, b, cs, i as u32 + 1, &f.ty).ok()?;
                            }
                            g.emit(I::End);
                        }
                        g.emit(I::I32Const(1));
                    }
                    DefKind::Interface => {
                        g.m.unsupported("interface values", 2, span);
                        return None;
                    }
                }
            }
            _ => return None,
        }
        g.emit(I::End);
        Some(g.finish((vec![vt, vt], vec![ValType::I32]), format!("cairn.eq.{t}")))
    }

    /// `(a, b) -> int`: the order of two tuples, records or enums, field by field in the
    /// order they are declared, and for an enum by case first (decision 0050).
    fn order_body(&mut self, t: &Ty) -> Option<Body> {
        let mut g = FnGen::new(self, Ty::Int, false);
        let vt = g.vt(t)?;
        g.nparams = 2;
        match t {
            Ty::Tuple(ts) => {
                let s = g.m.struct_index(t);
                for (i, ft) in ts.iter().enumerate() {
                    g.fields_order(0, 1, s, i as u32, ft).ok()?;
                }
            }
            Ty::Named(..) | Ty::Option(_) | Ty::Result(..) => {
                let def = g.m.def_of(t)?;
                match def.kind {
                    DefKind::Record => {
                        let s = g.m.struct_index(t);
                        for (i, f) in def.fields.iter().enumerate() {
                            g.fields_order(0, 1, s, i as u32, &f.ty).ok()?;
                        }
                    }
                    DefKind::Enum => {
                        let base = g.m.struct_index(t);
                        let (ta, tb) = (g.new_local(ValType::I32), g.new_local(ValType::I32));
                        for (obj, tag) in [(0, ta), (1, tb)] {
                            g.emit(I::LocalGet(obj));
                            g.emit(I::StructGet {
                                struct_type_index: base,
                                field_index: 0,
                            });
                            g.emit(I::LocalSet(tag));
                        }
                        // Different cases: the one declared first comes first.
                        g.emit(I::LocalGet(ta));
                        g.emit(I::LocalGet(tb));
                        g.emit(I::I32Ne);
                        g.emit(I::If(BlockType::Empty));
                        g.emit(I::LocalGet(ta));
                        g.emit(I::LocalGet(tb));
                        g.emit(I::I32GtS);
                        g.emit(I::LocalGet(ta));
                        g.emit(I::LocalGet(tb));
                        g.emit(I::I32LtS);
                        g.emit(I::I32Sub);
                        g.emit(I::Return);
                        g.emit(I::End);
                        for (k, case) in def.cases.iter().enumerate() {
                            let Some(fields) = &case.fields else { continue };
                            if fields.is_empty() {
                                continue;
                            }
                            let cs = g.case_struct(t, k, def.span).ok()?;
                            g.emit(I::LocalGet(ta));
                            g.emit(I::I32Const(k as i32));
                            g.emit(I::I32Eq);
                            g.emit(I::If(BlockType::Empty));
                            let a = g.cast_local(0, cs);
                            let b = g.cast_local(1, cs);
                            for (i, f) in fields.iter().enumerate() {
                                g.fields_order(a, b, cs, i as u32 + 1, &f.ty).ok()?;
                            }
                            g.emit(I::End);
                        }
                    }
                    // The checker lets only types that sort through (decision 0050).
                    DefKind::Class | DefKind::Interface => return None,
                }
            }
            _ => return None,
        }
        g.emit(I::I32Const(0));
        g.emit(I::End);
        Some(g.finish(
            (vec![vt, vt], vec![ValType::I32]),
            format!("cairn.order.{t}"),
        ))
    }

    /// `(value) -> string`: the code that would make the value (decision 0015).
    fn str_body(&mut self, t: &Ty) -> Option<Body> {
        if matches!(t, Ty::List(_)) {
            return self.list_str_body(t);
        }
        if matches!(t, Ty::Map(..) | Ty::Set(_)) {
            return self.map_str_body(t);
        }
        if matches!(t, Ty::Deque(_)) {
            return self.deque_str_body(t);
        }
        if matches!(t, Ty::Buffer(_)) {
            return self.buffer_str_body(t);
        }
        let mut g = FnGen::new(self, Ty::Str, false);
        let vt = g.vt(t)?;
        g.nparams = 1;
        match t {
            Ty::Tuple(ts) => {
                let s = g.m.struct_index(t);
                g.string_const("(");
                let fields: Vec<(Option<&str>, Ty)> =
                    ts.iter().map(|t| (None, t.clone())).collect();
                g.fields_text(0, s, 0, &fields).ok()?;
                g.append(")");
            }
            Ty::Named(..) | Ty::Option(_) | Ty::Result(..) => {
                let def = g.m.def_of(t)?;
                let n = &def.name;
                match def.kind {
                    // A type prints under the name it is written with, not its full one.
                    DefKind::Class | DefKind::Interface => g.string_const(printed(n)),
                    DefKind::Record => {
                        let s = g.m.struct_index(t);
                        g.string_const(&format!("{}(", printed(n)));
                        let fields: Vec<(Option<&str>, Ty)> = def
                            .fields
                            .iter()
                            .map(|f| (Some(f.name.as_str()), f.ty.clone()))
                            .collect();
                        g.fields_text(0, s, 0, &fields).ok()?;
                        g.append(")");
                    }
                    DefKind::Enum => {
                        let base = g.m.struct_index(t);
                        let tag = g.new_local(ValType::I32);
                        g.emit(I::LocalGet(0));
                        g.emit(I::StructGet {
                            struct_type_index: base,
                            field_index: 0,
                        });
                        g.emit(I::LocalSet(tag));
                        g.emit(I::Block(BlockType::Result(ValType::EXTERNREF)));
                        for (k, case) in def.cases.iter().enumerate() {
                            g.emit(I::LocalGet(tag));
                            g.emit(I::I32Const(k as i32));
                            g.emit(I::I32Eq);
                            g.emit(I::If(BlockType::Empty));
                            match &case.fields {
                                None => g.string_const(&case.name),
                                // `Ok(())`: the one value of `void`.
                                Some(fields)
                                    if fields.is_empty() && !matches!(t, Ty::Named(..)) =>
                                {
                                    g.string_const(&format!("{}(())", case.name))
                                }
                                Some(fields) => {
                                    let cs = g.case_struct(t, k, def.span).ok()?;
                                    let c = g.cast_local(0, cs);
                                    g.string_const(&format!("{}(", case.name));
                                    let fields: Vec<(Option<&str>, Ty)> = fields
                                        .iter()
                                        .map(|f| {
                                            // `Some(9)`: built-in cases' data has no name.
                                            let name =
                                                Some(f.name.as_str()).filter(|n| !n.is_empty());
                                            (name, f.ty.clone())
                                        })
                                        .collect();
                                    g.fields_text(c, cs, 1, &fields).ok()?;
                                    g.append(")");
                                }
                            }
                            g.emit(I::Br(1));
                            g.emit(I::End);
                        }
                        g.emit(I::Unreachable);
                        g.emit(I::End);
                    }
                }
            }
            _ => return None,
        }
        g.emit(I::End);
        Some(g.finish(
            (vec![vt], vec![ValType::EXTERNREF]),
            format!("cairn.str.{t}"),
        ))
    }
}

// ------------------------------------------------------------------------------ expressions

impl FnGen<'_, '_> {
    /// The Wasm type of a parameter; `void` parameters are reported.
    pub(super) fn param_vt(&mut self, t: &Ty, span: Span) -> R<ValType> {
        match self.valtype(t, span)? {
            Some(vt) => Ok(vt),
            None => self.unsupported("a `void` parameter", 2, span),
        }
    }

    /// The struct type of case `k` of enum `t`, or an error at the field that stops it.
    pub(super) fn case_struct(&mut self, t: &Ty, k: usize, span: Span) -> R<u32> {
        match self.m.case_type(t, k) {
            Ok(cs) => Ok(cs),
            Err(inner) => {
                let (what, phase) = type_feature(&inner);
                let span = self
                    .m
                    .case_blame
                    .get(&(t.clone(), k))
                    .copied()
                    .unwrap_or(span);
                self.unsupported(&what, phase, span)
            }
        }
    }

    /// A property of the type whose method this is, used by its name alone.
    /// With what the property goes by.
    pub(super) fn own_property(&self, name: &str) -> Option<(Ty, String, Ty)> {
        self.this?;
        if self.not_the_interfaces(name) {
            return None;
        }
        let owner = self.owner.as_ref()?;
        let (name, _) = self.goes(None, owner, name, Span::at(self.at));
        let ty = self.m.property_of(owner, &name)?;
        Some((owner.clone(), name, ty))
    }

    /// What the member `name` of `t`, written at `at` after `base` or on its own, goes by, and
    /// whether it is in the place of a field or a case of that name.
    ///
    /// Code that knows a value only as one of an interface's (`where T : IShow`, a default's
    /// `this`) means what the interface does by a name, whatever else the type has by it from
    /// another package (decision 0145).
    pub(super) fn goes(&self, base: Option<&Expr>, t: &Ty, name: &str, at: Span) -> (String, bool) {
        if let Some(iface) = self.known_as(base, t, name, at) {
            let there = self.m.member_name(&iface, name, at).into_owned();
            let (goes, by) = self.m.implementing(t, &iface, &there);
            return (goes, by.is_some_and(|by| self.m.hidden(t, name, by)));
        }
        let goes = self.m.member_name(t, name, at).into_owned();
        (goes, self.m.hidden(t, name, at))
    }

    /// The interface by which code knows `base`, a `t`, if it knows no more, for a member
    /// `name` of it. Only asked where there are packages.
    fn known_as(&self, base: Option<&Expr>, t: &Ty, name: &str, at: Span) -> Option<Ty> {
        self.m.names.filter(|n| n.has_packages())?;
        if self.m.is_interface(t) {
            return None;
        }
        let this = base.is_none_or(|b| matches!(b.kind, ExprKind::This));
        if this && self.owner.as_ref() == Some(t) {
            return self.home.clone();
        }
        let Ty::Param(p) = self.m.types.at(base?.span) else {
            return None;
        };
        let bounds = self.bounds.iter().filter(|(q, _)| *q == p);
        let mut bounds = bounds
            .flat_map(|(_, all)| all)
            .map(|b| b.subst(&self.subst));
        bounds.find(|i| {
            let there = self.m.member_name(i, name, at);
            self.m.property_of(i, &there).is_some() || self.m.method_sig(i, &there).is_some()
        })
    }

    /// Whether `name`, written after a value of `t`, is what an `extend` block of the
    /// program's gave that type, one the language has. Where the type has one by that name
    /// itself, the checker says which was meant (`Types::is_own`).
    pub(super) fn added(&self, t: &Ty, name: &Ident) -> bool {
        let goes = self.m.member_name(t, &name.name, name.span);
        let gives = |d: &TypeDef| {
            d.property(&goes).is_some()
                || (d.methods.iter()).any(|m| m.name == *goes && !m.is_static)
        };
        self.m.syms.ext(t).is_some_and(gives)
            && (!stdlib::has_member(t, &name.name) || self.m.types.is_own(name.span))
    }

    pub(super) fn field_get(&mut self, owner: &Ty, field: u32) {
        let s = self.m.struct_index(owner);
        self.emit(I::StructGet {
            struct_type_index: s,
            field_index: field,
        });
    }

    fn depth(&self, label: usize) -> u32 {
        (self.labels.len() - 1 - label) as u32
    }

    /// `base.name` when it's a field, a property or a case without data. `None` when it's
    /// none of those.
    pub(super) fn member_value(&mut self, base: &Expr, name: &Ident, span: Span) -> R<Option<Ty>> {
        let bt = self.ty(base);
        if let Ty::TypeName(tn) = &bt {
            let bare = |tn: &String| Ty::Named(tn.clone(), Vec::new());
            let Some(def) = self.m.syms.types.get(tn) else {
                return Ok(None);
            };
            let theirs = !self.m.hidden(&bare(tn), &name.name, name.span);
            let Some(k) = def.case_at(&name.name).filter(|_| theirs) else {
                let goes = self.m.member_name(&bare(tn), &name.name, name.span);
                if def.method(&goes).is_some() {
                    return self.unsupported("a method used as a value", 2, span);
                }
                return Ok(None);
            };
            if def.cases[k].fields.is_some() {
                return self.unsupported("functions used as values", 2, span);
            }
            // The expression's own type says which copy of a generic enum this is.
            let owner = match self.ty_at(span) {
                t @ Ty::Named(..) => t,
                _ => Ty::Named(tn.clone(), Vec::new()),
            };
            return self.case_value(&owner, k, None, span).map(Some);
        }
        let field = self.m.field_of(&bt, &name.name);
        let (goes, hidden) = self.goes(Some(base), &bt, &name.name, name.span);
        if let Some((field, ty)) = field.filter(|_| !hidden) {
            if self.expr_as(base, &bt)? == Ty::Never {
                return Ok(Some(Ty::Never));
            }
            self.field_get(&bt, field);
            return Ok(Some(ty));
        }
        // Not the program's where the language's was meant.
        if self.m.syms.ext(&bt).is_some() && !self.added(&bt, name) {
            return Ok(None);
        }
        let name = &Ident {
            name: goes,
            span: name.span,
        };
        if let Some(ty) = self.m.property_of(&bt, &name.name) {
            if self.expr_as(base, &bt)? == Ty::Never {
                return Ok(Some(Ty::Never));
            }
            // Through an interface value: the object's own property, from its vtable.
            if self.m.is_interface(&bt) {
                let info = self.m.iface_type(&bt).map_err(|_| ())?;
                let getter = format!("{GETTER}{}", name.name);
                let Some(m) = info.methods.iter().find(|m| m.name == getter).cloned() else {
                    return self.unsupported("this property through an interface value", 2, span);
                };
                let v = self.new_local(ref_to(info.value));
                self.emit(I::LocalTee(v));
                self.emit(I::StructGet {
                    struct_type_index: info.value,
                    field_index: 0,
                });
                self.emit(I::LocalGet(v));
                self.emit(I::StructGet {
                    struct_type_index: info.value,
                    field_index: 1,
                });
                self.emit(I::StructGet {
                    struct_type_index: info.vtable,
                    field_index: m.field,
                });
                self.emit(I::CallRef(m.sig));
                return Ok(Some(ty));
            }
            let key = self.m.member_key(Member::Prop(bt, name.name.clone()));
            self.call(key);
            return Ok(Some(ty));
        }
        // `order.Total`, `3.Twice`, `int.Zero` with no call: a method, wanted as a function.
        let added = match &base.kind {
            ExprKind::Name(b) if self.lookup(&b.name).is_none() => {
                self.m.syms.ext_named(&b.name).is_some_and(|(t, d)| {
                    let goes = self.m.member_name(t, &name.name, name.span);
                    d.method(&goes).is_some()
                })
            }
            _ => false,
        };
        if added || self.m.method_sig(&bt, &name.name).is_some() {
            return self.unsupported("a method used as a value", 2, span);
        }
        Ok(None)
    }

    /// Calls a method of `owner`. For an instance method, the object is already on the stack.
    /// `call` is the call expression's span, where the checker recorded the types of the
    /// method's own generic parameters.
    pub(super) fn method_call(
        &mut self,
        owner: &Ty,
        name: &str,
        args: &[Arg],
        span: Span,
        call: Span,
    ) -> R<Ty> {
        let Some(sig) = self.m.method_sig(owner, name) else {
            return Err(());
        };
        let Some((_, decl)) = self.m.method_decl(owner, name) else {
            return Err(());
        };
        self.valtype(owner, span)?;
        // An `async Stream<T>` method makes its stream when called: a plain call.
        let waits = waits(decl, &sig.ret);
        if self.m.is_interface(owner) {
            // Awaited where it is called, a plain call through the table; otherwise the call
            // through the table is started as a task.
            if waits && !self.awaited_here(call) {
                return self.interface_task(owner, name, decl, args, span);
            }
            let made = self.interface_call(owner, name, decl, args, span)?;
            if waits {
                self.unwind_check();
            }
            return Ok(made);
        }
        // Awaited where it is called, a plain call; otherwise it starts a task.
        let task = waits && !self.awaited_here(call);
        // A member of an `extern class` has no body: its call is its binding (decision 0085).
        if decl.body.is_none() && !self.m.is_host(owner) {
            return self.unsupported("methods without a body", 2, span);
        }
        let targs = self.type_args(&sig.generics, call, span)?;
        let subst: Vec<(String, Ty)> = sig.generics.iter().cloned().zip(targs.clone()).collect();
        let params: Vec<Ty> = sig.params.iter().map(|p| p.ty.subst(&subst)).collect();
        let given = self.with_defaults(owner, name, &decl.params, args);
        if !self.call_args(&given, &params, args)? {
            return Ok(Ty::Never);
        }
        let key = self
            .m
            .member_key(Member::Method(owner.clone(), name.to_string(), targs));
        let ret = sig.ret.subst(&subst);
        if task {
            let mut stack = Vec::new();
            if !sig.is_static {
                stack.extend(self.vt(owner));
            }
            stack.extend(params.iter().filter_map(|p| self.vt(p)));
            return self.start_task(key, &stack, &ret, span);
        }
        self.call(key);
        if waits {
            self.unwind_check();
        }
        Ok(ret)
    }

    /// A method's parameters as a call of it fills them in. One that is left out and has no
    /// default here has its interface's: the checker read that where the method is called on
    /// a `T` that is only known to be a `Shop` (`where T : Shop`).
    fn with_defaults<'p>(
        &self,
        owner: &Ty,
        name: &str,
        params: &'p [Param],
        args: &[Arg],
    ) -> Cow<'p, [Param]> {
        let unnamed = args.iter().filter(|a| a.name.is_none()).count();
        let left_out = |k: usize, p: &Param| {
            k >= unnamed
                && p.default.is_none()
                && !args
                    .iter()
                    .any(|a| a.name.as_ref().is_some_and(|n| n.name == p.name.name))
        };
        let mut out = Cow::Borrowed(params);
        for (k, _) in params.iter().enumerate().filter(|(k, p)| left_out(*k, p)) {
            if let Some(given) = self.m.interface_default(owner, name, k) {
                out.to_mut()[k].default = Some(given.clone());
            }
        }
        out
    }

    /// The types a generic function's or method's parameters stand for at the call at
    /// `call`, as the checker worked them out, in terms of this copy's own types.
    pub(super) fn type_args(&mut self, generics: &[String], call: Span, span: Span) -> R<Vec<Ty>> {
        if generics.is_empty() {
            return Ok(Vec::new());
        }
        let recorded = self.m.types.call_args(call).cloned().unwrap_or_default();
        let targs: Vec<Ty> = recorded.into_iter().map(|t| self.concrete(t)).collect();
        if self.m.members.len() > MAX_COPIES {
            return self.unsupported(
                "a program that needs this many copies of its generic code (a generic function may be calling itself with a different type each time)",
                2,
                span,
            );
        }
        // Depth alone misses `F<(T, T)>`: one level deeper each time, and twice the size.
        if targs.iter().any(ever_larger) {
            return self.unsupported(
                "a generic call that needs ever larger types (it calls itself with a bigger type each time)",
                2,
                span,
            );
        }
        if targs.len() != generics.len() || !targs.iter().all(is_concrete) {
            return self.unsupported(
                "a generic call whose type arguments can't be worked out from its arguments",
                2,
                span,
            );
        }
        for t in &targs {
            self.valtype(t, span)?;
        }
        Ok(targs)
    }

    /// An `async` method called through an interface value (already on the stack), not
    /// awaited there: the value and the arguments start `Member::IfaceCall` as a task.
    fn interface_task(
        &mut self,
        iface: &Ty,
        name: &str,
        decl: &FnDecl,
        args: &[Arg],
        span: Span,
    ) -> R<Ty> {
        let Ok(info) = self.m.iface_type(iface) else {
            return Err(());
        };
        let Some(m) = info.methods.iter().find(|m| m.name == name).cloned() else {
            return self.unsupported(
                "calling this method through an interface value (it's generic, or uses types that don't compile yet)",
                2,
                span,
            );
        };
        if !self.call_args(&decl.params, &m.params, args)? {
            return Ok(Ty::Never);
        }
        let mut stack = vec![ref_to(info.value)];
        stack.extend(m.params.iter().filter_map(|p| self.vt(p)));
        let key = self
            .m
            .member_key(Member::IfaceCall(iface.clone(), name.to_string()));
        self.start_task(key, &stack, &m.ret, span)
    }

    /// A method called through an interface value (already on the stack): the object goes
    /// first, then the arguments, and the function comes from the value's vtable.
    fn interface_call(
        &mut self,
        iface: &Ty,
        name: &str,
        decl: &FnDecl,
        args: &[Arg],
        span: Span,
    ) -> R<Ty> {
        let Ok(info) = self.m.iface_type(iface) else {
            return Err(());
        };
        let Some(m) = info.methods.iter().find(|m| m.name == name).cloned() else {
            return self.unsupported(
                "calling this method through an interface value (it's static or generic, or uses types that don't compile yet)",
                2,
                span,
            );
        };
        let v = self.new_local(ref_to(info.value));
        self.emit(I::LocalSet(v));
        self.emit(I::LocalGet(v));
        self.emit(I::StructGet {
            struct_type_index: info.value,
            field_index: 0,
        });
        if !self.call_args(&decl.params, &m.params, args)? {
            return Ok(Ty::Never);
        }
        self.emit(I::LocalGet(v));
        self.emit(I::StructGet {
            struct_type_index: info.value,
            field_index: 1,
        });
        self.emit(I::StructGet {
            struct_type_index: info.vtable,
            field_index: m.field,
        });
        self.emit(I::CallRef(m.sig));
        Ok(m.ret)
    }

    /// Turns the object on the stack, of type `have`, into a value of the interface
    /// `iface`: the object and a vtable of `have`'s methods.
    pub(super) fn as_interface(&mut self, have: &Ty, iface: &Ty, span: Span) -> R {
        let implements = self
            .m
            .def_of(have)
            .is_some_and(|d| d.kind != DefKind::Interface && d.implements.contains(iface));
        if !implements {
            return self.unsupported(&format!("using a `{have}` as a `{iface}` here"), 2, span);
        }
        let info = match self.m.iface_type(iface) {
            Ok(info) => info,
            Err(inner) => {
                let (what, phase) = type_feature(&inner);
                return self.unsupported(&what, phase, span);
            }
        };
        let names = std::iter::once(STR_ENTRY.to_string())
            .chain(info.methods.iter().map(|m| m.name.clone()));
        for name in names {
            let key = self
                .m
                .member_key(Member::Thunk(have.clone(), iface.clone(), name));
            let id = self.m.func(key);
            self.emit(I::RefFunc(id));
        }
        self.emit(I::StructNew(info.vtable));
        self.emit(I::StructNew(info.value));
        Ok(())
    }

    /// The text of the interface value on the stack: its object's text.
    pub(super) fn interface_text(&mut self, iface: &Ty) -> R {
        let Ok(info) = self.m.iface_type(iface) else {
            return Err(());
        };
        let v = self.new_local(ref_to(info.value));
        self.emit(I::LocalSet(v));
        for field in [0, 1] {
            self.emit(I::LocalGet(v));
            self.emit(I::StructGet {
                struct_type_index: info.value,
                field_index: field,
            });
        }
        self.emit(I::StructGet {
            struct_type_index: info.vtable,
            field_index: 0,
        });
        self.emit(I::CallRef(info.str_sig));
        Ok(())
    }

    /// `Point(1, 2)`, `Counter()`.
    pub(super) fn construct(&mut self, t: &Ty, args: &[Arg], span: Span) -> R<Ty> {
        self.valtype(t, span)?;
        let Some(def) = self.m.def_of(t) else {
            return Err(());
        };
        let params: Vec<Ty> = def.ctor.iter().flatten().map(|p| p.ty.clone()).collect();
        let written = self.m.ctor_params(t);
        if !self.call_args(written, &params, args)? {
            return Ok(Ty::Never);
        }
        let key = self.m.member_key(Member::Ctor(t.clone()));
        self.call(key);
        Ok(t.clone())
    }

    /// `Shape.Circle(1.0)` (with `args`) or `Shape.Empty`.
    pub(super) fn case_value(
        &mut self,
        t: &Ty,
        k: usize,
        args: Option<&[Arg]>,
        span: Span,
    ) -> R<Ty> {
        self.valtype(t, span)?;
        let Some(def) = self.m.def_of(t) else {
            return Err(());
        };
        let case = &def.cases[k];
        match &case.fields {
            None => {
                let base = self.m.struct_index(t);
                self.emit(I::I32Const(k as i32));
                self.emit(I::StructNew(base));
            }
            Some(fields) => {
                let cs = self.case_struct(t, k, span)?;
                let params: Vec<Ty> = fields.iter().map(|f| f.ty.clone()).collect();
                let written = self.m.case_params(t, &case.name);
                let args = args.unwrap_or_default();
                if params.is_empty() {
                    // `Ok(())`: the `()` is run, and there's nothing to store.
                    for a in args {
                        if self.expr_as(&a.value, &Ty::Void)? == Ty::Never {
                            return Ok(Ty::Never);
                        }
                    }
                }
                self.emit(I::I32Const(k as i32));
                if !params.is_empty() && !self.call_args(written, &params, args)? {
                    return Ok(Ty::Never);
                }
                self.emit(I::StructNew(cs));
            }
        }
        Ok(t.clone())
    }

    /// For the `Option` on the stack: leaves whether it is `None`, or for `!=`, whether it isn't.
    pub(super) fn is_absent(&mut self, op: crate::syntax::ast::BinOp, t: &Ty) {
        let base = self.m.struct_index(t);
        self.emit(I::StructGet {
            struct_type_index: base,
            field_index: 0,
        });
        // The cases are numbered as they are declared: `Some`, then `None`.
        if op == crate::syntax::ast::BinOp::Ne {
            self.emit(I::I32Eqz);
        }
    }

    /// For the `Option` or `Result` in local `v`: leaves `true` if it's `Some` or `Ok`.
    pub(super) fn has_value(&mut self, t: &Ty, v: u32) {
        let base = self.m.struct_index(t);
        self.emit(I::LocalGet(v));
        self.emit(I::StructGet {
            struct_type_index: base,
            field_index: 0,
        });
        self.emit(I::I32Eqz);
    }

    /// Leaves what case `k` of the `Option` or `Result` in local `v` holds, and returns its
    /// type (`void` if it holds nothing). The caller has checked that `v` is that case.
    pub(super) fn held(&mut self, t: &Ty, v: u32, k: usize, span: Span) -> R<Ty> {
        let Some(def) = self.m.def_of(t) else {
            return Err(());
        };
        let Some(field) = def.cases[k].fields.iter().flatten().next() else {
            return Ok(Ty::Void);
        };
        let cs = self.case_struct(t, k, span)?;
        self.emit(I::LocalGet(v));
        self.emit(I::RefCastNullable(HeapType::Concrete(cs)));
        self.emit(I::StructGet {
            struct_type_index: cs,
            field_index: 1,
        });
        Ok(field.ty.clone())
    }

    /// With a value on the stack: wraps it as case `k` of the `Option` or `Result` type `t`.
    /// A `void` has left nothing there, and its case holds nothing (`Ok(())`).
    pub(super) fn wrap_case(&mut self, t: &Ty, k: usize, inner: &Ty, span: Span) -> R {
        if *inner == Ty::Void {
            let cs = self.case_struct(t, k, span)?;
            self.emit(I::I32Const(k as i32));
            self.emit(I::StructNew(cs));
            return Ok(());
        }
        let vt = self.vt(inner).ok_or(())?;
        let tmp = self.new_local(vt);
        self.emit(I::LocalSet(tmp));
        let cs = self.case_struct(t, k, span)?;
        self.emit(I::I32Const(k as i32));
        self.emit(I::LocalGet(tmp));
        self.emit(I::StructNew(cs));
        Ok(())
    }

    /// `x.Map(f)`, `x.AndThen(f)` and `x.OrElse(f)` on an `Option` or a `Result`
    /// (decision 0041's list): `f` runs only on the case it is for.
    pub(super) fn option_method(
        &mut self,
        base: &Expr,
        t: &Ty,
        name: &str,
        args: &[Arg],
        span: Span,
    ) -> R<Ty> {
        let ret = self.ty_at(span);
        let [arg] = args else { return Err(()) };
        let fty = self.ty(&arg.value);
        // The function is handed what the case holds, and a function takes no `void`.
        let holds_nothing = match t {
            Ty::Result(_, e) if matches!(name, "OrElse" | "MapErr") => **e == Ty::Void,
            Ty::Option(v) | Ty::Result(v, _) => **v == Ty::Void,
            _ => true,
        };
        if !is_concrete(&ret) || !is_concrete(&fty) || holds_nothing {
            return self.unsupported(&format!("`{name}` on this (here `{t}`)"), 2, span);
        }
        let Some(vt) = self.valtype(t, base.span)? else {
            return Err(());
        };
        let Some(rvt) = self.valtype(&ret, span)? else {
            return Err(());
        };
        let Some(fvt) = self.valtype(&fty, arg.value.span)? else {
            return Err(());
        };
        let closure = self.m.closure_type(&fty).map_err(|_| ())?;
        if self.expr_as(base, t)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let v = self.new_local(vt);
        self.emit(I::LocalSet(v));
        if self.expr_as(&arg.value, &fty)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let f = self.new_local(fvt);
        self.emit(I::LocalSet(f));
        let is_option = matches!(t, Ty::Option(_));
        let (u, f_err) = match &ret {
            Ty::Option(u) => ((**u).clone(), Ty::Void),
            Ty::Result(u, e) => ((**u).clone(), (**e).clone()),
            _ => return Err(()),
        };
        self.has_value(t, v);
        self.emit(I::If(BlockType::Result(rvt)));
        // `Some` or `Ok`.
        match name {
            "Map" => {
                self.emit(I::LocalGet(f));
                self.held(t, v, 0, span)?;
                self.call_local(closure, f);
                if is_option {
                    self.some(&ret, span)?;
                } else {
                    self.wrap_case(&ret, 0, &u, span)?;
                }
            }
            "AndThen" => {
                self.emit(I::LocalGet(f));
                self.held(t, v, 0, span)?;
                self.call_local(closure, f);
            }
            _ if is_option => self.emit(I::LocalGet(v)),
            _ => {
                let held = self.held(t, v, 0, span)?;
                self.wrap_case(&ret, 0, &held, span)?;
            }
        }
        self.emit(I::Else);
        // `None` or `Err`.
        match name {
            "OrElse" => {
                self.emit(I::LocalGet(f));
                if !is_option {
                    self.held(t, v, 1, span)?;
                }
                self.call_local(closure, f);
            }
            // `MapErr`: the error the function makes, in an `Err` (decision 0066).
            "MapErr" => {
                self.emit(I::LocalGet(f));
                self.held(t, v, 1, span)?;
                self.call_local(closure, f);
                self.wrap_case(&ret, 1, &f_err, span)?;
            }
            _ if is_option => self.none(&ret),
            _ => {
                let held = self.held(t, v, 1, span)?;
                self.wrap_case(&ret, 1, &held, span)?;
            }
        }
        self.emit(I::End);
        Ok(ret)
    }

    /// `opt.Unwrap()`: the value inside, or a panic if there isn't one.
    pub(super) fn unwrap(&mut self, base: &Expr, t: &Ty, span: Span) -> R<Ty> {
        let Some(vt) = self.valtype(t, base.span)? else {
            return Err(());
        };
        if self.expr_as(base, t)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let v = self.new_local(vt);
        self.emit(I::LocalSet(v));
        self.has_value(t, v);
        self.emit(I::I32Eqz);
        self.emit(I::If(BlockType::Empty));
        self.string_const(match t {
            Ty::Option(_) => "`Unwrap()` on `None`",
            _ => "`Unwrap()` on an `Err`",
        });
        self.import(Import::Panic);
        self.emit(I::Unreachable);
        self.emit(I::End);
        self.held(t, v, 0, span)
    }

    /// `a ?? b`: what `a` holds, or `b` (worked out only then) if `a` is `None`.
    pub(super) fn coalesce(&mut self, lhs: &Expr, rhs: &Expr, span: Span) -> R<Ty> {
        let mut t = self.ty(lhs);
        // `None ?? 1`: the fallback says what the Option would hold.
        if matches!(t, Ty::Option(_)) && !is_concrete(&t) {
            t = Ty::Option(Box::new(self.ty(rhs)));
        }
        let Ty::Option(inner) = &t else {
            return self.unsupported("`??` on this", 2, span);
        };
        let Some(vt) = self.valtype(&t, lhs.span)? else {
            return Err(());
        };
        if self.expr_as(lhs, &t)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let v = self.new_local(vt);
        self.emit(I::LocalSet(v));
        let bt = self.block_type(inner, span)?;
        self.has_value(&t, v);
        self.emit(I::If(bt));
        self.labels.push(Label::Plain);
        self.held(&t, v, 0, span)?;
        self.emit(I::Else);
        self.expr_as(rhs, inner)?;
        self.labels.pop();
        self.emit(I::End);
        Ok((**inner).clone())
    }

    /// `x?`: what `x` holds, or else the function returns `None` (or the `Err`) now.
    pub(super) fn try_(&mut self, inner: &Expr, span: Span) -> R<Ty> {
        let t = self.ty(inner);
        let ret = self.ret.clone();
        // In the entry file's statements there is no function to return from: an `Err` or
        // a `None` ends the program, saying what it was (decision 0094).
        if self.is_main
            && !matches!(ret, Ty::Option(_) | Ty::Result(..))
            && matches!(t, Ty::Option(_) | Ty::Result(..))
        {
            let Some(vt) = self.valtype(&t, inner.span)? else {
                return Err(());
            };
            if self.expr_as(inner, &t)? == Ty::Never {
                return Ok(Ty::Never);
            }
            let v = self.new_local(vt);
            self.emit(I::LocalSet(v));
            self.has_value(&t, v);
            self.emit(I::I32Eqz);
            self.emit(I::If(BlockType::Empty));
            // Only what it ends on is shown: `None`, or the error inside `Err(...)`, so a
            // value the other side holds needn't be one that can be shown (review of 21
            // December 2026).
            match &t {
                Ty::Result(_, failed) => {
                    self.string_const("a `?` ended the program: Err(");
                    let failed = (**failed).clone();
                    if self.held(&t, v, 1, span)? != Ty::Void {
                        self.stringify_inside(&failed)?;
                        self.import(Import::Concat);
                    }
                    self.string_const(")");
                    self.import(Import::Concat);
                }
                _ => self.string_const("a `?` ended the program: None"),
            }
            self.import(Import::Ended);
            self.emit(I::Unreachable);
            self.emit(I::End);
            return self.held(&t, v, 0, span);
        }
        // One error type turned into another by the function's own `From` (chapter 2).
        let convert = match (&t, &ret) {
            (Ty::Result(_, e), Ty::Result(_, f)) if e != f => self.m.error_from(e, f, span),
            _ => None,
        };
        let ok = match (&t, &ret) {
            (Ty::Option(_), Ty::Option(_)) => true,
            (Ty::Result(_, e), Ty::Result(_, f)) => e == f || convert.is_some(),
            _ => false,
        };
        if !ok {
            // A value of the standard library's that a later phase compiles is the gap
            // then, and not the `?` on it.
            self.valtype(&t, inner.span)?;
            self.valtype(&ret, span)?;
            let what = match (&t, &ret) {
                (Ty::Result(..), Ty::Result(..)) => "`?` that converts the error to another type",
                _ => "`?` here",
            };
            return self.unsupported(what, 2, span);
        }
        let Some(vt) = self.valtype(&t, inner.span)? else {
            return Err(());
        };
        self.valtype(&ret, span)?;
        if self.expr_as(inner, &t)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let v = self.new_local(vt);
        self.emit(I::LocalSet(v));
        self.has_value(&t, v);
        self.emit(I::I32Eqz);
        self.emit(I::If(BlockType::Empty));
        // Leave early with the same `None` or `Err`, as the function's own result type.
        if matches!(t, Ty::Option(_)) {
            let base = self.m.struct_index(&ret);
            self.emit(I::I32Const(1));
            self.emit(I::StructNew(base));
        } else {
            let cs = self.case_struct(&ret, 1, span)?;
            self.emit(I::I32Const(1));
            self.held(&t, v, 1, span)?;
            if let Some(from) = convert {
                let key = self.m.member_key(from);
                self.call(key);
            }
            self.emit(I::StructNew(cs));
        }
        self.free_scoped(0);
        // As `return` does: what the call still has running is cancelled, and `Log.With`'s
        // attributes put back (chapter 4, decision 0087).
        self.close_owner();
        self.emit(I::Return);
        self.emit(I::End);
        self.held(&t, v, 0, span)
    }

    /// `x?.Name` and `x?.Method(...)`: `None` if `x` is `None`, else `Some` of the member
    /// of what `x` holds (or the member itself, if it's already an `Option`). `call` holds
    /// the arguments and the call's span for a method.
    pub(super) fn opt_member(
        &mut self,
        base: &Expr,
        name: &Ident,
        call: Option<(&[Arg], Span)>,
        span: Span,
    ) -> R<Ty> {
        let t = self.ty(base);
        let Ty::Option(inner) = &t else {
            return self.unsupported("`?.` on this", 2, span);
        };
        let result = self.ty_at(call.map_or(span, |c| c.1));
        let (Some(vt), Some(ivt)) = (
            self.valtype(&t, base.span)?,
            self.valtype(inner, base.span)?,
        ) else {
            return self.unsupported("`?.` on a value that holds nothing", 2, span);
        };
        // A method that gives nothing back (`log?.Add(x)`) is just run when there's a value.
        let rvt = self.valtype(&result, span)?;
        if self.expr_as(base, &t)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let v = self.new_local(vt);
        self.emit(I::LocalSet(v));
        // The value inside goes in a local the member code can name.
        let x = self.new_local(ivt);
        self.has_value(&t, v);
        self.emit(I::If(match rvt {
            Some(rvt) => BlockType::Result(rvt),
            None => BlockType::Empty,
        }));
        self.labels.push(Label::Plain);
        self.held(&t, v, 0, span)?;
        self.emit(I::LocalSet(x));
        self.hidden += 1;
        let fake = Span::new(
            (u32::MAX - self.hidden * 2) as usize,
            (u32::MAX - self.hidden * 2) as usize,
        );
        let hidden = format!("?.{}", self.hidden);
        self.scopes.push(HashMap::new());
        self.bind(&hidden, x, (**inner).clone());
        self.refined
            .insert((fake.start, fake.end), (**inner).clone());
        let inside = Expr {
            kind: ExprKind::Name(Ident {
                name: hidden,
                span: fake,
            }),
            span: fake,
        };
        let member = Expr {
            kind: ExprKind::Field {
                base: Box::new(inside),
                name: name.clone(),
            },
            span,
        };
        let got = match call {
            Some((args, call_span)) => self.call_expr(&member, args, call_span),
            None => self.expr(&member),
        };
        self.scopes.pop();
        let got = got?;
        if rvt.is_none() {
            self.labels.pop();
            self.emit(I::End);
            return Ok(result);
        }
        // Wrap it in `Some`, unless the member is an `Option` already.
        if got != result {
            let Ty::Option(_) = &result else {
                return self.unsupported("this `?.`", 2, span);
            };
            let cs = self.case_struct(&result, 0, span)?;
            let gvt = self.vt(&got).ok_or(())?;
            let m = self.new_local(gvt);
            self.emit(I::LocalSet(m));
            self.emit(I::I32Const(0));
            self.emit(I::LocalGet(m));
            self.emit(I::StructNew(cs));
        }
        self.emit(I::Else);
        let base_idx = self.m.struct_index(&result);
        self.emit(I::I32Const(1));
        self.emit(I::StructNew(base_idx));
        self.labels.pop();
        self.emit(I::End);
        Ok(result)
    }

    /// `(a, b)` as a value.
    pub(super) fn tuple(&mut self, items: &[Expr], t: &Ty, span: Span) -> R<Ty> {
        let Ty::Tuple(ts) = t else {
            return self.unsupported("this tuple", 2, span);
        };
        self.valtype(t, span)?;
        let s = self.m.struct_index(t);
        for (e, et) in items.iter().zip(ts) {
            if self.expr_as(e, et)? == Ty::Never {
                return Ok(Ty::Never);
            }
        }
        self.emit(I::StructNew(s));
        Ok(t.clone())
    }

    /// `p with { X = 5 }`: a copy with some fields changed. The new values are computed in
    /// the order they're written.
    pub(super) fn with(&mut self, base: &Expr, fields: &[(Ident, Expr)], span: Span) -> R<Ty> {
        let t = self.ty(base);
        // A tool, with what the program gives it (decision 0128).
        if matches!(t, Ty::Func(..)) {
            return match self.function_of(base) {
                Some(i) => self.tool_value(i, fields, span),
                None => Err(()),
            };
        }
        let Some(vt) = self.valtype(&t, base.span)? else {
            return Err(());
        };
        let Some(def) = self.m.def_of(&t).filter(|d| d.kind == DefKind::Record) else {
            return self.unsupported("`with` on this type", 2, span);
        };
        if self.expr_as(base, &t)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let b = self.new_local(vt);
        self.emit(I::LocalSet(b));
        let s = self.m.struct_index(&t);
        let mut changed: HashMap<u32, u32> = HashMap::new();
        for (name, value) in fields {
            let Some((field, fty)) = self.m.field_of(&t, &name.name) else {
                return Err(());
            };
            let Some(fvt) = self.valtype(&fty, value.span)? else {
                return Err(());
            };
            if self.expr_as(value, &fty)? == Ty::Never {
                return Ok(Ty::Never);
            }
            let tmp = self.new_local(fvt);
            self.emit(I::LocalSet(tmp));
            changed.insert(field, tmp);
        }
        for i in 0..def.fields.len() as u32 {
            match changed.get(&i) {
                Some(&tmp) => self.emit(I::LocalGet(tmp)),
                None => {
                    self.emit(I::LocalGet(b));
                    self.emit(I::StructGet {
                        struct_type_index: s,
                        field_index: i,
                    });
                }
            }
        }
        self.emit(I::StructNew(s));
        Ok(t)
    }

    /// `==` on two values of type `t` on the stack, leaving a `bool`.
    pub(super) fn equal(&mut self, t: &Ty, span: Span) -> R {
        match t {
            Ty::Bool | Ty::Byte | Ty::Int => self.emit(I::I32Eq),
            Ty::Long => self.emit(I::I64Eq),
            Ty::Float => self.emit(I::F32Eq),
            Ty::Double => self.emit(I::F64Eq),
            Ty::Str => self.import(Import::Equals),
            Ty::Named(..) if self.m.is_host(t) => self.import(Import::JsSame),
            Ty::Named(..) if self.m.def_of(t).is_some_and(|d| d.kind == DefKind::Class) => {
                self.emit(I::RefEq)
            }
            Ty::Named(..) if self.m.is_interface(t) => {
                return self.unsupported("`==` on interface values", 2, span);
            }
            Ty::Named(..)
            | Ty::Tuple(_)
            | Ty::Option(_)
            | Ty::Result(..)
            | Ty::List(_)
            | Ty::Map(..)
            | Ty::Set(_)
            | Ty::Buffer(_) => {
                self.valtype(t, span)?;
                let key = self.m.member_key(Member::Eq(t.clone()));
                self.call(key);
            }
            _ => return self.unsupported(&format!("comparing `{t}` values"), 2, span),
        }
        Ok(())
    }

    /// In an equality function: return `false` if field `field` of the structs in locals `a`
    /// and `b` differs.
    fn fields_equal(&mut self, a: u32, b: u32, s: u32, field: u32, ft: &Ty) -> R {
        for obj in [a, b] {
            self.emit(I::LocalGet(obj));
            self.emit(I::StructGet {
                struct_type_index: s,
                field_index: field,
            });
        }
        self.equal(ft, Span::new(0, 0))?;
        self.emit(I::I32Eqz);
        self.return_false_if();
        Ok(())
    }

    /// Compares field `field` of the structs in locals `a` and `b`, and returns from the
    /// function with the answer if they differ.
    fn fields_order(&mut self, a: u32, b: u32, s: u32, field: u32, ft: &Ty) -> R {
        for obj in [a, b] {
            self.emit(I::LocalGet(obj));
            self.emit(I::StructGet {
                struct_type_index: s,
                field_index: field,
            });
        }
        self.order(ft)?;
        let c = self.new_local(ValType::I32);
        self.emit(I::LocalTee(c));
        self.emit(I::If(BlockType::Empty));
        self.emit(I::LocalGet(c));
        self.emit(I::Return);
        self.emit(I::End);
        Ok(())
    }

    pub(super) fn return_false_if(&mut self) {
        self.emit(I::If(BlockType::Empty));
        self.emit(I::I32Const(0));
        self.emit(I::Return);
        self.emit(I::End);
    }

    /// Casts the object in local `from` to struct type `s`, into a new local.
    fn cast_local(&mut self, from: u32, s: u32) -> u32 {
        self.emit(I::LocalGet(from));
        self.emit(I::RefCastNullable(HeapType::Concrete(s)));
        let l = self.new_local(ref_to(s));
        self.emit(I::LocalSet(l));
        l
    }

    /// Adds `text` to the string on the stack.
    pub(super) fn append(&mut self, text: &str) {
        self.string_const(text);
        self.import(Import::Concat);
    }

    /// Adds `X: 1, Y: 2` (or `1, 2` without names) to the string on the stack, for the
    /// fields of the struct in local `obj` from position `first` on.
    fn fields_text(&mut self, obj: u32, s: u32, first: u32, fields: &[(Option<&str>, Ty)]) -> R {
        for (i, (name, ft)) in fields.iter().enumerate() {
            let sep = if i > 0 { ", " } else { "" };
            match name {
                Some(n) => self.append(&format!("{sep}{n}: ")),
                None if i > 0 => self.append(sep),
                None => {}
            }
            self.emit(I::LocalGet(obj));
            self.emit(I::StructGet {
                struct_type_index: s,
                field_index: first + i as u32,
            });
            self.stringify_inside(ft)?;
            self.import(Import::Concat);
        }
        Ok(())
    }

    /// The text of a value inside another one: strings are quoted.
    pub(super) fn stringify_inside(&mut self, t: &Ty) -> R {
        match t {
            Ty::Str => {
                self.import(Import::Quote);
                Ok(())
            }
            _ => self.stringify(t, Span::new(0, 0)),
        }
    }

    // ---------------------------------------------------------------------------- patterns

    /// `x is Circle(r)`. The names it binds go to `is_binds`, which decides where they're in
    /// scope.
    pub(super) fn is_expr(&mut self, expr: &Expr, pat: &Pattern) -> R<Ty> {
        let t = self.ty(expr);
        let Some(vt) = self.valtype(&t, expr.span)? else {
            return self.unsupported("matching on a `void` value", 2, expr.span);
        };
        if self.expr_as(expr, &t)? == Ty::Never {
            return Ok(Ty::Never);
        }
        let v = self.new_local(vt);
        self.emit(I::LocalSet(v));
        self.emit(I::Block(BlockType::Result(ValType::I32)));
        self.labels.push(Label::Plain);
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Plain);
        let fail = self.labels.len() - 1;
        let mut binds = Vec::new();
        self.pattern(pat, v, &t, Some(fail), &mut binds)?;
        self.emit(I::I32Const(1));
        self.emit(I::Br(1));
        self.labels.pop();
        self.emit(I::End);
        self.emit(I::I32Const(0));
        self.labels.pop();
        self.emit(I::End);
        self.is_binds.extend(binds);
        Ok(Ty::Bool)
    }

    /// `let (a, b) = pair;`, `let Point(x, y) = p;`: a pattern that can't fail.
    pub(super) fn let_pattern(
        &mut self,
        pat: &Pattern,
        ty: Option<&Type>,
        init: Option<&Expr>,
        top: bool,
    ) -> R<bool> {
        let Some(e) = init else {
            return self.unsupported("a `let` without a value", 2, pat.span);
        };
        // A written type decides what the names are: `let (a, b): (Display, Display) = ...`.
        let t = match ty {
            Some(t) => self.written(t),
            None => self.ty(e),
        };
        let Some(vt) = self.valtype(&t, e.span)? else {
            return self.unsupported("destructuring a `void` value", 2, e.span);
        };
        if self.expr_as(e, &t)? == Ty::Never {
            return Ok(false);
        }
        let v = self.new_local(vt);
        self.emit(I::LocalSet(v));
        let mut binds = Vec::new();
        self.pattern(pat, v, &t, None, &mut binds)?;
        for (name, l, bt) in binds {
            if top {
                let gi = self.top_global(&name);
                let gv = self.m.global(super::GlobalKey::User(gi));
                self.emit(I::LocalGet(l));
                self.emit(I::GlobalSet(gv));
            } else {
                self.declare(&name, l, bt, pat.span)?;
            }
        }
        Ok(true)
    }

    /// `let Some(user) = Find(id) else { return ...; };` (decision 0056): the pattern's tests
    /// leave for the `else`, which the checker proved never finishes.
    pub(super) fn let_else(
        &mut self,
        pat: &Pattern,
        ty: Option<&Type>,
        init: Option<&Expr>,
        otherwise: &Block,
        top: bool,
    ) -> R<bool> {
        let Some(e) = init else {
            return self.unsupported("a `let` without a value", 2, pat.span);
        };
        let t = match ty {
            Some(t) => self.written(t),
            None => self.ty(e),
        };
        // `let b = panic("x") else { ... };`, or `todo()` with nothing to say its type:
        // the value never arrives, so neither the pattern nor the `else` is reached, and
        // nothing after the `let` runs.
        if (t == Ty::Never || t.is_vague()) && self.expr(e)? == Ty::Never {
            return Ok(false);
        }
        let Some(vt) = self.valtype(&t, e.span)? else {
            return self.unsupported("destructuring a `void` value", 2, e.span);
        };
        if self.expr_as(e, &t)? == Ty::Never {
            return Ok(false);
        }
        let v = self.new_local(vt);
        self.emit(I::LocalSet(v));
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Plain);
        self.emit(I::Block(BlockType::Empty));
        self.labels.push(Label::Plain);
        let fail = self.labels.len() - 1;
        let mut binds = Vec::new();
        self.pattern(pat, v, &t, Some(fail), &mut binds)?;
        self.emit(I::Br(1));
        self.labels.pop();
        self.emit(I::End);
        self.block(otherwise, &Ty::Void)?;
        self.emit(I::Unreachable);
        self.labels.pop();
        self.emit(I::End);
        for (name, l, bt) in binds {
            if top {
                let gi = self.top_global(&name);
                let gv = self.m.global(super::GlobalKey::User(gi));
                self.emit(I::LocalGet(l));
                self.emit(I::GlobalSet(gv));
            } else {
                self.declare(&name, l, bt, pat.span)?;
            }
        }
        Ok(true)
    }

    /// `match`: each arm is a block that its pattern's tests and its guard leave early when
    /// they fail, falling through to the next arm.
    pub(super) fn match_expr(
        &mut self,
        scrutinee: &Expr,
        arms: &[MatchArm],
        t: &Ty,
        span: Span,
    ) -> R<Ty> {
        // `match (a, b)` matches each part on its own, without making a tuple.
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
            // `pair => ...` after `match (a, b)` binds the whole tuple, so it's made here.
            let mut whole = None;
            let pats: Vec<&Pattern> = match (&arm.pat.kind, tuple) {
                (PatternKind::Tuple(ps), true) if ps.len() == cols.len() => ps.iter().collect(),
                (PatternKind::Wild, true) => Vec::new(),
                (PatternKind::Name(id), true) => {
                    whole = Some(id.name.clone());
                    Vec::new()
                }
                (_, false) => vec![&arm.pat],
                _ => return self.unsupported("this pattern", 2, arm.pat.span),
            };
            self.emit(I::Block(BlockType::Empty));
            self.labels.push(Label::Plain);
            let next = self.labels.len() - 1;
            self.scopes.push(HashMap::new());
            let r = (|| -> R<bool> {
                let mut binds = Vec::new();
                let mut tests = 0;
                for (p, (col, ct)) in pats.iter().zip(&cols) {
                    tests += self.pattern(p, *col, ct, Some(next), &mut binds)?;
                }
                self.bind_all(binds);
                if let Some(name) = &whole {
                    let tt = Ty::Tuple(cols.iter().map(|(_, t)| t.clone()).collect());
                    let Some(vt) = self.valtype(&tt, arm.pat.span)? else {
                        return Err(());
                    };
                    let s = self.m.struct_index(&tt);
                    for (col, _) in &cols {
                        self.emit(I::LocalGet(*col));
                    }
                    self.emit(I::StructNew(s));
                    let l = self.new_local(vt);
                    self.emit(I::LocalSet(l));
                    self.bind(name, l, tt);
                }
                if let Some(g) = &arm.guard {
                    let mark = self.is_binds.len();
                    self.expr_as(g, &Ty::Bool)?;
                    let bound = self.is_binds.split_off(mark);
                    self.bind_all(bound);
                    self.emit(I::I32Eqz);
                    let d = self.depth(next);
                    self.emit(I::BrIf(d));
                }
                if self.expr_as(&arm.body, t)? != Ty::Never {
                    let d = self.depth(done);
                    self.emit(I::Br(d));
                }
                Ok(tests > 0 || arm.guard.is_some())
            })();
            self.scopes.pop();
            let can_fail = r?;
            self.labels.pop();
            self.emit(I::End);
            if !can_fail {
                break; // later arms can't be reached
            }
        }
        // The checker proved the arms cover every value.
        self.emit(I::Unreachable);
        self.labels.pop();
        self.emit(I::End);
        Ok(t.clone())
    }

    /// Tests the value in local `v` against `p`, branching to the label `fail` (an index into
    /// `labels`) when it doesn't match, and collects the names it binds. Returns how many
    /// tests it made; with no `fail` label the pattern must not need any.
    pub(super) fn pattern(
        &mut self,
        p: &Pattern,
        v: u32,
        t: &Ty,
        fail: Option<usize>,
        binds: &mut Vec<(String, u32, Ty)>,
    ) -> R<usize> {
        match &p.kind {
            PatternKind::Wild => Ok(0),
            PatternKind::Name(id) => {
                if let Some(k) = self.unit_case(t, &id.name) {
                    return self.tag_test(v, t, k, fail, p.span);
                }
                binds.push((id.name.clone(), v, t.clone()));
                Ok(0)
            }
            PatternKind::Lit(lit) => {
                let Some(fail) = fail else {
                    return self.unsupported("a pattern that can fail here", 2, p.span);
                };
                self.emit(I::LocalGet(v));
                self.lit_pattern(lit, t, p.span)?;
                self.emit(I::I32Eqz);
                let d = self.depth(fail);
                self.emit(I::BrIf(d));
                Ok(1)
            }
            PatternKind::Tuple(ps) => {
                let Ty::Tuple(ts) = t else {
                    return self.unsupported("this pattern", 2, p.span);
                };
                let s = self.m.struct_index(t);
                self.sub_patterns(ps, ts, v, s, 0, fail, binds)
            }
            PatternKind::Case { path, args } => {
                let case = &path.segments.last().expect("a path has a segment").name;
                let Some(def) = self.m.def_of(t) else {
                    let (what, phase) = type_feature(t);
                    return self.unsupported(&what, phase, p.span);
                };
                let args = args.as_deref().unwrap_or_default();
                match def.kind {
                    DefKind::Enum => {
                        let Some(k) = def.case_at(case) else {
                            return Err(());
                        };
                        let mut tests = self.tag_test(v, t, k, fail, p.span)?;
                        let fields: Vec<Ty> = def.cases[k]
                            .fields
                            .iter()
                            .flatten()
                            .map(|f| f.ty.clone())
                            .collect();
                        if args.iter().any(|a| !matches!(a.kind, PatternKind::Wild)) {
                            let cs = self.case_struct(t, k, p.span)?;
                            let c = self.cast_local(v, cs);
                            tests += self.sub_patterns(args, &fields, c, cs, 1, fail, binds)?;
                        }
                        Ok(tests)
                    }
                    DefKind::Record => {
                        let fields: Vec<Ty> = def.fields.iter().map(|f| f.ty.clone()).collect();
                        let s = self.m.struct_index(t);
                        self.sub_patterns(args, &fields, v, s, 0, fail, binds)
                    }
                    _ => self.unsupported("this pattern", 2, p.span),
                }
            }
            // Decision 0056: the count first, then each item, those after `..` counted
            // from the end. `[..]` needs no test.
            PatternKind::List { items, rest } => {
                let (lt, e) = self.list_parts(t, p.span)?;
                let n = items.len() as i32;
                let c = self.new_local(ValType::I32);
                self.count(lt, v);
                self.emit(I::LocalSet(c));
                let mut tests = 0;
                if rest.is_none() || n > 0 {
                    let Some(fail) = fail else {
                        return self.unsupported("a pattern that can fail here", 2, p.span);
                    };
                    self.emit(I::LocalGet(c));
                    self.emit(I::I32Const(n));
                    self.emit(if rest.is_some() { I::I32LtU } else { I::I32Ne });
                    let d = self.depth(fail);
                    self.emit(I::BrIf(d));
                    tests += 1;
                }
                if items.iter().all(|i| matches!(i.kind, PatternKind::Wild)) {
                    return Ok(tests);
                }
                let Some(vt) = self.valtype(&e, p.span)? else {
                    return self.unsupported("matching on a `void` value", 2, p.span);
                };
                for (i, item) in items.iter().enumerate() {
                    if matches!(item.kind, PatternKind::Wild) {
                        continue;
                    }
                    self.arr(lt, v);
                    match rest {
                        // After `..`: this many from the end.
                        Some(at) if i >= *at => {
                            self.emit(I::LocalGet(c));
                            self.emit(I::I32Const(n - i as i32));
                            self.emit(I::I32Sub);
                        }
                        _ => self.emit(I::I32Const(i as i32)),
                    }
                    self.emit(I::ArrayGet(lt.array));
                    let l = self.new_local(vt);
                    self.emit(I::LocalSet(l));
                    tests += self.pattern(item, l, &e, fail, binds)?;
                }
                Ok(tests)
            }
        }
    }

    /// The patterns for the fields of the struct in local `obj`, from field `first` on.
    #[allow(clippy::too_many_arguments)]
    fn sub_patterns(
        &mut self,
        ps: &[Pattern],
        tys: &[Ty],
        obj: u32,
        s: u32,
        first: u32,
        fail: Option<usize>,
        binds: &mut Vec<(String, u32, Ty)>,
    ) -> R<usize> {
        let mut tests = 0;
        for (i, (p, ft)) in ps.iter().zip(tys).enumerate() {
            if matches!(p.kind, PatternKind::Wild) {
                continue;
            }
            let Some(vt) = self.valtype(ft, p.span)? else {
                return self.unsupported("matching on a `void` value", 2, p.span);
            };
            self.emit(I::LocalGet(obj));
            self.emit(I::StructGet {
                struct_type_index: s,
                field_index: first + i as u32,
            });
            let l = self.new_local(vt);
            self.emit(I::LocalSet(l));
            tests += self.pattern(p, l, ft, fail, binds)?;
        }
        Ok(tests)
    }

    /// The position of `name` if it's a case without data of the enum `t`.
    pub(super) fn unit_case(&self, t: &Ty, name: &str) -> Option<usize> {
        let def = self.m.def_of(t).filter(|d| d.kind == DefKind::Enum)?;
        def.case_at(name).filter(|&k| def.cases[k].fields.is_none())
    }

    /// Branches to `fail` unless the enum value in local `v` is case `k`. An enum with one
    /// case needs no test.
    fn tag_test(&mut self, v: u32, t: &Ty, k: usize, fail: Option<usize>, span: Span) -> R<usize> {
        if self.m.def_of(t).is_some_and(|d| d.cases.len() == 1) {
            return Ok(0);
        }
        let Some(fail) = fail else {
            return self.unsupported("a pattern that can fail here", 2, span);
        };
        let base = self.m.struct_index(t);
        self.emit(I::LocalGet(v));
        self.emit(I::StructGet {
            struct_type_index: base,
            field_index: 0,
        });
        self.emit(I::I32Const(k as i32));
        self.emit(I::I32Ne);
        let d = self.depth(fail);
        self.emit(I::BrIf(d));
        Ok(1)
    }
}

/// Whether a call to `decl`, which returns `ret`, can wait: an `async` function, but not an
/// `async Stream<T>` one, whose call only makes its stream (decision 0060).
pub(super) fn waits(decl: &FnDecl, ret: &Ty) -> bool {
    decl.is_async && !matches!(ret, Ty::Stream(_))
}

/// `T`, if `decl` is an `async Stream<T>` function or method with return type `ret`. An
/// `async extern`'s stream has no body to take apart: its binding makes it (decision 0085).
pub(super) fn producer_item(decl: &FnDecl, ret: &Ty) -> Option<Ty> {
    match ret {
        Ty::Stream(t) if decl.is_async && decl.body.is_some() => Some((**t).clone()),
        _ => None,
    }
}

/// What a value of the type `n` is called where it is printed: its short name, and a type of
/// the library's that gave way to the program's own keeps the one it was given.
pub(super) fn printed(n: &str) -> &str {
    let name = crate::project::short(n);
    name.strip_prefix(crate::check::std_ns::UNSAID)
        .unwrap_or(name)
}
