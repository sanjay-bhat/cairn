//! A model's answers in a test (decision 0115): a test with `[Replay("recordings/x.jsonl")]`
//! is answered from that file, and `cairn test --record` asks for what the file lacks. The
//! work is `recordings.mjs`'s, which the runner of such tests has in it; this is what it is
//! told, and what it says back.

use crate::codegen::TestInfo;
use crate::diag::json_str;
use crate::services::{Model, CALLS, TOKENS};

/// What `cairn test --record` asks for: what the recordings lack, or every question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Record {
    Missing,
    All,
}

/// `--record`'s value: none, or `all`.
pub fn record_flag(value: Option<&str>) -> Result<Record, String> {
    match value {
        None => Ok(Record::Missing),
        Some("all") => Ok(Record::All),
        Some(other) => Err(format!(
            "error: `--record` asks for what the recordings lack, and `--record=all` for every answer again, not `{other}`"
        )),
    }
}

/// What the command says of models and recordings: nothing, unless a person typed it.
#[derive(Clone, Debug, Default)]
pub struct Asking {
    pub record: Option<Record>,
    /// `--model`, each as it was given. One named here wins over the project's.
    pub models: Vec<Model>,
    /// The evals are run, and not the tests (decision 0134).
    pub evals: Option<Evals>,
}

/// What `cairn eval` was told of a run that asks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Evals {
    /// `--most 0.50`: the dollars it may cost.
    pub most: Option<f64>,
    /// Those that the runs before this one, of the same command, have cost.
    pub paid: f64,
}

impl Asking {
    /// What the next run is told, after `results`: `--most` is for all that a command asks,
    /// and each project has a run of its own.
    pub fn after(&self, results: &[(String, crate::testing::FileResult)]) -> Asking {
        let mut next = self.clone();
        if let Some(evals) = &mut next.evals {
            evals.paid = crate::evals::paid(results);
        }
        next
    }

    /// The tests this run runs, and the others.
    pub fn chosen(&self, tests: Vec<TestInfo>) -> (Vec<TestInfo>, Vec<TestInfo>) {
        tests
            .into_iter()
            .partition(|t| t.eval.is_some() == self.evals.is_some())
    }
}

/// What the runner of one module of tests is told of recordings.
#[derive(Clone, Debug, Default)]
pub struct Asks {
    /// The folder a recording's name starts from, from where the command runs: the project's,
    /// or that of a file that is no project's. Empty is this one.
    pub root: String,
    pub models: Vec<Model>,
    pub record: Option<Record>,
    /// The recordings that tests left out of this run name too: what no test of this run
    /// asked in them, one of those may.
    pub partial: Vec<String>,
    /// The project's secrets, each with where it may go.
    pub secrets: Vec<(String, String)>,
    /// Where a request may be sent to be recorded (decision 0152): each `Net(...)` that a run
    /// of the program is granted, or this command.
    pub reach: Vec<String>,
    /// The settings that a test with a recording may read: each `Env(...)` this command grants.
    pub settings: Vec<String>,
    /// The dollars it may cost, where that was said, and those that are gone.
    pub most: Option<f64>,
    pub paid: f64,
}

impl Asks {
    pub fn new(root: &str, asking: &Asking, models: &[Model]) -> Asks {
        // The command's own come after the project's.
        let mut all: Vec<Model> = models.to_vec();
        for given in &asking.models {
            all.retain(|m| m.name != given.name);
            all.push(given.clone());
        }
        Asks {
            root: root.to_string(),
            models: all,
            record: asking.record,
            partial: Vec::new(),
            secrets: Vec::new(),
            reach: Vec::new(),
            settings: Vec::new(),
            most: asking.evals.and_then(|e| e.most),
            paid: asking.evals.map_or(0.0, |e| e.paid),
        }
    }

    /// Adds what of a run's `grants` says where a request may go.
    pub fn reach(&mut self, grants: &[String]) {
        let net = grants.iter().filter(|g| g.split('(').next() == Some("Net"));
        self.reach.extend(net.cloned());
    }

    /// Takes what this command grants its tests: the same, and the settings they may read.
    pub fn given(&mut self, grants: &[String]) {
        self.reach(grants);
        let env = grants.iter().filter(|g| g.starts_with("Env("));
        self.settings.extend(env.cloned());
    }

    /// What every key the project has is called: its models' and its secrets'.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        let models = self.models.iter().filter_map(|m| m.key.as_deref());
        models.chain(self.secrets.iter().map(|(name, _)| name.as_str()))
    }

    /// Where its files are, and how their names start.
    pub fn place(&self) -> String {
        let shown = match self.root.trim_end_matches('/') {
            "" | "." if !self.root.starts_with('/') => String::new(),
            root => format!("{}/", root.replace('\\', "/")),
        };
        format!(
            "{{ root: {}, shown: {} }}",
            json_str(&self.root),
            json_str(&shown)
        )
    }

    /// `null`, or what `recordings.mjs` is given.
    pub fn js(&self) -> String {
        let models: Vec<String> = self
            .models
            .iter()
            .map(|m| {
                let mut out = format!(
                    "{}: {{ provider: {}, model: {}",
                    json_str(&m.name),
                    json_str(&m.provider),
                    json_str(&m.model)
                );
                for (what, value) in [("key", &m.key), ("url", &m.url)] {
                    if let Some(value) = value {
                        out.push_str(&format!(", {what}: {}", json_str(value)));
                    }
                }
                if let Some(p) = &m.price {
                    out.push_str(&format!(", price: {{ in: {}, out: {}", p.input, p.output));
                    for (what, dollars) in
                        [("cacheRead", p.cache_read), ("cacheWrite", p.cache_write)]
                    {
                        if let Some(dollars) = dollars {
                            out.push_str(&format!(", {what}: {dollars}"));
                        }
                    }
                    out.push_str(" }");
                }
                out + &format!(", calls: {}, tokens: {} }}", m.calls, m.tokens)
            })
            .collect();
        let partial: Vec<String> = self.partial.iter().map(|p| json_str(p)).collect();
        let reach: Vec<String> = self.reach.iter().map(|g| json_str(g)).collect();
        let settings: Vec<String> = self.settings.iter().map(|g| json_str(g)).collect();
        let secrets = (self.secrets.iter())
            .map(|(name, to)| format!("{}: {}", json_str(name), json_str(to)))
            .collect::<Vec<_>>();
        format!(
            "{{ ...{}, models: {{ {} }}, defaults: {{ calls: {CALLS}, tokens: {TOKENS} }}, partial: [{}], most: {}, paid: {}, reach: {{ grant: [{}], settings: [{}], secrets: {{ {} }} }}, record: {} }}",
            self.place(),
            models.join(", "),
            partial.join(", "),
            self.most.map_or("null".into(), |d| d.to_string()),
            self.paid,
            reach.join(", "),
            settings.join(", "),
            secrets.join(", "),
            match self.record {
                None => "null",
                Some(Record::Missing) => "\"missing\"",
                Some(Record::All) => "\"all\"",
            }
        )
    }
}

/// Whether the test's web requests are answered from its recording (decision 0152): it names
/// one, and doesn't ask for the network itself, which `[Allow(Net)]` does.
pub fn has_requests(t: &TestInfo) -> bool {
    let net = |c: &String| c == "Net";
    t.replay.is_some() && t.eval.is_none() && !t.allows.iter().any(net)
}

/// `recordings.mjs` as the runner has it, and what it is told; nothing of it for tests that
/// name no recording.
pub fn in_runner(tests: &[TestInfo], asks: &Asks) -> (String, String) {
    if tests
        .iter()
        .all(|t| t.replay.is_none() && t.hostile.is_none())
    {
        return (String::new(), "null".into());
    }
    (
        include_str!("recordings.mjs").to_string(),
        format!("recordings({})", asks.js()),
    )
}

/// Whether the run writes to the command's standard error, for `recordings.mjs`'s `tell`.
pub fn tells(tests: &[TestInfo], asks: &Asks) -> bool {
    asks.record.is_some() && tests.iter().any(|t| t.replay.is_some())
}

/// The recordings with lines no test asked for, from the runner's rows after the tests' own:
/// each file as it is shown, and its lines.
pub fn unused(rows: &[Vec<String>]) -> Vec<(String, Vec<usize>)> {
    rows.iter()
        .filter(|r| r.first().is_some_and(|f| f == "unused"))
        .filter_map(|r| {
            let lines = r.get(2)?.split(',').filter_map(|n| n.parse().ok());
            Some((r.get(1)?.clone(), lines.collect()))
        })
        .collect()
}
