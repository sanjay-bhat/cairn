//! `cairn fmt`: formats files in place, or with `--check` says which would change.

use super::{count, Outcome};
use cairn_compiler::diag::SourceFile;
use cairn_compiler::syntax::format::format;
use std::path::{Path, PathBuf};

/// Every `.crn` file named, or under a folder named, in a stable order.
fn collect(paths: &[String]) -> Result<Vec<String>, String> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        entries.sort();
        for p in entries {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
            if name
                .as_deref()
                .is_some_and(|n| n.starts_with('.') || n == "target")
            {
                continue;
            }
            if p.is_dir() {
                walk(&p, out)?;
            } else if p.extension().is_some_and(|e| e == "crn") {
                out.push(p);
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    for p in paths {
        let path = Path::new(p);
        if path.is_dir() {
            let mut found = Vec::new();
            walk(path, &mut found).map_err(|e| format!("error: can't read {p}: {e}"))?;
            files.extend(found.iter().map(|f| f.to_string_lossy().into_owned()));
        } else {
            files.push(p.clone());
        }
    }
    Ok(files)
}

/// The first line that differs, for `--check`.
fn first_change(before: &str, after: &str) -> usize {
    let same = before
        .lines()
        .zip(after.lines())
        .take_while(|(a, b)| a == b)
        .count();
    same + 1
}

pub fn fmt_command(args: &[String]) -> Outcome {
    let mut check = false;
    let mut paths = Vec::new();
    for a in args {
        match a.as_str() {
            "--check" => check = true,
            flag if flag.starts_with('-') => {
                return Outcome::fail(format!(
                    "error: unknown option `{flag}`. Usage: cairn fmt [--check] <file.crn or folder>..."
                ))
            }
            path => paths.push(path.to_string()),
        }
    }
    if paths.is_empty() {
        return Outcome::fail(
            "error: `cairn fmt` rewrites files, so say which. Usage: cairn fmt [--check] <file.crn or folder>... (`cairn fmt .` for this folder)".into(),
        );
    }
    let files = match collect(&paths) {
        Ok(f) => f,
        Err(e) => return Outcome::fail(e),
    };
    let mut out = String::new();
    let mut errors = String::new();
    let (mut changed, mut broken) = (0, 0);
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
                // A file that doesn't lex is left exactly as it is.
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
        changed += 1;
        if check {
            out.push_str(&format!(
                "{path}:{}: would be reformatted\n",
                first_change(&text, &formatted)
            ));
        } else if let Err(e) = std::fs::write(path, &formatted) {
            errors.push_str(&format!("error: can't write {path}: {e}\n"));
            broken += 1;
        } else {
            out.push_str(&format!("formatted {path}\n"));
        }
    }
    let total = count(files.len(), "file");
    out.push_str(&match (check, changed) {
        (_, 0) => format!("{total} checked: already formatted.\n"),
        (true, n) => format!(
            "{total} checked: {} would change. Run `cairn fmt` to format.\n",
            n
        ),
        (false, n) => format!("{total} checked: {n} formatted.\n"),
    });
    Outcome {
        stdout: out,
        stderr: errors,
        success: broken == 0 && !(check && changed > 0),
        ..Outcome::default()
    }
}
