//! Tokens to a statement, for what Cairn's SQL has. The order in which operators bind is
//! SQLite's (its `parse.y`), so an expression accepted here is the one SQLite reads.
//!
//! It stops at the first error: what comes after one is guesswork. Expressions are in
//! `parse_expr.rs`, and what only a migration may have in `ddl.rs`.

use super::ast::*;
use super::lexer::{Lexed, T};
use super::{Fault, MAX_COLUMNS, MAX_HEIGHT, MAX_LIST, MAX_NESTING};

pub(super) type Res<X> = Result<X, Fault>;

/// Words that are never a name unless in double quotes: SQLite's own, and those that would
/// read as something else in the middle of a query.
const RESERVED: &str = " add all alter and as asc autoincrement between by case cast check \
    collate commit conflict constraint create cross current_date current_time \
    current_timestamp default deferrable delete desc distinct do drop else end escape except \
    exists explain false filter foreign from full glob group having if in index indexed inner \
    insert intersect into is isnull join left like limit match materialized natural not \
    nothing notnull null nulls offset on or order outer over primary raise recursive \
    references regexp returning right select set table then to transaction true union unique \
    update using values when where window with ";

/// The rest of SQLite's words. They may be names, but one right after an expression or a
/// table is taken for a mistake, not for its new name: that needs `as`.
const NEEDS_AS: &str = " abort action after always analyze attach before begin cascade column \
    current database deferred detach each exclude exclusive fail first following for \
    generated groups ignore immediate initially instead key last no of others partition plan \
    pragma preceding query range reindex release rename replace restrict rollback row rows \
    savepoint temp temporary ties trigger unbounded vacuum view virtual within without ";

pub(super) fn listed(list: &str, word: &str) -> bool {
    let word = word.to_ascii_lowercase();
    list.split_ascii_whitespace().any(|w| w == word)
}

/// Those words, each between spaces, for a name that is written for somebody.
pub fn reserved_words() -> &'static str {
    RESERVED
}

pub(super) fn reserved(word: &str) -> bool {
    listed(RESERVED, word)
}

pub(super) struct Parser<'a> {
    pub lx: &'a Lexed<'a>,
    pub i: usize,
    nesting: usize,
    /// The next `{...}`'s number.
    pub holes: u32,
    /// Set where no `{...}` may stand, to what to call the place.
    pub no_holes: Option<&'static str>,
    /// Tables, and `select`s joined by `union`, in the whole statement.
    sources: usize,
    selects: usize,
}

impl<'a> Parser<'a> {
    pub fn new(lx: &'a Lexed<'a>) -> Parser<'a> {
        Parser {
            lx,
            i: 0,
            nesting: 0,
            holes: 0,
            no_holes: None,
            sources: 0,
            selects: 0,
        }
    }

    pub fn kind(&self) -> T {
        self.lx.tokens.get(self.i).map_or(T::End, |t| t.kind)
    }

    pub fn here(&self) -> Span {
        Span {
            from: self.i as u32,
            to: self.i as u32 + 1,
        }
    }

    pub fn since(&self, from: usize) -> Span {
        Span {
            from: from as u32,
            to: self.i as u32,
        }
    }

    /// Whether the token `n` further on is this word or symbol.
    pub fn at(&self, n: usize, text: &str) -> bool {
        let kind = self.lx.tokens.get(self.i + n).map(|t| t.kind);
        matches!(kind, Some(T::Word | T::Symbol))
            && self.lx.slice(self.i + n).eq_ignore_ascii_case(text)
    }

    pub fn is(&self, text: &str) -> bool {
        self.at(0, text)
    }

    pub fn eat(&mut self, text: &str) -> bool {
        let is = self.is(text);
        self.i += usize::from(is);
        is
    }

    pub fn need(&mut self, text: &str) -> Res<()> {
        if self.eat(text) {
            Ok(())
        } else {
            Err(self.expected(&format!("`{text}`")))
        }
    }

    pub fn error(&self, message: impl Into<String>) -> Fault {
        self.lx.error(self.here(), message)
    }

    /// `expected X here`, and what was there.
    pub fn expected(&self, what: &str) -> Fault {
        let found = match self.kind() {
            T::End => "the end of the SQL".to_string(),
            T::Hole => "a `{...}`".to_string(),
            _ => format!("`{}`", super::short(self.lx.slice(self.i))),
        };
        self.error(format!("expected {what}, and found {found}"))
    }

    /// Clauses SQLite has and Cairn's SQL doesn't, said plainly.
    pub fn later(&self, what: &str) -> Fault {
        self.error(format!("{what} isn't in Cairn's SQL"))
    }

    pub fn name(&mut self, what: &str) -> Res<Name> {
        let written = self.lx.slice(self.i);
        let text = match self.kind() {
            T::Word if reserved(written) => {
                let quoted = format!("\"{written}\"");
                return Err(self
                    .expected(what)
                    .label("a word of SQL's own")
                    .help(format!("As a name it needs double quotes: `{quoted}`."))
                    .fix(self.lx.at(self.here()), quoted));
            }
            T::Word => written,
            T::Quoted => written.trim_matches('"'),
            _ => return Err(self.expected(what)),
        };
        let first = text.bytes().next().unwrap_or(b'0');
        if first.is_ascii_digit() || !text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(self
                .error("a name is made of the letters a to z, digits and `_`")
                .help("Double quotes are for names. Text goes in single ones: `'text'`."));
        }
        let lower = text.to_ascii_lowercase();
        if lower.starts_with("_cairn") || lower.starts_with("sqlite_") {
            return Err(self
                .error("names that start with `_cairn` or `sqlite_` belong to the tools")
                .label("not a program's to use"));
        }
        let name = Name {
            text: text.to_string(),
            span: self.here(),
        };
        self.i += 1;
        Ok(name)
    }

    /// `(a, b)`.
    pub fn names(&mut self, what: &str) -> Res<Vec<Name>> {
        self.need("(")?;
        let mut names = Vec::new();
        loop {
            names.push(self.name(what)?);
            if !self.eat(",") {
                break;
            }
        }
        self.need(")")?;
        Ok(names)
    }

    /// Runs `f` one level deeper, or refuses to.
    pub fn nested<X>(&mut self, f: impl FnOnce(&mut Self) -> Res<X>) -> Res<X> {
        if self.nesting >= MAX_NESTING {
            return Err(self.too_deep());
        }
        self.nesting += 1;
        let made = f(self);
        self.nesting -= 1;
        made
    }

    fn too_deep(&self) -> Fault {
        self.error("this SQL is nested too deeply")
            .help("A long run of `or` is shorter as `in (...)`.")
    }

    pub fn make(&self, kind: ExprKind, span: Span) -> Res<Expr> {
        let e = Expr::new(kind, span);
        if e.height > MAX_HEIGHT {
            return Err(self.too_deep());
        }
        Ok(e)
    }

    // ---- select ----

    /// `with a as (...), b as (...)`, or nothing.
    fn with(&mut self) -> Res<Vec<With>> {
        let mut with = Vec::new();
        if !self.eat("with") {
            return Ok(with);
        }
        if self.is("recursive") {
            return Err(self
                .later("`with recursive`")
                .help("A query that calls itself can run for ever, and nothing can stop it."));
        }
        loop {
            let name = self.name("a name")?;
            let columns = match self.is("(") {
                true => self.names("a column's name")?,
                false => Vec::new(),
            };
            self.need("as")?;
            self.need("(")?;
            let select = self.nested(|p| p.select())?;
            self.need(")")?;
            with.push(With {
                name,
                columns,
                select,
            });
            if !self.eat(",") {
                return Ok(with);
            }
        }
    }

    pub fn select(&mut self) -> Res<Select> {
        let start = self.i;
        let with = self.with()?;
        self.select_after(with, start)
    }

    fn select_after(&mut self, with: Vec<With>, start: usize) -> Res<Select> {
        let mut cores = vec![self.core()?];
        loop {
            if self.eat("union") {
                self.eat("all");
            } else if !self.eat("intersect") && !self.eat("except") {
                break;
            }
            cores.push(self.core()?);
        }
        let mut order = Vec::new();
        if self.eat("order") {
            self.need("by")?;
            let before = self.no_holes.replace("`order by`");
            loop {
                order.push(self.expr()?);
                if !self.eat("asc") {
                    self.eat("desc");
                }
                if self.eat("nulls") && !self.eat("first") {
                    self.need("last")?;
                }
                if !self.eat(",") {
                    break;
                }
            }
            self.no_holes = before;
        }
        let (mut limit, mut offset) = (None, None);
        if self.eat("limit") {
            limit = Some(self.expr()?);
            if self.is(",") {
                return Err(self
                    .later("`limit` with a comma")
                    .help("Write `limit 20 offset 40`."));
            }
            if self.eat("offset") {
                offset = Some(self.expr()?);
            }
        }
        let mut height = 0;
        let mut seen = |e: &Expr| height = height.max(e.height);
        for core in &cores {
            for item in &core.items {
                if let Item::Expr(e, ..) = item {
                    seen(e);
                }
            }
            core.from.iter().flat_map(|f| &f.on).for_each(&mut seen);
            core.filter.iter().for_each(&mut seen);
            core.group.iter().for_each(&mut seen);
            core.having.iter().for_each(&mut seen);
        }
        order
            .iter()
            .chain(&limit)
            .chain(&offset)
            .for_each(&mut seen);
        let inner = cores.iter().flat_map(|c| &c.from).map(|f| match &f.source {
            Source::Select(s) => s.height,
            Source::Table(_) => 0,
        });
        height = inner
            .chain(with.iter().map(|w| w.select.height))
            .fold(height, u16::max);
        if height >= MAX_HEIGHT {
            return Err(self.too_deep());
        }
        Ok(Select {
            with,
            cores,
            order,
            limit,
            offset,
            span: self.since(start),
            height: height + 1,
        })
    }

    fn core(&mut self) -> Res<Core> {
        let start = self.i;
        self.need("select")?;
        self.selects += 1;
        if self.selects > MAX_LIST {
            return Err(self.error("this SQL has too many `select`s"));
        }
        self.eat("distinct");
        let items = self.items()?;
        let mut from = Vec::new();
        if self.eat("from") {
            from.push(self.source(false)?);
            while let Some(left) = self.join()? {
                from.push(left);
            }
        }
        let filter = self.clause("where")?;
        let mut group = Vec::new();
        if self.eat("group") {
            self.need("by")?;
            loop {
                group.push(self.expr()?);
                if !self.eat(",") {
                    break;
                }
            }
            if group.len() > MAX_LIST {
                return Err(self.error("this groups by too many values"));
            }
        }
        let having = self.clause("having")?;
        if self.is("window") {
            return Err(self.later("`window`"));
        }
        Ok(Core {
            items,
            from,
            filter,
            group,
            having,
            span: self.since(start),
        })
    }

    fn clause(&mut self, word: &str) -> Res<Option<Expr>> {
        match self.eat(word) {
            true => self.expr().map(Some),
            false => Ok(None),
        }
    }

    fn items(&mut self) -> Res<Vec<Item>> {
        let mut items = Vec::new();
        loop {
            let start = self.i;
            if self.eat("*") {
                items.push(Item::Star(self.since(start)));
            } else if self.at(1, ".") && self.at(2, "*") {
                items.push(Item::TableStar(self.name("a table's name")?));
                self.i += 2;
            } else {
                let e = self.expr()?;
                let span = self.since(start);
                items.push(Item::Expr(e, self.alias()?, span));
            }
            if !self.eat(",") {
                return Ok(items);
            }
            if items.len() >= MAX_COLUMNS {
                return Err(self.error(format!("this selects over {MAX_COLUMNS} columns")));
            }
        }
    }

    /// `as name`, or a name on its own.
    fn alias(&mut self) -> Res<Option<Name>> {
        if self.eat("as") {
            return self.name("a name").map(Some);
        }
        let written = self.lx.slice(self.i);
        let named = match self.kind() {
            T::Quoted => true,
            T::Word => !reserved(written) && !listed(NEEDS_AS, written),
            _ => false,
        };
        match named {
            true => self.name("a name").map(Some),
            false => Ok(None),
        }
    }

    /// The next table joined to those before it, if there is one.
    fn join(&mut self) -> Res<Option<From>> {
        if self.eat(",") {
            return self.source(false).map(Some);
        }
        for word in ["natural", "right", "full"] {
            if self.is(word) {
                return Err(self
                    .later(&format!("`{word} join`"))
                    .help("It has `join`, `left join` and `cross join`."));
            }
        }
        if self.eat("cross") {
            self.need("join")?;
            return self.source(false).map(Some);
        }
        let left = self.eat("left");
        if left {
            self.eat("outer");
        } else if !self.eat("inner") && !self.is("join") {
            return Ok(None);
        }
        self.need("join")?;
        let mut from = self.source(left)?;
        if self.is("using") {
            return Err(self
                .later("`using`")
                .help("Say it with `on`: `on orders.id = lines.order_id`."));
        }
        if !self.eat("on") {
            return Err(self
                .expected("`on`, saying which rows go together")
                .help("To pair every row with every other, write `cross join`."));
        }
        from.on = Some(self.expr()?);
        Ok(Some(from))
    }

    fn source(&mut self, left: bool) -> Res<From> {
        let start = self.i;
        self.sources += 1;
        if self.sources > super::MAX_SOURCES {
            return Err(self.error("this SQL reads too many tables at once"));
        }
        let source = if self.eat("(") {
            if !self.is("select") && !self.is("with") {
                return Err(self.expected("`select`"));
            }
            let select = self.nested(|p| p.select())?;
            self.need(")")?;
            Source::Select(Box::new(select))
        } else {
            let name = self.table()?;
            if self.is("(") {
                return Err(self.later("a function in place of a table"));
            }
            Source::Table(name)
        };
        let alias = self.alias()?;
        if self.is("indexed") || (self.is("not") && self.at(1, "indexed")) {
            return Err(self.later("`indexed by`"));
        }
        Ok(From {
            source,
            alias,
            left,
            on: None,
            span: self.since(start),
        })
    }

    pub fn table(&mut self) -> Res<Name> {
        let name = self.name("a table's name")?;
        if self.is(".") {
            return Err(self
                .later("a database's name before a table's")
                .help("There is one database: write the table's name alone."));
        }
        Ok(name)
    }

    // ---- Statements ----

    /// The one statement of a query, and nothing after it.
    pub fn query(&mut self) -> Res<Statement> {
        let statement = self.statement()?;
        let one = self.eat(";");
        if self.kind() != T::End {
            return Err(match one {
                true => self
                    .error("a query is one statement, and this has another after its `;`")
                    .help("Run each on its own. `db.Transaction` keeps them together."),
                false => self.expected("the end of the query"),
            });
        }
        Ok(statement)
    }

    pub fn statement(&mut self) -> Res<Statement> {
        let start = self.i;
        let with = self.with()?;
        if self.is("select") {
            return Ok(Statement::Select(Box::new(self.select_after(with, start)?)));
        }
        if self.eat("insert") {
            return Ok(Statement::Insert(Box::new(self.insert(with)?)));
        }
        if self.is("replace") {
            return Err(self
                .later("`replace into`")
                .help("It deletes the old row first. Write `insert into ... on conflict (...) do update set ...`."));
        }
        if self.eat("update") {
            self.or_something()?;
            let target = self.target()?;
            self.need("set")?;
            let set = self.assignments()?;
            if self.is("from") {
                return Err(self
                    .later("`update ... from`")
                    .help("Read the other table in a subquery: `set total = (select ...)`."));
            }
            let filter = self.clause("where")?;
            return Ok(Statement::Update(Box::new(Update {
                with,
                target,
                set,
                filter,
                span: self.since(start),
                returning: self.returning()?,
            })));
        }
        if self.eat("delete") {
            self.need("from")?;
            let target = self.target()?;
            let filter = self.clause("where")?;
            return Ok(Statement::Delete(Box::new(Delete {
                with,
                target,
                filter,
                span: self.since(start),
                returning: self.returning()?,
            })));
        }
        Err(self.expected("`select`, `insert`, `update` or `delete`"))
    }

    /// `insert or replace`, `update or ignore`.
    fn or_something(&mut self) -> Res<()> {
        if !self.is("or") {
            return Ok(());
        }
        Err(self
            .later("`or replace`, `or ignore` and the like")
            .help("Write `on conflict (...) do nothing`, or `do update set ...`."))
    }

    fn target(&mut self) -> Res<Target> {
        let table = self.table()?;
        let alias = match self.eat("as") {
            true => Some(self.name("a name")?),
            false => None,
        };
        Ok(Target { table, alias })
    }

    fn assignments(&mut self) -> Res<Vec<(Name, Expr)>> {
        let mut set = Vec::new();
        loop {
            if self.is("(") {
                return Err(self.later("setting several columns at once"));
            }
            let name = self.name("a column's name")?;
            self.need("=")?;
            set.push((name, self.expr()?));
            if !self.eat(",") {
                return Ok(set);
            }
        }
    }

    fn returning(&mut self) -> Res<Vec<Item>> {
        match self.eat("returning") {
            true => self.items(),
            false => Ok(Vec::new()),
        }
    }

    fn insert(&mut self, with: Vec<With>) -> Res<Insert> {
        self.or_something()?;
        self.need("into")?;
        let target = self.target()?;
        let columns = match self.is("(") {
            true => Some(self.names("a column's name")?),
            false => None,
        };
        let rows = if self.eat("default") {
            self.need("values")?;
            Rows::Defaults
        } else if self.eat("values") {
            let mut rows = Vec::new();
            loop {
                let start = self.i;
                self.need("(")?;
                let mut row = Vec::new();
                loop {
                    row.push(self.expr()?);
                    if !self.eat(",") {
                        break;
                    }
                }
                self.need(")")?;
                rows.push((row, self.since(start)));
                if !self.eat(",") {
                    break;
                }
            }
            Rows::Values(rows)
        } else if self.is("select") || self.is("with") {
            Rows::Select(Box::new(self.select()?))
        } else {
            return Err(self.expected("`values` or `select`"));
        };
        let conflict = match self.is("on") {
            true => Some(self.conflict(&rows)?),
            false => None,
        };
        Ok(Insert {
            with,
            target,
            columns,
            rows,
            conflict,
            returning: self.returning()?,
        })
    }

    fn conflict(&mut self, rows: &Rows) -> Res<Conflict> {
        if let Rows::Defaults = rows {
            return Err(self.later("`on conflict` after `default values`"));
        }
        // SQLite takes the `on` after `select * from a` for a join's.
        if let Rows::Select(s) = rows {
            let last = s.cores.last();
            if last.is_some_and(|c| c.filter.is_none()) {
                let before = Span {
                    from: s.span.from,
                    to: last.map_or(s.span.to, |c| c.span.to),
                };
                let error = self.error("SQLite needs a `where` before this `on conflict`");
                let error = error.help("Without one it takes `on` for a join's.");
                return Err(match last.is_some_and(|c| c.group.is_empty()) {
                    true => error.fix(self.lx.after(before), " where true"),
                    false => error,
                });
            }
        }
        let start = self.i;
        self.need("on")?;
        self.need("conflict")?;
        let columns = match self.is("(") {
            true => self.names("a column's name")?,
            false => Vec::new(),
        };
        if self.is("where") {
            return Err(self.later("`where` right after `on conflict (...)`"));
        }
        self.need("do")?;
        let mut conflict = Conflict {
            columns,
            span: self.since(start),
            set: Vec::new(),
            filter: None,
        };
        if !self.eat("nothing") {
            if !self.eat("update") {
                return Err(self.expected("`nothing` or `update`"));
            }
            self.need("set")?;
            conflict.set = self.assignments()?;
            conflict.filter = self.clause("where")?;
        }
        if self.is("on") {
            return Err(self.later("a second `on conflict`"));
        }
        Ok(conflict)
    }
}
