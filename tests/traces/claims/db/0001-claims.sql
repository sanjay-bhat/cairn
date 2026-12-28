create table claims (
    id integer primary key,
    who text not null,
    cents integer not null,
    paid integer not null default 0
) strict;

insert into claims (id, who, cents) values (1, 'Hush Ana', 1200), (2, 'Hush Bob', 90000), (3, 'Hush Cleo', 450);
