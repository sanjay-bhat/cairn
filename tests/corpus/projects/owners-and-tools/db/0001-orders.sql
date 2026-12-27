create table orders (
    id integer primary key,
    customer text not null,
    item text not null
) strict;
-- owned: orders.customer by Customer
