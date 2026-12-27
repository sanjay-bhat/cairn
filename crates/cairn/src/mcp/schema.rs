//! The `schema` tool (decision 0113): the tables a project's migrations make. They are worked
//! out from the files in its `db` folder, as the compiler does to check a query. The database
//! is never opened, nor its file looked for, so an agent that asks sees no data.

use super::{budget_arg, cut_noted, inside, with, within, Answer, Server, LIST_BUDGET};
use cairn_compiler::json::{obj, Value};
use cairn_compiler::sql::{OnChange, Schema, Table};

fn names(list: &[String]) -> Value {
    Value::from(list.iter().map(|n| n.as_str().into()).collect::<Vec<_>>())
}

/// What happens to a row when the one it refers to goes, where that isn't "it can't go".
fn on(change: OnChange) -> Option<&'static str> {
    match change {
        OnChange::NoAction | OnChange::Restrict => None,
        OnChange::SetNull => Some("set null"),
        OnChange::SetDefault => Some("set default"),
        OnChange::Cascade => Some("cascade"),
    }
}

/// A table. What is only sometimes so, a column that can be null among it, is there where it
/// is so, which keeps an answer short.
fn table(schema: &Schema, t: &Table) -> Value {
    let columns = t.columns.iter().map(|c| {
        let mut fields = vec![
            ("name", Value::from(c.name.as_str())),
            ("type", c.ty.as_str().into()),
        ];
        for (name, so) in [
            ("null", c.nullable),
            ("default", c.default),
            ("numbered", c.numbered),
        ] {
            if so {
                fields.push((name, true.into()));
            }
        }
        with(obj([]), fields)
    });
    let mut fields = vec![
        ("name", Value::from(t.name.as_str())),
        ("columns", columns.collect::<Vec<_>>().into()),
        ("primaryKey", names(&t.primary_key)),
    ];
    if !t.unique.is_empty() {
        let sets: Vec<Value> = t.unique.iter().map(|u| names(u)).collect();
        fields.push(("unique", sets.into()));
    }
    if !t.foreign_keys.is_empty() {
        let keys = t.foreign_keys.iter().map(|k| {
            let to = match k.to.is_empty() {
                true => schema.table(&k.table).map_or(&[][..], |o| &o.primary_key),
                false => &k.to,
            };
            let mut fields = vec![
                ("columns", names(&k.columns)),
                ("table", k.table.as_str().into()),
                ("to", names(to)),
            ];
            for (name, change) in [("onDelete", k.on_delete), ("onUpdate", k.on_update)] {
                if let Some(does) = on(change) {
                    fields.push((name, does.into()));
                }
            }
            with(obj([]), fields)
        });
        fields.push(("references", keys.collect::<Vec<_>>().into()));
    }
    // Whose its rows are, and the condition a query on it needs, for the `Customer` in `who`.
    if let (Some(owner), Some(is)) = (
        schema.owner_of(&t.name),
        schema.condition(&t.name, None, "who"),
    ) {
        let owner = obj([("type", owner.as_str().into()), ("where", is.into())]);
        fields.push(("owner", owner));
    }
    let indexes: Vec<Value> = schema
        .indexes()
        .filter(|i| i.table.eq_ignore_ascii_case(&t.name))
        .map(|i| {
            let mut fields = vec![
                ("name", Value::from(i.name.as_str())),
                ("columns", names(&i.columns)),
            ];
            if i.unique {
                fields.push(("unique", true.into()));
            }
            if !i.whole() {
                fields.push(("partial", true.into()));
            }
            with(obj([]), fields)
        })
        .collect();
    if !indexes.is_empty() {
        fields.push(("indexes", indexes.into()));
    }
    with(obj([]), fields)
}

impl Server {
    pub(super) fn schema(&mut self, args: &Value) -> Answer {
        let Some(path) = args.get("path").as_str() else {
            return Err("`path` is needed: a project's folder, or one in it".into());
        };
        let only = match args.get("table") {
            Value::Null => None,
            Value::Str(name) => Some(name.as_str()),
            _ => return Err("`table` is a table's name".into()),
        };
        let budget = budget_arg(args, LIST_BUDGET)?;
        let real = std::fs::canonicalize(path).map_err(|e| format!("can't read {path}: {e}"))?;
        if !inside(&self.root, &real) {
            return Err(format!(
                "`{path}` is outside the folder this server was started in, and it only reads files inside it"
            ));
        }
        let root = crate::project::root_above(&real)
            .filter(|r| inside(&self.root, r))
            .ok_or_else(|| {
                format!("there is no `cairn.toml` in or above {path}: a database is a project's")
            })?;
        let made = crate::project::database_of(&root)?;
        let schema = &made.schema;
        let tables: Vec<Value> = match only {
            None => schema.tables().map(|t| table(schema, t)).collect(),
            Some(name) => match schema.table(name) {
                Some(t) => vec![table(schema, t)],
                None => {
                    let known: Vec<String> =
                        schema.tables().map(|t| format!("`{}`", t.name)).collect();
                    return Err(match known.is_empty() {
                        true => "the migrations make no table yet: the first is a file such as `db/0001-notes.sql`, with a `create table` in it".into(),
                        false => format!("the migrations make no table `{name}`; they make {}", known.join(", ")),
                    });
                }
            },
        };
        let migrations: Vec<Value> = made
            .migrations
            .iter()
            .map(|m| m.name.as_str().into())
            .collect();
        let (tables, left) = within(tables, budget);
        Ok(cut_noted(
            obj([
                ("path", Value::from(path)),
                ("migrations", migrations.into()),
                ("tables", tables.into()),
            ]),
            "tables",
            left,
            budget,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{call, project_in};
    use super::*;

    const TOML: &str =
        "[package]\nname = \"acme\"\n\n[database]\ndialect = \"sqlite\"\nfile = \"data/shop.db\"\n";
    const TABLES: &str = "create table users (id integer primary key, email text not null unique, nick text, score real not null default 0) strict;
create table orders (id integer primary key, user_id integer not null references users on delete cascade, cents integer not null, unique (user_id, cents)) strict;
";

    #[test]
    fn the_schema_is_what_the_migrations_make_and_no_database_is_opened() {
        let root = project_in("schema");
        let proj = root.join("proj");
        let put = |path: &str, text: &str| {
            let to = proj.join(path);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, text).unwrap();
        };
        put("cairn.toml", TOML);
        put("db/0001-tables.sql", TABLES);
        put(
            "db/0002-more.sql",
            "alter table users add column age integer;\ncreate index by_user on orders (user_id);\ncreate unique index late on orders (cents) where cents > 5;\n",
        );
        // Not a database at all: one that opened it would say so.
        put("data/shop.db", "made-up data nobody may see");
        // Nor are its programs read: one half written stops nothing.
        put("src/main.crn", "let x = ");
        let mut s = Server::within(&root);
        let at = |more: &str| format!(r#"{{"path":"{}"{more}}}"#, proj.display());
        let said = call(&mut s, "schema", &at("")).unwrap();
        let text = said.to_json();
        assert!(!text.contains("made-up"), "{text}");
        let want = r#""migrations":["0001-tables","0002-more"],"tables":[{"name":"orders","columns":[{"name":"id","type":"integer","numbered":true},{"name":"user_id","type":"integer"},{"name":"cents","type":"integer"}],"primaryKey":["id"],"unique":[["user_id","cents"]],"references":[{"columns":["user_id"],"table":"users","to":["id"],"onDelete":"cascade"}],"indexes":[{"name":"by_user","columns":["user_id"]},{"name":"late","columns":["cents"],"unique":true,"partial":true}]},{"name":"users","columns":[{"name":"id","type":"integer","numbered":true},{"name":"email","type":"text"},{"name":"nick","type":"text","null":true},{"name":"score","type":"real","default":true},{"name":"age","type":"integer","null":true}],"primaryKey":["id"],"unique":[["email"]]}]}"#;
        assert!(text.ends_with(want), "{text}");
        // From a file of the project, one table by its name, and an answer that is cut.
        let one = format!(
            r#"{{"path":"{}/src/main.crn","table":"Users"}}"#,
            proj.display()
        );
        let one = call(&mut s, "schema", &one).unwrap();
        assert_eq!(one.get("tables").as_array().len(), 1);
        let why = call(&mut s, "schema", &at(r#","table":"user""#)).unwrap_err();
        assert!(why.contains("they make `orders`, `users`"), "{why}");
        let wide: String = (0..90).map(|i| format!(", c{i} integer")).collect();
        put(
            "db/0003-wide.sql",
            &format!("create table wide (id integer primary key{wide}) strict;\n"),
        );
        let cut = call(&mut s, "schema", &at(r#","budget":400"#)).unwrap();
        assert_eq!(cut.get("notShown").get("tables").as_u32(), Some(1));
        assert_eq!(cut.get("tables").as_array().len(), 2);

        // Whose rows they are, with what a query has to say (decision 0129).
        put(
            "db/0003-wide.sql",
            "-- owned: users.id by User\n-- owned: orders.user_id through users\n",
        );
        let said = call(&mut s, "schema", &at(r#","table":"orders""#)).unwrap();
        let owner = said.get("tables").as_array()[0].get("owner").to_json();
        assert_eq!(owner, r#"{"type":"User","where":"user_id = {who}"}"#);

        // What is wrong with a migration is told where it is.
        put("db/0003-wide.sql", "drop table users;\n");
        let why = call(&mut s, "schema", &at("")).unwrap_err();
        assert!(why.contains("0003-wide.sql:1:1: this destroys"), "{why}");
        put("cairn.toml", "[package]\nname = \"acme\"\n");
        let why = call(&mut s, "schema", &at("")).unwrap_err();
        assert!(why.contains("has no `[database]`"), "{why}");
        std::fs::remove_dir_all(&root).ok();
    }

    /// The same rules as every other tool: nothing outside the server's folder, by whatever
    /// path, and nothing outside the project by a link in it.
    #[cfg(unix)]
    #[test]
    fn a_schema_is_read_from_inside_the_folder_only() {
        use std::os::unix::fs::symlink;
        let root = project_in("schema-links");
        let proj = root.join("proj");
        let outside = root.with_extension("outside");
        std::fs::remove_dir_all(&outside).ok();
        std::fs::create_dir_all(outside.join("db")).unwrap();
        std::fs::write(outside.join("cairn.toml"), TOML).unwrap();
        let secret = "create table made_up (id integer primary key) strict;";
        std::fs::write(outside.join("db/0001-made-up.sql"), secret).unwrap();
        std::fs::write(proj.join("cairn.toml"), TOML).unwrap();
        let mut s = Server::within(&root);
        let mut refused = |path: std::path::PathBuf, part: &str| {
            let args = format!(r#"{{"path":"{}"}}"#, path.display());
            let why = call(&mut s, "schema", &args).unwrap_err();
            assert!(why.contains(part) && !why.contains("made_up"), "{why}");
        };
        refused(outside.clone(), "outside the folder");
        refused(
            proj.join("../../").join(outside.file_name().unwrap()),
            "outside the folder",
        );
        symlink(&outside, root.join("far")).unwrap();
        refused(root.join("far"), "outside the folder");
        symlink(outside.join("db"), proj.join("db")).unwrap();
        refused(proj.clone(), "`db` is a link");
        std::fs::remove_file(proj.join("db")).unwrap();
        std::fs::create_dir(proj.join("db")).unwrap();
        symlink(
            outside.join("db/0001-made-up.sql"),
            proj.join("db/0001-a.sql"),
        )
        .unwrap();
        refused(proj.clone(), "0001-a.sql is a link");
        // A project above the server's own folder isn't read either.
        std::fs::remove_file(proj.join("db/0001-a.sql")).unwrap();
        let mut under = Server::within(&proj.join("src"));
        let args = format!(r#"{{"path":"{}"}}"#, proj.join("src").display());
        let why = call(&mut under, "schema", &args).unwrap_err();
        assert!(why.contains("no `cairn.toml`"), "{why}");
        std::fs::remove_dir_all(&root).ok();
        std::fs::remove_dir_all(&outside).ok();
    }
}
