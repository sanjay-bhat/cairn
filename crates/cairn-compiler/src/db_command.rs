//! `cairn db` (decisions 0113 and 0137): what was asked, and the text Node is given to do it.
//! The native command and npm's both ask here, so they say and do the same.

use crate::broken::Broken;
use crate::db::Database;
use crate::diag::{json_str, SourceFile};
use crate::manifest::{manifest, Manifest};
use crate::project::Role;
use crate::sql::{Looks, Losses};

/// What `cairn db` can do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Does {
    /// Says what the migrations would do to the database, or applies them.
    #[default]
    Migrate,
    /// Copies the database as it is, while others use it.
    Backup,
    /// Says which of the program's queries read a whole table to find a few rows.
    Plans,
}

/// What was asked of `cairn db`.
#[derive(Debug, Default, PartialEq)]
pub struct Asked {
    pub does: Does,
    /// `migrate`: apply them.
    pub apply: bool,
    /// `backup`: where the copy goes, a file or a folder.
    pub to: Option<String>,
    pub json: bool,
    /// The project's folder, or one in it. The folder the command is run in, if none is named.
    pub folder: Option<String>,
}

impl Does {
    const ALL: [Does; 3] = [Does::Migrate, Does::Backup, Does::Plans];

    pub fn name(self) -> &'static str {
        match self {
            Does::Migrate => "migrate",
            Does::Backup => "backup",
            Does::Plans => "plans",
        }
    }

    pub fn usage(self) -> &'static str {
        match self {
            Does::Migrate => "cairn db migrate [--apply] [--format text|json] [project folder]",
            Does::Backup => {
                "cairn db backup [--to file or folder] [--format text|json] [project folder]"
            }
            Does::Plans => "cairn db plans [--format text|json] [project folder]",
        }
    }

    /// What it needs of Node, as `cairn run` says what it does.
    pub fn needs(self) -> String {
        format!(
            "`cairn db {}` needs Node.js 24.20 or later (https://nodejs.org), which has the database.",
            self.name()
        )
    }
}

/// Reads what follows `cairn db`. What is wrong with it is told in full.
pub fn asked(args: &[String]) -> Result<Asked, String> {
    let all = || {
        let each: Vec<&str> = Does::ALL.iter().map(|d| d.usage()).collect();
        format!("Usage: {}", each.join("\n       "))
    };
    let (does, rest) = match args.split_first() {
        Some((first, rest)) => match Does::ALL.into_iter().find(|d| d.name() == first) {
            Some(does) => (does, rest),
            None => {
                return Err(format!(
                "error: `cairn db` has no `{first}`: it has `migrate`, `backup` and `plans`. {}\n",
                all()
            ))
            }
        },
        None => return Err(format!("error: say what `cairn db` is to do. {}\n", all())),
    };
    let wrong = |why: String| Err(format!("error: {why}. Usage: {}\n", does.usage()));
    let mut asked = Asked {
        does,
        ..Asked::default()
    };
    let mut rest = rest.iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--apply" if does == Does::Migrate => asked.apply = true,
            "--to" if does == Does::Backup => match rest.next() {
                Some(to) if !to.is_empty() && !to.starts_with('-') => asked.to = Some(to.clone()),
                _ => return wrong("`--to` takes where the copy goes, a file or a folder".into()),
            },
            "--format" => match rest.next().map(String::as_str) {
                Some("text") => asked.json = false,
                Some("json") => asked.json = true,
                other => {
                    let given = other.unwrap_or("");
                    return Err(format!(
                        "error: `--format` takes `text` or `json`, not `{given}`\n"
                    ));
                }
            },
            a if a.starts_with('-') => return wrong(format!("unknown option `{a}`")),
            a if asked.folder.is_some() => {
                return wrong(format!("it takes one project's folder, not `{a}` too"))
            }
            a => asked.folder = Some(a.to_string()),
        }
    }
    Ok(asked)
}

/// What is said where no project is: `at` is the folder named, or `.`.
pub fn no_project(asked: &Asked, at: &str) -> String {
    format!(
        "error: there is no `cairn.toml` in or above {at}, and a database is a project's\nhelp: run it in the project's folder, or name that: `cairn db {} my-project`\n",
        asked.does.name()
    )
}

/// What a command knows of a project: its `cairn.toml` as text, that file's path as a message
/// shows it, and its folder's whole path.
pub struct Project<'a> {
    pub manifest: &'a str,
    pub shown: &'a str,
    pub root: &'a str,
}

/// The manifest of a project that has a database, or what to say.
fn with_database(project: &Project) -> Result<Manifest, String> {
    let shown = project.shown;
    let m = manifest(project.manifest).map_err(|why| format!("error: {shown}: {why}\n"))?;
    if m.database.is_none() {
        return Err(format!(
            "error: {shown}: this project has no database\nhelp: name its file there:\n      [database]\n      dialect = \"sqlite\"\n      file = \"data/{}.db\"\n",
            m.name
        ));
    }
    Ok(m)
}

fn list<T>(items: impl IntoIterator<Item = T>, f: impl Fn(T) -> String) -> String {
    let all: Vec<String> = items.into_iter().map(f).collect();
    format!("[{}]", all.join(","))
}

/// The module for `migrate` and `backup`, for `node --input-type=module -` to read. The
/// migrations, which `read` gives as `migrations::database` takes them, are checked here,
/// before any of it runs. A backup doesn't read them: it is wanted most when something is
/// wrong.
pub fn script(
    asked: &Asked,
    project: &Project,
    read: impl FnOnce() -> Result<Vec<(String, String)>, Broken>,
) -> Result<String, String> {
    let Project { shown, root, .. } = project;
    let database = with_database(project)?.database.expect("it has one");
    // Where the project is, as every path here is shown: `` or `../`.
    let at = shown.strip_suffix("cairn.toml").unwrap_or("");
    let migrations = match asked.does {
        Does::Migrate => {
            read()
                .and_then(crate::migrations::database)
                .map_err(|why| format!("error: {why}\n"))?
                .migrations
        }
        _ => Vec::new(),
    };
    let migrations = list(&migrations, |m| {
        let Losses {
            destroys,
            deletes,
            updates,
        } = crate::with_big_stack(|| crate::sql::losses(&m.text));
        let names = |names: Vec<String>| list(names, |n| json_str(&n));
        format!(
            "{{\"number\":{},\"name\":{},\"text\":{},\"destroys\":{},\"deletes\":{},\"updates\":{}}}",
            m.number,
            json_str(&m.name),
            json_str(&m.text),
            names(destroys),
            names(deletes),
            names(updates)
        )
    });
    let or_null = |s: &Option<String>| s.as_deref().map_or("null".into(), json_str);
    let given = format!(
        "{{\"does\":\"{}\",\"file\":{},\"root\":{},\"shown\":{},\"folder\":{},\"migrations\":{migrations},\"apply\":{},\"to\":{},\"json\":{},\"named\":{},\"needs\":{}}}",
        asked.does.name(),
        json_str(&database.file),
        json_str(root),
        json_str(&format!("{at}{}", database.file)),
        json_str(&format!("{at}db")),
        asked.apply,
        or_null(&asked.to),
        asked.json,
        or_null(&asked.folder),
        json_str(&asked.does.needs()),
    );
    Ok(crate::codegen::db_command(&given))
}

/// The module for `plans`: every query of the program, with where each is written and what it
/// looks for. `db` holds the project, whose files have to check: a query that doesn't has no
/// plan. A test's queries aren't the program's.
pub fn plans(asked: &Asked, project: &Project, db: &Database) -> Result<String, String> {
    with_database(project)?;
    let layout = db.layout().expect("it holds a project");
    let mut said = String::new();
    let mut errors = 0;
    // By its text: one that is written in three places has one plan.
    let mut queries: Vec<(String, &'static str, Vec<Looks>, Vec<String>)> = Vec::new();
    for m in layout.members.iter().filter(|m| m.role != Role::Test) {
        let source = SourceFile::new(m.path.clone(), db.text(&m.path).to_string());
        for d in db.diagnostics(&m.path).iter().filter(|d| d.is_error()) {
            errors += 1;
            said.push_str(&d.render(&source));
            said.push('\n');
        }
        for (span, s) in db.analysis(&m.path).types.statements() {
            let (line, column) = source.line_col(span.local().start);
            let at = format!("[{},{line},{column}]", json_str(&m.path));
            match queries.iter_mut().find(|q| q.0 == s.sql) {
                Some(q) => q.3.push(at),
                None => queries.push((s.sql.clone(), s.does, s.looks.clone(), vec![at])),
            }
        }
    }
    if errors > 0 {
        let them = if errors == 1 { "it is" } else { "they are" };
        let count = if errors == 1 {
            "1 error".to_string()
        } else {
            format!("{errors} errors")
        };
        return Err(format!(
            "{said}error: the project has {count}, and its queries have no plan until {them} put right\n"
        ));
    }
    let queries = list(&queries, |(sql, does, looks, at)| {
        let columns = |of: &[(Option<String>, String)]| {
            list(of, |(table, column)| {
                let table = table.as_deref().map_or("null".into(), json_str);
                format!("[{table},{}]", json_str(column))
            })
        };
        let looks = list(looks, |l| {
            format!(
                "{{\"from\":{},\"filtered\":{},\"limited\":{},\"sorted\":{},\"equal\":{},\"range\":{},\"either\":{},\"order\":{}}}",
                list(&l.from, |(called, table)| format!("[{},{}]", json_str(called), json_str(table))),
                l.filtered,
                l.limited,
                l.sorted,
                columns(&l.equal),
                columns(&l.range),
                columns(&l.either),
                columns(&l.order)
            )
        });
        format!(
            "{{\"sql\":{},\"does\":\"{does}\",\"looks\":{looks},\"at\":[{}]}}",
            json_str(sql),
            at.join(",")
        )
    });
    let migrations = layout.database.iter().flat_map(|d| &d.migrations);
    let given = format!(
        "{{\"does\":\"plans\",\"queries\":{queries},\"migrations\":{},\"reserved\":{},\"json\":{},\"needs\":{}}}",
        list(migrations, |m| format!(
            "{{\"number\":{},\"name\":{},\"text\":{}}}",
            m.number,
            json_str(&m.name),
            json_str(&m.text)
        )),
        json_str(crate::sql::reserved_words()),
        asked.json,
        json_str(&asked.does.needs()),
    );
    Ok(crate::codegen::db_command(&given))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(args: &[&str]) -> Result<Asked, String> {
        asked(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn what_was_asked_is_read_and_anything_else_is_told() {
        let all = of(&["migrate", "--apply", "--format", "json", "shop"]).unwrap();
        assert!(all.apply && all.json && all.folder.as_deref() == Some("shop"));
        assert_eq!(of(&["migrate"]).unwrap(), Asked::default());
        let copy = of(&["backup", "--to", "/mnt/copies", "shop"]).unwrap();
        assert_eq!(copy.does, Does::Backup);
        assert_eq!(copy.to.as_deref(), Some("/mnt/copies"));
        assert_eq!(of(&["plans"]).unwrap().does, Does::Plans);
        for (args, part) in [
            (&[][..], "say what"),
            (
                &["status"],
                "no `status`: it has `migrate`, `backup` and `plans`",
            ),
            (&["backup", "--apply"], "unknown option `--apply`"),
            (&["backup", "--to"], "`--to` takes where the copy goes"),
            (
                &["backup", "--to", "--format"],
                "`--to` takes where the copy goes",
            ),
            (&["migrate", "--to", "x"], "unknown option `--to`"),
            (&["plans", "--apply"], "unknown option `--apply`"),
            (&["migrate", "--force"], "unknown option `--force`"),
            (&["migrate", "a", "b"], "not `b` too"),
            (&["migrate", "--format"], "`text` or `json`"),
            (&["migrate", "--format", "xml"], "not `xml`"),
        ] {
            let why = of(args).unwrap_err();
            assert!(why.starts_with("error: ") && why.contains(part), "{why}");
        }
    }

    #[test]
    fn the_migrations_are_checked_before_there_is_anything_to_run() {
        let toml = "[package]\nname = \"shop\"\n[database]\ndialect = \"sqlite\"\nfile = \"data/shop.db\"\n";
        let made = |manifest: &str, files: &[(&str, &str)]| {
            let own = |(a, b): &(&str, &str)| (a.to_string(), b.to_string());
            let files = files.iter().map(own).collect();
            let project = Project {
                manifest,
                shown: "../cairn.toml",
                root: "/srv/shop",
            };
            script(&Asked::default(), &project, || Ok(files))
        };
        let table = "create table a (id integer primary key, b text) strict;";
        let whole = made(toml, &[("db/0001-a.sql", table)]).unwrap();
        for part in [
            "const GIVEN = {\"does\":\"migrate\",\"file\":\"data/shop.db\",\"root\":\"/srv/shop\",\"shown\":\"../data/shop.db\",\"folder\":\"../db\"",
            "\"name\":\"0001-a\"",
            "const migrate = async",
            "const dbApply = async",
            "migrate: dbMigrate",
        ] {
            assert!(whole.contains(part), "{part}");
        }
        // Joined, it imports and exports nothing of its own, and has no program's part.
        assert!(!whole.contains("db-sqlite.mjs\"") && !whole.contains("\nexport {"));
        assert!(!whole.contains("const makeDb"));
        let drops = "alter table a drop column b;";
        let why = made(toml, &[("db/0001-a.sql", table), ("db/0002-b.sql", drops)]).unwrap_err();
        assert!(
            why.starts_with("error: db/0002-b.sql:1:1: this destroys what is in `a.b`\n  help: ")
                && why.contains("`-- destroys: a.b`"),
            "{why}"
        );
        let why = made("[package]\nname = \"shop\"\n", &[]).unwrap_err();
        assert!(
            why.contains("has no database\nhelp: ") && why.contains("[database]"),
            "{why}"
        );
        assert!(made("nonsense", &[]).unwrap_err().contains("cairn.toml: "));
    }
}
