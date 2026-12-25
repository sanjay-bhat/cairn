//! Code mode's checking (decision 0093): a model's program, one entry file, beside the files
//! `cairn tools` generated for its servers, checked as one project and, when it checks,
//! built counting its steps. What a runner needs to refuse a program before any of it runs
//! is here: its errors with their fixes, each `extern` it declares, and what it reaches of
//! each tool, with the lines and whether each call is inside a loop. The runner itself, in
//! `cairn-lang/codemode`, holds what this says to the host's grant.

use crate::db::Database;
use crate::diag::{json_str, Diagnostic, SourceFile};
use crate::syntax::ast::{Expr, ExprKind, FnBody, Item, ItemKind, Stmt, TopDecl};
use crate::syntax::walk;

/// The program's file, as its errors and its frames name it.
pub const PROGRAM: &str = "src/main.crn";

/// A tool the program can call: its capability, and where it calls it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reached {
    pub server: String,
    /// As the server names it.
    pub tool: String,
    /// `Tracker.SearchIssues`, the method and the capability.
    pub capability: String,
    /// Each call: its line, and whether it is written inside a loop.
    pub calls: Vec<(usize, bool)>,
    /// What the server says of the tool ("The server says: it only reads."), its word only.
    pub said: Option<String>,
}

/// What checking a program says.
pub struct Checked {
    /// Each diagnostic, as `cairn check --format json` writes it, the program's first.
    pub diagnostics: Vec<String>,
    pub errors: usize,
    /// The line of each `extern` the program declares, which a runner refuses.
    pub externs: Vec<usize>,
    pub reach: Vec<Reached>,
    /// The module, counting its steps, when the program checks and `build` was asked.
    pub wasm: Option<Vec<u8>>,
}

/// The longest program a model may hand over, in bytes. The ones the gate's models wrote were
/// under 4 KB; what a host reads for it costs the host.
pub const MAX_PROGRAM_BYTES: usize = 128 * 1024;

/// Checks `program` beside `tools`, each a server's name and the file generated for it.
/// `memory_pages` is the most linear memory its module may have, for its buffers. `Err` is a
/// problem with the tools, which is the host's, not the program's.
pub fn check(
    tools: &[(String, String)],
    program: &str,
    build: bool,
    memory_pages: Option<u32>,
) -> Result<Checked, String> {
    if let Some(d) = crate::syntax::larger_than(program, MAX_PROGRAM_BYTES) {
        let source = SourceFile::new(PROGRAM.to_string(), String::new());
        return Ok(Checked {
            diagnostics: vec![d.to_json(&source)],
            errors: 1,
            externs: Vec::new(),
            reach: Vec::new(),
            wasm: None,
        });
    }
    // A namespace no server's type can be: a server's type is made of its letters and digits,
    // so it never ends in `_` (a server named `codemode` collided, review of 20 December 2026).
    let manifest =
        crate::manifest::manifest("[package]\nname = \"codemode\"\nnamespace = \"Program_\"\n")?;
    let mut db = Database::new();
    if let Some(pages) = memory_pages {
        db.limit_memory(pages);
    }
    let mut found = vec![crate::manifest::Found {
        folders: Vec::new(),
        path: PROGRAM.into(),
        folder: "src".into(),
        test: false,
    }];
    db.set_file(PROGRAM, program);
    let mut types: Vec<(String, String, crate::tools::Pinned, String)> = Vec::new();
    for (server, source) in tools {
        let Some(pinned) = crate::tools::pins(source) else {
            return Err(format!(
                "the tools for `{server}` aren't a file `cairn tools` generated: generate them with `cairn tools {server} <tools.json>`"
            ));
        };
        if pinned.server != *server {
            return Err(format!(
                "the tools handed over as `{server}` were generated for `{}`",
                pinned.server
            ));
        }
        let owner = crate::tools::server_type(server)?;
        if types.iter().any(|(s, ..)| s == server) {
            return Err(format!("the tools for `{server}` are handed over twice"));
        }
        let path = format!("src/{server}.tools.crn");
        db.set_file(&path, source.as_str());
        found.push(crate::manifest::Found {
            folders: Vec::new(),
            path: path.clone(),
            folder: "src".into(),
            test: false,
        });
        types.push((server.clone(), owner, pinned, path));
    }
    let mut layout = crate::manifest::layout(&manifest, found, "cairn.toml")?;
    // A program that asks a model is refused for its capability, as one that uses `Net` is,
    // and not told to name the model in a manifest it doesn't have (decision 0114).
    layout.models = None;
    db.set_project(layout);

    let mut diagnostics = Vec::new();
    let mut errors = 0;
    let paths: Vec<&str> = std::iter::once(PROGRAM)
        .chain(types.iter().map(|t| t.3.as_str()))
        .collect();
    for path in &paths {
        let source = SourceFile::new(path.to_string(), db.text(path).to_string());
        for d in db.diagnostics(path).iter() {
            errors += usize::from(d.is_error());
            // A model has no `cairn.toml` to put a database in, so it isn't told to (decision
            // 0113).
            let d = match d.code {
                "C0314" => Diagnostic {
                    label: Some("no database here".into()),
                    notes: vec!["this run hands the program its tools and nothing else: use one that gives what you need".into()],
                    ..d.clone()
                },
                _ => d.clone(),
            };
            diagnostics.push(d.to_json(&source));
        }
    }

    let source = SourceFile::new(PROGRAM.to_string(), program.to_string());
    let (file, _) = crate::syntax::parse_file(program);
    let mut externs = Vec::new();
    let mut calls: Vec<(String, String, usize, bool)> = Vec::new();
    for d in &file.decls {
        match d {
            TopDecl::Stmt(s) => stmt(s, false, &mut |e, looped| {
                call(e, looped, &source, &mut calls)
            }),
            TopDecl::Item(item) => {
                self::item(item, &source, &mut externs, &mut calls);
            }
            _ => {}
        }
    }
    let mut reach = Vec::new();
    for (server, owner, pinned, _) in &types {
        let tools_source = tools
            .iter()
            .find(|(s, _)| s == server)
            .map_or("", |(_, t)| t.as_str());
        for pin in &pinned.tools {
            let here: Vec<(usize, bool)> = calls
                .iter()
                .filter(|(o, m, ..)| o == owner && *m == pin.method)
                .map(|(.., line, looped)| (*line, *looped))
                .collect();
            if here.is_empty() {
                continue;
            }
            reach.push(Reached {
                server: server.clone(),
                tool: pin.tool.clone(),
                capability: format!("{owner}.{}", pin.method),
                calls: here,
                said: crate::tools::said(tools_source, &pin.method),
            });
        }
    }

    let wasm = if build && errors == 0 {
        match db.build_project_counting() {
            Ok(w) => Some(w),
            Err(files) => {
                for (path, diags) in files {
                    let text = if path.is_empty() {
                        String::new()
                    } else {
                        db.text(&path).to_string()
                    };
                    let source = SourceFile::new(path, text);
                    for d in diags.iter() {
                        errors += usize::from(d.is_error());
                        diagnostics.push(d.to_json(&source));
                    }
                }
                None
            }
        }
    } else {
        None
    };
    Ok(Checked {
        diagnostics,
        errors,
        externs,
        reach,
        wasm,
    })
}

fn item(
    item: &Item,
    source: &SourceFile,
    externs: &mut Vec<usize>,
    calls: &mut Vec<(String, String, usize, bool)>,
) {
    let members = |list: &[Item],
                   externs: &mut Vec<usize>,
                   calls: &mut Vec<(String, String, usize, bool)>| {
        for m in list {
            self::item(m, source, externs, calls);
        }
    };
    let mut look = |e: &Expr, looped: bool| call(e, looped, source, calls);
    // Every kind of declaration that holds code, so no call of a tool is left out of the
    // reach report (an enum's or an interface's method was, review of 20 December 2026).
    match &item.kind {
        ItemKind::Extern(_) => externs.push(source.line_col(item.span.start).0),
        ItemKind::Class(c) if c.is_extern => externs.push(source.line_col(item.span.start).0),
        ItemKind::Function(f) => match &f.body {
            Some(FnBody::Expr(e)) => expr(e, false, &mut look),
            Some(FnBody::Block(b)) => walk::block_children(b, &mut |c| expr(c, false, &mut look)),
            None => {}
        },
        ItemKind::Property(p) => expr(&p.body, false, &mut look),
        ItemKind::Constructor(c) => {
            walk::block_children(&c.body, &mut |e| expr(e, false, &mut look))
        }
        ItemKind::Field(f) => {
            if let Some(init) = &f.init {
                expr(init, false, &mut look);
            }
        }
        ItemKind::Record(r) => members(&r.members, externs, calls),
        ItemKind::Class(c) => members(&c.members, externs, calls),
        ItemKind::Enum(e) => members(&e.members, externs, calls),
        ItemKind::Interface(i) => members(&i.members, externs, calls),
        ItemKind::Extend(x) => members(&x.members, externs, calls),
        ItemKind::Test(_) | ItemKind::Eval(_) => {}
    }
}

fn stmt(s: &Stmt, looped: bool, f: &mut dyn FnMut(&Expr, bool)) {
    walk::stmt_children(s, &mut |e| expr(e, looped, f));
}

/// Visits `e` and everything inside it, saying of each whether it is inside a loop.
fn expr(e: &Expr, looped: bool, f: &mut dyn FnMut(&Expr, bool)) {
    f(e, looped);
    let inner = looped
        || matches!(
            e.kind,
            ExprKind::While { .. } | ExprKind::For { .. } | ExprKind::Foreach { .. }
        );
    walk::children(e, &mut |c| {
        // A loop's condition runs each turn too, so everything under the loop counts.
        expr(c, inner, f)
    });
}

/// `Tracker.SearchIssues(...)`: a call of a static method of a type, which is how a program
/// calls a tool.
fn call(e: &Expr, looped: bool, source: &SourceFile, out: &mut Vec<(String, String, usize, bool)>) {
    let ExprKind::Call { callee, .. } = &e.kind else {
        return;
    };
    let ExprKind::Field { base, name } = &callee.kind else {
        return;
    };
    let ExprKind::Name(owner) = &base.kind else {
        return;
    };
    out.push((
        owner.name.clone(),
        name.name.clone(),
        source.line_col(e.span.start).0,
        looped,
    ));
}

impl Checked {
    /// What a runner is told, as JSON: everything but the module.
    pub fn to_json(&self) -> String {
        let reach: Vec<String> = self
            .reach
            .iter()
            .map(|r| {
                let calls: Vec<String> = r
                    .calls
                    .iter()
                    .map(|(line, looped)| format!("{{\"line\":{line},\"inLoop\":{looped}}}"))
                    .collect();
                format!(
                    "{{\"server\":{},\"tool\":{},\"capability\":{},\"calls\":[{}],\"said\":{}}}",
                    json_str(&r.server),
                    json_str(&r.tool),
                    json_str(&r.capability),
                    calls.join(","),
                    r.said.as_deref().map_or("null".into(), json_str)
                )
            })
            .collect();
        let externs: Vec<String> = self.externs.iter().map(|l| l.to_string()).collect();
        format!(
            "{{\"errors\":{},\"diagnostics\":[{}],\"externs\":[{}],\"reach\":[{}]}}",
            self.errors,
            self.diagnostics.join(","),
            externs.join(","),
            reach.join(",")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracker() -> (String, String) {
        let list = r#"{"tools":[
            {"name":"search_issues","inputSchema":{"type":"object","properties":{"state":{"type":"string"}},"required":["state"]},"annotations":{"readOnlyHint":true}},
            {"name":"add_label","inputSchema":{"type":"object","properties":{"id":{"type":"integer"},"label":{"type":"string"}},"required":["id","label"]}}]}"#;
        (
            "tracker".into(),
            crate::tools::generate("tracker", list, "2026-12-20").unwrap(),
        )
    }

    #[test]
    fn a_program_that_asks_for_a_database_isnt_sent_to_a_manifest() {
        let program = "using Std.Db;\nuses Db;\n\nlet db = (await Db.Open())?;\n";
        let c = check(&[tracker()], program, true, None).unwrap();
        assert!(c.wasm.is_none() && c.errors == 1);
        let said = &c.diagnostics[0];
        assert!(said.contains("C0314") && said.contains("hands the program its tools"));
        assert!(!said.contains("cairn.toml"), "{said}");
    }

    #[test]
    fn a_program_that_checks_says_what_it_reaches_and_builds() {
        let program = "uses Tracker.SearchIssues, Tracker.AddLabel;

let found = (await Tracker.SearchIssues(\"open\"))?;
foreach (word in found.Split(\" \")) {
    (await Tracker.AddLabel(1, word))?;
}
Console.Print(found);
";
        let c = check(&[tracker()], program, true, None).unwrap();
        assert_eq!(c.errors, 0, "{:?}", c.diagnostics);
        assert!(c.externs.is_empty());
        let reached: Vec<(&str, &[(usize, bool)])> = c
            .reach
            .iter()
            .map(|r| (r.capability.as_str(), r.calls.as_slice()))
            .collect();
        assert_eq!(
            reached,
            [
                ("Tracker.SearchIssues", &[(3, false)][..]),
                ("Tracker.AddLabel", &[(5, true)][..])
            ]
        );
        assert_eq!(
            c.reach[0].said.as_deref(),
            Some("The server says: it only reads.")
        );
        let wasm = c.wasm.clone().unwrap();
        assert!(wasm.windows(11).any(|w| w == b"cairn.steps"));
        assert!(c.to_json().contains("\"inLoop\":true"));
    }

    #[test]
    fn errors_and_externs_are_said_and_nothing_is_built() {
        let c = check(&[tracker()], "let n: int = \"x\";\n", true, None).unwrap();
        assert_eq!(c.errors, 1);
        assert!(c.diagnostics[0].contains("C0204"), "{}", c.diagnostics[0]);
        assert!(
            c.diagnostics[0].contains("src/main.crn"),
            "{}",
            c.diagnostics[0]
        );
        assert!(c.wasm.is_none());
        let c = check(
            &[tracker()],
            "uses Ffi;\n\n[Js(\"f\", module: \"m\")]\nextern int F() uses Ffi;\n\nConsole.Print(F());\n",
            false,
            None,
        )
        .unwrap();
        assert_eq!(c.externs, [3]);
    }

    /// Every kind of declaration that holds code is looked into (an enum's method wasn't,
    /// review of 20 December 2026), and two servers, or one named like the program's
    /// project, go together.
    #[test]
    fn a_tool_called_from_anywhere_is_reached() {
        let program = "uses Tracker.SearchIssues, Tracker.AddLabel;

enum E {
    A;

    public static async Result<string, ToolError> Go() uses Tracker.SearchIssues => await Tracker.SearchIssues(\"x\");
}

interface Labeller {
    async Result<string, ToolError> Do() uses Tracker.AddLabel => await Tracker.AddLabel(1, \"x\");
}

Console.Print(await E.Go());
";
        let c = check(&[tracker()], program, false, None).unwrap();
        assert_eq!(c.errors, 0, "{:?}", c.diagnostics);
        let reached: Vec<&str> = c.reach.iter().map(|r| r.capability.as_str()).collect();
        assert_eq!(reached, ["Tracker.SearchIssues", "Tracker.AddLabel"]);
        let list = r#"{"tools":[{"name":"search","outputSchema":{"type":"object","properties":{"hits":{"type":"array","items":{"type":"object","properties":{"url":{"type":"string"}},"required":["url"]}}},"required":["hits"]}}]}"#;
        let two = [
            (
                "web".to_string(),
                crate::tools::generate("web", list, "2026-12-20").unwrap(),
            ),
            (
                "docs".to_string(),
                crate::tools::generate("docs", list, "2026-12-20").unwrap(),
            ),
            (
                "codemode".to_string(),
                crate::tools::generate("codemode", list, "2026-12-20").unwrap(),
            ),
        ];
        let c = check(&two, "Console.Print(1);\n", true, None).unwrap();
        assert_eq!(c.errors, 0, "{:?}", c.diagnostics);
    }

    #[test]
    fn tools_that_arent_generated_are_the_hosts_problem() {
        let refused = |tools: &[(String, String)]| {
            check(tools, "Console.Print(1);\n", false, None)
                .err()
                .unwrap()
        };
        assert!(refused(&[("tracker".into(), "Console.Print(2);\n".into())])
            .contains("aren't a file `cairn tools` generated"));
        let (_, source) = tracker();
        assert!(
            refused(&[("chat".into(), source.clone())]).contains("were generated for `tracker`")
        );
        assert!(refused(&[tracker(), tracker()]).contains("twice"));
    }
}
