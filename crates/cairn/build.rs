//! Builds the table `cairn mcp`'s `explain` tool answers from: every error code in
//! `docs/errors.md` with what it means, and one program from the test corpus that
//! produces it, with what the compiler says and (where it offers a fix) the program
//! after the fix. Made from the same files the tests check, so it can't drift from them.

use std::fmt::Write as _;
use std::path::Path;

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

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let errors_md = root.join("docs/errors.md");
    let corpus = root.join("tests/corpus/errors");
    println!("cargo:rerun-if-changed={}", errors_md.display());
    println!("cargo:rerun-if-changed={}", corpus.display());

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
        // `| C0101 | Meaning | Fix |` splits into an empty cell, the three, and another.
        let [_, code, meaning, fix, ..] = row.as_slice() else {
            continue;
        };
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
            Some((name, wrong, says, fixed)) => format!(
                "Some(Example {{ name: {name:?}, wrong: {wrong:?}, says: {says:?}, fixed: {fixed:?} }})"
            ),
            None => "None".to_string(),
        };
        let _ = writeln!(
            out,
            "    Code {{ code: {code:?}, group: {group:?}, meaning: {meaning:?}, fix: {fix:?}, example: {example} }},"
        );
    }
    out.push_str("];\n");
    let dest = Path::new(&std::env::var("OUT_DIR").unwrap()).join("codes.rs");
    std::fs::write(dest, out).unwrap();
}
