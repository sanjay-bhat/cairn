//! `cairn eval` (decision 0134): runs the `eval` blocks in the given files, on recorded
//! answers, or with `--live` on the models' own. How its options are read, what an eval's rows
//! come to, and what is said of it are `cairn-compiler`'s `evals.rs`, which npm's command has
//! too.

use super::test_cmd::with_tests;
use super::Outcome;
use cairn_compiler::evals::{self, Options};
use std::io::{BufRead, IsTerminal, Write};

pub fn eval_command(args: &[String]) -> Outcome {
    let options = match Options::read(args) {
        Ok(o) => o,
        Err(why) => return Outcome::usage(why),
    };
    with_tests(
        options.paths.clone(),
        "cairn eval",
        options.limit,
        false,
        &options.granted,
        None,
        true,
        None,
        &mut |once, files| match run(&options, once) {
            Ok((results, asked)) => {
                let (stdout, success) = evals::report(&results, files, options.json, asked);
                Outcome {
                    stdout,
                    success,
                    ..Outcome::default()
                }
            }
            Err(why) => Outcome::fail(why),
        },
    )
}

type Results = Vec<(String, cairn_compiler::testing::FileResult)>;

/// The evals on their recordings, and, where that was asked for and agreed to, on the models:
/// what they came to, and whether a model was asked.
fn run(options: &Options, once: &mut super::test_cmd::Once) -> Result<(Results, bool), String> {
    let recorded = once(&options.asking(false))?;
    let Some(record) = options.live else {
        return Ok((recorded, false));
    };
    let Some(plan) = evals::plan(&recorded, record, options.most)? else {
        eprint!("{}", evals::nothing(&recorded));
        return Ok((recorded, false));
    };
    for (key, model) in &plan.keys {
        if std::env::var(key).map_or(true, |v| v.trim().is_empty()) {
            return Err(evals::unset(key, model));
        }
    }
    eprint!("{}", plan.text);
    if !options.yes && !agreed() {
        return Err("Nothing was asked.\n".into());
    }
    Ok((once(&options.asking(true))?, true))
}

/// Whether the person at the terminal says yes. With nobody there it is no: a script that
/// means it says `--yes`.
fn agreed() -> bool {
    if !std::io::stdin().is_terminal() {
        eprint!("{}", evals::NOBODY);
        return false;
    }
    eprint!("Go on? [y/N] ");
    let _ = std::io::stderr().flush();
    let mut said = String::new();
    let _ = std::io::stdin().lock().read_line(&mut said);
    matches!(said.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}
