//! `cairn fmt`: formats files in place, or with `--check` says which would change.

use super::{count, Outcome};
use cairn_compiler::diag::SourceFile;
use cairn_compiler::syntax::format::format;
use std::path::{Path, PathBuf};

/// Every `.crn` file named, or under a folder named, in a stable order; and what
/// couldn't be read or isn't Cairn, as messages.
fn collect(paths: &[String], in_project: bool) -> (Vec<String>, Vec<String>) {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>, errors: &mut Vec<String>, in_project: bool) {
        let mut entries: Vec<PathBuf> = match std::fs::read_dir(dir) {
            Ok(es) => es.filter_map(|e| e.ok().map(|e| e.path())).collect(),
            Err(e) => {
                errors.push(format!("error: can't read {}: {e}", dir.display()));
                return;
            }
        };
        entries.sort();
        for p in entries {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
            if name
                .as_deref()
                .is_some_and(|n| n.starts_with('.') || n == "target")
            {
                continue;
            }
            // A link found on the way isn't followed: it could lead out of the folder
            // (or round in a circle), and formatting rewrites what it finds.
            let Ok(meta) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                // A folder with a manifest of its own is another project, formatted when
                // that one is.
                if in_project && p.join("cairn.toml").is_file() {
                    continue;
                }
                walk(&p, out, errors, in_project);
            } else if p.extension().is_some_and(|e| e == "crn") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    let mut errors = Vec::new();
    for p in paths {
        let path = Path::new(p);
        if path.is_dir() {
            let mut found = Vec::new();
            walk(path, &mut found, &mut errors, in_project);
            files.extend(found.iter().map(|f| f.to_string_lossy().into_owned()));
        } else if path.extension().is_some_and(|e| e == "crn") {
            files.push(p.clone());
        } else if path.exists() {
            // Named outright, but not Cairn: rewriting it could only do harm.
            errors.push(format!(
                "error: {p} isn't a Cairn file (.crn), so it was left alone"
            ));
        } else {
            errors.push(format!("error: can't read {p}: no such file or folder"));
        }
    }
    (files, errors)
}

/// The first line that differs, for `--check`: a line of the file as it is now.
fn first_change(before: &str, after: &str) -> usize {
    let same = before
        .lines()
        .zip(after.lines())
        .take_while(|(a, b)| a == b)
        .count();
    (same + 1).min(before.lines().count().max(1))
}

pub fn fmt_command(args: &[String]) -> Outcome {
    let mut check = false;
    let mut paths = Vec::new();
    let mut options = true;
    for a in args {
        match a.as_str() {
            // After `--`, everything is a path, whatever it starts with.
            "--" if options => options = false,
            "--check" if options => check = true,
            flag if options && flag.starts_with('-') => {
                return Outcome::usage(format!(
                    "error: unknown option `{flag}`. Usage: cairn fmt [--check] <file.crn or folder>..."
                ))
            }
            path => paths.push(path.to_string()),
        }
    }
    // With no path, inside a project: the project's files, under `src/` and `tests/`.
    let in_project = paths.is_empty();
    if paths.is_empty() {
        if let Some(root) = crate::project::root_above(Path::new(".")) {
            let cwd = std::env::current_dir()
                .and_then(std::fs::canonicalize)
                .unwrap_or_default();
            for top in ["src", "tests"] {
                let dir = root.join(top);
                if dir.is_dir() {
                    let shown = crate::project::relative(&cwd, &dir);
                    paths.push(if shown.is_empty() { ".".into() } else { shown });
                }
            }
        }
    }
    if paths.is_empty() {
        return Outcome::usage(
            "error: `cairn fmt` rewrites files, so say which. Usage: cairn fmt [--check] <file.crn or folder>... (`cairn fmt .` for this folder; with no path in a project, the project's files)".into(),
        );
    }
    let (files, unreadable) = collect(&paths, in_project);
    let mut out = String::new();
    let mut errors = String::new();
    let (mut changed, mut broken) = (0, unreadable.len());
    for e in &unreadable {
        errors.push_str(e);
        errors.push('\n');
    }
    for path in &files {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                errors.push_str(&format!("error: can't read {path}: {e}\n"));
                broken += 1;
                continue;
            }
        };
        let formatted = match format(&text) {
            Ok(f) => f,
            Err(diags) => {
                // A file that can't be split into tokens is left exactly as it is.
                let source = SourceFile::new(path.clone(), text.clone());
                for d in diags.iter().filter(|d| d.is_error()) {
                    errors.push_str(&d.render(&source));
                    errors.push('\n');
                }
                errors.push_str(&format!(
                    "{path} wasn't formatted: fix the errors above first.\n"
                ));
                broken += 1;
                continue;
            }
        };
        if formatted == text {
            continue;
        }
        if check {
            changed += 1;
            out.push_str(&format!(
                "{path}:{}: would be reformatted\n",
                first_change(&text, &formatted)
            ));
        } else if let Err(e) = std::fs::write(path, &formatted) {
            errors.push_str(&format!("error: can't write {path}: {e}\n"));
            broken += 1;
        } else {
            changed += 1;
            out.push_str(&format!("formatted {path}\n"));
        }
    }
    // Only the files that were looked at count as checked; the rest are named apart.
    let total = count(files.len() + unreadable.len() - broken, "file");
    let mut summary = match (check, changed) {
        (_, 0) => format!("{total} checked: already formatted."),
        (true, n) => format!("{total} checked: {n} would change. Run `cairn fmt` to format."),
        (false, n) => format!("{total} checked: {n} formatted."),
    };
    if broken > 0 {
        summary.push_str(&format!(
            " {} left alone (see the errors).",
            count(broken, "file")
        ));
    }
    out.push_str(&summary);
    out.push('\n');
    Outcome {
        stdout: out,
        stderr: errors,
        success: broken == 0 && !(check && changed > 0),
        ..Outcome::default()
    }
}
