create table users (
    id integer primary key,
    email text not null unique,
    name text not null,
    nick text,
    score real not null default 0
) strict;
