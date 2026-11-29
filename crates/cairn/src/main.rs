//! `cairn`: the Cairn command-line tool.
//!
//! Each command says which roadmap phase implements it. `cairn check` reports syntax errors
//! (Phase 1 milestone 1) and type errors (milestone 2).

use cairn_compiler::check::check_file;
use cairn_compiler::diag::{json_str, SourceFile};
use cairn_compiler::syntax::{outline::outline, parse_file};
use std::process::ExitCode;

/// Release builds set CAIRN_VERSION from the git tag; local builds use the crate version.
const VERSION: &str = match option_env!("CAIRN_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// Every planned command and the phase that implements it.
const COMMANDS: &[(&str, &str, u8)] = &[
    ("check", "Check files for errors without building", 1),
    ("build", "Compile a program to WebAssembly", 1),
    ("run", "Build and run a program", 1),
    ("fmt", "Format source files (one style, no options)", 3),
    ("test", "Run test blocks", 3),
    (
        "eval",
        "Run eval blocks against recorded or live model calls",
        7,
    ),
    ("add", "Add a dependency from git", 8),
    ("publish", "Publish a package (git tag, or --npm)", 8),
];

/// Commands that work today.
const AVAILABLE: &[&str] = &["check"];

/// What a command printed and how it ended, so tests can check it without a process.
#[derive(Debug, Default)]
struct Outcome {
    stdout: String,
    stderr: String,
    success: bool,
}

impl Outcome {
    fn ok(stdout: String) -> Outcome {
        Outcome {
            stdout,
            stderr: String::new(),
            success: true,
        }
    }

    fn fail(stderr: String) -> Outcome {
        Outcome {
            stdout: String::new(),
            stderr,
            success: false,
        }
    }
}

fn usage() -> String {
    let mut out = format!("cairn {VERSION}\n\nUsage: cairn <command> [args]\n\nCommands:\n");
    for (name, help, phase) in COMMANDS {
        let status = if AVAILABLE.contains(name) {
            String::new()
        } else {
            format!(" (Phase {phase})")
        };
        out.push_str(&format!("  {name:<8} {help}{status}\n"));
    }
    out.push_str(
        "\nOptions:\n  -h, --help     Show this help\n  -V, --version  Show the version\n",
    );
    out.push_str("\ncairn check [--format text|json] [--emit outline] <file.crn>...\n");
    out
}

fn run(args: &[String]) -> Outcome {
    match args.first().map(String::as_str) {
        None | Some("-h" | "--help" | "help") => Outcome::ok(usage()),
        Some("-V" | "--version") => Outcome::ok(format!("cairn {VERSION}")),
        Some("check") => check(&args[1..], &|path| std::fs::read_to_string(path)),
        Some(cmd) => match COMMANDS.iter().find(|(name, _, _)| *name == cmd) {
            Some((name, _, phase)) => Outcome::fail(format!(
                "error: `cairn {name}` isn't implemented yet. It arrives in Phase {phase} of the roadmap (docs/roadmap.html)."
            )),
            None => Outcome::fail(format!(
                "error: unknown command `{cmd}`. Run `cairn --help` to see the commands."
            )),
        },
    }
}

type ReadFile<'a> = &'a dyn Fn(&str) -> std::io::Result<String>;

/// `cairn check`: parse each file and report diagnostics.
fn check(args: &[String], read: ReadFile) -> Outcome {
    let mut json = false;
    let mut emit_outline = false;
    let mut files = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--format" => match it.next().map(String::as_str) {
                Some("json") => json = true,
                Some("text") => json = false,
                other => {
                    return Outcome::fail(format!(
                        "error: `--format` takes `text` or `json`, not `{}`",
                        other.unwrap_or("")
                    ))
                }
            },
            "--emit" => match it.next().map(String::as_str) {
                Some("outline") => emit_outline = true,
                other => {
                    return Outcome::fail(format!(
                        "error: `--emit` takes `outline`, not `{}`",
                        other.unwrap_or("")
                    ))
                }
            },
            flag if flag.starts_with('-') => {
                return Outcome::fail(format!("error: unknown option `{flag}`"))
            }
            file => files.push(file.to_string()),
        }
    }
    if files.is_empty() {
        return Outcome::fail("error: name at least one `.crn` file to check".into());
    }

    let mut out = Outcome {
        success: true,
        ..Outcome::default()
    };
    let mut json_items = Vec::new();
    let mut errors = 0;
    let mut warnings = 0;
    for path in &files {
        let text = match read(path) {
            Ok(t) => t,
            Err(e) => return Outcome::fail(format!("error: can't read {path}: {e}")),
        };
        let (file, mut diags) = parse_file(&text);
        diags.extend(check_file(&file, &text));
        diags.sort_by_key(|d| d.span.start);
        let source = SourceFile::new(path.clone(), text);
        errors += diags.iter().filter(|d| d.is_error()).count();
        warnings += diags.iter().filter(|d| !d.is_error()).count();
        for d in &diags {
            if json {
                json_items.push(d.to_json(&source));
            } else {
                out.stderr.push_str(&d.render(&source));
                out.stderr.push('\n');
            }
        }
        if emit_outline && !json {
            out.stdout
                .push_str(&format!("== {path}\n{}", outline(&file)));
        }
    }
    out.success = errors == 0;
    if json {
        out.stdout = format!(
            "{{\"files\":{},\"errors\":{errors},\"warnings\":{warnings},\"diagnostics\":[{}]}}\n",
            files.len(),
            json_items.join(",")
        );
    } else {
        let files_word = if files.len() == 1 { "file" } else { "files" };
        let plural = |n: usize, word: &str| {
            if n == 1 {
                format!("1 {word}")
            } else {
                format!("{n} {word}s")
            }
        };
        let summary = match (errors, warnings) {
            (0, 0) => format!("Checked {} {files_word}: no errors.\n", files.len()),
            (e, 0) => format!(
                "Checked {} {files_word}: {}.\n",
                files.len(),
                plural(e, "error")
            ),
            (0, w) => format!(
                "Checked {} {files_word}: no errors, {}.\n",
                files.len(),
                plural(w, "warning")
            ),
            (e, w) => format!(
                "Checked {} {files_word}: {}, {}.\n",
                files.len(),
                plural(e, "error"),
                plural(w, "warning")
            ),
        };
        out.stderr.push_str(&summary);
    }
    let _ = json_str; // re-exported for callers that build JSON by hand
    out
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = run(&args);
    if !outcome.stdout.is_empty() {
        print!("{}", outcome.stdout);
        if !outcome.stdout.ends_with('\n') {
            println!();
        }
    }
    if !outcome.stderr.is_empty() {
        eprint!("{}", outcome.stderr);
        if !outcome.stderr.ends_with('\n') {
            eprintln!();
        }
    }
    if outcome.success {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn fake_fs(path: &str) -> std::io::Result<String> {
        match path {
            "good.crn" => Ok("let x = 1;\n".into()),
            "bad.crn" => Ok("let x = 1\nlet y = 2;\n".into()),
            _ => Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "not found",
            )),
        }
    }

    #[test]
    fn help_lists_every_command() {
        let help = run(&args(&[])).stdout;
        for (name, _, _) in COMMANDS {
            assert!(help.contains(name), "help is missing `{name}`");
        }
    }

    #[test]
    fn version_prints_crate_version() {
        assert_eq!(
            run(&args(&["--version"])).stdout,
            format!("cairn {VERSION}")
        );
    }

    #[test]
    fn planned_command_names_its_phase() {
        let out = run(&args(&["build"]));
        assert!(!out.success);
        assert!(out.stderr.contains("Phase 1"), "{}", out.stderr);
    }

    #[test]
    fn unknown_command_is_an_error() {
        assert!(run(&args(&["frobnicate"]))
            .stderr
            .contains("unknown command"));
    }

    #[test]
    fn check_reports_no_errors() {
        let out = check(&args(&["good.crn"]), &fake_fs);
        assert!(out.success);
        assert!(out.stderr.contains("no errors"), "{}", out.stderr);
    }

    #[test]
    fn check_reports_errors_as_text() {
        let out = check(&args(&["bad.crn"]), &fake_fs);
        assert!(!out.success);
        assert!(out.stderr.contains("error[C0110]"), "{}", out.stderr);
        assert!(out.stderr.contains("bad.crn:1:10"), "{}", out.stderr);
    }

    #[test]
    fn check_reports_errors_as_json() {
        let out = check(&args(&["--format", "json", "bad.crn"]), &fake_fs);
        assert!(!out.success);
        assert!(
            out.stdout.starts_with("{\"files\":1,\"errors\":1,"),
            "{}",
            out.stdout
        );
        assert!(
            out.stdout.contains("\"replacement\":\";\""),
            "{}",
            out.stdout
        );
    }

    #[test]
    fn check_needs_a_file() {
        assert!(!check(&args(&[]), &fake_fs).success);
        assert!(check(&args(&["missing.crn"]), &fake_fs)
            .stderr
            .contains("can't read"));
    }
}
