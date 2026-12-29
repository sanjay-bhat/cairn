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
    /// It has a `where` that asks something of its rows.
    pub filtered: bool,
    /// It has a `limit`.
    pub limited: bool,
    /// It has an `order by`, of its rows and not of groups of them.
    pub sorted: bool,
    /// Columns held to one value, or to a list of them, by a condition that always counts.
    pub equal: Vec<Written>,
    /// Columns held between values, or to a pattern.
    pub range: Vec<Written>,
    /// Columns held to something on one side of an `or`: each side needs an index of its own.
    pub either: Vec<Written>,
    /// Columns it sorts by, or gives the greatest or the least of.
    pub order: Vec<Written>,
}

/// Every part of `statement`, those inside others included.
pub fn looks(statement: &Statement) -> Vec<Looks> {
    let mut r = Reader::default();
    match statement {
        Statement::Select(s) => {
            r.select(s);
        }
        Statement::Insert(i) => {
            r.with(&i.with);
            match &i.rows {
                Rows::Select(s) => {
                    r.select(s);
                }
                Rows::Values(rows) => rows
                    .iter()
                    .flat_map(|(row, _)| row)
                    .for_each(|e| r.inside(e)),
                Rows::Defaults => {}
            }
            if let Some(c) = &i.conflict {
                c.set.iter().for_each(|(_, e)| r.inside(e));
                c.filter.iter().for_each(|e| r.inside(e));
            }
            r.items(&i.returning);
        }
        Statement::Update(u) => {
            r.with(&u.with);
            r.changes(&u.target, &u.filter);
            u.set.iter().for_each(|(_, e)| r.inside(e));
            r.items(&u.returning);
        }
        Statement::Delete(d) => {
            r.with(&d.with);
            r.changes(&d.target, &d.filter);
            r.items(&d.returning);
        }
    }
    r.out
}

/// A query read as if it were a table, in `from` or by its name in a `with`. SQLite looks
/// through a plain one, so what is asked of it is asked of the tables in it.
#[derive(Clone)]
struct Inner<'a> {
    /// What the part that reads it calls it.
    called: &'a str,
    items: &'a [Item],
    /// Its own part, in `Reader::out`.
    at: usize,
}

#[derive(Default)]
struct Reader<'a> {
    out: Vec<Looks>,
    /// The queries that each part of `out` reads.
    inner: Vec<Vec<Inner<'a>>>,
    /// The plain queries of a `with`, by name, the innermost last. A name of one is never a
    /// table's (`check.rs` refuses that).
    named: Vec<Inner<'a>>,
}

/// Which list of a part a column goes in.
type List = fn(&mut Looks) -> &mut Vec<Written>;

impl<'a> Reader<'a> {
    fn with(&mut self, all: &'a [With]) {
        for w in all {
            let plain = self.select(&w.select);
            // One that names its columns anew isn't followed.
            if let (Some((items, at)), true) = (plain, w.columns.is_empty()) {
                let called = &w.name.text;
                self.named.push(Inner { called, items, at });
            }
        }
    }

    fn part(&mut self, l: Looks, inner: Vec<Inner<'a>>) -> usize {
        self.out.push(l);
        self.inner.push(inner);
        self.out.len() - 1
    }

    /// What an `update` or a `delete` does to its table.
    fn changes(&mut self, target: &'a Target, filter: &'a Option<Expr>) {
        let called = target.alias.as_ref().unwrap_or(&target.table);
        let mut l = Looks {
            from: vec![(called.text.clone(), target.table.text.clone())],
            filtered: filter.as_ref().is_some_and(asks),
            ..Looks::default()
        };
        filter.iter().for_each(|e| holds(e, &mut l));
        self.part(l, Vec::new());
        filter.iter().for_each(|e| self.inside(e));
    }

    /// Gives what it selects and where its part is, if what is asked of its rows can be asked
    /// of its tables' instead.
    fn select(&mut self, s: &'a Select) -> Option<(&'a [Item], usize)> {
        let outer = self.named.len();
        self.with(&s.with);
        let mut plain = None;
        for core in &s.cores {
            // Of several joined by `union`, the order is of them all; and of groups, it is
            // mostly by what no index has.
            let sorted = s.cores.len() == 1 && core.group.is_empty() && !s.order.is_empty();
            let mut l = Looks {
                filtered: core.filter.as_ref().is_some_and(asks),
                limited: s.limit.is_some(),
                sorted,
                ..Looks::default()
            };
            let mut inner = Vec::new();
            for f in &core.from {
                let read = match &f.source {
                    Source::Table(t) => {
                        let called = &f.alias.as_ref().unwrap_or(t).text;
                        l.from.push((called.clone(), t.text.clone()));
                        let named = self.named.iter().rev();
                        named
                            .clone()
                            .find(|n| n.called.eq_ignore_ascii_case(&t.text))
                            .map(|n| Inner {
                                called,
                                ..n.clone()
                            })
                    }
                    Source::Select(s) => {
                        let called = f.alias.as_ref().map_or("", |a| &a.text);
                        self.select(s)
                            .map(|(items, at)| Inner { called, items, at })
                    }
                };
                inner.extend(read);
                f.on.iter().for_each(|e| holds(e, &mut l));
            }
            core.filter.iter().for_each(|e| holds(e, &mut l));
            if sorted {
                // `collate nocase` and the like have an index of their own.
                l.order.extend(s.order.iter().filter_map(column));
            }
            for item in &core.items {
                if let (Item::Expr(e, _, _), true) = (item, core.group.is_empty()) {
                    ends(e, &mut l);
                }
            }
            let grouped = !core.group.is_empty() || core.having.is_some();
            let whole = |i: &Item| !matches!(i, Item::Expr(e, _, _) if e.aggregate);
            let at = self.part(l, inner);
            if s.cores.len() == 1
                && !grouped
                && s.limit.is_none()
                && s.offset.is_none()
                && core.items.iter().all(whole)
            {
                plain = Some((core.items.as_slice(), at));
            }
            self.hand_down(at, core.filter.as_ref());
            self.items(&core.items);
            core.from
                .iter()
                .filter_map(|f| f.on.as_ref())
                .for_each(|e| self.inside(e));
            let rest = [&core.filter, &core.having];
            rest.into_iter().flatten().for_each(|e| self.inside(e));
            core.group.iter().for_each(|e| self.inside(e));
        }
        s.order.iter().for_each(|e| self.inside(e));
        self.named.truncate(outer);
        plain
    }

    /// Tells the queries that a part reads what the part asks of them.
    fn hand_down(&mut self, at: usize, filter: Option<&Expr>) {
        let mut asked = Vec::new();
        filter.iter().for_each(|e| conjuncts(e, &mut asked));
        for e in asked.into_iter().filter(|e| asks(e)) {
            columns(e, &mut |of, name| {
                self.pass(at, &written(of, name), &|l| l.filtered = true)
            });
        }
        let l = self.out[at].clone();
        if l.limited && l.sorted {
            for i in 0..self.inner[at].len() {
                let to = self.inner[at][i].at;
                (self.out[to].limited, self.out[to].sorted) = (true, true);
            }
        }
        let lists: [(Vec<Written>, List); 4] = [
            (l.equal, |l| &mut l.equal),
            (l.range, |l| &mut l.range),
            (l.either, |l| &mut l.either),
            (l.order, |l| &mut l.order),
        ];
        for (from, list) in lists {
            for column in from {
                self.follow(at, &column, &|l, c| list(l).push(c));
            }
        }
    }

    fn pass(&mut self, at: usize, column: &Written, tell: &dyn Fn(&mut Looks)) {
        self.follow(at, column, &|l, _| tell(l));
    }

    /// Finds the column that `column` of the part `at` is in each query the part reads, down to
    /// the last that has it.
    fn follow(&mut self, at: usize, column: &Written, tell: &dyn Fn(&mut Looks, Written)) {
        let (of, name) = column;
        for Inner { called, items, at } in self.inner[at].clone() {
            if of.as_ref().is_some_and(|t| !t.eq_ignore_ascii_case(called)) {
                continue;
            }
            let own = items.iter().find_map(|item| match item {
                Item::Star(_) => Some((None, name.clone())),
                Item::TableStar(t) => Some((Some(t.text.clone()), name.clone())),
                Item::Expr(e, alias, _) => {
                    let own = self::column(e)?;
                    let known = alias.as_ref().map_or(&own.1, |a| &a.text);
                    known.eq_ignore_ascii_case(name).then_some(own)
                }
            });
            if let Some(own) = own {
                tell(&mut self.out[at], own.clone());
                self.follow(at, &own, tell);
            }
        }
    }

    fn items(&mut self, all: &'a [Item]) {
        for item in all {
            if let Item::Expr(e, _, _) = item {
                self.inside(e);
            }
        }
    }

    /// The queries inside an expression.
    fn inside(&mut self, e: &'a Expr) {
        parts(e, &mut |e| self.inside(e));
        if let ExprKind::InSelect(_, s) | ExprKind::Exists(s) | ExprKind::Subquery(s) = &e.kind {
            self.select(s);
        }
    }
}

/// Each expression right inside one, those of a query in it left out.
fn parts<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr)) {
    match &e.kind {
        ExprKind::Unary(_, e)
        | ExprKind::Cast(e, _)
        | ExprKind::InHole(e, _)
        | ExprKind::InSelect(e, _) => f(e),
        ExprKind::Binary(_, _, a, b) => {
            f(a);
            f(b);
        }
        ExprKind::Between(es) => es.iter().for_each(f),
        ExprKind::Like(es) => es.iter().for_each(f),
        ExprKind::InList(e, es) => {
            f(e);
            es.iter().for_each(f);
        }
        ExprKind::Case {
            base,
            whens,
            otherwise,
        } => {
            base.iter().for_each(|e| f(e));
            for (when, then) in whens {
                f(when);
                f(then);
            }
            otherwise.iter().for_each(|e| f(e));
        }
        ExprKind::Call(call) => {
            call.args.iter().for_each(&mut *f);
            call.filter.iter().for_each(f);
        }
        ExprKind::Exists(_)
        | ExprKind::Subquery(_)
        | ExprKind::Column(..)
        | ExprKind::Integer(_)
        | ExprKind::Real(_)
        | ExprKind::Text(_)
        | ExprKind::Null
        | ExprKind::Bool
        | ExprKind::Hole(_) => {}
    }
}

/// Every column an expression names.
fn columns<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Option<Name>, &'a Name)) {
    if let ExprKind::Column(of, name) = &e.kind {
        f(of, name);
    }
    parts(e, &mut |e| columns(e, f));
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

/// The conditions that all have to be true for a `where` to be.
fn conjuncts<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
    match &e.kind {
        ExprKind::Binary(Bin::And, _, a, b) => {
            conjuncts(a, out);
            conjuncts(b, out);
        }
        _ => out.push(e),
    }
}

/// Whether a `where` asks something of the rows. `where true` is how a statement says that
/// every row is meant, and `where a.id = b.a_id` only says how two tables are joined.
fn asks(e: &Expr) -> bool {
    let mut all = Vec::new();
    conjuncts(e, &mut all);
    all.into_iter().any(|e| {
        if let ExprKind::Binary(Bin::Eq | Bin::Is, _, a, b) = &e.kind {
            if let (Some((Some(a), _)), Some((Some(b), _))) = (column(a), column(b)) {
                return a.eq_ignore_ascii_case(&b);
            }
        }
        let mut any = matches!(
            e.kind,
            ExprKind::Exists(_) | ExprKind::Subquery(_) | ExprKind::InSelect(..)
        );
        columns(e, &mut |_, _| any = true);
        any
    })
}

/// The columns it gives the greatest or the least of, however that is wrapped:
/// `coalesce(max(at), 0)`.
fn ends(e: &Expr, l: &mut Looks) {
    if let ExprKind::Call(call) = &e.kind {
        let name = call.name.text.to_lowercase();
        if let (true, [e]) = (
            ["max", "min"].contains(&name.as_str()),
            call.args.as_slice(),
        ) {
            l.order.extend(column(e));
        }
    }
    parts(e, &mut |e| ends(e, l));
}

/// What a condition holds each column to, where all of it has to be true: not under a `not`,
/// and a side of an `or` is kept apart.
fn holds(e: &Expr, l: &mut Looks) {
    match &e.kind {
        ExprKind::Binary(Bin::And, _, a, b) => {
            holds(a, l);
            holds(b, l);
        }
        ExprKind::Binary(Bin::Or, _, a, b) => {
            let mut sides = Looks::default();
            holds(a, &mut sides);
            holds(b, &mut sides);
            for more in [sides.equal, sides.range, sides.either] {
                l.either.extend(more);
            }
        }
        ExprKind::Binary(Bin::Eq | Bin::Is, _, a, b) => {
            l.equal.extend([a, b].into_iter().filter_map(|e| column(e)));
        }
        ExprKind::Binary(Bin::Order, _, a, b) => {
            l.range.extend([a, b].into_iter().filter_map(|e| column(e)));
        }
        ExprKind::Between(es) => l.range.extend(column(&es[0])),
        ExprKind::Like(es) => l.range.extend(column(&es[0])),
        ExprKind::InList(e, _) | ExprKind::InSelect(e, _) | ExprKind::InHole(e, _) => {
            l.equal.extend(column(e));
        }
        _ => {}
    }
}
