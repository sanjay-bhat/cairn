//! `await db.Query<User>($"select id, name from users where id = {id}")` (decision 0113): the
//! SQL of a call of `Std.Db`'s, checked where it is written.
//!
//! What a statement does is worked out here, once, from the text of a string written at the
//! call and from nothing else: a value never becomes part of it. A string that isn't written
//! there has no way in, since a `Sql` is made by this file alone (C0309). The text is held to
//! the tables the project's migrations make (`crate::sql`, C0310), each `{value}` to the type
//! its place wants (C0311), the rows to the record they fill (C0312), and the call to what the
//! statement gives (C0313). The code generator gives the program the statement's number
//! (`codegen/db.rs`).

use super::std_ns;
use super::symbols::{loose, suggest, DefKind};
use super::ty::Ty;
use super::uses::Why;
use super::Checker;
use crate::diag::{Diagnostic, Edit, Span};
use crate::sql::{self, At, Kind, Part, SqlType};
use crate::syntax::ast::{Expr, ExprKind, Lit, StrSegment};
use crate::syntax::lexer::string_places;
use std::collections::HashMap;
use std::sync::Arc;

/// Which of `Db`'s methods takes the SQL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Query,
    First,
    Execute,
}

/// The call whose SQL is about to be checked.
pub(super) struct Asked {
    pub method: Method,
    /// The record written in `Query<User>`.
    pub row: Option<Ty>,
    /// `db.Query`, for a message.
    pub label: String,
    /// What the statement is, once it is known.
    pub kind: Kind,
}

/// A checked statement, as the module lists it (decision 0113, "How the parts meet").
#[derive(Debug, PartialEq)]
pub struct Statement {
    pub sql: String,
    pub does: &'static str,
    pub tables: Vec<String>,
    /// Each hole: the type its value has, and the host's word for one of it.
    pub params: Vec<Value>,
    pub columns: Vec<Filled>,
    /// What each part of it looks for. The module isn't told: `cairn db plans` asks.
    pub looks: Vec<sql::Looks>,
}

#[derive(Debug, PartialEq)]
pub struct Value {
    /// The type of the hole itself, for one that owns rows: its one field, of type `ty`, is
    /// what goes to the database (decision 0129).
    pub whose: Option<Ty>,
    pub ty: Ty,
    pub stored: &'static str,
    pub list: bool,
}

/// A column and the field it fills.
#[derive(Debug, PartialEq)]
pub struct Filled {
    /// The field's name in JSON.
    pub key: String,
    pub stored: &'static str,
    pub optional: bool,
}

/// How the types a database holds read in a message about Cairn's.
fn wants(ty: SqlType) -> &'static str {
    match ty {
        SqlType::Integer => "a `long`, an `int`, a `bool` or an `Instant`",
        SqlType::Real => "a `double`",
        SqlType::Text => "a `string`",
    }
}

/// What SQL holds of each, in words.
fn kind(ty: SqlType) -> &'static str {
    match ty {
        SqlType::Integer => "a whole number",
        SqlType::Real => "a real number",
        SqlType::Text => "text",
    }
}

/// `a, b and c`.
fn listed(names: &[String]) -> String {
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => format!("`{last}`"),
        Some((last, rest)) => format!("`{}` and `{last}`", rest.join("`, `")),
    }
}

impl Checker<'_> {
    /// Whether `t` is `Std.Db`'s `Sql`.
    pub(super) fn is_sql(&self, t: &Ty) -> bool {
        self.is_of_db(t, "Sql")
    }

    /// Whether `t` is `Std.Db`'s `Db`.
    pub(super) fn is_database(&self, t: &Ty) -> bool {
        self.is_of_db(t, "Db")
    }

    fn is_of_db(&self, t: &Ty, name: &str) -> bool {
        let Ty::Named(n, _) = t else { return false };
        self.syms.types.get(n).is_some_and(|d| {
            std_ns::of_span(d.span).is_some_and(|ns| ns.path == "Std.Db") && d.name == name
        })
    }

    /// What one value of `t` is stored as: the host's word, and SQLite's type.
    pub(super) fn stored(&self, t: &Ty) -> Option<(&'static str, SqlType)> {
        Some(match t {
            Ty::Long => ("long", SqlType::Integer),
            Ty::Int => ("int", SqlType::Integer),
            Ty::Bool => ("bool", SqlType::Integer),
            Ty::Double => ("double", SqlType::Real),
            Ty::Str => ("string", SqlType::Text),
            Ty::Named(n, _) => {
                let def = self.syms.types.get(n)?;
                (std_ns::is_std(def.span) && def.name == "Instant")
                    .then_some(("instant", SqlType::Integer))?
            }
            _ => return None,
        })
    }

    /// A call that needs a database, in a program that has none. Said once a file.
    pub(super) fn needs_database(&mut self, label: &str, span: Span) -> bool {
        if self.database.is_some() {
            return true;
        }
        if !std::mem::replace(&mut self.no_database_said, true) {
            let d = Diagnostic::error(
                "C0314",
                format!("`{label}` needs a database, and this program has none"),
                span,
            )
            .with_label("no `[database]` in a `cairn.toml`")
            .with_note("SQL is checked against the tables a project's migrations make: add `[database]` with `dialect = \"sqlite\"` and `file = \"data/app.db\"` to its `cairn.toml`, and the first migration as `db/0001-tables.sql`");
            self.err(d);
        }
        false
    }

    /// The SQL argument `e` of the call `asked`, whose type is always `sql`: what is wrong
    /// with it has been said.
    pub(super) fn sql_argument(&mut self, e: &Expr, sql: &Ty, asked: &mut Asked) -> Ty {
        let ExprKind::Lit(Lit::Str(parts)) = &e.kind else {
            let given = self.value(e, None);
            if given == Ty::Never || given.is_vague() {
                // It never gets there, or what is wrong with it has been said.
                return given;
            }
            let label = &asked.label;
            let d = Diagnostic::error(
                "C0309",
                format!("`{label}` takes its SQL as a string written here, in the call"),
                e.span,
            )
            .with_label("not a string written here")
            .with_note("SQL made while the program runs could hold anything a user typed. A value goes in a `{ }`, and stays a value: `$\"select id, name from users where id = {id}\"`")
            .with_note("for a condition only some calls have, write a statement for each");
            self.err(d);
            return sql.clone();
        };
        self.types.0.insert((e.span.start, e.span.end), sql.clone());
        let holes: Vec<&Expr> = parts
            .iter()
            .filter_map(|p| match p {
                StrSegment::Expr { expr, .. } => Some(&**expr),
                _ => None,
            })
            .collect();
        let Some(checked) = self.sql_checked(e, parts, &asked.label) else {
            for hole in holes {
                self.value(hole, None);
            }
            return sql.clone();
        };
        asked.kind = checked.kind;
        let place = Placed::new(self, e, parts);
        let mut whole = true;
        let mut params = Vec::new();
        let mut given = Vec::new();
        for (hole, param) in holes.into_iter().zip(&checked.params) {
            match self.sql_value(hole, param, &place) {
                Some(v) => {
                    // A value it never gets to is of whatever type is wanted.
                    let t = Some(&v.ty).filter(|t| **t != Ty::Never);
                    given.push((v.whose.as_ref().or(t).cloned(), hole.span));
                    params.push(v);
                }
                None => whole = false,
            }
        }
        if whole {
            let at = |tie: &sql::Tie| place.span(&tie.at);
            self.owned(&checked.owned, &given, &asked.label, at);
        }
        let columns = self.sql_rows(e, &checked, asked, &place);
        if let (true, Some(columns)) = (whole, columns) {
            let statement = Statement {
                sql: checked.sql,
                does: checked.does,
                tables: checked.tables.into_iter().map(|(name, _)| name).collect(),
                params,
                columns,
                looks: checked.looks,
            };
            let at = (e.span.start, e.span.end);
            self.types.5.insert(at, Arc::new(statement));
        }
        sql.clone()
    }

    /// The text of the SQL against the project's tables. `None` once what is wrong was said.
    fn sql_checked(&mut self, e: &Expr, parts: &[StrSegment], label: &str) -> Option<sql::Checked> {
        for p in parts {
            let (at, what) = match p {
                StrSegment::Text(_) | StrSegment::Expr { format: None, .. } => continue,
                StrSegment::Half(_) => (e.span, "SQL can't hold half of a surrogate pair"),
                StrSegment::Expr { expr, .. } => (
                    expr.span,
                    "a value in SQL takes no format: it goes to the database as the value it is, not as text",
                ),
            };
            self.err(Diagnostic::error("C0310", what, at));
            return None;
        }
        if !self.needs_database(label, e.span) {
            return None;
        }
        let schema = self.database?.schema.clone();
        let given: Vec<Part> = parts
            .iter()
            .map(|p| match p {
                StrSegment::Text(t) => Part::Text(t),
                _ => Part::Hole,
            })
            .collect();
        let errors = match sql::check_query(&schema, &given) {
            Ok(checked) => return Some(checked),
            Err(errors) => errors,
        };
        let place = Placed::new(self, e, parts);
        for error in errors {
            let mut d = Diagnostic::error("C0310", error.message, place.span(&error.at));
            if !error.label.is_empty() {
                d = d.with_label(error.label);
            }
            if let Some(help) = error.help {
                d = d.with_note(help);
            }
            if let Some(edit) = error.fix.and_then(|(at, text)| place.edit(&at, text)) {
                d = d.with_fix(format!("write `{}`", edit.replacement.trim()), vec![edit]);
            }
            self.err(d);
        }
        None
    }

    /// One `{value}`: its type against what the SQL wants there.
    fn sql_value(&mut self, hole: &Expr, param: &sql::Param, place: &Placed) -> Option<Value> {
        let one = match param.ty {
            SqlType::Integer => Ty::Long,
            SqlType::Real => Ty::Double,
            SqlType::Text => Ty::Str,
        };
        let hint = match param.list {
            true => Ty::List(Box::new(one)),
            false => one,
        };
        let t = self.value(hole, Some(&hint));
        if t.is_vague() || t.has_unknown() {
            // An error elsewhere, or a `todo()`: nothing is known of it.
            return None;
        }
        if t == Ty::Never {
            let stored = self.stored(&hint).map_or("long", |(word, _)| word);
            return Some(Value {
                whose: None,
                ty: t,
                stored,
                list: param.list,
            });
        }
        let wrong = |what: String| Diagnostic::error("C0311", what, hole.span);
        let wanted = wants(param.ty);
        let (inner, optional) = match &t {
            Ty::Option(x) => ((**x).clone(), true),
            _ => (t.clone(), false),
        };
        let owner = self.owner_type(&inner);
        if owner.is_none() && self.meant_as_owner(&inner, hole.span) {
            return None;
        }
        if let (Some(of), false) = (&owner, param.list) {
            if of.stored.1 == param.ty && !optional {
                return Some(Value {
                    whose: Some(t),
                    ty: of.field.clone(),
                    stored: of.stored.0,
                    list: false,
                });
            }
            if of.stored.1 == param.ty {
                self.err(
                    wrong(format!(
                        "this is `{t}`, and rows are asked for by who owns them"
                    ))
                    .with_label("may be `None`")
                    .with_note("take the value out first, as in `if (x is Some(value)) { ... }`"),
                );
                return None;
            }
        }
        let d = match (&inner, param.list) {
            (Ty::List(x), true) if !optional => match self.stored(x) {
                Some((stored, ty)) if ty == param.ty => {
                    return Some(Value {
                        whose: None,
                        ty: t.clone(),
                        stored,
                        list: true,
                    })
                }
                _ => wrong(format!("a `{t}` can't be compared with this column"))
                    .with_label(format!("a list of {}, one for each value", wanted_plural(param.ty))),
            },
            (_, true) => wrong(format!("`in` takes a list, and this is `{t}`"))
                .with_label(format!("a list of {}", wanted_plural(param.ty)))
                .with_note("one value is compared with `=`, and a list goes after `in` with no brackets: `where id in {ids}`"),
            (Ty::List(_), false) => wrong(format!("a `{t}` can't stand here"))
                .with_label("one value goes here")
                .with_note("a list goes straight after `in`, with no brackets of its own: `where id in {ids}`"),
            _ if param.date.is_some() && self.stored(&inner).is_some_and(|s| s.0 == "instant") => {
                self.sql_date(hole, &t, param)
            }
            _ => match owner.map(|of| of.stored).or_else(|| self.stored(&inner)) {
                Some((stored, ty)) if ty == param.ty && (!optional || param.nullable) => {
                    return Some(Value {
                        whose: None,
                        ty: t.clone(),
                        stored,
                        list: false,
                    })
                }
                Some((_, ty)) if ty == param.ty => self.sql_null(hole, &t, param, place),
                Some(_) => wrong(format!("a `{t}` can't stand here: the SQL wants {}", kind(param.ty)))
                    .with_label(format!("this place takes {wanted}")),
                None => {
                    let d = wrong(format!("a `{t}` can't be stored"))
                        .with_label(format!("this place takes {wanted}"));
                    match inner {
                        Ty::Float => d.with_note("convert it first: `{double(x)}`"),
                        Ty::Byte => d.with_note("convert it first: `{int(x)}`"),
                        _ => d.with_note("a database holds `long`, `int`, `double`, `string`, `bool` and `Instant`; for an enum, store a text or a number you give each case"),
                    }
                }
            },
        };
        self.err(d);
        None
    }

    /// An `Instant` straight in one of SQLite's date functions. They count seconds, and an
    /// `Instant` is stored as milliseconds, so what they gave was nothing (decision 0141).
    fn sql_date(&mut self, hole: &Expr, t: &Ty, param: &sql::Param) -> Diagnostic {
        let (name, told) = param.date.unwrap_or(("date", true));
        let d = Diagnostic::error(
            "C0311",
            format!("`{name}` counts seconds, and an `Instant` is sent as milliseconds"),
            hole.span,
        )
        .with_label(format!("this is `{t}`"));
        let from = (hole.span.end - self.base) as usize;
        let close = self.src[from..].find('}').map(|i| from + i + 1);
        match close {
            Some(at) if told => d.with_certain_fix(
                "divide it by 1000",
                vec![Edit {
                    span: Span::at(at as u32 + self.base),
                    replacement: " / 1000".into(),
                }],
            ),
            _ => d.with_note(format!(
                "divide it, and say that they are seconds: `{name}({{at}} / 1000, 'unixepoch')`"
            )),
        }
    }

    /// An optional value where null can't stand.
    fn sql_null(&mut self, hole: &Expr, t: &Ty, param: &sql::Param, place: &Placed) -> Diagnostic {
        let d = Diagnostic::error(
            "C0311",
            format!("this is `{t}`, and nothing here can be null"),
            hole.span,
        );
        match &param.null_safe {
            Some((at, word)) => {
                let d = d
                    .with_label("a comparison with null is never true")
                    .with_note(format!(
                    "`{word}` compares null as a value like any other; or take the value out first"
                ));
                match place.edit(at, (*word).to_string()) {
                    Some(edit) => d.with_fix(format!("compare with `{word}`"), vec![edit]),
                    None => d,
                }
            }
            None => d
                .with_label("may be `None`")
                .with_note("take the value out first, as in `if (x is Some(value)) { ... }`"),
        }
    }

    /// The columns a statement gives, against the call and the record they fill. `None` once
    /// what is wrong was said.
    fn sql_rows(
        &mut self,
        e: &Expr,
        checked: &sql::Checked,
        asked: &Asked,
        place: &Placed,
    ) -> Option<Vec<Filled>> {
        let label = &asked.label;
        let gives = !checked.columns.is_empty();
        let wrong = |what: String, note: &str| {
            Diagnostic::error("C0313", what, e.span)
                .with_label("this statement")
                .with_note(note)
        };
        let d = match (asked.method, checked.kind, gives) {
            (Method::Execute, Kind::Read, _) => wrong(
                format!("this only reads, and `{label}` is for a statement that changes rows"),
                "read them with `Query<T>`, or with `First<T>` for the first",
            ),
            (Method::Execute, _, true) => wrong(
                format!("this gives rows, and `{label}` gives only how many it changed"),
                "take `returning` out, or read what it returns with `Query<T>` or `First<T>`",
            ),
            (Method::Execute, ..) => return Some(Vec::new()),
            (_, _, false) => wrong(
                format!("this gives no rows, and `{label}` reads them"),
                "run it with `Execute`, which gives how many rows it changed, or end it with `returning` and the columns you want",
            ),
            _ => return self.sql_fills(e, checked, asked, place),
        };
        self.err(d);
        None
    }

    /// Each column against the field it fills.
    fn sql_fills(
        &mut self,
        e: &Expr,
        checked: &sql::Checked,
        asked: &Asked,
        place: &Placed,
    ) -> Option<Vec<Filled>> {
        let label = &asked.label;
        let not = |what: String, note: String| {
            Diagnostic::error("C0312", what, e.span)
                .with_label("what its rows are isn't known")
                .with_note(note)
        };
        let Some(row) = &asked.row else {
            let d = not(
                format!("this doesn't say what `{label}` reads each row as"),
                format!("write the record, as in `{label}<User>(...)`"),
            );
            self.err(d);
            return None;
        };
        if row.is_vague() {
            return None;
        }
        let def = match row {
            Ty::Named(n, _) => self.syms.types.get(n).cloned(),
            _ => None,
        };
        let def = def.filter(|d| d.kind == DefKind::Record && !d.opaque && !self.is_secret(row));
        let (Some(def), Ty::Named(name, args)) = (def, row) else {
            let example = if matches!(row, Ty::Param(_)) {
                format!("the SQL is checked against the record it fills, and `{row}` is whatever a caller says: write a method for each record")
            } else if row.is_numeric() || matches!(row, Ty::Str | Ty::Bool) {
                format!("a single column is a record of one field: `record Total({row} Count);` for `select count(*) as count`")
            } else {
                "a row is a record with a field for each column: `record User(long Id, string Name);`".to_string()
            };
            let d = not(format!("a row can't be read as `{row}`"), example);
            self.err(d);
            return None;
        };
        let filled = self.type_subst(name, args);
        let shown = crate::project::short(name).to_string();
        // No row could fill it, and each query would read all of them.
        if def.fields.len() > sql::MAX_COLUMNS {
            let d = not(
                format!(
                    "a row can't be read as `{shown}`, which has {} fields",
                    def.fields.len()
                ),
                format!(
                    "a row has at most {} columns: select what is needed into a smaller record",
                    sql::MAX_COLUMNS
                ),
            );
            self.err(d);
            return None;
        }
        // Each field: its name, its name in JSON, and its type.
        let fields: Vec<(String, String, Ty)> = def
            .fields
            .iter()
            .map(|f| {
                let wire = self.syms.wire_name(&def.name, &f.name);
                (f.name.clone(), wire, f.ty.subst(&filled))
            })
            .collect();
        // Found by name, not looked through for each column. Of two that differ only in case
        // or underscores, neither is meant for sure.
        let mut exact: HashMap<&str, usize> = HashMap::new();
        let mut near: HashMap<String, Option<usize>> = HashMap::new();
        for (i, (_, wire, _)) in fields.iter().enumerate() {
            exact.entry(wire).or_insert(i);
            near.entry(loose(wire))
                .and_modify(|i| *i = None)
                .or_insert(Some(i));
        }
        let field_of = |column: &str| {
            let found = exact.get(column).copied();
            found.or_else(|| near.get(&loose(column)).copied().flatten())
        };
        let mut out: Vec<Filled> = Vec::new();
        let mut taken: Vec<Option<String>> = vec![None; fields.len()];
        let mut strangers: Vec<(String, Span)> = Vec::new();
        let mut unnamed: Vec<Span> = Vec::new();
        let mut errors = Vec::new();
        for c in &checked.columns {
            let at = place.span(&c.at);
            let wrong = |what: String| Diagnostic::error("C0312", what, at);
            let found = c.named.then(|| field_of(&c.name)).flatten();
            let Some(i) = found else {
                match c.named {
                    true => strangers.push((c.name.clone(), at)),
                    false => unnamed.push(at),
                }
                continue;
            };
            let (field, wire, ty) = &fields[i];
            if let Some(first) = &taken[i] {
                let d = wrong(format!(
                    "the columns `{first}` and `{}` both fill `{shown}.{field}`",
                    c.name
                ))
                .with_label("the second")
                .with_note("give one another name with `as`, and a field to go in");
                errors.push(d);
                continue;
            }
            taken[i] = Some(c.name.clone());
            let (inner, optional) = match ty {
                Ty::Option(x) => ((**x).clone(), true),
                _ => (ty.clone(), false),
            };
            match self.stored(&inner) {
                Some((stored, sql)) if sql == c.ty => {
                    if c.nullable && !optional {
                        let d = wrong(format!(
                            "`{}` can be null, and `{shown}.{field}` is `{ty}`",
                            c.name
                        ))
                        .with_label("can be null")
                        .with_note(format!("make the field `{ty}?`, or give null a value with `coalesce({}, ...)`. A condition such as `where {} is not null` doesn't change its type", c.name, c.name));
                        errors.push(d);
                        continue;
                    }
                    out.push(Filled {
                        key: wire.clone(),
                        stored,
                        optional,
                    });
                }
                _ => {
                    let d = wrong(format!(
                        "`{}` is {}, and `{shown}.{field}` is `{ty}`",
                        c.name,
                        kind(c.ty)
                    ))
                    .with_label(format!("fills {}", wants(c.ty)))
                    .with_note("a database holds `long`, `int`, `double`, `string`, `bool` and `Instant`, each of which may be optional");
                    errors.push(d);
                }
            }
        }
        let mut empty: Vec<usize> = (0..fields.len()).filter(|i| taken[*i].is_none()).collect();
        // A field with nothing to fill it may be what a column with no name is for.
        for (i, at) in unnamed.iter().enumerate() {
            let name = match empty.is_empty() {
                true => "total",
                false => &fields[empty.remove(0)].1,
            };
            let d = Diagnostic::error("C0312", "this column has no name to match a field by", *at)
                .with_label("has no name")
                .with_note(format!("give it one with `as`: `... as {name}`"));
            errors.insert(i, d);
        }
        // One of each is one mistake, whatever the two are called.
        let single = strangers.len() == 1 && empty.len() == 1;
        for (column, at) in &strangers {
            let free = empty.iter().map(|i| fields[*i].1.as_str());
            let near = match single {
                true => Some(fields[empty[0]].1.clone()),
                false if errors.len() < 20 => suggest(column, free),
                false => None,
            };
            let mut d = Diagnostic::error(
                "C0312",
                format!("`{shown}` has no field for the column `{column}`"),
                *at,
            )
            .with_label("fills nothing");
            d = match near {
                Some(near) => {
                    let field = fields.iter().find(|f| f.1 == near).map_or("", |f| &f.0);
                    // Said here, so not again as a field no column fills.
                    empty.retain(|i| fields[*i].1 != near);
                    d.with_note(format!("it has `{field}`: write `{column} as {near}` if that is the one"))
                }
                None => d.with_note("a column fills the field of its own name, case and `_` aside: add the field, or leave the column out"),
            };
            errors.push(d);
        }
        if !empty.is_empty() {
            let names: Vec<String> = empty.iter().map(|i| fields[*i].0.clone()).collect();
            let mut d = Diagnostic::error(
                "C0312",
                format!("no column fills {} of `{shown}`", listed(&names)),
                e.span,
            )
            .with_label("selects nothing for it");
            let has: Vec<&str> = checked.columns.iter().map(|c| c.name.as_str()).collect();
            let first = &fields[empty[0]];
            let table = self.database.into_iter().flat_map(|db| {
                let read = checked.tables.iter();
                read.filter_map(|(t, _)| db.schema.table(t))
                    .flat_map(|t| t.columns.iter().map(|c| c.name.as_str()))
                    .filter(|c| !has.contains(c))
                    .collect::<Vec<_>>()
            });
            let same: Vec<&str> = table.collect();
            let exact = same.iter().find(|c| loose(c) == loose(&first.1));
            let near = exact
                .map(|c| c.to_string())
                .or_else(|| suggest(&first.1, same.iter().copied()));
            d = d.with_note(match near {
                Some(c) => format!("there is a column `{c}`: select it too"),
                None => format!("select something as `{}`, or take the field out", first.1),
            });
            errors.push(d);
        }
        if errors.is_empty() {
            return Some(out);
        }
        errors.into_iter().for_each(|d| self.err(d));
        None
    }

    /// What the call uses: a statement that writes needs `Db`, and any other `Db.Read`.
    pub(super) fn sql_needs(&mut self, asked: &Asked, span: Span) {
        let uses = match asked.kind {
            Kind::Read => "Db.Read",
            Kind::Write => "Db",
        };
        self.need(&[uses.to_string()], span, Why::Calls(&asked.label));
    }
}

/// `long`s, for a list of them.
fn wanted_plural(ty: SqlType) -> &'static str {
    match ty {
        SqlType::Integer => "`long`, `int`, `bool` or `Instant`",
        SqlType::Real => "`double`",
        SqlType::Text => "`string`",
    }
}

/// Where the parts of the SQL are written: a place in one, as a span of the file.
struct Placed {
    whole: Span,
    /// Each part's bytes, or the hole's expression.
    parts: Vec<Result<Vec<(u32, u32)>, Span>>,
}

impl Placed {
    fn new(c: &Checker, e: &Expr, parts: &[StrSegment]) -> Placed {
        let start = (e.span.start - c.base) as usize;
        // `("select ...")`: the span has the brackets in it.
        let before = |b: &u8| *b == b'(' || b.is_ascii_whitespace();
        let written = &c.src.as_bytes()[start.min(c.src.len())..];
        let start = start + written.iter().take_while(|b| before(b)).count();
        let mut places = string_places(c.src, start, c.base).into_iter();
        let parts = parts.iter().map(|p| {
            let at = places.next().unwrap_or_default();
            match p {
                StrSegment::Text(t) if at.len() == t.len() => Ok(at),
                StrSegment::Expr { expr, .. } => Err(expr.span),
                _ => Err(e.span),
            }
        });
        Placed {
            whole: e.span,
            parts: parts.collect(),
        }
    }

    fn span(&self, at: &At) -> Span {
        let bytes = match self.parts.get(at.part) {
            Some(Ok(bytes)) => bytes,
            Some(Err(span)) => return *span,
            None => return self.whole,
        };
        let (from, to) = (at.range.start, at.range.end);
        let start = match bytes.get(from) {
            Some((start, _)) => *start,
            // Just after the last.
            None => match bytes.last() {
                Some((_, end)) => *end,
                None => return self.whole,
            },
        };
        let end = match to.checked_sub(1).filter(|i| *i >= from) {
            Some(i) => bytes.get(i).map_or(start, |(_, end)| *end),
            None => start,
        };
        let mut span = self.whole;
        span.start = start;
        span.end = end.max(start);
        span
    }

    /// Writes `text` at `at`, if it is a plain word or two, which a string holds as they are.
    fn edit(&self, at: &At, text: String) -> Option<Edit> {
        let plain = |c: char| c.is_ascii_alphanumeric() || " _.,()*=<>|+-/".contains(c);
        if !text.chars().all(plain) || !matches!(self.parts.get(at.part), Some(Ok(_))) {
            return None;
        }
        Some(Edit {
            span: self.span(at),
            replacement: text,
        })
    }
}
