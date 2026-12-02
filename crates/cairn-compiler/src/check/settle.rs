//! What is decided once a file has been checked (decision 0035): which expressions never
//! finish. The builder reads the answer (`Types::diverges`) instead of working it out
//! again, so the two can't disagree.
//!
//! An expression never finishes when its type is `never` or holds one, when it is a
//! `todo()` nothing gives a type, when it reads a name whose value never arrived
//! (`let x = todo();`), when a part of it that always runs never finishes, or when every
//! way through it ends so.

use super::Types;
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
    /// Names whose value never arrives.
    never: HashSet<Key>,
}

impl<'a> Settle<'a> {
    pub fn new(
        types: &'a mut Types,
        holes: &'a HashSet<Key>,
        uses: HashMap<Key, Key>,
        lets: &'a HashMap<Key, Vec<Key>>,
    ) -> Self {
        Settle {
            types,
            holes,
            uses,
            lets,
            never: HashSet::new(),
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
                    TopDecl::Using(..) | TopDecl::Uses(..) => {}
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
            StmtKind::Let { init: Some(e), .. } => self.expr(e),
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

    fn known(&self, e: &Expr) -> bool {
        self.types.diverges(e.span)
    }

    fn expr(&mut self, e: &Expr) -> bool {
        let key = (e.span.start, e.span.end);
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
            || self.types.at(e.span).has_never()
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
                _ => false,
            };
        if ends {
            self.types.2.insert(key);
            if let Some(names) = self.lets.get(&key) {
                self.never.extend(names.iter().copied());
            }
        }
        ends
    }
}
