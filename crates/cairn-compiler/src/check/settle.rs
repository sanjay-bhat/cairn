//! What is decided once a file has been checked (decision 0035): which expressions never
//! finish. The builder reads the answer (`Types::diverges`) instead of working it out
//! again, so the two can't disagree.
//!
//! An expression never finishes when its type is `never` or holds one, when it is a
//! `todo()` nothing gives a type, when it reads a name whose value never arrived
//! (`let x = todo();`), when a part of it that always runs never finishes, or when every
//! way through it ends so.

use super::ty::Ty;
use super::Types;
use crate::diag::Span;
use crate::syntax::ast::*;
use crate::syntax::walk;
use std::collections::{HashMap, HashSet};

type Key = (u32, u32);

pub(super) struct Settle<'a> {
    pub types: &'a mut Types,
    /// Holes that nothing gives a type.
    pub holes: &'a HashSet<Key>,
    /// Each use of a local, and where the local is declared.
    pub uses: HashMap<Key, Key>,
    /// For a `let` with a value: the value, and the names the `let` declares.
    pub lets: &'a HashMap<Key, Vec<Key>>,
    /// What each argument of a call is wanted as.
    pub wants: &'a HashMap<Key, Ty>,
    /// Names whose value never arrives.
    never: HashSet<Key>,
    /// The parameters of lambdas that are written without a type.
    untyped_params: HashSet<Key>,
    /// What the lambdas being walked give back, innermost last.
    returns: Vec<Option<Ty>>,
    /// Values whose type is still part open, where nothing more can say the rest.
    pub open: Vec<(Span, Ty)>,
}

impl<'a> Settle<'a> {
    pub fn new(
        types: &'a mut Types,
        holes: &'a HashSet<Key>,
        uses: HashMap<Key, Key>,
        lets: &'a HashMap<Key, Vec<Key>>,
        wants: &'a HashMap<Key, Ty>,
    ) -> Self {
        Settle {
            types,
            holes,
            uses,
            lets,
            wants,
            never: HashSet::new(),
            untyped_params: HashSet::new(),
            returns: Vec::new(),
            open: Vec::new(),
        }
    }

    /// Marks every expression of `file` that never finishes. A name read before the
    /// `let` that declares it is walked (a function above a top-level `let`), so this
    /// goes round until nothing changes.
    pub fn run(&mut self, file: &File) {
        loop {
            let before = (self.never.len(), self.types.2.len());
            for d in &file.decls {
                match d {
                    TopDecl::Item(item) => self.item(item),
                    TopDecl::Stmt(s) => {
                        self.stmt(s);
                    }
                    TopDecl::Using(..) | TopDecl::Uses(..) | TopDecl::Capability(_) => {}
                }
            }
            if before == (self.never.len(), self.types.2.len()) {
                break;
            }
        }
    }

    fn item(&mut self, item: &Item) {
        match &item.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => {
                self.params(&f.params);
                match &f.body {
                    Some(FnBody::Expr(e)) => {
                        self.expr(e);
                    }
                    Some(FnBody::Block(b)) => {
                        self.block(b);
                    }
                    None => {}
                }
            }
            ItemKind::Record(d) => {
                self.params(&d.params);
                self.items(&d.members);
            }
            ItemKind::Class(d) => self.items(&d.members),
            ItemKind::Enum(d) => {
                for c in &d.cases {
                    if let Some(ps) = &c.params {
                        self.params(ps);
                    }
                }
                self.items(&d.members);
            }
            ItemKind::Interface(d) => self.items(&d.members),
            ItemKind::Extend(d) => self.items(&d.members),
            ItemKind::Test(t) => {
                self.block(&t.body);
            }
            ItemKind::Eval(e) => {
                self.expr(&e.source);
                self.block(&e.body);
            }
            ItemKind::Field(f) => {
                if let Some(e) = &f.init {
                    self.expr(e);
                }
            }
            ItemKind::Property(p) => {
                self.expr(&p.body);
            }
            ItemKind::Constructor(c) => {
                self.params(&c.params);
                self.block(&c.body);
            }
        }
    }

    fn items(&mut self, items: &[Item]) {
        for i in items {
            self.item(i);
        }
    }

    fn params(&mut self, params: &[Param]) {
        for p in params {
            if let Some(e) = &p.default {
                self.expr(e);
            }
        }
    }

    /// Does the statement never finish?
    fn stmt(&mut self, s: &Stmt) -> bool {
        match &s.kind {
            // The `else` of a `let ... else` never finishes, so the statement finishes
            // whenever its value arrives.
            StmtKind::Let {
                init: Some(e),
                otherwise,
                ..
            } => {
                let ends = self.expr(e);
                if let Some(b) = otherwise {
                    self.block(b);
                }
                ends
            }
            StmtKind::Let { init: None, .. } => false,
            StmtKind::Expr { expr, .. } => self.expr(expr),
            StmtKind::Item(item) => {
                self.item(item);
                false
            }
        }
    }

    /// Does the block never finish? Everything in it is still walked: code after the
    /// statement that ends it is dead, not unchecked.
    fn block(&mut self, b: &Block) -> bool {
        let mut ends = false;
        for s in &b.stmts {
            ends |= self.stmt(s);
        }
        if let Some(t) = &b.tail {
            ends |= self.expr(t);
        }
        ends
    }

    /// Does a `for`'s first statement never finish?
    fn first_ends(&self, first: &Stmt) -> bool {
        match &first.kind {
            StmtKind::Let { init: Some(e), .. } | StmtKind::Expr { expr: e, .. } => self.known(e),
            _ => false,
        }
    }

    fn known(&self, e: &Expr) -> bool {
        self.types.diverges(e.span)
    }

    fn expr(&mut self, e: &Expr) -> bool {
        let key = (e.span.start, e.span.end);
        if let ExprKind::Lambda { params, .. } = &e.kind {
            for p in params.iter().filter(|p| p.ty.is_none()) {
                self.untyped_params
                    .insert((p.name.span.start, p.name.span.end));
            }
        }
        // Its parts first.
        let mut block_ends = false;
        match &e.kind {
            ExprKind::Block(b) => block_ends = self.block(b),
            _ => {
                let mut parts = Vec::new();
                walk::children(e, &mut |c| parts.push(c));
                for c in parts {
                    self.expr(c);
                }
            }
        }
        let ends = block_ends
            || self.holes.contains(&key)
            || self.types.at(e.span) == Ty::Never
            || walk::operands(e).into_iter().any(|op| self.known(op))
            || match &e.kind {
                ExprKind::Name(_) => self.uses.get(&key).is_some_and(|d| self.never.contains(d)),
                ExprKind::If {
                    then,
                    otherwise: Some(otherwise),
                    ..
                } => self.known(then) && self.known(otherwise),
                ExprKind::Match { arms, .. } => {
                    !arms.is_empty() && arms.iter().all(|a| self.known(&a.body))
                }
                // `for (var i = todo(); ...)`: the loop never starts.
                ExprKind::For {
                    init: Some(first), ..
                } => self.first_ends(first),
                // Calling a name whose value never arrived (`let f = todo(); f(1)`). A
                // function's own name isn't among the parts that are worked out.
                ExprKind::Call { callee, .. } => self.known(called_name(callee)),
                // `a++` and `a += 1` read it too. (`a = 1` doesn't, and never runs
                // anyway: the statement that should have made `a` stopped the program.)
                ExprKind::IncDec { target, .. } => self.known(target),
                ExprKind::Assign { target, .. } => self.known(target),
                _ => false,
            };
        // `() => a`, where `a` never arrived: the lambda is a value, and gives none.
        if let ExprKind::Lambda { body, .. } = &e.kind {
            if let (true, Ty::Func(ps, r, caps)) = (self.known(body), self.types.at(e.span)) {
                if r.has_unknown() {
                    self.types
                        .0
                        .insert(key, Ty::Func(ps, Box::new(Ty::Never), caps));
                }
            }
        }
        if ends {
            self.types.2.insert(key);
            if let Some(names) = self.lets.get(&key) {
                self.never.extend(names.iter().copied());
            }
        }
        ends
    }

    // ------------------------------------------------------------------ open types

    /// Finds every value the program would make whose type is still part open (`[]` is a
    /// list of what?), having first given each what the code around it says: a branch
    /// takes the type the branches agree on, an item the list's. What is left can't be
    /// built, so it is an error here and never a surprise in the builder.
    ///
    /// Code that never runs isn't looked at: what follows the part of an expression that
    /// never finishes, and what follows such a statement in its block.
    pub fn open_types(&mut self, file: &File) {
        // Once a top-level statement never finishes, the ones after it never run.
        let mut live = true;
        for d in &file.decls {
            match d {
                TopDecl::Item(item) => self.open_item(item),
                TopDecl::Stmt(s) => {
                    live = live && self.open_stmt(s);
                }
                TopDecl::Using(..) | TopDecl::Uses(..) | TopDecl::Capability(_) => {}
            }
        }
    }

    fn open_item(&mut self, item: &Item) {
        match &item.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => {
                self.open_params(&f.params);
                match &f.body {
                    Some(FnBody::Expr(e)) => self.open_expr(e, None),
                    Some(FnBody::Block(b)) => self.open_block(b, None),
                    None => {}
                }
            }
            ItemKind::Record(d) => {
                self.open_params(&d.params);
                self.open_items(&d.members);
            }
            ItemKind::Class(d) => self.open_items(&d.members),
            ItemKind::Enum(d) => {
                for c in &d.cases {
                    if let Some(ps) = &c.params {
                        self.open_params(ps);
                    }
                }
                self.open_items(&d.members);
            }
            ItemKind::Interface(d) => self.open_items(&d.members),
            ItemKind::Extend(d) => self.open_items(&d.members),
            ItemKind::Test(t) => self.open_block(&t.body, None),
            ItemKind::Eval(e) => {
                self.open_expr(&e.source, None);
                self.open_block(&e.body, None);
            }
            ItemKind::Field(f) => {
                if let Some(e) = &f.init {
                    self.open_expr(e, None);
                }
            }
            ItemKind::Property(p) => self.open_expr(&p.body, None),
            ItemKind::Constructor(c) => {
                self.open_params(&c.params);
                self.open_block(&c.body, None);
            }
        }
    }

    fn open_items(&mut self, items: &[Item]) {
        for i in items {
            self.open_item(i);
        }
    }

    fn open_params(&mut self, params: &[Param]) {
        for p in params {
            if let Some(e) = &p.default {
                self.open_expr(e, None);
            }
        }
    }

    /// Returns false if nothing after the statement runs.
    fn open_stmt(&mut self, s: &Stmt) -> bool {
        match &s.kind {
            StmtKind::Let {
                init: Some(e),
                otherwise: Some(b),
                ..
            } => {
                self.open_expr(e, None);
                self.open_block(b, None);
                !self.known(e)
            }
            StmtKind::Let { init: Some(e), .. } | StmtKind::Expr { expr: e, .. } => {
                self.open_expr(e, None);
                !self.known(e)
            }
            StmtKind::Let { init: None, .. } => true,
            StmtKind::Item(item) => {
                self.open_item(item);
                true
            }
        }
    }

    fn open_block(&mut self, b: &Block, want: Option<&Ty>) {
        for s in &b.stmts {
            if !self.open_stmt(s) {
                return;
            }
        }
        if let Some(t) = &b.tail {
            self.open_expr(t, want);
        }
    }

    /// Does something inside `e` have a type that isn't known at all? (The name being
    /// called has none of its own, and doesn't count.)
    fn untyped_part(&self, e: &Expr) -> bool {
        let mut called = None;
        if let ExprKind::Call { callee, .. } = &e.kind {
            let mut c = &**callee;
            if let ExprKind::Generic { base, .. } = &c.kind {
                c = base;
            }
            match &c.kind {
                ExprKind::Name(_) => called = Some(c.span),
                // A method's name has no type either; what it is called on does.
                ExprKind::Field { base, .. } | ExprKind::OptField { base, .. } => {
                    let vague = self.types.at(base.span).is_vague() && !self.known(base);
                    let named = matches!(self.types.at(base.span), Ty::TypeName(_));
                    if !named && (vague || self.untyped_part(base)) {
                        return true;
                    }
                    called = Some(c.span);
                }
                _ => {}
            }
        }
        let mut found = false;
        walk::children(e, &mut |c| {
            if Some(c.span) == called || found {
                return;
            }
            // (A lambda's parameter that nothing gave a type is not from a later phase.)
            let param = self
                .uses
                .get(&(c.span.start, c.span.end))
                .is_some_and(|d| self.untyped_params.contains(d));
            // A range written out (`0..1` in `Slice(0..1)`) has no type of its own to
            // record, and isn't from a later phase: only its ends can be.
            let range = matches!(c.kind, ExprKind::Range { .. });
            let vague = self.types.at(c.span).is_vague() && !param && !range;
            found = vague || self.untyped_part(c);
        });
        found
    }

    fn open_expr(&mut self, e: &Expr, want: Option<&Ty>) {
        let key = (e.span.start, e.span.end);
        let mut t = self.types.at(e.span);
        // What the code around it says fills what it left open: what the checker wanted
        // here, or else what the expression it is part of gives it.
        let want = self.wants.get(&key).or(want);
        if let Some(w) = want {
            // A function that never returns stands for one that returns anything.
            if let (Ty::Func(ps, r, _), Ty::Func(wps, _, _)) = (&t, w) {
                if **r == Ty::Never && ps.len() == wps.len() && !w.has_unknown() {
                    self.types.0.insert(key, w.clone());
                    t = w.clone();
                }
            }
            if t.has_unknown() && !t.is_vague() {
                let filled = t.fill_unknown(w);
                if filled != t {
                    self.types.0.insert(key, filled.clone());
                    t = filled;
                }
            }
        }
        let ends = self.known(e);
        // A name was settled, or complained about, where it was declared.
        let named = matches!(e.kind, ExprKind::Name(_)) && self.uses.contains_key(&key);
        if !ends && !named && t.has_unknown() && !t.is_vague() {
            // A part from a later phase's module (`(1, Llm.Ask(text))`) is unknown for a
            // reason of its own, and the builder says which phase brings it.
            if !self.untyped_part(e) {
                self.open.push((e.span, t));
            }
            return;
        }
        // Cut short by a part that never finishes: only what comes before it runs.
        let parts = walk::operands(e);
        if parts.iter().any(|op| self.known(op)) {
            for op in parts {
                // A part before it whose type is open has nothing the builder can
                // make, and is left out: `[] == a` where `a` never arrived.
                let open = self.types.at(op.span).has_unknown() && !self.known(op);
                if !open {
                    self.open_expr(op, None);
                }
                if self.known(op) {
                    return;
                }
            }
            return;
        }
        let own = (!t.has_unknown()).then_some(&t);
        match &e.kind {
            ExprKind::If {
                cond,
                then,
                otherwise,
            } => {
                self.open_expr(cond, None);
                self.open_expr(then, own);
                if let Some(o) = otherwise {
                    self.open_expr(o, own);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.open_expr(scrutinee, None);
                for a in arms {
                    if let Some(g) = &a.guard {
                        self.open_expr(g, None);
                    }
                    self.open_expr(&a.body, own);
                }
            }
            ExprKind::Block(b) => self.open_block(b, own),
            ExprKind::For {
                init: Some(first), ..
            } if self.first_ends(first) => {
                self.open_stmt(first);
            }
            ExprKind::List(items) => {
                let item = match &t {
                    Ty::List(item) if !item.has_unknown() => Some((**item).clone()),
                    _ => None,
                };
                for i in items {
                    self.open_expr(i, item.as_ref());
                }
            }
            ExprKind::Tuple(items) => {
                let parts = match &t {
                    Ty::Tuple(parts) if parts.len() == items.len() => parts.clone(),
                    _ => Vec::new(),
                };
                for (n, i) in items.iter().enumerate() {
                    self.open_expr(i, parts.get(n).filter(|p| !p.has_unknown()));
                }
            }
            // A lambda's body, and each `return` in it, gives what the lambda does.
            ExprKind::Lambda { params, body } => {
                for p in params {
                    if let Some(d) = &p.default {
                        self.open_expr(d, None);
                    }
                }
                let gives = match &t {
                    Ty::Func(_, r, _) if !r.has_unknown() && **r != Ty::Void => Some((**r).clone()),
                    _ => None,
                };
                self.returns.push(gives.clone());
                self.open_expr(body, gives.as_ref());
                self.returns.pop();
            }
            ExprKind::Return(Some(value)) => {
                let gives = self.returns.last().cloned().flatten();
                self.open_expr(value, gives.as_ref());
            }
            // `Some(None) == Some(o)`: what is wrapped is the inside of the whole.
            ExprKind::Call { callee, args }
                if args.len() == 1
                    && own.is_some()
                    && matches!(&callee.kind, ExprKind::Name(id)
                        if ["Some", "Ok", "Err"].contains(&id.name.as_str())
                            && !self.uses.contains_key(&(callee.span.start, callee.span.end))) =>
            {
                let ExprKind::Name(id) = &callee.kind else {
                    return;
                };
                let inside = match (&t, id.name.as_str()) {
                    (Ty::Option(i), "Some") => Some((**i).clone()),
                    (Ty::Result(ok, _), "Ok") => Some((**ok).clone()),
                    (Ty::Result(_, err), "Err") => Some((**err).clone()),
                    _ => None,
                };
                self.open_expr(&args[0].value, inside.as_ref());
            }
            ExprKind::Call { callee, args } => {
                // A function's name isn't a value here; what a method is called on is.
                let mut called = &**callee;
                if let ExprKind::Generic { base, .. } = &called.kind {
                    called = base;
                }
                match &called.kind {
                    ExprKind::Name(_) => {}
                    ExprKind::Field { base, .. } | ExprKind::OptField { base, .. } => {
                        self.open_expr(base, None)
                    }
                    _ => self.open_expr(called, None),
                }
                for a in args {
                    self.open_expr(&a.value, None);
                }
            }
            // `None ?? later`: the left is an Option of what the whole gives.
            ExprKind::Binary {
                op: BinOp::Coalesce,
                lhs,
                rhs,
            } => {
                let left = own.map(|t| Ty::Option(Box::new(t.clone())));
                self.open_expr(lhs, left.as_ref());
                self.open_expr(rhs, own);
            }
            ExprKind::Binary {
                op: BinOp::And | BinOp::Or,
                lhs,
                rhs,
            } => {
                self.open_expr(lhs, None);
                self.open_expr(rhs, None);
            }
            // `[] == big`: each side is the other's type.
            ExprKind::Binary { lhs, rhs, .. } => {
                let (l, r) = (self.types.at(lhs.span), self.types.at(rhs.span));
                self.open_expr(lhs, Some(&r).filter(|t| !t.has_unknown()));
                self.open_expr(rhs, Some(&l).filter(|t| !t.has_unknown()));
            }
            _ => {
                let mut inside = Vec::new();
                walk::children(e, &mut |c| inside.push(c));
                for c in inside {
                    self.open_expr(c, None);
                }
            }
        }
    }
}

/// What is called, without its type arguments: `F` in `F<int>(x)`.
pub(crate) fn called_name(callee: &Expr) -> &Expr {
    match &callee.kind {
        ExprKind::Generic { base, .. } => base,
        _ => callee,
    }
}
