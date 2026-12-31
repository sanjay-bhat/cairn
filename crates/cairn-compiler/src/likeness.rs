//! Which of a package's types can be compared with `==`, and which can be keys, from what is
//! written alone. A type can lose either without a word of what it offers having changed: an
//! `opaque record` that now holds a function (decision 0148).

use crate::check::{std_ns, symbols::DefKind, ty::Ty};
use crate::syntax::ast::*;
use std::collections::BTreeMap;

/// How two values of a type can be told to be the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Likeness {
    Not,
    /// By `==`, and not as a key.
    Compared,
    Key,
}

/// What a declared type is, for this.
#[derive(Clone, Debug)]
pub enum Made {
    /// A record or an enum: what it holds, each name of the package's own in full.
    Of(Vec<Type>),
    /// A class, which is compared by which object it is, or what can't be compared at all.
    Is(Likeness),
}

/// Each type that the package declares, by its full name.
pub fn likenesses(made: &BTreeMap<String, Made>) -> BTreeMap<String, Likeness> {
    let mut out: BTreeMap<String, Likeness> = (made.iter())
        .map(|(name, m)| match m {
            Made::Of(_) => (name.clone(), Likeness::Key),
            Made::Is(it) => (name.clone(), *it),
        })
        .collect();
    // A type may hold itself, so each goes down from the best there is until none does.
    loop {
        let mut changed = false;
        for (name, m) in made {
            let Made::Of(all) = m else { continue };
            let is = least(all.iter().map(|t| written(t, &out)));
            changed |= out.insert(name.clone(), is) != Some(is);
        }
        if !changed {
            return out;
        }
    }
}

fn least(all: impl Iterator<Item = Likeness>) -> Likeness {
    all.min().unwrap_or(Likeness::Key)
}

fn written(t: &Type, known: &BTreeMap<String, Likeness>) -> Likeness {
    match &t.kind {
        TypeKind::Tuple(all) => least(all.iter().map(|t| written(t, known))),
        TypeKind::Optional(inner) => written(inner, known),
        TypeKind::Unknown => Likeness::Key,
        TypeKind::Named { path, args, .. } => {
            let name = path.to_string();
            let args = || least(args.iter().map(|t| written(t, known)));
            match name.as_str() {
                _ if known.contains_key(&name) => known[&name].min(args()),
                "Func" | "Task" | "Stream" | "Deque" | "JsValue" => Likeness::Not,
                "List" | "Map" | "Set" | "Buffer" => args().min(Likeness::Compared),
                _ => library(&name, 0).min(args()),
            }
        }
    }
}

/// A type that the package doesn't declare: the library's, or one of another package's, of
/// which nothing is known here.
fn library(name: &str, deep: usize) -> Likeness {
    let short = name.rsplit('.').next().unwrap_or(name);
    let Some(ns) = std_ns::declaring(short) else {
        return Likeness::Key;
    };
    if short == crate::check::symbols::SECRET {
        return Likeness::Not;
    }
    let types = &std_ns::analysis(ns).syms.types;
    let Some(def) = types.get(short).filter(|_| deep < 8) else {
        return Likeness::Key;
    };
    match def.kind {
        DefKind::Class => Likeness::Compared,
        DefKind::Interface => Likeness::Not,
        _ => {
            let cases = def.cases.iter().flat_map(|c| c.fields.iter().flatten());
            let cases = cases.map(|f| &f.ty);
            least((def.fields.iter().map(|f| &f.ty).chain(cases)).map(|t| of(t, deep + 1)))
        }
    }
}

fn of(t: &Ty, deep: usize) -> Likeness {
    let parts = || least(t.parts().into_iter().map(|p| of(p, deep)));
    match t {
        Ty::Void | Ty::Func(..) | Ty::Task(_) | Ty::Stream(_) | Ty::Deque(_) => Likeness::Not,
        Ty::Opaque(..) => Likeness::Not,
        Ty::List(_) | Ty::Map(..) | Ty::Set(_) | Ty::Buffer(_) => parts().min(Likeness::Compared),
        Ty::Named(name, _) if name == crate::check::symbols::JS_VALUE => Likeness::Not,
        Ty::Named(name, _) => library(name, deep).min(parts()),
        _ => parts(),
    }
}
