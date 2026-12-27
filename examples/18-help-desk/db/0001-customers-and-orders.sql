create table customers (
    id integer primary key,
    name text not null,
    -- The SHA-256 of their key, so that nobody who reads this table can sign in.
    key_hash text not null unique
) strict;

create table orders (
    id integer primary key,
    customer_id integer not null references customers(id),
    item text not null,
    state text not null default 'waiting' check (state in ('waiting', 'shipped', 'cancelled'))
) strict;
create index orders_by_customer on orders (customer_id);

-- Whose the rows are. From here on, no statement of the program's reads or changes one
-- without saying whose, or it doesn't compile (decision 0129).
-- owned: customers.id by Customer
-- owned: orders.customer_id by Customer

-- Two to try it with, whose keys are `ana-key` and `bob-key`.
insert into customers (id, name, key_hash) values
    (1, 'Ana', 'd9b755f8ed95d97fd35a7d1202cd359f942d142b344db00eb19e3c6e26be9ac9'),
    (2, 'Bob', '9b94dc1a51a38769f135edf04033ad7f2f487b6c25929be7a861cfc1ab10cf98');
insert into orders (id, customer_id, item, state) values
    (1, 1, 'Teapot', 'shipped'), (2, 1, 'Mug', 'waiting'), (3, 2, 'Ladder', 'waiting');
