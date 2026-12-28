create table owner (id integer primary key, name text not null) strict;
create table pet (id integer primary key, owner integer not null references owner(id), name text not null) strict;
insert into owner (id, name) values (1, 'hush'), (2, 'hush');
insert into pet (id, owner, name) values (1, 1, 'hush');
