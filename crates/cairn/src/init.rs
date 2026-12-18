//! `cairn init --agent` (decisions 0057, 0067 and 0088): a project's notes for coding
//! agents, written from the project itself into `AGENTS.md`, between two marker lines the
//! command owns. Everything outside the markers is the team's and is never touched; running
//! it again replaces only the block, and `--check` says when the block is out of date.
//!
//! The block is made from what the project is today: its commands and what they are
//! granted, its layout, each capability with what declares it, what is unfinished, what its
//! namespaces offer (within a size), and the project's own notes in `agents/*.md`. Nothing
//! is read from a dependency: text a package ships would become instructions to the agent,
//! and that waits for Phase 8's packages. Nothing in it changes from run to run unless the
//! project does, so the file can be held to it in CI.

use crate::project::Found;
use crate::why::Loaded;
use crate::Outcome;
use cairn_compiler::manifest::Source;
use cairn_compiler::project::Role;
use std::path::{Path, PathBuf};

/// The lines the block sits between. Only the first's start is matched, so its wording can
/// change without orphaning a block written by an earlier compiler.
const BEGIN: &str = "<!-- cairn:begin";
const BEGIN_LINE: &str = "<!-- cairn:begin: written by `cairn init --agent`; edit outside this block, and run it again when the code changes -->";
const END_LINE: &str = "<!-- cairn:end -->";

/// The most lines of interface the block carries: past it, an agent asks for the part it
/// needs (decision 0054: context is a budget).
const INTERFACE_LINES: usize = 120;
/// The most of each list the block shows.
const LISTED: usize = 12;
/// The project's own notes: how many files, and how large each.
const NOTES: usize = 20;
const NOTE_BYTES: usize = 32 * 1024;

/// `cairn init --agent [--check | --print] [folder]`.
pub fn init_command(args: &[String]) -> Outcome {
    let usage = "Usage: cairn init --agent [--check | --print] [folder]";
    let (mut agent, mut check, mut print) = (false, false, false);
    let mut folder = None;
    for a in args {
        match a.as_str() {
            "--agent" => agent = true,
            "--check" => check = true,
            "--print" => print = true,
            flag if flag.starts_with('-') => {
                return Outcome::fail(format!("error: unknown option `{flag}`. {usage}"))
            }
            path if folder.is_none() => folder = Some(path.to_string()),
            _ => return Outcome::fail(format!("error: one folder at a time. {usage}")),
        }
    }
    if !agent {
        return Outcome::fail(format!(
            "error: `cairn init` writes a project's notes for coding agents: `cairn init --agent`. To make a project, see `cairn new`.\n{usage}"
        ));
    }
    if check && print {
        return Outcome::fail(format!("error: `--check` or `--print`, not both. {usage}"));
    }
    let at = PathBuf::from(folder.as_deref().unwrap_or("."));
    let Some(root) = crate::project::root_above(&at) else {
        return Outcome::fail(format!(
            "error: there is no `cairn.toml` in or above {}: `cairn init --agent` describes a project",
            at.display()
        ));
    };
    let found = match crate::project::load(&root) {
        Ok(f) => f,
        Err(why) => return Outcome::fail(format!("error: {why}")),
    };
    let block = match block(&found) {
        Ok(b) => b,
        Err(why) => return Outcome::fail(format!("error: {why}")),
    };
    if print {
        return Outcome::ok(block);
    }
    let file = found.root.join("AGENTS.md");
    let shown = file.display().to_string();
    let had = std::fs::read_to_string(&file).ok();
    let wanted = match placed(had.as_deref(), &block) {
        Ok(w) => w,
        Err(why) => return Outcome::fail(format!("error: {shown}: {why}")),
    };
    let current = had.as_deref() == Some(wanted.as_str());
    if check {
        return if current {
            Outcome::ok(format!("{shown} is up to date.\n"))
        } else {
            Outcome::fail(format!(
                "error: {shown} is out of date with the project: run `cairn init --agent`"
            ))
        };
    }
    if current {
        return Outcome::ok(format!("{shown} is already up to date.\n"));
    }
    match std::fs::write(&file, &wanted) {
        Ok(()) => Outcome::ok(format!(
            "{} {shown}: Cairn's block is between the `cairn:begin` and `cairn:end` lines, and the rest is yours.\n",
            if had.is_some() { "Updated" } else { "Wrote" }
        )),
        Err(e) => Outcome::fail(format!("error: can't write {shown}: {e}")),
    }
}

/// `AGENTS.md` with the block in it: in place of the one it has, at its end if it has none,
/// or alone under a heading if there is no file. A file with one marker and not the other
/// is refused: writing into it could take the team's own lines for the block's.
fn placed(had: Option<&str>, block: &str) -> Result<String, String> {
    let Some(had) = had else {
        return Ok(format!("# Notes for coding agents\n\n{block}"));
    };
    let lines: Vec<&str> = had.lines().collect();
    let begins: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].trim_start().starts_with(BEGIN))
        .collect();
    let ends: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].trim() == END_LINE)
        .collect();
    match (begins.as_slice(), ends.as_slice()) {
        ([], []) => {
            let gap = if had.is_empty() || had.ends_with("\n\n") {
                ""
            } else if had.ends_with('\n') {
                "\n"
            } else {
                "\n\n"
            };
            Ok(format!("{had}{gap}{block}"))
        }
        ([b], [e]) if b < e => {
            let mut out = String::new();
            for l in &lines[..*b] {
                out.push_str(l);
                out.push('\n');
            }
            out.push_str(block);
            for l in &lines[e + 1..] {
                out.push_str(l);
                out.push('\n');
            }
            Ok(out)
        }
        _ => Err(format!(
            "its `cairn:begin` and `cairn:end` lines don't make one block ({} and {} of them): put one of each around what Cairn may rewrite, or remove them all",
            begins.len(),
            ends.len()
        )),
    }
}

/// `path` as it is written from the project's own folder, with `/` between its parts.
fn from_root(root: &Path, path: &str) -> String {
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path));
    let base = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let rel = real.strip_prefix(&base).unwrap_or(&real);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Up to `LISTED` of `items`, and how many more there are.
fn listed(items: &[String]) -> String {
    let mut out = items
        .iter()
        .take(LISTED)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if items.len() > LISTED {
        out.push_str(&format!(", and {} more", items.len() - LISTED));
    }
    out
}

/// What a command is granted, as the block says it.
fn granted(grant: &[String]) -> String {
    if grant.is_empty() {
        "nothing granted".into()
    } else {
        format!(
            "granted {}",
            grant
                .iter()
                .map(|g| format!("`{g}`"))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

/// The block, from its first marker line to its last.
fn block(found: &Found) -> Result<String, String> {
    let loaded = Loaded::of(found)?;
    let root = &found.root;
    let members = &found.layout.members;
    let rel = |p: &str| from_root(root, p);
    let mut out = String::new();
    let mut say = |s: &str| {
        out.push_str(s);
        out.push('\n');
    };
    say(BEGIN_LINE);
    say(&format!("## Cairn project: `{}`", found.name));
    say("");
    say("This project is written in [Cairn](https://cairnlang.ing): C#-style syntax and Rust-style types. There is no `null` (an absent value is `T?`), there are no exceptions (a failure is a `Result<T, E>`, passed up with `?`), and every function that does I/O says so with `uses`. Names follow C#: `PascalCase` for types and functions, `camelCase` for locals.");
    say("");
    say("### Commands");
    say("");
    say("- `cairn check`: every error has a code and most carry a fix; `cairn fix` applies the certain ones.");
    say(&format!(
        "- `cairn test`: runs the `test` blocks ({}).",
        granted(&found.test_grant)
    ));
    let entry = members.iter().find(|m| m.role == Role::Entry);
    if let Some(e) = entry {
        say(&format!(
            "- `cairn run`: runs `{}` ({}).",
            rel(&e.path),
            granted(&found.run_grant)
        ));
    }
    say("- `cairn fmt`: the one format; there are no options.");
    say("- `cairn why Net`: the chains of calls behind a capability, and `cairn why todo` those behind unfinished code.");
    say("");
    say("### Tools");
    say("");
    say("`cairn mcp`, started in this folder, is a tool server for coding agents. Ask it before reading files: `interface` for what a namespace offers, `context` for what changing one declaration needs, `check` for errors with exact fixes, `fill` to try candidates for a `todo()`, `manager` when an error won't go away, and `explain` for an error code.");
    say("");
    say("### Layout");
    say("");
    say(&format!(
        "- The root namespace is `{0}`, and a folder under `src/` is a namespace: `src/orders/` is `{0}.Orders`.",
        found.layout.root
    ));
    let sources = members.iter().filter(|m| m.role != Role::Test).count();
    let tests = members.len() - sources;
    let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    say(&format!(
        "- {} and {} under `tests/`. {}",
        plural(sources, "source file"),
        plural(tests, "test file"),
        match entry {
            Some(e) => format!("The program starts at `{}`.", rel(&e.path)),
            None => "It is a library: no file's statements run.".into(),
        }
    ));
    say("");
    say("### What the code may do");
    say("");
    say("Only what a `uses` clause declares, and a run is granted only what `cairn.toml` lists. Don't add a capability or a grant to make an error go away: say what needs it, and let a person decide.");
    say("");
    let mut by_capability: Vec<(String, Vec<String>)> = Vec::new();
    for (need, _) in cairn_compiler::reach::capabilities(&loaded.db, &loaded.files, None) {
        let who = format!(
            "`{}` ({}:{})",
            need.holder.name,
            rel(&need.holder.path),
            need.holder.line
        );
        match by_capability
            .iter_mut()
            .find(|(c, _)| *c == need.capability)
        {
            Some((_, list)) => list.push(who),
            None => by_capability.push((need.capability.clone(), vec![who])),
        }
    }
    by_capability.sort();
    if by_capability.is_empty() {
        say("- Nothing yet: no function declares a capability.");
    }
    for (capability, who) in &by_capability {
        say(&format!("- `{capability}`: {}", listed(who)));
    }
    if !found.modules.is_empty() {
        let modules: Vec<String> = found
            .modules
            .iter()
            .map(|(name, from)| match from {
                Source::File(f) => format!("`{name}` (`{f}`)"),
                Source::Npm(p) => format!("`{name}` (npm `{}` {})", p.npm, p.version),
            })
            .collect();
        say(&format!(
            "- JavaScript modules, each of which can do whatever the host can: {}",
            listed(&modules)
        ));
    }
    let holes: Vec<String> = cairn_compiler::reach::rests(&loaded.db, &loaded.files, &loaded.tests)
        .into_iter()
        .filter(|r| r.kind == "todo")
        .map(|r| format!("`{}` ({}:{})", r.holder.name, rel(&r.holder.path), r.line))
        .collect();
    if !holes.is_empty() {
        say("");
        say("### Unfinished");
        say("");
        say(&format!(
            "A `todo()` checks and doesn't run. These hold one: {}. `cairn why todo` shows what rests on each.",
            listed(&holes)
        ));
    }
    let interface =
        crate::project::interface_text(found, &[], false, &|p| std::fs::read_to_string(p).ok())?;
    // A marker written in a doc comment must not end the block early.
    let interface = interface.replace("<!-- cairn:", "<!-- cairn :");
    let lines = interface.lines().count();
    say("");
    say("### What it offers");
    say("");
    if interface.trim().is_empty() {
        say("Nothing yet: no file under `src/` declares anything another file can use.");
    } else if lines > INTERFACE_LINES {
        say(&format!(
            "Its namespaces' interface is {lines} lines, too long to keep here: ask the `interface` tool for the folder you need, or run `cairn check --emit interface`."
        ));
    } else {
        let fence = if interface.contains("```") {
            "`````"
        } else {
            "```"
        };
        say(&format!("{fence}cairn"));
        say(interface.trim_end());
        say(fence);
    }
    let notes = notes(root)?;
    if !notes.is_empty() {
        say("");
        say("### From this project");
        for (name, text) in notes {
            say("");
            say(&format!("#### `agents/{name}`"));
            say("");
            say(text.trim_end());
        }
    }
    say(END_LINE);
    Ok(out)
}

/// The project's own notes: each `.md` file directly in its `agents/` folder, by name. A
/// link out of the project is refused, since its text would be copied into a file agents
/// read and people commit; so is a note that holds one of the block's own marker lines.
fn notes(root: &Path) -> Result<Vec<(String, String)>, String> {
    let dir = root.join("agents");
    let Ok(read) = std::fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let base =
        std::fs::canonicalize(root).map_err(|e| format!("can't read {}: {e}", root.display()))?;
    let mut names: Vec<String> = read
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".md") && !n.starts_with('.'))
        .collect();
    names.sort();
    if names.len() > NOTES {
        return Err(format!(
            "`agents/` has {} notes, and the most `cairn init --agent` composes is {NOTES}",
            names.len()
        ));
    }
    let mut out = Vec::new();
    for name in names {
        let path = dir.join(&name);
        let shown = format!("agents/{name}");
        let real = std::fs::canonicalize(&path).map_err(|e| format!("can't read {shown}: {e}"))?;
        if !real.starts_with(&base) || !real.is_file() {
            return Err(format!(
                "`{shown}` is a link to something outside the project, or isn't a file: a note is a file of the project's own"
            ));
        }
        let text =
            std::fs::read_to_string(&real).map_err(|e| format!("can't read {shown}: {e}"))?;
        if text.len() > NOTE_BYTES {
            return Err(format!(
                "`{shown}` is {} bytes, and a note is at most {NOTE_BYTES}",
                text.len()
            ));
        }
        if text.contains(BEGIN) || text.contains(END_LINE) {
            return Err(format!(
                "`{shown}` holds a `cairn:begin` or `cairn:end` line, which would cut the block short"
            ));
        }
        out.push((name, text));
    }
    Ok(out)
}
