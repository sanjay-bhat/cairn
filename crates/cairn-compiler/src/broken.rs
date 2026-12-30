//! A project that can't be read (decision 0124): what is wrong with its `cairn.toml`, its
//! migrations, its folders or the modules it pins, each as an error with a code and a place.
//! None of its programs is checked then: without its tables and its other files, each would
//! be told of mistakes it doesn't have.

use crate::diag::{json_str, Diagnostic, SourceFile, Span};
use std::ops::Range;

/// The code of every one.
pub const CODE: &str = "C0315";

/// One mistake: the file it is in, the error, and the line the commands print for it.
#[derive(Clone, Debug)]
struct Wrong {
    file: SourceFile,
    error: Diagnostic,
    said: String,
}

/// A message with nothing in it that a terminal would obey, or that hides itself: it holds a
/// file's name and its words, and the project may be someone else's.
pub fn shown(message: &str) -> String {
    let hidden = |c: char| c != '\n' && (c.is_control() || crate::syntax::lexer::invisible(c));
    message
        .chars()
        .map(|c| if hidden(c) { '?' } else { c })
        .collect()
}

/// What is wrong with a project, at least one mistake.
#[derive(Clone, Debug)]
pub struct Broken(Vec<Wrong>);

impl Broken {
    /// A mistake at no place in particular: a file that isn't there, a folder's name. `said`
    /// is what a command prints, and `file` the one to look in.
    pub fn new(file: &str, said: impl Into<String>) -> Broken {
        Broken::at(file, "", 0..0, said)
    }

    /// A mistake in `file`, whose text is `text`, at `at`. The text is never shown: a line of
    /// a manifest may hold a key somebody put there by mistake.
    pub fn at(file: &str, text: &str, at: Range<usize>, said: impl Into<String>) -> Broken {
        let said = shown(&said.into());
        let end = at.end.min(text.len());
        let file = SourceFile::new(shown(file), text);
        let span = Span::new(at.start.min(end), end);
        // What to do comes on a line of its own, and is a note.
        let (what, help) = match said.split_once("\nhelp: ") {
            Some((what, help)) => (what, Some(help)),
            None => match said.split_once("\n  help: ") {
                Some((what, help)) => (what, Some(help)),
                None => (said.as_str(), None),
            },
        };
        // The place is said beside the message, so it isn't in it too.
        let (line, column) = file.line_col(span.start);
        let what = what
            .strip_prefix(&format!("{}:{line}:{column}: ", file.name))
            .or_else(|| what.strip_prefix(&format!("{}: ", file.name)))
            .unwrap_or(what);
        let error = Diagnostic::error(CODE, what, span).with_notes(help.map(str::to_string));
        Broken(vec![Wrong { file, error, said }])
    }

    /// All the mistakes of several, or `None` of none.
    pub fn all(of: impl IntoIterator<Item = Broken>) -> Option<Broken> {
        let all: Vec<Wrong> = of.into_iter().flat_map(|b| b.0).collect();
        (!all.is_empty()).then_some(Broken(all))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Each as an error for the top of another file of the project, which an editor has open:
    /// what is wrong isn't in that file, and the message says where it is.
    pub fn elsewhere(&self) -> Vec<Diagnostic> {
        let one = |w: &Wrong| {
            let said = format!(
                "the project can't be read, so this file isn't checked: {}",
                w.said
            );
            Diagnostic::error(CODE, said, Span::new(0, 0))
        };
        self.0.iter().map(one).collect()
    }

    /// Each as the diagnostics of `--format json` are.
    pub fn diagnostics(&self) -> Vec<String> {
        self.0.iter().map(|w| w.error.to_json(&w.file)).collect()
    }

    /// `cairn check --format json` of a project that can't be read: no file was checked.
    pub fn report(&self) -> String {
        format!(
            "{{\"checked\":0,\"errors\":{},\"warnings\":0,\"diagnostics\":[{}]}}\n",
            self.0.len(),
            self.diagnostics().join(",")
        )
    }

    /// The same as text, with the code to look up, and the place wherever there is one.
    pub fn text(&self) -> String {
        let one = |w: &Wrong| {
            let (name, span) = (&w.file.name, w.error.span);
            let (line, column) = w.file.line_col(span.start);
            let place = format!("{name}:{line}:{column}: ");
            let said = match w.said.strip_prefix(&format!("{name}: ")) {
                Some(rest) if span.end > span.start => format!("{place}{rest}"),
                _ => w.said.clone(),
            };
            format!("error[{CODE}]: {said}\n")
        };
        self.0.iter().map(one).collect()
    }

    /// The answer of the npm compiler's `check`: what to print, either way.
    pub fn reply(&self) -> String {
        format!(
            "{{\"ok\":false,\"stderr\":{},\"report\":{}}}",
            json_str(&self.text()),
            json_str(&self.report())
        )
    }
}

/// As the other commands print it, after their own `error: `.
impl std::fmt::Display for Broken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let said: Vec<&str> = self.0.iter().map(|w| w.said.as_str()).collect();
        f.write_str(&said.join("\n"))
    }
}

impl From<Broken> for String {
    fn from(broken: Broken) -> String {
        broken.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    const TOML: &str =
        "\u{feff}[package]\nname = \"shop\"\n\n[database]\n  dialect = \"mysql\" # ours\n";

    #[test]
    fn a_mistake_in_a_manifest_is_an_error_with_its_line() {
        let broken = crate::manifest::read(TOML, "shop/cairn.toml").unwrap_err();
        let said = "`dialect` in `[database]` is `\"sqlite\"`, not `\"mysql\"`";
        assert_eq!(broken.to_string(), format!("shop/cairn.toml: {said}"));
        assert_eq!(
            broken.text(),
            format!("error[C0315]: shop/cairn.toml:5:3: {said}\n")
        );
        let report = json::parse(broken.report().trim()).unwrap();
        assert_eq!(report.get("checked").as_u32(), Some(0));
        assert_eq!(report.get("errors").as_u32(), Some(1));
        let d = &report.get("diagnostics").as_array()[0];
        assert_eq!(d.get("code").as_str(), Some(CODE));
        assert_eq!(d.get("message").as_str(), Some(said));
        assert_eq!(d.get("file").as_str(), Some("shop/cairn.toml"));
        let (start, end) = (d.get("span").get("start"), d.get("span").get("end"));
        let place = start.as_u32().unwrap() as usize..end.as_u32().unwrap() as usize;
        assert_eq!(&TOML[place], "dialect = \"mysql\"");
    }

    #[test]
    fn what_is_wrong_with_the_whole_file_has_no_line() {
        let broken = crate::manifest::read("[package]\nversion = \"1.0.0\"\n", "cairn.toml");
        let broken = broken.unwrap_err();
        assert_eq!(
            broken.text(),
            "error[C0315]: cairn.toml: it has no `name` under `[package]`\n"
        );
        assert!(broken.report().contains("\"start\":0,\"end\":0,\"line\":1"));
    }

    /// A key put where its name belongs isn't repeated, in the message or beside it.
    #[test]
    fn a_line_that_may_hold_a_key_is_never_shown() {
        let toml = "[package]\nname = \"shop\"\n\n[run.secrets]\nsk_demo_1234\n";
        let broken = crate::manifest::read(toml, "cairn.toml").unwrap_err();
        for said in [broken.to_string(), broken.text(), broken.report()] {
            assert!(!said.contains("sk_demo"), "{said}");
        }
        assert!(
            broken.text().contains("cairn.toml:5:1: "),
            "{}",
            broken.text()
        );
    }

    #[test]
    fn every_mistake_of_the_migrations_is_told_and_what_to_do_is_a_note() {
        let file = |name: &str, text: &str| (format!("db/{name}"), text.to_string());
        let files = vec![
            file(
                "0001-a.sql",
                "create table a (id integer primary key, n texxt) strict;\n",
            ),
            file("0002-b.sql", "alter table nothere add column x text;\n"),
        ];
        let broken = crate::migrations::database(files).unwrap_err();
        let report = json::parse(broken.report().trim()).unwrap();
        let all = report.get("diagnostics").as_array();
        assert_eq!(all.len(), broken.len());
        assert_eq!(report.get("errors").as_u32(), Some(all.len() as u32));
        assert_eq!(all[0].get("file").as_str(), Some("db/0001-a.sql"));
        assert_eq!(all[0].get("span").get("column").as_u32(), Some(43));
        for d in all {
            let message = d.get("message").as_str().unwrap();
            assert!(
                !message.contains("help:") && !message.contains(".sql:"),
                "{message}"
            );
        }
    }

    /// A project may be somebody else's, and a terminal obeys what it is sent.
    #[test]
    fn nothing_a_terminal_would_obey_is_printed() {
        let toml = "[package]\nname = \"shop\"\n\u{1b}]0;mine\u{7}\u{202e}\n";
        let broken = crate::manifest::read(toml, "a\u{1b}[2J/cairn.toml").unwrap_err();
        for said in [broken.to_string(), broken.text()] {
            assert!(said.contains("a?[2J/cairn.toml"), "{said}");
            let hidden = |c: char| c == '\u{1b}' || c == '\u{7}' || c == '\u{202e}';
            assert!(!said.contains(hidden), "{said:?}");
        }
    }

    #[test]
    fn a_later_cairn_says_what_to_do_as_a_note() {
        let broken = Broken::at(
            "cairn.toml",
            "x",
            0..1,
            "cairn.toml: too old\nhelp: use a newer one",
        );
        assert!(broken.report().contains("\"message\":\"too old\""));
        assert!(broken.report().contains("\"notes\":[\"use a newer one\"]"));
    }
}
