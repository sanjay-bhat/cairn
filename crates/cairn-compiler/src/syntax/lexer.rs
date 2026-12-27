//! The lexer: source text to tokens (spec chapter 1, "Lexical structure").
//!
//! Doc comments (`///`) are not tokens: they are attached to the token that follows them,
//! so the parser can pick them up for declarations, fields, parameters and enum cases.

use crate::diag::{Diagnostic, Edit, Span};

#[path = "habits/text.rs"]
mod habits;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kw {
    Async,
    Await,
    Break,
    Class,
    Continue,
    Else,
    Enum,
    Eval,
    Extend,
    Extern,
    False,
    For,
    Foreach,
    If,
    In,
    Interface,
    Is,
    Let,
    Match,
    Private,
    Public,
    Record,
    Return,
    Static,
    Test,
    This,
    True,
    Uses,
    Using,
    Var,
    When,
    Where,
    While,
    With,
    Yield,
}

impl Kw {
    pub const ALL: &'static [(&'static str, Kw)] = &[
        ("async", Kw::Async),
        ("await", Kw::Await),
        ("break", Kw::Break),
        ("class", Kw::Class),
        ("continue", Kw::Continue),
        ("else", Kw::Else),
        ("enum", Kw::Enum),
        ("eval", Kw::Eval),
        ("extend", Kw::Extend),
        ("extern", Kw::Extern),
        ("false", Kw::False),
        ("for", Kw::For),
        ("foreach", Kw::Foreach),
        ("if", Kw::If),
        ("in", Kw::In),
        ("interface", Kw::Interface),
        ("is", Kw::Is),
        ("let", Kw::Let),
        ("match", Kw::Match),
        ("private", Kw::Private),
        ("public", Kw::Public),
        ("record", Kw::Record),
        ("return", Kw::Return),
        ("static", Kw::Static),
        ("test", Kw::Test),
        ("this", Kw::This),
        ("true", Kw::True),
        ("uses", Kw::Uses),
        ("using", Kw::Using),
        ("var", Kw::Var),
        ("when", Kw::When),
        ("where", Kw::Where),
        ("while", Kw::While),
        ("with", Kw::With),
        ("yield", Kw::Yield),
    ];

    pub fn lookup(s: &str) -> Option<Kw> {
        Kw::ALL.iter().find(|(k, _)| *k == s).map(|(_, kw)| *kw)
    }

    pub fn as_str(self) -> &'static str {
        Kw::ALL
            .iter()
            .find(|(_, k)| *k == self)
            .map(|(s, _)| *s)
            .unwrap()
    }
}

/// Words reserved for later versions (spec chapter 1). Using one as a name is an error.
pub const RESERVED: &[&str] = &[
    "actor",
    "const",
    "dyn",
    "effect",
    "impl",
    "macro",
    "module",
    "new",
    "null",
    "protected",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum P {
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Semi,
    Comma,
    Dot,
    DotDot,
    DotDotEq,
    Colon,
    Question,
    QuestionDot,
    QuestionQuestion,
    FatArrow,
    Eq,
    EqEq,
    NotEq,
    Lt,
    Gt,
    Le,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Bang,
    /// `&`, `|`, `^` and `~` aren't Cairn's. They are read so that the parser can say what
    /// Cairn has instead (`habits.rs`), and every one of them is an error.
    Amp,
    Pipe,
    Caret,
    Tilde,
    AndAnd,
    OrOr,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    PlusPlus,
    MinusMinus,
}

impl P {
    /// Longest first, so the lexer can take the first match.
    const TABLE: &'static [(&'static str, P)] = &[
        ("..=", P::DotDotEq),
        ("..", P::DotDot),
        ("?.", P::QuestionDot),
        ("??", P::QuestionQuestion),
        ("=>", P::FatArrow),
        ("==", P::EqEq),
        ("!=", P::NotEq),
        ("<=", P::Le),
        (">=", P::Ge),
        ("&&", P::AndAnd),
        ("||", P::OrOr),
        ("+=", P::PlusEq),
        ("-=", P::MinusEq),
        ("*=", P::StarEq),
        ("/=", P::SlashEq),
        ("%=", P::PercentEq),
        ("++", P::PlusPlus),
        ("--", P::MinusMinus),
        ("{", P::LBrace),
        ("}", P::RBrace),
        ("(", P::LParen),
        (")", P::RParen),
        ("[", P::LBracket),
        ("]", P::RBracket),
        (";", P::Semi),
        (",", P::Comma),
        (".", P::Dot),
        (":", P::Colon),
        ("?", P::Question),
        ("=", P::Eq),
        ("<", P::Lt),
        (">", P::Gt),
        ("+", P::Plus),
        ("-", P::Minus),
        ("*", P::Star),
        ("/", P::Slash),
        ("%", P::Percent),
        ("!", P::Bang),
        ("&", P::Amp),
        ("|", P::Pipe),
        ("^", P::Caret),
        ("~", P::Tilde),
    ];

    pub fn as_str(self) -> &'static str {
        P::TABLE
            .iter()
            .find(|(_, p)| *p == self)
            .map(|(s, _)| *s)
            .unwrap()
    }
}

/// One piece of a string literal: literal text, or an interpolated expression.
#[derive(Clone, Debug, PartialEq)]
pub enum StrPart {
    Text(String),
    /// Half of a surrogate pair, written `\u{d83d}`: a UTF-16 unit no Rust string can
    /// hold (decision 0042).
    Half(u16),
    /// The expression's source range (parsed later by the parser) and its format specifier,
    /// as in `{price:F2}`.
    Expr {
        span: Span,
        format: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    Ident(String),
    Kw(Kw),
    /// Digits with `_` removed; a `0x` or `0b` prefix is kept. `suffix` is `L` or `f`.
    Int {
        text: String,
        suffix: Option<char>,
    },
    Float {
        text: String,
        suffix: Option<char>,
    },
    Str {
        parts: Vec<StrPart>,
        interpolated: bool,
    },
    Punct(P),
    Eof,
}

impl TokenKind {
    /// How the token is named in error messages.
    pub fn describe(&self) -> String {
        match self {
            TokenKind::Ident(name) => format!("`{name}`"),
            TokenKind::Kw(k) => format!("`{}`", k.as_str()),
            TokenKind::Int { text, .. } | TokenKind::Float { text, .. } => format!("`{text}`"),
            TokenKind::Str { .. } => "a string".into(),
            TokenKind::Punct(p) => format!("`{}`", p.as_str()),
            TokenKind::Eof => "the end of the file".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    /// The `///` comment lines directly above this token, joined with newlines.
    pub doc: Option<String>,
}

/// A character that changes how text is shown, or shows nothing, without being whitespace a
/// reader would see: Unicode's format characters (category Cf: direction marks and overrides,
/// zero-width spaces and joiners, tag characters), the line and paragraph separators, the
/// fillers that render as nothing, and the variation selectors but U+FE0F, the one that asks
/// for an emoji's colour picture (decision 0095, P-7; the selectors are the other known way to
/// smuggle text a person can't see, found by the review of 21 December 2026). Text holding one can read unlike how it
/// compiles ("Trojan Source"), and a model reads tag characters a person can't see.
pub fn invisible(c: char) -> bool {
    matches!(
        c as u32,
        0xad | 0x34f
            | 0x600..=0x605
            | 0x61c
            | 0x6dd
            | 0x70f
            | 0x890..=0x891
            | 0x8e2
            | 0x115f..=0x1160
            | 0x17b4..=0x17b5
            | 0x180b..=0x180f
            | 0x200b..=0x200f
            | 0x2028..=0x202e
            | 0x2060..=0x2064
            | 0x2066..=0x206f
            | 0x3164
            | 0xfe00..=0xfe0e
            | 0xfeff
            | 0xffa0
            | 0xfff9..=0xfffb
            | 0x110bd
            | 0x110cd
            | 0x13430..=0x1343f
            | 0x1bca0..=0x1bca3
            | 0x1d173..=0x1d17a
            | 0xe0001
            | 0xe0020..=0xe007f
            | 0xe0100..=0xe01ef
    )
}

/// How an invisible character is named in a message: its code, and what it does where that
/// is the reason it is dangerous.
fn invisible_name(c: char) -> String {
    let what = match c as u32 {
        0x202a..=0x202e | 0x2066..=0x2069 | 0x200e | 0x200f | 0x61c => {
            " (it changes the direction text is shown in)"
        }
        0xe0000..=0xe007f => " (a tag character, which a model reads and a person can't see)",
        0xfe00..=0xfe0e | 0xe0100..=0xe01ef => {
            " (a variation selector, which can carry text a person can't see)"
        }
        0x200b..=0x200d | 0x2060 | 0xfeff => " (it shows nothing)",
        _ => "",
    };
    format!("U+{:04X}{what}", c as u32)
}

pub fn lex(src: &str) -> (Vec<Token>, Vec<Diagnostic>) {
    lex_range(src, 0, src.len(), 0)
}

/// Lexes `src[start..end]`, with spans relative to the whole of `src` and moved up by
/// `base`, the start of the file's own range of offsets (`diag::file_base`; 0 for a
/// program of one file). The parser uses the range for expressions inside interpolated
/// strings.
pub fn lex_range(src: &str, start: usize, end: usize, base: u32) -> (Vec<Token>, Vec<Diagnostic>) {
    let mut lx = Lexer {
        src,
        pos: start,
        end,
        base,
        tokens: Vec::new(),
        diags: Vec::new(),
        doc: Vec::new(),
        places: None,
        hash_said: None,
        private_said: false,
        private_names: None,
    };
    lx.run();
    (lx.tokens, lx.diags)
}

/// For each part of the string written at `start`, what `StrPart` has for it: where each byte
/// of a text's is written, by the start and the end of the character or the escape it came
/// from, and nothing for a hole. SQL is checked as the text it is, and its errors are shown
/// where they were typed.
pub fn string_places(src: &str, start: usize, base: u32) -> Vec<Vec<(u32, u32)>> {
    let mut lx = Lexer {
        src,
        pos: start,
        end: src.len(),
        base,
        tokens: Vec::new(),
        diags: Vec::new(),
        doc: Vec::new(),
        places: Some(Vec::new()),
        hash_said: None,
        private_said: false,
        private_names: None,
    };
    let interpolated = lx.rest().starts_with('$');
    lx.pos += usize::from(interpolated);
    if !lx.rest().starts_with('"') {
        return Vec::new();
    }
    lx.string(start, interpolated);
    lx.places.unwrap_or_default()
}

struct Lexer<'a> {
    src: &'a str,
    pos: usize,
    end: usize,
    /// Added to every span: where this file's offsets start.
    base: u32,
    tokens: Vec<Token>,
    diags: Vec<Diagnostic>,
    doc: Vec<String>,
    /// What `string_places` asks for, while it does.
    places: Option<Vec<Vec<(u32, u32)>>>,
    /// The error about the file's first `#` comment, which the others join.
    hash_said: Option<usize>,
    /// Whether the file reads a private name of JavaScript's (`this.#n`), once asked for, and
    /// whether that was said.
    private_names: Option<bool>,
    private_said: bool,
}

impl<'a> Lexer<'a> {
    /// The span of `src[start..end]`, in the file's own range of offsets.
    fn span(&self, start: usize, end: usize) -> Span {
        Span {
            start: start as u32 + self.base,
            end: end as u32 + self.base,
        }
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..self.end].chars().next()
    }

    fn peek_at(&self, n: usize) -> Option<char> {
        self.src[self.pos..self.end].chars().nth(n)
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..self.end]
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn push(&mut self, kind: TokenKind, start: usize) {
        let doc = if self.doc.is_empty() {
            None
        } else {
            Some(std::mem::take(&mut self.doc).join("\n"))
        };
        self.tokens.push(Token {
            kind,
            span: self.span(start, self.pos),
            doc,
        });
    }

    fn error(&mut self, code: &'static str, msg: impl Into<String>, span: Span) {
        self.diags.push(Diagnostic::error(code, msg, span));
    }

    fn run(&mut self) {
        loop {
            self.skip_space_and_comments();
            let start = self.pos;
            let Some(c) = self.peek() else {
                self.doc.clear();
                self.push(TokenKind::Eof, start);
                return;
            };
            if c == '"' {
                self.string(start, false);
            } else if c == '$' && self.peek_at(1) == Some('"') {
                self.bump();
                self.string(start, true);
            } else if c == '\'' && self.char_literal(start) {
                // A C# character, `'a'`: said once, and read as the string it should be.
            } else if c == '`' {
                self.template(start);
            } else if c == '@' && self.peek_at(1) == Some('"') {
                self.verbatim(start);
            } else if c == '#' {
                self.hash(start);
            } else if self.strict_equality(start) {
                // JavaScript's `===`: said, and read as `==`.
            } else if c.is_ascii_digit() {
                self.number(start);
            } else if c.is_alphabetic() || c == '_' {
                while matches!(self.peek(), Some(c) if c.is_alphanumeric() || c == '_') {
                    self.bump();
                }
                let word = &self.src[start..self.pos];
                let kind = match Kw::lookup(word) {
                    Some(kw) => TokenKind::Kw(kw),
                    None => TokenKind::Ident(word.to_string()),
                };
                self.push(kind, start);
            } else if let Some((text, p)) =
                P::TABLE.iter().find(|(t, _)| self.rest().starts_with(t))
            {
                self.pos += text.len();
                self.push(TokenKind::Punct(*p), start);
            } else if invisible(c) {
                self.bump();
                self.invisible_in_code(c, start);
            } else {
                self.bump();
                let span = self.span(start, self.pos);
                self.error("C0101", format!("unexpected character `{c}`"), span);
            }
        }
    }

    fn skip_space_and_comments(&mut self) {
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => {
                    let start = self.pos;
                    self.bump();
                    if invisible(c) {
                        self.invisible_in_code(c, start);
                    }
                }
                Some('/') if self.peek_at(1) == Some('/') => {
                    let start = self.pos;
                    while !matches!(self.peek(), None | Some('\n')) {
                        self.bump();
                    }
                    self.invisible_in_comment(start, self.pos);
                    let line = &self.src[start..self.pos];
                    if line.starts_with("///") && !line.starts_with("////") {
                        let text = line[3..].strip_prefix(' ').unwrap_or(&line[3..]);
                        self.doc.push(text.trim_end().to_string());
                    }
                }
                Some('/') if self.peek_at(1) == Some('*') => {
                    let start = self.pos;
                    self.pos += 2;
                    match self.rest().find("*/") {
                        Some(i) => {
                            self.pos += i + 2;
                            self.invisible_in_comment(start, self.pos);
                        }
                        None => {
                            self.pos = self.end;
                            self.error(
                                "C0104",
                                "this block comment is never closed",
                                self.span(start, start + 2),
                            );
                        }
                    }
                }
                _ => return,
            }
        }
    }

    /// An invisible character in the code itself or a comment is an error (C0126): the text
    /// can read unlike how it compiles. Removing it is the fix.
    fn invisible_in_code(&mut self, c: char, at: usize) {
        self.invisible_at(c, at, "the code");
    }

    fn invisible_at(&mut self, c: char, at: usize, place: &str) {
        let span = self.span(at, at + c.len_utf8());
        let d = Diagnostic::error(
            "C0126",
            format!(
                "an invisible character, {}, in {place}: it can make the text read differently from how it compiles",
                invisible_name(c)
            ),
            span,
        )
        .with_certain_fix(
            "remove it",
            vec![Edit {
                span,
                replacement: String::new(),
            }],
        );
        self.diags.push(d);
    }

    /// The first invisible character in a comment, said as one in the code: a comment is where
    /// such a character hides what follows it on the line.
    fn invisible_in_comment(&mut self, start: usize, end: usize) {
        if let Some((i, c)) = self.src[start..end]
            .char_indices()
            .find(|(_, c)| invisible(*c))
        {
            self.invisible_at(c, start + i, "a comment");
        }
    }

    fn number(&mut self, start: usize) {
        let mut text = String::new();
        let mut is_float = false;
        let radix_prefix = if self.rest().starts_with("0x") || self.rest().starts_with("0X") {
            Some(16)
        } else if self.rest().starts_with("0b") || self.rest().starts_with("0B") {
            Some(2)
        } else {
            None
        };
        if let Some(radix) = radix_prefix {
            text.push_str(if radix == 16 { "0x" } else { "0b" });
            self.pos += 2;
            while let Some(c) = self.peek() {
                if c == '_' {
                    self.bump();
                } else if c.is_digit(radix) {
                    text.push(c);
                    self.bump();
                } else {
                    break;
                }
            }
            if text.len() == 2 {
                self.error(
                    "C0103",
                    "this number has no digits after its prefix",
                    self.span(start, self.pos),
                );
            }
        } else {
            self.digits(&mut text);
            if self.peek() == Some('.') && matches!(self.peek_at(1), Some(c) if c.is_ascii_digit())
            {
                is_float = true;
                text.push('.');
                self.bump();
                self.digits(&mut text);
            }
            if matches!(self.peek(), Some('e' | 'E')) {
                let sign = matches!(self.peek_at(1), Some('+' | '-'));
                let digit_at = if sign { 2 } else { 1 };
                if matches!(self.peek_at(digit_at), Some(c) if c.is_ascii_digit()) {
                    is_float = true;
                    text.push('e');
                    self.bump();
                    if sign {
                        text.push(self.bump().unwrap());
                    }
                    self.digits(&mut text);
                }
            }
        }
        let mut suffix = None;
        match self.peek() {
            Some('L') if !is_float => {
                suffix = Some('L');
                self.bump();
            }
            Some('f' | 'F') if radix_prefix.is_none() => {
                suffix = Some('f');
                is_float = true;
                self.bump();
            }
            _ => {}
        }
        if matches!(self.peek(), Some(c) if c.is_alphanumeric() || c == '_') {
            while matches!(self.peek(), Some(c) if c.is_alphanumeric() || c == '_') {
                self.bump();
            }
            self.error(
                "C0103",
                format!("`{}` isn't a valid number", &self.src[start..self.pos]),
                self.span(start, self.pos),
            );
        }
        let kind = if is_float {
            TokenKind::Float { text, suffix }
        } else {
            TokenKind::Int { text, suffix }
        };
        self.push(kind, start);
    }

    fn digits(&mut self, out: &mut String) {
        while let Some(c) = self.peek() {
            if c == '_' {
                self.bump();
            } else if c.is_ascii_digit() {
                out.push(c);
                self.bump();
            } else {
                break;
            }
        }
    }

    /// A string literal starting at the opening quote. `start` includes a leading `$`.
    fn string(&mut self, start: usize, interpolated: bool) {
        let raw = self.rest().starts_with("\"\"\"");
        self.pos += if raw { 3 } else { 1 };
        let mut parts: Vec<StrPart> = Vec::new();
        let mut text = String::new();
        let mut closed = false;
        let said = self.diags.len();
        let mut warned = false;
        // For `string_places`: where each byte of `text` is written, and where the last turn
        // of the loop began.
        let mut at = Vec::new();
        let mut from = self.pos;
        while let Some(c) = self.peek() {
            self.place(&parts, &text, &mut at, &mut from);
            if raw && self.rest().starts_with("\"\"\"") {
                self.pos += 3;
                closed = true;
                break;
            }
            if !raw && c == '"' {
                self.bump();
                closed = true;
                break;
            }
            if !raw && c == '\n' {
                break;
            }
            if !raw && c == '\\' {
                if let Some(half) = self.escape(&mut text) {
                    // `\u{d83d}\u{de00}`: two halves written next to each other are the one
                    // character they make, as in JSON.
                    if let Some(whole) = self.low_half_after(half) {
                        text.push(whole);
                        continue;
                    }
                    if !text.is_empty() {
                        parts.push(StrPart::Text(std::mem::take(&mut text)));
                    }
                    parts.push(StrPart::Half(half));
                }
                continue;
            }
            if interpolated && c == '{' {
                if self.peek_at(1) == Some('{') {
                    self.pos += 2;
                    text.push('{');
                    continue;
                }
                if !text.is_empty() {
                    parts.push(StrPart::Text(std::mem::take(&mut text)));
                }
                self.hole(&mut parts, raw);
                continue;
            }
            if interpolated && c == '}' && self.peek_at(1) == Some('}') {
                self.pos += 2;
                text.push('}');
                continue;
            }
            // An invisible character written as itself is said once a string (C0127), with its
            // escape as the fix, so it can be seen; a joiner, which emoji are made of, isn't.
            if invisible(c) && c != '\u{200d}' && !warned {
                warned = true;
                let span = self.span(self.pos, self.pos + c.len_utf8());
                let escape = format!("\\u{{{:x}}}", c as u32);
                let d = Diagnostic::warning(
                    "C0127",
                    format!(
                        "an invisible character, {}, in a string: write it as `{escape}` so it can be seen",
                        invisible_name(c)
                    ),
                    span,
                );
                let d = if raw {
                    d
                } else {
                    d.with_certain_fix(
                        format!("write it as `{escape}`"),
                        vec![Edit {
                            span,
                            replacement: escape,
                        }],
                    )
                };
                self.diags.push(d);
            }
            text.push(c);
            self.bump();
        }
        self.place(&parts, &text, &mut at, &mut from);
        if !text.is_empty() || parts.is_empty() {
            parts.push(StrPart::Text(text));
            self.place(&parts, "", &mut at, &mut from);
        }
        if !closed {
            let open = if raw { 3 } else { 1 } + usize::from(interpolated);
            let mut d = Diagnostic::error(
                "C0102",
                "this string is never closed",
                self.span(start, start + open),
            );
            // Not where a `{` was never closed: the string's own quote is inside it.
            if !raw && !self.diags[said..].iter().any(|d| d.code == "C0106") {
                // `Console.Print("Hello);` lost its quote before the `);`, most likely: the
                // string ends there, and the statement after it is whole.
                let line = &self.src[start + open..self.pos];
                let kept = line
                    .strip_suffix(';')
                    .map(|l| l.trim_end_matches(')').len());
                let tail = &line[kept.unwrap_or(line.len())..];
                if let Some(StrPart::Text(t)) = parts.last_mut() {
                    if t.ends_with(tail) {
                        t.truncate(t.len() - tail.len());
                        self.pos -= tail.len();
                    }
                }
                d = d.with_fix(
                    "close the string",
                    vec![Edit {
                        span: self.span(self.pos, self.pos),
                        replacement: "\"".into(),
                    }],
                );
            }
            self.diags.push(d);
        }
        if raw {
            dedent(&mut parts, self.places.as_mut());
        }
        self.push(
            TokenKind::Str {
                parts,
                interpolated,
            },
            start,
        );
    }

    /// For `string_places`, once a turn of `string`'s loop: the bytes the last one added to
    /// `text` are from where it was, and a text that has since become a part takes its own.
    fn place(&mut self, parts: &[StrPart], text: &str, at: &mut Vec<(u32, u32)>, from: &mut usize) {
        let (start, end) = (*from as u32 + self.base, self.pos as u32 + self.base);
        *from = self.pos;
        let Some(places) = &mut self.places else {
            return;
        };
        while let Some(part) = parts.get(places.len()) {
            places.push(match part {
                StrPart::Text(_) => std::mem::take(at),
                _ => Vec::new(),
            });
        }
        at.resize(text.len(), (start, end));
    }

    /// `'a'`, a C# character, or `'hello'`, a JavaScript or Python string: Cairn writes
    /// both in double quotes, and a character is a string of one (decision 0042). Says so
    /// with the fix, and reads it as that string. A `'` with no closing one on its line is
    /// left to the error for an unexpected character.
    fn char_literal(&mut self, start: usize) -> bool {
        self.bump();
        let mut text = String::new();
        let mut parts = Vec::new();
        let mut fixed = String::new();
        loop {
            match self.peek() {
                Some('\'') => break,
                None | Some('\n') => {
                    self.pos = start;
                    return false;
                }
                Some('\\') => {
                    let at = self.pos;
                    if let Some(half) = self.escape(&mut text) {
                        if !text.is_empty() {
                            parts.push(StrPart::Text(std::mem::take(&mut text)));
                        }
                        parts.push(StrPart::Half(half));
                    }
                    // `\'` needs no escape between double quotes.
                    match &self.src[at..self.pos] {
                        "\\'" => fixed.push('\''),
                        written => fixed.push_str(written),
                    }
                }
                Some(c) => {
                    if c == '"' {
                        fixed.push('\\');
                    }
                    fixed.push(c);
                    text.push(c);
                    self.bump();
                }
            }
        }
        self.bump();
        if !text.is_empty() || parts.is_empty() {
            parts.push(StrPart::Text(text));
        }
        let one = match parts.as_slice() {
            [StrPart::Half(_)] => true,
            [StrPart::Text(t)] => t.encode_utf16().count() == 1,
            _ => false,
        };
        let span = self.span(start, self.pos);
        let (message, label) = if one {
            (
                "Cairn has no character literals",
                "a character is a string of one",
            )
        } else {
            (
                "Cairn's strings are written in double quotes",
                "single quotes",
            )
        };
        self.diags.push(
            Diagnostic::error("C0122", message, span)
                .with_label(label)
                .with_certain_fix(
                    format!("write it as a string: `\"{fixed}\"`"),
                    vec![Edit {
                        span,
                        replacement: format!("\"{fixed}\""),
                    }],
                ),
        );
        self.push(
            TokenKind::Str {
                parts,
                interpolated: false,
            },
            start,
        );
        true
    }

    /// `\:name:` with a name gemoji doesn't have, or with no closing `:`: C0123, with the
    /// nearest names as fixes.
    fn unknown_emoji(&mut self, name: &str, closed: bool, start: usize) {
        let span = self.span(start, self.pos);
        if !closed {
            self.error(
                "C0123",
                "an emoji's name ends with `:`, as in `\\:frog:`",
                span,
            );
            return;
        }
        let mut near: Vec<(usize, &str)> = crate::syntax::emoji::EMOJI
            .iter()
            .map(|(n, _)| (edit_distance(name, n), *n))
            .filter(|(d, n)| *d <= 2 + name.len() / 4 || n.contains(name))
            .collect();
        near.sort();
        let mut d = Diagnostic::error("C0123", format!("`{name}` isn't an emoji's name"), span)
            .with_label("not in GitHub's list of emoji names");
        for (_, n) in near.iter().take(3) {
            d = d.with_fix(
                format!("use `\\:{n}:`"),
                vec![Edit {
                    span,
                    replacement: format!("\\:{n}:"),
                }],
            );
        }
        if near.is_empty() {
            d = d.with_note("the names are GitHub's, as in `\\:tada:`, `\\:rocket:` and `\\:+1:`");
        }
        self.diags.push(d);
    }

    /// After the first half of a pair, `high`: if the next escape is its second half, reads
    /// it and returns the character the two make. Otherwise reads nothing.
    fn low_half_after(&mut self, high: u16) -> Option<char> {
        if !(0xd800..=0xdbff).contains(&high) || !self.rest().starts_with("\\u{") {
            return None;
        }
        let (save, said) = (self.pos, self.diags.len());
        let mut scratch = String::new();
        match self.escape(&mut scratch) {
            Some(low @ 0xdc00..=0xdfff) => {
                let code = 0x10000 + ((u32::from(high) - 0xd800) << 10) + (u32::from(low) - 0xdc00);
                char::from_u32(code)
            }
            _ => {
                self.pos = save;
                self.diags.truncate(said);
                None
            }
        }
    }

    /// Reads one escape into `out`, or returns the half of a surrogate pair it names.
    fn escape(&mut self, out: &mut String) -> Option<u16> {
        let start = self.pos;
        self.bump(); // backslash
        let c = self.bump()?;
        match c {
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            '0' => out.push('\0'),
            '\\' => out.push('\\'),
            '"' => out.push('"'),
            '\'' => out.push('\''),
            '{' => out.push('{'),
            '}' => out.push('}'),
            // `\:frog:`: an emoji by its GitHub name (decision 0053).
            ':' => {
                let name_start = self.pos;
                while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || "_+-".contains(c))
                {
                    self.bump();
                }
                let name = &self.src[name_start..self.pos];
                let closed = self.peek() == Some(':');
                if closed {
                    self.bump();
                }
                match crate::syntax::emoji::lookup(name) {
                    Some(emoji) if closed => out.push_str(emoji),
                    _ => self.unknown_emoji(name, closed, start),
                }
            }
            'u' if self.peek() == Some('{') => {
                self.bump();
                let hex_start = self.pos;
                while matches!(self.peek(), Some(c) if c.is_ascii_hexdigit()) {
                    self.bump();
                }
                let hex = &self.src[hex_start..self.pos];
                let ok = self.peek() == Some('}');
                if ok {
                    self.bump();
                }
                let code = u32::from_str_radix(hex, 16)
                    .ok()
                    .filter(|_| ok && hex.len() <= 6);
                // Half a surrogate pair is a value a string can hold (decision 0042).
                if let Some(half @ 0xd800..=0xdfff) = code {
                    return Some(half as u16);
                }
                match code.and_then(char::from_u32) {
                    Some(ch) => out.push(ch),
                    None => self.error(
                        "C0105",
                        "a `\\u{...}` escape needs 1 to 6 hex digits, up to `10ffff`",
                        self.span(start, self.pos),
                    ),
                }
            }
            other => {
                out.push(other);
                self.error(
                    "C0105",
                    format!("`\\{other}` isn't a known escape"),
                    self.span(start, self.pos),
                );
            }
        }
        None
    }

    /// An interpolation hole `{expr}` or `{expr:format}`; the opening brace is next.
    fn hole(&mut self, parts: &mut Vec<StrPart>, raw: bool) {
        let open = self.pos;
        self.bump();
        let expr_start = self.pos;
        let mut depth = 0usize;
        let mut expr_end = None;
        let mut format = None;
        // Whether it goes on past its line, which has been said.
        let mut long = raw;
        while let Some(c) = self.peek() {
            if c == '\n' && !long {
                // One mistake, said once: read to its `}`, so that what is on its other lines
                // isn't taken for code that was meant to stand by itself.
                if expr_end.is_some() || !self.closes_below(depth) {
                    break;
                }
                long = true;
                self.diags.push(
                    Diagnostic::error(
                        "C0106",
                        "this interpolation's `{ }` goes on past its line",
                        self.span(open, open + 1),
                    )
                    .with_label("its `}` is on a later line")
                    .with_note(
                        "work the value out before the string, `let text = ...;`, and write `{text}` here",
                    ),
                );
            }
            match c {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' => depth = depth.saturating_sub(1),
                '}' if depth > 0 => depth -= 1,
                '}' => {
                    expr_end.get_or_insert(self.pos);
                    self.bump();
                    let end = expr_end.unwrap();
                    parts.push(StrPart::Expr {
                        span: self.span(expr_start, end),
                        format: format.take(),
                    });
                    return;
                }
                ':' if depth == 0 && expr_end.is_none() => {
                    expr_end = Some(self.pos);
                    self.bump();
                    let fmt_start = self.pos;
                    while !matches!(self.peek(), None | Some('}') | Some('\n')) {
                        self.bump();
                    }
                    format = Some(self.src[fmt_start..self.pos].trim().to_string());
                    continue;
                }
                '"' if expr_end.is_none() => {
                    self.skip_nested_string();
                    continue;
                }
                // A hole ends at its `}` whatever comes before it, so a comment inside one
                // reads, to an editor or a person, as if it ran on past the `}` and hid the
                // code after it (decision 0095; the review of 21 December 2026 hid
                // `using Std.Http` behind `$"{1 // }"`). Refused.
                '/' if expr_end.is_none() && matches!(self.peek_at(1), Some('/' | '*')) => {
                    let at = self.pos;
                    self.diags.push(Diagnostic::error(
                        "C0128",
                        "a comment inside an interpolation's `{ }`: the hole ends at its `}`, so the comment reads as hiding what comes after it",
                        self.span(at, at + 2),
                    ).with_label("take the comment out of the string"));
                    self.pos += 2;
                    continue;
                }
                _ => {}
            }
            self.bump();
        }
        self.error(
            "C0106",
            "this interpolation `{` is never closed",
            self.span(open, open + 1),
        );
    }

    /// Whether the hole that is open here, at the end of a line and `depth` brackets in, is
    /// closed on one of the next lines, with its string closed after it: a value written over
    /// several lines, and not a `}` that was forgotten. Reads ahead, and moves nothing.
    fn closes_below(&mut self, mut depth: usize) -> bool {
        const LINES: usize = 60;
        let from = self.pos;
        let mut lines = 0;
        let mut found = false;
        while let Some(c) = self.peek() {
            match c {
                '\n' if lines == LINES => break,
                '\n' => lines += 1,
                '(' | '[' | '{' => depth += 1,
                ')' | ']' => depth = depth.saturating_sub(1),
                '}' if depth > 0 => depth -= 1,
                '}' => {
                    let rest = self.rest().lines().next().unwrap_or("");
                    found = rest.contains('"');
                    break;
                }
                '"' => {
                    self.skip_nested_string();
                    if !self.src[..self.pos].ends_with('"') {
                        break;
                    }
                    continue;
                }
                _ => {}
            }
            self.bump();
        }
        self.pos = from;
        found
    }

    /// Skips a string literal inside an interpolation hole.
    fn skip_nested_string(&mut self) {
        if self.rest().starts_with("\"\"\"") {
            self.pos += 3;
            match self.rest().find("\"\"\"") {
                Some(i) => self.pos += i + 3,
                None => self.pos = self.end,
            }
            return;
        }
        self.bump();
        while let Some(c) = self.peek() {
            match c {
                '\\' => {
                    self.bump();
                    self.bump();
                }
                '"' => {
                    self.bump();
                    return;
                }
                '\n' => return,
                _ => {
                    self.bump();
                }
            }
        }
    }
}

/// Raw string indentation, as in C#: when the content starts on the line after `"""`,
/// the closing `"""` line's indentation is removed from every line, along with the first
/// and last line breaks. `places` loses what the text does.
fn dedent(parts: &mut [StrPart], mut places: Option<&mut Vec<Vec<(u32, u32)>>>) {
    let Some(StrPart::Text(first)) = parts.first() else {
        return;
    };
    let first_line_blank = first
        .find('\n')
        .is_some_and(|i| first[..i].trim().is_empty());
    if !first_line_blank {
        return;
    }
    let indent = match parts.last() {
        Some(StrPart::Text(last)) => match last.rfind('\n') {
            Some(i) if last[i + 1..].trim().is_empty() => last[i + 1..].to_string(),
            _ => return,
        },
        _ => return,
    };
    let n = parts.len();
    for (idx, part) in parts.iter_mut().enumerate() {
        let StrPart::Text(t) = part else { continue };
        let mut unused = Vec::new();
        let at = places.as_mut().map_or(&mut unused, |p| &mut p[idx]);
        let placed = at.len() == t.len();
        if idx == 0 {
            let i = t.find('\n').unwrap();
            t.replace_range(..=i, "");
            let mut gone = i + 1;
            if let Some(rest) = t.strip_prefix(indent.as_str()) {
                *t = rest.to_string();
                gone += indent.len();
            }
            if placed {
                at.drain(..gone);
            }
        }
        if idx == n - 1 {
            let i = t.rfind('\n').unwrap_or(0);
            t.truncate(i);
            at.truncate(i);
        }
        let line = format!("\n{indent}");
        if placed {
            for (i, _) in t.rmatch_indices(&line).collect::<Vec<_>>() {
                at.drain(i + 1..i + line.len());
            }
        }
        *t = t.replace(&line, "\n");
    }
}

/// The fewest single-byte edits that turn `a` into `b`: how near an unknown emoji name is.
fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, y) in b.iter().enumerate() {
            cur.push(
                (prev[j + 1] + 1)
                    .min(cur[j] + 1)
                    .min(prev[j] + usize::from(x != y)),
            );
        }
        prev = cur;
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<TokenKind> {
        let (toks, diags) = lex(src);
        assert!(diags.is_empty(), "{diags:?}");
        toks.into_iter().map(|t| t.kind).collect()
    }

    // Every text's bytes are found where they are typed, whatever was escaped or taken away.
    #[test]
    fn a_strings_bytes_know_where_they_are_written() {
        let written = [
            r#""plain""#,
            r#"$"a {x} b""#,
            r#"$"{x}{y}""#,
            "\"\"",
            r#"$"tab\t{x:N2}\"q\" {{b}} \u{e9} \u{d83d}\u{de00} é end""#,
            r#""\u{d83d} half""#,
            "\"\"\"one \\n line\"\"\"",
            "$\"\"\"\n    select a,\n      b é\n    where x = {x}\n    and {y}\n    \"\"\"",
            "\"\"\"\n  a\n\n  b\n  \"\"\"",
        ];
        for one in written {
            let src = format!("let é = {one};");
            let start = src.find(one).unwrap();
            let (tokens, _) = lex(&src);
            let parts = tokens
                .iter()
                .find_map(|t| match &t.kind {
                    TokenKind::Str { parts, .. } => Some(parts),
                    _ => None,
                })
                .unwrap();
            let places = string_places(&src, start, 0);
            assert_eq!(places.len(), parts.len(), "{one}");
            for (part, at) in parts.iter().zip(&places) {
                let StrPart::Text(t) = part else { continue };
                assert_eq!(t.len(), at.len(), "{one}");
                for (i, c) in t.char_indices() {
                    let typed = &src[at[i].0 as usize..at[i].1 as usize];
                    let same = typed == c.to_string()
                        || typed.starts_with('\\')
                        || (typed == "{{" && c == '{')
                        || (typed == "}}" && c == '}');
                    assert!(same, "{one}: {c:?} from {typed:?}");
                }
            }
        }
    }

    #[test]
    fn idents_keywords_punct() {
        assert_eq!(
            kinds("let x = a?.b ?? c..=d;"),
            vec![
                TokenKind::Kw(Kw::Let),
                TokenKind::Ident("x".into()),
                TokenKind::Punct(P::Eq),
                TokenKind::Ident("a".into()),
                TokenKind::Punct(P::QuestionDot),
                TokenKind::Ident("b".into()),
                TokenKind::Punct(P::QuestionQuestion),
                TokenKind::Ident("c".into()),
                TokenKind::Punct(P::DotDotEq),
                TokenKind::Ident("d".into()),
                TokenKind::Punct(P::Semi),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn numbers() {
        let k = kinds("42 1_000 0xff 0b1010 42L 3.14 1e-9 2.5f 0..n");
        assert_eq!(
            k[0],
            TokenKind::Int {
                text: "42".into(),
                suffix: None
            }
        );
        assert_eq!(
            k[1],
            TokenKind::Int {
                text: "1000".into(),
                suffix: None
            }
        );
        assert_eq!(
            k[2],
            TokenKind::Int {
                text: "0xff".into(),
                suffix: None
            }
        );
        assert_eq!(
            k[3],
            TokenKind::Int {
                text: "0b1010".into(),
                suffix: None
            }
        );
        assert_eq!(
            k[4],
            TokenKind::Int {
                text: "42".into(),
                suffix: Some('L')
            }
        );
        assert_eq!(
            k[5],
            TokenKind::Float {
                text: "3.14".into(),
                suffix: None
            }
        );
        assert_eq!(
            k[6],
            TokenKind::Float {
                text: "1e-9".into(),
                suffix: None
            }
        );
        assert_eq!(
            k[7],
            TokenKind::Float {
                text: "2.5".into(),
                suffix: Some('f')
            }
        );
        // a range: 0 .. n, not the float `0.`
        assert_eq!(
            k[8],
            TokenKind::Int {
                text: "0".into(),
                suffix: None
            }
        );
        assert_eq!(k[9], TokenKind::Punct(P::DotDot));
    }

    #[test]
    fn interpolation_and_format() {
        let src = r#"$"Hi {user.Name}, {price:F2} {{ok}}""#;
        let (toks, diags) = lex(src);
        assert!(diags.is_empty(), "{diags:?}");
        let TokenKind::Str {
            parts,
            interpolated,
        } = &toks[0].kind
        else {
            panic!()
        };
        assert!(interpolated);
        assert_eq!(parts[0], StrPart::Text("Hi ".into()));
        let StrPart::Expr { span, format } = &parts[1] else {
            panic!()
        };
        assert_eq!(&src[span.start as usize..span.end as usize], "user.Name");
        assert_eq!(*format, None);
        let StrPart::Expr { format, .. } = &parts[3] else {
            panic!()
        };
        assert_eq!(format.as_deref(), Some("F2"));
        assert_eq!(parts[4], StrPart::Text(" {ok}".into()));
    }

    #[test]
    fn nested_strings_in_holes() {
        let src = r#"$"{d.Get("a") ?? "none"}""#;
        let (toks, diags) = lex(src);
        assert!(diags.is_empty(), "{diags:?}");
        let TokenKind::Str { parts, .. } = &toks[0].kind else {
            panic!()
        };
        let StrPart::Expr { span, .. } = &parts[0] else {
            panic!()
        };
        assert_eq!(
            &src[span.start as usize..span.end as usize],
            r#"d.Get("a") ?? "none""#
        );
    }

    #[test]
    fn raw_strings_dedent() {
        let src = "let s = \"\"\"\n        line one\n          two\n        \"\"\";";
        let k = kinds(src);
        assert_eq!(
            k[3],
            TokenKind::Str {
                parts: vec![StrPart::Text("line one\n  two".into())],
                interpolated: false
            }
        );
        let k = kinds(r#""""{"a": 1}""""#);
        assert_eq!(
            k[0],
            TokenKind::Str {
                parts: vec![StrPart::Text(r#"{"a": 1}"#.into())],
                interpolated: false
            }
        );
    }

    #[test]
    fn doc_comments_attach_to_next_token() {
        let (toks, _) = lex("/// One.\n/// Two.\n// not doc\nrecord R();");
        assert_eq!(toks[0].doc.as_deref(), Some("One.\nTwo."));
        assert_eq!(toks[1].doc, None);
    }

    #[test]
    fn errors() {
        let (_, d) = lex("\"open");
        assert_eq!(d[0].code, "C0102");
        assert_eq!(d[0].fixes.len(), 1);
        let (_, d) = lex("a @ b");
        assert_eq!(d[0].code, "C0101");
        let (_, d) = lex("12abc");
        assert_eq!(d[0].code, "C0103");
    }
}
