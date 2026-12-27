create table customers (
    id text primary key,
    name text not null
) strict;

create table orders (
    id integer primary key,
    customer text not null references customers(id),
    note text
) strict;

create table lines (
    id integer primary key,
    order_id integer not null references orders(id),
    item text not null
) strict;

create table items (name text primary key, cents integer not null) strict;
