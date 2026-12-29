//! What each part of a statement looks for, for `cairn db plans` (decision 0137): which
//! tables it reads, by the names it gives them, and the columns an index could find its rows
//! by. SQLite says how it would run the statement; this says what the statement wanted.

use super::ast::*;

/// A column as it was written: the table's name before it, if there was one.
pub type Written = (Option<String>, String);

/// One `select`, `update` or `delete` of a statement.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Looks {
    /// Each table, by the name the statement calls it, and its own.
    pub from: Vec<(String, String)>,
    /// It has a `where` that asks for something.
    pub filtered: bool,
    /// It has a `limit`.
    pub limited: bool,
    /// Columns held to one value, or to a list of them, by a condition that always counts.
    pub equal: Vec<Written>,
    /// Columns held between values.
    pub range: Vec<Written>,
    /// Columns it sorts by, or gives the greatest or the least of.
    pub order: Vec<Written>,
}

/// Every part of `statement`, those inside others included.
pub fn looks(statement: &Statement) -> Vec<Looks> {
    let mut out = Vec::new();
    match statement {
        Statement::Select(s) => select(s, &mut out),
        Statement::Insert(i) => {
            with(&i.with, &mut out);
            match &i.rows {
                Rows::Select(s) => select(s, &mut out),
                Rows::Values(rows) => rows
                    .iter()
                    .flat_map(|(row, _)| row)
                    .for_each(|e| inside(e, &mut out)),
                Rows::Defaults => {}
            }
            if let Some(c) = &i.conflict {
                c.set.iter().for_each(|(_, e)| inside(e, &mut out));
                c.filter.iter().for_each(|e| inside(e, &mut out));
            }
            items(&i.returning, &mut out);
        }
        Statement::Update(u) => {
            with(&u.with, &mut out);
            changes(&u.target, &u.filter, &mut out);
            u.set.iter().for_each(|(_, e)| inside(e, &mut out));
            items(&u.returning, &mut out);
        }
        Statement::Delete(d) => {
            with(&d.with, &mut out);
            changes(&d.target, &d.filter, &mut out);
            items(&d.returning, &mut out);
        }
    }
    out
}

// Its name is never a table's (`check.rs` refuses one), so what reads it by that isn't told of.
fn with(all: &[With], out: &mut Vec<Looks>) {
    all.iter().for_each(|w| select(&w.select, out));
}

/// A `where` that asks for something: `where true` is how a statement says every row is meant.
fn asks(filter: &Option<Expr>) -> bool {
    filter
        .as_ref()
        .is_some_and(|e| !matches!(e.kind, ExprKind::Bool))
}

/// What an `update` or a `delete` does to its table.
fn changes(target: &Target, filter: &Option<Expr>, out: &mut Vec<Looks>) {
    let called = target.alias.as_ref().unwrap_or(&target.table);
    let mut l = Looks {
        from: vec![(called.text.clone(), target.table.text.clone())],
        filtered: asks(filter),
        ..Looks::default()
    };
    filter.iter().for_each(|e| holds(e, &mut l));
    out.push(l);
    filter.iter().for_each(|e| inside(e, out));
}

fn select(s: &Select, out: &mut Vec<Looks>) {
    with(&s.with, out);
    for core in &s.cores {
        let mut l = Looks {
            filtered: asks(&core.filter),
            limited: s.limit.is_some(),
            ..Looks::default()
        };
        for f in &core.from {
            match &f.source {
                Source::Table(t) => {
                    let called = f.alias.as_ref().unwrap_or(t);
                    l.from.push((called.text.clone(), t.text.clone()));
                }
                Source::Select(s) => select(s, out),
            }
            f.on.iter().for_each(|e| holds(e, &mut l));
        }
        core.filter.iter().for_each(|e| holds(e, &mut l));
        // Of several joined by `union`, the order is of them all.
        if s.cores.len() == 1 {
            l.order.extend(s.order.iter().filter_map(|e| match &e.kind {
                // `collate nocase` and the like have an index of their own.
                ExprKind::Column(of, name) => Some(written(of, name)),
                _ => None,
            }));
        }
        for item in &core.items {
            if let Item::Expr(e, _, _) = item {
                if let ExprKind::Call(call) = &e.kind {
                    let ends = ["max", "min"].contains(&call.name.text.to_lowercase().as_str());
                    if let (true, [e]) = (ends, call.args.as_slice()) {
                        l.order.extend(column(e));
                    }
                }
            }
        }
        out.push(l);
        items(&core.items, out);
        core.from
            .iter()
            .filter_map(|f| f.on.as_ref())
            .for_each(|e| inside(e, out));
        let rest = [&core.filter, &core.having];
        rest.into_iter().flatten().for_each(|e| inside(e, out));
        core.group.iter().for_each(|e| inside(e, out));
    }
    s.order.iter().for_each(|e| inside(e, out));
}

fn items(all: &[Item], out: &mut Vec<Looks>) {
    for item in all {
        if let Item::Expr(e, _, _) = item {
            inside(e, out);
        }
    }
}

fn written(of: &Option<Name>, name: &Name) -> Written {
    (of.as_ref().map(|n| n.text.clone()), name.text.clone())
}

fn column(e: &Expr) -> Option<Written> {
    match &e.kind {
        ExprKind::Column(of, name) => Some(written(of, name)),
        _ => None,
    }
}

/// What a condition holds each column to, where all of it has to be true: not a side of an
/// `or`, and not under a `not`.
fn holds(e: &Expr, l: &mut Looks) {
    match &e.kind {
        ExprKind::Binary(Bin::And, _, a, b) => {
            holds(a, l);
            holds(b, l);
        }
        ExprKind::Binary(Bin::Eq | Bin::Is, _, a, b) => {
            l.equal.extend([a, b].into_iter().filter_map(|e| column(e)));
        }
        ExprKind::Binary(Bin::Order, _, a, b) => {
            l.range.extend([a, b].into_iter().filter_map(|e| column(e)));
        }
        ExprKind::Between(es) => l.range.extend(column(&es[0])),
        ExprKind::InList(e, _) | ExprKind::InSelect(e, _) | ExprKind::InHole(e, _) => {
            l.equal.extend(column(e));
        }
        _ => {}
    }
}

/// The queries inside an expression.
fn inside(e: &Expr, out: &mut Vec<Looks>) {
    let mut all = |es: &[Expr]| es.iter().for_each(|e| inside(e, out));
    match &e.kind {
        ExprKind::Unary(_, e) | ExprKind::Cast(e, _) | ExprKind::InHole(e, _) => inside(e, out),
        ExprKind::Binary(_, _, a, b) => {
            inside(a, out);
            inside(b, out);
        }
        ExprKind::Between(es) => all(&es[..]),
        ExprKind::Like(es) => all(&es[..]),
        ExprKind::InList(e, es) => {
            all(es);
            inside(e, out);
        }
        ExprKind::InSelect(e, s) => {
            inside(e, out);
            select(s, out);
        }
        ExprKind::Exists(s) | ExprKind::Subquery(s) => select(s, out),
        ExprKind::Case {
            base,
            whens,
            otherwise,
        } => {
            base.iter().for_each(|e| inside(e, out));
            for (when, then) in whens {
                inside(when, out);
                inside(then, out);
            }
            otherwise.iter().for_each(|e| inside(e, out));
        }
        ExprKind::Call(call) => {
            all(&call.args);
            call.filter.iter().for_each(|e| inside(e, out));
        }
        ExprKind::Column(..)
        | ExprKind::Integer(_)
        | ExprKind::Real(_)
        | ExprKind::Text(_)
        | ExprKind::Null
        | ExprKind::Bool
        | ExprKind::Hole(_) => {}
    }
}
