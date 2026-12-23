//! Exhaustiveness and reachability for `match`.
//!
//! This is the "usefulness" algorithm (Maranget, *Warnings for pattern matching*, 2007),
//! simplified to what Cairn has: enum cases, `Option`, `Result`, `bool`, tuples and records.
//! Numbers and strings have infinitely many values, so only a wildcard or binding covers them.
//!
//! Recursion is bounded by the patterns themselves: a column is only split into
//! constructors when some row names a constructor there.

use std::collections::HashSet;

use super::ty::Ty;

/// One constructor of a type: an enum case, `Some`, `true`, a tuple...
#[derive(Clone, Debug, PartialEq)]
pub struct Ctor {
    pub name: String,
    /// For user enum cases, the enum's name: nested witnesses print `LoadError.Http(_)`.
    pub qualifier: Option<String>,
    pub arity: usize,
    /// Cases without data print without parentheses: `None`, `Empty`.
    pub unit: bool,
}

/// A pattern reduced to what exhaustiveness needs.
#[derive(Clone, Debug, PartialEq)]
pub enum Pat {
    Wild,
    Ctor(Ctor, Vec<Pat>),
    /// One value of a type with infinitely many: a number or string literal, keyed by its
    /// value. Never covers a type, but a second arm with the same literal is unreachable.
    Lit(String),
    /// Matches some values of a type with infinitely many. Never covers a type.
    Partial,
    /// A case of a standard-library enum the checker can't list yet. Treated as covering
    /// for exhaustiveness (so no false "missing" errors), and as partial for reachability.
    Lenient,
}

/// Lists the constructors of a type and their field types, or `None` if they can't be listed.
pub trait Ctors {
    fn ctors(&self, ty: &Ty) -> Option<Vec<(Ctor, Vec<Ty>)>>;

    /// May a later release add a constructor to `ty`? Then naming all of today's doesn't
    /// cover it: something has to take the rest (decision 0110).
    fn grows(&self, _ty: &Ty) -> bool {
        false
    }
}

/// The same types, as if none of them could grow: is only a catch-all missing?
pub struct AsToday<'a>(pub &'a dyn Ctors);

impl Ctors for AsToday<'_> {
    fn ctors(&self, ty: &Ty) -> Option<Vec<(Ctor, Vec<Ty>)>> {
        self.0.ctors(ty)
    }
}

/// How much work checking one file's patterns may take, counted in rows looked at. A tuple
/// of n values matched by arms that each name one of them has 2ⁿ combinations to rule out,
/// so twenty lines can ask for a million times the work of twenty ordinary ones.
const MAX_WORK: usize = 4_000_000;

thread_local! {
    static WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Starts the count again, for a new file.
pub fn start_file() {
    WORK.with(|w| w.set(0));
}

/// Has this file used up its work? Answers given since then are not answers: nothing is
/// missing and everything is reachable.
pub fn spent() -> bool {
    WORK.with(|w| w.get() > MAX_WORK)
}

fn spend(rows: usize) -> bool {
    WORK.with(|w| {
        w.set(w.get().saturating_add(rows + 1));
        w.get() > MAX_WORK
    })
}

/// What's missing from a `match`.
pub struct Missing {
    pub patterns: Vec<Pat>,
    /// True if there are more than `limit` missing patterns.
    pub more: bool,
}

/// The patterns missing from `rows` (one per arm, guards excluded) for a value of type `ty`.
pub fn missing_patterns(rows: &[Pat], ty: &Ty, src: &dyn Ctors, limit: usize) -> Missing {
    // `match x {}`: list the cases rather than offering `_`.
    if rows.is_empty() {
        if let Some(all) = src.ctors(ty).filter(|a| !a.is_empty()) {
            let mut patterns: Vec<Pat> = all
                .iter()
                .map(|(c, _)| Pat::Ctor(c.clone(), vec![Pat::Wild; c.arity]))
                .collect();
            if src.grows(ty) {
                patterns.push(Pat::Wild);
            }
            let more = patterns.len() > limit;
            patterns.truncate(limit);
            return Missing { more, patterns };
        }
    }
    let mut matrix: Vec<Vec<Pat>> = rows.iter().map(|p| vec![covering(p)]).collect();
    let mut patterns = Vec::new();
    while patterns.len() <= limit {
        match witness(&matrix, std::slice::from_ref(ty), src) {
            Some(mut w) => {
                let p = w.remove(0);
                matrix.push(vec![p.clone()]);
                patterns.push(p);
            }
            None => break,
        }
    }
    let more = patterns.len() > limit;
    patterns.truncate(limit);
    Missing { patterns, more }
}

/// Could `row` match a value that none of `earlier` match? If not, the arm is unreachable.
pub fn is_useful(earlier: &[Pat], row: &Pat, ty: &Ty, src: &dyn Ctors) -> bool {
    let mut m = Matrix::default();
    for p in earlier {
        m.push(p.clone());
    }
    m.is_useful(row, ty, src)
}

/// The arms of a `match` so far, one row each, kept between arms so checking each new arm
/// doesn't rebuild the rows.
#[derive(Default)]
pub struct Matrix {
    rows: Vec<Vec<Pat>>,
    /// Set once a row of wildcards is in: every later arm is then unreachable.
    has_wild: bool,
    /// The literals seen at the top, for a fast duplicate check.
    lits: HashSet<String>,
    /// The constructors named at the top: an arm naming a new one is always reachable.
    heads: HashSet<String>,
}

impl Matrix {
    pub fn push(&mut self, p: Pat) {
        match &p {
            Pat::Wild => self.has_wild = true,
            Pat::Lit(v) => {
                self.lits.insert(v.clone());
            }
            Pat::Ctor(c, _) => {
                self.heads.insert(c.name.clone());
            }
            _ => {}
        }
        self.rows.push(vec![p]);
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Could `row` match a value that none of the rows so far match?
    pub fn is_useful(&self, row: &Pat, ty: &Ty, src: &dyn Ctors) -> bool {
        if self.has_wild {
            return false;
        }
        match row {
            // Only a wildcard (handled above) or the same literal covers a literal.
            Pat::Lit(v) => !self.lits.contains(v),
            Pat::Partial | Pat::Lenient => true,
            // No earlier row is a wildcard, so only rows naming the same constructor cover it.
            Pat::Ctor(c, _) if !self.heads.contains(&c.name) => true,
            _ => useful(
                &self.rows,
                std::slice::from_ref(row),
                std::slice::from_ref(ty),
                src,
            ),
        }
    }
}

/// For exhaustiveness, lenient cases count as covering.
fn covering(p: &Pat) -> Pat {
    match p {
        Pat::Lenient => Pat::Wild,
        Pat::Ctor(c, args) => Pat::Ctor(c.clone(), args.iter().map(covering).collect()),
        other => other.clone(),
    }
}

/// The constructors of a column's type. When the type is unknown but the column holds a
/// tuple pattern, the tuple is still its only constructor.
fn column_ctors(src: &dyn Ctors, ty: &Ty, rows: &[Vec<Pat>]) -> Option<Vec<(Ctor, Vec<Ty>)>> {
    if let Some(all) = src.ctors(ty) {
        return Some(all);
    }
    rows.iter().find_map(|r| match &r[0] {
        Pat::Ctor(c, _) if c.name == "()" => Some(vec![(c.clone(), vec![Ty::Unknown; c.arity])]),
        _ => None,
    })
}

/// The names of the constructors the rows use in their first column.
fn used_ctors(rows: &[Vec<Pat>]) -> HashSet<&str> {
    rows.iter()
        .filter_map(|r| match &r[0] {
            Pat::Ctor(c, _) => Some(c.name.as_str()),
            _ => None,
        })
        .collect()
}

fn all_wild(row: &[Pat]) -> bool {
    row.iter().all(|p| *p == Pat::Wild)
}

/// A vector of values (one per column) that no row matches, if there is one.
fn witness(rows: &[Vec<Pat>], tys: &[Ty], src: &dyn Ctors) -> Option<Vec<Pat>> {
    if spend(rows.len()) {
        return None;
    }
    if rows.iter().any(|r| all_wild(r)) {
        return None;
    }
    if tys.is_empty() {
        return if rows.is_empty() {
            Some(Vec::new())
        } else {
            None
        };
    }
    let ty = &tys[0];
    let rest = &tys[1..];
    let used = used_ctors(rows);
    let all = if used.is_empty() {
        None
    } else {
        column_ctors(src, ty, rows)
    };
    if let Some(all) = &all {
        if !all.is_empty() && all.iter().all(|(c, _)| used.contains(c.name.as_str())) {
            let groups = Groups::new(rows);
            for (c, field_tys) in all {
                let specialized = groups.specialize(c);
                let mut tys2 = field_tys.clone();
                tys2.extend_from_slice(rest);
                if let Some(w) = witness(&specialized, &tys2, src) {
                    let (args, tail) = w.split_at(c.arity);
                    let mut out = vec![Pat::Ctor(c.clone(), args.to_vec())];
                    out.extend_from_slice(tail);
                    return Some(out);
                }
            }
            if !src.grows(ty) {
                return None;
            }
            // Every case there is today is handled. One added later isn't, unless a row
            // takes whatever is here.
            let mut out = vec![Pat::Wild];
            out.extend(witness(&default_rows(rows), rest, src)?);
            return Some(out);
        }
    }
    let defaults = default_rows(rows);
    let w = witness(&defaults, rest, src)?;
    // Name a missing constructor only when some row names one here; otherwise `_` says it best.
    let head = match &all {
        Some(all) => match all.iter().find(|(c, _)| !used.contains(c.name.as_str())) {
            Some((c, _)) => Pat::Ctor(c.clone(), vec![Pat::Wild; c.arity]),
            None => Pat::Wild,
        },
        None => Pat::Wild,
    };
    let mut out = vec![head];
    out.extend(w);
    Some(out)
}

fn useful(rows: &[Vec<Pat>], q: &[Pat], tys: &[Ty], src: &dyn Ctors) -> bool {
    if spend(rows.len()) {
        return true;
    }
    if rows.iter().any(|r| all_wild(r)) {
        return false;
    }
    if q.is_empty() {
        return rows.is_empty();
    }
    let rest_tys = &tys[1..];
    match &q[0] {
        Pat::Ctor(c, args) => {
            let probe = vec![vec![q[0].clone()]];
            let Some(all) = src
                .ctors(&tys[0])
                .or_else(|| column_ctors(src, &tys[0], &probe))
            else {
                return useful(&default_rows(rows), &q[1..], rest_tys, src);
            };
            let field_tys = all
                .iter()
                .find(|(x, _)| x.name == c.name)
                .map(|(_, f)| f.clone())
                .unwrap_or_else(|| vec![Ty::Unknown; c.arity]);
            let mut q2 = args.clone();
            q2.extend_from_slice(&q[1..]);
            let mut tys2 = field_tys;
            tys2.extend_from_slice(rest_tys);
            useful(&specialize(rows, c), &q2, &tys2, src)
        }
        Pat::Wild => {
            let used = used_ctors(rows);
            let all = if used.is_empty() {
                None
            } else {
                column_ctors(src, &tys[0], rows)
            };
            match all {
                Some(all)
                    if !all.is_empty()
                        && all.iter().all(|(c, _)| used.contains(c.name.as_str())) =>
                {
                    all.iter().any(|(c, field_tys)| {
                        let mut q2 = vec![Pat::Wild; c.arity];
                        q2.extend_from_slice(&q[1..]);
                        let mut tys2 = field_tys.clone();
                        tys2.extend_from_slice(rest_tys);
                        useful(&specialize(rows, c), &q2, &tys2, src)
                    }) || (src.grows(&tys[0])
                        && useful(&default_rows(rows), &q[1..], rest_tys, src))
                }
                _ => useful(&default_rows(rows), &q[1..], rest_tys, src),
            }
        }
        // A literal: only a wildcard or the same literal above it can make it unreachable.
        Pat::Lit(v) => {
            let same: Vec<Vec<Pat>> = rows
                .iter()
                .filter(|r| r[0] == Pat::Wild || matches!(&r[0], Pat::Lit(x) if x == v))
                .map(|r| r[1..].to_vec())
                .collect();
            useful(&same, &q[1..], rest_tys, src)
        }
        // An unlisted case: only a wildcard above it can make it unreachable.
        Pat::Partial | Pat::Lenient => useful(&default_rows(rows), &q[1..], rest_tys, src),
    }
}

/// Rows grouped by the constructor at their head, so specialising for each of N
/// constructors costs O(rows) in all rather than O(N × rows).
struct Groups<'a> {
    by_name: std::collections::HashMap<&'a str, Vec<&'a Vec<Pat>>>,
    wild: Vec<&'a Vec<Pat>>,
}

impl<'a> Groups<'a> {
    fn new(rows: &'a [Vec<Pat>]) -> Self {
        let mut g = Groups {
            by_name: std::collections::HashMap::new(),
            wild: Vec::new(),
        };
        for r in rows {
            match &r[0] {
                Pat::Ctor(c, _) => g.by_name.entry(c.name.as_str()).or_default().push(r),
                Pat::Wild => g.wild.push(r),
                _ => {}
            }
        }
        g
    }

    /// The same rows as `specialize(rows, c)`, perhaps in another order (which doesn't
    /// change the answer).
    fn specialize(&self, c: &Ctor) -> Vec<Vec<Pat>> {
        let named = self.by_name.get(c.name.as_str()).into_iter().flatten();
        named
            .chain(self.wild.iter())
            .map(|r| match &r[0] {
                Pat::Ctor(_, args) => {
                    let mut v = args.clone();
                    v.extend_from_slice(&r[1..]);
                    v
                }
                _ => {
                    let mut v = vec![Pat::Wild; c.arity];
                    v.extend_from_slice(&r[1..]);
                    v
                }
            })
            .collect()
    }
}

fn default_rows(rows: &[Vec<Pat>]) -> Vec<Vec<Pat>> {
    rows.iter()
        .filter(|r| r[0] == Pat::Wild)
        .map(|r| r[1..].to_vec())
        .collect()
}

fn specialize(rows: &[Vec<Pat>], c: &Ctor) -> Vec<Vec<Pat>> {
    rows.iter()
        .filter_map(|r| match &r[0] {
            Pat::Ctor(x, args) if x.name == c.name => {
                let mut v = args.clone();
                v.extend_from_slice(&r[1..]);
                Some(v)
            }
            Pat::Wild => {
                let mut v = vec![Pat::Wild; c.arity];
                v.extend_from_slice(&r[1..]);
                Some(v)
            }
            _ => None,
        })
        .collect()
}

/// Source text for a pattern. `top` decides whether user enum cases are qualified:
/// at the top of a `match` on that enum the bare case name is enough.
pub fn render(p: &Pat, top: bool) -> String {
    match p {
        Pat::Wild | Pat::Lit(_) | Pat::Partial | Pat::Lenient => "_".into(),
        // A list, from its chain of first items and rests: `[_, _, ..]`, `[x]`.
        Pat::Ctor(c, _) if c.name == "[..]" => {
            let mut items = Vec::new();
            let mut at = p;
            let open = loop {
                match at {
                    Pat::Ctor(c, args) if c.name == "[..]" && args.len() == 2 => {
                        items.push(render(&args[0], false));
                        at = &args[1];
                    }
                    Pat::Ctor(c, _) if c.name == "[]" => break false,
                    _ => break true,
                }
            };
            if open {
                items.push("..".into());
            }
            format!("[{}]", items.join(", "))
        }
        Pat::Ctor(c, args) => {
            if c.name == "()" {
                let inner: Vec<String> = args.iter().map(|a| render(a, false)).collect();
                return format!("({})", inner.join(", "));
            }
            let name = match (&c.qualifier, top) {
                (Some(q), false) => format!("{q}.{}", c.name),
                _ => c.name.clone(),
            };
            if c.unit {
                name
            } else {
                let inner: Vec<String> = args.iter().map(|a| render(a, false)).collect();
                format!("{name}({})", inner.join(", "))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Src;
    fn ctor(name: &str, q: Option<&str>, arity: usize) -> Ctor {
        Ctor {
            name: name.into(),
            qualifier: q.map(Into::into),
            arity,
            unit: arity == 0,
        }
    }
    fn tf(b: bool) -> Pat {
        Pat::Ctor(ctor(if b { "true" } else { "false" }, None, 0), vec![])
    }
    impl Ctors for Src {
        fn ctors(&self, ty: &Ty) -> Option<Vec<(Ctor, Vec<Ty>)>> {
            match ty {
                Ty::Named(n, _) if n == "Shape" => Some(vec![
                    (ctor("Circle", Some("Shape"), 1), vec![Ty::Double]),
                    (ctor("Rect", Some("Shape"), 2), vec![Ty::Double, Ty::Double]),
                    (ctor("Empty", Some("Shape"), 0), vec![]),
                ]),
                Ty::Result(t, e) => Some(vec![
                    (ctor("Ok", None, 1), vec![(**t).clone()]),
                    (ctor("Err", None, 1), vec![(**e).clone()]),
                ]),
                Ty::Bool => Some(vec![
                    (ctor("true", None, 0), vec![]),
                    (ctor("false", None, 0), vec![]),
                ]),
                Ty::Tuple(ts) => Some(vec![(ctor("()", None, ts.len()), ts.clone())]),
                Ty::Named(n, _) if n == "Grows" => Some(vec![
                    (ctor("A", Some("Grows"), 0), vec![]),
                    (ctor("B", Some("Grows"), 1), vec![Ty::Bool]),
                ]),
                _ => None,
            }
        }
        fn grows(&self, ty: &Ty) -> bool {
            matches!(ty, Ty::Named(n, _) if n == "Grows")
        }
    }

    /// Naming every case of a type that may grow leaves the cases it doesn't have yet.
    #[test]
    fn a_type_that_grows_needs_a_catch_all() {
        let ty = Ty::Named("Grows".into(), vec![]);
        let a = Pat::Ctor(ctor("A", Some("Grows"), 0), vec![]);
        let b = Pat::Ctor(ctor("B", Some("Grows"), 1), vec![Pat::Wild]);
        assert_eq!(missing(&[a.clone(), b.clone()], &ty), ["_"]);
        assert_eq!(missing(std::slice::from_ref(&a), &ty), ["B(_)", "_"]);
        assert_eq!(missing(&[], &ty), ["A", "B(_)", "_"]);
        assert!(missing(&[a.clone(), Pat::Wild], &ty).is_empty());
        assert!(
            missing_patterns(&[a.clone(), b.clone()], &ty, &AsToday(&Src), 12)
                .patterns
                .is_empty()
        );
        // The catch-all after every case is reachable, and a second one isn't.
        assert!(is_useful(&[a.clone(), b.clone()], &Pat::Wild, &ty, &Src));
        assert!(!is_useful(&[a.clone(), Pat::Wild], &Pat::Wild, &ty, &Src));
        // Inside a `Result`, and beside another value.
        let of = Ty::Result(Box::new(Ty::Int), Box::new(ty.clone()));
        let ok = Pat::Ctor(ctor("Ok", None, 1), vec![Pat::Wild]);
        let err = |p: Pat| Pat::Ctor(ctor("Err", None, 1), vec![p]);
        let named = [ok.clone(), err(a.clone()), err(b.clone())];
        assert_eq!(missing(&named, &of), ["Err(_)"]);
        assert!(is_useful(&named, &err(Pat::Wild), &of, &Src));
        assert!(missing(&[ok, err(Pat::Wild)], &of).is_empty());
        let pair = Ty::Tuple(vec![ty, Ty::Bool]);
        let rows = [
            tuple(vec![a, Pat::Wild]),
            tuple(vec![b, Pat::Wild]),
            tuple(vec![Pat::Wild, tf(true)]),
        ];
        assert_eq!(missing(&rows, &pair), ["(_, false)"]);
    }

    fn shape() -> Ty {
        Ty::Named("Shape".into(), vec![])
    }

    fn missing(rows: &[Pat], ty: &Ty) -> Vec<String> {
        missing_patterns(rows, ty, &Src, 12)
            .patterns
            .iter()
            .map(|p| render(p, true))
            .collect()
    }

    fn tuple(ps: Vec<Pat>) -> Pat {
        Pat::Ctor(ctor("()", None, ps.len()), ps)
    }

    #[test]
    fn finds_missing_cases() {
        let rows = vec![Pat::Ctor(ctor("Circle", Some("Shape"), 1), vec![Pat::Wild])];
        assert_eq!(missing(&rows, &shape()), ["Rect(_, _)", "Empty"]);
    }

    #[test]
    fn wildcard_covers_everything() {
        assert!(missing(&[Pat::Wild], &shape()).is_empty());
    }

    #[test]
    fn nested_cases_must_all_be_covered() {
        let res = Ty::Result(Box::new(Ty::Int), Box::new(shape()));
        let err = |inner: Pat| Pat::Ctor(ctor("Err", None, 1), vec![inner]);
        let rows = vec![
            Pat::Ctor(ctor("Ok", None, 1), vec![Pat::Wild]),
            err(Pat::Ctor(ctor("Circle", Some("Shape"), 1), vec![Pat::Wild])),
            err(Pat::Ctor(
                ctor("Rect", Some("Shape"), 2),
                vec![Pat::Wild, Pat::Wild],
            )),
        ];
        assert_eq!(missing(&rows, &res), ["Err(Shape.Empty)"]);
    }

    #[test]
    fn literals_need_a_wildcard() {
        assert_eq!(missing(&[Pat::Partial], &Ty::Str), ["_"]);
    }

    #[test]
    fn untouched_columns_are_reported_as_wildcards() {
        let ty = Ty::Tuple(vec![Ty::Bool, Ty::Bool]);
        let rows = vec![tuple(vec![tf(true), Pat::Wild])];
        assert_eq!(missing(&rows, &ty), ["(false, _)"]);
    }

    #[test]
    fn wide_tuples_are_checked() {
        // 40 columns: no depth cutoff may declare this exhaustive.
        let n = 40;
        let ty = Ty::Tuple(vec![Ty::Bool; n]);
        let mut first = vec![Pat::Wild; n];
        first[0] = tf(true);
        assert_eq!(missing(&[tuple(first)], &ty).len(), 1);
    }

    #[test]
    fn many_one_column_arms_are_fast() {
        // Each arm fixes one column; this was exponential before rows of wildcards cut it short.
        let n = 30;
        let ty = Ty::Tuple(vec![Ty::Bool; n]);
        let mut rows = Vec::new();
        for i in 0..n {
            for b in [true, false] {
                let mut r = vec![Pat::Wild; n];
                r[i] = tf(b);
                rows.push(tuple(r));
            }
        }
        let start = std::time::Instant::now();
        assert!(missing(&rows, &ty).is_empty());
        assert!(start.elapsed().as_secs() < 2, "took {:?}", start.elapsed());
    }

    #[test]
    fn caps_and_reports_more() {
        let ty = Ty::Tuple(vec![Ty::Bool; 5]);
        let first = tuple(vec![tf(true); 5]);
        let m = missing_patterns(&[first], &ty, &Src, 3);
        assert_eq!(m.patterns.len(), 3);
        assert!(m.more);
    }

    #[test]
    fn tuples_of_unknown_types_are_complete() {
        let rows = vec![tuple(vec![Pat::Wild, Pat::Wild])];
        assert!(missing(&rows, &Ty::Unknown).is_empty());
    }

    #[test]
    fn unreachable_arms() {
        let circle = Pat::Ctor(ctor("Circle", Some("Shape"), 1), vec![Pat::Wild]);
        assert!(!is_useful(&[Pat::Wild], &circle, &shape(), &Src));
        assert!(!is_useful(
            std::slice::from_ref(&circle),
            &circle,
            &shape(),
            &Src
        ));
        assert!(is_useful(&[circle], &Pat::Wild, &shape(), &Src));
        assert!(!is_useful(&[Pat::Wild], &Pat::Partial, &Ty::Str, &Src));
        let one = Pat::Lit("1".into());
        assert!(!is_useful(std::slice::from_ref(&one), &one, &Ty::Int, &Src));
        assert!(is_useful(&[one], &Pat::Lit("2".into()), &Ty::Int, &Src));
    }

    #[test]
    fn many_arms_are_fast() {
        let n = 4000;
        let ty = Ty::Str;
        let start = std::time::Instant::now();
        let mut m = Matrix::default();
        for i in 0..n {
            let p = Pat::Lit(i.to_string());
            assert!(m.is_useful(&p, &ty, &Src));
            m.push(p);
        }
        assert!(start.elapsed().as_secs() < 1, "took {:?}", start.elapsed());
    }

    #[test]
    fn lenient_cases_cover_for_exhaustiveness_only() {
        let res = Ty::Result(Box::new(Ty::Int), Box::new(Ty::Unknown));
        let rows = vec![
            Pat::Ctor(ctor("Ok", None, 1), vec![Pat::Wild]),
            Pat::Ctor(ctor("Err", None, 1), vec![Pat::Lenient]),
        ];
        assert!(missing(&rows, &res).is_empty());
        let err_lenient = Pat::Ctor(ctor("Err", None, 1), vec![Pat::Lenient]);
        assert!(is_useful(&rows, &err_lenient, &res, &Src));
    }
}
