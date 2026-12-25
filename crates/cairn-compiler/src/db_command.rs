//! `cairn db migrate` (decision 0113): what was asked, and the text Node is given to do it.
//! The native command and npm's both ask here, so they say and do the same.

use crate::diag::json_str;
use crate::manifest::manifest;
use crate::sql::Losses;

const USAGE: &str = "Usage: cairn db migrate [--apply] [--format text|json] [project folder]";

/// What it needs of Node, as `cairn run` says what it does.
pub const NEEDS: &str =
    "`cairn db migrate` needs Node.js 24.15 or later (https://nodejs.org), which has the database.";

/// What was asked of `cairn db`.
#[derive(Debug, Default, PartialEq)]
pub struct Asked {
    pub apply: bool,
    pub json: bool,
    /// The project's folder, or one in it. The folder the command is run in, if none is named.
    pub folder: Option<String>,
}

/// Reads what follows `cairn db`. What is wrong with it is told in full.
pub fn asked(args: &[String]) -> Result<Asked, String> {
    let wrong = |why: String| Err(format!("error: {why}. {USAGE}\n"));
    let rest = match args.split_first() {
        Some((first, rest)) if first == "migrate" => rest,
        Some((first, _)) => return wrong(format!("`cairn db` has no `{first}`: it has `migrate`")),
        None => return wrong("say what `cairn db` is to do".into()),
    };
    let mut asked = Asked::default();
    let mut rest = rest.iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--apply" => asked.apply = true,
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
pub fn no_project(at: &str) -> String {
    format!(
        "error: there is no `cairn.toml` in or above {at}, and a database is a project's\nhelp: run it in the project's folder, or name that: `cairn db migrate my-project`\n"
    )
}

/// What a command knows of a project: its `cairn.toml` as text, that file's path as a message
/// shows it, and its folder's whole path.
pub struct Project<'a> {
    pub manifest: &'a str,
    pub shown: &'a str,
    pub root: &'a str,
}

/// The module that does what was asked, for `node --input-type=module -` to read. The
/// migrations, which `read` gives as `migrations::database` takes them, are checked here,
/// before any of it runs.
pub fn script(
    asked: &Asked,
    project: &Project,
    read: impl FnOnce() -> Result<Vec<(String, String)>, String>,
) -> Result<String, String> {
    let Project { shown, root, .. } = project;
    let m = manifest(project.manifest).map_err(|why| format!("error: {shown}: {why}\n"))?;
    let Some(database) = m.database else {
        return Err(format!(
            "error: {shown}: this project has no database\nhelp: name its file there:\n      [database]\n      dialect = \"sqlite\"\n      file = \"data/{}.db\"\n",
            m.name
        ));
    };
    let made = read()
        .and_then(crate::migrations::database)
        .map_err(|why| format!("error: {why}\n"))?;
    // Where the project is, as every path here is shown: `` or `../`.
    let at = shown.strip_suffix("cairn.toml").unwrap_or("");
    let list = |names: &[String]| {
        let all: Vec<String> = names.iter().map(|n| json_str(n)).collect();
        format!("[{}]", all.join(","))
    };
    let migrations = made.migrations.iter().map(|m| {
        let Losses {
            destroys,
            deletes,
            updates,
        } = crate::with_big_stack(|| crate::sql::losses(&m.text));
        format!(
            "{{\"number\":{},\"name\":{},\"text\":{},\"destroys\":{},\"deletes\":{},\"updates\":{}}}",
            m.number,
            json_str(&m.name),
            json_str(&m.text),
            list(&destroys),
            list(&deletes),
            list(&updates)
        )
    });
    let again = asked
        .folder
        .as_ref()
        .map_or(String::new(), |f| format!(" {f}"));
    let given = format!(
        "{{\"file\":{},\"root\":{},\"shown\":{},\"folder\":{},\"migrations\":[{}],\"apply\":{},\"json\":{},\"again\":{},\"needs\":{}}}",
        json_str(&database.file),
        json_str(root),
        json_str(&format!("{at}{}", database.file)),
        json_str(&format!("{at}db")),
        migrations.collect::<Vec<_>>().join(","),
        asked.apply,
        asked.json,
        json_str(&again),
        json_str(NEEDS),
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
        for (args, part) in [
            (&[][..], "say what"),
            (&["status"], "no `status`"),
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
            "const GIVEN = {\"file\":\"data/shop.db\",\"root\":\"/srv/shop\",\"shown\":\"../data/shop.db\",\"folder\":\"../db\"",
            "\"name\":\"0001-a\"",
            "const migrate = async",
            "const dbApply = async",
            "await dbMigrate(GIVEN)",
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
