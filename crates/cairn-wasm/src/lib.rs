//! The compiler for the browser: `compiler.wasm`, which the playground loads.
//!
//! No bindings generator: the module exports a handful of plain functions, and
//! `site/play/compiler.mjs` is the JavaScript side. Text goes in as UTF-8 that the caller
//! writes into memory from `cairn_alloc`; what comes back waits in two slots, a JSON
//! report and (after a build) the program's WebAssembly, until the next request.

use cairn_compiler::broken::Broken;
use cairn_compiler::codegen;
use cairn_compiler::db::Database;
use cairn_compiler::diag::{json_str, unbuilt, Diagnostic, Severity, SourceFile};
use cairn_compiler::syntax::format::format;
use std::cell::RefCell;

/// What a request produced: the report, and the module if one was built.
pub struct Reply {
    pub json: String,
    pub wasm: Vec<u8>,
}

fn count(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}

/// The report `cairn check` gives, as text and as data, for one file.
fn report(name: &str, text: &str, diags: &[Diagnostic], extra: &str) -> String {
    let source = SourceFile::new(name.to_string(), text.to_string());
    let errors = diags.iter().filter(|d| d.is_error()).count();
    let warnings = diags
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count();
    let mut rendered = String::new();
    for d in diags {
        rendered.push_str(&d.render(&source));
        rendered.push('\n');
    }
    rendered.push_str(&match (errors, warnings) {
        (0, 0) => "Checked 1 file: no errors.\n".to_string(),
        (e, 0) => format!("Checked 1 file: {}.\n", count(e, "error")),
        (0, w) => format!("Checked 1 file: no errors, {}.\n", count(w, "warning")),
        (e, w) => format!(
            "Checked 1 file: {}, {}.\n",
            count(e, "error"),
            count(w, "warning")
        ),
    });
    let list: Vec<String> = diags.iter().map(|d| d.to_json(&source)).collect();
    format!(
        "{{\"errors\":{errors},\"warnings\":{warnings},\"text\":{},\"diagnostics\":[{}]{extra}}}",
        json_str(&rendered),
        list.join(",")
    )
}

/// Checks a program and, if `build` and it has no errors, compiles it.
pub fn check(name: &str, text: &str, build: bool) -> Reply {
    let mut db = Database::new();
    db.set_file(name, text);
    let diags = db.diagnostics(name);
    if !build || diags.iter().any(Diagnostic::is_error) {
        return Reply {
            json: report(name, text, &diags, ",\"built\":false"),
            wasm: Vec::new(),
        };
    }
    match db.build(name) {
        Ok(wasm) => {
            let runs = codegen::has_entry(&wasm);
            Reply {
                json: report(
                    name,
                    text,
                    &diags,
                    &format!(",\"built\":true,\"runs\":{runs},\"bytes\":{}", wasm.len()),
                ),
                wasm: wasm.to_vec(),
            }
        }
        // What checks but doesn't compile yet (a feature from a later phase): the
        // warnings from checking, then why it didn't build.
        Err(why) => {
            let mut all: Vec<Diagnostic> = diags.iter().cloned().collect();
            all.extend(why.iter().cloned());
            Reply {
                json: report(name, text, &all, ",\"built\":false"),
                wasm: Vec::new(),
            }
        }
    }
}

/// Formats a program: the new text, or why it was left alone.
pub fn format_source(name: &str, text: &str) -> Reply {
    let json = match format(text) {
        Ok(out) => format!("{{\"ok\":true,\"text\":{}}}", json_str(&out)),
        Err(diags) => {
            let source = SourceFile::new(name.to_string(), text.to_string());
            let mut rendered = String::new();
            for d in diags.iter().filter(|d| d.is_error()) {
                rendered.push_str(&d.render(&source));
                rendered.push('\n');
            }
            format!("{{\"ok\":false,\"text\":{}}}", json_str(&rendered))
        }
    };
    Reply {
        json,
        wasm: Vec::new(),
    }
}

/// One request of the `cairn` command from npm (decisions 0049 and 0086), as JSON: what to
/// do (`check`, `build` or `types`), and the program, a file (`{"path", "text"}`) or a
/// project (`{"manifest", "shown", "files": [{"folders", "path", "folder", "test",
/// "text"}]}`), whose files its JavaScript read. The compiler reads nothing itself. The
/// reply says what the native command would print (`stderr`), whether it succeeded, and
/// for a build the loader and its types, with the module in the second slot.
pub fn request(input: &str) -> Reply {
    use cairn_compiler::json::{self, Value};
    let fail = |stderr: String| Reply {
        json: format!("{{\"ok\":false,\"stderr\":{}}}", json_str(&stderr)),
        wasm: Vec::new(),
    };
    let scripted = |made: Result<String, String>| match made {
        Ok(script) => Reply {
            json: format!("{{\"ok\":true,\"script\":{}}}", json_str(&script)),
            wasm: Vec::new(),
        },
        Err(why) => fail(why),
    };
    // What is wrong is the command as it was typed: exit code 2 (decision 0106).
    let refuse = |stderr: String| Reply {
        json: format!(
            "{{\"ok\":false,\"usage\":true,\"stderr\":{}}}",
            json_str(&stderr)
        ),
        wasm: Vec::new(),
    };
    let req = match json::parse(input) {
        Ok(v) => v,
        Err(e) => return fail(format!("error: the request isn't JSON: {e}\n")),
    };
    let command = req.get("command").as_str().unwrap_or("");
    // `cairn new`: the starter's files for the JavaScript to write, and what to say after.
    if command == "new" {
        let kind = req.get("kind").as_str().unwrap_or("");
        let folder = req.get("folder").as_str().unwrap_or("");
        let name = req.get("name").as_str().unwrap_or("");
        return match cairn_compiler::starter::starter(kind, name, version()) {
            Ok(files) => {
                let list: Vec<String> = files
                    .iter()
                    .map(|(p, text)| format!("[{},{}]", json_str(p), json_str(text)))
                    .collect();
                Reply {
                    json: format!(
                        "{{\"ok\":true,\"files\":[{}],\"said\":{}}}",
                        list.join(","),
                        json_str(&cairn_compiler::starter::made(kind, folder))
                    ),
                    wasm: Vec::new(),
                }
            }
            Err(why) => fail(format!("error: {why}\n")),
        };
    }
    // Code mode's runner (decision 0093): a program checked beside its tools, what it reaches,
    // and, when it checks and `build` is asked, its module counting steps, with a loader that
    // never runs itself. And what a model is shown of the tools.
    if command == "codemode" {
        let tools: Vec<(String, String)> = req
            .get("tools")
            .as_array()
            .iter()
            .map(|t| {
                (
                    t.get("server").as_str().unwrap_or("").to_string(),
                    t.get("source").as_str().unwrap_or("").to_string(),
                )
            })
            .collect();
        if req.get("signatures").as_bool() == Some(true) {
            let shown: Vec<String> = tools
                .iter()
                .map(|(s, t)| {
                    format!(
                        "[{},{}]",
                        json_str(s),
                        json_str(&cairn_compiler::tools::signatures(t))
                    )
                })
                .collect();
            return Reply {
                json: format!("{{\"ok\":true,\"signatures\":[{}]}}", shown.join(",")),
                wasm: Vec::new(),
            };
        }
        // A server's live list, held to its pins: what changed, for the runner to refuse a
        // tool the program reaches.
        if req.has("live") {
            let mut changed = Vec::new();
            for l in req.get("live").as_array() {
                let server = l.get("server").as_str().unwrap_or("");
                let Some((_, source)) = tools.iter().find(|(s, _)| s == server) else {
                    return fail(format!("error: no tools are handed over as `{server}`\n"));
                };
                match cairn_compiler::tools::changed(source, l.get("list").as_str().unwrap_or("")) {
                    Ok(list) => changed.extend(list.into_iter().map(|(tool, method, why)| {
                        format!(
                            "{{\"server\":{},\"tool\":{},\"method\":{},\"why\":{}}}",
                            json_str(server),
                            json_str(&tool),
                            json_str(&method),
                            json_str(why)
                        )
                    })),
                    Err(why) => return fail(format!("error: `{server}`: {why}\n")),
                }
            }
            return Reply {
                json: format!("{{\"ok\":true,\"changed\":[{}]}}", changed.join(",")),
                wasm: Vec::new(),
            };
        }
        let program = req.get("program").as_str().unwrap_or("");
        let build = req.get("build").as_bool() == Some(true);
        // Megabytes, as sixteen pages of 64 KB each.
        let pages = req
            .get("memoryMb")
            .as_u32()
            .map(|mb| mb.saturating_mul(16).clamp(1, 65536));
        return match cairn_compiler::codemode::check(&tools, program, build, pages) {
            Ok(c) => {
                let report = c.to_json();
                match c.wasm {
                    Some(wasm) => {
                        const MAIN: &str = "if (await isMainModule()) {";
                        let loader = codegen::loader_js_for("program.wasm", &wasm).replacen(
                            MAIN,
                            "if (false) {",
                            1,
                        );
                        let list = |l: Vec<String>| {
                            l.iter().map(|s| json_str(s)).collect::<Vec<_>>().join(",")
                        };
                        Reply {
                            json: format!(
                                "{{\"ok\":true,\"report\":{report},\"loader\":{},\"uses\":[{}],\"parents\":[{}]}}",
                                json_str(&loader),
                                list(codegen::declared_uses(&wasm)),
                                list(codegen::parents_lines(&wasm))
                            ),
                            wasm,
                        }
                    }
                    None => Reply {
                        json: format!("{{\"ok\":true,\"report\":{report}}}"),
                        wasm: Vec::new(),
                    },
                }
            }
            Err(why) => fail(format!("error: {why}\n")),
        };
    }
    // `cairn tools` (decision 0093): the file to write and what to say, from the tool list
    // and what is at the path now, which the JavaScript read.
    if command == "tools" {
        let there = req.get("there").as_str();
        return match cairn_compiler::tools::command(
            req.get("server").as_str().unwrap_or(""),
            req.get("list").as_str().unwrap_or(""),
            req.get("day").as_str().unwrap_or(""),
            req.get("path").as_str().unwrap_or(""),
            req.get("exists").as_bool().unwrap_or(false),
            there,
        ) {
            Ok((source, said)) => Reply {
                json: format!(
                    "{{\"ok\":true,\"source\":{},\"said\":{}}}",
                    json_str(&source),
                    json_str(&said)
                ),
                wasm: Vec::new(),
            },
            Err(why) => fail(format!("error: {why}\n")),
        };
    }
    // `cairn db` (decisions 0113 and 0137), asked twice: with the arguments alone, for the
    // folder they name and what of the project it needs, and then with the project there, for
    // the text Node is to run. `plans` needs its files, and is answered below.
    if command == "db" {
        use cairn_compiler::db_command;
        let asked = match db_command::asked(&strings(req.get("args"))) {
            Ok(a) => a,
            Err(why) => return refuse(why),
        };
        let folder = asked.folder.as_deref().unwrap_or(".");
        if !req.has("project") {
            return Reply {
                json: format!(
                    "{{\"ok\":true,\"does\":\"{}\",\"folder\":{},\"none\":{}}}",
                    asked.does.name(),
                    json_str(folder),
                    json_str(&db_command::no_project(&asked, folder))
                ),
                wasm: Vec::new(),
            };
        }
        let p = req.get("project");
        let project = db_command::Project {
            manifest: p.get("manifest").as_str().unwrap_or(""),
            shown: p.get("shown").as_str().unwrap_or("cairn.toml"),
            root: p.get("root").as_str().unwrap_or(""),
        };
        if asked.does != db_command::Does::Plans {
            let made = db_command::script(&asked, &project, || migrations(p.get("migrations")));
            return scripted(made);
        }
    }
    // What the JavaScript found wrong with a project as it read its files, as `check` says it.
    if command == "broken" {
        let text = |k: &str| req.get(k).as_str().unwrap_or("").to_string();
        return Reply {
            json: Broken::new(&text("file"), text("said")).reply(),
            wasm: Vec::new(),
        };
    }
    // The packages whose tests `cairn test` left alone, as both commands say it.
    if command == "notRun" {
        let by = req.get("by").as_str().unwrap_or("cairn test");
        let said = cairn_compiler::testing::left_alone(&strings(req.get("left")), by);
        return Reply {
            json: format!("{{\"ok\":true,\"said\":{}}}", json_str(&said)),
            wasm: Vec::new(),
        };
    }
    // `cairn add`, `update`, `remove` and `fetch` (decision 0147): what to ask npm's registry
    // for, or what to write. The first request has no project, and is told whether the words
    // are right.
    if command == "packages" {
        use cairn_compiler::fetching;
        let does = req.get("does").as_str().unwrap_or("");
        let Some(does) = fetching::Does::ALL.into_iter().find(|d| d.name() == does) else {
            return fail(format!("error: `{does}` isn't a command\n"));
        };
        let asked = match fetching::asked(does, &strings(req.get("args"))) {
            Ok(asked) => asked,
            Err(why) => return refuse(why),
        };
        let said = match req.has("project") {
            false => json::obj([("none", fetching::no_project(does).into())]),
            true => match fetching::step(&asked, &fetching::world(req.get("project"))) {
                Ok(step) => step.reply(),
                Err(why) => {
                    let why = cairn_compiler::broken::shown(why.trim_end());
                    return fail(format!("error: {why}\n"));
                }
            },
        };
        return Reply {
            json: json::obj([("ok", true.into()), ("said", said)]).to_json(),
            wasm: Vec::new(),
        };
    }
    // `cairn publish` (decision 0148), step by step: what the native command does with the
    // same words, one after the other.
    if command == "publish" {
        use cairn_compiler::publishing;
        if !req.has("project") {
            return match publishing::asked(&strings(req.get("args"))) {
                Ok(asked) => Reply {
                    json: publishing::told(&asked).to_json(),
                    wasm: Vec::new(),
                },
                Err(why) => refuse(why),
            };
        }
        return match publishing::step(&req) {
            Ok(said) => Reply {
                json: json::obj([("ok", true.into()), ("said", said)]).to_json(),
                wasm: Vec::new(),
            },
            Err(why) => fail(format!(
                "error: {}\n",
                cairn_compiler::broken::shown(why.trim_end())
            )),
        };
    }
    // The npm packages a project's `[modules]` pins, for the JavaScript to read what npm
    // installed of each before it asks again with `pins: true` (decision 0068).
    if command == "pins" {
        let p = req.get("project");
        let text = p.get("manifest").as_str().unwrap_or("");
        let manifest = match cairn_compiler::manifest::manifest(text) {
            Ok(m) => m,
            Err(why) => {
                let shown = p.get("shown").as_str().unwrap_or("cairn.toml");
                return fail(format!("error: {shown}: {why}\n"));
            }
        };
        let names: Vec<String> = manifest
            .modules
            .iter()
            .filter_map(|(_, s)| match s {
                cairn_compiler::manifest::Source::Npm(p) => Some(json_str(&p.npm)),
                cairn_compiler::manifest::Source::File(_) => None,
            })
            .collect();
        // `cairn audit`: what npm installed held to the pins first, then every package the
        // pins bring, from the lock, for the JavaScript to ask npm's registry about.
        let mut tree = String::new();
        if req.get("audit").as_bool() == Some(true) && !names.is_empty() {
            let lock = p.get("lock").as_str();
            let installed = |npm: &str| p.get("installed").get(npm).as_str().map(str::to_string);
            let elsewhere = p.get("elsewhere").as_str();
            if let Err(why) =
                cairn_compiler::manifest::check_pins(&manifest.modules, lock, &installed, elsewhere)
            {
                return fail(format!("error: {why}\n"));
            }
            let all: Vec<String> =
                cairn_compiler::manifest::pinned_tree(&manifest.modules, lock.unwrap_or(""))
                    .iter()
                    .map(|a| {
                        let keys: Vec<String> = a.keys.iter().map(|k| json_str(k)).collect();
                        format!(
                            "[{},{},{},{},[{}]]",
                            json_str(&a.name),
                            json_str(&a.version),
                            json_str(&a.key),
                            a.pinned,
                            keys.join(",")
                        )
                    })
                    .collect();
            // The project's own JavaScript, which may import any of them.
            let own = manifest.modules.iter().filter_map(|(key, s)| match s {
                cairn_compiler::manifest::Source::File(f) => {
                    Some(format!("[{},{}]", json_str(key), json_str(f)))
                }
                cairn_compiler::manifest::Source::Npm(_) => None,
            });
            tree = format!(
                ",\"tree\":[{}],\"own\":[{}]",
                all.join(","),
                own.collect::<Vec<_>>().join(",")
            );
        }
        // Cairn's own packages are the lock's (decision 0147).
        if req.get("audit").as_bool() == Some(true) {
            let lock = match program_lock(p) {
                Ok(lock) => lock.unwrap_or_default(),
                Err(why) => return fail(format!("error: {why}\n")),
            };
            let all: Vec<String> = (lock.packages.iter())
                .map(|l| format!("[{},\"{}\"]", json_str(&l.name), l.version))
                .collect();
            tree.push_str(&format!(",\"locked\":[{}]", all.join(",")));
        }
        return Reply {
            json: format!(
                "{{\"ok\":true,\"npm\":[{}],\"packages\":[{}]{tree}}}",
                names.join(","),
                places(&manifest, p).join(",")
            ),
            wasm: Vec::new(),
        };
    }
    let mut db = Database::new();
    // What a project's manifest grants a run and a test run, and the modules it lists, for
    // the JavaScript to hand over as the native `cairn run` does.
    let mut granted = String::new();
    let mut run_grant = Vec::new();
    // What a run's command grants and names, each as it was written: held to what the
    // native command holds it to.
    for list in strings(req.get("grants")) {
        if let Err(why) = cairn_compiler::manifest::capabilities(&list) {
            return refuse(format!("error: `--grant`: {why}\n"));
        }
    }
    for given in strings(req.get("named")) {
        let (name, to) = given.split_once('=').unwrap_or((&given, ""));
        if let Err(why) = cairn_compiler::manifest::secret_rule(name, to) {
            return refuse(format!("error: `--secret`: {why}\n"));
        }
    }
    for given in strings(req.get("asked")) {
        if let Err(why) = cairn_compiler::services::model_flag(&given) {
            return refuse(format!("error: `--model`: {why}\n"));
        }
    }
    // The files the report covers, in order, and the name the module is built under.
    let (paths, name) = if req.has("project") {
        let p = req.get("project");
        let shown = p.get("shown").as_str().unwrap_or("cairn.toml").to_string();
        // What is wrong with the project is an error like any other to `check` (decision 0124).
        let broken = |why: Broken| match command {
            "check" => Reply {
                json: why.reply(),
                wasm: Vec::new(),
            },
            _ => fail(format!("error: {why}\n")),
        };
        let text = p.get("manifest").as_str().unwrap_or("");
        let manifest = match cairn_compiler::manifest::read(text, &shown) {
            Ok(m) => m,
            Err(why) => return broken(why),
        };
        let mut keep = |path: &str, text: &str| {
            db.set_file(path, text);
        };
        let layout = match layout_of(p, &manifest, &shown, &mut keep) {
            Ok(l) => l,
            Err(why) => return broken(why),
        };
        // A package as whoever uses it has it (decision 0148) is the first of theirs.
        let of = usize::from(p.get("asUsed").as_bool() == Some(true));
        let paths = layout.members.iter().filter(|m| m.package == of);
        let paths: Vec<String> = paths.map(|m| m.path.clone()).collect();
        // Each a name, where it is from, whether npm installed it, and the package's folder where
        // that isn't the project.
        let modules: Vec<String> = layout
            .handed()
            .iter()
            .map(|(n, f, folder)| {
                let npm = matches!(f, cairn_compiler::manifest::Source::Npm(_));
                let folder = folder
                    .as_ref()
                    .map_or(String::new(), |f| format!(",{}", json_str(f)));
                format!(
                    "[{},{},{npm}{folder}]",
                    json_str(n),
                    json_str(f.specifier())
                )
            })
            .collect();
        db.set_project(layout);
        // What npm installed, held to the pins, where the command needs the modules.
        if req.get("pins").as_bool() == Some(true) {
            let lock = p.get("lock").as_str();
            let installed = |npm: &str| p.get("installed").get(npm).as_str().map(str::to_string);
            let elsewhere = p.get("elsewhere").as_str();
            if let Err(why) =
                cairn_compiler::manifest::check_pins(&manifest.modules, lock, &installed, elsewhere)
            {
                return broken(Broken::new(&shown, why));
            }
        }
        let list = |l: &[String]| l.iter().map(|s| json_str(s)).collect::<Vec<_>>().join(",");
        run_grant = manifest.run_grant.clone();
        granted = format!(
            ",\"secrets\":[{}],\"models\":[{}],\"test\":[{}],\"modules\":[{}],\"database\":{},\"seconds\":{}",
            list(
                &manifest
                    .run_secrets
                    .iter()
                    .map(|(name, to)| format!("{name}={to}"))
                    .collect::<Vec<_>>()
            ),
            list(&manifest.models.iter().map(|m| m.flag()).collect::<Vec<_>>()),
            list(&manifest.test_grant),
            modules.join(","),
            manifest
                .database
                .as_ref()
                .map_or("null".into(), |d| json_str(&d.file)),
            (manifest.database.as_ref())
                .and_then(|d| d.seconds)
                .map_or("null".into(), |n| n.to_string())
        );
        (paths, Some(manifest.name))
    } else if req.has("files") {
        // Several files, each a program of its own: `cairn check a.crn b.crn`.
        let mut paths = Vec::new();
        for f in req.get("files").as_array() {
            let path = f.get("path").as_str().unwrap_or("program.crn").to_string();
            db.set_file(&path, f.get("text").as_str().unwrap_or(""));
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
        if paths.is_empty() {
            return fail("error: no file to check\n".into());
        }
        (paths, None)
    } else {
        let f = req.get("file");
        let path = f.get("path").as_str().unwrap_or("program.crn").to_string();
        db.set_file(&path, f.get("text").as_str().unwrap_or(""));
        (vec![path], None)
    };
    if command == "db" {
        use cairn_compiler::db_command;
        let p = req.get("project");
        let project = db_command::Project {
            manifest: p.get("manifest").as_str().unwrap_or(""),
            shown: p.get("shown").as_str().unwrap_or("cairn.toml"),
            root: "",
        };
        let asked = db_command::asked(&strings(req.get("args"))).unwrap_or_default();
        return scripted(db_command::plans(&asked, &project, &db));
    }
    // What calls each module and package that `cairn audit` found a flaw known in (decision
    // 0151). Code that doesn't check says nothing for certain about what it calls.
    if command == "calls" {
        use cairn_compiler::reach::{calls_to, Runs};
        let files: Vec<String> = db.layout().map_or(paths.clone(), |l| {
            l.members.iter().map(|m| m.path.clone()).collect()
        });
        if files
            .iter()
            .any(|f| db.diagnostics(f).iter().any(|d| d.is_error()))
        {
            return fail("its code has errors".into());
        }
        let of = |what: &str, package: bool| {
            let Some(calls) = calls_to(&db, &files, what, package) else {
                return Value::Null;
            };
            let by = calls.by.iter().map(|h| {
                Value::Arr(vec![
                    h.name.as_str().into(),
                    h.path.as_str().into(),
                    h.line.into(),
                ])
            });
            let runs = match calls.runs {
                Runs::Yes => "yes",
                Runs::Tested => "tests",
                Runs::No => "no",
            };
            Value::Arr(vec![runs.into(), Value::Arr(by.collect())])
        };
        let list = |key: &str, package: bool| {
            let names = strings(req.get(key)).into_iter();
            Value::Arr(names.map(|n| of(&n, package)).collect()).to_json()
        };
        return Reply {
            json: format!(
                "{{\"ok\":true,\"modules\":{},\"packages\":{}}}",
                list("modules", false),
                list("packages", true)
            ),
            wasm: Vec::new(),
        };
    }
    // `only`: the files of a project a check reports on, when one of them was named, as
    // the native command reports on what it was given and checks it with the rest in view.
    let only: Vec<String> = req
        .get("only")
        .as_array()
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .filter(|p| paths.contains(p))
        .collect();
    let reported: &[String] = if command == "check" && !only.is_empty() {
        &only
    } else {
        &paths
    };
    // What checking says of each file, as `cairn check` prints it.
    let mut stderr = String::new();
    let mut items = Vec::new();
    let (mut errors, mut warnings) = (0, 0);
    // "No errors" means that it builds (decision 0106), so what has none is built.
    let refused = match command {
        "check" => db.unbuildable(reported),
        _ => Default::default(),
    };
    // A project's build says it below, as the native command does.
    let checked: &[String] = match (&name, command) {
        (Some(_), other) if other != "check" => &[],
        _ => reported,
    };
    for path in checked {
        let mut diags = db.diagnostics(path).to_vec();
        diags.extend(refused.get(path).into_iter().flatten().cloned());
        let source = SourceFile::new(path.clone(), db.text(path).to_string());
        errors += diags.iter().filter(|d| d.is_error()).count();
        warnings += diags.iter().filter(|d| !d.is_error()).count();
        for d in diags.iter() {
            stderr.push_str(&d.render(&source));
            stderr.push('\n');
            if command == "check" {
                items.push(d.to_json(&source));
            }
        }
    }
    if command == "check" {
        // A package's file that doesn't build is no file of this project's, and stops it.
        let broken = db.broken_packages().into_iter();
        for (path, diags) in broken.filter(|(path, _)| !reported.contains(path)) {
            errors += diags.len();
            let source = SourceFile::new(path.clone(), db.text(&path).to_string());
            for d in &diags {
                stderr.push_str(&d.render(&source));
                stderr.push('\n');
                items.push(d.to_json(&source));
            }
        }
        // `--format json`, as the native command writes it.
        let report = format!(
            "{{\"checked\":{},\"errors\":{errors},\"warnings\":{warnings},\"diagnostics\":[{}]}}\n",
            reported.len(),
            items.join(",")
        );
        let files = count(reported.len(), "file");
        stderr.push_str(&match (errors, warnings) {
            (0, 0) => format!("Checked {files}: no errors.\n"),
            (e, 0) => format!("Checked {files}: {}.\n", count(e, "error")),
            (0, w) => format!("Checked {files}: no errors, {}.\n", count(w, "warning")),
            (e, w) => format!(
                "Checked {files}: {}, {}.\n",
                count(e, "error"),
                count(w, "warning")
            ),
        });
        return Reply {
            json: format!(
                "{{\"ok\":{},\"stderr\":{},\"report\":{}}}",
                errors == 0,
                json_str(&stderr),
                json_str(&report)
            ),
            wasm: Vec::new(),
        };
    }
    if errors > 0 {
        let word = if errors == 1 { "error" } else { "errors" };
        stderr.push_str(&format!("Couldn't build {}: {errors} {word}.\n", paths[0]));
        return fail(stderr);
    }
    // A module that counts its steps (decision 0093), for a host that holds it to a number.
    let counting = req.get("steps").as_bool() == Some(true);
    // A build says why it can't be in the file it is in, and what checks and doesn't compile
    // yet is among it (milestone 7's review: every one was shown against the first file).
    let wasm = match &name {
        Some(project) => {
            let built = match counting {
                true => db.build_project_counting(),
                false => db.build_project(false).map(|(w, _)| w),
            };
            match built {
                Ok(w) => {
                    let members = db.layout().into_iter().flat_map(|l| l.own());
                    for m in members {
                        if m.role != cairn_compiler::project::Role::Test {
                            let source =
                                SourceFile::new(m.path.clone(), db.text(&m.path).to_string());
                            for d in db.diagnostics(&m.path).iter() {
                                stderr.push_str(&d.render(&source));
                                stderr.push('\n');
                            }
                        }
                    }
                    w
                }
                Err(files) => {
                    let said = files.iter().map(|(path, diags)| match path.is_empty() {
                        // The compiler's own fault, about no file.
                        true => unbuilt(project, "", diags),
                        false => unbuilt(path, &db.text(path), diags),
                    });
                    return fail(said.collect());
                }
            }
        }
        None => {
            let built = match counting {
                true => db.build_counting(&paths[0]),
                false => db.build(&paths[0]),
            };
            match built {
                Ok(w) => w.to_vec(),
                Err(diags) => {
                    return fail(stderr + &unbuilt(&paths[0], &db.text(&paths[0]), &diags))
                }
            }
        }
    };
    // Whoever asks knows what its system puts between the names of a path, which can't be told
    // from here: `name` is the file's own.
    let source = match (&name, req.get("file").get("name").as_str()) {
        (Some(n), _) => cairn_compiler::manifest::file_name(n).to_string(),
        (None, Some(own)) => own.to_string(),
        (None, None) => paths[0].rsplit('/').next().unwrap_or(&paths[0]).to_string(),
    };
    let stem = match &name {
        Some(n) => cairn_compiler::manifest::file_name(n).to_string(),
        None => source.trim_end_matches(".crn").to_string(),
    };
    // The declarations beside a `.crn` file name that file, which in a project isn't what the
    // program is called.
    let beside = req.get("source").as_str().unwrap_or(&source).to_string();
    match command {
        "types" => Reply {
            json: format!(
                "{{\"ok\":true,\"stderr\":{},\"types\":{}}}",
                json_str(&stderr),
                json_str(&cairn_compiler::dts::declarations(
                    &wasm,
                    &beside,
                    cairn_compiler::dts::Shape::Import,
                    &cairn_compiler::dts::Docs::of(&db)
                ))
            ),
            wasm: Vec::new(),
        },
        _ => {
            let mut loader = codegen::loader_js_for(&format!("{stem}.wasm"), &wasm);
            // In a bundle the loader's own file is the bundle, which is the script Node was
            // started with: the loader would take itself for the program and run it again.
            // The plugin's loader is only ever imported.
            if req.get("bundle").as_bool() == Some(true) {
                const MAIN: &str = "if (await isMainModule()) {";
                if !loader.contains(MAIN) {
                    return fail(
                        "error: internal: the loader no longer says when it runs itself\n".into(),
                    );
                }
                loader = loader.replacen(MAIN, "if (false) {", 1);
                // The types TypeScript reads for the import, which the plugin keeps beside
                // the file.
                granted.push_str(&format!(
                    ",\"importTypes\":{}",
                    json_str(&cairn_compiler::dts::declarations(
                        &wasm,
                        &beside,
                        cairn_compiler::dts::Shape::Import,
                        &cairn_compiler::dts::Docs::of(&db)
                    ))
                ));
                // `run`'s import of a module named on the command line, which a bundler
                // would try to follow: never reached here, and marked so for Vite.
                loader = loader.replacen(
                    "await import(given.slice(at + 1))",
                    "await import(/* @vite-ignore */ given.slice(at + 1))",
                    1,
                );
            }
            // What the program uses and the modules it binds, for `run` to refuse a run that
            // doesn't grant or hand them over, as the native command does, before it starts.
            let quoted =
                |l: Vec<String>| l.iter().map(|s| json_str(s)).collect::<Vec<_>>().join(",");
            // Each was a capability's name in shape, and is held to what the program declares,
            // as the native command holds it (decision 0143).
            let parents = codegen::declared_parents(&wasm);
            for list in strings(req.get("grants")) {
                let typed = cairn_compiler::manifest::capabilities(&list).unwrap_or_default();
                if let Some(why) = cairn_compiler::manifest::unplaced(&typed, &parents) {
                    return refuse(format!("{stderr}error: `--grant`: {why}\n"));
                }
            }
            run_grant.retain(|g| parents.knows(g.split('(').next().unwrap_or(g)));
            granted.push_str(&format!(",\"run\":[{}]", quoted(run_grant)));
            granted.push_str(&format!(
                ",\"uses\":[{}],\"enough\":{},\"parents\":[{}],\"binds\":[{}],\"files\":{}",
                quoted(codegen::declared_uses(&wasm)),
                Value::Arr(
                    (codegen::limits::enough(&wasm).into_iter())
                        .map(|(about, said)| {
                            let about = about.into_iter().map(Value::from).collect();
                            Value::Arr(vec![Value::Arr(about), said.into()])
                        })
                        .collect()
                )
                .to_json(),
                quoted(codegen::parents_lines(&wasm)),
                quoted(codegen::extern_modules(&wasm)),
                codegen::uses_files(&wasm),
            ));
            let types = cairn_compiler::dts::declarations(
                &wasm,
                &source,
                cairn_compiler::dts::Shape::Loader,
                &cairn_compiler::dts::Docs::of(&db),
            );
            // For the bundler plugin (decision 0049): the names it exports, each function
            // of the root namespace and each namespace below it, as `instantiate()` gives
            // them; and, given what its configuration grants, why it refuses the program.
            let mut top: Vec<String> = Vec::new();
            for line in codegen::exports_lines(&wasm) {
                let Ok(f) = json::parse(&line) else { continue };
                if let Some(first) = f.get("name").as_str().and_then(|n| n.split('.').next()) {
                    if !top.iter().any(|t| t == first) {
                        top.push(first.to_string());
                    }
                }
            }
            granted.push_str(&format!(",\"exports\":[{}]", quoted(top)));
            if let Value::Arr(given) = req.get("grant") {
                let given: Vec<String> = given
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect();
                // A project's tests aren't in the bundle: what they use isn't asked of it.
                let own: Vec<String> = match db.layout() {
                    Some(l) => l
                        .members
                        .iter()
                        .filter(|m| m.role != cairn_compiler::project::Role::Test)
                        .map(|m| m.path.clone())
                        .collect(),
                    None => paths.clone(),
                };
                let how = |missing: &[String]| {
                    let all: Vec<String> = given
                        .iter()
                        .chain(missing)
                        .map(|c| json_str(&cairn_compiler::testing::grant_of(c)))
                        .collect();
                    format!(
                        "grant it in the plugin's configuration: `cairn({{ grant: [{}] }})`",
                        all.join(", ")
                    )
                };
                if let Some(why) = cairn_compiler::reach::refused(
                    &db,
                    &own,
                    &codegen::declared_uses(&wasm),
                    &codegen::declared_parents(&wasm),
                    &given,
                    &how,
                ) {
                    granted.push_str(&format!(",\"refused\":{}", json_str(&why)));
                }
            }
            // Which functions JavaScript isn't given, each with why.
            let left = codegen::left_out(&wasm).into_iter();
            let left = left.map(|(name, why)| Value::Arr(vec![name.into(), why.into()]));
            let left = Value::Arr(left.collect());
            Reply {
                json: format!(
                    "{{\"ok\":true,\"stderr\":{},\"name\":{},\"runs\":{},\"loader\":{},\"types\":{},\"forImport\":{},\"offers\":{},\"left\":{},\"arguments\":{}{granted}}}",
                    json_str(&stderr),
                    json_str(&stem),
                    codegen::has_entry(&wasm),
                    json_str(&loader),
                    json_str(&types),
                    json_str(&codegen::for_import(&wasm)),
                    codegen::for_import_any(&wasm),
                    left.to_json(),
                    json_str(&cairn_compiler::testing::run_arguments(&wasm))
                ),
                wasm,
            }
        }
    }
}

/// `cairn test` from npm (decisions 0049 and 0086): the units to test, each a file or a
/// project whose files the JavaScript read, run as the native command runs them. The tests
/// themselves run under Node, which only the JavaScript can start: the reply is the next
/// module of tests to run (`pending`, with its runner, and the module in the second slot),
/// or the report. The JavaScript runs it and makes the same request again with what the run
/// wrote (`ran`); what the steps before it found is kept here between the calls, so each
/// step is built twice at most, not once for every later step. A request with no `ran`
/// starts again.
pub fn test_request(input: &str) -> Reply {
    use cairn_compiler::codegen::TestInfo;
    use cairn_compiler::evals;
    use cairn_compiler::json::{self, Value};
    use cairn_compiler::recordings::{self, Asking, Asks};
    use cairn_compiler::testing::{self, Finished, Ran};
    use std::collections::HashMap;
    use std::time::Duration;
    let fail = |stderr: String| Reply {
        json: format!("{{\"ok\":false,\"stderr\":{}}}", json_str(&stderr)),
        wasm: Vec::new(),
    };
    // What is wrong is the command as it was typed: exit code 2 (decision 0106).
    let refuse = |stderr: String| Reply {
        json: format!(
            "{{\"ok\":false,\"usage\":true,\"stderr\":{}}}",
            json_str(&stderr)
        ),
        wasm: Vec::new(),
    };
    let req = match json::parse(input) {
        Ok(v) => v,
        Err(e) => return fail(format!("error: the request isn't JSON: {e}\n")),
    };
    // `--grant`, each as it was written: checked as the native command checks it.
    let mut granted = Vec::new();
    for list in strings(req.get("grants")) {
        match cairn_compiler::manifest::capabilities(&list) {
            Ok(caps) => granted.extend(caps),
            Err(why) => return refuse(format!("error: `--grant`: {why}")),
        }
    }
    // `--record` and `--model`, held to the native command's rules (decision 0115).
    let mut asking = Asking::default();
    for value in strings(req.get("record")) {
        match recordings::record_flag(value.strip_prefix("--record=")) {
            Ok(record) => asking.record = Some(record),
            Err(why) => return refuse(why),
        }
    }
    for given in strings(req.get("asked")) {
        match cairn_compiler::services::model_flag(&given) {
            Ok(model) => asking.models.push(model),
            Err(why) => return refuse(format!("error: `--model`: {why}")),
        }
    }
    let mut doc_tests = req.get("docTests").as_bool() != Some(false);
    let json_out = req.get("json").as_bool() == Some(true);
    let mut limit = match req.get("timeout") {
        Value::Num(s) if *s > 0.0 => Some(Duration::from_secs_f64(*s)),
        _ => None,
    };
    // `cairn eval` (decision 0134): the words after it, which are read here alone. The first
    // request has no files, and is told which to send.
    let options = match req.get("eval") {
        Value::Null => None,
        args => match evals::Options::read(&strings(args)) {
            Ok(o) => Some(o),
            Err(why) => return refuse(why),
        },
    };
    let now = req.get("now").as_bool() == Some(true);
    if let Some(o) = &options {
        if req.get("files").is_null() {
            let paths: Vec<String> = o.paths.iter().map(|p| json_str(p)).collect();
            return Reply {
                json: format!(
                    "{{\"ok\":true,\"paths\":[{}],\"timeout\":{},\"json\":{},\"yes\":{}}}",
                    paths.join(","),
                    o.limit
                        .map_or("null".into(), |l| l.as_secs_f64().to_string()),
                    o.json,
                    o.yes
                ),
                wasm: Vec::new(),
            };
        }
        doc_tests = false;
        limit = o.limit;
        granted = o.granted.clone();
        asking = o.asking(now);
    }
    // What the last run wrote, if this request follows one.
    let mut ran = match req.get("ran") {
        Value::Null => None,
        r => Some(Finished {
            rows: testing::rows(r.get("results").as_str().unwrap_or("")),
            ran: Ran {
                stderr: r.get("stderr").as_str().unwrap_or("").to_string(),
                status: r.get("status").as_str().unwrap_or("").to_string(),
                timed_out: r.get("timedOut").as_bool() == Some(true),
            },
        }),
    };
    let (mut results, mut step) = match ran {
        Some(_) => TESTING.with(|t| t.borrow_mut().take()).unwrap_or_default(),
        None => (Vec::new(), 0),
    };
    // The next run, if the step needs one: its module and runner.
    let mut next: Option<(Vec<u8>, String, bool)> = None;
    const PENDING: &str = "\u{0}pending";
    let mut run = |wasm: &[u8],
                   tests: &[TestInfo],
                   granted: &[String],
                   asks: &Asks,
                   database: Option<&cairn_compiler::migrations::Database>|
     -> Result<Finished, String> {
        match ran.take() {
            Some(f) => Ok(f),
            None => {
                let runner = testing::runner(wasm, tests, granted, asks, database);
                next = Some((wasm.to_vec(), runner, recordings::tells(tests, asks)));
                Err(PENDING.to_string())
            }
        }
    };
    // Every file's text, by the path it was named by, and the projects' manifests and files.
    let mut texts: HashMap<String, String> = HashMap::new();
    let text_of = |f: &Value| {
        (
            f.get("path").as_str().unwrap_or("").to_string(),
            f.get("text").as_str().unwrap_or("").to_string(),
        )
    };
    let mut laid: Vec<
        Result<
            (
                cairn_compiler::manifest::Manifest,
                cairn_compiler::project::Layout,
            ),
            String,
        >,
    > = Vec::new();
    for p in req.get("projects").as_array() {
        if let Some(why) = p.get("error").as_str() {
            laid.push(Err(why.to_string()));
            continue;
        }
        let shown = p.get("shown").as_str().unwrap_or("cairn.toml").to_string();
        let mut keep = |path: &str, text: &str| {
            texts.insert(path.to_string(), text.to_string());
        };
        laid.push(
            cairn_compiler::manifest::read(p.get("manifest").as_str().unwrap_or(""), &shown)
                .and_then(|m| {
                    let l = layout_of(p, &m, &shown, &mut keep)?;
                    Ok((m, l))
                })
                .map_err(String::from),
        );
    }
    let roots: Vec<String> = req
        .get("projects")
        .as_array()
        .iter()
        .map(|p| {
            let shown = p.get("shown").as_str().unwrap_or("cairn.toml");
            shown
                .rfind('/')
                .map_or(String::new(), |i| shown[..i].to_string())
        })
        .collect();
    let projects: Vec<Result<testing::Project, String>> = laid
        .iter()
        .zip(roots)
        .map(|(p, root)| match p {
            Ok((m, layout)) => Ok(testing::Project {
                name: &m.name,
                layout,
                test_grant: if options.as_ref().is_some_and(|o| o.no_grants) {
                    &[]
                } else {
                    &m.test_grant
                },
                root,
                models: &m.models,
                secrets: &m.run_secrets,
                run_grant: &m.run_grant,
            }),
            Err(why) => Err(why.clone()),
        })
        .collect();
    // Each file named: its text if it is no project's, or its project and the path that
    // project knows it by, if the project has it.
    let mut files = Vec::new();
    let mut member_of = Vec::new();
    let mut unreadable: HashMap<String, String> = HashMap::new();
    for f in req.get("files").as_array() {
        let (path, text) = text_of(f);
        let member = match (f.get("project"), f.get("member").as_str()) {
            (Value::Num(n), Some(member)) => {
                let n = *n as usize;
                let known = match projects.get(n) {
                    Some(Ok(p)) => p.layout.index(member).is_some(),
                    Some(Err(_)) => true,
                    None => false,
                };
                known.then(|| (n, member.to_string()))
            }
            _ => None,
        };
        if member.is_none() {
            match f.get("error").as_str() {
                Some(why) => unreadable.insert(path.clone(), why.to_string()),
                None => texts.insert(path.clone(), text),
            };
        }
        files.push(path);
        member_of.push(member);
    }
    let read = |path: &str| match texts.get(path) {
        Some(text) => Ok(text.clone()),
        None => Err(format!(
            "error: can't read {path}: {}\n",
            unreadable.get(path).map_or("not found", String::as_str)
        )),
    };
    if let Some(why) = testing::unplaced(&granted, &files, &projects, &read) {
        return refuse(format!("error: `--grant`: {why}"));
    }
    let units = testing::units(&files, &member_of);
    while let Some(unit) = units.get(step) {
        let asking = asking.after(&results);
        match testing::test_unit(
            unit, &files, &projects, &read, limit, doc_tests, &granted, &asking, &mut run,
        ) {
            Ok(r) => results.extend(r),
            Err(e) if e == PENDING => break,
            Err(e) => return fail(e),
        }
        step += 1;
    }
    if let Some((wasm, runner, tells)) = next {
        TESTING.with(|t| *t.borrow_mut() = Some((results, step)));
        return Reply {
            json: format!(
                "{{\"ok\":true,\"pending\":true,\"tells\":{tells},\"runner\":{},\"loader\":{}}}",
                json_str(&runner),
                json_str(&codegen::loader_js("p.wasm"))
            ),
            wasm,
        };
    }
    let mut stderr = String::new();
    let (stdout, success) = match &options {
        None => testing::report(&results, files.len(), json_out),
        Some(o) => {
            if let Some(record) = o.live.filter(|_| !now) {
                // The names of what is set where the command runs, and nothing of what it is.
                let set = strings(req.get("set"));
                match evals::plan(&results, record, o.most, &|key| {
                    set.iter().any(|s| s == key)
                }) {
                    Err(why) => return fail(format!("{why}\n")),
                    Ok(None) => stderr = evals::nothing(&results, record).to_string(),
                    // Said, and agreed to, before the request that asks.
                    Ok(Some(plan)) => {
                        return Reply {
                            json: format!(
                                "{{\"ok\":true,\"plan\":{},\"nobody\":{}}}",
                                json_str(&plan),
                                json_str(evals::NOBODY)
                            ),
                            wasm: Vec::new(),
                        };
                    }
                }
            }
            evals::report(&results, files.len(), o.json, now)
        }
    };
    Reply {
        json: format!(
            "{{\"ok\":true,\"success\":{success},\"stdout\":{},\"stderr\":{}}}",
            json_str(&stdout),
            json_str(&stderr)
        ),
        wasm: Vec::new(),
    }
}

/// The loader a compiled program runs with, for a module the caller already holds.
pub fn loader() -> String {
    codegen::loader_js("program.wasm")
}

/// The compiler's version, as `cairn --version` would say it.
pub fn version() -> &'static str {
    cairn_compiler::VERSION
}

// ------------------------------------------------------------------ the exported surface

/// What a `cairn test` run's steps so far found, and the step it is on.
type Testing = (Vec<(String, cairn_compiler::testing::FileResult)>, usize);

thread_local! {
    static TESTING: RefCell<Option<Testing>> = const { RefCell::new(None) };
    static OUT: RefCell<[Vec<u8>; 2]> = const { RefCell::new([Vec::new(), Vec::new()]) };
}

/// What the compiler said when it panicked, kept by a hook before the abort, which leaves
/// nowhere to print on this target: `cairn_panicked` hands it over, so a compiler bug arrives
/// with its message and place, not as a bare trap (research N, item 8).
static PANIC_HOOK: std::sync::Once = std::sync::Once::new();
thread_local! {
    static PANICKED: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Slot 0 gets what the last panic said, or nothing.
#[no_mangle]
pub extern "C" fn cairn_panicked() {
    let said = PANICKED.with(|p| p.try_borrow().map(|p| p.clone()).unwrap_or_default());
    keep(Reply {
        json: said,
        wasm: Vec::new(),
    });
}

fn keep(reply: Reply) {
    OUT.with(|o| *o.borrow_mut() = [reply.json.into_bytes(), reply.wasm]);
}

/// # Safety
/// `ptr` must come from `cairn_alloc(len)` and hold `len` written bytes.
unsafe fn take(ptr: *mut u8, len: usize) -> String {
    let bytes = if len == 0 {
        Vec::new()
    } else {
        Vec::from_raw_parts(ptr, len, len)
    };
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Memory for the caller to write `len` bytes of text into. The request that takes the
/// text frees it.
#[no_mangle]
pub extern "C" fn cairn_alloc(len: usize) -> *mut u8 {
    // Every request writes its input first, so the hook is in place before any work.
    PANIC_HOOK.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            let said = info.to_string();
            PANICKED.with(|p| {
                if let Ok(mut p) = p.try_borrow_mut() {
                    *p = said;
                }
            });
        }))
    });
    let mut bytes = vec![0u8; len];
    let ptr = bytes.as_mut_ptr();
    std::mem::forget(bytes);
    ptr
}

/// Checks (and with `build` not 0, compiles) the program. Slot 0 gets the report, slot 1
/// the module.
///
/// # Safety
/// Each pointer must come from `cairn_alloc` with its length, fully written.
#[no_mangle]
pub unsafe extern "C" fn cairn_check(
    name: *mut u8,
    name_len: usize,
    text: *mut u8,
    text_len: usize,
    build: u32,
) {
    let (name, text) = (take(name, name_len), take(text, text_len));
    keep(check(&name, &text, build != 0));
}

/// Formats the program. Slot 0 gets `{ ok, text }`.
///
/// # Safety
/// Each pointer must come from `cairn_alloc` with its length, fully written.
#[no_mangle]
pub unsafe extern "C" fn cairn_format(
    name: *mut u8,
    name_len: usize,
    text: *mut u8,
    text_len: usize,
) {
    let (name, text) = (take(name, name_len), take(text, text_len));
    keep(format_source(&name, &text));
}

/// Puts the loader's JavaScript in slot 0.
/// # Safety
/// `ptr` must come from `cairn_alloc(len)` and hold `len` written bytes: the request, JSON.
#[no_mangle]
pub unsafe extern "C" fn cairn_request(ptr: *mut u8, len: usize) {
    let input = take(ptr, len);
    keep(request(&input));
}

/// # Safety
/// `ptr` must come from `cairn_alloc(len)` and hold `len` written bytes: the request, JSON.
#[no_mangle]
pub unsafe extern "C" fn cairn_test(ptr: *mut u8, len: usize) {
    let input = take(ptr, len);
    keep(test_request(&input));
}

#[no_mangle]
pub extern "C" fn cairn_loader() {
    keep(Reply {
        json: loader(),
        wasm: Vec::new(),
    });
}

/// Puts the compiler's version in slot 0.
#[no_mangle]
pub extern "C" fn cairn_version() {
    keep(Reply {
        json: version().to_string(),
        wasm: Vec::new(),
    });
}

/// Where a slot's bytes are. Good until the next request.
#[no_mangle]
pub extern "C" fn cairn_out_ptr(slot: u32) -> *const u8 {
    OUT.with(|o| o.borrow()[(slot as usize).min(1)].as_ptr())
}

/// How many bytes a slot holds.
#[no_mangle]
pub extern "C" fn cairn_out_len(slot: u32) -> usize {
    OUT.with(|o| o.borrow()[(slot as usize).min(1)].len())
}

/// The project that `p` holds, as `project.mjs` read it, with its packages: `keep` is given
/// every file's path and text.
fn layout_of(
    p: &cairn_compiler::json::Value,
    manifest: &cairn_compiler::manifest::Manifest,
    shown: &str,
    keep: &mut dyn FnMut(&str, &str),
) -> Result<cairn_compiler::project::Layout, Broken> {
    use cairn_compiler::json::Value;
    use cairn_compiler::lock;
    use cairn_compiler::packages::{join, leads, Read, Used};
    let text = |v: &Value, k: &str| v.get(k).as_str().unwrap_or("").to_string();
    let mut files = |p: &Value| -> Vec<cairn_compiler::manifest::Found> {
        let found = p.get("files").as_array().iter().map(|f| {
            let path = text(f, "path");
            keep(&path, f.get("text").as_str().unwrap_or(""));
            cairn_compiler::manifest::Found {
                folders: strings(f.get("folders")),
                path,
                folder: text(f, "folder"),
                test: f.get("test").as_bool() == Some(true),
            }
        });
        found.collect()
    };
    let lock = program_lock(p)?;
    let uses = |p: &Value, m: &cairn_compiler::manifest::Manifest, shown: &str| {
        let at = p.get("uses").as_array();
        let each = m.dependencies.iter().enumerate();
        let each = each.map(|(i, d)| {
            let at = at.get(i).and_then(Value::as_str).map(str::to_string);
            match lock::leads(d, lock.as_ref(), shown, p.has("fetched"))? {
                lock::Leads::Path(_) => leads(d, at, &text(p, "folder"), shown),
                lock::Leads::Fetched(locked) => Ok(Used {
                    line: d.clone(),
                    folder: at.ok_or_else(|| lock::not_here(locked))?,
                }),
            }
        });
        each.collect::<Result<Vec<_>, Broken>>()
    };
    let mut own = files(p);
    let mut used = uses(p, manifest, shown)?;
    let mut packages = Vec::new();
    // The package itself, and a program that uses it (decision 0148).
    let user;
    let mut manifest = manifest;
    if p.get("asUsed").as_bool() == Some(true) {
        user = cairn_compiler::publishing::user_of(manifest);
        packages.push(Read {
            folder: text(p, "folder"),
            files: std::mem::take(&mut own),
            uses: std::mem::take(&mut used),
            shown: shown.to_string(),
            manifest: cairn_compiler::manifest::read(&text(p, "manifest"), shown)?,
        });
        used.push(Used {
            line: user.dependencies[0].clone(),
            folder: text(p, "folder"),
        });
        manifest = &user;
    }
    let mut code = Vec::new();
    for one in p.get("packages").as_array() {
        let shown = text(one, "shown");
        // One from the registry is what the lock says, to the byte (decision 0147).
        let fetched = one.get("fetched");
        if let Some(locked) = lock.as_ref().and_then(|l| l.get(&text(fetched, "name"))) {
            lock::holds(locked, &pairs(fetched.get("files")))?;
            let folder = shown.trim_end_matches("cairn.toml");
            let sources = one.get("files").as_array().iter().map(|f| {
                let path = text(f, "path");
                let path = path.strip_prefix(folder).unwrap_or(&path).to_string();
                (path, text(f, "text"))
            });
            let there = cairn_compiler::fetching::Folder {
                manifest: text(one, "manifest"),
                files: Vec::new(),
                sources: sources.filter(|(p, _)| p.starts_with("src/")).collect(),
            };
            code.push((locked.name.clone(), there));
        }
        let manifest = cairn_compiler::manifest::read(&text(one, "manifest"), &shown)?;
        packages.push(Read {
            folder: text(one, "folder"),
            files: files(one),
            uses: uses(one, &manifest, &shown)?,
            shown,
            manifest,
        });
    }
    if let Some(lock) = &lock {
        let held = cairn_compiler::fetching::as_its_code_says(lock, &code);
        held.map_err(|why| Broken::new(lock::FILE, why))?;
    }
    let layout = cairn_compiler::manifest::layout(manifest, own, shown)?;
    let layout = match p.get("offered").as_bool() == Some(true) {
        true => layout.without_program(),
        false => layout,
    };
    let layout = cairn_compiler::manifest::with_database(layout, manifest, || {
        migrations(p.get("migrations"))
    })?;
    join(layout, &used, shown, packages)
}

/// The lock of the project that `p` holds, if it has one (decision 0147).
fn program_lock(
    p: &cairn_compiler::json::Value,
) -> Result<Option<cairn_compiler::lock::Lock>, Broken> {
    let read = |text: &str| {
        cairn_compiler::lock::Lock::read(text)
            .map_err(|why| Broken::new(cairn_compiler::lock::FILE, format!("cairn.lock: {why}")))
    };
    p.get("cairnLock").as_str().map(read).transpose()
}

/// Where each line of `[dependencies]` leads, for the JavaScript to read what is there: a path
/// from the manifest's folder, or the name and version of a package that was fetched. `null` is
/// one that the lock can't place, which is said when the program is built.
fn places(
    manifest: &cairn_compiler::manifest::Manifest,
    p: &cairn_compiler::json::Value,
) -> Vec<String> {
    use cairn_compiler::lock::{leads, Leads};
    let lock = program_lock(p).ok().flatten();
    let fetched = p.get("fetched").as_bool() == Some(true);
    let each = manifest.dependencies.iter();
    each.map(|d| match leads(d, lock.as_ref(), "", fetched) {
        Ok(Leads::Path(path)) => format!("{{\"path\":{}}}", json_str(path)),
        Ok(Leads::Fetched(l)) => format!(
            "{{\"name\":{},\"version\":\"{}\"}}",
            json_str(&l.name),
            l.version
        ),
        Err(_) => "null".into(),
    })
    .collect()
}

/// The pairs of strings in a request's list.
fn pairs(v: &cairn_compiler::json::Value) -> Vec<(String, String)> {
    let each = v.as_array().iter().map(strings);
    each.filter_map(|p| Some((p.first()?.clone(), p.get(1)?.clone())))
        .collect()
}

/// The files of a project's `db` folder, as the npm command read them (`project.mjs`).
fn migrations(given: &cairn_compiler::json::Value) -> Result<Vec<(String, String)>, Broken> {
    let text =
        |f: &cairn_compiler::json::Value, k: &str| f.get(k).as_str().unwrap_or("").to_string();
    Ok(given
        .as_array()
        .iter()
        .map(|f| (text(f, "path"), text(f, "text")))
        .collect())
}

/// The strings of a request's list, or none.
fn strings(v: &cairn_compiler::json::Value) -> Vec<String> {
    v.as_array()
        .iter()
        .filter_map(|x| x.as_str().map(str::to_string))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_good_program_is_checked_and_built() {
        let r = check("main.crn", "Console.Print(1 + 2);\n", true);
        assert!(r.json.contains("\"errors\":0"), "{}", r.json);
        assert!(
            r.json.contains("\"built\":true,\"runs\":true"),
            "{}",
            r.json
        );
        assert_eq!(&r.wasm[..4], b"\0asm");
        // Checking alone builds nothing.
        let r = check("main.crn", "Console.Print(1 + 2);\n", false);
        assert!(r.wasm.is_empty() && r.json.contains("\"built\":false"));
    }

    #[test]
    fn a_program_is_called_what_its_file_is_on_any_system() {
        let r = request(
            r#"{"command":"build","file":{"name":"app.crn","path":"C:\\work\\app.crn","text":"Console.Print(1);\n"}}"#,
        );
        assert!(r.json.contains("\"name\":\"app\""), "{}", r.json);
        assert!(!r.json.contains("work"), "{}", r.json);
    }

    #[test]
    fn a_wrong_program_gets_the_report_cairn_check_gives() {
        let r = check("main.crn", "let x: int = \"no\";\n", true);
        assert!(r.wasm.is_empty());
        assert!(r.json.contains("\"errors\":1"), "{}", r.json);
        assert!(r.json.contains("error[C0204]"), "{}", r.json);
        assert!(r.json.contains("--> main.crn:1:14"), "{}", r.json);
        assert!(r.json.contains("Checked 1 file: 1 error."), "{}", r.json);
    }

    #[test]
    fn formatting_gives_the_text_or_the_reason() {
        let r = format_source("main.crn", "let  x=1;\n");
        assert_eq!(r.json, "{\"ok\":true,\"text\":\"let x = 1;\\n\"}");
        let r = format_source("main.crn", "let s = \"open;\n");
        assert!(r.json.starts_with("{\"ok\":false") && r.json.contains("C0102"));
    }

    #[test]
    fn the_exported_functions_pass_text_through_memory() {
        let send = |s: &str| {
            let p = cairn_alloc(s.len());
            unsafe { std::ptr::copy_nonoverlapping(s.as_ptr(), p, s.len()) };
            (p, s.len())
        };
        let (n, nl) = send("a.crn");
        let (t, tl) = send("Console.Print(\"héllo\");\n");
        unsafe { cairn_check(n, nl, t, tl, 1) };
        let out = |slot| unsafe {
            std::slice::from_raw_parts(cairn_out_ptr(slot), cairn_out_len(slot)).to_vec()
        };
        assert!(String::from_utf8(out(0))
            .unwrap()
            .contains("\"built\":true"));
        assert_eq!(&out(1)[..4], b"\0asm");
        cairn_loader();
        assert!(String::from_utf8(out(0))
            .unwrap()
            .contains("export async function instantiate"));
    }
}
