//! What the parser makes of SQL text. Only what Cairn's checker accepts has a form here.

/// Tokens `from..to` of the text. Token numbers rather than offsets, so that the text of an
/// expression can be compared with another's, and cut from the SQL that is written out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Span {
    pub from: u32,
    pub to: u32,
}

#[derive(Clone, Debug)]
pub struct Name {
    /// As written, without its quotes.
    pub text: String,
    pub span: Span,
}

/// The types a `strict` table may have, but for `blob` and `any`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SqlType {
    Integer,
    Real,
    Text,
}

impl SqlType {
    pub fn as_str(self) -> &'static str {
        match self {
            SqlType::Integer => "integer",
            SqlType::Real => "real",
            SqlType::Text => "text",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bin {
    Or,
    And,
    /// `=` and `==`.
    Eq,
    NotEq,
    Is,
    IsNot,
    /// `<`, `<=`, `>` and `>=`.
    Order,
    /// `&`, `|`, `<<` and `>>`.
    Bits,
    /// `+`, `-` and `*`.
    Arith,
    Div,
    Rem,
    Concat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Un {
    Not,
    /// `-` and `+`.
    Sign,
    /// `~`.
    BitNot,
    Collate,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Column(Option<Name>, Name),
    Integer(i64),
    Real(f64),
    Text(String),
    Null,
    Bool,
    /// The number of the `{...}`, from 0.
    Hole(u32),
    Unary(Un, Box<Expr>),
    /// With the operator's own place, for the fix that makes `=` null-safe.
    Binary(Bin, Span, Box<Expr>, Box<Expr>),
    Between(Box<[Expr; 3]>),
    InList(Box<Expr>, Vec<Expr>),
    InSelect(Box<Expr>, Box<Select>),
    /// `in {list}`.
    InHole(Box<Expr>, u32),
    Like(Box<[Expr; 2]>),
    Case {
        base: Option<Box<Expr>>,
        /// `when`, `then`.
        whens: Vec<(Expr, Expr)>,
        otherwise: Option<Box<Expr>>,
    },
    Cast(Box<Expr>, SqlType),
    Call(Box<Call>),
    Exists(Box<Select>),
    Subquery(Box<Select>),
}

#[derive(Clone, Debug)]
pub struct Call {
    pub name: Name,
    pub distinct: bool,
    /// `count(*)`.
    pub star: bool,
    pub args: Vec<Expr>,
    pub filter: Option<Expr>,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
    /// Levels of nesting below and including this one. The parser refuses more than
    /// `MAX_HEIGHT`, so whatever walks an expression can recurse.
    pub height: u16,
    /// Whether it has an aggregate of its own query (not of a subquery in it).
    pub aggregate: bool,
}

impl Expr {
    pub fn new(kind: ExprKind, span: Span) -> Expr {
        let (mut height, mut aggregate) = (0, false);
        let mut seen = |e: &Expr| {
            height = height.max(e.height);
            aggregate |= e.aggregate;
        };
        match &kind {
            ExprKind::Unary(_, e) | ExprKind::Cast(e, _) | ExprKind::InHole(e, _) => seen(e),
            ExprKind::Binary(_, _, a, b) => {
                seen(a);
                seen(b);
            }
            ExprKind::Between(es) => es.iter().for_each(&mut seen),
            ExprKind::Like(es) => es.iter().for_each(&mut seen),
            ExprKind::InList(e, es) => {
                seen(e);
                es.iter().for_each(&mut seen);
            }
            ExprKind::Case {
                base,
                whens,
                otherwise,
            } => {
                base.iter().for_each(|e| seen(e));
                for (when, then) in whens {
                    seen(when);
                    seen(then);
                }
                otherwise.iter().for_each(|e| seen(e));
            }
            ExprKind::Call(call) => {
                call.args.iter().for_each(&mut seen);
                call.filter.iter().for_each(&mut seen);
                aggregate |= super::functions::is_aggregate(&call.name.text, call.args.len());
            }
            ExprKind::InSelect(e, select) => {
                seen(e);
                height = height.max(select.height);
            }
            ExprKind::Exists(select) | ExprKind::Subquery(select) => height = select.height,
            _ => {}
        }
        Expr {
            kind,
            span,
            height: height.saturating_add(1),
            aggregate,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Select {
    pub with: Vec<With>,
    /// One, or several joined by `union`, `union all`, `intersect` or `except`.
    pub cores: Vec<Core>,
    pub order: Vec<Expr>,
    pub limit: Option<Expr>,
    pub offset: Option<Expr>,
    pub span: Span,
    pub height: u16,
}

#[derive(Clone, Debug)]
pub struct With {
    pub name: Name,
    pub columns: Vec<Name>,
    pub select: Select,
}

#[derive(Clone, Debug)]
pub struct Core {
    pub items: Vec<Item>,
    pub from: Vec<From>,
    pub filter: Option<Expr>,
    pub group: Vec<Expr>,
    pub having: Option<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum Item {
    Star(Span),
    TableStar(Name),
    /// The span is the whole expression's with its brackets: what SQLite calls the column
    /// when it has no other name.
    Expr(Expr, Option<Name>, Span),
}

#[derive(Clone, Debug)]
pub struct From {
    pub source: Source,
    pub alias: Option<Name>,
    pub left: bool,
    pub on: Option<Expr>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum Source {
    Table(Name),
    Select(Box<Select>),
}

#[derive(Clone, Debug)]
pub enum Statement {
    Select(Box<Select>),
    Insert(Box<Insert>),
    Update(Box<Update>),
    Delete(Box<Delete>),
}

/// The table an `insert`, `update` or `delete` changes.
#[derive(Clone, Debug)]
pub struct Target {
    pub table: Name,
    pub alias: Option<Name>,
}

#[derive(Clone, Debug)]
pub struct Insert {
    pub with: Vec<With>,
    pub target: Target,
    /// `None`: every column, in order.
    pub columns: Option<Vec<Name>>,
    pub rows: Rows,
    pub conflict: Option<Conflict>,
    pub returning: Vec<Item>,
}

#[derive(Clone, Debug)]
pub enum Rows {
    Values(Vec<(Vec<Expr>, Span)>),
    Select(Box<Select>),
    /// `default values`.
    Defaults,
}

#[derive(Clone, Debug)]
pub struct Conflict {
    pub columns: Vec<Name>,
    pub span: Span,
    /// Empty for `do nothing`.
    pub set: Vec<(Name, Expr)>,
    pub filter: Option<Expr>,
}

#[derive(Clone, Debug)]
pub struct Update {
    pub with: Vec<With>,
    pub target: Target,
    pub set: Vec<(Name, Expr)>,
    pub filter: Option<Expr>,
    pub returning: Vec<Item>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Delete {
    pub with: Vec<With>,
    pub target: Target,
    pub filter: Option<Expr>,
    pub returning: Vec<Item>,
    pub span: Span,
}

/// A step of a migration.
#[derive(Clone, Debug)]
pub enum Step {
    CreateTable(CreateTable),
    CreateIndex(CreateIndex),
    DropTable(Name),
    DropIndex(Name),
    RenameTable(Name, Name),
    AddColumn(Name, ColumnDef),
    RenameColumn(Name, Name, Name),
    DropColumn(Name, Name),
    Change(Statement),
}

#[derive(Clone, Debug)]
pub struct CreateTable {
    pub name: Name,
    pub columns: Vec<ColumnDef>,
    pub constraints: Vec<TableConstraint>,
    pub without_rowid: bool,
}

#[derive(Clone, Debug)]
pub struct ColumnDef {
    pub name: Name,
    pub ty: SqlType,
    /// Written `integer`, not `int`: with `primary key` it is then numbered by SQLite.
    pub spelled_integer: bool,
    pub primary: Option<Span>,
    pub autoincrement: Option<Span>,
    pub not_null: bool,
    pub unique: Option<Span>,
    pub default: Option<Expr>,
    pub checks: Vec<Expr>,
    pub references: Vec<References>,
    pub collate: Option<String>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum TableConstraint {
    Primary(Vec<Name>, Span),
    Unique(Vec<Name>),
    Check(Expr),
    Foreign(Vec<Name>, References),
}

/// What happens to a row when the row it refers to is deleted, or its key changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnChange {
    NoAction,
    Restrict,
    SetNull,
    SetDefault,
    Cascade,
}

#[derive(Clone, Debug)]
pub struct References {
    pub table: Name,
    /// Empty: the table's primary key.
    pub columns: Vec<Name>,
    pub on_delete: OnChange,
    pub on_update: OnChange,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct CreateIndex {
    pub name: Name,
    pub table: Name,
    pub unique: bool,
    pub columns: Vec<Expr>,
    pub filter: Option<Expr>,
}
