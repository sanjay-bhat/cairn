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
    /// The last thing on its line.
    last: bool,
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
                        last: false,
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
                        last: false,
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
            last: false,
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

/// `{` on a line of its own goes up to the line it opens, and `else` goes up beside its
/// `}`, blank lines between them or not. A `{` after a finished line (`;`, `}`, `{`) is a
/// block of its own and stays where it is.
fn join<'a>(lines: Vec<Line<'a>>) -> Vec<Line<'a>> {
    let mut out: Vec<Line<'a>> = Vec::new();
    for mut line in lines {
        let lone_brace = line.pieces.first().is_some_and(|p| is(p.kind, P::LBrace))
            && line
                .pieces
                .iter()
                .skip(1)
                .all(|p| !matches!(p.kind, Kind::Token(_)));
        let starts_else = matches!(
            line.pieces.first().map(|p| p.kind),
            Some(Kind::Token(TokenKind::Kw(Kw::Else)))
        );
        let joins = out.last().is_some_and(|prev| {
            // Nothing can follow a `//` comment on its line.
            let ends_in_comment = prev
                .pieces
                .last()
                .is_some_and(|p| p.kind == Kind::LineComment);
            match last_code(prev) {
                Some(k) if !ends_in_comment => {
                    (lone_brace && !finishes(k)) || (starts_else && is(k, P::RBrace))
                }
                _ => false,
            }
        });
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
    if b.kind == Kind::LineComment || (b.kind == Kind::BlockComment && b.last) {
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
    // `record Sq(...) : Shape` and `where T : Comparable<T>` set the colon apart;
    // `x: int`, `name: value` and `"key": 1` keep it against the name.
    if matches!(pb, Some(P::Colon)) {
        return match b.angle {
            Some(apart) => apart as usize,
            None => keep,
        };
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
                    Some(P::QuestionQuestion) => 0,
                    Some(P::LBrace) => 1,
                    Some(q) if binary(q) => 1,
                    _ => wordy(b.kind) as usize,
                };
            }
        }
    }
    if matches!(pa, Some(P::Colon)) {
        return 1;
    }
    // `x?`, `int?`: tight on the left, and then a space before a name or an operator
    // (`int? Half`, `x? + 1`) and none before anything else (`F()?;`). A `??` that the
    // parser read as two optionals (`int??`) is the same; in a file that doesn't parse,
    // a `??` stays as written.
    let optionals = |p: &Piece| is(p.kind, P::QuestionQuestion) && p.angle == Some(true);
    let unknown = |p: &Piece| is(p.kind, P::QuestionQuestion) && p.angle.is_none();
    if unknown(a) || unknown(b) {
        return keep;
    }
    if matches!(pb, Some(P::Question)) || optionals(b) {
        return 0;
    }
    if matches!(pa, Some(P::Question)) || optionals(a) {
        return (wordy(b.kind) || pb.is_some_and(binary) || matches!(pb, Some(P::LBrace))) as usize;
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

/// Whether `a` and `b` written with nothing between them would read as different tokens
/// (`-` `-` as `--`, `?` `.` as `?.`, `1` `.` as the start of `1.5`): those keep a space
/// whatever the style says.
fn glues(a: &str, b: &str) -> bool {
    let risky = |c: char| "+-?.!=<>&|/*%:".contains(c);
    let (Some(x), Some(y)) = (a.chars().last(), b.chars().next()) else {
        return false;
    };
    let number_dot = (x.is_ascii_digit() && y == '.') || (x == '.' && y.is_ascii_digit());
    if !(risky(x) && risky(y)) && !number_dot {
        return false;
    }
    let joined = format!("{a}{b}");
    let (tokens, diags) = lex(&joined);
    let texts: Vec<&str> = tokens
        .iter()
        .filter(|t| !matches!(t.kind, TokenKind::Eof))
        .map(|t| &joined[t.span.start as usize..t.span.end as usize])
        .collect();
    !diags.is_empty() || texts != [a, b]
}

/// A header whose body can be one statement on the next line, without braces: `else`,
/// or `if (...)` and the like where the `)` that ends the line is the condition's own
/// (`if (c) F(x)` is a whole statement, not a header).
fn braceless_header(line: &Line) -> bool {
    let code: Vec<Kind> = line
        .pieces
        .iter()
        .map(|p| p.kind)
        .filter(|k| matches!(k, Kind::Token(_)))
        .collect();
    let kw = |k: &Kind| match k {
        Kind::Token(TokenKind::Kw(kw)) => Some(*kw),
        _ => None,
    };
    let mut at = 0;
    if code.first().and_then(kw) == Some(Kw::Else) {
        if code.len() == 1 {
            return true;
        }
        at = 1;
    }
    if !matches!(
        code.get(at).and_then(kw),
        Some(Kw::If | Kw::For | Kw::Foreach | Kw::While)
    ) || !code.get(at + 1).is_some_and(|k| is(*k, P::LParen))
    {
        return false;
    }
    let mut depth = 0usize;
    for (i, k) in code.iter().enumerate().skip(at + 1) {
        if opener(*k) {
            depth += 1;
        } else if closer(*k) {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return i + 1 == code.len();
            }
        }
    }
    false
}

fn layout(src: &str, tokens: &[Token]) -> String {
    let mut all = join(lines(src, tokens));
    for line in &mut all {
        if let Some(p) = line.pieces.last_mut() {
            p.last = true;
        }
    }
    // What only the parser knows, when the file parses.
    let marks: Option<std::collections::HashSet<u32>> =
        super::parser::type_brackets(src).map(|m| m.into_iter().collect());
    let base = src.as_ptr() as usize;
    let mut before: Option<Kind> = None;
    for line in &mut all {
        for i in 0..line.pieces.len() {
            let kind = line.pieces[i].kind;
            if !matches!(kind, Kind::Token(_)) {
                continue;
            }
            let at = (line.pieces[i].text.as_ptr() as usize - base) as u32;
            let marked = marks.as_ref().map(|m| m.contains(&at));
            if matches!(
                punct(kind),
                Some(P::Lt | P::Gt | P::Colon | P::QuestionQuestion)
            ) {
                line.pieces[i].angle = marked;
            }
            if is(kind, P::Minus) {
                let follows_value = before.is_some_and(ends_value);
                line.pieces[i].unary = match marked {
                    // The parser saw it negate, or it can't be subtracting from anything.
                    Some(negates) => negates || !follows_value,
                    // No parse. After `)` it could be either (`f(x) - 1`, `if (c) -1`):
                    // the author's own spacing says which.
                    None => {
                        let leans_right = line.pieces[i].gap > 0
                            && line.pieces.get(i + 1).is_some_and(|next| next.gap == 0);
                        !follows_value || (before.is_some_and(|k| is(k, P::RParen)) && leans_right)
                    }
                };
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
    // Headers without braces whose one-statement body hasn't finished: their indents, and
    // how many brackets were open at each. And the `if` whose body just did, for `else`.
    let mut headers: Vec<(usize, usize)> = Vec::new();
    let mut after_header = false;
    let mut finished_if: Option<(usize, usize)> = None;
    for line in &all {
        let first = first_code(line);
        // Closing brackets at the start of a line put it back where their openers were.
        let mut indent = open.last().map_or(0, |i| i + 1);
        let mut leading = 0;
        let mut closed_to: Option<usize> = None;
        for p in &line.pieces {
            if !closer(p.kind) {
                break;
            }
            if let Some(i) = open.pop() {
                // The line sits where its first bracket was opened (`});` under the
                // line with the `{`); what it opens next belongs to the outermost.
                if leading == 0 {
                    indent = i;
                }
                closed_to = Some(i);
            }
            leading += 1;
        }
        // Leaving the brackets a header was in ends it.
        headers.retain(|h| h.1 <= open.len());
        finished_if = finished_if.filter(|h| h.1 <= open.len());
        let starts_else = matches!(first, Some(Kind::Token(TokenKind::Kw(Kw::Else))));
        let starts_brace = first.is_some_and(|f| is(f, P::LBrace));
        // More of the statement on the line before. Not after an attribute (unless the
        // line plainly continues it, as `.Count` does a list on a line of its own).
        let continues = |k: Kind| {
            matches!(punct(k), Some(P::Dot | P::QuestionDot)) || punct(k).is_some_and(binary)
        };
        let mut carries_on = first.is_some()
            && leading == 0
            && !starts_brace
            && (!after_attribute || first.is_some_and(continues))
            && last.is_some_and(|k| !finishes(k));
        if first.is_some() && leading == 0 {
            match (starts_else, finished_if, headers.last()) {
                // `else` lines up with the `if` it answers.
                (true, Some((at, _)), _) if headers.is_empty() => {
                    indent = at;
                    carries_on = false;
                }
                // The body of a header without braces is one level in from the header.
                (_, _, Some(&(at, _))) => {
                    indent = at + 1;
                    if after_header {
                        carries_on = false;
                    }
                }
                _ => {}
            }
        }
        if carries_on {
            indent += 1;
        }
        if first.is_none() && last.is_some_and(|k| !finishes(k)) && !after_attribute {
            // A comment in the middle of a statement sits with the rest of it.
            indent += 1;
        }
        let depth_before = open.len();
        // A bracket opened on this line belongs to the statement the line is part of:
        // if the line first closes one from an earlier line (the `)` of a parameter list
        // spread over lines, then `{`), that's where the statement began.
        let mut home = closed_to.map_or(indent, |c| c.min(indent));
        // `where T : Comparable<T> {` and `uses Net {` end a declaration's heading: the
        // body is indented from the declaration, not from this line.
        let heading = carries_on
            && matches!(
                first,
                Some(Kind::Token(TokenKind::Kw(Kw::Where | Kw::Uses)))
            );
        for p in line.pieces.iter().skip(leading) {
            if opener(p.kind) {
                let body = heading && is(p.kind, P::LBrace);
                open.push(if body { home.saturating_sub(1) } else { home });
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
        let pad = " ".repeat(indent * 4);
        out.push_str(&pad);
        for (i, p) in line.pieces.iter().enumerate() {
            if i > 0 {
                let a = &line.pieces[i - 1];
                let mut n = space(a, p);
                if n == 0
                    && matches!(a.kind, Kind::Token(_))
                    && matches!(p.kind, Kind::Token(_))
                    && glues(a.text, p.text)
                {
                    n = 1;
                }
                // `t.0 .1` is two fields; `t.0.1` would read as `t` and the number 0.1.
                let digit = |t: &str| t.starts_with(|c: char| c.is_ascii_digit());
                if n == 0 && p.gap > 0 && digit(a.text) && is(p.kind, P::Dot) {
                    n = 1;
                }
                out.push_str(&" ".repeat(n));
            }
            if i == 0 && p.kind == Kind::BlockComment && p.text.contains('\n') {
                // A comment over several lines moves as one piece: its later lines shift
                // by as much as its first.
                let was = p.gap;
                for (n, l) in p.text.split('\n').enumerate() {
                    if n == 0 {
                        out.push_str(l);
                        continue;
                    }
                    out.push('\n');
                    let own = l.len() - l.trim_start_matches(' ').len();
                    let keep = (own + indent * 4).saturating_sub(was);
                    if !l.trim().is_empty() {
                        out.push_str(&" ".repeat(keep));
                        out.push_str(l.trim_start_matches(' '));
                    }
                }
                continue;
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
            // Headers without braces, and when their bodies end.
            after_header = false;
            if open.len() == depth_before && leading == 0 && braceless_header(line) {
                headers.push((indent, open.len()));
                after_header = true;
                finished_if = None;
            } else if finishes(k) && open.len() <= depth_before {
                // A finished statement is the whole body of every header waiting for one.
                let innermost_if = headers.last().copied();
                finished_if = if starts_else {
                    None
                } else {
                    innermost_if.or(finished_if)
                };
                if !headers.is_empty() {
                    headers.clear();
                } else if !starts_else && innermost_if.is_none() {
                    finished_if = None;
                }
            }
        }
        after_opener = last_code(line).is_some_and(opener);
    }
    out
}

/// The comments of a program, without their white space: what has to survive beside
/// the tokens.
fn comments(src: &str, tokens: &[Token]) -> Vec<String> {
    lines(src, tokens)
        .iter()
        .flat_map(|l| l.pieces.iter())
        .filter(|p| !matches!(p.kind, Kind::Token(_)))
        .map(|p| p.text.split_whitespace().collect::<String>())
        .collect()
}

/// Formats Cairn source. `Err` has what stops it: a file whose text can't be split into
/// tokens is left alone.
pub fn format(src: &str) -> Result<String, Vec<Diagnostic>> {
    // A file the compiler won't read isn't formatted either: saying "already formatted"
    // about it would be saying it had been looked at.
    if let Some(d) = super::parser::too_large(src) {
        return Err(vec![d]);
    }
    let (tokens, diags) = lex(src);
    if diags.iter().any(Diagnostic::is_error) {
        return Err(diags);
    }
    let out = layout(src, &tokens);
    // The promise: only white space changed. The tokens of the result, as text, are the
    // tokens of the source, and so are the comments.
    let (again, _) = lex(&out);
    let text = |src: &'_ str, t: &Token| -> String {
        src[t.span.start as usize..t.span.end as usize].to_string()
    };
    let same = tokens.len() == again.len()
        && tokens
            .iter()
            .zip(&again)
            .all(|(a, b)| text(src, a) == text(&out, b))
        && comments(src, &tokens) == comments(&out, &again);
    if same {
        return Ok(out);
    }
    // A bug in the formatter, caught: say so, and leave the file as it was.
    Err(vec![Diagnostic::error(
        "C0399",
        "internal error: formatting would have changed this file's code, so it was left as it is",
        crate::diag::Span::new(0, 0),
    )
    .with_note(
        "this is a bug in `cairn fmt`; please report it with the file",
    )])
}
