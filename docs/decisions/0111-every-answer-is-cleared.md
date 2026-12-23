# 0111: every answer is cleared of the run's keys

- Status: accepted (v0); it changes points 6 and the cost given in [0105](0105-what-the-audit-of-phase-5-changed.md)
- Date: 2026-12-23

## Context

A key the host holds is taken out of what a service answers, so that a program that may use the key can't read it ([0100](0100-a-key-is-used-not-read.md), 0105). The last change to that code had not been reviewed by anyone but its author. Two fresh agents reviewed it before v0.1.0, the second after the first's findings were fixed and again after its own were. What they found in v0.0.67 and earlier:

- **A key came out whole, through base64 in lines.** An answer is given out a line at a time where no key can go on past the line. A line was taken to be base64 by its last sixteen characters, and a page writes base64's `+` as `&#43;`. The program chose the user name sent with the key, and so where the lines broke: 16 of 113 names it tried gave it the key. The second agent did it with no page: in text folded at 76 characters the first line may end in only a little of the base64, too little to be taken for any.
- **The same service under another name was not cleared**, since only answers from a host the key is named for were.
- **A password with accents** came back whole from a service that read its bytes as Latin-1.
- **An honest answer that came slowly was lost.** What waits to be cleared counted as nothing having come, so words sent one at a time without a line break ended as `TimedOut`.

## Decision

1. **Every answer a run is given is cleared of every key its host holds,** whichever host it comes from. No answer to such a run says how long it was. Refusing `Range` and codings that can't be undone stays with the hosts a key is named for, since other services need them.
2. **A line that could go on in the next is kept until the next has come:** one that ends in any of base64's characters or in `=`, once its escapes are undone by the same code that reads the answer. How much of the line looks like base64 isn't asked, nor how long the line is. A blank line does as the line before it did, but after a line of a server-sent event, which it ends.
3. **More is undone:** a backslash before any character, octal, and mail's quoted-printable, inside the other ways too; and a key's bytes are looked for as they are when read as Latin-1 and written as UTF-8 again.
4. **The names of headers are cleared, and the loader's own errors, in small letters too,** since that is how a header's name and a host's name come.
5. **`idle` is how long a service may send nothing.** Every piece that comes starts it again, whether or not the program can be given it yet.
6. **What a text costs to read doesn't depend on the key,** and what is kept is read again only when some of it can be given out, or when it has doubled.
7. **A key changed while an answer is arriving is looked for from then on.**

## Why

- **A program picks the name it asks under.** A rule that rests on which host was asked rests on the attacker's choice, which 0105 had already said of three other things.
- **An answer cut in pieces has to give what a whole one gives.** That is how the tests are written now, for every way to write base64's three awkward characters inside every other, a line at a time.

## Consequences

- In a run whose host holds a key, answers from every host are read. On an Intel laptop that is about 40 MB a second for JSON, 6 for pictures and 2 for base64, more slowly than 0105 says, since more ways of writing are undone. A run without a key pays nothing.
- An answer may cost 192 times its length to read before it is given up on, where 0105 had 64. An ordinary one, a PDF in base64 beside a link, costs about 90, and came back as `***` until its test was written. The dearest text the reviewer made, hex inside hex inside hex, held the thread for up to two seconds at a time. It takes a granted service that repeats what the program wrote.
- **In a run whose host holds a key, a streamed line that ends in a letter or a digit arrives with the next line,** or after 8 KB, or when the answer ends; if the service then says nothing for as long as `idle`, that line is lost with the request. A service that sends `ready` and waits to be answered before it says more therefore waits for good, since the program hasn't been given it: such a service has to send JSON, events or a full stop. Lines of JSON, sentences with a full stop and server-sent events arrive when they are sent. Log lines that end in a word, prose without a full stop, headings before a blank line, and CSV without quotes come one line late. Holding fewer lines would mean asking what a line looks like, which failed each time: sixteen characters of base64, then a longer list of them, then "no line under sixteen", which text folded twice gets round, then a list of how an escape ends, which an escape inside another isn't on.
- `Http.Get` and the others wait for the whole answer anyway, so they clear it in larger pieces.
- A service that sent 17 bytes at a time cost 9 seconds of processor time in 12 with a key of 2,400 characters. It costs what it does without a key: under one.

## Open

- A key in capitals it wasn't written in, one with characters put between its own, or one as a list of numbers, still gets past. The threat model lists them.
- A service that puts text of several lines into a server-sent event without starting each with `data:`, which the format doesn't allow, can show a key in base64 across a blank line.
- A stream's pieces can tell how long a key is. The threat model said they told nothing, and no longer does.
