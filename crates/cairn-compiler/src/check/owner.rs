//! Whose rows a statement means (decision 0129): the program's half of what `sql::owner`
//! finds. A migration says a table's rows have an owner, a type of the program's; a statement
//! that names the table has to be tied to a value of that type, or be in a function that says
//! it reaches everybody's rows, `uses EveryOwner`.
//!
//! It rests on what makes an owner: an `opaque` record is made in its own file and nowhere
//! else, so a number from a request or a model is never one. That is why a statement in that
//! very file isn't taken as tied, since anything there can be made into one.

use super::symbols::{suggest, DefKind, TypeDef};
use super::ty::Ty;
use super::uses::{Why, EVERY_OWNER};
use super::{article, std_ns, Checker};
use crate::diag::{Diagnostic, Span};
use crate::project::short;
use crate::sql::{Filter, Reach, SqlType, Tie};
use std::rc::Rc;

/// A type a migration names as an owner.
#[derive(Clone, Debug)]
pub(super) struct Owner {
    /// As the migration writes it.
    name: String,
    /// What it is, or what is wrong with it: a message and a note.
    found: Result<Of, (String, String)>,
}

#[derive(Clone, Debug)]
pub(super) struct Of {
    ty: Ty,
    /// Where it is declared.
    span: Span,
    /// What its one field is stored as.
    pub stored: (&'static str, SqlType),
    pub field: Ty,
}

impl Checker<'_> {
    /// The owners the project's migrations name, worked out once a file.
    fn owners(&mut self) -> Rc<Vec<Owner>> {
        if let Some(known) = &self.owners {
            return known.clone();
        }
        let mut names: Vec<&str> = Vec::new();
        for name in self.database.iter().flat_map(|db| db.schema.owners()) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        let made = names.into_iter().map(|name| Owner {
            name: name.to_string(),
            found: self.owner_of(name),
        });
        let made = Rc::new(made.collect::<Vec<_>>());
        self.owners = Some(made.clone());
        made
    }

    fn owner_of(&self, name: &str) -> Result<Of, (String, String)> {
        let mut found: Vec<&TypeDef> = self
            .syms
            .types
            .values()
            .map(|d| &**d)
            .filter(|d| !std_ns::is_std(d.span))
            .filter(|d| d.name == name || !name.contains('.') && short(&d.name) == name)
            .collect();
        // Of two by the name, a type anything could make isn't meant.
        if found.iter().any(|d| d.opaque) {
            found.retain(|d| d.opaque);
        }
        found.sort_by_key(|d| (d.span.file(), d.span.start));
        found.dedup_by(|a, b| a.span == b.span);
        let write = format!("declare it in a file of its own: `public opaque record {}(string Id);`, with the function that makes one from whoever is signed in", short(name));
        let def = match found[..] {
            [one] => one,
            [] => {
                let types = self.syms.types.values().filter(|d| d.opaque);
                let ours = types.filter(|d| !std_ns::is_std(d.span));
                let near = suggest(short(name), ours.map(|d| short(&d.name)));
                return Err((
                    format!(
                        "a migration says a `{name}` owns rows, and this project has no such type"
                    ),
                    near.map_or(write, |near| {
                        format!("if `{near}` is meant, a migration has to say that: `-- owned: ... by {near}`")
                    }),
                ));
            }
            _ => {
                let all: Vec<String> = found.iter().map(|d| format!("`{}`", d.name)).collect();
                return Err((
                    format!("a migration says a `{name}` owns rows, and this project has {} types of that name", found.len()),
                    format!("say which, in a new migration: {}", all.join(" or ")),
                ));
            }
        };
        if !def.opaque {
            return Err((
                format!("a migration says a `{name}` owns rows, and `{name}` isn't `opaque`: anything could make one"),
                write,
            ));
        }
        let field = match &def.fields[..] {
            [one] if def.kind == DefKind::Record && def.generics.is_empty() => Some(&one.ty),
            _ => None,
        };
        // An `Instant` is stored as a number, but no owner is a moment.
        let stored = field.and_then(|t| Some((self.stored(t)?, t.clone())));
        let Some((stored, field)) =
            stored.filter(|(s, _)| s.0 != "instant" && s.1 != SqlType::Real)
        else {
            return Err((
                format!("a migration says a `{name}` owns rows, and a database can't hold a `{name}`"),
                format!("make it a record of the one value that is kept: `public opaque record {}(string Id);`", short(name)),
            ));
        };
        Ok(Of {
            ty: Ty::Named(def.name.clone(), Vec::new()),
            span: def.span,
            stored,
            field,
        })
    }

    /// `t` as an owner that a migration names, which may stand in SQL as its one field does.
    pub(super) fn owner_type(&mut self, t: &Ty) -> Option<Of> {
        let Ty::Named(..) = t else { return None };
        let owners = self.owners();
        let mut known = owners.iter().filter_map(|o| o.found.as_ref().ok());
        known.find(|o| o.ty == *t).cloned()
    }

    /// Whether `t` can't be stored, and is likely the owner that a migration means and doesn't
    /// have: misspelt there, or not `opaque` here. What is wrong with that is said, once.
    pub(super) fn meant_as_owner(&mut self, t: &Ty, at: Span) -> bool {
        let Ty::Named(name, _) = t else { return false };
        if self.stored(t).is_some() {
            return false;
        }
        let opaque = self.def(name).is_some_and(|d| d.opaque);
        let owners = self.owners();
        let wrong = |o: &&Owner| o.found.is_err();
        let named = |o: &&Owner| short(&o.name) == short(name);
        let mut found = owners.iter().filter(wrong);
        let Some(owner) = found
            .clone()
            .find(named)
            .or(found.next().filter(|_| opaque))
        else {
            return false;
        };
        if let (Err((what, note)), false) = (&owner.found, self.no_owner_said) {
            self.no_owner_said = true;
            let d = Diagnostic::error("C0319", what.clone(), at)
                .with_label("meant as the owner here")
                .with_note(note.clone());
            self.err(d);
        }
        true
    }

    /// Holds a statement to the owners of its tables. `given` is the type and the place of
    /// each `{...}` (no type for one that is never got to), and `place` where in the text a table is named.
    pub(super) fn owned(
        &mut self,
        ties: &[Tie],
        given: &[(Option<Ty>, Span)],
        label: &str,
        place: impl Fn(&Tie) -> Span,
    ) {
        if ties.is_empty() {
            return;
        }
        let owners = self.owners();
        let mut said = false;
        for tie in ties {
            let Some(owner) = owners.iter().find(|o| o.name == tie.owner) else {
                continue;
            };
            let tied = owner.found.as_ref().is_ok_and(|of| {
                let is = |h: &u32| {
                    given
                        .get(*h as usize)
                        .is_some_and(|g| g.0.as_ref().is_none_or(|t| *t == of.ty))
                };
                of.span.file() != Span::at(self.base).file() && tie.holes.iter().any(is)
            });
            if tied {
                continue;
            }
            let at = place(tie);
            if self.ctx.uses.every_owner(&self.syms.capabilities) {
                self.need(&[EVERY_OWNER.to_string()], at, Why::Calls(label));
                continue;
            }
            // One is enough for a statement: the rest are mostly of the same mistake.
            if std::mem::replace(&mut said, true) {
                continue;
            }
            let d = match &owner.found {
                Err((what, note)) => {
                    if std::mem::replace(&mut self.no_owner_said, true) {
                        continue;
                    }
                    Diagnostic::error("C0319", what.clone(), at)
                        .with_label("rows of this table have an owner")
                        .with_note(note.clone())
                }
                Ok(of) => self.not_tied(tie, of, given, at),
            };
            self.err(d);
        }
    }

    fn not_tied(&self, tie: &Tie, of: &Of, given: &[(Option<Ty>, Span)], at: Span) -> Diagnostic {
        let (table, column) = (&tie.table, &tie.column);
        let owner = short(&tie.owner);
        let a = article(owner);
        // The owner who is here, by the name the program has for it.
        let here = self.scopes.iter().rev().find_map(|s| {
            let mut names: Vec<&String> = s
                .iter()
                .filter(|(_, l)| l.ty == of.ty)
                .map(|(n, _)| n)
                .collect();
            names.sort();
            names.first().map(|n| n.to_string())
        });
        let who = here.unwrap_or_else(|| "who".to_string());
        let is = self
            .database
            .and_then(|db| db.schema.condition(table, tie.named.as_deref(), &who));
        let is = is.unwrap_or_default();
        let added = |is: &str| match tie.filter {
            Filter::Or => format!("put its `where` in brackets, and add `and {is}` after them"),
            _ => format!("add `and {is}` to its `where`"),
        };
        let filter = match tie.filter {
            Filter::No => format!("give it `where {is}`"),
            _ => added(&is),
        };
        let everybody = match self.syms.capabilities.parent(EVERY_OWNER) {
            None => format!("if everybody's are meant, the function says so: `uses ..., {EVERY_OWNER}`"),
            Some(_) => format!("a function says that everybody's are meant with `uses ..., {EVERY_OWNER}`, and this project has capabilities of its own under that name: give them another first"),
        };
        // In its own file, anything can be made into one.
        let typed = |h: &u32| {
            given
                .get(*h as usize)
                .filter(|g| g.0.as_ref() == Some(&of.ty))
        };
        if let Some((_, hole)) = tie.holes.iter().find_map(typed) {
            return Diagnostic::error(
                "C0319",
                format!("this file declares `{owner}`, so nothing here can say whose `{table}` are meant"),
                *hole,
            )
            .with_label("could be made from anything here")
            .with_note(format!("move `{owner}`, and what makes one, to a file of its own: then that file is all there is to read to know who can be {a} `{owner}`"))
            .with_note(everybody);
        }
        // Compared with a value, but not with an owner.
        if let Some((Some(t), hole)) = tie.holes.first().and_then(|h| given.get(*h as usize)) {
            let what = match tie.reach {
                Reach::Adds | Reach::Gives => format!(
                    "only {a} `{owner}` says whose a row of `{table}` is, and this is {} `{t}`",
                    article(&t.to_string())
                ),
                _ => format!(
                    "only {a} `{owner}` says whose `{table}` are meant, and this is {} `{t}`",
                    article(&t.to_string())
                ),
            };
            return Diagnostic::error("C0319", what, *hole)
                .with_label(format!("not {a} `{owner}`"))
                .with_note(format!("{a} `{owner}` is made in {} alone, so nothing a request or a model says can stand in for one: take it as a parameter", self.where_made(of)))
                .with_note(everybody);
        }
        let (what, label, note) = match tie.reach {
            Reach::Reads => (
                format!("this reads `{table}`, and doesn't say whose"),
                format!("each row is {a} `{owner}`'s"),
                filter,
            ),
            // In `where` it would take away the rows on the left that have none beside them.
            Reach::Joins => (
                format!("this reads `{table}`, and doesn't say whose"),
                format!("each row is {a} `{owner}`'s"),
                format!("add `and {is}` to the `on` of its `left join`"),
            ),
            Reach::Changes => (
                format!("this changes `{table}`, and doesn't say whose"),
                format!("each row is {a} `{owner}`'s"),
                filter,
            ),
            Reach::Meets => {
                let named = tie.named.as_ref().unwrap_or(table);
                let same = format!("{named}.{column} = excluded.{column}");
                (
                    format!("the row in the way may be another `{owner}`'s, and this would write over it"),
                    format!("each row is {a} `{owner}`'s"),
                    format!("{}, or name a key that has `{column}` in it, with no `collate`", match tie.filter {
                        Filter::No => format!("end it with `where {same}`"),
                        _ => added(&same),
                    }),
                )
            }
            Reach::Numbers => (
                format!("this may be null, and SQLite numbers the row itself then: it may be the number of another `{owner}`'s"),
                "may be null".to_string(),
                format!("take it from a `select` that gives no row when there is nothing of theirs: `insert into {table} ({column}, ...) select id, ... from ... where ...`"),
            ),
            Reach::Falls => {
                let fall = tie.falls.as_ref();
                let key = fall.map_or("", |f| &f.key);
                let does = fall.map_or("", |f| f.does);
                let verb = match does.ends_with("delete cascade") {
                    true => "deletes",
                    false => "changes",
                };
                (
                    format!("this also {verb} rows of `{table}`, and they may be anybody's"),
                    format!("`{key}` says `{does}`"),
                    match fall.and_then(|f| f.better.as_ref()) {
                        // Those clear every column of the key, the owner's too.
                        Some((better, unique)) if does.contains("set ") => format!("a key that has the owner in it keeps both rows the same `{owner}`'s, if it deletes what refers to the row or refuses, since `{}` would clear the owner as well: `{better} on delete cascade`, with a `unique` on `{unique}`", &does[does.find("set").unwrap_or(0)..]),
                        Some((better, unique)) => format!("a key that has the owner in it keeps both rows the same `{owner}`'s: `{better}`, with a `unique` on `{unique}`"),
                        None => format!("each row of `{table}` is {a} `{owner}`'s, and nothing says that one who may change this row may change those"),
                    },
                )
            }
            Reach::Adds | Reach::Gives => (
                match tie.reach {
                    Reach::Adds => format!("this adds a row to `{table}`, and doesn't say whose it is"),
                    _ => format!("this gives a row of `{table}` to nobody knows whom"),
                },
                format!("each row is {a} `{owner}`'s"),
                match &tie.through {
                    None => format!("give `{column}` the value `{{{who}}}`"),
                    Some(to) => {
                        let theirs = self.database.and_then(|db| db.schema.condition(to, None, &who));
                        format!("give `{column}` as one of their own: `(select ... from {to} where ... and {})`", theirs.unwrap_or_default())
                    }
                },
            ),
        };
        Diagnostic::error("C0319", what, at)
            .with_label(label)
            .with_note(match tie.reach {
                Reach::Meets | Reach::Numbers | Reach::Falls => note,
                _ => format!("{note}, where `{who}` is {a} `{owner}`"),
            })
            .with_note(everybody)
    }

    /// The file an owner is made in.
    fn where_made(&self, of: &Of) -> String {
        let path = self.names.map(|n| n.path(of.span));
        path.map_or("its own file".to_string(), |p| p.to_string())
    }
}
