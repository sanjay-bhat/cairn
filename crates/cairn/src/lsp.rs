//! `cairn lsp`: the language server (decision 0012, decision 0028). It speaks the Language
//! Server Protocol over standard input and output, and answers every question from the
//! same query database `cairn check` uses, so an editor shows what the command line shows.
//!
//! The server keeps the text of each open file. Each message is answered in turn:
//! [`Server::handle`] takes one message and returns what to send back, which is what the
//! tests drive; [`serve`] is the loop around it that reads and writes the framed messages.

use crate::json::{self, obj, Value};
use cairn_compiler::broken::Broken;
use cairn_compiler::db::Database;
use cairn_compiler::diag::{Diagnostic, Severity, Span};
use cairn_compiler::ide::Symbol;
use cairn_compiler::syntax::format::format;
use std::collections::HashMap;
use std::io::{BufRead, Write};

// JSON-RPC's and the protocol's error codes.
const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;
const INTERNAL_ERROR: i32 = -32603;
const NOT_INITIALIZED: i32 = -32002;
const REQUEST_FAILED: i32 = -32803;

/// A file's text, and where its lines start, to turn the compiler's byte offsets into an
/// editor's positions and back. An editor counts lines from 0, and columns in UTF-16 code
/// units (the protocol's default, which every editor speaks).
struct Text<'a> {
    text: &'a str,
    lines: Vec<usize>,
}

impl<'a> Text<'a> {
    fn new(text: &'a str) -> Text<'a> {
        // A line ends at `\n`, `\r\n`, or a `\r` on its own: the protocol's three.
        let bytes = text.as_bytes();
        let mut lines = vec![0];
        for (i, b) in bytes.iter().enumerate() {
            if *b == b'\n' || (*b == b'\r' && bytes.get(i + 1) != Some(&b'\n')) {
                lines.push(i + 1);
            }
        }
        Text { text, lines }
    }

    /// `{ line, character }` for a byte offset.
    fn position(&self, offset: u32) -> Value {
        let mut offset = (offset as usize).min(self.text.len());
        // Between the bytes of one character there is no position: use its start.
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        let line = self.lines.partition_point(|&start| start <= offset) - 1;
        let column: usize = self.text[self.lines[line]..offset]
            .chars()
            .map(char::len_utf16)
            .sum();
        obj([("line", line.into()), ("character", column.into())])
    }

    fn range(&self, span: Span) -> Value {
        obj([
            ("start", self.position(span.start)),
            ("end", self.position(span.end)),
        ])
    }

    /// The byte offset of `{ line, character }`. A position past the end of its line is
    /// the end of that line, and a line past the end of the file is the end of the file,
    /// as the protocol says.
    fn offset(&self, position: &Value) -> Option<u32> {
        let line = position.get("line").as_u32()? as usize;
        let character = position.get("character").as_u32()? as usize;
        let Some(&start) = self.lines.get(line) else {
            return Some(self.text.len() as u32);
        };
        // Where the line's own text ends: before whatever ends the line.
        let mut end = self.lines.get(line + 1).copied().unwrap_or(self.text.len());
        if self.lines.get(line + 1).is_some() {
            let bytes = self.text.as_bytes();
            while end > start && matches!(bytes[end - 1], b'\n' | b'\r') {
                end -= 1;
            }
        }
        let mut units = 0;
        for (i, c) in self.text[start..end].char_indices() {
            if units >= character {
                return Some((start + i) as u32);
            }
            units += c.len_utf16();
        }
        Some(end.max(start) as u32)
    }
}

fn response(id: &Value, result: Value) -> Value {
    obj([
        ("jsonrpc", "2.0".into()),
        ("id", id.clone()),
        ("result", result),
    ])
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    obj([
        ("jsonrpc", "2.0".into()),
        ("id", id.clone()),
        (
            "error",
            obj([("code", code.into()), ("message", message.into())]),
        ),
    ])
}

fn notification(method: &str, params: Value) -> Value {
    obj([
        ("jsonrpc", "2.0".into()),
        ("method", method.into()),
        ("params", params),
    ])
}

/// What a diagnostic says, as one message: an editor shows no labels or notes of its own.
fn message(d: &Diagnostic) -> String {
    let mut out = d.message.clone();
    if let Some(label) = &d.label {
        out.push_str(&format!(" ({label})"));
    }
    for note in &d.notes {
        out.push_str(&format!("\n{note}"));
    }
    out
}

fn diagnostic(d: &Diagnostic, text: &Text) -> Value {
    let severity = match d.severity {
        Severity::Error => 1,
        _ => 2,
    };
    obj([
        ("range", text.range(d.span)),
        ("severity", severity.into()),
        ("code", d.code.into()),
        ("source", "cairn".into()),
        ("message", message(d).into()),
    ])
}

/// The protocol's numbers for kinds of completion.
fn completion_kind(kind: &str) -> u32 {
    match kind {
        "method" => 2,
        "function" => 3,
        "field" => 5,
        "variable" => 6,
        "type" => 7,
        "module" => 9,
        "keyword" => 14,
        "case" => 20,
        _ => 1,
    }
}

/// The protocol's numbers for kinds of symbol.
fn symbol_kind(kind: &str) -> u32 {
    match kind {
        "extension" => 3,
        "class" => 5,
        "method" => 6,
        "property" => 7,
        "field" => 8,
        "constructor" => 9,
        "enum" => 10,
        "interface" => 11,
        "function" | "test" | "eval" => 12,
        "variable" => 13,
        "case" => 22,
        "record" => 23,
        _ => 13,
    }
}

fn symbol(s: &Symbol, text: &Text, inside_type: bool) -> Value {
    // A function inside a type is a method to an editor.
    let kind = if inside_type && s.kind == "function" {
        "method"
    } else {
        s.kind
    };
    let is_type = matches!(
        s.kind,
        "record" | "class" | "enum" | "interface" | "extension"
    );
    let children: Vec<Value> = s
        .children
        .iter()
        .map(|c| symbol(c, text, is_type))
        .collect();
    let detail = match s.kind {
        "test" | "eval" => s.kind.to_string(),
        _ => s.detail.clone(),
    };
    obj([
        ("name", s.name.clone().into()),
        ("detail", detail.into()),
        ("kind", symbol_kind(kind).into()),
        ("range", text.range(s.span)),
        ("selectionRange", text.range(s.name_span)),
        ("children", children.into()),
    ])
}

/// A `file://` URI as a path. Anything else an editor names (an unsaved buffer) is none.
fn uri_path(uri: &str) -> Option<std::path::PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let mut bytes = Vec::with_capacity(rest.len());
    let raw = rest.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (
            raw[i],
            raw.get(i + 1).copied().and_then(hex),
            raw.get(i + 2).copied().and_then(hex),
        ) {
            (b'%', Some(h), Some(l)) => {
                bytes.push((h * 16 + l) as u8);
                i += 3;
            }
            (b, _, _) => {
                bytes.push(b);
                i += 1;
            }
        }
    }
    Some(std::path::PathBuf::from(String::from_utf8(bytes).ok()?))
}

/// A path as a `file://` URI.
fn path_uri(path: &std::path::Path) -> String {
    let mut out = String::from("file://");
    for b in path.to_string_lossy().bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// The project the editor's files belong to (decision 0039): the first one a file is
/// opened in. Its files are known to the database by their paths, as `cairn check` knows
/// them, and to the editor by URI.
#[derive(Default)]
struct Project {
    root: std::path::PathBuf,
    /// An editor's URI, and the path the database knows that file by.
    by_uri: HashMap<String, String>,
    /// The other way: the URI to give the editor for a file of the project.
    uris: HashMap<String, String>,
    /// Its migrations as they were read, if it has a database: its SQL is held to them.
    migrations: Option<Vec<(String, String)>>,
}

#[derive(Default)]
pub struct Server {
    db: Database,
    project: Option<Project>,
    /// The files the editor has open, by URI: their text is the editor's, not the disk's.
    open: HashMap<String, String>,
    /// The open files whose project couldn't be read, and what is wrong with it (decision 0124).
    unread: HashMap<String, Broken>,
    initialized: bool,
    /// The editor said which formats it shows hover text in, and Markdown isn't one.
    plain_hover: bool,
    /// Set by `shutdown`: after it only `exit` is expected.
    shut_down: bool,
    /// Set by `exit`: the code to leave with.
    pub exit: Option<u8>,
}

impl Server {
    pub fn new() -> Server {
        Server::default()
    }

    /// Takes one message from the editor and returns the messages to send back: the
    /// answer to a request, and any notifications (a file's diagnostics).
    pub fn handle(&mut self, msg: &Value) -> Vec<Value> {
        // Several messages in one array: the protocol's base allows it, editors don't
        // send it, and this server doesn't take it.
        if matches!(msg, Value::Arr(_)) {
            return vec![error(
                &Value::Null,
                INVALID_REQUEST,
                "messages have to be sent one at a time",
            )];
        }
        let id = msg.get("id");
        let params = msg.get("params");
        let Some(method) = msg.get("method").as_str() else {
            // An answer to something the server asked, or not a message at all.
            return if id.is_null() || msg.has("result") || msg.has("error") {
                Vec::new()
            } else {
                vec![error(id, INVALID_REQUEST, "the message has no method")]
            };
        };
        let is_request = !id.is_null();
        match method {
            "initialize" => {
                if self.initialized {
                    return vec![error(
                        id,
                        INVALID_REQUEST,
                        "the server is already initialized",
                    )];
                }
                self.initialized = true;
                // An editor lists the formats it can show, best first. One that leaves
                // Markdown out (Emacs without a Markdown mode) gets plain text.
                let formats = params
                    .get("capabilities")
                    .get("textDocument")
                    .get("hover")
                    .get("contentFormat");
                self.plain_hover = formats.has_items()
                    && !formats
                        .as_array()
                        .iter()
                        .any(|f| f.as_str() == Some("markdown"));
                return vec![response(id, capabilities())];
            }
            "exit" => {
                // Leaving without `shutdown` first is an error, the protocol says.
                self.exit = Some(if self.shut_down { 0 } else { 1 });
                return Vec::new();
            }
            _ => {}
        }
        if !self.initialized {
            return if is_request {
                vec![error(
                    id,
                    NOT_INITIALIZED,
                    "the server hasn't been initialized",
                )]
            } else {
                Vec::new()
            };
        }
        if self.shut_down {
            return if is_request {
                vec![error(id, INVALID_REQUEST, "the server is shutting down")]
            } else {
                Vec::new()
            };
        }
        match method {
            "shutdown" => {
                self.shut_down = true;
                vec![response(id, Value::Null)]
            }
            "textDocument/didOpen" => {
                let doc = params.get("textDocument");
                match (doc.get("uri").as_str(), doc.get("text").as_str()) {
                    (Some(uri), Some(text)) => self.set_text(uri, text.to_string()),
                    _ => Vec::new(),
                }
            }
            "textDocument/didChange" => {
                let Some(uri) = params.get("textDocument").get("uri").as_str() else {
                    return Vec::new();
                };
                // The server asks for whole documents: the last change is the new text.
                match params.get("contentChanges").as_array().last() {
                    Some(change) if !change.has("range") => {
                        match change.get("text").as_str() {
                            Some(text) => self.set_text(uri, text.to_string()),
                            None => Vec::new(),
                        }
                    }
                    // A change to part of the document, which the server said it doesn't
                    // take: applying it wrongly would be worse than saying so.
                    Some(_) => vec![notification(
                        "window/logMessage",
                        obj([
                            ("type", 2u32.into()),
                            (
                                "message",
                                format!("cairn lsp takes whole documents (it says so when it starts): a change to part of {uri} was ignored, and what it shows for that file is out of date").into(),
                            ),
                        ]),
                    )],
                    None => Vec::new(),
                }
            }
            "textDocument/didClose" => {
                let Some(uri) = params.get("textDocument").get("uri").as_str() else {
                    return Vec::new();
                };
                self.open.remove(uri);
                self.unread.remove(uri);
                let key = self.key(uri);
                if self.db.in_project(&key) {
                    // Still a file of the project: what is on disk is its text again.
                    let root = self.project.as_ref().map(|p| p.root.clone());
                    let on_disk =
                        root.and_then(|r| crate::inside::read(&r, std::path::Path::new(&key)).ok());
                    if let Some(text) = on_disk {
                        self.db.set_file(&key, text);
                    }
                } else {
                    self.db.remove_file(uri);
                }
                // A closed file has no problems to show.
                vec![notification(
                    "textDocument/publishDiagnostics",
                    obj([("uri", uri.into()), ("diagnostics", Vec::new().into())]),
                )]
            }
            _ if !is_request => Vec::new(),
            "textDocument/hover"
            | "textDocument/definition"
            | "textDocument/references"
            | "textDocument/prepareRename"
            | "textDocument/rename"
            | "textDocument/completion"
            | "textDocument/documentSymbol"
            | "textDocument/formatting"
            | "textDocument/codeAction" => {
                let Some(uri) = params.get("textDocument").get("uri").as_str() else {
                    return vec![error(id, INVALID_PARAMS, "the request names no document")];
                };
                let Some(source) = self.open.get(uri).cloned() else {
                    return vec![error(id, INVALID_PARAMS, &format!("{uri} isn't open"))];
                };
                self.refresh();
                match self.answer(method, uri, &source, params) {
                    Ok(result) => vec![response(id, result)],
                    Err((code, why)) => vec![error(id, code, &why)],
                }
            }
            _ => vec![error(
                id,
                METHOD_NOT_FOUND,
                &format!("`{method}` isn't something this server does"),
            )],
        }
    }

    /// What the database knows the editor's file by: its path in the project, or the URI.
    fn key(&self, uri: &str) -> String {
        self.project
            .as_ref()
            .and_then(|p| p.by_uri.get(uri).cloned())
            .unwrap_or_else(|| uri.to_string())
    }

    /// The URI of a file the database knows by `key`.
    fn uri_of(&self, key: &str) -> String {
        self.project
            .as_ref()
            .and_then(|p| p.uris.get(key).cloned())
            .unwrap_or_else(|| key.to_string())
    }

    /// If the file at `uri` is in a project, makes the database see it as one: every
    /// file of the project is read, so that each is checked with the others in view.
    /// A file added to the project since it was read brings a fresh reading.
    fn join_project(&mut self, uri: &str) {
        if self
            .project
            .as_ref()
            .is_some_and(|p| p.by_uri.contains_key(uri))
        {
            return;
        }
        self.unread.remove(uri);
        let Some(path) = uri_path(uri) else { return };
        let Some((root, _)) = crate::project::root_of(&path) else {
            return;
        };
        // One project a server: a file of another is checked on its own.
        if self.project.as_ref().is_some_and(|p| p.root != root) {
            return;
        }
        let found = match crate::project::load(&root) {
            Ok(found) => found,
            // Checked on its own, it would be told of mistakes it doesn't have.
            Err(broken) => {
                self.unread.insert(uri.to_string(), broken);
                return;
            }
        };
        let real = std::fs::canonicalize(&path).unwrap_or(path);
        let mut project = Project {
            migrations: (found.database.as_ref()).map(|_| crate::project::migrations_now(&root)),
            root,
            ..Project::default()
        };
        // The URIs the editor has used so far stay the names it is answered with.
        let known: HashMap<std::path::PathBuf, String> = self
            .open
            .keys()
            .chain(std::iter::once(&uri.to_string()))
            .filter_map(|u| {
                let p = uri_path(u)?;
                Some((std::fs::canonicalize(&p).unwrap_or(p), u.clone()))
            })
            .collect();
        if !known.contains_key(&real) {
            return;
        }
        for m in &found.layout.members {
            let at = std::fs::canonicalize(&m.path).unwrap_or_else(|_| (&m.path).into());
            let its_uri = known.get(&at).cloned().unwrap_or_else(|| path_uri(&at));
            let text = match self.open.get(&its_uri) {
                Some(open) => open.clone(),
                None => found.read(&m.path).unwrap_or_default(),
            };
            // The file was the editor's own until now.
            self.db.remove_file(&its_uri);
            self.db.set_file(&m.path, text);
            project.by_uri.insert(its_uri.clone(), m.path.clone());
            project.uris.insert(m.path.clone(), its_uri);
        }
        self.unread.retain(|u, _| !project.by_uri.contains_key(u));
        self.db.set_project(found.layout);
        self.project = Some(project);
    }

    /// Reads again from disk the project's files the editor doesn't have open: another
    /// tool, or an agent, may have changed them.
    fn refresh(&mut self) {
        self.refresh_tables();
        let Some(project) = &self.project else { return };
        for (uri, key) in &project.by_uri {
            if self.open.contains_key(uri) {
                continue;
            }
            if let Ok(text) = crate::inside::read(&project.root, std::path::Path::new(key)) {
                self.db.set_file(key, text);
            }
        }
    }

    /// Reads the project again if its migrations changed: a new one gives its queries other
    /// tables. While one is wrong, the tables stay as they were.
    fn refresh_tables(&mut self) {
        let Some(project) = &mut self.project else {
            return;
        };
        let Some(known) = &mut project.migrations else {
            return;
        };
        let now = crate::project::migrations_now(&project.root);
        if *known == now {
            return;
        }
        *known = now;
        if let Ok(found) = crate::project::load(&project.root) {
            self.db.set_project(found.layout);
        }
    }

    /// The diagnostics of one open file, to publish.
    fn published(&self, uri: &str) -> Value {
        let lines = Text::new(self.open.get(uri).map_or("", String::as_str));
        let found = match self.unread.get(uri) {
            Some(broken) => broken.elsewhere(),
            None => self.db.diagnostics(&self.key(uri)).to_vec(),
        };
        let diagnostics: Vec<Value> = found.iter().map(|d| diagnostic(d, &lines)).collect();
        notification(
            "textDocument/publishDiagnostics",
            obj([("uri", uri.into()), ("diagnostics", diagnostics.into())]),
        )
    }

    /// Takes a file's new text and returns the diagnostics to publish: its own, and in a
    /// project those of the other open files, which a change here can change.
    fn set_text(&mut self, uri: &str, text: String) -> Vec<Value> {
        self.open.insert(uri.to_string(), text.clone());
        self.join_project(uri);
        self.refresh_tables();
        let key = self.key(uri);
        self.db.set_file(&key, text);
        let mut out = vec![self.published(uri)];
        if self.db.in_project(&key) {
            let mut others: Vec<&String> = self
                .open
                .keys()
                .filter(|u| *u != uri && self.db.in_project(&self.key(u)))
                .collect();
            others.sort();
            out.extend(others.into_iter().map(|u| self.published(u)));
        }
        out
    }

    /// Answers a request about an open file.
    fn answer(
        &self,
        method: &str,
        uri: &str,
        source: &str,
        params: &Value,
    ) -> Result<Value, (i32, String)> {
        let text = Text::new(source);
        let location = |span: Span| obj([("uri", uri.into()), ("range", text.range(span))]);
        let edit =
            |span: Span, new: &str| obj([("range", text.range(span)), ("newText", new.into())]);
        let changes = |edits: Vec<Value>| {
            obj([("changes", Value::Obj(vec![(uri.to_string(), edits.into())]))])
        };
        let position = || {
            text.offset(params.get("position"))
                .ok_or((INVALID_PARAMS, "the request has no position".to_string()))
        };
        match method {
            "textDocument/formatting" => {
                return match format(source) {
                    Ok(out) if out == source => Ok(Vec::new().into()),
                    // One edit for the whole file: the formatter decides all of it.
                    Ok(out) => Ok(vec![edit(Span::new(0, source.len()), &out)].into()),
                    // A file that can't be split into tokens already shows why as an error.
                    Err(diags) if diags.iter().all(|d| d.code != "C0399") => Ok(Value::Null),
                    Err(diags) => Err((REQUEST_FAILED, diags[0].message.clone())),
                };
            }
            "textDocument/codeAction" => {
                let range = params.get("range");
                let (Some(from), Some(to)) = (
                    text.offset(range.get("start")),
                    text.offset(range.get("end")),
                ) else {
                    return Err((INVALID_PARAMS, "the request has no range".to_string()));
                };
                // The editor may ask for certain kinds only; fixes are "quickfix".
                let only = params.get("context").get("only");
                let wanted = |k: &Value| matches!(k.as_str(), Some("quickfix" | ""));
                if only.has_items() && !only.as_array().iter().any(wanted) {
                    return Ok(Vec::new().into());
                }
                // Every fix `cairn check` offers for a problem that touches the range.
                let mut actions = Vec::new();
                for d in self.db.diagnostics(&self.key(uri)).iter() {
                    if d.span.start > to || d.span.end < from {
                        continue;
                    }
                    for (i, fix) in d.fixes.iter().enumerate() {
                        let edits: Vec<Value> = fix
                            .edits
                            .iter()
                            .map(|e| edit(e.span, &e.replacement))
                            .collect();
                        actions.push(obj([
                            ("title", capitalise(&fix.message).into()),
                            ("kind", "quickfix".into()),
                            ("diagnostics", vec![diagnostic(d, &text)].into()),
                            // A certain fix is the one an editor may apply by itself.
                            (
                                "isPreferred",
                                (fix.certain || (i == 0 && !d.fixes.iter().any(|f| f.certain)))
                                    .into(),
                            ),
                            ("edit", changes(edits)),
                        ]));
                    }
                }
                return Ok(actions.into());
            }
            _ => {}
        }
        let key = self.key(uri);
        let view = self.db.view(&key);
        let ide = view.ide();
        // A place in any file of the project, as the editor names it.
        let place = |p: &cairn_compiler::db::Place| {
            let there = self.db.text(&p.path);
            obj([
                ("uri", self.uri_of(&p.path).into()),
                ("range", Text::new(&there).range(p.span)),
            ])
        };
        if self.db.in_project(&key) {
            match method {
                "textDocument/definition" => {
                    return Ok(match self.db.definition(&key, position()?) {
                        Some(p) => place(&p),
                        None => Value::Null,
                    });
                }
                "textDocument/references" => {
                    let with = params
                        .get("context")
                        .get("includeDeclaration")
                        .as_bool()
                        .unwrap_or(false);
                    let places = self.db.references(&key, position()?, with);
                    return Ok(places.iter().map(place).collect::<Vec<_>>().into());
                }
                "textDocument/prepareRename" => {
                    let at = position()?;
                    let found = ide
                        .rename_rules(at, "renamed")
                        .ok()
                        .filter(|_| self.db.definition(&key, at).is_some())
                        .and_then(|_| {
                            ide.references(at, true)
                                .into_iter()
                                .find(|s| s.start <= at && at <= s.end)
                        });
                    return Ok(match found {
                        Some(span) => text.range(span),
                        None => Value::Null,
                    });
                }
                "textDocument/rename" => {
                    let Some(new_name) = params.get("newName").as_str() else {
                        return Err((INVALID_PARAMS, "the request has no new name".to_string()));
                    };
                    let files = self
                        .db
                        .rename(&key, position()?, new_name)
                        .map_err(|why| (REQUEST_FAILED, why))?;
                    let per_file: Vec<(String, Value)> = files
                        .iter()
                        .map(|(path, edits)| {
                            let there = self.db.text(path);
                            let lines = Text::new(&there);
                            let edits: Vec<Value> = edits
                                .iter()
                                .map(|(s, n)| {
                                    obj([
                                        ("range", lines.range(*s)),
                                        ("newText", n.as_str().into()),
                                    ])
                                })
                                .collect();
                            (self.uri_of(path), edits.into())
                        })
                        .collect();
                    return Ok(obj([("changes", Value::Obj(per_file))]));
                }
                _ => {}
            }
        }
        Ok(match method {
            "textDocument/hover" => match self.db.hover(&key, position()?) {
                Some(h) => {
                    let (kind, mut value) = if self.plain_hover {
                        ("plaintext", h.code)
                    } else {
                        ("markdown", format!("```cairn\n{}\n```", h.code))
                    };
                    if let Some(doc) = h.doc {
                        value.push_str(&format!("\n\n{doc}"));
                    }
                    obj([
                        (
                            "contents",
                            obj([("kind", kind.into()), ("value", value.into())]),
                        ),
                        ("range", text.range(h.span)),
                    ])
                }
                None => Value::Null,
            },
            "textDocument/definition" => match ide.definition(position()?) {
                Some(span) => location(span),
                None => Value::Null,
            },
            "textDocument/references" => {
                let with = params
                    .get("context")
                    .get("includeDeclaration")
                    .as_bool()
                    .unwrap_or(false);
                let spans = ide.references(position()?, with);
                spans.into_iter().map(location).collect::<Vec<_>>().into()
            }
            "textDocument/prepareRename" => match ide.can_rename(position()?) {
                Some(span) => text.range(span),
                None => Value::Null,
            },
            "textDocument/rename" => {
                let Some(new_name) = params.get("newName").as_str() else {
                    return Err((INVALID_PARAMS, "the request has no new name".to_string()));
                };
                match ide.rename(position()?, new_name) {
                    Ok(edits) => changes(edits.iter().map(|(s, n)| edit(*s, n)).collect()),
                    Err(why) => return Err((REQUEST_FAILED, why)),
                }
            }
            "textDocument/completion" => ide
                .completions(position()?)
                .into_iter()
                .enumerate()
                .map(|(i, c)| {
                    obj([
                        ("label", c.label.into()),
                        ("kind", completion_kind(c.kind).into()),
                        ("detail", c.detail.into()),
                        // Keeps the server's order (nearest first) where the editor would sort by name.
                        ("sortText", format!("{i:05}").into()),
                    ])
                })
                .collect::<Vec<_>>()
                .into(),
            "textDocument/documentSymbol" => ide
                .symbols()
                .iter()
                .map(|s| symbol(s, &text, false))
                .collect::<Vec<_>>()
                .into(),
            _ => Value::Null,
        })
    }
}

fn capitalise(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// What the server tells the editor it can do.
fn capabilities() -> Value {
    obj([
        (
            "capabilities",
            obj([
                // Whole documents on every change: simple, and a file is small.
                (
                    "textDocumentSync",
                    obj([("openClose", true.into()), ("change", 1u32.into())]),
                ),
                ("hoverProvider", true.into()),
                ("definitionProvider", true.into()),
                ("referencesProvider", true.into()),
                ("renameProvider", obj([("prepareProvider", true.into())])),
                (
                    "completionProvider",
                    obj([("triggerCharacters", vec![".".into()].into())]),
                ),
                ("documentSymbolProvider", true.into()),
                ("documentFormattingProvider", true.into()),
                (
                    "codeActionProvider",
                    obj([("codeActionKinds", vec!["quickfix".into()].into())]),
                ),
            ]),
        ),
        (
            "serverInfo",
            obj([("name", "cairn".into()), ("version", crate::VERSION.into())]),
        ),
    ])
}

/// The longest message the server reads (the compiler refuses a file over 2 MB anyway).
const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;
/// The longest header line it keeps.
const MAX_HEADER_BYTES: u64 = 8 * 1024;

/// Reads one framed message: headers, a blank line, then `Content-Length` bytes.
/// `Ok(None)` is the end of the input.
fn read_message(input: &mut impl BufRead) -> std::io::Result<Option<Result<Value, String>>> {
    let mut length: Option<usize> = None;
    loop {
        // A header line is short. One that never ends is dropped as it arrives, not kept.
        let mut bytes = Vec::new();
        let mut limited = std::io::Read::take(&mut *input, MAX_HEADER_BYTES + 1);
        if limited.read_until(b'\n', &mut bytes)? == 0 {
            return Ok(None);
        }
        if bytes.len() as u64 > MAX_HEADER_BYTES && bytes.last() != Some(&b'\n') {
            loop {
                let buf = input.fill_buf()?;
                if buf.is_empty() {
                    return Ok(None);
                }
                let (n, ended) = match buf.iter().position(|b| *b == b'\n') {
                    Some(i) => (i + 1, true),
                    None => (buf.len(), false),
                };
                input.consume(n);
                if ended {
                    break;
                }
            }
            continue;
        }
        let line = String::from_utf8_lossy(&bytes);
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            if length.is_some() {
                break;
            }
            // Blank lines between messages are let pass.
            continue;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().ok();
            }
        }
    }
    let length = length.unwrap_or(0);
    // A message can't sensibly be larger than this. Its bytes are read and dropped, so
    // that the next message starts where it should, and the editor is told.
    if length > MAX_MESSAGE_BYTES {
        let dropped = std::io::copy(
            &mut std::io::Read::take(&mut *input, length as u64),
            &mut std::io::sink(),
        )?;
        if dropped < length as u64 {
            return Ok(None);
        }
        return Ok(Some(Err(format!(
            "this message is longer than {} MB, the most the server reads",
            MAX_MESSAGE_BYTES / (1024 * 1024)
        ))));
    }
    // Nor is the memory taken before the bytes have arrived: a header can claim anything.
    let mut body = Vec::new();
    std::io::Read::read_to_end(
        &mut std::io::Read::take(&mut *input, length as u64),
        &mut body,
    )?;
    if body.len() < length {
        return Ok(None);
    }
    Ok(Some(
        String::from_utf8(body)
            .map_err(|_| "the message isn't UTF-8".to_string())
            .and_then(|text| json::parse(&text)),
    ))
}

/// Runs the server until the editor says `exit` or closes the input. Returns the exit code.
pub fn serve(input: &mut impl BufRead, output: &mut impl Write) -> std::io::Result<u8> {
    let mut server = Server::new();
    loop {
        let replies = match read_message(input)? {
            // The editor went away without saying so.
            None => return Ok(1),
            // A bug in the compiler mustn't take the editor's language support with it:
            // the request is answered with an error, and the server carries on.
            Some(Ok(msg)) => {
                let handled =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| server.handle(&msg)));
                match handled {
                    Ok(replies) => replies,
                    Err(_) if msg.get("id").is_null() => Vec::new(),
                    Err(_) => vec![error(
                        msg.get("id"),
                        INTERNAL_ERROR,
                        "the compiler stopped unexpectedly on this file: that's a bug in Cairn, worth reporting with the file",
                    )],
                }
            }
            Some(Err(why)) => vec![error(&Value::Null, PARSE_ERROR, &why)],
        };
        for reply in replies {
            let body = reply.to_json();
            write!(output, "Content-Length: {}\r\n\r\n{body}", body.len())?;
        }
        output.flush()?;
        if let Some(code) = server.exit {
            return Ok(code);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URI: &str = "file:///work/main.crn";

    /// A session with the server: sends messages through the real framing and collects
    /// everything it writes back.
    struct Session {
        sent: Vec<u8>,
        next_id: u32,
    }

    impl Session {
        fn new() -> Session {
            let mut s = Session {
                sent: Vec::new(),
                next_id: 1,
            };
            s.request("initialize", obj([("capabilities", obj([]))]));
            s.notify("initialized", obj([]));
            s
        }

        fn send(&mut self, msg: Value) {
            let body = msg.to_json();
            self.sent
                .extend(format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes());
        }

        fn request(&mut self, method: &str, params: Value) -> u32 {
            let id = self.next_id;
            self.next_id += 1;
            self.send(obj([
                ("jsonrpc", "2.0".into()),
                ("id", id.into()),
                ("method", method.into()),
                ("params", params),
            ]));
            id
        }

        fn notify(&mut self, method: &str, params: Value) {
            self.send(notification(method, params));
        }

        fn open(&mut self, text: &str) {
            self.notify(
                "textDocument/didOpen",
                obj([(
                    "textDocument",
                    obj([
                        ("uri", URI.into()),
                        ("languageId", "cairn".into()),
                        ("version", 1u32.into()),
                        ("text", text.into()),
                    ]),
                )]),
            );
        }

        /// A request about the place `needle` is written in `text`, `into` characters in.
        fn at(
            &mut self,
            method: &str,
            text: &str,
            needle: &str,
            into: usize,
            extra: Vec<(String, Value)>,
        ) -> u32 {
            let offset = text.find(needle).unwrap_or_else(|| panic!("no `{needle}`")) + into;
            let position = Text::new(text).position(offset as u32);
            let mut params = vec![
                ("textDocument".to_string(), obj([("uri", URI.into())])),
                ("position".to_string(), position),
            ];
            params.extend(extra);
            self.request(method, Value::Obj(params))
        }

        /// Ends the session properly and returns (the exit code, every message received).
        fn finish(mut self) -> (u8, Vec<Value>) {
            self.request("shutdown", Value::Null);
            self.notify("exit", Value::Null);
            self.run()
        }

        fn run(self) -> (u8, Vec<Value>) {
            let mut out = Vec::new();
            let code = serve(&mut self.sent.as_slice(), &mut out).unwrap();
            // Unframe what came back.
            let mut messages = Vec::new();
            let mut rest = out.as_slice();
            while !rest.is_empty() {
                let text = std::str::from_utf8(rest).unwrap();
                let header_end = text.find("\r\n\r\n").expect("a header");
                let length: usize = text[..header_end]
                    .strip_prefix("Content-Length: ")
                    .unwrap()
                    .parse()
                    .unwrap();
                let body = &rest[header_end + 4..header_end + 4 + length];
                messages.push(json::parse(std::str::from_utf8(body).unwrap()).unwrap());
                rest = &rest[header_end + 4 + length..];
            }
            (code, messages)
        }
    }

    /// A project of three files on disk; gives each file's URI and text.
    fn project_on_disk(name: &str) -> Vec<(String, String)> {
        let root = std::env::temp_dir().join(format!("cairn-lsp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src/orders")).unwrap();
        std::fs::write(root.join("cairn.toml"), "[package]\nname = \"acme\"\n").unwrap();
        let files = [
            ("src/main.crn", "using Acme.Orders;\n\nlet o: Order = Find(\"a\");\nConsole.Print(o.Id);\n"),
            ("src/orders/find.crn", "public record Order(string Id);\n\n/// Looks one up.\npublic Order Find(string id) => Order(id);\n"),
            ("src/orders/more.crn", "public string Label(Order o) => Find(o.Id).Id;\n"),
        ];
        let root = std::fs::canonicalize(&root).unwrap();
        files
            .iter()
            .map(|(path, text)| {
                std::fs::write(root.join(path), text).unwrap();
                (path_uri(&root.join(path)), text.to_string())
            })
            .collect()
    }

    fn open_at(s: &mut Session, uri: &str, text: &str) {
        s.notify(
            "textDocument/didOpen",
            obj([(
                "textDocument",
                obj([
                    ("uri", uri.into()),
                    ("version", 1u32.into()),
                    ("text", text.into()),
                ]),
            )]),
        );
    }

    fn ask(
        s: &mut Session,
        method: &str,
        uri: &str,
        text: &str,
        needle: &str,
        extra: Vec<(String, Value)>,
    ) -> u32 {
        let offset = text.find(needle).unwrap() + 1;
        let mut params = vec![
            ("textDocument".to_string(), obj([("uri", uri.into())])),
            (
                "position".to_string(),
                Text::new(text).position(offset as u32),
            ),
        ];
        params.extend(extra);
        s.request(method, Value::Obj(params))
    }

    #[test]
    fn a_project_is_opened_with_its_file_and_answered_across_files() {
        let files = project_on_disk("across");
        let (main, find, more) = (&files[0], &files[1], &files[2]);
        let mut s = Session::new();
        // Only one file is open: the others are read from disk.
        open_at(&mut s, &main.0, &main.1);
        let hover = ask(
            &mut s,
            "textDocument/hover",
            &main.0,
            &main.1,
            "Find",
            vec![],
        );
        let def = ask(
            &mut s,
            "textDocument/definition",
            &main.0,
            &main.1,
            "Find",
            vec![],
        );
        let refs = ask(
            &mut s,
            "textDocument/references",
            &main.0,
            &main.1,
            "Find",
            vec![("context".into(), obj([("includeDeclaration", true.into())]))],
        );
        let rename = ask(
            &mut s,
            "textDocument/rename",
            &main.0,
            &main.1,
            "Find",
            vec![("newName".into(), "Lookup".into())],
        );
        let taken = ask(
            &mut s,
            "textDocument/rename",
            &main.0,
            &main.1,
            "Find",
            vec![("newName".into(), "Label".into())],
        );
        let (_, messages) = s.finish();
        // The file checks as part of its project: `Order` and `Find` are known.
        let first = diagnostics(&messages)[0];
        assert_eq!(
            first.get("params").get("diagnostics").as_array().len(),
            0,
            "{}",
            first.to_json()
        );
        assert_eq!(
            result(&messages, def).get("uri").as_str(),
            Some(find.0.as_str())
        );
        assert_eq!(
            result(&messages, def)
                .get("range")
                .get("start")
                .get("line")
                .as_u32(),
            Some(3)
        );
        let uris: Vec<&str> = result(&messages, refs)
            .as_array()
            .iter()
            .map(|l| l.get("uri").as_str().unwrap())
            .collect();
        assert_eq!(uris, [main.0.as_str(), find.0.as_str(), more.0.as_str()]);
        assert!(
            result(&messages, hover)
                .to_json()
                .contains("Order Find(string id)"),
            "{}",
            result(&messages, hover).to_json()
        );
        // A rename is one edit in each of the three files, or nothing.
        let changes = result(&messages, rename).get("changes");
        for (uri, text) in &files {
            let edits = changes.get(uri).as_array();
            assert_eq!(edits.len(), 1, "{uri}");
            assert!(apply(text, edits).contains("Lookup("), "{uri}");
        }
        let refused = messages
            .iter()
            .find(|m| m.get("id").as_u32() == Some(taken))
            .unwrap();
        assert!(
            refused.get("error").get("message").as_str().is_some(),
            "{}",
            refused.to_json()
        );
    }

    fn result(messages: &[Value], id: u32) -> &Value {
        let m = messages
            .iter()
            .find(|m| m.get("id").as_u32() == Some(id))
            .unwrap_or_else(|| panic!("no answer to request {id}"));
        assert!(
            m.get("error").is_null(),
            "request {id} failed: {}",
            m.to_json()
        );
        m.get("result")
    }

    fn diagnostics(messages: &[Value]) -> Vec<&Value> {
        messages
            .iter()
            .filter(|m| m.get("method").as_str() == Some("textDocument/publishDiagnostics"))
            .collect()
    }

    fn apply(text: &str, edits: &[Value]) -> String {
        let lines = Text::new(text);
        let mut spans: Vec<(usize, usize, &str)> = edits
            .iter()
            .map(|e| {
                let r = e.get("range");
                (
                    lines.offset(r.get("start")).unwrap() as usize,
                    lines.offset(r.get("end")).unwrap() as usize,
                    e.get("newText").as_str().unwrap(),
                )
            })
            .collect();
        spans.sort_by_key(|s| std::cmp::Reverse(s.0));
        let mut out = text.to_string();
        for (from, to, new) in spans {
            out.replace_range(from..to, new);
        }
        out
    }

    /// Decision 0113: SQL is held to the project's migrations as they are now, and to those
    /// before them while the newest is wrong.
    #[test]
    fn a_new_migration_is_seen_without_starting_again() {
        let root = std::env::temp_dir().join(format!("cairn-lsp-db-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("db")).unwrap();
        let root = std::fs::canonicalize(&root).unwrap();
        let write = |path: &str, text: &str| std::fs::write(root.join(path), text).unwrap();
        write(
            "cairn.toml",
            "[package]\nname = \"shop\"\n\n[database]\ndialect = \"sqlite\"\nfile = \"a.db\"\n",
        );
        write(
            "db/0001-a.sql",
            "create table users (id integer primary key) strict;\n",
        );
        let main = "using Std.Db;\nuses Db;\n\nrecord User(long Id, string? Nick);\n\nlet db = (await Db.Open())?;\nlet _ = await db.Query<User>(\"select id, nick from users\");\n";
        write("src/main.crn", main);
        let uri = path_uri(&root.join("src/main.crn"));
        let mut server = Server::default();
        let mut said = || {
            let out = server.set_text(&uri, main.to_string());
            out.iter().map(Value::to_json).collect::<String>()
        };
        assert!(said().contains("has no column `nick`"));
        write(
            "db/0002-b.sql",
            "alter table users add column nick integer;\n",
        );
        assert!(said().contains("User.Nick"));
        write("db/0002-b.sql", "alter table users add colum nick;\n");
        assert!(said().contains("User.Nick"));
        write("db/0002-b.sql", "alter table users add column nick text;\n");
        assert!(said().contains("\"diagnostics\":[]"));
        std::fs::remove_dir_all(&root).ok();
    }

    /// Decision 0124: a file opened while its project can't be read is told that, not of
    /// mistakes it would have on its own, and is checked once the project can be.
    #[test]
    fn a_file_whose_project_cant_be_read_is_told_so() {
        let root = std::env::temp_dir().join(format!("cairn-lsp-unread-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        let root = std::fs::canonicalize(&root).unwrap();
        let write = |path: &str, text: &str| std::fs::write(root.join(path), text).unwrap();
        write("cairn.toml", "[package]\nname = shop\n");
        write("src/names.crn", "public string Greeting() => \"hello\";\n");
        let main = "Console.Print(Greeting());\n";
        write("src/main.crn", main);
        let uri = path_uri(&root.join("src/main.crn"));
        let mut server = Server::default();
        let mut said = || {
            let out = server.set_text(&uri, main.to_string());
            out.iter().map(Value::to_json).collect::<String>()
        };
        let first = said();
        assert_eq!(first.matches("\"code\"").count(), 1, "{first}");
        assert!(
            first.contains("C0315") && first.contains("cairn.toml"),
            "{first}"
        );
        assert!(!first.contains("Greeting"), "{first}");
        write("cairn.toml", "[package]\nname = \"shop\"\n");
        assert!(said().contains("\"diagnostics\":[]"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn it_says_what_it_can_do_and_stops_when_told() {
        let (code, messages) = Session::new().finish();
        assert_eq!(code, 0);
        let caps = result(&messages, 1).get("capabilities");
        assert_eq!(caps.get("hoverProvider").as_bool(), Some(true));
        assert_eq!(caps.get("textDocumentSync").get("change").as_u32(), Some(1));
        assert_eq!(
            caps.get("renameProvider").get("prepareProvider").as_bool(),
            Some(true)
        );
        assert_eq!(
            result(&messages, 1).get("serverInfo").get("name").as_str(),
            Some("cairn")
        );
        // `shutdown` is answered with null.
        assert!(result(&messages, 2).is_null());
    }

    #[test]
    fn an_error_is_shown_with_its_fix_as_the_milestone_asks() {
        // "An editor shows a type error with its fix, and hover shows a type."
        let text = "int? Find(List<int> xs) {\n    return null;\n}\nlet n: int = \"three\";\n";
        let mut s = Session::new();
        s.open(text);
        let action = s.request(
            "textDocument/codeAction",
            obj([
                ("textDocument", obj([("uri", URI.into())])),
                (
                    "range",
                    obj([
                        (
                            "start",
                            obj([("line", 1u32.into()), ("character", 11u32.into())]),
                        ),
                        (
                            "end",
                            obj([("line", 1u32.into()), ("character", 15u32.into())]),
                        ),
                    ]),
                ),
                ("context", obj([("diagnostics", Vec::new().into())])),
            ]),
        );
        let hover = s.at("textDocument/hover", text, "xs)", 0, Vec::new());
        let (_, messages) = s.finish();

        let published = diagnostics(&messages);
        assert_eq!(published.len(), 1);
        let diags = published[0].get("params").get("diagnostics").as_array();
        assert_eq!(diags.len(), 2);
        assert_eq!(diags[0].get("code").as_str(), Some("C0113"));
        assert_eq!(diags[0].get("severity").as_u32(), Some(1));
        assert_eq!(diags[0].get("source").as_str(), Some("cairn"));
        assert_eq!(
            diags[0].get("range").to_json(),
            r#"{"start":{"line":1,"character":11},"end":{"line":1,"character":15}}"#
        );
        // The type error, with what `cairn check` puts under the line.
        assert_eq!(diags[1].get("code").as_str(), Some("C0204"));
        assert_eq!(
            diags[1].get("message").as_str(),
            Some("expected `int`, found `string` (this is `string`)")
        );

        let actions = result(&messages, action).as_array();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].get("title").as_str(), Some("Use `None`"));
        assert_eq!(actions[0].get("kind").as_str(), Some("quickfix"));
        let edits = actions[0].get("edit").get("changes").get(URI).as_array();
        assert!(apply(text, edits).contains("return None;"));

        let h = result(&messages, hover);
        assert_eq!(
            h.get("contents").get("value").as_str(),
            Some("```cairn\nList<int> xs\n```\n\nA parameter.")
        );
    }

    #[test]
    fn changing_a_file_changes_its_diagnostics_and_closing_clears_them() {
        let mut s = Session::new();
        s.open("let x: int = 1;\n");
        s.notify(
            "textDocument/didChange",
            obj([
                (
                    "textDocument",
                    obj([("uri", URI.into()), ("version", 2u32.into())]),
                ),
                (
                    "contentChanges",
                    vec![obj([("text", "let x: int = true;\n".into())])].into(),
                ),
            ]),
        );
        s.notify(
            "textDocument/didClose",
            obj([("textDocument", obj([("uri", URI.into())]))]),
        );
        let hover = s.at("textDocument/hover", "let x", "x", 0, Vec::new());
        let (_, messages) = s.finish();
        let counts: Vec<usize> = diagnostics(&messages)
            .iter()
            .map(|m| m.get("params").get("diagnostics").as_array().len())
            .collect();
        assert_eq!(counts, [0, 1, 0]);
        // A closed file can't be asked about.
        let answer = messages
            .iter()
            .find(|m| m.get("id").as_u32() == Some(hover))
            .unwrap();
        assert_eq!(answer.get("error").get("code").to_json(), "-32602");
    }

    #[test]
    fn positions_count_utf16_units_as_editors_do() {
        // `é` is one unit and two bytes; `😀` is two units and four bytes.
        let text = "let s = \"é😀\"; let wrong: int = s;\n";
        let mut s = Session::new();
        s.open(text);
        let hover = s.request(
            "textDocument/hover",
            obj([
                ("textDocument", obj([("uri", URI.into())])),
                (
                    "position",
                    obj([("line", 0u32.into()), ("character", 32u32.into())]),
                ),
            ]),
        );
        let (_, messages) = s.finish();
        // In bytes the `s` is at 35; in an editor's columns it's at 32.
        let d = &diagnostics(&messages)[0]
            .get("params")
            .get("diagnostics")
            .as_array()[0];
        assert_eq!(
            d.get("range").to_json(),
            r#"{"start":{"line":0,"character":32},"end":{"line":0,"character":33}}"#
        );
        assert_eq!(
            result(&messages, hover)
                .get("contents")
                .get("value")
                .as_str(),
            Some("```cairn\nlet s: string\n```")
        );
        // And back: every position turns into the offset it came from.
        let lines = Text::new(text);
        for (offset, _) in text.char_indices() {
            assert_eq!(
                lines.offset(&lines.position(offset as u32)),
                Some(offset as u32)
            );
        }
        // Past the end of a line is the end of that line; past the file is its end.
        let far = |line: u32, character: u32| {
            lines.offset(&obj([
                ("line", line.into()),
                ("character", character.into()),
            ]))
        };
        assert_eq!(far(0, 999), Some(text.len() as u32 - 1));
        assert_eq!(far(99, 0), Some(text.len() as u32));
    }

    const PROGRAM: &str = "record Cell(int Row, int Col);\n\n/// Twice the number.\nint Double(int n) => n * 2;\n\nlet cell = Cell(1, 2);\nvar total = Double(cell.Row);\ntotal += cell.Col;\nConsole.Print(total);\n";

    #[test]
    fn it_finds_definitions_references_and_renames() {
        let mut s = Session::new();
        s.open(PROGRAM);
        let def = s.at(
            "textDocument/definition",
            PROGRAM,
            "Double(cell",
            2,
            Vec::new(),
        );
        let refs = s.at(
            "textDocument/references",
            PROGRAM,
            "total +=",
            0,
            vec![(
                "context".to_string(),
                obj([("includeDeclaration", true.into())]),
            )],
        );
        let prepare = s.at(
            "textDocument/prepareRename",
            PROGRAM,
            "Row);",
            1,
            Vec::new(),
        );
        let rename = s.at(
            "textDocument/rename",
            PROGRAM,
            "Row);",
            1,
            vec![("newName".to_string(), "Line".into())],
        );
        let bad = s.at(
            "textDocument/rename",
            PROGRAM,
            "Row);",
            1,
            vec![("newName".to_string(), "match".into())],
        );
        let nothing = s.at(
            "textDocument/prepareRename",
            PROGRAM,
            "Console",
            1,
            Vec::new(),
        );
        let (_, messages) = s.finish();

        assert_eq!(result(&messages, def).get("uri").as_str(), Some(URI));
        assert_eq!(
            result(&messages, def).get("range").get("start").to_json(),
            r#"{"line":3,"character":4}"#
        );
        let lines: Vec<u32> = result(&messages, refs)
            .as_array()
            .iter()
            .map(|l| l.get("range").get("start").get("line").as_u32().unwrap())
            .collect();
        assert_eq!(lines, [6, 7, 8]);
        assert_eq!(
            result(&messages, prepare).get("start").to_json(),
            r#"{"line":6,"character":24}"#
        );
        let renamed = apply(
            PROGRAM,
            result(&messages, rename).get("changes").get(URI).as_array(),
        );
        assert!(
            renamed.starts_with("record Cell(int Line, int Col);")
                && renamed.contains("Double(cell.Line)")
        );
        let refused = messages
            .iter()
            .find(|m| m.get("id").as_u32() == Some(bad))
            .unwrap();
        assert_eq!(
            refused.get("error").get("message").as_str(),
            Some("`match` is a word the language uses")
        );
        assert!(result(&messages, nothing).is_null());
    }

    #[test]
    fn it_completes_formats_and_outlines() {
        let mut s = Session::new();
        s.open(PROGRAM);
        let members = s.at(
            "textDocument/completion",
            PROGRAM,
            "cell.Row",
            5,
            Vec::new(),
        );
        let names = s.at("textDocument/completion", PROGRAM, "Console", 0, Vec::new());
        let outline = s.request(
            "textDocument/documentSymbol",
            obj([("textDocument", obj([("uri", URI.into())]))]),
        );
        let tidy = s.request(
            "textDocument/formatting",
            obj([
                ("textDocument", obj([("uri", URI.into())])),
                ("options", obj([])),
            ]),
        );
        let messy = "let  x=1;\nConsole.Print( x );\n";
        s.notify(
            "textDocument/didChange",
            obj([
                ("textDocument", obj([("uri", URI.into())])),
                ("contentChanges", vec![obj([("text", messy.into())])].into()),
            ]),
        );
        let format = s.request(
            "textDocument/formatting",
            obj([
                ("textDocument", obj([("uri", URI.into())])),
                ("options", obj([])),
            ]),
        );
        let (_, messages) = s.finish();

        let labels = |id: u32| -> Vec<String> {
            result(&messages, id)
                .as_array()
                .iter()
                .map(|c| c.get("label").as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(labels(members), ["Row", "Col"]);
        assert_eq!(
            result(&messages, members).as_array()[0]
                .get("kind")
                .as_u32(),
            Some(5)
        );
        let in_scope = labels(names);
        assert_eq!(&in_scope[..2], ["total", "cell"]);
        assert!(
            in_scope.contains(&"Double".to_string()) && in_scope.contains(&"foreach".to_string())
        );

        let symbols = result(&messages, outline).as_array();
        let top: Vec<(&str, u32)> = symbols
            .iter()
            .map(|s| {
                (
                    s.get("name").as_str().unwrap(),
                    s.get("kind").as_u32().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            top,
            [("Cell", 23), ("Double", 12), ("cell", 13), ("total", 13)]
        );
        assert_eq!(symbols[0].get("children").as_array().len(), 2);

        assert_eq!(result(&messages, tidy).as_array().len(), 0);
        assert_eq!(
            apply(messy, result(&messages, format).as_array()),
            "let x = 1;\nConsole.Print(x);\n"
        );
    }

    #[test]
    fn what_it_cannot_do_is_refused_without_stopping() {
        let mut s = Session::new();
        let unknown = s.request(
            "textDocument/semanticTokens/full",
            obj([("textDocument", obj([("uri", URI.into())]))]),
        );
        s.notify("$/setTrace", obj([("value", "off".into())]));
        s.notify("workspace/didChangeConfiguration", obj([]));
        // Not JSON at all: answered with an error, and the session goes on.
        s.sent.extend(b"Content-Length: 5\r\n\r\n{oops");
        let closed = s.request(
            "textDocument/hover",
            obj([
                ("textDocument", obj([("uri", "file:///other.crn".into())])),
                (
                    "position",
                    obj([("line", 0u32.into()), ("character", 0u32.into())]),
                ),
            ]),
        );
        let (code, messages) = s.finish();
        assert_eq!(code, 0);
        let error_of = |id: u32| {
            messages
                .iter()
                .find(|m| m.get("id").as_u32() == Some(id))
                .unwrap()
                .get("error")
                .get("code")
                .to_json()
        };
        assert_eq!(error_of(unknown), "-32601");
        assert_eq!(error_of(closed), "-32602");
        assert!(messages
            .iter()
            .any(|m| m.get("id").is_null() && m.get("error").get("code").to_json() == "-32700"));
    }

    #[test]
    fn the_order_of_the_conversation_is_kept() {
        // Before `initialize`, requests are refused; without `shutdown`, leaving is an error.
        let mut early = Session {
            sent: Vec::new(),
            next_id: 1,
        };
        let hover = early.request("textDocument/hover", obj([]));
        early.notify("exit", Value::Null);
        let (code, messages) = early.run();
        assert_eq!(code, 1);
        assert_eq!(
            messages
                .iter()
                .find(|m| m.get("id").as_u32() == Some(hover))
                .unwrap()
                .get("error")
                .get("code")
                .to_json(),
            "-32002"
        );
        // The editor going away without a word ends the server too.
        let gone = Session::new();
        assert_eq!(gone.run().0, 1);
    }

    #[test]
    fn what_the_first_review_found_stays_fixed() {
        let mut s = Session::new();
        // A second `initialize` is refused.
        let again = s.request("initialize", obj([("capabilities", obj([]))]));
        // An answer to something the server never asked is let pass, null result and all.
        s.send(obj([
            ("jsonrpc", "2.0".into()),
            ("id", 99u32.into()),
            ("result", Value::Null),
        ]));
        // Messages in an array aren't taken.
        s.sent.extend(b"Content-Length: 2\r\n\r\n[]");
        let text = "int? F() {\n    return null;\n}\n";
        s.open(text);
        // A change to part of the document is refused out loud, not applied wrongly.
        s.notify(
            "textDocument/didChange",
            obj([
                ("textDocument", obj([("uri", URI.into())])),
                (
                    "contentChanges",
                    vec![obj([
                        (
                            "range",
                            obj([
                                (
                                    "start",
                                    obj([("line", 0u32.into()), ("character", 0u32.into())]),
                                ),
                                (
                                    "end",
                                    obj([("line", 0u32.into()), ("character", 0u32.into())]),
                                ),
                            ]),
                        ),
                        ("text", "x".into()),
                    ])]
                    .into(),
                ),
            ]),
        );
        let range = obj([
            (
                "start",
                obj([("line", 1u32.into()), ("character", 11u32.into())]),
            ),
            (
                "end",
                obj([("line", 1u32.into()), ("character", 15u32.into())]),
            ),
        ]);
        let action = |s: &mut Session, only: &str| {
            s.request(
                "textDocument/codeAction",
                obj([
                    ("textDocument", obj([("uri", URI.into())])),
                    ("range", range.clone()),
                    (
                        "context",
                        obj([
                            ("diagnostics", Vec::new().into()),
                            ("only", vec![only.into()].into()),
                        ]),
                    ),
                ]),
            )
        };
        let fixes = action(&mut s, "quickfix");
        let other = action(&mut s, "source.organizeImports");
        let (code, messages) = s.finish();
        assert_eq!(code, 0);
        let error_of = |id: u32| {
            messages
                .iter()
                .find(|m| m.get("id").as_u32() == Some(id))
                .unwrap()
                .get("error")
                .get("code")
                .to_json()
        };
        assert_eq!(error_of(again), "-32600");
        assert!(!messages.iter().any(|m| m.get("id").as_u32() == Some(99)));
        assert!(messages.iter().any(|m| m.get("id").is_null()
            && m.get("error").get("message").as_str()
                == Some("messages have to be sent one at a time")));
        let logged: Vec<_> = messages
            .iter()
            .filter(|m| m.get("method").as_str() == Some("window/logMessage"))
            .collect();
        assert_eq!(logged.len(), 1);
        assert!(logged[0]
            .get("params")
            .get("message")
            .as_str()
            .unwrap()
            .contains("takes whole documents"));
        // The text is still what was opened: the fix is still there to offer.
        assert_eq!(result(&messages, fixes).as_array().len(), 1);
        assert_eq!(result(&messages, other).as_array().len(), 0);
    }

    #[test]
    fn every_kind_of_line_ending_is_a_line_ending() {
        for ending in ["\n", "\r\n", "\r"] {
            let text = format!("let a = 1;{ending}let b: int = \"x\";{ending}");
            let lines = Text::new(&text);
            let at = text.find("\"x\"").unwrap() as u32;
            assert_eq!(
                lines.position(at).to_json(),
                r#"{"line":1,"character":13}"#,
                "{ending:?}"
            );
            // Past the end of the first line is its end, before whatever ends it.
            let far = obj([("line", 0u32.into()), ("character", 99u32.into())]);
            assert_eq!(lines.offset(&far), Some(10), "{ending:?}");
        }
    }

    #[test]
    fn an_editor_that_shows_only_plain_text_gets_plain_text() {
        // What Emacs says when it has no Markdown mode: plain text is all it shows.
        let mut s = Session {
            sent: Vec::new(),
            next_id: 1,
        };
        s.request(
            "initialize",
            obj([(
                "capabilities",
                obj([(
                    "textDocument",
                    obj([(
                        "hover",
                        obj([("contentFormat", vec!["plaintext".into()].into())]),
                    )]),
                )]),
            )]),
        );
        s.open(PROGRAM);
        let hover = s.at("textDocument/hover", PROGRAM, "Double(cell", 2, Vec::new());
        let (_, messages) = s.finish();
        let contents = result(&messages, hover).get("contents");
        assert_eq!(contents.get("kind").as_str(), Some("plaintext"));
        assert_eq!(
            contents.get("value").as_str(),
            Some("int Double(int n)\n\nTwice the number.")
        );
    }

    #[test]
    fn endless_headers_and_oversized_messages_are_skipped() {
        // [M1] A header line that never ends was kept whole, and a body over the limit
        // was left in the input to be read as the next message's headers.
        let ping = br#"{"jsonrpc":"2.0","id":5,"method":"shutdown"}"#;
        let framed = |body: &[u8]| {
            let mut m = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
            m.extend_from_slice(body);
            m
        };
        let mut input = vec![b'h'; 3 * MAX_HEADER_BYTES as usize];
        input.extend_from_slice(b"\r\n");
        input.extend(framed(&vec![b' '; MAX_MESSAGE_BYTES + 1]));
        input.extend(framed(ping));
        let mut out = Vec::new();
        serve(&mut &input[..], &mut out).unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains("longer than 16 MB"), "{out}");
        assert!(out.contains(r#""id":5"#), "{out}");
    }
}
