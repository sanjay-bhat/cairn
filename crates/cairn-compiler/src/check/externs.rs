//! `extern` declarations: functions written in JavaScript, bound with a Cairn signature
//! (decision 0048, chapter 7; how they are checked is decision 0069). An `extern` says what
//! it binds with `[Js(...)]` and what it uses with a `uses` clause, and the code generator
//! and the loader hold JavaScript to its signature where values cross (decision 0068).

use crate::diag::{Diagnostic, Edit, Span};
use crate::syntax::ast::{Attribute, ExprKind, FnDecl, Lit, StrSegment};

/// What an `extern`'s `[Js(...)]` says it binds.
#[derive(Clone, Debug, PartialEq)]
pub struct Extern {
    /// The JavaScript name: an export of `module`, or with no module a global of the host,
    /// which may have dots (`Math.hypot`). The Cairn name when the attribute leaves it out.
    pub js: String,
    /// The module it comes from, as `cairn.toml`'s `[modules]` names it.
    pub module: Option<String>,
    /// `signal: true`: an `async extern` handed the host's signal that its task was
    /// cancelled, as its last argument.
    pub signal: bool,
    /// A member of an `extern class` (decision 0085): `"method"` (the default), `"get"`,
    /// `"set"`, `"new"`, or `"static"` for a static member that calls the constructor's own
    /// function of that name.
    pub member: Option<&'static str>,
}

/// What an `extern class`'s own `[Js(...)]` says it is (decision 0085): the constructor,
/// an export of `module` or a global, that a value coming in has to be an instance of, and
/// that `new:` and static members call. Neither, without the attribute.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Host {
    pub js: Option<String>,
    pub module: Option<String>,
}

const FLAGS: &[&str] = &["signal", "method", "get", "set", "new"];

/// A string literal with no interpolation, as written.
pub(super) fn text(e: &crate::syntax::ast::Expr) -> Option<String> {
    let ExprKind::Lit(Lit::Str(parts)) = &e.kind else {
        return None;
    };
    let mut out = String::new();
    for p in parts {
        match p {
            StrSegment::Text(t) => out.push_str(t),
            _ => return None,
        }
    }
    Some(out)
}

/// Reads the `[Js(...)]` on an `extern` named `name`. What is wrong with it goes into
/// `diags` (C0270, C0271); `None` when there is no attribute to read.
pub fn read(attrs: &[Attribute], f: &FnDecl, diags: &mut Vec<Diagnostic>) -> Option<Extern> {
    read_as(attrs, f, diags, false)
}

/// Reads an `extern class`'s member (decision 0085): its attribute may be left out, and
/// then it binds the JavaScript method of its own name in camelCase, `Rotate` being
/// `rotate`; a static one calls the constructor's own function of that name.
pub fn read_member(
    attrs: &[Attribute],
    f: &FnDecl,
    is_static: bool,
    diags: &mut Vec<Diagnostic>,
) -> Extern {
    let given = attrs.iter().find(|a| a.path.to_string() == "Js");
    let mut out = match given {
        Some(_) => read_as(attrs, f, diags, true).unwrap_or_else(|| Extern {
            js: super::symbols::camel(&f.name.name),
            module: None,
            signal: false,
            member: None,
        }),
        None => Extern {
            js: super::symbols::camel(&f.name.name),
            module: None,
            signal: false,
            member: None,
        },
    };
    let named = given.is_some_and(|a| a.args.iter().any(|x| x.name.is_none()));
    if !named {
        out.js = super::symbols::camel(&f.name.name);
    }
    let at = given.map_or(f.name.span, |a| a.span);
    if let Some(m) = &out.module {
        diags.push(
            Diagnostic::error("C0271", format!("a member doesn't name a module (`{m}`)"), at)
                .with_label("`module:` on a member")
                .with_note("a member is reached on its object, or on the constructor its `extern class` names: write `module:` on the class's own `[Js(...)]`"),
        );
        out.module = None;
    }
    out.member = Some(match (out.member, is_static) {
        (None | Some("method"), false) => "method",
        (None, true) => "static",
        (Some("new"), true) => "new",
        (Some(m @ ("get" | "set")), false) => m,
        (Some(m), _) => {
            let why = if m == "new" {
                "`new: true` makes an object, so its member is `static`"
            } else {
                "a method or a property is the object's, so its member isn't `static`"
            };
            diags.push(Diagnostic::error("C0271", why, at).with_label(format!("`{m}:` here")));
            if is_static {
                "static"
            } else {
                "method"
            }
        }
    });
    out
}

/// Reads an `extern class`'s own `[Js(...)]`, if it has one: the constructor's name and its
/// module. What is wrong with it goes into `diags` (C0271).
pub fn read_host(attrs: &[Attribute], diags: &mut Vec<Diagnostic>) -> Host {
    let Some(a) = attrs.iter().find(|a| a.path.to_string() == "Js") else {
        return Host::default();
    };
    let mut out = Host::default();
    for arg in &a.args {
        match (&arg.name, text(&arg.value)) {
            (None, Some(js)) if out.js.is_none() && !js.is_empty() && !js.contains(char::is_whitespace) => {
                out.js = Some(js)
            }
            (Some(label), Some(m)) if label.name == "module" && !m.is_empty() => out.module = Some(m),
            _ => diags.push(
                Diagnostic::error("C0271", "an `extern class`'s `[Js(...)]` names its constructor and its module", arg.value.span)
                    .with_label("not what it takes")
                    .with_note("`[Js(\"Image\", module: \"pictures\")]`: the constructor's name, then `module:`"),
            ),
        }
    }
    out
}

fn read_as(
    attrs: &[Attribute],
    f: &FnDecl,
    diags: &mut Vec<Diagnostic>,
    member: bool,
) -> Option<Extern> {
    let name = &f.name;
    let mut found = attrs.iter().filter(|a| a.path.to_string() == "Js");
    let Some(a) = found.next() else {
        diags.push(
            Diagnostic::error(
                "C0270",
                format!("`extern {}` doesn't say what it binds", name.name),
                name.span,
            )
            .with_label("no `[Js(...)]`")
            .with_note(format!(
                "write the JavaScript it binds before it: `[Js(\"{}\", module: \"...\")]` for an export of a module, or `[Js(\"{}\")]` for a global of the host, which needs `Ffi`",
                name.name, name.name
            )),
        );
        return None;
    };
    if let Some(again) = found.next() {
        diags.push(
            Diagnostic::error("C0271", "an `extern` has one `[Js(...)]`", again.span)
                .with_label("a second one"),
        );
    }
    let bad = |span: Span, what: String| {
        Diagnostic::error("C0271", what, span).with_label("not what `[Js(...)]` takes").with_note(
            "`[Js(\"name\", module: \"package\", signal: true)]`: the JavaScript name, then `module:`, and `true` for `signal:`, `method:`, `get:` or `set:`",
        )
    };
    let mut out = Extern {
        js: name.name.clone(),
        module: None,
        signal: false,
        member: None,
    };
    let mut positional = 0;
    for arg in &a.args {
        match &arg.name {
            None => {
                positional += 1;
                match text(&arg.value) {
                    Some(js)
                        if positional == 1
                            && !js.is_empty()
                            && !js.contains(char::is_whitespace) =>
                    {
                        out.js = js
                    }
                    Some(_) if positional == 1 => diags.push(bad(
                        arg.value.span,
                        "the JavaScript name is a name: not empty, and no spaces".into(),
                    )),
                    _ if positional > 1 => diags.push(bad(
                        arg.value.span,
                        "`[Js(...)]` takes one name; the rest are named, as `module: \"...\"`"
                            .into(),
                    )),
                    _ => diags.push(bad(
                        arg.value.span,
                        "the JavaScript name is a string written out, as `\"confetti\"`".into(),
                    )),
                }
            }
            Some(label) if label.name == "module" => match text(&arg.value) {
                // The loader's own functions, which the standard library's namespaces are
                // written over (decision 0078), are theirs alone to bind.
                Some(m) if m.starts_with("cairn:") && !super::std_ns::is_std(name.span) => {
                    diags.push(bad(
                        arg.value.span,
                        format!("`{m}` is the loader's own, bound only by the standard library"),
                    ));
                    // It did name a module: nothing more is said of that.
                    out.module = Some(m);
                }
                Some(m) if !m.is_empty() => out.module = Some(m),
                _ => diags.push(bad(
                    arg.value.span,
                    "`module:` is a module's name written out, as `module: \"canvas-confetti\"`"
                        .into(),
                )),
            },
            Some(label) if FLAGS.contains(&label.name.as_str()) => {
                let on = match &arg.value.kind {
                    ExprKind::Lit(Lit::Bool(b)) => *b,
                    _ => {
                        diags.push(bad(
                            arg.value.span,
                            format!("`{}:` is `true` or `false`, written out", label.name),
                        ));
                        continue;
                    }
                };
                match label.name.as_str() {
                    "signal" => out.signal = on,
                    m if on && !member => diags.push(bad(
                        label.span,
                        format!("`{m}:` binds a member, which is written inside its `extern class` (decision 0085)"),
                    )),
                    m if on => {
                        if let Some(other) = out.member {
                            diags.push(bad(
                                label.span,
                                format!("a binding is one of `method:`, `get:` and `set:`, and this one is already `{other}:`"),
                            ));
                        }
                        out.member = FLAGS.iter().copied().find(|f| *f == m);
                    }
                    _ => {}
                }
            }
            Some(label) => diags.push(bad(
                label.span,
                format!("`[Js(...)]` has no `{}:`", label.name),
            )),
        }
    }
    if out.signal && !f.is_async {
        diags.push(
            Diagnostic::error(
                "C0271",
                "`signal: true` is for an `async extern`",
                a.span,
            )
            .with_label("this binding doesn't wait")
            .with_note("the signal says a task was cancelled, and only a call that is awaited is a task"),
        );
    }
    Some(out)
}

/// The fix for an `extern` with no `uses` clause, or one without `Ffi`: write it.
pub fn add_ffi(f: &FnDecl) -> Edit {
    match f.uses.last() {
        Some(last) => Edit {
            span: Span::at(last.span.end),
            replacement: ", Ffi".into(),
        },
        None => Edit {
            span: Span::at(f.params_end),
            replacement: " uses Ffi".into(),
        },
    }
}
