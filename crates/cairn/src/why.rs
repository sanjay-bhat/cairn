//! `cairn why <Capability>`: the chains of calls behind a capability, and `cairn check
//! --emit reach`: what a project can reach, which the GitHub Action compares between a pull
//! request and its base (decision 0045, item 8). All of it is read from the code, without
//! running anything.
//!
//! A capability is needed where a function, a method or the entry file declares it with
//! `uses`. `cairn check` holds every call to those clauses (decisions 0048 and 0061), so in a
//! project with no errors what the code says is what it can reach.

use crate::json::{obj, Value};
use crate::{CheckOptions, Outcome};
use cairn_compiler::db::Database;
use cairn_compiler::reach::{
    capabilities, chain_json, chain_text, item_sites, roots, sites_in, Reader,
};
use cairn_compiler::syntax::ast::TopDecl;
use cairn_compiler::syntax::walk;

/// The files of what was named, read into a database: a project whole, or one file.
struct Loaded {
    db: Database,
    files: Vec<String>,
    /// For each file, whether it is a project's test file.
    tests: Vec<String>,
}

fn load(paths: &[String]) -> Result<Loaded, String> {
    let mut o = CheckOptions {
        files: paths.to_vec(),
        ..CheckOptions::default()
    };
    o.find_project()?;
    if o.files.is_empty() {
        return Err(
            "name a `.crn` file or a project's folder (there is no `cairn.toml` here)".into(),
        );
    }
    let mut db = Database::new();
    let mut files = o.files.clone();
    files.extend(o.also.iter().cloned());
    let mut tests = Vec::new();
    if let Some(layout) = &o.layout {
        // The whole project, whichever of its files was named.
        files = layout.members.iter().map(|m| m.path.clone()).collect();
        tests = layout
            .members
            .iter()
            .filter(|m| m.role == cairn_compiler::project::Role::Test)
            .map(|m| m.path.clone())
            .collect();
        db.set_project(layout.clone());
    }
    for f in &files {
        let text = std::fs::read_to_string(f).map_err(|e| format!("can't read {f}: {e}"))?;
        db.set_file(f, text);
    }
    Ok(Loaded { db, files, tests })
}

/// `cairn why <Capability> [path...] [--format json]`.
pub fn why_command(args: &[String]) -> Outcome {
    let mut json = false;
    let mut capability = None;
    let mut paths = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--format" => match it.next().map(String::as_str) {
                Some("json") => json = true,
                Some("text") => json = false,
                other => {
                    return Outcome::fail(format!(
                        "error: `--format` takes `text` or `json`, not `{}`\n",
                        other.unwrap_or("")
                    ))
                }
            },
            flag if flag.starts_with('-') => {
                return Outcome::fail(format!("error: unknown option `{flag}`\n"))
            }
            name if capability.is_none() => capability = Some(name.to_string()),
            path => paths.push(path.to_string()),
        }
    }
    let Some(capability) = capability else {
        return Outcome::fail(
            "error: name a capability: `cairn why Net`, `cairn why Llm src/`\n".into(),
        );
    };
    let loaded = match load(&paths) {
        Ok(l) => l,
        Err(why) => return Outcome::fail(format!("error: {why}\n")),
    };
    let found = capabilities(&loaded.db, &loaded.files, Some(&capability));
    if json {
        let needs: Vec<Value> = found
            .iter()
            .map(|(n, from)| {
                obj([
                    ("name", n.holder.name.as_str().into()),
                    ("kind", n.holder.kind.into()),
                    ("file", n.holder.path.as_str().into()),
                    ("line", n.holder.line.into()),
                    (
                        "module",
                        n.module.as_deref().map_or(Value::Null, Value::from),
                    ),
                    (
                        "reachedFrom",
                        from.iter().map(chain_json).collect::<Vec<_>>().into(),
                    ),
                ])
            })
            .collect();
        let v = obj([
            ("capability", capability.as_str().into()),
            ("needs", needs.into()),
        ]);
        return Outcome::ok(v.to_json() + "\n");
    }
    if found.is_empty() {
        // `cairn why net`: capabilities are written as types are, `Net`.
        let all = capabilities(&loaded.db, &loaded.files, None);
        let near = all
            .iter()
            .map(|(n, _)| n.capability.as_str())
            .find(|c| c.eq_ignore_ascii_case(&capability));
        let hint = near.map_or(String::new(), |c| format!(" Did you mean `{c}`?"));
        return Outcome::ok(format!(
            "Nothing here declares `uses {capability}`, so nothing needs it.{hint}\n"
        ));
    }
    let mut out = String::new();
    let n = found.len();
    out.push_str(&format!(
        "{capability} is declared by {n} {}:\n",
        if n == 1 {
            "declaration"
        } else {
            "declarations"
        }
    ));
    for (need, from) in &found {
        out.push_str(&format!("\n{}\n", need.line()));
        if from.is_empty() && need.holder.kind != "program" {
            out.push_str("  (nothing here calls it)\n");
        }
        for c in from {
            chain_text(c, 1, &mut out);
        }
    }
    Outcome::ok(out)
}

/// `cairn check --emit reach`: what the code can reach, as JSON. The GitHub Action
/// compares a pull request's with its base's.
pub fn emit_reach(paths: &[String]) -> Outcome {
    let loaded = match load(paths) {
        Ok(l) => l,
        Err(why) => return Outcome::fail(format!("error: {why}\n")),
    };
    let mut caps: Vec<(String, Value)> = Vec::new();
    for (need, from) in capabilities(&loaded.db, &loaded.files, None) {
        let mut ends = Vec::new();
        for c in &from {
            roots(c, &mut ends);
        }
        let entry = obj([
            ("name", need.holder.name.as_str().into()),
            ("file", need.holder.path.as_str().into()),
            ("line", need.holder.line.into()),
            (
                "module",
                need.module.as_deref().map_or(Value::Null, Value::from),
            ),
            (
                "reachedFrom",
                ends.into_iter().map(Value::from).collect::<Vec<_>>().into(),
            ),
        ]);
        match caps.iter_mut().find(|(c, _)| *c == need.capability) {
            Some((_, Value::Arr(list))) => list.push(entry),
            _ => caps.push((need.capability.clone(), Value::Arr(vec![entry]))),
        }
    }
    let mut r = Reader::new(&loaded.db);
    let mut sites = Vec::new();
    let mut holes = Vec::new();
    for path in &loaded.files {
        let in_test = loaded.tests.contains(path);
        let file = cairn_compiler::syntax::parse_file(&loaded.db.text(path)).0;
        let mut here = Vec::new();
        for d in &file.decls {
            match d {
                TopDecl::Item(it) => item_sites(it, path, &mut r, &mut here),
                TopDecl::Stmt(s) => {
                    walk::stmt_children(s, &mut |e| sites_in(e, path, &mut r, &mut here))
                }
                _ => {}
            }
        }
        // A test that stops on a wrong value is doing its job: tests' sites aren't counted.
        if !in_test {
            sites.extend(here);
        }
        for d in loaded.db.diagnostics(path).iter() {
            if d.code == "C0231" {
                holes.push(obj([
                    ("file", path.as_str().into()),
                    ("line", r.line(path, d.span.start).into()),
                    ("code", r.code(path, d.span.start).into()),
                ]));
            }
        }
    }
    let found = crate::project::root_above(std::path::Path::new(
        paths.first().map_or(".", String::as_str),
    ))
    .and_then(|root| crate::project::load(&root).ok());
    let interface = found
        .as_ref()
        .and_then(|found| {
            crate::project::interface_text(found, &[], false, &|p| std::fs::read_to_string(p).ok())
                .ok()
        })
        .unwrap_or_default();
    // The JavaScript modules the project lists: each can do whatever the host can (decision
    // 0068), so the pull-request summary shows a new one, and a new version of one.
    let modules: Vec<Value> = found
        .iter()
        .flat_map(|f| f.modules.iter())
        .map(|(name, from)| match from {
            cairn_compiler::manifest::Source::Npm(p) => obj([
                ("name", name.as_str().into()),
                ("npm", p.npm.as_str().into()),
                ("version", p.version.as_str().into()),
            ]),
            cairn_compiler::manifest::Source::File(f) => {
                obj([("name", name.as_str().into()), ("file", f.as_str().into())])
            }
        })
        .collect();
    let v = obj([
        ("capabilities", Value::Obj(caps)),
        ("sites", sites.into()),
        ("holes", holes.into()),
        ("interface", interface.into()),
        ("modules", modules.into()),
    ]);
    Outcome::ok(v.to_json() + "\n")
}
