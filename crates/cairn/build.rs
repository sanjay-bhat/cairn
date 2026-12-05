//! Builds the table `cairn mcp`'s `explain` and `manager` tools answer from: every error
//! code in `docs/errors.md` with what it means, one program from the test corpus that
//! produces it, with what the compiler says and (where it offers a fix) the program after
//! the fix, and the section of the spec its row links to (decision 0038). Made from the
//! same files the tests check, so it can't drift from them.

use std::fmt::Write as _;
use std::path::Path;

/// The most of a spec section kept, in bytes: the sections are short, and an agent needs
/// the rule, not the chapter.
const SECTION_MOST: usize = 6000;

/// A heading's anchor as GitHub makes it: lower case, punctuation dropped, spaces as `-`.
fn slug(heading: &str) -> String {
    heading
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace() || *c == '-' || *c == '_')
        .map(|c| if c.is_whitespace() { '-' } else { c })
        .collect()
}

/// The `Spec` value, as Rust source, for a row's Spec cell: the section its link leads to,
/// `NotLanguage` for a dash, or `Broken` with the reason (a test fails on that).
fn spec_part(root: &Path, cell: &str) -> String {
    if cell == "—" {
        return "Spec::NotLanguage".into();
    }
    let broken = |why: String| format!("Spec::Broken({why:?})");
    let Some(target) = cell
        .split_once("](../")
        .and_then(|(_, rest)| rest.split_once(')'))
        .map(|(t, _)| t)
    else {
        return broken(format!(
            "the Spec cell `{cell}` is neither a link into spec/ nor `—`"
        ));
    };
    let Some((file, anchor)) = target.split_once('#') else {
        return broken(format!("the link `{target}` names no section (`#...`)"));
    };
    if !file.starts_with("spec/") || file.contains("..") {
        return broken(format!("the link `{target}` isn't into spec/"));
    }
    let Ok(text) = std::fs::read_to_string(root.join(file)) else {
        return broken(format!("the link `{target}` leads to no file"));
    };
    let text = text.replace("\r\n", "\n");
    // The section is its heading's lines, its subsections included, up to the next heading
    // as high or higher, outside code blocks.
    let mut heading: Option<(String, usize)> = None;
    let mut body = String::new();
    let mut in_code = false;
    for line in text.lines() {
        if line.starts_with("```") {
            in_code = !in_code;
        }
        let level = if in_code {
            0
        } else {
            line.chars().take_while(|c| *c == '#').count()
        };
        let is_heading = level > 0 && line[level..].starts_with(' ');
        if let Some((_, at)) = &heading {
            if is_heading && level <= *at {
                break;
            }
            body.push_str(line);
            body.push('\n');
        } else if is_heading {
            let title = line[level..].trim();
            if slug(title) == anchor {
                heading = Some((title.to_string(), level));
            }
        }
    }
    let Some((heading, _)) = heading else {
        return broken(format!("{file} has no heading whose anchor is `#{anchor}`"));
    };
    let mut body = body.trim().to_string();
    if body.len() > SECTION_MOST {
        let mut end = SECTION_MOST;
        while !body.is_char_boundary(end) {
            end -= 1;
        }
        let cut = body[..end].rfind('\n').unwrap_or(end);
        body.truncate(cut);
        body.push_str(&format!("\n\n... (the rest is in {file}#{anchor})"));
    }
    format!(
        "Spec::Section {{ file: {file:?}, heading: {heading:?}, anchor: {anchor:?}, text: {body:?} }}"
    )
}

/// The cells of a Markdown table row; `\|` is a bar inside a cell.
fn cells(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = line.trim().chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                out.last_mut().unwrap().push('|');
                chars.next();
            }
            '|' => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out.iter().map(|c| c.trim().to_string()).collect()
}

/// Every `.crn` file under `dir`, by its path from `base`, in order.
fn crn_files(base: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<_> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            crn_files(base, &path, out);
        } else if path.extension().is_some_and(|x| x == "crn") {
            let rel = path.strip_prefix(base).unwrap_or(&path);
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            out.push((
                rel.to_string_lossy().replace('\\', "/"),
                text.replace("\r\n", "\n"),
            ));
        }
    }
}

/// The corpus project named after `code`: its name, its files as one text (each under a
/// line with its path), and what `cairn check` says about it.
fn project_example(projects: &Path, code: &str) -> Option<(String, String, String)> {
    let mut dirs: Vec<_> = std::fs::read_dir(projects)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    let dir = dirs.into_iter().find(|p| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(&format!("{code}-")))
    })?;
    let name = dir.file_name()?.to_string_lossy().into_owned();
    let says = std::fs::read_to_string(dir.with_extension("stderr"))
        .ok()?
        .replace("\r\n", "\n");
    let mut files = Vec::new();
    crn_files(&dir, &dir, &mut files);
    let wrong = files
        .iter()
        .map(|(path, text)| format!("// {path}\n{text}"))
        .collect::<Vec<_>>()
        .join("\n");
    Some((name, wrong, says))
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let errors_md = root.join("docs/errors.md");
    let corpus = root.join("tests/corpus/errors");
    println!("cargo:rerun-if-changed={}", errors_md.display());
    println!("cargo:rerun-if-changed={}", corpus.display());
    println!("cargo:rerun-if-changed={}", root.join("spec").display());
    println!(
        "cargo:rerun-if-changed={}",
        root.join("tests/corpus/projects").display()
    );

    let mut names: Vec<String> = std::fs::read_dir(&corpus)
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".crn"))
                .collect()
        })
        .unwrap_or_default();
    names.sort();

    // Without these files the table would be empty and `explain` would know nothing:
    // better not to build at all.
    let text = std::fs::read_to_string(&errors_md)
        .unwrap_or_else(|e| panic!("can't read {}: {e}", errors_md.display()))
        .replace("\r\n", "\n");
    assert!(!names.is_empty(), "no programs in {}", corpus.display());
    let mut out = String::from("pub static CODES: &[Code] = &[\n");
    let mut group = String::new();
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            group = title.to_string();
            continue;
        }
        let row = cells(line);
        // `| C0101 | Meaning | Fix | Spec |` splits into an empty cell, the four, and another.
        let [_, code, meaning, fix, ..] = row.as_slice() else {
            continue;
        };
        let spec = spec_part(&root, row.get(4).map_or("", String::as_str));
        if !(code.len() == 5
            && code.starts_with('C')
            && code[1..].chars().all(|c| c.is_ascii_digit()))
        {
            continue;
        }
        // The shortest program for the code, preferring one whose fix is recorded.
        // Line endings as in the repository, whatever the checkout made of them.
        let read = |name: &str, ext: &str| {
            let stem = name.strip_suffix(".crn").unwrap_or(name);
            std::fs::read_to_string(corpus.join(format!("{stem}{ext}")))
                .ok()
                .map(|t| t.replace("\r\n", "\n"))
        };
        let example = names
            .iter()
            .filter(|n| n.starts_with(&format!("{code}-")))
            .filter_map(|n| Some((n, read(n, ".crn")?, read(n, ".stderr")?, read(n, ".fixed"))))
            // A program whose first message is the code itself comes before one that
            // only mentions it further down.
            .min_by_key(|(_, wrong, says, fixed)| {
                let first = says.lines().next().unwrap_or_default();
                (
                    !first.contains(&format!("[{code}]")),
                    fixed.is_none(),
                    wrong.len(),
                )
            });
        let example = match example {
            Some((name, wrong, says, fixed)) => {
                let name = format!("errors/{name}");
                format!(
                    "Some(Example {{ name: {name:?}, wrong: {wrong:?}, says: {says:?}, fixed: {fixed:?} }})"
                )
            }
            // An error only a project of several files can have: its example is a folder
            // under `tests/corpus/projects`, shown as its files one after another.
            None => match project_example(&root.join("tests/corpus/projects"), code) {
                Some((name, wrong, says)) => {
                    let name = format!("projects/{name}");
                    format!(
                        "Some(Example {{ name: {name:?}, wrong: {wrong:?}, says: {says:?}, fixed: None }})"
                    )
                }
                None => "None".to_string(),
            },
        };
        let _ = writeln!(
            out,
            "    Code {{ code: {code:?}, group: {group:?}, meaning: {meaning:?}, fix: {fix:?}, example: {example}, spec: {spec} }},"
        );
    }
    out.push_str("];\n");
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("codes.rs");
    std::fs::write(dest, out).unwrap();
}
