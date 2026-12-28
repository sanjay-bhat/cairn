create table chats (
    id integer primary key,
    saved text not null default '',
    taken_until integer not null default 0
) strict;
