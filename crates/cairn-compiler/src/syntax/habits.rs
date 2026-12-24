//! What people and models write out of habit, from C#, JavaScript, Python or Rust (C0130):
//! `c ? a : b`, `const x = 1;`, `x => ...` with a `function` before it. Each is one error
//! that says what Cairn has instead, with a fix where the rewrite is mechanical, and is read
//! as what it means, so the rest of the file is checked and no other error follows from it.
//!
//! **Nothing valid may be read here.** Most of the words are ordinary names in Cairn
//! (`function`, `import`, `of`), so a habit is known by tokens that can't follow each other
//! in a valid program, never by the word alone; what only a name nobody declared tells
//! (`undefined`, `print(x)`) is the checker's, in `check/habits.rs`. Looking ahead stops
//! after `LOOK` tokens, so no file makes it slow.
//!
//! This file has the expressions and what the others share; `habits/stmts.rs` has the
//! statements, `habits/items.rs` the declarations, and `habits/text.rs` the lexer's part.

use super::*;

#[path = "habits/items.rs"]
mod items;
#[path = "habits/stmts.rs"]
mod stmts;
pub(super) use stmts::Header;

/// How many tokens a look ahead reads at most.
const LOOK: usize = 256;

const TERNARY: &str = "Cairn has no `? :`";

/// Other languages' names for Cairn's types, and whether nothing else can be meant.
pub fn type_name(name: &str) -> Option<(&'static str, bool)> {
    Some(match name {
        "boolean" | "Boolean" => ("bool", true),
        "String" | "str" => ("string", true),
        "char" => ("string", false),
        "i32" | "Int" | "Int32" | "Integer" | "integer" => ("int", true),
        "short" | "i16" | "uint" | "u32" => ("int", false),
        "i64" | "Int64" | "Long" => ("long", true),
        "ulong" | "u64" | "usize" => ("long", false),
        "u8" => ("byte", true),
        "f32" | "float32" => ("float", true),
        "f64" | "Double" | "float64" => ("double", true),
        // JavaScript has one kind of number, and most of them are whole.
        "number" | "decimal" => ("double", false),
        "Vec" | "Array" | "ArrayList" | "IList" => ("List", true),
        "IEnumerable" | "IReadOnlyList" | "ICollection" | "Iterable" | "list" => ("List", false),
        "Dictionary" | "HashMap" | "IDictionary" | "BTreeMap" => ("Map", true),
        "HashSet" => ("Set", true),
        "Queue" | "Stack" | "VecDeque" => ("Deque", false),
        "Promise" | "Future" => ("Task", true),
        "Nullable" | "Optional" => ("Option", true),
        "Void" => ("void", true),
        _ => return None,
    })
}

/// What stands between two values in another language, and isn't Cairn's.
pub(super) enum Foreign {
    /// `and`, `or`.
    Word(BinOp),
    /// `&`, `|`, `^`, `<<`, `>>`, `>>>`: how it is written and its tokens.
    Bits(&'static str, usize),
    /// `x in xs`, and `x not in xs`.
    In(bool),
    /// `x as int`.
    As,
    /// `x instanceof P`.
    InstanceOf,
}

impl Parser<'_> {
    // ---------------------------------------------------------------- shared

    /// Reports a habit. The same one twice in a statement (`a and b and c`) is one error,
    /// whose fix is all of them; but never one said before a look ahead that may yet be
    /// taken back began.
    fn habit(&mut self, d: Diagnostic) {
        if self.quiet || self.spent {
            return;
        }
        let from = self.habit_floor.max(self.diags.len().saturating_sub(8));
        let statement = self.statement_at;
        let same = self.diags[from..].iter_mut().rev().find(|said| {
            said.code == d.code
                && said.message == d.message
                && said.span.start >= statement
                && said.fixes.len() == d.fixes.len()
        });
        let Some(said) = same else {
            self.diags.push(d);
            return;
        };
        for (known, new) in said.fixes.iter_mut().zip(d.fixes) {
            known.edits.extend(new.edits);
            known.certain &= new.certain;
        }
    }

    fn word(&self, n: usize, word: &str) -> bool {
        matches!(self.peek_n(n), TokenKind::Ident(w) if w == word)
    }

    fn is_name(&self, n: usize) -> bool {
        matches!(self.peek_n(n), TokenKind::Ident(_))
    }

    fn punct(&self, n: usize, p: P) -> bool {
        *self.peek_n(n) == TokenKind::Punct(p)
    }

    fn span_n(&self, n: usize) -> Span {
        self.toks[(self.pos + n).min(self.toks.len() - 1)].span
    }

    /// Are tokens `n` and the one after it written with nothing between them, as `<<` is?
    fn glued(&self, n: usize) -> bool {
        self.span_n(n).end == self.span_n(n + 1).start
    }

    /// `->`, two tokens of Cairn's.
    pub(super) fn thin_arrow(&self, n: usize) -> bool {
        self.punct(n, P::Minus) && self.glued(n) && self.punct(n + 1, P::Gt)
    }

    /// The source a span covers.
    fn text(&self, span: Span) -> &str {
        &self.src[(span.start - self.base) as usize..(span.end - self.base) as usize]
    }

    fn edit(&self, start: u32, end: u32, replacement: impl Into<String>) -> Edit {
        Edit {
            span: Span { start, end },
            replacement: replacement.into(),
        }
    }

    /// Where the bracket opened by token `n` is closed, looking a little way only.
    fn close_of(&self, n: usize) -> Option<usize> {
        let mut depth = 0usize;
        for i in n..n + LOOK {
            match self.peek_n(i) {
                TokenKind::Punct(P::LParen | P::LBracket | P::LBrace) => depth += 1,
                TokenKind::Punct(P::RParen | P::RBracket | P::RBrace) => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(i);
                    }
                }
                TokenKind::Eof => return None,
                _ => {}
            }
        }
        None
    }

    /// Skips from an opening bracket to past its closing one.
    fn skip_brackets(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.peek() {
                TokenKind::Eof => return,
                TokenKind::Punct(P::LParen | P::LBracket | P::LBrace) => depth += 1,
                TokenKind::Punct(P::RParen | P::RBracket | P::RBrace) => {
                    depth = depth.saturating_sub(1);
                }
                _ => {}
            }
            self.bump();
            if depth == 0 {
                return;
            }
        }
    }

    /// Skips the rest of a statement, its `;` included, stopping before a `}` that isn't its.
    fn skip_statement(&mut self) {
        loop {
            match self.peek() {
                TokenKind::Eof | TokenKind::Punct(P::RBrace) => return,
                TokenKind::Punct(P::Semi) => {
                    self.bump();
                    return;
                }
                TokenKind::Punct(P::LParen | P::LBracket | P::LBrace) => self.skip_brackets(),
                _ => {
                    self.bump();
                }
            }
        }
    }

    /// Does token `n` start a value? What can also go on with the value before it (`(`, `[`,
    /// `-`) doesn't count.
    fn value_at(&self, n: usize) -> bool {
        match self.peek_n(n) {
            TokenKind::Ident(_)
            | TokenKind::Int { .. }
            | TokenKind::Float { .. }
            | TokenKind::Str { .. } => true,
            TokenKind::Kw(k) => matches!(
                k,
                Kw::True | Kw::False | Kw::This | Kw::Await | Kw::If | Kw::Match
            ),
            TokenKind::Punct(p) => *p == P::Bang,
            TokenKind::Eof => false,
        }
    }

    /// A value whose type nobody can say, made of `parts`, which are checked. To the checker
    /// it is a call of something it knows nothing about, and an error was said of it.
    fn unknown_of(&self, at: Span, parts: Vec<Expr>, start: Span) -> Expr {
        self.mk(
            ExprKind::Call {
                callee: Box::new(Expr {
                    kind: ExprKind::Error,
                    span: at,
                }),
                args: parts
                    .into_iter()
                    .map(|value| Arg { name: None, value })
                    .collect(),
            },
            start,
        )
    }

    /// `panic(...)`, which stands for code that never goes on.
    fn never(&self, at: Span) -> Expr {
        Expr {
            kind: ExprKind::Call {
                callee: Box::new(Expr {
                    kind: ExprKind::Name(Ident {
                        name: "panic".into(),
                        span: at,
                    }),
                    span: at,
                }),
                args: vec![Arg {
                    name: None,
                    value: Expr {
                        kind: ExprKind::Error,
                        span: Span::at(at.end),
                    },
                }],
            },
            span: at,
        }
    }

    // ---------------------------------------------------------------- `c ? a : b`

    /// At a `?`: is it `c ? a : b`'s, and not the one that returns early? What follows says:
    /// a value right after a `?` is never valid, and where it could also go on from `x?`
    /// (`x?(1)`, `x? - 1`, `x?[0]`), the `:` of the same depth does, unless that `:` could be
    /// a map's.
    pub(super) fn ternary_ahead(&self) -> bool {
        let plain = self.value_at(1);
        let open = matches!(
            self.peek_n(1),
            TokenKind::Punct(P::LParen | P::LBracket | P::LBrace | P::Minus)
        );
        if !plain && (!open || self.colon_ends) {
            return false;
        }
        let mut depth = 0usize;
        for i in 1..LOOK {
            match self.peek_n(i) {
                TokenKind::Punct(P::LParen | P::LBracket | P::LBrace) => depth += 1,
                TokenKind::Punct(P::RParen | P::RBracket | P::RBrace) => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                TokenKind::Punct(P::Colon) if depth == 0 => return true,
                TokenKind::Punct(P::Semi | P::Comma) if depth == 0 => return false,
                TokenKind::Eof => return false,
                _ => {}
            }
        }
        plain
    }

    /// A `?` that is Cairn's own.
    pub(super) fn at_try(&self) -> bool {
        self.at(P::Question) && !self.ternary_ahead()
    }

    /// Runs `f` where a `:` ends the expression (`ends`), or inside brackets of its own,
    /// where it can't.
    pub(super) fn with_colon<T>(&mut self, ends: bool, f: impl FnOnce(&mut Self) -> T) -> T {
        let saved = std::mem::replace(&mut self.colon_ends, ends);
        let r = f(self);
        self.colon_ends = saved;
        r
    }

    /// `c ? a : b`, from its `?`: the `if` it stands for. `from` is the condition's first
    /// token.
    #[inline(never)]
    pub(super) fn ternary(&mut self, start: Span, from: usize, cond: Expr) -> PResult<Expr> {
        let bracketed = self.punct_at(from, P::LParen)
            && self.closes(from).is_some_and(|close| close + 1 == self.pos);
        let q = self.bump().span;
        let d = Diagnostic::error("C0130", TERNARY, q)
            .with_label("`if` gives a value: `if (c) a else b`");
        let then = self.with_colon(true, |p| p.expr())?;
        let colon = self.span();
        if !self.eat(P::Colon) {
            self.habit(d);
            return Err(());
        }
        let other = self.with_colon(false, |p| p.expr())?;
        let mut edits = Vec::new();
        // `(x > 2) ? ...` has its brackets already.
        let (open, close) = if bracketed { ("if ", "") } else { ("if (", ")") };
        edits.push(self.edit(start.start, start.start, open));
        // The `?` goes, with the space before it.
        let gap = Span {
            start: cond.span.end,
            end: q.start,
        };
        let space = if then.span.start > q.end { "" } else { " " };
        if self.text(gap).chars().all(|c| c == ' ') {
            edits.push(self.edit(gap.start, q.end, format!("{close}{space}")));
        } else {
            edits.push(self.edit(gap.start, gap.start, close));
            edits.push(self.edit(q.start, q.end, space));
        }
        let mut word = String::from("else");
        if then.span.end == colon.start {
            word.insert(0, ' ');
        }
        if other.span.start == colon.end {
            word.push(' ');
        }
        edits.push(self.edit(colon.start, colon.end, word));
        self.habit(d.with_certain_fix("write it as an `if`", edits));
        Ok(self.mk(
            ExprKind::If {
                cond: Box::new(cond),
                then: Box::new(then),
                otherwise: Some(Box::new(other)),
            },
            start,
        ))
    }

    fn punct_at(&self, pos: usize, p: P) -> bool {
        self.toks
            .get(pos)
            .is_some_and(|t| t.kind == TokenKind::Punct(p))
    }

    /// The token that closes the bracket at `pos`, looking a little way only.
    fn closes(&self, pos: usize) -> Option<usize> {
        let mut depth = 0usize;
        for (i, t) in self.toks.iter().enumerate().skip(pos).take(LOOK) {
            match t.kind {
                TokenKind::Punct(P::LParen | P::LBracket | P::LBrace) => depth += 1,
                TokenKind::Punct(P::RParen | P::RBracket | P::RBrace) => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        None
    }

    // ---------------------------------------------------------------- operators

    /// An operator of another language after a value, at this level of `binary`.
    pub(super) fn foreign_operator(&self, level: usize) -> Option<Foreign> {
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

    fn can_start_at(&self, n: usize) -> bool {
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
    pub(super) fn foreign_assign(&self) -> Option<(&'static str, usize)> {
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
    pub(super) fn assign_foreign(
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
                let d = d.with_label("write the whole assignment");
                // The value isn't worked out when it isn't needed, as here.
                match (&target.kind, &value.kind) {
                    (ExprKind::Name(_), ExprKind::Binary { .. }) => d,
                    (ExprKind::Name(_), _) => d.with_certain_fix("write it out", vec![edit]),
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

    /// Takes `n` tokens and gives the span they cover.
    fn take(&mut self, n: usize) -> Span {
        let first = self.span();
        for _ in 0..n {
            self.bump();
        }
        self.since(first)
    }

    #[inline(never)]
    pub(super) fn foreign_binary(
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
                let cairn = type_name(&written).map_or(written.as_str(), |(c, _)| c);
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
                    d = d.with_certain_fix(format!("use `{cairn}(...)`"), edits);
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
    fn bits(
        &mut self,
        written: &'static str,
        at: Span,
        lhs: Expr,
        rhs: Expr,
        start: Span,
    ) -> Expr {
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
        let d = match bools {
            true if !regroups => d.with_certain_fix(message, edits),
            true => d.with_fix(message, edits),
            false => d
                .with_fix(message, edits)
                .with_note("between numbers there is nothing to write yet: Cairn has no operators on bits"),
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
    pub(super) fn at_is_not(&self) -> bool {
        self.word(0, "not") && self.value_at(1)
    }

    #[inline(never)]
    pub(super) fn is_not(&mut self, start: Span, lhs: Expr) -> PResult<Expr> {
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
                .with_note("to leave when it doesn't match and use its names after, write `let Some(v) = x else { return ...; };`")
                .with_certain_fix("write `!(x is ...)`", edits);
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
    pub(super) fn foreign_prefix(&mut self) -> Option<PResult<Expr>> {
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
                Diagnostic::error("C0101", format!("unexpected character `{}`", p.as_str()), start)
                    .with_fix("remove it", vec![self.edit(start.start, start.end, "")]),
            );
            return Some(self.unary());
        }
        let d = match p {
            P::Amp | P::Star if self.value_at(1) || self.can_start_at(1) => {
                self.bump();
                if self.word(0, "mut") && self.is_name(1) {
                    self.bump();
                }
                let gone = self.edit(start.start, self.span().start, "");
                let what = if p == P::Amp { "references" } else { "pointers" };
                Diagnostic::error("C0130", format!("Cairn has no {what}"), start)
                    .with_label("Rust's or C's")
                    .with_note("lists, maps and classes are shared when they are passed, and nothing marks it")
                    .with_certain_fix("remove it", vec![gone])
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
                self.habit(
                    Diagnostic::error("C0130", format!("`{sign}` goes after the name"), start)
                        .with_label("a statement of its own")
                        .with_certain_fix(format!("write `x{sign}`"), edits),
                );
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
        let wide = matches!(e.kind, ExprKind::Binary { .. } | ExprKind::Is { .. })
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
    pub(super) fn at_power(&self) -> bool {
        self.punct(0, P::Star) && self.glued(0) && self.punct(1, P::Star)
    }

    #[inline(never)]
    pub(super) fn power(&mut self, start: Span, lhs: Expr) -> PResult<Expr> {
        let at = self.take(2);
        let rhs = self.unary()?;
        let d = Diagnostic::error("C0130", "Cairn has no `**`", at)
            .with_label("`x * x`, or `Math.Pow(x, y)` for the rest");
        // The one power that is the same for every kind of number.
        let square = self.text(rhs.span) == "2" && matches!(lhs.kind, ExprKind::Name(_));
        self.habit(match square {
            true => {
                let edit = self.edit(at.start, rhs.span.end, format!("* {}", self.text(lhs.span)));
                d.with_certain_fix("multiply it by itself", vec![edit])
            }
            false => d.with_note("`Math.Pow` takes two `double`s and gives one: `Math.Pow(double(n), 3.0)`"),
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

    // ---------------------------------------------------------------- after a value

    /// `x switch { ... }`, and `x!`.
    pub(super) fn at_foreign_postfix(&self) -> bool {
        match self.peek() {
            TokenKind::Ident(w) => w == "switch" && self.punct(1, P::LBrace),
            TokenKind::Punct(P::Bang) => matches!(
                self.peek_n(1),
                TokenKind::Punct(
                    P::Dot | P::Semi | P::Comma | P::RParen | P::RBracket | P::RBrace
                )
            ),
            _ => false,
        }
    }

    #[inline(never)]
    pub(super) fn foreign_postfix(&mut self, start: Span, e: Expr) -> PResult<Expr> {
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
        self.habit(d.with_certain_fix("use `match`", edits));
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
    pub(super) fn foreign_value(&mut self, name: &str) -> Option<PResult<Expr>> {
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
    pub(super) fn lambda_arrow(&mut self) -> bool {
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
            // `{x!r}`, `{x:>8}`: what Cairn's holes don't take. `{x:.2f}` is `{x:F2}`.
            let plain = text.split('{').skip(1).all(|h| {
                h.split('}')
                    .next()
                    .is_some_and(|e| !e.contains([':', '!', '=', '\'']))
            });
            let edit = vec![self.edit(start.start, start.end, "$")];
            d = match plain {
                true => d.with_certain_fix("use `$`", edit),
                false => d,
            };
        } else {
            d = d.with_note("in `\"\"\"...\"\"\"` nothing is escaped");
        }
        self.habit(d);
        self.primary()
    }

    /// `...xs`: Cairn's `..` with a `.` right after it, which is never a range.
    pub(super) fn at_spread(&self) -> bool {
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
        let list = self.foreign_params();
        let close = self.prev_end();
        let mut edits = vec![self.edit(start.start, open.start, "")];
        edits.extend(list.edits);
        edits.push(self.edit(close, close, " =>"));
        let body = self.block()?;
        let span = body.span;
        self.habit(
            Diagnostic::error("C0130", "Cairn has no `function`", start)
                .with_label("a function without a name is a lambda: `x => { ... }`")
                .with_certain_fix("write a lambda", edits),
        );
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
    pub(super) fn closure(&mut self, start: Span) -> PResult<Expr> {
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
    pub(super) fn async_lambda(&mut self, start: Span) -> PResult<Expr> {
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
            let edit = self.edit(start.start, bang.end, "");
            self.habit(
                d.with_note("a list is written `[1, 2]`")
                    .with_certain_fix("write a list", vec![edit]),
            );
            return self.primary();
        }
        if name == "panic" && self.at(P::LParen) && self.close_of(0) == Some(2) {
            let edit = self.edit(bang.start, bang.end, "");
            self.habit(d.with_certain_fix("remove the `!`", vec![edit]));
            let args = self.args()?;
            let callee = Expr {
                kind: ExprKind::Name(Ident {
                    name,
                    span: start,
                }),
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
                d = d.with_certain_fix("write it as Cairn does", vec![edit]);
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

    /// `new`, which Cairn doesn't have (C0112): before a type, before `[]` and `()` with the
    /// type left out, and with C#'s `{ X = 1 }` or `{ 1, 2 }` after it.
    fn new_value(&mut self, start: Span) -> Option<PResult<Expr>> {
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
                let mut d = d
                    .with_label("write the type here")
                    .with_note("as in `Point(1, 2)`, `[]` for an empty list, `[:]` for an empty map");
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
            let args = if p.at(P::Lt) { p.type_args()? } else { Vec::new() };
            Ok((path, args))
        });
        let Some((path, _)) = written else {
            return Some(self.plain_new(start, d));
        };
        let name = path.to_string();
        let cairn = type_name(&name).map_or(name.as_str(), |(c, _)| c);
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
            if cairn != "Map" && self.is_name(1) && self.punct(2, P::Eq) {
                return Some(self.initialiser(start, d, at));
            }
            self.skip_balanced();
            self.habit(
                d.with_label("Cairn has no initialiser in braces")
                    .with_note("a map is written `[\"a\": 1]`, and an empty one is `[:]`"),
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
            let mut last = braces
                .skip_while(|t| matches!(t.kind, TokenKind::Punct(P::LParen | P::RParen)));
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
            (open.end, args.first().and_then(|a| a.name.as_ref()).map(|n| n.span.start)),
            (args.last().map_or(close.start, |a| a.value.span.end), Some(close.start)),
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
        if !self.text(ty).chars().all(|c| c.is_alphanumeric() || c == '_') {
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

    /// `{ x: 1, y: 2 }`, a JavaScript object: no block starts with a name and a `:`.
    pub(super) fn at_object(&self) -> bool {
        self.punct(0, P::LBrace)
            && self.punct(2, P::Colon)
            && matches!(self.peek_n(1), TokenKind::Ident(_) | TokenKind::Str { .. })
    }

    #[inline(never)]
    pub(super) fn object(&mut self, start: Span) -> PResult<Expr> {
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
    pub(super) fn at_named_params(&self) -> bool {
        self.punct(0, P::LParen) && self.is_name(1) && self.punct(2, P::Colon)
    }

    #[inline(never)]
    pub(super) fn named_lambda(&mut self, start: Span) -> PResult<Expr> {
        let list = self.foreign_params();
        let close = self.prev_end();
        let mut edits = list.edits;
        if self.eat(P::Colon) {
            let ty = self.ty()?;
            edits.push(self.edit(close, ty.span.end, ""));
        }
        let d = Diagnostic::error("C0130", TYPE_FIRST, self.span_of_first(start))
            .with_label("written `int x`, not `x: int`");
        self.habit(match list.typed {
            true => d.with_certain_fix("put the types first", edits),
            false => d,
        });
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
    pub(super) fn yield_word(&mut self, start: Span) -> Option<PResult<Expr>> {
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
            return Some(self.expr().map(|e| self.mk(ExprKind::Yield(Box::new(e)), start)));
        }
        self.habit(
            d.with_label("a stream ends at a `return;`").with_certain_fix(
                "use `return`",
                vec![self.edit(start.start, word.end, "return")],
            ),
        );
        Some(Ok(self.mk(ExprKind::Return(None), start)))
    }

    /// `$"{x > 2 ? "a" : "b"}"`: the lexer took what is after the `:` for a format. Where the
    /// hole holds a `? :`, it is the whole of it, up to its `}`.
    pub(super) fn ternary_in_hole(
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
    pub(super) fn after_question(&self) -> bool {
        self.pos >= 2
            && self.punct_at(self.pos - 2, P::Question)
            && self
                .close_of(0)
                .is_some_and(|close| self.punct(close + 1, P::Colon))
    }

    /// `int[]`, at the `[`: no type of Cairn's goes on with one, and no value is `x[]`.
    pub(super) fn at_array(&self) -> bool {
        self.punct(0, P::LBracket) && self.punct(1, P::RBracket)
    }

    pub(super) fn array(&mut self, ty: Type, start: Span) -> Type {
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
    pub(super) fn type_pattern(&mut self, path: &Path) -> Option<Pattern> {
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
    pub(super) fn or_patterns(&mut self) -> PResult<Vec<Pattern>> {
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

const TYPE_FIRST: &str = "a parameter's type comes before its name";

/// What a cast to a type that isn't a number should have been.
pub(super) fn cast_note(ty: &str) -> &'static str {
    match ty {
        "string" => "any value becomes text with `.ToString()` or `$\"{value}\"`",
        "bool" => "a value isn't a `bool` by being cast: compare it, as in `count != 0`",
        _ => "to ask which case of an enum a value is, use a pattern: `if (shape is Circle(r))`, or a `match`",
    }
}

fn bits_note(d: Diagnostic) -> Diagnostic {
    d.with_note("for a number that isn't negative, `x << n` is `x` times 2 to the `n`, `x >> n` is `x` divided by it, and `x & 1` is `x % 2`")
}

fn untyped(name: Ident, span: Span) -> Param {
    Param {
        attrs: Vec::new(),
        doc: None,
        ty: None,
        name,
        default: None,
        span,
    }
}

/// Is `e` plainly a number, from its text alone?
fn a_number(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Lit(Lit::Int { .. } | Lit::Float { .. })
        | ExprKind::Unary { op: UnOp::Neg, .. } => true,
        ExprKind::Binary { op, .. } => {
            matches!(op, BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem)
        }
        ExprKind::Field { name, .. } => matches!(name.name.as_str(), "Count" | "Length"),
        ExprKind::Call { callee, args } => match &callee.kind {
            ExprKind::Name(id) => matches!(id.name.as_str(), "int" | "long" | "byte"),
            // An operator on bits, read just now.
            ExprKind::Error => args.iter().any(|a| a_number(&a.value)),
            _ => false,
        },
        _ => false,
    }
}

/// Is `e` plainly a `bool`, from its text alone?
fn a_bool(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Lit(Lit::Bool(_)) | ExprKind::Unary { op: UnOp::Not, .. } => true,
        ExprKind::Is { .. } => true,
        ExprKind::Binary { op, .. } => matches!(
            op,
            BinOp::Eq
                | BinOp::Ne
                | BinOp::Lt
                | BinOp::Gt
                | BinOp::Le
                | BinOp::Ge
                | BinOp::And
                | BinOp::Or
        ),
        _ => false,
    }
}

/// A value that can be put anywhere as it is written: nothing in it holds looser than `.`.
fn simple(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Lit(_) | ExprKind::Name(_) | ExprKind::This | ExprKind::List(_) => true,
        ExprKind::Field { base, .. } | ExprKind::Index { base, .. } => simple(base),
        ExprKind::Call { callee, .. } => simple(callee),
        _ => false,
    }
}
