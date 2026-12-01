//! `cairn fmt`: one style, no options (decisions 0001 and 0025).
//!
//! The formatter works on tokens, not on the syntax tree: it keeps every token and comment
//! exactly as written and in the same order, and decides only the white space between
//! them. So it can't change what a program means, and it's checked: the tokens of the
//! result have to be the tokens of the source.
//!
//! What it decides: indentation (four spaces, by brackets and by lines that carry on a
//! statement), the space between two tokens on a line, where `{` and `else` go, blank
//! lines, and the end of the file. What it leaves alone: where the author broke a line,
//! and how far a comment at the end of a line sits from the code.

use super::lexer::{lex, Kw, Token, TokenKind, P};
use crate::diag::Diagnostic;

/// A token or a comment, with what was between it and the piece before it.
#[derive(Debug)]
struct Piece<'a> {
    text: &'a str,
    kind: Kind<'a>,
    /// White space (on the same line) before it in the source.
    gap: usize,
    /// A `-` that negates what follows, as opposed to one that subtracts.
    unary: bool,
    /// For `<` and `>`: whether they enclose type arguments. For `:`: whether it's the
    /// one before interfaces or bounds. As the parser saw it; `None` when the file
    /// doesn't parse, and nobody knows.
    angle: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind<'a> {
    Token(&'a TokenKind),
    /// `// ...` or `/// ...`: runs to the end of the line.
    LineComment,
    BlockComment,
}

#[derive(Debug, Default)]
struct Line<'a> {
    pieces: Vec<Piece<'a>>,
    /// Blank lines before it in the source.
    blank_before: usize,
}

fn punct<'a>(k: Kind<'a>) -> Option<&'a P> {
    match k {
        Kind::Token(TokenKind::Punct(p)) => Some(p),
        _ => None,
    }
}

fn is(k: Kind, p: P) -> bool {
    punct(k).is_some_and(|q| *q == p)
}

/// A name, a literal or a keyword: something that reads as a word.
fn wordy(k: Kind) -> bool {
    matches!(
        k,
        Kind::Token(
            TokenKind::Ident(_)
                | TokenKind::Kw(_)
                | TokenKind::Int { .. }
                | TokenKind::Float { .. }
                | TokenKind::Str { .. }
        )
    )
}

/// Something a value can end with, so a `-` after it subtracts and a `(` after it calls.
fn ends_value(k: Kind) -> bool {
    match k {
        Kind::Token(TokenKind::Kw(kw)) => matches!(kw, Kw::This | Kw::True | Kw::False),
        Kind::Token(TokenKind::Punct(p)) => matches!(
            p,
            P::RParen | P::RBracket | P::RBrace | P::Question | P::PlusPlus | P::MinusMinus
        ),
        Kind::Token(_) => true,
        _ => false,
    }
}

fn binary(p: &P) -> bool {
    matches!(
        p,
        P::Eq
            | P::EqEq
            | P::NotEq
            | P::Le
            | P::Ge
            | P::Plus
            | P::Star
            | P::Slash
            | P::Percent
            | P::AndAnd
            | P::OrOr
            | P::PlusEq
            | P::MinusEq
            | P::StarEq
            | P::SlashEq
            | P::PercentEq
            | P::FatArrow
            | P::QuestionQuestion
    )
}

/// Splits the source into lines of tokens and comments.
fn lines<'a>(src: &'a str, tokens: &'a [Token]) -> Vec<Line<'a>> {
    let mut out: Vec<Line<'a>> = Vec::new();
    let mut current = Line::default();
    let mut blanks = 0usize;
    let mut pos = 0usize;
    // Ends the current line, if it has anything on it.
    fn flush<'a>(out: &mut Vec<Line<'a>>, current: &mut Line<'a>, blanks: &mut usize) {
        if !current.pieces.is_empty() {
            out.push(std::mem::take(current));
            *blanks = 0;
        }
    }
    let bytes = src.as_bytes();
    let mut gap = 0usize;
    let scan = |to: usize,
                out: &mut Vec<Line<'a>>,
                current: &mut Line<'a>,
                blanks: &mut usize,
                gap: &mut usize,
                pos: &mut usize| {
        while *pos < to {
            match bytes[*pos] {
                b'\n' => {
                    if current.pieces.is_empty() {
                        *blanks += 1;
                    } else {
                        flush(out, current, blanks);
                    }
                    *gap = 0;
                    *pos += 1;
                }
                b' ' | b'\t' | b'\r' => {
                    *gap += 1;
                    *pos += 1;
                }
                b'/' if bytes.get(*pos + 1) == Some(&b'/') => {
                    let end = src[*pos..to].find('\n').map_or(to, |i| *pos + i);
                    if current.pieces.is_empty() {
                        current.blank_before = *blanks;
                    }
                    current.pieces.push(Piece {
                        text: src[*pos..end].trim_end(),
                        kind: Kind::LineComment,
                        gap: *gap,
                        unary: false,
                        angle: None,
                    });
                    *gap = 0;
                    *pos = end;
                }
                b'/' if bytes.get(*pos + 1) == Some(&b'*') => {
                    let end = src[*pos..to].find("*/").map_or(to, |i| *pos + i + 2);
                    if current.pieces.is_empty() {
                        current.blank_before = *blanks;
                    }
                    current.pieces.push(Piece {
                        text: &src[*pos..end],
                        kind: Kind::BlockComment,
                        gap: *gap,
                        unary: false,
                        angle: None,
                    });
                    *gap = 0;
                    *pos = end;
                }
                _ => *pos += 1,
            }
        }
    };
    for t in tokens {
        if matches!(t.kind, TokenKind::Eof) {
            break;
        }
        let (start, end) = (t.span.start as usize, t.span.end as usize);
        scan(
            start,
            &mut out,
            &mut current,
            &mut blanks,
            &mut gap,
            &mut pos,
        );
        if current.pieces.is_empty() {
            current.blank_before = blanks;
        }
        current.pieces.push(Piece {
            text: &src[start..end],
            kind: Kind::Token(&t.kind),
            gap,
            unary: false,
            angle: None,
        });
        gap = 0;
        pos = end;
    }
    scan(
        src.len(),
        &mut out,
        &mut current,
        &mut blanks,
        &mut gap,
        &mut pos,
    );
    flush(&mut out, &mut current, &mut blanks);
    out
}

/// The last token on a line, past any comment after it.
fn last_code<'a>(line: &Line<'a>) -> Option<Kind<'a>> {
    line.pieces
        .iter()
        .rev()
        .map(|p| p.kind)
        .find(|k| matches!(k, Kind::Token(_)))
}

fn first_code<'a>(line: &Line<'a>) -> Option<Kind<'a>> {
    line.pieces
        .iter()
        .map(|p| p.kind)
        .find(|k| matches!(k, Kind::Token(_)))
}

/// `{` on a line of its own goes up to the line it opens; `else` goes up beside its `}`.
fn join<'a>(lines: Vec<Line<'a>>) -> Vec<Line<'a>> {
    let mut out: Vec<Line<'a>> = Vec::new();
    for mut line in lines {
        let lone_brace = line.pieces.len() == 1 && is(line.pieces[0].kind, P::LBrace);
        let starts_else = matches!(
            line.pieces.first().map(|p| p.kind),
            Some(Kind::Token(TokenKind::Kw(Kw::Else)))
        );
        let joins = match out.last() {
            Some(prev) if line.blank_before == 0 => {
                let ends_in_comment = prev
                    .pieces
                    .last()
                    .is_some_and(|p| p.kind == Kind::LineComment);
                let ends_brace = last_code(prev).is_some_and(|k| is(k, P::RBrace));
                !ends_in_comment
                    && last_code(prev).is_some()
                    && (lone_brace || (starts_else && ends_brace))
            }
            _ => false,
        };
        if joins {
            line.pieces[0].gap = 1;
            out.last_mut()
                .expect("checked")
                .pieces
                .append(&mut line.pieces);
        } else {
            out.push(line);
        }
    }
    out
}

/// How many spaces go between `a` and `b` on one line.
fn space(a: &Piece, b: &Piece) -> usize {
    // What the author did, for the few places only the parser could decide.
    let keep = (b.gap > 0) as usize;
    // A comment at the end of a line stays where the author put it, at least a space away.
    if b.kind == Kind::LineComment {
        return b.gap.max(1);
    }
    if a.kind == Kind::BlockComment || b.kind == Kind::BlockComment {
        return keep;
    }
    let (pa, pb) = (punct(a.kind), punct(b.kind));
    let keyword = matches!(a.kind, Kind::Token(TokenKind::Kw(kw)) if !matches!(kw, Kw::This | Kw::True | Kw::False));
    // Nothing inside the edges of round and square brackets, or before a separator.
    if matches!(pa, Some(P::LParen | P::LBracket)) {
        return 0;
    }
    if matches!(pb, Some(P::RParen | P::RBracket | P::Comma | P::Semi)) {
        return 0;
    }
    if matches!(pa, Some(P::Comma | P::Semi)) {
        return 1;
    }
    // Member access and ranges hold their sides together.
    let tight =
        |p: Option<&P>| matches!(p, Some(P::Dot | P::QuestionDot | P::DotDot | P::DotDotEq));
    if tight(pa) || tight(pb) {
        return 0;
    }
    // Braces on one line have a space inside each edge, and one before: `{ }`, `{ get; }`.
    if matches!(pa, Some(P::LBrace)) || matches!(pb, Some(P::RBrace | P::LBrace)) {
        return 1;
    }
    // `<` and `>` around type arguments are tight inside and against the name before
    // them, with what follows `>` spaced like after any name; the comparing ones have a
    // space each side. In a file that doesn't parse, they stay as written.
    for (p, kind, side_a) in [(a, pa, true), (b, pb, false)] {
        if !matches!(kind, Some(P::Lt | P::Gt)) {
            continue;
        }
        match p.angle {
            None => return keep,
            Some(false) => return 1,
            Some(true) => {
                let opens = matches!(kind, Some(P::Lt));
                // Inside the brackets, and between a name and its `<`.
                if (opens && side_a) || (!opens && !side_a) || (opens && !side_a) {
                    return 0;
                }
                // After the closing `>`: `List<int> xs`, `Foo<int>(x)`, `Map<K, V>?`.
                return match punct(b.kind) {
                    Some(P::LParen | P::Question | P::Gt | P::LBracket) => 0,
                    Some(P::Colon | P::QuestionQuestion) => keep,
                    Some(P::LBrace) => 1,
                    Some(q) if binary(q) => 1,
                    _ => wordy(b.kind) as usize,
                };
            }
        }
    }
    // `record Sq(...) : Shape` and `where T : Comparable<T>` set the colon apart;
    // `x: int`, `name: value` and `"key": 1` keep it against the name.
    if matches!(pb, Some(P::Colon)) {
        return match b.angle {
            Some(apart) => apart as usize,
            None => keep,
        };
    }
    if matches!(pa, Some(P::Colon)) {
        return 1;
    }
    // `x?`, `int?`: tight on the left; on the right as written (`int? Half`, `F()?;`).
    // `??` written tight against a type is two of those (`int??`), not the operator.
    let tight_pair = |p: &Piece| is(p.kind, P::QuestionQuestion) && p.gap == 0;
    if matches!(pb, Some(P::Question)) || tight_pair(b) {
        return 0;
    }
    if matches!(pa, Some(P::Question)) || tight_pair(a) {
        return if pb.is_some_and(binary) { 1 } else { keep };
    }
    if matches!(pb, Some(P::PlusPlus | P::MinusMinus)) && ends_value(a.kind) {
        return 0;
    }
    // `!x` and `-x` hold on to what they apply to; `a - b` has a space each side.
    if matches!(pa, Some(P::Bang)) || (matches!(pa, Some(P::Minus)) && a.unary) {
        return 0;
    }
    if matches!(pa, Some(P::Minus)) || (matches!(pb, Some(P::Minus)) && !b.unary) {
        return 1;
    }
    if matches!(pb, Some(P::Minus)) && matches!(pa, Some(P::RParen)) {
        return 1;
    }
    if pa.is_some_and(binary) || pb.is_some_and(binary) {
        return 1;
    }
    if keyword {
        // `if (`, `return -1`, `in [`, `return !done`.
        return 1;
    }
    // A call or an index hugs what it's applied to. After `)` it may be that
    // (`f(x)[0]`) or a new value (`if (c) [] else xs`): as the author spaced it.
    if matches!(pb, Some(P::LParen | P::LBracket)) && ends_value(a.kind) {
        return if matches!(pa, Some(P::RParen)) {
            keep
        } else {
            0
        };
    }
    if wordy(a.kind) && wordy(b.kind) {
        return 1;
    }
    // After a closing bracket, a word starts something new: `) uses`, `} else`, `] async`.
    if matches!(pa, Some(P::RParen | P::RBracket | P::RBrace)) && wordy(b.kind) {
        return 1;
    }
    keep
}

fn opener(k: Kind) -> bool {
    matches!(punct(k), Some(P::LParen | P::LBracket | P::LBrace))
}

fn closer(k: Kind) -> bool {
    matches!(punct(k), Some(P::RParen | P::RBracket | P::RBrace))
}

/// Whether a line that ends with `k` has finished what it was saying, so the next line
/// starts something new instead of carrying it on.
fn finishes(k: Kind) -> bool {
    matches!(
        punct(k),
        Some(P::Semi | P::LBrace | P::RBrace | P::Comma | P::LParen | P::LBracket)
    )
}

fn layout(src: &str, tokens: &[Token]) -> String {
    let mut all = join(lines(src, tokens));
    // Which `<` and `>` enclose types: the parser's word, when the file parses.
    if let Some(brackets) = super::parser::type_brackets(src) {
        let brackets: std::collections::HashSet<u32> = brackets.into_iter().collect();
        let base = src.as_ptr() as usize;
        for line in &mut all {
            for p in &mut line.pieces {
                if matches!(punct(p.kind), Some(P::Lt | P::Gt | P::Colon)) {
                    let at = (p.text.as_ptr() as usize - base) as u32;
                    p.angle = Some(brackets.contains(&at));
                }
            }
        }
    }
    // Which `-`s negate: the ones that don't follow a value.
    let mut before: Option<Kind> = None;
    for line in &mut all {
        for i in 0..line.pieces.len() {
            let kind = line.pieces[i].kind;
            if !matches!(kind, Kind::Token(_)) {
                continue;
            }
            if is(kind, P::Minus) {
                // After `)` it could be either (`f(x) - 1`, `if (c) -1 else 1`): the
                // author's own spacing says which.
                let leans_right = line.pieces[i].gap > 0
                    && line.pieces.get(i + 1).is_some_and(|next| next.gap == 0);
                let after_paren = before.is_some_and(|k| is(k, P::RParen));
                line.pieces[i].unary =
                    !before.is_some_and(ends_value) || (after_paren && leans_right);
            }
            before = Some(kind);
        }
    }
    let mut out = String::new();
    // For each bracket still open: the indent of the line it was opened on.
    let mut open: Vec<usize> = Vec::new();
    // The last token of the last line of code, and whether that line was an attribute.
    let mut last: Option<Kind> = None;
    let mut after_attribute = false;
    let mut after_opener = false;
    for line in &all {
        let first = first_code(line);
        // Closing brackets at the start of a line put it back where their openers were.
        let mut indent = open.last().map_or(0, |i| i + 1);
        let mut leading = 0;
        for p in &line.pieces {
            if !closer(p.kind) {
                break;
            }
            if let Some(i) = open.pop() {
                indent = i;
            }
            leading += 1;
        }
        let carries_on = first.is_some()
            && leading == 0
            && !after_attribute
            && last.is_some_and(|k| !finishes(k));
        if carries_on {
            indent += 1;
        }
        let depth_before = open.len();
        // A bracket opened on this line belongs to the statement the line is part of:
        // if the line first closes one from an earlier line (the `)` of a parameter list
        // spread over lines, then `{`), that's where the statement began.
        let mut home = indent;
        for p in line.pieces.iter().skip(leading) {
            if opener(p.kind) {
                // A block's body is indented from where its statement began, even when
                // the `{` comes at the end of a line that carries the statement on
                // (`where T : Comparable<T> {`).
                let block = is(p.kind, P::LBrace) && carries_on;
                open.push(if block { home.saturating_sub(1) } else { home });
            } else if closer(p.kind) {
                if let Some(i) = open.pop() {
                    home = home.min(i);
                }
            }
        }
        // One blank line at most, and none just inside a bracket's two ends.
        let blank = line.blank_before > 0 && !out.is_empty() && !after_opener && leading == 0;
        if blank {
            out.push('\n');
        }
        out.push_str(&" ".repeat(indent * 4));
        for (i, p) in line.pieces.iter().enumerate() {
            if i > 0 {
                out.push_str(&" ".repeat(space(&line.pieces[i - 1], p)));
            }
            out.push_str(p.text);
        }
        out.push('\n');
        if let Some(k) = last_code(line) {
            // `[Tool("...")]` on its own line: what follows is the declaration, not more
            // of the same statement.
            after_attribute = !carries_on
                && first.is_some_and(|f| is(f, P::LBracket))
                && is(k, P::RBracket)
                && open.len() == depth_before;
            last = Some(k);
        }
        after_opener = last_code(line).is_some_and(opener)
            && line
                .pieces
                .last()
                .is_some_and(|p| matches!(p.kind, Kind::Token(_)));
    }
    out
}

/// Formats Cairn source. `Err` has the errors that stop it: a file whose text can't be
/// split into tokens is left alone.
pub fn format(src: &str) -> Result<String, Vec<Diagnostic>> {
    let (tokens, diags) = lex(src);
    if diags.iter().any(Diagnostic::is_error) {
        return Err(diags);
    }
    let out = layout(src, &tokens);
    // The promise: only white space changed. The tokens of the result, as text, are the
    // tokens of the source.
    let (again, _) = lex(&out);
    let text = |src: &'_ str, t: &Token| -> String {
        src[t.span.start as usize..t.span.end as usize].to_string()
    };
    let same = tokens.len() == again.len()
        && tokens
            .iter()
            .zip(&again)
            .all(|(a, b)| text(src, a) == text(&out, b));
    Ok(if same { out } else { src.to_string() })
}
