//! Walking a syntax tree: the expressions directly inside an expression, and the names a
//! piece of code mentions.

use super::ast::*;
use crate::diag::Span;
use std::collections::HashSet;

/// Calls `f` on each expression directly inside `e`, in source order. Declarations inside
/// blocks (a nested function or type) aren't entered.
pub fn children<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Expr)) {
    match &e.kind {
        ExprKind::Lit(Lit::Str(segments)) => {
            for s in segments {
                if let StrSegment::Expr { expr, .. } = s {
                    f(expr);
                }
            }
        }
        ExprKind::Lit(_)
        | ExprKind::Name(_)
        | ExprKind::This
        | ExprKind::Break
        | ExprKind::Continue
        | ExprKind::Error => {}
        ExprKind::Field { base, .. }
        | ExprKind::OptField { base, .. }
        | ExprKind::Generic { base, .. } => f(base),
        ExprKind::Call { callee, args } => {
            f(callee);
            for a in args {
                f(&a.value);
            }
        }
        ExprKind::Index { base, index } => {
            f(base);
            f(index);
        }
        ExprKind::Unary { expr, .. } | ExprKind::Try(expr) | ExprKind::Await(expr) => f(expr),
        ExprKind::Binary { lhs, rhs, .. } => {
            f(lhs);
            f(rhs);
        }
        ExprKind::Assign { target, value, .. } => {
            f(target);
            f(value);
        }
        ExprKind::IncDec { target, .. } => f(target),
        ExprKind::If {
            cond,
            then,
            otherwise,
        } => {
            f(cond);
            f(then);
            if let Some(o) = otherwise {
                f(o);
            }
        }
        ExprKind::Match { scrutinee, arms } => {
            f(scrutinee);
            for a in arms {
                if let Some(g) = &a.guard {
                    f(g);
                }
                f(&a.body);
            }
        }
        ExprKind::Block(b) => block_children(b, f),
        ExprKind::While { cond, body } => {
            f(cond);
            f(body);
        }
        ExprKind::For {
            init,
            cond,
            step,
            body,
        } => {
            if let Some(s) = init {
                stmt_children(s, f);
            }
            for e in [cond, step].into_iter().flatten() {
                f(e);
            }
            f(body);
        }
        ExprKind::Foreach { iter, body, .. } => {
            f(iter);
            f(body);
        }
        ExprKind::Return(value) => {
            if let Some(v) = value {
                f(v);
            }
        }
        ExprKind::Yield(value) => f(value),
        ExprKind::Lambda { params, body } => {
            for p in params {
                if let Some(d) = &p.default {
                    f(d);
                }
            }
            f(body);
        }
        ExprKind::List(items) | ExprKind::Tuple(items) => {
            for i in items {
                f(i);
            }
        }
        ExprKind::Map(entries) => {
            for (k, v) in entries {
                f(k);
                f(v);
            }
        }
        ExprKind::Range { start, end, .. } => {
            for e in [start, end].into_iter().flatten() {
                f(e);
            }
        }
        ExprKind::Is { expr, .. } => f(expr),
        ExprKind::With { base, fields } => {
            f(base);
            for (_, v) in fields {
                f(v);
            }
        }
    }
}

pub fn stmt_children<'a>(s: &'a Stmt, f: &mut dyn FnMut(&'a Expr)) {
    match &s.kind {
        StmtKind::Let {
            init, otherwise, ..
        } => {
            if let Some(e) = init {
                f(e);
            }
            // `let ... else { ... }`: what runs when the pattern doesn't match.
            if let Some(b) = otherwise {
                block_children(b, f);
            }
        }
        StmtKind::Expr { expr, .. } => f(expr),
        StmtKind::Item(_) => {}
    }
}

/// The expressions directly inside a block.
pub fn block_children<'a>(b: &'a Block, f: &mut dyn FnMut(&'a Expr)) {
    for s in &b.stmts {
        stmt_children(s, f);
    }
    if let Some(t) = &b.tail {
        f(t);
    }
}

/// Every name `e` mentions, at any depth, and `this` if it uses it. Names it declares
/// itself are included: this is "might refer to", for deciding what a lambda captures.
pub fn names(e: &Expr, out: &mut HashSet<String>) {
    match &e.kind {
        ExprKind::Name(id) => {
            out.insert(id.name.clone());
        }
        ExprKind::This => {
            out.insert("this".into());
        }
        _ => {}
    }
    children(e, &mut |c| names(c, out));
}

/// Every name mentioned inside a lambda somewhere in `e`.
pub fn lambda_names(e: &Expr, out: &mut HashSet<String>) {
    if let ExprKind::Lambda { body, .. } = &e.kind {
        names(body, out);
        return;
    }
    children(e, &mut |c| lambda_names(c, out));
}

/// Whether `e` awaits (`await`, `await foreach`) outside any lambda inside it: what makes a
/// lambda async (decision 0047). A lambda inside awaits for itself.
pub fn awaits(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Await(_) | ExprKind::Foreach { is_await: true, .. } => true,
        ExprKind::Lambda { .. } => false,
        _ => {
            let mut found = false;
            children(e, &mut |c| found = found || awaits(c));
            found
        }
    }
}

/// Buffer members that only read or change the buffer's numbers.
const BUFFER_METHODS: &[&str] = &["Fill", "ToList", "ToText", "Slice", "CopyFrom", "Free"];

fn is_name(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Name(id) if id.name == name)
}

/// The names in `e` whose buffer could outlive the block it's declared in: those used in any
/// way other than indexing one, reading its length, calling one of its own methods, looping
/// over it, comparing it or printing it. A mention inside a lambda counts, since the lambda
/// may run later. One walk answers for every name: asking for each in turn read the block
/// again for each, and a function of 45,000 variables took half a minute.
fn escaping(e: &Expr, out: &mut Escaping) {
    // A name used in a way that keeps its buffer in; anything else is looked into.
    fn unless_name(e: &Expr, out: &mut Escaping) {
        if !matches!(e.kind, ExprKind::Name(_)) {
            escaping(e, out);
        }
    }
    match &e.kind {
        ExprKind::Name(id) => {
            out.names.insert(id.name.clone());
        }
        ExprKind::Lambda { body, .. } => names(body, &mut out.names),
        // A function or type declared inside could hand the buffer out; not looked into.
        ExprKind::Block(b) if b.stmts.iter().any(|s| matches!(s.kind, StmtKind::Item(_))) => {
            out.all = true;
        }
        ExprKind::Index { base, index } => {
            unless_name(base, out);
            escaping(index, out);
        }
        ExprKind::Field { base, name: member }
            if ["Count", "IsEmpty"].contains(&member.name.as_str()) =>
        {
            unless_name(base, out)
        }
        ExprKind::Call { callee, args } => {
            match &callee.kind {
                ExprKind::Field { base, name: member }
                    if BUFFER_METHODS.contains(&member.name.as_str()) =>
                {
                    unless_name(base, out)
                }
                _ => escaping(callee, out),
            }
            for a in args {
                escaping(&a.value, out);
            }
        }
        ExprKind::Foreach { iter, body, .. } => {
            unless_name(iter, out);
            escaping(body, out);
        }
        ExprKind::Binary {
            op: BinOp::Eq | BinOp::Ne,
            lhs,
            rhs,
        } => {
            unless_name(lhs, out);
            unless_name(rhs, out);
        }
        ExprKind::Lit(Lit::Str(segments)) => {
            for s in segments {
                if let StrSegment::Expr { expr, .. } = s {
                    unless_name(expr, out);
                }
            }
        }
        _ => children(e, &mut |c| escaping(c, out)),
    }
}

#[derive(Default)]
struct Escaping {
    names: HashSet<String>,
    /// Something in it isn't looked into, so any name may escape.
    all: bool,
}

/// Whether the value of `e` is, or holds, the buffer called `name`: the name itself, or a
/// list, map or tuple, `Some`, `Ok` or `Err`, or an `if`, `match` or block whose value it
/// is. A call of any other function is taken to read the buffer and give something else.
pub fn carries(name: &str, e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Name(id) => id.name == name,
        ExprKind::List(items) | ExprKind::Tuple(items) => items.iter().any(|x| carries(name, x)),
        ExprKind::Map(pairs) => pairs
            .iter()
            .any(|(k, v)| carries(name, k) || carries(name, v)),
        ExprKind::Call { callee, args } => {
            matches!(&callee.kind, ExprKind::Name(id) if ["Some", "Ok", "Err"].contains(&id.name.as_str()))
                && args.iter().any(|a| carries(name, &a.value))
        }
        ExprKind::If {
            then, otherwise, ..
        } => carries(name, then) || otherwise.as_ref().is_some_and(|o| carries(name, o)),
        ExprKind::Match { arms, .. } => arms.iter().any(|a| carries(name, &a.body)),
        ExprKind::Block(b) => b.tail.as_ref().is_some_and(|t| carries(name, t)),
        _ => false,
    }
}

/// Where `e` hands the buffer called `name` to something that outlives its block (C0303,
/// decision 0023's open item, found again by research C): a `return` or `yield` of a value
/// that carries it, an assignment of one, or one added to a collection. A lambda is not
/// looked into: its `return` is its own.
pub fn hands_out(name: &str, e: &Expr) -> Option<Span> {
    match &e.kind {
        ExprKind::Return(Some(v)) | ExprKind::Yield(v) if carries(name, v) => Some(e.span),
        ExprKind::Assign { target, value, .. }
            if carries(name, value) && !is_name(target, name) =>
        {
            Some(e.span)
        }
        ExprKind::Call { callee, args }
            if matches!(&callee.kind, ExprKind::Field { name: m, .. }
                if ["Add", "AddFirst", "AddLast", "Insert", "InsertAt", "Set", "Push"].contains(&m.name.as_str()))
                && args.iter().any(|a| carries(name, &a.value)) =>
        {
            Some(e.span)
        }
        ExprKind::Lambda { .. } => None,
        _ => {
            let mut found = None;
            children(e, &mut |c| {
                if found.is_none() {
                    found = hands_out(name, c);
                }
            });
            found
        }
    }
}

/// The `let`s directly in `b` whose name never lets its value out of the block, by where
/// each name is written (two `let`s can share a name). Whether such a `let` makes a new
/// buffer, and so can be freed when the block ends, is for the caller to say: that takes
/// types.
pub fn local_lets(b: &Block) -> HashSet<(u32, u32)> {
    let mut found = HashSet::new();
    let mut out = Escaping::default();
    block_children(b, &mut |c| escaping(c, &mut out));
    if out.all {
        return found;
    }
    for s in &b.stmts {
        let StmtKind::Let {
            mutable: false,
            scoped: false,
            pat,
            init: Some(_),
            ..
        } = &s.kind
        else {
            continue;
        };
        let PatternKind::Name(id) = &pat.kind else {
            continue;
        };
        if !out.names.contains(&id.name) {
            found.insert((id.span.start, id.span.end));
        }
    }
    found
}

/// What `e` works out before anything else, in order: the parts that always run.
pub fn operands(e: &Expr) -> Vec<&Expr> {
    match &e.kind {
        ExprKind::Lit(Lit::Str(segments)) => segments
            .iter()
            .filter_map(|s| match s {
                StrSegment::Expr { expr, .. } => Some(&**expr),
                StrSegment::Text(_) | StrSegment::Half(_) => None,
            })
            .collect(),
        ExprKind::Field { base, .. }
        | ExprKind::OptField { base, .. }
        | ExprKind::Generic { base, .. } => vec![base],
        ExprKind::Call { callee, args } => {
            let mut out = Vec::new();
            // A method's receiver comes first; a function's name isn't worked out.
            let mut callee = &**callee;
            if let ExprKind::Generic { base, .. } = &callee.kind {
                callee = base;
            }
            match &callee.kind {
                ExprKind::Field { base, .. } | ExprKind::OptField { base, .. } => out.push(&**base),
                // A function's own name isn't worked out. Anything else that is called
                // is: `todo()(1)`, `pick()(x)`.
                ExprKind::Name(_) => {}
                _ => out.push(callee),
            }
            out.extend(args.iter().map(|a| &a.value));
            out
        }
        ExprKind::Index { base, index } => vec![base, index],
        ExprKind::Unary { expr, .. } | ExprKind::Try(expr) | ExprKind::Await(expr) => vec![expr],
        // The right of `&&`, `||` and `??` runs only sometimes.
        ExprKind::Binary {
            op: BinOp::And | BinOp::Or | BinOp::Coalesce,
            lhs,
            ..
        } => vec![lhs],
        ExprKind::Binary { lhs, rhs, .. } => vec![lhs, rhs],
        // What is assigned to is worked out first, then the value.
        ExprKind::Assign { target, value, .. } => match &target.kind {
            ExprKind::Name(_) => vec![value],
            ExprKind::Index { base, index } => vec![base, index, value],
            ExprKind::Field { base, .. } => vec![base, value],
            // `(a, b) = (b, a)`: the names are only written to.
            ExprKind::Tuple(_) => vec![value],
            _ => Vec::new(),
        },
        // `xs[i]++`: the same order, with nothing on the right.
        ExprKind::IncDec { target, .. } => match &target.kind {
            ExprKind::Index { base, index } => vec![base, index],
            ExprKind::Field { base, .. } => vec![base],
            _ => Vec::new(),
        },
        ExprKind::If { cond, .. } | ExprKind::While { cond, .. } => vec![cond],
        ExprKind::Match { scrutinee, .. } => vec![scrutinee],
        ExprKind::Foreach { iter, .. } => vec![iter],
        ExprKind::Return(Some(value)) | ExprKind::Yield(value) => vec![value],
        ExprKind::List(items) | ExprKind::Tuple(items) => items.iter().collect(),
        ExprKind::Map(pairs) => pairs.iter().flat_map(|(k, v)| [k, v]).collect(),
        ExprKind::Range { start, end, .. } => {
            start.iter().chain(end.iter()).map(|e| &**e).collect()
        }
        ExprKind::Is { expr, .. } => vec![expr],
        ExprKind::With { base, fields } => std::iter::once(&**base)
            .chain(fields.iter().map(|(_, v)| v))
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How it was asked before: of one name at a time. Kept as what `escaping` must say.
    fn escapes(name: &str, e: &Expr) -> bool {
        let rest = |e: &Expr| {
            let mut found = false;
            children(e, &mut |c| found = found || escapes(name, c));
            found
        };
        match &e.kind {
            ExprKind::Name(id) => id.name == name,
            ExprKind::Lambda { body, .. } => {
                let mut mentioned = HashSet::new();
                names(body, &mut mentioned);
                mentioned.contains(name)
            }
            // A function or type declared inside could hand the buffer out; not looked into.
            ExprKind::Block(b) if b.stmts.iter().any(|s| matches!(s.kind, StmtKind::Item(_))) => {
                true
            }
            ExprKind::Index { base, index } if is_name(base, name) => escapes(name, index),
            ExprKind::Field { base, name: member } if is_name(base, name) => {
                !["Count", "IsEmpty"].contains(&member.name.as_str())
            }
            ExprKind::Call { callee, args } => match &callee.kind {
                ExprKind::Field { base, name: member }
                    if is_name(base, name) && BUFFER_METHODS.contains(&member.name.as_str()) =>
                {
                    args.iter().any(|a| escapes(name, &a.value))
                }
                _ => rest(e),
            },
            ExprKind::Foreach { iter, body, .. } if is_name(iter, name) => escapes(name, body),
            ExprKind::Binary {
                op: BinOp::Eq | BinOp::Ne,
                lhs,
                rhs,
            } => {
                (!is_name(lhs, name) && escapes(name, lhs))
                    || (!is_name(rhs, name) && escapes(name, rhs))
            }
            ExprKind::Lit(Lit::Str(segments)) => segments.iter().any(|s| match s {
                StrSegment::Expr { expr, .. } => !is_name(expr, name) && escapes(name, expr),
                StrSegment::Text(_) | StrSegment::Half(_) => false,
            }),
            _ => rest(e),
        }
    }

    fn blocks<'a>(e: &'a Expr, f: &mut dyn FnMut(&'a Block)) {
        if let ExprKind::Block(b) = &e.kind {
            f(b);
        }
        children(e, &mut |c| blocks(c, f));
    }

    /// One walk says of every name in every block of the corpus what a walk for each said.
    #[test]
    fn one_walk_finds_what_a_walk_for_each_name_did() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/corpus/run");
        let mut asked = 0;
        for f in std::fs::read_dir(dir).unwrap() {
            let path = f.unwrap().path();
            if path.extension().is_none_or(|x| x != "crn") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            let file = crate::syntax::parser::parse_file(&src).0;
            let mut one = |b: &Block| {
                let mut mentioned = HashSet::new();
                block_children(b, &mut |c| names(c, &mut mentioned));
                let mut out = Escaping::default();
                block_children(b, &mut |c| escaping(c, &mut out));
                for n in &mentioned {
                    let mut each = false;
                    block_children(b, &mut |c| each = each || escapes(n, c));
                    assert_eq!(out.all || out.names.contains(n), each, "`{n}` in {path:?}");
                    asked += 1;
                }
            };
            for d in &file.decls {
                match d {
                    TopDecl::Stmt(s) => stmt_children(s, &mut |e| blocks(e, &mut one)),
                    TopDecl::Item(i) => {
                        if let ItemKind::Function(f) = &i.kind {
                            if let Some(FnBody::Block(b)) = &f.body {
                                one(b);
                                block_children(b, &mut |e| blocks(e, &mut one));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        assert!(asked > 1000, "only {asked} names were asked about");
    }
}
