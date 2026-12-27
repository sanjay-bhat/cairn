create table customers (id text primary key) strict;
create table items (name text primary key, cents integer not null) strict;
create table orders (
    id integer primary key,
    customer text not null references customers(id),
    item text references items(name) on delete set null,
    unique (customer, id)
) strict;
-- One for each order that has gone out.
create table sent (id integer primary key references orders(id) on delete cascade, place text not null) strict;
create table gifts (
    id integer primary key,
    giver text not null,
    order_id integer not null references orders(id) on delete cascade
) strict;
create table thanks (
    id integer primary key,
    writer text not null,
    order_id integer not null,
    foreign key (writer, order_id) references orders(customer, id) on delete cascade
) strict;
create table names (id integer primary key, customer text not null, name text not null, unique (customer, name)) strict;
-- However a customer's name is spelled, one of each.
create unique index names_any_case on names (customer collate nocase, name);
create table drafts (id integer primary key, customer text not null) strict;
create table replies (
    id integer primary key,
    customer text not null,
    draft_id integer references drafts(id) on delete set null
) strict;
create table "order" (id integer primary key, customer text not null) strict;

-- owned: customers.id by Customer
-- owned: orders.customer by Customer
-- owned: sent.id through orders
-- owned: thanks.writer by Customer
-- owned: names.customer by Customer
-- owned: "order".customer by Customer
-- owned: items by everyone
-- owned: gifts.giver by Customer
-- owned: drafts.customer by Customer
-- owned: replies.customer by Customer
