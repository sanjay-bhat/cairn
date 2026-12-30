//! A `select` checked: its tables, its groups, its columns and their order.

use super::ast::{Core, Expr, ExprKind, Item, Select, Span, SqlType, Un, With};
use super::check::{Checker, Level, Mode, Out, Source};
use super::expr::{Ty, Val, Want};
use super::owner::{both, hole, Reach};
use super::MAX_COLUMNS;

impl Checker<'_> {
    /// Reads `with`, and leaves its names for what follows. `end_with` takes them away.
    pub fn with(&mut self, with: &[With]) -> usize {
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
                self.withs.push((name, columns));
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
                out.mine = both(&out.mine, &other.mine);
                out.hole = out.hole.filter(|h| other.hole == Some(*h));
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
        if let Some(e) = &select.limit {
            let out = match &e.kind {
                ExprKind::Unary(_, e) => &e.kind,
                kind => kind,
            };
            if !matches!(out, ExprKind::Integer(_)) && !self.limits.contains(&e.span) {
                self.limits.push(e.span);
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
        // An `on` of a `left join` says something of the table it joins alone: the rows of
        // the others stay, whether it is true or not.
        let ons = core.from.iter().enumerate();
        let ons = ons.filter_map(|(i, f)| Some((f.left.then_some(i), f.on.as_ref()?)));
        let filter = core.filter.iter().map(|e| (None, e));
        let conditions: Vec<(Option<usize>, &Expr)> = ons.chain(filter).collect();
        self.tie(&conditions);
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
        self.tie(&conditions);
        self.owe_level(Reach::Reads, core.filter.as_ref());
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

    pub fn items(&mut self, items: &[Item], wants: Option<&[Want]>) -> Vec<Out> {
        let mut outs = Vec::new();
        let last = self.levels.len() - 1;
        for item in items {
            let (span, table) = match item {
                Item::Star(span) => (*span, None),
                Item::TableStar(name) => (name.span, Some(name)),
                Item::Expr(e, alias, span) => {
                    let want = wants.and_then(|w| w.get(outs.len()).copied());
                    let val = self.expr(e, want.unwrap_or_default());
                    let (mut name, mut written, mut column) = (None, None, None);
                    if let ExprKind::Column(table, n) = &e.kind {
                        if let Some((l, s, c)) = self.find(table.as_ref(), n) {
                            name = Some(self.levels[l].sources[s].columns.list[c].0.clone());
                            written = Some(n.text.clone());
                            column = (l == last).then_some((s, c));
                        }
                    }
                    outs.push(Out {
                        name: alias.as_ref().map(|a| a.text.clone()).or(name),
                        written: alias.as_ref().map(|a| a.text.clone()).or(written),
                        alias: alias.is_some(),
                        span: *span,
                        val,
                        column,
                        mine: self.marks_of(e),
                        hole: hole(item),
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
                    name: Some(name.clone()),
                    written: Some(name),
                    alias: false,
                    span,
                    val,
                    column: Some((s, c)),
                    mine: self.marks_at(last, s, c),
                    hole: None,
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
