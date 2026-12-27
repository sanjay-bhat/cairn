//! A type as the JSON Schema a model is asked to answer in (decision 0114): what
//! `Host.JsonSchema<T>()` gives.
//!
//! The schema says what `Json.Read<T>` takes when it reads strictly, in the few words every
//! provider's structured output takes. Each rule here is some provider's, read on
//! 24 December 2026, and all of them hold at once, so one text goes to any of them:
//!
//! - The root is an object, never a choice (OpenAI). A type that isn't a record is asked for
//!   as `{"value": ...}`, and `wrapped` says so to the library, which takes it out again.
//! - Every object is closed and lists every property as required. A `T?` is a choice of its
//!   type and `null`.
//! - `anyOf` and never `oneOf` (Anthropic), with nothing beside it but a description. The
//!   case of an enum is an `enum` of one name and not a `const`, which Google's page doesn't
//!   have.
//! - No maps and no type that holds itself (Anthropic), at most ten levels (OpenAI), at most
//!   16 choices (Anthropic's models up to 5.5), at most 1,000 names of cases (OpenAI).
//! - Each type is written out where it is used, with no `$ref`, so a text has a limit too.
//!
//! What the words can't say, a description does (a `byte`) or the reader does: a whole
//! number past 32 bits is an `integer` here, and `Json.Read` refuses it for an `int`. A
//! `long` is an `integer` too, not a string: the answer comes as text, and the reader keeps
//! every digit of it past 2^53.

use crate::check::std_ns;
use crate::check::symbols::{self, DefKind, Symbols, TypeDef};
use crate::check::ty::Ty;
use crate::diag::{json_str, Span};
use crate::syntax::ast::{File, ItemKind, Param, TopDecl};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

#[cfg(test)]
pub(crate) mod tests;

/// The property a type that isn't a record is asked for under.
const VALUE: &str = "value";
/// Objects and arrays inside each other, the root included.
const LEVELS: usize = 10;
/// Places where the answer is one of several shapes: a `T?`, or an enum with data.
const CHOICES: usize = 16;
/// Names of cases in one schema, `null` and each `kind` included.
const CASES: usize = 1_000;
/// An enum of more than 250 cases may have names of this many characters in all.
const LONG_ENUM: (usize, usize) = (250, 15_000);
/// Bytes of a schema, its descriptions aside: whether a type is taken can't turn on what its
/// comments say.
const SIZE: usize = 100_000;
/// Types written inside one type's name, `Box<List<int>>` having three.
const PARTS: usize = 1_000;
/// Characters of one doc comment that are sent.
const DOC: usize = 1_000;

/// Why a type has no schema: `what` finishes "a model can't be asked for a `T`: ", and names
/// the field by its path; `instead` says what to write.
#[derive(Clone, Debug, PartialEq)]
pub struct Refused {
    pub what: String,
    pub instead: String,
    /// Whether it is something only the program has, which no model could make: an opaque
    /// type, a class, an interface's value or a secret, or something holding one. A tool may
    /// take one all the same, from the program (decision 0128).
    pub ours: bool,
}

/// What `///` says of each record, enum, field and case, by its name: `Review`,
/// `Review.Stars`, `Mood.Mixed`, `Mood.Mixed.Reason`. With what has been made of them: a
/// program may ask for one large type hundreds of times, or give it to as many tools, and
/// making it each time held the compiler for minutes (Phase 6's security audit, 6-2).
#[derive(Default)]
pub struct Docs(HashMap<String, String>, RefCell<Made>);

/// The records and enums written so far, and the types refused.
#[derive(Default)]
struct Made {
    parts: HashMap<Ty, Rc<Part>>,
    refused: HashMap<Ty, Refused>,
    /// Bytes in both.
    held: usize,
}

/// More than this, and what is made is let go of and begun again.
const HELD: usize = 16_000_000;

/// What stands for one record or enum, with nothing of the field that holds it.
struct Part {
    text: String,
    described: usize,
    choices: usize,
    cases: usize,
    /// How many levels of objects and arrays it has.
    levels: usize,
}

impl Made {
    fn room(&mut self, bytes: usize) {
        self.held += bytes;
        if self.held > HELD {
            *self = Made {
                held: bytes,
                ..Made::default()
            };
        }
    }
}

impl Docs {
    /// Those of a program, its declarations under the names its types have.
    pub fn of(file: &File) -> Docs {
        let mut docs = Docs::default();
        for decl in &file.decls {
            let TopDecl::Item(item) = decl else { continue };
            match &item.kind {
                ItemKind::Record(r) => {
                    docs.add(r.name.name.clone(), &item.doc);
                    docs.fields(&r.name.name, &r.params);
                }
                ItemKind::Enum(e) => {
                    docs.add(e.name.name.clone(), &item.doc);
                    for c in &e.cases {
                        let case = format!("{}.{}", e.name.name, c.name.name);
                        docs.add(case.clone(), &c.doc);
                        docs.fields(&case, c.params.as_deref().unwrap_or_default());
                    }
                }
                // What a model is told of a tool (decision 0125); its parameters' comments
                // are those of the record of its arguments.
                ItemKind::Function(f) => docs.add(f.name.name.clone(), &item.doc),
                _ => {}
            }
        }
        docs
    }

    fn fields(&mut self, owner: &str, params: &[Param]) {
        for p in params {
            self.add(format!("{owner}.{}", p.name.name), &p.doc);
        }
    }

    /// Kept trimmed, and cut where it is long: it is sent, and paid for, with every question.
    fn add(&mut self, name: String, doc: &Option<String>) {
        let Some(doc) = doc.as_deref().map(str::trim).filter(|d| !d.is_empty()) else {
            return;
        };
        let kept = match doc.char_indices().nth(DOC) {
            Some((end, _)) => format!("{}…", doc[..end].trim_end()),
            None => doc.to_string(),
        };
        // A type declared twice is an error already said; the first is the one that counts.
        self.0.entry(name).or_insert(kept);
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }
}

/// Whether `t` is asked for as `{"value": ...}`: whatever isn't a record, since the root has
/// to be an object of named properties.
pub fn wrapped(t: &Ty, syms: &Symbols) -> bool {
    !matches!(t, Ty::Named(n, _) if syms.types.get(n).is_some_and(|d| d.kind == DefKind::Record))
}

/// The schema of `t`, or why it has none. The same type gives the same text, always. Whether
/// it has one doesn't depend on `docs`, so the checker, which has none, says what the code
/// generator will find.
pub fn of(t: &Ty, syms: &Symbols, docs: &Docs) -> Result<String, Refused> {
    if let Some(no) = docs.1.borrow().refused.get(t) {
        return Err(no.clone());
    }
    let made = write(t, syms, docs).map_err(|no| match no.ours {
        true => no,
        // Something else was wrong first, but no model could make it whatever that is.
        false => ours_in(t, syms).unwrap_or(no),
    });
    if let Err(no) = &made {
        let mut kept = docs.1.borrow_mut();
        kept.room(no.what.len() + no.instead.len());
        kept.refused.insert(t.clone(), no.clone());
    }
    made
}

fn write(t: &Ty, syms: &Symbols, docs: &Docs) -> Result<String, Refused> {
    let mut w = Writer {
        syms,
        docs,
        out: String::new(),
        described: 0,
        choices: 0,
        cases: 0,
        deepest: 0,
        inside: Vec::new(),
        path: vec![t.to_string()],
    };
    if wrapped(t, syms) {
        w.out.push_str("{\"type\":\"object\",\"properties\":{");
        w.out.push_str(&format!("{}:", json_str(VALUE)));
        w.value(t, None, 1)?;
        w.out.push_str(&format!(
            "}},\"required\":[{}],\"additionalProperties\":false}}",
            json_str(VALUE)
        ));
    } else {
        w.value(t, None, 0)?;
    }
    Ok(w.out)
}

struct Writer<'a> {
    syms: &'a Symbols,
    docs: &'a Docs,
    out: String,
    /// How much of `out` is descriptions.
    described: usize,
    choices: usize,
    cases: usize,
    /// The most levels there have been anywhere since this was last set to 0.
    deepest: usize,
    /// The records and enums being written, the outermost first.
    inside: Vec<Ty>,
    /// Where this is, in the names the program gave: `Review`, `.Items`, `[]`, `.Price`.
    path: Vec<String>,
}

type R = Result<(), Refused>;

impl Writer<'_> {
    /// `{...}`, the schema of a value of `t`. `about` is what is said of the field that holds
    /// it, and `above` how many objects and arrays it is in.
    fn value(&mut self, t: &Ty, about: Option<&str>, above: usize) -> R {
        let (t, optional) = match t {
            Ty::Option(x) if matches!(**x, Ty::Option(_)) => {
                return self.refuse(
                    t,
                    "`None` and `Some(None)` would both be `null`",
                    "use one `?`, or an enum with a case for each",
                );
            }
            Ty::Option(x) => (&**x, true),
            _ => (t, false),
        };
        let def = match t {
            Ty::Named(n, _) => self.syms.types.get(n).cloned(),
            _ => None,
        };
        let has_data = |d: &TypeDef| d.cases.iter().any(|c| c.fields.is_some());
        let choice = def
            .as_ref()
            .is_some_and(|d| d.kind == DefKind::Enum && has_data(d));
        self.out.push('{');
        self.describe(t, def.as_deref(), about, choice);
        if optional || choice {
            self.choices += 1;
            if self.choices > CHOICES {
                return self.too_much(
                    &format!("is the {}th place with a choice", self.choices),
                    &format!("a schema every provider takes has at most {CHOICES}, counting each `T?` and each enum with data wherever it is used"),
                    "make some of them plain types, or ask for the parts one at a time",
                );
            }
            self.out.push_str("\"anyOf\":[");
        }
        if optional && !choice {
            self.out.push('{');
        }
        match &def {
            Some(d) => self.named(t, d, above)?,
            None => self.plain(t, above)?,
        }
        if optional {
            self.out.push_str(if choice { "," } else { "}," });
            self.out.push_str("{\"type\":\"null\"}");
        }
        if optional || choice {
            self.out.push(']');
        }
        self.out.push('}');
        if self.out.len() - self.described > SIZE {
            return self.too_much(
                &format!("is where the schema goes past {SIZE} characters"),
                "each type is written out wherever it is used",
                "ask for the parts one at a time",
            );
        }
        Ok(())
    }

    /// `"description":...`: what is said of the field, then of its type, then of the cases of
    /// an enum with no data, which have no object of their own to say it in.
    fn describe(&mut self, t: &Ty, def: Option<&TypeDef>, about: Option<&str>, choice: bool) {
        let mut said: Vec<String> = about.iter().map(|a| a.to_string()).collect();
        if *t == Ty::Byte {
            said.push("A whole number from 0 to 255.".into());
        }
        if let Some(d) = def {
            said.extend(self.docs.get(&d.name).map(str::to_string));
            for c in d.cases.iter().filter(|_| !choice) {
                if let Some(doc) = self.docs.get(&format!("{}.{}", d.name, c.name)) {
                    let line: Vec<&str> = doc.split_whitespace().collect();
                    said.push(format!("{}: {}", c.name, line.join(" ")));
                }
            }
        }
        self.description(&said.join("\n"));
    }

    fn description(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let before = self.out.len();
        self.out
            .push_str(&format!("\"description\":{},", json_str(text)));
        self.described += self.out.len() - before;
    }

    /// The words for a type the language has.
    fn plain(&mut self, t: &Ty, above: usize) -> R {
        let word = match t {
            Ty::Int | Ty::Byte | Ty::Long => "integer",
            Ty::Float | Ty::Double => "number",
            Ty::Bool => "boolean",
            Ty::Str => "string",
            Ty::List(x) => {
                self.level(above)?;
                self.out.push_str("\"type\":\"array\",\"items\":");
                return self.at("[]".into(), |w| w.value(x, None, above + 1));
            }
            // Something already said to be wrong.
            Ty::Unknown => return Ok(()),
            _ => {
                let (why, instead) = no_words(t);
                return self.refuse(t, why, instead);
            }
        };
        self.out.push_str(&format!("\"type\":\"{word}\""));
        Ok(())
    }

    /// The words for a record, or for an enum: `d` is what `t` names.
    fn named(&mut self, t: &Ty, d: &TypeDef, above: usize) -> R {
        let Ty::Named(name, args) = t else {
            return Ok(());
        };
        if name == symbols::PATCH && d.span == Span::new(0, 0) {
            return self.refuse(
                t,
                "an answer can't leave a property out, which is how `Keep` is said",
                "use a `T?`, or an enum of your own",
            );
        }
        if let Some((why, instead)) = only_ours(d) {
            let no = self.refuse(t, why, instead);
            return no.map_err(|no| Refused { ours: true, ..no });
        }
        if name == "Instant" && std_ns::is_std(d.span) {
            return self.refuse(
                t,
                "a moment has no form in a schema that every provider takes",
                "ask for a `string`, say in its doc comment that it is like `2026-01-31T09:00:00Z`, and read it with `Instant.Parse`",
            );
        }
        if self.again(t, above) {
            return Ok(());
        }
        if self.inside.contains(t) {
            return self.too_much(
                &format!("is a `{t}` inside a `{t}`"),
                "not every provider takes a type that holds itself",
                "use a list of records that each name their parent, by an id",
            );
        }
        // `record Nest<T>(Nest<(T, T)>? Inner)` is a new and larger type at each level.
        if t.parts_up_to(PARTS) > PARTS {
            return self.too_much(
                "is a type too large to write out",
                "",
                "use a record that isn't generic",
            );
        }
        self.inside.push(t.clone());
        let before = (self.out.len(), self.described, self.choices, self.cases);
        let deepest = std::mem::replace(&mut self.deepest, above);
        let filled: Vec<(String, Ty)> = d
            .generics
            .iter()
            .cloned()
            .zip(args.iter().cloned())
            .collect();
        if d.kind == DefKind::Record {
            let fields: Vec<(&str, Ty)> = d
                .fields
                .iter()
                .map(|f| (f.name.as_str(), f.ty.subst(&filled)))
                .collect();
            self.object(&d.name, None, &fields, above)?;
        } else {
            self.enumeration(d, &filled, above)?;
        }
        self.inside.pop();
        let part = Part {
            text: self.out[before.0..].to_string(),
            described: self.described - before.1,
            choices: self.choices - before.2,
            cases: self.cases - before.3,
            levels: self.deepest - above,
        };
        self.deepest = self.deepest.max(deepest);
        let mut made = self.docs.1.borrow_mut();
        made.room(part.text.len());
        made.parts.insert(t.clone(), Rc::new(part));
        Ok(())
    }

    /// Writes `t` as it was written before, if it was and there is room for it here. Where
    /// there isn't, it is written part by part, which says what is too much.
    fn again(&mut self, t: &Ty, above: usize) -> bool {
        let Some(part) = self.docs.1.borrow().parts.get(t).cloned() else {
            return false;
        };
        let size = self.out.len() - self.described + part.text.len() - part.described;
        if above + part.levels > LEVELS
            || self.choices + part.choices > CHOICES
            || self.cases + part.cases > CASES
            || size > SIZE
        {
            return false;
        }
        self.out.push_str(&part.text);
        self.described += part.described;
        self.choices += part.choices;
        self.cases += part.cases;
        self.deepest = self.deepest.max(above + part.levels);
        true
    }

    fn enumeration(&mut self, d: &TypeDef, filled: &[(String, Ty)], above: usize) -> R {
        self.cases += d.cases.len();
        let letters: usize = d.cases.iter().map(|c| c.name.chars().count()).sum();
        if self.cases > CASES || d.cases.len() > LONG_ENUM.0 && letters > LONG_ENUM.1 {
            return self.too_much(
                "has too many cases",
                &format!("a schema every provider takes names at most {CASES}, counting each enum wherever it is used"),
                "use a `string`, and look the answer up",
            );
        }
        if d.cases.is_empty() {
            return self.too_much("has no case, so no answer fits it", "", "give it one");
        }
        if d.cases.iter().all(|c| c.fields.is_none()) {
            let names: Vec<String> = d.cases.iter().map(|c| json_str(&c.name)).collect();
            self.out.push_str(&format!(
                "\"type\":\"string\",\"enum\":[{}]",
                names.join(",")
            ));
            return Ok(());
        }
        for (i, c) in d.cases.iter().enumerate() {
            let owner = format!("{}.{}", d.name, c.name);
            let fields: Vec<(&str, Ty)> = c
                .fields
                .iter()
                .flatten()
                .map(|f| (f.name.as_str(), f.ty.subst(filled)))
                .collect();
            self.out.push_str(if i == 0 { "{" } else { ",{" });
            let docs = self.docs;
            self.description(docs.get(&owner).unwrap_or_default());
            self.at(format!(".{}", c.name), |w| {
                w.object(&owner, Some(&c.name), &fields, above)
            })?;
            self.out.push('}');
        }
        Ok(())
    }

    /// The words for an object with a property for each field, and `kind` first for the case
    /// of an enum. `owner` is the type, or `Type.Case`.
    fn object(
        &mut self,
        owner: &str,
        case: Option<&str>,
        fields: &[(&str, Ty)],
        above: usize,
    ) -> R {
        self.level(above)?;
        let mut names: Vec<String> = Vec::new();
        // Each as a client may take it, with the name it was written as.
        let mut taken: HashMap<String, String> = HashMap::new();
        self.out.push_str("\"type\":\"object\",\"properties\":{");
        if let Some(case) = case {
            names.push("kind".into());
            taken.insert("kind".into(), "kind".into());
            self.out.push_str(&format!(
                "\"kind\":{{\"type\":\"string\",\"enum\":[{}]}}",
                json_str(case)
            ));
        }
        for (field, t) in fields {
            let name = self.syms.wire_name(owner, field);
            // Two names a client would take for one are refused wherever JSON is read
            // (`Checker::carried_as_json`), so they are here.
            if let Some(other) = taken.insert(symbols::loose(&name), name.clone()) {
                let what = format!("would be `{name}` in JSON, beside another `{other}`");
                return self.at(format!(".{field}"), |w| {
                    w.too_much(&what, "", "give it a name of its own: `[Name(\"...\")]`")
                });
            }
            if !names.is_empty() {
                self.out.push(',');
            }
            self.out.push_str(&format!("{}:", json_str(&name)));
            names.push(name);
            let docs = self.docs;
            let about = docs.get(&format!("{owner}.{field}"));
            self.at(format!(".{field}"), |w| w.value(t, about, above + 1))?;
        }
        let names: Vec<String> = names.iter().map(|n| json_str(n)).collect();
        self.out.push_str(&format!(
            "}},\"required\":[{}],\"additionalProperties\":false",
            names.join(",")
        ));
        Ok(())
    }

    /// One more object or array inside `above` of them.
    fn level(&mut self, above: usize) -> R {
        self.deepest = self.deepest.max(above + 1);
        if above < LEVELS {
            return Ok(());
        }
        self.too_much(
            &format!("is more than {LEVELS} levels deep"),
            "that is the most every provider takes, counting each list and each record",
            "make it flatter, or ask for the parts one at a time",
        )
    }

    /// `f`, for the part of this one called `part`.
    fn at(&mut self, part: String, f: impl FnOnce(&mut Self) -> R) -> R {
        self.path.push(part);
        f(self)?;
        self.path.pop();
        Ok(())
    }

    fn refuse(&self, t: &Ty, why: &str, instead: &str) -> R {
        let what = match self.path.len() {
            1 => why.to_string(),
            _ => {
                let of = t.to_string();
                let a = crate::check::article(&of);
                format!("`{}` is {a} `{of}`, and {why}", self.path.concat())
            }
        };
        Err(Refused {
            what,
            instead: instead.into(),
            ours: false,
        })
    }

    /// The same for what is wrong with the schema and not with one type in it.
    fn too_much(&self, what: &str, why: &str, instead: &str) -> R {
        let colon = if why.is_empty() { "" } else { ": " };
        Err(Refused {
            what: format!("`{}` {what}{colon}{why}", self.path.concat()),
            instead: instead.into(),
            ours: false,
        })
    }
}

/// The same refusal, of something only the program has.
/// Why no model could make a value of the type `d`, whatever is asked for, and what to use:
/// only the program has one.
fn only_ours(d: &TypeDef) -> Option<(&'static str, &'static str)> {
    let std = |name: &str| d.name == name && std_ns::is_std(d.span);
    match d.kind {
        _ if std(symbols::SECRET) => Some(("a secret has no JSON form", "leave the field out")),
        _ if std("Instant") => None,
        _ if d.opaque => Some((
            "it is opaque: what it is made of doesn't show outside its file",
            "ask for what it is made from, and make it from the answer",
        )),
        DefKind::Record | DefKind::Enum => None,
        DefKind::Class => Some(("a class has no JSON form", "use a record")),
        DefKind::Interface => Some((
            "which type is behind an interface isn't known",
            "use an enum with a case for each type it may be",
        )),
    }
}

/// The first thing in `t` that only the program has, as what is wrong with `t`. Each type is
/// looked into once, by its name: a generic one's arguments are among the parts of `t`.
fn ours_in(t: &Ty, syms: &Symbols) -> Option<Refused> {
    let mut seen = HashSet::new();
    let mut waiting = VecDeque::from([(t.to_string(), t)]);
    while let Some((path, t)) = waiting.pop_front() {
        // What a function takes and gives isn't in it.
        if matches!(t, Ty::Func(..)) {
            continue;
        }
        // As far as anybody reads: a record may be thousands of others deep.
        let in_it = |part: String| match path.len() < 200 {
            true => format!("{path}{part}"),
            false => path.clone(),
        };
        waiting.extend(t.parts().into_iter().map(|x| (in_it("[]".into()), x)));
        let Ty::Named(name, _) = t else { continue };
        let Some(d) = syms.types.get(name).filter(|_| seen.insert(name)) else {
            continue;
        };
        if let Some((why, instead)) = only_ours(d) {
            let a = crate::check::article(name);
            return Some(Refused {
                what: format!("`{path}` is {a} `{t}`, and {why}"),
                instead: instead.into(),
                ours: true,
            });
        }
        for f in &d.fields {
            waiting.push_back((in_it(format!(".{}", f.name)), &f.ty));
        }
        for c in &d.cases {
            for f in c.fields.iter().flatten() {
                waiting.push_back((in_it(format!(".{}.{}", c.name, f.name)), &f.ty));
            }
        }
    }
    None
}

/// Why one of the language's own types has no schema, and what to use.
fn no_words(t: &Ty) -> (&'static str, &'static str) {
    match t {
        Ty::Map(..) => (
            "not every provider takes an object of any keys",
            "use a list of records, each with a key and a value",
        ),
        Ty::Set(_) => (
            "no provider holds a list to items that differ",
            "use a `List`, and make a set of the answer",
        ),
        Ty::Tuple(_) => (
            "not every provider takes a list whose items each have a type",
            "use a record, whose fields have names the model can go by",
        ),
        Ty::Result(..) => (
            "which half it is would be a `bool` with no name of its own",
            "use an enum with a case for each",
        ),
        Ty::Deque(_) => ("a `Deque` has no JSON form", "use a `List`"),
        Ty::Buffer(_) => (
            "a buffer has no JSON form",
            "use a `string`, or a list of numbers",
        ),
        Ty::Func(..) => (
            "a function has no JSON form",
            "use an enum of what may be done",
        ),
        Ty::Task(_) | Ty::Stream(_) => ("it is work, not a value", "use the type it gives"),
        Ty::Param(_) => (
            "it stands for any type here, and a schema is made from one that is known",
            "call it with a type written out",
        ),
        _ => (
            "it has no JSON form",
            "use a record of the types JSON carries",
        ),
    }
}
