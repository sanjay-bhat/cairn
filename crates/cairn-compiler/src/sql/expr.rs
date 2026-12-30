//! What an expression is: its type, whether it can be null, and what type each `{...}` in
//! it has to be, worked out from what stands next to it.

use super::ast::{Bin, Call, Expr, ExprKind, Name, Select, Span, SqlType, Un};
use super::check::{Checker, Mode, Track};
use super::{functions, short, Param};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    Is(SqlType),
    /// `null` itself, which fits any type.
    Null,
    /// There was an error; what is around it says nothing more.
    Bad,
}

impl Ty {
    pub fn known(self) -> Option<SqlType> {
        match self {
            Ty::Is(ty) => Some(ty),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Val {
    pub ty: Ty,
    /// Whether it can be null.
    pub null: bool,
}

/// What a place asks of the value in it. Only a `{...}` has to do what it says; the rest is
/// checked by whoever asked.
#[derive(Clone, Copy, Debug, Default)]
pub struct Want {
    pub ty: Option<SqlType>,
    /// Whether a null means something here.
    pub null: bool,
}

impl Want {
    pub fn of(ty: SqlType) -> Want {
        Want {
            ty: Some(ty),
            null: false,
        }
    }
}

const BAD: Val = Val {
    ty: Ty::Bad,
    null: false,
};

fn val(ty: SqlType, null: bool) -> Val {
    Val {
        ty: Ty::Is(ty),
        null,
    }
}

/// Whether nothing inside says what type this is, so that its place has to: a `{...}`, a
/// `null`, and what is made only of them.
fn untyped(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Hole(_) | ExprKind::Null => true,
        ExprKind::Unary(Un::Sign | Un::Collate, e) => untyped(e),
        ExprKind::Binary(Bin::Arith | Bin::Div | Bin::Rem, _, a, b) => untyped(a) && untyped(b),
        ExprKind::Case {
            whens, otherwise, ..
        } => {
            whens.iter().all(|(_, then)| untyped(then))
                && otherwise.as_ref().is_none_or(|e| untyped(e))
        }
        ExprKind::Call(call) => match call.name.text.as_str() {
            "iif" => call.args.iter().skip(1).all(untyped),
            "coalesce" | "ifnull" | "nullif" | "min" | "max" | "sum" | "abs" => {
                call.args.iter().all(untyped)
            }
            _ => false,
        },
        _ => false,
    }
}

impl Checker<'_> {
    fn bad(&mut self, span: Span, message: impl Into<String>, help: &str) -> Val {
        let mut e = self.lx.error(span, message);
        if !help.is_empty() {
            e.help = Some(help.to_string());
        }
        self.report(e);
        BAD
    }

    // ---- Names ----

    /// The column a name means: (level, source, column). `None` if there is none, or more
    /// than one.
    pub fn find(&self, table: Option<&Name>, name: &Name) -> Option<(usize, usize, usize)> {
        for (l, level) in self.levels.iter().enumerate().rev() {
            let mut found = None;
            for (s, source) in level.sources.iter().enumerate() {
                let here = match table {
                    Some(t) => t.text.eq_ignore_ascii_case(&source.name),
                    None => !source.hidden,
                };
                if !here {
                    continue;
                }
                match source.columns.find(&name.text) {
                    Some(_) if found.is_some() => return None,
                    Some(c) => found = Some((l, s, c)),
                    // SQLite would go on to a table of the same name further out.
                    None if table.is_some() => return None,
                    None => {}
                }
            }
            if found.is_some() {
                return found;
            }
            let lower = name.text.to_ascii_lowercase();
            if table.is_none() && level.aliases.iter().any(|a| a.0 == lower) {
                return None;
            }
        }
        None
    }

    fn column(&mut self, span: Span, table: Option<&Name>, name: &Name) -> Val {
        let Some((l, s, c)) = self.find(table, name) else {
            return self.not_a_column(table, name);
        };
        for track in &mut self.tracks {
            track.local |= l == track.level;
            track.outer |= l < track.level;
        }
        if s >= self.levels[l].joined {
            let message = format!("`{}` is of a table joined later", short(&name.text));
            return self.bad(
                span,
                message,
                "An `on` can use the tables before it, and its own.",
            );
        }
        let source = &self.levels[l].sources[s];
        let (shown, ty, null) = source.columns.list[c].clone();
        let null = null || source.null;
        if self.rule.is_some() {
            self.named.push(shown.to_ascii_lowercase());
        }
        match self.bare(l, s, c, &shown, span) {
            true => val(ty, null),
            false => BAD,
        }
    }

    /// Reports a column that isn't the same for the whole group it is read for.
    pub fn bare(
        &mut self,
        level: usize,
        source: usize,
        column: usize,
        name: &str,
        span: Span,
    ) -> bool {
        let l = &self.levels[level];
        if l.mode != Mode::Group || l.shared(source, column) {
            return true;
        }
        let help = format!("Say which: `min({name})` or `max({name})`. Or add it to `group by`.");
        let message = match l.grouped {
            true => format!("`{name}` can differ from row to row of a group"),
            false => format!("this gives one row for the whole table, which has many a `{name}`"),
        };
        self.bad(span, message, &help);
        false
    }

    /// A name that is no column: what a `select` calls one of its values, or an error.
    fn not_a_column(&mut self, table: Option<&Name>, name: &Name) -> Val {
        let shown = short(&name.text);
        if let Some(t) = table {
            let sources = self.levels.iter().rev().flat_map(|l| &l.sources);
            let mut sources = sources.map(|s| (s.name.clone(), s.columns.clone()));
            let found = sources.find(|s| t.text.eq_ignore_ascii_case(&s.0));
            let Some((_, columns)) = found else {
                let names: Vec<String> = self
                    .levels
                    .iter()
                    .flat_map(|l| l.sources.iter().map(|s| s.name.clone()))
                    .collect();
                let message = format!("this query has no table called `{}` here", short(&t.text));
                self.unknown(t, message, names.iter().map(|n| n.as_str()));
                return BAD;
            };
            let message = super::check::no_column(&name.text, &t.text);
            self.unknown(name, message, columns.list.iter().map(|c| c.0.as_str()));
            return BAD;
        }
        let lower = name.text.to_ascii_lowercase();
        let last = self.levels.len().saturating_sub(1);
        for (l, level) in self.levels.iter().enumerate().rev() {
            let known = |s: &&super::check::Source| !s.hidden && s.columns.find(&lower).is_some();
            if level.sources.iter().filter(known).count() > 1 {
                let message = format!("`{shown}` could be a column of more than one table here");
                return self.bad(name.span, message, "Say which, as `orders.id`.");
            }
            let Some((_, given)) = level.aliases.iter().find(|a| a.0 == lower) else {
                continue;
            };
            return match given {
                Some(v) if l == last && level.mode != Mode::Aggregate => *v,
                _ => {
                    let message = format!("`{shown}` is what this `select` calls a value, and it isn't known here yet");
                    self.bad(name.span, message, "Write the value's expression again.")
                }
            };
        }
        let columns: Vec<_> = self
            .levels
            .iter()
            .flat_map(|l| l.sources.iter().map(|s| s.columns.clone()))
            .collect();
        let message = match self.levels.last().map(|l| l.sources.as_slice()) {
            Some([one]) if !one.name.is_empty() => {
                format!("`{}` has no column `{shown}`", one.name)
            }
            None | Some([]) => format!("there is no table here to have a column `{shown}`"),
            _ => format!("no table here has a column `{shown}`"),
        };
        let known = columns
            .iter()
            .flat_map(|c| c.list.iter().map(|c| c.0.as_str()));
        self.unknown(name, message, known);
        BAD
    }

    // ---- Expressions ----

    /// Whether this is, word for word, something the rows are grouped by.
    fn grouped_by(&self, e: &Expr) -> bool {
        let Some(level) = self.levels.last().filter(|l| l.mode == Mode::Group) else {
            return false;
        };
        level.key_spans.iter().any(|key| {
            let long = e.span.to - e.span.from;
            *key == e.span
                || (key.to - key.from == long
                    && (0..long).all(|i| {
                        let (a, b) = ((key.from + i) as usize, (e.span.from + i) as usize);
                        let (x, y) = (self.lx.slice(a), self.lx.slice(b));
                        // Two holes are two values, though they look the same.
                        let hole = x.starts_with(super::lexer::HOLE as char);
                        !hole && (x == y || (!x.starts_with('\'') && x.eq_ignore_ascii_case(y)))
                    }))
        })
    }

    pub fn expr(&mut self, e: &Expr, want: Want) -> Val {
        if self.grouped_by(e) {
            let last = self.levels.len() - 1;
            self.levels[last].mode = Mode::Row;
            let v = self.expression(e, want);
            self.levels[last].mode = Mode::Group;
            return v;
        }
        self.expression(e, want)
    }

    fn expression(&mut self, e: &Expr, want: Want) -> Val {
        use SqlType::{Integer, Real, Text};
        match &e.kind {
            ExprKind::Column(table, name) => self.column(e.span, table.as_ref(), name),
            ExprKind::Integer(_) | ExprKind::Bool => val(Integer, false),
            ExprKind::Real(_) => val(Real, false),
            ExprKind::Text(_) => val(Text, false),
            ExprKind::Null => Val {
                ty: Ty::Null,
                null: true,
            },
            ExprKind::Hole(n) => self.hole(*n, e.span, want, false),
            ExprKind::Unary(un, inner) => match un {
                Un::Collate => self.expr(inner, want),
                Un::Not => Val {
                    null: self.truth(inner),
                    ..val(Integer, false)
                },
                Un::BitNot => {
                    let v = self.expr(inner, Want::of(Integer));
                    self.whole(v, inner.span, "`~`");
                    val(Integer, v.null)
                }
                Un::Sign => {
                    let want = Want {
                        null: false,
                        ..want
                    };
                    let v = self.expr(inner, want);
                    self.number(v, inner.span, "a sign")
                }
            },
            ExprKind::Binary(bin, op, a, b) => self.binary(*bin, *op, a, b, want),
            ExprKind::Between(es) => {
                let (_, nulls) =
                    self.unify(&[(&es[0], false), (&es[1], false), (&es[2], false)], None);
                val(Integer, nulls.contains(&true))
            }
            ExprKind::InList(left, list) => {
                let mut all = vec![(&**left, false)];
                all.extend(list.iter().map(|e| (e, false)));
                let (_, nulls) = self.unify(&all, None);
                val(Integer, nulls.contains(&true))
            }
            ExprKind::InHole(left, n) => {
                let v = self.expr(left, Want::default());
                let want = Want {
                    ty: v.ty.known(),
                    null: false,
                };
                // Its own place is the token after the last of `left ... in`.
                let at = Span {
                    from: e.span.to.saturating_sub(1),
                    to: e.span.to,
                };
                if v.ty != Ty::Bad {
                    self.hole(*n, at, want, true);
                }
                val(Integer, v.null)
            }
            ExprKind::InSelect(left, select) => {
                // Whichever says its type goes first.
                let early = match untyped(left) {
                    true => None,
                    false => Some(self.expr(left, Want::default())),
                };
                let want = Want {
                    ty: early.and_then(|v| v.ty.known()),
                    null: false,
                };
                let row = self.one_column(select, want);
                let left_val = match early {
                    Some(v) => v,
                    None => {
                        let want = Want {
                            ty: row.ty.known(),
                            null: false,
                        };
                        self.expr(left, want)
                    }
                };
                self.join(left_val.ty, row.ty, select.span);
                val(Integer, left_val.null || row.null)
            }
            ExprKind::Like(es) => {
                let mut null = false;
                for e in es.iter() {
                    let v = self.expr(e, Want::of(Text));
                    self.text(v, e.span, "this compares text");
                    null |= v.null;
                }
                val(Integer, null)
            }
            ExprKind::Case {
                base,
                whens,
                otherwise,
            } => {
                match base {
                    Some(base) => {
                        let mut all = vec![(&**base, false)];
                        all.extend(whens.iter().map(|(when, _)| (when, false)));
                        self.unify(&all, None);
                    }
                    None => whens.iter().for_each(|(when, _)| self.condition(when)),
                }
                let results = whens.iter().map(|(_, then)| then);
                let results = results.chain(otherwise.as_deref());
                let results: Vec<_> = results.map(|e| (e, want.null)).collect();
                let (ty, nulls) = self.unify(&results, want.ty);
                Val {
                    ty,
                    null: otherwise.is_none() || nulls.contains(&true),
                }
            }
            ExprKind::Cast(inner, ty) => {
                let want = Want {
                    ty: Some(*ty),
                    null: want.null,
                };
                let v = self.expr(inner, want);
                match v.ty {
                    Ty::Bad => BAD,
                    _ => val(*ty, v.null),
                }
            }
            ExprKind::Call(call) => self.call(call, e.span, want),
            ExprKind::Exists(select) => {
                if self.may_select(select) {
                    self.select(select, None);
                }
                val(Integer, false)
            }
            ExprKind::Subquery(select) => {
                let v = self.one_column(select, want);
                Val {
                    null: v.null || !always_a_row(select),
                    ..v
                }
            }
        }
    }

    fn may_select(&mut self, select: &Select) -> bool {
        let Some(rule) = self.rule else { return true };
        self.fail(select.span, format!("a subquery can't stand in {rule}"));
        false
    }

    /// A subquery used for its one column.
    fn one_column(&mut self, select: &Select, want: Want) -> Val {
        if !self.may_select(select) {
            return BAD;
        }
        let want = Want {
            null: false,
            ..want
        };
        let outs = self.select(select, Some(&[want]));
        if let [one] = outs.as_slice() {
            let at = (select.span.from, select.span.to);
            self.single.insert(at, one.mine.clone());
        }
        match outs.as_slice() {
            [one] => one.val,
            // The `select` had an error of its own.
            [] => BAD,
            _ => self.bad(
                select.span,
                format!(
                    "this subquery gives {} columns, and one is needed",
                    outs.len()
                ),
                "",
            ),
        }
    }

    fn hole(&mut self, n: u32, span: Span, want: Want, list: bool) -> Val {
        let Some(ty) = want.ty else {
            return self.bad(
                span,
                "nothing here says what type this `{...}` is",
                "Say it: `cast({value} as text)`, or `as integer`, or `as real`.",
            );
        };
        if let Some(param) = self.params.get_mut(n as usize) {
            *param = Some(Param {
                ty,
                nullable: want.null,
                list,
                null_safe: None,
                date: None,
            });
        }
        val(ty, want.null)
    }

    /// The type two values can share. Text and a number share none.
    pub fn join(&mut self, a: Ty, b: Ty, span: Span) -> Ty {
        match (a, b) {
            (Ty::Bad, _) | (_, Ty::Bad) => Ty::Bad,
            (Ty::Null, x) | (x, Ty::Null) => x,
            (Ty::Is(x), Ty::Is(y)) if x == y => a,
            (Ty::Is(x), Ty::Is(y)) if x != SqlType::Text && y != SqlType::Text => {
                Ty::Is(SqlType::Real)
            }
            (Ty::Is(x), Ty::Is(y)) => {
                let message = format!("this is `{}`, beside `{}`", y.as_str(), x.as_str());
                let help = format!("To convert it, write `cast(... as {})`.", x.as_str());
                self.bad(span, message, &help).ty
            }
        }
    }

    /// Reads values that have to share a type, those that say their own first. Each comes
    /// with whether a null means something there; gives whether each can be null.
    fn unify(&mut self, es: &[(&Expr, bool)], want: Option<SqlType>) -> (Ty, Vec<bool>) {
        let mut ty = Ty::Null;
        let mut nulls = vec![false; es.len()];
        for late in [false, true] {
            for ((e, null), out) in es.iter().zip(&mut nulls) {
                if untyped(e) != late {
                    continue;
                }
                let want = Want {
                    ty: match late {
                        true => ty.known().or(want),
                        false => want,
                    },
                    null: *null,
                };
                if late && ty == Ty::Bad && want.ty.is_none() {
                    continue;
                }
                let v = self.expr(e, want);
                *out = v.null;
                ty = self.join(ty, v.ty, e.span);
            }
        }
        (ty, nulls)
    }

    fn binary(&mut self, bin: Bin, op: Span, a: &Expr, b: &Expr, want: Want) -> Val {
        use SqlType::{Integer, Text};
        match bin {
            Bin::And | Bin::Or => {
                let (x, y) = (self.truth(a), self.truth(b));
                val(Integer, x || y)
            }
            Bin::Eq | Bin::NotEq | Bin::Order => {
                for e in [a, b] {
                    if matches!(e.kind, ExprKind::Null) {
                        let e = self
                            .lx
                            .error(e.span, "comparing with `null` this way is never true");
                        let e = e.help("Write `is null` or `is not null`.");
                        let e = match bin {
                            Bin::Eq => e.fix(self.lx.at(op), "is"),
                            Bin::NotEq => e.fix(self.lx.at(op), "is not"),
                            _ => e,
                        };
                        self.report(e);
                        return BAD;
                    }
                }
                let (_, nulls) = self.unify(&[(a, false), (b, false)], None);
                let safe = match bin {
                    Bin::Eq => "is",
                    Bin::NotEq => "is not",
                    _ => return val(Integer, nulls.contains(&true)),
                };
                let at = self.lx.at(op);
                for e in [a, b] {
                    if let ExprKind::Hole(n) = e.kind {
                        if let Some(Some(param)) = self.params.get_mut(n as usize) {
                            param.null_safe = Some((at.clone(), safe));
                        }
                    }
                }
                val(Integer, nulls.contains(&true))
            }
            Bin::Is | Bin::IsNot => {
                self.unify(&[(a, true), (b, true)], None);
                val(Integer, false)
            }
            Bin::Concat => {
                let mut null = false;
                for e in [a, b] {
                    null |= self.expr(e, Want::of(Text)).null;
                }
                val(Text, null)
            }
            Bin::Bits => {
                let mut null = false;
                for e in [a, b] {
                    let v = self.expr(e, Want::of(Integer));
                    self.whole(v, e.span, "this operator");
                    null |= v.null;
                }
                val(Integer, null)
            }
            Bin::Arith | Bin::Div | Bin::Rem => {
                let numeric = want.ty.filter(|t| *t != Text);
                // Text beside a number would be an error about the number.
                let (mut ty, mut null, mut bad) = (Ty::Null, false, false);
                let late = untyped(a) && !untyped(b);
                for e in if late { [b, a] } else { [a, b] } {
                    let want = Want {
                        ty: match untyped(e) {
                            true => ty.known().or(numeric),
                            false => numeric,
                        },
                        null: false,
                    };
                    if bad && want.ty.is_none() {
                        continue;
                    }
                    let v = self.expr(e, want);
                    let v = self.number(v, e.span, "arithmetic");
                    bad |= v.ty == Ty::Bad;
                    null |= v.null;
                    ty = self.join(ty, v.ty, e.span);
                }
                // Dividing by nothing gives null, and `%` takes the whole part of what
                // it divides by.
                let divides = match (&bin, &b.kind) {
                    (Bin::Arith, _) => true,
                    (_, ExprKind::Integer(n)) => *n != 0,
                    (Bin::Div, ExprKind::Real(n)) => *n != 0.0,
                    _ => false,
                };
                Val {
                    ty,
                    null: null || !divides,
                }
            }
        }
    }

    // ---- What a place asks for ----

    /// A condition, and whether it can be null.
    fn truth(&mut self, e: &Expr) -> bool {
        let v = self.expr(e, Want::of(SqlType::Integer));
        self.whole(v, e.span, "a condition");
        v.null
    }

    pub fn condition(&mut self, e: &Expr) {
        self.truth(e);
    }

    pub fn whole(&mut self, v: Val, span: Span, what: &str) {
        if let Ty::Is(ty @ (SqlType::Text | SqlType::Real)) = v.ty {
            let message = format!(
                "{what} takes a whole number or a comparison, and this is `{}`",
                ty.as_str()
            );
            self.bad(span, message, "");
        }
    }

    fn number(&mut self, v: Val, span: Span, what: &str) -> Val {
        if v.ty != Ty::Is(SqlType::Text) {
            return v;
        }
        self.bad(
            span,
            format!("{what} takes a number, and this is text"),
            "To join text, write `||`. To read a number in it, write `cast(... as integer)`.",
        )
    }

    fn text(&mut self, v: Val, span: Span, what: &str) {
        if let Ty::Is(ty @ (SqlType::Integer | SqlType::Real)) = v.ty {
            let message = format!("{what}, and this is `{}`", ty.as_str());
            self.bad(span, message, "To convert it, write `cast(... as text)`.");
        }
    }

    // ---- Functions ----

    fn call(&mut self, call: &Call, span: Span, want: Want) -> Val {
        let name = call.name.text.as_str();
        let n = call.args.len();
        if functions::is_aggregate(name, n) {
            return self.aggregate(call, span, want);
        }
        if call.star || call.distinct || call.filter.is_some() {
            let message = format!("`{}` isn't given a group of rows", short(name));
            return self.bad(
                span,
                message,
                "`*`, `distinct` and `filter` are for `count`, `sum` and the like.",
            );
        }
        let args = &call.args;
        let counted = |least: usize, most: usize| {
            let takes = match (least, most) {
                _ if (least..=most).contains(&n) => return None,
                (1, 1) => "one value".to_string(),
                _ if least == most => format!("{least} values"),
                _ if most == usize::MAX => format!("{least} or more values"),
                _ => format!("{least} or {most} values"),
            };
            Some(format!("`{name}` takes {takes}, and this gives {n}"))
        };
        let (least, most) = match name {
            "coalesce" | "min" | "max" => (2, usize::MAX),
            "ifnull" | "nullif" => (2, 2),
            "iif" => (3, 3),
            _ => match functions::find(name) {
                Some(f) => {
                    let most = if f.args.ends_with('m') {
                        usize::MAX
                    } else {
                        f.args.len()
                    };
                    (f.args.trim_end_matches('m').len() - f.optional, most)
                }
                None => {
                    let message = format!("`{}` isn't a function Cairn's SQL has", short(name));
                    if let Some(help) = functions::instead(name) {
                        return self.bad(call.name.span, message, help);
                    }
                    self.unknown(&call.name, message, functions::names());
                    return BAD;
                }
            },
        };
        if let Some(message) = counted(least, most) {
            return self.bad(span, message, "");
        }
        match name {
            "coalesce" | "ifnull" => {
                // A null in any but the last means "take the next".
                let last = args.len() - 1;
                let es: Vec<_> = args
                    .iter()
                    .enumerate()
                    .map(|(i, e)| (e, i < last || want.null))
                    .collect();
                let (ty, nulls) = self.unify(&es, want.ty);
                Val {
                    ty,
                    null: !nulls.contains(&false),
                }
            }
            "min" | "max" => {
                let es: Vec<_> = args.iter().map(|e| (e, false)).collect();
                let (ty, nulls) = self.unify(&es, want.ty);
                Val {
                    ty,
                    null: nulls.contains(&true),
                }
            }
            "nullif" => {
                let (ty, _) = self.unify(&[(&args[0], false), (&args[1], false)], want.ty);
                Val { ty, null: true }
            }
            "iif" => {
                self.condition(&args[0]);
                let es = [(&args[1], want.null), (&args[2], want.null)];
                let (ty, nulls) = self.unify(&es, want.ty);
                Val {
                    ty,
                    null: nulls.contains(&true),
                }
            }
            _ => self.plain(call, want),
        }
    }

    /// A function whose rules are its line in the table.
    fn plain(&mut self, call: &Call, want: Want) -> Val {
        use SqlType::{Integer, Real, Text};
        let Some(f) = functions::find(&call.name.text) else {
            return BAD;
        };
        let mut null = f.null;
        let mut first = None;
        let letters = f.args.chars().chain(std::iter::repeat('m'));
        for (e, letter) in call.args.iter().zip(letters) {
            if letter == 'f' || letter == 'm' {
                let steady = match &e.kind {
                    ExprKind::Text(t) => letter == 'f' || functions::steady(t),
                    _ => false,
                };
                if !steady {
                    self.bad(
                        e.span,
                        "a date's format and its changes are written out in quotes, and don't depend on the machine",
                        "Such as `'%Y-%m'`, `'unixepoch'` or `'+1 day'`. There is no `'localtime'`.",
                    );
                }
                continue;
            }
            let ty = match letter {
                't' => Some(Text),
                'i' => Some(Integer),
                'r' => Some(Real),
                _ if f.null => Some(Integer),
                _ => want.ty.filter(|t| *t != Text),
            };
            let v = self.expr(e, Want { ty, null: false });
            if let (true, ExprKind::Hole(n)) = (f.args.contains('m'), &e.kind) {
                if let Some(Some(param)) = self.params.get_mut(*n as usize) {
                    let told = |e: &Expr| matches!(&e.kind, ExprKind::Text(t) if t.eq_ignore_ascii_case("unixepoch"));
                    param.date = Some((f.name, call.args.iter().any(told)));
                }
            }
            let what = format!("`{}`", f.name);
            match letter {
                't' => self.text(v, e.span, &format!("{what} takes text")),
                'i' => self.whole(v, e.span, &what),
                _ => {
                    self.number(v, e.span, &what);
                }
            }
            first = first.or(Some(v.ty));
            null |= v.null;
        }
        let ty = match f.result {
            't' => Text,
            'i' => Integer,
            'r' => Real,
            _ => {
                return Val {
                    ty: match first {
                        Some(Ty::Is(Text)) | None => Ty::Bad,
                        Some(ty) => ty,
                    },
                    null,
                }
            }
        };
        val(ty, null)
    }

    fn aggregate(&mut self, call: &Call, span: Span, want: Want) -> Val {
        use SqlType::{Integer, Real, Text};
        let name = call.name.text.as_str();
        let n = call.args.len();
        let right = match name {
            "count" => n == usize::from(!call.star),
            "group_concat" => !call.star && (n == 1 || (n == 2 && !call.distinct)),
            _ => !call.star && n == 1,
        };
        if !right {
            return self.bad(
                span,
                format!("`{name}` isn't called like this"),
                "`count(*)`, `count(id)`, `sum(price)`.",
            );
        }
        let last = self.levels.len().saturating_sub(1);
        match self.levels.last().map(|l| l.mode) {
            Some(Mode::Group) => {}
            Some(Mode::Aggregate) => {
                return self.bad(
                    span,
                    format!("`{name}` can't stand inside another like it"),
                    "",
                );
            }
            _ => {
                let message =
                    format!("`{name}` is over many rows, and here there is one at a time");
                return self.bad(span, message, "To choose groups by it, use `having`.");
            }
        }
        self.levels[last].mode = Mode::Aggregate;
        self.tracks.push(Track {
            level: last,
            local: false,
            outer: false,
        });
        let mut vals = Vec::new();
        for (i, e) in call.args.iter().enumerate() {
            let ty = match i {
                0 => want.ty.filter(|_| ["min", "max", "sum"].contains(&name)),
                _ => Some(Text),
            };
            vals.push(self.expr(e, Want { ty, null: false }));
        }
        let local = self.tracks.last().is_some_and(|t| t.local);
        call.filter.iter().for_each(|e| self.condition(e));
        let track = self.tracks.pop();
        self.levels[last].mode = Mode::Group;
        // SQLite gives such a one to the outer query, whose rows it is then over.
        if !local && track.is_some_and(|t| t.outer) {
            let message = format!("this `{name}` reads only the query around it");
            return self.bad(
                span,
                message,
                "Read a column of the inner query's tables too, or move it out.",
            );
        }
        let Some(first) = vals.first().copied() else {
            return val(Integer, false);
        };
        // Over no rows there is nothing to add up. Each group of a `group by` has a row.
        let null = first.null || call.filter.is_some() || !self.levels[last].grouped;
        match name {
            "count" => val(Integer, false),
            "min" | "max" => Val { ty: first.ty, null },
            "group_concat" => {
                if let (Some(v), Some(e)) = (vals.get(1), call.args.get(1)) {
                    self.text(*v, e.span, "what goes between has to be text");
                }
                val(Text, null)
            }
            _ => {
                let e = &call.args[0];
                let v = self.number(first, e.span, &format!("`{name}`"));
                match name {
                    "total" => val(Real, false),
                    "avg" => val(Real, null),
                    _ => Val { ty: v.ty, null },
                }
            }
        }
    }
}

/// Whether a subquery has a row whatever is in the tables: `(select count(*) from orders)`.
fn always_a_row(select: &Select) -> bool {
    let [core] = select.cores.as_slice() else {
        return false;
    };
    let aggregate = core.items.iter().any(|i| match i {
        super::ast::Item::Expr(e, ..) => e.aggregate,
        _ => false,
    });
    let one = aggregate || (core.from.is_empty() && core.filter.is_none());
    one && core.group.is_empty() && core.having.is_none() && select.limit.is_none()
}
