//! A project's database as its programs are checked against it (decision 0113): the files in
//! its `db` folder, `0001-orders.sql` and on, and the schema they make. The commands read the
//! files; what is here is pure, so the compiler built for npm does the same with them.

use crate::sql::{Migration, Schema};
use std::sync::Arc;

/// One file of `db`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MigrationFile {
    pub number: u32,
    /// Its file's name, without the `.sql`: `0001-orders`.
    pub name: String,
    pub text: String,
    /// What the module and the database know it by (`digest`).
    pub sha256: String,
}

/// The database of a project whose `cairn.toml` has `[database]`.
#[derive(Clone)]
pub struct Database {
    /// In the order of their numbers.
    pub migrations: Vec<MigrationFile>,
    /// What they make.
    pub schema: Arc<Schema>,
}

// The migrations say all there is to say of the schema.
impl PartialEq for Database {
    fn eq(&self, other: &Database) -> bool {
        self.migrations == other.migrations
    }
}
impl Eq for Database {}
impl std::hash::Hash for Database {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.migrations.hash(state);
    }
}
impl std::fmt::Debug for Database {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_list()
            .entries(self.migrations.iter().map(|m| &m.name))
            .finish()
    }
}

/// The hash of a migration's text, with each `\r\n` made a `\n` first, as `db-sqlite.mjs`
/// has it: git on Windows writes one for the other.
fn digest(text: &str) -> String {
    let hash = crate::tools::sha256(text.replace("\r\n", "\n").as_bytes());
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

/// `0001-orders.sql` as its number and its name.
fn named(file: &str) -> Option<(u32, &str)> {
    let name = file.strip_suffix(".sql")?;
    let (digits, rest) = name.split_once('-')?;
    let word = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if digits.len() < 4 || rest.is_empty() || !rest.chars().all(word) {
        return None;
    }
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((digits.parse().ok().filter(|n| *n > 0)?, name))
}

/// Whether a file of `db` is meant as a migration. `0002-b.SQL` is, and is told that it is
/// named wrongly: left out in silence, its tables would be missing.
pub fn is_sql(file: &str) -> bool {
    let ending = file.len().checked_sub(4).and_then(|at| file.get(at..));
    ending.is_some_and(|e| e.eq_ignore_ascii_case(".sql"))
}

/// A message with nothing in it that a terminal would obey, or that hides itself: it holds a
/// file's name and its words, and the project may be someone else's.
fn shown(message: &str) -> String {
    let hidden = |c: char| c != '\n' && (c.is_control() || crate::syntax::lexer::invisible(c));
    message
        .chars()
        .map(|c| if hidden(c) { '?' } else { c })
        .collect()
}

/// The database the files of `db` make, each a path as a message shows it and its text. A
/// file that isn't `.sql` is none of its business.
pub fn database(files: Vec<(String, String)>) -> Result<Database, String> {
    made(files).map_err(|why| shown(&why))
}

fn made(files: Vec<(String, String)>) -> Result<Database, String> {
    let mut migrations: Vec<(String, MigrationFile)> = Vec::new();
    for (path, text) in files {
        let file = path.rsplit(['/', '\\']).next().unwrap_or(&path);
        if !is_sql(file) {
            continue;
        }
        let Some((number, name)) = named(file) else {
            return Err(format!(
                "{path}: a migration's file is named by its number, from 0001, and what it does, like `0001-orders.sql`"
            ));
        };
        if text.starts_with('\u{feff}') {
            return Err(format!(
                "{path}: it starts with a byte order mark, which nobody can see and SQL doesn't know: save it as UTF-8 without one"
            ));
        }
        let made = MigrationFile {
            number,
            name: name.to_string(),
            sha256: digest(&text),
            text,
        };
        migrations.push((path, made));
    }
    migrations.sort_by(|a, b| (a.1.number, &a.0).cmp(&(b.1.number, &b.0)));
    let given: Vec<Migration> = migrations
        .iter()
        .map(|(_, m)| Migration {
            number: m.number,
            name: &m.name,
            text: &m.text,
        })
        .collect();
    let schema = crate::with_big_stack(|| Schema::from_migrations(&given)).map_err(|errors| {
        let said = errors.iter().map(|(i, e)| {
            let (path, m) = &migrations[*i];
            let source = crate::diag::SourceFile::new(path.clone(), m.text.clone());
            let (line, column) = source.line_col(e.at.range.start as u32);
            let help = e.help.as_ref().map(|h| format!("\n  help: {h}"));
            format!(
                "{path}:{line}:{column}: {}{}",
                e.message,
                help.unwrap_or_default()
            )
        });
        said.collect::<Vec<_>>().join("\n")
    })?;
    Ok(Database {
        migrations: migrations.into_iter().map(|(_, m)| m).collect(),
        schema: Arc::new(schema),
    })
}

impl Database {
    /// The migrations as the loader takes them to make a test's database: JSON.
    pub fn for_tests(&self) -> String {
        let json = crate::diag::json_str;
        let each = self.migrations.iter().map(|m| {
            format!(
                "{{\"number\":{},\"name\":{},\"text\":{}}}",
                m.number,
                json(&m.name),
                json(&m.text)
            )
        });
        format!("[{}]", each.collect::<Vec<_>>().join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(files: &[(&str, &str)]) -> Result<Database, String> {
        let own = |(a, b): &(&str, &str)| (a.to_string(), b.to_string());
        database(files.iter().map(own).collect())
    }

    #[test]
    fn a_folder_of_migrations_makes_a_schema() {
        let db = of(&[
            ("db/0002-more.sql", "alter table a add column c text;"),
            ("db/README.md", "not SQL"),
            (
                "db/0001-first.sql",
                "create table a (id integer primary key) strict;",
            ),
        ])
        .unwrap();
        let names: Vec<&str> = db.migrations.iter().map(|m| &*m.name).collect();
        assert_eq!(names, ["0001-first", "0002-more"]);
        assert_eq!(db.schema.table("a").unwrap().columns.len(), 2);
        assert!(of(&[]).unwrap().migrations.is_empty());
    }

    #[test]
    fn a_wrong_file_is_named_with_its_line() {
        for file in [
            "orders.sql",
            "1-a.sql",
            "0000-a.sql",
            "0001.sql",
            "0001-a b.sql",
            "0002-b.SQL",
        ] {
            let why = of(&[(&format!("db/{file}"), "")]).unwrap_err();
            assert!(why.starts_with(&format!("db/{file}: ")), "{why}");
        }
        let why = of(&[("db/0001-a.sql", "create table a (\n  id integr\n) strict;")]);
        assert!(why.unwrap_err().starts_with("db/0001-a.sql:2:6: "));
        let one = "create table a (id integer primary key) strict;";
        let two = "create table b (id integer primary key) strict;";
        let why = of(&[("db/0001-a.sql", one), ("db/0001-b.sql", two)]);
        assert!(why.unwrap_err().contains("the same number"));
    }

    // The review of 25 December 2026.
    #[test]
    fn a_wrong_file_cant_speak_to_the_terminal() {
        let bad = "create table a (\"\u{1b}[2J\u{202e}b\" integr) strict;";
        let why = of(&[("db/0001-a.sql", bad)]).unwrap_err();
        assert!(!why.contains(['\u{1b}', '\u{202e}']), "{why:?}");
        let why = of(&[("db/\u{1b}[31m.sql", "")]).unwrap_err();
        assert!(why.starts_with("db/?[31m.sql: "), "{why:?}");
        let marked = "\u{feff}create table a (id integer primary key) strict;";
        let why = of(&[("db/0001-a.sql", marked)]).unwrap_err();
        assert!(why.contains("byte order mark"), "{why}");
    }

    // git on Windows writes `\r\n` for `\n`: the migration is the same one.
    #[test]
    fn a_line_ending_doesnt_change_a_migrations_hash() {
        let text = "create table a (id integer primary key) strict;\n-- done\n";
        let one = of(&[("db/0001-a.sql", text)]).unwrap();
        let two = of(&[("db/0001-a.sql", &text.replace('\n', "\r\n"))]).unwrap();
        assert_eq!(one.migrations[0].sha256, two.migrations[0].sha256);
        assert_eq!(two.schema.tables().count(), 1);
        // What the host's half gives for the same text (`scripts/test-db-transactions.mjs`).
        assert_eq!(
            digest("-- a\r\ncreate table t (id integer primary key) strict;\n"),
            "9e19d854d037ad902b2b0b982cbddbaf9693bbd3439b961de4f749c016667560"
        );
    }
}
