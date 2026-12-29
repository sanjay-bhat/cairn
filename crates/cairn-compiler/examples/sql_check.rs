//! The SQL checker on its own, for `scripts/test-sql.mjs` to compare with the real SQLite.
//! One JSON request on each line, one answer on each line:
//!
//! ```text
//! {"migrations":[{"number":1,"name":"0001-a","text":"create table ..."}]}
//! {"parts":["select id from a where id = ",null]}
//! ```
//!
//! A query is checked against the schema of the last `migrations` that was accepted.

use cairn_compiler::json::{obj, parse, Value};
use cairn_compiler::sql::{
    check_query, At, Checked, Kind, Migration, Part, Schema, SqlError, SqlType,
};
use std::io::{BufRead, Write};

fn text(s: &str) -> Value {
    Value::Str(s.to_string())
}

fn number(n: usize) -> Value {
    Value::Num(n as f64)
}

fn place(at: &At) -> Value {
    obj([
        ("part", number(at.part)),
        ("start", number(at.range.start)),
        ("end", number(at.range.end)),
    ])
}

fn errors<'a>(errors: impl IntoIterator<Item = (usize, &'a SqlError)>) -> Value {
    let errors = errors.into_iter().map(|(file, e)| {
        let fix = match &e.fix {
            Some((at, new)) => obj([("at", place(at)), ("text", text(new))]),
            None => Value::Null,
        };
        obj([
            ("file", number(file)),
            ("at", place(&e.at)),
            ("message", text(&e.message)),
            ("label", text(&e.label)),
            ("help", e.help.as_deref().map_or(Value::Null, text)),
            ("fix", fix),
        ])
    });
    obj([("errors", Value::Arr(errors.collect()))])
}

fn kind(kind: Kind) -> Value {
    text(match kind {
        Kind::Read => "read",
        Kind::Write => "write",
    })
}

fn ty(ty: SqlType) -> Value {
    text(ty.as_str())
}

fn checked(c: &Checked) -> Value {
    let params = c.params.iter().map(|p| {
        obj([
            ("type", ty(p.ty)),
            ("null", Value::Bool(p.nullable)),
            ("list", Value::Bool(p.list)),
            (
                "nullSafe",
                p.null_safe.as_ref().map_or(Value::Null, |s| text(s.1)),
            ),
        ])
    });
    let columns = c.columns.iter().map(|c| {
        obj([
            ("name", text(&c.name)),
            ("named", Value::Bool(c.named)),
            ("type", ty(c.ty)),
            ("null", Value::Bool(c.nullable)),
        ])
    });
    let tables = c
        .tables
        .iter()
        .map(|(name, k)| obj([("name", text(name)), ("kind", kind(*k))]));
    let owned = c.owned.iter().map(|t| {
        let holes = t.holes.iter().map(|h| number(*h as usize));
        obj([
            ("table", text(&t.table)),
            ("owner", text(&t.owner)),
            ("holes", Value::Arr(holes.collect())),
        ])
    });
    // What each part looks for, for `cairn db plans`.
    let looks = c.looks.iter().map(|l| {
        let columns = |of: &[(Option<String>, String)]| {
            let one = |(t, c): &(Option<String>, String)| {
                Value::Arr(vec![t.as_deref().map_or(Value::Null, text), text(c)])
            };
            Value::Arr(of.iter().map(one).collect())
        };
        let from = l
            .from
            .iter()
            .map(|(called, table)| Value::Arr(vec![text(called), text(table)]));
        obj([
            ("from", Value::Arr(from.collect())),
            ("filtered", Value::Bool(l.filtered)),
            ("limited", Value::Bool(l.limited)),
            ("sorted", Value::Bool(l.sorted)),
            ("equal", columns(&l.equal)),
            ("range", columns(&l.range)),
            ("either", columns(&l.either)),
            ("order", columns(&l.order)),
        ])
    });
    obj([
        ("does", text(c.does)),
        ("looks", Value::Arr(looks.collect())),
        ("sql", text(&c.sql)),
        ("kind", kind(c.kind)),
        ("params", Value::Arr(params.collect())),
        ("columns", Value::Arr(columns.collect())),
        ("tables", Value::Arr(tables.collect())),
        ("owned", Value::Arr(owned.collect())),
    ])
}

fn answer(request: &Value, schema: &mut Schema) -> Value {
    if request.has("parts") {
        let parts: Vec<Part> = request
            .get("parts")
            .as_array()
            .iter()
            .map(|p| p.as_str().map_or(Part::Hole, Part::Text))
            .collect();
        return match check_query(schema, &parts) {
            Ok(c) => checked(&c),
            Err(es) => errors(es.iter().map(|e| (0, e))),
        };
    }
    let migrations: Vec<Migration> = request
        .get("migrations")
        .as_array()
        .iter()
        .map(|m| Migration {
            number: m.get("number").as_u32().unwrap_or(0),
            name: m.get("name").as_str().unwrap_or(""),
            text: m.get("text").as_str().unwrap_or(""),
        })
        .collect();
    match Schema::from_migrations(&migrations) {
        Ok(made) => {
            *schema = made;
            let tables = schema.tables().map(|t| {
                let columns = t.columns.iter().map(|c| {
                    obj([
                        ("name", text(&c.name)),
                        ("type", ty(c.ty)),
                        ("null", Value::Bool(c.nullable)),
                        ("numbered", Value::Bool(c.numbered)),
                    ])
                });
                let key = t.primary_key.iter().map(|k| text(k)).collect();
                obj([
                    ("name", text(&t.name)),
                    ("columns", Value::Arr(columns.collect())),
                    ("key", Value::Arr(key)),
                ])
            });
            obj([
                ("tables", Value::Arr(tables.collect())),
                ("reserved", text(cairn_compiler::sql::reserved_words())),
            ])
        }
        Err(es) => errors(es.iter().map(|(file, e)| (*file, e))),
    }
}

fn main() {
    let mut schema = Schema::default();
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let reply = match parse(&line) {
            Ok(request) => answer(&request, &mut schema),
            Err(e) => obj([("bad", text(&e))]),
        };
        if writeln!(out, "{}", reply.to_json()).is_err() {
            break;
        }
    }
}
