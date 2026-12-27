//! The statements a program asks its database (decision 0113). A string that is SQL, which
//! the checker has read (`check::db`), becomes a `Sql`: the statement's number in the
//! module's `cairn.db` section, and its values as a JSON array. The section lists each
//! statement once, with the migrations it was checked against, for the host to prepare before
//! the program is handed a `Db`.

use super::externs::json_str;
use super::runtime::Import;
use super::{FnGen, Gen, R};
use crate::check::db::Statement;
use crate::check::ty::Ty;
use crate::diag::Span;
use crate::sql::Kind;
use crate::syntax::ast::{Expr, StrSegment};
use wasm_encoder::Instruction as I;

pub const DB: &str = "cairn.db";

/// A statement as the section lists it.
fn line(s: &Statement) -> String {
    let list = |items: Vec<String>| format!("[{}]", items.join(","));
    let params = s.params.iter().map(|p| {
        let stored = json_str(p.stored);
        format!("{{\"type\":{stored},\"list\":{}}}", p.list)
    });
    let columns = s.columns.iter().map(|c| {
        format!(
            "{{\"key\":{},\"type\":{},\"null\":{}}}",
            json_str(&c.key),
            json_str(c.stored),
            c.optional
        )
    });
    format!(
        "{{\"sql\":{},\"kind\":\"{}\",\"tables\":{},\"params\":{},\"columns\":{}}}",
        json_str(&s.sql),
        match s.kind {
            Kind::Read => "read",
            Kind::Write => "write",
        },
        list(s.tables.iter().map(|t| json_str(t)).collect()),
        list(params.collect()),
        list(columns.collect())
    )
}

impl Gen<'_> {
    /// The section's one line, for a program that reaches its database.
    pub(super) fn db_lines(&self) -> Vec<String> {
        let reaches = self
            .externs
            .iter()
            .any(|e| e.binds.module.as_deref() == Some("cairn:db"));
        if !reaches && self.statements.is_empty() {
            return Vec::new();
        }
        let migrations = self.database.iter().flat_map(|db| &db.migrations).map(|m| {
            format!(
                "{{\"number\":{},\"name\":{},\"sha256\":{}}}",
                m.number,
                json_str(&m.name),
                json_str(&m.sha256)
            )
        });
        vec![format!(
            "{{\"v\":1,\"dialect\":\"sqlite\",\"migrations\":[{}],\"statements\":[{}]}}",
            migrations.collect::<Vec<_>>().join(","),
            self.statements.join(",")
        )]
    }
}

impl Gen<'_> {
    /// `Std.Time`'s `Instant`, which a database holds as a whole number.
    pub(super) fn is_instant(&self, t: &Ty) -> bool {
        matches!(t, Ty::Named(n, _) if n == "Instant")
            && self
                .def_of(t)
                .is_some_and(|d| crate::check::std_ns::is_std(d.span))
    }

    /// Whether a value or a row has one in it: a row's fields are single values.
    pub(super) fn holds_instant(&self, t: &Ty) -> bool {
        match t {
            Ty::Option(x) | Ty::List(x) => self.holds_instant(x),
            Ty::Result(a, b) => self.holds_instant(a) || self.holds_instant(b),
            Ty::Named(..) if self.is_instant(t) => true,
            Ty::Named(..) => self.def_of(t).is_some_and(|d| {
                let direct = |f: &Ty| match f {
                    Ty::Option(x) => self.is_instant(x),
                    f => self.is_instant(f),
                };
                d.fields.iter().any(|f| direct(&f.ty))
            }),
            _ => false,
        }
    }

    /// `json_desc`, with each `Instant` in it the whole number a database's rows have.
    pub(super) fn stored_desc(&mut self, t: &Ty) -> Result<u32, Ty> {
        self.storing = true;
        let made = self.json_desc(t);
        self.storing = false;
        made
    }
}

impl FnGen<'_, '_> {
    /// The string at `span`, which is SQL, as a `Sql`: its number, then its values.
    pub(super) fn sql(&mut self, parts: &[StrSegment], span: Span) -> R<Ty> {
        let Some(statement) = self.m.types.statement(span).cloned() else {
            return Err(());
        };
        let line = line(&statement);
        let known = self.m.statements.iter().position(|s| *s == line);
        let number = known.unwrap_or_else(|| {
            self.m.statements.push(line);
            self.m.statements.len() - 1
        });
        let holes: Vec<&Expr> = parts
            .iter()
            .filter_map(|p| match p {
                StrSegment::Expr { expr, .. } => Some(&**expr),
                _ => None,
            })
            .collect();
        let t = self.ty_at(span);
        self.valtype(&t, span)?;
        self.emit(I::I32Const(number as i32));
        if holes.is_empty() {
            self.string_const("[]");
        } else {
            // One tuple of them all: an optional value that is `None` is `null` in it.
            let tys: Vec<Ty> = statement.params.iter().map(|p| p.ty.clone()).collect();
            let whose = statement.params.iter().map(|p| p.whose.as_ref());
            let values = self.new_local(wasm_encoder::ValType::EXTERNREF);
            self.emit(I::I32Const(holes.len() as i32));
            self.import(Import::JsArrayOf);
            self.emit(I::LocalSet(values));
            for (i, ((hole, ty), whose)) in holes.into_iter().zip(&tys).zip(whose).enumerate() {
                self.emit(I::LocalGet(values));
                self.emit(I::I32Const(i as i32));
                if self.expr_as(hole, whose.unwrap_or(ty))? == Ty::Never {
                    return Ok(Ty::Never);
                }
                if let Some(whose) = whose {
                    self.field_get(whose, 0);
                }
                self.valtype(ty, hole.span)?;
                self.as_stored(|g| g.plain_out(ty));
                self.import(Import::JsSet);
            }
            let Ok(k) = self.m.stored_desc(&Ty::Tuple(tys)) else {
                return Err(());
            };
            self.emit(I::LocalGet(values));
            // As a tool's arguments go, by `!k`: a number JSON hasn't got is refused, and not
            // written as `null`, which would be another value (decision 0112).
            self.emit(I::I32Const(!(k as i32)));
            self.import(Import::JsonWrite);
        }
        let made = self.m.struct_index(&t);
        self.emit(I::StructNew(made));
        Ok(t)
    }

    /// Runs `f` with values in the form a database's go in: `Instant` as its nanoseconds.
    pub(super) fn as_stored(&mut self, f: impl FnOnce(&mut Self)) {
        let outer = std::mem::replace(&mut self.stored, true);
        f(self);
        self.stored = outer;
    }
}

#[cfg(test)]
mod tests {
    use crate::sql;
    use std::collections::BTreeSet;

    const HOST: &str = include_str!("db-sqlite.mjs");

    /// The host lets a statement call the functions the checker accepts and no others: one
    /// missing there would stop every program that calls it, as it starts.
    #[test]
    fn the_host_and_the_checker_have_the_same_functions() {
        let from = HOST.split_once("const DB_FUNCTIONS = new Set(").unwrap().1;
        let list = from.split_once(".split(").unwrap().0;
        let theirs: BTreeSet<&str> = list
            .split('"')
            .skip(1)
            .step_by(2)
            .flat_map(str::split_whitespace)
            .collect();
        // `like` and `glob` are operators to the checker and functions to SQLite.
        let ours: BTreeSet<&str> = sql::functions().chain(["like", "glob"]).collect();
        let only = |a: &BTreeSet<&str>, b: &BTreeSet<&str>| {
            a.difference(b).copied().collect::<Vec<_>>().join(" ")
        };
        assert_eq!(
            (only(&ours, &theirs), only(&theirs, &ours)),
            Default::default()
        );
    }

    /// Nor does the host stop at a smaller size than the checker does.
    #[test]
    fn the_host_takes_what_the_checker_accepts() {
        let limit = |name: &str| -> usize {
            let from = HOST.split_once(&format!("\n  {name}: ")).unwrap().1;
            let digits = from.split_once(',').unwrap().0;
            digits.replace('_', "").parse().unwrap()
        };
        assert!(limit("variableNumber") >= sql::MAX_PARAMS);
        assert!(limit("column") >= sql::MAX_COLUMNS);
        assert!(limit("compoundSelect") >= sql::MAX_LIST);
        assert!(limit("functionArg") >= sql::MAX_LIST);
        assert!(limit("exprDepth") > sql::MAX_HEIGHT as usize);
        // A hole is one byte of the text, and a list's becomes some forty.
        assert!(limit("sqlLength") >= sql::MAX_QUERY + 60 * sql::MAX_PARAMS);
    }
}
