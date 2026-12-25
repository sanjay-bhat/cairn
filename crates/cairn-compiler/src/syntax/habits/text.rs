//! Habits the lexer sees (C0130): a string in backticks, `===`, and lines that start with
//! `#`. None of these characters starts anything in Cairn, so nothing valid is read here.

use super::*;

impl Lexer<'_> {
    /// `===` and `!==`, JavaScript's: `==` compares values and types here already. Read as
    /// the operator they stand for.
    pub(super) fn strict_equality(&mut self, start: usize) -> bool {
        let (written, cairn, p) = match self.rest() {
            r if r.starts_with("===") => ("===", "==", P::EqEq),
            r if r.starts_with("!==") => ("!==", "!=", P::NotEq),
            _ => return false,
        };
        self.pos += 3;
        let span = self.span(start, self.pos);
        self.diags.push(
            Diagnostic::error("C0130", format!("Cairn has no `{written}`"), span)
                .with_label(format!("`{cairn}` never converts between types"))
                .with_certain_fix(
                    format!("use `{cairn}`"),
                    vec![Edit {
                        span,
                        replacement: cairn.into(),
                    }],
                ),
        );
        self.push(TokenKind::Punct(p), start);
        true
    }

    /// `` `n is ${n}` ``, a JavaScript template: read as the string `$"n is {n}"`, with the
    /// fix that writes it. One with no closing backtick is a string never closed.
    pub(super) fn template(&mut self, start: usize) {
        self.bump();
        let mut parts: Vec<StrPart> = Vec::new();
        let mut text = String::new();
        let mut edits: Vec<Edit> = Vec::new();
        // What only a string with holes has to double.
        let mut braces: Vec<Edit> = Vec::new();
        let mut lines = false;
        let mut closed = false;
        while let Some(c) = self.peek() {
            let at = self.pos;
            match c {
                '`' => {
                    self.bump();
                    closed = true;
                    break;
                }
                '\\' if matches!(self.peek_at(1), Some('`' | '$')) => {
                    self.bump();
                    edits.push(self.edit(at, self.pos, ""));
                    text.extend(self.bump());
                }
                '\\' => {
                    if let Some(half) = self.escape(&mut text) {
                        if !text.is_empty() {
                            parts.push(StrPart::Text(std::mem::take(&mut text)));
                        }
                        parts.push(StrPart::Half(half));
                    }
                }
                '$' if self.peek_at(1) == Some('{') => {
                    self.bump();
                    edits.push(self.edit(at, self.pos, ""));
                    if !text.is_empty() {
                        parts.push(StrPart::Text(std::mem::take(&mut text)));
                    }
                    self.template_hole(&mut parts);
                }
                _ => {
                    self.bump();
                    text.push(c);
                    match c {
                        '"' => edits.push(self.edit(at, self.pos, "\\\"")),
                        '{' => braces.push(self.edit(at, self.pos, "{{")),
                        '}' => braces.push(self.edit(at, self.pos, "}}")),
                        '\n' => lines = true,
                        _ => {}
                    }
                }
            }
        }
        let interpolated = parts.iter().any(|p| matches!(p, StrPart::Expr { .. }));
        if !text.is_empty() || parts.is_empty() {
            parts.push(StrPart::Text(text));
        }
        let open = self.span(start, start + 1);
        if closed {
            let whole = self.span(start, self.pos);
            let mut d = Diagnostic::error("C0130", "Cairn has no strings in backticks", whole)
                .with_label("a string is written `\"text\"`, or `$\"n is {n}\"` with values in it");
            if lines {
                // Written on one line it would be right and unreadable, so a person decides.
                d = d.with_note("a string of several lines is `\"\"\"...\"\"\"`, or `$\"\"\"...\"\"\"` with values in it");
            } else {
                edits.push(Edit {
                    span: open,
                    replacement: if interpolated { "$\"" } else { "\"" }.into(),
                });
                edits.push(self.edit(self.pos - 1, self.pos, "\""));
                if interpolated {
                    edits.append(&mut braces);
                }
                edits.sort_by_key(|e| e.span.start);
                d = d.with_certain_fix("write it in double quotes", edits);
            }
            self.diags.push(d);
        } else {
            self.error("C0102", "this string is never closed", open);
        }
        self.push(
            TokenKind::Str {
                parts,
                interpolated,
            },
            start,
        );
    }

    /// `@"c:\temp"`, C#'s string with nothing escaped but `""`, at the `@`.
    pub(super) fn verbatim(&mut self, start: usize) {
        self.bump();
        self.bump();
        let open = self.pos;
        let mut text = String::new();
        let mut edits = vec![self.edit(start, start + 1, "")];
        let mut closed = false;
        while let Some(c) = self.peek() {
            let at = self.pos;
            self.bump();
            match c {
                '"' if self.peek() == Some('"') => {
                    self.bump();
                    edits.push(self.edit(at, self.pos, "\\\""));
                }
                '"' => {
                    closed = true;
                    break;
                }
                '\\' => edits.push(self.edit(at, self.pos, "\\\\")),
                _ => {}
            }
            text.push(c);
        }
        if !closed {
            let span = self.span(start, open);
            self.error("C0102", "this string is never closed", span);
        } else {
            let d = Diagnostic::error(
                "C0130",
                "Cairn has no `@` before a string",
                self.span(start, start + 1),
            )
            .with_label("C#'s")
            .with_note("in `\"\"\"...\"\"\"` nothing is escaped, over as many lines as it takes");
            self.diags.push(match text.contains('\n') {
                true => d,
                false => d.with_certain_fix("escape what is in it", edits),
            });
        }
        self.push(
            TokenKind::Str {
                parts: vec![StrPart::Text(text)],
                interpolated: false,
            },
            start,
        );
    }

    fn edit(&self, start: usize, end: usize, replacement: &str) -> Edit {
        Edit {
            span: self.span(start, end),
            replacement: replacement.into(),
        }
    }

    /// The `{expr}` of a template's `${expr}`: everything to its `}`. JavaScript has no
    /// format after a `:`, so one is left in (`${n > 0 ? "a" : "b"}`), and a string inside
    /// may be in backticks too.
    fn template_hole(&mut self, parts: &mut Vec<StrPart>) {
        let open = self.pos;
        self.bump();
        let start = self.pos;
        let mut depth = 0usize;
        while let Some(c) = self.peek() {
            match c {
                '{' => depth += 1,
                '}' if depth == 0 => {
                    parts.push(StrPart::Expr {
                        span: self.span(start, self.pos),
                        format: None,
                    });
                    self.bump();
                    return;
                }
                '}' => depth -= 1,
                '"' => {
                    self.skip_nested_string();
                    continue;
                }
                '`' => match self.rest()[1..].find('`') {
                    Some(i) => self.pos += i + 1,
                    None => break,
                },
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

    /// Does the file read a private name of JavaScript's, `this.#n`? Python writes `#n` for a
    /// line of code it leaves out, and never that.
    fn private_names(&mut self) -> bool {
        *self.private_names.get_or_insert_with(|| {
            self.src.match_indices(".#").any(|(i, _)| {
                self.src[i + 2..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                    && self.src[..i].ends_with(|c: char| c.is_alphanumeric() || c == ')')
            })
        })
    }

    /// A `#`: a Python or shell comment, `#include`, C#'s `#region`, Rust's `#[derive(..)]`.
    /// The rest of its line (or the brackets) is skipped, so it is one error. Comments are
    /// said once a file, with one fix for them all: a file that has one has many.
    pub(super) fn hash(&mut self, start: usize) {
        self.bump();
        if self.rest().starts_with('[') || self.rest().starts_with("![") {
            let mut depth = 0usize;
            while let Some(c) = self.peek() {
                match c {
                    '\n' if depth == 0 => break,
                    '[' => depth += 1,
                    ']' => depth = depth.saturating_sub(1),
                    _ => {}
                }
                self.bump();
                if c == ']' && depth == 0 {
                    break;
                }
            }
            let span = self.span(start, self.pos);
            self.diags.push(
                Diagnostic::error("C0130", "Cairn has no `#[...]` attributes", span)
                    .with_label("Rust's")
                    .with_note("a record or an enum compares, prints and copies with nothing to derive; Cairn's own attributes are written `[Name(...)]`")
                    .with_fix("remove it", vec![Edit { span, replacement: String::new() }]),
            );
            return;
        }
        let word_end = self
            .rest()
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(self.rest().len());
        let word = &self.rest()[..word_end];
        // `#count = 0;` and `this.#count`: JavaScript's private names, in a file that reads one.
        let named = self
            .rest()
            .starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
        if named && self.private_names() {
            let span = self.span(start, self.pos);
            if !self.private_said {
                self.private_said = true;
                self.diags.push(
                    Diagnostic::error("C0130", "a name has no `#`", span)
                        .with_label("JavaScript's private names")
                        .with_note("a field nobody else can use is `private`: `private int count = 0;`, and it is read as `this.count`"),
                );
            }
            return;
        }
        let what = match word {
            "include" => Some("a standard namespace is opened with `using Std.Http;`"),
            "define" | "undef" => Some("a constant is `let Limit = 3;`"),
            "region" | "endregion" | "pragma" | "nullable" | "if" | "ifdef" | "ifndef" | "else"
            | "elif" | "endif" => Some("there is nothing to write in its place"),
            _ => None,
        };
        while !matches!(self.peek(), None | Some('\n')) {
            self.bump();
        }
        let span = self.span(start, self.pos);
        if let Some(note) = what {
            let mut d = Diagnostic::error("C0130", format!("Cairn has no `#{word}`"), span)
                .with_label("Cairn has no preprocessor")
                .with_note(note);
            if !matches!(word, "include" | "define") {
                d = d.with_fix(
                    "remove the line",
                    vec![Edit {
                        span,
                        replacement: String::new(),
                    }],
                );
            }
            self.diags.push(d);
            return;
        }
        let edit = self.edit(start, start + 1, "//");
        if let Some(said) = self.hash_said {
            self.diags[said].fixes[0].edits.push(edit);
            return;
        }
        self.hash_said = Some(self.diags.len());
        self.diags.push(
            Diagnostic::error(
                "C0130",
                "a comment starts with `//`, not `#`",
                self.span(start, start + 1),
            )
            .with_label("Python's")
            .with_certain_fix("write `//`", vec![edit]),
        );
    }
}
