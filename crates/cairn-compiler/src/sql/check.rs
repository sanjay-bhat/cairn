//! Statements checked against the schema: which tables and columns each name means, what
//! may be left out, and what the rows are. Expressions are in `expr.rs`.
//!
//! A name is looked up as SQLite looks it up (its `resolve.c`). Where SQLite's own rule
//! would surprise, or this can't follow it, the query is refused rather than read some other
//! way.

use super::ast::{
    Conflict, Core, Expr, ExprKind, From, Insert, Item, Name, Rows, Select, Span, SqlType,
    Statement, Target, Un, Update, With,
};
use super::expr::{Ty, Val, Want};
use super::lexer::Lexed;
use super::schema::{Schema, Table};
use super::{Kind, Param, SqlError, MAX_COLUMNS, MAX_ERRORS};
use crate::check::symbols::suggest;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// The columns of a table, or of a `select` that stands for one.
#[derive(Default)]
pub struct Columns {
    pub list: Vec<(String, SqlType, bool)>,
    /// By name in small letters.
    index: HashMap<String, usize>,
    /// Which make up a table's primary key.
    key: Vec<usize>,
}

impl Columns {
    fn of(table: &Table) -> Columns {
        let mut columns = Columns::default();
        for c in &table.columns {
            columns.push(c.name.clone(), c.ty, c.nullable);
        }
        let key = table.primary_key.iter();
        columns.key = key.filter_map(|name| columns.find(name)).collect();
        columns
    }

    /// `false` if there is one of that name.
    fn push(&mut self, name: String, ty: SqlType, null: bool) -> bool {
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
    fn new(sources: Vec<Source>) -> Level {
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
    /// Whether `as` gave the name.
    alias: bool,
    pub span: Span,
    pub val: Val,
    /// The column it is, if it is one of this `select`'s tables' own.
    column: Option<(usize, usize)>,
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
    withs: Vec<(String, Rc<Columns>)>,
    /// Names of the `with` being read that have no columns yet.
    unready: Vec<String>,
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
                    return Err(vec![self.lx.error(
                        Span::default(),
                        "the type of a `{...}` can't be worked out",
                    )])
                }
            }
        }
        Ok((params, self.tables.into_values().collect()))
    }

    pub fn report(&mut self, e: SqlError) {
        // An expression that is grouped by and selected is read twice.
        if self.errors.len() < MAX_ERRORS && !self.errors.contains(&e) {
            self.errors.push(e);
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
    fn table(&mut self, name: &Name, kind: Kind) -> Option<&'a Table> {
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

    fn source(&mut self, from: &From) -> Option<Source> {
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
                    Some(w) => w.1.clone(),
                    None => Rc::new(Columns::of(self.table(name, Kind::Read)?)),
                };
                (lower, columns)
            }
            super::ast::Source::Select(select) => {
                let outs = self.select(select, None);
                (String::new(), Rc::new(self.derived(&outs, &[], from.span)))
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
        })
    }

    /// The columns others see of a `select` that stands for a table.
    fn derived(&mut self, outs: &[Out], names: &[Name], span: Span) -> Columns {
        let mut columns = Columns::default();
        if !names.is_empty() && names.len() != outs.len() {
            self.fail(
                span,
                format!(
                    "this names {} columns, and its `select` has {}",
                    names.len(),
                    outs.len()
                ),
            );
            return columns;
        }
        for (i, out) in outs.iter().enumerate() {
            let name = match names.get(i) {
                Some(name) => Some(name.text.clone()),
                None => out.name.clone(),
            };
            let Some(name) = name else {
                let e = self.lx.error(out.span, "this column needs a name");
                self.report(e.help("Give it one with `as`: `count(*) as orders`."));
                continue;
            };
            let Some(ty) = self.settled(out) else {
                continue;
            };
            if !columns.push(name.clone(), ty, out.val.null) {
                self.twice(out.span, &name);
            }
        }
        columns
    }

    fn twice(&mut self, span: Span, name: &str) {
        let e = self
            .lx
            .error(span, format!("two columns are called `{name}`"));
        self.report(e.help("Give one another name with `as`."));
    }

    /// The type of a column, or an error if it is always null.
    fn settled(&mut self, out: &Out) -> Option<SqlType> {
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

    // ---- select ----

    /// Reads `with`, and leaves its names for what follows. `end_with` takes them away.
    fn with(&mut self, with: &[With]) -> usize {
        let before = self.withs.len();
        let waiting = self.unready.len();
        for w in with {
            let lower = w.name.text.to_ascii_lowercase();
            let taken = self.withs.iter().any(|x| x.0 == lower) || self.unready.contains(&lower);
            // SQLite would read the table's name inside the `with` as the `with` itself.
            if taken || self.schema.table(&lower).is_some() || super::schema::kept(&lower) {
                let e = self
                    .lx
                    .error(w.name.span, format!("`{}` is already a table", w.name.text));
                self.report(e.help("Give this one a name of its own."));
            }
            self.unready.push(lower);
        }
        for w in with {
            // It stands alone: it doesn't see the query it is used in.
            let levels = std::mem::take(&mut self.levels);
            let tracks = std::mem::take(&mut self.tracks);
            let outs = self.select(&w.select, None);
            self.levels = levels;
            self.tracks = tracks;
            let columns = self.derived(&outs, &w.columns, w.name.span);
            if self.unready.len() > waiting {
                let name = self.unready.remove(waiting);
                self.withs.push((name, Rc::new(columns)));
            }
        }
        before
    }

    /// The columns of a `select`. `wants` are the types its place asks for, for a `{...}`
    /// that stands alone in it.
    pub fn select(&mut self, select: &Select, wants: Option<&[Want]>) -> Vec<Out> {
        let before = self.with(&select.with);
        let mut outs: Vec<Out> = Vec::new();
        for (i, core) in select.cores.iter().enumerate() {
            if i == 0 {
                outs = self.core(core, wants, select);
                continue;
            }
            // A `{...}` in a later one takes its type from the first.
            let first: Vec<Want> = outs
                .iter()
                .enumerate()
                .map(|(i, o)| Want {
                    ty: o.val.ty.known().or(wants.and_then(|w| w.get(i)?.ty)),
                    null: false,
                })
                .collect();
            let more = self.core(core, Some(&first), select);
            if more.len() != outs.len() {
                self.fail(
                    core.span,
                    format!(
                        "this `select` has {} columns, and the first has {}",
                        more.len(),
                        outs.len()
                    ),
                );
                continue;
            }
            for (out, other) in outs.iter_mut().zip(more) {
                out.val.ty = self.join(out.val.ty, other.val.ty, other.span);
                out.val.null |= other.val.null;
            }
        }
        // `limit` sees no table, not even an outer one's.
        let levels = std::mem::take(&mut self.levels);
        for e in select.limit.iter().chain(&select.offset) {
            let val = self.expr(e, Want::of(SqlType::Integer));
            self.whole(val, e.span, "a limit");
            if val.null && val.ty != Ty::Bad {
                self.fail(e.span, "a limit can't be null, and this can");
            }
        }
        self.levels = levels;
        self.withs.truncate(before);
        outs
    }

    fn core(&mut self, core: &Core, wants: Option<&[Want]>, select: &Select) -> Vec<Out> {
        // A `select` in `from` sees the queries around this one, and not its neighbours.
        let sources: Vec<Option<Source>> = core.from.iter().map(|f| self.source(f)).collect();
        let whole = sources.iter().all(|s| s.is_some());
        let mut level = Level::new(Vec::new());
        for item in &core.items {
            if let Item::Expr(_, Some(alias), _) = item {
                level.aliases.push((alias.text.to_ascii_lowercase(), None));
            }
        }
        self.levels.push(level);
        for (source, from) in sources.into_iter().zip(&core.from) {
            if let Some(source) = source {
                self.join_source(source, from.span);
            }
        }
        if !whole {
            // Every column of the table that isn't there would be another error.
            self.levels.pop();
            return Vec::new();
        }
        for (i, from) in core.from.iter().enumerate() {
            if let Some(on) = &from.on {
                if let Some(level) = self.levels.last_mut() {
                    level.joined = i + 1;
                }
                self.condition(on);
            }
        }
        if let Some(level) = self.levels.last_mut() {
            level.joined = usize::MAX;
        }
        core.filter.iter().for_each(|e| self.condition(e));
        self.group(core);

        let aggregate = core.items.iter().any(|i| match i {
            Item::Expr(e, ..) => e.aggregate,
            _ => false,
        });
        let last = self.levels.len() - 1;
        if aggregate || !core.group.is_empty() {
            self.levels[last].mode = Mode::Group;
        }
        let outs = self.items(&core.items, wants);
        let mut vals = outs.iter().filter(|o| o.alias).map(|o| o.val);
        for alias in &mut self.levels[last].aliases {
            alias.1 = vals.next();
        }
        if let Some(having) = &core.having {
            match self.levels[last].mode {
                Mode::Row => {
                    let e = self
                        .lx
                        .error(having.span, "`having` is for groups, and this has none");
                    self.report(e.help("To choose rows, use `where`."));
                }
                _ => self.condition(having),
            }
        }
        if std::ptr::eq(core, &select.cores[0]) {
            self.order(&select.order, &outs, select.cores.len() > 1);
        }
        self.levels.pop();
        outs
    }

    fn join_source(&mut self, source: Source, span: Span) {
        let Some(level) = self.levels.last_mut() else {
            return;
        };
        let taken = !source.name.is_empty() && level.sources.iter().any(|s| s.name == source.name);
        let name = source.name.clone();
        level.sources.push(source);
        if taken {
            let e = self
                .lx
                .error(span, format!("two tables here are called `{name}`"));
            self.report(e.help("Give one another name with `as`."));
        }
    }

    fn group(&mut self, core: &Core) {
        let (mut keys, mut key_spans) = (Vec::new(), Vec::new());
        for term in &core.group {
            // A number is a column of the result; a name is a table's column first, and
            // then a column of the result.
            let mut e = term;
            if let Some(n) = number(term) {
                let starred = core.items.iter().any(|i| !matches!(i, Item::Expr(..)));
                let item = usize::try_from(n.wrapping_sub(1))
                    .ok()
                    .and_then(|n| core.items.get(n));
                match item {
                    Some(Item::Expr(item, ..)) if !starred => e = item,
                    _ => {
                        self.fail(term.span, "this isn't the number of a selected column");
                        continue;
                    }
                }
            } else if let ExprKind::Column(None, name) = &term.kind {
                let lower = name.text.to_ascii_lowercase();
                let sources = self.levels.last().map_or(&[][..], |l| &l.sources);
                let column = sources.iter().any(|s| s.columns.find(&lower).is_some());
                let item = core.items.iter().find_map(|i| match i {
                    Item::Expr(e, Some(alias), _) if alias.text.eq_ignore_ascii_case(&lower) => {
                        Some(e)
                    }
                    _ => None,
                });
                if let (false, Some(item)) = (column, item) {
                    e = item;
                }
            }
            if self.constant(e) {
                continue;
            }
            self.expr(e, Want::default());
            match &e.kind {
                ExprKind::Column(table, name) => {
                    let last = self.levels.len() - 1;
                    if let Some((level, source, column)) = self.find(table.as_ref(), name) {
                        if level == last {
                            keys.push((source, column));
                        }
                    }
                }
                _ => key_spans.push(e.span),
            }
        }
        if let Some(level) = self.levels.last_mut() {
            level.keys = keys;
            level.key_spans = key_spans;
            level.grouped = !core.group.is_empty();
        }
    }

    /// Refuses text or a number where rows are grouped or sorted by it: `order by 'name'`
    /// sorts by nothing.
    fn constant(&mut self, e: &Expr) -> bool {
        let constant = matches!(e.kind, ExprKind::Text(_) | ExprKind::Real(_));
        if constant {
            let e = self
                .lx
                .error(e.span, "this is the same for every row, so it does nothing");
            self.report(e.help("A column's name takes no quotes, or double ones."));
        }
        constant
    }

    fn items(&mut self, items: &[Item], wants: Option<&[Want]>) -> Vec<Out> {
        let mut outs = Vec::new();
        let last = self.levels.len() - 1;
        for item in items {
            let (span, table) = match item {
                Item::Star(span) => (*span, None),
                Item::TableStar(name) => (name.span, Some(name)),
                Item::Expr(e, alias, span) => {
                    let want = wants.and_then(|w| w.get(outs.len()).copied());
                    let val = self.expr(e, want.unwrap_or_default());
                    let (mut name, mut column) = (None, None);
                    if let ExprKind::Column(table, n) = &e.kind {
                        if let Some((l, s, c)) = self.find(table.as_ref(), n) {
                            name = Some(self.levels[l].sources[s].columns.list[c].0.clone());
                            column = (l == last).then_some((s, c));
                        }
                    }
                    outs.push(Out {
                        name: alias.as_ref().map(|a| a.text.clone()).or(name),
                        alias: alias.is_some(),
                        span: *span,
                        val,
                        column,
                    });
                    continue;
                }
            };
            let sources = &self.levels[last].sources;
            let chosen = sources.iter().enumerate().filter(|(_, s)| {
                !s.hidden && table.is_none_or(|t| t.text.eq_ignore_ascii_case(&s.name))
            });
            let mut found = Vec::new();
            for (i, s) in chosen {
                found.extend(s.columns.list.iter().enumerate().map(|(c, col)| {
                    let val = Val {
                        ty: Ty::Is(col.1),
                        null: col.2 || s.null,
                    };
                    (i, c, col.0.clone(), val)
                }));
            }
            if found.is_empty() {
                self.fail(span, "there is no such table in this query to select from");
            }
            if outs.len() + found.len() > MAX_COLUMNS {
                self.fail(span, format!("this selects over {MAX_COLUMNS} columns"));
                return outs;
            }
            for (s, c, name, val) in found {
                self.bare(last, s, c, &name, span);
                outs.push(Out {
                    name: Some(name),
                    alias: false,
                    span,
                    val,
                    column: Some((s, c)),
                });
            }
        }
        if outs.len() > MAX_COLUMNS {
            self.fail(
                outs[0].span,
                format!("this selects over {MAX_COLUMNS} columns"),
            );
        }
        outs
    }

    fn order(&mut self, order: &[Expr], outs: &[Out], union: bool) {
        for term in order {
            let mut e = term;
            while let ExprKind::Unary(Un::Collate, inner) = &e.kind {
                e = inner;
            }
            if let Some(n) = number(e) {
                if n < 1 || n > outs.len() as i64 {
                    self.fail(term.span, "this isn't the number of a selected column");
                }
                continue;
            }
            if self.constant(e) {
                continue;
            }
            // Here a name is a column of the result first.
            let name = match &e.kind {
                ExprKind::Column(None, name) => Some(name),
                _ => None,
            };
            let given = name.is_some_and(|n| {
                let named = |o: &Out| {
                    o.name
                        .as_ref()
                        .is_some_and(|x| x.eq_ignore_ascii_case(&n.text))
                };
                outs.iter().any(|o| o.alias && named(o))
            });
            if given {
                continue;
            }
            if !union {
                self.expr(term, Want::default());
                continue;
            }
            // The rows of a `union` have no tables to look in, only their own columns.
            let last = self.levels.len() - 1;
            let found = match &e.kind {
                ExprKind::Column(table, name) => self.find(table.as_ref(), name),
                _ => None,
            };
            let selected = found.is_some_and(|(l, s, c)| {
                l == last && outs.iter().any(|o| o.column == Some((s, c)))
            });
            if !selected {
                let e = self.lx.error(
                    term.span,
                    "rows of a `union` are sorted by a selected column's name",
                );
                self.report(e.help("Name the column with `as` in the first `select`."));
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

    fn target(table: &Table, target: &Target) -> Source {
        let name = target.alias.as_ref().unwrap_or(&target.table);
        Source {
            name: name.text.to_ascii_lowercase(),
            columns: Rc::new(Columns::of(table)),
            null: false,
            hidden: false,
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
        let level = Level::new(vec![Self::target(table, target)]);
        self.levels.push(level);
        self.set(table, set);
        filter.iter().for_each(|e| self.condition(e));
        let outs = self.returning(returning);
        self.levels.pop();
        outs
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

    /// A value going into a column.
    fn assign(&mut self, column: &str, ty: SqlType, null: bool, e: &Expr) {
        let val = self.expr(e, Want { ty: Some(ty), null });
        self.stored(column, ty, null, val, e.span);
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
        match &insert.rows {
            Rows::Defaults => {}
            Rows::Values(rows) => {
                for (row, span) in rows {
                    if !count(self, row.len(), *span) {
                        continue;
                    }
                    for ((e, i), want) in row.iter().zip(&into).zip(&wants) {
                        let c = &table.columns[*i];
                        self.assign(&c.name, c.ty, want.null, e);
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
                }
            }
        }
        if let Some(conflict) = &insert.conflict {
            self.conflict(table, &insert.target, conflict);
        }
        let level = Level::new(vec![Self::target(table, &insert.target)]);
        self.levels.push(level);
        let outs = self.returning(&insert.returning);
        self.levels.pop();
        outs
    }

    fn conflict(&mut self, table: &Table, target: &Target, conflict: &Conflict) {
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
        let mut excluded = Self::target(table, target);
        excluded.name = "excluded".to_string();
        excluded.hidden = true;
        let level = Level::new(vec![Self::target(table, target), excluded]);
        self.levels.push(level);
        self.set(table, &conflict.set);
        conflict.filter.iter().for_each(|e| self.condition(e));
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

/// A whole number, with its sign: in `order by`, SQLite takes one for a column's place.
fn number(e: &Expr) -> Option<i64> {
    match &e.kind {
        ExprKind::Integer(n) => Some(*n),
        // `-1` is out of range whatever its value, and so is `+0`.
        ExprKind::Unary(Un::Sign, inner) => number(inner).map(|_| 0),
        _ => None,
    }
}
