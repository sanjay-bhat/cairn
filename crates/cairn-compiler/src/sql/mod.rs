//! SQL for `Std.Db` (spec chapter 8, decisions 0043 and 0113): the schema a project's
//! migrations make, and each query checked against it. SQLite's dialect.
//!
//! Nothing here reaches a database. What is promised of an accepted query: SQLite prepares
//! it; it reads or writes the tables it says and no others, but for those a foreign key
//! leads to; and its rows have the types and the nulls it says. `scripts/test-sql.mjs` holds
//! it to that against the real SQLite. What isn't understood is refused, never guessed.
//!
//! Three things no check of the text can rule out, so whoever reads the rows must look:
//! a whole number too large for 64 bits becomes a real one; adding or multiplying infinities
//! gives null; and a `real` column may hold a value stored as a whole number, which is the
//! number it says (`coalesce(price, 0)`).

mod ast;
mod check;
mod ddl;
mod expr;
mod functions;
mod lexer;
mod looks;
mod owner;
mod parse_expr;
mod parser;
mod schema;
mod select;

pub use ast::{OnChange, SqlType};
pub use functions::names as functions;
pub use looks::Looks;
pub use owner::{Filter, Owner, Reach, Tie};
pub use parser::reserved_words;
pub use schema::{Column as TableColumn, ForeignKey, Index, Migration, Schema, Table};

use ast::Span;
use lexer::HOLE;
use std::ops::Range;

/// The longest query, and the longest migration, in bytes.
pub const MAX_QUERY: usize = 64 * 1024;
pub const MAX_MIGRATION: usize = 1024 * 1024;
/// How deeply SQL may nest, as it is read and as a tree. SQLite's own limit is 1,000.
const MAX_NESTING: usize = 100;
pub const MAX_HEIGHT: u16 = 200;
/// Tables one statement may read. SQLite joins at most 64.
const MAX_SOURCES: usize = 60;
/// Arguments, `group by` terms, and `select`s in one statement.
pub const MAX_LIST: usize = 64;
/// Values one statement may take.
pub const MAX_PARAMS: usize = 1000;
/// Columns of a table, and of a query's rows.
pub const MAX_COLUMNS: usize = 500;
const MAX_TABLES: usize = 1000;
const MAX_INDEXES: usize = 2000;
/// After this many errors in one query or migration, the rest are left for the next check.
const MAX_ERRORS: usize = 20;

/// A place in what was given: of a query, bytes of its part `part`; of a migration, whose
/// `part` is 0, bytes of its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct At {
    pub part: usize,
    pub range: Range<usize>,
}

impl At {
    fn new(start: usize, end: usize) -> At {
        At {
            part: 0,
            range: start..end,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SqlError {
    pub at: At,
    pub message: String,
    /// Short text for under the place. May be empty.
    pub label: String,
    pub help: Option<String>,
    /// Text to put in a place. A guess, never certain.
    pub fix: Option<(At, String)>,
}

/// An error on its way out: boxed, so that every step of the parser isn't as big as one.
type Fault = Box<SqlError>;

impl SqlError {
    fn new(at: At, message: impl Into<String>) -> Fault {
        Box::new(SqlError {
            at,
            message: message.into(),
            label: String::new(),
            help: None,
            fix: None,
        })
    }

    fn label(mut self: Box<Self>, label: impl Into<String>) -> Fault {
        self.label = label.into();
        self
    }

    fn help(mut self: Box<Self>, help: impl Into<String>) -> Fault {
        self.help = Some(help.into());
        self
    }

    fn fix(mut self: Box<Self>, at: At, text: impl Into<String>) -> Fault {
        self.fix = Some((at, text.into()));
        self
    }
}

/// A query's literal: its text, and a `Hole` for each `{...}`, in order.
#[derive(Clone, Copy, Debug)]
pub enum Part<'a> {
    Text(&'a str),
    Hole,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Read,
    Write,
}

/// What one `{...}` has to be. They are in the order of the holes: `params[0]` is `?1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    pub ty: SqlType,
    /// Whether an optional value may stand here. Where it may not, a null would make a
    /// comparison never true, or be refused by the table.
    pub nullable: bool,
    /// After `in`: a list, bound as one JSON text.
    pub list: bool,
    /// The operator this is compared with, and what to write in its place for a value that
    /// can be null: `is` for `=`, `is not` for `<>`.
    pub null_safe: Option<(At, &'static str)>,
    /// Straight in a date function, which counts seconds, or days without `'unixepoch'`: the
    /// function, and whether it was told that. An `Instant` is milliseconds.
    pub date: Option<(&'static str, bool)>,
}

/// A column of the rows a query gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// The name SQLite gives it.
    pub name: String,
    /// Whether that is a real name, and not the text of the expression.
    pub named: bool,
    pub ty: SqlType,
    pub nullable: bool,
    /// Where it is selected.
    pub at: At,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    /// One line, no comments, `?1` for the first hole and
    /// `(select value from json_each(?1))` for a list.
    pub sql: String,
    pub kind: Kind,
    /// `select`, `insert`, `update` or `delete`, whatever `with` it begins with.
    pub does: &'static str,
    pub params: Vec<Param>,
    pub columns: Vec<Column>,
    /// Each table the statement names, by name, with the most it does to it. A foreign key's
    /// `cascade` can change others.
    pub tables: Vec<(String, Kind)>,
    /// Each table with an owner that it names, and the `{...}` that say whose rows are meant.
    pub owned: Vec<Tie>,
    /// What each part of it looks for, for `cairn db plans`.
    pub looks: Vec<Looks>,
}

/// What a migration that was accepted takes from the rows a database has, by the names its
/// tables and columns have before it: whoever approves it knows them by those, whatever it
/// calls them on its way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Losses {
    /// What its `-- destroys: ...` comments name. None is needed for what follows.
    pub destroys: Vec<String>,
    /// The tables it deletes rows of, and those whose rows it writes over. A table it makes
    /// itself is neither: nothing was in it.
    pub deletes: Vec<String>,
    pub updates: Vec<String>,
}

pub fn losses(text: &str) -> Losses {
    let mut out = Losses::default();
    let Ok(lx) = lexer::lex(text) else {
        return out;
    };
    for name in &lx.destroys {
        if !name.is_empty() && !out.destroys.contains(name) {
            out.destroys.push(name.clone());
        }
    }
    let small = |n: &ast::Name| n.text.to_ascii_lowercase();
    let mut names = Names::default();
    let mut parser = parser::Parser::new(&lx);
    while let Ok(Some(step)) = parser.step() {
        use ast::{Statement, Step};
        let (of, table) = match &step {
            Step::Change(Statement::Delete(d)) => (&mut out.deletes, &d.target.table),
            Step::Change(Statement::Update(u)) => (&mut out.updates, &u.target.table),
            // `on conflict ... do update` writes over a row that is there.
            Step::Change(Statement::Insert(i))
                if i.conflict.as_ref().is_some_and(|c| !c.set.is_empty()) =>
            {
                (&mut out.updates, &i.target.table)
            }
            Step::CreateTable(t) => {
                names.of(&small(&t.name)).before = None;
                continue;
            }
            Step::RenameTable(from, to) => {
                let to = small(to);
                names.of(&small(from)).now = to;
                continue;
            }
            Step::RenameColumn(table, from, to) => {
                let (from, to) = (small(from), small(to));
                let columns = &mut names.of(&small(table)).columns;
                match columns.iter_mut().find(|(now, _)| *now == from) {
                    Some((now, _)) => *now = to,
                    None => columns.push((to, from)),
                }
                continue;
            }
            // Each is named in a comment, by the name it has when it goes.
            Step::DropTable(table) => {
                let now = small(table);
                if let Some(before) = names.of(&now).before.clone() {
                    renamed(&mut out.destroys, &now, before);
                }
                names.0.retain(|t| t.now != now);
                continue;
            }
            Step::DropColumn(table, column) => {
                let (now, column) = (small(table), small(column));
                let known = names.of(&now);
                let first = known.columns.iter().find(|(now, _)| *now == column);
                let first = first.map_or(&column, |(_, first)| first);
                if let Some(before) = &known.before {
                    let before = format!("{before}.{first}");
                    renamed(&mut out.destroys, &format!("{now}.{column}"), before);
                }
                continue;
            }
            _ => continue,
        };
        // Nothing was in a table it made itself.
        if let Some(before) = &names.of(&small(table)).before {
            if !of.contains(before) {
                of.push(before.clone());
            }
        }
    }
    out
}

/// In the list of what a migration destroys, the name a thing had before it for the one it
/// has when it goes.
fn renamed(destroys: &mut Vec<String>, now: &str, before: String) {
    if now == before {
        return;
    }
    let known = destroys.contains(&before);
    match destroys.iter().position(|d| d == now) {
        Some(at) if known => drop(destroys.remove(at)),
        Some(at) => destroys[at] = before,
        None if known => {}
        None => destroys.push(before),
    }
}

/// The tables a migration has named so far: what each is called at this point of it, what it
/// was called before, and its columns that were given other names.
#[derive(Default)]
struct Names(Vec<Known>);

struct Known {
    now: String,
    /// `None` for a table the migration made.
    before: Option<String>,
    /// Each as it is called now, and before.
    columns: Vec<(String, String)>,
}

impl Names {
    fn of(&mut self, now: &str) -> &mut Known {
        let at = self.0.iter().position(|t| t.now == now);
        let at = at.unwrap_or_else(|| {
            self.0.push(Known {
                now: now.to_string(),
                before: Some(now.to_string()),
                columns: Vec::new(),
            });
            self.0.len() - 1
        });
        &mut self.0[at]
    }
}

/// Checks one query, and writes the SQL the host prepares.
pub fn check_query(schema: &Schema, parts: &[Part]) -> Result<Checked, Vec<SqlError>> {
    // The parts become one text, with one byte for each hole, and errors are given their
    // part again on the way out.
    let mut text = String::new();
    let mut starts = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        starts.push(text.len());
        match part {
            Part::Hole => text.push(HOLE as char),
            Part::Text(t) => {
                if let Some(at) = t.bytes().position(|b| b == HOLE) {
                    let mut e = SqlError::new(At::new(at, at + 1), "SQL can't hold a zero byte");
                    e.at.part = i;
                    return Err(vec![*e]);
                }
                text.push_str(t);
            }
        }
    }
    let holes = parts.iter().filter(|p| matches!(p, Part::Hole)).count();
    let checked = if text.len() > MAX_QUERY {
        Err(vec![*SqlError::new(
            At::new(0, 0),
            format!("this query is over {} KB", MAX_QUERY / 1024),
        )])
    } else if holes > MAX_PARAMS {
        Err(vec![*SqlError::new(
            At::new(0, 0),
            format!("this query takes over {MAX_PARAMS} values"),
        )
        .help(
            "Pass a list after `in`, or insert the rows in several statements.",
        )])
    } else {
        check_text(schema, &text)
    };
    let place = |at: &mut At| {
        let part = starts.partition_point(|s| *s <= at.range.start).max(1) - 1;
        let start = starts.get(part).copied().unwrap_or(0);
        let len = match parts.get(part) {
            Some(Part::Text(t)) => t.len(),
            _ => 0,
        };
        // A place that runs over several parts is cut to the first.
        at.part = part;
        at.range = (at.range.start - start).min(len)..(at.range.end - start).min(len);
    };
    match checked {
        Ok(mut checked) => {
            for param in &mut checked.params {
                param.null_safe.iter_mut().for_each(|(at, _)| place(at));
            }
            checked.columns.iter_mut().for_each(|c| place(&mut c.at));
            checked.owned.iter_mut().for_each(|t| place(&mut t.at));
            Ok(checked)
        }
        Err(mut errors) => {
            for e in &mut errors {
                place(&mut e.at);
                e.fix.iter_mut().for_each(|(at, _)| place(at));
            }
            Err(errors)
        }
    }
}

fn check_text(schema: &Schema, text: &str) -> Result<Checked, Vec<SqlError>> {
    let lx = lexer::lex(text).map_err(|e| vec![*e])?;
    let mut parser = parser::Parser::new(&lx);
    let statement = parser.query().map_err(|e| vec![*e])?;
    let mut end = parser.i;
    if end > 0 && lx.slice(end - 1) == ";" {
        end -= 1;
    }
    let holes = lx.tokens.iter().filter(|t| t.kind == lexer::T::Hole);
    let mut checker = check::Checker::new(schema, &lx, holes.count());
    let columns = checker.statement(&statement);
    let looks = looks::looks(&statement);
    let (kind, does) = match statement {
        ast::Statement::Select(_) => (Kind::Read, "select"),
        ast::Statement::Insert(_) => (Kind::Write, "insert"),
        ast::Statement::Update(_) => (Kind::Write, "update"),
        ast::Statement::Delete(_) => (Kind::Write, "delete"),
    };
    let owned = std::mem::take(&mut checker.owed);
    let limits = std::mem::take(&mut checker.limits);
    let (params, tables) = checker.finish()?;
    let write = |span: Span| {
        lx.write(span, &limits, &|i| match params.get(i) {
            Some(p) if p.list => format!("(select value from json_each(?{}))", i + 1),
            _ => format!("?{}", i + 1),
        })
    };
    let columns = columns.into_iter().map(|c| Column {
        named: c.name.is_some(),
        name: c.name.unwrap_or_else(|| write(c.span)),
        at: lx.at(c.span),
        ty: c.ty,
        nullable: c.null,
    });
    Ok(Checked {
        columns: columns.collect(),
        sql: write(Span {
            from: 0,
            to: end as u32,
        }),
        kind,
        does,
        params,
        tables,
        owned,
        looks,
    })
}

/// The start of a long name or text, for a message.
fn short(text: &str) -> String {
    match text.char_indices().nth(40) {
        Some((i, _)) => format!("{}...", &text[..i]),
        None => text.to_string(),
    }
}
