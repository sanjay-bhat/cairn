//! Habits in a function's declaration (C0130): `function f(a) { }`, `fn f(a: int) -> int`,
//! `def f(a):`, `async Task<int> F()`, and parameters with the type after the name.

use super::*;

/// A parameter list as another language writes it.
pub(super) struct ParamList {
    pub(super) params: Vec<Param>,
    /// What puts it in Cairn's order, if every parameter says its type.
    pub(super) edits: Vec<Edit>,
    pub(super) typed: bool,
    /// Whether every parameter was understood. Where one wasn't, what it names is unknown,
    /// and the body that uses it can't be read.
    whole: bool,
}

const FN_WORDS: &[&str] = &["function", "func", "fn", "fun", "def"];

impl Parser<'_> {
    // ---------------------------------------------------------------- functions

    /// `function f(a) {`, `fn f(a: int) -> int {`, `def f(a):`: a word, a name and a list no
    /// function of Cairn's has. `function F(Foo a) { }` returns a type called `function`, and
    /// the checker says of that one that there is no such type.
    pub(in super::super) fn at_foreign_fn(&self) -> bool {
        let TokenKind::Ident(word) = self.peek() else {
            return false;
        };
        if !FN_WORDS.contains(&word.as_str()) || !self.is_name(1) {
            return false;
        }
        let mut open = 2;
        if self.punct(2, P::Lt) {
            while !self.punct(open, P::LParen) {
                if open > LOOK || *self.peek_n(open) == TokenKind::Eof {
                    return false;
                }
                open += 1;
            }
        }
        self.punct(open, P::LParen)
            && (self.foreign_list_at(open) || (open == 2 && self.gives_nothing()))
    }

    /// `function f() { Go(); }`, whose list says nothing: a body that reaches its end with no
    /// value can't be a function's that gives a type called `function`.
    fn gives_nothing(&self) -> bool {
        if !self.punct(3, P::RParen) || !self.punct(4, P::LBrace) {
            return false;
        }
        let Some(close) = self.close_of(4) else {
            return false;
        };
        let ends = close == 5
            || matches!(
                self.peek_n(close - 1),
                TokenKind::Punct(P::Semi | P::RBrace)
            );
        ends && (5..close).all(|n| match self.peek_n(n) {
            TokenKind::Ident(w) => w != "panic" && w != "todo",
            TokenKind::Kw(Kw::Return) => self.punct(n + 1, P::Semi),
            TokenKind::Kw(k) => !matches!(k, Kw::While | Kw::For | Kw::Yield | Kw::Match),
            _ => true,
        })
    }

    /// `add(a: number): number {` in a class: a method with its type last.
    pub(in super::super) fn at_typed_last(&self) -> bool {
        self.is_name(0)
            && self.punct(1, P::LParen)
            && self.close_of(1).is_some_and(|close| {
                // `P(int x) : base(x)` is C#'s constructor.
                (self.punct(close + 1, P::Colon) || self.thin_arrow(close + 1))
                    && !self.punct(close + 3, P::LParen)
                    && (self.punct(2, P::RParen) || self.foreign_list_at(1))
            })
    }

    /// Is the list that opens at token `open` another language's, by its first parameter or
    /// by what comes after it?
    pub(super) fn foreign_list_at(&self, open: usize) -> bool {
        let first = matches!(
            (self.peek_n(open + 1), self.peek_n(open + 2)),
            (
                TokenKind::Ident(_),
                TokenKind::Punct(P::Comma | P::RParen | P::Colon | P::Eq)
            ) | (
                TokenKind::Punct(P::Amp | P::Star | P::DotDot | P::LBrace),
                _
            )
        ) || (self.is_name(open + 1)
            && self.punct(open + 2, P::Question)
            && self.punct(open + 3, P::Colon))
            || (self.word(open + 1, "mut") && self.is_name(open + 2))
            || (open >= 2
                && self.word(open - 2, "func")
                && self.is_name(open + 1)
                && matches!(self.peek_n(open + 2), TokenKind::Ident(t)
                    if matches!(t.as_str(), "int" | "string" | "bool" | "float64" | "int64")));
        first
            || self
                .close_of(open)
                .is_some_and(|close| self.punct(close + 1, P::Colon) || self.thin_arrow(close + 1))
    }

    #[inline(never)]
    pub(in super::super) fn foreign_fn(&mut self, is_async: bool) -> PResult<FnDecl> {
        let start = self.span();
        let word = match self.is_name(1) {
            true => Some(self.bump().span),
            false => None,
        };
        let keyword = word.map_or(String::new(), |w| self.text(w).to_string());
        let name = self.ident()?;
        let generics = match self.attempt(|p| p.generics()) {
            Some(g) => g,
            None => self.bounded_generics(),
        };
        let bounds = generics.is_empty() && !self.at(P::LParen);
        self.doubtful = false;
        let list = self.foreign_params();
        let close = self.prev_end();
        let mut edits = list.edits;
        let mut typed = list.typed && !bounds;
        let python = |p: &Self| keyword == "def" && p.at(P::Colon);
        let mut ret = None;
        if !python(self) && (self.at(P::Colon) || self.thin_arrow(0)) {
            self.take(if self.at(P::Colon) { 1 } else { 2 });
            match self.attempt(|p| p.foreign_ty()) {
                Some(ty) if matches!(ty.kind, TypeKind::Unknown) => typed = false,
                Some(ty) => {
                    edits.push(self.edit(close, ty.span.end, ""));
                    // `Promise<number>`, which `async` says.
                    ret = Some(match ty.kind {
                        TypeKind::Named { path, mut args, .. }
                            if is_async && args.len() == 1 && path.to_string() == "Task" =>
                        {
                            args.remove(0)
                        }
                        kind => Type { kind, ..ty },
                    });
                }
                None => typed = false,
            }
        }
        // Go's, with nothing before it.
        if keyword == "func" && ret.is_none() && self.is_name(0) {
            if let Some(ty) = self.attempt(|p| p.foreign_ty()) {
                edits.push(self.edit(close, ty.span.end, ""));
                ret = Some(ty);
            }
        }
        let doubt = std::mem::take(&mut self.doubtful);
        let shown = |p: &Param| match &p.ty {
            Some(t) if !matches!(t.kind, TypeKind::Unknown) => {
                format!("{} {}", crate::syntax::outline::type_str(t), p.name.name)
            }
            _ => format!("int {}", p.name.name),
        };
        let body_at = self.pos;
        // `area(): number;`, an interface's.
        let bodyless = word.is_none() && self.eat(P::Semi);
        let mut body = if bodyless {
            self.unread_body(start)
        } else if python(self) {
            typed = false;
            self.skip_indented(start);
            self.unread_body(start)
        } else if self.at(P::LBrace) && list.whole {
            FnBody::Block(self.block()?)
        } else if self.eat(P::FatArrow) || self.eat(P::Eq) {
            typed = false;
            let e = self.expr()?;
            self.semi();
            FnBody::Expr(e)
        } else {
            typed = false;
            while !matches!(
                self.peek(),
                TokenKind::Eof | TokenKind::Punct(P::LBrace | P::Semi | P::RBrace)
            ) {
                self.bump();
            }
            if self.at(P::LBrace) {
                self.skip_balanced();
            } else {
                self.eat(P::Semi);
            }
            self.unread_body(start)
        };
        // A function with nothing said of its result gives nothing, unless it returns.
        let gives = self.toks[body_at..self.pos].windows(2).any(|t| {
            t[0].kind == TokenKind::Kw(Kw::Return) && t[1].kind != TokenKind::Punct(P::Semi)
        });
        let unsaid = ret.is_none();
        if unsaid && typed && !gives {
            ret = Some(named_type("void", start));
        }
        // `a + b` last in a block is its value in Rust, and nothing's in Cairn.
        if let FnBody::Block(b) = &mut body {
            if let Some(tail) = b.tail.take() {
                let nothing = matches!(
                    ret.as_ref().map(|t| &t.kind),
                    Some(TypeKind::Named { path, .. }) if path.segments[0].name == "void"
                );
                if nothing || tail.kind.is_block_like() {
                    b.tail = Some(tail);
                } else {
                    let span = tail.span;
                    edits.push(self.edit(span.start, span.start, "return "));
                    edits.push(self.edit(span.end, span.end, ";"));
                    b.stmts.push(Stmt {
                        kind: StmtKind::Expr {
                            expr: Expr {
                                kind: ExprKind::Return(Some(tail)),
                                span,
                            },
                            semi: true,
                        },
                        span,
                    });
                }
            }
        }
        let result = match &ret {
            Some(t) => crate::syntax::outline::type_str(t),
            None if gives || !typed => "int".into(),
            None => "void".into(),
        };
        let params: Vec<String> = list.params.iter().map(shown).collect();
        let example = format!("`{result} {}({})`", name.name, params.join(", "));
        let at = word.unwrap_or(name.span);
        let d = match word {
            Some(_) => Diagnostic::error("C0130", format!("Cairn has no `{keyword}`"), at)
                .with_label("a function starts with the type of what it returns"),
            None => Diagnostic::error("C0130", "a method's type comes before its name", at)
                .with_label("the types come first"),
        };
        let d = d.with_note(match ret.is_some() && list.typed {
            true => format!("written {example}"),
            false => "each type is written: `int Add(int a, int b) { ... }`".into(),
        });
        let fixable = typed && list.typed && ret.is_some();
        self.habit(match fixable {
            true => {
                edits.push(self.edit(start.start, name.span.start, format!("{result} ")));
                match doubt {
                    true => d.with_fix("write the types first", edits),
                    false => d.with_certain_fix("write the types first", edits),
                }
            }
            false => d,
        });
        Ok(FnDecl {
            is_async,
            ret: ret.unwrap_or(Type {
                kind: TypeKind::Unknown,
                span: at,
            }),
            name,
            generics,
            params: list.params,
            params_end: close,
            uses: Vec::new(),
            where_clauses: Vec::new(),
            body: (!bodyless).then_some(body),
        })
    }

    /// `P(int x) : base(x) { }`, C#'s constructor calling another, at the `:`.
    pub(in super::super) fn base_call(&mut self) {
        let calls = self.at(P::Colon)
            && self.punct(2, P::LParen)
            && (self.word(1, "base") || *self.peek_n(1) == TokenKind::Kw(Kw::This));
        if !calls {
            return;
        }
        let start = self.span();
        self.take(2);
        self.skip_brackets();
        let at = self.since(start);
        self.habit(
            Diagnostic::error("C0130", "a constructor calls no other", at)
                .with_label("a class has no base class, and one constructor")
                .with_note(
                    "set the fields in its body; another way to make one is a `static` function",
                ),
        );
    }

    /// The type of an `async` function, whose first token was `at`: `Task<User>`, which C#
    /// writes for what Cairn writes `User`. A function that gives a task it never waited for
    /// is valid, so what it returns has to say that this isn't one.
    pub(in super::super) fn async_type(&mut self, ty: Type, at: usize) -> Type {
        let TypeKind::Named { path, args, .. } = &ty.kind else {
            return ty;
        };
        if path.segments.len() != 1 || path.segments[0].name != "Task" || args.len() > 1 {
            return ty;
        }
        if !args.is_empty() {
            let known = match self.task_types.take() {
                Some(known) => known,
                None => self.find_task_types(),
            };
            let habit = known.contains(&at);
            self.task_types = Some(known);
            if !habit {
                return ty;
            }
        }
        let inner = args
            .first()
            .cloned()
            .unwrap_or_else(|| named_type("void", ty.span));
        let written = match args.first() {
            Some(t) => self.text(t.span).to_string(),
            None => "void".into(),
        };
        self.habit(
            Diagnostic::error(
                "C0130",
                "an `async` function's type is what it gives",
                ty.span,
            )
            .with_label("`async` already says that it is a task")
            .with_certain_fix(
                format!("write `{written}`"),
                vec![self.edit(ty.span.start, ty.span.end, written)],
            ),
        );
        inner
    }

    /// Finds the `async Task<T> F() { ... }`s that return a `T`: a value that is plainly no
    /// task, or what they awaited, where that is plainly no task either. One pass.
    fn find_task_types(&self) -> std::collections::HashSet<usize> {
        let word = |i: usize, w: &str| matches!(self.toks.get(i).map(|t| &t.kind), Some(TokenKind::Ident(n)) if n == w);
        let kw = |i: usize, k: Kw| self.toks.get(i).is_some_and(|t| t.kind == TokenKind::Kw(k));
        let mut found = std::collections::HashSet::new();
        // Those that return only what they awaited, with its first name.
        let mut waiting: Vec<(usize, &str)> = Vec::new();
        // This file's `async` functions whose type isn't written as a task.
        let mut plain: std::collections::HashSet<&str> = ["Http", "Time"].into();
        for at in 0..self.toks.len() {
            if !kw(at, Kw::Async) {
                continue;
            }
            let task = word(at + 1, "Task") && self.punct_at(at + 2, P::Lt);
            // The name is right before the first bracket.
            let Some(open) =
                (at..(at + LOOK).min(self.toks.len())).find(|i| self.punct_at(*i, P::LParen))
            else {
                continue;
            };
            if !task {
                if let TokenKind::Ident(name) = &self.toks[open - 1].kind {
                    plain.insert(name);
                }
                continue;
            }
            let Some(close) = self.closes(open) else {
                continue;
            };
            // What it gives: after its `=>`, or after each `return` that isn't a lambda's.
            let mut i = close + 1;
            while i < close + LOOK
                && !self.punct_at(i, P::LBrace)
                && !self.punct_at(i, P::FatArrow)
                && !self.punct_at(i, P::Semi)
            {
                i += 1;
            }
            let mut gives = Vec::new();
            if self.punct_at(i, P::FatArrow) {
                gives.push(i + 1);
            } else if self.punct_at(i, P::LBrace) {
                let mut depth = 0usize;
                let mut lambda = None;
                while i < self.toks.len() {
                    if self.punct_at(i, P::LBrace) {
                        depth += 1;
                        if lambda.is_none() && self.punct_at(i - 1, P::FatArrow) {
                            lambda = Some(depth);
                        }
                    } else if self.punct_at(i, P::RBrace) {
                        if lambda == Some(depth) {
                            lambda = None;
                        }
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    } else if lambda.is_none() && kw(i, Kw::Return) {
                        gives.push(i + 1);
                    } else if kw(i, Kw::Async) {
                        // One inside it, whose `return`s are its own: not worth telling apart.
                        gives.clear();
                        break;
                    }
                    i += 1;
                }
            }
            for g in gives {
                let kind = self.toks.get(g).map(|t| &t.kind);
                let value = match kind {
                    Some(
                        TokenKind::Int { .. } | TokenKind::Float { .. } | TokenKind::Str { .. },
                    )
                    | Some(TokenKind::Kw(Kw::True | Kw::False))
                    | Some(TokenKind::Punct(P::LBracket | P::Minus | P::Bang)) => true,
                    Some(TokenKind::Ident(n)) => {
                        matches!(n.as_str(), "None" | "Some" | "Ok" | "Err" | "new" | "null")
                    }
                    _ => false,
                };
                if value {
                    found.insert(at + 1);
                } else if kw(g, Kw::Await) {
                    if let Some(TokenKind::Ident(n)) = self.toks.get(g + 1).map(|t| &t.kind) {
                        waiting.push((at + 1, n));
                    }
                }
            }
        }
        // One is enough to know whose way of writing this file has.
        let habit = !found.is_empty();
        found.extend(
            waiting
                .into_iter()
                .filter(|(_, n)| habit || plain.contains(n))
                .map(|(at, _)| at),
        );
        found
    }

    /// A body that was skipped: to the checker it never ends.
    fn unread_body(&self, at: Span) -> FnBody {
        FnBody::Block(Block {
            stmts: vec![Stmt {
                kind: StmtKind::Expr {
                    expr: self.never(at),
                    semi: true,
                },
                span: at,
            }],
            tail: None,
            span: self.since(at),
        })
    }

    /// `<T: Ord, U extends Foo>`: the names, with what bounds them passed over.
    fn bounded_generics(&mut self) -> Vec<GenericParam> {
        let mut out = Vec::new();
        let mut depth = 0usize;
        while !matches!(self.peek(), TokenKind::Eof | TokenKind::Punct(P::LParen)) {
            let opens = self.at(P::Lt) || (depth == 1 && self.at(P::Comma));
            if self.at(P::Lt) {
                depth += 1;
            } else if self.at(P::Gt) {
                depth = depth.saturating_sub(1);
            }
            self.bump();
            if opens && depth == 1 && out.len() < MAX_GENERICS {
                if let TokenKind::Ident(name) = self.peek().clone() {
                    let span = self.span();
                    out.push(GenericParam {
                        name: Ident { name, span },
                    });
                }
            }
        }
        out
    }

    /// `(a, b)`, `(a: int, b?: string = "x")`, `(&self, x: &str)`, from the `(` to past the
    /// `)`. Never fails: what it can't read is passed over.
    pub(super) fn foreign_params(&mut self) -> ParamList {
        let mut list = ParamList {
            params: Vec::new(),
            edits: Vec::new(),
            typed: true,
            whole: true,
        };
        let open = self.pos;
        let read = self.attempt(|p| {
            p.expect(P::LParen)?;
            while !p.at(P::RParen) {
                p.foreign_param(&mut list)?;
                if !p.eat(P::Comma) {
                    break;
                }
            }
            p.expect(P::RParen)?;
            Ok(())
        });
        if read.is_none() {
            list.whole = false;
            list.typed = false;
            list.edits.clear();
            self.pos = open;
            if self.at(P::LParen) {
                self.skip_brackets();
            }
        }
        list
    }

    fn foreign_param(&mut self, list: &mut ParamList) -> PResult<()> {
        let start = self.span();
        // `&self`, `&mut self`, `self`: the method's own object.
        while self.at(P::Amp) || (self.word(0, "mut") && self.is_name(1)) {
            self.bump();
        }
        if self.word(0, "self") && !self.punct(1, P::Colon) {
            self.bump();
            let end = if self.at(P::Comma) {
                self.span_n(1).start
            } else {
                self.prev_end()
            };
            list.edits.push(self.edit(start.start, end, ""));
            return Ok(());
        }
        // Go's `a int`: a name, and a type no parameter is called.
        let go = self.is_name(0)
            && matches!(self.peek_n(1), TokenKind::Ident(t)
                if matches!(t.as_str(), "int" | "string" | "bool" | "float64" | "int64" | "byte"));
        let cairns = !go
            && self.is_name(0)
            && !matches!(
                self.peek_n(1),
                TokenKind::Punct(P::Colon | P::Comma | P::RParen | P::Eq)
            )
            && !(self.punct(1, P::Question) && self.punct(2, P::Colon));
        if cairns {
            let param = self.param()?;
            list.params.push(param);
            return Ok(());
        }
        let name = self.ident()?;
        let maybe = self.eat(P::Question);
        let ty = if self.eat(P::Colon) || go {
            let ty = self.foreign_ty()?;
            list.typed &= !matches!(ty.kind, TypeKind::Unknown);
            let written = crate::syntax::outline::type_str(&ty);
            let q = if maybe { "?" } else { "" };
            // `b?: int` may be left out of a call.
            let zero = match maybe && !self.at(P::Eq) {
                true => " = None",
                false => "",
            };
            list.edits.push(self.edit(
                start.start,
                ty.span.end,
                format!("{written}{q} {}{zero}", name.name),
            ));
            match maybe {
                true => Type {
                    span: ty.span,
                    kind: TypeKind::Optional(Box::new(ty)),
                },
                false => ty,
            }
        } else {
            list.typed = false;
            Type {
                kind: TypeKind::Unknown,
                span: name.span,
            }
        };
        let default = if self.eat(P::Eq) {
            Some(self.expr()?)
        } else {
            maybe.then(|| self.left_out(name.span))
        };
        list.params.push(Param {
            attrs: Vec::new(),
            doc: None,
            ty: Some(ty),
            name,
            default,
            span: self.since(start),
        });
        Ok(())
    }

    /// `int F(a: int, b)`: a parameter of an ordinary function written as another language
    /// writes one, at its name.
    pub(in super::super) fn at_foreign_param(&self) -> bool {
        self.is_name(0)
            && matches!(
                self.peek_n(1),
                TokenKind::Punct(P::Colon | P::Comma | P::RParen | P::Eq)
            )
            || (self.is_name(0) && self.at_name_first())
    }

    pub(in super::super) fn misplaced_param(&mut self) -> PResult<Param> {
        let mut list = ParamList {
            params: Vec::new(),
            edits: Vec::new(),
            typed: true,
            whole: true,
        };
        let at = self.span();
        self.doubtful = false;
        self.foreign_param(&mut list)?;
        let d = match list.typed {
            true => {
                let d = Diagnostic::error("C0130", TYPE_FIRST, at)
                    .with_label("written `int x`, not `x: int`");
                self.typed_fix(d, "put the type first", list.edits)
            }
            false => Diagnostic::error("C0130", "a parameter has no type", at)
                .with_label("written before its name, as in `int x`"),
        };
        self.habit(d);
        list.params.pop().ok_or(())
    }
}

/// The type called `name`, as if it had been written at `at`.
pub(super) fn named_type(name: &str, at: Span) -> Type {
    Type {
        kind: TypeKind::Named {
            path: Path {
                segments: vec![Ident {
                    name: name.into(),
                    span: at,
                }],
                span: at,
            },
            args: Vec::new(),
            uses: Vec::new(),
        },
        span: at,
    }
}
