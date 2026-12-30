//! SQL text to tokens. SQLite's own rules (its `tokenize.c`), but for what it would accept
//! and nobody would mean: a character here is read as SQLite reads it, or is an error.

use super::ast::Span;
use super::{At, Fault, SqlError};

/// Stands for a `{...}` in the text the lexer is given. A query can't hold one of its own.
pub const HOLE: u8 = 0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum T {
    Word,
    /// `"name"`.
    Quoted,
    /// `'text'`.
    Str,
    Integer(i64),
    Real(f64),
    Hole,
    Symbol,
    End,
}

#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub kind: T,
    pub start: u32,
    pub end: u32,
    /// Whether a space, a line's end or a comment comes before it.
    pub gap: bool,
}

pub struct Lexed<'a> {
    pub text: &'a str,
    /// Ends with one `T::End`.
    pub tokens: Vec<Token>,
    /// What each `-- destroys: ...` comment names, in small letters.
    pub destroys: Vec<String>,
    /// Each `-- owned: ...` comment, whose rows a table's are (`owner.rs`).
    pub owned: Vec<OwnerNote<'a>>,
}

/// `-- owned: orders.customer by Customer`, or something so like it that who wrote it may
/// believe it does the same: `-- owner: ...`, `-- owned ...` or `/* owned: ... */`.
pub struct OwnerNote<'a> {
    pub at: At,
    pub said: &'a str,
    pub right: bool,
    /// Whether it is a comment by itself, from `--` to the line's end.
    pub alone: bool,
}

impl Lexed<'_> {
    pub fn slice(&self, i: usize) -> &str {
        self.tokens
            .get(i)
            .and_then(|t| self.text.get(t.start as usize..t.end as usize))
            .unwrap_or("")
    }

    /// The offsets in the text of some tokens.
    pub fn at(&self, span: Span) -> At {
        let last = self.tokens.len().saturating_sub(1);
        let start = self.tokens[(span.from as usize).min(last)].start as usize;
        let end = match span.to.checked_sub(1) {
            Some(i) if span.to > span.from => self.tokens[(i as usize).min(last)].end as usize,
            _ => start,
        };
        At::new(start, end.max(start))
    }

    /// An empty place just after some tokens.
    pub fn after(&self, span: Span) -> At {
        let end = self.at(span).range.end;
        At::new(end, end)
    }

    pub fn error(&self, span: Span, message: impl Into<String>) -> Fault {
        SqlError::new(self.at(span), message)
    }

    /// The SQL of some tokens with one space where there was any: no comments, no line
    /// ends, and a `{...}` as what `hole` writes for its number in the whole text.
    ///
    /// Each of `limits` is written so that SQLite stops at one below zero, which it would take
    /// for every row (decision 0141): text is no limit, and it says so before it reads a row.
    pub fn write(&self, span: Span, limits: &[Span], hole: &dyn Fn(usize) -> String) -> String {
        let mut out = String::new();
        let mut holes = 0;
        let mut past = 0;
        for (i, t) in self.tokens.iter().enumerate().take(span.to as usize) {
            let wanted = i >= span.from as usize && i >= past;
            let limit = limits
                .iter()
                .find(|l| wanted && l.from as usize == i && **l != span);
            if let Some(l) = limit {
                let n = self.write(*l, limits, hole);
                out.push_str(&format!(" case when ({n}) < 0 then 'x' else ({n}) end"));
                past = l.to as usize;
                holes += (t.kind == T::Hole) as usize;
                continue;
            }
            if wanted && (t.gap || (i == past && i > 0)) && !out.is_empty() {
                out.push(' ');
            }
            if t.kind == T::Hole {
                if wanted {
                    out.push_str(&hole(holes));
                }
                holes += 1;
            } else if wanted {
                out.push_str(self.slice(i));
            }
        }
        out
    }
}

fn word_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Reads all of `text`. The first thing that isn't SQL ends it.
pub fn lex(text: &str) -> Result<Lexed<'_>, Fault> {
    let bytes = text.as_bytes();
    let peek = |i: usize| bytes.get(i).copied();
    let mut tokens = Vec::new();
    let mut destroys = Vec::new();
    let mut owned = Vec::new();
    let mut i = 0;
    let mut gap = false;
    while let Some(b) = peek(i) {
        let start = i;
        let kind = match b {
            // Not `\v`: SQLite calls it a space in some places and not in others.
            b' ' | b'\t' | b'\n' | b'\r' | 0x0c => {
                i += 1;
                gap = true;
                continue;
            }
            b'-' if peek(i + 1) == Some(b'-') => {
                while peek(i).is_some_and(|b| b != b'\n' && b != HOLE) {
                    i += 1;
                }
                no_hole(bytes, i, "a comment")?;
                note(&text[start + 2..i], &mut destroys);
                owned.extend(owner_note(&text[start + 2..i], At::new(start, i), true));
                gap = true;
                continue;
            }
            b'/' if peek(i + 1) == Some(b'*') => {
                i += 2;
                while peek(i).is_some_and(|b| b != HOLE) && !bytes[i..].starts_with(b"*/") {
                    i += 1;
                }
                no_hole(bytes, i, "a comment")?;
                for line in text[start + 2..i].lines() {
                    let line = line.trim_start().trim_start_matches('*');
                    owned.extend(owner_note(line, At::new(start, i), false));
                }
                if i >= bytes.len() {
                    return Err(SqlError::new(
                        At::new(start, start + 2),
                        "this comment has no end",
                    )
                    .help("End it with `*/`."));
                }
                i += 2;
                gap = true;
                continue;
            }
            HOLE => {
                i += 1;
                // So that `limit{n}` is written `limit ?1`, and what follows stands apart.
                push(&mut tokens, T::Hole, start, i, true);
                gap = true;
                continue;
            }
            b'\'' | b'"' => {
                i += 1;
                loop {
                    match peek(i) {
                        Some(q) if q == b && peek(i + 1) == Some(b) => i += 2,
                        Some(q) if q == b => break,
                        Some(HOLE) => {
                            return Err(in_text(i));
                        }
                        Some(_) => i += 1,
                        None => {
                            return Err(SqlError::new(
                                At::new(start, start + 1),
                                "this quote is never closed",
                            )
                            .help("A quote inside text is written twice: `'it''s'`."));
                        }
                    }
                }
                i += 1;
                if b == b'"' {
                    T::Quoted
                } else {
                    T::Str
                }
            }
            b'0'..=b'9' | b'.' if b != b'.' || peek(i + 1).is_some_and(|b| b.is_ascii_digit()) => {
                let (kind, end) = number(text, i)?;
                i = end;
                kind
            }
            _ if word_start(b) => {
                while peek(i).is_some_and(word_byte) {
                    i += 1;
                }
                if peek(i) == Some(b'\'') && i == start + 1 && b.eq_ignore_ascii_case(&b'x') {
                    return Err(SqlError::new(
                        At::new(start, i + 1),
                        "bytes (`x'...'`) come in a later version of Cairn's database library",
                    ));
                }
                T::Word
            }
            _ => {
                i += symbol(text, i)?;
                T::Symbol
            }
        };
        push(&mut tokens, kind, start, i, gap);
        gap = false;
    }
    push(&mut tokens, T::End, bytes.len(), bytes.len(), gap);
    Ok(Lexed {
        text,
        tokens,
        destroys,
        owned,
    })
}

fn push(tokens: &mut Vec<Token>, kind: T, start: usize, end: usize, gap: bool) {
    tokens.push(Token {
        kind,
        start: start as u32,
        end: end as u32,
        gap,
    });
}

fn in_text(i: usize) -> Fault {
    SqlError::new(
        At::new(i, i + 1),
        "a `{...}` can't stand inside quoted text",
    )
    .label("SQL would read it as the text itself")
    .help("Take it out of the quotes. To join text to a value: `'Hello ' || {name}`.")
}

fn no_hole(bytes: &[u8], i: usize, what: &str) -> Result<(), Fault> {
    match bytes.get(i) {
        Some(&HOLE) => Err(SqlError::new(
            At::new(i, i + 1),
            format!("a `{{...}}` can't stand inside {what}"),
        )),
        _ => Ok(()),
    }
}

/// Keeps the names in `-- destroys: orders.status, old_orders`.
fn note(comment: &str, destroys: &mut Vec<String>) {
    let comment = comment.trim();
    let head = comment.get(..9).unwrap_or("");
    if head.eq_ignore_ascii_case("destroys:") {
        let names = comment[9..].split(',');
        destroys.extend(names.map(|n| n.trim().to_ascii_lowercase()));
    }
}

fn number(text: &str, start: usize) -> Result<(T, usize), Fault> {
    let bytes = text.as_bytes();
    let digits = |mut i: usize| {
        while bytes.get(i).is_some_and(|b| b.is_ascii_digit()) {
            i += 1;
        }
        i
    };
    let mut i = digits(start);
    let mut real = false;
    if bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_some_and(|b| b.is_ascii_digit()) {
        real = true;
        i = digits(i + 1);
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(i + 1), Some(b'+' | b'-')));
        let end = digits(i + 1 + sign);
        if end > i + 1 + sign {
            real = true;
            i = end;
        }
    }
    // `0x1F`, `1_000`, `1.` and `1abc`: SQLite reads some of these, and not every version
    // the same ones.
    if bytes.get(i).is_some_and(|b| word_byte(*b) || *b == b'.') {
        let mut end = i;
        while bytes.get(end).is_some_and(|b| word_byte(*b) || *b == b'.') {
            end += 1;
        }
        return Err(
            SqlError::new(At::new(start, end), "this isn't a number Cairn's SQL has")
                .help("Write it with digits only, such as `1000` or `2.5`."),
        );
    }
    let written = &text[start..i];
    let kind = if real {
        match written.parse::<f64>() {
            Ok(n) if n.is_finite() => Some(T::Real(n)),
            _ => None,
        }
    } else {
        written.parse::<i64>().ok().map(T::Integer)
    };
    match kind {
        Some(kind) => Ok((kind, i)),
        None => Err(SqlError::new(
            At::new(start, i),
            "this number is too large to store",
        )),
    }
}

/// How long the symbol at `i` is.
fn symbol(text: &str, i: usize) -> Result<usize, Fault> {
    let rest = &text[i..];
    let two = rest.get(..2).unwrap_or("");
    if two == "->" {
        return Err(SqlError::new(
            At::new(i, i + 2),
            "`->` and `->>` aren't in Cairn's SQL yet",
        )
        .help("Select the whole text, and read the JSON in the program."));
    }
    if ["||", "<=", ">=", "<>", "!=", "==", "<<", ">>"].contains(&two) {
        return Ok(2);
    }
    let Some(c) = rest.chars().next() else {
        return Ok(0);
    };
    if "(),.;*/%+-<>=&|~".contains(c) {
        return Ok(1);
    }
    let error = SqlError::new(
        At::new(i, i + c.len_utf8()),
        format!("`{}` has no place in Cairn's SQL", c.escape_debug()),
    );
    Err(match c {
        '?' | ':' | '@' | '$' => error.help("Write a value as `{value}`, right in the query."),
        '`' | '[' | ']' => error.help("A name that needs quotes takes double ones: `\"order\"`."),
        _ => error,
    })
}

/// What a comment says of whose a table's rows are, `alone` being one that `--` begins.
fn owner_note(comment: &str, at: At, alone: bool) -> Option<OwnerNote<'_>> {
    let whole = comment.trim();
    let comment = whole.trim_start_matches(['-', '*', ' ', '\t']);
    let end = comment.find(|c: char| !c.is_ascii_alphabetic())?;
    let (word, rest) = comment.split_at(end);
    let small = word.to_ascii_lowercase();
    // `owned`, `owner`, `owns`, and slips of the hand like `ownd`.
    let near = small.starts_with("ow") && small.len() <= 7;
    if !near && !["onwed", "onwer"].contains(&small.as_str()) {
        return None;
    }
    let rest = rest.trim_start();
    // `owned by: orders.customer by Customer`.
    let by = rest.get(..2).filter(|w| w.eq_ignore_ascii_case("by"));
    let by = by.and_then(|_| rest[2..].trim_start().strip_prefix(':'));
    let odd = by.is_some() || comment.len() != whole.len();
    let rest = by.unwrap_or(rest).trim_start();
    let said = rest.strip_prefix(':');
    Some(OwnerNote {
        at,
        said: said.unwrap_or(rest).trim(),
        right: alone && !odd && said.is_some() && small == "owned",
        alone,
    })
}
