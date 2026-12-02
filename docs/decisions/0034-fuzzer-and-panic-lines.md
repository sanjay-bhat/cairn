# 0034: A fuzzer for the compiler, and lines in panics

- Status: accepted (v0)
- Date: 2026-12-02

## Context

Decision 0033 added a milestone to Phase 3: a fuzzer for the compiler, and panics that name their line. Both serve the first half of the line (decision 0032), "the language your model writes": an agent told "no errors" has to be able to build, and an agent told "panic" has to be told where.

The independent reviews of Phase 3 kept finding the same kind of bug by hand: a program that passed `cairn check` and then failed to build. Milestone 6's review alone found a dozen.

## Decision

### The fuzzer

**Programs are made by changing real ones.** Every program in the repository (the examples, the corpus, the benchmarks) is changed a little at random: a name, a literal or a type traded for another; an operator swapped; a line dropped, doubled or moved; a `todo()` or a `panic` put where a value was; a declaration spliced in from another program. One to three changes each.

| Considered | Why not |
|---|---|
| **Changing real programs** | Chosen |
| Generating programs from the grammar | Mostly syntax errors, or with a type-directed generator, a second type checker to write and keep in step with the first |
| An off-the-shelf coverage-guided fuzzer | A dependency and a toolchain for a compiler that has two dependencies; its unit is bytes, and almost every byte change to a Cairn program is a lexer error |

**Each changed program is held to five promises:**

1. The compiler doesn't crash, and never reports an internal error (C0399).
2. A program with no errors builds. Code that waits for a later phase says so (C0301) and is not a break, but a changed copy of a program that built, naming nothing from a later phase, has no reason to wait.
3. What it builds is valid WebAssembly, and its table of lines reads back in order.
4. Formatting a second time changes nothing, and formatting never changes what the checker says.
5. The editor's questions (outline, hover, definition, references, completion) can be asked anywhere without a crash.

**A break is cut down and printed with its seed.** Lines are dropped while the program still breaks the same promise the same way, so what is reported is small, and the seed makes it again on any machine.

**It runs in two places.** `cargo test` runs a fixed seed on every push, so a test run is the same every time. A `fuzz` workflow, started by hand, runs 60,000 programs with a seed of its own, so it looks further. It is not part of a pull request's checks, because what a new seed finds is usually nothing to do with the day's change.

**It is not on a timer yet.** When this was written, twelve seeds of 6,000 programs came back clean, and one of 60,000 found four more gaps in 56,000 programs (two fixed, two written down). A run that is red most mornings teaches people to ignore it, so the workflow goes daily once several full-size seeds in a row are clean.

**Known gaps are written down, not hidden.** Valid Cairn that this phase doesn't compile yet (a function declared inside a function, `foreach` over a string) is a list in the fuzzer with the reason for each, so it reports only what is new. The list is in `docs/phase-3.md` too.

### What it found

About 75,000 changed programs were run while it was built. They found about thirty-five gaps, nearly all of one kind: the checker accepted what could never run. The checker now refuses each, and the corpus has a program for each:

- a member of something with none (`n.Count` on an `int`), or one that doesn't exist (`Console.Nope`);
- a module, a type, or a name that has to be called, used as a value (`let c = Console;`, `F(double)`, a bare `Some`);
- an assignment to nothing (`1 += x`), or to part of a string;
- a value whose type nothing says, used up (`Console.Print([])`, `None.Name`);
- a default value of the wrong type in a constructor, and a property declared twice, each of which built an invalid module;
- a function called `Some`, which was never built;
- `List` written with no element type.

### Lines in panics

**The compiler notes where each instruction came from**, and writes it into the module as a table: the `cairn.lines` section, which an engine skips. An engine's stack trace names an instruction by its offset in the module; the loader looks that up and prints `file:line:column` on every frame, the callers' as well as the one that failed.

```text
panic: index 5 is out of range for a list of 3
    at Third (lists.crn:3:16)
    at Outer (lists.crn:8:16)
    at main (lists.crn:14:18)
```

| Considered | Why not |
|---|---|
| **A table of our own in the module, read by the loader** | Chosen |
| Passing the line to each `panic` | Only explicit panics would have one: not an index out of range inside a helper, not a division by zero the engine traps, and never the callers |
| DWARF or a source map file beside the module | An engine's stack trace in Node or a browser uses neither; a second file to ship and to lose |

**Development builds have the table; release builds don't.** It adds between a sixth and a third to a development build's size (16% to 30% over the repository's programs).

**The lines go through the optimiser as a source map.** `wasm-opt` moves instructions, so the table is handed to it in the form it reads and writes, and put back into the module afterwards. Nothing is left beside the build.

**`cairn test` says where**: the place in what the test called, and the line of the test that made the call.

## Why

- **Changing real programs finds real bugs.** The copies are near enough to valid Cairn to get past the parser and far enough to reach what nobody wrote a test for. Ten kinds of break turned up in the first four seconds.
- **The second promise is the one agents feel.** "No errors" followed by a build failure is the worst thing the compiler can do to a model that trusts it.
- **A table keyed by offset covers every panic**, whoever raised it, with no cost when nothing panics and none at all in a release build.

## Consequences

- The checker is stricter than it was: programs that slipped through and failed to build are now refused with a reason. No program in the repository changed meaning.
- `tests/corpus/errors` has twelve more programs, and `tests/corpus/valid` two; `docs/errors.md` says what each code now covers.
- A change that makes the compiler accept more has the fuzzer to answer to.
- Decision 0024's open point, a panic's line, is closed.

## Open

- The fuzzer is not clean at full size: a new seed of 60,000 programs still finds a gap or two. Getting several in a row clean, and then running it daily, is the next step.
- The fuzzer doesn't run what it builds, so it can't see a program that builds and then behaves wrongly.
- It changes text, not trees: some shapes of program are out of its reach until it has a generator of its own.
- Release builds have no lines. A way to keep them beside a release build, for a service that wants them, is not decided.
