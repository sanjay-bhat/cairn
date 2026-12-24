//! Operators Cairn hasn't, or writes another way (C0130): `and`, `not`, `===`, `a & b`,
//! `x ??= y`, `x is not P`, `x ** 2`.

use super::*;

impl Parser<'_> {
    // ---------------------------------------------------------------- operators

    /// An operator of another language after a value, at this level of `binary`.
    pub(in super::super) fn foreign_operator(&self, level: usize) -> Option<Foreign> {
        let after = |n: usize| self.value_at(n) || self.can_start_at(n);
        match (level, self.peek()) {
            (0, TokenKind::Ident(w)) if w == "or" && after(1) => Some(Foreign::Word(BinOp::Or)),
            (1, TokenKind::Ident(w)) if w == "and" && after(1) => Some(Foreign::Word(BinOp::And)),
            (0, TokenKind::Punct(P::Pipe)) if !self.assigns(1) => Some(Foreign::Bits("|", 1)),
            (1, TokenKind::Punct(P::Amp)) if !self.assigns(1) => Some(Foreign::Bits("&", 1)),
            (1, TokenKind::Punct(P::Caret)) if !self.assigns(1) => Some(Foreign::Bits("^", 1)),
            (3, TokenKind::Punct(P::Lt)) if self.glued(0) && self.punct(1, P::Lt) => {
                Some(Foreign::Bits("<<", 2))
            }
            (3, TokenKind::Punct(P::Gt)) if self.glued(0) && self.punct(1, P::Gt) => {
                match self.glued(1) {
                    true if self.punct(2, P::Gt) => Some(Foreign::Bits(">>>", 3)),
                    true if self.punct(2, P::Ge) => None,
                    _ => Some(Foreign::Bits(">>", 2)),
                }
            }
            (3, TokenKind::Kw(Kw::In)) => Some(Foreign::In(true)),
            (3, TokenKind::Ident(w)) => match w.as_str() {
                "not" if *self.peek_n(1) == TokenKind::Kw(Kw::In) => Some(Foreign::In(false)),
                "as" if self.is_name(1) => Some(Foreign::As),
                "instanceof" if self.is_name(1) => Some(Foreign::InstanceOf),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn can_start_at(&self, n: usize) -> bool {
        matches!(
            self.peek_n(n),
            TokenKind::Punct(P::LParen | P::LBracket | P::Minus | P::LBrace)
        )
    }

    /// Is token `n` an `=` written against the one before it, as in `&=`?
    fn assigns(&self, n: usize) -> bool {
        self.punct(n, P::Eq) && self.glued(n - 1)
    }

    /// `&=`, `<<=`, `??=`: how it is written, and its tokens.
    pub(in super::super) fn foreign_assign(&self) -> Option<(&'static str, usize)> {
        let TokenKind::Punct(p) = self.peek() else {
            return None;
        };
        let two = match p {
            P::Amp => "&=",
            P::Pipe => "|=",
            P::Caret => "^=",
            P::QuestionQuestion => "??=",
            P::AndAnd => "&&=",
            P::OrOr => "||=",
            P::Lt if self.glued(0) && self.punct(1, P::Le) => return Some(("<<=", 2)),
            P::Gt if self.glued(0) && self.punct(1, P::Ge) => return Some((">>=", 2)),
            P::Gt if self.glued(0) && self.glued(1) => {
                return (self.punct(1, P::Gt) && self.punct(2, P::Ge)).then_some((">>>=", 3))
            }
            _ => return None,
        };
        self.assigns(1).then_some((two, 2))
    }

    #[inline(never)]
    pub(in super::super) fn assign_foreign(
        &mut self,
        start: Span,
        target: Expr,
        op: &'static str,
        tokens: usize,
    ) -> PResult<Expr> {
        let at = self.take(tokens);
        let value = self.nested(|p| p.assign())?;
        let bare = op.trim_end_matches('=');
        let mut d = Diagnostic::error("C0130", format!("Cairn has no `{op}`"), at);
        d = match bare {
            "??" => d
                .with_label("write the whole assignment")
                .with_note("as in `if (x is None) { x = Some(value); }`"),
            "&&" | "||" => {
                let whole = format!("{0} = {0} {bare} ", self.text(target.span));
                let edit = self.edit(start.start, value.span.start, whole);
                let d = d.with_label("write the whole assignment").with_note(
                    "right for a `bool`; a value that may not be there yet is an option: `if (x is None) { x = Some(value); }`",
                );
                // JavaScript has it for any value, and here only a `bool` can be on either side.
                match (&target.kind, &value.kind) {
                    (ExprKind::Name(_), ExprKind::Binary { .. }) => d,
                    (ExprKind::Name(_), _) => d.with_fix("write it out", vec![edit]),
                    _ => d,
                }
            }
            _ => bits_note(d.with_label("Cairn has no operators on bits yet")),
        };
        self.habit(d);
        let value = self.unknown_of(at, vec![value], at);
        Ok(self.mk(
            ExprKind::Assign {
                op: AssignOp::Set,
                target: Box::new(target),
                value: Box::new(value),
            },
            start,
        ))
    }

    #[inline(never)]
    pub(in super::super) fn foreign_binary(
        &mut self,
        op: Foreign,
        level: usize,
        lhs: Expr,
        start: Span,
    ) -> PResult<Expr> {
        match op {
            Foreign::Word(op) => {
                let at = self.bump().span;
                let rhs = self.binary(level + 1)?;
                let cairn = if op == BinOp::And { "&&" } else { "||" };
                self.habit(
                    Diagnostic::error("C0130", format!("Cairn has no `{}`", self.text(at)), at)
                        .with_label(format!("it is written `{cairn}`"))
                        .with_certain_fix(
                            format!("use `{cairn}`"),
                            vec![self.edit(at.start, at.end, cairn)],
                        ),
                );
                Ok(self.mk(
                    ExprKind::Binary {
                        op,
                        lhs: Box::new(lhs),
                        rhs: Box::new(rhs),
                    },
                    start,
                ))
            }
            Foreign::Bits(written, tokens) => {
                let at = self.take(tokens);
                let rhs = self.binary(level + 1)?;
                Ok(self.bits(written, at, lhs, rhs, start))
            }
            Foreign::In(yes) => {
                let at = self.take(if yes { 1 } else { 2 });
                let rhs = self.binary(4)?;
                let mut d = Diagnostic::error(
                    "C0130",
                    "Cairn has no `in` between values",
                    at,
                )
                .with_label("only a `foreach` has one")
                .with_note("a list, a set and a string have `Contains(x)`, and a map has `ContainsKey(k)`");
                if simple(&lhs) && simple(&rhs) {
                    let written = format!(
                        "{}{}.Contains({})",
                        if yes { "" } else { "!" },
                        self.text(rhs.span),
                        self.text(lhs.span)
                    );
                    let edit = self.edit(start.start, rhs.span.end, written.clone());
                    d = d.with_fix(format!("write `{written}`"), vec![edit]);
                }
                self.habit(d);
                Ok(self.unknown_of(at, vec![lhs, rhs], start))
            }
            Foreign::As => {
                let at = self.bump().span;
                let named = self.span();
                let ty = self.ty()?;
                let whole = Span {
                    start: at.start,
                    end: ty.span.end,
                };
                let written = self.text(named).to_string();
                let cairn = self.cairn_name(&written).unwrap_or(&written);
                self.doubtful = false;
                let d = Diagnostic::error("C0117", "Cairn has no casts", whole)
                    .with_label("a cast with `as`");
                if !matches!(cairn, "byte" | "int" | "long" | "float" | "double") {
                    let d = d.with_note(cast_note(cairn));
                    self.habit(d);
                    return Ok(self.unknown_of(at, vec![lhs], start));
                }
                let mut d = d.with_note(format!(
                    "a number becomes a `{cairn}` by calling `{cairn}(...)`"
                ));
                // `a + b as int` groups one way in C# and another in Rust.
                if !matches!(lhs.kind, ExprKind::Binary { .. }) {
                    let edits = vec![
                        self.edit(start.start, start.start, format!("{cairn}(")),
                        self.edit(lhs.span.end, whole.end, ")"),
                    ];
                    let message = format!("use `{cairn}(...)`");
                    // A number that doesn't fit is cut to size by Rust's `as`, and stops the
                    // program here.
                    d = match cairn {
                        "double" => d.with_certain_fix(message, edits),
                        _ => d
                            .with_note("one that doesn't fit stops the program")
                            .with_fix(message, edits),
                    };
                }
                self.habit(d);
                let callee = Expr {
                    kind: ExprKind::Name(Ident {
                        name: cairn.to_string(),
                        span: named,
                    }),
                    span: named,
                };
                Ok(self.mk(
                    ExprKind::Call {
                        callee: Box::new(callee),
                        args: vec![Arg {
                            name: None,
                            value: lhs,
                        }],
                    },
                    start,
                ))
            }
            Foreign::InstanceOf => {
                let at = self.bump().span;
                let _ = self.ty()?;
                self.habit(
                    Diagnostic::error("C0130", "Cairn has no `instanceof`", at)
                        .with_label("a value's type is known here")
                        .with_note("which case of an enum a value is, a pattern asks: `shape is Circle(r)`, or a `match`"),
                );
                Ok(self.unknown_of(at, vec![lhs], start))
            }
        }
    }

    /// `a & b` and the others. Between `bool`s `&` means `&&`; between numbers there is
    /// nothing to offer yet; and where the text doesn't say which, both are said.
    fn bits(&mut self, written: &'static str, at: Span, lhs: Expr, rhs: Expr, start: Span) -> Expr {
        let logical = match written {
            "&" => Some(("&&", BinOp::And, "and")),
            "|" => Some(("||", BinOp::Or, "or")),
            _ => None,
        };
        let numbers = a_number(&lhs) || a_number(&rhs);
        let Some((cairn, op, word)) = logical.filter(|_| !numbers) else {
            let d = Diagnostic::error("C0130", format!("Cairn has no `{written}`"), at)
                .with_label("Cairn has no operators on bits yet");
            self.habit(bits_note(d));
            return self.unknown_of(at, vec![lhs, rhs], start);
        };
        let bools = a_bool(&lhs) || a_bool(&rhs);
        let d = Diagnostic::error("C0101", format!("unexpected character `{written}`"), at);
        let message = format!("use `{cairn}` for \"{word}\"");
        let edits = vec![self.edit(at.start, at.end, cairn)];
        // `a | b && c`: `|` holds tighter than `&&`, and `||` doesn't.
        let regroups = [&lhs, &rhs].iter().any(
            |e| matches!(&e.kind, ExprKind::Binary { op: o, .. } if *o != op && matches!(o, BinOp::And | BinOp::Or)),
        );
        // `a == 1 & b == 2` is one thing in C# and another in Python, and `&` works out both
        // sides, where `&&` may stop at the first.
        let closed = |p: &Self, e: &Expr| {
            let grouped = p.text(e.span).starts_with('(') && p.text(e.span).ends_with(')');
            grouped || !matches!(e.kind, ExprKind::Binary { .. } | ExprKind::Is { .. })
        };
        let same = closed(self, &lhs) && closed(self, &rhs) && {
            let text = self.text(rhs.span);
            !may_act(text.strip_prefix('(').unwrap_or(text))
        };
        let d = match bools {
            true if !regroups && same => d.with_certain_fix(message, edits),
            true => d.with_fix(message, edits),
            false => d.with_fix(message, edits).with_note(
                "between numbers there is nothing to write yet: Cairn has no operators on bits",
            ),
        };
        self.habit(d);
        if !bools {
            return self.unknown_of(at, vec![lhs, rhs], start);
        }
        self.mk(
            ExprKind::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            },
            start,
        )
    }

    /// `x is not null`, `x is not Some(v)`, after the `is`. `not(...)` may be a case's name,
    /// so only a pattern that starts with a word or a literal is read.
    pub(in super::super) fn at_is_not(&self) -> bool {
        self.word(0, "not") && self.value_at(1)
    }

    #[inline(never)]
    pub(in super::super) fn is_not(&mut self, start: Span, lhs: Expr) -> PResult<Expr> {
        let not = self.bump().span;
        let null = self.word(0, "null");
        let d = Diagnostic::error("C0130", "Cairn has no `is not`", not);
        let (pat, d) = if null {
            let at = self.bump().span;
            let pat = Pattern {
                kind: PatternKind::Case {
                    path: Path {
                        segments: vec![Ident {
                            name: "Some".into(),
                            span: at,
                        }],
                        span: at,
                    },
                    args: Some(vec![Pattern {
                        kind: PatternKind::Wild,
                        span: at,
                    }]),
                },
                span: at,
            };
            let edit = self.edit(not.start, at.end, "Some(_)");
            let d = d
                .with_label("Cairn has no `null` either: a value that is there is `Some(_)`")
                .with_note("`if (x is Some(v)) { ... }` gives it a name")
                .with_certain_fix("write `is Some(_)`", vec![edit]);
            (pat, d)
        } else {
            let pat = self.pattern()?;
            let edits = vec![
                self.edit(start.start, start.start, "!("),
                self.edit(not.start, pat.span.start, ""),
                self.edit(pat.span.end, pat.span.end, ")"),
            ];
            let d = d
                .with_label("put `!` before the whole test")
                .with_note("to leave when it doesn't match and use its names after, write `let Some(v) = x else { return ...; };`");
            // `x is not other`: a name in a pattern takes any value, and Python's asks
            // whether the two are one.
            let d = match &pat.kind {
                PatternKind::Name(n) if n.name != "None" => {
                    d.with_note("two values are compared with `!=`")
                }
                _ => d.with_certain_fix("write `!(x is ...)`", edits),
            };
            (pat, d)
        };
        self.habit(d);
        let is = self.mk(
            ExprKind::Is {
                expr: Box::new(lhs),
                pat,
            },
            start,
        );
        if null {
            return Ok(is);
        }
        Ok(self.mk(
            ExprKind::Unary {
                op: UnOp::Not,
                expr: Box::new(is),
            },
            start,
        ))
    }

    // ---------------------------------------------------------------- before a value

    /// `not x`, `&x`, `*x`, `~x`, `^1`, `++i`, `...xs`: what no value of Cairn's starts with.
    #[inline(never)]
    pub(in super::super) fn foreign_prefix(&mut self) -> Option<PResult<Expr>> {
        let start = self.span();
        let p = match self.peek() {
            TokenKind::Ident(w) if w == "not" && self.value_at(1) && !self.punct(1, P::Bang) => {
                return Some(self.word_not(start))
            }
            TokenKind::Punct(p) => *p,
            _ => return None,
        };
        // `a &&& b`: one too many.
        let extra = self.pos > 0
            && matches!(p, P::Amp | P::Pipe)
            && self.toks[self.pos - 1].span.end == start.start
            && (self.punct_at(self.pos - 1, P::AndAnd) || self.punct_at(self.pos - 1, P::OrOr));
        if extra {
            self.bump();
            self.diags.push(
                Diagnostic::error(
                    "C0101",
                    format!("unexpected character `{}`", p.as_str()),
                    start,
                )
                .with_fix("remove it", vec![self.edit(start.start, start.end, "")]),
            );
            return Some(self.unary());
        }
        let d = match p {
            P::Amp | P::Star if self.value_at(1) || self.can_start_at(1) => {
                self.bump();
                let changes = self.word(0, "mut") && self.is_name(1);
                if changes {
                    self.bump();
                }
                let gone = self.edit(start.start, self.span().start, "");
                let what = if p == P::Amp {
                    "references"
                } else {
                    "pointers"
                };
                let d = Diagnostic::error("C0130", format!("Cairn has no {what}"), start)
                    .with_label("Rust's or C's")
                    .with_note("lists, maps and classes are shared when they are passed, and nothing marks it");
                // A number is passed as a copy, so what changes it has to give it back.
                match changes {
                    true => d.with_fix("remove it", vec![gone]),
                    false => d.with_certain_fix("remove it", vec![gone]),
                }
            }
            P::Tilde => {
                self.bump();
                bits_note(
                    Diagnostic::error("C0130", "Cairn has no `~`", start)
                        .with_label("Cairn has no operators on bits yet"),
                )
            }
            P::Caret => {
                self.bump();
                Diagnostic::error("C0130", "Cairn doesn't count from the end with `^`", start)
                    .with_label("C#'s")
                    .with_note("the last item is `xs.Last()`, or `xs[xs.Count - 1]`")
            }
            P::PlusPlus | P::MinusMinus => {
                let inc = p == P::PlusPlus;
                // Its value is wanted in `f(++i)`, and in `let v = if (c) ++i else 0;`.
                let i = self
                    .toks
                    .partition_point(|t| t.span.start < self.statement_at);
                let bodied = matches!(
                    self.toks[i.min(self.toks.len() - 1)].kind,
                    TokenKind::Kw(Kw::If | Kw::While | Kw::For | Kw::Foreach)
                );
                let alone = match self.before() {
                    None | Some(TokenKind::Punct(P::Semi | P::LBrace | P::RBrace)) => true,
                    Some(TokenKind::Punct(P::RParen) | TokenKind::Kw(Kw::Else)) => bodied,
                    _ => false,
                };
                self.bump();
                let target = match self.postfix(true) {
                    Ok(t) => t,
                    Err(()) => return Some(Err(())),
                };
                let sign = p.as_str();
                let edits = vec![
                    self.edit(start.start, target.span.start, ""),
                    self.edit(target.span.end, target.span.end, sign),
                ];
                let d = Diagnostic::error("C0130", format!("`{sign}` goes after the name"), start)
                    .with_label("a statement of its own");
                self.habit(match alone {
                    true => d.with_certain_fix(format!("write `x{sign}`"), edits),
                    false => d,
                });
                return Some(Ok(self.mk(
                    ExprKind::IncDec {
                        target: Box::new(target),
                        inc,
                    },
                    start,
                )));
            }
            P::DotDot if self.at_spread() => {
                self.take(2);
                let dots = self.since(start);
                Diagnostic::error("C0130", "Cairn has no `...`", dots)
                    .with_label("nothing is spread")
                    .with_note("two lists are joined with `[xs, ys].SelectMany(x => x)`, and a record is copied with changes by `p with { X = 1 }`")
            }
            _ => return None,
        };
        let bare = matches!(p, P::Amp | P::Star);
        self.habit(d);
        Some(self.unary().map(|e| match bare {
            true => e,
            false => self.unknown_of(start, vec![e], start),
        }))
    }

    /// `not x`, Python's: it holds looser than a comparison, so the fix writes brackets
    /// where `!` would take less.
    fn word_not(&mut self, start: Span) -> PResult<Expr> {
        self.bump();
        let gap = self.span().start;
        let e = self.binary(2)?;
        // `not x in xs`, read just now, is a call of something unknown.
        let unread = matches!(&e.kind, ExprKind::Call { callee, .. } if matches!(callee.kind, ExprKind::Error));
        let wide = (unread || matches!(e.kind, ExprKind::Binary { .. } | ExprKind::Is { .. }))
            && !self.text(e.span).starts_with('(');
        let mut edits = vec![self.edit(start.start, gap, if wide { "!(" } else { "!" })];
        if wide {
            edits.push(self.edit(e.span.end, e.span.end, ")"));
        }
        self.habit(
            Diagnostic::error("C0130", "Cairn has no `not`", start)
                .with_label("it is written `!`")
                .with_certain_fix("use `!`", edits),
        );
        Ok(self.mk(
            ExprKind::Unary {
                op: UnOp::Not,
                expr: Box::new(e),
            },
            start,
        ))
    }

    /// `x ** 2`, after `x`.
    pub(in super::super) fn at_power(&self) -> bool {
        self.punct(0, P::Star) && self.glued(0) && self.punct(1, P::Star)
    }

    #[inline(never)]
    pub(in super::super) fn power(&mut self, start: Span, lhs: Expr) -> PResult<Expr> {
        // `a / x ** 2` is `a / (x * x)`.
        let from = self.toks.partition_point(|t| t.span.start < start.start);
        let inside = from > 0
            && [P::Star, P::Slash, P::Percent]
                .iter()
                .any(|p| self.punct_at(from - 1, *p));
        let at = self.take(2);
        let rhs = self.unary()?;
        let d = Diagnostic::error("C0130", "Cairn has no `**`", at)
            .with_label("`x * x`, or `Math.Pow(x, y)` for the rest");
        // The one power that is the same for every kind of number.
        let square =
            self.text(rhs.span) == "2" && matches!(lhs.kind, ExprKind::Name(_)) && !self.at_power();
        self.habit(match square {
            true => {
                let x = self.text(lhs.span);
                let written = match inside {
                    true => format!("({x} * {x})"),
                    false => format!("{x} * {x}"),
                };
                let edit = self.edit(lhs.span.start, rhs.span.end, written);
                d.with_certain_fix("multiply it by itself", vec![edit])
            }
            false => d.with_note(
                "`Math.Pow` takes two `double`s and gives one: `Math.Pow(double(n), 3.0)`",
            ),
        });
        if square {
            return Ok(self.mk(
                ExprKind::Binary {
                    op: BinOp::Mul,
                    lhs: Box::new(lhs.clone()),
                    rhs: Box::new(lhs),
                },
                start,
            ));
        }
        Ok(self.unknown_of(at, vec![lhs, rhs], start))
    }
}
