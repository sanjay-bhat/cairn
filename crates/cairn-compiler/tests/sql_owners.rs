//! Whose rows a statement means (decision 0129): which `-- owned:` comments are taken, and
//! which statements are tied to an owner. `scripts/test-owners.mjs` asks the real SQLite
//! whether a statement that is tied ever shows or changes another owner's row.

use cairn_compiler::sql::{check_query, Migration, Owner, Part, Reach, Schema, SqlError};

const TABLES: &str = "
create table customers (id text primary key, name text not null, email text not null unique) strict;
create table orders (
  id integer primary key, customer text not null references customers (id),
  number integer not null, note text, unique (customer, number)
) strict;
create table lines (
  id integer primary key, order_id integer not null references orders (id) on delete cascade,
  item text not null references items (name), copies integer not null
) strict;
create table notes (id integer primary key, line_id integer references lines (id), text text not null) strict;
create table items (name text primary key, price integer not null) strict;
-- owned: customers.id by Customer
-- owned: orders.customer by Customer
-- owned: lines.order_id through orders
-- owned: notes.line_id through lines
";

fn migrate(texts: &[&str]) -> Result<Schema, Vec<(usize, SqlError)>> {
    let migrations: Vec<Migration> = texts
        .iter()
        .enumerate()
        .map(|(i, text)| Migration {
            number: i as u32 + 1,
            name: "m",
            text,
        })
        .collect();
    Schema::from_migrations(&migrations)
}

fn shop() -> Schema {
    migrate(&[TABLES]).expect("the shop's schema")
}

/// Checks a query where `{me}` is a `Customer` and `{}` any other value. Gives each owned
/// table that no `{me}` ties, with what the query does to it.
fn untied(schema: &Schema, sql: &str) -> Vec<(String, Reach)> {
    let mut parts = Vec::new();
    let mut mine = Vec::new();
    let mut rest = sql;
    while let Some(open) = rest.find('{') {
        let close = rest.find('}').expect("a closed hole");
        parts.push(Part::Text(&rest[..open]));
        parts.push(Part::Hole);
        mine.push(&rest[open + 1..close] == "me");
        rest = &rest[close + 1..];
    }
    parts.push(Part::Text(rest));
    let checked = check_query(schema, &parts).unwrap_or_else(|e| panic!("{sql}: {e:?}"));
    let kept = |holes: &[u32]| holes.iter().any(|h| mine[*h as usize]);
    let owned = checked.owned.into_iter().filter(|t| !kept(&t.holes));
    owned.map(|t| (t.table, t.reach)).collect()
}

fn kept(sql: &str) {
    assert_eq!(untied(&shop(), sql), [], "{sql}");
}

/// The tables of a query that aren't tied, by name, each once.
fn loose(sql: &str, tables: &[&str]) {
    let mut found: Vec<String> = untied(&shop(), sql).into_iter().map(|t| t.0).collect();
    found.dedup();
    assert_eq!(found, tables, "{sql}");
}

#[test]
fn a_read_names_its_owner() {
    kept("select id from orders where customer = {me}");
    kept("select id from orders where {me} == customer and id = {}");
    kept("select id from orders where customer is {me}");
    kept("select id from orders as o where (note is not null and (o.customer = {me}))");
    kept("select name, price from items");
    loose("select id from orders", &["orders"]);
    loose("select id from orders where id = {}", &["orders"]);
    // The number a model gave is no owner.
    loose("select id from orders where customer = {}", &["orders"]);
    loose("select id from orders where customer = 'ana'", &["orders"]);
}

#[test]
fn only_what_every_row_is_held_to_ties() {
    for filter in [
        "customer = {me} or id = {}",
        "not (customer = {me})",
        "customer <> {me}",
        "customer >= {me}",
        "customer is not {me}",
        "customer like {me}",
        "customer in ({me}, 'bob')",
        "customer || '' = {me}",
        "customer = {me} || ''",
        "customer collate nocase = {me}",
        "customer = {me} collate nocase",
        "(customer = {me}) = 0",
        "case when customer = {me} then 1 else 1 end",
        "coalesce(customer = {me}, 1)",
        "note = {me}",
        "customer = customer",
        "customer = (select cast({me} as text))",
        "exists (select 1 from items where customer = {me})",
    ] {
        loose(
            &format!("select id from orders where {filter}"),
            &["orders"],
        );
    }
}

#[test]
fn a_join_ties_what_it_joins() {
    kept("select l.item from orders o join lines l on l.order_id = o.id where o.customer = {me}");
    kept("select l.item from lines l join orders o on o.id = l.order_id and o.customer = {me}");
    kept("select l.item from lines l, orders o where o.id = l.order_id and o.customer = {me}");
    kept("select n.text from notes n join lines l on n.line_id = l.id join orders o on l.order_id = o.id where o.customer = {me}");
    kept("select o.id from customers c join orders o on o.customer = c.id where c.id = {me}");
    kept("select o.id from customers c join orders o on o.customer = c.id where o.customer = {me} and c.id = o.customer");
    kept("select a.id from lines a join lines b on a.order_id = b.order_id join orders o on o.id = b.order_id where o.customer = {me}");
    // Each on its own, though they are the same table.
    loose(
        "select a.id from orders a join orders b on a.id = b.id where b.customer = {me}",
        &["orders"],
    );
    loose(
        "select l.item from orders o join lines l on l.id = o.id where o.customer = {me}",
        &["lines"],
    );
    loose(
        "select l.item from orders o join lines l on l.order_id = o.number where o.customer = {me}",
        &["lines"],
    );
    loose(
        "select l.item from lines l where l.order_id = {me}",
        &["lines"],
    );
}

#[test]
fn a_left_join_ties_the_table_it_joins_and_no_other() {
    kept("select c.name, o.id from customers c left join orders o on o.customer = c.id where c.id = {me}");
    kept("select i.name, o.id from items i left join orders o on o.customer = {me}");
    loose(
        "select o.id, c.name from orders o left join customers c on c.id = {me} and o.customer = {me}",
        &["orders"],
    );
    loose(
        "select o.id, c.name from orders o left join customers c on c.id = o.customer and c.id = {me}",
        &["orders"],
    );
    // `is` is true of two nulls, and a row with no order is nobody's.
    loose(
        "select n.text from orders o left join lines l on l.order_id = o.id and l.id = 99 join notes n on n.line_id is l.id where o.customer = {me}",
        &["notes"],
    );
    // The message says to put it in the join, since `where` would drop the items without one.
    let of = |sql| {
        untied(&shop(), sql)
            .into_iter()
            .map(|t| t.1)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        of("select i.name, l.id from items i left join lines l on l.item = i.name"),
        [Reach::Joins]
    );
    assert_eq!(
        of("select i.name, l.id from items i join lines l on l.item = i.name"),
        [Reach::Reads]
    );
    kept("select i.name, l.id from items i left join lines l on l.item = i.name and l.order_id in (select id from orders where customer = {me})");
    // A `where` on the joined table drops the rows it has none for.
    kept("select o.id, c.name from orders o left join customers c on c.id = o.customer where c.id = {me} and o.customer = c.id");
}

#[test]
fn a_subquery_sees_who_is_meant_around_it() {
    kept("select id from orders o where customer = {me} and exists (select 1 from lines where order_id = o.id)");
    kept("select id, (select count(*) from lines l where l.order_id = o.id) as n from orders o where customer = {me}");
    kept("select item from lines where order_id in (select id from orders where customer = {me})");
    kept("select item from lines where order_id = (select id from orders where customer = {me} order by id desc limit 1)");
    kept("select text from notes where line_id in (select id from lines where order_id in (select id from orders where customer = {me}))");
    loose(
        "select id, (select count(*) from lines) as n from orders o where customer = {me}",
        &["lines"],
    );
    loose(
        "select item from lines where order_id in (select number from orders where customer = {me})",
        &["lines"],
    );
    loose(
        "select item from lines where order_id in (select id from orders where id = {})",
        &["orders", "lines"],
    );
    loose(
        "select item from lines where order_id not in (select id from orders where customer = {me})",
        &["lines"],
    );
    loose(
        "select name from items where price > (select max(copies) from lines)",
        &["lines"],
    );
}

#[test]
fn a_query_in_from_and_a_with_carry_it() {
    kept("select l.item from (select id from orders where customer = {me}) o join lines l on l.order_id = o.id");
    kept("with mine as (select * from orders where customer = {me}) select l.item from mine join lines l on l.order_id = mine.id");
    kept("with mine (n, who) as (select id, customer from orders where customer = {me}) select l.item from mine, lines l where l.order_id = mine.n");
    loose(
        "with mine as (select number as id from orders where customer = {me}) select l.item from mine join lines l on l.order_id = mine.id",
        &["lines"],
    );
    // One half of a `union` says nothing of the other.
    kept("select l.item from (select id from orders where customer = {me} union select id from orders where customer = {me} and id > 3) o join lines l on l.order_id = o.id");
    loose(
        "select l.item from (select id from orders where customer = {me} union select price from items) o join lines l on l.order_id = o.id",
        &["lines"],
    );
    loose(
        "select id from orders where customer = {me} union all select id from orders",
        &["orders"],
    );
}

#[test]
fn a_change_names_its_owner() {
    kept("update orders set note = {} where customer = {me} and id = {}");
    kept("delete from orders where customer = {me} and id = {}");
    kept("delete from lines where id = {} and order_id in (select id from orders where customer = {me})");
    kept("update orders set note = (select min(item) from lines where order_id = orders.id) where customer = {me}");
    let gives = |sql: &str| untied(&shop(), sql);
    assert_eq!(
        gives("update orders set note = {} where id = {}"),
        [("orders".to_string(), Reach::Changes)]
    );
    assert_eq!(
        gives("delete from lines where id = {}"),
        [("lines".to_string(), Reach::Changes)]
    );
    // Given to whoever the text names.
    assert_eq!(
        gives("update orders set customer = {} where customer = {me}"),
        [("orders".to_string(), Reach::Gives)]
    );
    kept("update orders set customer = {me} where customer = {me}");
    kept("update orders set customer = customer where customer = {me}");
    assert_eq!(
        gives("update lines set order_id = {} where order_id in (select id from orders where customer = {me})"),
        [("lines".to_string(), Reach::Gives)]
    );
    kept("update lines set order_id = (select id from orders where customer = {me} and number = {}) where order_id in (select id from orders where customer = {me})");
}

#[test]
fn a_new_row_has_an_owner() {
    kept("insert into orders (customer, number) values ({me}, {})");
    kept(
        "insert into orders (customer, number) values ({me}, 1), ({me}, 2) returning id, customer",
    );
    kept("insert into orders (number, customer) select price, {me} from items");
    kept("insert into orders (number, customer) select number + 1, customer from orders where customer = {me}");
    kept("insert into lines (order_id, item, copies) select id, {}, 1 from orders where customer = {me} and id = {}");
    kept("insert into lines (order_id, item, copies) values ((select id from orders where customer = {me} and id = {}), {}, 1)");
    let adds = |sql: &str| {
        let found = untied(&shop(), sql);
        assert!(
            found.iter().any(|(_, reach)| *reach == Reach::Adds),
            "{sql}: {found:?}"
        );
    };
    adds("insert into orders (customer, number) values ({}, {})");
    adds("insert into orders (customer, number) values ({me}, 1), ('bob', 2)");
    adds("insert into orders (number, customer) select price, name from items");
    adds("insert into orders (number, customer) select price, {me} from items union select price, name from items");
    adds("insert into lines (order_id, item, copies) values ({}, {}, 1)");
    adds("insert into lines (order_id, item, copies) select price, name, 1 from items");
    adds("insert into notes (text) values ({})");
}

#[test]
fn a_row_in_the_way_is_the_same_owners() {
    // The key says whose the row in the way is.
    kept("insert into orders (customer, number, note) values ({me}, 1, {}) on conflict (customer, number) do update set note = excluded.note");
    kept("insert into orders (id, customer, number) values ({}, {me}, 1) on conflict (id) do update set number = 2 where orders.customer = excluded.customer");
    kept("insert into orders (id, customer, number) values ({}, {me}, 1) on conflict (id) do update set number = 2 where orders.customer = {me}");
    kept("insert into orders (id, customer, number) values ({}, {me}, 1) on conflict do nothing");
    // The number may be that of somebody else's order.
    let found = untied(
        &shop(),
        "insert into orders (id, customer, number) values ({}, {me}, 1) on conflict (id) do update set customer = excluded.customer",
    );
    assert_eq!(found, [("orders".to_string(), Reach::Meets)]);
    // `excluded.id` is the number of a row that isn't there: the one that is may be another's.
    loose(
        "insert into orders (id, customer, number) values ({}, {me}, 1) on conflict (customer, number) do update set note = (select min(item) from lines where order_id = excluded.id)",
        &["lines"],
    );
    kept("insert into orders (id, customer, number) values ({}, {me}, 1) on conflict (customer, number) do update set note = (select min(item) from lines where order_id = orders.id)");
}

/// What the review of 27 December 2026 found: each of these reached another owner's row and
/// was taken as tied. `more` is added to the shop's tables.
fn reaches(more: &str, sql: &str) -> Vec<(String, Reach)> {
    let schema = migrate(&[TABLES, more]).unwrap_or_else(|e| panic!("{more}: {e:?}"));
    untied(&schema, sql)
}

fn one(table: &str, reach: Reach) -> Vec<(String, Reach)> {
    vec![(table.to_string(), reach)]
}

#[test]
fn a_number_that_may_be_null_is_nobodys() {
    // SQLite gives the row the next number, and that may be somebody else's order.
    let sent = "create table sent (id integer primary key references orders (id), place text not null) strict;\n-- owned: sent.id through orders";
    for sql in [
        "insert into sent (id, place) values ((select id from orders where id = {} and customer = {me}), {})",
        "insert into sent (id, place) select o.id, c.name from customers c left join orders o on o.customer = {me} where c.id = {me}",
    ] {
        assert_eq!(reaches(sent, sql), one("sent", Reach::Numbers), "{sql}");
    }
    let sure =
        "insert into sent (id, place) select id, {} from orders where id = {} and customer = {me}";
    assert_eq!(reaches(sent, sure), []);
    // Any other column stays null, and the row is nobody's.
    kept("insert into notes (line_id, text) values ((select l.id from lines l join orders o on o.id = l.order_id where o.customer = {me}), {})");
}

#[test]
fn an_index_that_folds_names_doesnt_say_whose_a_row_is() {
    let upsert = "insert into orders (customer, number, note) values ({me}, 1, {}) on conflict (customer, number) do update set note = excluded.note";
    let folds = "create unique index any_case on orders (customer collate nocase, number)";
    assert_eq!(reaches(folds, upsert), one("orders", Reach::Meets));
    let checked = format!("{upsert} where orders.customer = excluded.customer");
    assert_eq!(reaches(folds, &checked), []);
    // One of other columns, or that keeps nothing apart, changes nothing.
    for other in [
        "create unique index by_note on orders (customer collate nocase, note)",
        "create index any_case on orders (customer collate nocase, number)",
    ] {
        assert_eq!(reaches(other, upsert), [], "{other}");
    }
    // Renaming the column doesn't make the index forget.
    let renamed = format!("{folds}; alter table orders rename column customer to buyer;");
    assert_eq!(
        reaches(&renamed, &upsert.replace("customer", "buyer")),
        one("orders", Reach::Meets)
    );
}

#[test]
fn what_a_foreign_key_does_to_others_rows_counts() {
    let sales = |key: &str| {
        format!("create table sales (id integer primary key, customer text not null, {key}) strict;\n-- owned: sales.customer by Customer\n-- owned: items by everyone")
    };
    let item = |how: &str| sales(&format!("item text references items (name) {how}"));
    let falls = one("sales", Reach::Falls);
    let (drop, name) = (
        "delete from items where name = {}",
        "update items set name = {} where name = {}",
    );
    for how in ["cascade", "set null", "set default"] {
        assert_eq!(reaches(&item(&format!("on delete {how}")), drop), falls);
        assert_eq!(reaches(&item(&format!("on delete {how}")), name), []);
        assert_eq!(reaches(&item(&format!("on update {how}")), name), falls);
        assert_eq!(reaches(&item(&format!("on update {how}")), drop), []);
    }
    let priced = "update items set price = 1 where name = {}";
    assert_eq!(reaches(&item("on update cascade"), priced), []);
    for how in ["", "on delete no action", "on delete restrict"] {
        assert_eq!(reaches(&item(how), drop), [], "{how}");
    }
    let new = "insert into items (name, price) values ({}, 1) on conflict (name) do update set";
    let new_name = format!("{new} name = {{}}");
    assert_eq!(reaches(&item("on update cascade"), &new_name), falls);
    let new_price = format!("{new} price = 2");
    assert_eq!(reaches(&item("on update cascade"), &new_price), []);

    // Two rows of the same owner's: the key holds what says so, or is what the owner is by.
    let mine = "delete from orders where customer = {me} and id = {}";
    kept(mine);
    let by = |key: &str| sales(&format!("number integer, {key} on delete cascade"));
    let both = "foreign key (customer, number) references orders (customer, number)";
    assert_eq!(reaches(&by(both), mine), []);
    let bare = "foreign key (number) references orders (id)";
    assert_eq!(reaches(&by(bare), mine), falls);
    let turned = "code text, foreign key (code, number) references orders (customer, number)";
    assert_eq!(reaches(&by(turned), mine), falls);
}

#[test]
fn what_falls_is_followed_as_far_as_it_goes() {
    // items, then boxes that are nobody's, then somebody's sales.
    let boxes = "create table boxes (id integer primary key, item text references items (name) on delete cascade) strict;
        create table sales (id integer primary key, customer text not null, box integer references boxes (id) on delete set null) strict;
        create table stubs (id integer primary key, sale integer references sales (id) on delete cascade) strict;
        -- owned: items by everyone
        -- owned: boxes by everyone
        -- owned: sales.customer by Customer
        -- owned: stubs.sale through sales\n";
    let drop = "delete from items where name = {}";
    assert_eq!(reaches(boxes, drop), one("sales", Reach::Falls));
    // Her own rows as far as they are hers, and then a friend's.
    let gifts = "create table gifts (id integer primary key, giver text not null, line integer references lines (id) on delete cascade) strict;\n-- owned: gifts.giver by Customer";
    let mine = "delete from orders where customer = {me}";
    assert_eq!(reaches(gifts, mine), one("gifts", Reach::Falls));
    // A table that refers to itself, and two that refer to each other.
    let round = "create table a (id integer primary key, b integer references b (id) on delete cascade, up integer references a (id) on delete cascade on update cascade) strict;
        create table b (id integer primary key, a integer references a (id) on delete cascade on update cascade) strict;";
    assert_eq!(reaches(round, "delete from a where id = {}"), []);
    assert_eq!(reaches(round, "update a set id = {} where id = {}"), []);
}

#[test]
fn a_default_gives_a_row_to_somebody() {
    let table = |rest: &str| {
        format!("create table stars (id integer primary key, customer text {rest} references customers (id) on delete set default) strict;\n-- owned: stars.customer by Customer")
    };
    let gone = "delete from customers where id = {me}";
    let given = one("stars", Reach::Falls);
    assert_eq!(reaches(&table("not null default 'bob'"), gone), given);
    // With none, it is nobody's from then on.
    assert_eq!(reaches(&table(""), gone), []);
    assert_eq!(reaches(&table("default null"), gone), []);
}

/// The first thing wrong with the last of some migrations.
fn wrong(texts: &[&str]) -> String {
    match migrate(texts) {
        Ok(_) => panic!("taken: {}", texts[texts.len() - 1]),
        Err(es) => {
            assert_eq!(es[0].0, texts.len() - 1, "{es:?}");
            let e = &es[0].1;
            let text = texts[texts.len() - 1];
            assert!(text.get(e.at.range.clone()).is_some());
            e.message.clone()
        }
    }
}

const ONE: &str = "create table orders (id integer primary key, customer text not null, weight real, tag text collate nocase) strict;\n";

fn said(comment: &str) -> String {
    format!("{ONE}{comment}\n")
}

#[test]
fn a_comment_that_says_whose_is_exact() {
    let good = migrate(&[&said("-- OWNED:  Orders.Customer  by Shop.Customer")]).unwrap();
    let by = |column: &str, name: &str| {
        Some(Owner::By {
            column: column.to_string(),
            name: name.to_string(),
        })
    };
    assert_eq!(
        good.table("orders").unwrap().owner,
        by("customer", "Shop.Customer")
    );
    let everyone = migrate(&[&said("-- owned: orders by everyone")]).unwrap();
    assert_eq!(
        everyone.table("orders").unwrap().owner,
        Some(Owner::Everyone)
    );
    // Other people's comments stay comments.
    for comment in [
        "-- owner: the payments team",
        "-- owned by the payments team",
        "-- not owned: orders.customer by Customer",
        "-- owner: billing.team by alice",
        "-- owned items by hand",
        "/* owned: twice by mistake */",
    ] {
        assert_eq!(
            migrate(&[&said(comment)])
                .unwrap()
                .table("orders")
                .unwrap()
                .owner,
            None,
            "{comment}"
        );
    }
    for (comment, message) in [
        ("-- owned: orders", "doesn't say whose"),
        ("-- owned: orders.customer Customer", "doesn't say whose"),
        ("-- owned: orders.customer of Customer", "isn't `by`"),
        (
            "-- owned: orders.customer by Customer?",
            "isn't the name of a type",
        ),
        ("-- owned: orders by Customer", "which column of `orders`"),
        ("-- owned: orders.customer by everyone", "named alone"),
        ("-- owned: order.customer by Customer", "no table `order`"),
        (
            "-- owned: orders.costumer by Customer",
            "no column `costumer`",
        ),
        ("-- owned: orders.weight by Customer", "is a `real`"),
        ("-- owned: orders.tag by Customer", "has a `collate`"),
        (
            "-- owned: orders.customer through customers",
            "no table `customers`",
        ),
        (
            "-- owned: orders.id through orders",
            "`orders` has no owner",
        ),
        (
            "-- owned: orders.customer by A\n-- owned: orders.id by B",
            "says twice",
        ),
        // One that is meant to say it, and wouldn't.
        ("-- owner: orders.customer by Customer", "only `-- owned:`"),
        ("-- ownd: orders.customer by Customer", "only `-- owned:`"),
        ("--- owned: orders.customer by Customer", "only `-- owned:`"),
        (
            "-- * owned: orders.customer by Customer",
            "only `-- owned:`",
        ),
        (
            "-- owned by: orders.customer by Customer",
            "only `-- owned:`",
        ),
        ("-- owned orders.customer by Customer", "only `-- owned:`"),
        ("-- Owner: orders by everyone", "only `-- owned:`"),
        (
            "/* owned: orders.customer by Customer */",
            "only `-- owned:`",
        ),
        (
            "/*\n * Orders.\n * owned: orders.customer by Customer\n */",
            "only `-- owned:`",
        ),
    ] {
        let found = wrong(&[&said(comment)]);
        assert!(found.contains(message), "{comment}: {found}");
    }
}

#[test]
fn a_table_that_refers_to_an_owned_one_says_whose_it_is() {
    let owned = said("-- owned: orders.customer by Customer");
    let lines = "create table lines (id integer primary key, order_id integer references orders (id)) strict;";
    assert!(wrong(&[&owned, lines]).contains("nothing says whose its own are"));
    for how in ["lines.order_id through orders", "lines by everyone"] {
        migrate(&[&owned, &format!("{lines}\n-- owned: {how}")]).unwrap();
    }
    // In either order in one migration, and only by a foreign key.
    let both = format!("{ONE}{lines}\n-- owned: lines.order_id through orders\n-- owned: orders.customer by Customer");
    migrate(&[&both]).unwrap();
    let bare = "create table lines (id integer primary key, order_id integer) strict;\n-- owned: lines.order_id through orders";
    assert!(wrong(&[&owned, bare]).contains("doesn't refer to `orders`"));
    let folded = "create table people (name text collate nocase primary key) strict;
        create table pets (id integer primary key, person text references people (name)) strict;
        -- owned: pets.person through people\n";
    let named = format!("{folded}-- owned: people.name by Person");
    assert!(wrong(&[&named]).contains("`people.name` has a `collate`"));
}

#[test]
fn an_owner_lasts_until_a_migration_says_otherwise() {
    let owned = said("-- owned: orders.customer by Customer");
    let schema = migrate(&[
        &owned,
        "alter table orders rename column customer to buyer; alter table orders rename to sales;",
    ])
    .unwrap();
    assert!(!untied(&schema, "select id from sales").is_empty());
    assert!(untied(&schema, "select id from sales where buyer = {me}").is_empty());
    // SQLite's way to change a table is to make it again.
    let again = "create table fresh (id integer primary key, customer text not null) strict;
        insert into fresh (id, customer) select id, customer from orders;
        -- destroys: orders
        drop table orders;
        alter table fresh rename to orders;\n";
    assert!(wrong(&[&owned, again]).contains("`orders` had an owner"));
    // Or in two steps, the second long after the first.
    let gone = "-- destroys: orders\ndrop table orders;";
    assert!(migrate(&[&owned, gone]).is_ok());
    let anew = "create table orders (id integer primary key, customer text not null) strict;\n";
    assert!(wrong(&[&owned, gone, anew]).contains("`orders` had an owner"));
    let open = format!("{anew}-- owned: orders by everyone");
    assert!(migrate(&[&owned, gone, &open]).is_ok());
    // Though a table that comes before it by name had its owner through it.
    let lines = "create table lines (id integer primary key, order_id integer references orders (id)) strict;\n-- owned: lines.order_id through orders";
    let errors = migrate(&[&owned, lines, again]).unwrap_err();
    let said = &errors[0].1;
    assert!(said.message.contains("`orders` had an owner"), "{said:?}");
    let help = said.help.as_deref().unwrap_or_default();
    assert!(
        help.contains("`-- owned: orders.customer by Customer`"),
        "{help}"
    );
    let schema = migrate(&[
        &owned,
        &format!("{again}-- owned: orders.customer by Customer"),
    ])
    .unwrap();
    assert!(!untied(&schema, "select id from orders").is_empty());
    let gone = "-- destroys: orders.customer\nalter table orders drop column customer;";
    assert!(wrong(&[&owned, gone]).contains("`orders` had an owner"));
    let open = migrate(&[&owned, "-- owned: orders by everyone"]).unwrap();
    assert!(untied(&open, "select id from orders").is_empty());
    // A table that has its owner through one that has none any more has none itself.
    assert!(
        wrong(&[&owned, lines, "-- owned: orders by everyone"]).contains("`lines` had an owner")
    );
}
