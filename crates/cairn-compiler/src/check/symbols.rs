//! Declarations: what types and functions a file declares, and their signatures.
//! Built before any function body is checked, so declarations can appear in any order.

use super::defaults::WhenLeftOut;
use super::ty::{
    instead_of, Caps, Declared, Ty, Whose, CAPABILITIES, GONE, NEWER, PRIMITIVE_NAMES, STD_TYPES,
};
use crate::diag::{Diagnostic, Edit, Span};
use crate::syntax::ast::{self, ItemKind, TopDecl, TypeKind as AstTypeKind};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct ParamSig {
    pub name: String,
    pub ty: Ty,
    /// What it is when a call leaves it out, if a call may.
    pub default: Option<WhenLeftOut>,
    /// Where the name is written (empty for a parameter with no name of its own).
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct FnSig {
    pub name: String,
    pub generics: Vec<String>,
    pub params: Vec<ParamSig>,
    /// The declared return type. For `async` functions this is the awaited value.
    pub ret: Ty,
    pub is_async: bool,
    pub is_static: bool,
    /// False for interface methods without a default body.
    pub has_body: bool,
    /// `where T : Show`: the interfaces each generic parameter must implement.
    pub bounds: Vec<(String, Vec<Ty>)>,
    /// What its `uses` clause declares (chapter 3): what a call needs of its caller.
    pub uses: Vec<String>,
    pub span: Span,
}

impl FnSig {
    /// What a call returns: a `Task` for async functions.
    pub fn call_ret(&self) -> Ty {
        // An `async Stream<T>` function gives the stream itself (decision 0060).
        if self.is_async && !matches!(self.ret, Ty::Stream(_)) {
            Ty::Task(Box::new(self.ret.clone()))
        } else {
            self.ret.clone()
        }
    }

    /// The function as a value.
    pub fn func_ty(&self) -> Ty {
        Ty::Func(
            self.params.iter().map(|p| p.ty.clone()).collect(),
            Box::new(self.call_ret()),
            Caps::of(self.uses.iter().cloned()),
        )
    }
}

#[derive(Clone, Debug)]
pub struct FieldSig {
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    /// Where the name is written.
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct CaseSig {
    pub name: String,
    /// Where the name is written.
    pub span: Span,
    /// `None` for a case without data.
    pub fields: Option<Vec<ParamSig>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefKind {
    Record,
    Class,
    Enum,
    Interface,
}

#[derive(Clone, Debug)]
pub struct TypeDef {
    pub name: String,
    pub kind: DefKind,
    pub generics: Vec<String>,
    pub fields: Vec<FieldSig>,
    pub cases: Vec<CaseSig>,
    pub methods: Vec<FnSig>,
    pub properties: Vec<(String, Ty)>,
    /// Constructor parameters: a record's parameters, or a class's constructor.
    pub ctor: Option<Vec<ParamSig>>,
    pub implements: Vec<Ty>,
    pub span: Span,
    /// The members written `private`, each with where its name is written: only the file
    /// that is in can use it (decision 0039). A constructor's is under `PRIVATE_CTOR`.
    pub private_members: HashMap<String, Span>,
    /// Written `opaque`: outside the file it is declared in, its fields, its cases and
    /// its constructor don't exist (decision 0040).
    pub opaque: bool,
    /// Where each member is, by its name: ask with `field`, `property`, `method`, `case`.
    pub places: Places,
    /// Of a type of the library's or the language's: the names of members that the program's `extend` blocks
    /// gave it and it had already (decision 0141). The program's are under those names, and
    /// the library's own methods and properties under ones no program can write, where only
    /// its own code looks (`std_ns::theirs`). A field or a case keeps its name, since that is
    /// written in a pattern and on a line of JSON too: ask with `seen_field` and `seen_case`
    /// what `x.Name` is.
    pub own: HashSet<String>,
    /// What it has from others than its own package (decision 0145).
    pub apart: super::packages::Apart,
}

/// The places of a type's members in its lists, made the first time one is asked for. Reading
/// the lists through for each use of a member took time that grew with the square of them.
#[derive(Debug, Default)]
pub struct Places(std::sync::OnceLock<Vec<HashMap<String, usize>>>);

/// A copy may be changed, so it makes its own.
impl Clone for Places {
    fn clone(&self) -> Places {
        Places::default()
    }
}

/// `JsError(string Name, string Message)`: what an `extern` whose result is
/// `Result<T, JsError>` gives when its JavaScript throws, or gives a value of the wrong
/// shape (decision 0069).
pub const JS_ERROR: &str = "JsError";

/// The language's `Secret<T>` (decision 0100), declared in Cairn (`std/secret.crn`).
pub const SECRET: &str = "Secret";

/// `JsValue`: any JavaScript value, held, passed back and turned into a Cairn type with
/// `As<T>()`, and nothing else (decision 0085). To the checker a class with nothing in it
/// that only JavaScript makes; to the code generator the value itself, as a host object is.
pub const JS_VALUE: &str = "JsValue";

pub fn js_value_def() -> TypeDef {
    TypeDef {
        name: JS_VALUE.to_string(),
        kind: DefKind::Class,
        generics: Vec::new(),
        fields: Vec::new(),
        cases: Vec::new(),
        methods: Vec::new(),
        properties: Vec::new(),
        ctor: None,
        implements: Vec::new(),
        span: Span::new(0, 0),
        private_members: HashMap::new(),
        opaque: false,
        places: Places::default(),
        own: HashSet::new(),
        apart: Default::default(),
    }
}

/// `Patch<T>`: `Keep`, `Clear` or `Set(T Value)`, which tells a property left out, `null`
/// and a value apart where values cross (decision 0072). The language declares it, unless
/// the program declares its own; this is its source, which the code generator builds from.
pub const PATCH: &str = "Patch";
pub const PATCH_SOURCE: &str = "enum Patch<T> { Keep, Clear, Set(T Value) }";

pub fn patch_def() -> TypeDef {
    let value = ParamSig {
        name: "Value".to_string(),
        ty: Ty::Param("T".into()),
        default: None,
        span: Span::new(0, 0),
    };
    let case = |name: &str, fields: Option<Vec<ParamSig>>| CaseSig {
        name: name.to_string(),
        span: Span::new(0, 0),
        fields,
    };
    TypeDef {
        name: PATCH.to_string(),
        kind: DefKind::Enum,
        generics: vec!["T".to_string()],
        fields: Vec::new(),
        cases: vec![
            case("Keep", None),
            case("Clear", None),
            case("Set", Some(vec![value])),
        ],
        methods: Vec::new(),
        properties: Vec::new(),
        ctor: None,
        implements: Vec::new(),
        span: Span::new(0, 0),
        private_members: HashMap::new(),
        opaque: false,
        places: Places::default(),
        own: HashSet::new(),
        apart: Default::default(),
    }
}

/// The type of a constant's value, where its literals and the constants declared above it
/// settle it: what the message for a missing type offers to write. `None` when anything in
/// it needs more than that, which the checker finds out later.
fn constant_type(e: &ast::Expr, symbols: &Symbols) -> Option<Ty> {
    use ast::{BinOp, ExprKind, Lit, UnOp};
    // A whole number with no suffix takes the type of what stands beside it.
    let bare = |e: &ast::Expr| crate::project::literal_kind(e) == Some("int");
    match &e.kind {
        ExprKind::Lit(Lit::Str(_)) => Some(Ty::Str),
        ExprKind::Lit(_) => Some(match crate::project::literal_kind(e)? {
            "long" => Ty::Long,
            "int" => Ty::Int,
            "float" => Ty::Float,
            "double" => Ty::Double,
            _ => Ty::Bool,
        }),
        ExprKind::Name(id) => {
            let known = symbols.consts.get(&id.name)?.ty.clone();
            (known != Ty::Unknown).then_some(known)
        }
        ExprKind::Field { base, name } => {
            let math = matches!(&base.kind, ExprKind::Name(id) if id.name == "Math");
            (math && matches!(name.name.as_str(), "PI" | "E")).then_some(Ty::Double)
        }
        ExprKind::Unary { op, expr } => match (op, constant_type(expr, symbols)?) {
            (UnOp::Not, Ty::Bool) => Some(Ty::Bool),
            (UnOp::Neg, t @ (Ty::Int | Ty::Long | Ty::Float | Ty::Double)) => Some(t),
            _ => None,
        },
        ExprKind::Binary { op, lhs, rhs } => {
            let (l, r) = (constant_type(lhs, symbols)?, constant_type(rhs, symbols)?);
            let same = match (&l, &r) {
                (a, b) if a == b => l.clone(),
                (Ty::Int, Ty::Long) if bare(lhs) => Ty::Long,
                (Ty::Long, Ty::Int) if bare(rhs) => Ty::Long,
                _ => return None,
            };
            match op {
                BinOp::Add if same == Ty::Str => Some(Ty::Str),
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                    matches!(same, Ty::Int | Ty::Long | Ty::Float | Ty::Double).then_some(same)
                }
                BinOp::Coalesce => None,
                _ => Some(Ty::Bool),
            }
        }
        _ => None,
    }
}

/// What `JsError` would be as a program's own, for what the code generator reads of a
/// declaration.
pub const JS_ERROR_SOURCE: &str = "record JsError(string Name, string Message) { }";

/// The definition of `JsError`, which the language declares.
pub fn js_error_def() -> TypeDef {
    let field = |name: &str| FieldSig {
        name: name.to_string(),
        ty: Ty::Str,
        mutable: false,
        span: Span::new(0, 0),
    };
    let param = |name: &str| ParamSig {
        name: name.to_string(),
        ty: Ty::Str,
        default: None,
        span: Span::new(0, 0),
    };
    TypeDef {
        name: JS_ERROR.to_string(),
        kind: DefKind::Record,
        generics: Vec::new(),
        fields: vec![field("Name"), field("Message")],
        cases: Vec::new(),
        methods: Vec::new(),
        properties: Vec::new(),
        ctor: Some(vec![param("Name"), param("Message")]),
        implements: Vec::new(),
        span: Span::new(0, 0),
        private_members: HashMap::new(),
        opaque: false,
        places: Places::default(),
        own: HashSet::new(),
        apart: Default::default(),
    }
}

/// The name a `private` constructor is kept under in `TypeDef::private_members`: no member
/// can be called this.
pub const PRIVATE_CTOR: &str = "()";

impl TypeDef {
    pub fn self_ty(&self) -> Ty {
        Ty::Named(
            self.name.clone(),
            self.generics.iter().map(|g| Ty::Param(g.clone())).collect(),
        )
    }

    /// Whether the library declares it, or the language itself (`JsError`, `Patch`).
    pub fn is_the_librarys(&self) -> bool {
        super::std_ns::is_std(self.span) || self.is_the_languages()
    }

    /// Whether the language makes it, with no declaration anywhere to point at.
    pub fn is_the_languages(&self) -> bool {
        self.span.start == self.span.end
    }

    pub fn field(&self, name: &str) -> Option<&FieldSig> {
        self.field_at(name).map(|i| &self.fields[i])
    }

    pub fn field_at(&self, name: &str) -> Option<usize> {
        self.place(0, &self.fields, name, |f| &f.name)
    }

    /// The interfaces whose defaults give it members, to the file whose view this is: not one
    /// that a package made it in a namespace the file doesn't open (decision 0145).
    pub fn seen_interfaces(&self) -> impl Iterator<Item = &Ty> {
        let shut = |i: &Ty| matches!(i, Ty::Named(n, _) if self.apart.unopened.contains(n));
        self.implements.iter().filter(move |i| !shut(i))
    }

    /// The field `x.Name` reads, unless the program gave the type a member of that name.
    pub fn seen_field(&self, name: &str) -> Option<&FieldSig> {
        self.field(name).filter(|_| !self.own.contains(name))
    }

    /// The case `Type.Name` is, unless the program gave the type a member of that name.
    pub fn seen_case(&self, name: &str) -> Option<&CaseSig> {
        self.case(name).filter(|_| !self.own.contains(name))
    }

    pub fn property(&self, name: &str) -> Option<&(String, Ty)> {
        self.place(1, &self.properties, name, |p| &p.0)
            .map(|i| &self.properties[i])
    }

    pub fn method(&self, name: &str) -> Option<&FnSig> {
        self.place(2, &self.methods, name, |m| &m.name)
            .map(|i| &self.methods[i])
    }

    pub fn case(&self, name: &str) -> Option<&CaseSig> {
        self.case_at(name).map(|i| &self.cases[i])
    }

    pub fn case_at(&self, name: &str) -> Option<usize> {
        self.place(3, &self.cases, name, |c| &c.name)
    }

    /// The first of `list` called `name`: `which` of the four it is.
    fn place<T>(
        &self,
        which: usize,
        list: &[T],
        name: &str,
        of: impl Fn(&T) -> &String,
    ) -> Option<usize> {
        // A short list is read faster than it is looked up in.
        if list.len() <= 16 {
            return list.iter().position(|x| of(x) == name);
        }
        fn by_name<'a>(names: impl Iterator<Item = &'a String>) -> HashMap<String, usize> {
            let mut at = HashMap::new();
            for (i, n) in names.enumerate() {
                at.entry(n.clone()).or_insert(i);
            }
            at
        }
        let places = self.places.0.get_or_init(|| {
            vec![
                by_name(self.fields.iter().map(|f| &f.name)),
                by_name(self.properties.iter().map(|p| &p.0)),
                by_name(self.methods.iter().map(|m| &m.name)),
                by_name(self.cases.iter().map(|c| &c.name)),
            ]
        });
        places[which].get(name).copied()
    }
}

/// A constant: a top-level `let` of a project's source file, which the compiler works out
/// (decision 0039). Its value isn't here: `consts::evaluate` works every one out.
#[derive(Clone, Debug)]
pub struct ConstSig {
    /// Its full name.
    pub name: String,
    pub ty: Ty,
    /// Where its name is written.
    pub span: Span,
}

#[derive(Clone, Default)]
pub struct Symbols {
    /// Shared, as each use of a type reads all of it.
    pub types: HashMap<String, std::sync::Arc<TypeDef>>,
    pub funcs: HashMap<String, FnSig>,
    /// The project's constants, by full name. A program of one file has none: its
    /// top-level `let`s are globals.
    pub consts: HashMap<String, ConstSig>,
    /// What `extend` blocks add to types the program didn't declare (`extend int`,
    /// `extend List<string>`): the type, and a definition that holds the added methods
    /// and properties and nothing else. One entry for each type.
    pub std_ext: Vec<(Ty, TypeDef)>,
    /// Where each such block's type is written, and the entry of `std_ext` it added to.
    pub std_ext_at: HashMap<Span, usize>,
    /// Which entry of `std_ext` a type has, and the first whose type is written so.
    pub std_ext_of: HashMap<Ty, usize>,
    pub std_ext_named: HashMap<String, usize>,
    /// What each `extern` binds, by the function's name (decision 0069). The function
    /// itself is in `funcs`, like any other.
    pub externs: HashMap<String, super::externs::Extern>,
    /// Each `extern class`, by name, and the constructor its own `[Js(...)]` names (decision
    /// 0085). Its members are its methods, and what each binds is in `externs`, by
    /// `Class.Member`.
    pub hosts: HashMap<String, super::externs::Host>,
    /// The fields given another name on the wire with `[Name("...")]` (decision 0078), by
    /// `Type.Field`, or `Type.Case.Field` for a field of an enum's case.
    pub wire: HashMap<String, String>,
    /// The capabilities the project declares, `capability Tracker.Search : Tool;`
    /// (decision 0093).
    pub capabilities: Declared,
    /// What each package the program uses may use (decision 0146).
    pub allowances: std::sync::Arc<super::allowed::Allowances>,
}

impl Symbols {
    /// The name a field has in JSON (decision 0078): its `[Name]`, or its own in camelCase.
    /// `owner` is the type, or `Type.Case`.
    pub fn wire_name(&self, owner: &str, field: &str) -> String {
        self.wire
            .get(&format!("{owner}.{field}"))
            .cloned()
            .unwrap_or_else(|| camel(field))
    }

    /// What `extend` blocks add to `t`, a type the program didn't declare.
    pub fn ext(&self, t: &Ty) -> Option<&TypeDef> {
        self.std_ext_of.get(t).map(|&i| &self.std_ext[i].1)
    }

    /// The same, for a type written by its name before a dot: `int.Zero()`.
    pub fn ext_named(&self, name: &str) -> Option<(&Ty, &TypeDef)> {
        let (t, d) = &self.std_ext[*self.std_ext_named.get(name)?];
        Some((t, d))
    }
}

/// `Std.Json.JsonError` written in full: the name it goes by here (`JsonError`). `None` for
/// anything else (decision 0081).
pub(crate) fn std_in_full(written: &str, known: impl Fn(&str) -> bool) -> Option<String> {
    let (path, name) = written.rsplit_once('.')?;
    super::std_ns::in_full(path, name, known)
}

/// Turns type syntax into `Ty`.
pub struct Resolver<'a> {
    pub type_names: &'a HashMap<String, (DefKind, usize)>,
    /// What a name written in each file of a project means (decision 0039).
    pub names: Option<&'a crate::project::Names>,
    /// The capabilities the project declares, which a function type's `uses` may name
    /// (decision 0093).
    pub declared: &'a Declared,
}

/// What a resolver is given where no capability a project declares can matter (the code
/// generator, which sees one type whatever its capabilities).
pub static NO_DECLARED: Declared = Declared(Vec::new(), Vec::new());

impl Resolver<'_> {
    /// `Equatable` or `Hashable`, where that is what `t` names: what a type is by what it is
    /// made of, so a `where` asks for it and nothing else can be said with it. With it comes the
    /// place of any type arguments, which it doesn't take.
    pub fn by_make(
        &self,
        t: &ast::Type,
        generics: &[String],
    ) -> Option<(&'static str, Option<Span>)> {
        let ast::TypeKind::Named { path, args, .. } = &t.kind else {
            return None;
        };
        let written = path.to_string();
        let name = ["Equatable", "Hashable"]
            .into_iter()
            .find(|n| *n == written)?;
        // A program's own of that name is its own.
        let own = self
            .names
            .map_or(written.as_str(), |n| n.full(&written, path.span));
        if self.type_names.contains_key(own) || generics.contains(&written) {
            return None;
        }
        let args = (!args.is_empty()).then_some(Span {
            start: path.span.end,
            end: t.span.end,
        });
        Some((name, args))
    }

    /// The name of an interface that left with `0.2`, where that is what `t` is, and what to
    /// write instead.
    pub fn gone(&self, t: &ast::Type, generics: &[String]) -> Option<(String, &'static str)> {
        let ast::TypeKind::Named { path, .. } = &t.kind else {
            return None;
        };
        let written = path.to_string();
        let instead = left(&written)?;
        let own = self
            .names
            .map_or(written.as_str(), |n| n.full(&written, path.span));
        let known = self.type_names.contains_key(own) || generics.contains(&written);
        (!known).then_some((written, instead))
    }

    /// The interfaces a type says it implements. One that no type can say is reported where the
    /// type is checked (`Checker::claims`).
    pub fn implements(
        &self,
        said: &[ast::Type],
        generics: &[String],
        diags: &mut Vec<Diagnostic>,
    ) -> Vec<Ty> {
        said.iter()
            .filter(|t| self.by_make(t, generics).is_none() && self.gone(t, generics).is_none())
            .map(|t| self.resolve(t, generics, diags))
            .collect()
    }

    /// An interface that a type says twice, in one list or with an `extend` block (C0229,
    /// decision 0141). `had` is what it says already, and `after` ends what is before `said`.
    fn said_twice(
        &self,
        of: &str,
        said: &[ast::Type],
        generics: &[String],
        had: &[Ty],
        after: u32,
        diags: &mut Vec<Diagnostic>,
    ) {
        let mut had = had.to_vec();
        for (i, t) in said.iter().enumerate() {
            // What is wrong with one is told where they are gathered.
            let ty = self.resolve(t, generics, &mut Vec::new());
            if !matches!(&ty, Ty::Named(..)) || ty.has_unknown() || !had.contains(&ty) {
                had.push(ty);
                continue;
            }
            diags.push(
                Diagnostic::error(
                    "C0229",
                    format!(
                        "`{}` says twice that it is `{ty}`",
                        crate::project::short(of)
                    ),
                    t.span,
                )
                .with_label("the second time")
                .with_certain_fix("leave this one out", vec![without(said, i, after)]),
            );
        }
    }

    pub fn resolve(&self, t: &ast::Type, generics: &[String], diags: &mut Vec<Diagnostic>) -> Ty {
        self.resolve_in(t, generics, diags, false)
    }

    /// A parameter's type. A function type written there with no `uses` clause is
    /// borrowed (chapter 3, decision 0048): it may be given a function that uses anything.
    pub fn resolve_param(
        &self,
        t: &ast::Type,
        generics: &[String],
        diags: &mut Vec<Diagnostic>,
    ) -> Ty {
        self.resolve_in(t, generics, diags, true)
    }

    /// What a `uses` clause on a type says: the capabilities it names, each one that
    /// exists. `Nothing` alone is a function that uses nothing, said aloud.
    fn clause(&self, uses: &[ast::Ident], diags: &mut Vec<Diagnostic>) -> Caps {
        let mut names = Vec::new();
        for (i, u) in uses.iter().enumerate() {
            if u.name == "Nothing" {
                if uses.len() > 1 {
                    diags.push(
                        Diagnostic::error(
                            "C0262",
                            "`Nothing` stands alone: a function that uses nothing uses nothing else",
                            u.span,
                        )
                        .with_label("remove it, or the others"),
                    );
                }
                continue;
            }
            match capability(u, self.declared) {
                Ok(()) => {
                    diags.extend(named_already(uses, i));
                    names.push(u.name.clone());
                }
                Err(d) => {
                    names.extend(instead_of(&u.name));
                    diags.push(*d);
                }
            }
        }
        Caps::of(names)
    }

    fn resolve_in(
        &self,
        t: &ast::Type,
        generics: &[String],
        diags: &mut Vec<Diagnostic>,
        param: bool,
    ) -> Ty {
        match &t.kind {
            AstTypeKind::Optional(inner) => {
                Ty::Option(Box::new(self.resolve(inner, generics, diags)))
            }
            AstTypeKind::Unknown => Ty::Unknown,
            AstTypeKind::Tuple(ts) => Ty::Tuple(
                ts.iter()
                    .map(|t| self.resolve(t, generics, diags))
                    .collect(),
            ),
            AstTypeKind::Named { path, args, uses } => {
                // A function type's own parameters are parameters: `Func<Func<int, int>, int>`
                // takes a borrowed function. What it gives back is not.
                let is_func = path.to_string() == "Func"
                    && !generics.iter().any(|g| g == "Func")
                    && !self.type_names.contains_key("Func");
                let last = args.len().saturating_sub(1);
                let args: Vec<Ty> = args
                    .iter()
                    .enumerate()
                    .map(|(i, a)| self.resolve_in(a, generics, diags, is_func && i < last))
                    .collect();
                let caps = if !is_func {
                    if let Some(first) = uses.first() {
                        diags.push(
                            Diagnostic::error(
                                "C0262",
                                "only a function type takes a `uses` clause",
                                first.span,
                            )
                            .with_label("this type is not a function")
                            .with_note("as in `Func<string, Task<Order>> uses Net`"),
                        );
                    }
                    Caps::default()
                } else if uses.is_empty() && param {
                    Caps::borrowed()
                } else {
                    self.clause(uses, diags)
                };
                // A type is known by its full name; a file may write the short one.
                let written = path.to_string();
                let name = match self.names {
                    Some(names) => names.full(&written, path.span).to_string(),
                    None => written.clone(),
                };
                // `Std.Time.Duration`: a standard namespace's type written in full means
                // that type, in a file that has opened the namespace (decision 0081).
                let known = |name: &str| self.type_names.contains_key(name);
                let name = match std_in_full(&written, known) {
                    Some(name) if known(&name) => name,
                    _ => name,
                };
                let arg = |i: usize| Box::new(args.get(i).cloned().unwrap_or(Ty::Unknown));
                // `List`, `Map<int>`: the language's own types need all their arguments.
                let wanted = match name.as_str() {
                    "Option" | "List" | "Set" | "Deque" | "Buffer" | "Task" | "Stream" => {
                        Some((1, "List<int>"))
                    }
                    "Map" | "Result" => Some((2, "Map<string, int>")),
                    _ => None,
                };
                let own = !generics.contains(&name) && !self.type_names.contains_key(&name);
                if let (Some((n, example)), true) = (wanted, own) {
                    if args.len() != n {
                        diags.push(
                            Diagnostic::error(
                                "C0205",
                                format!(
                                    "`{name}` takes {n} type argument{}, found {}",
                                    if n == 1 { "" } else { "s" },
                                    args.len()
                                ),
                                t.span,
                            )
                            .with_label(format!("as in `{example}`")),
                        );
                    }
                }
                // `int<string>`, `void<int>`: a type that takes none was given some, and
                // they used to be dropped without a word.
                let plain = matches!(
                    name.as_str(),
                    "bool"
                        | "byte"
                        | "int"
                        | "long"
                        | "float"
                        | "double"
                        | "string"
                        | "void"
                        | "Bytes"
                );
                if plain && own && !args.is_empty() {
                    diags.push(
                        Diagnostic::error(
                            "C0205",
                            format!("`{name}` takes no type arguments, found {}", args.len()),
                            t.span,
                        )
                        .with_label(format!("write `{name}`")),
                    );
                }
                match name.as_str() {
                    "bool" => Ty::Bool,
                    "byte" => Ty::Byte,
                    "int" => Ty::Int,
                    "long" => Ty::Long,
                    "float" => Ty::Float,
                    "double" => Ty::Double,
                    "string" => Ty::Str,
                    "void" => Ty::Void,
                    "Option" => Ty::Option(arg(0)),
                    "Result" => Ty::Result(arg(0), arg(1)),
                    "List" => Ty::List(arg(0)),
                    "Map" => Ty::Map(arg(0), arg(1)),
                    "Set" => Ty::Set(arg(0)),
                    "Deque" => Ty::Deque(arg(0)),
                    "Buffer" => Ty::Buffer(arg(0)),
                    "Bytes" => Ty::Buffer(Box::new(Ty::Byte)),
                    "Task" => Ty::Task(arg(0)),
                    "Stream" => Ty::Stream(arg(0)),
                    "Func" => match args.split_last() {
                        Some((ret, params)) => {
                            Ty::Func(params.to_vec(), Box::new(ret.clone()), caps)
                        }
                        None => Ty::Func(Vec::new(), Box::new(Ty::Void), caps),
                    },
                    _ if generics.contains(&name) => Ty::Param(name),
                    _ if self.type_names.contains_key(&name) => {
                        let wanted = self.type_names[&name].1;
                        if args.len() != wanted {
                            diags.push(
                                Diagnostic::error(
                                    "C0205",
                                    format!(
                                        "`{name}` takes {wanted} type argument{}, found {}",
                                        if wanted == 1 { "" } else { "s" },
                                        args.len()
                                    ),
                                    t.span,
                                )
                                .with_label(if args.is_empty() {
                                    "write its type arguments, as in `Box<int>`"
                                } else {
                                    "wrong number of type arguments"
                                }),
                            );
                        }
                        Ty::Named(name, args)
                    }
                    // What JavaScript threw, or why its value didn't fit (decision 0069): a
                    // record the language declares, unless the program has its own.
                    _ if written == JS_ERROR && args.is_empty() => {
                        Ty::Named(JS_ERROR.into(), Vec::new())
                    }
                    _ if written == PATCH && args.len() == 1 => Ty::Named(PATCH.into(), args),
                    _ if written == JS_VALUE && args.is_empty() => {
                        Ty::Named(JS_VALUE.into(), Vec::new())
                    }
                    // What a type is by what it is made of, which only a bound can ask for
                    // (decision 0141, choice 4).
                    "Equatable" | "Hashable" => {
                        diags.push(
                            Diagnostic::error(
                                "C0229",
                                format!(
                                    "`{name}` is asked for in a `where`, and is no type of its own"
                                ),
                                t.span,
                            )
                            .with_label("what every type is that can be, by what it is made of")
                            .with_note(format!("as in `bool Same<T>(T a, T b) where T : {name}`")),
                        );
                        Ty::Unknown
                    }
                    "Comparable" | "From"
                        if args.len() > 1 || (name == "From" && args.is_empty()) =>
                    {
                        diags.push(
                            Diagnostic::error(
                                "C0205",
                                format!("`{name}` takes 1 type argument, found {}", args.len()),
                                t.span,
                            )
                            .with_label(match name.as_str() {
                                "From" => "say what it is made from, as in `From<string>`",
                                _ => "say what it is compared with, as in `Comparable<Version>`",
                            }),
                        );
                        Ty::Unknown
                    }
                    _ if STD_TYPES.contains(&name.as_str()) => Ty::Opaque(name, args),
                    _ if self
                        .names
                        .is_some_and(|n| n.several(&written, path.span).is_some()) =>
                    {
                        let all = self.names.and_then(|n| n.several(&written, path.span));
                        diags.push(two_namespaces(&written, all.unwrap_or(&[]), path.span));
                        Ty::Unknown
                    }
                    // It exists, and this file can't have it.
                    _ if self
                        .names
                        .is_some_and(|n| n.unseen(&written, path.span).is_some()) =>
                    {
                        let unseen = self.names.and_then(|n| n.unseen(&written, path.span));
                        diags.extend(unseen.map(|u| out_of_reach(&written, u, path.span)));
                        Ty::Unknown
                    }
                    _ if super::std_ns::renamed(None, &written, path.span).is_some() => {
                        diags.extend(super::std_ns::renamed(None, &written, path.span));
                        Ty::Unknown
                    }
                    _ if super::habits::foreign_type(&written, path.span).is_some() => {
                        let said = super::habits::foreign_type(&written, path.span);
                        let Some((d, cairn)) = said else {
                            return Ty::Unknown;
                        };
                        diags.push(d);
                        foreign_ty(cairn, args)
                    }
                    _ => {
                        let mut candidates: Vec<&str> = match self.names {
                            Some(names) => names.visible(path.span).collect(),
                            None => self.type_names.keys().map(String::as_str).collect(),
                        };
                        candidates.extend(PRIMITIVE_NAMES);
                        candidates.extend([
                            "Option", "Result", "List", "Map", "Set", "Task", "Stream", "Func",
                        ]);
                        candidates.extend(STD_TYPES);
                        candidates.extend(generics.iter().map(String::as_str));
                        let mut d = Diagnostic::error(
                            "C0201",
                            format!("unknown type `{written}`"),
                            path.span,
                        )
                        .with_label("not declared anywhere");
                        if let Some(instead) = left(&written) {
                            d = d.with_note(instead);
                        } else if let Some(ns) = super::std_ns::declaring(&written) {
                            // The standard library's, in a file that hasn't opened it: as
                            // `needs_using` says of one used as a value.
                            let file = Span::at(crate::diag::file_base(path.span.file()));
                            let types = self.type_names.keys();
                            d = super::std_ns::not_opened(d, ns, &written, file, types);
                        } else if let Some(s) = suggest(&written, candidates) {
                            d = d.with_fix(
                                format!("change it to `{s}`"),
                                vec![Edit {
                                    span: path.span,
                                    replacement: s,
                                }],
                            );
                        }
                        // One of the standard library's, in a file that hasn't opened it.
                        if let Some(short) = std_in_full(&written, |_| false) {
                            if let Some(ns) = super::std_ns::declaring(&short) {
                                d = d
                                    .with_label(format!("`{short}` is in `{}`", ns.path))
                                    .with_note(format!(
                                    "add `using {};` at the top of the file, and write `{short}`",
                                    ns.path
                                ));
                            }
                        }
                        if let Some(names) = self.names {
                            d = names.open_hint(d, &written, path.span);
                        }
                        diags.push(d);
                        Ty::Unknown
                    }
                }
            }
        }
    }
}

/// Cairn's type by a name another language's stood for, if its arguments fit it.
fn foreign_ty(cairn: &str, args: Vec<Ty>) -> Ty {
    let mut args = args.into_iter().map(Box::new);
    match (cairn, args.next(), args.next()) {
        ("bool", None, _) => Ty::Bool,
        ("byte", None, _) => Ty::Byte,
        ("int", None, _) => Ty::Int,
        ("long", None, _) => Ty::Long,
        ("float", None, _) => Ty::Float,
        ("double", None, _) => Ty::Double,
        ("string", None, _) => Ty::Str,
        ("void", None, _) => Ty::Void,
        ("List", Some(e), None) => Ty::List(e),
        ("Set", Some(e), None) => Ty::Set(e),
        ("Deque", Some(e), None) => Ty::Deque(e),
        ("Task", Some(e), None) => Ty::Task(e),
        ("Option", Some(e), None) => Ty::Option(e),
        ("Map", Some(k), Some(v)) => Ty::Map(k, v),
        _ => Ty::Unknown,
    }
}

/// A field's name as JSON has it: `FullName` is `fullName`, `ID` is `id`, `HTTPStatus` is
/// `httpStatus` (the capitals a name opens with go lower, but for the last of several, which
/// opens the next word).
pub fn camel(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len());
    for (i, &c) in chars.iter().enumerate() {
        let opening = chars[..i].iter().all(|p| p.is_uppercase());
        let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
        if c.is_uppercase() && opening && (i == 0 || !next_lower) {
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// A name with its case, `_` and `-` set aside: how a client matches a property to a field
/// (decision 0078), and how two fields' names are found to meet.
pub fn loose(name: &str) -> String {
    name.chars()
        .filter(|c| *c != '_' && *c != '-')
        .flat_map(char::to_lowercase)
        .collect()
}

/// `[Name("full_name")]` on each field of `ps`, into `wire` under `owner`. One written
/// wrong is C0298.
fn wire_names(
    owner: &str,
    ps: &[ast::Param],
    wire: &mut HashMap<String, String>,
    diags: &mut Vec<Diagnostic>,
) {
    for p in ps {
        for a in p.attrs.iter().filter(|a| a.path.to_string() == "Name") {
            let given = match &a.args[..] {
                [one] if one.name.is_none() => super::externs::text(&one.value),
                _ => None,
            };
            match given {
                Some(name) if !name.is_empty() => {
                    wire.insert(format!("{owner}.{}", p.name.name), name);
                }
                _ => diags.push(
                    Diagnostic::error("C0298", "`[Name]` takes one name, in quotes", a.span)
                        .with_label("not a name")
                        .with_note(format!(
                            "as in `[Name(\"{}\")] {}`: the name the field has in JSON",
                            loose_snake(&p.name.name),
                            p.name.name
                        )),
                ),
            }
        }
    }
}

/// `FullName` as `full_name`, for a message's example.
fn loose_snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// Is this a capability that exists, the language's or one the project declares? If not, the
/// error that says so (C0262), with the nearest one that does.
pub fn capability(u: &ast::Ident, declared: &Declared) -> Result<(), Box<Diagnostic>> {
    if declared.kept_from(&u.name, u.span.file()) {
        return Err(Box::new(
            Diagnostic::error(
                "C0246",
                format!("the capability `{}` is its package's own", u.name),
                u.span,
            )
            .with_label("not `public`")
            .with_note("a package offers others a capability by declaring it `public`"),
        ));
    }
    if declared.knows(&u.name) {
        return Ok(());
    }
    if let Some((_, now, why)) = GONE.iter().find(|(name, ..)| *name == u.name) {
        let d = Diagnostic::error(
            "C0262",
            format!(
                "there is no capability `{}` since `0.2`: write `{now}`",
                u.name
            ),
            u.span,
        )
        .with_label("not a capability any more")
        .with_note(*why)
        .with_certain_fix(
            format!("change it to `{now}`"),
            vec![Edit {
                span: u.span,
                replacement: now.to_string(),
            }],
        );
        return Err(Box::new(d));
    }
    let mut d = Diagnostic::error(
        "C0262",
        format!("there is no capability `{}`", u.name),
        u.span,
    )
    .with_label("not a capability")
    .with_note(format!("the capabilities are {}", CAPABILITIES.join(", ")));
    if !declared.0.is_empty() {
        let names: Vec<&str> = declared.0.iter().map(|(n, _)| n.as_str()).collect();
        d = d.with_note(format!("this project declares {}", names.join(", ")));
    } else if u.name.contains('.')
        && !CAPABILITIES.contains(&u.name.split('.').next().unwrap_or(""))
    {
        d = d.with_note(format!(
            "a tool's capability is declared first, as in `capability {} : Tool;` (decision 0093)",
            u.name
        ));
    }
    let candidates: Vec<&str> = CAPABILITIES
        .iter()
        .copied()
        .chain(declared.0.iter().map(|(n, _)| n.as_str()))
        .collect();
    if u.name == "Nothing" {
        d = Diagnostic::error(
            "C0262",
            "`Nothing` is written only on a function type",
            u.span,
        )
        .with_label("a function that uses nothing has no `uses` clause")
        .with_note("on a parameter's type it means a function that is kept and uses nothing: `Func<int, int> uses Nothing f`; an `extern` always uses something, and `Ffi` where nothing else fits");
    } else if let Some(s) = suggest(&u.name, candidates.iter().copied()) {
        d = d.with_fix(
            format!("change it to `{s}`"),
            vec![Edit {
                span: u.span,
                replacement: s,
            }],
        );
    }
    Err(Box::new(d))
}

/// The capabilities a project declares (decision 0093), each held to the rules: a name of
/// two parts or more whose first isn't the language's, a parent that is one of the
/// language's, no name twice, and one parent for each group (so that what covers `Tracker`
/// is known). What is wrong is C0279, and the declaration is left out.
///
/// A package's are under its own namespace, `Stripe.Refund` in the package `stripe`, so that
/// two packages never have one of the same name.
pub fn capabilities(
    file: &ast::File,
    names: Option<&crate::project::Names>,
    diags: &mut Vec<Diagnostic>,
) -> Declared {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut whose: Vec<Whose> = Vec::new();
    let mut at: HashMap<String, Span> = HashMap::new();
    let wrong = |message: String, span: Span, label: &str, note: &str| {
        Diagnostic::error("C0279", message, span)
            .with_label(label.to_string())
            .with_note(note.to_string())
    };
    for d in &file.decls {
        let TopDecl::Capability(c) = d else { continue };
        let name = &c.name.name;
        let first = name.split('.').next().unwrap_or("");
        if !name.contains('.') {
            diags.push(wrong(
                format!("a capability a project declares has two parts or more, and `{name}` has one"),
                c.name.span,
                "one part",
                "name it under what it belongs to, as in `capability Tracker.Search : Tool;`: the first part is a group a grant can name",
            ));
            continue;
        }
        let opened = |from| super::std_ns::brings(file, from);
        let mut newer = NEWER.iter();
        // A package is new, and has no name from before.
        let package = names.map_or(0, |n| n.package(c.name.span));
        let keeps = package == 0 && newer.any(|&(l, from)| l == first && !from.is_some_and(opened));
        if !keeps
            && CAPABILITIES
                .iter()
                .any(|l| l.split('.').next() == Some(first))
        {
            diags.push(wrong(
                format!("`{name}` would be a narrower capability of the language's `{first}`"),
                c.name.span,
                "the language's",
                "a project's capabilities start with a name of its own, as in `capability Tracker.Search : Tool;`",
            ));
            continue;
        }
        if let Some(names) = names.filter(|_| package != 0) {
            let root = names.root_of(package);
            if !name.strip_prefix(root).is_some_and(|r| r.starts_with('.')) {
                diags.push(wrong(
                    format!("`{name}` isn't under the name of its package, `{root}`"),
                    c.name.span,
                    "somebody else's name",
                    &format!("a capability that a package declares starts with the package's namespace, as in `capability {root}.Read : Net;`, so that no two packages have the same"),
                ));
                continue;
            }
        }
        // One that is gone is told what is written instead, and is declared as that.
        let mut parent = c.parent.name.clone();
        if let Some(now) = instead_of(&parent) {
            diags.extend(
                capability(&c.parent, &Declared::default())
                    .err()
                    .map(|d| *d),
            );
            parent = now;
        }
        if !CAPABILITIES.contains(&parent.as_str()) {
            let mut e = wrong(
                format!("`{}` isn't a capability of the language", c.parent.name),
                c.parent.span,
                "not the language's",
                &format!(
                    "a declared capability is a narrower one of the language's: {}",
                    CAPABILITIES.join(", ")
                ),
            );
            if let Some(s) = suggest(&c.parent.name, CAPABILITIES.iter().copied()) {
                e = e.with_fix(
                    format!("change it to `{s}`"),
                    vec![Edit {
                        span: c.parent.span,
                        replacement: s,
                    }],
                );
            }
            diags.push(e);
            continue;
        }
        if let Some(&first_at) = at.get(name) {
            diags.push(
                wrong(
                    format!("the capability `{name}` is declared twice"),
                    c.name.span,
                    "second declaration",
                    "a capability is declared once in a project: the first declaration stands, and this one can go",
                ),
            );
            let _ = first_at;
            continue;
        }
        // A group (`Tracker`) has one parent, or nobody could say what covers it.
        let files = names.map_or(0..usize::MAX, |n| n.files_of(package));
        let ours = out.iter().zip(&whose).filter(|(_, w)| w.files == files);
        if let Some((other, theirs)) = ours
            .map(|(one, _)| one)
            .find(|(n, p)| n.split('.').next() == Some(first) && *p != parent)
        {
            diags.push(wrong(
                format!(
                    "`{name}` is a narrower capability of `{}`, and `{other}`, in the same group `{first}`, of `{theirs}`",
                    parent
                ),
                c.parent.span,
                "a second parent for the group",
                &format!("every capability under `{first}` is a narrower one of the same capability, so that a grant of `{first}` means one thing"),
            ));
            continue;
        }
        at.insert(name.clone(), c.name.span);
        out.push((name.clone(), parent));
        whose.push(Whose {
            files: files.clone(),
            public: c.public,
        });
    }
    Declared(out, whose)
}

/// The error for the capability at `i` of a `uses` clause where the clause has named it before
/// (decision 0143). It says nothing the first didn't, so it goes, whatever was meant.
fn named_already(uses: &[ast::Ident], i: usize) -> Option<Diagnostic> {
    let u = &uses[i];
    uses[..i].iter().find(|before| before.name == u.name)?;
    let d = Diagnostic::error(
        "C0262",
        format!("`{}` is in this `uses` twice", u.name),
        u.span,
    )
    .with_label("named already")
    .with_certain_fix(
        format!("remove the second `{}`", u.name),
        vec![Edit {
            span: Span::new(uses[i - 1].span.end as usize, u.span.end as usize),
            replacement: String::new(),
        }],
    );
    Some(d)
}

/// The capabilities a `uses` clause names, each one that exists.
pub fn declared(
    uses: &[ast::Ident],
    declared: &Declared,
    diags: &mut Vec<Diagnostic>,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (i, u) in uses.iter().enumerate() {
        match capability(u, declared) {
            Ok(()) => {
                diags.extend(named_already(uses, i));
                if !out.contains(&u.name) {
                    out.push(u.name.clone());
                }
            }
            Err(d) => {
                out.extend(instead_of(&u.name));
                diags.push(*d);
            }
        }
    }
    out
}

/// The longest name, in letters, that a suggestion is looked for: comparing two costs their
/// lengths multiplied, and names of ten thousand letters held the compiler for seconds.
const MAX_SUGGESTED_LETTERS: usize = 64;
/// How much looking a file's suggestions may do between them, in pairs of letters compared.
/// Past it an error has no suggestion: twenty thousand misspelt names among twenty thousand
/// others would each be compared with all of them.
const MAX_SUGGESTION_WORK: usize = 50_000_000;

thread_local! {
    static SUGGESTION_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Starts a file's suggestions from nothing, so what one file is told doesn't depend on
/// which others were checked before it.
pub fn start_suggestions() {
    SUGGESTION_WORK.set(0);
}

/// Whether there is any looking left to do for this file.
pub fn suggestions_left() -> bool {
    SUGGESTION_WORK.get() < MAX_SUGGESTION_WORK
}

/// The closest candidate to a misspelled name, if one is close enough.
pub fn suggest<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let letters = name.chars().take(MAX_SUGGESTED_LETTERS + 1).count();
    if letters > MAX_SUGGESTED_LETTERS {
        return None;
    }
    let max = (letters / 3).max(1);
    let lower = name.to_lowercase();
    let mut best: Option<(usize, &str)> = None;
    for c in candidates {
        if !suggestions_left() {
            break;
        }
        // A name too much longer or shorter isn't close, and is never compared.
        let theirs = c.chars().take(letters + max + 1).count();
        let near = theirs.abs_diff(letters) <= max;
        let cost = if near { letters * theirs } else { 0 };
        SUGGESTION_WORK.set(SUGGESTION_WORK.get() + cost + letters + 16);
        if c == name || !near {
            continue;
        }
        let d = edit_distance(&lower, &c.to_lowercase());
        if d <= max && best.is_none_or(|(b, _)| d < b) {
            best = Some((d, c));
        }
    }
    best.map(|(_, c)| c.to_string())
}

/// Edit distance where swapping two neighbouring letters counts as one edit ("Shpae").
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

fn generic_names(gs: &[ast::GenericParam]) -> Vec<String> {
    gs.iter().map(|g| g.name.name.clone()).collect()
}

/// `Swap<T, T>`: only the last `T` could be meant, and nothing says so (C0211, decision 0141).
/// The same goes for a method's own `T` in a type that has one, `outer`: it was the type's.
fn generics_once(gs: &[ast::GenericParam], outer: &[String], diags: &mut Vec<Diagnostic>) {
    let mut seen: HashSet<&String> = outer.iter().collect();
    for g in gs.iter().filter(|g| !seen.insert(&g.name.name)) {
        let label = match outer.contains(&g.name.name) {
            true => "the type has one of that name, which its methods can use",
            false => "second declaration",
        };
        diags.push(
            Diagnostic::error(
                "C0211",
                format!("type parameter `{}` is declared twice", g.name.name),
                g.name.span,
            )
            .with_label(label),
        );
    }
}

/// `extend Box<int>`, where `Box<T>` is declared somewhere: the block is for every `Box`, and
/// what is between the angle brackets was looked at by nobody (C0318, decision 0141). A type's
/// own parameters, `Box<T>`, say what it is for.
fn for_every_one(target: &ast::Type, name: &str, generics: &[String], diags: &mut Vec<Diagnostic>) {
    let AstTypeKind::Named { path, args, .. } = &target.kind else {
        return;
    };
    let own = |(a, g): (&ast::Type, &String)| match &a.kind {
        AstTypeKind::Named { path, args, .. } => args.is_empty() && path.to_string() == *g,
        _ => false,
    };
    if args.is_empty() || (args.len() == generics.len() && args.iter().zip(generics).all(own)) {
        return;
    }
    let short = crate::project::short(name);
    let span = Span {
        start: path.span.end,
        end: target.span.end,
    };
    let list = match generics.is_empty() {
        true => String::new(),
        false => format!("<{}>", generics.join(", ")),
    };
    let edit = vec![Edit {
        span,
        replacement: list.clone(),
    }];
    let said = Diagnostic::error(
        "C0318",
        match generics.is_empty() {
            true => format!("`{short}` takes no type arguments"),
            false => format!("this block is for every `{short}`, whatever it says here"),
        },
        span,
    )
    .with_label("these do nothing");
    diags.push(match generics.is_empty() {
        true => said.with_certain_fix("leave them out", edit),
        false => said
            .with_fix(
                format!("write `{short}{list}`, if every one is what you want"),
                edit,
            )
            .with_note("for one kind of it alone, write a function that takes it"),
    });
}

/// The edit that takes the `i`th of a list of types out, with the comma that parts it from the
/// one before, or with the `:` where it is alone. `after` ends what is before the `:`.
fn without(list: &[ast::Type], i: usize, after: u32) -> Edit {
    let (start, end) = match (i, list.get(i + 1)) {
        (0, Some(next)) => (list[0].span.start, next.span.start),
        (0, None) => (after, list[0].span.end),
        _ => (list[i - 1].span.end, list[i].span.end),
    };
    Edit {
        span: Span { start, end },
        replacement: String::new(),
    }
}

/// `where` clauses that do nothing: one for a name that is no type parameter, and a bound that
/// is there already (C0229, decision 0141).
fn wheres(r: &Resolver, f: &ast::FnDecl, generics: &[String], diags: &mut Vec<Diagnostic>) {
    let mut had: Vec<(&str, Ty)> = Vec::new();
    for w in &f.where_clauses {
        let name = w.param.name.as_str();
        if !generics.iter().any(|g| g == name) {
            let mut d = Diagnostic::error(
                "C0229",
                format!("`{name}` isn't a type parameter of `{}`", f.name.name),
                w.param.span,
            )
            .with_label("this `where` asks for nothing")
            .with_note(match generics {
                [] => format!(
                    "`{0}` has none: they are written after its name, as in `{0}<T>`",
                    f.name.name
                ),
                _ => format!("what it can be asked of is `{}`", generics.join("`, `")),
            });
            // `where U : Equatable` for the only `T` there is, or a name near it.
            let near = suggest(name, generics.iter().map(String::as_str)).or_else(|| {
                (generics.len() == 1 && f.where_clauses.len() == 1).then(|| generics[0].clone())
            });
            d = match near {
                Some(near) => d.with_fix(
                    format!("write `{near}`"),
                    vec![Edit {
                        span: w.param.span,
                        replacement: near,
                    }],
                ),
                None => d.with_fix(
                    "leave it out",
                    vec![Edit {
                        span: w.whole,
                        replacement: String::new(),
                    }],
                ),
            };
            diags.push(d);
            continue;
        }
        for (i, b) in w.bounds.iter().enumerate() {
            let ty = match r.by_make(b, generics) {
                Some((name, _)) => Ty::Opaque(name.into(), Vec::new()),
                None => r.resolve(b, generics, &mut Vec::new()),
            };
            if ty.has_unknown() || !had.contains(&(name, ty.clone())) {
                had.push((name, ty));
                continue;
            }
            let edit = match w.bounds.len() {
                1 => Edit {
                    span: w.whole,
                    replacement: String::new(),
                },
                _ => without(&w.bounds, i, w.param.span.end),
            };
            diags.push(
                Diagnostic::error(
                    "C0229",
                    format!("`{name}` is asked twice to be `{ty}`"),
                    b.span,
                )
                .with_label("the second time")
                .with_certain_fix("leave this one out", vec![edit]),
            );
        }
    }
}

/// The error for a name that a namespace has and keeps from the file it is written in
/// (decision 0039): it is `private` to another file, or the entry file's.
pub fn out_of_reach(name: &str, unseen: crate::project::Unseen, span: Span) -> Diagnostic {
    let name = crate::project::short(name);
    let path = &unseen.path;
    match unseen.why {
        crate::project::Why::Private => private_to(name, path, span),
        crate::project::Why::Package => not_public(name, path, span),
        crate::project::Why::NotNeeded => Diagnostic::error(
            "C0240",
            format!("`{name}` is in the package `{path}`, which this one doesn't use"),
            span,
        )
        .with_label("not in this package's `[dependencies]`")
        .with_note(format!("a package can name only what its own `cairn.toml` names: add `{path}` under `[dependencies]` there")),
        crate::project::Why::Entry => Diagnostic::error(
            "C0245",
            format!("`{name}` is declared in {path}, the entry file, and no other file sees the entry file"),
            span,
        )
        .with_label("out of reach from here")
        .with_note("the entry file is the top of the program; what other files need belongs in another file"),
    }
}

/// The error for a use of something that another package has and doesn't call `public`: `what`
/// is its name, or `Type.Member`.
pub fn not_public(what: &str, package: &str, span: Span) -> Diagnostic {
    let whose = match package {
        "" => "the program that uses this package".to_string(),
        name => format!("the package `{name}`"),
    };
    Diagnostic::error("C0246", format!("`{what}` is {whose}'s own"), span)
        .with_label("it isn't `public`")
        .with_note("what a package doesn't call `public`, only its own files can use")
}

/// The error for a use of something written `private` in another file: `what` is its
/// name, or `Type.Member`.
pub fn private_to(what: &str, path: &str, span: Span) -> Diagnostic {
    Diagnostic::error("C0246", format!("`{what}` is private to {path}"), span)
        .with_label("only that file can use it")
        .with_note("`private` means the file it is written in; without it, the whole package can use the declaration")
}

/// The error for a name that two namespaces a file opens both have (decision 0039).
pub fn two_namespaces(name: &str, all: &[String], span: Span) -> Diagnostic {
    let list = all
        .iter()
        .map(|full| format!("`{full}`"))
        .collect::<Vec<_>>()
        .join(" or ");
    let mut d = Diagnostic::error("C0239", format!("`{name}` could be {list}"), span)
        .with_label("two namespaces this file opens both have it")
        .with_note("write the full name of the one you mean");
    for full in all {
        d = d.with_fix(
            format!("write `{full}`"),
            vec![Edit {
                span,
                replacement: full.clone(),
            }],
        );
    }
    d
}

/// Collects every declaration in the file.
pub fn collect(file: &ast::File, diags: &mut Vec<Diagnostic>) -> Symbols {
    collect_in(file, None, diags)
}

/// Collects the declarations of a whole project: `file` holds every file's, each under its
/// full name (`project::rename`), and `names` says what the short names in their
/// signatures mean.
pub fn collect_in(
    file: &ast::File,
    names: Option<&crate::project::Names>,
    diags: &mut Vec<Diagnostic>,
) -> Symbols {
    let mut said = Vec::new();
    let mut symbols = collect_all(file, names, &mut said);
    super::tool::leave_out(file, &mut symbols);
    // A tool's parameters are read twice, as the function's and as the record a model fills
    // in (`tool::records`): what is wrong with them is said once, and of the function.
    let mut seen = HashSet::new();
    said.retain(|d| {
        !super::tool::of_arguments(&d.message) && seen.insert((d.code, d.span, d.message.clone()))
    });
    diags.extend(said);
    symbols
}

fn collect_all(
    file: &ast::File,
    names: Option<&crate::project::Names>,
    diags: &mut Vec<Diagnostic>,
) -> Symbols {
    start_suggestions();
    // Pass 1: type names, so signatures can refer to types declared later.
    let mut type_names: HashMap<String, (DefKind, usize)> = HashMap::new();
    let mut first_span: HashMap<String, Span> = HashMap::new();
    let items: Vec<&ast::Item> = file
        .decls
        .iter()
        .filter_map(|d| match d {
            TopDecl::Item(i) => Some(i),
            _ => None,
        })
        .collect();
    for item in &items {
        let (name, kind, n) = match &item.kind {
            ItemKind::Record(r) => (&r.name, DefKind::Record, r.generics.len()),
            ItemKind::Class(c) => (&c.name, DefKind::Class, c.generics.len()),
            ItemKind::Enum(e) => (&e.name, DefKind::Enum, e.generics.len()),
            ItemKind::Interface(i) => (&i.name, DefKind::Interface, i.generics.len()),
            _ => continue,
        };
        diags.extend(kept(name));
        if let Some(&first) = first_span.get(&name.name) {
            diags.push(
                declared_twice(&name.name, name.span, first, names)
                    .with_note("each type name can be declared once per package"),
            );
            continue;
        }
        first_span.insert(name.name.clone(), name.span);
        type_names.insert(name.name.clone(), (kind, n));
    }
    // The capabilities the project declares, before any signature's `uses` is read.
    let caps = capabilities(file, names, diags);
    let resolver = Resolver {
        type_names: &type_names,
        names,
        declared: &caps,
    };
    let mut symbols = Symbols::default();
    // A package's own modules have names of their own in the build.
    let module = |m: String, at: Span| match names {
        Some(names) => names.module(m, at),
        None => m,
    };

    // Pass 2: signatures.
    for item in &items {
        match &item.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => {
                if let ItemKind::Extern(_) = &item.kind {
                    // What is wrong with its attribute is said when its file is checked.
                    if let Some(mut x) = super::externs::read(&item.attrs, f, &mut Vec::new()) {
                        x.module = x.module.map(|m| module(m, f.name.span));
                        symbols.externs.insert(f.name.name.clone(), x);
                    }
                }
                let sig = fn_sig(&resolver, f, item.is_static, &[], diags);
                diags.extend(kept(&f.name));
                // In a project a function and a type of one namespace can't share a name:
                // `Acme.Find` would mean either.
                let type_first = names.and(first_span.get(&sig.name).copied());
                if let Some(first) = symbols.funcs.get(&sig.name).map(|s| s.span).or(type_first) {
                    let mut d = declared_twice(&sig.name, f.name.span, first, names);
                    if type_first.is_some() {
                        d = d.with_note(
                            "a constant, a function and a type of one namespace can't share a name",
                        );
                    }
                    diags.push(d);
                    continue;
                }
                symbols.funcs.insert(sig.name.clone(), sig);
            }
            ItemKind::Record(r) => {
                if symbols.types.contains_key(&r.name.name)
                    || !type_names.contains_key(&r.name.name)
                {
                    continue;
                }
                let generics = generic_names(&r.generics);
                generics_once(&r.generics, &[], diags);
                resolver.said_twice(&r.name.name, &r.implements, &generics, &[], 0, diags);
                let params = param_sigs(&resolver, &r.params, &generics, false, diags);
                wire_names(&r.name.name, &r.params, &mut symbols.wire, diags);
                let mut def = TypeDef {
                    name: r.name.name.clone(),
                    kind: DefKind::Record,
                    generics: generics.clone(),
                    fields: params
                        .iter()
                        .map(|p| FieldSig {
                            name: p.name.clone(),
                            ty: p.ty.clone(),
                            mutable: false,
                            span: p.span,
                        })
                        .collect(),
                    cases: Vec::new(),
                    methods: Vec::new(),
                    properties: Vec::new(),
                    ctor: Some(params),
                    implements: resolver.implements(&r.implements, &generics, diags),
                    span: r.name.span,
                    private_members: HashMap::new(),
                    opaque: item.opaque,
                    places: Places::default(),
                    own: HashSet::new(),
                    apart: Default::default(),
                };
                let mut taken = names_of(&def);
                members(
                    &resolver, &r.members, &generics, &mut def, &mut taken, diags,
                );
                symbols.types.insert(def.name.clone(), def.into());
            }
            ItemKind::Class(c) => {
                if symbols.types.contains_key(&c.name.name)
                    || !type_names.contains_key(&c.name.name)
                {
                    continue;
                }
                let generics = generic_names(&c.generics);
                generics_once(&c.generics, &[], diags);
                resolver.said_twice(&c.name.name, &c.implements, &generics, &[], 0, diags);
                let mut def = TypeDef {
                    name: c.name.name.clone(),
                    kind: DefKind::Class,
                    generics: generics.clone(),
                    fields: Vec::new(),
                    cases: Vec::new(),
                    methods: Vec::new(),
                    properties: Vec::new(),
                    ctor: None,
                    implements: resolver.implements(&c.implements, &generics, diags),
                    span: c.name.span,
                    private_members: HashMap::new(),
                    opaque: item.opaque,
                    places: Places::default(),
                    own: HashSet::new(),
                    apart: Default::default(),
                };
                let mut taken = names_of(&def);
                members(
                    &resolver, &c.members, &generics, &mut def, &mut taken, diags,
                );
                // A host object is made in JavaScript: it has no constructor here.
                if c.is_extern {
                    let mut host = super::externs::read_host(&item.attrs, &mut Vec::new());
                    host.module = host.module.map(|m| module(m, c.name.span));
                    symbols.hosts.insert(def.name.clone(), host);
                    for m in &c.members {
                        if let ItemKind::Extern(f) = &m.kind {
                            let x = super::externs::read_member(
                                &m.attrs,
                                f,
                                m.is_static,
                                &mut Vec::new(),
                            );
                            symbols
                                .externs
                                .insert(format!("{}.{}", def.name, f.name.name), x);
                        }
                    }
                } else if def.ctor.is_none() {
                    def.ctor = Some(Vec::new());
                }
                symbols.types.insert(def.name.clone(), def.into());
            }
            ItemKind::Enum(e) => {
                if symbols.types.contains_key(&e.name.name)
                    || !type_names.contains_key(&e.name.name)
                {
                    continue;
                }
                let generics = generic_names(&e.generics);
                generics_once(&e.generics, &[], diags);
                resolver.said_twice(&e.name.name, &e.implements, &generics, &[], 0, diags);
                let mut cases: Vec<CaseSig> = Vec::new();
                // A set, as every "declared twice" here is: a file can declare a hundred
                // thousand of a thing, and comparing each with those before it took minutes.
                let mut seen: HashSet<&str> = HashSet::new();
                for c in &e.cases {
                    if !seen.insert(&c.name.name) {
                        diags.push(
                            Diagnostic::error(
                                "C0211",
                                format!("case `{}` is declared twice", c.name.name),
                                c.name.span,
                            )
                            .with_label("second declaration"),
                        );
                        continue;
                    }
                    if let Some(ps) = &c.params {
                        let owner = format!("{}.{}", e.name.name, c.name.name);
                        wire_names(&owner, ps, &mut symbols.wire, diags);
                    }
                    cases.push(CaseSig {
                        name: c.name.name.clone(),
                        span: c.name.span,
                        fields: c
                            .params
                            .as_ref()
                            .map(|ps| param_sigs(&resolver, ps, &generics, false, diags)),
                    });
                }
                let mut def = TypeDef {
                    name: e.name.name.clone(),
                    kind: DefKind::Enum,
                    generics: generics.clone(),
                    fields: Vec::new(),
                    cases,
                    methods: Vec::new(),
                    properties: Vec::new(),
                    ctor: None,
                    implements: resolver.implements(&e.implements, &generics, diags),
                    span: e.name.span,
                    private_members: HashMap::new(),
                    opaque: item.opaque,
                    places: Places::default(),
                    own: HashSet::new(),
                    apart: super::packages::Apart {
                        grows: (item.attrs.iter()).any(|a| a.path.to_string() == "MayGrow"),
                        ..Default::default()
                    },
                };
                let mut taken = names_of(&def);
                members(
                    &resolver, &e.members, &generics, &mut def, &mut taken, diags,
                );
                symbols.types.insert(def.name.clone(), def.into());
            }
            ItemKind::Interface(i) => {
                if symbols.types.contains_key(&i.name.name)
                    || !type_names.contains_key(&i.name.name)
                {
                    continue;
                }
                let generics = generic_names(&i.generics);
                generics_once(&i.generics, &[], diags);
                let mut def = TypeDef {
                    name: i.name.name.clone(),
                    kind: DefKind::Interface,
                    generics: generics.clone(),
                    fields: Vec::new(),
                    cases: Vec::new(),
                    methods: Vec::new(),
                    properties: Vec::new(),
                    ctor: None,
                    implements: Vec::new(),
                    span: i.name.span,
                    private_members: HashMap::new(),
                    opaque: false,
                    places: Places::default(),
                    own: HashSet::new(),
                    apart: Default::default(),
                };
                let mut taken = names_of(&def);
                members(
                    &resolver, &i.members, &generics, &mut def, &mut taken, diags,
                );
                symbols.types.insert(def.name.clone(), def.into());
            }
            _ => {}
        }
    }

    // `JsError`, unless the program declares a type of that name itself:
    // before the `extend` blocks, which may be of it.
    if !symbols.types.contains_key(JS_ERROR) && !type_names.contains_key(JS_ERROR) {
        symbols
            .types
            .insert(JS_ERROR.to_string(), js_error_def().into());
    }
    // Pass 3: `extend` blocks add methods and interfaces to existing types.
    // The names each type extended has taken so far, by the type's own.
    let mut taken_by: HashMap<String, HashSet<String>> = HashMap::new();
    // And of a type of the library's, the names it has without the program. The library's own
    // blocks come first, so that they are among them.
    let mut had: HashMap<String, HashSet<String>> = HashMap::new();
    // What a package gave a type that isn't its own, by the type and the package.
    let mut taken_apart: HashMap<(String, usize), HashSet<String>> = HashMap::new();
    let ours = |item: &&&ast::Item| super::std_ns::is_std(item.span);
    let named = |x: &ast::ExtendDecl| {
        // `extend int?`, `extend (int, int)`: no name, so not a type the program declared.
        let name = match &x.target.kind {
            AstTypeKind::Named { path, .. } => match names {
                Some(names) => names.full(&path.to_string(), path.span).to_string(),
                None => path.to_string(),
            },
            _ => String::new(),
        };
        // `extend Std.Time.Duration`: the same type as by its short name (decision 0081).
        let known = |name: &str| type_names.contains_key(name);
        match std_in_full(&name, known) {
            Some(short) if known(&short) => short,
            _ => name,
        }
    };
    let packages = names.filter(|n| n.has_packages());
    // The package a type is of, or none for one of the library's.
    let owner = |symbols: &Symbols, n: &crate::project::Names, name: &str| {
        let def = symbols.types.get(name)?;
        (!def.is_the_librarys()).then(|| n.package(def.span))
    };
    let library = items.iter().filter(ours);
    let mut others: Vec<&&ast::Item> = items.iter().filter(|i| !ours(i)).collect();
    if let Some(n) = packages {
        // What a type's own package gives it first: that is its own to the others.
        others.sort_by_key(|i| match &i.kind {
            ItemKind::Extend(x) => owner(&symbols, n, &named(x)) != Some(n.package(i.span)),
            _ => false,
        });
    }
    for item in library.chain(others) {
        let ItemKind::Extend(x) = &item.kind else {
            continue;
        };
        let name = named(x);
        // The names, where the block is about a type of somebody else's, and there are
        // packages for it to matter to.
        let apart = packages.filter(|n| {
            !super::std_ns::is_std(item.span)
                && owner(&symbols, n, &name) != Some(n.package(item.span))
        });
        let mut implements: Vec<ast::Type> = x.implements.clone();
        if let Some(n) = apart {
            let here = n.package(item.span);
            let of = owner(&symbols, n, &name);
            // One of the language's own types is no interface at all, which C0229 says.
            let declared = symbols.types.contains_key(&name);
            implements.retain(|t| {
                let AstTypeKind::Named { path, .. } = &t.kind else {
                    return true;
                };
                let written = path.to_string();
                let i = n.full(&written, path.span);
                let theirs = owner(&symbols, n, i);
                let both_the_librarys = here == 0 && of.is_none() && theirs.is_none();
                let may = theirs == Some(here) || both_the_librarys;
                if may || !declared || resolver.gone(t, &[]).is_some() {
                    return true;
                }
                diags.push(neither(n, &name, of, i, theirs, t.span));
                false
            });
        }
        let Some(def) = symbols.types.get_mut(&name) else {
            if type_names.contains_key(&name) {
                continue;
            }
            // Extending a standard-library type, or an unknown one (which resolving it
            // reports).
            let target = resolver.resolve(&x.target, &[], diags);
            if target.has_unknown() {
                continue;
            }
            let given = match (x.members.is_empty(), x.implements.is_empty()) {
                (false, _) => Some("a `JsValue` can't be given members"),
                (true, false) => Some("a `JsValue` can't say that it implements an interface"),
                _ => None,
            };
            let held = matches!(&target, Ty::Named(n, _) if n == JS_VALUE);
            if let Some(what) = given.filter(|_| held) {
                diags.push(
                    Diagnostic::error("C0278", what, x.target.span)
                        .with_label("a `JsValue` is held, passed back and turned into a Cairn type, and that's all")
                        .with_note("turn it into a type of your own with `value.As<T>()`, and give that one the member"),
                );
                continue;
            }
            let at = match symbols.std_ext_of.get(&target) {
                Some(&i) => i,
                None => {
                    let def = TypeDef {
                        name: target.to_string(),
                        kind: DefKind::Class,
                        generics: Vec::new(),
                        fields: Vec::new(),
                        cases: Vec::new(),
                        methods: Vec::new(),
                        properties: Vec::new(),
                        ctor: None,
                        implements: Vec::new(),
                        span: x.target.span,
                        private_members: HashMap::new(),
                        opaque: false,
                        places: Places::default(),
                        own: HashSet::new(),
                        apart: Default::default(),
                    };
                    let i = symbols.std_ext.len();
                    symbols.std_ext_of.insert(target.clone(), i);
                    symbols.std_ext_named.entry(def.name.clone()).or_insert(i);
                    symbols.std_ext.push((target.clone(), def));
                    i
                }
            };
            symbols.std_ext_at.insert(x.target.span, at);
            let def = &mut symbols.std_ext[at].1;
            def.places = Places::default();
            if let Some(n) = apart {
                let here = n.package(item.span);
                let has = |name: &str| super::stdlib::has_member(&target, name);
                let taken = taken_apart.entry((def.name.clone(), here)).or_default();
                let whose = (here, true);
                let block = given_apart(def, x, &resolver, &[], &has, whose, taken, diags);
                super::packages::keep_apart(def, &block, &x.members, n);
                continue;
            }
            let taken = taken_by.entry(def.name.clone()).or_default();
            for name in x.members.iter().filter_map(member_name) {
                if super::stdlib::EVERY.contains(&name.name.as_str()) {
                    diags.push(kept_member(&target.to_string(), name, true));
                } else if super::stdlib::has_member(&target, &name.name)
                    && !taken.contains(&name.name)
                {
                    diags.push(hides(&target.to_string(), name, true));
                    def.own.insert(name.name.clone());
                }
            }
            members(&resolver, &x.members, &[], def, taken, diags);
            continue;
        };
        let generics = def.generics.clone();
        for_every_one(&x.target, &name, &generics, diags);
        let def = std::sync::Arc::make_mut(def);
        def.places = Places::default();
        let already = def.implements.clone();
        resolver.said_twice(
            &name,
            &implements,
            &generics,
            &already,
            x.target.span.end,
            diags,
        );
        let implements = resolver.implements(&implements, &generics, diags);
        if apart.is_some() {
            let by = implements.iter().map(|i| (i.clone(), x.target.span));
            def.apart.by.extend(by);
        }
        def.implements.extend(implements);
        if let Some(n) = apart {
            let here = n.package(item.span);
            // What it keeps to its own package is nothing to this one.
            let had = had.entry(name.clone()).or_insert_with(|| {
                let kept = |n: &String| {
                    def.private_members.contains_key(n) || def.apart.inside.contains_key(n)
                };
                every_name(def).into_iter().filter(|n| !kept(n)).collect()
            });
            let has = |name: &str| had.contains(name);
            let whose = (here, def.is_the_librarys());
            let taken = taken_apart.entry((name, here)).or_default();
            let block = given_apart(def, x, &resolver, &generics, &has, whose, taken, diags);
            super::packages::keep_apart(def, &block, &x.members, n);
            continue;
        }
        let taken = taken_by
            .entry(name.clone())
            .or_insert_with(|| names_of(def));
        if def.is_the_librarys() && !super::std_ns::is_std(x.target.span) {
            let had = had.entry(name).or_insert_with(|| every_name(def));
            for name in x.members.iter().filter_map(member_name) {
                if had.remove(&name.name) {
                    give_way(def, name, taken, diags);
                }
            }
        }
        members(&resolver, &x.members, &generics, def, taken, diags);
    }

    // Pass 4: constants. Only a project has them, and only the `let`s of its source files
    // are among its declarations.
    if names.is_some() {
        for decl in &file.decls {
            let TopDecl::Stmt(stmt) = decl else { continue };
            let Some((id, _)) = crate::project::constant_name(stmt) else {
                continue;
            };
            let ast::StmtKind::Let {
                public, ty, init, ..
            } = &stmt.kind
            else {
                continue;
            };
            let short = crate::project::short(&id.name);
            if KEPT.contains(&short) || PRIMITIVE_NAMES.contains(&short) {
                diags.push(
                    Diagnostic::error(
                        "C0111",
                        format!("`{short}` is the language's own name"),
                        id.span,
                    )
                    .with_label("choose another name"),
                );
            }
            let other = first_span
                .get(&id.name)
                .copied()
                .or_else(|| symbols.funcs.get(&id.name).map(|f| f.span))
                .or_else(|| symbols.consts.get(&id.name).map(|c| c.span));
            if let Some(other) = other {
                // Whichever is written later is the second one.
                let second = if other.start > id.span.start {
                    other
                } else {
                    id.span
                };
                let first = if second == id.span { other } else { id.span };
                diags.push(declared_twice(&id.name, second, first, names).with_note(
                    "a constant, a function and a type of one namespace can't share a name",
                ));
                continue;
            }
            let literal = init.as_ref().and_then(crate::project::literal_kind);
            let written = ty.as_ref().map(|t| resolver.resolve(t, &[], diags));
            let told = init.as_ref().and_then(|e| constant_type(e, &symbols));
            let found = match &written {
                Some(t) => t.clone(),
                None => told.clone().unwrap_or(Ty::Unknown),
            };
            if written.is_none() && (literal.is_none() || *public) && init.is_some() {
                let at = Span::at(id.span.end);
                let mut d = Diagnostic::error(
                    "C0242",
                    format!("the constant `{short}` needs its type written"),
                    id.span,
                );
                d = if literal.is_some() {
                    d.with_label("a `public` constant says its type")
                        .with_note("every public declaration has its types written, so what a file offers is read from that file alone")
                } else {
                    d.with_label("its value isn't a single literal")
                        .with_note("a constant's type is written unless its value is one number, one string, `true` or `false`: as in `let Timeout: int = MaxRetries * 500;`")
                        .with_note("a top-level `let` outside `src/main.crn` is a constant for the whole project, whose files read its type before any value is worked out; a `let` in a function, or in a program of one file, needs no type")
                };
                if let Some(kind) = told {
                    d = d.with_certain_fix(
                        format!("write `: {kind}`"),
                        vec![Edit {
                            span: at,
                            replacement: format!(": {kind}"),
                        }],
                    );
                }
                diags.push(d);
            }
            symbols.consts.insert(
                id.name.clone(),
                ConstSig {
                    name: id.name.clone(),
                    ty: found,
                    span: id.span,
                },
            );
        }
    }
    if !symbols.types.contains_key(PATCH) && !type_names.contains_key(PATCH) {
        symbols.types.insert(PATCH.to_string(), patch_def().into());
    }
    if !symbols.types.contains_key(JS_VALUE) && !type_names.contains_key(JS_VALUE) {
        symbols
            .types
            .insert(JS_VALUE.to_string(), js_value_def().into());
        symbols
            .hosts
            .insert(JS_VALUE.to_string(), Default::default());
    }
    symbols.allowances = std::sync::Arc::new(match names {
        Some(n) => super::allowed::Allowances::new(n.packages(), &caps),
        None => Default::default(),
    });
    symbols.capabilities = caps;
    symbols
}

/// C0211 for `name` (its full name), declared again at `at` after `first`. In a project
/// the two may be in two files: the message says which file the other is in.
fn declared_twice(
    name: &str,
    at: Span,
    first: Span,
    names: Option<&crate::project::Names>,
) -> Diagnostic {
    let d = Diagnostic::error(
        "C0211",
        format!("`{}` is declared twice", crate::project::short(name)),
        at,
    )
    .with_label("second declaration");
    match names {
        Some(names) if first.file() != at.file() => {
            d.with_note(format!("the other is in {}", names.path(first)))
        }
        _ => d,
    }
}

/// `borrows`: these are a function's or a method's parameters, so a function type with no
/// `uses` clause is borrowed. A record's, a class's and an enum case's fields are kept,
/// and so is what a constructor is given: there a function type means exactly what it says.
fn param_sigs(
    r: &Resolver,
    ps: &[ast::Param],
    generics: &[String],
    borrows: bool,
    diags: &mut Vec<Diagnostic>,
) -> Vec<ParamSig> {
    let mut out: Vec<ParamSig> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for p in ps {
        if !seen.insert(&p.name.name) {
            diags.push(
                Diagnostic::error(
                    "C0211",
                    format!("parameter `{}` is declared twice", p.name.name),
                    p.name.span,
                )
                .with_label("second declaration"),
            );
        }
        out.push(ParamSig {
            name: p.name.name.clone(),
            ty: p
                .ty
                .as_ref()
                .map(|t| r.resolve_in(t, generics, diags, borrows))
                .unwrap_or(Ty::Unknown),
            default: p.default.as_ref().map(WhenLeftOut::of),
            span: p.name.span,
        });
    }
    out
}

pub fn fn_sig(
    r: &Resolver,
    f: &ast::FnDecl,
    is_static: bool,
    outer: &[String],
    diags: &mut Vec<Diagnostic>,
) -> FnSig {
    let mut generics = outer.to_vec();
    generics.extend(generic_names(&f.generics));
    generics_once(&f.generics, &[], diags);
    wheres(r, f, &generics, diags);
    FnSig {
        name: f.name.name.clone(),
        generics: generic_names(&f.generics),
        params: param_sigs(r, &f.params, &generics, true, diags),
        ret: r.resolve(&f.ret, &generics, diags),
        is_async: f.is_async,
        is_static,
        has_body: f.body.is_some(),
        bounds: f
            .where_clauses
            .iter()
            .map(|w| {
                let tys = w
                    .bounds
                    .iter()
                    .map(|b| {
                        if let Some((name, args)) = r.by_make(b, &generics) {
                            if let Some(args) = args {
                                diags.push(
                                    Diagnostic::error(
                                        "C0205",
                                        format!("`{name}` takes no type arguments, found 1"),
                                        b.span,
                                    )
                                    .with_label(format!("write `{name}`"))
                                    .with_certain_fix(
                                        "remove them",
                                        vec![Edit {
                                            span: args,
                                            replacement: String::new(),
                                        }],
                                    ),
                                );
                            }
                            return Ty::Opaque(name.into(), Vec::new());
                        }
                        let told = diags.len();
                        let t = r.resolve(b, &generics, diags);
                        if diags.len() > told {
                            return Ty::Unknown;
                        }
                        if matches!(&t, Ty::Opaque(n, _) if n == "From") {
                            diags.push(
                                Diagnostic::error("C0229", "`From` can't be a bound", b.span)
                                    .with_label("nothing in generic code can call it")
                                    .with_note("`?` calls it, where both errors are known: take the conversion as a parameter instead, as in `Func<int, T> make`"),
                            );
                            return Ty::Unknown;
                        }
                        // `where T : (A, B)`, `where T : int`, `where T : Point`: a
                        // bound is an interface, and nothing else has members to promise.
                        let interface = match &t {
                            Ty::Named(n, _) => r
                                .type_names
                                .get(n)
                                .is_none_or(|(kind, _)| *kind == DefKind::Interface),
                            t => t.is_vague(),
                        };
                        if !interface {
                            diags.push(
                                Diagnostic::error(
                                    "C0229",
                                    format!("`{t}` isn't an interface, so it can't be a bound"),
                                    b.span,
                                )
                                .with_label("an interface goes here")
                                .with_note("as in `where T : Comparable<T>`"),
                            );
                            return Ty::Unknown;
                        }
                        t
                    })
                    .collect();
                (w.param.name.clone(), tys)
            })
            .collect(),
        uses: declared(&f.uses, r.declared, diags),
        span: f.name.span,
    }
}

/// `taken` is the names of `def`'s fields, properties and methods so far.
fn members(
    r: &Resolver,
    items: &[ast::Item],
    generics: &[String],
    def: &mut TypeDef,
    taken: &mut HashSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    for m in items {
        // What the standard library doesn't call public is its own, though it can't say
        // `private` of what another of its files uses: a program that used it would break
        // when it went.
        let private = m.private || (!m.public && super::std_ns::is_std(m.span));
        // Without a word it is its package's own, which says something where there are others.
        // What an interface asks for is as `public` as it is, and is written without the word.
        let packages = r.names.is_some_and(|n| n.has_packages());
        let inside = packages && !m.public && def.kind != DefKind::Interface;
        if private || inside {
            let at = match &m.kind {
                ItemKind::Function(f) | ItemKind::Extern(f) => {
                    Some((f.name.name.as_str(), f.name.span))
                }
                ItemKind::Field(fd) => Some((fd.name.name.as_str(), fd.name.span)),
                ItemKind::Property(p) => Some((p.name.name.as_str(), p.name.span)),
                ItemKind::Constructor(c) => Some((PRIVATE_CTOR, c.name.span)),
                _ => None,
            };
            if let Some((name, span)) = at {
                let kept = match private {
                    true => &mut def.private_members,
                    false => &mut def.apart.inside,
                };
                kept.entry(name.to_string()).or_insert(span);
            }
        }
        match &m.kind {
            // An `extern class`'s members are its methods (decision 0085).
            ItemKind::Function(f) | ItemKind::Extern(f) => {
                generics_once(&f.generics, generics, diags);
                let sig = fn_sig(r, f, m.is_static, generics, diags);
                diags
                    .extend(kept(&f.name).filter(|_| PRIMITIVE_NAMES.contains(&sig.name.as_str())));
                if !taken.insert(sig.name.clone()) {
                    let library_s = def
                        .method(&sig.name)
                        .is_some_and(|m| super::std_ns::is_std(m.span));
                    diags.push(match library_s && !super::std_ns::is_std(sig.span) {
                        true => kept_member(&def.name, &f.name, true),
                        false => twice(&def.name, &f.name),
                    });
                    continue;
                }
                def.methods.push(sig);
            }
            ItemKind::Field(fd) => {
                if !taken.insert(fd.name.name.clone()) {
                    diags.push(twice(&def.name, &fd.name));
                    continue;
                }
                def.fields.push(FieldSig {
                    name: fd.name.name.clone(),
                    ty: r.resolve(&fd.ty, generics, diags),
                    mutable: def.kind == DefKind::Class,
                    span: fd.name.span,
                })
            }
            ItemKind::Property(p) => {
                if !taken.insert(p.name.name.clone()) {
                    diags.push(twice(&def.name, &p.name));
                    continue;
                }
                def.properties
                    .push((p.name.name.clone(), r.resolve(&p.ty, generics, diags)))
            }
            ItemKind::Constructor(c) => {
                def.ctor = Some(param_sigs(r, &c.params, generics, false, diags));
            }
            _ => {}
        }
    }
}

/// The name of a member an `extend` block may have.
fn member_name(m: &ast::Item) -> Option<&ast::Ident> {
    match &m.kind {
        ItemKind::Function(f) => Some(&f.name),
        ItemKind::Property(p) => Some(&p.name),
        _ => None,
    }
}

/// A member of the program's by the name of one that `def`, a type of the library's, has
/// already: the program's is the one its code means, and the library's goes by a name only the
/// library's own code looks for (`std_ns::theirs`). So the library can be given a member
/// without a program that had one by that name noticing (decision 0141).
fn give_way(
    def: &mut TypeDef,
    name: &ast::Ident,
    taken: &mut HashSet<String>,
    diags: &mut Vec<Diagnostic>,
) {
    let n = &name.name;
    if super::stdlib::EVERY.contains(&n.as_str()) {
        return; // `members` says that there is one
    }
    // One the library doesn't offer is nobody's business but its own.
    let inside = def.opaque && (def.field(n).is_some() || def.case(n).is_some());
    let offered = !inside && !def.private_members.contains_key(n);
    if offered {
        diags.push(hides(&def.name, name, true));
    }
    let apart = super::std_ns::unsaid(n);
    for m in def.methods.iter_mut().filter(|m| m.name == *n) {
        m.name = apart.clone();
    }
    for (p, _) in def.properties.iter_mut().filter(|(p, _)| p == n) {
        *p = apart.clone();
    }
    if let Some(at) = def.private_members.remove(n) {
        def.private_members.insert(apart, at);
    }
    taken.remove(n);
    def.own.insert(n.clone());
    def.places = Places::default();
}

/// `ToString` and the others every value has: the language calls them itself, wherever a value
/// is printed or put in order, so one that only some code saw would be two answers to one
/// question.
/// The interfaces that left with `0.2` (decision 0141), which nothing ever called: what to
/// write instead.
fn left(name: &str) -> Option<&'static str> {
    Some(match name {
        "Display" => "nothing called it: printing uses a type's `public string ToString()`, and an interface of your own does the rest, `interface Display { string ToDisplay(); }`",
        "Iterable" => "nothing called it: `foreach` reads a `List`, a `Map`, a `Set`, a `Deque`, a `string`, a range or a `Stream`, so take one of those, and give a type of your own a method that returns one",
        "Schema" => "nothing called it: a record or an enum is described to a model by its fields, without saying so",
        _ => return None,
    })
}

/// `had`: whether the type says what it does, or leaves it to the language.
fn kept_member(owner: &str, name: &ast::Ident, had: bool) -> Diagnostic {
    let n = &name.name;
    let what = match had {
        true => format!("`{owner}` already has a member `{n}`"),
        false => format!("only the package that has `{owner}` says what its `{n}` does"),
    };
    Diagnostic::error("C0211", what, name.span)
    .with_label("the language calls it by itself")
    .with_note(
        "an `extend` block can't replace what every value has: give it another name, and call that",
    )
}

/// `library_s`: what it hides is the library's, and not another package's.
fn hides(owner: &str, name: &ast::Ident, library_s: bool) -> Diagnostic {
    let n = &name.name;
    let whose = match library_s {
        true => "the library's",
        false => "the type's own",
    };
    Diagnostic::warning(
        "C0324",
        format!("`{owner}` already has a member `{n}`, and this one is used in its place"),
        name.span,
    )
    .with_label(format!("hides {whose}"))
    .with_note(format!(
        "all of this program's code means this one by `.{n}`, its own body too: take it out if {whose} does the same, or give it a name of its own"
    ))
}

/// C0211: a package adds a `public` member to a type that has one by that name. Whoever opened
/// the package would have got it for the one they know, so there is no such package.
fn in_its_place(owner: &str, name: &ast::Ident) -> Diagnostic {
    Diagnostic::error(
        "C0211",
        format!("`{owner}` already has a member `{}`", name.name),
        name.span,
    )
    .with_label("and a package can't put another in its place")
    .with_note("whoever opened the package would get this one for the one they know: give it a name of its own, or leave out `public` to keep it to the package")
}

/// C0328: a block says that a type implements an interface, and neither is its package's
/// (decision 0145). Two packages could say it, each its own way.
fn neither(
    n: &crate::project::Names,
    ty: &str,
    of: Option<usize>,
    interface: &str,
    theirs: Option<usize>,
    at: Span,
) -> Diagnostic {
    let whose = |of: Option<usize>| match of {
        None => "the library's".to_string(),
        Some(0) => "the program's".to_string(),
        Some(p) => format!("the package `{}`'s", n.package_name(p)),
    };
    let (ty, interface) = (crate::project::short(ty), crate::project::short(interface));
    Diagnostic::error(
        "C0328",
        format!("`{ty}` can't be made `{interface}` here"),
        at,
    )
    .with_label(format!(
        "`{ty}` is {}, and `{interface}` is {}",
        whose(of),
        whose(theirs)
    ))
    .with_note(format!(
        "only the package that has the type or the interface says so, or two could, each in its own way: put the `{ty}` in a record of your own, and make that `{interface}`"
    ))
}

/// Every name a type has something by: its members and its cases.
fn every_name(def: &TypeDef) -> HashSet<String> {
    let cases = def.cases.iter().map(|c| c.name.clone());
    names_of(def).into_iter().chain(cases).collect()
}

/// The members of a block by which a package, or the program, extends a type that isn't its
/// own, on their own. `has` says whether the type has one by a name already; `whose` is the
/// number of the package that extends it, and whether the type is the library's; `taken` is
/// what the package gave it before.
#[allow(clippy::too_many_arguments)]
fn given_apart(
    def: &TypeDef,
    x: &ast::ExtendDecl,
    r: &Resolver,
    generics: &[String],
    has: &dyn Fn(&str) -> bool,
    (here, library_s): (usize, bool),
    taken: &mut HashSet<String>,
    diags: &mut Vec<Diagnostic>,
) -> TypeDef {
    let owner = crate::project::short(&def.name);
    for item in &x.members {
        let Some(id) = member_name(item) else {
            continue;
        };
        // Every value has these, and the language calls them itself: only the package that has
        // the type says what they do, or the program of a type of the library's that has none.
        let had = has(&id.name);
        let every = super::stdlib::EVERY.contains(&id.name.as_str());
        if every && (had || here != 0 || !library_s) {
            diags.push(kept_member(owner, id, had));
            continue;
        }
        if !had {
            continue;
        }
        if here != 0 && library_s && item.public && !super::packages::later(&def.name, &id.name) {
            diags.push(in_its_place(owner, id));
        } else {
            diags.push(hides(owner, id, library_s));
        }
    }
    let mut block = TypeDef {
        name: def.name.clone(),
        kind: def.kind,
        generics: def.generics.clone(),
        fields: Vec::new(),
        cases: Vec::new(),
        methods: Vec::new(),
        properties: Vec::new(),
        ctor: None,
        implements: Vec::new(),
        span: def.span,
        private_members: HashMap::new(),
        opaque: false,
        places: Places::default(),
        own: HashSet::new(),
        apart: Default::default(),
    };
    members(r, &x.members, generics, &mut block, taken, diags);
    block
}

/// The names of a type's fields, properties and methods, which share one space.
fn names_of(def: &TypeDef) -> HashSet<String> {
    let fields = def.fields.iter().map(|f| f.name.clone());
    let properties = def.properties.iter().map(|(n, _)| n.clone());
    let methods = def.methods.iter().map(|m| m.name.clone());
    fields.chain(properties).chain(methods).collect()
}

fn twice(owner: &str, name: &ast::Ident) -> Diagnostic {
    Diagnostic::error(
        "C0211",
        format!("`{owner}.{}` is declared twice", name.name),
        name.span,
    )
    .with_label("second declaration")
}

/// Names the language keeps for itself, which a function or a type can't take.
const KEPT: &[&str] = &["Some", "None", "Ok", "Err", "panic"];

fn kept(name: &ast::Ident) -> Option<Diagnostic> {
    let word = name.name.as_str();
    (KEPT.contains(&word) || PRIMITIVE_NAMES.contains(&word)).then(|| {
        Diagnostic::error(
            "C0111",
            format!("`{}` is the language's own name", name.name),
            name.span,
        )
        .with_label("choose another name")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions() {
        assert_eq!(suggest("Shpae", ["Shape", "Point"]), Some("Shape".into()));
        assert_eq!(suggest("strng", ["string", "int"]), Some("string".into()));
        assert_eq!(suggest("Banana", ["Shape", "Point"]), None);
    }
}

#[cfg(test)]
mod wire_tests {
    use super::{camel, loose};

    /// A field's name in JSON, and what a client's spelling of it is matched by: the
    /// loader matches with the same rule (`looseName` in `loader.mjs`), and the corpus's
    /// `std-json` program holds the two together.
    #[test]
    fn a_fields_name_in_json() {
        for (name, want) in [
            ("FullName", "fullName"),
            ("Id", "id"),
            ("ID", "id"),
            ("HTTPStatus", "httpStatus"),
            ("XMLHttpRequest", "xmlHttpRequest"),
            ("X", "x"),
            ("full_name", "full_name"),
            ("already", "already"),
            ("IOStream2", "ioStream2"),
        ] {
            assert_eq!(camel(name), want, "{name}");
        }
        for (a, b) in [
            ("full_name", "FullName"),
            ("FULL-NAME", "fullName"),
            ("userId", "User_Id"),
        ] {
            assert_eq!(loose(a), loose(b), "{a} and {b}");
        }
        assert_ne!(loose("user"), loose("users"));
    }
}
