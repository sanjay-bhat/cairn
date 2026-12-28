# The test corpus

Cairn programs, each next to what the compiler and the program should produce. `cargo test --test corpus` checks them all; CI runs it on every push. Decision 0014 explains why it's laid out this way.

| Folder | What's in it | Must |
|---|---|---|
| `errors/` | One or more programs for every error code in `docs/errors.md`, named after the code: `C0204-type-mismatch.crn` | Produce the code in their name |
| `run/` | Programs the compiler builds today | Build, run in Node.js 22+, and print exactly their `.stdout` |
| `valid/` | Programs with no errors that use features a later phase compiles | Have no errors from checking, and fail to build only with C0301 (a program that builds belongs in `run/`) |
| `perf/` | Large or deeply nested programs | Check and build in under 10 seconds (debug build) |
| `projects/` | Projects of several files (decision 0039): a folder with a `cairn.toml`, and beside it `name.stderr` with all that `cairn check` says when run in the folder, for a project that runs, `name.stdout` with what `cairn run` prints, and for one with tests, `name.tests` with what `cairn test` reports, without the times. One for each error only a project can have, named after the code: `C0239-two-namespaces/` | Say exactly their `.stderr`, print exactly their `.stdout`, and report exactly their `.tests`. `cargo test -p cairn --test projects` runs them; `CAIRN_BLESS=1` accepts new output |

## The files next to a program

| File | Holds | When it's missing |
|---|---|---|
| `name.stderr` | Every message as `cairn check` prints it (without the `Checked 1 file` summary, and with the path relative to `tests/corpus/`), followed by any code generation errors | The program must produce no messages |
| `name.stdout` | What a `run/` program prints | It must print nothing |
| `name.fixed` | The program after applying the first fix of every message that offers one | No message may offer a fix |

A program without errors must also build; if it can't, its `.stderr` shows the C03xx error saying which phase will compile it. An internal compiler error (C0399) anywhere fails the test.

## Directives

Lines at the very top of a `run/` program that start with `//@` say what to expect when it runs:

```text
//@ exit: 101
//@ panic: integer overflow
```

`exit` is the exit code (0 if not given). `panic` is the panic message, which must be the first line the program writes to stderr.

Two more: `//@ error: ...` is the first line of stderr for a program its host ends with an error that isn't a panic, and `//@ grant: Db,Clock` is what the host grants the run (decision 0063). Without a `grant` line the host grants nothing, so a program that declares a capability is refused with exit code 2.

What a program is handed (decision 0132): `//@ args: one two` is the words after `--`, and `//@ input: one\ntwo` its input, where `\n` and `\r` are the characters.

## Adding a program

1. Save the `.crn` file in the right folder. Start it with a comment saying what it shows.
2. Record what the compiler does now:

   ```bash
   CAIRN_BLESS=1 cargo test --test corpus
   ```

3. **Read the files that changed** (`git diff tests/corpus`, `git status` for new ones). Blessing records whatever the compiler does, right or wrong; reviewing it is the test.
4. Commit the program and its files together.

When the compiler's messages change on purpose, the same command updates every affected file, and the diff shows exactly what users will now see.
