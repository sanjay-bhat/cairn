//! `cairn add`, `update`, `remove` and `fetch` (decision 0147). `cairn_compiler::fetching`
//! says what has to be asked and what to write; Node asks npm's registry, as this command makes
//! no request of its own; and this reads and writes the project.

use crate::{inside, node_problem, plain_path, project, Outcome};
use cairn_compiler::broken::shown;
use cairn_compiler::fetching::{
    asked, got_in_vain, step, to_ask, told, Asked, Does, Done, Folder, Step, World,
};
use cairn_compiler::json::{parse, Value};
use cairn_compiler::lock::{self, Lock, Version};
use cairn_compiler::manifest;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const REGISTRY: &str = include_str!("../../../npm/cairn-lang/registry.mjs");

pub fn packages_command(does: Does, args: &[String]) -> Outcome {
    let asked = match asked(does, args) {
        Ok(asked) => asked,
        Err(why) => return Outcome::usage(why),
    };
    let Some(root) = project::root_above(Path::new(".")) else {
        return Outcome::fail(cairn_compiler::fetching::no_project(does));
    };
    match run(&asked, &root) {
        Ok(said) => Outcome::ok(shown(&said)),
        Err(why) => Outcome::fail(format!("error: {}\n", shown(why.trim_end()))),
    }
}

fn run(asked: &Asked, root: &Path) -> Result<String, String> {
    let mut w = World {
        now: crate::seconds_now(),
        lock: project::lock_text(root).map_err(String::from)?,
        ..World::default()
    };
    folders(&mut w, root)?;
    let lock = w.lock.as_deref().and_then(|l| Lock::read(l).ok());
    for (name, version, _) in lock.iter().flat_map(cairn_compiler::fetching::here) {
        read(&mut w, root, &name, version)?;
    }
    let mut got = Vec::new();
    let done = steps(asked, root, &mut w, &mut got);
    if done.is_err() && !got.is_empty() {
        // What it says is why it ended, and not that this didn't work as well.
        let folders = got_in_vain(&w, &got);
        let folders = folders.iter().map(|f| f.as_str().into()).collect();
        let _ = node(root, "untake", &Value::Arr(folders).to_json());
    }
    done
}

/// Asks and gets until it is done. `got` has each package that it asked for the files of.
fn steps(
    asked: &Asked,
    root: &Path,
    w: &mut World,
    got: &mut Vec<(String, Version)>,
) -> Result<String, String> {
    loop {
        match step(asked, w)? {
            Step::Done(done) => return write(asked, root, w, done),
            Step::Ask { packages, get } => {
                got.extend(get.iter().map(|g| (g.name.clone(), g.version)));
                let said = node(root, "answer", &to_ask(&packages, &get).to_json())?;
                let said = parse(&said)
                    .map_err(|_| "Node said something else than what the registry has")?;
                told(w, &said);
                for g in get {
                    read(w, root, &g.name, g.version)?;
                    w.got.insert((g.name, g.version));
                }
            }
        }
    }
}

/// The program's `cairn.toml`, and that of every package which is a folder, whoever names it.
fn folders(w: &mut World, root: &Path) -> Result<(), String> {
    let cwd = std::env::current_dir().and_then(std::fs::canonicalize);
    let cwd = cwd.unwrap_or_else(|_| root.to_path_buf());
    let mut next = vec![root.to_path_buf()];
    let mut seen: Vec<PathBuf> = Vec::new();
    while let Some(at) = next.pop() {
        if seen.contains(&at) {
            continue;
        }
        let toml = at.join("cairn.toml");
        let shown = project::relative(&cwd, &toml);
        let text = inside::read(&at, &toml).map_err(|e| format!("can't read {shown}: {e}"))?;
        let m = manifest::read(&text, &shown).map_err(String::from)?;
        // One that isn't there is said by whatever builds the program.
        let theirs = cairn_compiler::fetching::folders_in(&m);
        next.extend(theirs.filter_map(|p| {
            let at = std::fs::canonicalize(at.join(p)).ok()?;
            at.join("cairn.toml").is_file().then_some(at)
        }));
        match seen.is_empty() {
            true => (w.manifest, w.shown) = (text, shown),
            false => w.folders.push((shown, text)),
        }
        seen.push(at);
    }
    Ok(())
}

/// What the folder of a fetched package has now, if it is there.
fn read(w: &mut World, root: &Path, name: &str, version: Version) -> Result<(), String> {
    let Some(at) = project::fetched(root, name, version) else {
        return Ok(());
    };
    let says = |e: std::io::Error| format!("can't read {}: {e}", lock::folder(name, version));
    let files = project::files_in(&at).map_err(says)?;
    let text = |path: &str| {
        let bytes = inside::read_bytes(&at, &at.join(path)).unwrap_or_default();
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let sources = files.iter().map(|(path, _)| path);
    let sources = sources.filter(|p| p.starts_with("src/") && p.ends_with(".crn"));
    let folder = Folder {
        manifest: text("cairn.toml"),
        sources: sources.map(|p| (p.clone(), text(p))).collect(),
        files,
    };
    w.packages.insert((name.to_string(), version), folder);
    Ok(())
}

/// Writes what changed. The lock first: it names what is in the folder already, and a program
/// whose `cairn.toml` is older than its lock says which command makes them one.
fn write(asked: &Asked, root: &Path, w: &World, done: Done) -> Result<String, String> {
    let command = format!("cairn {}", asked.does.name());
    for (name, text) in [(lock::FILE, &done.lock), ("cairn.toml", &done.manifest)] {
        let Some(text) = text else { continue };
        let path = root.join(name);
        inside::write(&path, &command, text).map_err(|why| {
            let whole = path.display().to_string();
            let why = why.replacen(&whole, name, 1);
            why.trim_start_matches("error: ").to_string()
        })?;
    }
    if w.lock.is_some() || !w.got.is_empty() {
        let keep: Vec<_> = done.keep.iter().map(|k| k.as_str().into()).collect();
        node(root, "tidy", &Value::Arr(keep).to_json())?;
    }
    Ok(done.said)
}

/// Ends the Node that waits for a registry when whoever started it has gone: nobody would read
/// its answer. Windows keeps the number of a parent that is gone.
const WATCH: &str = r#"const parent = process.ppid;
setInterval(() => {
  if (process.ppid !== parent) process.exit(1);
  try {
    process.kill(parent, 0);
  } catch (e) {
    if (e.code === "ESRCH") process.exit(1);
  }
}, 200).unref();"#;

/// Has Node call `function` of `registry.mjs` with the program's folder and `given`, and
/// gives back what it answered.
pub fn node(root: &Path, function: &str, given: &str) -> Result<String, String> {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let needs = "This command needs Node.js 22 or later (https://nodejs.org), which asks npm's registry for it.";
    if let Some(problem) = node_problem(&node, needs) {
        return Err(problem.trim_start_matches("error: ").to_string());
    }
    let root = plain_path(root.to_path_buf());
    let root = cairn_compiler::diag::json_str(&root.to_string_lossy());
    let script = format!(
        "{REGISTRY}\n{WATCH}\ntry {{\n  process.stdout.write(JSON.stringify((await {function}({root}, {given})) ?? null));\n}} catch (e) {{\n  process.stderr.write(String(e.message));\n  process.exitCode = 1;\n}}\n"
    );
    let done = Command::new(&node)
        .args(["--input-type=module", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            if let Some(mut to) = child.stdin.take() {
                let _ = std::io::Write::write_all(&mut to, script.as_bytes());
            }
            child.wait_with_output()
        })
        .map_err(|e| format!("couldn't start {node}: {e}"))?;
    match done.status.success() {
        true => Ok(String::from_utf8_lossy(&done.stdout).into_owned()),
        false => Err(String::from_utf8_lossy(&done.stderr).into_owned()),
    }
}

/// The text of every file under a package's `src`, by its path from the folder.
pub fn sources_of(root: &Path) -> std::io::Result<Vec<(String, String)>> {
    let files = project::sources_in(root);
    let each = files.into_iter().map(|at| {
        let text = inside::read(root, &at)?;
        Ok((project::relative(root, &at), text))
    });
    each.collect()
}
