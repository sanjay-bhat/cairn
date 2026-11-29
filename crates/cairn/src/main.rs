//! `cairn`: the Cairn command-line tool.
//!
//! Phase 0 ships only the command surface, so the shape of the CLI is fixed early.
//! Each command says which roadmap phase implements it.

use std::process::ExitCode;

/// Release builds set CAIRN_VERSION from the git tag; local builds use the crate version.
const VERSION: &str = match option_env!("CAIRN_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// Every planned command and the phase that implements it.
const COMMANDS: &[(&str, &str, u8)] = &[
    ("check", "Type-check files without building", 1),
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

fn usage() -> String {
    let mut out = format!("cairn {VERSION}\n\nUsage: cairn <command> [args]\n\nCommands:\n");
    for (name, help, phase) in COMMANDS {
        out.push_str(&format!("  {name:<8} {help} (Phase {phase})\n"));
    }
    out.push_str(
        "\nOptions:\n  -h, --help     Show this help\n  -V, --version  Show the version\n",
    );
    out
}

fn run(args: &[String]) -> Result<String, String> {
    match args.first().map(String::as_str) {
        None | Some("-h" | "--help" | "help") => Ok(usage()),
        Some("-V" | "--version") => Ok(format!("cairn {VERSION}")),
        Some(cmd) => match COMMANDS.iter().find(|(name, _, _)| *name == cmd) {
            Some((name, _, phase)) => Err(format!(
                "`cairn {name}` isn't implemented yet. It arrives in Phase {phase} of the roadmap (docs/roadmap.html)."
            )),
            None => Err(format!("Unknown command `{cmd}`. Run `cairn --help` to see the commands.")),
        },
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(text) => {
            println!("{}", text.trim_end());
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn help_lists_every_command() {
        let help = run(&args(&[])).unwrap();
        for (name, _, _) in COMMANDS {
            assert!(help.contains(name), "help is missing `{name}`");
        }
    }

    #[test]
    fn version_prints_crate_version() {
        assert_eq!(
            run(&args(&["--version"])).unwrap(),
            format!("cairn {VERSION}")
        );
    }

    #[test]
    fn planned_command_names_its_phase() {
        let err = run(&args(&["build"])).unwrap_err();
        assert!(err.contains("Phase 1"), "{err}");
    }

    #[test]
    fn unknown_command_is_an_error() {
        assert!(run(&args(&["frobnicate"]))
            .unwrap_err()
            .contains("Unknown command"));
    }
}
