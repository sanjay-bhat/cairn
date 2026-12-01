//! Walking a syntax tree: the expressions directly inside an expression, and the names a
//! piece of code mentions.

use super::ast::*;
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

fn stmt_children<'a>(s: &'a Stmt, f: &mut dyn FnMut(&'a Expr)) {
    match &s.kind {
        StmtKind::Let { init, .. } => {
            if let Some(e) = init {
                f(e);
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

/// Buffer members that only read or change the buffer's numbers.
const BUFFER_METHODS: &[&str] = &["Fill", "ToList", "ToText", "Slice", "CopyFrom", "Free"];

fn is_name(e: &Expr, name: &str) -> bool {
    matches!(&e.kind, ExprKind::Name(id) if id.name == name)
}

/// Whether `e` could let the buffer called `name` outlive the block it's declared in:
/// any use of the name other than indexing it, reading its length, calling one of its
/// own methods, looping over it, comparing it or printing it. A mention inside a lambda
/// counts, since the lambda may run later.
pub fn escapes(name: &str, e: &Expr) -> bool {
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
            StrSegment::Text(_) => false,
        }),
        _ => rest(e),
    }
}

/// The `let`s directly in `b` that make a new buffer and never let it out of the block:
/// the compiler frees those when the block ends.
pub fn local_buffers(b: &Block) -> HashSet<String> {
    let mut found = HashSet::new();
    for s in &b.stmts {
        let StmtKind::Let {
            mutable: false,
            scoped: false,
            pat,
            init: Some(init),
            ..
        } = &s.kind
        else {
            continue;
        };
        let PatternKind::Name(id) = &pat.kind else {
            continue;
        };
        if !makes_buffer(init) {
            continue;
        }
        let mut out = false;
        block_children(b, &mut |c| out = out || escapes(&id.name, c));
        if !out {
            found.insert(id.name.clone());
        }
    }
    found
}

/// Whether `e` is written as something that makes a buffer of its own: `Bytes(n)`,
/// `Buffer<T>(n)`, `x.ToBytes()`, `x.ToBuffer()`, or a slice. (The type is checked where
/// this is used; a call to some other function may hand back a buffer it still holds.)
fn makes_buffer(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Call { callee, args } => match &callee.kind {
            ExprKind::Name(id) => id.name == "Bytes" && args.len() == 1,
            ExprKind::Generic { base, .. } => {
                matches!(&base.kind, ExprKind::Name(id) if id.name == "Buffer")
            }
            ExprKind::Field { name, .. } => {
                ["ToBytes", "ToBuffer", "Slice"].contains(&name.name.as_str())
            }
            _ => false,
        },
        ExprKind::Index { index, .. } => matches!(index.kind, ExprKind::Range { .. }),
        _ => false,
    }
}
