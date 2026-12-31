# The road to 1.0

Where Cairn is on the way to a version that doesn't break your programs. [Decision 0138](decisions/0138-the-road-to-1-0.md) has the reasons; this page is kept up to date. There is no date on it, on purpose.

## The order

| | Step | Where it stands |
|---|---|---|
| 1 | Finish [Phase 7](phase-7.md): files, traces, evals and a real application | Done, 29 December 2026. Both closing reviews are in: [68 of 100](audits/phase-7-readiness.md), and [what the audit found](audits/phase-7-security.md) is fixed |
| 2 | `0.2`: everything that has to break, in one release | Done: the list below is built |
| 3 | [Packages](phase-8.md), their rules first, and people outside the project using Cairn | The packages are built, 30 December 2026: [70 of 100](audits/phase-8-readiness.md), and [what the audit found](audits/phase-8-security.md) is fixed. Nobody outside uses them yet |
| 4 | [Dolmen](decisions/0130-phase-9-is-dolmen.md), the framework, then `0.3` with what it shows to be wrong | Not begun |
| 5 | Two weeks in which nothing breaks, then `1.0` | |
| 6 | Apps for phones and TVs | After 1.0 |

## What is settled before 1.0

| | Today |
|---|---|
| The library can grow without breaking a program | Yes, from `0.2`. Of two members with one name, a program's code means its own, with a warning (C0324), and the library's code keeps to its own. A record of the library's may gain a field, and an enum a case |
| Nothing is accepted and then ignored | All but one small thing: the list below is done, and a name that is no capability still passes where `cairn.toml` or a host's own code grants it ([decision 0143](decisions/0143-what-else-0-2-refuses.md)) |
| Packages have their rules, and can say that an enum may grow | Yes, since Phase 8: a package does what its line in `cairn.toml` allows and no more, its version says what it breaks, and `[MayGrow]` is for the enum ([decision 0144](decisions/0144-phase-8-plan.md)) |
| A way to change the language later (an edition), or a decision that there is none | No |
| Every push builds older releases' programs, and they do what they did | Yes, since 29 December 2026: `scripts/test-older-programs.mjs` tries the corpus, the examples, the film app and the guides' code as each `0.1.x` had them |
| Two security audits in a row find no new High | Not yet |

## What `0.2` breaks

Settled by [decision 0141](decisions/0141-what-0-2-breaks.md) on 29 December 2026, after each was tried. **A break is loud:** a program that has to change is refused, with the fix written out. What a `0.1.x` can fix without breaking a program doesn't belong here. A line is ticked when it is built, tested and in the spec.

| | What changes | Built |
|---|---|---|
| 1 | `outside` is said each time an agent or a conversation is given text | Yes |
| 2 | `Json.Write` stops at a `double` that isn't a number, where it wrote `null` | Yes |
| 3 | `Db.Write` leaves: `Db` reads and writes, `Db.Read` reads | Yes |
| 4 | Generic code asks for `Equatable` and `Hashable`, and the call is held to it. A type has them by what it is made of | Yes |
| 5 | A program's own member wins over the library's, so the library can grow | Yes |
| 6 | One failure, one name: `BudgetExceeded`, `Mismatch`, a model's `TimedOut`, `StatusCode`, `Ed25519PublicKey` | Yes |
| 7 | Interfaces are held to: one without its method, one that doesn't exist and one that nothing calls are refused, and so is an `Equals` that `==` never asked | Yes |
| 8 | `ToString` and `CompareTo` are `public`, or `private` on purpose | Yes |
| 9 | The value of an `if` or a `match` that stands as a statement can't be dropped, nor a task started in one | Yes |
| 10 | A top-level name is declared once, and read after its `let` | Yes |
| 11 | A default is the one in the interface | Yes |
| 12 | Type arguments, attributes and `where` clauses that do nothing are refused, and an interface named twice | Yes |
| 13 | A library record is read by name, and an enum of the library's may gain a case, but for `Option` and `Result` | Yes. `Patch` is the language's too, and stays as it is |
| 14 | An `Instant` keeps and prints every digit it has | Yes |
| 15 | One thing has one name in the commands' JSON, and `--live` asks for what is missing, as `--record` does | Yes ([the names](commands.md#what---format-json-says)) |
| 16 | A promise given to an `extern` without `async` is a failure, where it was `Ok` | Yes |
| 17 | A negative `limit` in a query is refused, where it was every row | Yes |
| 18 | An `Instant` put straight into one of SQLite's date functions is refused | Yes |
| 19 | Code mode that can't start has an outcome of its own, and its outcomes may grow | Yes |
| 20 | `DbError.TooLarge` says what was too large | Yes |
| 21 | A built module refuses an option that it doesn't know | Yes |
| 22 | `version` in `cairn.toml` is `1.2.3` | Yes |
| 23 | A method that two interfaces of a type both give a body is written by the type ([decision 0142](decisions/0142-a-method-two-interfaces-write.md)) | Yes |
| 24 | `Task.All` in a generic function runs every task, whoever reads the answer ([decision 0143](decisions/0143-what-else-0-2-refuses.md)) | Yes |
| 25 | A field is given once in one `with` | Yes |
| 26 | A capability is named once in one `uses` | Yes |
| 27 | `--grant` names a capability, the language's or the program's | Yes |
| 28 | The Vite plugin refuses an option that it doesn't know | Yes |
