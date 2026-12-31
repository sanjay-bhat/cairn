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
    capabilities, chain_json, chain_text, item_sites, roots, sites_in, Declared, Reader,
};
use cairn_compiler::syntax::ast::TopDecl;
use cairn_compiler::syntax::walk;

impl Loaded {
    /// A project found on disk, read whole.
    pub(crate) fn of(found: &crate::project::Found) -> Result<Loaded, String> {
        let mut db = Database::new();
        let mut files = Vec::new();
        let mut tests = Vec::new();
        for m in &found.layout.members {
            let text = found
                .read(&m.path)
                .map_err(|e| format!("can't read {}: {e}", m.path))?;
            db.set_file(&m.path, text);
            files.push(m.path.clone());
            if m.role == cairn_compiler::project::Role::Test {
                tests.push(m.path.clone());
            }
        }
        db.set_project(found.layout.clone());
        Ok(Loaded { db, files, tests })
    }
}

/// The files of what was named, read into a database: a project whole, or one file.
pub(crate) struct Loaded {
    pub(crate) db: Database,
    pub(crate) files: Vec<String>,
    /// Those of the files that are a project's tests.
    pub(crate) tests: Vec<String>,
}

/// Why nothing could be read, with the exit code it has (docs/commands.md): nothing named is
/// a command that can't be carried out; the rest is something wrong with what was named.
fn refused(why: &str) -> Outcome {
    let said = format!("error: {why}\n");
    if why == NOTHING_NAMED {
        Outcome::usage(said)
    } else {
        Outcome::fail(said)
    }
}

const NOTHING_NAMED: &str =
    "name a `.crn` file or a project's folder (there is no `cairn.toml` here)";

fn load(paths: &[String]) -> Result<Loaded, String> {
    let mut o = CheckOptions {
        files: paths.to_vec(),
        ..CheckOptions::default()
    };
    o.find_project().map_err(|why| why.to_string())?;
    if o.files.is_empty() {
        return Err(NOTHING_NAMED.into());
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
                    return Outcome::usage(format!(
                        "error: `--format` takes `text` or `json`, not `{}`\n",
                        other.unwrap_or("")
                    ))
                }
            },
            flag if flag.starts_with('-') => {
                return Outcome::usage(format!("error: unknown option `{flag}`\n"))
            }
            name if capability.is_none() => capability = Some(name.to_string()),
            path => paths.push(path.to_string()),
        }
    }
    let Some(capability) = capability else {
        return Outcome::usage(
            "error: name a capability, or `todo`, `panic`, `Unwrap` or `extern`: `cairn why Net`, `cairn why todo src/`\n".into(),
        );
    };
    let loaded = match load(&paths) {
        Ok(l) => l,
        Err(why) => return refused(&why),
    };
    // What code rests on besides a capability (decision 0074, J-3): unfinished code, the
    // ways it stops itself, and its bindings.
    if let Some(kind) = cairn_compiler::reach::RESTS
        .iter()
        .find(|k| **k == capability)
    {
        return why_rests(&loaded, kind, json);
    }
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
                    ("uses", n.capability.as_str().into()),
                    (
                        "module",
                        n.module.as_deref().map_or(Value::Null, Value::from),
                    ),
                    (
                        "calledBy",
                        from.iter().map(chain_json).collect::<Vec<_>>().into(),
                    ),
                ])
            })
            .collect();
        let v = obj([
            ("capability", capability.as_str().into()),
            ("declarations", needs.into()),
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
        // `uses Fs` is reading and writing both, so what reads is under `Fs` and not `Fs.Read`.
        let wider = all.iter().map(|(n, _)| n.capability.as_str()).find(|c| {
            capability
                .strip_prefix(c)
                .is_some_and(|rest| rest.starts_with('.'))
        });
        if let Some(c) = wider {
            return Outcome::ok(format!(
                "Nothing here declares `uses {capability}` by itself, but `{c}`, which covers it, is declared: `cairn why {c}` shows by what.\n"
            ));
        }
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

/// `cairn why todo` (and `panic`, `Unwrap`, `extern`): each place, with the chains of calls
/// that reach it, as a capability's are shown.
fn why_rests(loaded: &Loaded, kind: &str, json: bool) -> Outcome {
    let places: Vec<cairn_compiler::reach::Rest> =
        cairn_compiler::reach::rests(&loaded.db, &loaded.files, &loaded.tests)
            .into_iter()
            .filter(|r| r.kind == kind)
            .collect();
    let mut budget = 200;
    let chains: Vec<Vec<cairn_compiler::reach::Chain>> = places
        .iter()
        .map(|p| cairn_compiler::reach::rest_chains(&loaded.db, p, &mut budget))
        .collect();
    if json {
        let list: Vec<Value> = places
            .iter()
            .zip(&chains)
            .map(|(p, from)| {
                obj([
                    ("in", p.holder.name.as_str().into()),
                    ("kind", p.holder.kind.into()),
                    ("file", p.holder.path.as_str().into()),
                    ("line", p.line.into()),
                    ("code", p.code.as_str().into()),
                    (
                        "calledBy",
                        from.iter().map(chain_json).collect::<Vec<_>>().into(),
                    ),
                ])
            })
            .collect();
        let v = obj([("rests", kind.into()), ("places", list.into())]);
        return Outcome::ok(v.to_json() + "\n");
    }
    let what = match kind {
        "todo" => "unfinished code (`todo()`)",
        "panic" => "a `panic(...)`",
        "Unwrap" => "an `Unwrap()`",
        _ => "an `extern`, a binding to JavaScript",
    };
    if places.is_empty() {
        return Outcome::ok(format!(
            "Nothing here rests on {what}, outside the tests.\n"
        ));
    }
    let n = places.len();
    let mut out = format!(
        "{n} {} here {} {what}, outside the tests:\n",
        if n == 1 { "place" } else { "places" },
        if n == 1 { "is" } else { "are" },
    );
    for (p, from) in places.iter().zip(&chains) {
        out.push_str(&format!(
            "\n{} ({}:{}): {}\n",
            p.holder.name, p.holder.path, p.line, p.code
        ));
        if from.is_empty() && p.holder.kind != "program" {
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
        Err(why) => return refused(&why),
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
    // What each of the project's own capabilities, and its packages', is narrower than.
    let declared = Declared::of(&loaded.db, &loaded.files);
    let narrower: Vec<(String, Value)> = caps
        .iter()
        .filter_map(|(c, _)| Some((c.clone(), declared.parent(c)?.into())))
        .collect();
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
            crate::project::interface_text(found, &[], false, true, &|p| found.read(p).ok()).ok()
        })
        .unwrap_or_default();
    // The JavaScript modules the project lists, and its packages' own files: each can do
    // whatever the host can (decision 0068), so the pull-request summary shows a new one, and
    // a new version of one.
    let modules: Vec<Value> = found
        .iter()
        .flat_map(crate::project::handed)
        .map(|(name, from, _)| match from {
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
    // Every package the pinned npm packages bring, with the version and hash the lock
    // records: a dependency is held by the lock, not by a pin, so a change to one is shown
    // in review (decision 0086, after the second review).
    let pinned: Vec<Value> = found
        .as_ref()
        .and_then(|f| {
            let lock = crate::inside::read(&f.root, &f.root.join("package-lock.json")).ok()?;
            Some(cairn_compiler::manifest::pinned_tree(&f.modules, &lock))
        })
        .unwrap_or_default()
        .into_iter()
        .map(|a| {
            obj([
                ("name", a.name.as_str().into()),
                ("version", a.version.as_str().into()),
                ("integrity", a.integrity.as_str().into()),
                ("pin", a.key.as_str().into()),
                ("pinned", a.pinned.into()),
            ])
        })
        .collect();
    let packages: Vec<Value> = (found.iter())
        .flat_map(crate::project::in_use)
        .map(|p| p.to_json())
        .collect();
    // What the program logs and what crosses its edge, so a pull request that changes
    // either says so (decision 0087).
    let logs = logs_table(&loaded).map_or(Value::Null, Value::from);
    let wire = cairn_compiler::reach::wire(&loaded.db, &loaded.files, &loaded.tests);
    let v = obj([
        ("capabilities", Value::Obj(caps)),
        ("narrower", Value::Obj(narrower)),
        ("sites", sites.into()),
        ("holes", holes.into()),
        ("interface", interface.into()),
        ("modules", modules.into()),
        ("npm", pinned.into()),
        // The packages (decision 0147): each one's version, and what it is allowed.
        ("packages", packages.into()),
        ("logs", logs),
        ("wire", wire),
        // The ledger (decision 0074, J-3): each public or `[Tool]` declaration that rests
        // on unfinished code, a place that stops the program, or a binding.
        (
            "restsOn",
            cairn_compiler::reach::ledger(&loaded.db, &loaded.files, &loaded.tests).into(),
        ),
    ]);
    Outcome::ok(v.to_json() + "\n")
}

/// A descriptor from the module's tables as Cairn writes the type: `{"list":"int"}` is
/// `List<int>`, `{"rec":"Acme.Order"}` is `Acme.Order`.
fn type_of(d: &Value, shown: &Value) -> String {
    if let Some(s) = d.as_str() {
        return match s {
            "bytes" => "Bytes".into(),
            "any" => "JsValue".into(),
            other => other.into(),
        };
    }
    let one = |k: &str| type_of(d.get(k), shown);
    let two = |k: &str| {
        let p = d.get(k).as_array();
        (
            p.first().map_or("?".into(), |x| type_of(x, shown)),
            p.get(1).map_or("?".into(), |x| type_of(x, shown)),
        )
    };
    for k in ["rec", "enum", "handle", "host"] {
        if let Some(n) = d.get(k).as_str() {
            // As the program writes it, which the table of types has: a type's full name
            // holds its file's path where it is an entry file's own.
            return shown.get(n).get("name").as_str().unwrap_or(n).to_string();
        }
    }
    if d.has("opt") {
        return format!("{}?", one("opt"));
    }
    if d.has("list") {
        return format!("List<{}>", one("list"));
    }
    if d.has("set") {
        return format!("Set<{}>", one("set"));
    }
    if d.has("patch") {
        return format!("Patch<{}>", one("patch"));
    }
    if d.has("map") {
        let (k, v) = two("map");
        return format!("Map<{k}, {v}>");
    }
    if d.has("res") {
        let (a, b) = two("res");
        return format!("Result<{a}, {b}>");
    }
    if d.has("tuple") {
        let parts: Vec<String> = d
            .get("tuple")
            .as_array()
            .iter()
            .map(|x| type_of(x, shown))
            .collect();
        return format!("({})", parts.join(", "));
    }
    d.to_json()
}

/// The program's log events, as the module's `cairn.logs` section lists them (decision
/// 0087): each `Log` call's level, template, attributes and their types, logger and place,
/// and each `Log.With`'s attributes. `None` when the program doesn't build.
fn logs_table(loaded: &Loaded) -> Option<Vec<Value>> {
    let first = loaded.files.first()?;
    let wasm: Vec<u8> = if loaded.db.in_project(first) {
        loaded.db.build_project(false).ok()?.0
    } else {
        loaded.db.build(first).ok()?.to_vec()
    };
    let lines = cairn_compiler::codegen::logs_lines(&wasm);
    let events = &lines[..lines.len().saturating_sub(1)];
    // The last line: the records and enums the events name, each with its name as written.
    let shown = lines
        .last()
        .and_then(|l| cairn_compiler::json::parse(l).ok())
        .map(|head| head.get("types").clone())
        .unwrap_or(Value::Null);
    let mut out = Vec::new();
    for line in events {
        let e = cairn_compiler::json::parse(line).ok()?;
        let attrs: Vec<Value> = e
            .get("attrs")
            .as_array()
            .iter()
            .map(|a| {
                let p = a.as_array();
                obj([
                    ("name", p.first().cloned().unwrap_or(Value::Null)),
                    (
                        "type",
                        p.get(1)
                            .map_or("?".to_string(), |x| type_of(x, &shown))
                            .into(),
                    ),
                ])
            })
            .collect();
        let mut fields: Vec<(&str, Value)> = Vec::new();
        if e.get("with") == &Value::Bool(true) {
            fields.push(("with", true.into()));
        } else {
            fields.push(("level", e.get("level").clone()));
            fields.push(("event", e.get("event").clone()));
        }
        fields.push(("attributes", attrs.into()));
        if e.get("error") != &Value::Null {
            fields.push(("error", type_of(e.get("error"), &shown).into()));
        }
        fields.push(("logger", e.get("logger").clone()));
        fields.push(("file", e.get("file").clone()));
        fields.push(("line", e.get("line").clone()));
        out.push(Value::Obj(
            fields
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        ));
    }
    // In the order they are written, so a diff shows what changed and nothing else.
    let place = |v: &Value| {
        (
            v.get("file").as_str().unwrap_or("").to_string(),
            match v.get("line") {
                Value::Num(n) => *n as u64,
                _ => 0,
            },
        )
    };
    out.sort_by_key(place);
    Some(out)
}

/// `cairn check --emit logs`: the program's log events, one JSON line each (decision 0087).
pub fn emit_logs(paths: &[String]) -> Outcome {
    let loaded = match load(paths) {
        Ok(l) => l,
        Err(why) => return refused(&why),
    };
    match logs_table(&loaded) {
        Some(events) => Outcome::ok(events.iter().map(|e| e.to_json() + "\n").collect()),
        None => Outcome::fail(
            "error: the program has to build for its log events to be listed: `cairn build` says why it doesn't\n".into(),
        ),
    }
}

/// `cairn check --emit wire`: what crosses the program's edge, in and out, each with the
/// chains of calls that reach it (decision 0087).
pub fn emit_wire(paths: &[String]) -> Outcome {
    let loaded = match load(paths) {
        Ok(l) => l,
        Err(why) => return refused(&why),
    };
    let v = cairn_compiler::reach::wire(&loaded.db, &loaded.files, &loaded.tests);
    Outcome::ok(v.to_json() + "\n")
}

/// The declarations of a project that rest on unfinished code, each as a line: `Total
/// (src/a.crn) rests on todo() in Price (src/b.crn:4)`. What the `interface` tool and `cairn
/// init --agent` say beside a project's signatures (decision 0074, J-3).
pub fn unfinished_in(found: &crate::project::Found) -> Vec<String> {
    let Ok(Loaded { db, files, tests }) = Loaded::of(found) else {
        return Vec::new();
    };
    let mut lines: Vec<String> = cairn_compiler::reach::unfinished(&db, &files, &tests)
        .into_iter()
        .map(|((path, _), (name, holes))| {
            format!("{name} ({path}) rests on `todo()` in {}", holes.join(", "))
        })
        .collect();
    lines.sort();
    lines
}
