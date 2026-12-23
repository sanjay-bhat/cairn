//! `Log.Info($"...")` compiled (decision 0073). Each call is an event in the module's
//! `cairn.logs` section, one line of JSON each: its level, its template, its attributes'
//! names and how each crosses (the descriptors `externs.rs` writes), its logger and its
//! place. A call asks the loader first whether the event is on (`cairn.log_on`), and only
//! then works out its values, once each, builds the message from them and hands the loader
//! the event's number, the message, the values in the plain form and the error, if any
//! (`cairn.log`). So a level that is off costs one call and evaluates nothing.

use super::externs::json_str;
use super::runtime::Import;
use super::{FnGen, Gen, R};
use crate::check::log::attribute_name;
use crate::check::ty::Ty;
use crate::diag::Span;
use crate::syntax::ast::{Arg, ExprKind, Lit, StrSegment};
use wasm_encoder::{BlockType, Instruction as I, ValType};

/// The name of the section.
pub const LOGS: &str = "cairn.logs";

/// One `Log` call, as the loader reads it.
pub(super) struct LogEvent {
    level: &'static str,
    template: String,
    /// Each attribute's name and descriptor.
    attrs: Vec<(String, String)>,
    error: Option<String>,
    logger: String,
    file: String,
    line: u32,
    /// A `Log.With`, whose attributes go on the records that follow (decision 0087).
    with: bool,
}

impl Gen<'_> {
    /// The section's lines: one an event, then the records and enums they name.
    pub(super) fn logs_lines(&self) -> Vec<String> {
        // A program that never logs has no section, unless `[log] crumbs` is set: the
        // trail's length travels in the section's last line, and a program's requests out
        // leave crumbs whether or not it logs (milestone 7's review: `crumbs = 0` was
        // ignored there).
        if self.logs.is_empty() && self.log_crumbs.is_none() {
            return Vec::new();
        }
        let mut lines: Vec<String> = self
            .logs
            .iter()
            .map(|e| {
                let attrs: Vec<String> = e
                    .attrs
                    .iter()
                    .map(|(n, d)| format!("[{},{d}]", json_str(n)))
                    .collect();
                if e.with {
                    return format!(
                        "{{\"with\":true,\"attrs\":[{}],\"logger\":{},\"file\":{},\"line\":{}}}",
                        attrs.join(","),
                        json_str(&e.logger),
                        json_str(&e.file),
                        e.line
                    );
                }
                format!(
                    "{{\"level\":{},\"event\":{},\"attrs\":[{}],\"error\":{},\"logger\":{},\"file\":{},\"line\":{}}}",
                    json_str(e.level),
                    json_str(&e.template),
                    attrs.join(","),
                    e.error.as_deref().unwrap_or("null"),
                    json_str(&e.logger),
                    json_str(&e.file),
                    e.line
                )
            })
            .collect();
        let types: Vec<String> = self
            .log_types
            .iter()
            .map(|(n, d)| format!("{}:{d}", json_str(n)))
            .collect();
        // The last line: the types, and the package the records are from.
        let package = match &self.package {
            Some((name, version)) if !version.is_empty() => {
                format!(
                    ",\"service\":{},\"version\":{}",
                    json_str(name),
                    json_str(version)
                )
            }
            Some((name, _)) => format!(",\"service\":{}", json_str(name)),
            None => String::new(),
        };
        let crumbs = self
            .log_crumbs
            .map_or(String::new(), |n| format!(",\"crumbs\":{n}"));
        lines.push(format!(
            "{{\"types\":{{{}}}{package}{crumbs}}}",
            types.join(",")
        ));
        lines
    }

    /// The file and line `span` is at, as the table of lines names them.
    fn log_place(&self, span: Span) -> (String, u32) {
        let project = self.names.is_some();
        let (file, local) = if project {
            let f = span.file();
            (f, span.start - crate::diag::file_base(f))
        } else {
            (0, span.start)
        };
        let Some(source) = self.sources.get(file) else {
            return (String::new(), 0);
        };
        let name = if project {
            source.name.clone()
        } else {
            std::path::Path::new(&source.name)
                .file_name()
                .map_or(source.name.clone(), |n| n.to_string_lossy().into_owned())
        };
        let (line, _) = source.line_col(local.min(source.text.len() as u32));
        (name, line as u32)
    }

    /// The logger a record carries: the namespace of the file the call is in, from its
    /// folders (`src/billing/charge.crn` is `Acme.Billing`). A program of one file has
    /// none, and its records say `main`.
    fn log_logger(&self, span: Span) -> String {
        if self.names.is_none() {
            return "main".to_string();
        }
        let Some(source) = self.sources.get(span.file()) else {
            return self.root.clone();
        };
        let path = std::path::Path::new(&source.name);
        let folders: Vec<String> = path
            .parent()
            .into_iter()
            .flat_map(|p| p.components())
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .skip_while(|c| c != "src" && c != "tests")
            .skip(1)
            .map(|c| crate::project::pascal(&c))
            .collect();
        std::iter::once(self.root.clone())
            .chain(folders)
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(".")
    }

    /// How a value of `t` goes to the loader: its descriptor, or, for what can't cross as a
    /// value (a class, an interface's value), `None`, and it goes as its printed text.
    fn log_desc(&mut self, t: &Ty) -> Option<String> {
        let mut types = std::mem::take(&mut self.log_types);
        let d = self.js_desc(t, &mut types).ok();
        self.log_types = types;
        d
    }
}

impl FnGen<'_, '_> {
    /// `Log.Info(message, error: e)`, which the checker has held to a template written at the
    /// call whose values are names.
    pub(super) fn log_call(&mut self, level: &str, args: &[Arg], span: Span) -> R<Ty> {
        let level: &'static str = match level {
            "Debug" => "DEBUG",
            "Info" => "INFO",
            "Warn" => "WARN",
            _ => "ERROR",
        };
        // A release build leaves out what is below `[log] release` (decision 0087): no
        // event, no crumb, nothing worked out.
        if let Some(from) = &self.m.log_release {
            let rank = |l: &str| {
                ["DEBUG", "INFO", "WARN", "ERROR"]
                    .iter()
                    .position(|x| x.eq_ignore_ascii_case(l))
            };
            if rank(level) < rank(from) {
                return Ok(Ty::Void);
            }
        }
        let Some(ExprKind::Lit(Lit::Str(segments))) = args
            .iter()
            .find(|a| a.name.is_none())
            .map(|a| &a.value.kind)
        else {
            // The checker refuses this first (C0296): a program that gets here is a bug.
            return self.unsupported("a log message that isn't written at the call", 4, span);
        };
        let error = args
            .iter()
            .find(|a| a.name.as_ref().is_some_and(|n| n.name == "error"));
        let (file, line) = self.m.log_place(span);
        let logger = self.m.log_logger(span);
        let k = self.m.logs.len() as i32;
        self.m.logs.push(LogEvent {
            level,
            template: String::new(),
            attrs: Vec::new(),
            error: None,
            logger,
            file,
            line,
            with: false,
        });

        self.emit(I::I32Const(k));
        self.import(Import::LogOn);
        self.emit(I::If(BlockType::Empty));
        // Each value once, into a local.
        let mut held = Vec::new();
        let mut template = String::new();
        for seg in segments {
            match seg {
                StrSegment::Text(s) => template.push_str(&s.replace('{', "{{").replace('}', "}}")),
                StrSegment::Half(_) => template.push('\u{fffd}'),
                StrSegment::Expr { expr, format } => {
                    let t = self.expr(expr)?;
                    if t == Ty::Never {
                        self.emit(I::End);
                        return Ok(Ty::Never);
                    }
                    let name = attribute_name(expr).unwrap_or_else(|| "value".to_string());
                    template.push_str(&format!("{{{name}}}"));
                    let local = match self.vt(&t) {
                        Some(vt) => {
                            let l = self.new_local(vt);
                            self.emit(I::LocalSet(l));
                            Some(l)
                        }
                        None => None,
                    };
                    held.push((name, t, local, format.clone(), expr.span));
                }
            }
        }
        // The message, from the values held.
        let message = self.new_local(ValType::EXTERNREF);
        let mut first = true;
        let mut h = 0;
        for seg in segments {
            match seg {
                StrSegment::Text(s) => self.string_const(s),
                StrSegment::Half(u) => {
                    self.emit(I::I32Const(i32::from(*u)));
                    self.import(Import::FromCharCode);
                }
                StrSegment::Expr { .. } => {
                    let (_, t, local, format, at) = held[h].clone();
                    h += 1;
                    match local {
                        Some(l) => {
                            self.emit(I::LocalGet(l));
                            match &format {
                                Some(spec) => self.format(&t, spec, at)?,
                                None => self.stringify(&t, at)?,
                            }
                        }
                        None => self.string_const("()"),
                    }
                }
            }
            if !first {
                self.import(Import::Concat);
            }
            first = false;
        }
        if first {
            self.string_const("");
        }
        self.emit(I::LocalSet(message));
        // The values, in the plain form, or as text where they can't cross.
        let values = self.new_local(ValType::EXTERNREF);
        self.emit(I::I32Const(held.len() as i32));
        self.import(Import::JsArrayOf);
        self.emit(I::LocalSet(values));
        let mut attrs = Vec::new();
        for (i, (name, t, local, _, at)) in held.iter().enumerate() {
            self.emit(I::LocalGet(values));
            self.emit(I::I32Const(i as i32));
            let desc = match local {
                Some(l) => {
                    self.emit(I::LocalGet(*l));
                    match self.m.log_desc(t) {
                        Some(d) => {
                            self.plain_out(t);
                            d
                        }
                        None => {
                            self.stringify(t, *at)?;
                            "\"string\"".to_string()
                        }
                    }
                }
                None => {
                    self.import(Import::JsUndefined);
                    "\"void\"".to_string()
                }
            };
            self.import(Import::JsSet);
            attrs.push((name.clone(), desc));
        }
        // The error, or nothing: its printed text, and its value in the plain form, which
        // says what kind of error it is.
        let err = self.new_local(ValType::EXTERNREF);
        let mut error_desc = None;
        match error {
            Some(a) => {
                let t = self.expr(&a.value)?;
                if t == Ty::Never {
                    self.emit(I::End);
                    return Ok(Ty::Never);
                }
                let held = self.vt(&t).map(|vt| {
                    let l = self.new_local(vt);
                    self.emit(I::LocalSet(l));
                    l
                });
                self.emit(I::I32Const(2));
                self.import(Import::JsArrayOf);
                self.emit(I::LocalSet(err));
                self.emit(I::LocalGet(err));
                self.emit(I::I32Const(0));
                match held {
                    Some(l) => {
                        self.emit(I::LocalGet(l));
                        self.stringify(&t, a.value.span)?;
                    }
                    None => self.string_const("()"),
                }
                self.import(Import::JsSet);
                self.emit(I::LocalGet(err));
                self.emit(I::I32Const(1));
                match (held, self.m.log_desc(&t)) {
                    (Some(l), Some(d)) => {
                        self.emit(I::LocalGet(l));
                        self.plain_out(&t);
                        error_desc = Some(d);
                    }
                    _ => {
                        self.import(Import::JsUndefined);
                        error_desc = Some("\"void\"".to_string());
                    }
                }
                self.import(Import::JsSet);
            }
            None => {
                self.import(Import::JsUndefined);
                self.emit(I::LocalSet(err));
            }
        }
        self.emit(I::I32Const(k));
        self.emit(I::LocalGet(message));
        self.emit(I::LocalGet(values));
        self.emit(I::LocalGet(err));
        self.import(Import::LogRecord);
        self.emit(I::End);
        let e = &mut self.m.logs[k as usize];
        e.template = template;
        e.attrs = attrs;
        e.error = error_desc;
        Ok(Ty::Void)
    }

    /// `Log.With(order.Id, customerId)` (decision 0087), which the checker has held to one
    /// of the function's own statements whose values are names: the task's attributes are
    /// marked the first time, so every way out of the function puts them back
    /// (`close_with`), and these are added.
    pub(super) fn log_with(&mut self, args: &[Arg], span: Span) -> R<Ty> {
        let (file, line) = self.m.log_place(span);
        let logger = self.m.log_logger(span);
        let k = self.m.logs.len() as i32;
        self.m.logs.push(LogEvent {
            level: "WITH",
            template: String::new(),
            attrs: Vec::new(),
            error: None,
            logger,
            file,
            line,
            with: true,
        });
        let mark = match self.with_mark {
            Some(l) => l,
            None => {
                let l = self.new_local(ValType::I32);
                self.with_mark = Some(l);
                l
            }
        };
        self.emit(I::LocalGet(mark));
        self.emit(I::I32Eqz);
        self.emit(I::If(BlockType::Empty));
        self.import(Import::LogMark);
        self.emit(I::I32Const(1));
        self.emit(I::I32Add);
        self.emit(I::LocalSet(mark));
        self.emit(I::End);
        let values = self.new_local(ValType::EXTERNREF);
        self.emit(I::I32Const(args.len() as i32));
        self.import(Import::JsArrayOf);
        self.emit(I::LocalSet(values));
        let mut attrs = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let name = attribute_name(&a.value).unwrap_or_else(|| "value".to_string());
            let t = self.expr(&a.value)?;
            if t == Ty::Never {
                return Ok(Ty::Never);
            }
            let local = self.vt(&t).map(|vt| {
                let l = self.new_local(vt);
                self.emit(I::LocalSet(l));
                l
            });
            self.emit(I::LocalGet(values));
            self.emit(I::I32Const(i as i32));
            let desc = match local {
                Some(l) => {
                    self.emit(I::LocalGet(l));
                    match self.m.log_desc(&t) {
                        Some(d) => {
                            self.plain_out(&t);
                            d
                        }
                        None => {
                            self.stringify(&t, a.value.span)?;
                            "\"string\"".to_string()
                        }
                    }
                }
                None => {
                    self.import(Import::JsUndefined);
                    "\"void\"".to_string()
                }
            };
            self.import(Import::JsSet);
            attrs.push((name, desc));
        }
        self.emit(I::I32Const(k));
        self.emit(I::LocalGet(values));
        self.import(Import::LogWith);
        self.m.logs[k as usize].attrs = attrs;
        Ok(Ty::Void)
    }

    /// On a way out of a function that has run a `Log.With`: the task's attributes as they
    /// were before it.
    pub(super) fn close_with(&mut self) {
        let Some(mark) = self.with_mark else {
            return;
        };
        self.emit(I::LocalGet(mark));
        self.emit(I::If(BlockType::Empty));
        self.emit(I::LocalGet(mark));
        self.emit(I::I32Const(1));
        self.emit(I::I32Sub);
        self.import(Import::LogUnwith);
        self.emit(I::End);
    }
}
