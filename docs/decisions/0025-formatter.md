# 0025: `cairn fmt`: what the one style is, and what the formatter leaves alone

- Status: accepted (v0)
- Date: 2026-12-01

## Context

Decision 0001 promised a formatter with one style and no options, so that code from different people and different coding agents looks the same and diffs stay small. Phase 3 milestone 2 builds it, which means writing the style down and choosing how the formatter works.

## Options

| Option | Why not |
|---|---|
| **Work on tokens: keep every token and comment, decide the white space between them** | Chosen |
| Print the syntax tree from scratch (Prettier, rustfmt, Gleam) | Decides line breaks too, which is the best result. But it needs comments attached to the tree, a layout engine, and a rule for every construct; a mistake in any of them changes or loses code. Worth doing later, behind the same command |
| Indentation only | Leaves `x=a+b` and `foo( a,b )` as they are, which is most of what a formatter is for |

## Decision

`cairn fmt <files or folders>` rewrites `.crn` files in place. `--check` changes nothing, lists the files that would change, and exits with an error: that's the CI form.

**The style**

- **Indentation** is four spaces. A line inside brackets is one level deeper than the line that opened them, however many brackets that line opened. A line that carries a statement on (it follows a line that didn't end in `;`, `{`, `}` or `,`) is one level deeper.
- **`{` ends the line it opens**, and `else` follows its `}` on the same line.
- **One space** around binary operators, `=`, `=>` and `??`; after `,`, `;` and `:`; between a keyword and `(`; and inside the braces of a one-line block: `{ return x; }`, `{ }`.
- **No space** inside `(` `)` and `[` `]`; before `,` `;` or a call's `(`; around `.`, `?.` and `..`; after `!` and a negating `-`; before `?`; or inside the `<` `>` of type arguments.
- **`:` stands apart** before the interfaces a type implements and in `where T : Comparable<T>`, and sits against the name everywhere else: `x: int`, `["key": 1]`.
- **Blank lines**: one at most, and none just inside a bracket's two ends. The file ends with one newline, and no line ends in spaces.

**What it leaves alone**

- **Where a line breaks.** The formatter joins `{` and `else` to the line before, and otherwise keeps the author's lines. It doesn't wrap a long line or pull a short one back together.
- **A comment at the end of a line** stays as far from the code as the author put it, so columns of comments stay aligned.
- **Text inside strings and comments.** A comment over several lines moves as one piece.
- **The space in `f(x) [0]` and `f(x) (1)`**: after a `)`, a bracket may be an index or a call, or the start of something else (`if (c) [1] else [2]`), so it stays as written.

Line ends become `\n` (a string over several lines keeps its own). A `.crn` file is the only kind it rewrites: another file named on the command line is refused, and links inside a folder aren't followed.

**Safety.** The formatter changes only white space, and checks: the tokens of its output have to be the tokens of its input, and its comments the comments, or it leaves the file as it was and reports an internal error (C0399): never a silent skip. Two tokens that would read as something else side by side (`- -a`, `t.0 .1`) always keep a space. A file that can't be split into tokens (an unclosed string) is refused. A file that doesn't parse is still formatted, except that `<`, `>`, `:` and `??` keep their spacing, since only the parser knows which kind each one is (type brackets or comparison; `x: int` or `: Shape`; the operator or two optionals).

## Why

- **Tokens, not the tree**, because the first job of a formatter is to be safe to run on everything, every time, and this one can't change a program's meaning by construction. It also formats code that doesn't parse yet, which is what an editor's format-on-save meets most.
- **The author's line breaks** are the one thing a token formatter can't decide well, and a person's choice of where to break a long call is usually better than a width rule's.
- **No options** (decision 0001): the value is that nobody discusses it.

## Consequences

- Two people can still break the same long expression differently; the formatter won't reconcile them.
- `cairn fmt` wants its paths spelled out, `.` included: it rewrites files, and a repository can hold programs that are deliberately wrong (this one's error corpus).

## Open

- A printer from the syntax tree that also decides line breaks, with a line width.
- Sorting `using` lines, and warning on names that break the naming convention (chapter 1 says the formatter does).
- Formatting from standard input, for editors (the language server, M4, calls the library directly).
