//! A project of several files (decision 0039): which namespace each file is in, what each
//! file calls the declarations it can see, and the one name every declaration has inside
//! the compiler.
//!
//! **Full names.** Inside a project every top-level declaration is known by its full name,
//! `Acme.Orders.Find`, so that two namespaces can each have a `Find`. Before a file is
//! checked its declarations are renamed to their full names (`rename`), and every name the
//! file writes is turned into a full one by asking `Names::full` with the name's span, which
//! says which file it was written in. A program of one file has no `Names`, and its names
//! are what was written.
//!
//! **Who sees what.** A file sees its own declarations, those of its namespace's source
//! files, and those of the namespaces it opens with `using`. The entry file and the files
//! under `tests/` are guests: they see their namespace, and nothing sees them, so their
//! declarations get a full name no other file can write.

use crate::diag::Span;
use crate::syntax::ast::{File, ItemKind, TopDecl};
use std::collections::HashMap;

/// What part a file plays in its project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// `src/main.crn`: the one file whose statements run. A guest of the root namespace.
    Entry,
    /// Any other file under `src/`.
    Source,
    /// A file under `tests/`: a guest of the namespace its folder mirrors.
    Test,
}

/// One file of a project.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Member {
    /// The path the database knows the file by.
    pub path: String,
    /// The namespace its folder gives it: `Acme.Orders`.
    pub namespace: String,
    pub role: Role,
}

/// A project's files, in the order that gives each its number (and so its range of
/// offsets, `diag::file_base`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Layout {
    pub members: Vec<Member>,
}

impl Layout {
    /// The number of the file at `path`.
    pub fn index(&self, path: &str) -> Option<usize> {
        self.members.iter().position(|m| m.path == path)
    }
}

impl Member {
    /// The full name of something this file declares at its top level. A guest's can't be
    /// written by any other file: its file's path is in the middle of it.
    pub fn full(&self, name: &str) -> String {
        match self.role {
            Role::Source => format!("{}.{name}", self.namespace),
            Role::Entry | Role::Test => format!("{}.<{}>.{name}", self.namespace, self.path),
        }
    }
}

/// A full name as a person wrote it: its last part.
pub fn short(full: &str) -> &str {
    full.rsplit('.').next().unwrap_or(full)
}

/// A folder's or a package's name as a namespace's: `order_lines` and `order-lines` are
/// `OrderLines`.
pub fn pascal(name: &str) -> String {
    name.split(['_', '-', ' '])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            let first = chars.next().map(|c| c.to_uppercase().collect::<String>());
            first.unwrap_or_default() + chars.as_str()
        })
        .collect()
}

/// The names a file declares at its top level that other files could use: its types and
/// functions.
pub fn declared(file: &File) -> Vec<&str> {
    file.decls
        .iter()
        .filter_map(|d| match d {
            TopDecl::Item(item) => match &item.kind {
                ItemKind::Function(f) | ItemKind::Extern(f) => Some(f.name.name.as_str()),
                ItemKind::Record(r) => Some(r.name.name.as_str()),
                ItemKind::Class(c) => Some(c.name.name.as_str()),
                ItemKind::Enum(e) => Some(e.name.name.as_str()),
                ItemKind::Interface(i) => Some(i.name.name.as_str()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Gives every top-level declaration of a file its full name. A class's constructors are
/// named after the class, so they follow it.
pub fn rename(file: &mut File, member: &Member) {
    for decl in &mut file.decls {
        let TopDecl::Item(item) = decl else { continue };
        match &mut item.kind {
            ItemKind::Function(f) | ItemKind::Extern(f) => f.name.name = member.full(&f.name.name),
            ItemKind::Record(r) => r.name.name = member.full(&r.name.name),
            ItemKind::Enum(e) => e.name.name = member.full(&e.name.name),
            ItemKind::Interface(i) => i.name.name = member.full(&i.name.name),
            ItemKind::Class(c) => {
                let short = c.name.name.clone();
                c.name.name = member.full(&short);
                for m in &mut c.members {
                    if let ItemKind::Constructor(ctor) = &mut m.kind {
                        if ctor.name.name == short {
                            ctor.name.name = c.name.name.clone();
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// What a name written in one file means.
#[derive(Clone, Debug, Default)]
struct FileNames {
    /// A bare name, and the full name of the one declaration it means.
    one: HashMap<String, String>,
    /// A bare name two opened namespaces both have, and the full names it could mean.
    several: HashMap<String, Vec<String>>,
    /// A `using` of one of the project's own namespaces that doesn't exist: where it is
    /// written, and the name.
    unknown: Vec<(Span, String)>,
}

/// What every name written in a project means: the answer to "which declaration is `Find`,
/// written here?".
#[derive(Clone, Debug, Default)]
pub struct Names {
    files: Vec<FileNames>,
}

impl Names {
    /// Works the names out from the project's files as they were parsed (before `rename`),
    /// in the layout's order.
    pub fn new(layout: &Layout, files: &[&File]) -> Names {
        // Every namespace, with what its source files declare. Guests add nothing here:
        // nothing sees them.
        let mut spaces: HashMap<&str, Vec<(&str, String)>> = HashMap::new();
        for (member, file) in layout.members.iter().zip(files) {
            let space = spaces.entry(member.namespace.as_str()).or_default();
            if member.role == Role::Source {
                for name in declared(file) {
                    space.push((name, member.full(name)));
                }
            }
        }
        let root = layout
            .members
            .iter()
            .map(|m| m.namespace.split('.').next().unwrap_or(""))
            .next()
            .unwrap_or("");
        let files = layout
            .members
            .iter()
            .zip(files)
            .map(|(member, file)| {
                let mut names = FileNames::default();
                // The file's own declarations come first, then its namespace's.
                for name in declared(file) {
                    names.one.insert(name.to_string(), member.full(name));
                }
                for (name, full) in spaces.get(member.namespace.as_str()).into_iter().flatten() {
                    names
                        .one
                        .entry(name.to_string())
                        .or_insert_with(|| full.clone());
                }
                // Then what it opens. A name its own namespace has wins; a name two opened
                // namespaces both have means neither until it is written in full.
                let mut opened: HashMap<String, Vec<String>> = HashMap::new();
                for decl in &file.decls {
                    let TopDecl::Using(path, span) = decl else {
                        continue;
                    };
                    let wanted = path.to_string();
                    match spaces.get(wanted.as_str()) {
                        Some(space) if wanted != member.namespace => {
                            for (name, full) in space {
                                let all = opened.entry(name.to_string()).or_default();
                                if !all.contains(full) {
                                    all.push(full.clone());
                                }
                            }
                        }
                        Some(_) => {}
                        // `Std` and other packages aren't this project's to check.
                        None if wanted == root || wanted.starts_with(&format!("{root}.")) => {
                            names.unknown.push((*span, wanted));
                        }
                        None => {}
                    }
                }
                for (name, mut all) in opened {
                    if names.one.contains_key(&name) {
                        continue;
                    }
                    if all.len() == 1 {
                        names.one.insert(name, all.remove(0));
                    } else {
                        all.sort();
                        names.several.insert(name, all);
                    }
                }
                names
            })
            .collect();
        Names { files }
    }

    fn file(&self, at: Span) -> Option<&FileNames> {
        self.files.get(at.file())
    }

    /// The full name of what `name`, written at `at`, means. A name that is already full,
    /// or that means nothing the project declares, comes back as it is.
    pub fn full<'a>(&'a self, name: &'a str, at: Span) -> &'a str {
        self.file(at)
            .and_then(|f| f.one.get(name))
            .map_or(name, String::as_str)
    }

    /// The declarations `name`, written at `at`, could mean, if two opened namespaces both
    /// have it.
    pub fn several(&self, name: &str, at: Span) -> Option<&[String]> {
        self.file(at)?.several.get(name).map(Vec::as_slice)
    }

    /// The bare names the file `at` is in can use, for "did you mean".
    pub fn visible(&self, at: Span) -> impl Iterator<Item = &str> {
        self.file(at)
            .into_iter()
            .flat_map(|f| f.one.keys().map(String::as_str))
    }

    /// The `using`s of file number `file` that name a namespace the project doesn't have.
    pub fn unknown_usings(&self, file: usize) -> &[(Span, String)] {
        self.files.get(file).map_or(&[], |f| f.unknown.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::file_base;
    use crate::syntax::parse_file_at;

    fn member(path: &str, namespace: &str, role: Role) -> Member {
        Member {
            path: path.into(),
            namespace: namespace.into(),
            role,
        }
    }

    #[test]
    fn folders_become_namespaces() {
        assert_eq!(pascal("orders"), "Orders");
        assert_eq!(pascal("order_lines"), "OrderLines");
        assert_eq!(pascal("order-lines"), "OrderLines");
        assert_eq!(pascal("acme-support"), "AcmeSupport");
        assert_eq!(short("Acme.Orders.Find"), "Find");
        assert_eq!(short("Acme.<src/main.crn>.Run"), "Run");
    }

    #[test]
    fn a_name_means_what_its_file_can_see() {
        let layout = Layout {
            members: vec![
                member("src/main.crn", "Acme", Role::Entry),
                member("src/money.crn", "Acme", Role::Source),
                member("src/orders/lookup.crn", "Acme.Orders", Role::Source),
                member("src/billing/find.crn", "Acme.Billing", Role::Source),
                member("tests/orders/lookup.crn", "Acme.Orders", Role::Test),
            ],
        };
        let texts = [
            "using Acme.Orders;\nusing Acme.Billing;\nusing Acme.Nope;\nusing Std.Json;\nint Helper() => 1;\n",
            "record Money(int Cents);\n",
            "record Order(string Id);\nOrder? Find(string id) => None;\n",
            "int Find(int n) => n;\nint Total() => 0;\n",
            "int Fixture() => 1;\n",
        ];
        let parsed: Vec<File> = texts
            .iter()
            .enumerate()
            .map(|(i, t)| parse_file_at(t, file_base(i)).0)
            .collect();
        let files: Vec<&File> = parsed.iter().collect();
        let names = Names::new(&layout, &files);
        let at = |file: usize| Span::at(file_base(file));
        // The entry file: its own, its namespace's, and what it opens.
        assert_eq!(names.full("Helper", at(0)), "Acme.<src/main.crn>.Helper");
        assert_eq!(names.full("Money", at(0)), "Acme.Money");
        assert_eq!(names.full("Order", at(0)), "Acme.Orders.Order");
        assert_eq!(names.full("Total", at(0)), "Acme.Billing.Total");
        // Two opened namespaces both have `Find`.
        assert_eq!(names.full("Find", at(0)), "Find");
        assert_eq!(
            names.several("Find", at(0)).unwrap(),
            ["Acme.Billing.Find", "Acme.Orders.Find"]
        );
        // One of the project's own namespaces that doesn't exist; `Std` isn't checked.
        let unknown: Vec<&str> = names
            .unknown_usings(0)
            .iter()
            .map(|(_, n)| n.as_str())
            .collect();
        assert_eq!(unknown, ["Acme.Nope"]);
        // A source file sees its namespace, and not its parent's, nor a guest's.
        assert_eq!(names.full("Find", at(2)), "Acme.Orders.Find");
        assert_eq!(names.full("Money", at(2)), "Money");
        assert_eq!(names.full("Helper", at(1)), "Helper");
        assert_eq!(names.full("Fixture", at(2)), "Fixture");
        // A test file is a guest of the namespace it mirrors.
        assert_eq!(names.full("Find", at(4)), "Acme.Orders.Find");
        assert_eq!(
            names.full("Fixture", at(4)),
            "Acme.Orders.<tests/orders/lookup.crn>.Fixture"
        );
        // A full name is already what it means.
        assert_eq!(names.full("Acme.Orders.Find", at(1)), "Acme.Orders.Find");
    }

    #[test]
    fn declarations_take_their_full_names() {
        let (mut file, _) = parse_file_at(
            "class Stack {\n    int n;\n    Stack() { n = 0; }\n}\nint Size() => 0;\n",
            0,
        );
        rename(&mut file, &member("src/a.crn", "Acme", Role::Source));
        assert_eq!(declared(&file), ["Acme.Stack", "Acme.Size"]);
        let TopDecl::Item(item) = &file.decls[0] else {
            panic!()
        };
        let ItemKind::Class(c) = &item.kind else {
            panic!()
        };
        let ctor = c
            .members
            .iter()
            .find_map(|m| match &m.kind {
                ItemKind::Constructor(c) => Some(c.name.name.as_str()),
                _ => None,
            })
            .unwrap();
        assert_eq!(ctor, "Acme.Stack");
    }
}
