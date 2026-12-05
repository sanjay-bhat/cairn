# 0042: `text[i]` is a one-character string

- Status: accepted (v0)
- Date: 2026-12-04

## Context

Decision 0006 gave strings UTF-16 semantics and ruled that "indexing a string by integer is not allowed". Chapter 2 says Cairn has no character type: a one-character string is a `string`, got with `s.Slice(i..i + 1)`.

Three things have happened since:

- **The checker never enforced the ban.** `text[0]` and `foreach (c in text)` pass `cairn check`, with no type the checker stands behind, and then `cairn build` answers C0301: it can't compile them yet, and no phase had them on its list.
- **Models write both.** The model benchmark's notes say so, and its harness counts such an answer apart, as the compiler's gap and not the model's mistake. In the published run it happened once in 480 attempts: a parser that wrote `s[pos] == " "` (task 025). The primer those models were given shows `Slice(i..i + 1)` for a character, so that run says little about what a model writes with no primer in front of it.
- **Decision 0018 left a question open**: what a string's `Length` and `Slice` count, "the host's units" for now.

## Options

1. **A one-character string.** `text[i]` is a `string` holding one UTF-16 unit, the unit `Length` and `Slice` count. No new type. JavaScript and TypeScript do exactly this.
2. **A `char` type**, as in C#: `text[i]` is a `char`, with `'a'` literals and arithmetic (`c - 'a'`). It is what C#-trained models write, and the fastest. It is also a new primitive type through the checker, the compiler, the formatter, both grammars and the library, and a new class of mistake (`char` against a one-character `string`) for the compiler to explain. C#'s `char` is a UTF-16 unit too, so it buys no more correctness.
3. **Keep indexing out**, as decision 0006 said: the checker rejects `text[i]` with a fix to `text.Slice(i..i + 1)`. Nothing to build. Every model pays a round for it, and the code is noisier.
4. **Index by whole character.** Indexing would cost time in proportion to the string's length, or strings would need a different representation, which gives up handing a string to JavaScript without a copy (decision 0006). Not offered.

## Decision

Option 1, chosen by the maintainer.

- **`text[i]` is a `string` of one UTF-16 unit.** It is a promise (decision 0041): it panics when `i` is out of range. `text.Get(i)` is the question, a `string?`.
- **`text[a..b]` is `text.Slice(a..b)`**, as for a list.
- **`foreach (c in text)` visits `text[0]`, `text[1]` and on**: each `c` is a one-unit string.
- **`text.Split("")` gives the same pieces**, one unit each. Today it splits between whole characters, the one place a string was counted differently; decision 0018's "between characters" now means units.
- **A string's `Length`, its indexes and its ranges count UTF-16 units on every host**, the browser or not. That is decision 0006's model, said plainly, and it closes decision 0018's open question.
- **Characters as numbers**: `text.CodeAt(i)` is the unit at `i` as an `int` from 0 to 65,535, a promise by its name. `string.FromCode(n)` goes back and is a question: a `string?`, `None` when `n` isn't in that range.
- **Whole characters**: `text.Runes()` is a `List<string>` of them, each one or two units. An emoji is two units and one rune. Half a pair with no partner comes out as a one-unit string of its own.
- **There is still no `char`, and no `'a'`.** A C#-style character literal is an error with a fix to `"a"`, one more of the habits from other languages the compiler names (decision 0033). Today it is two unhelpful errors (an unexpected character, then an unknown name).
- **A string doesn't change.** `text[i] = "x"` is an error, as assigning to a record's field is.
- **Half a pair is still a string.** `text[i]` on an emoji gives a string holding one half. It compares and hashes by its units like any string.
- **A half can be written and printed.** Values print as the code that makes them (decision 0015), so the escape `\u{...}` takes any value up to `10ffff`, a half included: `"\u{d83d}"`. A half with no partner prints as that escape. Today the lexer refuses such an escape and a half prints as U+FFFD; both change when this is built.
- **Where text leaves for a host that wants UTF-8**, a half on its own becomes U+FFFD, as it does in JavaScript's own encoder.

Two things the compiler must do, since a loop over a string's characters is the inside of every parser:

- Comparing `text[i]` with a one-unit literal (`text[i] == "("`) compares two numbers and makes no string.
- `foreach` over a string makes no list of its characters first.

C0301 for both now names Phase 4, which has them on its list.

## Why

- **"Your model writes" (decision 0032).** `text[i]` is how nearly every language a model has learned takes a character, and the one benchmark answer that reached for it had a primer in front of it saying otherwise. The language can meet the habit, or charge a round for it each time.
- **No new type.** One kind of text is one thing fewer to convert between, and the language stays small (decision 0007). `"a"` against `'a'` is a mistake that can't be made.
- **It is what TypeScript does**, and models write more TypeScript than anything else Cairn resembles. `text[i] == "("` reads the same in both.
- **One unit everywhere.** `Length`, `Slice`, brackets and `foreach` all count the same thing, so `text[text.Length - 1]` is the last one and a loop from `0` to `Length` visits what `foreach` does. Counting whole characters in one of them and units in the others would be a trap.
- **UTF-16 units are the honest cost of decision 0006**, which keeps a Cairn string a JavaScript string with no copy between them. `Runes()` is there when half an emoji matters.
- **Numbers by name, not by cast.** `CodeAt` and `FromCode` do what `c - 'a'` does in C#, without a type whose only job is to be converted.

## Consequences

- **Two lines of decision 0006 are superseded by this record**: its rule against indexing, and its description of `Runes()` as walking scalar values (a half with no partner is no scalar value, and comes out anyway). The rest of 0006 stands.
- The lexer keeps string literals as UTF-16 units, not as Rust strings, so that a half can be written. A literal reaches the module today as the name of an import, and a name must be valid UTF-8, so a literal holding a half needs another way in (built from its units when the module starts). The same care is needed wherever a literal's text passes through UTF-8: messages, and the JSON `cairn lsp` and `cairn mcp` write.
- The character literal's error needs the lexer, the formatter and both editor grammars to know `'`.
- Open and inclusive ranges on `Slice` (`text[2..]`, `text[..=3]`), a gap left from Phase 2 for lists too, are built with this.
- Chapter 2 of the spec describes indexing, and the open question on `Length` and `Slice` leaves `spec/README.md`.
- Built with the library milestone of Phase 4 (`docs/phase-4.md`): the checker gives `text[i]` and the loop variable the type `string`, the compiler builds both, and the corpus gains programs for them.
- Programs in `examples/` that take a character with `Slice(i..i + 1)` are changed to `text[i]` when it builds.
- The string benchmark gains a loop over characters, so the two things the compiler must do are measured.

## Open

- Tests on a character (`IsDigit()`, `IsLetter()`, `IsWhitespace()`), decided with the library's list (decision 0041).
- `Graphemes()`, the characters a person sees (a flag, a family emoji), which needs Unicode's tables in the compiler's output.
- Whether `Runes()` should be something `foreach` walks without making a list.
