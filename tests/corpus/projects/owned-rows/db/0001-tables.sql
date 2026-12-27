create table customers (id text primary key, name text not null) strict;
create table orders (
    id integer primary key,
    customer text not null references customers(id),
    number integer not null,
    note text,
    unique (customer, number)
) strict;
create table lines (
    id integer primary key,
    order_id integer not null references orders(id),
    item text not null
) strict;
create table seats (id integer primary key, club integer not null, name text not null) strict;
insert into customers values ('ana', 'Ana'), ('bob', 'Bob');
insert into orders values (1, 'ana', 1, 'by the door'), (2, 'bob', 1, 'ring twice'), (3, 'ana', 2, null);
insert into lines values (1, 1, 'teapot'), (2, 2, 'mug'), (3, 2, 'spoon'), (4, 3, 'mug');
insert into seats values (1, 7, 'front'), (2, 8, 'back');

-- owned: customers.id by Customer
-- owned: orders.customer by Customer
-- owned: lines.order_id through orders
-- owned: seats.club by Club
