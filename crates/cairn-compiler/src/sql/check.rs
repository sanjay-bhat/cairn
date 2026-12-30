//! Statements checked against the schema: which tables and columns each name means, what
//! may be left out, and what the rows are. A `select` is in `select.rs`, expressions in
//! `expr.rs`.
//!
//! A name is looked up as SQLite looks it up (its `resolve.c`). Where SQLite's own rule
//! would surprise, or this can't follow it, the query is refused rather than read some other
//! way.

use super::ast::{
    Conflict, Expr, From, Insert, Item, Name, Rows, Span, SqlType, Statement, Target, Update,
};
use super::expr::{Ty, Val, Want};
use super::lexer::Lexed;
use super::owner::{Held, Mark, Reach, Tie};
use super::schema::{Schema, Table};
use super::{Fault, Kind, Param, SqlError, MAX_ERRORS};
use crate::check::symbols::suggest;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// The columns of a table, or of a `select` that stands for one.
#[derive(Default)]
pub struct Columns {
    pub list: Vec<(String, SqlType, bool)>,
    /// What each is known to hold of an owner's, for a `select` that stands for a table.
    pub mine: Vec<Vec<Mark>>,
    /// By name in small letters.
    index: HashMap<String, usize>,
    /// Which make up a table's primary key.
    key: Vec<usize>,
}

impl Columns {
    pub fn of(table: &Table) -> Columns {
        let mut columns = Columns::default();
        for c in &table.columns {
            columns.push(c.name.clone(), c.ty, c.nullable);
        }
        let key = table.primary_key.iter();
        columns.key = key.filter_map(|name| columns.find(name)).collect();
        columns
    }

    /// `false` if there is one of that name.
    pub fn push(&mut self, name: String, ty: SqlType, null: bool) -> bool {
        let new = self
            .index
            .insert(name.to_ascii_lowercase(), self.list.len())
            .is_none();
        self.list.push((name, ty, null));
        new
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.index.get(&name.to_ascii_lowercase()).copied()
    }
}

/// A table in `from`.
pub struct Source {
    pub name: String,
    pub columns: Rc<Columns>,
    /// On the right of a `left join`: any of its columns can be null.
    pub null: bool,
    /// `excluded`, whose columns are only reached with its name before them.
    pub hidden: bool,
    /// Where the `select` names it.
    pub at: Span,
    /// For a table with an owner, and the `{...}` that say whose rows are meant.
    pub held: Option<Held>,
    pub ties: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// One row at a time: no aggregates.
    Row,
    /// A group at a time: a column has to be one that the whole group shares.
    Group,
    /// Inside an aggregate's brackets.
    Aggregate,
}

/// One `select`'s names, or a changed table's.
pub struct Level {
    pub sources: Vec<Source>,
    /// How many of them an `on` being read may use: those joined so far. SQLite looks a
    /// name up in all of them, so those after count when a name is searched for.
    pub joined: usize,
    /// What the `select` calls its values, in small letters, with what each is once known:
    /// only `having` and `order by` may use them.
    pub aliases: Vec<(String, Option<Val>)>,
    pub mode: Mode,
    /// Whether there is a `group by`: then each group has a row.
    pub grouped: bool,
    /// The columns (source, column) and the expressions grouped by.
    pub keys: Vec<(usize, usize)>,
    pub key_spans: Vec<Span>,
}

impl Level {
    pub fn new(sources: Vec<Source>) -> Level {
        Level {
            joined: usize::MAX,
            sources,
            aliases: Vec::new(),
            mode: Mode::Row,
            grouped: false,
            keys: Vec::new(),
            key_spans: Vec::new(),
        }
    }

    /// Whether every row of a group has the same value in this column: it is grouped by, or
    /// its table's whole primary key is.
    pub fn shared(&self, source: usize, column: usize) -> bool {
        let key = &self.sources[source].columns.key;
        self.keys.contains(&(source, column))
            || (!key.is_empty() && key.iter().all(|c| self.keys.contains(&(source, *c))))
    }
}

/// An aggregate being read, to know whose rows it is over.
pub struct Track {
    pub level: usize,
    pub local: bool,
    pub outer: bool,
}

/// A column of a `select`.
#[derive(Clone)]
pub struct Out {
    pub name: Option<String>,
    /// The same as it is written here, which is what SQLite calls it where this `select`
    /// stands for a table: `Email` of `(select Email from users)`, whose table says `email`.
    pub written: Option<String>,
    /// Whether `as` gave the name.
    pub alias: bool,
    pub span: Span,
    pub val: Val,
    /// The column it is, if it is one of this `select`'s tables' own.
    pub column: Option<(usize, usize)>,
    /// What it is known to hold of an owner's, and the `{...}` it is, if it is one.
    pub mine: Vec<Mark>,
    pub hole: Option<u32>,
}

/// A column of the rows a whole statement gives.
pub struct Given {
    pub name: Option<String>,
    pub span: Span,
    pub ty: SqlType,
    pub null: bool,
}

pub struct Checker<'a> {
    pub schema: &'a Schema,
    pub lx: &'a Lexed<'a>,
    pub levels: Vec<Level>,
    pub tracks: Vec<Track>,
    pub params: Vec<Option<Param>>,
    /// Set inside a table's `check` and an index: what to call it. No subquery may stand
    /// there.
    pub rule: Option<&'static str>,
    /// Every column named so far, for those rules.
    pub named: Vec<String>,
    /// What each `with` gives, or `None` for one with an error of its own.
    pub withs: Vec<(String, Option<Rc<Columns>>)>,
    /// Names of the `with` being read that have no columns yet.
    pub unready: Vec<String>,
    /// What each subquery that gives one value is known to give, by its place.
    pub single: HashMap<(u32, u32), Vec<Mark>>,
    /// The tables with an owner named so far.
    pub owed: Vec<Tie>,
    /// Each `limit` that isn't a number written out, which may be below zero when it runs.
    pub limits: Vec<Span>,
    tables: BTreeMap<String, (String, Kind)>,
    errors: Vec<SqlError>,
}

impl<'a> Checker<'a> {
    pub fn new(schema: &'a Schema, lx: &'a Lexed<'a>, holes: usize) -> Checker<'a> {
        Checker {
            schema,
            lx,
            levels: Vec::new(),
            tracks: Vec::new(),
            params: vec![None; holes],
            rule: None,
            named: Vec::new(),
            withs: Vec::new(),
            unready: Vec::new(),
            single: HashMap::new(),
            owed: Vec::new(),
            limits: Vec::new(),
            tables: BTreeMap::new(),
            errors: Vec::new(),
        }
    }

    #[allow(clippy::type_complexity)]
    pub fn finish(self) -> Result<(Vec<Param>, Vec<(String, Kind)>), Vec<SqlError>> {
        if !self.errors.is_empty() {
            return Err(self.errors);
        }
        let mut params = Vec::new();
        for param in self.params {
            match param {
                Some(p) => params.push(p),
                // Every hole that is read is given a type or an error.
                None => {
                    return Err(vec![*self.lx.error(
                        Span::default(),
                        "the type of a `{...}` can't be worked out",
                    )])
                }
            }
        }
        Ok((params, self.tables.into_values().collect()))
    }

    pub fn report(&mut self, e: Fault) {
        // An expression that is grouped by and selected is read twice.
        if self.errors.len() < MAX_ERRORS && !self.errors.contains(&e) {
            self.errors.push(*e);
        }
    }

    pub fn fail(&mut self, span: Span, message: impl Into<String>) {
        let e = self.lx.error(span, message);
        self.report(e);
    }

    /// `no column X in Y`, with the nearest name.
    pub fn unknown<'n>(
        &mut self,
        name: &Name,
        message: String,
        known: impl IntoIterator<Item = &'n str>,
    ) {
        let mut e = self.lx.error(name.span, message);
        let at = self.lx.at(name.span);
        if let Some(near) = suggest(&name.text, known) {
            let text = match super::parser::reserved(&near) {
                true => format!("\"{near}\""),
                false => near.clone(),
            };
            e = e.label(format!("did you mean `{near}`?")).fix(at, text);
        } else if self.lx.slice(name.span.from as usize).starts_with('"') {
            e = e
                .help("Double quotes are for names. Text goes in single ones.")
                .fix(at, format!("'{}'", name.text));
        }
        self.report(e);
    }

    // ---- Tables ----

    /// A table of the schema, noted as read or changed.
    pub fn table(&mut self, name: &Name, kind: Kind) -> Option<&'a Table> {
        let schema = self.schema;
        let Some(table) = schema.table(&name.text) else {
            let withs: Vec<String> = self.withs.iter().map(|w| w.0.clone()).collect();
            let known = schema.tables().map(|t| t.name.as_str());
            let known = known.chain(withs.iter().map(|w| w.as_str()));
            let message = format!("there is no table `{}`", super::short(&name.text));
            self.unknown(name, message, known);
            return None;
        };
        let noted = self
            .tables
            .entry(table.name.to_ascii_lowercase())
            .or_insert_with(|| (table.name.clone(), kind));
        if kind == Kind::Write {
            noted.1 = kind;
        }
        Some(table)
    }

    pub fn source(&mut self, from: &From) -> Option<Source> {
        let mut held = None;
        let (name, columns) = match &from.source {
            super::ast::Source::Table(name) => {
                let lower = name.text.to_ascii_lowercase();
                if self.unready.contains(&lower) {
                    let e = self
                        .lx
                        .error(
                            name.span,
                            format!("`{}` is used before it is defined", name.text),
                        )
                        .help("A `with` can read those before it, and never itself.");
                    self.report(e);
                    return None;
                }
                let with = self.withs.iter().find(|w| w.0 == lower);
                let columns = match with {
                    Some(w) => w.1.clone()?,
                    None => {
                        let table = self.table(name, Kind::Read)?;
                        held = self.schema.held(table);
                        Rc::new(Columns::of(table))
                    }
                };
                (lower, columns)
            }
            super::ast::Source::Select(select) => {
                let outs = self.select(select, None);
                (String::new(), self.derived(&outs, &[], from.span)?)
            }
        };
        Some(Source {
            name: match &from.alias {
                Some(alias) => alias.text.to_ascii_lowercase(),
                None => name,
            },
            columns,
            null: from.left,
            hidden: false,
            at: match &from.source {
                super::ast::Source::Table(name) => name.span,
                super::ast::Source::Select(_) => from.span,
            },
            held,
            ties: Vec::new(),
        })
    }

    /// The columns others see of a `select` that stands for a table. `None` if there was an
    /// error in it, so that what isn't there isn't an error too.
    pub fn derived(&mut self, outs: &[Out], names: &[Name], span: Span) -> Option<Rc<Columns>> {
        let mut columns = Columns::default();
        if outs.is_empty() {
            return None;
        }
        if !names.is_empty() && names.len() != outs.len() {
            self.fail(
                span,
                format!(
                    "this names {} columns, and its `select` has {}",
                    names.len(),
                    outs.len()
                ),
            );
            return None;
        }
        let mut whole = true;
        for (i, out) in outs.iter().enumerate() {
            let name = match names.get(i) {
                Some(name) => Some(name.text.clone()),
                None => out.written.clone(),
            };
            let Some(name) = name else {
                let e = self.lx.error(out.span, "this column needs a name");
                self.report(e.help("Give it one with `as`: `count(*) as orders`."));
                whole = false;
                continue;
            };
            let Some(ty) = self.settled(out) else {
                whole = false;
                continue;
            };
            if !columns.push(name.clone(), ty, out.val.null) {
                self.twice(out.span, &name);
            }
            columns.mine.push(out.mine.clone());
        }
        whole.then(|| Rc::new(columns))
    }

    pub fn twice(&mut self, span: Span, name: &str) {
        let e = self
            .lx
            .error(span, format!("two columns are called `{name}`"));
        self.report(e.help("Give one another name with `as`."));
    }

    /// The type of a column, or an error if it is always null.
    pub fn settled(&mut self, out: &Out) -> Option<SqlType> {
        match out.val.ty {
            Ty::Is(ty) => Some(ty),
            Ty::Bad => None,
            Ty::Null => {
                let e = self
                    .lx
                    .error(out.span, "this is always null, so it has no type");
                self.report(e.help("Say which: `cast(null as text)`."));
                None
            }
        }
    }

    // ---- Whole statements ----

    /// Checks a statement, and gives the columns of its rows.
    pub fn statement(&mut self, statement: &Statement) -> Vec<Given> {
        let outs = match statement {
            Statement::Select(select) => self.select(select, None),
            Statement::Insert(insert) => {
                self.with(&insert.with);
                self.insert(insert)
            }
            Statement::Update(update) => {
                self.with(&update.with);
                self.update(update)
            }
            Statement::Delete(delete) => {
                self.with(&delete.with);
                self.every_row(&delete.filter, delete.span, "delete");
                let Some(table) = self.table(&delete.target.table, Kind::Write) else {
                    return Vec::new();
                };
                self.owe_falls(table, delete.target.table.span, None);
                self.changed(
                    table,
                    &delete.target,
                    &delete.filter,
                    &[],
                    &delete.returning,
                )
            }
        };
        let mut given: Vec<Given> = Vec::new();
        let mut names = HashMap::new();
        for out in &outs {
            if let Some(name) = &out.name {
                if names.insert(name.to_ascii_lowercase(), ()).is_some() {
                    self.twice(out.span, name);
                }
            }
            if let Some(ty) = self.settled(out) {
                given.push(Given {
                    name: out.name.clone(),
                    span: out.span,
                    ty,
                    null: out.val.null,
                });
            }
        }
        given
    }

    fn every_row(&mut self, filter: &Option<Expr>, span: Span, verb: &str) {
        if filter.is_none() {
            let e = self
                .lx
                .error(span, format!("this would {verb} every row of the table"))
                .label("it has no `where`")
                .help("If every row is meant, say so: `where true`.")
                .fix(self.lx.after(span), " where true");
            self.report(e);
        }
    }

    fn target(&self, table: &Table, target: &Target, ties: Vec<u32>) -> Source {
        let name = target.alias.as_ref().unwrap_or(&target.table);
        Source {
            name: name.text.to_ascii_lowercase(),
            columns: Rc::new(Columns::of(table)),
            null: false,
            hidden: false,
            at: target.table.span,
            held: self.schema.held(table),
            ties,
        }
    }

    fn update(&mut self, update: &Update) -> Vec<Out> {
        self.every_row(&update.filter, update.span, "change");
        let Some(table) = self.table(&update.target.table, Kind::Write) else {
            return Vec::new();
        };
        self.changed(
            table,
            &update.target,
            &update.filter,
            &update.set,
            &update.returning,
        )
    }

    fn changed(
        &mut self,
        table: &Table,
        target: &Target,
        filter: &Option<Expr>,
        set: &[(Name, Expr)],
        returning: &[Item],
    ) -> Vec<Out> {
        let level = Level::new(vec![self.target(table, target, Vec::new())]);
        self.levels.push(level);
        let conditions: Vec<_> = filter.iter().map(|e| (None, e)).collect();
        self.tie(&conditions);
        self.set(table, set);
        filter.iter().for_each(|e| self.condition(e));
        self.tie(&conditions);
        self.owe_level(Reach::Changes, filter.as_ref());
        self.owe_set(table, set);
        self.set_falls(table, target.table.span, set);
        let outs = self.returning(returning);
        self.levels.pop();
        outs
    }

    fn set_falls(&mut self, table: &Table, at: Span, set: &[(Name, Expr)]) {
        let set = set.iter().filter_map(|(name, _)| table.column(&name.text));
        let set: Vec<usize> = set.collect();
        if !set.is_empty() {
            self.owe_falls(table, at, Some(set));
        }
    }

    fn returning(&mut self, items: &[Item]) -> Vec<Out> {
        for item in items {
            if let Item::TableStar(name) = item {
                self.fail(name.span, "after `returning`, write `*` alone");
                return Vec::new();
            }
        }
        self.items(items, None)
    }

    fn set(&mut self, table: &Table, set: &[(Name, Expr)]) {
        let mut seen = Vec::new();
        for (name, e) in set {
            let Some(i) = self.table_column(table, name) else {
                continue;
            };
            if seen.contains(&i) {
                self.fail(name.span, format!("`{}` is set twice", name.text));
            }
            seen.push(i);
            let column = &table.columns[i];
            self.assign(&column.name, column.ty, column.nullable, e);
        }
    }

    fn table_column(&mut self, table: &Table, name: &Name) -> Option<usize> {
        let found = table.column(&name.text);
        if found.is_none() {
            let message = no_column(&name.text, &table.name);
            self.unknown(name, message, table.columns.iter().map(|c| c.name.as_str()));
        }
        found
    }

    /// A value going into a column. Gives whether it can be null.
    fn assign(&mut self, column: &str, ty: SqlType, null: bool, e: &Expr) -> bool {
        let val = self.expr(e, Want { ty: Some(ty), null });
        self.stored(column, ty, null, val, e.span);
        val.null
    }

    pub fn stored(&mut self, column: &str, ty: SqlType, null: bool, val: Val, span: Span) {
        match val.ty {
            Ty::Null if !null => {
                self.fail(span, format!("`{column}` can't be null"));
            }
            // SQLite stores a whole number in a `real` column as a real one.
            Ty::Is(t) if t != ty && (t, ty) != (SqlType::Integer, SqlType::Real) => {
                let e = self
                    .lx
                    .error(
                        span,
                        format!(
                            "`{column}` is `{}`, and this is `{}`",
                            ty.as_str(),
                            t.as_str()
                        ),
                    )
                    .help(format!(
                        "To convert it, write `cast(... as {})`.",
                        ty.as_str()
                    ));
                self.report(e);
            }
            _ => {}
        }
    }

    fn insert(&mut self, insert: &Insert) -> Vec<Out> {
        let Some(table) = self.table(&insert.target.table, Kind::Write) else {
            return Vec::new();
        };
        let mut into = Vec::new();
        match &insert.columns {
            None if !matches!(insert.rows, Rows::Defaults) => {
                into = (0..table.columns.len()).collect();
            }
            None => {}
            Some(names) => {
                for name in names {
                    let Some(i) = self.table_column(table, name) else {
                        return Vec::new();
                    };
                    if into.contains(&i) {
                        self.fail(name.span, format!("`{}` is given twice", name.text));
                    }
                    into.push(i);
                }
            }
        }
        for (i, c) in table.columns.iter().enumerate() {
            if !c.nullable && !c.default && !c.numbered && !into.contains(&i) {
                let e = self.lx.error(
                    insert.target.table.span,
                    format!("`{}` needs a value: it can't be null", c.name),
                );
                self.report(e.label(format!("a new row of `{}` needs it", table.name)));
            }
        }
        // SQLite gives the next number to a numbered key that is null.
        let wants: Vec<Want> = into
            .iter()
            .map(|i| Want {
                ty: Some(table.columns[*i].ty),
                null: table.columns[*i].nullable || table.columns[*i].numbered,
            })
            .collect();
        let count = |checker: &mut Self, n: usize, span| {
            let right = n == into.len();
            if !right {
                let what = format!(
                    "{} columns take a value here, and this gives {n}",
                    into.len()
                );
                checker.fail(span, what);
            }
            right
        };
        let held = self.schema.held(table);
        let at = insert.target.table.span;
        // The column that says whose a new row is, among those given.
        let link = held
            .as_ref()
            .and_then(|h| into.iter().position(|i| *i == h.link));
        let mut ties: Vec<u32> = Vec::new();
        let mut tied = |holes: Vec<u32>| {
            ties.extend(
                holes
                    .into_iter()
                    .filter(|h| !ties.contains(h))
                    .collect::<Vec<_>>(),
            );
        };
        match &insert.rows {
            Rows::Defaults => {
                if let Some(held) = &held {
                    self.owe_row(held, at, None);
                }
            }
            Rows::Values(rows) => {
                for (row, span) in rows {
                    if !count(self, row.len(), *span) {
                        continue;
                    }
                    let mut owner = None;
                    for (n, ((e, i), want)) in row.iter().zip(&into).zip(&wants).enumerate() {
                        let c = &table.columns[*i];
                        let null = self.assign(&c.name, c.ty, want.null, e);
                        if link == Some(n) {
                            owner = Some((e, null));
                        }
                    }
                    if let Some(held) = &held {
                        tied(self.owe_row(held, at, owner));
                    }
                }
            }
            Rows::Select(select) => {
                let errors = self.errors.len();
                let outs = self.select(select, Some(&wants));
                if self.errors.len() == errors && count(self, outs.len(), select.span) {
                    for ((out, i), want) in outs.iter().zip(&into).zip(&wants) {
                        let c = &table.columns[*i];
                        self.stored(&c.name, c.ty, want.null, out.val, out.span);
                    }
                    if let Some(held) = &held {
                        tied(self.owe_rows(held, at, link.and_then(|i| outs.get(i))));
                    }
                }
            }
        }
        if let Some(conflict) = &insert.conflict {
            self.conflict(table, &insert.target, conflict, &ties);
        }
        if insert.returning.is_empty() {
            return Vec::new();
        }
        let level = Level::new(vec![self.target(table, &insert.target, ties)]);
        self.levels.push(level);
        let outs = self.returning(&insert.returning);
        self.levels.pop();
        outs
    }

    /// `ties` are the `{...}` that say whose the new rows are.
    fn conflict(&mut self, table: &Table, target: &Target, conflict: &Conflict, ties: &[u32]) {
        // SQLite drops the whole clause then, whatever is in it.
        if !self.schema.has_key(table) {
            let what = format!(
                "nothing in `{}` is unique, so no row can be in conflict",
                table.name
            );
            self.fail(conflict.span, what);
            return;
        }
        let mut key = Vec::new();
        for name in &conflict.columns {
            match self.table_column(table, name) {
                Some(i) => key.push(table.columns[i].name.clone()),
                None => return,
            }
        }
        if !key.is_empty() && !self.schema.unique(table, &key) {
            let e = self
                .lx
                .error(
                    conflict.span,
                    format!(
                        "nothing says `{}` is unique in `{}`",
                        key.join(", "),
                        table.name
                    ),
                )
                .help("Name the columns of the primary key, or of a `unique` in a migration.");
            self.report(e);
        }
        if conflict.set.is_empty() {
            return;
        }
        // The row in the way is the same owner's where the key says whose it is. Any other
        // key may be another's: an order's number, taken by somebody else's order. And SQLite
        // goes by any index of these columns, one that doesn't tell `Bob` from `bob` too.
        let held = self.schema.held(table);
        let by_key = held.is_some_and(|h| {
            let link = &table.columns[h.link].name;
            key.contains(link) && !self.schema.folds(table, &key, link)
        });
        let there = match by_key {
            true => ties.to_vec(),
            false => Vec::new(),
        };
        let mut excluded = self.target(table, target, ties.to_vec());
        excluded.name = "excluded".to_string();
        excluded.hidden = true;
        let level = Level::new(vec![self.target(table, target, there), excluded]);
        self.levels.push(level);
        let conditions: Vec<_> = conflict.filter.iter().map(|e| (None, e)).collect();
        self.tie(&conditions);
        self.set(table, &conflict.set);
        conflict.filter.iter().for_each(|e| self.condition(e));
        self.tie(&conditions);
        self.owe_level(Reach::Meets, conflict.filter.as_ref());
        self.owe_set(table, &conflict.set);
        self.set_falls(table, target.table.span, &conflict.set);
        self.levels.pop();
    }

    /// A rule of a table or an index: `check (...)`, or what an index is on. Gives the names
    /// of the columns it reads.
    pub fn check_rule(
        &mut self,
        table: &Table,
        what: &'static str,
        e: &Expr,
        yes_or_no: bool,
    ) -> Vec<String> {
        self.rule = Some(what);
        self.named.clear();
        self.levels.push(Level::new(vec![Source {
            name: table.name.to_ascii_lowercase(),
            columns: Rc::new(Columns::of(table)),
            null: false,
            hidden: false,
            at: e.span,
            held: None,
            ties: Vec::new(),
        }]));
        match yes_or_no {
            true => self.condition(e),
            false => {
                self.expr(e, Want::default());
            }
        }
        self.levels.pop();
        self.rule = None;
        std::mem::take(&mut self.named)
    }

    /// A column's `default`, which can read nothing.
    pub fn default_value(&mut self, column: &str, ty: SqlType, null: bool, e: &Expr) {
        self.rule = Some("a default");
        let val = self.expr(e, Want { ty: Some(ty), null });
        self.stored(column, ty, null, val, e.span);
        self.rule = None;
    }
}

pub(super) fn no_column(column: &str, table: &str) -> String {
    format!("`{table}` has no column `{}`", super::short(column))
}
