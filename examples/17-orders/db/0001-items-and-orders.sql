-- What is for sale, and what was ordered.
create table items (
    id integer primary key,
    name text not null unique,
    cents integer not null check (cents > 0),
    stock integer not null check (stock >= 0)
) strict;

create table orders (
    id integer primary key,
    -- The customer's own name for the order. Sent twice, it is one order.
    reference text not null unique,
    item_id integer not null references items(id),
    count integer not null check (count > 0),
    made_at integer not null
) strict;

insert into items (name, cents, stock) values ('Teapot', 2400, 3), ('Mug', 900, 12);
