//! Works out a project's constants (decision 0039).
//!
//! A top-level `let` in a file that isn't the entry file is a constant: a literal, or
//! operators and number conversions (`long(Max)`) on literals and other constants. No file's code runs before the entry file's,
//! so the compiler works each one out and writes its value where it is used.
//!
//! This is one step for the whole project, made after every file is checked. It reads the
//! type the checker gave each part of each value, so a literal is the number its place
//! made it (`2` beside a `long` is a `long`). It gives the same answer the program would
//! have got by running: overflow and division by zero, which panic when run, are errors
//! here (C0244), and a constant that needs its own value is an error that names the
//! circle (C0243).
//!
//! What a constant may be made of is the checker's to say (`Checker::not_constant`,
//! C0241). Whatever else is found here is left without a value, and nothing more is said:
//! its file has an error already.

use super::symbols::Symbols;
use super::ty::Ty;
use crate::diag::{Diagnostic, Span};
use crate::project::{constant_name, short, Names};
use crate::syntax::ast::*;
use std::collections::HashMap;

/// What a constant is worth.
/// The longest text a constant may hold, in bytes (decision 0068).
pub const MAX_TEXT: usize = 65_536;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i32),
    Long(i64),
    Byte(u8),
    Float(f32),
    Double(f64),
    Bool(bool),
    Str(String),
}

impl Value {
    fn ty(&self) -> Ty {
        match self {
            Value::Int(_) => Ty::Int,
            Value::Long(_) => Ty::Long,
            Value::Byte(_) => Ty::Byte,
            Value::Float(_) => Ty::Float,
            Value::Double(_) => Ty::Double,
            Value::Bool(_) => Ty::Bool,
            Value::Str(_) => Ty::Str,
        }
    }

    /// As the program would print it. A `float` or a `double` is printed by the host, so
    /// it has no text here.
    fn text(&self) -> Option<String> {
        match self {
            Value::Int(n) => Some(n.to_string()),
            Value::Long(n) => Some(n.to_string()),
            Value::Byte(n) => Some(n.to_string()),
            Value::Bool(b) => Some(b.to_string()),
            Value::Str(s) => Some(s.clone()),
            Value::Float(_) | Value::Double(_) => None,
        }
    }
}

/// Every constant of a project, worked out.
#[derive(Default)]
pub struct Consts {
    /// By full name. A constant with an error in it, or made from one, isn't here.
    pub values: HashMap<String, Value>,
    /// C0243 and C0244, each at its place in the file that declares the constant.
    pub diags: Vec<Diagnostic>,
}

/// One constant as written.
struct Const<'a> {
    /// Its full name.
    name: &'a str,
    at: Span,
    value: &'a Expr,
    ty: &'a Ty,
}

/// Why a value wasn't worked out.
enum Stop {
    /// Its file says why already, or it is made from a constant that has no value.
    Quiet,
    Error(Box<Diagnostic>),
}

type R = Result<Value, Stop>;

/// Circles are named in full up to this many constants in all of one tangle.
const NAMED: usize = 64;

/// Works out every constant in `decls`, the project's declarations under their full names.
/// `ty_at` is the type the checker gave the expression at a span, in whichever file.
pub fn evaluate(
    decls: &File,
    names: &Names,
    syms: &Symbols,
    ty_at: &(dyn Fn(Span) -> Ty + Sync),
) -> Consts {
    // A value nests as deep as the parser lets anything nest.
    crate::with_big_stack(|| evaluate_all(decls, names, syms, ty_at))
}

fn evaluate_all(
    decls: &File,
    names: &Names,
    syms: &Symbols,
    ty_at: &(dyn Fn(Span) -> Ty + Sync),
) -> Consts {
    let mut list: Vec<Const> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for decl in &decls.decls {
        let TopDecl::Stmt(stmt) = decl else { continue };
        let Some((id, _)) = constant_name(stmt) else {
            continue;
        };
        let StmtKind::Let {
            init: Some(value), ..
        } = &stmt.kind
        else {
            continue;
        };
        // Of two with one name, the first is the constant.
        let Some(sig) = syms.consts.get(&id.name).filter(|c| c.span == id.span) else {
            continue;
        };
        index.insert(id.name.as_str(), list.len());
        list.push(Const {
            name: &id.name,
            at: id.span,
            value,
            ty: &sig.ty,
        });
    }
    let needs: Vec<Vec<usize>> = list
        .iter()
        .map(|c| {
            let mut out = Vec::new();
            mentions(c.value, names, &index, &mut out);
            out.sort_unstable();
            out.dedup();
            out
        })
        .collect();

    let mut out = Consts::default();
    let mut values: Vec<Option<Value>> = vec![None; list.len()];
    // Each tangle comes after everything it needs, so one pass works them all out.
    for tangle in tangles(&needs) {
        let circular = tangle.len() > 1 || needs[tangle[0]].contains(&tangle[0]);
        if circular {
            for &i in &tangle {
                out.diags.push(circle(&list, &needs, &tangle, i));
            }
            continue;
        }
        let i = tangle[0];
        let c = &list[i];
        let work = Work {
            names,
            index: &index,
            values: &values,
            ty_at,
            name: short(c.name),
        };
        match work.eval(c.value) {
            // A value of another type than the constant's: a mismatch its file reports.
            Ok(v) if v.ty() == *c.ty => {
                out.values.insert(c.name.to_string(), v.clone());
                values[i] = Some(v);
            }
            Ok(_) | Err(Stop::Quiet) => {}
            Err(Stop::Error(d)) => out.diags.push(*d),
        }
    }
    out.diags.sort_by_key(|d| d.span.start);
    out
}

/// `long(x)`: a conversion between number types, and what it converts. (None of the five
/// names can be declared, so a call of one is always this.)
pub(crate) fn conversion(e: &Expr) -> Option<(Ty, &Expr)> {
    let ExprKind::Call { callee, args } = &e.kind else {
        return None;
    };
    let ExprKind::Name(id) = &callee.kind else {
        return None;
    };
    let to = match id.name.as_str() {
        "byte" => Ty::Byte,
        "int" => Ty::Int,
        "long" => Ty::Long,
        "float" => Ty::Float,
        "double" => Ty::Double,
        _ => return None,
    };
    match args.as_slice() {
        [arg] if arg.name.is_none() => Some((to, &arg.value)),
        _ => None,
    }
}

/// `e` as a dotted name, if it is a chain of names: `Acme.Limits.Max`.
fn dotted(e: &Expr) -> Option<String> {
    let mut parts = Vec::new();
    let mut at = e;
    loop {
        match &at.kind {
            ExprKind::Field { base, name } => {
                parts.push(name.name.as_str());
                at = base;
            }
            ExprKind::Name(id) => {
                parts.push(id.name.as_str());
                break;
            }
            _ => return None,
        }
    }
    parts.reverse();
    Some(parts.join("."))
}

/// The constant an expression names, if it names one: by the name its file calls it, or
/// in full.
fn named(e: &Expr, names: &Names, index: &HashMap<&str, usize>) -> Option<usize> {
    match &e.kind {
        ExprKind::Name(id) => index.get(names.full(&id.name, id.span)).copied(),
        ExprKind::Field { .. } => index.get(dotted(e)?.as_str()).copied(),
        _ => None,
    }
}

/// The constants a value is made from.
fn mentions(e: &Expr, names: &Names, index: &HashMap<&str, usize>, out: &mut Vec<usize>) {
    if let Some(i) = named(e, names, index) {
        out.push(i);
        return;
    }
    if let Some((_, converted)) = conversion(e) {
        return mentions(converted, names, index, out);
    }
    match &e.kind {
        ExprKind::Unary { expr, .. } => mentions(expr, names, index, out),
        ExprKind::Binary { lhs, rhs, .. } => {
            mentions(lhs, names, index, out);
            mentions(rhs, names, index, out);
        }
        ExprKind::Lit(Lit::Str(segments)) => {
            for s in segments {
                if let StrSegment::Expr { expr, .. } = s {
                    mentions(expr, names, index, out);
                }
            }
        }
        // Anything else isn't a constant's value (C0241), so it leads nowhere.
        _ => {}
    }
}

/// The constants in groups, each group after every group it needs: one constant alone, or
/// several that need each other (Tarjan's strongly connected components, with a stack of
/// its own in place of recursion: a chain of constants can be as long as a file).
fn tangles(needs: &[Vec<usize>]) -> Vec<Vec<usize>> {
    const NEW: usize = usize::MAX;
    let n = needs.len();
    let mut found = vec![NEW; n];
    let mut low = vec![0usize; n];
    let mut open = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut count = 0;
    for start in 0..n {
        if found[start] != NEW {
            continue;
        }
        // (constant, which of its needs comes next)
        let mut path: Vec<(usize, usize)> = vec![(start, 0)];
        found[start] = count;
        low[start] = count;
        count += 1;
        stack.push(start);
        open[start] = true;
        while let Some(&(at, next)) = path.last() {
            if let Some(&dep) = needs[at].get(next) {
                path.last_mut().expect("just read").1 += 1;
                if found[dep] == NEW {
                    found[dep] = count;
                    low[dep] = count;
                    count += 1;
                    stack.push(dep);
                    open[dep] = true;
                    path.push((dep, 0));
                } else if open[dep] {
                    low[at] = low[at].min(found[dep]);
                }
                continue;
            }
            path.pop();
            if let Some(&(parent, _)) = path.last() {
                low[parent] = low[parent].min(low[at]);
            }
            if low[at] == found[at] {
                let mut group = Vec::new();
                while let Some(i) = stack.pop() {
                    open[i] = false;
                    group.push(i);
                    if i == at {
                        break;
                    }
                }
                group.sort_unstable();
                out.push(group);
            }
        }
    }
    out
}

/// C0243 for the constant `i`, which needs its own value. Names the way round.
fn circle(list: &[Const], needs: &[Vec<usize>], tangle: &[usize], i: usize) -> Diagnostic {
    let name = |i: usize| short(list[i].name);
    let d = Diagnostic::error(
        "C0243",
        format!("the constant `{}` depends on itself", name(i)),
        list[i].at,
    )
    .with_label("needs its own value to be worked out");
    if tangle.len() > NAMED {
        return d.with_note(format!(
            "it is one of {} constants that need each other",
            tangle.len()
        ));
    }
    // The shortest way from `i` back to `i`, by the constants each one needs.
    let mut from: HashMap<usize, usize> = HashMap::new();
    let mut queue = std::collections::VecDeque::from([i]);
    let mut last = None;
    'search: while let Some(at) = queue.pop_front() {
        for &dep in &needs[at] {
            if dep == i {
                last = Some(at);
                break 'search;
            }
            if tangle.contains(&dep) && !from.contains_key(&dep) {
                from.insert(dep, at);
                queue.push_back(dep);
            }
        }
    }
    let Some(mut at) = last else { return d };
    let mut round = vec![i];
    while at != i {
        round.push(at);
        at = from[&at];
    }
    round.push(i);
    round.reverse();
    let steps: Vec<String> = round
        .windows(2)
        .map(|w| format!("`{}` needs `{}`", name(w[0]), name(w[1])))
        .collect();
    d.with_note(steps.join(", "))
}

struct Work<'a> {
    names: &'a Names,
    index: &'a HashMap<&'a str, usize>,
    /// The constants worked out so far: everything this one needs, if it has a value.
    values: &'a [Option<Value>],
    ty_at: &'a (dyn Fn(Span) -> Ty + Sync),
    /// The constant being worked out, as its file calls it.
    name: &'a str,
}

impl Work<'_> {
    fn eval(&self, e: &Expr) -> R {
        if let Some(i) = named(e, self.names, self.index) {
            return self.values[i].clone().ok_or(Stop::Quiet);
        }
        if let Some((to, converted)) = conversion(e) {
            let v = self.eval(converted)?;
            return self.convert(v, &to, e.span);
        }
        match &e.kind {
            ExprKind::Lit(lit) => self.lit(lit, e.span, false),
            ExprKind::Field { base, name } => match (&base.kind, name.name.as_str()) {
                (ExprKind::Name(m), "PI") if m.name == "Math" => {
                    Ok(Value::Double(std::f64::consts::PI))
                }
                (ExprKind::Name(m), "E") if m.name == "Math" => {
                    Ok(Value::Double(std::f64::consts::E))
                }
                _ => Err(Stop::Quiet),
            },
            ExprKind::Unary {
                op: UnOp::Not,
                expr,
            } => match self.eval(expr)? {
                Value::Bool(b) => Ok(Value::Bool(!b)),
                _ => Err(Stop::Quiet),
            },
            ExprKind::Unary {
                op: UnOp::Neg,
                expr,
            } => {
                // `-2147483648` is a literal, not a negation that overflows.
                if let ExprKind::Lit(lit @ (Lit::Int { .. } | Lit::Float { .. })) = &expr.kind {
                    return self.lit(lit, e.span, true);
                }
                // As the program does it: nothing, less the value.
                match self.eval(expr)? {
                    Value::Int(n) => self.whole(BinOp::Sub, 0, n.into(), &Ty::Int, e.span),
                    Value::Long(n) => self.whole(BinOp::Sub, 0, n.into(), &Ty::Long, e.span),
                    Value::Byte(n) => self.whole(BinOp::Sub, 0, n.into(), &Ty::Byte, e.span),
                    Value::Float(x) => Ok(Value::Float(-x)),
                    Value::Double(x) => Ok(Value::Double(-x)),
                    _ => Err(Stop::Quiet),
                }
            }
            ExprKind::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs, e.span),
            _ => Err(Stop::Quiet),
        }
    }

    /// A literal, as the type the checker gave it. A number out of its type's range was
    /// reported there.
    fn lit(&self, lit: &Lit, span: Span, negated: bool) -> R {
        match lit {
            Lit::Int { text, .. } => {
                let v = crate::codegen::parse_int(text).ok_or(Stop::Quiet)?;
                let v = if negated { -v } else { v };
                match (self.ty_at)(span) {
                    Ty::Int => i32::try_from(v).map(Value::Int).map_err(|_| Stop::Quiet),
                    Ty::Long => i64::try_from(v).map(Value::Long).map_err(|_| Stop::Quiet),
                    Ty::Byte => u8::try_from(v).map(Value::Byte).map_err(|_| Stop::Quiet),
                    Ty::Float => Ok(Value::Float(v as f32)),
                    Ty::Double => Ok(Value::Double(v as f64)),
                    _ => Err(Stop::Quiet),
                }
            }
            Lit::Float { text, .. } => {
                let text = if negated {
                    format!("-{text}")
                } else {
                    text.clone()
                };
                match (self.ty_at)(span) {
                    Ty::Float => text.parse().map(Value::Float).map_err(|_| Stop::Quiet),
                    Ty::Double => text.parse().map(Value::Double).map_err(|_| Stop::Quiet),
                    _ => Err(Stop::Quiet),
                }
            }
            Lit::Bool(b) => Ok(Value::Bool(*b)),
            Lit::Str(segments) => {
                let mut out = String::new();
                for s in segments {
                    match s {
                        StrSegment::Text(t) => out.push_str(t),
                        // `not_constant` has said why.
                        StrSegment::Half(_) => return Err(Stop::Quiet),
                        StrSegment::Expr {
                            format: Some(_), ..
                        } => return Err(Stop::Quiet),
                        StrSegment::Expr { expr, .. } => {
                            out.push_str(&self.eval(expr)?.text().ok_or(Stop::Quiet)?)
                        }
                    }
                    if out.len() > MAX_TEXT {
                        return Err(self.too_long(span));
                    }
                }
                Ok(Value::Str(out))
            }
            Lit::Unit => Err(Stop::Quiet),
        }
    }

    /// C0244 for a string constant past `MAX_TEXT`: what the compiler works out is bounded,
    /// since it runs on every edit in an editor, an agent's tools and the playground
    /// (decision 0068). Thirty lines that each double a string once took 24 GB.
    fn too_long(&self, span: Span) -> Stop {
        Stop::Error(Box::new(
            Diagnostic::error(
                "C0244",
                format!(
                    "the constant `{}` would be longer than {MAX_TEXT} bytes of text",
                    self.name
                ),
                span,
            )
            .with_label("too long for a constant")
            .with_note("a constant is worked out by the compiler, which holds it whole; text this long belongs in a file the program reads, or is made when it runs"),
        ))
    }

    fn binary(&self, op: BinOp, lhs: &Expr, rhs: &Expr, span: Span) -> R {
        // The right side of `&&` and `||` isn't worked out when the left settles it, as
        // it isn't run: `Rate != 0 && Total / Rate > 2`.
        if let BinOp::And | BinOp::Or = op {
            let Value::Bool(l) = self.eval(lhs)? else {
                return Err(Stop::Quiet);
            };
            if l == (op == BinOp::Or) {
                return Ok(Value::Bool(l));
            }
            return match self.eval(rhs)? {
                Value::Bool(r) => Ok(Value::Bool(r)),
                _ => Err(Stop::Quiet),
            };
        }
        let (l, r) = (self.eval(lhs)?, self.eval(rhs)?);
        use std::cmp::Ordering;
        use Value::*;
        // How the two compare. `None` for a `NaN`, which is neither more, less nor equal.
        let order = |l: &Value, r: &Value| -> Result<Option<Ordering>, Stop> {
            Ok(match (l, r) {
                (Int(a), Int(b)) => Some(a.cmp(b)),
                (Long(a), Long(b)) => Some(a.cmp(b)),
                (Byte(a), Byte(b)) => Some(a.cmp(b)),
                (Bool(a), Bool(b)) => Some(a.cmp(b)),
                (Float(a), Float(b)) => a.partial_cmp(b),
                (Double(a), Double(b)) => a.partial_cmp(b),
                // As the host orders strings: by UTF-16 code units.
                (Str(a), Str(b)) => Some(a.encode_utf16().cmp(b.encode_utf16())),
                _ => return Err(Stop::Quiet),
            })
        };
        match op {
            BinOp::Eq => Ok(Bool(order(&l, &r)? == Some(Ordering::Equal))),
            BinOp::Ne => Ok(Bool(order(&l, &r)? != Some(Ordering::Equal))),
            BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => {
                if let (Bool(_), Bool(_)) = (&l, &r) {
                    return Err(Stop::Quiet);
                }
                let found = order(&l, &r)?;
                Ok(Bool(match op {
                    BinOp::Lt => found == Some(Ordering::Less),
                    BinOp::Gt => found == Some(Ordering::Greater),
                    BinOp::Le => matches!(found, Some(Ordering::Less | Ordering::Equal)),
                    _ => matches!(found, Some(Ordering::Greater | Ordering::Equal)),
                }))
            }
            // Two strings join (anything else joined is C0290, decision 0067).
            BinOp::Add if matches!(l, Str(_)) || matches!(r, Str(_)) => {
                let (l, r) = (l.text().ok_or(Stop::Quiet)?, r.text().ok_or(Stop::Quiet)?);
                if l.len() + r.len() > MAX_TEXT {
                    return Err(self.too_long(span));
                }
                Ok(Str(l + &r))
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => match (l, r) {
                (Int(a), Int(b)) => self.whole(op, a.into(), b.into(), &Ty::Int, span),
                (Long(a), Long(b)) => self.whole(op, a.into(), b.into(), &Ty::Long, span),
                (Byte(a), Byte(b)) => self.whole(op, a.into(), b.into(), &Ty::Byte, span),
                (Float(a), Float(b)) => Ok(Float(match op {
                    BinOp::Add => a + b,
                    BinOp::Sub => a - b,
                    BinOp::Mul => a * b,
                    BinOp::Div => a / b,
                    // As the program does it: the remainder of the two as `double`s.
                    _ => (f64::from(a) % f64::from(b)) as f32,
                })),
                (Double(a), Double(b)) => Ok(Double(match op {
                    BinOp::Add => a + b,
                    BinOp::Sub => a - b,
                    BinOp::Mul => a * b,
                    BinOp::Div => a / b,
                    _ => a % b,
                })),
                _ => Err(Stop::Quiet),
            },
            BinOp::And | BinOp::Or | BinOp::Coalesce => Err(Stop::Quiet),
        }
    }

    /// `long(x)` and the other four, as the program does them. Between whole numbers the
    /// value has to fit; a fraction is cut off towards zero, and then has to fit.
    fn convert(&self, v: Value, to: &Ty, span: Span) -> R {
        use Value::*;
        let fraction = |x: f64| -> R {
            if x.is_finite() {
                // (Past what 128 bits hold this stops at their ends, which fit nothing.)
                return self.fits(x.trunc() as i128, to, span);
            }
            Err(Stop::Error(Box::new(
                Diagnostic::error(
                    "C0244",
                    format!("the constant `{}` doesn't fit in `{to}`", self.name),
                    span,
                )
                .with_label(if x.is_nan() {
                    "this isn't a number"
                } else {
                    "this is infinite"
                })
                .with_note("when run, this would stop the program; a constant is worked out by the compiler, so it is an error now"),
            )))
        };
        match (to, v) {
            (Ty::Float, Int(n)) => Ok(Float(n as f32)),
            (Ty::Float, Long(n)) => Ok(Float(n as f32)),
            (Ty::Float, Byte(n)) => Ok(Float(n.into())),
            (Ty::Float, Float(x)) => Ok(Float(x)),
            (Ty::Float, Double(x)) => Ok(Float(x as f32)),
            (Ty::Double, Int(n)) => Ok(Double(n.into())),
            (Ty::Double, Long(n)) => Ok(Double(n as f64)),
            (Ty::Double, Byte(n)) => Ok(Double(n.into())),
            (Ty::Double, Float(x)) => Ok(Double(x.into())),
            (Ty::Double, Double(x)) => Ok(Double(x)),
            (Ty::Int | Ty::Long | Ty::Byte, Int(n)) => self.fits(n.into(), to, span),
            (Ty::Int | Ty::Long | Ty::Byte, Long(n)) => self.fits(n.into(), to, span),
            (Ty::Int | Ty::Long | Ty::Byte, Byte(n)) => self.fits(n.into(), to, span),
            (Ty::Int | Ty::Long | Ty::Byte, Float(x)) => fraction(x.into()),
            (Ty::Int | Ty::Long | Ty::Byte, Double(x)) => fraction(x),
            _ => Err(Stop::Quiet),
        }
    }

    /// The whole number `v` as a value of type `t`, if `t` can hold it. What it can't
    /// hold panics when the program runs, and is an error here.
    fn fits(&self, v: i128, t: &Ty, span: Span) -> R {
        let (least, most): (i128, i128) = match t {
            Ty::Int => (i32::MIN.into(), i32::MAX.into()),
            Ty::Long => (i64::MIN.into(), i64::MAX.into()),
            _ => (0, 255),
        };
        if v < least || v > most {
            return Err(Stop::Error(Box::new(
                Diagnostic::error(
                    "C0244",
                    format!("the constant `{}` doesn't fit in `{t}`", self.name),
                    span,
                )
                .with_label(format!("this comes to {v}"))
                .with_note(format!(
                    "`{t}` holds {least} to {most}; when run, this would stop the program{}",
                    match t {
                        Ty::Int => ". A `long` holds more: `long(...)` converts a number to one",
                        _ => "",
                    }
                )),
            )));
        }
        Ok(match t {
            Ty::Int => Value::Int(v as i32),
            Ty::Long => Value::Long(v as i64),
            _ => Value::Byte(v as u8),
        })
    }

    /// Arithmetic on two whole numbers of type `t`. What panics when the program runs is
    /// an error here: a result the type can't hold, and division by zero.
    fn whole(&self, op: BinOp, a: i128, b: i128, t: &Ty, span: Span) -> R {
        if matches!(op, BinOp::Div | BinOp::Rem) && b == 0 {
            return Err(Stop::Error(Box::new(
                Diagnostic::error(
                    "C0244",
                    format!("the constant `{}` divides by zero", self.name),
                    span,
                )
                .with_label("the right side is 0")
                .with_note("when run, this would stop the program; a constant is worked out by the compiler, so it is an error now"),
            )));
        }
        // Two numbers of at most 64 bits each: nothing here leaves 128.
        let v = match op {
            BinOp::Add => a + b,
            BinOp::Sub => a - b,
            BinOp::Mul => a * b,
            // Towards zero, and the remainder has the left side's sign, as when run.
            BinOp::Div => a / b,
            _ => a % b,
        };
        self.fits(v, t, span)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tangles_come_after_what_they_need() {
        // 0 needs 1, 1 needs 2 and 3, 3 needs 1 (a circle of 1 and 3), 4 needs itself.
        let needs = vec![vec![1], vec![2, 3], vec![], vec![1], vec![4]];
        let groups = tangles(&needs);
        let place = |i: usize| groups.iter().position(|g| g.contains(&i)).unwrap();
        assert!(place(2) < place(1) && place(1) < place(0));
        assert_eq!(groups[place(1)], vec![1, 3]);
        assert_eq!(groups[place(4)], vec![4]);
        assert_eq!(groups.iter().map(Vec::len).sum::<usize>(), 5);
    }

    #[test]
    fn a_long_chain_of_constants_needs_no_deep_stack() {
        let n = 200_000;
        let needs: Vec<Vec<usize>> = (0..n)
            .map(|i| if i + 1 < n { vec![i + 1] } else { vec![] })
            .collect();
        let groups = tangles(&needs);
        assert_eq!(groups.len(), n);
        assert_eq!(groups[0], vec![n - 1]);
    }
}
