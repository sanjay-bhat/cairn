//! The parser: tokens to syntax tree, following the grammar sketch in spec chapter 1.
//!
//! Hand-written recursive descent with precedence climbing for binary operators. Where the
//! grammar is ambiguous without looking ahead (generic arguments vs `<`, lambdas vs
//! parentheses, attributes vs list literals, declarations vs expression statements) the
//! parser tries one reading and backs out if it doesn't fit.

use super::ast::*;
use super::lexer::{lex_range, Kw, StrPart, Token, TokenKind, P, RESERVED};
use crate::diag::{Diagnostic, Edit, Span};

#[path = "habits.rs"]
mod habits;
use habits::cast_note;
pub use habits::{of_node, type_name, FILES, HANDED, LOOP, LOOP_TYPE, LOOP_WORD, TYPED};

type PResult<T> = Result<T, ()>;

/// Parses a whole file. Always returns a tree; errors are in the diagnostics.
/// What the formatter can't tell from tokens alone, as the places of the tokens meant:
/// the `<` and `>` that enclose type arguments (not the ones that compare), the `:`
/// before interfaces and `where` bounds (not the one in `x: int`), a `??` that is two
/// optionals (`int??`), and a `-` that negates in an expression. `None` if the file
/// doesn't parse.
pub fn type_brackets(src: &str) -> Option<Vec<u32>> {
    crate::with_big_stack(|| {
        let (toks, diags) = super::lexer::lex(src);
        let mut p = Parser::new(src, toks);
        p.file();
        let clean = !diags.iter().chain(&p.diags).any(Diagnostic::is_error);
        clean.then_some(p.angles)
    })
}

pub fn parse_file(src: &str) -> (File, Vec<Diagnostic>) {
    parse_file_at(src, 0)
}

/// Parses a file of a project: every span is moved up by `base`, the start of the file's
/// own range of offsets (`diag::file_base`), so that no two files' spans are equal.
pub fn parse_file_at(src: &str, base: u32) -> (File, Vec<Diagnostic>) {
    parse_file_with(src, base, &|_| None)
}

/// The same, with each name `other` gives another for read as that one.
pub fn parse_file_with(
    src: &str,
    base: u32,
    other: &(dyn Fn(&str) -> Option<String> + Sync),
) -> (File, Vec<Diagnostic>) {
    // Checking takes a few hundred bytes of memory for each byte of source. A file far
    // larger than any program is refused before it costs anything: the editor, the agent
    // server and the playground all take text from whoever is on the other end.
    if let Some(mut diag) = too_large(src) {
        let (file, _) = parse_file("");
        diag.span = Span::at(base);
        return (file, vec![diag]);
    }
    crate::with_big_stack(|| {
        let (mut toks, mut diags) = lex_range(src, 0, src.len(), base);
        for t in &mut toks {
            if let TokenKind::Ident(name) = &mut t.kind {
                if let Some(read) = other(name) {
                    *name = read;
                }
            }
        }
        // WebAssembly holds a program's text as names, and a name has a largest size.
        for t in &toks {
            let TokenKind::Str { parts, .. } = &t.kind else {
                continue;
            };
            let long = parts.iter().any(
                |p| matches!(p, super::lexer::StrPart::Text(text) if text.len() > MAX_STRING_BYTES),
            );
            if long {
                diags.push(
                    Diagnostic::error("C0116", "this string is too long", t.span)
                        .with_label(format!(
                            "one piece of text can be at most {} KB",
                            MAX_STRING_BYTES / 1024
                        ))
                        .with_note(
                            "build it from shorter pieces, or keep the data outside the program",
                        ),
                );
            }
        }
        // Where each brace is, for finding a lost `}` by the indentation afterwards.
        let braces: Vec<(Span, i8)> = toks
            .iter()
            .map(|t| {
                let kind = match t.kind {
                    TokenKind::Punct(P::LBrace) => 1,
                    TokenKind::Punct(P::RBrace) => -1,
                    _ => 0,
                };
                (t.span, kind)
            })
            .collect();
        let mut p = Parser::new(src, toks);
        p.base = base;
        let file = p.file();
        // `expected `}`, found the end of the file` says where the parser gave up, which is
        // the end; the brace was lost much earlier. The indentation says where.
        if let Some(i) = p.diags.iter().position(|d| {
            d.code == "C0110" && d.message == "expected `}`, found the end of the file"
        }) {
            if let Some(found) = lost_brace(src, base, &braces) {
                p.diags[i] = found;
            }
        }
        if p.spent {
            // The report may have been made inside a look-ahead, which forgets its errors.
            p.diags.retain(|d| d.message != SPENT);
            let end = src.len() as u32 + base;
            p.diags.push(
                Diagnostic::error("C0116", SPENT, Span { start: end, end })
                    .with_label("the parser stopped here")
                    .with_note("something in this file made the parser read the same text over and over; split it into smaller pieces"),
            );
        }
        diags.append(&mut p.diags);
        diags.sort_by_key(|d| d.span.start);
        (file, diags)
    })
}

/// The `{` that was never closed, found as Ruby's `syntax_suggest` finds one: a line that
/// starts no deeper than the line with an open `{`, and isn't its `}`, means the block
/// ended there without one. The error points at the `{`, and its fix (a guess) puts the
/// `}` after the block's last line, at the `{` line's indentation.
fn lost_brace(src: &str, base: u32, tokens: &[(Span, i8)]) -> Option<Diagnostic> {
    let local = |s: Span| (s.start - base) as usize;
    let line_start = |at: usize| src[..at].rfind('\n').map_or(0, |i| i + 1);
    let indent_of = |start: usize| {
        src[start..]
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .map(|c| if c == '\t' { 4 } else { 1 })
            .sum::<usize>()
    };
    // Each open `{`: where it is, the start of its line, that line's indentation, and
    // whether any line inside it was deeper. Without that, the file doesn't show its blocks
    // by indentation, and nothing can be said from it.
    let mut open: Vec<(Span, usize, usize, bool)> = Vec::new();
    let mut last_line = usize::MAX;
    let mut prev_end = 0;
    for &(span, kind) in tokens {
        let at = local(span);
        if at >= src.len() {
            break;
        }
        let start = line_start(at);
        let first_on_line = start != last_line;
        if first_on_line {
            last_line = start;
            let indent = indent_of(start);
            if let Some(top) = open.last_mut() {
                if indent > top.2 {
                    top.3 = true;
                }
            }
            if let Some(&(brace, brace_line, brace_indent, deeper)) = open.last() {
                if kind != -1 && indent <= brace_indent && start != brace_line {
                    if !deeper {
                        return None;
                    }
                    let fix_at = prev_end;
                    let pad: String = src[brace_line..]
                        .chars()
                        .take_while(|c| *c == ' ' || *c == '\t')
                        .collect();
                    let resumed = src[..start].matches('\n').count() + 1;
                    return Some(
                        Diagnostic::error("C0110", "this `{` is never closed", brace)
                            .with_label("opened here")
                            .with_note(format!(
                                "the code goes back to this line's indentation at line {resumed} without a `}}`"
                            ))
                            .with_fix(
                                "close it after its last line",
                                vec![Edit {
                                    span: Span::at(fix_at as u32 + base),
                                    replacement: format!("\n{pad}}}"),
                                }],
                            ),
                    );
                }
            }
        }
        match kind {
            1 => open.push((span, line_start(at), indent_of(line_start(at)), false)),
            -1 => {
                open.pop();
            }
            _ => {}
        }
        prev_end = (span.end - base) as usize;
    }
    None
}

/// The error for a file over `MAX_SOURCE_BYTES`, if this is one.
pub fn too_large(src: &str) -> Option<Diagnostic> {
    larger_than(src, MAX_SOURCE_BYTES)
}

/// The same, for a host that reads less: `most` bytes.
pub fn larger_than(src: &str, most: usize) -> Option<Diagnostic> {
    if src.len() <= most {
        return None;
    }
    Some(
        Diagnostic::error(
            "C0119",
            format!(
                "this file is too large to compile: it is {} bytes, and the most is {}",
                src.len(),
                if most < 1024 * 1024 {
                    format!("{} KB", most / 1024)
                } else {
                    format!("{} MB", most / (1024 * 1024))
                }
            ),
            Span { start: 0, end: 0 },
        )
        .with_note("split it into smaller files, or keep large data outside the program"),
    )
}

/// The largest source file the compiler reads.
pub const MAX_SOURCE_BYTES: usize = 2 * 1024 * 1024;

/// How many tokens the parser may read for each token in the file, plus a little for small
/// files. It looks ahead in a few places and reads those tokens twice; ordinary code stays
/// under three. Past this, the file is built to waste time, and parsing stops.
const MAX_READS_PER_TOKEN: usize = 64;

/// Brackets inside brackets are each looked ahead through (is this a lambda's parameter
/// list?), which costs the nesting depth for each token and is already bounded by
/// `MAX_NESTING`: this much is spare for that, whatever the file's size.
const SPARE_READS: usize = 2_000_000;

const SPENT: &str = "this file takes too much work to read";

/// The longest piece of text in a string literal, in bytes.
const MAX_STRING_BYTES: usize = 64 * 1024;

/// How many `?` one type may end in. Nobody means the ninth.
const MAX_OPTIONALS: usize = 8;

/// Type parameters one declaration may have. Real ones have a few, and each use of a type
/// works through all of them for each of its fields: sixteen hundred took twenty seconds.
const MAX_GENERICS: usize = 64;

/// How deeply expressions, blocks, patterns and types may nest before the parser gives up.
#[cfg(not(target_family = "wasm"))]
const MAX_NESTING: usize = 1024;

/// In the browser the compiler runs on the engine's own stack, which is far smaller than
/// the one `cairn` gives itself and can't be asked for: the limits are lower there, so
/// that deep code gets this error and not a stopped compiler.
#[cfg(target_family = "wasm")]
const MAX_NESTING: usize = 200;

/// How deep the syntax tree may get in all, counting each operator or `.member` in a chain
/// (`a + b + ...`) as a level. Chains are parsed in a loop but still build a tree as deep as
/// they are long, which the checker walks and Rust drops recursively; this keeps both well
/// inside their stacks, including chains inside chains.
#[cfg(not(target_family = "wasm"))]
const MAX_CHAIN: usize = 10_000;

#[cfg(target_family = "wasm")]
const MAX_CHAIN: usize = 500;

struct Parser<'a> {
    src: &'a str,
    toks: Vec<Token>,
    /// Where this file's offsets start: every token's span is `base` past its place in `src`.
    base: u32,
    pos: usize,
    diags: Vec<Diagnostic>,
    depth: usize,
    /// Links in the operator and member chains being parsed, counted towards `MAX_CHAIN`.
    chain_depth: usize,
    /// In a `match` guard, `x => ...` ends the guard instead of starting a lambda.
    in_guard: bool,
    /// After a "nested too deeply" error, the rest of that declaration's errors are noise.
    quiet: bool,
    /// Where each `<` or `>` used as a type bracket starts.
    angles: Vec<u32>,
    /// Tokens read so far, look-aheads included.
    reads: usize,
    /// Set once `reads` passes its limit: from then on every token is the end of the file.
    spent: bool,
    /// A statement that began like a block (`if`, `match`, `{`) and turned out to be an
    /// ordinary expression: where it started and ended, what it was and what it reported.
    /// The expression parser takes it from here and doesn't read it a second time.
    kept: Option<(usize, usize, Expr, Vec<Diagnostic>)>,
    /// Whether an item starts at a `[`, by token position: asked more than once when
    /// attributes hold blocks that hold attributes.
    item_at: std::collections::HashMap<usize, bool>,
    /// A `:` ends the expression being read (a map's key, the middle of `c ? a : b`), so one
    /// further on says nothing about a `?` (`habits.rs`).
    colon_ends: bool,
    /// In a C# `switch`, whose `break` ends a case and not a loop.
    in_switch: bool,
    /// Where the statement being read starts, and how many errors a look ahead began with: a
    /// habit written twice in one statement is one error, unless it would be said in what a
    /// look ahead takes back.
    statement_at: u32,
    habit_floor: usize,
    /// The type written for the value being read, for C#'s `List<int> xs = new();`.
    wanted: Option<String>,
    /// Names of `type X = ...;` lines, which were said not to be Cairn's.
    unknown_types: std::collections::HashSet<String>,
    /// The types this file declares, once asked for.
    own_types: Option<std::rc::Rc<std::collections::HashSet<String>>>,
    /// Where each `Task` is that C# writes as an `async` function's type, once looked for.
    task_types: Option<std::collections::HashSet<usize>>,
    /// Another language's name for a type was just written as the nearest of Cairn's, which
    /// isn't quite it (`uint`, `char`), so what is written around it is a guess.
    doubtful: bool,
}

/// What kind of body a member is being parsed in; decides which member forms are allowed.
#[derive(Clone, Copy, PartialEq)]
enum Ctx<'n> {
    /// Top level or inside a block.
    Free,
    /// Class, record or enum body; the name is needed to recognise constructors.
    Type(&'n str),
    Interface,
    Extend,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str, toks: Vec<Token>) -> Parser<'a> {
        Parser {
            src,
            toks,
            base: 0,
            pos: 0,
            diags: Vec::new(),
            depth: 0,
            chain_depth: 0,
            in_guard: false,
            quiet: false,
            angles: Vec::new(),
            reads: 0,
            spent: false,
            kept: None,
            item_at: std::collections::HashMap::new(),
            colon_ends: false,
            in_switch: false,
            statement_at: 0,
            habit_floor: 0,
            wanted: None,
            unknown_types: std::collections::HashSet::new(),
            own_types: None,
            task_types: None,
            doubtful: false,
        }
    }

    /// Runs `f` one nesting level deeper, failing cleanly past `MAX_NESTING`.
    fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> PResult<T>) -> PResult<T> {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            self.depth -= 1;
            // One report per declaration; `quiet` is reset for each.
            let first = !self.quiet;
            self.quiet = true;
            if first {
                self.diags.push(
                    Diagnostic::error("C0116", "this is nested too deeply", self.span())
                        .with_label("split it into smaller pieces")
                        .with_note(format!(
                            "the parser stops at {MAX_NESTING} levels, and a bracket or block can take more than one (about {} brackets inside each other is the most)",
                            MAX_NESTING / 2 - 12
                        )),
                );
            }
            return Err(());
        }
        let r = f(self);
        self.depth -= 1;
        r
    }

    /// Counts one more link in an operator or member chain, failing cleanly past `MAX_CHAIN`.
    fn chain_link(&mut self, links: &mut usize) -> PResult<()> {
        *links += 1;
        self.chain_depth += 1;
        if self.chain_depth + self.depth <= MAX_CHAIN {
            return Ok(());
        }
        let first = !self.quiet;
        self.quiet = true;
        if first {
            self.diags.push(
                Diagnostic::error(
                    "C0116",
                    format!("this expression chains more than {MAX_CHAIN} operations"),
                    self.span(),
                )
                .with_label("split it into smaller pieces"),
            );
        }
        Err(())
    }

    // ---------------------------------------------------------------- token helpers

    fn tok(&self) -> &Token {
        if self.spent {
            return &self.toks[self.toks.len() - 1];
        }
        &self.toks[self.pos.min(self.toks.len() - 1)]
    }

    fn peek(&self) -> &TokenKind {
        &self.tok().kind
    }

    fn peek_n(&self, n: usize) -> &TokenKind {
        if self.spent {
            return &self.toks[self.toks.len() - 1].kind;
        }
        &self.toks[(self.pos + n).min(self.toks.len() - 1)].kind
    }

    fn span(&self) -> Span {
        self.tok().span
    }

    fn prev_end(&self) -> u32 {
        if self.pos == 0 {
            0
        } else {
            self.toks[self.pos - 1].span.end
        }
    }

    fn since(&self, start: Span) -> Span {
        Span {
            start: start.start,
            end: self.prev_end().max(start.start),
        }
    }

    fn bump(&mut self) -> Token {
        let t = self.tok().clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        self.reads += 1;
        if self.reads > self.toks.len() * MAX_READS_PER_TOKEN + SPARE_READS {
            self.spent = true;
        }
        t
    }

    fn at(&self, p: P) -> bool {
        *self.peek() == TokenKind::Punct(p)
    }

    fn at_kw(&self, k: Kw) -> bool {
        *self.peek() == TokenKind::Kw(k)
    }

    fn eat(&mut self, p: P) -> bool {
        if self.at(p) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn eat_kw(&mut self, k: Kw) -> bool {
        if self.at_kw(k) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, p: P) -> PResult<Span> {
        if self.at(p) {
            Ok(self.bump().span)
        } else {
            self.error_expected(&format!("`{}`", p.as_str()));
            Err(())
        }
    }

    /// A `<` or `>` that encloses types, not one that compares; or a `:` before the
    /// interfaces a type implements or a parameter is bound by.
    fn angle(&mut self, p: P) -> PResult<Span> {
        let span = self.expect(p)?;
        self.angles.push(span.start);
        Ok(span)
    }

    fn expect_kw(&mut self, k: Kw) -> PResult<Span> {
        if self.at_kw(k) {
            Ok(self.bump().span)
        } else {
            self.error_expected(&format!("`{}`", k.as_str()));
            Err(())
        }
    }

    /// A statement-ending `;`. When it's missing, report it (with a fix) and carry on as if
    /// it were there, so the next statement still gets parsed and checked.
    fn semi(&mut self) {
        if !self.eat(P::Semi) {
            self.error_expected("`;`");
        }
    }

    fn error_expected(&mut self, what: &str) {
        if self.quiet || self.spent {
            return;
        }
        let found = self.peek().describe();
        let span = self.span();
        let mut d = Diagnostic::error("C0110", format!("expected {what}, found {found}"), span)
            .with_label(format!("expected {what}"));
        // A missing `;` or `)` is almost always at the end of the previous token.
        if what == "`;`" || what == "`)`" || what == "`,`" {
            let insert = self.prev_end();
            let ch = &what[1..what.len() - 1];
            d.span = Span::at(insert);
            d = d.with_fix(
                format!("insert `{ch}`"),
                vec![Edit {
                    span: Span::at(insert),
                    replacement: ch.into(),
                }],
            );
        }
        self.diags.push(d);
    }

    /// Runs `f`; if it fails, rewinds the tokens and drops its diagnostics (and the
    /// `quiet` they may have set, or the real parse would report nothing).
    fn attempt<T>(&mut self, f: impl FnOnce(&mut Self) -> PResult<T>) -> Option<T> {
        let (pos, n, quiet, angles) = (self.pos, self.diags.len(), self.quiet, self.angles.len());
        let floor = std::mem::replace(&mut self.habit_floor, n);
        let r = f(self);
        self.habit_floor = floor;
        match r {
            Ok(v) => Some(v),
            Err(()) => {
                self.pos = pos;
                self.diags.truncate(n);
                self.quiet = quiet;
                self.angles.truncate(angles);
                None
            }
        }
    }

    /// Runs `f` to look ahead only: always rewinds.
    fn lookahead(&mut self, f: impl FnOnce(&mut Self) -> PResult<()>) -> bool {
        let (pos, n, quiet, angles) = (self.pos, self.diags.len(), self.quiet, self.angles.len());
        let floor = std::mem::replace(&mut self.habit_floor, n);
        let ok = f(self).is_ok();
        self.habit_floor = floor;
        self.angles.truncate(angles);
        self.pos = pos;
        self.diags.truncate(n);
        self.quiet = quiet;
        ok
    }

    fn ident(&mut self) -> PResult<Ident> {
        match self.peek().clone() {
            TokenKind::Ident(name) => {
                let span = self.bump().span;
                if RESERVED.contains(&name.as_str()) {
                    self.diags.push(
                        Diagnostic::error(
                            "C0111",
                            format!("`{name}` is reserved for a later version of Cairn"),
                            span,
                        )
                        .with_label("choose another name"),
                    );
                }
                Ok(Ident { name, span })
            }
            _ => {
                self.error_expected("a name");
                Err(())
            }
        }
    }

    fn path(&mut self) -> PResult<Path> {
        let first = self.ident()?;
        let start = first.span;
        let mut segments = vec![first];
        while (self.at(P::Dot) && matches!(self.peek_n(1), TokenKind::Ident(_))) || self.at_path() {
            self.dot();
            segments.push(self.ident()?);
        }
        Ok(Path {
            segments,
            span: self.since(start),
        })
    }

    /// Skips to a likely statement boundary after an error.
    fn recover(&mut self) {
        let start = self.pos;
        loop {
            match self.peek() {
                TokenKind::Eof => return,
                TokenKind::Punct(P::Semi) => {
                    self.bump();
                    return;
                }
                TokenKind::Punct(P::RBrace) => {
                    if self.pos == start {
                        self.bump();
                    }
                    return;
                }
                TokenKind::Punct(P::LBrace) => self.skip_balanced(),
                TokenKind::Kw(
                    Kw::Record
                    | Kw::Class
                    | Kw::Enum
                    | Kw::Interface
                    | Kw::Extend
                    | Kw::Test
                    | Kw::Eval
                    | Kw::Public
                    | Kw::Private
                    | Kw::Using,
                ) if self.pos > start => return,
                _ => {
                    self.bump();
                }
            }
        }
    }

    /// Skips the rest of the declaration that started at token `start`.
    fn skip_declaration(&mut self, start: usize) {
        let mut depth: i64 = self.toks[start..self.pos]
            .iter()
            .map(|t| match t.kind {
                TokenKind::Punct(P::LBrace) => 1,
                TokenKind::Punct(P::RBrace) => -1,
                _ => 0,
            })
            .sum();
        loop {
            match self.peek() {
                TokenKind::Eof => return,
                TokenKind::Punct(P::LBrace) => depth += 1,
                TokenKind::Punct(P::RBrace) => {
                    depth -= 1;
                    if depth <= 0 {
                        self.bump();
                        self.eat(P::Semi);
                        return;
                    }
                }
                TokenKind::Punct(P::Semi) if depth <= 0 => {
                    self.bump();
                    return;
                }
                _ => {}
            }
            self.bump();
        }
    }

    fn skip_balanced(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.peek() {
                TokenKind::Eof => return,
                TokenKind::Punct(P::LBrace) => depth += 1,
                TokenKind::Punct(P::RBrace) => {
                    depth -= 1;
                    if depth == 0 {
                        self.bump();
                        return;
                    }
                }
                _ => {}
            }
            self.bump();
        }
    }

    // ---------------------------------------------------------------- files and items

    fn file(&mut self) -> File {
        let mut decls = Vec::new();
        // How many `namespace X {` are open, whose `}` closes nothing of the program's.
        let mut wrapped = 0usize;
        while *self.peek() != TokenKind::Eof {
            let before = self.pos;
            self.quiet = false;
            if self.at_namespace() {
                wrapped += usize::from(self.namespace_line());
                continue;
            }
            if wrapped > 0 && self.eat(P::RBrace) {
                wrapped -= 1;
                continue;
            }
            if let Some(declared) = self.foreign_line() {
                decls.extend(declared);
                continue;
            }
            match self.top_decl() {
                Ok(d) => {
                    if matches!(d, TopDecl::Item(_)) {
                        self.stray_semi();
                    }
                    decls.push(d);
                }
                // After "nested too deeply", abandon the whole declaration: skip to where its
                // braces balance again, so no misleading errors follow.
                Err(()) if self.quiet => self.skip_declaration(before),
                Err(()) => self.recover(),
            }
            if self.pos == before {
                self.bump();
            }
        }
        File { decls }
    }

    /// Is this C#'s `namespace Shop;` or `namespace Shop {`? A program may call something
    /// of its own `namespace`, but no other name follows one then.
    fn at_namespace(&self) -> bool {
        matches!(self.peek(), TokenKind::Ident(n) if n == "namespace")
            && matches!(self.peek_n(1), TokenKind::Ident(_))
    }

    /// Says what Cairn has instead of a `namespace` line, once, and reads on after it.
    /// Whether it opened a block, whose `}` is still to come.
    fn namespace_line(&mut self) -> bool {
        let start = self.span();
        self.bump();
        let _ = self.path();
        let mut d = Diagnostic::error("C0129", "Cairn has no `namespace` line", start)
            .with_label("a file's folder is its namespace")
            .with_note("in a project, `src/shop/cart.crn` is in the namespace `Shop`, and another file writes `using Shop;` to use what it has");
        let block = self.at(P::LBrace);
        if block {
            self.bump();
            d = d.with_note("take out `namespace ... {` and the `}` that closes it");
        } else {
            self.eat(P::Semi);
            d = d.with_fix(
                "remove the line",
                vec![Edit {
                    span: self.since(start),
                    replacement: String::new(),
                }],
            );
        }
        self.diags.push(d);
        block
    }

    fn top_decl(&mut self) -> PResult<TopDecl> {
        let start = self.span();
        if self.at_using_let() {
            return Ok(TopDecl::Stmt(self.using_stmt()?));
        }
        if self.eat_kw(Kw::Using) {
            let path = self.path()?;
            self.semi();
            return Ok(TopDecl::Using(path, self.since(start)));
        }
        if self.eat_kw(Kw::Uses) {
            let caps = self.capabilities()?;
            self.semi();
            return Ok(TopDecl::Uses(caps, self.since(start)));
        }
        let public = self.at_kw(Kw::Public) && self.capability_at(1);
        if public || self.capability_at(0) {
            if public {
                self.bump();
            }
            self.bump();
            let name = self.dotted_name()?;
            // Spaced as `class Canned : Tracker`'s, which the formatter asks the parser about.
            self.angle(P::Colon)?;
            let parent = self.dotted_name()?;
            self.semi();
            return Ok(TopDecl::Capability(CapabilityDecl {
                name,
                parent,
                public,
                span: self.since(start),
            }));
        }
        if self.at_modified_let() {
            // `public let Limit: int = 3;`: a constant, and who can use it.
            let (mut public, mut private) = (false, false);
            while self.at_kw(Kw::Public) || self.at_kw(Kw::Private) {
                (public, private) = self.visibility(public, private);
            }
            let mut stmt = self.let_stmt(true)?;
            stmt.span = self.since(start);
            if let StmtKind::Let {
                public: p,
                private: q,
                ..
            } = &mut stmt.kind
            {
                (*p, *q) = (public, private);
            }
            return Ok(TopDecl::Stmt(stmt));
        }
        if self.at_public_const() {
            return Ok(TopDecl::Stmt(self.public_const()?));
        }
        if self.at_item() {
            return Ok(TopDecl::Item(self.item(Ctx::Free)?));
        }
        Ok(TopDecl::Stmt(self.stmt()?))
    }

    /// `public const int Max = 3;`: a constant, at `public`.
    fn public_const(&mut self) -> PResult<Stmt> {
        let start = self.span();
        let public = self.bump().kind == TokenKind::Kw(Kw::Public);
        let mut stmt = self.foreign_local(true).unwrap_or(Err(()))?;
        stmt.span = self.since(start);
        if let StmtKind::Let {
            public: p,
            private: q,
            ..
        } = &mut stmt.kind
        {
            (*p, *q) = (public, !public);
        }
        Ok(stmt)
    }

    /// Is this `public` or `private` (or both, which is an error said elsewhere) before
    /// a `let` or a `var`?
    fn at_modified_let(&self) -> bool {
        let mut i = self.pos;
        while matches!(
            self.toks.get(i).map(|t| &t.kind),
            Some(TokenKind::Kw(Kw::Public | Kw::Private))
        ) {
            i += 1;
        }
        i > self.pos
            && matches!(
                self.toks.get(i).map(|t| &t.kind),
                Some(TokenKind::Kw(Kw::Let | Kw::Var))
            )
    }

    /// Takes a `public` or a `private`, and gives back what is now written. The two say
    /// opposite things, so the second is an error and changes nothing.
    fn visibility(&mut self, public: bool, private: bool) -> (bool, bool) {
        let span = self.span();
        let now_public = self.bump().kind == TokenKind::Kw(Kw::Public);
        if (public && !now_public) || (private && now_public) {
            self.diags.push(
                Diagnostic::error(
                    "C0110",
                    "`public` and `private` can't both be written",
                    span,
                )
                .with_label("one or the other")
                .with_note("`private` is for the file it is written in, `public` for other packages too, and neither for the package"),
            );
            return (public, private);
        }
        (public || now_public, private || !now_public)
    }

    /// What a `uses` clause lists: `Net, Db.Read`. A capability with a dot is one name
    /// (chapter 3).
    fn capabilities(&mut self) -> PResult<Vec<Ident>> {
        let mut out = Vec::new();
        loop {
            out.push(self.dotted_name()?);
            if !self.eat(P::Comma) {
                break;
            }
        }
        Ok(out)
    }

    /// A capability's name, `Db.Read`: one `Ident` that holds the dots.
    fn dotted_name(&mut self) -> PResult<Ident> {
        let mut cap = self.ident()?;
        while self.at(P::Dot) {
            self.bump();
            let part = self.ident()?;
            cap.name = format!("{}.{}", cap.name, part.name);
            cap.span = Span::new(cap.span.start as usize, part.span.end as usize);
        }
        Ok(cap)
    }

    /// `capability Tracker.Search : Tool;` (decision 0093). `capability` is a word only
    /// before a name, so a variable may still be called `capability`. `n`: how many words
    /// from here.
    fn capability_at(&self, n: usize) -> bool {
        matches!(self.peek_n(n), TokenKind::Ident(w) if w == "capability")
            && matches!(self.peek_n(n + 1), TokenKind::Ident(_))
    }

    /// `opaque` before `record`, `enum` or `class`. It is a word only there, so a
    /// variable may still be called `opaque`.
    fn at_opaque(&self) -> bool {
        matches!(self.peek(), TokenKind::Ident(w) if w == "opaque")
            && matches!(
                self.peek_n(1),
                TokenKind::Kw(Kw::Record | Kw::Enum | Kw::Class)
            )
    }

    /// Does an item (declaration) start here, rather than a statement?
    fn at_item(&mut self) -> bool {
        if self.at_opaque() || self.at_struct(0) || self.at_modifier(false) {
            return true;
        }
        match self.peek() {
            TokenKind::Kw(
                Kw::Public
                | Kw::Private
                | Kw::Static
                | Kw::Async
                | Kw::Record
                | Kw::Class
                | Kw::Enum
                | Kw::Interface
                | Kw::Extend
                | Kw::Extern
                | Kw::Test
                | Kw::Eval,
            ) => true,
            TokenKind::Punct(P::LBracket) => {
                let at = self.pos;
                if let Some(known) = self.item_at.get(&at) {
                    return *known;
                }
                let is = self.lookahead(|p| {
                    p.attributes()?;
                    if p.at_item() {
                        Ok(())
                    } else {
                        Err(())
                    }
                });
                self.item_at.insert(at, is);
                is
            }
            TokenKind::Ident(_) | TokenKind::Punct(P::LParen) => self.lookahead(|p| {
                p.ty()?;
                p.ident()?;
                // `ok ? Go() : Stop();` reads as a function `Go` returning an `ok?` so far.
                if p.at(P::Lt) || (p.at(P::LParen) && !p.after_question()) {
                    Ok(())
                } else {
                    Err(())
                }
            }),
            _ => false,
        }
    }

    /// How many tokens the attributes at the parser's place take, `[A(1), B] [C]`: 0 if
    /// none start here. Brackets and parentheses inside are matched, and an unclosed one
    /// stops the count at the end of the file.
    fn attributes_ahead(&self) -> usize {
        let mut n = 0;
        while matches!(self.peek_n(n), TokenKind::Punct(P::LBracket)) {
            let mut depth = 0usize;
            loop {
                match self.peek_n(n) {
                    TokenKind::Punct(P::LBracket | P::LParen) => depth += 1,
                    TokenKind::Punct(P::RBracket | P::RParen) => depth = depth.saturating_sub(1),
                    TokenKind::Eof => return n,
                    _ => {}
                }
                n += 1;
                if depth == 0 {
                    break;
                }
            }
        }
        n
    }

    fn attributes(&mut self) -> PResult<Vec<Attribute>> {
        let mut attrs = Vec::new();
        while self.at(P::LBracket) {
            let open = self.span();
            let first = attrs.len();
            self.bump();
            loop {
                let before = self.prev_end();
                let start = self.span();
                let path = self.path()?;
                let args = if self.at(P::LParen) {
                    self.args()?
                } else {
                    Vec::new()
                };
                let span = self.since(start);
                // `, B` of `[A, B]`; the first of them is put right below.
                let whole = Span::new(before as usize - 1, span.end as usize);
                attrs.push(Attribute {
                    path,
                    args,
                    span,
                    whole,
                });
                if !self.eat(P::Comma) {
                    break;
                }
            }
            self.expect(P::RBracket)?;
            let end = match attrs.get(first + 1) {
                Some(next) => next.span.start,
                // The brackets, and the space up to what is next, if it is only space.
                None => {
                    let (from, to) = (self.prev_end(), self.span().start);
                    let between = &self.src[(from - self.base) as usize..(to - self.base) as usize];
                    if between.trim().is_empty() {
                        to
                    } else {
                        from
                    }
                }
            };
            let start = if attrs.len() > first + 1 {
                attrs[first].span.start
            } else {
                open.start
            };
            attrs[first].whole = Span::new(start as usize, end as usize);
        }
        Ok(attrs)
    }

    fn item(&mut self, ctx: Ctx) -> PResult<Item> {
        let start = self.span();
        self.statement_at = start.start;
        let doc = self.tok().doc.clone();
        let attrs = self.attributes()?;
        let mut public = false;
        let mut private = false;
        let mut is_static = false;
        let mut is_async = false;
        let mut opaque = false;
        loop {
            if self.at_opaque() {
                self.bump();
                opaque = true;
            } else if self.at_kw(Kw::Public) || self.at_kw(Kw::Private) {
                (public, private) = self.visibility(public, private);
            } else if self.eat_kw(Kw::Static) {
                is_static = true;
            } else if self.eat_kw(Kw::Async) {
                is_async = true;
            } else if self.at_modifier(matches!(ctx, Ctx::Type(_))) {
                public |= self.take_modifier();
            } else {
                break;
            }
        }
        let kind = match self.peek().clone() {
            TokenKind::Ident(_) if self.at_struct(0) => self.fields_in_braces()?,
            TokenKind::Ident(_) if self.at_foreign_fn() => {
                ItemKind::Function(self.foreign_fn(is_async)?)
            }
            TokenKind::Ident(_) if ctx != Ctx::Free && self.at_accessor() => self.accessor()?,
            TokenKind::Ident(_) if ctx != Ctx::Free && self.at_typed_last() => {
                ItemKind::Function(self.foreign_fn(is_async)?)
            }
            TokenKind::Ident(_) if matches!(ctx, Ctx::Type(_)) && self.at_name_first() => {
                self.field_type_last()?
            }
            TokenKind::Kw(Kw::Interface) if self.at_shape() => self.fields_in_braces()?,
            TokenKind::Kw(Kw::Record)
                if matches!(self.peek_n(1), TokenKind::Ident(_))
                    && *self.peek_n(2) == TokenKind::Punct(P::LBrace) =>
            {
                self.fields_in_braces()?
            }
            TokenKind::Kw(Kw::Record) => self.record()?,
            TokenKind::Kw(Kw::Class) => self.class()?,
            TokenKind::Kw(Kw::Enum) => self.enum_decl()?,
            TokenKind::Kw(Kw::Interface) => self.interface()?,
            TokenKind::Kw(Kw::Extend) => self.extend()?,
            TokenKind::Kw(Kw::Test) => {
                self.bump();
                let name = self.string_text()?;
                ItemKind::Test(TestDecl {
                    name,
                    body: self.block()?,
                })
            }
            TokenKind::Kw(Kw::Eval) => {
                self.bump();
                let name = self.string_text()?;
                self.expect_kw(Kw::Foreach)?;
                self.expect(P::LParen)?;
                let pat = self.pattern()?;
                self.expect_kw(Kw::In)?;
                let source = self.expr()?;
                self.expect(P::RParen)?;
                ItemKind::Eval(EvalDecl {
                    name,
                    pat,
                    source,
                    body: self.block()?,
                })
            }
            // `extern class Picture { ... }`: a host object (decision 0085).
            TokenKind::Kw(Kw::Extern) if *self.peek_n(1) == TokenKind::Kw(Kw::Class) => {
                self.bump();
                let mut kind = self.class()?;
                if let ItemKind::Class(c) = &mut kind {
                    c.is_extern = true;
                }
                kind
            }
            TokenKind::Kw(Kw::Extern) => {
                let at = self.bump().span;
                // `extern static Picture Load(...)`: the order decision 0085's own example
                // had. A member is `static extern`, as a function is `static async`.
                if *self.peek() == TokenKind::Kw(Kw::Static) {
                    let s = self.bump().span;
                    self.diags.push(
                        Diagnostic::error("C0110", "`static` comes before `extern`", s)
                            .with_label("write `static extern`")
                            .with_certain_fix(
                                "write `static extern`",
                                vec![Edit {
                                    span: Span::new(at.start as usize, s.end as usize),
                                    replacement: "static extern".into(),
                                }],
                            ),
                    );
                }
                let ret = self.ty()?;
                let name = self.ident()?;
                let f = self.fn_rest(is_async, ret, name, true)?;
                ItemKind::Extern(f)
            }
            TokenKind::Ident(_)
                if matches!(ctx, Ctx::Type(_))
                    && *self.peek_n(1) == TokenKind::Punct(P::LParen) =>
            {
                let name = self.ident()?;
                let params = self.params()?;
                self.base_call();
                ItemKind::Constructor(CtorDecl {
                    name,
                    params,
                    body: self.block()?,
                })
            }
            TokenKind::Kw(Kw::Let | Kw::Var) if matches!(ctx, Ctx::Type(_)) => self.let_field()?,
            _ => {
                let at = self.pos;
                let mut ty = self.ty()?;
                let name = self.ident()?;
                if self.at(P::LParen) || self.at(P::Lt) {
                    if is_async {
                        ty = self.async_type(ty, at);
                    }
                    let bodyless_ok = ctx == Ctx::Interface;
                    ItemKind::Function(self.fn_rest(is_async, ty, name, bodyless_ok)?)
                } else if matches!(ctx, Ctx::Type(_) | Ctx::Extend | Ctx::Interface)
                    && self.at(P::FatArrow)
                {
                    self.bump();
                    let body = self.expr()?;
                    self.semi();
                    ItemKind::Property(PropertyDecl { ty, name, body })
                } else if ctx != Ctx::Free && self.at(P::LBrace) {
                    self.auto_property(ty, name)?
                } else if matches!(ctx, Ctx::Type(_)) && (self.at(P::Eq) || self.at(P::Semi)) {
                    let init = if self.eat(P::Eq) {
                        Some(self.expr()?)
                    } else {
                        None
                    };
                    self.semi();
                    ItemKind::Field(FieldDecl { ty, name, init })
                } else {
                    self.error_expected("`(` to start the parameter list");
                    return Err(());
                }
            }
        };
        Ok(Item {
            attrs,
            doc,
            public,
            private,
            opaque,
            is_static,
            kind,
            span: self.since(start),
        })
    }

    fn string_text(&mut self) -> PResult<String> {
        match self.peek().clone() {
            TokenKind::Str {
                parts,
                interpolated: false,
            } => {
                self.bump();
                Ok(parts
                    .into_iter()
                    .map(|p| match p {
                        StrPart::Text(t) => t,
                        // A name is text: half a character in one is the replacement mark.
                        StrPart::Half(_) => char::REPLACEMENT_CHARACTER.to_string(),
                        StrPart::Expr { .. } => String::new(),
                    })
                    .collect())
            }
            _ => {
                self.error_expected("a name in quotes");
                Err(())
            }
        }
    }

    fn generics(&mut self) -> PResult<Vec<GenericParam>> {
        let mut out = Vec::new();
        if self.at(P::Lt) {
            self.angle(P::Lt)?;
            loop {
                let name = self.ident()?;
                if out.len() == MAX_GENERICS {
                    self.diags.push(
                        Diagnostic::error(
                            "C0116",
                            format!("this has more than {MAX_GENERICS} type parameters"),
                            name.span,
                        )
                        .with_label("one too many"),
                    );
                    // The rest of them are read by nobody.
                    while !self.at(P::Gt) && *self.peek() != TokenKind::Eof {
                        self.bump();
                    }
                    break;
                }
                out.push(GenericParam { name });
                if !self.eat(P::Comma) {
                    break;
                }
            }
            self.angle(P::Gt)?;
        }
        Ok(out)
    }

    fn implements(&mut self) -> PResult<Vec<Type>> {
        let mut out = Vec::new();
        if self.at(P::Colon) {
            // `record Sq(...) : Shape`: this colon stands apart, unlike `x: int`.
            self.angle(P::Colon)?;
            loop {
                out.push(self.ty()?);
                if !self.eat(P::Comma) {
                    break;
                }
            }
        }
        Ok(out)
    }

    /// Everything after a function's name.
    fn fn_rest(
        &mut self,
        is_async: bool,
        ret: Type,
        name: Ident,
        bodyless_ok: bool,
    ) -> PResult<FnDecl> {
        let generics = self.generics()?;
        let params = self.params()?;
        let params_end = self.prev_end();
        let uses = if self.eat_kw(Kw::Uses) {
            self.capabilities()?
        } else {
            Vec::new()
        };
        let mut where_clauses = Vec::new();
        loop {
            let before = self.prev_end();
            if !self.eat_kw(Kw::Where) {
                break;
            }
            let param = self.ident()?;
            self.angle(P::Colon)?;
            let mut bounds = vec![self.ty()?];
            while self.eat(P::Comma) {
                bounds.push(self.ty()?);
            }
            where_clauses.push(WhereClause {
                param,
                bounds,
                whole: Span::new(before as usize, self.prev_end() as usize),
            });
        }
        let body = if self.eat(P::FatArrow) {
            let e = self.expr()?;
            self.semi();
            Some(FnBody::Expr(e))
        } else if self.at(P::LBrace) {
            Some(FnBody::Block(self.block()?))
        } else if bodyless_ok {
            self.semi();
            None
        } else {
            self.error_expected("`{` or `=>` to start the function body");
            return Err(());
        };
        Ok(FnDecl {
            is_async,
            ret,
            name,
            generics,
            params,
            params_end,
            uses,
            where_clauses,
            body,
        })
    }

    fn params(&mut self) -> PResult<Vec<Param>> {
        self.expect(P::LParen)?;
        let mut out = Vec::new();
        while !self.at(P::RParen) {
            out.push(self.param()?);
            if !self.eat(P::Comma) {
                break;
            }
        }
        self.expect(P::RParen)?;
        Ok(out)
    }

    fn param(&mut self) -> PResult<Param> {
        let start = self.span();
        let doc = self.tok().doc.clone();
        let attrs = self.attributes()?;
        if self.at_foreign_param() {
            return self.misplaced_param();
        }
        self.param_word();
        let ty = self.ty()?;
        let name = self.ident()?;
        let default = if self.eat(P::Eq) {
            Some(self.expr()?)
        } else {
            None
        };
        Ok(Param {
            attrs,
            doc,
            ty: Some(ty),
            name,
            default,
            span: self.since(start),
        })
    }

    fn members(&mut self, ctx: Ctx) -> PResult<Vec<Item>> {
        let mut out = Vec::new();
        while !self.at(P::RBrace) && *self.peek() != TokenKind::Eof {
            let before = self.pos;
            match self.item(ctx) {
                Ok(item) => {
                    out.push(item);
                    self.stray_semi();
                }
                Err(()) if self.quiet => return Err(()),
                Err(()) => self.recover(),
            }
            if self.pos == before {
                self.bump();
            }
        }
        self.expect(P::RBrace)?;
        Ok(out)
    }

    fn record(&mut self) -> PResult<ItemKind> {
        self.bump();
        let name = self.ident()?;
        let generics = self.generics()?;
        let params = self.params()?;
        let implements = self.implements()?;
        let members = if self.eat(P::LBrace) {
            self.members(Ctx::Type(&name.name.clone()))?
        } else {
            self.semi();
            Vec::new()
        };
        Ok(ItemKind::Record(RecordDecl {
            name,
            generics,
            params,
            implements,
            members,
        }))
    }

    fn class(&mut self) -> PResult<ItemKind> {
        let (start, said) = (self.span(), self.diags.len());
        self.bump();
        let name = self.ident()?;
        let generics = self.generics()?;
        let primary = match self.at(P::LParen) {
            true => {
                let at = self.span();
                let params = self.params()?;
                Some((self.since(at), params))
            }
            false => None,
        };
        let mut implements = self.implements()?;
        implements.extend(self.heritage()?);
        self.expect(P::LBrace)?;
        let brace = self.prev_end();
        let owner = name.name.clone();
        let mut members = self.members(Ctx::Type(&owner))?;
        if let Some((list, params)) = primary {
            self.primary_constructor(start, (list, brace), &name, params, &mut members);
        }
        self.main_in_class(start, said, &members);
        Ok(ItemKind::Class(ClassDecl {
            name,
            generics,
            implements,
            members,
            is_extern: false,
        }))
    }

    fn enum_decl(&mut self) -> PResult<ItemKind> {
        self.bump();
        let name = self.ident()?;
        let generics = self.generics()?;
        let implements = self.implements()?;
        self.expect(P::LBrace)?;
        let mut cases = Vec::new();
        loop {
            // A case may have attributes first: `[Deprecated] Done,`. Skip past them to see
            // whether a case follows, or a member with attributes of its own.
            let skip = self.attributes_ahead();
            let is_case = matches!(self.peek_n(skip), TokenKind::Ident(_))
                && matches!(
                    self.peek_n(skip + 1),
                    TokenKind::Punct(P::LParen | P::Comma | P::RBrace | P::Semi | P::Eq)
                );
            if !is_case {
                break;
            }
            let start = self.span();
            let doc = self.tok().doc.clone();
            let attrs = self.attributes()?;
            let case_name = self.ident()?;
            let params = if self.at(P::LParen) {
                Some(self.params()?)
            } else {
                None
            };
            if self.at(P::Eq) {
                self.numbered_case()?;
            }
            cases.push(EnumCase {
                attrs,
                doc,
                name: case_name,
                params,
                span: self.since(start),
            });
            if !self.eat(P::Comma) {
                break;
            }
        }
        self.eat(P::Semi);
        let owner = name.name.clone();
        let members = self.members(Ctx::Type(&owner))?;
        Ok(ItemKind::Enum(EnumDecl {
            name,
            generics,
            implements,
            cases,
            members,
        }))
    }

    fn interface(&mut self) -> PResult<ItemKind> {
        self.bump();
        let name = self.ident()?;
        let generics = self.generics()?;
        self.expect(P::LBrace)?;
        let members = self.members(Ctx::Interface)?;
        Ok(ItemKind::Interface(InterfaceDecl {
            name,
            generics,
            members,
        }))
    }

    fn extend(&mut self) -> PResult<ItemKind> {
        self.bump();
        let target = self.ty()?;
        let implements = self.implements()?;
        self.expect(P::LBrace)?;
        let members = self.members(Ctx::Extend)?;
        Ok(ItemKind::Extend(ExtendDecl {
            target,
            implements,
            members,
        }))
    }

    // ---------------------------------------------------------------- types

    fn ty(&mut self) -> PResult<Type> {
        self.nested(|p| p.ty_inner())
    }

    fn ty_inner(&mut self) -> PResult<Type> {
        let start = self.span();
        let mut ty = if self.eat(P::LParen) {
            let mut elems = vec![self.ty()?];
            while self.eat(P::Comma) {
                elems.push(self.ty()?);
            }
            self.expect(P::RParen)?;
            if elems.len() == 1 {
                elems.pop().unwrap()
            } else {
                Type {
                    kind: TypeKind::Tuple(elems),
                    span: self.since(start),
                }
            }
        } else {
            let path = self.path()?;
            let args = if self.at(P::Lt) {
                self.type_args()?
            } else {
                Vec::new()
            };
            let uses = if self.at_kw(Kw::Uses) && !args.is_empty() {
                self.bump();
                self.capabilities()?
            } else {
                Vec::new()
            };
            let kind = match path.segments.as_slice() {
                [one] if self.unknown_types.contains(&one.name) => TypeKind::Unknown,
                _ => TypeKind::Named { path, args, uses },
            };
            Type {
                kind,
                span: self.since(start),
            }
        };
        // `int??` reads as one `??` token: in a type it's two `?`.
        let mut optionals = 0usize;
        while self.at(P::Question) || self.at(P::QuestionQuestion) || self.at_array() {
            if self.at_array() {
                ty = self.array(ty, start);
                continue;
            }
            let twice = self.at(P::QuestionQuestion);
            if twice {
                // Two optionals written together, not the `??` operator.
                self.angles.push(self.span().start);
            }
            self.bump();
            for _ in 0..=usize::from(twice) {
                // Each `?` wraps the type once more, and the tree is walked and dropped a
                // level at a time: without a stop, a long run of `?` overflows the stack.
                optionals += 1;
                if optionals > MAX_OPTIONALS {
                    let first = !self.quiet;
                    self.quiet = true;
                    if first {
                        self.diags.push(
                            Diagnostic::error(
                                "C0116",
                                format!("this type has more than {MAX_OPTIONALS} `?` in a row"),
                                self.span(),
                            )
                            .with_label("one `?` says the value may be missing"),
                        );
                    }
                    return Err(());
                }
                ty = Type {
                    kind: TypeKind::Optional(Box::new(ty)),
                    span: self.since(start),
                };
            }
        }
        Ok(ty)
    }

    fn type_args(&mut self) -> PResult<Vec<Type>> {
        self.angle(P::Lt)?;
        let mut args = vec![self.ty()?];
        while self.eat(P::Comma) {
            args.push(self.ty()?);
        }
        self.angle(P::Gt)?;
        Ok(args)
    }

    // ---------------------------------------------------------------- statements and blocks

    fn block(&mut self) -> PResult<Block> {
        self.nested(|p| p.block_inner())
    }

    fn block_inner(&mut self) -> PResult<Block> {
        let start = self.expect(P::LBrace)?;
        let mut stmts = Vec::new();
        let mut tail = None;
        loop {
            if self.eat(P::RBrace) {
                break;
            }
            if *self.peek() == TokenKind::Eof {
                self.error_expected("`}`");
                return Err(());
            }
            let before = self.pos;
            match self.block_entry() {
                Ok(BlockEntry::Stmt(s)) => stmts.push(s),
                Ok(BlockEntry::Tail(e)) => {
                    tail = Some(Box::new(e));
                    self.expect(P::RBrace)?;
                    break;
                }
                Err(()) if self.quiet => return Err(()),
                Err(()) => self.recover(),
            }
            if self.pos == before {
                self.bump();
            }
        }
        Ok(Block {
            stmts,
            tail,
            span: self.since(start),
        })
    }

    fn block_entry(&mut self) -> PResult<BlockEntry> {
        if self.at_item() {
            let item = self.item(Ctx::Free)?;
            self.stray_semi();
            let span = item.span;
            return Ok(BlockEntry::Stmt(Stmt {
                kind: StmtKind::Item(Box::new(item)),
                span,
            }));
        }
        if self.at_kw(Kw::Let) || self.at_kw(Kw::Var) {
            return Ok(BlockEntry::Stmt(self.let_stmt(true)?));
        }
        if self.at_kw(Kw::Using) {
            return Ok(BlockEntry::Stmt(self.using_stmt()?));
        }
        if let Some(stmt) = self.foreign_stmt() {
            return Ok(BlockEntry::Stmt(stmt?));
        }
        let start = self.span();
        let expr = self.stmt_expr()?;
        if self.eat(P::Semi) {
            return Ok(BlockEntry::Stmt(Stmt {
                kind: StmtKind::Expr { expr, semi: true },
                span: self.since(start),
            }));
        }
        if self.at(P::RBrace) {
            return Ok(BlockEntry::Tail(expr));
        }
        if !expr.kind.is_block_like() {
            // Report and carry on as if the `;` were there.
            self.error_expected("`;`");
        }
        Ok(BlockEntry::Stmt(Stmt {
            kind: StmtKind::Expr { expr, semi: false },
            span: self.since(start),
        }))
    }

    /// A statement at the top level of an entry file.
    fn stmt(&mut self) -> PResult<Stmt> {
        if self.at_kw(Kw::Let) || self.at_kw(Kw::Var) {
            return self.let_stmt(true);
        }
        if let Some(stmt) = self.foreign_stmt() {
            return stmt;
        }
        let start = self.span();
        let expr = self.stmt_expr()?;
        let semi = self.eat(P::Semi);
        if !semi && !expr.kind.is_block_like() {
            self.error_expected("`;`");
        }
        Ok(Stmt {
            kind: StmtKind::Expr { expr, semi },
            span: self.since(start),
        })
    }

    /// An expression in statement position. As in Rust, a statement that starts with
    /// `match`, `if`, a loop or `{` ends at its closing brace, so a following line that
    /// starts with `[` or `(` begins a new statement instead of indexing or calling it.
    fn stmt_expr(&mut self) -> PResult<Expr> {
        let starts_block = matches!(
            self.peek(),
            TokenKind::Kw(Kw::Match | Kw::If | Kw::While | Kw::For | Kw::Foreach)
                | TokenKind::Punct(P::LBrace)
        );
        if starts_block {
            let pos = self.pos;
            let n = self.diags.len();
            let e = self.primary()?;
            if e.kind.is_block_like() {
                return Ok(e);
            }
            // Not block-like (`if (c) a else b`): it is the start of an ordinary expression.
            // Go back, and hand what was read to `primary`, which would read it again; a
            // second reading at every level of nesting doubles the work each time.
            let said = self.diags.split_off(n);
            self.kept = Some((pos, self.pos, e, said));
            self.pos = pos;
            let r = self.expr();
            self.kept = None;
            return r;
        }
        self.expr()
    }

    /// `using let b = Bytes(n);` frees `b` when the block it's in ends.
    /// `using (let b = Bytes(n)) { ... }` is the same with a block of its own.
    fn using_stmt(&mut self) -> PResult<Stmt> {
        let start = self.span();
        self.bump();
        let own_block = self.eat(P::LParen);
        self.using_var();
        if !self.at_kw(Kw::Let) {
            // C# writes `using var`; here the name can't be reassigned, so it's `let`.
            self.error_expected(
                "`let` (write `using let b = ...;`: a `using` name is never reassigned)",
            );
            return Err(());
        }
        let mut decl = self.let_stmt(!own_block)?;
        if let StmtKind::Let { scoped, .. } = &mut decl.kind {
            *scoped = true;
        }
        if !own_block {
            decl.span = self.since(start);
            return Ok(decl);
        }
        self.expect(P::RParen)?;
        let body = self.block()?;
        let body_span = body.span;
        let inner = Stmt {
            kind: StmtKind::Expr {
                expr: Expr {
                    kind: ExprKind::Block(body),
                    span: body_span,
                },
                semi: false,
            },
            span: body_span,
        };
        let span = self.since(start);
        Ok(Stmt {
            kind: StmtKind::Expr {
                expr: Expr {
                    kind: ExprKind::Block(Block {
                        stmts: vec![decl, inner],
                        tail: None,
                        span,
                    }),
                    span,
                },
                semi: false,
            },
            span,
        })
    }

    /// Whether `using` here starts a `using let`, not a `using Std.Collections;`.
    fn at_using_let(&self) -> bool {
        self.at_kw(Kw::Using)
            && matches!(
                self.toks.get(self.pos + 1).map(|t| &t.kind),
                Some(TokenKind::Kw(Kw::Let | Kw::Var) | TokenKind::Punct(P::LParen))
            )
    }

    fn let_stmt(&mut self, needs_semi: bool) -> PResult<Stmt> {
        let start = self.span();
        self.statement_at = start.start;
        let mutable = self.bump().kind == TokenKind::Kw(Kw::Var);
        let mutable = self.after_let(start, mutable);
        if self.at(P::LBrace) {
            return self.destructured(start, false);
        }
        self.let_rest(start, mutable, needs_semi)
    }

    /// A `let` or a `var` from its pattern on.
    fn let_rest(&mut self, start: Span, mutable: bool, needs_semi: bool) -> PResult<Stmt> {
        let pat = self.pattern()?;
        let ty = if self.eat(P::Colon) {
            Some(self.ty()?)
        } else {
            None
        };
        let init = if self.eat(P::Eq) {
            // `let p: Point = new();`: what the `new` makes.
            let wanted = ty.as_ref().map(super::outline::type_str);
            let saved = std::mem::replace(&mut self.wanted, wanted);
            let value = self.expr();
            self.wanted = saved;
            Some(value?)
        } else {
            None
        };
        // `let a = 1, b = 2;`: no expression goes on after a `,` here.
        if let (true, PatternKind::Name(name)) = (self.at(P::Comma), &pat.kind) {
            if matches!(self.peek_n(1), TokenKind::Ident(_))
                && *self.peek_n(2) == TokenKind::Punct(P::Eq)
            {
                return self.more_names(start, mutable, (name.clone(), ty, init), needs_semi);
            }
        }
        // `let Some(user) = Find(id) else { return ...; };` (decision 0056).
        let otherwise = if init.is_some() && needs_semi && self.at_kw(Kw::Else) {
            self.bump();
            Some(Box::new(self.block()?))
        } else {
            None
        };
        if needs_semi {
            self.semi();
        }
        Ok(Stmt {
            kind: StmtKind::Let {
                mutable,
                public: false,
                private: false,
                scoped: false,
                pat,
                ty,
                init,
                otherwise,
            },
            span: self.since(start),
        })
    }

    /// The body of `while`, `for` and `foreach`: a block, or one statement ending in `;`.
    fn embedded(&mut self) -> PResult<Expr> {
        self.loop_body(|p| p.embedded_inner())
    }

    fn embedded_inner(&mut self) -> PResult<Expr> {
        if self.at(P::LBrace) {
            let b = self.block()?;
            let span = b.span;
            return Ok(Expr {
                kind: ExprKind::Block(b),
                span,
            });
        }
        let e = self.expr()?;
        if !e.kind.is_block_like() {
            self.semi();
        }
        Ok(e)
    }

    // ---------------------------------------------------------------- expressions

    fn expr(&mut self) -> PResult<Expr> {
        self.nested(|p| p.assign())
    }

    fn mk(&self, kind: ExprKind, start: Span) -> Expr {
        Expr {
            kind,
            span: self.since(start),
        }
    }

    fn assign(&mut self) -> PResult<Expr> {
        let (start, from) = (self.span(), self.pos);
        let lhs = self.coalesce()?;
        if self.at(P::Question) && self.ternary_ahead() {
            return self.ternary(start, from, lhs);
        }
        if let Some((op, tokens)) = self.foreign_assign() {
            return self.assign_foreign(start, lhs, op, tokens);
        }
        let op = match self.peek() {
            TokenKind::Punct(P::Eq) => AssignOp::Set,
            TokenKind::Punct(P::PlusEq) => AssignOp::Add,
            TokenKind::Punct(P::MinusEq) => AssignOp::Sub,
            TokenKind::Punct(P::StarEq) => AssignOp::Mul,
            TokenKind::Punct(P::SlashEq) => AssignOp::Div,
            TokenKind::Punct(P::PercentEq) => AssignOp::Rem,
            _ => return Ok(lhs),
        };
        self.bump();
        // `a = b = c` nests to the right: each link counts towards `MAX_CHAIN`.
        let mut links = 0;
        let value = self.chain_link(&mut links).and_then(|_| self.assign());
        self.chain_depth -= links;
        let value = value?;
        Ok(self.mk(
            ExprKind::Assign {
                op,
                target: Box::new(lhs),
                value: Box::new(value),
            },
            start,
        ))
    }

    fn coalesce(&mut self) -> PResult<Expr> {
        let start = self.span();
        let lhs = self.binary(0)?;
        if self.at(P::QuestionQuestion) && self.foreign_assign().is_none() {
            self.bump();
            let mut links = 0;
            let rhs = self.chain_link(&mut links).and_then(|_| self.coalesce());
            self.chain_depth -= links;
            let rhs = rhs?;
            return Ok(self.mk(
                ExprKind::Binary {
                    op: BinOp::Coalesce,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                start,
            ));
        }
        Ok(lhs)
    }

    /// Precedence levels from loosest to tightest. Ranges and `is` sit between, see `binary`.
    const LEVELS: &'static [&'static [(P, BinOp)]] = &[
        &[(P::OrOr, BinOp::Or)],
        &[(P::AndAnd, BinOp::And)],
        &[(P::EqEq, BinOp::Eq), (P::NotEq, BinOp::Ne)],
        &[
            (P::Lt, BinOp::Lt),
            (P::Gt, BinOp::Gt),
            (P::Le, BinOp::Le),
            (P::Ge, BinOp::Ge),
        ],
        // level 4 is ranges, handled by `range`
        &[],
        &[(P::Plus, BinOp::Add), (P::Minus, BinOp::Sub)],
        &[
            (P::Star, BinOp::Mul),
            (P::Slash, BinOp::Div),
            (P::Percent, BinOp::Rem),
        ],
    ];

    fn binary(&mut self, level: usize) -> PResult<Expr> {
        if level == Self::LEVELS.len() {
            return self.unary();
        }
        if level == 4 {
            return self.range();
        }
        let mut links = 0;
        let r = self.binary_chain(level, &mut links);
        self.chain_depth -= links;
        r
    }

    fn binary_chain(&mut self, level: usize, links: &mut usize) -> PResult<Expr> {
        let start = self.span();
        let mut lhs = self.binary(level + 1)?;
        loop {
            // `is` binds like a comparison
            if level == 3 && self.at_kw(Kw::Is) {
                self.chain_link(links)?;
                self.bump();
                if self.at_is_not() {
                    lhs = self.is_not(start, lhs)?;
                    continue;
                }
                let pat = self.pattern()?;
                lhs = self.mk(
                    ExprKind::Is {
                        expr: Box::new(lhs),
                        pat,
                    },
                    start,
                );
                continue;
            }
            if let Some(op) = self.foreign_operator(level) {
                self.chain_link(links)?;
                lhs = self.foreign_binary(op, level, lhs, start)?;
                continue;
            }
            let found = Self::LEVELS[level]
                .iter()
                .find(|(p, _)| self.at(*p))
                .map(|(_, op)| *op);
            let Some(op) = found else { break };
            if self.foreign_assign().is_some() {
                break;
            }
            self.chain_link(links)?;
            self.bump();
            let rhs = self.binary(level + 1)?;
            lhs = self.mk(
                ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                start,
            );
        }
        Ok(lhs)
    }

    fn range(&mut self) -> PResult<Expr> {
        let start = self.span();
        let lhs = if self.at_spread() {
            Some(self.foreign_prefix().unwrap_or(Err(()))?)
        } else if self.at(P::DotDot) || self.at(P::DotDotEq) {
            None
        } else {
            Some(self.binary(5)?)
        };
        let inclusive = if self.at(P::DotDotEq) {
            true
        } else if self.at(P::DotDot) {
            false
        } else {
            return Ok(lhs.unwrap());
        };
        self.bump();
        let end = if self.can_start_expr() {
            Some(Box::new(self.binary(5)?))
        } else {
            None
        };
        Ok(self.mk(
            ExprKind::Range {
                start: lhs.map(Box::new),
                end,
                inclusive,
            },
            start,
        ))
    }

    fn can_start_expr(&self) -> bool {
        match self.peek() {
            TokenKind::Ident(_)
            | TokenKind::Int { .. }
            | TokenKind::Float { .. }
            | TokenKind::Str { .. } => true,
            TokenKind::Kw(k) => matches!(
                k,
                Kw::This
                    | Kw::True
                    | Kw::False
                    | Kw::If
                    | Kw::Match
                    | Kw::While
                    | Kw::For
                    | Kw::Foreach
                    | Kw::Return
                    | Kw::Yield
                    | Kw::Break
                    | Kw::Continue
                    | Kw::Await
            ),
            TokenKind::Punct(p) => matches!(
                p,
                P::LParen | P::LBracket | P::LBrace | P::Minus | P::Bang | P::DotDot
            ),
            TokenKind::Eof => false,
        }
    }

    fn unary(&mut self) -> PResult<Expr> {
        self.nested(|p| p.unary_inner())
    }

    fn unary_inner(&mut self) -> PResult<Expr> {
        let start = self.span();
        if self.at(P::Minus) {
            // A `-` that negates, not one that subtracts.
            self.angles.push(start.start);
            self.bump();
            let e = self.unary()?;
            return Ok(self.mk(
                ExprKind::Unary {
                    op: UnOp::Neg,
                    expr: Box::new(e),
                },
                start,
            ));
        }
        if self.eat(P::Bang) {
            let e = self.unary()?;
            return Ok(self.mk(
                ExprKind::Unary {
                    op: UnOp::Not,
                    expr: Box::new(e),
                },
                start,
            ));
        }
        if self.eat_kw(Kw::Await) {
            if self.at_kw(Kw::Foreach) {
                return self.foreach(start, true);
            }
            // `await f()?` means `(await f())?`: the operand stops before postfix `?`.
            // `await await t`: a task of a task, awaited twice.
            let operand = if self.at_kw(Kw::Await) {
                self.unary()?
            } else {
                self.postfix(false)?
            };
            let mut e = self.mk(ExprKind::Await(Box::new(operand)), start);
            let mut links = 0;
            while self.at_try() {
                self.bump();
                if let Err(()) = self.chain_link(&mut links) {
                    self.chain_depth -= links;
                    return Err(());
                }
                e = self.mk(ExprKind::Try(Box::new(e)), start);
            }
            self.chain_depth -= links;
            return Ok(e);
        }
        if let Some(e) = self.foreign_prefix() {
            return e;
        }
        let e = self.postfix(true)?;
        if self.at_power() {
            return self.power(start, e);
        }
        Ok(e)
    }

    fn postfix(&mut self, allow_try: bool) -> PResult<Expr> {
        let mut links = 0;
        let r = self.postfix_chain(allow_try, &mut links);
        self.chain_depth -= links;
        r
    }

    fn postfix_chain(&mut self, allow_try: bool, links: &mut usize) -> PResult<Expr> {
        let start = self.span();
        let mut e = self.primary()?;
        loop {
            // `.Add(1)` is one link: a call right after `.name` isn't counted again.
            let after_member = self.pos >= 2
                && matches!(
                    self.toks[self.pos - 2].kind,
                    TokenKind::Punct(P::Dot | P::QuestionDot)
                );
            let ends = matches!(
                self.peek(),
                TokenKind::Punct(P::Semi | P::Comma | P::RParen | P::RBrace)
            );
            if !ends && !(after_member && self.at(P::LParen)) {
                self.chain_link(links)?;
            }
            match self.peek() {
                TokenKind::Punct(P::Dot | P::Colon) if self.at(P::Dot) || self.at_path() => {
                    self.dot();
                    // `pair.0`, as Rust writes it (C0121). The tuple is taken apart instead.
                    if matches!(self.peek(), TokenKind::Int { .. } | TokenKind::Float { .. }) {
                        let number = self.bump().span;
                        self.diags.push(
                            Diagnostic::error("C0121", "a tuple's parts aren't numbered in Cairn", number)
                                .with_label("a number where a name goes")
                                .with_note(
                                    "take the tuple apart: `let (a, b) = pair;`, or `(a, b)` in a `match` arm or a `foreach`",
                                ),
                        );
                        e = self.mk(ExprKind::Error, start);
                        continue;
                    }
                    let name = self.ident()?;
                    e = self.mk(
                        ExprKind::Field {
                            base: Box::new(e),
                            name,
                        },
                        start,
                    );
                }
                TokenKind::Punct(P::QuestionDot) => {
                    let op = self.bump().span;
                    let name = self.ident()?;
                    e = self.mk(
                        ExprKind::OptField {
                            base: Box::new(e),
                            name,
                            op,
                        },
                        start,
                    );
                }
                TokenKind::Punct(P::Lt)
                    if matches!(
                        e.kind,
                        ExprKind::Name(_) | ExprKind::Field { .. } | ExprKind::OptField { .. }
                    ) =>
                {
                    let Some(args) = self.attempt(|p| {
                        let args = p.type_args()?;
                        let follows = matches!(
                            p.peek(),
                            TokenKind::Punct(
                                P::LParen
                                    | P::RParen
                                    | P::RBracket
                                    | P::RBrace
                                    | P::Comma
                                    | P::Semi
                                    | P::Dot
                                    | P::QuestionDot
                                    | P::Colon
                            )
                        );
                        if follows {
                            Ok(args)
                        } else {
                            Err(())
                        }
                    }) else {
                        break;
                    };
                    e = self.mk(
                        ExprKind::Generic {
                            base: Box::new(e),
                            args,
                        },
                        start,
                    );
                }
                TokenKind::Punct(P::LParen) if self.at_try_parse(&e) => {
                    e = self.try_parse(start, e)?;
                }
                TokenKind::Punct(P::LParen) => {
                    let args = self.args()?;
                    e = self.mk(
                        ExprKind::Call {
                            callee: Box::new(e),
                            args,
                        },
                        start,
                    );
                }
                TokenKind::Punct(P::LBracket) => {
                    self.bump();
                    let index = self.with_colon(false, |p| p.expr())?;
                    self.expect(P::RBracket)?;
                    e = self.mk(
                        ExprKind::Index {
                            base: Box::new(e),
                            index: Box::new(index),
                        },
                        start,
                    );
                }
                TokenKind::Punct(P::Question) if allow_try && !self.ternary_ahead() => {
                    self.bump();
                    e = self.mk(ExprKind::Try(Box::new(e)), start);
                }
                TokenKind::Punct(p @ (P::PlusPlus | P::MinusMinus)) => {
                    let inc = *p == P::PlusPlus;
                    self.bump();
                    e = self.mk(
                        ExprKind::IncDec {
                            target: Box::new(e),
                            inc,
                        },
                        start,
                    );
                }
                TokenKind::Kw(Kw::With) => {
                    self.bump();
                    self.expect(P::LBrace)?;
                    let mut fields = Vec::new();
                    while !self.at(P::RBrace) {
                        let name = self.ident()?;
                        self.expect(P::Eq)?;
                        fields.push((name, self.expr()?));
                        if !self.eat(P::Comma) {
                            break;
                        }
                    }
                    self.expect(P::RBrace)?;
                    e = self.mk(
                        ExprKind::With {
                            base: Box::new(e),
                            fields,
                        },
                        start,
                    );
                }
                _ if self.at_foreign_postfix() => e = self.foreign_postfix(start, e)?,
                _ => break,
            }
        }
        Ok(e)
    }

    fn args(&mut self) -> PResult<Vec<Arg>> {
        let saved = std::mem::replace(&mut self.in_guard, false);
        let r = self.with_colon(false, |p| p.args_inner());
        self.in_guard = saved;
        r
    }

    fn args_inner(&mut self) -> PResult<Vec<Arg>> {
        self.expect(P::LParen)?;
        let mut out = Vec::new();
        while !self.at(P::RParen) {
            let name = if matches!(self.peek(), TokenKind::Ident(_))
                && *self.peek_n(1) == TokenKind::Punct(P::Colon)
                && *self.peek_n(2) != TokenKind::Punct(P::Colon)
            {
                // A label names a parameter; it declares nothing, so a reserved word is
                // one: `[Js("confetti", module: "canvas-confetti")]` (decision 0069).
                let TokenKind::Ident(name) = self.peek().clone() else {
                    unreachable!("checked above")
                };
                let span = self.bump().span;
                self.bump();
                Some(Ident { name, span })
            } else {
                self.label_by_equals()
            };
            let value = self.expr()?;
            out.push(Arg { name, value });
            if !self.eat(P::Comma) {
                break;
            }
        }
        self.expect(P::RParen)?;
        Ok(out)
    }

    fn primary(&mut self) -> PResult<Expr> {
        if self.kept.as_ref().is_some_and(|k| k.0 == self.pos) {
            let (_, end, e, mut said) = self.kept.take().unwrap();
            self.pos = end;
            self.diags.append(&mut said);
            return Ok(e);
        }
        let start = self.span();
        match self.peek().clone() {
            TokenKind::Int { text, suffix } => {
                self.bump();
                Ok(self.mk(ExprKind::Lit(Lit::Int { text, suffix }), start))
            }
            TokenKind::Float { text, suffix } => {
                self.bump();
                Ok(self.mk(ExprKind::Lit(Lit::Float { text, suffix }), start))
            }
            TokenKind::Str { parts, .. } => {
                self.bump();
                let segs = self.str_segments(parts);
                Ok(self.mk(ExprKind::Lit(Lit::Str(segs)), start))
            }
            TokenKind::Kw(Kw::True) => {
                self.bump();
                Ok(self.mk(ExprKind::Lit(Lit::Bool(true)), start))
            }
            TokenKind::Kw(Kw::False) => {
                self.bump();
                Ok(self.mk(ExprKind::Lit(Lit::Bool(false)), start))
            }
            TokenKind::Kw(Kw::This) => {
                self.bump();
                Ok(self.mk(ExprKind::This, start))
            }
            TokenKind::Ident(name) => {
                if *self.peek_n(1) == TokenKind::Punct(P::FatArrow) && !self.in_guard {
                    let ident = self.ident()?;
                    let span = ident.span;
                    self.bump();
                    let body = self.expr()?;
                    let param = Param {
                        attrs: Vec::new(),
                        doc: None,
                        ty: None,
                        name: ident,
                        default: None,
                        span,
                    };
                    return Ok(self.mk(
                        ExprKind::Lambda {
                            params: vec![param],
                            body: Box::new(body),
                        },
                        start,
                    ));
                }
                if let Some(e) = self.foreign_value(&name) {
                    return e;
                }
                if name == "null" {
                    let span = self.bump().span;
                    self.no_null(span);
                    return Ok(self.mk(
                        ExprKind::Name(Ident {
                            name: "None".into(),
                            span,
                        }),
                        start,
                    ));
                }
                let ident = self.ident()?;
                Ok(self.mk(ExprKind::Name(ident), start))
            }
            TokenKind::Punct(P::LParen) => self.paren(start),
            TokenKind::Punct(P::LBracket) => self.collection(start),
            TokenKind::Punct(P::LBrace) if self.at_object() => self.object(start),
            TokenKind::Punct(P::LBrace) => {
                let b = self.block()?;
                Ok(self.mk(ExprKind::Block(b), start))
            }
            TokenKind::Punct(P::Pipe | P::OrOr) => self.closure(start),
            TokenKind::Kw(Kw::Async) => self.async_lambda(start),
            TokenKind::Kw(Kw::If) => self.if_expr(start),
            TokenKind::Kw(Kw::Match) => self.match_expr(start),
            TokenKind::Kw(Kw::While) => {
                self.bump();
                let cond = if self.at(P::LParen) {
                    self.bump();
                    let cond = self.expr()?;
                    self.expect(P::RParen)?;
                    cond
                } else {
                    match self.bare_header(start)? {
                        Some(cond) => cond,
                        None => return Ok(self.empty_block(start)),
                    }
                };
                let body = self.embedded()?;
                Ok(self.mk(
                    ExprKind::While {
                        cond: Box::new(cond),
                        body: Box::new(body),
                    },
                    start,
                ))
            }
            TokenKind::Kw(Kw::For) => self.for_expr(start),
            TokenKind::Kw(Kw::Foreach) => self.foreach(start, false),
            TokenKind::Kw(Kw::Return) => {
                self.bump();
                let value = if self.can_start_expr() {
                    Some(Box::new(self.expr()?))
                } else {
                    None
                };
                Ok(self.mk(ExprKind::Return(value), start))
            }
            TokenKind::Kw(Kw::Yield) => {
                self.bump();
                if let Some(e) = self.yield_word(start) {
                    return e;
                }
                let value = self.expr()?;
                Ok(self.mk(ExprKind::Yield(Box::new(value)), start))
            }
            TokenKind::Kw(Kw::Break) => {
                self.bump();
                self.loop_name();
                // Said of the `switch`; the case ends here.
                if self.in_switch {
                    return Ok(self.mk(ExprKind::Lit(Lit::Unit), start));
                }
                Ok(self.mk(ExprKind::Break, start))
            }
            TokenKind::Kw(Kw::Continue) => {
                self.bump();
                self.loop_name();
                Ok(self.mk(ExprKind::Continue, start))
            }
            _ => {
                self.error_expected("an expression");
                Err(())
            }
        }
    }

    /// `null` where a value or a pattern goes.
    fn no_null(&mut self, span: Span) {
        self.diags.push(
            Diagnostic::error("C0113", "Cairn has no `null`", span)
                .with_label("absence is `None`")
                .with_certain_fix(
                    "use `None`",
                    vec![Edit {
                        span,
                        replacement: "None".into(),
                    }],
                ),
        );
    }

    /// Parses the expressions inside an interpolated string.
    fn str_segments(&mut self, parts: Vec<StrPart>) -> Vec<StrSegment> {
        parts
            .into_iter()
            .map(|part| match part {
                StrPart::Text(t) => StrSegment::Text(t),
                StrPart::Half(u) => StrSegment::Half(u),
                StrPart::Expr { span, format } => {
                    let (span, format) = self.ternary_in_hole(span, format);
                    let (toks, mut diags) = lex_range(
                        self.src,
                        (span.start - self.base) as usize,
                        (span.end - self.base) as usize,
                        self.base,
                    );
                    let mut sub = Parser::new(self.src, toks);
                    sub.own_types = Some(self.own_types());
                    sub.base = self.base;
                    sub.depth = self.depth;
                    let expr = match sub.expr() {
                        Ok(e) if *sub.peek() == TokenKind::Eof => e,
                        Ok(_) => {
                            sub.error_expected("`}` to end the interpolation");
                            Expr {
                                kind: ExprKind::Error,
                                span,
                            }
                        }
                        Err(()) => Expr {
                            kind: ExprKind::Error,
                            span,
                        },
                    };
                    self.diags.append(&mut diags);
                    self.diags.append(&mut sub.diags);
                    StrSegment::Expr {
                        expr: Box::new(expr),
                        format,
                    }
                }
            })
            .collect()
    }

    /// `()`, a lambda `(a, b) => ...`, a tuple `(a, b)` or a parenthesised expression.
    fn paren(&mut self, start: Span) -> PResult<Expr> {
        if let Some(e) = self.cast(start)? {
            return Ok(e);
        }
        if self.at_named_params() {
            return self.named_lambda(start);
        }
        if let Some(params) = self.attempt(|p| {
            p.expect(P::LParen)?;
            let mut params = Vec::new();
            while !p.at(P::RParen) {
                let pstart = p.span();
                let untyped = matches!(p.peek(), TokenKind::Ident(_))
                    && matches!(p.peek_n(1), TokenKind::Punct(P::Comma | P::RParen));
                let (ty, name) = if untyped {
                    (None, p.ident()?)
                } else {
                    let ty = p.ty()?;
                    (Some(ty), p.ident()?)
                };
                params.push(Param {
                    attrs: Vec::new(),
                    doc: None,
                    ty,
                    name,
                    default: None,
                    span: p.since(pstart),
                });
                if !p.eat(P::Comma) {
                    break;
                }
            }
            p.expect(P::RParen)?;
            if p.lambda_arrow() {
                Ok(params)
            } else {
                Err(())
            }
        }) {
            let body = self.expr()?;
            return Ok(self.mk(
                ExprKind::Lambda {
                    params,
                    body: Box::new(body),
                },
                start,
            ));
        }
        self.with_colon(false, |p| p.paren_inner(start))
    }

    fn paren_inner(&mut self, start: Span) -> PResult<Expr> {
        self.expect(P::LParen)?;
        if self.eat(P::RParen) {
            return Ok(self.mk(ExprKind::Lit(Lit::Unit), start));
        }
        let first = self.expr()?;
        if self.eat(P::Comma) {
            let mut elems = vec![first];
            while !self.at(P::RParen) {
                elems.push(self.expr()?);
                if !self.eat(P::Comma) {
                    break;
                }
            }
            self.expect(P::RParen)?;
            return Ok(self.mk(ExprKind::Tuple(elems), start));
        }
        self.expect(P::RParen)?;
        Ok(Expr {
            kind: first.kind,
            span: self.since(start),
        })
    }

    /// `(long)x`, a C# cast (C0117). A type's name alone in brackets with a name or a literal
    /// right after it is never valid Cairn, so nothing else is read this way; `(long)(x)` is
    /// a call of `long` and works already. A number type becomes the conversion Cairn writes,
    /// `long(x)`, with a fix; for any other type there is nothing to convert to, and the
    /// operand is read on its own.
    fn cast(&mut self, start: Span) -> PResult<Option<Expr>> {
        let TokenKind::Ident(name) = self.peek_n(1).clone() else {
            return Ok(None);
        };
        let number = matches!(name.as_str(), "byte" | "int" | "long" | "float" | "double");
        let a_type = number
            || matches!(name.as_str(), "string" | "bool" | "char")
            || name.starts_with(|c: char| c.is_ascii_uppercase());
        let operand_next = matches!(
            self.peek_n(3),
            TokenKind::Ident(_)
                | TokenKind::Int { .. }
                | TokenKind::Float { .. }
                | TokenKind::Str { .. }
        );
        if !a_type || *self.peek_n(2) != TokenKind::Punct(P::RParen) || !operand_next {
            return Ok(None);
        }
        // A string after a number type is text to read, not a number to convert: no fix,
        // which would only write another error.
        let text_operand = matches!(self.peek_n(3), TokenKind::Str { .. });
        let open = self.bump().span;
        let ty = self.ident()?;
        let close = self.bump().span;
        let operand = self.nested(|p| p.postfix(true))?;
        let cast = Span::new(open.start as usize, close.end as usize);
        let mut d = Diagnostic::error("C0117", "Cairn has no casts", cast).with_label("a C# cast");
        if number && text_operand {
            d = d.with_note(format!(
                "a number is read from text with `{name}.Parse(text)`, which is `None` when the text isn't one"
            ));
            self.diags.push(d);
            return Ok(Some(operand));
        }
        if number {
            d = d
                .with_note(format!(
                    "a number becomes a `{name}` by calling `{name}(...)`"
                ))
                .with_certain_fix(
                    format!("use `{name}(...)`"),
                    vec![
                        Edit {
                            span: Span::new(open.start as usize, operand.span.start as usize),
                            replacement: format!("{name}("),
                        },
                        Edit {
                            span: Span::at(operand.span.end),
                            replacement: ")".into(),
                        },
                    ],
                );
            self.diags.push(d);
            let callee = self.mk(ExprKind::Name(ty), start);
            return Ok(Some(self.mk(
                ExprKind::Call {
                    callee: Box::new(callee),
                    args: vec![Arg {
                        name: None,
                        value: operand,
                    }],
                },
                start,
            )));
        }
        d = d.with_note(cast_note(&name));
        self.diags.push(d);
        Ok(Some(operand))
    }

    /// `[1, 2]`, `[]`, `["a": 1]` or `[:]`.
    fn collection(&mut self, start: Span) -> PResult<Expr> {
        self.expect(P::LBracket)?;
        if self.eat(P::Colon) {
            self.expect(P::RBracket)?;
            return Ok(self.mk(ExprKind::Map(Vec::new()), start));
        }
        if self.eat(P::RBracket) {
            return Ok(self.mk(ExprKind::List(Vec::new()), start));
        }
        let first = self.with_colon(true, |p| p.expr())?;
        if self.eat(P::Colon) {
            let mut entries = vec![(first, self.with_colon(false, |p| p.expr())?)];
            while self.eat(P::Comma) {
                if self.at(P::RBracket) {
                    break;
                }
                let k = self.with_colon(true, |p| p.expr())?;
                self.expect(P::Colon)?;
                entries.push((k, self.with_colon(false, |p| p.expr())?));
            }
            self.expect(P::RBracket)?;
            return Ok(self.mk(ExprKind::Map(entries), start));
        }
        if self.at_kw(Kw::For) {
            return self.comprehension(start, first);
        }
        let mut items = vec![first];
        while self.eat(P::Comma) {
            if self.at(P::RBracket) {
                break;
            }
            items.push(self.with_colon(false, |p| p.expr())?);
        }
        self.expect(P::RBracket)?;
        Ok(self.mk(ExprKind::List(items), start))
    }

    fn branch(&mut self) -> PResult<Expr> {
        if self.at(P::LBrace) {
            let start = self.span();
            let b = self.block()?;
            return Ok(self.mk(ExprKind::Block(b), start));
        }
        self.expr()
    }

    fn if_expr(&mut self, start: Span) -> PResult<Expr> {
        self.bump();
        let cond = if self.at(P::LParen) {
            self.bump();
            let cond = self.with_colon(false, |p| p.expr())?;
            self.expect(P::RParen)?;
            cond
        } else {
            match self.bare_header(start)? {
                Some(cond) => cond,
                None => return Ok(self.empty_block(start)),
            }
        };
        let then = self.branch()?;
        // C# statement style: `if (c) x = 1; else x = 2;`
        if self.at(P::Semi) && *self.peek_n(1) == TokenKind::Kw(Kw::Else) {
            self.bump();
        }
        let otherwise = if self.eat_kw(Kw::Else) {
            Some(Box::new(self.branch()?))
        } else if self.at_elif() {
            Some(Box::new(self.elif()?))
        } else {
            None
        };
        Ok(self.mk(
            ExprKind::If {
                cond: Box::new(cond),
                then: Box::new(then),
                otherwise,
            },
            start,
        ))
    }

    fn match_expr(&mut self, start: Span) -> PResult<Expr> {
        self.bump();
        let scrutinee = self.expr()?;
        self.expect(P::LBrace)?;
        let arms = self.match_arms()?;
        Ok(self.mk(
            ExprKind::Match {
                scrutinee: Box::new(scrutinee),
                arms,
            },
            start,
        ))
    }

    /// The arms of a `match`, from after its `{` to past its `}`.
    fn match_arms(&mut self) -> PResult<Vec<MatchArm>> {
        let mut arms = Vec::new();
        while !self.at(P::RBrace) && *self.peek() != TokenKind::Eof {
            let arm_start = self.span();
            self.statement_at = arm_start.start;
            self.case_in_match();
            let pat = self.pattern()?;
            let more = self.or_patterns()?;
            let guard = if self.eat_kw(Kw::When) {
                let saved = std::mem::replace(&mut self.in_guard, true);
                let g = self.expr();
                self.in_guard = saved;
                Some(g?)
            } else {
                None
            };
            self.expect(P::FatArrow)?;
            let body = self.expr()?;
            let block_like = body.kind.is_block_like();
            let span = self.since(arm_start);
            arms.push(MatchArm {
                pat,
                guard,
                body,
                span,
            });
            // `1 | 2 => ...`: the others' values are the first's, checked there.
            arms.extend(more.into_iter().map(|pat| MatchArm {
                span: pat.span,
                body: Expr {
                    kind: ExprKind::Error,
                    span: Span::at(pat.span.end),
                },
                guard: None,
                pat,
            }));
            if self.at(P::Semi) {
                self.arm_with_semi();
            } else if !self.eat(P::Comma) && !self.at(P::RBrace) && !block_like {
                self.error_expected("`,`");
            }
        }
        self.expect(P::RBrace)?;
        Ok(arms)
    }

    fn for_expr(&mut self, start: Span) -> PResult<Expr> {
        self.bump();
        if self.at_for_each() {
            return self.for_each(start, false);
        }
        self.expect(P::LParen)?;
        let init = if self.at(P::Semi) {
            None
        } else if self.at_kw(Kw::Let) || self.at_kw(Kw::Var) {
            Some(Box::new(self.let_stmt(false)?))
        } else if let Some(local) = self.foreign_local(false) {
            Some(Box::new(local?))
        } else {
            let s = self.span();
            let e = self.expr()?;
            Some(Box::new(Stmt {
                kind: StmtKind::Expr {
                    expr: e,
                    semi: true,
                },
                span: self.since(s),
            }))
        };
        self.expect(P::Semi)?;
        let cond = if self.at(P::Semi) {
            None
        } else {
            Some(Box::new(self.expr()?))
        };
        self.expect(P::Semi)?;
        let step = if self.at(P::RParen) {
            None
        } else {
            Some(Box::new(self.expr()?))
        };
        self.expect(P::RParen)?;
        let init = self.counted_let(init, step.as_deref());
        let body = self.embedded()?;
        Ok(self.mk(
            ExprKind::For {
                init,
                cond,
                step,
                body: Box::new(body),
            },
            start,
        ))
    }

    fn foreach(&mut self, start: Span, is_await: bool) -> PResult<Expr> {
        self.expect_kw(Kw::Foreach)?;
        if self.at_foreign_each() {
            return self.for_each(start, is_await);
        }
        self.expect(P::LParen)?;
        if self.at_kw(Kw::Var) || self.at_kw(Kw::Let) {
            let span = self.bump().span;
            self.diags.push(
                Diagnostic::error(
                    "C0114",
                    "a `foreach` binding is always immutable, so it takes no `var` or `let`",
                    span,
                )
                .with_certain_fix(
                    "remove it",
                    vec![Edit {
                        span: Span::new(span.start as usize, self.span().start as usize),
                        replacement: String::new(),
                    }],
                ),
            );
        }
        let pat = self.pattern()?;
        self.expect_kw(Kw::In)?;
        let iter = self.expr()?;
        self.expect(P::RParen)?;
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

    // ---------------------------------------------------------------- patterns

    fn pattern(&mut self) -> PResult<Pattern> {
        self.nested(|p| p.pattern_inner())
    }

    fn pattern_inner(&mut self) -> PResult<Pattern> {
        let start = self.span();
        let kind = match self.peek().clone() {
            TokenKind::Ident(name) if name == "_" => {
                self.bump();
                PatternKind::Wild
            }
            TokenKind::Int { text, suffix } => {
                self.bump();
                PatternKind::Lit(Lit::Int { text, suffix })
            }
            TokenKind::Float { text, suffix } => {
                self.bump();
                PatternKind::Lit(Lit::Float { text, suffix })
            }
            TokenKind::Punct(P::Minus) => {
                self.bump();
                match self.peek().clone() {
                    TokenKind::Int { text, suffix } => {
                        self.bump();
                        PatternKind::Lit(Lit::Int {
                            text: format!("-{text}"),
                            suffix,
                        })
                    }
                    TokenKind::Float { text, suffix } => {
                        self.bump();
                        PatternKind::Lit(Lit::Float {
                            text: format!("-{text}"),
                            suffix,
                        })
                    }
                    _ => {
                        self.error_expected("a number");
                        return Err(());
                    }
                }
            }
            TokenKind::Str {
                parts,
                interpolated,
            } => {
                self.bump();
                if interpolated {
                    self.diags.push(Diagnostic::error(
                        "C0115",
                        "a pattern can't be an interpolated string",
                        start,
                    ));
                }
                PatternKind::Lit(Lit::Str(self.str_segments(parts)))
            }
            TokenKind::Kw(Kw::True) => {
                self.bump();
                PatternKind::Lit(Lit::Bool(true))
            }
            TokenKind::Kw(Kw::False) => {
                self.bump();
                PatternKind::Lit(Lit::Bool(false))
            }
            TokenKind::Punct(P::LParen) => {
                self.bump();
                if self.eat(P::RParen) {
                    PatternKind::Lit(Lit::Unit)
                } else {
                    let mut elems = vec![self.pattern()?];
                    while self.eat(P::Comma) {
                        elems.push(self.pattern()?);
                    }
                    self.expect(P::RParen)?;
                    if elems.len() == 1 {
                        return Ok(Pattern {
                            kind: elems.pop().unwrap().kind,
                            span: self.since(start),
                        });
                    }
                    PatternKind::Tuple(elems)
                }
            }
            // A list's shape (decision 0056): `[]`, `[first, ..]`, `[.., last]`, `[a, b]`.
            TokenKind::Punct(P::LBracket) => {
                self.bump();
                let mut items = Vec::new();
                let mut rest = None;
                while !self.at(P::RBracket) {
                    if self.at(P::DotDot) {
                        let dots = self.span();
                        self.bump();
                        if rest.is_some() {
                            self.diags.push(
                                Diagnostic::error(
                                    "C0124",
                                    "a list pattern has one `..` at most: what would each one match?",
                                    dots,
                                )
                                .with_label("a second `..`"),
                            );
                        }
                        rest = Some(items.len());
                        // `..rest` (Rust's and C# 11's way to bind the rest) or `.. var rest`.
                        let named = match self.peek().clone() {
                            TokenKind::Ident(n) if n != "_" => Some(n),
                            TokenKind::Kw(Kw::Var | Kw::Let) => {
                                match self.toks.get(self.pos + 1).map(|t| t.kind.clone()) {
                                    Some(TokenKind::Ident(n)) => {
                                        self.bump();
                                        Some(n)
                                    }
                                    _ => None,
                                }
                            }
                            _ => None,
                        };
                        if let Some(name) = named {
                            let at = self.span();
                            self.bump();
                            let whole = Span {
                                start: dots.start,
                                end: at.end,
                            };
                            self.diags.push(
                                Diagnostic::error(
                                    "C0125",
                                    format!("`..` binds nothing in Cairn, so `{name}` would never get a value"),
                                    whole,
                                )
                                .with_label("the rest of the list isn't bound")
                                .with_note("write `..`, and take the rest of the list with a slice: after `[first, ..]`, `xs[1..]` is everything but the first, a copy you can see")
                                .with_fix("write `..`", vec![Edit { span: whole, replacement: "..".into() }]),
                            );
                        }
                    } else {
                        items.push(self.pattern()?);
                    }
                    if !self.eat(P::Comma) {
                        break;
                    }
                }
                self.expect(P::RBracket)?;
                PatternKind::List { items, rest }
            }
            TokenKind::Ident(name) if name == "null" => {
                let span = self.bump().span;
                self.no_null(span);
                PatternKind::Name(Ident {
                    name: "None".into(),
                    span,
                })
            }
            TokenKind::Ident(_) => {
                let path = self.path()?;
                if let Some(whole) = self.type_pattern(&path) {
                    return Ok(whole);
                }
                if self.at(P::LParen) {
                    self.bump();
                    let mut args = Vec::new();
                    while !self.at(P::RParen) {
                        args.push(self.pattern()?);
                        if !self.eat(P::Comma) {
                            break;
                        }
                    }
                    self.expect(P::RParen)?;
                    PatternKind::Case {
                        path,
                        args: Some(args),
                    }
                } else if path.segments.len() > 1 {
                    PatternKind::Case { path, args: None }
                } else {
                    PatternKind::Name(path.segments.into_iter().next().unwrap())
                }
            }
            _ => {
                self.error_expected("a pattern");
                return Err(());
            }
        };
        Ok(Pattern {
            kind,
            span: self.since(start),
        })
    }
}

enum BlockEntry {
    Stmt(Stmt),
    Tail(Expr),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::apply_fix;

    fn parse_ok(src: &str) -> File {
        let (file, diags) = parse_file(src);
        assert!(diags.is_empty(), "unexpected diagnostics: {diags:#?}");
        file
    }

    fn first_expr(src: &str) -> Expr {
        let mut file = parse_ok(src);
        match std::mem::take(&mut file.decls).into_iter().next().unwrap() {
            TopDecl::Stmt(Stmt {
                kind: StmtKind::Let { init: Some(e), .. },
                ..
            }) => e,
            TopDecl::Stmt(Stmt {
                kind: StmtKind::Expr { expr, .. },
                ..
            }) => expr,
            other => panic!("not an expression: {other:?}"),
        }
    }

    #[test]
    fn precedence() {
        let e = first_expr("let x = 1 + 2 * 3 == 7 && ok;");
        let ExprKind::Binary {
            op: BinOp::And,
            lhs,
            ..
        } = e.kind
        else {
            panic!("{e:?}")
        };
        let ExprKind::Binary {
            op: BinOp::Eq, lhs, ..
        } = lhs.kind
        else {
            panic!()
        };
        let ExprKind::Binary {
            op: BinOp::Add,
            rhs,
            ..
        } = lhs.kind
        else {
            panic!()
        };
        assert!(matches!(rhs.kind, ExprKind::Binary { op: BinOp::Mul, .. }));
    }

    #[test]
    fn await_then_try() {
        let e = first_expr("let r = await Http.Get(url)?;");
        let ExprKind::Try(inner) = e.kind else {
            panic!("{e:?}")
        };
        assert!(matches!(inner.kind, ExprKind::Await(_)));
    }

    #[test]
    fn generic_call_vs_less_than() {
        let e = first_expr("let r = Llm.Ask<Review>(prompt);");
        let ExprKind::Call { callee, .. } = e.kind else {
            panic!()
        };
        assert!(matches!(callee.kind, ExprKind::Generic { .. }));
        let e = first_expr("let r = answer?.Json<Seen>();");
        let ExprKind::Call { callee, .. } = e.kind else {
            panic!()
        };
        assert!(matches!(callee.kind, ExprKind::Generic { .. }));
        let e = first_expr("let b = a?.Count < b;");
        assert!(matches!(e.kind, ExprKind::Binary { op: BinOp::Lt, .. }));
        let e = first_expr("let b = a < b;");
        assert!(matches!(e.kind, ExprKind::Binary { op: BinOp::Lt, .. }));
    }

    #[test]
    fn ranges_and_is() {
        let e = first_expr("let r = s.Slice(pos..);");
        let ExprKind::Call { args, .. } = e.kind else {
            panic!()
        };
        assert!(matches!(
            args[0].value.kind,
            ExprKind::Range { end: None, .. }
        ));
        let e = first_expr("let ok = q.Pop() is Some((a, b)) && a > 0;");
        let ExprKind::Binary {
            op: BinOp::And,
            lhs,
            ..
        } = e.kind
        else {
            panic!()
        };
        assert!(matches!(lhs.kind, ExprKind::Is { .. }));
    }

    #[test]
    fn lambdas_tuples_collections() {
        assert!(matches!(
            first_expr("let f = x => x * 2;").kind,
            ExprKind::Lambda { .. }
        ));
        assert!(matches!(
            first_expr("let f = (int a, int b) => a + b;").kind,
            ExprKind::Lambda { .. }
        ));
        assert!(matches!(
            first_expr("let t = (1, 2);").kind,
            ExprKind::Tuple(_)
        ));
        assert!(matches!(
            first_expr("let p = (1 + 2);").kind,
            ExprKind::Binary { .. }
        ));
        assert!(matches!(
            first_expr("let m = [\"a\": 1];").kind,
            ExprKind::Map(_)
        ));
        assert!(matches!(first_expr("let m = [:];").kind, ExprKind::Map(_)));
        assert!(matches!(first_expr("let l = [];").kind, ExprKind::List(_)));
    }

    #[test]
    fn declarations() {
        let file = parse_ok(
            "public record Point(double X, double Y) { public double Length() => X; }\n\
             (int, int)? TwoSum(List<int> nums, int target) { return None; }\n\
             enum Shape { Circle(double R), Empty, }\n\
             [Replay(\"x.jsonl\"), Allow(Net)] test \"t\" { Assert.True(true); }",
        );
        assert_eq!(file.decls.len(), 4);
        assert!(file.decls.iter().all(|d| matches!(d, TopDecl::Item(_))));
    }

    #[test]
    fn missing_semicolon_has_a_fix() {
        let src = "let x = 1\nlet y = 2;";
        let (_, diags) = parse_file(src);
        assert_eq!(diags.len(), 1, "{diags:#?}");
        assert_eq!(diags[0].code, "C0110");
        assert_eq!(apply_fix(src, &diags[0].fixes[0]), "let x = 1;\nlet y = 2;");
    }

    #[test]
    fn new_and_null_have_fixes() {
        let src = "let p = new Point(1, 2) ?? null;";
        let (_, diags) = parse_file(src);
        let codes: Vec<_> = diags.iter().map(|d| d.code).collect();
        assert_eq!(codes, ["C0112", "C0113"]);
        assert_eq!(
            apply_fix(src, &diags[0].fixes[0]),
            "let p = Point(1, 2) ?? null;"
        );
    }

    #[test]
    fn missing_semicolon_does_not_hide_later_errors() {
        let (file, diags) = parse_file("let a = 1\nlet q = null;\nlet r = 3;");
        let codes: Vec<_> = diags.iter().map(|d| d.code).collect();
        assert_eq!(codes, ["C0110", "C0113"]);
        assert_eq!(file.decls.len(), 3);
    }

    #[test]
    fn recovers_after_an_error() {
        let (file, diags) = parse_file("let x = ;\nlet y = 2;");
        assert_eq!(diags.len(), 1);
        assert_eq!(file.decls.len(), 1);
    }
}
