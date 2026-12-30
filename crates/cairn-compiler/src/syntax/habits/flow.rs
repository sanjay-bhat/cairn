//! Habits in what decides where a program goes (C0130): `switch (x) { case 1: }`, `elif`,
//! `if x > 2 { }`, a block by its indentation, `for (x of xs)`.

use super::*;

impl Parser<'_> {
    // ---------------------------------------------------------------- `switch`

    /// `switch (x) { case 1: ... break; default: ... }`. Read as an `if` for each case, whose
    /// conditions nobody knows: the bodies are checked, and what follows from all of them
    /// returning is known. The fix is a `match`, where every case is a literal or an enum's
    /// and ends where C# makes it end.
    pub(super) fn switch(&mut self, start: Span) -> PResult<Expr> {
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
            // `Color.Red`, of an enum of this file's: a name alone, or one in a class, could
            // be a constant, which no pattern asks for.
            [of, dot, last] => {
                dot.kind == TokenKind::Punct(P::Dot)
                    && matches!(last.kind, TokenKind::Ident(_))
                    && matches!(&of.kind, TokenKind::Ident(n) if self.own_enum(n))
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
            let same_line = !p
                .text(Span {
                    start: at.start,
                    end,
                })
                .contains('\n');
            p.indent_of(at.start)
                .filter(|_| !same_line)
                .map(str::to_string)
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
            let d = Diagnostic::error("C0130", "an arm of a `match` has no `case`", at)
                .with_label("it starts with its pattern");
            // `case Low =>`: a constant in Python and Scala, and a name for any value here.
            let named = self.is_name(0) && self.punct(1, P::FatArrow) && !self.word(0, "_");
            self.habit(match named {
                true => d.with_fix("remove `case`", vec![gone]),
                false => d.with_certain_fix("remove `case`", vec![gone]),
            });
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
    pub(in super::super) fn bare_header(&mut self, at: Span) -> PResult<Option<Expr>> {
        let start = self.span();
        // `if let Some(x) = value {`
        if self.eat_kw(Kw::Let) {
            let pat = self.pattern()?;
            self.expect(P::Eq)?;
            let value = self.binary(2)?;
            let d = Diagnostic::error(
                "C0130",
                format!("Cairn has no `{} let`", self.text(at)),
                start,
            )
            .with_label("a pattern is tested with `is`");
            // `if let Some(x) = a ?? b`, which is Swift's.
            if self.at(P::QuestionQuestion) {
                self.bump();
                let other = self.coalesce()?;
                self.habit(d);
                return Ok(Some(self.unknown_of(start, vec![value, other], start)));
            }
            let written = match value.kind {
                ExprKind::Binary { .. } | ExprKind::Is { .. } | ExprKind::Range { .. } => {
                    format!("(({}) is {}", self.text(value.span), self.text(pat.span))
                }
                _ => format!("({} is {}", self.text(value.span), self.text(pat.span)),
            };
            let mut edits = vec![self.edit(start.start, value.span.end, written)];
            let mut test = self.mk(
                ExprKind::Is {
                    expr: Box::new(value),
                    pat,
                },
                start,
            );
            // `if let Some(x) = v && x > 1`: the rest asks about what the pattern gave.
            while self.eat(P::AndAnd) {
                if self.at_kw(Kw::Let) {
                    self.error_expected("a value");
                    return Err(());
                }
                let rest = self.binary(2)?;
                test = self.mk(
                    ExprKind::Binary {
                        op: BinOp::And,
                        lhs: Box::new(test),
                        rhs: Box::new(rest),
                    },
                    start,
                );
            }
            let end = self.prev_end();
            edits.push(self.edit(end, end, ")"));
            self.habit(d.with_certain_fix("use `is`", edits));
            return Ok(Some(test));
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
            Diagnostic::error(
                "C0130",
                format!("the condition of `{name}` is in brackets"),
                cond.span,
            )
            .with_label(format!("`{name} (...) {{ }}`"))
            .with_certain_fix("put brackets round it", edits),
        );
        Ok(Some(cond))
    }

    /// Python's blocks, from the `:` that starts the first: they and the `elif` and `else`
    /// after them are skipped, and said once.
    fn python_blocks(&mut self, at: Span, word: &str) {
        self.habit(
            Diagnostic::error(
                "C0130",
                "a block is written in `{ }`, not by its indentation",
                at,
            )
            .with_label("Python's")
            .with_note(format!(
                "as in `{word} (...) {{ ... }}`, and each statement ends with `;`"
            )),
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
        // `Shape.Line(n) in shapes` is a pattern, by a longer name than most.
        let mut end = 1;
        while self.punct(end, P::Dot) && self.is_name(end + 1) {
            end += 2;
        }
        // `int x in xs`: the type is the list's.
        let typed = self.is_name(0)
            && !self.punct(end, P::LParen)
            && matches!(
                self.peek_n(1),
                TokenKind::Ident(_) | TokenKind::Punct(P::Lt | P::LBracket | P::Question | P::Dot)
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
        self.eat_kw(Kw::In)
            || (self.word(0, "of") && {
                self.bump();
                true
            })
            || self.eat(P::Colon)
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
            (true, _) => Diagnostic::error("C0130", LOOP, word).with_label("`foreach (x in xs)`"),
            (false, true) => {
                Diagnostic::error("C0130", LOOP_WORD, at).with_label("`foreach (x in xs)`")
            }
            (false, false) => Diagnostic::error("C0130", LOOP_TYPE, from)
                .with_label("the name has the type of what is in the list"),
        };
        // JavaScript's `for (k in xs)` goes over the positions, and not the items. What only
        // the checker knows, that a string is gone over, it says itself (`check/habits.rs`).
        let positions = is_for && !of && !bare && !matches!(iter.kind, ExprKind::Range { .. });
        let d = match positions {
            true => d
                .with_note("`foreach (i in 0..xs.Count)` goes over the positions")
                .with_fix("write a `foreach`", edits),
            false if !is_for && !of => d.with_certain_fix("remove the type", edits),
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

    /// `Err(e) => return Err(e);` in a `match`, at the `;`: an arm is a value and not a
    /// statement, so it ends as the items of a list do. Said once for a statement's arms.
    #[inline(never)]
    pub(in super::super) fn arm_with_semi(&mut self) {
        let at = self.bump().span;
        let d = Diagnostic::error("C0110", "an arm of a `match` ends with `,`, not `;`", at)
            .with_label("expected `,`");
        // `=> x;,` has its comma already.
        let (what, to) = match self.eat(P::Comma) {
            true => ("remove `;`", ""),
            false => ("write `,`", ","),
        };
        let edit = self.edit(at.start, at.end, to);
        self.habit(d.with_certain_fix(what, vec![edit]));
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
