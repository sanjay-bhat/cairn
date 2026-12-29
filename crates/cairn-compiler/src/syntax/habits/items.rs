//! Habits that are declarations (C0130): `function f(a) { }`, `import x from "y";`,
//! `struct P { int X; }`, `public int X { get; set; }`, `readonly int x;`.

use super::*;

/// What a declaration of fields came out as.
pub(super) struct Fields {
    pub(super) params: Vec<Param>,
    pub(super) members: Vec<Item>,
    /// Whether the fields are all there is, so that they can be written as a record's.
    plain: bool,
}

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
            true => d.with_certain_fix("use `public`", vec![self.edit(at.start, at.end, "public")]),
            // Without it, more of the program can use what it was on.
            false if word == "protected" => {
                d.with_fix("remove it", vec![self.edit(at.start, next, "")])
            }
            false => d.with_certain_fix("remove it", vec![self.edit(at.start, next, "")]),
        });
        public
    }

    /// `let count: int = 0;` and `var count = 0;` in a class, at the word: TypeScript's and
    /// Swift's fields, written as a local is here.
    pub(in super::super) fn let_field(&mut self) -> PResult<ItemKind> {
        let at = self.bump().span;
        let word = self.text(at).to_string();
        let (first, said) = (self.span().start, self.diags.len());
        // `let int count = 0;`: only the word is too many.
        let typed = self.attempt(|p| {
            let field = (p.ty()?, p.ident()?);
            match p.at(P::Eq) || p.at(P::Semi) {
                true => Ok(field),
                false => Err(()),
            }
        });
        let (ty, name, fix) = match typed {
            Some((ty, name)) => (Some(ty), name, Some(self.edit(at.start, first, ""))),
            None => {
                let name = self.ident()?;
                let ty = match self.eat(P::Colon) {
                    true => Some(self.foreign_ty()?),
                    false => None,
                };
                (ty, name, None)
            }
        };
        // `int[]` is in the one fix too.
        self.diags.truncate(said);
        let head = self.prev_end();
        let init = match self.eat(P::Eq) {
            true => Some(self.expr()?),
            false => None,
        };
        let ty = ty.unwrap_or_else(|| {
            let plain = match init.as_ref().map(|e| &e.kind) {
                Some(ExprKind::Lit(Lit::Int { .. })) => "int",
                Some(ExprKind::Lit(Lit::Float { .. })) => "double",
                Some(ExprKind::Lit(Lit::Bool(_))) => "bool",
                Some(ExprKind::Lit(Lit::Str(_))) => "string",
                _ => {
                    return Type {
                        kind: TypeKind::Unknown,
                        span: name.span,
                    }
                }
            };
            super::functions::named_type(plain, name.span)
        });
        let written = format!("{} {}", crate::syntax::outline::type_str(&ty), name.name);
        let d = Diagnostic::error("C0130", format!("a field has no `{word}`"), at)
            .with_label("a field starts with its type: `int count = 0;`");
        let fix = match holds_unknown(&ty) {
            true => fix,
            false => fix.or_else(|| Some(self.edit(at.start, head, written))),
        };
        let d = match fix {
            Some(edit) => self.typed_fix(d, "start with the type", vec![edit]),
            None => d,
        };
        self.habit(d);
        self.semi();
        Ok(ItemKind::Field(FieldDecl { ty, name, init }))
    }

    // ---------------------------------------------------------------- types

    /// A type with other languages' names for Cairn's changed to Cairn's, inside a
    /// declaration that is another language's anyway, so that one fix changes both.
    pub(super) fn cairn_type(&mut self, ty: Type) -> Type {
        let span = ty.span;
        let kind = match ty.kind {
            TypeKind::Named {
                mut path,
                args,
                uses,
            } => {
                let args = args.into_iter().map(|t| self.cairn_type(t)).collect();
                let cairn = self.cairn_name(&path.to_string());
                if let ([one], Some(cairn)) = (path.segments.as_mut_slice(), cairn) {
                    one.name = cairn.to_string();
                }
                TypeKind::Named { path, args, uses }
            }
            TypeKind::Tuple(ts) => {
                TypeKind::Tuple(ts.into_iter().map(|t| self.cairn_type(t)).collect())
            }
            TypeKind::Optional(t) => TypeKind::Optional(Box::new(self.cairn_type(*t))),
            TypeKind::Unknown => TypeKind::Unknown,
        };
        Type { kind, span }
    }

    /// A type as TypeScript, Rust or Go writes it: `&str`, `T | undefined`, `"a" | "b"`.
    pub(super) fn foreign_ty(&mut self) -> PResult<Type> {
        let start = self.span();
        while self.at(P::Amp) || self.at(P::Star) || (self.word(0, "mut") && self.is_name(1)) {
            self.bump();
        }
        let mut ty = self.union_part()?;
        let mut absent = false;
        while self.eat(P::Pipe) {
            if self.word(0, "undefined") || self.word(0, "null") {
                self.bump();
                absent = true;
            } else {
                self.union_part()?;
                ty.kind = TypeKind::Unknown;
            }
        }
        if absent && !matches!(ty.kind, TypeKind::Unknown) {
            ty = Type {
                span: ty.span,
                kind: TypeKind::Optional(Box::new(ty)),
            };
        }
        ty.span = self.since(start);
        // What it says of itself (`int[]`) is in the fix of what it is part of.
        Ok(self.cairn_type(ty))
    }

    fn union_part(&mut self) -> PResult<Type> {
        let said = self.diags.len();
        if matches!(
            self.peek(),
            TokenKind::Str { .. } | TokenKind::Punct(P::LBrace)
        ) {
            let span = self.span();
            self.skip_part();
            return Ok(Type {
                kind: TypeKind::Unknown,
                span,
            });
        }
        let ty = self.ty()?;
        self.diags.truncate(said);
        Ok(ty)
    }

    fn skip_part(&mut self) {
        if self.at(P::LBrace) {
            self.skip_brackets();
        } else {
            self.bump();
        }
    }

    /// `ref int x`, `params int[] xs`, `out int n`: a word before a parameter's type.
    pub(in super::super) fn param_word(&mut self) {
        let TokenKind::Ident(word) = self.peek() else {
            return;
        };
        let note = match word.as_str() {
            "ref" | "out" => {
                "a function gives back what it makes: return it, or a tuple of several"
            }
            "params" => "the caller writes a list: `Sum([1, 2])`",
            "final" | "const" | "readonly" => "a parameter never changes here",
            _ => return,
        };
        // `ref x`, a parameter of a type called `ref`.
        if !self.is_name(1)
            || matches!(
                self.peek_n(2),
                TokenKind::Punct(P::Comma | P::RParen | P::Eq)
            )
        {
            return;
        }
        let certain = note.ends_with("here");
        let word = word.clone();
        let at = self.bump().span;
        let gone = self.edit(at.start, self.span().start, "");
        let d = Diagnostic::error("C0130", format!("Cairn has no `{word}` parameters"), at)
            .with_label("C#'s")
            .with_note(note);
        self.habit(match certain {
            true => d.with_certain_fix("remove it", vec![gone]),
            false => d.with_fix("remove it", vec![gone]),
        });
    }

    /// `get size(): number { ... }`, JavaScript's property, at the `get` or the `set`.
    pub(in super::super) fn at_accessor(&self) -> bool {
        // `get size() { }` is a method of Cairn's that gives a `get`.
        (self.word(0, "get") || self.word(0, "set"))
            && self.is_name(1)
            && self.punct(2, P::LParen)
            && self.foreign_list_at(2)
    }

    pub(in super::super) fn accessor(&mut self) -> PResult<ItemKind> {
        let start = self.span();
        let word = self.text(start).to_string();
        self.bump();
        let name = self.ident()?;
        self.skip_brackets();
        self.doubtful = false;
        let ty = match self.eat(P::Colon) {
            true => Some(self.foreign_ty()?),
            false => None,
        };
        let doubt = std::mem::take(&mut self.doubtful);
        let shown = ty.as_ref().map(crate::syntax::outline::type_str);
        let d = Diagnostic::error("C0130", format!("Cairn has no `{word}`"), start)
            .with_label("a property is written `int Double => count * 2;`")
            .with_note("it only reads; what sets a value and does more than that is a method");
        let value = self.returned();
        self.habit(match (&shown, &value) {
            (Some(ty), Some((e, end))) if word == "get" => {
                let fixed = format!("{ty} {} => {};", name.name, self.text(e.span));
                let edits = vec![self.edit(start.start, *end, fixed)];
                match doubt {
                    true => d.with_fix("write a property", edits),
                    false => d.with_certain_fix("write a property", edits),
                }
            }
            _ => d,
        });
        let unsaid = Type {
            kind: TypeKind::Unknown,
            span: start,
        };
        Ok(ItemKind::Property(PropertyDecl {
            ty: ty.unwrap_or(unsaid),
            name,
            body: value.map_or(
                Expr {
                    kind: ExprKind::Error,
                    span: start,
                },
                |(e, _)| e,
            ),
        }))
    }

    /// The value of `{ return x; }`, where there is one, and where it ends; or `None`, and whatever
    /// the braces hold is passed over.
    fn returned(&mut self) -> Option<(Expr, u32)> {
        if !self.at(P::LBrace) {
            self.eat(P::Semi);
            return None;
        }
        let from = self.pos;
        let read = self.attempt(|p| {
            p.expect(P::LBrace)?;
            p.expect_kw(Kw::Return)?;
            let e = p.expr()?;
            p.expect(P::Semi)?;
            p.expect(P::RBrace)?;
            Ok(e)
        });
        match read {
            Some(e) => Some((e, self.prev_end())),
            None => {
                self.pos = from;
                self.skip_balanced();
                None
            }
        }
    }

    pub(in super::super) fn at_public_const(&self) -> bool {
        matches!(self.peek(), TokenKind::Kw(Kw::Public | Kw::Private))
            && self.word(1, "const")
            && self.is_name(2)
    }

    /// `using var f = Open();`, whose name can't be given another value: `let`.
    pub(in super::super) fn using_var(&mut self) {
        if self.at_kw(Kw::Var) {
            let at = self.span();
            self.habit(
                Diagnostic::error("C0130", "a `using` name is never given another value", at)
                    .with_label("so it is a `let`")
                    .with_certain_fix("use `let`", vec![self.edit(at.start, at.end, "let")]),
            );
            let pos = self.pos;
            self.toks[pos].kind = TokenKind::Kw(Kw::Let);
        }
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
            "record" => {
                Diagnostic::error("C0130", "a record's fields go in its brackets", name.span)
                    .with_label("`record Point(int X, int Y);`")
            }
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
    pub(super) fn record_from(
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
        let record = format!(
            "record {}({});",
            self.text(head),
            self.written_fields(&fields.params)
        );
        // `kind: "circle"`: a type of one value.
        let known = fields
            .params
            .iter()
            .all(|p| p.ty.as_ref().is_none_or(|t| !holds_unknown(t)));
        self.habit(match fields.plain && bare && known && record.len() < 1000 {
            _ if !known => d.with_note(
                "a field has one type: `string kind`, or an `enum` where it is one of a few: `enum Kind { Circle, Square }`",
            ),
            true => d.with_fix(
                format!("write `{record}`"),
                vec![self.edit(whole.start, whole.end, record)],
            ),
            false => d.with_note("what isn't a field stays in braces after the brackets: `record Point(int X) { public int Twice() => X * 2; }`"),
        });
        Ok(fields)
    }

    /// Fields as a record's or a case's brackets hold them.
    pub(super) fn written_fields(&self, params: &[Param]) -> String {
        let mut written = Vec::new();
        for p in params {
            let Some(ty) = &p.ty else { continue };
            let mut one = format!("{} {}", crate::syntax::outline::type_str(ty), p.name.name);
            if let Some(e) = &p.default {
                one.push_str(" = ");
                // The one that stands where the name does is `nick?`'s.
                one.push_str(match e.span == p.name.span {
                    true => "None",
                    false => self.text(e.span),
                });
            }
            written.push(one);
        }
        written.join(", ")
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

    /// `name: T` or TypeScript's `name?: T`, at the name.
    pub(in super::super) fn at_name_first(&self) -> bool {
        self.punct(1, P::Colon) || (self.punct(1, P::Question) && self.punct(2, P::Colon))
    }

    /// The `None` of what may be left out (`nick?: string`), which nothing in the file says.
    pub(super) fn left_out(&self, at: Span) -> Expr {
        Expr {
            kind: ExprKind::Name(Ident {
                name: "None".into(),
                span: at,
            }),
            span: at,
        }
    }

    pub(super) fn one_field(&mut self) -> PResult<Param> {
        let said = self.diags.len();
        let start = self.span();
        let doc = self.tok().doc.clone();
        while matches!(self.peek(), TokenKind::Kw(Kw::Public | Kw::Private))
            || matches!(self.peek(), TokenKind::Ident(w) if modifier(w).is_some() && !self.punct(1, P::Colon) && !self.punct(1, P::Question))
        {
            self.bump();
        }
        let named = self.at_name_first();
        let mut absent = None;
        let (ty, name) = if named {
            let name = self.ident()?;
            let maybe = self.eat(P::Question);
            if maybe {
                absent = Some(self.left_out(name.span));
            }
            self.bump();
            let ty = self.foreign_ty()?;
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
            absent
        };
        let ended = self.eat(P::Semi)
            || self.eat(P::Comma)
            || self.at(P::RBrace)
            || self.toks[self.pos - 1].kind == TokenKind::Punct(P::RBrace)
            || named;
        if !ended {
            return Err(());
        }
        Ok(Param {
            attrs: Vec::new(),
            doc,
            ty: Some(self.cairn_type(ty)),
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
                    matches!(
                        w.as_str(),
                        "get" | "set" | "init" | "protected" | "internal"
                    )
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

    pub(super) fn is_kw(&self, n: usize, k: Kw) -> bool {
        *self.peek_n(n) == TokenKind::Kw(k)
    }

    /// `public int X { get; set; } = 3;` in a class, at the `{`: a field. One with code in it
    /// is a property, whose code is `=> value;` or a method.
    #[inline(never)]
    pub(in super::super) fn auto_property(&mut self, ty: Type, name: Ident) -> PResult<ItemKind> {
        let open = self.span();
        let d = |at| Diagnostic::error("C0130", "Cairn has no `get` and `set`", at);
        let Some((at, set)) = self.accessors() else {
            let from = self.pos;
            // `{ get { return n; } }` and `{ get => n; }`, which only read.
            let value = self.attempt(|p| {
                p.bump();
                if !p.word(0, "get") {
                    return Err(());
                }
                p.bump();
                let e = if p.eat(P::FatArrow) {
                    let e = p.expr()?;
                    p.expect(P::Semi)?;
                    e
                } else {
                    p.returned().ok_or(())?.0
                };
                p.expect(P::RBrace)?;
                Ok(e)
            });
            if value.is_none() {
                self.pos = from;
                self.skip_balanced();
            }
            let said = d(open)
                .with_label("a property only reads: `int Double => count * 2;`")
                .with_note("what sets a value and does more than that is a method");
            self.habit(match &value {
                Some(e) => {
                    let written = format!(" => {};", self.text(e.span));
                    let edit = self.edit(name.span.end, self.prev_end(), written);
                    said.with_certain_fix("write a property", vec![edit])
                }
                None => said,
            });
            let body = value.unwrap_or(Expr {
                kind: ExprKind::Error,
                span: open,
            });
            return Ok(ItemKind::Property(PropertyDecl { ty, name, body }));
        };
        let mut init = None;
        let mut started = true;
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
                // C# starts it as `null`, and nothing here is one.
                _ => {
                    started = false;
                    ";"
                }
            };
            self.edit(name.span.end, at.end, zero)
        };
        let said = d(at)
            .with_label("a class's field can be read and set as it is")
            .with_note("only a method can keep a `private` field from being set from outside");
        self.habit(match set && started {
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

    /// `class Account(string owner) {`, C#'s and Kotlin's, with `list` its brackets and
    /// `brace` the end of its `{`: what a record has. Adds the fields and the constructor it
    /// stands for to `members`, so that what uses them is checked as it was meant.
    #[inline(never)]
    pub(in super::super) fn primary_constructor(
        &mut self,
        class: Span,
        (list, brace): (Span, u32),
        name: &Ident,
        params: Vec<Param>,
        members: &mut Vec<Item>,
    ) {
        let missing = Expr {
            kind: ExprKind::Error,
            span: list,
        };
        // Those the body declares as well are set by the constructor, and need no second one.
        let mut declared: Vec<String> = Vec::new();
        for m in members.iter_mut() {
            let ItemKind::Field(f) = &mut m.kind else {
                continue;
            };
            if params.iter().any(|p| p.name.name == f.name.name) {
                declared.push(f.name.name.clone());
                f.init.get_or_insert_with(|| missing.clone());
            }
        }
        let known: Vec<(&Type, &Ident)> = params
            .iter()
            .filter_map(|p| Some((p.ty.as_ref()?, &p.name)))
            .collect();
        let new: Vec<(&Type, &Ident)> = known
            .iter()
            .copied()
            .filter(|(_, f)| !declared.contains(&f.name))
            .collect();
        let indent = self.line_indent(class.start);
        let mut body = String::new();
        for (ty, field) in &new {
            body += &format!("\n{indent}    {} {};", self.text(ty.span), field.name);
        }
        if !new.is_empty() {
            body += "\n";
        }
        let before = &self.src[..(class.start - self.base) as usize];
        let public = match before.ends_with("public ") {
            true => "public ",
            false => "",
        };
        body += &format!("\n{indent}    {public}{}{} {{", name.name, self.text(list));
        for (_, field) in &known {
            body += &format!("\n{indent}        this.{0} = {0};", field.name);
        }
        body += &format!("\n{indent}    }}\n");
        let edits = vec![
            self.edit(list.start, list.end, ""),
            self.edit(brace, brace, body),
        ];
        self.habit(
            Diagnostic::error(
                "C0130",
                "a class's constructor is written in its body",
                list,
            )
            .with_label("only a record has its fields here")
            .with_fix("write the constructor out", edits),
        );
        let item = |kind| Item {
            attrs: Vec::new(),
            doc: None,
            public: false,
            private: false,
            opaque: false,
            is_static: false,
            kind,
            span: list,
        };
        members.extend(new.into_iter().map(|(ty, name)| {
            item(ItemKind::Field(FieldDecl {
                ty: ty.clone(),
                name: name.clone(),
                init: Some(missing.clone()),
            }))
        }));
        members.push(item(ItemKind::Constructor(CtorDecl {
            name: name.clone(),
            params,
            body: Block {
                stmts: Vec::new(),
                tail: None,
                span: list,
            },
        })));
    }

    /// The spaces the line of `at` starts with.
    fn line_indent(&self, at: u32) -> String {
        let end = (at - self.base) as usize;
        let start = self.src[..end].rfind('\n').map_or(0, |i| i + 1);
        let line = &self.src[start..];
        line[..line.len() - line.trim_start_matches([' ', '\t']).len()].to_string()
    }

    /// `x: number;` in a class, TypeScript's, at the name.
    pub(in super::super) fn field_type_last(&mut self) -> PResult<ItemKind> {
        let start = self.span();
        let name = self.ident()?;
        let maybe = self.eat(P::Question);
        self.expect(P::Colon)?;
        self.doubtful = false;
        let ty = self.foreign_ty()?;
        let ty = match maybe {
            true => Type {
                span: ty.span,
                kind: TypeKind::Optional(Box::new(ty)),
            },
            false => ty,
        };
        let written = crate::syntax::outline::type_str(&ty);
        // `nick?: string` starts with nothing in it.
        let absent = maybe && !self.at(P::Eq);
        let zero = if absent { " = None" } else { "" };
        let edit = self.edit(
            start.start,
            ty.span.end,
            format!("{written} {}{zero}", name.name),
        );
        let d = Diagnostic::error("C0130", "a field's type comes before its name", start)
            .with_label(format!("`{written} {}{zero};`", name.name));
        let d = self.typed_fix(d, "put the type first", vec![edit]);
        self.habit(d);
        let init = if self.eat(P::Eq) {
            Some(self.expr()?)
        } else {
            absent.then(|| self.left_out(name.span))
        };
        self.semi();
        Ok(ItemKind::Field(FieldDecl { ty, name, init }))
    }

    /// `class A extends B`, `class A implements I`, after the name: read as `: B`.
    pub(in super::super) fn heritage(&mut self) -> PResult<Vec<Type>> {
        let mut out = Vec::new();
        while self.is_name(1)
            && (self.at_kw(Kw::Extend) || self.word(0, "extends") || self.word(0, "implements"))
        {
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
                    d.with_label("a class has no subclasses").with_note(
                        "what types share is an `interface`: `class Dog : Animal { ... }`",
                    ),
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
        let array = self.diags[said..].iter().position(|d| {
            d.code == "C0130" && d.span.start >= args.span.start && d.span.end <= args.span.end
        });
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
            .map(|l| {
                l.get(deep.min(l.len() - l.trim_start().len())..)
                    .unwrap_or(l)
                    .trim_end()
            })
            .collect();
        let out = lines.join("\n");
        Some(vec![self.edit(class.start, self.prev_end(), out.trim())])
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
}
