//! Expressions, read as SQLite reads them: its operators, in the order they bind.

use super::ast::*;
use super::lexer::T;
use super::parser::{listed, reserved, Parser, Res};
use super::MAX_LIST;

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

impl Parser<'_> {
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
}
