//! Habits that are statements (C0130): `const x = 1;`, `int x = 1;`, `try { }`,
//! `switch (x) { }`, `do { } while (c);`, `for (x of xs)`, `if x > 2 { }`.

use super::*;

/// A header without its brackets: which word it follows.
#[derive(Clone, Copy, PartialEq)]
pub(in super::super) enum Header {
    If,
    While,
}

impl Parser<'_> {
    /// A statement another language writes, at its first token. Statements that are read as
    /// Cairn's (`let`, `if`) never get here with anything to say.
    pub(in super::super) fn foreign_stmt(&mut self) -> Option<PResult<Stmt>> {
        self.statement_at = self.span().start;
        let start = self.span();
        let word = match self.peek() {
            TokenKind::Ident(w) => w.as_str(),
            TokenKind::Punct(P::LParen) => "(",
            _ => return None,
        };
        let expr = match word {
            "try" if self.punct(1, P::LBrace) => self.try_block(start),
            "do" if self.punct(1, P::LBrace) => self.do_while(start),
            "loop" if self.punct(1, P::LBrace) => self.loop_forever(start),
            "switch" if self.punct(1, P::LParen) => {
                let close = self.close_of(1)?;
                if !self.punct(close + 1, P::LBrace) {
                    return None;
                }
                self.switch(start)
            }
            "throw" | "raise" | "new" => return None,
            _ => return self.foreign_local(true),
        };
        Some(expr.map(|expr| {
            // C++ and Java end these with a `;` sometimes; it ends nothing here.
            Stmt {
                kind: StmtKind::Expr { expr, semi: false },
                span: self.since(start),
            }
        }))
    }

    // ---------------------------------------------------------------- locals

    /// `const x = 1;`, `int x = 1;`, `x := 1;`, `x: int = 1;`: a local without `let` or
    /// `var`. `needs_semi` is false in a `for`'s brackets.
    pub(in super::super) fn foreign_local(&mut self, needs_semi: bool) -> Option<PResult<Stmt>> {
        let start = self.span();
        let mut first = None;
        while let TokenKind::Ident(w) = self.peek_n(0) {
            let fixed = match w.as_str() {
                "const" | "final" | "readonly" | "val" => true,
                "auto" | "mut" => false,
                _ => break,
            };
            let more = self.is_name(1)
                || self.punct(1, P::LParen)
                || (w == "const" && matches!(self.peek_n(1), TokenKind::Punct(P::LBrace | P::LBracket)));
            if !more || (self.punct(1, P::LParen) && w != "const") {
                break;
            }
            first.get_or_insert((w.clone(), fixed));
            self.bump();
        }
        let Some((word, fixed)) = first else {
            return self.typed_local(start, needs_semi, None);
        };
        // `const { a, b } = p;`, `const [a, b] = xs;`: names taken out of a value.
        if matches!(self.peek(), TokenKind::Punct(P::LBrace | P::LBracket)) {
            return Some(self.destructured(start, true));
        }
        if let Some(r) = self.typed_local(start, needs_semi, Some((word.as_str(), fixed))) {
            return Some(r);
        }
        // `const x = 1;`: only the word is wrong.
        let at = Span {
            start: start.start,
            end: self.toks[self.pos - 1].span.end,
        };
        let cairn = if fixed { "let" } else { "var" };
        self.habit(
            Diagnostic::error("C0130", format!("Cairn has no `{word}`"), at)
                .with_label(match fixed {
                    true => "a value that never changes is a `let`",
                    false => "a value that changes is a `var`",
                })
                .with_certain_fix(
                    format!("use `{cairn}`"),
                    vec![self.edit(at.start, at.end, cairn)],
                ),
        );
        Some(self.let_rest(start, !fixed, needs_semi))
    }

    /// `int x = 1;`, with what came before the type, if anything did. Gives back `None`, with
    /// nothing read, when this isn't one.
    fn typed_local(
        &mut self,
        start: Span,
        needs_semi: bool,
        before: Option<(&str, bool)>,
    ) -> Option<PResult<Stmt>> {
        // `x := 1` and `x: int = 1`.
        if self.is_name(0) && self.punct(1, P::Colon) && before.is_none() {
            return Some(self.annotated(start, needs_semi));
        }
        let bracket = self.at(P::LParen);
        let next = matches!(
            self.peek_n(1),
            TokenKind::Ident(_)
                | TokenKind::Punct(
                    P::Lt | P::Question | P::QuestionQuestion | P::Dot | P::LBracket
                )
        );
        if !next && !bracket {
            return None;
        }
        let said = self.diags.len();
        let (pos, angles) = (self.pos, self.angles.len());
        let read = self.attempt(|p| {
            let ty = p.ty()?;
            let name = p.ident()?;
            Ok((ty, name))
        });
        let back = |p: &mut Self| {
            p.pos = pos;
            p.diags.truncate(said);
            p.angles.truncate(angles);
        };
        let Some((ty, name)) = read else {
            return None;
        };
        // `print x;` and `foo\nbar = 1;` aren't declarations: with no value the type has to
        // look like one.
        let plausible = match &ty.kind {
            // `(Foo) x = 1`, a cast.
            TypeKind::Named { .. } if bracket => false,
            TypeKind::Named { path, args, .. } => {
                let n = path.segments[0].name.as_str();
                !args.is_empty()
                    || n.starts_with(|c: char| c.is_ascii_uppercase())
                    || matches!(n, "bool" | "byte" | "int" | "long" | "float" | "double" | "string")
                    || type_name(n).is_some()
            }
            TypeKind::Tuple(_) => true,
            // `x? y`: the `;` after `x?` was left out.
            TypeKind::Optional(_) => self.at(P::Eq) || self.at(P::Semi),
            TypeKind::Unknown => false,
        };
        let declares = match self.peek() {
            TokenKind::Punct(P::Eq) => {
                plausible
                    || !bracket && self.text(Span { start: ty.span.end, end: name.span.start }).trim_matches(' ').is_empty()
            }
            TokenKind::Punct(P::Semi) => plausible && needs_semi,
            _ => false,
        };
        if !declares {
            back(self);
            return None;
        }
        // What the type itself had to say (`int[]`) is in the one fix.
        self.diags.truncate(said);
        let mut unused = Vec::new();
        let ty = self.cairn_type(ty, &mut unused);
        let fixed = before.is_some_and(|(_, fixed)| fixed);
        let cairn = if fixed { "let" } else { "var" };
        let written = crate::syntax::outline::type_str(&ty);
        let mut edits = vec![self.edit(
            start.start,
            name.span.end,
            format!("{cairn} {}: {written}", name.name),
        )];
        let at = Span {
            start: start.start,
            end: name.span.end,
        };
        let d = match before {
            Some((word, _)) if word != "mut" => {
                Diagnostic::error("C0130", format!("Cairn has no `{word}`"), at)
            }
            _ => Diagnostic::error("C0130", "a local starts with `let` or `var`, not its type", at),
        }
        .with_label(format!("`{cairn} {}: {written}`, or no type at all", name.name));
        let mut pats = vec![(name, Some(ty), None)];
        let saved = std::mem::replace(&mut self.wanted, Some(written.clone()));
        let read = self.values(&mut pats, &mut edits, needs_semi, &format!("{cairn} "), &format!(": {written}"));
        self.wanted = saved;
        let one = match read {
            Ok(one) => one,
            Err(()) => return Some(Err(())),
        };
        self.habit(match one {
            true => d.with_certain_fix(format!("write it as a `{cairn}`"), edits),
            false => d.with_note("each name has a statement of its own; one of them goes before the `for`"),
        });
        if needs_semi {
            self.semi();
        }
        Some(Ok(self.declared(start, !fixed, pats)))
    }

    /// The values of `x = 1, y = 2`, from the first `=`: every name but the first is another
    /// declaration, which the fix writes. Whether it can: a `for`'s brackets hold only one.
    fn values(
        &mut self,
        pats: &mut Vec<(Ident, Option<Type>, Option<Expr>)>,
        edits: &mut Vec<Edit>,
        needs_semi: bool,
        word: &str,
        ty: &str,
    ) -> PResult<bool> {
        if self.eat(P::Eq) {
            pats[0].2 = Some(self.expr()?);
        }
        while self.at(P::Comma) && self.is_name(1) && self.punct(2, P::Eq) {
            let comma = self.bump().span;
            let name = self.ident()?;
            self.bump();
            edits.push(self.edit(
                comma.start,
                name.span.end,
                format!("; {word}{}{ty}", name.name),
            ));
            let known = pats[0].1.clone();
            let value = self.expr()?;
            pats.push((name, known, Some(value)));
        }
        Ok(needs_semi || pats.len() == 1)
    }

    /// The `let` that some names and their values are. Several are one of a tuple.
    fn declared(
        &self,
        start: Span,
        mutable: bool,
        mut pats: Vec<(Ident, Option<Type>, Option<Expr>)>,
    ) -> Stmt {
        let span = self.since(start);
        let named = |n: Ident| Pattern {
            span: n.span,
            kind: PatternKind::Name(n),
        };
        let (pat, ty, init) = if pats.len() == 1 {
            let (name, ty, init) = pats.remove(0);
            (named(name), ty, init)
        } else {
            let mut names = Vec::new();
            let mut types = Vec::new();
            let mut values = Vec::new();
            for (name, ty, value) in pats {
                let at = name.span;
                names.push(named(name));
                types.extend(ty);
                values.push(value.unwrap_or(Expr {
                    kind: ExprKind::Error,
                    span: at,
                }));
            }
            let ty = (types.len() == names.len()).then_some(Type {
                kind: TypeKind::Tuple(types),
                span,
            });
            let pat = Pattern {
                kind: PatternKind::Tuple(names),
                span,
            };
            let init = Expr {
                kind: ExprKind::Tuple(values),
                span,
            };
            (pat, ty, Some(init))
        };
        Stmt {
            kind: StmtKind::Let {
                mutable,
                public: false,
                private: false,
                scoped: false,
                pat,
                ty,
                init,
                otherwise: None,
            },
            span,
        }
    }

    /// `x := 1` (Go, Python) and `x: int = 1` (Python).
    fn annotated(&mut self, start: Span, needs_semi: bool) -> PResult<Stmt> {
        let name = self.ident()?;
        let walrus = self.glued(0) && self.punct(1, P::Eq);
        if walrus {
            let at = self.take(2);
            let edits = vec![
                self.edit(start.start, start.start, "var "),
                self.edit(at.start, at.end, "="),
            ];
            self.habit(
                Diagnostic::error("C0130", "Cairn has no `:=`", at)
                    .with_label("a name is declared with `let`, or `var` if it changes")
                    .with_certain_fix("declare it with `var`", edits),
            );
            let value = self.expr()?;
            if needs_semi {
                self.semi();
            }
            return Ok(self.declared(start, true, vec![(name, None, Some(value))]));
        }
        self.habit(
            Diagnostic::error("C0130", "a local starts with `let` or `var`", start)
                .with_label("declared here")
                .with_certain_fix(
                    "declare it with `var`",
                    vec![self.edit(start.start, start.start, "var ")],
                ),
        );
        self.pos -= 1;
        self.let_rest(start, true, needs_semi)
    }

    /// `const { a, b } = p;`: at the bracket. Nothing takes a record apart by its fields' names.
    pub(in super::super) fn destructured(&mut self, start: Span, word: bool) -> PResult<Stmt> {
        let at = self.span();
        let braces = self.at(P::LBrace);
        let mut pats = Vec::new();
        let close = self.close_of(0).unwrap_or(0);
        for i in 1..close {
            // `{ a: b }` names it `b`; `{ a = 1 }` and `{ ...rest }` name what they show.
            if let TokenKind::Ident(n) = self.peek_n(i) {
                if !self.punct(i + 1, P::Colon) {
                    pats.push(Pattern {
                        kind: PatternKind::Name(Ident {
                            name: n.clone(),
                            span: self.span_n(i),
                        }),
                        span: self.span_n(i),
                    });
                }
            }
        }
        self.skip_brackets();
        let whole = self.since(at);
        if self.eat(P::Eq) {
            let value = self.expr()?;
            // Checked for itself; what each name gets isn't known.
            pats.push(Pattern {
                kind: PatternKind::Wild,
                span: value.span,
            });
        }
        self.semi();
        let mut d = Diagnostic::error("C0130", "Cairn doesn't take a value apart this way", whole);
        d = match braces {
            true => d
                .with_label("JavaScript's")
                .with_note("a record's fields are read by name: `let name = user.Name;`"),
            false => d
                .with_label("JavaScript's")
                .with_note("a tuple is taken apart by `let (a, b) = pair;`, and a list that may be shorter by `let [a, b] = xs else { ... };`"),
        };
        if word {
            d = d.with_note("and a name that never changes is declared with `let`, not `const`");
        }
        self.habit(d);
        Ok(self.unknown_names(start, pats))
    }

    /// `let (a, b) = ...`, whose value nobody knows: the names are there, so that using them
    /// isn't an error of its own.
    pub(super) fn unknown_names(&self, start: Span, mut pats: Vec<Pattern>) -> Stmt {
        let span = self.since(start);
        pats.push(Pattern {
            kind: PatternKind::Wild,
            span: Span::at(span.end),
        });
        Stmt {
            kind: StmtKind::Let {
                mutable: false,
                public: false,
                private: false,
                scoped: false,
                pat: Pattern {
                    kind: PatternKind::Tuple(pats),
                    span,
                },
                ty: None,
                init: Some(Expr {
                    kind: ExprKind::Error,
                    span: Span::at(span.end),
                }),
                otherwise: None,
            },
            span,
        }
    }

    /// After a `let` or a `var`: `mut`, a type before the name, or a pattern in braces.
    /// Whether the name can change now.
    pub(in super::super) fn after_let(&mut self, start: Span, mutable: bool) -> bool {
        if self.word(0, "mut") && self.is_name(1) {
            let word = self.bump().span;
            let edits = vec![self.edit(start.start, word.end, "var")];
            let at = Span {
                start: start.start,
                end: word.end,
            };
            self.habit(
                Diagnostic::error("C0130", "Cairn has no `let mut`", at)
                    .with_label("a value that changes is a `var`")
                    .with_certain_fix("use `var`", edits),
            );
            return true;
        }
        // `let int x = 1;`
        let line = Span {
            start: self.span().end,
            end: self.span_n(1).start,
        };
        if !self.is_name(0)
            || !(self.is_name(1) || self.punct(1, P::Lt))
            || self.text(line).contains('\n')
        {
            return mutable;
        }
        let said = self.diags.len();
        let read = self.attempt(|p| {
            let ty = p.ty()?;
            let name = p.ident()?;
            if p.at(P::Eq) || p.at(P::Semi) {
                Ok((ty, name))
            } else {
                Err(())
            }
        });
        if let Some((ty, name)) = read {
            self.diags.truncate(said);
            let whole = Span {
                start: ty.span.start,
                end: name.span.end,
            };
            let mut unused = Vec::new();
            let written = crate::syntax::outline::type_str(&self.cairn_type(ty, &mut unused));
            let edit = self.edit(whole.start, whole.end, format!("{}: {written}", name.name));
            self.habit(
                Diagnostic::error("C0130", "a type comes after the name, and a `:`", whole)
                    .with_label(format!("`{}: {written}`", name.name))
                    .with_certain_fix("put the type after the name", vec![edit]),
            );
            // Read on from the name: what type it has is its value's.
            self.pos -= 1;
        }
        mutable
    }

    /// `let a = 1, b = 2;`, at the `,`: the statement they are together.
    pub(in super::super) fn more_names(
        &mut self,
        start: Span,
        mutable: bool,
        first: (Ident, Option<Type>, Option<Expr>),
        needs_semi: bool,
    ) -> PResult<Stmt> {
        let at = self.span();
        let word = if mutable { "var " } else { "let " };
        let mut pats = vec![first];
        let mut edits = Vec::new();
        let types = pats[0].1.take();
        let one = self.values(&mut pats, &mut edits, needs_semi, word, "")?;
        pats[0].1 = types;
        let d = Diagnostic::error("C0130", "a `let` or a `var` declares one name", at)
            .with_label("another one starts here");
        self.habit(match one {
            true => d.with_certain_fix("give each its own statement", edits),
            false => d.with_note("the others go before the `for`"),
        });
        if needs_semi {
            self.semi();
        }
        Ok(self.declared(start, mutable, pats))
    }

    // ---------------------------------------------------------------- `try`, `do`, `loop`

    /// `try { } catch (E e) { } finally { }`: the first block is read as the program's, and
    /// the others, which name exceptions Cairn doesn't have, are skipped.
    fn try_block(&mut self, start: Span) -> PResult<Expr> {
        self.bump();
        let body = self.block()?;
        loop {
            let word = match self.peek() {
                TokenKind::Ident(w) if w == "catch" || w == "finally" || w == "except" => w.clone(),
                _ => break,
            };
            // A function of the program's own called `catch`, called after a `try` with
            // nothing after it: not worth telling apart, since the `try` is an error.
            self.bump();
            if word == "catch" && self.at(P::LParen) {
                self.skip_brackets();
            }
            if self.eat_kw(Kw::When) && self.at(P::LParen) {
                self.skip_brackets();
            }
            if self.at(P::LBrace) {
                self.skip_balanced();
            }
        }
        self.habit(
            Diagnostic::error("C0130", "Cairn has no exceptions", start)
                .with_label("nothing throws, so there is nothing to `try`")
                .with_note("a function that can fail returns a `Result`: deal with it by `match Load() { Ok(x) => ..., Err(e) => ... }`, or pass its error on with `Load()?`"),
        );
        Ok(self.mk(ExprKind::Block(body), start))
    }

    /// `do { } while (c);`: a loop that ends by a `break` at its end.
    fn do_while(&mut self, start: Span) -> PResult<Expr> {
        self.bump();
        let open = self.pos;
        let mut body = self.loop_body(|p| p.block())?;
        let close = self.toks[self.pos - 1].span;
        // A `continue` goes to the test in C#, and to the loop's start as written here.
        let skips = self.toks[open..self.pos]
            .iter()
            .any(|t| t.kind == TokenKind::Kw(Kw::Continue));
        let d = Diagnostic::error("C0130", "Cairn has no `do`", start)
            .with_label("`while (true)`, with a `break` at its end")
            .with_note("as in `while (true) { ...; if (!(x > 0)) { break; } }`");
        if !self.at_kw(Kw::While) || !self.punct(1, P::LParen) {
            self.habit(d);
            return Ok(self.mk(ExprKind::Block(body), start));
        }
        self.bump();
        self.bump();
        let cond = self.expr()?;
        let end = self.expect(P::RParen)?;
        let end = if self.at(P::Semi) { self.bump().span } else { end };
        let test = self.text(cond.span).to_string();
        // The `}` is on its own line, or the whole is on one.
        let line = self.src[..(close.start - self.base) as usize]
            .rfind('\n')
            .map_or(0, |i| i + 1);
        let indent = &self.src[line..(close.start - self.base) as usize];
        let test = match indent.trim().is_empty() {
            true => format!("    if (!({test})) {{ break; }}\n{indent}}}"),
            false => format!("if (!({test})) {{ break; }} }}"),
        };
        let edits = vec![
            self.edit(start.start, start.end, "while (true)"),
            self.edit(close.start, end.end, test),
        ];
        self.habit(match skips {
            true => d,
            false => d.with_certain_fix("write a `while`", edits),
        });
        // `if (!c) { break; }`, last in the block, so the test sees what the block declares.
        let at = cond.span;
        let leave = Expr {
            kind: ExprKind::If {
                cond: Box::new(Expr {
                    kind: ExprKind::Unary {
                        op: UnOp::Not,
                        expr: Box::new(cond),
                    },
                    span: Span {
                        start: at.start,
                        end: end.end,
                    },
                }),
                then: Box::new(Expr {
                    kind: ExprKind::Break,
                    span: Span::at(at.end),
                }),
                otherwise: None,
            },
            span: end,
        };
        if let Some(tail) = body.tail.take() {
            let span = tail.span;
            body.stmts.push(Stmt {
                kind: StmtKind::Expr {
                    expr: *tail,
                    semi: true,
                },
                span,
            });
        }
        body.stmts.push(Stmt {
            kind: StmtKind::Expr {
                expr: leave,
                semi: true,
            },
            span: end,
        });
        Ok(self.forever(start, body))
    }

    /// `loop { }`, Rust's.
    fn loop_forever(&mut self, start: Span) -> PResult<Expr> {
        self.bump();
        let edit = self.edit(start.start, start.end, "while (true)");
        self.habit(
            Diagnostic::error("C0130", "Cairn has no `loop`", start)
                .with_label("it is `while (true)`")
                .with_certain_fix("use `while (true)`", vec![edit]),
        );
        let body = self.loop_body(|p| p.block())?;
        Ok(self.forever(start, body))
    }

    fn forever(&self, start: Span, body: Block) -> Expr {
        let span = body.span;
        self.mk(
            ExprKind::While {
                cond: Box::new(Expr {
                    kind: ExprKind::Lit(Lit::Bool(true)),
                    span: start,
                }),
                body: Box::new(Expr {
                    kind: ExprKind::Block(body),
                    span,
                }),
            },
            start,
        )
    }

    /// Reads a loop's body: a `break` in it is the loop's, not a `switch`'s around it.
    pub(in super::super) fn loop_body<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = std::mem::replace(&mut self.in_switch, false);
        let r = f(self);
        self.in_switch = saved;
        r
    }

    // ---------------------------------------------------------------- `switch`

    /// `switch (x) { case 1: ... break; default: ... }`. Read as an `if` for each case, whose
    /// conditions nobody knows: the bodies are checked, and what follows from all of them
    /// returning is known. The fix is a `match`, where every case is a literal or an enum's
    /// and ends where C# makes it end.
    fn switch(&mut self, start: Span) -> PResult<Expr> {
        self.bump();
        self.expect(P::LParen)?;
        let value = self.expr()?;
        self.expect(P::RParen)?;
        let brace = self.expect(P::LBrace)?;
        let d = Diagnostic::error("C0130", "Cairn has no `switch`", start)
            .with_label("it is `match x { 1 => ..., _ => ... }`")
            .with_note("a `match` covers every case, and an arm never falls into the next, so nothing ends with `break`");
        let head = self.text(value.span).to_string();
        let mut edits = vec![self.edit(start.start, brace.end, format!("match {head} {{"))];
        let mut mechanical = true;
        // Each case's body, and whether it is the `default`.
        let mut cases: Vec<(Block, bool)> = Vec::new();
        while !self.at(P::RBrace) && *self.peek() != TokenKind::Eof {
            let at = self.span();
            let mut names = Vec::new();
            let default = self.word(0, "default") && self.punct(1, P::Colon);
            // The `_` arm has to be the last.
            mechanical &= !cases.iter().any(|(_, d)| *d);
            if default {
                let colon = self.take(2);
                edits.push(self.edit(colon.start, colon.end, "_ => {"));
            } else if self.word(0, "case") {
                let word = self.bump().span;
                let label = self.span();
                mechanical &= self.case_label(&mut names)?;
                edits.push(self.edit(word.start, label.start, ""));
                let colon = self.span();
                if !self.eat(P::Colon) {
                    // Java's `case 1 -> ...`, or something no language has.
                    mechanical = false;
                    if self.thin_arrow(0) {
                        self.take(2);
                    }
                }
                edits.push(self.edit(colon.start, colon.end, " => {"));
            } else {
                // Not a case: whatever it is, it is in this `switch`.
                mechanical = false;
            }
            let (body, ends) = self.case_body(at, names, &mut edits)?;
            mechanical &= ends;
            cases.push((body, default));
            if self.span() == at {
                self.bump();
            }
        }
        let close = self.expect(P::RBrace)?;
        if !cases.iter().any(|(_, d)| *d) {
            // C# goes on when no case matches.
            let gap = self.src[..(close.start - self.base) as usize]
                .rfind('\n')
                .map_or("", |i| &self.src[i..(close.start - self.base) as usize]);
            let arm = match gap.trim().is_empty() && !gap.is_empty() {
                true => format!("    _ => {{}}{gap}}}"),
                false => "_ => {} }".to_string(),
            };
            edits.push(self.edit(close.start, close.end, arm));
        }
        self.habit(match mechanical && !cases.is_empty() {
            true => d.with_certain_fix("write a `match`", edits),
            false => d,
        });
        let mut rest = None;
        for (body, default) in cases.into_iter().rev() {
            let span = body.span;
            let then = Expr {
                kind: ExprKind::Block(body),
                span,
            };
            rest = Some(if default && rest.is_none() {
                then
            } else {
                Expr {
                    kind: ExprKind::If {
                        cond: Box::new(Expr {
                            kind: ExprKind::Error,
                            span: Span::at(span.start),
                        }),
                        then: Box::new(then),
                        otherwise: rest.map(Box::new),
                    },
                    span,
                }
            });
        }
        // The value is checked too, before the cases.
        let span = value.span;
        let mut stmts = vec![Stmt {
            kind: StmtKind::Let {
                mutable: false,
                public: false,
                private: false,
                scoped: false,
                pat: Pattern {
                    kind: PatternKind::Wild,
                    span,
                },
                ty: None,
                init: Some(value),
                otherwise: None,
            },
            span,
        }];
        stmts.extend(rest.map(|e| Stmt {
            span: e.span,
            kind: StmtKind::Expr {
                expr: e,
                semi: false,
            },
        }));
        Ok(self.mk(
            ExprKind::Block(Block {
                stmts,
                tail: None,
                span: self.since(start),
            }),
            start,
        ))
    }

    /// What follows `case`, up to its `:`. Whether it is a pattern of Cairn's as it stands;
    /// the names a C# pattern gives (`case Circle c:`) go in `names`.
    fn case_label(&mut self, names: &mut Vec<Ident>) -> PResult<bool> {
        let from = self.pos;
        let mut depth = 0usize;
        while *self.peek() != TokenKind::Eof {
            let first = self.pos == from;
            match self.peek().clone() {
                TokenKind::Punct(P::Colon) if depth == 0 => break,
                TokenKind::Punct(P::Semi | P::RBrace) => break,
                TokenKind::Punct(P::Minus) if self.thin_arrow(0) => break,
                TokenKind::Punct(P::LParen | P::LBrace) => depth += 1,
                TokenKind::Punct(P::RParen) => depth = depth.saturating_sub(1),
                TokenKind::Ident(name) if !first && !self.punct_at(self.pos - 1, P::Dot) => {
                    names.push(Ident {
                        name,
                        span: self.span(),
                    });
                }
                _ => {}
            }
            self.bump();
        }
        let label = &self.toks[from..self.pos];
        let literal = |t: &Token| {
            matches!(
                t.kind,
                TokenKind::Int { .. }
                    | TokenKind::Float { .. }
                    | TokenKind::Str { .. }
                    | TokenKind::Kw(Kw::True | Kw::False)
            )
        };
        Ok(match label {
            [one] => literal(one),
            [minus, n] if minus.kind == TokenKind::Punct(P::Minus) => literal(n),
            // `Color.Red`; a single name could be a constant, which a pattern would bind.
            [.., dot, last] if label.len() >= 3 => {
                dot.kind == TokenKind::Punct(P::Dot)
                    && matches!(last.kind, TokenKind::Ident(_))
                    && !matches!(label[0].kind, TokenKind::Punct(_))
            }
            _ => false,
        })
    }

    /// A case's statements, to the next `case`, `default` or the `}`, and whether it ends as
    /// C# asks: its last `break` is what the fix closes the arm with.
    fn case_body(
        &mut self,
        at: Span,
        names: Vec<Ident>,
        edits: &mut Vec<Edit>,
    ) -> PResult<(Block, bool)> {
        let mut stmts = Vec::new();
        if !names.is_empty() {
            let pats = names
                .into_iter()
                .map(|n| Pattern {
                    span: n.span,
                    kind: PatternKind::Name(n),
                })
                .collect();
            stmts.push(self.unknown_names(at, pats));
        }
        let given = stmts.len();
        let from = self.pos;
        let saved = std::mem::replace(&mut self.in_switch, true);
        let mut last_break = None;
        while !self.at(P::RBrace) && *self.peek() != TokenKind::Eof && !self.at_case() {
            let before = self.pos;
            last_break = None;
            if self.at_kw(Kw::Break) && self.punct(1, P::Semi) {
                last_break = Some((self.pos, self.take(2)));
                continue;
            }
            match self.block_entry() {
                Ok(BlockEntry::Stmt(s)) => stmts.push(s),
                Ok(BlockEntry::Tail(e)) => {
                    let span = e.span;
                    stmts.push(Stmt {
                        kind: StmtKind::Expr {
                            expr: e,
                            semi: false,
                        },
                        span,
                    });
                }
                Err(()) if self.quiet => {
                    self.in_switch = saved;
                    return Err(());
                }
                Err(()) => self.recover(),
            }
            if self.pos == before {
                self.bump();
            }
        }
        self.in_switch = saved;
        // Any other `break` leaves the `switch` from its middle, which no arm can.
        let end = last_break.map_or(self.pos, |(i, _)| i);
        let inner = self.toks[from..end]
            .iter()
            .any(|t| t.kind == TokenKind::Kw(Kw::Break));
        // A body on lines of its own is closed on one, under its `case`.
        let under = |p: &Self, end: u32| {
            let same_line = !p.text(Span { start: at.start, end }).contains('\n');
            p.indent_of(at.start).filter(|_| !same_line).map(str::to_string)
        };
        let ends = match (last_break, stmts.last()) {
            (Some((_, leave)), _) => {
                let (mut from, mut brace) = (leave.start, String::from("}"));
                if let (Some(case), Some(own)) =
                    (under(self, leave.start), self.indent_of(leave.start))
                {
                    from -= own.len() as u32;
                    brace.insert_str(0, &case);
                }
                edits.push(self.edit(from, leave.end, brace));
                true
            }
            (None, Some(s)) if stmts.len() > given => {
                let brace = match under(self, s.span.end) {
                    Some(case) => format!("\n{case}}}"),
                    None => " }".into(),
                };
                edits.push(self.edit(s.span.end, s.span.end, brace));
                let leaves = |e: &Expr| match &e.kind {
                    ExprKind::Return(_) | ExprKind::Continue => true,
                    ExprKind::Call { callee, .. } => {
                        matches!(&callee.kind, ExprKind::Name(id) if id.name == "panic")
                    }
                    _ => false,
                };
                matches!(&s.kind, StmtKind::Expr { expr, .. } if leaves(expr))
            }
            _ => false,
        };
        let block = Block {
            stmts,
            tail: None,
            span: self.since(at),
        };
        Ok((block, ends && !inner))
    }

    /// The spaces before `at`, if nothing else is before it on its line.
    fn indent_of(&self, at: u32) -> Option<&str> {
        let end = (at - self.base) as usize;
        let start = self.src[..end].rfind('\n').map_or(0, |i| i + 1);
        let indent = &self.src[start..end];
        indent.trim().is_empty().then_some(indent)
    }

    fn at_case(&self) -> bool {
        match self.peek() {
            TokenKind::Ident(w) if w == "default" => self.punct(1, P::Colon),
            TokenKind::Ident(w) if w == "case" => {
                self.value_at(1) || self.punct(1, P::Minus) || self.punct(1, P::LParen)
            }
            _ => false,
        }
    }

    /// `case 1 => ...` in a `match`, at the word.
    pub(in super::super) fn case_in_match(&mut self) {
        if self.word(0, "case") && self.value_at(1) {
            let at = self.bump().span;
            let gone = self.edit(at.start, self.span().start, "");
            self.habit(
                Diagnostic::error("C0130", "an arm of a `match` has no `case`", at)
                    .with_label("it starts with its pattern")
                    .with_certain_fix("remove `case`", vec![gone]),
            );
        }
    }

    // ---------------------------------------------------------------- headers

    /// `elif (x) { }`, `elsif`, `elseif`, after an `if`'s block. A function may be called
    /// that and called on the next line, so a block has to follow the brackets.
    pub(in super::super) fn at_elif(&self) -> bool {
        let TokenKind::Ident(w) = self.peek() else {
            return false;
        };
        matches!(w.as_str(), "elif" | "elsif" | "elseif")
            && self.punct(1, P::LParen)
            && self
                .close_of(1)
                .is_some_and(|close| self.punct(close + 1, P::LBrace))
    }

    pub(in super::super) fn elif(&mut self) -> PResult<Expr> {
        let at = self.span();
        let word = self.text(at).to_string();
        self.habit(
            Diagnostic::error("C0130", format!("Cairn has no `{word}`"), at)
                .with_label("it is `else if`")
                .with_certain_fix(
                    "use `else if`",
                    vec![self.edit(at.start, at.end, "else if")],
                ),
        );
        self.nested(|p| p.if_expr(at))
    }

    /// `if x > 2 {` and `while x > 2 {`, with no brackets, after the word: the condition.
    /// `None` says that Python's block, by its indentation, was skipped with it.
    pub(in super::super) fn bare_header(
        &mut self,
        word: Header,
        at: Span,
    ) -> PResult<Option<Expr>> {
        let start = self.span();
        // `if let Some(x) = value {`
        if word == Header::If || word == Header::While {
            if self.eat_kw(Kw::Let) {
                let pat = self.pattern()?;
                self.expect(P::Eq)?;
                let value = self.binary(0)?;
                let edits = vec![self.edit(
                    start.start,
                    value.span.end,
                    format!("({} is {})", self.text(value.span), self.text(pat.span)),
                )];
                self.habit(
                    Diagnostic::error("C0130", format!("Cairn has no `{} let`", self.text(at)), start)
                        .with_label("a pattern is tested with `is`")
                        .with_certain_fix("use `is`", edits),
                );
                return Ok(Some(self.mk(
                    ExprKind::Is {
                        expr: Box::new(value),
                        pat,
                    },
                    start,
                )));
            }
        }
        let cond = self.expr()?;
        let name = self.text(at).to_string();
        if self.at(P::Colon) {
            self.python_blocks(at, &name);
            return Ok(None);
        }
        let edits = vec![
            self.edit(cond.span.start, cond.span.start, "("),
            self.edit(cond.span.end, cond.span.end, ")"),
        ];
        self.habit(
            Diagnostic::error("C0130", format!("the condition of `{name}` is in brackets"), cond.span)
                .with_label(format!("`{name} (...) {{ }}`"))
                .with_certain_fix("put brackets round it", edits),
        );
        Ok(Some(cond))
    }

    /// Python's blocks, from the `:` that starts the first: they and the `elif` and `else`
    /// after them are skipped, and said once.
    fn python_blocks(&mut self, at: Span, word: &str) {
        self.habit(
            Diagnostic::error("C0130", "a block is written in `{ }`, not by its indentation", at)
                .with_label("Python's")
                .with_note(format!("as in `{word} (...) {{ ... }}`, and each statement ends with `;`")),
        );
        self.skip_indented(at);
        while self.word(0, "elif") || self.word(0, "except") || self.at_kw(Kw::Else) {
            let next = self.span();
            while !self.at(P::Colon) && !self.at(P::LBrace) && *self.peek() != TokenKind::Eof {
                self.bump();
            }
            if !self.at(P::Colon) {
                break;
            }
            self.skip_indented(next);
        }
    }

    /// From the `:` that ends a Python header, skips its block: the rest of the line, and the
    /// lines deeper than the one the header started on (at `at`).
    pub(super) fn skip_indented(&mut self, at: Span) {
        let local = |p: u32| (p - self.base) as usize;
        let line = self.src[..local(at.start)].rfind('\n').map_or(0, |i| i + 1);
        let indent = |line: usize| {
            self.src[line..]
                .bytes()
                .take_while(|b| matches!(b, b' ' | b'\t'))
                .count()
        };
        let base = indent(line);
        let mut end = self.pos + 1;
        while end < self.toks.len() - 1 {
            // A new line starts here if there is a `\n` since the token before.
            let gap = local(self.toks[end - 1].span.end)..local(self.toks[end].span.start);
            if let Some(i) = self.src[gap.clone()].rfind('\n') {
                if indent(gap.start + i + 1) <= base {
                    break;
                }
            }
            end += 1;
        }
        while self.pos < end && *self.peek() != TokenKind::Eof {
            self.bump();
        }
    }

    /// Is this `for` a `foreach`: `for (let x of xs)`, `for (x in xs)`, `for (int x : xs)`,
    /// `for x in xs {`? After the word.
    pub(in super::super) fn at_for_each(&mut self) -> bool {
        self.lookahead(|p| {
            p.eat(P::LParen);
            p.each_names()?;
            // `for (var i: int = 0; ...)`, which is Cairn's: a `;` comes before the bracket.
            if p.at(P::Colon) && p.semi_in_brackets() {
                return Err(());
            }
            match p.each_word() {
                true => Ok(()),
                false => Err(()),
            }
        })
    }

    /// Is there a `;` or a `=` before the bracket this is in closes, or a `{` first?
    fn semi_in_brackets(&self) -> bool {
        let mut depth = 0usize;
        for n in 0..LOOK {
            match self.peek_n(n) {
                TokenKind::Punct(P::LParen | P::LBracket) => depth += 1,
                TokenKind::Punct(P::RParen | P::RBracket) if depth == 0 => return false,
                TokenKind::Punct(P::RParen | P::RBracket) => depth -= 1,
                TokenKind::Punct(P::Semi | P::Eq | P::LBrace) | TokenKind::Eof => return true,
                _ => {}
            }
        }
        true
    }

    /// Takes what comes before a `foreach`'s names in another language, and the names. Says
    /// whether there was a word (`let`) or a type.
    fn each_names(&mut self) -> PResult<(Pattern, bool, bool)> {
        let word = self.at_kw(Kw::Let) || self.at_kw(Kw::Var) || {
            self.word(0, "const") && (self.is_name(1) || self.can_start_at(1))
        };
        if word {
            self.bump();
        }
        // `int x in xs`: the type is the list's.
        let typed = self.is_name(0)
            && matches!(
                self.peek_n(1),
                TokenKind::Ident(_)
                    | TokenKind::Punct(P::Lt | P::LBracket | P::Question | P::Dot)
            )
            && !self.word(1, "of");
        if typed {
            self.ty()?;
        }
        // `[k, v] of map`, JavaScript's for a tuple.
        if self.at(P::LBracket) {
            let start = self.span();
            self.bump();
            let mut names = Vec::new();
            while !self.at(P::RBracket) {
                names.push(self.pattern()?);
                if !self.eat(P::Comma) {
                    break;
                }
            }
            self.expect(P::RBracket)?;
            let pat = Pattern {
                kind: PatternKind::Tuple(names),
                span: self.since(start),
            };
            return Ok((pat, word, typed));
        }
        Ok((self.pattern()?, word, typed))
    }

    /// `in`, `of` or Java's `:`.
    fn each_word(&mut self) -> bool {
        self.eat_kw(Kw::In) || (self.word(0, "of") && { self.bump(); true }) || self.eat(P::Colon)
    }

    /// A `foreach` another language's way, from after its word (`for`, or `foreach` itself).
    pub(in super::super) fn for_each(&mut self, start: Span, is_await: bool) -> PResult<Expr> {
        let word = Span {
            start: self.toks[self.pos - 1].span.start,
            end: self.prev_end(),
        };
        let mut edits = Vec::new();
        let is_for = self.text(word) == "for";
        if is_for {
            edits.push(self.edit(word.start, word.end, "foreach"));
        }
        let open = self.span();
        let bare = !self.eat(P::LParen);
        if bare {
            edits.push(self.edit(open.start, open.start, "("));
        }
        let from = self.span();
        let said = self.diags.len();
        let (pat, declared, typed) = self.each_names()?;
        self.diags.truncate(said);
        if declared || typed {
            edits.push(self.edit(from.start, pat.span.start, ""));
        }
        if let PatternKind::Tuple(_) = &pat.kind {
            if self.text(pat.span).starts_with('[') {
                edits.push(self.edit(pat.span.start, pat.span.start + 1, "("));
                edits.push(self.edit(pat.span.end - 1, pat.span.end, ")"));
            }
        }
        let at = self.span();
        let of = !self.at_kw(Kw::In);
        if !self.each_word() {
            self.error_expected("`in`");
            return Err(());
        }
        if of {
            let gap = pat.span.end == at.start;
            edits.push(self.edit(at.start, at.end, if gap { " in" } else { "in" }));
        }
        let iter = self.with_colon(false, |p| p.expr())?;
        if bare {
            if self.at(P::Colon) {
                self.python_blocks(start, "foreach");
                return Ok(self.empty_block(start));
            }
            edits.push(self.edit(iter.span.end, iter.span.end, ")"));
        } else {
            self.expect(P::RParen)?;
        }
        let d = match (is_for, of) {
            (true, _) => Diagnostic::error("C0130", "a loop over a list is a `foreach`", word)
                .with_label("`foreach (x in xs)`"),
            (false, true) => Diagnostic::error("C0130", "a `foreach` is written with `in`", at)
                .with_label("`foreach (x in xs)`"),
            (false, false) => {
                Diagnostic::error("C0130", "a `foreach` has no type before its name", from)
                    .with_label("the name has the type of what is in the list")
            }
        };
        // JavaScript's `for (let k in xs)` goes over the positions, and not the items.
        let d = match is_for && declared && !of && !bare {
            true => d
                .with_note("`foreach (i in 0..xs.Count)` goes over the positions")
                .with_fix("write a `foreach`", edits),
            false => d.with_certain_fix("write a `foreach`", edits),
        };
        self.habit(d);
        let body = self.embedded()?;
        Ok(self.mk(
            ExprKind::Foreach {
                is_await,
                pat,
                iter: Box::new(iter),
                body: Box::new(body),
            },
            start,
        ))
    }

    /// Does a `foreach`'s bracket start with a type, or have an `of`? At the `(`.
    pub(in super::super) fn at_foreign_each(&mut self) -> bool {
        // `foreach (x in ...` and `foreach ((a, b) in ...`, as nearly every one is.
        if !self.punct(0, P::LParen) || *self.peek_n(2) == TokenKind::Kw(Kw::In) {
            return false;
        }
        self.lookahead(|p| {
            p.bump();
            let (_, _, typed) = p.each_names()?;
            let foreign = typed || !p.at_kw(Kw::In);
            match p.each_word() && foreign {
                true => Ok(()),
                false => Err(()),
            }
        })
    }

    pub(in super::super) fn empty_block(&self, start: Span) -> Expr {
        let span = self.since(start);
        self.mk(
            ExprKind::Block(Block {
                stmts: Vec::new(),
                tail: None,
                span,
            }),
            start,
        )
    }
}
