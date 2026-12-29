//! The standard library held to its rule (decision 0041) by three tests: every panic the
//! generated code and the loader can raise is in the compiler's table (`check::stdlib::
//! PANICS`); every member, called at its edges, panics only as that table allows; and
//! `docs/stdlib.md` names exactly the members the checker knows, each with its kind.
//!
//! The edge test runs programs with Node.js 22 or later, and is skipped without it unless
//! `CAIRN_REQUIRE_NODE=1` (set in CI).

use cairn_compiler::check::analyze;
use cairn_compiler::check::stdlib::{self, PanicKind, PANICS};
use cairn_compiler::check::ty::Ty;
use cairn_compiler::codegen::{self, compile};
use cairn_compiler::diag::SourceFile;
use cairn_compiler::syntax::parse_file;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Whether a message the sources raise is one the table lists: it begins with one of the
/// table's. An empty one, a message the reader couldn't find, never is.
fn listed(message: &str) -> bool {
    !message.is_empty() && PANICS.iter().any(|p| message.starts_with(p.message))
}

/// The string literals inside the last `string_const(...)` of `text`: the first piece of
/// the message handed to `panic` after it (the rest are added with `append`).
fn last_const_literals(text: &str) -> Vec<String> {
    let Some(start) = text.rfind("string_const(") else {
        return Vec::new();
    };
    let rest = &text[start + "string_const(".len()..];
    let mut depth = 1;
    let mut end = rest.len();
    for (i, c) in rest.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    end = i;
                    break;
                }
            }
            _ => {}
        }
    }
    literals(&rest[..end])
}

/// Every `"..."` in `text`, without its quotes.
fn literals(text: &str) -> Vec<String> {
    text.split('"')
        .enumerate()
        .filter(|(i, _)| i % 2 == 1)
        .map(|(_, s)| s.to_string())
        .collect()
}

/// Every panic message the code generator and the loader can raise, with where it is.
fn raised() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/codegen");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).unwrap();
        if name.ends_with(".rs") {
            // `panic_if("...")`: a message of its own.
            for piece in text.split("panic_if(\"").skip(1) {
                let message = piece.split('"').next().unwrap();
                out.push((format!("{name}: panic_if"), message.to_string()));
            }
            // A message made with `string_const` and handed to the `panic` import: its first
            // piece, the last `string_const` before the call.
            let mut from = 0;
            for (at, _) in text.match_indices("import(Import::Panic)") {
                let window = &text[from..at];
                // Only `panic_if` itself makes no message here.
                if !window.contains("fn panic_if") {
                    let found = last_const_literals(window);
                    if found.is_empty() {
                        // A message the reader can't see is one the rule can't vouch for.
                        out.push((
                            format!("{name}: panic with no message written out"),
                            String::new(),
                        ));
                    }
                    for message in found {
                        out.push((format!("{name}: panic"), message));
                    }
                }
                from = at;
            }
        } else if name == "loader.mjs" {
            // `new CairnPanic("...")` and `` new CairnPanic(`...`) ``: up to the first hole.
            for piece in text.split("new CairnPanic(").skip(1) {
                let arg = piece.trim_start();
                let quote = arg.chars().next().unwrap();
                if quote == '"' || quote == '`' {
                    let body = &arg[1..];
                    let end = body.find(quote).unwrap_or(body.len());
                    let message = body[..end].split("${").next().unwrap();
                    out.push((format!("{name}: CairnPanic"), message.to_string()));
                } else if arg.starts_with("message,") || arg.starts_with("message)") {
                    // The `panic` import's: a message the compiled code made, which the
                    // reading of the Rust sources above checks.
                } else if let Some(rest) = arg.strip_prefix("TRAPS[code] ??") {
                    // A trap's words, from `TRAPS`, read below; and the fallback after `??`.
                    let rest = rest.trim_start().trim_start_matches('`');
                    out.push((
                        format!("{name}: CairnPanic"),
                        rest.split("${").next().unwrap().to_string(),
                    ));
                } else if let Some(cond) = arg.split_once('?') {
                    // `kind === 5 ? `Assert.Fail: ...` : [...]`.
                    let rest = cond.1.trim_start();
                    let message = rest
                        .strip_prefix('`')
                        .map(|b| b.split("${").next().unwrap().to_string())
                        .unwrap_or_default();
                    out.push((format!("{name}: CairnPanic"), message));
                } else {
                    // Any other message comes from somewhere the rule can't vouch for.
                    let what: String = arg.chars().take(40).collect();
                    out.push((format!("{name}: CairnPanic({what}...)"), String::new()));
                }
            }
            // The traps' words.
            for table in ["const TRAPS = [", "const ENGINE_TRAPS = ["] {
                let start = text.find(table).unwrap() + table.len();
                let end = start + text[start..].find("];").unwrap();
                let lits = literals(&text[start..end]);
                for message in lits {
                    out.push((format!("{name}: {table}"), message));
                }
            }
        }
    }
    out
}

#[test]
fn every_panic_the_sources_raise_is_listed() {
    let found = raised();
    assert!(
        found.len() >= 12,
        "the reader found too few panics to be reading the sources: {found:?}"
    );
    let missing: Vec<_> = found.iter().filter(|(_, m)| !listed(m)).collect();
    assert!(
        missing.is_empty(),
        "these panics aren't in check::stdlib::PANICS, so decision 0041's rule doesn't say \
         they may happen:\n{missing:#?}"
    );
}

#[test]
fn a_promise_of_position_is_written_as_one() {
    for p in PANICS.iter().filter(|p| p.kind == PanicKind::Position) {
        for how in p.reached_by {
            // `Task.Race` needs a first to finish, as `xs[0]` needs a first item: the one
            // position promise reached by name (decision 0059, the maintainer's choice).
            assert!(
                how.starts_with('[')
                    || how.ends_with("At")
                    || *how == "Slice"
                    || *how == "Task.Race",
                "`{how}` reaches the position panic `{}` but isn't brackets, a name ending in \
                 `At` or `Slice`",
                p.message
            );
        }
    }
}

// ---------------------------------------------------------------------------------------
// docs/stdlib.md against the checker.

/// The members `docs/stdlib.md` lists under the section `heading`, by name, with their kind,
/// leaving out brackets, constructors and names with a dot.
fn documented(heading: &str) -> HashMap<String, String> {
    documented_all(heading)
        .into_iter()
        .filter(|(n, _)| !n.starts_with('[') && !n.contains('(') && !n.contains('.'))
        .collect()
}

/// Every name `docs/stdlib.md` lists under the section `heading`, with its kind.
fn documented_all(heading: &str) -> HashMap<String, String> {
    let text = std::fs::read_to_string(root().join("docs/stdlib.md")).unwrap();
    let start = text
        .find(&format!("\n## {heading}\n"))
        .unwrap_or_else(|| panic!("docs/stdlib.md has no section `## {heading}`"));
    let section = &text[start + 1..];
    let section = &section[..section[3..].find("\n## ").map_or(section.len(), |e| e + 3)];
    let mut out = HashMap::new();
    for line in section.lines().filter(|l| l.starts_with("| `")) {
        let cells: Vec<&str> = line.split(" | ").collect();
        let names = cells[0].trim_start_matches("| ");
        let kind = cells.get(2).copied().unwrap_or("").to_string();
        for name in names.split(", ") {
            out.insert(name.trim_matches('`').to_string(), kind.clone());
        }
    }
    out
}

fn returns_a_question(t: &Ty) -> bool {
    match t {
        Ty::Func(_, ret, _) => matches!(**ret, Ty::Option(_) | Ty::Result(..)),
        other => matches!(other, Ty::Option(_) | Ty::Result(..)),
    }
}

fn promise_kind(name: &str) -> Option<PanicKind> {
    PANICS
        .iter()
        .filter(|p| {
            matches!(
                p.kind,
                PanicKind::Position | PanicKind::Arithmetic | PanicKind::Unwrap
            )
        })
        .find(|p| p.reached_by.contains(&name))
        .map(|p| p.kind)
}

#[test]
fn the_written_list_and_the_compiler_agree() {
    let list = |t: Ty| Ty::List(Box::new(t));
    let cases: Vec<(&str, Vec<Ty>)> = vec![
        // A list of numbers has `Sum` and `ToBuffer`, a list of strings `Join`.
        ("List<T>", vec![list(Ty::Int), list(Ty::Str)]),
        ("string", vec![Ty::Str]),
        (
            "Map<K, V>",
            vec![Ty::Map(Box::new(Ty::Str), Box::new(Ty::Int))],
        ),
        ("Set<T>", vec![Ty::Set(Box::new(Ty::Int))]),
        ("Deque<T>", vec![Ty::Deque(Box::new(Ty::Int))]),
        ("Buffer<T> and Bytes", vec![Ty::Buffer(Box::new(Ty::Byte))]),
    ];
    for (heading, types) in cases {
        let doc = documented(heading);
        let mut known: HashMap<String, Ty> = HashMap::new();
        for t in &types {
            for (name, ty) in stdlib::members(t).unwrap() {
                known.insert(name.to_string(), ty);
            }
        }
        let doc_names: BTreeSet<&String> = doc.keys().collect();
        let known_names: BTreeSet<&String> = known.keys().collect();
        assert_eq!(
            doc_names, known_names,
            "docs/stdlib.md's `## {heading}` and the checker's table (check/stdlib.rs) list \
             different members"
        );
        for (name, kind) in &doc {
            let ty = &known[name];
            let question = returns_a_question(ty);
            assert_eq!(
                kind == "question",
                question,
                "{heading}: `{name}` is written down as `{kind}`, and its type is `{ty}`"
            );
            let promise = promise_kind(name);
            assert_eq!(
                kind == "position",
                promise == Some(PanicKind::Position),
                "{heading}: `{name}` is written down as `{kind}`, and check::stdlib::PANICS \
                 says {promise:?}"
            );
            assert_eq!(
                kind == "arithmetic",
                promise == Some(PanicKind::Arithmetic),
                "{heading}: `{name}` is written down as `{kind}`, and check::stdlib::PANICS \
                 says {promise:?}"
            );
        }
    }
    // `Option` and `Result`, `Math`, and the static members.
    let doc = documented("Option<T> and Result<T, E>");
    for name in ["Map", "AndThen", "OrElse"] {
        assert!(doc.contains_key(name), "docs/stdlib.md lacks `{name}`");
        let opt = Ty::Option(Box::new(Ty::Int));
        assert!(stdlib::option_method(&opt, name).is_some(), "{name}");
    }
    // A `Result`'s own: its error changed (decision 0066).
    assert!(doc.contains_key("MapErr"), "docs/stdlib.md lacks `MapErr`");
    let res = Ty::Result(Box::new(Ty::Int), Box::new(Ty::Str));
    assert!(stdlib::option_method(&res, "MapErr").is_some());
    assert!(stdlib::option_method(&Ty::Option(Box::new(Ty::Int)), "MapErr").is_none());
    assert_eq!(doc.get("Unwrap").map(String::as_str), Some("Unwrap"));
    let numbers = documented_all("Numbers");
    for name in stdlib::MATH {
        let full = format!("Math.{name}");
        let kind = numbers
            .get(&full)
            .unwrap_or_else(|| panic!("docs/stdlib.md's `## Numbers` lacks `{full}`"));
        let want = if promise_kind(&full) == Some(PanicKind::Arithmetic) {
            "arithmetic"
        } else {
            "—"
        };
        assert_eq!(kind, want, "`{full}`");
    }
    for name in ["int.Parse", "long.Parse", "double.Parse"] {
        assert_eq!(
            numbers.get(name).map(String::as_str),
            Some("question"),
            "{name}"
        );
    }
    let strings = documented_all("string");
    assert_eq!(
        strings.get("string.FromCode").map(String::as_str),
        Some("question")
    );
    let text = std::fs::read_to_string(root().join("docs/stdlib.md")).unwrap();
    for name in ["Console.Print", "Assert.Equal"] {
        assert!(text.contains(name), "docs/stdlib.md lacks `{name}`");
    }
}

/// The enum cases in a line: `Text(string Text), Tool(string Name)`, or `Busy,`.
fn cases(line: &str) -> BTreeSet<String> {
    let mut depth = 0;
    line.split_inclusive(['(', ')', ',', '}'])
        .filter_map(|part| {
            let name = part.trim_end_matches(['(', ')', ',', '}']).trim();
            let outside = depth == 0;
            depth += i32::from(part.ends_with('(')) - i32::from(part.ends_with(')'));
            let is_name =
                name.starts_with(char::is_uppercase) && name.chars().all(char::is_alphanumeric);
            (outside && is_name).then(|| name.to_string())
        })
        .collect()
}

/// The names the recommender declares itself: its records, their fields, its functions and
/// its constants. Read line by line, as the app is written: one declaration to a line, a
/// record's fields one to a line.
fn declared(code: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut in_record = false;
    for line in code.lines().map(str::trim) {
        if line.starts_with("//") {
            continue;
        }
        let line = line.strip_prefix("public ").unwrap_or(line);
        if let Some(rest) = line.strip_prefix("record ") {
            let (name, params) = rest.split_once('(').unwrap_or((rest, ""));
            out.insert(name.trim().to_string());
            for p in params.split(',') {
                if let Some(field) = p.trim().trim_end_matches(");").split(' ').next_back() {
                    out.insert(field.trim_end_matches(')').to_string());
                }
            }
            in_record = !line.contains(')');
            continue;
        }
        if in_record {
            if let Some(field) = line
                .trim_end_matches(',')
                .trim_end_matches(");")
                .split(' ')
                .next_back()
            {
                out.insert(field.to_string());
            }
            in_record = !line.ends_with(");");
            continue;
        }
        if let Some(rest) = line.strip_prefix("let ") {
            out.insert(rest.split(' ').next().unwrap_or("").to_string());
            continue;
        }
        // `Type Name(`: a function.
        let keywords = ["if", "foreach", "return", "var", "match", "using"];
        if let Some((head, _)) = line.split_once('(') {
            let words: Vec<&str> = head.split(' ').collect();
            if words.len() >= 2 && !keywords.contains(&words[0]) {
                out.insert(words[words.len() - 1].to_string());
            }
        }
    }
    out
}

/// Every member the film recommender calls is on the list: decision 0041's first source.
#[test]
fn the_recommender_uses_only_what_is_written_down() {
    // The names the page's tables list as members, up to the namespaces (Std.Crypto's
    // names aren't members of anything built).
    let text = std::fs::read_to_string(root().join("docs/stdlib.md")).unwrap();
    let tables = &text[..text.find("\n## Namespaces under Std").unwrap()];
    let mut members = BTreeSet::new();
    for line in tables.lines().filter(|l| l.starts_with("| `")) {
        let first = line.trim_start_matches("| ").split(" | ").next().unwrap();
        for name in first.split(", ") {
            let name = name.trim_matches('`');
            let name = name.rsplit('.').next().unwrap();
            members.insert(name.split('(').next().unwrap().to_string());
        }
    }
    // Those of a namespace are in the page made from the library's own source.
    let page = std::fs::read_to_string(root().join("docs/standard-library.md")).unwrap();
    let mut in_type = false;
    for line in page.lines() {
        if let Some(rest) = line.strip_prefix("- `") {
            // `static Body Json<T>(T value)`, or `long UnixMilliseconds`.
            let head = rest.split('`').next().unwrap().split('(').next().unwrap();
            let head = match head.strip_suffix('>') {
                Some(generic) => &generic[..generic.rfind('<').unwrap()],
                None => head,
            };
            members.insert(head.rsplit(' ').next().unwrap().to_string());
        } else if line.starts_with("```") {
            in_type = line == "```text";
        } else if in_type {
            // A record's fields, or an enum's cases.
            members.extend(declared(line));
            members.extend(cases(line));
        }
    }
    let src = root().join("apps/films/src");
    if !src.is_dir() {
        // A repository of its own (decision 0136): CI fetches it, and has to.
        assert!(std::env::var_os("CI").is_none(), "scripts/fetch-films.sh");
        return eprintln!("needs scripts/fetch-films.sh: skipped");
    }
    let mut own = BTreeSet::new();
    let mut called = BTreeSet::new();
    for entry in std::fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "crn") {
            continue;
        }
        let code = std::fs::read_to_string(&path).unwrap();
        own.extend(declared(&code));
        for line in code.lines().filter(|l| l.contains("enum ")) {
            own.extend(cases(line.split_once('{').map_or("", |(_, rest)| rest)));
        }
        for line in code.lines().map(str::trim) {
            if line.starts_with("//") || line.starts_with("using ") {
                continue;
            }
            // What a function uses is a capability, not a member.
            let line = line.split("uses ").next().unwrap();
            // `x.Name`: a member of something (a range's `..` isn't one).
            for piece in line.replace("..", " ").split('.').skip(1) {
                let name: String = piece.chars().take_while(|c| c.is_alphanumeric()).collect();
                if name.chars().next().is_some_and(char::is_uppercase) {
                    called.insert(name);
                }
            }
        }
    }
    assert!(
        called.len() > 20,
        "found too few calls to be reading the app: {called:?}"
    );
    // The app's own name is its own only when no member of the library has it.
    let stdlib_names: BTreeSet<String> = ["List", "string", "Map", "Set", "Deque", "Buffer"]
        .iter()
        .flat_map(|k| type_of(k))
        .flat_map(|t| stdlib::members(&t).unwrap())
        .map(|(n, _)| n.to_string())
        .collect();
    let missing: Vec<&String> = called
        .iter()
        .filter(|n| !(own.contains(*n) && !stdlib_names.contains(*n)))
        .filter(|n| !members.contains(*n))
        .collect();
    assert!(
        missing.is_empty(),
        "the film recommender calls members docs/stdlib.md doesn't list: {missing:?}"
    );
}

// ---------------------------------------------------------------------------------------
// Every member at its edges.

fn node() -> Option<String> {
    let node = std::env::var("CAIRN_NODE").unwrap_or_else(|_| "node".into());
    let ok = Command::new(&node)
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .trim_start_matches('v')
                .split('.')
                .next()?
                .parse::<u32>()
                .ok()
        })
        .is_some_and(|major| major >= 22);
    if ok {
        Some(node)
    } else if std::env::var("CAIRN_REQUIRE_NODE").is_ok_and(|v| v == "1") {
        panic!("CAIRN_REQUIRE_NODE=1 but Node.js 22+ isn't available as `{node}`");
    } else {
        None
    }
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Builds and runs `src`: its exit code and what it wrote to stderr.
fn run(node: &str, src: &str) -> (i32, String) {
    let (file, mut diags) = parse_file(src);
    let analysis = analyze(&file, src);
    diags.extend(analysis.diags.iter().cloned());
    let source = SourceFile::new("edges.crn".to_string(), src.to_string());
    let errors: Vec<String> = diags
        .iter()
        .filter(|d| d.is_error())
        .map(|d| d.render(&source))
        .collect();
    assert!(errors.is_empty(), "{src}\n{}", errors.join("\n"));
    let wasm = compile(&file, &analysis).unwrap_or_else(|ds| {
        panic!(
            "{src}\n{}",
            ds.iter()
                .map(|d| d.render(&source))
                .collect::<Vec<_>>()
                .join("\n")
        )
    });
    let dir = std::env::temp_dir().join(format!(
        "cairn-stdlib-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.wasm"), &wasm).unwrap();
    std::fs::write(dir.join("p.mjs"), codegen::loader_js("p.wasm")).unwrap();
    let out = Command::new(node).arg(dir.join("p.mjs")).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// Each member's calls at its edges: empty, negative, out of range and very large. Every
/// member of the checker's table for these types has an entry (the test fails otherwise).
const EDGES: &[(&str, &str, &[&str])] = &[
    ("List", "Count", &["E.Count"]),
    ("List", "IsEmpty", &["E.IsEmpty"]),
    ("List", "Add", &["L().Add(1)"]),
    (
        "List",
        "InsertAt",
        &["L().InsertAt(-1, 1)", "L().InsertAt(9, 1)"],
    ),
    ("List", "Get", &["L().Get(-1)", "L().Get(9)", "E.Get(0)"]),
    ("List", "RemoveAt", &["L().RemoveAt(-1)", "E.RemoveAt(0)"]),
    ("List", "RemoveLast", &["E.RemoveLast()"]),
    ("List", "Clear", &["E.Clear()"]),
    ("List", "First", &["E.First()"]),
    ("List", "Last", &["E.Last()"]),
    ("List", "Contains", &["E.Contains(1)"]),
    ("List", "IndexOf", &["E.IndexOf(1)"]),
    ("List", "Slice", &["L().Slice(2..1)", "L().Slice(0..99)"]),
    ("List", "Reverse", &["E.Reverse()"]),
    ("List", "Indexed", &["E.Indexed()"]),
    ("List", "ToSet", &["E.ToSet()"]),
    ("List", "Where", &["E.Where(x => x > 0)"]),
    ("List", "Select", &["E.Select(x => x + 1)"]),
    (
        "List",
        "SelectMany",
        &["E.SelectMany(x => [x])", "L().SelectMany(x => E)"],
    ),
    ("List", "Any", &["E.Any(x => true)"]),
    ("List", "All", &["E.All(x => false)"]),
    ("List", "Find", &["E.Find(x => true)"]),
    ("List", "FindIndex", &["E.FindIndex(x => true)"]),
    ("List", "CountWhere", &["E.CountWhere(x => true)"]),
    ("List", "ForEach", &["E.ForEach(x => Console.Write(\"\"))"]),
    ("List", "Fold", &["E.Fold(0, (a, x) => a + x)"]),
    ("List", "GroupBy", &["E.GroupBy(x => x % 2)"]),
    ("List", "CountBy", &["E.CountBy(x => x % 2)"]),
    ("List", "Zip", &["E.Zip(L())", "L().Zip(E)"]),
    ("List", "Distinct", &["E.Distinct()"]),
    (
        "List",
        "Chunk",
        &[
            "L().Chunk(0)",
            "L().Chunk(-5)",
            "L().Chunk(2147483647)",
            "E.Chunk(3)",
        ],
    ),
    ("List", "Partition", &["E.Partition(x => true)"]),
    ("List", "MinBy", &["E.MinBy(x => x)"]),
    ("List", "MaxBy", &["E.MaxBy(x => x)"]),
    ("List", "SortBy", &["L().SortBy(x => -x)"]),
    ("List", "Min", &["E.Min()"]),
    ("List", "Max", &["E.Max()"]),
    ("List", "Sort", &["E.Sort()"]),
    ("List", "Sum", &["E.Sum()", "[2147483647, 1].Sum()"]),
    ("List", "Join", &["S.Join(\"\")"]),
    ("List", "ToBuffer", &["E.ToBuffer()"]),
    ("string", "Length", &["\"\".Length"]),
    ("string", "IsEmpty", &["\"\".IsEmpty"]),
    ("string", "Contains", &["\"\".Contains(\"\")"]),
    ("string", "StartsWith", &["\"\".StartsWith(\"x\")"]),
    ("string", "EndsWith", &["\"\".EndsWith(\"x\")"]),
    ("string", "IndexOf", &["\"\".IndexOf(\"x\")"]),
    (
        "string",
        "Slice",
        &["\"ab\".Slice(1..0)", "\"ab\".Slice(0..9)"],
    ),
    ("string", "ToUpper", &["\"\".ToUpper()"]),
    ("string", "ToLower", &["\"\".ToLower()"]),
    ("string", "Trim", &["\"\".Trim()"]),
    ("string", "TrimStart", &["\"\".TrimStart()"]),
    ("string", "TrimEnd", &["\"\".TrimEnd()"]),
    ("string", "Replace", &["\"\".Replace(\"\", \"x\")"]),
    (
        "string",
        "Repeat",
        &["\"ab\".Repeat(-1)", "\"\".Repeat(2147483647)"],
    ),
    ("string", "PadLeft", &["\"ab\".PadLeft(-1)"]),
    ("string", "PadRight", &["\"ab\".PadRight(-1)"]),
    (
        "string",
        "Split",
        &["\"\".Split(\"\")", "\"a\".Split(\"\")"],
    ),
    ("string", "Get", &["\"\".Get(0)", "\"ab\".Get(-1)"]),
    ("string", "CodeAt", &["\"\".CodeAt(0)", "\"ab\".CodeAt(-1)"]),
    (
        "string",
        "Runes",
        &["\"\".Runes()", "\"\\u{d83d}\".Runes()"],
    ),
    (
        "string",
        "ToBytes",
        &["\"\".ToBytes()", "\"\\u{d83d}\".ToBytes()"],
    ),
    ("Map", "Count", &["M().Count"]),
    ("Map", "IsEmpty", &["M().IsEmpty"]),
    ("Map", "Keys", &["M().Keys"]),
    ("Map", "Values", &["M().Values"]),
    ("Map", "Get", &["M().Get(\"x\")"]),
    ("Map", "ContainsKey", &["M().ContainsKey(\"x\")"]),
    ("Map", "Remove", &["M().Remove(\"x\")"]),
    ("Map", "Clear", &["M().Clear()"]),
    ("Set", "Count", &["Set<int>().Count"]),
    ("Set", "IsEmpty", &["Set<int>().IsEmpty"]),
    ("Set", "Add", &["Set<int>().Add(1)"]),
    ("Set", "Remove", &["Set<int>().Remove(1)"]),
    ("Set", "Contains", &["Set<int>().Contains(1)"]),
    ("Set", "Clear", &["Set<int>().Clear()"]),
    ("Set", "ToList", &["Set<int>().ToList()"]),
    ("Deque", "Count", &["Deque<int>().Count"]),
    ("Deque", "IsEmpty", &["Deque<int>().IsEmpty"]),
    ("Deque", "PushBack", &["Deque<int>().PushBack(1)"]),
    ("Deque", "PushFront", &["Deque<int>().PushFront(1)"]),
    ("Deque", "PopFront", &["Deque<int>().PopFront()"]),
    ("Deque", "PopBack", &["Deque<int>().PopBack()"]),
    ("Deque", "PeekFront", &["Deque<int>().PeekFront()"]),
    ("Deque", "PeekBack", &["Deque<int>().PeekBack()"]),
    ("Deque", "Clear", &["Deque<int>().Clear()"]),
    ("Deque", "ToList", &["Deque<int>().ToList()"]),
    ("Buffer", "Count", &["Bytes(-1).Count"]),
    ("Buffer", "IsEmpty", &["Bytes(0).IsEmpty"]),
    ("Buffer", "Fill", &["Bytes(0).Fill(1)"]),
    (
        "Buffer",
        "Slice",
        &["Bytes(2).Slice(1..0)", "Bytes(2).Slice(0..9)"],
    ),
    (
        "Buffer",
        "CopyFrom",
        &["Bytes(1).CopyFrom(Bytes(5))", "Bytes(5).CopyFrom(Bytes(0))"],
    ),
    ("Buffer", "ToList", &["Bytes(0).ToList()"]),
    ("Buffer", "Free", &["Bytes(0).Free()"]),
    ("Buffer", "Get", &["Bytes(0).Get(0)", "Bytes(2).Get(-1)"]),
    ("Buffer", "ToText", &["Bytes(0).ToText()"]),
    ("Option", "Map", &["O.Map(x => x + 1)", "R.Map(x => x + 1)"]),
    (
        "Option",
        "AndThen",
        &["O.AndThen(x => Some(x))", "R.AndThen(x => Ok(x))"],
    ),
    (
        "Option",
        "OrElse",
        &["O.OrElse(() => None)", "R.OrElse(e => Err(e))"],
    ),
    ("Option", "MapErr", &["R.MapErr(e => e.Length)"]),
    ("Option", "Unwrap", &["O.Unwrap()", "R.Unwrap()"]),
    ("Math", "Math.PI", &["Math.PI"]),
    ("Math", "Math.E", &["Math.E"]),
    ("Math", "Math.Sqrt", &["Math.Sqrt(-1.0)"]),
    ("Math", "Math.Floor", &["Math.Floor(-0.5)"]),
    ("Math", "Math.Ceil", &["Math.Ceil(1e308)"]),
    ("Math", "Math.Round", &["Math.Round(2.5)"]),
    ("Math", "Math.Pow", &["Math.Pow(0.0, -1.0)"]),
    ("Math", "Math.Log", &["Math.Log(0.0)", "Math.Log(-1.0)"]),
    ("Math", "Math.Exp", &["Math.Exp(1000.0)"]),
    (
        "Math",
        "Math.Abs",
        &["Math.Abs(-2147483647 - 1)", "Math.Abs(-0.0)"],
    ),
    ("Math", "Math.Min", &["Math.Min(-2147483647 - 1, 0)"]),
    ("Math", "Math.Max", &["Math.Max(0.0 / 0.0, 1.0)"]),
    (
        "static",
        "string.FromCode",
        &["string.FromCode(-1)", "string.FromCode(70000)"],
    ),
    (
        "static",
        "int.Parse",
        &["int.Parse(\"\")", "int.Parse(\"99999999999\")"],
    ),
    ("static", "long.Parse", &["long.Parse(\"x\")"]),
    ("static", "double.Parse", &["double.Parse(\"1e999\")"]),
];

const PRELUDE: &str = "let E: List<int> = [];\nlet S: List<string> = [];\nList<int> L() => [1, 2, 3];\nMap<string, int> M() => [:];\nlet O: int? = None;\nlet R: Result<int, string> = Err(\"e\");\n";

/// `call` as a statement: printed if it gives a value, so that it is used.
fn stmt(kind: &str, name: &str, call: &str) -> String {
    let void = type_of(kind)
        .iter()
        .any(|t| matches!(stdlib::member(t, name), Some(Ty::Func(_, ret, _)) if *ret == Ty::Void));
    if void {
        format!("{call};\n")
    } else {
        format!("Console.Print({call});\n")
    }
}

fn type_of(name: &str) -> Vec<Ty> {
    match name {
        "List" => vec![Ty::List(Box::new(Ty::Int)), Ty::List(Box::new(Ty::Str))],
        "string" => vec![Ty::Str],
        "Map" => vec![Ty::Map(Box::new(Ty::Str), Box::new(Ty::Int))],
        "Set" => vec![Ty::Set(Box::new(Ty::Int))],
        "Deque" => vec![Ty::Deque(Box::new(Ty::Int))],
        _ => vec![Ty::Buffer(Box::new(Ty::Byte))],
    }
}

#[test]
fn every_member_has_its_edges_written_down() {
    let has = |kind: &str, name: &str| EDGES.iter().any(|(k, n, _)| *k == kind && *n == name);
    for name in ["Map", "AndThen", "OrElse", "Unwrap"] {
        assert!(
            has("Option", name),
            "`Option.{name}` has no calls at its edges"
        );
    }
    for name in stdlib::MATH {
        assert!(
            has("Math", &format!("Math.{name}")),
            "`Math.{name}` has no calls at its edges"
        );
    }
    for name in ["string.FromCode", "int.Parse", "long.Parse", "double.Parse"] {
        assert!(has("static", name), "`{name}` has no calls at its edges");
    }
    for kind in ["List", "string", "Map", "Set", "Deque", "Buffer"] {
        for t in type_of(kind) {
            for (name, _) in stdlib::members(&t).unwrap() {
                assert!(
                    EDGES.iter().any(|(k, n, _)| *k == kind && *n == name),
                    "`{kind}.{name}` has no calls at its edges in tests/stdlib.rs"
                );
            }
        }
    }
}

#[test]
fn every_member_at_its_edges_panics_only_as_the_rule_allows() {
    let Some(node) = node() else {
        eprintln!("skipped: no Node.js 22+");
        return;
    };
    // The members that may not panic, all in one program: it must reach its end.
    let mut calm = String::from(PRELUDE);
    for (kind, name, calls) in EDGES {
        if promise_kind(name).is_some() {
            continue;
        }
        for call in *calls {
            calm.push_str(&stmt(kind, name, call));
        }
    }
    calm.push_str("Console.Print(\"reached the end\");\n");
    let (code, stderr) = run(&node, &calm);
    assert_eq!(
        code, 0,
        "a member that the rule says can't panic did:\n{stderr}\n{calm}"
    );
    // Each call of a promise alone: it may panic, but only as the table says it can.
    for (kind, name, calls) in EDGES {
        let Some(promise) = promise_kind(name) else {
            continue;
        };
        for call in *calls {
            let src = format!("{PRELUDE}{}", stmt(kind, name, call));
            let (code, stderr) = run(&node, &src);
            if code == 0 {
                continue;
            }
            let message = stderr.strip_prefix("panic: ").unwrap_or(&stderr);
            let allowed = PANICS.iter().any(|p| {
                p.kind == promise && p.reached_by.contains(name) && message.starts_with(p.message)
            });
            assert!(
                allowed,
                "`{kind}.{name}`: `{call}` panicked in a way check::stdlib::PANICS doesn't \
                 allow it:\n{stderr}"
            );
        }
    }
}
