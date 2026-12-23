//! `Log.Info($"charging {order.Id} for {cents}")` (decision 0073): one structured logger,
//! whose message is a template the compiler checks.
//!
//! `Log` is a standard module, as `Console` is, and uses nothing: records are written and
//! never read back. Its levels are `Debug`, `Info`, `Warn` and `Error`. The message is a
//! string written at the call, a literal or `$"..."`, so that every record of one kind has
//! one template (C0296), and each value in it is a name or a chain of members, which names
//! the attribute it becomes (C0297): `{order.Id}` is `order.id`. `error:` takes any value
//! that can be printed. The code generator writes the template and the attributes into the
//! module's `cairn.logs` section.

use super::ty::Ty;
use super::Checker;
use crate::diag::{Diagnostic, Edit, Span};
use crate::syntax::ast::{Arg, Expr, ExprKind, Ident, Lit, StrSegment};
use crate::syntax::walk;

pub const LEVELS: &[&str] = &["Debug", "Info", "Warn", "Error"];

/// `Log`'s members: the levels, and `With` (decision 0087).
const MEMBERS: &[&str] = &["Debug", "Info", "Warn", "Error", "With"];

/// Whether `e` names its value: `cents`, `order.Id`, `this.Total`.
pub fn names_itself(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Name(_) => true,
        ExprKind::Field { base, .. } => matches!(base.kind, ExprKind::This) || names_itself(base),
        _ => false,
    }
}

/// The attribute a value in a template becomes: its names in snake case, joined by dots
/// (`order.CustomerId` is `order.customer_id`), as OpenTelemetry's conventions write them.
/// `this` adds nothing: `this.Total` is `total`.
pub fn attribute_name(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Name(id) => Some(snake(&id.name)),
        ExprKind::Field { base, name } if matches!(base.kind, ExprKind::This) => {
            Some(snake(&name.name))
        }
        ExprKind::Field { base, name } => {
            Some(format!("{}.{}", attribute_name(base)?, snake(&name.name)))
        }
        _ => None,
    }
}

/// `CustomerId` as `customer_id`, `HTTPStatus` as `http_status`.
pub fn snake(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_uppercase() {
            let after_lower =
                i > 0 && (chars[i - 1].is_lowercase() || chars[i - 1].is_ascii_digit());
            let before_lower = i > 0
                && chars.get(i + 1).is_some_and(|n| n.is_lowercase())
                && chars[i - 1].is_uppercase();
            if after_lower || before_lower {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

impl Checker<'_> {
    /// `Log.Info` with no call: not a value.
    pub(super) fn log_member(&mut self, name: &Ident, span: Span) -> Ty {
        if !MEMBERS.contains(&name.name.as_str()) {
            self.log_unknown(name);
            return Ty::Unknown;
        }
        self.err(
            Diagnostic::error(
                "C0207",
                format!("`Log.{}` has to be called", name.name),
                span,
            )
            .with_label("not a value"),
        );
        Ty::Unknown
    }

    fn log_unknown(&mut self, name: &Ident) {
        let mut d = Diagnostic::error(
            "C0203",
            format!("`Log` has no member `{}`", name.name),
            name.span,
        )
        .with_label("it has `Debug`, `Info`, `Warn`, `Error` and `With`");
        if let Some(s) = super::symbols::suggest(&name.name, MEMBERS.iter().copied()) {
            d = d.with_fix(
                format!("change it to `{s}`"),
                vec![Edit {
                    span: name.span,
                    replacement: s,
                }],
            );
        }
        self.err(d);
    }

    /// `Log.Info(message, error: e)`.
    pub(super) fn log_call(&mut self, name: &Ident, args: &[Arg], span: Span) -> Ty {
        if name.name == "With" {
            return self.log_with(args, span);
        }
        if !LEVELS.contains(&name.name.as_str()) {
            self.args_unknown(args);
            self.log_unknown(name);
            return Ty::Void;
        }
        let mut message = None;
        let mut error = None;
        for a in args {
            match &a.name {
                None if message.is_none() => message = Some(a),
                Some(n) if n.name == "error" && error.is_none() => error = Some(a),
                _ => {
                    self.value(&a.value, None);
                    self.err(
                        Diagnostic::error(
                            "C0205",
                            format!("`Log.{}` takes a message and, named `error:`, a value that went wrong", name.name),
                            a.value.span,
                        )
                        .with_label("not one of them"),
                    );
                }
            }
        }
        let Some(m) = message else {
            self.err(
                Diagnostic::error(
                    "C0205",
                    format!("`Log.{}` needs a message", name.name),
                    span,
                )
                .with_label("nothing to say")
                .with_note(format!(
                    "as in `Log.{}($\"charging {{order.Id}}\")`",
                    name.name
                )),
            );
            return Ty::Void;
        };
        match &m.value.kind {
            ExprKind::Lit(Lit::Str(parts)) => {
                for part in parts {
                    let StrSegment::Expr { expr, format } = part else {
                        continue;
                    };
                    let t = self.value(expr, None);
                    if format.is_none() {
                        self.printable(expr, &t, "log");
                    }
                    self.secret_logged(expr, &t);
                    if !names_itself(expr) {
                        self.err(
                            Diagnostic::error("C0297", "a value in a log message needs a name", expr.span)
                                .with_label("not a name or a member of one")
                                .with_note("the name is the attribute the record carries: write it in a `let` first, as in `let total = a + b;` and `{total}`"),
                        );
                    }
                }
            }
            _ => {
                let t = self.value(&m.value, Some(&Ty::Str));
                let local = |at: u32| (at.saturating_sub(self.base) as usize).min(self.src.len());
                let src = self.src[local(m.value.span.start)..local(m.value.span.end)].to_string();
                let mut d = Diagnostic::error("C0296", "a log message is written where it is logged, so each kind of record has one template", m.value.span)
                    .with_label("a string made while running");
                if t == Ty::Str && names_itself(&m.value) {
                    d = d.with_fix(
                        format!("write it as `$\"{{{src}}}\"`, and better, as the words around its values"),
                        vec![Edit {
                            span: m.value.span,
                            replacement: format!("$\"{{{src}}}\""),
                        }],
                    );
                }
                self.err(d);
            }
        }
        if let Some(e) = error {
            let t = self.value(&e.value, None);
            self.printable(&e.value, &t, "log");
            self.secret_logged(&e.value, &t);
        }
        Ty::Void
    }

    /// A secret written into the text of a request's body (C0305, decision 0102): the service
    /// would be sent `Secret(***)`, and say only that the key is wrong.
    pub(super) fn secret_in_body(&mut self, e: &Expr) {
        if let ExprKind::Lit(Lit::Str(parts)) = &e.kind {
            for part in parts {
                let StrSegment::Expr { expr, .. } = part else {
                    continue;
                };
                let t = self.types.at(expr.span);
                let inside = match &t {
                    Ty::Option(x) => x,
                    t => t,
                };
                if self.is_secret(inside) {
                    self.secret_as_body(expr.span);
                }
            }
        }
        // `key.ToString()` is the same text by another way.
        if let ExprKind::Call { callee, args } = &e.kind {
            if let ExprKind::Field { base, name } = &callee.kind {
                if name.name == "ToString" && args.is_empty() {
                    let t = self.types.at(base.span);
                    if self.is_secret(&t) {
                        self.secret_as_body(e.span);
                    }
                }
            }
        }
        let mut inside = Vec::new();
        walk::children(e, &mut |c| inside.push(c));
        for c in inside {
            self.secret_in_body(c);
        }
    }

    fn secret_as_body(&mut self, span: Span) {
        self.err(
            Diagnostic::error("C0305", "a secret can't be written into a request's body", span)
                .with_label("would be sent as `Secret(***)`")
                .with_note("a key goes in a header, put there by the host: `Http.Post(url, body, auth: Auth.Bearer(key))`, or `Auth.Header(\"x-api-key\", key)`"),
        );
    }

    /// A secret given to a log (C0304, decision 0100). It would say `Secret(***)`, which
    /// tells whoever reads the log nothing; most often the name of something was meant.
    fn secret_logged(&mut self, e: &Expr, t: &Ty) {
        let inside = match t {
            Ty::Option(x) => x,
            t => t,
        };
        if self.is_secret(inside) {
            self.err(
                Diagnostic::error("C0304", "a secret has nothing to say in a log", e.span)
                    .with_label("would be written as `Secret(***)`")
                    .with_note(
                        "log what it is for, such as the service it goes to or the setting's name",
                    ),
            );
        }
    }
}

impl Checker<'_> {
    /// `Log.With(order.Id, customerId)` (decision 0087): attributes on every record until
    /// the function returns, each value a name or a chain of members, named as a message's
    /// values are. It is one of its function's own statements, so it runs at most once a
    /// call and its attributes are plainly the function's (C0300).
    fn log_with(&mut self, args: &[Arg], span: Span) -> Ty {
        if self.stmt_expr != Some(span) || self.block_ends.len() != self.own_depth {
            self.err(
                Diagnostic::error("C0300", "`Log.With` is a statement of its function's own body", span)
                    .with_label("inside a block, a loop or an expression")
                    .with_note("its attributes last until the function returns, so it is written where the function's body is, not in an `if`, a loop or another call"),
            );
        }
        if args.is_empty() {
            self.err(
                Diagnostic::error(
                    "C0205",
                    "`Log.With` needs a value to add to the records",
                    span,
                )
                .with_label("nothing to add")
                .with_note("as in `Log.With(order.Id, customerId)`"),
            );
        }
        for a in args {
            let t = self.value(&a.value, None);
            if let Some(n) = &a.name {
                self.err(
                    Diagnostic::error("C0205", "`Log.With`'s values are named by what they are, not by a name before them", n.span)
                        .with_label("a name of its own")
                        .with_note("`Log.With(order.Id)` gives the attribute `order.id`; to name it otherwise, write it in a `let` of that name first"),
                );
                continue;
            }
            self.printable(&a.value, &t, "log");
            self.secret_logged(&a.value, &t);
            if !names_itself(&a.value) {
                self.err(
                    Diagnostic::error("C0297", "a value `Log.With` adds needs a name", a.value.span)
                        .with_label("not a name or a member of one")
                        .with_note("the name is the attribute the records carry: write it in a `let` first, as in `let total = a + b;` and `Log.With(total)`"),
                );
            }
        }
        Ty::Void
    }
}

#[cfg(test)]
mod tests {
    use super::snake;

    /// The loader names a record's fields with the same rule (`snake` in `loader.mjs`).
    #[test]
    fn names_are_snake_case_as_the_loader_writes_them() {
        for (name, want) in [
            ("CustomerId", "customer_id"),
            ("HTTPStatus", "http_status"),
            ("Id", "id"),
            ("total", "total"),
            ("URLPath2Go", "url_path2_go"),
            ("ABCDef", "abc_def"),
            ("aBC", "a_bc"),
        ] {
            assert_eq!(snake(name), want, "{name}");
        }
    }
}
