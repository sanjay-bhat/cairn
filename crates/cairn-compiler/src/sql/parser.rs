//! Tokens to a statement, for what Cairn's SQL has. The order in which operators bind is
//! SQLite's (its `parse.y`), so an expression accepted here is the one SQLite reads.
//!
//! It stops at the first error: what comes after one is guesswork. Migrations have their own
//! statements, in `ddl.rs`.

use super::ast::*;
use super::lexer::{Lexed, T};
use super::{SqlError, MAX_HEIGHT, MAX_LIST, MAX_NESTING};

pub(super) type Res<X> = Result<X, SqlError>;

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

/// How tightly an operator binds, loosest first.
const OR: u8 = 1;
const AND: u8 = 2;
const NOT: u8 = 3;
const EQUAL: u8 = 4;
const ORDER: u8 = 5;
const BITS: u8 = 6;
const ADD: u8 = 7;
const MUL: u8 = 8;
const CONCAT: u8 = 9;

fn listed(list: &str, word: &str) -> bool {
    let word = word.to_ascii_lowercase();
    list.split_ascii_whitespace().any(|w| w == word)
}

pub(super) fn reserved(word: &str) -> bool {
    listed(RESERVED, word)
}

pub(super) struct Parser<'a> {
    pub lx: &'a Lexed<'a>,
    pub i: usize,
    nesting: usize,
    /// The next `{...}`'s number.
    holes: u32,
    /// Set where no `{...}` may stand, to what to call the place.
    no_holes: Option<&'static str>,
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

    pub fn error(&self, message: impl Into<String>) -> SqlError {
        self.lx.error(self.here(), message)
    }

    /// `expected X here`, and what was there.
    pub fn expected(&self, what: &str) -> SqlError {
        let found = match self.kind() {
            T::End => "the end of the SQL".to_string(),
            T::Hole => "a `{...}`".to_string(),
            _ => format!("`{}`", super::short(self.lx.slice(self.i))),
        };
        self.error(format!("expected {what}, and found {found}"))
    }

    /// Clauses SQLite has and Cairn's SQL doesn't, said plainly.
    pub fn later(&self, what: &str) -> SqlError {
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
    fn nested<X>(&mut self, f: impl FnOnce(&mut Self) -> Res<X>) -> Res<X> {
        if self.nesting >= MAX_NESTING {
            return Err(self.too_deep());
        }
        self.nesting += 1;
        let made = f(self);
        self.nesting -= 1;
        made
    }

    fn too_deep(&self) -> SqlError {
        self.error("this SQL is nested too deeply")
            .help("A long run of `or` is shorter as `in (...)`.")
    }

    fn make(&self, kind: ExprKind, span: Span) -> Res<Expr> {
        let e = Expr::new(kind, span);
        if e.height > MAX_HEIGHT {
            return Err(self.too_deep());
        }
        Ok(e)
    }

    // ---- Expressions ----

    pub fn expr(&mut self) -> Res<Expr> {
        self.binding(OR)
    }

    /// An expression of operators that bind at least as tightly as `min`.
    fn binding(&mut self, min: u8) -> Res<Expr> {
        self.nested(|p| p.operators(min))
    }

    fn operators(&mut self, min: u8) -> Res<Expr> {
        let start = self.i;
        let mut left = if min <= NOT && self.eat("not") {
            let e = self.binding(NOT)?;
            self.make(ExprKind::Unary(Un::Not, Box::new(e)), self.since(start))?
        } else {
            self.prefix()?
        };
        loop {
            let op = self.here();
            let symbol = self.lx.slice(self.i);
            let (power, bin) = match (self.kind(), symbol) {
                (T::Symbol, "||") => (CONCAT, Bin::Concat),
                (T::Symbol, "*") => (MUL, Bin::Arith),
                (T::Symbol, "/") => (MUL, Bin::Div),
                (T::Symbol, "%") => (MUL, Bin::Rem),
                (T::Symbol, "+" | "-") => (ADD, Bin::Arith),
                (T::Symbol, "&" | "|" | "<<" | ">>") => (BITS, Bin::Bits),
                (T::Symbol, "<" | "<=" | ">" | ">=") => (ORDER, Bin::Order),
                (T::Symbol, "=" | "==") => (EQUAL, Bin::Eq),
                (T::Symbol, "<>" | "!=") => (EQUAL, Bin::NotEq),
                _ if self.is("and") => (AND, Bin::And),
                _ if self.is("or") => (OR, Bin::Or),
                _ if self.is("is") => (EQUAL, Bin::Is),
                _ => {
                    if min > EQUAL || !self.test_word() {
                        return Ok(left);
                    }
                    left = self.test(left, start)?;
                    continue;
                }
            };
            if power < min {
                return Ok(left);
            }
            self.i += 1;
            let bin = match bin {
                Bin::Is if self.eat("not") => Bin::IsNot,
                _ => bin,
            };
            let right = self.binding(power + 1)?;
            let kind = ExprKind::Binary(bin, op, Box::new(left), Box::new(right));
            left = self.make(kind, self.since(start))?;
        }
    }

    /// Whether `in`, `like`, `glob` or `between` comes next, with `not` or without.
    fn test_word(&self) -> bool {
        let n = usize::from(self.is("not"));
        ["in", "like", "glob", "between"]
            .iter()
            .any(|w| self.at(n, w))
    }

    fn test(&mut self, left: Expr, start: usize) -> Res<Expr> {
        let not = self.eat("not");
        let kind = if self.eat("between") {
            let low = self.binding(ORDER)?;
            self.need("and")?;
            let high = self.binding(ORDER)?;
            ExprKind::Between(Box::new([left, low, high]))
        } else if self.eat("in") {
            self.membership(left)?
        } else {
            let like = self.is("like");
            self.i += 1;
            let pattern = self.binding(ORDER)?;
            if like && self.eat("escape") {
                let one = self.lx.slice(self.i).trim_matches('\'').chars().count() == 1;
                if self.kind() != T::Str || !one {
                    return Err(self.expected("one character in quotes after `escape`"));
                }
                self.i += 1;
            }
            ExprKind::Like(Box::new([left, pattern]))
        };
        let e = self.make(kind, self.since(start))?;
        if not {
            return self.make(ExprKind::Unary(Un::Not, Box::new(e)), self.since(start));
        }
        Ok(e)
    }

    /// What follows `in`.
    fn membership(&mut self, left: Expr) -> Res<ExprKind> {
        let left = Box::new(left);
        if self.kind() == T::Hole {
            return Ok(ExprKind::InHole(left, self.hole()?));
        }
        if !self.is("(") {
            return Err(self.expected("`(` or a `{list}` after `in`"));
        }
        self.i += 1;
        if self.is("select") || self.is("with") {
            let select = self.nested(|p| p.select())?;
            self.need(")")?;
            return Ok(ExprKind::InSelect(left, Box::new(select)));
        }
        if self.is(")") {
            return Err(self.error("this list is empty, so nothing is in it"));
        }
        let mut list = Vec::new();
        loop {
            list.push(self.expr()?);
            if !self.eat(",") {
                break;
            }
        }
        self.need(")")?;
        Ok(ExprKind::InList(left, list))
    }

    fn hole(&mut self) -> Res<u32> {
        if let Some(place) = self.no_holes {
            return Err(self
                .error(format!("a `{{...}}` can't stand in {place}"))
                .label("a value here wouldn't do what it says")
                .help("Write the query once for each order, and choose between them."));
        }
        self.i += 1;
        self.holes += 1;
        Ok(self.holes - 1)
    }

    fn prefix(&mut self) -> Res<Expr> {
        let start = self.i;
        let un = if self.is("-") || self.is("+") {
            Some(Un::Sign)
        } else if self.is("~") {
            Some(Un::BitNot)
        } else {
            None
        };
        let mut e = match un {
            Some(un) => {
                self.i += 1;
                let e = self.nested(|p| p.prefix())?;
                self.make(ExprKind::Unary(un, Box::new(e)), self.since(start))?
            }
            None => self.primary()?,
        };
        while self.is("collate") {
            self.i += 1;
            self.collation()?;
            e = self.make(ExprKind::Unary(Un::Collate, Box::new(e)), self.since(start))?;
        }
        Ok(e)
    }

    pub fn collation(&mut self) -> Res<String> {
        let name = self.lx.slice(self.i).to_ascii_lowercase();
        if self.kind() != T::Word || !["binary", "nocase", "rtrim"].contains(&name.as_str()) {
            return Err(self.expected("`nocase`, `rtrim` or `binary`"));
        }
        self.i += 1;
        Ok(name)
    }

    fn primary(&mut self) -> Res<Expr> {
        let start = self.i;
        let written = self.lx.slice(start);
        let kind = match self.kind() {
            T::Integer(n) => {
                self.i += 1;
                ExprKind::Integer(n)
            }
            T::Real(n) => {
                self.i += 1;
                ExprKind::Real(n)
            }
            T::Str => {
                self.i += 1;
                let inner = written.get(1..written.len() - 1).unwrap_or("");
                ExprKind::Text(inner.replace("''", "'"))
            }
            T::Hole => ExprKind::Hole(self.hole()?),
            T::Symbol if self.eat("(") => return self.brackets(),
            T::Word if self.eat("null") => ExprKind::Null,
            T::Word if self.eat("true") || self.eat("false") => ExprKind::Bool,
            T::Word if self.is("case") => return self.nested(|p| p.case()),
            T::Word if self.at(1, "(") && self.is("cast") => {
                self.i += 2;
                let e = self.expr()?;
                self.need("as")?;
                let ty = self.type_name()?;
                self.need(")")?;
                ExprKind::Cast(Box::new(e), ty)
            }
            T::Word if self.is("exists") => {
                self.i += 1;
                self.need("(")?;
                let select = self.nested(|p| p.select())?;
                self.need(")")?;
                ExprKind::Exists(Box::new(select))
            }
            T::Word if self.at(1, "(") && !reserved(written) => return self.call(),
            T::Word if listed("current_date current_time current_timestamp", written) => {
                return Err(self
                    .error("SQL's own clock isn't in Cairn's SQL")
                    .help("Pass the time from the program, as a value: `{Time.Now()}`. A test can then set it."));
            }
            T::Word | T::Quoted => {
                let first = self.expression_name()?;
                if self.eat(".") {
                    let second = self.name("a column's name")?;
                    if self.is(".") {
                        return Err(self.later("a name in three parts"));
                    }
                    ExprKind::Column(Some(first), second)
                } else {
                    ExprKind::Column(None, first)
                }
            }
            _ => return Err(self.expected("a value")),
        };
        self.make(kind, self.since(start))
    }

    /// A name where text may have been meant: some databases take `"text"`, and SQLite
    /// itself does when no column is called that.
    fn expression_name(&mut self) -> Res<Name> {
        let written = self.lx.slice(self.i);
        let text = format!("'{}'", written.trim_matches('"').replace('\'', "''"));
        let at = self.lx.at(self.here());
        let quoted = self.kind() == T::Quoted;
        let next = self.lx.tokens.get(self.i + 1).map(|t| t.kind);
        // `select from t` has forgotten its column; `where order = 1` has a column to quote.
        let named = matches!(next, Some(T::Symbol | T::End)) || self.at(1, "from");
        self.name("a value").map_err(|e| match quoted {
            true if e.fix.is_none() => e.fix(at, text),
            false if !named => self.expected("a value"),
            _ => e,
        })
    }

    /// After `(`: a subquery, or an expression.
    fn brackets(&mut self) -> Res<Expr> {
        let start = self.i - 1;
        if self.is("select") || self.is("with") {
            let select = self.nested(|p| p.select())?;
            self.need(")")?;
            return self.make(ExprKind::Subquery(Box::new(select)), self.since(start));
        }
        let e = self.expr()?;
        if self.is(",") {
            return Err(self
                .later("comparing several values at once")
                .help("Compare each on its own, joined by `and`."));
        }
        self.need(")")?;
        Ok(e)
    }

    fn case(&mut self) -> Res<Expr> {
        let start = self.i;
        self.need("case")?;
        let base = match self.is("when") {
            true => None,
            false => Some(Box::new(self.expr()?)),
        };
        let mut whens = Vec::new();
        while self.eat("when") {
            let when = self.expr()?;
            self.need("then")?;
            whens.push((when, self.expr()?));
        }
        if whens.is_empty() {
            return Err(self.expected("`when`"));
        }
        let otherwise = match self.eat("else") {
            true => Some(Box::new(self.expr()?)),
            false => None,
        };
        self.need("end")?;
        let kind = ExprKind::Case {
            base,
            whens,
            otherwise,
        };
        self.make(kind, self.since(start))
    }

    fn call(&mut self) -> Res<Expr> {
        let start = self.i;
        let name = Name {
            text: self.lx.slice(start).to_ascii_lowercase(),
            span: self.here(),
        };
        self.i += 2;
        let distinct = self.eat("distinct");
        let star = !distinct && self.eat("*");
        let mut args = Vec::new();
        if !star && !self.is(")") {
            loop {
                args.push(self.expr()?);
                if !self.eat(",") {
                    break;
                }
            }
        }
        if self.is("order") {
            return Err(self.later("`order by` inside a function"));
        }
        self.need(")")?;
        if args.len() > MAX_LIST {
            return Err(self
                .lx
                .error(name.span, "this function has too many arguments"));
        }
        let mut filter = None;
        if self.is("filter") {
            self.i += 1;
            self.need("(")?;
            self.need("where")?;
            filter = Some(self.expr()?);
            self.need(")")?;
        }
        if self.is("over") {
            return Err(self.later("a window function (`over`)"));
        }
        let call = Call {
            name,
            distinct,
            star,
            args,
            filter,
        };
        self.make(ExprKind::Call(Box::new(call)), self.since(start))
    }

    /// `integer`, `int`, `real` or `text`: all a `strict` table may have, but for the two
    /// that come later.
    pub fn type_name(&mut self) -> Res<SqlType> {
        let written = self.lx.slice(self.i).to_ascii_lowercase();
        let ty = match written.as_str() {
            _ if self.kind() != T::Word => None,
            "integer" | "int" => Some(SqlType::Integer),
            "real" => Some(SqlType::Real),
            "text" => Some(SqlType::Text),
            _ => None,
        };
        if let Some(ty) = ty {
            self.i += 1;
            return Ok(ty);
        }
        if ["blob", "any", "bytea"].contains(&written.as_str()) {
            return Err(self
                .error(format!(
                    "`{written}` comes in a later version of Cairn's database library"
                ))
                .help("For now a column is `integer`, `real` or `text`."));
        }
        let meant = match written.as_str() {
            "bigint" | "smallint" | "tinyint" | "serial" | "bigserial" | "boolean" | "bool" => {
                "integer"
            }
            "date" | "datetime" | "timestamp" | "timestamptz" => "integer",
            "double" | "float" | "decimal" | "numeric" => "real",
            "varchar" | "char" | "nvarchar" | "string" | "uuid" | "json" | "jsonb" => "text",
            _ => return Err(self.expected("a type: `integer`, `real` or `text`")),
        };
        let help = match written.as_str() {
            "boolean" | "bool" => "A `bool` is stored as 0 or 1, in an `integer` column.",
            "date" | "datetime" | "timestamp" | "timestamptz" => {
                "An `Instant` is stored as milliseconds since 1970, in an `integer` column."
            }
            _ => "A column is `integer`, `real` or `text`.",
        };
        Err(self
            .error(format!("SQLite has no type `{written}`"))
            .help(help)
            .fix(self.lx.at(self.here()), meant))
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
            return Ok(Statement::Select(self.select_after(with, start)?));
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
            Rows::Select(self.select()?)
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
            self.need("update")?;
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
