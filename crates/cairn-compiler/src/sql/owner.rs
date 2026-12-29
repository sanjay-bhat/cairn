//! Whose a table's rows are (decision 0129).
//!
//! A migration says it in a comment: `-- owned: orders.customer by Customer`, or
//! `-- owned: lines.order_id through orders`, or `-- owned: items by everyone`. From then on
//! a statement has to tie every such table it names to an owner: the column is compared with
//! a value of that type, or with the same of a table that is tied. This finds the ties and
//! says which `{...}` each rests on; whether that value is a `Customer` is for the checker of
//! the program (`check::db`), since nothing here knows a program's types.
//!
//! **Only what must be true of every row counts**: the parts of a `where` joined by `and`,
//! and an `on`, which for a `left join` says something of the table it joins and of no other.
//! Whatever isn't understood is no tie, so the statement is refused rather than let through.

use super::ast::{Bin, Expr, ExprKind, Item, Name, OnChange, Select, Span, SqlType};
use super::check::{Checker, Source};
use super::lexer::Lexed;
use super::schema::{same, ForeignKey, Schema, Table};
use super::{At, Fault, SqlError};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// Whose a table's rows are, as a migration says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Owner {
    /// The column holds its owner, a value of the program's type `name`.
    By { column: String, name: String },
    /// The row's owner is that of the row this column refers to.
    Through { column: String },
    /// Nobody's in particular, and said to be.
    Everyone,
}

/// What a column of an owned table holds, for what may be compared with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Role {
    /// The owner itself, of the program's type of this name.
    Owner(String),
    /// The column of a table, both in small letters, that rows are known by: whoever owns
    /// that row owns this.
    Key(String, String),
}

/// An owned table where a statement names it.
#[derive(Clone, Debug)]
pub struct Held {
    /// In small letters.
    pub table: String,
    /// The column that says whose a row is, and what it holds.
    pub link: usize,
    pub role: Role,
    /// The program's type for an owner of it.
    pub owner: String,
}

/// A column that holds what `Role` says of one owner's row, and the `{...}` that say so.
pub type Mark = (Role, Vec<u32>);

/// What a statement does with an owned table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Reads,
    /// Read on the right of a `left join`, which gives the rows on its left either way.
    Joins,
    Changes,
    /// A new row, whose owner is what is written in the column.
    Adds,
    /// `on conflict ... do update`: the row in the way, whoever's it is.
    Meets,
    /// `set customer = ...`: a row given to somebody.
    Gives,
    /// A new row whose owner is by its own number, given a value that may be null: SQLite
    /// numbers the row itself then, and that may be the number of another's.
    Numbers,
    /// Rows of this table that refer to those deleted or changed, by what its foreign key
    /// does then.
    Falls,
}

/// One owned table that a statement names, for the program to show whose rows are meant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tie {
    pub at: At,
    pub reach: Reach,
    pub table: String,
    /// The column that says whose a row is.
    pub column: String,
    /// The table it refers to, where the owner is that row's.
    pub through: Option<String>,
    /// The program's type for an owner.
    pub owner: String,
    /// The `{...}` that each tie it, if they are of that type. None: nothing does.
    pub holes: Vec<u32>,
    /// What the statement calls the table, where its columns need that before them.
    pub named: Option<String>,
    pub filter: Filter,
    /// For `Falls`: why these rows change.
    pub falls: Option<Fall>,
}

/// Whether a statement has a `where` that a condition could be added to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    No,
    Yes,
    /// One with an `or`, which has to go in brackets first.
    Or,
}

impl Filter {
    fn of(e: Option<&Expr>) -> Filter {
        match e.map(|e| &e.kind) {
            None => Filter::No,
            Some(ExprKind::Binary(Bin::Or, ..)) => Filter::Or,
            Some(_) => Filter::Yes,
        }
    }
}

/// What a foreign key does to rows that refer to others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fall {
    /// `orders.item`.
    pub key: String,
    /// `on delete cascade`.
    pub does: &'static str,
    /// The key that would keep both rows one owner's, where one can, and the table and columns
    /// it needs a `unique` on.
    pub better: Option<(String, String)>,
}

/// What every foreign key does when a row it refers to goes or changes. It is worked out once,
/// when a statement first asks, and so is what comes of a change to each table: a schema may have
/// thousands of keys, and a program thousands of statements that ask (Phase 7's audit, 7-3).
#[derive(Debug, Default)]
pub(super) struct Falls {
    /// Every table's name in small letters, and where it is among them.
    tables: Vec<String>,
    places: HashMap<String, usize>,
    keys: Vec<FallKey>,
    /// The keys that do something when a row of a table is deleted, by that table.
    deleted: HashMap<usize, Vec<usize>>,
    /// And when one of its columns is changed, by both.
    changed: HashMap<(usize, usize), Vec<usize>>,
    /// What was found from each table so far: when a row of it is deleted (`None`), or this
    /// column is changed.
    found: Mutex<Found>,
}

type Found = HashMap<(usize, Option<usize>), Option<Fell>>;

/// Which key makes a change fall on rows that may be anybody's, and how it says so.
#[derive(Clone, Copy, Debug)]
struct Fell {
    key: usize,
    /// The table it refers to.
    to: usize,
    does: &'static str,
    given: bool,
}

/// One foreign key, its columns by number.
#[derive(Clone, Debug)]
struct FallKey {
    from: usize,
    /// Which of that table's keys it is.
    nth: usize,
    /// Its columns, each with the one it refers to.
    columns: Vec<(usize, Option<usize>)>,
    /// Whether the rows it is of are owned, and then whether a row it finds is always the same
    /// owner's as the one it refers to.
    held: bool,
    same: bool,
    /// Whether `set default` on it gives the row to somebody.
    gives: bool,
    on_delete: OnChange,
    on_update: OnChange,
}

/// What happens to the rows of a table: they are deleted, or these columns are changed.
type Change = Option<Vec<usize>>;

/// Each owned table by its name in small letters: which column says whose a row is, what that
/// column holds, and the owner's type.
pub(super) type Links = HashMap<String, (usize, Role, String)>;

/// `-- owned: orders.customer by Customer`, read.
struct Said<'a> {
    at: At,
    table: String,
    column: Option<String>,
    how: How<'a>,
}

enum How<'a> {
    By(&'a str),
    Through(&'a str),
    Everyone,
}

const FORMS: &str = "Write `-- owned: orders.customer by Customer`, `-- owned: lines.order_id through orders` or `-- owned: items by everyone`.";

fn read<'a>(at: &At, text: &'a str) -> Result<Said<'a>, Fault> {
    let no = |message: String| SqlError::new(at.clone(), message).help(FORMS);
    let words: Vec<&str> = text.split_whitespace().collect();
    let [what, how, who] = words[..] else {
        return Err(no("this doesn't say whose a table's rows are".into()));
    };
    let plain = |name: &str| name.trim_matches('"').to_string();
    let (table, column) = match what.split_once('.') {
        Some((table, column)) => (plain(table), Some(plain(column))),
        None => (plain(what), None),
    };
    let how = if how.eq_ignore_ascii_case("through") {
        How::Through(who.trim_matches('"'))
    } else if !how.eq_ignore_ascii_case("by") {
        return Err(no(format!(
            "`{}` isn't `by` or `through`",
            super::short(how)
        )));
    } else if who.eq_ignore_ascii_case("everyone") {
        How::Everyone
    } else {
        let word = |w: &str| {
            w.starts_with(|c: char| c.is_ascii_alphabetic())
                && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        if !who.split('.').all(word) {
            return Err(no(format!(
                "`{}` isn't the name of a type",
                super::short(who)
            )));
        }
        How::By(who)
    };
    match (&how, &column) {
        (How::Everyone, Some(_)) => Err(no(
            "a table that is everyone's is named alone, with no column".into(),
        )),
        (How::By(_) | How::Through(_), None) => Err(no(format!(
            "this doesn't say which column of `{}` holds whose a row is",
            super::short(&table)
        ))),
        _ => Ok(Said {
            at: at.clone(),
            table,
            column,
            how,
        }),
    }
}

impl Schema {
    /// The tables with an owner, by their names in small letters, each with the comment that
    /// says so.
    pub(super) fn owned(&self) -> HashMap<String, String> {
        let said = |t: &Table| {
            let (column, how, who) = match t.owner.as_ref()? {
                Owner::Everyone => return None,
                Owner::By { column, name } => (column, "by", name),
                o @ Owner::Through { column } => (column, "through", &self.refers(t, o)?.0.name),
            };
            let said = format!("-- owned: {}.{column} {how} {who}", t.name);
            Some((t.name.to_ascii_lowercase(), said))
        };
        self.tables().filter_map(said).collect()
    }

    /// The types of the program's that own a table.
    pub fn owners(&self) -> impl Iterator<Item = &str> {
        self.tables().filter_map(|t| match &t.owner {
            Some(Owner::By { name, .. }) => Some(name.as_str()),
            _ => None,
        })
    }

    /// The program's type that owns the rows of `table`.
    pub fn owner_of(&self, table: &str) -> Option<String> {
        self.held_by(table).map(|h| h.owner)
    }

    /// The condition that keeps `table` to the rows of `who`, as SQL. `named` is what the
    /// statement calls the table, where its column needs that before it.
    pub fn condition(&self, table: &str, named: Option<&str>, who: &str) -> Option<String> {
        let table = self.table(table)?;
        let held = self.held(table)?;
        let column = written(&table.columns[held.link].name);
        let column = match named {
            Some(name) => format!("{}.{column}", written(name)),
            None => column,
        };
        let owner = table.owner.as_ref()?;
        // `customers.id`, and `orders.customer through customers`, hold the owner itself.
        let Role::Key(..) = held.role else {
            return Some(format!("{column} = {{{who}}}"));
        };
        let (to, key) = self.refers(table, owner)?;
        let theirs = self.condition(&to.name, None, who)?;
        let (to, key) = (written(&to.name), written(&to.columns[key].name));
        Some(format!(
            "{column} in (select {key} from {to} where {theirs})"
        ))
    }

    /// The end of a migration: what its comments say of owners, and whether what every
    /// migration has said still holds. `before` are the tables that had one as it began.
    pub(super) fn say_owners(
        &mut self,
        lx: &Lexed,
        before: &HashMap<String, String>,
        file: usize,
        last: At,
    ) -> Result<(), Vec<SqlError>> {
        let mut said = Vec::new();
        for note in &lx.owned {
            let read = read(&note.at, note.said);
            if note.right {
                said.push(read.map_err(|e| vec![*e])?);
                continue;
            }
            // A comment like any other, unless it says of a table just what this would.
            let meant = |s: &Said| {
                let table = self.table(&s.table)?;
                s.column
                    .as_ref()
                    .is_none_or(|c| table.column(c).is_some())
                    .then_some(())
            };
            if read.ok().as_ref().and_then(meant).is_none() {
                continue;
            }
            let form = format!("-- owned: {}", note.said);
            let mut e = SqlError::new(
                note.at.clone(),
                "this doesn't say whose the rows are: only `-- owned:` does".to_string(),
            );
            e = match note.alone {
                true => e.fix(note.at.clone(), form),
                false => e.help(format!("Write it on a line of its own: `{form}`.")),
            };
            return Err(vec![*e]);
        }
        let mut done: HashSet<String> = HashSet::new();
        self.relink();
        // Through another table only once that one is known to have an owner.
        let mut waiting: Vec<&Said> = said.iter().collect();
        while !waiting.is_empty() {
            let (now, later): (Vec<&Said>, Vec<&Said>) =
                waiting.iter().partition(|s| match s.how {
                    How::Through(parent) => self.held_by(parent).is_some(),
                    _ => true,
                });
            if now.is_empty() {
                let s = later[0];
                return Err(vec![self.no_parent(s)]);
            }
            for s in now {
                let owner = self.owner_said(s).map_err(|e| vec![*e])?;
                let lower = s.table.to_ascii_lowercase();
                if !done.insert(lower.clone()) {
                    let message = format!("this migration says twice whose `{}` is", s.table);
                    return Err(vec![*SqlError::new(s.at.clone(), message)]);
                }
                if let Some(table) = self.table_mut(&lower) {
                    table.owner = Some(owner);
                }
            }
            self.relink();
            waiting = later;
        }
        self.hold_owners(before, file, last)
    }

    fn held_by(&self, table: &str) -> Option<Held> {
        self.held(self.table(table)?)
    }

    fn no_parent(&self, s: &Said) -> SqlError {
        let How::Through(parent) = s.how else {
            return *SqlError::new(s.at.clone(), "this can't be followed");
        };
        let parent = super::short(parent);
        let message = match self.table(&parent) {
            None => format!("there is no table `{parent}`"),
            Some(_) => format!(
                "`{parent}` has no owner that `{}` could have through it",
                s.table
            ),
        };
        *SqlError::new(s.at.clone(), message)
            .help("Say whose that table is first: `-- owned: orders.customer by Customer`.")
    }

    /// What a comment says, held to the tables there are at the migration's end.
    fn owner_said(&self, s: &Said) -> Result<Owner, Fault> {
        let no = |message: String| SqlError::new(s.at.clone(), message);
        let Some(table) = self.table(&s.table) else {
            return Err(no(format!(
                "there is no table `{}`",
                super::short(&s.table)
            )));
        };
        let Some(column) = &s.column else {
            return Ok(Owner::Everyone);
        };
        let Some(i) = table.column(column) else {
            return Err(no(super::check::no_column(column, &table.name)));
        };
        let c = &table.columns[i];
        let shown = format!("{}.{}", table.name, c.name);
        if c.ty == SqlType::Real {
            return Err(no(format!(
                "`{shown}` is a `real`, which can't say exactly whose a row is"
            )));
        }
        // `'Ana' = 'ana'` there: one owner would be given another's rows.
        if c.collated {
            return Err(no(format!(
                "`{shown}` has a `collate`, by which two owners' names may be the same"
            )));
        }
        let column = c.name.clone();
        let How::Through(parent) = s.how else {
            let How::By(name) = s.how else {
                return Ok(Owner::Everyone);
            };
            return Ok(Owner::By {
                column,
                name: name.to_string(),
            });
        };
        if same(parent, &table.name) {
            return Err(no(format!(
                "`{}` can't have its owner through itself",
                table.name
            )));
        }
        let owner = Owner::Through { column };
        match self.refers(table, &owner) {
            // `'Ana'` would find the row of `'ana'`.
            Some((to, i)) if same(&to.name, parent) && to.columns[i].collated => {
                Err(no(format!(
                    "`{}.{}` has a `collate`, by which two owners' names may be the same",
                    to.name, to.columns[i].name
                )))
            }
            Some((to, _)) if same(&to.name, parent) => Ok(owner),
            _ => Err(SqlError::new(s.at.clone(), format!("`{shown}` doesn't refer to `{parent}` with a foreign key of its own"))
                .help("Only then is there always one row there, whose owner this one's is: `order_id text not null references orders (id)`.")),
        }
    }

    /// The table and the column that the owner of `table` is found through. `None` where its
    /// own column refers to nothing by itself, or to two things.
    fn refers(&self, table: &Table, owner: &Owner) -> Option<(&Table, usize)> {
        let Owner::Through { column } = owner else {
            return None;
        };
        let mut keys = table
            .foreign_keys
            .iter()
            .filter(|k| matches!(&k.columns[..], [one] if same(one, column)));
        let key = keys.next().filter(|_| keys.next().is_none())?;
        let to = self.table(&key.table)?;
        let name = match key.to.first() {
            Some(name) => name,
            None => to.primary_key.first()?,
        };
        Some((to, to.column(name)?))
    }

    /// `table` as an owned one, if it is.
    pub(super) fn held(&self, table: &Table) -> Option<Held> {
        let (link, role, owner) = match &self.links {
            Some(links) => links.get(&table.name.to_ascii_lowercase()).cloned()?,
            None => self.link(table, &mut Links::new(), 0)?,
        };
        Some(Held {
            table: table.name.to_ascii_lowercase(),
            link,
            role,
            owner,
        })
    }

    /// Works out once whose each table's rows are, for `held`.
    fn relink(&mut self) {
        let mut links = Links::new();
        for table in self.tables() {
            self.link(table, &mut links, 0);
        }
        self.links = Some(links);
        self.falls = OnceLock::new();
    }

    /// What each of its foreign keys does to other rows, for `owe_falls`.
    fn all_falls(&self) -> Falls {
        let mut all = Falls::default();
        for table in self.tables() {
            let name = table.name.to_ascii_lowercase();
            all.places.insert(name.clone(), all.tables.len());
            all.tables.push(name);
        }
        for (from, table) in self.tables().enumerate() {
            let held = self.held(table);
            for (nth, key) in table.foreign_keys.iter().enumerate() {
                let place = all.places.get(&key.table.to_ascii_lowercase()).copied();
                let Some((place, to)) = place.zip(self.table(&key.table)) else {
                    continue;
                };
                let theirs = match key.to.is_empty() {
                    true => &to.primary_key,
                    false => &key.to,
                };
                let columns = key.columns.iter().zip(theirs);
                let columns: Vec<(usize, Option<usize>)> = columns
                    .filter_map(|(own, name)| Some((table.column(own)?, to.column(name))))
                    .collect();
                let n = all.keys.len();
                if !matches!(key.on_delete, OnChange::NoAction | OnChange::Restrict) {
                    all.deleted.entry(place).or_default().push(n);
                }
                if !matches!(key.on_update, OnChange::NoAction | OnChange::Restrict) {
                    for theirs in columns.iter().filter_map(|c| c.1).collect::<HashSet<_>>() {
                        all.changed.entry((place, theirs)).or_default().push(n);
                    }
                }
                let link = held.as_ref().map(|h| h.link);
                all.keys.push(FallKey {
                    from,
                    nth,
                    held: held.is_some(),
                    same: held
                        .as_ref()
                        .is_some_and(|h| self.same_owner(key, table, h, to)),
                    gives: link.is_some_and(|l| {
                        table.columns[l].default && columns.iter().any(|c| c.0 == l)
                    }),
                    columns,
                    on_delete: key.on_delete,
                    on_update: key.on_update,
                });
            }
        }
        all
    }

    fn link(&self, table: &Table, links: &mut Links, deep: usize) -> Option<(usize, Role, String)> {
        let owner = table.owner.as_ref()?;
        let name = table.name.to_ascii_lowercase();
        if let Some(known) = links.get(&name) {
            return Some(known.clone());
        }
        let found = match owner {
            Owner::Everyone => None,
            Owner::By { column, name } => Some((
                table.column(column)?,
                Role::Owner(name.clone()),
                name.clone(),
            )),
            Owner::Through { column } => {
                // Each was said after the one it goes through, so this ends; and if it
                // doesn't, there is no owner to be found.
                if deep > super::MAX_TABLES {
                    return None;
                }
                let (to, key) = self.refers(table, owner)?;
                if to.columns[key].collated {
                    return None;
                }
                let (link, role, name) = self.link(to, links, deep + 1)?;
                let role = match link == key {
                    // `orders.customer references customers (id)`, and that is the owner.
                    true => role,
                    false => Role::Key(
                        to.name.to_ascii_lowercase(),
                        to.columns[key].name.to_ascii_lowercase(),
                    ),
                };
                Some((table.column(column)?, role, name))
            }
        }?;
        links.insert(name, found.clone());
        Some(found)
    }

    /// Whether a row of `from` that `key` finds for one of `to` is always that one's owner's:
    /// the key holds the owner's column, and that refers to what says whose the other row is.
    fn same_owner(&self, key: &ForeignKey, from: &Table, held: &Held, to: &Table) -> bool {
        let Some(other) = self.held(to) else {
            return false;
        };
        let theirs = match key.to.is_empty() {
            true => &to.primary_key,
            false => &key.to,
        };
        key.columns.iter().zip(theirs).any(|(own, name)| {
            let (Some(own), Some(at)) = (from.column(own), to.column(name)) else {
                return false;
            };
            // By that column's own rule a key finds its row.
            let known = matches!(&held.role, Role::Key(t, k) if *t == other.table && same(k, name));
            own == held.link
                && !to.columns[at].collated
                && (known || at == other.link && held.role == other.role)
        })
    }

    /// The key to have in place of `key`, which would keep a row of `from` and the one of `to`
    /// it refers to the same owner's, and what of `to` it needs to be `unique`.
    fn better(
        &self,
        key: &ForeignKey,
        from: &Table,
        held: &Held,
        to: &Table,
    ) -> Option<(String, String)> {
        let other = self.held(to).filter(|o| o.role == held.role)?;
        let (own, their) = (&from.columns[held.link].name, &to.columns[other.link].name);
        let theirs = match key.to.is_empty() {
            true => &to.primary_key,
            false => &key.to,
        };
        if key.columns.iter().any(|c| same(c, own)) || theirs.iter().any(|c| same(c, their)) {
            return None;
        }
        let columns = format!("{}, {}", their, theirs.join(", "));
        let whole = format!(
            "foreign key ({own}, {}) references {} ({columns})",
            key.columns.join(", "),
            to.name
        );
        Some((whole, format!("{} ({columns})", to.name)))
    }

    /// Whether every table that had an owner still says so, and every one that refers to an
    /// owned table says whose its own rows are.
    fn hold_owners(
        &self,
        before: &HashMap<String, String>,
        file: usize,
        last: At,
    ) -> Result<(), Vec<SqlError>> {
        let lost = |name: &str| {
            let message =
                format!("`{name}` had an owner, and after this migration nothing says who it is");
            SqlError::new(last.clone(), message)
        };
        // One made anew in this migration first: those that had their owner through it lost
        // theirs with it, and have it back once that one has.
        let anew = self.tables().filter(|t| t.owner.is_none());
        let mut anew = anew.filter_map(|t| Some((t, before.get(&t.name.to_ascii_lowercase())?)));
        if let Some((table, said)) = anew.next() {
            let help = format!("Say it again in this migration, as it was said before: `{said}`.");
            return Err(vec![*lost(&table.name).help(help)]);
        }
        for table in self.tables() {
            let name = &table.name;
            let has = matches!(table.owner, Some(Owner::By { .. } | Owner::Through { .. }));
            if has && self.held(table).is_none() {
                return Err(vec![*lost(name).help(format!(
                    "Its owner was found through another table, and that has none now, or `{name}` no longer refers to it. Say whose they are in this migration: `-- owned: {name}.customer by Customer`."
                ))]);
            }
            if table.owner.is_some() {
                continue;
            }
            let to_owned = |k: &&super::ForeignKey| self.held_by(&k.table).is_some();
            let Some(key) = table.foreign_keys.iter().find(to_owned) else {
                continue;
            };
            let at = match key.place.0 == file {
                true => key.place.1.clone(),
                false => last.clone(),
            };
            let to = &key.table;
            let mut e = SqlError::new(at, format!("`{name}` refers to `{to}`, whose rows have an owner, and nothing says whose its own are"));
            e = match &key.columns[..] {
                [column] => e.help(format!("If it is the same one's, say so: `-- owned: {name}.{column} through {to}`. If its rows are nobody's in particular: `-- owned: {name} by everyone`.")),
                _ => e.help(format!("Say it: `-- owned: {name}.customer by Customer`, or `-- owned: {name} by everyone`.")),
            };
            return Err(vec![*e]);
        }
        Ok(())
    }
}

/// Where the owner of what stands on one side of an `=` comes from.
enum From {
    /// These `{...}`.
    Holes(Vec<u32>),
    /// Another table of the same `select`, whatever ties that.
    Beside(usize),
}

impl Source {
    /// What the column `c` is known to hold of an owner's.
    fn marks(&self, c: usize) -> Vec<Mark> {
        let Some(held) = &self.held else {
            return self.columns.mine.get(c).cloned().unwrap_or_default();
        };
        if self.ties.is_empty() {
            return Vec::new();
        }
        let mut marks = Vec::new();
        // `excluded` is a row that isn't in the table: its number may be another's row's.
        if !self.hidden {
            let name = self.columns.list[c].0.to_ascii_lowercase();
            marks.push((Role::Key(held.table.clone(), name), self.ties.clone()));
        }
        if c == held.link {
            marks.push((held.role.clone(), self.ties.clone()));
        }
        marks
    }

    /// Whether the column `c` holds what `role` says, once this table is tied.
    fn holds(&self, c: usize, role: &Role) -> bool {
        let Some(held) = &self.held else {
            return false;
        };
        let named = |name: &str| same(&self.columns.list[c].0, name);
        (c == held.link && held.role == *role)
            || !self.hidden && matches!(role, Role::Key(t, name) if *t == held.table && named(name))
    }
}

/// The parts of a condition that each must be true of every row it lets through.
fn all_of<'e>(e: &'e Expr, only: Option<usize>, out: &mut Vec<(Option<usize>, &'e Expr)>) {
    match &e.kind {
        ExprKind::Binary(Bin::And, _, a, b) => {
            all_of(a, only, out);
            all_of(b, only, out);
        }
        _ => out.push((only, e)),
    }
}

impl Checker<'_> {
    /// Ties the tables of the innermost level by its conditions: each with the one table it
    /// says something of, for a `left join`'s `on`. Run before the conditions are read, so
    /// that a `select` in one sees what is tied around it, and again after, when what those
    /// give is known.
    pub(super) fn tie(&mut self, conditions: &[(Option<usize>, &Expr)]) {
        let Some(level) = self.levels.last() else {
            return;
        };
        if level.sources.iter().all(|s| s.held.is_none()) {
            return;
        }
        let mut parts = Vec::new();
        for (only, e) in conditions {
            all_of(e, *only, &mut parts);
        }
        let mut ties: Vec<(usize, From)> = Vec::new();
        for (only, e) in parts {
            match &e.kind {
                ExprKind::Binary(op @ (Bin::Eq | Bin::Is), _, a, b) => {
                    for (link, other) in [(a, b), (b, a)] {
                        // `is` is true of two nulls, which are nobody's: only a value that
                        // can't be null, which an owner can't.
                        if *op == Bin::Is && !matches!(other.kind, ExprKind::Hole(_)) {
                            continue;
                        }
                        let Some((s, role)) = self.link_of(link, only) else {
                            continue;
                        };
                        ties.extend(self.from(other, &role).map(|from| (s, from)));
                    }
                }
                ExprKind::InSelect(link, select) => {
                    if let Some((s, role)) = self.link_of(link, only) {
                        let holes = self.given_by(select, &role);
                        ties.push((s, From::Holes(holes)));
                    }
                }
                _ => {}
            }
        }
        // A table may be tied by one that is tied by a third.
        loop {
            let mut more = false;
            for (s, from) in &ties {
                let Some(level) = self.levels.last_mut() else {
                    return;
                };
                let found = match from {
                    From::Holes(holes) => holes.clone(),
                    From::Beside(other) => level.sources[*other].ties.clone(),
                };
                let own = &mut level.sources[*s].ties;
                for hole in found {
                    if !own.contains(&hole) {
                        own.push(hole);
                        more = true;
                    }
                }
            }
            if !more {
                return;
            }
        }
    }

    /// The table of the innermost level that `e` is the owner's column of, and what that
    /// holds.
    fn link_of(&self, e: &Expr, only: Option<usize>) -> Option<(usize, Role)> {
        let ExprKind::Column(table, name) = &e.kind else {
            return None;
        };
        let (l, s, c) = self.find(table.as_ref(), name)?;
        if l + 1 != self.levels.len() || only.is_some_and(|only| only != s) {
            return None;
        }
        let held = self.levels[l].sources[s].held.as_ref()?;
        (held.link == c).then(|| (s, held.role.clone()))
    }

    /// Who the value of `e` is known to be of, where it is compared with a column that holds
    /// what `role` says.
    fn from(&self, e: &Expr, role: &Role) -> Option<From> {
        match &e.kind {
            ExprKind::Hole(n) if matches!(role, Role::Owner(_)) => Some(From::Holes(vec![*n])),
            ExprKind::Column(table, name) => {
                let (l, s, c) = self.find(table.as_ref(), name)?;
                let source = &self.levels[l].sources[s];
                if source.holds(c, role) && l + 1 == self.levels.len() {
                    return Some(From::Beside(s));
                }
                Some(From::Holes(of(&source.marks(c), role)))
            }
            ExprKind::Subquery(select) => Some(From::Holes(self.given_by(select, role))),
            _ => None,
        }
    }

    /// The `{...}` that say whose the one value a `select` gives is, once it has been read.
    fn given_by(&self, select: &Select, role: &Role) -> Vec<u32> {
        let at = (select.span.from, select.span.to);
        self.single
            .get(&at)
            .map_or(Vec::new(), |marks| of(marks, role))
    }

    /// The same for a value about to be written into an owner's column.
    fn written(&self, e: &Expr, role: &Role) -> Vec<u32> {
        match self.from(e, role) {
            Some(From::Holes(holes)) => holes,
            Some(From::Beside(s)) => {
                let level = self.levels.last();
                level.map_or(Vec::new(), |l| l.sources[s].ties.clone())
            }
            None => Vec::new(),
        }
    }

    /// What is known of the value of one selected column.
    pub(super) fn marks_of(&self, e: &Expr) -> Vec<Mark> {
        let ExprKind::Column(table, name) = &e.kind else {
            return Vec::new();
        };
        let found = self.find(table.as_ref(), name);
        found.map_or(Vec::new(), |(l, s, c)| self.levels[l].sources[s].marks(c))
    }

    pub(super) fn marks_at(&self, level: usize, source: usize, column: usize) -> Vec<Mark> {
        self.levels[level].sources[source].marks(column)
    }

    /// Notes that the statement names an owned table, and what ties it.
    fn owe(&mut self, span: Span, reach: Reach, held: &Held, holes: Vec<u32>) {
        let Some(table) = self.schema.table(&held.table) else {
            return;
        };
        let through = match &table.owner {
            Some(owner) => self
                .schema
                .refers(table, owner)
                .map(|(to, _)| to.name.clone()),
            None => None,
        };
        self.note(Tie {
            at: self.lx.at(span),
            reach,
            table: table.name.clone(),
            column: table.columns[held.link].name.clone(),
            through,
            owner: held.owner.clone(),
            holes,
            named: None,
            filter: Filter::No,
            falls: None,
        });
    }

    /// Once: an expression that is grouped by and selected is read twice.
    fn note(&mut self, tie: Tie) {
        if !self.owed.contains(&tie) {
            self.owed.push(tie);
        }
    }

    /// Notes each owned table of the innermost level, once its ties are found.
    pub(super) fn owe_level(&mut self, reach: Reach, filter: Option<&Expr>) {
        let sources = self.levels.last().map_or(&[][..], |l| &l.sources);
        // By itself, a column needs no table's name before it; beside `excluded` it does.
        let several = sources.len() > 1;
        let held: Vec<(Span, Reach, Held, Vec<u32>, String)> = sources
            .iter()
            .filter(|s| !s.hidden)
            .filter_map(|s| {
                let reach = match reach {
                    Reach::Reads if s.null => Reach::Joins,
                    _ => reach,
                };
                Some((s.at, reach, s.held.clone()?, s.ties.clone(), s.name.clone()))
            })
            .collect();
        for (at, reach, held, ties, name) in held {
            let before = self.owed.len();
            self.owe(at, reach, &held, ties);
            if let Some(tie) = self.owed.get_mut(before) {
                tie.named = several.then_some(name);
                tie.filter = Filter::of(filter);
            }
        }
    }

    /// Notes an owned table whose rows change with those of `table`, `deleted` or with these
    /// columns `set`, by what a foreign key does then, unless they are sure to be the same
    /// owner's. Whose the rows of `table` are is noted already. The first is enough: nothing
    /// ties such rows to an owner, so a statement with one is refused, or is everybody's.
    pub(super) fn owe_falls(&mut self, table: &Table, at: Span, set: Option<Vec<usize>>) {
        let schema = self.schema;
        // A migration's own statements are for everybody's rows, and it isn't read to its end.
        if schema.links.as_ref().is_none_or(|l| l.is_empty()) {
            return;
        }
        let falls = schema.falls.get_or_init(|| Arc::new(schema.all_falls()));
        let Some(&place) = falls.places.get(&table.name.to_ascii_lowercase()) else {
            return;
        };
        let own = schema.held(table).is_some();
        let fell = match set {
            None => falls.first(place, None, own),
            Some(set) => set
                .into_iter()
                .find_map(|c| falls.first(place, Some(c), own)),
        };
        let Some(fell) = fell else { return };
        let one = &falls.keys[fell.key];
        let table = |n: usize| {
            schema
                .table(&falls.tables[n])
                .expect("it is one of its own")
        };
        let (from, to) = (table(one.from), table(fell.to));
        let key = &from.foreign_keys[one.nth];
        let held = schema.held(from).expect("it is owned");
        self.note(Tie {
            at: self.lx.at(at),
            reach: Reach::Falls,
            table: from.name.clone(),
            column: from.columns[held.link].name.clone(),
            through: None,
            owner: held.owner.clone(),
            holes: Vec::new(),
            named: None,
            filter: Filter::No,
            falls: Some(Fall {
                key: format!("{}.{}", from.name, key.columns.join(", ")),
                does: fell.does,
                better: schema.better(key, from, &held, to).filter(|_| !fell.given),
            }),
        });
    }

    /// `set customer = ...` on an owned table: the row is given to whoever that is.
    pub(super) fn owe_set(&mut self, table: &Table, set: &[(Name, Expr)]) {
        let Some(held) = self.schema.held(table) else {
            return;
        };
        for (name, e) in set {
            if table.column(&name.text) == Some(held.link) {
                let holes = self.written(e, &held.role);
                self.owe(e.span, Reach::Gives, &held, holes);
            }
        }
    }

    /// A new row of an owned table, with `value` in its owner's column if anything is, and
    /// whether that can be null. Gives the `{...}` that say whose it is.
    pub(super) fn owe_row(
        &mut self,
        held: &Held,
        at: Span,
        value: Option<(&Expr, bool)>,
    ) -> Vec<u32> {
        let holes = value.map_or(Vec::new(), |(e, _)| self.written(e, &held.role));
        let at = value.map_or(at, |(e, _)| e.span);
        self.owe_new(held, at, holes, value.is_some_and(|(_, null)| null))
    }

    /// The same, with what is known of the value: `holes` say whose it is, if it isn't null.
    fn owe_new(&mut self, held: &Held, at: Span, holes: Vec<u32>, null: bool) -> Vec<u32> {
        let table = self.schema.table(&held.table);
        let numbered = table.is_some_and(|t| t.columns[held.link].numbered);
        if null && numbered && !holes.is_empty() {
            self.owe(at, Reach::Numbers, held, Vec::new());
            return Vec::new();
        }
        self.owe(at, Reach::Adds, held, holes.clone());
        holes
    }

    /// The same for rows that a `select` gives: `out` is the column that goes there.
    pub(super) fn owe_rows(
        &mut self,
        held: &Held,
        at: Span,
        out: Option<&super::check::Out>,
    ) -> Vec<u32> {
        let holes = match out {
            Some(out) => {
                let mut holes = of(&out.mine, &held.role);
                if let (Some(n), Role::Owner(_)) = (out.hole, &held.role) {
                    holes.push(n);
                }
                holes
            }
            None => Vec::new(),
        };
        let null = out.is_some_and(|o| o.val.null);
        self.owe_new(held, out.map_or(at, |o| o.span), holes, null)
    }
}

/// A name as SQL takes it: one of its own words needs quotes.
fn written(name: &str) -> String {
    let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    match plain && !super::parser::reserved(name) {
        true => name.to_string(),
        false => format!("\"{name}\""),
    }
}

impl Falls {
    /// The first key found by which deleting a row of `table`, or changing `column` of one, falls
    /// on rows that may be anybody's. `own` says whether that row is known to be its owner's.
    fn first(&self, table: usize, column: Option<usize>, own: bool) -> Option<Fell> {
        let asked = (table, column);
        let found = || self.found.lock().unwrap_or_else(PoisonError::into_inner);
        let known = found().get(&asked).copied();
        known.unwrap_or_else(|| {
            let fell = self.follow(table, column.map(|c| vec![c]), own);
            found().insert(asked, fell);
            fell
        })
    }

    fn follow(&self, table: usize, set: Change, own: bool) -> Option<Fell> {
        let mut waiting: Vec<(usize, Change, bool)> = vec![(table, set, own)];
        // What has been followed from each table: whether its rows are deleted, and which of
        // its columns are changed, by any way there. Each is followed once.
        let mut seen: HashMap<(usize, bool), (bool, HashSet<usize>)> = HashMap::new();
        while let Some((to, set, own)) = waiting.pop() {
            let known = seen.entry((to, own)).or_default();
            let set = match set {
                None if std::mem::replace(&mut known.0, true) => continue,
                None => None,
                Some(mut set) => {
                    set.retain(|c| known.1.insert(*c));
                    Some(set)
                }
            };
            for n in self.of(to, &set) {
                let key = &self.keys[n];
                let (changed, does) = key.follow(&set);
                // `set default` on the owner's own column gives the row to that one.
                let given = key.gives && does.ends_with("set default");
                if key.held && !(own && key.same && !given) {
                    return Some(Fell {
                        key: n,
                        to,
                        does,
                        given,
                    });
                }
                waiting.push((key.from, changed, key.held));
            }
        }
        None
    }

    /// The keys that do something then, in the order the migrations have them.
    fn of(&self, table: usize, set: &Change) -> Vec<usize> {
        let Some(set) = set else {
            return self.deleted.get(&table).cloned().unwrap_or_default();
        };
        let by = |c: &usize| self.changed.get(&(table, *c));
        let mut keys: Vec<usize> = set.iter().filter_map(by).flatten().copied().collect();
        keys.sort_unstable();
        keys.dedup();
        keys
    }
}

impl FallKey {
    /// What this does then to the rows it is of, and how it says so.
    fn follow(&self, set: &Change) -> (Change, &'static str) {
        let all = || Some(self.columns.iter().map(|c| c.0).collect());
        let Some(set) = set else {
            return match self.on_delete {
                OnChange::SetNull => (all(), "on delete set null"),
                OnChange::SetDefault => (all(), "on delete set default"),
                _ => (None, "on delete cascade"),
            };
        };
        match self.on_update {
            OnChange::SetNull => (all(), "on update set null"),
            OnChange::SetDefault => (all(), "on update set default"),
            _ => {
                let hit = |c: &&(usize, Option<usize>)| c.1.is_some_and(|c| set.contains(&c));
                let changed = self.columns.iter().filter(hit).map(|c| c.0).collect();
                (Some(changed), "on update cascade")
            }
        }
    }
}

/// The holes that `marks` give for a column that holds what `role` says.
fn of(marks: &[Mark], role: &Role) -> Vec<u32> {
    let mark = marks.iter().find(|(r, _)| r == role);
    mark.map_or(Vec::new(), |(_, holes)| holes.clone())
}

/// What is known of a column of a `union`: only what is known of it in each `select`.
pub(super) fn both(a: &[Mark], b: &[Mark]) -> Vec<Mark> {
    let mut out = Vec::new();
    for (role, holes) in a {
        let Some((_, more)) = b.iter().find(|(r, _)| r == role) else {
            continue;
        };
        let mut holes = holes.clone();
        holes.extend(
            more.iter()
                .filter(|h| !holes.contains(h))
                .copied()
                .collect::<Vec<_>>(),
        );
        out.push((role.clone(), holes));
    }
    out
}

/// The `{...}` that a selected value is, if it is one.
pub(super) fn hole(item: &Item) -> Option<u32> {
    match item {
        Item::Expr(e, ..) => match e.kind {
            ExprKind::Hole(n) => Some(n),
            _ => None,
        },
        _ => None,
    }
}
