//! Exhaustiveness: does a `match` handle every value of its type, and if not, which are missing?
//!
//! This is the "usefulness" algorithm (Maranget, *Warnings for pattern matching*, 2007),
//! simplified to what Cairn has: enum cases, `Option`, `Result`, `bool`, tuples and records.
//! Numbers and strings have infinitely many values, so only a wildcard or binding covers them.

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
    /// Matches some values of a type with infinitely many (a literal), or of a type the
    /// checker can't enumerate. Never covers anything on its own.
    Partial,
}

/// Lists the constructors of a type and their field types, or `None` if they can't be listed.
pub trait Ctors {
    fn ctors(&self, ty: &Ty) -> Option<Vec<(Ctor, Vec<Ty>)>>;
}

/// The patterns missing from `rows` (one pattern per arm) for a value of type `ty`.
/// Returns them in the order they'd be added, at most `limit`.
pub fn missing_patterns(rows: &[Pat], ty: &Ty, src: &dyn Ctors, limit: usize) -> Vec<Pat> {
    let mut matrix: Vec<Vec<Pat>> = rows.iter().map(|p| vec![p.clone()]).collect();
    let mut out = Vec::new();
    while out.len() < limit {
        match witness(&matrix, std::slice::from_ref(ty), src, 0) {
            Some(mut w) => {
                let p = w.remove(0);
                matrix.push(vec![p.clone()]);
                out.push(p);
            }
            None => break,
        }
    }
    out
}

const MAX_DEPTH: usize = 32;

/// A vector of values (one per column) that no row matches, if there is one.
fn witness(rows: &[Vec<Pat>], tys: &[Ty], src: &dyn Ctors, depth: usize) -> Option<Vec<Pat>> {
    if tys.is_empty() {
        return if rows.is_empty() {
            Some(Vec::new())
        } else {
            None
        };
    }
    if depth > MAX_DEPTH {
        return None;
    }
    let ty = &tys[0];
    let rest = &tys[1..];
    let all = src.ctors(ty);
    if let Some(all) = &all {
        let used = |name: &str| {
            rows.iter()
                .any(|r| matches!(&r[0], Pat::Ctor(c, _) if c.name == name))
        };
        if !all.is_empty() && all.iter().all(|(c, _)| used(&c.name)) {
            for (c, field_tys) in all {
                let specialized = specialize(rows, c);
                let mut tys2 = field_tys.clone();
                tys2.extend_from_slice(rest);
                if let Some(w) = witness(&specialized, &tys2, src, depth + 1) {
                    let (args, tail) = w.split_at(c.arity);
                    let mut out = vec![Pat::Ctor(c.clone(), args.to_vec())];
                    out.extend_from_slice(tail);
                    return Some(out);
                }
            }
            return None;
        }
    }
    let defaults: Vec<Vec<Pat>> = rows
        .iter()
        .filter(|r| r[0] == Pat::Wild)
        .map(|r| r[1..].to_vec())
        .collect();
    let w = witness(&defaults, rest, src, depth + 1)?;
    let head = match &all {
        Some(all) => {
            let unused = all.iter().find(|(c, _)| {
                !rows
                    .iter()
                    .any(|r| matches!(&r[0], Pat::Ctor(x, _) if x.name == c.name))
            });
            match unused {
                Some((c, _)) => Pat::Ctor(c.clone(), vec![Pat::Wild; c.arity]),
                None => Pat::Wild,
            }
        }
        None => Pat::Wild,
    };
    let mut out = vec![head];
    out.extend(w);
    Some(out)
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
        Pat::Wild | Pat::Partial => "_".into(),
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
                _ => None,
            }
        }
    }

    fn shape() -> Ty {
        Ty::Named("Shape".into(), vec![])
    }

    #[test]
    fn finds_missing_cases() {
        let rows = vec![Pat::Ctor(ctor("Circle", Some("Shape"), 1), vec![Pat::Wild])];
        let missing: Vec<String> = missing_patterns(&rows, &shape(), &Src, 10)
            .iter()
            .map(|p| render(p, true))
            .collect();
        assert_eq!(missing, ["Rect(_, _)", "Empty"]);
    }

    #[test]
    fn wildcard_covers_everything() {
        let rows = vec![Pat::Wild];
        assert!(missing_patterns(&rows, &shape(), &Src, 10).is_empty());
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
        let missing: Vec<String> = missing_patterns(&rows, &res, &Src, 10)
            .iter()
            .map(|p| render(p, true))
            .collect();
        assert_eq!(missing, ["Err(Shape.Empty)"]);
    }

    #[test]
    fn literals_need_a_wildcard() {
        let rows = vec![Pat::Partial];
        let missing = missing_patterns(&rows, &Ty::Str, &Src, 10);
        assert_eq!(missing, [Pat::Wild]);
    }
}
