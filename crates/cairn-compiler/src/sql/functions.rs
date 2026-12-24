//! The functions a query may call. One that isn't here is an error: a function that reads a
//! file, loads code, or answers differently each time has to be left out on purpose.

/// One function that gives one value for one row.
pub struct Function {
    pub name: &'static str,
    /// A letter for each argument: `t` text, `i` a whole number, `r` a number taken as a
    /// real one, `n` any number, `f` a format written out in quotes. `m` last: any number
    /// of date modifiers, written out in quotes.
    pub args: &'static str,
    /// How many of them may be left out.
    pub optional: usize,
    /// The result: `t`, `i`, `r`, or `n` for the first argument's type.
    pub result: char,
    /// Whether it can be null though no argument is.
    pub null: bool,
}

const fn f(
    name: &'static str,
    args: &'static str,
    optional: usize,
    result: char,
    null: bool,
) -> Function {
    Function {
        name,
        args,
        optional,
        result,
        null,
    }
}

/// `coalesce`, `ifnull`, `iif`, `nullif`, and `min` and `max` of several values, have rules
/// of their own in `expr.rs`; so have the aggregates.
const FUNCTIONS: &[Function] = &[
    f("abs", "n", 0, 'n', false),
    f("date", "nm", 0, 't', true),
    f("datetime", "nm", 0, 't', true),
    f("instr", "tt", 0, 'i', false),
    f("julianday", "nm", 0, 'r', true),
    f("length", "t", 0, 'i', false),
    f("lower", "t", 0, 't', false),
    f("ltrim", "tt", 1, 't', false),
    f("replace", "ttt", 0, 't', false),
    f("round", "ri", 1, 'r', false),
    f("rtrim", "tt", 1, 't', false),
    f("strftime", "fnm", 0, 't', true),
    f("substr", "tii", 1, 't', false),
    f("substring", "tii", 1, 't', false),
    f("time", "nm", 0, 't', true),
    f("trim", "tt", 1, 't', false),
    f("unixepoch", "nm", 0, 'i', true),
    f("upper", "t", 0, 't', false),
];

/// Aggregates, and those with rules of their own.
const SPECIAL: &[&str] = &[
    "avg",
    "coalesce",
    "count",
    "group_concat",
    "ifnull",
    "iif",
    "max",
    "min",
    "nullif",
    "sum",
    "total",
];

pub fn find(name: &str) -> Option<&'static Function> {
    FUNCTIONS.iter().find(|f| f.name == name)
}

/// `min(a, b)` is one row's; `min(a)` is a whole group's.
pub fn is_aggregate(name: &str, args: usize) -> bool {
    match name {
        "min" | "max" => args == 1,
        _ => ["avg", "count", "group_concat", "sum", "total"].contains(&name),
    }
}

/// Every function a query may call by name.
pub fn names() -> impl Iterator<Item = &'static str> {
    let named = FUNCTIONS.iter().map(|f| f.name);
    named.chain(SPECIAL.iter().copied())
}

/// Whether a date's modifier gives the same answer everywhere, every time: not
/// `localtime` or `utc`, which ask the machine where it is, nor `subsec`, which changes
/// the type of the answer.
pub fn steady(modifier: &str) -> bool {
    let word = modifier.trim().to_ascii_lowercase();
    !["localtime", "utc", "subsec", "subsecond", "now"].contains(&word.as_str())
}

/// What to write in place of a function other databases have.
pub fn instead(name: &str) -> Option<&'static str> {
    Some(match name {
        "now" | "random" | "randomblob" => {
            "Pass the value from the program, as `{...}`. A test can then set it."
        }
        "concat" | "concat_ws" => "Join text with `||`: `first || ' ' || last`.",
        "last_insert_rowid" => "Add `returning id` to the `insert`.",
        "changes" | "total_changes" => "`db.Execute` gives the number of rows changed.",
        "len" | "char_length" => "It is called `length`.",
        "string_agg" => "It is called `group_concat`.",
        "row_number" | "rank" | "dense_rank" => "Window functions aren't in Cairn's SQL.",
        _ => return None,
    })
}
