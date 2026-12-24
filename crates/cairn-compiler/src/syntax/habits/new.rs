//! `new` (C0112), with what C#, Java and JavaScript write after it: `new P(1)`, `new()`,
//! `new int[] { 1, 2 }`, `new P { X = 1 }`, `new Dictionary<string, int> { ["a"] = 1 }`.

use super::*;

impl Parser<'_> {
    /// `new`, which Cairn doesn't have (C0112): before a type, before `[]` and `()` with the
    /// type left out, and with C#'s `{ X = 1 }` or `{ 1, 2 }` after it.
    pub(super) fn new_value(&mut self, start: Span) -> Option<PResult<Expr>> {
        let d = Diagnostic::error("C0112", "Cairn has no `new`", start);
        match self.peek_n(1) {
            TokenKind::Ident(_) => {}
            // `new[] { 1, 2 }`
            TokenKind::Punct(P::LBracket)
                if self.punct(2, P::RBracket) && self.punct(3, P::LBrace) =>
            {
                self.take(3);
                return Some(self.listed(start, d));
            }
            // `List<int> xs = new();`: the type is on the left, and has to be here.
            TokenKind::Punct(P::LParen) => {
                self.bump();
                let mut d = d.with_label("write the type here").with_note(
                    "as in `Point(1, 2)`, `[]` for an empty list, `[:]` for an empty map",
                );
                if let Some(ty) = self.wanted.clone() {
                    let edit = self.edit(start.start, start.end, ty.clone());
                    d = d.with_certain_fix(format!("write `{ty}`"), vec![edit]);
                }
                self.habit(d);
                let args = match self.args() {
                    Ok(args) => args,
                    Err(()) => return Some(Err(())),
                };
                let parts = args.into_iter().map(|a| a.value).collect();
                return Some(Ok(self.unknown_of(start, parts, start)));
            }
            _ => return None,
        }
        self.bump();
        let at = self.span();
        let written = self.attempt(|p| {
            let path = p.path()?;
            let args = if p.at(P::Lt) {
                p.type_args()?
            } else {
                Vec::new()
            };
            Ok((path, args))
        });
        let Some((path, _)) = written else {
            return Some(self.plain_new(start, d));
        };
        let name = path.to_string();
        let cairn = self.cairn_name(&name).unwrap_or(&name);
        // `new int[] { 1, 2 }`
        if self.at(P::LBracket) && self.punct(1, P::RBracket) && self.punct(2, P::LBrace) {
            self.take(2);
            return Some(self.listed(start, d));
        }
        // `new int[5]`
        if self.at(P::LBracket) {
            self.skip_brackets();
            self.habit(
                d.with_label("a list starts empty and grows")
                    .with_note("`[]` is an empty list, `(0..n).Select(i => 0)` one of `n` zeros, and `Buffer<int>(n)` a fixed block of numbers"),
            );
            return Some(Ok(self.unknown_of(start, Vec::new(), start)));
        }
        // `new P { X = 1 }`, `new List<int> { 1, 2 }`, `new P() { ... }`
        let empty = self.at(P::LParen) && self.punct(1, P::RParen);
        let brace = usize::from(empty) * 2;
        if self.punct(brace, P::LBrace) {
            self.take(brace);
            if matches!(cairn, "List" | "Set") && !self.punct(1, P::LBrace) {
                return Some(self.listed(start, d));
            }
            if cairn == "Map" {
                return Some(self.map_entries(start, d));
            }
            if self.is_name(1) && self.punct(2, P::Eq) {
                return Some(self.initialiser(start, d, at));
            }
            self.skip_balanced();
            self.habit(
                d.with_label("Cairn has no initialiser in braces")
                    .with_note(
                    "a list is written `[1, 2]`, and a record is built by calling it: `P(1, 2)`",
                ),
            );
            return Some(Ok(self.unknown_of(start, Vec::new(), start)));
        }
        // Back to the type, now read as the callee; a C# name for a type of Cairn's is
        // changed with the same fix.
        self.pos -= self.toks[..self.pos]
            .iter()
            .rev()
            .take_while(|t| t.span.start >= at.start)
            .count();
        if cairn != name {
            let edits = vec![self.edit(start.start, path.span.end, cairn)];
            let d = d
                .with_label("construct by calling the type")
                .with_certain_fix(format!("write `{cairn}`"), edits);
            self.habit(d);
            let pos = self.pos;
            self.toks[pos].kind = TokenKind::Ident(cairn.to_string());
            return Some(self.nested(|p| p.primary()));
        }
        Some(self.plain_new(start, d))
    }

    /// `new P(1, 2)`, after the `new`.
    fn plain_new(&mut self, start: Span, d: Diagnostic) -> PResult<Expr> {
        let gone = self.edit(start.start, self.span().start, "");
        self.habit(
            d.with_label("construct by calling the type")
                .with_certain_fix("remove `new`", vec![gone]),
        );
        self.nested(|p| p.primary())
    }

    /// `{ ["a"] = 1, { "b", 2 } }` after `new Dictionary<string, int>`: a map, at its `{`.
    fn map_entries(&mut self, start: Span, d: Diagnostic) -> PResult<Expr> {
        let mut d = d.with_label("a map is written `[\"a\": 1]`, and an empty one is `[:]`");
        let from = self.pos;
        let read = self.attempt(|p| {
            let open = p.bump().span;
            let gap = Span {
                start: open.end,
                end: p.span().start,
            };
            let to = match p.text(gap).chars().all(|c| c == ' ') {
                true => gap.end,
                false => gap.start,
            };
            let mut edits = vec![p.edit(start.start, to, "[")];
            let mut entries = Vec::new();
            while !p.at(P::RBrace) {
                let open = p.span();
                let braces = p.at(P::LBrace);
                if !braces && !p.at(P::LBracket) {
                    return Err(());
                }
                p.bump();
                let key = p.with_colon(false, |p| p.expr())?;
                p.expect(if braces { P::Comma } else { P::RBracket })?;
                if !braces {
                    p.expect(P::Eq)?;
                }
                let value = p.with_colon(false, |p| p.expr())?;
                edits.push(p.edit(open.start, key.span.start, ""));
                edits.push(p.edit(key.span.end, value.span.start, ": "));
                if braces {
                    let end = p.expect(P::RBrace)?;
                    edits.push(p.edit(value.span.end, end.end, ""));
                }
                entries.push((key, value));
                if !p.eat(P::Comma) {
                    break;
                }
            }
            let last = p.prev_end();
            let close = p.expect(P::RBrace)?;
            let gap = Span {
                start: last,
                end: close.start,
            };
            let from = match p.text(gap).chars().all(|c| c == ' ') {
                true => last,
                false => close.start,
            };
            edits.push(p.edit(from, close.end, "]"));
            Ok((entries, edits))
        });
        let Some((entries, edits)) = read else {
            self.pos = from;
            self.skip_balanced();
            self.habit(d);
            return Ok(self.unknown_of(start, Vec::new(), start));
        };
        // An empty one with nothing but `[:]` has no type to go by.
        if !entries.is_empty() {
            d = d.with_certain_fix("write a map", edits);
        }
        self.habit(d);
        if entries.is_empty() {
            return Ok(self.unknown_of(start, Vec::new(), start));
        }
        Ok(self.mk(ExprKind::Map(entries), start))
    }

    /// `{ 1, 2 }` after `new List<int>`: a list, at its `{`.
    fn listed(&mut self, start: Span, d: Diagnostic) -> PResult<Expr> {
        let open = self.bump().span;
        let mut items = Vec::new();
        while !self.at(P::RBrace) {
            items.push(self.with_colon(false, |p| p.expr())?);
            if !self.eat(P::Comma) {
                break;
            }
        }
        let close = self.expect(P::RBrace)?;
        // `{ 1, 2 }` is written with a space inside, and `[1, 2]` without.
        let first = items.first().map_or(close.start, |e| e.span.start);
        let last = items.last().map_or(first, |e| e.span.end);
        let spaces = |a, b| match self.text(Span { start: a, end: b }) {
            s if s.chars().all(|c| c == ' ') => b,
            _ => a,
        };
        let open_end = spaces(open.end, first);
        let last = match spaces(last, close.start) {
            at if at == close.start => last,
            _ => close.start,
        };
        let edits = vec![
            self.edit(start.start, open_end, "["),
            self.edit(last, close.end, "]"),
        ];
        self.habit(
            d.with_label("a list is written `[1, 2]`")
                .with_certain_fix("write a list", edits),
        );
        Ok(self.mk(ExprKind::List(items), start))
    }

    /// `{ X = 1, Y = 2 }` after `new P`: the call `P(X: 1, Y: 2)`, at its `{`.
    fn initialiser(&mut self, start: Span, d: Diagnostic, name: Span) -> PResult<Expr> {
        let type_end = {
            let braces = self.toks[..self.pos].iter().rev();
            let mut last =
                braces.skip_while(|t| matches!(t.kind, TokenKind::Punct(P::LParen | P::RParen)));
            last.next().map_or(name.end, |t| t.span.end)
        };
        let ty = Span {
            start: name.start,
            end: type_end,
        };
        let open = self.bump().span;
        let mut edits = vec![
            self.edit(start.start, name.start, ""),
            self.edit(type_end, open.end, "("),
        ];
        let mut args = Vec::new();
        while !self.at(P::RBrace) {
            let name = self.ident()?;
            self.expect(P::Eq)?;
            let value = self.with_colon(false, |p| p.expr())?;
            edits.push(self.edit(name.span.end, value.span.start, ": "));
            args.push(Arg {
                name: Some(name),
                value,
            });
            if !self.eat(P::Comma) {
                break;
            }
        }
        let close = self.expect(P::RBrace)?;
        // No space inside the brackets, where there was one inside the braces.
        for (from, to) in [
            (
                open.end,
                args.first()
                    .and_then(|a| a.name.as_ref())
                    .map(|n| n.span.start),
            ),
            (
                args.last().map_or(close.start, |a| a.value.span.end),
                Some(close.start),
            ),
        ] {
            let Some(to) = to else { continue };
            let gap = Span {
                start: from,
                end: to,
            };
            if !gap.is_empty() && self.text(gap).chars().all(|c| c == ' ') {
                edits.push(self.edit(gap.start, gap.end, ""));
            }
        }
        edits.push(self.edit(close.start, close.end, ")"));
        self.habit(
            d.with_label("a record or a class is built by calling it: `P(X: 1)`")
                .with_fix("call the type", edits),
        );
        let callee = Expr {
            kind: ExprKind::Name(Ident {
                name: self.text(ty).to_string(),
                span: ty,
            }),
            span: ty,
        };
        if !self
            .text(ty)
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_')
        {
            let parts = args.into_iter().map(|a| a.value).collect();
            return Ok(self.unknown_of(start, parts, start));
        }
        Ok(self.mk(
            ExprKind::Call {
                callee: Box::new(callee),
                args,
            },
            start,
        ))
    }
}
