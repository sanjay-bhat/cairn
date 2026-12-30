//! What a parameter is when a call leaves it out, as it is written: a type's method and the
//! interface it is from have to say the same (decision 0141), wherever each of them is.

use crate::codegen::parse_int;
use crate::diag::Span;
use crate::syntax::ast::{Expr, ExprKind, Lit, StrSegment, UnOp};

/// A parameter's default. In a method it can be a literal, `None` or a project's constant, or
/// the call that leaves it out isn't built, so two of them are compared by what they say.
#[derive(Clone, Debug)]
pub struct WhenLeftOut {
    /// The same for two that are the same value, however each is written: `1_000` and `1000`.
    pub key: String,
    /// How any file can write it. A constant's name may be another one's in another file.
    pub text: Option<String>,
    /// The name it is, for the file that wrote it to say what that names.
    pub name: Option<String>,
    pub span: Span,
}

impl WhenLeftOut {
    pub fn of(e: &Expr) -> WhenLeftOut {
        let literal = |(key, text)| WhenLeftOut {
            key,
            text: Some(text),
            name: None,
            span: e.span,
        };
        if let Some(found) = written(e) {
            return literal(found);
        }
        let name = dotted(e);
        WhenLeftOut {
            key: match &name {
                Some(n) => format!("name {n}"),
                None => without_places(&format!("{:?}", e.kind)),
            },
            text: None,
            name,
            span: e.span,
        }
    }
}

impl WhenLeftOut {
    /// Whether no parameter could be both, a text and a number say: one of the two isn't of its
    /// parameter's type, which is a mistake of its own (C0204).
    pub fn of_another_kind(&self, other: &WhenLeftOut) -> bool {
        let kind = |d: &WhenLeftOut| match d.text.as_deref() {
            Some("true" | "false") => Some('b'),
            Some("None") | None => None,
            Some(t) if t.starts_with('"') => Some('"'),
            Some(t) if t.starts_with('(') => Some('('),
            Some(_) => Some('1'),
        };
        matches!((kind(self), kind(other)), (Some(a), Some(b)) if a != b)
    }
}

/// What a literal, or `None`, is, and how to write it.
fn written(e: &Expr) -> Option<(String, String)> {
    let with_suffix = |text: &str, suffix: &Option<char>| match suffix {
        Some(c) => format!("{text}{c}"),
        None => text.to_string(),
    };
    Some(match &e.kind {
        ExprKind::Lit(Lit::Int { text, suffix }) => {
            (parse_int(text)?.to_string(), with_suffix(text, suffix))
        }
        ExprKind::Lit(Lit::Float { text, suffix }) => {
            let value: f64 = text.replace('_', "").parse().ok()?;
            // `1.0` for a `double` is what `1` is.
            (format!("{value}"), with_suffix(text, suffix))
        }
        ExprKind::Lit(Lit::Bool(b)) => (b.to_string(), b.to_string()),
        ExprKind::Lit(Lit::Unit) => ("()".to_string(), "()".to_string()),
        ExprKind::Lit(Lit::Str(parts)) => {
            let mut text = String::from("\"");
            for part in parts {
                match part {
                    StrSegment::Text(t) => {
                        for c in t.chars() {
                            match c {
                                '"' => text.push_str("\\\""),
                                '\\' => text.push_str("\\\\"),
                                '\n' => text.push_str("\\n"),
                                '\r' => text.push_str("\\r"),
                                '\t' => text.push_str("\\t"),
                                c if c.is_control() => {
                                    text.push_str(&format!("\\u{{{:x}}}", c as u32));
                                }
                                c => text.push(c),
                            }
                        }
                    }
                    StrSegment::Half(h) => text.push_str(&format!("\\u{{{h:x}}}")),
                    StrSegment::Expr { .. } => return None,
                }
            }
            text.push('"');
            (text.clone(), text)
        }
        ExprKind::Name(id) if id.name == "None" => ("None".to_string(), "None".to_string()),
        ExprKind::Unary {
            op: UnOp::Neg,
            expr,
        } if matches!(
            expr.kind,
            ExprKind::Lit(Lit::Int { .. } | Lit::Float { .. })
        ) =>
        {
            let (key, text) = written(expr)?;
            (format!("-{key}"), format!("-{text}"))
        }
        _ => return None,
    })
}

fn dotted(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Name(id) => Some(id.name.clone()),
        ExprKind::Field { base, name } => Some(format!("{}.{}", dotted(base)?, name.name)),
        _ => None,
    }
}

/// The syntax tree as text, with no word of where any of it is.
fn without_places(tree: &str) -> String {
    let mut out = String::with_capacity(tree.len());
    let mut rest = tree;
    while let Some(at) = rest.find("Span {") {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        rest = rest.find('}').map_or("", |end| &rest[end + 1..]);
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::ast::ItemKind;

    fn of(default: &str) -> WhenLeftOut {
        let src = format!("void F(int a = {default}) {{}}");
        let parsed = crate::syntax::parser::parse_file(&src).0;
        let found = parsed.decls.iter().find_map(|d| match d {
            crate::syntax::ast::TopDecl::Item(i) => match &i.kind {
                ItemKind::Function(f) => f.params[0].default.as_ref().map(WhenLeftOut::of),
                _ => None,
            },
            _ => None,
        });
        found.unwrap_or_else(|| panic!("`{default}` isn't read as a default"))
    }

    #[test]
    fn the_same_value_is_the_same_however_it_is_written() {
        for (a, b) in [
            ("1000", "1_000"),
            ("1", "1L"),
            ("1", "1.0"),
            ("-1", "- 1"),
            ("1.50", "1.5"),
            ("\"a\\u{62}\"", "\"ab\""),
            ("[1,2]", "[ 1, 2 ]"),
            ("Some( 3 )", "Some(3)"),
            ("Config.Limit", "Config . Limit"),
        ] {
            assert_eq!(of(a).key, of(b).key, "{a} and {b}");
        }
        for (a, b) in [
            ("1", "-1"),
            ("1", "\"1\""),
            ("None", "\"None\""),
            ("true", "false"),
            ("[1]", "[2]"),
            ("Limit", "Limits"),
            ("Limit", "\"name Limit\""),
            ("0.1", "0.10000001"),
        ] {
            assert_ne!(of(a).key, of(b).key, "{a} and {b}");
        }
    }

    #[test]
    fn a_text_is_no_number() {
        for (a, b, other) in [
            ("1", "\"1\"", true),
            ("true", "1.5", true),
            ("1", "-1.5", false),
            ("None", "\"a\"", false),
            ("Limit", "1", false),
        ] {
            assert_eq!(of(a).of_another_kind(&of(b)), other, "{a} and {b}");
        }
    }

    #[test]
    fn a_literal_is_written_so_that_it_reads_as_itself() {
        for d in [
            "1_000",
            "2.5",
            "-7L",
            "true",
            "None",
            "\"a \\\"b\\\" \\\\ \\n \\t \\u{7} {x} é\"",
        ] {
            let once = of(d);
            assert_eq!(of(once.text.as_deref().unwrap()).key, once.key, "{d}");
        }
        assert!(of("[]").text.is_none() && of("Limit").text.is_none());
    }
}
