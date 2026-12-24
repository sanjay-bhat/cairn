//! Habits in a value (C0130): `new P(1)`, `throw x`, `function (x) { }`, `x -> x + 1`,
//! `println!(x)`, `{ a: 1 }`, `x switch { }`, `x!`, and in a pattern.

use super::*;

impl Parser<'_> {
    // ---------------------------------------------------------------- after a value

    /// `x switch { ... }`, and `x!`.
    pub(in super::super) fn at_foreign_postfix(&self) -> bool {
        match self.peek() {
            TokenKind::Ident(w) => w == "switch" && self.punct(1, P::LBrace),
            TokenKind::Punct(P::Bang) => matches!(
                self.peek_n(1),
                TokenKind::Punct(P::Dot | P::Semi | P::Comma | P::RParen | P::RBracket | P::RBrace)
            ),
            _ => false,
        }
    }

    #[inline(never)]
    pub(in super::super) fn foreign_postfix(&mut self, start: Span, e: Expr) -> PResult<Expr> {
        // `-n switch { ... }` is `(-n) switch` in C#, and `-match n` isn't.
        let from = self.toks.partition_point(|t| t.span.start < start.start);
        let led = from > 0
            && matches!(
                self.toks[from - 1].kind,
                TokenKind::Punct(P::Minus | P::Bang | P::Tilde) | TokenKind::Kw(Kw::Await)
            );
        let at = self.bump().span;
        if self.text(at) == "!" {
            self.habit(
                Diagnostic::error("C0130", "Cairn has no `!` after a value", at)
                    .with_label("nothing is taken to be there")
                    .with_note("take the value out with `if (x is Some(v)) { ... }`, `x ?? other` or `x?`; `x.Unwrap()` stops the program when there is none")
                    .with_fix(
                        "use `.Unwrap()`",
                        vec![self.edit(at.start, at.end, ".Unwrap()")],
                    ),
            );
            return Ok(self.unknown_of(at, vec![e], start));
        }
        let brace = self.pos;
        let d = Diagnostic::error("C0130", "Cairn has no `switch`", at)
            .with_label("`match` comes before the value: `match x { ... }`");
        let known = self.diags.len();
        let arms = self.attempt(|p| {
            p.expect(P::LBrace)?;
            let arms = p.match_arms()?;
            // An arm C# has a pattern for and Cairn doesn't: `> 5 => ...`.
            match p.diags[known..].iter().any(|d| d.code == "C0110") {
                true => Err(()),
                false => Ok(arms),
            }
        });
        let Some(arms) = arms else {
            self.pos = brace;
            self.skip_balanced();
            self.habit(d.with_note("a pattern is a value, `Case(x)` or `_`, with `when` for anything else: `n when n > 5 => ...`"));
            return Ok(self.unknown_of(at, vec![e], start));
        };
        let edits = vec![
            self.edit(e.span.start, e.span.start, "match "),
            self.edit(e.span.end, at.end, ""),
        ];
        // `Low => ...`: a constant in C#, and here a name that takes any value.
        let named = arms
            .iter()
            .any(|a| matches!(&a.pat.kind, PatternKind::Name(_)));
        self.habit(match led || named {
            true => d.with_fix("use `match`", edits),
            false => d.with_certain_fix("use `match`", edits),
        });
        Ok(self.mk(
            ExprKind::Match {
                scrutinee: Box::new(e),
                arms,
            },
            start,
        ))
    }

    // ---------------------------------------------------------------- values

    /// A value written as another language writes it, at a name: `throw x`, `println!(x)`,
    /// `new P(1)`, `x -> x + 1`, `function (x) { ... }`.
    #[inline(never)]
    pub(in super::super) fn foreign_value(&mut self, name: &str) -> Option<PResult<Expr>> {
        let start = self.span();
        if matches!(name, "f" | "F" | "r" | "b")
            && matches!(self.peek_n(1), TokenKind::Str { .. })
            && self.glued(0)
        {
            return Some(self.prefixed_string(start));
        }
        match self.peek_n(1) {
            TokenKind::Ident(_) | TokenKind::Str { .. } => match name {
                "throw" | "raise" => return Some(self.throw(start)),
                "ref" | "out" if self.is_name(1) => {
                    self.bump();
                    let gone = self.edit(start.start, self.span().start, "");
                    self.habit(
                        Diagnostic::error("C0130", "nothing is passed to be changed", start)
                            .with_label("C#'s")
                            .with_note("a function gives back what it makes: `n = Next(n);`, or a tuple of several")
                            .with_fix("remove it", vec![gone]),
                    );
                    return Some(self.expr());
                }
                "typeof" => {
                    self.bump();
                    self.habit(
                        Diagnostic::error("C0130", "Cairn has no `typeof`", start)
                            .with_label("a value's type is known here")
                            .with_note("which case of an enum a value is, a pattern asks: `shape is Circle(r)`, or a `match`"),
                    );
                    return Some(self.unary().map(|e| self.unknown_of(start, vec![e], start)));
                }
                "lambda" if matches!(self.peek_n(2), TokenKind::Punct(P::Colon | P::Comma)) => {
                    return Some(self.python_lambda(start))
                }
                _ => {}
            },
            TokenKind::Punct(P::Bang)
                if self.glued(0)
                    && matches!(
                        self.peek_n(2),
                        TokenKind::Punct(P::LParen | P::LBracket | P::LBrace)
                    ) =>
            {
                return Some(self.rust_macro(start, name.to_string()))
            }
            TokenKind::Punct(P::Minus) if self.thin_arrow(1) && !self.in_guard => {
                let Ok(ident) = self.ident() else {
                    return Some(Err(()));
                };
                self.lambda_arrow();
                let span = ident.span;
                return Some(self.expr().map(|body| {
                    self.mk(
                        ExprKind::Lambda {
                            params: vec![untyped(ident, span)],
                            body: Box::new(body),
                        },
                        start,
                    )
                }));
            }
            TokenKind::Punct(P::LParen)
                if name == "function"
                    && !(self.pos > 0
                        && self.toks[self.pos - 1].kind == TokenKind::Kw(Kw::Match)) =>
            {
                let close = self.close_of(1)?;
                if self.punct(close + 1, P::LBrace) {
                    return Some(self.function_value(start));
                }
            }
            _ => {}
        }
        if name == "new" {
            return self.new_value(start);
        }
        None
    }

    /// `=>`, or Java's `->`, which is said.
    pub(in super::super) fn lambda_arrow(&mut self) -> bool {
        if self.eat(P::FatArrow) {
            return true;
        }
        if !self.thin_arrow(0) {
            return false;
        }
        let at = self.take(2);
        self.habit(
            Diagnostic::error("C0130", "a lambda is written with `=>`", at)
                .with_label("Java's arrow")
                .with_certain_fix("use `=>`", vec![self.edit(at.start, at.end, "=>")]),
        );
        true
    }

    /// `throw new E("why")`. What is thrown is skipped: it names a type of exceptions Cairn
    /// doesn't have.
    fn throw(&mut self, start: Span) -> PResult<Expr> {
        let word = self.bump().span;
        let mut d = Diagnostic::error("C0130", "Cairn has no exceptions", word)
            .with_label(format!("nothing to `{}`", self.text(word)))
            .with_note("a function that can fail returns a `Result`: `return Err(why);`, and its caller writes `?` or a `match`; a bug stops the program with `panic(\"why\")`");
        // `throw new E("why")`, its one argument a string: what `panic` takes.
        let new = usize::from(self.word(0, "new"));
        let message = match self.peek_n(new + 2) {
            TokenKind::Str { .. } if self.punct(new + 1, P::LParen) => {
                (self.punct(new + 3, P::RParen)).then(|| self.span_n(new + 2))
            }
            _ => None,
        };
        // Everything to the end of the statement, or of the arm or the argument it is.
        loop {
            match self.peek() {
                TokenKind::Eof
                | TokenKind::Punct(P::Semi | P::Comma | P::RParen | P::RBracket | P::RBrace)
                | TokenKind::Punct(P::Colon) => break,
                TokenKind::Punct(P::LParen | P::LBracket | P::LBrace) => self.skip_brackets(),
                _ => {
                    self.bump();
                }
            }
        }
        let whole = self.since(start);
        if let Some(m) = message {
            let fixed = format!("panic({})", self.text(m));
            d = d.with_fix(
                "stop the program with `panic`",
                vec![self.edit(whole.start, whole.end, fixed)],
            );
        }
        self.habit(d);
        Ok(self.never(whole))
    }

    /// `f"n is {n}"`, Python's: read as the text it is, since its holes were not.
    fn prefixed_string(&mut self, start: Span) -> PResult<Expr> {
        self.bump();
        let string = self.span();
        let text = self.text(string).to_string();
        let f = matches!(self.text(start), "f" | "F");
        let mut d = Diagnostic::error(
            "C0130",
            format!("Cairn has no `{}` before a string", self.text(start)),
            start,
        )
        .with_label("Python's");
        if f {
            d = d.with_note("values are put in a string that starts with `$`: `$\"n is {n}\"`");
            // `{x!r}`, `{x:>8}`: what Cairn's holes don't take. `{x:.2f}` is `{x:F2}`. And
            // `{a / b}` is Python's own arithmetic, so only names are sure to be the same.
            let holes: Vec<String> = text
                .replace("{{", "")
                .replace("}}", "")
                .split('{')
                .skip(1)
                .map(|h| h.split('}').next().unwrap_or_default().to_string())
                .collect();
            let edit = vec![self.edit(start.start, start.end, "$")];
            d = if holes.iter().any(|h| h.contains([':', '!', '=', '\''])) {
                d
            } else if holes.iter().all(|h| dotted(h)) {
                d.with_certain_fix("use `$`", edit)
            } else {
                d.with_fix("use `$`", edit)
            };
        } else {
            d = d.with_note("in `\"\"\"...\"\"\"` nothing is escaped");
        }
        self.habit(d);
        self.primary()
    }

    /// `...xs`: Cairn's `..` with a `.` right after it, which is never a range.
    pub(in super::super) fn at_spread(&self) -> bool {
        self.punct(0, P::DotDot) && self.glued(0) && self.punct(1, P::Dot)
    }

    /// `lambda x: x + 1`.
    fn python_lambda(&mut self, start: Span) -> PResult<Expr> {
        self.bump();
        let mut params = Vec::new();
        let first = self.span();
        while self.is_name(0) {
            let ident = self.ident()?;
            let span = ident.span;
            params.push(untyped(ident, span));
            if !self.eat(P::Comma) {
                break;
            }
        }
        let names = self.since(first);
        self.expect(P::Colon)?;
        let body_at = self.span().start;
        let body = self.expr()?;
        let names = self.text(names);
        let written = match params.len() {
            1 => format!("{names} => "),
            _ => format!("({names}) => "),
        };
        self.habit(
            Diagnostic::error("C0130", "Cairn has no `lambda`", start)
                .with_label("a lambda is written `x => x + 1`")
                .with_certain_fix("use `=>`", vec![self.edit(start.start, body_at, written)]),
        );
        Ok(self.mk(
            ExprKind::Lambda {
                params,
                body: Box::new(body),
            },
            start,
        ))
    }

    /// `function (x) { ... }` where a value goes: a lambda.
    fn function_value(&mut self, start: Span) -> PResult<Expr> {
        self.bump();
        let open = self.span();
        self.doubtful = false;
        let list = self.foreign_params();
        let doubt = std::mem::take(&mut self.doubtful);
        let close = self.prev_end();
        let mut edits = vec![self.edit(start.start, open.start, "")];
        edits.extend(list.edits);
        edits.push(self.edit(close, close, " =>"));
        let body = self.block()?;
        let span = body.span;
        let d = Diagnostic::error("C0130", "Cairn has no `function`", start)
            .with_label("a function without a name is a lambda: `x => { ... }`");
        self.doubtful = doubt;
        let d = self.typed_fix(d, "write a lambda", edits);
        self.habit(d);
        Ok(self.mk(
            ExprKind::Lambda {
                params: list.params,
                body: Box::new(Expr {
                    kind: ExprKind::Block(body),
                    span,
                }),
            },
            start,
        ))
    }

    /// `|x| x + 1`, and `|| 1`, Rust's.
    #[inline(never)]
    pub(in super::super) fn closure(&mut self, start: Span) -> PResult<Expr> {
        let mut params = Vec::new();
        let mut typed = false;
        if !self.eat(P::OrOr) {
            self.expect(P::Pipe)?;
            while !self.at(P::Pipe) {
                let at = self.span();
                self.eat(P::Amp);
                let ident = self.ident()?;
                let ty = if self.eat(P::Colon) {
                    typed = true;
                    Some(self.ty()?)
                } else {
                    None
                };
                params.push(Param {
                    ty,
                    ..untyped(ident, self.since(at))
                });
                if !self.eat(P::Comma) {
                    break;
                }
            }
            self.expect(P::Pipe)?;
        }
        let head = self.since(start);
        let names: Vec<&str> = params.iter().map(|p| p.name.name.as_str()).collect();
        let written = match names.as_slice() {
            [one] => format!("{one} =>"),
            many => format!("({}) =>", many.join(", ")),
        };
        let mut d = Diagnostic::error("C0130", "a lambda is written with `=>`", head)
            .with_label("Rust's closure");
        if !typed {
            let edit = self.edit(head.start, head.end, written.clone());
            d = d.with_certain_fix(format!("write `{written}`"), vec![edit]);
        } else {
            d = d.with_note("with types: `(int a, int b) => a + b`");
        }
        self.habit(d);
        let body = self.expr()?;
        Ok(self.mk(
            ExprKind::Lambda {
                params,
                body: Box::new(body),
            },
            start,
        ))
    }

    /// `async x => ...`: a lambda that awaits is async without the word.
    #[inline(never)]
    pub(in super::super) fn async_lambda(&mut self, start: Span) -> PResult<Expr> {
        self.bump();
        let gone = self.edit(start.start, self.span().start, "");
        self.habit(
            Diagnostic::error("C0130", "a lambda isn't marked `async`", start)
                .with_label("one that awaits is async")
                .with_certain_fix("remove `async`", vec![gone]),
        );
        self.nested(|p| p.primary())
    }

    /// `println!("n is {}", n)`, `format!`, `vec![1, 2]`, `panic!`.
    fn rust_macro(&mut self, start: Span, name: String) -> PResult<Expr> {
        self.bump();
        let bang = self.bump().span;
        let head = self.since(start);
        let mut d = Diagnostic::error("C0130", format!("Cairn has no `{name}!`"), head)
            .with_label("Cairn has no macros");
        if name == "vec" && self.at(P::LBracket) {
            // `vec![0; n]`: `n` of them.
            let close = self.close_of(0).unwrap_or(0);
            if (1..close).any(|n| self.punct(n, P::Semi)) {
                self.skip_brackets();
                self.habit(d.with_note("`(0..n).Select(i => 0)` is a list of `n` zeros"));
                return Ok(self.unknown_of(head, Vec::new(), start));
            }
            let edit = self.edit(start.start, bang.end, "");
            self.habit(
                d.with_note("a list is written `[1, 2]`")
                    .with_certain_fix("write a list", vec![edit]),
            );
            return self.primary();
        }
        if name == "panic" && self.at(P::LParen) && self.close_of(0) == Some(2) {
            // `panic!("no {name}")` has a hole, which a string without a `$` hasn't.
            let holes = self.text(self.span_n(1)).contains('{');
            let edit = self.edit(bang.start, bang.end, "");
            self.habit(match holes {
                true => d.with_note(
                    "values go in a string that starts with `$`: `panic($\"no {name}\")`",
                ),
                false => d.with_certain_fix("remove the `!`", vec![edit]),
            });
            let args = self.args()?;
            let callee = Expr {
                kind: ExprKind::Name(Ident { name, span: start }),
                span: start,
            };
            return Ok(self.mk(
                ExprKind::Call {
                    callee: Box::new(callee),
                    args,
                },
                start,
            ));
        }
        if !self.at(P::LParen) {
            self.skip_brackets();
            self.habit(d);
            return Ok(self.unknown_of(head, Vec::new(), start));
        }
        let first = self.span_n(1);
        let args = self.args()?;
        let call = match name.as_str() {
            "println" | "eprintln" => Some(("Console.Print(", ")")),
            "print" | "eprint" => Some(("Console.Write(", ")")),
            "format" => Some(("", "")),
            _ => None,
        };
        if let Some((open, close)) = call {
            d = d.with_note("a line is printed with `Console.Print($\"n is {n}\")`");
            let string = match args.first() {
                Some(a) if matches!(a.value.kind, ExprKind::Lit(Lit::Str(_))) => {
                    self.filled(first, &args[1..])
                }
                _ => None,
            };
            if let Some(s) = string {
                let end = self.prev_end();
                let edit = self.edit(start.start, end, format!("{open}{s}{close}"));
                // `{:?}` puts a string in quotes, and `eprintln!` writes where errors go.
                let same = !name.starts_with('e') && !self.text(first).contains(":?");
                d = match same {
                    true => d.with_certain_fix("write it as Cairn does", vec![edit]),
                    false => d.with_fix("write it as Cairn does", vec![edit]),
                };
            }
        }
        self.habit(d);
        let parts = args.into_iter().map(|a| a.value).collect();
        Ok(self.unknown_of(head, parts, start))
    }

    /// `"n is {}"` with its arguments put in its holes: `$"n is {n}"`. `None` where a hole
    /// has anything in it but a name, or an argument isn't one that fits on the line.
    fn filled(&self, string: Span, args: &[Arg]) -> Option<String> {
        let text = self.text(string);
        if text.contains("{{") || text.contains("}}") || text.starts_with("\"\"\"") {
            return None;
        }
        if !text.contains('{') {
            return args.is_empty().then(|| text.to_string());
        }
        let mut out = String::from("$");
        let mut rest = text;
        let mut args = args.iter();
        while let Some(i) = rest.find('{') {
            let end = i + rest[i..].find('}')?;
            out.push_str(&rest[..=i]);
            let inside = &rest[i + 1..end];
            if inside.is_empty() || inside == ":?" {
                let a = args.next()?;
                if a.name.is_some() || !simple(&a.value) {
                    return None;
                }
                out.push_str(self.text(a.value.span));
            } else if inside.chars().all(|c| c.is_alphanumeric() || c == '_') {
                out.push_str(inside);
            } else {
                return None;
            }
            rest = &rest[end..];
        }
        out.push_str(rest);
        args.next().is_none().then_some(out)
    }

    /// `Point(x = 1)`, Python's name for an argument, at the name.
    pub(in super::super) fn label_by_equals(&mut self) -> Option<Ident> {
        if !self.is_name(0) || !self.punct(1, P::Eq) {
            return None;
        }
        let name = self.ident().ok()?;
        let at = self.bump().span;
        let edit = self.edit(name.span.end, self.span().start, ": ");
        self.habit(
            Diagnostic::error("C0130", "an argument is named with `:`", at)
                .with_label("as in `Point(X: 1)`")
                .with_fix("write `:`", vec![edit]),
        );
        Some(name)
    }

    /// `Point::new`, `Color::Red`: Rust's and C++'s `::`, never two `:` of Cairn's.
    pub(in super::super) fn at_path(&self) -> bool {
        self.punct(0, P::Colon) && self.glued(0) && self.punct(1, P::Colon) && self.is_name(2)
    }

    /// Takes a `.`, or the `::` in its place, which is said.
    pub(in super::super) fn dot(&mut self) {
        if self.eat(P::Dot) {
            return;
        }
        let at = self.take(2);
        self.habit(
            Diagnostic::error("C0130", "Cairn has no `::`", at)
                .with_label("a name in another is after a `.`")
                .with_certain_fix("use `.`", vec![self.edit(at.start, at.end, ".")]),
        );
    }

    /// `[x * 2 for x in xs if x > 1]`, at the `for`: Python's list, made by `Where` and
    /// `Select`.
    #[inline(never)]
    pub(in super::super) fn comprehension(&mut self, start: Span, item: Expr) -> PResult<Expr> {
        let at = self.bump().span;
        let pat = self.pattern()?;
        self.expect_kw(Kw::In)?;
        let list = self.with_colon(false, |p| p.coalesce())?;
        let test = if self.at_kw(Kw::If) {
            self.bump();
            Some(self.with_colon(false, |p| p.coalesce())?)
        } else {
            None
        };
        self.expect(P::RBracket)?;
        let d = Diagnostic::error("C0130", "Cairn has no `for` in a list", at)
            .with_label("Python's")
            .with_note("a list is made from another: `xs.Where(x => x > 1).Select(x => x * 2)`");
        let PatternKind::Name(name) = pat.kind else {
            self.habit(d);
            return Ok(self.unknown_of(at, vec![list], start));
        };
        let mut written = self.text(list.span).to_string();
        if !simple(&list) {
            written = format!("({written})");
        }
        let mut made = list;
        // Python tests an item and changes it before it takes the next; `Where` tests them
        // all first, which shows where the two do more than work something out.
        let acts = |e: &Expr| may_act(self.text(e.span));
        let ordered = test.as_ref().is_some_and(acts) && acts(&item);
        let same = matches!(&item.kind, ExprKind::Name(n) if n.name == name.name);
        // `[x for x in xs]` is a copy, and `xs` alone the list itself.
        let copy = same && test.is_none();
        let steps = [("Where", test), ("Select", (!same || copy).then_some(item))];
        for (method, body) in steps {
            let Some(body) = body else { continue };
            written.push_str(&format!(
                ".{method}({} => {})",
                name.name,
                self.text(body.span)
            ));
            let span = body.span;
            let lambda = Expr {
                kind: ExprKind::Lambda {
                    params: vec![untyped(name.clone(), name.span)],
                    body: Box::new(body),
                },
                span,
            };
            made = self.mk(
                ExprKind::Call {
                    callee: Box::new(Expr {
                        kind: ExprKind::Field {
                            base: Box::new(made),
                            name: Ident {
                                name: method.into(),
                                span: at,
                            },
                        },
                        span: at,
                    }),
                    args: vec![Arg {
                        name: None,
                        value: lambda,
                    }],
                },
                start,
            );
        }
        let edit = self.edit(start.start, self.prev_end(), written);
        self.habit(match ordered {
            true => d.with_fix("use `Where` and `Select`", vec![edit]),
            false => d.with_certain_fix("use `Where` and `Select`", vec![edit]),
        });
        Ok(made)
    }

    /// `int.TryParse(text, out var n)`, whose arguments start at this `(`: is it one?
    pub(in super::super) fn at_try_parse(&self, callee: &Expr) -> bool {
        matches!(&callee.kind, ExprKind::Field { name, .. } if name.name == "TryParse")
            && self.close_of(0).is_some_and(|close| {
                close >= 4 && self.is_name(close - 1) && {
                    self.word(close - 2, "out") || self.word(close - 3, "out")
                }
            })
    }

    #[inline(never)]
    pub(in super::super) fn try_parse(&mut self, start: Span, callee: Expr) -> PResult<Expr> {
        let ExprKind::Field { base, mut name } = callee.kind else {
            return Err(());
        };
        let at = name.span;
        let from = self.toks.partition_point(|t| t.span.start < start.start);
        let not = from > 0 && self.punct_at(from - 1, P::Bang);
        self.expect(P::LParen)?;
        let text = self.with_colon(false, |p| p.expr())?;
        let comma = self.expect(P::Comma)?;
        self.bump();
        if self.at_kw(Kw::Var) || self.is_name(1) {
            self.bump();
        }
        let binder = self.ident()?;
        let close = self.expect(P::RParen)?;
        let mut edits = vec![
            self.edit(at.start, at.end, "Parse"),
            self.edit(
                comma.start,
                close.end,
                format!(") is Some({})", binder.name),
            ),
        ];
        // `is` holds looser than `!`.
        if not {
            edits.insert(0, self.edit(start.start, start.start, "("));
            edits.push(self.edit(close.end, close.end, ")"));
        }
        // Never certain: C#'s reads `" 5 "` too, and gives the name a value either way.
        self.habit(
            Diagnostic::error("C0130", "Cairn has no `TryParse`", at)
                .with_label("`Parse` gives an `Option`, and nothing is passed to be filled in")
                .with_note("where it has to be a number: `let Some(n) = int.Parse(text) else { return ...; };`")
                .with_note("`Parse` takes no spaces round the number: `text.Trim()` takes them off")
                .with_fix("test what `Parse` gives", edits),
        );
        name.name = "Parse".into();
        let span = Span {
            start: start.start,
            end: comma.start,
        };
        let call = Expr {
            kind: ExprKind::Call {
                callee: Box::new(Expr {
                    kind: ExprKind::Field { base, name },
                    span,
                }),
                args: vec![Arg {
                    name: None,
                    value: text,
                }],
            },
            span,
        };
        let some = binder.span;
        let pat = Pattern {
            kind: PatternKind::Case {
                path: Path {
                    segments: vec![Ident {
                        name: "Some".into(),
                        span: some,
                    }],
                    span: some,
                },
                args: Some(vec![Pattern {
                    span: some,
                    kind: PatternKind::Name(binder),
                }]),
            },
            span: some,
        };
        Ok(self.mk(
            ExprKind::Is {
                expr: Box::new(call),
                pat,
            },
            start,
        ))
    }

    /// `{ x: 1, y: 2 }`, a JavaScript object: no block starts with a name and a `:`.
    pub(in super::super) fn at_object(&self) -> bool {
        self.punct(0, P::LBrace)
            && self.punct(2, P::Colon)
            && matches!(self.peek_n(1), TokenKind::Ident(_) | TokenKind::Str { .. })
    }

    #[inline(never)]
    pub(in super::super) fn object(&mut self, start: Span) -> PResult<Expr> {
        let quoted = matches!(self.peek_n(1), TokenKind::Str { .. });
        self.skip_balanced();
        let whole = self.since(start);
        let mut d = Diagnostic::error("C0130", "Cairn has no `{ name: value }`", start)
            .with_label("a value in braces is a block")
            .with_note("declare a record and call it, `record Point(int X, int Y);` and `Point(X: 1, Y: 2)`, or write a map: `[\"x\": 1, \"y\": 2]`");
        if quoted {
            let edits = vec![
                self.edit(start.start, start.end, "["),
                self.edit(whole.end - 1, whole.end, "]"),
            ];
            d = d.with_fix("write a map", edits);
        }
        self.habit(d);
        Ok(self.unknown_of(whole, Vec::new(), start))
    }

    /// `(a: int, b: int): int => a + b`, TypeScript's: a parameter's type comes first.
    pub(in super::super) fn at_named_params(&self) -> bool {
        self.punct(0, P::LParen) && self.is_name(1) && self.punct(2, P::Colon)
    }

    #[inline(never)]
    pub(in super::super) fn named_lambda(&mut self, start: Span) -> PResult<Expr> {
        self.doubtful = false;
        let list = self.foreign_params();
        let close = self.prev_end();
        let mut edits = list.edits;
        if self.eat(P::Colon) {
            let ty = self.ty()?;
            edits.push(self.edit(close, ty.span.end, ""));
        }
        let d = Diagnostic::error("C0130", TYPE_FIRST, self.span_of_first(start))
            .with_label("written `int x`, not `x: int`");
        let d = match list.typed {
            true => self.typed_fix(d, "put the types first", edits),
            false => d,
        };
        self.habit(d);
        if !self.lambda_arrow() {
            self.error_expected("`=>`");
            return Err(());
        }
        let body = self.expr()?;
        Ok(self.mk(
            ExprKind::Lambda {
                params: list.params,
                body: Box::new(body),
            },
            start,
        ))
    }

    /// The name after the bracket at `open`.
    fn span_of_first(&self, open: Span) -> Span {
        let i = self.toks.partition_point(|t| t.span.start <= open.start);
        self.toks[i.min(self.toks.len() - 1)].span
    }

    /// `yield return x;` and `yield break;`, C#'s, after the `yield`.
    pub(in super::super) fn yield_word(&mut self, start: Span) -> Option<PResult<Expr>> {
        let gives = self.at_kw(Kw::Return);
        if !gives && !(self.at_kw(Kw::Break) && self.punct(1, P::Semi)) {
            return None;
        }
        let word = self.bump().span;
        let d = Diagnostic::error(
            "C0130",
            format!("Cairn has no `yield {}`", self.text(word)),
            word,
        );
        if gives {
            let gone = self.edit(word.start, self.span().start, "");
            self.habit(
                d.with_label("`yield x;` gives an item")
                    .with_certain_fix("remove `return`", vec![gone]),
            );
            return Some(
                self.expr()
                    .map(|e| self.mk(ExprKind::Yield(Box::new(e)), start)),
            );
        }
        self.habit(
            d.with_label("a stream ends at a `return;`")
                .with_certain_fix(
                    "use `return`",
                    vec![self.edit(start.start, word.end, "return")],
                ),
        );
        Some(Ok(self.mk(ExprKind::Return(None), start)))
    }

    /// `$"{x > 2 ? "a" : "b"}"`: the lexer took what is after the `:` for a format. Where the
    /// hole holds a `? :`, it is the whole of it, up to its `}`.
    pub(in super::super) fn ternary_in_hole(
        &self,
        span: Span,
        format: Option<String>,
    ) -> (Span, Option<String>) {
        if format.is_none() || !self.text(span).contains('?') {
            return (span, format);
        }
        let (toks, _) = lex_range(
            self.src,
            (span.start - self.base) as usize,
            (span.end - self.base) as usize,
            self.base,
        );
        // A `?` and a value right after it, which no hole with a format has.
        let ternary = toks.windows(2).any(|t| {
            t[0].kind == TokenKind::Punct(P::Question)
                && (matches!(
                    t[1].kind,
                    TokenKind::Ident(_)
                        | TokenKind::Int { .. }
                        | TokenKind::Float { .. }
                        | TokenKind::Str { .. }
                        | TokenKind::Kw(Kw::True | Kw::False | Kw::This)
                ))
        });
        let rest = &self.src[(span.end - self.base) as usize..];
        match rest.find(['}', '\n']) {
            Some(i) if ternary => (
                Span {
                    start: span.start,
                    end: span.end + i as u32,
                },
                None,
            ),
            _ => (span, format),
        }
    }

    /// After a type and a name: is the type an `ok?` that a `? :` starts with? At the `(` of
    /// `ok ? Go() : Stop()`.
    pub(in super::super) fn after_question(&self) -> bool {
        self.pos >= 2
            && self.punct_at(self.pos - 2, P::Question)
            && self
                .close_of(0)
                .is_some_and(|close| self.punct(close + 1, P::Colon))
    }

    /// `int[]`, at the `[`: no type of Cairn's goes on with one, and no value is `x[]`.
    pub(in super::super) fn at_array(&self) -> bool {
        self.punct(0, P::LBracket) && self.punct(1, P::RBracket)
    }

    pub(in super::super) fn array(&mut self, ty: Type, start: Span) -> Type {
        let at = self.take(2);
        let written = crate::syntax::outline::type_str(&ty);
        let edits = vec![
            self.edit(start.start, start.start, "List<"),
            self.edit(at.start, at.end, ">"),
        ];
        self.habit(
            Diagnostic::error("C0130", "Cairn has no `[]` types", at)
                .with_label(format!("a list is `List<{written}>`"))
                .with_certain_fix(format!("use `List<{written}>`"), edits),
        );
        let span = self.since(start);
        Type {
            kind: TypeKind::Named {
                path: Path {
                    segments: vec![Ident {
                        name: "List".into(),
                        span: at,
                    }],
                    span: at,
                },
                args: vec![ty],
                uses: Vec::new(),
            },
            span,
        }
    }

    // ---------------------------------------------------------------- patterns

    /// `Circle c`, C#'s, right after the name: a name for the whole of it.
    pub(in super::super) fn type_pattern(&mut self, path: &Path) -> Option<Pattern> {
        let TokenKind::Ident(binder) = self.peek().clone() else {
            return None;
        };
        let last = path.segments.last()?;
        let gap = Span {
            start: path.span.end,
            end: self.span().start,
        };
        if !last.name.starts_with(|c: char| c.is_ascii_uppercase())
            || !binder.starts_with(|c: char| c.is_ascii_lowercase())
            || matches!(binder.as_str(), "of" | "and" | "or" | "not" | "switch")
            || self.text(gap).contains('\n')
        {
            return None;
        }
        let span = self.bump().span;
        let whole = Span {
            start: path.span.start,
            end: span.end,
        };
        self.habit(
            Diagnostic::error("C0130", "a pattern takes a value apart, and doesn't name it whole", whole)
                .with_label(format!("write what is inside: `{}(x)`", last.name))
                .with_note("the cases of an enum are told apart by a pattern; what implements an interface isn't"),
        );
        Some(Pattern {
            kind: PatternKind::Name(Ident { name: binder, span }),
            span: whole,
        })
    }

    /// `1 | 2 => ...`, `1 or 2 => ...`: at what follows a pattern. An arm has one pattern, so
    /// each has an arm of its own.
    pub(in super::super) fn or_patterns(&mut self) -> PResult<Vec<Pattern>> {
        let mut more = Vec::new();
        while self.at(P::Pipe) || (self.word(0, "or") && self.value_at(1)) {
            let at = self.bump().span;
            more.push(self.pattern()?);
            self.habit(
                Diagnostic::error("C0130", "an arm of a `match` has one pattern", at)
                    .with_label("write an arm for each")
                    .with_note("or test for them all: `n when n == 1 || n == 2 => ...`"),
            );
        }
        Ok(more)
    }
}
