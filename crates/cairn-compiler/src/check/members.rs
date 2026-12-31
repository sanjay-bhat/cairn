//! What to say of a member a type hasn't got, or one called the wrong way.
//!
//! Someone who writes `xs.push(4)`, `m.has(k)` or `s.unwrap_or("")` knows what they want and
//! has another language's word for it. Those words are in the tables here, by type, and are
//! asked before the nearest spelling is: `map` is one letter from `Max`, `set` one from
//! `Get`, and neither means the other. A fix is certain only where the two words mean the
//! same thing and take the same, and where what Cairn's gives isn't wanted in a way the other
//! language's could be (`guess`); the nearest spelling is always a guess.

use super::*;

/// What Cairn has for another language's word.
enum Word {
    /// The same thing under another name, taking and giving the same.
    Same(&'static str),
    /// The member that does the job, used another way, and how.
    Near(&'static str, &'static str),
    /// No one member: what to write.
    Write(&'static str),
}

use Word::{Near, Same, Write};

/// How the member being looked at is called: where, and its arguments.
#[derive(Clone)]
pub(super) struct Called {
    name: Span,
    call: Span,
    args: Vec<Passed>,
    on: Receiver,
    /// A statement of its own: nothing takes what it gives.
    alone: bool,
    /// What takes it knows that it is an option: `?? 0`, `?.`, `is Some(x)`.
    asked: bool,
}

/// What a method is called on, as its fix sees it.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Receiver {
    /// A name, or a field of one.
    Name,
    /// A list a call has just made, which nothing else holds.
    Fresh,
    Other,
}

pub(super) fn receiver(base: &Expr) -> Receiver {
    match &base.kind {
        ExprKind::Name(_) | ExprKind::This => Receiver::Name,
        ExprKind::Field { base, .. } => match receiver(base) {
            Receiver::Name => Receiver::Name,
            _ => Receiver::Other,
        },
        ExprKind::Call { callee, .. } => match &callee.kind {
            ExprKind::Field { name, .. } if gives_a_new_one(&plain(&name.name)) => Receiver::Fresh,
            _ => Receiver::Other,
        },
        ExprKind::List(_) => Receiver::Fresh,
        _ => Receiver::Other,
    }
}

/// Members, Cairn's and the others', that make a list.
fn gives_a_new_one(word: &str) -> bool {
    matches!(
        word,
        "where"
            | "select"
            | "selectmany"
            | "distinct"
            | "chunk"
            | "zip"
            | "indexed"
            | "split"
            | "runes"
            | "keys"
            | "slice"
            | "groupby"
            | "filter"
            | "map"
            | "flatmap"
            | "chars"
            | "findall"
            | "enumerate"
            | "entries"
            | "tolist"
            | "tochararray"
    )
}

#[derive(Clone)]
struct Passed {
    span: Span,
    /// A lambda's parameters, if it is one.
    lambda: Option<usize>,
    named: bool,
}

/// A word as the tables have it: `to_upper_case`, `toUpperCase` and `ToUpperCase` are one.
fn plain(name: &str) -> String {
    name.chars()
        .filter(|c| *c != '_')
        .flat_map(char::to_lowercase)
        .collect()
}

const RANGE: &str = "part of a list is a range: `xs[1..4]`, or `xs[1..]` for the rest";
const PART: &str = "part of a string is a range: `s[1..4]`, or `s[2..]` for the rest";
const PLACE: &str = "it gives an option, `None` when the place isn't there; `x[i]` is for one you know is there, and counting starts at 0";
const IS_A_LIST: &str = "this is a list already";
const PAIRS: &str = "a map is gone over in pairs: `foreach ((key, value) in m) { ... }`";
const IN_PLACE: &str =
    "it puts the list itself in order and gives nothing back; `xs[..]` is a copy to keep the old order in";
const SORTING: &str = "`Sort()` puts numbers and strings in order, and `SortBy` takes what to order by: `xs.SortBy(x => x.Price)`, or `xs.SortBy(x => -x.Price)` for the largest first";
const PADDING: &str =
    "it pads with spaces; a number with zeros in front is a format: `$\"{n:D2}\"`";
const DECIMALS: &str = "a number is written with a format: `$\"{x:F2}\"` for two decimals, `$\"{n:D3}\"` for zeros in front";
const OR_DEFAULT: &str =
    "it gives an option, `None` where C# gives `0` or `null`: `?? 0` puts the `0` back";
const UNITS: &str = "it counts UTF-16 units, as C# and JavaScript do; `s.Runes().Count` counts characters, as Python does, and `s.ToBytes().Count` bytes, as Rust does";
const POSITION: &str = "its function takes the item alone; `xs.Indexed()` pairs each with its position: `xs.Indexed().Select(p => { let (i, x) = p; return x * i; })`";
const GIVES_NOTHING: &str = "it changes what it is called on and gives nothing back";
const GIVES_AN_OPTION: &str =
    "it gives an option, `None` when there is none: `?? 0` or `is Some(x)` takes the value out";
const FROM_THE_START: &str =
    "a place is counted from the start, so `-1` stops the program; the last is `xs[xs.Count - 1]`";
const NO_PATTERN: &str = "it looks for the text as it is, not for a pattern";
const DEFAULT: &str = "`??` gives a value to use when there is none: `m.Get(key) ?? 0`";
const SET_TOGETHER: &str = "there is no such method: go over the other with `foreach` and `Add`, or keep what fits with `a.ToList().Where(x => b.Contains(x)).ToSet()`";

fn of_list(word: &str, called: Option<&Called>) -> Option<Word> {
    let n = called.map(|c| c.args.len());
    Some(match word {
        "push" | "append" | "pushback" => Same("Add"),
        "length" | "size" | "len" | "lenght" => Same("Count"),
        "pop" if n == Some(1) => Same("RemoveAt"),
        "pop" => Same("RemoveLast"),
        "insert" => Same("InsertAt"),
        "filter" | "findall" => Same("Where"),
        "map" => Same("Select"),
        "flatmap" => Same("SelectMany"),
        "flat" | "flatten" => Write("`xs.SelectMany(x => x)` makes one list of a list of lists"),
        "reduce" | "foldleft" | "inject" => {
            Near("Fold", "the value to start from comes first: `xs.Fold(0, (sum, x) => sum + x)`")
        }
        "aggregate" => {
            Near("Fold", "it always has a value to start from: `xs.Fold(0, (sum, x) => sum + x)`")
        }
        "some" | "exists" => Same("Any"),
        "every" => Same("All"),
        "includes" | "has" => Same("Contains"),
        "firstordefault" => match n {
            Some(1) => Near("Find", OR_DEFAULT),
            _ => Near("First", OR_DEFAULT),
        },
        "single" | "singleordefault" => {
            const FIRST: &str = "it gives the first and doesn't mind if there are more";
            match n {
                Some(1) => Near("Find", FIRST),
                _ => Near("First", FIRST),
            }
        }
        "lastordefault" if n != Some(1) => Near("Last", OR_DEFAULT),
        "at" | "elementat" | "elementatordefault" | "nth" => Near("Get", PLACE),
        "orderby" | "sorted" | "tosorted" | "order" | "sortbykey" => match n {
            Some(0) => Near("Sort", IN_PLACE),
            Some(_) => Near("SortBy", IN_PLACE),
            None => Write(SORTING),
        },
        "orderbydescending" | "sortdescending" | "sortbydescending" => Write(SORTING),
        "reversed" | "toreversed" => Near(
            "Reverse",
            "it turns the list itself round and gives nothing back; `xs[..]` is a copy to keep the old order in",
        ),
        "slice" | "sublist" | "getrange" | "take" | "skip" | "drop" | "limit" | "head" | "tail" => {
            Write(RANGE)
        }
        "shift" | "popleft" | "popfront" | "removefirst" => Write(
            "`xs.RemoveAt(0)` takes the first one out; a `Deque` does it without moving the rest: `queue.PopFront()`",
        ),
        "unshift" | "prepend" | "pushfront" | "addfirst" => {
            Write("`xs.InsertAt(0, x)` puts one in front; a `Deque` does it without moving the rest: `queue.PushFront(x)`")
        }
        "remove" | "delete" | "splice" | "del" => Write(
            "`xs.RemoveAt(i)` takes one out by its place; by value, find it first: `if (xs.IndexOf(x) is Some(i)) { xs.RemoveAt(i); }`",
        ),
        "removeall" | "retain" | "removeif" | "removewhere" => {
            Write("`Where` keeps the ones that fit, in a new list: `xs = xs.Where(x => x > 0);`")
        }
        "extend" | "addrange" | "concat" | "union" => {
            Write("add each one: `foreach (x in more) { xs.Add(x); }`, or `more.ForEach(x => xs.Add(x))`")
        }
        "copy" | "clone" => Write("`xs[..]` is a copy"),
        "enumerate" | "entries" | "withindex" => Same("Indexed"),
        "empty" => Same("IsEmpty"),
        "unique" | "uniq" => Same("Distinct"),
        "chunks" => Same("Chunk"),
        "tohashset" => Same("ToSet"),
        "tolist" | "toarray" | "tovec" | "collect" | "iter" | "intoiter" | "asenumerable"
        | "values" => Write(IS_A_LIST),
        "average" | "avg" | "mean" => {
            Write("divide the sum: `double(xs.Sum()) / double(xs.Count)`")
        }
        "sum" => Write("`Sum` adds up a list of numbers: `xs.Select(x => x.Price).Sum()`"),
        "join" => Write(
            "`Join` joins a list of strings, so make them strings first: `xs.Select(x => x.ToString()).Join(\", \")`",
        ),
        "todictionary" | "tomap" | "associate" | "associateby" => Write(
            "make a map and fill it: `foreach (x in xs) { m[x.Id] = x; }`; `GroupBy` and `CountBy` make one of groups",
        ),
        _ => return None,
    })
}

fn of_string(word: &str, called: Option<&Called>) -> Option<Word> {
    let n = called.map(|c| c.args.len());
    Some(match word {
        "count" if n.is_some_and(|n| n > 0) => {
            Write("the parts between say how many there are: `s.Split(\",\").Count - 1`")
        }
 "count" | "size" | "len" => Near("Length", UNITS),
        "upper" | "touppercase" | "toupperinvariant" | "uppercase" => Same("ToUpper"),
        "lower" | "tolowercase" | "tolowerinvariant" | "lowercase" => Same("ToLower"),
        "casefold" => Near("ToLower", "it changes only case, so `ß` and `ss` stay two things"),
        "strip" | "trimmed" => Same("Trim"),
        "lstrip" | "trimleft" => Same("TrimStart"),
        "rstrip" | "trimright" => Same("TrimEnd"),
        "includes" | "has" => Same("Contains"),
        "hasprefix" => Same("StartsWith"),
        "hassuffix" => Same("EndsWith"),
        "find" => Near("IndexOf", "it gives an `int?`, which is `None` when the text isn't there"),
        "charat" | "at" | "elementat" | "nth" => Near("Get", PLACE),
        "charcodeat" => Same("CodeAt"),
        "codepointat" => Near("CodeAt", "it gives one UTF-16 unit, which is half of an emoji; `s.Runes()` has whole characters"),
        "substring" | "substr" | "slice" => Write(PART),
        "replaceall" => Same("Replace"),
        "replace" => Near("Replace", "it replaces every one it finds, and not only the first"),
        "padstart" | "rjust" => Near("PadLeft", PADDING),
        "padend" | "ljust" => Near("PadRight", "it pads with spaces"),
        "zfill" => Write(PADDING),
        "splitlines" | "lines" => Write("`s.Split(\"\\n\")` gives the lines"),
        "chars" => Same("Runes"),
        "tochararray" | "toarray" | "tolist" | "characters" => {
            Near("Runes", "it gives whole characters, and not the two halves C# has of an emoji")
        }
        "encode" | "getbytes" | "bytes" | "asbytes" => Same("ToBytes"),
        "concat" => Write("strings are joined with `+`, or put in one: `$\"{a}{b}\"`"),
        "format" => Write("values go in the string: `$\"{name} is {age}\"`"),
        "join" => Write("the list joins itself: `words.Join(\", \")`"),
        "empty" => Same("IsEmpty"),
        "toint" | "tointornull" | "todouble" | "tolong" | "parse" => {
            Write("a number is read with `int.Parse(s)`, which gives an `int?`; `double.Parse(s)` the same")
        }
        "match" | "matches" | "matchall" | "search" | "test" => {
            Write("there are no patterns to search text with yet: `Contains`, `IndexOf`, `StartsWith` and `Split` look for text as it is")
        }
        "foreach" | "map" | "select" | "where" | "filter" => {
            Write("a string's characters are a list: `s.Runes()`")
        }
        _ => return None,
    })
}

fn of_map(word: &str, called: Option<&Called>) -> Option<Word> {
    let n = called.map(|c| c.args.len());
    Some(match word {
        "set" | "put" | "add" | "insert" | "tryadd" | "addorupdate" | "store" => {
            Write("a value is set by its key: `m[key] = value;`")
        }
        "has" | "contains" | "haskey" | "includes" | "includeskey" | "exists" => {
            Same("ContainsKey")
        }
        "trygetvalue" => Near(
            "Get",
            "it gives an option in place of an `out`: `if (m.Get(key) is Some(value)) { ... }`",
        ),
        "getordefault" | "getvalueordefault" | "getorelse" => Write(DEFAULT),
        "setdefault" | "getoradd" | "getorinsert" | "computeifabsent" | "entry" | "orinsert" => {
            Write(
                "read it with a value to start from, and set it: `m[key] = (m.Get(key) ?? 0) + 1;`",
            )
        }
        "delete" | "del" | "discard" => Same("Remove"),
        "pop" if n == Some(1) => Near(
            "Remove",
            "it says whether the key was there; read the value first, with `m.Get(key)`",
        ),
        "size" | "length" | "len" => Same("Count"),
        "entries" | "items" | "pairs" | "iter" | "tolist" | "foreach" | "map" | "select"
        | "filter" | "where" | "any" | "all" | "some" | "every" => Write(PAIRS),
        "update" | "assign" | "putall" | "merge" | "extend" | "addrange" => {
            Write("set each one: `foreach ((key, value) in more) { m[key] = value; }`")
        }
        "empty" => Same("IsEmpty"),
        _ => return None,
    })
}

fn of_set(word: &str) -> Option<Word> {
    Some(match word {
        "insert" | "push" | "append" => Same("Add"),
        "has" | "includes" => Same("Contains"),
        "delete" | "discard" | "erase" | "del" => Same("Remove"),
        "size" | "length" | "len" => Same("Count"),
        "toarray" | "tovec" | "values" => Same("ToList"),
        "empty" => Same("IsEmpty"),
        "union" | "unionwith" | "intersection" | "intersect" | "intersectwith" | "difference"
        | "except" | "exceptwith" | "issubset" | "issubsetof" | "issuperset" | "update" => {
            Write(SET_TOGETHER)
        }
        "map" | "select" | "filter" | "where" | "foreach" | "any" | "all" | "some" | "every"
        | "iter" | "first" | "sort" | "orderby" | "sorted" => Write(
            "make a list of it first: `s.ToList().Where(x => x > 0)`, or go over it with `foreach`",
        ),
        _ => return None,
    })
}

fn of_deque(word: &str) -> Option<Word> {
    Some(match word {
        "enqueue" | "push" | "append" | "add" | "addlast" | "offer" => Same("PushBack"),
        "appendleft" | "unshift" | "addfirst" | "prepend" => Same("PushFront"),
        "dequeue" | "popleft" | "shift" | "poll" | "removefirst" => Same("PopFront"),
        "pop" | "removelast" => Same("PopBack"),
        "front" | "first" => Same("PeekFront"),
        "back" | "last" => Same("PeekBack"),
        "peek" => Write("`PeekFront()` looks at the front, where a queue's next one is, and `PeekBack()` at the back, a stack's top"),
        "size" | "length" | "len" => Same("Count"),
        "toarray" | "values" => Same("ToList"),
        "empty" => Same("IsEmpty"),
        _ => return None,
    })
}

fn of_buffer(word: &str) -> Option<Word> {
    Some(match word {
        "length" | "size" | "len" | "bytelength" => Same("Count"),
        "at" | "elementat" => Same("Get"),
        "slice" | "subarray" | "aslice" => {
            Write("part of a buffer is a range, which is a copy: `b[0..16]`")
        }
        "set" => {
            Write("one is set by its place, `b[i] = x;`, and many are copied in with `CopyFrom`")
        }
        "decode" | "totext" => Write("a `Bytes` is read as text with `ToText()`"),
        "toarray" => Same("ToList"),
        "empty" => Same("IsEmpty"),
        _ => return None,
    })
}

fn of_option(word: &str, called: Option<&Called>) -> Option<Word> {
    let lambda = called.is_some_and(|c| c.args.first().is_some_and(|a| a.lambda.is_some()));
    Some(match word {
        "orelse" if lambda => return None,
        "unwrapor" | "getorelse" | "orelse" | "valueor" | "getvalueordefault" | "or"
        | "unwrapordefault" | "getordefault" | "ifnone" => {
            Write("`??` gives a value to use when there is none: `x ?? 0`")
        }
        "unwraporelse" | "orelseget" => {
            Write("`??` works out its right side only when there is none: `x ?? Other()`")
        }
        "value" | "get" | "expect" | "force" => Write(
            "`if (x is Some(v)) { ... }` has the value inside, `x ?? 0` one to use instead, and `x.Unwrap()` stops the program when there is none",
        ),
        "hasvalue" | "issome" | "ispresent" | "isdefined" => {
            Write("a pattern asks: `x is Some(_)`, or `x is Some(v)` to have the value as well")
        }
        "isnone" | "isempty" | "isnull" => Write("a pattern asks: `x is None`"),
        "select" => Same("Map"),
        "flatmap" | "bind" | "then" | "selectmany" => Same("AndThen"),
        "ifpresent" | "foreach" | "ifsome" => Write("`if (x is Some(v)) { ... }` runs only when there is one"),
        "filter" | "where" => Write("`x.AndThen(v => if (v > 0) Some(v) else None)` keeps the value only when it fits"),
        "okor" | "okorelse" => Write("`match (x) { Some(v) => Ok(v), None => Err(\"there is none\") }` makes a `Result`"),
        _ => return None,
    })
}

fn of_result(word: &str) -> Option<Word> {
    Some(match word {
        "unwrapor" | "getorelse" | "valueor" | "unwrapordefault" | "or" | "getordefault"
        | "getvalueordefault" | "unwraporelse" => {
            Write("a `match` gives a value for each: `match (r) { Ok(v) => v, Err(_) => 0 }`")
        }
        "value" | "get" | "expect" | "force" | "getorthrow" => Write(
            "`r?` hands an `Err` to the caller, `match` takes both, and `r.Unwrap()` stops the program on an `Err`",
        ),
        "isok" | "issuccess" | "ok" | "success" => {
            Write("a pattern asks: `r is Ok(_)`, or `r is Ok(v)` to have the value as well")
        }
        "iserr" | "iserror" | "isfailure" | "err" | "error" | "unwraperr" => {
            Write("a pattern asks: `r is Err(e)`, and `e` is the error")
        }
        "select" => Same("Map"),
        "flatmap" | "bind" | "then" | "selectmany" => Same("AndThen"),
        "catch" | "recover" => Near(
            "OrElse",
            "what it gives in place of an `Err` is a `Result` too: `r.OrElse(e => Ok(0))`",
        ),
        _ => return None,
    })
}

fn of_number(word: &str) -> Option<Word> {
    Some(match word {
        "tofixed" | "toprecision" | "format" | "tolocalestring" | "padstart" | "padleft"
        | "zfill" => Write(DECIMALS),
        "abs" | "sqrt" | "floor" | "ceil" | "round" | "pow" | "min" | "max" | "log" | "exp"
        | "powi" | "powf" | "ln" => {
            Write("it is a function of `Math`: `Math.Abs(x)`, `Math.Round(x)`, `Math.Pow(x, 2.0)`")
        }
        "toint" | "tolong" | "todouble" | "tofloat" | "tobyte" | "asint" | "intvalue" => {
            Write("a type's name converts one number to another: `int(x)`, `double(n)`")
        }
        "tostr" | "string" => Write("any value becomes text with `x.ToString()` or `$\"{x}\"`"),
        "clamp" => Write("`Math.Min(Math.Max(x, low), high)` keeps it between the two"),
        _ => return None,
    })
}

/// Words a date has in other languages, asked of an `Instant`.
const OF_A_DATE: &[&str] = &[
    "year",
    "month",
    "day",
    "hour",
    "minute",
    "second",
    "date",
    "time",
    "weekday",
    "dayofweek",
    "dayofyear",
    "week",
    "millisecond",
    "timeofday",
    "getyear",
    "getfullyear",
    "getmonth",
    "getdate",
    "getday",
    "gethours",
    "getminutes",
    "getseconds",
    "getutcfullyear",
    "getutcmonth",
    "getutcdate",
    "getutcday",
    "getutchours",
    "adddays",
    "addmonths",
    "addyears",
    "addhours",
    "addminutes",
    "format",
    "strftime",
    "tolocaldatestring",
    "tolocaltimestring",
    "tolocalestring",
    "tolocaltime",
    "todatestring",
    "toshortdatestring",
    "tolongdatestring",
    "timezone",
    "startofday",
    "getmonthvalue",
    "getdayofweek",
];

const WHOLE: &str = "it is the whole length, not what is left past the minute";

/// The standard library's own types: what another language's word is on one.
fn of_std_type(ty: &str, word: &str) -> Option<Word> {
    Some(match (ty, word) {
        ("Instant", "timestamp" | "unixtime" | "epoch" | "ticks" | "tounixtimeseconds") => {
            Near("UnixMilliseconds", "it counts milliseconds from 1970: divide by `1000L` for seconds")
        }
        ("Instant", "gettime" | "valueof" | "tounixtimemilliseconds" | "millis") => {
            Same("UnixMilliseconds")
        }
        ("Instant", "toisostring" | "torfc3339" | "tojson") => Same("ToString"),
        ("Instant", "isoformat") => Near("ToString", "it ends in `Z` where Python's ends in `+00:00`"),
        ("Instant", "diff" | "subtract" | "durationsince" | "sub") => Near(
            "Since",
            "the time between two moments is `later.Since(earlier)`; a `Duration` is taken away with `Minus`",
        ),
        ("Instant", "adddays" | "addhours" | "addminutes" | "addseconds" | "addmilliseconds" | "add") => {
            Near("Plus", "it takes a `Duration`: `now.Plus(Duration.Hours(2))`; there is no calendar yet, so a day is 24 hours: `Duration.Days(1)`")
        }
        ("Instant", w) if OF_A_DATE.contains(&w) => Write(
            "an `Instant` is a moment, and there is no calendar yet, so it has no year, month or day of its own. As text it is `2026-12-24T09:30:00.000Z`: the year is `int.Parse(now.ToString()[0..4])`, and the day `now.ToString()[0..10]`",
        ),
        ("Duration", "milliseconds" | "ms") => Near("TotalMilliseconds", WHOLE),
        ("Duration", "inmilliseconds" | "asmillis" | "tomillis") => Same("TotalMilliseconds"),
        ("Duration", "seconds") => Near("TotalSeconds", WHOLE),
        ("Duration", "inseconds" | "assecs" | "assecsf64") => Same("TotalSeconds"),
        ("Duration", "add") => Same("Plus"),
        ("Duration", "subtract" | "sub") => Same("Minus"),
        ("Duration", "multiply" | "mul") => Same("Times"),
        ("Duration", "minutes" | "hours" | "days" | "totalminutes" | "totalhours" | "totaldays" | "inminutes" | "inhours" | "indays") => {
            Write("divide what it has: `d.TotalSeconds / 60.0` is its minutes")
        }
        ("Time", "utcnow") => Same("Now"),
        ("Time", "today") => Near("Now", "it is the moment now, in UTC; its text starts with the day: `Time.Now().ToString()[0..10]`"),
        ("Json", "parse" | "deserialize" | "loads" | "fromjson" | "decode") => {
            Near("Read", "it is told the type to read: `Json.Read<Order>(text)`, which gives a `Result`")
        }
        ("Json", "stringify" | "serialize" | "dumps" | "tojson" | "encode") => Same("Write"),
        _ => return None,
    })
}

/// Another language's word for one of `Console`'s.
fn of_console(word: &str) -> Option<Word> {
    Some(match word {
        "log" | "writeline" | "println" | "printline" | "info" | "debug" | "puts" => Same("Print"),
        "error" | "warn" | "warning" | "errorln" => Write(
            "a program says what went wrong in its log: `Log.Error(\"...\")`, `Log.Warn(\"...\")`",
        ),
        "readln" => Same("ReadLine"),
        "read" | "readkey" | "in" | "openstandardinput" => {
            Write("the next line of the input is `await Console.ReadLine()`, and all that is left of it `await Console.ReadAll()`, with `uses Stdin`")
        }
        "readtoend" => Same("ReadAll"),
        _ => return None,
    })
}

/// How `member`, which `base` has, is used when it was called with `n` arguments and that
/// isn't what it takes.
fn misused(base: &Ty, member: &str, n: usize) -> Option<&'static str> {
    Some(match (base, member) {
        (Ty::List(_), "Sort") if n > 0 => SORTING,
        (Ty::List(_), "Count") if n > 0 => "`Count` is how many there are; `xs.CountWhere(x => x > 1)` counts the ones that fit",
        (Ty::List(_), "First") if n > 0 => "`xs.Find(x => x > 1)` gives the first that fits",
        (Ty::List(_), "Last") if n > 0 => "`xs.Where(x => x > 1).Last()` gives the last that fits",
        (Ty::List(_), "Any") if n == 0 => "whether there are any at all is `!xs.IsEmpty`",
        (Ty::List(_), "Sum") if n > 0 => "it adds up a list of numbers: `xs.Select(x => x.Price).Sum()`",
        (Ty::List(_), "Min" | "Max") if n > 0 => "`xs.MaxBy(x => x.Price)` gives the item with the largest, and `xs.Select(x => x.Price).Max()` the largest itself",
        (Ty::List(_), "Join") if n == 0 => "it takes what goes between: `words.Join(\"\")`",
        (Ty::List(_), "Fold") if n == 1 => "the value to start from comes first: `xs.Fold(0, (sum, x) => sum + x)`",
        (Ty::List(_), "Add") if n > 1 => "it adds one: `more.ForEach(x => xs.Add(x))` adds many",
        (Ty::List(_), "Slice") => RANGE,
        (Ty::Str, "Slice") => PART,
        (Ty::Str, "PadLeft") if n > 1 => PADDING,
        (Ty::Str, "PadRight") if n > 1 => "it pads with spaces",
        (Ty::Str, "Split") if n == 0 => "it takes what to split at: `s.Split(\" \")`; `s.Runes()` gives its characters",
        (Ty::Str, "Trim" | "TrimStart" | "TrimEnd") if n > 0 => "it takes off spaces and line ends",
        (Ty::Str, "IndexOf") if n > 1 => "it looks from the start; from further on, look in the rest: `s[3..].IndexOf(\"a\")`",
        (Ty::Map(..), "Get") if n > 1 => DEFAULT,
        (t, "ToString") if n > 0 && t.is_numeric() => DECIMALS,
        (Ty::Option(_), "Unwrap") if n > 0 => "`??` gives a value to use when there is none: `x ?? 0`",
        _ => return None,
    })
}

/// The nearest of `members` to `name`, as a guess. In a name of four letters or fewer one
/// letter for another makes another word (`map` and `Max`, `set` and `Get`), so there only a
/// letter missing, added or out of place counts as a slip.
pub(super) fn nearest<'a>(
    name: &str,
    members: impl IntoIterator<Item = &'a str>,
) -> Option<String> {
    let sorted = |s: &str| {
        let mut letters: Vec<char> = s.to_lowercase().chars().collect();
        letters.sort_unstable();
        letters
    };
    let ours = sorted(name);
    let members = members.into_iter().filter(|m| {
        let theirs = m.chars().count();
        ours.len() > 4 || theirs != ours.len() || sorted(m) == ours
    });
    suggest(name, members)
}

impl Checker<'_> {
    /// Calls `name` on a value of type `bt`, and says how a member it has is used where it
    /// was called the wrong way.
    pub(super) fn call_member(
        &mut self,
        bt: Ty,
        name: &Ident,
        args: &[Arg],
        expected: Option<&Ty>,
        span: Span,
    ) -> Ty {
        let before = self.diags.len();
        let of = bt.clone();
        let after = self
            .src
            .get((span.end - self.base) as usize..)
            .unwrap_or_default()
            .trim_start();
        let called = Called {
            name: name.span,
            call: span,
            args: args
                .iter()
                .map(|a| Passed {
                    span: a.value.span,
                    lambda: match &a.value.kind {
                        ExprKind::Lambda { params, .. } => Some(params.len()),
                        _ => None,
                    },
                    named: a.name.is_some(),
                })
                .collect(),
            on: std::mem::replace(&mut self.receiver, Receiver::Other),
            alone: !self.value_ctx || expected == Some(&Ty::Void),
            asked: matches!(expected, Some(Ty::Option(_)))
                || ["??", "?.", "is "].iter().any(|w| after.starts_with(w)),
        };
        let outer = self.called.replace(called);
        let made = match self.under_its_name(&bt, name) {
            // A property: what it gives is known, though it was called.
            Some((_, t)) if !matches!(t, Ty::Func(..)) => t,
            // Said, and read as what was meant, so that its arguments and what is done with
            // it are held to Cairn's.
            Some((to, _)) => {
                let said = self.diags.len();
                let meant = Ident {
                    name: to,
                    span: name.span,
                };
                let made = self.method_call(bt, &meant, args, expected, span);
                let wrong = self.diags[said..]
                    .iter()
                    .any(|d| d.is_error() && !d.fixes.iter().any(|f| f.certain));
                if let (true, Some(d)) = (wrong, self.diags.get_mut(said.wrapping_sub(1))) {
                    d.fixes.iter_mut().for_each(|f| f.certain = false);
                }
                made
            }
            None => self.method_call(bt, name, args, expected, span),
        };
        self.called = outer;
        let close = self.close_of_call(name.span, &[]);
        let wrong = self.diags[before..]
            .iter_mut()
            .find(|d| d.span == span && matches!(d.code, "C0205" | "C0207"));
        if let Some(d) = wrong {
            let close = close.filter(|_| d.code == "C0207" && args.is_empty());
            if let (Some(close), false) = (close, d.message.contains("has no data")) {
                // `xs.Count()`: a property, which is read and not called.
                d.fixes.push(crate::diag::Fix {
                    message: "remove the parentheses".into(),
                    edits: vec![Edit {
                        span: Span::new(name.span.end as usize, close as usize),
                        replacement: String::new(),
                    }],
                    certain: true,
                });
            } else if let Some(how) = misused(&of, &name.name, args.len()) {
                d.notes.push(how.into());
            }
        }
        made
    }

    /// Another language's word for a member `base` has, or Cairn's in another case, being
    /// called: says so, and gives the member's name and type where the fix is certain.
    fn under_its_name(&mut self, base: &Ty, name: &Ident) -> Option<(String, Ty)> {
        let d = match base {
            Ty::Option(_) | Ty::Result(..) if name.name != "Unwrap" => {
                if stdlib::option_method(base, &name.name).is_some() {
                    return None;
                }
                self.instead_of_inside(base, name)?
            }
            Ty::List(_) | Ty::Str | Ty::Map(..) | Ty::Set(_) | Ty::Deque(_) | Ty::Buffer(_)
                if stdlib::member(base, &name.name).is_none() =>
            {
                self.no_such_member(base, name)
            }
            _ => return None,
        };
        if base.has_unknown()
            || universal_member(&name.name).is_some()
            || self.ext_method(base, &name.name).is_some()
            || name.name == "CompareTo"
        {
            return None;
        }
        let meant = meant(base, name, &d)?;
        self.err(d);
        Some(meant)
    }

    /// The error of a member one of the language's own types hasn't got.
    pub(super) fn no_such_member(&self, base: &Ty, name: &Ident) -> Diagnostic {
        let d = Diagnostic::error(
            "C0203",
            format!("`{base}` has no member `{}`", name.name),
            name.span,
        )
        .with_label("not in the standard library");
        let added = self.syms.ext(base);
        if let Some(d) = added.and_then(|def| self.unopened(def, name, &d)) {
            return d;
        }
        self.instead(base, name, d)
    }

    /// Where the brackets of the call of `name` close: `(xs.len())` is a call to its last
    /// bracket, which isn't the call's own.
    pub(super) fn close_of_call(&self, name: Span, args: &[Span]) -> Option<u32> {
        let from = args.last().map_or(name.end, |a| a.end);
        let rest = self.src.get((from - self.base) as usize..)?;
        let mut open = args.is_empty();
        for (i, c) in rest.char_indices() {
            match c {
                '(' if open => open = false,
                ')' if !open => return Some(from + i as u32 + 1),
                ',' => {}
                c if c.is_whitespace() => {}
                _ => return None,
            }
        }
        None
    }

    /// How `name` is being called, if it is.
    fn called_as(&self, name: &Ident) -> Option<&Called> {
        self.called.as_ref().filter(|c| c.name == name.span)
    }

    /// Adds to `d`, which says a type hasn't got the member `name`, what it has instead:
    /// another language's word first, then the nearest spelling.
    pub(super) fn instead(&self, base: &Ty, name: &Ident, d: Diagnostic) -> Diagnostic {
        let called = self.called_as(name);
        let word = plain(&name.name);
        // Every value has `ToString`, so it is in no type's own list.
        if word == "tostring" {
            return match called {
                Some(c) if c.args.is_empty() => d.with_certain_fix(
                    "change it to `ToString`",
                    vec![change(name, "ToString".into())],
                ),
                Some(_) if base.is_numeric() => d.with_note(DECIMALS),
                _ => d.with_note("any value becomes text with `x.ToString()` or `$\"{x}\"`"),
            };
        }
        let members: Vec<(&'static str, Ty)> = match base {
            Ty::Option(_) | Ty::Result(..) => ["Unwrap", "Map", "AndThen", "OrElse", "MapErr"]
                .into_iter()
                .filter_map(|n| match n {
                    "Unwrap" => Some((
                        n,
                        Ty::Func(Vec::new(), Box::new(Ty::Unknown), Caps::default()),
                    )),
                    _ => stdlib::option_method(base, n).map(|t| (n, t)),
                })
                .collect(),
            t => stdlib::members(t).unwrap_or_default(),
        };
        // A list of strings joins itself, and one of numbers adds itself up.
        let has = members.iter().any(|(n, _)| plain(n) == word);
        let theirs = match base {
            Ty::List(_) if has && matches!(word.as_str(), "join" | "sum") => None,
            Ty::List(_) => of_list(&word, called),
            Ty::Str => of_string(&word, called),
            Ty::Map(..) => of_map(&word, called),
            Ty::Set(_) => of_set(&word),
            Ty::Deque(_) => of_deque(&word),
            Ty::Buffer(_) => of_buffer(&word),
            Ty::Option(_) => of_option(&word, called),
            Ty::Result(..) => of_result(&word),
            t if t.is_numeric() => of_number(&word),
            _ => None,
        };
        // Cairn's own name in another case: `s.trim()`, `m.contains_key(k)`.
        let own = members
            .iter()
            .find(|(n, _)| *n != name.name && plain(n) == word)
            .map(|(n, _)| Same(n));
        match theirs.or(own) {
            Some(Write(IS_A_LIST)) => {
                let fresh = called.is_some_and(|c| c.on == Receiver::Fresh);
                self.already_a_list(name, fresh, d)
            }
            Some(word) => self.use_word(word, base, name, &members, d),
            None => match nearest(&name.name, members.iter().map(|(n, _)| *n)) {
                Some(s) => d.with_fix(format!("change it to `{s}`"), vec![change(name, s)]),
                None => d,
            },
        }
    }

    /// What an `Option` or a `Result` has in place of `name`, unless what is inside has a
    /// member of that name: then `?.` is what was missing.
    pub(super) fn instead_of_inside(&self, base: &Ty, name: &Ident) -> Option<Diagnostic> {
        let (Ty::Option(inner) | Ty::Result(inner, _)) = base else {
            return None;
        };
        let inside = match &**inner {
            Ty::Named(tn, _) => {
                self.method_of(tn, &name.name).is_some()
                    || self.def(tn).is_some_and(|d| {
                        d.field(&name.name).is_some() || d.property(&name.name).is_some()
                    })
            }
            t => stdlib::member(t, &name.name).is_some(),
        };
        if inside || inner.has_unknown() {
            return None;
        }
        let blank = Diagnostic::error(
            "C0203",
            format!("`{base}` has no member `{}`", name.name),
            name.span,
        )
        .with_label("not a member of it, or of what is inside");
        // The nearest spelling isn't asked: `.Name` on an option is a missing `?.`.
        let word = plain(&name.name);
        let called = self.called_as(name);
        let known = match base {
            Ty::Option(_) => of_option(&word, called).is_some(),
            _ => of_result(&word).is_some(),
        };
        let own = ["unwrap", "map", "andthen", "orelse", "maperr"].contains(&word.as_str());
        (known || own).then(|| self.instead(base, name, blank))
    }

    /// As `instead`, for one of the standard library's own types, such as an `Instant`, and
    /// the type itself (`Json.parse`).
    pub(super) fn instead_in_std(
        &self,
        tn: &str,
        name: &Ident,
    ) -> Option<(String, Option<&'static str>)> {
        let def = self.def(tn)?;
        if !std_ns::is_std(def.span) {
            return None;
        }
        Some(
            match of_std_type(crate::project::short(tn), &plain(&name.name))? {
                Same(s) => (s.to_string(), None),
                Near(s, how) => (s.to_string(), Some(how)),
                Write(how) => (String::new(), Some(how)),
            },
        )
    }

    /// The same for `Console`.
    pub(super) fn instead_of_console(&self, name: &Ident, one: bool, d: Diagnostic) -> Diagnostic {
        match of_console(&plain(&name.name)) {
            Some(Same(_) | Near(..)) if !one => d.with_note(
                "`Print` takes one value: put them in one string, as in `Console.Print($\"{a} {b}\")`",
            ),
            Some(Same(s) | Near(s, _)) => {
                d.with_certain_fix(format!("change it to `{s}`"), vec![change(name, s.into())])
            }
            Some(Write(how)) => d.with_note(how),
            None => match nearest(&name.name, CONSOLE.iter().copied()) {
                Some(s) => d.with_fix(format!("change it to `{s}`"), vec![change(name, s)]),
                None => d,
            },
        }
    }

    fn use_word(
        &self,
        word: Word,
        base: &Ty,
        name: &Ident,
        members: &[(&'static str, Ty)],
        d: Diagnostic,
    ) -> Diagnostic {
        let called = self.called_as(name);
        let (to, how) = match word {
            Same(to) => (to, None),
            Near(to, how) => (to, Some(how)),
            Write(how) => {
                let d = d.with_note(how);
                return match (base, called) {
                    (Ty::Map(..), Some(c)) if how.contains("m[key] = value") => {
                        self.set_by_key(c, d)
                    }
                    _ => d,
                };
            }
        };
        let Some((_, t)) = members.iter().find(|(n, _)| *n == to) else {
            return match how {
                Some(how) => d.with_note(how),
                None => d,
            };
        };
        // `xs.pop(-1)` is Python's for the last one.
        if let ("RemoveAt", Some(c), [last]) = (to, called, called.map_or(&[][..], |c| &c.args)) {
            let end = self.close_of_call(c.name, &[last.span]);
            if let (Some(end), "-1") = (end, self.text_of(last.span)) {
                let edit = Edit {
                    span: Span::new(c.name.start as usize, end as usize),
                    replacement: "RemoveLast()".into(),
                };
                let d = d.with_label("the last one is `RemoveLast()`'s");
                return match c.alone {
                    true => d.with_certain_fix("write `RemoveLast()`", vec![edit]),
                    false => d
                        .with_note(GIVES_AN_OPTION)
                        .with_fix("write `RemoveLast()`", vec![edit]),
                };
            }
        }
        let how = how.or_else(|| called.and_then(|c| self.guess(base, to, name, t, c)));
        let certain = how.is_none();
        let d = match how {
            Some(how) => d.with_note(how),
            None => d,
        };
        let message = format!("change it to `{to}`");
        match (t, called) {
            // `xs.len()`: Cairn's is a property, so the parentheses go too.
            (t, Some(c)) if !matches!(t, Ty::Func(..)) => {
                if !c.args.is_empty() {
                    return d.with_note(format!("`{to}` is a property, and takes nothing"));
                }
                let Some(end) = self.close_of_call(name.span, &[]) else {
                    return d;
                };
                let span = Span::new(name.span.start as usize, end as usize);
                let edit = Edit {
                    span,
                    replacement: to.into(),
                };
                match certain {
                    true => d.with_certain_fix(message, vec![edit]),
                    false => d.with_fix(message, vec![edit]),
                }
            }
            (Ty::Func(ps, ..), Some(c)) if ps.len() == c.args.len() => {
                // `xs.reduce((sum, x) => sum + x, 0)`: the two change places.
                if let (true, [f, start]) = (to == "Fold", c.args.as_slice()) {
                    if f.lambda.is_some() && start.lambda.is_none() {
                        let edits = vec![
                            change(name, to.into()),
                            Edit {
                                span: f.span,
                                replacement: self.text_of(start.span).into(),
                            },
                            Edit {
                                span: start.span,
                                replacement: self.text_of(f.span).into(),
                            },
                        ];
                        return d.with_fix(format!("{message}, its start first"), edits);
                    }
                }
                let edits = vec![change(name, to.into())];
                match certain {
                    true => d.with_certain_fix(message, edits),
                    false => d.with_fix(message, edits),
                }
            }
            // Called with what Cairn's doesn't take: its name alone would only move the error.
            (Ty::Func(..), Some(c)) => {
                let d = d.with_label(format!("Cairn's is `{to}`"));
                match misused(base, to, c.args.len()).filter(|_| certain) {
                    Some(how) => d.with_note(how),
                    None => d,
                }
            }
            // Read, not called: `s.trim`. A function that takes nothing was meant to be.
            (Ty::Func(ps, ..), None) => {
                let to = if ps.is_empty() {
                    format!("{to}()")
                } else {
                    to.into()
                };
                d.with_fix(format!("change it to `{to}`"), vec![change(name, to)])
            }
            (_, _) => match certain {
                true => d.with_certain_fix(message, vec![change(name, to.into())]),
                false => d.with_fix(message, vec![change(name, to.into())]),
            },
        }
    }

    /// Why `to`, which does what `name` does, may still not be what was meant where it is
    /// called: what it gives is another thing, or an argument means another.
    fn guess(&self, base: &Ty, to: &str, name: &Ident, t: &Ty, c: &Called) -> Option<&'static str> {
        let Ty::Func(ps, ret, _) = t else { return None };
        let text = |n: usize| c.args.get(n).map_or("", |a| self.text_of(a.span));
        // The text of a plain string, or `None` for anything else.
        let literal = |n: usize| text(n).strip_prefix('"')?.strip_suffix('"');
        for (p, a) in ps.iter().zip(&c.args) {
            if let (Ty::Func(takes, ..), Some(has)) = (p, a.lambda) {
                if takes.len() != has {
                    return Some(match base {
                        Ty::List(_) if has == takes.len() + 1 => POSITION,
                        _ => "its function takes something else",
                    });
                }
            }
        }
        match (base, to) {
            (Ty::List(_), "RemoveAt" | "InsertAt")
                if !text(0).chars().all(|c| c.is_ascii_digit()) =>
            {
                return Some(FROM_THE_START)
            }
            // `.` and `|` are a pattern's, and nothing splits at nothing.
            (Ty::Str, "Split") if literal(0).is_some_and(str::is_empty) => {
                return Some("it takes some text to split at; `s.Runes()` gives the characters")
            }
            (Ty::Str, "Replace") if literal(0).is_some_and(str::is_empty) => {
                return Some(NO_PATTERN)
            }
            (Ty::Str, "Replace") if literal(1).is_some_and(|s| s.contains('$')) => {
                return Some("a `$` in what it puts there is only a `$`")
            }
            (Ty::List(e), "Sort") if name.name == "sort" && e.is_numeric() => {
                return Some(
                    "it puts numbers in order of size, where JavaScript's puts `10` before `9`",
                )
            }
            _ => {}
        }
        match &**ret {
            Ty::Void if !c.alone => Some(GIVES_NOTHING),
            // What an option gives of itself is one wherever it comes from.
            Ty::Option(_) if !c.alone && !c.asked && !matches!(base, Ty::Option(_)) => {
                Some(GIVES_AN_OPTION)
            }
            _ => match (base, to) {
                (Ty::Set(_), "Add") if !c.alone => {
                    Some("it says whether it was new, and not the set")
                }
                (Ty::Map(..), "Remove") if !c.alone => Some(
                    "it says whether the key was there; read the value first, with `m.Get(key)`",
                ),
                _ => None,
            },
        }
    }

    /// `prices.set("city", 400)` as `prices["city"] = 400`: certain where the call is a
    /// statement, since elsewhere its value was wanted, and an assignment has none.
    fn set_by_key(&self, c: &Called, d: Diagnostic) -> Diagnostic {
        let [key, value] = c.args.as_slice() else {
            return d;
        };
        if key.named || value.named {
            return d;
        }
        let of = self.text_of(Span::new(c.call.start as usize, c.name.start as usize));
        let Some(of) = of.trim_end().strip_suffix('.') else {
            return d;
        };
        let new = format!(
            "{of}[{}] = {}",
            self.text_of(key.span),
            self.text_of(value.span)
        );
        // `m.set("a", 1).set("b", 2)` goes on from the map; and `TryAdd` keeps a value that is
        // there.
        let same = c.on == Receiver::Name
            && self.close_of_call(c.name, &[key.span, value.span]) == Some(c.call.end)
            && plain(self.text_of(c.name)) != "tryadd";
        let alone = c.alone && same;
        let message = match new.contains('\n') {
            true => "set it by its key".to_string(),
            false => format!("write `{new}`"),
        };
        let edits = vec![Edit {
            span: c.call,
            replacement: new,
        }];
        match alone {
            true => d.with_certain_fix(message, edits),
            false => d.with_fix(message, edits),
        }
    }
}

/// The member a certain fix of `d` writes for `name`, and its type: `None` where there is no
/// such fix, or it writes more than a name.
pub(super) fn meant(base: &Ty, name: &Ident, d: &Diagnostic) -> Option<(String, Ty)> {
    let fix = d.fixes.first().filter(|f| f.certain)?;
    let [edit] = fix.edits.as_slice() else {
        return None;
    };
    if edit.span.start != name.span.start {
        return None;
    }
    let to = edit.replacement.as_str();
    let t = match base {
        Ty::Option(_) | Ty::Result(..) => stdlib::option_method(base, to),
        _ => stdlib::member(base, to).or_else(|| universal_member(to)),
    }?;
    Some((to.to_string(), t))
}

fn change(name: &Ident, to: String) -> Edit {
    Edit {
        span: name.span,
        replacement: to,
    }
}
