//! Diagnostics: source spans, errors with labels and machine-applicable fixes,
//! rendered as text for people or as JSON for tools and coding agents (spec chapter 3).

use std::fmt::Write as _;

/// A byte range in a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

/// The offsets one file of a project may use (decision 0039). Each file has its own range,
/// so a span says which file it is in and no two files' spans are ever equal: the checker's
/// types, keyed by span, can then be put together for a whole program. A source file is at
/// most 2 MB (`syntax::MAX_SOURCE_BYTES`), so a range of 4 MB always holds one.
pub const FILE_RANGE: u32 = 1 << 22;

/// The most files one project can have: as many ranges as fit in a span's 32 bits.
pub const MAX_PROJECT_FILES: usize = 1 << 10;

/// The most files a project may have: the file numbers after them belong to the standard
/// library's namespaces written in Cairn (`check::std_ns`) and to "no file".
pub const MAX_USER_FILES: usize = MAX_PROJECT_FILES - 32;

/// Where the offsets of a project's file number `file` start. A program of one file is
/// file 0, whose offsets are those of its text.
pub fn file_base(file: usize) -> u32 {
    file as u32 * FILE_RANGE
}

impl Span {
    /// Which file of its project the span is in.
    pub fn file(self) -> usize {
        (self.start / FILE_RANGE) as usize
    }

    /// The span as its own file's text counts it, from 0.
    pub fn local(self) -> Span {
        let base = file_base(self.file());
        Span {
            start: self.start - base,
            end: self.end.saturating_sub(base),
        }
    }

    pub fn new(start: usize, end: usize) -> Span {
        Span {
            start: start as u32,
            end: end as u32,
        }
    }

    /// An empty span at a position, used for "insert here" fixes.
    pub fn at(pos: u32) -> Span {
        Span {
            start: pos,
            end: pos,
        }
    }

    /// The smallest span covering both.
    pub fn to(self, other: Span) -> Span {
        Span {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }

    pub fn len(self) -> u32 {
        self.end - self.start
    }

    pub fn is_empty(self) -> bool {
        self.start == self.end
    }
}

/// A source file with a line index for turning byte offsets into line and column.
#[derive(Clone, Debug)]
pub struct SourceFile {
    pub name: String,
    pub text: String,
    line_starts: Vec<u32>,
    /// How many characters come before each `COUNTED` bytes of the text, so that the column
    /// of a place on a line of a megabyte isn't counted from the start of the line.
    chars_before: Vec<u32>,
}

const COUNTED: usize = 1024;

/// How many characters start in `bytes`: every byte but those that go on with one.
fn chars_in(bytes: &[u8]) -> usize {
    bytes.iter().filter(|&&b| b & 0xc0 != 0x80).count()
}

impl SourceFile {
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> SourceFile {
        let text = text.into();
        let mut line_starts = vec![0];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i as u32 + 1);
            }
        }
        let mut chars_before = Vec::with_capacity(text.len() / COUNTED + 1);
        let mut chars = 0;
        for piece in text.as_bytes().chunks(COUNTED) {
            chars_before.push(chars);
            chars += chars_in(piece) as u32;
        }
        SourceFile {
            name: name.into(),
            text,
            line_starts,
            chars_before,
        }
    }

    /// How many characters come before the byte `at`.
    fn chars_to(&self, at: usize) -> usize {
        let block = (at / COUNTED).min(self.chars_before.len().saturating_sub(1));
        let before = self.chars_before.get(block).copied().unwrap_or(0) as usize;
        before + chars_in(&self.text.as_bytes()[block * COUNTED..at])
    }

    /// 1-based line and column (in characters) of a byte offset.
    pub fn line_col(&self, offset: u32) -> (usize, usize) {
        let line = match self.line_starts.binary_search(&offset) {
            Ok(i) => i,
            Err(i) => i - 1,
        };
        let start = self.line_starts[line] as usize;
        let end = (offset as usize).min(self.text.len());
        let col = if end - start <= COUNTED {
            self.text[start..end].chars().count()
        } else {
            self.chars_to(end) - self.chars_to(start)
        };
        (line + 1, col + 1)
    }

    /// The text of a 1-based line, without its line ending.
    pub fn line_text(&self, line: usize) -> &str {
        let start = self.line_starts[line - 1] as usize;
        let end = self
            .line_starts
            .get(line)
            .map(|&e| e as usize)
            .unwrap_or(self.text.len());
        self.text[start..end].trim_end_matches(['\n', '\r'])
    }

    pub fn slice(&self, span: Span) -> &str {
        &self.text[span.start as usize..span.end as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

/// One text replacement. An empty span inserts; an empty replacement deletes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub span: Span,
    pub replacement: String,
}

/// A fix the tool can apply without asking: a message and the edits that make it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub message: String,
    pub edits: Vec<Edit>,
    /// Certain: the only thing the code can have meant, as `null` can only mean `None`,
    /// so `cairn fix` applies it unasked. A guess (the nearest name, a `var` in place of
    /// `let`) is offered, and a person or an agent chooses (decision 0045's list for M4).
    pub certain: bool,
}

/// The most lines a fix is shown in, the most bytes they may be, and how far apart in the
/// file its first and last edit may stand.
const FIX_LINES: usize = 8;
const FIX_BYTES: usize = 1000;
const FIX_REACH: usize = 64 * 1024;

impl Fix {
    /// The lines the fix changes as it would leave them, numbered, for a message to show
    /// (decision 0122): "write a field" says less than `int Balance = 0;` does. None where
    /// the message has what is put in or taken out in it already, and where it is long.
    fn lines(&self, file: &SourceFile) -> Vec<(usize, String)> {
        let said = |e: &Edit| {
            let what = match e.replacement.trim() {
                "" => file.slice(e.span).trim(),
                put_in => put_in,
            };
            self.message.contains(what)
        };
        if self.edits.iter().all(said) {
            return Vec::new();
        }
        let mut edits: Vec<&Edit> = self.edits.iter().collect();
        edits.sort_by_key(|e| (e.span.start, e.span.end));
        let end = edits.iter().map(|e| e.span.end).max().unwrap_or(0);
        let (first, last) = (file.line_col(edits[0].span.start).0, file.line_col(end).0);
        let from = file.line_starts[first - 1] as usize;
        let to = file.line_starts[last - 1] as usize + file.line_text(last).len();
        if to.saturating_sub(from) > FIX_REACH || end as usize > to {
            return Vec::new();
        }
        let mut made = String::new();
        let mut changed: Vec<(usize, usize)> = Vec::new();
        let mut at = from;
        for e in edits {
            // Two edits that meet: which goes first isn't for a message to say.
            if (e.span.start as usize) < at {
                return Vec::new();
            }
            made.push_str(&file.text[at..e.span.start as usize]);
            let start = made.len();
            made.push_str(&e.replacement);
            changed.push((start, made.len()));
            at = e.span.end as usize;
        }
        made.push_str(&file.text[at..to]);
        let mut shown = Vec::new();
        let mut start = 0;
        for (i, line) in made.split('\n').enumerate() {
            let end = start + line.len();
            if changed.iter().any(|&(a, b)| a <= end && b >= start) {
                shown.push((first + i, line.trim_end().to_string()));
            }
            start = end + 1;
        }
        while shown.last().is_some_and(|(_, l)| l.is_empty()) {
            shown.pop();
        }
        let bytes: usize = shown.iter().map(|(_, l)| l.len()).sum();
        // A line that still hides something would look like the clean one.
        let hides = |(_, l): &(usize, String)| l.chars().any(crate::syntax::lexer::invisible);
        if shown.len() > FIX_LINES || bytes > FIX_BYTES || shown.iter().any(hides) {
            return Vec::new();
        }
        shown
    }
}

/// What a `todo()` needs (C0231): the facts an agent fills it from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hole {
    /// The type the hole has to be, or `None` where nothing says.
    pub ty: Option<String>,
    /// Locals, parameters, top-level `let`s and fields that already have that type.
    pub in_scope: Vec<String>,
    /// One step from a name in scope: a field of it (`item.Price`), or it wrapped
    /// (`Some(item)`).
    pub nearby: Vec<String>,
    /// Functions and methods callable here that return it, as `Name(int, string)`.
    pub functions: Vec<String>,
    /// Every name in scope with its type, nearest first: what the hole can be made from
    /// (decision 0074).
    pub locals: Vec<(String, String)>,
    /// What the types the hole and its locals involve are made of, one level deep:
    /// `record Cell(int Row, int Col)`.
    pub definitions: Vec<String>,
    /// The function or method the hole is in: its signature with its `uses` clause.
    pub within: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// Stable code such as `C0110`. Codes never change meaning.
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    pub span: Span,
    /// Short text shown under the underlined span.
    pub label: Option<String>,
    pub notes: Vec<String>,
    pub fixes: Vec<Fix>,
    /// Set on C0231 only. Boxed: every diagnostic carries the field, and the checker's
    /// biggest functions hold many diagnostics on a stack that a chain of 9,000 calls goes
    /// through 9,000 times.
    pub hole: Option<Box<Hole>>,
}

impl Diagnostic {
    /// Names a type of the library's that gave way to the program's own as a program would write
    /// it, `Std.Agents.ChatPart`.
    pub(crate) fn said_in_full(&mut self) {
        let mut texts = vec![&mut self.message];
        texts.extend(self.label.as_mut());
        texts.extend(self.notes.iter_mut());
        for fix in &mut self.fixes {
            texts.push(&mut fix.message);
            texts.extend(fix.edits.iter_mut().map(|e| &mut e.replacement));
        }
        if let Some(hole) = &mut self.hole {
            texts.extend(hole.ty.as_mut());
            texts.extend(hole.within.as_mut());
            for names in [
                &mut hole.in_scope,
                &mut hole.nearby,
                &mut hole.functions,
                &mut hole.definitions,
            ] {
                texts.extend(names.iter_mut());
            }
            texts.extend(hole.locals.iter_mut().map(|(_, ty)| ty));
        }
        for text in texts {
            if text.contains(crate::check::std_ns::UNSAID) {
                *text = crate::check::std_ns::said_in_full(text);
            }
        }
    }
}

/// What a build that failed says of one file, `cairn`'s and npm's alike: each message, and how
/// many of them are errors.
pub fn unbuilt(path: &str, text: &str, diags: &[Diagnostic]) -> String {
    let source = SourceFile::new(path.to_string(), text.to_string());
    let mut out = String::new();
    for d in diags {
        out.push_str(&d.render(&source));
        out.push('\n');
    }
    let errors = diags.iter().filter(|d| d.is_error()).count();
    let word = if errors == 1 { "error" } else { "errors" };
    out.push_str(&format!("Couldn't build {path}: {errors} {word}.\n"));
    out
}

impl Diagnostic {
    pub fn error(code: &'static str, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic {
            code,
            severity: Severity::Error,
            message: message.into(),
            span,
            label: None,
            notes: Vec::new(),
            fixes: Vec::new(),
            hole: None,
        }
    }

    pub fn warning(code: &'static str, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic {
            severity: Severity::Warning,
            ..Diagnostic::error(code, message, span)
        }
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Diagnostic {
        self.label = Some(label.into());
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Diagnostic {
        self.notes.push(note.into());
        self
    }

    pub fn with_notes(mut self, notes: impl IntoIterator<Item = String>) -> Diagnostic {
        self.notes.extend(notes);
        self
    }

    /// A fix that is a guess: offered, never applied unasked.
    pub fn with_fix(mut self, message: impl Into<String>, edits: Vec<Edit>) -> Diagnostic {
        self.fixes.push(Fix {
            message: message.into(),
            edits,
            certain: false,
        });
        self
    }

    /// A fix that is certain: the only thing the code can have meant (`Fix::certain`).
    pub fn with_certain_fix(mut self, message: impl Into<String>, edits: Vec<Edit>) -> Diagnostic {
        self.fixes.push(Fix {
            message: message.into(),
            edits,
            certain: true,
        });
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// Text for people, in the style of spec chapter 3.
    pub fn render(&self, file: &SourceFile) -> String {
        let mut out = String::new();
        let (line, col) = file.line_col(self.span.start);
        let gutter = line.to_string().len().max(2);
        let pad = " ".repeat(gutter);
        let _ = writeln!(
            out,
            "{}[{}]: {}",
            self.severity.as_str(),
            self.code,
            self.message
        );
        let _ = writeln!(out, "{pad}--> {}:{line}:{col}", file.name);
        let _ = writeln!(out, "{pad} |");
        // A very long line is shown as the part around the error: printing all of it under
        // every error on it costs the line's length each time.
        let whole = file.line_text(line);
        let (text, at) = excerpt(whole, col - 1);
        let _ = writeln!(out, "{line:>gutter$} | {text}");
        // Underline up to the end of the first line of the span, or of what is shown.
        let (end_line, end_col) = file.line_col(self.span.end);
        let shown = text.chars().count().saturating_sub(at).max(1);
        let width = if end_line == line {
            end_col.saturating_sub(col).max(1).min(shown)
        } else {
            shown
        };
        let marker = if self.span.is_empty() {
            "^"
        } else {
            &"^".repeat(width)
        };
        let label = self.label.as_deref().unwrap_or("");
        let _ = writeln!(out, "{pad} | {}{} {}", " ".repeat(at), marker, label);
        for note in &self.notes {
            let _ = writeln!(out, "{pad} = note: {note}");
        }
        for fix in &self.fixes {
            let _ = writeln!(out, "help: {}", fix.message);
            for (line, text) in fix.lines(file) {
                let _ = writeln!(out, "{line:>gutter$} | {text}");
            }
        }
        out
    }

    /// JSON for tools: `cairn check --format json`.
    pub fn to_json(&self, file: &SourceFile) -> String {
        let mut out = String::from("{");
        let _ = write!(
            out,
            "\"code\":{},\"severity\":{},\"message\":{},\"file\":{},\"span\":{}",
            json_str(self.code),
            json_str(self.severity.as_str()),
            json_str(&self.message),
            json_str(&file.name),
            span_json(file, self.span)
        );
        if let Some(label) = &self.label {
            let _ = write!(out, ",\"label\":{}", json_str(label));
        }
        out.push_str(",\"notes\":[");
        for (i, n) in self.notes.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&json_str(n));
        }
        out.push_str("],\"fixes\":[");
        for (i, fix) in self.fixes.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(
                out,
                "{{\"message\":{},\"certain\":{},\"edits\":[",
                json_str(&fix.message),
                fix.certain
            );
            for (j, e) in fix.edits.iter().enumerate() {
                if j > 0 {
                    out.push(',');
                }
                let _ = write!(
                    out,
                    "{{\"span\":{},\"replacement\":{}}}",
                    span_json(file, e.span),
                    json_str(&e.replacement)
                );
            }
            out.push_str("]}");
        }
        out.push(']');
        if let Some(h) = &self.hole {
            let list = |names: &[String]| {
                names
                    .iter()
                    .map(|n| json_str(n))
                    .collect::<Vec<_>>()
                    .join(",")
            };
            let ty = h.ty.as_deref().map_or("null".to_string(), json_str);
            let locals: Vec<String> = h
                .locals
                .iter()
                .map(|(n, t)| format!("{{\"name\":{},\"type\":{}}}", json_str(n), json_str(t)))
                .collect();
            let within = h.within.as_deref().map_or("null".to_string(), |w| {
                format!("{{\"signature\":{}}}", json_str(w))
            });
            let _ = write!(
                out,
                ",\"hole\":{{\"type\":{ty},\"inScope\":[{}],\"nearby\":[{}],\"functions\":[{}],\"locals\":[{}],\"definitions\":[{}],\"in\":{within}}}",
                list(&h.in_scope),
                list(&h.nearby),
                list(&h.functions),
                locals.join(","),
                list(&h.definitions)
            );
        }
        out.push('}');
        out
    }
}

/// The longest line an error shows whole, in bytes, and how much of a longer one it shows:
/// this many characters before the place and after it.
const WHOLE_LINE: usize = 400;
const AROUND: usize = 80;

/// The part of `line` to show for an error at character `col` (0-based), and where that
/// character is in it. A line cut short has `…` at the cut.
fn excerpt(line: &str, col: usize) -> (std::borrow::Cow<'_, str>, usize) {
    if line.len() <= WHOLE_LINE {
        return (line.into(), col);
    }
    let from = col.saturating_sub(AROUND);
    let mut chars = line.chars().skip(from);
    let mut out = String::new();
    if from > 0 {
        out.push('…');
    }
    out.extend(chars.by_ref().take(col - from + AROUND));
    if chars.next().is_some() {
        out.push('…');
    }
    (out.into(), col - from + usize::from(from > 0))
}

fn span_json(file: &SourceFile, span: Span) -> String {
    let (line, col) = file.line_col(span.start);
    let (end_line, end_col) = file.line_col(span.end);
    format!(
        "{{\"start\":{},\"end\":{},\"line\":{line},\"column\":{col},\"endLine\":{end_line},\"endColumn\":{end_col}}}",
        span.start, span.end
    )
}

/// A JSON string literal.
pub fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Applies a fix's edits to source text. Edits must not overlap.
pub fn apply_fix(text: &str, fix: &Fix) -> String {
    let mut edits = fix.edits.clone();
    edits.sort_by_key(|e| std::cmp::Reverse(e.span.start));
    let mut out = text.to_string();
    for e in edits {
        out.replace_range(e.span.start as usize..e.span.end as usize, &e.replacement);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_and_column() {
        let f = SourceFile::new("a.crn", "let x = 1;\nlet yé = 2;\n");
        assert_eq!(f.line_col(0), (1, 1));
        assert_eq!(f.line_col(11), (2, 1));
        // column counts characters, not bytes: 'é' is two bytes
        assert_eq!(f.line_col(18), (2, 7));
        assert_eq!(f.line_text(2), "let yé = 2;");
    }

    /// A long line's columns are counted from a mark near them, and come to the same.
    #[test]
    fn a_column_far_along_a_line() {
        for line in [
            "é日a👩 ".repeat(700),
            "x".repeat(COUNTED * 3),
            "é".repeat(COUNTED),
        ] {
            let text = format!("first é\n{line}\n{line}");
            let f = SourceFile::new("a.crn", text.clone());
            for (at, _) in text.char_indices().chain([(text.len(), ' ')]) {
                let before = &text[..at];
                let row = before.matches('\n').count() + 1;
                let col = before.rsplit('\n').next().unwrap().chars().count() + 1;
                assert_eq!(f.line_col(at as u32), (row, col), "at {at}");
            }
        }
        assert_eq!(SourceFile::new("a.crn", "").line_col(0), (1, 1));
    }

    #[test]
    fn json_escapes() {
        assert_eq!(json_str("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
    }

    #[test]
    fn renders_and_serialises() {
        let f = SourceFile::new("a.crn", "let x = 1\nlet y = 2;\n");
        let d = Diagnostic::error("C0110", "expected `;`", Span::at(9))
            .with_label("add `;` here")
            .with_fix(
                "insert `;`",
                vec![Edit {
                    span: Span::at(9),
                    replacement: ";".into(),
                }],
            );
        let text = d.render(&f);
        assert!(text.contains("error[C0110]: expected `;`"), "{text}");
        assert!(text.contains("--> a.crn:1:10"), "{text}");
        let json = d.to_json(&f);
        assert!(json.contains("\"line\":1,\"column\":10"), "{json}");
        assert!(json.contains("\"replacement\":\";\""), "{json}");
        assert_eq!(apply_fix(&f.text, &d.fixes[0]), "let x = 1;\nlet y = 2;\n");
    }

    /// Decision 0122: a fix shows the lines it changes, where its words don't say it all.
    #[test]
    fn a_fix_shows_what_it_would_write() {
        let f = SourceFile::new("a.crn", "int a = 1;\n// kept\nforeach (int x in xs) { }\n");
        let edit = |start, end, to: &str| Edit {
            span: Span { start, end },
            replacement: to.into(),
        };
        let shown = |message: &str, edits| {
            let fix = Fix {
                message: message.into(),
                edits,
                certain: false,
            };
            fix.lines(&f)
        };
        let line = |n, text: &str| (n, text.to_string());
        // What is put in, or taken out, is in the words already.
        assert_eq!(shown("change it to `let`", vec![edit(0, 3, "let")]), []);
        assert_eq!(shown("remove `int`", vec![edit(28, 32, "")]), []);
        // It isn't, so the line is shown; of two far apart, not what is between them.
        assert_eq!(
            shown("remove the type", vec![edit(28, 32, "")]),
            [line(3, "foreach (x in xs) { }")]
        );
        assert_eq!(
            shown("write both", vec![edit(28, 32, ""), edit(0, 3, "let")]),
            [line(1, "let a = 1;"), line(3, "foreach (x in xs) { }")]
        );
        // A line that is made of two, and one that is too long to help.
        assert_eq!(
            shown("write it out", vec![edit(10, 10, "\nint b = 2;\n")]),
            [line(1, "int a = 1;"), line(2, "int b = 2;")]
        );
        assert_eq!(shown("write it", vec![edit(0, 3, &"x".repeat(2000))]), []);
        assert_eq!(shown("write it", vec![edit(0, 3, &"x;\n".repeat(20))]), []);
        // Two edits of one place, and what can't be seen.
        assert_eq!(
            shown("write it", vec![edit(0, 3, "a"), edit(2, 4, "b")]),
            []
        );
        assert_eq!(shown("write it", vec![edit(0, 3, "a\u{200b}")]), []);
    }
}
