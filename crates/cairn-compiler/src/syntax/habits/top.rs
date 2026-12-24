//! Habits at the top of a file (C0130): `import x from "y";`, `use std::fs;`,
//! `export default f;`, `type P = { };`, `impl P { }`, `class P:`.

use super::*;

impl Parser<'_> {
    // ---------------------------------------------------------------- the top of a file

    /// `class Dog:` and an indented block, Python's.
    pub(in super::super) fn python_class(&mut self) -> Option<TopDecl> {
        let start = self.span();
        let colon = match self.punct(2, P::LParen) {
            true => self.close_of(2)? + 1,
            false => 2,
        };
        let gap = Span {
            start: self.span_n(colon).end,
            end: self.span_n(colon + 1).start,
        };
        if !self.punct(colon, P::Colon) || !self.is_name(1) || !self.text(gap).contains('\n') {
            return None;
        }
        // `class Dog :` with what it implements on the next line is Cairn's.
        let inside = ["def", "pass", "self"];
        if !inside.iter().any(|w| self.word(colon + 1, w)) {
            return None;
        }
        self.bump();
        let name = self.ident().ok()?;
        self.take(colon - 2);
        self.skip_indented(start);
        self.habit(
            Diagnostic::error("C0130", "a block is written in `{ }`, not by its indentation", start)
                .with_label("Python's")
                .with_note("a class says its fields and is built by calling it: `class Dog { string name; public Dog(string name) { this.name = name; } }`"),
        );
        let name = Pattern {
            span: name.span,
            kind: PatternKind::Name(name),
        };
        Some(TopDecl::Stmt(self.unknown_names(start, vec![name])))
    }

    /// A line that only another language has at the top of a file: an import, or a `type`.
    /// `None` when this isn't one; otherwise what it declares, if anything.
    #[inline(never)]
    pub(in super::super) fn foreign_line(&mut self) -> Option<Option<TopDecl>> {
        if self.at_kw(Kw::Class) {
            return self.python_class().map(Some);
        }
        let TokenKind::Ident(word) = self.peek() else {
            return None;
        };
        let start = self.span();
        let named = self.is_name(1);
        let declares = matches!(self.peek_n(2), TokenKind::Punct(P::LParen | P::Lt | P::Eq));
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
            // `impl Point {`, Rust's: the type's own members, of which nothing is known then.
            "impl" if named || self.punct(1, P::Lt) => {
                let mut open = 1;
                while !self.punct(open, P::LBrace) {
                    if open > LOOK || *self.peek_n(open) == TokenKind::Eof {
                        return None;
                    }
                    open += 1;
                }
                self.take(open);
                self.skip_brackets();
                self.habit(
                    Diagnostic::error("C0130", "Cairn has no `impl`", start)
                        .with_label("a type's functions go inside it")
                        .with_note("`record Point(int X) { public int Twice() => X * 2; }`, and what it implements after a `:`; an `extend Point { ... }` adds to a type from another place"),
                );
                Some(None)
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
                            .with_fix(
                                "remove the line",
                                vec![self.edit(whole.start, whole.end, "")],
                            ),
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
            let last = toks
                .iter()
                .rposition(|t| matches!(t.kind, TokenKind::Ident(_)));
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
                    _ if toks
                        .get(i - 1)
                        .is_some_and(|t| t.kind == TokenKind::Punct(P::Dot)) => {}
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
