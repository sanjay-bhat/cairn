-- The films, as `data/films.tsv` has them: `src/store.crn` puts them here the first time.
create table films (
    -- The film's number at TMDb.
    id integer primary key,
    -- Its place in the file. The recommender breaks a tie by it, as the Rust version does.
    place integer not null unique,
    title text not null,
    genres text not null,
    keywords text not null,
    director text not null,
    actor1 text not null,
    actor2 text not null,
    actor3 text not null,
    year integer not null,
    average real not null,
    votes integer not null
) strict;

-- The films somebody likes.
create table liked (
    person_id integer not null,
    film_id integer not null references films(id),
    since integer not null,
    primary key (person_id, film_id)
) strict;
-- owned: liked.person_id by Person
