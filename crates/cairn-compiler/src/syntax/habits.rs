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
//! This file has `c ? a : b` and what the others share. In `habits/`, `operators.rs` has the
//! operators, `values.rs` what a value starts with or goes on with, `new.rs` its `new`,
//! `stmts.rs` and `flow.rs` the statements, `functions.rs`, `items.rs` and `top.rs` the
//! declarations, and `text.rs` the lexer's part.

use super::*;

#[path = "habits/flow.rs"]
mod flow;
#[path = "habits/functions.rs"]
mod functions;
#[path = "habits/items.rs"]
mod items;
#[path = "habits/new.rs"]
mod new;
#[path = "habits/operators.rs"]
mod operators;
#[path = "habits/stmts.rs"]
mod stmts;
#[path = "habits/top.rs"]
mod top;
#[path = "habits/values.rs"]
mod values;

/// How many tokens a look ahead reads at most.
const LOOK: usize = 256;

/// What is said of `for (x of xs)` and `foreach (x of xs)`, whose fix the checker makes a guess
/// where a string is gone over.
pub const LOOP: &str = "a loop over a list is a `foreach`";
pub const LOOP_TYPE: &str = "a `foreach` has no type before its name";
pub const LOOP_WORD: &str = "a `foreach` is written with `in`";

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
        "Dictionary" | "HashMap" | "IDictionary" => ("Map", true),
        // One kept in the order of its keys, as Cairn's isn't.
        "BTreeMap" | "SortedDictionary" => ("Map", false),
        "HashSet" => ("Set", true),
        "Queue" | "Stack" | "VecDeque" => ("Deque", false),
        "Promise" | "Future" => ("Task", true),
        "Nullable" | "Optional" => ("Option", true),
        "Void" => ("void", true),
        _ => return None,
    })
}

/// `type_name`, for the parser, which can't see what the rest of a project declares: only the
/// names nobody gives a type of their own.
fn sure_name(name: &str) -> Option<&'static str> {
    let (cairn, certain) = type_name(name)?;
    (certain || name.starts_with(|c: char| c.is_ascii_lowercase())).then_some(cairn)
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

    /// Cairn's name for another language's type, unless this file declares one called that.
    /// Where it isn't quite the same type (`uint`), what is written around it is a guess.
    fn cairn_name(&mut self, name: &str) -> Option<&'static str> {
        let cairn = sure_name(name)?;
        if self.own_types().contains(name) {
            return None;
        }
        self.doubtful |= name != "number" && type_name(name).is_some_and(|(_, sure)| !sure);
        Some(cairn)
    }

    /// `d` with a fix that is certain unless a type in it was a guess since `doubtful` was
    /// last cleared.
    fn typed_fix(
        &mut self,
        d: Diagnostic,
        message: impl Into<String>,
        edits: Vec<Edit>,
    ) -> Diagnostic {
        match std::mem::take(&mut self.doubtful) {
            true => d.with_fix(message, edits),
            false => d.with_certain_fix(message, edits),
        }
    }

    /// The token before this one, if there is one.
    fn before(&self) -> Option<&TokenKind> {
        self.pos.checked_sub(1).map(|i| &self.toks[i].kind)
    }

    /// The names of the enums this file declares.
    fn own_enum(&self, name: &str) -> bool {
        self.toks.windows(2).any(|t| {
            t[0].kind == TokenKind::Kw(Kw::Enum)
                && matches!(&t[1].kind, TokenKind::Ident(n) if n == name)
        })
    }

    /// The names of the types this file declares, looked for once. What is inside a string's
    /// braces is read by a parser of its own, which is handed them.
    pub(super) fn own_types(&mut self) -> std::rc::Rc<std::collections::HashSet<String>> {
        if let Some(own) = &self.own_types {
            return own.clone();
        }
        let own = self.toks.windows(2).filter_map(|t| {
            let TokenKind::Ident(name) = &t[1].kind else {
                return None;
            };
            let declares = match &t[0].kind {
                TokenKind::Kw(k) => {
                    matches!(k, Kw::Class | Kw::Record | Kw::Enum | Kw::Interface)
                }
                TokenKind::Ident(w) => matches!(w.as_str(), "struct" | "type"),
                _ => false,
            };
            declares.then(|| name.clone())
        });
        let own = std::rc::Rc::new(own.collect());
        self.own_types = Some(std::rc::Rc::clone(&own));
        own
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
        let (open, close) = if bracketed {
            ("if ", "")
        } else {
            ("if (", ")")
        };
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

    /// Takes `n` tokens and gives the span they cover.
    fn take(&mut self, n: usize) -> Span {
        let first = self.span();
        for _ in 0..n {
            self.bump();
        }
        self.since(first)
    }
}

const TYPE_FIRST: &str = "a parameter's type comes before its name";

/// What a cast to a type that isn't a number should have been.
pub(super) fn cast_note(ty: &str) -> &'static str {
    match ty {
        "string" => "any value becomes text with `.ToString()` or `$\"{value}\"`",
        "bool" => "a value isn't a `bool` by being cast: compare it, as in `count != 0`",
        _ => "to ask which case of an enum a value is, use a `match`, `match (shape) { Circle(r) => r, _ => 0.0 }`, or a pattern, `if (shape is Circle(r)) { ... }`",
    }
}

fn bits_note(d: Diagnostic) -> Diagnostic {
    d.with_note("for a number that isn't negative, 2 to the `n` is `int(Math.Pow(2.0, double(n)))`: `x << n` is `x` times it, `x >> n` is `x` divided by it, and `x & 1` is `x % 2`")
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

/// Does a type have a part nothing in Cairn says (`"circle"`, `string | number`)?
fn holds_unknown(ty: &Type) -> bool {
    crate::syntax::outline::type_str(ty)
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|word| word == "_")
}

/// How a program reads a file, for somebody who wrote another language's way (decision 0132).
pub const FILES: &str = "a file is read with `(await Fs.ReadText(\"data/a.txt\"))?`: `using Std.Fs;` and `uses Fs.Read;` go at the top of the file, and `cairn run --grant \"Fs.Read(./data)\" main.crn` lets it into the folder";
/// How a program has what it was started with.
pub const HANDED: &str = "what a program is handed is `args`, a `List<string>` of what follows `--`: `cairn run main.crn -- a.txt`";
/// How a program reads what is typed or piped into it.
pub const TYPED: &str = "a line of the input is `await Console.ReadLine()`, a `string?` that is `None` once there is no more: `uses Stdin;` goes at the top of the file, and `cairn run --grant Stdin main.crn` lets it";

/// How a program gets at what else Node has of its own (`docs/your-own-program.md`).
pub const NODE: &str = "what Node has of its own comes through a few lines of JavaScript you write: in `host.mjs`, `import { cpus } from \"node:os\";` and `export const cores = () => cpus().length;`";
pub const NODE_HERE: &str = "then here, `uses Ffi;` and `[Js(\"cores\", module: \"host\")] extern Result<int, JsError> Cores() uses Ffi;`, run with `cairn run --module host=./host.mjs --grant Ffi main.crn`";

/// What to do in place of `import ... from "m"` or `require("m")`, where `m` is Node's own.
pub fn of_node(module: &str) -> Vec<String> {
    match module.strip_prefix("node:").unwrap_or(module) {
        "fs" | "fs/promises" => vec![FILES.into()],
        "process" => vec![HANDED.into()],
        "readline" | "readline/promises" => vec![TYPED.into()],
        _ => vec![NODE.into(), NODE_HERE.into()],
    }
}

/// `a.b.c`, and nothing else.
fn dotted(text: &str) -> bool {
    !text.is_empty()
        && text.split('.').all(|part| {
            part.starts_with(|c: char| c.is_alphabetic() || c == '_')
                && part.chars().all(|c| c.is_alphanumeric() || c == '_')
        })
}

/// Can working `text` out do anything besides give its value? A call may, and an index may
/// stop the program.
fn may_act(text: &str) -> bool {
    text.contains(['(', '['])
}

/// The names a pattern gives.
fn names_in(p: &Pattern, out: &mut Vec<String>) {
    match &p.kind {
        PatternKind::Name(n) => out.push(n.name.clone()),
        PatternKind::Case {
            args: Some(parts), ..
        }
        | PatternKind::Tuple(parts)
        | PatternKind::List { items: parts, .. } => parts.iter().for_each(|p| names_in(p, out)),
        _ => {}
    }
}

/// A division of whole numbers written out, `5 / 2`: 2 in C# whatever it is put in, and 2.5
/// here where a `double` is wanted.
fn whole_division(e: &Expr) -> bool {
    fn whole(e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Lit(Lit::Int { .. }) => true,
            ExprKind::Unary { expr, .. } => whole(expr),
            ExprKind::Binary { lhs, rhs, .. } => whole(lhs) && whole(rhs),
            _ => false,
        }
    }
    match &e.kind {
        ExprKind::Binary { op, lhs, rhs } => {
            (*op == BinOp::Div && whole(lhs) && whole(rhs))
                || whole_division(lhs)
                || whole_division(rhs)
        }
        ExprKind::Unary { expr, .. } => whole_division(expr),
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
