//! What another language calls something, where only the checker can tell: a name that isn't
//! declared (`undefined`, `print(x)`, `console.log(x)`) and a type that isn't (`Dictionary`,
//! `number`). A program's own `print` or `number` is found before any of this is asked. The
//! rest of the habits (C0130) are the parser's, in `syntax/habits.rs`.

use super::*;
use crate::syntax::parser::{type_name, LOOP, LOOP_TYPE, LOOP_WORD};

/// A place where what the parser read out of habit means something else for the types that are
/// there, which only the checker knows: its fix isn't certain, and `note` says why.
#[derive(Clone, Copy, Debug)]
pub struct Doubt {
    span: Span,
    note: &'static str,
    /// What the errors in doubt say.
    of: &'static [&'static str],
}

const STRICT: &[&str] = &["Cairn has no `===`", "Cairn has no `!==`"];

const CHARACTERS: &str = "a string is gone over by its UTF-16 units, so an emoji comes in two halves; `s.Runes()` has whole characters, as JavaScript's `of` and Python's `in` give them";
const MAY_BE_TEXT: &str = "if this is a string, `s.Runes()` has its whole characters";
const CONVERTS: &str = "the type before the name turned each one into another kind of number; here that is written: `int(x)`";
const SAME_OBJECT: &str =
    "JavaScript asks whether two objects are one; `==` compares what is in them";

/// Makes a guess of each certain fix in the parser's `diags` that a doubt is about.
pub fn settle(diags: &mut [Diagnostic], doubts: &[Doubt]) {
    if doubts.is_empty() {
        return;
    }
    for d in diags.iter_mut().filter(|d| d.code == "C0130") {
        if !d.fixes.iter().any(|f| f.certain) {
            continue;
        }
        // One error may be of several places in a statement, so its edits are asked too.
        let doubt = doubts.iter().find(|doubt| {
            let inside = |at: Span| doubt.span.start <= at.start && at.end <= doubt.span.end;
            let mut edits = d.fixes.iter().flat_map(|f| &f.edits);
            doubt.of.contains(&d.message.as_str())
                && (inside(d.span) || edits.any(|e| inside(e.span)))
        });
        if let Some(doubt) = doubt {
            d.fixes.iter_mut().for_each(|f| f.certain = false);
            d.notes.push(doubt.note.into());
        }
    }
}

/// A type another language has: the error, and Cairn's name for it.
pub(super) fn foreign_type(written: &str, span: Span) -> Option<(Diagnostic, &'static str)> {
    if matches!(written, "function" | "func" | "fn" | "fun" | "def") {
        return Some((
            Diagnostic::error("C0130", format!("Cairn has no `{written}`"), span)
                .with_label("a function starts with the type of what it returns")
                .with_note(
                    "as in `int Add(int a, int b) { ... }`, or `void` where it returns nothing",
                ),
            "",
        ));
    }
    let (cairn, certain) = type_name(written)?;
    let d = Diagnostic::error("C0201", format!("unknown type `{written}`"), span)
        .with_label(format!("Cairn's is `{cairn}`"));
    let edits = vec![Edit {
        span,
        replacement: cairn.to_string(),
    }];
    let message = format!("use `{cairn}`");
    let d = match certain {
        true => d.with_certain_fix(message, edits),
        false => d.with_fix(message, edits),
    };
    let d = match written {
        "Queue" | "Stack" | "VecDeque" => d.with_note(
            "a `Deque` is a queue and a stack: `PushBack`, `PushFront`, `PopBack` and `PopFront`",
        ),
        "char" => d.with_note("one character is a `string` of one"),
        "decimal" => d.with_note("money is best counted in its smallest unit, as a `long`"),
        "number" => d.with_note("a whole number is an `int`"),
        _ => d,
    };
    Some((d, cairn))
}

/// What a function other languages always have is in Cairn.
fn function_note(name: &str) -> Option<&'static str> {
    Some(match name {
        "len" => "a list has `Count` and a string `Length`: `xs.Count`",
        "str" | "String" | "repr" => "any value becomes text with `x.ToString()` or `$\"{x}\"`",
        "range" => "the numbers from 0 to `n - 1` are `0..n`: `foreach (i in 0..n)`",
        "parseInt" | "Number" => "a number is read with `int.Parse(text)`, which gives an `int?`",
        "parseFloat" => "a number is read with `double.Parse(text)`, which gives a `double?`",
        "require" => "a namespace is opened with `using Std.Http;`, and a JavaScript function is declared: `[Js(\"readFileSync\", module: \"node:fs\")] extern string ReadFile(string path) uses Fs;`",
        "isinstance" | "typeof" | "nameof" => "a value's type is known when the program is written; which case of an enum it is, a pattern asks: `shape is Circle(r)`",
        "input" => "a program has no line to read from: what it is given comes in its arguments, or from a file",
        "enumerate" => "a list's items with their positions are `xs.Indexed()`: `foreach ((i, x) in xs.Indexed())`",
        "fetch" => "after `using Std.Http;`, a page is read with `await Http.Get(url)`",
        "zip" => "go over the positions: `foreach (i in 0..xs.Count)`",
        "sorted" => "`xs.Sort()` and `xs.SortBy(x => x.Name)` put a list in order where it is",
        "map" | "filter" => "a list has `Select` and `Where`: `xs.Where(x => x > 2).Select(x => x * 2)`",
        "abs" | "min" | "max" | "sqrt" | "pow" | "floor" | "round" => "it is in `Math`: `Math.Max(a, b)`, `Math.Abs(x)`",
        "setTimeout" | "sleep" => "a task waits with `await Time.Sleep(...)`, after `using Std.Time;`",
        "assert" => "a test has `Assert.True(x)` and `Assert.Equal(a, b)`; elsewhere, `if (!ok) { panic(\"why\"); }`",
        _ => return None,
    })
}

const PRINTS: &[&str] = &[
    "print",
    "println",
    "printf",
    "puts",
    "echo",
    "Print",
    "PrintLine",
    "WriteLine",
];

/// `console.log`, `fmt.Println`, `System.out.println`, without their call.
fn prints(callee: &Expr) -> Option<&Ident> {
    let ExprKind::Field { base, name } = &callee.kind else {
        return None;
    };
    match &base.kind {
        ExprKind::Name(id) => {
            let known = match id.name.as_str() {
                "console" => matches!(
                    name.name.as_str(),
                    "log" | "info" | "error" | "warn" | "debug"
                ),
                "fmt" => matches!(name.name.as_str(), "Println" | "Printf" | "Print"),
                _ => false,
            };
            known.then_some(id)
        }
        ExprKind::Field { base, name: inner } => {
            let known = match inner.name.as_str() {
                "out" => matches!(name.name.as_str(), "println" | "print" | "printf"),
                "Console" => matches!(name.name.as_str(), "WriteLine" | "Write"),
                _ => false,
            };
            match &base.kind {
                ExprKind::Name(id) if known && id.name == "System" => Some(id),
                _ => None,
            }
        }
        _ => None,
    }
}

impl Checker<'_> {
    /// A name nobody declared that another language has for something: its error, said, and
    /// what it stands for. `Err` says it wasn't one.
    pub(super) fn foreign_name(&mut self, id: &Ident, expected: Option<&Ty>) -> Option<Ty> {
        let (code, written, label, ty) = match id.name.as_str() {
            "undefined" | "nil" | "nullptr" | "NULL" => {
                let ty = match expected {
                    Some(t @ Ty::Option(_)) => t.clone(),
                    _ => Ty::Option(Box::new(Ty::Unknown)),
                };
                ("C0113", "None", "absence is `None`", ty)
            }
            "True" => ("C0130", "true", "it is written `true`", Ty::Bool),
            "False" => ("C0130", "false", "it is written `false`", Ty::Bool),
            "self" | "Self" if self.ctx.self_ty.is_some() => {
                let ty = self.ctx.self_ty.clone().unwrap_or(Ty::Unknown);
                ("C0130", "this", "an object calls itself `this`", ty)
            }
            "default" => {
                self.err(
                    Diagnostic::error("C0130", "Cairn has no `default`", id.span)
                        .with_label("write the value: `0`, `false`, `\"\"`, `[]` or `None`"),
                );
                return Some(expected.cloned().unwrap_or(Ty::Unknown));
            }
            _ => return None,
        };
        let d = Diagnostic::error(code, format!("Cairn has no `{}`", id.name), id.span)
            .with_label(label);
        let edits = vec![Edit {
            span: id.span,
            replacement: written.to_string(),
        }];
        // `let x = undefined;`: a `None` of what?
        let before = self.src[..(id.span.start - self.base) as usize].trim_end();
        let given = before.ends_with("=>")
            || (before.ends_with('=') && !before.ends_with("==") && !before.ends_with("!="));
        self.err(match written == "None" && given && expected.is_none() {
            true => d
                .with_note("a name that starts with nothing in it says what it may hold: `var x: int? = None;`")
                .with_fix(format!("use `{written}`"), edits),
            false => d.with_certain_fix(format!("use `{written}`"), edits),
        });
        Some(ty)
    }

    /// Is `name` what no part of the program declares?
    fn undeclared(&self, name: &str) -> bool {
        self.lookup_local(name).is_none()
            && self.self_member(name).is_none()
            && self.func(name).is_none()
            && self.def(name).is_none()
            && self.constant(name).is_none()
    }

    /// A call of something every other language has (`print(x)`, `console.log(x)`, `len(xs)`)
    /// and this program doesn't declare. Its arguments are checked.
    pub(super) fn foreign_call(&mut self, callee: &Expr, args: &[Arg]) -> Option<Ty> {
        let id = match &callee.kind {
            ExprKind::Name(id) => id,
            _ => prints(callee)?,
        };
        let name = id.name.as_str();
        let field = !matches!(callee.kind, ExprKind::Name(_));
        let print = field || PRINTS.contains(&name);
        let note = function_note(name);
        let ty = type_name(name).filter(|_| !field && note.is_none());
        let not = name == "not" && args.len() == 1 && !field;
        if !(not || print || note.is_some() || ty.is_some()) || !self.undeclared(name) {
            return None;
        }
        if let ("not", [arg]) = (name, args) {
            return Some(self.called_not(id, arg));
        }
        self.args_unknown(args);
        let written = self.text_of(callee.span).to_string();
        let edit = |replacement: String| {
            vec![Edit {
                span: callee.span,
                replacement,
            }]
        };
        let d = Diagnostic::error("C0130", format!("Cairn has no `{written}`"), callee.span);
        if let Some((cairn, _)) = ty {
            self.err(
                d.with_label(format!("Cairn's is `{cairn}`"))
                    .with_fix(format!("use `{cairn}`"), edit(cairn.to_string())),
            );
            return Some(Ty::Unknown);
        }
        if !print {
            self.err(
                d.with_label("not declared in this scope")
                    .with_note(note.unwrap_or_default()),
            );
            return Some(Ty::Unknown);
        }
        let mut d = d.with_label("a line is printed with `Console.Print(x)`");
        let single = args.len() < 2 && args.iter().all(|a| a.name.is_none());
        let word = match &callee.kind {
            ExprKind::Field { name, .. } => name.name.as_str(),
            _ => name,
        };
        // These say nothing of a line's end, and the others end one.
        let open = matches!(word, "printf" | "Printf" | "Write")
            || (field && matches!(word, "print" | "Print"));
        let error = matches!(word, "error" | "warn");
        // `puts` prints a list on several lines, and `echo` is a shell's.
        let same = !open && !error && !matches!(word, "puts" | "echo");
        // Only these put a space between several.
        let spaced = same && matches!(word, "print" | "log" | "info" | "debug" | "Println");
        if error {
            d = d.with_note("this one goes where errors do; a program says what went wrong in its log: `Log.Error(\"...\")`");
        }
        if single {
            let to = if open {
                "Console.Write"
            } else {
                "Console.Print"
            };
            let message = format!("use `{to}`");
            d = match same || word == "Write" {
                true => d.with_certain_fix(message, edit(to.into())),
                false => d.with_fix(message, edit(to.into())),
            };
        } else if let Some(text) = self.in_one_string(args).filter(|_| spaced) {
            // From the first argument to the last, so the brackets stay as they are.
            let span = Span {
                start: args[0].value.span.start,
                end: args[args.len() - 1].value.span.end,
            };
            let mut edits = edit("Console.Print".into());
            edits.push(Edit {
                span,
                replacement: text.clone(),
            });
            d = d.with_certain_fix(format!("write `Console.Print({text})`"), edits);
        } else {
            d = d.with_note(
                "it takes one value: put them in one string, as in `Console.Print($\"{a} {b}\")`",
            );
        }
        self.err(d);
        Some(Ty::Void)
    }

    /// `not (x > 2)`: a call of `not` to the parser, since a program may have a function of
    /// that name. In Python it takes a comparison after the brackets too, so the fix is
    /// certain only where nothing goes on from them.
    fn called_not(&mut self, id: &Ident, arg: &Arg) -> Ty {
        self.value(&arg.value, Some(&Ty::Bool));
        let from = (arg.value.span.end - self.base) as usize;
        let after = self.src.get(from..).unwrap_or_default().trim_start();
        let after = after.strip_prefix(')').unwrap_or(after).trim_start();
        let ends = after.is_empty()
            || after.starts_with([')', ';', ',', '}', '&', '|', ']'])
            || after.starts_with("and ")
            || after.starts_with("or ");
        let gap = Span {
            start: id.span.end,
            end: arg.value.span.start,
        };
        let spaces = self.text_of(gap).len() - self.text_of(gap).trim_start().len();
        let edits = vec![Edit {
            span: Span {
                start: id.span.start,
                end: id.span.end + spaces as u32,
            },
            replacement: "!".into(),
        }];
        let d = Diagnostic::error("C0130", "Cairn has no `not`", id.span)
            .with_label("it is written `!`");
        self.err(match ends {
            true => d.with_certain_fix("use `!`", edits),
            false => d.with_fix("use `!`", edits),
        });
        Ty::Bool
    }

    /// `print("n is", n)`'s arguments as one string, `$"n is {n}"`, with the space the other
    /// languages put between them; where each is a plain string or a name.
    fn in_one_string(&self, args: &[Arg]) -> Option<String> {
        let mut out = String::from("$\"");
        for (i, a) in args.iter().enumerate() {
            if a.name.is_some() {
                return None;
            }
            if i > 0 {
                out.push(' ');
            }
            let text = self.text_of(a.value.span);
            match &a.value.kind {
                ExprKind::Lit(Lit::Str(_)) => {
                    // `%d` and `{}` are for the values after it, and aren't a space's place.
                    let plain = text.len() >= 2
                        && text.starts_with('"')
                        && !text.starts_with("\"\"\"")
                        && !text.contains(['{', '}', '%']);
                    out.push_str(plain.then(|| &text[1..text.len() - 1])?);
                }
                ExprKind::Name(_) | ExprKind::Field { .. } | ExprKind::Lit(Lit::Int { .. })
                    if !text.contains(['"', '\n']) =>
                {
                    out.push('{');
                    out.push_str(text);
                    out.push('}');
                }
                _ => return None,
            }
        }
        out.push('"');
        Some(out)
    }

    /// `x = 3` with no `x` anywhere, Python's way to declare one: said once, and declared, so
    /// that what uses it isn't another error. A name close to one that is there is a slip.
    #[inline(never)]
    pub(super) fn assigned_undeclared(&mut self, target: &Expr, value: &Expr) -> bool {
        let ExprKind::Name(id) = &target.kind else {
            return false;
        };
        let elsewhere = self.names.is_some_and(|n| {
            n.several(&id.name, id.span).is_some() || n.unseen(&id.name, id.span).is_some()
        });
        if !id.name.starts_with(|c: char| c.is_ascii_lowercase())
            || elsewhere
            || self.std_module(target).is_some()
            || PRIMITIVE_NAMES.contains(&id.name.as_str())
            || !self.undeclared(&id.name)
            // Every name of one letter is close to every other.
            || (id.name.len() > 2 && self.nearest_name(&id.name).is_some())
        {
            return false;
        }
        self.note_name(id);
        self.err(
            Diagnostic::error("C0202", format!("unknown name `{}`", id.name), id.span)
                .with_label("not declared in this scope")
                .with_fix(
                    "declare it with `var`",
                    vec![Edit {
                        span: Span::at(id.span.start),
                        replacement: "var ".into(),
                    }],
                ),
        );
        let ty = self.value(value, None);
        // An empty list's type is what is put in it later, which nobody follows here.
        let ty = if ty.has_unknown() { Ty::Unknown } else { ty };
        let local = self.declare(&id.name, id.span, ty, LocalKind::Var, None);
        self.bind(&id.name, local);
        true
    }

    /// `xs.Where(f).ToList()`: what gives a list needs nothing after it.
    ///
    /// `fresh` is whether it was made just before, so that nothing else holds it: of any other,
    /// `ToList()` is a copy.
    pub(super) fn already_a_list(&self, name: &Ident, fresh: bool, d: Diagnostic) -> Diagnostic {
        let word = name.name.to_lowercase().replace('_', "");
        let view = matches!(
            word.as_str(),
            "iter" | "intoiter" | "asenumerable" | "values"
        );
        let copy = !fresh && !view;
        let d = d.with_label(match copy {
            true => "this is a list already: `xs[..]` is a copy of it",
            false => "this is a list already: `Where` and `Select` give one",
        });
        let (dot, end) = (name.span.start.saturating_sub(1), name.span.end + 2);
        let span = Span { start: dot, end };
        if dot < self.base || self.text_of(span) != format!(".{}()", name.name) {
            return d;
        }
        let (message, replacement) = match copy {
            true => ("write `[..]`, a copy", "[..]"),
            false => ("remove it", ""),
        };
        d.with_certain_fix(
            message,
            vec![Edit {
                span,
                replacement: replacement.into(),
            }],
        )
    }

    /// `for (const c of s)` over a string, or over what nobody knows yet; and C#'s
    /// `foreach (int x in prices)`, which cuts each price to a whole number.
    pub(super) fn doubt_loop(&mut self, whole: Span, pat: Span, iter: Span, over: &Ty) {
        let (note, of): (_, &'static [_]) = match over {
            Ty::Str => (CHARACTERS, &[LOOP, LOOP_WORD]),
            Ty::Unknown => (MAY_BE_TEXT, &[LOOP, LOOP_WORD]),
            Ty::List(item) if item.is_numeric() => {
                let head = self.text_of(Span {
                    start: whole.start,
                    end: pat.start,
                });
                let word = head.rsplit(['(', ' ']).find(|w| !w.is_empty());
                let written = word.map(|w| type_name(w).map_or(w, |(cairn, _)| cairn));
                let number = matches!(written, Some("int" | "long" | "byte" | "float" | "double"));
                if !number || written == Some(item.to_string().as_str()) {
                    return;
                }
                (CONVERTS, &[LOOP, LOOP_WORD, LOOP_TYPE])
            }
            _ => return,
        };
        self.doubts.push(Doubt {
            span: Span {
                start: whole.start,
                end: iter.start,
            },
            note,
            of,
        });
    }

    /// `a === b` where `==` compares what the two hold.
    pub(super) fn doubt_equality(&mut self, l: Span, r: Span, left: &Ty, right: &Ty) {
        if self.by_content(left) && self.by_content(right) && l.end <= r.start {
            self.doubts.push(Doubt {
                span: Span {
                    start: l.end,
                    end: r.start,
                },
                note: SAME_OBJECT,
                of: STRICT,
            });
        }
    }

    /// Is a value of this type an object to JavaScript, and compared here by what it holds?
    fn by_content(&self, t: &Ty) -> bool {
        match t {
            Ty::Unknown | Ty::Param(_) => true,
            Ty::List(_) | Ty::Map(..) | Ty::Set(_) | Ty::Deque(_) | Ty::Buffer(_) => true,
            Ty::Tuple(_) | Ty::Result(..) => true,
            Ty::Option(inner) => self.by_content(inner),
            Ty::Named(n, _) => self.def(n).is_some_and(|d| {
                d.kind != DefKind::Class
                    && !(d.kind == DefKind::Enum && d.cases.iter().all(|c| c.fields.is_none()))
            }),
            _ => false,
        }
    }

    /// The source a span of this file covers.
    pub(super) fn text_of(&self, span: Span) -> &str {
        let (start, end) = (
            (span.start - self.base) as usize,
            (span.end - self.base) as usize,
        );
        self.src.get(start..end).unwrap_or_default()
    }
}

/// What a C# type's own function is in Cairn: `string.Join(", ", xs)`.
pub(super) fn static_note(ty: &str, name: &str) -> Option<&'static str> {
    Some(match (ty, name) {
        ("string", "Join") => "a list of strings joins itself: `xs.Join(\", \")`",
        ("string", "Format" | "format") => "values go in the string: `$\"n is {n}\"`",
        ("string", "IsNullOrEmpty" | "IsNullOrWhiteSpace") => {
            "a string is never missing: `s.IsEmpty`, or `s.Trim().IsEmpty`"
        }
        ("string", "Concat") => "strings are joined with `+`, or put in one: `$\"{a}{b}\"`",
        ("string", "Empty") => "the empty string is `\"\"`",
        ("int" | "long" | "double", "TryParse") => {
            "`Parse` gives an `Option`: `if (int.Parse(text) is Some(n)) { ... }`"
        }
        _ => return None,
    })
}
