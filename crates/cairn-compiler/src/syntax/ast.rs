//! The syntax tree. It mirrors the source closely; name resolution and types come later (M2).

use crate::diag::Span;

#[derive(Clone, Debug, PartialEq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

/// A dotted name: `Std.Ai`, `Json.Number`.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub segments: Vec<Ident>,
    pub span: Span,
}

impl std::fmt::Display for Path {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, seg) in self.segments.iter().enumerate() {
            if i > 0 {
                f.write_str(".")?;
            }
            f.write_str(&seg.name)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    pub decls: Vec<TopDecl>,
}

/// Syntax trees can be up to about 10,000 levels deep (see the parser's limits), and Rust
/// drops them recursively. A big file is freed on the compiler's large-stack thread, so
/// dropping it can't overflow a small one (a test thread, or an editor's worker).
impl Drop for File {
    fn drop(&mut self) {
        if !self.decls.is_empty() {
            let decls = std::mem::take(&mut self.decls);
            crate::with_big_stack(move || drop(decls));
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TopDecl {
    /// `using Std.Ai;`
    Using(Path, Span),
    /// `uses Net, Llm;` at the top of an entry file.
    Uses(Vec<Ident>, Span),
    /// `capability Tracker.Search : Tool;`: a capability the project declares, a narrower
    /// one of the language's (decision 0093).
    Capability(CapabilityDecl),
    Item(Item),
    /// A top-level statement in an entry file.
    Stmt(Stmt),
}

/// `capability Tracker.Search : Tool;` (decision 0093): `name` has two parts or more, and
/// `parent` is the capability of the language it is a narrower one of. Each is one `Ident`
/// whose name holds the dots, as a `uses` clause's names do.
#[derive(Clone, Debug, PartialEq)]
pub struct CapabilityDecl {
    pub name: Ident,
    pub parent: Ident,
    /// Offered to other packages (decision 0146).
    pub public: bool,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Attribute {
    pub path: Path,
    pub args: Vec<Arg>,
    pub span: Span,
    /// What to take out of the text for the declaration to be without it: its brackets and
    /// the space after them, or the comma that parts it from another.
    pub whole: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub attrs: Vec<Attribute>,
    pub doc: Option<String>,
    /// Written `public`: other packages can use it (decision 0039).
    pub public: bool,
    /// Written `private`: only the file it is in can use it.
    pub private: bool,
    /// Written `opaque` (a record, an enum or a class): outside its file, what it is made
    /// of doesn't exist (decision 0040).
    pub opaque: bool,
    pub is_static: bool,
    pub kind: ItemKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ItemKind {
    Function(FnDecl),
    /// `extern` functions: a signature bound to JavaScript, no body.
    Extern(FnDecl),
    Record(RecordDecl),
    Class(ClassDecl),
    Enum(EnumDecl),
    Interface(InterfaceDecl),
    Extend(ExtendDecl),
    Test(TestDecl),
    Eval(EvalDecl),
    /// Class members.
    Field(FieldDecl),
    Property(PropertyDecl),
    Constructor(CtorDecl),
}

#[derive(Clone, Debug, PartialEq)]
pub struct GenericParam {
    pub name: Ident,
}

/// `where T : Comparable<T>, Display`
#[derive(Clone, Debug, PartialEq)]
pub struct WhereClause {
    pub param: Ident,
    pub bounds: Vec<Type>,
    /// From the end of what is before it to its own end.
    pub whole: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FnDecl {
    pub is_async: bool,
    pub ret: Type,
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub params: Vec<Param>,
    /// Just past the `)` of the parameters: where a `uses` clause goes.
    pub params_end: u32,
    /// The capabilities it declares. One with a dot (`Db.Read`) is one name.
    pub uses: Vec<Ident>,
    pub where_clauses: Vec<WhereClause>,
    pub body: Option<FnBody>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FnBody {
    /// `=> expr;`
    Expr(Expr),
    Block(Block),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub attrs: Vec<Attribute>,
    pub doc: Option<String>,
    /// `None` only for lambda parameters whose type is inferred.
    pub ty: Option<Type>,
    pub name: Ident,
    pub default: Option<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RecordDecl {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub params: Vec<Param>,
    pub implements: Vec<Type>,
    pub members: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClassDecl {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub implements: Vec<Type>,
    pub members: Vec<Item>,
    /// Written `extern class`: a handle on a JavaScript object, whose members are
    /// `extern` methods (decision 0085).
    pub is_extern: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnumCase {
    /// `[Deprecated(use: "Closed")] Done`: attributes written before the case.
    pub attrs: Vec<Attribute>,
    pub doc: Option<String>,
    pub name: Ident,
    /// `None` for a case without data.
    pub params: Option<Vec<Param>>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnumDecl {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub implements: Vec<Type>,
    pub cases: Vec<EnumCase>,
    pub members: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InterfaceDecl {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub members: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExtendDecl {
    pub target: Type,
    pub implements: Vec<Type>,
    pub members: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TestDecl {
    pub name: String,
    pub body: Block,
}

/// `eval "name" foreach (row in source) { ... }`
#[derive(Clone, Debug, PartialEq)]
pub struct EvalDecl {
    pub name: String,
    pub pat: Pattern,
    pub source: Expr,
    pub body: Block,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldDecl {
    pub ty: Type,
    pub name: Ident,
    pub init: Option<Expr>,
}

/// `public int Count => items.Count;`
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyDecl {
    pub ty: Type,
    pub name: Ident,
    pub body: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CtorDecl {
    pub name: Ident,
    pub params: Vec<Param>,
    pub body: Block,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Type {
    pub kind: TypeKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeKind {
    /// `int`, `List<T>`, `Func<string, Task<Order>> uses Net`
    Named {
        path: Path,
        args: Vec<Type>,
        uses: Vec<Ident>,
    },
    /// `(int, int)`
    Tuple(Vec<Type>),
    /// `T?`, shorthand for `Option<T>`
    Optional(Box<Type>),
    /// Not said, where it had to be: a diagnostic was already reported (`function f(a)`).
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    /// The final expression without a semicolon: the block's value.
    pub tail: Option<Box<Expr>>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StmtKind {
    /// `let` (immutable) or `var` (mutable)
    Let {
        mutable: bool,
        /// Written `public` or `private`, which only a top-level `let` can be: a
        /// constant of its namespace (decision 0039).
        public: bool,
        private: bool,
        /// `using let`: a buffer that's freed when the block ends.
        scoped: bool,
        pat: Pattern,
        ty: Option<Type>,
        init: Option<Expr>,
        /// `let Some(user) = Find(id) else { return ...; };`: what runs when the pattern
        /// doesn't match, which has to leave (decision 0056).
        otherwise: Option<Box<Block>>,
    },
    /// An expression used as a statement. `semi` records whether it ended with `;`.
    Expr {
        expr: Expr,
        semi: bool,
    },
    Item(Box<Item>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arg {
    pub name: Option<Ident>,
    pub value: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Lit {
    Int {
        text: String,
        suffix: Option<char>,
    },
    Float {
        text: String,
        suffix: Option<char>,
    },
    Bool(bool),
    Str(Vec<StrSegment>),
    /// `()`
    Unit,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StrSegment {
    Text(String),
    /// Half of a surrogate pair, written `\u{d83d}` (decision 0042).
    Half(u16),
    Expr {
        expr: Box<Expr>,
        format: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    And,
    Or,
    /// `??`
    Coalesce,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignOp {
    Set,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MatchArm {
    pub pat: Pattern,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Lit(Lit),
    Name(Ident),
    This,
    /// `a.b`
    Field {
        base: Box<Expr>,
        name: Ident,
    },
    /// `a?.b`
    OptField {
        base: Box<Expr>,
        name: Ident,
        /// The `?.` token, so a fix can replace it.
        op: Span,
    },
    /// Explicit type arguments: `Llm.Ask<Review>`, `Stack<string>`.
    Generic {
        base: Box<Expr>,
        args: Vec<Type>,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Arg>,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    /// Statement-only (spec chapter 1); the checker rejects it in value positions.
    Assign {
        op: AssignOp,
        target: Box<Expr>,
        value: Box<Expr>,
    },
    /// `i++` / `i--`, statement-only.
    IncDec {
        target: Box<Expr>,
        inc: bool,
    },
    /// Postfix `?`: return early on `Err` or `None`.
    Try(Box<Expr>),
    Await(Box<Expr>),
    If {
        cond: Box<Expr>,
        then: Box<Expr>,
        otherwise: Option<Box<Expr>>,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
    },
    Block(Block),
    While {
        cond: Box<Expr>,
        body: Box<Expr>,
    },
    For {
        init: Option<Box<Stmt>>,
        cond: Option<Box<Expr>>,
        step: Option<Box<Expr>>,
        body: Box<Expr>,
    },
    Foreach {
        is_await: bool,
        pat: Pattern,
        iter: Box<Expr>,
        body: Box<Expr>,
    },
    Return(Option<Box<Expr>>),
    /// `yield item;`: a stream's next item (decision 0060).
    Yield(Box<Expr>),
    Break,
    Continue,
    Lambda {
        params: Vec<Param>,
        body: Box<Expr>,
    },
    List(Vec<Expr>),
    Map(Vec<(Expr, Expr)>),
    Tuple(Vec<Expr>),
    Range {
        start: Option<Box<Expr>>,
        end: Option<Box<Expr>>,
        inclusive: bool,
    },
    /// `expr is Pattern`
    Is {
        expr: Box<Expr>,
        pat: Pattern,
    },
    /// `p with { X = 0.0 }`
    With {
        base: Box<Expr>,
        fields: Vec<(Ident, Expr)>,
    },
    /// Parsing failed here; a diagnostic was already reported.
    Error,
}

impl ExprKind {
    /// Expressions that end in a block don't need a `;` when used as statements.
    pub fn is_block_like(&self) -> bool {
        match self {
            ExprKind::Block(_)
            | ExprKind::Match { .. }
            | ExprKind::While { .. }
            | ExprKind::For { .. }
            | ExprKind::Foreach { .. } => true,
            ExprKind::If {
                then, otherwise, ..
            } => match otherwise {
                Some(e) => e.kind.is_block_like(),
                None => then.kind.is_block_like(),
            },
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub kind: PatternKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PatternKind {
    /// `_`
    Wild,
    Lit(Lit),
    /// A single name: a binding, or an enum case without data such as `None`
    /// (decided during name resolution).
    Name(Ident),
    /// `Some(x)`, `Json.Number(n)`, `Shape.Empty`
    Case {
        path: Path,
        args: Option<Vec<Pattern>>,
    },
    Tuple(Vec<Pattern>),
    /// `[]`, `[first, ..]`, `[.., last]`, `[a, b]`: a list of exactly these, or with `..`
    /// (at `rest`, the number of patterns before it) at least these, first and last
    /// (decision 0056). `..` binds nothing.
    List {
        items: Vec<Pattern>,
        rest: Option<usize>,
    },
}
