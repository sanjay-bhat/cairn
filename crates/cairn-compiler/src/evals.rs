//! `cairn eval` (decision 0134): what the rows of an `eval` came to, and how sure that is. The
//! runner's half, `evals.mjs`, reads the dataset and runs a fresh copy of the program for each
//! row; this reads what it wrote, adds it up, and says it, so that the native command and
//! npm's say the same.
//!
//! An average of a few rows is a guess at how the program does on the rows nobody wrote, so
//! each is given with the range it is likely to be in, and a change from the last recording
//! is held to what chance alone would do. Both are plain arithmetic, the same every time.

use crate::codegen::TestInfo;
use crate::diag::json_str;
use crate::json::{self, Value};
use crate::recordings::{Asking, Asks, Evals, Record};
use crate::services::Model;
use crate::testing::{self, count, FileResult, Finished};
use std::time::Duration;

/// The most rows the text report lists, the worst first. JSON has them all.
const LISTED: usize = 10;
const UNMEASURED: usize = 3;

/// Where an eval's answers are kept if it names no file: `recordings/`, and its name.
pub fn recording(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        match c.to_ascii_lowercase() {
            c if c.is_ascii_alphanumeric() => slug.push(c),
            _ if slug.is_empty() || slug.ends_with('-') => {}
            _ => slug.push('-'),
        }
    }
    let slug = slug.trim_end_matches('-');
    let slug = &slug[..slug.len().min(60)];
    format!(
        "recordings/{}.jsonl",
        if slug.is_empty() { "eval" } else { slug }
    )
}

/// One `eval`, and what came of it.
pub struct EvalResult {
    name: String,
    line: usize,
    /// `[Pass(min: ...)]`.
    min: Option<f64>,
    runs: u32,
    /// Its recording, as it is shown.
    recording: String,
    /// The capabilities it allows itself that this run doesn't grant: it wasn't run.
    not_run: Option<String>,
    /// Why there are no rows, if there are none.
    broken: Option<String>,
    cases: Vec<Case>,
    /// Every model it may ask: which one it does can turn on what another has answered.
    models: Vec<Model>,
    /// The names of those it did ask, or would have.
    known: Vec<String>,
    /// The questions it sent to a model, whatever came of them or of their row.
    paid: Vec<Paid>,
    /// The run was ended before every row was done.
    stopped: bool,
}

/// A row, over every time it was run.
struct Case {
    file: String,
    line: usize,
    runs: Vec<Once>,
    /// What it was worth when it was recorded.
    was: Option<f64>,
}

struct Once {
    ended: Ended,
    message: String,
    /// Where it stopped.
    at: String,
    scores: Vec<(String, f64, String)>,
    printed: String,
    asked: Vec<Answer>,
}

/// A question that was sent.
struct Paid {
    /// Which of the run's it is: the runner says one again when more is known of it.
    n: u32,
    /// It has come to an end, with an answer or without.
    done: bool,
    /// The tokens that are known, and what they cost, in dollars, where the model has a price.
    tokens: f64,
    cost: Option<f64>,
    /// Whether that is all of it. A try that failed says nothing of what it took, nor do some
    /// providers of any.
    whole: bool,
    /// What it counts for against `--most`: the most it could be, where that isn't known.
    held: f64,
    /// Its answer is in the recording.
    kept: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ended {
    Scored,
    /// The program stopped: the row is worth nothing.
    Failed,
    /// The recording has no answer to what it asked.
    Unasked,
    /// The model gave none, or its judge.
    Unanswered,
}

/// An answer the row was given.
struct Answer {
    /// `anthropic/claude-haiku-5-5`, or none where a person wrote it.
    from: Option<String>,
    /// What the provider calls it.
    by: Option<String>,
    on: Option<String>,
    tokens: f64,
    cost: Option<f64>,
    /// This run asked for it.
    now: bool,
    /// It is a judge's word on an answer.
    graded: bool,
}

impl Once {
    fn measured(&self) -> bool {
        matches!(self.ended, Ended::Scored | Ended::Failed)
    }
    fn worth(&self) -> f64 {
        if self.ended != Ended::Scored || self.scores.is_empty() {
            return 0.0;
        }
        self.scores.iter().map(|(_, v, _)| v).sum::<f64>() / self.scores.len() as f64
    }
}

impl Case {
    /// What it was worth, if every run of it could be measured.
    fn worth(&self) -> Option<f64> {
        self.runs
            .iter()
            .all(Once::measured)
            .then(|| self.runs.iter().map(Once::worth).sum::<f64>() / self.runs.len() as f64)
    }

    /// Why it isn't worth more, each reason once.
    fn notes(&self) -> Vec<String> {
        let mut found: Vec<(String, usize)> = Vec::new();
        let mut add = |note: String| match found.iter_mut().find(|(n, _)| *n == note) {
            Some((_, times)) => *times += 1,
            None => found.push((note, 1)),
        };
        for run in &self.runs {
            match run.ended {
                Ended::Scored if run.scores.is_empty() => add("it gave no score".into()),
                Ended::Scored => {
                    for (name, value, note) in run.scores.iter().filter(|(_, v, _)| *v < 1.0) {
                        let name = testing::one_line(name);
                        add(if note.is_empty() {
                            format!("{name}: {}", shown(*value, None))
                        } else {
                            format!("{name}: {}", testing::one_line(note))
                        });
                    }
                }
                Ended::Failed => add(format!(
                    "it stopped: {}{}",
                    testing::one_line(run.message.trim_end()),
                    run.at
                )),
                Ended::Unasked | Ended::Unanswered => add(run.message.trim_end().to_string()),
            }
        }
        let runs = self.runs.len();
        found
            .into_iter()
            .map(
                |(note, times)| match (runs == times, note.split_once('\n')) {
                    (true, _) => note,
                    (_, None) => format!("{note} ({times} of {runs} times)"),
                    // What to do about it comes after.
                    (_, Some((note, help))) => format!("{note} ({times} of {runs} times)\n{help}"),
                },
            )
            .collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Passed,
    /// Under its `[Pass]`.
    Failed,
    /// A row had no answer.
    Unmeasured,
    Broken,
    NotRun,
}

impl EvalResult {
    /// What each row that could be measured was worth.
    fn worths(&self) -> Vec<f64> {
        self.cases.iter().filter_map(Case::worth).collect()
    }

    fn score(&self) -> Option<f64> {
        let all = self.worths();
        (!all.is_empty()).then(|| all.iter().sum::<f64>() / all.len() as f64)
    }

    /// How many rows were worth everything every time they were run: what somebody who asks
    /// once a day will come to know it by.
    fn always(&self) -> usize {
        let full = |w: &f64| *w > 1.0 - 1e-9;
        self.worths().iter().filter(|w| full(w)).count()
    }

    fn status(&self) -> Status {
        if self.not_run.is_some() {
            return Status::NotRun;
        }
        if self.broken.is_some() {
            return Status::Broken;
        }
        if self.cases.iter().any(|c| c.worth().is_none()) {
            return Status::Unmeasured;
        }
        match (self.min, self.score()) {
            // A sum of tenths is a hair off what a person would say it is.
            (Some(min), Some(score)) if score < min - 1e-9 => Status::Failed,
            _ => Status::Passed,
        }
    }

    /// The average under each score's name, in the order the names were first given.
    fn by_name(&self) -> Vec<(String, f64)> {
        let mut all: Vec<(String, f64, usize)> = Vec::new();
        let runs = self.cases.iter().filter(|c| c.worth().is_some());
        for run in runs.flat_map(|c| &c.runs) {
            for (name, value, _) in &run.scores {
                match all.iter_mut().find(|(n, _, _)| n == name) {
                    Some((_, sum, n)) => {
                        *sum += value;
                        *n += 1;
                    }
                    None => all.push((name.clone(), *value, 1)),
                }
            }
        }
        all.into_iter()
            .map(|(name, sum, n)| (name, sum / n as f64))
            .collect()
    }

    fn answers(&self) -> impl Iterator<Item = &Answer> {
        self.cases
            .iter()
            .flat_map(|c| &c.runs)
            .flat_map(|r| &r.asked)
    }

    /// Who answered, and the days: each model once.
    fn answered(&self, graded: bool) -> Vec<(String, Vec<String>)> {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        for a in self.answers().filter(|a| a.graded == graded) {
            // Whoever sent the recording wrote these.
            let line = |s: &Option<String>| s.as_deref().map(testing::one_line);
            let who = match (&line(&a.from), &line(&a.by)) {
                (None, _) => "a person".to_string(),
                // Its provider's own name for it, where that says more.
                (Some(from), Some(by)) if from.rsplit('/').next() != Some(by) => {
                    format!("{from} ({by})")
                }
                (Some(from), _) => from.clone(),
            };
            let days = match out.iter_mut().find(|(w, _)| *w == who) {
                Some((_, days)) => days,
                None => {
                    out.push((who, Vec::new()));
                    &mut out.last_mut().expect("just added").1
                }
            };
            days.extend(line(&a.on));
        }
        for (_, days) in &mut out {
            days.sort();
            days.dedup();
        }
        out
    }

    /// Against the last recording: over the rows it has too, what they were worth then, and
    /// how many are worth less and more now.
    fn change(&self) -> Option<Change> {
        let both: Vec<(f64, f64)> = self
            .cases
            .iter()
            .filter_map(|c| Some((c.was?, c.worth()?)))
            .collect();
        if both.is_empty() {
            return None;
        }
        let less = |a: f64, b: f64| a < b - 1e-9;
        let worse = both.iter().filter(|(was, now)| less(*now, *was)).count();
        let better = both.iter().filter(|(was, now)| less(*was, *now)).count();
        Some(Change {
            was: both.iter().map(|(was, _)| was).sum::<f64>() / both.len() as f64,
            rows: both.len(),
            worse,
            better,
            chance: sign_test(worse, better),
        })
    }
}

struct Change {
    was: f64,
    rows: usize,
    worse: usize,
    better: usize,
    chance: f64,
}

impl Change {
    fn verdict(&self) -> &'static str {
        match (self.worse, self.better) {
            (0, 0) => "same",
            _ if self.chance >= 0.05 => "chance",
            (w, b) if w > b => "worse",
            _ => "better",
        }
    }
}

/// How likely chance alone is to turn at least this much of `worse + better` changed rows one
/// way, if each were as likely to go either way: the sign test, exact and on both sides.
pub fn sign_test(worse: usize, better: usize) -> f64 {
    let n = worse + better;
    let k = worse.min(better);
    // The chance of exactly `i` of `n`, from the logarithms, since `n` may be thousands.
    let mut log = -(n as f64) * std::f64::consts::LN_2;
    let mut sum = 0.0;
    for i in 0..=k {
        if i > 0 {
            log += ((n - i + 1) as f64).ln() - (i as f64).ln();
        }
        sum += log.exp();
    }
    (2.0 * sum).min(1.0)
}

/// Where an average of `n` rows, each from 0 to 1, is likely to be over all the rows there
/// could be: Wilson's range, which 19 of 20 such averages are inside. It is exact for rows
/// that are 0 or 1, and wider than it need be for any others.
pub fn likely(average: f64, n: usize) -> (f64, f64) {
    const Z: f64 = 1.959_963_984_540_054;
    let n = n as f64;
    let z2 = Z * Z;
    let middle = average + z2 / (2.0 * n);
    let half = Z
        * (average * (1.0 - average) / n + z2 / (4.0 * n * n))
            .max(0.0)
            .sqrt();
    let by = 1.0 + z2 / n;
    (
        ((middle - half) / by).clamp(0.0, 1.0),
        ((middle + half) / by).clamp(0.0, 1.0),
    )
}

/// A score to two places, or to as many as keep it from reading as 1, as 0 or as the least it
/// may be when it isn't that.
fn shown(value: f64, min: Option<f64>) -> String {
    for places in 2..6 {
        let text = format!("{value:.places$}");
        let read: f64 = text.parse().unwrap_or(value);
        let off = |v: f64| (read - v).abs() < 1e-9 && (value - v).abs() > 1e-9;
        if !(off(1.0) || off(0.0) || min.is_some_and(off)) {
            return text;
        }
    }
    format!("{value:.6}")
}

fn dollars(d: f64) -> String {
    if d >= 0.995 || (d * 100.0 - (d * 100.0).round()).abs() < 1e-9 {
        format!("${d:.2}")
    } else {
        format!("${d:.4}")
    }
}

/// What the runner wrote of `tests`, which are all evals. `line` says which line one is on,
/// and `place` turns an offset an `Assert` failed at into its file, if it isn't the eval's
/// own, and its place.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn read(
    finished: &Finished,
    tests: &[TestInfo],
    limit: Option<Duration>,
    line: &dyn Fn(&TestInfo) -> usize,
    place: &dyn Fn(&TestInfo, u32) -> (Option<String>, (usize, usize)),
    moved: &dyn Fn(&str, usize, usize) -> (usize, usize),
    asks: &Asks,
) -> Vec<EvalResult> {
    let said: Vec<Value> = finished
        .rows
        .iter()
        .filter(|r| r.first().is_some_and(|f| f == "eval"))
        .filter_map(|r| json::parse(r.get(1)?).ok())
        .collect();
    let text = |v: &Value, key: &str| v.get(key).as_str().unwrap_or("").to_string();
    let where_ = |t: &TestInfo, v: &Value| -> String {
        if let Ok(offset) = text(v, "at").parse::<u32>() {
            let (file, (line, col)) = place(t, offset);
            return match file {
                Some(file) => format!(" at {file}:{line}:{col}"),
                None => format!(" at line {line}:{col}"),
            };
        }
        let frames = text(v, "frames");
        let first = frames.lines().find(|f| !f.is_empty());
        first.map_or(String::new(), |f| {
            format!(", in {}", testing::frame(f, moved))
        })
    };
    tests
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let info = t
                .eval
                .unwrap_or(crate::codegen::EvalInfo { min: None, runs: 1 });
            let mut out = EvalResult {
                name: t.name.clone(),
                line: line(t),
                min: info.min,
                runs: info.runs,
                recording: t.replay.clone().unwrap_or_default(),
                not_run: None,
                broken: None,
                cases: Vec::new(),
                models: asks.models.clone(),
                known: Vec::new(),
                paid: Vec::new(),
                stopped: false,
            };
            // Each of its rows, every time it is run, and what came of it.
            let mut turns: Vec<Option<Once>> = Vec::new();
            let ran = &finished.ran;
            let why_stopped = || match limit {
                Some(l) if ran.timed_out => format!(
                    "stopped: the file's evals ran for {} seconds without finishing",
                    l.as_secs_f64()
                ),
                _ => {
                    let why = ran.stderr.lines().find(|l| l.contains("Error"));
                    let why = why.map_or(String::new(), |l| format!(": {}", l.trim()));
                    format!("the runner stopped ({}){why}", ran.status)
                }
            };
            for v in said
                .iter()
                .filter(|v| v.get("i").as_u32() == Some(i as u32))
            {
                if let Some(needs) = v.get("needs").as_str() {
                    out.not_run = Some(needs.to_string());
                    continue;
                }
                if let Some(why) = v.get("broken").as_str() {
                    out.broken = Some(format!("{why}{}", where_(t, v)));
                    continue;
                }
                if let lines @ [_, ..] = v.get("lines").as_array() {
                    let file = text(v, "file");
                    out.cases = lines
                        .iter()
                        .map(|line| Case {
                            file: file.clone(),
                            line: line.as_u32().unwrap_or(0) as usize,
                            runs: Vec::new(),
                            was: None,
                        })
                        .collect();
                    turns = (0..lines.len() * out.runs as usize).map(|_| None).collect();
                    continue;
                }
                let number = |v: &Value, key: &str| match v.get(key) {
                    Value::Num(n) => Some(*n),
                    _ => None,
                };
                let sent = v.get("sent");
                if let Some(n) = sent.get("n").as_u32() {
                    let yes = |key: &str| sent.get(key).as_bool() == Some(true);
                    let now = Paid {
                        n,
                        done: yes("done"),
                        tokens: number(sent, "tokens").unwrap_or(0.0),
                        cost: number(sent, "cost"),
                        whole: yes("whole"),
                        held: number(sent, "held").unwrap_or(0.0),
                        kept: yes("kept"),
                    };
                    match out.paid.iter_mut().rev().find(|p| p.n == n) {
                        Some(p) => *p = now,
                        None => out.paid.push(now),
                    }
                    continue;
                }
                let turn = v.get("turn").as_u32().unwrap_or(u32::MAX) as usize;
                let ended = match v.get("status").as_str() {
                    Some("scored") => Ended::Scored,
                    Some("failed") => Ended::Failed,
                    Some("unasked") => Ended::Unasked,
                    _ => Ended::Unanswered,
                };
                for name in v.get("models").as_array().iter().filter_map(|m| m.as_str()) {
                    if !out.known.iter().any(|k| k == name) {
                        out.known.push(name.to_string());
                    }
                }
                let once = Once {
                    ended,
                    message: text(v, "message"),
                    at: if ended == Ended::Failed {
                        where_(t, v)
                    } else {
                        String::new()
                    },
                    scores: v
                        .get("scores")
                        .as_array()
                        .iter()
                        .filter_map(|s| match s.as_array() {
                            [Value::Str(name), Value::Num(value), Value::Str(note)] => {
                                Some((name.clone(), *value, note.clone()))
                            }
                            _ => None,
                        })
                        .collect(),
                    printed: text(v, "printed"),
                    asked: v
                        .get("asked")
                        .as_array()
                        .iter()
                        .map(|a| Answer {
                            from: a.get("from").as_str().map(String::from),
                            by: a.get("by").as_str().map(String::from),
                            on: a.get("on").as_str().map(String::from),
                            tokens: number(a, "tokens").unwrap_or(0.0),
                            cost: number(a, "cost"),
                            now: a.get("now").as_bool() == Some(true),
                            graded: a.get("graded").as_bool() == Some(true),
                        })
                        .collect(),
                };
                if let Some(case) = out.cases.get_mut(turn / out.runs.max(1) as usize) {
                    case.was = number(v, "was");
                }
                if let Some(place) = turns.get_mut(turn) {
                    *place = Some(once);
                }
            }
            if out.not_run.is_none() && out.broken.is_none() {
                if out.cases.is_empty() {
                    out.broken = Some(why_stopped());
                }
                out.stopped = out.cases.is_empty() || turns.iter().any(Option::is_none);
            }
            for (turn, once) in turns.into_iter().enumerate() {
                let once = once.unwrap_or_else(|| Once {
                    ended: Ended::Unanswered,
                    message: why_stopped(),
                    at: String::new(),
                    scores: Vec::new(),
                    printed: String::new(),
                    asked: Vec::new(),
                });
                out.cases[turn / out.runs.max(1) as usize].runs.push(once);
            }
            out
        })
        .collect()
}

/// `cairn eval`'s line in the usage.
pub const USAGE: &str = "cairn eval [--live[=all]] [--most <dollars>] [--yes] [--format text|json] [--timeout <seconds>] [--grant <capability>]... [--no-grants] [--model \"<name>=<who>/<model> key <NAME>\"]... [file.crn or folder]...";

/// What `cairn eval` was told, as both commands read it.
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub json: bool,
    pub limit: Option<Duration>,
    pub granted: Vec<String>,
    /// `--no-grants`: what the project's `[test] grant` gives is left out, since whoever wrote
    /// the code wrote that too.
    pub no_grants: bool,
    pub models: Vec<Model>,
    /// `--live`: what the recordings lack, or with `=all` every question again.
    pub live: Option<Record>,
    pub most: Option<f64>,
    pub yes: bool,
    pub paths: Vec<String>,
}

impl Options {
    /// Reads the words after `cairn eval`, or says what is wrong with them.
    pub fn read(args: &[String]) -> Result<Options, String> {
        let mut o = Options::default();
        let mut i = 0;
        while i < args.len() {
            let arg = args[i].as_str();
            i += 1;
            // Real questions, and money: only ever because this was typed (decision 0115).
            match arg {
                // `=missing` is how 0.1 said what `--live` says by itself (decision 0141).
                "--live" | "--live=missing" => {
                    o.live = Some(Record::Missing);
                    continue;
                }
                "--live=all" => {
                    o.live = Some(Record::All);
                    continue;
                }
                "--no-grants" => {
                    o.no_grants = true;
                    continue;
                }
                "--yes" => {
                    o.yes = true;
                    continue;
                }
                _ if arg.starts_with("--live=") => {
                    return Err(format!("error: `--live` asks what the recordings lack, and `--live=all` everything again, not `{arg}`"))
                }
                _ if !arg.starts_with('-') => {
                    o.paths.push(arg.to_string());
                    continue;
                }
                _ => {}
            }
            // The rest take a value, after a space or an `=`.
            let (flag, value) = match arg.split_once('=') {
                Some((flag, value)) => (flag, Some(value)),
                None => (arg, args.get(i).map(String::as_str)),
            };
            let said = value.unwrap_or("");
            match flag {
                "--most" => match said.parse::<f64>() {
                    Ok(d) if d > 0.0 && d.is_finite() => o.most = Some(d),
                    _ => return Err(format!("error: `--most` takes dollars, like `--most 0.50`, not `{said}`")),
                },
                "--grant" => match value.map(crate::manifest::capabilities) {
                    Some(Ok(list)) => o.granted.extend(list),
                    Some(Err(why)) => return Err(format!("error: `--grant`: {why}")),
                    None => return Err("error: `--grant` needs a capability, like `--grant Net`".into()),
                },
                "--format" => match said {
                    "json" => o.json = true,
                    "text" => o.json = false,
                    _ => return Err(format!("error: `--format` takes `text` or `json`, not `{said}`")),
                },
                "--timeout" => match said.parse::<f64>() {
                    Ok(s) if s > 0.0 && s <= 86_400.0 => o.limit = Some(Duration::from_secs_f64(s)),
                    _ => return Err(format!("error: `--timeout` takes a number of seconds up to a day, like `--timeout 30`, not `{said}`")),
                },
                "--model" => match crate::services::model_flag(said) {
                    Ok(model) => o.models.push(model),
                    Err(why) => return Err(format!("error: `--model`: {why}")),
                },
                _ => return Err(format!("error: unknown option `{arg}`. Usage: {USAGE}")),
            }
            if !arg.contains('=') {
                i += 1;
            }
        }
        if o.live.is_none() && (o.yes || o.most.is_some()) {
            return Err(format!(
                "error: `{}` goes with `--live`: without it nothing is asked, and nothing costs anything",
                if o.yes { "--yes" } else { "--most" }
            ));
        }
        Ok(o)
    }

    /// What the runner is told: to answer from the recordings, or, `now`, to ask.
    pub fn asking(&self, now: bool) -> Asking {
        Asking {
            record: self.live.filter(|_| now),
            models: self.models.clone(),
            evals: Some(Evals {
                most: self.most.filter(|_| now),
                paid: 0.0,
            }),
        }
    }
}

/// The dollars that `results` count for against `--most`: a question whose cost nobody knows,
/// as one that was out when a run was stopped, for the most it could be.
pub(crate) fn paid(results: &[(String, FileResult)]) -> f64 {
    let evals = results.iter().flat_map(|(_, r)| match r {
        FileResult::Evaluated(evals) => &evals[..],
        _ => &[],
    });
    evals.flat_map(|e| &e.paid).map(|p| p.held).sum::<f64>() + 0.0
}

/// What `cairn eval --live` would do, said before it does, from what a run on the recordings
/// came to: none if there is nothing to ask, and an error if it can't be asked. `set` says
/// whether an environment variable is there to be read.
pub fn plan(
    results: &[(String, FileResult)],
    record: Record,
    most: Option<f64>,
    set: &dyn Fn(&str) -> bool,
) -> Result<Option<String>, String> {
    let evals: Vec<&EvalResult> = results
        .iter()
        .filter_map(|(_, r)| match r {
            FileResult::Evaluated(evals) => Some(evals),
            _ => None,
        })
        .flatten()
        .collect();
    // How many runs of a row have a question with no answer.
    let lacks = |c: &Case| c.runs.iter().filter(|r| r.ended == Ended::Unasked).count();
    let asked: Vec<&EvalResult> = evals
        .into_iter()
        .filter(|e| {
            e.cases.iter().any(|c| lacks(c) > 0) || (record == Record::All && !e.known.is_empty())
        })
        .collect();
    if asked.is_empty() || broken(results) {
        return Ok(None);
    }
    if let Some(e) = asked.iter().find(|e| e.models.is_empty()) {
        return Err(format!(
            "error: the eval `{}` asks a model, and this run names none\nhelp: name one: `--model \"fast=anthropic/claude-haiku-5-5 key ANTHROPIC_API_KEY\"`, or in a project, `[llm.fast]` in `cairn.toml`",
            testing::one_line(&e.name)
        ));
    }
    let mut text = String::from("This asks the model, and costs what its questions do.\n");
    // Each model, for how many runs of the program, and whether one is known to ask it.
    let mut models: Vec<(&Model, u64, bool)> = Vec::new();
    let mut last = (0usize, 0.0, 0.0, true);
    for e in &asked {
        let all = e.cases.len() * e.runs as usize;
        let lacking = e.cases.iter().map(lacks).sum::<usize>();
        let some = record == Record::Missing && lacking < all;
        let times = if some { lacking } else { all } as u64;
        let rows = e.cases.iter().filter(|c| !some || lacks(c) > 0).count();
        text.push_str(&format!(
            "  {}: {}{}{}\n",
            testing::one_line(&e.name),
            if some && rows < e.cases.len() {
                format!("{rows} of ")
            } else {
                String::new()
            },
            count(e.cases.len(), "row"),
            match e.runs {
                1 => String::new(),
                _ if some => format!(", {} in all", count(lacking, "run")),
                runs => format!(", {runs} times each"),
            }
        ));
        for m in &e.models {
            let known = e.known.contains(&m.name);
            match models.iter_mut().find(|(have, ..)| *have == m) {
                Some((_, n, was)) => {
                    *n += times;
                    *was |= known;
                }
                None => models.push((m, times, known)),
            }
        }
        for a in e.answers().filter(|a| a.from.is_some()) {
            last.0 += 1;
            last.1 += a.tokens;
            last.2 += a.cost.unwrap_or(0.0);
            last.3 &= a.cost.is_some();
        }
    }
    let mut dear = Some(0.0);
    for (m, times, known) in &models {
        // One that nothing here has asked yet may still be, by what another answers. Where it
        // can't be, that is no reason to ask nothing.
        let unset_key = m.key.as_deref().filter(|key| !set(key));
        let unpriced = most.is_some() && m.price.is_none();
        match (known, unset_key) {
            (true, Some(key)) => return Err(unset(key, &m.name)),
            (false, Some(key)) => {
                text.push_str(&format!("  `{}` isn't asked: `{key}` isn't set\n", m.name));
                continue;
            }
            (false, None) if unpriced => {
                text.push_str(&format!(
                    "  `{}` isn't asked: it has no `price` to hold to `--most`\n",
                    m.name
                ));
                continue;
            }
            _ => {}
        }
        text.push_str(&format!(
            "  `{}` ({}/{}): at most {} and {} tokens, its limits for each time{}\n",
            m.name,
            m.provider,
            m.model,
            count((times * m.calls as u64) as usize, "call"),
            times * m.tokens,
            if *known { "" } else { ", if a row asks it" }
        ));
        let dearest = m.price.map(|p| {
            let kinds = [Some(p.input), Some(p.output), p.cache_read, p.cache_write];
            kinds.into_iter().flatten().fold(0.0, f64::max)
        });
        dear = match (dear, dearest) {
            (Some(sum), Some(d)) => Some(sum + d * (times * m.tokens) as f64 / 1e6),
            _ => None,
        };
        if unpriced {
            return Err(format!(
                "error: `--most` is in dollars, and `{}` has no `price`\nhelp: in `cairn.toml`, under `[llm.{}]`: `price = {{ in = 1.00, out = 5.00 }}`, what a million tokens cost",
                m.name, m.name
            ));
        }
    }
    if last.0 > 0 {
        text.push_str(&format!(
            "The answers there are took {} and {} tokens{}.\n",
            count(last.0, "call"),
            last.1,
            if last.3 && last.2 > 0.0 {
                format!(", {}", dollars(last.2))
            } else {
                String::new()
            }
        ));
    }
    text.push_str(&match (most, dear) {
        (Some(most), Some(dear)) if most < dear => {
            format!("It stops before it has cost more than {}.\n", dollars(most))
        }
        (_, Some(dear)) => format!(
            "At the prices given here it can't cost more than {}. `--most 0.50` would hold it to fifty cents.\n",
            dollars(dear)
        ),
        (_, None) => "What it can cost isn't known here: `cairn.toml` gives a model no `price`.\n"
            .to_string(),
    });
    Ok(Some(text))
}

/// What is said where `plan` gives none.
pub fn nothing(results: &[(String, FileResult)], record: Record) -> &'static str {
    if broken(results) {
        "Nothing was asked, since not everything here builds.\n"
    } else if results.iter().any(|(_, r)| matches!(r, FileResult::Evaluated(es) if es.iter().any(|e| e.status() == Status::Unmeasured))) {
        "Nothing was asked. What stopped each row is below.\n"
    } else if record == Record::Missing {
        "Nothing to ask: each question has its answer, or no eval asks a model. `cairn eval --live=all` asks everything again.\n"
    } else {
        "Nothing to ask: no eval asks a model.\n"
    }
}

/// Whether a file doesn't build: what is wrong with it comes before what a model says.
fn broken(results: &[(String, FileResult)]) -> bool {
    results
        .iter()
        .any(|(_, r)| matches!(r, FileResult::Broken(_)))
}
/// What is said where nobody can be asked whether to go on.
pub const NOBODY: &str = "There is nobody here to ask: `--yes` says to go on.\n";

/// What to say of a key that isn't set, before anything is asked.
fn unset(key: &str, model: &str) -> String {
    format!("error: `{key}` isn't set where this command runs, and the model `{model}` is asked with it\nhelp: `export {key}=...` first (in PowerShell, `$env:{key} = \"...\"`)")
}

/// The evals of a program that can't be told apart: two of one name with one recording, each of
/// whose answers would be taken for the other's.
pub(crate) fn alike(tests: &[TestInfo]) -> Option<(&TestInfo, &TestInfo)> {
    let evals = || tests.iter().filter(|t| t.eval.is_some());
    evals().enumerate().find_map(|(i, b)| {
        let a = evals()
            .take(i)
            .find(|a| a.name == b.name && a.replay == b.replay)?;
        Some((a, b))
    })
}

/// What is said of them. `other` is the first one's file, where it isn't the second's.
pub(crate) fn said_alike(b: &TestInfo, line: usize, other: Option<&str>) -> String {
    format!(
        "error: line {line}: {} already has an eval named `{}`, and both would keep their answers in {}, where neither could tell its own\nhelp: give one another name, or a recording of its own: `[Replay(\"...\")]`\n",
        other.unwrap_or("this file"),
        testing::one_line(&b.name),
        b.replay.as_deref().unwrap_or("one file"),
    )
}

/// The report of a run over `files` files, as text or as JSON, and whether it passed: every
/// eval that ran could be measured and is no lower than its `[Pass]`, and every file built.
pub fn report(
    results: &[(String, FileResult)],
    files: usize,
    json: bool,
    live: bool,
) -> (String, bool) {
    let broken = results
        .iter()
        .filter(|(_, r)| matches!(r, FileResult::Broken(_) | FileResult::Skipped(_)))
        .count();
    let evals: Vec<&EvalResult> = results
        .iter()
        .filter_map(|(_, r)| match r {
            FileResult::Evaluated(evals) => Some(evals),
            _ => None,
        })
        .flatten()
        .collect();
    let of = |s: Status| evals.iter().filter(|e| e.status() == s).count();
    let (passed, not_run) = (of(Status::Passed), of(Status::NotRun));
    let failed = evals.len() - passed - not_run;
    let success = failed == 0 && broken == 0;
    if json {
        let counts = [passed, failed, broken, not_run];
        return (json_report(results, live, counts), success);
    }
    let mut out = String::new();
    let from = |model: bool| {
        evals
            .iter()
            .flat_map(|e| e.answers())
            .any(|a| a.from.is_some() == model)
    };
    let given = |now: bool| {
        let mut answers = evals.iter().flat_map(|e| e.answers());
        answers.any(|a| a.from.is_some() && a.now == now)
    };
    out.push_str(match (live, from(true), from(false)) {
        (true, ..) if !given(true) => "No model gave an answer now: this measures nothing of it.\n\n",
        (true, ..) if given(false) => "On answers the model gave now, and those recorded before: `cairn eval --live=all` asks for all of them.\n\n",
        (true, ..) => "On answers the model gave now: this measures the model and the program together.\n\n",
        (_, true, _) => "On recorded answers: this measures the program, not the model. `cairn eval --live=all` asks it again.\n\n",
        (_, _, true) => "On answers a person wrote: this measures the program, not a model.\n\n",
        _ => "",
    });
    for (path, result) in results {
        match result {
            FileResult::Broken(messages) => {
                out.push_str(&format!("{path}\n  FAIL  (doesn't build)\n"));
                for line in messages.lines() {
                    out.push_str(&format!("        {line}\n"));
                }
            }
            FileResult::Skipped(what) => {
                out.push_str(&format!("{path}\n  skip  not compiled yet: {what}\n"));
            }
            FileResult::Evaluated(evals) => {
                out.push_str(&format!("{path}\n"));
                evals.iter().for_each(|e| said(e, &mut out));
            }
            _ => {}
        }
    }
    let unused = testing::unused_lines(results);
    for (file, lines) in &unused {
        let list: Vec<String> = lines.iter().map(|n| n.to_string()).collect();
        out.push_str(&format!(
            "note: no eval asks for {} {} of {file}\n",
            if lines.len() == 1 { "line" } else { "lines" },
            list.join(", ")
        ));
    }
    if live {
        let paid: Vec<&Paid> = evals.iter().flat_map(|e| &e.paid).collect();
        let known: f64 = paid.iter().filter_map(|p| p.cost).sum::<f64>() + 0.0;
        out.push_str(&format!(
            "Asked: {} and {} tokens{}. Kept: {}.\n",
            count(paid.len(), "call"),
            paid.iter().map(|p| p.tokens).sum::<f64>() + 0.0,
            if paid.iter().any(|p| p.cost.is_some()) {
                format!(", {}", dollars(known))
            } else {
                String::new()
            },
            count(paid.iter().filter(|p| p.kept).count(), "answer")
        ));
        // What isn't in that, and, with `--most`, what it counts for there.
        let mut also = |some: Vec<&&Paid>, does: &str| {
            if some.is_empty() {
                return;
            }
            let most: f64 = some.iter().map(|p| p.held - p.cost.unwrap_or(0.0)).sum();
            let most = if most > 0.0 {
                format!(", {} at most", dollars(most))
            } else {
                String::new()
            };
            out.push_str(&format!("{} {does}{most}.\n", count(some.len(), "call")));
        };
        let (done, out_then): (Vec<&&Paid>, Vec<&&Paid>) = paid.iter().partition(|p| p.done);
        also(
            done.into_iter().filter(|p| !p.whole).collect(),
            "may have cost more than that: a try that failed, or an answer that didn't say what it took",
        );
        also(
            out_then,
            "had no answer yet when this was stopped, and may be paid for all the same",
        );
    }
    let mut extra = String::new();
    if broken > 0 {
        extra.push_str(&format!(
            " {} {} build.",
            count(broken, "file"),
            if broken == 1 { "doesn't" } else { "don't" }
        ));
    }
    if not_run > 0 {
        extra.push_str(&format!(" {} not run.", count(not_run, "eval")));
    }
    out.push_str(&match (passed + failed, failed) {
        (0, _) => format!("No evals ran in {}.{extra}\n", count(files, "file")),
        (n, 0) => format!("{}: all passed.{extra}\n", count(n, "eval")),
        (n, _) => format!(
            "{}: {passed} passed, {failed} failed.{extra}\n",
            count(n, "eval")
        ),
    });
    (out, success)
}

/// One eval, in the text report.
fn said(e: &EvalResult, out: &mut String) {
    let name = testing::one_line(&e.name);
    let status = e.status();
    if let Some(needs) = &e.not_run {
        out.push_str(&format!(
            "  skip  {name}: allows itself {}, which this run doesn't grant\n",
            testing::listed(&testing::names(needs))
        ));
        return;
    }
    let word = if status == Status::Passed {
        "ok  "
    } else {
        "FAIL"
    };
    if let Some(why) = &e.broken {
        out.push_str(&format!("  FAIL  {name}\n"));
        why.lines()
            .for_each(|l| out.push_str(&format!("        {l}\n")));
        return;
    }
    let rows = e.cases.len();
    let measured = e.worths().len();
    out.push_str(&format!("  {word}  {name}: "));
    match e.score() {
        None => out.push_str(&format!("not measured, over {}\n", count(rows, "row"))),
        Some(score) => {
            let (low, high) = likely(score, measured);
            let over = if measured < rows {
                format!("{measured} of {}", count(rows, "row"))
            } else {
                count(rows, "row")
            };
            let runs = if e.runs > 1 {
                format!(", {} times each", e.runs)
            } else {
                String::new()
            };
            out.push_str(&format!(
                "{}, likely {low:.2} to {high:.2}, over {over}{runs}",
                shown(score, e.min)
            ));
            out.push_str(&match (e.min, status) {
                (Some(min), Status::Failed) => {
                    format!(". It has to be at least {}", shown(min, None))
                }
                (None, _) => " (no `[Pass]`, so none is too low)".into(),
                _ => String::new(),
            });
            out.push('\n');
        }
    }
    if e.runs > 1 && measured > 0 {
        out.push_str(&format!(
            "        right every time: {} of {}\n",
            e.always(),
            count(measured, "row")
        ));
    }
    let names = e.by_name();
    if names.len() > 1 {
        let wide = names
            .iter()
            .map(|(n, _)| testing::one_line(n).chars().count());
        let wide = wide.max().unwrap_or(0);
        for (name, score) in &names {
            let name = testing::one_line(name);
            let gap = " ".repeat(wide - name.chars().count());
            out.push_str(&format!("          {name}{gap}  {}\n", shown(*score, None)));
        }
    }
    // The rows with no answer first, since the average doesn't hold them.
    let mut lost: Vec<&Case> = e
        .cases
        .iter()
        .filter(|c| c.worth().is_none_or(|w| w < 1.0))
        .collect();
    lost.sort_by(|a, b| {
        let worth = |c: &Case| c.worth().unwrap_or(-1.0);
        worth(a).total_cmp(&worth(b)).then(a.line.cmp(&b.line))
    });
    // Those with no answer mostly say one thing, so fewer of them are enough.
    let listed = match status {
        Status::Unmeasured => UNMEASURED,
        _ => LISTED,
    };
    let mut help: Vec<String> = Vec::new();
    for case in lost.iter().take(listed) {
        let worth = case.worth().map_or("no answer".into(), |w| shown(w, None));
        let notes = case.notes().join("; ");
        // What to do about it is the same for each: said once, after them.
        let (does, lines): (Vec<&str>, Vec<&str>) =
            notes.lines().partition(|l| l.starts_with("help: "));
        for line in does {
            if !help.iter().any(|h| h == line) {
                help.push(line.to_string());
            }
        }
        let mut lines = lines.into_iter();
        out.push_str(&format!(
            "        {}:{}  {worth}  {}\n",
            case.file,
            case.line,
            lines.next().unwrap_or_default()
        ));
        lines.for_each(|l| out.push_str(&format!("            {l}\n")));
    }
    if lost.len() > listed {
        out.push_str(&format!(
            "        and {} (`--format json` lists every one)\n",
            count(lost.len() - listed, "more row")
        ));
    }
    help.iter()
        .for_each(|h| out.push_str(&format!("        {h}\n")));
    for (graded, did) in [(false, "answered"), (true, "graded")] {
        for (who, days) in e.answered(graded) {
            out.push_str(&format!("        {did} by {who}"));
            match &days[..] {
                [] => {}
                [day] => out.push_str(&format!(" on {day}")),
                [first, .., last] => out.push_str(&format!(" from {first} to {last}")),
            }
            out.push('\n');
        }
    }
    if let Some(c) = e.change().filter(|c| c.worse + c.better > 0) {
        let over = if c.rows < rows {
            format!(" over the {} it had", count(c.rows, "row"))
        } else {
            String::new()
        };
        out.push_str(&format!(
            "        it was {} when it was last recorded{over}: {} got worse, {} better. {}\n",
            shown(c.was, None),
            count(c.worse, "row"),
            c.better,
            match c.verdict() {
                "worse" => "It got worse",
                "better" => "It got better",
                _ => "That could be chance",
            }
        ));
    }
}

/// As `cairn test`'s: how many passed, failed and weren't run, how many files don't build, and
/// each file with its evals, or with why it has none.
fn json_report(
    results: &[(String, FileResult)],
    live: bool,
    [passed, failed, broken, not_run]: [usize; 4],
) -> String {
    let number = |v: Option<f64>| {
        v.map_or("null".into(), |v| {
            format!("{}", (v * 1e6).round() / 1e6 + 0.0)
        })
    };
    let strings = |all: &[String]| {
        let all: Vec<String> = all.iter().map(|s| json_str(s)).collect();
        format!("[{}]", all.join(","))
    };
    let mut files = Vec::new();
    for (path, result) in results {
        let mut evals = Vec::new();
        let (list, error): (&[EvalResult], String) = match result {
            FileResult::Broken(why) => (&[], format!(",\"error\":{}", json_str(why.trim_end()))),
            FileResult::Skipped(what) => (&[], format!(",\"skipped\":{}", json_str(what))),
            FileResult::Evaluated(list) => (list, String::new()),
            _ => continue,
        };
        for e in list {
            let status = match e.status() {
                Status::Passed => "passed",
                Status::Failed => "failed",
                Status::Unmeasured => "notMeasured",
                Status::Broken => "broken",
                Status::NotRun => "notRun",
            };
            let mut f = vec![
                format!("\"name\":{}", json_str(&e.name)),
                format!("\"line\":{}", e.line),
                format!("\"status\":\"{status}\""),
            ];
            if let Some(needs) = &e.not_run {
                f.push(format!("\"needs\":{}", strings(&testing::names(needs))));
            } else if let Some(why) = &e.broken {
                f.push(format!("\"error\":{}", json_str(why.trim_end())));
            } else {
                let score = e.score();
                let range = score.map(|s| likely(s, e.worths().len()));
                f.push(format!("\"score\":{}", number(score)));
                f.push(format!("\"low\":{}", number(range.map(|r| r.0))));
                f.push(format!("\"high\":{}", number(range.map(|r| r.1))));
                f.push(format!("\"min\":{}", number(e.min)));
                f.push(format!("\"rows\":{}", e.cases.len()));
                f.push(format!("\"measured\":{}", e.worths().len()));
                f.push(format!("\"runs\":{}", e.runs));
                f.push(format!("\"everyTime\":{}", e.always()));
                let names: Vec<String> = e
                    .by_name()
                    .iter()
                    .map(|(n, s)| {
                        format!(
                            "{{\"name\":{},\"score\":{}}}",
                            json_str(n),
                            number(Some(*s))
                        )
                    })
                    .collect();
                f.push(format!("\"scores\":[{}]", names.join(",")));
                for (graded, key) in [(false, "answered"), (true, "graded")] {
                    let who: Vec<String> = e
                        .answered(graded)
                        .iter()
                        .map(|(who, days)| {
                            format!("{{\"by\":{},\"on\":{}}}", json_str(who), strings(days))
                        })
                        .collect();
                    f.push(format!("\"{key}\":[{}]", who.join(",")));
                }
                f.push(format!("\"recording\":{}", json_str(&e.recording)));
                if let Some(c) = e.change() {
                    f.push(format!(
                        "\"change\":{{\"was\":{},\"rows\":{},\"worse\":{},\"better\":{},\"chance\":{},\"verdict\":\"{}\"}}",
                        number(Some(c.was)), c.rows, c.worse, c.better, number(Some(c.chance)), c.verdict()
                    ));
                }
                let cases: Vec<String> = e
                    .cases
                    .iter()
                    .map(|c| {
                        let printed: String = c.runs.iter().map(|r| r.printed.as_str()).collect();
                        format!(
                            "{{\"file\":{},\"line\":{},\"score\":{},\"was\":{},\"notes\":{}{}}}",
                            json_str(&c.file),
                            c.line,
                            number(c.worth()),
                            number(c.was),
                            strings(&c.notes()),
                            if printed.is_empty() {
                                String::new()
                            } else {
                                format!(",\"output\":{}", json_str(&printed))
                            }
                        )
                    })
                    .collect();
                f.push(format!("\"cases\":[{}]", cases.join(",")));
            }
            evals.push(format!("{{{}}}", f.join(",")));
        }
        files.push(format!(
            "{{\"file\":{}{error},\"evals\":[{}]}}",
            json_str(path),
            evals.join(",")
        ));
    }
    format!(
        "{{\"measures\":\"{}\",\"passed\":{passed},\"failed\":{failed},\"broken\":{broken},\"notRun\":{not_run},\"files\":[{}]}}\n",
        if live { "model" } else { "program" },
        files.join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The report tells a judge's answer from the others by what it was told, and so does every
    /// recording.
    #[test]
    fn a_judge_is_known_by_its_words() {
        let words = include_str!("evals.mjs")
            .lines()
            .find_map(|l| l.strip_prefix("const EVAL_JUDGE = "))
            .and_then(|l| l.strip_suffix(';'))
            .expect("the judge's words");
        assert!(include_str!("std/evals.crn").contains(&format!("system: {words},")));
    }

    #[test]
    fn a_change_is_held_to_what_chance_alone_would_do() {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 5e-4, "{a} {b}");
        // By hand: 2 × (1 + 6) / 64, and 2 / 64.
        near(sign_test(5, 1), 0.21875);
        near(sign_test(1, 5), 0.21875);
        near(sign_test(6, 0), 0.03125);
        near(sign_test(0, 0), 1.0);
        near(sign_test(3, 3), 1.0);
        assert!(sign_test(5000, 1000) < 1e-9);
    }

    #[test]
    fn an_average_has_the_range_wilson_gives_it() {
        // 47 of 50, and the ends, where the usual range would say it is sure.
        let near = |(a, b): (f64, f64), c: f64, d: f64| {
            assert!((a - c).abs() < 5e-4 && (b - d).abs() < 5e-4, "{a} {b}")
        };
        near(likely(0.94, 50), 0.8378, 0.9794);
        near(likely(1.0, 10), 0.7225, 1.0);
        near(likely(0.0, 10), 0.0, 0.2775);
    }

    #[test]
    fn a_score_never_reads_as_one_it_isnt() {
        assert_eq!(shown(1.0, None), "1.00");
        assert_eq!(shown(0.9971, None), "0.997");
        assert_eq!(shown(0.8996, Some(0.9)), "0.8996");
        assert_eq!(shown(0.9, Some(0.9)), "0.90");
        assert_eq!(shown(0.0002, None), "0.0002");
    }

    #[test]
    fn an_evals_recording_is_called_what_it_is() {
        assert_eq!(recording("routing"), "recordings/routing.jsonl");
        assert_eq!(
            recording("Explanations are polite!"),
            "recordings/explanations-are-polite.jsonl"
        );
        assert_eq!(recording("品質"), "recordings/eval.jsonl");
        assert_eq!(recording("../../etc"), "recordings/etc.jsonl");
    }
}
