//! Habits that are statements (C0130): `const x = 1;`, `int x = 1;`, `try { }`,
//! `switch (x) { }`, `do { } while (c);`, `for (x of xs)`, `if x > 2 { }`.

use super::*;

impl Parser<'_> {
    /// A statement another language writes, at its first token. Statements that are read as
    /// Cairn's (`let`, `if`) never get here with anything to say.
    pub(in super::super) fn foreign_stmt(&mut self) -> Option<PResult<Stmt>> {
        self.statement_at = self.span().start;
        let start = self.span();
        if self.at_label() {
            self.label();
            return Some(self.stmt());
        }
        let word = match self.peek() {
            TokenKind::Ident(w) => w.as_str(),
            TokenKind::Punct(P::LParen) => "(",
            _ => return None,
        };
        let expr = match word {
            "try" if self.punct(1, P::LBrace) => self.try_block(start),
            "do" if self.punct(1, P::LBrace) => self.do_while(start),
            "loop" if self.punct(1, P::LBrace) => self.loop_forever(start),
            "lock" | "synchronized" if self.punct(1, P::LParen) => {
                let close = self.close_of(1)?;
                if !self.punct(close + 1, P::LBrace) {
                    return None;
                }
                self.take(close + 1);
                let gone = self.edit(start.start, self.span().start, "");
                self.habit(
                    Diagnostic::error("C0130", "Cairn has no `lock`", start)
                        .with_label("one thing runs at a time, so nothing needs one")
                        .with_note("what a task does between two `await`s is never interrupted")
                        .with_fix("remove it", vec![gone]),
                );
                self.block().map(|b| {
                    let span = b.span;
                    Expr {
                        kind: ExprKind::Block(b),
                        span,
                    }
                })
            }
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

    /// `outer: for (...)`, a name for a loop.
    fn at_label(&self) -> bool {
        self.is_name(0)
            && self.punct(1, P::Colon)
            && (matches!(
                self.peek_n(2),
                TokenKind::Kw(Kw::For | Kw::Foreach | Kw::While)
            ) || (self.word(2, "do") && self.punct(3, P::LBrace)))
    }

    fn label(&mut self) {
        let at = self.take(2);
        self.habit(
            Diagnostic::error("C0130", "a loop has no name", at)
                .with_label("`break` and `continue` are the innermost loop's")
                .with_note("to leave two at once, put them in a function and `return`"),
        );
    }

    /// The name after a `break` or a `continue`, passed over: the loop's name was said.
    pub(in super::super) fn loop_name(&mut self) {
        if self.is_name(0) && self.punct(1, P::Semi) {
            let name = self.text(self.span()).to_string();
            let known = self.toks[..self.pos].windows(2).any(|t| {
                t[1].kind == TokenKind::Punct(P::Colon)
                    && matches!(&t[0].kind, TokenKind::Ident(n) if *n == name)
            });
            if known {
                self.bump();
            }
        }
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
                || (w == "const"
                    && matches!(self.peek_n(1), TokenKind::Punct(P::LBrace | P::LBracket)));
            if !more || (self.punct(1, P::LParen) && w != "const") {
                break;
            }
            first.get_or_insert((w.clone(), fixed));
            self.bump();
        }
        let Some((word, fixed)) = first else {
            return self.typed_local(start, needs_semi, None);
        };
        // What a `for` counts with changes, whatever it was called.
        let fixed = fixed && needs_semi;
        // `const { a, b } = p;`, `const [a, b] = xs;`: names taken out of a value.
        if matches!(self.peek(), TokenKind::Punct(P::LBrace | P::LBracket)) {
            return Some(self.destructured(start, true));
        }
        if let Some(r) = self.typed_local(start, needs_semi, Some((word.as_str(), fixed))) {
            return Some(r);
        }
        // `const seen = {};`, JavaScript's empty object: in Cairn a block that gives nothing.
        let object = matches!(self.peek_n(1), TokenKind::Punct(P::Eq))
            && self.punct(2, P::LBrace)
            && self.punct(3, P::RBrace);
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
        if object {
            return Some(self.empty_object(start, needs_semi));
        }
        Some(self.let_rest(start, !fixed, needs_semi))
    }

    /// `name = {};`, at the name.
    fn empty_object(&mut self, start: Span, needs_semi: bool) -> PResult<Stmt> {
        let name = self.ident()?;
        self.bump();
        let at = self.take(2);
        self.habit(
            Diagnostic::error("C0130", "Cairn has no `{}` for an empty object", at)
                .with_label("a map says what it holds: `Map<string, int>()`"),
        );
        if needs_semi {
            self.semi();
        }
        let value = self.unknown_of(at, Vec::new(), at);
        Ok(self.declared(start, false, vec![(name, None, Some(value))]))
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
        let (ty, name) = read?;
        // `print x;` and `foo\nbar = 1;` aren't declarations: with no value the type has to
        // look like one.
        let plausible = match &ty.kind {
            // `(Foo) x = 1`, a cast.
            TypeKind::Named { .. } if bracket => false,
            TypeKind::Named { path, args, .. } => {
                let n = path.segments[0].name.as_str();
                !args.is_empty()
                    || n.starts_with(|c: char| c.is_ascii_uppercase())
                    || matches!(
                        n,
                        "bool" | "byte" | "int" | "long" | "float" | "double" | "string"
                    )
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
                    || !bracket
                        && self
                            .text(Span {
                                start: ty.span.end,
                                end: name.span.start,
                            })
                            .trim_matches(' ')
                            .is_empty()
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
        self.doubtful = false;
        let ty = self.cairn_type(ty);
        // `global x = 1;` isn't a type's name, whatever it is.
        let mut doubt = std::mem::take(&mut self.doubtful) || !plausible;
        // `any x = 1;`, `object x = 1;`: a type that says nothing, so none is written.
        let says_nothing = matches!(&ty.kind, TypeKind::Named { path, args, .. }
            if args.is_empty()
                && matches!(self.text(path.span), "any" | "object" | "dynamic" | "unknown"));
        doubt |= says_nothing;
        let fixed = before.is_some_and(|(_, fixed)| fixed);
        let cairn = if fixed { "let" } else { "var" };
        let written = crate::syntax::outline::type_str(&ty);
        let typed = match says_nothing {
            true => String::new(),
            false => format!(": {written}"),
        };
        let mut edits = vec![self.edit(
            start.start,
            name.span.end,
            format!("{cairn} {}{typed}", name.name),
        )];
        let at = Span {
            start: start.start,
            end: name.span.end,
        };
        let d = match before {
            Some((word, _)) if word != "mut" => {
                Diagnostic::error("C0130", format!("Cairn has no `{word}`"), at)
            }
            _ => Diagnostic::error(
                "C0130",
                "a local starts with `let` or `var`, not its type",
                at,
            ),
        }
        .with_label(match says_nothing {
            true => format!(
                "`{cairn} {}`: it has the type of its first value",
                name.name
            ),
            false => format!("`{cairn} {}: {written}`, or no type at all", name.name),
        });
        let mut pats = vec![(name, (!says_nothing).then_some(ty), None)];
        let saved = std::mem::replace(&mut self.wanted, (!says_nothing).then(|| written.clone()));
        let read = self.values(
            &mut pats,
            &mut edits,
            needs_semi,
            &format!("{cairn} "),
            &typed,
        );
        self.wanted = saved;
        let one = match read {
            Ok(one) => one,
            Err(()) => return Some(Err(())),
        };
        // `double half = 1 / 2;` is 0 in C#, and 0.5 here.
        let halves = matches!(written.as_str(), "double" | "float")
            && pats
                .iter()
                .any(|(_, _, value)| value.as_ref().is_some_and(whole_division));
        let message = format!("write it as a `{cairn}`");
        self.habit(match one {
            true if halves => d
                .with_note("whole numbers written where a `double` goes are `double`s here, so the division keeps its fraction")
                .with_fix(message, edits),
            true if doubt => d.with_fix(message, edits),
            true => d.with_certain_fix(message, edits),
            false => d.with_note(
                "each name has a statement of its own; one of them goes before the `for`",
            ),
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

    /// `for (let i = 0; i < n; i++)`, JavaScript's: a `let` that its own loop changes.
    pub(in super::super) fn counted_let(
        &mut self,
        mut init: Option<Box<Stmt>>,
        step: Option<&Expr>,
    ) -> Option<Box<Stmt>> {
        let changed = match step.map(|e| &e.kind) {
            Some(ExprKind::IncDec { target, .. } | ExprKind::Assign { target, .. }) => target,
            _ => return init,
        };
        let Some(stmt) = init.as_deref_mut() else {
            return init;
        };
        let start = stmt.span;
        let StmtKind::Let { mutable, pat, .. } = &mut stmt.kind else {
            return init;
        };
        let (PatternKind::Name(name), ExprKind::Name(target)) = (&pat.kind, &changed.kind) else {
            return init;
        };
        if *mutable || name.name != target.name {
            return init;
        }
        *mutable = true;
        // Said already of `const i = 0`, which was read as a `let`.
        let word = Span {
            start: start.start,
            end: start.start + 3,
        };
        if self.text(word) == "let" {
            self.diags.push(
                Diagnostic::error(
                    "C0210",
                    format!(
                        "can't assign to `{0}`: it was declared with `let`",
                        target.name
                    ),
                    target.span,
                )
                .with_label("immutable")
                .with_certain_fix(
                    "declare it with `var` instead",
                    vec![self.edit(word.start, word.end, "var")],
                ),
            );
        }
        init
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
            self.doubtful = false;
            let written = crate::syntax::outline::type_str(&self.cairn_type(ty));
            let edit = self.edit(whole.start, whole.end, format!("{}: {written}", name.name));
            let d = Diagnostic::error("C0130", "a type comes after the name, and a `:`", whole)
                .with_label(format!("`{}: {written}`", name.name));
            let d = self.typed_fix(d, "put the type after the name", vec![edit]);
            self.habit(d);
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
        let end = if self.at(P::Semi) {
            self.bump().span
        } else {
            end
        };
        let test = self.text(cond.span).to_string();
        // `do { let i = 5; } while (i < 2)` asks about the `i` outside, and a test at the
        // loop's end about the one inside.
        let mut inside = Vec::new();
        for s in &body.stmts {
            match &s.kind {
                StmtKind::Let { pat, .. } => names_in(pat, &mut inside),
                StmtKind::Item(item) => {
                    if let ItemKind::Function(f) = &item.kind {
                        inside.push(f.name.name.clone());
                    }
                }
                _ => {}
            }
        }
        let shadows = self.toks.iter().any(|t| {
            t.span.start >= cond.span.start
                && t.span.end <= cond.span.end
                && match &t.kind {
                    TokenKind::Ident(n) => inside.contains(n),
                    // Its holes hold names too.
                    TokenKind::Str { interpolated, .. } => *interpolated && !inside.is_empty(),
                    _ => false,
                }
        });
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
        self.habit(match skips || shadows {
            true if shadows => d.with_note(
                "the test asks about a name the body has another of, so one of the two needs a new name first",
            ),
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
}
