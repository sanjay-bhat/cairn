//! TypeScript declarations for a built program (decisions 0049 and 0086): what its
//! `public` functions take and give, read from the same `cairn.exports` section the loader
//! checks values against, so the types TypeScript is told and the checks it meets can't
//! disagree.
//!
//! Two shapes. `cairn build` writes `name.d.mts` beside the loader `name.mjs`: the loader's
//! own exports, with `instantiate()` giving the functions. `cairn types` writes
//! `name.crn.d.ts` beside the source, for `import { Price } from "./name.crn"` through the
//! plugin, which exports the functions themselves.

use crate::codegen;
use crate::db::Database;
use crate::json::{self, Value};
use crate::project::Role;
use crate::syntax::ast::{ItemKind, TopDecl};
use std::collections::{HashMap, HashSet};

/// Which file the declarations are for.
#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    /// The loader, `name.mjs`: `instantiate()` and the rest of what it exports.
    Loader,
    /// The source as a bundler imports it: the functions themselves.
    Import,
}

/// The `///` comments of a program's declarations, which an editor shows for the import as it
/// does for TypeScript's own. They are read from the source: a built module doesn't carry
/// them. Each by what `cairn.exports` calls it: a function by the name JavaScript has it
/// under, a type by its full name, and a record's field by both.
#[derive(Default)]
pub struct Docs {
    functions: HashMap<String, String>,
    types: HashMap<String, String>,
    fields: HashMap<(String, String), String>,
}

impl Docs {
    /// Those of every file `db` holds but a project's tests.
    pub fn of(db: &Database) -> Docs {
        let mut docs = Docs::default();
        let files: Vec<(String, String)> = match db.layout() {
            Some(l) => l
                .members
                .iter()
                .filter(|m| m.role != Role::Test)
                .map(|m| (m.path.clone(), m.namespace.clone()))
                .collect(),
            None => db.paths().map(|p| (p.to_string(), String::new())).collect(),
        };
        let root = db.layout().map_or("", |l| l.root.as_str());
        for (path, namespace) in files {
            // JavaScript has the root namespace's functions at the top, and `Orders.Find`
            // for one of a namespace below it.
            let below = namespace.strip_prefix(root).unwrap_or("");
            let below = below.trim_start_matches('.');
            for d in &db.parse(&path).file.decls {
                if let TopDecl::Item(item) = d {
                    docs.add(item, &namespace, below);
                }
            }
        }
        docs
    }

    fn add(&mut self, item: &crate::syntax::ast::Item, namespace: &str, below: &str) {
        let full = |space: &str, name: &str| match space {
            "" => name.to_string(),
            s => format!("{s}.{name}"),
        };
        let name = match &item.kind {
            ItemKind::Function(f) => {
                if let Some(doc) = &item.doc {
                    // Two of one name are told apart by nothing here: neither has a comment.
                    self.functions
                        .insert(full(below, &f.name.name), doc.clone());
                }
                return;
            }
            ItemKind::Record(r) => {
                for p in &r.params {
                    if let Some(doc) = &p.doc {
                        let of = full(namespace, &r.name.name);
                        self.fields.insert((of, p.name.name.clone()), doc.clone());
                    }
                }
                &r.name.name
            }
            ItemKind::Enum(e) => &e.name.name,
            ItemKind::Class(c) => &c.name.name,
            ItemKind::Interface(i) => &i.name.name,
            _ => return,
        };
        if let Some(doc) = &item.doc {
            self.types.insert(full(namespace, name), doc.clone());
        }
    }

    /// `doc` as TypeScript writes one, indented by `pad`; nothing for an empty one.
    fn written(doc: Option<&String>, pad: &str) -> String {
        let lines: Vec<String> = doc
            .map(|d| d.trim())
            .unwrap_or("")
            .lines()
            // The end of a comment, inside one, would end it.
            .map(|l| l.trim_end().replace("*/", "*\\/"))
            .collect();
        match lines.as_slice() {
            [] => String::new(),
            [one] => format!("{pad}/** {} */\n", one.trim()),
            many => {
                let inside: String = many
                    .iter()
                    .map(|l| match l.is_empty() {
                        true => format!("{pad} *\n"),
                        false => format!("{pad} * {l}\n"),
                    })
                    .collect();
                format!("{pad}/**\n{inside}{pad} */\n")
            }
        }
    }
}

/// The declarations for the module `wasm`, built from `source` (named in the header), with
/// the program's own comments, `docs`.
pub fn declarations(wasm: &[u8], source: &str, shape: Shape, docs: &Docs) -> String {
    let lines = codegen::exports_lines(wasm);
    let parsed: Vec<Value> = lines.iter().filter_map(|l| json::parse(l).ok()).collect();
    let empty = Value::Obj(Vec::new());
    let types = parsed.last().map_or(&empty, |l| l.get("types"));
    let mut ts = Ts {
        types,
        names: HashMap::new(),
        taken: HashSet::new(),
        decls: Vec::new(),
        docs,
    };
    // Each function, by its namespace: `Orders.Find` goes in `Orders`, and `Orders.Ship.Find`
    // in `Ship` within it, as the loader nests them.
    let mut tree = Tree::default();
    for f in parsed.iter().take(parsed.len().saturating_sub(1)) {
        let Some(name) = f.get("name").as_str() else {
            continue;
        };
        let names: Vec<&str> = f
            .get("names")
            .as_array()
            .iter()
            .filter_map(|n| n.as_str())
            .collect();
        let params: Vec<String> = f
            .get("params")
            .as_array()
            .iter()
            .enumerate()
            .map(|(i, d)| {
                format!(
                    "{}: {}",
                    param_name(names.get(i).copied().unwrap_or("value")),
                    ts.ty(d, Pos::In)
                )
            })
            .collect();
        let mut ret = ts.ty(f.get("ret"), Pos::Out);
        if f.get("async").as_bool() == Some(true) {
            ret = format!("Promise<{ret}>");
        }
        let path: Vec<&str> = name.split('.').collect();
        let (own, within) = path.split_last().unwrap_or((&name, &[]));
        tree.at(within).lines.push((
            format!("{own}({}): {ret};", params.join(", ")),
            docs.functions.get(name),
        ));
    }
    let mut out = format!(
        "// Written by `cairn` from {source}: the types of its `public` functions, read from what\n\
         // the loader checks them against (decision 0049). Don't edit it: build again instead.\n\n"
    );
    // One JavaScript doesn't get is named, so that a reader who looks for it here finds why.
    let left = codegen::left_out(wasm);
    if !left.is_empty() {
        out.push_str("// Not given to JavaScript:\n");
        for (name, why) in &left {
            out.push_str(&format!("//   {name}: {why}\n"));
        }
        out.push('\n');
    }
    for d in &ts.decls {
        out.push_str(d);
        out.push('\n');
    }
    if !ts.decls.is_empty() {
        out.push('\n');
    }
    match shape {
        Shape::Import => {
            // Every function's own name, which a stand-in mustn't be.
            let taken: Vec<&str> = tree
                .lines
                .iter()
                .map(|(l, _)| l.split('(').next().unwrap_or(""))
                .collect();
            for (l, doc) in &tree.lines {
                out.push_str(&Docs::written(*doc, ""));
                // A function named as a word JavaScript keeps (`delete`) is declared under
                // another name and exported under its own, which an export may be. The
                // other name is one no function of the program has (`delete_` may be one).
                let name = l.split('(').next().unwrap_or("");
                if RESERVED.contains(&name) {
                    let mut stand = format!("{name}_");
                    while taken.contains(&stand.as_str()) || RESERVED.contains(&stand.as_str()) {
                        stand.push('_');
                    }
                    out.push_str(&format!(
                        "declare function {stand}{}\nexport {{ {stand} as {name} }};\n",
                        &l[name.len()..]
                    ));
                } else {
                    out.push_str(&format!("export declare function {l}\n"));
                }
            }
            for (s, sub) in &tree.spaces {
                out.push_str(&format!(
                    "export declare const {}: {};\n",
                    identifier(s),
                    sub.object(0)
                ));
            }
        }
        Shape::Loader => {
            out.push_str("/** The program's `public` functions, each checking what it is given. */\nexport interface Functions ");
            out.push_str(&tree.object(0));
            out.push_str("\n\n");
            out.push_str(LOADER);
        }
    }
    out
}

/// The functions of one namespace, and the namespaces within it.
#[derive(Default)]
struct Tree<'a> {
    /// Each function's line, and its comment.
    lines: Vec<(String, Option<&'a String>)>,
    spaces: Vec<(String, Tree<'a>)>,
}

impl<'a> Tree<'a> {
    fn at(&mut self, path: &[&str]) -> &mut Tree<'a> {
        let Some((first, rest)) = path.split_first() else {
            return self;
        };
        let i = match self.spaces.iter().position(|(n, _)| n == first) {
            Some(i) => i,
            None => {
                self.spaces.push((first.to_string(), Tree::default()));
                self.spaces.len() - 1
            }
        };
        self.spaces[i].1.at(rest)
    }

    /// As an object type, indented `depth` levels.
    fn object(&self, depth: usize) -> String {
        let pad = "  ".repeat(depth + 1);
        let mut out = String::from("{\n");
        for (l, doc) in &self.lines {
            out.push_str(&Docs::written(*doc, &pad));
            out.push_str(&format!("{pad}{l}\n"));
        }
        for (s, sub) in &self.spaces {
            out.push_str(&format!(
                "{pad}{}: {};\n",
                prop_name(s),
                sub.object(depth + 1)
            ));
        }
        out.push_str(&"  ".repeat(depth));
        out.push('}');
        out
    }
}

/// What the loader itself exports, the same for every program.
const LOADER: &str = "\
/** What `instantiate()` takes: the capabilities granted, the JavaScript modules handed over, and where printing goes. Any other name is refused. */
export interface Options {
  grant?: string[];
  secrets?: Record<string, string | { to: string | string[]; header?: string; value?: string }>;
  env?: Record<string, unknown>;
  /** The models the program may ask, by the name it asks each by: `key` names a variable of `env`, and `calls` and `tokens` are the most this run may spend. */
  llm?: Record<string, { provider: \"anthropic\" | \"openai\"; model: string; key?: string; url?: string; calls?: number; tokens?: number; every?: \"day\"; price?: { in: number; out: number; cacheRead?: number; cacheWrite?: number } }>;
  /** The program's one database: a SQLite file, and the folder it must be in, which is the current one unless it is said. */
  database?: { file: string; root?: string; seconds?: number };
  /** Where the folders that `grant` names start (`Fs.Read(./data)`), the current one unless it is said, and what no grant to write may hold: the program's own files. */
  files?: { folder?: string; program?: string[] };
  /** Given a line for each call of a model, a tool, the database, an address or a file, as it ends: names, times and counts, never what was asked, answered or saved. `n` numbers it, `by` is the call it was made for, and `llm`, `tool`, `db`, `http` or `fs` says what it was. */
  trace?: (line: { n: number; by?: number; at: string; trace_id?: string; ms: number; ended: string; [field: string]: unknown }) => void;
  /** What the program is handed as `args`. */
  args?: string[];
  /** A text in place of what is typed or piped in. */
  input?: string;
  modules?: Record<string, unknown> | Map<string, unknown>;
  output?: { print(text: string): void; write(text: string): void; flush(): void };
  /** Given each log record, in place of standard error or the console; and which are written, as `CAIRN_LOG` says it. */
  log?: (record: Record<string, unknown>) => void;
  logLevel?: string;
  /** A server's address, unless it's `false`, and the names it answers to; how many requests it answers at once and holds in line; its sizes in bytes and its times in milliseconds. */
  serve?: { listen?: string | false; hosts?: string[]; fresh?: boolean; instances?: number; queue?: number; maxBody?: number; maxHeaders?: number; bodies?: number; arrive?: number; stall?: number; quiet?: number; drain?: number };
  /** The most steps it may take, for a program built with `--steps`. */
  steps?: number;
  /** For a test: a clock that moves only by sleeping, and the same random numbers each time. */
  clock?: \"virtual\";
  seed?: number;
  /** The program itself, compiled or as bytes, where it can't be read from beside this file. */
  module?: WebAssembly.Module;
  bytes?: BufferSource;
}

/** One instance of the program. */
export interface Instance {
  /** The `public` functions, checked: what TypeScript calls. */
  functions: Functions;
  /** The module's raw exports, which check nothing: the host's own. */
  exports: WebAssembly.Exports;
  /** Runs an export as a task of its own, `main` for the program's statements. */
  call(name: string, ...args: unknown[]): Promise<unknown>;
  /** Whether this host can pause the program while a promise settles. */
  waits: boolean;
}

export declare function instantiate(options?: Options): Promise<Instance>;
export declare class CairnPanic extends Error {}
export declare class CairnHostError extends Error {}
export declare class CancelledError extends Error {}
";

/// Where a type is written: what comes in is accepted more loosely than what goes out is
/// promised (`null` for an option, as the loader takes it).
#[derive(Clone, Copy, PartialEq)]
enum Pos {
    In,
    Out,
}

struct Ts<'a> {
    types: &'a Value,
    /// Each described type's name in TypeScript, by its key.
    names: HashMap<String, String>,
    taken: HashSet<String>,
    decls: Vec<String>,
    docs: &'a Docs,
}

impl Ts<'_> {
    fn ty(&mut self, d: &Value, pos: Pos) -> String {
        if let Some(s) = d.as_str() {
            return match s {
                "int" | "byte" | "float" | "double" => "number",
                "long" => "bigint",
                "bool" => "boolean",
                "string" => "string",
                "void" => "void",
                "bytes" => "Uint8Array",
                _ => "unknown",
            }
            .to_string();
        }
        if d.has("opt") {
            let inner = self.ty(d.get("opt"), pos);
            return match pos {
                Pos::In => format!("{inner} | undefined | null"),
                Pos::Out => format!("{inner} | undefined"),
            };
        }
        if d.has("patch") {
            return format!("{} | null | undefined", self.ty(d.get("patch"), pos));
        }
        if d.has("list") {
            return format!("Array<{}>", self.ty(d.get("list"), pos));
        }
        if d.has("tuple") {
            let parts: Vec<String> = d
                .get("tuple")
                .as_array()
                .iter()
                .map(|x| self.ty(x, pos))
                .collect();
            return format!("[{}]", parts.join(", "));
        }
        if d.has("res") {
            let r = d.get("res").as_array();
            let (ok, err) = (self.ty(&r[0], pos), self.ty(&r[1], pos));
            return format!("{{ ok: true; value: {ok} }} | {{ ok: false; error: {err} }}");
        }
        if d.has("map") {
            let m = d.get("map").as_array();
            let (k, v) = (self.ty(&m[0], pos), self.ty(&m[1], pos));
            return match d.get("keyed").as_bool() == Some(true) {
                true => format!("Map<{k}, {v}>"),
                false => format!("Array<[{k}, {v}]>"),
            };
        }
        if d.has("set") {
            let k = self.ty(d.get("set"), pos);
            return match d.get("keyed").as_bool() == Some(true) {
                true => format!("Set<{k}>"),
                false => format!("Array<{k}>"),
            };
        }
        if d.has("host") {
            return "unknown".into();
        }
        if let Some(key) = d.get("handle").as_str() {
            return self.named(key, |_, name| {
                format!(
                    "declare const {name}$: unique symbol;\n/** A handle: TypeScript holds it and hands it back, and can't read or make one. */\nexport type {name} = {{ readonly [{name}$]: true }};"
                )
            });
        }
        if let Some(key) = d.get("rec").as_str() {
            let entry = self.types.get(key).clone();
            return self.named(key, |ts, name| {
                let fields: Vec<String> = entry
                    .get("fields")
                    .as_array()
                    .iter()
                    .map(|f| {
                        let parts = f.as_array();
                        let field = parts.first().and_then(|p| p.as_str()).unwrap_or("");
                        let desc = parts.get(1).unwrap_or(&Value::Null);
                        // An option or a patch may be left out.
                        let optional = desc.has("opt") || desc.has("patch");
                        let of = (full_name(key).to_string(), field.to_string());
                        format!(
                            "{}  {}{}: {};",
                            Docs::written(ts.docs.fields.get(&of), "  "),
                            prop_name(field),
                            if optional { "?" } else { "" },
                            ts.ty(desc, Pos::In)
                        )
                    })
                    .collect();
                format!("export interface {name} {{\n{}\n}}", fields.join("\n"))
            });
        }
        if let Some(key) = d.get("enum").as_str() {
            let entry = self.types.get(key).clone();
            return self.named(key, |ts, name| {
                let cases: Vec<&str> = entry
                    .get("cases")
                    .as_array()
                    .iter()
                    .filter_map(|c| c.as_str())
                    .collect();
                let union: Vec<String> = if entry.has("data") {
                    let data = entry.get("data").as_array();
                    cases
                        .iter()
                        .enumerate()
                        .map(|(i, c)| {
                            let fields: Vec<String> = data
                                .get(i)
                                .map(|d| d.as_array())
                                .unwrap_or(&[])
                                .iter()
                                .map(|f| {
                                    let parts = f.as_array();
                                    let field =
                                        parts.first().and_then(|p| p.as_str()).unwrap_or("");
                                    format!(
                                        "; {}: {}",
                                        prop_name(field),
                                        ts.ty(parts.get(1).unwrap_or(&Value::Null), Pos::In)
                                    )
                                })
                                .collect();
                            format!(
                                "{{ kind: {}{} }}",
                                json::Value::from(*c).to_json(),
                                fields.concat()
                            )
                        })
                        .collect()
                } else {
                    cases
                        .iter()
                        .map(|c| json::Value::from(*c).to_json())
                        .collect()
                };
                format!("export type {name} = {};", union.join(" | "))
            });
        }
        "unknown".into()
    }

    /// The TypeScript name of the described type `key`, declared the first time it is met.
    fn named(&mut self, key: &str, declare: impl FnOnce(&mut Self, &str) -> String) -> String {
        if let Some(n) = self.names.get(key) {
            return n.clone();
        }
        let shown = self
            .types
            .get(key)
            .get("name")
            .as_str()
            // One of the library's beside the program's own of that name: `Std_Agents_ChatPart`.
            .map(crate::check::std_ns::said_in_full)
            .unwrap_or_else(|| {
                key.split('<')
                    .next()
                    .unwrap_or(key)
                    .rsplit('.')
                    .next()
                    .unwrap_or(key)
                    .to_string()
            });
        let base = identifier(&shown);
        let mut name = base.clone();
        let mut n = 2;
        while self.taken.contains(&name) || RESERVED.contains(&name.as_str()) {
            name = format!("{base}{n}");
            n += 1;
        }
        self.taken.insert(name.clone());
        // Named before it is declared, so a type that holds itself refers to its own name.
        self.names.insert(key.to_string(), name.clone());
        let decl = declare(self, &name);
        // A handle has a comment of its own, about what TypeScript may do with it.
        let own = decl.starts_with("declare const");
        let doc = self.docs.types.get(full_name(key)).filter(|_| !own);
        let doc = Docs::written(doc, "");
        self.decls.push(doc + &decl);
        name
    }
}

/// The type a key of `types` names, without what it was given: `Acme.Box` of `Acme.Box<int>`.
fn full_name(key: &str) -> &str {
    key.split('<').next().unwrap_or(key)
}

/// `Box<int>` as an identifier: `Box_int`.
fn identifier(shown: &str) -> String {
    let mut out: String = shown
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '$' {
                c
            } else {
                '_'
            }
        })
        .collect();
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim_matches('_').to_string();
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        format!("T{out}")
    } else {
        out
    }
}

/// A property's name: as written, quoted if TypeScript wouldn't take it bare.
fn prop_name(field: &str) -> String {
    let bare = !field.is_empty()
        && !field.starts_with(|c: char| c.is_ascii_digit())
        && field
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if bare {
        field.to_string()
    } else {
        json::Value::from(field).to_json()
    }
}

/// A parameter's name, kept out of TypeScript's reserved words.
fn param_name(name: &str) -> String {
    if RESERVED.contains(&name) {
        format!("{name}_")
    } else {
        name.to_string()
    }
}

/// Words TypeScript reserves, which a declaration's name or a parameter can't be.
const RESERVED: &[&str] = &[
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "new",
    "null",
    "return",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "implements",
    "interface",
    "let",
    "package",
    "private",
    "protected",
    "public",
    "static",
    "yield",
    "await",
    "any",
    "boolean",
    "number",
    "string",
    "symbol",
    "never",
    "unknown",
    "object",
    "bigint",
    "undefined",
    "Functions",
    "Options",
    "Instance",
    // What the declarations themselves name: a record called `Record` hid the one
    // `Options` is written with, and one called `CairnPanic` merged with the loader's.
    "Record",
    "CairnPanic",
    "CairnHostError",
    "CancelledError",
    "Promise",
    "Array",
    "Map",
    "Set",
    "Uint8Array",
    "Error",
    "WebAssembly",
];
