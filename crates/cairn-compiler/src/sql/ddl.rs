//! The statements only a migration may have: what makes, changes and drops tables.

use super::ast::*;
use super::lexer::T;
use super::parser::{Parser, Res};
use super::{SqlError, MAX_COLUMNS};

impl Parser<'_> {
    /// The next step of a migration, or `None` at its end.
    pub fn step(&mut self) -> Res<Option<Step>> {
        while self.eat(";") {}
        if self.kind() == T::End {
            return Ok(None);
        }
        let step = self.one_step()?;
        if !self.eat(";") && self.kind() != T::End {
            return Err(self.expected("`;`"));
        }
        Ok(Some(step))
    }

    fn one_step(&mut self) -> Res<Step> {
        if self.eat("create") {
            if self.eat("table") {
                return self.create_table();
            }
            let unique = self.eat("unique");
            if self.eat("index") {
                return self.create_index(unique);
            }
            if self.is("temp") || self.is("temporary") {
                return Err(self.later("a temporary table"));
            }
            for word in ["view", "trigger", "virtual"] {
                if self.is(word) {
                    return Err(self.later(&format!("`create {word}`")));
                }
            }
            return Err(self.expected("`table`, `index` or `unique index`"));
        }
        if self.eat("drop") {
            let table = self.eat("table");
            if !table && !self.eat("index") {
                return Err(self.expected("`table` or `index`"));
            }
            if self.eat("if") {
                self.need("exists")?;
            }
            return Ok(match table {
                true => Step::DropTable(self.table()?),
                false => Step::DropIndex(self.name("an index's name")?),
            });
        }
        if self.eat("alter") {
            return self.alter();
        }
        if ["select", "insert", "update", "delete", "with"]
            .iter()
            .any(|w| self.is(w))
        {
            let start = self.i;
            return match self.statement()? {
                Statement::Select(_) => Err(self
                    .lx
                    .error(self.since(start), "a `select` does nothing in a migration")),
                change => Ok(Step::Change(change)),
            };
        }
        if ["begin", "commit", "rollback", "savepoint", "end"]
            .iter()
            .any(|w| self.is(w))
        {
            return Err(self
                .error("a migration can't start or end a transaction")
                .help("`cairn db migrate` runs each migration in one of its own."));
        }
        Err(self
            .expected("a step of a migration")
            .help("A migration creates, alters and drops tables and indexes, and changes rows."))
    }

    /// `if not exists`, which changes nothing here: the migrations say what exists.
    fn if_not_exists(&mut self) -> Res<()> {
        if self.eat("if") {
            self.need("not")?;
            self.need("exists")?;
        }
        Ok(())
    }

    fn create_table(&mut self) -> Res<Step> {
        self.if_not_exists()?;
        let name = self.table()?;
        if self.is("as") {
            return Err(self
                .later("`create table ... as`")
                .help("Create the table with its columns, then `insert into ... select`."));
        }
        self.need("(")?;
        let mut columns = Vec::new();
        let mut constraints = Vec::new();
        loop {
            match self.table_constraint()? {
                Some(c) => constraints.push(c),
                None if constraints.is_empty() => columns.push(self.column_def()?),
                None => return Err(self.expected("`primary key`, `unique`, `check` or `foreign`")),
            }
            if columns.len() > MAX_COLUMNS || constraints.len() > MAX_COLUMNS {
                return Err(self.error(format!("a table has at most {MAX_COLUMNS} columns")));
            }
            if !self.eat(",") {
                break;
            }
        }
        let close = self.here();
        self.need(")")?;
        let (mut strict, mut without_rowid) = (false, false);
        if self.is("strict") || self.is("without") {
            loop {
                if self.eat("strict") {
                    strict = true;
                } else {
                    self.need("without")?;
                    self.need("rowid")?;
                    without_rowid = true;
                }
                if !self.eat(",") {
                    break;
                }
            }
        }
        if !strict {
            let end = self.lx.after(close);
            let text = if without_rowid { " strict," } else { " strict" };
            return Err(self
                .lx
                .error(
                    name.span,
                    format!("`{}` has to be a `strict` table", name.text),
                )
                .label("write `strict` after the last `)`")
                .help("Without it SQLite stores a value of any type in any column.")
                .fix(end, text));
        }
        Ok(Step::CreateTable(CreateTable {
            name,
            columns,
            constraints,
            without_rowid,
        }))
    }

    /// `constraint name`, which only a message of SQLite's would show.
    fn constraint_name(&mut self) -> Res<()> {
        if self.eat("constraint") {
            self.name("the constraint's name")?;
        }
        Ok(())
    }

    fn table_constraint(&mut self) -> Res<Option<TableConstraint>> {
        self.constraint_name()?;
        let start = self.i;
        let made = if self.eat("primary") {
            self.need("key")?;
            let names = self.key_names()?;
            TableConstraint::Primary(names, self.since(start))
        } else if self.eat("unique") {
            TableConstraint::Unique(self.key_names()?)
        } else if self.eat("check") {
            TableConstraint::Check(self.check()?)
        } else if self.eat("foreign") {
            self.need("key")?;
            let names = self.names("a column's name")?;
            TableConstraint::Foreign(names, self.references()?)
        } else {
            return Ok(None);
        };
        self.no_on_conflict()?;
        Ok(Some(made))
    }

    fn key_names(&mut self) -> Res<Vec<Name>> {
        self.names("a column's name").map_err(|e| {
            let sorted = ["asc", "desc", "collate"].iter().any(|w| self.is(w));
            match sorted {
                true => self.later("an order or a collation in a key"),
                false => e,
            }
        })
    }

    fn check(&mut self) -> Res<Expr> {
        self.need("(")?;
        let e = self.expr()?;
        self.need(")")?;
        Ok(e)
    }

    fn no_on_conflict(&self) -> Res<()> {
        match self.is("on") && self.at(1, "conflict") {
            true => Err(self
                .later("`on conflict` in a table")
                .help("Say it in the `insert` that meets the conflict.")),
            false => Ok(()),
        }
    }

    fn references(&mut self) -> Res<References> {
        let start = self.i;
        self.need("references")?;
        let table = self.table()?;
        let columns = match self.is("(") {
            true => self.names("a column's name")?,
            false => Vec::new(),
        };
        let mut r = References {
            table,
            columns,
            on_delete: OnChange::NoAction,
            on_update: OnChange::NoAction,
            span: self.since(start),
        };
        while self.is("on") && !self.at(1, "conflict") {
            self.i += 1;
            let delete = self.eat("delete");
            if !delete {
                self.need("update")?;
            }
            let action = if self.eat("cascade") {
                OnChange::Cascade
            } else if self.eat("restrict") {
                OnChange::Restrict
            } else if self.eat("no") {
                self.need("action")?;
                OnChange::NoAction
            } else if self.eat("set") {
                match self.eat("null") {
                    true => OnChange::SetNull,
                    false => {
                        self.need("default")?;
                        OnChange::SetDefault
                    }
                }
            } else {
                return Err(self.expected("`cascade`, `restrict`, `set null` or `no action`"));
            };
            match delete {
                true => r.on_delete = action,
                false => r.on_update = action,
            }
        }
        if self.eat("deferrable") && self.eat("initially") && !self.eat("deferred") {
            self.need("immediate")?;
        }
        Ok(r)
    }

    fn column_def(&mut self) -> Res<ColumnDef> {
        let start = self.i;
        let name = self.name("a column's name")?;
        let spelled_integer = self.is("integer");
        let ty = match self.kind() {
            T::Word => self.type_name()?,
            _ => {
                return Err(self
                    .expected("the column's type")
                    .help("A column is `integer`, `real` or `text`."))
            }
        };
        let mut c = ColumnDef {
            name,
            ty,
            spelled_integer,
            primary: None,
            autoincrement: None,
            not_null: false,
            unique: None,
            default: None,
            checks: Vec::new(),
            references: Vec::new(),
            collate: None,
            span: self.since(start),
        };
        loop {
            self.constraint_name()?;
            let at = self.i;
            if self.eat("primary") {
                self.need("key")?;
                c.primary = Some(self.since(at));
                if self.is("desc") || self.is("asc") {
                    return Err(self.later("an order in a key"));
                }
                self.no_on_conflict()?;
                if self.is("autoincrement") {
                    c.autoincrement = Some(self.here());
                    self.i += 1;
                }
            } else if self.eat("not") {
                self.need("null")?;
                c.not_null = true;
            } else if self.eat("unique") {
                c.unique = Some(self.since(at));
            } else if self.eat("check") {
                c.checks.push(self.check()?);
            } else if self.is("references") {
                c.references.push(self.references()?);
            } else if self.eat("collate") {
                c.collate = Some(self.collation()?);
            } else if self.eat("default") {
                c.default = Some(self.default_value()?);
            } else if self.is("generated") || self.is("as") {
                return Err(self.later("a generated column"));
            } else {
                break;
            }
            self.no_on_conflict()?;
        }
        Ok(c)
    }

    /// A number, text, `true`, `false` or `null`, or an expression in brackets.
    fn default_value(&mut self) -> Res<Expr> {
        let signed = self.is("-") || self.is("+");
        let at = self.i + usize::from(signed);
        let simple = match self.lx.tokens.get(at).map(|t| t.kind) {
            Some(T::Integer(_) | T::Real(_)) => true,
            Some(T::Str) => !signed,
            Some(T::Word) => !signed && (self.is("true") || self.is("false") || self.is("null")),
            Some(T::Symbol) => !signed && self.is("("),
            _ => false,
        };
        // SQLite takes any other word for text: `default pending` is `'pending'`.
        let word = self.lx.slice(self.i).to_ascii_lowercase();
        if !simple {
            let e = self.expected("a value");
            return Err(match self.kind() {
                T::Word if word.starts_with("current_") => self.no_clock(),
                T::Word | T::Quoted => {
                    let text = format!("'{}'", self.lx.slice(self.i).trim_matches('"'));
                    e.help("Text goes in single quotes.")
                        .fix(self.lx.at(self.here()), text)
                }
                _ => e,
            });
        }
        self.default_expr()
    }

    fn no_clock(&self) -> SqlError {
        self.error("SQL's own clock isn't in Cairn's SQL")
            .help("Let the program give the time in each `insert`: `{Time.Now()}`. A test can then set it.")
    }

    fn default_expr(&mut self) -> Res<Expr> {
        if self.is("(") {
            return self.check();
        }
        let start = self.i;
        let sign = self.eat("-") || self.eat("+");
        let kind = match self.kind() {
            T::Integer(n) => ExprKind::Integer(n),
            T::Real(n) => ExprKind::Real(n),
            T::Str => ExprKind::Text(String::new()),
            _ if self.is("null") => ExprKind::Null,
            _ => ExprKind::Bool,
        };
        let at = self.here();
        self.i += 1;
        let e = Expr::new(kind, at);
        Ok(match sign {
            true => Expr::new(ExprKind::Unary(Un::Sign, Box::new(e)), self.since(start)),
            false => e,
        })
    }

    fn create_index(&mut self, unique: bool) -> Res<Step> {
        self.if_not_exists()?;
        let name = self.name("an index's name")?;
        self.need("on")?;
        let table = self.table()?;
        self.need("(")?;
        let mut columns = Vec::new();
        loop {
            columns.push(self.expr()?);
            if !self.eat("asc") {
                self.eat("desc");
            }
            if !self.eat(",") {
                break;
            }
        }
        self.need(")")?;
        let filter = match self.eat("where") {
            true => Some(self.expr()?),
            false => None,
        };
        Ok(Step::CreateIndex(CreateIndex {
            name,
            table,
            unique,
            columns,
            filter,
        }))
    }

    fn alter(&mut self) -> Res<Step> {
        self.need("table")?;
        let table = self.table()?;
        if self.eat("rename") {
            if self.eat("to") {
                return Ok(Step::RenameTable(table, self.table()?));
            }
            self.eat("column");
            let from = self.name("a column's name")?;
            self.need("to")?;
            return Ok(Step::RenameColumn(
                table,
                from,
                self.name("a column's name")?,
            ));
        }
        if self.eat("add") {
            self.eat("column");
            return Ok(Step::AddColumn(table, self.column_def()?));
        }
        if self.eat("drop") {
            self.eat("column");
            return Ok(Step::DropColumn(table, self.name("a column's name")?));
        }
        Err(self
            .expected("`add`, `rename` or `drop`")
            .help("SQLite can't change a column. Make a new table, copy the rows, drop the old one and rename the new one."))
    }
}
