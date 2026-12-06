# 0053: Emojis by name in a string, `"\:frog:"`

- Status: accepted (v0)
- Date: 2026-12-06

## Context

A Cairn string has always held emojis: written as themselves (`"🐸"`), or as `\u{1f438}`. The maintainer asked for native support for emojis. Four readings were put to them: whole emojis counted as one (a family, a flag), shortcodes in strings, emojis in names, and emojis in the compiler's output. They chose **shortcodes in strings**, and then GitHub's list of names.

## Options

**The escape.** `\e{frog}`, `\:frog:`, or `:frog:` with no backslash. `:frog:` alone would change what every existing string with two colons means (`"at 12:30:00"`). C# 13 uses `\e` for the escape character, U+001B, a habit models bring from C#, so `\e{...}` would surprise them.

**The names.** GitHub's gemoji list (MIT licence: the names people and models know from GitHub and Slack, `:tada:`, `:+1:`); Unicode CLDR's short names (official, `thumbs up`, `party popper`); or the Unicode character names already on the machine (no download, but `frog face`, and no names for flags or joined emojis).

## Decision

Chosen by the maintainer: **`\:name:` in a string, with GitHub's gemoji names.**

- **`"\:frog:"` is 🐸.** In a plain string and an interpolated one. A raw string (`"""..."""`) keeps it as written, as it keeps every escape.
- **The names are gemoji's**: 1,913 names for 1,870 emojis, flags included (`\:jp:`), as of 6 December 2026. Skin tones have no names of their own: the modifier is written after, `\u{1f3fd}`.
- **The compiler carries the table** (`crates/cairn-compiler/src/syntax/emoji.rs`, about 60 KB of source), made by `scripts/emoji-table.py` from gemoji's `db/emoji.json`, with gemoji's licence beside it. A program carries only the emojis it writes: the escape is turned into the emoji when the string is read, as `\n` is.
- **An unknown name is C0123**, with the three nearest names as fixes: `"\:frogg:"` offers `\:frog:`. A name with no closing `:` is C0123 too.
- **Both editor grammars** show it as an escape.

## Why

- **A backslash, because it is an escape.** A string's meaning changes only where a backslash says so; text with colons in it is safe.
- **`\:` and not `\e`**, because a C# programmer, or a model, reading `\e` expects the escape character.
- **GitHub's names** because they are the ones people already type, in pull requests and chat, and the ones models have seen most.

## Consequences

- The table changes only by running the script on a newer gemoji list: a name GitHub adds is a name Cairn gains.
- The compiler as WebAssembly grows by the table, well within its budget (decision 0007).
- `\:` was an unknown escape (C0105) before, so no program that compiled stops compiling.

## Open

- Counting a whole emoji as one, `text.Graphemes()` (a family of five code points, a flag of two): the reading the maintainer didn't choose now, and a candidate for the standard library's list.
