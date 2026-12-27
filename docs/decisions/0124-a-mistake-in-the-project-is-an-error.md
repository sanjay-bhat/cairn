# 0124: A mistake in the project is an error like any other

- Status: accepted (v0)
- Date: 2026-12-26

## Context

A project can be wrong outside its programs: in `cairn.toml`, in a migration, in a folder's name, or in what npm installed of a module it pins. Such a mistake was one line of text with no code, and none of what reads errors for a living could read it.

- **`cairn check --format json` printed nothing at all** on standard output, natively and from npm. The line went to standard error. A tool that parses the output got an empty string.
- **`cairn mcp` and the editors said something false.** They gave up on the project without a word and checked the file on its own. In the example `17-orders`, one misspelt type in a new migration gave a coding agent 11 errors in `src/main.crn`, a file with none. The first told it to add the `[database]` section that was already there; the others were about types and functions declared in the next file. The migration wasn't mentioned.

An agent repairs what it is told. Told that, it breaks a program that was right.

## Options

1. **Print the line as JSON too,** with neither code nor place. The least work, and a reader of errors would still need a second way to read this one.
2. **Check the files anyway,** with the tables and the settings as far as they could be read. That is what an editor does while a migration is half written, for a project it has read before. For one it hasn't, there is nothing to go by, and the false errors stay.
3. **Make it an error like the others,** with a code and a place, and check no file until it is gone.

## Decision

The third. The code is **C0315**.

- **`cairn check` says it with its code,** and with the line where there is one: `error[C0315]: cairn.toml:6:1: ...`. As JSON it is an entry of `diagnostics` with the fields every other has, `file` being the file to change. `files` is 0, since none was checked.
- **`cairn mcp`'s `check` gives the same,** for any file of the project, with `unread`, a sentence that says no file was checked and what to do. The other tools that are asked about a file answer that its project can't be read, and why.
- **An editor shows it at the top of the file that was opened,** naming the file it is in, and nothing else about that file. A project the editor has read already goes on with the tables it had while its newest migration is wrong, as before.
- **A line of `cairn.toml` is never quoted,** by the error or beside it. The likeliest mistake under `[run.secrets]` is the secret itself.
- **What is printed holds nothing a terminal would obey,** in the message or the file's name: the project may be somebody else's. Migrations had this already, and `cairn.toml` didn't.

The other commands say what they said before, without the code.

## Consequences

- Fields are only added, so [what is promised](../promises.md) holds. A tool that took empty output for "it failed" now gets the reason, and the exit code is still 1.
- One type, `Broken`, carries it from the compiler's library to both commands and both servers, so a new way for a project to be wrong has a file from the start.
- A migration has several mistakes at once, and `cairn.toml` one at a time: its reader stops at the first.
- `cairn test --format json` still says it as text. It reports tests, and has nothing to put a project's mistake in yet.
