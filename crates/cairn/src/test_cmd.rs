//! `cairn test`: runs the `test` blocks in the given files (decision 0024).
//!
//! Each file is built with its tests as exported functions. A small JavaScript runner
//! gives every test a fresh instance of the module, runs the top-level `let`s and then
//! the test, and writes what happened to a file this command reads back.

use super::{node_problem, Outcome};
use cairn_compiler::codegen::{self, TestInfo};
use cairn_compiler::recordings::{self, Asking, Asks};
use cairn_compiler::testing::{self, Finished, Ran};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The most files one run collects: a folder far larger than a project was named by mistake.
const MAX_TEST_FILES: usize = 5_000;

/// Every `.crn` file named, or under a directory named, in a stable order.
pub(crate) fn collect(paths: &[String]) -> Result<Vec<String>, String> {
    fn walk(dir: &Path, top: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        entries.sort();
        for p in entries {
            let hidden = p
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'));
            if hidden {
                continue;
            }
            // A link to a folder isn't followed: it can point anywhere, or back at itself.
            // A link to a file is taken only if the file is under the folder that was named:
            // a link called `notes.crn` to a private file elsewhere would otherwise have
            // that file read, and quoted in the errors.
            let linked = std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink());
            if p.is_dir() {
                if !linked
                    && p.file_name()
                        .is_some_and(|n| n != "target" && n != "node_modules")
                {
                    walk(&p, top, out)?;
                }
            } else if p.extension().is_some_and(|e| e == "crn") {
                let stays = !linked
                    || std::fs::canonicalize(&p).is_ok_and(|real| {
                        real.starts_with(top) && real.extension().is_some_and(|e| e == "crn")
                    });
                if stays {
                    out.push(p);
                }
            }
            if out.len() > MAX_TEST_FILES {
                return Err(std::io::Error::other(format!(
                    "more than {MAX_TEST_FILES} Cairn files here; name a smaller folder"
                )));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    for p in paths {
        let path = Path::new(p);
        if path.is_dir() {
            let mut found = Vec::new();
            let top =
                std::fs::canonicalize(path).map_err(|e| format!("error: can't read {p}: {e}"))?;
            walk(path, &top, &mut found).map_err(|e| format!("error: can't read {p}: {e}"))?;
            files.extend(found.iter().map(|f| f.to_string_lossy().into_owned()));
        } else {
            files.push(p.clone());
        }
    }
    Ok(files)
}

/// Runs the runner in `dir`. With a limit, Node is stopped when it has run that long: a
/// test that never finishes is then a failed test, not a command that never returns. With
/// `tells`, what it says goes to this command's standard error: what a recording will ask,
/// before it does, and what it cost.
fn run_node(node: &str, dir: &Path, limit: Option<Duration>, tells: bool) -> Result<Ran, String> {
    let start_failed = |e: std::io::Error| format!("error: couldn't start {node}: {e}");
    // Standard error goes to a file, so a runner that says a lot can't fill a pipe and
    // wait for a reader that is waiting for it.
    let err_path = dir.join("stderr.txt");
    let err_file = std::fs::File::create(&err_path)
        .map_err(|e| format!("error: can't write to {}: {e}", dir.display()))?;
    let mut child = Command::new(node)
        .arg(dir.join("run.mjs"))
        // Held open for as long as this command lives: the runner stops when it closes,
        // so nothing is left running if this command is killed.
        .stdin(Stdio::piped())
        .stdout(if tells {
            Stdio::from(std::io::stderr())
        } else {
            Stdio::null()
        })
        .stderr(Stdio::from(err_file))
        .spawn()
        .map_err(start_failed)?;
    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait().map_err(start_failed)? {
            Some(status) => break status,
            None if limit.is_some_and(|l| started.elapsed() >= l) => {
                timed_out = true;
                let _ = child.kill();
                break child.wait().map_err(start_failed)?;
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };
    Ok(Ran {
        stderr: std::fs::read_to_string(&err_path).unwrap_or_default(),
        status: status.to_string(),
        timed_out,
    })
}

/// Runs `tests` of the module `wasm`, in order, each on a fresh copy of the program.
fn run_built(
    node: &str,
    limit: Option<Duration>,
    wasm: &[u8],
    tests: &[TestInfo],
    granted: &[String],
    asks: &Asks,
    database: Option<&cairn_compiler::migrations::Database>,
) -> Result<Finished, String> {
    // A folder made new for this run and private to its owner, never one already there
    // (the security audit of Phase 4, 4-12); two runs that start together on two threads
    // of one process (the MCP server, the tests) each get their own.
    let dir = crate::fresh_folder(std::env::temp_dir(), "cairn-test")
        .map_err(|e| e.trim_end().to_string())?;
    let fail = |e: std::io::Error| format!("error: can't write to {}: {e}", dir.display());
    let runner = testing::runner(wasm, tests, granted, asks, database);
    let written = std::fs::write(dir.join("p.wasm"), wasm)
        .and_then(|()| std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")))
        .and_then(|()| std::fs::write(dir.join("run.mjs"), runner));
    // The runner prints nothing itself; what Node says when it dies is kept for the report.
    let ran = written
        .map_err(fail)
        .and_then(|()| run_node(node, &dir, limit, recordings::tells(tests, asks)));
    let results = std::fs::read_to_string(dir.join("results.txt")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    Ok(Finished {
        rows: testing::rows(&results),
        ran: ran?,
    })
}

pub fn test_command(args: &[String]) -> Outcome {
    let mut json = false;
    let mut limit = None;
    let mut doc_tests = true;
    let mut granted: Vec<String> = Vec::new();
    let mut asking = Asking::default();
    let mut paths = Vec::new();
    let mut i = 0;
    let args = &crate::equals_apart(args)[..];
    while i < args.len() {
        match args[i].as_str() {
            // What this run grants the tests that allow themselves a capability (decision
            // 0063). Every test has its four stand-ins and `Agent` whatever this says.
            "--grant" => {
                i += 1;
                match args.get(i).map(|list| crate::project::capabilities(list)) {
                    Some(Ok(list)) => granted.extend(list),
                    Some(Err(why)) => return Outcome::usage(format!("error: `--grant`: {why}")),
                    None => {
                        return Outcome::usage(
                            "error: `--grant` needs a capability, like `--grant Net`".into(),
                        )
                    }
                }
            }
            "--format" => {
                i += 1;
                match args.get(i).map(String::as_str) {
                    Some("json") => json = true,
                    Some("text") => json = false,
                    other => {
                        return Outcome::usage(format!(
                            "error: `--format` takes `text` or `json`, not `{}`",
                            other.unwrap_or("")
                        ))
                    }
                }
            }
            "--timeout" => {
                i += 1;
                match args.get(i).and_then(|s| s.parse::<f64>().ok()) {
                    Some(seconds) if seconds > 0.0 && seconds <= 86_400.0 => {
                        limit = Some(Duration::from_secs_f64(seconds))
                    }
                    _ => {
                        return Outcome::usage(format!(
                            "error: `--timeout` takes a number of seconds up to a day, like `--timeout 30`, not `{}`",
                            args.get(i).map_or("", String::as_str)
                        ))
                    }
                }
            }
            "--no-doc-tests" => doc_tests = false,
            // Real questions, and money: only ever because this was typed (decision 0115).
            flag if flag == "--record" || flag.starts_with("--record=") => {
                match recordings::record_flag(flag.strip_prefix("--record=")) {
                    Ok(record) => asking.record = Some(record),
                    Err(why) => return Outcome::usage(why),
                }
            }
            "--model" => {
                i += 1;
                match cairn_compiler::services::model_flag(args.get(i).map_or("", String::as_str)) {
                    Ok(model) => asking.models.push(model),
                    Err(why) => return Outcome::usage(format!("error: `--model`: {why}")),
                }
            }
            flag if flag.starts_with('-') => {
                return Outcome::usage(format!(
                    "error: unknown option `{flag}`. Usage: cairn test [--format text|json] [--timeout <seconds>] [--no-doc-tests] [--grant <capability>]... [--record[=all]] [--model \"<name>=<who>/<model> key <NAME>\"]... [file.crn or folder]..."
                ))
            }
            path => paths.push(path.to_string()),
        }
        i += 1;
    }
    test_paths(
        paths, json, limit, doc_tests, &granted, &asking, None, true, None,
    )
}

/// One file's text taken as given, in place of what is on disk, for a run that grants
/// nothing whatever `cairn.toml` says: how `cairn mcp`'s `fill` tries a candidate without
/// changing the file (decision 0074, J-6).
pub struct Instead<'a> {
    /// The file, as `std::fs::canonicalize` names it.
    pub file: &'a Path,
    pub text: &'a str,
}

/// Runs the tests of `paths` and reports them, as `cairn test` does. No file outside
/// `within` is read, if it names a folder, and no file of a project from outside the
/// project.
#[allow(clippy::too_many_arguments)]
pub fn test_paths(
    paths: Vec<String>,
    json: bool,
    limit: Option<Duration>,
    doc_tests: bool,
    granted: &[String],
    asking: &Asking,
    instead: Option<Instead>,
    project_grants: bool,
    within: Option<&Path>,
) -> Outcome {
    with_tests(
        paths,
        "cairn test",
        limit,
        doc_tests,
        granted,
        instead,
        project_grants,
        within,
        &mut |once, files| match once(asking) {
            Ok(results) => {
                let (stdout, success) = testing::report(&results, files, json);
                Outcome {
                    stdout,
                    success,
                    ..Outcome::default()
                }
            }
            Err(e) => Outcome::fail(e),
        },
    )
}

/// What every file's tests came to, asking as it is told.
pub(crate) type Once<'a> =
    dyn FnMut(&Asking) -> Result<Vec<(String, testing::FileResult)>, String> + 'a;

/// Finds the files of `paths` and their projects, and hands `work` what runs them, which it
/// may do more than once, and how many files there are.
#[allow(clippy::too_many_arguments)]
pub(crate) fn with_tests(
    mut paths: Vec<String>,
    command: &str,
    limit: Option<Duration>,
    doc_tests: bool,
    granted: &[String],
    instead: Option<Instead>,
    project_grants: bool,
    within: Option<&Path>,
    work: &mut dyn FnMut(&mut Once, usize) -> Outcome,
) -> Outcome {
    if paths.is_empty() {
        // Inside a project, the whole project, as `check` and `fmt` take it; elsewhere,
        // this folder.
        let root = crate::project::root_above(std::path::Path::new("."));
        let cwd = std::env::current_dir().and_then(std::fs::canonicalize);
        paths.push(match (root, cwd) {
            (Some(root), Ok(cwd)) => {
                let shown = crate::project::relative(&cwd, &root);
                if shown.is_empty() {
                    ".".into()
                } else {
                    shown
                }
            }
            _ => ".".into(),
        });
    }
    let files = match collect(&paths) {
        Ok(f) => f,
        Err(e) => return Outcome::fail(e),
    };
    let (files, not_run) = own_tests(&paths, files, command);
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    if let Some(problem) = node_problem(&node, crate::RUN_NEEDS) {
        return Outcome::fail(problem.replace("`cairn run`", &format!("`{command}`")));
    }
    // A project's files are tested together: it is built once, as one program. Which
    // project each file belongs to, if any, and the path that project knows it by.
    let mut projects: Vec<(PathBuf, Result<crate::project::Found, String>)> = Vec::new();
    let mut member_of: Vec<Option<(usize, String)>> = Vec::new();
    for f in &files {
        let Some((root, member)) = crate::project::root_of(Path::new(f)) else {
            member_of.push(None);
            continue;
        };
        let n = match projects.iter().position(|(r, _)| *r == root) {
            Some(n) => n,
            None => {
                let found = crate::project::load(&root).map_err(String::from);
                projects.push((root, found));
                projects.len() - 1
            }
        };
        let known = match &projects[n].1 {
            Ok(found) => found.layout.index(&member).is_some(),
            Err(_) => true,
        };
        member_of.push(known.then_some((n, member)));
    }
    // Files from disk, and the runner run with Node.
    let read = |path: &str| {
        if let Some(i) = &instead {
            if std::fs::canonicalize(path).is_ok_and(|real| real == i.file) {
                return Ok(i.text.to_string());
            }
        }
        let project = projects
            .iter()
            .find(|(_, p)| p.as_ref().is_ok_and(|p| p.layout.index(path).is_some()));
        match (project, within) {
            (Some((_, Ok(found))), _) => found.read(path),
            (_, Some(folder)) => crate::inside::read(folder, Path::new(path)),
            _ => std::fs::read_to_string(path),
        }
        .map_err(|e| format!("error: can't read {path}: {e}\n"))
    };
    let mut run = |wasm: &[u8],
                   tests: &[TestInfo],
                   granted: &[String],
                   asks: &Asks,
                   database: Option<&cairn_compiler::migrations::Database>| {
        run_built(&node, limit, wasm, tests, granted, asks, database)
    };
    let cwd = std::env::current_dir()
        .and_then(std::fs::canonicalize)
        .unwrap_or_default();
    let named: Vec<Result<testing::Project, String>> = projects
        .iter()
        .map(|(_, found)| match found {
            Ok(found) => Ok(testing::Project {
                name: &found.name,
                layout: &found.layout,
                // A project's `[test] grant` is the command's to apply. An agent's tools
                // (`fill`, the MCP `test`) grant nothing, whatever a `cairn.toml` it was
                // steered to says (the security audit of Phase 4, 4-9).
                test_grant: if instead.is_some() || !project_grants {
                    &[]
                } else {
                    &found.test_grant
                },
                root: crate::project::relative(&cwd, &found.root),
                models: &found.models,
                secrets: &found.run_secrets,
                run_grant: &found.run_grant,
            }),
            Err(why) => Err(why.clone()),
        })
        .collect();
    if let Some(why) = testing::unplaced(granted, &files, &named, &read) {
        return Outcome::usage(format!("error: `--grant`: {why}"));
    }
    let mut once = |asking: &Asking| {
        testing::test_all(
            &files, &member_of, &named, &read, limit, doc_tests, granted, asking, &mut run,
        )
    };
    let mut out = work(&mut once, files.len());
    out.stderr.insert_str(0, &not_run);
    out
}

/// The files whose tests run where `paths` were named, and what is said of the others. A
/// package's tests are its own (decision 0146): they run with what its own `cairn.toml` grants a
/// test, which whoever uses it never agreed to, so they run only where its folder is named.
fn own_tests(paths: &[String], files: Vec<String>, command: &str) -> (Vec<String>, String) {
    let real = |p: &str| std::fs::canonicalize(p).ok();
    let named: Vec<PathBuf> = paths.iter().filter_map(|p| real(p)).collect();
    let mut roots: Vec<PathBuf> = Vec::new();
    let above = |p: &PathBuf| crate::project::root_above(p);
    let of_files = files
        .iter()
        .filter_map(|f| real(f))
        .filter_map(|f| above(&f));
    for root in named.iter().filter_map(above).chain(of_files) {
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    let mut packages: Vec<PathBuf> = Vec::new();
    for root in &roots {
        let (theirs, known) = crate::project::package_folders(root);
        packages.extend(theirs);
        // Any other project may be a package of one that can't be read.
        if !known {
            packages.extend(roots.iter().filter(|r| *r != root).cloned());
        }
    }
    packages.sort();
    packages.dedup();
    let mut left: Vec<&PathBuf> = Vec::new();
    let runs = |f: &String| {
        let Some(at) = real(f) else { return true };
        let asked = |p: &PathBuf| {
            let mut named = named.iter();
            named.any(|n| n.starts_with(p) && at.starts_with(n))
        };
        let of = packages.iter().find(|p| at.starts_with(p) && !asked(p));
        if let Some(p) = of.filter(|p| !left.contains(p)) {
            left.push(p);
        }
        of.is_none()
    };
    let files = files.into_iter().filter(runs).collect();
    let cwd = std::env::current_dir().and_then(std::fs::canonicalize);
    let shown = |p: &Path| match &cwd {
        Ok(cwd) => crate::project::relative(cwd, p),
        Err(_) => p.to_string_lossy().into_owned(),
    };
    let left: Vec<String> = left.into_iter().map(|p| shown(p)).collect();
    (files, testing::left_alone(&left, command))
}
