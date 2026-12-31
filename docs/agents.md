# Using Cairn from a coding agent

A coding agent can't see an editor. `cairn mcp` gives it what an editor would show: the compiler's errors with their fixes, the type of an expression, where a name is declared and used, a file's outline and documentation, test results, and what an error code means. When an agent can't shift an error, it notices, and hands over everything about it at once. It is a [Model Context Protocol](https://modelcontextprotocol.io) server, so any agent that speaks the protocol can use it.

The design is in decisions [0016](decisions/0016-ai-first-tooling.md), [0031](decisions/0031-holes-and-mcp-server.md), [0038](decisions/0038-a-manager-for-stuck-agents.md) and [0088](decisions/0088-agent-tooling-as-built.md).

## Telling an agent about a project

```bash
cairn init --agent
```

writes the project's notes into `AGENTS.md`, the file most agents read first: its commands and what each is granted, its layout, each capability with what declares it, what is unfinished, and what its namespaces offer (up to 120 lines; past that it says where to ask). It is written from the project, so it says what is true today.

- Cairn owns the block between the `<!-- cairn:begin ... -->` and `<!-- cairn:end -->` lines. Everything outside it is yours and is never changed. Run the command again after the code changes and only the block is replaced.
- `cairn init --agent --check` fails when the block has fallen behind the code. Put it in CI. `--print` shows the block without writing a file.
- Your own notes go in `agents/*.md` in the project, and are composed into the block by name. A note is a plain file there: a link is refused, wherever it points. Nothing is read from a dependency: text a package ships would become instructions to your agent.
- `AGENTS.md` is written only as a file of the project's own: one that is a link, or isn't UTF-8 text, is left as it is, with a message saying so.
- It writes no configuration that starts a program. Connecting the server is the next section.

**With only the npm package, there is no `init --agent`.** The notes it writes send an agent to `cairn mcp`, `cairn why` and `cairn fix`, which the package doesn't have either. Put these lines in the file your agent reads first instead:

```md
The `.crn` files are Cairn. Read node_modules/cairn-lang/language.md before you write any.
After every change run `npx --no-install cairn check` and fix what it says, then
`npx --no-install cairn test`. Never add a `uses` clause or a grant to make an error go away: say
what needs it, and let a person decide.
```

`language.md` is [the language in one page](language.md). An agent that can fetch pages may start at <https://cairnlang.ing/llms.txt>, which lists what to read, each as plain Markdown.

## Connecting

The server is the command `cairn mcp`. It talks over standard input and output and stops when its input closes. It reads files and runs tests only under one folder: the one it was started in, or the one named with `cairn mcp --root <folder>`. Start it in the project's folder (it warns if that folder is your home folder or a whole disk), since an agent that has read hostile text can ask it to read any `.crn` file in there. Most clients are set up with a few lines like these:

```json
{
  "mcpServers": {
    "cairn": { "command": "cairn", "args": ["mcp"] }
  }
}
```

In Claude Code:

```bash
claude mcp add cairn -- cairn mcp
```

`cairn` has to be on the `PATH` the agent runs with; otherwise give the full path to it.

No published client has been run against the server yet: it is tested by speaking the protocol to it. If one doesn't connect, that's a bug worth reporting.

## Outline first, then fill in

Write `todo()` wherever code isn't written yet. It fits anywhere, and the program still checks, builds and runs (stopping with `panic: not written yet` if it reaches one).

This is part of a larger file, which declares `Cell` and a function `Around`:

```cairn
int Steps(List<Cell> seen, Cell start) {
    let queue: List<Cell> = [start];
    let path: List<Cell> = todo("the way there");
    return path.Count;
}
```

`check` then says, for each hole, what would fit (shown here without the fields every message has, such as `file`, `label` and `notes`):

```json
{
  "code": "C0231",
  "severity": "warning",
  "message": "unfinished code: the way there",
  "span": { "line": 3, "column": 28, "endLine": 3, "endColumn": 49 },
  "hole": {
    "type": "List<Cell>",
    "inScope": ["queue", "seen"],
    "nearby": [],
    "functions": ["Around(Cell)"]
  }
}
```

- `type` is what the hole has to be. It is `null` where nothing says, as in `let path = todo();`: write the type on the `let` to be told.
- `inScope` is every name whose value could stand there, nearest first.
- `nearby` is what is one step from a name in scope: a field of it (`item.Price`), or the name wrapped (`Some(item)` where an `Item?` is wanted).
- `functions` is every function that can be called there by its bare name and returns that type.

These say what has the right type, not what is right: a function returning an `int` is listed for every `int` hole.

A hole needs its type written in three places: a top-level `let`, a pattern or a loop's variable, and a lambda whose result is only a hole (write `let f: Func<int, string> = x => todo();` and pass `f`).

`cairn check --format json` prints the same without the server.

**When the project itself is wrong,** in its `cairn.toml` or a migration, `check` says that and nothing else (C0315). Each error's `file` is the one to change, and `unread` says that no file was checked ([decision 0124](decisions/0124-a-mistake-in-the-project-is-an-error.md)).

### Trying candidates

`fill` puts candidates in a hole's place and says how each does, without changing the file:

```json
{ "file": "steps.crn", "candidates": ["Around(start)", "queue", "seen.First().Unwrap()"], "tests": [] }
```

```json
{
  "hole": { "line": 7, "type": "List<Cell>", "message": "unfinished code: the way there" },
  "suggested": false,
  "results": [
    { "candidate": "Around(start)", "checks": true, "tests": { "passed": 1, "failed": 0 } },
    { "candidate": "queue", "checks": true, "tests": { "passed": 0, "failed": 1, "failures": ["two ways on from the start"] } },
    { "candidate": "seen.First().Unwrap()", "checks": false,
      "errors": [{ "code": "C0204", "message": "expected `List<Cell>`, found `Cell`", "line": 7 }],
      "holds": ["Unwrap"] }
  ]
}
```

- Up to ten candidates, each one expression as it would be written there, and nothing else: one that isn't (it closes a bracket it didn't open, or holds a statement) comes back `refused`, with why. `line` says which hole when a file has several, and `occurrence` which on that line.
- `checks` is the file's and its project's: a candidate that breaks another file doesn't check, and its error names that `file`. Candidates are checked for ten seconds in all: in a file that is slow to check, `checks` is null for those left, and `notTried` says so.
- Leave `candidates` out and the hole's own suggestions are tried: the names in scope, what is one step from them, and each function that returns the type and whose arguments only one name in scope each fits.
- `tests` runs the tests on each candidate that checks: an empty list for all of the file's or its project's, or the names of the ones to report. They run with nothing granted, whatever `cairn.toml` grants, so a test that needs a capability isn't run, and only when the whole project is inside the folder the server was started in.
- `holds` names what a candidate contains of `todo`, `panic` and `Unwrap`: one that checks only by putting the hole off, or that can stop the program.

### What rests on unfinished code

`cairn why todo` lists every hole outside the tests with the chains of calls that reach it, as `cairn why Net` does for a capability (`panic`, `Unwrap` and `extern` too). `type_at` on a name whose declaration reaches a hole says so in its `docs`, and `interface` lists such declarations as `unfinished`, beside signatures that otherwise look done.

## When an error won't go away

The server counts, for each file, the attempts at each error that have failed. Between two `check`s, an edit to the error's own line is an attempt at it (and at no other error). An edit within three lines of it to a line the compiler said nothing about is an attempt too, and so are new lines written right next to it. Checking the same text again isn't one, and nor is re-indenting, an edit somewhere else in the file, an edit to another error's or a warning's line (filling in a `todo()`, say), or new code written further below. An error is followed by its code and its place, and the place moves with the lines: it is still the same error when lines above it are added, or when its message changes because the agent tried something else. An error hidden for a while by a syntax error the parser can't read past is remembered. After three failed attempts, `check` marks it, and says once what to do:

```json
{
  "errors": 1,
  "stuck": 1,
  "stuckAdvice": "1 error(s) marked `stuck` have survived 3 or more edits near them, so the message alone isn't working. Call `manager` with this `file` (and the same `text`, if you sent one): ...",
  "diagnostics": [
    { "code": "C0117", "message": "Cairn has no casts", "stuck": { "edits": 3 } }
  ]
}
```

`manager` then hands over, for each error it covers:

- where the error is, with its line of code, the message, the notes, and `editsSurvived`;
- each fix the compiler offers, tried on a copy of the file: the lines `before` and `after`, whether it `clears` the error, and how many errors are left. The file itself is never changed. Where there is no fix, `noFix` says so;

and once for each code:

- what it means, a program from the compiler's tests that produces it, what the compiler says about that program, and the program fixed (as `explain` gives them);
- `spec`: the section of the spec the rule comes from, its own words, and a link to it. Each row of [`errors.md`](errors.md) names its section; the few that are the compiler's limits rather than rules of the language have `noSpec` instead.

Without `line` or `code`, `manager` covers the errors marked `stuck`, or every error if none is, at most five. It can be called at any time, not only on a stuck error. Fixes are tried for three seconds in all: in a file that is slow to check, those left say `notTried`, and `clears` is null. Its `quoted` field says which parts are your file's own text (`codeLine`, `before`, `after`, each line cut at 200 characters) and which come from the compiler.

## The tools

Every tool that takes a `file` reads it from disk. Pass `text` as well to ask about text that isn't saved. Only files ending in `.crn` are read.

A position is a `line` with either a `column` or a `name`: `{"line": 3, "name": "path"}` points at `path` on line 3, and `"occurrence": 2` at the second one on the line. Lines and columns start at 1, and columns count characters.

| Tool | Arguments | Returns |
|---|---|---|
| `check` | `file` | `errors`, `warnings`, `holes`, `stuck` (counts), `stuckAdvice` when something is stuck, and `diagnostics`: each with its code, message, span, notes, fixes as exact edits, `hole` for a `todo()`, and `stuck` for an error three edits near it haven't fixed |
| `type_at` | `file`, a position | `text`, `type`, `expected` (what the code around wants there, when that differs from what is written), and for a name its `declaration` and `docs` |
| `definition` | `file`, a position | `line`, `column` and the `code` on that line |
| `references` | `file`, a position, `declaration` (default true), `budget` | `count` and `references`, each with its line of code |
| `outline` | `file`, `budget` | `declarations`: name, kind, signature, lines, and `members` for a type |
| `docs` | `file`, `name` (`Parse` or `Cell.Row`) | The declaration and its `///` documentation |
| `test` | `path` (a file or folder), `timeoutSeconds` for each file (default 60) | Each test's result: passed or failed, the two values of a failed `Assert`, the stack, and the first 4,000 characters of what it printed. A file of a project is tested with its whole project, so all of the project has to be inside the server's folder. Tests run with nothing granted, whatever `cairn.toml`'s `[test] grant` says: one that allows itself a capability is reported `notRun` |
| `run` | `code` (a program, as text), `timeoutSeconds` (default 10, at most 60) | `ran`, and then `output` (its first 4,000 characters), `exitCode`, or `timedOut`, a `panic` with its `message` and `frames`, and `ms`. A program with errors isn't run: its diagnostics come back as `check` gives them. A program that declares a capability (`uses`) or an `extern` isn't run either: `refused` lists each, with what declares it and its line |
| `explain` | `code` (`C0204`) | What the code means, a program that produces it, what the compiler says about it, the program after the compiler's fix where that leaves no errors, and the section of the spec it comes from |
| `manager` | `file`, and `line` or `code` to choose | `errors`, each with its place, line of code, notes, edits survived and its fixes tried on the file; `codes`, each as `explain` gives it; `notShown` past five |
| `context` | `file`, a position (a declaration's name or a use of it), `budget` in tokens (default 2000, 200 to 20,000) | `declaration`: the text of the function, type or member and its `docs`; `uses`: the signature and doc comment of each declaration of the project it uses, without their bodies; `usedBy` and `tests` (a project's test files, and `test` blocks): each place that uses it, with its line of code. Filled in that order until the budget is spent, measured on the answer as sent (four characters to a token); `tokens` says what it took and `notShown` how many of each part didn't fit. A declaration over the budget on its own is cut to whole lines (`notShown.declarationLines`). A local gives the function it is in |
| `fill` | `file`, `candidates` (up to ten expressions; without it, the hole's own suggestions), `line` when the file has several holes, `tests` (a list of names, or empty for all), `timeoutSeconds` | `hole` (its line, type and message), `suggested`, and `results`: each candidate with `checks`, its first three `errors`, what it `holds` of `todo`, `panic` and `Unwrap`, and `tests` (`passed`, `failed`, `failures`, `notRun`, `notFound`) |
| `interface` | `path` (a folder or a file of a project), `package` (one that the project uses, to see what it offers instead), `public` (default false), `budget` | `packages`: those the project uses, each with its `version` in use, what its line allows it (`uses`, `modules`) and what its code `asks` for; `interface`: what the namespaces there offer other files, as Cairn declarations without bodies, with the first paragraph of each doc comment. Nothing private, and nothing an opaque type is made of |
| `schema` | `path` (a project's folder, or one in it), `table` for one alone, `budget` | `migrations`: the names of the files in `db/`, and `tables`: what they make ([decision 0113](decisions/0113-sqlite-first-and-smaller.md)). One whose rows are somebody's has an `owner`: the type, and the condition a query on it needs ([decision 0129](decisions/0129-tables-with-an-owner.md)). Each table has its `columns` (a `name` and a `type`, with `null`, `default` and `numbered` where they are so), `primaryKey`, `unique`, `references` and `indexes`. Worked out from the files alone: **the database is never opened**, so no answer holds anyone's data, and none says which migrations have been applied |

When a tool can't answer (no such file, nothing at that position), it says why in words, and the result is marked as an error.

**Answers that grow with the project have a budget** (decision 0054). `references`, `outline`, `interface` and `schema` stop at `budget` estimated tokens (four characters to one; default 8,000, from 200 to 20,000), keeping whole entries in order and skipping one that doesn't fit, and then say `notShown`: how many were left out (`{"references": 12}`, `{"declarations": 3}`). `references` still gives the full `count`. `outline` shows a type too large for what is left with the members that fit and `membersNotShown`. An answer that fits says nothing about it. Ask `interface` for one folder at a time when a project's is too large, and `schema` for one `table`. `check` stops at 200 diagnostics, and `test` cuts each test's output.

## What it doesn't do

- **It doesn't change files.** `check` gives each fix as exact edits; the agent applies them with its own tools.
- **A file of a project is answered as part of it** (a folder with a `cairn.toml`): `check` checks it with the project's other files, read from disk as they now are (files added or removed since the last question included), and `definition`, `references` and `type_at` cross files. To use a namespace, read its `interface` in place of its files. A file outside any project is on its own. `test`, given a file of a project or the project's folder, builds the whole project and runs the tests of what was named. A failed `Assert` in another file's function has that `file` in its `at`.
- **`test` and `run` need Node.js 22 or later**, as `cairn test` does.
- **`run` grants nothing.** Today a Cairn program's only effect is printing, and `run` keeps it that way: it refuses anything that declares a capability, rather than run it with the capability missing, as a host that grants fewer than a program declares refuses to load it. It takes one file on its own, not a project's namespaces. Its objects may take 256 MB and its buffers another 256 MB; past either, Node stops it.
