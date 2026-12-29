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

## The shop

The page is a video shop that somebody turned into a zoetrope: a round room, all 4,803 films on its wall as tapes, and you in the middle.

- **Drag to spin it,** scroll to step nearer, click a tape to take it off the shelf. Turn it over, keep it, put it back, or throw it.
- **Shelve it another way** (year, rating, director, the colour of the box) and every tape flies to its new place. The dial takes the shop back to 1916, and a tape you look for comes back whatever it says.
- **The clerk is a television.** A title, or the name of whoever made a film or is in it, finds its tape and is free. A sentence goes to the agent, and its answer is printed on a slip while the tapes it names come off the wall. Take a tape down meanwhile, and the answer goes on.
- **What you keep** is in a pile by the counter, and is there tomorrow.
- **There is a red button** that says "Don't".

With the keyboard: the arrows turn you, `+` and `-` step nearer and back, Enter takes the tape in front of you, Escape puts it back. A system set to reduce motion gets a shop that keeps still: a press of an arrow is one step, and what falls is on the floor at once. Sound is off until you turn it on.

Nobody has given us the posters, so each box is drawn from what is known of its film. It is all WebGL and Web Audio written here, with no library, and nothing on the page comes from anywhere else. **<http://127.0.0.1:8080/quiet>** is the same program with a plain page: a box to type in, and films in a list.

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
| `src/web.crn` | What the page can ask, and the files it is made of |
| `page/index.html`, `page/shop.css`, `page/shop.js` | The shop: what is pressed, and what is in your hand |
| `page/room.js`, `page/tape.js`, `page/clerk.js`, `page/sound.js`, `page/talk.js` | The room, the boxes, the clerk's face, every sound, and how an answer is read as it is written |
| `page/quiet.html`, `page/quiet.css`, `page/quiet.js` | The plain page |
| `evals/questions.csv`, `tests/questions.crn` | Forty questions, and what makes an answer to each a good one |

## Test it

```bash
cairn test
```

`tests/answers.crn` holds hundreds of answers to the Rust version's, and `tests/asked.crn` has the agent's model taken over, to see that it can neither change what you like nor read what somebody else does.

The forty questions are scored by the database, not by another model: every film an answer names is looked up, and has to be what was asked for. The scoring has tests of its own, with false answers that once passed. It can't judge what an answer says of a film in passing: that *Toy Story* is a western still gets by. Change the agent's instructions and ask them again:

```bash
cairn eval --live --most 0.10
```

That asks a real model, about a hundred times, for two or three cents, and stops at ten. The answers go into `recordings/`, and `cairn eval` alone scores those again for nothing, which is what CI does.

## The films

`data/films.tsv` was made by `tools/export.rs` from the two CSV files of the Rust version, a set that ends in 2016. Some films you would expect aren't in it. *Heat* (1995) is one, and the agent says so.
