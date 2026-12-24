//! Habits that are declarations (C0130): `function f(a) { }`, `import x from "y";`,
//! `struct P { int X; }`, `public int X { get; set; }`, `readonly int x;`.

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

/// What a declaration of fields came out as.
struct Fields {
    params: Vec<Param>,
    members: Vec<Item>,
    /// Whether the fields are all there is, so that they can be written as a record's.
    plain: bool,
}

const FN_WORDS: &[&str] = &["function", "func", "fn", "fun", "def"];

/// Words before a declaration that Cairn doesn't have, and what to know about each.
fn modifier(word: &str) -> Option<&'static str> {
    Some(match word {
        "readonly" | "final" => "a record's fields never change, and a class's can: what a class doesn't change needs no word",
        "const" => "a constant is a top-level `let`: `let Limit = 3;`",
        "virtual" | "override" | "abstract" | "sealed" | "open" => "a class has no subclasses: what types share is an `interface`",
        "protected" => "a class has no subclasses, so `private` or no word at all says who can use it",
        "internal" => "with no word, a declaration is its package's",
        "required" => "a constructor says what has to be given",
        "partial" => "an `extend` block adds members to a type from another place",
        "volatile" | "unsafe" | "inline" => "there is nothing to write in its place",
        "pub" | "export" => "what other packages can use is `public`",
        _ => return None,
    })
}

impl Parser<'_> {
    // ---------------------------------------------------------------- words before

    /// `readonly int x`, `pub fn f`, `export class C`: a word Cairn doesn't have, with a
    /// declaration after it. `readonly Foo;` is a field of a type called `readonly`.
    pub(in super::super) fn at_modifier(&mut self, in_type: bool) -> bool {
        let TokenKind::Ident(word) = self.peek() else {
            return false;
        };
        if modifier(word).is_none() {
            return false;
        }
        match self.peek_n(1) {
            TokenKind::Kw(k) => matches!(
                k,
                Kw::Public
                    | Kw::Private
                    | Kw::Static
                    | Kw::Async
                    | Kw::Class
                    | Kw::Record
                    | Kw::Enum
                    | Kw::Interface
                    | Kw::Extern
            ),
            TokenKind::Ident(_) | TokenKind::Punct(P::LParen) => {
                if self.at_struct(1) {
                    return true;
                }
                self.lookahead(|p| {
                    p.bump();
                    if p.at_modifier(in_type) {
                        return Ok(());
                    }
                    p.ty()?;
                    p.ident()?;
                    let ends = match p.peek() {
                        TokenKind::Punct(P::LParen | P::Lt) => true,
                        TokenKind::Punct(P::Eq | P::Semi | P::FatArrow | P::LBrace) => in_type,
                        _ => false,
                    };
                    match ends {
                        true => Ok(()),
                        false => Err(()),
                    }
                })
            }
            _ => false,
        }
    }

    /// Takes the word, and says whether it stood for `public`.
    pub(in super::super) fn take_modifier(&mut self) -> bool {
        let at = self.bump().span;
        let word = self.text(at).to_string();
        let public = matches!(word.as_str(), "pub" | "export");
        let d = Diagnostic::error("C0130", format!("Cairn has no `{word}`"), at)
            .with_label(modifier(&word).unwrap_or_default());
        let next = self.span().start;
        self.habit(match public {
            true => d.with_certain_fix(
                "use `public`",
                vec![self.edit(at.start, at.end, "public")],
            ),
            false => d.with_certain_fix("remove it", vec![self.edit(at.start, next, "")]),
        });
        public
    }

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
    fn foreign_list_at(&self, open: usize) -> bool {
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
            || (self.word(open + 1, "mut") && self.is_name(open + 2));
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
        let list = self.foreign_params();
        let close = self.prev_end();
        let mut edits = list.edits;
        let mut typed = list.typed && !bounds;
        let python = |p: &Self| keyword == "def" && p.at(P::Colon);
        let mut ret = None;
        if !python(self) && (self.at(P::Colon) || self.thin_arrow(0)) {
            self.take(if self.at(P::Colon) { 1 } else { 2 });
            match self.attempt(|p| p.ty()) {
                Some(ty) => {
                    edits.push(self.edit(close, ty.span.end, ""));
                    let mut renames = Vec::new();
                    let ty = self.cairn_type(ty, &mut renames);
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
            ret = Some(void_type(start));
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
                d.with_certain_fix("write the types first", edits)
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
                .with_note("set the fields in its body; another way to make one is a `static` function"),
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
        let inner = args.first().cloned().unwrap_or_else(|| void_type(ty.span));
        let written = match args.first() {
            Some(t) => self.text(t.span).to_string(),
            None => "void".into(),
        };
        self.habit(
            Diagnostic::error("C0130", "an `async` function's type is what it gives", ty.span)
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
        let word = |i: usize, w: &str| {
            matches!(self.toks.get(i).map(|t| &t.kind), Some(TokenKind::Ident(n)) if n == w)
        };
        let kw = |i: usize, k: Kw| {
            self.toks
                .get(i)
                .is_some_and(|t| t.kind == TokenKind::Kw(k))
        };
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
            let Some(open) = (at..(at + LOOK).min(self.toks.len()))
                .find(|i| self.punct_at(*i, P::LParen))
            else {
                continue;
            };
            if !task {
                if let TokenKind::Ident(name) = &self.toks[open - 1].kind {
                    plain.insert(name);
                }
                continue;
            }
            let Some(close) = self.closes(open) else { continue };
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
            let end = if self.at(P::Comma) { self.span_n(1).start } else { self.prev_end() };
            list.edits.push(self.edit(start.start, end, ""));
            return Ok(());
        }
        let cairns = self.is_name(0)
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
        let ty = if self.eat(P::Colon) {
            self.eat(P::Amp);
            let ty = self.ty()?;
            let mut unused = Vec::new();
            let ty = self.cairn_type(ty, &mut unused);
            let written = crate::syntax::outline::type_str(&ty);
            let q = if maybe { "?" } else { "" };
            list.edits.push(self.edit(
                start.start,
                ty.span.end,
                format!("{written}{q} {}", name.name),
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
            None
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
    }

    pub(in super::super) fn misplaced_param(&mut self) -> PResult<Param> {
        let mut list = ParamList {
            params: Vec::new(),
            edits: Vec::new(),
            typed: true,
            whole: true,
        };
        let at = self.span();
        self.foreign_param(&mut list)?;
        let d = match list.typed {
            true => Diagnostic::error("C0130", TYPE_FIRST, at)
                .with_label("written `int x`, not `x: int`")
                .with_certain_fix("put the type first", list.edits),
            false => Diagnostic::error("C0130", "a parameter has no type", at)
                .with_label("written before its name, as in `int x`"),
        };
        self.habit(d);
        list.params.pop().ok_or(())
    }

    // ---------------------------------------------------------------- types

    /// A type with other languages' names for Cairn's changed to Cairn's, inside a
    /// declaration that is another language's anyway, so that one fix changes both.
    pub(super) fn cairn_type(&self, ty: Type, renamed: &mut Vec<Span>) -> Type {
        let span = ty.span;
        let kind = match ty.kind {
            TypeKind::Named {
                mut path,
                args,
                uses,
            } => {
                let args = args
                    .into_iter()
                    .map(|t| self.cairn_type(t, renamed))
                    .collect();
                let cairn = type_name(&path.to_string());
                if let ([one], Some((cairn, _))) = (path.segments.as_mut_slice(), cairn) {
                    renamed.push(one.span);
                    one.name = cairn.to_string();
                }
                TypeKind::Named { path, args, uses }
            }
            TypeKind::Tuple(ts) => TypeKind::Tuple(
                ts.into_iter()
                    .map(|t| self.cairn_type(t, renamed))
                    .collect(),
            ),
            TypeKind::Optional(t) => {
                TypeKind::Optional(Box::new(self.cairn_type(*t, renamed)))
            }
            TypeKind::Unknown => TypeKind::Unknown,
        };
        Type { kind, span }
    }

    /// `struct P {`, at token `n`. `struct P(int x) { }` is a function returning a `struct`,
    /// a name a program may have given a type.
    pub(in super::super) fn at_struct(&self, n: usize) -> bool {
        if !self.word(n, "struct") || !self.is_name(n + 1) {
            return false;
        }
        let mut i = n + 2;
        if self.punct(i, P::Lt) {
            while !self.punct(i, P::Gt) {
                if i > n + LOOK || *self.peek_n(i) == TokenKind::Eof {
                    return false;
                }
                i += 1;
            }
            i += 1;
        }
        self.punct(i, P::LBrace) || self.punct(i, P::Colon)
    }

    /// `interface User { name: string; }`, TypeScript's: a record.
    pub(in super::super) fn at_shape(&self) -> bool {
        self.is_name(1)
            && self.punct(2, P::LBrace)
            && self.is_name(3)
            && (self.punct(4, P::Colon) || (self.punct(4, P::Question) && self.punct(5, P::Colon)))
    }

    /// `struct P { int X; }`, `record P { ... }`, `interface P { x: number }`: a record whose
    /// fields are in braces, at its word.
    #[inline(never)]
    pub(in super::super) fn fields_in_braces(&mut self) -> PResult<ItemKind> {
        let word = self.bump().span;
        let name = self.ident()?;
        let generics = self.generics()?;
        let head = self.since(name.span);
        let implements = self.implements()?;
        let kind = self.text(word).to_string();
        let d = match kind.as_str() {
            "record" => Diagnostic::error("C0130", "a record's fields go in its brackets", name.span)
                .with_label("`record Point(int X, int Y);`"),
            "interface" => {
                Diagnostic::error("C0130", "an `interface` has methods and no fields", word)
                    .with_label("data with names is a `record`: `record Point(int X, int Y);`")
            }
            _ => Diagnostic::error("C0130", format!("Cairn has no `{kind}`"), word)
                .with_label("it is a `record`: `record Point(int X, int Y);`"),
        };
        let fields = self.record_from(d, word, name.clone(), head, implements.is_empty())?;
        Ok(ItemKind::Record(RecordDecl {
            name,
            generics,
            params: fields.params,
            implements,
            members: fields.members,
        }))
    }

    /// Reads the `{ ... }` of a record's fields and reports `d`, with the record written out
    /// as its fix when the fields are all there is.
    fn record_from(
        &mut self,
        d: Diagnostic,
        word: Span,
        name: Ident,
        head: Span,
        bare: bool,
    ) -> PResult<Fields> {
        let statement = self.statement_at;
        let fields = self.fields(&name.name)?;
        self.statement_at = statement;
        self.eat(P::Semi);
        let whole = Span {
            start: word.start,
            end: self.prev_end(),
        };
        let mut written = Vec::new();
        for p in &fields.params {
            if let Some(ty) = &p.ty {
                let mut one = format!("{} {}", crate::syntax::outline::type_str(ty), p.name.name);
                if let Some(e) = &p.default {
                    one.push_str(" = ");
                    one.push_str(self.text(e.span));
                }
                written.push(one);
            }
        }
        let record = format!("record {}({});", self.text(head), written.join(", "));
        self.habit(match fields.plain && bare && record.len() < 1000 {
            true => d.with_fix(
                format!("write `{record}`"),
                vec![self.edit(whole.start, whole.end, record)],
            ),
            false => d.with_note("what isn't a field stays in braces after the brackets: `record Point(int X) { public int Twice() => X * 2; }`"),
        });
        Ok(fields)
    }

    /// The fields and the members of a `{ ... }`, written C#'s way (`int X;`, `int X { get; }`)
    /// or the others' (`x: int,`).
    fn fields(&mut self, owner: &str) -> PResult<Fields> {
        self.expect(P::LBrace)?;
        let mut out = Fields {
            params: Vec::new(),
            members: Vec::new(),
            plain: true,
        };
        while !self.at(P::RBrace) && *self.peek() != TokenKind::Eof {
            if self.eat(P::Comma) || self.eat(P::Semi) {
                continue;
            }
            let before = self.pos;
            if let Some(field) = self.attempt(|p| p.one_field()) {
                out.params.push(field);
                continue;
            }
            out.plain = false;
            let owner = owner.to_string();
            match self.attempt(|p| p.item(Ctx::Type(&owner))) {
                // A record is built from its fields, and has no other constructor.
                Some(item) if !matches!(item.kind, ItemKind::Constructor(_)) => {
                    out.members.push(item)
                }
                Some(_) => {}
                None => {
                    self.pos = before;
                    while !matches!(
                        self.peek(),
                        TokenKind::Eof | TokenKind::Punct(P::Semi | P::LBrace | P::RBrace)
                    ) {
                        self.bump();
                    }
                    if self.at(P::LBrace) {
                        self.skip_balanced();
                    }
                }
            }
            if self.pos == before {
                self.bump();
            }
        }
        self.expect(P::RBrace)?;
        Ok(out)
    }

    fn one_field(&mut self) -> PResult<Param> {
        let said = self.diags.len();
        let start = self.span();
        let doc = self.tok().doc.clone();
        while matches!(self.peek(), TokenKind::Kw(Kw::Public | Kw::Private))
            || matches!(self.peek(), TokenKind::Ident(w) if modifier(w).is_some() && !self.punct(1, P::Colon) && !self.punct(1, P::Question))
        {
            self.bump();
        }
        let named = self.punct(1, P::Colon) || (self.punct(1, P::Question) && self.punct(2, P::Colon));
        let (ty, name) = if named {
            let name = self.ident()?;
            let maybe = self.eat(P::Question);
            self.bump();
            self.eat(P::Amp);
            let ty = self.ty()?;
            let ty = match maybe {
                true => Type {
                    span: ty.span,
                    kind: TypeKind::Optional(Box::new(ty)),
                },
                false => ty,
            };
            (ty, name)
        } else {
            let ty = self.ty()?;
            (ty, self.ident()?)
        };
        // `int[]` is in the one fix too.
        self.diags.truncate(said);
        if self.at(P::LBrace) {
            self.accessors().ok_or(())?;
        }
        let default = if self.eat(P::Eq) {
            Some(self.expr()?)
        } else {
            None
        };
        let ended = self.eat(P::Semi)
            || self.eat(P::Comma)
            || self.at(P::RBrace)
            || self.toks[self.pos - 1].kind == TokenKind::Punct(P::RBrace)
            || named;
        if !ended {
            return Err(());
        }
        let mut unused = Vec::new();
        Ok(Param {
            attrs: Vec::new(),
            doc,
            ty: Some(self.cairn_type(ty, &mut unused)),
            name,
            default,
            span: self.since(start),
        })
    }

    /// `{ get; set; }` with no code in it, at its `{`: what it covers and whether it can be
    /// set from anywhere.
    fn accessors(&mut self) -> Option<(Span, bool)> {
        let close = self.close_of(0)?;
        let auto = close > 1
            && (1..close).all(|i| match self.peek_n(i) {
                TokenKind::Ident(w) => {
                    matches!(w.as_str(), "get" | "set" | "init" | "protected" | "internal")
                }
                TokenKind::Kw(Kw::Private) | TokenKind::Punct(P::Semi) => true,
                _ => false,
            });
        if !auto {
            return None;
        }
        let set = (1..close).any(|i| self.word(i, "set") && !self.is_kw(i - 1, Kw::Private));
        Some((self.take(close + 1), set))
    }

    fn is_kw(&self, n: usize, k: Kw) -> bool {
        *self.peek_n(n) == TokenKind::Kw(k)
    }

    /// `public int X { get; set; } = 3;` in a class, at the `{`: a field. One with code in it
    /// is a property, whose code is `=> value;` or a method.
    #[inline(never)]
    pub(in super::super) fn auto_property(&mut self, ty: Type, name: Ident) -> PResult<ItemKind> {
        let open = self.span();
        let d = |at| Diagnostic::error("C0130", "Cairn has no `get` and `set`", at);
        let Some((at, set)) = self.accessors() else {
            self.skip_balanced();
            self.habit(
                d(open)
                    .with_label("a property only reads: `int Double => count * 2;`")
                    .with_note("what sets a value and does more than that is a method"),
            );
            let body = Expr {
                kind: ExprKind::Error,
                span: open,
            };
            return Ok(ItemKind::Property(PropertyDecl { ty, name, body }));
        };
        let mut init = None;
        let edit = if self.eat(P::Eq) {
            init = Some(self.expr()?);
            self.semi();
            self.edit(name.span.end, at.end, "")
        } else {
            // C# starts one at its type's zero, which Cairn asks to see.
            let zero = match crate::syntax::outline::type_str(&ty).as_str() {
                "int" | "long" | "byte" => " = 0;",
                "double" | "float" => " = 0.0;",
                "bool" => " = false;",
                "string" => " = \"\";",
                t if t.ends_with('?') => " = None;",
                t if t.starts_with("List<") => " = [];",
                _ => ";",
            };
            self.edit(name.span.end, at.end, zero)
        };
        let said = d(at)
            .with_label("a class's field can be read and set as it is")
            .with_note("only a method can keep a `private` field from being set from outside");
        self.habit(match set {
            true => said.with_certain_fix("write a field", vec![edit]),
            false => said.with_fix("write a field", vec![edit]),
        });
        let missing = Expr {
            kind: ExprKind::Error,
            span: at,
        };
        Ok(ItemKind::Field(FieldDecl {
            ty,
            name,
            init: Some(init.unwrap_or(missing)),
        }))
    }

    /// `x: number;` in a class, TypeScript's, at the name.
    pub(in super::super) fn field_type_last(&mut self) -> PResult<ItemKind> {
        let start = self.span();
        let name = self.ident()?;
        let maybe = self.eat(P::Question);
        self.expect(P::Colon)?;
        let ty = self.ty()?;
        let mut unused = Vec::new();
        let ty = self.cairn_type(ty, &mut unused);
        let ty = match maybe {
            true => Type {
                span: ty.span,
                kind: TypeKind::Optional(Box::new(ty)),
            },
            false => ty,
        };
        let written = crate::syntax::outline::type_str(&ty);
        let edit = self.edit(start.start, ty.span.end, format!("{written} {}", name.name));
        self.habit(
            Diagnostic::error("C0130", "a field's type comes before its name", start)
                .with_label(format!("`{written} {};`", name.name))
                .with_certain_fix("put the type first", vec![edit]),
        );
        let init = if self.eat(P::Eq) {
            Some(self.expr()?)
        } else {
            None
        };
        self.semi();
        Ok(ItemKind::Field(FieldDecl { ty, name, init }))
    }

    /// `class A extends B`, `class A implements I`, after the name: read as `: B`.
    pub(in super::super) fn heritage(&mut self) -> PResult<Vec<Type>> {
        let mut out = Vec::new();
        while self.is_name(1) && (self.at_kw(Kw::Extend) || self.word(0, "extends") || self.word(0, "implements")) {
            let at = self.bump().span;
            let word = self.text(at).to_string();
            let d = Diagnostic::error("C0130", format!("Cairn has no `{word}`"), at);
            if word == "implements" {
                self.habit(
                    d.with_label("an interface comes after a `:`")
                        .with_certain_fix("use `:`", vec![self.edit(at.start, at.end, ":")]),
                );
            } else {
                self.habit(
                    d.with_label("a class has no subclasses")
                        .with_note("what types share is an `interface`: `class Dog : Animal { ... }`"),
                );
            }
            loop {
                let ty = self.ty()?;
                // What it inherits from isn't an interface, and was said not to exist.
                if word == "implements" {
                    out.push(ty);
                }
                if !self.eat(P::Comma) {
                    break;
                }
            }
        }
        Ok(out)
    }

    /// `static void Main(string[] args)` in a class: a program is its statements. `said` is
    /// where the class's errors start.
    pub(in super::super) fn main_in_class(&mut self, class: Span, said: usize, members: &[Item]) {
        let Some((item, f)) = members.iter().find_map(|m| match &m.kind {
            ItemKind::Function(f) if m.is_static && f.name.name == "Main" => Some((m, f)),
            _ => None,
        }) else {
            return;
        };
        let [args] = f.params.as_slice() else { return };
        let array = self.diags[said..]
            .iter()
            .position(|d| d.code == "C0130" && d.span.start >= args.span.start && d.span.end <= args.span.end);
        let Some(array) = array else { return };
        self.diags.remove(said + array);
        let d = Diagnostic::error("C0130", "a program has no class around it", f.name.span)
            .with_label("the statements at the top of the file are the program")
            .with_note("they run from the first to the last; what the class has besides `Main` can stand at the top too");
        let uses_args = self
            .toks
            .iter()
            .skip_while(|t| t.span.start < f.params_end)
            .take_while(|t| t.span.end <= item.span.end)
            .any(|t| matches!(&t.kind, TokenKind::Ident(n) if *n == args.name.name));
        let edits = match &f.body {
            Some(FnBody::Block(b)) if members.len() == 1 && !uses_args && !f.is_async => {
                self.unwrapped(class, b)
            }
            _ => None,
        };
        self.habit(match edits {
            Some(edits) => d.with_fix("take the statements out of the class", edits),
            None => d,
        });
    }

    /// What is left of `class P { static void Main() { ... } }` without its first and last
    /// lines, each line moved left.
    fn unwrapped(&self, class: Span, body: &Block) -> Option<Vec<Edit>> {
        let inside = Span {
            start: body.span.start + 1,
            end: body.span.end - 1,
        };
        let text = self.text(inside);
        // Moving a line of a raw string would change it.
        if text.contains("\"\"\"") {
            return None;
        }
        let deep = text
            .lines()
            .skip(1)
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.len() - l.trim_start().len())
            .min()
            .unwrap_or(0);
        let lines: Vec<&str> = text
            .lines()
            .map(|l| l.get(deep.min(l.len() - l.trim_start().len())..).unwrap_or(l).trim_end())
            .collect();
        let out = lines.join("\n");
        Some(vec![self.edit(
            class.start,
            self.prev_end(),
            out.trim(),
        )])
    }

    /// `Red = 1` among an enum's cases, at the `=`.
    pub(in super::super) fn numbered_case(&mut self) -> PResult<()> {
        let start = self.prev_end();
        let at = self.bump().span;
        self.nested(|p| p.unary())?;
        let edit = self.edit(start, self.prev_end(), "");
        self.habit(
            Diagnostic::error("C0130", "an enum's cases have no numbers", at)
                .with_label("a case is only itself")
                .with_note("the number of one is what a `match` on it gives: `Red => 1`")
                .with_fix("remove them", vec![edit]),
        );
        Ok(())
    }

    /// `;` after a declaration's `}`, C++'s and JavaScript's.
    pub(in super::super) fn stray_semi(&mut self) {
        if self.at(P::Semi) && self.pos > 0 && self.punct_at(self.pos - 1, P::RBrace) {
            let at = self.bump().span;
            self.habit(
                Diagnostic::error("C0130", "a declaration that ends with `}` has no `;`", at)
                    .with_label("nothing to end here")
                    .with_certain_fix("remove it", vec![self.edit(at.start, at.end, "")]),
            );
        }
    }

    // ---------------------------------------------------------------- the top of a file

    /// A line that only another language has at the top of a file: an import, or a `type`.
    /// `None` when this isn't one; otherwise what it declares, if anything.
    #[inline(never)]
    pub(in super::super) fn foreign_line(&mut self) -> Option<Option<TopDecl>> {
        let TokenKind::Ident(word) = self.peek() else {
            return None;
        };
        let start = self.span();
        let named = self.is_name(1);
        let declares = matches!(
            self.peek_n(2),
            TokenKind::Punct(P::LParen | P::Lt | P::Eq)
        );
        let string = |n: usize| matches!(self.peek_n(n), TokenKind::Str { .. });
        match word.as_str() {
            // `import F(int a) { }` is a function of Cairn's that gives an `import`.
            "import"
                if (named && !declares)
                    || string(1)
                    || self.punct(1, P::LBrace)
                    || (self.punct(1, P::Star) && self.word(2, "as")) =>
            {
                Some(self.import(start))
            }
            "from" if (1..16).any(|n| self.word(n, "import")) && !declares => {
                Some(self.import(start))
            }
            "use" if named && (self.punct(2, P::Colon) || self.punct(2, P::Semi)) => {
                Some(self.import(start))
            }
            "type" if named && self.punct(2, P::Eq) => {
                // `type x = 3;` with a type called `type` is C#'s local, not this.
                Some(self.type_alias(start))
            }
            "export" => {
                let list = self.punct(1, P::LBrace) || self.punct(1, P::Star);
                if list || self.word(1, "default") && !self.is_fn_at(2) {
                    self.skip_statement();
                    let whole = self.since(start);
                    self.habit(
                        Diagnostic::error("C0130", "Cairn has no `export`", start)
                            .with_label("what other packages can use is `public`")
                            .with_fix("remove the line", vec![self.edit(whole.start, whole.end, "")]),
                    );
                    return Some(None);
                }
                let value = self.is_kw(1, Kw::Let)
                    || self.is_kw(1, Kw::Var)
                    || (self.word(1, "const") && (self.is_name(2)))
                    || (self.word(1, "type") && self.is_name(2));
                if !value {
                    return None;
                }
                let at = self.bump().span;
                let next = self.span().start;
                self.habit(
                    Diagnostic::error("C0130", "Cairn has no `export`", at)
                        .with_label("a program's own values need no word")
                        .with_note("in a project, what other packages can use is `public`")
                        .with_certain_fix("remove it", vec![self.edit(at.start, next, "")]),
                );
                Some(None)
            }
            _ => None,
        }
    }

    fn is_fn_at(&self, n: usize) -> bool {
        self.word(n, "function") || self.is_kw(n, Kw::Class) || self.is_kw(n, Kw::Async)
    }

    /// `import { readFile } from "node:fs";`, `from math import sqrt`, `use std::fs;`. The
    /// names it brings are there afterwards, unknown, so using one isn't an error too.
    fn import(&mut self, start: Span) -> Option<TopDecl> {
        // To the `;`, or the end of the line where Python has none.
        let from = self.pos;
        let mut ended = false;
        while *self.peek() != TokenKind::Eof {
            if self.pos > from {
                let gap = Span {
                    start: self.prev_end(),
                    end: self.span().start,
                };
                if self.text(gap).contains('\n') {
                    break;
                }
            }
            if matches!(self.peek(), TokenKind::Punct(P::LBrace | P::LParen)) {
                self.skip_brackets();
                continue;
            }
            if self.eat(P::Semi) {
                ended = true;
                break;
            }
            self.bump();
        }
        let whole = self.since(start);
        let toks = &self.toks[from..self.pos];
        let word = self.text(start).to_string();
        // `import Std.Http;`: Cairn's own, but for the word.
        let std = matches!(&toks.get(1).map(|t| &t.kind), Some(TokenKind::Ident(n)) if n == "Std");
        let d = Diagnostic::error("C0130", format!("Cairn has no `{word}`"), start);
        if std && word == "import" {
            let last = toks.iter().rposition(|t| matches!(t.kind, TokenKind::Ident(_)));
            let segments: Vec<Ident> = toks[1..=last.unwrap_or(1)]
                .iter()
                .filter_map(|t| match &t.kind {
                    TokenKind::Ident(n) => Some(Ident {
                        name: n.clone(),
                        span: t.span,
                    }),
                    _ => None,
                })
                .collect();
            let path = Path {
                span: segments[0].span.to(segments[segments.len() - 1].span),
                segments,
            };
            let mut edits = vec![self.edit(start.start, start.end, "using")];
            if !ended {
                edits.push(self.edit(whole.end, whole.end, ";"));
            }
            self.habit(
                d.with_label("a namespace is opened with `using`")
                    .with_certain_fix("use `using`", edits),
            );
            return Some(TopDecl::Using(path, whole));
        }
        // JavaScript's and Python's names. Rust's and Java's paths end in one, mostly a type,
        // whose use the checker knows by its name.
        let script = toks.iter().any(|t| {
            matches!(&t.kind, TokenKind::Str { .. })
                || matches!(&t.kind, TokenKind::Ident(w) if w == "from")
        }) || (word == "import" && toks.len() <= 4);
        let mut names: Vec<Ident> = Vec::new();
        if script {
            // `import a, { b as c } from "x"`, `from x import a as b, c`: what follows `as`
            // is the name, and what is before it isn't.
            let mut skip = word == "from";
            for (i, t) in toks.iter().enumerate().skip(1) {
                let TokenKind::Ident(n) = &t.kind else {
                    continue;
                };
                let next = |w: &str| matches!(toks.get(i + 1).map(|t| &t.kind), Some(TokenKind::Ident(x)) if x == w);
                match n.as_str() {
                    "import" => skip = false,
                    "from" if word == "import" => break,
                    "as" | "type" => {}
                    _ if skip || next("as") => {}
                    _ if toks.get(i - 1).is_some_and(|t| t.kind == TokenKind::Punct(P::Dot)) => {}
                    _ => names.push(Ident {
                        name: n.clone(),
                        span: t.span,
                    }),
                }
            }
        }
        names.retain(|n| type_name(&n.name).is_none());
        self.habit(
            d.with_label("a namespace is opened with `using`")
                .with_note("the standard library's: `using Std.Http;`; a project's: `using Shop;` for the files in `src/shop/`")
                .with_note("a JavaScript function is declared with its type: `[Js(\"readFileSync\", module: \"node:fs\")] extern string ReadFile(string path) uses Fs;`"),
        );
        if names.is_empty() {
            return None;
        }
        let pats = names
            .into_iter()
            .map(|n| Pattern {
                span: n.span,
                kind: PatternKind::Name(n),
            })
            .collect();
        Some(TopDecl::Stmt(self.unknown_names(start, pats)))
    }

    /// `type P = { x: number };`, a record; `type Id = string;`, a name for a type, which
    /// Cairn has none of.
    fn type_alias(&mut self, start: Span) -> Option<TopDecl> {
        let word = self.bump().span;
        let name = self.ident().ok()?;
        self.bump();
        let d = Diagnostic::error("C0130", "Cairn has no `type`", word);
        if self.at(P::LBrace) {
            let d = d.with_label("data with names is a `record`: `record Point(int X, int Y);`");
            let head = name.span;
            let fields = self.record_from(d, word, name.clone(), head, true).ok()?;
            return Some(TopDecl::Item(Item {
                attrs: Vec::new(),
                doc: None,
                public: false,
                private: false,
                opaque: false,
                is_static: false,
                kind: ItemKind::Record(RecordDecl {
                    name,
                    generics: Vec::new(),
                    params: fields.params,
                    implements: Vec::new(),
                    members: fields.members,
                }),
                span: self.since(start),
            }));
        }
        let cases = self.punct(1, P::Pipe) || self.at(P::Pipe);
        self.skip_statement();
        self.unknown_types.insert(name.name.clone());
        self.habit(match cases {
            true => d
                .with_label("one of several is an `enum`")
                .with_note("as in `enum Size { Small, Large }`, or with data, `enum Shape { Circle(double R), Empty }`"),
            false => d
                .with_label("a type has no second name")
                .with_note("write the type itself, or a record of one field, which can't be mixed up with another: `record UserId(string Value);`"),
        });
        None
    }
}

fn void_type(at: Span) -> Type {
    Type {
        kind: TypeKind::Named {
            path: Path {
                segments: vec![Ident {
                    name: "void".into(),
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
