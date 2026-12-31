//! `cairn publish` (decision 0148): the package is checked as others will see it, tested,
//! compared with its last version and packed, and then npm publishes it. What has to be so and
//! what is said is `cairn_compiler::publishing`'s; Node asks the registry and packs, as for
//! `cairn add`.

use crate::packages_cmd::{node, sources_of};
use crate::{inside, project, test_cmd, CheckOptions, Outcome};
use cairn_compiler::broken::shown;
use cairn_compiler::fetching::{published, Folder};
use cairn_compiler::json::{parse, Value};
use cairn_compiler::publishing::{self, Asked, Ready, Tests};
use std::path::Path;
use std::process::Command;

pub fn publish_command(args: &[String]) -> Outcome {
    let asked = match publishing::asked(args) {
        Ok(asked) => asked,
        Err(why) => return Outcome::usage(why),
    };
    let Some(root) = project::root_above(Path::new(".")) else {
        return Outcome::fail(publishing::NO_PROJECT.into());
    };
    let root = std::fs::canonicalize(&root).unwrap_or(root);
    match run(&asked, &root) {
        Ok(said) => Outcome::ok(said),
        Err(Stop::Said(why)) => Outcome::fail(format!("error: {}\n", shown(why.trim_end()))),
        Err(Stop::Told(out)) => *out,
    }
}

type Left = Vec<(String, String)>;

/// Why it stopped: in words, or as `cairn check` says it.
enum Stop {
    Said(String),
    Told(Box<Outcome>),
}

impl From<String> for Stop {
    fn from(why: String) -> Stop {
        Stop::Said(why)
    }
}

fn run(asked: &Asked, root: &Path) -> Result<String, Stop> {
    let cwd = std::env::current_dir().and_then(std::fs::canonicalize);
    let toml = root.join("cairn.toml");
    let named = project::relative(&cwd.unwrap_or_else(|_| root.to_path_buf()), &toml);
    let text =
        inside::read(root, &toml).map_err(|e| Stop::Said(format!("can't read {named}: {e}")))?;
    let ready = publishing::ready(&text, &named)?;
    let now = Folder {
        manifest: text,
        sources: sources_of(root).map_err(|e| Stop::Said(format!("can't read its files: {e}")))?,
        ..Folder::default()
    };
    checked(root)?;
    let tests = tested(root)?;
    let there = asked_of(root, "published", &Value::from(ready.name.as_str()))?;
    let there = published(&there);
    let old = match publishing::before(&ready, &there)? {
        Some(version) => {
            let one = there.iter().find(|p| p.version == version);
            let one = one.expect("it was found among these");
            let got = asked_of(root, "older", &publishing::to_get(&ready.name, one))?;
            Some((version, publishing::folder(&got)))
        }
        None => None,
    };
    let old = old.as_ref().map(|(v, f)| (*v, f));
    let mut said = shown(&publishing::compared(&ready, &now, old, &there)?);
    let (packed, left) = packed(root, &ready, &now)?;
    said.push_str(&shown(&publishing::packed_as(
        &ready, &now, &packed, tests, &left,
    )));
    let registry = asked_of(root, "address", &Value::Null)?;
    let registry = registry.as_str().unwrap_or("").to_string();
    if asked.dry {
        said.push_str(publishing::DRY);
        return Ok(said);
    }
    eprint!("{said}{}", publishing::question(&ready, &registry));
    if !asked.yes && !crate::eval_cmd::agreed() {
        return Err(Stop::Said(publishing::NOT.into()));
    }
    let folder = packed.get("folder").as_str().unwrap_or("").to_string();
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    let done = Command::new(npm)
        .args(publishing::npm(
            &ready, &folder, &registry, &there, &asked.npm,
        ))
        .current_dir(crate::plain_path(root.to_path_buf()))
        .status();
    match done {
        Ok(status) if status.success() => Ok(publishing::done(&ready, &registry)),
        Ok(_) => Err(Stop::Said(publishing::refused(&registry))),
        Err(e) => Err(Stop::Said(publishing::no_npm(&e.to_string()))),
    }
}

/// `cairn check` of the package as whoever uses it has it.
fn checked(root: &Path) -> Result<(), Stop> {
    let found = project::load_as_used(root);
    let found = found.map_err(|b| Stop::Told(Box::new(Outcome::fail(b.text()))))?;
    let of = |ours: bool| {
        let all = found.layout.members.iter();
        let all = all.filter(|m| (m.package == 1) == ours);
        all.map(|m| m.path.clone()).collect::<Vec<_>>()
    };
    let (files, also) = (of(true), of(false));
    if files.iter().all(|f| f.ends_with("src/main.crn")) {
        return Err(Stop::Said(publishing::NOTHING.into()));
    }
    let o = CheckOptions {
        files,
        also,
        layout: Some(found.layout),
        ..CheckOptions::default()
    };
    let out = crate::check_once(&o);
    match out.success {
        true => Ok(()),
        false => Err(Stop::Told(Box::new(out))),
    }
}

/// What its own tests say, where none of them fails.
fn tested(root: &Path) -> Result<Tests, Stop> {
    let at = root.to_string_lossy().into_owned();
    let out = test_cmd::test_command(&["--format".into(), "json".into(), at.clone()]);
    let said = parse(out.stdout.trim()).unwrap_or(Value::Null);
    publishing::tested(out.success, &said, &out.stderr, &at)?;
    Ok(Tests::of(&said))
}

/// What others get, in a folder beside what `cairn add` fetches, and which functions
/// JavaScript isn't given, each with why.
fn packed(root: &Path, ready: &Ready, now: &Folder) -> Result<(Value, Left), Stop> {
    let no = |e: std::io::Error| Stop::Said(format!("can't write to .cairn: {e}"));
    let top = std::fs::read_dir(root).map_err(no)?;
    let top: Vec<String> = top
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    // What it is for TypeScript is made as `cairn build` makes it, somewhere of its own, from
    // what is on the list and nothing else.
    let to = crate::fresh_folder(std::env::temp_dir(), "cairn-publish")
        .map_err(|why| Stop::Said(why.trim_start_matches("error: ").to_string()))?;
    let made = to.join(cairn_compiler::manifest::file_name(&ready.name));
    let what = [
        "-o".into(),
        made.with_extension("wasm").to_string_lossy().into_owned(),
        root.to_string_lossy().into_owned(),
    ];
    let out = crate::build_of(&what, true);
    let kept = match out.success {
        true => {
            let wasm = std::fs::read(made.with_extension("wasm")).map_err(no)?;
            let built = cairn_compiler::codegen::for_import_any(&wasm);
            asked_of(
                root,
                "packed",
                &publishing::to_pack(ready, &top, now, built.then_some(&made)),
            )
            .map(|packed| (packed, cairn_compiler::codegen::left_out(&wasm)))
        }
        false => Err(Stop::Told(Box::new(out))),
    };
    let _ = std::fs::remove_dir_all(&to);
    kept
}

fn asked_of(root: &Path, function: &str, given: &Value) -> Result<Value, Stop> {
    let said = node(root, function, &given.to_json())?;
    let said = parse(&said).map_err(|_| "Node said something else than was asked".to_string())?;
    Ok(said)
}
