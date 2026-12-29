# Films

A page that finds you a film. Type a title and you get five films like it. Type a sentence, "something like Inception, but older", and an agent answers it as it writes, from the same 4,803 films. The ones you like are kept.

It's the first program in Cairn that somebody uses, and [Dolmen](../../docs/decisions/0130-phase-9-is-dolmen.md), the framework, is to be taken from it.

## Start it

You need Node.js 24.20 or newer, Cairn 0.1.8 or newer, and a key for Anthropic's API in `ANTHROPIC_API_KEY`. In this folder:

```bash
cairn db migrate --apply
```

```bash
cairn run
```

The page is at <http://127.0.0.1:8080>, on your machine and nowhere else. The first start puts the films in the database.

- **Titles ask no model and cost nothing.** `cairn run` still wants the variable set, since the program could ask one: any text will do if you only use titles.
- **A sentence costs a small part of a cent,** and the page says what each one did. `cairn.toml` has the price it goes by, and the most the page may ask in all.
- **`cairn run -- Heat "Toy Story"`** answers here, with no page.
- **`cairn run --trace trace.jsonl`** writes a line for each thing the agent did: what it called, how long it took, what it cost. No question and no answer is in it.

## What is where

| File | What it does |
|---|---|
| `src/catalog.crn`, `src/similar.crn`, `src/recommend.crn`, `src/titles.crn` | Films, and how they are compared: the [Rust version](https://github.com/sanjay-bhat/film_recommendation_engine)'s way, and one of its own for the agent (`Alike`) |
| `src/search.crn` | Finding films by genre, by person or by what they are about |
| `src/store.crn`, `db/` | The database |
| `src/finder.crn` | The agent: its instructions, and its four tools, none of which can change anything |
| `src/answer.crn` | Its answer, turned into what the page is told while it is written |
| `src/web.crn`, `page/` | The page |
| `evals/questions.csv`, `tests/questions.crn` | Forty questions, and what makes an answer to each a good one |

## Test it

```bash
cairn test
```

`tests/answers.crn` holds hundreds of answers to the Rust version's, and `tests/asked.crn` has the agent's model taken over, to see that it can neither change what you like nor read what somebody else does.

The forty questions are scored by the database, not by another model: every film an answer names is looked up, and has to be what was asked for. Change the agent's instructions and ask them again:

```bash
cairn eval --live --most 0.10
```

That asks a real model, about a hundred times, for two or three cents, and stops at ten. The answers go into `recordings/`, and `cairn eval` alone scores those again for nothing, which is what CI does.

## The films

`data/films.tsv` was made by `tools/export.rs` from the two CSV files of the Rust version, a set that ends in 2016. Some films you would expect aren't in it. *Heat* (1995) is one, and the agent says so.
