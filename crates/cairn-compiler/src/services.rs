//! What `cairn.toml` says of the project's database and of the models it asks (decisions
//! 0113 and 0114): `[database]`, and one `[llm.<name>]` for each model. A program names
//! neither a file nor a key: it opens "the database", and asks "fast".

/// `[database]`: the project's one database.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Database {
    /// Its file, from the project's folder: `data/shop.db`.
    pub file: String,
    /// How long one statement may run (decision 0123), if the project says.
    pub seconds: Option<u32>,
}

/// `[llm.<name>]`: one model, by the name programs ask it by.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub name: String,
    /// `anthropic` or `openai`: which way of asking its address speaks.
    pub provider: String,
    pub model: String,
    /// The environment variable that holds the key. None only for a model on this machine.
    pub key: Option<String>,
    /// Where it is asked, if not at its provider.
    pub url: Option<String>,
    /// The most calls and tokens a run may spend on it.
    pub calls: u32,
    pub tokens: u64,
    /// Whether both begin again each day, at midnight, UTC (decision 0140).
    pub daily: bool,
    /// What a million of its tokens cost, in dollars, if the project says (decision 0133).
    pub price: Option<Price>,
}

/// Dollars for a million tokens of each kind a provider charges apart: the input, the output,
/// and the part of the input it read from its cache or wrote there. Cairn ships none, since
/// they change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Price {
    pub input: f64,
    pub output: f64,
    pub cache_read: Option<f64>,
    pub cache_write: Option<f64>,
}

/// What a model may spend when `cairn.toml` says nothing: enough to try it, and not enough
/// for a loop to cost real money.
pub const CALLS: u32 = 50;
pub const TOKENS: u64 = 200_000;

pub const DATABASE_KEYS: &[&str] = &["dialect", "file", "seconds"];
pub const MODEL_KEYS: &[&str] = &["model", "key", "url", "calls", "tokens", "every", "price"];

/// The name in `llm.fast`, if `table` is a model's.
pub fn model_of(table: &str) -> Option<&str> {
    table.strip_prefix("llm.")
}

/// Whether `name` can be a model's: what a grant (`Llm(fast)`) and a table can both hold.
pub fn model_name(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn text(value: &str) -> Option<&str> {
    value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .filter(|v| !v.contains(['"', '\\']) && !v.chars().any(char::is_control))
}

/// A whole number as TOML writes one, `500_000` among them.
fn number(value: &str) -> Option<u64> {
    let plain = !value.starts_with('_') && !value.ends_with('_') && !value.contains("__");
    let digits: String = value.chars().filter(|c| *c != '_').collect();
    (plain && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}

/// `in = 1.00, out = 5.00`: a price's parts, in any order, each once, as TOML's table has them
/// between its braces and `--model` with nothing between.
fn price(parts: &str) -> Option<Price> {
    let mut found = [None; 4];
    for part in parts.split(',') {
        let (kind, dollars) = part.split_once('=')?;
        let at = ["in", "out", "cacheRead", "cacheWrite"]
            .iter()
            .position(|k| *k == kind.trim())?;
        let dollars = dollars.trim();
        let (whole, rest) = dollars.split_once('.').unwrap_or((dollars, "0"));
        let digits = |s: &str| (1..=9).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
        if !digits(whole) || !digits(rest) || found[at].is_some() {
            return None;
        }
        found[at] = dollars.parse::<f64>().ok();
    }
    let [input, output, cache_read, cache_write] = found;
    Some(Price {
        input: input?,
        output: output?,
        cache_read,
        cache_write,
    })
}

/// Whether `file` is a place in the project and nowhere else. What it is a link to, the
/// host looks at when it opens it.
fn in_project(file: &str) -> bool {
    !file.is_empty()
        && file.len() <= 200
        && !file.starts_with('/')
        && !file.ends_with('/')
        && !file.contains(['\\', ':', '?', '#', '*'])
        && file
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// One line of `[database]`.
pub fn database_line(d: &mut Database, key: &str, value: &str) -> Result<(), String> {
    match key {
        "dialect" => match text(value) {
            Some("sqlite") => Ok(()),
            Some("postgres" | "postgresql") => {
                Err("`dialect` in `[database]` is `\"sqlite\"`: Postgres isn't built yet".into())
            }
            _ => Err(format!(
                "`dialect` in `[database]` is `\"sqlite\"`, not `{value}`"
            )),
        },
        "seconds" => match number(value) {
            Some(n @ 1..=3600) => {
                d.seconds = Some(n as u32);
                Ok(())
            }
            _ => Err(format!(
                "`seconds` in `[database]` is how long one statement may run, a whole number from 1 to 3600, not `{value}`"
            )),
        },
        // Messages and `AGENTS.md` have the name between backticks, and one that ended them
        // early, or read unlike what it is, could say something else there. The rest are what
        // Windows has in no name.
        _ if value.contains(['`', '<', '>', '|'])
            || value.contains(|c| char::is_control(c) || crate::syntax::lexer::invisible(c)) =>
        {
            Err("`file` in `[database]` has a character it can't have: a backtick, `<`, `>`, `|`, or one that nobody can see".into())
        }
        _ => match text(value).filter(|f| in_project(f)) {
            Some(file) => {
                d.file = file.to_string();
                Ok(())
            }
            None => Err(format!(
                "`file` in `[database]` is a file in the project, from its folder, like `\"data/shop.db\"`, not `{value}`"
            )),
        },
    }
}

/// A model's table as it is read, a line at a time.
#[derive(Default)]
pub struct Said {
    model: Option<(String, String)>,
    key: Option<String>,
    url: Option<String>,
    calls: Option<u32>,
    tokens: Option<u64>,
    daily: bool,
    price: Option<Price>,
}

impl Said {
    /// One line of `[llm.<name>]`.
    pub fn line(&mut self, name: &str, key: &str, value: &str) -> Result<(), String> {
        let at = format!("`{key}` in `[llm.{name}]`");
        match key {
            "model" => {
                let Some((provider, model)) = text(value)
                    .and_then(|v| v.split_once('/'))
                    .filter(|(p, m)| !p.is_empty() && !m.is_empty() && m.len() <= 200)
                    // One word, as every provider's is: a command says it with others after
                    // it. In what providers name models with, and nothing that is a quote or a
                    // bracket somewhere.
                    .filter(|(_, m)| {
                        m.chars()
                            .all(|c| c.is_ascii_alphanumeric() || "._-:/@+~".contains(c))
                    })
                else {
                    return Err(format!(
                        "{at} is who is asked and which model, like `\"anthropic/claude-haiku-5-5\"`, in letters, digits and `. _ - : / @ + ~`, not `{value}`"
                    ));
                };
                if !["anthropic", "openai"].contains(&provider) {
                    return Err(format!(
                        "{at} starts with `anthropic/` or `openai/`, not `{provider}/`: a server that speaks OpenAI's Chat Completions is `openai/` with its own `url`"
                    ));
                }
                self.model = Some((provider.to_string(), model.to_string()));
            }
            "key" => {
                // The likeliest mistake is the key itself, so it isn't repeated.
                let named = text(value).filter(|v| {
                    v.len() <= 100
                        && v.starts_with(|c: char| c.is_ascii_uppercase() || c == '_')
                        && v.chars()
                            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
                });
                match named {
                    Some(v) => self.key = Some(v.to_string()),
                    None => {
                        return Err(format!(
                            "{at} is the name of the environment variable that holds the key, like `\"ANTHROPIC_API_KEY\"`, and never the key"
                        ))
                    }
                }
            }
            "url" => {
                let url = text(value).unwrap_or_default();
                if !address(url) {
                    return Err(format!(
                        "{at} is an `https://` address, or an `http://` one on this machine, with no name, password, `?` or `#` in it, not `{value}`"
                    ));
                }
                self.url = Some(url.trim_end_matches('/').to_string());
            }
            "calls" => match number(value) {
                Some(n) if (1..=1_000_000).contains(&n) => self.calls = Some(n as u32),
                _ => {
                    return Err(format!(
                        "{at} is the most calls one run may make, from 1 to 1000000, not `{value}`"
                    ))
                }
            },
            "every" => {
                if text(value) != Some("day") {
                    return Err(format!(
                        "{at} is how often its `calls` and `tokens` begin again, and can only be `\"day\"`, not `{value}`: without it they are for the whole run"
                    ));
                }
                self.daily = true;
            }
            "price" => {
                let parts = value.strip_prefix('{').and_then(|v| v.strip_suffix('}'));
                let Some(said) = parts.and_then(price) else {
                    return Err(format!(
                        "{at} is what a million tokens cost, in dollars, like `{{ in = 1.00, out = 5.00 }}`, with `cacheRead` and `cacheWrite` where those are charged apart, not `{value}`"
                    ));
                };
                self.price = Some(said);
            }
            _ => match number(value) {
                Some(n) if (1..=10_000_000_000).contains(&n) => self.tokens = Some(n),
                _ => {
                    return Err(format!(
                        "{at} is the most tokens one run may spend, a whole number from 1, not `{value}`"
                    ))
                }
            },
        }
        Ok(())
    }

    /// The model, once its table is over.
    pub fn done(self, name: &str) -> Result<Model, String> {
        let Some((provider, model)) = self.model else {
            return Err(format!(
                "`[llm.{name}]` has no `model`, like `model = \"anthropic/claude-haiku-5-5\"`"
            ));
        };
        if self.key.is_none() && !self.url.as_deref().is_some_and(on_this_machine) {
            return Err(format!(
                "`[llm.{name}]` has no `key`: the name of the environment variable that holds it. Only a model on this machine needs none"
            ));
        }
        Ok(Model {
            name: name.to_string(),
            provider,
            model,
            key: self.key,
            url: self.url,
            calls: self.calls.unwrap_or(CALLS),
            tokens: self.tokens.unwrap_or(TOKENS),
            daily: self.daily,
            price: self.price,
        })
    }
}

impl Model {
    /// The model as `--model` says one, which is how a command hands it to the loader.
    pub fn flag(&self) -> String {
        let mut out = format!("{}={}/{}", self.name, self.provider, self.model);
        if let Some(key) = &self.key {
            out.push_str(&format!(" key {key}"));
        }
        if let Some(url) = &self.url {
            out.push_str(&format!(" url {url}"));
        }
        out.push_str(&format!(" calls {} tokens {}", self.calls, self.tokens));
        if self.daily {
            out.push_str(" every day");
        }
        if let Some(p) = &self.price {
            out.push_str(&format!(" price in={},out={}", p.input, p.output));
            for (kind, dollars) in [("cacheRead", p.cache_read), ("cacheWrite", p.cache_write)] {
                if let Some(d) = dollars {
                    out.push_str(&format!(",{kind}={d}"));
                }
            }
        }
        out
    }
}

/// `--model "fast=anthropic/claude-haiku-5-5 key ANTHROPIC_API_KEY"`: what `[llm.fast]` says
/// on lines of its own, on one, held to the same rules (decision 0114).
pub fn model_flag(text: &str) -> Result<Model, String> {
    let shape = "a model is given as `\"fast=anthropic/claude-haiku-5-5 key ANTHROPIC_API_KEY\"`: its name, who is asked and which, then `key`, `url`, `calls`, `tokens`, `every` or `price`, each with what it is";
    let (name, rest) = text.split_once('=').ok_or(shape)?;
    if !model_name(name) {
        return Err(format!(
            "`{}` isn't a model's name: small letters, digits and `-`, starting with a letter, like `fast`",
            name.chars().take(60).collect::<String>()
        ));
    }
    let mut words = rest.split_whitespace();
    let mut said = Said::default();
    let mut seen = Vec::new();
    // As `cairn.toml` would have it, so what is wrong is said in the same words.
    let quoted = |v: &str| format!("\"{v}\"");
    said.line(name, "model", &quoted(words.next().unwrap_or_default()))?;
    while let Some(key) = words.next() {
        // The likeliest mistake is the key's own text, so a word that isn't known isn't
        // repeated.
        if key == "model" || !MODEL_KEYS.contains(&key) || seen.contains(&key) {
            return Err(shape.into());
        }
        seen.push(key);
        let value = words.next().ok_or(shape)?;
        match key {
            "calls" | "tokens" => said.line(name, key, value)?,
            "price" => said.line(name, key, &format!("{{{value}}}"))?,
            _ => said.line(name, key, &quoted(value))?,
        }
    }
    said.done(name)
}

/// The host an address names, without its port.
fn host_of(url: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split('/').next()?;
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next()?,
        None => authority.split(':').next()?,
    };
    (!host.is_empty()).then_some((scheme, host))
}

fn on_this_machine(url: &str) -> bool {
    host_of(url).is_some_and(|(_, h)| matches!(h, "localhost" | "127.0.0.1" | "::1"))
}

fn address(url: &str) -> bool {
    let plain =
        url.len() <= 300 && url.is_ascii() && !url.contains(['@', '?', '#', '\\', ' ', '{', '}']);
    plain
        && match host_of(url) {
            Some(("https", _)) => true,
            Some(("http", _)) => on_this_machine(url),
            _ => false,
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a command says of a model is held to what `[llm.<name>]` is, comes back as the
    /// flag the loader reads, and says nothing back that could be a key.
    #[test]
    fn a_model_on_one_line_is_read_as_its_table_is() {
        let fast = model_flag("fast=anthropic/claude-haiku-5-5 key ANTHROPIC_API_KEY").unwrap();
        assert_eq!((fast.calls, fast.tokens), (CALLS, TOKENS));
        let dear = "dear=openai/x key K calls 5 tokens 1000 price in=1.25,out=10,cacheRead=0.125,cacheWrite=0";
        assert_eq!(model_flag(dear).unwrap().flag(), dear);
        let home = "home=openai/llama3.2:3b url http://localhost:11434/v1 calls 5 tokens 1000";
        assert_eq!(model_flag(home).unwrap().flag(), home);
        let daily = "fast=openai/x key K calls 5 tokens 1000 every day price in=1,out=5";
        assert_eq!(model_flag(daily).unwrap().flag(), daily);
        assert_eq!(model_flag(&fast.flag()).unwrap(), fast);
        assert_eq!(
            model_flag("a=openai/x key K tokens 1_000").unwrap().tokens,
            1000
        );
        for good in [
            "ft:gpt-4o-mini:org::ab_1",
            "@cf/meta/llama-3.1-8b",
            "hf.co/a/B:Q4_K_M",
        ] {
            let flag = format!("a=openai/{good} key K");
            assert_eq!(model_flag(&flag).unwrap().model, good);
        }
        for bad in [
            "",
            "fast",
            "fast=openai/x`y key K",
            "fast=openai/x$y key K",
            "fast=openai/x(y) key K",
            "fast=openai/x}];y//' key K",
            "fast=openai/x\u{202e}y key K",
            "=openai/x key K",
            "Fast=openai/x key K",
            "fast=",
            "fast=openai/x",
            "fast=mistral/x key K",
            "fast=openai/x key",
            "fast=openai/x key K key L",
            "fast=openai/x key K model anthropic/y",
            "fast=openai/x key K calls -1",
            "fast=openai/x key K every hour",
            "fast=openai/x key K every",
            "fast=openai/x key K every day every day",
            "fast=openai/x key K price 5",
            "fast=openai/x key K price in=1",
            "fast=openai/x key K price in=1,out=5,in=2",
            "fast=openai/x key K price in=1,out=5 price in=2,out=5",
            "fast=openai/x key K price in=1,out=-5",
            "fast=openai/x key K price in=1,out=1e3",
            "fast=openai/x key K price in=1,out=5,cached=1",
            "fast=openai/x key K price in=1,out=5,",
            "fast=openai/x key K url http://api.example.com",
            "fast=openai/x key K url http://models.localhost",
            "fast=openai/x sk_demo_secret",
            "fast=openai/x key K sk_demo_secret",
        ] {
            let why = model_flag(bad).unwrap_err();
            assert!(!why.contains("sk_demo"), "{bad}: {why}");
        }
    }
}
