# 0068: What JavaScript's and Python's security history teaches Cairn

- Status: accepted (v0)
- Date: 2026-12-07

## Context

The maintainer asked which languages to study next for their vulnerabilities, and two independent research agents were sent: one on JavaScript, TypeScript, Node and npm, one on Python, PyPI and the AI-agent frameworks built on it. Their reports are kept as they were handed back, as research reports [E](../research/2026-12-07-javascript-npm.md) and [F](../research/2026-12-07-python-ai.md), with a row for each proposal in [docs/research/README.md](../research/README.md). Between them they made thirty-one proposals and found six things wrong in Cairn today. Four were checked again against the compiler the day they came back, and held:

- **Prototype pollution grants capabilities.** With `Object.prototype.grant = ["Db", "Clock"]`, the loader ran `run/uses.crn` with no grant passed to it. The rule of decision 0063, built the same day, could be undone by any library with a careless object merge.
- **`double.Parse` backtracks.** The loader's number pattern took 110 ms, 442 ms and 1.8 s on 5,000, 10,000 and 20,000 digits followed by a letter: once a server reads numbers from requests, one request ties it up.
- **The `for` loop shares one variable with every lambda made in it.** Three lambdas made in `for (var i = 0; i < 3; i += 1)` all return 3. Decision 0019 chose this, as C# does.
- **Constants have no size limit.** Each line that doubles a string constant doubles what `cairn check` uses: 337 MB at 22 lines in the check made here, 24 GB at 30 in the agent's. The language server, `cairn mcp` and the playground all check on every edit.

The reports also found, by reading and running the loader, that `instantiate()` hands out raw exports that coerce what JavaScript passes (`"2"` into an `int`), that a `Bytes` view's buffer is the whole of the module's memory, and that three CI jobs run npm install scripts.

## Decision

Chosen by the project's owner: everything, as recommended.

### Fixed now

1. **The loader reads only options passed to it directly**, never ones inherited through `Object.prototype`, and builds its import objects with no prototype. A test pollutes every option and expects the refusal to hold.
2. **Number parsing can't backtrack.** The pattern is rewritten to accept exactly the same strings in linear time, with a test that a megabyte of digits parses quickly.
3. **A constant has a size limit.** A string constant longer than 65,536 characters is an error, as a constant that overflows is (C0244), so the compiler's work on constants stays bounded.
4. **CI installs npm packages with scripts off**, in every job.

### Decided now, built with the `extern` boundary (milestone 6)

5. **Each turn of a `for` loop gets its own variable** (report F, item 4). A lambda made in a turn keeps that turn's value, as in Go since 1.22 and JavaScript's `for (let ...)`. This replaces decision 0019's rule for `for` loops; `foreach` already worked this way. Built now, with the fixes above, because it is cheapest before programs depend on it.
6. **What crosses between Cairn and JavaScript is never coerced and is read once** (report E, items 2 and 3): checks use only `typeof`, `Number.isInteger` and range tests; each property is read once into a local and checked there; an array is read by index up to a length read once; only an object's own data properties count, and a record field named `__proto__` can't cross; `instantiate()` stops handing out raw exports without checks.
7. **`Bytes` handed to an `extern` are copied** (report E, item 4). Sharing without a copy stays for the host that embeds the program (decision 0023), which already holds it.
8. **Each capability's host functions are their own import namespace**, added only when granted, so the engine refuses a module that uses what it wasn't granted, whatever its own section says; a module with two `cairn.uses` or `cairn.needs` sections is refused (report E, item 5). A hash of the module in its loader follows in milestone 6 or 7.
9. **Decoding has limits and doesn't panic** (report E, item 7): depth, size and count limits that give an `Err`, and a JSON number read into a `long` from its exact digits.
10. **`[modules]` entries are pinned by version and integrity hash**, installed with scripts off, shown as having the whole host's power in `cairn why` and the pull-request report, and checked to exist and to be older than a cooldown when an agent or `cairn add` adds one (report E, item 8; report F, item 10).
11. **The loader captures the built-ins it uses when it loads**, and is tested after SES `lockdown()` (report E, item 12); **only a borrowed callback may enter the program during a synchronous `extern` call** (item 13); **`cairn run` and `cairn test` start Node under its permission model** where Node has it, as a seat belt and not a sandbox (item 9); **a page loading Cairn passes a strict Content-Security-Policy and Trusted Types**, and `Std.Dom` has no member that puts a string into an HTML sink (item 11).
12. **A default value is worked out at each call, in the function called** (report F, item 14): written into chapter 1 now.

### Later, each in its phase

13. **Phase 5:** traces sealed with a key the host holds, and an approval never replayed into a live run (F1); `Net` refusing private and metadata addresses unless a grant names them, checked at every redirect (F7); `RelPath` and files opened beneath the host's root (F8); the host scrubbing the secrets it handed out from traces, cassettes and spans (F9).
14. **Phase 6:** model-written SQL only through `Sql.Check`, and code mode's rule that checking never runs code (F2); prompt templates filled only by name and checked when compiling (F5); a warning when an agent's tools make the "lethal trifecta" (F6); MCP tool definitions pinned by hash (F12); `[Pattern]` that can't backtrack and needs a `[MaxLength]` (E6, F13).
15. **Phase 7:** contracts checked everywhere by default, with stripping a measured opt-out (F15); this widens decision 0066's item 8.
16. **Phase 8:** npm modules in compartments, optional (E14); the lockfile regenerated and compared, and advisories filtered by what code reaches (E15); each dependency's scoped grant in the lockfile and the compiler verified when fetched (F11); guards against invented packages (F16); release hygiene for `cairn-lang` on npm (E10).

## Why

- **The four fixed now are holes, not choices.** Two are in code built today; one makes the language server a target; one runs code in CI that nobody read.
- **The boundary is being built next.** Every rule in items 6 to 11 is cheap while the crossing is written and expensive afterwards, and each answers something that happened at scale: prototype pollution, coerced arguments, a getter that changes between a check and its use, a module that read everything it was handed, a worm in install scripts.
- **The `for` change is Go's evidence.** Go measured it on Google's code before changing its own language; Cairn has almost no code yet to change.
- **The later items follow the phase that builds what they protect**: traces with replay, `Sql` with the AI library, contracts with evals, the lockfile with packages.

## Consequences

- Decision 0019 is superseded for `for` loops by item 5; decision 0049's "the same mapping, the other way" no longer shares `Bytes` with an `extern`; decision 0063's loader holds item 1; decision 0066's item 8 is widened by item 15.
- The roadmap gains these items in their phases; `docs/research/README.md` gains reports E and F.

## Open

- The exact limits for decoding (depth, size, count), set with `Std.Http`.
- The cooldown before a new npm module may be added, set with `cairn add`.
