//! What an `eval` may be (decision 0134): its rows are a `Dataset`'s, whose type says what
//! a file has to hold, and `Dataset` and `Score` are written in one and nowhere else. A
//! program has no dataset and nobody to tell a score, so one anywhere else could only fail
//! once it ran. What is wrong with an eval is C0321.

use super::symbols::DefKind;
use super::ty::Ty;
use super::{std_ns, Checker};
use crate::diag::{Diagnostic, Span};
use crate::project::short;

/// The rows of `t`, where it is a `Dataset`.
pub fn rows_of(t: &Ty) -> Option<&Ty> {
    match t {
        Ty::Named(n, args) if n == "Dataset" => args.first(),
        _ => None,
    }
}

const HOW: &str = "an eval runs over a file of rows with their right answers: `foreach (row in Dataset.Csv<Labelled>(\"evals/routing.csv\"))`, or `Dataset.Jsonl<Labelled>` for one JSON object to a line";

impl Checker<'_> {
    /// What one row of an eval over `t` is, or C0321.
    pub(super) fn eval_row(&mut self, t: &Ty, at: Span) -> Ty {
        // With a `Dataset` of the program's own, the library's isn't here.
        let theirs = self
            .def("Dataset")
            .is_some_and(|d| std_ns::of_span(d.span).is_some_and(|ns| ns.path == std_ns::EVALS));
        if let Some(row) = rows_of(t).filter(|_| theirs) {
            return row.clone();
        }
        if !t.is_vague() && *t != Ty::Never {
            self.err(
                Diagnostic::error(
                    "C0321",
                    format!("an eval runs over a `Dataset`, not a `{t}`"),
                    at,
                )
                .with_label("not a dataset")
                .with_note(HOW),
            );
        }
        Ty::Unknown
    }

    /// Holds a call of the library's `Dataset` or `Score` to where it may be, and what it is
    /// asked for to what a file can hold. `explicit` is the type it writes, if it does.
    pub(super) fn eval_call(
        &mut self,
        name: &str,
        explicit: Option<&Ty>,
        first: Option<&Ty>,
        span: Span,
    ) {
        let of = if matches!(name, "Csv" | "Jsonl" | "Take" | "Where") {
            "Dataset"
        } else {
            "Score"
        };
        let label = format!("{of}.{name}");
        if !self.ctx.uses.in_eval {
            self.err(
                Diagnostic::error("C0321", format!("`{label}` is for an `eval`"), span)
                    .with_label("not in one")
                    .with_note("`cairn eval` reads the dataset and adds up the scores, and a program or a test has neither: a function gives its answer, and the eval that calls it scores it"),
            );
            return;
        }
        if name == "Csv" || name == "Jsonl" {
            let Some(row) = explicit else {
                self.err(
                    Diagnostic::error("C0321", "this doesn't say what a row is", span)
                        .with_label("no type here")
                        .with_note(format!(
                            "write the record a row fills, as in `{label}<Labelled>(...)`"
                        )),
                );
                return;
            };
            if name == "Csv" {
                if let Some(why) = self.not_a_csv_row(row) {
                    self.err(
                        Diagnostic::error(
                            "C0321",
                            format!("a line of a CSV file can't fill a `{row}`: {why}"),
                            span,
                        )
                        .with_label("not a row of a table")
                        .with_note("a cell is a `string`, a number, a `bool` or a case of an enum that carries nothing, and one with `?` may be empty; for anything else, `Dataset.Jsonl` reads one JSON object to a line"),
                    );
                }
            }
        }
        if name == "Within" {
            if let Some(t) = first.filter(|t| !t.is_vague() && !t.is_numeric()) {
                self.err(
                    Diagnostic::error(
                        "C0321",
                        format!("`Score.Within` compares numbers, not a `{t}`"),
                        span,
                    )
                    .with_label("not a number")
                    .with_note("`Score.Exact` compares anything else"),
                );
            }
        }
    }

    /// Why a line of a CSV file can't be a `t`, if it can't.
    fn not_a_csv_row(&self, t: &Ty) -> Option<String> {
        if t.is_vague() {
            return None;
        }
        let record = match t {
            Ty::Named(n, _) => self.def(n).filter(|d| d.kind == DefKind::Record),
            _ => None,
        };
        let Some(def) = record else {
            return Some("a row is a record, with a field for each column".into());
        };
        if def.fields.is_empty() {
            return Some("it has no fields".into());
        }
        let filled = match t {
            Ty::Named(n, args) => self.type_subst(n, args),
            _ => Vec::new(),
        };
        def.fields.iter().find_map(|f| {
            let ty = f.ty.subst(&filled);
            let one = match &ty {
                Ty::Option(x) => &**x,
                x => x,
            };
            let holds = one.is_vague()
                || one.is_numeric()
                || matches!(one, Ty::Str | Ty::Bool)
                || matches!(one, Ty::Named(n, _) if self.def(n).is_some_and(|d| {
                    d.kind == DefKind::Enum && d.cases.iter().all(|c| c.fields.is_none())
                }));
            (!holds).then(|| format!("`{}`'s `{}` is a `{ty}`", short(&def.name), f.name))
        })
    }
}
