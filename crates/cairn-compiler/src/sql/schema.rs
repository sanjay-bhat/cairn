//! The schema a project's migrations make: each is applied, in order, to a model of the
//! database, and refused where SQLite would refuse it or a row would be lost unsaid.

use super::ast::{
    ColumnDef, CreateIndex, CreateTable, Expr, ExprKind, Name, OnChange, References, Span, SqlType,
    Statement, Step, TableConstraint, Un,
};
use super::check::{no_column, Checker};
use super::lexer::{lex, Lexed, HOLE};
use super::owner::{Falls, Links, Owner};
use super::parser::Parser;
use super::{At, SqlError, MAX_COLUMNS, MAX_INDEXES, MAX_MIGRATION, MAX_TABLES};
use crate::check::symbols::suggest;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, OnceLock};

/// One file of `db/`.
#[derive(Clone, Copy, Debug)]
pub struct Migration<'a> {
    pub number: u32,
    pub name: &'a str,
    pub text: &'a str,
}

#[derive(Clone, Debug)]
pub struct Column {
    pub name: String,
    pub ty: SqlType,
    pub nullable: bool,
    /// Whether a new row may leave it out though it can't be null.
    pub default: bool,
    /// The table's `integer primary key`, which SQLite numbers when it is left out.
    pub numbered: bool,
    /// Whether it has a `collate` by which two texts may be equal and not the same.
    pub(super) collated: bool,
}

#[derive(Clone, Debug)]
pub struct ForeignKey {
    pub columns: Vec<String>,
    pub table: String,
    /// The columns it refers to. Empty: the other table's primary key.
    pub to: Vec<String>,
    pub on_delete: OnChange,
    pub on_update: OnChange,
    /// Where it was written: which migration, and where in it.
    pub(super) place: (usize, At),
}

#[derive(Clone, Debug)]
pub struct Table {
    pub name: String,
    pub columns: Vec<Column>,
    pub primary_key: Vec<String>,
    /// Each set of columns with `unique` in the table itself. An index can add others.
    pub unique: Vec<Vec<String>>,
    pub foreign_keys: Vec<ForeignKey>,
    /// Whose its rows are, once a migration has said (`owner.rs`).
    pub owner: Option<Owner>,
    checks: Vec<Check>,
}

/// The columns a `check` reads, in small letters, and the column it was written with.
#[derive(Clone, Debug)]
struct Check {
    columns: Vec<String>,
    owner: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Index {
    pub name: String,
    pub table: String,
    /// The columns it is on. An expression isn't listed.
    pub columns: Vec<String>,
    pub unique: bool,
    /// Whether it is on columns alone, and all rows: only then can `on conflict` or a
    /// foreign key name it.
    whole: bool,
    /// The columns it has with a `collate`, by which two texts may be equal and not the same.
    folded: Vec<String>,
    /// Every column it reads, in small letters.
    reads: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Schema {
    /// By name in small letters: SQLite's names don't tell `Users` from `users`.
    tables: BTreeMap<String, Table>,
    indexes: BTreeMap<String, Index>,
    /// Whose each owned table's rows are, once a migration has been read to its end.
    pub(super) links: Option<Links>,
    /// What its foreign keys do to other rows, from the first statement that asks.
    pub(super) falls: OnceLock<Arc<Falls>>,
    /// What was said of each table that had an owner in some migration, by its name then. One
    /// made anew by that name, however much later, says it again.
    once: HashMap<String, String>,
}

pub(super) fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Whether two keys are of the same columns, in any order.
fn same_columns(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().all(|x| b.iter().any(|y| same(x, y)))
}

/// Names a table can't have, since a checked query uses them for something else.
pub fn kept(name: &str) -> bool {
    same(name, "json_each") || same(name, "excluded")
}

impl Index {
    /// Whether it is on columns alone, and all rows.
    pub fn whole(&self) -> bool {
        self.whole
    }
}

impl Table {
    pub fn column(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| same(&c.name, name))
    }
}

impl Schema {
    /// The schema after every migration, in the order of their numbers. The errors are those
    /// of the first migration that has any, each with its place in `migrations`.
    pub fn from_migrations(migrations: &[Migration]) -> Result<Schema, Vec<(usize, SqlError)>> {
        let mut order: Vec<usize> = (0..migrations.len()).collect();
        order.sort_by_key(|i| migrations[*i].number);
        let mut schema = Schema::default();
        let mut before: Option<&Migration> = None;
        for i in order {
            let m = &migrations[i];
            if let Some(other) = before.filter(|b| b.number == m.number) {
                let message = format!(
                    "`{}` and `{}` have the same number, so nothing says which comes first",
                    other.name, m.name
                );
                let e = SqlError::new(At::new(0, 0), message);
                return Err(vec![(
                    i,
                    *e.help("Give the later one the next free number."),
                )]);
            }
            before = Some(m);
            let applied = schema.apply(i, m.text);
            applied.map_err(|es| es.into_iter().map(|e| (i, e)).collect::<Vec<_>>())?;
        }
        Ok(schema)
    }

    /// Every table, by name.
    pub fn tables(&self) -> impl Iterator<Item = &Table> {
        self.tables.values()
    }

    /// Every index a migration made, by name.
    pub fn indexes(&self) -> impl Iterator<Item = &Index> {
        self.indexes.values()
    }

    pub fn table(&self, name: &str) -> Option<&Table> {
        self.tables.get(&name.to_ascii_lowercase())
    }

    pub(super) fn table_mut(&mut self, name: &str) -> Option<&mut Table> {
        self.tables.get_mut(&name.to_ascii_lowercase())
    }

    /// Whether no two rows of `table` can share all these columns.
    pub fn unique(&self, table: &Table, columns: &[String]) -> bool {
        same_columns(&table.primary_key, columns)
            || table.unique.iter().any(|u| same_columns(u, columns))
            || self.indexes.values().any(|i| {
                i.unique
                    && i.whole
                    && same(&i.table, &table.name)
                    && same_columns(&i.columns, columns)
            })
    }

    /// Whether an index that `on conflict (key)` may go by has `column`, one of them, with a
    /// `collate`.
    pub(super) fn folds(&self, table: &Table, key: &[String], column: &str) -> bool {
        self.indexes.values().any(|i| {
            i.unique
                && same(&i.table, &table.name)
                && i.folded.iter().any(|c| same(c, column))
                && same_columns(&i.columns, key)
        })
    }

    /// Whether two rows of `table` can be in each other's way at all.
    pub fn has_key(&self, table: &Table) -> bool {
        let mut indexes = self.indexes.values();
        !table.primary_key.is_empty()
            || !table.unique.is_empty()
            || indexes.any(|i| i.unique && same(&i.table, &table.name))
    }

    fn apply(&mut self, file: usize, text: &str) -> Result<(), Vec<SqlError>> {
        let one = |at, message: &str| Err(vec![*SqlError::new(at, message)]);
        if text.len() > MAX_MIGRATION {
            return one(At::new(0, 0), "this migration is over 1 MB");
        }
        if let Some(at) = text.bytes().position(|b| b == HOLE) {
            return one(At::new(at, at + 1), "SQL can't hold a zero byte");
        }
        let lx = lex(text).map_err(|e| vec![*e])?;
        let now = self.owned();
        self.once.extend(now);
        let before = self.once.clone();
        self.links = None;
        let mut parser = Parser::new(&lx);
        let mut last = Span::default();
        loop {
            let start = parser.i;
            let Some(step) = parser.step().map_err(|e| vec![*e])? else {
                break;
            };
            last = parser.since(start);
            Applying {
                schema: self,
                lx: &lx,
                file,
                step: last,
            }
            .step(&step)?;
        }
        self.references(file, lx.at(last))?;
        self.say_owners(&lx, &before, file, lx.at(last))
    }

    /// Whether every foreign key has something to refer to. A table may be dropped and
    /// another given its name within one migration, so this waits for the migration's end.
    fn references(&self, file: usize, last: At) -> Result<(), Vec<SqlError>> {
        let mut errors = Vec::new();
        for table in self.tables.values() {
            for key in &table.foreign_keys {
                let Some(wrong) = self.broken(table, key) else {
                    continue;
                };
                let at = match key.place.0 == file {
                    true => key.place.1.clone(),
                    false => last.clone(),
                };
                let message = format!("`{}` refers to {wrong}", table.name);
                errors.push(*SqlError::new(at, message));
            }
        }
        errors.truncate(super::MAX_ERRORS);
        match errors.is_empty() {
            true => Ok(()),
            false => Err(errors),
        }
    }

    fn broken(&self, table: &Table, key: &ForeignKey) -> Option<String> {
        let Some(other) = self.table(&key.table) else {
            return Some(format!("a table `{}`, which isn't there", key.table));
        };
        let to = match key.to.is_empty() {
            true => &other.primary_key,
            false => &key.to,
        };
        if to.len() != key.columns.len() {
            return Some(format!(
                "`{}` with another number of columns than its key",
                other.name
            ));
        }
        for (from, to) in key.columns.iter().zip(to) {
            let Some(i) = other.column(to) else {
                return Some(format!(
                    "a column `{to}`, which `{}` doesn't have",
                    other.name
                ));
            };
            let from = table.column(from).map(|i| table.columns[i].ty);
            if from.is_some_and(|ty| ty != other.columns[i].ty) {
                return Some(format!("`{}.{to}`, which has another type", other.name));
            }
        }
        match self.unique(other, to) {
            true => None,
            false => Some(format!(
                "`{}({})`, which isn't its primary key and isn't `unique`",
                other.name,
                to.join(", ")
            )),
        }
    }
}

/// One step being applied.
struct Applying<'a> {
    schema: &'a mut Schema,
    lx: &'a Lexed<'a>,
    file: usize,
    step: Span,
}

type Done = Result<(), Vec<SqlError>>;

impl Applying<'_> {
    fn error<X>(&self, span: Span, message: String) -> Result<X, Vec<SqlError>> {
        Err(vec![*self.lx.error(span, message)])
    }

    fn step(&mut self, step: &Step) -> Done {
        match step {
            Step::CreateTable(t) => self.create_table(t),
            Step::CreateIndex(i) => self.create_index(i),
            Step::DropTable(name) => {
                let table = self.table(name)?;
                self.destroys(&table)?;
                let lower = name.text.to_ascii_lowercase();
                self.schema.tables.remove(&lower);
                self.schema.indexes.retain(|_, i| !same(&i.table, &lower));
                Ok(())
            }
            Step::DropIndex(name) => {
                let lower = name.text.to_ascii_lowercase();
                match self.schema.indexes.remove(&lower) {
                    Some(_) => Ok(()),
                    None => self.error(name.span, format!("there is no index `{}`", name.text)),
                }
            }
            Step::RenameTable(from, to) => self.rename_table(from, to),
            Step::AddColumn(table, column) => self.add_column(table, column),
            Step::RenameColumn(table, from, to) => self.rename_column(table, from, to),
            Step::DropColumn(table, column) => self.drop_column(table, column),
            Step::Change(change) => {
                if let Statement::Insert(_) | Statement::Update(_) | Statement::Delete(_) = change {
                    let mut checker = Checker::new(self.schema, self.lx, 0);
                    checker.statement(change);
                    checker.finish()?;
                }
                Ok(())
            }
        }
    }

    /// The name of a table there is.
    fn table(&self, name: &Name) -> Result<String, Vec<SqlError>> {
        if let Some(table) = self.schema.table(&name.text) {
            return Ok(table.name.clone());
        }
        let mut e = self
            .lx
            .error(name.span, format!("there is no table `{}`", name.text));
        let known = self.schema.tables.values().map(|t| t.name.as_str());
        if let Some(near) = suggest(&name.text, known) {
            e = e.fix(self.lx.at(name.span), near);
        }
        Err(vec![*e])
    }

    fn column(&self, table: &Table, name: &Name) -> Result<usize, Vec<SqlError>> {
        if let Some(i) = table.column(&name.text) {
            return Ok(i);
        }
        let mut e = self.lx.error(name.span, no_column(&name.text, &table.name));
        if let Some(near) = suggest(&name.text, table.columns.iter().map(|c| c.name.as_str())) {
            e = e.fix(self.lx.at(name.span), near);
        }
        Err(vec![*e])
    }

    /// Whether the migration's comments say that `what` is destroyed.
    fn destroys(&self, what: &str) -> Done {
        let lower = what.to_ascii_lowercase();
        if self.lx.destroys.contains(&lower) {
            return Ok(());
        }
        let start = self.lx.at(self.step).range.start;
        Err(vec![*self
            .lx
            .error(self.step, format!("this destroys what is in `{what}`"))
            .help(format!(
                "If that is meant, say so in a comment: `-- destroys: {what}`."
            ))
            .fix(
                At::new(start, start),
                format!("-- destroys: {what}\n"),
            )])
    }

    /// Whether a new table or index may have this name.
    fn free(&self, name: &Name) -> Done {
        let lower = name.text.to_ascii_lowercase();
        if kept(&lower) {
            return self.error(
                name.span,
                format!("`{}` means something else in a query", name.text),
            );
        }
        if self.schema.tables.contains_key(&lower) || self.schema.indexes.contains_key(&lower) {
            return self.error(
                name.span,
                format!("there is already a table or an index `{}`", name.text),
            );
        }
        Ok(())
    }

    fn column_name(&self, name: &Name) -> Done {
        let lower = name.text.to_ascii_lowercase();
        if ["rowid", "oid", "_rowid_"].contains(&lower.as_str()) {
            return self.error(
                name.span,
                format!("`{}` is SQLite's own name for a row's number", name.text),
            );
        }
        Ok(())
    }

    fn create_table(&mut self, t: &CreateTable) -> Done {
        self.free(&t.name)?;
        if self.schema.tables.len() >= MAX_TABLES {
            return self.error(
                t.name.span,
                format!("a schema has at most {MAX_TABLES} tables"),
            );
        }
        let mut table = Table {
            name: t.name.text.clone(),
            columns: Vec::new(),
            primary_key: Vec::new(),
            unique: Vec::new(),
            foreign_keys: Vec::new(),
            owner: None,
            checks: Vec::new(),
        };
        let mut primary = None;
        for c in &t.columns {
            self.new_column(&mut table, c)?;
            if let Some(span) = c.primary {
                if primary.replace((vec![c.name.text.clone()], span)).is_some() {
                    return self.error(span, "a table has one primary key".to_string());
                }
            }
        }
        if t.columns.is_empty() {
            return self.error(t.name.span, "a table needs a column".to_string());
        }
        for constraint in &t.constraints {
            match constraint {
                TableConstraint::Primary(names, span) => {
                    let key = self.key(&table, names)?;
                    if primary.replace((key, *span)).is_some() {
                        return self.error(*span, "a table has one primary key".to_string());
                    }
                }
                TableConstraint::Unique(names) => {
                    let key = self.key(&table, names)?;
                    table.unique.push(key);
                }
                TableConstraint::Foreign(names, r) => {
                    let key = self.key(&table, names)?;
                    self.foreign(&mut table, key, r)?;
                }
                TableConstraint::Check(_) => {}
            }
        }
        if let Some((key, _)) = primary {
            // Only the exact words `integer primary key` make SQLite number the rows.
            let one = match key.as_slice() {
                [one] => t.columns.iter().find(|c| same(&c.name.text, one)),
                _ => None,
            };
            let numbered = one.is_some_and(|c| c.spelled_integer) && !t.without_rowid;
            for c in &mut table.columns {
                if key.iter().any(|k| same(k, &c.name)) {
                    c.nullable = false;
                    c.numbered = numbered;
                }
            }
            table.primary_key = key;
        } else if t.without_rowid {
            return self.error(
                t.name.span,
                "a table `without rowid` needs a primary key".to_string(),
            );
        }
        for c in &t.columns {
            let numbered = table
                .column(&c.name.text)
                .is_some_and(|i| table.columns[i].numbered);
            if let (Some(span), false) = (c.autoincrement, numbered) {
                return self.error(
                    span,
                    "`autoincrement` is for an `integer primary key`".to_string(),
                );
            }
        }
        // Once every column is known, since a check may read any of them.
        for c in &t.columns {
            self.rules(&mut table, c)?;
        }
        for constraint in &t.constraints {
            if let TableConstraint::Check(e) = constraint {
                let columns = self.check(&table, e)?;
                table.checks.push(Check {
                    columns,
                    owner: None,
                });
            }
        }
        self.schema
            .tables
            .insert(table.name.to_ascii_lowercase(), table);
        Ok(())
    }

    fn check(&self, table: &Table, e: &Expr) -> Result<Vec<String>, Vec<SqlError>> {
        let mut checker = Checker::new(self.schema, self.lx, 0);
        let columns = checker.check_rule(table, "a `check`", e, true);
        checker.finish()?;
        Ok(columns)
    }

    /// Adds a column to `table`, but for its rules, which may read columns after it.
    fn new_column(&self, table: &mut Table, c: &ColumnDef) -> Done {
        self.column_name(&c.name)?;
        if table.column(&c.name.text).is_some() {
            return self.error(
                c.name.span,
                format!("`{}` already has a column `{}`", table.name, c.name.text),
            );
        }
        table.columns.push(Column {
            name: c.name.text.clone(),
            ty: c.ty,
            nullable: !c.not_null,
            // `default null` leaves the column needing a value.
            default: c
                .default
                .as_ref()
                .is_some_and(|e| !matches!(e.kind, ExprKind::Null)),
            numbered: false,
            collated: c.collate.as_deref().is_some_and(|c| !same(c, "binary")),
        });
        let name = vec![c.name.text.clone()];
        if c.unique.is_some() {
            table.unique.push(name.clone());
        }
        for r in &c.references {
            self.foreign(table, name.clone(), r)?;
        }
        Ok(())
    }

    /// A column's `check`s and its `default`.
    fn rules(&self, table: &mut Table, c: &ColumnDef) -> Done {
        for e in &c.checks {
            let columns = self.check(table, e)?;
            table.checks.push(Check {
                columns,
                owner: Some(c.name.text.to_ascii_lowercase()),
            });
        }
        if let Some(e) = &c.default {
            let mut checker = Checker::new(self.schema, self.lx, 0);
            checker.default_value(&c.name.text, c.ty, !c.not_null, e);
            checker.finish()?;
        }
        Ok(())
    }

    fn key(&self, table: &Table, names: &[Name]) -> Result<Vec<String>, Vec<SqlError>> {
        let mut key: Vec<String> = Vec::new();
        for name in names {
            let column = &table.columns[self.column(table, name)?].name;
            if key.contains(column) {
                return self.error(name.span, format!("`{column}` is in this key twice"));
            }
            key.push(column.clone());
        }
        Ok(key)
    }

    fn foreign(&self, table: &mut Table, columns: Vec<String>, r: &References) -> Done {
        if !r.columns.is_empty() && r.columns.len() != columns.len() {
            return self.error(
                r.span,
                "each column of the key refers to one column".to_string(),
            );
        }
        table.foreign_keys.push(ForeignKey {
            columns,
            table: r.table.text.clone(),
            to: r.columns.iter().map(|c| c.text.clone()).collect(),
            on_delete: r.on_delete,
            on_update: r.on_update,
            place: (self.file, self.lx.at(r.span)),
        });
        Ok(())
    }

    fn create_index(&mut self, i: &CreateIndex) -> Done {
        self.free(&i.name)?;
        if self.schema.indexes.len() >= MAX_INDEXES {
            return self.error(
                i.name.span,
                format!("a schema has at most {MAX_INDEXES} indexes"),
            );
        }
        let table_name = self.table(&i.table)?;
        let Some(table) = self.schema.table(&table_name) else {
            return Ok(());
        };
        let mut index = Index {
            name: i.name.text.clone(),
            table: table_name,
            columns: Vec::new(),
            unique: i.unique,
            whole: i.filter.is_none(),
            folded: Vec::new(),
            reads: Vec::new(),
        };
        let mut checker = Checker::new(self.schema, self.lx, 0);
        for e in &i.columns {
            let mut inner = e;
            while let ExprKind::Unary(Un::Collate, e) = &inner.kind {
                inner = e;
                index.whole = false;
            }
            index
                .reads
                .extend(checker.check_rule(table, "an index", inner, false));
            match &inner.kind {
                ExprKind::Column(None, name) => {
                    if let Some(c) = table.column(&name.text) {
                        let name = &table.columns[c].name;
                        index.columns.push(name.clone());
                        if !std::ptr::eq(inner, e) {
                            index.folded.push(name.clone());
                        }
                    }
                }
                ExprKind::Column(..) | ExprKind::Text(_) | ExprKind::Integer(_) => {
                    checker.fail(e.span, "an index is on columns, by their names alone");
                }
                _ => index.whole = false,
            }
        }
        if let Some(e) = &i.filter {
            index
                .reads
                .extend(checker.check_rule(table, "an index", e, true));
        }
        checker.finish()?;
        self.schema
            .indexes
            .insert(index.name.to_ascii_lowercase(), index);
        Ok(())
    }

    fn rename_table(&mut self, from: &Name, to: &Name) -> Done {
        let old = self.table(from)?;
        self.free(to)?;
        if let Some(mut table) = self.schema.tables.remove(&old.to_ascii_lowercase()) {
            table.name = to.text.clone();
            self.schema
                .tables
                .insert(to.text.to_ascii_lowercase(), table);
        }
        // SQLite rewrites every foreign key that names it, and moves its indexes.
        let keys = self
            .schema
            .tables
            .values_mut()
            .flat_map(|t| &mut t.foreign_keys);
        for key in keys.filter(|k| same(&k.table, &old)) {
            key.table = to.text.clone();
        }
        let indexes = self.schema.indexes.values_mut();
        for index in indexes.filter(|i| same(&i.table, &old)) {
            index.table = to.text.clone();
        }
        Ok(())
    }

    /// The table to change. `table()` has already said there is one.
    fn table_mut(&mut self, name: &str) -> Option<&mut Table> {
        self.schema.table_mut(name)
    }

    fn add_column(&mut self, name: &Name, c: &ColumnDef) -> Done {
        let table = self.table(name)?;
        let Some(mut changed) = self.schema.table(&table).cloned() else {
            return Ok(());
        };
        if changed.columns.len() >= MAX_COLUMNS {
            return self.error(c.span, format!("a table has at most {MAX_COLUMNS} columns"));
        }
        if let Some(span) = c.primary.or(c.unique) {
            let e = self
                .lx
                .error(span, "SQLite can't add a column that is a key".to_string());
            return Err(vec![
                *e.help("Add it without, then `create unique index` on it.")
            ]);
        }
        let literal = |e: &Expr| {
            let inner = match &e.kind {
                ExprKind::Unary(Un::Sign, inner) => &inner.kind,
                kind => kind,
            };
            matches!(
                inner,
                ExprKind::Integer(_)
                    | ExprKind::Real(_)
                    | ExprKind::Text(_)
                    | ExprKind::Null
                    | ExprKind::Bool
            )
        };
        if let Some(e) = c.default.as_ref().filter(|e| !literal(e)) {
            return self.error(
                e.span,
                "the default of an added column is a plain value".to_string(),
            );
        }
        self.new_column(&mut changed, c)?;
        let filled = changed.columns.last().is_some_and(|c| c.default);
        if c.not_null && !filled {
            let e = self.lx.error(
                c.span,
                format!("the rows already there would have no `{}`", c.name.text),
            );
            return Err(vec![
                *e.help("Give it a `default`, or leave out `not null`.")
            ]);
        }
        if let (Some(r), true) = (c.references.first(), filled) {
            return self.error(
                r.span,
                "SQLite can't add a column that refers to a table and has a default".to_string(),
            );
        }
        self.rules(&mut changed, c)?;
        if let Some(table) = self.table_mut(&table) {
            *table = changed;
        }
        Ok(())
    }

    fn rename_column(&mut self, name: &Name, from: &Name, to: &Name) -> Done {
        let table_name = self.table(name)?;
        self.column_name(to)?;
        let Some(table) = self.schema.table(&table_name) else {
            return Ok(());
        };
        let i = self.column(table, from)?;
        if table.column(&to.text).is_some() {
            return self.error(
                to.span,
                format!("`{table_name}` already has a column `{}`", to.text),
            );
        }
        let old = table.columns[i].name.clone();
        let rename = |names: &mut Vec<String>| {
            for name in names.iter_mut().filter(|n| same(n, &old)) {
                name.clone_from(&to.text);
            }
        };
        let lower = to.text.to_ascii_lowercase();
        let rename_read = |names: &mut Vec<String>| {
            for name in names.iter_mut().filter(|n| same(n, &old)) {
                name.clone_from(&lower);
            }
        };
        for table in self.schema.tables.values_mut() {
            let this = same(&table.name, &table_name);
            for key in &mut table.foreign_keys {
                if same(&key.table, &table_name) {
                    rename(&mut key.to);
                }
                if this {
                    rename(&mut key.columns);
                }
            }
            if this {
                table.columns[i].name.clone_from(&to.text);
                if let Some(Owner::By { column, .. } | Owner::Through { column }) = &mut table.owner
                {
                    if same(column, &old) {
                        column.clone_from(&to.text);
                    }
                }
                rename(&mut table.primary_key);
                table.unique.iter_mut().for_each(rename);
                for check in &mut table.checks {
                    rename_read(&mut check.columns);
                    check
                        .owner
                        .iter_mut()
                        .filter(|o| same(o, &old))
                        .for_each(|o| o.clone_from(&lower));
                }
            }
        }
        let indexes = self.schema.indexes.values_mut();
        for index in indexes.filter(|i| same(&i.table, &table_name)) {
            rename(&mut index.columns);
            rename(&mut index.folded);
            rename_read(&mut index.reads);
        }
        Ok(())
    }

    fn drop_column(&mut self, name: &Name, column: &Name) -> Done {
        let table_name = self.table(name)?;
        let Some(table) = self.schema.table(&table_name) else {
            return Ok(());
        };
        let i = self.column(table, column)?;
        let old = table.columns[i].name.clone();
        let has = |names: &[String]| names.iter().any(|n| same(n, &old));
        let of_table = |i: &&Index| same(&i.table, &table_name);
        let used = if has(&table.primary_key) {
            Some("the primary key".to_string())
        } else if table.unique.iter().any(|u| has(u)) {
            Some("a `unique`".to_string())
        } else if table.foreign_keys.iter().any(|k| has(&k.columns)) {
            Some("a foreign key".to_string())
        } else if table
            .checks
            .iter()
            .any(|c| has(&c.columns) && !c.owner.as_ref().is_some_and(|o| same(o, &old)))
        {
            Some("a `check`".to_string())
        } else {
            let mut indexes = self.schema.indexes.values().filter(of_table);
            indexes
                .find(|i| has(&i.reads))
                .map(|i| format!("the index `{}`", i.name))
        };
        if let Some(used) = used {
            return self.error(
                column.span,
                format!("SQLite can't drop `{old}`: it is in {used}"),
            );
        }
        if table.columns.len() == 1 {
            return self.error(column.span, format!("`{old}` is the table's only column"));
        }
        self.destroys(&format!("{table_name}.{old}"))?;
        if let Some(table) = self.table_mut(&table_name) {
            table.columns.remove(i);
            // Whoever's the rows were, nothing in them says it now.
            if let Some(Owner::By { column, .. } | Owner::Through { column }) = &table.owner {
                if same(column, &old) {
                    table.owner = None;
                }
            }
            table
                .checks
                .retain(|c| !c.owner.as_ref().is_some_and(|o| same(o, &old)));
        }
        Ok(())
    }
}
